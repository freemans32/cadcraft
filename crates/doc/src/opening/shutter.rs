//! The shutter of a window or a door: rolling shutters by where their box is, swinging, folding and sliding shutters, outside blinds. It
//! is drawn in plan on the outside of the wall, open as far as it says.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::OpeningParams;
use super::joinery::{Swing, line, outline};
use crate::ventilation::HvacPiece;

/// The thickness of a shutter leaf, mm.
const PANEL_MM: f64 = 30.0;
/// How far a box goes past each jamb, mm.
const BOX_OVER_MM: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShutterKind {
    /// A rolling shutter whose box is built into the masonry over the window (tunnel box).
    RollerTunnel,
    /// A rolling shutter in a box that is the lintel, or half of it.
    RollerLintel,
    /// A rolling shutter whose box is inside the room, over the window.
    RollerInside,
    /// A rolling shutter added outside, its box on the front.
    RollerRenovation,
    /// A rolling shutter made with the window, its box on the frame.
    RollerBlock,
    /// One swinging shutter.
    SwingOne,
    /// Two swinging shutters.
    SwingTwo,
    /// Shutters of narrow panels that fold into the reveals.
    Folding,
    /// Panels sliding along the front.
    Sliding,
    /// An outside blind of tilting slats.
    Blind,
}

impl ShutterKind {
    pub const ALL: [ShutterKind; 10] = [
        ShutterKind::RollerTunnel,
        ShutterKind::RollerLintel,
        ShutterKind::RollerInside,
        ShutterKind::RollerRenovation,
        ShutterKind::RollerBlock,
        ShutterKind::SwingOne,
        ShutterKind::SwingTwo,
        ShutterKind::Folding,
        ShutterKind::Sliding,
        ShutterKind::Blind,
    ];

    /// The name a command takes.
    pub fn name(self) -> &'static str {
        match self {
            ShutterKind::RollerTunnel => "rollerTunnel",
            ShutterKind::RollerLintel => "rollerLintel",
            ShutterKind::RollerInside => "rollerInside",
            ShutterKind::RollerRenovation => "rollerRenovation",
            ShutterKind::RollerBlock => "rollerBlock",
            ShutterKind::SwingOne => "swingOne",
            ShutterKind::SwingTwo => "swingTwo",
            ShutterKind::Folding => "folding",
            ShutterKind::Sliding => "sliding",
            ShutterKind::Blind => "blind",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ShutterKind::RollerTunnel => "Roller shutter, box in the masonry",
            ShutterKind::RollerLintel => "Roller shutter, lintel box",
            ShutterKind::RollerInside => "Roller shutter, inside box",
            ShutterKind::RollerRenovation => "Roller shutter, outside box",
            ShutterKind::RollerBlock => "Roller shutter, box on the window",
            ShutterKind::SwingOne => "Swinging shutter, one leaf",
            ShutterKind::SwingTwo => "Swinging shutters, two leaves",
            ShutterKind::Folding => "Folding shutters",
            ShutterKind::Sliding => "Sliding shutters",
            ShutterKind::Blind => "Outside slatted blind",
        }
    }

    pub fn parse(text: &str) -> Option<ShutterKind> {
        ShutterKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(text.trim()))
    }

    /// The height of its box when none is given, mm; `None` for a shutter that has no box.
    pub fn default_box_mm(self) -> Option<f64> {
        match self {
            ShutterKind::RollerTunnel | ShutterKind::Blind => Some(300.0),
            ShutterKind::RollerLintel | ShutterKind::RollerInside => Some(250.0),
            ShutterKind::RollerRenovation => Some(180.0),
            ShutterKind::RollerBlock => Some(200.0),
            _ => None,
        }
    }
}

impl OpeningParams {
    /// How far the shutter is open, percent: all of it when it does not say.
    pub fn shutter_open_pct(&self) -> f64 {
        self.shutter_open.unwrap_or(100.0)
    }

    /// The height of the shutter's box, mm; `None` when it has none.
    pub fn shutter_box_height_mm(&self) -> Option<f64> {
        let usual = self.shutter?.default_box_mm()?;
        Some(self.shutter_box_mm.unwrap_or(usual))
    }

    /// The shutter in plan, on the side of the wall its leaves do not swing to.
    pub(super) fn shutter_pieces(&self, layer: &'static str) -> Vec<HvacPiece> {
        let Some(kind) = self.shutter else { return Vec::new() };
        let u = |mm: f64| self.units.to_units(mm);
        let (hw, left, right) = (u(self.width_mm) / 2.0, u(self.left_mm), u(self.right_mm));
        let (face, inner, out) = if self.flip_side { (left, right, 1.0) } else { (right, left, -1.0) };
        let mid = (left + right) / 2.0;
        let t = u(PANEL_MM);
        let open = (self.shutter_open_pct() / 100.0).clamp(0.0, 1.0);
        let rect =
            |x0: f64, x1: f64, y0: f64, y1: f64| outline(layer, &[Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)], true);
        let across = |y: f64| line(layer, Vec2::new(-hw, y), Vec2::new(hw, y));
        let boxed = |y0: f64, y1: f64| rect(-hw - u(BOX_OVER_MM), hw + u(BOX_OVER_MM), y0, y1);
        // The curtain of a rolling shutter runs just outside the joinery.
        let curtain = across(mid + out * u(60.0));
        let mut v = Vec::new();
        match kind {
            ShutterKind::RollerTunnel => v.extend([curtain, boxed(mid, face)]),
            ShutterKind::RollerLintel => v.extend([curtain, boxed(inner, face)]),
            ShutterKind::RollerInside => v.extend([curtain, boxed(inner, inner - out * u(250.0))]),
            ShutterKind::RollerRenovation => v.extend([across(face + out * u(20.0)), boxed(face, face + out * u(180.0))]),
            ShutterKind::RollerBlock => v.extend([curtain, boxed(mid + out * u(60.0), mid - out * u(140.0))]),
            ShutterKind::SwingOne | ShutterKind::SwingTwo => {
                let one = kind == ShutterKind::SwingOne;
                let hinges: &[f64] = match (one, self.flip_hand) {
                    (true, false) => &[-1.0],
                    (true, true) => &[1.0],
                    (false, _) => &[-1.0, 1.0],
                };
                let len = if one { 2.0 * hw } else { hw };
                for &end in hinges {
                    let swing = Swing::new(Vec2::new(end * hw, face), Vec2::new(-end, 0.0), Vec2::new(0.0, out), len, 180.0 * open);
                    v.push(swing.leaf(layer, -t, 0.0));
                }
            }
            ShutterKind::Folding => {
                // What the panels of each side still cover, never less than their stack.
                let reach = (hw * (1.0 - open)).max(u(80.0).min(hw));
                for end in [-1.0, 1.0] {
                    let x = |k: f64| end * (hw - reach * k / 4.0);
                    for k in 0..4 {
                        let (a, b) = if k % 2 == 0 { (0.0, t * 2.0) } else { (t * 2.0, 0.0) };
                        v.push(line(layer, Vec2::new(x(f64::from(k)), face - out * a), Vec2::new(x(f64::from(k + 1)), face - out * b)));
                    }
                }
            }
            ShutterKind::Sliding => {
                for end in [-1.0, 1.0] {
                    let run = end * hw * open;
                    v.push(rect(run.min(end * hw + run), run.max(end * hw + run), face + out * u(20.0), face + out * (u(20.0) + t)));
                }
            }
            ShutterKind::Blind => {
                let n = ((self.width_mm / 150.0).ceil() as usize).clamp(2, 100);
                let step = 2.0 * hw / n as f64;
                for k in 0..n {
                    let x = -hw + k as f64 * step;
                    v.push(line(layer, Vec2::new(x, face + out * u(20.0)), Vec2::new(x + 0.6 * step, face + out * u(90.0))));
                }
            }
        }
        v
    }
}
