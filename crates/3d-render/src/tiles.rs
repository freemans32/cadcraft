//! Clay tiles with their shape: a half round to each tile, each course lying on the one below with the thickness of a tile
//! showing at its lower edge, and a ridge tile along the hips and the ridge. Dimensions of a usual interlocking tile.

use cadcraft_geom::{Vec2, Vec3};
use cadcraft_render::triangulate_evenodd;

use crate::scene::{Ink, Scene, clip};

/// Across: the width of a tile. Along the slope: what shows of each course. Mm.
const WIDE: f64 = 225.0;
const COURSE: f64 = 350.0;
/// The height of the half round, and the thickness of a tile at its edge, mm.
const WAVE: f64 = 45.0;
const THICK: f64 = 18.0;
/// The flats a half round is made of.
const FLATS: usize = 5;
const RIDGE_MM: f64 = 110.0;
/// Past this many cells a roof keeps its flat covering.
const MOST: f64 = 120_000.0;

/// A steel covering: its profile over one pitch (share of the pitch, height in mm), the pitch, and the insulating core under it.
pub(crate) struct Sheet {
    pub profile: &'static [(f64, f64)],
    pub pitch: f64,
    pub core: f64,
}

/// The ribs of a panel, three to the metre.
const PANEL: &[(f64, f64)] = &[(0.0, 0.0), (0.70, 0.0), (0.76, 40.0), (0.90, 40.0), (0.96, 0.0), (1.0, 0.0)];

/// The steel coverings, by the name of their finish.
pub(crate) const SHEETS: [(&str, Sheet); 4] = [
    ("steelDeck", Sheet { profile: &[(0.0, 0.0), (0.55, 0.0), (0.66, 35.0), (0.84, 35.0), (0.95, 0.0), (1.0, 0.0)], pitch: 207.0, core: 0.0 }),
    (
        "corrugatedSheet",
        Sheet { profile: &[(0.0, 0.0), (0.125, 2.6), (0.25, 9.0), (0.375, 15.4), (0.5, 18.0), (0.625, 15.4), (0.75, 9.0), (0.875, 2.6), (1.0, 0.0)], pitch: 76.0, core: 0.0 },
    ),
    ("sandwichPanel", Sheet { profile: PANEL, pitch: 333.0, core: 40.0 }),
    ("sandwichPanelThick", Sheet { profile: PANEL, pitch: 333.0, core: 80.0 }),
];

/// One plane of a roof: its part `area` in the block, climbing along `g` (the rise for each unit run).
pub(crate) struct Slope<'a> {
    pub area: &'a [Vec2],
    pub g: Vec2,
    /// Drawing units for a millimetre.
    pub mm: f64,
}

impl Scene {
    /// The tiles of `s`, `lift` placing a point of the block on the plane they lie on. False where the roof is too large or
    /// too flat for them, and nothing is drawn.
    pub(crate) fn tiled(&mut self, s: &Slope, lift: &dyn Fn(Vec2) -> Vec3, tones: [u8; 3], (rgb, h): (cadcraft_color::Rgb, cadcraft_doc::Handle)) -> bool {
        let steep = s.g.len();
        if steep < 0.05 || s.mm <= 0.0 {
            return false;
        }
        let up = s.g * (1.0 / steep);
        let across = up.perp();
        let ends = |axis: Vec2| s.area.iter().map(|p| p.dot(axis)).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let ((x0, x1), (y0, y1)) = (ends(across), ends(up));
        // In plan a course is shorter than along the slope.
        let (wide, long) = (WIDE * s.mm, COURSE * s.mm / steep.hypot(1.0));
        let cells = ((x1 - x0) / wide + 1.0) * ((y1 - y0) / long + 1.0) * FLATS as f64;
        if !(cells > 0.0 && cells < MOST) {
            return false;
        }
        let (first, last) = ((x0 / wide).floor() as i64, (x1 / wide).ceil() as i64);
        let courses = ((y1 - y0) / long).ceil() as usize;
        for row in 0..courses {
            let t0 = y0 + row as f64 * long;
            let t1 = t0 + long;
            let band = clip(&clip(s.area, up * -1.0, t0), up, -t1);
            if band.len() < 3 {
                continue;
            }
            for tile in first..last {
                // Tiles differ a little in colour, as fired clay does.
                self.brush = tones.get((tile.wrapping_mul(7).wrapping_add(row as i64 * 13).rem_euclid(17) % 3) as usize).copied().unwrap_or(0);
                for flat in 0..FLATS {
                    let x = |k: usize| (tile as f64 + k as f64 / FLATS as f64) * wide;
                    let (a, b) = (x(flat), x(flat + 1));
                    let cell = clip(&clip(&band, across * -1.0, a), across, -b);
                    if cell.len() < 3 {
                        continue;
                    }
                    let round = |k: usize| (std::f64::consts::PI * k as f64 / FLATS as f64).sin() * WAVE * s.mm;
                    let at = |p: Vec2, extra: f64| {
                        let part = ((p.dot(across) - a) / (b - a)).clamp(0.0, 1.0);
                        lift(p) + Vec3::new(0.0, 0.0, round(flat) + (round(flat + 1) - round(flat)) * part + extra)
                    };
                    // The lower end of a course stands the thickness of a tile over the upper end of the one below.
                    let rise = |p: Vec2| THICK * s.mm * (1.0 - ((p.dot(up) - t0) / long).clamp(0.0, 1.0));
                    for t in triangulate_evenodd(std::slice::from_ref(&cell)).as_chunks::<3>().0 {
                        self.tri(t.map(|p| at(p, rise(p))), rgb, h);
                    }
                    for (p, q) in cell.iter().zip(cell.iter().cycle().skip(1)) {
                        if (p.dot(up) - t0).abs() < 1e-6 * long && (q.dot(up) - t0).abs() < 1e-6 * long {
                            // At the eaves the hollow under a tile is closed.
                            let low = |p: Vec2| if row == 0 { lift(p) } else { at(p, 0.0) };
                            self.quad([low(*p), low(*q), at(*q, THICK * s.mm), at(*p, THICK * s.mm)], rgb, h);
                        }
                    }
                }
            }
        }
        true
    }

    /// The sheets or panels of `s`, their ribs running up the slope; `lift` places a point of the block on their flat.
    pub(crate) fn sheeted(&mut self, s: &Slope, lift: &dyn Fn(Vec2) -> Vec3, sheet: &Sheet, (rgb, h): (cadcraft_color::Rgb, cadcraft_doc::Handle)) -> bool {
        let steep = s.g.len();
        if steep < 0.05 || s.mm <= 0.0 {
            return false;
        }
        let across = (s.g * (1.0 / steep)).perp();
        let (x0, x1) = s.area.iter().map(|p| p.dot(across)).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let wide = sheet.pitch * s.mm;
        let cells = ((x1 - x0) / wide + 1.0) * sheet.profile.len() as f64;
        if !(cells > 0.0 && cells < MOST) {
            return false;
        }
        for rib in (x0 / wide).floor() as i64..(x1 / wide).ceil() as i64 {
            for (&(u0, z0), &(u1, z1)) in sheet.profile.iter().zip(sheet.profile.iter().skip(1)) {
                let (a, b) = ((rib as f64 + u0) * wide, (rib as f64 + u1) * wide);
                let cell = clip(&clip(s.area, across * -1.0, a), across, -b);
                if cell.len() < 3 || b <= a {
                    continue;
                }
                let at = |p: Vec2| lift(p) + Vec3::new(0.0, 0.0, (z0 + (z1 - z0) * ((p.dot(across) - a) / (b - a)).clamp(0.0, 1.0)) * s.mm);
                for t in triangulate_evenodd(std::slice::from_ref(&cell)).as_chunks::<3>().0 {
                    self.tri(t.map(at), rgb, h);
                }
            }
        }
        true
    }

    /// The ridge tiles from `a` to `b`, over the tiles of both sides.
    pub(crate) fn ridge_tiles(&mut self, (a, b): (Vec3, Vec3), mm: f64, tone: u8, (rgb, h): (cadcraft_color::Rgb, cadcraft_doc::Handle)) {
        if (b - a).len() < 1e-9 {
            return;
        }
        let side = Vec3::new(a.y - b.y, b.x - a.x, 0.0).normalized() * (RIDGE_MM * mm);
        let top = Vec3::new(0.0, 0.0, RIDGE_MM * mm);
        let ring: [Vec3; 7] = std::array::from_fn(|k| {
            let (s, c) = (std::f64::consts::PI * k as f64 / 6.0).sin_cos();
            side * c + top * s + Vec3::new(0.0, 0.0, THICK * mm)
        });
        self.brush = tone;
        let edge = Ink { rgb: crate::scene::darker(rgb), aci7: false };
        for (p, q) in ring.iter().zip(ring.iter().skip(1)) {
            self.quad([a + *p, a + *q, b + *q, b + *p], rgb, h);
            for end in [a, b] {
                self.seg(end + *p, end + *q, edge, h);
            }
        }
    }
}
