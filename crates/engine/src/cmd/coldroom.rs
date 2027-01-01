//! COLDROOM: the cold a cold room needs, and the condensing unit and the unit coolers of the library that give it. The drawing is not changed: EQUIPMENTADD
//! places the models it names.

use cadcraft_doc::{ColdGoods, ColdRoom, Handle, PANEL_CORES, SlabKind, cold_slab_style, middle_of};
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "coldroom";
const PANELS: &str = "coldroompanels";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Cold Room", run).menu(&["Draw", "HVAC", "Cold Room"]).params(
        "{room? (a space's handle: its area, its walls, its height when it is given, and the ceiling and floor panels drawn there) | length? + width? (m), height? (m, default 2.5), inside? (°C, default 2), \
         around? (the air around the room and at its door, °C, default 25), aroundHumidity? (%, default 60), outdoor? (the warmest air at the condensing unit, °C, default 35), \
         panel? (mm, default 100), foam?: polyurethane|polystyrene, floorPanel? (mm; none: a bare slab on the ground), goods?: meat|fish|fruitAndVegetables, \
         goodsPerDay? (kg, default 0), goodsTemp? (°C as they come in, default 10, or 3 K over a freezer's), stored? (kg kept: fruit and vegetables breathe), \
         people? (default 1), presence? (hours a day somebody is in it, the light on, default 0.375), difference? (K between the room and the refrigerant, \
         default 8, 7 in a freezer, 6 for fruit and vegetables), coolers? (how many, 1 to 4; default: the fewest that do)} \
         → {powerKw, dayKwh, runH, panelsKwh, goodsKwh, breathingKwh, airKwh, peopleKwh, lightKwh, fansKwh, volumeM3, panelU, floorU, airChanges, freezer, evaporatingC, \
         refrigerant, condensingUnit: {model, count, givesKw} | null, unitCooler: the same, warnings: [text]}: the drawing is not changed; EQUIPMENTADD places the models named",
    ),
    CommandSpec::new(PANELS, "Cold Room Ceiling and Floor", run_panels).params(
        "{room (a space's handle), height? (m under the ceiling; default: the room's, else 2.5), panel? (mm, the ceiling, default 100), foam?: polyurethane|polystyrene, \
         floorPanel? (mm; none: no floor is laid)} → {ceiling, floor (handles; floor null)}: slabs of sandwich panel over the outline of the room, the ceiling on top of its \
         height, the floor at 0; asked again, those of the room follow what is given",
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

/// The foam asked for, as a place in [`PANEL_CORES`]: polyurethane when nothing is said.
fn foam(cmd: &str, p: &Value) -> Result<usize> {
    let Some(t) = str_param(p, "foam") else { return Ok(0) };
    let starts = |n: &&str| !t.is_empty() && n.to_ascii_lowercase().starts_with(&t.to_ascii_lowercase());
    PANEL_CORES.iter().position(starts).ok_or_else(|| bad(cmd, "`foam` is polyurethane or polystyrene"))
}

fn run_panels(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(PANELS, p, &["room", "height", "panel", "foam", "floorPanel"])?;
    let h = str_param(p, "room").and_then(Handle::parse_hex).ok_or_else(|| bad(PANELS, "`room` is a space's handle"))?;
    let (space, outline) = s.doc()?.space_outline(h).ok_or_else(|| bad(PANELS, "`room` is not a space"))?;
    let core = foam(PANELS, p)?;
    let thick = |key: &str| match super::equipment::number(PANELS, p, key)? {
        Some(mm) if !(20.0..=400.0).contains(&mm) => Err(bad(PANELS, "A panel is 20 to 400 mm thick.")),
        mm => Ok(mm),
    };
    let (ceiling, floor) = (thick("panel")?.unwrap_or(100.0), thick("floorPanel")?);
    let height = super::equipment::number(PANELS, p, "height")?.or(space.options.ceiling_height_m).unwrap_or(2.5);
    if !(1.0..=15.0).contains(&height) {
        return Err(bad(PANELS, "The height of a cold room is 1 to 15 m."));
    }
    let middle = middle_of(&outline).ok_or_else(|| bad(PANELS, "`room` is not a space"))?;
    let mut lay = |kind: SlabKind, mm: f64, top_mm: f64| {
        super::slab::lay_panel(s, (h, middle, &outline), cold_slab_style(kind == SlabKind::Floor, core, mm), kind, top_mm)
    };
    let ceiling = lay(SlabKind::Roof, ceiling, height * 1000.0 + ceiling)?;
    let floor = floor.map(|mm| lay(SlabKind::Floor, mm, 0.0)).transpose()?;
    Ok(json!({ "ceiling": ceiling.hex(), "floor": floor.map(|h| h.hex()) }))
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
    if p.get("floorPanel").is_some() {
        r.floor_mm = number(p, "floorPanel")?;
    }
    r.difference_k = number(p, "difference")?;
    if p.get("foam").is_some() {
        r.panel_core = foam(CMD, p)?;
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
