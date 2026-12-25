//! The air handling units by flow: a generic range of sizes, each with its casing, its weight and its connections. The section of the casing keeps the air
//! at about 2 m/s through it at the most, the connections at about 5 m/s. Rounded sizes, to be changed to those of the unit chosen.

use super::super::RiserSize;
use super::ahu::{AhuKind, AhuParams};

/// Flow, m³/h; width and height of the casing one air goes through, and its length for one air, mm; weight of a supply unit, kg; the connection.
type Row = (f64, (f64, f64), f64, f64, RiserSize);

const fn round(diameter_mm: f64) -> RiserSize {
    RiserSize::Round { diameter_mm }
}

const fn rect(width_mm: f64, height_mm: f64) -> RiserSize {
    RiserSize::Rectangular { width_mm, height_mm }
}

const ROWS: [Row; 13] = [
    (500.0, (600.0, 400.0), 1000.0, 50.0, round(200.0)),
    (1000.0, (700.0, 450.0), 1100.0, 70.0, round(250.0)),
    (1500.0, (800.0, 500.0), 1200.0, 95.0, round(315.0)),
    (2000.0, (800.0, 550.0), 1300.0, 115.0, round(355.0)),
    (3000.0, (900.0, 650.0), 1500.0, 160.0, rect(500.0, 300.0)),
    (4000.0, (1000.0, 750.0), 1700.0, 220.0, rect(600.0, 400.0)),
    (5000.0, (1100.0, 800.0), 1900.0, 280.0, rect(600.0, 500.0)),
    (6500.0, (1200.0, 900.0), 2100.0, 350.0, rect(800.0, 500.0)),
    (8000.0, (1300.0, 1000.0), 2300.0, 450.0, rect(900.0, 500.0)),
    (10_000.0, (1400.0, 1150.0), 2500.0, 550.0, rect(1000.0, 600.0)),
    (12_500.0, (1600.0, 1250.0), 2800.0, 750.0, rect(1200.0, 600.0)),
    (16_000.0, (1800.0, 1400.0), 3100.0, 950.0, rect(1200.0, 800.0)),
    (20_000.0, (2000.0, 1600.0), 3500.0, 1250.0, rect(1400.0, 800.0)),
];

/// The fans, alone in a round casing or on a curb: flow, m³/h, diameter of the connection, mm, weight, kg.
const FANS: [(f64, f64, f64); 10] = [
    (150.0, 100.0, 5.0),
    (220.0, 125.0, 5.0),
    (350.0, 160.0, 5.0),
    (550.0, 200.0, 5.0),
    (900.0, 250.0, 10.0),
    (1400.0, 315.0, 15.0),
    (1800.0, 355.0, 20.0),
    (2300.0, 400.0, 25.0),
    (3500.0, 500.0, 45.0),
    (5600.0, 630.0, 70.0),
];

/// A unit of the range.
#[derive(Clone, Debug, PartialEq)]
pub struct AhuModel {
    pub kind: AhuKind,
    /// The most air it moves, m³/h.
    pub flow_m3h: f64,
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub weight_kg: f64,
    /// The size of each of its connections.
    pub port: RiserSize,
}

impl AhuModel {
    pub fn name(&self) -> String {
        format!("{} {:.0} m³/h", self.kind.code(), self.flow_m3h)
    }
}

/// The range of units of `kind`, from the smallest flow to the largest.
pub fn ahu_models(kind: AhuKind) -> Vec<AhuModel> {
    if matches!(kind, AhuKind::RoofFan | AhuKind::DuctFan) {
        return FANS
            .into_iter()
            .map(|(flow_m3h, d, weight_kg)| {
                let (length_mm, width_mm, height_mm) =
                    if kind == AhuKind::RoofFan { (d + 250.0, d + 250.0, 0.7 * d + 200.0) } else { (d + 200.0, d + 100.0, d + 100.0) };
                AhuModel { kind, flow_m3h, length_mm, width_mm, height_mm: (height_mm / 10.0).round() * 10.0, weight_kg, port: round(d) }
            })
            .collect();
    }
    ROWS.into_iter()
        .map(|(flow_m3h, (w, h), length, weight, port)| {
            // Two airs: side by side, or one over the other; longer by the heat recovery. A box is a fan in its casing.
            let (length_mm, width_mm, height_mm, weight_kg) = match kind {
                AhuKind::DoubleFlow => (1.5 * length, 2.0 * w, h, 2.8 * weight),
                AhuKind::StackedDoubleFlow => (1.5 * length, w, 2.0 * h, 2.8 * weight),
                AhuKind::SupplyUnit | AhuKind::ExtractUnit => (length, w, h, weight),
                _ => (w, w, h, 0.4 * weight),
            };
            AhuModel { kind, flow_m3h, length_mm, width_mm, height_mm, weight_kg: (weight_kg / 5.0).round() * 5.0, port }
        })
        .collect()
}

impl AhuParams {
    /// The most air one side of the unit moves, m³/h, typed or sized; `None` when no flow is known yet.
    pub fn largest_flow_m3h(&self) -> Option<f64> {
        [self.flow_m3h, self.extract_flow_m3h, self.fresh_flow_m3h, self.exhaust_flow_m3h].into_iter().flatten().filter(|q| *q > 0.0).reduce(f64::max)
    }

    /// Gives the unit the casing, the weight and the connections of the smallest unit of its kind that moves `flow_m3h`; `None`, and nothing changes, when
    /// the range has none that large.
    pub fn set_model_for(&mut self, flow_m3h: f64) -> Option<AhuModel> {
        let m = ahu_models(self.kind).into_iter().find(|m| m.flow_m3h >= flow_m3h - 1e-6)?;
        // The length is along the ducts, which leave the unit by its two ends.
        (self.width_mm, self.depth_mm) = (m.length_mm, m.width_mm);
        (self.height_mm, self.weight_kg, self.model) = (Some(m.height_mm), Some(m.weight_kg), m.name());
        self.port_sizes = vec![Some(m.port); self.roles().len()];
        Some(m)
    }
}
