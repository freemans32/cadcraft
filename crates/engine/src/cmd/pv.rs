//! Photovoltaic fields in plan: PVADD draws a field of modules (on the pan of a roof when the point is on one), PVFILL fills a roof or a room with as many
//! as fit, PVEDIT changes the ones already drawn.

use cadcraft_doc::{
    Handle, HvacUnits, PV_MODULES, PvArrayParams, PvCells, PvCheck, PvCheckOptions, PvFrame, PvGlass, PvModule, PvString, PvSupport, RoofPan,
    device_of, pv_array_of, pv_model, roof_of, roof_pan_at,
};
use cadcraft_geom::{Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number, other};
use super::scope::Scope;
use super::{CommandSpec, bad, point_value, reject_unknown_params, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;

const FIELD_KEYS: &[&str] = &[
    "name",
    "module",
    "support",
    "portrait",
    "rows",
    "columns",
    "gap",
    "rowGap",
    "backToBack",
    "tilt",
    "facing",
    "azimuth",
    "elevation",
    "clearance",
    "rails",
    "ballast",
    "latitude",
    "frame",
    "cells",
    "glass",
    "showLabel",
    "labelHeight",
    "removed",
    "microModules",
    "microPower",
];

macro_rules! field_doc {
    () => {
        "name?, module? (a catalogue id such as \"g430\", or {lengthMm, widthMm, powerWc, ...}), support? (onroof, ballast, integrated, ground, canopy, facade), portrait?, \
     rows?, columns?, gap? (mm between modules), rowGap? (mm between racks; default the shade gap of 21 December noon), backToBack? (east-west pairs), tilt? (degrees), \
     facing? (degrees from x: the way the modules face) or azimuth? (compass bearing, 180 south), elevation? (m), clearance? (mm), rails?, ballast? (kg per module), latitude?, \
     frame? (black, aluminium), cells? (black, blue), glass? (backsheet, glassGlass), showLabel?, labelHeight? (mm), removed? ([[row, column], ...]), \
     microModules? (modules on each micro-inverter, 1 to 4; 0: wired in strings), microPower? (W of one micro-inverter)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("pvadd", "Photovoltaic Field", run_pvadd)
            .menu(&["Draw", "Architecture", "Photovoltaic Field"])
            .params(concat!(
                "{at ([x, y]: the lower left corner of the first module; on a roof the field takes the slope and the way of the pan), ",
                field_doc!(),
                "} → {handle, modules, kwc, planArea (m²), weight (kg), kgPerM2}"
            ))
            .interactive(|_| Ok(Box::new(PvAddM { fill: false }))),
        CommandSpec::new("pvfill", "Fill with Photovoltaic Modules", run_pvfill)
            .menu(&["Draw", "Architecture", "Fill with Photovoltaic Modules"])
            .params(concat!(
                "{roof (handle of a roof) | handle (a closed polyline) | inside ([x, y]: a point in a room closed by walls or on a roof) | points, at? ([x, y]: on a roof, the pan to fill), \
                 obstacles? (handles of closed polylines to keep clear of), setback? (mm from the edge, default 500), margin? (mm from an obstacle, default 300), ",
                field_doc!(),
                "} → {handle, modules, kwc, planArea (m²), weight (kg), kgPerM2}"
            ))
            .interactive(|_| Ok(Box::new(PvAddM { fill: true }))),
        CommandSpec::new("pvedit", "Edit Photovoltaic Field", run_pvedit).params(concat!("{handle | handles: fields, ", field_doc!(), "} → {changed}")),
        CommandSpec::new("pvstring", "Photovoltaic String", run_pvstring)
            .menu(&["Draw", "Architecture", "Photovoltaic String"])
            .params(
                "{handle (a field), then one of: modules ([[row, column], ...] in the order they are wired) or points ([[x, y], ...] on the modules, in order): a new string; \
                 size (modules per string): the modules in no string split into strings, row by row; string (a string's mark): that string changed; remove (a mark): \
                 that string taken out; clear (true): every string taken out. With inverter? (an inverter's tag; default the drawing's only inverter), mppt? (its input, \
                 from 1; default each new string on the next input), name? (the mark; default \"input.n\", \"1.2\")} → {strings: [{name, circuit, modules, inverter, mppt}]}",
            )
            .interactive(|_| Ok(Box::new(PvStringM::default()))),
        CommandSpec::new("pvcheck", "Check Photovoltaic Strings", run_pvcheck)
            .menu(&["Draw", "Architecture", "Check Photovoltaic Strings"])
            .params(
                "{tMin? (°C, the lowest air temperature of the site, default -10), tCell? (°C, the hottest cells, default 70), maxDrop? (%, a string cable's \
                 highest voltage drop, default 1; check it in the guide in force)} → {strings: [{field, name, circuit, inverter, mppt, modules, wc, vocCold, vmpHot, vmpCold, \
                 iscHot, cableM, section, drop, problems}], inverters: [{tag, power, wc, ratio, problems}], problems}",
            ),
        CommandSpec::new("pvtakeoff", "Photovoltaic Quantities", run_pvtakeoff).menu(&["Draw", "Architecture", "Photovoltaic Quantities"]).params(
            "{allLevels? (true: the whole building; default: the current level when there is one), yield? (kWh per kWc and per year where the installation stands, from a local source; gives the estimated production), \
             prices? ({\"PV module|Generic 430 Wc|430 Wc\": euros each, \"PV mounting|Rail\": euros per metre, \"Device|Micro-inverter\": …}: adds `costing`), \
             path? (an .xlsx file to write)} → {fields: [{name, support, model, modules, kwc, moduleM2, planM2, weightKg, kgPerM2, tiltDeg, strings, yearlyKwh}], \
             modules, railsM, fixings (estimated: check with the fixing system), connectorPairs, devices, cables, kwc, moduleM2, weightKg, yieldKwhPerKwc, yearlyKwh, costing?, path?}",
        ),
    ]
}

fn run_pvtakeoff(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvtakeoff";
    reject_unknown_params(CMD, p, &["yield", "prices", "path", "allLevels"])?;
    let y = number(CMD, p, "yield")?;
    if y.is_some_and(|y| !(0.0..=cadcraft_doc::MAX_PV_YIELD).contains(&y)) {
        return Err(bad(CMD, format!("`yield` is 0 to {} kWh per kWc", cadcraft_doc::MAX_PV_YIELD)));
    }
    let scope = Scope::of(CMD, s, p)?;
    let mut t = scope.drawing(s.doc()?).pv_takeoff(y);
    if let Some(prices) = p.get("prices").filter(|v| !v.is_null()) {
        let map = prices.as_object().ok_or_else(|| bad(CMD, "`prices` is an object of unit prices by line"))?;
        if map.len() > 10_000 {
            return Err(bad(CMD, "at most 10000 prices"));
        }
        let mut st = cadcraft_doc::TakeoffSettings::default();
        for (k, v) in map {
            let price =
                v.as_f64().and_then(cadcraft_doc::usable_price).ok_or_else(|| bad(CMD, format!("the price of `{k}` is a number of euros")))?;
            st.prices.insert(k.clone(), price);
        }
        t.costing = Some(t.priced(&st));
    }
    let mut out = serde_json::to_value(&t).map_err(|e| other(e.to_string()))?;
    if let Some(path) = str_param(p, "path").map(str::trim).filter(|x| !x.is_empty()) {
        if path.len() > 1024 || path.contains('\0') {
            return Err(bad(CMD, "`path` is not a usable file name"));
        }
        let path = std::path::Path::new(path);
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx")) {
            return Err(bad(CMD, "`path` is an .xlsx file"));
        }
        crate::file_access::check_write(path).map_err(other)?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        }
        std::fs::write(path, t.to_xlsx(s.words).map_err(doc_err)?).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        out["path"] = json!(path.display().to_string());
    }
    if t.fields.is_empty() {
        s.echo("No photovoltaic field in the drawing.");
    } else {
        s.echo(format!("Photovoltaic fields: {}, {:.2} kWc", t.fields.len(), t.kwc));
    }
    let modules = out["modules"].as_u64().unwrap_or(0) as usize;
    Ok(scope.told(s, modules, out))
}

fn parse_word<T: Copy>(cmd: &str, p: &Value, key: &str, list: &[(&str, T)]) -> Result<Option<T>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) => {
            let t = t.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
            list.iter()
                .find(|(w, _)| *w == t)
                .map(|(_, v)| Some(*v))
                .ok_or_else(|| bad(cmd, format!("`{key}` is one of {}", list.iter().map(|x| x.0).collect::<Vec<_>>().join(", "))))
        }
        Some(_) => Err(bad(cmd, format!("`{key}` is a word"))),
    }
}

fn whole(cmd: &str, p: &Value, key: &str) -> Result<Option<u32>> {
    match number(cmd, p, key)? {
        None => Ok(None),
        Some(v) if v.fract() == 0.0 && (0.0..=1.0e6).contains(&v) => Ok(Some(v as u32)),
        Some(_) => Err(bad(cmd, format!("`{key}` is a whole number"))),
    }
}

fn module_param(cmd: &str, p: &Value) -> Result<Option<PvModule>> {
    match p.get("module") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => pv_model(id)
            .map(|m| Some(m.to_module()))
            .ok_or_else(|| bad(cmd, format!("`module` is one of {}", PV_MODULES.iter().map(|m| m.id).collect::<Vec<_>>().join(", ")))),
        Some(v @ Value::Object(_)) => {
            let mut m: PvModule = serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`module`: {e}")))?;
            // One that is not as in the catalogue is no longer that one.
            let known = pv_model(&m.id).map(|c| c.to_module());
            let same = known.as_ref().is_some_and(|k| PvModule { name: k.name.clone(), ..m.clone() } == *k);
            if !same {
                m.id = "custom".into();
            }
            if m.name.trim().is_empty() || !same && known.is_some_and(|k| k.name == m.name) {
                m.name = "Custom module".into();
            }
            Ok(Some(m))
        }
        Some(_) => Err(bad(cmd, "`module` is a catalogue id or an object")),
    }
}

/// The settings the drawing gives a new field: its north and its latitude.
fn site_defaults(s: &Session, p: &mut PvArrayParams) -> Result<()> {
    let d = s.doc()?;
    p.north_deg = 90.0 + d.header.f64("NORTHDIRECTION", 0.0).to_degrees();
    p.latitude_deg = d.heat_load.cooling.latitude_deg;
    // Facing south, on the plan as drawn.
    p.facing_deg = (p.north_deg - 180.0).rem_euclid(360.0);
    Ok(())
}

/// Puts the given options on `r`.
fn apply(cmd: &str, p: &Value, r: &mut PvArrayParams) -> Result<()> {
    reject_unknown_params(
        cmd,
        p,
        &[&["at", "roof", "handle", "handles", "inside", "points", "obstacles", "setback", "margin"][..], FIELD_KEYS].concat(),
    )?;
    if let Some(n) = str_param(p, "name") {
        r.name = n.trim().to_string();
    }
    if let Some(m) = module_param(cmd, p)? {
        r.module = m;
    }
    if let Some(sup) = str_param(p, "support") {
        let sup = PvSupport::parse(sup).ok_or_else(|| bad(cmd, "`support` is onroof, ballast, integrated, ground, canopy or facade"))?;
        if sup != r.support {
            // The new kind brings its own height and slope, unless they are given too.
            (r.support, r.clearance_mm, r.tilt_deg) = (sup, sup.default_clearance_mm(), sup.default_tilt_deg());
        }
    }
    r.portrait = flag(cmd, p, "portrait")?.unwrap_or(r.portrait);
    r.rows = whole(cmd, p, "rows")?.unwrap_or(r.rows);
    r.columns = whole(cmd, p, "columns")?.unwrap_or(r.columns);
    r.gap_mm = number(cmd, p, "gap")?.unwrap_or(r.gap_mm);
    if p.get("rowGap").is_some() {
        r.row_gap_mm = number(cmd, p, "rowGap")?;
    }
    r.back_to_back = flag(cmd, p, "backToBack")?.unwrap_or(r.back_to_back);
    r.tilt_deg = number(cmd, p, "tilt")?.unwrap_or(r.tilt_deg);
    if let Some(a) = number(cmd, p, "azimuth")? {
        r.facing_deg = (r.north_deg - a).rem_euclid(360.0);
    }
    r.facing_deg = number(cmd, p, "facing")?.unwrap_or(r.facing_deg);
    r.elevation_mm = number(cmd, p, "elevation")?.map_or(r.elevation_mm, |m| m * 1000.0);
    r.clearance_mm = number(cmd, p, "clearance")?.unwrap_or(r.clearance_mm);
    r.rails = whole(cmd, p, "rails")?.unwrap_or(r.rails);
    r.ballast_kg = number(cmd, p, "ballast")?.unwrap_or(r.ballast_kg);
    r.latitude_deg = number(cmd, p, "latitude")?.unwrap_or(r.latitude_deg);
    if let Some(n) = whole(cmd, p, "microModules")? {
        r.micro_modules = n;
        if n > 0 {
            // Its modules plug into their micro-inverters: they are in strings no more.
            r.strings.clear();
        }
    }
    r.micro_power_w = number(cmd, p, "microPower")?.unwrap_or(r.micro_power_w);
    r.frame = parse_word(
        cmd,
        p,
        "frame",
        &[("black", PvFrame::Black), ("aluminium", PvFrame::Aluminium), ("aluminum", PvFrame::Aluminium), ("silver", PvFrame::Aluminium)],
    )?
    .unwrap_or(r.frame);
    r.cells = parse_word(cmd, p, "cells", &[("black", PvCells::Black), ("blue", PvCells::Blue)])?.unwrap_or(r.cells);
    r.glass = parse_word(cmd, p, "glass", &[("backsheet", PvGlass::Backsheet), ("glassglass", PvGlass::GlassGlass)])?.unwrap_or(r.glass);
    r.show_label = flag(cmd, p, "showLabel")?.unwrap_or(r.show_label);
    r.label_height_mm = number(cmd, p, "labelHeight")?.unwrap_or(r.label_height_mm);
    match p.get("removed") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => {
            let pairs: Option<Vec<(u32, u32)>> = list
                .iter()
                .map(|x| {
                    let a = x.as_array()?;
                    Some((u32::try_from(a.first()?.as_u64()?).ok()?, u32::try_from(a.get(1)?.as_u64()?).ok()?))
                })
                .collect();
            r.removed = pairs.ok_or_else(|| bad(cmd, "`removed` is a list of [row, column]"))?;
        }
        Some(_) => return Err(bad(cmd, "`removed` is a list of [row, column]")),
    }
    r.validate().map_err(doc_err)
}

/// A roof of the space whose edge holds `at`, and its pan there.
fn roof_under(s: &Session, at: Vec2) -> Option<(Handle, RoofPan)> {
    let d = s.doc().ok()?;
    let store = d.space(&s.space())?;
    store.iter().find_map(|e| {
        let r = roof_of(e)?;
        point_in_polygon(&r.eaves_outline(), d.block_point(e.handle, at)?).then_some((e.handle, roof_pan_at(e, at, None)?))
    })
}

/// Takes the slope, the way and the height of a roof pan.
fn lay_on_roof(r: &mut PvArrayParams, pan: &RoofPan) {
    r.support = PvSupport::OnRoof;
    r.clearance_mm = PvSupport::OnRoof.default_clearance_mm();
    (r.tilt_deg, r.facing_deg, r.elevation_mm) = (pan.tilt_deg, pan.facing_deg, pan.height_mm);
}

fn report(h: Handle, r: &PvArrayParams) -> Value {
    let c = r.count();
    json!({ "handle": h.hex(), "modules": c.modules, "kwc": c.kwc, "planArea": c.plan_m2, "weight": c.weight_kg, "kgPerM2": c.kg_per_m2 })
}

fn add(s: &mut Session, at: Vec2, r: PvArrayParams) -> Result<Handle> {
    r.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_pv_array(&space, common, at, r).map_err(doc_err)
}

fn run_pvadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvadd";
    let at = p.get("at").and_then(point_value).ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let mut r = PvArrayParams::new(&next_name(s, "PV", |e| pv_array_of(e).map(|p| p.name))?, HvacUnits::of(s.doc()?));
    site_defaults(s, &mut r)?;
    // Flat unless a pitched roof is under the point.
    r.support = PvSupport::Ballast;
    (r.clearance_mm, r.tilt_deg) = (PvSupport::Ballast.default_clearance_mm(), PvSupport::Ballast.default_tilt_deg());
    if let Some((_, pan)) = roof_under(s, at) {
        lay_on_roof(&mut r, &pan);
    }
    apply(CMD, p, &mut r)?;
    let h = add(s, at, r.clone())?;
    Ok(report(h, &r))
}

/// The outline to fill, in drawing coordinates, and the roof pan under the point when there is one.
type Pan = (Handle, RoofPan);

/// The outline of roof `h` in the drawing, however it was turned or scaled.
fn roof_outline(s: &Session, h: Handle) -> Result<Vec<Vec2>> {
    let d = s.doc()?;
    let r = d.entity(h).ok_or_else(|| other("Cannot find that object.")).and_then(|e| roof_of(e).ok_or_else(|| other("`roof` is not a roof.")))?;
    Ok(r.outline.iter().filter_map(|q| d.world_point(h, *q)).collect())
}

fn outline_to_fill(s: &Session, p: &Value) -> Result<(Vec<Vec2>, Option<Pan>)> {
    const CMD: &str = "pvfill";
    let click = p.get("at").and_then(point_value);
    if let Some(h) = super::curves::handle_param(p, "roof") {
        let pan = click.and_then(|c| roof_pan_at(s.doc().ok()?.entity(h)?, c, None)).map(|pan| (h, pan));
        return Ok((roof_outline(s, h)?, pan));
    }
    if let Some(h) = super::curves::handle_param(p, "handle") {
        return Ok((super::hvac::polyline_outline(s.doc()?, h)?, None));
    }
    if let Some(q) = p.get("inside").and_then(point_value) {
        if let Some((h, pan)) = roof_under(s, q) {
            return Ok((roof_outline(s, h)?, Some((h, pan))));
        }
        return Ok((super::slab::room_outline_at(s, q)?, None));
    }
    if let Some(Value::Array(raw)) = p.get("points") {
        let pts: Option<Vec<Vec2>> = raw.iter().map(point_value).collect();
        return Ok((super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?), None));
    }
    Err(bad(CMD, "`roof`, `handle` (a closed polyline), `inside` (a point in a room or on a roof) or `points` is required"))
}

fn run_pvfill(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvfill";
    let (outline, pan) = outline_to_fill(s, p)?;
    let mut obstacles = Vec::new();
    match p.get("obstacles") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => {
            for h in list {
                let h = h.as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "`obstacles` is a list of handles"))?;
                obstacles.push(super::hvac::polyline_outline(s.doc()?, h)?);
            }
        }
        Some(_) => return Err(bad(CMD, "`obstacles` is a list of handles")),
    }
    let (setback, margin) = (number(CMD, p, "setback")?.unwrap_or(500.0), number(CMD, p, "margin")?.unwrap_or(300.0));
    if !(0.0..=20_000.0).contains(&setback) || !(0.0..=20_000.0).contains(&margin) {
        return Err(bad(CMD, "`setback` and `margin` are 0 to 20000 mm"));
    }
    let mut r = PvArrayParams::new(&next_name(s, "PV", |e| pv_array_of(e).map(|p| p.name))?, HvacUnits::of(s.doc()?));
    site_defaults(s, &mut r)?;
    r.support = PvSupport::Ballast;
    (r.clearance_mm, r.tilt_deg) = (PvSupport::Ballast.default_clearance_mm(), PvSupport::Ballast.default_tilt_deg());
    if let Some((_, pan)) = &pan {
        lay_on_roof(&mut r, pan);
    }
    // Rows and columns are worked out: they are not asked for here, and a field filled by hand is edited by PVEDIT.
    let given = (p.get("rows").is_some(), p.get("columns").is_some(), p.get("removed").is_some());
    if given != (false, false, false) {
        return Err(bad(CMD, "`rows`, `columns` and `removed` are worked out by the fill: use PVADD or PVEDIT to give them"));
    }
    apply(CMD, p, &mut r)?;
    let (origin, mut field) = r.fill(&outline, &obstacles, setback, margin).ok_or_else(|| other("No module fits in that outline."))?;
    if let Some((roof, pan)) = &pan {
        let roof = s.doc()?.entity(*roof).ok_or_else(|| other("Cannot find that object."))?;
        // Only the pan that was asked for: a module with a corner on another plane is left out.
        let mut removed = field.removed.clone();
        for m in field.modules() {
            if m.corners.iter().any(|c| roof_pan_at(roof, *c + origin, None).is_none_or(|q| q.plane != pan.plane)) {
                removed.push((m.row, m.column));
            }
        }
        if removed.len() > cadcraft_doc::MAX_PV_REMOVED {
            return Err(other("Too many modules left out on this outline: fill a smaller one."));
        }
        field.removed = removed;
        // The pan carried on to the first corner of the field, unless a height was asked for.
        if p.get("elevation").is_none_or(Value::is_null)
            && let Some(at) = roof_pan_at(roof, origin, Some(pan.plane))
        {
            field.elevation_mm = at.height_mm;
        }
    }
    if field.modules().is_empty() {
        return Err(other("No module fits in that outline."));
    }
    let h = add(s, origin, field.clone())?;
    Ok(report(h, &field))
}

fn run_pvedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} fields")));
    }
    let mut next: Vec<(Handle, PvArrayParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let mut r = pv_array_of(e).ok_or_else(|| other("Select photovoltaic fields only."))?;
        apply(CMD, p, &mut r)?;
        next.push((*h, r));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, r) in &next {
        d.regenerate_pv_array(*h, r).map_err(doc_err)?;
    }
    // The single-line diagrams count the modules of each inverter.
    d.refresh_single_lines();
    Ok(json!({ "changed": next.len() }))
}

/// A click for the corner of the field (PVADD), or for the roof or room to fill (PVFILL).
struct PvAddM {
    fill: bool,
}

impl Interactive for PvAddM {
    fn name(&self) -> &'static str {
        if self.fill { "PVFILL" } else { "PVADD" }
    }
    fn begin(&mut self, _s: &mut Session) -> Result<Step> {
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.fill {
            Prompt::new("Click on the roof or inside the room to fill with modules", Accept::POINT)
        } else {
            Prompt::new("Specify the lower left corner of the field", Accept::POINT)
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(q) => {
                let r = if self.fill {
                    run_pvfill(s, &json!({ "inside": [q.x, q.y], "at": [q.x, q.y] }))
                } else {
                    run_pvadd(s, &json!({ "at": [q.x, q.y] }))
                };
                match r {
                    Ok(v) => {
                        s.echo(format!("Photovoltaic field: {} modules, {:.2} kWc", v["modules"], v["kwc"].as_f64().unwrap_or(0.0)));
                        Ok(Step::Done)
                    }
                    Err(e) => {
                        s.echo(e.to_string());
                        Ok(Step::Continue)
                    }
                }
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
}

/// The field `h` with its insertion point and its rotation.
fn field_at(s: &Session, h: Handle) -> Result<(PvArrayParams, Vec2, f64)> {
    let e = s.doc()?.entity(h).ok_or_else(|| other("Cannot find that object."))?;
    let f = pv_array_of(e).ok_or_else(|| other("Select a photovoltaic field."))?;
    match &e.kind {
        cadcraft_doc::EntityKind::Insert(i) => Ok((f, i.insert.xy(), i.rotation)),
        _ => Err(other("Select a photovoltaic field.")),
    }
}

/// The module of `f` (inserted at `ins`, turned by `rot`) under point `q` of the drawing.
fn module_under(f: &PvArrayParams, ins: Vec2, rot: f64, q: Vec2) -> Option<(u32, u32)> {
    let local = (q - ins).rotate(-rot);
    f.modules().into_iter().find(|m| point_in_polygon(&m.corners, local)).map(|m| (m.row, m.column))
}

/// The field and the module under point `q`, of every field of the space.
fn field_module_under(s: &Session, q: Vec2) -> Option<(Handle, (u32, u32))> {
    let d = s.doc().ok()?;
    let store = d.space(&s.space())?;
    store.iter().find_map(|e| {
        let f = pv_array_of(e)?;
        let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { return None };
        module_under(&f, i.insert.xy(), i.rotation, q).map(|m| (e.handle, m))
    })
}

/// The tags of the inverters of the drawing and their number of inputs.
fn inverters(s: &Session) -> Result<Vec<(String, u32)>> {
    Ok(s.doc()?.model.iter().filter_map(|e| device_of(e)).filter_map(|d| d.pv_input().map(|i| (d.name.trim().to_string(), i.mppts))).collect())
}

/// The next mark on input `mppt` of `inverter`: "mppt.n", n one more than the strings already on it in the drawing (and in `more`).
fn next_mark(s: &Session, inverter: &str, mppt: u32, more: &[PvString]) -> Result<String> {
    let mut used: Vec<String> = Vec::new();
    for e in s.doc()?.model.iter() {
        if let Some(f) = pv_array_of(e) {
            used.extend(f.strings.iter().filter(|x| x.inverter.eq_ignore_ascii_case(inverter)).map(|x| x.name.clone()));
        }
    }
    used.extend(more.iter().filter(|x| x.inverter.eq_ignore_ascii_case(inverter)).map(|x| x.name.clone()));
    Ok((1..).map(|n| format!("{mppt}.{n}")).find(|m| !used.iter().any(|u| u.eq_ignore_ascii_case(m))).unwrap_or_default())
}

fn run_pvstring(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvstring";
    reject_unknown_params(CMD, p, &["handle", "modules", "points", "size", "string", "remove", "clear", "inverter", "mppt", "name"])?;
    let h = super::curves::handle_param(p, "handle").ok_or_else(|| bad(CMD, "`handle` (a photovoltaic field) is required"))?;
    let (mut f, ins, rot) = field_at(s, h)?;
    if f.micro_modules > 0 && ["modules", "points", "size"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) {
        return Err(other("The field is on micro-inverters: its modules go in no string."));
    }
    let invs = inverters(s)?;
    let inverter = match str_param(p, "inverter") {
        Some(t) => {
            let t = t.trim().to_string();
            if !t.is_empty() && !invs.iter().any(|(n, _)| n.eq_ignore_ascii_case(&t)) {
                return Err(other(format!("There is no inverter {t} in the drawing.")));
            }
            Some(t)
        }
        None => None,
    };
    let mppt = whole(CMD, p, "mppt")?;
    if mppt == Some(0) {
        return Err(bad(CMD, "`mppt` counts from 1"));
    }
    let name = str_param(p, "name").map(|n| n.trim().to_string());
    // The inverter a new string goes to: the one given, else the drawing's only one.
    let default_inv = inverter.clone().unwrap_or_else(|| if invs.len() == 1 { invs[0].0.clone() } else { String::new() });
    let inputs = invs.iter().find(|(n, _)| n.eq_ignore_ascii_case(&default_inv)).map_or(1, |x| x.1.max(1));
    let find = |f: &PvArrayParams, mark: &str| f.strings.iter().position(|x| x.name.eq_ignore_ascii_case(mark.trim()));
    if flag(CMD, p, "clear")? == Some(true) {
        f.strings.clear();
    } else if let Some(mark) = str_param(p, "remove") {
        let i = find(&f, mark).ok_or_else(|| other(format!("The field has no string {mark}.")))?;
        f.strings.remove(i);
    } else if let Some(mark) = str_param(p, "string") {
        let i = find(&f, mark).ok_or_else(|| other(format!("The field has no string {mark}.")))?;
        let st = &mut f.strings[i];
        if let Some(t) = &inverter {
            st.inverter = t.clone();
        }
        st.mppt = mppt.unwrap_or(st.mppt);
        if let Some(n) = &name {
            st.name = n.clone();
        }
    } else if let Some(size) = whole(CMD, p, "size")? {
        if !(1..=cadcraft_doc::MAX_PV_STRING_MODULES as u32).contains(&size) {
            return Err(bad(CMD, format!("`size` is 1 to {} modules", cadcraft_doc::MAX_PV_STRING_MODULES)));
        }
        let free = f.unstrung_modules();
        if free.is_empty() {
            return Err(other("Every module of the field is already in a string."));
        }
        if f.strings.len() + free.len().div_ceil(size as usize) > cadcraft_doc::MAX_PV_STRINGS {
            return Err(other(format!("A field has at most {} strings: put more modules in each.", cadcraft_doc::MAX_PV_STRINGS)));
        }
        // ponytail: the first input with the fewest strings is not looked for; new strings go round the inputs from the first.
        let mut made: Vec<PvString> = Vec::new();
        for (k, chunk) in free.chunks(size as usize).enumerate() {
            let input = mppt.unwrap_or((k as u32 % inputs) + 1);
            let mark = next_mark(s, &default_inv, input, &[f.strings.clone(), made.clone()].concat())?;
            made.push(PvString { name: mark, modules: chunk.to_vec(), inverter: default_inv.clone(), mppt: input });
        }
        f.strings.extend(made);
    } else {
        let modules: Vec<(u32, u32)> = if let Some(Value::Array(raw)) = p.get("points") {
            let pts: Option<Vec<Vec2>> = raw.iter().map(point_value).collect();
            let pts = pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?;
            pts.iter().map(|q| module_under(&f, ins, rot, *q).ok_or_else(|| other("A point is on no module of the field."))).collect::<Result<_>>()?
        } else if let Some(Value::Array(list)) = p.get("modules") {
            let pairs: Option<Vec<(u32, u32)>> = list
                .iter()
                .map(|x| {
                    let a = x.as_array()?;
                    Some((u32::try_from(a.first()?.as_u64()?).ok()?, u32::try_from(a.get(1)?.as_u64()?).ok()?))
                })
                .collect();
            pairs.ok_or_else(|| bad(CMD, "`modules` is a list of [row, column]"))?
        } else {
            return Err(bad(CMD, "`modules`, `points`, `size`, `string`, `remove` or `clear` is required"));
        };
        let present: Vec<(u32, u32)> = f.modules().iter().map(|m| (m.row, m.column)).collect();
        let mut seen = Vec::new();
        for m in &modules {
            if !present.contains(m) {
                return Err(other(format!("The field has no module at row {}, column {}.", m.0, m.1)));
            }
            if let Some(st) = f.strings.iter().find(|x| x.modules.contains(m)) {
                return Err(other(format!("A module is already in string {}.", st.name)));
            }
            if seen.contains(m) {
                return Err(other("A module is given twice."));
            }
            seen.push(*m);
        }
        if modules.is_empty() {
            return Err(bad(CMD, "a string has one module or more"));
        }
        let input = mppt.unwrap_or(1);
        let mark = match &name {
            Some(n) => n.clone(),
            None => next_mark(s, &default_inv, input, &f.strings)?,
        };
        f.strings.push(PvString { name: mark, modules, inverter: default_inv, mppt: input });
    }
    let mut marks: Vec<String> = f.strings.iter().map(|x| x.name.to_lowercase()).collect();
    marks.sort();
    if marks.windows(2).any(|w| w[0] == w[1]) {
        return Err(other("Two strings of the field have the same mark."));
    }
    f.validate().map_err(doc_err)?;
    s.doc_mut()?.regenerate_pv_array(h, &f).map_err(doc_err)?;
    s.doc_mut()?.refresh_single_lines();
    let list: Vec<Value> = f
        .strings
        .iter()
        .map(|x| json!({ "name": x.name, "circuit": x.circuit(), "modules": x.modules.len(), "inverter": x.inverter, "mppt": x.mppt }))
        .collect();
    Ok(json!({ "strings": list }))
}

/// The check of every string, as the command gives it.
pub fn pv_check_value(c: &PvCheck) -> Value {
    let strings: Vec<Value> = c
        .strings
        .iter()
        .map(|r| {
            json!({ "field": r.field, "name": r.name, "circuit": r.circuit, "inverter": r.inverter, "mppt": r.mppt, "modules": r.modules, "wc": r.wc,
                "vocCold": r.voc_cold_v, "vmpHot": r.vmp_hot_v, "vmpCold": r.vmp_cold_v, "iscHot": r.isc_hot_a, "cableM": r.cable_m, "section": r.section_mm2,
                "drop": r.drop_pct, "problems": r.problems })
        })
        .collect();
    let inverters: Vec<Value> =
        c.inverters.iter().map(|i| json!({ "tag": i.tag, "power": i.power_w, "wc": i.wc, "ratio": i.ratio, "problems": i.problems })).collect();
    json!({ "strings": strings, "inverters": inverters, "problems": c.problem_count() })
}

fn run_pvcheck(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pvcheck";
    reject_unknown_params(CMD, p, &["tMin", "tCell", "maxDrop"])?;
    let d = PvCheckOptions::default();
    let o = PvCheckOptions {
        t_min_c: number(CMD, p, "tMin")?.unwrap_or(d.t_min_c),
        t_cell_max_c: number(CMD, p, "tCell")?.unwrap_or(d.t_cell_max_c),
        max_drop_pct: number(CMD, p, "maxDrop")?.unwrap_or(d.max_drop_pct),
    };
    if !(-60.0..=30.0).contains(&o.t_min_c) || !(25.0..=110.0).contains(&o.t_cell_max_c) || !(0.1..=20.0).contains(&o.max_drop_pct) {
        return Err(bad(CMD, "`tMin` is -60 to 30 °C, `tCell` 25 to 110 °C and `maxDrop` 0.1 to 20 %"));
    }
    let c = s.doc()?.pv_check(&o);
    if c.strings.is_empty() {
        s.echo("No photovoltaic string in the drawing.");
    } else {
        s.echo(format!("Photovoltaic strings: {} checked, {} problems", c.strings.len(), c.problem_count()));
    }
    Ok(pv_check_value(&c))
}

/// Clicks on the modules of a string, in the order they are wired; Enter makes the string.
#[derive(Default)]
struct PvStringM {
    field: Option<Handle>,
    modules: Vec<(u32, u32)>,
}

impl Interactive for PvStringM {
    fn name(&self) -> &'static str {
        "PVSTRING"
    }
    fn begin(&mut self, _s: &mut Session) -> Result<Step> {
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.modules.is_empty() {
            Prompt::new("Click the first module of the string", Accept::POINT)
        } else {
            Prompt::new("Click the next module, or press Enter to make the string", Accept::POINT)
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(q) => {
                match field_module_under(s, q) {
                    Some((h, m)) if self.field.is_none_or(|f| f == h) => {
                        if self.modules.contains(&m) {
                            s.echo("That module is already in this string.");
                        } else {
                            self.field = Some(h);
                            self.modules.push(m);
                        }
                    }
                    Some(_) => s.echo("A string stays in one field."),
                    None => s.echo("No module there."),
                }
                Ok(Step::Continue)
            }
            Input::Enter => {
                let Some(h) = self.field else { return Ok(Step::Cancel) };
                let list: Vec<Value> = self.modules.iter().map(|m| json!([m.0, m.1])).collect();
                match run_pvstring(s, &json!({ "handle": h.hex(), "modules": list })) {
                    Ok(v) => {
                        let last =
                            v["strings"].as_array().and_then(|a| a.last()).map_or(String::new(), |x| x["name"].as_str().unwrap_or("").to_string());
                        s.echo(format!("String {last}: {} modules", self.modules.len()));
                        Ok(Step::Done)
                    }
                    Err(e) => {
                        s.echo(e.to_string());
                        self.modules.clear();
                        self.field = None;
                        Ok(Step::Continue)
                    }
                }
            }
            Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
}
