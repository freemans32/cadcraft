//! What a window or a door says of itself to the losses: the frame, the glass, the kind of door and the U its maker gives. What it does not say is the
//! general choice of the heating load ([`HeatLoadSettings`]).

use serde::{Deserialize, Serialize};

use super::{DoorKind, Frame, Glazing, HeatLoadSettings, UsedCoefficients, ValueSource, solid_door_u};
use crate::{OpeningKind, OpeningParams};

/// The U a maker can give a window or a door, W/(m².K).
pub const OPENING_U: std::ops::RangeInclusive<f64> = 0.1..=10.0;

impl Frame {
    /// What it is made of, in English, as the files for other programs say it.
    pub fn material(self) -> &'static str {
        match self {
            Frame::MetalBreak => "Metal with thermal break",
            Frame::Metal => "Metal without thermal break",
            Frame::Pvc => "PVC",
            Frame::Wood => "Wood",
            Frame::WoodMetal => "Wood and metal",
        }
    }

    /// The frame a material name of another program says, in English or in French. « Aluminium » alone does not say whether it has a thermal
    /// break: `None`.
    pub fn of_material(name: &str) -> Option<Frame> {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        let metal = has(&["metal", "métal", "alu"]);
        if has(&["pvc", "vinyl"]) {
            Some(Frame::Pvc)
        } else if has(&["wood", "bois", "timber"]) {
            Some(if metal { Frame::WoodMetal } else { Frame::Wood })
        } else if !metal {
            None
        } else if has(&["without", "sans", "non-thermal"]) {
            Some(Frame::Metal)
        } else {
            has(&["thermal break", "thermally broken", "rupture", "rpt"]).then_some(Frame::MetalBreak)
        }
    }
}

impl Glazing {
    pub fn describe(self) -> &'static str {
        match self {
            Glazing::Single => "Single",
            Glazing::DoubleOld => "Double 4/6/4, air",
            Glazing::DoubleLowE => "Double 4/16/4, air, low emissivity",
            Glazing::DoubleArgon => "Double 4/16/4, argon, low emissivity",
            Glazing::TripleArgon => "Triple, argon, low emissivity",
        }
    }
}

impl DoorKind {
    pub fn describe(self) -> &'static str {
        match self {
            DoorKind::Glazed => "Glazed (as the windows)",
            DoorKind::Insulated => "Insulated",
            DoorKind::Wood => "Solid wood or PVC",
            DoorKind::Metal => "Solid metal",
        }
    }
}

/// The thermal choices of one opening; `None`: as the heating load has it for all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningThermal {
    /// The frame of a window, or of a glazed door.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glazing: Option<Glazing>,
    /// What a door is; a window has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<DoorKind>,
    /// The Uw or Ud of the maker, W/(m².K): before all the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub u: Option<f64>,
}

impl OpeningThermal {
    pub fn is_empty(&self) -> bool {
        *self == OpeningThermal::default()
    }
}

/// How an opening loses heat and lets the sun in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningHeat {
    pub u: f64,
    /// Where the U comes from when the opening gives it by itself; `None`: the general choice.
    pub own: Option<ValueSource>,
    /// Whether the sun goes through it, and the glass when it is not that of the general choice.
    pub glazed: bool,
    pub glazing: Option<Glazing>,
}

/// Openings that gave their own U to the losses, and their area in the rooms counted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningUse {
    /// `None` for a window.
    pub door: Option<DoorKind>,
    /// The frame and the glass its U was taken for; `None` when the U was typed, or for a solid door.
    pub frame: Option<Frame>,
    pub glazing: Option<Glazing>,
    pub u: f64,
    pub source: ValueSource,
    pub area_m2: f64,
}

impl HeatLoadSettings {
    /// The U of `o` and whether the sun goes through it: the U typed on it, else that of its own frame, glass or kind of door, else the general
    /// choice `c` of these settings.
    pub fn opening_heat(&self, c: &UsedCoefficients, o: &OpeningParams) -> OpeningHeat {
        let t = &o.thermal;
        let is_door = o.is_door();
        let kind = t.door.unwrap_or(self.door);
        let glazed = !is_door || kind == DoorKind::Glazed;
        let own_glass = glazed && (t.frame.is_some() || t.glazing.is_some());
        let (u, own) = if let Some(u) = t.u {
            (u, Some(ValueSource::Typed))
        } else if own_glass {
            let (u, from) = self.window_u_of(t.glazing.unwrap_or_else(|| self.glazing()), t.frame.unwrap_or(self.frame));
            (u, Some(from))
        } else if !is_door {
            (c.window.value, None)
        } else {
            match t.door {
                None => (c.door.value, None),
                Some(DoorKind::Glazed) => (c.window.value, Some(c.window.source)),
                Some(k) => (solid_door_u(k), Some(ValueSource::Table)),
            }
        };
        OpeningHeat { u, own, glazed, glazing: t.glazing.filter(|_| glazed) }
    }

    /// Adds `m2` of `o`, which loses as `heat` says, to `uses` when it has values of its own.
    pub(super) fn add_opening_use(&self, uses: &mut Vec<OpeningUse>, o: &OpeningParams, heat: &OpeningHeat, m2: f64) {
        let Some(source) = heat.own else { return };
        let by_glass = heat.glazed && source != ValueSource::Typed;
        let new = OpeningUse {
            door: o.is_door().then(|| o.thermal.door.unwrap_or(self.door)),
            frame: by_glass.then(|| o.thermal.frame.unwrap_or(self.frame)),
            glazing: by_glass.then(|| o.thermal.glazing.unwrap_or_else(|| self.glazing())),
            u: heat.u,
            source,
            area_m2: m2,
        };
        match uses.iter_mut().find(|x| OpeningUse { area_m2: m2, ..(*x).clone() } == new) {
            Some(x) => x.area_m2 += m2,
            None => uses.push(new),
        }
    }
}

impl OpeningParams {
    /// Why its thermal choices can't be kept, if they can't.
    pub(crate) fn thermal_error(&self) -> Option<&'static str> {
        let t = &self.thermal;
        if t.u.is_some_and(|u| !OPENING_U.contains(&u)) {
            Some("The U of a window or a door is 0.1 to 10 W/(m².K).")
        } else if self.kind == OpeningKind::Bay && !t.is_empty() {
            Some("A bay is a hole: it has no frame, no glass and no U.")
        } else if t.door.is_some() && !self.is_door() {
            Some("Only a door has a kind of door.")
        } else {
            None
        }
    }
}
