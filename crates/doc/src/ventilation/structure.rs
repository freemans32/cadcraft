//! Structure: columns and beams in rolled steel sections (IPN, IPE, HEA, HEB, UPN), drawn in plan to scale.
//!
//! A column is a block reference at its centre, turned by the reference's rotation, drawn as the section's shape and
//! filled; it has a height and the elevation of its foot. A beam is a block reference at one end of its axis, along
//! +x in its own coordinates, drawn as a band of the flange's width with the lines of the web; it has the elevation
//! of its underside, its top being that plus the section's height. Where a beam ends on a column or on another
//! beam it stops at their face ([`Drawing::cleanup_structure`]). The data travels as extended data of one
//! registered application, like the other plan objects.

use cadcraft_geom::{PolyVertex, Vec2};
use cadcraft_hvac::{SteelSection, parse_section};
use serde::{Deserialize, Serialize};

use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, SheetCell, Workbook, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, Hatch, HatchLoop, RawTag, Result};

/// The density of reinforced concrete used for its mass, kg/m³.
pub const CONCRETE_KG_M3: f64 = 2500.0;
/// The smallest and largest side of a concrete section, mm.
const CONCRETE_SIDE_MM: (f64, f64) = (50.0, 5000.0);

/// A reinforced-concrete section of any size, typed "BA 300x500" (width x height, mm; centimetres when both are under 100) or, for a column, "BA Ø400".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConcreteSection {
    pub width_mm: f64,
    pub height_mm: f64,
    pub round: bool,
}

impl ConcreteSection {
    /// The designation, as it is kept and written: "BA 300x500" or "BA Ø400".
    pub fn designation(&self) -> String {
        // Under 100 they are read as centimetres, so they are written so.
        let (w, h) = (self.width_mm.round(), self.height_mm.round());
        let k = if w.max(h) < 100.0 { 10.0 } else { 1.0 };
        if self.round { format!("BA \u{d8}{}", w / k) } else { format!("BA {}x{}", w / k, h / k) }
    }

    /// The area of the section, m².
    pub fn area_m2(&self) -> f64 {
        if self.round { std::f64::consts::PI * (self.width_mm / 2000.0).powi(2) } else { self.width_mm * self.height_mm / 1.0e6 }
    }
}

/// The concrete section a text names ("BA 300x500", "ba 30x50", "BA Ø400", "RC 300 x 500"), when its sides are 50 to 5000 mm.
pub fn parse_concrete(text: &str) -> Option<ConcreteSection> {
    let t = text.trim();
    let lower = t.to_lowercase();
    let rest = ["ba", "rc", "béton", "beton", "concrete"].iter().find_map(|p| lower.strip_prefix(p)).map(str::trim)?;
    let rest = rest.replace(',', ".");
    let ok = |v: f64| v.is_finite() && (CONCRETE_SIDE_MM.0..=CONCRETE_SIDE_MM.1).contains(&v);
    if let Some(d) = rest.strip_prefix(['\u{f8}', 'o', 'd', 'r']) {
        let d: f64 = d.trim().parse().ok()?;
        let d = if d < 100.0 { d * 10.0 } else { d };
        return ok(d).then_some(ConcreteSection { width_mm: d, height_mm: d, round: true });
    }
    let (w, h) = rest.split_once(['x', '\u{d7}', '*'])?;
    let (w, h): (f64, f64) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    let k = if w < 100.0 && h < 100.0 { 10.0 } else { 1.0 };
    let (w, h) = (w * k, h * k);
    (ok(w) && ok(h)).then_some(ConcreteSection { width_mm: w, height_mm: h, round: false })
}

/// The shape and the mass of a section, steel or concrete: the width `b` (along x for a column), the height `h`, the mass per metre.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub b_mm: f64,
    pub h_mm: f64,
    pub kg_m: f64,
    pub steel: Option<&'static SteelSection>,
    pub concrete: Option<ConcreteSection>,
}

/// The registered application name of a structural object's extended data.
pub const STRUCT_APP: &str = "CADCRAFT_STRUCT";
/// The layer of the columns and the layer of the beams.
pub const COLUMN_LAYER: &str = "S-COLS";
pub const BEAM_LAYER: &str = "S-BEAM";
const XDATA_FORMAT: &str = "STRUCT1";
/// The sides of the polygon that draws a round concrete column.
const CIRCLE_STEPS: usize = 32;
/// Largest height of a column, length of a beam and elevation, mm.
pub const MAX_STRUCT_MM: f64 = 100_000.0;
/// The tolerance when a beam's end is taken to be on a column or on another beam, mm.
const TOUCH_MM: f64 = 1.0;
/// Most structural objects one cleanup looks at.
const MAX_JOINED: usize = 50_000;

fn default_label_mm() -> f64 {
    150.0
}

/// A column or a beam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StructKind {
    #[default]
    Column,
    Beam,
}

impl StructKind {
    pub fn name(self) -> &'static str {
        match self {
            StructKind::Column => "column",
            StructKind::Beam => "beam",
        }
    }

    pub fn parse(text: &str) -> Option<StructKind> {
        let t: String = text.trim().to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphabetic()).collect();
        match t.as_str() {
            "column" | "poteau" | "post" => Some(StructKind::Column),
            "beam" | "poutre" => Some(StructKind::Beam),
            _ => None,
        }
    }

    pub fn layer(self) -> &'static str {
        match self {
            StructKind::Column => COLUMN_LAYER,
            StructKind::Beam => BEAM_LAYER,
        }
    }

    /// The prefix of the tag a new object gets ("C1", "B2").
    pub fn tag_prefix(self) -> &'static str {
        match self {
            StructKind::Column => "C",
            StructKind::Beam => "B",
        }
    }

    /// The height a new column starts with, mm (a storey), and for a beam, nothing: its length is its two points.
    pub fn default_height_mm(self) -> f64 {
        match self {
            StructKind::Column => 3000.0,
            StructKind::Beam => 0.0,
        }
    }
}

/// A structural object: what its block reference keeps to regenerate it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructParams {
    pub kind: StructKind,
    /// The tag written beside it ("C1", "B2").
    #[serde(default)]
    pub name: String,
    /// The section's designation, as the table has it ("IPN 200").
    pub section: String,
    /// A column's foot, a beam's underside: the elevation, mm from the drawing's zero.
    #[serde(default)]
    pub elevation_mm: f64,
    /// A column's height, mm; unused by a beam.
    #[serde(default)]
    pub height_mm: f64,
    /// A beam's length along +x from the block's origin, in drawing units; 0 for a column.
    #[serde(default)]
    pub length: f64,
    /// How much of a beam's length is left out at its start and at its end, mm: where it stops at a column or a beam.
    #[serde(default)]
    pub trim_start_mm: f64,
    #[serde(default)]
    pub trim_end_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
    /// A beam drawn by one of its faces: +1 when the line it was drawn on is its left face (as it runs), -1 its right face. Changing its
    /// section keeps that face on the line; `None`, drawn by its axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_edge: Option<f64>,
    /// How much higher the far end of a beam is than its start, mm (lower when negative).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rise_mm: f64,
    /// A steel plate at each end of a beam, or at the foot and the head of a column: its thickness, mm; 0 without.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plate_mm: f64,
    /// The side of the triangular gussets under the ends of a beam, or round the foot of a column, mm; 0 without.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gusset_mm: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// How far the plate of a column goes beyond its section on each side, that of a beam above and under it, and the thickness of a gusset, mm.
const FOOT_PLATE_BEYOND_MM: f64 = 80.0;
const END_PLATE_BEYOND_MM: f64 = 40.0;
const GUSSET_THICK_MM: f64 = 10.0;
/// The bolts of a plate.
const PLATE_BOLTS: usize = 4;

fn yes() -> bool {
    true
}

impl StructParams {
    /// A column of section `section`, with a storey's height.
    pub fn column(name: &str, section: &SteelSection, units: HvacUnits) -> StructParams {
        Self::column_of(name, section.designation(), units)
    }

    /// A beam of section `section`, as long as `length` drawing units, its underside at 3 m.
    pub fn beam(name: &str, section: &SteelSection, length: f64, units: HvacUnits) -> StructParams {
        Self::beam_of(name, section.designation(), length, units)
    }

    /// A column whose section is given by its designation, steel ("HEA 200") or concrete ("BA 300x500").
    pub fn column_of(name: &str, designation: String, units: HvacUnits) -> StructParams {
        StructParams {
            kind: StructKind::Column,
            name: name.trim().to_string(),
            section: designation,
            elevation_mm: 0.0,
            height_mm: StructKind::Column.default_height_mm(),
            length: 0.0,
            trim_start_mm: 0.0,
            trim_end_mm: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
            kept_edge: None,
            rise_mm: 0.0,
            plate_mm: 0.0,
            gusset_mm: 0.0,
        }
    }

    /// A beam whose section is given by its designation, as long as `length` drawing units, its underside at 3 m.
    pub fn beam_of(name: &str, designation: String, length: f64, units: HvacUnits) -> StructParams {
        StructParams {
            kind: StructKind::Beam,
            name: name.trim().to_string(),
            section: designation,
            elevation_mm: 3000.0,
            height_mm: 0.0,
            length,
            trim_start_mm: 0.0,
            trim_end_mm: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
            kept_edge: None,
            rise_mm: 0.0,
            plate_mm: 0.0,
            gusset_mm: 0.0,
        }
    }

    /// The steel section; `None` when the table has no such one (or the section is concrete).
    pub fn section(&self) -> Option<&'static SteelSection> {
        parse_section(&self.section)
    }

    /// The concrete section; `None` for a steel one.
    pub fn concrete(&self) -> Option<ConcreteSection> {
        parse_concrete(&self.section)
    }

    /// The shape and the mass of the section, steel or concrete; `None` when it is neither.
    pub fn profile(&self) -> Option<Profile> {
        if let Some(s) = self.section() {
            return Some(Profile { b_mm: s.b_mm, h_mm: s.h_mm, kg_m: s.kg_m, steel: Some(s), concrete: None });
        }
        let c = self.concrete()?;
        Some(Profile { b_mm: c.width_mm, h_mm: c.height_mm, kg_m: c.area_m2() * CONCRETE_KG_M3, steel: None, concrete: Some(c) })
    }

    /// The designation as written beside the object: the table's for steel, "BA 300x500" for concrete.
    pub fn designation(&self) -> String {
        self.section().map(SteelSection::designation).or_else(|| self.concrete().map(|c| c.designation())).unwrap_or_default()
    }
    pub fn validate(&self) -> Result<()> {
        check_name("structural object", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.profile().is_none() {
            return Err(invalid(format!(
                "There is no section \"{}\" in the table, nor a concrete one like BA 300x500 (50 to 5000 mm).",
                self.section.chars().take(40).collect::<String>()
            )));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= MAX_STRUCT_MM) {
            return Err(invalid(format!("An elevation is within {MAX_STRUCT_MM} mm of the drawing's zero.")));
        }
        if !(0.0..=100.0).contains(&self.plate_mm) || !(0.0..=1000.0).contains(&self.gusset_mm) {
            return Err(invalid("A plate is 0 to 100 mm thick, and a gusset 0 to 1000 mm long."));
        }
        if self.concrete().is_some() && (self.plate_mm > 0.0 || self.gusset_mm > 0.0) {
            return Err(invalid("Only a steel column or beam has plates and gussets."));
        }
        match self.kind {
            StructKind::Column => {
                if !(self.height_mm.is_finite() && (10.0..=MAX_STRUCT_MM).contains(&self.height_mm)) {
                    return Err(invalid(format!("A column's height is 10 to {MAX_STRUCT_MM} mm.")));
                }
            }
            StructKind::Beam => {
                let mm = self.length_mm();
                if !(self.length.is_finite() && mm > 0.0 && mm <= MAX_STRUCT_MM) {
                    return Err(invalid(format!("A beam is more than 0 and at most {MAX_STRUCT_MM} mm long.")));
                }
                let trims = [self.trim_start_mm, self.trim_end_mm];
                if !trims.iter().all(|t| t.is_finite() && *t >= 0.0) || trims.iter().sum::<f64>() >= mm {
                    return Err(invalid("A beam's two cut ends leave something of it."));
                }
                if !(self.rise_mm.is_finite() && self.rise_mm.abs() <= 3.0 * mm) {
                    return Err(invalid("A beam rises at most three times its length in plan."));
                }
            }
        }
        Ok(())
    }

    /// A beam's length, mm.
    pub fn length_mm(&self) -> f64 {
        self.length * self.units.mm_per_unit
    }

    /// The length of a beam along its slope, mm.
    pub fn true_length_mm(&self) -> f64 {
        self.length_mm().hypot(self.rise_mm)
    }

    /// The underside of a beam at the share `t` of its length, mm; it is measured square to the floor.
    pub fn low_at_mm(&self, t: f64) -> f64 {
        self.elevation_mm + self.rise_mm * t.clamp(0.0, 1.0)
    }

    /// The height of a beam measured square to the floor: more than its section's when it slopes, mm.
    pub fn upright_mm(&self) -> f64 {
        let k = if self.length_mm() > 0.0 { self.true_length_mm() / self.length_mm() } else { 1.0 };
        self.profile().map_or(0.0, |s| s.h_mm) * k
    }

    /// The plates and the gussets, in the block's own axes, millimetres, heights above the drawing's zero.
    pub fn fittings(&self) -> super::Metalwork {
        use super::{WorkFill, WorkFinish, WorkRole};
        use cadcraft_geom::Vec3;
        let mut w = super::Metalwork::default();
        let Some(s) = self.profile().filter(|s| s.steel.is_some()) else { return w };
        let mut add = |ring: Vec<Vec3>, thick: f64, role| w.plate(ring, thick, WorkFill::Solid, role, WorkFinish::Steel);
        let (b, g) = (s.b_mm / 2.0, self.gusset_mm);
        match self.kind {
            StructKind::Column => {
                let (x, y) = (b + FOOT_PLATE_BEYOND_MM, s.h_mm / 2.0 + FOOT_PLATE_BEYOND_MM);
                let foot = self.elevation_mm + self.plate_mm;
                if self.plate_mm > 0.0 {
                    for z in [foot, self.elevation_mm + self.height_mm] {
                        add([(-x, -y), (x, -y), (x, y), (-x, y)].map(|(i, j)| Vec3::new(i, j, z)).to_vec(), self.plate_mm, WorkRole::Foot);
                    }
                }
                if g > 0.0 {
                    // One against the middle of each flange.
                    for way in [-1.0, 1.0] {
                        let (face, half) = (way * s.h_mm / 2.0, GUSSET_THICK_MM / 2.0);
                        let ring = vec![Vec3::new(half, face, foot), Vec3::new(half, face + way * g, foot), Vec3::new(half, face, foot + g)];
                        add(ring, GUSSET_THICK_MM, WorkRole::Brace);
                    }
                }
            }
            StructKind::Beam => {
                let long = self.length_mm();
                let tall = self.upright_mm();
                for (x, into) in [(self.trim_start_mm, 1.0), (long - self.trim_end_mm, -1.0)] {
                    let low = |x: f64| self.low_at_mm(x / long);
                    if self.plate_mm > 0.0 {
                        let (z0, z1) = (low(x) - END_PLATE_BEYOND_MM - g, low(x) + tall + END_PLATE_BEYOND_MM);
                        add([(-b, z0), (b, z0), (b, z1), (-b, z1)].map(|(y, z)| Vec3::new(x, y, z)).to_vec(), self.plate_mm, WorkRole::Foot);
                    }
                    if g > 0.0 {
                        let (half, far) = (GUSSET_THICK_MM / 2.0, x + into * g);
                        add(
                            vec![Vec3::new(x, half, low(x)), Vec3::new(far, half, low(far)), Vec3::new(x, half, low(x) - g)],
                            GUSSET_THICK_MM,
                            WorkRole::Brace,
                        );
                    }
                }
            }
        }
        w
    }

    /// The plates, their bolts or anchors, and the gussets, for the takeoff.
    pub fn fitting_quantities(&self) -> Vec<super::WorkQuantity> {
        use super::{WorkQuantity, WorkRole};
        let w = self.fittings();
        let (object, bolt) = match self.kind {
            StructKind::Column => ("Column", "Anchor or bolt of a plate"),
            StructKind::Beam => ("Beam", "Bolt of an end plate"),
        };
        let mut out = Vec::new();
        for p in &w.plates {
            let side = |k: usize| (p.outline[k + 1] - p.outline[k]).len();
            let (item, size, area) = if p.role == WorkRole::Foot {
                ("Steel plate", format!("{:.0}x{:.0}x{:.0} mm", side(0), side(1), p.thick_mm), side(0) * side(1))
            } else {
                ("Gusset", format!("{0:.0}x{0:.0}x{1:.0} mm", self.gusset_mm, p.thick_mm), self.gusset_mm * self.gusset_mm / 2.0)
            };
            let mass = area / 1.0e6 * p.thick_mm * super::takeoff::STEEL_KG_PER_M2_MM;
            let line = WorkQuantity { count: Some(1), mass_kg: Some(mass), ..WorkQuantity::new(object, item, size) };
            super::metalwork::add_quantities(&mut out, vec![line]);
        }
        let plates = w.count(WorkRole::Foot);
        if plates > 0 {
            out.push(WorkQuantity { count: Some(plates * PLATE_BOLTS), ..WorkQuantity::new(object, bolt, "M16") });
        }
        out
    }

    /// The top of a beam, mm (its underside and the section's height); a column's top (its foot and its height).
    pub fn top_mm(&self) -> f64 {
        match self.kind {
            StructKind::Column => self.elevation_mm + self.height_mm,
            StructKind::Beam => self.elevation_mm.max(self.elevation_mm + self.rise_mm) + self.upright_mm(),
        }
    }

    /// The mass, kg: the section's mass per metre by the column's height or the beam's length.
    pub fn mass_kg(&self) -> f64 {
        let metres = match self.kind {
            StructKind::Column => self.height_mm / 1000.0,
            StructKind::Beam => self.true_length_mm() / 1000.0,
        };
        self.profile().map_or(0.0, |s| s.kg_m * metres)
    }

    /// The text beside it: the tag and the section, then the height and the foot of a column, or the underside of a beam.
    pub fn label_text(&self) -> String {
        let section = self.designation();
        let head = [self.name.trim(), section.as_str()].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        match self.kind {
            StructKind::Column => format!("{head} h={:.2} m ({:+.2} m)", self.height_mm / 1000.0, self.elevation_mm / 1000.0),
            StructKind::Beam if self.rise_mm != 0.0 => {
                format!("{head} ({:+.2} / {:+.2} m)", self.elevation_mm / 1000.0, (self.elevation_mm + self.rise_mm) / 1000.0)
            }
            StructKind::Beam => format!("{head} ({:+.2} m)", self.elevation_mm / 1000.0),
        }
    }

    /// The outline of the section in plan, mm, centred on the origin, the flanges along x: an I (or an H), or a channel for a UPN.
    pub fn section_outline_mm(s: &SteelSection) -> Vec<(f64, f64)> {
        let (h, b, tw, tf) = (s.h_mm / 2.0, s.b_mm / 2.0, s.tw_mm / 2.0, s.tf_mm);
        if s.family.is_channel() {
            // The web on the left, the flanges reaching right.
            let web = -b + s.tw_mm;
            vec![(-b, -h), (b, -h), (b, -h + tf), (web, -h + tf), (web, h - tf), (b, h - tf), (b, h), (-b, h)]
        } else {
            vec![
                (-b, -h),
                (b, -h),
                (b, -h + tf),
                (tw, -h + tf),
                (tw, h - tf),
                (b, h - tf),
                (b, h),
                (-b, h),
                (-b, h - tf),
                (-tw, h - tf),
                (-tw, -h + tf),
                (-b, -h + tf),
            ]
        }
    }

    /// The footprint of a column or the band of a beam, as a rectangle `(half length along x, half width along y)`, mm.
    pub fn half_extent_mm(&self) -> Option<(f64, f64)> {
        let s = self.profile()?;
        match self.kind {
            StructKind::Column => Some((s.b_mm / 2.0, s.h_mm / 2.0)),
            StructKind::Beam => Some((self.length_mm() / 2.0, s.b_mm / 2.0)),
        }
    }

    /// A beam from `a` to `b` as it will look; empty when it can't be drawn.
    pub fn preview_beam(&self, a: Vec2, b: Vec2) -> Vec<crate::Entity> {
        let rotation = (b - a).angle();
        let p = StructParams { length: a.dist(b), trim_start_mm: 0.0, trim_end_mm: 0.0, ..self.clone() };
        p.generate(super::duct::reads_upside_down(rotation)).map(|pieces| super::preview_entities(pieces, a, rotation)).unwrap_or_default()
    }

    /// A column at `at` turned `rotation` radians as it will look; empty when it can't be drawn.
    pub fn preview_column(&self, at: Vec2, rotation: f64) -> Vec<crate::Entity> {
        self.generate(false).map(|pieces| super::preview_entities(pieces, at, rotation)).unwrap_or_default()
    }

    /// The drawing: a column's section, filled; a beam's band with the lines of its web, and the label.
    pub fn generate(&self, flip_label: bool) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let prof = self.profile().ok_or_else(|| invalid("The section is neither in the table nor a concrete one."))?;
        let layer = self.kind.layer();
        let u = |mm: f64| self.units.to_units(mm);
        let mut pieces = Vec::new();
        let label_h = u(self.label_height_mm);
        let text = if self.show_label { self.label_text() } else { String::new() };
        match self.kind {
            StructKind::Column => {
                if let Some(p) = self.fittings().plates.first().filter(|_| self.plate_mm > 0.0) {
                    let ring: Vec<(f64, f64)> = p.outline.iter().map(|v| (u(v.x), u(v.y))).collect();
                    pieces.push(HvacPiece { layer, kind: poly(&ring, true) });
                }
                if let Some(c) = prof.concrete {
                    // A concrete column: its outline (a rectangle or a circle) and the two diagonals, as a plan draws it.
                    let (hx, hy) = (u(c.width_mm / 2.0), u(c.height_mm / 2.0));
                    if c.round {
                        let pts: Vec<(f64, f64)> = (0..CIRCLE_STEPS)
                            .map(|k| {
                                let a = std::f64::consts::TAU * k as f64 / CIRCLE_STEPS as f64;
                                (hx * a.cos(), hx * a.sin())
                            })
                            .collect();
                        pieces.push(HvacPiece { layer, kind: poly(&pts, true) });
                        let d = hx * std::f64::consts::FRAC_1_SQRT_2;
                        pieces.push(HvacPiece { layer, kind: line((-d, -d), (d, d)) });
                        pieces.push(HvacPiece { layer, kind: line((-d, d), (d, -d)) });
                    } else {
                        pieces.push(HvacPiece { layer, kind: poly(&[(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)], true) });
                        pieces.push(HvacPiece { layer, kind: line((-hx, -hy), (hx, hy)) });
                        pieces.push(HvacPiece { layer, kind: line((-hx, hy), (hx, -hy)) });
                    }
                } else if let Some(s) = prof.steel {
                    let pts: Vec<(f64, f64)> = Self::section_outline_mm(s).into_iter().map(|(x, y)| (u(x), u(y))).collect();
                    pieces.push(HvacPiece { layer, kind: poly(&pts, true) });
                    pieces.push(HvacPiece { layer, kind: EntityKind::Hatch(solid_hatch(&pts)) });
                }
                if !text.is_empty() {
                    pieces.push(HvacPiece { layer, kind: label(Vec2::new(0.0, -(u(prof.h_mm / 2.0) + 1.1 * label_h)), label_h, text) });
                }
            }
            StructKind::Beam => {
                let (x0, x1) = (u(self.trim_start_mm), self.length - u(self.trim_end_mm));
                let half = u(prof.b_mm / 2.0);
                pieces.push(HvacPiece { layer, kind: poly(&[(x0, -half), (x1, -half), (x1, half), (x0, half)], true) });
                for p in &self.fittings().plates {
                    let (a, b) = (p.outline[0], p.outline[1]);
                    // An end plate is seen on its edge, a gusset is under the beam.
                    if (a.y - b.y).abs() > 1.0 {
                        pieces.push(HvacPiece { layer, kind: line((u(a.x), u(a.y) * 1.15), (u(b.x), u(b.y) * 1.15)) });
                    }
                }
                // The web seen from above, two lines along the beam, when the flange is wider than it (a steel beam only).
                let web = u(prof.steel.map_or(prof.b_mm, |s| s.tw_mm) / 2.0);
                if prof.steel.is_some() && web < half * 0.9 {
                    for y in [-web, web] {
                        pieces.push(HvacPiece { layer, kind: line((x0, y), (x1, y)) });
                    }
                }
                if !text.is_empty() {
                    let up = if flip_label { -1.0 } else { 1.0 };
                    let mut t = label(Vec2::new(self.length / 2.0, up * (half + 1.1 * label_h)), label_h, text);
                    if let EntityKind::Text(x) = &mut t {
                        x.rotation = if flip_label { std::f64::consts::PI } else { 0.0 };
                    }
                    pieces.push(HvacPiece { layer, kind: t });
                }
            }
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(STRUCT_APP, XDATA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<StructParams> {
        let p: StructParams = xdata::from_xdata(STRUCT_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

pub(super) fn solid_hatch(pts: &[(f64, f64)]) -> Hatch {
    Hatch {
        pattern: "SOLID".into(),
        solid: true,
        loops: vec![HatchLoop {
            boundary_flags: None,
            vertices: pts.iter().map(|&(x, y)| PolyVertex::new(Vec2::new(x, y))).collect(),
            outer: true,
            sources: Vec::new(),
        }],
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
    }
}

/// The structural object an entity is, when it is a block reference carrying usable data.
pub fn struct_of(e: &crate::Entity) -> Option<StructParams> {
    match &e.kind {
        EntityKind::Insert(_) => StructParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of a structural layer: a warm red for the columns, a blue for the beams.
pub(super) fn structure_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        COLUMN_LAYER => Some(Color::True(Rgb(0xd0, 0x50, 0x40))),
        BEAM_LAYER => Some(Color::True(Rgb(0x40, 0x80, 0xd0))),
        _ => None,
    }
}

/// A structural object placed in the drawing, with what [`Drawing::cleanup_structure`] needs: its handle, its parameters, its place
/// and its direction in drawing units and radians.
struct Placed {
    handle: crate::Handle,
    p: StructParams,
    at: Vec2,
    rotation: f64,
    storey: u64,
}

impl Placed {
    /// A beam's two ends in the drawing.
    fn ends(&self) -> (Vec2, Vec2) {
        let d = Vec2::new(self.rotation.cos(), self.rotation.sin());
        (self.at, self.at + d * self.p.length)
    }
}

/// How far, along `dir` from `from` (a unit vector), a ray stays inside the column's footprint: 0 when `from` is not inside it.
/// All in mm.
fn run_inside_column(col: &Placed, from_mm: Vec2, dir: Vec2) -> f64 {
    let Some((hx, hy)) = col.p.half_extent_mm() else { return 0.0 };
    let m = col.p.units.mm_per_unit;
    let (c, s) = (col.rotation.cos(), col.rotation.sin());
    // To the column's own axes.
    let rel = from_mm - col.at * m;
    let local = |v: Vec2| Vec2::new(v.x * c + v.y * s, -v.x * s + v.y * c);
    let (p, d) = (local(rel), local(dir));
    if p.x.abs() > hx + TOUCH_MM || p.y.abs() > hy + TOUCH_MM {
        return 0.0;
    }
    if col.p.concrete().is_some_and(|c| c.round) {
        let (along, inside) = (p.dot(d), hx * hx - p.dot(p));
        return if inside < 0.0 { 0.0 } else { ((along * along + inside).sqrt() - along).max(0.0) };
    }
    // The ray leaves the rectangle at the nearest of its far sides in the direction of travel.
    let exit = |p: f64, d: f64, h: f64| if d.abs() < 1e-12 { f64::INFINITY } else { ((if d > 0.0 { h } else { -h }) - p) / d };
    exit(p.x, d.x, hx).min(exit(p.y, d.y, hy)).max(0.0)
}

/// How far a beam end at `from_mm` going along `dir` is inside the band of `other` (a beam it meets side-on), mm: 0 when it is not on the
/// other's span or runs along it.
fn run_inside_beam(other: &Placed, from_mm: Vec2, dir: Vec2) -> f64 {
    let Some(s) = other.p.profile() else { return 0.0 };
    let m = other.p.units.mm_per_unit;
    let (a, b) = other.ends();
    let axis = (b - a) * m;
    let len = axis.len();
    if len < 1e-9 {
        return 0.0;
    }
    let u = axis / len;
    let n = Vec2::new(-u.y, u.x);
    let rel = from_mm - a * m;
    let (along, side) = (rel.dot(u), rel.dot(n));
    let half = s.b_mm / 2.0;
    // On the other's span, within its band, and not along it.
    if along < -TOUCH_MM || along > len + TOUCH_MM || side.abs() > half + TOUCH_MM {
        return 0.0;
    }
    let slope = dir.dot(n);
    if slope.abs() < 0.2 {
        return 0.0;
    }
    ((if slope > 0.0 { half } else { -half }) - side) / slope
}

/// The point where two segments cross, or `None` when they are parallel or miss each other (a touch within `slack` of an end counts).
fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2, slack: f64) -> Option<Vec2> {
    let (r, q) = (b - a, d - c);
    let den = r.x * q.y - r.y * q.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let w = c - a;
    let t = (w.x * q.y - w.y * q.x) / den;
    let u = (w.x * r.y - w.y * r.x) / den;
    let (lt, lu) = (slack / r.len().max(1e-12), slack / q.len().max(1e-12));
    ((-lt..=1.0 + lt).contains(&t) && (-lu..=1.0 + lu).contains(&u)).then(|| a + r * t)
}

/// How far, drawing units, `p` is from the segment `a`-`b`.
fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 < 1e-24 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    p.dist(a + ab * t)
}

impl crate::Drawing {
    /// The corner of the walls of `space` nearest to `p` within `tol` drawing units: a vertex of a wall's axis, or the point where the axes of
    /// two walls cross (an L, a T or an X). Only straight segments count. `None` when no wall has a corner that close. A column placed
    /// there sits on the junction of the walls.
    pub fn wall_corner_near(&self, space: &crate::Space, p: Vec2, tol: f64) -> Option<Vec2> {
        if !p.is_finite() || !tol.is_finite() || tol <= 0.0 {
            return None;
        }
        // The axes of the walls that pass within `tol` of `p`, in the drawing's coordinates.
        let mut axes: Vec<Vec<Vec2>> = Vec::new();
        for e in self.space(space)?.iter() {
            let (Some(w), EntityKind::Insert(i)) = (crate::wall_of(e), &e.kind) else { continue };
            let (c, s) = (i.rotation.cos(), i.rotation.sin());
            let world = |v: &Vec2| {
                let (x, y) = (v.x * i.scale.x, v.y * i.scale.y);
                Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c)
            };
            let path: Vec<Vec2> = w.path.iter().map(world).chain(w.closed.then(|| w.path.first().map(world)).flatten()).collect();
            if path.len() >= 2 && path.windows(2).any(|s| distance_to_segment(p, s[0], s[1]) <= tol) {
                axes.push(path);
            }
            if axes.len() >= 64 {
                break;
            }
        }
        let mut candidates: Vec<Vec2> = axes.iter().flatten().copied().collect();
        for (k, a) in axes.iter().enumerate() {
            for b in axes.iter().skip(k + 1) {
                for sa in a.windows(2) {
                    for sb in b.windows(2) {
                        candidates.extend(crossing(sa[0], sa[1], sb[0], sb[1], 0.0));
                    }
                }
            }
        }
        candidates.into_iter().filter(|c| c.is_finite() && c.dist(p) <= tol).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
    }

    /// The point of the structure nearest to `p` within `tol` drawing units: the centre of a column, an end of a beam, or a corner of the
    /// walls ([`Self::wall_corner_near`]), but for what stands on another storey than data `on`. Where a column or a beam is placed so that it lands on what is already there.
    pub fn structure_point_near(&self, space: &crate::Space, p: Vec2, tol: f64, on: &[RawTag]) -> Option<Vec2> {
        if !p.is_finite() || !tol.is_finite() || tol <= 0.0 {
            return None;
        }
        let storey = crate::storey_key(on);
        let mut best: Option<Vec2> = None;
        let mut consider = |c: Vec2| {
            if c.is_finite() && c.dist(p) <= tol && best.is_none_or(|b| c.dist(p) < b.dist(p)) {
                best = Some(c);
            }
        };
        for (n, e) in self.space(space)?.iter().enumerate() {
            if n >= MAX_JOINED * 4 {
                break;
            }
            if crate::storeys_apart(crate::storey_key(&e.common.xdata), storey) {
                continue;
            }
            let (Some(_), EntityKind::Insert(i)) = (struct_of(e), &e.kind) else { continue };
            consider(i.insert.xy());
            if let Some((_, _, end)) = self.beam_ends(e.handle) {
                consider(end);
            }
        }
        // A corner of the walls wins over nothing, never over a column or a beam end that is closer.
        match (best, self.wall_corner_near(space, p, tol)) {
            (Some(a), Some(b)) => Some(if b.dist(p) < a.dist(p) { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// Adds a column at `at`, its section's x axis turned by `rotation` (radians).
    pub fn add_column(&mut self, space: &crate::Space, mut common: crate::Common, p: StructParams, at: Vec2, rotation: f64) -> Result<crate::Handle> {
        if p.kind != StructKind::Column || !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A column needs a usable place."));
        }
        let pieces = p.generate(false)?;
        common.xdata = xdata::replace(STRUCT_APP, &common.xdata, p.to_xdata()?);
        common.layer = p.kind.layer().into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(p.kind.layer());
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Adds a beam from `a` to `b`; its `length` is set from the two points.
    pub fn add_beam(&mut self, space: &crate::Space, mut common: crate::Common, mut p: StructParams, a: Vec2, b: Vec2) -> Result<crate::Handle> {
        if p.kind != StructKind::Beam || !a.is_finite() || !b.is_finite() {
            return Err(invalid("A beam needs usable end points."));
        }
        p.length = a.dist(b);
        let rotation = (b - a).angle();
        let pieces = p.generate(super::duct::reads_upside_down(rotation))?;
        common.xdata = xdata::replace(STRUCT_APP, &common.xdata, p.to_xdata()?);
        common.layer = p.kind.layer().into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(p.kind.layer());
        let insert = crate::Insert { block, insert: v3(a), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Beam `h` with its data and the two ends of its axis in drawing coordinates.
    pub fn beam_ends(&self, h: crate::Handle) -> Option<(StructParams, Vec2, Vec2)> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = struct_of(e).filter(|p| p.kind == StructKind::Beam)?;
        let a = Vec2::new(i.insert.x, i.insert.y);
        Some((p.clone(), a, a + Vec2::from_angle(i.rotation) * (p.length * i.scale.x)))
    }

    /// Drags grip `index` of beam `h` (0 and 2 the ends of its axis, 1 its middle: the beam moves) to `to`. Where it stops at a column or a
    /// beam is found again by [`Self::cleanup_structure`]. `Ok(false)` when `h` is not a beam, the grip does not exist or the beam would be
    /// shorter than a millimetre.
    pub fn stretch_beam_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some((_, a, b)) = self.beam_ends(h) else { return Ok(false) };
        let Some(EntityKind::Insert(i)) = self.entity(h).map(|e| e.kind.clone()) else { return Ok(false) };
        if !to.is_finite() || (i.scale.x - 1.0).abs() > 1e-9 {
            return Ok(false);
        }
        let d = to - a.mid(b);
        let (na, nb) = match index {
            0 => (to, b),
            1 => (a + d, b + d),
            2 => (a, to),
            _ => return Ok(false),
        };
        self.set_beam_axis(h, na, nb)
    }

    /// Lays beam `h` on the axis from `a` to `b`, its data kept; where it stops at the structure is found again by
    /// [`Self::cleanup_structure`]. `Ok(false)` when `h` is not a beam or the beam would be shorter than a millimetre.
    pub fn set_beam_axis(&mut self, h: crate::Handle, a: Vec2, b: Vec2) -> Result<bool> {
        let Some((mut p, ..)) = self.beam_ends(h) else { return Ok(false) };
        let len = a.dist(b);
        if !a.is_finite() || !b.is_finite() || len * p.units.mm_per_unit < 1.0 {
            return Ok(false);
        }
        p.length = len;
        (p.trim_start_mm, p.trim_end_mm) = (0.0, 0.0);
        p.validate()?;
        self.modify_entity(h, |e| {
            if let EntityKind::Insert(ins) = &mut e.kind {
                ins.insert = v3(a);
                ins.rotation = (b - a).angle();
                (ins.scale.x, ins.scale.y) = (1.0, ins.scale.y.signum());
            }
        })?;
        self.regenerate_struct(h, &p)?;
        Ok(true)
    }

    /// Gives structural object `h` the parameters `p` (a beam's length as it is now), redrawing it in place.
    pub fn regenerate_struct(&mut self, h: crate::Handle, p: &StructParams) -> Result<()> {
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let EntityKind::Insert(i) = &e.kind else { return Err(invalid("The object is not a structural one.")) };
        let flip = p.kind == StructKind::Beam && super::duct::reads_upside_down(i.rotation);
        let pieces = p.generate(flip)?;
        let tags = xdata::replace(STRUCT_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        let layer = p.kind.layer();
        self.ensure_layer(layer);
        self.modify_entity(h, |e| e.common.layer = layer.into())?;
        Ok(())
    }

    /// Cuts each beam's ends where they meet a column (at the column's face) or another beam (at its band's edge), in `space`, and redraws the
    /// beams that changed. Returns how many were redrawn. Run after drawing or moving structural objects; it leaves alone what it cannot
    /// read.
    pub fn cleanup_structure(&mut self, space: &crate::Space) -> Result<usize> {
        // A beam made longer or turned over as a block is a beam of that length.
        let stretched = |e: &crate::Entity| matches!(&e.kind, EntityKind::Insert(i) if (i.scale.x - 1.0).abs() > 1e-9) && struct_of(e).is_some();
        let stretched: Vec<crate::Handle> =
            self.space(space).map_or_else(Vec::new, |s| s.iter().filter(|e| stretched(e)).map(|e| e.handle).collect());
        for h in stretched {
            if let Some((_, a, b)) = self.beam_ends(h) {
                self.set_beam_axis(h, a, b)?;
            }
        }
        let mut placed: Vec<Placed> = Vec::new();
        if let Some(store) = self.space(space) {
            for e in store.iter() {
                if let (Some(p), EntityKind::Insert(i)) = (struct_of(e), &e.kind) {
                    if placed.len() >= MAX_JOINED {
                        break;
                    }
                    placed.push(Placed { handle: e.handle, p, at: i.insert.xy(), rotation: i.rotation, storey: crate::storey_key(&e.common.xdata) });
                }
            }
        }
        let columns: Vec<&Placed> = placed.iter().filter(|o| o.p.kind == StructKind::Column).collect();
        let beams: Vec<&Placed> = placed.iter().filter(|o| o.p.kind == StructKind::Beam).collect();
        // Two beams that only meet by their ends make a corner: neither is cut, and their lengths add up to what is there. Where a third one carries on
        // from the end of `other`, it is as if `other` went through.
        let corner = |other: &Placed, at: Vec2| {
            let slack = other.p.units.to_units(TOUCH_MM);
            let leaves = |o: &Placed| {
                let (a, b) = o.ends();
                if a.dist(at) <= slack { Some((b - a).normalized()) } else { (b.dist(at) <= slack).then(|| (a - b).normalized()) }
            };
            leaves(other).is_some_and(|way| {
                let goes_on = |o: &&Placed| o.handle != other.handle && !crate::storeys_apart(o.storey, other.storey);
                !beams.iter().filter(|o| goes_on(o)).any(|o| leaves(o).is_some_and(|w| w.dot(way) < -0.98))
            })
        };
        let mut changes: Vec<(crate::Handle, StructParams)> = Vec::new();
        for beam in &beams {
            let m = beam.p.units.mm_per_unit;
            let (a, b) = beam.ends();
            let len_mm = beam.p.length_mm();
            if len_mm < 1e-9 {
                continue;
            }
            let dir = (b - a) * m / len_mm;
            let end_trim = |from: Vec2, toward: Vec2| -> f64 {
                let mut best = 0.0f64;
                let here = |o: &&&Placed| !crate::storeys_apart(o.storey, beam.storey);
                for col in columns.iter().filter(here) {
                    best = best.max(run_inside_column(col, from * m, toward));
                }
                for other in beams.iter().filter(here) {
                    if other.handle != beam.handle && !corner(other, from) {
                        best = best.max(run_inside_beam(other, from * m, toward));
                    }
                }
                // Never more than half of the beam, whichever end it is.
                best.min(len_mm / 2.0 - TOUCH_MM).max(0.0)
            };
            let mut next = beam.p.clone();
            next.trim_start_mm = end_trim(a, dir);
            next.trim_end_mm = end_trim(b, -dir);
            if (next.trim_start_mm - beam.p.trim_start_mm).abs() > 1e-6 || (next.trim_end_mm - beam.p.trim_end_mm).abs() > 1e-6 {
                changes.push((beam.handle, next));
            }
        }
        let n = changes.len();
        for (h, p) in changes {
            self.regenerate_struct(h, &p)?;
        }
        Ok(n)
    }
}

/// What one section is used for: how many pieces, the length they add up to and their mass.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionQuantity {
    pub section: String,
    pub count: usize,
    pub length_m: f64,
    pub mass_kg: f64,
    /// The volume, m³, of a concrete section (0 for steel).
    #[serde(default)]
    pub volume_m3: f64,
}

/// What one layer of the slabs with a style adds up to, whatever the style it is in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlabLayerQuantity {
    pub layer: String,
    pub thickness_mm: f64,
    pub area_m2: f64,
    pub volume_m3: f64,
}

/// What the slabs of one kind and one style add up to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlabQuantity {
    pub kind: String,
    /// The style, empty for slabs without one.
    #[serde(default)]
    pub style: String,
    pub count: usize,
    pub area_m2: f64,
    pub volume_m3: f64,
    /// The openings (trémies) cut through them, and their area.
    pub holes: usize,
    pub holes_area_m2: f64,
}

/// A false ceiling's tiles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingQuantity {
    pub name: String,
    pub tile: String,
    pub whole: usize,
    pub cut: usize,
    pub area_m2: f64,
}

/// The quantities of the structure of a space: the steel columns and beams by section, and the slabs by kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructTakeoff {
    pub columns: Vec<SectionQuantity>,
    pub beams: Vec<SectionQuantity>,
    pub slabs: Vec<SlabQuantity>,
    #[serde(default)]
    pub slab_layers: Vec<SlabLayerQuantity>,
    /// What puts the sandwich panels of cold rooms together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panel_parts: Vec<super::PanelPart>,
    /// What keeps some of these parts from being counted, in English.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panel_notes: Vec<String>,
    /// The false ceilings, the stairs (how many, and how many risers they have) and the railings (how many, and how long they are, m).
    #[serde(default)]
    pub ceilings: Vec<CeilingQuantity>,
    #[serde(default)]
    pub stairs: usize,
    /// The lifts, by the text on them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifts: Vec<String>,
    #[serde(default)]
    pub risers: usize,
    #[serde(default)]
    pub railings: usize,
    #[serde(default)]
    pub railing_length_m: f64,
    /// What the railings, the walkways and the stairs of metal are made of, line by line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metalwork: Vec<super::WorkQuantity>,
    /// The timber and the steel of the roof frames, by part and section.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timber: Vec<super::FrameQuantity>,
    /// The curtain walls: how many, their panels, area (m²), and the length of mullions and transoms (m).
    #[serde(default)]
    pub curtain_walls: usize,
    #[serde(default)]
    pub curtain_panels: usize,
    #[serde(default)]
    pub curtain_area_m2: f64,
    #[serde(default)]
    pub curtain_mullion_m: f64,
    #[serde(default)]
    pub curtain_transom_m: f64,
    /// The pergolas, one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pergolas: Vec<super::PergolaQuantity>,
    /// The roofs: how many, their area in plan and the area of their slopes (m²).
    #[serde(default)]
    pub roofs: usize,
    #[serde(default)]
    pub roof_plan_m2: f64,
    #[serde(default)]
    pub roof_area_m2: f64,
    /// The mass of all the steel, kg.
    pub steel_kg: f64,
    /// The volume of the concrete columns and beams, m³.
    #[serde(default)]
    pub concrete_m3: f64,
    pub slab_area_m2: f64,
    pub slab_volume_m3: f64,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// What the tables call a slab of that kind, in English.
fn slab_label(kind: &str) -> &'static str {
    super::SlabKind::parse(kind).unwrap_or_default().label()
}

impl StructTakeoff {
    /// The columns, then the beams, then the slabs, as the lines of a table: type, section or kind, count, length (m), mass (kg), area (m²), volume (m³).
    /// With `comma` the decimals of the figures are written with a comma; the names stay as they are.
    pub fn rows(&self, comma: bool, say: super::Words) -> Vec<[String; 7]> {
        let num = |v: f64| if comma { round2(v).to_string().replace('.', ",") } else { round2(v).to_string() };
        let mut rows = Vec::new();
        for (what, list) in [("Column", &self.columns), ("Beam", &self.beams)] {
            for q in list {
                let (mass, volume) = if q.volume_m3 > 0.0 { (String::new(), num(q.volume_m3)) } else { (num(q.mass_kg), String::new()) };
                rows.push([say(what), q.section.clone(), q.count.to_string(), num(q.length_m), mass, String::new(), volume]);
            }
        }
        for q in &self.slabs {
            let kind = say(slab_label(&q.kind));
            let kind = if q.style.is_empty() { kind } else { format!("{kind}: {}", say(&q.style)) };
            rows.push([say("Slab"), kind, q.count.to_string(), String::new(), String::new(), num(q.area_m2), num(q.volume_m3)]);
        }
        for q in &self.panel_parts {
            let name = q.panel_mm.map_or_else(|| say(&q.part), |mm| format!("{}, {mm} mm", say(&q.part)));
            let count = q.count.map_or_else(String::new, |n| n.to_string());
            rows.push([say("Panel part"), name, count, q.length_m.map_or_else(String::new, num), String::new(), String::new(), String::new()]);
        }
        for q in &self.ceilings {
            rows.push([
                say("Ceiling"),
                format!("{} {} ({}: {}, {}: {})", q.name, q.tile, say("Whole tiles"), q.whole, say("Cut tiles"), q.cut),
                "1".into(),
                String::new(),
                String::new(),
                num(q.area_m2),
                String::new(),
            ]);
        }
        if self.stairs > 0 {
            rows.push([
                say("Stair"),
                format!("{}: {}", say("Risers"), self.risers),
                self.stairs.to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
        for l in &self.lifts {
            rows.push([say("Lift"), l.clone(), "1".into(), String::new(), String::new(), String::new(), String::new()]);
        }
        if self.curtain_walls > 0 {
            rows.push([
                say("Curtain wall"),
                format!(
                    "{}: {}, {}: {}, {}: {}",
                    say("Panels"),
                    self.curtain_panels,
                    say("Mullions (m)"),
                    num(self.curtain_mullion_m),
                    say("Transoms (m)"),
                    num(self.curtain_transom_m)
                ),
                self.curtain_walls.to_string(),
                String::new(),
                String::new(),
                num(self.curtain_area_m2),
                String::new(),
            ]);
        }
        for g in &self.pergolas {
            rows.push([
                say("Pergola"),
                format!("{} {:.0}x{:.0} mm, {}: {}, {}: {}", g.name, g.width_mm, g.depth_mm, say("Posts"), g.posts, say("Blades"), g.blades),
                "1".into(),
                num(g.beam_m + g.blade_m),
                String::new(),
                num(g.area_m2),
                String::new(),
            ]);
        }
        if self.roofs > 0 {
            rows.push([
                say("Roof"),
                format!("{}: {}", say("Plan area (m²)"), num(self.roof_plan_m2)),
                self.roofs.to_string(),
                String::new(),
                String::new(),
                num(self.roof_area_m2),
                String::new(),
            ]);
        }
        if self.railings > 0 {
            rows.push([
                say("Railing"),
                String::new(),
                self.railings.to_string(),
                num(self.railing_length_m),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
        for q in &self.metalwork {
            let text = |v: Option<f64>| v.map_or_else(String::new, num);
            rows.push([
                say(&q.object),
                format!("{}: {}", say(&q.item), say(&q.detail)),
                q.count.map_or_else(String::new, |n| n.to_string()),
                text(q.length_m),
                text(q.mass_kg),
                text(q.area_m2),
                String::new(),
            ]);
        }
        for q in &self.timber {
            let some = |v: f64| if v > 0.0 { num(v) } else { String::new() };
            rows.push([
                format!("{}: {}", say("Roof frame"), say(&q.part)),
                format!("{} {}", q.section, q.class).trim().to_string(),
                q.count.to_string(),
                some(q.length_m),
                some(q.mass_kg),
                String::new(),
                some(q.volume_m3),
            ]);
        }
        rows
    }

    /// The table as a text file's lines, `;` between the columns; with `comma` the decimals are written with a comma.
    pub fn csv(&self, comma: bool, say: super::Words) -> String {
        let mut out = super::xlsx::said_heads("Type;Section;Count;Length (m);Mass (kg);Area (m²);Volume (m³)", say) + "\r\n";
        for r in self.rows(comma, say) {
            out.push_str(&r.iter().map(|c| super::xlsx::csv_cell(c)).collect::<Vec<_>>().join(";"));
            out.push_str("\r\n");
        }
        out
    }

    /// The quantities as an Excel workbook: the summary, the steel by section and the slabs.
    pub fn to_xlsx(&self, words: super::Words) -> Result<Vec<u8>> {
        use SheetCell as C;
        let head = |cols: &[&str]| cols.iter().map(|c| C::head(*c)).collect::<Vec<_>>();
        let num = |v: f64| C::Num(round2(v));
        let mut wb = Workbook::said_by(words);
        wb.sheet(
            "Summary",
            vec![
                vec![C::head("Columns"), C::Num(self.columns.iter().map(|q| q.count).sum::<usize>() as f64)],
                vec![C::head("Beams"), C::Num(self.beams.iter().map(|q| q.count).sum::<usize>() as f64)],
                vec![C::head("Steel (kg)"), num(self.steel_kg)],
                vec![C::head("Concrete (m³)"), num(self.concrete_m3)],
                vec![C::head("Slabs"), C::Num(self.slabs.iter().map(|q| q.count).sum::<usize>() as f64)],
                vec![C::head("Slab area (m²)"), num(self.slab_area_m2)],
                vec![C::head("Slab volume (m³)"), num(self.slab_volume_m3)],
            ],
        )?;
        for (name, list) in [("Columns", &self.columns), ("Beams", &self.beams)] {
            let mut rows = vec![head(&["Section", "Count", "Length (m)", "Mass (kg)", "Volume (m³)"])];
            rows.extend(list.iter().map(|q| {
                let concrete = q.volume_m3 > 0.0;
                vec![
                    C::text(q.section.clone()),
                    C::Num(q.count as f64),
                    num(q.length_m),
                    if concrete { C::text("") } else { num(q.mass_kg) },
                    if concrete { num(q.volume_m3) } else { C::text("") },
                ]
            }));
            wb.sheet(name, rows)?;
        }
        let mut rows = vec![head(&["Kind", "Style", "Count", "Area (m²)", "Volume (m³)", "Openings", "Openings area (m²)"])];
        rows.extend(self.slabs.iter().map(|q| {
            vec![
                C::word(slab_label(&q.kind)),
                C::word(q.style.clone()),
                C::Num(q.count as f64),
                num(q.area_m2),
                num(q.volume_m3),
                C::Num(q.holes as f64),
                num(q.holes_area_m2),
            ]
        }));
        wb.sheet("Slabs", rows)?;
        if !self.slab_layers.is_empty() {
            let mut rows = vec![head(&["Layer", "Thickness (mm)", "Area (m²)", "Volume (m³)"])];
            rows.extend(self.slab_layers.iter().map(|q| vec![C::word(q.layer.clone()), num(q.thickness_mm), num(q.area_m2), num(q.volume_m3)]));
            wb.sheet("Slab layers", rows)?;
        }
        if !self.panel_parts.is_empty() {
            let mut rows = vec![head(&["Part", "Panel (mm)", "Count", "Length (m)"])];
            let cell = |v: Option<f64>| v.map_or_else(|| C::text(""), C::Num);
            rows.extend(
                self.panel_parts.iter().map(|q| vec![C::word(q.part.clone()), cell(q.panel_mm), cell(q.count.map(|n| n as f64)), cell(q.length_m)]),
            );
            wb.sheet("Panel parts", rows)?;
        }
        let mut rows = vec![head(&["Ceiling", "Tile", "Whole tiles", "Cut tiles", "Area (m²)"])];
        rows.extend(
            self.ceilings
                .iter()
                .map(|q| vec![C::text(q.name.clone()), C::text(q.tile.clone()), C::Num(q.whole as f64), C::Num(q.cut as f64), num(q.area_m2)]),
        );
        wb.sheet("Ceilings", rows)?;
        wb.sheet(
            "Stairs and railings",
            vec![
                head(&["Item", "Count", "Risers", "Length (m)"]),
                vec![C::word("Stairs"), C::Num(self.stairs as f64), C::Num(self.risers as f64), C::text("")],
                vec![C::word("Railings"), C::Num(self.railings as f64), C::text(""), num(self.railing_length_m)],
            ],
        )?;
        if !self.metalwork.is_empty() {
            let mut rows = vec![head(&["Object", "Part", "Type", "Count", "Length (m)", "Area (m²)", "Mass (kg)"])];
            let cell = |v: Option<f64>| v.map_or_else(|| C::text(""), num);
            rows.extend(self.metalwork.iter().map(|q| {
                let count = q.count.map_or_else(|| C::text(""), |n| C::Num(n as f64));
                vec![
                    C::word(q.object.clone()),
                    C::word(q.item.clone()),
                    C::word(q.detail.clone()),
                    count,
                    cell(q.length_m),
                    cell(q.area_m2),
                    cell(q.mass_kg),
                ]
            }));
            wb.sheet("Railings and metalwork", rows)?;
        }
        if !self.timber.is_empty() {
            let mut rows = vec![head(&["Part", "Section", "Class", "Count", "Length (m)", "Volume (m³)", "Mass (kg)"])];
            rows.extend(self.timber.iter().map(|q| {
                let some = |v: f64| if v > 0.0 { num(v) } else { C::Empty };
                let (part, count) = (C::word(q.part.clone()), C::Num(q.count as f64));
                vec![part, C::text(q.section.clone()), C::text(q.class.clone()), count, some(q.length_m), some(q.volume_m3), some(q.mass_kg)]
            }));
            wb.sheet("Roof frames", rows)?;
        }
        if !self.lifts.is_empty() {
            let mut rows = vec![head(&["Lifts"])];
            rows.extend(self.lifts.iter().map(|l| vec![C::text(l.clone())]));
            wb.sheet("Lifts", rows)?;
        }
        if self.roofs > 0 {
            wb.sheet(
                "Roofs",
                vec![
                    head(&["Roofs", "Plan area (m²)", "Slope area (m²)"]),
                    vec![C::Num(self.roofs as f64), num(self.roof_plan_m2), num(self.roof_area_m2)],
                ],
            )?;
        }
        if self.curtain_walls > 0 {
            wb.sheet(
                "Curtain walls",
                vec![
                    head(&["Curtain walls", "Panels", "Area (m²)", "Mullions (m)", "Transoms (m)"]),
                    vec![
                        C::Num(self.curtain_walls as f64),
                        C::Num(self.curtain_panels as f64),
                        num(self.curtain_area_m2),
                        num(self.curtain_mullion_m),
                        num(self.curtain_transom_m),
                    ],
                ],
            )?;
        }
        if !self.pergolas.is_empty() {
            let mut rows = vec![head(&["Pergola", "Width (mm)", "Depth (mm)", "Area (m²)", "Posts", "Beams (m)", "Blades", "Length of blades (m)"])];
            for g in &self.pergolas {
                let numbers = [g.width_mm, g.depth_mm, g.area_m2, g.posts as f64, g.beam_m, g.blades as f64, g.blade_m];
                rows.push(std::iter::once(C::Text(g.name.clone())).chain(numbers.map(num)).collect());
            }
            wb.sheet("Pergolas", rows)?;
        }
        wb.to_bytes()
    }
}

impl crate::Drawing {
    /// The quantities of the columns, the beams and the slabs of `space`.
    pub fn struct_takeoff(&self, space: &crate::Space) -> StructTakeoff {
        let mut t = StructTakeoff::default();
        let Some(store) = self.space(space) else { return t };
        for e in store.iter() {
            if let Some(mut o) = struct_of(e) {
                if let (StructKind::Beam, EntityKind::Insert(i)) = (o.kind, &e.kind) {
                    o.length *= i.scale.x.abs();
                }
                let (list, metres) = match o.kind {
                    StructKind::Column => (&mut t.columns, o.height_mm / 1000.0),
                    StructKind::Beam => (&mut t.beams, o.true_length_mm() / 1000.0),
                };
                super::metalwork::add_quantities(&mut t.metalwork, o.fitting_quantities());
                let mass = o.mass_kg();
                // A concrete section is counted in m³ (its mass is only its volume by the density), a steel one in kg.
                let volume = o.concrete().map_or(0.0, |c| c.area_m2() * metres);
                let designation = o.designation();
                match list.iter_mut().find(|q| q.section == designation) {
                    Some(q) => {
                        (q.count, q.length_m, q.mass_kg, q.volume_m3) = (q.count + 1, q.length_m + metres, q.mass_kg + mass, q.volume_m3 + volume)
                    }
                    None => list.push(SectionQuantity { section: designation, count: 1, length_m: metres, mass_kg: mass, volume_m3: volume }),
                }
                if o.concrete().is_some() {
                    t.concrete_m3 += volume;
                } else {
                    t.steel_kg += mass;
                }
            } else if let Some((c, f)) = super::ceiling_of(e).and_then(|c| c.lining.clone().map(|f| (c, f))) {
                super::metalwork::add_quantities(&mut t.metalwork, f.quantities("Soffit", c.tiles().area_m2, 0.0));
            } else if let Some(c) = super::ceiling_of(e).filter(|c| !c.tiled()) {
                super::metalwork::add_quantities(&mut t.metalwork, c.build_quantities());
            } else if let Some(c) = super::ceiling_of(e) {
                super::metalwork::add_quantities(&mut t.metalwork, c.build_quantities());
                let n = c.tiles();
                t.ceilings.push(CeilingQuantity {
                    name: c.name.clone(),
                    tile: format!("{:.0}x{:.0}", c.tile_x_mm, c.tile_y_mm),
                    whole: n.whole,
                    cut: n.cut,
                    area_m2: n.area_m2,
                });
            } else if let Some(st) = super::stair_of(e) {
                t.stairs += 1;
                t.risers += st.risers();
                super::metalwork::add_quantities(&mut t.metalwork, st.quantities());
            } else if let Some(l) = super::elevator_of(e) {
                let car = format!("{:.0}x{:.0} mm", l.car_width_mm, l.car_depth_mm);
                t.lifts.push(format!("{}, {car}, {} x {:.2} m", l.label_text(), l.stops, l.travel_mm / 1000.0));
            } else if let Some(r) = super::rail_of(e) {
                t.railings += 1;
                t.railing_length_m += r.handrail_mm() / 1000.0;
                super::metalwork::add_quantities(&mut t.metalwork, r.quantities());
            } else if let Some(w) = super::walk_of(e) {
                super::metalwork::add_quantities(&mut t.metalwork, w.quantities());
            } else if let Some(f) = super::frame_of(e) {
                for q in f.quantities(f.study().ok().as_ref()) {
                    super::add_frame_line(&mut t.timber, q);
                }
            } else if let Some(r) = super::roof_of(e) {
                let n = r.count();
                t.roofs += 1;
                t.roof_plan_m2 += n.plan_m2;
                t.roof_area_m2 += n.area_m2;
                super::metalwork::add_quantities(&mut t.metalwork, r.trim_quantities());
            } else if let Some(c) = super::curtain_of(e) {
                super::metalwork::add_quantities(&mut t.metalwork, c.quantities());
                let n = c.count();
                t.curtain_walls += 1;
                t.curtain_panels += n.panels;
                t.curtain_area_m2 += n.area_m2;
                t.curtain_mullion_m += n.mullion_m;
                t.curtain_transom_m += n.transom_m;
            } else if let Some(f) = super::fence_of(e) {
                super::metalwork::add_quantities(&mut t.metalwork, f.quantities());
            } else if let Some(g) = super::gate_of(e) {
                super::metalwork::add_quantities(&mut t.metalwork, g.quantities());
            } else if let Some(g) = super::pergola_of(e) {
                t.pergolas.push(g.count());
            } else if let Some(p) = super::slab_of(e) {
                let kind = p.kind.name().to_string();
                super::metalwork::add_quantities(&mut t.metalwork, p.joist_quantities());
                let (area, volume, holes) = (p.area_m2(), p.cast_m3(), p.holes_area_m2());
                t.slab_area_m2 += area;
                t.slab_volume_m3 += volume;
                let style = p.style.as_ref().map(|s| s.name.clone()).unwrap_or_default();
                for c in p.style.iter().flat_map(|s| &s.components) {
                    let volume = area * c.thickness / 1000.0;
                    match t.slab_layers.iter_mut().find(|q| q.layer == c.name && q.thickness_mm == c.thickness) {
                        Some(q) => (q.area_m2, q.volume_m3) = (q.area_m2 + area, q.volume_m3 + volume),
                        None => t.slab_layers.push(SlabLayerQuantity {
                            layer: c.name.clone(),
                            thickness_mm: c.thickness,
                            area_m2: area,
                            volume_m3: volume,
                        }),
                    }
                }
                match t.slabs.iter_mut().find(|q| q.kind == kind && q.style == style) {
                    Some(q) => {
                        q.count += 1;
                        q.area_m2 += area;
                        q.volume_m3 += volume;
                        q.holes += p.holes.len();
                        q.holes_area_m2 += holes;
                    }
                    None => t.slabs.push(SlabQuantity {
                        kind,
                        style,
                        count: 1,
                        area_m2: area,
                        volume_m3: volume,
                        holes: p.holes.len(),
                        holes_area_m2: holes,
                    }),
                }
            }
        }
        t.panel_parts = self.panel_parts(space);
        t.panel_notes = self.panel_notes(space, &t.panel_parts);
        // The sections in the order of the table, the slabs in the order of their kinds.
        let order = |q: &SectionQuantity| parse_section(&q.section).map(|s| (s.family, s.number));
        t.columns.sort_by_key(order);
        t.beams.sort_by_key(order);
        t.slabs.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.style.cmp(&b.style)));
        t.slab_layers.sort_by(|a, b| a.layer.cmp(&b.layer).then(a.thickness_mm.total_cmp(&b.thickness_mm)));
        t
    }
}
