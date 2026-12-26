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
         thickness, instead of the one found), stack? (true: every wall drawn side by side that touches another is added up into one wall; default false, the walls are listed as found), combine? ([[\"120\", \"220\"]]: the walls of these thicknesses that touch are added up into one wall, whose layers are listed), layerTypes? ({\"340\": [\"Exterior render\", \"Clay brick\", \"Glass wool\"]}: the type of each layer, from the library's individual layers, of the walls of a thickness; they are made of those layers), single? (mm: a line with no face across from it is a wall of this thickness along the line; default 0, such lines are left), unit? (auto|mm|cm|m|in|ft: the unit the plan is really drawn in; default the drawing's), library? (false: no library style, only plain converted walls of an unknown material; default true), apply? (false: only listed)} → {walls: [{thickness (mm), length (m), layer, style}], groups: [{thickness, count, \
         length (m), style, found (false: no library style is near, a plain converted one is made), pieces: [{a, b, layer}]}], styles: [names], handles? (when applied)}. A wall takes the library style whose \
         thickness is the nearest (a plasterboard partition for a thin wall, a masonry and insulation build-up for a thick one). Each pair of parallel lines that face each other becomes a wall along their \
         middle; with no library style near, its style's one layer is of an unknown material, the loads taking the table's U for it until its layers are given.",
    )]
}

/// A wall found: its middle line, drawing units, and its thickness, mm.
#[derive(Clone)]
pub(super) struct Found {
    pub(super) a: Vec2,
    pub(super) b: Vec2,
    pub(super) thick_mm: f64,
    /// The layer of the face it was found from.
    pub(super) layer: String,
    /// The layers it is made of, mm, from its right face to its left one (along the wall), when lines drawn inside it show them.
    pub(super) layers: Vec<f64>,
    /// The thicknesses (mm, rounded) of the walls it is made of: one for a wall found, several for walls added up.
    pub(super) parts: Vec<u64>,
}

/// The straight pieces of the curves of `layers`, at least `shortest` long, drawing units.
fn pieces(d: &cadcraft_doc::Drawing, layers: &[String], shortest: f64) -> Vec<(Vec2, Vec2, String)> {
    let taken = plan(d, false);
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let tol = super::planconvert::plan_tol(d);
    let mut out = Vec::new();
    for (e, layer, _) in &taken.curves {
        // Not the windows' and doors': their frames are parallel lines too.
        if !layers.iter().any(|l| l.eq_ignore_ascii_case(layer)) || cadcraft_doc::drawn_opening_kind(layer).is_some() {
            continue;
        }
        for pl in super::hatch::curves_of(d, e, tol, ext) {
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
                out.push(Found { a, b, thick_mm: single_mm, layer: layer.clone(), layers: Vec::new(), parts: vec![single_mm.round() as u64] });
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
                let n = Vec2::new(-wd.y, wd.x);
                let along = |x: Vec2| (x - w.a).dot(wd);
                let (lo, hi) = (along(p).min(along(q)).min(0.0), along(p).max(along(q)).max(w.a.dist(w.b)));
                // Across: a face on each side of a partition drawn with a line at each of its layers (15 | 40 | 15) pairs the outer line of one side with the
                // inner line of the other, a wall 15 mm off the one paired the other way round: the wall is from the outer face to the outer face.
                let (mine, theirs) = (w.thick_mm / mm / 2.0, off.abs() / 2.0);
                let centre = (p - w.a).dot(n);
                let (face_lo, face_hi) = ((-mine).min(centre - theirs), mine.max(centre + theirs));
                let grown = ((face_hi - face_lo) * mm / 5.0).round() * 5.0;
                let start = w.a;
                let mid = if grown <= thickest * mm { (face_lo + face_hi) / 2.0 } else { 0.0 };
                (w.a, w.b) = (start + wd * lo + n * mid, start + wd * hi + n * mid);
                if grown <= thickest * mm {
                    w.thick_mm = grown;
                    w.parts = vec![grown.round() as u64];
                }
            }
            None => out.push(Found { a: p, b: q, thick_mm, layer: layer.clone(), layers: Vec::new(), parts: vec![thick_mm.round() as u64] }),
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
    let out: Vec<Found> = out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(w, _)| w).collect();
    let pier: Vec<bool> = out.iter().map(|w| out.iter().any(|o| between_openings(w, o, mm))).collect();
    let out: Vec<Found> = out.into_iter().zip(pier).filter(|(_, p)| !*p).map(|(w, _)| w).collect();
    overlapping_as_one(out, thinnest, thickest, mm, shortest)
}

/// Whether `w`, shorter than it is thick, is only the piece of wall `o` between two openings, its two jambs taken for the faces of a wall: `o`
/// goes square across it, from one jamb to the other.
fn between_openings(w: &Found, o: &Found, mm: f64) -> bool {
    let (len, thick, near) = (w.a.dist(w.b), w.thick_mm / mm, 10.0 / mm);
    let along = (w.b - w.a) / len.max(1e-12);
    let across = along.perp();
    let at = |p: Vec2| ((p - w.a).dot(along), (p - w.a).dot(across));
    let ((s0, t0), (s1, t1)) = (at(o.a), at(o.b));
    len < thick
        && o.a.dist(o.b) * mm > o.thick_mm
        && (s1 - s0).abs() <= 0.03 * (t1 - t0).abs()
        && t0.min(t1) <= near - thick / 2.0
        && t0.max(t1) >= thick / 2.0 - near
        && s0 >= o.thick_mm / mm / 2.0 - near
        && s0 <= len - o.thick_mm / mm / 2.0 + near
}

/// Walls that overlap across their thickness are one wall seen through its inner lines: a partition drawn with a line for each face and one at
/// each layer (15 | 40 | 15) is found as 15 + 40 and 40 + 15, each of which pairs a line with the nearest one; the wall is the two together, from the
/// outer face to the outer face. Walls that only touch are not these: they are a thick wall's layers drawn as walls of their own, which [`stack`] adds up.
fn overlapping_as_one(mut walls: Vec<Found>, thinnest: f64, thickest: f64, mm: f64, shortest: f64) -> Vec<Found> {
    loop {
        let mut merged = None;
        'search: for i in 0..walls.len() {
            for j in i + 1..walls.len() {
                if let Some(w) = union_of(&walls[i], &walls[j], thinnest, thickest, mm, shortest) {
                    merged = Some((i, j, w));
                    break 'search;
                }
            }
        }
        let Some((i, j, w)) = merged else { return walls };
        walls.remove(j);
        walls[i] = w;
    }
}

/// `x` and `y` as one wall when they are parallel, share most of their length and overlap across it by more than a drawing's inaccuracy (and by less
/// than the thinner of the two: one inside the other is already dealt with), the whole being no thicker than `thickest`.
fn union_of(x: &Found, y: &Found, thinnest: f64, thickest: f64, mm: f64, shortest: f64) -> Option<Found> {
    let len = x.a.dist(x.b).max(1e-12);
    let dir = (x.b - x.a) / len;
    let n = Vec2::new(-dir.y, dir.x);
    let ylen = y.a.dist(y.b).max(1e-12);
    let ydir = (y.b - y.a) / ylen;
    if (dir.x * ydir.y - dir.y * ydir.x).abs() > 0.03 {
        return None;
    }
    let (tx, ty) = (x.thick_mm / mm, y.thick_mm / mm);
    let off = ((y.a + y.b) / 2.0 - x.a).dot(n);
    let (lo, hi) = ((-tx / 2.0).min(off - ty / 2.0), (tx / 2.0).max(off + ty / 2.0));
    let across = (tx / 2.0).min(off + ty / 2.0) - (-tx / 2.0).max(off - ty / 2.0);
    if across < 4.0 / mm || across >= tx.min(ty) - 1e-9 || hi - lo > thickest || hi - lo < thinnest {
        return None;
    }
    let along = |p: Vec2| (p - x.a).dot(dir);
    let (ys, ye) = (along(y.a).min(along(y.b)), along(y.a).max(along(y.b)));
    let shared = ye.min(len) - ys.max(0.0);
    if shared < shortest || shared < 0.5 * len.min(ylen) {
        return None;
    }
    let (from, to) = (ys.min(0.0), ye.max(len));
    let mid = (lo + hi) / 2.0;
    let thick_mm = ((hi - lo) * mm / 5.0).round() * 5.0;
    Some(Found {
        a: x.a + dir * from + n * mid,
        b: x.a + dir * to + n * mid,
        thick_mm,
        layer: x.layer.clone(),
        layers: Vec::new(),
        parts: vec![thick_mm.round() as u64],
    })
}

/// Walls drawn side by side that touch (the render, the brick and the insulation of one thick wall, each found as a wall of its own) are one wall:
/// parallel, sharing most of their length, with at most `gap` (drawing units) between the facing faces, which is a thin layer of the wall that is
/// not drawn with a line of its own. The wall that results lies along the middle of the whole.
/// With `combos`, only walls whose thicknesses are all in one of those lists (each thickness once) are added up; without, any.
fn stack(mut walls: Vec<Found>, gap: f64, mm: f64, shortest: f64, combos: Option<&[Vec<u64>]>) -> Vec<Found> {
    let allowed = |x: &Found, y: &Found| {
        let all: Vec<u64> = x.parts.iter().chain(&y.parts).copied().collect();
        combos.is_none_or(|c| c.iter().any(|set| all.iter().all(|t| set.contains(t)) && all.iter().enumerate().all(|(i, t)| !all[..i].contains(t))))
    };
    loop {
        let mut merged = None;
        'search: for i in 0..walls.len() {
            for j in i + 1..walls.len() {
                if allowed(&walls[i], &walls[j])
                    && let Some(w) = join(&walls[i], &walls[j], gap, mm, shortest)
                {
                    merged = Some((i, j, w));
                    break 'search;
                }
            }
        }
        let Some((i, j, w)) = merged else { return walls };
        walls.remove(j);
        walls[i] = w;
    }
}

/// `x` and `y` as one wall, when they are side by side and touch.
fn join(x: &Found, y: &Found, gap: f64, mm: f64, shortest: f64) -> Option<Found> {
    let len = x.a.dist(x.b).max(1e-12);
    let dir = (x.b - x.a) / len;
    let n = Vec2::new(-dir.y, dir.x);
    let ylen = y.a.dist(y.b).max(1e-12);
    let ydir = (y.b - y.a) / ylen;
    if (dir.x * ydir.y - dir.y * ydir.x).abs() > 0.03 {
        return None;
    }
    let (tx, ty) = (x.thick_mm / mm, y.thick_mm / mm);
    let off = ((y.a + y.b) / 2.0 - x.a).dot(n);
    let (lo, hi) = ((-tx / 2.0).min(off - ty / 2.0), (tx / 2.0).max(off + ty / 2.0));
    // The space between the faces that face each other; a little overlap is the drawing's inaccuracy.
    let between = (hi - lo) - tx - ty;
    if between > gap || between < -0.05 * tx.min(ty) - 1e-9 {
        return None;
    }
    let along = |p: Vec2| (p - x.a).dot(dir);
    let (ys, ye) = (along(y.a).min(along(y.b)), along(y.a).max(along(y.b)));
    let shared = ye.min(len) - ys.max(0.0);
    if shared < shortest || shared < 0.5 * len.min(ylen) {
        return None;
    }
    let (from, to) = (ys.min(0.0), ye.max(len));
    let mid = (lo + hi) / 2.0;
    Some(Found {
        a: x.a + dir * from + n * mid,
        b: x.a + dir * to + n * mid,
        thick_mm: ((hi - lo) * mm / 5.0).round() * 5.0,
        layer: x.layer.clone(),
        layers: Vec::new(),
        parts: x.parts.iter().chain(&y.parts).copied().collect(),
    })
}

/// A wall piece in line with a thicker wall, on the same outer face, a door's or window's width away or less (`reach`, drawing units), is a stretch
/// of that wall (at least 6/10 of it, or under 1.5 m long: a thinner, longer wall is a wall of its own) whose inner layers are not drawn there (the lining stops at an opening): it takes the thickness of the thicker wall, on its line.
/// Its inner face is then on a line drawn inside the thicker wall, and an opening is between the two, or the thicker wall goes on past the
/// piece: a short partition that stands against a façade, flush with it, is neither.
fn continue_thicker(walls: &mut [Found], pieces: &[(Vec2, Vec2, String)], reach: f64, mm: f64) {
    // Not one shorter than it is thick: that is the end of a wall drawn as an outline, paired with the face of the next.
    let big: Vec<Found> = walls.iter().filter(|w| w.thick_mm >= 100.0 && w.a.dist(w.b) * mm > w.thick_mm).cloned().collect();
    for w in walls.iter_mut() {
        let len = w.a.dist(w.b).max(1e-12);
        let dir = (w.b - w.a) / len;
        for b in big.iter().filter(|b| b.thick_mm > w.thick_mm + 50.0 && (w.thick_mm >= 0.6 * b.thick_mm || len * mm < 1500.0)) {
            let blen = b.a.dist(b.b).max(1e-12);
            let bd = (b.b - b.a) / blen;
            if (dir.x * bd.y - dir.y * bd.x).abs() > 0.03 {
                continue;
            }
            let n = Vec2::new(-bd.y, bd.x);
            let off = ((w.a + w.b) / 2.0 - b.a).dot(n);
            let gap = (b.thick_mm - w.thick_mm) / 2.0 / mm;
            if (off.abs() - gap).abs() > 10.0 / mm {
                continue;
            }
            let (s0, s1) = ((w.a - b.a).dot(bd), (w.b - b.a).dot(bd));
            let (lo, hi) = (s0.min(s1), s0.max(s1));
            if lo > blen + reach || hi < -reach {
                continue;
            }
            let past = |x: &Found| {
                let (u, v) = ((x.a - b.a).dot(bd), (x.b - b.a).dot(bd));
                let on_line = ((x.a - b.a).dot(n).abs()).max((x.b - b.a).dot(n).abs()) * mm <= 10.0;
                on_line
                    && if lo > blen / 2.0 { u.min(v) >= hi - 1e-9 && u.min(v) <= hi + reach } else { u.max(v) <= lo + 1e-9 && u.max(v) >= lo - reach }
            };
            let opening = (lo - blen).max(-hi) * mm >= 300.0;
            if !(opening || big.iter().any(past)) {
                continue;
            }
            // Where the lines drawn in the thicker wall are, across it, against the inner face of the piece.
            let inner = off - off.signum() * w.thick_mm / 2.0 / mm;
            let mut line = -b.thick_mm / 2.0 / mm;
            let drawn_inside = layers_of(b, pieces, mm, 300.0 / mm).iter().any(|t| {
                line += t / mm;
                (line - inner).abs() * mm <= 10.0
            });
            if !drawn_inside {
                continue;
            }
            let shift = n * off;
            (w.a, w.b) = (w.a - shift, w.b - shift);
            w.thick_mm = b.thick_mm;
            w.parts = b.parts.clone();
            break;
        }
    }
}

/// The longest return of a wall at an opening, mm: as deep as the wall and its lining. A longer thin piece is a partition.
const RETURN_MM: f64 = 400.0;

/// Whether another short thin piece is joined to an end of `w`: two or more such pieces end to end against a thick wall make a pier.
fn joined_free(found: &[Found], w: &Found, near: f64, mm: f64) -> bool {
    found.iter().any(|o| {
        !(o.a == w.a && o.b == w.b)
            && o.a.dist(o.b) * mm < RETURN_MM
            && o.thick_mm <= 140.0
            && [o.a, o.b].iter().any(|e| e.dist(w.a) <= near || e.dist(w.b) <= near)
    })
}

/// The boxes (min, max, drawing units) of the doors' and windows' drawn lines: what stands in them is not a wall.
fn opening_boxes(d: &cadcraft_doc::Drawing) -> Vec<(Vec2, Vec2)> {
    let taken = plan(d, false);
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let tol = super::planconvert::plan_tol(d);
    let mut out = Vec::new();
    for (e, layer, _) in &taken.curves {
        if cadcraft_doc::drawn_opening_kind(layer).is_none() {
            continue;
        }
        for pl in super::hatch::curves_of(d, e, tol, ext) {
            if pl.is_empty() {
                continue;
            }
            let lo = pl.iter().fold(Vec2::new(f64::MAX, f64::MAX), |m, p| Vec2::new(m.x.min(p.x), m.y.min(p.y)));
            let hi = pl.iter().fold(Vec2::new(f64::MIN, f64::MIN), |m, p| Vec2::new(m.x.max(p.x), m.y.max(p.y)));
            out.push((lo, hi));
        }
    }
    out
}

/// The cells of the plan that the outside reaches: the walls and the openings are filled in, then the grid is flooded from its edge.
struct Outside {
    lo: Vec2,
    cell: f64,
    n: usize,
    out: Vec<bool>,
}

impl Outside {
    fn new(walls: &[Found], boxes: &[(Vec2, Vec2)], mm: f64) -> Self {
        let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
        for w in walls {
            for p in [w.a, w.b] {
                (lo, hi) = (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)));
            }
        }
        let pad = 500.0 / mm;
        let span = (hi.x - lo.x).max(hi.y - lo.y).max(1.0) + 2.0 * pad;
        // About 1500 cells a side, and no cell finer than 40 mm.
        let cell = (span / 1500.0).max(40.0 / mm);
        let n = ((span / cell) as usize + 2).min(2000);
        let lo = lo - Vec2::new(pad, pad);
        let mut wall = vec![false; n * n];
        let at = |p: f64, o: f64| (((p - o) / cell).floor().max(0.0) as usize).min(n - 1);
        for w in walls {
            let half = w.thick_mm / mm / 2.0 + cell * 0.5;
            let (x0, x1) = (at(w.a.x.min(w.b.x) - half, lo.x), at(w.a.x.max(w.b.x) + half, lo.x));
            let (y0, y1) = (at(w.a.y.min(w.b.y) - half, lo.y), at(w.a.y.max(w.b.y) + half, lo.y));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let c = lo + Vec2::new((x as f64 + 0.5) * cell, (y as f64 + 0.5) * cell);
                    if super::roof::dist_to_segment(c, w.a, w.b) <= half {
                        wall[y * n + x] = true;
                    }
                }
            }
        }
        // A door or a window is a hole in its wall: the outside may not go through it.
        let grow = 150.0 / mm;
        for (b0, b1) in boxes {
            for y in at(b0.y - grow, lo.y)..=at(b1.y + grow, lo.y) {
                for x in at(b0.x - grow, lo.x)..=at(b1.x + grow, lo.x) {
                    wall[y * n + x] = true;
                }
            }
        }
        let mut out = vec![false; n * n];
        let mut todo = std::collections::VecDeque::from([0_usize]);
        out[0] = true;
        while let Some(i) = todo.pop_front() {
            let (x, y) = (i % n, i / n);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < n && ny < n && !wall[ny * n + nx] && !out[ny * n + nx] {
                    out[ny * n + nx] = true;
                    todo.push_back(ny * n + nx);
                }
            }
        }
        Self { lo, cell, n, out }
    }

    /// Whether `p` is in the outside.
    fn has(&self, p: Vec2) -> bool {
        let q = (p - self.lo) / self.cell;
        q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < self.n && (q.y as usize) < self.n && self.out[q.y as usize * self.n + q.x as usize]
    }
}

/// The layers of `w`, mm, from the lines drawn inside it parallel to it: the distances between the faces and these lines.
fn layers_of(w: &Found, pieces: &[(Vec2, Vec2, String)], mm: f64, shortest: f64) -> Vec<f64> {
    let len = w.a.dist(w.b).max(1e-12);
    let dir = (w.b - w.a) / len;
    let n = Vec2::new(-dir.y, dir.x);
    let half = w.thick_mm / mm / 2.0;
    let tol = 4.0 / mm;
    let mut at: Vec<f64> = Vec::new();
    for (a, b, _) in pieces {
        let plen = a.dist(*b).max(1e-12);
        let pd = (*b - *a) / plen;
        if (dir.x * pd.y - dir.y * pd.x).abs() > 0.03 {
            continue;
        }
        let off = (*a - w.a).dot(n);
        if off.abs() > half + tol {
            continue;
        }
        let (s, t) = ((*a - w.a).dot(dir), (*b - w.a).dot(dir));
        if t.max(s).min(len) - t.min(s).max(0.0) < shortest.min(0.5 * len) {
            continue;
        }
        at.push(off.clamp(-half, half));
    }
    at.push(-half);
    at.push(half);
    at.sort_by(f64::total_cmp);
    // Lines within a few mm of each other are one face.
    let mut faces: Vec<f64> = Vec::new();
    for x in at {
        match faces.last_mut() {
            Some(l) if x - *l <= tol => *l = (*l + x) / 2.0,
            _ => faces.push(x),
        }
    }
    if let Some(f) = faces.first_mut() {
        *f = -half;
    }
    if let Some(l) = faces.last_mut() {
        *l = half;
    }
    faces.windows(2).map(|p| (p[1] - p[0]) * mm).map(|t| (t / 5.0).round() * 5.0).filter(|t| *t > 0.0).collect()
}

/// The thickness under which a wall is a partition, mm.
const PARTITION_MAX_MM: f64 = 140.0;

/// Partitions the user chooses: a plan's lines do not tell them from the ones it more often has.
const CHOSEN_BY_HAND: [&str; 6] = [
    "Partition 84/48",
    "Partition 120/70",
    "Partition 140/90",
    "Partition 160, two rows of studs",
    "Cold room panel, polyurethane",
    "Cold room panel, polystyrene",
];

/// The library style that suits a wall `thick_mm` thick, with the nearest thickness: a plasterboard partition for a thin wall (a plaster block
/// comes second), a masonry, concrete or timber build-up for a thick one. `None` when none is near enough (25 mm for a partition, 12 mm or 10 %
/// for a thick wall).
fn library_style(thick_mm: f64) -> Option<WallStyle> {
    let partition = thick_mm <= PARTITION_MAX_MM;
    cadcraft_doc::standard_wall_styles()
        .into_iter()
        .filter(|st| !CHOSEN_BY_HAND.contains(&st.name.as_str()) && st.glazed_above_mm.is_none() && st.default_height >= 1000.0)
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

/// The walls of a thickness: how many, how long, the style they take and the layers lines drawn inside them show.
struct Group {
    thick: f64,
    count: usize,
    length: f64,
    style: WallStyle,
    found: bool,
    layers: Vec<f64>,
}

/// The most mm between two touching layers drawn side by side for the space to be a layer too (a render coat that has no line of its own).
const STACK_GAP_MM: f64 = 30.0;

/// A style of `layers` (mm), each of the type named in `types` (the library's individual layers) or of a material not known; the wall is
/// `thick_mm` thick.
fn composite(thick_mm: f64, layers: &[f64], types: &[String], height_mm: f64) -> WallStyle {
    let catalogue = cadcraft_doc::standard_wall_layers();
    let sizes: Vec<f64> = if layers.is_empty() { vec![thick_mm] } else { layers.to_vec() };
    let mut parts = Vec::new();
    let components: Vec<WallComponent> = sizes
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let known = types.get(i).and_then(|n| catalogue.iter().find(|c| c.name.eq_ignore_ascii_case(n.trim())));
            let c = match known {
                Some(c) => WallComponent { thickness: *t, ..c.clone() },
                None => WallComponent::new("Unknown material", *t, ComponentFunction::Structure),
            };
            parts.push(format!("{} {:.0}", if known.is_some() { c.name.as_str() } else { "?" }, t));
            c
        })
        .collect();
    // The layers named when the name is not too long; else their sizes, and a mark of the materials so two builds never share a name.
    let mut name = format!("{thick_mm:.0} mm: {}", parts.join(" + "));
    if name.chars().count() > cadcraft_doc::MAX_WALL_NAME_CHARS {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        parts.hash(&mut h);
        name = format!(
            "Converted wall {thick_mm:.0} mm ({}) {:04x}",
            sizes.iter().map(|t| format!("{t:.0}")).collect::<Vec<_>>().join("+"),
            h.finish() & 0xffff
        );
    }
    WallStyle {
        name,
        description: "A wall of a plan drawn elsewhere, made of the layers found in it.".into(),
        components,
        default_height: height_mm,
        glazed_above_mm: None,
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(
        CMD,
        p,
        &["layers", "shown", "thinnest", "thickest", "height", "styles", "library", "single", "stack", "combine", "layerTypes", "unit", "apply"],
    )?;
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
    let mut units = WallUnits::of(d);
    let mut hvac = cadcraft_doc::HvacUnits::of(d);
    if let Some(unit) = super::planunit::asked(CMD, p)?.filter(|u| u.1 != hvac.mm_per_unit) {
        (units.mm_per_unit, hvac.mm_per_unit) = (unit.1, unit.1);
        if apply {
            s.doc_mut()?.header.set_i64("INSUNITS", unit.2);
        }
    }
    let d = s.doc()?;
    let layers: Vec<String> = match p.get("layers") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(_) => return Err(bad(CMD, "`layers` is a list of names.")),
        None if bool_or(p, "shown", false) => d.layers.iter().filter(|l| l.on && !l.frozen).map(|l| l.name.clone()).collect(),
        None => d.layers.iter().filter(|l| says(&l.name.to_lowercase(), WALL_WORDS)).map(|l| l.name.clone()).collect(),
    };
    let drawn = pieces(d, &layers, hvac.to_units(200.0));
    let mut found = walls(&drawn, hvac.to_units(thinnest), hvac.to_units(thickest), hvac.to_units(300.0), hvac.mm_per_unit, single);
    // The walls drawn side by side that touch, added up into one wall of their sum: all of them, or those the user says go together
    // (`combine`: [["120", "220"]], the thicknesses found).
    let combos: Vec<Vec<u64>> = match p.get("combine") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|l| {
                let l = l.as_array().ok_or_else(|| bad(CMD, "`combine` is a list of lists of thicknesses."))?;
                Ok(l.iter().filter_map(|t| t.as_str().map(|s| s.trim().parse::<u64>().ok()).unwrap_or_else(|| t.as_u64())).collect())
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err(bad(CMD, "`combine` is a list of lists of thicknesses.")),
    };
    if bool_or(p, "stack", false) {
        found = stack(found, hvac.to_units(STACK_GAP_MM), hvac.mm_per_unit, hvac.to_units(300.0), None);
    } else if !combos.is_empty() {
        found = stack(found, hvac.to_units(STACK_GAP_MM), hvac.mm_per_unit, hvac.to_units(300.0), Some(&combos));
    }
    // Short thin pieces at a door or window are its returns, not partitions; a piece of a thick wall in line with a thicker one is part of it.
    let boxes = opening_boxes(d);
    let near = hvac.to_units(100.0);
    let thick: Vec<(Vec2, Vec2, f64)> =
        found.iter().filter(|w| w.thick_mm >= 200.0).map(|w| (w.a, w.b, w.thick_mm / hvac.mm_per_unit / 2.0 + near)).collect();
    let on_thick = |p: Vec2| thick.iter().any(|&(a, b, reach)| super::roof::dist_to_segment(p, a, b) <= reach);
    let reach = hvac.to_units(250.0);
    let at_opening = |p: Vec2| boxes.iter().any(|(lo, hi)| p.x >= lo.x - reach && p.x <= hi.x + reach && p.y >= lo.y - reach && p.y <= hi.y + reach);
    // A short thin piece standing on a thick wall (a pier, a jamb) is a return, not a partition; so is a short thin piece joined to one.
    let mut dropped: Vec<(Vec2, Vec2)> = Vec::new();
    let touches = |p: Vec2, q: Vec2| p.dist(q) <= near;
    loop {
        let before = dropped.len();
        for w in &found {
            let short_thin = w.a.dist(w.b) * hvac.mm_per_unit < RETURN_MM && w.thick_mm <= 140.0;
            let gone = dropped.iter().any(|d| d.0 == w.a && d.1 == w.b);
            let joined = dropped.iter().any(|d| [d.0, d.1].iter().any(|e| touches(*e, w.a) || touches(*e, w.b)));
            let on_wall = on_thick(w.a) || on_thick(w.b);
            let at_opening = at_opening(w.a) || at_opening(w.b);
            if short_thin && !gone && (on_wall && (at_opening || joined_free(&found, w, near, hvac.mm_per_unit)) || joined) {
                dropped.push((w.a, w.b));
            }
        }
        if dropped.len() == before {
            break;
        }
    }
    found.retain(|w| !dropped.iter().any(|d| d.0 == w.a && d.1 == w.b));
    continue_thicker(&mut found, &drawn, hvac.to_units(2500.0), hvac.mm_per_unit);
    super::wallends::once(&mut found, hvac.mm_per_unit);
    super::wallends::add_short_ends(&mut found, &pieces(d, &layers, hvac.to_units(super::wallends::END_MM)), &boxes, hvac.mm_per_unit);
    for w in &mut found {
        w.layers = layers_of(w, &drawn, hvac.mm_per_unit, hvac.to_units(300.0));
    }
    // Every wall of the outside runs with its exterior face on the right of its lines, so its first layer is the exterior one.
    // The outside is found on a grid: the walls and the openings filled in, the outside the cells reached from the edge.
    let closed: Vec<Found> = found.iter().cloned().chain(super::wallends::across_openings(&found, &boxes, hvac.mm_per_unit)).collect();
    let outside = Outside::new(&closed, &boxes, hvac.mm_per_unit);
    let mut told = vec![false; found.len()];
    for (w, told) in found.iter_mut().zip(&mut told) {
        let (mid, dir) = ((w.a + w.b) * 0.5, (w.b - w.a) / w.a.dist(w.b).max(1e-12));
        let left = Vec2::new(-dir.y, dir.x);
        let off = w.thick_mm / hvac.mm_per_unit / 2.0 + outside.cell * 1.5;
        let sides = (outside.has(mid + left * off), outside.has(mid - left * off));
        *told = sides.0 != sides.1;
        if sides == (true, false) {
            std::mem::swap(&mut w.a, &mut w.b);
            w.layers.reverse();
        }
    }
    super::wallends::turn_short_ends(&mut found, &told, hvac.mm_per_unit);
    // The type of each layer of the walls of a thickness: {"340": ["Exterior render", "Clay brick", "Glass wool"]}; "" leaves one as it is.
    let types: std::collections::BTreeMap<String, Vec<String>> = match p.get("layerTypes") {
        None | Some(Value::Null) => Default::default(),
        Some(Value::Object(o)) => o
            .iter()
            .map(|(k, v)| {
                let list = v.as_array().ok_or_else(|| bad(CMD, "`layerTypes` is an object: thickness in mm to a list of layer names."))?;
                Ok((k.trim().to_string(), list.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()))
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err(bad(CMD, "`layerTypes` is an object: thickness in mm to a list of layer names.")),
    };
    // The style of each thickness: the one asked for, else the library's nearest, else a plain converted one.
    let asked: std::collections::BTreeMap<String, String> = match p.get("styles") {
        None | Some(Value::Null) => Default::default(),
        Some(Value::Object(o)) => o.iter().filter_map(|(k, v)| Some((k.trim().to_string(), v.as_str()?.to_string()))).collect(),
        Some(_) => return Err(bad(CMD, "`styles` is an object: thickness in mm to style name.")),
    };
    let use_library = bool_or(p, "library", true);
    let choose = |thick_mm: f64, layers: &[f64]| -> (WallStyle, bool) {
        let key = format!("{thick_mm:.0}");
        // Layer types given for these walls: the wall is made of them.
        if let Some(t) = types.get(&key).filter(|t| t.iter().any(|x| !x.is_empty())) {
            return (composite(thick_mm, layers, t, height), true);
        }
        let named = asked.get(&key).and_then(|n| s.doc().ok()?.wall_style_or_standard(n));
        match named.or_else(|| if use_library { library_style(thick_mm) } else { None }) {
            Some(st) => (WallStyle { default_height: height, ..st }, true),
            None if layers.len() > 1 => (composite(thick_mm, layers, &[], height), false),
            None => (style(thick_mm, height), false),
        }
    };
    let mut groups: std::collections::BTreeMap<u64, Group> = Default::default();
    for w in &found {
        let key = w.thick_mm.round() as u64;
        let g = groups.entry(key).or_insert_with(|| {
            let (style, found) = choose(w.thick_mm, &w.layers);
            Group { thick: w.thick_mm, count: 0, length: 0.0, style, found, layers: w.layers.clone() }
        });
        g.count += 1;
        g.length += w.a.dist(w.b) * hvac.mm_per_unit / 1000.0;
    }
    let style_of = |w: &Found| groups.get(&(w.thick_mm.round() as u64)).map(|g| g.style.clone()).unwrap_or_else(|| style(w.thick_mm, height));
    let mut styles: Vec<String> = groups.values().map(|g| g.style.name.clone()).collect();
    styles.sort();
    styles.dedup();
    let listed: Vec<Value> = found
        .iter()
        .map(|w| json!({ "thickness": w.thick_mm, "length": w.a.dist(w.b) * hvac.mm_per_unit / 1000.0, "layer": w.layer, "style": style_of(w).name }))
        .collect();
    let group_list: Vec<Value> = groups
        .iter()
        .map(|(key, g)| {
            let pieces: Vec<Value> = found
                .iter()
                .filter(|w| w.thick_mm.round() as u64 == *key)
                .map(|w| json!({ "a": [w.a.x, w.a.y], "b": [w.b.x, w.b.y], "layer": w.layer }))
                .collect();
            let kinds = types.get(&format!("{:.0}", g.thick)).cloned().unwrap_or_default();
            json!({
                "thickness": g.thick, "count": g.count, "length": (g.length * 100.0).round() / 100.0, "style": g.style.name, "found": g.found,
                "layers": g.layers, "layerTypes": kinds, "pieces": pieces
            })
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
                // The first layer is the one on the right of the lines drawn: the style's first is on the left of the path.
                path: vec![w.b, w.a],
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
