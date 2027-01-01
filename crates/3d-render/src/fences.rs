//! perso-3d (FORK-3D.md): a fence from the pieces the plan and the take-off read: posts, slats, boards and bases, wire mesh.

use cadcraft_color::Rgb;
use cadcraft_doc::{FenceMasonry, FenceMaterial, FenceParams, FencePart, FencePostKind, Handle};
use cadcraft_geom::{Vec2, Vec3};

use crate::finish;
use crate::scene::{Ink, Scene};

/// The colour of the concrete of a base plate.
const CONCRETE: Rgb = Rgb(172, 170, 164);
/// The wood a fence is offered in: drawn with its grain; any other colour is a paint.
const WOOD: &str = "#a0764a";

impl Scene {
    pub(crate) fn fence(&mut self, f: &FenceParams, world: &dyn Fn(Vec2) -> Vec2, k: Ink, h: Handle, mm: f64) {
        let built = f.build();
        let u = |v: f64| v / mm;
        let at = |p: Vec2| world(p / mm);
        let lift = f.elevation_mm;
        let rgb = |hex: &str| u32::from_str_radix(hex.trim_start_matches('#'), 16).map_or(k.face(), |n| Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        // A colour and its texture: wood of its usual colour shows its grain.
        let made = |hex: &str| (rgb(hex), if f.material == FenceMaterial::Wood && hex.eq_ignore_ascii_case(WOOD) { finish::of("wood") } else { 0 });
        // A low wall takes the colour of its piers; between other posts it is left in plain render.
        let wall = if f.post == FencePostKind::Masonry { rgb(&f.post_colour) } else { CONCRETE };
        let masonry = (wall, if f.masonry == FenceMasonry::Stone { finish::of("stone") } else { 0 });
        for p in &built.posts {
            let side = p.dir * (u(p.side_mm) / 2.0);
            let ring = |grow: f64| {
                let c = p.at / mm;
                let (a, b) = (side * grow, side.perp() * grow);
                [c - a - b, c + a - b, c + a + b, c - a + b].map(world)
            };
            let (colour, brush) = match f.post {
                FencePostKind::Masonry => masonry,
                FencePostKind::Wood => made(&f.post_colour),
                FencePostKind::Metal => (rgb(&f.post_colour), 0),
            };
            let ink = Ink { rgb: colour, aci7: false };
            self.brush = brush;
            self.prism(&ring(1.0), &[], u(lift + p.foot_mm), u(lift + p.top_mm), ink, h);
            if f.cap {
                // A cap a little wider than its post; of stone colour over masonry.
                let (grow, high) = if f.post == FencePostKind::Masonry { (1.15, 50.0) } else { (1.2, 20.0) };
                self.brush = 0;
                self.prism(&ring(grow), &[], u(lift + p.top_mm), u(lift + p.top_mm + high), ink, h);
            }
        }
        for p in &built.plates {
            let (a, b) = (at(p.a), at(p.b));
            if a.dist(b) <= 1e-9 {
                continue;
            }
            let half = (b - a).perp() * (u(p.thick_mm) / 2.0 / a.dist(b));
            let (colour, brush) = match p.part {
                FencePart::Plank => (CONCRETE, finish::of("concrete")),
                FencePart::Wall => masonry,
                FencePart::Frame => (rgb(f.metal_colour()), 0),
                _ => made(&f.colour),
            };
            let face = |off: Vec2| {
                let (a, b) = (a + off, b + off);
                [a.to3(u(lift + p.low_mm[0])), b.to3(u(lift + p.low_mm[1])), b.to3(u(lift + p.high_mm[1])), a.to3(u(lift + p.high_mm[0]))]
            };
            self.brush = brush;
            self.solid_of(face(half * -1.0), face(half), colour, h);
        }
        self.brush = 0;
        let wire = Ink { rgb: rgb(&f.colour), aci7: false };
        for m in &built.meshes {
            let (a, b) = (at(m.a), at(m.b));
            let len_mm = m.a.dist(m.b);
            if len_mm <= 1e-9 || m.mesh_mm.iter().any(|v| *v < 5.0) {
                continue;
            }
            // A point of the panel: `t` of the way along, `s` of the way up.
            let point = |t: f64, s: f64| -> Vec3 {
                let low = m.low_mm[0] + (m.low_mm[1] - m.low_mm[0]) * t;
                let high = m.high_mm[0] + (m.high_mm[1] - m.high_mm[0]) * t;
                (a + (b - a) * t).to3(u(lift + low + (high - low) * s))
            };
            let tall = m.high_mm[0] - m.low_mm[0];
            // ponytail: wires are lines, one pixel at any distance; at most 500 a way in a panel.
            let ups = ((len_mm / m.mesh_mm[0]).round() as usize).clamp(1, 500);
            for i in 0..=ups {
                let t = i as f64 / ups as f64;
                self.seg(point(t, 0.0), point(t, 1.0), wire, h);
            }
            let rows = ((tall / m.mesh_mm[1]).round() as usize).clamp(1, 500);
            for i in 0..=rows {
                let s = i as f64 / rows as f64;
                self.seg(point(0.0, s), point(1.0, s), wire, h);
            }
            // The folds of a rigid panel stand out as bands.
            for fold in &m.folds_mm {
                let band = |over: f64| (fold + over) / tall.max(1.0);
                self.quad([point(0.0, band(-8.0)), point(1.0, band(-8.0)), point(1.0, band(8.0)), point(0.0, band(8.0))], wire.rgb, h);
            }
        }
    }
}
