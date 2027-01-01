//! Openings in walls: doors, double doors, windows and bays. An opening is a block reference of its
//! own, drawn across the wall it is in (its jambs, the leaf and arc of a door, the glazing of a
//! window), with its parameters in extended data. It sits on the wall's path, turned along it. The
//! wall under it is cut away when the walls are joined ([`crate::Drawing::cleanup_walls`]), so an
//! opening can be moved along the wall, copied or erased like any object, and the wall follows.
//!
//! The sizes are in millimetres; the height and the sill are kept for elevations and exports (a
//! plan shows only the width).

use cadcraft_geom::{PolyVertex, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::ventilation::{HvacPiece, OpeningThermal, xdata};
use crate::{DocError, EntityKind, Line, LwPolyline, RawTag, Result, WallUnits};

/// The registered application name of an opening's extended data.
pub const OPENING_APP: &str = "CADCRAFT_OPENING";
/// The layers of doors and bays, and of windows.
pub const DOOR_LAYER: &str = "A-DOOR";
pub const WINDOW_LAYER: &str = "A-GLAZ";
/// Largest side of an opening, mm.
pub const MAX_OPENING_MM: f64 = 20_000.0;
/// How far an outer sill may stand out or go past its opening, mm.
const MAX_SILL_MM: f64 = 1000.0;
/// The longest name of a window style.
const MAX_STYLE_NAME: usize = 64;
const XDATA_FORMAT: &str = "OPENING1";
/// The usual leaf widths of a single and of a double door, mm.
pub const DOOR_WIDTHS_MM: [f64; 4] = [730.0, 830.0, 930.0, 1030.0];
pub const DOUBLE_DOOR_WIDTHS_MM: [f64; 3] = [1400.0, 1600.0, 1800.0];
/// The usual windows, mm: width, height and sill, their heads at 2.15 m like that of a door; the French windows last, down to the floor.
pub const WINDOW_SIZES_MM: [(f64, f64, f64); 14] = [
    (600.0, 750.0, 1400.0),
    (600.0, 950.0, 1200.0),
    (800.0, 950.0, 1200.0),
    (800.0, 1150.0, 1000.0),
    (1000.0, 1150.0, 1000.0),
    (1000.0, 1250.0, 900.0),
    (1200.0, 1250.0, 900.0),
    (1400.0, 1250.0, 900.0),
    (1600.0, 1250.0, 900.0),
    (1800.0, 1250.0, 900.0),
    (800.0, 2150.0, 0.0),
    (1200.0, 2150.0, 0.0),
    (1400.0, 2150.0, 0.0),
    (1800.0, 2150.0, 0.0),
];
/// The fire ratings a door can have, minutes.
pub const FIRE_RATINGS: [u32; 4] = [30, 60, 90, 120];
/// How thick the drawn leaf of a door is, mm.
const LEAF_MM: f64 = 40.0;

fn invalid(m: impl Into<String>) -> DocError {
    DocError::Invalid(m.into())
}

fn v3(p: Vec2) -> Vec3 {
    Vec3::new(p.x, p.y, 0.0)
}

/// A text centred on `at`, turned over when `flip`: a wall running leftward would show it upside down.
fn middle_text(at: Vec2, height: f64, value: String, flip: bool) -> EntityKind {
    EntityKind::Text(crate::Text {
        backwards: false,
        upside_down: false,
        insert: v3(at),
        align_pt: Some(v3(at)),
        height,
        value,
        rotation: if flip { std::f64::consts::PI } else { 0.0 },
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: crate::HAlign::Center,
        valign: crate::VAlign::Middle,
    })
}

/// What an opening is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpeningKind {
    /// A single-leaf door.
    #[default]
    Door,
    DoubleDoor,
    Window,
    /// A bay: an opening with no joinery.
    Bay,
}

impl OpeningKind {
    pub const ALL: [OpeningKind; 4] = [OpeningKind::Door, OpeningKind::DoubleDoor, OpeningKind::Window, OpeningKind::Bay];

    pub fn parse(text: &str) -> Option<OpeningKind> {
        match text.trim().to_ascii_lowercase().as_str() {
            "door" | "porte" | "d" => Some(OpeningKind::Door),
            "doubledoor" | "double" | "portedouble" | "dd" => Some(OpeningKind::DoubleDoor),
            "window" | "fenetre" | "fenêtre" | "w" => Some(OpeningKind::Window),
            "bay" | "baie" | "opening" | "b" => Some(OpeningKind::Bay),
            _ => None,
        }
    }

    /// The name a command takes.
    pub fn name(self) -> &'static str {
        match self {
            OpeningKind::Door => "door",
            OpeningKind::DoubleDoor => "doubleDoor",
            OpeningKind::Window => "window",
            OpeningKind::Bay => "bay",
        }
    }

    /// What the interface and the quantities call it, in English.
    pub fn label(self) -> &'static str {
        match self {
            OpeningKind::Door => "Door",
            OpeningKind::DoubleDoor => "Double door",
            OpeningKind::Window => "Window",
            OpeningKind::Bay => "Bay",
        }
    }

    /// Width, height and sill a new opening of the kind starts with, mm.
    pub fn default_size_mm(self) -> (f64, f64, f64) {
        match self {
            OpeningKind::Door => (900.0, 2100.0, 0.0),
            OpeningKind::DoubleDoor => (1400.0, 2100.0, 0.0),
            OpeningKind::Window => (1200.0, 1200.0, 900.0),
            OpeningKind::Bay => (1000.0, 2100.0, 0.0),
        }
    }
}

/// How an opening is drawn in plan: its joinery, with the same kind (door, window...) and sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpeningStyle {
    /// The swing of a door, the glazing lines of a window.
    #[default]
    Standard,
    /// Two leaves sliding past each other (a sliding door or window, an elevator door opening to one side).
    Sliding,
    /// A leaf sliding into the thickness of the wall.
    Pocket,
    /// A folding door: a zigzag across the opening.
    Folding,
    /// A tilting (garage) door: a leaf across the opening, crossed.
    Tilting,
    /// Two leaves parting at the centre (an elevator door).
    CentreParting,
    /// A revolving door: a circle with its four wings.
    Revolving,
    /// A window with a leaf swinging on a hinge.
    Casement,
    /// A window with two leaves swinging.
    DoubleCasement,
    /// A window that does not open.
    Fixed,
    /// A roof window: the whole thickness of the wall, crossed.
    Skylight,
    /// A leaf sliding along one face of the wall, on a rail (a barn door, the sliding door of a cold room).
    SurfaceSliding,
    /// A leaf that swings both ways.
    SwingBoth,
    /// A curtain of hanging strips.
    Strip,
    /// A door that rolls up into a box over the opening.
    Roller,
    /// A garage door of hinged panels running up under the ceiling.
    Sectional,
    /// The same, running along the side wall.
    SectionalSide,
    /// A tilting garage door that never stands out of the wall.
    TiltingFlush,
}

impl OpeningStyle {
    pub const ALL: [OpeningStyle; 18] = [
        OpeningStyle::Standard,
        OpeningStyle::Sliding,
        OpeningStyle::Pocket,
        OpeningStyle::Folding,
        OpeningStyle::Tilting,
        OpeningStyle::CentreParting,
        OpeningStyle::Revolving,
        OpeningStyle::Casement,
        OpeningStyle::DoubleCasement,
        OpeningStyle::Fixed,
        OpeningStyle::Skylight,
        OpeningStyle::SurfaceSliding,
        OpeningStyle::SwingBoth,
        OpeningStyle::Strip,
        OpeningStyle::Roller,
        OpeningStyle::Sectional,
        OpeningStyle::SectionalSide,
        OpeningStyle::TiltingFlush,
    ];

    /// Whether how far it is open is a percentage of its run rather than an angle.
    pub fn percent(self) -> bool {
        matches!(
            self,
            OpeningStyle::Sliding
                | OpeningStyle::SurfaceSliding
                | OpeningStyle::Tilting
                | OpeningStyle::TiltingFlush
                | OpeningStyle::Roller
                | OpeningStyle::Sectional
                | OpeningStyle::SectionalSide
        )
    }

    /// The name a command takes.
    pub fn name(self) -> &'static str {
        match self {
            OpeningStyle::Standard => "standard",
            OpeningStyle::Sliding => "sliding",
            OpeningStyle::Pocket => "pocket",
            OpeningStyle::Folding => "folding",
            OpeningStyle::Tilting => "tilting",
            OpeningStyle::CentreParting => "centreParting",
            OpeningStyle::Revolving => "revolving",
            OpeningStyle::Casement => "casement",
            OpeningStyle::DoubleCasement => "doubleCasement",
            OpeningStyle::Fixed => "fixed",
            OpeningStyle::Skylight => "skylight",
            OpeningStyle::SurfaceSliding => "surfaceSliding",
            OpeningStyle::SwingBoth => "swingBoth",
            OpeningStyle::Strip => "strip",
            OpeningStyle::Roller => "roller",
            OpeningStyle::Sectional => "sectional",
            OpeningStyle::SectionalSide => "sectionalSide",
            OpeningStyle::TiltingFlush => "tiltingFlush",
        }
    }

    /// What the interface and the quantities call it, in English.
    pub fn label(self) -> &'static str {
        match self {
            OpeningStyle::Standard => "Standard",
            OpeningStyle::Sliding => "Sliding",
            OpeningStyle::Pocket => "Pocket",
            OpeningStyle::Folding => "Folding",
            OpeningStyle::Tilting => "Tilting",
            OpeningStyle::CentreParting => "Centre parting",
            OpeningStyle::Revolving => "Revolving",
            OpeningStyle::Casement => "Casement, one sash",
            OpeningStyle::DoubleCasement => "Casement, two sashes",
            OpeningStyle::Fixed => "Fixed",
            OpeningStyle::Skylight => "Skylight",
            OpeningStyle::SurfaceSliding => "Sliding on the wall",
            OpeningStyle::SwingBoth => "Swinging both ways",
            OpeningStyle::Strip => "Strip curtain",
            OpeningStyle::Roller => "Rolling",
            OpeningStyle::Sectional => "Sectional",
            OpeningStyle::SectionalSide => "Side sectional",
            OpeningStyle::TiltingFlush => "Tilting inside",
        }
    }

    pub fn parse(text: &str) -> Option<OpeningStyle> {
        let t = text.trim().to_ascii_lowercase();
        OpeningStyle::ALL.into_iter().find(|s| s.name().to_ascii_lowercase() == t)
    }
}

/// An opening: what its block reference keeps. The block's origin is the opening's centre on the
/// wall's path; its x axis runs along the wall and its y axis to the left of the wall's direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningParams {
    pub kind: OpeningKind,
    /// How it is drawn; absent in drawings made before styles existed (the standard symbol).
    #[serde(default)]
    pub style: OpeningStyle,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Height of the sill above the floor, mm.
    pub sill_mm: f64,
    /// Whether a door opens to the right of the wall's direction instead of the left.
    #[serde(default)]
    pub flip_side: bool,
    /// Whether the hinge of a single door is at the end of the opening instead of the start.
    #[serde(default)]
    pub flip_hand: bool,
    /// How far its leaves are open: 0 to 180 degrees, or 0 to 100 percent of the run of a sliding one ([`OpeningParams::open`]). Absent in
    /// drawings made before it existed, which keep the symbol they had.
    #[serde(default)]
    pub open_deg: Option<f64>,
    /// How thick the leaf of a door is, mm: 80 to 100 for that of a cold room; absent, the usual 40.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaf_mm: Option<f64>,
    /// The shutter of the opening, how far it is open (percent; absent: all of it) and the height of its box, mm (absent: the usual one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter: Option<ShutterKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_open: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_box_mm: Option<f64>,
    /// How far the outer sill of a window stands out of the wall, mm (0: none), and how much longer than the opening it is at each end.
    #[serde(default)]
    pub sill_out_mm: f64,
    #[serde(default)]
    pub sill_over_mm: f64,
    /// What the outer sill is made of ([`OpeningParams::sill`]). Absent in drawings made before it existed.
    #[serde(default)]
    pub sill_kind: Option<SillKind>,
    /// How far the flashing, the sheet that goes from the foot of the frame over the sill, stands out of the wall, mm (0: none).
    #[serde(default)]
    pub flashing_mm: f64,
    /// Whether the leaves have a drip at their foot ([`OpeningParams::has_drip`]). It does not show in plan.
    #[serde(default)]
    pub drip: bool,
    /// The style its sill, flashing and drip come from (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub window_style: String,
    /// Its frame, its glass and its U for the losses, and what the 3D colours the frame by; what is not given is the general choice of the heating
    /// load.
    #[serde(default, skip_serializing_if = "OpeningThermal::is_empty")]
    pub thermal: OpeningThermal,
    /// How long the door holds a fire back, minutes (EI 30, 60, 90, 120), when it was given, and whether the plan says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire_ei: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_fire: bool,
    /// How far the wall's two faces are from its path, mm, to the left (positive) and to the right
    /// (negative): the symbol is drawn across them. Set from the wall when the walls are joined.
    #[serde(default = "default_left")]
    pub left_mm: f64,
    #[serde(default = "default_right")]
    pub right_mm: f64,
    #[serde(default)]
    pub units: WallUnits,
}

fn default_left() -> f64 {
    100.0
}

fn default_right() -> f64 {
    -100.0
}

impl OpeningParams {
    /// A new opening of `kind` at its default size, across a wall of 200 mm. The leaves of a window swing to the right of the wall, which is the
    /// inside: the exterior layer of a wall is on its left.
    pub fn new(kind: OpeningKind, units: WallUnits) -> OpeningParams {
        let (width_mm, height_mm, sill_mm) = kind.default_size_mm();
        let window = kind == OpeningKind::Window;
        OpeningParams {
            kind,
            style: OpeningStyle::Standard,
            width_mm,
            height_mm,
            sill_mm,
            flip_side: window,
            flip_hand: false,
            open_deg: window.then_some(0.0),
            leaf_mm: None,
            shutter: None,
            shutter_open: None,
            shutter_box_mm: None,
            sill_out_mm: if window { SILL_OUT_MM } else { 0.0 },
            sill_over_mm: if window { SILL_OVER_MM } else { 0.0 },
            sill_kind: window.then_some(SillKind::Concrete),
            flashing_mm: 0.0,
            drip: window,
            window_style: String::new(),
            thermal: OpeningThermal::default(),
            fire_ei: None,
            show_fire: false,
            left_mm: 100.0,
            right_mm: -100.0,
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        let size = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_OPENING_MM;
        if !size(self.width_mm) || !size(self.height_mm) {
            return Err(invalid(format!("An opening's width and height are more than 0 and at most {MAX_OPENING_MM} mm.")));
        }
        if !(self.sill_mm.is_finite() && (0.0..=MAX_OPENING_MM).contains(&self.sill_mm)) {
            return Err(invalid(format!("An opening's sill is 0 to {MAX_OPENING_MM} mm.")));
        }
        if self.open_deg.is_some_and(|v| !(0.0..=180.0).contains(&v)) {
            return Err(invalid("The leaves of an opening are open 0 to 180 degrees."));
        }
        if self.leaf_mm.is_some_and(|v| !(10.0..=250.0).contains(&v)) {
            return Err(invalid("The leaf of a door is 10 to 250 mm thick."));
        }
        if self.shutter_open.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
            return Err(invalid("A shutter is open 0 to 100 percent."));
        }
        if self.shutter_box_mm.is_some_and(|v| !(50.0..=600.0).contains(&v)) {
            return Err(invalid("The box of a shutter is 50 to 600 mm high."));
        }
        if ![self.sill_out_mm, self.sill_over_mm].iter().all(|v| (0.0..=MAX_SILL_MM).contains(v)) {
            return Err(invalid(format!("The outer sill of a window stands out and goes past the opening by 0 to {MAX_SILL_MM} mm.")));
        }
        if !(0.0..=MAX_SILL_MM).contains(&self.flashing_mm) {
            return Err(invalid(format!("The flashing of a window stands out by 0 to {MAX_SILL_MM} mm.")));
        }
        if self.window_style.chars().count() > MAX_STYLE_NAME || self.window_style.chars().any(char::is_control) {
            return Err(invalid(format!("The name of a window style has at most {MAX_STYLE_NAME} characters.")));
        }
        if let Some(why) = self.thermal_error() {
            return Err(invalid(why));
        }
        if self.fire_ei.is_some_and(|m| !FIRE_RATINGS.contains(&m) || !self.is_door()) {
            return Err(invalid("A door is EI 30, 60, 90 or 120; windows and bays have no fire rating."));
        }
        if !(self.left_mm.is_finite()
            && self.right_mm.is_finite()
            && self.left_mm > self.right_mm
            && self.left_mm.abs() <= 1e6
            && self.right_mm.abs() <= 1e6)
        {
            return Err(invalid("The wall faces of an opening are not usable."));
        }
        if !(self.units.mm_per_unit.is_finite() && self.units.mm_per_unit > 0.0 && self.units.mm_per_unit <= 1e6) {
            return Err(invalid("The drawing units are not usable."));
        }
        Ok(())
    }

    pub fn is_door(&self) -> bool {
        matches!(self.kind, OpeningKind::Door | OpeningKind::DoubleDoor)
    }

    /// "EI 30"; empty when no rating was given.
    pub fn fire_text(&self) -> String {
        self.fire_ei.map_or(String::new(), |m| format!("EI {m}"))
    }

    /// The fire rating as the plan says it, beside the wall on the side the door does not swing to, the right way up for a wall at `rotation`.
    fn fire_label(&self, rotation: f64) -> Option<HvacPiece> {
        const HEIGHT_MM: f64 = 100.0;
        self.fire_ei.filter(|_| self.show_fire)?;
        let u = |mm: f64| self.units.to_units(mm);
        let y = if self.flip_side { u(self.left_mm + HEIGHT_MM) } else { u(self.right_mm - HEIGHT_MM) };
        Some(HvacPiece { layer: DOOR_LAYER, kind: middle_text(Vec2::new(0.0, y), u(HEIGHT_MM), self.fire_text(), rotation.cos() < -1e-9) })
    }

    /// Width in drawing units.
    pub fn width(&self) -> f64 {
        self.units.to_units(self.width_mm)
    }

    /// The symbol across the wall, in the block's coordinates.
    /// What can be turned on this opening: the side its leaves swing to (`flip_side`) and the end of its hinge (`flip_hand`). A door or
    /// a window with leaves swinging takes the side; one with a single leaf, or a pocket door, takes the hinge.
    pub fn turns(&self) -> (bool, bool) {
        if self.framed() {
            return (true, !self.two_leaves());
        }
        match (self.style, self.kind) {
            (OpeningStyle::Standard, OpeningKind::Door) | (OpeningStyle::Casement, _) => (true, true),
            (OpeningStyle::Standard, OpeningKind::DoubleDoor) | (OpeningStyle::DoubleCasement, _) => (true, false),
            (OpeningStyle::Pocket, _) => (false, true),
            (OpeningStyle::SurfaceSliding | OpeningStyle::SectionalSide, _) | (OpeningStyle::SwingBoth, OpeningKind::Door) => (true, true),
            (OpeningStyle::SwingBoth | OpeningStyle::Roller | OpeningStyle::Sectional | OpeningStyle::TiltingFlush, _) => (true, false),
            // The shutter says which way it turns when the joinery does not.
            _ => (self.shutter.is_some(), self.shutter == Some(ShutterKind::SwingOne)),
        }
    }

    /// How thick the leaf of a door is, mm.
    pub fn leaf_thickness_mm(&self) -> f64 {
        self.leaf_mm.unwrap_or(LEAF_MM)
    }

    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |mm: f64| self.units.to_units(mm);
        let (hw, left, right) = (u(self.width_mm) / 2.0, u(self.left_mm), u(self.right_mm));
        let line = |layer: &'static str, a: Vec2, b: Vec2| HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
        let rect = |layer: &'static str, corners: [Vec2; 4]| HvacPiece {
            layer,
            kind: EntityKind::LwPolyline(LwPolyline {
                vertices: corners.iter().map(|p| PolyVertex::new(*p)).collect(),
                closed: true,
                const_width: 0.0,
                elevation: 0.0,
                plinegen: false,
            }),
        };
        let mut v = vec![line(DOOR_LAYER, Vec2::new(-hw, right), Vec2::new(-hw, left)), line(DOOR_LAYER, Vec2::new(hw, right), Vec2::new(hw, left))];
        let lay = if self.kind == OpeningKind::Window { WINDOW_LAYER } else { DOOR_LAYER };
        // A leaf of `len` hinged at x = `hinge_x`, open to the side the door swings to, and the arc of its swing from the closed position (which
        // lies along the wall, toward the far jamb).
        let leaf = |hinge_x: f64, len: f64, toward_right_end: bool| -> Vec<HvacPiece> {
            let (y_face, out) = if self.flip_side { (right, -1.0) } else { (left, 1.0) };
            let along = Vec2::new(if toward_right_end { 1.0 } else { -1.0 }, 0.0);
            let swing = joinery::Swing::new(Vec2::new(hinge_x, y_face), along, Vec2::new(0.0, out), len, self.open());
            let half = u(self.leaf_thickness_mm()) / 2.0;
            std::iter::once(swing.leaf(lay, -half, half)).chain(swing.arc(lay)).collect()
        };
        let mid = (left + right) / 2.0;
        let gap = 0.15 * (left - right);
        let leaf_h = u(self.leaf_thickness_mm()) / 2.0;
        // A leaf across the opening between `x0` and `x1`, centred on `y`.
        let slab = |x0: f64, x1: f64, y: f64| {
            rect(lay, [Vec2::new(x0, y - leaf_h), Vec2::new(x1, y - leaf_h), Vec2::new(x1, y + leaf_h), Vec2::new(x0, y + leaf_h)])
        };
        v.extend(self.outer_sill());
        v.extend(self.shutter_pieces(lay));
        if self.framed() {
            v.extend(self.window_joinery());
            return Ok(v);
        }
        match self.style {
            OpeningStyle::Standard => {}
            OpeningStyle::SurfaceSliding
            | OpeningStyle::SwingBoth
            | OpeningStyle::Strip
            | OpeningStyle::Roller
            | OpeningStyle::Sectional
            | OpeningStyle::SectionalSide
            | OpeningStyle::TiltingFlush => {
                v.extend(self.special_door());
                return Ok(v);
            }
            OpeningStyle::Sliding => {
                // Open, the first leaf runs behind the second.
                let run = 0.9 * hw * (self.open() / 100.0).min(1.0);
                v.push(slab(-hw + run, 0.1 * hw + run, mid + gap));
                v.push(slab(-0.1 * hw, hw, mid - gap));
                return Ok(v);
            }
            OpeningStyle::Pocket => {
                // The leaf drawn half drawn into the wall, on the side of the hinge.
                let (x0, x1) = if self.flip_hand { (-2.0 * hw, 0.0) } else { (0.0, 2.0 * hw) };
                v.push(slab(x0, x1, mid));
                return Ok(v);
            }
            OpeningStyle::Folding => {
                for k in 0..4 {
                    let (x0, x1) = (-hw + f64::from(k) * hw / 2.0, -hw + f64::from(k + 1) * hw / 2.0);
                    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                    v.push(line(lay, Vec2::new(x0, mid - sign * gap), Vec2::new(x1, mid + sign * gap)));
                }
                return Ok(v);
            }
            OpeningStyle::Tilting => {
                v.push(slab(-hw, hw, mid));
                v.push(line(lay, Vec2::new(-hw, mid - gap), Vec2::new(hw, mid + gap)));
                v.push(line(lay, Vec2::new(-hw, mid + gap), Vec2::new(hw, mid - gap)));
                return Ok(v);
            }
            OpeningStyle::CentreParting => {
                v.push(slab(-hw, 0.0, mid));
                v.push(slab(0.0, hw, mid));
                return Ok(v);
            }
            OpeningStyle::Revolving => {
                v.push(HvacPiece { layer: lay, kind: EntityKind::Circle(crate::Circle { center: v3(Vec2::new(0.0, mid)), radius: hw }) });
                v.push(line(lay, Vec2::new(-hw, mid), Vec2::new(hw, mid)));
                v.push(line(lay, Vec2::new(0.0, mid - hw), Vec2::new(0.0, mid + hw)));
                return Ok(v);
            }
            OpeningStyle::Fixed => {
                v.push(line(WINDOW_LAYER, Vec2::new(-hw, mid), Vec2::new(hw, mid)));
                return Ok(v);
            }
            OpeningStyle::Skylight => {
                v.push(line(WINDOW_LAYER, Vec2::new(-hw, left), Vec2::new(hw, right)));
                v.push(line(WINDOW_LAYER, Vec2::new(-hw, right), Vec2::new(hw, left)));
                return Ok(v);
            }
            OpeningStyle::Casement => {
                v.push(line(WINDOW_LAYER, Vec2::new(-hw, mid), Vec2::new(hw, mid)));
                let (hinge_x, toward_right_end) = if self.flip_hand { (hw, false) } else { (-hw, true) };
                v.extend(leaf(hinge_x, 2.0 * hw, toward_right_end));
                return Ok(v);
            }
            OpeningStyle::DoubleCasement => {
                v.push(line(WINDOW_LAYER, Vec2::new(-hw, mid), Vec2::new(hw, mid)));
                v.extend(leaf(-hw, hw, true));
                v.extend(leaf(hw, hw, false));
                return Ok(v);
            }
        }
        match self.kind {
            OpeningKind::Door => {
                // The hinge at the start of the opening by default, the leaf swinging toward the end.
                let (hinge_x, toward_right_end) = if self.flip_hand { (hw, false) } else { (-hw, true) };
                v.extend(leaf(hinge_x, 2.0 * hw, toward_right_end));
            }
            OpeningKind::DoubleDoor => {
                v.extend(leaf(-hw, hw, true));
                v.extend(leaf(hw, hw, false));
            }
            OpeningKind::Window => {
                // Three lines of glazing across the width, the middle one on the path's side of the wall's middle.
                for y in [mid - gap, mid, mid + gap] {
                    v.push(line(WINDOW_LAYER, Vec2::new(-hw, y), Vec2::new(hw, y)));
                }
            }
            OpeningKind::Bay => {}
        }
        Ok(v)
    }

    /// How far from the wall's path its provisional dimensions are drawn, drawing units.
    pub fn dimension_line(&self) -> f64 {
        self.units.to_units(self.left_mm + 300.0)
    }

    /// The two temporary dimensions shown while the opening is placed, in the block's coordinates:
    /// from the face at the start of the wall to the nearer edge of the opening (`to_start`), and
    /// from the other edge to the face at the end (`to_end`), both in drawing units, drawn beside
    /// the wall's left face with their value in millimetres. `flip`: the text is turned over, for a
    /// wall running leftward, so it reads the right way up.
    pub fn provisional_dimensions(&self, to_start: f64, to_end: f64, flip: bool) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (hw, y) = (u(self.width_mm) / 2.0, self.dimension_line());
        let (tick, height) = (u(60.0), u(120.0));
        let line = |a: Vec2, b: Vec2| HvacPiece { layer: DOOR_LAYER, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
        let mut out = Vec::new();
        for (from, to, value) in [(-hw - to_start, -hw, to_start), (hw, hw + to_end, to_end)] {
            if !(value.is_finite() && value > 1e-9) {
                continue;
            }
            out.push(line(Vec2::new(from, y), Vec2::new(to, y)));
            for x in [from, to] {
                out.push(line(Vec2::new(x, y - tick), Vec2::new(x, y + tick)));
            }
            let at = Vec2::new((from + to) / 2.0, y + if flip { -2.0 } else { 2.0 } * tick);
            out.push(HvacPiece { layer: DOOR_LAYER, kind: middle_text(at, height, self.units.dimension_text(value), flip) });
        }
        out
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(OPENING_APP, XDATA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<OpeningParams> {
        let p: OpeningParams = xdata::from_xdata(OPENING_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The opening an object is, when it is a block reference carrying usable opening data.
pub fn opening_of(e: &crate::Entity) -> Option<OpeningParams> {
    match &e.kind {
        EntityKind::Insert(_) => OpeningParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// Where a point meets a wall: the wall and its segment, the foot of the point on the wall's path,
/// the segment's direction and the distances along it, in drawing units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallHit {
    pub wall: crate::Handle,
    pub segment: usize,
    /// The foot of the point on the path.
    pub foot: Vec2,
    /// The segment's direction, radians.
    pub angle: f64,
    /// From the segment's start to the foot, and the segment's length.
    pub along: f64,
    pub length: f64,
    /// How far the wall's faces are from its path, mm, to the left (positive) and to the right.
    pub left_mm: f64,
    pub right_mm: f64,
    /// How far the point is from the path.
    pub off: f64,
    /// Where the face of the wall the segment's start meets is, along the segment from its start
    /// (0 when it meets none), and where the face at its end is (the length when it meets none):
    /// distances to an opening are taken from these.
    pub start_face: f64,
    pub end_face: f64,
    /// The arc the hit is on, when the wall's segment is an arc: then `length` and `along` are measured along the arc, `angle` is the tangent
    /// at the foot, and [`WallHit::at`] gives the place and the direction at any distance along it.
    pub arc: Option<HitArc>,
}

/// An arc of a wall seen from the drawing: its circle, where it starts on it and how far it turns (positive counter-clockwise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitArc {
    pub centre: Vec2,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
}

impl HitArc {
    /// The arc's length.
    pub fn length(&self) -> f64 {
        self.sweep.abs() * self.radius
    }

    /// The point `s` along the arc from its start, and the direction of the arc there.
    pub fn at(&self, s: f64) -> (Vec2, f64) {
        let turn = if self.sweep < 0.0 { -1.0 } else { 1.0 };
        let ang = self.start + turn * s.clamp(0.0, self.length()) / self.radius;
        (self.centre + Vec2::new(ang.cos(), ang.sin()) * self.radius, ang + turn * std::f64::consts::FRAC_PI_2)
    }

    /// The arc through `a`, `m` and `b` (the middle point `m` on it); `None` when the three points are on a line.
    fn through(a: Vec2, m: Vec2, b: Vec2) -> Option<HitArc> {
        let (u, v) = (m - a, b - a);
        let d = 2.0 * u.cross(v);
        if d.abs() < 1e-12 * v.dot(v).max(1e-300) {
            return None;
        }
        let (uu, vv) = (u.dot(u), v.dot(v));
        let centre = a + Vec2::new((v.y * uu - u.y * vv) / d, (u.x * vv - v.x * uu) / d);
        let radius = centre.dist(a);
        let turn = if (m - a).cross(b - m) < 0.0 { -1.0 } else { 1.0 };
        let start = (a - centre).angle();
        // The turn from `a` to `b` on the side of `m`, a half circle at most.
        let mut sweep = ((b - centre).angle() - start).rem_euclid(std::f64::consts::TAU);
        if turn < 0.0 {
            sweep -= std::f64::consts::TAU;
        }
        if sweep.abs() > std::f64::consts::PI + 1e-9 {
            sweep += if sweep > 0.0 { -1.0 } else { 1.0 } * std::f64::consts::TAU;
        }
        (radius.is_finite() && radius > 0.0 && sweep.is_finite()).then_some(HitArc { centre, radius, start, sweep })
    }

    /// Where `at` falls on the arc: the distance along it (kept between its two ends) and how far `at` is from the circle.
    fn locate(&self, at: Vec2) -> (f64, f64) {
        let turn = if self.sweep < 0.0 { -1.0 } else { 1.0 };
        let mut d = (((at - self.centre).angle() - self.start) * turn).rem_euclid(std::f64::consts::TAU);
        let span = self.sweep.abs();
        if d > span {
            d = if d - span < std::f64::consts::TAU - d { span } else { 0.0 };
        }
        (d * self.radius, ((at - self.centre).len() - self.radius).abs())
    }
}

impl WallHit {
    /// The place and the direction (radians) of the point `along` from the start of the segment or of the arc: what an opening placed there
    /// takes.
    pub fn at(&self, along: f64) -> (Vec2, f64) {
        match self.arc {
            Some(a) => a.at(along),
            None => {
                let d = Vec2::from_angle(self.angle);
                (self.foot - d * self.along + d * along, self.angle)
            }
        }
    }

    /// The part of the segment an opening may take: from the face at the start (never before the
    /// segment's start) to the face at the end (never past its end).
    pub fn room(&self) -> (f64, f64) {
        (self.start_face.max(0.0), self.end_face.min(self.length))
    }
}

impl crate::Drawing {
    /// The wall of model space nearest to `at` within `reach` drawing units of its path and no
    /// farther than its thickness, with where `at` falls on it; `None` when no wall is that near.
    ///
    /// Walls of every level are looked at, those of the current level winning when two are as near.
    pub fn wall_under(&self, at: Vec2, reach: f64) -> Option<WallHit> {
        self.wall_under_in(at, reach, None)
    }

    /// As [`Self::wall_under`], among the walls of one level only: `level` is the level's name, `Some(None)` no level.
    pub fn wall_under_on(&self, at: Vec2, reach: f64, level: Option<&str>) -> Option<WallHit> {
        self.wall_under_in(at, reach, Some(level))
    }

    fn wall_under_in(&self, at: Vec2, reach: f64, only: Option<Option<&str>>) -> Option<WallHit> {
        let mut best: Option<WallHit> = None;
        // Whether the best is on the current level, and how far past its end the point is.
        let (mut best_current, mut best_past) = (false, 0.0);
        let current = Some(self.level_view.current.as_str()).filter(|c| !c.is_empty());
        for e in self.model.iter() {
            let (EntityKind::Insert(i), Some(w)) = (&e.kind, crate::wall_of(e)) else { continue };
            let level = crate::level_of(e);
            if only.is_some_and(|o| !crate::same_level(o, level.as_deref())) {
                continue;
            }
            let is_current = current.is_some() && crate::same_level(current, level.as_deref());
            let place = crate::Placement {
                insert: Vec2::new(i.insert.x, i.insert.y),
                rotation: i.rotation,
                scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
            };
            let bounds = w.boundaries();
            let to_mm = |v: f64| v / w.units.to_units(1.0);
            let (Some(left), Some(right)) = (bounds.first().copied().map(to_mm), bounds.last().copied().map(to_mm)) else { continue };
            let wide = bounds.iter().fold(0.0_f64, |m, b| m.max(b.abs())).max(reach);
            let path = w.centreline();
            let n = path.len();
            let segs = if w.closed { n } else { n.saturating_sub(1) };
            for k in 0..segs {
                let (Some(&p0), Some(&p1)) = (path.get(k), path.get((k + 1) % n)) else { continue };
                let (a, b) = (place.to_world(p0), place.to_world(p1));
                let length = a.dist(b);
                if length <= 1e-9 {
                    continue;
                }
                let d = (b - a) / length;
                let (t, off) = ((at - a).dot(d), (at - a).cross(d).abs());
                if off > wide || t < -wide || t > length + wide {
                    continue;
                }
                let past = (-t).max(t - length).max(0.0);
                let t = t.clamp(0.0, length);
                // On one line, the current level's wall, then the piece the point is in rather than one that stops before it. Pieces drawn one
                // after the other are never on one line to the last digit: half a millimetre is.
                let same = w.units.to_units(0.5);
                let ahead = (is_current && !best_current) || (is_current == best_current && past < best_past - 1e-9);
                if best.as_ref().is_none_or(|x| off < x.off - same || (off <= x.off + same && ahead)) {
                    (best_current, best_past) = (is_current, past);
                    best = Some(WallHit {
                        wall: e.handle,
                        segment: k,
                        foot: a + d * t,
                        angle: d.angle(),
                        along: t,
                        length,
                        left_mm: left,
                        right_mm: right,
                        off,
                        start_face: 0.0,
                        end_face: length,
                        arc: None,
                    });
                }
            }
        }
        // On an arc, the opening goes along the arc, not along the short facet the point happens to be nearest to.
        let best = best.map(|h| self.on_arc(h, at).unwrap_or(h));
        best.map(|h| self.with_faces(h))
    }

    /// `hit` measured along its arc, when the segment it is on is one: the arc's length and the distance along it, the tangent at the foot.
    fn on_arc(&self, hit: WallHit, at: Vec2) -> Option<WallHit> {
        let (arc, span) = self.arc_of_facet(hit.wall, hit.segment)?;
        let (along, off) = arc.locate(at);
        let (foot, angle) = arc.at(along);
        Some(WallHit { segment: span.first, foot, angle, along, length: arc.length(), off, arc: Some(arc), ..hit })
    }

    /// The arc, in the drawing, that facet `facet` of wall `wall` belongs to, with its span in the wall's facets.
    fn arc_of_facet(&self, wall: crate::Handle, facet: usize) -> Option<(HitArc, crate::ArcSpan)> {
        let e = self.entity(wall)?;
        let (EntityKind::Insert(i), Some(w)) = (&e.kind, crate::wall_of(e)) else { return None };
        let span = w.arc_span_of(facet)?;
        let place = crate::Placement {
            insert: Vec2::new(i.insert.x, i.insert.y),
            rotation: i.rotation,
            scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
        };
        let n = w.path.len();
        let (a, b) = (*w.path.get(span.segment)?, *w.path.get((span.segment + 1) % n)?);
        let bulge = w.bulges.get(span.segment).copied().unwrap_or(0.0);
        let chord = a.dist(b);
        if chord <= 0.0 {
            return None;
        }
        // The middle of the arc, on the right of the chord for a positive bulge.
        let m = (a + b) / 2.0 - (b - a).perp() * (bulge / 2.0);
        let arc = HitArc::through(place.to_world(a), place.to_world(m), place.to_world(b))?;
        Some((arc, span))
    }

    /// Segment `segment` of wall `wall` as a [`WallHit`] at its start: the base for placing an
    /// opening by a distance along it.
    pub fn wall_segment(&self, wall: crate::Handle, segment: usize) -> Option<WallHit> {
        let e = self.entity(wall)?;
        let (EntityKind::Insert(i), Some(w)) = (&e.kind, crate::wall_of(e)) else { return None };
        let place = crate::Placement {
            insert: Vec2::new(i.insert.x, i.insert.y),
            rotation: i.rotation,
            scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
        };
        let bounds = w.boundaries();
        let to_mm = |v: f64| v / w.units.to_units(1.0);
        let (left, right) = (bounds.first().copied().map(to_mm)?, bounds.last().copied().map(to_mm)?);
        let path = w.centreline();
        let n = path.len();
        if segment >= if w.closed { n } else { n.saturating_sub(1) } {
            return None;
        }
        let (a, b) = (place.to_world(*path.get(segment)?), place.to_world(*path.get((segment + 1) % n)?));
        let length = a.dist(b);
        let hit = (length > 1e-9).then(|| WallHit {
            wall,
            segment,
            foot: a,
            angle: (b - a).angle(),
            along: 0.0,
            length,
            left_mm: left,
            right_mm: right,
            off: 0.0,
            start_face: 0.0,
            end_face: length,
            arc: None,
        })?;
        // An arc segment is one segment, measured along the arc, whichever of its facets was asked for.
        let hit = match self.arc_of_facet(wall, segment) {
            Some((arc, span)) => {
                let (foot, angle) = arc.at(0.0);
                WallHit { segment: span.first, foot, angle, length: arc.length(), end_face: arc.length(), arc: Some(arc), ..hit }
            }
            None => hit,
        };
        Some(self.with_faces(hit))
    }

    /// `hit` with the faces of the walls its segment's ends meet: only the first and the last segment
    /// of an open wall have ends that meet a wall.
    fn with_faces(&self, mut hit: WallHit) -> WallHit {
        let Some(w) = self.entity(hit.wall).and_then(|e| crate::wall_of(e)) else { return hit };
        let segments = w.centreline().len().saturating_sub(1);
        // The facets the hit covers: one, or the whole arc.
        let (first, end) = match w.arc_span_of(hit.segment) {
            Some(span) => (span.first, span.end),
            None => (hit.segment, hit.segment + 1),
        };
        if w.closed || (first != 0 && end != segments) {
            return hit;
        }
        let (start, finish) = self.wall_end_faces(hit.wall);
        if first == 0 {
            hit.start_face = start.unwrap_or(0.0);
        }
        if end == segments {
            hit.end_face = hit.length - finish.unwrap_or(0.0);
        }
        hit
    }

    /// Where opening `h` lies in its wall, when it is in one.
    pub fn opening_host(&self, h: crate::Handle) -> Option<(OpeningParams, WallHit)> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = opening_of(e)?;
        let hit = self.wall_under_on(Vec2::new(i.insert.x, i.insert.y), 1e-6, crate::level_of(e).as_deref())?;
        Some((p, hit))
    }

    /// Where opening `h` goes when it is dragged to `to`, kept in a wall: on the wall under `to` (within 500 mm of its path), or else along
    /// its own wall at the place nearest `to`; always whole within the part of the wall it may take. Its centre and its direction (that
    /// of the wall there); `None` when it is in no wall and none is under `to`, or it fits in neither.
    pub fn opening_slid(&self, h: crate::Handle, to: Vec2) -> Option<(Vec2, f64)> {
        let e = self.entity(h)?;
        let p = opening_of(e)?;
        if !to.is_finite() {
            return None;
        }
        let under = self.wall_under(to, 500.0 / p.units.mm_per_unit);
        // Along its own wall: the foot of `to` on the segment (on an arc, along its tangent where the opening is).
        // ponytail: on an arc wall the slide follows the tangent at the opening, not the arc itself; exact enough for short drags.
        let own = self.opening_host(h).map(|(_, host)| {
            let dir = Vec2::from_angle(host.angle);
            let along = host.along + (to - host.foot).dot(dir);
            WallHit { along, foot: host.foot + dir * (along - host.along), ..host }
        });
        let half = p.width() / 2.0;
        [under, own].into_iter().flatten().find_map(|hit| {
            let (lo, hi) = hit.room();
            (hi - lo >= 2.0 * half).then(|| hit.at(hit.along.clamp(lo + half, hi - half)))
        })
    }

    /// Moves opening `h` to where [`Self::opening_slid`] puts it for `to`. `Ok(false)` when it stays where it is.
    pub fn slide_opening(&mut self, h: crate::Handle, to: Vec2) -> Result<bool> {
        let Some((at, angle)) = self.opening_slid(h, to) else { return Ok(false) };
        self.modify_entity(h, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.insert = v3(at);
                i.rotation = angle;
            }
        })?;
        Ok(true)
    }

    /// Adds opening `p` with its centre at `at`, on a wall's path, turned `rotation` radians along it.
    pub fn add_opening(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: &OpeningParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("An opening needs a usable position and angle."));
        }
        let mut pieces = p.generate()?;
        pieces.extend(p.fire_label(rotation));
        common.xdata = xdata::replace(OPENING_APP, &common.xdata, p.to_xdata()?);
        common.layer = if p.kind == OpeningKind::Window { WINDOW_LAYER } else { DOOR_LAYER }.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(DOOR_LAYER);
        self.ensure_layer(WINDOW_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives opening `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_opening(&mut self, h: crate::Handle, p: &OpeningParams) -> Result<()> {
        let mut pieces = p.generate()?;
        let e = self.entity(h).ok_or(DocError::NoEntity(h))?;
        let rotation = if let EntityKind::Insert(i) = &e.kind { i.rotation } else { 0.0 };
        pieces.extend(p.fire_label(rotation));
        let old = e.common.xdata.clone();
        let tags = xdata::replace(OPENING_APP, &old, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        let layer = if p.kind == OpeningKind::Window { WINDOW_LAYER } else { DOOR_LAYER };
        self.modify_entity(h, |e| e.common.layer = layer.into())?;
        Ok(())
    }
}

mod doors;
mod ifc;
mod joinery;
mod drawn;
mod recognize;
mod shutter;
mod sill;
pub use ifc::door_of_ifc_operation;
pub use shutter::ShutterKind;
pub use sill::{SILL_OUT_MM, SILL_OVER_MM, SillKind, WindowFinish};
pub use drawn::{DrawnSwing, SWING_DEG, straight_sides};
pub use recognize::{BlockBox, DOOR_WORDS, OLD_OPENING_LAYER, OpeningCandidate, WINDOW_WORDS};

#[cfg(test)]
mod tests;
