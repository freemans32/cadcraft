//! What holds the ducts, the pipes and the cable trays: the rail and the rods of a trapeze, a clamp on its rod, a bracket on the wall, a frame on its feet. Where they are is
//! the drawing's rule (`Drawing::supports_of`), the same as on the plan and in the take-off.

use cadcraft_color::Rgb;
use cadcraft_doc::{Deck, Drawing, Entity, EntityKind, HvacUnits, InsulationSide, Metalwork, SUPPORT_FOOT_MM, SlabKind, StandKind, SupportKind, SupportPlace, WorkBar, WorkFinish, WorkRole, slab_of};
use cadcraft_doc::Handle;
use cadcraft_geom::{Vec2, point_in_polygon};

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
/// The feet of a frame, in black rubber: how thick their edge is, and how high they rise round the post, mm.
const RUBBER: Ink = Ink { rgb: Rgb(45, 45, 48), aci7: false };
const FOOT_EDGE_MM: f64 = 20.0;
const FOOT_HIGH_MM: f64 = 75.0;
/// The rail let into a rubber block, mm.
const RUBBER_RAIL_WIDE_MM: f64 = 40.0;
const RUBBER_RAIL_HIGH_MM: f64 = 20.0;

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
            // A frame stands on the roof slab under its feet, else on the zero of the level.
            let deck = if s.kind == SupportKind::Feet { deck_under(d, e, &s.rods, z0 - RAIL_MM) } else { 0.0 };
            Kit { scene: self, place: &place, z0, mm, ink: STEEL, handle: e.handle }.support(s, top, deck);
        }
    }
}

impl Scene {
    /// The stand of a unit laid on a roof; nothing for any other object.
    pub(crate) fn stand(&mut self, d: &Drawing, e: &Entity, mm: f64, decks: &[Deck]) {
        let Some(s) = d.stand_of(e.handle, decks) else { return };
        let k = (STEEL, e.handle);
        self.brush = crate::finish::of("steel");
        let at = |p: Vec2, z: f64| p.to3(z / mm);
        let wide = RAIL_MM / mm;
        // A flat bar whose top is at `top`.
        let level = |scene: &mut Scene, (a, b): (Vec2, Vec2), top: f64| scene.bar(at(a, top - HALF_RAIL_MM), at(b, top - HALF_RAIL_MM), wide, k);
        match s.kind {
            StandKind::Feet => {
                for r in &s.cross {
                    level(self, *r, s.low_mm);
                }
                for r in &s.rails {
                    level(self, *r, s.low_mm - RAIL_MM);
                }
                for f in &s.feet {
                    let way = s.rails.first().map_or(Vec2::new(1.0, 0.0), |r| (r.1 - r.0).normalized());
                    let place = |p: Vec2| f.at + way * p.x + way.perp() * p.y;
                    let mut kit = Kit { scene: self, place: &place, z0: f.deck_mm, mm, ink: STEEL, handle: e.handle };
                    let (post, top) = ((-HALF_RAIL_MM, HALF_RAIL_MM), s.low_mm - 2.0 * RAIL_MM - f.deck_mm);
                    kit.block(post, post, (0.0, top.max(FOOT_HIGH_MM)), Of::Galvanised);
                    kit.foot(0.0, 0.0);
                }
            }
            StandKind::Rubber => {
                let Some(b) = s.block else { return };
                let top = s.low_mm;
                for (foot, rail) in s.feet.iter().zip(&s.rails) {
                    let way = (rail.1 - rail.0).normalized();
                    self.rubber_block(foot.at, way, (b.length_mm / mm, b.width_mm / mm), (top - b.block_mm, top), mm, e.handle);
                    if b.raise_mm > 0.0 {
                        let (half, side) = (way * (b.length_mm / mm / 2.0), way.perp() * (b.width_mm / mm / 2.0));
                        let ring = [foot.at - half - side, foot.at + half - side, foot.at + half + side, foot.at - half + side];
                        let low = top - b.block_mm - b.raise_mm;
                        self.brush = 0;
                        self.solid_of(ring.map(|p| at(p, low)), ring.map(|p| at(p, top - b.block_mm)), RUBBER.rgb, e.handle);
                    }
                    // The aluminium rail let into its top, a little shorter than the block.
                    let end = way * (2.5 / mm);
                    let point = |p: Vec2| (p * mm).to3(top - RUBBER_RAIL_HIGH_MM / 2.0);
                    let bar = WorkBar {
                        a: point(rail.0 + end),
                        b: point(rail.1 - end),
                        wide_mm: RUBBER_RAIL_WIDE_MM,
                        high_mm: RUBBER_RAIL_HIGH_MM,
                        round: false,
                        turn: 0.0,
                        section: Some("rail".into()),
                        role: WorkRole::Brace,
                        finish: WorkFinish::Aluminium,
                    };
                    self.metalwork(&Metalwork { bars: vec![bar], plates: Vec::new() }, HvacUnits::of(d), &|p| p, (STEEL, e.handle));
                }
            }
            StandKind::Pitched => {
                // The bars laid across the roof, then the arms: one along the roof, one level under the unit, a post between them at the low side.
                let decks: Vec<f64> = s.feet.iter().map(|f| f.deck_mm).collect();
                for (r, z) in s.cross.iter().zip(decks.iter().step_by(2)) {
                    level(self, *r, z + RAIL_MM);
                }
                if let [h0, h1, l0, l1] = s.feet.as_slice() {
                    for (h, l) in [(h0, l0), (h1, l1)] {
                        self.bar(at(h.at, h.deck_mm + RAIL_MM + HALF_RAIL_MM), at(l.at, l.deck_mm + RAIL_MM + HALF_RAIL_MM), wide, k);
                        level(self, (h.at, l.at), s.low_mm);
                        let low = h.at + (l.at - h.at) * 0.92;
                        self.bar(at(low, l.deck_mm + (h.deck_mm - l.deck_mm) * 0.08 + 2.0 * RAIL_MM), at(low, s.low_mm - RAIL_MM), wide, k);
                    }
                }
            }
        }
    }
}

impl Scene {
    /// A block of grained rubber from `low` to `top` (mm), its flanks leaning in, with the groove its rail sits in.
    fn rubber_block(&mut self, at: Vec2, way: Vec2, (long, wide): (f64, f64), (low, top): (f64, f64), mm: f64, h: Handle) {
        let (half, across) = (way * (long / 2.0), way.perp());
        let ring = |from: f64, to: f64, z: f64| [at - half + across * from, at + half + across * from, at + half + across * to, at - half + across * to].map(|p| p.to3(z / mm));
        let (edge, groove) = (wide / 2.0, (RUBBER_RAIL_WIDE_MM / 2.0 / mm).min(wide / 2.0));
        let lean = (wide * 0.08).min(edge - groove);
        let floor = top - RUBBER_RAIL_HIGH_MM;
        // How far the flank has come in at `z`.
        let side = |z: f64| edge - lean * ((z - low) / (top - low).max(1e-9));
        self.brush = 0;
        self.solid_of(ring(-edge, edge, low), ring(-side(floor), side(floor), floor), RUBBER.rgb, h);
        for way in [-1.0, 1.0] {
            let lip = |out: f64, z: f64| if way < 0.0 { ring(-out, -groove, z) } else { ring(groove, out, z) };
            self.solid_of(lip(side(floor), floor), lip(side(top), top), RUBBER.rgb, h);
        }
    }
}

/// The highest top of a slab of the run's level under one of the feet and below `under`, mm; 0 when there is none.
fn deck_under(d: &Drawing, run: &Entity, feet: &[Vec2], under: f64) -> f64 {
    let level = cadcraft_doc::level_of(run);
    let tops = d.model.iter().filter(|e| cadcraft_doc::level_of(e) == level).filter_map(|e| {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let slab = slab_of(e).filter(|s| s.kind != SlabKind::Foundation)?;
        let (sin, cos) = i.rotation.sin_cos();
        let world = |p: Vec2| Vec2::new(i.insert.x + p.x * i.scale.x * cos - p.y * i.scale.y * sin, i.insert.y + p.x * i.scale.x * sin + p.y * i.scale.y * cos);
        let outline: Vec<Vec2> = slab.edge_outline().into_iter().map(world).collect();
        let top = slab.edge_elevation_mm();
        (top < under && feet.iter().any(|f| point_in_polygon(&outline, *f))).then_some(top)
    });
    tops.reduce(f64::max).unwrap_or(0.0)
}

fn ends(d: &Drawing, e: &Entity) -> Option<(Vec2, Vec2)> {
    let duct = d.duct_ends(e.handle).map(|r| (r.1, r.2));
    duct.or_else(|| d.pipe_ends(e.handle).map(|r| (r.1, r.2))).or_else(|| d.trunking_ends(e.handle).map(|r| (r.1, r.2)))
}

impl Kit<'_> {
    /// The rubber foot round a post at `y`, laid at `floor`, mm.
    fn foot(&mut self, y: f64, floor: f64) {
        self.ink = RUBBER;
        let square = |r: f64| ((-r, r), (y - r, y + r));
        let (wide, neck) = (square(SUPPORT_FOOT_MM / 2.0), square(HALF_RAIL_MM + 10.0));
        self.block(wide.0, wide.1, (floor, floor + FOOT_EDGE_MM), Of::Sheet);
        self.taper((wide.0, wide.1, floor + FOOT_EDGE_MM), (neck.0, neck.1, floor + FOOT_HIGH_MM), Of::Sheet);
        self.ink = STEEL;
    }

    /// A support: x along the run, z 0 at the underside of what it holds; its rods go up to `top`, mm.
    fn support(&mut self, s: &SupportPlace, top: f64, deck: f64) {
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
            SupportKind::Feet => {
                self.block(rail, (-half - BEYOND_MM, half + BEYOND_MM), (-RAIL_MM, 0.0), Of::Galvanised);
                // The posts go on up beside the run.
                let floor = deck - self.z0;
                let head = (high / 2.0).max(150.0);
                for y in rods {
                    let post = (y - HALF_RAIL_MM, y + HALF_RAIL_MM);
                    self.block(rail, post, (floor.min(-RAIL_MM), head), Of::Galvanised);
                    self.foot(y, floor);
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
