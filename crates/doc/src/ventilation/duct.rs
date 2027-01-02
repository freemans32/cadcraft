//! Air handling units and round duct runs drawn in plan. A unit is a rectangle with its name and
//! flow; a duct is one straight run, drawn as two lines with its diameter and flow. Each is a
//! block reference with its parameters as extended data, like the other ventilation objects; the
//! network they form is read back from where their ends meet ([`super::DuctNetwork`]), never stored.

mod edit;
mod follow;

mod drawn;

mod ahu;
mod ahu_models;

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

pub use self::ahu::{AHU_APP, AHU_LAYER, AhuCoils, AhuKind, AhuParams, MAX_AHU_SIZE_MM, ahu_of};
pub use self::ahu_models::{AhuModel, ahu_models};
use self::drawn::MAX_BELLOWS_VERTICES;
pub(super) use self::drawn::elbow_arcs;
use super::{AirDirection, HvacUnits, check_label_height, invalid, xdata};
use crate::{EntityKind, RawTag, Result};

/// The registered application name of a duct's extended data.
pub const DUCT_APP: &str = "CADCRAFT_DUCT";
/// The layer of the supply ducts, and of the extract ducts.
pub const DUCT_LAYER: &str = "M-HVAC-DUCT-SUP";
pub const DUCT_EXTRACT_LAYER: &str = "M-HVAC-DUCT-EXTR";
/// The layers of the fresh air (air neuf) and the exhaust air (rejet) ducts.
pub const DUCT_FRESH_LAYER: &str = "M-HVAC-DUCT-FRESH";
pub const DUCT_EXHAUST_LAYER: &str = "M-HVAC-DUCT-EXH";
/// Smallest and largest duct diameter, mm.
pub const DUCT_DIAMETER_MM: (f64, f64) = (20.0, 5_000.0);
/// Largest height available above a false ceiling, mm.
pub const MAX_VOID_MM: f64 = 5_000.0;
/// Most stretches one duct is drawn broken over, where it passes under others.
pub const MAX_GAPS: usize = 32;
/// A rectangular duct has a flange where two pieces are joined: on an elbow's ends and at every length of straight run (1.5 m unless the run says
/// otherwise), mm (length along the run, how far it goes beyond each side).
pub const FLANGE_SPACING_MM: f64 = 1500.0;
/// The shortest and the longest length of a piece of rectangular duct a run may be given, mm.
pub const PIECE_RANGE_MM: (f64, f64) = (300.0, 6000.0);
/// A round duct of one diameter has a sleeve where two lengths meet, every 3 m, mm (length along the run, how far it stays inside each side: the
/// sleeve is male, slid into the two lengths).
pub(super) const SLEEVE_SPACING_MM: f64 = 3000.0;
/// Most jogs (a rise or a dip round another duct, four 45° elbows each) one duct makes.
pub const MAX_JOGS: usize = 8;
/// Most steps (a change of level, two 45° elbows) one duct makes.
pub const MAX_STEPS: usize = 4;
/// The smallest difference of altitude between two runs, mm, that makes a step.
pub const LEVEL_STEP_MIN_MM: f64 = 20.0;

/// A change of level at one end of a run: two 45° elbows with the inclined run between them, so the run
/// leaves the one before it higher (`shift_mm` positive) or lower. Written by sizing from the altitudes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctStep {
    /// Where the first elbow is, mm along the run from its start.
    pub at_mm: f64,
    /// The change of altitude, mm: the run is this much higher than the one it joins (negative: lower).
    pub shift_mm: f64,
}

/// Where this duct passes under another, as drawn: it is drawn whole, and the other duct's layer
/// carries a mask over the crossing (so hiding that layer shows this duct whole) and the hidden
/// sides dashed. The layer of the duct over it follows its air direction.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverMark {
    /// The stretch of this duct that passes under (the same as one of its `gaps_mm`), mm from its start.
    pub gap_mm: [f64; 2],
    /// The part of it that lies inside the width of the duct over it: the sides are dashed there.
    pub dash_mm: [f64; 2],
    /// The air direction of the duct over it: the mask and the dashes are on its layer.
    pub over_air: AirDirection,
    /// That duct's handle, to follow its layer when its air direction changes.
    pub over: u64,
    /// The width of the duct over it in plan, mm (0 in older drawings: unknown).
    #[serde(default)]
    pub over_width_mm: f64,
    /// Whether the duct over runs along this one (one over the other on the same route), not across it.
    #[serde(default)]
    pub along: bool,
    /// Where the sides of the duct over it are drawn straight, mm from this duct's start (0, 0: unknown): where it
    /// is as wide as this one, its sides coincide with this one's only there, and the dashes are on the rest.
    #[serde(default)]
    pub over_straight_mm: [f64; 2],
}

/// A duct that goes over or under another by four 45° elbows: it leaves its line, runs level past
/// the other duct, then comes back. The plan shows the four elbows across it; the flat part lies
/// between the second and the third.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctJog {
    /// The middle of the flat part, mm along the duct from its start.
    pub centre_mm: f64,
    /// Half the length of the flat part, mm.
    pub half_mm: f64,
    /// How far the duct rises or dips, mm: at 45° the rise takes as much length, on each side.
    pub shift_mm: f64,
    /// Whether it dips (goes under) rather than rises.
    #[serde(default)]
    pub down: bool,
}

impl DuctJog {
    /// The positions of the four elbows, mm along the duct.
    pub fn elbows_mm(&self) -> [f64; 4] {
        [
            self.centre_mm - self.half_mm - self.shift_mm,
            self.centre_mm - self.half_mm,
            self.centre_mm + self.half_mm,
            self.centre_mm + self.half_mm + self.shift_mm,
        ]
    }
}
/// How long a vertical run is in plan, mm: nearly nothing, but more than what makes two ends one point, so that its foot and its head stay two places.
pub const VERTICAL_PLAN_MM: f64 = 20.0;
/// The least height of a run that goes straight up or down, mm.
pub const VERTICAL_MIN_MM: f64 = 100.0;

/// The rise of a run from its start to its end, mm, from the altitudes it has there.
pub(super) fn rise_between(low: Option<f64>, end: Option<f64>) -> f64 {
    low.zip(end).map_or(0.0, |(a, b)| b - a)
}

/// Whether a run `plan_mm` long in plan that rises by `rise_mm` goes straight up or down.
pub(super) fn goes_upright(plan_mm: f64, rise_mm: f64) -> bool {
    plan_mm <= 1.5 * VERTICAL_PLAN_MM && rise_mm.abs() >= VERTICAL_MIN_MM
}
/// Longest duct run, metres.
pub const MAX_DUCT_LENGTH_M: f64 = 10_000.0;
const DUCT_FORMAT: &str = "DUCT1";

fn default_label_mm() -> f64 {
    100.0
}

impl DuctParams {
    /// The run from `a` to `b` as it will look; empty when it can't be drawn.
    pub fn preview(&self, a: Vec2, b: Vec2) -> Vec<crate::Entity> {
        let rotation = (b - a).angle();
        let p = DuctParams { length: a.dist(b), ..self.clone() };
        p.generate(reads_upside_down(rotation)).map(|pieces| super::preview_entities(pieces, a, rotation)).unwrap_or_default()
    }
}

/// Where a duct sits in the network: it sets its velocity limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DuctKind {
    /// Decided from the network: a connection to one terminal, a main along the trunk, else a branch.
    #[default]
    Auto,
    Main,
    Branch,
    Connection,
}

impl DuctKind {
    pub fn parse(text: &str) -> Option<DuctKind> {
        match text.trim().to_ascii_lowercase().as_str() {
            "auto" | "a" => Some(DuctKind::Auto),
            "main" | "m" | "trunk" => Some(DuctKind::Main),
            "branch" | "b" => Some(DuctKind::Branch),
            "connection" | "c" => Some(DuctKind::Connection),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            DuctKind::Auto => "auto",
            DuctKind::Main => "main",
            DuctKind::Branch => "branch",
            DuctKind::Connection => "connection",
        }
    }
}

/// A duct run: what its block reference keeps. The run starts at the block's origin and goes
/// along the block's x axis for `length`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctParams {
    /// Length, in drawing units.
    pub length: f64,
    /// The diameter of a round duct; for a rectangular one, the equivalent diameter that loses the
    /// same pressure per metre (set by sizing, or from the sides).
    pub diameter_mm: f64,
    #[serde(default)]
    pub shape: DuctShape,
    /// The sides of a rectangular duct, mm: the width is what a plan shows. Zero for a round duct.
    #[serde(default)]
    pub width_mm: f64,
    #[serde(default)]
    pub height_mm: f64,
    /// Whether the user chose the size: sizing then leaves it.
    #[serde(default)]
    pub imposed: bool,
    #[serde(default)]
    pub kind: DuctKind,
    /// The type sizing gave the run when its own is Auto (main, branch or connection), set at the
    /// last sizing: what Properties shows beside "Auto".
    #[serde(default)]
    pub kind_found: Option<DuctKind>,
    #[serde(default)]
    pub air: AirDirection,
    /// Whether the user fixed the air direction. When not, sizing sets it from the terminals the
    /// run serves, so a duct to extract terminals is an extract duct without being told.
    #[serde(default)]
    pub air_set: bool,
    /// The flow the run carries, m³/h, once the network is sized.
    #[serde(default)]
    pub flow_m3h: Option<f64>,
    /// The air velocity in the run, m/s, once the network is sized.
    #[serde(default)]
    pub velocity: Option<f64>,
    /// Which way the air runs in the run, set by sizing: along the block's x axis (`true`) or against
    /// it. Drawn as an arrow on the run; `None` until the network is sized.
    #[serde(default)]
    pub flow_forward: Option<bool>,
    /// The supports the run hangs from or stands on, when it has some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<super::RunSupports>,
    /// The altitude of the run's underside, mm, when a height zone it runs in gives one: written on its label.
    #[serde(default)]
    pub bottom_mm: Option<f64>,
    /// The flow, m³/h, leaving by this duct's free end, when it starts on a unit's collar and leads
    /// to no terminal (an open end, as when air is blown or taken freely). None: the unit's balance.
    #[serde(default)]
    pub open_flow_m3h: Option<f64>,
    /// Where the run passes under another duct, mm along it from its start: its sides are drawn
    /// broken there (a plan's way of showing which duct goes over).
    #[serde(default)]
    pub gaps_mm: Vec<[f64; 2]>,
    /// How each of those stretches is drawn: the run whole, a mask and dashes on the other duct's layer.
    /// A stretch with no mark here (older drawings) is drawn broken.
    #[serde(default)]
    pub covers: Vec<CoverMark>,
    /// The rises or dips the run makes round other ducts, four 45° elbows each.
    #[serde(default)]
    pub jogs: Vec<DuctJog>,
    /// The altitude of the run's underside the user gave, mm above the drawing's zero: it wins over a
    /// height zone's. Where two joined runs differ, sizing makes the step between them.
    #[serde(default)]
    pub level_mm: Option<f64>,
    /// The altitude of the underside at the far end of the run, mm, when the run slopes (a ramp): it goes from `level_mm` at its start to this one at its end,
    /// so its true length is longer than its length in plan, and that is the length that loses pressure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_level_mm: Option<f64>,
    /// The changes of level at the ends of the run, written by sizing.
    #[serde(default)]
    pub steps: Vec<DuctStep>,
    /// A flexible duct (gaine souple): drawn as bellows, with the roughness of one.
    #[serde(default)]
    pub flexible: bool,
    /// A reducer where the run joins the one before it, drawn by sizing when the diameters differ.
    #[serde(default)]
    pub reducer: Option<DuctReducer>,
    /// The length of the reducer's cone, mm, when it was set by hand (its grip); the cone follows its 15 degrees otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reducer_len_mm: Option<f64>,
    /// The four corners of the reducer's cone, when they were set by hand (their grips); it wins over `reducer_len_mm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reducer_shape: Option<ReducerShape>,
    /// How far the label is moved along and across the run, mm, so that it does not write over another run's label (set by `space_duct_labels`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_shift_mm: Option<[f64; 2]>,
    /// The side whose edge was laid on the line clicked (+1: the edge on the right of the run as it goes, its axis to the left of the line; -1: the
    /// other); `None` for a run laid on its axis. When the run's width changes its axis moves, so that this edge stays on the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_edge: Option<f64>,
    /// The label is not drawn (the run keeps its size, flow and sums).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_label: bool,
    /// The run's own length is longer than its drawing by this much (rises, drops), metres: counted in its losses and its take-off.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub extra_m: f64,
    /// The part of the network the run belongs to, named by the user: listed with its length in the take-off.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subnetwork: String,
    /// The colour of the sub-network ("#rrggbb"), when it has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subnetwork_colour: Option<String>,
    /// The end cut on the slant (a whistle), degrees, at the start and at the far end: 0 is square. Drawn only at an end with no elbow or cone.
    #[serde(default, skip_serializing_if = "is_square")]
    pub cut_deg: [f64; 2],
    /// The slant of an end is seen from the side, not from above: the underside stops short and the opening, closed by a mesh, looks down,
    /// so that rain stays out. The sign of its angle then says nothing.
    #[serde(default, skip_serializing_if = "cuts_level")]
    pub cut_down: [bool; 2],
    /// The length of a piece of a rectangular run, mm: a flange is drawn where two pieces meet. `None`: 1.5 m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece_mm: Option<f64>,
    /// The mark of the run in the workshop (`D12`): its pieces are numbered after it and written on the plan. Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub piece_mark: String,
    /// How much of the first length (3 m) of a rigid round run was already used by the run before it, mm: the offcut of the length cut at the
    /// elbow goes on in this run, so its first sleeve is that much nearer. Written by sizing; 0 where the run starts a new length.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub piece_used_mm: f64,
    /// The lengths are counted from the far end of the run (the run is entered by its end).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub piece_from_end: bool,
    /// The elbow where the run joins the one before it, drawn by sizing: curved arcs across the run's
    /// width, the two runs being drawn shorter by the length it takes.
    #[serde(default)]
    pub elbow: Option<DuctElbow>,
    /// Length, mm, not drawn at each end because an elbow takes it (this run's own or its neighbour's).
    #[serde(default)]
    pub trim_start_mm: f64,
    #[serde(default)]
    pub trim_end_mm: f64,
    /// The run's flow was typed, not found by sizing: sizing keeps it and sizes the run for it (`flow_m3h` is then the typed value).
    #[serde(default)]
    pub flow_set: bool,
    /// The insulation of the run, on its outside or its inside, and how thick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation: Option<DuctInsulation>,
    /// The start (resp. end) of the run is closed by a line across it, because it is a free end (no other run, unit, terminal or riser is there):
    /// a "midpoint" snap on that line gives the centre of the run, to carry on from.
    #[serde(default)]
    pub cap_start: bool,
    #[serde(default)]
    pub cap_end: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

impl DuctParams {
    /// An insulated flexible duct is an acoustic duct, sold ready made round a 25 or a 50 mm blanket: the blanket is the nearer of the two, or `None`.
    pub fn acoustic_mm(&self) -> Option<f64> {
        let ins = self.insulation.filter(|_| self.flexible)?;
        Some(if ins.thickness_mm > 37.5 { 50.0 } else { 25.0 })
    }

    /// Gives an insulated flexible duct the insulation it can have: round it, 25 or 50 mm.
    pub fn snap_flex_insulation(&mut self) {
        if let Some(thickness_mm) = self.acoustic_mm() {
            self.insulation = Some(DuctInsulation { side: InsulationSide::Outside, thickness_mm });
        }
    }
}

/// Where the insulation of a duct is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InsulationSide {
    /// Round the duct: the section is the duct's, and the insulation adds its thickness all round.
    #[default]
    Outside,
    /// Lining the duct's inside: the duct keeps its outside size and the clear section is smaller by twice the thickness.
    Inside,
}

impl InsulationSide {
    pub fn name(self) -> &'static str {
        match self {
            InsulationSide::Outside => "Outside",
            InsulationSide::Inside => "Inside",
        }
    }

    pub fn parse(text: &str) -> Option<InsulationSide> {
        match text.trim().to_ascii_lowercase().as_str() {
            "outside" | "outer" | "exterior" | "ext\u{e9}rieur" | "exterieur" => Some(InsulationSide::Outside),
            "inside" | "inner" | "interior" | "int\u{e9}rieur" | "interieur" => Some(InsulationSide::Inside),
            _ => None,
        }
    }
}

/// The insulation of a duct run.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctInsulation {
    pub side: InsulationSide,
    pub thickness_mm: f64,
}

/// The thinnest and the thickest insulation of a duct, mm.
pub const DUCT_INSULATION_MM: (f64, f64) = (5.0, 200.0);
/// The layer of the lines that show the insulation of a duct.
pub const DUCT_INSULATION_LAYER: &str = "M-HVAC-DUCT-INSL";

/// The shape of a duct's section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DuctShape {
    #[default]
    Round,
    Rectangular,
}

impl DuctShape {
    pub fn parse(text: &str) -> Option<DuctShape> {
        match text.trim().to_ascii_lowercase().as_str() {
            "round" | "circular" | "r" | "ronde" => Some(DuctShape::Round),
            "rectangular" | "rect" | "rectangle" | "rectangulaire" => Some(DuctShape::Rectangular),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            DuctShape::Round => "round",
            DuctShape::Rectangular => "rectangular",
        }
    }
}

fn is_square(c: &[f64; 2]) -> bool {
    *c == [0.0, 0.0]
}

fn cuts_level(c: &[bool; 2]) -> bool {
    *c == [false, false]
}

/// The most a run's end can be cut on the slant, degrees.
pub const MAX_CUT_DEG: f64 = 75.0;

/// The corners of a reducer's cone set by hand: how far each is from the junction, mm along the run (the first of each pair is the side across the
/// run above its axis, the second the side below). A near corner is on the end of the run it joins (negative: inside that run, so the junction is
/// slanted); a far corner is where the cone's side meets the run's own straight side. Without it the cone is the symmetric 15 degree one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReducerShape {
    pub near_mm: [f64; 2],
    pub far_mm: [f64; 2],
    /// How far each corner is moved across the run from where its side would be, mm (positive: toward the side above the axis), so that a corner can sit
    /// on the corner of a duct that is not in line with this one, or a side can be left straight.
    #[serde(default)]
    pub near_across_mm: [f64; 2],
    #[serde(default)]
    pub far_across_mm: [f64; 2],
}

/// The cone where a duct run joins a larger or smaller one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctReducer {
    /// The diameter of the run it joins, mm.
    pub from_mm: f64,
    /// Whether the junction is at the run's far end (`false`: at its start, the block's origin).
    pub at_end: bool,
    /// How far the axis of the run it joins is from this one's, mm across the run (positive: toward the side above the axis): an eccentric reducer, one side
    /// straight, when the two runs are laid along one side.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub across_mm: f64,
    /// The whole section it starts from, when it is a unit's connection as high as the run is not: `from_mm` says the width only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_size: Option<super::RiserSize>,
}

impl DuctReducer {
    /// The section it starts from, as written in the quantities: its width, or both sides when they are known.
    pub fn from_label(&self) -> String {
        self.from_size.map_or_else(|| format!("{:.0}", self.from_mm), |s| s.label())
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The elbow where a run turns away from the one it continues.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctElbow {
    /// How far the run turns from the one before it, degrees: positive to the left of the air's way.
    pub angle_deg: f64,
    /// The radius of the duct's axis through the bend, mm.
    pub radius_mm: f64,
    /// Whether the run is entered by its far end (the bend is then at its end, not its origin).
    pub at_end: bool,
}

impl DuctElbow {
    /// How far from the corner the bend starts along each run, mm.
    pub fn tangent_mm(&self) -> f64 {
        self.radius_mm * (self.angle_deg.abs().to_radians() / 2.0).tan()
    }
}

/// Half the angle of a reducer's cone.
pub(super) const REDUCER_HALF_ANGLE_DEG: f64 = 15.0;
impl DuctParams {
    pub fn validate(&self) -> Result<()> {
        super::check_subnetwork(&self.subnetwork, self.subnetwork_colour.as_deref())?;
        if !(self.extra_m.is_finite() && (0.0..=1000.0).contains(&self.extra_m)) {
            return Err(invalid("The extra length of a duct is 0 to 1000 m."));
        }
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.reducer_shape.is_some_and(|s| !s.near_mm.iter().chain(&s.far_mm).all(|v| v.is_finite() && v.abs() <= 1.0e6)) {
            return Err(invalid("The corners of a reducer are numbers of millimetres."));
        }
        if !self.cut_deg.iter().all(|c| c.is_finite() && c.abs() <= MAX_CUT_DEG) {
            return Err(invalid(format!("An end cut is at most {MAX_CUT_DEG} degrees.")));
        }
        if !(self.piece_used_mm.is_finite() && (0.0..PIECE_RANGE_MM.1).contains(&self.piece_used_mm)) {
            return Err(invalid("The length already used of a piece of duct is 0 to 6000 mm."));
        }
        self.check_piece_mark()?;
        if self.piece_mm.is_some_and(|m| !(m >= PIECE_RANGE_MM.0 && m <= PIECE_RANGE_MM.1)) {
            return Err(invalid(format!("A piece of duct is {} to {} mm long.", PIECE_RANGE_MM.0, PIECE_RANGE_MM.1)));
        }
        if let Some(e) = self.elbow
            && !(e.angle_deg.is_finite() && e.angle_deg.abs() > 0.0 && e.angle_deg.abs() < 180.0 && e.radius_mm.is_finite() && e.radius_mm > 0.0)
        {
            return Err(invalid("An elbow turns by 0 to 180 degrees, with a radius above 0."));
        }
        if ![self.trim_start_mm, self.trim_end_mm].iter().all(|t| t.is_finite() && (0.0..=MAX_DUCT_LENGTH_M * 1000.0).contains(t)) {
            return Err(invalid("A trimmed length is 0 or more."));
        }
        if let Some(i) = self.insulation {
            if !(i.thickness_mm.is_finite() && (DUCT_INSULATION_MM.0..=DUCT_INSULATION_MM.1).contains(&i.thickness_mm)) {
                return Err(invalid(format!("A duct's insulation is {} to {} mm thick.", DUCT_INSULATION_MM.0, DUCT_INSULATION_MM.1)));
            }
            // Lining the inside must leave a clear section.
            if i.side == InsulationSide::Inside
                && 2.0 * i.thickness_mm >= self.plan_width_mm().min(if self.shape == DuctShape::Rectangular { self.height_mm } else { f64::MAX })
            {
                return Err(invalid("The insulation inside a duct leaves a clear section."));
            }
        }
        if self.flow_set && !self.flow_m3h.is_some_and(|f| f.is_finite() && f > 0.0 && f <= 10_000_000.0) {
            return Err(invalid("A duct's typed flow is more than 0 and at most 10 000 000 m\u{b3}/h."));
        }
        self.supports.map_or(Ok(()), |s| s.validate())?;
        let metres = self.length * self.units.mm_per_unit / 1000.0;
        if !(self.length.is_finite() && self.length > 0.0 && metres <= MAX_DUCT_LENGTH_M) {
            return Err(invalid(format!("A duct is longer than 0 and at most {MAX_DUCT_LENGTH_M} m.")));
        }
        if !(self.diameter_mm.is_finite() && (DUCT_DIAMETER_MM.0..=DUCT_DIAMETER_MM.1).contains(&self.diameter_mm)) {
            return Err(invalid(format!("A duct's diameter is {} to {} mm.", DUCT_DIAMETER_MM.0, DUCT_DIAMETER_MM.1)));
        }
        if self.shape == DuctShape::Rectangular {
            let side = |v: f64| v.is_finite() && (DUCT_DIAMETER_MM.0..=DUCT_DIAMETER_MM.1).contains(&v);
            if !(side(self.width_mm) && side(self.height_mm)) {
                return Err(invalid(format!("A rectangular duct's sides are {} to {} mm.", DUCT_DIAMETER_MM.0, DUCT_DIAMETER_MM.1)));
            }
        }
        if self.gaps_mm.len() > MAX_GAPS
            || self.gaps_mm.iter().any(|g| !(g[0].is_finite() && g[1].is_finite() && 0.0 <= g[0] && g[0] < g[1] && g[1] <= 1e9))
        {
            return Err(invalid(format!("A duct passes under at most {MAX_GAPS} others, each over a stretch of its length.")));
        }
        if self.covers.len() > MAX_GAPS
            || self.covers.iter().any(|c| {
                !c.gap_mm.iter().chain(&c.dash_mm).all(|v| v.is_finite() && (0.0..=1e9).contains(v))
                    || c.gap_mm[0] >= c.gap_mm[1]
                    || c.dash_mm[0] > c.dash_mm[1]
            })
        {
            return Err(invalid("A duct's crossings are not usable."));
        }
        let length_mm = self.length * self.units.mm_per_unit;
        if self.end_level_mm.is_some_and(|b| !(b.is_finite() && (-100_000.0..=1_000_000.0).contains(&b)))
            || (self.end_level_mm.is_some() && self.level_mm.is_none())
        {
            return Err(invalid("A sloping run has an altitude at both ends."));
        }
        if self.level_mm.is_some_and(|b| !(b.is_finite() && (-100_000.0..=1_000_000.0).contains(&b))) {
            return Err(invalid("The altitude of a duct's underside is a number of millimetres."));
        }
        if self.steps.len() > MAX_STEPS
            || !self.steps.iter().all(|t| {
                t.at_mm.is_finite()
                    && t.shift_mm.is_finite()
                    && t.at_mm >= -1e-6
                    && (LEVEL_STEP_MIN_MM..=20_000.0).contains(&t.shift_mm.abs())
                    && t.at_mm + t.shift_mm.abs() <= length_mm + 1e-6
            })
        {
            return Err(invalid(format!("A duct makes at most {MAX_STEPS} steps, each along its length.")));
        }
        let fits = |j: &DuctJog| {
            [j.centre_mm, j.half_mm, j.shift_mm].iter().all(|v| v.is_finite())
                && j.half_mm >= 0.0
                && (20.0..=5_000.0).contains(&j.shift_mm)
                && j.elbows_mm()[0] >= -1e-6
                && j.elbows_mm()[3] <= length_mm + 1e-6
        };
        if self.jogs.len() > MAX_JOGS || !self.jogs.iter().all(fits) {
            return Err(invalid(format!("A duct makes at most {MAX_JOGS} jogs, each along its length (a rise of 20 to 5000 mm).")));
        }
        for v in [self.flow_m3h, self.velocity, self.open_flow_m3h].into_iter().flatten() {
            if !(v.is_finite() && (0.0..=1e9).contains(&v)) {
                return Err(invalid("A duct's flow and velocity are 0 or more."));
            }
        }
        Ok(())
    }

    /// The width a plan shows, mm: the diameter, or the width of a rectangular duct.
    pub fn plan_width_mm(&self) -> f64 {
        match self.shape {
            DuctShape::Round => self.diameter_mm,
            DuctShape::Rectangular => self.width_mm,
        }
    }

    /// The size an end is cut across, mm: the height when it is cut downwards, else the width.
    fn cut_across_mm(&self, at_end: bool) -> f64 {
        match self.shape {
            DuctShape::Rectangular if self.cut_down[usize::from(at_end)] => self.height_mm,
            _ => self.plan_width_mm(),
        }
    }

    /// How far the short side of an end stops before the other with the cut asked for, mm: 0 where an elbow or a cone is.
    fn slant_asked_mm(&self, at_end: bool) -> f64 {
        let k = usize::from(at_end);
        let taken = [self.trim_start_mm, self.trim_end_mm][k] > 0.0 || self.reducer.is_some_and(|r| r.at_end == at_end);
        if taken { 0.0 } else { self.cut_across_mm(at_end) * self.cut_deg[k].abs().to_radians().tan() }
    }

    /// The length in plan of the straight part, mm: what an elbow or a cone takes at the ends is level.
    pub(super) fn straight_mm(&self) -> f64 {
        let (x0, x1) = self.straight_range();
        (x1 - x0) / self.units.to_units(1.0)
    }

    /// Whether the slants of the two ends hold in the straight part of the run, between its elbows and its cone.
    pub fn cuts_fit(&self) -> bool {
        self.slant_asked_mm(false) + self.slant_asked_mm(true) <= self.straight_mm() + 1e-6
    }

    /// The cut of an end as it is drawn, degrees: the one asked for, 0 where an elbow or a cone is, and less steep where the straight part became too
    /// short for it (the run was shortened, made bigger or joined to another since).
    pub fn cut_drawn_deg(&self, at_end: bool) -> f64 {
        let (asked, other) = (self.slant_asked_mm(at_end), self.slant_asked_mm(!at_end));
        let cut = self.cut_deg[usize::from(at_end)];
        if asked == 0.0 || self.cuts_fit() {
            return if asked == 0.0 { 0.0 } else { cut };
        }
        let room = self.straight_mm() / if other > 0.0 { 2.0 } else { 1.0 };
        (asked.min(room) / self.cut_across_mm(at_end)).atan().to_degrees().copysign(cut)
    }

    /// The end cut downwards and closed by a mesh, when there is one: how far its underside stops before its top, mm. `None` at a square end, one cut
    /// sideways, and where an elbow or a cone is.
    pub fn mesh_end_mm(&self, at_end: bool) -> Option<f64> {
        let cut = self.cut_drawn_deg(at_end);
        (self.cut_down[usize::from(at_end)] && cut != 0.0).then(|| self.cut_across_mm(at_end) * cut.abs().to_radians().tan())
    }

    /// The size as written on the plan: "Ø200" or "400×250".
    /// The altitude of the run's underside, mm: the one the user gave, else the one its height zone gives.
    pub fn altitude_mm(&self) -> Option<f64> {
        self.level_mm.or(self.bottom_mm)
    }

    pub fn size_label(&self) -> String {
        match self.shape {
            DuctShape::Round => format!("Ø{:.0}", self.diameter_mm),
            DuctShape::Rectangular => format!("{:.0}×{:.0}", self.width_mm, self.height_mm),
        }
    }

    /// The layer of the run: supply and extract ducts have their own, in their own colours.
    pub fn layer(&self) -> &'static str {
        match self.air {
            AirDirection::Supply => DUCT_LAYER,
            AirDirection::Extract => DUCT_EXTRACT_LAYER,
            AirDirection::Fresh => DUCT_FRESH_LAYER,
            AirDirection::Exhaust => DUCT_EXHAUST_LAYER,
        }
    }
}

impl DuctParams {
    /// The vertices of one side of the straight part, from `x0` to `x1` at height `y`: two points
    /// for a rigid duct, a zigzag for a flexible one.
    /// `x0`–`x1` less the stretches the run passes under other ducts, in drawing units along the run.
    fn solid_stretches(&self, x0: f64, x1: f64) -> Vec<(f64, f64)> {
        // A stretch with a mark is drawn whole (its mask hides it); the others are broken.
        let marked = |g: &[f64; 2]| self.covers.iter().any(|c| c.gap_mm[0] < g[1] && g[0] < c.gap_mm[1]);
        let mut gaps: Vec<(f64, f64)> =
            self.gaps_mm.iter().filter(|g| !marked(g)).map(|g| (self.units.to_units(g[0]), self.units.to_units(g[1]))).collect();
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut out, mut from) = (Vec::new(), x0);
        for (g0, g1) in gaps {
            // A stretch under another duct beyond the straight part (under an elbow's trim) cuts nothing off it.
            if g0 >= x1 {
                break;
            }
            if g0 > from {
                out.push((from, g0));
            }
            from = from.max(g1);
        }
        if from < x1 {
            out.push((from, x1));
        }
        out
    }

    fn side_points(&self, x0: f64, x1: f64, y: f64) -> Vec<Vec2> {
        if !self.flexible || x1 <= x0 {
            return vec![Vec2::new(x0, y), Vec2::new(x1, y)];
        }
        let d = self.units.to_units(self.diameter_mm);
        // Folds a third of a diameter apart, each bulging 30 % of the radius outwards.
        let teeth = (((x1 - x0) / (0.35 * d)).ceil() as usize).clamp(2, MAX_BELLOWS_VERTICES / 2) * 2;
        let amp = 0.3 * (d / 2.0) * y.signum();
        (0..=teeth)
            .map(|i| {
                let x = x0 + (x1 - x0) * i as f64 / teeth as f64;
                Vec2::new(x, if i % 2 == 1 { y + amp } else { y })
            })
            .collect()
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(DUCT_APP, DUCT_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<DuctParams> {
        let p: DuctParams = xdata::from_xdata(DUCT_APP, DUCT_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The duct an object is, when it is a block reference carrying usable duct data.
pub fn duct_of(e: &crate::Entity) -> Option<DuctParams> {
    match &e.kind {
        EntityKind::Insert(_) => DuctParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// Whether a run turned `rotation` radians reads upside down without a flipped label.
pub(super) fn reads_upside_down(rotation: f64) -> bool {
    let a = rotation.rem_euclid(std::f64::consts::TAU);
    a > std::f64::consts::FRAC_PI_2 + 1e-9 && a <= 3.0 * std::f64::consts::FRAC_PI_2 + 1e-9
}

/// How far from its axis, in diameters, a point may be and still be on a duct: snapping to the
/// lines drawn for a duct lands a radius off its axis.
pub(crate) const AXIS_REACH: f64 = 0.75;

/// Where the duct from `a` to `b` of `diameter` (drawing units) is cut by a branch ending or
/// starting at `at`: the foot of `at` on the axis, when `at` is within [`AXIS_REACH`] diameters (or
/// `tol`) of the axis and farther than that from either end. A branch that starts nearer an end is
/// at a corner, not a tee: ends that close already meet when the network is read, and a cut there
/// would leave a short piece that leads nowhere. `None` otherwise.
pub(super) fn interior_cut(a: Vec2, b: Vec2, diameter: f64, at: Vec2, tol: f64) -> Option<Vec2> {
    let length = a.dist(b);
    let along = (b - a).normalized();
    let t = (at - a).dot(along);
    let across = (at - a).cross(along).abs();
    let reach = tol.max(AXIS_REACH * diameter);
    (across <= reach && t > reach && t < length - reach).then(|| a + along * t)
}
