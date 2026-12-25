//! What finishes a window outside: its sill and what it is made of, the flashing that covers it and the drip of the leaves; and the window styles,
//! which are these choices, with the frame, the glass and the U of the window, under a name.

use std::collections::BTreeMap;

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::joinery::{line, outline};
use super::{OpeningKind, OpeningParams, OpeningStyle, WINDOW_LAYER};
use crate::ventilation::{HvacPiece, OpeningThermal};

/// How far the sill of a new window stands out of the wall and goes past each side, mm.
pub const SILL_OUT_MM: f64 = 45.0;
pub const SILL_OVER_MM: f64 = 50.0;

/// What the outer sill of a window is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SillKind {
    /// No outer sill.
    #[default]
    None,
    /// Concrete or reconstituted stone.
    Concrete,
    Stone,
    /// Terracotta tiles.
    Terracotta,
    /// Bricks laid on edge.
    Brick,
    /// A folded aluminium sheet.
    Aluminium,
    Zinc,
}

impl SillKind {
    pub const ALL: [SillKind; 7] =
        [SillKind::None, SillKind::Concrete, SillKind::Stone, SillKind::Terracotta, SillKind::Brick, SillKind::Aluminium, SillKind::Zinc];

    /// The name a command takes.
    pub fn name(self) -> &'static str {
        match self {
            SillKind::None => "none",
            SillKind::Concrete => "concrete",
            SillKind::Stone => "stone",
            SillKind::Terracotta => "terracotta",
            SillKind::Brick => "brick",
            SillKind::Aluminium => "aluminium",
            SillKind::Zinc => "zinc",
        }
    }

    /// The name shown, in English.
    pub fn label(self) -> &'static str {
        match self {
            SillKind::None => "None",
            SillKind::Concrete => "Concrete",
            SillKind::Stone => "Stone",
            SillKind::Terracotta => "Terracotta tiles",
            SillKind::Brick => "Bricks on edge",
            SillKind::Aluminium => "Aluminium",
            SillKind::Zinc => "Zinc",
        }
    }

    pub fn parse(text: &str) -> Option<SillKind> {
        SillKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(text.trim()))
    }

    /// From one joint to the next along the sill, mm; `None` for a sill in one piece.
    fn joints_mm(self) -> Option<f64> {
        match self {
            SillKind::Terracotta => Some(200.0),
            SillKind::Brick => Some(70.0),
            _ => None,
        }
    }
}

/// The choices a window style keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFinish {
    pub sill_kind: SillKind,
    pub sill_out_mm: f64,
    pub sill_over_mm: f64,
    pub flashing_mm: f64,
    pub drip: bool,
    pub thermal: OpeningThermal,
}

impl OpeningParams {
    /// The outer sill it has: none for what is not a window or stands out of nothing. A window that has a sill and does not say of what has one of
    /// concrete.
    pub fn sill(&self) -> SillKind {
        if self.kind != OpeningKind::Window || self.style == OpeningStyle::Skylight || self.sill_out_mm <= 0.0 {
            return SillKind::None;
        }
        self.sill_kind.unwrap_or(SillKind::Concrete)
    }

    /// The length of the outer sill, mm.
    pub fn sill_length_mm(&self) -> f64 {
        self.width_mm + 2.0 * self.sill_over_mm
    }

    /// Whether there is a drip at the foot of its leaves: only a window that opens has one.
    pub fn has_drip(&self) -> bool {
        self.drip && self.kind == OpeningKind::Window && !matches!(self.style, OpeningStyle::Fixed | OpeningStyle::Skylight)
    }

    pub fn finish(&self) -> WindowFinish {
        WindowFinish {
            sill_kind: self.sill(),
            sill_out_mm: self.sill_out_mm,
            sill_over_mm: self.sill_over_mm,
            flashing_mm: self.flashing_mm,
            drip: self.drip,
            thermal: self.thermal,
        }
    }

    pub fn set_finish(&mut self, f: &WindowFinish) {
        self.sill_kind = Some(f.sill_kind);
        (self.sill_out_mm, self.sill_over_mm, self.flashing_mm, self.drip) = (f.sill_out_mm, f.sill_over_mm, f.flashing_mm, f.drip);
        self.thermal = f.thermal;
    }

    /// The outer sill, a band standing out of the face away from the side the leaves swing to, longer than the opening at both ends, with the joints
    /// of its tiles or bricks; and the edge of the flashing over it.
    pub(super) fn outer_sill(&self) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        // Out of the wall: to the left when the leaves swing to the right.
        let (face, out) = if self.flip_side { (u(self.left_mm), 1.0) } else { (u(self.right_mm), -1.0) };
        let mut v = Vec::new();
        let kind = self.sill();
        if kind != SillKind::None {
            let (x, y) = (u(self.sill_length_mm() / 2.0), face + out * u(self.sill_out_mm));
            v.push(outline(WINDOW_LAYER, &[Vec2::new(-x, face), Vec2::new(-x, y), Vec2::new(x, y), Vec2::new(x, face)], false));
            if let Some(joint) = kind.joints_mm() {
                let n = (self.sill_length_mm() / joint).round().max(1.0) as u32;
                let at = |i: u32| -x + 2.0 * x * f64::from(i) / f64::from(n);
                v.extend((1..n).map(|i| line(WINDOW_LAYER, Vec2::new(at(i), face), Vec2::new(at(i), y))));
            }
        }
        if self.kind == OpeningKind::Window && self.style != OpeningStyle::Skylight && self.flashing_mm > 0.0 {
            let (x, y) = (u(self.width_mm / 2.0), face + out * u(self.flashing_mm));
            v.push(line(WINDOW_LAYER, Vec2::new(-x, y), Vec2::new(x, y)));
        }
        v
    }
}

impl crate::Drawing {
    /// The window styles of the drawing: those its windows carry, by name.
    pub fn window_styles(&self) -> BTreeMap<String, WindowFinish> {
        let mut styles = BTreeMap::new();
        for p in self.model.iter().filter_map(|e| super::opening_of(e)).filter(|p| !p.window_style.is_empty()) {
            styles.entry(p.window_style.clone()).or_insert_with(|| p.finish());
        }
        styles
    }
}
