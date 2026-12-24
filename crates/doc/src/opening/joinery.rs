//! How the leaves of a door or a window are drawn at the angle they are open to, and a window with its frame, its leaves and its outer sill.

use cadcraft_geom::{PolyVertex, Vec2, Vec3};

use super::{OpeningKind, OpeningParams, OpeningStyle, WINDOW_LAYER};
use crate::ventilation::HvacPiece;
use crate::{Arc, EntityKind, Line, LwPolyline};

/// The width of a window's frame at each jamb, its depth across the wall, and the depth of a leaf, mm.
const FRAME_MM: f64 = 50.0;
const FRAME_DEPTH_MM: f64 = 100.0;
const SASH_MM: f64 = 50.0;
/// A window wider than this has two leaves unless its style says so, mm.
const ONE_LEAF_MM: f64 = 800.0;

fn outline(layer: &'static str, corners: &[Vec2], closed: bool) -> HvacPiece {
    let vertices = corners.iter().map(|p| PolyVertex::new(*p)).collect();
    HvacPiece { layer, kind: EntityKind::LwPolyline(LwPolyline { vertices, closed, const_width: 0.0, elevation: 0.0, plinegen: false }) }
}

fn line(layer: &'static str, a: Vec2, b: Vec2) -> HvacPiece {
    HvacPiece { layer, kind: EntityKind::Line(Line { a: Vec3::new(a.x, a.y, 0.0), b: Vec3::new(b.x, b.y, 0.0) }) }
}

/// A leaf hinged at `hinge`: `along` the way it lies when closed, `out` the side it swings to, `len` long, open to `deg`. The leaf's own axes, and
/// the arc of its swing (none when it is closed).
pub(super) struct Swing {
    hinge: Vec2,
    /// The way the leaf points, and the way across it (from its outer face to its inner one when it is closed).
    pub(super) dir: Vec2,
    pub(super) across: Vec2,
    len: f64,
    turned: Option<(f64, f64)>,
}

impl Swing {
    pub(super) fn new(hinge: Vec2, along: Vec2, out: Vec2, len: f64, deg: f64) -> Swing {
        let (sin, cos) = deg.to_radians().sin_cos();
        // (a quarter turn is drawn square, with no rounding left)
        let (sin, cos) = if deg == 90.0 { (1.0, 0.0) } else { (sin, cos) };
        let (closed, ccw) = (along.y.atan2(along.x), along.cross(out) > 0.0);
        let turn = deg.to_radians();
        let start = if ccw { closed } else { closed - turn };
        let start = start.rem_euclid(std::f64::consts::TAU);
        Swing { hinge, dir: along * cos + out * sin, across: out * cos - along * sin, len, turned: (deg > 0.0).then_some((start, start + turn)) }
    }

    pub(super) fn at(&self, along: f64, across: f64) -> Vec2 {
        self.hinge + self.dir * along + self.across * across
    }

    /// The leaf between the two depths `from` and `to` across it.
    pub(super) fn leaf(&self, layer: &'static str, from: f64, to: f64) -> HvacPiece {
        outline(layer, &[self.at(0.0, from), self.at(0.0, to), self.at(self.len, to), self.at(self.len, from)], true)
    }

    pub(super) fn arc(&self, layer: &'static str) -> Option<HvacPiece> {
        let (start, end) = self.turned?;
        let center = Vec3::new(self.hinge.x, self.hinge.y, 0.0);
        Some(HvacPiece { layer, kind: EntityKind::Arc(Arc { center, radius: self.len, start, end }) })
    }
}

impl OpeningParams {
    /// How far the leaves are open: degrees for one that swings, percent of its run for one that slides. An opening that does not say it is drawn
    /// as it always was: a swinging leaf square to the wall, a sliding one closed.
    pub fn open(&self) -> f64 {
        self.open_deg.unwrap_or(if self.style == OpeningStyle::Sliding { 0.0 } else { 90.0 })
    }

    /// Whether it is a window drawn with its frame and its leaves; one of an older drawing keeps the lines it had.
    pub(super) fn framed(&self) -> bool {
        self.kind == OpeningKind::Window
            && self.open_deg.is_some()
            && matches!(self.style, OpeningStyle::Standard | OpeningStyle::Casement | OpeningStyle::DoubleCasement)
    }

    /// Whether a window drawn with its leaves has two.
    pub(super) fn two_leaves(&self) -> bool {
        match self.style {
            OpeningStyle::Casement => false,
            OpeningStyle::DoubleCasement => true,
            _ => self.width_mm > ONE_LEAF_MM,
        }
    }

    /// The outer sill: a band standing out of the face away from the side the leaves swing to, longer than the opening at both ends.
    pub(super) fn outer_sill(&self) -> Option<HvacPiece> {
        if self.kind != OpeningKind::Window || self.style == OpeningStyle::Skylight || self.sill_out_mm <= 0.0 {
            return None;
        }
        let u = |mm: f64| self.units.to_units(mm);
        let face = if self.flip_side { u(self.left_mm) } else { u(self.right_mm) };
        let out = face + if self.flip_side { u(self.sill_out_mm) } else { -u(self.sill_out_mm) };
        let x = u(self.width_mm / 2.0 + self.sill_over_mm);
        Some(outline(WINDOW_LAYER, &[Vec2::new(-x, face), Vec2::new(-x, out), Vec2::new(x, out), Vec2::new(x, face)], false))
    }

    /// A window between its jambs: its frame, its leaves open as far as they are, with their glass, and the inner sill.
    pub(super) fn window_joinery(&self) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (hw, left, right) = (u(self.width_mm) / 2.0, u(self.left_mm), u(self.right_mm));
        let mid = (left + right) / 2.0;
        let frame = u(FRAME_MM).min(hw / 4.0);
        let depth = (u(FRAME_DEPTH_MM) / 2.0).min((left - right) / 2.0);
        let sash = (u(SASH_MM) / 2.0).min(depth);
        let inside = Vec2::new(0.0, if self.flip_side { -1.0 } else { 1.0 });
        let mut v = Vec::new();
        for s in [-1.0, 1.0] {
            let (x0, x1) = (s * hw, s * (hw - frame));
            v.push(outline(WINDOW_LAYER, &[Vec2::new(x0, mid - depth), Vec2::new(x1, mid - depth), Vec2::new(x1, mid + depth), Vec2::new(x0, mid + depth)], true));
        }
        let clear = 2.0 * (hw - frame);
        let hinges: &[(f64, f64)] = match (self.two_leaves(), self.flip_hand) {
            (true, _) => &[(-1.0, 0.5), (1.0, 0.5)],
            (false, false) => &[(-1.0, 1.0)],
            (false, true) => &[(1.0, 1.0)],
        };
        for &(end, share) in hinges {
            let hinge = Vec2::new(end * (hw - frame), mid) + inside * sash;
            let swing = Swing::new(hinge, Vec2::new(-end, 0.0), inside, clear * share, self.open());
            v.push(swing.leaf(WINDOW_LAYER, -2.0 * sash, 0.0));
            let (a, b) = (frame, clear * share - frame);
            v.extend([a, b].map(|x| line(WINDOW_LAYER, swing.at(x, -2.0 * sash), swing.at(x, 0.0))));
            v.push(line(WINDOW_LAYER, swing.at(a, -sash), swing.at(b, -sash)));
            v.extend(swing.arc(WINDOW_LAYER));
        }
        let inner = if self.flip_side { right } else { left };
        v.push(line(WINDOW_LAYER, Vec2::new(-hw, inner), Vec2::new(hw, inner)));
        v
    }
}
