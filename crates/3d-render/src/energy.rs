//! The devices of a photovoltaic installation and the charging point, as generic products: x along the wall, the back at y 0, the front
//! towards −y.

use cadcraft_doc::{DeviceKind, DeviceParams};

use crate::runs::{Station, round};
use crate::shapes::{Axis, Kit, Of, Span};

impl Kit<'_> {
    /// A device drawn as a box, its underside at its fitting height.
    pub(crate) fn energy(&mut self, dv: &DeviceParams) {
        use DeviceKind as D;
        let (tall, w, d) = dv.board_mm();
        let (z, x) = (dv.height_mm, (-w / 2.0, w / 2.0));
        let top = z + tall;
        match dv.kind {
            D::StringInverter | D::HybridInverter => self.inverter((w, d), (z, top), dv.kind == D::HybridInverter),
            D::WallBattery => {
                self.block((x.0 + 15.0, x.1 - 15.0), (-d * 0.35, 0.0), (z + 15.0, top - 15.0), Of::Sheet);
                self.block(x, (-d, -d * 0.35), (z, top), Of::White);
                // What it holds, as a line of light.
                self.on((-w * 0.32, w * 0.32), (z + tall * 0.80, z + tall * 0.80 + 12.0), d, 1.0, Of::Dark);
                self.on((-w * 0.32, w * 0.12), (z + tall * 0.80, z + tall * 0.80 + 12.0), d + 1.0, 1.0, Of::Green);
                self.glands(&[-w * 0.3, -w * 0.2], (-d * 0.18, z), 11.0);
            }
            D::FloorBattery => self.battery_stack((w, d), (z, top)),
            D::DcBox | D::AcBox | D::SurgeBox => self.protection(dv.kind, (w, d), (z, top)),
            D::JunctionBox => {
                self.block(x, (-d * 0.85, 0.0), (z, top), Of::Panel);
                self.block((x.0 + 4.0, x.1 - 4.0), (-d, -d * 0.85), (z + 4.0, top - 4.0), Of::Panel);
                for (sx, sz) in [(-1.0, z + 18.0), (1.0, z + 18.0), (-1.0, top - 18.0), (1.0, top - 18.0)] {
                    self.disc((sx * (w / 2.0 - 18.0), -d - 0.5, sz), Axis::Y, 6.0, Of::Dark);
                }
                self.glands(&[-w * 0.25, 0.0, w * 0.25], (-d * 0.45, z), 11.0);
            }
            D::EmergencyCutOff => {
                let c = (0.0, 0.0, z + tall / 2.0);
                self.block(x, (-d * 0.6, 0.0), (z, top), Of::Yellow);
                self.rod(c, Axis::Y, (-d * 0.72, -d * 0.6), w * 0.17, Of::Dark);
                self.cone(c, Axis::Y, (-d, -d * 0.72), (w * 0.26, w * 0.30), Of::Red, true);
            }
            D::ProductionMeter => {
                self.block(x, (-d, 0.0), (z, top), Of::White);
                self.on((-w * 0.36, w * 0.36), (z + tall * 0.58, z + tall * 0.84), d, 1.0, Of::Dark);
                self.on((-w * 0.36, w * 0.36), (z + tall * 0.08, z + tall * 0.34), d, 3.0, Of::Panel);
                self.disc((-w * 0.3, -d - 1.0, z + tall * 0.46), Axis::Y, 4.0, Of::Red);
                self.disc((w * 0.26, -d - 1.0, z + tall * 0.46), Axis::Y, 8.0, Of::Green);
            }
            D::Gateway => {
                self.block(x, (-d, 0.0), (z, top), Of::White);
                for k in 0..4 {
                    self.disc(
                        (-w * 0.32 + 16.0 * f64::from(k), -d - 0.6, z + tall * 0.72),
                        Axis::Y,
                        3.5,
                        if k == 3 { Of::Yellow } else { Of::Green },
                    );
                }
                for sx in [-0.38, 0.38] {
                    self.rod((sx * w, -d / 2.0, 0.0), Axis::Z, (top, top + tall * 0.8), 5.0, Of::Dark);
                }
            }
            D::ChargingPoint => self.charging_point((w, d), (z, top)),
            D::EarthBar => {
                for sx in [-0.38, 0.38] {
                    self.rod((sx * w, 0.0, z + tall / 2.0), Axis::Y, (-d * 0.7, 0.0), 14.0, Of::Red);
                }
                self.block(x, (-d * 0.85, -d * 0.7), (z + tall * 0.3, z + tall * 0.7), Of::Copper);
                let n = (w / 45.0).floor().clamp(2.0, 20.0);
                for k in 0..n as u32 {
                    let sx = x.0 + w * (f64::from(k) + 0.5) / n;
                    self.rod((sx, 0.0, z + tall / 2.0), Axis::Y, (-d, -d * 0.85), 8.0, Of::Steel);
                }
            }
            _ => self.block(x, (-d, 0.0), (z, top), Of::Panel),
        }
    }

    /// Cable glands under a box: at `xs`, about `y`, from `z` down.
    fn glands(&mut self, xs: &[f64], (y, z): (f64, f64), r: f64) {
        for x in xs {
            self.rod((*x, y, 0.0), Axis::Z, (z - 22.0, z), r, Of::Dark);
        }
    }

    /// An inverter: its heat sink at the back, its cover, its display, its switch and its connectors below.
    fn inverter(&mut self, (w, d): (f64, f64), (z, top): Span, hybrid: bool) {
        let (hw, tall) = (w / 2.0, top - z);
        let front = -d;
        let n = (w / 28.0).floor().clamp(4.0, 24.0);
        for k in 0..n as u32 {
            let c = -hw + w * (f64::from(k) + 0.5) / n;
            self.block((c - 3.0, c + 3.0), (-d * 0.42, -15.0), (z + 20.0, top - 8.0), Of::Sheet);
        }
        self.block((-hw * 0.6, hw * 0.6), (-15.0, 0.0), (z + tall * 0.3, top - tall * 0.15), Of::Steel);
        self.block((-hw, hw), (-d * 0.85, -d * 0.42), (z, top), Of::White);
        // The cover, its edges cut back.
        let ring = |s: &Self, y: f64, m: f64| [s.at(-hw + m, y, z + m), s.at(hw - m, y, z + m), s.at(hw - m, y, top - m), s.at(-hw + m, y, top - m)];
        let (back, face) = (ring(self, -d * 0.85, 0.0), ring(self, front, 14.0));
        self.sides(&back, &face, Of::White, true);
        self.face(&face, Of::White, true);
        self.on((-hw * 0.42, hw * 0.42), (z + tall * 0.62, z + tall * 0.78), d, 1.0, Of::Dark);
        self.on((-hw * 0.36, hw * 0.10), (z + tall * 0.66, z + tall * 0.74), d + 1.0, 0.5, Of::Lamp);
        self.on((-hw + 14.0, hw - 14.0), (z + tall * 0.18, z + tall * 0.18 + 6.0), d, 0.6, if hybrid { Of::Green } else { Of::Dark });
        self.disc((hw * 0.30, -d - 1.6, z + tall * 0.70), Axis::Y, 5.0, Of::Green);
        // Its switch on direct current, on the side.
        self.rod((0.0, -d * 0.62, z + tall * 0.12), Axis::X, (hw, hw + 26.0), 17.0, Of::Dark);
        self.block((hw + 26.0, hw + 32.0), (-d * 0.62 - 4.0, -d * 0.62 + 4.0), (z + tall * 0.12 - 16.0, z + tall * 0.12 + 16.0), Of::Red);
        // Its strings, by pairs, then the network; a hybrid one has the battery too.
        let pairs = if hybrid { [-0.72, -0.60, -0.36, -0.24] } else { [-0.78, -0.66, -0.50, -0.38] };
        self.glands(&pairs.map(|k| k * hw), (-d * 0.62, z), 8.0);
        self.glands(&[hw * 0.55], (-d * 0.62, z), 17.0);
        if hybrid {
            self.glands(&[0.0, hw * 0.16], (-d * 0.62, z), 12.0);
        }
    }

    /// A battery on the floor: its foot, its modules one on the other, its head.
    fn battery_stack(&mut self, (w, d): (f64, f64), (z, top): Span) {
        let (hw, foot, head) = (w / 2.0, 50.0_f64.min((top - z) * 0.1), 130.0_f64.min((top - z) * 0.2));
        self.block((-hw + 25.0, hw - 25.0), (-d + 25.0, -10.0), (z, z + foot), Of::Dark);
        let (z0, z1) = (z + foot, top - head);
        let n = ((z1 - z0) / 260.0).round().clamp(1.0, 12.0);
        let step = (z1 - z0) / n;
        for k in 0..n as u32 {
            let low = z0 + step * f64::from(k);
            self.block((-hw + 6.0, hw - 6.0), (-d + 6.0, 0.0), (low, low + 8.0), Of::Dark);
            self.block((-hw, hw), (-d, 0.0), (low + 8.0, low + step), Of::White);
        }
        self.block((-hw + 6.0, hw - 6.0), (-d + 6.0, 0.0), (z1, z1 + 8.0), Of::Dark);
        self.block((-hw, hw), (-d, 0.0), (z1 + 8.0, top), Of::Sheet);
        // What it holds, in five marks, and its switch.
        for k in 0..5 {
            let x = -hw * 0.5 + 24.0 * f64::from(k);
            self.on((x, x + 16.0), (z1 + head * 0.5, z1 + head * 0.5 + 9.0), d, 1.0, if k < 4 { Of::Green } else { Of::Dark });
        }
        self.rod((hw * 0.62, 0.0, z1 + head * 0.54), Axis::Y, (-d - 9.0, -d), 15.0, Of::Red);
    }

    /// A protection box: its row of switchgear behind a clear lid.
    fn protection(&mut self, kind: DeviceKind, (w, d): (f64, f64), (z, top): Span) {
        let (hw, tall) = (w / 2.0, top - z);
        let (rim, deep) = (w * 0.1, d * 0.4);
        self.block((-hw, hw), (-d + deep, 0.0), (z, top), Of::Panel);
        for (x, zs) in [
            ((-hw, -hw + rim), (z, top)),
            ((hw - rim, hw), (z, top)),
            ((-hw + rim, hw - rim), (z, z + tall * 0.24)),
            ((-hw + rim, hw - rim), (top - tall * 0.24, top)),
        ] {
            self.block(x, (-d, -d + deep), zs, Of::Panel);
        }
        let (left, wide, mid) = (-hw + rim + 6.0, w - 2.0 * rim - 12.0, z + tall / 2.0);
        let n = (wide / 36.0).floor().clamp(2.0, 18.0);
        let flag = match kind {
            DeviceKind::DcBox => Of::Red,
            DeviceKind::AcBox => Of::Dark,
            _ => Of::Green,
        };
        let face = -d + deep;
        for k in 0..n as u32 {
            let (a, b) = (left + wide * f64::from(k) / n + 1.0, left + wide * f64::from(k + 1) / n - 1.0);
            self.block((a, b), (face - deep * 0.55, face), (mid - tall * 0.2, mid + tall * 0.2), Of::White);
            self.block((a + 9.0, b - 9.0), (face - deep * 0.75, face - deep * 0.55), (mid - tall * 0.05, mid + tall * 0.05), flag);
        }
        let pane = [(-hw + rim, z + tall * 0.24), (hw - rim, z + tall * 0.24), (hw - rim, top - tall * 0.24), (-hw + rim, top - tall * 0.24)];
        self.face(&pane.map(|(x, z)| self.at(x, -d + 3.0, z)), Of::Glass, true);
        if kind != DeviceKind::SurgeBox {
            // The warning of a photovoltaic circuit.
            self.on((-w * 0.24, w * 0.24), (z + tall * 0.08, z + tall * 0.17), d, 0.6, Of::Yellow);
        }
        self.glands(&[-w * 0.28, -w * 0.1, w * 0.1, w * 0.28], (-d * 0.35, z), 10.0);
    }

    /// A charging point: its cover, its ring of light, its plug in its holder and the cable hung below.
    fn charging_point(&mut self, (w, d): (f64, f64), (z, top): Span) {
        let (hw, tall) = (w / 2.0, top - z);
        // An upright shape with round corners.
        let ring = |s: &Self, y: f64, m: f64| -> Vec<_> {
            (0..32)
                .map(|k| (f64::from(k) / 32.0 * std::f64::consts::TAU).sin_cos())
                .map(|(sn, c)| (c.abs().powf(0.4) * c.signum(), sn.abs().powf(0.4) * sn.signum()))
                .map(|(c, sn)| s.at(c * (hw - m), y, z + tall / 2.0 + sn * (tall / 2.0 - m)))
                .collect()
        };
        let (back, edge, face) = (ring(self, 0.0, 0.0), ring(self, -d * 0.6, 0.0), ring(self, -d * 0.72, 14.0));
        self.sides(&back, &edge, Of::White, false);
        self.sides(&edge, &face, Of::White, false);
        self.face(&face, Of::White, true);
        let c = |y: f64, k: f64| (0.0, y * d, z + tall * k);
        self.disc(c(-0.725, 0.72), Axis::Y, w * 0.24, Of::Green);
        self.disc(c(-0.73, 0.72), Axis::Y, w * 0.21, Of::Dark);
        // The plug: its collar, its body, its handle down.
        self.rod(c(0.0, 0.36), Axis::Y, (-d * 0.8, -d * 0.72), w * 0.14, Of::Dark);
        self.rod(c(0.0, 0.36), Axis::Y, (-d, -d * 0.8), w * 0.10, Of::Sheet);
        let (y, from) = (-d * 0.93, z + tall * 0.36);
        // The cable: down from the plug, and back up to the underside.
        let low = z - 380.0_f64.min(z * 0.7).max(0.0);
        let turn = |k: f64| (-hw * 0.35 + hw * 0.35 * (k * std::f64::consts::PI).cos(), low + 60.0 - 60.0 * (k * std::f64::consts::PI).sin());
        let mut path = vec![(0.0, y, from)];
        path.extend((0..=10).map(|k| turn(f64::from(k) / 10.0)).map(|(x, z)| (x, y * 0.8, z)));
        path.push((-hw * 0.7, -d * 0.4, z + 4.0));
        let path: Vec<Station> =
            path.into_iter().map(|(x, y, z)| Station { p: self.at(x, y, z), wide: 1.0, tall: 1.0, across: 0.0, lift: 0.0 }).collect();
        self.scene.brush = crate::finish::of("dark");
        self.scene.carry(&path, &round(8.0 / self.mm), true, (self.ink, self.handle));
    }
}
