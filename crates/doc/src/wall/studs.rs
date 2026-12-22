//! The studs of a framed wall: a component of a style can say its studs (width along the wall, spacing, length), and the wall then draws each one in plan
//! and counts them for the takeoff. Studs are placed from the start of each straight segment, one at each end, none across an opening; trimmers, headers and
//! cripples around openings are not drawn or counted.

use cadcraft_color::Color;
use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::{ComponentFunction, Join, WALL_LAYER, WALL_PATTERN_LAYER, WallParams, WallPiece, invalid};
use crate::{EntityKind, Hatch, HatchLoop, LwPolyline, Result};

/// The studs of one component.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudSpec {
    /// Along the wall, mm (the other side of the section is the thickness of the component).
    pub width_mm: f64,
    /// Centre to centre, mm.
    pub spacing_mm: f64,
    /// The length of one stud, mm; `None` for the height of the wall (a timber stud is cut from a board, so the style can say 3000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    #[serde(default)]
    pub color: Color,
    /// Every stud doubled (two side by side), whatever the height of the wall.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubled: bool,
    /// The studs are doubled when the wall is higher than this, mm. `None`: no such rule; the limit depends on the profile, the spacing and the
    /// boards, so it is the user's own value (from the maker's tables or the code that applies), never one chosen here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_above_mm: Option<f64>,
    /// The rails the studs sit in (the plates of a timber frame, the top and bottom tracks of a metal one): how many rows run along the whole
    /// wall at the top and at the bottom. They are not drawn (hidden behind the studs in plan), only counted.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rails_top: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rails_bottom: u8,
    /// The length of one rail as it is bought, mm (3000 for a metal track, 6000 for a timber plate); `None`: the length of the wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rail_length_mm: Option<f64>,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

impl StudSpec {
    /// Whether the studs of a wall `height_mm` high are doubled: asked for, or the wall is above the height set.
    pub fn is_doubled(&self, height_mm: f64) -> bool {
        self.doubled || self.double_above_mm.is_some_and(|h| height_mm > h)
    }

    pub(super) fn validate(&self, name: &str) -> Result<()> {
        let ok = |v: f64, max: f64| v.is_finite() && v > 0.0 && v <= max;
        if !self.double_above_mm.is_none_or(|h| ok(h, 20_000.0)) {
            return Err(invalid(format!("Component \"{name}\": the height above which the studs are doubled must be above 0.")));
        }
        if self.rails_top > 10 || self.rails_bottom > 10 || !self.rail_length_mm.is_none_or(|l| ok(l, 20_000.0)) {
            return Err(invalid(format!("Component \"{name}\": at most 10 rows of rails, each a length above 0.")));
        }
        if !ok(self.width_mm, 2000.0) || !ok(self.spacing_mm, 5000.0) || self.spacing_mm < self.width_mm || !self.length_mm.is_none_or(|l| ok(l, 20_000.0)) {
            return Err(invalid(format!("Component \"{name}\": the studs need a width, a spacing (at least the width) and a length above 0.")));
        }
        Ok(())
    }
}

/// How many studs of one component a wall has.
#[derive(Clone, Debug, PartialEq)]
pub struct StudCount {
    pub component: String,
    /// The section, mm: along the wall, then across it.
    pub width_mm: f64,
    pub depth_mm: f64,
    pub length_mm: f64,
    /// Doubled studs count twice: `count` is the number of pieces.
    pub count: usize,
    pub doubled: bool,
    /// The row counts the rails (plates, tracks) of the component, not its studs: `length_mm` is then the length of one bar.
    pub rail: bool,
}

/// One stud: its component, and its four corners in the block's coordinates.
struct Stud {
    component: usize,
    corners: [Vec2; 4],
}

/// The centres of the studs along a segment `length` long (drawing units): from `width / 2` every `spacing`, then one against the far end.
fn centres(length: f64, width: f64, spacing: f64) -> Vec<f64> {
    if length < width {
        return Vec::new();
    }
    let last_at = length - width / 2.0;
    let mut v = Vec::new();
    let mut at = width / 2.0;
    while at <= last_at + 1e-9 {
        v.push(at);
        at += spacing;
    }
    match v.last().copied() {
        Some(l) if last_at - l > 2.0 * width => v.push(last_at),
        Some(l) if last_at - l > 1e-9 => {
            if let Some(x) = v.last_mut() {
                *x = last_at;
            }
        }
        _ => {}
    }
    v
}

impl WallParams {
    fn studs(&self, joins: &[Join]) -> Vec<Stud> {
        if self.bulges.iter().any(|b| *b != 0.0) || self.style.components.iter().all(|c| c.studs.is_none()) {
            return Vec::new();
        }
        let bounds = self.boundaries();
        let n = joins.len();
        let segs = if self.closed { n } else { n.saturating_sub(1) };
        let mut out = Vec::new();
        for i in 0..segs {
            let (Some(a), Some(b)) = (joins.get(i), joins.get((i + 1) % n)) else { continue };
            let length = a.at.dist(b.at);
            if length <= 0.0 {
                continue;
            }
            let d = (b.at - a.at) * (1.0 / length);
            let normal = d.perp();
            let cuts: Vec<(f64, f64)> = self.joints.openings.iter().filter(|o| o.segment == i).map(|o| (o.from, o.to)).collect();
            for (k, (c, pair)) in self.style.components.iter().zip(bounds.windows(2)).enumerate() {
                let (Some(st), Some(&outer), Some(&inner)) = (c.studs, pair.first(), pair.get(1)) else { continue };
                if c.thickness <= 0.0 || c.function == ComponentFunction::Membrane {
                    continue;
                }
                let w = self.units.to_units(st.width_mm) * if st.is_doubled(self.height) { 2.0 } else { 1.0 };
                for at in centres(length, w, self.units.to_units(st.spacing_mm)) {
                    if cuts.iter().any(|(from, to)| at + w / 2.0 > *from && at - w / 2.0 < *to) {
                        continue;
                    }
                    let (p0, p1) = (a.at + d * (at - w / 2.0), a.at + d * (at + w / 2.0));
                    out.push(Stud { component: k, corners: [p0 + normal * outer, p1 + normal * outer, p1 + normal * inner, p0 + normal * inner] });
                }
            }
        }
        out
    }

    /// The studs as pieces of the wall: an outline each, and one solid hatch per component.
    pub(super) fn stud_pieces(&self, joins: &[Join]) -> Vec<WallPiece> {
        let studs = self.studs(joins);
        let mut out: Vec<WallPiece> = studs
            .iter()
            .map(|s| {
                let vertices = s.corners.iter().copied().map(PolyVertex::new).collect();
                let kind = EntityKind::LwPolyline(LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false });
                WallPiece { layer: WALL_LAYER, color: Color::ByLayer, kind }
            })
            .collect();
        for (k, c) in self.style.components.iter().enumerate() {
            let Some(st) = c.studs else { continue };
            let loops: Vec<HatchLoop> = studs
                .iter()
                .filter(|s| s.component == k)
                .map(|s| HatchLoop { boundary_flags: None, vertices: s.corners.iter().copied().map(PolyVertex::new).collect(), outer: true, sources: Vec::new() })
                .collect();
            if loops.is_empty() {
                continue;
            }
            let hatch = Hatch {
                pattern: "SOLID".into(),
                solid: true,
                loops,
                scale: 1.0,
                angle: 0.0,
                associative: false,
                style: 0,
                elevation: 0.0,
                gradient: None,
                origin: Vec2::ZERO,
                background: None,
                pattern_lines: Vec::new(),
                pixel_size: None,
            };
            out.push(WallPiece { layer: WALL_PATTERN_LAYER, color: st.color, kind: EntityKind::Hatch(hatch) });
        }
        out
    }

    /// The studs of the wall by component, for the takeoff: how many, their section and their length.
    pub fn stud_counts(&self) -> Vec<StudCount> {
        let reach = self.boundaries().iter().fold(0.0_f64, |m, b| m.max(b.abs()));
        let Ok(joins) = super::joins(&self.centreline(), self.closed, reach) else { return Vec::new() };
        let studs = self.studs(&joins);
        // The length of the wall along its segments, mm: the rails run over all of it.
        let n = joins.len();
        let segs = if self.closed { n } else { n.saturating_sub(1) };
        let along_mm: f64 = (0..segs).filter_map(|i| Some(joins.get(i)?.at.dist(joins.get((i + 1) % n)?.at))).sum::<f64>() * self.units.mm_per_unit;
        let mut out = Vec::new();
        for (k, c) in self.style.components.iter().enumerate() {
            let Some(st) = c.studs else { continue };
            let doubled = st.is_doubled(self.height);
            let count = studs.iter().filter(|s| s.component == k).count() * if doubled { 2 } else { 1 };
            if count > 0 {
                out.push(StudCount {
                    component: c.name.clone(),
                    width_mm: st.width_mm,
                    depth_mm: c.thickness,
                    length_mm: st.length_mm.unwrap_or(self.height),
                    count,
                    doubled,
                    rail: false,
                });
            }
            let rows = usize::from(st.rails_top) + usize::from(st.rails_bottom);
            if rows > 0 && along_mm > 0.0 && c.thickness > 0.0 {
                let bar = st.rail_length_mm.unwrap_or(along_mm);
                out.push(StudCount {
                    component: c.name.clone(),
                    width_mm: st.width_mm,
                    depth_mm: c.thickness,
                    length_mm: bar,
                    // Bars end to end, the offcut of one row starting the next.
                    count: (along_mm * rows as f64 / bar - 1e-9).ceil().max(1.0) as usize,
                    doubled: false,
                    rail: true,
                });
            }
        }
        out
    }
}
