//! The study of a frame: its trusses as bars that bend, its purlins and rafters as beams, each load that can come together, and the smallest usual sections
//! that hold.

use std::collections::BTreeMap;

use cadcraft_geom::Vec2;

use super::loads::{Snow, Wind};
use super::solver::{Beam, Case, Solved, solve};
use super::timber::{self, Effort, Notch, Strength, Timber, Used, strength, used};
use super::{FrameModel, FrameParams, FramePart};
use crate::Result;

/// What a part uses of its strength at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameCheck {
    pub part: FramePart,
    /// 1: all of it.
    pub rate: f64,
    /// What stops it first, and the load it happens under.
    pub by: &'static str,
    pub when: &'static str,
}

/// What a truss does at its bearings, kN.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameBearing {
    /// Down on the wall and sideways, without any safety factor.
    pub down: f64,
    pub side: f64,
    /// With the safety factors: down, pulled up by the wind, and sideways while it pulls.
    pub down_safe: f64,
    pub up_safe: f64,
    pub side_safe: f64,
}

/// The study of a frame.
#[derive(Clone, Debug, Default)]
pub struct FrameStudy {
    pub checks: Vec<FrameCheck>,
    pub snow: Snow,
    pub wind: Wind,
    /// What the slope carries at all times without the ceiling, kN/m² of slope.
    pub dead: f64,
    /// How far a truss bends in the end, mm, and how much of what is allowed.
    pub bend_mm: f64,
    pub bend_rate: f64,
    pub bearing: FrameBearing,
    /// The push along the ridge of the wind and of an earthquake, kN, with their safety factors.
    pub along_wind: f64,
    pub along_quake: f64,
    pub joints: Vec<super::FrameJoint>,
    /// The bolts by diameter, mm.
    pub bolts: BTreeMap<u32, usize>,
    /// What to know before trusting it.
    pub warnings: Vec<&'static str>,
    pub(super) forces: BTreeMap<&'static str, Forces>,
    pub(super) foot: Option<Notch>,
    pub(super) strut: Option<Notch>,
    pub(super) stud: Option<f64>,
    pub(super) hip_end: Option<f64>,
    /// The hardest wind on a rafter and on a purlin, kN/m².
    pub(super) rafter_pull: f64,
    pub(super) purlin_pull: f64,
}

/// The hardest forces along the bars of a part, kN: pulled, pressed, and pressed divided by what the time leaves of the strength.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Forces {
    pub pull: f64,
    pub press: f64,
    pub press_lasting: f64,
}

impl FrameStudy {
    /// Whether everything holds.
    pub fn holds(&self) -> bool {
        self.worst() <= 1.0 && self.joints.iter().all(|j| j.ok)
    }

    /// The most any part uses of its strength.
    pub fn worst(&self) -> f64 {
        self.checks.iter().map(|c| c.rate).fold(self.bend_rate, f64::max)
    }

    pub fn check(&self, part: FramePart) -> Option<&FrameCheck> {
        self.checks.iter().find(|c| c.part == part)
    }

    pub(super) fn force(&self, part: FramePart) -> Forces {
        self.forces.get(part.id()).copied().unwrap_or_default()
    }

    fn put(&mut self, part: FramePart, u: Used, when: &'static str) {
        match self.checks.iter_mut().find(|c| c.part == part) {
            Some(c) if u.rate > c.rate => (c.rate, c.by, c.when) = (u.rate, u.by, when),
            Some(_) => {}
            None => self.checks.push(FrameCheck { part, rate: u.rate, by: u.by, when }),
        }
    }
}

/// The sizes the study goes by, in metres and radians.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub span: f64,
    pub length: f64,
    /// A slope: across in plan, up, along itself, and its angle.
    pub run: f64,
    pub rise: f64,
    pub slant: f64,
    pub angle: f64,
    /// The widest gap between two trusses, and the step of the purlins along the slope.
    pub gap: f64,
    pub step: f64,
    pub purlins: usize,
}

impl Shape {
    pub fn of(p: &FrameParams) -> Shape {
        let (span, angle) = (p.span_mm / 1000.0, p.pitch_deg.to_radians());
        let run = if p.model == FrameModel::Mono { span } else { span / 2.0 };
        let slant = run / angle.cos();
        let purlins = if p.model.trussed() { 0 } else { p.purlins as usize };
        Shape {
            span,
            length: p.length_mm / 1000.0,
            run,
            rise: run * angle.tan(),
            slant,
            angle,
            gap: p.gaps_m().into_iter().fold(0.0, f64::max),
            step: slant / (purlins + 1) as f64,
            purlins,
        }
    }
}

/// A bar of a truss.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    pub a: usize,
    pub b: usize,
    pub part: FramePart,
    pub size: Timber,
    /// The bars of one piece of timber share this number.
    pub piece: usize,
    hinge: (bool, bool),
    cuts: usize,
    /// Its length; the free lengths sideways, and of its upper and lower edges, m.
    long: f64,
    sideways: f64,
    upper: f64,
    lower: f64,
    /// 1 when it runs to the right, -1 to the left, 0 upright.
    way: f64,
    /// The slope it carries, and whether it carries the ceiling, the floor or the ceiling of a loft.
    slope: Option<usize>,
    ceiling: bool,
    floor: bool,
    loft: bool,
}

/// A truss: its nodes across the span and up from its bearings, m.
#[derive(Clone, Debug, Default)]
pub(super) struct Truss {
    pub nodes: Vec<Vec2>,
    pub bars: Vec<Bar>,
    bearings: Vec<(usize, bool)>,
    /// The nodes with a purlin: which, on which slope, for how much of a step.
    purlins: Vec<(usize, usize, f64)>,
}

/// How a bar is put in, past its ends and its part.
#[derive(Clone, Copy, Default)]
struct Put {
    /// How far it is held sideways, m; its own length when not given.
    sideways: Option<f64>,
    lower: Option<f64>,
    cuts: usize,
    slope: Option<usize>,
    ceiling: bool,
    floor: bool,
    loft: bool,
}

struct Builder<'a> {
    p: &'a FrameParams,
    t: Truss,
    pieces: usize,
}

impl Builder<'_> {
    fn node(&mut self, x: f64, z: f64) -> usize {
        let at = Vec2::new(x, z);
        self.t.nodes.iter().position(|n| n.dist(at) < 0.02).unwrap_or_else(|| {
            self.t.nodes.push(at);
            self.t.nodes.len() - 1
        })
    }

    /// One piece of timber through these nodes, hinged at its two ends.
    fn chain(&mut self, nodes: &[usize], part: FramePart, put: Put) {
        let last = nodes.len().saturating_sub(2);
        for (i, w) in nodes.windows(2).enumerate() {
            self.bar((w[0], w[1]), part, (i == 0, i == last), put);
        }
        self.pieces += 1;
    }

    fn bar(&mut self, (a, b): (usize, usize), part: FramePart, hinge: (bool, bool), put: Put) {
        let d = self.t.nodes[b] - self.t.nodes[a];
        let long = d.len();
        let way = if d.x.abs() < 1e-9 { 0.0 } else { d.x.signum() };
        let sideways = put.sideways.unwrap_or(long);
        let rafter = part == FramePart::Principal;
        let slant = Shape::of(self.p).slant;
        let mut upper = if rafter { sideways } else { long };
        let mut lower = put.lower.unwrap_or(if rafter && !self.p.model.trussed() { slant / 2.0 } else { long });
        if way == 0.0 {
            (upper, lower) = (sideways, sideways);
        }
        self.t.bars.push(Bar {
            a,
            b,
            part,
            size: self.p.section(part),
            piece: self.pieces,
            hinge,
            cuts: put.cuts.max(1),
            long,
            sideways,
            upper,
            lower,
            way,
            slope: put.slope,
            ceiling: put.ceiling,
            floor: put.floor,
            loft: put.loft,
        });
    }

    fn single(&mut self, a: usize, b: usize, part: FramePart, put: Put) {
        self.chain(&[a, b], part, put);
    }

    /// The nodes of the two slopes from the wall to the ridge: at the purlins, and at the `more` shares of the run.
    fn slopes(&mut self, s: &Shape, more: &[f64]) -> [Vec<usize>; 2] {
        let mut at: Vec<f64> = (0..=s.purlins + 1).map(|k| k as f64 / (s.purlins + 1) as f64).chain(more.iter().copied()).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() <= 0.004);
        [false, true].map(|far| {
            let mut nodes: Vec<usize> = at
                .iter()
                .map(|t| {
                    let x = t * s.run;
                    self.node(if far { s.span - x } else { x }, t * s.rise)
                })
                .collect();
            // On a small frame, two of them may be the same node.
            nodes.dedup();
            nodes
        })
    }

    fn mark_purlins(&mut self, s: &Shape) {
        for side in [0, 1] {
            for k in 1..=s.purlins {
                let t = k as f64 / (s.purlins + 1) as f64;
                let x = t * s.run;
                let n = self.node(if side == 1 { s.span - x } else { x }, t * s.rise);
                self.t.purlins.push((n, side, 1.0));
            }
        }
        let top = self.node(s.span / 2.0, s.rise);
        self.t.purlins.extend([(top, 0, 0.5), (top, 1, 0.5)]);
    }
}

/// The truss of these parameters, with the sections they have.
pub(super) fn truss(p: &FrameParams) -> Truss {
    use FramePart::*;
    let s = Shape::of(p);
    let (span, tan) = (s.span, s.angle.tan());
    let mut b = Builder { p, t: Truss::default(), pieces: 0 };
    let held = Put { sideways: Some(s.step), ..Put::default() };
    let on_slope = |k: usize| Put { sideways: Some(0.6), slope: Some(k), cuts: 6, ..Put::default() };
    match p.model {
        FrameModel::Traditional => {
            let [l, r] = b.slopes(&s, &[]);
            let k = ((s.purlins as f64 + 1.0) / 2.0).round().max(1.0).min(s.purlins as f64);
            let x = k / (s.purlins + 1) as f64 * s.run;
            b.mark_purlins(&s);
            let (low, mid) = (b.node(span / 2.0, 0.0), b.node(span / 2.0, (s.rise * 0.18).min(0.35)));
            b.chain(&l, Principal, held);
            b.chain(&r, Principal, held);
            b.chain(&[l[0], low, r[0]], Tie, Put { sideways: Some(span / 2.0), ceiling: true, cuts: 6, ..Put::default() });
            let top = b.node(span / 2.0, s.rise);
            b.chain(&[low, mid, top], KingPost, Put::default());
            if s.purlins > 0 {
                for at in [x, span - x] {
                    let n = b.node(at, x * tan);
                    b.single(mid, n, Strut, Put::default());
                }
            }
            b.t.bearings = vec![(l[0], true), (r[0], false)];
        }
        FrameModel::Collar => {
            let high = (p.loft_height_mm / 1000.0).min(s.rise * 0.72);
            let (xc, xj) = (high / tan, (high / tan * 0.6).min(1.0 / tan));
            let [l, r] = b.slopes(&s, &[xc / s.run, xj / s.run]);
            b.mark_purlins(&s);
            b.chain(&l, Principal, held);
            b.chain(&r, Principal, held);
            let (c, d) = (b.node(xc, high), b.node(span - xc, high));
            b.single(c, d, Collar, Put { sideways: Some((span - 2.0 * xc) / 2.0), ceiling: true, cuts: 6, ..Put::default() });
            b.t.bearings = vec![(l[0], true), (r[0], true)];
            for x in [xj, span - xj] {
                let (foot, head) = (b.node(x, 0.0), b.node(x, xj * tan));
                b.single(foot, head, Stud, Put::default());
                b.t.bearings.push((foot, true));
            }
        }
        FrameModel::TrussedW => {
            let wide = span > 10.0;
            let (up, down): (&[f64], &[f64]) = if wide { (&[1.0 / 3.0, 2.0 / 3.0], &[0.23, 0.41]) } else { (&[0.5], &[1.0 / 3.0]) };
            let [l, r] = b.slopes(&s, up);
            let top = b.node(span / 2.0, s.rise);
            let low: Vec<usize> = down.iter().map(|t| b.node(t * span, 0.0)).collect();
            let far: Vec<usize> = down.iter().map(|t| b.node(span - t * span, 0.0)).collect();
            b.chain(&l, Principal, on_slope(0));
            b.chain(&r, Principal, on_slope(1));
            let tie: Vec<usize> = [l[0]].into_iter().chain(low.iter().copied()).chain(far.iter().rev().copied()).chain([r[0]]).collect();
            // Without a ceiling, only the braces along the building keep the tie from going sideways.
            let edge = p.ceiling.then_some(0.6);
            b.chain(&tie, Tie, Put { sideways: edge, lower: edge, ceiling: true, cuts: 6, ..Put::default() });
            let mut web = |a: usize, c: usize| {
                let w = b.t.nodes[a].dist(b.t.nodes[c]);
                b.single(a, c, Web, Put { sideways: Some(if w > 1.8 { w / 2.0 } else { w }), ..Put::default() });
            };
            for (i, _) in up.iter().enumerate() {
                for (slope, tie) in [(&l, &low), (&r, &far)] {
                    web(slope[i + 1], tie[i]);
                    if i > 0 {
                        web(slope[i + 1], tie[i - 1]);
                    }
                }
            }
            for tie in [&low, &far] {
                web(top, tie[tie.len() - 1]);
            }
            b.t.bearings = vec![(l[0], true), (r[0], false)];
        }
        FrameModel::TrussedLoft => {
            let room = (p.loft_width_mm / 1000.0).min(span * 0.7);
            let x = (span - room) / 2.0;
            let high = (p.loft_height_mm / 1000.0).min(s.rise * 0.85);
            let xc = high / tan;
            let [l, r] = b.slopes(&s, &[x / s.run, xc / s.run]);
            b.chain(&l, Principal, on_slope(0));
            b.chain(&r, Principal, on_slope(1));
            let (f, g) = (b.node(x, 0.0), b.node(span - x, 0.0));
            let plain = Put { sideways: Some(0.6), cuts: 3, ..Put::default() };
            b.bar((l[0], f), Tie, (true, false), plain);
            b.bar((f, g), Tie, (false, false), Put { floor: true, cuts: 6, ..plain });
            b.bar((g, r[0]), Tie, (false, true), plain);
            b.pieces += 1;
            if xc < span / 2.0 - 0.2 {
                let (c, d) = (b.node(xc, high), b.node(span - xc, high));
                b.single(c, d, Collar, Put { loft: true, cuts: 6, ..plain });
            }
            for (foot, at) in [(f, x), (g, span - x)] {
                let head = b.node(at, x * tan);
                b.single(foot, head, Web, Put { sideways: Some(0.9), ..Put::default() });
            }
            b.t.bearings = vec![(l[0], true), (r[0], false)];
        }
        FrameModel::Mono => {
            let line: Vec<usize> = (0..=s.purlins + 1)
                .map(|k| {
                    let t = k as f64 / (s.purlins + 1) as f64;
                    b.node(t * span, t * s.rise)
                })
                .collect();
            b.t.purlins = line[1..=s.purlins].iter().map(|n| (*n, 0, 1.0)).collect();
            b.chain(&line, Principal, Put { cuts: 2, ..held });
            b.t.bearings = vec![(line[0], true), (line[line.len() - 1], false)];
        }
    }
    b.t
}

pub(super) const WEIGHT: &str = "weight";
const SNOW: &str = "snow";
const RARE_SNOW: &str = "exceptional snow";
const SNOW_WIND: &str = "snow and wind";
const WIND: &str = "wind";
const LIFT: &str = "roof lifted by the wind";
const CARE: &str = "someone on the roof";
const USE: &str = "floor of the loft";
const USE_SNOW: &str = "floor of the loft and snow";
const FIRE: &str = "fire";
const MOST: &str = "the most loaded";

/// The loads of a beam on two bearings, kN/m.
struct Line {
    long: f64,
    /// What it always carries, the part of it that cannot be taken off, the snow and the exceptional one, the wind that presses and that pulls.
    dead: f64,
    sure: f64,
    snow: f64,
    rare: f64,
    push: f64,
    pull: f64,
    /// How much of its own weight bends it upright.
    tilt: f64,
    /// How much of the wind bends it sideways: an upright purlin on a slope.
    aside: f64,
    /// How far its lower edge is free, m.
    free: f64,
    rafter: bool,
}

/// What unit loads the trusses are solved for: what always stays, snow on each slope, the floor, 1 kN/m² of wind on each slope, what can be taken off.
const UNITS: usize = 7;

struct Mix {
    k: [f64; UNITS],
    lasting: f64,
    rare: bool,
    fire: bool,
    when: &'static str,
}

impl FrameParams {
    pub(super) fn strength(&self, part: FramePart) -> Strength {
        strength(self.timber, self.laminated(part))
    }

    /// What the time the snow stays leaves of the strength: it stays longer in the mountains.
    fn snow_lasting(&self) -> f64 {
        if self.altitude_m > 1000.0 { 0.8 } else { 0.9 }
    }

    /// The weight of the insulation and of the ceiling, kN/m².
    pub(super) fn inside_kn(&self) -> f64 {
        self.insulation_mm * 0.0006 + if self.ceiling { 0.13 } else { 0.0 }
    }

    /// Whether the ceiling hangs from the tie of the trusses and not from the slope.
    pub(super) fn low_ceiling(&self) -> bool {
        matches!(self.model, FrameModel::Traditional | FrameModel::TrussedW)
    }

    fn beam(&self, study: &mut FrameStudy, part: FramePart, l: &Line) {
        let (size, m) = (self.section(part), self.strength(part));
        let own = size.weight(&m) * l.tilt;
        let (dead, sure) = (l.dead + own, l.sure + own);
        let snow_time = self.snow_lasting();
        let (long, wind) = (l.long, l.push != 0.0);
        // The load, someone in the middle, what the time leaves, without safety on the timber, the wind in it, its name.
        let cases = [
            (1.35 * dead, 0.0, 0.6, false, 0.0, WEIGHT),
            (1.35 * dead + 1.5 * l.snow + 0.9 * l.push, 0.0, if wind { 1.1 } else { snow_time }, false, 0.9 * l.push, SNOW_WIND),
            (1.35 * dead + 1.5 * l.snow, 0.0, snow_time, false, 0.0, SNOW),
            (1.35 * dead + 1.5 * l.push + 0.75 * l.snow, 0.0, 1.1, false, 1.5 * l.push, WIND),
            (1.35 * dead, 2.25 * l.tilt, 0.9, false, 0.0, CARE),
            (dead + l.rare, 0.0, 1.1, true, 0.0, RARE_SNOW),
            (sure + 1.5 * l.pull, 0.0, 1.1, false, 1.5 * l.pull, LIFT),
        ];
        let (b, h) = size.dry();
        for (w, person, lasting, rare, blown, when) in cases {
            let e = Effort {
                m: w * long * long / 8.0 + person * long / 4.0,
                v: w.abs() * long / 2.0 + person,
                edge: if w < 0.0 { l.free } else { 0.0 },
                ..Effort::default()
            };
            let mut u = used(size, &m, &e, lasting, rare);
            let side = (l.aside * blown).abs();
            if side > 0.0 {
                let s = side * long * long / 8.0 * 1e6 / (h * b * b / 6.0) / (m.bend * 1.1 / m.safety);
                u.rate = u.rate.max(u.rate + 0.7 * s).max(0.7 * u.rate + s);
            }
            study.put(part, u, when);
        }
        // Trussed rafters do not stand a fire bare, which has its own warning.
        if self.fire_min > 0.0 && !self.model.trussed() {
            let w = dead + 0.2 * l.snow;
            let e = Effort { m: w * long * long / 8.0, v: w * long / 2.0, ..Effort::default() };
            study.put(part, self.after_fire(size, &m, &e, 3), FIRE);
        }
        let stiff = m.e * size.inertia() * 1e-9;
        let bend = |w: f64| 5.0 * w.abs() * long.powi(4) / (384.0 * stiff);
        let creep = if self.altitude_m > 1000.0 { 0.16 } else { 0.0 };
        if !l.rafter {
            let rate = bend(l.snow.max(l.push)) / (long / 300.0).max(0.005);
            study.put(part, Used { rate, by: timber::DEFLECTION }, if l.push > l.snow { WIND } else { SNOW });
        }
        let last = bend(1.8 * dead + (l.snow * (1.0 + creep) + 0.6 * l.push).max(l.push + 0.5 * l.snow));
        let last = if l.pull < 0.0 { last.max(bend(sure + l.pull)) } else { last };
        let rate = last / (long / if l.rafter { 150.0 } else { 200.0 }).max(0.005);
        study.put(part, Used { rate, by: timber::DEFLECTION }, SNOW_WIND);
    }

    fn after_fire(&self, size: Timber, m: &Strength, e: &Effort, faces: u8) -> Used {
        match timber::burnt(size, m, self.fire_min, faces) {
            Some(left) => used(left, &m.in_fire(), e, 1.0, true),
            None => Used { rate: 9.0, by: timber::BURNT },
        }
    }

    /// The study of the frame with the sections it has. `None` when its bars do not hold together at all.
    pub(super) fn try_study(&self) -> Option<FrameStudy> {
        let s = Shape::of(self);
        let (cos, sin) = (s.angle.cos(), s.angle.sin());
        let snow = self.snow();
        let wind = self.wind(s.run, s.rise, s.gap);
        let truss = truss(self);
        let hung = self.hung_kg_m2 / 100.0;
        // What hangs goes to the tie when there is one, else to the slope.
        let hooks = self.model != FrameModel::Mono;
        let low = self.low_ceiling();
        let sure = self.cover.kn_m2();
        let slope_load = sure + if self.solar { 0.15 } else { 0.0 } + if low { 0.0 } else { self.inside_kn() } + if hooks { 0.0 } else { hung * cos };
        let weight = |part: FramePart, every: f64| self.section(part).weight(&self.strength(part)) / every;
        let rafter_step = self.rafter_mm / 1000.0;
        let trussed = self.model.trussed();
        let rafters = if trussed { 0.0 } else { weight(FramePart::Rafter, rafter_step) };
        let own = if trussed { 0.0 } else { rafters + weight(FramePart::Purlin, s.step) };
        let mut st = FrameStudy { snow, dead: slope_load + own, ..FrameStudy::default() };
        if !trussed {
            let (pull, push) = wind.on_piece(rafter_step * s.step, 0.01, 0.01);
            st.rafter_pull = pull;
            let line = Line {
                long: s.step,
                dead: slope_load * cos * rafter_step,
                sure: sure * cos * rafter_step,
                snow: snow.roof * cos * cos * rafter_step,
                rare: snow.exceptional * cos * cos * rafter_step,
                push: push.max(0.0) * rafter_step,
                pull: pull.min(0.0) * rafter_step,
                tilt: cos,
                aside: 0.0,
                free: s.step,
                rafter: true,
            };
            self.beam(&mut st, FramePart::Rafter, &line);
            let (pull, push) = wind.on_piece(s.gap * s.step, s.step * cos, s.gap);
            st.purlin_pull = pull;
            let (k, kw, aside) = if self.upright_purlins { (1.0, cos, s.angle.tan()) } else { (cos, 1.0, 0.0) };
            let line = Line {
                long: s.gap,
                dead: (slope_load + rafters) * s.step * k,
                sure: (sure + rafters) * s.step * k,
                snow: snow.roof * cos * s.step * k,
                rare: snow.exceptional * cos * s.step * k,
                push: push.max(0.0) * s.step * kw,
                pull: pull.min(0.0) * s.step * kw,
                tilt: k,
                aside,
                free: s.gap,
                rafter: false,
            };
            self.beam(&mut st, FramePart::Purlin, &line);
        }

        // The edge of the roof past the wall. A piece held at one end bends like one twice as long held at both; someone at the edge is then shared
        // between two rafters by the board along it.
        let (part, step) = if trussed { (FramePart::Principal, s.gap) } else { (FramePart::Rafter, rafter_step) };
        let past = 2.0 * self.overhang_mm / 1000.0 / cos;
        let edge = Line {
            long: past,
            dead: slope_load * cos * step,
            sure: sure * cos * step,
            snow: snow.roof * cos * cos * step,
            rare: snow.exceptional * cos * cos * step,
            push: wind.on_piece(step * past, 0.01, 0.01).1.max(0.0) * step,
            pull: wind.eaves.min(0.0) * step,
            tilt: cos,
            aside: 0.0,
            free: past,
            rafter: true,
        };
        self.beam(&mut st, part, &edge);

        // The trusses, for a unit of each load.
        let gap = s.gap;
        let bars = |f: &dyn Fn(&Bar) -> f64| truss.bars.iter().map(f).collect::<Vec<f64>>();
        let at_purlins = |f: f64, only: Option<usize>| {
            let mut v = vec![0.0; truss.nodes.len()];
            for (n, side, part) in &truss.purlins {
                if only.is_none_or(|o| o == *side) {
                    v[*n] += part * s.step * gap * f;
                }
            }
            v
        };
        let on_slope = |b: &Bar, k: usize| if b.slope == Some(k) { 1.0 } else { 0.0 };
        let any_slope = |b: &Bar| if b.slope.is_some() { 1.0 } else { 0.0 };
        let yes = |v: bool| if v { 1.0 } else { 0.0 };
        let snow_case = |k: usize| Case {
            down: bars(&|b| on_slope(b, k) * snow.roof * cos * gap),
            node_down: at_purlins(snow.roof * cos, Some(k)),
            ..Case::default()
        };
        let wind_case = |k: usize| Case {
            across: bars(&|b| -gap * b.way * on_slope(b, k)),
            node_down: at_purlins(cos, Some(k)),
            node_right: at_purlins(if k == 1 { -sin } else { sin }, Some(k)),
            ..Case::default()
        };
        let loft = self.model == FrameModel::TrussedLoft;
        let units: [Case; UNITS] = [
            Case {
                down: bars(&|b| b.size.weight(&self.strength(b.part)) + any_slope(b) * (sure + own) * gap),
                node_down: at_purlins(sure + own, None),
                ..Case::default()
            },
            snow_case(0),
            snow_case(1),
            Case { down: bars(&|b| yes(b.floor) * 1.5 * gap), ..Case::default() },
            wind_case(0),
            wind_case(1),
            Case {
                down: bars(&|b| {
                    let hangs = hooks && if loft { b.floor } else { b.ceiling };
                    (any_slope(b) * (slope_load - sure)
                        + yes(b.ceiling && low) * self.inside_kn()
                        + yes(hangs) * hung
                        + yes(b.floor) * 0.35
                        + yes(b.loft) * self.insulation_mm * 0.0006)
                        * gap
                }),
                node_down: at_purlins(slope_load - sure, None),
                ..Case::default()
            },
        ];
        let beams: Vec<Beam> = truss
            .bars
            .iter()
            .map(|b| {
                let m = self.strength(b.part);
                Beam { a: b.a, b: b.b, ea: m.e * b.size.area() / 1e3, ei: m.e * b.size.inertia() / 1e9, hinge: b.hinge, cuts: b.cuts }
            })
            .collect();
        let (owner, solved) = solve(&truss.nodes, &beams, &truss.bearings, &units)?;

        let snow_time = self.snow_lasting();
        // Dead, snow, floor, wind on each slope times its factor, dead that can go.
        let blow = |k: f64, w: &[f64; 2], dead: f64, snow: f64, floor: f64, loose: f64| [dead, snow, snow, floor, k * w[0], k * w[1], loose];
        let mix = |k: [f64; UNITS], lasting: f64, when: &'static str| Mix { k, lasting, rare: false, fire: false, when };
        let mut mixes = vec![mix([1.35, 0.0, 0.0, 0.0, 0.0, 0.0, 1.35], 0.6, WEIGHT)];
        for (a, b) in [(1.5, 1.5), (1.5, 0.75), (0.75, 1.5)] {
            mixes.push(mix([1.35, a, b, 1.05, 0.0, 0.0, 1.35], snow_time, SNOW));
        }
        if loft {
            mixes.push(mix([1.35, 0.0, 0.0, 1.5, 0.0, 0.0, 1.35], 0.8, USE));
            mixes.push(mix([1.35, 0.75, 0.75, 1.5, 0.0, 0.0, 1.35], snow_time, USE_SNOW));
        }
        if snow.exceptional > 0.0 && snow.roof > 0.0 {
            let q = snow.exceptional / snow.roof;
            mixes.push(Mix { rare: true, ..mix([1.0, q, q, 0.3, 0.0, 0.0, 1.0], 1.1, RARE_SNOW) });
        }
        for (name, w) in &wind.cases {
            mixes.push(mix(blow(1.5, w, 1.35, 0.75, 1.05, 1.35), 1.1, name));
            if w[0] + w[1] > 0.0 {
                mixes.push(mix(blow(0.9, w, 1.35, 1.5, 1.05, 1.35), 1.1, SNOW_WIND));
            }
            if w[0].min(w[1]) < 0.0 {
                mixes.push(mix(blow(1.5, w, 1.0, 0.0, 0.0, 0.0), 1.1, LIFT));
            }
        }
        if self.fire_min > 0.0 && !trussed {
            let fire = |k| Mix { k, lasting: 1.0, rare: true, fire: true, when: FIRE };
            mixes.push(fire([1.0, 0.2, 0.2, 0.5, 0.0, 0.0, 1.0]));
            mixes.extend(wind.cases.iter().map(|(_, w)| fire(blow(0.2, w, 1.0, 0.0, 0.3, 1.0))));
        }
        for (j, owner) in owner.iter().enumerate() {
            let bar = &truss.bars[*owner];
            let m = self.strength(bar.part);
            let mut most = st.force(bar.part);
            for c in &mixes {
                for end in [0, 1] {
                    let sum = |f: &dyn Fn(&Solved) -> f64| solved.iter().zip(&c.k).map(|(s, k)| k * f(s)).sum::<f64>();
                    let e = Effort {
                        n: sum(&|s| s.ends[j].n[end]),
                        m: sum(&|s| s.ends[j].m[end]),
                        v: sum(&|s| s.ends[j].v[end]),
                        upright: bar.long,
                        sideways: bar.sideways,
                        edge: 0.0,
                    };
                    let e = Effort { edge: if e.m * if bar.way < 0.0 { -1.0 } else { 1.0 } >= 0.0 { bar.upper } else { bar.lower }, ..e };
                    let u = if c.fire { self.after_fire(bar.size, &m, &e, 4) } else { used(bar.size, &m, &e, c.lasting, c.rare) };
                    st.put(bar.part, u, c.when);
                    if !c.rare {
                        most.pull = most.pull.max(e.n);
                        most.press = most.press.max(-e.n);
                        most.press_lasting = most.press_lasting.max(-e.n / c.lasting);
                    }
                }
            }
            st.forces.insert(bar.part.id(), most);
        }
        self.cuts(&mut st, &truss, &s);
        if self.hipped {
            self.hip_rafter(&mut st, &s, &wind, slope_load + own);
        }
        // A part this shape does without is not stopped by anything.
        for part in self.model.parts(self.hipped) {
            st.put(*part, Used { rate: 0.0, by: timber::STRENGTH }, WEIGHT);
        }

        // How far a truss bends: at once, then in the end with the creep of the timber.
        let far = |k: [f64; UNITS]| {
            (0..solved[0].moved.len()).map(|i| solved.iter().zip(&k).map(|(s, k)| k * s.moved[i].y).sum::<f64>().abs()).fold(0.0, f64::max)
        };
        let mut now =
            far([0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0]).max(far([0.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0])).max(far([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]));
        let mut end = far([1.8, 1.0, 1.0, 0.94, 0.0, 0.0, 1.8]).max(far([1.8, 0.5, 0.5, 1.24, 0.0, 0.0, 1.8]));
        for (_, w) in &wind.cases {
            now = now.max(far(blow(1.0, w, 0.0, 0.0, 0.0, 0.0)));
            end = end.max(far(blow(0.6, w, 1.8, 1.0, 0.7, 1.8))).max(far(blow(1.0, w, 1.8, 0.5, 0.7, 1.8)));
        }
        let free = if self.model == FrameModel::Mono { s.slant } else { s.span };
        st.bend_mm = end * 1000.0;
        st.bend_rate = (now / (free / 300.0)).max(end / (free / 200.0));

        st.bearing = self.bearing(&truss, &solved, &wind, &s, (slope_load + own, sure + own));
        st.along_wind = 1.5 * wind.along_kn;
        st.along_quake = self.quake_kn(&s, slope_load + own, &snow);
        st.wind = wind;
        self.join(&mut st, &s);
        self.warn(&mut st, &s);
        Some(st)
    }

    /// The pieces cut into one another.
    fn cuts(&self, st: &mut FrameStudy, truss: &Truss, s: &Shape) {
        use FramePart::*;
        let m = self.strength(Principal);
        let wide = |a: FramePart, b: FramePart| self.section(a).dry().0.min(self.section(b).dry().0);
        if self.model == FrameModel::Traditional {
            let foot = timber::notch(st.force(Principal).press_lasting, self.pitch_deg, wide(Principal, Tie), self.section(Tie).dry().1, &m);
            for part in [Principal, Tie] {
                st.put(part, Used { rate: foot.rate, by: "notch at the foot" }, MOST);
            }
            st.foot = Some(foot);
            if let Some(b) = truss.bars.iter().find(|b| b.part == Strut) {
                let d = truss.nodes[b.b] - truss.nodes[b.a];
                let angle = (d.y.atan2(d.x.abs()).abs().to_degrees() + self.pitch_deg).min(90.0);
                let cut = timber::notch(st.force(Strut).press_lasting, angle, wide(Strut, Principal), self.section(Principal).dry().1, &m);
                st.put(Strut, Used { rate: cut.rate, by: "notch" }, MOST);
                st.strut = Some(cut);
            }
        }
        if self.model == FrameModel::Collar {
            let rate = timber::leaning(st.force(Stud).press_lasting, self.section(Stud), std::f64::consts::FRAC_PI_2 - s.angle, &m);
            st.put(Stud, Used { rate, by: "contact at its head" }, MOST);
            st.stud = Some(rate);
        }
    }

    /// A hip rafter: a sloping beam whose load grows from nothing at the wall to its most at the ridge.
    fn hip_rafter(&self, st: &mut FrameStudy, s: &Shape, wind: &Wind, dead: f64) {
        let part = FramePart::Hip;
        let (size, m) = (self.section(part), self.strength(part));
        let flat = s.run * std::f64::consts::SQRT_2;
        let long = flat.hypot(s.rise);
        let push = wind.on_piece(10.0, s.step * s.angle.cos(), s.gap).1.max(0.0);
        let load = |g: f64, n: f64, w: f64| (g * dead / s.angle.cos() + n * st.snow.roof + w * push) * s.run / std::f64::consts::SQRT_2;
        let effort = |w: f64| Effort {
            m: w * flat * flat / (9.0 * 3f64.sqrt()),
            v: w * flat / 3.0,
            upright: long,
            sideways: long,
            edge: long,
            ..Effort::default()
        };
        let mut found = Vec::new();
        for (g, n, w, lasting, when) in [
            (1.35, 0.0, 0.0, 0.6, WEIGHT),
            (1.35, 1.5, 0.9, 1.1, SNOW_WIND),
            (1.35, 1.5, 0.0, self.snow_lasting(), SNOW),
            (1.35, 0.75, 1.5, 1.1, WIND),
        ] {
            found.push((used(size, &m, &effort(load(g, n, w)), lasting, false), when));
        }
        let bend = 0.00652 * load(1.8, 1.0, 0.6) * flat.powi(3) * long / (m.e * size.inertia() * 1e-9);
        found.push((Used { rate: bend / (long / 200.0), by: timber::DEFLECTION }, SNOW_WIND));
        if self.fire_min > 0.0 {
            found.push((self.after_fire(size, &m, &effort(load(1.0, 0.2, 0.0)), 3), FIRE));
        }
        st.hip_end = Some(load(1.35, 1.5, 0.9) * flat / 3.0);
        for (u, when) in found {
            st.put(part, u, when);
        }
    }

    /// What reaches the walls: through the trusses, and straight from the low end of the slope.
    fn bearing(&self, truss: &Truss, solved: &[Solved], wind: &Wind, s: &Shape, (dead, sure): (f64, f64)) -> FrameBearing {
        let cos = s.angle.cos();
        let over = self.overhang_mm / 1000.0 / cos;
        let half = if self.model.trussed() { 0.0 } else { s.step / 2.0 };
        let low = half + over;
        let direct = low * (dead + self.snow().roof * cos) * s.gap;
        let sum = |k: [f64; UNITS]| -> Vec<Vec2> {
            (0..truss.bearings.len()).map(|i| solved.iter().zip(&k).fold(Vec2::ZERO, |a, (s, k)| a + s.bearing[i] * *k)).collect()
        };
        let blow = |k: f64, w: &[f64; 2], dead: f64, snow: f64, floor: f64, loose: f64| [dead, snow, snow, floor, k * w[0], k * w[1], loose];
        // Only the two outer bearings take the low end of the slope.
        let outer = |i: usize| if i < 2 { 1.0 } else { 0.0 };
        let mut b = FrameBearing::default();
        let everyday = wind.cases.iter().map(|(_, w)| blow(0.6, w, 1.0, 1.0, 0.7, 1.0)).chain([[1.0, 1.0, 1.0, 0.7, 0.0, 0.0, 1.0]]);
        for r in everyday.map(&sum) {
            for (i, r) in r.iter().enumerate() {
                b.down = b.down.max(r.y + outer(i) * direct);
                b.side = b.side.max(r.x.abs());
            }
        }
        for (_, w) in &wind.cases {
            let held = (sure * low * cos + 1.5 * (w[0].min(0.0) * half + wind.eaves * over) * cos) * s.gap;
            for (i, r) in sum(blow(1.5, w, 1.0, 0.0, 0.0, 0.0)).iter().enumerate() {
                b.up_safe = b.up_safe.max(-(r.y + outer(i) * held));
                b.side_safe = b.side_safe.max(r.x.abs());
            }
        }
        let hard = wind.cases.iter().map(|(_, w)| blow(0.9, w, 1.35, 1.5, 1.05, 1.35)).chain([[1.35, 1.5, 1.5, 1.05, 0.0, 0.0, 1.35]]);
        for r in hard.map(&sum) {
            for (i, r) in r.iter().enumerate() {
                b.down_safe = b.down_safe.max(r.y + outer(i) * 1.42 * direct);
            }
        }
        b.side_safe = b.side_safe.max(1.42 * b.side);
        b
    }

    /// The study of the frame with the sections it has.
    pub fn study(&self) -> Result<FrameStudy> {
        self.validate()?;
        self.try_study().ok_or_else(|| super::invalid("This roof frame does not stand: check its slope, its purlins and its sections."))
    }

    /// Gives each part whose section is not chosen by hand the smallest usual one that holds, and returns the study.
    pub fn choose_sections(&mut self) -> Result<FrameStudy> {
        self.validate()?;
        let parts: Vec<FramePart> = self.model.parts(self.hipped).to_vec();
        self.by_hand.retain(|p| parts.contains(p));
        let kept: BTreeMap<String, String> =
            self.by_hand.iter().filter_map(|p| Some((p.id().to_string(), self.sections.get(p.id())?.clone()))).collect();
        self.by_hand.retain(|p| kept.contains_key(p.id()));
        self.sections = kept;
        let free: Vec<(FramePart, &'static [Timber])> =
            parts.iter().filter(|p| !self.by_hand.contains(p)).map(|p| (*p, self.catalogue(*p))).collect();
        let mut at = vec![0_usize; free.len()];
        let target = self.target;
        let set = |p: &mut FrameParams, at: &[usize]| {
            for ((part, list), i) in free.iter().zip(at) {
                p.sections.insert(part.id().into(), list[*i].name());
            }
        };
        for _ in 0..70 {
            set(self, &at);
            let st = self.study()?;
            let mut grown = false;
            for ((part, list), i) in free.iter().zip(at.iter_mut()) {
                let rate = st.check(*part).map_or(0.0, |c| c.rate);
                if rate > target && *i + 1 < list.len() {
                    // Far from enough: several sizes at once.
                    let jump = ((rate / target).ln() / 0.35).round().clamp(1.0, 6.0) as usize;
                    *i = (*i + jump).min(list.len() - 1);
                    grown = true;
                }
            }
            if !grown && st.bend_rate > target {
                for ((part, list), i) in free.iter().zip(at.iter_mut()) {
                    let stiffens = matches!(part, FramePart::Principal | FramePart::Tie | FramePart::Collar);
                    if stiffens && *i + 1 < list.len() {
                        *i += 1;
                        grown = true;
                    }
                }
            }
            if !grown {
                break;
            }
        }
        // A jump may have gone too far: back down while everything still holds.
        let fine = |st: &FrameStudy| st.bend_rate <= target && free.iter().all(|(p, _)| st.check(*p).is_none_or(|c| c.rate <= target));
        set(self, &at);
        if fine(&self.study()?) {
            for k in 0..free.len() {
                while at[k] > 0 {
                    at[k] -= 1;
                    set(self, &at);
                    if !fine(&self.study()?) {
                        at[k] += 1;
                        set(self, &at);
                        break;
                    }
                }
            }
        }
        self.study()
    }

    fn warn(&self, st: &mut FrameStudy, s: &Shape) {
        let mut say = |on: bool, text: &'static str| {
            if on {
                st.warnings.push(text);
            }
        };
        let worst = st.checks.iter().map(|c| c.rate).fold(st.bend_rate, f64::max);
        say(worst > 1.0, "A section is too weak: take a larger one, bring the trusses closer or add purlins.");
        say(!st.joints.iter().all(|j| j.ok), "A joint does not hold: take larger sections.");
        say(self.altitude_m > 1000.0, "Above 1000 m, snow drifts, the ice at the eaves and the snow guards have to be studied apart.");
        say(self.fire_min > 0.0 && self.model.trussed(), "Trussed rafters are too thin to stand a fire bare: a ceiling has to protect them.");
        say(self.model == FrameModel::Collar, "A raised tie pushes on the walls: a floor or a ring beam has to hold them.");
        say(self.seismic_zone >= 3, "In this seismic zone, the bracing and the anchoring have to be studied by an engineer.");
        say(
            self.model == FrameModel::Traditional && s.purlins == 0,
            "Without purlins, the rafters go from the wall to the ridge and the struts are left out.",
        );
        say(self.model == FrameModel::Collar && self.pitch_deg < 40.0, "Under 40°, a loft has little headroom.");
    }
}
