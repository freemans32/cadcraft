//! SUPPORTS: gives the ducts, the pipes and the cable trays their supports (a trapeze, a clamp, a wall bracket or a frame on feet every so far), changes them or takes
//! them away. They are a setting of the run (`cadcraft_doc::RunSupports`), so they follow it.

use cadcraft_doc::{Drawing, Handle, HeldRun, RailPick, RailSize, RunSupports, SupportKind};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "supports";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Supports", run)
            .menu(&["Draw", "HVAC", "Supports"])
            .params(
                "{handles (ducts, pipes, cable trays) | all: true, allLevels? (true: the whole building; default: the current level when there is one), kind? (trapeze|clamp|bracket|feet (an H frame laid on the roof or the floor)|auto: a clamp for a pipe or a round duct, a trapeze for the others; default: the one the run has, else auto), \
                 spacing? (m, the greatest distance between two supports, 0.1 to 20; null: the starting value, to be confirmed), otherSide? (the arm of a bracket comes from the other side), \
                 rail? (41x21x1.5|41x21x2|41x41x2|41x41x2.5|41x62x2.5|auto: the lightest that carries the run|none: not said), double? (two rails back to back), \
                 remove? (true: the supports are taken away)} → {changed, supports, toConfirm (runs whose spacing nobody gave), skipped (objects that take none: a riser, a trunking on its wall)}",
            )
            .interactive(|s| Ok(Box::new(SupportsM { ask: Ask::Select, picked: Vec::new(), last: s.last_used.supports }))),
    ]
}

/// What SUPPORTS remembers between uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SupportsLastUsed {
    /// `None`: the usual kind of each run.
    pub kind: Option<SupportKind>,
    pub spacing_mm: Option<f64>,
}

/// What a call changes; what it leaves out stays as the run has it.
#[derive(Clone, Copy, Debug, Default)]
struct Change {
    kind: Option<Option<SupportKind>>,
    spacing_mm: Option<Option<f64>>,
    flip: Option<bool>,
    /// The rail (`None` inside: not said) and whether it is double.
    rail: Option<Option<Option<RailSize>>>,
    double: Option<bool>,
    remove: bool,
}

/// The kind a run usually has: a clamp for what is round, a trapeze for the others.
fn usual(d: &Drawing, h: Handle, run: HeldRun) -> SupportKind {
    let round = d.duct_ends(h).is_some_and(|(p, ..)| p.shape == cadcraft_doc::DuctShape::Round);
    if run == HeldRun::Pipe || round { SupportKind::Clamp } else { SupportKind::Trapeze }
}

fn apply(s: &mut Session, handles: &[Handle], c: Change) -> Result<Value> {
    let failed = |e: cadcraft_doc::DocError| EngineError::Other(e.to_string());
    let d = s.doc()?;
    let (mut next, mut skipped) = (Vec::new(), 0);
    for h in handles {
        let Some((run, had)) = d.run_supports(*h) else {
            skipped += 1;
            continue;
        };
        if c.remove {
            if had.is_some() {
                next.push((*h, None));
            }
            continue;
        }
        let old = had.unwrap_or_else(|| RunSupports { kind: usual(d, *h, run), ..Default::default() });
        let supports = RunSupports {
            kind: c.kind.map_or(old.kind, |k| k.unwrap_or_else(|| usual(d, *h, run))),
            spacing_mm: c.spacing_mm.unwrap_or(old.spacing_mm),
            flip: c.flip.unwrap_or(old.flip),
            rail: match c.rail {
                None => old.rail.map(|r| RailPick { double: c.double.unwrap_or(r.double), ..r }),
                Some(None) => None,
                Some(Some(size)) => Some(RailPick { size, double: c.double.unwrap_or(old.rail.is_some_and(|r| r.double)) }),
            },
        };
        supports.validate().map_err(failed)?;
        if had != Some(supports) {
            next.push((*h, Some(supports)));
        }
    }
    if !next.is_empty() {
        let d = s.doc_mut()?;
        for (h, supports) in &next {
            d.set_run_supports(*h, *supports).map_err(failed)?;
        }
    }
    let d = s.doc()?;
    let count: usize = handles.iter().map(|h| d.supports_of(*h).len()).sum();
    let to_confirm = handles.iter().filter(|h| d.run_supports(**h).is_some_and(|(_, s)| s.is_some_and(|s| s.spacing_mm.is_none()))).count();
    Ok(json!({ "changed": next.len(), "supports": count, "toConfirm": to_confirm, "skipped": skipped }))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let scope = Scope::of(CMD, s, p)?;
    let all = p.get("all").and_then(Value::as_bool) == Some(true);
    let handles: Vec<Handle> = if all {
        let d = s.doc()?;
        d.model.iter().filter(|e| scope.takes(e)).map(|e| e.handle).filter(|h| d.run_supports(*h).is_some()).collect()
    } else {
        super::arch::handles_param(CMD, p)?
    };
    let flag = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(CMD, format!("`{key}` is true or false"))),
    };
    let kind = match p.get("kind") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if t.eq_ignore_ascii_case("auto") => Some(None),
        Some(v) => Some(Some(v.as_str().and_then(SupportKind::parse).ok_or_else(|| bad(CMD, "`kind` is trapeze, clamp, bracket, feet or auto"))?)),
    };
    let spacing_mm = match p.get("spacing") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => Some(Some(v.as_f64().map(|m| m * 1000.0).ok_or_else(|| bad(CMD, "`spacing` is a number of metres, or null"))?)),
    };
    let rail = match p.get("rail") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if t.eq_ignore_ascii_case("auto") => Some(Some(None)),
        Some(Value::String(t)) if t.eq_ignore_ascii_case("none") => Some(None),
        Some(_) => super::railing::word(CMD, p, "rail", RailSize::ALL, RailSize::parse)?.map(|r| Some(Some(r))),
    };
    let change = Change { kind, spacing_mm, flip: flag("otherSide")?, rail, double: flag("double")?, remove: flag("remove")? == Some(true) };
    let r = apply(s, &handles, change)?;
    Ok(if all { scope.told(s, handles.len(), r) } else { r })
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Select,
    Kind,
    Spacing,
}

struct SupportsM {
    ask: Ask,
    picked: Vec<Handle>,
    last: SupportsLastUsed,
}

impl SupportsM {
    fn kind_name(&self) -> &'static str {
        match self.last.kind {
            None => "Auto",
            Some(SupportKind::Trapeze) => "Trapeze",
            Some(SupportKind::Clamp) => "Clamp",
            Some(SupportKind::Bracket) => "Bracket",
            Some(SupportKind::Feet) => "Feet",
        }
    }

    fn settings(&self, s: &mut Session) {
        match self.last.spacing_mm {
            Some(mm) => s.echo(format!("Current settings: Kind = {}, Spacing = {} m", self.kind_name(), mm / 1000.0)),
            None => s.echo(format!("Current settings: Kind = {}, Spacing = starting value, to be confirmed", self.kind_name())),
        }
    }

    fn finish(&self, s: &mut Session, remove: bool) -> Result<Step> {
        s.last_used.supports = self.last;
        let change = if remove {
            Change { remove, ..Default::default() }
        } else {
            Change { kind: Some(self.last.kind), spacing_mm: Some(self.last.spacing_mm), ..Default::default() }
        };
        let r = apply(s, &self.picked, change)?;
        let n = |key: &str| r.get(key).and_then(Value::as_u64).unwrap_or(0);
        s.echo(format!("{} run(s) changed, {} support(s).", n("changed"), n("supports")));
        if n("toConfirm") > 0 {
            s.echo("The spacing is a starting value: confirm it with the support maker's data, then type it in Properties.");
        }
        if n("skipped") > 0 {
            s.echo(format!("{} object(s) take no support.", n("skipped")));
        }
        Ok(Step::Done)
    }
}

impl Interactive for SupportsM {
    fn name(&self) -> &'static str {
        "SUPPORTS"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Select => Prompt::new("Select ducts, pipes or cable trays", Accept::SELECT).kw(&["Kind", "Spacing", "Delete"]),
            Ask::Kind => Prompt::new("Enter the kind of support", super::curves::KW)
                .kw(&["Auto", "Trapeze", "Clamp", "Bracket", "Feet"])
                .default(self.kind_name()),
            Ask::Spacing => {
                let p = Prompt::new("Enter the greatest spacing (m)", Accept::TEXT);
                match self.last.spacing_mm {
                    Some(mm) => p.default(format!("{}", mm / 1000.0)),
                    None => p,
                }
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (std::mem::replace(&mut self.ask, Ask::Select), i) {
            (Ask::Kind, Input::Keyword(k) | Input::Text(k)) => {
                self.last.kind = SupportKind::parse(&k);
                self.settings(s);
            }
            (Ask::Spacing, Input::Text(t) | Input::Keyword(t)) => {
                let mm = t.trim().replace(',', ".").parse::<f64>().map(|m| m * 1000.0).unwrap_or(f64::NAN);
                match (RunSupports { spacing_mm: Some(mm), ..Default::default() }).validate() {
                    Ok(()) => self.last.spacing_mm = Some(mm),
                    Err(e) => s.echo(e.to_string()),
                }
                self.settings(s);
            }
            (Ask::Select, Input::Keyword(k)) => match k.as_str() {
                "Kind" => self.ask = Ask::Kind,
                "Spacing" => self.ask = Ask::Spacing,
                "Delete" if !self.picked.is_empty() => return self.finish(s, true),
                "Delete" => s.echo("Select the runs first."),
                _ => {}
            },
            (Ask::Select, Input::Pick(hs)) => {
                for h in hs {
                    if !self.picked.contains(&h) {
                        self.picked.push(h);
                    }
                }
            }
            (Ask::Select, Input::Enter) if !self.picked.is_empty() => return self.finish(s, false),
            (Ask::Select, Input::Enter | Input::Cancel) | (_, Input::Cancel) => return Ok(Step::Done),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
