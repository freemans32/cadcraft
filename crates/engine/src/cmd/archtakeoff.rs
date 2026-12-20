//! ARCHTAKEOFF: the quantities of the architecture (walls by style and layer, doors, windows and bays by type with their tags, rooms, furniture),
//! for the Architecture tab of the Quantities window and for scripts. QUANTITIES gathers the takeoffs of every trade in one answer.

use serde_json::{Value, json};

use super::{CommandSpec, bad, str_param};
use crate::{EngineError, Result, Session};

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("archtakeoff", "Architecture Quantities", run_archtakeoff).params(
            "{path? (a .xlsx workbook, or a text file with `;` between the columns), decimal?: comma|point (the text file, default comma), lang?: fr|en (fr tags the doors P \
             and the windows F; default en)} → {walls: [{style, count, lengthM, grossM2, openingsM2, netM2, volumeM3}], wallLayers: [{style, layer, thicknessMm, areaM2, volumeM3}], \
             openings: [{tag, kind, style, widthMm, heightMm, sillMm, count, areaM2}], rooms: [{name, areaM2, perimeterM, heightM?, volumeM3?, wallM2?}], furniture: [{name, widthMm, \
             depthMm, count}], totals, path?}. What STRUCTTAKEOFF adds up (slabs, ceilings, stairs, railings, roofs, curtain walls, columns, beams) is not counted again.",
        ),
        CommandSpec::new("quantities", "Quantities", run_quantities).menu(&["Draw", "Quantities"]).params(
            "{level? (the floor's name), lang?: fr|en} → {architecture, structure, hvac, electrical, controls}: the takeoff of each trade, as its own command returns it",
        ),
        CommandSpec::new("plancheck", "Check Plan", run_plancheck).menu(&["Draw", "Check Plan"]).params(
            "{} → {issues: [{kind, count, handles}], total}: what looks wrong in the architecture. kind is openingOverlap (two openings on top of each other), openingOutside (an opening \
             goes past its wall piece), openingTooTall (sill plus height is above the wall), wallEmpty, roomUnnamed, roomNoArea or roomNameTwice",
        ),
    ]
}

fn run_plancheck(s: &mut Session, _p: &Value) -> Result<Value> {
    let space = s.space();
    let issues = s.doc()?.plan_check(&space);
    let total: usize = issues.iter().map(|i| i.count).sum();
    Ok(json!({"issues": issues, "total": total}))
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
    let t = s.doc()?.arch_takeoff(&space, french);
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
            t.to_xlsx().map_err(|e| other(e.to_string()))?
        } else {
            let mut b = vec![0xEF, 0xBB, 0xBF];
            b.extend_from_slice(t.csv(comma).as_bytes());
            b
        };
        std::fs::write(path, bytes).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        out["path"] = json!(path.display().to_string());
    }
    Ok(out)
}

fn run_quantities(s: &mut Session, p: &Value) -> Result<Value> {
    let level = str_param(p, "level").unwrap_or("");
    let lang = str_param(p, "lang").unwrap_or("en");
    // None of them changes the drawing, so none makes an undo step.
    let architecture = s.execute("archtakeoff", &json!({ "lang": lang }))?;
    let structure = s.execute("structtakeoff", &json!({}))?;
    let hvac = s.execute("hvactakeoff", &json!({ "level": level }))?;
    let electrical = s.execute("electakeoff", &json!({ "level": level }))?;
    let controls = s.execute("controltakeoff", &json!({ "level": level }))?;
    Ok(json!({ "architecture": architecture, "structure": structure, "hvac": hvac, "electrical": electrical, "controls": controls }))
}
