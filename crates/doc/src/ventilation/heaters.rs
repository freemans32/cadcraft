//! The heaters that are no water radiator: electric ones on a wall, unit heaters and air curtains. How each is drawn, and its models: rounded sizes and powers
//! of the market, to be changed to those of the unit chosen.

use cadcraft_geom::Vec2;

use super::equipment::EQUIPMENT_PIECE;
use super::{EquipmentKind, EquipmentModel, HvacPiece, v3};
use crate::{Circle, EntityKind, Line};

impl EquipmentKind {
    /// Whether it is an electric heater on a wall: what it gives is what it draws.
    pub fn is_electric_heater(self) -> bool {
        matches!(self, EquipmentKind::RadiantPanel | EquipmentKind::Convector | EquipmentKind::ElectricTowelRail)
    }

    /// Whether it only heats, and is no radiator: no refrigerant goes to it.
    pub fn is_heater(self) -> bool {
        self.is_electric_heater() || matches!(self, EquipmentKind::UnitHeater | EquipmentKind::AirCurtain)
    }
}

/// What is drawn inside the outline of a heater, `hl` by `hw` half sizes (its back to the wall, +y).
pub(super) fn symbol(kind: EquipmentKind, hl: f64, hw: f64) -> Vec<HvacPiece> {
    let line = |a: Vec2, b: Vec2| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
    let arrow = |x: f64, from: f64, to: f64| {
        let (tip, wing) = (Vec2::new(x, to), 0.3 * (from - to));
        [line(Vec2::new(x, from), tip), line(tip, tip + Vec2::new(-0.6 * wing, wing)), line(tip, tip + Vec2::new(0.6 * wing, wing))]
    };
    match kind {
        EquipmentKind::UnitHeater => {
            // The propeller behind, the air blown out by the front.
            let (c, r) = (Vec2::new(0.0, 0.1 * hw), 0.6 * hl.min(hw));
            let d = r * std::f64::consts::FRAC_1_SQRT_2;
            let mut v = vec![HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Circle(Circle { center: v3(c), radius: r }) }];
            v.extend([line(c + Vec2::new(-d, -d), c + Vec2::new(d, d)), line(c + Vec2::new(-d, d), c + Vec2::new(d, -d))]);
            v.push(line(Vec2::new(-hl, -0.75 * hw), Vec2::new(hl, -0.75 * hw)));
            v
        }
        EquipmentKind::AirCurtain => {
            // The slot along the front, the air blown down across the door.
            let mut v = vec![line(Vec2::new(-0.95 * hl, -0.6 * hw), Vec2::new(0.95 * hl, -0.6 * hw))];
            for k in [-0.6, 0.0, 0.6] {
                v.extend(arrow(k * hl, 0.7 * hw, -0.4 * hw));
            }
            v
        }
        _ => {
            // The resistance: a broken line from an end to the other; a radiant panel has its glowing front besides.
            const TURNS: usize = 12;
            let at = |k: usize| {
                let x = -0.8 * hl + 1.6 * hl * k as f64 / TURNS as f64;
                let y = if k == 0 || k == TURNS {
                    0.0
                } else if k % 2 == 1 {
                    0.5 * hw
                } else {
                    -0.5 * hw
                };
                Vec2::new(x, y)
            };
            let mut v: Vec<HvacPiece> = (0..TURNS).map(|k| line(at(k), at(k + 1))).collect();
            match kind {
                EquipmentKind::RadiantPanel => v.push(line(Vec2::new(-hl, -0.75 * hw), Vec2::new(hl, -0.75 * hw))),
                EquipmentKind::ElectricTowelRail => v.push(line(Vec2::new(-hl, 0.75 * hw), Vec2::new(hl, 0.75 * hw))),
                _ => {}
            }
            v
        }
    }
}

/// The models of the library.
pub(super) fn models() -> Vec<EquipmentModel> {
    let model =
        |name: String, kind: EquipmentKind, kw: f64, electric_kw: Option<f64>, (length_mm, width_mm, height_mm): (f64, f64, f64)| EquipmentModel {
            name,
            kind,
            reference: String::new(),
            capacity_kw: None,
            heating_kw: Some(kw),
            electric_kw,
            length_mm,
            width_mm,
            height_mm,
            weight_kg: None,
            fans: 0,
            connections: String::new(),
            water: None,
            air_m3h: None,
            noise_dba: None,
        };
    let mut v = Vec::new();
    for (kw, panel, convector) in
        [(0.5, 450.0, 400.0), (0.75, 550.0, 450.0), (1.0, 600.0, 450.0), (1.25, 750.0, 550.0), (1.5, 850.0, 600.0), (2.0, 1050.0, 750.0)]
    {
        v.push(model(format!("Radiant panel {kw} kW"), EquipmentKind::RadiantPanel, kw, Some(kw), (panel, 120.0, 450.0)));
        v.push(model(format!("Electric convector {kw} kW"), EquipmentKind::Convector, kw, Some(kw), (convector, 80.0, 450.0)));
    }
    for (kw, h) in [(0.3, 800.0), (0.5, 1000.0), (0.75, 1400.0), (1.0, 1700.0)] {
        v.push(model(format!("Electric towel rail 500x{h} {kw} kW"), EquipmentKind::ElectricTowelRail, kw, Some(kw), (500.0, 100.0, h)));
    }
    for (kw, side, deep) in [
        (5.0, 450.0, 350.0),
        (10.0, 500.0, 350.0),
        (15.0, 550.0, 400.0),
        (20.0, 650.0, 400.0),
        (30.0, 750.0, 450.0),
        (45.0, 850.0, 500.0),
        (60.0, 1000.0, 550.0),
    ] {
        v.push(model(format!("Unit heater {kw} kW"), EquipmentKind::UnitHeater, kw, None, (side, deep, side)));
    }
    for (l, kw) in [(1000.0, 6.0), (1500.0, 9.0), (2000.0, 12.0)] {
        v.push(model(format!("Air curtain {l} electric {kw} kW"), EquipmentKind::AirCurtain, kw, Some(kw), (l, 250.0, 220.0)));
        v.push(model(format!("Air curtain {l} water {kw} kW"), EquipmentKind::AirCurtain, kw, None, (l, 300.0, 250.0)));
    }
    v
}
