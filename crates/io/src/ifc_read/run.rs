//! The straight runs of a network: where the axis of a duct or a pipe goes and what its section is, found in the points of its shape.

use cadcraft_geom::Vec2;

use super::shape::{P3, Piece, area, cross, dot, hull, unit};

/// How far from the plane of an end its points may be, for the length of the run.
const FLAT: f64 = 2e-3;
/// Less of the box round a section than this, and it is no rectangle; a circle fills π/4 of it.
const FULL: f64 = 0.985;
/// How upright a run is for it to be a riser: more than this up for 1 along.
const RISER: f64 = 0.6;
/// The most corners one end of a run is looked at with.
const MAX_CORNERS: usize = 20_000;

/// A straight run, in the units of its points.
#[derive(Clone, Debug)]
pub struct Run {
    /// The two ends of its axis.
    pub ends: [P3; 2],
    /// Its size across, level, and its height; the same for a round one.
    pub wide: f64,
    pub tall: f64,
    pub round: bool,
}

fn minus(a: P3, b: P3) -> P3 {
    std::array::from_fn(|i| a[i] - b[i])
}

pub fn plan(p: P3) -> Vec2 {
    Vec2::new(p[0], p[1])
}

impl Run {
    pub fn is_riser(&self) -> bool {
        let d = minus(self.ends[1], self.ends[0]);
        d[2].abs() > RISER * d[0].hypot(d[1])
    }

    /// The run `piece` is; `None` when it bends, tapers, or has a section that is neither a circle nor a rectangle standing straight. A box is a run
    /// three ways: `ports`, the points the network joins it by, say which, else it is the longest.
    pub fn of(piece: &Piece, ports: &[P3]) -> Option<Run> {
        let points = piece.cloud.as_slice();
        if !(6..=MAX_CORNERS).contains(&points.len()) || points.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let drawn = piece.way.and_then(unit).and_then(|way| section(points, way));
        if let Some(run) = drawn.clone().filter(|r| r.round) {
            return Some(run);
        }
        let around = hull(points.iter().map(|p| plan(*p)).collect());
        let sides = around.iter().zip(around.iter().cycle().skip(1)).map(|(a, b)| [b.x - a.x, b.y - a.y, 0.0]);
        // The longest side of what it covers, or the way across it, is the way of a level run; the spread of its points, that of any other.
        let longest = sides.max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b))).unwrap_or_default();
        let mut ways = vec![longest, [-longest[1], longest[0], 0.0]];
        ways.push(spread(points));
        ways.push([0.0, 0.0, 1.0]);
        let found: Vec<Run> = ways.into_iter().filter_map(unit).filter_map(|w| section(points, w)).chain(drawn).collect();
        let joined = |r: &Run| {
            let near = 0.02 * r.length();
            r.ends.iter().all(|e| ports.iter().any(|p| (0..3).all(|i| (p[i] - e[i]).abs() <= near)))
        };
        let by_ports = found.iter().find(|r| joined(r)).cloned();
        by_ports.or_else(|| found.into_iter().max_by(|a, b| a.length().total_cmp(&b.length())))
    }

    pub fn length(&self) -> f64 {
        let d = minus(self.ends[1], self.ends[0]);
        dot(d, d).sqrt()
    }
}

/// The direction points spread most along.
fn spread(points: &[P3]) -> P3 {
    let n = points.len() as f64;
    let middle: P3 = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
    let mut m = [[0.0; 3]; 3];
    for p in points {
        let d = minus(*p, middle);
        for (row, x) in m.iter_mut().zip(d) {
            row.iter_mut().zip(d).for_each(|(v, y)| *v += x * y);
        }
    }
    let mut way = [0.577, 0.578, 0.576];
    for _ in 0..60 {
        way = unit(m.map(|row| dot(row, way))).unwrap_or(way);
    }
    way
}

/// The circle a ring of points is on, by three of them far apart: the box of a circle drawn with straight sides is a little small.
fn circle(ring: &[Vec2]) -> Option<(Vec2, f64)> {
    let at = |k: usize| ring.get(k * ring.len() / 3).copied();
    let (o, b, c) = (at(0)?, at(1)? - at(0)?, at(2)? - at(0)?);
    let twice = 2.0 * b.cross(c);
    let from = Vec2::new(c.y * b.dot(b) - b.y * c.dot(c), b.x * c.dot(c) - c.x * b.dot(b)) / twice;
    from.is_finite().then(|| (o + from, from.len()))
}

/// The run along `way` these points make: all of them on its two ends, one the same as the other.
fn section(points: &[P3], way: P3) -> Option<Run> {
    let (low, high) = points.iter().map(|p| dot(*p, way)).fold((f64::MAX, f64::MIN), |r, t| (r.0.min(t), r.1.max(t)));
    let length = high - low;
    // Level across, and up as much as the run lets it.
    let across = unit(cross([0.0, 0.0, 1.0], way)).unwrap_or([1.0, 0.0, 0.0]);
    let up = cross(way, across);
    let mut ends = [Vec::new(), Vec::new()];
    for p in points {
        let t = dot(*p, way);
        let near = FLAT * length;
        let end = if t - low <= near {
            ends.first_mut()
        } else if high - t <= near {
            ends.last_mut()
        } else {
            None
        }?;
        end.push(Vec2::new(dot(*p, across), dot(*p, up)));
    }
    let boxes = ends.each_ref().map(|e| cadcraft_geom::Bounds2::from_points(e.iter().copied()));
    let [a, b] = boxes;
    let size = a.max - a.min;
    let same = 0.01 * size.x.max(size.y);
    if !(size.x > 0.0 && size.y > 0.0 && a.min.dist(b.min) <= same && a.max.dist(b.max) <= same) {
        return None;
    }
    let corners = hull(ends.first()?.clone());
    let filled = area(&corners) / (size.x * size.y);
    let round = corners.len() >= 8 && (size.x - size.y).abs() <= 0.02 * size.x && (0.68..=0.8).contains(&filled);
    if !round && filled < FULL {
        return None;
    }
    let (middle, size) = match circle(&corners).filter(|_| round) {
        Some((centre, radius)) => (centre, Vec2::new(2.0 * radius, 2.0 * radius)),
        None => ((a.min + a.max) / 2.0, size),
    };
    let at = |t: f64| -> P3 { std::array::from_fn(|i| way[i] * t + across[i] * middle.x + up[i] * middle.y) };
    Some(Run { ends: [at(low), at(high)], wide: size.x, tall: size.y, round })
}

/// Brings the ends of the runs together where a fitting (`low`, `high`: the box round it) stands between them: to where their axes cross, else to the
/// middle of the two ends that face each other. `None` for a run that is no longer there.
pub fn join(runs: &mut [Run], (low, high): (P3, P3)) {
    let size = minus(high, low);
    let reach = dot(size, size).sqrt();
    let slack = 0.02 * reach;
    let inside = |p: P3| (0..3).all(|i| p[i] >= low[i] - slack && p[i] <= high[i] + slack);
    let mut met: Vec<(usize, usize)> = Vec::new();
    for (k, r) in runs.iter().enumerate() {
        // The nearer end only: a run shorter than its fitting has both in it.
        let centre: P3 = std::array::from_fn(|i| (low[i] + high[i]) / 2.0);
        let far = |p: P3| dot(minus(p, centre), minus(p, centre));
        let end = usize::from(far(r.ends[1]) < far(r.ends[0]));
        if inside(r.ends[end]) {
            met.push((k, end));
        }
    }
    let line = |r: &Run| (plan(r.ends[0]), (plan(r.ends[1]) - plan(r.ends[0])).normalized());
    let crossing = |a: &Run, b: &Run| -> Option<Vec2> {
        let ((p, u), (q, v)) = (line(a), line(b));
        let c = u.cross(v);
        (c.abs() > 0.1).then(|| p + u * ((q - p).cross(v) / c))
    };
    let mut pairs = met.iter().enumerate().flat_map(|(i, a)| met.iter().skip(i + 1).map(move |b| (*a, *b)));
    // A run that goes up from there is met where it stands.
    let riser = met.iter().find_map(|(k, _)| runs.get(*k).filter(|r| r.is_riser()).map(|r| plan(r.ends[0])));
    let mut corner = riser.or_else(|| pairs.find_map(|((a, _), (b, _))| crossing(runs.get(a)?, runs.get(b)?)));
    if corner.is_none() {
        corner = match met.as_slice() {
            // A tap: its run stops at the side of the one it leaves.
            [(k, _)] => {
                let own = runs.get(*k).cloned();
                own.and_then(|own| {
                    let through = runs.iter().enumerate().filter(|(j, r)| j != k && !r.is_riser());
                    let near = through.filter_map(|(_, r)| {
                        let x = crossing(&own, r)?;
                        let (p, u) = line(r);
                        let t = (x - p).dot(u);
                        let z = r.ends[0][2] + (r.ends[1][2] - r.ends[0][2]) * t / plan(r.ends[0]).dist(plan(r.ends[1]));
                        let on = t > 0.0 && t < plan(r.ends[0]).dist(plan(r.ends[1]));
                        let end = plan(own.ends[met.first()?.1]);
                        (on && (z - own.ends[0][2]).abs() <= r.tall && x.dist(end) <= reach + r.wide).then_some((x.dist(end), x))
                    });
                    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
                })
            }
            [(a, i), (b, j), ..] => runs.get(*a).zip(runs.get(*b)).map(|(a, b)| plan(a.ends[*i]).mid(plan(b.ends[*j]))),
            [] => None,
        };
    }
    let Some(corner) = corner else { return };
    for (k, end) in met {
        let Some(r) = runs.get_mut(k).filter(|r| !r.is_riser()) else { continue };
        let (from, way) = line(r);
        let to = from + way * (corner - from).dot(way);
        let (moved, kept) = (plan(r.ends[end]), plan(r.ends[1 - end]));
        // Never past its other end, nor further than the fitting takes.
        if to.dist(moved) <= 1.5 * reach && (to - kept).dot(moved - kept) > 0.0 {
            let rise = (r.ends[end][2] - r.ends[1 - end][2]) / moved.dist(kept);
            let z = r.ends[1 - end][2] + rise * to.dist(kept);
            r.ends[end] = [to.x, to.y, z];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(cloud: Vec<P3>) -> Piece {
        Piece { outline: Vec::new(), holes: Vec::new(), low: 0.0, high: 0.0, upright: false, foot: None, rise: None, slope: None, cloud, way: None }
    }

    fn tube(a: P3, b: P3, radius: f64) -> Vec<P3> {
        let way = unit(minus(b, a)).unwrap();
        let u = unit(cross([0.0, 0.0, 1.0], way)).unwrap_or([1.0, 0.0, 0.0]);
        let v = cross(way, u);
        let ring = move |c: P3| {
            (0..12)
                .map(move |k| (f64::from(k) * std::f64::consts::TAU / 12.0).sin_cos())
                .map(move |(s, k)| std::array::from_fn(|i| c[i] + (u[i] * k + v[i] * s) * radius))
        };
        ring(a).chain(ring(b)).collect()
    }

    #[test]
    fn a_straight_tube_or_box_is_a_run_whatever_its_way_and_a_cone_is_not() {
        for (a, b) in [
            ([0.0, 0.0, 3.0], [4.0, 3.0, 3.0]),
            ([1.0, 1.0, 0.0], [1.0, 1.0, 3.0]),
            ([0.0, 0.0, 3.0], [0.0, 0.1, 3.0]),
            ([2.0, 0.0, 1.0], [7.0, 0.0, 1.1]),
        ] {
            let r = Run::of(&piece(tube(a, b, 0.1)), &[]).expect("a run");
            assert!(r.round && (r.wide - 0.2).abs() < 0.01, "{r:?}");
            let far = |p: P3, q: P3| dot(minus(p, q), minus(p, q)).sqrt();
            assert!(far(r.ends[0], a).min(far(r.ends[1], a)) < 1e-3 && far(r.ends[0], b).min(far(r.ends[1], b)) < 1e-3, "{r:?}");
        }
        let mut cone = tube([0.0, 0.0, 3.0], [2.0, 0.0, 3.0], 0.1);
        cone.truncate(12);
        cone.extend(tube([0.0, 0.0, 3.0], [2.0, 0.0, 3.0], 0.2).split_off(12));
        assert!(Run::of(&piece(cone), &[]).is_none());
    }

    #[test]
    fn a_box_goes_the_way_its_ports_say_else_its_longest_way() {
        let corners = |z: f64| [[0.0, 0.0, z], [0.3, 0.0, z], [0.3, 0.8, z], [0.0, 0.8, z]];
        let short = piece(corners(3.0).into_iter().chain(corners(3.2)).collect());
        let long = Run::of(&short, &[]).expect("a run");
        let said = Run::of(&short, &[[0.0, 0.4, 3.1], [0.3, 0.4, 3.1]]).expect("a run");
        assert!(long.length() > said.length() && said.wide > said.length() && !said.is_riser(), "{long:?} {said:?}");
    }

    #[test]
    fn an_elbow_brings_two_runs_to_the_crossing_of_their_axes() {
        let run = |a: P3, b: P3| Run { ends: [a, b], wide: 0.2, tall: 0.2, round: true };
        let mut runs = [run([0.0, 0.0, 3.0], [4.7, 0.0, 3.0]), run([5.0, 0.3, 3.0], [5.0, 4.0, 3.0])];
        join(&mut runs, ([4.7, -0.1, 2.9], [5.1, 0.3, 3.1]));
        assert!(plan(runs[0].ends[1]).dist(Vec2::new(5.0, 0.0)) < 1e-9 && plan(runs[1].ends[0]).dist(Vec2::new(5.0, 0.0)) < 1e-9, "{runs:?}");
    }
}
