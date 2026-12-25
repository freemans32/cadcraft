//! What holds the ducts, the pipes and the cable trays: the rail and the rods of a trapeze, a clamp on its rod, a bracket on the wall. Where they are is
//! the drawing's rule (`Drawing::supports_of`), the same as on the plan and in the take-off.

use cadcraft_color::Rgb;
use cadcraft_doc::{Drawing, Entity, InsulationSide, SupportKind, SupportPlace};
use cadcraft_geom::Vec2;

use crate::scene::{DEFAULT_ALTITUDE_MM, Ink, Looks, Scene};
use crate::shapes::{Axis, Kit, Of};

/// The rail of a trapeze or the arm of a bracket: how high it is, and half its width, mm.
const RAIL_MM: f64 = 41.0;
const HALF_RAIL_MM: f64 = 20.5;
/// How far it goes beyond the side of the run, mm.
const BEYOND_MM: f64 = 40.0;
/// The radius of a threaded rod and the band of a clamp, mm.
const ROD_MM: f64 = 5.0;
const BAND_MM: f64 = 3.0;
/// The rods of a run on no storey, or over the top of its own, mm above the run.
const FREE_ROD_MM: f64 = 300.0;
/// Grey whatever colour the run has: in the colour of its duct, a support could not be told from it.
const STEEL: Ink = Ink { rgb: Rgb(165, 170, 175), aci7: false };

impl Scene {
    /// The supports of a run; nothing for any other object.
    pub(crate) fn supports(&mut self, d: &Drawing, e: &Entity, mm: f64, looks: &Looks) {
        let places = d.supports_of(e.handle);
        let Some((a, b)) = ends(d, e).filter(|_| !places.is_empty()) else { return };
        // A duct says where its sheet is, a pipe where its insulation is.
        let wrap = d.duct_ends(e.handle).and_then(|(p, ..)| p.insulation).filter(|i| i.side == InsulationSide::Outside).map_or(0.0, |i| i.thickness_mm);
        let rise = looks.rises.get(&e.handle).copied().unwrap_or_default();
        let usual = looks.mounts.laid.get(&e.handle).copied().unwrap_or(DEFAULT_ALTITUDE_MM);
        let storey = cadcraft_doc::level_of(e).and_then(|l| d.level(&l)).map(|l| l.height_mm);
        for s in &places {
            let t = a.dist(s.at) / a.dist(b).max(1e-12);
            let z0 = s.low_mm.unwrap_or(usual) - wrap + rise.0 + (rise.1 - rise.0) * t;
            let top = storey.map(|h| h - z0).filter(|h| *h > s.height_mm).unwrap_or(s.height_mm + FREE_ROD_MM);
            let place = |p: Vec2| s.at + s.along * p.x + s.along.perp() * p.y;
            Kit { scene: self, place: &place, z0, mm, ink: STEEL, handle: e.handle }.support(s, top);
        }
    }
}

fn ends(d: &Drawing, e: &Entity) -> Option<(Vec2, Vec2)> {
    let duct = d.duct_ends(e.handle).map(|r| (r.1, r.2));
    duct.or_else(|| d.pipe_ends(e.handle).map(|r| (r.1, r.2))).or_else(|| d.trunking_ends(e.handle).map(|r| (r.1, r.2)))
}

impl Kit<'_> {
    /// A support: x along the run, z 0 at the underside of what it holds; its rods go up to `top`, mm.
    fn support(&mut self, s: &SupportPlace, top: f64) {
        let across = |p: &Vec2| (*p - s.at).dot(s.along.perp()) * self.mm;
        let rods: Vec<f64> = s.rods.iter().map(across).collect();
        let plate = s.plate.as_ref().map(across);
        let (half, high) = (s.width_mm / 2.0, s.height_mm);
        let rail = (-HALF_RAIL_MM, HALF_RAIL_MM);
        match s.kind {
            SupportKind::Trapeze => {
                self.block(rail, (-half - BEYOND_MM, half + BEYOND_MM), (-RAIL_MM, 0.0), Of::Galvanised);
                for y in rods {
                    self.rod((0.0, y, 0.0), Axis::Z, (-RAIL_MM - 12.0, top), ROD_MM, Of::Steel);
                }
            }
            SupportKind::Clamp => {
                if (s.width_mm - high).abs() < 1.0 {
                    self.rod((0.0, 0.0, high / 2.0), Axis::X, (-15.0, 15.0), half + BAND_MM, Of::Galvanised);
                } else {
                    self.block((-15.0, 15.0), (-half - BAND_MM, half + BAND_MM), (-BAND_MM, high + BAND_MM), Of::Galvanised);
                }
                for y in rods {
                    self.rod((0.0, y, 0.0), Axis::Z, (high, top), ROD_MM, Of::Steel);
                }
            }
            SupportKind::Bracket => {
                let Some(wall) = plate else { return };
                let far = -wall.signum() * half;
                self.block(rail, (far.min(wall), far.max(wall)), (-RAIL_MM, 0.0), Of::Galvanised);
                let back = wall - wall.signum() * 4.0;
                self.block((-BEYOND_MM, BEYOND_MM), (back.min(wall), back.max(wall)), (-110.0, 30.0), Of::Galvanised);
            }
        }
    }
}
