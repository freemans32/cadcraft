//! The heating load of each heated room: what it loses through its envelope and by its air on the coldest day of reference, from its outline,
//! the walls and openings drawn around it, its height under the ceiling and its fresh air; or, by the express method, from its volume alone.
//!
//! The U of the walls, floors and roofs are the default values of the French energy performance diagnosis by period of construction (or
//! insulation), climatic zone and heating type: method 3CL-DPE 2021, annex 1 of the order of 31 March 2021 (Journal officiel of 14 October
//! 2021), § 3.2.1 (Umur_tab), § 3.2.2 (Upb_tab) and § 3.2.3 (Uph_tab). Those of the windows come from its § 3.3.1 (Ug of the glazing) and
//! § 3.3.2 (Uw of a hinged window by frame), those of the doors from its § 3.3.4. The losses are then those of the method of NF EN 12831-1:
//! Σ A·U·b·ΔT through the envelope, thermal bridges as an increase of U, and 0.34·q·ΔT by the air.
//! Every value can be given by hand instead.

use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use serde::{Deserialize, Serialize};

use super::ground_floor::{FloorOver, floor_ue};
use super::{SpaceParams, invalid, space_of};
use crate::{EntityKind, Handle, OpeningKind, Result};

mod gbxml;
mod opening_heat;
mod parts;
mod slab_cover;
pub use gbxml::EnergyModel;
pub use opening_heat::{OPENING_U, OpeningHeat, OpeningThermal, OpeningUse};
pub use parts::{BareZone, LossKind, LossSource, LossPart, PeriodUse};
pub use slab_cover::SlabUse;
pub(crate) use slab_cover::Slabs;

/// A climatic zone of the French regulations (winter): the U of the DPE's tables depend on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClimateZone {
    #[default]
    H1,
    H2,
    H3,
}

impl ClimateZone {
    pub const ALL: [ClimateZone; 3] = [ClimateZone::H1, ClimateZone::H2, ClimateZone::H3];

    pub fn name(self) -> &'static str {
        match self {
            ClimateZone::H1 => "H1",
            ClimateZone::H2 => "H2",
            ClimateZone::H3 => "H3",
        }
    }

    pub fn parse(t: &str) -> Option<ClimateZone> {
        ClimateZone::ALL.into_iter().find(|z| z.name().eq_ignore_ascii_case(t.trim()))
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// When the building was built (or last insulated), in the periods of the DPE's tables.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildPeriod {
    /// 1974 or before, or not known: not insulated.
    #[default]
    Before1975,
    From1975,
    From1978,
    From1983,
    From1989,
    From2001,
    From2006,
    From2013,
}

impl BuildPeriod {
    pub const ALL: [BuildPeriod; 8] = [
        BuildPeriod::Before1975,
        BuildPeriod::From1975,
        BuildPeriod::From1978,
        BuildPeriod::From1983,
        BuildPeriod::From1989,
        BuildPeriod::From2001,
        BuildPeriod::From2006,
        BuildPeriod::From2013,
    ];

    /// The years, as the DPE's tables write them.
    pub fn name(self) -> &'static str {
        match self {
            BuildPeriod::Before1975 => "1974 or before",
            BuildPeriod::From1975 => "1975-1977",
            BuildPeriod::From1978 => "1978-1982",
            BuildPeriod::From1983 => "1983-1988",
            BuildPeriod::From1989 => "1989-2000",
            BuildPeriod::From2001 => "2001-2005",
            BuildPeriod::From2006 => "2006-2012",
            BuildPeriod::From2013 => "2013 or after",
        }
    }

    /// The period a year falls in.
    pub fn of_year(year: i32) -> BuildPeriod {
        match year {
            ..=1974 => BuildPeriod::Before1975,
            1975..=1977 => BuildPeriod::From1975,
            1978..=1982 => BuildPeriod::From1978,
            1983..=1988 => BuildPeriod::From1983,
            1989..=2000 => BuildPeriod::From1989,
            2001..=2005 => BuildPeriod::From2001,
            2006..=2012 => BuildPeriod::From2006,
            _ => BuildPeriod::From2013,
        }
    }

    /// A period from its name, a year (« 1995 ») or the name of its enum (« from1989 »).
    pub fn parse(t: &str) -> Option<BuildPeriod> {
        let t = t.trim();
        if let Ok(y) = t.parse::<i32>() {
            return Some(BuildPeriod::of_year(y));
        }
        BuildPeriod::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(t) || p.key().eq_ignore_ascii_case(t))
    }

    pub fn key(self) -> &'static str {
        match self {
            BuildPeriod::Before1975 => "before1975",
            BuildPeriod::From1975 => "from1975",
            BuildPeriod::From1978 => "from1978",
            BuildPeriod::From1983 => "from1983",
            BuildPeriod::From1989 => "from1989",
            BuildPeriod::From2001 => "from2001",
            BuildPeriod::From2006 => "from2006",
            BuildPeriod::From2013 => "from2013",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// How the losses are found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeatMethod {
    /// Wall by wall: the walls and openings drawn, the U of the period.
    #[default]
    Envelope,
    /// G × volume × ΔT: an estimate of the whole building before the walls are known.
    Express,
    /// Wall by wall, the thermal bridges junction by junction (ψ × length, by where the insulation is) and the windows' Uw worked out
    /// from their glass, frame and spacer (NF EN ISO 10077-1).
    Detailed,
}

/// What heats the rooms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EmitterKind {
    /// Water radiators.
    #[default]
    Radiators,
    /// A heated floor.
    Underfloor,
    /// The air units proposed with the cooling load.
    Units,
    /// An electric radiator on the wall.
    Electric,
}

impl EmitterKind {
    pub const ALL: [EmitterKind; 4] = [EmitterKind::Radiators, EmitterKind::Underfloor, EmitterKind::Units, EmitterKind::Electric];

    pub fn label(self) -> &'static str {
        match self {
            EmitterKind::Radiators => "Radiators",
            EmitterKind::Underfloor => "Underfloor heating",
            EmitterKind::Units => "Air units",
            EmitterKind::Electric => "Electric radiator",
        }
    }
}

/// The emitters and the water they are fed with.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Emitters {
    pub kind: EmitterKind,
    /// The water's flow and return temperatures, °C (45/40 for a heat pump, 70/60 or more for a boiler).
    pub flow_c: f64,
    pub return_c: f64,
}

impl Default for Emitters {
    fn default() -> Self {
        Emitters { kind: EmitterKind::Radiators, flow_c: 45.0, return_c: 40.0 }
    }
}

/// What a room's emitters must give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmitterNeed {
    /// Radiators: the power to buy, as catalogues give it (ΔT 50 K, 75/65 °C in a room at 20 °C), W.
    pub radiators_dt50_w: Option<f64>,
    /// A heated floor: what each m² gives (85 % of the floor covered), W/m², and the floor's surface temperature for it, °C.
    pub floor_w_m2: Option<f64>,
    pub floor_surface_c: Option<f64>,
    /// An electric radiator: the power it needs, W.
    #[serde(default)]
    pub electric_w: Option<f64>,
    /// Whether the emitters can give the load: water warmer than the room, a floor no warmer than 29 °C.
    pub enough: bool,
}

/// The highest surface temperature of a heated floor where people stay (NF EN 1264), °C.
pub const FLOOR_SURFACE_MAX_C: f64 = 29.0;

/// What emitters `e` must give for a room losing `load_w` W, of `area_m2` m², kept at `inside_c` °C. A radiator gives its catalogue
/// power × (ΔT / 50)^1.3, ΔT the water's mean temperature over the room's (NF EN 442); a heated floor 8.92 × (surface − room)^1.1 W/m²
/// (NF EN 1264).
pub fn emitter_need(e: &Emitters, load_w: f64, area_m2: f64, inside_c: f64) -> EmitterNeed {
    match e.kind {
        EmitterKind::Radiators => {
            let dt = (e.flow_c + e.return_c) / 2.0 - inside_c;
            if dt <= 0.0 {
                return EmitterNeed::default();
            }
            EmitterNeed { radiators_dt50_w: Some(load_w / (dt / 50.0).powf(1.3)), enough: true, ..EmitterNeed::default() }
        }
        EmitterKind::Underfloor => {
            let q = if area_m2 > 0.0 { load_w / (0.85 * area_m2) } else { f64::INFINITY };
            let surface = inside_c + (q.max(0.0) / 8.92).powf(1.0 / 1.1);
            EmitterNeed { floor_w_m2: Some(q), floor_surface_c: Some(surface), enough: surface <= FLOOR_SURFACE_MAX_C, ..EmitterNeed::default() }
        }
        EmitterKind::Units => EmitterNeed { enough: true, ..EmitterNeed::default() },
        EmitterKind::Electric => EmitterNeed { electric_w: Some(load_w), enough: true, ..EmitterNeed::default() },
    }
}

/// The heating load of a dwelling: its rooms added up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DwellingHeat {
    pub name: String,
    pub rooms: usize,
    pub area_m2: f64,
    pub total_w: f64,
}

/// Where the walls' insulation is: it sets the thermal bridges of the detailed method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Insulation {
    /// None (an old wall).
    None,
    /// Inside the wall (lining, the usual French case).
    #[default]
    Inside,
    /// Outside (ITE): the floors and partitions no longer cut it.
    Outside,
}

impl Insulation {
    pub const ALL: [Insulation; 3] = [Insulation::None, Insulation::Inside, Insulation::Outside];

    /// ψ of the junctions, W/(m.K), usual values to check against the project's (Th-U, fascicule 5, orders of magnitude): the low floor,
    /// an intermediate floor, the roof, a partition meeting the outer wall, a window or door's edge.
    pub fn psi(self) -> Psi {
        match self {
            Insulation::None => Psi { low_floor: 0.40, floor: 0.50, roof: 0.40, partition: 0.30, opening: 0.10 },
            Insulation::Inside => Psi { low_floor: 0.60, floor: 0.90, roof: 0.60, partition: 0.70, opening: 0.10 },
            Insulation::Outside => Psi { low_floor: 0.45, floor: 0.10, roof: 0.30, partition: 0.10, opening: 0.35 },
        }
    }
}

/// The ψ of the junctions of [`Insulation::psi`], W/(m.K).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Psi {
    pub low_floor: f64,
    pub floor: f64,
    pub roof: f64,
    pub partition: f64,
    pub opening: f64,
}

/// The share of a window that is frame, and the length of glass edge per m² of window, of a usual 1.20 × 1.35 m window with a 100 mm
/// frame: estimates for the Uw worked out.
const FRAME_SHARE: f64 = 0.29;
const GLASS_EDGE_M_PER_M2: f64 = 2.65;

/// The Uw of a window, W/(m².K), worked out (NF EN ISO 10077-1): Ug over the glass, Uf over the frame (usual values: metal with a
/// thermal break 3.0, metal 5.9, PVC 1.4) and the spacer's ψg (0.08 in metal, 0.06 in PVC; none for single glazing) along the glass edge.
/// `None` for a wooden frame: no public source read gives its Uf, so the table's Uw is kept.
pub fn uw_worked_out(glazing: Glazing, frame: Frame) -> Option<f64> {
    let uf = match frame {
        Frame::Wood | Frame::WoodMetal => return None,
        Frame::MetalBreak => 3.0,
        Frame::Metal => 5.9,
        Frame::Pvc => 1.4,
    };
    let psi_g = match (glazing, frame) {
        (Glazing::Single, _) => 0.0,
        (_, Frame::Pvc) => 0.06,
        _ => 0.08,
    };
    Some((1.0 - FRAME_SHARE) * glazing.ug() + FRAME_SHARE * uf + psi_g * GLASS_EDGE_M_PER_M2)
}

/// What is above the rooms of the drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeatRoof {
    /// Another heated level: nothing is lost upwards.
    #[default]
    None,
    /// A ceiling under unheated roof space (combles).
    Attic,
    /// A flat roof (terrasse), or a room above that is not heated or not a dwelling.
    Flat,
}

/// The glazing of the windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Glazing {
    Single,
    /// Double glazing 4/6/4, air, not treated.
    DoubleOld,
    /// Double glazing 4/16/4, air, low emissivity.
    DoubleLowE,
    /// Double glazing 4/16/4, argon, low emissivity.
    DoubleArgon,
    /// Triple glazing, 16 mm, argon, low emissivity.
    TripleArgon,
}

impl Glazing {
    pub const ALL: [Glazing; 5] = [Glazing::Single, Glazing::DoubleOld, Glazing::DoubleLowE, Glazing::DoubleArgon, Glazing::TripleArgon];

    /// Its Ug, W/(m².K) (3CL-DPE 2021, § 3.3.1, vertical glazing).
    pub fn ug(self) -> f64 {
        match self {
            Glazing::Single => 5.8,
            Glazing::DoubleOld => 3.3,
            Glazing::DoubleLowE => 1.4,
            Glazing::DoubleArgon => 1.1,
            Glazing::TripleArgon => 0.7,
        }
    }

    /// The glazing usually put in at a period: single glazing before 1978, untreated double glazing to 2000, low emissivity after, filled
    /// with argon from 2006 (as 3CL-DPE 2021, § 3.3.1, takes them by default).
    pub fn of_period(p: BuildPeriod) -> Glazing {
        match p {
            BuildPeriod::Before1975 | BuildPeriod::From1975 => Glazing::Single,
            BuildPeriod::From1978 | BuildPeriod::From1983 | BuildPeriod::From1989 => Glazing::DoubleOld,
            BuildPeriod::From2001 => Glazing::DoubleLowE,
            BuildPeriod::From2006 | BuildPeriod::From2013 => Glazing::DoubleArgon,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Glazing::Single => "single",
            Glazing::DoubleOld => "doubleOld",
            Glazing::DoubleLowE => "doubleLowE",
            Glazing::DoubleArgon => "doubleArgon",
            Glazing::TripleArgon => "tripleArgon",
        }
    }

    pub fn parse(t: &str) -> Option<Glazing> {
        Glazing::ALL.into_iter().find(|g| g.key().eq_ignore_ascii_case(t.trim()))
    }
}

/// The frame of the windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Frame {
    /// Metal with a thermal break.
    #[default]
    MetalBreak,
    /// Metal without a thermal break.
    Metal,
    Pvc,
    Wood,
    /// Wood covered with metal outside: the table gives it the values of wood.
    WoodMetal,
}

impl Frame {
    pub const ALL: [Frame; 5] = [Frame::MetalBreak, Frame::Metal, Frame::Pvc, Frame::Wood, Frame::WoodMetal];

    pub fn key(self) -> &'static str {
        match self {
            Frame::MetalBreak => "metalBreak",
            Frame::Metal => "metal",
            Frame::Pvc => "pvc",
            Frame::Wood => "wood",
            Frame::WoodMetal => "woodMetal",
        }
    }

    pub fn parse(t: &str) -> Option<Frame> {
        Frame::ALL.into_iter().find(|f| f.key().eq_ignore_ascii_case(t.trim()))
    }
}

/// The Uw of a hinged window, W/(m².K): 3CL-DPE 2021, § 3.3.2, the rows of the Ug of each glazing.
pub fn window_u(glazing: Glazing, frame: Frame) -> f64 {
    // Single, 4/6/4, 4/16/4 low-e, 4/16/4 argon, triple argon.
    let row = match frame {
        Frame::MetalBreak => [5.8, 3.7, 2.1, 1.8, 1.5],
        Frame::Metal => [6.4, 4.3, 2.7, 2.4, 2.1],
        Frame::Pvc => [4.9, 3.0, 1.6, 1.4, 1.1],
        // « Les menuiseries mixtes bois métal prendront les caractéristiques du bois ».
        Frame::Wood | Frame::WoodMetal => [5.4, 3.4, 1.8, 1.6, 1.3],
    };
    row[glazing as usize]
}

/// The doors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DoorKind {
    /// Glazed over more than 60 %: counted as a window (3CL-DPE 2021, § 3.3.4).
    #[default]
    Glazed,
    /// Insulated solid door, or a door with a lobby.
    Insulated,
    /// Solid door of wood or PVC.
    Wood,
    /// Solid door of metal.
    Metal,
}

impl DoorKind {
    pub const ALL: [DoorKind; 4] = [DoorKind::Glazed, DoorKind::Insulated, DoorKind::Wood, DoorKind::Metal];

    pub fn key(self) -> &'static str {
        match self {
            DoorKind::Glazed => "glazed",
            DoorKind::Insulated => "insulated",
            DoorKind::Wood => "wood",
            DoorKind::Metal => "metal",
        }
    }

    pub fn parse(t: &str) -> Option<DoorKind> {
        DoorKind::ALL.into_iter().find(|d| d.key().eq_ignore_ascii_case(t.trim()))
    }
}

/// The Ud of a solid door, W/(m².K): 3CL-DPE 2021, § 3.3.4. A glazed one is a window.
fn solid_door_u(kind: DoorKind) -> f64 {
    match kind {
        DoorKind::Insulated => 1.5,
        DoorKind::Glazed | DoorKind::Wood => 3.5,
        DoorKind::Metal => 5.8,
    }
}

/// U of the walls by period (rows) and zone (H1, H2, H3), each with electric resistance heating first and the others then: 3CL-DPE 2021,
/// § 3.2.1, Umur_tab.
const WALL_U: [[f64; 6]; 8] = [
    [2.5, 2.5, 2.5, 2.5, 2.5, 2.5],
    [1.0, 1.0, 1.05, 1.05, 1.11, 1.11],
    [0.8, 1.0, 0.84, 1.05, 0.89, 1.11],
    [0.7, 0.8, 0.74, 0.84, 0.78, 0.89],
    [0.45, 0.5, 0.47, 0.53, 0.5, 0.56],
    [0.4, 0.4, 0.4, 0.4, 0.47, 0.47],
    [0.36, 0.36, 0.36, 0.36, 0.4, 0.4],
    [0.23, 0.23, 0.23, 0.23, 0.25, 0.25],
];

/// U of the low floors, the same way: § 3.2.2, Upb_tab.
const FLOOR_U: [[f64; 6]; 8] = [
    [2.0, 2.0, 2.0, 2.0, 2.0, 2.0],
    [0.9, 0.9, 0.95, 0.95, 1.0, 1.0],
    [0.8, 0.9, 0.84, 0.95, 0.89, 1.0],
    [0.55, 0.8, 0.58, 0.74, 0.78, 0.89],
    [0.55, 0.5, 0.58, 0.63, 0.5, 0.56],
    [0.3, 0.3, 0.3, 0.3, 0.47, 0.47],
    [0.27, 0.27, 0.27, 0.27, 0.4, 0.4],
    [0.23, 0.23, 0.23, 0.23, 0.25, 0.25],
];

/// U of the ceilings under roof space: § 3.2.3, Uph_tab, « Combles ».
const ATTIC_U: [[f64; 6]; 8] = [
    [2.5, 2.5, 2.5, 2.5, 2.5, 2.5],
    [0.5, 0.5, 0.53, 0.53, 0.56, 0.56],
    [0.4, 0.5, 0.42, 0.53, 0.44, 0.56],
    [0.3, 0.3, 0.32, 0.32, 0.33, 0.33],
    [0.25, 0.25, 0.26, 0.26, 0.3, 0.3],
    [0.23, 0.23, 0.23, 0.23, 0.3, 0.3],
    [0.2, 0.2, 0.2, 0.2, 0.25, 0.25],
    [0.14, 0.14, 0.14, 0.14, 0.14, 0.14],
];

/// U of the flat roofs: § 3.2.3, Uph_tab, « Terrasse ».
const FLAT_U: [[f64; 6]; 8] = [
    [2.5, 2.5, 2.5, 2.5, 2.5, 2.5],
    [0.75, 0.75, 0.79, 0.79, 0.83, 0.83],
    [0.7, 0.75, 0.74, 0.79, 0.78, 0.83],
    [0.4, 0.55, 0.42, 0.58, 0.44, 0.61],
    [0.35, 0.4, 0.37, 0.42, 0.39, 0.44],
    [0.3, 0.3, 0.3, 0.3, 0.3, 0.3],
    [0.27, 0.27, 0.27, 0.27, 0.27, 0.27],
    [0.14, 0.14, 0.14, 0.14, 0.14, 0.14],
];

/// The increase of U for the thermal bridges, W/(m².K), by period: an estimate (the DPE counts them junction by junction), to give by hand
/// when known.
const BRIDGES_U: [f64; 8] = [0.15, 0.15, 0.15, 0.10, 0.10, 0.10, 0.08, 0.05];

/// The loss coefficient G of the express method, W/(m³.K), by period: an estimate of the whole building, to give by hand when known.
const EXPRESS_G: [f64; 8] = [1.6, 1.2, 1.2, 1.0, 0.85, 0.75, 0.65, 0.45];

/// The heat of air: 0.34 Wh/(m³.K) (1.2 kg/m³ × 1005 J/(kg.K) / 3600).
pub const AIR_HEAT: f64 = 0.34;

/// The outdoor temperature of reference until the user gives that of the site, °C.
const SUPPOSED_OUTDOOR_C: f64 = -7.0;

/// The U of an inner wall nothing is known of, between two heated rooms, W/(m².K): that of a wall without insulation.
const INNER_U: f64 = 2.5;

/// What the heating load of a drawing is worked out with: kept in the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HeatLoadSettings {
    pub method: HeatMethod,
    pub zone: ClimateZone,
    pub period: BuildPeriod,
    /// Whether the building is heated by electric resistances (the DPE's tables ask more of the insulation then).
    pub joule: bool,
    /// The outdoor temperature of reference, °C (base temperature of the department at the site's altitude).
    pub outdoor_c: f64,
    /// Whether the user gave it: until then the result says it is supposed ([`HeatLoadSettings::outdoor_supposed`]).
    pub outdoor_chosen: bool,
    /// The site's department (`"33"`), picked on the map: it gives the zone, and with the user's table the outdoor temperature.
    pub department: Option<String>,
    /// The site's altitude, m: with the department, the band of the user's table of base temperatures.
    pub altitude_m: f64,
    pub roof: HeatRoof,
    /// Whether the rooms stand on a floor that loses (over a crawl space, an unheated basement, the ground or the outside).
    pub ground_floor: bool,
    /// What that floor stands over.
    pub floor_over: FloorOver,
    /// Whether the user said what is above the rooms, and below them: until then a roof or a floor that loses is not counted, and the
    /// result says so ([`HeatLoadSettings::not_counted`]).
    pub roof_chosen: bool,
    pub floor_chosen: bool,
    /// The glazing; `None`: that of the period ([`Glazing::of_period`]).
    pub glazing: Option<Glazing>,
    pub frame: Frame,
    pub door: DoorKind,
    /// The outdoor air that leaks in, volumes an hour: the room loses the more of it and of its ventilation.
    pub infiltration_ach: f64,
    /// Whether the air leaking in is that of the period of the building, nothing having been typed. Not said in a drawing of before this
    /// choice existed: it keeps its figure.
    #[serde(default)]
    pub infiltration_by_period: bool,
    /// The heat recovered from the extracted air by a double-flow unit, 0 to 1: the value typed ([`crate::Drawing::recovery_used`] says the one counted).
    pub recovery: f64,
    /// Whether the user typed it, 0 included: until then it is that of the drawing's double-flow unit.
    pub recovery_chosen: bool,
    /// The name of the unit whose recovery is taken, chosen among several.
    pub recovery_unit: Option<String>,
    /// With heat recovery, whether the air that leaks in is added to the fresh air, the unit bringing in as much as it takes out; else the
    /// larger of the two is counted, as without recovery.
    pub air_added: bool,
    /// The power added to warm up again after a setback, W/m²; 0: none.
    pub reheat_w_m2: f64,
    /// The share of the loss through a wall to an unheated room (b, 0 to 1).
    pub unheated_b: f64,
    /// Values given by hand instead of those of the tables.
    pub wall_u: Option<f64>,
    /// `wall_u` for every outer wall, those whose style's layers are known too.
    pub wall_u_for_all: bool,
    /// The U of the inner walls whose layers are not known.
    pub inner_u: Option<f64>,
    pub roof_u: Option<f64>,
    pub floor_u: Option<f64>,
    pub window_u: Option<f64>,
    pub door_u: Option<f64>,
    pub bridges_u: Option<f64>,
    pub express_g: Option<f64>,
    /// The height of the windows of a plan drawn elsewhere (blocks without one), mm.
    pub drawn_window_height_mm: f64,
    /// Where the walls' insulation is, for the detailed method's thermal bridges.
    pub insulation: Insulation,
    /// The emitters each room's load is given to.
    pub emitters: Emitters,
    /// What the cooling load takes past the walls.
    pub cooling: super::CoolingSettings,
}

impl Default for HeatLoadSettings {
    fn default() -> Self {
        HeatLoadSettings {
            method: HeatMethod::Envelope,
            zone: ClimateZone::H1,
            period: BuildPeriod::Before1975,
            joule: false,
            outdoor_c: SUPPOSED_OUTDOOR_C,
            outdoor_chosen: false,
            department: None,
            altitude_m: 0.0,
            roof: HeatRoof::None,
            ground_floor: false,
            floor_over: FloorOver::Outside,
            roof_chosen: false,
            floor_chosen: false,
            glazing: None,
            frame: Frame::MetalBreak,
            door: DoorKind::Glazed,
            infiltration_ach: 0.5,
            infiltration_by_period: true,
            recovery: 0.0,
            recovery_chosen: false,
            recovery_unit: None,
            air_added: false,
            reheat_w_m2: 0.0,
            unheated_b: 0.8,
            wall_u: None,
            wall_u_for_all: false,
            inner_u: None,
            roof_u: None,
            floor_u: None,
            window_u: None,
            door_u: None,
            bridges_u: None,
            express_g: None,
            drawn_window_height_mm: 1350.0,
            insulation: Insulation::Inside,
            emitters: Emitters::default(),
            cooling: super::CoolingSettings::default(),
        }
    }
}

/// Where a value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueSource {
    /// A table of the DPE method.
    Table,
    /// An estimate of CADCraft, to check.
    Estimate,
    /// Given by hand.
    Typed,
}

/// A coefficient with where it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coefficient {
    pub value: f64,
    pub source: ValueSource,
}

fn coef(typed: Option<f64>, table: f64, source: ValueSource) -> Coefficient {
    match typed {
        Some(value) => Coefficient { value, source: ValueSource::Typed },
        None => Coefficient { value: table, source },
    }
}

/// The coefficients a calculation used.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedCoefficients {
    pub wall: Coefficient,
    pub inner: Coefficient,
    pub roof: Coefficient,
    pub floor: Coefficient,
    pub window: Coefficient,
    pub door: Coefficient,
    pub bridges: Coefficient,
    pub express_g: Coefficient,
}

impl HeatLoadSettings {
    /// The air leaking in that is counted, volumes an hour. By the period, orders of magnitude to check: no public table of it was found.
    pub fn infiltration(&self) -> f64 {
        if !self.infiltration_by_period {
            return self.infiltration_ach;
        }
        match self.period {
            BuildPeriod::Before1975 => 0.8,
            BuildPeriod::From2006 => 0.3,
            BuildPeriod::From2013 => 0.2,
            _ => 0.5,
        }
    }

    /// Whether the roof, and the floor, are left out of the losses without the user having said that they lose nothing. The express
    /// method's G is that of the whole building: it leaves nothing out.
    pub fn not_counted(&self) -> (bool, bool) {
        let by_parts = self.method != HeatMethod::Express;
        (by_parts && self.roof == HeatRoof::None && !self.roof_chosen, by_parts && !self.ground_floor && !self.floor_chosen)
    }

    /// Whether the outdoor temperature is still the one supposed at the start. A drawing made before the question was asked and that has
    /// another value was given it.
    pub fn outdoor_supposed(&self) -> bool {
        !self.outdoor_chosen && self.outdoor_c == SUPPOSED_OUTDOOR_C
    }

    /// Whether the heat recovered was typed. A drawing made before the units had theirs and that has a value was given it.
    pub fn recovery_typed(&self) -> bool {
        self.recovery_chosen || self.recovery > 0.0
    }

    /// The outdoor air counted, m³/h, of `fresh` (less what is recovered) and of what leaks in: the larger, or both.
    pub(crate) fn air_counted(&self, fresh: f64, leak: f64) -> f64 {
        if self.air_added && self.recovery > 0.0 { fresh + leak } else { fresh.max(leak) }
    }

    /// The U of an outer wall whose layers give `layers`: those, unless the value given by hand is for every wall.
    pub(crate) fn outer_wall_u(&self, layers: Option<f64>, wall: f64) -> f64 {
        layers.filter(|_| !(self.wall_u_for_all && self.wall_u.is_some())).unwrap_or(wall)
    }

    /// The U of a wall to an unheated room: its layers', the one given for the inner walls, or that of the outer walls.
    pub(crate) fn unheated_wall_u(&self, layers: Option<f64>, wall: f64) -> f64 {
        layers.or(self.inner_u).unwrap_or(wall)
    }

    pub fn validate(&self) -> Result<()> {
        let u = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && (0.0..=10.0).contains(&v));
        if ![self.wall_u, self.inner_u, self.roof_u, self.floor_u, self.window_u, self.door_u, self.bridges_u, self.express_g].into_iter().all(u) {
            return Err(invalid("A coefficient given by hand is 0 to 10 W/(m².K)."));
        }
        let e = &self.emitters;
        if !(e.flow_c.is_finite() && e.return_c.is_finite() && (20.0..=95.0).contains(&e.flow_c) && (15.0..=e.flow_c).contains(&e.return_c)) {
            return Err(invalid("The emitters' water flows at 20 to 95 °C and comes back at 15 °C to its flow temperature."));
        }
        if !(self.outdoor_c.is_finite() && (-60.0..=30.0).contains(&self.outdoor_c)) {
            return Err(invalid("The outdoor temperature of reference is -60 to 30 °C."));
        }
        if !(self.infiltration_ach.is_finite() && (0.0..=20.0).contains(&self.infiltration_ach)) {
            return Err(invalid("The air that leaks in is 0 to 20 volumes an hour."));
        }
        if !(self.recovery.is_finite() && (0.0..=0.95).contains(&self.recovery)) {
            return Err(invalid("The heat recovered is 0 to 0.95."));
        }
        if !(self.reheat_w_m2.is_finite() && (0.0..=200.0).contains(&self.reheat_w_m2)) {
            return Err(invalid("The power to warm up again is 0 to 200 W/m²."));
        }
        if !(self.unheated_b.is_finite() && (0.0..=1.0).contains(&self.unheated_b)) {
            return Err(invalid("The share lost to an unheated room is 0 to 1."));
        }
        if !(self.drawn_window_height_mm.is_finite() && (100.0..=10_000.0).contains(&self.drawn_window_height_mm)) {
            return Err(invalid("The height of the windows drawn elsewhere is 100 to 10 000 mm."));
        }
        self.cooling.validate()
    }

    /// Built or insulated from 2001, for what a floor on the ground loses.
    fn built_new(&self) -> bool {
        self.period.index() >= BuildPeriod::From2001.index()
    }

    /// The glazing of the windows: the one chosen, else that of the period.
    pub fn glazing(&self) -> Glazing {
        self.glazing.unwrap_or_else(|| Glazing::of_period(self.period))
    }

    /// The Uw of a window by its glass and its frame: worked out by the detailed method when the Uf of the frame is known, else the table's.
    fn window_u_of(&self, glazing: Glazing, frame: Frame) -> (f64, ValueSource) {
        let worked = if self.method == HeatMethod::Detailed { uw_worked_out(glazing, frame) } else { None };
        worked.map_or_else(|| (window_u(glazing, frame), ValueSource::Table), |u| (u, ValueSource::Estimate))
    }

    /// The coefficients of the tables for the period, the zone and the heating, or those given by hand.
    pub fn coefficients(&self) -> UsedCoefficients {
        let (p, col) = (self.period.index(), self.zone.index() * 2 + usize::from(!self.joule));
        let cell = |t: &[[f64; 6]; 8]| t.get(p).and_then(|r| r.get(col)).copied().unwrap_or(2.5);
        let roof = match self.roof {
            HeatRoof::Flat => cell(&FLAT_U),
            _ => cell(&ATTIC_U),
        };
        let (window, window_from) = self.window_u_of(self.glazing(), self.frame);
        let door = if self.door == DoorKind::Glazed { window } else { solid_door_u(self.door) };
        UsedCoefficients {
            wall: coef(self.wall_u, cell(&WALL_U), ValueSource::Table),
            inner: coef(self.inner_u, INNER_U, ValueSource::Estimate),
            roof: coef(self.roof_u, roof, ValueSource::Table),
            floor: coef(self.floor_u, cell(&FLOOR_U), ValueSource::Table),
            window: coef(self.window_u, window, window_from),
            door: coef(self.door_u, door, ValueSource::Table),
            bridges: coef(self.bridges_u, BRIDGES_U.get(p).copied().unwrap_or(0.1), ValueSource::Estimate),
            express_g: coef(self.express_g, EXPRESS_G.get(p).copied().unwrap_or(1.0), ValueSource::Estimate),
        }
    }
}

/// The heating load of one room.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomLoad {
    pub handle: Handle,
    pub name: String,
    /// The dwelling the room is in, empty when none is given.
    pub dwelling: String,
    pub area_m2: f64,
    pub height_m: f64,
    /// Whether the height was supposed (nothing gave it).
    pub height_supposed: bool,
    pub volume_m3: f64,
    pub inside_c: f64,
    pub delta_t: f64,
    /// Surfaces, m²: the outer walls (openings taken out), the windows, the doors, the walls to unheated rooms, the roof, the floor.
    pub walls_m2: f64,
    /// Of the outer walls, those whose U comes from their style's layers, m².
    pub walls_from_styles_m2: f64,
    pub windows_m2: f64,
    pub doors_m2: f64,
    pub unheated_m2: f64,
    /// Walls to rooms heated less.
    pub cooler_m2: f64,
    pub roof_m2: f64,
    pub floor_m2: f64,
    /// Its ceiling under a heated room of the storey above, m²: nothing is lost there.
    #[serde(default)]
    pub roof_shared_m2: f64,
    /// Losses, W.
    pub walls_w: f64,
    pub windows_w: f64,
    pub doors_w: f64,
    pub unheated_w: f64,
    /// To the rooms heated less: it stays in the building.
    pub cooler_w: f64,
    pub roof_w: f64,
    pub floor_w: f64,
    pub bridges_w: f64,
    /// The outdoor air counted, m³/h, and what warming it takes.
    pub air_m3h: f64,
    pub air_w: f64,
    /// What it takes with the larger of the fresh air and the leaks, and with both: `air_w` is one of them.
    pub air_larger_w: f64,
    pub air_added_w: f64,
    pub reheat_w: f64,
    pub total_w: f64,
    /// What its emitters must give.
    pub emitter: EmitterNeed,
    /// The emitters chosen for this room alone; `None`: those of the settings.
    #[serde(default)]
    pub own_emitter: Option<EmitterKind>,
}

impl RoomLoad {
    pub fn w_per_m2(&self) -> f64 {
        if self.area_m2 > 0.0 { self.total_w / self.area_m2 } else { 0.0 }
    }
}

/// The heating load of the heated rooms of a drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeatLoad {
    pub settings: HeatLoadSettings,
    pub coefficients: UsedCoefficients,
    pub rooms: Vec<RoomLoad>,
    pub area_m2: f64,
    pub volume_m3: f64,
    pub total_w: f64,
    /// The U the lowest floor loses with (Ue), 2S/P, m, and the U of the same floor without the ground under it, when it is on the ground
    /// or over a crawl space.
    pub floor_ue: Option<(f64, f64, f64)>,
    /// What loses heat, each make-up apart: their watts add up to the losses of the rooms, the thermal bridges and the air left out.
    pub parts: Vec<LossPart>,
    /// The closed zones without a room, whose walls are counted as outer walls.
    pub bare_zones: Vec<BareZone>,
    /// The double-flow unit whose recovery was counted (`settings.recovery` is then its own).
    pub recovery_from: Option<String>,
    /// The slab styles whose layers gave their U in place of the tables'.
    pub slabs: Vec<SlabUse>,
    /// The windows and doors whose U is their own.
    pub openings: Vec<OpeningUse>,
    /// Rooms left out: not heated.
    pub unheated: usize,
    /// The dwellings the rooms are in, by name; empty when no room gives one.
    pub dwellings: Vec<DwellingHeat>,
}

impl HeatLoad {
    /// Whether room `r` is one for emitters of `kind`, which are being placed: the rooms that want them; when no room does (they are
    /// asked for by name), every room that chose no other.
    pub fn takes(&self, r: &RoomLoad, kind: EmitterKind) -> bool {
        let wanted = self.settings.emitters.kind == kind || self.rooms.iter().any(|o| o.own_emitter == Some(kind));
        match r.own_emitter {
            Some(own) => own == kind,
            None => !wanted || self.settings.emitters.kind == kind,
        }
    }

    /// The heating the air units are asked for, W, of a dwelling or of all: not the rooms that chose to be heated otherwise.
    pub fn units_w(&self, dwelling: Option<&str>) -> f64 {
        let fed = |r: &&RoomLoad| r.own_emitter.is_none_or(|k| k == EmitterKind::Units);
        self.rooms.iter().filter(fed).filter(|r| dwelling.is_none_or(|d| r.dwelling == d)).map(|r| r.total_w).sum()
    }

    /// Whether the roof, and the floor, are left out of the losses without anybody having said that they lose nothing: as
    /// [`HeatLoadSettings::not_counted`], less what is under a drawn roof or a heated room of another storey.
    pub fn not_counted(&self) -> (bool, bool) {
        let (roof, floor) = self.settings.not_counted();
        (roof && (self.rooms.is_empty() || self.rooms.iter().any(|r| r.roof_m2 + r.roof_shared_m2 < 0.99 * r.area_m2)), floor)
    }

    /// What the building needs when what its rooms give each other is taken off, W: it stays inside.
    pub fn building_w(&self) -> f64 {
        self.total_w - self.rooms.iter().map(|r| r.cooler_w).sum::<f64>()
    }

    /// The total with the larger of the fresh air and the leaks in each room, and with both, W.
    pub fn by_air(&self) -> (f64, f64) {
        let with = |air: fn(&RoomLoad) -> f64| self.total_w + self.rooms.iter().map(|r| air(r) - r.air_w).sum::<f64>();
        (with(|r| r.air_larger_w), with(|r| r.air_added_w))
    }
}

/// A window or a door in an outer wall: its area, m², the way it faces, how it loses heat, and its place among the openings of the plan.
#[derive(Clone, Copy)]
pub(crate) struct Hole {
    pub m2: f64,
    pub out: Vec2,
    pub heat: OpeningHeat,
    pub index: usize,
}

/// The outer faces of a room: its outer walls side by side, its windows and its doors, each with its area (m², the walls' less the openings
/// in them) and the direction it faces (a unit vector of the drawing, outwards), and its walls on the other rooms.
pub(crate) struct Envelope {
    /// With the U of the wall's style when CADCraft knows all its layers ([`wall_style_u`]), and which of [`Walls::styles`] it is.
    pub walls: Vec<(f64, Vec2, Option<f64>, Option<usize>)>,
    pub windows: Vec<Hole>,
    pub doors: Vec<Hole>,
    /// The walls on unheated rooms, with the U of their layers when known, and their length, m.
    pub unheated: Vec<(f64, Option<f64>, Option<usize>)>,
    pub unheated_m: f64,
    /// The walls on other heated rooms, with the U of their layers when known and the temperature kept there, °C.
    pub heated: Vec<(f64, Option<f64>, f64, Option<usize>)>,
    /// Each piece of outer wall drawn: a point just beyond it, and its area with its openings, m².
    pub beyond: Vec<(Vec2, f64)>,
    /// The length of the outer walls, m, and of the openings' edges in them (sides and head of a door, all round a window).
    pub outer_m: f64,
    pub opening_edges_m: f64,
    /// How many times the outline goes from the outside to a room or back: each is a partition that meets the outer wall.
    pub partitions: usize,
}

impl Envelope {
    // `+ 0.0`: the sum of nothing is -0, which would show as such.
    pub fn walls_m2(&self) -> f64 {
        self.walls.iter().map(|w| w.0).sum::<f64>() + 0.0
    }
    pub fn unheated_m2(&self) -> f64 {
        self.unheated.iter().map(|w| w.0).sum::<f64>() + 0.0
    }
    pub fn windows_m2(&self) -> f64 {
        self.windows.iter().map(|w| w.m2).sum::<f64>() + 0.0
    }
    pub fn doors_m2(&self) -> f64 {
        self.doors.iter().map(|w| w.m2).sum::<f64>() + 0.0
    }
}

/// The rooms of a drawing: each with its handle, its data, its outline in drawing coordinates and its storey ([`crate::storey_key`]).
pub(crate) type Rooms = Vec<(Handle, SpaceParams, Vec<Vec2>, u64)>;

/// An opening of the plan: its centre, what it is and its storey.
pub(crate) type OpeningAt = (Vec2, crate::OpeningParams, u64);

impl crate::Drawing {
    /// The heating load of every heated room of model space with `s`.
    pub fn heat_load(&self, s: &HeatLoadSettings) -> Result<HeatLoad> {
        s.validate()?;
        let (recovery, recovery_from) = self.recovery_used(s);
        let s = &HeatLoadSettings { recovery, ..s.clone() };
        let c = s.coefficients();
        let rooms = self.rooms_in_plan();
        let openings = self.openings_in_plan(rooms.first().map(|r| r.1.units).unwrap_or_default(), s.drawn_window_height_mm);
        let heats: Vec<OpeningHeat> = openings.iter().map(|(_, o, _)| s.opening_heat(&c, o)).collect();
        let mut out = HeatLoad {
            settings: s.clone(),
            coefficients: c,
            rooms: Vec::new(),
            area_m2: 0.0,
            volume_m3: 0.0,
            total_w: 0.0,
            floor_ue: None,
            parts: Vec::new(),
            bare_zones: Vec::new(),
            recovery_from,
            slabs: Vec::new(),
            openings: Vec::new(),
            unheated: rooms.iter().filter(|r| !r.1.options.heated).count(),
            dwellings: Vec::new(),
        };
        let height_of = |p: &SpaceParams| p.options.ceiling_height_m.unwrap_or_else(|| p.usual_ceiling_height_m());
        let walls = Walls::of(self);
        let mut envelopes = Vec::new();
        if s.method != HeatMethod::Express {
            envelopes.extend(
                rooms.iter().filter(|r| r.1.options.heated).map(|r| (r.3, Self::envelope(r, (&rooms, &walls), (&openings, &heats), height_of(&r.1)))),
            );
        }
        let beyond: Vec<(Vec2, f64, u64)> =
            envelopes.iter().flat_map(|(storey, e): &(u64, Envelope)| e.beyond.iter().map(|b| (b.0, b.1, *storey))).collect();
        out.bare_zones = parts::bare_zones(&rooms, &walls, &beyond);
        let slabs = Slabs::of(self, &rooms, s);
        let mut ground: Option<f64> = None;
        if s.ground_floor && s.floor_over != FloorOver::Outside && !envelopes.is_empty() {
            // Of the lowest storey: what is over heated rooms is not on the ground.
            let low: Vec<f64> = (0..rooms.len()).filter(|k| rooms.get(*k).is_some_and(|r| r.1.options.heated)).map(|k| 1.0 - slabs.over_heated(&rooms, k)).collect();
            let area: f64 = rooms.iter().filter(|r| r.1.options.heated).zip(&low).map(|(r, low)| r.1.area_m2() * low).sum();
            let edge: f64 = envelopes.iter().zip(&low).map(|((_, e), low)| (e.outer_m + e.unheated_m) * low).sum();
            // Without an edge (rooms among other buildings' only), as the largest floor of the tables.
            let ratio = if edge > 0.0 { 2.0 * area / edge } else { f64::MAX };
            ground = Some(ratio);
            out.floor_ue = Some((floor_ue(s.floor_over, c.floor.value, ratio, s.built_new()), ratio, c.floor.value));
        }
        // What a floor of some U loses with, the ground under it counted.
        let loses = |u: f64| ground.map_or(u, |ratio| floor_ue(s.floor_over, u, ratio, s.built_new()));
        let mut floors = (0.0, 0.0, 0.0);
        let mut envelopes = envelopes.into_iter();
        for (k, (h, p, ..)) in rooms.iter().enumerate().filter(|(_, r)| r.1.options.heated) {
            let height = height_of(p);
            let area = p.area_m2();
            let volume = area * height;
            let inside = p.winter_c();
            let dt = (inside - s.outdoor_c).max(0.0);
            let mut r = RoomLoad {
                handle: *h,
                name: p.name.clone(),
                dwelling: p.options.dwelling.trim().to_string(),
                area_m2: area,
                height_m: height,
                height_supposed: p.options.ceiling_height_m.is_none() || p.options.height_source == super::HeightSource::Supposed,
                volume_m3: volume,
                inside_c: inside,
                delta_t: dt,
                own_emitter: p.options.emitter,
                ..RoomLoad::default()
            };
            if let Some((_, env)) = envelopes.next() {
                (r.walls_m2, r.windows_m2, r.doors_m2, r.unheated_m2) = (env.walls_m2(), env.windows_m2(), env.doors_m2(), env.unheated_m2());
                let (roof, floor) = (slabs.roof(&rooms, k, area, s, c.roof), slabs.floor(&rooms, k, area, s, c.floor, &loses));
                (r.roof_m2, r.floor_m2, r.roof_shared_m2) = (roof.m2, floor.m2, roof.shared_m2);
                (floors.0, floors.1) = (floors.0 + floor.m2, floors.1 + floor.ua);
                floors.2 += slabs.floor(&rooms, k, area, s, c.floor, &|u| u).ua;
                slab_cover::add_uses(&mut out.slabs, &roof, true);
                slab_cover::add_uses(&mut out.slabs, &floor, false);
                r.walls_w = env.walls.iter().map(|w| w.0 * s.outer_wall_u(w.2, c.wall.value)).sum::<f64>() * dt;
                let by_hand = s.wall_u_for_all && s.wall_u.is_some();
                r.walls_from_styles_m2 = env.walls.iter().filter(|w| w.2.is_some() && !by_hand).map(|w| w.0).sum();
                // `+ 0.0`: the sum of nothing is -0, which would show as such.
                r.windows_w = env.windows.iter().map(|w| w.m2 * w.heat.u).sum::<f64>() * dt + 0.0;
                r.doors_w = env.doors.iter().map(|w| w.m2 * w.heat.u).sum::<f64>() * dt + 0.0;
                for w in env.windows.iter().chain(&env.doors) {
                    if let Some((_, o, _)) = openings.get(w.index) {
                        s.add_opening_use(&mut out.openings, o, &w.heat, w.m2);
                        parts::add(&mut out.parts, s.opening_part(o, w, &w.heat, dt));
                    }
                }
                r.unheated_w = env.unheated.iter().map(|w| w.0 * s.unheated_wall_u(w.1, c.wall.value)).sum::<f64>() * s.unheated_b * dt + 0.0;
                // What a warmer room gives is not taken off: it may not be heated.
                let cooler = || env.heated.iter().filter(|w| w.2 < inside);
                let cooler_w = |w: &(f64, Option<f64>, f64, Option<usize>)| w.0 * w.1.unwrap_or(c.inner.value) * (inside - w.2.max(s.outdoor_c));
                r.cooler_m2 = cooler().map(|w| w.0).sum::<f64>() + 0.0;
                r.cooler_w = cooler().map(cooler_w).sum::<f64>() + 0.0;
                let style = |k: Option<usize>| k.and_then(|k| walls.styles.get(k));
                for w in &env.walls {
                    let u = s.outer_wall_u(w.2, c.wall.value);
                    let part = LossPart::new(LossKind::OuterWall, (u, s.outer_wall_from(w.2, &c)), (w.0, w.0 * u * dt));
                    parts::add(&mut out.parts, part.styled(style(w.3)));
                }
                for w in &env.unheated {
                    let u = s.unheated_wall_u(w.1, c.wall.value);
                    let part = LossPart::new(LossKind::UnheatedWall, (u, s.unheated_wall_from(w.1, &c)), (w.0, w.0 * u * s.unheated_b * dt));
                    parts::add(&mut out.parts, part.styled(style(w.2)));
                }
                for w in cooler() {
                    let u = w.1.unwrap_or(c.inner.value);
                    let part = LossPart::new(LossKind::CoolerWall, (u, s.inner_wall_from(w.1, &c)), (w.0, cooler_w(w)));
                    parts::add(&mut out.parts, part.styled(style(w.3)));
                }
                for (kind, cover, table, lost) in
                    [(LossKind::Roof, &roof, c.roof, &(|u| u) as &dyn Fn(f64) -> f64), (LossKind::Floor, &floor, c.floor, &loses)]
                {
                    let mut plain = cover.m2;
                    for (style, u, m2) in &cover.styles {
                        plain -= m2;
                        let part = LossPart::new(kind, (lost(*u), LossSource::Layers), (*m2, m2 * lost(*u) * dt));
                        parts::add(&mut out.parts, part.styled(Some(style)));
                    }
                    // What the rounding leaves is none.
                    if plain > 1e-6 {
                        let u = lost(table.value);
                        parts::add(&mut out.parts, LossPart::new(kind, (u, HeatLoadSettings::slab_from(table.source)), (plain, plain * u * dt)));
                    }
                }
                r.roof_w = roof.ua * dt;
                r.floor_w = floor.ua * dt;
                let envelope = r.walls_m2 + r.windows_m2 + r.doors_m2 + r.roof_m2 + r.floor_m2 + r.unheated_m2 * s.unheated_b;
                r.bridges_w = if s.method == HeatMethod::Detailed {
                    // Junction by junction: the floor below and the roof or floor above along the outer walls (a floor between two
                    // levels shared by both), the partitions that meet them over their height, the openings' edges.
                    let psi = s.insulation.psi();
                    let below = if s.ground_floor && r.floor_m2 > 0.0 { psi.low_floor } else { psi.floor / 2.0 };
                    let above = if r.roof_m2 > 0.0 { psi.roof } else { psi.floor / 2.0 };
                    let partitions = env.partitions as f64 * height * psi.partition / 2.0;
                    ((below + above) * env.outer_m + partitions + psi.opening * env.opening_edges_m) * dt
                } else {
                    envelope * c.bridges.value * dt
                };
                let fresh = p.flow().unwrap_or(0.0) * (1.0 - s.recovery);
                let leak = s.infiltration() * volume;
                r.air_m3h = s.air_counted(fresh, leak);
                r.air_w = AIR_HEAT * r.air_m3h * dt;
                (r.air_larger_w, r.air_added_w) = (AIR_HEAT * fresh.max(leak) * dt, AIR_HEAT * (fresh + leak) * dt);
            } else {
                r.walls_w = c.express_g.value * volume * dt;
            }
            r.reheat_w = s.reheat_w_m2 * area;
            r.total_w = r.walls_w + r.windows_w + r.doors_w + r.unheated_w + r.cooler_w + r.roof_w + r.floor_w + r.bridges_w + r.air_w + r.reheat_w;
            let emitters = Emitters { kind: r.own_emitter.unwrap_or(s.emitters.kind), ..s.emitters };
            r.emitter = emitter_need(&emitters, r.total_w, area, inside);
            if !r.dwelling.is_empty() {
                match out.dwellings.iter_mut().find(|x| x.name == r.dwelling) {
                    Some(x) => {
                        x.rooms += 1;
                        x.area_m2 += area;
                        x.total_w += r.total_w;
                    }
                    None => out.dwellings.push(DwellingHeat { name: r.dwelling.clone(), rooms: 1, area_m2: area, total_w: r.total_w }),
                }
            }
            out.area_m2 += area;
            out.volume_m3 += volume;
            out.total_w += r.total_w;
            out.rooms.push(r);
        }
        // With slabs of its own, the floor loses with the mean of what each does.
        if let Some(f) = out.floor_ue.as_mut().filter(|_| floors.0 > 0.0 && out.slabs.iter().any(|x| !x.roof)) {
            (f.0, f.2) = (floors.1 / floors.0, floors.2 / floors.0);
        }
        out.parts.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.watts.total_cmp(&a.watts)));
        out.rooms.sort_by(|a, b| a.name.cmp(&b.name).then(a.handle.cmp(&b.handle)));
        out.dwellings.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// The double-flow units of model space: their name and the heat they recover, when it is given.
    pub fn double_flow_units(&self) -> Vec<(String, Option<f64>)> {
        let units = self.model.iter().filter_map(|e| super::ahu_of(e)).filter(|a| a.kind.recovers());
        units.map(|a| (a.name, a.recovery)).collect()
    }

    /// The heat recovered that is counted with `s`, 0 to 1, and the unit it is that of: the unit chosen, else the value typed, else the only
    /// double-flow unit drawn.
    pub fn recovery_used(&self, s: &HeatLoadSettings) -> (f64, Option<String>) {
        let units = if s.recovery_unit.is_none() && s.recovery_typed() { Vec::new() } else { self.double_flow_units() };
        let chosen = s.recovery_unit.as_ref().and_then(|n| units.iter().find(|u| u.0 == *n));
        let only = units.first().filter(|_| units.len() == 1 && !s.recovery_typed());
        match chosen.or(only) {
            Some((name, Some(r))) => (*r, Some(name.clone())),
            _ => (s.recovery, None),
        }
    }

    /// The openings of model space, CADCraft's and the window and door blocks of a plan drawn elsewhere (a block whose name, or else
    /// whose layer, says « fenêtre », « baie », « châssis », « porte »…: as wide as its larger side, windows `window_height_mm` high, doors
    /// 2100 mm), each with its centre and its storey. `units`: those of the drawing.
    pub(crate) fn openings_in_plan(&self, units: super::HvacUnits, window_height_mm: f64) -> Vec<OpeningAt> {
        let mut out = Vec::new();
        let mut drawn = Vec::new();
        for e in self.model.iter() {
            let storey = crate::storey_key(&e.common.xdata);
            let walk = Walk { m: cadcraft_geom::Mat3::translate(Vec2::new(0.0, 0.0)), depth: 0, layer: &e.common.layer, storey };
            self.openings_in(e, walk, units, window_height_mm, &mut out, &mut drawn);
        }
        // Windows and doors drawn as lines on their layers: the lines that touch make one opening, as long as it stays as thin as a wall
        // (a facade's sill or glazing line runs on: the windows along it are not one), as wide as the longer side of its box.
        // ponytail: pairs of boxes compared, O(n²), for the few thousand lines of a floor's joinery; a grid if plans grow past that.
        let near = units.to_units(50.0);
        let thick = units.to_units(700.0);
        let mut groups: Vec<(cadcraft_geom::Bounds2, OpeningKind, u64)> = Vec::new();
        for (b, k, storey) in drawn {
            let mut b = b;
            // Joined to every group it touches that it keeps thin, until none is left.
            loop {
                let close = |g: &(cadcraft_geom::Bounds2, OpeningKind, u64)| {
                    let u = g.0.union(&b);
                    let touch =
                        g.0.min.x - near <= b.max.x && b.min.x - near <= g.0.max.x && g.0.min.y - near <= b.max.y && b.min.y - near <= g.0.max.y;
                    // Or side by side across the wall (its two faces' lines), over half of the shorter.
                    let long = |x: &cadcraft_geom::Bounds2| if u.width() >= u.height() { (x.min.x, x.max.x) } else { (x.min.y, x.max.y) };
                    let ((a0, a1), (b0, b1)) = (long(&g.0), long(&b));
                    let facing = a1.min(b1) - a0.max(b0) >= 0.5 * (a1 - a0).min(b1 - b0).max(near);
                    g.1 == k && g.2 == storey && (touch || facing) && u.width().min(u.height()) <= thick
                };
                let Some(i) = groups.iter().position(close) else { break };
                b = b.union(&groups.swap_remove(i).0);
            }
            groups.push((b, k, storey));
        }
        for (b, kind, storey) in groups {
            let wide = units.mm_per_unit * b.width().max(b.height());
            if !(300.0..=30_000.0).contains(&wide) {
                continue;
            }
            // A long glazing is cut in lengths of 1.5 m at the most, each counted for the room it is in front of.
            let pieces = if kind == OpeningKind::Window && wide > 3000.0 { (wide / 1500.0).ceil() as usize } else { 1 };
            let along = if b.width() >= b.height() { Vec2::new(b.width(), 0.0) } else { Vec2::new(0.0, b.height()) };
            for k in 0..pieces {
                let mut o = crate::OpeningParams::new(kind, crate::WallUnits::default());
                o.width_mm = wide / pieces as f64;
                o.height_mm = if kind == OpeningKind::Window { window_height_mm } else { 2100.0 };
                out.push((b.min + (b.max - b.min) * 0.5 - along * 0.5 + along * ((k as f64 + 0.5) / pieces as f64), o, storey));
            }
        }
        out
    }

    /// The openings of [`Self::openings_in_plan`] that reference `e` is or holds, `m` taking its space to the model's; a plan drawn
    /// elsewhere often has its windows in its background, a block within a block, looked into 8 deep.
    fn openings_in(
        &self,
        e: &crate::Entity,
        w: Walk<'_>,
        units: super::HvacUnits,
        window_height_mm: f64,
        out: &mut Vec<OpeningAt>,
        drawn: &mut Vec<(cadcraft_geom::Bounds2, OpeningKind, u64)>,
    ) {
        let m = w.m;
        if !self.is_visible_on_its_level(e) || out.len() > 100_000 || drawn.len() > 20_000 {
            return;
        }
        // A part on layer 0 is on its reference's layer.
        let layer = if e.common.layer == "0" { w.layer } else { e.common.layer.as_str() };
        let EntityKind::Insert(i) = &e.kind else {
            if !matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::Dimension(_))
                && let Some(kind) = drawn_opening_kind(layer)
            {
                let b = crate::entity_bounds(self, e, 0);
                let corners = [b.min, b.max, Vec2::new(b.min.x, b.max.y), Vec2::new(b.max.x, b.min.y)].map(|c| m.apply(c));
                drawn.push((cadcraft_geom::Bounds2::from_points(corners), kind, w.storey));
            }
            return;
        };
        if let Some(o) = crate::opening_of(e) {
            out.push((m.apply(i.insert.xy()), o, w.storey));
            return;
        }
        // CADCraft's other objects are not openings.
        if e.common.xdata.iter().any(|t| t.code == 1001 && t.value.starts_with("CADCRAFT_")) {
            return;
        }
        if let Some(kind) = drawn_opening_kind(&i.block).or_else(|| drawn_opening_kind(layer)) {
            let b = crate::entity_bounds(self, e, 0);
            let (a, x, y) = (m.apply(b.min), m.apply(Vec2::new(b.max.x, b.min.y)), m.apply(Vec2::new(b.min.x, b.max.y)));
            let wide = units.mm_per_unit * a.dist(x).max(a.dist(y));
            if (300.0..=8000.0).contains(&wide) {
                let mut o = crate::OpeningParams::new(kind, crate::WallUnits::default());
                o.width_mm = wide;
                o.height_mm = if kind == OpeningKind::Window { window_height_mm } else { 2100.0 };
                out.push((m.apply((b.min + b.max) * 0.5), o, w.storey));
            }
            return;
        }
        // Another block: what it holds.
        if w.depth < 8
            && let Some(block) = self.block(&i.block)
        {
            let inner = Walk { m: m.then_before(i.transform(block.base.xy())), depth: w.depth + 1, layer, storey: w.storey };
            for part in block.entities.iter() {
                self.openings_in(part, inner, units, window_height_mm, out, drawn);
            }
        }
    }

    /// What is beyond the wall at point `at` of room `own`'s side whose outward direction is `out`: `None` the outside, or a room: the temperature it is
    /// heated at, `None` when it is not.
    /// Without a CADCraft wall there (a plan drawn elsewhere), the wall may be up to 700 mm thick: it is looked past at 300, 500 and 700 mm.
    fn beyond(p: &SpaceParams, walls: &Walls, rooms: &Rooms, own: (Handle, u64), at: Vec2, out: Vec2) -> Option<Option<f64>> {
        Self::room_beyond(p, walls, rooms, own, at, out).and_then(|k| rooms.get(k)).map(|x| x.1.options.heated.then(|| x.1.winter_c()))
    }

    /// The room of `rooms` beyond the wall there, on the storey of `own` (a room and its storey), by its place among them.
    fn room_beyond(p: &SpaceParams, walls: &Walls, rooms: &Rooms, own: (Handle, u64), at: Vec2, out: Vec2) -> Option<usize> {
        let reaches: &[f64] = match walls.under((at, own.1), Some(Vec2::new(-out.y, out.x)), p.units.to_units(400.0)) {
            Some(w) => &[w.thick_mm + 300.0],
            None => &[300.0, 500.0, 700.0],
        };
        reaches.iter().find_map(|r| {
            let probe = at + out * p.units.to_units(*r);
            rooms.iter().position(|x| x.0 != own.0 && !crate::storeys_apart(x.3, own.1) && point_in_polygon(&x.2, probe))
        })
    }

    /// The name of the room of `rooms` that `at` is in, on the storey of `e`; empty in none.
    pub(crate) fn room_named(rooms: &Rooms, e: &crate::Entity, at: Vec2) -> String {
        let own = crate::storey_key(&e.common.xdata);
        rooms.iter().find(|r| !crate::storeys_apart(r.3, own) && point_in_polygon(&r.2, at)).map(|r| r.1.name.clone()).unwrap_or_default()
    }

    /// The rooms of model space, with their outline in drawing coordinates.
    pub(crate) fn rooms_in_plan(&self) -> Rooms {
        self.model
            .iter()
            .filter(|e| space_of(e).is_some())
            .filter_map(|e| self.space_outline(e.handle).map(|(p, w)| (e.handle, p, w, crate::storey_key(&e.common.xdata))))
            .collect()
    }

    /// The outer faces of a room `height` m high: each side looked at every 500 mm for what is beyond it on its storey, and the openings of `openings`
    /// in its outer walls.
    pub(crate) fn envelope(
        (handle, p, outline, storey): &(Handle, SpaceParams, Vec<Vec2>, u64),
        (rooms, walls): (&Rooms, &Walls),
        (openings, heats): (&[OpeningAt], &[OpeningHeat]),
        height: f64,
    ) -> Envelope {
        let own = (*handle, *storey);
        let m = |units: f64| units * p.units.mm_per_unit / 1000.0;
        let ccw = shoelace(outline) > 0.0;
        let step = p.units.to_units(500.0);
        let mut env = Envelope {
            walls: Vec::new(),
            windows: Vec::new(),
            doors: Vec::new(),
            unheated: Vec::new(),
            unheated_m: 0.0,
            heated: Vec::new(),
            beyond: Vec::new(),
            outer_m: 0.0,
            opening_edges_m: 0.0,
            partitions: 0,
        };
        // An inner wall has a room's still air on both sides (Rsi 0.13 twice), where the U of its style has the outside's on one (Rse 0.04).
        let inner_u = |w: Option<WallNear>| w.and_then(|w| w.u).map(|u| 1.0 / (1.0 / u + 0.09));
        // What was beyond the last piece looked at: the outside (`None`), a room, or nothing yet.
        let mut last: Option<Option<Option<f64>>> = None;
        let mut first: Option<Option<Option<f64>>> = None;
        let n = outline.len();
        for i in 0..n {
            let (Some(&a), Some(&b)) = (outline.get(i), outline.get((i + 1) % n)) else { continue };
            let len = a.dist(b);
            if len <= 0.0 {
                continue;
            }
            let d = (b - a) / len;
            let out = if ccw { Vec2::new(d.y, -d.x) } else { Vec2::new(-d.y, d.x) };
            let pieces = (len / step).ceil().clamp(1.0, 10_000.0) as usize;
            let piece = len / pieces as f64;
            for k in 0..pieces {
                let mid = a + d * (piece * (k as f64 + 0.5));
                let there = Self::beyond(p, walls, rooms, own, mid, out);
                if let Some(was) = last
                    && was.is_none() != there.is_none()
                {
                    env.partitions += 1;
                }
                last = Some(there);
                first.get_or_insert(there);
                let wall = walls.under((mid, own.1), Some(d), p.units.to_units(400.0));
                let style = wall.map(|w| w.style);
                match there {
                    None => {
                        env.outer_m += m(piece);
                        let u = wall.and_then(|w| w.u);
                        if let Some(w) = wall {
                            env.beyond.push((mid + out * p.units.to_units(w.thick_mm + 300.0), m(piece) * height));
                        }
                        match env.walls.last_mut() {
                            Some(last) if last.1 == out && last.2 == u && last.3 == style => last.0 += m(piece) * height,
                            _ => env.walls.push((m(piece) * height, out, u, style)),
                        }
                    }
                    Some(None) => {
                        env.unheated_m += m(piece);
                        env.unheated.push((m(piece) * height, inner_u(wall), style));
                    }
                    Some(Some(there_c)) => env.heated.push((m(piece) * height, inner_u(wall), there_c, style)),
                }
            }
        }
        if let (Some(a), Some(b)) = (first, last)
            && a.is_none() != b.is_none()
        {
            env.partitions += 1;
        }
        for (index, ((at, o, on), heat)) in openings.iter().zip(heats).enumerate() {
            if crate::storeys_apart(*on, own.1) {
                continue;
            }
            if let Some(out) = Self::opening_on_outside(p, walls, outline, rooms, own, *at) {
                let a = o.width_mm * o.height_mm / 1.0e6;
                let (w, h) = (o.width_mm / 1000.0, o.height_mm / 1000.0);
                match o.kind {
                    OpeningKind::Door | OpeningKind::DoubleDoor => {
                        env.doors.push(Hole { m2: a, out, heat: *heat, index });
                        env.opening_edges_m += 2.0 * h + w;
                    }
                    OpeningKind::Window | OpeningKind::Bay => {
                        env.windows.push(Hole { m2: a, out, heat: *heat, index });
                        env.opening_edges_m += 2.0 * (w + h);
                    }
                }
            }
        }
        // The openings are taken out of the walls; they never take more than the walls they are in.
        let (gross, holes) = (env.walls_m2(), env.windows_m2() + env.doors_m2());
        if holes > 0.0 {
            let scale = if holes > gross { gross / holes } else { 1.0 };
            for o in env.windows.iter_mut().chain(env.doors.iter_mut()) {
                o.m2 *= scale;
            }
            let left = if gross > 0.0 { (gross - holes * scale) / gross } else { 0.0 };
            for w in &mut env.walls {
                w.0 *= left;
            }
        }
        env
    }

    /// The direction the opening centred at `at` faces, when it is in an outer wall of room `own`: on one of its sides (within the wall's
    /// thickness), with the outside beyond.
    fn opening_on_outside(p: &SpaceParams, walls: &Walls, outline: &[Vec2], rooms: &Rooms, own: (Handle, u64), at: Vec2) -> Option<Vec2> {
        // Far from the room (most openings of the plan): not looked into, the walls under it not looked for.
        let far = cadcraft_geom::Bounds2::from_points(outline.iter().copied());
        let m = p.units.to_units(900.0);
        if at.x < far.min.x - m || at.x > far.max.x + m || at.y < far.min.y - m || at.y > far.max.y + m {
            return None;
        }
        let ccw = shoelace(outline) > 0.0;
        // Within the wall's thickness, 600 mm at the least: a plan drawn elsewhere, its walls unknown or made from its lines (a thin
        // wall from a window's frame), has its rooms traced a little inside.
        let reach = p.units.to_units(walls.under((at, own.1), None, p.units.to_units(400.0)).map_or(600.0, |w| (w.thick_mm + 100.0).max(600.0)));
        let n = outline.len();
        let mut best: Option<(f64, Vec2, Vec2)> = None;
        for i in 0..n {
            let (Some(&a), Some(&b)) = (outline.get(i), outline.get((i + 1) % n)) else { continue };
            let len = a.dist(b);
            if len <= 0.0 {
                continue;
            }
            let d = (b - a) / len;
            let t = (at - a).dot(d);
            if !(0.0..=len).contains(&t) {
                continue;
            }
            let foot = a + d * t;
            let off = foot.dist(at);
            if off <= reach && best.is_none_or(|bst| off < bst.0) {
                let out = if ccw { Vec2::new(d.y, -d.x) } else { Vec2::new(-d.y, d.x) };
                best = Some((off, foot, out));
            }
        }
        best.filter(|(_, foot, out)| Self::beyond(p, walls, rooms, own, *foot, *out).is_none()).map(|b| b.2)
    }
}

/// What a block's name or a layer says an opening is: a window (« fenêtre », « baie », « châssis », « vitrage », « window ») or a door
/// (« porte », « door »), the words looked for anywhere in it, lower case.
pub fn drawn_opening_kind(name: &str) -> Option<OpeningKind> {
    let n = name.to_lowercase().replace("porteur", ""); // a bearing wall is no « porte »
    if ["fenetre", "fenêtre", "window", "baie", "chassis", "châssis", "vitrage", "glazing", "menuis", "mur rideau", "mur-rideau"]
        .iter()
        .any(|w| n.contains(w))
    {
        Some(OpeningKind::Window)
    } else if ["porte", "door"].iter().any(|w| n.contains(w)) {
        Some(OpeningKind::Door)
    } else {
        None
    }
}

/// The CADCraft walls of model space, read once: the middle of each straight piece of each wall in drawing coordinates, half its
/// thickness (drawing units), and what the load takes of it.
pub(crate) struct Walls {
    lines: Vec<(Vec2, Vec2, f64, WallNear)>,
    /// The styles of the walls, each once.
    pub styles: Vec<crate::WallStyle>,
}

/// A wall found near a point.
#[derive(Clone, Copy)]
pub(crate) struct WallNear {
    thick_mm: f64,
    u: Option<f64>,
    /// Its place in [`Walls::styles`].
    style: usize,
    /// The storey it is on.
    storey: u64,
}

impl Walls {
    pub fn of(d: &crate::Drawing) -> Self {
        let mut out = Vec::new();
        let mut styles: Vec<crate::WallStyle> = Vec::new();
        for e in d.model.iter() {
            let (EntityKind::Insert(i), Some(w)) = (&e.kind, crate::wall_of(e)) else { continue };
            let place = crate::Placement {
                insert: Vec2::new(i.insert.x, i.insert.y),
                rotation: i.rotation,
                scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
            };
            let bounds = w.boundaries();
            let (Some(&left), Some(&right)) = (bounds.first(), bounds.last()) else { continue };
            let style = styles.iter().position(|s| *s == w.style).unwrap_or_else(|| {
                styles.push(w.style.clone());
                styles.len() - 1
            });
            let near = WallNear { thick_mm: (left - right) / w.units.to_units(1.0), u: wall_style_u(&w.style), style, storey: crate::storey_key(&e.common.xdata) };
            // Between its two faces, whichever of them the path is on.
            let (middle, half) = ((left + right) / 2.0, (left - right) / 2.0);
            let path = w.centreline();
            let n = path.len();
            for k in 0..if w.closed { n } else { n.saturating_sub(1) } {
                if let (Some(&a), Some(&b)) = (path.get(k), path.get((k + 1) % n)) {
                    let d = (b - a) / a.dist(b).max(1e-9);
                    let aside = Vec2::new(-d.y, d.x) * middle;
                    out.push((place.to_world(a + aside), place.to_world(b + aside), half, near));
                }
            }
        }
        Self { lines: out, styles }
    }

    /// The wall of the storey of `at` (a point and its storey) whose body is nearest it, within `reach` of its faces. `along`: the direction of the side of the room `at` is on; a wall that goes
    /// along it is taken before one that only meets it there.
    fn under(&self, (at, storey): (Vec2, u64), along: Option<Vec2>, reach: f64) -> Option<WallNear> {
        // Whether it crosses the side, how far its body is, whether it is on no level when the room is on one, and how far its middle is.
        let mut best: Option<((bool, f64, bool, f64), WallNear)> = None;
        for &(a, b, half, near) in &self.lines {
            let length = a.dist(b);
            if length <= 1e-9 || crate::storeys_apart(near.storey, storey) {
                continue;
            }
            let d = (b - a) / length;
            let (t, off) = ((at - a).dot(d), (at - a).cross(d).abs());
            let away = (off - half).max(0.0).hypot((-t).max(t - length).max(0.0));
            if away > reach {
                continue;
            }
            // A thousandth of a unit tells no two walls apart.
            let away = (away * 1e3).round();
            let key = (along.is_some_and(|x| x.dot(d).abs() < std::f64::consts::FRAC_1_SQRT_2), away, near.storey != storey, off);
            if best.is_none_or(|x| key < x.0) {
                best = Some((key, near));
            }
        }
        best.map(|b| b.1)
    }
}

/// Where a walk through nested blocks is: the transform to the model, how deep, and the layer a part on layer 0 takes.
#[derive(Clone, Copy)]
struct Walk<'a> {
    m: cadcraft_geom::Mat3,
    depth: usize,
    layer: &'a str,
    /// The storey of the object of the plan it started from.
    storey: u64,
}

/// The thermal conductivity λ of a wall layer by its name, W/(m.K), or its resistance R for a given thickness (hollow blocks, air gaps),
/// m².K/W: usual values of the Th-U rules and NF EN ISO 10456 (a hollow block's for 200 mm), to check against the product.
/// `None`: not known. A ventilated air gap ends the wall: what is past it does not count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerResistance {
    Conductivity(f64),
    /// R of the layer whatever its thickness.
    Fixed(f64),
    /// R for each millimetre (a hollow block).
    PerMm(f64),
    /// A ventilated air gap.
    Ventilated,
}

/// The λ of what is laid on a floor, by its name in lower case, W/(m.K): the screed as a loop of a heated floor takes it, the rest from the rules Th-Bât,
/// « matériaux » (20 December 2017), §§ 2.4, 2.7 and 2.9.1.3; terrazzo, stone chips in cement, as concrete.
fn floor_conductivity(name: &str) -> Option<f64> {
    const FLOORS: [(&[&str], f64); 8] = [
        (&["screed", "chape"], 1.2),
        (&["tiles", "carrelage"], 1.04),
        (&["carpet", "moquette"], 0.06),
        (&["linoleum", "linoléum", "lino ", "rubber", "caoutchouc"], 0.17),
        (&["cork", "liège", "liege"], 0.065),
        (&["terrazzo"], 2.0),
        (&["resin", "résine"], 0.20),
        (&["pvc", "vinyl"], 0.25),
    ];
    let name = if name.trim() == "lino" { "linoleum" } else { name };
    FLOORS.iter().find(|(words, _)| words.iter().any(|w| name.contains(w))).map(|(_, l)| *l)
}

/// What a layer named `name` resists ([`LayerResistance`]), `None` when its material is not known.
pub fn layer_resistance(name: &str) -> Option<LayerResistance> {
    use LayerResistance::*;
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    Some(if has(&["ventilated", "ventilée", "ventilee"]) {
        Ventilated
    } else if has(&["air gap", "lame d'air", "service void", "vide technique"]) {
        Fixed(0.18)
    } else if has(&["membrane", "vapour", "vapeur", "pare-pluie", "breather"]) {
        Fixed(0.0)
    } else if has(&["mineral wool", "laine", "wool"]) {
        Conductivity(if has(&["stud", "montant", "ossature"]) { 0.045 } else { 0.035 })
    } else if has(&["polyurethane panel", "panneau polyur"]) {
        // The foam of a sandwich panel, closed in by its sheets: 0.022 to 0.028 on makers' sheets.
        Conductivity(0.026)
    } else if has(&["steel sheet", "tôle"]) {
        // Steel; stainless insulates a little more, which nothing this thin shows.
        Conductivity(50.0)
    } else if has(&["eps", "polystyr", "pse"]) {
        Conductivity(0.038)
    } else if has(&["xps", "polyur", "pir", "pur"]) {
        Conductivity(0.029)
    } else if has(&["plaster", "plâtre", "platre", "ba13", "placo", "enduit intérieur"]) {
        Conductivity(0.25)
    } else if has(&["concrete block", "parpaing", "bloc béton", "bloc beton"]) {
        PerMm(0.23 / 200.0)
    } else if has(&["clay brick", "brique creuse", "monomur"]) {
        PerMm(0.39 / 200.0)
    } else if has(&["facing brick", "brique pleine", "brick", "brique"]) {
        Conductivity(0.9)
    } else if has(&["concrete", "béton", "beton"]) {
        Conductivity(2.0)
    } else if has(&["render", "enduit", "mortier"]) {
        Conductivity(1.0)
    } else if has(&["phenolic", "phénolique", "bakélis", "bakelis"]) {
        // Birch plywood under a phenolic film, on makers' sheets.
        Conductivity(0.17)
    } else if has(&["osb", "timber", "bois", "wood", "cladding", "bardage", "parquet", "laminate", "stratifi"]) {
        Conductivity(0.13)
    } else if has(&["stone", "pierre"]) {
        Conductivity(2.3)
    } else if has(&["bitum"]) {
        // Rules Th-Bât, « matériaux » (20 December 2017), § 2.7.3.2: felts and soaked sheets.
        Conductivity(0.23)
    } else if has(&["gravel", "gravier", "gravillon"]) {
        // The same, § 2.9.1.1: sand and gravel.
        Conductivity(2.0)
    } else if has(&["steel deck", "bac acier"]) {
        // The same, § 2.8: steel. The air in the ribs of the deck is not counted.
        Conductivity(50.0)
    } else if let Some(l) = floor_conductivity(&n) {
        Conductivity(l)
    } else if has(&["stud", "montant"]) {
        Conductivity(0.13)
    } else {
        return None;
    })
}

/// What layer `c` resists: by its typed λ, else by the insulant chosen, else by its name.
pub fn component_resistance(c: &crate::WallComponent) -> Option<LayerResistance> {
    use LayerResistance::*;
    if let Some(l) = c.lambda.filter(|l| l.is_finite() && *l > 0.0) {
        return Some(Conductivity(l));
    }
    match c.insulant {
        // Metal and timber studs cross what is between them: 0.010 more, as a layer named after its studs is counted.
        Some(kind) => Some(kind.lambda().map_or(Fixed(0.18), |l| Conductivity(if c.studs.is_some() { l + 0.010 } else { l }))),
        None => layer_resistance(&c.name),
    }
}

/// The U of a wall of `style`, W/(m².K): 1 / (Rsi + Σ e/λ + Rse), Rsi 0.13 and Rse 0.04 (horizontal flow), the layers from the inside face
/// (the last) outwards, up to a ventilated air gap (past which Rse is taken as Rsi). `None` when a layer's material is not known, or the
/// style is glazed.
pub fn wall_style_u(style: &crate::WallStyle) -> Option<f64> {
    if style.glazed_above_mm.is_some() || style.components.is_empty() {
        return None;
    }
    layers_u(style.components.iter().rev(), 0.13, 0.04)
}

/// The U of `layers` given from the inside out, `rsi` and `rse` being the still air at the two faces.
pub(crate) fn layers_u<'a>(layers: impl Iterator<Item = &'a crate::WallComponent>, rsi: f64, mut rse: f64) -> Option<f64> {
    let mut r = rsi;
    for c in layers {
        match component_resistance(c)? {
            LayerResistance::Conductivity(l) => r += c.thickness / 1000.0 / l,
            LayerResistance::Fixed(x) => r += x,
            LayerResistance::PerMm(x) => r += c.thickness * x,
            LayerResistance::Ventilated => {
                rse = rsi;
                break;
            }
        }
    }
    Some(1.0 / (r + rse))
}
