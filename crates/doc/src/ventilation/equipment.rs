//! Heating and cooling equipment seen from above: chillers, outdoor units (split, multi-split, Sky
//! Air, VRV) and indoor units (cassette, ducted, wall, ceiling, floor), each a block reference with
//! its generated outline, fans, service clearance and spec text, its parameters in extended data.
//!
//! Every value of an object is the user's to change (name, make and model, power, sizes, weight, number
//! of fans, clearance, connections); the library only fills them in from a model, by size or power.
//! The sizes of the standard models are plain numbers; the symbols are drawn here, in code.

use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, label_left, v3, xdata};
use crate::{Circle, EntityKind, Line, LwPolyline, RawTag, Result};

/// The registered application name of an equipment's extended data.
pub const EQUIPMENT_APP: &str = "CADCRAFT_EQUIP";
/// The layer of an equipment's outline and symbol; its service clearance is on its own layer.
pub const EQUIPMENT_LAYER: &str = "M-HVAC-EQUIP";
pub const EQUIPMENT_ZONE_LAYER: &str = "M-HVAC-EQUIP-ZONE";
/// The pieces of an equipment on its layer take the colour given to the equipment (ByBlock): the layer's while it is ByLayer.
pub(super) const EQUIPMENT_PIECE: &str = "M-HVAC-EQUIP|ByLayer|ByBlock";
const XDATA_FORMAT: &str = "EQUIP1";
/// Largest side of an equipment, mm.
pub const MAX_EQUIPMENT_MM: f64 = 100_000.0;
/// Most fans one equipment draws.
pub const MAX_EQUIPMENT_FANS: u32 = 32;
const MAX_TEXT_CHARS: usize = 64;

fn default_label_mm() -> f64 {
    100.0
}

/// What an equipment is: it sets how it is drawn from above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentKind {
    /// An air-cooled chiller or heat pump: fans in rows over the coil.
    #[default]
    Chiller,
    /// A VRV or VRF outdoor unit.
    VrfOutdoor,
    /// A split or multi-split outdoor unit.
    SplitOutdoor,
    /// An air/water heat pump in one casing outdoors: water pipes on it.
    HeatPumpMonobloc,
    /// The outdoor unit of an air/water heat pump in two parts: a refrigerant link to its indoor hydraulic module.
    HeatPumpSplit,
    /// A ceiling cassette.
    Cassette,
    /// A ducted unit (gainable).
    Ducted,
    /// A wall-mounted unit.
    WallUnit,
    /// A ceiling-suspended unit (plafonnier).
    CeilingUnit,
    /// A floor or console unit.
    FloorUnit,
    /// A cooling cabinet of a server room: in a row between racks, or along a wall.
    ServerCooler,
    /// A pool dehumidifier with duct connections (ducted, or an air handling unit of a pool hall).
    Dehumidifier,
    /// A small pool dehumidifier hung on a wall: no duct, it takes the air in at the bottom and blows it out at the top.
    DehumidifierWall,
    /// A computer rack hung on a wall (6 to 18 U).
    WallRack,
    /// A computer rack standing on the floor (24 to 47 U).
    FloorRack,
    /// The indoor hydraulic module of a heat pump, hung on a wall.
    HydroWall,
    /// The indoor hydraulic module of a heat pump standing on the floor, with the hot water tank built in.
    HydroFloor,
    /// A water radiator of steel panels, its back to a wall.
    Radiator,
    /// A towel rail.
    TowelRail,
    /// A radiator of columns, steel or cast iron.
    ColumnRadiator,
    /// An electric radiant panel, a convector and an electric towel rail, on a wall.
    RadiantPanel,
    Convector,
    ElectricTowelRail,
    /// A water unit heater (aérotherme), hung high on a wall or under a roof.
    UnitHeater,
    /// A warm air curtain over a door, electric or on water.
    AirCurtain,
    /// The manifold of the heated floors: a cabinet on a wall the loops leave from.
    Manifold,
    /// A cold room's compressor and condenser, outdoors, and the coil and fans under its ceiling.
    CondensingUnit,
    UnitCooler,
}

impl EquipmentKind {
    pub const ALL: [EquipmentKind; 28] = [
        EquipmentKind::Chiller,
        EquipmentKind::VrfOutdoor,
        EquipmentKind::SplitOutdoor,
        EquipmentKind::HeatPumpMonobloc,
        EquipmentKind::HeatPumpSplit,
        EquipmentKind::Cassette,
        EquipmentKind::Ducted,
        EquipmentKind::WallUnit,
        EquipmentKind::CeilingUnit,
        EquipmentKind::FloorUnit,
        EquipmentKind::ServerCooler,
        EquipmentKind::Dehumidifier,
        EquipmentKind::DehumidifierWall,
        EquipmentKind::WallRack,
        EquipmentKind::FloorRack,
        EquipmentKind::HydroWall,
        EquipmentKind::HydroFloor,
        EquipmentKind::Radiator,
        EquipmentKind::TowelRail,
        EquipmentKind::ColumnRadiator,
        EquipmentKind::RadiantPanel,
        EquipmentKind::Convector,
        EquipmentKind::ElectricTowelRail,
        EquipmentKind::UnitHeater,
        EquipmentKind::AirCurtain,
        EquipmentKind::Manifold,
        EquipmentKind::CondensingUnit,
        EquipmentKind::UnitCooler,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EquipmentKind::Chiller => "chiller",
            EquipmentKind::VrfOutdoor => "vrfOutdoor",
            EquipmentKind::SplitOutdoor => "splitOutdoor",
            EquipmentKind::HeatPumpMonobloc => "heatPumpMonobloc",
            EquipmentKind::HeatPumpSplit => "heatPumpSplit",
            EquipmentKind::Cassette => "cassette",
            EquipmentKind::Ducted => "ducted",
            EquipmentKind::WallUnit => "wallUnit",
            EquipmentKind::CeilingUnit => "ceilingUnit",
            EquipmentKind::FloorUnit => "floorUnit",
            EquipmentKind::ServerCooler => "serverCooler",
            EquipmentKind::Dehumidifier => "dehumidifier",
            EquipmentKind::DehumidifierWall => "dehumidifierWall",
            EquipmentKind::WallRack => "wallRack",
            EquipmentKind::FloorRack => "floorRack",
            EquipmentKind::HydroWall => "hydroWall",
            EquipmentKind::HydroFloor => "hydroFloor",
            EquipmentKind::Radiator => "radiator",
            EquipmentKind::TowelRail => "towelRail",
            EquipmentKind::ColumnRadiator => "columnRadiator",
            EquipmentKind::RadiantPanel => "radiantPanel",
            EquipmentKind::Convector => "convector",
            EquipmentKind::ElectricTowelRail => "electricTowelRail",
            EquipmentKind::UnitHeater => "unitHeater",
            EquipmentKind::AirCurtain => "airCurtain",
            EquipmentKind::Manifold => "manifold",
            EquipmentKind::CondensingUnit => "condensingUnit",
            EquipmentKind::UnitCooler => "unitCooler",
        }
    }

    pub fn parse(text: &str) -> Option<EquipmentKind> {
        let t: String = text.trim().to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        match t.as_str() {
            "chiller" | "chilleur" | "groupeeau" | "pac" | "pompeachaleur" => Some(EquipmentKind::Chiller),
            "vrfoutdoor" | "vrv" | "vrf" | "vrvoutdoor" | "groupevrv" => Some(EquipmentKind::VrfOutdoor),
            "splitoutdoor" | "split" | "multisplit" | "skyair" | "groupeexterieur" | "outdoor" => Some(EquipmentKind::SplitOutdoor),
            "heatpumpmonobloc" | "monobloc" | "pacmonobloc" => Some(EquipmentKind::HeatPumpMonobloc),
            "heatpumpsplit" | "bibloc" | "pacbibloc" => Some(EquipmentKind::HeatPumpSplit),
            "cassette" => Some(EquipmentKind::Cassette),
            "ducted" | "gainable" => Some(EquipmentKind::Ducted),
            "wallunit" | "wall" | "mural" | "murale" => Some(EquipmentKind::WallUnit),
            "ceilingunit" | "ceiling" | "plafonnier" => Some(EquipmentKind::CeilingUnit),
            "floorunit" | "floor" | "console" | "allege" => Some(EquipmentKind::FloorUnit),
            "servercooler" | "crac" | "crah" | "climatisationsalleserveur" | "armoireserveur" => Some(EquipmentKind::ServerCooler),
            "dehumidifier" | "deshumidificateur" | "deshumidificateurgainable" | "poolunit" => Some(EquipmentKind::Dehumidifier),
            "dehumidifierwall" | "deshumidificateurmural" => Some(EquipmentKind::DehumidifierWall),
            "wallrack" | "baiemurale" | "rackmural" => Some(EquipmentKind::WallRack),
            "floorrack" | "baieausol" | "baiesol" | "rack" | "baie" => Some(EquipmentKind::FloorRack),
            "hydrowall" | "modulehydraulique" | "modulehydrauliquemural" | "hydraulicmodule" => Some(EquipmentKind::HydroWall),
            "hydrofloor" | "modulehydrauliqueausol" | "modulehydrauliquesol" | "hydraulicmodulewithtank" => Some(EquipmentKind::HydroFloor),
            "radiator" | "radiateur" | "panelradiator" => Some(EquipmentKind::Radiator),
            "towelrail" | "secheserviettes" => Some(EquipmentKind::TowelRail),
            "columnradiator" | "radiateurcolonnes" | "radiateurfonte" | "fonte" => Some(EquipmentKind::ColumnRadiator),
            "radiantpanel" | "panneaurayonnant" => Some(EquipmentKind::RadiantPanel),
            "convector" | "convecteur" => Some(EquipmentKind::Convector),
            "electrictowelrail" | "secheservietteselectrique" => Some(EquipmentKind::ElectricTowelRail),
            "unitheater" | "aerotherme" => Some(EquipmentKind::UnitHeater),
            "aircurtain" | "rideaudair" | "rideaudairchaud" => Some(EquipmentKind::AirCurtain),
            "manifold" | "collecteur" | "floormanifold" => Some(EquipmentKind::Manifold),
            "condensingunit" | "groupefroid" | "groupedecondensation" => Some(EquipmentKind::CondensingUnit),
            "unitcooler" | "evaporateur" | "evaporator" => Some(EquipmentKind::UnitCooler),
            _ => None,
        }
    }

    /// Whether the unit stands outdoors (fans over a coil, a service clearance all round).
    pub fn is_outdoor(self) -> bool {
        self.is_refrigerant_outdoor() || self.is_water_outdoor() || self == EquipmentKind::CondensingUnit
    }

    /// Whether it stands outdoors with refrigerant pipes on it: the head of a comfort cooling system (a cold room's follows other rules).
    pub fn is_refrigerant_outdoor(self) -> bool {
        matches!(self, EquipmentKind::VrfOutdoor | EquipmentKind::SplitOutdoor | EquipmentKind::HeatPumpSplit)
    }

    /// Whether it stands outdoors with water pipes on it.
    pub fn is_water_outdoor(self) -> bool {
        matches!(self, EquipmentKind::Chiller | EquipmentKind::HeatPumpMonobloc)
    }

    /// Whether duct connections can be given to the unit and ducts laid on its sides (the air goes across it).
    pub fn takes_ducts(self) -> bool {
        matches!(self, EquipmentKind::Ducted | EquipmentKind::Dehumidifier)
    }

    /// Whether it is a radiator: its back against a wall, hot water through it.
    pub fn is_radiator(self) -> bool {
        matches!(self, EquipmentKind::Radiator | EquipmentKind::TowelRail | EquipmentKind::ColumnRadiator)
    }

    /// Whether it is a computer rack, which the Electricity tab offers (the others are in the HVAC tab).
    pub fn is_rack(self) -> bool {
        matches!(self, EquipmentKind::WallRack | EquipmentKind::FloorRack)
    }

    /// The altitude of the underside a new equipment of the kind starts with, mm, which can be changed: a cassette 2.50 m, a wall unit and a ceiling unit
    /// 2.00 m, a ducted unit 2.70 m, a console on the floor; none for the units that stand outdoors.
    pub fn default_bottom_mm(self) -> Option<f64> {
        match self {
            EquipmentKind::Cassette => Some(2500.0),
            EquipmentKind::WallUnit | EquipmentKind::CeilingUnit | EquipmentKind::UnitCooler => Some(2000.0),
            EquipmentKind::Ducted => Some(2700.0),
            EquipmentKind::FloorUnit
            | EquipmentKind::ServerCooler
            | EquipmentKind::Dehumidifier
            | EquipmentKind::FloorRack
            | EquipmentKind::HydroFloor => Some(0.0),
            EquipmentKind::HydroWall => Some(1000.0),
            EquipmentKind::Radiator | EquipmentKind::ColumnRadiator | EquipmentKind::RadiantPanel | EquipmentKind::Convector => Some(150.0),
            EquipmentKind::TowelRail | EquipmentKind::ElectricTowelRail => Some(600.0),
            EquipmentKind::UnitHeater => Some(2500.0),
            EquipmentKind::AirCurtain => Some(2200.0),
            EquipmentKind::Manifold => Some(400.0),
            EquipmentKind::DehumidifierWall => Some(1500.0),
            EquipmentKind::WallRack => Some(1200.0),
            EquipmentKind::Chiller
            | EquipmentKind::VrfOutdoor
            | EquipmentKind::SplitOutdoor
            | EquipmentKind::HeatPumpMonobloc
            | EquipmentKind::HeatPumpSplit
            | EquipmentKind::CondensingUnit => None,
        }
    }

    /// The service clearance a new equipment of the kind starts with, mm.
    pub fn default_clearance_mm(self) -> f64 {
        match self {
            EquipmentKind::Chiller => 1000.0,
            k if k.is_outdoor() => 500.0,
            _ => 0.0,
        }
    }
}

/// A model of the library: the values an equipment takes when it is chosen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquipmentModel {
    pub name: String,
    pub kind: EquipmentKind,
    /// Free text; empty in the library.
    pub reference: String,
    /// Nominal cooling power, kW (CV for a VRV outdoor unit), and heating power, kW, for a heat pump.
    pub capacity_kw: Option<f64>,
    pub heating_kw: Option<f64>,
    /// What an electric heater draws, kW.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electric_kw: Option<f64>,
    /// Length (along the block's x axis), width (its y axis) and height, mm.
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub weight_kg: Option<f64>,
    pub fans: u32,
    /// Connections, free text ("Victaulic 5\"", "1/4 - 3/8").
    pub connections: String,
    /// A fan coil: its water side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<super::WaterCoil>,
    /// The air it moves, m³/h, and the one noise figure its sheet gives, dB(A).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air_m3h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_dba: Option<f64>,
}

/// One duct connection of a ducted unit: on its back side (+y of the block) the air comes in (the return), on its front side (-y) it goes out (the supply), across
/// the unit, as the unit's air goes through it; its size and where it is along that side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AirPort {
    /// Whether the air comes into the unit by it (the back side) or goes out (the front side).
    pub inlet: bool,
    /// A round diameter or a rectangle: the opening, drawn as wide as the duct's width in plan.
    pub size: super::RiserSize,
    /// Where its centre is along the side, mm from the middle of the unit (along its length). Drawings made when the connections were on the ends
    /// kept this as `yMm`.
    #[serde(alias = "yMm")]
    pub along_mm: f64,
}

/// The depth of the plenums a new ducted unit has on its two connection sides, mm, and the most.
pub const DEFAULT_PLENUM_MM: f64 = 200.0;
pub const MAX_PLENUM_MM: f64 = 1500.0;

/// Most duct connections a unit has.
pub const MAX_AIR_PORTS: usize = 16;

/// An equipment: what its block reference keeps to regenerate it. It is centred on the block's origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquipmentParams {
    pub name: String,
    #[serde(default)]
    pub kind: EquipmentKind,
    /// The library model it was made from, or empty (an equipment is never tied to it).
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub reference: String,
    /// The cooling power, kW, but CV (horse power) for a VRV outdoor unit, as its name says: never to be compared with a load.
    #[serde(default)]
    pub capacity_kw: Option<f64>,
    #[serde(default)]
    pub heating_kw: Option<f64>,
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    #[serde(default)]
    pub weight_kg: Option<f64>,
    #[serde(default)]
    pub fans: u32,
    /// The service zone drawn round the equipment, mm; 0 for none.
    #[serde(default)]
    pub clearance_mm: f64,
    #[serde(default)]
    pub connections: String,
    /// The duct connections of a ducted unit, each with its size and its side (empty: one of each, as the kind draws them).
    #[serde(default)]
    pub air_ports: Vec<AirPort>,
    /// A ducted unit: the depth of the plenum drawn on each of its two connection sides, mm (0: none, the connections on the unit). Its connections
    /// (the spigots and their sizes) are on the plenum's outer face.
    #[serde(default)]
    pub plenum_mm: f64,
    /// The electrical power the equipment draws, kW, and the circuit that feeds it (see [`super::elec`]).
    #[serde(default)]
    pub electric_kw: Option<f64>,
    #[serde(default)]
    pub circuit: String,
    /// The address of the unit (an indoor unit's address on its refrigerant or communication line), written beside it when `show_address`.
    #[serde(default)]
    pub address: String,
    #[serde(default = "super::yes")]
    pub show_address: bool,
    /// Whether the size ("Dim. 1400x800x245H") is written beside the equipment.
    #[serde(default = "super::yes")]
    pub show_size: bool,
    /// The refrigerant of the system the unit is the outdoor unit of ("R410A"), and the charge of that system, kg (from the manufacturer's data): the charge
    /// is checked against the volume of the rooms the system serves.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refrigerant: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_kg: Option<f64>,
    /// A radiator: how it is connected and what its catalogue power is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radiator: Option<super::RadiatorFit>,
    /// A fan coil: its water side (none: fed with refrigerant, or not said).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<super::WaterCoil>,
    /// The air it moves, m³/h, and the one noise figure its sheet gives, dB(A): written down, not used by the noise calculation, which needs eight bands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air_m3h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_dba: Option<f64>,
    /// The loops a manifold has outlets for; 0 for anything else.
    #[serde(default, skip_serializing_if = "no_outlets")]
    pub outlets: u32,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    /// The altitude of the underside of the element, mm above the drawing's zero, when it is given: written beside it ("Ai:2.50") and kept for the takeoff.
    #[serde(default)]
    pub bottom_mm: Option<f64>,
    /// What it stands on, laid on a roof; none on the ground, hung or on a wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<super::UnitStand>,
    #[serde(default)]
    pub units: HvacUnits,
}

fn no_outlets(n: &u32) -> bool {
    *n == 0
}

/// The most loops of a manifold.
pub const MAX_MANIFOLD_OUTLETS: u32 = 200;
const OUTLET_MM: f64 = 100.0;
const MANIFOLD_ENDS_MM: f64 = 200.0;

/// The width of the cabinet of a manifold of `outlets` loops, mm: each loop's two tubes, and the valves at its ends.
pub fn manifold_length_mm(outlets: u32) -> f64 {
    MANIFOLD_ENDS_MM + OUTLET_MM * f64::from(outlets.clamp(2, MAX_MANIFOLD_OUTLETS))
}

fn manifold_outlets(length_mm: f64) -> u32 {
    ((length_mm - MANIFOLD_ENDS_MM) / OUTLET_MM).round().clamp(2.0, f64::from(MAX_MANIFOLD_OUTLETS)) as u32
}

/// The manifolds of the library.
fn manifolds() -> Vec<EquipmentModel> {
    [2u32, 3, 4, 5, 6, 7, 8, 9, 10, 12]
        .into_iter()
        .map(|n| EquipmentModel {
            name: format!("Manifold {n} loops"),
            kind: EquipmentKind::Manifold,
            reference: String::new(),
            capacity_kw: None,
            heating_kw: None,
            electric_kw: None,
            length_mm: manifold_length_mm(n),
            width_mm: super::floor_layout::MANIFOLD_DEPTH_MM,
            height_mm: 700.0,
            weight_kg: None,
            fans: 0,
            connections: String::new(),
            water: None,
            air_m3h: None,
            noise_dba: None,
        })
        .collect()
}

fn text_ok(t: &str) -> bool {
    t.chars().count() <= MAX_TEXT_CHARS && !t.chars().any(char::is_control)
}

impl EquipmentParams {
    /// A new equipment of `model`, its values the model's.
    pub fn from_model(m: &EquipmentModel, name: &str, units: HvacUnits) -> EquipmentParams {
        EquipmentParams {
            name: name.to_string(),
            kind: m.kind,
            model: m.name.clone(),
            reference: m.reference.clone(),
            capacity_kw: m.capacity_kw,
            heating_kw: m.heating_kw,
            length_mm: m.length_mm,
            width_mm: m.width_mm,
            height_mm: m.height_mm,
            weight_kg: m.weight_kg,
            fans: m.fans,
            clearance_mm: m.kind.default_clearance_mm(),
            connections: m.connections.clone(),
            air_ports: Vec::new(),
            plenum_mm: if m.kind == EquipmentKind::Ducted { DEFAULT_PLENUM_MM } else { 0.0 },
            bottom_mm: m.kind.default_bottom_mm(),
            stand: None,
            electric_kw: m.electric_kw,
            circuit: String::new(),
            address: String::new(),
            show_address: true,
            show_size: true,
            refrigerant: String::new(),
            charge_kg: None,
            radiator: m.kind.is_radiator().then(|| super::RadiatorFit::of(m.heating_kw, m.height_mm)),
            water: m.water,
            air_m3h: m.air_m3h,
            noise_dba: m.noise_dba,
            outlets: if m.kind == EquipmentKind::Manifold { manifold_outlets(m.length_mm) } else { 0 },
            label_height_mm: 100.0,
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.charge_kg.is_some_and(|c| !(c.is_finite() && c > 0.0 && c <= 100_000.0)) {
            return Err(invalid("The refrigerant charge is above 0 and at most 100000 kg."));
        }
        if self.refrigerant.chars().count() > 32 {
            return Err(invalid("The refrigerant is named in 32 characters at most."));
        }
        if let Some(r) = &self.radiator {
            r.validate()?;
        }
        if let Some(c) = &self.water {
            c.validate()?;
        }
        check_name("equipment", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        let side = |v: f64| v.is_finite() && (50.0..=MAX_EQUIPMENT_MM).contains(&v);
        if !(side(self.length_mm) && side(self.width_mm) && side(self.height_mm)) {
            return Err(invalid(format!("An equipment's sizes are 50 to {MAX_EQUIPMENT_MM} mm.")));
        }
        super::check_circuit_name(&self.circuit, true)?;
        super::check_circuit_name(&self.address, true)?;
        if self.electric_kw.is_some_and(|v| !(v.is_finite() && (0.0..=1.0e5).contains(&v))) {
            return Err(invalid("An equipment's electrical power is 0 or more kW."));
        }
        let power = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0 && v <= 1.0e5);
        if !(power(self.capacity_kw) && power(self.heating_kw)) {
            return Err(invalid("An equipment's power is more than 0 and at most 100 000 kW."));
        }
        if self.weight_kg.is_some_and(|w| !(w.is_finite() && w > 0.0 && w <= 1.0e7)) {
            return Err(invalid("An equipment's weight is more than 0 and at most 10 000 000 kg."));
        }
        if self.air_m3h.is_some_and(|v| !(v.is_finite() && v > 0.0 && v <= 1.0e6)) {
            return Err(invalid("An equipment's air flow is more than 0 and at most 1 000 000 m³/h."));
        }
        if self.noise_dba.is_some_and(|v| !(v.is_finite() && (0.0..=150.0).contains(&v))) {
            return Err(invalid("An equipment's noise is 0 to 150 dB(A)."));
        }
        if self.fans > MAX_EQUIPMENT_FANS {
            return Err(invalid(format!("An equipment has at most {MAX_EQUIPMENT_FANS} fans.")));
        }
        if !(self.plenum_mm.is_finite() && (0.0..=MAX_PLENUM_MM).contains(&self.plenum_mm)) {
            return Err(invalid(format!("A plenum is 0 to {MAX_PLENUM_MM} mm deep.")));
        }
        if !(self.clearance_mm.is_finite() && (0.0..=10_000.0).contains(&self.clearance_mm)) {
            return Err(invalid("The service clearance is 0 to 10 000 mm."));
        }
        super::check_altitude(self.bottom_mm)?;
        self.stand.map_or(Ok(()), |s| s.validate())?;
        if self.air_ports.len() > MAX_AIR_PORTS {
            return Err(invalid(format!("A unit has at most {MAX_AIR_PORTS} duct connections.")));
        }
        for p in &self.air_ports {
            p.size.validate()?;
            if !(p.along_mm.is_finite() && p.along_mm.abs() <= MAX_EQUIPMENT_MM) {
                return Err(invalid("A duct connection is on the unit's side."));
            }
        }
        if !(text_ok(&self.model) && text_ok(&self.reference) && text_ok(&self.connections)) {
            return Err(invalid(format!(
                "The model, reference and connections have at most {MAX_TEXT_CHARS} characters, without control characters."
            )));
        }
        Ok(())
    }

    /// The sizes of the connections on one side: the ones the air comes in by (`inlet`, the back side) or goes out by (the front side).
    pub fn air_sizes(&self, inlet: bool) -> Vec<super::RiserSize> {
        self.air_ports.iter().filter(|p| p.inlet == inlet).map(|p| p.size).collect()
    }

    /// Gives the unit these connections, spread evenly along each long side (the length of the unit).
    pub fn set_air_ports(&mut self, inlets: &[super::RiserSize], outlets: &[super::RiserSize]) {
        let along = self.length_mm;
        let side = |sizes: &[super::RiserSize], inlet: bool| {
            let n = sizes.len();
            sizes
                .iter()
                .enumerate()
                .map(move |(i, size)| AirPort { inlet, size: *size, along_mm: -along / 2.0 + (i as f64 + 0.5) * along / n.max(1) as f64 })
                .collect::<Vec<_>>()
        };
        self.air_ports = [side(inlets, true), side(outlets, false)].concat();
    }

    /// The depth of its plenums, drawing units (0 for a unit that takes no ducts).
    pub fn plenum(&self) -> f64 {
        if self.kind.takes_ducts() { self.units.to_units(self.plenum_mm) } else { 0.0 }
    }

    /// How far a connection stands out of the side of the unit, drawing units.
    pub(crate) fn collar_depth(&self) -> f64 {
        let (hl, hw) = (self.units.to_units(self.length_mm) / 2.0, self.units.to_units(self.width_mm) / 2.0);
        0.12 * hl.min(hw) * 2.0
    }

    /// Where each duct connection ends, in the block's coordinates, whether the air comes in by it, and its size: the end of the collar a duct starts on.
    /// A unit with none given has one of each, as the kind draws them (unsized).
    pub fn air_port_tips(&self) -> Vec<(Vec2, bool, Option<super::RiserSize>)> {
        let (hw, depth) = (self.units.to_units(self.width_mm) / 2.0 + self.plenum(), self.collar_depth());
        self.air_ports
            .iter()
            .map(|p| (Vec2::new(self.units.to_units(p.along_mm), if p.inlet { hw + depth } else { -hw - depth }), p.inlet, Some(p.size)))
            .collect()
    }

    /// How wide each connection is drawn, drawing units: its size, less where the neighbours on its side would touch (a unit can take more connections than fit
    /// side by side at their full size).
    fn drawn_half_widths(&self) -> Vec<f64> {
        let u = |mm: f64| self.units.to_units(mm);
        let hl = u(self.length_mm) / 2.0;
        self.air_ports
            .iter()
            .map(|p| {
                let (at, full) = (u(p.along_mm), u(p.size.width_mm()) / 2.0);
                // The room each side leaves: half the distance to the nearest neighbour of its side, less a small gap.
                let room = self
                    .air_ports
                    .iter()
                    .filter(|o| o.inlet == p.inlet && !std::ptr::eq(*o, p))
                    .map(|o| (u(o.along_mm) - at).abs() / 2.0)
                    .fold(f64::MAX, f64::min);
                full.min((room - u(2.0)).max(u(10.0))).min(hl)
            })
            .collect()
    }

    /// The spec lines written beside the equipment: the reference, "Dim. LxPxH" (length x width x
    /// height), the weight, the connections; only what is known.
    pub fn spec_lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        if !self.reference.trim().is_empty() {
            v.push(self.reference.trim().to_string());
        }
        if self.show_size {
            v.push(format!("Dim. {:.0}x{:.0}x{:.0}H", self.length_mm, self.width_mm, self.height_mm));
        }
        if let Some(c) = self.water.filter(|_| self.show_size) {
            v.push(c.label());
        }
        if let Some(w) = self.weight_kg {
            v.push(format!("Poids {w:.0}kg"));
        }
        if let Some(t) = super::altitude_tag(self.bottom_mm) {
            v.push(t);
        }
        if !self.connections.trim().is_empty() {
            v.push(self.connections.trim().to_string());
        }
        v
    }

    /// The text under the equipment: its name and its power.
    pub fn text(&self) -> String {
        let mut t = self.name.clone();
        // The power in kW, or in CV for a VRV outdoor unit, whose name already says it when it came from the library.
        let unit = if self.kind == EquipmentKind::VrfOutdoor { "CV" } else { "kW" };
        if !self.name.contains(unit) {
            match (self.capacity_kw, self.heating_kw) {
                (Some(c), Some(h)) => t.push_str(&format!(" {c} / {h} {unit}")),
                (Some(c), None) => t.push_str(&format!(" {c} {unit}")),
                (None, Some(h)) => t.push_str(&format!(" {h} {unit}")),
                (None, None) => {}
            }
        }
        t
    }

    /// The outline, the symbol of its kind, the service clearance and the text.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |mm: f64| self.units.to_units(mm);
        let (hl, hw) = (u(self.length_mm) / 2.0, u(self.width_mm) / 2.0);
        let h = u(self.label_height_mm);
        let casing = polyline(EQUIPMENT_PIECE, rect_points(hl, hw), true);
        let mut pieces = if self.blows_forward() { Vec::new() } else { vec![casing] };
        let line = |a: Vec2, b: Vec2| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
        match self.kind {
            _ if self.blows_forward() => pieces.extend(super::outdoor_units::forward_symbol(self, hl, hw)),
            EquipmentKind::Chiller
            | EquipmentKind::VrfOutdoor
            | EquipmentKind::SplitOutdoor
            | EquipmentKind::HeatPumpMonobloc
            | EquipmentKind::HeatPumpSplit => {
                // Fans in one row, or two over a wide unit: a circle crossed by two diameters.
                let n = self.fans as usize;
                let rows = if n >= 4 && self.width_mm >= 1600.0 { 2 } else { 1 };
                let cols = n.div_ceil(rows).max(1);
                let d = 0.8 * (2.0 * hl / cols as f64).min(2.0 * hw / rows as f64);
                for i in 0..n {
                    let (row, col) = (i / cols, i % cols);
                    let c = Vec2::new(-hl + (col as f64 + 0.5) * 2.0 * hl / cols as f64, hw - (row as f64 + 0.5) * 2.0 * hw / rows as f64);
                    pieces.push(HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Circle(Circle { center: v3(c), radius: d / 2.0 }) });
                    let r = d / 2.0 * std::f64::consts::FRAC_1_SQRT_2;
                    pieces.push(line(c + Vec2::new(-r, -r), c + Vec2::new(r, r)));
                    pieces.push(line(c + Vec2::new(-r, r), c + Vec2::new(r, -r)));
                }
            }
            EquipmentKind::Cassette => pieces.extend(cassette_details(hl, hw, &u)),
            EquipmentKind::Ducted | EquipmentKind::Dehumidifier => {
                // The air goes across the unit, along its width: it comes in by the back (+y) and goes out by the front (-y), as the arrow shows. The
                // connections are on those two long sides, the ones given each as wide as its duct (less where its neighbours would touch); else a supply
                // flange along the front and a wider return flange along the back.
                let depth = self.collar_depth();
                // The plenums, as long as the unit, on its two connection sides: the connections are on their outer faces.
                let plenum = self.plenum();
                if plenum > 0.0 {
                    for y in [hw + plenum / 2.0, -hw - plenum / 2.0] {
                        pieces.push(polyline(EQUIPMENT_PIECE, rect_points_at(0.0, y, hl, plenum / 2.0), true));
                    }
                }
                if self.kind == EquipmentKind::Ducted {
                    pieces.extend(ducted_details(hl, hw, &u));
                }
                let face = hw + plenum;
                if self.air_ports.is_empty() {
                    pieces.push(polyline(EQUIPMENT_PIECE, rect_points_at(0.0, -face - depth / 2.0, 0.4 * hl, depth / 2.0), true));
                    pieces.push(polyline(EQUIPMENT_PIECE, rect_points_at(0.0, face + depth / 2.0, 0.55 * hl, depth / 2.0), true));
                }
                for (p, half) in self.air_ports.iter().zip(self.drawn_half_widths()) {
                    let cy = if p.inlet { face + depth / 2.0 } else { -face - depth / 2.0 };
                    pieces.push(polyline(EQUIPMENT_PIECE, rect_points_at(u(p.along_mm), cy, half, depth / 2.0), true));
                }
                let wing = 0.2 * hw.min(hl);
                let (from, to) = (Vec2::new(0.0, 0.5 * hw), Vec2::new(0.0, -0.5 * hw));
                pieces.extend([line(from, to), line(to, to + Vec2::new(-0.6 * wing, wing)), line(to, to + Vec2::new(0.6 * wing, wing))]);
                if self.kind == EquipmentKind::Dehumidifier {
                    // The compressor, beside the air path.
                    pieces.push(HvacPiece {
                        layer: EQUIPMENT_PIECE,
                        kind: EntityKind::Circle(Circle { center: v3(Vec2::new(0.6 * hl, 0.0)), radius: 0.22 * hw.min(hl) }),
                    });
                }
            }
            EquipmentKind::ServerCooler => {
                // The grille along the front, and an arrow for each fan, the air going out by the front (-y).
                for k in [0.55, 0.68, 0.81] {
                    pieces.push(line(Vec2::new(-0.85 * hl, -hw * k), Vec2::new(0.85 * hl, -hw * k)));
                }
                let n = self.fans.clamp(1, 8) as f64;
                let wing = 0.2 * hw.min(hl / n);
                for i in 0..n as usize {
                    let x = -hl + (i as f64 + 0.5) * 2.0 * hl / n;
                    let (from, to) = (Vec2::new(x, 0.3 * hw), Vec2::new(x, -0.35 * hw));
                    pieces.extend([line(from, to), line(to, to + Vec2::new(-0.6 * wing, wing)), line(to, to + Vec2::new(0.6 * wing, wing))]);
                }
            }
            EquipmentKind::WallRack | EquipmentKind::FloorRack => {
                // The 19 inch mounting rails, and the front door shown opened a quarter turn: its swing is the room to leave in front.
                for sx in [-0.78, 0.78] {
                    pieces.push(line(Vec2::new(sx * hl, -0.7 * hw), Vec2::new(sx * hl, 0.7 * hw)));
                }
                let (hinge, r) = (Vec2::new(-hl, -hw), 2.0 * hl);
                let arc = (0..=8).map(|k| hinge + Vec2::from_angle(-(k as f64) / 8.0 * std::f64::consts::FRAC_PI_2) * r).collect();
                pieces.push(polyline(EQUIPMENT_PIECE, arc, false));
                pieces.push(line(hinge, hinge + Vec2::new(0.0, -r)));
                if self.kind == EquipmentKind::FloorRack {
                    // The fan unit and the cable entry on its roof.
                    pieces.push(HvacPiece {
                        layer: EQUIPMENT_PIECE,
                        kind: EntityKind::Circle(Circle { center: v3(Vec2::new(0.0, 0.3 * hw)), radius: 0.25 * hl.min(hw) }),
                    });
                }
            }
            EquipmentKind::HydroWall | EquipmentKind::HydroFloor => {
                // The hydraulic casing; its pipe connections come out at the bottom, on the front.
                if self.kind == EquipmentKind::HydroWall {
                    pieces.push(line(Vec2::new(-0.9 * hl, 0.7 * hw), Vec2::new(0.9 * hl, 0.7 * hw)));
                    for k in 0..4 {
                        let x = (-0.6 + 0.4 * k as f64) * hl;
                        pieces.push(HvacPiece {
                            layer: EQUIPMENT_PIECE,
                            kind: EntityKind::Circle(Circle { center: v3(Vec2::new(x, -0.55 * hw)), radius: 0.07 * hl.min(hw) }),
                        });
                    }
                } else {
                    // The hot water tank, round, in front; the hydraulic part behind it.
                    pieces.push(HvacPiece {
                        layer: EQUIPMENT_PIECE,
                        kind: EntityKind::Circle(Circle { center: v3(Vec2::new(0.0, -0.2 * hw)), radius: 0.62 * hl.min(hw) }),
                    });
                    pieces.push(polyline(EQUIPMENT_PIECE, rect_points_at(0.0, 0.72 * hw, 0.7 * hl, 0.2 * hw), true));
                }
            }
            EquipmentKind::Radiator | EquipmentKind::TowelRail | EquipmentKind::ColumnRadiator => {
                pieces.extend(super::radiators::symbol(self.kind, hl, hw, u(60.0)));
            }
            EquipmentKind::RadiantPanel
            | EquipmentKind::Convector
            | EquipmentKind::ElectricTowelRail
            | EquipmentKind::UnitHeater
            | EquipmentKind::AirCurtain => pieces.extend(super::heaters::symbol(self.kind, hl, hw)),
            EquipmentKind::CondensingUnit | EquipmentKind::UnitCooler => {
                pieces.extend(super::cold_units::symbol(self.kind, hl, hw, self.fans));
            }
            EquipmentKind::Manifold => {
                // Its two bars, and an outlet of each for every loop.
                for y in [0.35 * hw, -0.25 * hw] {
                    pieces.push(line(Vec2::new(-0.92 * hl, y), Vec2::new(0.92 * hl, y)));
                }
                let n = self.outlets.clamp(1, MAX_MANIFOLD_OUTLETS);
                for k in 0..n {
                    let x = (f64::from(k) - f64::from(n - 1) / 2.0) * u(OUTLET_MM);
                    let half = u(OUTLET_MM) / 4.0;
                    pieces.push(line(Vec2::new(x - half, 0.35 * hw), Vec2::new(x - half, -hw)));
                    pieces.push(line(Vec2::new(x + half, -0.25 * hw), Vec2::new(x + half, -hw)));
                }
            }
            EquipmentKind::DehumidifierWall => {
                // Against the wall (the back, +y): a plate, and the curved front of the casing.
                pieces.push(line(Vec2::new(-0.9 * hl, 0.6 * hw), Vec2::new(0.9 * hl, 0.6 * hw)));
                let front = (0..=12)
                    .map(|k| {
                        let x = -0.9 * hl + 1.8 * hl * k as f64 / 12.0;
                        Vec2::new(x, -hw * (0.2 + 0.7 * (1.0 - (x / hl).powi(2))))
                    })
                    .collect();
                pieces.push(polyline(EQUIPMENT_PIECE, front, false));
            }
            EquipmentKind::WallUnit | EquipmentKind::CeilingUnit | EquipmentKind::FloorUnit => {
                // The air outlet: lines along the front, an arrow out of it; a ceiling unit also shows its fan.
                for k in [-0.55, 0.0, 0.55] {
                    pieces.push(line(Vec2::new(-0.8 * hl, hw * (0.55 + 0.3 * k)), Vec2::new(0.8 * hl, hw * (0.55 + 0.3 * k))));
                }
                let (from, to) = (Vec2::new(0.0, -hw), Vec2::new(0.0, -hw - 0.9 * hw.max(h)));
                pieces.extend([
                    line(from, to),
                    line(to, to + Vec2::new(-0.2 * hw.max(h), 0.3 * hw.max(h))),
                    line(to, to + Vec2::new(0.2 * hw.max(h), 0.3 * hw.max(h))),
                ]);
                if self.kind == EquipmentKind::CeilingUnit {
                    pieces.push(HvacPiece {
                        layer: EQUIPMENT_PIECE,
                        kind: EntityKind::Circle(Circle { center: v3(Vec2::new(-0.5 * hl, 0.0)), radius: 0.35 * hw }),
                    });
                }
            }
        }
        // The service clearance, dashed so it is not taken for the equipment.
        if self.clearance_mm > 0.0 {
            let c = u(self.clearance_mm);
            let (zl, zw) = (hl + c, hw + c);
            let (dash, gap) = (u(250.0), u(150.0));
            for (a, b) in [
                (Vec2::new(-zl, -zw), Vec2::new(zl, -zw)),
                (Vec2::new(zl, -zw), Vec2::new(zl, zw)),
                (Vec2::new(zl, zw), Vec2::new(-zl, zw)),
                (Vec2::new(-zl, zw), Vec2::new(-zl, -zw)),
            ] {
                let (len, dir) = (a.dist(b), (b - a).normalized());
                let step = (dash + gap).max(1e-9);
                let count = ((len / step).ceil() as usize).min(2_000);
                for k in 0..count {
                    let s = k as f64 * step;
                    pieces.push(HvacPiece {
                        layer: EQUIPMENT_ZONE_LAYER,
                        kind: EntityKind::Line(Line { a: v3(a + dir * s), b: v3(a + dir * (s + dash).min(len)) }),
                    });
                }
            }
        }
        let (size, stand) = ((self.length_mm, self.width_mm), self.stand.filter(|_| self.kind.takes_stand()));
        pieces.extend(stand.iter().flat_map(|s| s.pieces(size, self.units)));
        // The name and power below; the spec lines to the right.
        let zone = u(self.clearance_mm.max(stand.map_or(0.0, |s| s.beyond_mm(size))));
        // A unit with an air outlet draws its arrow under it: the text goes below the arrow.
        let arrow = match self.kind {
            // The air its fans blow out of the front, past the service clearance when there is none to hold it.
            _ if self.blows_forward() => (super::outdoor_units::arrow_length(hw) - zone).max(0.0),
            EquipmentKind::WallUnit | EquipmentKind::CeilingUnit | EquipmentKind::FloorUnit => 1.1 * hw.max(h),
            // The supply connections are on the front side: the text goes below them.
            EquipmentKind::Ducted | EquipmentKind::Dehumidifier => self.plenum() + self.collar_depth(),
            // The air its fans blow out.
            EquipmentKind::CondensingUnit | EquipmentKind::UnitCooler => 0.7 * hw,
            // The door of a rack swings out in front of it.
            EquipmentKind::WallRack | EquipmentKind::FloorRack => 2.0 * hl,
            _ => 0.0,
        };
        pieces.push(HvacPiece {
            layer: EQUIPMENT_PIECE,
            kind: label(
                Vec2::new(0.0, -hw - zone - arrow - 1.2 * h),
                h,
                format!("{}{}", self.text(), super::address_suffix(&self.address, self.show_address)),
            ),
        });
        let x = hl + zone + 2.0 * h;
        for (i, t) in self.spec_lines().into_iter().enumerate() {
            pieces.push(HvacPiece { layer: EQUIPMENT_PIECE, kind: label_left(Vec2::new(x, hw - (i as f64) * 1.6 * h - h), h, t) });
        }
        Ok(pieces)
    }

    /// The equipment as it will look at `at`, turned `rotation` radians; empty when it can't be drawn.
    pub fn preview(&self, at: Vec2, rotation: f64) -> Vec<crate::Entity> {
        self.generate().map(|p| super::preview_entities(p, at, rotation)).unwrap_or_default()
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(EQUIPMENT_APP, XDATA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<EquipmentParams> {
        let p: EquipmentParams = xdata::from_xdata(EQUIPMENT_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

fn rect_points(hl: f64, hw: f64) -> Vec<Vec2> {
    rect_points_at(0.0, 0.0, hl, hw)
}

/// The four sides of a rectangle, as lines (not a closed outline: a closed one reads as a connection or a casing).
fn outline_lines(cx: f64, cy: f64, hx: f64, hy: f64) -> Vec<HvacPiece> {
    let p = rect_points_at(cx, cy, hx, hy);
    (0..4).map(|k| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(p[k]), b: v3(p[(k + 1) % 4]) }) }).collect()
}

/// What shows a cassette is one, drawn in lines on its panel (the casing's square): an outlet slot along each side, the suction grille in the middle with its
/// grid, and the box of its refrigerant and drain connections against one side.
fn cassette_details(hl: f64, hw: f64, u: &dyn Fn(f64) -> f64) -> Vec<HvacPiece> {
    let line = |a: Vec2, b: Vec2| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
    let mut v = Vec::new();
    // The four outlet slots, a little in from the edge of the panel.
    let (slot_in, slot_half) = (0.8 * hw.min(hl), 0.04 * hw.min(hl));
    v.extend(outline_lines(0.0, slot_in, 0.6 * hl, slot_half));
    v.extend(outline_lines(0.0, -slot_in, 0.6 * hl, slot_half));
    v.extend(outline_lines(slot_in * hl / hw.min(hl), 0.0, slot_half, 0.6 * hw));
    v.extend(outline_lines(-slot_in * hl / hw.min(hl), 0.0, slot_half, 0.6 * hw));
    // The suction grille and its grid.
    let (gx, gy) = (0.5 * hl, 0.5 * hw);
    v.extend(outline_lines(0.0, 0.0, gx, gy));
    let n = 6;
    for i in 1..n {
        let t = -1.0 + 2.0 * f64::from(i) / f64::from(n);
        v.push(line(Vec2::new(t * gx, -gy), Vec2::new(t * gx, gy)));
        v.push(line(Vec2::new(-gx, t * gy), Vec2::new(gx, t * gy)));
    }
    // The connection box, against one side by a corner.
    let (box_out, box_half) = (u(60.0).min(0.15 * hl), u(80.0).min(0.2 * hw));
    v.extend(outline_lines(hl + box_out / 2.0, -0.6 * hw, box_out / 2.0, box_half));
    v
}

/// What shows a ducted unit is one, drawn in lines on its two closed sides and on its top: a suspension rail along each closed side, a bracket at each
/// end of it with the slot its threaded rod goes in, the electrical box on one side, and the two inspection hatches. Sized in millimetres, kept within the
/// casing's proportions so that a small unit stays readable.
fn ducted_details(hl: f64, hw: f64, u: &dyn Fn(f64) -> f64) -> Vec<HvacPiece> {
    let line = |a: Vec2, b: Vec2| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
    let mut v = Vec::new();
    let rail = u(25.0).min(0.06 * hl);
    let (tab_out, tab_half) = (u(45.0).min(0.12 * hl), u(30.0).min(0.1 * hw));
    let run = 0.92 * hw;
    for sx in [-1.0, 1.0] {
        v.extend(outline_lines(sx * (hl + rail / 2.0), 0.0, rail / 2.0, run));
        for sy in [-1.0, 1.0] {
            let cy = sy * (run - tab_half);
            v.extend(outline_lines(sx * (hl + rail + tab_out / 2.0), cy, tab_out / 2.0, tab_half));
        }
    }
    // The electrical box, against the rail of one closed side, between its brackets.
    let (box_out, box_half) = (u(80.0).min(0.15 * hl), u(120.0).min(0.3 * hw));
    v.extend(outline_lines(hl + rail + box_out / 2.0, 0.0, box_out / 2.0, box_half));
    // The two inspection hatches on top, one by each connection side.
    for sy in [-1.0, 1.0] {
        v.extend(outline_lines(0.0, sy * 0.7 * hw, 0.8 * hl, 0.08 * hw));
    }
    // The slots of the brackets: open towards the outside, where the rod comes in.
    let slot = (0.25 * tab_half).max(u(4.0).min(tab_half));
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            let cy = sy * (run - tab_half);
            let (x0, x1) = (sx * (hl + rail + tab_out), sx * (hl + rail + 0.35 * tab_out));
            v.push(line(Vec2::new(x0, cy - slot), Vec2::new(x1, cy - slot)));
            v.push(line(Vec2::new(x1, cy - slot), Vec2::new(x1, cy + slot)));
            v.push(line(Vec2::new(x1, cy + slot), Vec2::new(x0, cy + slot)));
        }
    }
    v
}

fn rect_points_at(cx: f64, cy: f64, hl: f64, hw: f64) -> Vec<Vec2> {
    vec![Vec2::new(cx - hl, cy - hw), Vec2::new(cx + hl, cy - hw), Vec2::new(cx + hl, cy + hw), Vec2::new(cx - hl, cy + hw)]
}

fn polyline(layer: &'static str, pts: Vec<Vec2>, closed: bool) -> HvacPiece {
    let vertices = pts.into_iter().map(|p| PolyVertex { p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
    HvacPiece { layer, kind: EntityKind::LwPolyline(LwPolyline { vertices, closed, const_width: 0.0, elevation: 0.0, plinegen: false }) }
}

/// The equipment an object is, when it is a block reference carrying usable equipment data.
pub fn equipment_of(e: &crate::Entity) -> Option<EquipmentParams> {
    match &e.kind {
        EntityKind::Insert(_) => EquipmentParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds equipment `p` centred at `at`, turned `rotation` radians.
    pub fn add_equipment(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: &EquipmentParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("An equipment needs a usable position and angle."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(EQUIPMENT_APP, &common.xdata, p.to_xdata()?);
        common.layer = EQUIPMENT_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(EQUIPMENT_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives equipment `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_equipment(&mut self, h: crate::Handle, p: &EquipmentParams) -> Result<()> {
        let pieces = p.generate()?;
        let old = self.entity(h).ok_or(crate::DocError::NoEntity(h))?.common.xdata.clone();
        let tags = xdata::replace(EQUIPMENT_APP, &old, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)
    }
}

// =====================================================================================
// The standard models
// =====================================================================================

#[allow(clippy::too_many_arguments)]
pub(super) fn model(
    name: String,
    kind: EquipmentKind,
    capacity: f64,
    heating_kw: Option<f64>,
    (length_mm, width_mm, height_mm): (f64, f64, f64),
    fans: u32,
) -> EquipmentModel {
    EquipmentModel {
        name,
        kind,
        reference: String::new(),
        capacity_kw: Some(capacity),
        heating_kw,
        electric_kw: None,
        length_mm,
        width_mm,
        height_mm,
        weight_kg: None,
        fans,
        connections: String::new(),
        water: None,
        air_m3h: None,
        noise_dba: None,
    }
}

/// The models the library starts with: a name made of the kind and the power (kW; CV for a VRV unit),
/// sizes in millimetres as length x width x height, and the number of fans drawn. They only fill the
/// values in: nothing ties an equipment to them, and every value can be changed.
pub fn standard_equipment_models() -> Vec<EquipmentModel> {
    use EquipmentKind::{Cassette, CeilingUnit, Chiller, Ducted, FloorUnit, SplitOutdoor, VrfOutdoor, WallUnit};
    let mut v = Vec::new();
    // Chillers: cooling only, then heat pumps (cooling and heating powers), then the larger casings.
    let cooling = [
        (41.7, 2109.0, 1090.0, 1),
        (47.3, 2109.0, 1090.0, 1),
        (52.9, 2109.0, 1090.0, 1),
        (56.1, 2109.0, 1090.0, 1),
        (63.6, 2109.0, 1090.0, 1),
        (71.2, 2109.0, 1090.0, 1),
        (81.1, 2109.0, 1090.0, 1),
        (93.4, 2275.0, 2125.0, 2),
        (107.0, 2275.0, 2125.0, 2),
        (124.0, 2275.0, 2125.0, 2),
        (140.0, 2275.0, 2125.0, 2),
        (160.0, 2275.0, 2125.0, 2),
    ];
    for (kw, l, w, fans) in cooling {
        v.push(model(format!("Chiller {kw} kW"), Chiller, kw, None, (l, w, 1330.0), fans));
    }
    let heat_pumps = [
        (41.0, 42.7, 2109.0, 1090.0, 1),
        (43.1, 47.0, 2109.0, 1090.0, 1),
        (50.3, 53.5, 2109.0, 1090.0, 1),
        (60.2, 59.5, 2109.0, 1090.0, 1),
        (65.2, 67.2, 2109.0, 1090.0, 1),
        (74.3, 75.7, 2109.0, 1090.0, 1),
        (87.0, 91.7, 2275.0, 2125.0, 2),
        (99.9, 105.0, 2275.0, 2125.0, 2),
        (114.0, 118.0, 2275.0, 2125.0, 2),
        (132.0, 135.0, 2275.0, 2125.0, 2),
        (147.0, 150.0, 2275.0, 2125.0, 2),
    ];
    for (cool, heat, l, w, fans) in heat_pumps {
        v.push(model(format!("Heat-pump chiller {cool} kW"), Chiller, cool, Some(heat), (l, w, 1330.0), fans));
    }
    let large = [
        (168.0, 2410.0, 3),
        (181.0, 2410.0, 4),
        (198.0, 2410.0, 4),
        (216.0, 2410.0, 4),
        (261.0, 2410.0, 4),
        (300.0, 3604.0, 5),
        (331.0, 3604.0, 5),
        (365.0, 3604.0, 6),
        (397.0, 3604.0, 6),
        (430.0, 4797.0, 7),
        (464.0, 4797.0, 7),
        (523.0, 4797.0, 8),
    ];
    for (kw, l, fans) in large {
        v.push(model(format!("Chiller {kw} kW"), Chiller, kw, None, (l, 2253.0, 2297.0), fans));
    }
    v.push(model("Heat-pump chiller 570 kW".into(), Chiller, 570.0, None, (7185.0, 2259.0, 2324.0), 10));

    // VRV outdoor units, by power in CV (HP): the compact casing, then single modules.
    for hp in [4.0, 5.0, 6.0] {
        v.push(model(format!("VRV compact {hp} CV"), VrfOutdoor, hp, None, (940.0, 460.0, 823.0), 1));
    }
    for (hp, l) in [(8.0, 930.0), (10.0, 930.0), (12.0, 1240.0), (14.0, 1240.0), (16.0, 1240.0), (18.0, 1240.0), (20.0, 1240.0)] {
        v.push(model(format!("VRV {hp} CV"), VrfOutdoor, hp, None, (l, 765.0, 1685.0), if l > 1000.0 { 2 } else { 1 }));
    }
    // The narrow series with two fans in front: a shallow casing, taller than the compact one. After the others, so a unit asked for by its power alone stays one of those.
    for (hp, size) in [
        (4.0, (900.0, 320.0, 1345.0)),
        (5.0, (900.0, 320.0, 1345.0)),
        (6.0, (900.0, 320.0, 1345.0)),
        (8.0, (940.0, 320.0, 1430.0)),
        (10.0, (940.0, 460.0, 1615.0)),
        (12.0, (940.0, 460.0, 1615.0)),
    ] {
        v.push(model(format!("VRV narrow {hp} CV"), VrfOutdoor, hp, None, size, 2));
    }
    // The split units heat as well: about 1.15 times what they cool, at 7 °C outdoors. A rounded figure, to be changed to the maker's.
    let heat = |kw: f64| Some((kw * 11.5).round() / 10.0);
    // Split and multi-split outdoor units, by power in kW.
    for kw in [2.0, 2.5, 3.5] {
        v.push(model(format!("Split outdoor {kw} kW"), SplitOutdoor, kw, heat(kw), (840.0, 350.0, 552.0), 1));
    }
    for kw in [4.2, 5.0] {
        v.push(model(format!("Split outdoor {kw} kW"), SplitOutdoor, kw, heat(kw), (954.0, 401.0, 734.0), 1));
    }
    for kw in [7.1, 10.0, 12.5, 14.0] {
        v.push(model(format!("Split outdoor {kw} kW"), SplitOutdoor, kw, heat(kw), (1100.0, 490.0, 870.0), 1));
    }
    v.push(model("Split outdoor compact 7.1 kW".into(), SplitOutdoor, 7.1, heat(7.1), (900.0, 350.0, 770.0), 1));
    for kw in [10.0, 12.5, 14.0] {
        v.push(model(format!("Split outdoor compact {kw} kW"), SplitOutdoor, kw, heat(kw), (940.0, 350.0, 990.0), 1));
    }
    for kw in [4.0, 5.0] {
        v.push(model(format!("Multi-split outdoor {kw} kW"), SplitOutdoor, kw, heat(kw), (852.0, 350.0, 552.0), 1));
    }
    for kw in [6.8, 8.0, 9.0] {
        v.push(model(format!("Multi-split outdoor {kw} kW"), SplitOutdoor, kw, heat(kw), (974.0, 408.0, 734.0), 1));
    }
    // Indoor units, by power in kW.
    for kw in [1.7, 2.2, 2.5, 3.5, 5.0, 6.0] {
        v.push(model(format!("Cassette 600 {kw} kW"), Cassette, kw, heat(kw), (620.0, 620.0, 260.0), 0));
    }
    for kw in [7.1, 10.0, 12.5, 14.0] {
        v.push(model(format!("Cassette 950 {kw} kW"), Cassette, kw, heat(kw), (950.0, 950.0, 288.0), 0));
    }
    for kw in [2.5, 3.5] {
        v.push(model(format!("Slim ducted {kw} kW"), Ducted, kw, heat(kw), (750.0, 620.0, 200.0), 0));
    }
    for kw in [5.0, 6.0] {
        v.push(model(format!("Slim ducted {kw} kW"), Ducted, kw, heat(kw), (1150.0, 620.0, 200.0), 0));
    }
    // The 800 mm series: its duct connections are on its two 800 mm sides, the air going through it across the other side, which grows with the power
    // (550, 700, 1000, 1400, then 1550 mm for the largest); 245 high. The powers are the cooling one, then the heating one.
    for (kw, heat, through) in [
        (1.7, 1.9, 550.0),
        (2.2, 2.5, 550.0),
        (2.8, 3.2, 550.0),
        (3.6, 4.0, 550.0),
        (4.5, 5.0, 700.0),
        (5.6, 6.3, 700.0),
        (7.1, 8.0, 1000.0),
        (9.0, 10.0, 1000.0),
        (11.2, 12.5, 1400.0),
        (14.0, 16.0, 1400.0),
        (16.0, 18.0, 1550.0),
    ] {
        v.push(model(format!("Ducted {kw} kW"), Ducted, kw, Some(heat), (800.0, through, 245.0), 0));
    }
    v.push(model("High-pressure ducted 12.5 kW".into(), Ducted, 12.5, heat(12.5), (1400.0, 700.0, 300.0), 0));
    for kw in [20.0, 25.0] {
        v.push(model(format!("High-pressure ducted {kw} kW"), Ducted, kw, heat(kw), (1490.0, 1100.0, 470.0), 0));
    }
    for kw in [1.7, 2.0, 2.2, 2.5, 3.5, 5.0] {
        v.push(model(format!("Wall unit {kw} kW"), WallUnit, kw, heat(kw), (804.0, 252.0, 298.0), 0));
    }
    for kw in [6.0, 7.1] {
        v.push(model(format!("Wall unit {kw} kW"), WallUnit, kw, heat(kw), (997.0, 292.0, 298.0), 0));
    }
    v.push(model("Wall unit 10 kW".into(), WallUnit, 10.0, heat(10.0), (1200.0, 262.0, 340.0), 0));
    for kw in [3.5, 5.0] {
        v.push(model(format!("Ceiling unit {kw} kW"), CeilingUnit, kw, heat(kw), (960.0, 690.0, 235.0), 0));
    }
    v.push(model("Ceiling unit 7.1 kW".into(), CeilingUnit, 7.1, heat(7.1), (1270.0, 690.0, 235.0), 0));
    for kw in [10.0, 12.5, 14.0] {
        v.push(model(format!("Ceiling unit {kw} kW"), CeilingUnit, kw, heat(kw), (1590.0, 690.0, 235.0), 0));
    }
    for kw in [2.5, 3.5, 5.0] {
        v.push(model(format!("Floor unit {kw} kW"), FloorUnit, kw, heat(kw), (750.0, 238.0, 600.0), 0));
    }
    v.extend(server_room_models());
    v.extend(heat_pump_models());
    v.extend(hydraulic_module_models());
    v.extend(super::radiators::models());
    v.extend(super::heaters::models());
    v.extend(super::cold_units::models());
    v.extend(manifolds());
    v.extend(super::fan_coil::models());
    v
}

/// The outdoor units of air/water heat pumps, by their heating power in kW (about what they cool with a heated floor's water): rounded sizes, to be changed
/// to those of the unit chosen.
fn heat_pump_models() -> Vec<EquipmentModel> {
    let mut v = Vec::new();
    for (kw, l, w, h, fans) in [
        (4.0, 1000.0, 400.0, 800.0, 1),
        (6.0, 1000.0, 400.0, 800.0, 1),
        (8.0, 1100.0, 450.0, 900.0, 1),
        (10.0, 1100.0, 450.0, 1000.0, 1),
        (12.0, 1100.0, 450.0, 1400.0, 1),
        (14.0, 1100.0, 450.0, 1400.0, 1),
        (16.0, 1100.0, 450.0, 1400.0, 1),
        (20.0, 1150.0, 500.0, 1550.0, 1),
        (25.0, 1500.0, 800.0, 1700.0, 1),
        (30.0, 1800.0, 900.0, 1700.0, 2),
        (35.0, 1800.0, 900.0, 1700.0, 2),
    ] {
        for (kind, word) in [(EquipmentKind::HeatPumpMonobloc, "monobloc"), (EquipmentKind::HeatPumpSplit, "split")] {
            v.push(model(format!("Air/water heat pump {word} {kw} kW"), kind, kw, Some(kw), (l, w, h), fans));
        }
    }
    v
}

/// The indoor hydraulic modules of heat pumps: typical sizes of the market (a wall module, and a floor module with a 180 or 230 l tank), to be changed to the
/// sizes of the unit chosen.
fn hydraulic_module_models() -> Vec<EquipmentModel> {
    use EquipmentKind::{HydroFloor, HydroWall};
    let mut v = Vec::new();
    for kw in [4.0, 6.0, 8.0] {
        v.push(described(
            model(format!("Hydraulic module wall {kw} kW"), HydroWall, kw, None, (440.0, 390.0, 840.0), 0),
            "Heating circuit, refrigerant link",
            None,
        ));
    }
    for (litres, h) in [(180, 1650.0), (230, 1850.0)] {
        v.push(described(
            model(format!("Hydraulic module floor {litres} l tank 8 kW"), HydroFloor, 8.0, None, (595.0, 625.0, h), 0),
            &format!("Heating circuit, refrigerant link, hot water tank {litres} l"),
            None,
        ));
    }
    v
}

/// A model of the new families: its power in kW (cooling for a cabinet, absorbed for a dehumidifier, dissipated for a rack), a text written beside it, a weight.
fn described(mut m: EquipmentModel, connections: &str, weight_kg: Option<f64>) -> EquipmentModel {
    m.connections = connections.into();
    m.weight_kg = weight_kg;
    m
}

/// Server room cooling cabinets, pool dehumidifiers and computer racks: typical sizes of the market, to be changed to the sizes of the unit chosen.
fn server_room_models() -> Vec<EquipmentModel> {
    use EquipmentKind::{DehumidifierWall, FloorRack, ServerCooler, WallRack};
    let mut v = Vec::new();
    // In a row between the racks (300 and 600 wide), then along a wall.
    v.push(model("In-row cooler 10 kW".into(), ServerCooler, 10.0, None, (300.0, 1100.0, 2000.0), 2));
    v.push(model("In-row cooler 30 kW".into(), ServerCooler, 30.0, None, (600.0, 1100.0, 2000.0), 3));
    for (kw, l, fans) in
        [(8.0, 750.0, 1), (14.0, 1000.0, 2), (25.0, 1400.0, 2), (35.0, 1750.0, 3), (45.0, 2000.0, 3), (65.0, 2600.0, 4), (80.0, 3000.0, 4)]
    {
        v.push(model(format!("Server room cooler {kw} kW"), ServerCooler, kw, None, (l, 890.0, 1980.0), fans));
    }
    // Pool dehumidifiers: small ones hung on the wall, a ducted one, then units that look like air handling units.
    v.push(described(
        model("Pool dehumidifier 40 (wall)".into(), DehumidifierWall, 0.65, None, (700.0, 320.0, 570.0), 0),
        "400 m3/h - 40 l/24h",
        None,
    ));
    v.push(described(
        model("Pool dehumidifier 65 (wall)".into(), DehumidifierWall, 0.9, None, (900.0, 350.0, 650.0), 0),
        "650 m3/h - 65 l/24h",
        None,
    ));
    v.push(described(
        model("Pool dehumidifier 75 (ducted)".into(), EquipmentKind::Dehumidifier, 1.2, None, (1100.0, 700.0, 400.0), 0),
        "750 m3/h - 75 l/24h",
        None,
    ));
    for (flow, kg_h, kw, l, w, h) in [
        (3000, 6, 12.0, 2500.0, 1100.0, 1600.0),
        (6000, 12, 24.0, 3500.0, 1200.0, 1700.0),
        (10000, 20, 40.0, 4500.0, 1400.0, 1900.0),
        (20000, 40, 80.0, 6000.0, 1600.0, 2200.0),
    ] {
        v.push(described(
            model(format!("Pool dehumidifier unit {flow} m3/h"), EquipmentKind::Dehumidifier, kw, None, (l, w, h), 0),
            &format!("{flow} m3/h - {kg_h} kg/h"),
            None,
        ));
    }
    // Racks: wall (6 to 18 U) and floor (24 to 47 U).
    for (u, kw, d, h) in [(6, 0.3, 450.0, 370.0), (9, 0.5, 450.0, 500.0), (12, 0.7, 600.0, 635.0), (15, 0.9, 600.0, 770.0), (18, 1.0, 600.0, 900.0)] {
        v.push(described(model(format!("Wall rack {u} U"), WallRack, kw, None, (600.0, d, h), 0), &format!("{u} U 19\""), None));
    }
    for (name, u, kw, w, d, h) in [
        ("Floor rack 24 U", 24, 3.0, 600.0, 800.0, 1200.0),
        ("Floor rack 32 U", 32, 4.0, 600.0, 1000.0, 1600.0),
        ("Floor rack 42 U", 42, 6.0, 600.0, 1000.0, 2000.0),
        ("Floor rack 42 U wide", 42, 8.0, 800.0, 1200.0, 2000.0),
        ("Floor rack 47 U", 47, 8.0, 800.0, 1200.0, 2200.0),
    ] {
        v.push(described(model(name.into(), FloorRack, kw, None, (w, d, h), 0), &format!("{u} U 19\""), None));
    }
    v
}

/// The models of `kind`, smallest power first.
pub fn equipment_models_of(models: &[EquipmentModel], kind: EquipmentKind) -> Vec<EquipmentModel> {
    let mut v: Vec<EquipmentModel> = models.iter().filter(|m| m.kind == kind).cloned().collect();
    if kind == EquipmentKind::Radiator {
        // By type, height and length, as the library lists them; the first is the one a new radiator takes.
        v.sort_by_key(|m| m.name != super::radiators::USUAL_MODEL);
        return v;
    }
    // The fan coils after the others: the first model of a kind stays the one it was.
    let water = |m: &EquipmentModel| m.water.map(|c| c.four_pipes);
    v.sort_by(|a, b| water(a).cmp(&water(b)).then(a.capacity_kw.unwrap_or(0.0).total_cmp(&b.capacity_kw.unwrap_or(0.0))).then(a.name.cmp(&b.name)));
    v
}

/// The smallest model of `kind`, fed as `like` is (with refrigerant when there is none), that gives `power` or more, else the largest one.
pub fn equipment_model_for(models: &[EquipmentModel], kind: EquipmentKind, like: Option<&super::WaterCoil>, power: f64) -> Option<EquipmentModel> {
    let mut of = equipment_models_of(models, kind);
    of.retain(|m| m.water.map(|c| c.four_pipes) == like.map(|c| c.four_pipes));
    // What only heats is chosen by what it gives; a radiator among those of the usual type and height.
    if kind.is_radiator() || kind.is_heater() {
        if kind == EquipmentKind::Radiator {
            let usual = |m: &EquipmentModel| m.name.starts_with(super::radiators::USUAL_FAMILY);
            if of.iter().any(usual) {
                of.retain(usual);
            }
        }
        of.sort_by(|a, b| a.heating_kw.unwrap_or(0.0).total_cmp(&b.heating_kw.unwrap_or(0.0)));
        return of.iter().find(|m| m.heating_kw.is_some_and(|h| h >= power)).or(of.last()).cloned();
    }
    of.iter().find(|m| m.capacity_kw.is_some_and(|c| c >= power)).or(of.last()).cloned()
}

/// The model named `name` (case-insensitive).
pub fn equipment_model_named(models: &[EquipmentModel], name: &str) -> Option<EquipmentModel> {
    models.iter().find(|m| m.name.eq_ignore_ascii_case(name.trim())).cloned()
}

/// Most equipment models a drawing keeps of its own.
pub const MAX_EQUIPMENT_MODELS: usize = 512;

impl EquipmentModel {
    /// Whether the model is one a drawing may keep: a name, sizes above zero, usable numbers and texts.
    pub fn validate(&self) -> bool {
        let size = |v: f64| v.is_finite() && v > 0.0 && v <= 1.0e6;
        let ok = |o: Option<f64>| o.is_none_or(|v| v.is_finite() && (0.0..=1.0e7).contains(&v));
        let name = self.name.trim();
        !name.is_empty()
            && name.chars().count() <= 64
            && size(self.length_mm)
            && size(self.width_mm)
            && size(self.height_mm)
            && ok(self.capacity_kw)
            && ok(self.heating_kw)
            && ok(self.electric_kw)
            && ok(self.weight_kg)
            && ok(self.air_m3h)
            && ok(self.noise_dba)
            && self.fans <= 64
            && self.reference.chars().count() <= 200
            && self.connections.chars().count() <= 200
            && self.water.is_none_or(|c| c.validate().is_ok())
    }
}

impl crate::Drawing {
    /// The models the drawing can be given equipment from: the library's, and the drawing's own (which win at the same name).
    pub fn available_equipment_models(&self) -> Vec<EquipmentModel> {
        let mut all = standard_equipment_models();
        for m in &self.equipment_models {
            match all.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&m.name)) {
                Some(o) => *o = m.clone(),
                None => all.push(m.clone()),
            }
        }
        all
    }

    /// Keeps `model` in the drawing, replacing the one of the same name (case-insensitive). The values of the equipment already drawn are not touched.
    pub fn save_equipment_model(&mut self, mut model: EquipmentModel) -> Result<()> {
        model.name = model.name.trim().to_string();
        if !model.validate() {
            return Err(invalid("An equipment model has a name and sizes above zero."));
        }
        if let Some(at) = self.equipment_models.iter().position(|m| m.name.eq_ignore_ascii_case(&model.name)) {
            self.equipment_models[at] = model;
        } else if self.equipment_models.len() >= MAX_EQUIPMENT_MODELS {
            return Err(invalid(format!("A drawing keeps {MAX_EQUIPMENT_MODELS} models at most.")));
        } else {
            self.equipment_models.push(model);
        }
        Ok(())
    }

    /// Takes a model the drawing kept out of it (the library's stay); whether there was one.
    pub fn delete_equipment_model(&mut self, name: &str) -> bool {
        let before = self.equipment_models.len();
        self.equipment_models.retain(|m| !m.name.eq_ignore_ascii_case(name.trim()));
        self.equipment_models.len() != before
    }
}

impl EquipmentParams {
    /// The model whose values this equipment has, to be kept under `name`.
    pub fn to_model(&self, name: &str) -> EquipmentModel {
        EquipmentModel {
            name: name.trim().to_string(),
            kind: self.kind,
            reference: self.reference.clone(),
            capacity_kw: self.capacity_kw,
            heating_kw: self.heating_kw,
            electric_kw: self.electric_kw,
            length_mm: self.length_mm,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            weight_kg: self.weight_kg,
            fans: self.fans,
            connections: self.connections.clone(),
            water: self.water,
            air_m3h: self.air_m3h,
            noise_dba: self.noise_dba,
        }
    }
}
