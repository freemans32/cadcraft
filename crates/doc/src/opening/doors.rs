//! The doors that are not a plain swinging or sliding leaf, as they are drawn in plan: garage doors (sectional, rolling, tilting flush), the
//! sliding door on the face of a wall, the leaf that swings both ways and the strip curtain.

use cadcraft_geom::Vec2;

use super::joinery::{Swing, line, outline};
use super::{DOOR_LAYER, OpeningKind, OpeningParams, OpeningStyle};
use crate::ventilation::HvacPiece;

/// How far a leaf that covers its opening goes past each jamb, mm.
const OVERLAP_MM: f64 = 80.0;
/// The box a rolling door winds into: how far it stands out of the wall, mm.
const ROLLER_BOX_MM: f64 = 350.0;
/// One strip of a curtain and the next, mm.
const STRIP_MM: f64 = 200.0;
const MAX_STRIPS: usize = 100;

fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> HvacPiece {
    outline(DOOR_LAYER, &[Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)], true)
}

impl OpeningParams {
    /// The symbol of a door of these styles, between its jambs.
    pub(super) fn special_door(&self) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (hw, left, right) = (u(self.width_mm) / 2.0, u(self.left_mm), u(self.right_mm));
        // The face the door is on, and the way into the room from it.
        let (face, out) = if self.flip_side { (right, -1.0) } else { (left, 1.0) };
        let t = u(self.leaf_thickness_mm());
        let open = (self.open() / 100.0).clamp(0.0, 1.0);
        // The end of the opening the leaf goes to.
        let to = if self.flip_hand { 1.0 } else { -1.0 };
        // How far into the room from the face.
        let y = |d: f64| face + out * d;
        let across = |x0: f64, x1: f64, from: f64| rect(x0, x1, y(from), y(from + t));
        let rail = |x: f64, len: f64| line(DOOR_LAYER, Vec2::new(x, y(0.0)), Vec2::new(x, y(len)));
        let mut v = Vec::new();
        match self.style {
            OpeningStyle::SurfaceSliding => {
                let half = hw + u(OVERLAP_MM);
                let run = to * 2.0 * hw * open;
                v.push(across(run - half, run + half, u(10.0)));
                // The rail, over the leaf closed and open.
                let (a, b) = if self.flip_hand { (-half, half + 2.0 * hw) } else { (-half - 2.0 * hw, half) };
                v.push(line(DOOR_LAYER, Vec2::new(a, y(u(10.0) + t)), Vec2::new(b, y(u(10.0) + t))));
            }
            OpeningStyle::SwingBoth => {
                let mid = (left + right) / 2.0;
                let leaves: &[(f64, f64, f64)] =
                    if self.kind == OpeningKind::DoubleDoor { &[(-hw, 1.0, hw), (hw, -1.0, hw)] } else { &[(to * hw, -to, 2.0 * hw)] };
                for &(x, along, len) in leaves {
                    let swing = |side: f64| Swing::new(Vec2::new(x, mid), Vec2::new(along, 0.0), Vec2::new(0.0, side), len, self.open());
                    v.push(swing(out).leaf(DOOR_LAYER, -t / 2.0, t / 2.0));
                    v.extend(swing(out).arc(DOOR_LAYER));
                    v.extend(swing(-out).arc(DOOR_LAYER));
                }
            }
            OpeningStyle::Strip => {
                let mid = (left + right) / 2.0;
                let n = ((self.width_mm / STRIP_MM).ceil() as usize).clamp(1, MAX_STRIPS);
                let step = 2.0 * hw / n as f64;
                for k in 0..n {
                    let x = -hw + k as f64 * step;
                    // Each strip laps over the next one.
                    v.push(line(DOOR_LAYER, Vec2::new(x, mid - u(20.0)), Vec2::new(x + 1.2 * step, mid + u(20.0))));
                }
            }
            OpeningStyle::Roller => {
                let half = hw + u(OVERLAP_MM);
                v.push(across(-half, half, 0.0));
                v.push(rect(-half, half, y(0.0), y(u(ROLLER_BOX_MM))));
            }
            OpeningStyle::Sectional => {
                v.push(across(-hw - u(OVERLAP_MM), hw + u(OVERLAP_MM), 0.0));
                // The tracks under the ceiling, as long as the door is high, and how far the panels are along them.
                let len = u(self.height_mm);
                v.extend([rail(-hw, len), rail(hw, len)]);
                v.push(line(DOOR_LAYER, Vec2::new(-hw, y(len)), Vec2::new(hw, y(len))));
                if open > 0.0 {
                    v.push(rect(-hw, hw, y(len * (1.0 - open)), y(len)));
                }
            }
            OpeningStyle::SectionalSide => {
                // The panels turn the corner and run along the side wall.
                let run = 2.0 * hw * open;
                let (near, far) = (to * hw, -to * hw);
                if open < 1.0 {
                    v.push(across(near, far + to * run, 0.0));
                }
                v.push(rail(near, 2.0 * hw));
                if open > 0.0 {
                    v.push(rect(near, near - to * t, y(0.0), y(run)));
                }
            }
            OpeningStyle::TiltingFlush => {
                // Behind the wall, so that it never stands out of it; open, under the ceiling.
                let depth = u(self.height_mm) * open;
                v.push(across(-hw, hw, 0.0));
                v.push(line(DOOR_LAYER, Vec2::new(-hw, y(0.0)), Vec2::new(hw, y(t))));
                v.push(line(DOOR_LAYER, Vec2::new(-hw, y(t)), Vec2::new(hw, y(0.0))));
                if open > 0.0 {
                    v.push(rect(-hw, hw, y(t), y(t + depth)));
                }
            }
            _ => {}
        }
        v
    }
}
