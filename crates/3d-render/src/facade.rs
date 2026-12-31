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

/// The way most of the walls run, within 45° of the X axis: a building is seldom square to its drawing.
pub(crate) fn way_of<'a>(quads: impl Iterator<Item = &'a [Vec2; 4]>) -> Vec2 {
    // Four times the angle is the same for the two directions of a square corner.
    let sides = quads.flat_map(|q| [(q[0], q[1]), (q[3], q[2])]).map(|(a, b)| b - a).filter(|d| d.is_finite());
    let (x, y) = sides.fold((0.0, 0.0), |(x, y), d| {
        let (s, c) = (4.0 * d.y.atan2(d.x)).sin_cos();
        (x + d.len() * c, y + d.len() * s)
    });
    let turn = f64::atan2(y, x) / 4.0;
    if turn.abs() > 1e-6 { Vec2::new(turn.cos(), turn.sin()) } else { Vec2::new(1.0, 0.0) }
}

/// Its rows run along `way`; `lo` and the points of [`Grid::at`] are in that frame.
pub(crate) struct Grid {
    way: Vec2,
    lo: Vec2,
    size: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl Grid {
    /// The ground `quads` (walls) take, on cells `cell` wide or more, and what is outside them; `None` with no wall.
    pub(crate) fn of(quads: &[[Vec2; 4]], cell: f64) -> Option<Grid> {
        Grid::with_margin(quads, cell, 0.0)
    }

    /// [`Grid::of`] with every gap up to `gap` wide taken as shut (a window that was not recognised),
    /// where that encloses much more than the walls alone do.
    pub(crate) fn shut(quads: &[[Vec2; 4]], cell: f64, gap: f64) -> Option<Grid> {
        Some(Grid::with_margin(quads, cell, gap)?.shutting(gap))
    }

    fn with_margin(quads: &[[Vec2; 4]], cell: f64, margin: f64) -> Option<Grid> {
        let way = way_of(quads.iter());
        let quads: Vec<[Vec2; 4]> = quads.iter().map(|q| q.map(|p| Vec2::new(p.dot(way), p.dot(way.perp())))).collect();
        let corners = || quads.iter().flatten().copied().filter(|p| p.is_finite());
        let first = corners().next()?;
        let (lo, hi) =
            corners().fold((first, first), |(lo, hi), p| (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y))));
        let (dx, dy) = (hi.x - lo.x, hi.y - lo.y);
        // Neither too many cells in all, nor along one side of a long thin plan.
        let size = cell.max((dx * dy / MAX_CELLS).sqrt()).max(dx.max(dy) / MAX_CELLS * 8.0);
        let edge = 3 + (margin / size).ceil().clamp(0.0, 1000.0) as usize;
        let (cols, rows) = ((dx / size).ceil() as usize + 2 * edge, (dy / size).ceil() as usize + 2 * edge);
        let mut g = Grid { way, lo: lo - Vec2::new(1.0, 1.0) * (edge as f64 * size), size, cols, rows, cells: vec![Cell::Free; cols * rows] };
        quads.iter().filter(|q| q.iter().all(|p| p.is_finite())).for_each(|q| g.fill(*q));
        g.flood();
        Some(g)
    }

    /// Whether the walls close something.
    pub(crate) fn closed(&self) -> bool {
        self.cells.contains(&Cell::Free)
    }

    fn shutting(self, gap: f64) -> Grid {
        let reach = (gap / 2.0 / self.size) as f32;
        let walls = self.steps_from(|c| c == Cell::Wall);
        // Outside is where a disc as wide as the gap can come from the edge without touching a wall.
        let cells = walls.iter().map(|d| if *d > reach { Cell::Free } else { Cell::Wall }).collect();
        let mut disc = Grid { cells, ..self };
        disc.flood();
        let away = disc.steps_from(|c| c == Cell::Outside);
        let cells = self.cells.iter().zip(&away).map(|(c, d)| if *c == Cell::Outside && *d > reach + 1.0 { Cell::Free } else { *c });
        let mut shut = Grid { cells: cells.collect(), ..self };
        shut.drop_corners(&self.cells, &walls, reach * 0.35);
        let free = |g: &Grid| g.cells.iter().filter(|c| **c == Cell::Free).count();
        if free(&self) * 5 >= free(&shut) * 4 { self } else { shut }
    }

    /// How many cells each cell is from the nearest one `of` is true for.
    fn steps_from(&self, of: impl Fn(Cell) -> bool) -> Vec<f32> {
        let w = self.cols;
        let mut d: Vec<f32> = self.cells.iter().map(|c| if of(*c) { 0.0 } else { f32::MAX }).collect();
        // Down then up, each cell from the neighbours already done. The edge rows and columns stay clear of walls.
        let slant = std::f32::consts::SQRT_2;
        for i in w + 1..d.len() {
            d[i] = d[i].min(d[i - 1] + 1.0).min(d[i - w] + 1.0).min(d[i - w - 1] + slant).min(d[i - w + 1] + slant);
        }
        for i in (0..d.len().saturating_sub(w + 1)).rev() {
            d[i] = d[i].min(d[i + 1] + 1.0).min(d[i + w] + 1.0).min(d[i + w + 1] + slant).min(d[i + w - 1] + slant);
        }
        d
    }

    /// Gives back to the outside what the disc of [`Grid::shut`] only missed because it cannot reach into a corner:
    /// the parts that were outside `before` and are never `deep` cells from a wall.
    fn drop_corners(&mut self, before: &[Cell], walls: &[f32], deep: f32) {
        let mut done = vec![false; self.cells.len()];
        for start in 0..self.cells.len() {
            if done[start] || self.cells[start] != Cell::Free {
                continue;
            }
            done[start] = true;
            let (mut part, mut k) = (vec![start], 0);
            while let Some(&i) = part.get(k) {
                k += 1;
                for n in [i.wrapping_sub(1), i + 1, i.wrapping_sub(self.cols), i + self.cols] {
                    if self.cells.get(n) == Some(&Cell::Free) && !done[n] {
                        done[n] = true;
                        part.push(n);
                    }
                }
            }
            if part.iter().all(|i| before[*i] == Cell::Outside && walls[*i] < deep) {
                part.iter().for_each(|i| self.cells[*i] = Cell::Outside);
            }
        }
    }

    /// Whether neither a cell nor one beside it is outside.
    fn covered(&self, x: usize, y: usize) -> bool {
        let near = |v: usize, most: usize| v.saturating_sub(1)..(v + 2).min(most);
        near(y, self.rows).all(|j| near(x, self.cols).all(|i| self.cells.get(j * self.cols + i).is_some_and(|c| *c != Cell::Outside)))
    }

    /// The ground inside, as rectangles, corner by corner. It ends under the outer walls: a cell a
    /// wall only touches from the outside is left out.
    pub(crate) fn inside(&self) -> Vec<[Vec2; 4]> {
        // Rows with the same runs make one rectangle.
        let mut open: Vec<(usize, usize, usize)> = Vec::new();
        let mut out = Vec::new();
        let corner = |x: usize, y: usize| {
            let p = self.lo + Vec2::new(x as f64, y as f64) * self.size;
            self.way * p.x + self.way.perp() * p.y
        };
        for y in 0..=self.rows {
            let row: Vec<bool> = if y < self.rows { (0..self.cols).map(|x| self.covered(x, y)).collect() } else { Vec::new() };
            let mut runs: Vec<(usize, usize, usize)> = Vec::new();
            let mut x = 0;
            while x < row.len() {
                let n = row[x..].iter().take_while(|c| **c).count();
                if n > 0 {
                    runs.push((x, x + n, y));
                }
                x += n + 1;
            }
            for (a, b, from) in open {
                match runs.iter_mut().find(|r| (r.0, r.1) == (a, b)) {
                    Some(r) => r.2 = from,
                    None => out.push([corner(a, from), corner(b, from), corner(b, y), corner(a, y)]),
                }
            }
            open = runs;
        }
        out
    }

    fn at(&self, p: Vec2) -> Option<usize> {
        let (x, y) = (((p.x - self.lo.x) / self.size).floor(), ((p.y - self.lo.y) / self.size).floor());
        (x >= 0.0 && y >= 0.0 && x < self.cols as f64 && y < self.rows as f64).then(|| y as usize * self.cols + x as usize)
    }

    /// Past the grid is outside.
    pub(crate) fn outside(&self, p: Vec2) -> bool {
        self.at(Vec2::new(p.dot(self.way), p.dot(self.way.perp()))).is_none_or(|i| self.cells[i] == Cell::Outside)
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
            // Its solid panels are not glass.
            let count = c.count();
            let seen = 1.0 - (count.solid_m2 / count.area_m2.max(1e-9)).clamp(0.0, 1.0);
            glass.push(([w[0] + side, w[1] + side, w[1] - side, w[0] - side], c.height_mm / mm * seen));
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
