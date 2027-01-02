//! Trunking (goulotte) drawn in plan: the plastic channels that carry the refrigerant links of an air-conditioning unit along a wall, or the cables of
//! an electrical installation. A run is one straight length drawn as a band as wide as the trunking, with its size written on it, a block reference
//! with its parameters in extended data like the pipes. Where two runs meet and turn they have a flat elbow (a mitred corner), where a run ends on the
//! side of another a tee, and a free end an end cap. A coupler joins the 2 m lengths it is sold in: a short line across the band every 2 m of a
//! straight run, counted from the fitting it starts at. A vertical length (rising or dropping along a wall) shows in plan as the trunking's section,
//! crossed, with its height.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{HvacPiece, HvacUnits, check_label_height, invalid, label, v3, xdata};
use crate::{EntityKind, Line, RawTag, Result};

/// The registered application name of a trunking run's extended data.
pub const TRUNKING_APP: &str = "CADCRAFT_TRUNKING";
const TRUNKING_FORMAT: &str = "TRUNKING1";

/// The layers of the trunking for air conditioning and for electrical cables.
pub const TRUNKING_CLIM_LAYER: &str = "M-HVAC-TRUNK";
pub const TRUNKING_ELEC_LAYER: &str = "E-TRUNK";
pub const CABLE_TRAY_LAYER: &str = "E-TRAY";

/// The length a trunking is sold in, mm: a coupler joins two.
pub const TRUNKING_BAR_MM: f64 = 2000.0;
/// The same of a cable tray.
pub const TRAY_BAR_MM: f64 = 3000.0;
/// The usual widths and heights of cable trays, mm.
pub const TRAY_WIDTHS_MM: [f64; 8] = [50.0, 100.0, 150.0, 200.0, 300.0, 400.0, 500.0, 600.0];
pub const TRAY_HEIGHTS_MM: [f64; 3] = [30.0, 60.0, 100.0];

/// The width and height a trunking may have, mm.
pub const TRUNKING_WIDTH_MM: (f64, f64) = (10.0, 1000.0);
pub const TRUNKING_HEIGHT_MM: (f64, f64) = (5.0, 500.0);
/// Within how much of each other two ends are one point, mm, and from what change of slope an elbow turns up or down, radians.
const MEET_MM: f64 = 10.0;
const LEAST_CLIMB_RAD: f64 = 0.1;
/// The most height a vertical length may have, mm.
pub const MAX_TRUNKING_RISE_MM: f64 = 100_000.0;

/// What a trunking carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrunkingUsage {
    /// The refrigerant links and the condensate drain of an air-conditioning unit.
    #[default]
    Clim,
    /// Electrical cables.
    Electric,
    /// Electrical cables, on a perforated tray (chemin de câbles, dalle perforée).
    PerforatedTray,
    /// Electrical cables, on a welded wire tray (chemin de câbles, fil soudé).
    WireTray,
}

impl TrunkingUsage {
    pub const ALL: [TrunkingUsage; 4] = [TrunkingUsage::Clim, TrunkingUsage::Electric, TrunkingUsage::PerforatedTray, TrunkingUsage::WireTray];

    /// Whether it is an open cable tray, not a closed trunking.
    pub fn is_tray(self) -> bool {
        matches!(self, TrunkingUsage::PerforatedTray | TrunkingUsage::WireTray)
    }

    /// What is written before its size: goulotte, chemin de câbles, chemin de câbles en fil.
    pub fn code(self) -> &'static str {
        match self {
            TrunkingUsage::Clim | TrunkingUsage::Electric => "GT",
            TrunkingUsage::PerforatedTray => "CDC",
            TrunkingUsage::WireTray => "CDF",
        }
    }

    /// The length it is sold in, mm.
    pub fn bar_mm(self) -> f64 {
        if self.is_tray() { TRAY_BAR_MM } else { TRUNKING_BAR_MM }
    }

    pub fn name(self) -> &'static str {
        match self {
            TrunkingUsage::Clim => "clim",
            TrunkingUsage::Electric => "electric",
            TrunkingUsage::PerforatedTray => "perforatedTray",
            TrunkingUsage::WireTray => "wireTray",
        }
    }

    /// As the interface shows it.
    pub fn label(self) -> &'static str {
        match self {
            TrunkingUsage::Clim => "Air conditioning",
            TrunkingUsage::Electric => "Electrical",
            TrunkingUsage::PerforatedTray => "Perforated cable tray",
            TrunkingUsage::WireTray => "Wire cable tray",
        }
    }

    pub fn parse(text: &str) -> Option<TrunkingUsage> {
        match text.trim().to_ascii_lowercase().as_str() {
            "clim" | "c" | "ac" | "hvac" | "airconditioning" => Some(TrunkingUsage::Clim),
            "electric" | "electrical" | "e" | "elec" => Some(TrunkingUsage::Electric),
            "perforatedtray" | "perforated" | "tray" | "p" => Some(TrunkingUsage::PerforatedTray),
            "wiretray" | "wire" | "w" => Some(TrunkingUsage::WireTray),
            _ => None,
        }
    }

    pub fn layer(self) -> &'static str {
        match self {
            TrunkingUsage::Clim => TRUNKING_CLIM_LAYER,
            TrunkingUsage::Electric => TRUNKING_ELEC_LAYER,
            TrunkingUsage::PerforatedTray | TrunkingUsage::WireTray => CABLE_TRAY_LAYER,
        }
    }

    /// The size a new run starts with: (width, height), mm.
    pub fn default_size(self) -> (f64, f64) {
        match self {
            TrunkingUsage::Clim => (80.0, 60.0),
            TrunkingUsage::Electric => (60.0, 40.0),
            TrunkingUsage::PerforatedTray | TrunkingUsage::WireTray => (200.0, 60.0),
        }
    }

    /// The usual sizes, (width, height) mm, offered in the size menus.
    pub fn catalogue(self) -> Vec<(f64, f64)> {
        match self {
            TrunkingUsage::Clim => vec![(60.0, 60.0), (80.0, 60.0), (90.0, 60.0), (110.0, 75.0), (140.0, 90.0)],
            TrunkingUsage::Electric => vec![(40.0, 16.0), (60.0, 40.0), (80.0, 40.0), (100.0, 40.0), (80.0, 50.0)],
            _ => TRAY_HEIGHTS_MM.into_iter().flat_map(|h| TRAY_WIDTHS_MM.into_iter().map(move |w| (w, h))).collect(),
        }
    }
}

fn default_label_mm() -> f64 {
    100.0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn not(b: &bool) -> bool {
    !*b
}

/// A trunking run: what its block reference keeps. The run starts at the block's origin and goes along the block's x axis for `length`; a vertical
/// length (`rise_mm`) stands at the origin, its width along the x axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrunkingParams {
    /// Length, in drawing units (a vertical length: its width).
    pub length: f64,
    #[serde(default)]
    pub usage: TrunkingUsage,
    pub width_mm: f64,
    pub height_mm: f64,
    /// A vertical length: how far it rises (above 0) or drops (below 0), mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise_mm: Option<f64>,
    /// How high the run is laid, mm above the floor, when given (written on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_mm: Option<f64>,
    /// The height of its far end, mm above the floor, for a run that slopes; level without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_level_mm: Option<f64>,
    /// The flat elbow where the run joins the one before it: the mitred corner, drawn by this run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elbow: Option<super::DuctElbow>,
    /// What a fitting takes of the run at each end, mm (an elbow, or the side of the run a tee joins).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub trim_start_mm: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub trim_end_mm: f64,
    /// The end is closed by an end cap (nothing joins it).
    #[serde(default, skip_serializing_if = "not")]
    pub cap_start: bool,
    #[serde(default, skip_serializing_if = "not")]
    pub cap_end: bool,
    /// The end joins the side of another run: a tee.
    #[serde(default, skip_serializing_if = "not")]
    pub tee_start: bool,
    #[serde(default, skip_serializing_if = "not")]
    pub tee_end: bool,
    /// The couplers every 2 m are not drawn (they are still counted).
    #[serde(default, skip_serializing_if = "not")]
    pub hide_couplers: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default, skip_serializing_if = "not")]
    pub hide_label: bool,
    /// The run is longer than its drawing by this much, metres (counted in the take-off).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub extra_m: f64,
    /// The part of the installation the run belongs to, named by the user: listed with its length in the take-off.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subnetwork: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subnetwork_colour: Option<String>,
    /// The share of a cable tray to leave free for later cables, percent, when one is wanted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_percent: Option<f64>,
    /// The supports the run hangs from or stands on, when it has some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<super::RunSupports>,
    #[serde(default)]
    pub units: HvacUnits,
}

impl TrunkingParams {
    /// A run for `usage`, of its usual size.
    pub fn new(usage: TrunkingUsage, units: HvacUnits) -> TrunkingParams {
        let (width_mm, height_mm) = usage.default_size();
        TrunkingParams {
            length: 1.0,
            usage,
            width_mm,
            height_mm,
            rise_mm: None,
            level_mm: None,
            end_level_mm: None,
            elbow: None,
            trim_start_mm: 0.0,
            trim_end_mm: 0.0,
            cap_start: false,
            cap_end: false,
            tee_start: false,
            tee_end: false,
            hide_couplers: false,
            label_height_mm: default_label_mm(),
            hide_label: false,
            extra_m: 0.0,
            subnetwork: String::new(),
            subnetwork_colour: None,
            reserve_percent: None,
            supports: None,
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.length.is_finite() && self.length > 0.0 && self.length <= 1e9) {
            return Err(invalid("A trunking has a usable length."));
        }
        if !(self.width_mm.is_finite() && (TRUNKING_WIDTH_MM.0..=TRUNKING_WIDTH_MM.1).contains(&self.width_mm)) {
            return Err(invalid(format!("A trunking is {} to {} mm wide.", TRUNKING_WIDTH_MM.0, TRUNKING_WIDTH_MM.1)));
        }
        if !(self.height_mm.is_finite() && (TRUNKING_HEIGHT_MM.0..=TRUNKING_HEIGHT_MM.1).contains(&self.height_mm)) {
            return Err(invalid(format!("A trunking is {} to {} mm high.", TRUNKING_HEIGHT_MM.0, TRUNKING_HEIGHT_MM.1)));
        }
        if self.rise_mm.is_some_and(|r| !(r.is_finite() && r != 0.0 && r.abs() <= MAX_TRUNKING_RISE_MM)) {
            return Err(invalid("A vertical trunking rises or drops by up to 100 m."));
        }
        if self.level_mm.is_some_and(|l| !(l.is_finite() && l.abs() <= 1e6)) {
            return Err(invalid("The height of a trunking is not usable."));
        }
        if self.end_level_mm.is_some_and(|l| !(l.is_finite() && l.abs() <= 1e6) || self.level_mm.is_none() || self.rise_mm.is_some()) {
            return Err(invalid("A trunking that slopes needs the heights of its two ends."));
        }
        if let Some(e) = self.elbow
            && !(e.angle_deg.is_finite() && e.angle_deg.abs() > 0.0 && e.angle_deg.abs() < 180.0 && e.radius_mm.is_finite() && e.radius_mm > 0.0)
        {
            return Err(invalid("An elbow turns by 0 to 180 degrees, with a radius above 0."));
        }
        if ![self.trim_start_mm, self.trim_end_mm].into_iter().all(|t| t.is_finite() && t >= 0.0 && t <= self.length * self.units.mm_per_unit) {
            return Err(invalid("What a fitting takes of a trunking is 0 to its length."));
        }
        if !(self.extra_m.is_finite() && (0.0..=1000.0).contains(&self.extra_m)) {
            return Err(invalid("The extra length of a trunking is 0 to 1000 m."));
        }
        if self.reserve_percent.is_some_and(|r| !(0.0..=90.0).contains(&r)) {
            return Err(invalid("The reserve of a cable tray is 0 to 90 %."));
        }
        self.supports.map_or(Ok(()), |s| s.validate())?;
        self.units.validate()?;
        super::check_subnetwork(&self.subnetwork, self.subnetwork_colour.as_deref())?;
        check_label_height(self.label_height_mm)
    }

    /// The size as written on the plan: "80×60".
    pub fn size_text(&self) -> String {
        format!("{}×{}", trim_number(self.width_mm), trim_number(self.height_mm))
    }

    /// Its size after what it is: "GT 80×60", "CDC 300×60".
    pub fn size_label(&self) -> String {
        format!("{} {}", self.usage.code(), self.size_text())
    }

    /// Whether supports hold it: a cable tray laid flat (a trunking is screwed to its wall).
    pub fn can_be_held(&self) -> bool {
        self.usage.is_tray() && self.rise_mm.is_none()
    }

    pub fn layer(&self) -> &'static str {
        self.usage.layer()
    }

    /// How much higher its far end is, mm, for a run that slopes.
    pub fn slope_rise_mm(&self) -> f64 {
        super::duct::rise_between(self.level_mm, self.end_level_mm)
    }

    /// Length in metres: in plan with its slope (or the height of a vertical length), and the extra it has.
    pub fn length_m(&self) -> f64 {
        match self.rise_mm {
            Some(r) => r.abs() / 1000.0 + self.extra_m,
            None => (self.length * self.units.mm_per_unit).hypot(self.slope_rise_mm()) / 1000.0 + self.extra_m,
        }
    }

    /// The straight part between the fittings at its ends, drawing units from the start.
    pub fn straight_range(&self) -> (f64, f64) {
        let (t0, t1) = (self.units.to_units(self.trim_start_mm), self.units.to_units(self.trim_end_mm));
        (t0.min(self.length), (self.length - t1).max(t0.min(self.length)))
    }

    /// Where the couplers are, drawing units from the start: every 2 m of the straight part, from the fitting it starts at (a vertical length: along its
    /// height, so none in plan).
    pub fn coupler_positions(&self) -> Vec<f64> {
        if self.rise_mm.is_some() {
            return Vec::new();
        }
        let (x0, x1) = self.straight_range();
        // A bar that slopes is shorter in plan.
        let plan_mm = self.length * self.units.mm_per_unit;
        let bar = self.units.to_units(self.usage.bar_mm()) * plan_mm / plan_mm.hypot(self.slope_rise_mm());
        // A coupler within a centimetre of the end is the fitting's joint, not one more.
        let near = self.units.to_units(10.0);
        (1..).map(|k| x0 + bar * f64::from(k)).take_while(|x| *x < x1 - near).take(10_000).collect()
    }

    /// How many couplers the run needs: those of its straight part in plan, or those of a vertical length.
    pub fn couplers(&self) -> usize {
        match self.rise_mm {
            Some(r) => ((r.abs() - 10.0) / self.usage.bar_mm()).floor().max(0.0) as usize,
            None => self.coupler_positions().len(),
        }
    }

    /// The text written on the run: "GT 80×60", its height above the floor, or how far a vertical length rises.
    pub fn label_text(&self) -> String {
        let mut text = self.size_label();
        match self.rise_mm {
            Some(r) => text.push_str(&format!(" {}{} m", if r > 0.0 { "+" } else { "-" }, metres(r.abs()))),
            None => {
                if let Some(l) = self.level_mm {
                    let end = self.end_level_mm.map_or(String::new(), |e| format!("→{}", metres(e)));
                    text.push_str(&format!(" h={}{end} m", metres(l)));
                }
            }
        }
        text
    }

    /// The run drawn to scale: the two sides of its band, the flat elbow it has, its end caps, a line across at each coupler and its label. A vertical
    /// length: the trunking's section crossed by a diagonal (rising) or by two (dropping), with an arrow the way it goes.
    pub fn generate(&self, flip_label: bool) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let layer = super::subnetwork_layer(self.layer(), self.subnetwork_colour.as_deref());
        let line = |a: Vec2, b: Vec2| HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
        let r = self.units.to_units(self.width_mm) / 2.0;
        let mut pieces = Vec::new();
        let h = self.units.to_units(self.label_height_mm);
        let label_y;
        if let Some(rise) = self.rise_mm {
            // The section: its width along the wall (x), its depth away from it (y).
            let d = self.units.to_units(self.height_mm);
            let c = [Vec2::new(-r, 0.0), Vec2::new(r, 0.0), Vec2::new(r, d), Vec2::new(-r, d)];
            for k in 0..4 {
                pieces.push(line(c[k], c[(k + 1) % 4]));
            }
            pieces.push(line(c[0], c[2]));
            if rise < 0.0 {
                pieces.push(line(c[1], c[3]));
            }
            // The arrow, beside the section: up the drawing for a rise, down for a drop.
            let (x, len) = (r + 0.6 * r.max(d), 1.2 * r.max(d));
            let dir = if rise > 0.0 { 1.0 } else { -1.0 };
            let (tail, tip) = (Vec2::new(x, d / 2.0 - dir * len / 2.0), Vec2::new(x, d / 2.0 + dir * len / 2.0));
            let head = 0.35 * len;
            pieces.extend([
                line(tail, tip),
                line(tip, tip - Vec2::new(0.0, dir * head) + Vec2::new(0.5 * head, 0.0)),
                line(tip, tip - Vec2::new(0.0, dir * head) - Vec2::new(0.5 * head, 0.0)),
            ]);
            label_y = d + 1.1 * h;
        } else {
            let (x0, x1) = self.straight_range();
            pieces.push(line(Vec2::new(x0, -r), Vec2::new(x1, -r)));
            pieces.push(line(Vec2::new(x0, r), Vec2::new(x1, r)));
            if self.cap_start {
                pieces.push(line(Vec2::new(x0, -r), Vec2::new(x0, r)));
            }
            if self.cap_end {
                pieces.push(line(Vec2::new(x1, -r), Vec2::new(x1, r)));
            }
            pieces.extend(self.tray_marks(x0, x1, r).into_iter().map(|(a, b)| line(a, b)));
            if let Some(e) = self.elbow {
                pieces.extend(self.mitre(e, r).into_iter().map(|(a, b)| line(a, b)));
            }
            if !self.hide_couplers {
                // A little wider than the band, so it reads as a sleeve over the joint.
                for x in self.coupler_positions() {
                    pieces.push(line(Vec2::new(x, -1.25 * r), Vec2::new(x, 1.25 * r)));
                }
            }
            if let Some(s) = self.supports.filter(|_| self.can_be_held()) {
                pieces.extend(s.pieces(super::HeldRun::Tray, (x0, x1), self.width_mm, self.units));
            }
            label_y = r + 1.1 * h;
        }
        if !self.hide_label {
            let up = if flip_label { -1.0 } else { 1.0 };
            let x = if self.rise_mm.is_some() { 0.0 } else { self.length / 2.0 };
            let mut t = label(Vec2::new(x, label_y * up), h, self.label_text());
            if let EntityKind::Text(x) = &mut t {
                x.rotation = if flip_label { std::f64::consts::PI } else { 0.0 };
            }
            pieces.push(HvacPiece { layer, kind: t });
        }
        Ok(pieces)
    }

    /// What tells a cable tray from a trunking, from `x0` to `x1`: two rows of slots for a perforated one, its mesh for a wire one. A long run has its
    /// marks further apart, so a drawing stays light.
    fn tray_marks(&self, x0: f64, x1: f64, r: f64) -> Vec<(Vec2, Vec2)> {
        const MOST: f64 = 80.0;
        let step = self.units.to_units(300.0).max((x1 - x0) / MOST);
        let at = |x: f64, y: f64| Vec2::new(x, y);
        let places = (0..MOST as usize).map(|k| x0 + step * (k as f64 + 0.5)).take_while(|x| *x < x1);
        match self.usage {
            TrunkingUsage::PerforatedTray => {
                places.flat_map(|x| [-0.4 * r, 0.4 * r].map(|y| (at((x - 0.25 * step).max(x0), y), at((x + 0.25 * step).min(x1), y)))).collect()
            }
            TrunkingUsage::WireTray => places.map(|x| (at(x, -r), at(x, r))).chain([-0.4 * r, 0.4 * r].map(|y| (at(x0, y), at(x1, y)))).collect(),
            _ => Vec::new(),
        }
    }

    /// The lines of the flat elbow `e` at the run's start (or its end): the two sides of the corner up to the mitre, the mitre, and the joints with the
    /// two runs.
    fn mitre(&self, e: super::DuctElbow, r: f64) -> Vec<(Vec2, Vec2)> {
        let t = self.units.to_units(e.tangent_mm());
        let theta = e.angle_deg.to_radians();
        // Worked out at the start (the corner at the origin, the run leaving along +x); at the end the same, turned half a turn about the run's middle.
        let d_in = Vec2::new(theta.cos(), -theta.sin());
        let (n_in, n_out) = (d_in.perp(), Vec2::new(0.0, 1.0));
        let k = 1.0 + n_in.dot(n_out);
        if k.abs() < 1e-9 {
            return Vec::new();
        }
        let left = (n_in + n_out) * (r / k);
        let (back_l, back_r) = (-d_in * t + n_in * r, -d_in * t - n_in * r);
        let lines = [
            (Vec2::new(t, r), left),
            (left, back_l),
            (Vec2::new(t, -r), -left),
            (-left, back_r),
            (left, -left),
            (Vec2::new(t, -r), Vec2::new(t, r)),
            (back_l, back_r),
        ];
        let place = |p: Vec2| if e.at_end { Vec2::new(self.length - p.x, -p.y) } else { p };
        lines.into_iter().map(|(a, b)| (place(a), place(b))).collect()
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(TRUNKING_APP, TRUNKING_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<TrunkingParams> {
        let p: TrunkingParams = xdata::from_xdata(TRUNKING_APP, TRUNKING_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// Metres with two decimals at most: "2.2", "0.3".
fn metres(mm: f64) -> String {
    trim_number(mm / 1000.0)
}

fn trim_number(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The trunking an object is, when it is a block reference carrying usable trunking data.
pub fn trunking_of(e: &crate::Entity) -> Option<TrunkingParams> {
    match &e.kind {
        EntityKind::Insert(_) => TrunkingParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a trunking run from `a` to `b`; its `length` is set from the two points.
    pub fn add_trunking(&mut self, space: &crate::Space, common: crate::Common, mut p: TrunkingParams, a: Vec2, b: Vec2) -> Result<crate::Handle> {
        if !a.is_finite() || !b.is_finite() || a.dist(b) <= 0.0 {
            return Err(invalid("A trunking needs two different points."));
        }
        p.length = a.dist(b);
        p.rise_mm = None;
        self.insert_trunking(space, common, p, a, (b - a).angle())
    }

    /// Adds a vertical length of trunking at `at`, its width along `angle` (radians): it rises (or drops, below 0) by `rise_mm`.
    pub fn add_trunking_rise(
        &mut self,
        space: &crate::Space,
        common: crate::Common,
        mut p: TrunkingParams,
        at: Vec2,
        angle: f64,
        rise_mm: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !angle.is_finite() {
            return Err(invalid("A vertical trunking needs a usable point."));
        }
        p.length = p.units.to_units(p.width_mm);
        p.rise_mm = Some(rise_mm);
        p.end_level_mm = None;
        (p.elbow, p.trim_start_mm, p.trim_end_mm) = (None, 0.0, 0.0);
        (p.cap_start, p.cap_end, p.tee_start, p.tee_end) = (false, false, false, false);
        self.insert_trunking(space, common, p, at, angle)
    }

    fn insert_trunking(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: TrunkingParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        let pieces = p.generate(super::duct::reads_upside_down(rotation))?;
        common.xdata = xdata::replace(TRUNKING_APP, &common.xdata, p.to_xdata()?);
        common.layer = p.layer().into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(p.layer());
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Drags grip `index` of trunking `h` (0 and 2 its ends, 1 its middle: the run moves; a vertical length has one grip, its point) to `to`.
    /// `Ok(false)` when `h` is not a trunking, the grip does not exist or the run would be shorter than a millimetre.
    pub fn stretch_trunking_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some((mut p, a, b)) = self.trunking_ends(h) else { return Ok(false) };
        if !to.is_finite() {
            return Ok(false);
        }
        if p.rise_mm.is_some() {
            return if index == 0 { self.move_insert_to(h, to) } else { Ok(false) };
        }
        let Some(EntityKind::Insert(i)) = self.entity(h).map(|e| e.kind.clone()) else { return Ok(false) };
        let d = to - a.mid(b);
        let (na, nb) = match index {
            0 => (to, b),
            1 => (a + d, b + d),
            2 => (a, to),
            _ => return Ok(false),
        };
        if i.scale.x <= 0.0 || na.dist(nb) * p.units.mm_per_unit < 1.0 {
            return Ok(false);
        }
        // In the block's own lengths.
        let len = na.dist(nb) / i.scale.x;
        p.length = len;
        // What the fittings took is decided again once the run has moved.
        (p.trim_start_mm, p.trim_end_mm) = (p.trim_start_mm.min(len * p.units.mm_per_unit / 2.0), p.trim_end_mm.min(len * p.units.mm_per_unit / 2.0));
        self.relay_run(h, na, (nb - na).angle(), |d| d.regenerate_trunking(h, &p))
    }

    pub fn regenerate_trunking(&mut self, h: crate::Handle, p: &TrunkingParams) -> Result<()> {
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let EntityKind::Insert(i) = &e.kind else { return Err(invalid("The object is not a block reference.")) };
        let pieces = p.generate(super::duct::reads_upside_down(i.rotation))?;
        let tags = xdata::replace(TRUNKING_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        let layer = p.layer();
        self.ensure_layer(layer);
        self.modify_entity(h, |e| e.common.layer = layer.into())?;
        Ok(())
    }

    /// Trunking `h` with its data and its two ends in drawing coordinates (a vertical length: its point, twice).
    pub fn trunking_ends(&self, h: crate::Handle) -> Option<(TrunkingParams, Vec2, Vec2)> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = trunking_of(e)?;
        let a = Vec2::new(i.insert.x, i.insert.y);
        if p.rise_mm.is_some() {
            return Some((p, a, a));
        }
        let b = a + Vec2::from_angle(i.rotation) * (p.length * i.scale.x);
        Some((p, a, b))
    }
}

/// The trunking of one size in a take-off: its length, the 2 m lengths it takes and its fittings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrunkingQuantity {
    /// "80×60".
    pub size: String,
    pub length_m: f64,
    /// The 2 m lengths to buy: the whole length over 2 m, rounded up (the offcuts of one run serve another).
    pub bars: usize,
    pub couplers: usize,
    pub elbows: usize,
    /// The elbows that turn up or down: at the ends of a vertical length and of a slope.
    #[serde(default)]
    pub rise_elbows: usize,
    pub tees: usize,
    pub end_caps: usize,
    /// The vertical lengths (rising or dropping).
    pub rises: usize,
}

/// The column headings of a trunking table, in English (the interface and the workbook translate them).
pub const TRUNKING_COLUMNS: [&str; 9] =
    ["Size", "Length (m)", "2 m lengths", "Couplers", "Flat elbows", "Elbows up or down", "Tees", "End caps", "Vertical lengths"];

/// The same of a cable tray, sold in longer lengths.
pub const TRAY_COLUMNS: [&str; 9] =
    ["Size", "Length (m)", "3 m lengths", "Joints", "Flat elbows", "Elbows up or down", "Tees", "End caps", "Vertical lengths"];

impl TrunkingQuantity {
    /// The row of a table: the size, then the numbers in the order of [`TRUNKING_COLUMNS`].
    pub fn numbers(&self) -> [f64; 8] {
        let counts = [self.bars, self.couplers, self.elbows, self.rise_elbows, self.tees, self.end_caps, self.rises].map(|n| n as f64);
        let [bars, couplers, elbows, rise_elbows, tees, end_caps, rises] = counts;
        [self.length_m, bars, couplers, elbows, rise_elbows, tees, end_caps, rises]
    }
}

impl crate::Drawing {
    /// The elbows that turn up or down, each given by the run that leaves it: where a run ends at a vertical length, and where two runs meet that do
    /// not slope alike.
    fn trunking_rise_elbows(&self, usage: TrunkingUsage) -> Vec<crate::Handle> {
        // The ends of the runs: whose, where, how high, and how the run rises from there, radians.
        struct End {
            h: crate::Handle,
            storey: u64,
            at: Vec2,
            level: Option<f64>,
            climb: f64,
        }
        let (mut ends, mut uprights) = (Vec::new(), Vec::new());
        for e in self.model.iter() {
            let Some((p, a, b)) = self.trunking_ends(e.handle).filter(|t| t.0.usage == usage) else { continue };
            let storey = crate::storey_key(&e.common.xdata);
            if let Some(r) = p.rise_mm {
                let reach = p.units.to_units(p.width_mm.max(p.height_mm) + MEET_MM);
                uprights.push((storey, a, reach, p.level_mm.map(|l| [l, l + r])));
                continue;
            }
            let climb = p.slope_rise_mm().atan2(p.length * p.units.mm_per_unit);
            ends.push(End { h: e.handle, storey, at: a, level: p.level_mm, climb });
            ends.push(End { h: e.handle, storey, at: b, level: p.end_level_mm.or(p.level_mm), climb: -climb });
        }
        let met = |e: &End| {
            uprights.iter().any(|(storey, at, reach, levels)| {
                let beside = levels.zip(e.level).is_none_or(|(l, z)| l.iter().any(|l| (l - z).abs() <= 2.0 * MEET_MM));
                *storey == e.storey && at.dist(e.at) <= *reach && beside
            })
        };
        let near = HvacUnits::of(self).to_units(MEET_MM);
        let level = |e: &End, o: &End| e.level.zip(o.level).is_none_or(|(a, b)| (a - b).abs() <= 2.0 * MEET_MM);
        let joined = |e: &End, o: &End| o.h != e.h && o.storey == e.storey && o.at.dist(e.at) <= near && level(e, o);
        let turns = |e: &End, o: &End| joined(e, o) && (o.climb + e.climb).abs() > LEAST_CLIMB_RAD;
        // Of two runs, the one that slopes more (the first, alike) has the elbow.
        let has = |i: usize, e: &End| {
            e.climb != 0.0
                && ends.iter().enumerate().any(|(j, o)| {
                    let more = (e.climb.abs() - o.climb.abs()).abs();
                    turns(e, o) && if more > 1e-9 { e.climb.abs() > o.climb.abs() } else { i < j }
                })
        };
        ends.iter().enumerate().filter(|(i, e)| met(e) || has(*i, e)).map(|(_, e)| e.h).collect()
    }

    /// The trunking of model space laid for `usage`, by size: lengths to the centimetre.
    pub fn trunking_quantities(&self, usage: TrunkingUsage) -> Vec<TrunkingQuantity> {
        let mut out: Vec<TrunkingQuantity> = Vec::new();
        let bends = self.trunking_rise_elbows(usage);
        for (h, p) in self.model.iter().filter_map(|e| Some((e.handle, trunking_of(e)?))).filter(|(_, p)| p.usage == usage) {
            let size = if usage.is_tray() { p.size_label() } else { p.size_text() };
            let i = match out.iter().position(|q| q.size == size) {
                Some(i) => i,
                None => {
                    out.push(TrunkingQuantity { size, ..Default::default() });
                    out.len() - 1
                }
            };
            let q = &mut out[i];
            q.length_m += p.length_m();
            q.couplers += p.couplers();
            q.elbows += usize::from(p.elbow.is_some());
            q.rise_elbows += bends.iter().filter(|b| **b == h).count();
            q.tees += usize::from(p.tee_start) + usize::from(p.tee_end);
            q.end_caps += usize::from(p.cap_start) + usize::from(p.cap_end);
            q.rises += usize::from(p.rise_mm.is_some());
        }
        for q in &mut out {
            q.bars = (q.length_m * 1000.0 / usage.bar_mm() - 1e-6).ceil().max(0.0) as usize;
            q.length_m = (q.length_m * 100.0).round() / 100.0;
        }
        out.sort_by(|a, b| a.size.cmp(&b.size));
        out
    }
}

/// The rows of a workbook sheet of trunking, headings in the language `t` gives.
pub(super) fn trunking_sheet_rows(columns: &[&str; 9], list: &[TrunkingQuantity], t: impl Fn(&str) -> String) -> Vec<Vec<super::xlsx::SheetCell>> {
    use super::xlsx::SheetCell as C;
    let mut rows = vec![columns.iter().map(|c| C::head(t(c))).collect::<Vec<_>>()];
    for q in list {
        let mut row = vec![C::text(q.size.clone())];
        row.extend(q.numbers().into_iter().map(C::Num));
        rows.push(row);
    }
    rows
}
