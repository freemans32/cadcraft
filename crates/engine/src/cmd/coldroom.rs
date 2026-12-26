//! COLDROOM: the cold a cold room needs, and the condensing unit and the unit coolers of the library that give it. The drawing is not changed: EQUIPMENTADD
//! places the models it names.

use cadcraft_doc::{ColdGoods, ColdRoom, Handle, PANEL_CORES};
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "coldroom";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Cold Room", run).menu(&["Draw", "HVAC", "Cold Room"]).params(
        "{room? (a space's handle: its area, its walls and, when it is given, its height) | length? + width? (m), height? (m, default 2.5), inside? (°C, default 2), \
         around? (the air around the room and at its door, °C, default 25), aroundHumidity? (%, default 60), outdoor? (the warmest air at the condensing unit, °C, default 35), \
         panel? (mm, default 100), foam?: polyurethane|polystyrene, floorPanel? (mm; none: a bare slab on the ground), goods?: meat|fish|fruitAndVegetables, \
         goodsPerDay? (kg, default 0), goodsTemp? (°C as they come in, default 10, or 3 K over a freezer's), stored? (kg kept: fruit and vegetables breathe), \
         people? (default 1), presence? (hours a day somebody is in it, the light on, default 0.375), difference? (K between the room and the refrigerant, \
         default 8, 7 in a freezer, 6 for fruit and vegetables), coolers? (how many, 1 to 4; default: the fewest that do)} \
         → {powerKw, dayKwh, runH, panelsKwh, goodsKwh, breathingKwh, airKwh, peopleKwh, lightKwh, fansKwh, volumeM3, panelU, floorU, airChanges, freezer, evaporatingC, \
         refrigerant, condensingUnit: {model, count, givesKw} | null, unitCooler: the same, warnings: [text]}: the drawing is not changed; EQUIPMENTADD places the models named",
    )]
}

fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    super::equipment::number(CMD, p, key)
}

/// The room's floor, m², walls, m, and height, m, from the space drawn or the sizes given.
fn sizes(s: &Session, p: &Value, r: &mut ColdRoom) -> Result<()> {
    if let Some(h) = str_param(p, "room") {
        let h = Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`room` is a space's handle"))?;
        r.set_space(s.doc()?, h).ok_or_else(|| bad(CMD, "`room` is not a space"))?;
    }
    match (number(p, "length")?, number(p, "width")?) {
        (Some(l), Some(w)) => (r.area_m2, r.perimeter_m) = (l * w, 2.0 * (l + w)),
        (None, None) => {}
        _ => return Err(bad(CMD, "`length` and `width` go together")),
    }
    Ok(())
}

fn asked(s: &Session, p: &Value) -> Result<ColdRoom> {
    let mut r = ColdRoom::default();
    sizes(s, p, &mut r)?;
    for (key, field) in [
        ("height", &mut r.height_m),
        ("inside", &mut r.inside_c),
        ("around", &mut r.around_c),
        ("outdoor", &mut r.outdoor_c),
        ("panel", &mut r.panel_mm),
        ("goodsPerDay", &mut r.goods_kg_day),
        ("stored", &mut r.stored_kg),
        ("people", &mut r.people),
        ("presence", &mut r.presence_h),
    ] {
        if let Some(x) = number(p, key)? {
            *field = x;
        }
    }
    if let Some(x) = number(p, "aroundHumidity")? {
        r.around_rh = x / 100.0;
    }
    r.goods_c = number(p, "goodsTemp")?.unwrap_or_else(|| r.usual_goods_c());
    r.floor_mm = number(p, "floorPanel")?;
    r.difference_k = number(p, "difference")?;
    if let Some(t) = str_param(p, "foam") {
        let starts = |n: &&str| !t.is_empty() && n.to_ascii_lowercase().starts_with(&t.to_ascii_lowercase());
        r.panel_core = PANEL_CORES.iter().position(starts).ok_or_else(|| bad(CMD, "`foam` is polyurethane or polystyrene"))?;
    }
    if let Some(t) = str_param(p, "goods") {
        r.goods = ColdGoods::parse(t).ok_or_else(|| bad(CMD, "`goods` is meat, fish or fruitAndVegetables"))?;
    }
    if let Some(v) = p.get("coolers").filter(|v| !v.is_null()) {
        r.coolers = Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(CMD, "`coolers` is a whole number"))?);
    }
    Ok(r)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(
        CMD,
        p,
        &[
            "room",
            "length",
            "width",
            "height",
            "inside",
            "around",
            "aroundHumidity",
            "outdoor",
            "panel",
            "foam",
            "floorPanel",
            "goods",
            "goodsPerDay",
            "goodsTemp",
            "stored",
            "people",
            "presence",
            "difference",
            "coolers",
        ],
    )?;
    let load = asked(s, p)?.load().map_err(|e| EngineError::Other(e.to_string()))?;
    let mut v = serde_json::to_value(&load).map_err(|e| EngineError::Other(e.to_string()))?;
    if let Some(o) = v.as_object_mut() {
        o.remove("notes");
        o.insert("dayKwh".into(), json!(load.day_kwh()));
        o.insert("warnings".into(), json!(load.notes.iter().map(|n| n.text()).collect::<Vec<_>>()));
    }
    Ok(v)
}
