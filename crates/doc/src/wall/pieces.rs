//! The pieces a wall layer is built from, and the posts they make at the corners.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{WallParams, invalid};
use crate::Result;

/// The pieces of one layer: the face of one piece in the wall, and how much more is bought than laid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceSpec {
    /// Along the wall, mm.
    pub length_mm: f64,
    /// Up the wall, mm (the height of a course for a brick or a block).
    pub height_mm: f64,
    /// Waste and breakage, percent of the pieces laid.
    #[serde(default)]
    pub waste_pct: f64,
    /// The corners and junctions are posts of hollow pieces of this layer (filled with concrete), one piece per course.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corner_posts: bool,
}

impl PieceSpec {
    /// The face of one piece, m².
    pub fn face_m2(&self) -> f64 {
        self.length_mm * self.height_mm / 1e6
    }

    pub(super) fn validate(&self, name: &str) -> Result<()> {
        let ok = |v: f64| v.is_finite() && v > 0.0 && v <= 20_000.0;
        if !ok(self.length_mm) || !ok(self.height_mm) || !self.waste_pct.is_finite() || !(0.0..=100.0).contains(&self.waste_pct) {
            return Err(invalid(format!("Component \"{name}\": a piece needs a length and a height above 0, and a waste of 0 to 100 %.")));
        }
        Ok(())
    }
}

/// A turn of the path sharper than this (degrees) makes a corner.
const CORNER_DEG: f64 = 10.0;

impl WallParams {
    /// The places where this wall has a post at its corners: the vertices where its path turns, and its ends that are not free (they meet another wall).
    pub fn junction_points(&self) -> Vec<Vec2> {
        let n = self.path.len();
        let mut out = Vec::new();
        for i in 0..n {
            let at_end = !self.closed && (i == 0 || i + 1 == n);
            if at_end {
                if !(if i == 0 { self.start_free } else { self.end_free }) {
                    out.extend(self.path.get(i).copied());
                }
                continue;
            }
            let (Some(&a), Some(&b), Some(&c)) = (self.path.get((i + n - 1) % n), self.path.get(i), self.path.get((i + 1) % n)) else { continue };
            let (d0, d1) = (b - a, c - b);
            let turn = (d0.x * d1.y - d0.y * d1.x).atan2(d0.x * d1.x + d0.y * d1.y).abs().to_degrees();
            if (d0.x != 0.0 || d0.y != 0.0) && (d1.x != 0.0 || d1.y != 0.0) && turn > CORNER_DEG {
                out.push(b);
            }
        }
        out
    }
}
