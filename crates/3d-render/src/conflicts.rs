//! perso-3d (FORK-3D.md): what runs into what. Ducts, pipes, trunking, units, beams and columns are compared as they are shown in 3D (their jogs,
//! their insulation, their storeys), so a run that dives under a beam is no conflict and one that goes through it is, by so much.

use std::collections::HashMap;

use cadcraft_doc::{Drawing, Entity, EntityKind, Handle, accessory_of, ahu_of, ducted_terminal_of, equipment_of, level_of, part_of, struct_of};
use cadcraft_geom::{Vec2, Vec3};
use rayon::prelude::*;

use crate::scene::{Scene, block_drawing};

/// The most conflicts listed.
pub const MAX_CONFLICTS: usize = 5000;
/// How far from the end of a run, beyond the side of what it meets, the two are joined and not in conflict, mm.
const JOINT_MM: f64 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Duct,
    Pipe,
    Trunking,
    Unit,
    Beam,
    Column,
}

impl Body {
    pub fn name(self) -> &'static str {
        match self {
            Body::Duct => "duct",
            Body::Pipe => "pipe",
            Body::Trunking => "trunking",
            Body::Unit => "unit",
            Body::Beam => "beam",
            Body::Column => "column",
        }
    }

    fn runs(self) -> bool {
        matches!(self, Body::Duct | Body::Pipe | Body::Trunking)
    }
}

/// An object as [`crate::Tri`] names it: in an attached storey, the reference and the object of its block; else the object and 0.
pub type Key = (Handle, Handle);

/// Two objects that go through one another.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub a: (Key, Body),
    pub b: (Key, Body),
    /// The middle of where they meet, drawing units.
    pub at: Vec3,
    /// By how much: the least side of the box around where they meet, mm.
    pub depth_mm: f64,
    /// Both heights are known; false when one is only the usual height of an object that says none.
    pub certain: bool,
}

struct Item {
    key: Key,
    body: Body,
    /// Fitted to a run: a valve, a damper, a diffuser.
    fitted: bool,
    certain: bool,
    ends: Option<(Vec2, Vec2)>,
    half: f64,
    /// Its faces, and the box around them.
    faces: Vec<[Vec3; 3]>,
    lo: Vec3,
    hi: Vec3,
}

/// What an object is, whether it is fitted to a run, whether its height is known, its axis, and half its width in mm.
type What = (Body, bool, bool, Option<(Vec2, Vec2)>, f64);

fn what(d: &Drawing, e: &Entity) -> Option<What> {
    if let Some((p, a, b)) = d.duct_ends(e.handle) {
        return Some((Body::Duct, false, p.altitude_mm().is_some(), Some((a, b)), p.plan_width_mm() / 2.0));
    }
    if let Some((p, a, b)) = d.pipe_ends(e.handle) {
        return Some((Body::Pipe, false, p.level_mm.is_some(), Some((a, b)), p.plan_width_mm() / 2.0));
    }
    if let Some((p, a, b)) = d.trunking_ends(e.handle) {
        return Some((Body::Trunking, false, p.level_mm.is_some(), Some((a, b)), p.width_mm / 2.0));
    }
    let alone = |body, fitted, certain| Some((body, fitted, certain, None, 0.0));
    if let Some(s) = struct_of(e) {
        return alone(if s.kind == cadcraft_doc::StructKind::Beam { Body::Beam } else { Body::Column }, false, true);
    }
    if let Some(q) = equipment_of(e) {
        return alone(Body::Unit, false, q.bottom_mm.is_some());
    }
    if let Some(a) = ahu_of(e) {
        return alone(Body::Unit, false, a.bottom_mm.is_some());
    }
    if let Some(t) = ducted_terminal_of(e) {
        return alone(Body::Duct, true, t.bottom_mm.is_some());
    }
    if let Some(a) = accessory_of(e) {
        return alone(Body::Duct, true, a.bottom_mm.is_some());
    }
    part_of(e).and_then(|p| alone(Body::Pipe, true, p.bottom_mm.is_some()))
}

/// Everything compared, with the faces `scene` shows of it.
fn items(d: &Drawing, scene: &Scene) -> Vec<Item> {
    let mut faces: HashMap<Key, Vec<[Vec3; 3]>> = HashMap::new();
    for t in &scene.tris {
        faces.entry((t.handle, t.part)).or_default().push(t.p);
    }
    let mut out = Vec::new();
    let mut add = |key: Key, (body, fitted, certain, ends, half): What| {
        let Some(faces) = faces.remove(&key) else { return };
        let (mut lo, mut hi) = (Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN));
        for p in faces.iter().flatten() {
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        out.push(Item { key, body, fitted, certain, ends, half, faces, lo, hi });
    };
    for e in d.model.iter() {
        if let Some(w) = what(d, e) {
            add((e.handle, Handle(0)), w);
        } else if let EntityKind::Insert(i) = &e.kind
            && let Some(b) = d.block(&i.block).filter(|b| b.xref_path.is_some())
        {
            let inner = block_drawing(d, b, level_of(e).is_some());
            let (sn, cs) = i.rotation.sin_cos();
            // Where a point of the storey is in this drawing.
            let world = |p: Vec2| {
                let v = Vec2::new((p.x - b.base.x) * i.scale.x, (p.y - b.base.y) * i.scale.y);
                Vec2::new(i.insert.x + v.x * cs - v.y * sn, i.insert.y + v.x * sn + v.y * cs)
            };
            for x in inner.model.iter() {
                if let Some((body, fitted, certain, ends, half)) = what(&inner, x) {
                    add((e.handle, x.handle), (body, fitted, certain, ends.map(|(p, q)| (world(p), world(q))), half));
                }
            }
        }
    }
    out
}

/// Where the edge `p`–`q` goes through the triangle.
fn through(p: Vec3, q: Vec3, [a, b, c]: &[Vec3; 3]) -> Option<Vec3> {
    let (d, e1, e2) = (q - p, *b - *a, *c - *a);
    let n = d.cross(e2);
    let det = e1.dot(n);
    // Along the face or nearly (an elbow and the run it goes on from share their sides): where it goes through is anywhere.
    if det.abs() <= 1e-6 * d.len() * e1.cross(e2).len() {
        return None;
    }
    let s = p - *a;
    let u = s.dot(n) / det;
    let r = s.cross(e1);
    let v = d.dot(r) / det;
    let t = e2.dot(r) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)).then(|| p + d * t)
}

/// Whether the two are joined where they meet, at `at`: runs of one kind at an end of either (an elbow reaches some widths along both), a run at its
/// unit, a fitting on its run.
fn joined(a: &Item, b: &Item, at: Vec2, mm: f64) -> bool {
    let unit = |x: &Item| x.body == Body::Unit;
    if !(a.body == b.body || (a.body.runs() && unit(b)) || (b.body.runs() && unit(a))) {
        return false;
    }
    let ends_on = |x: &Item, other: &Item| {
        let reach = (JOINT_MM + other.half + x.half) / mm;
        let touches = |p: Vec2| match other.ends {
            Some((q, r)) => {
                let (v, l) = (r - q, (r - q).len());
                let t = if l > 1e-9 { ((p - q).dot(v) / (l * l)).clamp(0.0, 1.0) } else { 0.0 };
                p.dist(q + v * t) <= reach
            }
            None => p.x >= other.lo.x - reach && p.x <= other.hi.x + reach && p.y >= other.lo.y - reach && p.y <= other.hi.y + reach,
        };
        let near = |p: Vec2| other.ends.is_none() || p.dist(at) <= reach + 4.0 * (x.half + other.half) / mm;
        x.ends.is_some_and(|(p, q)| [p, q].into_iter().any(|p| touches(p) && near(p)))
    };
    a.fitted || b.fitted || ends_on(a, b) || ends_on(b, a)
}

/// Where `a` and `b` go through one another, when by more than `least_mm`.
fn meet(a: &Item, b: &Item, mm: f64, least_mm: f64) -> Option<Conflict> {
    let lo = Vec3::new(a.lo.x.max(b.lo.x), a.lo.y.max(b.lo.y), a.lo.z.max(b.lo.z));
    let hi = Vec3::new(a.hi.x.min(b.hi.x), a.hi.y.min(b.hi.y), a.hi.z.min(b.hi.z));
    // The faces that come into the box the two share.
    let inside = |x: &Item| -> Vec<[Vec3; 3]> {
        let meets = |t: &&[Vec3; 3]| {
            let span = |f: fn(&Vec3) -> f64| (f(&t[0]).min(f(&t[1])).min(f(&t[2])), f(&t[0]).max(f(&t[1])).max(f(&t[2])));
            let ((x0, x1), (y0, y1), (z0, z1)) = (span(|p| p.x), span(|p| p.y), span(|p| p.z));
            x1 >= lo.x && x0 <= hi.x && y1 >= lo.y && y0 <= hi.y && z1 >= lo.z && z0 <= hi.z
        };
        x.faces.iter().filter(meets).copied().collect()
    };
    let (fa, fb) = (inside(a), inside(b));
    let edges = |t: &[Vec3; 3]| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
    // Measured along a run and across it.
    let way = a.ends.or(b.ends).map(|(p, q)| q - p).filter(|v| v.len() > 1e-9).map_or(Vec2::new(1.0, 0.0), |v| v / v.len());
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for (s, t) in fa.iter().flat_map(|s| fb.iter().map(move |t| (s, t))) {
        let points = edges(s).into_iter().filter_map(|(p, q)| through(p, q, t)).chain(edges(t).into_iter().filter_map(|(p, q)| through(p, q, s)));
        for p in points {
            for (k, v) in [p.xy().dot(way), p.xy().dot(way.perp()), p.z].into_iter().enumerate() {
                (low[k], high[k]) = (low[k].min(v), high[k].max(v));
            }
        }
    }
    let depth_mm = (0..3).map(|k| high[k] - low[k]).fold(f64::MAX, f64::min) * mm;
    if depth_mm.is_nan() || depth_mm <= least_mm {
        return None;
    }
    let mid = |k: usize| (low[k] + high[k]) / 2.0;
    let at = way * mid(0) + way.perp() * mid(1);
    (!joined(a, b, at, mm)).then(|| Conflict {
        a: (a.key, a.body),
        b: (b.key, b.body),
        at: Vec3::new(at.x, at.y, mid(2)),
        depth_mm,
        certain: a.certain && b.certain,
    })
}

/// What goes through what in `d`, shown whole as `scene`, by more than `least_mm`: those whose heights are known first, the deepest first.
/// Two beams, a beam and its column, and two units side by side are left alone.
// ponytail: one conflict for each pair of objects, even when they cross twice.
pub fn conflicts(d: &Drawing, scene: &Scene, least_mm: f64) -> Vec<Conflict> {
    let mm = scene.mm_per_unit;
    let mut all = items(d, scene);
    all.sort_by(|a, b| a.lo.x.total_cmp(&b.lo.x));
    let mut found: Vec<Conflict> = (0..all.len())
        .into_par_iter()
        .flat_map_iter(|i| {
            let a = &all[i];
            all[i + 1..]
                .iter()
                .take_while(|b| b.lo.x < a.hi.x)
                .filter(|b| b.lo.y < a.hi.y && b.hi.y > a.lo.y && b.lo.z < a.hi.z && b.hi.z > a.lo.z)
                .filter(|b| a.body.runs() || b.body.runs())
                .filter_map(|b| meet(a, b, mm, least_mm))
                .collect::<Vec<_>>()
        })
        .collect();
    found.sort_by(|a, b| b.certain.cmp(&a.certain).then(b.depth_mm.total_cmp(&a.depth_mm)).then(a.a.0.cmp(&b.a.0)).then(a.b.0.cmp(&b.b.0)));
    found.truncate(MAX_CONFLICTS);
    found
}
