//! ISOVIEW draws the isometric view of a network of pipes or ducts; ISOVIEWEDIT turns it or changes its texts.

use cadcraft_doc::{Handle, HvacUnits, IsoViewParams, IsoViewSummary, iso_view_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("isoview", "Isometric View", run)
            .menu(&["Draw", "HVAC", "Isometric View"])
            .params(
                "{handles ([handle] of ducts or pipes: one alone shows every run joined to it, of the same service, supply or return apart), whole? (true|false: overrides that), at ([x, y]: the lower left corner), \
                 turn? (0 to 3: the corner it is seen from, in quarters of a turn), labelHeight? (mm)} → {handle, runs, rises (the vertical lengths drawn where the altitude changes), noAltitude (runs with no altitude: \
                 drawn at the one of a run they meet, else at zero), lengthM (with the rises)}: the view follows its runs",
            )
            .interactive(|s| Ok(Box::new(IsoM::new(s)))),
        CommandSpec::new("isoviewedit", "Edit Isometric View", run_edit)
            .params("{handles ([handle] of isometric views), turn? (0 to 3), whole?, labelHeight? (mm)} → {changed}: also draws them again"),
    ]
}

fn failed(e: cadcraft_doc::DocError) -> EngineError {
    EngineError::Other(e.to_string())
}

/// The settings typed over `v`.
fn settings(cmd: &str, p: &Value, v: &mut IsoViewParams) -> Result<()> {
    match p.get("turn") {
        None | Some(Value::Null) => {}
        Some(t) => v.turn = t.as_u64().filter(|t| *t < 4).and_then(|t| u8::try_from(t).ok()).ok_or_else(|| bad(cmd, "`turn` is 0 to 3"))?,
    }
    match p.get("labelHeight") {
        None | Some(Value::Null) => {}
        Some(h) => v.label_height_mm = h.as_f64().ok_or_else(|| bad(cmd, "`labelHeight` must be a number"))?,
    }
    match p.get("whole") {
        None | Some(Value::Null) => {}
        Some(w) => v.whole = w.as_bool().ok_or_else(|| bad(cmd, "`whole` is true or false"))?,
    }
    v.validate().map_err(failed)
}

fn add(s: &mut Session, v: &IsoViewParams, at: Vec2) -> Result<Value> {
    let (space, common) = (s.space(), s.current_common());
    let (h, sum) = s.doc_mut()?.add_iso_view(&space, common, v, at).map_err(failed)?;
    say(s, &sum);
    Ok(
        json!({ "handle": h.hex(), "runs": sum.runs, "rises": sum.rises, "noAltitude": sum.no_altitude, "lengthM": (sum.length_m * 100.0).round() / 100.0 }),
    )
}

fn say(s: &mut Session, sum: &IsoViewSummary) {
    s.echo(format!("Isometric view: {} runs, {} changes of level, {:.2} m", sum.runs, sum.rises, sum.length_m));
    if sum.no_altitude > 0 {
        s.echo(format!("{} run(s) have no altitude: drawn at the level of the run they meet, else at zero. Type it in Properties.", sum.no_altitude));
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "isoview";
    reject_unknown_params(CMD, p, &["handles", "whole", "at", "turn", "labelHeight"])?;
    let runs = super::arch::handles_param(CMD, p)?;
    let at = super::point_req(CMD, p, "at")?;
    let mut v = IsoViewParams::new(&runs, runs.len() == 1, HvacUnits::of(s.doc()?));
    settings(CMD, p, &mut v)?;
    add(s, &v, at)
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "isoviewedit";
    reject_unknown_params(CMD, p, &["handles", "whole", "turn", "labelHeight"])?;
    let mut views = Vec::new();
    for h in super::arch::handles_param(CMD, p)? {
        let mut v = s.doc()?.entity(h).and_then(|e| iso_view_of(e)).ok_or_else(|| bad(CMD, "one of the objects is not an isometric view"))?;
        settings(CMD, p, &mut v)?;
        views.push((h, v));
    }
    let changed = views.len();
    for (h, v) in views {
        s.doc_mut()?.regenerate_iso_view(h, &v).map_err(failed)?;
    }
    Ok(json!({ "changed": changed }))
}

/// ISOVIEW at the command line: the runs, then where the view goes.
struct IsoM {
    picked: Vec<Handle>,
    placing: bool,
    turn: u8,
}

impl IsoM {
    fn new(s: &Session) -> IsoM {
        let picked: Vec<Handle> = match s.doc() {
            Ok(d) => s.selection().into_iter().filter(|h| d.pipe_ends(*h).is_some() || d.duct_ends(*h).is_some()).collect(),
            Err(_) => Vec::new(),
        };
        IsoM { placing: !picked.is_empty(), picked, turn: 0 }
    }

    fn view(&self, s: &Session) -> Result<IsoViewParams> {
        let mut v = IsoViewParams::new(&self.picked, self.picked.len() == 1, HvacUnits::of(s.doc()?));
        v.turn = self.turn;
        Ok(v)
    }
}

impl Interactive for IsoM {
    fn name(&self) -> &'static str {
        "ISOVIEW"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.placing {
            Prompt::new("Specify the lower left corner of the view", Accept::POINT).kw(&["Turn"])
        } else {
            Prompt::new("Select a pipe or a duct (one alone shows its whole network)", Accept::SELECT)
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Pick(hs) if !self.placing => {
                for h in hs {
                    let d = s.doc()?;
                    if d.pipe_ends(h).is_none() && d.duct_ends(h).is_none() {
                        s.echo("That is not a duct or a pipe.");
                    } else if !self.picked.contains(&h) {
                        self.picked.push(h);
                    }
                }
                Ok(Step::Continue)
            }
            Input::Enter if !self.placing && !self.picked.is_empty() => {
                self.placing = true;
                Ok(Step::Continue)
            }
            Input::Keyword(k) if k == "Turn" => {
                self.turn = (self.turn + 1) % 4;
                Ok(Step::Continue)
            }
            Input::Point(at) if self.placing => {
                let v = self.view(s)?;
                add(s, &v, at)?;
                Ok(Step::Done)
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        if !self.placing {
            return Vec::new();
        }
        let pieces = self.view(s).and_then(|v| s.doc()?.iso_view_pieces(&v).map_err(failed));
        pieces.map(|(_, pieces)| cadcraft_doc::preview_entities(pieces, c, 0.0)).unwrap_or_default()
    }
}
