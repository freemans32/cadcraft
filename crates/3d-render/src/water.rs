//! Hot water and its sources: water heaters by their volume, the outlets of manifolds, the connections of heat pumps.

use cadcraft_doc::{HOT_WATER_TANKS, PartKind, PartParams, SanitaryParams};

use crate::shapes::{Axis, Kit, Of};

/// How tall a water heater stands, mm: that of the nearest tank of its volume.
pub(crate) fn heater_height(f: &SanitaryParams) -> f64 {
    let near = |l: f64| HOT_WATER_TANKS.iter().min_by(|a, b| (a.litres - l).abs().total_cmp(&(b.litres - l).abs())).map(|t| t.height_mm);
    f.volume_l.and_then(near).unwrap_or(if f.width_mm > 700.0 { 1900.0 } else { 1450.0 })
}

impl Kit<'_> {
    /// An electric water heater, its back to the wall, as high as the tank of its volume.
    pub(crate) fn water_heater(&mut self, f: &SanitaryParams) {
        let (w, d) = (f.width_mm, f.depth_mm);
        let h = heater_height(f);
        let (r, y) = ((w / 2.0).min(d / 2.0), -d / 2.0);
        let c = (0.0, y, 0.0);
        self.cone(c, Axis::Z, (0.0, h * 0.04), (r * 0.8, r * 0.8), Of::Dark, true);
        self.cone(c, Axis::Z, (h * 0.04, h * 0.08), (r * 0.85, r), Of::White, true);
        self.cone(c, Axis::Z, (h * 0.08, h * 0.95), (r, r), Of::White, false);
        self.cone(c, Axis::Z, (h * 0.95, h), (r, r * 0.8), Of::White, true);
        self.block((-r * 0.45, r * 0.45), (y - r - 12.0, y - r * 0.85), (h * 0.12, h * 0.29), Of::Panel);
        self.disc((0.0, y - r - 13.0, h * 0.235), Axis::Y, (h * 0.02).max(12.0), Of::Dark);
        for x in [-0.4, 0.4] {
            self.rod((x * r, y, 0.0), Axis::Z, (h - 10.0, h + 160.0), 11.0, Of::Copper);
        }
        // Its safety group.
        self.block((r * 0.4 - 25.0, r * 0.4 + 25.0), (y - 25.0, y + 25.0), (h + 40.0, h + 100.0), Of::Chrome);
    }

    /// A header, its inlet at its left end and its outlets where the plan has them; those of a water manifold have their valve.
    pub(crate) fn header(&mut self, pt: &PartParams, (l, w, h): (f64, f64, f64)) {
        let (hx, hy, z) = (l / 2.0, w / 2.0, h / 2.0);
        let n = pt.outlets.max(1);
        let step = l / f64::from(n);
        // Lagged, it is as much thicker.
        let bar = hy.min(z) * 0.9 + pt.insulation_mm;
        let water = pt.kind == PartKind::Manifold;
        let made = if water { Of::Steel } else { Of::Copper };
        self.rod((0.0, 0.0, z), Axis::X, (-hx, hx), bar, made);
        self.rod((0.0, 0.0, z), Axis::X, (-hx - l * 0.15, -hx), bar * 0.7, made);
        let (r, end) = ((bar * 0.45).min(step * 0.3) + pt.insulation_mm / 2.0, hy + w * 1.5);
        for k in 0..n {
            let x = -hx + step * (f64::from(k) + 0.5);
            self.rod((x, 0.0, z), Axis::Y, (0.0, end), r, made);
            if water {
                let y = hy + w * 0.7;
                self.rod((x, 0.0, z), Axis::Y, (y - r * 1.4, y + r * 1.4), r * 1.5, Of::Steel);
                self.rod((x, y, 0.0), Axis::Z, (z, z + r * 3.0), r * 0.4, Of::Steel);
                self.block((x - r * 0.4, x + r * 0.4), (y - r * 0.6, y + r * 3.4), (z + r * 3.0, z + r * 3.5), Of::Red);
            }
        }
    }

    /// The heat pump on top of a tank `r` across its middle, from `z.0` to `z.1`: its casing, its grille and its display.
    pub(crate) fn tank_head(&mut self, r: f64, z: (f64, f64)) {
        let (low, tall) = (z.0, z.1 - z.0);
        let c = (0.0, 0.0, 0.0);
        self.cone(c, Axis::Z, (low - 8.0, low), (r * 0.97, r * 0.97), Of::Dark, true);
        self.cone(c, Axis::Z, (low, z.1), (r, r), Of::Panel, true);
        // The air goes in and out by the top.
        for x in [-r * 0.45, r * 0.45] {
            self.rod((x, 0.0, 0.0), Axis::Z, (z.1, z.1 + 40.0), r * 0.32, Of::Galvanised);
            self.disc((x, 0.0, z.1 + 40.5), Axis::Z, r * 0.28, Of::Dark);
        }
        self.block((-r * 0.35, r * 0.35), (-r - 6.0, -r * 0.8), (low + tall * 0.4, low + tall * 0.75), Of::Dark);
    }

    /// The flow and the return of a heat pump that heats its water outdoors, out of its back.
    pub(crate) fn water_stubs(&mut self, (hx, hy, h): (f64, f64, f64)) {
        for z in [h * 0.14, h * 0.26] {
            self.rod((hx * 0.75, 0.0, z), Axis::Y, (hy, hy + 90.0), 16.0, Of::Copper);
            self.rod((hx * 0.75, 0.0, z), Axis::Y, (hy, hy + 20.0), 26.0, Of::Steel);
        }
    }
}
