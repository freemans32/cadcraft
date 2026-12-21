//! The only door to the solid kernel (`solidcore`, SolidCraft's B-rep kernel, Apache-2.0).
//! Nothing outside this crate names a solidcore type, so a kernel update or a change of kernel
//! touches this file alone. Units are those of the caller (CADCraft: mm), Z up.

use solidcore_ops::{Body, BooleanOp, boolean::boolean, make_box};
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
}
