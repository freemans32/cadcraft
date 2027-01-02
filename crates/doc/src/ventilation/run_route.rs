//! The way of a duct or a pipe between two points: square to the building, round what is at its height, through the walls only straight. The lines it may
//! follow pass by the two points and just beside each thing in the way; the cheapest way along them wins, an elbow and a wall counting as metres more.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use cadcraft_geom::Vec2;
use serde::Serialize;

use super::HvacUnits;
use super::clash::nearest;
use super::run_clashes::Solid;
use crate::wall::{Placement, wall_of};
use crate::{Drawing, EntityKind, level_of, same_level};

/// The most lines looked at each way.
// ponytail: the lines nearest to the two points are kept; a finer choice if a plan ever needs more.
const MAX_LINES: usize = 400;
/// How far past the two points the run may go round, mm, however close the points are; further than their own distance is no way anyone wants.
const REACH_MM: f64 = 5000.0;
/// How much is left between a line and what it passes beside, mm, so that rounding never makes them touch.
const SLACK_MM: f64 = 1.0;

/// The shortest length between two elbows, in widths of the run: under it the elbows have no room.
const LEG_WIDTHS: f64 = 2.0;

/// What is asked: the ends (drawing units), the section and the height of the run.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteAsk {
    pub from: Vec2,
    pub to: Vec2,
    /// Its width in plan and its height, insulation in, mm.
    pub wide_mm: f64,
    pub tall_mm: f64,
    /// The altitude of its underside, mm.
    pub low_mm: f64,
    /// What is kept free round it, mm.
    pub clearance_mm: f64,
    /// The length an elbow and a wall gone through count for, mm.
    pub elbow_mm: f64,
    pub wall_mm: f64,
    /// The level whose walls and runs count.
    pub level: Option<String>,
}

/// A way found.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    /// Its corners, the two ends in, drawing units.
    #[serde(serialize_with = "pairs")]
    pub points: Vec<Vec2>,
    pub length_mm: f64,
    /// How many walls it goes through.
    pub walls: usize,
    /// The ducts, pipes, trunking and units in the area that give no altitude: nothing says whether it meets them.
    pub no_altitude: usize,
}

fn pairs<S: serde::Serializer>(pts: &[Vec2], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(pts.iter().map(|p| [p.x, p.y]))
}

/// A thick line in the way, in the frame of the search, mm.
struct Bar {
    a: Vec2,
    b: Vec2,
    /// How far from its axis the axis of the run must stay.
    keep: f64,
    /// A wall may be gone through: its half thickness.
    wall: Option<f64>,
    /// How near its axis the two ends asked for are, when they are nearer than `keep`: the run may leave from there, never come nearer.
    ends: [Option<(Vec2, f64)>; 2],
}

impl Bar {
    fn new(a: Vec2, b: Vec2, keep: f64, wall: Option<f64>, asked: [Vec2; 2]) -> Bar {
        let ends = asked.map(|p| Some((p, nearest(a, b, p, p).0)).filter(|(_, d)| *d < keep));
        Bar { a, b, keep, wall, ends }
    }

    fn crossed(&self, p: Vec2, q: Vec2) -> bool {
        let d = (self.b - self.a).normalized();
        let side = |x: Vec2| d.cross(x - self.a) < 0.0;
        // Square to the wall, or nearly: it goes through.
        let along = d.dot((q - p).normalized()).abs();
        side(p) != side(q) && along < 0.8 && nearest(self.a, self.b, p, q).0 < self.keep
    }

    /// Whether an elbow at `p` would be in the wall: one on the slant to the search may be gone through both ways, not turned in.
    fn holds(&self, p: Vec2) -> bool {
        let far = nearest(self.a, self.b, p, p).0;
        self.wall.is_some_and(|half| far < self.keep && !self.ends.iter().flatten().any(|(_, d)| *d > half && far >= *d - 1e-6))
    }

    /// Whether a run from `p` to `q` is kept out.
    fn stops(&self, p: Vec2, q: Vec2) -> bool {
        let far = nearest(self.a, self.b, p, q).0;
        if far >= self.keep {
            return false;
        }
        let mut ends = self.ends.iter().flatten();
        if let Some(half) = self.wall {
            let straight = (self.b - self.a).normalized().dot((q - p).normalized()).abs() < 0.8;
            // Along a wall, the run may stay as near as an end asked for, out of the wall itself.
            return !straight && !ends.any(|(_, d)| *d > half && far >= *d - 1e-6);
        }
        // An end asked for against it, or on it: the run may go straight away from there.
        let (dp, dq) = (nearest(self.a, self.b, p, p).0, nearest(self.a, self.b, q, q).0);
        let leaves = (dp - dq).abs() >= 0.5 * p.dist(q) - 1e-6;
        !ends.any(|(at, d)| leaves && far >= *d - 1e-6 && nearest(p, q, *at, *at).0 <= 2.0 * self.keep)
    }
}

/// The lines each way, and the bars each of them may meet.
struct Lines {
    at: Vec<f64>,
    near: Vec<Vec<usize>>,
}

/// How the search weighs a way, mm.
struct Costs {
    /// How far past the two points it may go.
    reach: f64,
    elbow: f64,
    wall: f64,
    /// The shortest length between two elbows: a shorter one counts as two elbows more.
    leg: f64,
}

impl Lines {
    /// `of` reads the coordinate the lines are at.
    fn new(bars: &[Bar], ends: [Vec2; 2], costs: &Costs, of: fn(Vec2) -> f64) -> Lines {
        let (lo, hi) = (of(ends[0]).min(of(ends[1])), of(ends[0]).max(of(ends[1])));
        let mut at = vec![(lo + hi) / 2.0];
        for b in bars {
            let (s, t) = (of(b.a).min(of(b.b)), of(b.a).max(of(b.b)));
            at.extend([s - b.keep - SLACK_MM, t + b.keep + SLACK_MM]);
        }
        at.extend(ends.iter().flat_map(|e| [of(*e) - costs.leg, of(*e) + costs.leg]));
        let out = |x: f64| (lo - x).max(x - hi).max(0.0);
        at.retain(|x| out(*x) <= costs.reach);
        // (each line once: many things in a row give the same one)
        at.sort_by(f64::total_cmp);
        at.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        at.sort_by(|x, y| out(*x).total_cmp(&out(*y)));
        at.truncate(MAX_LINES);
        // The ends' own lines win over one a hair away from them.
        at.retain(|x| ends.iter().all(|e| (of(*e) - x).abs() > SLACK_MM / 2.0));
        at.extend([lo, hi]);
        at.sort_by(f64::total_cmp);
        at.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        let meets = |x: f64| {
            let hit = |b: &Bar| x > of(b.a).min(of(b.b)) - b.keep && x < of(b.a).max(of(b.b)) + b.keep;
            bars.iter().enumerate().filter(|(_, b)| hit(b)).map(|(i, _)| i).collect()
        };
        let near = at.iter().map(|x| meets(*x)).collect();
        Lines { at, near }
    }

    fn index(&self, x: f64) -> usize {
        self.at.iter().enumerate().min_by(|(_, p), (_, q)| (*p - x).abs().total_cmp(&(*q - x).abs())).map_or(0, |(i, _)| i)
    }
}

/// A place in the search: the column, the row, and whether the run came to it along x.
type Place = (usize, usize, bool);

/// The cheapest way, its corners in the frame of the search.
fn search(bars: &[Bar], ends: [Vec2; 2], costs: &Costs) -> Option<Vec<Vec2>> {
    let (xs, ys) = (Lines::new(bars, ends, costs, |p| p.x), Lines::new(bars, ends, costs, |p| p.y));
    let point = |x: usize, y: usize| Some(Vec2::new(*xs.at.get(x)?, *ys.at.get(y)?));
    let goal = (xs.index(ends[1].x), ys.index(ends[1].y));
    let start = (xs.index(ends[0].x), ys.index(ends[0].y));
    // Costs in tenths of a millimetre: whole numbers have an order.
    let whole = |mm: f64| (mm * 10.0).round() as u64;
    let left = |x: usize, y: usize| point(x, y).map_or(0, |p| whole((p.x - ends[1].x).abs() + (p.y - ends[1].y).abs()));
    let mut best: HashMap<Place, (u64, Place)> = HashMap::new();
    let mut open = BinaryHeap::new();
    for along_x in [true, false] {
        let at = (start.0, start.1, along_x);
        best.insert(at, (0, at));
        open.push(Reverse((left(start.0, start.1), 0_u64, at)));
    }
    while let Some(Reverse((_, cost, at))) = open.pop() {
        if best.get(&at).is_some_and(|b| b.0 < cost) {
            continue;
        }
        let (x, y, along_x) = at;
        if (x, y) == goal {
            return Some(corners(&best, at, &point));
        }
        let p = point(x, y)?;
        let next = [
            (x.checked_sub(1), Some(y), true),
            (x.checked_add(1), Some(y), true),
            (Some(x), y.checked_sub(1), false),
            (Some(x), y.checked_add(1), false),
        ];
        for (nx, ny, way) in next {
            let (Some(nx), Some(ny)) = (nx, ny) else { continue };
            let Some(q) = point(nx, ny) else { continue };
            let near = if way { ys.near.get(y) } else { xs.near.get(x) };
            let near = || near.into_iter().flatten().filter_map(|i| bars.get(*i));
            if near().any(|b| b.stops(p, q) || (way != along_x && b.holds(p))) {
                continue;
            }
            let through = near().filter(|b| b.wall.is_some() && b.crossed(p, q)).count() as f64;
            let turned = if way == along_x { 0.0 } else { costs.elbow };
            // The piece this one ends: the one before an elbow, or the last.
            let mut short = 0.0;
            if way != along_x {
                short += tight(leg(&best, at, &point), costs);
            }
            if (nx, ny) == goal && !(way == along_x && straight(&best, at)) {
                let before = if way == along_x { leg(&best, at, &point) } else { 0.0 };
                short += tight(before + p.dist(q), costs);
            }
            let cost = cost + whole(p.dist(q) + through * costs.wall + turned + short);
            let to = (nx, ny, way);
            if best.get(&to).is_none_or(|b| cost < b.0) {
                best.insert(to, (cost, at));
                open.push(Reverse((cost + left(nx, ny), cost, to)));
            }
        }
    }
    None
}

/// What a piece of this length costs more, for want of room for its elbows.
fn tight(length: f64, costs: &Costs) -> f64 {
    // The start asks for no elbow before it.
    if length > 0.0 && length < costs.leg - SLACK_MM { 2.0 * costs.elbow } else { 0.0 }
}

/// The length run straight on so far at `at`.
// ponytail: the cheapest way to each place keeps no other length; a place per length if a better way is ever missed for it.
fn leg(best: &HashMap<Place, (u64, Place)>, mut at: Place, point: &dyn Fn(usize, usize) -> Option<Vec2>) -> f64 {
    let (end, way) = (point(at.0, at.1), at.2);
    while let Some((_, from)) = best.get(&at)
        && *from != at
        && at.2 == way
    {
        at = *from;
    }
    end.zip(point(at.0, at.1)).map_or(0.0, |(a, b)| a.dist(b))
}

/// Whether the run has not turned since its start.
fn straight(best: &HashMap<Place, (u64, Place)>, mut at: Place) -> bool {
    while let Some((_, from)) = best.get(&at)
        && *from != at
    {
        if from.2 != at.2 {
            return false;
        }
        at = *from;
    }
    true
}

fn corners(best: &HashMap<Place, (u64, Place)>, last: Place, point: &dyn Fn(usize, usize) -> Option<Vec2>) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::new();
    let mut at = last;
    loop {
        if let Some(p) = point(at.0, at.1) {
            // A point in the middle of a straight run is no corner.
            if let [.., a, b] = out[..]
                && (b - a).cross(p - b).abs() < 1e-6
            {
                out.pop();
            }
            out.push(p);
        }
        match best.get(&at) {
            Some((_, from)) if *from != at => at = *from,
            _ => break,
        }
    }
    out.reverse();
    out
}

impl Drawing {
    /// The walls of level `level` that stand at height `low`: the ends of each straight piece and its half thickness, mm.
    fn route_walls(&self, level: Option<&str>, low: f64) -> Vec<(Vec2, Vec2, f64)> {
        let mm = HvacUnits::of(self).mm_per_unit;
        let mut out = Vec::new();
        for e in self.model.iter() {
            let (EntityKind::Insert(i), Some(w)) = (&e.kind, wall_of(e)) else { continue };
            if !same_level(level, level_of(e).as_deref()) || w.units.to_units(w.height) * mm <= low {
                continue;
            }
            let place = Placement {
                insert: Vec2::new(i.insert.x, i.insert.y),
                rotation: i.rotation,
                scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
            };
            let faces = w.boundaries();
            let (Some(first), Some(last)) = (faces.first(), faces.last()) else { continue };
            let (middle, half) = ((first + last) / 2.0, (last - first).abs() / 2.0 * mm);
            let path = w.centreline();
            let n = path.len();
            for k in 0..if w.closed { n } else { n.saturating_sub(1) } {
                let (Some(&a), Some(&b)) = (path.get(k), path.get((k + 1) % n)) else { continue };
                let aside = (b - a).normalized().perp() * middle;
                out.push((place.to_world(a + aside) * mm, place.to_world(b + aside) * mm, half));
            }
        }
        out.retain(|(a, b, _)| a.dist(*b) > 1.0);
        out
    }

    /// The way of a run between two points at one height, or none when nothing leads there without meeting something.
    pub fn find_route(&self, ask: &RouteAsk) -> Option<Route> {
        let mm = HvacUnits::of(self).mm_per_unit;
        let (from, to) = (ask.from * mm, ask.to * mm);
        if !(from.is_finite() && to.is_finite()) || from.dist(to) < 1.0 {
            return None;
        }
        let on_level = |l: &Option<String>| same_level(l.as_deref(), ask.level.as_deref());
        let walls = self.route_walls(ask.level.as_deref(), ask.low_mm);
        let turn = main_direction(&walls);
        let (keep, reach) = (ask.wide_mm / 2.0 + ask.clearance_mm, REACH_MM.max(from.dist(to)));
        let (lo, hi) = (Vec2::new(from.x.min(to.x), from.y.min(to.y)), Vec2::new(from.x.max(to.x), from.y.max(to.y)));
        let around = |a: Vec2, b: Vec2| {
            a.x.max(b.x) > lo.x - reach && a.x.min(b.x) < hi.x + reach && a.y.max(b.y) > lo.y - reach && a.y.min(b.y) < hi.y + reach
        };
        let ends = [from.rotate(-turn), to.rotate(-turn)];
        let bar = |a: Vec2, b: Vec2, half: f64, wall: Option<f64>| Bar::new(a.rotate(-turn), b.rotate(-turn), half + keep, wall, ends);
        let (solids, unplaced) = self.solids();
        let at_height = |s: &Solid| {
            let low = s.low_at(s.a).min(s.low_at(s.b));
            let top = s.low_at(s.a).max(s.low_at(s.b)) + s.tall;
            low < ask.low_mm + ask.tall_mm + ask.clearance_mm && top > ask.low_mm - ask.clearance_mm
        };
        let mut bars: Vec<Bar> =
            solids.iter().filter(|s| on_level(&s.level) && around(s.a, s.b) && at_height(s)).map(|s| bar(s.a, s.b, s.half, None)).collect();
        bars.extend(walls.iter().filter(|(a, b, _)| around(*a, *b)).map(|(a, b, half)| bar(*a, *b, *half, Some(*half))));
        let costs = Costs { reach, elbow: ask.elbow_mm.max(1.0), wall: ask.wall_mm.max(0.0), leg: LEG_WIDTHS * ask.wide_mm };
        let found = search(&bars, ends, &costs)?;
        let mut through: Vec<Vec2> = Vec::new();
        for pair in found.windows(2) {
            let [p, q] = pair else { continue };
            for b in bars.iter().filter(|b| b.wall.is_some() && b.crossed(*p, *q)) {
                let at = nearest(b.a, b.b, *p, *q).1;
                // Two walls drawn end to end are one where the run passes at their joint.
                if through.iter().all(|t| t.dist(at) > b.keep) {
                    through.push(at);
                }
            }
        }
        let last = found.len().saturating_sub(1);
        let corner = |(i, p): (usize, &Vec2)| match i {
            0 => ask.from,
            i if i == last => ask.to,
            _ => p.rotate(turn) / mm,
        };
        Some(Route {
            length_mm: found.windows(2).map(|w| w[0].dist(w[1])).sum(),
            points: found.iter().enumerate().map(corner).collect(),
            walls: through.len(),
            no_altitude: unplaced.iter().filter(|(a, b, l)| on_level(l) && around(*a, *b)).count(),
        })
    }
}

/// The direction most of the walls follow, square to it included: from 0 to a quarter turn, 0 without walls.
fn main_direction(walls: &[(Vec2, Vec2, f64)]) -> f64 {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut lengths: HashMap<i64, (f64, f64)> = HashMap::new();
    for (a, b, _) in walls {
        let angle = (*b - *a).angle().rem_euclid(quarter);
        // By half degrees; the last one is the first again.
        let key = (angle.to_degrees() * 2.0).round() as i64 % 180;
        let e = lengths.entry(key).or_insert((0.0, if key == 0 && angle > quarter / 2.0 { angle - quarter } else { angle }));
        e.0 += a.dist(*b);
    }
    lengths.into_iter().max_by(|x, y| x.1.0.total_cmp(&y.1.0).then(y.0.cmp(&x.0))).map_or(0.0, |(_, (_, angle))| angle)
}
