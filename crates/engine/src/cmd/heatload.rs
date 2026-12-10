//! HEATLOAD: the heating load of each heated room (space) of the drawing, from the walls and openings drawn around it, its height, its
//! fresh air and the drawing's settings (period of construction, climatic zone, outdoor temperature of reference…), which it changes and keeps.

use cadcraft_doc::{BuildPeriod, ClimateZone, DoorKind, Frame, Glazing, HeatLoad, HeatLoadSettings, HeatMethod, HeatRoof, RoomLoad, ValueSource};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "heatload";

const KEYS: &[&str] = &[
    "method",
    "zone",
    "period",
    "joule",
    "outdoorTemp",
    "roof",
    "groundFloor",
    "glazing",
    "frame",
    "door",
    "infiltration",
    "recovery",
    "reheat",
    "unheatedB",
    "wallU",
    "roofU",
    "floorU",
    "windowU",
    "doorU",
    "bridgesU",
    "expressG",
    "labels",
    "reset",
];

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Heating Load", run).menu(&["Draw", "HVAC", "Heating Load"]).params(
        "{method?: envelope|express, zone?: H1|H2|H3, period? (a year, or before1975|from1975|from1978|from1983|from1989|from2001|from2006|from2013), \
         joule? (electric resistance heating), outdoorTemp? (°C of reference), roof?: none|attic|flat, groundFloor? (the floor loses), \
         glazing?: auto|single|doubleOld|doubleLowE|doubleArgon|tripleArgon, frame?: metalBreak|metal|pvc, door?: glazed|insulated|wood|metal, \
         infiltration? (volumes an hour), recovery? (0 to 0.95), reheat? (W/m², 0: none), unheatedB? (0 to 1), \
         wallU? roofU? floorU? windowU? doorU? bridgesU? expressG? (by hand; null: the tables'), labels? (false: the rooms' labels are left), \
         reset? (true: the settings back to their defaults first)} → {settings, coefficients, rooms: [{handle, name, area, height, heightSupposed, \
         volume, insideTemp, deltaT, walls, windows, doors, unheated, roof, floor (m²), wallsW, windowsW, doorsW, unheatedW, roofW, floorW, bridgesW, \
         air (m³/h), airW, reheatW, total (W), perM2}], area, volume, total, unheated}. The settings given are kept in the drawing. U by default: \
         method 3CL-DPE 2021 (order of 31 March 2021), § 3.2 and 3.3.",
    )]
}

fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None => Ok(None),
        Some(v) => v.as_f64().map(Some).ok_or_else(|| bad(CMD, format!("{key} is a number."))),
    }
}

/// A value given by hand, or `null` for the tables'.
fn typed(p: &Value, key: &str, into: &mut Option<f64>) -> Result<()> {
    match p.get(key) {
        None => {}
        Some(Value::Null) => *into = None,
        Some(v) => *into = Some(v.as_f64().ok_or_else(|| bad(CMD, format!("{key} is a number or null.")))?),
    }
    Ok(())
}

fn word<T>(p: &Value, key: &str, parse: impl Fn(&str) -> Option<T>) -> Result<Option<T>> {
    match p.get(key) {
        None => Ok(None),
        Some(v) => {
            let t = v.as_str().ok_or_else(|| bad(CMD, format!("{key} is a word.")))?;
            parse(t).map(Some).ok_or_else(|| bad(CMD, format!("{key}: {t} is not known.")))
        }
    }
}

/// The settings `p` gives, over `s`.
pub fn settings_from(p: &Value, mut s: HeatLoadSettings) -> Result<HeatLoadSettings> {
    reject_unknown_params(CMD, p, KEYS)?;
    if bool_or(p, "reset", false) {
        s = HeatLoadSettings::default();
    }
    if let Some(m) = word(p, "method", |t| match t.to_ascii_lowercase().as_str() {
        "envelope" => Some(HeatMethod::Envelope),
        "express" => Some(HeatMethod::Express),
        _ => None,
    })? {
        s.method = m;
    }
    if let Some(z) = word(p, "zone", ClimateZone::parse)? {
        s.zone = z;
    }
    if let Some(v) = p.get("period") {
        let t = match v {
            Value::Number(n) => n.to_string(),
            _ => v.as_str().unwrap_or_default().to_string(),
        };
        s.period = BuildPeriod::parse(&t).ok_or_else(|| bad(CMD, format!("period: {t} is not known.")))?;
    }
    s.joule = bool_or(p, "joule", s.joule);
    s.ground_floor = bool_or(p, "groundFloor", s.ground_floor);
    if let Some(r) = word(p, "roof", |t| match t.to_ascii_lowercase().as_str() {
        "none" => Some(HeatRoof::None),
        "attic" => Some(HeatRoof::Attic),
        "flat" => Some(HeatRoof::Flat),
        _ => None,
    })? {
        s.roof = r;
    }
    if let Some(g) = word(p, "glazing", |t| if t.eq_ignore_ascii_case("auto") { Some(None) } else { Glazing::parse(t).map(Some) })? {
        s.glazing = g;
    }
    if let Some(f) = word(p, "frame", Frame::parse)? {
        s.frame = f;
    }
    if let Some(d) = word(p, "door", DoorKind::parse)? {
        s.door = d;
    }
    for (key, into) in [
        ("outdoorTemp", &mut s.outdoor_c),
        ("infiltration", &mut s.infiltration_ach),
        ("recovery", &mut s.recovery),
        ("reheat", &mut s.reheat_w_m2),
        ("unheatedB", &mut s.unheated_b),
    ] {
        if let Some(v) = number(p, key)? {
            *into = v;
        }
    }
    typed(p, "wallU", &mut s.wall_u)?;
    typed(p, "roofU", &mut s.roof_u)?;
    typed(p, "floorU", &mut s.floor_u)?;
    typed(p, "windowU", &mut s.window_u)?;
    typed(p, "doorU", &mut s.door_u)?;
    typed(p, "bridgesU", &mut s.bridges_u)?;
    typed(p, "expressG", &mut s.express_g)?;
    s.validate().map_err(|e| bad(CMD, e.to_string()))?;
    Ok(s)
}

fn room_value(r: &RoomLoad) -> Value {
    json!({
        "handle": r.handle.hex(), "name": r.name, "area": r.area_m2, "height": r.height_m, "heightSupposed": r.height_supposed,
        "volume": r.volume_m3, "insideTemp": r.inside_c, "deltaT": r.delta_t,
        "walls": r.walls_m2, "windows": r.windows_m2, "doors": r.doors_m2, "unheated": r.unheated_m2, "roof": r.roof_m2, "floor": r.floor_m2,
        "wallsW": r.walls_w, "windowsW": r.windows_w, "doorsW": r.doors_w, "unheatedW": r.unheated_w, "roofW": r.roof_w, "floorW": r.floor_w,
        "bridgesW": r.bridges_w, "air": r.air_m3h, "airW": r.air_w, "reheatW": r.reheat_w, "total": r.total_w, "perM2": r.w_per_m2(),
    })
}

/// The result of a calculation as a command returns it.
pub fn load_value(h: &HeatLoad) -> Value {
    json!({
        "settings": h.settings, "coefficients": h.coefficients, "rooms": h.rooms.iter().map(room_value).collect::<Vec<_>>(),
        "area": h.area_m2, "volume": h.volume_m3, "total": h.total_w, "unheated": h.unheated,
    })
}

fn source(s: ValueSource) -> &'static str {
    match s {
        ValueSource::Table => "table",
        ValueSource::Estimate => "estimate, to check",
        ValueSource::Typed => "typed",
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let current = s.doc()?.heat_load.clone();
    let settings = settings_from(p, current.clone())?;
    let load = s.doc()?.heat_load(&settings).map_err(|e| bad(CMD, e.to_string()))?;
    let labels = bool_or(p, "labels", true);
    // What changes: the settings kept, and the load written on each room's label.
    let mut relabel = Vec::new();
    if labels {
        let d = s.doc()?;
        for e in d.model.iter() {
            let Some((mut sp, _)) = d.space_outline(e.handle) else { continue };
            let w = load.rooms.iter().find(|r| r.handle == e.handle).map(|r| r.total_w.round());
            if sp.options.heat_w != w {
                sp.options.heat_w = w;
                relabel.push((e.handle, sp));
            }
        }
    }
    if settings != current || !relabel.is_empty() {
        let d = s.doc_mut()?;
        d.heat_load = settings;
        for (h, sp) in &relabel {
            d.regenerate_space(*h, sp).map_err(|e| EngineError::Other(e.to_string()))?;
        }
    }
    if load.rooms.is_empty() {
        s.echo("No heated room: draw the rooms with Space (Draw > HVAC > Space).");
    }
    let c = &load.coefficients;
    if load.settings.method == HeatMethod::Express {
        s.echo(format!("Express method: G {:.2} W/(m³.K) ({})", c.express_g.value, source(c.express_g.source)));
    } else {
        s.echo(format!(
            "U walls {:.2} ({}), roof {:.2}, floor {:.2}, windows {:.2}, doors {:.2} W/(m².K)",
            c.wall.value,
            source(c.wall.source),
            c.roof.value,
            c.floor.value,
            c.window.value,
            c.door.value
        ));
        s.echo(format!("Thermal bridges +{:.2} W/(m².K) ({})", c.bridges.value, source(c.bridges.source)));
    }
    for r in &load.rooms {
        s.echo(format!("{}: {:.0} W, {:.0} W/m²{}", r.name, r.total_w, r.w_per_m2(), if r.height_supposed { " (height supposed)" } else { "" }));
    }
    s.echo(format!("Heating load: {:.0} W for {:.1} m² at {:.0} °C outside", load.total_w, load.area_m2, load.settings.outdoor_c));
    Ok(load_value(&load))
}
