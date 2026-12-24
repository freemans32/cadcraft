//! Heated floors: the tube of each loop, red where the water comes and blue where it goes back, and the manifold they leave from; the water side of the fan coils.
//! The tubes lie on the floor, as on site before the screed: at their depth, the floor would hide them.

use cadcraft_color::Rgb;
use cadcraft_doc::{Drawing, EquipmentKind, EquipmentParams, Handle, WaterCoil};
use cadcraft_geom::{Vec3, bulge_to_arc};

use crate::scene::{Ink, Scene};
use crate::shapes::{Axis, Kit, Of};

const FLOW: Rgb = Rgb(205, 62, 48);
const BACK: Rgb = Rgb(52, 108, 196);
/// The sides of a tube, and the largest turn between two of its pieces, radians.
const SIDES: usize = 5;
const TURN: f64 = std::f64::consts::FRAC_PI_6;

/// From `a` to `b`, `t` from 0 to 1.
fn between(Rgb(r, g, b): Rgb, Rgb(r2, g2, b2): Rgb, t: f64) -> Rgb {
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round().clamp(0.0, 255.0) as u8;
    Rgb(mix(r, r2), mix(g, g2), mix(b, b2))
}

impl Scene {
    /// The tube of loop `h` on the floor, `mm` to a drawing unit; false when `h` is no loop.
    pub(crate) fn heated_floor(&mut self, d: &Drawing, h: Handle, mm: f64) -> bool {
        let Some((_, t)) = d.floor_tube(h) else { return false };
        let r = t.tube_mm / 2.0 / mm;
        let mut path: Vec<Vec3> = Vec::with_capacity(t.path.len() * 2);
        for w in t.path.windows(2) {
            path.push(w[0].p.to3(r));
            if let Some((arc, _)) = bulge_to_arc(w[0].p, w[1].p, w[0].bulge) {
                let turn = 4.0 * w[0].bulge.atan();
                let n = (turn.abs() / TURN).ceil().clamp(1.0, 24.0) as usize;
                path.extend((1..n).map(|k| w[0].p.rotate_about(arc.center, turn * k as f64 / n as f64).to3(r)));
            }
        }
        path.extend(t.path.last().map(|v| v.p.to3(r)));
        self.hose(&path, r, (FLOW, BACK), h);
        true
    }

    /// A round tube along `path`, from one colour to the other.
    fn hose(&mut self, path: &[Vec3], r: f64, (from, to): (Rgb, Rgb), h: Handle) {
        let mut path = path.to_vec();
        path.dedup_by(|a, b| (*a - *b).len() < r * 0.01);
        let whole: f64 = path.windows(2).map(|w| (w[1] - w[0]).len()).sum();
        if path.len() < 2 || !(whole > 0.0 && whole.is_finite()) {
            return;
        }
        let ring = |k: usize| {
            let (before, after) = (path[k.saturating_sub(1)], path[(k + 1).min(path.len() - 1)]);
            let way = ((path[k] - before).normalized() + (after - path[k]).normalized()).normalized();
            // Across the tube: level for one laid on the floor, along x for one that stands.
            let across = if way.x.hypot(way.y) > 0.05 { way.cross(Vec3::Z).normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
            let up = across.cross(way).normalized();
            std::array::from_fn::<Vec3, SIDES, _>(|j| {
                let (s, c) = (std::f64::consts::TAU * (j as f64 + 0.25) / SIDES as f64).sin_cos();
                path[k] + across * (c * r) + up * (s * r)
            })
        };
        let (mut last, mut done) = (ring(0), 0.0);
        for k in 1..path.len() {
            let next = ring(k);
            let long = (path[k] - path[k - 1]).len();
            let rgb = between(from, to, (done + long / 2.0) / whole);
            done += long;
            for j in 0..SIDES {
                let i = (j + 1) % SIDES;
                self.quad([last[j], last[i], next[i], next[j]], rgb, h);
            }
            // Its line, for the styles that draw no face.
            self.seg(path[k - 1], path[k], Ink { rgb, aci7: false }, h);
            last = next;
        }
    }
}

impl Kit<'_> {
    /// The water side of a fan coil, on its right end: the flow and the return of each coil, the valve and its head on the return, and the condensates. Those of a
    /// floor or a wall unit are behind its front.
    pub(crate) fn fan_coil(&mut self, q: &EquipmentParams, c: &WaterCoil) {
        if !matches!(q.kind, EquipmentKind::Cassette | EquipmentKind::Ducted | EquipmentKind::CeilingUnit) {
            return;
        }
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let (from, to) = (hx * 0.8, hx + 130.0);
        let hot = c.four_pipes.then_some((-hy * 0.1, c.hot_dn_mm, Of::Red));
        for (y, dn, ring) in [Some((hy * 0.35, c.dn_mm, Of::Steel)), hot].into_iter().flatten() {
            let r = (dn * 0.65).min(h * 0.09);
            for z in [h * 0.38, h * 0.74] {
                self.rod((0.0, y, z), Axis::X, (from, to), r, Of::Copper);
                self.rod((0.0, y, z), Axis::X, (hx + 10.0, hx + 10.0 + r * 1.5), r * 1.5, ring);
            }
            let (z, x) = (h * 0.74, hx + 85.0);
            self.rod((0.0, y, z), Axis::X, (x - r * 2.2, x + r * 2.2), r * 1.6, Of::Copper);
            self.rod((x, y, 0.0), Axis::Z, (z + r, z + r * 3.0 + 30.0), r + 10.0, Of::White);
        }
        self.rod((0.0, -hy * 0.5, h * 0.2), Axis::X, (from, to), (c.drain_mm / 2.0).min(h * 0.09), Of::White);
    }

    /// The manifold of the heated floors: an open cabinet, its two bars, a flow meter and a valve for each loop, and the tubes that go down to the floor.
    pub(crate) fn manifold(&mut self, q: &EquipmentParams) {
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let sheet = (hx * 0.05).min(15.0);
        self.block((-hx, hx), (hy - sheet, hy), (0.0, h), Of::White);
        for x in [(-hx, -hx + sheet), (hx - sheet, hx)] {
            self.block(x, (-hy, hy - sheet), (0.0, h), Of::White);
        }
        for z in [(0.0, sheet), (h - sheet, h)] {
            self.block((-hx + sheet, hx - sheet), (-hy, hy - sheet), z, Of::White);
        }
        let bar = (hy * 0.28).min(h * 0.03);
        // As on the plan: the bar of the flow at the back, the one of the return in front and lower.
        let (flow, back) = ((hy * 0.35, h * 0.72), (-hy * 0.25, h * 0.46));
        let reach = hx * 0.92 - sheet;
        for ((y, z), tap) in [(flow, Of::Red), (back, Of::Dark)] {
            self.rod((0.0, y, z), Axis::X, (-reach, reach), bar, Of::Steel);
            self.block((-reach - bar * 0.4, -reach + bar * 1.6), (y - bar * 2.4, y - bar), (z - bar * 0.5, z + bar * 0.5), tap);
        }
        let n = q.outlets.clamp(1, 200);
        // The spacing the plan draws them at, closer in a cabinet too narrow for it.
        let step = 100.0_f64.min(2.0 * reach / f64::from(n));
        let floor = -self.z0;
        let tube = 8.0;
        for k in 0..n {
            let x = (f64::from(k) - f64::from(n - 1) / 2.0) * step;
            for (x, (y, z), rgb) in [(x - step / 4.0, flow, FLOW), (x + step / 4.0, back, BACK)] {
                let path = [(y, z), (y, floor + 4.0 * tube), (y - 3.0 * tube, floor + tube), (-hy, floor + tube)].map(|(y, z)| self.at(x, y, z));
                self.scene.hose(&path, tube / self.mm, (rgb, rgb), self.handle);
            }
            self.rod((x - step / 4.0, flow.0, 0.0), Axis::Z, (flow.1 + bar, flow.1 + bar * 4.5), step * 0.10, Of::Glass);
            self.rod((x - step / 4.0, flow.0, 0.0), Axis::Z, (flow.1 + bar * 4.5, flow.1 + bar * 5.5), step * 0.12, Of::Red);
            self.rod((x + step / 4.0, back.0, 0.0), Axis::Z, (back.1 + bar, back.1 + bar * 4.0), step * 0.16, Of::White);
        }
    }
}
