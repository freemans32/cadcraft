//! WALLCONVERT: the walls of a plan drawn elsewhere, made CADCraft walls. A wall drawn there is two parallel lines, its faces, 50 to 700 mm
//! apart: each such pair becomes a wall along their middle, of the library style whose thickness is the nearest (a plasterboard partition for a
//! thin wall, a masonry and insulation build-up for a thick one), else of a style « Converted wall N mm » whose one layer is of an unknown
//! material (so the loads keep the table's U until the style's layers are given). The lines drawn are left as they are;
//! the walls go on CADCraft's wall layer.

use cadcraft_doc::{ComponentFunction, WallComponent, WallJustification, WallParams, WallStyle, WallUnits};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::ductconvert::says;
use super::spacedetect::{WALL_WORDS, plan};
use super::{CommandSpec, bad, bool_or, f64_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "wallconvert";

/// Most walls one call makes.
const MAX_WALLS: usize = 5000;

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Convert Lines to Walls", run).menu(&["Draw", "HVAC", "Convert Lines to Walls"]).params(
        "{layers? ([names] of the layers the walls are drawn on; absent: those whose name says mur, cloison, wall…), shown? (true: every layer \
         shown instead, after the others are turned off), thinnest? thickest? (mm \
         between a wall's faces, default 50 and 700), height? (mm, default 2500), styles? ({\"72\": \"Partition 72/48\"}: the library style to give the walls of a \
         thickness, instead of the one found), single? (mm: a line with no face across from it is a wall of this thickness along the line; default 0, such lines are left), library? (false: no library style, only plain converted walls of an unknown material; default true), apply? (false: only listed)} → {walls: [{thickness (mm), length (m), layer, style}], groups: [{thickness, count, \
         length (m), style, found (false: no library style is near, a plain converted one is made), pieces: [{a, b, layer}]}], styles: [names], handles? (when applied)}. A wall takes the library style whose \
         thickness is the nearest (a plasterboard partition for a thin wall, a masonry and insulation build-up for a thick one). Each pair of parallel lines that face each other becomes a wall along their \
         middle; with no library style near, its style's one layer is of an unknown material, the loads taking the table's U for it until its layers are given.",
    )]
}

/// A wall found: its middle line, drawing units, and its thickness, mm.
struct Found {
    a: Vec2,
    b: Vec2,
    thick_mm: f64,
    /// The layer of the face it was found from.
    layer: String,
}

/// The straight pieces of the curves of `layers`, at least `shortest` long, drawing units.
fn pieces(d: &cadcraft_doc::Drawing, layers: &[String], shortest: f64) -> Vec<(Vec2, Vec2, String)> {
    let taken = plan(d, false);
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let tol = super::hatch::outline_tol(ext);
    let mut out = Vec::new();
    for (e, layer, _) in &taken.curves {
        // Not the windows' and doors': their frames are parallel lines too.
        if !layers.iter().any(|l| l.eq_ignore_ascii_case(layer)) || cadcraft_doc::drawn_opening_kind(layer).is_some() {
            continue;
        }
        for pl in super::hatch::object_polys(d, e, tol, ext) {
            for w in pl.windows(2) {
                if let (Some(&a), Some(&b)) = (w.first(), w.get(1))
                    && a.dist(b) >= shortest
                {
                    out.push((a, b, layer.clone()));
                }
            }
        }
    }
    out
}

/// The walls of `pieces`: each piece paired with the nearest parallel piece facing it `thinnest` to `thickest` away (drawing units) over
/// at least `shortest`, the wall along the middle of the length they share; a wall already found along the same line is not found again.
fn walls(pieces: &[(Vec2, Vec2, String)], thinnest: f64, thickest: f64, shortest: f64, mm: f64, single_mm: f64) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    // ponytail: every pair of pieces compared, O(n²), fine for the few thousand lines of a floor; a grid of buckets if plans grow past that.
    for (i, (a, b, layer)) in pieces.iter().enumerate() {
        let (a, b) = (*a, *b);
        let len = a.dist(b);
        let dir = (b - a) / len;
        let normal = Vec2::new(-dir.y, dir.x);
        let mut best: Option<(f64, f64, f64)> = None;
        for (j, (c, e, _)) in pieces.iter().enumerate() {
            let (c, e) = (*c, *e);
            if i == j {
                continue;
            }
            let other = (e - c) / c.dist(e);
            if (dir.x * other.y - dir.y * other.x).abs() > 0.03 {
                continue;
            }
            let off = (c - a).dot(normal);
            if !(thinnest..=thickest).contains(&off.abs()) {
                continue;
            }
            let (s, t) = ((c - a).dot(dir), (e - a).dot(dir));
            let (lo, hi) = (s.min(t).max(0.0), s.max(t).min(len));
            if hi - lo < shortest {
                continue;
            }
            if best.is_none_or(|x| off.abs() < x.0.abs()) {
                best = Some((off, lo, hi));
            }
        }
        let Some((off, lo, hi)) = best else {
            // A line with no face across from it (a wall drawn with one line): a wall of the thickness given, on the line, when asked for.
            if single_mm > 0.0 && len * mm >= 600.0 && out.len() < MAX_WALLS {
                out.push(Found { a, b, thick_mm: single_mm, layer: layer.clone() });
            }
            continue;
        };
        let (p, q) = (a + dir * lo + normal * (off / 2.0), a + dir * hi + normal * (off / 2.0));
        let thick_mm = (off.abs() * mm / 5.0).round() * 5.0;
        // A wall on the same line, as thick, that it overlaps or touches (the same wall seen from its other face, or its next piece):
        // the two make one.
        let same = out.iter_mut().find(|w| {
            let wd = (w.b - w.a) / w.a.dist(w.b).max(1e-12);
            let n = Vec2::new(-wd.y, wd.x);
            let along = |x: Vec2| (x - w.a).dot(wd);
            (w.thick_mm - thick_mm).abs() <= 10.0
                && (p - w.a).dot(n).abs() < thinnest / 2.0
                && (q - w.a).dot(n).abs() < thinnest / 2.0
                && along(p).max(along(q)) >= -off.abs()
                && along(p).min(along(q)) <= w.a.dist(w.b) + off.abs()
        });
        match same {
            Some(w) => {
                let wd = (w.b - w.a) / w.a.dist(w.b).max(1e-12);
                let along = |x: Vec2| (x - w.a).dot(wd);
                let (lo, hi) = (along(p).min(along(q)).min(0.0), along(p).max(along(q)).max(w.a.dist(w.b)));
                let start = w.a;
                (w.a, w.b) = (start + wd * lo, start + wd * hi);
            }
            None => out.push(Found { a: p, b: q, thick_mm, layer: layer.clone() }),
        }
        if out.len() >= MAX_WALLS {
            break;
        }
    }
    // A wall within a thicker one (a partition drawn with the lines of its studs as well as its faces) is part of it.
    let within = |small: &Found, big: &Found| {
        let len = big.a.dist(big.b).max(1e-12);
        let wd = (big.b - big.a) / len;
        let n = Vec2::new(-wd.y, wd.x);
        let along = |x: Vec2| (x - big.a).dot(wd);
        let room = (big.thick_mm - small.thick_mm) / 2.0 / mm + thinnest / 4.0;
        let sd = (small.b - small.a) / small.a.dist(small.b).max(1e-12);
        let shared = along(small.a).max(along(small.b)).min(len) - along(small.a).min(along(small.b)).max(0.0);
        big.thick_mm > small.thick_mm + 5.0
            && (wd.x * sd.y - wd.y * sd.x).abs() < 0.03
            && (small.a - big.a).dot(n).abs() <= room
            && (small.b - big.a).dot(n).abs() <= room
            && shared >= 0.8 * small.a.dist(small.b)
    };
    let keep: Vec<bool> = out.iter().map(|w| !out.iter().any(|o| within(w, o))).collect();
    out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(w, _)| w).collect()
}

/// The thickness under which a wall is a partition, mm.
const PARTITION_MAX_MM: f64 = 140.0;

/// The library style that suits a wall `thick_mm` thick, with the nearest thickness: a plasterboard partition for a thin wall (a plaster block
/// comes second), a masonry, concrete or timber build-up for a thick one. `None` when none is near enough (25 mm for a partition, 12 mm or 10 %
/// for a thick wall).
fn library_style(thick_mm: f64) -> Option<WallStyle> {
    let partition = thick_mm <= PARTITION_MAX_MM;
    cadcraft_doc::standard_wall_styles()
        .into_iter()
        .filter(|st| st.glazed_above_mm.is_none() && st.default_height >= 1000.0)
        .filter(|st| (st.name.starts_with("Partition") || st.name.starts_with("Plaster block")) == partition)
        .map(|st| {
            // Plasterboard partitions are what a plan has, plaster blocks only when they fit much better.
            let penalty = if st.name.starts_with("Plaster block") { 15.0 } else { 0.0 };
            ((st.thickness() - thick_mm).abs() + penalty, st)
        })
        .filter(|(gap, _)| *gap <= if partition { 25.0 } else { (0.1 * thick_mm).max(12.0) })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, st)| st)
}

/// The style of a converted wall `thick_mm` thick: one layer of a material not known.
fn style(thick_mm: f64, height_mm: f64) -> WallStyle {
    WallStyle {
        name: format!("Converted wall {thick_mm:.0} mm"),
        description: "A wall of a plan drawn elsewhere: give its layers for its U to be worked out.".into(),
        components: vec![WallComponent::new("Unknown material", thick_mm, ComponentFunction::Structure)],
        default_height: height_mm,
        glazed_above_mm: None,
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["layers", "shown", "thinnest", "thickest", "height", "styles", "library", "single", "apply"])?;
    let apply = bool_or(p, "apply", false);
    let (thinnest, thickest) = (f64_or(p, "thinnest", 50.0), f64_or(p, "thickest", 700.0));
    if !(thinnest.is_finite() && thickest.is_finite() && 10.0 <= thinnest && thinnest < thickest && thickest <= 2000.0) {
        return Err(bad(CMD, "`thinnest` and `thickest` are 10 to 2000 mm, the first below the second."));
    }
    let single = f64_or(p, "single", 0.0);
    if !(single == 0.0 || (10.0..=2000.0).contains(&single)) {
        return Err(bad(CMD, "`single` is 0 (off) or 10 to 2000 mm."));
    }
    let height = f64_or(p, "height", 2500.0);
    if !(height.is_finite() && (500.0..=20_000.0).contains(&height)) {
        return Err(bad(CMD, "`height` is 500 to 20000 mm."));
    }
    let d = s.doc()?;
    let units = WallUnits::of(d);
    let hvac = cadcraft_doc::HvacUnits::of(d);
    let layers: Vec<String> = match p.get("layers") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(_) => return Err(bad(CMD, "`layers` is a list of names.")),
        None if bool_or(p, "shown", false) => d.layers.iter().filter(|l| l.on && !l.frozen).map(|l| l.name.clone()).collect(),
        None => d.layers.iter().filter(|l| says(&l.name.to_lowercase(), WALL_WORDS)).map(|l| l.name.clone()).collect(),
    };
    let found =
        walls(&pieces(d, &layers, hvac.to_units(200.0)), hvac.to_units(thinnest), hvac.to_units(thickest), hvac.to_units(300.0), hvac.mm_per_unit, single);
    // The style of each thickness: the one asked for, else the library's nearest, else a plain converted one.
    let asked: std::collections::BTreeMap<String, String> = match p.get("styles") {
        None | Some(Value::Null) => Default::default(),
        Some(Value::Object(o)) => o.iter().filter_map(|(k, v)| Some((k.trim().to_string(), v.as_str()?.to_string()))).collect(),
        Some(_) => return Err(bad(CMD, "`styles` is an object: thickness in mm to style name.")),
    };
    let use_library = bool_or(p, "library", true);
    let choose = |thick_mm: f64| -> (WallStyle, bool) {
        let named = asked.get(&format!("{thick_mm:.0}")).and_then(|n| s.doc().ok()?.wall_style_or_standard(n));
        match named.or_else(|| if use_library { library_style(thick_mm) } else { None }) {
            Some(st) => (WallStyle { default_height: height, ..st }, true),
            None => (style(thick_mm, height), false),
        }
    };
    let mut groups: std::collections::BTreeMap<u64, (f64, usize, f64, WallStyle, bool)> = Default::default();
    for w in &found {
        let key = w.thick_mm.round() as u64;
        let g = groups.entry(key).or_insert_with(|| {
            let (st, ok) = choose(w.thick_mm);
            (w.thick_mm, 0, 0.0, st, ok)
        });
        g.1 += 1;
        g.2 += w.a.dist(w.b) * hvac.mm_per_unit / 1000.0;
    }
    let style_of = |w: &Found| groups.get(&(w.thick_mm.round() as u64)).map(|g| g.3.clone()).unwrap_or_else(|| style(w.thick_mm, height));
    let mut styles: Vec<String> = groups.values().map(|g| g.3.name.clone()).collect();
    styles.sort();
    styles.dedup();
    let listed: Vec<Value> = found
        .iter()
        .map(|w| json!({ "thickness": w.thick_mm, "length": w.a.dist(w.b) * hvac.mm_per_unit / 1000.0, "layer": w.layer, "style": style_of(w).name }))
        .collect();
    let group_list: Vec<Value> = groups
        .iter()
        .map(|(key, (t, n, l, st, ok))| {
            let pieces: Vec<Value> =
                found.iter().filter(|w| w.thick_mm.round() as u64 == *key).map(|w| json!({ "a": [w.a.x, w.a.y], "b": [w.b.x, w.b.y], "layer": w.layer })).collect();
            json!({ "thickness": t, "count": n, "length": (l * 100.0).round() / 100.0, "style": st.name, "found": ok, "pieces": pieces })
        })
        .collect();
    let mut out = json!({ "walls": listed, "groups": group_list, "styles": styles, "layers": layers });
    if apply && !found.is_empty() {
        let space = s.space();
        let mut common = s.current_common();
        common.color = cadcraft_color::Color::ByLayer;
        let d = s.doc_mut()?;
        let mut handles = Vec::new();
        for w in &found {
            let st = style_of(w);
            if d.wall_style(&st.name).is_none() {
                d.wall_styles.push(st.clone());
            }
            let wall = WallParams {
                style: st,
                path: vec![w.a, w.b],
                closed: false,
                justification: WallJustification::Center,
                height,
                units,
                joints: Default::default(),
                bulges: Vec::new(),
                start_free: false,
                end_free: false,
            };
            handles.push(d.add_wall(&space, common.clone(), wall).map_err(|e| EngineError::Other(e.to_string()))?.hex());
        }
        super::arch::join_walls(d, &space);
        out["handles"] = json!(handles);
    }
    s.echo(format!("Walls found: {} ({} thicknesses)", found.len(), out["styles"].as_array().map_or(0, Vec::len)));
    if layers.is_empty() {
        s.echo("No layer says it holds walls: give the walls' layers.");
    }
    Ok(out)
}
