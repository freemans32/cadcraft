//! Curved walls: the arc a wall follows, found in what it covers.

use cadcraft_geom::Vec2;

use super::shape::area;

/// How far a corner may be from the circle it is taken to be on, for the radius of that circle.
const ON_CIRCLE: f64 = 2e-3;
/// The most of its corners a curved wall has out of its two circles: where another wall cuts it.
const STRAY: f64 = 0.25;
/// The least turn of an arc, radians: under it the wall is straight.
const LEAST_TURN: f64 = 0.02;
/// The most corners looked at, and the most circles tried through them.
const MAX_CORNERS: usize = 1000;
const TRIES: usize = 24;

/// A wall between two circles of the same centre: the ends of its middle line, how far it turns (radians, counter-clockwise when positive), and
/// its thickness.
pub struct Bent {
    pub centre: Vec2,
    pub radius: f64,
    pub from: f64,
    pub turn: f64,
    pub thick: f64,
}

impl Bent {
    fn at(&self, angle: f64) -> Vec2 {
        self.centre + Vec2::from_angle(angle) * self.radius
    }

    /// Its middle line as the path of a wall: points, and the bulge of the arc after each but the last. In two halves past a half turn.
    pub fn path(&self) -> (Vec<Vec2>, Vec<f64>) {
        let n = if self.turn.abs() > std::f64::consts::PI * 1.001 { 2 } else { 1 };
        let step = self.turn / f64::from(n);
        ((0..=n).map(|k| self.at(self.from + step * f64::from(k))).collect(), vec![(step / 4.0).tan().clamp(-1.0, 1.0); n as usize])
    }
}

/// The centre of the circle through three points.
fn centre_of(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec2> {
    let (u, v) = (b - a, c - a);
    let twice = 2.0 * u.cross(v);
    // Points in line have no circle.
    (twice.abs() > 1e-6 * u.len() * v.len()).then(|| a + (u * v.dot(v) - v * u.dot(u)).perp() / twice)
}

/// The curved wall `outline` covers, `None` for any other shape.
pub fn bent(outline: &[Vec2]) -> Option<Bent> {
    let closed = outline.first().zip(outline.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9);
    let pts = outline.get(..outline.len() - usize::from(closed))?;
    let n = pts.len();
    if !(6..=MAX_CORNERS).contains(&n) {
        return None;
    }
    let around = |k: usize| pts.get(k % n).copied();
    (0..n).step_by(n.div_ceil(TRIES)).filter_map(|k| centre_of(around(k)?, around(k + 1)?, around(k + 2)?)).find_map(|c| between_circles(pts, c))
}

fn between_circles(pts: &[Vec2], centre: Vec2) -> Option<Bent> {
    let far = |p: &Vec2| p.dist(centre);
    // The two radii most corners are at: the one of the first corner found, then the next one that is another.
    let at = |r: f64| -> Vec<Vec2> { pts.iter().copied().filter(|p| (far(p) - r).abs() <= ON_CIRCLE * r).collect() };
    let mut circles: Vec<(f64, Vec<Vec2>)> = Vec::new();
    for p in pts {
        let r = far(p);
        if r > 0.0 && !circles.iter().any(|(known, _)| (r - known).abs() <= ON_CIRCLE * r) {
            circles.push((r, at(r)));
        }
        if circles.len() as f64 > 2.0 + STRAY * pts.len() as f64 {
            return None;
        }
    }
    circles.sort_by_key(|c| std::cmp::Reverse(c.1.len()));
    let [(r1, one), (r2, two), ..] = circles.as_slice() else { return None };
    if one.len() < 3 || two.len() < 3 || ((one.len() + two.len()) as f64) < (1.0 - STRAY) * pts.len() as f64 {
        return None;
    }
    let (radius, thick) = ((r1 + r2) / 2.0, (r1 - r2).abs());
    // What they turn is all but the widest gap between them.
    let mut angles: Vec<f64> = one.iter().chain(two).map(|p| (*p - centre).angle()).collect();
    angles.sort_by(f64::total_cmp);
    let next = angles.iter().skip(1).copied().chain(angles.first().map(|a| a + std::f64::consts::TAU));
    let (gap, from) = angles.iter().zip(next).map(|(a, b)| (b - a, b)).max_by(|a, b| a.0.total_cmp(&b.0))?;
    let turn = std::f64::consts::TAU - gap;
    let covers = turn * radius * thick;
    let fits = turn > LEAST_TURN && gap > 0.3 && (area(pts) - covers).abs() <= 0.05 * covers;
    fits.then_some(Bent { centre, radius, from, turn, thick })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curved_wall_is_an_arc_and_a_straight_or_round_shape_is_not() {
        let arc =
            |r: f64, from: f64, to: f64| (0..=12).map(move |k| Vec2::from_angle(from + (to - from) * f64::from(k) / 12.0) * r + Vec2::new(5.0, 7.0));
        for turn in [0.3, 1.5, 3.0, 4.5] {
            let outline: Vec<Vec2> = arc(10.1, 0.4, 0.4 + turn).chain(arc(9.9, 0.4 + turn, 0.4)).collect();
            let b = bent(&outline).expect("an arc");
            assert!((b.radius - 10.0).abs() < 1e-6 && (b.thick - 0.2).abs() < 1e-6 && (b.turn - turn).abs() < 1e-6, "{turn}");
            assert!(b.centre.dist(Vec2::new(5.0, 7.0)) < 1e-6 && b.path().1.iter().all(|k| *k <= 1.0));
        }
        let slab: Vec<Vec2> = [(0.0, 0.0), (1.0, 0.0), (4.0, 0.0), (4.0, 0.2), (2.0, 0.2), (0.0, 0.2)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        assert!(bent(&slab).is_none());
        assert!(bent(&arc(3.0, 0.0, 6.2).collect::<Vec<_>>()).is_none());
    }
}
