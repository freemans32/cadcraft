//! Ceilings as they are built, from the pieces the drawing gives ([`CeilingParams::works`], millimetres): boards, framing, hangers, insulation,
//! boxings and hatches; and floors on joists, which are not solid slabs.

use cadcraft_color::Rgb;
use cadcraft_doc::{CeilingInsulation, CeilingKind, CeilingLayer, CeilingParams, Handle, JoistKind, SlabJoists};
use cadcraft_geom::{Vec2, Vec3};

use crate::Scene;
use crate::finish::{self, of};
use crate::scene::{Ink, darker};

const STEEL: Rgb = Rgb(186, 192, 196);
const BATTEN: Rgb = Rgb(192, 152, 104);
const WOOL: Rgb = Rgb(232, 208, 118);
const ROCK: Rgb = Rgb(176, 158, 104);
const CELLULOSE: Rgb = Rgb(160, 160, 156);
const FOAM: Rgb = Rgb(238, 238, 232);
/// The plaster of a boxing or a hatch drawn thin, and the thickness of a board, mm.
const PLASTER: Rgb = Rgb(239, 236, 228);
const BOARD_MM: f64 = 13.0;
/// How far the heel of a joist shows under its blocks, mm.
const HEEL_MM: f64 = 30.0;

fn colour(text: &str, or: Rgb) -> Rgb {
    u32::from_str_radix(text.trim_start_matches('#'), 16).map_or(or, |n| Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

impl Scene {
    /// A ceiling with its build-up, `outline` in the world.
    pub(crate) fn built_ceiling(&mut self, c: &CeilingParams, outline: &[Vec2], world: &dyn Fn(Vec2) -> Vec2, k: Ink, h: Handle) {
        let Some(b) = &c.build else { return };
        let works = c.works();
        let mm = c.units.mm_per_unit;
        // From millimetres at the origin of the ceiling's block.
        let at = |p: Vec3| {
            let q = world(Vec2::new(p.x / mm, p.y / mm));
            Vec3::new(q.x, q.y, p.z / mm)
        };
        let flat = |p: Vec2| world(p / mm);
        let holes: Vec<Vec<Vec2>> = works.hatches.iter().map(|q| q.iter().map(|p| flat(*p)).collect()).collect();
        let from = (self.tris.len(), self.segs.len());
        let panelled = b.kind == CeilingKind::Panelling;
        let lining = colour(if panelled { &b.panelling.colour } else { b.board.colour() }, PLASTER);
        for &(layer, z0, z1) in &works.layers {
            let rgb = match layer {
                CeilingLayer::Boards => lining,
                CeilingLayer::Insulation => match b.insulation {
                    CeilingInsulation::RockWool | CeilingInsulation::BlownRockWool => ROCK,
                    CeilingInsulation::Cellulose => CELLULOSE,
                    _ => WOOL,
                },
                // The framing is drawn piece by piece; a film has no thickness to show.
                CeilingLayer::Framework | CeilingLayer::Vapour => continue,
            };
            if z1 - z0 < 0.5 {
                continue;
            }
            self.brush = 0;
            if layer == CeilingLayer::Boards && b.kind == CeilingKind::Tiles {
                self.brush = finish::ceiling(c.tile_x_mm, c.tile_y_mm);
                self.prism(outline, &holes, z0 / mm, z1 / mm, k, h);
            } else {
                self.prism(outline, &holes, z0 / mm, z1 / mm, Ink { rgb, aci7: false }, h);
            }
        }
        self.brush = 0;
        let under = c.elevation_mm / mm;
        if panelled && b.panelling.kind.boards() {
            let ink = Ink { rgb: darker(lining), aci7: false };
            for &(p, q) in &works.joints {
                let (p, q) = (flat(p), flat(q));
                self.seg(p.to3(under), q.to3(under), ink, h);
            }
        }
        for (face, low, high) in &works.drops {
            let ring: Vec<Vec2> = face.iter().map(|p| flat(*p)).collect();
            self.prism(&ring, &[], low / mm, (low + BOARD_MM) / mm, Ink { rgb: PLASTER, aci7: false }, h);
            let ink = Ink { rgb: darker(PLASTER), aci7: false };
            for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (a, z) = (low / mm, high / mm);
                self.quad([p.to3(a), q.to3(a), q.to3(z), p.to3(z)], PLASTER, h);
                self.seg(p.to3(a), p.to3(z), ink, h);
            }
        }
        for hatch in &holes {
            let ink = Ink { rgb: darker(PLASTER), aci7: false };
            let &[a, b, c, d] = hatch.as_slice() else { continue };
            self.quad([a, b, c, d].map(|p| p.to3(under - 2.0 / mm)), PLASTER, h);
            for (p, q) in [(a, b), (b, c), (c, d), (d, a)] {
                self.seg(p.to3(under - 2.0 / mm), q.to3(under - 2.0 / mm), ink, h);
            }
        }
        // A sloping ceiling rises along its way: the framing and the hangers already do.
        if let Some(slope) = b.slope {
            let way = Vec2::from_angle(slope.toward_deg.to_radians());
            let way = (world(way) - world(Vec2::ZERO)).normalized();
            let low = outline.iter().map(|p| p.dot(way)).fold(f64::MAX, f64::min);
            let rise = slope.deg.to_radians().tan();
            let lift = |p: &mut Vec3| p.z += (Vec2::new(p.x, p.y).dot(way) - low) * rise;
            self.tris.iter_mut().skip(from.0).flat_map(|t| &mut t.p).for_each(lift);
            self.segs.iter_mut().skip(from.1).flat_map(|s| [&mut s.a, &mut s.b]).for_each(lift);
        }
        let (wide, high) = works.member_mm;
        let frame = if panelled { BATTEN } else { STEEL };
        for &(a, b) in &works.members {
            self.stick((a, b), (wide, high), &at, frame, h);
        }
        for &(a, b) in &works.hangers {
            self.tube((a, b), 4.0, 4, &at, darker(STEEL), h);
        }
    }

    /// A bar `wide` by `high` along its axis from `a` to `b`, millimetres.
    fn stick(&mut self, (a, b): (Vec3, Vec3), (wide, high): (f64, f64), at: &dyn Fn(Vec3) -> Vec3, rgb: Rgb, h: Handle) {
        let way = (b - a).normalized();
        let side = if way.z.abs() > 0.99 { Vec3::new(1.0, 0.0, 0.0) } else { way.cross(Vec3::new(0.0, 0.0, 1.0)).normalized() };
        let (side, up) = (side * (wide / 2.0), side.cross(way) * (high / 2.0));
        let end = |p: Vec3| [p - side - up, p + side - up, p + side + up, p - side + up].map(at);
        self.solid_of(end(a), end(b), rgb, h);
    }

    /// Under the topping of a floor on joists, from `z0` to `z1`: the joists, their heels showing, and the blocks between them; a timber floor
    /// has none. `lines` are the joists' axes in the world.
    pub(crate) fn joist_floor(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], (z0, z1): (f64, f64), j: &SlabJoists, lines: &[[Vec2; 2]], (mm, h): (f64, Handle)) {
        let blocks = match j.kind {
            JoistKind::ConcreteBlocks => Some(("concrete", Rgb(150, 150, 146))),
            JoistKind::ClayBlocks => Some(("terracotta", Rgb(178, 98, 66))),
            JoistKind::FoamBlocks => Some(("", FOAM)),
            JoistKind::Timber => None,
        };
        if let Some((name, rgb)) = blocks {
            self.brush = if name.is_empty() { 0 } else { of(name) };
            self.prism(outline, holes, (z0 + HEEL_MM / mm).min(z1), z1, Ink { rgb, aci7: false }, h);
        }
        let (name, rgb) = if blocks.is_some() { ("concrete", Rgb(128, 128, 124)) } else { ("wood", BATTEN) };
        self.brush = of(name);
        let at = |p: Vec3| p * (1.0 / mm);
        let mid = (z0 + z1) / 2.0 * mm;
        for [a, b] in lines {
            self.stick(((*a * mm).to3(mid), (*b * mm).to3(mid)), (j.width_mm, (z1 - z0) * mm), &at, rgb, h);
        }
    }
}
