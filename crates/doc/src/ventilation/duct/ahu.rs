//! The air handling units: their kinds, their coils, their collars and how they are drawn.

use super::super::AirDirection;
use super::super::HvacPiece;
use super::super::HvacUnits;
use super::super::by_block;
use super::super::check_label_height;
use super::super::check_name;
use super::super::invalid;
use super::super::label;
use super::super::v3;
use super::super::xdata;
use super::default_label_mm;
use crate::EntityKind;
use crate::Line;
use crate::LwPolyline;
use crate::RawTag;
use crate::Result;
use cadcraft_geom::PolyVertex;
use cadcraft_geom::Vec2;
use serde::Deserialize;
use serde::Serialize;

/// The registered application name of an air handling unit's extended data.
pub const AHU_APP: &str = "CADCRAFT_AHU";

/// The layer of an air handling unit.
pub const AHU_LAYER: &str = "M-HVAC-AHU";

/// Largest side of a unit, mm.
pub const MAX_AHU_SIZE_MM: f64 = 50_000.0;

pub(super) const AHU_FORMAT: &str = "AHU1";

/// What kind of unit an air handling unit is: it sets how it is drawn and how big it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AhuKind {
    /// A double-flux unit (CTA double flux): supply and extract in one box.
    #[default]
    DoubleFlow,
    /// A single-flux supply unit (CTA simple flux soufflage).
    SupplyUnit,
    /// A single-flux extract unit (CTA simple flux extraction).
    ExtractUnit,
    /// A ventilation box (caisson VMC).
    VmcBox,
    /// A compact double-flux unit with its collars stacked at each end (CTA double flux compacte,
    /// "verticale"): at each end the upper collar is over the lower one, which a plan shows side
    /// by side and close together. Extract over supply on one end, exhaust over fresh air on the other.
    StackedDoubleFlow,
    /// An extract fan on a roof (tourelle): it stands on its curb and blows straight out.
    RoofFan,
    /// A fan set in line on an extract duct.
    DuctFan,
}

impl AhuKind {
    pub const ALL: [AhuKind; 7] = [
        AhuKind::DoubleFlow,
        AhuKind::SupplyUnit,
        AhuKind::ExtractUnit,
        AhuKind::VmcBox,
        AhuKind::StackedDoubleFlow,
        AhuKind::RoofFan,
        AhuKind::DuctFan,
    ];

    pub fn parse(text: &str) -> Option<AhuKind> {
        match text.trim().to_ascii_lowercase().as_str() {
            "doubleflow" | "doubleflux" | "double" | "df" | "dual" | "horizontal" | "horizontale" => Some(AhuKind::DoubleFlow),
            "supplyunit" | "supply" | "soufflage" | "s" => Some(AhuKind::SupplyUnit),
            "extractunit" | "extract" | "extraction" | "e" => Some(AhuKind::ExtractUnit),
            "vmcbox" | "vmc" | "box" | "caisson" => Some(AhuKind::VmcBox),
            "stackeddoubleflow" | "stacked" | "compact" | "compacte" | "vertical" | "verticale" => Some(AhuKind::StackedDoubleFlow),
            "rooffan" | "tourelle" | "tourelledetoiture" => Some(AhuKind::RoofFan),
            "ductfan" | "extracteurdegaine" => Some(AhuKind::DuctFan),
            _ => None,
        }
    }

    /// The name a command takes.
    pub fn name(self) -> &'static str {
        match self {
            AhuKind::DoubleFlow => "doubleFlow",
            AhuKind::SupplyUnit => "supplyUnit",
            AhuKind::ExtractUnit => "extractUnit",
            AhuKind::VmcBox => "vmcBox",
            AhuKind::StackedDoubleFlow => "stackedDoubleFlow",
            AhuKind::RoofFan => "roofFan",
            AhuKind::DuctFan => "ductFan",
        }
    }

    /// The short code written on the unit.
    pub fn code(self) -> &'static str {
        match self {
            AhuKind::DoubleFlow => "CTA DF",
            AhuKind::SupplyUnit => "CTA S",
            AhuKind::ExtractUnit => "CTA E",
            AhuKind::VmcBox => "VMC",
            AhuKind::RoofFan => "TOU",
            AhuKind::DuctFan => "EXT",
            AhuKind::StackedDoubleFlow => "CTA DF",
        }
    }

    /// The altitude of the underside a new unit of the kind starts with, mm: a horizontal double-flow unit hangs at 2.70 m; the others have none.
    pub fn default_bottom_mm(self) -> Option<f64> {
        (self == AhuKind::DoubleFlow).then_some(super::super::USUAL_DUCT_MM)
    }

    /// The names of its connections, in the order [`AhuParams::ports`] lists them.
    pub fn port_names(self) -> &'static [&'static str] {
        match self {
            AhuKind::DoubleFlow | AhuKind::StackedDoubleFlow => &["Left top", "Left bottom", "Right top", "Right bottom"],
            AhuKind::SupplyUnit | AhuKind::ExtractUnit => &["Left", "Right"],
            AhuKind::VmcBox | AhuKind::DuctFan => &["Left", "Right"],
            AhuKind::RoofFan => &["Left"],
        }
    }

    /// The direction of the air at each connection by default: a double-flux unit takes fresh air in
    /// and rejects exhaust on its left and supplies and extracts on its right.
    pub fn default_ports(self) -> Vec<AirDirection> {
        use AirDirection::{Exhaust, Extract, Fresh, Supply};
        match self {
            AhuKind::DoubleFlow => vec![Fresh, Exhaust, Supply, Extract],
            AhuKind::SupplyUnit => vec![Fresh, Supply],
            AhuKind::ExtractUnit => vec![Extract, Exhaust],
            // A VMC box only extracts and exhausts, by one collar each: the air comes in by the extract one and goes out by the exhaust one.
            AhuKind::VmcBox | AhuKind::DuctFan => vec![Extract, Exhaust],
            // A roof fan blows straight out: only the duct it draws from comes to it.
            AhuKind::RoofFan => vec![Extract],
            AhuKind::StackedDoubleFlow => vec![Exhaust, Fresh, Extract, Supply],
        }
    }

    /// Whether the unit brings in as much air as it takes out, and so can give the one the heat of the other.
    pub fn recovers(self) -> bool {
        matches!(self, AhuKind::DoubleFlow | AhuKind::StackedDoubleFlow)
    }

    /// Width and depth a new unit of the kind starts with, mm.
    pub fn default_size_mm(self) -> (f64, f64) {
        match self {
            AhuKind::DoubleFlow => (2000.0, 1000.0),
            AhuKind::SupplyUnit | AhuKind::ExtractUnit => (2500.0, 900.0),
            AhuKind::VmcBox => (700.0, 550.0),
            AhuKind::RoofFan => (600.0, 600.0),
            AhuKind::DuctFan => (450.0, 350.0),
            AhuKind::StackedDoubleFlow => (1600.0, 1510.0),
        }
    }
}

/// The coils of an air handling unit, each with its power, kW (none when the unit has no such coil): the water
/// networks read the loads of the pipes that end at the unit here; a direct-expansion coil is fed by a refrigerant
/// outdoor unit (VRV and the like).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AhuCoils {
    pub chilled_kw: Option<f64>,
    pub hot_kw: Option<f64>,
    pub change_over_kw: Option<f64>,
    pub direct_expansion_kw: Option<f64>,
    /// An electric coil (batterie électrique), kW: an electrical load of the unit, on its circuit.
    pub electric_kw: Option<f64>,
    /// Whether the electric coil is single-phase (it is three-phase unless this is set).
    pub electric_single_phase: bool,
}

impl AhuCoils {
    pub fn validate(&self) -> Result<()> {
        let ok = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0 && v <= 1.0e5);
        if ok(self.chilled_kw) && ok(self.hot_kw) && ok(self.change_over_kw) && ok(self.direct_expansion_kw) && ok(self.electric_kw) {
            Ok(())
        } else {
            Err(invalid("A coil's power is more than 0 and at most 100 000 kW."))
        }
    }

    /// The power the unit asks of a water network of `service`, kW.
    pub fn power(&self, service: super::super::PipeService) -> Option<f64> {
        match service {
            super::super::PipeService::ChilledWater => self.chilled_kw,
            super::super::PipeService::HotWater => self.hot_kw,
            super::super::PipeService::ChangeOver => self.change_over_kw,
            _ => None,
        }
    }
}

/// An air handling unit: what its block reference keeps. The unit is centred on the block's
/// origin, its width along the block's x axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AhuParams {
    pub name: String,
    #[serde(default)]
    pub kind: AhuKind,
    /// The direction of the air at each connection, in the order of [`AhuKind::port_names`]; empty:
    /// the kind's own ([`AhuKind::default_ports`]). A duct that starts at a connection takes its
    /// direction, so the four ducts of a double-flux unit need no telling.
    #[serde(default)]
    pub ports: Vec<AirDirection>,
    pub width_mm: f64,
    pub depth_mm: f64,
    /// The size of each connection's orifice, in the order of the collars (empty or `None`: not
    /// given): a round diameter or a rectangle. The duct that starts at a collar takes it, and the
    /// next runs are sized for their flow with a reducer between.
    #[serde(default)]
    pub port_sizes: Vec<Option<super::super::RiserSize>>,
    /// The altitude of each connection, mm, in the order of the collars (empty or `None`: not given). The duct that starts at a collar, when it was not given
    /// an altitude of its own, is at that one, and a step joins it to the next run where they differ.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub port_levels_mm: Vec<Option<f64>>,
    /// The height of the casing, mm, when it is known: written on the unit's spec block (the plan shows no height).
    #[serde(default)]
    pub height_mm: Option<f64>,
    /// The make and model ("CIAT FLOWAY RHE 5000"), written on the spec block.
    #[serde(default)]
    pub model: String,
    /// The weight, kg, written on the spec block.
    #[serde(default)]
    pub weight_kg: Option<f64>,
    /// The supply flow the network asks of the unit, m³/h, once the network is sized. A unit is
    /// double-flux: the supply and the extract networks start from it.
    #[serde(default)]
    pub flow_m3h: Option<f64>,
    /// The pressure the unit must supply to the supply network, Pa, once sized.
    #[serde(default)]
    pub pressure_pa: Option<f64>,
    /// The same for the extract network.
    #[serde(default)]
    pub extract_flow_m3h: Option<f64>,
    #[serde(default)]
    pub extract_pressure_pa: Option<f64>,
    /// A hood of this model drawn on the collar(s) of one air, fresh or exhaust ([`AhuParams::hood_air`]), never both (a unit outdoors, on a
    /// roof): it goes with the unit and counts in the take-off; none when the collars are ducted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hood: Option<super::super::HoodModel>,
    /// The air whose collar takes the hood: fresh or exhaust; none is fresh air.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hood_air: Option<AirDirection>,
    /// And for the fresh air (air neuf) coming in and the exhaust air (rejet) going out.
    #[serde(default)]
    pub fresh_flow_m3h: Option<f64>,
    #[serde(default)]
    pub fresh_pressure_pa: Option<f64>,
    #[serde(default)]
    pub exhaust_flow_m3h: Option<f64>,
    #[serde(default)]
    pub exhaust_pressure_pa: Option<f64>,
    /// The directions whose flow was typed, not found by sizing: sizing keeps those flows (and sizes the run that leaves the unit for them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub typed_flows: Vec<AirDirection>,
    /// The heat a double-flow unit gives back to the fresh air, 0 to 0.95, from its maker's sheet; `None` until it is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<f64>,
    /// The coils the unit has, with their powers.
    #[serde(default)]
    pub coils: AhuCoils,
    /// The electrical power the unit draws (fans, regulation), kW, and the circuit that feeds it (see [`super::super::elec`]).
    #[serde(default)]
    pub electric_kw: Option<f64>,
    #[serde(default)]
    pub circuit: String,
    /// The address of the unit on its network, written beside it when `show_address`.
    #[serde(default)]
    pub address: String,
    #[serde(default = "super::super::yes")]
    pub show_address: bool,
    /// The name, figures and spec block written beside the unit are not drawn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    /// The altitude of the underside of the element, mm above the drawing's zero, when it is given: written beside it ("Ai:2.50") and kept for the takeoff.
    #[serde(default)]
    pub bottom_mm: Option<f64>,
    /// What it stands on, laid on a roof; none on the ground, hung or on a wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<super::super::UnitStand>,
    #[serde(default)]
    pub units: HvacUnits,
}

impl AhuParams {
    /// The electrical power of the unit, kW: what was typed for it and its electric coil.
    pub fn electric_total_kw(&self) -> Option<f64> {
        match (self.electric_kw, self.coils.electric_kw) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
        }
    }

    /// The air whose collar takes the hood ([`AhuParams::hood_air`]): fresh unless exhaust is chosen.
    pub fn hood_on(&self) -> AirDirection {
        self.hood_air.unwrap_or(AirDirection::Fresh)
    }

    /// The hoods the unit has on its collars of the one air chosen ([`AhuParams::hood`], [`AhuParams::hood_on`]): where each starts, the way it
    /// points out and the hood.
    pub fn hoods(&self) -> Vec<(Vec2, Vec2, super::super::AccessoryParams)> {
        let Some(model) = self.hood else { return Vec::new() };
        let on = self.hood_on();
        let roles = self.roles();
        self.port_tips()
            .into_iter()
            .enumerate()
            .filter_map(|(i, (tip, normal))| {
                let air = roles.get(i).copied().filter(|a| *a == on)?;
                let size = self.port_sizes.get(i).copied().flatten();
                let height_mm = match size {
                    Some(super::super::RiserSize::Rectangular { height_mm, .. }) => Some(height_mm),
                    _ => None,
                };
                let kind = super::super::AccessoryKind::Hood;
                let hood = super::super::AccessoryParams {
                    kind,
                    length_mm: kind.default_length_mm(),
                    diameter_mm: size.map_or(400.0, |z| z.width_mm()),
                    zeta: None,
                    pressure_drop_pa: None,
                    label_height_mm: self.label_height_mm,
                    bottom_mm: None,
                    units: self.units,
                    air: Some(air),
                    height_mm,
                    fixed: true,
                    overhang_mm: None,
                    hood_model: model,
                    min_flow_m3h: None,
                    max_flow_m3h: None,
        noise_db: None,
        attenuation_db: None,
                };
                Some((tip, normal, hood))
            })
            .collect()
    }

    /// The direction of the air at each connection: the ones set, else the kind's.
    pub fn roles(&self) -> Vec<AirDirection> {
        if self.ports.len() == self.kind.default_ports().len() { self.ports.clone() } else { self.kind.default_ports() }
    }

    /// How high the casing is, mm: what was given, else what a unit of the kind usually is.
    pub fn casing_height_mm(&self) -> f64 {
        self.height_mm.unwrap_or(match self.kind {
            AhuKind::DoubleFlow => 450.0,
            AhuKind::DuctFan => self.depth_mm,
            AhuKind::RoofFan => self.width_mm * 0.8,
            _ => 1000.0,
        })
    }

    /// How high the middle of connection `k` is on the casing, 0 to 1: those of an end of a vertical unit are one over the other.
    pub fn port_middle(&self, k: usize) -> f64 {
        match self.kind {
            AhuKind::StackedDoubleFlow if k.is_multiple_of(2) => 0.74,
            AhuKind::StackedDoubleFlow => 0.28,
            _ => 0.5,
        }
    }

    /// Where each connection ends, in the block's coordinates, and the direction it points out of
    /// the unit, in the order of [`AhuKind::port_names`].
    pub fn port_tips(&self) -> Vec<(Vec2, Vec2)> {
        let half = self.half();
        let (hx, hy) = (half.x, half.y);
        let stick = 0.13 * hy.min(hx);
        let (l, r) = (Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0));
        match self.kind {
            AhuKind::DoubleFlow => vec![
                (Vec2::new(-hx - stick, 0.5 * hy), l),
                (Vec2::new(-hx - stick, -0.5 * hy), l),
                (Vec2::new(hx + stick, 0.5 * hy), r),
                (Vec2::new(hx + stick, -0.5 * hy), r),
            ],
            AhuKind::SupplyUnit | AhuKind::ExtractUnit => vec![(Vec2::new(-hx - stick, 0.0), l), (Vec2::new(hx + stick, 0.0), r)],
            // The two collars of an end are one over the other: a plan sees them at the same point.
            AhuKind::StackedDoubleFlow => {
                vec![
                    (Vec2::new(-hx - stick, 0.0), l),
                    (Vec2::new(-hx - stick, 0.0), l),
                    (Vec2::new(hx + stick, 0.0), r),
                    (Vec2::new(hx + stick, 0.0), r),
                ]
            }
            AhuKind::VmcBox | AhuKind::DuctFan => vec![(Vec2::new(-hx - stick, 0.0), l), (Vec2::new(hx + stick, 0.0), r)],
            AhuKind::RoofFan => vec![(Vec2::new(-hx - stick, 0.0), l)],
        }
    }

    /// An arrow and a tag at each connection: air coming in (fresh air, extract) points at the unit,
    /// air going out (supply, exhaust) away from it, each on the layer and in the colour of its direction.
    pub(super) fn port_marks(&self, label_height: f64) -> Vec<HvacPiece> {
        let half = self.half();
        let len = 0.45 * half.y.min(half.x);
        let gap = 0.1 * half.y.min(half.x);
        let mut v = Vec::new();
        for (idx, ((mut tip, normal), role)) in self.port_tips().into_iter().zip(self.roles()).enumerate() {
            // Stacked collars share a point, so their marks are drawn apart: the upper one above, the lower one below.
            if self.kind == AhuKind::StackedDoubleFlow {
                tip.y += if idx % 2 == 0 { 0.22 * half.y } else { -0.22 * half.y };
            }
            let layer = match role {
                AirDirection::Supply => super::super::AIR_SUPPLY_LAYER,
                AirDirection::Extract => super::super::AIR_EXTRACT_LAYER,
                AirDirection::Fresh => super::super::AIR_FRESH_LAYER,
                AirDirection::Exhaust => super::super::AIR_EXHAUST_LAYER,
            };
            let from = tip + normal * gap;
            let to = from + normal * len;
            let line = |a: Vec2, b: Vec2| HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
            // The head at the far end for air going out, at the unit's end for air coming in.
            let (head_at, back) = if role.leaves_the_unit() { (to, -normal) } else { (from, normal) };
            let head = len * 0.3;
            let side = normal.perp() * (head * 0.6);
            v.extend([line(from, to), line(head_at, head_at + back * head + side), line(head_at, head_at + back * head - side)]);
            let tag = match self.port_sizes.get(idx).copied().flatten() {
                Some(size) => format!("{} {}", role.tag(), size.label()),
                None => role.tag().to_string(),
            };
            v.push(HvacPiece { layer, kind: label(to + normal * (1.2 * label_height), label_height * 0.8, tag) });
        }
        v
    }

    /// The flow and the pressure sized for a direction, if it has been.
    pub fn figures(&self, air: AirDirection) -> (Option<f64>, Option<f64>) {
        match air {
            AirDirection::Supply => (self.flow_m3h, self.pressure_pa),
            AirDirection::Extract => (self.extract_flow_m3h, self.extract_pressure_pa),
            AirDirection::Fresh => (self.fresh_flow_m3h, self.fresh_pressure_pa),
            AirDirection::Exhaust => (self.exhaust_flow_m3h, self.exhaust_pressure_pa),
        }
    }

    /// The flow typed for a direction, m³/h, when it was typed.
    pub fn typed_flow(&self, air: AirDirection) -> Option<f64> {
        if !self.typed_flows.contains(&air) {
            return None;
        }
        match air {
            AirDirection::Supply => self.flow_m3h,
            AirDirection::Extract => self.extract_flow_m3h,
            AirDirection::Fresh => self.fresh_flow_m3h,
            AirDirection::Exhaust => self.exhaust_flow_m3h,
        }
    }

    /// Types the flow of a direction, m³/h (sizing keeps it), or gives it back to sizing (`None`: the figure stays until the next sizing).
    pub fn set_typed_flow(&mut self, air: AirDirection, flow: Option<f64>) {
        match flow {
            Some(f) => {
                match air {
                    AirDirection::Supply => self.flow_m3h = Some(f),
                    AirDirection::Extract => self.extract_flow_m3h = Some(f),
                    AirDirection::Fresh => self.fresh_flow_m3h = Some(f),
                    AirDirection::Exhaust => self.exhaust_flow_m3h = Some(f),
                }
                if !self.typed_flows.contains(&air) {
                    self.typed_flows.push(air);
                }
            }
            None => self.typed_flows.retain(|a| *a != air),
        }
    }

    /// Keeps the flow and the pressure sized for a direction (the flow stays the typed one when it was typed).
    pub fn set_figures(&mut self, air: AirDirection, flow: f64, pressure: f64) {
        let flow = self.typed_flow(air).unwrap_or(flow);
        let (f, p) = (Some(flow), Some(pressure));
        match air {
            AirDirection::Supply => (self.flow_m3h, self.pressure_pa) = (f, p),
            AirDirection::Extract => (self.extract_flow_m3h, self.extract_pressure_pa) = (f, p),
            AirDirection::Fresh => (self.fresh_flow_m3h, self.fresh_pressure_pa) = (f, p),
            AirDirection::Exhaust => (self.exhaust_flow_m3h, self.exhaust_pressure_pa) = (f, p),
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("unit", &self.name)?;
        if !(self.ports.is_empty() || self.ports.len() == self.kind.default_ports().len()) {
            return Err(invalid(format!("A {} has {} connections.", self.kind.code(), self.kind.default_ports().len())));
        }
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.hood_air.is_some_and(|a| !matches!(a, AirDirection::Fresh | AirDirection::Exhaust)) {
            return Err(invalid("A unit's hood goes on its fresh air or its exhaust air."));
        }
        if self.typed_flows.iter().any(|a| !self.typed_flow(*a).is_some_and(|f| f.is_finite() && f > 0.0 && f <= 10_000_000.0)) {
            return Err(invalid("A unit's typed flow is more than 0 and at most 10 000 000 m\u{b3}/h."));
        }
        let size = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_AHU_SIZE_MM;
        if !size(self.width_mm) || !size(self.depth_mm) {
            return Err(invalid(format!("A unit's sizes are more than 0 and at most {MAX_AHU_SIZE_MM} mm.")));
        }
        if self.port_sizes.len() > self.kind.default_ports().len() || self.port_sizes.iter().flatten().any(|s| s.validate().is_err()) {
            return Err(invalid("A unit's connection sizes: one per connection, each a diameter or two sides."));
        }
        if self.port_levels_mm.len() > self.kind.default_ports().len()
            || self.port_levels_mm.iter().flatten().any(|l| !(l.is_finite() && l.abs() <= 1e6))
        {
            return Err(invalid("A unit's connection altitudes: one per connection, each a number of at most 1000 m."));
        }
        if self.height_mm.is_some_and(|v| !size(v)) || self.weight_kg.is_some_and(|v| !(v.is_finite() && v > 0.0 && v <= 1e7)) {
            return Err(invalid("A unit's height and weight are more than 0 (the height at most 100 000 mm)."));
        }
        if self.recovery.is_some_and(|r| !(0.0..=0.95).contains(&r)) {
            return Err(invalid("The heat a unit recovers is 0 to 0.95."));
        }
        self.coils.validate()?;
        super::super::check_altitude(self.bottom_mm)?;
        self.stand.map_or(Ok(()), |s| s.validate())?;
        if self.model.chars().count() > super::super::MAX_HVAC_NAME_CHARS || self.model.chars().any(char::is_control) {
            return Err(invalid(format!("A unit's model has at most {} characters, without control characters.", super::super::MAX_HVAC_NAME_CHARS)));
        }
        for v in AirDirection::ALL
            .into_iter()
            .flat_map(|a| {
                let (f, p) = self.figures(a);
                [f, p]
            })
            .flatten()
        {
            if !(v.is_finite() && (0.0..=1e9).contains(&v)) {
                return Err(invalid("A unit's flow and pressure are 0 or more."));
            }
        }
        Ok(())
    }

    /// Half the unit's width and depth, in drawing units.
    pub fn half(&self) -> Vec2 {
        Vec2::new(self.units.to_units(self.width_mm) / 2.0, self.units.to_units(self.depth_mm) / 2.0)
    }

    /// The unit drawn to scale: its outline, the crossed diagonals of a fan, and its label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let half = self.half();
        let h = self.units.to_units(self.label_height_mm);
        // The name and, for each direction sized, its flow and pressure: "S 1200 / E 1100 m³/h ...".
        // One prefix per direction tells them apart when there are several.
        let mut text = self.name.clone();
        text.push_str(&super::super::address_suffix(&self.address, self.show_address));
        let known: Vec<(AirDirection, f64, Option<f64>)> =
            AirDirection::ALL.into_iter().filter_map(|a| self.figures(a).0.map(|f| (a, f, self.figures(a).1))).collect();
        let tagged = |a: AirDirection, v: f64| if known.len() > 1 { format!("{} {v:.0}", a.tag()) } else { format!("{v:.0}") };
        if !known.is_empty() {
            let flows: Vec<String> = known.iter().map(|(a, f, _)| tagged(*a, *f)).collect();
            text.push_str(&format!(" {} m³/h", flows.join(" / ")));
            let pressures: Vec<String> = known.iter().filter_map(|(a, _, p)| p.map(|p| tagged(*a, p))).collect();
            if !pressures.is_empty() {
                text.push_str(&format!(" {} Pa", pressures.join(" / ")));
            }
        }
        let mut pieces = self.body(half);
        // The kind's code inside the first compartment, at the top (above a box, which has no room);
        // the name and the figures below the unit.
        let code_at = match self.kind {
            AhuKind::DoubleFlow | AhuKind::StackedDoubleFlow => Vec2::new(-half.x / 2.0, half.y * 0.8),
            AhuKind::VmcBox => Vec2::new(0.0, half.y + 1.6 * h),
            _ => Vec2::new(0.0, half.y * 0.8),
        };
        pieces.push(HvacPiece { layer: by_block(AHU_LAYER), kind: label(code_at, h, self.kind.code().into()) });
        let (size, stand) = ((self.width_mm, self.depth_mm), self.stand.filter(|_| self.kind.takes_stand()));
        pieces.extend(stand.iter().flat_map(|s| s.pieces(size, self.units)));
        if !self.hide_label {
            let beyond = self.units.to_units(stand.map_or(0.0, |s| s.beyond_mm(size)));
            pieces.push(HvacPiece { layer: by_block(AHU_LAYER), kind: label(Vec2::new(0.0, -half.y - beyond - 1.2 * h), h, text) });
        }
        pieces.extend(self.port_marks(h));
        // The hoods on the collars of fresh and exhaust air, as a hood is drawn, turned to point out of each.
        for (tip, normal, hood) in self.hoods() {
            for mut piece in hood.generate()?.into_iter().filter(|x| !matches!(x.kind, EntityKind::Text(_))) {
                // In the colour of its air (the layer of the ducts of that air), not the unit's.
                piece.layer = hood.layer();
                piece.kind.transform(&cadcraft_geom::Mat3::rotate(normal.angle()));
                piece.kind.transform(&cadcraft_geom::Mat3::translate(tip));
                pieces.push(piece);
            }
        }
        // The spec block to the right, beyond the collars' arrows, its lines under one another.
        let x = half.x + 0.9 * half.x.min(half.y) + 3.0 * h;
        for (i, line) in self.spec_lines().into_iter().enumerate().filter(|_| !self.hide_label) {
            pieces.push(HvacPiece {
                layer: by_block(AHU_LAYER),
                kind: super::super::label_left(Vec2::new(x, half.y - (i as f64) * 1.6 * h - h), h, line),
            });
        }
        Ok(pieces)
    }

    /// The spec block written beside the unit, one line each: the make and model, "Dim. LxPxH" (width
    /// x depth x height) and the weight; only what is known.
    pub fn spec_lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        if !self.model.trim().is_empty() {
            v.push(self.model.trim().to_string());
        }
        if let Some(h) = self.height_mm {
            v.push(format!("Dim. {:.0}x{:.0}x{:.0}H", self.width_mm, self.depth_mm, h));
        }
        if let Some(w) = self.weight_kg {
            v.push(format!("Poids {w:.0}kg"));
        }
        if let Some(t) = super::super::altitude_tag(self.bottom_mm) {
            v.push(t);
        }
        for (label, kw) in [
            ("Batt. eau glacée", self.coils.chilled_kw),
            ("Batt. eau chaude", self.coils.hot_kw),
            ("Batt. change-over", self.coils.change_over_kw),
            ("Batt. détente directe", self.coils.direct_expansion_kw),
            (if self.coils.electric_single_phase { "Batt. électrique mono" } else { "Batt. électrique tri" }, self.coils.electric_kw),
        ] {
            if let Some(k) = kw {
                v.push(format!("{label} {k:.1}kW"));
            }
        }
        v
    }

    /// The casing, what is inside it and the collars its ducts connect to, as the kind has them.
    pub(super) fn body(&self, half: Vec2) -> Vec<HvacPiece> {
        let (hx, hy) = (half.x, half.y);
        let rect = |cx: f64, cy: f64, w: f64, d: f64| {
            let corners = [(cx - w, cy - d), (cx + w, cy - d), (cx + w, cy + d), (cx - w, cy + d)];
            HvacPiece {
                layer: by_block(AHU_LAYER),
                kind: EntityKind::LwPolyline(LwPolyline {
                    vertices: corners.iter().map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect(),
                    closed: true,
                    const_width: 0.0,
                    elevation: 0.0,
                    plinegen: false,
                }),
            }
        };
        let line = |a: Vec2, b: Vec2| HvacPiece { layer: by_block(AHU_LAYER), kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
        // A fan: its housing and three blades.
        let fan = |c: Vec2, r: f64| {
            let mut v = vec![HvacPiece { layer: by_block(AHU_LAYER), kind: EntityKind::Circle(crate::Circle { center: v3(c), radius: r }) }];
            for k in 0..3 {
                let a = f64::from(k) * std::f64::consts::TAU / 3.0;
                v.push(line(c, c + Vec2::from_angle(a) * (0.9 * r)));
                v.push(line(c + Vec2::from_angle(a) * (0.9 * r), c + Vec2::from_angle(a + 0.7) * (0.55 * r)));
            }
            v
        };
        // A collar on a side: a short rectangle sticking out of the casing.
        let stick = 0.13 * hy.min(hx);
        let side_collar = |right: bool, y: f64, half_size: f64| {
            let x = if right { hx + stick / 2.0 } else { -hx - stick / 2.0 };
            rect(x, y, stick / 2.0, half_size)
        };
        let inset = 0.04 * hy.min(hx);
        let mut v = vec![rect(0.0, 0.0, hx, hy), rect(0.0, 0.0, hx - inset, hy - inset)];
        match self.kind {
            AhuKind::DoubleFlow | AhuKind::StackedDoubleFlow => {
                // Two compartments, a fan in each, and two collars on each short side.
                v.push(line(Vec2::new(0.0, -(hy - inset)), Vec2::new(0.0, hy - inset)));
                let r = 0.3 * hy.min(hx / 2.0);
                v.extend(fan(Vec2::new(-hx / 2.0, 0.0), r));
                v.extend(fan(Vec2::new(hx / 2.0, 0.0), r));
                if self.kind == AhuKind::StackedDoubleFlow {
                    // The two collars of an end are one over the other: seen from above there is one,
                    // as wide as the wider of the two when their sizes are given.
                    for (right, pair) in [(false, [0, 1]), (true, [2, 3])] {
                        let width_mm =
                            pair.iter().filter_map(|i| self.port_sizes.get(*i).copied().flatten()).map(|s| s.width_mm()).fold(0.0, f64::max);
                        let half_size = if width_mm > 0.0 { self.units.to_units(width_mm) / 2.0 } else { 0.22 * hy };
                        v.push(side_collar(right, 0.0, half_size.min(0.9 * hy)));
                    }
                } else {
                    for right in [false, true] {
                        for y in [-0.5 * hy, 0.5 * hy] {
                            v.push(side_collar(right, y, 0.22 * hy));
                        }
                    }
                }
            }
            AhuKind::SupplyUnit | AhuKind::ExtractUnit => {
                // Three sections along the air: filter, fan, coil (its fins as slanted lines); a collar at each end.
                let (x1, x2) = (-hx / 3.0, hx / 3.0);
                for x in [x1, x2] {
                    v.push(line(Vec2::new(x, -(hy - inset)), Vec2::new(x, hy - inset)));
                }
                let section = (x2 - x1) / 2.0;
                v.extend(fan(Vec2::new(0.0, 0.0), 0.32 * hy.min(section * 2.0)));
                for k in 1..4 {
                    let x = x2 + (hx - inset - x2) * f64::from(k) / 4.0;
                    v.push(line(Vec2::new(x - 0.04 * hx, -(hy - inset)), Vec2::new(x + 0.04 * hx, hy - inset)));
                }
                for k in 1..4 {
                    let x = -hx + inset + (x1 + hx - inset) * f64::from(k) / 4.0;
                    v.push(line(Vec2::new(x, -(hy - inset)), Vec2::new(x, hy - inset)));
                }
                for right in [false, true] {
                    v.push(side_collar(right, 0.0, 0.3 * hy));
                }
            }
            AhuKind::RoofFan => {
                // Its curb, and the round cap over the fan.
                v.extend(fan(Vec2::ZERO, 0.45 * hy.min(hx)));
                v.push(HvacPiece { layer: by_block(AHU_LAYER), kind: EntityKind::Circle(crate::Circle { center: v3(Vec2::ZERO), radius: 0.85 * hy.min(hx) }) });
                v.push(side_collar(false, 0.0, 0.28 * hy));
            }
            AhuKind::VmcBox | AhuKind::DuctFan => {
                v.extend(fan(Vec2::ZERO, 0.38 * hy.min(hx)));
                for right in [false, true] {
                    v.push(side_collar(right, 0.0, 0.28 * hy));
                }
            }
        }
        v
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(AHU_APP, AHU_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<AhuParams> {
        let p: AhuParams = xdata::from_xdata(AHU_APP, AHU_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

impl AhuParams {
    /// The unit as it will look at `at`, turned `rotation`; empty when it can't be drawn.
    pub fn preview(&self, at: Vec2, rotation: f64) -> Vec<crate::Entity> {
        self.generate().map(|p| super::super::preview_entities(p, at, rotation)).unwrap_or_default()
    }
}

/// The air handling unit an object is, when it is a block reference carrying usable unit data.
pub fn ahu_of(e: &crate::Entity) -> Option<AhuParams> {
    match &e.kind {
        EntityKind::Insert(_) => AhuParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}
