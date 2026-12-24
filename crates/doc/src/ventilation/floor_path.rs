//! The path of the tube of a heated floor: one line that leaves the manifold, covers the floor and comes back beside itself, never crossing.
//!
//! The floor left free is cut in square cells two spacings wide. A tree joins the cells, each to its neighbour, and the tube goes round the tree: out along
//! one side, back along the other. Going and coming are side by side a spacing apart, and a line that goes round a tree cannot cross itself. A tree that winds
//! gives the spiral; one that goes to and fro gives the serpentine.
//!
//! Everything here is in millimetres, along the axes of the grid.

use std::collections::{HashMap, HashSet};

use cadcraft_geom::{Bounds2, PolyVertex, Vec2, point_in_polygon};

use super::FloorShape;

/// Kept between a tube and what the loop goes round (a fixture, a fixed cabinet, a partition, another loop's tubes), mm.
pub const TUBE_CLEAR_MM: f64 = 50.0;
/// Between the two tubes of a loop on their way from the manifold, mm.
pub const LEAD_MM: f64 = 50.0;
/// The most cells a loop is worked out on.
const MAX_CELLS: usize = 40_000;
/// Points nearer than this are one, and what is nearer than this to its limit is at it: more than what the points saved are rounded to.
const EPS: f64 = 0.5;
/// East, north, west, south: the sides of a cell, counter-clockwise.
const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

type Cell = (i32, i32);

/// A floor to cover: its outline, what the tubes keep away from, and how far they stay from the outline.
#[derive(Clone, Debug, Default)]
pub(super) struct Region {
    pub outline: Vec<Vec2>,
    pub avoid: Vec<Vec<Vec2>>,
    pub edge: f64,
}

/// Whether a segment has a point in a box.
fn meets(a: Vec2, b: Vec2, r: &Bounds2) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, v, lo, hi) in [(a.x, d.x, r.min.x, r.max.x), (a.y, d.y, r.min.y, r.max.y)] {
        if v.abs() < 1e-12 {
            if p < lo || p > hi {
                return false;
            }
        } else {
            let (u, w) = ((lo - p) / v, (hi - p) / v);
            t0 = t0.max(u.min(w));
            t1 = t1.min(u.max(w));
        }
    }
    t0 <= t1
}

fn sides(poly: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    poly.iter().copied().zip(poly.iter().copied().cycle().skip(1))
}

fn grown(r: &Bounds2, by: f64) -> Bounds2 {
    let v = Vec2::new(by - EPS, by - EPS);
    Bounds2 { min: r.min - v, max: r.max + v }
}

impl Region {
    /// Whether a box of tubes can be there: inside the outline, as far from it and from what is avoided as they stay.
    pub fn clear(&self, r: &Bounds2) -> bool {
        let c = (r.min + r.max) * 0.5;
        let (near, wide) = (grown(r, TUBE_CLEAR_MM), grown(r, self.edge));
        point_in_polygon(&self.outline, c)
            && !sides(&self.outline).any(|(a, b)| meets(a, b, &wide))
            && !self.avoid.iter().any(|p| point_in_polygon(p, c) || sides(p).any(|(a, b)| meets(a, b, &near)))
    }

    pub fn bounds(&self) -> Bounds2 {
        Bounds2::from_points(self.outline.iter().copied())
    }
}

/// The cells of a floor: `origin` is the centre of the cell (0, 0).
#[derive(Clone, Debug)]
pub(super) struct Cells {
    pub origin: Vec2,
    pub pitch: f64,
    pub free: HashSet<Cell>,
}

impl Cells {
    pub fn of(region: &Region, origin: Vec2, pitch: f64) -> Option<Cells> {
        let b = region.bounds();
        let step = 2.0 * pitch;
        let range = |lo: f64, hi: f64, o: f64| (((lo - o) / step).floor() as i64, ((hi - o) / step).ceil() as i64);
        let (x, y) = (range(b.min.x, b.max.x, origin.x), range(b.min.y, b.max.y, origin.y));
        let count = (x.1 - x.0 + 1).checked_mul(y.1 - y.0 + 1)?;
        if !b.min.is_finite() || !b.max.is_finite() || count > MAX_CELLS as i64 || x.0.abs().max(x.1.abs()).max(y.0.abs()).max(y.1.abs()) > 1_000_000
        {
            return None;
        }
        let mut cells = Cells { origin, pitch, free: HashSet::new() };
        for i in x.0..=x.1 {
            for j in y.0..=y.1 {
                let c = (i as i32, j as i32);
                if region.clear(&cells.square(c, c)) {
                    cells.free.insert(c);
                }
            }
        }
        Some(cells)
    }

    pub fn centre(&self, c: Cell) -> Vec2 {
        self.origin + Vec2::new(f64::from(c.0), f64::from(c.1)) * (2.0 * self.pitch)
    }

    /// The box of the tubes round the cells `a` and `b`, one or two neighbours.
    fn square(&self, a: Cell, b: Cell) -> Bounds2 {
        let h = Vec2::new(self.pitch, self.pitch) * 0.5;
        let (p, q) = (self.centre(a), self.centre(b));
        Bounds2 { min: Vec2::new(p.x.min(q.x), p.y.min(q.y)) - h, max: Vec2::new(p.x.max(q.x), p.y.max(q.y)) + h }
    }

    /// The area the tubes heat, m²: that of the cells.
    pub fn area_m2(&self, cells: usize) -> f64 {
        cells as f64 * (2.0 * self.pitch / 1000.0).powi(2)
    }
}

/// The grid that covers the most of `region`, its cells at one of the places `step` apart from `near`.
pub(super) fn best_cells(region: &Region, pitch: f64, near: Vec2, step: f64) -> Option<Cells> {
    let n = ((2.0 * pitch / step).round() as i32).clamp(1, 8);
    let mut best: Option<Cells> = None;
    for k in 0..n * n {
        let at = near + Vec2::new(f64::from(k % n), f64::from(k / n)) * step;
        let cells = Cells::of(region, at, pitch)?;
        if best.as_ref().is_none_or(|b| cells.free.len() > b.free.len()) {
            best = Some(cells);
        }
    }
    best
}

fn towards(c: Cell, side: usize) -> Cell {
    let (dx, dy) = SIDES[side % 4];
    (c.0 + dx, c.1 + dy)
}

/// The sides of each cell the tree goes on by, the tree starting at `root`, entered through its side `from`.
fn tree(region: &Region, cells: &Cells, root: Cell, from: usize, shape: FloorShape) -> HashMap<Cell, [bool; 4]> {
    let b = region.bounds();
    // The serpentine goes to and fro along the longer way.
    let along = if b.width() >= b.height() { 0 } else { 1 };
    let mut joined: HashMap<Cell, [bool; 4]> = HashMap::from([(root, [false; 4])]);
    let mut across = (along + 1) % 4;
    let mut stack = vec![(root, (from + 2) % 4)];
    while let Some(&(c, heading)) = stack.last() {
        let order: [usize; 4] = match shape {
            // The wall on the right all the way: it winds inwards.
            FloorShape::Spiral => [heading + 3, heading, heading + 1, heading + 2],
            FloorShape::Serpentine if heading % 2 == along => [heading, heading + 2, across, across + 2],
            FloorShape::Serpentine => [along, along + 2, across, across + 2],
        };
        let next = order.into_iter().map(|s| s % 4).find(|s| {
            let n = towards(c, *s);
            !(c == root && *s == from) && cells.free.contains(&n) && !joined.contains_key(&n) && region.clear(&cells.square(c, n))
        });
        match next {
            Some(s) => {
                if let Some(j) = joined.get_mut(&c) {
                    j[s] = true;
                }
                if s % 2 != along {
                    across = s;
                }
                let n = towards(c, s);
                joined.insert(n, [false; 4]);
                stack.push((n, s));
            }
            None => {
                stack.pop();
            }
        }
    }
    joined
}

/// The line round the tree, from the side `from` of `root` back to it: the corners of the cells, counter-clockwise.
fn round(cells: &Cells, joined: &HashMap<Cell, [bool; 4]>, root: Cell, from: usize) -> Vec<Vec2> {
    // The corner of a cell between its sides `s` and `s + 1`.
    let corner = |c: Cell, s: usize| {
        let ((ax, ay), (bx, by)) = (SIDES[s % 4], SIDES[(s + 1) % 4]);
        cells.centre(c) + Vec2::new(f64::from(ax + bx), f64::from(ay + by)) * (cells.pitch / 2.0)
    };
    let mut out = Vec::new();
    // A cell, the side it was entered by, and how many of its other sides are done.
    let mut stack = vec![(root, from, 0usize)];
    while let Some((c, came, done)) = stack.pop() {
        if done < 4 {
            // The first corner is where the tube comes in; the last one is after the third side.
            out.push(corner(c, came + done));
        }
        if done >= 3 {
            continue;
        }
        stack.push((c, came, done + 1));
        let side = (came + done + 1) % 4;
        if joined.get(&c).is_some_and(|j| j[side]) {
            stack.push((towards(c, side), (side + 2) % 4, 0));
        }
    }
    out
}

/// `lead` moved `by` to its right.
pub(super) fn beside(lead: &[Vec2], by: f64) -> Vec<Vec2> {
    let dirs: Vec<Vec2> = lead.windows(2).map(|w| (w[1] - w[0]).normalized()).collect();
    let right = |d: Vec2| Vec2::new(d.y, -d.x);
    lead.iter()
        .enumerate()
        .map(|(k, p)| {
            let (before, after) = (k.checked_sub(1).and_then(|k| dirs.get(k)), dirs.get(k));
            match (before.or(after), after.or(before)) {
                (Some(a), Some(b)) => {
                    let (n, m) = (right(*a), right(*b));
                    *p + (n + m) * (by / (1.0 + n.dot(m)).max(0.2))
                }
                _ => *p,
            }
        })
        .collect()
}

/// A tube laid: its corners, still sharp, and the cells it heats.
pub(super) struct Laid {
    pub corners: Vec<Vec2>,
    pub cells: usize,
}

/// The tube of `region`, spaced `pitch`, that comes from the manifold along `lead` (its last point is the centre of the first cell); `None` when
/// nothing fits.
pub(super) fn lay(region: &Region, pitch: f64, lead: &[Vec2], shape: FloorShape) -> Option<Laid> {
    let mut cells = match lead.last() {
        Some(at) => Cells::of(region, *at, pitch)?,
        None => best_cells(region, pitch, region.bounds().min, pitch / 2.0)?,
    };
    let (root, from) = match lead {
        [.., a, b] => {
            let d = *b - *a;
            (
                (0, 0),
                if d.x.abs() >= d.y.abs() {
                    if d.x > 0.0 { 2 } else { 0 }
                } else if d.y > 0.0 {
                    3
                } else {
                    1
                },
            )
        }
        [_] => ((0, 0), 2),
        [] => (cells.free.iter().copied().min()?, 2),
    };
    // The way from the manifold is kept clear of the loop itself, but for the cell it ends in.
    let keep = LEAD_MM / 2.0 + TUBE_CLEAR_MM;
    let on_lead: Vec<Cell> = cells
        .free
        .iter()
        .copied()
        .filter(|c| *c != root && lead.windows(2).any(|w| meets(w[0], w[1], &grown(&cells.square(*c, *c), keep))))
        .collect();
    for c in on_lead {
        cells.free.remove(&c);
    }
    if !cells.free.contains(&root) {
        return None;
    }
    let joined = tree(region, &cells, root, from, shape);
    let inside = round(&cells, &joined, root, from);
    // The way there on the right, the loop, the way back on the left; both ways end on the side of the first cell.
    let (dx, dy) = SIDES[from];
    let out_of = Vec2::new(f64::from(dx), f64::from(dy));
    let gate = cells.centre(root) + out_of * (pitch / 2.0);
    let mut way = lead.to_vec();
    way.pop();
    if way.is_empty() {
        way.push(gate + out_of * (pitch / 2.0));
    }
    way.push(gate);
    let half = LEAD_MM.min(pitch) / 2.0;
    let mut corners = beside(&way, half);
    corners.extend(inside);
    corners.extend(beside(&way, -half).into_iter().rev());
    Some(Laid { corners: straight(corners), cells: joined.len() })
}

/// Without the points that are twice or in the middle of a straight line.
fn straight(points: Vec<Vec2>) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|q| q.dist(p) < EPS) {
            continue;
        }
        if let [.., a, b] = out[..]
            && (b - a).normalized().cross((p - b).normalized()).abs() < 1e-9
            && (b - a).dot(p - b) > 0.0
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

/// The line through `corners`, its bends rounded to `radius` where the straights beside them are long enough, and its length.
pub(super) fn bent(corners: &[Vec2], radius: f64) -> (Vec<PolyVertex>, f64) {
    let last = corners.len().saturating_sub(1);
    let mut out = Vec::with_capacity(2 * corners.len());
    let mut length = 0.0;
    let mut at: Option<Vec2> = None;
    for (k, p) in corners.iter().enumerate() {
        let (mut first, mut second, mut bulge) = (*p, *p, 0.0);
        if k > 0 && k < last {
            let (a, b) = (*p - corners[k - 1], corners[k + 1] - *p);
            // Half of a straight at the most, all of it at the two ends of the tube.
            let room = |v: Vec2, end: bool| if end { v.len() } else { v.len() / 2.0 };
            let turn = a.cross(b).atan2(a.dot(b));
            let half = (turn.abs() / 2.0).tan();
            let cut = (radius * half).min(room(a, k == 1)).min(room(b, k + 1 == last));
            if cut > EPS && half.is_finite() && half < 1.0e3 {
                (first, second) = (*p - a.normalized() * cut, *p + b.normalized() * cut);
                bulge = (turn / 4.0).tan();
                length += cut / half * turn.abs();
            }
        }
        length += at.map_or(0.0, |q| q.dist(first));
        out.push(PolyVertex { p: first, bulge, start_width: 0.0, end_width: 0.0 });
        if second != first {
            out.push(PolyVertex { p: second, bulge: 0.0, start_width: 0.0, end_width: 0.0 });
        }
        at = Some(second);
    }
    (out, length)
}
