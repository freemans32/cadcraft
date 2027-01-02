//! What runs through a building: ducts, pipes, trunking, cables, steel beams. A run is a section
//! carried along a path: its elbows, reducers and changes of level are bends of that path, where
//! the plan says they are.

use std::f64::consts::{FRAC_PI_2, TAU};

use cadcraft_doc::{
    CableParams, DuctElbow, DuctParams, DuctShape, Handle, InsulationSide, PipeMaterial, PipeParams, PipeService, RiserParams, RiserSize,
    StructParams, TrunkingParams,
};
use cadcraft_geom::{Vec2, Vec3};

use crate::turns::{Turn, tray_radius};
use crate::finish::of;
use crate::mounts::{Neck, Necks};
use crate::scene::{DEFAULT_ALTITUDE_MM, Ink, Scene};
use crate::trays::Mouth;

/// Sides of a round run.
const ROUND_SIDES: usize = 16;
/// How far an elbow turns between two rings.
const TURN_DEG: f64 = 9.0;
/// Lengths a round duct and a rectangular one are made of, and how far apart a pipe's colour rings are, mm.
const PIPE_RING_MM: f64 = 2000.0;
const SLEEVE_EVERY_MM: f64 = 3000.0;
const MAX_RINGS: usize = 200;
/// Between the tubes of a refrigerant link, mm, as the plan has it.
const PAIR_GAP_MM: f64 = 20.0;
/// What a cable looks like it is across, mm.
pub(crate) const CABLE_MM: f64 = 16.0;

/// A place on a run: a point of its axis, how its section is scaled there, how far it is moved across and up, and
/// how far along the run it goes for each unit across (0: cut square).
#[derive(Clone, Copy)]
pub(crate) struct Station {
    pub p: Vec3,
    pub wide: f64,
    pub tall: f64,
    pub across: f64,
    pub lift: f64,
    pub skew: f64,
    /// The same seen from the side: how far the section leans along the run for each unit of height.
    pub rake: f64,
}

impl Station {
    /// The section as it is, square to the run.
    pub(crate) fn at(p: Vec3) -> Self {
        Self { p, wide: 1.0, tall: 1.0, across: 0.0, lift: 0.0, skew: 0.0, rake: 0.0 }
    }
}

/// A section: its points across the run and up, about its axis.
pub(crate) type Section = Vec<(f64, f64)>;

pub(crate) fn round(r: f64) -> Section {
    (0..ROUND_SIDES).map(|k| (TAU * k as f64 / ROUND_SIDES as f64).sin_cos()).map(|(s, c)| (c * r, s * r)).collect()
}

/// The section of a riser's duct, drawing units.
fn section_of(size: RiserSize, mm: f64) -> Section {
    match size {
        RiserSize::Round { diameter_mm } => round(diameter_mm / 2.0 / mm),
        RiserSize::Rectangular { width_mm, height_mm } => oblong(width_mm / mm, height_mm / mm),
    }
}

pub(crate) fn oblong(w: f64, h: f64) -> Section {
    let (w, h) = (w / 2.0, h / 2.0);
    vec![(-w, -h), (w, -h), (w, h), (-w, h)]
}

/// A section past the straight part (of a reducer, of an end cut on the slant): its scale, how far it is moved across
/// and up, its slant, its place on the run, and whether that is the far end.
struct Cone {
    wide: f64,
    tall: f64,
    across: f64,
    up: f64,
    skew: f64,
    x: f64,
    at_end: bool,
}

/// What a pipe of service `s` shows, lagged (`coat`) or bare; a riser does not say its material.
pub(crate) fn pipe_finish(s: PipeService, material: Option<PipeMaterial>, coat: bool) -> &'static str {
    match s {
        s if s.is_gravity_drain() => "pvc",
        s if s.is_refrigerant() => {
            if coat {
                "ceramic"
            } else {
                "copper"
            }
        }
        _ if coat => "dark",
        // Stainless and zinc plated press tube.
        _ if material.is_some_and(|m| m.comes_in_bars()) => "galvanised",
        s if s.is_plumbing() || material == Some(PipeMaterial::Copper) => "copper",
        _ if material == Some(PipeMaterial::Multilayer) => "ceramic",
        _ => "steel",
    }
}

/// An end of a rectangular duct: where, and its width and height, mm.
pub(crate) type DuctEnd = (Vec2, f64, f64);

/// A run in its own frame, drawing units: from `a` along `dir`, `len` long, its straight part `span`.
struct Line<'a> {
    a: Vec2,
    dir: Vec2,
    len: f64,
    span: (f64, f64),
    elbow: Option<DuctElbow>,
    /// The height of its axis at a place along it, and where that bends.
    height: &'a dyn Fn(f64) -> f64,
    bends: Vec<f64>,
    /// From the straight part outwards.
    cones: Vec<Cone>,
}

impl Line<'_> {
    fn world(&self, p: Vec2, z: f64) -> Vec3 {
        (self.a + self.dir * p.x + self.dir.perp() * p.y).to3(z)
    }

    /// An end of the run turned into its riser, `radius` about the axis: the straight part is shortened to where the bend starts.
    /// Gives the riser's part, along the run: the bend and the upright, its section scaled `wide` × `tall`.
    fn turn(&mut self, t: &Turn, at_end: bool, radius: f64, (wide, tall): (f64, f64), unit: f64) -> Option<(Vec<Station>, Handle)> {
        const RINGS: usize = 6;
        let way = if at_end { 1.0 } else { -1.0 };
        let (x, side) = ((t.to - self.a).dot(self.dir), (t.to - self.a).dot(self.dir.perp()));
        if self.elbow.is_some_and(|e| e.at_end == at_end) {
            return None;
        }
        // A run too short for it bends tighter, and its cone at the other end is squeezed: the riser is never left out.
        let other = if at_end { self.span.0 } else { self.span.1 };
        let edge = self.cones.iter().filter(|c| c.at_end != at_end).map(|c| c.x).fold(other, |a, b| if at_end { a.min(b) } else { a.max(b) });
        let room = way * (x - edge);
        let radius = if way * (x - other) > radius { radius } else { (0.6 * radius).min(0.9 * room) };
        if radius <= 1e-9 {
            return None;
        }
        let foot = x - way * radius;
        if way * (foot - other) <= 0.0 {
            // A hair of it stays straight.
            let next = foot - way * (0.05 * radius).min(0.5 * (room - radius));
            if at_end { self.span.0 = next } else { self.span.1 = next }
        }
        if at_end {
            self.span.1 = foot;
            self.cones.retain(|c| !c.at_end);
        } else {
            self.span.0 = foot;
            self.cones.retain(|c| c.at_end);
        }
        let (z, up) = ((self.height)(foot), if t.up { 1.0 } else { -1.0 });
        let mut out: Vec<Station> = (0..=RINGS)
            .map(|k| k as f64 / RINGS as f64)
            .map(|s| {
                // A hair short of upright, so that its section does not turn about it.
                let (sin, cos) = (s * (FRAC_PI_2 - 0.02)).sin_cos();
                let p = self.world(Vec2::new(foot + way * radius * sin, side * s), z + up * radius * (1.0 - cos));
                Station { wide: 1.0 + (wide - 1.0) * s, tall: 1.0 + (tall - 1.0) * s, ..Station::at(p) }
            })
            .collect();
        let last = *out.last()?;
        let far = t.far_mm * unit;
        let far = if t.up { far.max(last.p.z) } else { far.min(last.p.z) };
        let end = Station { p: self.world(Vec2::new(x + way * radius * 0.001, side), far), ..last };
        out.push(end);
        if !at_end {
            out.reverse();
        }
        Some((out, t.riser))
    }

    fn on(&self, x: f64) -> Station {
        Station::at(self.world(Vec2::new(x, 0.0), (self.height)(x)))
    }

    /// From one end of the straight part down to the neck of a diffuser: an elbow, then straight down. `wide`: the neck's width for 1 of the duct's.
    fn down_to(&self, n: &Neck, at_end: bool, unit: f64, wide: f64) -> Vec<Station> {
        const RINGS: usize = 6;
        let (x, way) = if at_end { (self.span.1, 1.0) } else { (self.span.0, -1.0) };
        let (r, z, low) = (n.radius_mm * unit, (self.height)(x), n.low_mm * unit);
        let foot = x + way * r;
        // The duct may end a little beside the middle of the diffuser.
        let beside = n.at - (self.a + self.dir * foot);
        let at = |x: f64, z: f64, t: f64, k: f64| Station { wide: k, tall: k, ..Station::at((self.a + self.dir * x + beside * t).to3(z)) };
        let mut out: Vec<Station> = (1..=RINGS)
            .map(|k| k as f64 / RINGS as f64)
            .map(|t| (t, (t * FRAC_PI_2).sin_cos()))
            .map(|(t, (sin, cos))| at(x + way * r * sin, z - r * (1.0 - cos), t, 1.0 + (wide - 1.0) * (2.0 * t - 1.0).max(0.0)))
            .collect();
        let drop = z - r - low;
        if drop > unit {
            // A hair off the vertical, so that its section does not turn about it.
            out.push(at(foot + way * drop * 0.01, low, 1.0, wide));
        }
        out
    }

    /// The places a section is put at, from its start to its end; `mitred`: an elbow is a sharp corner.
    fn stations(&self, unit: f64, mitred: bool) -> Vec<Station> {
        let (x0, x1) = self.span;
        let mut out: Vec<Station> = vec![self.on(x0)];
        out.extend(self.bends.iter().filter(|x| **x > x0 + 1e-9 && **x < x1 - 1e-9).map(|x| self.on(*x)));
        if x1 > x0 + 1e-9 {
            out.push(self.on(x1));
        }
        for c in &self.cones {
            let s = Station { wide: c.wide, tall: c.tall, across: c.across, lift: c.up, skew: c.skew, ..self.on(c.x) };
            if c.at_end { out.push(s) } else { out.insert(0, s) }
        }
        if let Some(e) = self.elbow {
            let (phi, r) = (e.angle_deg.to_radians(), e.radius_mm * unit);
            let t = r * (phi.abs() / 2.0).tan();
            let side = phi.signum();
            let mut bend: Vec<Vec2> = if mitred {
                vec![Vec2::new(-phi.cos() * t, phi.sin() * t), Vec2::ZERO]
            } else {
                // About the centre, on the inside of the turn, from the tangent point on the run before it.
                let n = (e.angle_deg.abs() / TURN_DEG).ceil().clamp(1.0, 12.0) as usize;
                let from = -side * FRAC_PI_2 - phi;
                let arc = (0..n).map(|k| from + phi * k as f64 / n as f64).map(|v| Vec2::new(t + r * v.cos(), side * r + r * v.sin()));
                // Its end starts a hair before, on the other run's axis: cut square, as that run's own end is.
                let before = Vec2::new(-phi.cos(), phi.sin()) * (t + unit);
                std::iter::once(before).chain(arc).collect()
            };
            let z = (self.height)(if e.at_end { x1 } else { x0 });
            if e.at_end {
                // The same, turned half a turn about the run's middle.
                bend = bend.into_iter().rev().map(|p| Vec2::new(self.len - p.x, -p.y)).collect();
            }
            let ring = bend.into_iter().map(|p| Station::at(self.world(p, z)));
            if e.at_end {
                out.extend(ring);
            } else {
                out = ring.chain(out).collect();
            }
        }
        out.dedup_by(|a, b| (a.p - b.p).len() < 1e-9);
        out
    }
}

/// The bends at the two ends of a run, each with the riser it belongs to.
type Bends = [Option<(Vec<Station>, Handle)>; 2];

/// From the joint at each end of a run that rises or drops towards the level run it turns into there, mm; `None` where there is none.
pub(crate) type Stubs = [Option<Vec2>; 2];

/// The parts of a sloping run into the level runs it meets, level, from the ends of its straight part.
fn into_runs(path: &mut Vec<Station>, l: &Line, stubs: Stubs, mm: f64) {
    let beside = |x: f64, s: Vec2| {
        let p = l.on(x).p;
        Station::at(Vec3::new(p.x + s.x / mm, p.y + s.y / mm, p.z))
    };
    if let Some(s) = stubs[0] {
        path.insert(0, beside(l.span.0, s));
    }
    if let Some(s) = stubs[1] {
        path.push(beside(l.span.1, s));
    }
}

/// The corners of a path turned into curved elbows of `radius` about the axis, or tighter where a side is short; and where each elbow starts and ends, with
/// the way the path goes there.
fn rounded(path: &[Station], radius: f64) -> (Vec<Station>, Vec<(Vec3, Vec3)>) {
    let (mut out, mut joints) = (Vec::with_capacity(path.len()), Vec::new());
    let last = path.len().saturating_sub(1);
    for (i, s) in path.iter().enumerate() {
        let (Some(before), Some(after)) = (i.checked_sub(1).and_then(|k| path.get(k)), path.get(i + 1)) else {
            out.push(*s);
            continue;
        };
        let (a, b) = (s.p - before.p, after.p - s.p);
        let (d0, d1) = (a * (1.0 / a.len().max(1e-12)), b * (1.0 / b.len().max(1e-12)));
        let turn = d0.dot(d1).clamp(-1.0, 1.0).acos();
        // What bends gently is already a curve.
        if !(20.0_f64.to_radians()..=170.0_f64.to_radians()).contains(&turn) {
            out.push(*s);
            continue;
        }
        // A side between two corners is shared; of one that ends the path, a hair stays straight, so that its end is cut square.
        let room = |side: f64, shared: bool| side * if shared { 0.5 } else { 0.998 };
        let tangent = (radius * (turn / 2.0).tan()).min(room(a.len(), i > 1)).min(room(b.len(), i + 1 < last));
        let r = tangent / (turn / 2.0).tan();
        let centre = s.p + (d1 - d0).normalized() * (r / (turn / 2.0).cos());
        let (from, to) = (s.p - d0 * tangent - centre, s.p + d1 * tangent - centre);
        let n = (turn / 8.0_f64.to_radians()).ceil() as usize;
        out.extend((0..=n).map(|k| k as f64 / n as f64).map(|f| {
            let v = (from * ((1.0 - f) * turn).sin() + to * (f * turn).sin()) * (1.0 / turn.sin());
            Station { p: centre + v, ..*s }
        }));
        joints.extend([(centre + from, d0), (centre + to, d1)]);
    }
    out.dedup_by(|a, b| (a.p - b.p).len() < 1e-9);
    (out, joints)
}

/// The path of a run straight up or down between the heights `z` of its axis, drawing units, with its part into the run it meets at each end;
/// and where it stands in plan.
fn upright((a, b): (Vec2, Vec2), z: [f64; 2], stubs: Stubs, mm: f64) -> (Vec2, Vec<Station>) {
    let mid = (a + b) / 2.0;
    // A hair off the vertical, the way the run at its foot arrives, so that the section does not turn about it.
    let way = stubs[0].map(|s| s * -1.0).or(stubs[1]).unwrap_or(b - a).normalized();
    let hair = way * (0.01 / mm);
    let at = |p: Vec2, z: f64| Station::at(p.to3(z));
    let mut path = vec![at(mid - hair, z[0]), at(mid + hair, z[1])];
    if let Some(s) = stubs[0] {
        path.insert(0, at(mid - hair + s * (1.0 / mm), z[0]));
    }
    if let Some(s) = stubs[1] {
        path.push(at(mid + hair + s * (1.0 / mm), z[1]));
    }
    (mid, path)
}

/// The pipes a run is made of, their outer diameters, mm.
pub(crate) fn tubes(p: &PipeParams) -> Vec<f64> {
    match p.service {
        PipeService::RefrigerantPair => vec![p.dn_mm, p.gas_dn_mm],
        PipeService::RefrigerantTriple => vec![p.dn_mm, p.gas2_dn_mm, p.gas_dn_mm],
        _ => vec![p.outer_diameter_mm()],
    }
}

/// The ends of a duct cut on the slant, as the plan has them: `span` is left with what is whole.
fn slanted_ends(p: &DuctParams, span: &mut (f64, f64)) -> Vec<Cone> {
    let half = p.units.to_units(p.plan_width_mm()) / 2.0;
    let mut out = Vec::new();
    for at_end in [false, true] {
        let slope = p.cut_drawn_deg(at_end).to_radians().tan();
        if slope == 0.0 || p.cut_down[usize::from(at_end)] {
            continue;
        }
        let way = if at_end { -1.0 } else { 1.0 };
        let from = if at_end { &mut span.1 } else { &mut span.0 };
        let x = *from + way * half * slope.abs();
        *from += way * 2.0 * half * slope.abs();
        out.push(Cone { wide: 1.0, tall: 1.0, across: 0.0, up: 0.0, skew: way * slope, x, at_end });
    }
    out
}

/// The two sections of a reducer whose corners were moved by hand, `wide` being the run's width; `square`: as it is otherwise.
fn by_hand(p: &DuctParams, wide: f64, span: (f64, f64), square: &Cone) -> Option<Vec<Cone>> {
    p.reducer_shape?;
    let [near_l, near_r, far_l, far_r] = p.reducer_corners()?;
    let hair = p.units.to_units(1.0);
    let made = |l: Vec2, r: Vec2, tall: f64, up: f64| {
        let across = l.y - r.y;
        (across > hair).then(|| Cone {
            wide: across / wide,
            tall,
            across: (l.y + r.y) / 2.0,
            up,
            skew: (l.x - r.x) / across,
            x: (l.x + r.x) / 2.0,
            at_end: square.at_end,
        })
    };
    let mut far = made(far_l, far_r, 1.0, 0.0)?;
    // A hair off the straight part, which starts at its full width.
    far.x = if square.at_end { far.x.max(span.1 + hair) } else { far.x.min(span.0 - hair) };
    Some(vec![far, made(near_l, near_r, square.tall, square.up)?])
}

impl Scene {
    /// Carries `section` along `path`; `caps`: its ends closed.
    pub(crate) fn carry(&mut self, path: &[Station], section: &[(f64, f64)], caps: bool, ink: (Ink, Handle)) {
        self.carry_ends(path, section, [caps; 2], ink);
    }

    /// The same, saying which of its two ends is closed.
    fn carry_ends(&mut self, path: &[Station], section: &[(f64, f64)], caps: [bool; 2], (k, h): (Ink, Handle)) {
        if path.len() < 2 || section.len() < 3 {
            return;
        }
        let rgb = k.face();
        let toward = |i: usize| {
            let d = path[i + 1].p - path[i].p;
            d * (1.0 / d.len().max(1e-12))
        };
        let last = path.len() - 1;
        let rings: Vec<Vec<Vec3>> = (0..=last)
            .map(|i| {
                let (t0, t1) = (toward(i.max(1) - 1), toward(i.min(last - 1)));
                let mid = t0 + t1;
                let half = mid.len() / 2.0;
                let t = if half > 1e-6 { mid * (0.5 / half) } else { t0 };
                let flat = t.x.hypot(t.y);
                let side = if flat > 1e-9 { Vec3::new(-t.y / flat, t.x / flat, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
                let up = t.cross(side);
                // In a bend the section is cut on the slant: longer the way it turns.
                let turn = t1 - t0;
                let (way, more) = if turn.len() > 1e-9 { (turn * (1.0 / turn.len()), 1.0 / half.max(0.35) - 1.0) } else { (Vec3::ZERO, 0.0) };
                let s = path[i];
                section
                    .iter()
                    .map(|&(x, y)| {
                        let v = side * (x * s.wide + s.across) + up * (y * s.tall + s.lift);
                        s.p + v + way * (v.dot(way) * more) + t * (x * s.wide * s.skew + y * s.tall * s.rake)
                    })
                    .collect()
            })
            .collect();
        let n = section.len();
        for w in rings.windows(2) {
            for j in 0..n {
                let q = (j + 1) % n;
                self.quad([w[0][j], w[0][q], w[1][q], w[1][j]], rgb, h);
            }
        }
        for (r, _) in [&rings[0], &rings[last]].into_iter().zip(caps).filter(|c| c.1) {
            for j in 1..n - 1 {
                self.tri([r[0], r[j], r[j + 1]], rgb, h);
            }
        }
    }

    /// The cables or the bus of a riser: clipped on a ladder, against the longest side of the shaft.
    pub(crate) fn cable_ladder(&mut self, r: &RiserParams, world: &dyn Fn(Vec2) -> Vec2, z: (f64, f64), mm: f64, (k, h): (Ink, Handle)) {
        let u = |v: f64| v / mm;
        let ring: Vec<Vec2> = r.outline.iter().map(|p| world(*p)).collect();
        let middle = ring.iter().fold(Vec2::ZERO, |s, p| s + *p) / ring.len().max(1) as f64;
        let sides = (0..ring.len()).map(|j| (ring[j], ring[(j + 1) % ring.len()]));
        let Some((a, b)) = sides.max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1))).filter(|s| s.0.dist(s.1) > 1e-9) else { return };
        let (dir, lines) = ((b - a).normalized(), r.cable.lines.len().clamp(1, 12));
        let side = if dir.perp().dot(middle - a) < 0.0 { dir.perp() * -1.0 } else { dir.perp() };
        // A hand off the side of the shaft, no wider than it.
        let deep = (middle - a).dot(side).abs();
        let foot = (a + b) / 2.0 + side * u(80.0).min(deep);
        let half = u(60.0 * lines as f64 + 60.0).min(a.dist(b) * 0.9) / 2.0;
        let (low, top) = (u(z.0), u(z.1));
        let bar = |s: &mut Scene, (x0, x1): (f64, f64), (y0, y1): (f64, f64), z: (f64, f64)| {
            let ring = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| foot + dir * x + side * y);
            s.prism(&ring, &[], z.0, z.1, k, h);
        };
        self.brush = of("galvanised");
        let (rail, rung) = (u(4.0), u(300.0));
        for x in [-half, half - rail] {
            bar(self, (x, x + rail), (-u(30.0), u(30.0)), (low, top));
        }
        for j in 0..(((top - low) / rung) as usize).min(MAX_RINGS) {
            let z = low + rung * (j as f64 + 0.5);
            bar(self, (-half + rail, half - rail), (-u(12.0), 0.0), (z, z + u(25.0)));
        }
        let section = round(u(CABLE_MM / 2.0));
        for j in 0..lines {
            let x = -half + 2.0 * half * (j as f64 + 0.5) / lines as f64;
            self.upright(foot + dir * x + side * u(CABLE_MM / 2.0), (low, top), &section, "", (k, h));
        }
    }

    /// A ring round a run at `x`: `section` carried `wide` long.
    /// The mesh closing an opening cut on the slant, about `c`: its frame and its wires, the dark of the duct behind.
    /// `rake`: how far it leans along `dir` for each unit of height; `way`: which way along `dir` is out of the duct.
    fn mesh(&mut self, c: Vec3, dir: Vec2, (w, t, round_one): (f64, f64, bool), (rake, way): (f64, f64), mm: f64, ink: (Ink, Handle)) {
        const MESH_MM: f64 = 50.0;
        let u = |v: f64| v / mm;
        let (side, along) = (dir.perp().to3(0.0), dir.to3(0.0));
        let at = |x: f64, y: f64| c + side * x + Vec3::new(0.0, 0.0, y) + along * (y * rake);
        let edge = if round_one { round(w / 2.0) } else { oblong(w, t) };
        // The dark inside, set back a little.
        self.brush = of("dark");
        let back: Vec<Vec3> = edge.iter().map(|&(x, y)| at(x * 0.98, y * 0.98) - along * (way * u(60.0))).collect();
        for j in 1..back.len() - 1 {
            self.tri([back[0], back[j], back[j + 1]], ink.0.face(), ink.1);
        }
        self.brush = of("galvanised");
        for (a, b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
            self.bar(at(a.0, a.1), at(b.0, b.1), u(18.0), ink);
        }
        // Wires both ways, each as long as the opening is there.
        for (size, other, upright) in [(w, t, true), (t, w, false)] {
            let n = (size / u(MESH_MM)).ceil().clamp(1.0, 40.0) as usize;
            for k in 1..n {
                let v = size * (k as f64 / n as f64 - 0.5);
                let half = other / 2.0 * if round_one { (1.0 - (2.0 * v / size).powi(2)).max(0.0).sqrt() } else { 1.0 };
                let (a, b) = if upright { (at(v, -half), at(v, half)) } else { (at(-half, v), at(half, v)) };
                self.bar(a, b, u(5.0), ink);
            }
        }
    }

    fn band(&mut self, l: &Line, x: f64, wide: f64, section: &[(f64, f64)], ink: (Ink, Handle)) {
        self.carry(&[l.on(x - wide / 2.0), l.on(x + wide / 2.0)], section, true, ink);
    }

    pub(crate) fn duct(&mut self, p: &DuctParams, (a, b): (Vec2, Vec2), (joined, necks, turns, (stubs, trims)): (&[DuctEnd], Necks, [Option<Turn>; 2], (Stubs, [f64; 2])), mm: f64, ink: (Ink, Handle)) {
        let (len, u) = (a.dist(b), |v: f64| v / mm);
        let (w, t) = match p.shape {
            DuctShape::Round => (p.diameter_mm, p.diameter_mm),
            DuctShape::Rectangular => (p.width_mm, p.height_mm),
        };
        if !(len > 1e-9 && w > 0.0 && t > 0.0) {
            return;
        }
        let low = p.altitude_mm().unwrap_or(DEFAULT_ALTITUDE_MM);
        // A run that slopes does so between its elbows, which are level: a hair of it stays level too, so that it is mitred there.
        let (rise, hair) = (p.end_level_mm.map_or(0.0, |e| e - low), u(1.0));
        let slope = {
            let (x0, x1) = p.straight_range();
            (x0 + if stubs[0].is_some() { 0.0 } else { hair }, x1 - if stubs[1].is_some() { 0.0 } else { hair })
        };
        let fall = move |x: f64| rise * ((x - slope.0) / (slope.1 - slope.0).max(1e-9)).clamp(0.0, 1.0);
        // How far a rise of 45° has come at `x` when it starts at `from` and is `by` high.
        let ramp = |x: f64, from: f64, by: f64| ((x - u(from)) / u(by.abs()).max(1e-9)).clamp(0.0, 1.0) * by;
        let height = |x: f64| {
            let steps: f64 = p
                .steps
                .iter()
                .map(|s| if s.at_mm < len * mm / 2.0 { ramp(x, s.at_mm, s.shift_mm) - s.shift_mm } else { -ramp(x, s.at_mm, s.shift_mm) })
                .sum();
            let jogs: f64 = p
                .jogs
                .iter()
                .map(|j| {
                    let ([p0, _, p2, _], by) = (j.elbows_mm(), j.shift_mm);
                    (ramp(x, p0, by) - ramp(x, p2, by)) * if j.down { -1.0 } else { 1.0 }
                })
                .sum();
            u(low + t / 2.0 + fall(x) + steps + jogs)
        };
        let mut bends: Vec<f64> =
            p.jogs.iter().flat_map(|j| j.elbows_mm()).chain(p.steps.iter().flat_map(|s| [s.at_mm, s.at_mm + s.shift_mm.abs()])).map(u).collect();
        if rise != 0.0 {
            bends.extend([slope.0, slope.1]);
        }
        let mut span = p.straight_range();
        let mut cones = slanted_ends(p, &mut span);
        // Shortened where the elbow of a rising run starts.
        span.0 += u(trims[0]);
        span.1 -= u(trims[1]);
        let far = span.1;
        // An end cut downwards: the top goes to the end, the underside stops short of it, the sides slant between them.
        let mesh: [Option<f64>; 2] = [0, 1].map(|k| {
            p.mesh_end_mm(k == 1).map(u).filter(|_| necks[k].is_none() && turns[k].is_none())
        });
        let whole = span;
        span.0 += mesh[0].unwrap_or(0.0);
        span.1 -= mesh[1].unwrap_or(0.0);
        span.0 += necks[0].map_or(0.0, |n| u(n.radius_mm));
        span.1 -= necks[1].map_or(0.0, |n| u(n.radius_mm));
        if p.flexible {
            let n = ((span.1 - span.0) / u(45.0)).clamp(2.0, 160.0) as usize;
            bends.extend((1..n).map(|k| span.0 + (span.1 - span.0) * k as f64 / n as f64));
        }
        bends.sort_by(f64::total_cmp);
        if let Some(r) = p.reducer {
            let k = r.from_mm / w;
            let x = if r.at_end { len - u(p.trim_end_mm) } else { u(p.trim_start_mm) };
            // The plan keeps the other width; the other height is that of the duct it meets there.
            let at = if r.at_end { b } else { a };
            let met = |e: &&DuctEnd| (e.1 - r.from_mm).abs() < 1.0 && e.0.dist(at) <= u(r.across_mm.abs() + 5.0);
            let tall = r.from_size.map_or_else(
                || match p.shape {
                    DuctShape::Round => r.from_mm,
                    DuctShape::Rectangular => joined.iter().find(met).map_or(t, |e| e.2),
                },
                |s| s.height_mm(),
            );
            // The two undersides are level.
            let square = Cone { wide: k, tall: tall / t, across: u(r.across_mm), up: u(tall - t) / 2.0, skew: 0.0, x, at_end: r.at_end };
            cones.extend(by_hand(p, u(w), span, &square).unwrap_or_else(|| vec![square]));
        }
        let mut l = Line { a, dir: (b - a) / len, len, span, elbow: p.elbow, height: &height, bends, cones };
        // Into a riser, turned up or down on the radius of its own height, to the riser's section.
        let bent: Bends = [0, 1].map(|k| {
            let turn = turns[k].as_ref().filter(|_| necks[k].is_none())?;
            let to = match turn.size {
                Some(RiserSize::Round { diameter_mm }) if p.shape == DuctShape::Round => (diameter_mm / w, diameter_mm / t),
                Some(RiserSize::Rectangular { width_mm, height_mm }) if p.shape == DuctShape::Rectangular => (width_mm / w, height_mm / t),
                _ => (1.0, 1.0),
            };
            l.turn(turn, k == 1, u(t), to, 1.0 / mm)
        });
        let mut path = l.stations(1.0 / mm, false);
        // Over the neck, a little wider than it.
        let down = |n: Neck, at_end: bool| l.down_to(&n, at_end, 1.0 / mm, (n.wide_mm * 1.04 / w).clamp(0.5, 1.5));
        path.splice(0..0, necks[0].into_iter().flat_map(|n| down(n, false)).rev().collect::<Vec<_>>());
        path.extend(necks[1].into_iter().flat_map(|n| down(n, true)));
        into_runs(&mut path, &l, stubs, mm);
        let (mut path, elbows) = rounded(&path, u(t));
        let slanted = |x: f64, rake: f64| Station { rake, ..l.on(x) };
        if let Some(m) = mesh[0] {
            path.insert(0, slanted(whole.0 + m / 2.0, -m / u(t)));
        }
        if let Some(m) = mesh[1] {
            path.push(slanted(whole.1 - m / 2.0, m / u(t)));
        }
        if p.flexible {
            for s in path.iter_mut().step_by(2) {
                (s.wide, s.tall) = (s.wide * 0.92, s.tall * 0.92);
            }
        }
        // Outside, the insulation is what is seen: its foil.
        let coat = p.insulation.filter(|i| i.side == InsulationSide::Outside).map_or(0.0, |i| 2.0 * i.thickness_mm);
        self.brush = of(if p.flexible || coat > 0.0 { "foil" } else { "galvanised" });
        let made = |w: f64, t: f64| if p.shape == DuctShape::Round { round(u(w / 2.0)) } else { oblong(u(w), u(t)) };
        let caps = p.trim_start_mm <= 0.0 || p.trim_end_mm <= 0.0;
        self.centres.extend([l.on(0.0).p, l.on(len).p]);
        self.carry_ends(&path, &made(w + coat, t + coat), [caps && mesh[0].is_none(), caps && mesh[1].is_none()], ink);
        let foil = self.brush;
        for (k, m) in mesh.iter().enumerate() {
            let Some(m) = *m else { continue };
            let (x, way) = if k == 1 { (whole.1 - m / 2.0, 1.0) } else { (whole.0 + m / 2.0, -1.0) };
            self.mesh(l.on(x).p, l.dir, (u(w), u(t), p.shape == DuctShape::Round), (way * m / u(t), way), mm, ink);
        }
        self.brush = foil;
        for (bend, riser) in bent.iter().flatten() {
            self.carry(bend, &made(w + coat, t + coat), true, (ink.0, *riser));
        }
        // Lagging goes over the flanges of a rectangular duct: a bulge of foil shows where they are.
        let lagged = coat > 0.0 && p.shape == DuctShape::Rectangular;
        if p.flexible || (coat > 0.0 && !lagged) {
            return;
        }
        // Where its lengths meet.
        let (every, wide, over) = if p.shape == DuctShape::Round { (SLEEVE_EVERY_MM, 40.0, 10.0) } else { (p.piece_spacing_mm(), 40.0, 44.0) };
        let (wide, over) = if lagged { (90.0, coat + 20.0) } else { (wide, over) };
        let ring = made(w + over, t + over);
        let first = if p.shape == DuctShape::Round { u(every - p.piece_used_mm).max(0.0) } else { u(every) };
        // An elbow has its own joints at its two ends: none inside it.
        let bending = |x: f64| l.bends.iter().any(|b| (b - x).abs() < u(t));
        let joints = (0..MAX_RINGS)
            .map(|k| first + u(every) * k as f64)
            .map(|x| if p.piece_from_end { far - x } else { x })
            .filter(|x| (span.0 + u(wide)..span.1 - u(wide)).contains(x));
        let ends = [(p.trim_start_mm, span.0), (p.trim_end_mm, span.1)].into_iter().filter(|e| e.0 > 0.0).map(|e| e.1);
        self.brush = of(if lagged { "foil" } else { "steel" });
        for x in joints.chain(ends).filter(|x| !bending(*x)) {
            self.band(&l, x, u(wide), &ring, ink);
        }
        self.collars(&elbows, u(wide), &ring, ink);
    }

    /// A duct straight up or down (see `DuctParams::is_vertical`), upright in the middle of its short plan length, with a curved elbow into
    /// the run it meets at each end (`stubs`: from the joint towards that run, mm); an end with none is closed, at its level.
    pub(crate) fn vertical_duct(&mut self, p: &DuctParams, (a, b): (Vec2, Vec2), stubs: Stubs, mm: f64, ink: (Ink, Handle)) {
        let (len, u) = (a.dist(b), |v: f64| v / mm);
        let (w, t) = (p.plan_width_mm(), p.plan_depth_mm());
        let (Some(low), Some(high)) = (p.altitude_mm(), p.end_level_mm) else { return };
        if !(len > 1e-9 && w > 0.0 && t > 0.0) {
            return;
        }
        // A level run's axis is half its height over its level; a free end stops at its level.
        let z = [u(stubs[0].map_or(low, |_| low + t / 2.0)), u(high + stubs[1].map_or(0.0, |_| t / 2.0))];
        let (mid, path) = upright((a, b), z, stubs, mm);
        let (path, mut joints) = rounded(&path, u(t));
        let coat = p.insulation.filter(|i| i.side == InsulationSide::Outside).map_or(0.0, |i| 2.0 * i.thickness_mm);
        self.brush = of(if p.flexible || coat > 0.0 { "foil" } else { "galvanised" });
        let made = |w: f64, t: f64| if p.shape == DuctShape::Round { round(u(w / 2.0)) } else { oblong(u(w), u(t)) };
        self.centres.extend([mid.to3(z[0]), mid.to3(z[1])]);
        self.carry_ends(&path, &made(w + coat, t + coat), stubs.map(|s| s.is_none()), ink);
        // The joints: at the ends of the elbows, and where the lengths of the upright meet.
        let (every, over) = if p.shape == DuctShape::Round { (SLEEVE_EVERY_MM, 10.0) } else { (p.piece_spacing_mm(), 44.0) };
        let (foot, head) = (z[0] + u(t), z[1] - u(t));
        joints.extend((1..MAX_RINGS).map(|k| foot + u(every) * k as f64).take_while(|z| *z < head).map(|z| (mid.to3(z), Vec3::new(0.0, 0.0, 1.0))));
        if !p.flexible && coat <= 0.0 {
            self.collars(&joints, u(40.0), &made(w + over, t + over), ink);
        }
        self.brush = 0;
    }

    /// The flanges and sleeves between lengths and elbows: a band `wide` round the section at each place, across the way the duct goes there.
    fn collars(&mut self, joints: &[(Vec3, Vec3)], wide: f64, section: &[(f64, f64)], ink: (Ink, Handle)) {
        self.brush = of("steel");
        for &(at, along) in joints {
            let half = along * (wide / 2.0);
            self.carry(&[Station::at(at - half), Station::at(at + half)], section, true, ink);
        }
    }

    /// A pipe straight up or down, with a curved elbow into the run it meets at each end: its tubes side by side, across the way those runs go.
    pub(crate) fn vertical_pipe(&mut self, p: &PipeParams, (a, b): (Vec2, Vec2), stubs: Stubs, mm: f64, ink: (Ink, Handle)) {
        let u = |v: f64| v / mm;
        let (coat, whole) = (2.0 * p.insulation_mm, p.plan_width_mm());
        let tubes = tubes(p);
        let tallest = tubes.iter().fold(0.0_f64, |m, d| m.max(d + coat));
        let (Some(low), Some(high)) = (p.level_mm, p.end_level_mm) else { return };
        let z = [u(stubs[0].map_or(low, |_| low + tallest / 2.0)), u(high + stubs[1].map_or(0.0, |_| tallest / 2.0))];
        let (mid, path) = upright((a, b), z, stubs, mm);
        let (path, _) = rounded(&path, u((1.5 * tallest).max(40.0)));
        self.centres.extend([mid.to3(z[0]), mid.to3(z[1])]);
        self.brush = of(pipe_finish(p.service, Some(p.material), coat > 0.0));
        let mut y = -whole / 2.0;
        for d in tubes.iter().map(|d| d + coat).filter(|d| *d > 0.0) {
            let section = round(u(d / 2.0)).into_iter().map(|(x, z)| (x + u(y + d / 2.0), z)).collect::<Section>();
            self.carry(&path, &section, true, ink);
            y += d + PAIR_GAP_MM;
        }
        self.brush = 0;
    }

    /// A pipe; `rise`: how much higher a drain is at its two ends than where it lets out, mm; `down`: how much lower the
    /// next length lies at each end, mm.
    pub(crate) fn pipe(&mut self, p: &PipeParams, (a, b): (Vec2, Vec2), rise: (f64, f64), (down, turns, (stubs, trims)): ((f64, f64), [Option<Turn>; 2], (Stubs, [f64; 2])), mm: f64, ink: (Ink, Handle)) {
        let (len, u) = (a.dist(b), |v: f64| v / mm);
        let whole = p.plan_width_mm();
        if !(len > 1e-9 && whole > 0.0) {
            return;
        }
        let coat = 2.0 * p.insulation_mm;
        let tubes = tubes(p);
        let tallest = tubes.iter().fold(0.0_f64, |m, d| m.max(d + coat));
        let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
        // A rise of 45° takes as much length as height; a run too short for both of its ends stays level.
        let down = if u(down.0 + down.1) < len { down } else { (0.0, 0.0) };
        // Shortened where the elbow of a rising run starts.
        let mut span = p.straight_range();
        span.0 += u(trims[0]);
        span.1 -= u(trims[1]);
        // Its two heights when it slopes, else its level and the slope of a drain.
        let (ends, slope) = match p.end_level_mm {
            Some(e) if (e - low).abs() >= 1.0 => ((0.0, e - low), span),
            _ => (rise, (0.0, len)),
        };
        let height = |x: f64| {
            let dips = (down.0 - x * mm).max(0.0) + (down.1 - (len - x) * mm).max(0.0);
            u(low + tallest / 2.0 + ends.0 + (ends.1 - ends.0) * ((x - slope.0) / (slope.1 - slope.0).max(1e-9)).clamp(0.0, 1.0) - dips)
        };
        let mut bends: Vec<f64> = [(down.0, u(down.0)), (down.1, len - u(down.1))].into_iter().filter(|d| d.0 > 0.0).map(|d| d.1).collect();
        bends.sort_by(f64::total_cmp);
        let cone = p.reducer.map(|r| {
            let k = r.from_mm / whole;
            let x = if r.at_end { len - u(p.trim_end_mm) } else { u(p.trim_start_mm) };
            Cone { wide: k, tall: k, across: 0.0, up: u(tallest * (k - 1.0)) / 2.0, skew: 0.0, x, at_end: r.at_end }
        });
        let mut l = Line { a, dir: (b - a) / len, len, span, elbow: p.elbow, height: &height, bends, cones: cone.into_iter().collect() };
        let radius = u(1.5 * tallest).max(u(40.0));
        let bent: Bends = [0, 1].map(|k| l.turn(turns[k].as_ref()?, k == 1, radius, (1.0, 1.0), 1.0 / mm));
        let mut path = l.stations(1.0 / mm, false);
        into_runs(&mut path, &l, stubs, mm);
        if stubs.iter().any(Option::is_some) {
            path = rounded(&path, radius).0;
        }
        self.centres.extend([l.on(0.0).p, l.on(len).p]);
        let made = of(pipe_finish(p.service, Some(p.material), coat > 0.0));
        let mut y = -whole / 2.0;
        for d in tubes.iter().map(|d| d + coat).filter(|d| *d > 0.0) {
            let section = |r: f64| round(u(r)).into_iter().map(|(x, z)| (x + u(y + d / 2.0), z)).collect::<Section>();
            self.brush = made;
            self.carry(&path, &section(d / 2.0), true, ink);
            for (bend, riser) in bent.iter().flatten() {
                self.carry(bend, &section(d / 2.0), true, (ink.0, *riser));
            }
            // The rings in the colour of what it carries.
            self.brush = 0;
            let (x0, x1) = l.span;
            let n = ((x1 - x0) / u(PIPE_RING_MM)).ceil().clamp(1.0, MAX_RINGS as f64);
            if x1 - x0 > u(200.0) {
                for k in 0..n as usize {
                    self.band(&l, x0 + (x1 - x0) * (k as f64 + 0.5) / n, u(70.0), &section(d / 2.0 + 1.5), ink);
                }
            }
            y += d + PAIR_GAP_MM;
        }
    }

    /// A level length of trunking: its box, its lid, and the couplers between its lengths.
    pub(crate) fn trunking(&mut self, p: &TrunkingParams, (a, b): (Vec2, Vec2), (mouths, turns, (stubs, trims)): (&[Mouth], [Option<Turn>; 2], (Stubs, [f64; 2])), mm: f64, ink: (Ink, Handle)) {
        let (len, u) = (a.dist(b), |v: f64| v / mm);
        if !(len > 1e-9 && p.width_mm > 0.0 && p.height_mm > 0.0) {
            return;
        }
        // A tray is drawn from its bottom.
        let middle = if p.usage.is_tray() { 0.0 } else { p.height_mm / 2.0 };
        let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
        let rise = p.end_level_mm.map_or(0.0, |e| e - low);
        let mut span = p.straight_range();
        span.0 += u(trims[0]);
        span.1 -= u(trims[1]);
        let height = |x: f64| u(low + middle + rise * ((x - span.0) / (span.1 - span.0).max(1e-9)).clamp(0.0, 1.0));
        let mut l = Line { a, dir: (b - a) / len, len, span, elbow: p.elbow, height: &height, bends: Vec::new(), cones: Vec::new() };
        self.brush = of("ceramic");
        self.centres.extend([l.on(0.0).p, l.on(len).p]);
        // Into a riser, bent up or down to where its ladder goes on.
        let bent: Bends = [0, 1].map(|k| l.turn(turns[k].as_ref()?, k == 1, u(tray_radius(p.height_mm)), (1.0, 1.0), 1.0 / mm));
        let mut path = l.stations(1.0 / mm, true);
        into_runs(&mut path, &l, stubs, mm);
        if stubs.iter().any(Option::is_some) {
            path = rounded(&path, u(tray_radius(p.height_mm))).0;
        }
        for (bend, riser) in bent.iter().flatten() {
            let ink = (ink.0, *riser);
            if p.usage.is_tray() {
                self.tray(p, bend, ((bend[0].p, bend[bend.len() - 1].p), &[]), mm, ink);
            } else {
                self.carry(bend, &oblong(u(p.width_mm), u(p.height_mm)), true, ink);
            }
        }
        if p.usage.is_tray() {
            return self.tray(p, &path, ((l.on(l.span.0).p, l.on(l.span.1).p), mouths), mm, ink);
        }
        self.carry(&path, &oblong(u(p.width_mm), u(p.height_mm)), true, ink);
        let lid: Section = oblong(u(p.width_mm + 3.0), u(p.height_mm * 0.22)).into_iter().map(|(x, y)| (x, y + u(p.height_mm * 0.40))).collect();
        self.carry(&path, &lid, true, ink);
        for x in p.coupler_positions() {
            self.band(&l, x, u(50.0), &oblong(u(p.width_mm + 8.0), u(p.height_mm + 8.0)), ink);
        }
    }

    /// A cable, laid above the ceiling (or at `lay`: the ground outdoors, under a low roof), or in the trays it follows (`lying`: from, to, height in mm); at an end beside a device, it goes down to it.
    pub(crate) fn cable(
        &mut self,
        p: &CableParams,
        ends: (Vec2, Vec2),
        (drops, units, lying, lay): (&[(Vec2, Vec2, f64)], &[(Vec2, f64, Vec2, f64)], &[crate::trays::Lying], Option<f64>),
        mm: f64,
        ink: (Ink, Handle),
    ) {
        let u = |v: f64| v / mm;
        if p.length <= 0.0 || ends.0.dist(ends.1) <= 1e-9 {
            return;
        }
        self.brush = 0;
        let usual = lay.unwrap_or(u(DEFAULT_ALTITUDE_MM + 30.0));
        let at = |p: Vec3| Station::at(p);
        let section = round(u(CABLE_MM / 2.0)).into_iter().step_by(2).collect::<Section>();
        let (len, mut path, mut x) = (ends.0.dist(ends.1), Vec::new(), 0.0);
        for &(from, to, low, high) in lying {
            if from > x {
                path.extend([(x, usual), (from, usual)]);
            }
            path.extend([(from, u(low)), (to, u(high))]);
            x = to;
        }
        if x < len {
            path.extend([(x, usual), (len, usual)]);
        }
        let (first, last) = (path.first().map_or(usual, |s| s.1), path.last().map_or(usual, |s| s.1));
        let spot = |(x, z): (f64, f64)| ends.0.lerp(ends.1, x / len).to3(z);
        for w in path.windows(2).filter(|w| w[0] != w[1]) {
            self.carry(&[at(spot(w[0])), at(spot(w[1]))], &section, true, ink);
        }
        for (end, z) in [(ends.0, first), (ends.1, last)] {
            let near = drops.iter().map(|d| (d.0.dist(end), d)).filter(|d| d.0 <= u(250.0)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, (_, real, level))) = near {
                if real.dist(end) > u(5.0) {
                    self.carry(&[at(end.to3(z)), at(real.to3(z))], &section, true, ink);
                }
                if (u(*level) - z).abs() > u(20.0) {
                    self.carry(&[at(real.to3(z)), at(real.to3(u(*level)))], &section, true, ink);
                }
            } else if let Some(&(_, _, _, top)) = units.iter().find(|(c, turn, half, _)| {
                // Over a unit, or just beside it: down to its top.
                let from = end - *c;
                let (s, k) = turn.sin_cos();
                (from.x * k + from.y * s).abs() <= half.x + u(250.0) && (from.y * k - from.x * s).abs() <= half.y + u(250.0)
            }) && (u(top) < z - u(20.0) || lay.is_some() && u(top) > z + u(20.0))
            {
                self.carry(&[at(end.to3(z)), at(end.to3(u(top)))], &section, true, ink);
            }
        }
    }

    /// A square bar from `a` to `b`, its axis there.
    pub(crate) fn bar(&mut self, a: Vec3, b: Vec3, wide: f64, ink: (Ink, Handle)) {
        if (b - a).len() > 1e-9 {
            let at = |p: Vec3| Station::at(p);
            self.carry(&[at(a), at(b)], &oblong(wide, wide), true, ink);
        }
    }

    /// An upright run at `c`, from `z0` to `z1`.
    pub(crate) fn upright(&mut self, c: Vec2, (z0, z1): (f64, f64), section: &[(f64, f64)], finish: &str, ink: (Ink, Handle)) {
        self.brush = of(finish);
        let at = |z: f64| Station::at(c.to3(z));
        self.carry(&[at(z0), at(z1)], section, true, ink);
    }

    /// A riser's duct in its shaft.
    pub(crate) fn riser_duct(&mut self, c: Vec2, size: RiserSize, z: (f64, f64), mm: f64, ink: (Ink, Handle)) {
        self.upright(c, (z.0 / mm, z.1 / mm), &section_of(size, mm), "galvanised", ink);
    }

    /// The duct of a riser that goes through its floor: its `ends` sections, below and above the run it takes at `split`,
    /// with a taper between two of the same shape.
    pub(crate) fn riser_through(&mut self, c: Vec2, ends: (RiserSize, RiserSize), z: (f64, f64), split: (f64, f64), mm: f64, ink: (Ink, Handle)) {
        self.riser_duct(c, ends.0, (z.0, split.0), mm, ink);
        self.riser_duct(c, ends.1, (split.1, z.1), mm, ink);
        let taper = match ends {
            (RiserSize::Round { diameter_mm: a }, RiserSize::Round { diameter_mm: b }) => Some((b / a, b / a)),
            (RiserSize::Rectangular { width_mm: a, height_mm: h }, RiserSize::Rectangular { width_mm: b, height_mm: g }) => Some((b / a, g / h)),
            _ => None,
        };
        match taper {
            Some((wide, tall)) if split.1 > split.0 => {
                let at = |z: f64| Station::at(c.to3(z / mm));
                self.brush = of("galvanised");
                self.carry(&[at(split.0), Station { wide, tall, ..at(split.1) }], &section_of(ends.0, mm), false, ink);
            }
            // A round one on a square one: the lower carries on to the upper.
            _ => self.riser_duct(c, ends.0, split, mm, ink),
        }
    }

    /// A steel beam from `a` to `b`, its axis at `z`: its flanges and its web.
    pub(crate) fn steel_beam(&mut self, st: &StructParams, (a, b): (Vec2, Vec2), z: f64, mm: f64, ink: (Ink, Handle)) {
        let Some(s) = st.section().filter(|_| a.dist(b) > 1e-9) else { return };
        let at = |p: Vec2| Station::at(p.to3(z));
        let web = if s.family.is_channel() { (s.tw_mm - s.b_mm) / 2.0 } else { 0.0 };
        let half = (s.h_mm - s.tf_mm) / 2.0;
        for (w, t, x, y) in [(s.b_mm, s.tf_mm, 0.0, half), (s.b_mm, s.tf_mm, 0.0, -half), (s.tw_mm, s.h_mm - 2.0 * s.tf_mm, web, 0.0)] {
            let section: Section = oblong(w / mm, t / mm).into_iter().map(|(p, q)| (p + x / mm, q + y / mm)).collect();
            self.carry(&[at(a), at(b)], &section, true, ink);
        }
    }
}
