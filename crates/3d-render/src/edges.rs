//! What finishes the edges of a roof, from the pieces the drawing gives ([`RoofParams::works`], millimetres): gutters and downpipes, fascia
//! boards and soffits, each in its own colour. Also a soffit drawn by itself, under a porch or a balcony.

use cadcraft_color::Rgb;
use cadcraft_doc::{DownPipe, GutterRun, GutterShape, Handle, RoofParams, SoffitFinish, SoffitKind, SoffitVent, gutter_profile};
use cadcraft_geom::{Vec2, Vec3};

use crate::Scene;
use crate::scene::{Ink, darker};

/// Between two brackets of a gutter and two collars of a pipe, mm.
const BRACKET_MM: f64 = 500.0;
const COLLAR_MM: f64 = 2000.0;
const CAST_IRON: Rgb = Rgb(72, 72, 74);
const VENT: Rgb = Rgb(60, 62, 64);

/// A colour written `#rrggbb`; a light grey when it is not.
fn colour(text: &str) -> Rgb {
    let n = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0x00bb_bbbb);
    Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

impl Scene {
    /// The edges of roof `r`. `lift` is what the covering stands above the planes, drawing units.
    pub(crate) fn roof_edges(&mut self, r: &RoofParams, world: &dyn Fn(Vec2) -> Vec2, lift: f64, h: Handle) {
        let Some(trim) = &r.trim else { return };
        let works = r.works();
        let mm = r.units.mm_per_unit;
        // From millimetres at the origin of the roof's block.
        let at = |p: Vec3| {
            let q = world(Vec2::new(p.x / mm, p.y / mm));
            Vec3::new(q.x, q.y, p.z / mm)
        };
        self.brush = 0;
        if let Some(b) = &trim.boards {
            let rgb = colour(&b.colour);
            for board in &works.boards {
                let out = (board.out * board.thick_mm).to3(0.0);
                let mut inner = board.outline;
                // Up over the edge of the covering, which it hides.
                for p in inner.iter_mut().take(2) {
                    p.z += lift * mm;
                }
                let outer = inner.map(|p| p + out);
                self.solid_of(inner.map(at), outer.map(at), rgb, h);
            }
        }
        if let Some(f) = &trim.soffit {
            for piece in &works.soffits {
                let q = piece.outline.map(at);
                let along = piece.boards.x.abs() + piece.boards.y.abs() + piece.boards.z.abs() > 0.0
                    && piece.boards.dot((piece.outline[1] - piece.outline[0]).normalized()).abs() > 0.7;
                self.lining(q, along, &f.finish, mm, h);
            }
        }
        let Some(g) = &trim.gutters else { return };
        let rgb = colour(&g.colour);
        for run in &works.gutters {
            let profile = gutter_profile(g.shape, run.girth_mm);
            let up = if g.shape == GutterShape::OnSlope { lift * mm } else { 0.0 };
            self.gutter(run, &works.gutters, (&profile, up), &at, (rgb, h));
        }
        for pipe in &works.pipes {
            self.down_pipe(pipe, g.square_pipes, &at, rgb, h);
        }
    }

    /// Six faces between two quads, their edges drawn.
    pub(crate) fn solid_of(&mut self, a: [Vec3; 4], b: [Vec3; 4], rgb: Rgb, h: Handle) {
        let ink = Ink { rgb: darker(rgb), aci7: false };
        self.quad(a, rgb, h);
        self.quad(b, rgb, h);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.quad([a[i], a[j], b[j], b[i]], rgb, h);
            self.seg(a[i], a[j], ink, h);
            self.seg(b[i], b[j], ink, h);
            self.seg(a[i], b[i], ink, h);
        }
    }

    /// One stretch of gutter: its section drawn from end to end, mitred where it turns a corner and closed where it stops, and its brackets.
    fn gutter(&mut self, run: &GutterRun, all: &[GutterRun], (profile, up): (&[(f64, f64)], f64), at: &dyn Fn(Vec3) -> Vec3, (rgb, h): (Rgb, Handle)) {
        // How far a point `d` out of the board goes along the wall at an end: straight out, or along the mitre with the run it meets.
        let lean = |end: Vec3, joined: bool| {
            let next = all.iter().find(|o| joined && o.edge != run.edge && ((o.a - end).dot(o.a - end).sqrt() < 1.0 || (o.b - end).dot(o.b - end).sqrt() < 1.0));
            next.map_or(run.out, |o| (run.out + o.out) * (1.0 / (1.0 + run.out.dot(o.out)).max(0.1)))
        };
        let ends = [(run.a, lean(run.a, run.joined.0)), (run.b, lean(run.b, run.joined.1))];
        let point = |(end, lean): (Vec3, Vec2), (d, z): (f64, f64)| at(end + (lean * d).to3(z + up));
        let ink = Ink { rgb: darker(rgb), aci7: false };
        for pair in profile.windows(2) {
            let &[p, q] = pair else { continue };
            self.quad([point(ends[0], p), point(ends[1], p), point(ends[1], q), point(ends[0], q)], rgb, h);
        }
        if let (Some(&first), Some(&last)) = (profile.first(), profile.last()) {
            self.seg(point(ends[0], first), point(ends[1], first), ink, h);
            self.seg(point(ends[0], last), point(ends[1], last), ink, h);
            for (end, joined) in [(ends[0], run.joined.0), (ends[1], run.joined.1)] {
                for pair in profile.windows(2) {
                    let &[p, q] = pair else { continue };
                    self.seg(point(end, p), point(end, q), ink, h);
                    if !joined {
                        self.tri([point(end, first), point(end, p), point(end, q)], rgb, h);
                    }
                }
            }
        }
        let length = (run.b - run.a).dot(run.b - run.a).sqrt();
        let along = (run.b - run.a) * (1.0 / length.max(1.0));
        let count = (length / BRACKET_MM) as u32;
        for k in 0..count.min(400) {
            let from = run.a + along * (BRACKET_MM * (f64::from(k) + 0.5));
            for pair in profile.windows(2) {
                let &[p, q] = pair else { continue };
                // A strap just under the section.
                let on = |s: f64, (d, z): (f64, f64)| at(from + along * s + (run.out * d).to3(z + up - 3.0));
                self.quad([on(-12.0, p), on(12.0, p), on(12.0, q), on(-12.0, q)], darker(rgb), h);
            }
        }
    }

    /// A downpipe along its axis, round or square, with its collars and, at its foot, the length of cast iron that takes the knocks.
    fn down_pipe(&mut self, pipe: &DownPipe, square: bool, at: &dyn Fn(Vec3) -> Vec3, rgb: Rgb, h: Handle) {
        let sides = if square { 4 } else { 12 };
        let r = pipe.size_mm / 2.0 * if square { std::f64::consts::SQRT_2 } else { 1.0 };
        for pair in pipe.points.windows(2) {
            let &[a, b] = pair else { continue };
            self.tube((a, b), r, sides, at, rgb, h);
        }
        // The last stretch comes down the wall.
        let [.., top, foot] = pipe.points.as_slice() else { return };
        let (top, foot) = (*top, *foot);
        if pipe.shoe_mm > 0.0 {
            self.tube((foot, foot + Vec3::new(0.0, 0.0, pipe.shoe_mm)), r + 6.0, sides, at, CAST_IRON, h);
        }
        let mut z = foot.z + pipe.shoe_mm + 200.0;
        while z < top.z {
            let on = Vec3::new(foot.x, foot.y, z);
            self.tube((on, on + Vec3::new(0.0, 0.0, 30.0)), r + 5.0, sides, at, darker(rgb), h);
            z += COLLAR_MM;
        }
    }

    pub(crate) fn tube(&mut self, (a, b): (Vec3, Vec3), r: f64, sides: u32, at: &dyn Fn(Vec3) -> Vec3, rgb: Rgb, h: Handle) {
        let way = (b - a).normalized();
        let side = if way.z.abs() > 0.99 { Vec3::new(1.0, 0.0, 0.0) } else { way.cross(Vec3::new(0.0, 0.0, 1.0)).normalized() };
        let other = way.cross(side);
        let ring = |c: Vec3, k: u32| {
            let t = std::f64::consts::TAU * (f64::from(k) + 0.5) / f64::from(sides);
            at(c + side * (r * t.cos()) + other * (r * t.sin()))
        };
        let ink = Ink { rgb: darker(rgb), aci7: false };
        for k in 0..sides {
            self.quad([ring(a, k), ring(a, k + 1), ring(b, k + 1), ring(b, k)], rgb, h);
            self.seg(ring(b, k), ring(b, k + 1), ink, h);
            if sides == 4 {
                self.seg(ring(a, k), ring(b, k), ink, h);
            }
        }
    }

    /// The underside of a soffit: `q` goes along the wall from 0 to 1 and across the overhang from 0 to 3. Boards show their joints, `along`
    /// the wall or across it; a vented one has its slot or its holes in the middle.
    fn lining(&mut self, q: [Vec3; 4], along: bool, f: &SoffitFinish, mm: f64, h: Handle) {
        self.brush = 0;
        let rgb = colour(&f.colour);
        let ink = Ink { rgb: darker(rgb), aci7: false };
        self.quad(q, rgb, h);
        for i in 0..4 {
            self.seg(q[i], q[(i + 1) % 4], ink, h);
        }
        let between = |a: Vec3, b: Vec3, t: f64| a + (b - a) * t;
        let [a, b, c, d] = q;
        if matches!(f.kind, SoffitKind::Pvc | SoffitKind::Wood | SoffitKind::Aluminium) {
            let wide = if along { (d - a).dot(d - a).sqrt() } else { (b - a).dot(b - a).sqrt() };
            let count = (wide * mm / f.board_mm.max(20.0)).ceil().clamp(1.0, 500.0) as u32;
            for k in 1..count {
                let t = f64::from(k) / f64::from(count);
                let (from, to) = if along { (between(a, d, t), between(b, c, t)) } else { (between(a, b, t), between(d, c, t)) };
                self.seg(from, to, ink, h);
            }
        }
        if f.vent == SoffitVent::None {
            return;
        }
        // Just under the face, half way across the overhang.
        let under = Vec3::new(0.0, 0.0, -2.0 / mm);
        let half = 40.0 / ((d - a).dot(d - a).sqrt() * mm).max(100.0);
        let pieces = if f.vent == SoffitVent::Perforated { ((b - a).dot(b - a).sqrt() * mm / 60.0).clamp(1.0, 600.0) as u32 } else { 1 };
        for k in 0..pieces {
            let (from, to) = (f64::from(k) / f64::from(pieces), (f64::from(k) + if pieces > 1 { 0.5 } else { 1.0 }) / f64::from(pieces));
            let on = |s: f64, t: f64| between(between(a, b, s), between(d, c, s), t) + under;
            self.quad([on(from, 0.5 - half), on(to, 0.5 - half), on(to, 0.5 + half), on(from, 0.5 + half)], VENT, h);
        }
    }

    /// A soffit drawn by itself, `outline` in the world at height `z`, its boards along `angle`.
    pub(crate) fn soffit_boards(&mut self, outline: &[Vec2], (z, angle_deg, board): (f64, f64, f64), rgb: Rgb, h: Handle) {
        let ink = Ink { rgb: darker(rgb), aci7: false };
        let across = Vec2::from_angle(angle_deg.to_radians()).perp();
        let at = |p: &Vec2| p.dot(across);
        let (lo, hi) = outline.iter().map(at).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let count = ((hi - lo) / board.max(1e-9)).clamp(0.0, 500.0) as u32;
        for k in 1..=count {
            let level = lo + board * f64::from(k);
            let mut cuts: Vec<Vec2> = outline
                .iter()
                .zip(outline.iter().cycle().skip(1))
                .filter(|(a, b)| (at(a) > level) != (at(b) > level))
                .map(|(a, b)| a.lerp(*b, (level - at(a)) / (at(b) - at(a))))
                .collect();
            let along = across.perp();
            cuts.sort_by(|a, b| a.dot(along).total_cmp(&b.dot(along)));
            for pair in cuts.as_chunks::<2>().0 {
                self.seg(pair[0].to3(z), pair[1].to3(z), ink, h);
            }
        }
    }
}
