//! A small picture in the round of an object that is being set up, for the windows of the tools: its pieces as the plan and the takeoff have them, seen from
//! any side. It is drawn on the processor, each point of the picture showing the piece nearest the eye, so that it is the same everywhere.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use cadcraft_doc::{Metalwork, WorkBar, WorkFill, WorkFinish, WorkPlate};
use cadcraft_geom::{Vec2, Vec3};
use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, pos2};

const SKY: [Color32; 2] = [Color32::from_rgb(0xbf, 0xd3, 0xe0), Color32::from_rgb(0xee, 0xf2, 0xf3)];
pub(super) const GRASS: Color32 = Color32::from_rgb(0x8c, 0x94, 0x80);
const PERSON: Color32 = Color32::from_rgb(0x6f, 0x7d, 0x88);
/// How far the eye looks down until it is changed, degrees.
pub(super) const DOWN: f64 = 17.0;
/// The ground: not drawn from below, where it would hide everything.
const GROUND: u32 = u32::MAX;
/// Points of the picture worked out for each one shown, each way: its edges are smooth.
const FINE: usize = 2;
const MAX_SIDE: usize = 2400;

/// What a face lets through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Skin {
    Solid,
    Glass,
    /// Wires, their pitch along the face and up it, mm.
    Wires(f64, f64),
}

/// Three points of a face, with their places on it, mm.
struct Tri {
    at: [Vec3; 3],
    on: [Vec2; 3],
    face: u32,
}

struct Face {
    fill: Color32,
    skin: Skin,
    normal: Vec3,
    /// No edge is drawn between faces of the same piece that say the same: a tube looks round.
    piece: u32,
}

/// The pieces of an object, mm.
#[derive(Default)]
pub(super) struct Scene {
    tris: Vec<Tri>,
    faces: Vec<Face>,
    pieces: u32,
}

pub(super) fn finish_colour(f: WorkFinish) -> Color32 {
    match f {
        WorkFinish::Galvanised => Color32::from_rgb(0xa9, 0xb0, 0xb4),
        WorkFinish::Steel => Color32::from_rgb(0x84, 0x7d, 0x78),
        WorkFinish::Grey => Color32::from_rgb(0x41, 0x47, 0x4c),
        WorkFinish::Yellow => Color32::from_rgb(0xe8, 0xb6, 0x1e),
        WorkFinish::White => Color32::from_rgb(0xf1, 0xf1, 0xee),
        WorkFinish::Stainless => Color32::from_rgb(0xc4, 0xc9, 0xcc),
        WorkFinish::Aluminium => Color32::from_rgb(0xb7, 0xbb, 0xbd),
        WorkFinish::Wood => Color32::from_rgb(0xb5, 0x85, 0x52),
        WorkFinish::Composite => Color32::from_rgb(0x7a, 0x5c, 0x48),
        WorkFinish::Concrete => Color32::from_rgb(0xb4, 0xb2, 0xab),
        WorkFinish::Glass => Color32::from_rgb(0x9c, 0xc8, 0xd6),
    }
}

fn unit(v: Vec3) -> Vec3 {
    v * (1.0 / v.len().max(1e-9))
}

impl Scene {
    fn face(&mut self, ring: &[Vec3], fill: Color32, skin: Skin, piece: u32) {
        let [a, b, .., d] = ring else { return };
        let normal = unit((*b - *a).cross(*d - *a));
        let along = unit(*b - *a);
        let up = normal.cross(along);
        let on = |p: Vec3| Vec2::new((p - *a).dot(along), (p - *a).dot(up));
        let face = self.faces.len() as u32;
        self.faces.push(Face { fill, skin, normal, piece });
        self.tris.extend(ring.windows(2).skip(1).filter_map(|w| {
            let at = [*a, *w.first()?, *w.get(1)?];
            Some(Tri { at, on: at.map(on), face })
        }));
    }

    fn next(&mut self) -> u32 {
        self.pieces += 1;
        self.pieces
    }

    /// What is between a convex outline and the same moved by `by`.
    pub(super) fn prism(&mut self, ring: &[Vec3], by: Vec3, fill: Color32, skin: Skin) {
        let piece = self.next();
        let far: Vec<Vec3> = ring.iter().map(|p| *p + by).collect();
        self.face(ring, fill, skin, piece);
        self.face(&far, fill, skin, piece);
        for k in 0..ring.len() {
            let l = (k + 1) % ring.len();
            self.face(&[ring[k], ring[l], far[l], far[k]], fill, skin, piece);
        }
    }

    /// A block: the middle of its foot, the way its length goes, its length, its width and its height.
    pub(super) fn block(&mut self, foot: Vec3, way: Vec2, (long, wide, high): (f64, f64, f64), fill: Color32) {
        let (x, y) = (way * (long / 2.0), way.perp() * (wide / 2.0));
        let ring = [x * -1.0 - y, x - y, x + y, y - x].map(|v| foot + v.to3(0.0));
        self.prism(&ring, Vec3::new(0.0, 0.0, high), fill, Skin::Solid);
    }

    /// A plate that stands up from `a` to `b`, its foot and its top at each end.
    pub(super) fn upright(&mut self, (a, b): (Vec2, Vec2), low: [f64; 2], high: [f64; 2], thick: f64, (fill, skin): (Color32, Skin)) {
        let out = (b - a).normalized().perp() * thick;
        let back = out * 0.5;
        let ring = [(a, low[0]), (b, low[1]), (b, high[1]), (a, high[0])].map(|(p, z)| (p - back).to3(z));
        self.prism(&ring, out.to3(0.0), fill, skin);
    }

    /// A wire mesh that stands up: one sheet, without a thickness.
    pub(super) fn mesh(&mut self, (a, b): (Vec2, Vec2), low: [f64; 2], high: [f64; 2], pitch: [f64; 2], fill: Color32) {
        let piece = self.next();
        let ring = [(a, low[0]), (b, low[1]), (b, high[1]), (a, high[0])].map(|(p, z)| p.to3(z));
        self.face(&ring, fill, Skin::Wires(pitch[0], pitch[1]), piece);
    }

    /// A flat ground, or a floor, between four points.
    pub(super) fn ground(&mut self, ring: &[Vec3], fill: Color32) {
        self.face(ring, fill, Skin::Solid, GROUND);
    }

    /// A folded sheet: the line of its section, and how far it goes on.
    pub(super) fn sheet(&mut self, line: &[Vec3], by: Vec3, fill: Color32) {
        let piece = self.next();
        for w in line.windows(2) {
            if let [a, b] = w {
                self.face(&[*a, *b, *b + by, *a + by], fill, Skin::Solid, piece);
            }
        }
    }

    /// A piece of a roof frame, with its own section.
    pub(super) fn framing(&mut self, p: &cadcraft_doc::FramePiece, fill: Color32) {
        let rings: Vec<Vec<Vec3>> = p.size.outline().iter().map(|r| r.iter().map(|q| p.b + p.side() * q.x + p.up * q.y).collect()).collect();
        if let Some((outline, holes)) = rings.split_first() {
            self.flat(outline, holes, p.length_mm(), fill, Skin::Solid);
        }
    }

    /// A straight tube or bar.
    pub(super) fn tube(&mut self, a: Vec3, b: Vec3, side: f64, round: bool, fill: Color32) {
        let (role, finish) = (cadcraft_doc::WorkRole::Rail, WorkFinish::Steel);
        self.bar(&WorkBar { a, b, wide_mm: side, high_mm: side, round, turn: 0.0, section: None, role, finish }, fill);
    }

    fn bar(&mut self, b: &WorkBar, fill: Color32) {
        let way = unit(b.b - b.a);
        let wide = if way.z.abs() > 0.95 { Vec2::from_angle(b.turn).to3(0.0) } else { unit(Vec3::new(-way.y, way.x, 0.0)) };
        let high = way.cross(wide);
        let (w, h) = (wide * (b.wide_mm / 2.0), high * (b.high_mm / 2.0));
        let n = if b.round { 10 } else { 4 };
        let ring: Vec<Vec3> = if b.round {
            (0..n).map(|k| Vec2::from_angle(std::f64::consts::TAU * f64::from(k) / f64::from(n))).map(|v| b.a + w * v.x + h * v.y).collect()
        } else {
            vec![b.a - w - h, b.a + w - h, b.a + w + h, b.a - w + h]
        };
        self.prism(&ring, b.b - b.a, fill, Skin::Solid);
    }

    fn plate(&mut self, p: &WorkPlate) {
        let skin = match p.fill {
            WorkFill::Solid => Skin::Solid,
            WorkFill::Glass => Skin::Glass,
            WorkFill::Perforated => Skin::Wires(40.0, 40.0),
            WorkFill::Mesh { pitch_mm } => Skin::Wires(pitch_mm, pitch_mm),
            WorkFill::Grating { bearing_mm, cross_mm } => Skin::Wires(cross_mm, bearing_mm),
        };
        let fill = finish_colour(if p.fill == WorkFill::Glass { WorkFinish::Glass } else { p.finish });
        self.flat(&p.outline, &p.holes, p.thick_mm, fill, skin);
    }

    /// A flat plate of any outline, with holes: its upper face, its under face and its edge.
    pub(super) fn flat(&mut self, outline: &[Vec3], holes: &[Vec<Vec3>], thick: f64, fill: Color32, skin: Skin) {
        let [a, b, ..] = outline else { return };
        let next = |k: usize| outline[(k + 1) % outline.len()];
        // The normal of an outline of any shape.
        let normal = outline.iter().enumerate().fold(Vec3::new(0.0, 0.0, 0.0), |n, (k, p)| n + (*p - *a).cross(next(k) - *a));
        if normal.len() < 1e-6 {
            return;
        }
        let normal = unit(normal);
        let along = unit(*b - *a);
        let up = normal.cross(along);
        let on = |p: &Vec3| Vec2::new((*p - *a).dot(along), (*p - *a).dot(up));
        let loops: Vec<Vec<Vec2>> = std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)).map(|l| l.iter().map(on).collect()).collect();
        let piece = self.next();
        let points = cadcraft_render::triangulate_evenodd(&loops);
        for down in [0.0, thick] {
            let face = self.faces.len() as u32;
            self.faces.push(Face { fill, skin, normal, piece });
            let at = |v: Vec2| *a + along * v.x + up * v.y - normal * down;
            self.tris.extend(points.as_chunks::<3>().0.iter().map(|on| Tri { at: on.map(at), on: *on, face }));
        }
        let back = normal * -thick;
        for ring in std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)) {
            for (k, p) in ring.iter().enumerate() {
                let q = ring[(k + 1) % ring.len()];
                self.face(&[*p, q, q + back, *p + back], fill, if matches!(skin, Skin::Wires(..)) { Skin::Solid } else { skin }, piece);
            }
        }
    }

    pub(super) fn metalwork(&mut self, m: &Metalwork) {
        m.bars.iter().for_each(|b| self.bar(b, finish_colour(b.finish)));
        m.plates.iter().for_each(|p| self.plate(p));
    }

    /// Somebody 1.75 m tall, to judge the sizes by.
    pub(super) fn person(&mut self, foot: Vec3) {
        for (side, from, to, wide) in
            [(-95.0, 0.0, 850.0, 150.0), (95.0, 0.0, 850.0, 150.0), (0.0, 800.0, 1470.0, 380.0), (0.0, 1520.0, 1750.0, 200.0)]
        {
            let ring: Vec<Vec3> = (0..10)
                .map(|k| Vec2::from_angle(std::f64::consts::TAU * f64::from(k) / 10.0))
                .map(|v| foot + Vec3::new(side + v.x * wide / 2.0, v.y * wide.min(220.0) / 2.0, from))
                .collect();
            self.prism(&ring, Vec3::new(0.0, 0.0, to - from), PERSON, Skin::Solid);
        }
    }

    /// The picture, `w` by `h` points, turned and looked down on by so many degrees.
    pub(super) fn render(&self, w: usize, h: usize, (turn, down): (f64, f64)) -> ColorImage {
        let (w, h) = (w.clamp(2, MAX_SIDE), h.clamp(2, MAX_SIDE));
        let eye = Eye::new(self, w * FINE, h * FINE, turn.to_radians(), down.to_radians());
        let mut c = Canvas::new(w * FINE, h * FINE);
        // What lets through is laid over the rest.
        for clear in [false, true] {
            for t in &self.tris {
                if let Some(f) = self.faces.get(t.face as usize).filter(|f| (f.skin != Skin::Solid) == clear && (down >= 0.0 || f.piece != GROUND)) {
                    c.lay(&eye, t, f);
                }
            }
            if !clear {
                c.edges();
            }
        }
        c.shrink(w, h)
    }
}

/// Where a point of the object is in the picture.
struct Eye {
    sin: f64,
    cos: f64,
    /// How far it looks down: its sine and its cosine.
    down: (f64, f64),
    k: f64,
    /// What is in the middle of the picture, and the middle.
    from: Vec2,
    mid: Vec2,
    light: Vec3,
}

impl Eye {
    fn new(s: &Scene, w: usize, h: usize, turn: f64, down: f64) -> Eye {
        let size = Vec2::new(w as f64, h as f64);
        let mut eye = Eye {
            sin: turn.sin(),
            cos: turn.cos(),
            down: down.sin_cos(),
            k: 1.0,
            from: Vec2::ZERO,
            mid: Vec2::ZERO,
            light: unit(Vec3::new(-0.45, -0.75, 1.0)),
        };
        let seen = s.tris.iter().flat_map(|t| &t.at).map(|p| eye.see(*p)).map(|p| Vec2::new(p.x, p.y));
        let (low, high) = seen.fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| (a.min(p), b.max(p)));
        if low.x <= high.x {
            eye.k = (0.94 * size.x / (high.x - low.x).max(1.0)).min(0.92 * size.y / (high.y - low.y).max(1.0));
            (eye.from, eye.mid) = (low.mid(high), size * 0.5);
        }
        eye
    }

    fn turned(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x * self.cos - p.y * self.sin, p.x * self.sin + p.y * self.cos, p.z)
    }

    /// Across, down the picture, and away from the eye.
    fn see(&self, p: Vec3) -> Vec3 {
        let q = self.turned(p);
        let (s, c) = self.down;
        Vec3::new((q.x - self.from.x) * self.k + self.mid.x, (-(q.z * c + q.y * s) - self.from.y) * self.k + self.mid.y, q.y * c - q.z * s)
    }
}

/// The picture being drawn: its colours, how far what each point shows is, and which piece and which way it faces.
struct Canvas {
    w: usize,
    h: usize,
    ink: Vec<[f32; 3]>,
    far: Vec<f64>,
    what: Vec<(u32, [i8; 3])>,
}

fn light(c: Color32, by: f64) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| (f32::from(v) * by as f32).min(255.0))
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        let ink = (0..w * h)
            .map(|i| {
                let t = (i / w) as f32 / h as f32;
                let [a, b] = SKY.map(|c| light(c, 1.0));
                [0, 1, 2].map(|k: usize| a[k] + (b[k] - a[k]) * t)
            })
            .collect();
        Canvas { w, h, ink, far: vec![f64::INFINITY; w * h], what: vec![(0, [0; 3]); w * h] }
    }

    fn lay(&mut self, eye: &Eye, t: &Tri, f: &Face) {
        let p = t.at.map(|v| eye.see(v));
        let area = (p[1] - p[0]).xy().cross((p[2] - p[0]).xy());
        if !area.is_finite() || area.abs() < 1e-9 {
            return;
        }
        let normal = eye.turned(f.normal);
        // The side that is seen is the one that is lit.
        let (s, c) = eye.down;
        let toward = if normal.y * c - normal.z * s > 0.0 { normal * -1.0 } else { normal };
        let ink = light(f.fill, 0.62 + 0.46 * toward.dot(eye.light).max(0.0));
        let mark = (f.piece, [toward.x, toward.y, toward.z].map(|v| (v * 3.0).round() as i8));
        let span = |of: fn(&Vec3) -> f64, most: usize| {
            let (low, high) = p.iter().map(of).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            low.floor().clamp(0.0, most as f64) as usize..high.ceil().clamp(0.0, most as f64) as usize
        };
        for y in span(|v| v.y, self.h) {
            for x in span(|v| v.x, self.w) {
                let at = Vec2::new(x as f64 + 0.5, y as f64 + 0.5);
                let [u, v] = [(1, 2), (2, 0)].map(|(i, j)| (p[j] - p[i]).xy().cross(at - p[i].xy()) / area);
                let r = 1.0 - u - v;
                if u < 0.0 || v < 0.0 || r < 0.0 {
                    continue;
                }
                let far = p[0].z * u + p[1].z * v + p[2].z * r;
                let i = y * self.w + x;
                if far > self.far[i] + 0.01 {
                    continue;
                }
                let cover = match f.skin {
                    Skin::Solid => 1.0,
                    Skin::Glass => 0.35,
                    Skin::Wires(a, b) => wires(t.on[0] * u + t.on[1] * v + t.on[2] * r, [a, b], eye.k),
                };
                for (now, new) in self.ink[i].iter_mut().zip(ink) {
                    *now += (new - *now) * cover;
                }
                if f.skin == Skin::Solid {
                    (self.far[i], self.what[i]) = (far, mark);
                }
            }
        }
    }

    /// Darkens where one piece ends and another starts.
    fn edges(&mut self) {
        for y in 0..self.h - 1 {
            for x in 0..self.w - 1 {
                let i = y * self.w + x;
                if [i + 1, i + self.w].iter().any(|j| self.what[*j] != self.what[i]) {
                    self.ink[i].iter_mut().for_each(|v| *v *= 0.72);
                }
            }
        }
    }

    fn shrink(&self, w: usize, h: usize) -> ColorImage {
        let n = (FINE * FINE) as f32;
        let pixels = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w * FINE, i / w * FINE);
                let sum =
                    (0..FINE * FINE).map(|k| self.ink[(y + k / FINE) * self.w + x + k % FINE]).fold([0.0; 3], |a, b| [0, 1, 2].map(|k| a[k] + b[k]));
                let [r, g, b] = sum.map(|v| (v / n).round() as u8);
                Color32::from_rgb(r, g, b)
            })
            .collect();
        ColorImage::new([w, h], pixels)
    }
}

/// How much of the point `at` of a mesh its wires cover; those too close to be told apart are shown further apart.
fn wires(at: Vec2, pitch: [f64; 2], k: f64) -> f32 {
    let room = 5.0 * FINE as f64;
    let near = [at.x, at.y].into_iter().zip(pitch).any(|(v, step)| {
        let step = step.max(1.0) * (room / (step.max(1.0) * k)).ceil().max(1.0);
        v.rem_euclid(step) * k < 0.8 * FINE as f64
    });
    if near { 0.85 } else { 0.06 }
}

#[derive(Clone, Default)]
struct Pictures(HashMap<egui::Id, (u64, TextureHandle)>);

/// Shows the scene of `of` in `r`, drawn again only when `of`, its size or the way it is turned change; `slot` is its place in the window.
pub(super) fn show(ui: &egui::Ui, r: Rect, slot: egui::Id, of: &impl std::fmt::Debug, view: (f64, f64), scene: impl FnOnce() -> Scene) {
    let dots = r.size() * ui.ctx().pixels_per_point();
    let (w, h) = (dots.x.round() as usize, dots.y.round() as usize);
    let mut hash = DefaultHasher::new();
    (format!("{of:?}"), view.0.to_bits(), view.1.to_bits(), w, h).hash(&mut hash);
    let key = hash.finish();
    let store = egui::Id::unique("tool_pictures");
    let kept = ui.data_mut(|d| d.get_temp_mut_or_default::<Pictures>(store).0.get(&slot).filter(|p| p.0 == key).map(|p| p.1.clone()));
    let texture = kept.unwrap_or_else(|| {
        let t = ui.ctx().load_texture("tool_picture", scene().render(w, h, view), TextureOptions::LINEAR);
        ui.data_mut(|d| d.get_temp_mut_or_default::<Pictures>(store).0.insert(slot, (key, t.clone())));
        t
    });
    ui.painter().image(texture.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Forgets the pictures: their window closed.
pub(super) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Pictures>(egui::Id::unique("tool_pictures")));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is in front hides what is behind, from either side; glass lets it through.
    #[test]
    fn the_nearest_piece_is_the_one_seen() {
        let (red, blue) = (Color32::from_rgb(220, 30, 30), Color32::from_rgb(30, 30, 220));
        let middle = |skin: Skin, turn: f64| {
            let mut s = Scene::default();
            for (y, c, skin) in [(0.0, red, skin), (900.0, blue, Skin::Solid)] {
                s.upright((Vec2::new(0.0, y), Vec2::new(1000.0, y)), [0.0; 2], [1000.0; 2], 50.0, (c, skin));
            }
            let p = s.render(60, 60, (turn, DOWN));
            p.pixels[30 * 60 + 30]
        };
        let front = middle(Skin::Solid, 0.0);
        assert!(front.r() > 2 * front.b(), "{front:?}");
        let back = middle(Skin::Solid, 180.0);
        assert!(back.b() > 2 * back.r(), "{back:?}");
        assert!(middle(Skin::Glass, 0.0).b() > front.b());
    }
}
