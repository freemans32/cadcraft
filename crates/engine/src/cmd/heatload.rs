//! HEATLOAD: the heating load of each heated room (space) of the drawing, from the walls and openings drawn around it, its height, its
//! fresh air and the drawing's settings (period of construction, climatic zone, outdoor temperature of reference…), which it changes and keeps.

use cadcraft_doc::{
    BuildPeriod, ClimateZone, CoolLoad, DoorKind, EmitterKind, FloorOver, Frame, Glazing, HeatLoad, HeatLoadSettings, HeatMethod, HeatRoof,
    Insulation, RoomCooling, RoomLoad, Shading, ValueSource,
};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "heatload";
const COOL: &str = "coolload";
const REPORT: &str = "heatreport";

const KEYS: &[&str] = &[
    "method",
    "zone",
    "period",
    "joule",
    "outdoorTemp",
    "department",
    "altitude",
    "baseTemps",
    "roof",
    "groundFloor",
    "glazing",
    "frame",
    "door",
    "infiltration",
    "recovery",
    "recoveryUnit",
    "reheat",
    "unheatedB",
    "emitter",
    "flowTemp",
    "returnTemp",
    "wallU",
    "roofU",
    "floorU",
    "windowU",
    "doorU",
    "bridgesU",
    "expressG",
    "labels",
    "reset",
    "latitude",
    "north",
    "month",
    "outdoorMax",
    "dailyRange",
    "outdoorRh",
    "insideRh",
    "solarFactor",
    "shading",
    "absorptance",
    "personSensible",
    "personLatent",
    "lighting",
    "equipment",
    "occupiedFrom",
    "occupiedTo",
    "storage",
    "inertia",
    "floorOver",
    "innerU",
    "wallUForAll",
    "airAdded",
    "insulation",
    "unitKind",
    "unitFluid",
];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Heating Load", run).menu(&["Draw", "HVAC", "Heating Load"]).params(
        "{method?: envelope|express|detailed (wall by wall, the thermal bridges junction by junction and Uw worked out), insulation?: \
         none|inside|outside (where the walls' insulation is, for the detailed bridges), zone?: H1|H2|H3, department? (code of the site's department, \
         33, 2A: sets its zone; null: none), altitude? (m), baseTemps? (your table of base temperatures, lines `department;letter` and \
         `letter;altitude up to;°C`: sets outdoorTemp from the department and altitude), period? (a year, or before1975|from1975|from1978|from1983|from1989|from2001|from2006|from2013), \
         joule? (electric resistance heating), outdoorTemp? (°C of reference; null: not given, see supposed), roof?: none (a heated level above)|attic|flat, groundFloor? (the floor loses) (null: not chosen, see notCounted), floorOver?: outside|crawlSpace|ground (what that floor stands over: its U is then Ue of the 3CL-DPE method, § 3.2.2), \
         glazing?: auto|single|doubleOld|doubleLowE|doubleArgon|tripleArgon, frame?: metalBreak|metal|pvc, door?: glazed|insulated|wood|metal, \
         infiltration? (volumes an hour), recovery? (0 to 0.95, typed; null: that of the only double-flow unit drawn, 0 without one), recoveryUnit? (the name of the double-flow unit whose recovery is taken, among several; null: none chosen), airAdded? (with recovery, true: the air that leaks in is added to the fresh air; false: the larger of the two, the default), reheat? (W/m², 0: none), unheatedB? (0 to 1), emitter?: radiators|underfloor|units|electric (a room can have its own: spaceedit emitter), flowTemp? returnTemp? (°C of the water, default 45/40), \
         wallU? wallUForAll? (true: wallU for the walls whose style's layers are known too) innerU? (inner walls whose layers are not known) roofU? floorU? windowU? doorU? bridgesU? expressG? (by hand; null: the tables'), labels? (false: the rooms' labels are left), \
         reset? (true: the settings back to their defaults first)} → {settings, coefficients, rooms: [{handle, name, area, height, heightSupposed, \
         volume, insideTemp, deltaT, walls, windows, doors, unheated, roof, floor (m²), wallsFromStyles (m² whose U comes from their style's layers), wallsW, windowsW, doorsW, unheatedW, cooler (m² of walls to rooms heated less), coolerW, roofW, floorW, bridgesW, \
         air (m³/h), airW, reheatW, total (W), perM2, dwelling, emitter: {radiatorsDt50W (catalogue power at ΔT 50 K), floorWM2, floorSurfaceC, enough}}], area, volume, total (the rooms added up), building (W, without what the rooms give each other), totalByAir: {larger, added} (W, the larger of the fresh air and the leaks, or both), \
         unheated, dwellings: [{name, rooms, areaM2, totalW}], notCounted: [roof|floor] (left out because neither roof nor groundFloor was given), supposed: [outdoorTemp] (never given), floorUe?: {u, ratio (2S/P, m)}, parts: [{kind: outerWall|unheatedWall|coolerWall|roof|floor|window|door, style (its layers), frame, glazing, door, own, u, \
         source: layers|typed|period (the tables for the period: nothing says how the part is made)|chosen|estimate, areaM2, watts}], periodUse: {parts, bridges, express} (what period still decides), bareZones: [{at, areaM2, wallsM2}] (closed zones without a room, \
         whose walls are counted as outer walls: SPACEDETECT's `at` makes a room of one), recoveryFrom (the unit whose recovery is counted, or null)}. The settings given are kept in the drawing. U by default: \
         method 3CL-DPE 2021 (order of 31 March 2021), § 3.2 and 3.3. Takes COOLLOAD's settings as well.",
        ),
        CommandSpec::new(COOL, "Cooling Load", run_cool).menu(&["Draw", "HVAC", "Cooling Load"]).params(
            "{HEATLOAD's settings (walls, windows, doors, roof, air), latitude? (degrees north), north? (direction of north on the plan, degrees \
             counter-clockwise from x; 90: up), month? (1 to 12), outdoorMax? (°C at the hottest hour; null: not given), dailyRange? (K), outdoorRh? insideRh? (0 to 1), \
             solarFactor? (g of the windows with their protection; null: the glazing's times the shading's), shading?: none|inner|outer, \
             absorptance? (0 to 1), personSensible? personLatent? (W each), lighting? equipment? (W/m²), occupiedFrom? occupiedTo? (solar hours), \
             storage? (share of the sun that is load at once), inertia?: light|medium|heavy (sets storage: 1, 0.8, 0.65), unitKind?: cassette|ducted|wall|ceiling|floor (the indoor unit proposed), unitFluid?: refrigerant|twoPipes|fourPipes (what it is fed with; water: a fan coil), labels?, reset?} → {rooms: [{handle, name, area, insideTemp, peakHour, peakSensible, \
             peakLatent, peak (W), perM2, solar, envelope, people, lighting, equipment, air, latent (W at the peak), unit (the smallest model of unitKind that covers the room's cold and heat, or null), unitHeatingUnknown (true: the model does not say what it heats, the winter was not checked)}], outdoor: {cooling, heating (W), unit (the smallest split outdoor unit, or chiller for fan coils, covering both, or null)}, dwellings: [{name, rooms, peakHour, cooling, \
         heating, unit}] (each dwelling's rooms added up hour by hour, and its own outdoor unit), hours: [[hour, W]], peakHour, \
             peak (W, the building's), peakByInertia: {light, medium, heavy} (W), sumOfPeaks, area, solarFactor, uncooled, notCounted: [roof] (when roof was never given), supposed: [outdoorMax] (never given)}. Hours are solar hours, 7 to 20, on the 21st of the month; clear sky.",
        ),
        CommandSpec::new(REPORT, "Heat Load Report", run_report).menu(&["Draw", "HVAC", "Heat Load Report"]).params(
            "{path (an .xlsx file to write), title? (what the report is about), lang? (fr, else English), and HEATLOAD's settings, the drawing's by default} → \
             {path, total, building (W, heating), peak (W, cooling), rooms}: a workbook with the results, every assumption and where it comes from \
             (given, supposed, a table, an estimate), and the loads room by room. The drawing is not changed.",
        ),
    ]
}

fn number(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None => Ok(None),
        Some(v) => v.as_f64().map(Some).ok_or_else(|| bad(cmd, format!("{key} is a number."))),
    }
}

/// A value given by hand, or `null` for the tables'.
fn typed(cmd: &str, p: &Value, key: &str, into: &mut Option<f64>) -> Result<()> {
    match p.get(key) {
        None => {}
        Some(Value::Null) => *into = None,
        Some(v) => *into = Some(v.as_f64().ok_or_else(|| bad(cmd, format!("{key} is a number or null.")))?),
    }
    Ok(())
}

fn word<T>(cmd: &str, p: &Value, key: &str, parse: impl Fn(&str) -> Option<T>) -> Result<Option<T>> {
    match p.get(key) {
        None => Ok(None),
        Some(v) => {
            let t = v.as_str().ok_or_else(|| bad(cmd, format!("{key} is a word.")))?;
            parse(t).map(Some).ok_or_else(|| bad(cmd, format!("{key}: {t} is not known.")))
        }
    }
}

/// The outdoor temperatures `p` gives; `null` goes back to the ones supposed.
fn outdoor(cmd: &str, p: &Value, s: &mut HeatLoadSettings) -> Result<()> {
    let start = HeatLoadSettings::default();
    if p.get("outdoorTemp").is_some_and(Value::is_null) {
        (s.outdoor_c, s.outdoor_chosen) = (start.outdoor_c, false);
    } else if let Some(t) = number(cmd, p, "outdoorTemp")? {
        (s.outdoor_c, s.outdoor_chosen) = (t, true);
    }
    let c = &mut s.cooling;
    if p.get("outdoorMax").is_some_and(Value::is_null) {
        (c.outdoor_max_c, c.outdoor_chosen) = (start.cooling.outdoor_max_c, false);
    } else if let Some(t) = number(cmd, p, "outdoorMax")? {
        (c.outdoor_max_c, c.outdoor_chosen) = (t, true);
    }
    Ok(())
}

/// What `p` says is above and below the rooms; `null` goes back to not chosen.
fn above_and_below(cmd: &str, p: &Value, s: &mut HeatLoadSettings) -> Result<()> {
    match p.get("groundFloor") {
        None => {}
        Some(Value::Null) => (s.ground_floor, s.floor_chosen) = (false, false),
        Some(_) => (s.ground_floor, s.floor_chosen) = (bool_or(p, "groundFloor", s.ground_floor), true),
    }
    if let Some(over) = word(cmd, p, "floorOver", |t| match t.to_ascii_lowercase().as_str() {
        "outside" => Some(FloorOver::Outside),
        "crawlspace" => Some(FloorOver::CrawlSpace),
        "ground" => Some(FloorOver::Ground),
        _ => None,
    })? {
        s.floor_over = over;
        if p.get("groundFloor").is_none() {
            (s.ground_floor, s.floor_chosen) = (true, true);
        }
    }
    if p.get("roof").is_some_and(Value::is_null) {
        (s.roof, s.roof_chosen) = (HeatRoof::None, false);
    } else if let Some(r) = word(cmd, p, "roof", |t| match t.to_ascii_lowercase().as_str() {
        "none" => Some(HeatRoof::None),
        "attic" => Some(HeatRoof::Attic),
        "flat" => Some(HeatRoof::Flat),
        _ => None,
    })? {
        (s.roof, s.roof_chosen) = (r, true);
    }
    Ok(())
}

/// The `recovery` and the `recoveryUnit` of the load: a value typed, that of a unit, or that of the drawing.
fn recovery_from(cmd: &str, p: &Value, s: &mut HeatLoadSettings) -> Result<()> {
    match p.get("recovery") {
        None => {}
        Some(Value::Null) => (s.recovery, s.recovery_chosen) = (0.0, false),
        Some(_) => {
            (s.recovery, s.recovery_chosen) = (number(cmd, p, "recovery")?.unwrap_or(0.0), true);
            s.recovery_unit = None;
        }
    }
    match p.get("recoveryUnit") {
        None => {}
        Some(Value::Null) => s.recovery_unit = None,
        Some(v) => s.recovery_unit = Some(v.as_str().ok_or_else(|| bad(cmd, "recoveryUnit is the name of a unit."))?.to_string()),
    }
    Ok(())
}

/// A figure typed for the air leaking in is kept; `null` gives that of the period back.
fn infiltration_from(cmd: &str, p: &Value, s: &mut HeatLoadSettings) -> Result<()> {
    if p.get("infiltration").is_some_and(Value::is_null) {
        s.infiltration_by_period = true;
    } else if let Some(v) = number(cmd, p, "infiltration")? {
        (s.infiltration_ach, s.infiltration_by_period) = (v, false);
    }
    Ok(())
}

/// The settings `p` gives, over `s`.
pub fn settings_from(cmd: &str, p: &Value, mut s: HeatLoadSettings) -> Result<HeatLoadSettings> {
    reject_unknown_params(cmd, p, KEYS)?;
    if bool_or(p, "reset", false) {
        s = HeatLoadSettings::default();
    }
    if let Some(m) = word(cmd, p, "method", |t| match t.to_ascii_lowercase().as_str() {
        "envelope" => Some(HeatMethod::Envelope),
        "express" => Some(HeatMethod::Express),
        "detailed" => Some(HeatMethod::Detailed),
        _ => None,
    })? {
        s.method = m;
    }
    if let Some(i) = word(cmd, p, "insulation", |t| match t.to_ascii_lowercase().as_str() {
        "none" => Some(Insulation::None),
        "inside" => Some(Insulation::Inside),
        "outside" => Some(Insulation::Outside),
        _ => None,
    })? {
        s.insulation = i;
    }
    if p.get("department").is_some_and(Value::is_null) {
        s.department = None;
    } else if let Some(d) = word(cmd, p, "department", cadcraft_doc::department)? {
        (s.zone, s.department) = (d.climate_zone(), Some(d.code.to_string()));
    }
    if let Some(a) = number(cmd, p, "altitude")? {
        if !(-500.0..=5000.0).contains(&a) {
            return Err(bad(cmd, "altitude is -500 to 5000 m."));
        }
        s.altitude_m = a;
    }
    if let Some(z) = word(cmd, p, "zone", ClimateZone::parse)? {
        s.zone = z;
    }
    if let Some(v) = p.get("period") {
        let t = match v {
            Value::Number(n) => n.to_string(),
            _ => v.as_str().unwrap_or_default().to_string(),
        };
        s.period = BuildPeriod::parse(&t).ok_or_else(|| bad(cmd, format!("period: {t} is not known.")))?;
    }
    s.joule = bool_or(p, "joule", s.joule);
    above_and_below(cmd, p, &mut s)?;
    outdoor(cmd, p, &mut s)?;
    if let Some(g) = word(cmd, p, "glazing", |t| if t.eq_ignore_ascii_case("auto") { Some(None) } else { Glazing::parse(t).map(Some) })? {
        s.glazing = g;
    }
    if let Some(f) = word(cmd, p, "frame", Frame::parse)? {
        s.frame = f;
    }
    if let Some(d) = word(cmd, p, "door", DoorKind::parse)? {
        s.door = d;
    }
    if let Some(k) = word(cmd, p, "emitter", |t| match t.to_ascii_lowercase().as_str() {
        "radiators" => Some(EmitterKind::Radiators),
        "underfloor" => Some(EmitterKind::Underfloor),
        "units" => Some(EmitterKind::Units),
        "electric" => Some(EmitterKind::Electric),
        _ => None,
    })? {
        s.emitters.kind = k;
    }
    for (key, into) in [
        ("reheat", &mut s.reheat_w_m2),
        ("unheatedB", &mut s.unheated_b),
        ("flowTemp", &mut s.emitters.flow_c),
        ("returnTemp", &mut s.emitters.return_c),
    ] {
        if let Some(v) = number(cmd, p, key)? {
            *into = v;
        }
    }
    infiltration_from(cmd, p, &mut s)?;
    recovery_from(cmd, p, &mut s)?;
    if let Some(t) = p.get("baseTemps") {
        let t = t.as_str().ok_or_else(|| bad(cmd, "baseTemps is a text."))?;
        let code = s.department.clone().ok_or_else(|| bad(cmd, "baseTemps needs the site's department."))?;
        if p.get("outdoorTemp").is_none() {
            s.outdoor_c = cadcraft_doc::base_temperature(t, &code, s.altitude_m).map_err(|e| bad(cmd, e))?;
            s.outdoor_chosen = true;
        }
    }
    typed(cmd, p, "wallU", &mut s.wall_u)?;
    s.wall_u_for_all = bool_or(p, "wallUForAll", s.wall_u_for_all);
    typed(cmd, p, "innerU", &mut s.inner_u)?;
    s.air_added = bool_or(p, "airAdded", s.air_added);
    typed(cmd, p, "roofU", &mut s.roof_u)?;
    typed(cmd, p, "floorU", &mut s.floor_u)?;
    typed(cmd, p, "windowU", &mut s.window_u)?;
    typed(cmd, p, "doorU", &mut s.door_u)?;
    typed(cmd, p, "bridgesU", &mut s.bridges_u)?;
    typed(cmd, p, "expressG", &mut s.express_g)?;
    let c = &mut s.cooling;
    // `north: null` goes back to the north of the drawing.
    match p.get("north") {
        Some(v) if v.is_null() => c.north_typed = false,
        Some(_) => c.north_typed = true,
        None => {}
    }
    for (key, into) in [
        ("latitude", &mut c.latitude_deg),
        ("north", &mut c.north_deg),
        ("dailyRange", &mut c.daily_range_k),
        ("outdoorRh", &mut c.outdoor_rh),
        ("insideRh", &mut c.inside_rh),
        ("absorptance", &mut c.absorptance),
        ("personSensible", &mut c.person_sensible_w),
        ("personLatent", &mut c.person_latent_w),
        ("lighting", &mut c.lighting_w_m2),
        ("equipment", &mut c.equipment_w_m2),
        ("storage", &mut c.storage),
    ] {
        if key == "north" && p.get(key).is_some_and(Value::is_null) {
            continue;
        }
        if let Some(v) = number(cmd, p, key)? {
            *into = v;
        }
    }
    for (key, into) in [("month", &mut c.month), ("occupiedFrom", &mut c.occupied_from), ("occupiedTo", &mut c.occupied_to)] {
        if let Some(v) = number(cmd, p, key)? {
            if !(v.is_finite() && v.fract() == 0.0 && (0.0..=24.0).contains(&v)) {
                return Err(bad(cmd, format!("{key} is a whole number of 0 to 24.")));
            }
            *into = v as u32;
        }
    }
    // The building's inertia sets the share of the sun that is load at once, unless `storage` gives it.
    if p.get("storage").is_none()
        && let Some(share) = word(cmd, p, "inertia", |t| match t.to_ascii_lowercase().as_str() {
            "light" => Some(1.0),
            "medium" => Some(0.8),
            "heavy" => Some(0.65),
            _ => None,
        })?
    {
        c.storage = share;
    }
    typed(cmd, p, "solarFactor", &mut c.solar_factor)?;
    if let Some(sh) = word(cmd, p, "shading", Shading::parse)? {
        c.shading = sh;
    }
    if let Some(k) = word(cmd, p, "unitKind", |t| match t.to_ascii_lowercase().as_str() {
        "cassette" => Some(cadcraft_doc::EquipmentKind::Cassette),
        "ducted" => Some(cadcraft_doc::EquipmentKind::Ducted),
        "wall" => Some(cadcraft_doc::EquipmentKind::WallUnit),
        "ceiling" => Some(cadcraft_doc::EquipmentKind::CeilingUnit),
        "floor" => Some(cadcraft_doc::EquipmentKind::FloorUnit),
        _ => None,
    })? {
        c.unit_kind = k;
    }
    if let Some(f) = word(cmd, p, "unitFluid", cadcraft_doc::UnitFluid::parse)? {
        c.unit_fluid = f;
    }
    s.validate().map_err(|e| bad(cmd, e.to_string()))?;
    Ok(s)
}

fn room_value(r: &RoomLoad) -> Value {
    json!({
        "handle": r.handle.hex(), "name": r.name, "area": r.area_m2, "height": r.height_m, "heightSupposed": r.height_supposed,
        "volume": r.volume_m3, "insideTemp": r.inside_c, "deltaT": r.delta_t,
        "walls": r.walls_m2, "wallsFromStyles": r.walls_from_styles_m2, "windows": r.windows_m2, "doors": r.doors_m2, "unheated": r.unheated_m2, "cooler": r.cooler_m2, "coolerW": r.cooler_w, "roof": r.roof_m2, "floor": r.floor_m2,
        "wallsW": r.walls_w, "windowsW": r.windows_w, "doorsW": r.doors_w, "unheatedW": r.unheated_w, "roofW": r.roof_w, "floorW": r.floor_w,
        "bridgesW": r.bridges_w, "air": r.air_m3h, "airW": r.air_w, "reheatW": r.reheat_w, "total": r.total_w, "perM2": r.w_per_m2(),
        "dwelling": r.dwelling, "emitter": r.emitter, "ownEmitter": r.own_emitter,
    })
}

/// The result of a calculation as a command returns it.
pub fn load_value(h: &HeatLoad) -> Value {
    let mut v = json!({
        "settings": h.settings, "coefficients": h.coefficients, "rooms": h.rooms.iter().map(room_value).collect::<Vec<_>>(),
        "area": h.area_m2, "volume": h.volume_m3, "total": h.total_w, "building": h.building_w(),
        "totalByAir": json!({ "larger": h.by_air().0, "added": h.by_air().1 }), "unheated": h.unheated, "dwellings": h.dwellings, "slabs": h.slabs, "openings": h.openings, "notCounted": not_counted(h),
        "supposed": if h.settings.outdoor_supposed() { vec!["outdoorTemp"] } else { Vec::new() }, "floorUe": h.floor_ue.map(|(u, ratio, own)| json!({ "u": u, "ratio": ratio, "ownU": own })),
    });
    v["parts"] = json!(h.parts);
    v["periodUse"] = json!(h.period_use());
    v["bareZones"] = h.bare_zones.iter().map(|z| json!({ "at": [z.at.x, z.at.y], "areaM2": z.area_m2, "wallsM2": z.walls_m2 })).collect();
    v["recoveryFrom"] = json!(h.recovery_from);
    v
}

/// What a load leaves out because nobody said whether it loses, as commands name it.
fn not_counted(s: &HeatLoad) -> Vec<&'static str> {
    let (roof, floor) = s.not_counted();
    [(roof, "roof"), (floor, "floor")].into_iter().filter_map(|(left, name)| left.then_some(name)).collect()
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
    let settings = settings_from(CMD, p, current.clone())?;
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
        let away = s.doc()?.only_attached_holds(&[cadcraft_doc::SPACE_APP]);
        s.echo(if away { super::IN_THE_STOREYS } else { "No heated room: draw the rooms with Space (Draw > HVAC > Space)." });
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
    for x in &load.openings {
        let what = if x.door.is_some() { "Doors" } else { "Windows" };
        s.echo(format!("{what} with their own values: U {:.2} W/(m².K) ({}), {:.1} m²", x.u, source(x.source), x.area_m2));
    }
    for x in &load.slabs {
        let what = if x.roof { "Roof" } else { "Lowest floor" };
        s.echo(format!("{what}: U {:.2} W/(m².K) from the layers of {} ({:.1} m²)", x.u, x.style, x.area_m2));
    }
    for r in &load.rooms {
        s.echo(format!("{}: {:.0} W, {:.0} W/m²{}", r.name, r.total_w, r.w_per_m2(), if r.height_supposed { " (height supposed)" } else { "" }));
    }
    let supposed = if load.settings.outdoor_supposed() { " (temperature supposed: give outdoorTemp)" } else { "" };
    s.echo(format!("Heating load: {:.0} W for {:.1} m² at {:.0} °C outside{supposed}", load.total_w, load.area_m2, load.settings.outdoor_c));
    for z in &load.bare_zones {
        s.echo(format!("{:.0} m² of walls give onto a closed zone without a room ({:.0} m²): counted as the outside", z.walls_m2, z.area_m2));
    }
    let left = not_counted(&load);
    if !left.is_empty() {
        s.echo(format!("Not counted: {} (say what is above and below the rooms: roof, groundFloor)", left.join(", ")));
    }
    Ok(load_value(&load))
}

fn cooling_value(r: &RoomCooling) -> Value {
    let p = &r.peak;
    json!({
        "handle": r.handle.hex(), "name": r.name, "area": r.area_m2, "insideTemp": r.inside_c, "peakHour": p.hour,
        "peakSensible": p.sensible_w(), "peakLatent": p.latent_w, "peak": p.total_w(), "perM2": r.w_per_m2(),
        "solar": p.solar_w, "envelope": p.envelope_w, "people": p.people_w, "lighting": p.lighting_w, "equipment": p.equipment_w,
        "air": p.air_w, "latent": p.latent_w,
    })
}

/// The result of a cooling calculation as a command returns it.
pub fn cool_value(c: &CoolLoad, storage: f64, units: &[Option<cadcraft_doc::EquipmentModel>]) -> Value {
    let rooms: Vec<Value> = c
        .rooms
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut v = cooling_value(r);
            let unit = units.get(i).and_then(Option::as_ref);
            v["unit"] = json!(unit.map(|m| &m.name));
            v["unitHeatingUnknown"] = json!(unit.is_some_and(|m| m.heating_kw.is_none()));
            v
        })
        .collect();
    let by_inertia = json!({ "light": c.peak_storing(storage, 1.0), "medium": c.peak_storing(storage, 0.8), "heavy": c.peak_storing(storage, 0.65) });
    json!({
        "rooms": rooms, "hours": c.hours, "peakHour": c.peak_hour, "peak": c.peak_w,
        "sumOfPeaks": c.sum_of_peaks_w, "peakByInertia": by_inertia, "area": c.area_m2, "solarFactor": c.solar_factor, "uncooled": c.uncooled,
    })
}

/// COOLLOAD: each cooled room's cooling load hour by hour, its peak written on its label, and the building's peak.
fn run_cool(s: &mut Session, p: &Value) -> Result<Value> {
    let current = s.doc()?.heat_load.clone();
    let settings = settings_from(COOL, p, current.clone())?;
    let storage = settings.cooling.storage;
    let load = s.doc()?.cool_load(&settings).map_err(|e| bad(COOL, e.to_string()))?;
    // The indoor unit proposed for each room: the smallest of the kind chosen that covers its cold and its heat.
    let fluid = settings.cooling.unit_fluid;
    let (units, outdoor, dwellings): (Vec<Option<cadcraft_doc::EquipmentModel>>, Value, Value) = {
        let d = s.doc()?;
        let models = d.available_equipment_models();
        let heat = d.heat_load(&settings).map_err(|e| bad(COOL, e.to_string()))?;
        let units: Vec<Option<cadcraft_doc::EquipmentModel>> = load
            .rooms
            .iter()
            .map(|r| {
                // A room that chose other emitters is proposed its unit for the cold alone.
                let fed = |h: &&cadcraft_doc::RoomLoad| h.handle == r.handle && h.own_emitter.is_none_or(|k| k == EmitterKind::Units);
                let heat_w = heat.rooms.iter().find(fed).map_or(0.0, |h| h.total_w);
                cadcraft_doc::unit_for(&models, (settings.cooling.unit_kind, fluid), r.peak.total_w(), heat_w)
            })
            .collect();
        // The outdoor group: the building's peak of cold (the rooms do not all peak together) and its whole heating load.
        let group = cadcraft_doc::unit_for(&models, (fluid.outdoor_kind(), fluid), load.peak_w, heat.units_w(None));
        // A dwelling has its own outdoor unit: its peak and its heating load.
        let dwellings: Vec<Value> = load
            .dwellings
            .iter()
            .map(|dw| {
                let heating = heat.units_w(Some(&dw.name));
                let unit = cadcraft_doc::unit_for(&models, (fluid.outdoor_kind(), fluid), dw.peak_w, heating).map(|m| m.name);
                json!({ "name": dw.name, "rooms": dw.rooms, "peakHour": dw.peak_hour, "cooling": dw.peak_w, "heating": heating, "unit": unit })
            })
            .collect();
        (units, json!({ "cooling": load.peak_w, "heating": heat.units_w(None), "unit": group.map(|m| m.name) }), json!(dwellings))
    };
    // The sun on the roof is a load as well: said when nobody chose what is above the rooms.
    let roof_left: Vec<&str> = if settings.roof == HeatRoof::None && !settings.roof_chosen { vec!["roof"] } else { Vec::new() };
    if !roof_left.is_empty() {
        s.echo("Not counted: roof (say what is above the rooms: roof)");
    }
    let outdoor_left: Vec<&str> = if settings.cooling.outdoor_supposed() { vec!["outdoorMax"] } else { Vec::new() };
    if !outdoor_left.is_empty() {
        s.echo(format!("Outdoor temperature supposed: {:.0} °C (give that of the site: outdoorMax)", settings.cooling.outdoor_max_c));
    }
    let mut relabel = Vec::new();
    if bool_or(p, "labels", true) {
        let d = s.doc()?;
        for e in d.model.iter() {
            let Some((mut sp, _)) = d.space_outline(e.handle) else { continue };
            let w = load.rooms.iter().find(|r| r.handle == e.handle).map(|r| r.peak.total_w().round());
            if sp.options.cool_w != w {
                sp.options.cool_w = w;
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
        s.echo("No cooled room: draw the rooms with Space (Draw > HVAC > Space).");
    }
    for r in &load.rooms {
        s.echo(format!("{}: {:.0} W at {} h ({:.0} W latent), {:.0} W/m²", r.name, r.peak.total_w(), r.peak.hour, r.peak.latent_w, r.w_per_m2()));
    }
    s.echo(format!(
        "Cooling load of the building: {:.0} W at {} h (the rooms' peaks add up to {:.0} W)",
        load.peak_w, load.peak_hour, load.sum_of_peaks_w
    ));
    if let Some(u) = outdoor["unit"].as_str() {
        s.echo(format!("Outdoor group: {u}"));
    }
    let winter = units.iter().flatten().filter(|m| m.heating_kw.is_none()).count();
    if winter > 0 {
        s.echo(format!("Units proposed whose heating power is not known: {winter}. The winter is not checked for them."));
    }
    let mut v = cool_value(&load, storage, &units);
    v["notCounted"] = json!(roof_left);
    v["supposed"] = json!(outdoor_left);
    v["outdoor"] = outdoor;
    v["dwellings"] = dwellings;
    Ok(v)
}

/// HEATREPORT: the heating and cooling loads as a workbook, with their assumptions; the drawing is not changed.
fn run_report(s: &mut Session, p: &Value) -> Result<Value> {
    let mut own = p.clone();
    let mut text = |key: &str| own.as_object_mut().and_then(|o| o.remove(key)).and_then(|v| v.as_str().map(|t| t.trim().to_string()));
    let (path, title, lang) = (text("path"), text("title").unwrap_or_default(), text("lang").unwrap_or_default());
    let path =
        path.filter(|x| !x.is_empty() && x.len() <= 1024 && !x.contains('\0')).ok_or_else(|| bad(REPORT, "`path` is the .xlsx file to write"))?;
    let path = std::path::Path::new(&path);
    if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx")) {
        return Err(bad(REPORT, "`path` is an .xlsx file"));
    }
    let d = s.doc()?;
    let settings = settings_from(REPORT, &own, d.heat_load.clone())?;
    let no = |e: cadcraft_doc::DocError| bad(REPORT, e.to_string());
    let (heat, cool) = (d.heat_load(&settings).map_err(no)?, d.cool_load(&settings).map_err(no)?);
    if heat.rooms.is_empty() && cool.rooms.is_empty() {
        let away = s.doc()?.only_attached_holds(&[cadcraft_doc::SPACE_APP]);
        let why = if away { super::IN_THE_STOREYS } else { "No room to report: draw the rooms with Space (Draw > HVAC > Space)." };
        return Err(EngineError::Other(why.into()));
    }
    let bytes = cadcraft_doc::heat_report(&heat, &cool, &title, &lang).map_err(no)?;
    crate::file_access::check_write(path).map_err(EngineError::Other)?;
    let failed = |e: std::io::Error| EngineError::Other(format!("Cannot write {}: {e}", path.display()));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    std::fs::write(path, bytes).map_err(failed)?;
    Ok(
        json!({ "path": path.display().to_string(), "total": heat.total_w, "building": heat.building_w(), "peak": cool.peak_w, "rooms": heat.rooms.len() }),
    )
}
