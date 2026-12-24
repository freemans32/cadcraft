//! perso-3d (FORK-3D.md): a folder with a drawing per storey put together. BUILDINGASSEMBLE reads the storeys from the names of the files, finds how
//! they stand on one another from the walls they share, and writes the building that attaches them. The drawings of the storeys are only read.

use std::path::{Path, PathBuf};

use cadcraft_doc::{Drawing, Entity, EntityKind, HVal, HvacUnits, Line, Space, level_of, slab_of, wall_of};
use cadcraft_geom::{Vec2, Vec3};
use serde_json::{Value, json};

use super::design::{number, other};
use super::storey_split::{AGREE, BIN_MM, Lines, REACH_MM, ROOF, STOREY_MM, file_name, lines, rank_of, short, stand_on};
use super::{CommandSpec, bad, bool_or, reject_unknown_params, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "buildingassemble";
/// The most drawings of a folder looked at, and how many at the same time: each is held whole in memory while it is read.
const MAX_FILES: usize = 60;
const MAX_TOGETHER: usize = 6;
/// What the building's own file is named after.
const BUILDING: &str = "Bâtiment";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Assemble a Building", run).noundo().params(
        "{folder (its DWG and DXF files, a storey each) or storeys: [{path, name? (the level; two drawings with the same one stand on it together), height? (mm), \
         at?: [x, y] (mm: where its origin goes; found from the walls it shares when left out)}], preview?: bool (only say what would be done), building? (the file written, \
         default « <folder> - Bâtiment.dwg » in the folder), overwrite?: bool} → {building, storeys: [{path, name, rank (−1 basement, 0 ground, 1…; 1000 roof; null: the name says no \
         storey), use (whether it is taken by default), elevation, height, walls, at, matched (the lines it shares), aligned (false: to be checked)} | {path, error}]}: a drawing that attaches the \
         storeys at their heights, and is opened; the height of a storey is that of most of its walls, else 2800, and the slab above them; the drawings of the storeys are not changed",
    )]
}

/// What the drawing of a storey says of it, in mm.
struct Facts {
    lines: Lines,
    middle: Vec2,
    size: Vec2,
    walls: usize,
    height: Option<f64>,
    /// How thick the slab it stands on is.
    slab: f64,
    mm: f64,
    /// Where its insertion base is: what an attached drawing is placed by.
    base: Vec2,
    north: Option<HVal>,
    /// It is itself a building: it attaches storeys.
    building: bool,
}

/// The height most of the walls of `d` have, mm: the largest of those as common.
fn wall_height(heights: &[f64]) -> Option<f64> {
    let mut count = std::collections::BTreeMap::<i64, usize>::new();
    for h in heights {
        *count.entry(h.round() as i64).or_default() += 1;
    }
    let best = count.into_iter().max_by_key(|(h, n)| (*n, *h))?.0 as f64;
    good_height(best).then_some(best)
}

fn good_height(h: f64) -> bool {
    (1000.0..=20_000.0).contains(&h)
}

impl Facts {
    fn of(d: &Drawing) -> Facts {
        let mm = HvacUnits::of(d).mm_per_unit;
        let mut heights = Vec::new();
        let mut axes: Vec<Entity> = Vec::new();
        for e in d.model.iter() {
            let (Some(w), EntityKind::Insert(i)) = (wall_of(e), &e.kind) else { continue };
            heights.push(w.height);
            let m = i.transform(Vec2::ZERO);
            let path: Vec<Vec2> = w.centreline().iter().map(|p| m.apply(*p)).collect();
            let closing = w.closed.then(|| path.last().zip(path.first())).flatten();
            for (a, b) in path.windows(2).filter_map(|w| w.first().zip(w.get(1))).chain(closing) {
                axes.push(Entity { kind: EntityKind::Line(Line { a: Vec3::new(a.x, a.y, 0.0), b: Vec3::new(b.x, b.y, 0.0) }), ..e.as_ref().clone() });
            }
        }
        // ponytail: the lines inside blocks are not looked at; a plan not converted, all in one block, is placed by its origin.
        let mut own = lines(d.model.iter().map(AsRef::as_ref).chain(&axes), mm);
        own.values_mut().flatten().for_each(|p| *p = *p * mm);
        let b = d.extents(&Space::Model);
        let (middle, size) = if b.is_empty() { (Vec2::ZERO, Vec2::ZERO) } else { ((b.min + b.max) * (mm / 2.0), (b.max - b.min) * mm) };
        let attached = |e: &Entity| matches!(&e.kind, EntityKind::Insert(i) if d.block(&i.block).is_some_and(|b| b.xref_path.is_some()));
        Facts {
            lines: own,
            middle,
            size,
            walls: heights.len(),
            height: wall_height(&heights),
            slab: d.model.iter().filter_map(|e| slab_of(e.as_ref())).filter(|s| s.elevation_mm.abs() < 1.0).map(|s| s.thickness_mm).fold(0.0, f64::max),
            mm,
            base: d.header.point("INSBASE").filter(|p| p.x.is_finite() && p.y.is_finite()).map_or(Vec2::ZERO, |p| p.xy()) * mm,
            north: d.header.get("NORTHDIRECTION").cloned(),
            building: d.model.iter().any(|e| level_of(e).is_some() && attached(e)),
        }
    }

    /// How far to move this storey to stand on `b`, how many lines say so, and whether that is enough. The plans of a building are most often drawn
    /// at the same place: a few walls that agree there are worth more than a few that agree elsewhere.
    fn stand(&self, b: &Facts) -> (Vec2, usize, bool) {
        let here = stand_on(&self.lines, &b.lines, Vec2::ZERO, 1.0, 2.0 * BIN_MM);
        let centres = b.middle - self.middle;
        let there = [Vec2::ZERO, centres].map(|g| stand_on(&self.lines, &b.lines, g, 1.0, REACH_MM)).into_iter().max_by_key(|v| v.1).unwrap_or_default();
        if there.1 >= AGREE && there.1 > here.1 {
            return (there.0, there.1, true);
        }
        // Drawn far from one another, with nothing in common: one over the other all the same.
        let apart = centres.x.abs() > (self.size.x + b.size.x) / 2.0 || centres.y.abs() > (self.size.y + b.size.y) / 2.0;
        (if apart && here.1 == 0 { centres } else { Vec2::ZERO }, here.1, here.1 > 0)
    }
}

/// A storey of the building, as asked and as read.
struct Storey {
    path: String,
    name: String,
    rank: Option<i64>,
    height: Option<f64>,
    at: Option<Vec2>,
    facts: Result<Facts>,
    take: bool,
}

/// The drawings of `folder`, by name; not the building made of them before.
fn drawings(folder: &Path) -> Result<Vec<PathBuf>> {
    let drawing = |p: &Path| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dwg") || e.eq_ignore_ascii_case("dxf"));
    let made = |p: &Path| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(&format!(" - {BUILDING}")));
    crate::file_access::check_read(folder).map_err(other)?;
    let list = std::fs::read_dir(folder).map_err(|e| bad(CMD, format!("{}: {e}", folder.display())))?;
    let mut out: Vec<PathBuf> = list.flatten().map(|e| e.path()).filter(|p| drawing(p) && !made(p)).collect();
    out.sort();
    if out.is_empty() || out.len() > MAX_FILES {
        return Err(bad(CMD, format!("{}: 1 to {MAX_FILES} drawings are needed, there are {}", folder.display(), out.len())));
    }
    Ok(out)
}

/// The storeys asked for, not read yet.
fn asked(p: &Value) -> Result<Vec<(String, Option<String>, Option<f64>, Option<Vec2>)>> {
    match (str_param(p, "folder").map(str::trim).filter(|t| !t.is_empty() && !t.contains('\0')), p.get("storeys")) {
        (Some(f), None | Some(Value::Null)) => Ok(drawings(Path::new(f))?.into_iter().map(|p| (p.to_string_lossy().into_owned(), None, None, None)).collect()),
        (_, Some(Value::Array(a))) if (1..=MAX_FILES).contains(&a.len()) => a
            .iter()
            .map(|v| {
                let path = str_param(v, "path").filter(|t| !t.trim().is_empty() && !t.contains('\0')).ok_or_else(|| bad(CMD, "each of `storeys` has a `path`"))?;
                let name = str_param(v, "name").map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
                let height = number(CMD, v, "height")?;
                if height.is_some_and(|h| !good_height(h)) {
                    return Err(bad(CMD, "a storey is 1000 to 20000 mm high"));
                }
                let at = match v.get("at") {
                    None | Some(Value::Null) => None,
                    Some(q) => {
                        let xy = |k: usize| q.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
                        Some(xy(0).zip(xy(1)).map(|(x, y)| Vec2::new(x, y)).ok_or_else(|| bad(CMD, "`at` is [x, y], in mm"))?)
                    }
                };
                Ok((path.to_string(), name, height, at))
            })
            .collect(),
        _ => Err(bad(CMD, format!("`folder`, or `storeys` with 1 to {MAX_FILES} drawings, is required"))),
    }
}

/// The storeys read, the lowest first, each at its place: how far it is moved, the lines that say so, and whether they are enough.
fn storeys(p: &Value) -> Result<Vec<(Storey, (Vec2, usize, bool))>> {
    let list = asked(p)?;
    let from_folder = !p.get("storeys").is_some_and(Value::is_array);
    let roots = crate::file_access::current();
    let read = super::together::together(&list, MAX_TOGETHER, |(path, ..)| {
        // The folders automation is held to are those of the thread that asked.
        crate::file_access::confine(roots.as_ref(), || {
            let mut t = Session::new();
            t.execute("open", &json!({ "path": path }))?;
            Ok(Facts::of(t.doc()?))
        })
    });
    let mut out: Vec<Storey> = list
        .into_iter()
        .zip(read)
        .map(|((path, name, height, at), facts)| {
            let stem = Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let own = short(&stem);
            let rank = name.as_deref().and_then(rank_of).or_else(|| rank_of(&own));
            Storey { path, name: name.unwrap_or(own), rank, height, at, facts: facts.unwrap_or_else(|| Err(other("the drawing could not be read"))), take: !from_folder }
        })
        .collect();
    out.sort_by_key(|s| s.rank.unwrap_or(ROOF - 1));
    if from_folder {
        // One drawing a storey: the one with the most walls (the converted copy, not the plan it was made from).
        let walls = |s: &Storey| s.facts.as_ref().map_or(0, |f| f.walls);
        let named = out.iter().any(|s| s.rank.is_some());
        let best: Vec<bool> = out
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let fit = s.facts.as_ref().is_ok_and(|f| !f.building) && (s.rank.is_some() || !named);
                let beaten = |(j, o): (usize, &Storey)| {
                    j != i && s.rank.is_some() && o.rank == s.rank && o.facts.as_ref().is_ok_and(|f| !f.building) && (walls(o), i) > (walls(s), j)
                };
                fit && !out.iter().enumerate().any(beaten)
            })
            .collect();
        out.iter_mut().zip(best).for_each(|(s, b)| s.take = b);
    }
    let at = place(&out);
    Ok(out.into_iter().zip(at).collect())
}

/// Where each storey stands on the ground floor, which stays where it is drawn: the best placed first, on any already placed.
fn place(list: &[Storey]) -> Vec<(Vec2, usize, bool)> {
    let read: Vec<Option<&Facts>> = list.iter().map(|s| s.facts.as_ref().ok()).collect();
    let mut out: Vec<Option<(Vec2, usize, bool)>> = list.iter().zip(&read).map(|(s, f)| s.at.map(|at| (at, 0, true)).or_else(|| f.is_none().then_some((Vec2::ZERO, 0, false)))).collect();
    let free = |i: &usize| out[*i].is_none() && list[*i].take;
    let base = (0..list.len()).filter(free).find(|i| list[*i].rank == Some(0)).or_else(|| (0..list.len()).find(free));
    // Beside a storey whose place is given, the others are looked for from it.
    if let Some(b) = base.filter(|_| !list.iter().any(|s| s.at.is_some())) {
        out[b] = Some((Vec2::ZERO, read[b].map_or(0, |f| f.lines.len()), true));
    }
    loop {
        let mut best: Option<(usize, (Vec2, usize, bool))> = None;
        for (i, a) in read.iter().enumerate().filter_map(|(i, f)| Some((i, (*f)?))).filter(|(i, _)| out[*i].is_none()) {
            for (done, b) in out.iter().zip(&read).filter_map(|(o, f)| (*o).zip(*f)) {
                let (shift, n, sure) = a.stand(b);
                if best.is_none_or(|(_, v)| (sure, n) > (v.2, v.1)) {
                    best = Some((i, (shift + done.0, n, sure && done.2)));
                }
            }
        }
        let Some((i, v)) = best else { break };
        out[i] = Some(v);
    }
    out.into_iter().map(|o| o.unwrap_or((Vec2::ZERO, 0, false))).collect()
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["folder", "storeys", "preview", "building", "overwrite"])?;
    if cfg!(target_arch = "wasm32") {
        return Err(bad(CMD, "files can't be read by folder in the web build"));
    }
    let list = storeys(p)?;
    let preview = bool_or(p, "preview", false);
    // The ground floor is at 0 and what is under it below; two drawings of one level stand on it together.
    // (name, height, basement, whether its height was given, the slab it stands on)
    let mut levels: Vec<(String, f64, bool, bool, f64)> = Vec::new();
    for (st, _) in list.iter().filter(|x| x.0.take) {
        let facts = st.facts.as_ref().ok();
        let (given, slab) = (st.height.is_some(), facts.map_or(0.0, |f| f.slab));
        let own = st.height.or_else(|| facts?.height);
        match levels.iter_mut().find(|l| l.0.eq_ignore_ascii_case(&st.name)) {
            Some(l) => {
                if let Some(h) = st.height {
                    (l.1, l.3) = (h, true);
                }
                l.4 = l.4.max(slab);
            }
            None => levels.push((st.name.clone(), own.unwrap_or(STOREY_MM), st.rank.is_some_and(|r| r < 0), given, slab)),
        }
    }
    // The walls stop under the slab of the storey above: its thickness is part of the height.
    let above: Vec<f64> = levels.iter().skip(1).map(|l| l.4).chain([0.0]).collect();
    levels.iter_mut().zip(above).filter(|(l, _)| !l.3).for_each(|(l, slab)| l.1 += slab);
    let mut floor = -levels.iter().filter(|l| l.2).map(|l| l.1).sum::<f64>();
    let floors: Vec<(String, f64, f64)> = levels
        .into_iter()
        .map(|(name, h, ..)| {
            floor += h;
            (name, floor - h, h)
        })
        .collect();
    let on = |name: &str| floors.iter().find(|l| l.0.eq_ignore_ascii_case(name));
    let row = |(st, (at, n, sure)): &(Storey, (Vec2, usize, bool))| match &st.facts {
        Err(e) => json!({ "path": st.path, "name": st.name, "rank": st.rank, "use": false, "error": e.to_string() }),
        Ok(f) => {
            let l = on(&st.name).filter(|_| st.take);
            json!({
                "path": st.path, "name": st.name, "rank": st.rank, "use": st.take, "elevation": l.map(|l| l.1), "height": l.map_or(st.height.or(f.height).unwrap_or(STOREY_MM), |l| l.2),
                "walls": f.walls, "at": [at.x, at.y], "matched": n, "aligned": sure,
            })
        }
    };
    let rows: Vec<Value> = list.iter().map(row).collect();
    let first = list.first().map(|x| PathBuf::from(&x.0.path)).unwrap_or_default();
    let dir = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let title = dir.file_name().map(|n| file_name(&n.to_string_lossy())).filter(|t| !t.is_empty()).unwrap_or_else(|| "Plan".into());
    let building = str_param(p, "building").map(str::trim).filter(|t| !t.is_empty()).map_or_else(|| dir.join(format!("{title} - {BUILDING}.dwg")), PathBuf::from);
    let said = building.to_string_lossy().into_owned();
    if preview {
        return Ok(json!({ "building": said, "storeys": rows }));
    }
    // A storey that can't be read would be missing without a word.
    if let Some((st, e)) = list.iter().filter(|x| x.0.take).find_map(|x| Some((&x.0, x.0.facts.as_ref().err()?))) {
        return Err(EngineError::Other(format!("{}: {e}", st.path)));
    }
    if floors.is_empty() {
        return Err(bad(CMD, "none of these drawings is a storey"));
    }
    if list.iter().any(|x| Path::new(&x.0.path) == building) {
        return Err(bad(CMD, "the building can't be written over one of its storeys"));
    }
    let overwrite = bool_or(p, "overwrite", false);
    if !overwrite && building.exists() {
        return Err(bad(CMD, format!("{said} is already there: give another name, or overwrite")));
    }
    crate::file_access::check_write(&building).map_err(other)?;
    let mut whole = Drawing::new_metric();
    whole.header.set("INSUNITS", HVal::Int(4));
    let ground = list.iter().filter(|x| x.0.take).min_by_key(|x| x.0.rank.unwrap_or(ROOF).abs());
    if let Some(north) = ground.and_then(|x| x.0.facts.as_ref().ok()?.north.clone()) {
        whole.header.set("NORTHDIRECTION", north);
    }
    s.open_drawing(whole, &building.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), None);
    s.execute("saveas", &json!({ "path": said, "overwrite": overwrite }))?;
    let beside = building.parent().unwrap_or(Path::new(""));
    let mut there: Vec<String> = Vec::new();
    for (st, (at, ..)) in list.iter().filter(|x| x.0.take) {
        let (Some(l), Ok(f)) = (on(&st.name), &st.facts) else { continue };
        let file = Path::new(&st.path);
        // Beside the building, its name alone: the folder can be moved.
        let path = file.strip_prefix(beside).unwrap_or(file).to_string_lossy().into_owned();
        let at = *at + f.base;
        let mut q = json!({ "path": path, "level": l.0, "at": [at.x, at.y], "scale": f.mm });
        if !there.contains(&l.0) {
            (q["elevation"], q["height"]) = (json!(l.1), json!(l.2));
            there.push(l.0.clone());
        }
        s.execute("storeyattach", &q)?;
    }
    s.execute("qsave", &json!({}))?;
    s.execute("zoom", &json!({ "mode": "extents" }))?;
    Ok(json!({ "building": said, "storeys": rows }))
}
