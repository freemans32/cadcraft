//! DUCTPIECES: marks the ducts for the workshop. Each run gets a mark, its pieces a number after it (`cadcraft_doc::DuctPiece`), written on the plan and
//! listed by SCHEDULE with the kind `pieces`.

use std::collections::BTreeSet;

use cadcraft_doc::{Drawing, Handle, duct_of};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, bool_or, str_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "ductpieces";
/// The prefix of the marks until another is given.
const PREFIX: &str = "D";

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Fabrication Pieces", run)
        .menu(&["Draw", "HVAC", "Fabrication Pieces"])
        .params(
            "{handles | all: true (default), allLevels? (true: the whole building; default: the current level when there is one), prefix? (of the marks, default D), renumber? (true: every run gets a new mark; else only those without one, or with the mark of another), \
             mark? (this very mark, for one run; empty takes it away), remove? (true: the marks are taken away)} → {changed, runs (with a mark), pieces: [{run, mark, cut, air, size, detail, lengthMm, \
             insulationMm, weightKg, accessories, level, at, along}]}. A piece is the mark of its run and its place in it: D12-3",
        )
        .interactive(|s| {
            // The ducts already selected are those asked about.
            let before = if s.settings.pickfirst { s.selection() } else { Vec::new() };
            let picked = before.into_iter().filter(|h| s.doc().is_ok_and(|d| d.entity(*h).is_some_and(|e| duct_of(e).is_some()))).collect();
            Ok(Box::new(PiecesM { prefix: PREFIX.into(), picked, asking: false }))
        })
}

/// The ducts of model space in the order of their networks, then the others as they were drawn.
fn in_order(d: &Drawing) -> Result<Vec<Handle>> {
    let mut out: Vec<Handle> = Vec::new();
    let mut seen = BTreeSet::new();
    let nets = d.duct_networks().map_err(|e| EngineError::Other(e.to_string()))?;
    let listed = nets.iter().flat_map(|n| n.ducts.iter().copied());
    let others = d.model.iter().filter(|e| duct_of(e).is_some()).map(|e| e.handle);
    for h in listed.chain(others) {
        if seen.insert(h) {
            out.push(h);
        }
    }
    Ok(out)
}

fn marks(s: &mut Session, about: Option<&[Handle]>, prefix: &str, renumber: bool) -> Result<usize> {
    let d = s.doc()?;
    let order = in_order(d)?;
    let asked: BTreeSet<Handle> = about.map_or_else(|| order.iter().copied().collect(), |a| a.iter().copied().collect());
    let mark = |h: &Handle| d.entity(*h).and_then(|e| duct_of(e)).map_or_else(String::new, |p| p.piece_mark);
    // The marks that stay: those of the runs left alone first, then of the asked ones that have one of their own.
    let mut taken: BTreeSet<String> = order.iter().filter(|h| !asked.contains(h)).map(mark).filter(|m| !m.is_empty()).collect();
    let mut new = Vec::new();
    for h in order.iter().filter(|h| asked.contains(h)) {
        let had = mark(h);
        if renumber || had.is_empty() || !taken.insert(had) {
            new.push(*h);
        }
    }
    let mut next = 1_u32;
    let mut changes = Vec::new();
    for h in new {
        let m = loop {
            let m = format!("{prefix}{next}");
            next += 1;
            if taken.insert(m.clone()) {
                break m;
            }
        };
        changes.push((h, m));
    }
    set(s, &changes)
}

fn set(s: &mut Session, changes: &[(Handle, String)]) -> Result<usize> {
    let mut changed = 0;
    if !changes.is_empty() {
        let d = s.doc_mut()?;
        for (h, m) in changes {
            changed += usize::from(d.set_piece_mark(*h, m).map_err(|e| EngineError::Other(e.to_string()))?);
        }
    }
    Ok(changed)
}

fn answer(s: &mut Session, scope: &Scope, changed: usize) -> Result<Value> {
    let d = s.doc()?;
    let pieces: Vec<_> = d.duct_pieces().into_iter().filter(|p| scope.has(d, p.run)).collect();
    let runs: BTreeSet<Handle> = pieces.iter().map(|p| p.run).collect();
    Ok(scope.told(s, runs.len(), json!({ "changed": changed, "runs": runs.len(), "pieces": pieces })))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let scope = Scope::of(CMD, s, p)?;
    // Without a list, those of the level: `None` when that is all of them.
    let handles = match p.get("handles") {
        None | Some(Value::Null) => {
            let d = s.doc()?;
            scope.level().map(|_| in_order(d).map(|all| all.into_iter().filter(|h| scope.has(d, *h)).collect::<Vec<_>>())).transpose()?
        }
        Some(_) => Some(super::arch::handles_param(CMD, p)?),
    };
    let one_word = |key: &str| str_param(p, key).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let changed = if bool_or(p, "remove", false) {
        let all = match &handles {
            Some(h) => h.clone(),
            None => in_order(s.doc()?)?,
        };
        set(s, &all.into_iter().map(|h| (h, String::new())).collect::<Vec<_>>())?
    } else if let Some(mark) = str_param(p, "mark").map(|t| t.trim().to_string()) {
        let Some([h]) = handles.as_deref() else { return Err(bad(CMD, "`mark` is for one run: give its handle")) };
        let other = s.doc()?.model.iter().any(|e| e.handle != *h && !mark.is_empty() && duct_of(e).is_some_and(|q| q.piece_mark == mark));
        if other {
            return Err(bad(CMD, "another run has this mark"));
        }
        set(s, &[(*h, mark)])?
    } else {
        marks(s, handles.as_deref(), &one_word("prefix").unwrap_or_else(|| PREFIX.into()), bool_or(p, "renumber", false))?
    };
    answer(s, &scope, changed)
}

struct PiecesM {
    prefix: String,
    picked: Vec<Handle>,
    asking: bool,
}

impl PiecesM {
    fn finish(&self, s: &mut Session, params: Value) -> Result<Step> {
        let mut p = params;
        p["prefix"] = json!(self.prefix);
        if !self.picked.is_empty() {
            p["handles"] = json!(self.picked.iter().map(|h| h.hex()).collect::<Vec<_>>());
        }
        let r = run(s, &p)?;
        let pieces = r["pieces"].as_array().map_or(0, Vec::len);
        s.echo(format!("{} run(s) changed, {pieces} piece(s) marked.", r["changed"]));
        Ok(Step::Done)
    }
}

impl Interactive for PiecesM {
    fn name(&self) -> &'static str {
        "DUCTPIECES"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.asking {
            Prompt::new("Enter the prefix of the marks", Accept::TEXT).default(self.prefix.clone())
        } else {
            Prompt::new("Select ducts, or Enter for all", Accept::SELECT).kw(&["Prefix", "Renumber", "Delete"])
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if std::mem::take(&mut self.asking) {
            return Ok(match i {
                Input::Text(t) | Input::Keyword(t) => {
                    self.prefix = t.trim().to_string();
                    Step::Continue
                }
                Input::Cancel => Step::Done,
                _ => Step::Continue,
            });
        }
        match i {
            Input::Keyword(k) => match k.as_str() {
                "Prefix" => self.asking = true,
                "Renumber" => return self.finish(s, json!({ "renumber": true })),
                "Delete" => return self.finish(s, json!({ "remove": true })),
                _ => {}
            },
            Input::Pick(hs) => {
                for h in hs {
                    if !self.picked.contains(&h) {
                        self.picked.push(h);
                    }
                }
            }
            Input::Enter => return self.finish(s, json!({})),
            Input::Cancel => return Ok(Step::Done),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
