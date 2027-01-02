//! The pieces a duct is made of in the workshop: its lengths between two joints, its elbow, its reducer, its offsets. A run carries a mark (`G12`), its
//! pieces are `G12-1`, `G12-2`… in the order they come along it, so a run made longer never takes the number of another. One rule says where the pieces
//! are, for the plan, the list and the 3D view.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::takeoff::{STEEL_KG_PER_M2_MM, sheet_thickness_mm, tr};
use super::{DuctParams, DuctShape, HvacPiece, SheetCell, Workbook, accessory_of, duct_of, invalid, label};
use crate::{Drawing, EntityKind, Handle, Result};

/// The layer the marks are written on.
pub const PIECE_LAYER: &str = "M-HVAC-PIECE";
/// Most characters of the mark of a run.
pub const MAX_PIECE_MARK: usize = 20;
/// A length shorter than this between two joints is not a piece, mm.
const LEAST_MM: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PieceKind {
    Straight,
    Elbow,
    Reducer,
    /// A change of level in the run: its elbows and what is between them.
    Offset,
    Flexible,
}

impl PieceKind {
    pub const ALL: [PieceKind; 5] = [PieceKind::Straight, PieceKind::Elbow, PieceKind::Reducer, PieceKind::Offset, PieceKind::Flexible];

    pub fn name(self) -> &'static str {
        match self {
            PieceKind::Straight => "Straight duct",
            PieceKind::Elbow => "Elbow",
            PieceKind::Reducer => "Reducer",
            PieceKind::Offset => "Duct offset",
            PieceKind::Flexible => "Flexible duct",
        }
    }
}

/// One piece of a run, in the run's own axes.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceCut {
    pub kind: PieceKind,
    /// Where it starts and ends along the run, mm.
    pub from_mm: f64,
    pub to_mm: f64,
    /// Its own length, mm: along the axis of an elbow, along the slope of a sloping run.
    pub length_mm: f64,
    /// The angle of an elbow, the size a reducer starts from, the height of an offset.
    pub detail: String,
}

/// One piece of the drawing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctPiece {
    pub run: Handle,
    pub mark: String,
    pub cut: PieceKind,
    pub air: super::AirDirection,
    pub size: String,
    pub detail: String,
    pub length_mm: f64,
    pub insulation_mm: Option<f64>,
    /// The bare sheet, by the indicative thickness of [`sheet_thickness_mm`]; `None` for a flexible duct.
    pub weight_kg: Option<f64>,
    /// The accessories that sit on it, by the code the plan writes, each with how far it is from the start of the piece, mm.
    pub accessories: Vec<(String, f64)>,
    pub level: String,
    /// Its middle on the axis of the run, and the way the run goes.
    pub at: Vec2,
    pub along: Vec2,
}

impl DuctPiece {
    /// "CCF 1200 mm": the accessories on the piece and where they are from its start.
    pub fn accessories_text(&self) -> String {
        self.accessories.iter().map(|(code, at)| format!("{code} {at:.0} mm")).collect::<Vec<_>>().join(", ")
    }
}

/// A piece as the quantities list it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceLine {
    pub mark: String,
    pub name: String,
    pub size: String,
    pub detail: String,
    pub length_mm: f64,
    pub air: super::AirDirection,
    pub insulation_mm: Option<f64>,
    pub weight_kg: Option<f64>,
    pub accessories: String,
}

impl PieceLine {
    pub(super) fn of(p: &DuctPiece) -> PieceLine {
        PieceLine {
            mark: p.mark.clone(),
            name: p.cut.name().into(),
            size: p.size.clone(),
            detail: p.detail.clone(),
            length_mm: p.length_mm.round(),
            air: p.air,
            insulation_mm: p.insulation_mm,
            weight_kg: p.weight_kg.map(|w| (w * 10.0).round() / 10.0),
            accessories: p.accessories_text(),
        }
    }
}

/// The sheet of the pieces, when there are some.
pub(super) fn piece_sheet(pieces: &[PieceLine], wb: &mut Workbook, lang: &str) -> Result<()> {
    use SheetCell as C;
    if pieces.is_empty() {
        return Ok(());
    }
    let t = |k: &str| tr(lang, k);
    let heads = ["Mark", "Type", "Size", "Detail", "Length (mm)", "Air", "Insulation (mm)", "Weight (kg)", "Accessories"];
    let mut rows = vec![heads.iter().map(|c| C::head(t(c))).collect::<Vec<_>>()];
    let number = |v: Option<f64>| v.map_or(C::Empty, C::Num);
    rows.extend(pieces.iter().map(|p| {
        vec![
            C::text(p.mark.clone()),
            C::text(t(&p.name)),
            C::text(p.size.clone()),
            C::text(p.detail.clone()),
            C::Num(p.length_mm),
            C::text(t(p.air.name())),
            number(p.insulation_mm),
            number(p.weight_kg),
            C::text(p.accessories.clone()),
        ]
    }));
    wb.sheet(&t("Fabrication pieces"), rows)
}

impl DuctParams {
    pub(super) fn check_piece_mark(&self) -> Result<()> {
        if self.piece_mark.chars().count() > MAX_PIECE_MARK || self.piece_mark.chars().any(char::is_control) {
            return Err(invalid(format!("The mark of a duct run has at most {MAX_PIECE_MARK} characters.")));
        }
        Ok(())
    }

    /// The pieces of the run, in their order along it.
    pub fn piece_cuts(&self) -> Vec<PieceCut> {
        let mm = self.units.mm_per_unit;
        let total = self.length * mm;
        // The straight part of a sloping run is longer than its plan.
        let slope = self.slope_factor();
        let cut = |kind, from_mm: f64, to_mm: f64| PieceCut { kind, from_mm, to_mm, length_mm: to_mm - from_mm, detail: String::new() };
        if self.flexible {
            return vec![PieceCut { length_mm: (self.length_m() - self.extra_m) * 1000.0, ..cut(PieceKind::Flexible, 0.0, total) }];
        }
        let (x0, x1) = self.straight_range();
        let (s0, s1) = (x0 * mm, x1 * mm);
        let mut out = Vec::new();
        if let Some(e) = self.elbow {
            let (from_mm, to_mm) = if e.at_end { (total - self.trim_end_mm, total) } else { (0.0, self.trim_start_mm) };
            out.push(PieceCut {
                length_mm: e.radius_mm * e.angle_deg.abs().to_radians(),
                detail: format!("{:.0}°", e.angle_deg.abs()),
                ..cut(PieceKind::Elbow, from_mm, to_mm)
            });
        }
        if let (Some(r), Some((_, len, at_end))) = (self.reducer, self.cone()) {
            let (from_mm, to_mm) = if at_end { (s1, s1 + len * mm) } else { (s0 - len * mm, s0) };
            out.push(PieceCut { detail: format!("{} / {}", r.from_label(), self.size_label()), ..cut(PieceKind::Reducer, from_mm, to_mm) });
        }
        // The changes of level inside the run, then the lengths between them, cut at the joints.
        let jogs = self.jogs.iter().map(|j| (j.elbows_mm()[0], j.elbows_mm()[3], j.shift_mm, true));
        let steps = self.steps.iter().map(|t| (t.at_mm, t.at_mm + t.shift_mm.abs(), t.shift_mm, false));
        let mut offsets: Vec<_> =
            jogs.chain(steps).map(|(a, b, h, twice)| (a.max(s0), b.min(s1), h, twice)).filter(|o| o.1 - o.0 > LEAST_MM).collect();
        offsets.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Up to the very ends, where the plan leaves a joint out for want of room: no piece is longer than the lengths the run is made of.
        let joints: Vec<f64> = self.joint_xs((x0, x1), 0.0).into_iter().map(|x| x * mm).collect();
        let lengths = |from: f64, to: f64, out: &mut Vec<PieceCut>| {
            let mut ends: Vec<f64> = joints.iter().copied().filter(|x| *x > from && *x < to).collect();
            ends.push(to);
            ends.sort_by(f64::total_cmp);
            let mut start = from;
            for end in ends {
                let length_mm = (end - start) * slope;
                if length_mm > LEAST_MM {
                    out.push(PieceCut { length_mm, ..cut(PieceKind::Straight, start, end) });
                }
                start = end;
            }
        };
        let mut at = s0;
        for (from, to, height, twice) in offsets {
            if from < at - LEAST_MM {
                continue;
            }
            lengths(at, from, &mut out);
            // Down and up again for a jog, once for a step: at 45°, the slant is the height times root two.
            let slants = if twice { 2.0 } else { 1.0 };
            let h = height.abs();
            out.push(PieceCut {
                length_mm: (to - from - slants * h).max(0.0) + slants * h * std::f64::consts::SQRT_2,
                detail: format!("{h:.0} mm"),
                ..cut(PieceKind::Offset, from, to)
            });
            at = to;
        }
        lengths(at, s1, &mut out);
        out.sort_by(|a, b| a.from_mm.total_cmp(&b.from_mm));
        out
    }

    /// The mark of the piece `k` (from 0) of the run.
    fn mark_of(&self, k: usize) -> String {
        format!("{}-{}", self.piece_mark, k + 1)
    }

    /// The marks beside the run, in its own axes; none for a run without one.
    pub(super) fn mark_pieces(&self, r: f64, flip: bool) -> Vec<HvacPiece> {
        if self.piece_mark.is_empty() {
            return Vec::new();
        }
        let h = 0.8 * self.units.to_units(self.label_height_mm);
        self.piece_cuts()
            .into_iter()
            .enumerate()
            .map(|(k, c)| {
                let x = self.units.to_units((c.from_mm + c.to_mm) / 2.0);
                // Below the run, and lower for an offset, whose height is written there.
                let y = -(r + if c.kind == PieceKind::Offset { 2.4 } else { 1.0 } * h);
                let mut kind = label(Vec2::new(x, y), h, self.mark_of(k));
                if let EntityKind::Text(t) = &mut kind {
                    t.rotation = if flip { std::f64::consts::PI } else { 0.0 };
                }
                HvacPiece { layer: PIECE_LAYER, kind }
            })
            .collect()
    }

    fn piece_weight_kg(&self, c: &PieceCut) -> Option<f64> {
        let round = |d: f64| std::f64::consts::PI * d / 1000.0;
        let own = match self.shape {
            DuctShape::Round => round(self.diameter_mm),
            DuctShape::Rectangular => 2.0 * (self.width_mm + self.height_mm) / 1000.0,
        };
        let perimeter_m = match (c.kind, self.reducer) {
            (PieceKind::Flexible, _) => return None,
            (PieceKind::Reducer, Some(r)) if self.shape == DuctShape::Round => (own + round(r.from_mm)) / 2.0,
            _ => own,
        };
        Some(perimeter_m * c.length_mm / 1000.0 * sheet_thickness_mm(self) * STEEL_KG_PER_M2_MM)
    }
}

impl Drawing {
    /// The pieces of the runs that have a mark, run by run.
    pub fn duct_pieces(&self) -> Vec<DuctPiece> {
        let fitted: Vec<(Vec2, String, u64)> = self
            .model
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Insert(i) => {
                    accessory_of(e).map(|a| (Vec2::new(i.insert.x, i.insert.y), a.kind.code().to_string(), crate::storey_key(&e.common.xdata)))
                }
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for e in self.model.iter() {
            let Some((p, a, b)) = self.duct_ends(e.handle).filter(|d| !d.0.piece_mark.is_empty()) else { continue };
            let along = (b - a).normalized();
            // A block scaled by hand keeps its pieces at the same shares of its length.
            let per_mm = a.dist(b) / (p.length * p.units.mm_per_unit).max(1e-12);
            let storey = crate::storey_key(&e.common.xdata);
            let on_run: Vec<(f64, &str)> = fitted
                .iter()
                .filter(|(at, _, on)| *on == storey && (*at - a).cross(along).abs() <= per_mm * p.plan_width_mm() / 2.0)
                .map(|(at, name, _)| ((*at - a).dot(along) / per_mm, name.as_str()))
                .collect();
            let level = crate::level_of(e).unwrap_or_default();
            let cuts = p.piece_cuts();
            for (k, c) in cuts.iter().enumerate() {
                // Placed along the piece itself, which a slope makes longer than its plan. One at the very end of the run is on the last piece.
                let along_piece = c.length_mm / (c.to_mm - c.from_mm).max(1e-9);
                let to_mm = if k + 1 == cuts.len() { c.to_mm + LEAST_MM } else { c.to_mm };
                out.push(DuctPiece {
                    run: e.handle,
                    mark: p.mark_of(k),
                    cut: c.kind,
                    air: p.air,
                    size: p.size_label(),
                    detail: c.detail.clone(),
                    length_mm: c.length_mm,
                    insulation_mm: p.insulation.map(|i| i.thickness_mm),
                    weight_kg: p.piece_weight_kg(c),
                    accessories: on_run
                        .iter()
                        .filter(|x| x.0 >= c.from_mm && x.0 < to_mm)
                        .map(|x| (x.1.to_string(), (x.0 - c.from_mm) * along_piece))
                        .collect(),
                    level: level.clone(),
                    at: a + along * (per_mm * (c.from_mm + c.to_mm) / 2.0),
                    along,
                });
            }
        }
        out
    }

    /// Gives run `h` the mark of its pieces ("" takes it away). `Ok(false)` when it is no duct, or has that mark.
    pub fn set_piece_mark(&mut self, h: Handle, mark: &str) -> Result<bool> {
        let Some(mut p) = self.entity(h).and_then(|e| duct_of(e)) else { return Ok(false) };
        if p.piece_mark == mark {
            return Ok(false);
        }
        p.piece_mark = mark.to_string();
        p.check_piece_mark()?;
        self.regenerate_duct(h, &p)?;
        Ok(true)
    }
}
