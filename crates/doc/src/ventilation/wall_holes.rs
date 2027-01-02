//! The holes the ducts, the pipes and the trunking need in the walls, drawn on the plan for the trade that makes them: a rectangle across the
//! wall with its cross, and a label with the size of the hole and its underside above the floor.
//!
//! A run gives a hole where its axis goes from one side of the middle of a wall to the other, unless a door or a window is open there at that
//! height or the run goes along the wall. Holes that touch are one. The 3D view finds them by the same rule.

use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::label;
use super::run_heights::{USUAL_ALTITUDE_MM, drain_rises, laid_ducts, section};
use super::{DuctShape, HvacPiece, HvacUnits, invalid, v3, xdata};
use crate::wall::Placement;
use crate::{
    Drawing, Entity, EntityKind, Handle, Line, LwPolyline, RawTag, Result, Space, WallJustification, WallParams, level_of, opening_of, same_level,
    wall_of,
};

pub const WALL_HOLE_APP: &str = "CADCRAFT_WALLHOLE";
const XDATA_FORMAT: &str = "WALLHOLE1";
pub const WALL_HOLE_LAYER: &str = "M-HVAC-HOLES";
/// The most holes drawn.
pub const MAX_WALL_HOLES: usize = 5000;
/// A run at less than this angle to a wall (its sine) runs along it.
const ALONG: f64 = 0.2;

pub(super) fn wall_hole_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    (name == WALL_HOLE_LAYER).then_some(cadcraft_color::Color::True(cadcraft_color::Rgb(0xe8, 0x5d, 0x3a)))
}

/// A hole in a wall: what its block reference keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallHoleParams {
    /// Along the wall and up it, mm; a round one is as high as it is wide.
    pub width_mm: f64,
    pub height_mm: f64,
    pub round: bool,
    /// Its underside above the floor of the storey, mm.
    pub bottom_mm: f64,
    /// The thickness of the wall, mm.
    pub thick_mm: f64,
    /// Every altitude it rests on is known; else its label says it is to check.
    pub certain: bool,
    /// The wall and what goes through, as handles.
    pub wall: String,
    pub runs: Vec<String>,
    /// How many holes are labelled between the wall and this label.
    #[serde(default)]
    pub row: u32,
    pub label_height_mm: f64,
    /// The label is in French.
    #[serde(default)]
    pub french: bool,
    pub units: HvacUnits,
}

pub fn wall_hole_of(e: &Entity) -> Option<WallHoleParams> {
    xdata::from_xdata(WALL_HOLE_APP, XDATA_FORMAT, &e.common.xdata)
}

impl WallHoleParams {
    /// "300×250 Ai:2.45": the size, then the underside above the floor in metres.
    pub fn label_text(&self) -> String {
        let size = if self.round { format!("Ø{:.0}", self.width_mm) } else { format!("{:.0}×{:.0}", self.width_mm, self.height_mm) };
        let doubt = match (self.certain, self.french) {
            (true, _) => "",
            (false, true) => " (à vérifier)",
            (false, false) => " (to check)",
        };
        format!("{size} Ai:{:.2}{doubt}", self.bottom_mm / 1000.0)
    }

    /// The hole centred on the origin, the wall along the x axis.
    fn generate(&self) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (x, y, h) = (u(self.width_mm) / 2.0, u(self.thick_mm) / 2.0, u(self.label_height_mm));
        let corners = [Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)];
        let vertices = corners.iter().map(|p| PolyVertex { p: *p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
        let outline = LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false };
        let line = |a: Vec2, b: Vec2| EntityKind::Line(Line { a: v3(a), b: v3(b) });
        let at = Vec2::new(0.0, y + h * (1.0 + 1.5 * f64::from(self.row)));
        [EntityKind::LwPolyline(outline), line(corners[0], corners[2]), line(corners[1], corners[3]), label(at, h, self.label_text())]
            .into_iter()
            .map(|kind| HvacPiece { layer: WALL_HOLE_LAYER, kind })
            .collect()
    }

    fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(WALL_HOLE_APP, XDATA_FORMAT, self)
    }
}

/// How the holes are found and written.
#[derive(Clone, Debug, PartialEq)]
pub struct WallHoleAsk {
    /// Free all round what goes through, mm.
    pub clearance_mm: f64,
    pub label_height_mm: f64,
    pub french: bool,
    /// The level whose walls are pierced; none: every wall.
    pub level: Option<String>,
}

/// A hole to draw: the middle of the wall there, the direction of the wall and its level.
type Placed = (WallHoleParams, Vec2, f64, Option<String>);

/// The holes drawn.
#[derive(Clone, Debug, Default)]
pub struct WallHoles {
    /// How many drawn before went.
    pub erased: usize,
    pub holes: Vec<(Handle, WallHoleParams)>,
    /// The runs nobody gave an altitude that pass over a wall lower than they are taken to be: no hole there.
    pub over: std::collections::BTreeSet<Handle>,
}

/// A run that can go through a wall: its axis, the size of its section and its underside at both ends, mm.
pub(super) struct Run {
    pub(super) handle: Handle,
    pub(super) level: Option<String>,
    pub(super) ends: (Vec2, Vec2),
    pub(super) wide: f64,
    pub(super) tall: f64,
    pub(super) round: bool,
    pub(super) lows: (f64, f64),
    pub(super) certain: bool,
}

/// A hole on the face of a piece of wall: along it and up it, mm.
struct Cut {
    along: (f64, f64),
    up: (f64, f64),
    round: bool,
    runs: Vec<Handle>,
    certain: bool,
}

/// The cuts that touch, made into one.
fn merged(mut cuts: Vec<Cut>) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    while let Some(mut c) = cuts.pop() {
        while let Some(k) = cuts.iter().position(|o| c.along.0 < o.along.1 && o.along.0 < c.along.1 && c.up.0 < o.up.1 && o.up.0 < c.up.1) {
            let o = cuts.swap_remove(k);
            c.along = (c.along.0.min(o.along.0), c.along.1.max(o.along.1));
            c.up = (c.up.0.min(o.up.0), c.up.1.max(o.up.1));
            c.round = false;
            c.certain &= o.certain;
            c.runs.extend(o.runs);
        }
        out.push(c);
    }
    out.sort_by(|a, b| a.along.0.total_cmp(&b.along.0).then(a.up.0.total_cmp(&b.up.0)));
    out
}

/// A straight piece of the middle line of a wall, in the drawing.
struct Piece {
    segment: usize,
    a: Vec2,
    dir: Vec2,
    len: f64,
}

/// The pieces of the middle line of wall `w`, its path as drawn being on a face or in the middle.
fn pieces_of(w: &WallParams, path: &[Vec2], mirrored: bool) -> Vec<Piece> {
    let thick = w.thickness();
    let aside = match w.justification {
        WallJustification::Left => -thick / 2.0,
        WallJustification::Center => 0.0,
        WallJustification::Right => thick / 2.0,
    } * if mirrored { -1.0 } else { 1.0 };
    let count = if w.closed { path.len() } else { path.len().saturating_sub(1) };
    (0..count)
        .filter_map(|segment| {
            let (a, b) = (*path.get(segment)?, *path.get((segment + 1) % path.len())?);
            let len = a.dist(b);
            let dir = (len > 1e-9).then(|| (b - a) / len)?;
            Some(Piece { segment, a: a + dir.perp() * aside, dir, len })
        })
        .collect()
}

impl Drawing {
    /// The ducts, the pipes and the trunking of model space with their heights.
    pub(super) fn wall_hole_runs(&self) -> Vec<Run> {
        let (laid, rises) = (laid_ducts(self), drain_rises(self, 1.0 / HvacUnits::of(self).to_units(1.0)));
        let one = |e: &std::sync::Arc<Entity>| {
            let (handle, level) = (e.handle, level_of(e));
            let run = |ends, (wide, tall), round, lows, certain| Run { handle, level: level.clone(), ends, wide, tall, round, lows, certain };
            if let Some((p, a, b)) = self.duct_ends(handle) {
                let given = p.altitude_mm();
                let low = given.or_else(|| laid.get(&handle).copied())?;
                return Some(run((a, b), section(&p), p.shape == DuctShape::Round, (low, p.end_level_mm.unwrap_or(low)), given.is_some()));
            }
            if let Some((p, a, b)) = self.pipe_ends(handle) {
                let wide = p.plan_width_mm();
                let tall = p.outer_diameter_mm().max(p.dn_mm).max(p.gas_dn_mm) + 2.0 * p.insulation_mm;
                let (low, up) = (p.level_mm.unwrap_or(USUAL_ALTITUDE_MM), rises.get(&handle).copied().unwrap_or_default());
                // A slope with no way it flows says no height.
                let sure = p.level_mm.is_some() && (p.slope_pct.unwrap_or(0.0) == 0.0 || (p.service.is_gravity_drain() && p.flow_forward.is_some()));
                return Some(run((a, b), (wide, tall), wide <= tall * 1.2, (low + up.0, p.end_level_mm.unwrap_or(low) + up.1), sure));
            }
            let (p, a, b) = self.trunking_ends(handle)?;
            let low = p.level_mm.unwrap_or(USUAL_ALTITUDE_MM);
            Some(run((a, b), (p.width_mm, p.height_mm), false, (low, p.end_level_mm.unwrap_or(low)), p.level_mm.is_some()))
        };
        self.model.iter().filter_map(one).filter(|r| r.ends.0.dist(r.ends.1) > 1e-9 && r.wide > 0.0 && r.tall > 0.0).collect()
    }

    /// The bays of a wall: segment, start and end along it (drawing units), underside and top (mm).
    fn wall_bays(
        &self,
        w: &WallParams,
        path: &[Vec2],
        level: Option<&str>,
        doors: &[(Vec2, f64, f64, Option<String>)],
    ) -> Vec<(usize, f64, f64, f64, f64)> {
        let n = path.len().max(1);
        let bay = |c: &crate::wall::OpeningCut| {
            let (a, b) = (*path.get(c.segment)?, *path.get((c.segment + 1) % n)?);
            let mid = a + (b - a) * (((c.from + c.to) / 2.0) / a.dist(b).max(1e-12));
            let near = doors.iter().filter(|o| same_level(o.3.as_deref(), level) && o.0.dist(mid) <= w.thickness() + (c.to - c.from) / 2.0);
            // A cut with no door or window at it is open full height.
            let (low, high) = near.min_by(|x, y| x.0.dist(mid).total_cmp(&y.0.dist(mid))).map_or((0.0, f64::INFINITY), |o| (o.1, o.2));
            Some((c.segment, c.from, c.to, low, high))
        };
        w.joints.openings.iter().filter_map(bay).collect()
    }

    /// The holes the runs of model space need in its walls, and the runs of [`WallHoles::over`].
    fn wall_holes(&self, ask: &WallHoleAsk) -> Result<(Vec<Placed>, std::collections::BTreeSet<Handle>)> {
        if !(0.0..=500.0).contains(&ask.clearance_mm) || !(1.0..=10_000.0).contains(&ask.label_height_mm) {
            return Err(invalid("The clearance is 0 to 500 mm and the label 1 to 10000 mm high."));
        }
        let (units, runs) = (HvacUnits::of(self), self.wall_hole_runs());
        let mm = 1.0 / units.to_units(1.0);
        let (mut out, mut over) = (Vec::new(), std::collections::BTreeSet::new());
        if runs.is_empty() {
            return Ok((out, over));
        }
        let doors: Vec<_> = self
            .model
            .iter()
            .filter_map(|e| {
                let (EntityKind::Insert(i), Some(o)) = (&e.kind, opening_of(e)) else { return None };
                Some((Vec2::new(i.insert.x, i.insert.y), o.sill_mm, o.sill_mm + o.height_mm, level_of(e)))
            })
            .collect();
        for e in self.model.iter().filter(|e| crate::taken_on(ask.level.as_deref(), e)) {
            let (Some(w), EntityKind::Insert(i)) = (wall_of(e), &e.kind) else { continue };
            let place = Placement {
                insert: Vec2::new(i.insert.x, i.insert.y),
                rotation: i.rotation,
                scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
            };
            let path: Vec<Vec2> = w.centreline().iter().map(|p| place.to_world(*p)).collect();
            let level = level_of(e);
            let bays = self.wall_bays(&w, &path, level.as_deref(), &doors);
            let (thick, top) = (w.thickness() * mm, w.units.to_units(w.height) * mm);
            for piece in pieces_of(&w, &path, place.scale.x * place.scale.y < 0.0) {
                let near = runs.iter().filter(|r| same_level(r.level.as_deref(), level.as_deref()));
                let cuts = near.filter_map(|r| cut(r, &piece, &bays, thick, mm, ask.clearance_mm));
                let (above, cuts): (Vec<Cut>, Vec<Cut>) = cuts.partition(|c| c.up.0 + ask.clearance_mm >= top);
                over.extend(above.into_iter().filter(|c| !c.certain).flat_map(|c| c.runs));
                let holes = merged(cuts);
                let mut last: Vec<f64> = Vec::new();
                for c in holes {
                    let (middle, dir) = ((c.along.0 + c.along.1) / 2.0, piece.dir);
                    let mut p = WallHoleParams {
                        width_mm: c.along.1 - c.along.0,
                        height_mm: c.up.1 - c.up.0,
                        round: c.round,
                        bottom_mm: c.up.0,
                        thick_mm: thick,
                        certain: c.certain,
                        wall: e.handle.hex(),
                        runs: c.runs.iter().map(|h| h.hex()).collect(),
                        row: 0,
                        label_height_mm: ask.label_height_mm,
                        french: ask.french,
                        units,
                    };
                    // The label goes on the first row it finds free along the wall; a letter is about 0.7 of its height wide.
                    let half = p.label_text().chars().count() as f64 * ask.label_height_mm * 0.35;
                    let row = last.iter().position(|end| *end < middle - half).unwrap_or(last.len());
                    if row == last.len() {
                        last.push(0.0);
                    }
                    last[row] = middle + half;
                    p.row = u32::try_from(row).unwrap_or(0);
                    // Written to be read from below or from the right.
                    let upright = dir.x > 1e-9 || (dir.x.abs() <= 1e-9 && dir.y > 0.0);
                    let turn = if upright { dir } else { dir * -1.0 };
                    out.push((p, piece.a + dir * (middle / mm), turn.y.atan2(turn.x), level.clone()));
                    if out.len() > MAX_WALL_HOLES {
                        return Err(invalid(format!("More than {MAX_WALL_HOLES} holes: hide or erase what is not to be pierced.")));
                    }
                }
            }
        }
        Ok((out, over))
    }

    /// Draws the holes in place of those drawn before.
    pub fn draw_wall_holes(&mut self, ask: &WallHoleAsk) -> Result<WallHoles> {
        let (holes, over) = self.wall_holes(ask)?;
        let erased = self.erase_wall_holes(ask.level.as_deref());
        let mut out = Vec::with_capacity(holes.len());
        for (p, at, angle, level) in holes {
            let mut tags = p.to_xdata()?;
            if let Some(l) = level {
                tags = crate::level::with_level(&tags, &l);
            }
            let common = crate::Common { layer: WALL_HOLE_LAYER.into(), xdata: tags, ..Default::default() };
            let block = self.hvac_block(p.generate(), WALL_HOLE_LAYER);
            let insert = crate::Insert { block, insert: v3(at), rotation: angle, ..Default::default() };
            out.push((self.add(&Space::Model, common, EntityKind::Insert(insert))?, p));
        }
        Ok(WallHoles { erased, holes: out, over })
    }

    /// Erases the holes drawn in model space, on `level` when one is given; returns how many there were.
    pub fn erase_wall_holes(&mut self, level: Option<&str>) -> usize {
        let old: Vec<(Handle, String)> = self
            .model
            .iter()
            .filter(|e| wall_hole_of(e).is_some() && crate::taken_on(level, e))
            .filter_map(|e| if let EntityKind::Insert(i) = &e.kind { Some((e.handle, i.block.clone())) } else { None })
            .collect();
        for (h, _) in &old {
            self.model.remove(*h);
        }
        self.drop_unreferenced_hvac_blocks(old.iter().map(|o| o.1.clone()).collect());
        old.len()
    }
}

/// The hole run `r` needs in `piece`, when it goes through it or over it. `thick`: of the wall, mm.
fn cut(r: &Run, piece: &Piece, bays: &[(usize, f64, f64, f64, f64)], thick: f64, mm: f64, gap: f64) -> Option<Cut> {
    let ((a, b), len) = (r.ends, r.ends.0.dist(r.ends.1));
    let n = piece.dir.perp();
    let (from, to) = ((a - piece.a).dot(n), (b - piece.a).dot(n));
    // From one side of the middle of the wall to the other: a run cut in two there counts once.
    if (from <= 0.0) == (to <= 0.0) {
        return None;
    }
    let t = from / (from - to);
    let along = (a + (b - a) * t - piece.a).dot(piece.dir);
    let low = r.lows.0 + (r.lows.1 - r.lows.0) * t;
    let (sin, cos) = ((to - from).abs() / len, ((b - a).dot(piece.dir) / len).abs());
    if !(0.0..=piece.len).contains(&along) || sin < ALONG || low + r.tall <= 0.0 {
        return None;
    }
    let axis = low + r.tall / 2.0;
    if bays.iter().any(|o| o.0 == piece.segment && (o.1..=o.2).contains(&along) && (o.3..=o.4).contains(&axis)) {
        return None;
    }
    // Askew, it takes more of the wall.
    let half = (r.wide / sin + thick * cos / sin) / 2.0 + gap;
    let at = along * mm;
    Some(Cut {
        along: (at - half, at + half),
        up: (low - gap, low + r.tall + gap),
        round: r.round && cos < 0.1,
        runs: vec![r.handle],
        certain: r.certain,
    })
}
