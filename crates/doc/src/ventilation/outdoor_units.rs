//! The plan of the outdoor units whose fans blow out of their front: splits, air to water heat pumps, narrow and compact VRF units. Seen from above the fan
//! is edge on behind the front grille, and an arrow says which way the air goes.

use cadcraft_geom::{PolyVertex, Vec2};

use super::equipment::{EQUIPMENT_PIECE, EquipmentKind, EquipmentParams};
use super::{HvacPiece, v3};
use crate::{Arc, EntityKind, Line, LwPolyline};

/// A VRF unit at least this deep has its fans on top.
const TOP_BLOWING_DEPTH_MM: f64 = 600.0;

impl EquipmentParams {
    /// Whether the fans of this outdoor unit blow out of its front (-y) and not upwards.
    pub fn blows_forward(&self) -> bool {
        match self.kind {
            EquipmentKind::SplitOutdoor | EquipmentKind::HeatPumpMonobloc | EquipmentKind::HeatPumpSplit => true,
            EquipmentKind::VrfOutdoor => self.width_mm < TOP_BLOWING_DEPTH_MM,
            _ => false,
        }
    }
}

/// How far the air's arrow goes out of the front of a unit `hw` half deep.
pub(super) fn arrow_length(hw: f64) -> f64 {
    1.3 * hw
}

/// A rectangle with its corners rounded by `r`.
fn rounded((x0, x1): (f64, f64), (y0, y1): (f64, f64), r: f64) -> HvacPiece {
    // Each side, counter-clockwise from the bottom one, then a quarter of a circle to the next.
    let quarter = std::f64::consts::FRAC_PI_8.tan();
    let sides = [((x0 + r, y0), (x1 - r, y0)), ((x1, y0 + r), (x1, y1 - r)), ((x1 - r, y1), (x0 + r, y1)), ((x0, y1 - r), (x0, y0 + r))];
    let vertices = sides
        .iter()
        .flat_map(|(a, b)| [(*a, 0.0), (*b, quarter)])
        .map(|((x, y), bulge)| PolyVertex { p: Vec2::new(x, y), bulge, start_width: 0.0, end_width: 0.0 })
        .collect();
    let kind = EntityKind::LwPolyline(LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false });
    HvacPiece { layer: EQUIPMENT_PIECE, kind }
}

/// The casing of a unit `hl` half long and `hw` half deep, and all that is drawn in it and around it. Tall units have their fans one over the other: one
/// is seen.
pub(super) fn forward_symbol(p: &EquipmentParams, hl: f64, hw: f64) -> Vec<HvacPiece> {
    let piece = |kind| HvacPiece { layer: EQUIPMENT_PIECE, kind };
    let line = |a: (f64, f64), b: (f64, f64)| piece(EntityKind::Line(Line { a: v3(Vec2::new(a.0, a.1)), b: v3(Vec2::new(b.0, b.1)) }));
    let boxed =
        |x0: f64, x1: f64, y0: f64, y1: f64| [line((x0, y0), (x1, y0)), line((x1, y0), (x1, y1)), line((x1, y1), (x0, y1)), line((x0, y1), (x0, y0))];
    // Where the fans are, on the left; the compressor and the pipes are on the right.
    let (left, right) = (-0.94 * hl, 0.5 * hl);
    let mut v = vec![rounded((-hl, hl), (-hw, hw), 0.12 * hw.min(hl))];
    // The long ribs pressed in its top, behind the fans.
    for y in [0.68 * hw, 0.3 * hw] {
        v.push(rounded((-0.92 * hl, 0.92 * hl), (y - 0.14 * hw, y + 0.14 * hw), 0.08 * hw.min(hl)));
    }
    // The grille, proud of the front, and the two feet that stick out at the front and at the back.
    v.extend(boxed(-0.97 * hl, 0.47 * hl, -1.12 * hw, -hw));
    for x in [-0.72 * hl, 0.72 * hl] {
        v.extend([line((x - 0.05 * hl, hw), (x - 0.05 * hl, 1.1 * hw)), line((x + 0.05 * hl, hw), (x + 0.05 * hl, 1.1 * hw))]);
        v.push(line((x - 0.05 * hl, 1.1 * hw), (x + 0.05 * hl, 1.1 * hw)));
    }
    // The cover of the valves, on the right end.
    v.extend(boxed(hl, 1.07 * hl, -0.2 * hw, 0.75 * hw));
    let stacked = p.fans > 1 && p.height_mm > 0.9 * p.length_mm;
    let n = if stacked { 1 } else { p.fans.clamp(1, 8) };
    let half = (right - left) / f64::from(n) / 2.0;
    for k in 0..n {
        let x = left + half * f64::from(2 * k + 1);
        let r = 0.78 * half;
        // The blades edge on: two shallow arcs that meet at the tips; the motor behind them.
        let (y, rise) = (-0.62 * hw, 0.2 * hw);
        let radius = (r * r + rise * rise) / (2.0 * rise);
        let spread = (r / radius).clamp(-1.0, 1.0).asin();
        for (sign, middle) in [(1.0, std::f64::consts::FRAC_PI_2), (-1.0, -std::f64::consts::FRAC_PI_2)] {
            let center = v3(Vec2::new(x, y + sign * (rise - radius)));
            v.push(piece(EntityKind::Arc(Arc { center, radius, start: middle - spread, end: middle + spread })));
        }
        v.extend(boxed(x - 0.16 * half, x + 0.16 * half, y + rise, 0.08 * hw));
        // The air, out of the grille.
        let (from, tip, wing) = (-1.12 * hw, -hw - arrow_length(hw), 0.3 * hw);
        v.extend([line((x, from), (x, tip)), line((x, tip), (x - 0.6 * wing, tip + wing)), line((x, tip), (x + 0.6 * wing, tip + wing))]);
    }
    v
}
