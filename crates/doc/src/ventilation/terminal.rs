//! Air terminals: diffusers and grilles drawn to scale, each made from a model of the drawing's
//! air terminal library (its shape, sizes, duct connection, largest flow and pressure drop).

use std::f64::consts::FRAC_1_SQRT_2;

use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::{
    AIR_EXHAUST_LAYER, AIR_EXTRACT_LAYER, AIR_FRESH_LAYER, AIR_SUPPLY_LAYER, HvacPiece, HvacUnits, check_label_height, check_name, invalid, label,
    v3, xdata,
};
use crate::{Circle, EntityKind, Line, LwPolyline, RawTag, Result};

/// The registered application name of an air terminal's extended data.
pub const AIR_TERMINAL_APP: &str = "CADCRAFT_AIRTERMINAL";
/// The layer of an air terminal's block reference, outline and label.
pub const AIR_TERMINAL_LAYER: &str = "M-HVAC-DIFF";
/// Largest dimension of a terminal, millimetres (10 m).
pub const MAX_TERMINAL_SIZE_MM: f64 = 10_000.0;
/// Largest flow of one terminal model, m³/h.
pub const MAX_TERMINAL_FLOW_M3H: f64 = 100_000.0;
/// Largest pressure drop of one terminal model, Pa.
pub const MAX_TERMINAL_PRESSURE_PA: f64 = 2_000.0;
/// Most slots of a linear diffuser.
pub const MAX_SLOTS: u8 = 8;
const XDATA_FORMAT: &str = "AIRTERMINAL1";

/// The kinds of air terminal: the shape a model is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalKind {
    /// A square ceiling diffuser blowing four ways.
    SquareCeiling,
    Round,
    Rectangular,
    /// A slot diffuser.
    Linear,
    /// A round extract valve.
    Extract,
    /// A weather louvre or hood on the outside of the building: where fresh air comes in and
    /// exhaust air goes out.
    Louvre,
    /// A swirl diffuser (diffuseur à jet hélicoïdal): slots in a circle, in a square plate.
    Swirl,
    /// A transfer grille, in a door or a wall: air goes through it from one room to the next, no duct on it.
    Transfer,
}

/// How deep a transfer grille is drawn in plan, mm: the thickness of a door and its two frames.
const TRANSFER_DEPTH_MM: f64 = 60.0;

impl TerminalKind {
    pub const ALL: [TerminalKind; 8] = [
        TerminalKind::SquareCeiling,
        TerminalKind::Round,
        TerminalKind::Rectangular,
        TerminalKind::Linear,
        TerminalKind::Extract,
        TerminalKind::Louvre,
        TerminalKind::Swirl,
        TerminalKind::Transfer,
    ];

    /// The name commands take.
    pub fn name(self) -> &'static str {
        match self {
            TerminalKind::SquareCeiling => "squareCeiling",
            TerminalKind::Round => "round",
            TerminalKind::Rectangular => "rectangular",
            TerminalKind::Linear => "linear",
            TerminalKind::Extract => "extract",
            TerminalKind::Louvre => "louvre",
            TerminalKind::Swirl => "swirl",
            TerminalKind::Transfer => "transfer",
        }
    }

    pub fn parse(text: &str) -> Option<TerminalKind> {
        let t = text.trim().to_ascii_lowercase();
        TerminalKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(&t) || k.keyword().eq_ignore_ascii_case(&t))
    }

    /// The command-line keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            TerminalKind::SquareCeiling => "Square",
            TerminalKind::Round => "Round",
            TerminalKind::Rectangular => "Grille",
            TerminalKind::Linear => "Linear",
            TerminalKind::Extract => "Extract",
            TerminalKind::Louvre => "Louvre",
            TerminalKind::Swirl => "Swirl",
            TerminalKind::Transfer => "Transfer",
        }
    }

    /// Whether a duct ends on it: all but the transfer grille.
    pub fn is_ducted(self) -> bool {
        self != TerminalKind::Transfer
    }

    /// Whether it goes in a false ceiling: all but the louvre, outside the building, and the transfer grille.
    pub fn in_ceiling(self) -> bool {
        !matches!(self, TerminalKind::Louvre | TerminalKind::Transfer)
    }

    /// The altitude of the underside a new one is given where there is no false ceiling, mm: under the ceiling, or at the bottom of a door for a transfer grille.
    pub fn usual_bottom_mm(self) -> f64 {
        if self.is_ducted() { super::DEFAULT_TERMINAL_BOTTOM_MM } else { 100.0 }
    }
}

/// An air terminal model: one size of one kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalModel {
    pub name: String,
    pub kind: TerminalKind,
    /// Face width, mm (the diameter of a round face).
    pub width_mm: f64,
    /// Face depth, mm; equal to the width for square and round faces.
    pub depth_mm: f64,
    /// Slots of a linear diffuser.
    #[serde(default)]
    pub slots: u8,
    /// Diameter of the duct connection, mm.
    pub neck_mm: f64,
    pub max_flow_m3h: f64,
    #[serde(default)]
    pub pressure_drop_pa: f64,
    /// The noise it makes itself, from its maker's sheet at its flow: sound power, dB from 63 to 8000 Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_db: Option<[f64; 8]>,
}

impl TerminalModel {
    /// The side of its face, mm, when it is a square one that can take the place of a ceiling tile: a diffuser or a grille.
    pub fn square_face_mm(&self) -> Option<f64> {
        let kind = matches!(self.kind, TerminalKind::SquareCeiling | TerminalKind::Swirl | TerminalKind::Rectangular);
        (kind && (self.width_mm - self.depth_mm).abs() < 1.0).then_some(self.width_mm)
    }
}

impl TerminalModel {
    pub fn validate(&self) -> Result<()> {
        check_name("model", &self.name)?;
        let size = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_TERMINAL_SIZE_MM;
        if !size(self.width_mm) || !size(self.depth_mm) || !(size(self.neck_mm) || !self.kind.is_ducted() && self.neck_mm == 0.0) {
            return Err(invalid(format!("A terminal's sizes are more than 0 and at most {MAX_TERMINAL_SIZE_MM} mm.")));
        }
        if !(self.max_flow_m3h.is_finite() && self.max_flow_m3h > 0.0 && self.max_flow_m3h <= MAX_TERMINAL_FLOW_M3H) {
            return Err(invalid(format!("A terminal's largest flow is more than 0 and at most {MAX_TERMINAL_FLOW_M3H} m³/h.")));
        }
        if !(self.pressure_drop_pa.is_finite() && (0.0..=MAX_TERMINAL_PRESSURE_PA).contains(&self.pressure_drop_pa)) {
            return Err(invalid(format!("A terminal's pressure drop is 0 to {MAX_TERMINAL_PRESSURE_PA} Pa.")));
        }
        super::check_noise(self.noise_db)?;
        if self.kind == TerminalKind::Linear && !(1..=MAX_SLOTS).contains(&self.slots) {
            return Err(invalid(format!("A linear diffuser has 1 to {MAX_SLOTS} slots.")));
        }
        Ok(())
    }
}

/// Which way the air goes through a terminal or a duct: into a room (supply), out of it (extract),
/// in from outdoors to the unit (fresh air) or out from the unit to outdoors (exhaust). A
/// double-flux unit has all four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AirDirection {
    #[default]
    Supply,
    Extract,
    /// Fresh air (air neuf): from outdoors to the unit.
    Fresh,
    /// Exhaust air (rejet): from the unit to outdoors.
    Exhaust,
}

impl AirDirection {
    pub const ALL: [AirDirection; 4] = [AirDirection::Supply, AirDirection::Extract, AirDirection::Fresh, AirDirection::Exhaust];

    pub fn parse(text: &str) -> Option<AirDirection> {
        match text.trim().to_ascii_lowercase().as_str() {
            "supply" | "s" | "soufflage" => Some(AirDirection::Supply),
            "extract" | "return" | "e" | "r" | "reprise" => Some(AirDirection::Extract),
            "fresh" | "freshair" | "intake" | "an" | "airneuf" | "air neuf" => Some(AirDirection::Fresh),
            "exhaust" | "x" | "rejet" => Some(AirDirection::Exhaust),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AirDirection::Supply => "supply",
            AirDirection::Extract => "extract",
            AirDirection::Fresh => "fresh",
            AirDirection::Exhaust => "exhaust",
        }
    }

    /// Whether the air leaves the unit (supply and exhaust) rather than coming to it (extract and
    /// fresh air): the way it runs in a duct, and out of or into a terminal's face.
    pub fn leaves_the_unit(self) -> bool {
        matches!(self, AirDirection::Supply | AirDirection::Exhaust)
    }

    /// The short tag a unit's label writes before its figures.
    pub fn tag(self) -> &'static str {
        match self {
            AirDirection::Supply => "S",
            AirDirection::Extract => "E",
            AirDirection::Fresh => "AN",
            AirDirection::Exhaust => "R",
        }
    }
}

fn default_label_mm() -> f64 {
    100.0
}

/// An air terminal: what its block reference keeps to regenerate it. The terminal is drawn
/// centred on the block's origin, its width along the block's x axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalParams {
    /// A copy of the model, so the terminal stands on its own.
    pub model: TerminalModel,
    pub flow_m3h: f64,
    #[serde(default)]
    pub air: AirDirection,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    /// The altitude of the underside of the element, mm above the drawing's zero, when it is given: written beside it ("Ai:2.50") and kept for the takeoff.
    #[serde(default)]
    pub bottom_mm: Option<f64>,
    #[serde(default)]
    pub units: HvacUnits,
}

fn line(a: Vec2, b: Vec2) -> HvacPiece {
    HvacPiece { layer: super::by_block(AIR_TERMINAL_LAYER), kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) }
}

fn rect(half: Vec2) -> HvacPiece {
    let corners = [Vec2::new(-half.x, -half.y), Vec2::new(half.x, -half.y), Vec2::new(half.x, half.y), Vec2::new(-half.x, half.y)];
    let poly = LwPolyline {
        vertices: corners.iter().map(|p| PolyVertex { p: *p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect(),
        closed: true,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    };
    HvacPiece { layer: super::by_block(AIR_TERMINAL_LAYER), kind: EntityKind::LwPolyline(poly) }
}

fn circle(radius: f64) -> HvacPiece {
    HvacPiece { layer: super::by_block(AIR_TERMINAL_LAYER), kind: EntityKind::Circle(Circle { center: v3(Vec2::ZERO), radius }) }
}

/// The layer of the arrows (and the ducts) of an air direction: blue for supply, magenta for extract.
pub(super) fn air_layer(air: AirDirection) -> &'static str {
    match air {
        AirDirection::Supply => AIR_SUPPLY_LAYER,
        AirDirection::Extract => AIR_EXTRACT_LAYER,
        AirDirection::Fresh => AIR_FRESH_LAYER,
        AirDirection::Exhaust => AIR_EXHAUST_LAYER,
    }
}

/// An arrow of length `len` from `from` along `dir`: supply air leaves the face, so the head is
/// at the far end; extract air comes back to it, so the head is at `from`.
fn arrow_at(from: Vec2, dir: Vec2, len: f64, air: AirDirection) -> Vec<HvacPiece> {
    let to = from + dir * len;
    // Air leaving the face has its head at the far end; air coming to it, at the face.
    let (tip, toward_tail) = if air.leaves_the_unit() { (to, -dir) } else { (from, dir) };
    let head = len * 0.35;
    let side = dir.perp() * (head * 0.6);
    let l = |a: Vec2, b: Vec2| HvacPiece { layer: air_layer(air), kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
    vec![l(from, to), l(tip, tip + toward_tail * head + side), l(tip, tip + toward_tail * head - side)]
}

/// One arrow outside each of the four sides of a face of half sizes `half`.
fn side_arrows(half: Vec2, air: AirDirection) -> Vec<HvacPiece> {
    let face = half.x.max(half.y) * 2.0;
    let (gap, len) = (0.12 * face, 0.35 * face);
    let mut v = Vec::new();
    for dir in [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)] {
        let edge = if dir.x != 0.0 { half.x } else { half.y };
        v.extend(arrow_at(dir * (edge + gap), dir, len, air));
    }
    v
}

/// The altitude of the underside of a new air terminal, mm: a diffuser or a grille is put at 2.50 m, which can be changed.
pub const DEFAULT_TERMINAL_BOTTOM_MM: f64 = 2500.0;

impl TerminalParams {
    pub fn validate(&self) -> Result<()> {
        self.model.validate()?;
        check_label_height(self.label_height_mm)?;
        super::check_altitude(self.bottom_mm)?;
        self.units.validate()?;
        if !(self.flow_m3h.is_finite() && self.flow_m3h > 0.0 && self.flow_m3h <= MAX_TERMINAL_FLOW_M3H) {
            return Err(invalid(format!("A terminal's flow is more than 0 and at most {MAX_TERMINAL_FLOW_M3H} m³/h.")));
        }
        Ok(())
    }

    /// Its width, its depth in plan and its height, mm: a transfer grille stands in its door, the others lie under the ceiling.
    pub fn box_mm(&self) -> (f64, f64, f64) {
        let m = &self.model;
        if m.kind.is_ducted() { (m.width_mm, m.depth_mm, 100.0) } else { (m.width_mm, TRANSFER_DEPTH_MM, m.depth_mm) }
    }

    /// Half the face's width and depth, in drawing units.
    pub(crate) fn half(&self) -> Vec2 {
        let m = &self.model;
        let depth = match m.kind {
            TerminalKind::SquareCeiling | TerminalKind::Round | TerminalKind::Extract | TerminalKind::Swirl => m.width_mm,
            TerminalKind::Transfer => TRANSFER_DEPTH_MM,
            TerminalKind::Rectangular | TerminalKind::Linear | TerminalKind::Louvre => m.depth_mm,
        };
        Vec2::new(self.units.to_units(m.width_mm) / 2.0, self.units.to_units(depth) / 2.0)
    }

    fn face(&self) -> Vec<HvacPiece> {
        let half = self.half();
        let neck = self.units.to_units(self.model.neck_mm) / 2.0;
        match self.model.kind {
            TerminalKind::SquareCeiling => {
                // The face, the neck, and the four blowing directions from the neck to the corners.
                let mut v = vec![rect(half), circle(neck)];
                for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                    let corner = Vec2::new(sx * half.x, sy * half.y);
                    let from = Vec2::new(sx, sy) * (neck * FRAC_1_SQRT_2);
                    v.push(line(from, corner));
                }
                v.extend(side_arrows(half, self.air));
                v
            }
            TerminalKind::Swirl => {
                let mut v = vec![rect(half), circle(neck)];
                let (near, far) = (0.35 * half.x, 0.85 * half.x);
                for k in 0..12 {
                    // Each slot leans the same way: the air turns.
                    let a = f64::from(k) * std::f64::consts::TAU / 12.0;
                    v.push(line(Vec2::from_angle(a) * near, Vec2::from_angle(a + 0.35) * far));
                }
                v.extend(side_arrows(half, self.air));
                v
            }
            TerminalKind::Transfer => {
                // Across the door or the wall: the frame and an arrow each way.
                let (len, mut v) = (3.0 * half.y, vec![rect(half)]);
                for side in [-1.0, 1.0] {
                    v.extend(arrow_at(Vec2::new(side * 0.4 * half.x, side * half.y), Vec2::new(0.0, side), len, AirDirection::Supply));
                }
                v
            }
            TerminalKind::Round => {
                let mut v = vec![circle(half.x), circle(neck)];
                v.extend(side_arrows(half, self.air));
                v
            }
            TerminalKind::Extract => {
                let r = half.x * FRAC_1_SQRT_2;
                let mut v = vec![circle(half.x), line(Vec2::new(-r, -r), Vec2::new(r, r)), line(Vec2::new(-r, r), Vec2::new(r, -r))];
                v.extend(side_arrows(half, self.air));
                v
            }
            TerminalKind::Rectangular => {
                let mut v = vec![rect(half)];
                for k in [-0.5, 0.0, 0.5] {
                    v.push(line(Vec2::new(-half.x * 0.9, half.y * k), Vec2::new(half.x * 0.9, half.y * k)));
                }
                v.extend(arrow_at(Vec2::new(0.0, half.y), Vec2::new(0.0, 1.0), half.y.max(half.x * 0.25), self.air));
                v
            }
            TerminalKind::Louvre => {
                // A weather louvre: the frame, five slats slanted across it, and one arrow.
                let mut v = vec![rect(half)];
                for k in [-0.6, -0.3, 0.0, 0.3, 0.6] {
                    let y = half.y * k;
                    v.push(line(Vec2::new(-half.x * 0.9, y - half.y * 0.08), Vec2::new(half.x * 0.9, y + half.y * 0.08)));
                }
                v.extend(arrow_at(Vec2::new(0.0, half.y), Vec2::new(0.0, 1.0), half.y.max(half.x * 0.25), self.air));
                v
            }
            TerminalKind::Linear => {
                let mut v = vec![rect(half)];
                let n = f64::from(self.model.slots.max(1));
                for k in 1..self.model.slots {
                    let y = -half.y + 2.0 * half.y * f64::from(k) / n;
                    v.push(line(Vec2::new(-half.x, y), Vec2::new(half.x, y)));
                }
                v.extend(arrow_at(Vec2::new(0.0, half.y), Vec2::new(0.0, 1.0), (half.x * 0.15).max(half.y), self.air));
                v
            }
        }
    }

    /// The face drawn to scale with its symbol, and a label under it: model and flow.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let h = self.units.to_units(self.label_height_mm);
        let mut v = self.face();
        let below = match self.model.kind {
            // The arrow under the face takes room.
            TerminalKind::SquareCeiling | TerminalKind::Round | TerminalKind::Extract | TerminalKind::Swirl => {
                0.12 * 2.0 * self.half().x.max(self.half().y) + 0.35 * 2.0 * self.half().x.max(self.half().y)
            }
            _ => 0.0,
        };
        let at = Vec2::new(0.0, -self.half().y - below - 1.2 * h);
        v.push(HvacPiece {
            layer: super::by_block(AIR_TERMINAL_LAYER),
            kind: label(
                at,
                h,
                format!(
                    "{} {:.0} m³/h{}",
                    self.model.name,
                    self.flow_m3h,
                    super::altitude_tag(self.bottom_mm).map_or(String::new(), |t| format!(" {t}"))
                ),
            ),
        });
        Ok(v)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(AIR_TERMINAL_APP, XDATA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<TerminalParams> {
        let p: TerminalParams = xdata::from_xdata(AIR_TERMINAL_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

impl TerminalParams {
    /// The terminal as it will look at `at`, turned `rotation`; empty when it can't be drawn.
    pub fn preview(&self, at: Vec2, rotation: f64) -> Vec<crate::Entity> {
        self.generate().map(|p| super::preview_entities(p, at, rotation)).unwrap_or_default()
    }
}

/// The air terminal an object is, when it is a block reference carrying usable terminal data.
pub fn air_terminal_of(e: &crate::Entity) -> Option<TerminalParams> {
    match &e.kind {
        EntityKind::Insert(_) => TerminalParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The air terminal an object is, when ducts are to end on it: a transfer grille is left out.
pub fn ducted_terminal_of(e: &crate::Entity) -> Option<TerminalParams> {
    air_terminal_of(e).filter(|t| t.model.kind.is_ducted())
}

/// The smallest model of `kind` among `models` that carries `flow_m3h`; `None` when none does. The sizes that are chosen by hand
/// ([`super::library::by_hand`]) come only when no other carries the flow.
pub fn smallest_model_for(models: &[TerminalModel], kind: TerminalKind, flow_m3h: f64) -> Option<TerminalModel> {
    let smallest = |min_neck: f64| {
        let of = |by_hand: bool| models.iter().filter(move |m| super::library::by_hand(&m.name) == by_hand);
        let best = |by_hand: bool| {
            of(by_hand)
                .filter(|m| m.kind == kind && m.max_flow_m3h >= flow_m3h && m.neck_mm >= min_neck)
                .min_by(|a, b| a.max_flow_m3h.total_cmp(&b.max_flow_m3h).then(a.width_mm.total_cmp(&b.width_mm)))
                .cloned()
        };
        best(false).or_else(|| best(true))
    };
    // An extract terminal is a Ø125 unless it is chosen otherwise (a smaller one can still be named): the smallest Ø125 or more that carries the flow.
    if kind == TerminalKind::Extract { smallest(DEFAULT_EXTRACT_NECK_MM).or_else(|| smallest(0.0)) } else { smallest(0.0) }
}

/// The neck of the extract terminals a model is chosen for, mm.
pub const DEFAULT_EXTRACT_NECK_MM: f64 = 125.0;

impl crate::Drawing {
    /// The drawing's air terminal model `name` (case-insensitive).
    pub fn air_terminal_model(&self, name: &str) -> Option<&TerminalModel> {
        self.air_terminal_models.iter().find(|m| m.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Every model a new terminal can use: the drawing's, then the standard ones it doesn't
    /// replace (a drawing model of the same name wins).
    pub fn available_air_terminal_models(&self) -> Vec<TerminalModel> {
        let mut v = self.air_terminal_models.clone();
        for m in super::standard_air_terminal_models() {
            if self.air_terminal_model(&m.name).is_none() {
                v.push(m);
            }
        }
        // By kind, then from the smallest connection up: a list that mixes the drawing's own with the others stays in order.
        v.sort_by(|a, b| (a.kind as u8).cmp(&(b.kind as u8)).then(a.neck_mm.total_cmp(&b.neck_mm)));
        v
    }

    /// Gives air terminal `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_air_terminal(&mut self, h: crate::Handle, p: &TerminalParams) -> Result<()> {
        let pieces = p.generate()?;
        let old = self.entity(h).ok_or(crate::DocError::NoEntity(h))?.common.xdata.clone();
        let tags = xdata::replace(AIR_TERMINAL_APP, &old, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)
    }

    /// Adds terminal `p` centred at `at`, its width turned `rotation` radians from the x axis.
    pub fn add_air_terminal(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: &TerminalParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A terminal needs a usable position and angle."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(AIR_TERMINAL_APP, &common.xdata, p.to_xdata()?);
        common.layer = AIR_TERMINAL_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(AIR_TERMINAL_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }
}
