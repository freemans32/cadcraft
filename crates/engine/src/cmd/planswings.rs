//! Doors known by their swing: a quarter of a circle beside a gap of a wall, as wide as its radius, is a door whatever the layer or the block
//! it is drawn on. Without its door a gap stays open, and the rooms on both sides are never closed.

use std::f64::consts::TAU;

use cadcraft_doc::{Drawing, DrawnSwing, EntityKind, EntityStore, Handle, SWING_DEG, straight_sides};
use cadcraft_geom::{Mat3, Vec2};

/// Most objects read, inside the blocks included.
const MAX_READ: usize = 200_000;
/// The leaves that are a door's, mm.
const LEAF_MM: std::ops::RangeInclusive<f64> = 550.0..=1300.0;
/// How far a hinge or a closed leaf may be from the end of the wall, along it, mm.
const JAMB_MM: f64 = 150.0;
/// How much wider than the leaf the gap may be, mm: its frame, and the bit of wall left at each jamb.
const FRAME_MM: f64 = 2.0 * JAMB_MM;

/// The swing of a door, the object of model space it is or is in, and the straight lines drawn from its hinge: its leaf is one of them.
pub(super) struct Swing {
    pub(super) drawn: DrawnSwing,
    pub(super) source: Handle,
    pub(super) sides: Vec<(Vec2, Vec2)>,
}

impl std::ops::Deref for Swing {
    type Target = DrawnSwing;
    fn deref(&self) -> &DrawnSwing {
        &self.drawn
    }
}

impl Swing {
    pub(super) fn radius(&self) -> f64 {
        self.hinge.dist(self.ends[0])
    }
}

/// What a layer says of the lines on it, for the swings: nothing of what they are, or that they are doors.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Says {
    Nothing,
    Doors,
}

/// The swings read so far, and the straight lines that may be their leaves.
#[derive(Default)]
struct Found {
    read: usize,
    swings: Vec<Swing>,
    sides: Vec<(Vec2, Vec2)>,
}

/// An end of a wall: where it stops, the way it goes on, and the wall's thickness (mm), style and height.
pub(super) struct WallEnd {
    pub(super) at: Vec2,
    pub(super) out: Vec2,
    pub(super) thick: f64,
    pub(super) style: String,
    pub(super) height: f64,
}

/// A door to make: the piece of wall that closes its gap, the middle of the opening, its clear width (drawing units), its leaves.
pub(super) struct Doorway {
    pub(super) wall: usize,
    pub(super) to: Vec2,
    pub(super) at: Vec2,
    pub(super) width: f64,
    pub(super) double: bool,
}

/// The swings of model space on the layers `says` reads (`None`: they are something else than doors), in and out of the blocks `silent_block`
/// allows. On a layer that says nothing only a quarter of a circle is one; on those of the doors, any arc of a door ajar.
pub(super) fn swings(d: &Drawing, mm: f64, says: &dyn Fn(&str) -> Option<Says>, silent_block: &dyn Fn(&str) -> bool) -> Vec<Swing> {
    let mut out = Found::default();
    for e in d.model.iter() {
        let layer = e.common.layer.as_str();
        match &e.kind {
            EntityKind::Insert(i) if !super::planelements::made_here(e) && silent_block(&i.block) => {
                if let Some(b) = d.block(&i.block) {
                    let at = Place { m: i.transform(b.base.xy()), layer, source: e.handle, depth: 1 };
                    inside(d, &b.entities, &at, says, silent_block, mm, &mut out);
                }
            }
            k => {
                if let Some(says) = says(layer) {
                    out.add(k, Mat3::IDENTITY, e.handle, says, mm);
                }
            }
        }
    }
    let mut swings = out.swings;
    let mut from: Vec<(Vec2, Vec2)> = out.sides.iter().flat_map(|(a, b)| [(*a, *b), (*b, *a)]).collect();
    from.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    for s in &mut swings {
        let near = 0.15 * s.radius();
        let first = from.partition_point(|(p, _)| p.x < s.hinge.x - near);
        s.sides = from[first..].iter().take_while(|(p, _)| p.x <= s.hinge.x + near).filter(|(p, _)| p.dist(s.hinge) <= near).copied().collect();
    }
    swings
}

/// Where the objects of a block are placed.
struct Place<'a> {
    m: Mat3,
    layer: &'a str,
    source: Handle,
    depth: usize,
}

fn inside(
    d: &Drawing,
    entities: &EntityStore,
    p: &Place<'_>,
    says: &dyn Fn(&str) -> Option<Says>,
    silent_block: &dyn Fn(&str) -> bool,
    mm: f64,
    out: &mut Found,
) {
    for e in entities.iter() {
        out.read += 1;
        if out.read > MAX_READ {
            return;
        }
        let layer = if e.common.layer == "0" { p.layer } else { e.common.layer.as_str() };
        match &e.kind {
            EntityKind::Insert(i) if p.depth < 5 && silent_block(&i.block) => {
                if let Some(b) = d.block(&i.block) {
                    let at = Place { m: p.m.then_before(i.transform(b.base.xy())), layer, source: p.source, depth: p.depth + 1 };
                    inside(d, &b.entities, &at, says, silent_block, mm, out);
                }
            }
            k => {
                if let Some(says) = says(layer) {
                    out.add(k, p.m, p.source, says, mm);
                }
            }
        }
    }
}

impl Found {
    /// Reads `k`, placed by `m`: the swings it is or has among its sides, and its straight sides as long as a leaf.
    fn add(&mut self, k: &EntityKind, m: Mat3, source: Handle, says: Says, mm: f64) {
        let sweeps = if says == Says::Doors { SWING_DEG } else { 75.0..=105.0 };
        let mut add = |hinge: Vec2, ends: [Vec2; 2], tip: Vec2| {
            let drawn = DrawnSwing { hinge: m.apply(hinge), ends: ends.map(|p| m.apply(p)), tip: m.apply(tip) };
            if LEAF_MM.contains(&(drawn.hinge.dist(drawn.ends[0]) * mm)) {
                self.swings.push(Swing { drawn, source, sides: Vec::new() });
            }
        };
        match k {
            EntityKind::Arc(a) => {
                let sweep = (a.end - a.start).rem_euclid(TAU);
                if sweeps.contains(&sweep.to_degrees()) {
                    let on = |t: f64| a.center.xy() + Vec2::from_angle(t) * a.radius;
                    add(a.center.xy(), [on(a.start), on(a.end)], on(a.start + sweep / 2.0));
                }
            }
            EntityKind::LwPolyline(p) => {
                let close = p.vertices.first().filter(|_| p.closed);
                for (u, v) in p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)) {
                    let b = u.bulge;
                    if sweeps.contains(&(4.0 * b.abs().atan()).to_degrees()) {
                        let half = (v.p - u.p) / 2.0;
                        let left = Vec2::new(-half.y, half.x);
                        add(u.p + half + left * ((1.0 - b * b) / (2.0 * b)), [u.p, v.p], u.p + half - left * b);
                    }
                }
            }
            _ => {}
        }
        let leaves = straight_sides(k).into_iter().map(|(a, b)| (m.apply(a), m.apply(b)));
        self.sides.extend(leaves.filter(|(a, b)| (0.8 * LEAF_MM.start()..=1.2 * LEAF_MM.end()).contains(&(a.dist(*b) * mm))));
    }
}

/// The gap that starts at the end `e` of a wall, measured from it: where it starts (0, or the far face of a wall across the end), where the
/// first wall across or facing it has its line, and where it has its face.
fn across(e: &WallEnd, ends: &[WallEnd], segs: &[(Vec2, Vec2, f64)], mm: f64) -> Option<(f64, f64, f64)> {
    let least = 300.0 / mm;
    let facing = ends
        .iter()
        .filter(|o| o.out.dot(e.out) < -0.99 && (o.at - e.at).cross(e.out).abs() * mm <= (e.thick.min(o.thick) * 0.6).max(30.0))
        .map(|o| (o.at - e.at).dot(e.out))
        .map(|s| (s, s));
    let crossing: Vec<(f64, f64)> = segs
        .iter()
        .filter_map(|(a, b, t)| {
            let ab = *b - *a;
            let denom = e.out.cross(ab);
            // A wall that runs across, not along; its end may stop at the face of this one.
            if denom.abs() < 0.5 * ab.len() {
                return None;
            }
            let u = (*a - e.at).cross(e.out) / denom;
            let s = (*a - e.at).cross(ab) / denom;
            let over = e.thick / mm / ab.len().max(1e-12);
            (-over..=1.0 + over).contains(&u).then_some((s, t / 2.0 / mm))
        })
        .collect();
    let from = crossing.iter().filter(|(s, half)| (s - half) * mm < 50.0 && s + half > 0.0).map(|(s, half)| s + half).fold(0.0, f64::max);
    facing
        .chain(crossing.iter().map(|(s, half)| (*s, s - half)))
        .filter(|(_, face)| *face > from + least)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(line, face)| (from, line, face))
}

/// The gap swing `s` closes, if it stands in one: hinged at one side, its leaf closing on the other (or on the leaf of a twin among `all`).
pub(super) fn doorway(s: &Swing, all: &[Swing], ends: &[WallEnd], segs: &[(Vec2, Vec2, f64)], mm: f64) -> Option<Doorway> {
    let r = s.radius();
    let mut best: Option<(f64, Doorway)> = None;
    for closed in s.ends {
        let dir = (closed - s.hinge) / r;
        for (i, e) in ends.iter().enumerate() {
            let same = e.out.dot(dir);
            if same.abs() < 0.99 {
                continue;
            }
            // The side of the gap this wall ends at: that of the hinge, or that of the lock.
            let jamb = if same > 0.0 { s.hinge } else { closed };
            let off = (jamb - e.at).cross(e.out).abs() * mm;
            if off > e.thick / 2.0 + 100.0 || jamb.dist(e.at) * mm > 1000.0 {
                continue;
            }
            let Some((from, line, face)) = across(e, ends, segs, mm) else { continue };
            let along = ((jamb - e.at).dot(e.out) - from).abs() * mm;
            if along > JAMB_MM {
                continue;
            }
            let clear = face - from;
            let fits = |leaves: f64| clear >= 0.85 * leaves * r && clear <= leaves * r + FRAME_MM / mm;
            let far = e.at + e.out * face;
            let twin = || {
                same > 0.0
                    && all.iter().any(|o| {
                        (o.radius() - r).abs() <= 0.1 * r
                            && (o.hinge - far).dot(e.out).abs() * mm <= JAMB_MM
                            && (o.hinge - s.hinge).cross(e.out).abs() * mm <= 100.0
                    })
            };
            let double = !fits(1.0) && fits(2.0) && twin();
            if !fits(1.0) && !double {
                continue;
            }
            let cost = along + off;
            if best.as_ref().is_none_or(|b| cost < b.0) {
                let leaves = if double { 2.0 } else { 1.0 };
                let width = clear.min(leaves * r);
                // Where its leaf is drawn, inside the gap.
                let leaf = if double {
                    from + clear / 2.0
                } else {
                    ((s.hinge + closed) / 2.0 - e.at).dot(e.out).min(face - width / 2.0).max(from + width / 2.0)
                };
                best = Some((cost, Doorway { wall: i, to: e.at + e.out * line, at: e.at + e.out * leaf, width, double }));
            }
        }
    }
    best.map(|b| b.1)
}
