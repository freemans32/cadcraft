//! What stands in the rooms: sanitary fixtures, electrical devices and boards, control devices,
//! duct accessories and furniture. Shapes of our own, put together with [`Kit`]. A fixture's back is
//! against the wall at y = 0 and it stands toward −y; heights are from the underside the drawing gives.

use std::f64::consts::TAU;

use cadcraft_doc::{AccessoryKind, AccessoryParams, ControlKind, DeviceKind, DeviceParams, FurnitureParams, HoodModel, SanitaryKind, SanitaryParams};
use cadcraft_geom::Vec3;

use crate::shapes::{Axis, Kit, Of, Span};

/// Sides of a rounded outline: a multiple of eight, for its corners to be points of it.
const ROUND: usize = 24;
/// Height of a worktop and of the appliances under it, mm.
const COUNTER_MM: f64 = 850.0;

/// A rounded outline: its middle, its half sides, and how square it is (2: an ellipse).
#[derive(Clone, Copy)]
struct Oval {
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
    square: f64,
}

const fn oval(x: f64, y: f64, rx: f64, ry: f64) -> Oval {
    Oval { x, y, rx, ry, square: 2.0 }
}

const fn squarish(x: f64, y: f64, rx: f64, ry: f64) -> Oval {
    Oval { x, y, rx, ry, square: 9.0 }
}

impl Kit<'_> {
    fn ring(&self, o: Oval, z: f64) -> Vec<Vec3> {
        let p = |v: f64| v.abs().powf(2.0 / o.square) * v.signum();
        (0..ROUND).map(|k| (k as f64 / ROUND as f64 * TAU).sin_cos()).map(|(s, c)| self.at(o.x + p(c) * o.rx, o.y + p(s) * o.ry, z)).collect()
    }

    /// A solid between two rounded outlines.
    fn loft(&mut self, (a, za): (Oval, f64), (b, zb): (Oval, f64), m: Of) {
        let (low, high) = (self.ring(a, za), self.ring(b, zb));
        self.sides(&low, &high, m, false);
        self.face(&low, m, true);
        self.face(&high, m, true);
    }

    /// A basin: its outside from `foot` up to `rim`, and the bowl in it from `mouth` down to `floor`.
    fn basin(&mut self, foot: (Oval, f64), rim: (Oval, f64), mouth: Oval, floor: (Oval, f64), m: Of) {
        let (a, b) = (self.ring(foot.0, foot.1), self.ring(rim.0, rim.1));
        let (c, d) = (self.ring(mouth, rim.1), self.ring(floor.0, floor.1));
        self.sides(&a, &b, m, false);
        self.sides(&b, &c, m, false);
        self.sides(&c, &d, m, false);
        self.face(&d, m, false);
        for r in [&a, &b, &c] {
            self.outline(r);
        }
        let (x, y) = (floor.0.x, floor.0.y);
        self.disc((x, y, floor.1 + 1.5), Axis::Z, 22.0, Of::Chrome);
    }

    /// A round face about `c`, square to `axis`.
    pub(crate) fn disc(&mut self, c: (f64, f64, f64), axis: Axis, r: f64, m: Of) {
        let ring = self.circle(c, axis, r);
        self.face(&ring, m, false);
    }

    /// A mixer tap standing at (`x`, `y`, `z`), its spout toward −y.
    fn mixer(&mut self, (x, y, z): (f64, f64, f64), tall: f64, reach: f64) {
        self.rod((x, y, 0.0), Axis::Z, (z, z + tall), 13.0, Of::Chrome);
        self.block((x - 10.0, x + 10.0), (y - reach, y), (z + tall * 0.72, z + tall * 0.72 + 16.0), Of::Chrome);
        self.block((x - 7.0, x + 7.0), (y - 45.0, y + 10.0), (z + tall, z + tall + 9.0), Of::Chrome);
    }

    /// A plate on the wall about height `z`, `w` wide and `h` high.
    pub(crate) fn plate(&mut self, z: f64, (w, h): (f64, f64), deep: f64) {
        self.block((-w / 2.0, w / 2.0), (-deep, 0.0), (z - h / 2.0, z + h / 2.0), Of::White);
    }

    /// Something on the face `deep` out from the wall: `x` and `z` spans, standing `out` from it.
    pub(crate) fn on(&mut self, x: Span, z: Span, deep: f64, out: f64, m: Of) {
        self.block(x, (-deep - out, -deep), z, m);
    }

    /// Four legs under the rectangle, `r` half thick.
    fn legs(&mut self, x: Span, y: Span, z: Span, r: f64) {
        for a in [x.0 + r, x.1 - r] {
            for b in [y.0 + r, y.1 - r] {
                self.block((a - r, a + r), (b - r, b + r), z, Of::Chrome);
            }
        }
    }

    /// Fronts of a cabinet on the face at `y`: `cols` by `rows`, each with its handle.
    fn fronts(&mut self, x: Span, y: f64, z: Span, (cols, rows): (u32, u32), m: Of) {
        let (w, h) = ((x.1 - x.0) / f64::from(cols), (z.1 - z.0) / f64::from(rows));
        for (c, r) in (0..cols).flat_map(|c| (0..rows).map(move |r| (c, r))) {
            let (a, b) = (x.0 + w * f64::from(c) + 3.0, z.0 + h * f64::from(r) + 3.0);
            let (a1, b1) = (a + w - 6.0, b + h - 6.0);
            self.block((a, a1), (y - 18.0, y), (b, b1), m);
            if h > w * 1.2 {
                // A door: the handle upright, on the side that opens.
                let hx = if c % 2 == 0 { a1 - 40.0 } else { a + 28.0 };
                let mid = (b + b1) / 2.0;
                self.block((hx, hx + 12.0), (y - 42.0, y - 18.0), (mid - 80.0_f64.min(h * 0.2), mid + 80.0_f64.min(h * 0.2)), Of::Chrome);
            } else {
                let mid = (a + a1) / 2.0;
                self.block((mid - w * 0.16, mid + w * 0.16), (y - 42.0, y - 18.0), (b1 - h * 0.22, b1 - h * 0.22 + 12.0), Of::Chrome);
            }
        }
    }

    // ---------- sanitary fixtures ----------

    pub fn sanitary(&mut self, p: &SanitaryParams) {
        use SanitaryKind as S;
        let (w, d) = (p.width_mm, p.depth_mm);
        let hw = w / 2.0;
        // The floor, from the height the fixture is given at.
        let floor = -self.z0;
        match p.kind {
            S::WcWallHung => {
                // Its frame's casing, the pan hung on it, the flush plate over it.
                let (sx, sy) = (w / 360.0, d / 540.0);
                let top = 760.0_f64.max(1150.0 + floor);
                self.block((-hw, hw), (-80.0 * sy, 0.0), (floor, top), Of::White);
                self.pan((sx, sy), -300.0 * sy, 225.0 * sy, -290.0, 0.0);
                self.plate_buttons(-80.0 * sy, top - 180.0);
            }
            S::WcFloor | S::WcAccessible => {
                let (sx, sy) = (w / 380.0, d / 700.0);
                let seat = if p.kind == S::WcAccessible { 470.0 } else { 400.0 };
                self.block((-110.0 * sx, 110.0 * sx), (-300.0 * sy, -20.0 * sy), (0.0, seat - 30.0), Of::White);
                self.pan((sx, sy), -450.0 * sy, 250.0 * sy, 0.0, seat);
                self.loft((squarish(0.0, -92.0 * sy, hw, 88.0 * sy), seat), (squarish(0.0, -92.0 * sy, hw, 88.0 * sy), seat + 370.0), Of::White);
                self.disc((0.0, -92.0 * sy, seat + 372.0), Axis::Z, 26.0, Of::Chrome);
                if p.kind == S::WcAccessible {
                    let (x, z) = (hw + 300.0, 750.0);
                    self.block((x - 50.0, x + 50.0), (-12.0, 0.0), (z - 180.0, z + 60.0), Of::Chrome);
                    self.rod((x, 0.0, z), Axis::Y, (-800.0, 0.0), 16.0, Of::White);
                    self.rod((x, 0.0, z - 130.0), Axis::Y, (-800.0, 0.0), 16.0, Of::White);
                    self.rod((x, -800.0, 0.0), Axis::Z, (z - 146.0, z + 16.0), 16.0, Of::White);
                }
            }
            S::Bidet => {
                let foot = oval(0.0, -d * 0.45, hw * 0.65, d * 0.36);
                let (rim, mouth) = (oval(0.0, -d / 2.0, hw, d / 2.0), oval(0.0, -d * 0.55, hw * 0.70, d * 0.34));
                self.basin((foot, 0.0), (rim, 400.0), mouth, (oval(0.0, -d * 0.55, hw * 0.3, d * 0.15), 270.0), Of::White);
                self.mixer((0.0, -60.0, 400.0), 90.0, 90.0);
            }
            S::Urinal => {
                let side = [(0.0, -80.0), (0.0, 600.0), (-0.40 * d, 560.0), (-d, 110.0), (-d, 40.0), (-0.5 * d, -80.0)];
                self.along((-hw, hw), &side, Of::White);
                // The opening, on its sloping front.
                let on = |k: &Self, x: f64, t: f64| k.at(x, -d + 0.6 * d * t - 2.0, 110.0 + 450.0 * t - 1.0);
                let hole: Vec<Vec3> =
                    (0..ROUND).map(|k| (k as f64 / ROUND as f64 * TAU).sin_cos()).map(|(s, c)| on(self, c * hw * 0.74, 0.48 + s * 0.42)).collect();
                self.face(&hole, Of::Panel, true);
                self.rod((0.0, -60.0, 0.0), Axis::Z, (590.0, 760.0), 12.0, Of::Chrome);
                self.rod((0.0, 0.0, 760.0), Axis::Y, (-85.0, 0.0), 24.0, Of::Chrome);
            }
            S::Washbasin | S::HandBasin => {
                let deep = if p.kind == S::Washbasin { 150.0 } else { 110.0 };
                let (cy, rx, ry) = (-d * 0.55, hw * 0.78, d * 0.34);
                self.basin(
                    (squarish(0.0, -d * 0.46, hw * 0.55, d * 0.34), -deep - 25.0),
                    (squarish(0.0, -d / 2.0, hw, d / 2.0), 0.0),
                    oval(0.0, cy, rx, ry),
                    (oval(0.0, cy, rx * 0.45, ry * 0.45), -deep),
                    Of::White,
                );
                self.mixer((0.0, -d * 0.13, 0.0), 120.0, d * 0.32);
                self.trap((0.0, cy), -deep - 25.0, 260.0);
            }
            S::DoubleBasin => {
                // A cabinet with its drawers, its top, and two bowls standing on it.
                self.block((-hw, hw), (-d + 20.0, 0.0), (-520.0, -25.0), Of::Wood);
                self.fronts((-hw, hw), -d + 20.0, (-520.0, -25.0), (2, 2), Of::White);
                self.block((-hw, hw), (-d, 0.0), (-25.0, 0.0), Of::Panel);
                for x in [-hw / 2.0, hw / 2.0] {
                    let (rx, ry) = (hw * 0.32, d * 0.31);
                    let y = -d * 0.56;
                    let (foot, rim) = (oval(x, y, rx * 0.7, ry * 0.7), oval(x, y, rx, ry));
                    self.basin((foot, 0.0), (rim, 110.0), oval(x, y, rx * 0.93, ry * 0.93), (oval(x, y, rx * 0.5, ry * 0.5), 15.0), Of::White);
                    self.mixer((x, -d * 0.12, 0.0), 210.0, d * 0.32);
                }
            }
            S::SinkSingle | S::SinkDouble => {
                let s = w / if p.kind == S::SinkSingle { 800.0 } else { 1200.0 };
                let bowls: &[Span] = if p.kind == S::SinkSingle { &[(-350.0, -10.0)] } else { &[(-550.0, -200.0), (-180.0, 120.0)] };
                let bowls: Vec<Span> = bowls.iter().map(|b| (b.0 * s, b.1 * s)).collect();
                let (back, front, deep) = (-80.0 * d / 500.0, -d + 60.0 * d / 500.0, 170.0);
                // The top, around the bowls.
                self.block((-hw, hw), (back, 0.0), (0.0, 8.0), Of::Chrome);
                self.block((-hw, hw), (-d, front), (0.0, 8.0), Of::Chrome);
                let mut x = -hw;
                for b in &bowls {
                    self.block((x, b.0), (front, back), (0.0, 8.0), Of::Chrome);
                    self.trough(*b, (front, back), (8.0, -deep), Of::Chrome);
                    self.disc(((b.0 + b.1) / 2.0, (front + back) / 2.0, -deep + 2.0), Axis::Z, 42.0, Of::Dark);
                    self.trap(((b.0 + b.1) / 2.0, (front + back) / 2.0), -deep, 180.0);
                    x = b.1;
                }
                self.block((x, hw), (front, back), (0.0, 8.0), Of::Chrome);
                for k in 0..7 {
                    let y = back + (front - back) * (f64::from(k) + 0.5) / 7.0;
                    self.block((x + 50.0 * s, hw - 40.0 * s), (y - 6.0, y + 6.0), (8.0, 12.0), Of::Chrome);
                }
                let tap = bowls.last().map_or(0.0, |b| b.0.max(-hw * 0.6));
                self.mixer((tap, back / 2.0, 8.0), 230.0, d * 0.4);
            }
            S::Shower => {
                let (o, i) = (squarish(0.0, -d / 2.0, hw, d / 2.0), squarish(0.0, -d / 2.0, hw - 45.0, d / 2.0 - 45.0));
                self.basin((o, 0.0), (o, 45.0), i, (squarish(0.0, -d / 2.0, hw - 60.0, d / 2.0 - 60.0), 22.0), Of::White);
                self.disc((0.0, -d / 2.0, 25.0), Axis::Z, 55.0, Of::Chrome);
                // The column on the wall: thermostat, rail, overhead rose and hand shower.
                self.rod((0.0, 0.0, 1100.0), Axis::X, (-140.0, 140.0), 22.0, Of::Chrome);
                self.rod((0.0, -45.0, 0.0), Axis::Z, (1100.0, 2120.0), 11.0, Of::Chrome);
                self.rod((0.0, 0.0, 2110.0), Axis::Y, (-d * 0.42, -45.0), 10.0, Of::Chrome);
                self.cone((0.0, -d * 0.42, 0.0), Axis::Z, (2070.0, 2100.0), (125.0, 60.0), Of::Chrome, true);
                self.cone((0.0, 0.0, 1750.0), Axis::Y, (-130.0, -60.0), (48.0, 15.0), Of::Chrome, true);
            }
            S::Bath => {
                let o = squarish(0.0, -d / 2.0, hw, d / 2.0);
                let mouth = Oval { square: 4.0, ..oval(0.0, -d / 2.0, hw - 75.0, d / 2.0 - 65.0) };
                let floor = Oval { square: 3.5, ..oval(0.0, -d / 2.0, hw - 230.0, d / 2.0 - 160.0) };
                self.basin((o, 0.0), (o, 570.0), mouth, (floor, 150.0), Of::White);
                self.rod((-hw + 250.0, 0.0, 690.0), Axis::X, (-hw + 170.0, -hw + 330.0), 22.0, Of::Chrome);
                self.block((-hw + 238.0, -hw + 262.0), (-150.0, 0.0), (672.0, 690.0), Of::Chrome);
            }
            S::SlopSink => {
                let o = squarish(0.0, -d / 2.0, hw, d / 2.0);
                let i = squarish(0.0, -d * 0.55, hw - 45.0, d * 0.45 - 35.0);
                self.basin(
                    (squarish(0.0, -d * 0.45, hw * 0.6, d * 0.35), -330.0),
                    (o, 0.0),
                    i,
                    (squarish(0.0, -d * 0.55, hw * 0.45, d * 0.22), -270.0),
                    Of::White,
                );
                self.block((-hw, hw), (-30.0, 0.0), (0.0, 130.0), Of::White);
                for k in 0..7 {
                    let x = (hw - 50.0) * (f64::from(k) / 3.0 - 1.0);
                    self.block((x - 4.0, x + 4.0), (-d + 40.0, -d * 0.14), (2.0, 10.0), Of::Chrome);
                }
                self.wall_tap(450.0);
            }
            S::FloorDrain => {
                self.block((-hw, hw), (-d, 0.0), (0.0, 4.0), Of::Chrome);
                for k in 1..=5 {
                    let y = -d * f64::from(k) / 6.0;
                    self.block((-hw * 0.8, hw * 0.8), (y - d * 0.03, y + d * 0.03), (4.0, 4.5), Of::Dark);
                }
            }
            S::WashingMachine => self.machine(w, d, COUNTER_MM, true),
            S::Dishwasher => self.dishwasher(w, d, COUNTER_MM),
            S::WaterHeater => self.water_heater(p),
            S::Tap => self.wall_tap(0.0),
            S::ShowerAccessible | S::BasinAccessible | S::BasinCollective | S::WaterFountain => self.shared_sanitary(p),
        }
    }

    /// The fixtures of places open to the public.
    fn shared_sanitary(&mut self, p: &SanitaryParams) {
        use SanitaryKind as S;
        let (hw, d, floor) = (p.width_mm / 2.0, p.depth_mm, -self.z0);
        match p.kind {
            S::ShowerAccessible => {
                // Flush with the floor: its drain, the folding seat on the wall, the bars, the thermostat beside.
                self.block((-hw, hw), (-d, 0.0), (0.0, 4.0), Of::Panel);
                self.block((-60.0, 60.0), (-d / 2.0 - 60.0, -d / 2.0 + 60.0), (4.0, 5.5), Of::Chrome);
                let seat = 480.0;
                self.block((-225.0, 225.0), (-350.0, -20.0), (seat - 25.0, seat), Of::White);
                self.block((-200.0, 200.0), (-20.0, 0.0), (seat - 90.0, seat + 30.0), Of::Steel);
                for x in [-170.0, 170.0] {
                    self.rod((x, -300.0, 0.0), Axis::Z, (4.0, seat - 25.0), 12.0, Of::Chrome);
                }
                let (bar, far) = (hw - 80.0, -d + 100.0);
                self.rod((bar, 0.0, 780.0), Axis::Y, (far, -60.0), 16.0, Of::White);
                self.rod((bar, -60.0, 0.0), Axis::Z, (780.0, 1500.0), 16.0, Of::White);
                for (y, z) in [(far, 780.0), (-60.0, 780.0), (-60.0, 1500.0)] {
                    self.rod((0.0, y, z), Axis::X, (bar, hw), 16.0, Of::White);
                }
                let x = (225.0 + bar) / 2.0;
                self.rod((0.0, -30.0, 1050.0), Axis::X, (x - 90.0, x + 90.0), 22.0, Of::Chrome);
                self.rod((x, -30.0, 0.0), Axis::Z, (1050.0, 1850.0), 11.0, Of::Chrome);
                self.cone((x, 0.0, 1650.0), Axis::Y, (-120.0, -40.0), (48.0, 15.0), Of::Chrome, true);
            }
            S::BasinAccessible => {
                // Shallow, its front hollowed, its trap back against the wall: the knees go under it.
                let (cy, rx, ry) = (-d * 0.6, hw * 0.7, d * 0.28);
                let foot = (squarish(0.0, -d * 0.48, hw * 0.8, d * 0.42), -115.0);
                self.basin(foot, (squarish(0.0, -d / 2.0, hw, d / 2.0), 0.0), oval(0.0, cy, rx, ry), (oval(0.0, cy, rx * 0.5, ry * 0.5), -95.0), Of::White);
                self.mixer((0.0, -d * 0.13, 0.0), 120.0, d * 0.36);
                self.block((-8.0, 8.0), (-d * 0.42, -d * 0.13), (129.0, 138.0), Of::Chrome);
                self.trap((0.0, -d * 0.2), -115.0, 200.0);
            }
            S::BasinCollective => {
                let (x, y) = ((-hw + 50.0, hw - 50.0), (-d + 40.0, -120.0));
                let deep = 150.0;
                // Its rim round the trough, its apron, and a splash back.
                self.block((-hw, hw), (y.1, 0.0), (-deep - 20.0, 0.0), Of::White);
                self.block((-hw, hw), (-d, y.0), (-deep - 20.0, 0.0), Of::White);
                for side in [(-hw, x.0), (x.1, hw)] {
                    self.block(side, y, (-deep - 20.0, 0.0), Of::White);
                }
                self.block(x, y, (-deep - 20.0, -deep - 2.0), Of::White);
                self.trough(x, y, (0.0, -deep), Of::White);
                self.block((-hw, hw), (-20.0, 0.0), (0.0, 150.0), Of::White);
                // As many taps as on the plan.
                let taps = (p.width_mm / 600.0).round().clamp(2.0, 12.0);
                for k in 0..taps as u32 {
                    self.mixer((-hw + p.width_mm * (f64::from(k) + 0.5) / taps, -60.0, 0.0), 130.0, 130.0);
                }
                self.disc((0.0, (y.0 + y.1) / 2.0, -deep + 1.5), Axis::Z, 30.0, Of::Chrome);
                self.trap((0.0, (y.0 + y.1) / 2.0), -deep - 20.0, 240.0);
                for x in [-hw * 0.8, hw * 0.8] {
                    self.block((x - 20.0, x + 20.0), (-d * 0.7, 0.0), (-deep - 60.0, -deep - 20.0), Of::Steel);
                }
            }
            _ => {
                // A drinking fountain: its column, its bowl, the jet and its button.
                self.block((-hw, hw), (-d, 0.0), (floor, -60.0), Of::Panel);
                self.block((-hw * 0.8, hw * 0.8), (-d - 1.0, -d), (floor + 100.0, -200.0), Of::Steel);
                let (o, i) = (squarish(0.0, -d / 2.0, hw, d / 2.0), oval(0.0, -d * 0.55, hw * 0.65, hw * 0.65));
                self.basin((o, -60.0), (o, 0.0), i, (oval(0.0, -d * 0.55, hw * 0.4, hw * 0.4), -45.0), Of::Chrome);
                self.rod((-hw * 0.6, -d * 0.12, 0.0), Axis::Z, (0.0, 45.0), 12.0, Of::Chrome);
                self.block((-hw * 0.6 - 9.0, -hw * 0.6 + 9.0), (-d * 0.3, -d * 0.12), (38.0, 52.0), Of::Chrome);
                self.rod((0.0, 0.0, -30.0), Axis::Y, (-d - 10.0, -d), 16.0, Of::Dark);
            }
        }
    }

    /// The pan of a water closet: its bowl about `y`, from `foot` to its seat at `rim`.
    fn pan(&mut self, (sx, sy): (f64, f64), y: f64, ry: f64, foot: f64, rim: f64) {
        let rx = 165.0 * sx;
        self.basin(
            (oval(0.0, y + 40.0 * sy, rx * 0.62, ry * 0.72), foot),
            (oval(0.0, y, rx, ry), rim - 22.0),
            oval(0.0, y, rx * 0.72, ry * 0.76),
            (oval(0.0, y, rx * 0.35, ry * 0.35), rim - 190.0),
            Of::White,
        );
        // The seat, on the rim.
        let rings = [(1.02, rim - 22.0), (1.02, rim), (0.66, rim), (0.66, rim - 22.0)].map(|(k, z)| self.ring(oval(0.0, y, rx * k, ry * k), z));
        for k in 0..3 {
            self.sides(&rings[k], &rings[k + 1], Of::White, false);
        }
        self.outline(&rings[1]);
        self.outline(&rings[2]);
    }

    /// A flush plate with its two buttons, on the face at `y`.
    fn plate_buttons(&mut self, y: f64, z: f64) {
        self.on((-120.0, 120.0), (z, z + 160.0), -y, 10.0, Of::Panel);
        self.on((-100.0, 15.0), (z + 25.0, z + 135.0), 10.0 - y, 3.0, Of::Chrome);
        self.on((25.0, 100.0), (z + 25.0, z + 135.0), 10.0 - y, 3.0, Of::Chrome);
    }

    /// The trap under a basin and its waste to the wall.
    fn trap(&mut self, (x, y): (f64, f64), z: f64, drop: f64) {
        self.rod((x, y, 0.0), Axis::Z, (z - drop * 0.6, z), 16.0, Of::Chrome);
        self.rod((x, y, 0.0), Axis::Z, (z - drop, z - drop * 0.45), 30.0, Of::Chrome);
        self.rod((x, 0.0, z - drop * 0.6), Axis::Y, (y, 0.0), 16.0, Of::Chrome);
    }

    /// An open box: the inside of `x` by `y`, from `z.0` down to `z.1`.
    fn trough(&mut self, x: Span, y: Span, z: Span, m: Of) {
        let ring = |k: &Self, z: f64| [k.at(x.0, y.0, z), k.at(x.1, y.0, z), k.at(x.1, y.1, z), k.at(x.0, y.1, z)];
        let (a, b) = (ring(self, z.0), ring(self, z.1));
        self.sides(&a, &b, m, true);
        self.face(&b, m, true);
    }

    fn wall_tap(&mut self, z: f64) {
        self.rod((0.0, 0.0, z), Axis::Y, (-12.0, 0.0), 28.0, Of::Chrome);
        self.rod((0.0, 0.0, z), Axis::Y, (-110.0, 0.0), 12.0, Of::Chrome);
        self.rod((0.0, -100.0, 0.0), Axis::Z, (z - 60.0, z), 11.0, Of::Chrome);
        self.rod((0.0, -45.0, 0.0), Axis::Z, (z, z + 40.0), 7.0, Of::Chrome);
        self.block((-32.0, 32.0), (-54.0, -36.0), (z + 40.0, z + 50.0), Of::Red);
    }

    /// A washing machine or a dryer: its porthole, its drawer and its programme knob.
    fn machine(&mut self, w: f64, d: f64, h: f64, drawer: bool) {
        let hw = w / 2.0;
        self.block((-hw, hw), (-d, 0.0), (0.0, h), Of::White);
        let (z, r) = (h * 0.47, hw * 0.56);
        self.rod((0.0, 0.0, z), Axis::Y, (-d - 22.0, -d), r, Of::Chrome);
        self.disc((0.0, -d - 23.0, z), Axis::Y, r * 0.78, Of::Dark);
        self.on((-hw, hw), (h * 0.86, h * 0.865), d, 0.5, Of::Dark);
        if drawer {
            self.on((-hw * 0.93, -hw * 0.4), (h * 0.885, h * 0.98), d, 5.0, Of::Panel);
        }
        self.rod((0.0, 0.0, h * 0.93), Axis::Y, (-d - 18.0, -d), 25.0, Of::Panel);
        self.on((hw * 0.35, hw * 0.85), (h * 0.90, h * 0.96), d, 1.0, Of::Dark);
    }

    fn dishwasher(&mut self, w: f64, d: f64, h: f64) {
        let hw = w / 2.0;
        self.block((-hw, hw), (-d, 0.0), (h * 0.11, h), Of::White);
        self.block((-hw, hw), (-d + 50.0, 0.0), (0.0, h * 0.11), Of::Dark);
        self.on((-hw + 3.0, hw - 3.0), (h * 0.13, h * 0.84), d, 14.0, Of::Panel);
        self.on((-hw * 0.7, hw * 0.7), (h * 0.77, h * 0.79), d + 14.0, 25.0, Of::Chrome);
        self.on((-hw * 0.5, hw * 0.5), (h * 0.89, h * 0.95), d, 1.0, Of::Dark);
    }

    // ---------- electrical devices ----------

    /// An electrical device about its height `h`: wall devices stand out from y = 0 toward −y.
    pub fn device(&mut self, dv: &DeviceParams) {
        use DeviceKind as D;
        let h = dv.height_mm;
        match dv.kind {
            D::Panel => {
                let (tall, w, d) = dv.board_mm();
                self.board((w, d), (h, h + tall));
            }
            D::Socket | D::SocketSpecial => {
                let special = dv.kind == D::SocketSpecial;
                let s = if special { 100.0 } else { 80.0 };
                self.plate(h, (s, s), 11.0);
                self.disc((0.0, -11.6, h), Axis::Y, s * 0.27, Of::Panel);
                let r = if special { 4.5 } else { 3.2 };
                for x in [-9.5, 9.5] {
                    self.disc((x, -12.2, h - 2.0), Axis::Y, r, Of::Dark);
                }
                self.block((-2.5, 2.5), (-20.0, -11.6), (h + 8.0, h + 13.0), Of::Steel);
            }
            D::DataOutlet => {
                self.plate(h, (80.0, 80.0), 11.0);
                for x in [-24.0, 6.0] {
                    self.on((x, x + 18.0), (h - 8.0, h + 8.0), 11.0, 0.8, Of::Dark);
                }
            }
            D::Switch | D::SwitchTwoWay | D::SwitchDouble | D::PushButton | D::Dimmer => {
                self.plate(h, (80.0, 80.0), 9.0);
                match dv.kind {
                    D::SwitchDouble => {
                        self.on((-26.0, -1.0), (h - 26.0, h + 26.0), 9.0, 5.0, Of::White);
                        self.on((1.0, 26.0), (h - 26.0, h + 26.0), 9.0, 5.0, Of::White);
                    }
                    D::PushButton => self.rod((0.0, 0.0, h), Axis::Y, (-15.0, -9.0), 18.0, Of::Panel),
                    D::Dimmer => self.rod((0.0, 0.0, h), Axis::Y, (-26.0, -9.0), 17.0, Of::Panel),
                    _ => self.on((-26.0, 26.0), (h - 26.0, h + 26.0), 9.0, 5.0, Of::White),
                }
            }
            D::Presence => {
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 14.0, h), 52.0, Of::White);
                self.cone((0.0, 0.0, 0.0), Axis::Z, (h - 38.0, h - 14.0), (18.0, 36.0), Of::Panel, true);
            }
            D::Light => {
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 22.0, h), 170.0, Of::White);
                self.cone((0.0, 0.0, 0.0), Axis::Z, (h - 75.0, h - 22.0), (120.0, 160.0), Of::Lamp, true);
            }
            D::Recessed => {
                self.block((-298.0, 298.0), (-298.0, 298.0), (h - 8.0, h + 50.0), Of::White);
                self.block((-275.0, 275.0), (-275.0, 275.0), (h - 11.0, h - 8.0), Of::Lamp);
            }
            D::DownLight => {
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h - 8.0, h + 60.0), 95.0, Of::White);
                self.disc((0.0, 0.0, h - 9.0), Axis::Z, 74.0, Of::Lamp);
            }
            D::StripLight => {
                self.block((-600.0, 600.0), (-40.0, 40.0), (h - 35.0, h), Of::White);
                self.taper(((-590.0, 590.0), (-32.0, 32.0), h - 75.0), ((-590.0, 590.0), (-48.0, 48.0), h - 35.0), Of::Lamp);
            }
            D::WallLight => {
                self.block((-60.0, 60.0), (-15.0, 0.0), (h - 60.0, h + 60.0), Of::Steel);
                self.loft((oval(0.0, -65.0, 80.0, 50.0), h - 75.0), (oval(0.0, -65.0, 110.0, 62.0), h + 75.0), Of::Lamp);
            }
            D::Emergency => {
                self.plate(h, (270.0, 130.0), 45.0);
                self.on((-120.0, 120.0), (h - 10.0, h + 52.0), 45.0, 14.0, Of::Lamp);
                self.on((85.0, 100.0), (h - 45.0, h - 30.0), 45.0, 1.5, Of::Green);
            }
            D::ExitSign => {
                self.plate(h, (330.0, 170.0), 40.0);
                self.on((-155.0, 155.0), (h - 75.0, h + 75.0), 40.0, 3.0, Of::Green);
                // A way out: a doorway and an arrow to it.
                self.on((70.0, 130.0), (h - 55.0, h + 55.0), 43.0, 1.0, Of::Lamp);
                self.on((-130.0, -20.0), (h - 9.0, h + 9.0), 43.0, 1.0, Of::Lamp);
                let tip = [(-25.0, -38.0), (35.0, 0.0), (-25.0, 38.0)].map(|(x, z)| self.at(x, -44.5, h + z));
                self.face(&tip, Of::Lamp, true);
            }
            D::SocketDouble | D::SocketBlock | D::FloorBox | D::Socket32A => self.outlets(dv),
            k if k.is_fire() => self.fire_alarm(dv),
            D::WifiAccessPoint | D::Camera | D::BadgeReader | D::Intercom | D::Extinguisher | D::HoseReel | D::Sprinkler => self.safety(dv),
            _ => self.energy(dv),
        }
    }

    /// A distribution board `w` by `d` (centred), its rows of breakers behind a glazed door; a tall
    /// one stands on its plinth with a door on its cables beside.
    fn board(&mut self, (w, d): (f64, f64), z: Span) {
        let (hw, hd, tall) = (w / 2.0, d / 2.0, z.1 - z.0);
        let rim = 25.0_f64.min(w * 0.08);
        let deep = 55.0_f64.min(d * 0.4);
        let foot = if tall > 1500.0 { 100.0 } else { 0.0 };
        if foot > 0.0 {
            self.block((-hw, hw), (-hd + 30.0, hd), (z.0, z.0 + foot), Of::Dark);
        }
        let z = (z.0 + foot, z.1);
        self.block((-hw, hw), (-hd + deep, hd), z, Of::Panel);
        // The edge of the box around the rows.
        self.block((-hw, -hw + rim), (-hd, -hd + deep), z, Of::Panel);
        self.block((hw - rim, hw), (-hd, -hd + deep), z, Of::Panel);
        self.block((-hw + rim, hw - rim), (-hd, -hd + deep), (z.0, z.0 + rim), Of::Panel);
        self.block((-hw + rim, hw - rim), (-hd, -hd + deep), (z.1 - rim, z.1), Of::Panel);
        // Beyond a metre wide, the cables have their own closed side.
        let right = if w > 900.0 { hw - w * 0.3 } else { hw - rim };
        if w > 900.0 {
            self.block((right, hw - rim), (-hd, -hd + deep), (z.0 + rim, z.1 - rim), Of::Panel);
            self.block((right + 30.0, right + 45.0), (-hd - 20.0, -hd), (z.0 + tall * 0.45, z.0 + tall * 0.55), Of::Dark);
        }
        let (x, zs) = ((-hw + rim, right), (z.0 + rim, z.1 - rim));
        let rows = ((zs.1 - zs.0) / 150.0).floor().clamp(1.0, 14.0);
        let step = (zs.1 - zs.0) / rows;
        let (left, wide) = (x.0 + 20.0, x.1 - x.0 - 40.0);
        let face = -hd + deep;
        for r in 0..rows as u32 {
            let mid = zs.0 + step * (f64::from(r) + 0.5);
            // The top row starts with the main breaker, the others with their earth-leakage switch.
            let first = if r + 1 == rows as u32 { 0.28 } else { 0.16 };
            self.block((left, left + wide * first), (face - 18.0, face), (mid - 43.0, mid + 43.0), Of::Panel);
            self.block((left + wide * first + 4.0, left + wide), (face - 14.0, face), (mid - 40.0, mid + 40.0), Of::White);
            self.block((left + wide * first * 0.4, left + wide * first * 0.6), (face - 28.0, face - 18.0), (mid - 9.0, mid + 9.0), Of::Dark);
            let n = ((wide * (1.0 - first)) / 36.0).floor().clamp(1.0, 24.0) as u32;
            let pitch = (wide * (1.0 - first) - 4.0) / f64::from(n);
            for k in 0..n {
                let c = left + wide * first + 4.0 + pitch * (f64::from(k) + 0.5);
                self.on((c - pitch * 0.2, c + pitch * 0.2), (mid - 6.0, mid + 8.0), -face + 14.0, 7.0, Of::Dark);
            }
        }
        let pane = [(x.0, zs.0), (x.1, zs.0), (x.1, zs.1), (x.0, zs.1)].map(|(x, z)| self.at(x, -hd + 4.0, z));
        self.face(&pane, Of::Glass, true);
        self.block((x.1 - 14.0, x.1), (-hd - 14.0, -hd), (z.0 + tall * 0.44, z.0 + tall * 0.54), Of::Dark);
    }

    // ---------- control devices ----------

    /// A control device on the wall, about its height `h`.
    pub fn control(&mut self, kind: ControlKind, h: f64) {
        use ControlKind as C;
        match kind {
            C::ControlCabinet => {
                self.block((-300.0, 300.0), (-250.0, 0.0), (h - 400.0, h + 400.0), Of::Panel);
                self.on((-290.0, 290.0), (h - 390.0, h + 390.0), 250.0, 8.0, Of::Panel);
                self.on((-110.0, 110.0), (h + 140.0, h + 280.0), 258.0, 4.0, Of::Dark);
                for (k, m) in [Of::Green, Of::Red, Of::Yellow].into_iter().enumerate() {
                    self.rod((-80.0 + 80.0 * k as f64, 0.0, h + 60.0), Axis::Y, (-270.0, -258.0), 14.0, m);
                }
                self.isolator((160.0, -258.0, h - 120.0));
                self.on((-278.0, -262.0), (h - 60.0, h + 60.0), 258.0, 14.0, Of::Dark);
            }
            C::Controller | C::IoModule | C::Gateway | C::Supervisor => {
                self.plate(h, (300.0, 200.0), 70.0);
                let screen = if kind == C::Supervisor { 85.0 } else { 32.0 };
                self.on((-130.0, if kind == C::Supervisor { 130.0 } else { -20.0 }), (h - screen + 10.0, h + screen), 70.0, 2.0, Of::Dark);
                if kind != C::Supervisor {
                    for k in 0..10 {
                        let x = -135.0 + 28.0 * f64::from(k);
                        self.on((x, x + 18.0), (h - 92.0, h - 72.0), 70.0, 4.0, Of::Green);
                    }
                }
            }
            C::VrfRemote => {
                // A thin square with round corners, its round dial lit in the middle.
                let slab = |s: &Self, y: f64, half: f64| -> Vec<Vec3> {
                    let p = |v: f64| v.abs().powf(2.0 / 6.0) * v.signum() * half;
                    (0..2 * ROUND).map(|k| (k as f64 / (2 * ROUND) as f64 * TAU).sin_cos()).map(|(sn, c)| s.at(p(c), y, h + p(sn))).collect()
                };
                let (back, edge, front) = (slab(self, 0.0, 42.5), slab(self, -20.0, 42.5), slab(self, -25.0, 40.0));
                self.sides(&back, &edge, Of::White, false);
                self.sides(&edge, &front, Of::White, false);
                self.face(&front, Of::White, true);
                self.disc((0.0, -25.4, h), Axis::Y, 30.0, Of::Lamp);
                self.disc((0.0, -25.8, h), Axis::Y, 27.5, Of::Dark);
                // What it shows: a set point and the two touch marks beside it.
                for x in [-7.0, 2.0] {
                    self.on((x, x + 5.0), (h - 2.0, h + 12.0), 26.0, 0.3, Of::Lamp);
                }
                for x in [-20.0, 0.0, 20.0] {
                    self.disc((x, -26.3, h - 13.0 - (20.0 - f64::abs(x)) * 0.35), Axis::Y, 1.8, Of::Lamp);
                }
            }
            C::Thermostat => {
                let (w, t) = (90.0, 90.0);
                self.plate(h, (w, t), 18.0);
                self.on((-w * 0.36, w * 0.36), (h - t * 0.05, h + t * 0.36), 18.0, 1.0, Of::Dark);
                for x in [-0.25, 0.0, 0.25] {
                    self.on((x * w - 7.0, x * w + 7.0), (h - t * 0.34, h - t * 0.20), 18.0, 2.0, Of::Panel);
                }
            }
            C::FrequencyDrive => {
                self.block((-90.0, 90.0), (-170.0, 0.0), (h - 180.0, h + 180.0), Of::Panel);
                self.on((-45.0, 45.0), (h + 40.0, h + 140.0), 170.0, 4.0, Of::Dark);
                for k in 0..5 {
                    self.on((-70.0, 70.0), (h - 160.0 + 22.0 * f64::from(k), h - 152.0 + 22.0 * f64::from(k)), 170.0, 0.6, Of::Dark);
                }
            }
            C::EnergyMeter => {
                self.plate(h, (110.0, 160.0), 60.0);
                self.on((-40.0, 40.0), (h + 15.0, h + 55.0), 60.0, 1.0, Of::Dark);
            }
            C::Occupancy => {
                self.plate(h, (70.0, 110.0), 30.0);
                self.loft((oval(0.0, -34.0, 24.0, 16.0), h - 30.0), (oval(0.0, -34.0, 28.0, 20.0), h + 25.0), Of::Panel);
            }
            _ => {
                // A sensor: a small box with its slots.
                self.plate(h, (80.0, 80.0), 25.0);
                for k in 0..4 {
                    let z = h - 24.0 + 14.0 * f64::from(k);
                    self.on((-24.0, 24.0), (z, z + 4.0), 25.0, 0.6, Of::Dark);
                }
            }
        }
    }

    /// A rotary isolator, red on yellow, on the face at `y`.
    pub(crate) fn isolator(&mut self, (x, y, z): (f64, f64, f64)) {
        self.block((x - 38.0, x + 38.0), (y - 8.0, y), (z - 38.0, z + 38.0), Of::Yellow);
        self.rod((x, 0.0, z), Axis::Y, (y - 24.0, y - 8.0), 24.0, Of::Red);
        self.block((x - 6.0, x + 6.0), (y - 36.0, y - 24.0), (z - 24.0, z + 24.0), Of::Red);
    }

    // ---------- on the ducts ----------

    /// A duct accessory: along x, its duct `w` wide and `h` high (round without a height).
    pub fn accessory(&mut self, a: &AccessoryParams) {
        use AccessoryKind as A;
        let (hl, round) = (a.length_mm / 2.0, a.height_mm.is_none());
        let (w, h) = (a.diameter_mm, a.height_mm.unwrap_or(a.diameter_mm));
        let c = (0.0, 0.0, h / 2.0);
        // A sleeve `k` larger than the duct.
        let sleeve = |s: &mut Self, x: Span, more: f64, m: Of| {
            if round {
                s.rod(c, Axis::X, x, w / 2.0 + more, m);
            } else {
                s.block(x, (-w / 2.0 - more, w / 2.0 + more), (-more, h + more), m);
            }
        };
        let flange = 30.0_f64.min(hl * 0.25);
        match a.kind {
            A::Damper | A::FireDamper | A::MotorDamper => {
                sleeve(self, (-hl, hl), 8.0, Of::Galvanised);
                sleeve(self, (-hl, -hl + flange), 28.0, Of::Steel);
                sleeve(self, (hl - flange, hl), 28.0, Of::Steel);
                let y = -w / 2.0 - 8.0;
                if a.kind == A::Damper {
                    // The spindle, its lever and its graduated quadrant.
                    self.rod((0.0, 0.0, h / 2.0), Axis::Y, (y - 30.0, y), 7.0, Of::Steel);
                    self.block((-6.0, 6.0), (y - 34.0, y - 26.0), (h / 2.0 - 10.0, h / 2.0 + 110.0), Of::Red);
                    self.disc((0.0, y - 3.0, h / 2.0), Axis::Y, 60.0_f64.min(h * 0.4), Of::Panel);
                } else if a.kind == A::MotorDamper {
                    self.actuator((0.0, y, h / 2.0));
                } else {
                    let (m, z) = (70.0_f64.min(hl * 0.8), h / 2.0);
                    self.block((-m, m), (y - 85.0, y), (z - 75.0, z + 75.0), Of::Red);
                    self.block((-m * 0.5, m * 0.5), (y - 88.0, y - 85.0), (z + 10.0, z + 45.0), Of::White);
                    self.rod((0.0, 0.0, z - 35.0), Axis::Y, (y - 110.0, y - 85.0), 14.0, Of::Dark);
                }
            }
            A::VavBox => {
                // Its casing, with the measuring cross and its two tubes before the blade, the controller and its screen on the side.
                sleeve(self, (-hl, hl), 4.0, Of::Galvanised);
                sleeve(self, (-hl * 0.55, hl * 0.9), 30.0, Of::Galvanised);
                for x in [-hl * 0.55, hl * 0.9 - 12.0] {
                    sleeve(self, (x, x + 12.0), 38.0, Of::Steel);
                }
                let (y, z) = (-w / 2.0 - 30.0, h / 2.0);
                for x in [-hl * 0.86, -hl * 0.74] {
                    self.rod((x, 0.0, z), Axis::Y, (-w / 2.0 - 45.0, -w / 2.0), 5.0, Of::White);
                }
                self.actuator((hl * 0.45, y, z));
                let (x, m) = (-hl * 0.15, (hl * 0.35).min(85.0));
                self.block((x - m, x + m), (y - 60.0, y), (z - 60.0, z + 60.0), Of::White);
                self.block((x - m * 0.6, x + m * 0.6), (y - 62.0, y - 60.0), (z + 5.0, z + 40.0), Of::Dark);
            }
            A::ConstantFlow => {
                // A short ring in the duct, its two seals, and the dial its flow is set on.
                sleeve(self, (-hl, hl), 5.0, Of::White);
                for x in [-hl * 0.7, hl * 0.5] {
                    sleeve(self, (x, x + hl * 0.2), 10.0, Of::Dark);
                }
                let y = -w / 2.0;
                self.disc((0.0, y - 11.0, h / 2.0), Axis::Y, (hl * 0.6).min(h * 0.3), Of::Panel);
                self.rod((0.0, 0.0, h / 2.0), Axis::Y, (y - 18.0, y), (hl * 0.25).min(h * 0.12), Of::Red);
            }
            A::Silencer => {
                sleeve(self, (-hl * 0.94, hl * 0.94), 55.0, Of::Galvanised);
                sleeve(self, (-hl, hl), 4.0, Of::Galvanised);
                for x in [-hl * 0.94, hl * 0.94 - 20.0] {
                    sleeve(self, (x, x + 20.0), 62.0, Of::Steel);
                }
            }
            A::FlexConnector => {
                let n = (a.length_mm / 30.0).round().clamp(3.0, 12.0) as u32;
                let step = (a.length_mm - 2.0 * flange) / f64::from(n);
                for k in 0..n {
                    let x = -hl + flange + step * f64::from(k);
                    sleeve(self, (x, x + step), if k % 2 == 0 { 14.0 } else { 4.0 }, Of::Dark);
                }
                sleeve(self, (-hl, -hl + flange), 22.0, Of::Steel);
                sleeve(self, (hl - flange, hl), 22.0, Of::Steel);
            }
            A::Hood if matches!(a.hood_model, HoodModel::RoofCap | HoodModel::Gooseneck) => self.cowl(a, (w, h, round)),
            A::Hood => {
                // From its origin outwards: the sleeve, a sloping cover, the mesh under it.
                let (l, m) = (a.length_mm, w / 2.0 + a.overhang_mm.unwrap_or(w * 0.05));
                sleeve(self, (0.0, l * 0.35), 4.0, Of::Galvanised);
                let side = |s: &Self, y: f64| {
                    [(l * 0.3, h * 1.1), (l * 0.3, -h * 0.1), (l * 0.55, -h * 0.1), (l, h * 0.25), (l, h * 0.45)].map(|(x, z)| s.at(x, y, z))
                };
                let (p, q) = (side(self, -m), side(self, m));
                self.face(&p, Of::Galvanised, true);
                self.face(&q, Of::Galvanised, true);
                for (i, j, mat) in [(0, 1, Of::Galvanised), (1, 2, Of::Galvanised), (2, 3, Of::Dark), (3, 4, Of::Galvanised), (4, 0, Of::Galvanised)]
                {
                    self.face(&[p[i], p[j], q[j], q[i]], mat, true);
                }
            }
        }
    }

    /// The motor of a damper on the face at `y`: its spindle clamp, its body and its hand button.
    fn actuator(&mut self, (x, y, z): (f64, f64, f64)) {
        self.rod((x, 0.0, z), Axis::Y, (y - 75.0, y), 8.0, Of::Steel);
        self.block((x - 38.0, x + 38.0), (y - 65.0, y - 12.0), (z - 110.0, z + 32.0), Of::Dark);
        self.rod((x, 0.0, z), Axis::Y, (y - 72.0, y - 65.0), 22.0, Of::Panel);
        self.block((x - 8.0, x + 8.0), (y - 70.0, y - 65.0), (z - 85.0, z - 65.0), Of::Yellow);
    }

    // ---------- furniture ----------

    /// A piece of furniture or an appliance, by the model it is.
    pub fn furniture(&mut self, f: &FurnitureParams) {
        let families = [Kit::seat, Kit::table, Kit::bed, Kit::storage, Kit::appliance, Kit::other];
        if !families.iter().any(|draw| draw(self, f)) {
            self.block((-f.width_mm / 2.0, f.width_mm / 2.0), (-f.depth_mm, 0.0), (0.0, f.height_mm), Of::Wood);
        }
    }

    /// Seats.
    fn seat(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        let whole = |v: f64, by: f64, most: f64| (v / by).round().clamp(1.0, most) as u32;
        match f.model.as_str() {
            "sofa2" | "sofa3" | "armchair" | "waitingBench" | "sofaCorner" => {
                let (arm, back, seat) = ((hw * 0.14).clamp(60.0, 180.0), (d * 0.24).min(230.0), h * 0.52);
                let y0 = if f.model == "sofaCorner" { -d / 2.0 } else { -d };
                self.block(x, (y0, 0.0), (h * 0.1, seat * 0.62), Of::Fabric);
                self.block(x, (-back, 0.0), (h * 0.1, h), Of::Fabric);
                let s = if f.mirrored { 1.0 } else { -1.0 };
                if f.model == "sofaCorner" {
                    // The long seat, on the left; its back is along the side.
                    let side = |a: f64, b: f64| ((s * a).min(s * b), (s * a).max(s * b));
                    self.block(side(0.0, hw), (-d, -d / 2.0), (h * 0.1, seat * 0.62), Of::Fabric);
                    self.block(side(hw - back, hw), (-d, -back), (seat * 0.62, h), Of::Fabric);
                    self.block(side(4.0, hw - back), (-d + 8.0, -back), (seat * 0.62, seat), Of::Fabric);
                    self.block(side(-hw + 4.0, 0.0), (y0 + 8.0, -back), (seat * 0.62, seat), Of::Fabric);
                    return true;
                }
                for a in [(-hw, -hw + arm), (hw - arm, hw)] {
                    self.block(a, y, (h * 0.1, h * 0.74), Of::Fabric);
                }
                let n = whole(2.0 * (hw - arm), 700.0, 6.0);
                let one = 2.0 * (hw - arm) / f64::from(n);
                for k in 0..n {
                    let a = -hw + arm + one * f64::from(k);
                    self.block((a + 4.0, a + one - 4.0), (-d + 15.0, -back), (seat * 0.62, seat), Of::Fabric);
                }
                self.legs((-hw + 40.0, hw - 40.0), (-d + 40.0, -40.0), (0.0, h * 0.1), 20.0);
            }
            "pouf" => self.loft((oval(0.0, -d / 2.0, hw, d / 2.0), 0.0), (oval(0.0, -d / 2.0, hw * 0.96, d * 0.48), h), Of::Fabric),
            "chair" | "visitorChair" | "bench" | "barStool" | "officeChair" => {
                let seat = if h > 700.0 && f.model != "barStool" { 450.0_f64.min(h * 0.55) } else { h };
                if f.model == "officeChair" {
                    let c = (0.0, -d / 2.0, 0.0);
                    self.cone(c, Axis::Z, (0.0, 70.0), (hw * 0.9, 45.0), Of::Dark, true);
                    self.rod(c, Axis::Z, (70.0, seat - 60.0), 28.0, Of::Chrome);
                    self.loft(
                        (squarish(0.0, -d * 0.52, hw * 0.8, d * 0.4), seat - 60.0),
                        (squarish(0.0, -d * 0.52, hw * 0.8, d * 0.4), seat),
                        Of::Fabric,
                    );
                    self.block((-hw * 0.72, hw * 0.72), (-d * 0.12, -d * 0.02), (seat + 80.0, h), Of::Fabric);
                    for s in [-1.0, 1.0] {
                        self.block((s * hw * 0.88 - 25.0, s * hw * 0.88 + 25.0), (-d * 0.7, -d * 0.25), (seat + 180.0, seat + 205.0), Of::Dark);
                    }
                } else {
                    self.legs(x, y, (0.0, seat - 40.0), 16.0);
                    self.block(x, y, (seat - 40.0, seat), Of::Wood);
                    if h > seat {
                        self.block(x, (-25.0, 0.0), (seat + (h - seat) * 0.35, h), Of::Wood);
                        for s in [-hw, hw - 32.0] {
                            self.block((s, s + 32.0), (-25.0, 0.0), (seat, h), Of::Wood);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Tables and desks.
    fn table(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        match f.model.as_str() {
            "tableRound4" | "tableRound6" | "cafeTable" | "meetOval" => {
                let o = oval(0.0, -d / 2.0, hw, d / 2.0);
                self.loft((o, h - 30.0), (o, h), Of::Wood);
                let feet: &[f64] = if hw > d * 0.8 { &[-0.5, 0.5] } else { &[0.0] };
                for k in feet {
                    let c = (k * hw, -d / 2.0, 0.0);
                    self.rod(c, Axis::Z, (0.0, 25.0), d * 0.26, Of::Chrome);
                    self.rod(c, Axis::Z, (25.0, h - 30.0), 40.0, Of::Chrome);
                }
            }
            "table4" | "table6" | "table8" | "coffeeTable" | "desk140" | "desk160" | "deskPedestal" | "deskExec" | "classDesk" | "teacherDesk"
            | "dressingTable" | "meet6" | "meet10" | "meet14" => {
                self.block(x, y, (h - 30.0, h), Of::Wood);
                self.legs((-hw + 20.0, hw - 20.0), (-d + 20.0, -20.0), (0.0, h - 30.0), 25.0);
                match f.model.as_str() {
                    "deskPedestal" | "deskExec" | "dressingTable" => {
                        let one = (hw * 0.5).min(420.0);
                        self.block((hw - one - 60.0, hw - 60.0), (-d + 40.0, -40.0), (60.0, h - 30.0), Of::Panel);
                        self.fronts((hw - one - 60.0, hw - 60.0), -d + 40.0, (60.0, h - 30.0), (1, 3), Of::Panel);
                    }
                    "teacherDesk" | "desk140" | "desk160" => {
                        self.block((-hw + 60.0, hw - 60.0), (-40.0, -22.0), (h * 0.4, h - 30.0), Of::Panel);
                    }
                    _ => {}
                }
            }
            "deskL" => {
                let s = if f.mirrored { 1.0 } else { -1.0 };
                let arm = d.min(2.0 * hw) * 0.5;
                self.block(x, (-arm, 0.0), (h - 30.0, h), Of::Wood);
                let side = ((s * hw).min(s * (hw - arm)), (s * hw).max(s * (hw - arm)));
                self.block(side, (-d, -arm), (h - 30.0, h), Of::Wood);
                self.legs((-hw + 20.0, hw - 20.0), (-arm + 20.0, -20.0), (0.0, h - 30.0), 25.0);
                self.legs((side.0 + 20.0, side.1 - 20.0), (-d + 20.0, -arm), (0.0, h - 30.0), 25.0);
            }
            _ => return false,
        }
        true
    }

    /// Beds.
    fn bed(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        let z = (0.0, h);
        let whole = |v: f64, by: f64, most: f64| (v / by).round().clamp(1.0, most) as u32;
        match f.model.as_str() {
            "bed90" | "bed140" | "bed160" | "bed180" | "cot" => {
                if f.model == "cot" {
                    self.legs(x, y, z, 22.0);
                    let n = whole(d, 110.0, 14.0);
                    for s in [-hw + 12.0, hw - 28.0] {
                        for k in 0..n {
                            let a = -d + d * (f64::from(k) + 0.5) / f64::from(n);
                            self.block((s, s + 14.0), (a - 7.0, a + 7.0), (h * 0.3, h * 0.94), Of::Wood);
                        }
                        self.block((s - 4.0, s + 18.0), y, (h * 0.94, h), Of::Wood);
                    }
                } else {
                    self.block(x, (-45.0, 0.0), (0.0, h * 1.9), Of::Wood);
                    self.legs(x, (-d, -60.0), (0.0, h * 0.25), 30.0);
                }
                self.block((-hw + 5.0, hw - 5.0), (-d + 5.0, -45.0), (h * 0.25, h * 0.5), Of::Wood);
                let deep = if f.model == "cot" { h * 0.55 } else { h * 0.95 };
                self.block((-hw + 15.0, hw - 15.0), (-d + 15.0, -50.0), (h * 0.5, deep), Of::White);
                // The cover over two thirds of it, and a pillow for each.
                self.block((-hw + 5.0, hw - 5.0), (-d + 5.0, -d * 0.34), (h * 0.5, deep + 35.0), Of::Fabric);
                let n = if hw > 600.0 { 2 } else { 1 };
                for k in 0..n {
                    let one = 2.0 * hw / f64::from(n);
                    let a = -hw + one * (f64::from(k) + 0.5);
                    let o = squarish(a, -d * 0.16, one * 0.40, d * 0.085);
                    self.loft((o, deep), (Oval { rx: o.rx * 0.9, ry: o.ry * 0.8, ..o }, deep + 90.0), Of::White);
                }
            }
            _ => return false,
        }
        true
    }

    /// Shelves and cabinets.
    fn storage(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        let z = (0.0, h);
        let whole = |v: f64, by: f64, most: f64| (v / by).round().clamp(1.0, most) as u32;
        match f.model.as_str() {
            "bookcase" | "shelving" | "archives" | "showcase" => {
                let t = 22.0;
                self.block(x, (-8.0, 0.0), z, Of::Wood);
                for s in [-hw, hw - t] {
                    self.block((s, s + t), y, z, Of::Wood);
                }
                let n = whole(h, 380.0, 7.0);
                for k in 0..=n {
                    let a = (h - t) * f64::from(k) / f64::from(n);
                    self.block((-hw + t, hw - t), y, (a, a + t), Of::Wood);
                    if k < n && f.model != "showcase" && !k.is_multiple_of(3) {
                        let tall = (h / f64::from(n) - t) * 0.72;
                        self.block(
                            (-hw + t + 10.0, hw * 0.45),
                            (-d * 0.8, -d * 0.1),
                            (a + t, a + t + tall),
                            if k % 2 == 0 { Of::Fabric } else { Of::Panel },
                        );
                    }
                }
                if f.model == "showcase" {
                    let pane = [(-hw, 0.0), (hw, 0.0), (hw, h), (-hw, h)].map(|(x, z)| self.at(x, -d - 2.0, z));
                    self.face(&pane, Of::Glass, true);
                }
            }
            "tvUnit" | "sideboard" | "bedside" | "dresser" | "wardrobe" | "baseUnit" | "worktop" | "island" | "wallUnit" | "tallUnit"
            | "pedestal" | "filingHigh" | "filingLow" | "locker" | "lockers4" | "reception" | "barCounter" => {
                let kitchen = matches!(f.model.as_str(), "baseUnit" | "worktop" | "island");
                let metal = matches!(f.model.as_str(), "pedestal" | "filingHigh" | "filingLow" | "locker" | "lockers4");
                let (body, front) = if metal { (Of::Panel, Of::Panel) } else { (Of::Wood, if kitchen { Of::White } else { Of::Wood }) };
                let foot = if f.model == "wallUnit" { 0.0 } else { 80.0_f64.min(h * 0.1) };
                let top = if kitchen || matches!(f.model.as_str(), "reception" | "barCounter") { 38.0 } else { 0.0 };
                if foot > 0.0 {
                    self.block((-hw + 10.0, hw - 10.0), (-d + 60.0_f64.min(d * 0.2), 0.0), (0.0, foot), Of::Dark);
                }
                self.block(x, (-d + 20.0, 0.0), (foot, h - top), body);
                if top > 0.0 {
                    self.block((-hw - 5.0, hw + 5.0), (-d - 15.0, 0.0), (h - top, h), if kitchen { Of::Panel } else { Of::Wood });
                }
                let wide = 2.0 * hw;
                let split = match f.model.as_str() {
                    "bedside" => (1, 2),
                    "dresser" => (1, 4),
                    "pedestal" => (1, 3),
                    "locker" => (1, 1),
                    "lockers4" => (4, 1),
                    "tallUnit" => (1, 2),
                    "tvUnit" => (3, 1),
                    _ => (whole(wide, 560.0, 8.0), 1),
                };
                self.fronts(x, -d + 20.0, (foot, h - top), split, front);
            }
            _ => return false,
        }
        true
    }

    /// Kitchen and office appliances.
    fn appliance(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        let z = (0.0, h);
        match f.model.as_str() {
            "fridge" | "fridgeFreezer" | "fridgeAmerican" | "wineCooler" | "vending" => {
                self.block(x, (-d + 50.0, 0.0), (0.0, h), Of::Panel);
                let glazed = matches!(f.model.as_str(), "wineCooler" | "vending");
                let doors: Vec<(Span, Span)> = match f.model.as_str() {
                    "fridgeAmerican" => vec![((-hw, -2.0), (40.0, h)), ((2.0, hw), (40.0, h))],
                    "fridgeFreezer" => vec![(x, (40.0, h * 0.36)), (x, (h * 0.365, h))],
                    "fridge" => vec![(x, (40.0, h * 0.74)), (x, (h * 0.745, h))],
                    _ => vec![(x, (40.0, h))],
                };
                for (k, (a, b)) in doors.into_iter().enumerate() {
                    self.block(a, (-d, -d + 46.0), b, Of::Chrome);
                    if glazed {
                        self.on((a.0 + 50.0, a.0 + (a.1 - a.0) * 0.72), (b.0 + h * 0.12, b.1 - 60.0), d, 2.0, Of::Dark);
                    }
                    let hx = if f.model == "fridgeAmerican" && k == 1 { a.0 + 30.0 } else { a.1 - 50.0 };
                    self.on((hx, hx + 20.0), (b.0 + (b.1 - b.0) * 0.25, b.0 + (b.1 - b.0) * 0.75), d, 40.0, Of::Panel);
                }
            }
            "chestFreezer" => {
                self.block(x, y, (0.0, h - 70.0), Of::White);
                self.block(x, (-d - 10.0, 0.0), (h - 65.0, h), Of::White);
                self.on((-60.0, 60.0), (h - 55.0, h - 25.0), d + 10.0, 15.0, Of::Panel);
            }
            "oven" | "microwave" => {
                self.block(x, y, z, Of::Chrome);
                self.on((-hw * 0.88, hw * if f.model == "oven" { 0.88 } else { 0.5 }), (h * 0.1, h * 0.72), d, 8.0, Of::Dark);
                self.on((-hw * 0.7, hw * 0.4), (h * 0.76, h * 0.79), d, 30.0, Of::Panel);
                self.rod((hw * 0.72, 0.0, h * 0.86), Axis::Y, (-d - 20.0, -d), h * 0.05, Of::Panel);
            }
            "hob" => {
                self.block(x, y, z, Of::Dark);
                for (a, b, r) in [(-0.5, 0.28, 0.32), (0.5, 0.28, 0.25), (-0.5, 0.74, 0.25), (0.5, 0.74, 0.32)] {
                    self.disc((a * hw, -d * b, h + 1.0), Axis::Z, r * hw, Of::Chrome);
                }
            }
            "hood" => {
                self.taper((x, y, 0.0), ((-hw * 0.35, hw * 0.35), (-d * 0.5, 0.0), h * 0.6), Of::Chrome);
                self.block((-hw * 0.35, hw * 0.35), (-d * 0.5, 0.0), (h * 0.6, h), Of::Chrome);
            }
            "dryer" => self.machine(2.0 * hw, d, h, false),
            "printer" | "copier" | "coffeeMachine" | "waterCooler" => {
                self.block(x, y, (0.0, h * 0.82), Of::Panel);
                self.block((-hw * 0.94, hw * 0.94), (-d * 0.9, 0.0), (h * 0.84, h), Of::Dark);
                if f.model == "copier" {
                    self.fronts(x, -d, (h * 0.08, h * 0.6), (1, 3), Of::White);
                } else {
                    self.on((-hw * 0.7, hw * 0.7), (h * 0.25, h * 0.55), d, 1.0, Of::Dark);
                }
            }
            _ => return false,
        }
        true
    }

    /// The rest: lamps, screens, stoves…
    fn other(&mut self, f: &FurnitureParams) -> bool {
        let (hw, d, h) = (f.width_mm / 2.0, f.depth_mm, f.height_mm);
        let x = (-hw, hw);
        let y = (-d, 0.0);
        let z = (0.0, h);
        match f.model.as_str() {
            "woodStove" => {
                self.legs((-hw * 0.8, hw * 0.8), (-d * 0.9, -d * 0.1), (0.0, h * 0.12), 18.0);
                self.block(x, y, (h * 0.12, h * 0.95), Of::Dark);
                self.on((-hw * 0.7, hw * 0.7), (h * 0.34, h * 0.8), d, 6.0, Of::Lamp);
                self.rod((0.0, -d * 0.5, 0.0), Axis::Z, (h * 0.95, h + 1400.0), 75.0, Of::Dark);
            }
            "fireplace" => {
                self.block((-hw, -hw * 0.62), y, (0.0, h * 0.86), Of::White);
                self.block((hw * 0.62, hw), y, (0.0, h * 0.86), Of::White);
                self.block((-hw * 0.62, hw * 0.62), y, (h * 0.62, h * 0.86), Of::White);
                self.block((-hw * 0.62, hw * 0.62), (-d * 0.2, 0.0), (0.0, h * 0.62), Of::Dark);
                self.block((-hw * 1.05, hw * 1.05), (-d * 1.06, 0.0), (h * 0.86, h * 0.92), Of::Wood);
            }
            "rug" => self.block(x, y, z, Of::Fabric),
            "floorLamp" => {
                let c = (0.0, -d / 2.0, 0.0);
                self.rod(c, Axis::Z, (0.0, 20.0), hw * 0.8, Of::Dark);
                self.rod(c, Axis::Z, (20.0, h * 0.82), 10.0, Of::Dark);
                self.cone(c, Axis::Z, (h * 0.8, h), (hw, hw * 0.6), Of::Lamp, false);
            }
            "plant" => {
                let c = (0.0, -d / 2.0, 0.0);
                self.cone(c, Axis::Z, (0.0, h * 0.35), (hw * 0.45, hw * 0.6), Of::White, true);
                for k in 0..9 {
                    let (s, q) = (f64::from(k) / 9.0 * TAU).sin_cos();
                    let (r, top) = (hw * if k % 2 == 0 { 1.0 } else { 0.6 }, h * if k % 2 == 0 { 0.75 } else { 1.0 });
                    let leaf = [
                        self.at(0.0, c.1, h * 0.35),
                        self.at(q * r * 0.5 - s * hw * 0.22, c.1 + s * r * 0.5 + q * hw * 0.22, h * 0.35 + (top - h * 0.35) * 0.7),
                        self.at(q * r, c.1 + s * r, top),
                        self.at(q * r * 0.5 + s * hw * 0.22, c.1 + s * r * 0.5 - q * hw * 0.22, h * 0.35 + (top - h * 0.35) * 0.7),
                    ];
                    self.face(&leaf, Of::Green, true);
                }
            }
            "piano" => {
                self.block(x, (-d * 0.55, 0.0), z, Of::Dark);
                self.block(x, (-d, -d * 0.55), (h * 0.5, h * 0.6), Of::Dark);
                self.block((-hw * 0.94, hw * 0.94), (-d * 0.96, -d * 0.62), (h * 0.6, h * 0.62), Of::White);
                self.legs(x, (-d, -d * 0.55), (0.0, h * 0.5), 30.0);
            }
            "tv32" | "tv43" | "tv55" | "tv65" | "tv75" => {
                self.block(x, y, z, Of::Sheet);
                self.on((-hw + 10.0, hw - 10.0), (16.0, h - 10.0), d, 0.6, Of::Dark);
            }
            "laptop" => {
                self.block(x, y, (0.0, h * 0.6), Of::Panel);
                self.block(x, (-8.0, 0.0), (h * 0.6, h + d * 0.9), Of::Dark);
            }
            "computer" => {
                self.block((-hw * 0.4, hw * 0.4), (-d * 0.4, -d * 0.1), (0.0, 12.0), Of::Dark);
                self.block((-20.0, 20.0), (-d * 0.2, -d * 0.12), (12.0, h * 0.4), Of::Dark);
                self.block(x, (-d * 0.3, -d * 0.2), (h * 0.25, h), Of::Dark);
                self.block((-hw * 0.85, hw * 0.6), (-d, -d * 0.7), (0.0, 18.0), Of::Panel);
            }
            "coatRack" => {
                self.legs(x, (-d, 0.0), (0.0, 40.0), 25.0);
                for s in [-hw + 15.0, hw - 15.0] {
                    self.rod((s, -d / 2.0, 0.0), Axis::Z, (0.0, h), 14.0, Of::Chrome);
                }
                self.rod((0.0, -d / 2.0, h - 20.0), Axis::X, (-hw, hw), 14.0, Of::Chrome);
            }
            "whiteboard" | "projectionScreen" => {
                self.block(x, y, z, Of::Chrome);
                self.on((-hw + 25.0, hw - 25.0), (25.0, h - 25.0), d, 1.0, Of::White);
            }
            "mirror" => {
                self.block(x, y, z, Of::Chrome);
                self.on((-hw + 12.0, hw - 12.0), (12.0, h - 12.0), d, 1.0, Of::Panel);
            }
            "partition" => {
                self.block(x, y, (60.0, h), Of::Fabric);
                for s in [-hw * 0.8, hw * 0.8] {
                    self.block((s - 20.0, s + 20.0), (-d / 2.0 - 180.0, -d / 2.0 + 180.0), (0.0, 60.0), Of::Chrome);
                }
            }
            _ => return false,
        }
        true
    }
}
