//! The realistic style as a graphics card takes it: a scene's faces, lines and tiles laid out in bytes, and the numbers of a view.
//! No GPU code here: the window draws them (`cadcraft-ui-egui`), and everything else keeps the software renderer of [`crate::view`].
//!
//! Positions are `f32` from the scene's centre, so that a drawing far from its origin stays sharp.

use std::collections::{HashMap, HashSet};

use cadcraft_doc::Handle;
use cadcraft_geom::Vec3;

use crate::view::Eye;
use crate::{Camera, Scene, finish};

/// Bytes of a face's vertex: position (3 × f32), normal (3 × f32), colour (4 × u8), where its tile is read (2 × f32),
/// then the tile's layer (-1: none), the two bytes of [`Tri::open`] and whether it glows (4 × i16).
pub const FACE_STRIDE: u64 = 44;
/// Bytes of a line's vertex: position (3 × f32) and colour (4 × u8).
pub const LINE_STRIDE: u64 = 16;
/// Side of the picture the sun takes of the scene.
pub const SHADOW_SIDE: u32 = 4096;
/// The `f32` of a view ([`Card::view`]); the last four are the selection's colour, left to the caller.
pub const VIEW_LEN: usize = 60;

/// The tile of a finish and its smaller copies, each half the one before.
pub type Levels = &'static [Vec<[u8; 3]>];

/// A scene ready for the card.
pub struct Card {
    /// The opaque faces, then the panes of glass.
    pub faces: Vec<u8>,
    /// Vertices that cast a shadow (the first), opaque ones, and all.
    pub casting: u32,
    pub opaque: u32,
    pub total: u32,
    /// The edges of the faces (to darken), then the lines of what has no face: those of a colour of their own, then those of
    /// colour 7, black on what is light and white on what is dark; two vertices a line.
    pub lines: Vec<u8>,
    pub edges: u32,
    pub inked: u32,
    pub ends: u32,
    /// The finishes used, in the order of their layers, and the side of their first level.
    pub tiles: Vec<Levels>,
    pub side: u32,
    face_owners: Vec<Handle>,
    line_owners: Vec<Handle>,
    centre: Vec3,
    radius: f64,
    /// The foot of what stands there, from the centre.
    ground: Option<f64>,
}

fn put(out: &mut Vec<u8>, v: impl IntoIterator<Item = f64>) {
    v.into_iter().for_each(|x| out.extend_from_slice(&(x as f32).to_le_bytes()));
}

impl Card {
    pub fn of(scene: &Scene) -> Card {
        let (lo, hi) = scene.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
        let centre = (lo + hi) * 0.5;
        let mm = scene.mm_per_unit;
        let mut layers: HashMap<u8, i16> = HashMap::new();
        let (mut tiles, mut side) = (Vec::new(), 1);
        let (mut faces, mut glass, mut face_owners, mut glass_owners) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut casting = 0;
        // The rooms' floors are seen but cast no shadow, as with the processor: they come after the faces.
        for (i, t) in scene.tris.iter().chain(&scene.floors).enumerate() {
            if i == scene.tris.len() {
                casting = face_owners.len() as u32 * 3;
            }
            if t.finish == finish::PLAN_MARK {
                continue;
            }
            let cross = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
            if !(cross.len() > 0.0 && cross.len().is_finite()) {
                continue;
            }
            let n = cross.normalized();
            // Up the face; on a level one, along the walls. As the processor lays them.
            let (u, v) = if n.z.abs() > 0.999 {
                (scene.way.to3(0.0), scene.way.perp().to3(0.0))
            } else {
                let along = Vec3::new(-n.y, n.x, 0.0).normalized();
                let along = if along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0) { along * -1.0 } else { along };
                let up = n.cross(along);
                (along, if up.z < 0.0 { up * -1.0 } else { up })
            };
            let tile = finish::tile(t.finish);
            let layer = tile.map_or(-1, |tile| {
                *layers.entry(t.finish).or_insert_with(|| {
                    side = finish::SIDE as u32;
                    tiles.push(tile.levels.as_slice());
                    tiles.len() as i16 - 1
                })
            });
            let per = tile.map_or((0.0, 0.0), |t| (f64::from(t.per_mm.0), f64::from(t.per_mm.1)));
            let on_face = finish::starts_on_its_face(t.finish);
            let (x, y) = (t.p[0].dot(u) * mm, t.p[0].dot(v) * mm);
            // In tiles, the whole ones before the face's first corner left out: small numbers, sharp in `f32`.
            let at = |p: Vec3| {
                let (a, b) = (p.dot(u) * mm, p.dot(v) * mm);
                if on_face { ((a - x) * per.0, (b - y) * per.1) } else { (a * per.0 - (x * per.0).floor(), b * per.1 - (y * per.1).floor()) }
            };
            let clear = t.finish == finish::GLASS_FINISH;
            let colour = [t.rgb.0, t.rgb.1, t.rgb.2, if clear { 96 } else { 255 }];
            let extra = [layer, i16::from(t.open[0]), i16::from(t.open[1]), i16::from(t.finish == finish::of("lamp"))];
            let (out, owners) = if clear { (&mut glass, &mut glass_owners) } else { (&mut faces, &mut face_owners) };
            for p in t.p {
                let (q, (a, b)) = (p - centre, at(p));
                put(out, [q.x, q.y, q.z, n.x, n.y, n.z]);
                out.extend_from_slice(&colour);
                put(out, [a, b]);
                extra.iter().for_each(|x| out.extend_from_slice(&x.to_le_bytes()));
            }
            owners.push(t.handle);
        }
        if scene.floors.is_empty() {
            casting = face_owners.len() as u32 * 3;
        }
        let opaque = face_owners.len() as u32 * 3;
        faces.append(&mut glass);
        face_owners.append(&mut glass_owners);

        let marks: HashSet<Handle> = scene.tris.iter().filter(|t| t.finish == finish::PLAN_MARK).map(|t| t.handle).collect();
        let faced: HashSet<Handle> = scene.tris.iter().map(|t| t.handle).collect();
        let floors: HashSet<Handle> = scene.floors.iter().map(|t| t.handle).collect();
        let (mut lines, mut line_owners) = (Vec::new(), Vec::new());
        let mut line = |a: Vec3, b: Vec3, rgb: [u8; 4], handle: Handle| {
            for p in [a, b] {
                let q = p - centre;
                put(&mut lines, [q.x, q.y, q.z]);
                lines.extend_from_slice(&rgb);
            }
            line_owners.push(handle);
        };
        let mut edges = 0;
        for s in scene.segs.iter().filter(|s| faced.contains(&s.handle) && !marks.contains(&s.handle)) {
            line(s.a, s.b, [0, 0, 0, 255], s.handle);
            edges += 2;
        }
        // A room's name is not written on its floor.
        let named = || scene.loose().iter().filter(|s| !(s.aci7 && floors.contains(&s.handle)));
        let mut inked = edges;
        for s in named().filter(|s| !s.aci7) {
            line(s.a, s.b, [s.rgb.0, s.rgb.1, s.rgb.2, 255], s.handle);
            inked += 2;
        }
        for s in named().filter(|s| s.aci7) {
            line(s.a, s.b, [0, 0, 0, 255], s.handle);
        }
        let ground = scene.tris.iter().flat_map(|t| t.p).map(|p| p.z).fold(f64::MAX, f64::min);
        Card {
            casting,
            opaque,
            total: face_owners.len() as u32 * 3,
            faces,
            edges,
            inked,
            ends: line_owners.len() as u32 * 2,
            lines,
            tiles,
            side,
            face_owners,
            line_owners,
            centre,
            radius: ((hi - lo).len() / 2.0).max(1e-9),
            ground: (ground < f64::MAX).then_some(ground - centre.z),
        }
    }

    /// The vertices of the faces and of the lines of the objects `chosen`: what to paint over in the selection colour.
    pub fn chosen(&self, chosen: &[Handle]) -> (Vec<u32>, Vec<u32>) {
        let chosen: HashSet<Handle> = chosen.iter().copied().collect();
        let of = |owners: &[Handle], n: u32| {
            owners.iter().enumerate().filter(|(_, h)| chosen.contains(h)).flat_map(|(i, _)| (0..n).map(move |k| i as u32 * n + k)).collect()
        };
        (of(&self.face_owners, 3), of(&self.line_owners, 2))
    }

    /// The numbers of the view from `cam` on `width` × `height` pixels, as the shader reads them: the camera's matrix (depth 1 near,
    /// 0 far), the sun's (depth 0 near), then `back`, the sun's direction and how far off a face its shadow is read, the ground
    /// (height, reach, shown), the centre and mm per unit, the eye and how lines come towards it, and the selection's colour.
    pub fn view(&self, scene: &Scene, cam: &Camera, width: u32, height: u32) -> [f32; VIEW_LEN] {
        let eye = Eye::new(cam, width.max(1), height.max(1));
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        // A row of a matrix: what multiplies the position (from the centre), and what is added.
        let row = |v: Vec3, k: f64, from: Vec3, add: f64| (v * k, -(from - self.centre).dot(v) * k + add);
        let none = (Vec3::ZERO, 0.0);
        let cam_rows = if eye.persp {
            let near = self.radius.max(1.0) * 1e-3;
            [
                row(eye.right, 2.0 * eye.focal / w, eye.at, 0.0),
                row(eye.up, 2.0 * eye.focal / h, eye.at, 0.0),
                (Vec3::ZERO, near),
                row(eye.back, -1.0, eye.at, 0.0),
            ]
        } else {
            let deep = 2.0 * (self.radius + (cam.target - self.centre).len());
            [
                row(eye.right, 2.0 * cam.scale / w, cam.target, 0.0),
                row(eye.up, 2.0 * cam.scale / h, cam.target, 0.0),
                row(eye.back, 0.5 / deep, cam.target, 0.5),
                (none.0, 1.0),
            ]
        };

        let (azimuth, pitch) = scene.sun_at.unwrap_or(crate::light::AFTERNOON);
        let north = 90.0 + if scene.north.is_finite() { scene.north } else { 0.0 };
        let (back, right, up) = Camera { yaw: north - azimuth, pitch, ..Camera::default() }.axes();
        // The faces alone: a drawing's frame far away takes no part.
        let mut r = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for p in scene.tris.iter().flat_map(|t| t.p) {
            let v = p - self.centre;
            let (x, y) = (v.dot(right), v.dot(up));
            r = [r[0].min(x), r[1].max(x), r[2].min(y), r[3].max(y)];
        }
        if r[0] > r[1] {
            r = [-self.radius, self.radius, -self.radius, self.radius];
        }
        let target = self.centre + right * ((r[0] + r[1]) / 2.0) + up * ((r[2] + r[3]) / 2.0);
        let half = ((r[1] - r[0]).max(r[3] - r[2]) / 2.0).max(1e-9) * f64::from(SHADOW_SIDE) / f64::from(SHADOW_SIDE - 4);
        let deep = 2.0 * self.radius;
        let sun_rows = [row(right, 1.0 / half, target, 0.0), row(up, 1.0 / half, target, 0.0), row(back, -0.5 / deep, target, 0.5), (none.0, 1.0)];

        let mut out = [0.0; VIEW_LEN];
        let mut at = 0;
        let mut take = |v: [f64; 4]| {
            v.iter().for_each(|x| {
                if let Some(slot) = out.get_mut(at) {
                    *slot = *x as f32;
                }
                at += 1;
            });
        };
        // Column by column, as the shader stores a matrix.
        for rows in [cam_rows, sun_rows] {
            for c in 0..4 {
                take(rows.map(|(v, k)| [v.x, v.y, v.z, k][c]));
            }
        }
        take([eye.back.x, eye.back.y, eye.back.z, if eye.persp { 1.0 } else { 0.0 }]);
        take([back.x, back.y, back.z, 3.0 * half / f64::from(SHADOW_SIDE)]);
        let shown = self.ground.is_some() && eye.back.z > 0.02;
        take([self.ground.unwrap_or(0.0), half * 2.0 * 1.6, if shown { 1.0 } else { 0.0 }, 0.0]);
        take([self.centre.x, self.centre.y, self.centre.z, scene.mm_per_unit]);
        let from = eye.at - self.centre;
        take([from.x, from.y, from.z, 4.0 / eye.focal]);
        let nudge = eye.back * (2.0 / cam.scale);
        take([nudge.x, nudge.y, nudge.z, 0.0]);
        out
    }

    /// Where the matrix of [`Card::view`] puts point `p`: across and down in pixels, and its depth.
    #[cfg(test)]
    pub(crate) fn seen(&self, view: &[f32; VIEW_LEN], p: Vec3, width: u32, height: u32) -> (f64, f64, f64) {
        let q = p - self.centre;
        let v = [q.x, q.y, q.z, 1.0];
        let clip: [f64; 4] = std::array::from_fn(|r| (0..4).map(|c| f64::from(view[c * 4 + r]) * v[c]).sum());
        let (x, y) = (clip[0] / clip[3], clip[1] / clip[3]);
        ((x + 1.0) / 2.0 * f64::from(width), (1.0 - y) / 2.0 * f64::from(height), clip[2] / clip[3])
    }
}

/// The corners of `t` as a test names them.
#[cfg(test)]
pub(crate) fn middle(t: &crate::Tri) -> Vec3 {
    (t.p[0] + t.p[1] + t.p[2]) * (1.0 / 3.0)
}
