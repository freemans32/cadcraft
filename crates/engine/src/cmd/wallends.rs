//! The last touches to the walls WALLCONVERT found: the ends of wall shorter than they are thick that frame an opening, and one wall where the
//! layers of a partition gave the same one several times.

use cadcraft_geom::Vec2;

use super::wallconvert::Found;

/// The shortest end of wall looked for, mm.
pub(super) const END_MM: f64 = 50.0;
/// The widest opening between a wall and the end of wall that goes on past it, mm.
const OPENING_MM: f64 = 4000.0;
/// How near an opening drawn an end of wall must stop, mm.
const JAMB_MM: f64 = 100.0;

/// The line of a wall: along it from its start, and across it (positive on the left).
struct Axis {
    from: Vec2,
    dir: Vec2,
    len: f64,
}

impl Axis {
    fn of(w: &Found) -> Axis {
        let len = w.a.dist(w.b).max(1e-12);
        Axis { from: w.a, dir: (w.b - w.a) / len, len }
    }

    fn at(&self, p: Vec2) -> (f64, f64) {
        ((p - self.from).dot(self.dir), self.dir.cross(p - self.from))
    }

    /// The stretch of the line `a`-`b` covers and how far across it is, when it runs along.
    fn span(&self, a: Vec2, b: Vec2) -> Option<(f64, f64, f64)> {
        let ((s, u), (t, v)) = (self.at(a), self.at(b));
        ((u - v).abs() <= 0.03 * a.dist(b)).then(|| (s.min(t), s.max(t), (u + v) / 2.0))
    }

    fn point(&self, along: f64) -> Vec2 {
        self.from + self.dir * along
    }
}

/// Adds the ends of wall too short to be found as walls: a line on each face of a wall found, past its end, that stops at an opening drawn in
/// `boxes`. One that touches the wall makes it longer; one on the other side of the opening is a wall of its own, as thick.
pub(super) fn add_short_ends(walls: &mut Vec<Found>, drawn: &[(Vec2, Vec2, String)], boxes: &[(Vec2, Vec2)], mm: f64) {
    let short: Vec<(Vec2, Vec2)> = drawn.iter().map(|(a, b, _)| (*a, *b)).collect();
    let mut more: Vec<Found> = Vec::new();
    for w in walls.iter_mut().filter(|w| w.a.dist(w.b) * mm > w.thick_mm) {
        let axis = Axis::of(w);
        let half = w.thick_mm / mm / 2.0;
        let near: Vec<(f64, f64, f64)> = short
            .iter()
            .filter_map(|(a, b)| axis.span(*a, *b))
            .filter(|(lo, hi, off)| (off.abs() - half).abs() * mm <= 10.0 && *hi > -OPENING_MM / mm && *lo < axis.len + OPENING_MM / mm)
            .collect();
        let jambs: Vec<(f64, f64)> = boxes
            .iter()
            .filter_map(|(lo, hi)| {
                let at = [*lo, *hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y)].map(|p| axis.at(p));
                let range = |f: fn(&(f64, f64)) -> f64| at.iter().map(f).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
                let (along, across) = (range(|p| p.0), range(|p| p.1));
                (across.0 <= half && across.1 >= -half).then_some(along)
            })
            .collect();
        let (mut start, mut end) = (0.0_f64, axis.len);
        for (l0, l1, _) in near.iter().filter(|n| n.2 > 0.0) {
            for (r0, r1, _) in near.iter().filter(|n| n.2 < 0.0) {
                let (lo, hi) = (l0.max(*r0), l1.min(*r1));
                let past = lo >= axis.len - 1e-9 || hi <= 1e-9;
                let framed = jambs.iter().any(|(j0, j1)| (j0 - hi).abs() * mm <= JAMB_MM || (j1 - lo).abs() * mm <= JAMB_MM);
                if (hi - lo) * mm < END_MM || !past || !framed {
                    continue;
                }
                if lo * mm <= axis.len * mm + JAMB_MM && hi * mm >= -JAMB_MM {
                    (start, end) = (start.min(lo), end.max(hi));
                } else {
                    more.push(Found { a: axis.point(lo), b: axis.point(hi), ..w.clone() });
                }
            }
        }
        (w.a, w.b) = (axis.point(start), axis.point(end));
    }
    for m in more {
        // Not in a wall already there, whatever its thickness.
        let mid = (m.a + m.b) / 2.0;
        if !walls.iter().any(|w| super::roof::dist_to_segment(mid, w.a, w.b) * mm < w.thick_mm / 2.0) {
            walls.push(m);
        }
    }
}

/// One wall of those on the same line, as thick, that overlap: a partition drawn with several layers gives the same one several times.
pub(super) fn once(walls: &mut Vec<Found>, mm: f64) {
    let mut kept: Vec<Found> = Vec::new();
    for w in walls.drain(..) {
        let (mut from, mut to) = (w.a, w.b);
        // (the wall kept may now reach another one kept before)
        while let Some(i) = kept.iter().position(|k| {
            let axis = Axis::of(k);
            (k.thick_mm - w.thick_mm).abs() <= 5.0
                && axis.span(from, to).is_some_and(|(lo, hi, off)| off.abs() * mm <= 5.0 && lo < axis.len - 1e-9 && hi > 1e-9)
        }) {
            let k = kept.remove(i);
            let axis = Axis::of(&k);
            let (s, t) = (axis.at(from).0, axis.at(to).0);
            (from, to) = (axis.point(s.min(t).min(0.0)), axis.point(s.max(t).max(axis.len)));
        }
        kept.push(Found { a: from, b: to, ..w });
    }
    *walls = kept;
}

/// The openings between two walls on one line where something is drawn: a wall across each, for the outside not to come in by a leaf drawn half open.
pub(super) fn across_openings(walls: &[Found], boxes: &[(Vec2, Vec2)], mm: f64) -> Vec<Found> {
    let mut out = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        let axis = Axis::of(w);
        // The next wall past the end of this one, then before its start.
        for ahead in [true, false] {
            let next = walls
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != i && (o.thick_mm - w.thick_mm).abs() <= 0.1 * w.thick_mm)
                .filter_map(|(_, o)| axis.span(o.a, o.b))
                .filter(|(_, _, off)| off.abs() * mm <= 0.3 * w.thick_mm)
                .map(|(lo, hi, _)| if ahead { lo - axis.len } else { -hi })
                .filter(|gap| *gap > 0.0 && *gap * mm <= OPENING_MM)
                .min_by(f64::total_cmp);
            let Some(gap) = next else { continue };
            let (from, to) = if ahead { (axis.len, axis.len + gap) } else { (-gap, 0.0) };
            let half = w.thick_mm / mm / 2.0;
            let filled = boxes.iter().any(|(lo, hi)| {
                let (s, u) = axis.at((*lo + *hi) / 2.0);
                s > from && s < to && u.abs() <= half
            });
            if filled {
                out.push(Found { a: axis.point(from), b: axis.point(to), ..w.clone() });
            }
        }
    }
    out
}

/// Turns the ends of wall whose outside is not `told` (an opening beside them hides it) the way the wall they go on from runs.
pub(super) fn turn_short_ends(walls: &mut [Found], told: &[bool], mm: f64) {
    let known: Vec<Found> = walls.iter().zip(told).filter(|(_, t)| **t).map(|(w, _)| w.clone()).collect();
    for (w, _) in walls.iter_mut().zip(told).filter(|(w, t)| !**t && w.a.dist(w.b) * mm <= 2.0 * w.thick_mm) {
        let on = known.iter().find(|k| {
            let axis = Axis::of(k);
            let near = |(lo, hi, off): (f64, f64, f64)| off.abs() * mm <= 10.0 && lo - axis.len <= OPENING_MM / mm && -hi <= OPENING_MM / mm;
            (k.thick_mm - w.thick_mm).abs() <= 5.0 && axis.span(w.a, w.b).is_some_and(near)
        });
        if on.is_some_and(|k| (k.b - k.a).dot(w.b - w.a) < 0.0) {
            std::mem::swap(&mut w.a, &mut w.b);
            w.layers.reverse();
        }
    }
}
