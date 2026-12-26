//! WALLHOLES: the holes the ducts, the pipes and the trunking need in the walls, drawn on the plan with their size and their height.

use cadcraft_doc::{WallHoleAsk, WallHoleParams};
use serde_json::{Value, json};

use super::pipe::number;
use super::scope::Scope;
use super::{CommandSpec, bad, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "wallholes";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Wall Holes", run).menu(&["Draw", "HVAC", "Wall Holes"]).params(
        "{clearance? (mm free all round what goes through, 0 to 500, default 50), labelHeight? (mm, default 100), lang?: fr|en, erase?: bool (only erase those drawn), allLevels? (true: the whole building; default: the current level when there is one)} \
         → {erased, holes: [{handle, wall, runs: [handle], width, height (mm), round, bottom (mm above the floor), thickness, certain}], toCheck, over (how many runs with no altitude pass over the walls)}: one hole wherever a duct, a pipe or a \
         trunking goes through a wall, but where a door or a window is open at that height; holes that touch are one; those drawn before are replaced; a run with no altitude, or with a slope, \
         gives a hole to check",
    )]
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let french = match str_param(p, "lang").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("en") => false,
        Some("fr") => true,
        Some(_) => return Err(bad(CMD, "`lang` is fr or en")),
    };
    let scope = Scope::of(CMD, s, p)?;
    let ask = WallHoleAsk {
        clearance_mm: number(CMD, p, "clearance", 0.0)?.unwrap_or(50.0),
        label_height_mm: number(CMD, p, "labelHeight", 1.0)?.unwrap_or(100.0),
        french,
        level: scope.level().map(str::to_string),
    };
    if p.get("erase").and_then(Value::as_bool).unwrap_or(false) {
        let erased = s.doc_mut()?.erase_wall_holes(scope.level());
        return Ok(scope.told(s, erased, json!({ "erased": erased, "holes": [], "toCheck": 0, "over": 0 })));
    }
    let cadcraft_doc::WallHoles { erased, holes, over } = s.doc_mut()?.draw_wall_holes(&ask).map_err(|e| EngineError::Other(e.to_string()))?;
    let one = |(h, q): &(cadcraft_doc::Handle, WallHoleParams)| {
        json!({
            "handle": h.hex(), "wall": q.wall, "runs": q.runs, "width": q.width_mm.round(), "height": q.height_mm.round(), "round": q.round,
            "bottom": q.bottom_mm.round(), "thickness": q.thick_mm.round(), "certain": q.certain,
        })
    };
    if !over.is_empty() {
        s.echo(format!("{} run(s) with no altitude pass over the walls, which are lower: no hole there.", over.len()));
    }
    let r = json!({ "erased": erased, "over": over.len(), "toCheck": holes.iter().filter(|x| !x.1.certain).count(), "holes": holes.iter().map(one).collect::<Vec<_>>() });
    let r = scope.told(s, holes.len(), r);
    Ok(super::noting_storeys(s, &[cadcraft_doc::WALL_APP], r))
}
