//! The façades of a storey: which faces of its walls look outside, how large they are and what the
//! doors and windows take off them, by the way they face. A curtain wall is all glass: it counts as an
//! opening as large as itself. The walls are filled on a grid and the
//! outside is what can be reached from the edge without crossing one.

use cadcraft_doc::{Drawing, EntityKind, HvacUnits, curtain_of, wall_of};
use cadcraft_geom::Vec2;

use crate::scene::{openings_of, wall_pieces, wall_place};

/// The faces of the walls looking one way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facade {
    /// Outwards, on the plan.
    pub normal: Vec2,
    pub gross_m2: f64,
    pub openings_m2: f64,
}

/// The façades of a drawing's walls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facades {
    pub faces: Vec<Facade>,
    /// The ground the outer walls take with what is inside them, m²; the walls alone when they close nothing.
    pub footprint_m2: f64,
    /// Whether the walls close something: with a gap in the outer walls, the inside counts as outside.
    pub closed: bool,
}

/// Size of a cell of the grid, mm, and the most cells: past it the cells are larger.
const CELL_MM: f64 = 50.0;
const MAX_CELLS: f64 = 4_000_000.0;
/// Steps a wall is followed by, at most.
const MAX_STEPS: f64 = 20_000.0;

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Free,
    Wall,
    Outside,
}

pub(crate) struct Grid {
    lo: Vec2,
    size: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl Grid {
    /// The ground `quads` (walls) take, on cells `cell` wide or more, and what is outside them; `None` with no wall.
    pub(crate) fn of(quads: &[[Vec2; 4]], cell: f64) -> Option<Grid> {
        let corners = || quads.iter().flatten().copied().filter(|p| p.is_finite());
        let first = corners().next()?;
        let (lo, hi) =
            corners().fold((first, first), |(lo, hi), p| (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y))));
        let (dx, dy) = (hi.x - lo.x, hi.y - lo.y);
        // Neither too many cells in all, nor along one side of a long thin plan.
        let size = cell.max((dx * dy / MAX_CELLS).sqrt()).max(dx.max(dy) / MAX_CELLS * 8.0);
        let (cols, rows) = ((dx / size).ceil() as usize + 6, (dy / size).ceil() as usize + 6);
        let mut g = Grid { lo: lo - Vec2::new(3.0 * size, 3.0 * size), size, cols, rows, cells: vec![Cell::Free; cols * rows] };
        quads.iter().filter(|q| q.iter().all(|p| p.is_finite())).for_each(|q| g.fill(*q));
        g.flood();
        Some(g)
    }

    /// Whether the walls close something.
    pub(crate) fn closed(&self) -> bool {
        self.cells.contains(&Cell::Free)
    }

    fn at(&self, p: Vec2) -> Option<usize> {
        let (x, y) = (((p.x - self.lo.x) / self.size).floor(), ((p.y - self.lo.y) / self.size).floor());
        (x >= 0.0 && y >= 0.0 && x < self.cols as f64 && y < self.rows as f64).then(|| y as usize * self.cols + x as usize)
    }

    /// Past the grid is outside.
    pub(crate) fn outside(&self, p: Vec2) -> bool {
        self.at(p).is_none_or(|i| self.cells[i] == Cell::Outside)
    }

    /// The part (0 to 1) of the face from `a` to `b` that looks outside along `normal`.
    pub(crate) fn seen(&self, a: Vec2, b: Vec2, normal: Vec2) -> f64 {
        let n = (a.dist(b) / self.size).ceil().clamp(1.0, MAX_STEPS) as usize;
        let out = |k: usize| self.outside(a + (b - a) * ((k as f64 + 0.5) / n as f64) + normal * (1.6 * self.size));
        (0..n).filter(|k| out(*k)).count() as f64 / n as f64
    }

    /// Marks the cells a quadrilateral covers, in thin steps along it so that no wall leaks.
    fn fill(&mut self, [s0, e0, e1, s1]: [Vec2; 4]) {
        let steps = |a: f64| (a / self.size * 2.0).ceil().clamp(1.0, MAX_STEPS) as usize;
        let (n, m) = (steps(s0.dist(e0).max(s1.dist(e1))), steps(s0.dist(s1).max(e0.dist(e1))));
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (a, b) = (s0 + (e0 - s0) * t, s1 + (e1 - s1) * t);
            for j in 0..=m {
                if let Some(k) = self.at(a + (b - a) * (j as f64 / m as f64)) {
                    self.cells[k] = Cell::Wall;
                }
            }
        }
    }

    /// What can be reached from the edge is outside.
    fn flood(&mut self) {
        let (w, h) = (self.cols, self.rows);
        let mut todo: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
        while let Some(k) = todo.pop() {
            if self.cells[k] != Cell::Free {
                continue;
            }
            self.cells[k] = Cell::Outside;
            let (x, y) = (k % w, k / w);
            todo.extend(
                [(x > 0).then(|| k - 1), (x + 1 < w).then_some(k + 1), (y > 0).then(|| k - w), (y + 1 < h).then_some(k + w)].into_iter().flatten(),
            );
        }
    }
}

/// The façades of the walls of `d`'s model space, all taken as one storey.
pub fn facades(d: &Drawing) -> Facades {
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
    let mut walls = Vec::new();
    // The curtain walls: the quadrilateral each piece covers, and its height (drawing units).
    let mut glass: Vec<([Vec2; 4], f64)> = Vec::new();
    for e in d.model.iter() {
        if let (EntityKind::Insert(i), Some(w)) = (&e.kind, wall_of(e)) {
            let place = wall_place(i);
            let pieces = wall_pieces(&w, &place);
            if pieces.iter().all(|p| p.quad.iter().all(|q| q.is_finite())) {
                walls.push((e.handle, w, place, pieces));
            }
        }
    }
    for e in d.model.iter() {
        let (EntityKind::Insert(i), Some(c)) = (&e.kind, curtain_of(e)) else { continue };
        let place = wall_place(i);
        let path: Vec<Vec2> = c.path.iter().map(|p| place.to_world(*p)).filter(|p| p.is_finite()).collect();
        for w in path.windows(2).filter(|w| w[0].dist(w[1]) > 1e-9) {
            let side = ((w[1] - w[0]) / w[0].dist(w[1])).perp() * (c.depth_mm / mm / 2.0);
            glass.push(([w[0] + side, w[1] + side, w[1] - side, w[0] - side], c.height_mm / mm));
        }
    }
    let quads: Vec<[Vec2; 4]> = walls.iter().flat_map(|w| &w.3).map(|p| p.quad).chain(glass.iter().map(|q| q.0)).collect();
    let Some(g) = Grid::of(&quads, CELL_MM / mm) else { return Facades::default() };
    let size = g.size;
    let m2 = mm * mm / 1.0e6;
    let inside = g.cells.iter().filter(|c| **c != Cell::Outside).count() as f64;
    let mut out = Facades { footprint_m2: inside * size * size * m2, closed: g.closed(), ..Facades::default() };
    // How long the faces that look outside are, all together.
    let mut around = 0.0;
    for (h, w, place, pieces) in &walls {
        let top = w.units.to_units(w.height);
        let path: Vec<Vec2> = w.centreline().iter().map(|p| place.to_world(*p)).collect();
        let openings = openings_of(d, *h, w, &path);
        for p in pieces {
            let across = p.dir.perp();
            for (a, b) in [(p.quad[0], p.quad[1]), (p.quad[3], p.quad[2])] {
                // Outwards: from the middle of the piece to this face.
                let centre = p.quad.iter().fold(Vec2::ZERO, |s, q| s + *q) / 4.0;
                let normal = if (a - centre).dot(across) >= 0.0 { across } else { across * -1.0 };
                let len = a.dist(b);
                let looks_out = |q: Vec2| g.outside(q + normal * (1.6 * size));
                let seen = g.seen(a, b, normal);
                if seen <= 0.0 {
                    continue;
                }
                let cut: f64 = openings
                    .iter()
                    .filter(|o| o.0 == p.seg)
                    .filter(|o| {
                        let on_line = p.a + p.dir * ((o.1 + o.2) / 2.0);
                        looks_out(on_line + across * (a - p.a).dot(across))
                    })
                    .map(|o| (o.2 - o.1).max(0.0) * (o.4.min(top) - o.3.max(0.0)).max(0.0))
                    .sum();
                around += seen * len;
                let (gross, taken) = (seen * len * top * m2, cut * m2);
                out.count(normal, gross, taken);
            }
        }
    }
    for ([s0, e0, e1, s1], top) in glass {
        for (a, b, other) in [(s0, e0, s1), (s1, e1, s0)] {
            let normal = (a - other) / a.dist(other).max(1e-300);
            let seen = g.seen(a, b, normal) * a.dist(b);
            around += seen;
            let area = seen * top * m2;
            if area > 0.0 {
                out.count(normal, area, area);
            }
        }
    }
    // A cell a wall only touches is counted whole: half a cell too much along the outer faces.
    out.footprint_m2 = (out.footprint_m2 - around * size / 2.0 * m2).max(0.0);
    out
}

impl Facades {
    /// Adds a face looking along `normal`.
    fn count(&mut self, normal: Vec2, gross: f64, taken: f64) {
        match self.faces.iter_mut().find(|f| f.normal.dot(normal) > 0.9998) {
            Some(f) => (f.gross_m2, f.openings_m2) = (f.gross_m2 + gross, f.openings_m2 + taken),
            None => self.faces.push(Facade { normal, gross_m2: gross, openings_m2: taken }),
        }
    }
}
