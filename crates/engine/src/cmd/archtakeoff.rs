//! ARCHTAKEOFF: the quantities of the architecture (walls by style and layer, doors, windows and bays by type with their tags, rooms, furniture),
//! for the Architecture tab of the Quantities window and for scripts. QUANTITIES gathers the takeoffs of every trade in one answer.

use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, str_param};
use crate::{EngineError, Result, Session};

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("archtakeoff", "Architecture Quantities", run_archtakeoff).params(
            "{level? (a level of the drawing to count), allLevels? (true: the whole building; default: the current level when there is one), path? (a .xlsx workbook, or a text file with `;` between the columns), decimal?: comma|point (the text file, default comma), lang?: fr|en (fr tags the doors P \
             and the windows F; default en), phase?: all|new|existing|demolish (only the objects on layers of that phase, see PHASENEW; default all)} → {walls: [{style, count, lengthM, grossM2, openingsM2, netM2, volumeM3}], wallLayers: [{style, layer, thicknessMm, areaM2, volumeM3}], \
             openings: [{tag, kind, style, widthMm, heightMm, sillMm, count, areaM2}], sills: [{kind, count, lengthM}] (the outer sills of the windows), rooms: [{name, areaM2, perimeterM, heightM?, volumeM3?, wallM2?}], furniture: [{name, widthMm, \
             depthMm, count}], totals, path?}. What STRUCTTAKEOFF adds up (slabs, ceilings, stairs, railings, roofs, curtain walls, columns, beams) is not counted again.",
        ),
        CommandSpec::new("quantities", "Quantities", run_quantities).menu(&["Draw", "Quantities"]).params(
            "{level? (a level of the drawing to count), allLevels? (true: the whole building; default: the current level when there is one), lang?: fr|en, phase?: all|new|existing|demolish} → {architecture, structure, hvac, electrical, controls}: the takeoff of each trade, as its own command returns it",
        ),
        CommandSpec::new("plancheck", "Check Plan", run_plancheck).menu(&["Draw", "Check Plan"]).params(
            "{allLevels? (true: the whole building; default: the current level when there is one)} → {issues: [{kind, count, handles}], total}: what looks wrong in the architecture. kind is openingOverlap (two openings on top of each other), openingOutside (an opening \
             goes past its wall piece), openingTooTall (sill plus height is above the wall), wallEmpty, roomUnnamed, roomNoArea, roomNameTwice, ceilingNotRoom (a false ceiling is not at the height of the room below), or flexNotNeck (a flexible duct is not of the diameter of the terminal it ends on)",
        ),
        CommandSpec::new("clashes", "Check Clashes", run_clashes).menu(&["Draw", "Check Clashes"]).params(
            "{clearance? (mm kept free around the structure, default 0), allLevels? (true: the whole building; default: the current level when there is one)} → {clashes: [{duct, other, kind: beam|column, tag, at: [x, y], certain}], certain, uncertain, runs: [{a, b, kinds: [duct|pipe|trunking|unit|beam|column, the same], at: [x, y], shared (mm of height)}], noAltitude, compared}: the ducts that meet a beam or a column in plan with heights that overlap. \
             certain false: the duct has no altitude (set it with DUCTEDIT altitude), only the plan was compared. The outlines are approximated, so look at each one. `runs`: the ducts, pipes, trunking and units that meet each other, and those but the ducts that meet the structure, at heights that overlap; \
             what is joined is no clash, and what gives no altitude is not compared but counted in `noAltitude`",
        ),
        CommandSpec::new("roomcheck", "Check Rooms", run_roomcheck).menu(&["Draw", "Check Rooms"]).params(
            "{minimums?: [{match (a part of the room's name), areaM2}], daylightRatio? (smallest window area over floor area), allLevels? (true: the whole building; default: the current level when there is one)} → {rooms: [{name, areaM2, windowM2, daylightRatio, issues: [tooSmall|daylightLow], handle}], \
             problems}. The limits are yours: with none given the rooms are only listed",
        ),
    ]
}

fn run_clashes(s: &mut Session, p: &Value) -> Result<Value> {
    let clearance = match p.get("clearance").filter(|v| !v.is_null()) {
        None => 0.0,
        Some(v) => v.as_f64().filter(|x| x.is_finite() && (0.0..=10_000.0).contains(x)).ok_or_else(|| bad("clashes", "`clearance` is 0 to 10000 mm"))?,
    };
    let scope = Scope::of("clashes", s, p)?;
    let d = scope.drawing(s.doc()?);
    let list = d.duct_struct_clashes(clearance);
    let certain = list.iter().filter(|c| c.certain).count();
    let met = d.run_clashes(clearance);
    let runs: Vec<Value> = met
        .clashes
        .iter()
        .map(|c| json!({"a": c.a.hex(), "b": c.b.hex(), "kinds": [c.kinds.0.name(), c.kinds.1.name()], "at": [c.at.x, c.at.y], "shared": c.shared_mm}))
        .collect();
    let compared = met.compared;
    let r = json!({
        "clashes": list, "certain": certain, "uncertain": list.len() - certain, "runs": runs, "noAltitude": met.no_altitude, "compared": compared,
    });
    drop(d);
    Ok(scope.told(s, compared, r))
}

fn run_roomcheck(s: &mut Session, p: &Value) -> Result<Value> {
    let mut rules = cadcraft_doc::RoomRules::default();
    if let Some(list) = p.get("minimums") {
        for m in list.as_array().ok_or_else(|| bad("roomcheck", "`minimums` is a list of {match, areaM2}"))? {
            match (m.get("match").and_then(Value::as_str), m.get("areaM2").and_then(Value::as_f64)) {
                (Some(t), Some(a)) if a.is_finite() && a >= 0.0 => rules.minimums.push((t.to_string(), a)),
                _ => return Err(bad("roomcheck", "each minimum is {match: text, areaM2: number}")),
            }
        }
    }
    if let Some(v) = p.get("daylightRatio").filter(|v| !v.is_null()) {
        rules.daylight_ratio = Some(v.as_f64().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| bad("roomcheck", "`daylightRatio` is a number"))?);
    }
    let space = s.space();
    let scope = Scope::of("roomcheck", s, p)?;
    let rooms = scope.drawing(s.doc()?).room_report(&space, &rules);
    let problems = rooms.iter().filter(|r| !r.issues.is_empty()).count();
    Ok(scope.told(s, rooms.len(), json!({"rooms": rooms, "problems": problems})))
}

fn run_plancheck(s: &mut Session, p: &Value) -> Result<Value> {
    let space = s.space();
    let scope = Scope::of("plancheck", s, p)?;
    let d = scope.drawing(s.doc()?);
    let (read, issues) = (d.model.iter().count(), d.plan_check(&space));
    drop(d);
    let total: usize = issues.iter().map(|i| i.count).sum();
    Ok(scope.told(s, read, json!({"issues": issues, "total": total})))
}

/// The `phase` parameter: all (default), new, existing or demolish.
pub(super) fn phase_of(p: &Value, cmd: &str) -> Result<cadcraft_doc::Phase> {
    match p.get("phase") {
        None | Some(Value::Null) => Ok(cadcraft_doc::Phase::All),
        Some(v) => v.as_str().and_then(cadcraft_doc::Phase::parse).ok_or_else(|| bad(cmd, "`phase` is all, new, existing or demolish")),
    }
}

fn run_archtakeoff(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "archtakeoff";
    let comma = match str_param(p, "decimal").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("comma") => true,
        Some("point") => false,
        Some(_) => return Err(bad(CMD, "`decimal` is comma or point")),
    };
    let french = match str_param(p, "lang").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("en") => false,
        Some("fr") => true,
        Some(_) => return Err(bad(CMD, "`lang` is fr or en")),
    };
    let space = s.space();
    let phase = phase_of(p, CMD)?;
    let scope = Scope::counted(CMD, s, p)?;
    let d = scope.drawing(s.doc()?);
    let (read, t) = (d.model.iter().count(), d.in_phase(phase).arch_takeoff(&space, french));
    drop(d);
    let mut out = serde_json::to_value(&t).map_err(|e| other(e.to_string()))?;
    if let Some(path) = str_param(p, "path").map(str::trim).filter(|x| !x.is_empty()) {
        if path.len() > 1024 || path.contains('\0') {
            return Err(bad(CMD, "`path` is not a usable file name"));
        }
        let path = std::path::Path::new(path);
        crate::file_access::check_write(path).map_err(other)?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        }
        let bytes = if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx")) {
            t.to_xlsx(s.words).map_err(|e| other(e.to_string()))?
        } else {
            let mut b = vec![0xEF, 0xBB, 0xBF];
            b.extend_from_slice(t.csv(comma, s.words).as_bytes());
            b
        };
        std::fs::write(path, bytes).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        out["path"] = json!(path.display().to_string());
    }
    Ok(scope.told(s, read, out))
}

fn run_quantities(s: &mut Session, p: &Value) -> Result<Value> {
    let level = str_param(p, "level").unwrap_or("");
    let lang = str_param(p, "lang").unwrap_or("en");
    // None of them changes the drawing, so none makes an undo step.
    let all = p.get("allLevels").cloned().unwrap_or(Value::Null);
    let phase = p.get("phase").cloned().unwrap_or(Value::Null);
    let architecture = s.execute("archtakeoff", &json!({ "lang": lang, "phase": phase, "level": level, "allLevels": all }))?;
    let structure = s.execute("structtakeoff", &json!({ "phase": phase, "level": level, "allLevels": all }))?;
    let hvac = s.execute("hvactakeoff", &json!({ "level": level, "allLevels": all }))?;
    let electrical = s.execute("electakeoff", &json!({ "level": level, "allLevels": all }))?;
    let controls = s.execute("controltakeoff", &json!({ "level": level, "allLevels": all }))?;
    Ok(json!({ "architecture": architecture, "structure": structure, "hvac": hvac, "electrical": electrical, "controls": controls }))
}
