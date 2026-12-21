//! The only door to the solid kernel (`solidcore`, SolidCraft's B-rep kernel, Apache-2.0).
//! Nothing outside this crate names a solidcore type, so a kernel update or a change of kernel
//! touches this file alone. Units are those of the caller (CADCraft: mm), Z up.

use solidcore_ops::{Body, BooleanOp, boolean::boolean, make_box, make_cone, make_cylinder, make_sphere, prism::extrude_planar_regions};
use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
use solidcore_tess::MeshTolerance;

/// Largest size accepted on any axis, in drawing units: past it the kernel's tolerances stop holding.
pub const MAX_SIZE: f64 = 1.0e9;
/// Relative accuracy asked of volume and area integrals.
const ACCURACY: f64 = 1e-9;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("solid kernel: {0}")]
    Kernel(String),
    #[error("the result is empty")]
    Empty,
}

pub type Result<T> = std::result::Result<T, Error>;

fn kernel<E: std::fmt::Debug>(e: E) -> Error {
    Error::Kernel(format!("{e:?}"))
}

/// A closed solid (a B-rep), with a box known to hold it (its size sets the mesh's limits).
#[derive(Debug)]
pub struct Solid {
    body: Body,
    bounds: [[f64; 3]; 2],
}

/// A triangle mesh of a solid: positions, triangles (counter-clockwise seen from outside) and,
/// per triangle, the index of the solid's face it lies on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
}

impl Solid {
    /// A box from its lowest corner and its size along X, Y, Z (each above zero).
    pub fn cuboid(corner: [f64; 3], size: [f64; 3]) -> Result<Solid> {
        if !corner.iter().all(|v| v.is_finite() && v.abs() <= MAX_SIZE) {
            return Err(Error::Invalid("the corner must be finite numbers".into()));
        }
        if !size.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= MAX_SIZE) {
            return Err(Error::Invalid("each size must be above zero".into()));
        }
        let max = [corner[0] + size[0], corner[1] + size[1], corner[2] + size[2]];
        make_box(corner, size).map(|body| Solid { body, bounds: [corner, max] }).map_err(kernel)
    }

    /// A cylinder standing on its base centre, about +Z.
    pub fn cylinder(base: [f64; 3], radius: f64, height: f64) -> Result<Solid> {
        Self::cone(base, radius, radius, height)
    }

    /// A cone or frustum standing on its base centre, about +Z; `top` 0 makes a point, `top`
    /// equal to `radius` a cylinder.
    pub fn cone(base: [f64; 3], radius: f64, top: f64, height: f64) -> Result<Solid> {
        point(base)?;
        sizes(&[radius, height])?;
        if !(top.is_finite() && (0.0..=MAX_SIZE).contains(&top)) {
            return Err(Error::Invalid("the top radius must be 0 or more".into()));
        }
        let r = radius.max(top);
        let bounds = [[base[0] - r, base[1] - r, base[2]], [base[0] + r, base[1] + r, base[2] + height]];
        let body = if (top - radius).abs() <= radius * 1e-12 { make_cylinder(base, radius, height) } else { make_cone(base, radius, top, height) };
        body.map(|body| Solid { body, bounds }).map_err(kernel)
    }

    pub fn sphere(center: [f64; 3], radius: f64) -> Result<Solid> {
        point(center)?;
        sizes(&[radius])?;
        let [x, y, z] = center;
        let bounds = [[x - radius, y - radius, z - radius], [x + radius, y + radius, z + radius]];
        make_sphere(center, radius).map(|body| Solid { body, bounds }).map_err(kernel)
    }

    /// A closed outline in plan, not crossing itself, extruded from `z0` up to `z1`: each point
    /// with the signed angle (radians, + counter-clockwise) of the arc from it to the next, 0 for
    /// a straight side. Two points need an arc between them; a straight outline, three.
    pub fn extrude(outline: &[([f64; 2], f64)], z0: f64, z1: f64) -> Result<Solid> {
        let n = outline.len();
        if n < 2 || (n == 2 && outline.iter().all(|(_, a)| *a == 0.0)) {
            return Err(Error::Invalid("an outline needs 3 points or more, or an arc".into()));
        }
        outline.iter().try_for_each(|(p, a)| {
            point([p[0], p[1], 0.0])?;
            if a.is_finite() && a.abs() < 2.0 * std::f64::consts::PI {
                Ok(())
            } else {
                Err(Error::Invalid("an arc's angle must be under a full turn".into()))
            }
        })?;
        point([0.0, 0.0, z0])?;
        sizes(&[z1 - z0])?;
        let (mut lo, mut hi) = ([f64::MAX, f64::MAX, z0], [f64::MIN, f64::MIN, z1]);
        let mut grow =
            |p: [f64; 2], r: f64| (lo[0], lo[1], hi[0], hi[1]) = (lo[0].min(p[0] - r), lo[1].min(p[1] - r), hi[0].max(p[0] + r), hi[1].max(p[1] + r));
        let mut segs = Vec::with_capacity(n);
        for i in 0..n {
            let ((a, sweep), (b, _)) = (outline[i], outline[(i + 1) % n]);
            grow(a, 0.0);
            if a == b {
                continue;
            }
            if sweep == 0.0 {
                segs.push(Seg2::Line { a: Vec2::new(a[0], a[1]), b: Vec2::new(b[0], b[1]) });
                continue;
            }
            // The centre on the chord's perpendicular: half the chord over tan(θ/2) to its left.
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let k = 0.5 / (sweep / 2.0).tan();
            let c = [(a[0] + b[0]) / 2.0 - dy * k, (a[1] + b[1]) / 2.0 + dx * k];
            let radius = (a[0] - c[0]).hypot(a[1] - c[1]);
            grow(c, radius);
            segs.push(Seg2::Arc { center: Vec2::new(c[0], c[1]), radius, start: (a[1] - c[1]).atan2(a[0] - c[0]), sweep });
        }
        let plane = Plane { origin: Vec3::new(0.0, 0.0, z0), ..Plane::XY };
        let body = extrude_planar_regions(&plane, &[Region2 { outer: Loop2 { segs }, holes: Vec::new() }], 0.0, z1 - z0).map_err(kernel)?;
        Ok(Solid { body, bounds: [lo, hi] })
    }

    /// The solid moved by the affine map `p' = p·A + t` (`m`: rows 0-2 the images of x, y, z,
    /// row 3 the translation, the fourth column 0, 0, 0, 1). A mirror is allowed; a flattening
    /// is refused.
    pub fn transformed(self, m: [[f64; 4]; 4]) -> Result<Solid> {
        if !m.iter().flatten().all(|v| v.is_finite()) {
            return Err(Error::Invalid("the transformation must be finite numbers".into()));
        }
        self.body.transform(&m).map_err(kernel)?;
        let [a, b] = self.bounds;
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for k in 0..8 {
            let p = [if k & 1 == 0 { a[0] } else { b[0] }, if k & 2 == 0 { a[1] } else { b[1] }, if k & 4 == 0 { a[2] } else { b[2] }];
            for j in 0..3 {
                let q = p[0] * m[0][j] + p[1] * m[1][j] + p[2] * m[2][j] + m[3][j];
                (lo[j], hi[j]) = (lo[j].min(q), hi[j].max(q));
            }
        }
        Ok(Solid { body: self.body, bounds: [lo, hi] })
    }

    pub fn subtract(self, tool: Solid) -> Result<Solid> {
        self.boolean(tool, BooleanOp::Subtract)
    }

    pub fn union(self, other: Solid) -> Result<Solid> {
        self.boolean(other, BooleanOp::Union)
    }

    pub fn intersect(self, other: Solid) -> Result<Solid> {
        self.boolean(other, BooleanOp::Intersect)
    }

    fn boolean(self, other: Solid, op: BooleanOp) -> Result<Solid> {
        let ([a0, a1], [b0, b1]) = (self.bounds, other.bounds);
        let pick = |f: fn(f64, f64) -> f64, a: [f64; 3], b: [f64; 3]| [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])];
        let bounds = match op {
            BooleanOp::Subtract => self.bounds,
            BooleanOp::Union => [pick(f64::min, a0, b0), pick(f64::max, a1, b1)],
            BooleanOp::Intersect => [pick(f64::max, a0, b0), pick(f64::min, a1, b1)],
        };
        let body = boolean(self.body, other.body, op).map_err(kernel)?.ok_or(Error::Empty)?;
        Ok(Solid { body, bounds })
    }

    /// The diagonal of the box known to hold the solid.
    fn size(&self) -> f64 {
        let [a, b] = self.bounds;
        ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
    }

    pub fn volume(&self) -> Result<f64> {
        self.body.volume(ACCURACY).map_err(kernel)
    }

    /// The display mesh, within `chord` of the true surface (drawing units, above zero).
    /// Fails when the kernel refuses to mesh a face, rather than returning a solid with a hole.
    pub fn mesh(&self, chord: f64) -> Result<Mesh> {
        if !(chord.is_finite() && chord > 0.0) {
            return Err(Error::Invalid("the chord must be above zero".into()));
        }
        let (record, _) = self.body.to_record().map_err(kernel)?;
        let (plan, _) = solidcore_tess::plan(&record, &MeshTolerance::display(chord), self.size()).map_err(kernel)?;
        let (m, refused) = plan.evaluate();
        if let Some(r) = refused.first() {
            return Err(Error::Kernel(format!("face {} not meshed: {}", r.face, r.reason)));
        }
        Ok(Mesh { positions: m.positions.iter().map(|p| [p.x, p.y, p.z]).collect(), triangles: m.triangles, tri_face: m.tri_face })
    }
}

fn point(p: [f64; 3]) -> Result<()> {
    if p.iter().all(|v| v.is_finite() && v.abs() <= MAX_SIZE) { Ok(()) } else { Err(Error::Invalid("a point must be finite numbers".into())) }
}

fn sizes(v: &[f64]) -> Result<()> {
    if v.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= MAX_SIZE) { Ok(()) } else { Err(Error::Invalid("each size must be above zero".into())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall with a door (its bottom on the wall's) and a window: the acceptance case of ETUDE-3D.md 0b.
    #[test]
    fn wall_with_door_and_window() -> Result<()> {
        let wall = Solid::cuboid([0.0; 3], [4000.0, 200.0, 2500.0])?;
        let wall = wall.subtract(Solid::cuboid([1000.0, -10.0, 0.0], [900.0, 220.0, 2100.0])?)?;
        assert!((wall.volume()? - 1.622e9).abs() < 1.0);
        let wall = wall.subtract(Solid::cuboid([2500.0, -10.0, 900.0], [1200.0, 220.0, 1200.0])?)?;
        assert!((wall.volume()? - 1.334e9).abs() < 1.0);
        let m = wall.mesh(1.0)?;
        assert_eq!(m.triangles.len(), m.tri_face.len());
        assert!(m.triangles.iter().flatten().all(|&i| (i as usize) < m.positions.len()));
        Ok(())
    }

    #[test]
    fn bad_input_is_refused_not_panicking() {
        assert!(matches!(Solid::cuboid([0.0; 3], [0.0, 1.0, 1.0]), Err(Error::Invalid(_))));
        assert!(matches!(Solid::cuboid([f64::NAN, 0.0, 0.0], [1.0; 3]), Err(Error::Invalid(_))));
        let a = Solid::cuboid([0.0; 3], [1.0; 3]).ok();
        let b = Solid::cuboid([5.0, 0.0, 0.0], [1.0; 3]).ok();
        if let (Some(a), Some(b)) = (a, b) {
            assert!(matches!(a.intersect(b), Err(Error::Empty)));
        }
    }

    /// Round solids within their analytic volume; an L-shaped outline extruded to its area times
    /// its height, and a cylinder through it.
    #[test]
    fn primitives_and_extrusion_have_their_volumes() -> Result<()> {
        use std::f64::consts::PI;
        let close = |a: f64, b: f64| (a - b).abs() <= b * 1e-6;
        assert!(close(Solid::cylinder([0.0; 3], 100.0, 300.0)?.volume()?, PI * 1e4 * 300.0));
        assert!(close(Solid::cone([0.0; 3], 100.0, 0.0, 300.0)?.volume()?, PI * 1e4 * 100.0));
        assert!(close(Solid::sphere([0.0; 3], 100.0)?.volume()?, 4.0 / 3.0 * PI * 1e6));
        let l = [[0.0, 0.0], [2000.0, 0.0], [2000.0, 1000.0], [1000.0, 1000.0], [1000.0, 2000.0], [0.0, 2000.0]].map(|p| (p, 0.0));
        let slab = Solid::extrude(&l, 100.0, 300.0)?;
        assert!(close(slab.volume()?, 3.0e6 * 200.0));
        let hole = Solid::cylinder([500.0, 500.0, 0.0], 100.0, 1000.0)?;
        assert!(close(slab.subtract(hole)?.volume()?, (3.0e6 - PI * 1e4) * 200.0));
        assert!(Solid::extrude(&l[..2], 0.0, 1.0).is_err());
        // A slot: two half circles of radius 50 joined by straight sides 200 long.
        let half = PI;
        let slot = [([0.0, 0.0], 0.0), ([200.0, 0.0], half), ([200.0, 100.0], 0.0), ([0.0, 100.0], half)];
        assert!(close(Solid::extrude(&slot, 0.0, 10.0)?.volume()?, (200.0 * 100.0 + PI * 2500.0) * 10.0));
        // Clockwise arcs bite in: the same outline with the ends turned inwards.
        let bitten = [([0.0, 0.0], 0.0), ([200.0, 0.0], -half), ([200.0, 100.0], 0.0), ([0.0, 100.0], -half)];
        assert!(close(Solid::extrude(&bitten, 0.0, 10.0)?.volume()?, (200.0 * 100.0 - PI * 2500.0) * 10.0));
        assert!(Solid::cone([0.0; 3], 1.0, -1.0, 1.0).is_err());
        Ok(())
    }
}
