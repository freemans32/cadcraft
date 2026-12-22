//! perso-3d (FORK-3D.md): STOREYATTACH, a building put together from one drawing per storey. The
//! storey's file is attached (XATTACH), brought to this drawing's units and put on its level, which
//! is added when it isn't there: the plan and the 3D view then show it at its height.
//! BUILDINGTAKEOFF adds up what the storeys hold, and the façades by the way they face.

use cadcraft_doc::{Drawing, EntityKind, EntityStore, Handle, HvacUnits, Level, SheetCell, Space, Workbook};
use serde_json::{Value, json};

use super::blocks::xref::run_xattach;
use super::design::{doc_err, number, other};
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
        CommandSpec::new("buildingtakeoff", "Building Quantities", run_buildingtakeoff).noundo().params(
            "{path? (.xlsx: a workbook), lang?: fr|en (the workbook's headings, default en)} → {storeys: [{level, elevation, sources: [the drawings attached on it], footprintM2, roomAreaM2, \
             wallNetM2, wallVolumeM3, slabAreaM2, doors, windows, ductLengthM, ductAreaM2, pipeLengthM, terminals, equipment, facades: [{side: N|NE|E|SE|S|SW|W|NW, grossM2, openingsM2, netM2}], \
             outlineOpen (true: the outer walls have a gap, so inner faces are counted in the façades too)}], totals, facades, warnings: [{code: scaled|notLoaded|nested|outlineOpen, name}], path?}: the quantities of each storey, with those of the \
             drawings attached on it (not of the drawings attached in these)",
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

/// The sides of a façade, clockwise from north.
const SIDES: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
/// The quantities of a storey that are added up: its key in the answer, its headings (English, French) and the decimals kept.
const SUMS: [(&str, &str, &str, i32); 13] = [
    ("footprintM2", "Footprint (m²)", "Emprise (m²)", 2),
    ("roomAreaM2", "Rooms (m²)", "Pièces (m²)", 2),
    ("wallNetM2", "Walls, net (m²)", "Murs, net (m²)", 2),
    ("wallVolumeM3", "Walls (m³)", "Murs (m³)", 2),
    ("slabAreaM2", "Slabs (m²)", "Dalles (m²)", 2),
    ("doors", "Doors", "Portes", 0),
    ("windows", "Windows", "Fenêtres", 0),
    ("ductLengthM", "Ducts (m)", "Gaines (m)", 2),
    ("ductAreaM2", "Ducts (m²)", "Gaines (m²)", 2),
    ("pipeLengthM", "Pipes (m)", "Tuyaux (m)", 2),
    ("terminals", "Terminals", "Bouches", 0),
    ("equipment", "Equipment", "Équipements", 0),
    ("facadeNetM2", "Façades, net (m²)", "Façades, net (m²)", 2),
];

/// The quantities of one storey.
#[derive(Default)]
struct Storey {
    level: String,
    elevation: f64,
    sources: Vec<String>,
    sums: [f64; SUMS.len()],
    /// Gross area and openings of each of [`SIDES`], m².
    sides: [(f64, f64); 8],
    open: bool,
}

impl Storey {
    /// Adds what `d` holds, its plan turned by `turn` (radians) and mirrored when `mirror`.
    fn add(&mut self, d: &Drawing, north: f64, turn: f64, mirror: (f64, f64)) -> Result<()> {
        let arch = d.arch_takeoff(&Space::Model, false).totals;
        let slabs: f64 = d.struct_takeoff(&Space::Model).slabs.iter().map(|s| s.area_m2).sum();
        let hvac = d.takeoff("").map_err(doc_err)?.totals;
        let f = cadcraft_3d_render::facades(d);
        self.open |= !f.faces.is_empty() && !f.closed;
        for face in &f.faces {
            let n = cadcraft_geom::Vec2::new(face.normal.x * mirror.0, face.normal.y * mirror.1).rotate(turn);
            // Clockwise from north, which is `north` counter-clockwise from the plan's Y axis.
            let eighth = ((std::f64::consts::FRAC_PI_2 - n.angle() + north) / std::f64::consts::FRAC_PI_4).round().rem_euclid(8.0);
            if let Some(side) = self.sides.get_mut(eighth as usize) {
                *side = (side.0 + face.gross_m2, side.1 + face.openings_m2);
            }
        }
        let net: f64 = f.faces.iter().map(|q| q.gross_m2 - q.openings_m2).sum();
        let more = [
            f.footprint_m2,
            arch.room_area_m2,
            arch.wall_net_m2,
            arch.wall_volume_m3,
            slabs,
            arch.doors as f64,
            arch.windows as f64,
            hvac.duct_length_m,
            hvac.duct_area_m2,
            hvac.pipe_length_m,
            hvac.terminals as f64,
            hvac.equipment as f64,
            net,
        ];
        self.sums.iter_mut().zip(more).for_each(|(a, b)| *a += b);
        Ok(())
    }

    fn json(&self) -> Value {
        let mut v = sums_json(&self.sums);
        v["level"] = json!(self.level);
        v["elevation"] = json!(self.elevation);
        v["sources"] = json!(self.sources);
        v["facades"] = sides_json(&self.sides);
        v["outlineOpen"] = json!(self.open);
        v
    }
}

fn rounded(v: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    (v * k).round() / k
}

fn sums_json(sums: &[f64; SUMS.len()]) -> Value {
    let map = SUMS.iter().zip(sums).map(|((key, _, _, dec), v)| (key.to_string(), if *dec == 0 { json!(v.round() as u64) } else { json!(rounded(*v, *dec)) }));
    Value::Object(map.collect())
}

fn sides_json(sides: &[(f64, f64); 8]) -> Value {
    let some = SIDES.iter().zip(sides).filter(|(_, s)| s.0 > 0.0);
    some.map(|(n, (g, o))| json!({ "side": n, "grossM2": rounded(*g, 2), "openingsM2": rounded(*o, 2), "netM2": rounded(g - o, 2) })).collect()
}

/// The storeys of `d`, the lowest first: its own objects by level, and the drawings attached on each.
fn storeys(d: &Drawing, warnings: &mut Vec<Value>) -> Result<Vec<Storey>> {
    let north = d.header.f64("NORTHDIRECTION", 0.0);
    let north = if north.is_finite() { north } else { 0.0 };
    let host_mm = HvacUnits::of(d).mm_per_unit;
    let levels = d.levels().iter().map(|l| (Some(l.name.clone()), l.elevation_mm)).chain([(None, 0.0)]);
    let mut out = Vec::new();
    for (level, elevation) in levels {
        let mut st = Storey { level: level.clone().unwrap_or_default(), elevation, ..Storey::default() };
        let mut own = EntityStore::new();
        for e in d.model.iter().filter(|e| cadcraft_doc::same_level(level.as_deref(), cadcraft_doc::level_of(e).as_deref())) {
            let attached = match &e.kind {
                EntityKind::Insert(i) => d.block(&i.block).filter(|b| b.xref_path.is_some()).map(|b| (i, b)),
                _ => None,
            };
            let Some((i, b)) = attached else {
                own.push(e.as_ref().clone());
                continue;
            };
            let inner = cadcraft_3d_render::block_drawing(d, b, true);
            // Sizes are the storey's own: a reference scaled otherwise than from its units to these shows them at another size.
            let to_host = HvacUnits::of(&inner).mm_per_unit / host_mm;
            if (i.scale.x.abs() / to_host - 1.0).abs() > 1e-3 || (i.scale.y.abs() / to_host - 1.0).abs() > 1e-3 {
                warnings.push(json!({ "code": "scaled", "name": b.name }));
            }
            if inner.model.is_empty() {
                warnings.push(json!({ "code": "notLoaded", "name": b.name }));
            }
            if inner.model.iter().any(|e| matches!(&e.kind, EntityKind::Insert(i) if inner.block(&i.block).is_some_and(|b| b.xref_path.is_some()))) {
                warnings.push(json!({ "code": "nested", "name": b.name }));
            }
            st.add(&inner, north, i.rotation, (i.scale.x.signum(), i.scale.y.signum()))?;
            st.sources.push(b.name.clone());
        }
        let mut mine = d.clone();
        mine.model = own;
        st.add(&mine, north, 0.0, (1.0, 1.0))?;
        // A level with nothing on it is still a storey; no level with nothing on it is not.
        if level.is_some() || !st.sources.is_empty() || st.sums.iter().any(|v| *v > 0.0) {
            out.push(st);
        }
    }
    out.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
    Ok(out)
}

/// The workbook: a sheet of the storeys, a sheet of the façades.
fn workbook(list: &[Storey], total: &Storey, french: bool) -> Result<Vec<u8>> {
    let word = |en: &str, fr: &str| SheetCell::head(if french { fr } else { en });
    let name = |s: &Storey| SheetCell::text(if s.level.is_empty() { if french { "Sans niveau" } else { "No level" } } else { &s.level });
    let mut rows = vec![vec![word("Level", "Niveau"), word("Floor (mm)", "Sol (mm)")]];
    rows[0].extend(SUMS.iter().map(|(_, en, fr, _)| word(en, fr)));
    let sums = |s: &Storey| SUMS.iter().zip(s.sums).map(|(q, v)| SheetCell::Num(rounded(v, q.3))).collect::<Vec<_>>();
    for s in list {
        rows.push([name(s), SheetCell::Num(s.elevation)].into_iter().chain(sums(s)).collect());
    }
    rows.push([SheetCell::head("Total"), SheetCell::Empty].into_iter().chain(sums(total)).collect());
    let mut sides = vec![vec![
        word("Level", "Niveau"),
        word("Side", "Orientation"),
        word("Gross (m²)", "Brut (m²)"),
        word("Openings (m²)", "Ouvertures (m²)"),
        word("Net (m²)", "Net (m²)"),
    ]];
    for (s, head) in list.iter().map(|s| (s, name(s))).chain([(total, SheetCell::head("Total"))]) {
        for (k, (g, o)) in s.sides.iter().enumerate().filter(|(_, s)| s.0 > 0.0) {
            // West is Ouest.
            let side = SIDES[k].replace('W', if french { "O" } else { "W" });
            sides.push(vec![head.clone(), SheetCell::text(side), SheetCell::Num(rounded(*g, 2)), SheetCell::Num(rounded(*o, 2)), SheetCell::Num(rounded(g - o, 2))]);
        }
    }
    let mut w = Workbook::new();
    w.sheet(if french { "Étages" } else { "Storeys" }, rows).map_err(doc_err)?;
    w.sheet(if french { "Façades" } else { "Facades" }, sides).map_err(doc_err)?;
    w.to_bytes().map_err(doc_err)
}

fn run_buildingtakeoff(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "buildingtakeoff";
    let french = match str_param(p, "lang").map(str::trim) {
        None | Some("en") => false,
        Some("fr") => true,
        Some(_) => return Err(bad(CMD, "`lang` is fr or en")),
    };
    let mut warnings = Vec::new();
    let list = storeys(s.doc()?, &mut warnings)?;
    let mut total = Storey::default();
    for st in &list {
        total.sums.iter_mut().zip(st.sums).for_each(|(a, b)| *a += b);
        total.sides.iter_mut().zip(st.sides).for_each(|(a, b)| *a = (a.0 + b.0, a.1 + b.1));
        if st.open {
            warnings.push(json!({ "code": "outlineOpen", "name": st.level }));
        }
    }
    let mut out = json!({ "storeys": list.iter().map(Storey::json).collect::<Vec<_>>(), "totals": sums_json(&total.sums), "facades": sides_json(&total.sides), "warnings": warnings });
    if let Some(path) = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty()) {
        if path.len() > 1024 || path.contains('\0') || !path.to_ascii_lowercase().ends_with(".xlsx") {
            return Err(bad(CMD, "`path` is the name of an .xlsx file"));
        }
        crate::file_access::check_write(path).map_err(other)?;
        std::fs::write(path, workbook(&list, &total, french)?).map_err(|e| other(format!("Cannot write {path}: {e}")))?;
        out["path"] = json!(path);
    }
    Ok(out)
}
