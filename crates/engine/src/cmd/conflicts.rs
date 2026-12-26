//! perso-3d (FORK-3D.md): CONFLICTS3D, what goes through what in the building as it is shown in 3D (`cadcraft_3d_render::conflicts`).

use cadcraft_3d_render::{Body, Conflict, Scene, conflicts};
use cadcraft_doc::{Drawing, EntityKind, Handle};
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params};
use crate::{Result, Session};

const CMD: &str = "conflicts3d";
/// A joint's ring stands 10 mm proud of its duct.
const LEAST_MM: f64 = 20.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Conflicts in 3D...", run)
            .menu(&["Draw", "Conflicts in 3D..."])
            .params(
                "{least? (mm, default 20: what overlaps by less is left out)} → {conflicts: [{a, b: {handle, storey (the reference of an attached \
                 storey, or null), storeyName, kind: duct|pipe|trunking|unit|beam|column}, at: [x, y, z], depth (mm), certain}], count, assumed}: the \
                 ducts, pipes and trunking that go through one another, through a unit, a beam or a column, in this drawing and its attached storeys, \
                 without the levels the plan hides, the deepest first. `certain` is false (counted in `assumed`) when an object says no height and stands at the usual one",
            )
            .noundo(),
    ]
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["least"])?;
    let least = match p.get("least") {
        None => LEAST_MM,
        Some(v) => v.as_f64().filter(|v| (0.0..=10_000.0).contains(v)).ok_or_else(|| bad(CMD, "`least` is mm from 0 to 10000"))?,
    };
    let d = s.doc()?;
    let list = conflicts(d, &Scene::of_model(d), least);
    let rows: Vec<Value> = list.iter().map(|c| row(d, c)).collect();
    Ok(json!({ "count": rows.len(), "assumed": list.iter().filter(|c| !c.certain).count(), "conflicts": rows }))
}

/// An object of the building, in an attached storey or in `d` itself.
pub(super) fn object(d: &Drawing, (outer, part): (Handle, Handle), kind: &str) -> Value {
    let storey = d.entity(outer).filter(|_| part.0 != 0).and_then(|e| match &e.kind {
        EntityKind::Insert(i) => Some(i.block.clone()),
        _ => None,
    });
    json!({
        "handle": if part.0 == 0 { outer.hex() } else { part.hex() },
        "storey": storey.as_ref().map(|_| outer.hex()),
        "storeyName": storey,
        "kind": kind,
    })
}

fn row(d: &Drawing, c: &Conflict) -> Value {
    let one = |(key, body): ((Handle, Handle), Body)| object(d, key, body.name());
    json!({ "a": one(c.a), "b": one(c.b), "at": [c.at.x, c.at.y, c.at.z], "depth": c.depth_mm.round(), "certain": c.certain })
}
