//! The heaters that are no water radiator, and the fans alone on a roof or on a duct.

use cadcraft_doc::{AhuKind, AhuParams, EquipmentKind, EquipmentParams, RiserSize};

use crate::scene::DEFAULT_ALTITUDE_MM;
use crate::shapes::{Axis, Kit, Of};

/// How high an air unit is, and its underside over its floor, mm. A duct fan nothing places is on the axis of its duct.
pub(crate) fn unit_place(a: &AhuParams) -> (f64, f64) {
    let h = a.height_mm.unwrap_or(match a.kind {
        AhuKind::DoubleFlow => 450.0,
        AhuKind::DuctFan => a.depth_mm,
        AhuKind::RoofFan => a.width_mm * 0.8,
        _ => 1000.0,
    });
    let tall = match a.port_sizes.first().copied().flatten() {
        Some(RiserSize::Round { diameter_mm }) => diameter_mm,
        Some(RiserSize::Rectangular { height_mm, .. }) => height_mm,
        None => h * 0.6,
    };
    let usual = if a.kind == AhuKind::DuctFan { DEFAULT_ALTITUDE_MM + (tall - h) / 2.0 } else { 0.0 };
    (h, a.bottom_mm.unwrap_or(usual))
}

impl Kit<'_> {
    /// A heater in a box (`hx`, `hy` half sizes, `h` high), its back (+y) to the wall.
    pub(crate) fn heater(&mut self, q: &EquipmentParams) {
        use EquipmentKind as K;
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let x = (-hx, hx);
        match q.kind {
            K::RadiantPanel => {
                // The glowing front stands off its casing; the air goes out over it.
                let front = -hy + hy * 0.3;
                self.block((-hx * 0.97, hx * 0.97), (front, hy), (h * 0.04, h * 0.97), Of::White);
                self.block((-hx * 0.92, hx * 0.92), (front, hy * 0.6), (h * 0.97, h * 0.975), Of::Dark);
                self.block(x, (-hy, front - hy * 0.08), (0.0, h), Of::White);
                self.block((-hx * 0.9, hx * 0.9), (front - hy * 0.08, front), (h * 0.1, h * 0.9), Of::Dark);
                self.knob(hx, hy, h);
            }
            K::Convector => {
                self.block(x, (-hy, hy), (h * 0.05, h), Of::White);
                self.block((-hx * 0.96, hx * 0.96), (-hy * 0.8, hy * 0.9), (0.0, h * 0.05), Of::Dark);
                self.louvre((-hx * 0.9, hx * 0.9), (h * 0.74, h * 0.92), -hy - 5.0, 4.5, false, 14.0);
                self.knob(hx, hy, h);
            }
            K::UnitHeater => {
                // The propeller at the back, the coil, and the blades that aim the air.
                let (low, high) = (h * 0.03, h * 0.97);
                self.block(x, (-hy * 0.8, hy * 0.35), (0.0, h), Of::Case);
                let r = 0.45 * h.min(2.0 * hx);
                self.fan((0.0, 0.0, h / 2.0), Axis::Y, hy * 0.36, hy * 0.9, r);
                self.block((-hx * 0.94, hx * 0.94), (-hy * 0.82, -hy * 0.8), (low, high), Of::Coil);
                for (a, b) in [(-hx, -hx * 0.94), (hx * 0.94, hx)] {
                    self.block((a, b), (-hy, -hy * 0.8), (0.0, h), Of::Case);
                }
                self.louvre((-hx * 0.94, hx * 0.94), (low, high), -hy, hy * 0.17, false, 60.0);
                for x in [-hx - 6.0, hx] {
                    self.block((x, x + 6.0), (-20.0, 20.0), (h * 0.3, h + 120.0), Of::Steel);
                }
                self.water_ends((hx, -hy * 0.35), (h * 0.2, h * 0.8));
            }
            K::AirCurtain => {
                // Rounded in front, air in by its front, out by a slot along its underside.
                let side = [(hy, 0.0), (hy, h), (-hy * 0.55, h), (-hy * 0.9, h * 0.86), (-hy, h * 0.6), (-hy, h * 0.12), (-hy * 0.85, 0.0)];
                self.along(x, &side, Of::Case);
                self.louvre((-hx * 0.94, hx * 0.94), (h * 0.18, h * 0.56), -hy - 6.0, 5.5, false, 18.0);
                self.block((-hx * 0.95, hx * 0.95), (-hy * 0.75, -hy * 0.45), (-2.0, 0.0), Of::Dark);
                if q.electric_kw.is_none() {
                    self.water_ends((hx, hy * 0.4), (h * 0.3, h * 0.7));
                }
            }
            _ => {}
        }
    }

    /// The thermostat of an electric heater, on top of its right end.
    fn knob(&mut self, hx: f64, hy: f64, h: f64) {
        self.block((hx * 0.72, hx * 0.94), (-hy * 0.2, hy * 0.6), (h - 1.0, h + 4.0), Of::Panel);
        self.rod((hx * 0.83, hy * 0.2, 0.0), Axis::Z, (h + 4.0, h + 14.0), (hy * 0.28).min(14.0), Of::Dark);
    }

    /// The flow and the return out of a right end at `x`, `y`.
    fn water_ends(&mut self, (x, y): (f64, f64), (low, high): (f64, f64)) {
        for z in [low, high] {
            self.rod((0.0, y, z), Axis::X, (x, x + 70.0), 11.0, Of::Copper);
        }
    }

    /// An extract fan on its curb: the cap over the wheel, open all round.
    pub(crate) fn roof_fan(&mut self, (hx, hy, h): (f64, f64, f64)) {
        let r = hx.min(hy);
        self.block((-hx, hx), (-hy, hy), (0.0, h * 0.06), Of::Galvanised);
        self.block((-hx * 0.86, hx * 0.86), (-hy * 0.86, hy * 0.86), (h * 0.06, h * 0.42), Of::Galvanised);
        let c = (0.0, 0.0, 0.0);
        self.cone(c, Axis::Z, (h * 0.42, h * 0.47), (r * 0.94, r * 0.94), Of::Case, true);
        self.rod(c, Axis::Z, (h * 0.47, h * 0.68), r * 0.6, Of::Dark);
        for k in 0..12 {
            let (s, k) = (std::f64::consts::TAU * f64::from(k) / 12.0).sin_cos();
            self.rod((k * r * 0.84, s * r * 0.84, 0.0), Axis::Z, (h * 0.47, h * 0.68), r * 0.02, Of::Steel);
        }
        self.cone(c, Axis::Z, (h * 0.68, h * 0.74), (r * 0.97, r * 0.97), Of::Case, true);
        self.cone(c, Axis::Z, (h * 0.74, h), (r * 0.97, r * 0.35), Of::Case, true);
    }

    /// A round fan in line on its duct, its clamps, its terminal box, and what it hangs from.
    pub(crate) fn duct_fan(&mut self, (hx, hy, h): (f64, f64, f64)) {
        let (r, c) = (hy.min(h / 2.0), (0.0, 0.0, h / 2.0));
        let (neck, body) = (r * 0.8, hx * 0.5);
        self.cone(c, Axis::X, (-hx, -body), (neck, r), Of::Case, true);
        self.cone(c, Axis::X, (-body, body), (r, r), Of::Case, false);
        self.cone(c, Axis::X, (body, hx), (r, neck), Of::Case, true);
        for x in [-body, body] {
            self.rod(c, Axis::X, (x - 6.0, x + 6.0), r + 3.0, Of::Steel);
        }
        self.block((-body * 0.5, body * 0.5), (-r - 28.0, -r * 0.9), (h / 2.0 - r * 0.3, h / 2.0 + r * 0.3), Of::Dark);
        for y in [-r * 0.6, r * 0.6] {
            self.rod((0.0, y, 0.0), Axis::Z, (h / 2.0 + r * 0.78, h + 150.0), 4.0, Of::Steel);
        }
    }
}
