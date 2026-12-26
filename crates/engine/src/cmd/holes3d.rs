//! perso-3d (FORK-3D.md): HOLES3D, the holes the runs of the building need in its walls and its slabs (`cadcraft_3d_render::holes`).

use cadcraft_3d_render::{Hole, holes};
use cadcraft_doc::Drawing;
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params};
use crate::{Result, Session};

const CMD: &str = "holes3d";
/// The clearance left all round what goes through, mm.
const GAP_MM: f64 = 50.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Holes for Services in 3D...", run)
            .menu(&["Draw", "Holes for Services in 3D..."])
            .params(
                "{clearance? (mm free all round what goes through, 0 to 500, default 50)} → {holes: [{in: wall|slab, object (the wall, or the shaft \
                 of a slab): {handle, storey (the reference of an attached storey, or null), storeyName, kind}, runs: [the same, kind: \
                 duct|pipe|trunking], at: [x, y, z], width, height (mm; the other side for a slab), round, bottom (mm, its underside above the \
                 floor), wallThickness (mm), certain}], count, assumed}: what the ducts, pipes and trunking need in the walls they go through, and \
                 the shafts in the slabs, in this drawing and its attached storeys, without the \
                 levels the plan hides. Nothing where a door or a window is open; holes that touch are \
                 one. `certain` is false (counted in `assumed`) when a run says no height: it stands at that of its ducted unit, or at the usual one",
            )
            .noundo(),
    ]
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["clearance"])?;
    let gap = match p.get("clearance") {
        None | Some(Value::Null) => GAP_MM,
        Some(v) => v.as_f64().filter(|v| (0.0..=500.0).contains(v)).ok_or_else(|| bad(CMD, "`clearance` is mm from 0 to 500"))?,
    };
    let d = s.doc()?;
    let list = holes(d, gap);
    let rows: Vec<Value> = list.iter().map(|h| row(d, h)).collect();
    Ok(json!({ "count": rows.len(), "assumed": list.iter().filter(|h| !h.certain).count(), "holes": rows }))
}

fn row(d: &Drawing, h: &Hole) -> Value {
    let runs: Vec<Value> = h.runs.iter().map(|(k, b)| super::conflicts::object(d, *k, b.name())).collect();
    let object = h.wall.map_or_else(|| runs.first().cloned().unwrap_or_default(), |k| super::conflicts::object(d, k, "wall"));
    json!({
        "in": if h.wall.is_some() { "wall" } else { "slab" }, "object": object, "runs": runs, "at": [h.at.x, h.at.y, h.at.z],
        "width": h.width_mm.round(), "height": h.height_mm.round(), "round": h.round, "bottom": h.bottom_mm.round(),
        "wallThickness": h.thick_mm.round(), "certain": h.certain,
    })
}
