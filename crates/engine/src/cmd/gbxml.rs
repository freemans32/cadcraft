//! GBXMLOUT: the rooms and their envelope written for the programs of thermal calculation (gbXML).

use serde_json::{Value, json};

use super::CommandSpec;
use crate::{EngineError, Result, Session};

const CMD: &str = "gbxmlout";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Export for Thermal Calculation", run).menu(&["Draw", "HVAC", "Export for Thermal Calculation"]).params(
        "{path (an .xml or .gbxml file to write)} → {path, rooms, walls, openings, openingsLeft}: the rooms, their walls to the outside and between them, their doors and windows, \
         floors and roofs with the U-values of HEATLOAD's settings, as gbXML 6.01. openingsLeft: the openings of the plan found in no wall of a room. The drawing is not changed",
    )]
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let path = p.get("path").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty() && x.len() <= 1024 && !x.contains('\0'));
    let path = std::path::Path::new(path.ok_or_else(|| super::bad(CMD, "`path` is the .xml file to write"))?);
    if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml") || x.eq_ignore_ascii_case("gbxml")) {
        return Err(super::bad(CMD, "`path` is an .xml or .gbxml file"));
    }
    let d = s.doc()?;
    if d.only_attached_holds(&[cadcraft_doc::SPACE_APP]) {
        return Err(EngineError::Other(super::IN_THE_STOREYS.into()));
    }
    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let g = d.to_gbxml(&stem).map_err(|e| EngineError::Other(e.to_string()))?;
    crate::file_access::check_write(path).map_err(EngineError::Other)?;
    let failed = |e: std::io::Error| EngineError::Other(format!("Cannot write {}: {e}", path.display()));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    std::fs::write(path, g.xml).map_err(failed)?;
    Ok(json!({ "path": path.display().to_string(), "rooms": g.rooms, "walls": g.walls, "openings": g.openings, "openingsLeft": g.openings_left }))
}
