//! perso-3d (FORK-3D.md): STOREYATTACH, a building put together from one drawing per storey. The
//! storey's file is attached (XATTACH), brought to this drawing's units and put on its level, which
//! is added when it isn't there: the plan and the 3D view then show it at its height.

use cadcraft_doc::{EntityKind, Handle, HvacUnits, Level};
use serde_json::{Value, json};

use super::blocks::xref::run_xattach;
use super::design::{doc_err, number};
use super::{CommandSpec, bad, str_param};
use crate::{Result, Session};

/// The height of a storey when nothing says it, mm (LEVELADD's own).
const STOREY_MM: f64 = 2800.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("storeyattach", "Building Storey...", run_storeyattach).menu(&["Insert", "Building Storey..."]).params(
            "{path: DWG/DXF file of one storey (a relative path is relative to this drawing's folder), level? (a level's name, added when there is none of \
             that name; default: the file name), elevation? (mm: its floor above the datum, default the top of the highest level), height? (mm: the storey, \
             default 2800), at?: [x,y] (default 0,0), rotation? (degrees), scale? (default: from the file's units to this drawing's)} \
             → {name, handle, level, elevation, height, scale}. On a level already there, elevation and height must be left out (LEVELEDIT changes them)",
        ),
    ]
}

fn run_storeyattach(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "storeyattach";
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad(CMD, "`path` is required"))?;
    let (elevation, height) = (number(CMD, p, "elevation")?, number(CMD, p, "height")?);
    let scale = number(CMD, p, "scale")?;
    if scale.is_some_and(|f| f <= 0.0) {
        return Err(bad(CMD, "`scale` must be above 0"));
    }
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(n, _)| n);
    let name = str_param(p, "level").map(str::trim).filter(|t| !t.is_empty()).unwrap_or(stem);
    let d = s.doc()?;
    let known = d.level(name).cloned();
    if known.is_some() && (elevation.is_some() || height.is_some()) {
        return Err(bad(CMD, format!("the level {name} is already there: change its heights with LEVELEDIT")));
    }
    let new = known.is_none();
    let level = known.unwrap_or_else(|| {
        let top = d.levels().iter().map(|l| l.elevation_mm + l.height_mm).fold(0.0, f64::max);
        Level::new(name, elevation.unwrap_or(top), height.unwrap_or(STOREY_MM))
    });
    // Tried on a copy first: a level that can't be added attaches nothing, and a file that can't be read adds no level.
    if new {
        d.clone().add_level(level.clone()).map_err(doc_err)?;
    }
    // Two storeys can have the same file name in folders of their own.
    let taken = d.block(stem).is_some_and(|b| !b.xref_path.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(path)));
    let mut q = json!({ "path": path, "name": if taken { format!("{stem}-{}", level.name) } else { stem.to_string() } });
    for k in ["at", "rotation"] {
        if let Some(v) = p.get(k) {
            q[k] = v.clone();
        }
    }
    let r = run_xattach(s, &q)?;
    let key = r["name"].as_str().unwrap_or_default().to_string();
    let h = r["handle"].as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "the storey was not attached"))?;
    let d = s.doc_mut()?;
    let units = d.block(&key).map_or(0, |b| b.units);
    let scale = scale.unwrap_or_else(|| {
        // Attached drawings are not converted by XATTACH; a file without units is taken as drawn in this drawing's.
        let mut of_file = cadcraft_doc::Drawing::default();
        of_file.header.set("INSUNITS", cadcraft_doc::HVal::Int(i64::from(units)));
        if units == 0 { 1.0 } else { HvacUnits::of(&of_file).mm_per_unit / HvacUnits::of(d).mm_per_unit }
    });
    d.modify_entity(h, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.scale = i.scale * scale;
        }
    })
    .map_err(doc_err)?;
    if new {
        d.add_level(level.clone()).map_err(doc_err)?;
    }
    d.set_level(&[h], &level.name).map_err(doc_err)?;
    Ok(json!({ "name": key, "handle": h.hex(), "level": level.name, "elevation": level.elevation_mm, "height": level.height_mm, "scale": scale }))
}
