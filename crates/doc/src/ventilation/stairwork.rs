//! How a stair is made: its flights, landings and turning steps, what carries it, its treads and its railings. The stairs of the buildings and those of the
//! walkways share it.

use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::invalid;
use super::metalwork::{Metalwork, WorkFill, WorkFinish, WorkQuantity, WorkRole, choices};
use super::railing::{RailSizes, RailStyle, RailWork, rail_work};
use crate::Result;

choices! {
    /// The way a stair goes.
    StairShape {
        Straight = "straight", "Straight flight";
        Quarter = "quarter", "Quarter turn";
        Half = "half", "Half turn, two flights";
        TwoQuarters = "twoQuarters", "Half turn, three flights";
        Spiral = "spiral", "Spiral stair";
    }
}

choices! {
    /// What carries the steps.
    StairBuild {
        Slab = "slab", "Concrete slab";
        Sides = "sides", "A stringer on each side";
        Centre = "centre", "One stringer in the middle";
    }
}

choices! {
    /// What the treads are.
    TreadKind {
        Solid = "solid", "Solid tread";
        Grating = "grating", "Grating";
        Chequer = "chequer", "Chequer plate";
        Wood = "wood", "Wooden treads";
        Stone = "stone", "Stone or tiles";
    }
}

/// The waist of a concrete flight, mm.
const WAIST_MM: f64 = 150.0;
const STRINGER_MM: (f64, f64) = (10.0, 200.0);

/// The make of a stair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StairStyle {
    pub shape: StairShape,
    /// It turns to the right on the way up.
    pub right: bool,
    /// The risers of each flight, when they are chosen; none for flights as even as they can be.
    pub flights: Vec<u32>,
    /// The length of the landing halfway up a straight stair, mm; 0 for none. In a half turn, the depth of the landing when it is more than the width.
    pub landing_mm: f64,
    /// The turning steps in place of each landing of a turn; 0 for a landing.
    pub winders: u32,
    /// The room between the two flights of a half turn, or the diameter of the post of a spiral, mm.
    pub well_mm: f64,
    /// How far a spiral turns from its first step to its last, degrees.
    pub spiral_deg: f64,
    pub build: StairBuild,
    pub open_risers: bool,
    pub tread: TreadKind,
    pub tread_mm: f64,
    /// How far each tread goes over the one under it, mm.
    pub nosing_mm: f64,
    pub finish: WorkFinish,
    /// A railing on the left and on the right, on the way up.
    pub rail_left: bool,
    pub rail_right: bool,
    pub rail_height_mm: f64,
    pub rail_spacing_mm: f64,
    pub rail: RailStyle,
}

impl Default for StairStyle {
    /// The stair the first drawings have: a straight flight on a concrete slab, no railing.
    fn default() -> Self {
        StairStyle {
            shape: StairShape::Straight,
            right: false,
            flights: Vec::new(),
            landing_mm: 0.0,
            winders: 0,
            well_mm: 100.0,
            spiral_deg: 270.0,
            build: StairBuild::Slab,
            open_risers: false,
            tread: TreadKind::Solid,
            tread_mm: 40.0,
            nosing_mm: 0.0,
            finish: WorkFinish::Concrete,
            rail_left: false,
            rail_right: false,
            rail_height_mm: 1000.0,
            rail_spacing_mm: 1200.0,
            rail: RailStyle::default(),
        }
    }
}

impl StairStyle {
    /// A stair of a walkway: stringers, gratings, no riser plates, a railing on both sides.
    pub fn metal() -> StairStyle {
        StairStyle {
            build: StairBuild::Sides,
            open_risers: true,
            tread: TreadKind::Grating,
            tread_mm: 30.0,
            nosing_mm: 20.0,
            finish: WorkFinish::Galvanised,
            rail_left: true,
            rail_right: true,
            rail: RailStyle { mid_rails: 1, finish: WorkFinish::Galvanised, ..RailStyle::default() },
            ..StairStyle::default()
        }
    }

    pub fn validate(&self) -> Result<()> {
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(self.landing_mm, 0.0, 10_000.0) && ok(self.well_mm, 0.0, 5000.0) && self.winders <= 6 && self.flights.len() <= 3) {
            return Err(invalid("A stair has landings of at most 10 m, a well of at most 5 m, at most 6 turning steps in a corner and 3 flights."));
        }
        if !(ok(self.spiral_deg, 90.0, 1440.0) && ok(self.tread_mm, 2.0, 300.0) && ok(self.nosing_mm, 0.0, 200.0)) {
            return Err(invalid("A spiral turns 90 to 1440 degrees; a tread is 2 to 300 mm thick and goes at most 200 mm over the next."));
        }
        if !(ok(self.rail_height_mm, 300.0, 3000.0) && ok(self.rail_spacing_mm, 200.0, 5000.0)) {
            return Err(invalid("The railing of a stair is 300 to 3000 mm high, with posts 200 to 5000 mm apart."));
        }
        self.rail.validate(self.rail_height_mm)
    }

    /// The flights and the corners between them.
    fn turns(&self) -> usize {
        match self.shape {
            StairShape::Straight => usize::from(self.landing_mm > 0.0),
            StairShape::Quarter | StairShape::Half => 1,
            StairShape::TwoQuarters => 2,
            StairShape::Spiral => 0,
        }
    }

    /// The fewest risers its flights and its turning steps need.
    pub fn fewest_risers(&self) -> usize {
        // A spiral turns on one tread at least, which is a riser lower than where it arrives.
        if self.shape == StairShape::Spiral { 2 } else { self.between() + self.turns() + 1 }
    }

    /// The risers between the turning steps of its corners.
    fn between(&self) -> usize {
        // A half turn with turning steps has two corners.
        let corners = if self.shape == StairShape::Half { 2 } else { self.turns() };
        if self.winders > 1 && !matches!(self.shape, StairShape::Straight | StairShape::Spiral) {
            corners * self.winders as usize - self.turns()
        } else {
            0
        }
    }

    /// The risers of each flight out of `n`, those between the turning steps being taken off first.
    fn split(&self, n: usize) -> Vec<usize> {
        let turns = self.turns();
        let left = n.saturating_sub(self.between()).max(turns + 1);
        let mut out: Vec<usize> = Vec::new();
        for k in 0..turns {
            let used: usize = out.iter().sum();
            let room = left - used - (turns - k);
            let even = (left - used) / (turns + 1 - k);
            out.push(self.flights.get(k).map_or(even, |f| *f as usize).clamp(1, room.max(1)));
        }
        out.push(left.saturating_sub(out.iter().sum::<usize>()).max(1));
        out
    }
}

/// The steps of a stair, mm.
#[derive(Clone, Copy, Debug)]
pub struct StairSizes {
    pub width_mm: f64,
    pub going_mm: f64,
    pub riser_mm: f64,
    pub risers: usize,
}

/// A stair built from the middle of its first riser, going up along x, mm; its foot at height 0.
#[derive(Clone, Debug, Default)]
pub struct StairWork {
    pub work: Metalwork,
    /// The outline of each step and landing in plan, with its height.
    pub steps: Vec<(Vec<Vec2>, f64)>,
    /// What is drawn in plan: the outline of each flight, landing and turning step, and the lines between the treads of a flight.
    pub outlines: Vec<Vec<Vec2>>,
    pub noses: Vec<(Vec2, Vec2)>,
    /// The walking line, up.
    pub walk: Vec<Vec2>,
    /// The two edges, on the way up, at the noses of the steps.
    pub left: Vec<Vec3>,
    pub right: Vec<Vec3>,
    /// Where it arrives and the way it goes there, radians.
    pub exit: Vec2,
    pub exit_angle: f64,
    pub rails: Vec<RailWork>,
    pub treads: usize,
    pub landings: usize,
}

struct Builder<'a> {
    out: StairWork,
    sz: StairSizes,
    st: &'a StairStyle,
    /// Where the next riser is, the way up there, and the height reached.
    at: Vec2,
    way: Vec2,
    z: f64,
}

impl Builder<'_> {
    /// The side the stair turns to: 1 left, -1 right.
    fn turn(&self) -> f64 {
        if self.st.right { -1.0 } else { 1.0 }
    }

    fn mark(&mut self) {
        let half = self.way.perp() * (self.sz.width_mm / 2.0);
        self.out.left.push((self.at + half).to3(self.z));
        self.out.right.push((self.at - half).to3(self.z));
        self.out.walk.push(self.at);
    }

    fn floor(&mut self, mut ring: Vec<Vec2>, landing: bool) {
        if cadcraft_geom::shoelace(&ring) < 0.0 {
            ring.reverse();
        }
        let (z, st) = (self.z, self.st);
        self.out.steps.push((ring.clone(), z));
        if landing {
            self.out.landings += 1;
        } else {
            self.out.treads += 1;
        }
        let (fill, finish) = match st.tread {
            TreadKind::Grating => (WorkFill::Grating { bearing_mm: 30.0, cross_mm: 30.0 }, st.finish),
            TreadKind::Wood => (WorkFill::Solid, WorkFinish::Wood),
            _ => (WorkFill::Solid, st.finish),
        };
        // A concrete landing is as thick as the flights it holds; their steps are cast with them.
        let thick = if st.build == StairBuild::Slab && landing { st.tread_mm.max(WAIST_MM) } else { st.tread_mm };
        self.out.work.plate(ring.iter().map(|p| p.to3(z)).collect(), thick, fill, WorkRole::Tread, finish);
    }

    /// The upright plate under the nose of a step, from `a` to `b`.
    fn riser(&mut self, a: Vec2, b: Vec2) {
        if self.st.open_risers || self.st.build == StairBuild::Slab {
            return;
        }
        let (low, high) = (self.z - self.sz.riser_mm, self.z - self.st.tread_mm);
        if high - low > 5.0 {
            let ring = vec![b.to3(low), a.to3(low), a.to3(high), b.to3(high)];
            let finish = if self.st.tread == TreadKind::Wood { WorkFinish::Wood } else { self.st.finish };
            self.out.work.plate(ring, 6.0, WorkFill::Solid, WorkRole::Riser, finish);
        }
    }

    /// `m` risers in a row: the last one goes up to what follows.
    fn flight(&mut self, m: usize) {
        let StairSizes { width_mm, going_mm: g, riser_mm: h, .. } = self.sz;
        let (from, foot, way, side) = (self.at, self.z, self.way, self.way.perp() * (width_mm / 2.0));
        self.z += h;
        self.mark();
        for j in 0..m.saturating_sub(1) {
            let (a, b) = (from + way * (g * j as f64), from + way * (g * (j + 1) as f64));
            self.riser(a + side, a - side);
            let front = a - way * self.st.nosing_mm;
            self.floor(vec![front - side, b - side, b + side, front + side], false);
            self.z += h;
        }
        self.at = from + way * (g * m.saturating_sub(1) as f64);
        if m > 1 {
            self.out.outlines.push(vec![from - side, self.at - side, self.at + side, from + side]);
            self.out.noses.extend((1..m - 1).map(|j| from + way * (g * j as f64)).map(|p| (p - side, p + side)));
        }
        self.riser(self.at + side, self.at - side);
        if m > 1 {
            self.mark();
            if self.st.build == StairBuild::Slab {
                self.slab(from, foot, m);
            }
        }
    }

    /// The concrete under a flight: its steps and its waist in one piece, as wide as the stair.
    fn slab(&mut self, from: Vec2, foot: f64, m: usize) {
        let StairSizes { width_mm, going_mm: g, riser_mm: h, .. } = self.sz;
        let (way, side) = (self.way, self.way.perp() * (width_mm / 2.0));
        let drop = WAIST_MM * h.hypot(g) / g;
        let steps = (m - 1) as f64;
        let mut ring = vec![(0.0, foot)];
        for j in 0..m - 1 {
            let z = foot + h * (j + 1) as f64 - self.st.tread_mm.min(h / 2.0);
            ring.push((g * j as f64, z));
            ring.push((g * (j + 1) as f64, z));
        }
        // The underside comes down to the floor it stands on, and no further.
        let start = ((drop / h - 1.0) * g).clamp(0.0, g * steps * 0.9);
        ring.push((g * steps, foot + h * (steps + 1.0) - drop));
        ring.push((start, foot));
        // Seen from its right-hand side, the way up runs to the right: the outline turns clockwise as it is made.
        ring.reverse();
        let outline: Vec<Vec3> = ring.iter().map(|(x, z)| (from - side + way * *x).to3(*z)).collect();
        self.out.work.plate(outline, width_mm, WorkFill::Solid, WorkRole::Tread, WorkFinish::Concrete);
    }

    /// A corner a quarter round, on one landing or on turning steps.
    fn quarter(&mut self) {
        let (w, t) = (self.sz.width_mm, self.turn());
        let inner = self.at + self.way.perp() * (t * w / 2.0);
        let (out, on) = (self.way.perp() * -t, self.way);
        let n = self.st.winders.max(1) as usize;
        // Where a line at `k` of `n` parts of the quarter meets the outer sides of the square.
        let edge = |k: usize| {
            let (s, c) = (std::f64::consts::FRAC_PI_2 * k as f64 / n as f64).sin_cos();
            inner + (out * c + on * s) * (w / c.max(s))
        };
        let corner = inner + (out + on) * w;
        let outer = |b: &mut Self, p: Vec2| {
            let z = b.z;
            if t > 0.0 { b.out.right.push(p.to3(z)) } else { b.out.left.push(p.to3(z)) }
        };
        for k in 0..n {
            if k > 0 {
                self.z += self.sz.riser_mm;
                self.riser(inner, edge(k));
                outer(self, edge(k));
            }
            let mut ring = vec![inner, edge(k)];
            if 2 * k < n && 2 * (k + 1) > n {
                ring.push(corner);
                outer(self, corner);
            }
            ring.push(edge(k + 1));
            self.out.outlines.push(ring.clone());
            self.floor(ring, n == 1);
        }
        self.out.walk.push(inner + (out + on) * (w / 2.0));
        self.at = inner + on * (w / 2.0);
        self.way = self.way.perp() * t;
    }

    /// A landing `long` along the way.
    fn landing(&mut self, long: f64) {
        let side = self.way.perp() * (self.sz.width_mm / 2.0);
        let (a, b) = (self.at, self.at + self.way * long);
        let ring = vec![a - side, b - side, b + side, a + side];
        self.out.outlines.push(ring.clone());
        self.floor(ring, true);
        // The noses of the flight that follows are in line with a point one tread before it.
        let turn = self.way * self.sz.going_mm;
        if long > self.sz.going_mm {
            let z = self.z;
            self.out.left.push((b - turn + side).to3(z));
            self.out.right.push((b - turn - side).to3(z));
        }
        self.at = b;
    }

    /// The landing of a half turn: across the two flights and the room between them.
    fn half_landing(&mut self) {
        let (w, well, t) = (self.sz.width_mm, self.st.well_mm, self.turn());
        let deep = self.st.landing_mm.max(w);
        let across = self.way.perp() * t;
        let near = self.at - across * (w / 2.0);
        let wide = 2.0 * w + well;
        let ring = vec![near, near + self.way * deep, near + self.way * deep + across * wide, near + across * wide];
        for p in &ring[1..3] {
            let p = p.to3(self.z);
            if t > 0.0 { self.out.right.push(p) } else { self.out.left.push(p) }
        }
        self.out.walk.push(self.at + self.way * (deep / 2.0));
        self.out.walk.push(self.at + self.way * (deep / 2.0) + across * (w + well));
        self.out.outlines.push(ring.clone());
        self.floor(ring, true);
        self.at += across * (w + well);
        self.way = self.way * -1.0;
    }

    fn spiral(&mut self) {
        let StairSizes { width_mm: w, riser_mm: h, risers, .. } = self.sz;
        let (t, post) = (self.turn(), (self.st.well_mm / 2.0).max(25.0));
        let centre = self.at + self.way.perp() * (t * (post + w / 2.0));
        let n = risers.saturating_sub(1).max(1);
        let step = self.st.spiral_deg.to_radians() / n as f64;
        let first = self.way.perp() * -t;
        let ray = |a: f64| first.rotate(a * t);
        let rays: Vec<(Vec2, Vec2)> =
            (0..=2 * n).map(|k| step * k as f64 / 2.0).map(|a| (centre + ray(a) * post, centre + ray(a) * (post + w))).collect();
        for k in 0..n {
            self.z += h;
            let (a, m, b) = (rays[2 * k], rays[2 * k + 1], rays[2 * k + 2]);
            self.riser(a.0, a.1);
            self.floor(vec![a.0, a.1, m.1, b.1, b.0], false);
            for (p, up) in [(a, 0.0), (m, 0.5)] {
                let z = self.z + h * up;
                if t > 0.0 {
                    self.out.right.push(p.1.to3(z))
                } else {
                    self.out.left.push(p.1.to3(z))
                }
                self.out.walk.push((p.0 + p.1) * 0.5);
            }
        }
        self.z += h;
        self.out.outlines.push(rays.iter().map(|r| r.1).chain(rays.iter().rev().map(|r| r.0)).collect());
        self.out.noses.extend((1..n).map(|k| rays[2 * k]));
        let last = rays[2 * n];
        if t > 0.0 {
            self.out.right.push(last.1.to3(self.z))
        } else {
            self.out.left.push(last.1.to3(self.z))
        }
        self.out.walk.push((last.0 + last.1) * 0.5);
        self.at = (last.0 + last.1) * 0.5;
        self.way = ray(step * n as f64).perp() * t;
        let top = self.z + if self.st.rail_left || self.st.rail_right { self.st.rail_height_mm } else { 0.0 };
        self.out.work.bar(centre.to3(0.0), centre.to3(top), (2.0 * post, 2.0 * post, true), WorkRole::Beam, self.st.finish);
    }

    /// What carries the steps, and the railings.
    fn finish(mut self) -> StairWork {
        let st = self.st;
        let clean = |line: &[Vec3]| -> Vec<Vec3> {
            let mut out: Vec<Vec3> = Vec::new();
            for p in line {
                if out.last().is_none_or(|q| (*q - *p).len() > 1.0) {
                    out.push(*p);
                }
            }
            out
        };
        self.out.left = clean(&self.out.left);
        self.out.right = clean(&self.out.right);
        let (wide, high) = STRINGER_MM;
        let mut beam = |line: &[Vec3], (wide, high): (f64, f64), down: f64| {
            for w in line.windows(2) {
                let d = Vec3::new(0.0, 0.0, -down);
                let (mut a, b) = (w[0] + d, w[1] + d);
                // It is cut where it comes to the floor it stands on.
                let least = high / 2.0;
                if a.z < least && b.z > least {
                    a = a + (b - a) * ((least - a.z) / (b.z - a.z));
                }
                self.out.work.bar(a, b, (wide, high, false), WorkRole::Beam, st.finish);
            }
        };
        match st.build {
            StairBuild::Slab => {}
            StairBuild::Sides => {
                for line in [self.out.left.clone(), self.out.right.clone()] {
                    beam(&line, (wide, high), self.sz.riser_mm);
                }
            }
            StairBuild::Centre if st.shape != StairShape::Spiral => {
                let middle: Vec<Vec3> = if self.out.left.len() == self.out.right.len() {
                    self.out.left.iter().zip(&self.out.right).map(|(a, b)| (*a + *b) * 0.5).collect()
                } else {
                    // Round a corner the outer side has more points: the heights go with the length of the walking line.
                    let total: f64 = self.out.walk.windows(2).map(|w| w[0].dist(w[1])).sum();
                    let (top, mut gone) = (self.z, 0.0);
                    let mut line = vec![self.out.walk[0].to3(self.sz.riser_mm)];
                    for w in self.out.walk.windows(2) {
                        gone += w[0].dist(w[1]);
                        line.push(w[1].to3(self.sz.riser_mm + (top - self.sz.riser_mm) * gone / total.max(1.0)));
                    }
                    line
                };
                beam(&middle, (150.0, high), self.sz.riser_mm + high / 2.0);
            }
            StairBuild::Centre => {}
        }
        let sizes = RailSizes { height_mm: st.rail_height_mm, post_spacing_mm: st.rail_spacing_mm, post_mm: 40.0, rail_mm: 40.0 };
        for (on, line, flip) in [(st.rail_left, &self.out.left, true), (st.rail_right, &self.out.right, false)] {
            // The outer side of a railing is away from the steps.
            let style = RailStyle { flip, corner_posts: st.shape != StairShape::Spiral, ..st.rail.clone() };
            if on && let Some(w) = rail_work(line, sizes, &style, &[]) {
                self.out.rails.push(w);
            }
        }
        (self.out.exit, self.out.exit_angle) = (self.at, self.way.angle());
        self.out
    }
}

/// Builds the stair.
pub fn stair_work(sz: StairSizes, st: &StairStyle) -> StairWork {
    let mut b = Builder { out: StairWork::default(), sz, st, at: Vec2::ZERO, way: Vec2::X, z: 0.0 };
    if st.shape == StairShape::Spiral {
        b.spiral();
        return b.finish();
    }
    let flights = st.split(sz.risers);
    for (k, m) in flights.iter().enumerate() {
        b.flight(*m);
        if k + 1 == flights.len() {
            break;
        }
        match st.shape {
            StairShape::Straight => b.landing(st.landing_mm),
            StairShape::Half if st.winders > 1 => {
                b.quarter();
                if st.well_mm > 1.0 {
                    b.landing(st.well_mm);
                }
                b.z += sz.riser_mm;
                b.quarter();
            }
            StairShape::Half => b.half_landing(),
            _ => b.quarter(),
        }
    }
    b.finish()
}

impl StairWork {
    /// Its pieces and those of its railings, together.
    pub fn all(&self) -> Metalwork {
        let mut m = self.work.clone();
        self.rails.iter().for_each(|r| m.append(r.work.clone()));
        m
    }

    /// What it takes, as lines of the takeoff of `object`.
    pub fn quantities(&self, object: &str, sz: StairSizes, st: &StairStyle) -> Vec<WorkQuantity> {
        let tread = format!("{:.0} x {:.0} mm, {}", sz.width_mm, sz.going_mm + st.nosing_mm, st.tread.label());
        let mut list = vec![WorkQuantity { count: Some(self.treads), ..WorkQuantity::new(object, "Tread", tread) }];
        if self.landings > 0 {
            list.push(WorkQuantity { count: Some(self.landings), ..WorkQuantity::new(object, "Landing", st.tread.label()) });
        }
        let stringers = self.work.length_m(WorkRole::Beam);
        if stringers > 0.0 {
            list.push(WorkQuantity { length_m: Some(stringers), ..WorkQuantity::new(object, "Stringer", st.finish.label()) });
        }
        for r in &self.rails {
            let sizes = RailSizes { height_mm: st.rail_height_mm, post_spacing_mm: st.rail_spacing_mm, post_mm: 40.0, rail_mm: 40.0 };
            super::metalwork::add_quantities(&mut list, r.quantities(object, sizes, &st.rail));
        }
        list
    }
}
