//! The outlets of a workstation, and the devices of a fire alarm.

use cadcraft_doc::{DeviceKind, DeviceParams};

use crate::shapes::{Axis, Kit, Of};

impl Kit<'_> {
    /// The round of a power outlet at `x`, on a face `deep` out from the wall.
    fn power_outlet(&mut self, x: f64, h: f64, deep: f64) {
        self.disc((x, -deep - 0.6, h), Axis::Y, 21.0, Of::Panel);
        for p in [-9.5, 9.5] {
            self.disc((x + p, -deep - 1.2, h - 2.0), Axis::Y, 3.2, Of::Dark);
        }
        self.block((x - 2.5, x + 2.5), (-deep - 9.0, -deep - 0.6), (h + 8.0, h + 13.0), Of::Steel);
    }

    pub(crate) fn outlets(&mut self, dv: &DeviceParams) {
        let h = dv.height_mm;
        match dv.kind {
            DeviceKind::Socket32A => {
                // A round body on its box, its cap over the pins.
                self.plate(h, (100.0, 110.0), 45.0);
                self.rod((0.0, 0.0, h), Axis::Y, (-80.0, -45.0), 38.0, Of::Dark);
                self.rod((0.0, 0.0, h), Axis::Y, (-90.0, -80.0), 42.0, Of::Red);
                self.block((-15.0, 15.0), (-88.0, -45.0), (h + 40.0, h + 52.0), Of::Red);
            }
            DeviceKind::FloorBox => {
                // Its frame and its lid, a little over the floor, with the way out of the cables.
                self.block((-130.0, 130.0), (-130.0, 130.0), (h, h + 4.0), Of::Steel);
                self.block((-112.0, 112.0), (-112.0, 112.0), (h + 4.0, h + 6.0), Of::Panel);
                self.block((-60.0, 60.0), (-108.0, -84.0), (h + 6.0, h + 7.0), Of::Dark);
                self.block((-25.0, 25.0), (70.0, 90.0), (h + 6.0, h + 7.0), Of::Dark);
            }
            _ => {
                // One plate: the power outlets, then the network ones.
                let (power, data) = dv.outlets();
                let (wide, narrow, deep) = (60.0, 32.0, if dv.kind.is_outlet_block() { 45.0 } else { 11.0 });
                let whole = f64::from(power) * wide + f64::from(data) * narrow + 24.0;
                self.plate(h, (whole, 80.0), deep);
                let left = -whole / 2.0 + 12.0;
                for k in 0..power {
                    self.power_outlet(left + wide * (f64::from(k) + 0.5), h, deep);
                }
                for k in 0..data {
                    let x = left + wide * f64::from(power) + narrow * (f64::from(k) + 0.5);
                    self.on((x - 9.0, x + 9.0), (h - 8.0, h + 8.0), deep, 0.8, Of::Dark);
                }
            }
        }
    }

    pub(crate) fn fire_alarm(&mut self, dv: &DeviceParams) {
        let h = dv.height_mm;
        match dv.kind {
            DeviceKind::SmokeDetector | DeviceKind::HeatDetector => {
                // Its base on the ceiling and its head: the slots smoke comes in by, or the probe of heat.
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 12.0, h), 52.0, Of::White);
                if dv.kind == DeviceKind::SmokeDetector {
                    self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 24.0, h - 12.0), 40.0, Of::Dark);
                    self.cone((0.0, 0.0, 0.0), Axis::Z, (h - 46.0, h - 24.0), (30.0, 48.0), Of::White, true);
                } else {
                    self.cone((0.0, 0.0, 0.0), Axis::Z, (h - 34.0, h - 12.0), (24.0, 48.0), Of::White, true);
                    self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 52.0, h - 34.0), 6.0, Of::Steel);
                    self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 55.0, h - 52.0), 16.0, Of::White);
                }
                self.block((40.0, 46.0), (-3.0, 3.0), (h - 16.0, h - 11.0), Of::Red);
            }
            DeviceKind::ManualCallPoint => {
                self.block((-46.0, 46.0), (-42.0, 0.0), (h - 46.0, h + 46.0), Of::Red);
                self.on((-30.0, 30.0), (h - 26.0, h + 26.0), 42.0, 1.5, Of::White);
                self.disc((0.0, -44.0, h), Axis::Y, 9.0, Of::Dark);
            }
            DeviceKind::Siren => {
                // Its base and its round mouth.
                self.rod((0.0, 0.0, h), Axis::Y, (-35.0, 0.0), 48.0, Of::Red);
                self.cone((0.0, 0.0, h), Axis::Y, (-85.0, -35.0), (44.0, 34.0), Of::Red, true);
                self.disc((0.0, -85.6, h), Axis::Y, 34.0, Of::Dark);
            }
            DeviceKind::WarningLight => {
                self.rod((0.0, 0.0, h), Axis::Y, (-30.0, 0.0), 48.0, Of::White);
                self.cone((0.0, 0.0, h), Axis::Y, (-65.0, -30.0), (28.0, 42.0), Of::Red, true);
            }
            _ => {
                // The panel: its door, its screen, its lights and its keys.
                let (tall, w, d) = dv.board_mm();
                let (x, z) = ((-w / 2.0, w / 2.0), (h, h + tall));
                self.block(x, (-d, 0.0), z, Of::Panel);
                self.on((x.0 + w * 0.04, x.1 - w * 0.04), (h + tall * 0.04, h + tall * 0.96), d, 4.0, Of::White);
                self.on((x.0 + w * 0.10, x.1 - w * 0.10), (h + tall * 0.84, h + tall * 0.92), d + 4.0, 1.0, Of::Red);
                self.on((x.0 + w * 0.12, w * 0.12), (h + tall * 0.55, h + tall * 0.76), d + 4.0, 1.0, Of::Dark);
                for (k, m) in [Of::Red, Of::Yellow, Of::Green].into_iter().enumerate() {
                    self.disc((w * 0.28, -d - 5.0, h + tall * (0.73 - 0.075 * k as f64)), Axis::Y, w * 0.02, m);
                }
                for k in 0..5 {
                    let c = w * (-0.32 + 0.16 * f64::from(k));
                    self.on((c - w * 0.045, c + w * 0.045), (h + tall * 0.34, h + tall * 0.42), d + 4.0, 3.0, Of::Panel);
                }
            }
        }
    }
}
