//! Every piece of a frame, with its place in space: the plan, the elevation, the 3D view, the building's file and the takeoff all read these.

use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::calc::{Bar, FrameStudy, Shape, Truss, truss};
use super::timber::Section;
use super::{FrameModel, FrameParams, FramePart, FrameValley};

/// A straight piece of timber or of steel, mm: x along the ridge and y across the span from the origin of the block, z from the zero of the building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePiece {
    pub part: FramePart,
    pub a: Vec3,
    pub b: Vec3,
    /// Its section, whose height goes along `up`, a unit vector square to the piece.
    pub size: Section,
    pub up: Vec3,
    /// The truss it belongs to, counted from the origin.
    pub truss: Option<usize>,
}

impl FramePiece {
    pub fn length_mm(&self) -> f64 {
        (self.b - self.a).len()
    }

    /// The way its width goes, a unit vector.
    pub fn side(&self) -> Vec3 {
        self.up.cross((self.b - self.a).normalized())
    }

    /// What an upright plane cuts of it, as outlines, the second one the inside of a tube: `flat` gives the place on the plane of a point in space, and how
    /// far in front of it that point is. Empty when the plane misses the piece.
    pub fn cut(&self, flat: impl Fn(Vec3) -> (Vec2, f64)) -> Vec<Vec<Vec2>> {
        // Cut right through, it shows its section.
        let along = |q: &Vec2| {
            let off = self.side() * q.x + self.up * q.y;
            let ((p, dp), (q, dq)) = (flat(self.a + off), flat(self.b + off));
            ((dp > 0.0) != (dq > 0.0)).then(|| p.lerp(q, dp / (dp - dq)))
        };
        let through: Option<Vec<Vec<Vec2>>> = self.size.outline().iter().map(|r| r.iter().map(along).collect()).collect();
        if let Some(rings) = through {
            return rings;
        }
        let (w, h) = (self.side() * (self.size.b / 2.0), self.up * (self.size.h / 2.0));
        let ends = [self.a, self.b].map(|e| [e - w - h, e + w - h, e + w + h, e - w + h].map(&flat));
        let mut found: Vec<Vec2> = Vec::new();
        let mut edge = |(p, dp): (Vec2, f64), (q, dq): (Vec2, f64)| {
            if (dp > 0.0) != (dq > 0.0) {
                found.push(p.lerp(q, dp / (dp - dq)));
            }
        };
        for i in 0..4 {
            edge(ends[0][i], ends[1][i]);
            for end in &ends {
                edge(end[i], end[(i + 1) % 4]);
            }
        }
        // The cut of a box is convex: its corners go round its middle.
        let middle = found.iter().fold(Vec2::ZERO, |a, p| a + *p) / found.len().max(1) as f64;
        found.sort_by(|p, q| (*p - middle).angle().total_cmp(&(*q - middle).angle()));
        found.dedup_by(|p, q| p.dist(*q) < 0.01);
        if found.len() < 3 { Vec::new() } else { vec![found] }
    }
}

/// A line of the takeoff of the frames.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameQuantity {
    pub part: String,
    pub section: String,
    /// The class of the timber or of the steel.
    pub class: String,
    pub count: usize,
    pub length_m: f64,
    pub volume_m3: f64,
    pub mass_kg: f64,
}

/// What lies over the axis of a principal rafter, square to the slope, mm.
pub(super) struct Layers {
    /// Half of the principal rafter, the purlins and the rafters.
    half: f64,
    purlin: f64,
    rafter: f64,
    /// The three together: where the covering starts.
    pub top: f64,
}

impl Layers {
    pub fn of(p: &FrameParams) -> Layers {
        let half = p.section(FramePart::Principal).h / 2.0;
        let (mut purlin, mut rafter) = (0.0, 0.0);
        if !p.model.trussed() {
            let (s, a) = (p.section(FramePart::Purlin), p.pitch_deg.to_radians());
            purlin = if p.stands() { s.h * a.cos() + s.b * a.sin() } else { s.h };
        }
        if p.model.raftered() {
            rafter = p.section(FramePart::Rafter).h;
        }
        Layers { half, purlin, rafter, top: half + purlin + rafter }
    }

    /// The axis of the principal rafter over the axis of the wall, mm above the floor: the truss lies on the wall, or its nodes on the head of its posts.
    pub fn axis_mm(&self, p: &FrameParams) -> f64 {
        if p.model.steel() {
            return p.elevation_mm + p.truss_high_m() * 1000.0;
        }
        let tied = p.model.parts(false).contains(&FramePart::Tie);
        p.elevation_mm + if tied { p.section(FramePart::Tie).h / 2.0 } else { self.half / p.pitch_deg.to_radians().cos() }
    }
}

/// The pieces laid so far, with what places them.
struct Yard<'a> {
    p: &'a FrameParams,
    s: Shape,
    l: Layers,
    /// The axis of the principal rafters over the axis of the wall.
    axis: f64,
    /// Half of the span, or all of it under one slope, mm.
    run: f64,
    out: Vec<FramePiece>,
}

const LEVEL: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

impl<'a> Yard<'a> {
    fn new(p: &'a FrameParams) -> Self {
        let (s, l) = (Shape::of(p), Layers::of(p));
        Yard { p, axis: l.axis_mm(p), run: s.run * 1000.0, s, l, out: Vec::new() }
    }

    /// `up` is any way that is not along the piece: it is made square to it.
    fn add(&mut self, part: FramePart, size: Section, a: Vec3, b: Vec3, up: Vec3, truss: Option<usize>) {
        let d = b - a;
        if d.len() < 50.0 {
            return;
        }
        let way = d.normalized();
        let up = (up - way * up.dot(way)).normalized();
        self.out.push(FramePiece { part, a, b, size, up, truss });
    }

    /// The slopes along the ridge: the far one or not.
    fn sides(&self) -> &'static [bool] {
        if self.p.model == FrameModel::Mono { &[false] } else { &[false, true] }
    }

    /// Where the covering starts and stops along the ridge: past the gables, but not where it runs onto the next roof.
    fn edges(&self) -> (f64, f64) {
        let (p, past) = (self.p, if self.p.hipped { 0.0 } else { self.p.gable_mm });
        let end = |v: FrameValley| if p.valley == v { 0.0 } else { past };
        (-end(FrameValley::Start), p.length_mm + end(FrameValley::End))
    }

    /// Where a line along the ridge starts and stops, its lower side `z` mm above the floor: on the next roof, it lands on its rafters.
    fn along(&self, z: f64) -> (f64, f64) {
        let (from, to) = self.edges();
        let more = self.p.valley_reach_mm(z - self.p.cover_mm());
        match self.p.valley {
            FrameValley::None => (from, to),
            FrameValley::Start => (from - more, to),
            FrameValley::End => (from, to + more),
        }
    }

    /// Where the ridge starts and how far it is from the other end.
    fn hip(&self) -> f64 {
        if self.p.hipped { self.run } else { 0.0 }
    }

    /// A point of a slope: `u` in plan from the wall, `off` square to the slope from the axis of the principal rafters.
    fn on(&self, far: bool, x: f64, u: f64, off: f64) -> Vec3 {
        let y = u - off * self.s.angle.sin();
        Vec3::new(x, if far { self.p.span_mm - y } else { y }, self.axis + u * self.s.angle.tan() + off * self.s.angle.cos())
    }

    /// The same on the slope of an end of a hipped roof, which is seen along the ridge.
    fn at_end(&self, last: bool, y: f64, u: f64, off: f64) -> Vec3 {
        let x = u - off * self.s.angle.sin();
        Vec3::new(if last { self.p.length_mm - x } else { x }, y, self.axis + u * self.s.angle.tan() + off * self.s.angle.cos())
    }

    /// The way out of a slope, and out of that of an end.
    fn square(&self, far: bool) -> Vec3 {
        let (sin, cos) = self.s.angle.sin_cos();
        Vec3::new(0.0, if far { sin } else { -sin }, cos)
    }

    fn end_square(&self, last: bool) -> Vec3 {
        let (sin, cos) = self.s.angle.sin_cos();
        Vec3::new(if last { sin } else { -sin }, 0.0, cos)
    }

    /// The trusses: the bars of one timber make one piece.
    fn trusses(&mut self, t: &Truss) {
        let mut timbers: Vec<(Bar, Vec2, Vec2)> = Vec::new();
        for b in &t.bars {
            let (from, to) = (t.nodes[b.a], t.nodes[b.b]);
            match timbers.last_mut() {
                Some(last) if last.0.piece == b.piece => last.2 = to,
                _ => timbers.push((*b, from, to)),
            }
        }
        // Trussed rafters and steel ones carry the edge of the roof themselves: their slopes go past the walls.
        if !self.p.model.raftered() {
            for (_, from, to) in timbers.iter_mut().filter(|t| t.0.part == FramePart::Principal) {
                let past = (*to - *from).normalized() * (self.p.overhang_mm / 1000.0 / self.s.angle.cos());
                if (from.y - self.s.high).abs() < 1e-6 {
                    *from -= past;
                } else if (to.y - self.s.high).abs() < 1e-6 {
                    *to += past;
                }
            }
        }
        for (k, x) in self.p.built_trusses().iter().enumerate() {
            for (bar, from, to) in &timbers {
                let at = |p: Vec2| Vec3::new(*x, p.x * 1000.0, self.axis + (p.y - self.s.high) * 1000.0);
                let (a, b) = (at(*from), at(*to));
                // The height of a piece of a truss is in the plane of the truss.
                let d = b - a;
                self.add(bar.part, bar.size, a, b, Vec3::new(0.0, -d.z, d.y), Some(k));
            }
        }
    }

    /// The purlins of the slopes and of the ridge, cut over each truss.
    fn purlins(&mut self) {
        let (p, size) = (self.p, self.p.section(FramePart::Purlin));
        let off = self.l.half + self.l.purlin / 2.0;
        let stops = p.trusses();
        let bays = |from: f64, to: f64| -> Vec<(f64, f64)> {
            let mut at: Vec<f64> = std::iter::once(from).chain(stops.iter().copied().filter(|x| *x > from + 50.0 && *x < to - 50.0)).collect();
            at.push(to);
            // Over the edge of the roof, a purlin goes on past the gable in one piece.
            at.retain(|x| {
                (from > -1.0 || x.abs() > 1.0) && (to < p.length_mm + 1.0 || (x - p.length_mm).abs() > 1.0 || p.valley == FrameValley::End)
            });
            at.windows(2).map(|w| (w[0], w[1])).collect()
        };
        let mono = p.model == FrameModel::Mono;
        let last = if mono { self.s.purlins + 1 } else { self.s.purlins };
        // A steel sheet that goes far past the posts needs a purlin at its edge.
        let edge = (p.model.steel() && p.overhang_mm > 300.0).then_some(size.b / 2.0 - p.overhang_mm + off * self.s.angle.sin());
        let places: Vec<f64> = edge.into_iter().chain((0..=last).map(|k| k as f64 / (self.s.purlins + 1) as f64 * self.run)).collect();
        for far in self.sides() {
            for u in &places {
                let u = *u;
                let up = if p.stands() { LEVEL } else { self.square(*far) };
                let low = self.on(*far, 0.0, u, off).z - self.l.purlin / 2.0;
                let ends = if p.hipped { (u, p.length_mm - u) } else { self.along(low) };
                for (a, b) in bays(ends.0, ends.1) {
                    self.add(FramePart::Purlin, size, self.on(*far, a, u, off), self.on(*far, b, u, off), up, None);
                }
            }
        }
        if !mono {
            // The ridge purlin stands upright under the rafters.
            let (tan, cos, y) = (self.s.angle.tan(), self.s.angle.cos(), p.span_mm / 2.0);
            let z = self.axis + self.run * tan + (self.l.half + self.l.purlin) / cos - size.b / 2.0 * tan - size.h / 2.0;
            let ends = if p.hipped { (self.hip(), p.length_mm - self.hip()) } else { self.along(z - size.h / 2.0) };
            for (a, b) in bays(ends.0, ends.1) {
                self.add(FramePart::Purlin, size, Vec3::new(a, y, z), Vec3::new(b, y, z), LEVEL, None);
            }
        }
    }

    /// The two ends of a hipped roof: their purlins, the half truss that carries them and the hips.
    fn hips(&mut self) {
        let (p, run, tan) = (self.p, self.run, self.s.angle.tan());
        let (span, purlin, hip) = (p.span_mm, p.section(FramePart::Purlin), p.section(FramePart::Hip));
        let off = self.l.half + self.l.purlin / 2.0;
        for last in [false, true] {
            for k in 0..=self.s.purlins {
                let u = k as f64 / (self.s.purlins + 1) as f64 * run;
                let up = if p.stands() { LEVEL } else { self.end_square(last) };
                for (from, to) in [(u, span / 2.0), (span / 2.0, span - u)] {
                    self.add(FramePart::Purlin, purlin, self.at_end(last, from, u, off), self.at_end(last, to, u, off), up, None);
                }
            }
            let end = |u: f64| if last { p.length_mm - u } else { u };
            // Half a truss carries the purlins of the end, up to the first whole one.
            let (a, b) = (Vec3::new(end(0.0), span / 2.0, self.axis), Vec3::new(end(run), span / 2.0, self.axis + run * tan));
            self.add(FramePart::Principal, p.section(FramePart::Principal), a, b, LEVEL, None);
            // A hip is less steep than the slopes it is between; its top stays under them, and the top of its square end under their edge.
            let steep = (tan / std::f64::consts::SQRT_2).atan();
            let lift = self.axis + (self.l.half + self.l.purlin) / self.s.angle.cos() - hip.h / 2.0 / steep.cos();
            let back = hip.h / 2.0 * steep.sin() / std::f64::consts::SQRT_2 + hip.b / 2.0 / std::f64::consts::SQRT_2;
            for far in [false, true] {
                let at = |u: f64| Vec3::new(end(u), if far { span - u } else { u }, lift + u * tan);
                self.add(FramePart::Hip, hip, at((back - p.overhang_mm).min(0.0)), at(run), LEVEL, None);
            }
        }
    }

    fn rafters(&mut self) {
        let (p, run, sin) = (self.p, self.run, self.s.angle.sin());
        let (long, span, size) = (p.length_mm, p.span_mm, p.section(FramePart::Rafter));
        let over = self.l.half + self.l.purlin + self.l.rafter / 2.0;
        // The end of the rafters, `overhang` in plan past the wall.
        let (eaves, ridge) = (over * sin - p.overhang_mm, over * sin);
        let n = (long / p.rafter_mm - 1e-6).ceil().max(1.0) as usize;
        let end = (size.b / 2.0).min(long / 2.0);
        let mut places: Vec<f64> = (0..=n).map(|i| (long * i as f64 / n as f64).clamp(end, long - end)).collect();
        // Those of the edges past the gables, the last one flush with the end of the purlins.
        let (from, to) = self.edges();
        for (wall, past, way) in [(0.0, -from, -1.0), (long, to - long, 1.0)] {
            let mut d = p.rafter_mm;
            while d < past - 150.0 {
                places.push(wall + way * d);
                d += p.rafter_mm;
            }
            if past > size.b {
                places.push(wall + way * (past - size.b / 2.0));
            }
        }
        for x in places {
            let u = if p.hipped { run.min(x).min(long - x) } else { run };
            if p.hipped && u < 150.0 {
                continue;
            }
            let end = if p.model == FrameModel::Mono { run + p.overhang_mm + ridge } else { u + ridge };
            for far in self.sides() {
                self.add(FramePart::Rafter, size, self.on(*far, x, eaves, over), self.on(*far, x, end, over), self.square(*far), None);
            }
        }
        self.valley_rafters(over, ridge);
        if p.hipped {
            let n = (span / p.rafter_mm).ceil().max(1.0) as usize;
            for i in 1..n {
                let y = span * i as f64 / n as f64;
                let u = y.min(span - y);
                for last in [false, true] {
                    let (a, b) = (self.at_end(last, y, eaves, over), self.at_end(last, y, u + ridge, over));
                    self.add(FramePart::Rafter, size, a, b, self.end_square(last), None);
                }
            }
        }
    }

    /// Where the roof runs onto the next one: its rafters, shorter and shorter, and a board along each valley, on the covering side of the next slope.
    fn valley_rafters(&mut self, over: f64, ridge: f64) {
        let p = self.p;
        if p.valley == FrameValley::None {
            return;
        }
        let (size, reach, run) = (p.section(FramePart::Rafter), p.valley_mm(), self.run);
        let x = |d: f64| if p.valley == FrameValley::Start { -d } else { p.length_mm + d };
        let rise = self.l.rafter / self.s.angle.cos() / self.s.angle.tan() + over * self.s.angle.sin();
        let mut d = p.rafter_mm;
        while d < reach {
            // Its foot is cut on the board, over the next slope.
            let from = d / reach * run + rise;
            if from < run - 150.0 {
                for far in [false, true] {
                    self.add(FramePart::Rafter, size, self.on(far, x(d), from, over), self.on(far, x(d), run + ridge, over), self.square(far), None);
                }
            }
            d += p.rafter_mm;
        }
        let slope = p.valley_pitch_deg.unwrap_or(p.pitch_deg).to_radians();
        let out = Vec3::new(if p.valley == FrameValley::Start { slope.sin() } else { -slope.sin() }, 0.0, slope.cos());
        let cover = p.cover_mm();
        for far in [false, true] {
            let at = |d: f64, u: f64| {
                Vec3::new(x(d), if far { p.span_mm - u } else { u }, cover + u * self.s.angle.tan()) + out * (Section::BOARD.h / 2.0)
            };
            self.add(FramePart::Valley, Section::BOARD, at(0.0, 0.0), at(reach, run), out, None);
        }
    }

    /// The edge of a roof of trussed rafters past its gables: a last pair of rafters, on laths that go back over the first two trusses.
    fn trussed_edges(&mut self) {
        let p = self.p;
        let (from, to) = self.edges();
        let (size, all) = (p.section(FramePart::Principal), p.trusses());
        let eaves = self.l.half * self.s.angle.sin() - p.overhang_mm;
        for (edge, inner) in [(from, all.get(1)), (to, all.iter().rev().nth(1))] {
            let Some(inner) = inner.filter(|_| (edge - edge.clamp(0.0, p.length_mm)).abs() > size.b) else { continue };
            let x = if edge < 0.0 { edge + size.b / 2.0 } else { edge - size.b / 2.0 };
            let n = (self.s.slant / 0.9).ceil().max(1.0) as usize;
            for far in [false, true] {
                self.add(FramePart::Principal, size, self.on(far, x, eaves, 0.0), self.on(far, x, self.run, 0.0), self.square(far), None);
                for k in 0..n {
                    let u = (k as f64 + 0.3) / n as f64 * self.run;
                    let lath = self.l.half - Section::LATH.b / 2.0;
                    // Flat, let into the top of the first truss.
                    let along = self.on(far, 0.0, u + 100.0, 0.0) - self.on(far, 0.0, u, 0.0);
                    self.add(FramePart::Brace, Section::LATH, self.on(far, x, u, lath), self.on(far, *inner, u, lath), along, None);
                }
            }
        }
    }

    /// What a steel frame has more: the posts of its trusses, the rods and the tubes.
    fn steel(&mut self) {
        use FramePart::{Brace, Post, Tie};
        let (p, run) = (self.p, self.run);
        let across = Vec3::new(0.0, 1.0, 0.0);
        let all = p.built_trusses();
        let bays: Vec<(f64, f64)> = all.windows(2).map(|w| (w[0], w[1])).collect();
        if p.model == FrameModel::SteelTruss {
            let top = p.elevation_mm - p.section(Tie).h / 2.0;
            for (k, x) in all.iter().enumerate() {
                for y in [0.0, p.span_mm] {
                    self.add(Post, p.section(Post), Vec3::new(*x, y, 0.0), Vec3::new(*x, y, top), across, Some(k));
                }
            }
            for (a, b) in &bays {
                for y in [p.span_mm / 3.0, p.span_mm * 2.0 / 3.0] {
                    self.add(Brace, Section::CHORD_TIE, Vec3::new(*a, y, p.elevation_mm), Vec3::new(*b, y, p.elevation_mm), LEVEL, None);
                }
            }
        }
        // In the middle of each bay, from purlin to purlin up to the ridge.
        let off = self.l.half + self.l.purlin / 2.0;
        let steps = self.s.purlins + 1;
        for (a, b) in &bays {
            for far in [false, true] {
                for k in 0..steps {
                    let at = |k: usize| self.on(far, (a + b) / 2.0, k as f64 / steps as f64 * run, off);
                    self.add(Brace, Section::SAG_ROD, at(k), at(k + 1), self.square(far), None);
                }
            }
        }
        let rod = p.section(Brace);
        for (a, b) in p.braced_bays() {
            for far in [false, true] {
                for (from, to) in [(0.0, run / 2.0), (run / 2.0, run)] {
                    for (u, v) in [(from, to), (to, from)] {
                        self.add(Brace, rod, self.on(far, a, u, 0.0), self.on(far, b, v, 0.0), self.square(far), None);
                    }
                }
                let y = if far { p.span_mm } else { 0.0 };
                for (x0, x1) in [(a, b), (b, a)] {
                    self.add(Brace, rod, Vec3::new(x0, y, 0.0), Vec3::new(x1, y, self.axis), across, None);
                }
            }
        }
        // The heads of the posts of trusses are far under the slopes: a tube ties them along the building.
        if p.model == FrameModel::SteelTruss {
            for (a, b) in &bays {
                for y in [0.0, p.span_mm] {
                    self.add(Brace, Section::CHORD_TIE, Vec3::new(*a, y, p.elevation_mm), Vec3::new(*b, y, p.elevation_mm), LEVEL, None);
                }
            }
        }
    }

    /// The braces from the top of each truss to the ridge.
    fn ridge_braces(&mut self) {
        let (p, hip) = (self.p, self.hip());
        let (reach, top, y) = (700.0, self.axis + self.run * self.s.angle.tan(), p.span_mm / 2.0);
        for (k, x) in p.built_trusses().iter().enumerate() {
            for way in [-1.0, 1.0] {
                let to = x + way * reach;
                if to > hip - 10.0 && to < p.length_mm - hip + 10.0 {
                    let (a, b) = (Vec3::new(*x, y, top - reach - 100.0), Vec3::new(to, y, top + self.l.half / self.s.angle.cos() - 20.0));
                    self.add(FramePart::Brace, Section::BRACE, a, b, Vec3::new(-way, 0.0, 1.0), Some(k));
                }
            }
        }
    }

    /// The laths that keep trussed rafters upright: under the slopes from the foot up to the ridge, along the building on the ties, and in a zigzag from
    /// truss to truss along the webs of the middle.
    fn laths(&mut self, t: &Truss) {
        let long = self.p.length_mm;
        let (under, reach, cos) = (-(self.l.half + 20.0), long.min(self.s.slant * 950.0), self.s.angle.cos());
        for far in [false, true] {
            for start in if long > 2.0 * reach { vec![0.0, long - reach] } else { vec![0.0] } {
                let (a, b) = (self.on(far, start, 100.0, under), self.on(far, start + reach, 100.0 + reach * cos * 0.98, under));
                self.add(FramePart::Brace, Section::LATH, a, b, self.square(far), None);
            }
        }
        if self.p.model != FrameModel::TrussedW {
            return;
        }
        let (flat, axis, span) = (Vec3::new(0.0, 1.0, 0.0), self.axis, self.s.span);
        for n in t.nodes.iter().filter(|n| n.y.abs() < 1e-6 && n.x > 0.1 && n.x < span - 0.1) {
            let at = |x: f64| Vec3::new(x, n.x * 1000.0, axis + 90.0);
            self.add(FramePart::Brace, Section::LATH, at(0.0), at(long), flat, None);
        }
        for web in t.bars.iter().rev().filter(|b| b.part == FramePart::Web).take(2) {
            let ends = [t.nodes[web.a], t.nodes[web.b]];
            let step = (ends[0].y.abs().max(ends[1].y.abs()) * 900.0).max(1200.0);
            let n = (long / step).round().max(1.0) as usize;
            let at = |i: usize| {
                let p = ends[i % 2];
                Vec3::new(long * i as f64 / n as f64, p.x * 1000.0, axis + p.y * 920.0 + 50.0)
            };
            for i in 0..n {
                self.add(FramePart::Brace, Section::LATH, at(i), at(i + 1), flat, None);
            }
        }
    }
}

impl FrameParams {
    /// Every piece of the frame.
    pub fn pieces(&self) -> Vec<FramePiece> {
        let t = truss(self);
        let mut yard = Yard::new(self);
        yard.trusses(&t);
        if self.model.steel() {
            yard.purlins();
            yard.steel();
        } else if self.model.trussed() {
            yard.laths(&t);
            yard.trussed_edges();
        } else {
            yard.purlins();
            if self.hipped {
                yard.hips();
            }
            yard.rafters();
        }
        if self.model == FrameModel::Traditional {
            yard.ridge_braces();
        }
        yard.out
    }

    /// The class of the timber or of the steel `part` is made of.
    pub fn class_of(&self, part: FramePart) -> &'static str {
        if self.model.steel() {
            "S235"
        } else if self.laminated(part) {
            "GL24h"
        } else {
            self.timber.id()
        }
    }

    /// Whether its purlins stand upright: those of steel are bolted square to the slope.
    fn stands(&self) -> bool {
        self.upright_purlins && !self.model.steel()
    }

    /// What the frame is made of, part by part, with the bolts of `study`.
    pub fn quantities(&self, study: Option<&FrameStudy>) -> Vec<FrameQuantity> {
        let mut list: Vec<FrameQuantity> = Vec::new();
        for p in self.pieces() {
            let long = p.length_mm() / 1000.0;
            let mass = p.size.mass(&self.strength(p.part)) * long;
            add_line(
                &mut list,
                FrameQuantity {
                    part: self.part_label(p.part).into(),
                    section: p.size.name(),
                    class: self.class_of(p.part).into(),
                    count: 1,
                    length_m: long,
                    // Steel is bought by its weight.
                    volume_m3: if p.size.is_steel() { 0.0 } else { p.size.b * p.size.h * 1e-6 * long },
                    mass_kg: mass,
                },
            );
        }
        for h in self.haunches() {
            let area = (h[1] - h[0]).cross(h[2] - h[0]).len() / 2.0 * 1e-6;
            let (section, class) = (format!("{:.0} mm", self.haunch_mm()), "S235".into());
            let mass_kg = area * self.haunch_mm() / 1000.0 * super::timber::STEEL.density;
            add_line(&mut list, FrameQuantity { part: "Haunch".into(), section, class, count: 1, mass_kg, ..FrameQuantity::default() });
        }
        for (d, n) in study.iter().flat_map(|s| &s.bolts) {
            let class = if self.model.steel() { "8.8" } else { "" }.to_string();
            add_line(&mut list, FrameQuantity { part: "Bolts".into(), section: format!("M{d}"), class, count: *n, ..FrameQuantity::default() });
        }
        list
    }
}

/// Adds `q` to the line of the same part, section and class, or as a line of its own.
pub(crate) fn add_line(list: &mut Vec<FrameQuantity>, q: FrameQuantity) {
    match list.iter_mut().find(|l| (&l.part, &l.section, &l.class) == (&q.part, &q.section, &q.class)) {
        Some(l) => {
            l.count += q.count;
            l.length_m += q.length_m;
            l.volume_m3 += q.volume_m3;
            l.mass_kg += q.mass_kg;
        }
        None => list.push(q),
    }
}
