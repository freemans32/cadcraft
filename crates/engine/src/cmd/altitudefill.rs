//! ALTITUDEFILL: one altitude for all the ducts, the pipes, the trunking and the hung units that give none, so that they can be compared.

use cadcraft_doc::{EquipmentKind, Handle, USUAL_ALTITUDE_MM, duct_of, equipment_of, laid_ducts, pipe_of, trunking_of};
use serde_json::{Value, json};

use super::pipe::number;
use super::scope::Scope;
use super::{CommandSpec, bad};
use crate::{EngineError, Result, Session};

const CMD: &str = "altitudefill";
/// The highest underside that can be given, m above the floor.
const MAX_M: f64 = 100.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Fill In Altitudes", run).menu(&["Draw", "HVAC", "Fill In Altitudes"]).params(
        "{altitude? (m above the floor, the underside; default: the ducts keep the height they are drawn at, over the false ceiling, level with their unit or 2.7, the rest is at 2.5), allLevels? (true: the whole building; default: the current level when there is one)} → {changed, drains, units}: gives that altitude to every duct, pipe, trunking and unit hung from the \
         ceiling that has none. An altitude already given is never changed. Left as they are, and counted: `drains`, the sloping pipes, and `units`, the units that stand on the \
         floor, on a wall or outdoors",
    )]
}

/// Whether a unit of the kind is hung from the ceiling, as the ducts and the pipes are.
fn hung(kind: EquipmentKind) -> bool {
    matches!(
        kind,
        EquipmentKind::Cassette | EquipmentKind::Ducted | EquipmentKind::CeilingUnit | EquipmentKind::UnitHeater | EquipmentKind::UnitCooler
    )
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let typed = number(CMD, p, "altitude", 0.0)?;
    let altitude = typed.unwrap_or(USUAL_ALTITUDE_MM / 1000.0);
    if altitude > MAX_M {
        return Err(bad(CMD, format!("`altitude` is 0 to {MAX_M} m")));
    }
    let scope = Scope::of(CMD, s, p)?;
    let low = Some(altitude * 1000.0);
    let failed = |e: cadcraft_doc::DocError| EngineError::Other(e.to_string());
    let laid = if typed.is_none() { laid_ducts(s.doc()?) } else { Default::default() };
    let handles: Vec<Handle> = s.doc()?.model.iter().filter(|e| scope.takes(e)).map(|e| e.handle).collect();
    let (mut changed, mut drains, mut units) = (0, 0, 0);
    let d = s.doc_mut()?;
    for h in handles {
        let Some(e) = d.entity(h) else { continue };
        if let Some(mut q) = duct_of(e).filter(|q| q.altitude_mm().is_none()) {
            q.level_mm = laid.get(&h).copied().or(low);
            d.regenerate_duct(h, &q).map_err(failed)?;
        } else if let Some(mut q) = pipe_of(e).filter(|q| q.level_mm.is_none()) {
            if q.slope_pct.is_some_and(|i| i != 0.0) {
                drains += 1;
                continue;
            }
            q.level_mm = low;
            d.regenerate_pipe(h, &q).map_err(failed)?;
        } else if let Some(mut q) = trunking_of(e).filter(|q| q.level_mm.is_none()) {
            q.level_mm = low;
            d.regenerate_trunking(h, &q).map_err(failed)?;
        } else if let Some(mut q) = equipment_of(e).filter(|q| q.bottom_mm.is_none()) {
            if !hung(q.kind) {
                units += 1;
                continue;
            }
            q.bottom_mm = low;
            d.regenerate_equipment(h, &q).map_err(failed)?;
        } else {
            continue;
        }
        changed += 1;
    }
    Ok(scope.told(s, changed, json!({ "changed": changed, "drains": drains, "units": units })))
}
