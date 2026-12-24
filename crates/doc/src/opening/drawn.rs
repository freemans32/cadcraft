//! How far open a door is drawn on a plan: the angle of its leaf, else that of its arc.

use cadcraft_geom::Vec2;

use crate::EntityKind;

/// A door drawn within this of square to its wall is square to it, degrees.
const SQUARE_DEG: f64 = 5.0;
/// The arcs a door can be drawn with, degrees.
pub const SWING_DEG: std::ops::RangeInclusive<f64> = 10.0..=180.5;

/// The straight sides of a line or a polyline; none for the rest.
pub fn straight_sides(k: &EntityKind) -> Vec<(Vec2, Vec2)> {
    match k {
        EntityKind::Line(l) => vec![(l.a.xy(), l.b.xy())],
        EntityKind::LwPolyline(p) => {
            let next = p.vertices.iter().skip(1).chain(p.vertices.first().filter(|_| p.closed));
            p.vertices.iter().zip(next).filter(|(u, _)| u.bulge == 0.0).map(|(a, b)| (a.p, b.p)).collect()
        }
        _ => Vec::new(),
    }
}

/// The swing of a door as it is drawn: its hinge, the ends and the middle of its arc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnSwing {
    pub hinge: Vec2,
    pub ends: [Vec2; 2],
    pub tip: Vec2,
}

impl DrawnSwing {
    /// How far open it is drawn in a wall that runs along `dir`, its opening centred at `at`: the angle of the leaf among `sides`, else that of the
    /// arc. `None` when it is square to the wall, as a door that says nothing is drawn.
    pub fn open_deg(&self, dir: Vec2, at: Vec2, sides: &[(Vec2, Vec2)]) -> Option<f64> {
        let [a, b] = self.ends;
        let off = |p: Vec2| (p - self.hinge).normalized().cross(dir).abs();
        // Closed, the leaf is along the wall, across the opening.
        let along = |p: Vec2| off(p) < 10f64.to_radians().sin();
        let first = if along(a) == along(b) { a.dist(at) <= b.dist(at) } else { along(a) };
        let (closed, open) = if first { (a, b) } else { (b, a) };
        let (closed, r) = ((closed - self.hinge).normalized(), self.hinge.dist(closed));
        let turn = closed.cross(self.tip - self.hinge).signum();
        let angle = |v: Vec2| (closed.cross(v) * turn).atan2(closed.dot(v)).to_degrees();
        let half = angle(self.tip - self.hinge);
        let arc = if half > 80.0 { 2.0 * half } else { angle(open - self.hinge) };
        let leaf = sides
            .iter()
            .filter(|(p, q)| (0.85..=1.1).contains(&(p.dist(*q) / r)) && p.dist(self.hinge).min(q.dist(self.hinge)) <= 0.15 * r)
            .map(|(p, q)| angle(if p.dist(self.hinge) < q.dist(self.hinge) { *q - *p } else { *p - *q }))
            // (in its arc: a line past it is the wall's, or that of another door)
            .filter(|v| (*SWING_DEG.start()..=arc + SQUARE_DEG).contains(v))
            .min_by(|x, y| (x - arc).abs().total_cmp(&(y - arc).abs()));
        let open = leaf.unwrap_or(arc);
        ((open - 90.0).abs() > SQUARE_DEG).then(|| open.round().clamp(0.0, 180.0))
    }
}
