//! perso-3d (FORK-3D.md): a drawing that holds every storey side by side taken apart. STOREYFIND reads
//! the storeys from the layouts (each shows one of them) and finds how they stand on one another, from
//! the lines they share; STOREYSPLIT writes a drawing per storey and the building that attaches them.
//! The drawing itself is not changed.

use std::collections::{BTreeMap, HashSet};

use cadcraft_doc::{Drawing, Entity, EntityKind, EntityStore, HvacUnits, Viewport, BlockBoundsCache, extent_bounds_cached, wall_of};
use cadcraft_geom::{Mat3, Vec2};
use serde_json::{Value, json};

use super::blocks::wblock::with_objects;
use super::design::{number, other};
use super::ductconvert::says;
use super::modify::explode_kind;
use super::spacedetect::WALL_WORDS;
use super::{CommandSpec, bad, bool_or, reject_unknown_params, str_param};
use crate::{Result, Session};

/// The height of a storey when nothing says it, mm.
pub(super) const STOREY_MM: f64 = 2800.0;
/// The rank of a roof plan, above any storey.
pub(super) const ROOF: i64 = 1000;
/// Lines shorter than this say little of where a storey stands, mm.
const LONG_MM: f64 = 1000.0;
/// How far from where its sheet puts it a storey is looked for, mm.
pub(super) const REACH_MM: f64 = 25_000.0;
/// Two places nearer than this are the same, mm.
pub(super) const BIN_MM: f64 = 20.0;
/// As many as this alike in direction and length are hatching or a grid, which match anywhere.
const MANY: usize = 40;
/// Lines of different lengths that must agree for a storey to be placed by them.
pub(super) const AGREE: usize = 4;
/// How deep the architect's blocks are opened.
const DEPTH: usize = 3;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("storeyfind", "Find the Storeys", run_find).noundo().params(
            "{} → {storeys: [{layout, name, rank (−1 basement, 0 ground, 1…; 1000 roof; null: the name says no storey), use (whether STOREYSPLIT takes it by default), objects, shift: [dx, dy] \
             (from where it is drawn to where it stands on the others), matched (the lines it shares with another storey), aligned (false: placed as its sheet shows it, to be checked)}]}: \
             the storeys of a drawing that holds them side by side, one per layout, the lowest first",
        ),
        CommandSpec::new("storeysplit", "Split into Storeys", run_split).noundo().params(
            "{folder (where the drawings are written), storeys?: [{layout, name?, height? (mm)}] (default: those STOREYFIND would use), height? (mm, of every storey, default 2800), \
             convert? (default true: PLANCONVERT on each, for walls and openings with a volume), overwrite?: bool} → {building, storeys: [{name, path, elevation, height, objects, converted, aligned}]}: \
             writes a DWG per storey and one that attaches them at their heights, and opens it; this drawing is not changed",
        ),
    ]
}

/// A storey as a layout shows it.
struct Found<'a> {
    layout: &'a str,
    name: String,
    rank: Option<i64>,
    views: Vec<&'a Viewport>,
    /// Model units of paper: the point its sheet's origin shows.
    origin: Vec2,
    area: f64,
    taken: bool,
}

impl Found<'_> {
    fn holds(&self, p: Vec2) -> bool {
        self.views.iter().any(|v| {
            let q = v.model_to_paper(p) - v.center.xy();
            q.x.abs() <= v.width / 2.0 && q.y.abs() <= v.height / 2.0
        })
    }
}

/// `name` in lower case, the French accents taken off.
fn plain(name: &str) -> String {
    let bare = |c: char| match c {
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'à' | 'â' => 'a',
        'ô' => 'o',
        c => c,
    };
    name.to_lowercase().chars().map(bare).collect()
}

/// The storey a name says: « Sous-sol » −1, « RDC » 0, « R+2 » or « Étage 2 » 2, « Toiture » [`ROOF`].
pub(super) fn rank_of(name: &str) -> Option<i64> {
    let n = plain(name);
    let number = |after: &str| -> Option<i64> {
        let at = n.match_indices(after).find(|(i, _)| !n[..*i].chars().next_back().is_some_and(char::is_alphanumeric))?.0 + after.len();
        let rest = n[at..].trim_start_matches([' ', '+', '.', '_']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|v| *v < 200)
    };
    if says(&n, &["toiture", "toit", "terrasse", "comble", "roof"]) {
        return Some(ROOF);
    }
    if let Some(v) = ["r-", "ss", "sous-sol", "sous sol", "basement"].iter().find_map(|w| number(w)) {
        return Some(-v.max(1));
    }
    if ["sous-sol", "sous sol", "basement", "cave"].iter().any(|w| n.contains(w)) || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "ss") {
        return Some(-1);
    }
    if says(&n, &["rdc", "rez", "ground"]) {
        return Some(0);
    }
    ["r+", "r", "etage", "niveau", "niv", "level", "floor", "n+"].iter().find_map(|w| number(w)).or_else(|| {
        // « 1er étage », « 2ème »
        let digits: String = n.trim_start().chars().take_while(char::is_ascii_digit).collect();
        (says(&n, &["etage"]) || n.contains("floor")).then(|| digits.parse().ok()).flatten()
    })
}

/// The storey's own part of a sheet's name: « CVC02 - rdc 1-50 » is « rdc ».
pub(super) fn short(layout: &str) -> String {
    let t = layout.rsplit(" - ").find(|t| rank_of(t).is_some()).unwrap_or(layout);
    let scale = |w: &str| w.strip_prefix('1').and_then(|r| r.strip_prefix(['-', ':', '/'])).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()));
    let kept: Vec<&str> = t.split_whitespace().filter(|w| !scale(w)).collect();
    if kept.is_empty() { layout.trim().to_string() } else { kept.join(" ") }
}

/// The storeys the layouts show, the lowest first.
fn find(d: &Drawing) -> Vec<Found<'_>> {
    let mut sheets: Vec<_> = d.layouts.iter().collect();
    sheets.sort_by_key(|l| l.tab_order);
    let mut out: Vec<Found> = Vec::new();
    for l in sheets {
        let mut views: Vec<&Viewport> = l
            .entities
            .iter()
            .filter_map(|e| if let EntityKind::Viewport(v) = &e.kind { Some(v) } else { None })
            .filter(|v| !v.is_sheet() && v.on && v.scale().is_finite() && v.scale() > 0.0 && v.width > 0.0 && v.height > 0.0)
            .collect();
        views.sort_by(|a, b| (b.width * b.height).total_cmp(&(a.width * a.height)));
        let Some(&main) = views.first() else { continue };
        // A sheet can show a storey in two parts: the views at the same scale that meet the main one in the drawing.
        let corners = |v: &Viewport| [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| v.paper_to_model(v.center.xy() + Vec2::new(x * v.width, y * v.height) / 2.0));
        let inside = |v: &Viewport, p: Vec2| {
            let q = v.model_to_paper(p) - v.center.xy();
            q.x.abs() <= v.width / 2.0 && q.y.abs() <= v.height / 2.0
        };
        views.retain(|v| {
            let meets = corners(v).iter().any(|p| inside(main, *p)) || corners(main).iter().any(|p| inside(v, *p));
            std::ptr::eq(*v, main) || ((v.scale() / main.scale() - 1.0).abs() < 0.01 && meets)
        });
        let name = short(&l.name);
        let area = main.width * main.height / main.scale().powi(2);
        out.push(Found { layout: &l.name, rank: rank_of(&name), name, origin: main.paper_to_model(main.center.xy()), views, area, taken: false });
    }
    // One sheet a storey, the first that says it; with no storey named at all, every sheet.
    let named = out.iter().any(|f| f.rank.is_some());
    let mut seen = HashSet::new();
    for f in &mut out {
        f.taken = if named { f.rank.is_some_and(|r| seen.insert(r)) } else { true };
    }
    out.sort_by_key(|f| f.rank.unwrap_or(ROOF - 1));
    out
}

/// The objects of a storey: those of the drawing in its views. A block that holds the architecture, or that
/// spreads past the views, is opened: its walls are then lines of the storey's drawing.
fn objects<'a>(d: &'a Drawing, f: &Found, cache: &mut BlockBoundsCache<'a>) -> Vec<Entity> {
    fn take<'a>(d: &'a Drawing, f: &Found, e: &Entity, depth: usize, cache: &mut BlockBoundsCache<'a>, out: &mut Vec<Entity>) {
        let b = extent_bounds_cached(d, e, cache);
        if b.is_empty() {
            return;
        }
        if let EntityKind::Insert(i) = &e.kind
            && depth < DEPTH
            && let Some(block) = d.block(&i.block).filter(|b| !b.anonymous && !b.name.starts_with('*'))
        {
            let walls = || block.entities.iter().any(|x| says(&x.common.layer.to_lowercase(), WALL_WORDS));
            let spreads = || ![b.min, b.max, Vec2::new(b.min.x, b.max.y), Vec2::new(b.max.x, b.min.y)].iter().all(|p| f.holds(*p));
            // Only what can meet the views: a storey's block elsewhere is not opened for nothing.
            let near = || {
                let far = (b.max - b.min).len() / 2.0 + f.area.sqrt() * 2.0;
                ((b.min + b.max) / 2.0).dist(f.origin) <= far
            };
            if near()
                && block.entities.len() > 20
                && (walls() || spreads())
                && let Some(parts) = opened(d, e, i)
            {
                parts.iter().for_each(|p| take(d, f, p, depth + 1, cache, out));
                return;
            }
        }
        if f.holds((b.min + b.max) / 2.0) {
            out.push(e.clone());
        }
    }
    let mut out = Vec::new();
    d.model.iter().for_each(|e| take(d, f, e, 0, cache, &mut out));
    out
}

/// The objects of a block reference where it puts them. A dimension or a leader takes the sizes of its text and arrows from a style, which
/// a block drawn in millimetres and placed in metres does not carry along: it is taken apart in the block first.
fn opened(d: &Drawing, e: &Entity, i: &cadcraft_doc::Insert) -> Option<Vec<Entity>> {
    let block = d.block(&i.block)?;
    let m = i.transform(block.base.xy());
    let styled = |k: &EntityKind| matches!(k, EntityKind::Dimension(_) | EntityKind::Leader(_));
    if m.similarity_scale().is_none_or(|f| (f - 1.0).abs() < 1e-6) || !block.entities.iter().any(|x| styled(&x.kind)) {
        return explode_kind(d, e);
    }
    let mut out = explode_kind(d, e)?;
    out.retain(|x| !styled(&x.kind));
    for x in block.entities.iter().filter(|x| styled(&x.kind)) {
        let pieces = match &x.kind {
            EntityKind::Leader(l) => {
                let line = |w: &[cadcraft_geom::Vec3]| Some(EntityKind::Line(cadcraft_doc::Line { a: *w.first()?, b: *w.get(1)? }));
                l.vertices.windows(2).filter_map(line).map(|kind| Entity { kind, ..x.as_ref().clone() }).collect()
            }
            _ => explode_kind(d, x).unwrap_or_default(),
        };
        out.extend(pieces.into_iter().map(|mut p| {
            p.kind.transform(&m);
            p
        }));
    }
    Some(out)
}

/// The long straight lines of a storey by direction and length: the middle of each. In order: a sum taken over them is the same every time.
pub(super) type Lines = BTreeMap<(i64, i64), Vec<Vec2>>;

pub(super) fn lines<'a>(ents: impl IntoIterator<Item = &'a Entity>, mm: f64) -> Lines {
    let mut out = Lines::new();
    let mut add = |a: Vec2, b: Vec2| {
        let len = a.dist(b) * mm;
        if len.is_finite() && len >= LONG_MM {
            let turn = (b - a).angle().to_degrees().rem_euclid(180.0);
            let at = out.entry((((turn * 2.0).round() as i64) % 360, (len / 10.0).round() as i64)).or_default();
            let mid = (a + b) / 2.0;
            // The same line drawn twice counts once.
            if !at.iter().any(|q| q.dist(mid) * mm < BIN_MM) && at.len() <= MANY {
                at.push(mid);
            }
        }
    };
    for e in ents {
        match &e.kind {
            EntityKind::Line(l) => add(l.a.xy(), l.b.xy()),
            EntityKind::LwPolyline(p) => {
                let closing = p.closed.then(|| p.vertices.last().zip(p.vertices.first())).flatten();
                for (a, b) in p.vertices.windows(2).filter_map(|w| w.first().zip(w.get(1))).chain(closing).filter(|(a, _)| a.bulge == 0.0) {
                    add(a.p, b.p);
                }
            }
            _ => {}
        }
    }
    out.retain(|_, v| v.len() <= MANY);
    out
}

/// How far to move `a` to stand on `b`, at most `reach` mm from `guess`, and how many different lines say so.
pub(super) fn stand_on(a: &Lines, b: &Lines, guess: Vec2, mm: f64, reach: f64) -> (Vec2, usize) {
    let bin = |v: Vec2| ((v.x * mm / BIN_MM).round() as i64, (v.y * mm / BIN_MM).round() as i64);
    let mut votes: BTreeMap<(i64, i64), (usize, Vec2)> = BTreeMap::new();
    for (key, from) in a {
        let Some(to) = b.get(key) else { continue };
        // A direction and length votes once for a place: a row of equal windows is not as many proofs.
        let mut mine = HashSet::new();
        for (p, q) in from.iter().flat_map(|p| to.iter().map(move |q| (*p, *q))) {
            let shift = q - p;
            if shift.dist(guess) * mm <= reach && mine.insert(bin(shift)) {
                let v = votes.entry(bin(shift)).or_insert((0, Vec2::ZERO));
                *v = (v.0 + 1, v.1 + shift);
            }
        }
    }
    // As many each way: the nearest, not the one the table gives first.
    let nearer = |v: &(usize, Vec2)| (v.1 / v.0 as f64).dist(guess);
    votes.into_values().max_by(|x, y| x.0.cmp(&y.0).then(nearer(y).total_cmp(&nearer(x)))).map_or((guess, 0), |(n, sum)| (sum / n as f64, n))
}

/// Where each storey stands: how far to move it onto the reference (the ground floor, which stays where it is drawn).
fn place(found: &[Found], ents: &[Vec<Entity>], mm: f64) -> Vec<(Vec2, usize)> {
    let of: Vec<Lines> = ents.iter().map(|e| lines(e, mm)).collect();
    let base = (0..found.len()).find(|i| found[*i].rank == Some(0) && found[*i].taken).or_else(|| (0..found.len()).find(|i| found[*i].taken)).unwrap_or(0);
    let mut out: Vec<Option<(Vec2, usize)>> = vec![None; found.len()];
    if let Some(o) = out.get_mut(base) {
        *o = Some((Vec2::ZERO, of[base].len()));
    }
    // The best placed first, on any storey already placed.
    loop {
        let mut best: Option<(usize, Vec2, usize)> = None;
        for i in (0..found.len()).filter(|i| out[*i].is_none()) {
            for (j, (done, _)) in out.iter().enumerate().filter_map(|(j, o)| o.map(|o| (j, o))) {
                let (shift, n) = stand_on(&of[i], &of[j], found[j].origin - found[i].origin, mm, REACH_MM);
                if best.is_none_or(|b| n > b.2) {
                    best = Some((i, shift + done, n));
                }
            }
        }
        let Some((i, shift, n)) = best else { break };
        out[i] = Some((shift, n));
    }
    out.into_iter().flatten().collect()
}

fn run_find(s: &mut Session, _: &Value) -> Result<Value> {
    let d = s.doc()?;
    let mm = HvacUnits::of(d).mm_per_unit;
    let found = find(d);
    let ents: Vec<Vec<Entity>> = {
        let mut cache = BlockBoundsCache::default();
        found.iter().map(|f| objects(d, f, &mut cache)).collect()
    };
    let at = place(&found, &ents, mm);
    let row = |((f, e), (shift, n)): ((&Found, &Vec<Entity>), &(Vec2, usize))| {
        json!({ "layout": f.layout, "name": f.name, "rank": f.rank, "use": f.taken && !e.is_empty(), "objects": e.len(), "shift": [shift.x, shift.y], "matched": n, "aligned": *n >= AGREE })
    };
    Ok(json!({ "storeys": found.iter().zip(&ents).zip(&at).map(row).collect::<Vec<_>>() }))
}

/// `name` as a file's name.
pub(super) fn file_name(name: &str) -> String {
    name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect::<String>().trim().trim_end_matches('.').to_string()
}

/// The storey's drawing converted: how many objects were made of it.
fn convert(d: Drawing, height: f64) -> Result<(Drawing, u64)> {
    let mut t = Session::new();
    *t.doc_mut()? = d;
    // The steps of a stair are no railings, nor the tag of a door a door.
    let not_built = |n: &str| ["escalier", "stair", "marque", "marker"].iter().any(|w| n.contains(w));
    let ignored: serde_json::Map<String, Value> =
        t.doc()?.layers.iter().filter(|l| not_built(&l.name.to_lowercase())).map(|l| (l.name.clone(), json!("ignore"))).collect();
    let r = t.execute("planconvert", &json!({ "apply": true, "layers": ignored }))?;
    let made = r["done"].as_array().into_iter().flatten().filter_map(|x| x["made"].as_u64()).sum();
    // The conversion makes every wall 2500 high: here they rise to the next storey.
    let walls: Vec<String> = t.doc()?.model.iter().filter(|e| wall_of(e).is_some()).map(|e| e.handle.hex()).collect();
    if !walls.is_empty() {
        t.execute("walledit", &json!({ "handles": walls, "height": height }))?;
    }
    Ok((t.doc()?.clone(), made))
}

fn run_split(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "storeysplit";
    reject_unknown_params(CMD, p, &["folder", "storeys", "height", "convert", "overwrite"])?;
    if cfg!(target_arch = "wasm32") {
        return Err(bad(CMD, "files can't be written in the web build"));
    }
    let folder = str_param(p, "folder").map(str::trim).filter(|t| !t.is_empty() && !t.contains('\0')).ok_or_else(|| bad(CMD, "`folder` is required"))?.to_string();
    let good = |h: f64| (1000.0..=20_000.0).contains(&h);
    let height = number(CMD, p, "height")?.unwrap_or(STOREY_MM);
    let overwrite = bool_or(p, "overwrite", false);
    // The storeys asked for, by layout: the name and height given.
    let asked: Option<BTreeMap<String, (Option<String>, Option<f64>)>> = match p.get("storeys") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(
            a.iter()
                .map(|v| {
                    let layout = str_param(v, "layout").ok_or_else(|| bad(CMD, "each of `storeys` has a `layout`"))?;
                    let name = str_param(v, "name").map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
                    Ok((layout.to_lowercase(), (name, number(CMD, v, "height")?)))
                })
                .collect::<Result<_>>()?,
        ),
        Some(_) => return Err(bad(CMD, "`storeys` is a list")),
    };
    if !good(height) || asked.iter().flat_map(|a| a.values()).any(|(_, h)| h.is_some_and(|h| !good(h))) {
        return Err(bad(CMD, "a storey is 1000 to 20000 mm high"));
    }
    let title = {
        let st = s.docs.get(s.active).ok_or_else(|| bad(CMD, "no drawing open"))?;
        file_name(std::path::Path::new(st.path.as_deref().unwrap_or(&st.title)).file_stem().map(|n| n.to_string_lossy()).as_deref().unwrap_or("Plan"))
    };
    let d = s.doc()?;
    let mm = HvacUnits::of(d).mm_per_unit;
    let mut found = find(d);
    for f in &mut found {
        if let Some(a) = &asked {
            f.taken = a.get(&f.layout.to_lowercase()).is_some_and(|(name, _)| {
                if let Some(n) = name {
                    f.name.clone_from(n);
                }
                true
            });
        }
    }
    if let Some(a) = &asked
        && let Some(none) = a.keys().find(|k| !found.iter().any(|f| f.layout.to_lowercase() == **k))
    {
        return Err(bad(CMD, format!("no layout `{none}` shows a storey")));
    }
    found.retain(|f| f.taken);
    let mut ents: Vec<Vec<Entity>> = {
        let mut cache = BlockBoundsCache::default();
        found.iter().map(|f| objects(d, f, &mut cache)).collect()
    };
    let mut k = 0;
    found.retain(|_| {
        k += 1;
        !ents[k - 1].is_empty()
    });
    ents.retain(|e| !e.is_empty());
    if found.is_empty() {
        return Err(bad(CMD, "no layout shows a storey of this drawing"));
    }
    let mut names = HashSet::new();
    if let Some(f) = found.iter().find(|f| !names.insert(f.name.to_lowercase())) {
        return Err(bad(CMD, format!("two storeys are named {}", f.name)));
    }
    let at = place(&found, &ents, mm);
    let heights: Vec<f64> = found.iter().map(|f| asked.as_ref().and_then(|a| a.get(&f.layout.to_lowercase())?.1).unwrap_or(height)).collect();
    // The ground floor is at 0 and what is under it below.
    let under: f64 = found.iter().zip(&heights).filter(|(f, _)| f.rank.is_some_and(|r| r < 0)).map(|(_, h)| h).sum();
    let dir = std::path::Path::new(&folder);
    let path_of = |name: &str| dir.join(format!("{title} - {name}.dwg")).to_string_lossy().into_owned();
    let building = path_of("Bâtiment");
    let paths: Vec<String> = found.iter().map(|f| path_of(&file_name(&f.name))).collect();
    if let Some(there) = paths.iter().chain([&building]).find(|p| !overwrite && std::path::Path::new(p).exists()) {
        return Err(bad(CMD, format!("{there} is already there: give another folder, or overwrite")));
    }
    let hooks = super::file::io().ok_or_else(|| bad(CMD, "file formats are not available in this build"))?;
    let converts = bool_or(p, "convert", true);
    let plan: Vec<Drawing> = ents
        .iter()
        .zip(&at)
        .map(|(e, (shift, _))| {
            let m = Mat3::translate(*shift);
            let mut one = with_objects(
                d,
                e.iter().map(|e| {
                    let mut e = e.clone();
                    e.kind.transform(&m);
                    e
                }),
            );
            // The architect's layers are often locked: the storey is there to be worked on.
            one.layers.iter_mut().for_each(|l| l.locked = false);
            one.levels.clear();
            one
        })
        .collect();
    let of_file = |(((one, f), h), path): (((Drawing, &Found), &f64), &String)| -> Result<(usize, u64)> {
        let (one, made) = if converts && f.rank != Some(ROOF) { convert(one, *h)? } else { (one, 0) };
        let bytes = (hooks.write)(&one, path).map_err(other)?;
        super::exchange::write_file(CMD, path, &bytes)?;
        Ok((one.model.len(), made))
    };
    // Held to the automation's folders before anything is written, here: the roots are this thread's.
    paths.iter().chain([&building]).try_for_each(|p| crate::file_access::check_write(p).map_err(other))?;
    // Each storey apart, at the same time.
    let done: Vec<Result<(usize, u64)>> = std::thread::scope(|sc| {
        let of_file = &of_file;
        let work: Vec<_> = plan.into_iter().zip(&found).zip(&heights).zip(&paths).map(|w| sc.spawn(move || of_file(w))).collect();
        work.into_iter().map(|w| w.join().unwrap_or_else(|_| Err(other("a storey could not be converted")))).collect()
    });
    let (mut rows, mut floor) = (Vec::new(), -under);
    for ((((f, r), (_, n)), h), path) in found.iter().zip(done).zip(&at).zip(&heights).zip(&paths) {
        let (count, made) = r?;
        rows.push(json!({ "name": f.name, "path": path, "elevation": floor, "height": h, "objects": count, "converted": made, "aligned": *n >= AGREE }));
        floor += h;
    }
    // The building: an empty drawing in the same units and with the same north, each storey attached at its height.
    let mut whole = Drawing::new_metric();
    whole.model = EntityStore::new();
    for k in ["INSUNITS", "MEASUREMENT", "NORTHDIRECTION"] {
        if let Some(v) = d.header.get(k).cloned() {
            whole.header.set(k, v);
        }
    }
    s.open_drawing(whole, &format!("{title} - Bâtiment.dwg"), None);
    s.execute("saveas", &json!({ "path": building, "overwrite": overwrite }))?;
    for r in &rows {
        let file = std::path::Path::new(r["path"].as_str().unwrap_or_default()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        s.execute("storeyattach", &json!({ "path": file, "level": r["name"], "elevation": r["elevation"], "height": r["height"] }))?;
    }
    s.execute("qsave", &json!({}))?;
    s.execute("zoom", &json!({ "mode": "extents" }))?;
    Ok(json!({ "building": building, "storeys": rows }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// To the last digit, or the same drawing taken apart twice gives two buildings.
    #[test]
    fn a_storey_stands_at_the_same_place_every_time() {
        let storey = |shift: Vec2| -> Vec<Entity> {
            let line = |k: u32| {
                let (x, y) = (f64::from(k) * 1234.1 / 3.0, f64::from(k * k) * 0.7);
                let end = Vec2::new(x + 2000.0 + 37.3 * f64::from(k), y);
                let own = 0.1 * f64::from(k).sin();
                let at = |p: Vec2| (p + shift * (1.0 + own * 1e-4)).to3(0.0);
                Entity::new(cadcraft_doc::Handle(1), EntityKind::Line(cadcraft_doc::Line { a: at(Vec2::new(x, y)), b: at(end) }))
            };
            (1..60).map(line).collect()
        };
        let (below, above) = (storey(Vec2::ZERO), storey(Vec2::new(1000.1, 700.0 / 3.0)));
        let found = || stand_on(&lines(&below, 1.0), &lines(&above, 1.0), Vec2::ZERO, 1.0, REACH_MM);
        let first = found();
        assert!(first.1 > 20, "{first:?}");
        for _ in 0..20 {
            assert_eq!(found(), first);
        }
    }

    #[test]
    fn a_sheet_s_name_says_its_storey() {
        for (name, short_name, rank) in [
            ("CVC01 - Sous sol", "Sous sol", Some(-1)),
            ("CVC02 - rdc 1-50", "rdc", Some(0)),
            ("CVC03 - R1", "R1", Some(1)),
            ("R+2", "R+2", Some(2)),
            ("Niveau 3", "Niveau 3", Some(3)),
            ("Plan - R-2", "R-2", Some(-2)),
            ("2ème étage", "2ème étage", Some(2)),
            ("CVC07 - Toiture", "Toiture", Some(ROOF)),
            ("Schéma", "Schéma", None),
            ("Détail 3", "Détail 3", None),
        ] {
            assert_eq!((short(name).as_str(), rank_of(&short(name))), (short_name, rank), "{name}");
        }
    }
}
