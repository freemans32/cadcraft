//! Where the networks run into each other: ducts, pipes, trunking and units that meet in plan at the same height, and those (ducts apart, which
//! [`super::clash`] compares) that meet a beam or a column. What is joined (an elbow, a tee, a pipe to its unit) is no clash. Only what gives its altitude is
//! compared; the others are counted, so that a short list is not read as a plan without clashes.

use std::collections::HashSet;

use cadcraft_geom::Vec2;

use super::clash::nearest;
use super::run_heights::equipment_low;
use super::{HvacUnits, PipeService, StructKind, TrunkingUsage, duct_of, elevator_of, equipment_of, pipe_of, struct_of, trunking_of};
use crate::{Drawing, EntityKind, Handle, level_of, same_level};

/// The most clashes listed.
pub const MAX_RUN_CLASHES: usize = 5000;
/// How close two ends are to be joined, mm.
const JOINED_MM: f64 = 30.0;
/// Two things that overlap by less only touch, mm.
const TOUCH_MM: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClashKind {
    Duct,
    Pipe(PipeService),
    Trunking(TrunkingUsage),
    Unit,
    Beam,
    Column,
    /// The shaft of a lift, which nothing else may go through.
    Lift,
}

impl ClashKind {
    pub fn name(self) -> &'static str {
        match self {
            ClashKind::Duct => "duct",
            ClashKind::Pipe(_) => "pipe",
            ClashKind::Trunking(_) => "trunking",
            ClashKind::Unit => "unit",
            ClashKind::Beam => "beam",
            ClashKind::Column => "column",
            ClashKind::Lift => "lift",
        }
    }

    fn structure(self) -> bool {
        matches!(self, ClashKind::Beam | ClashKind::Column | ClashKind::Lift)
    }
}

/// Two things that want the same place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunClash {
    pub a: Handle,
    pub b: Handle,
    pub kinds: (ClashKind, ClashKind),
    /// Where, drawing units.
    pub at: Vec2,
    /// How much of their heights they share there, mm.
    pub shared_mm: f64,
}

/// The clashes, and how many ducts, pipes, trunking and units were not compared for want of an altitude.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunClashes {
    pub clashes: Vec<RunClash>,
    pub no_altitude: usize,
    pub compared: usize,
}

/// What gives no altitude: its ends, mm, and its level.
pub(super) type Unplaced = (Vec2, Vec2, Option<String>);

/// A thing in the way: a thick line in plan (mm) between two heights.
pub(super) struct Solid {
    handle: Handle,
    pub(super) kind: ClashKind,
    pub(super) level: Option<String>,
    pub(super) a: Vec2,
    pub(super) b: Vec2,
    pub(super) half: f64,
    /// Its underside at `a` and at `b`, and its height, mm.
    lows: (f64, f64),
    pub(super) tall: f64,
    /// How far out of its side what is joined to it may end, mm.
    skirt: f64,
}

impl Solid {
    pub(super) fn low_at(&self, p: Vec2) -> f64 {
        let len = self.a.dist(self.b);
        let t = if len > 1e-9 { (self.a.dist(p) / len).clamp(0.0, 1.0) } else { 0.0 };
        self.lows.0 + (self.lows.1 - self.lows.0) * t
    }

    /// Whether an end of `o` is on it.
    fn joins(&self, o: &Solid) -> bool {
        [o.a, o.b].iter().any(|p| nearest(self.a, self.b, *p, *p).0 <= self.half + self.skirt)
    }

    fn box_far(&self, o: &Solid) -> bool {
        let r = self.half + o.half;
        let apart = |a0: f64, a1: f64, b0: f64, b1: f64| a0.min(a1) - r > b0.max(b1) || b0.min(b1) - r > a0.max(a1);
        apart(self.a.x, self.b.x, o.a.x, o.b.x) || apart(self.a.y, self.b.y, o.a.y, o.b.y)
    }
}

/// Whether the two are made to be together: joined at an end, or a link in its own trunking.
fn together(x: &Solid, y: &Solid) -> bool {
    use ClashKind::{Beam, Column, Duct, Lift, Pipe, Trunking, Unit};
    let meet = || x.joins(y) || y.joins(x);
    match (x.kind, y.kind) {
        (Beam | Column | Lift, Beam | Column | Lift) => true,
        (Duct, Duct) | (Trunking(_), Trunking(_)) => meet(),
        (Pipe(a), Pipe(b)) => a == b && meet(),
        (Unit, Duct | Pipe(_) | Trunking(_)) => x.joins(y),
        (Duct | Pipe(_) | Trunking(_), Unit) => y.joins(x),
        (Pipe(s), Trunking(TrunkingUsage::Clim)) | (Trunking(TrunkingUsage::Clim), Pipe(s)) => s.is_refrigerant() || s == PipeService::Condensate,
        _ => false,
    }
}

fn clash(x: &Solid, y: &Solid, clearance: f64) -> Option<(Vec2, f64)> {
    let gap = if x.kind.structure() || y.kind.structure() { clearance } else { -TOUCH_MM };
    let (far, p, q) = nearest(x.a, x.b, y.a, y.b);
    if far >= x.half + y.half + gap {
        return None;
    }
    let (lx, ly) = (x.low_at(p), y.low_at(q));
    let shared = (lx + x.tall).min(ly + y.tall) - lx.max(ly);
    (shared > -gap).then_some(((p + q) * 0.5, shared.max(0.0)))
}

impl Drawing {
    /// The things in the way, then those that give no altitude: their ends (mm) and their level.
    pub(super) fn solids(&self) -> (Vec<Solid>, Vec<Unplaced>) {
        let mm = HvacUnits::of(self).mm_per_unit;
        let mut no_altitude = Vec::new();
        let mut out = Vec::new();
        for r in self.wall_hole_runs() {
            let Some(e) = self.entity(r.handle) else { continue };
            // A duct with no altitude has the one of its ceiling or its unit.
            if !r.certain && duct_of(e).is_none() {
                no_altitude.push((r.ends.0 * mm, r.ends.1 * mm, r.level));
                continue;
            }
            let kind = if duct_of(e).is_some() {
                ClashKind::Duct
            } else if let Some(p) = pipe_of(e) {
                ClashKind::Pipe(p.service)
            } else if let Some(t) = trunking_of(e) {
                ClashKind::Trunking(t.usage)
            } else {
                continue;
            };
            out.push(Solid {
                handle: r.handle,
                kind,
                level: r.level,
                a: r.ends.0 * mm,
                b: r.ends.1 * mm,
                half: r.wide / 2.0,
                lows: r.lows,
                tall: r.tall,
                skirt: JOINED_MM,
            });
        }
        for e in self.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            let (at, dir) = (Vec2::new(i.insert.x, i.insert.y) * mm, Vec2::from_angle(i.rotation));
            if let Some(q) = equipment_of(e) {
                if q.bottom_mm.is_none() {
                    no_altitude.push((at, at, level_of(e)));
                    continue;
                }
                // The thick line that fits in its box: along its longer side.
                let (long, short, along) =
                    if q.length_mm >= q.width_mm { (q.length_mm, q.width_mm, dir) } else { (q.width_mm, q.length_mm, dir.perp()) };
                let reach = along * ((long - short) / 2.0);
                let low = equipment_low(&q);
                // Its plenum, the spigots that stand out of it and the corners the thick line leaves out.
                let skirt = JOINED_MM + q.plenum_mm + 0.35 * short;
                out.push(Solid {
                    handle: e.handle,
                    kind: ClashKind::Unit,
                    level: level_of(e),
                    a: at - reach,
                    b: at + reach,
                    half: short / 2.0,
                    lows: (low, low),
                    tall: q.height_mm,
                    skirt,
                });
            } else if let Some(p) = elevator_of(e) {
                let [(low, high), _] = p.plan_mm();
                let (size, middle) = (high - low, (low + high) * 0.5);
                let world = |v: Vec2| at + dir * (v.x * i.scale.x.signum()) + dir.perp() * (v.y * i.scale.y.signum());
                // The thick line that fits in the shaft: along its longer side.
                let reach = if size.x >= size.y { Vec2::X } else { Vec2::X.perp() } * ((size.x - size.y).abs() / 2.0);
                let (bottom, top) = p.shaft_span_mm();
                out.push(Solid {
                    handle: e.handle,
                    kind: ClashKind::Lift,
                    level: level_of(e),
                    a: world(middle - reach),
                    b: world(middle + reach),
                    half: size.x.min(size.y) / 2.0,
                    lows: (bottom, bottom),
                    tall: top - bottom,
                    skirt: 0.0,
                });
            } else if let Some(p) = struct_of(e) {
                let Some(profile) = p.profile() else { continue };
                let (kind, b, half, tall) = match p.kind {
                    StructKind::Beam => (ClashKind::Beam, at + dir * (p.length * i.scale.x * mm), profile.b_mm / 2.0, p.upright_mm()),
                    StructKind::Column => (ClashKind::Column, at, profile.b_mm.min(profile.h_mm) / 2.0, p.height_mm),
                };
                out.push(Solid {
                    handle: e.handle,
                    kind,
                    level: level_of(e),
                    a: at,
                    b,
                    half,
                    lows: (p.elevation_mm, p.elevation_mm + if p.kind == StructKind::Beam { p.rise_mm } else { 0.0 }),
                    tall,
                    skirt: 0.0,
                });
            }
        }
        (out, no_altitude)
    }

    /// Where the networks and the units of model space run into each other or into the structure, `clearance_mm` being kept round the latter.
    pub fn run_clashes(&self, clearance_mm: f64) -> RunClashes {
        let (mut solids, unplaced) = self.solids();
        let no_altitude = unplaced.len();
        let compared = solids.iter().filter(|s| !s.kind.structure()).count();
        // A duct drawn broken or going round another where they cross: that crossing is dealt with.
        let settled: HashSet<(Handle, Handle)> =
            self.duct_crossings().into_iter().filter(|c| c.resolved).flat_map(|c| [(c.a, c.b), (c.b, c.a)]).collect();
        // From left to right: only those that begin before one ends can meet it.
        let left = |s: &Solid| s.a.x.min(s.b.x) - s.half;
        solids.sort_by(|x, y| left(x).total_cmp(&left(y)));
        let clearance = clearance_mm.max(0.0);
        let mut clashes = Vec::new();
        for (k, x) in solids.iter().enumerate() {
            let right = x.a.x.max(x.b.x) + x.half + clearance;
            for y in solids.iter().skip(k + 1).take_while(|y| left(y) <= right) {
                // The ducts and the beams and columns are compared by `duct_struct_clashes`.
                let ducts = matches!(
                    (x.kind, y.kind),
                    (ClashKind::Duct, ClashKind::Beam | ClashKind::Column) | (ClashKind::Beam | ClashKind::Column, ClashKind::Duct)
                );
                if ducts || (clearance == 0.0 && x.box_far(y)) || !same_level(x.level.as_deref(), y.level.as_deref()) {
                    continue;
                }
                let Some((at, shared_mm)) = clash(x, y, clearance) else { continue };
                if together(x, y) || settled.contains(&(x.handle, y.handle)) {
                    continue;
                }
                clashes.push(RunClash { a: x.handle, b: y.handle, kinds: (x.kind, y.kind), at: at / HvacUnits::of(self).mm_per_unit, shared_mm });
                if clashes.len() >= MAX_RUN_CLASHES {
                    return RunClashes { clashes, no_altitude, compared };
                }
            }
        }
        RunClashes { clashes, no_altitude, compared }
    }
}
