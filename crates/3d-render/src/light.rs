//! The realistic style's light: the finishes ([`crate::finish`]) laid on the faces, a sun with its
//! shadows, the sky, and the ground around. Each pixel is worked out once, for the face it shows,
//! so the cost follows the size of the image and not the number of objects.

use cadcraft_doc::Handle;
use cadcraft_geom::{Vec2, Vec3};
use rayon::prelude::*;

use crate::finish::{Tile, tile};
use crate::view::{Eye, NOTHING, nearest};
use crate::{Camera, Frame, Scene, Tri};

/// Where the sun is unless said ([`Scene::set_sun`]): its azimuth, clockwise from the north, and its height, degrees. South-west in the
/// afternoon, so two sides of a building are lit unequally.
pub(crate) const AFTERNOON: (f64, f64) = (213.0, 47.0);
const SKY_LOW: [f32; 3] = [0.91, 0.93, 0.94];
const SKY_HIGH: [f32; 3] = [0.62, 0.74, 0.86];
const GROUND: [f32; 3] = [0.74, 0.73, 0.69];

/// What the sun sees: how near to it the nearest face is, over the scene.
#[derive(Clone, Debug)]
pub(crate) struct Sun {
    eye_right: Vec3,
    eye_up: Vec3,
    back: Vec3,
    target: Vec3,
    scale: f64,
    /// The side of `depth`, texels.
    side: u32,
    depth: Vec<f32>,
    /// The foot of what stands there.
    ground: Option<f64>,
}

impl Sun {
    pub(crate) fn of(scene: &Scene) -> Sun {
        let (azimuth, pitch) = scene.sun_at.unwrap_or(AFTERNOON);
        let north = 90.0 + if scene.north.is_finite() { scene.north } else { 0.0 };
        let mut cam = Camera { yaw: north - azimuth, pitch, ..Camera::default() };
        // The faces alone: a drawing's frame far away takes no part.
        let side = crate::quality::shadow_side();
        let (back, right, up) = cam.axes();
        let mut r = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for v in scene.tris.iter().flat_map(|t| t.p) {
            let (x, y) = (v.dot(right), v.dot(up));
            r = [r[0].min(x), r[1].max(x), r[2].min(y), r[3].max(y)];
        }
        if r[0] <= r[1] {
            cam.target = right * ((r[0] + r[1]) / 2.0) + up * ((r[2] + r[3]) / 2.0);
            cam.scale = f64::from(side - 4) / (r[1] - r[0]).max(r[3] - r[2]).max(1e-9);
        }
        let eye = Eye::new(&cam, side, side);
        // With no shadows, nothing stands before the sun.
        let casting: &[Tri] = if crate::quality::level() > crate::quality::LOW { &scene.tris } else { &[] };
        let (solid, _) = eye.flats([casting, &[]], true);
        let (depth, _) = nearest(&solid, side, side);
        let ground = scene.tris.iter().flat_map(|t| t.p).map(|p| p.z).fold(f64::MAX, f64::min);
        Sun {
            ground: (ground < f64::MAX).then_some(ground),
            eye_right: right,
            eye_up: up,
            back,
            target: cam.target,
            scale: cam.scale,
            side,
            depth: depth.into_iter().map(|d| d as f32).collect(),
        }
    }

    /// How much of the sun reaches point `p` of a face turned along `n`, 0 to 1.
    fn reaches(&self, p: Vec3, n: Vec3) -> f32 {
        let texel = 1.0 / self.scale;
        // Read a little off the face, so that it does not shade itself.
        let v = p + n * (1.5 * texel) - self.target;
        let half = f64::from(self.side) / 2.0;
        let (x, y) = (half + v.dot(self.eye_right) * self.scale - 0.5, half - v.dot(self.eye_up) * self.scale - 0.5);
        if !(x >= 0.0 && y >= 0.0 && x < f64::from(self.side - 1) && y < f64::from(self.side - 1)) {
            return 1.0;
        }
        let z = (v.dot(self.back) + 0.7 * texel) as f32;
        let (i, j) = (x as usize, y as usize);
        let (s, t) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let lit = |i: usize, j: usize| self.depth.get(j * self.side as usize + i).map_or(1.0, |d| if *d > z { 0.0 } else { 1.0 });
        (lit(i, j) * (1.0 - s) + lit(i + 1, j) * s) * (1.0 - t) + (lit(i, j + 1) * (1.0 - s) + lit(i + 1, j + 1) * s) * t
    }
}

impl Scene {
    /// Puts the sun at an azimuth (clockwise from the north) and a height, degrees; `None`: an afternoon that shows a building well.
    pub fn set_sun(&mut self, at: Option<(f64, f64)>) {
        if self.sun_at != at {
            self.sun_at = at;
            self.sun = std::sync::OnceLock::new();
        }
    }
}

/// What a face needs for any of its pixels.
struct Face {
    n: Vec3,
    /// Along and up the face, mm of the finish for a drawing unit.
    u: Vec3,
    v: Vec3,
    /// Where its finish starts, in the finish's mm.
    from: (f64, f64),
    tile: Option<&'static Tile>,
    rgb: [f32; 3],
    /// Light it gets from the sky, and from the sun when nothing is between.
    sky: f32,
    sun: f32,
}

impl Face {
    fn new(t: &Tri, eye: &Eye, sun: &Sun, (mm, way): (f64, Vec2)) -> Option<Face> {
        let n = eye.towards(t)?;
        // Up the face; on a level one, along the walls.
        let (u, v) = if n.z.abs() > 0.999 {
            (way.to3(0.0), way.perp().to3(0.0))
        } else {
            let along = Vec3::new(-n.y, n.x, 0.0).normalized();
            // The same way for both sides of a wall, so its courses go on round a corner of it.
            let along = if along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0) { along * -1.0 } else { along };
            let up = n.cross(along);
            (along, if up.z < 0.0 { up * -1.0 } else { up })
        };
        let c = |x: u8| f32::from(x) / 255.0;
        // What gives light is bright from every side.
        let glows = t.finish == crate::finish::of("lamp");
        let (u, v) = (u * mm, v * mm);
        Some(Face {
            n,
            u,
            v,
            from: if crate::finish::starts_on_its_face(t.finish) { (t.p[0].dot(u), t.p[0].dot(v)) } else { (0.0, 0.0) },
            tile: tile(t.finish),
            rgb: [c(t.rgb.0), c(t.rgb.1), c(t.rgb.2)],
            sky: if glows { 1.0 } else { (0.52 + 0.05 * n.z + 0.12 * n.dot(eye.back).abs()) as f32 },
            sun: if glows { 0.0 } else { (0.48 * n.dot(sun.back).max(0.0)) as f32 },
        })
    }
}

/// Lights every pixel of `f`: `ids` names the face it shows.
pub(crate) fn shade<'a>(scene: &Scene, eye: &Eye, ids: &[u32], tri: &(impl Fn(u32) -> Option<&'a Tri> + Sync), f: &mut Frame) {
    let sun = scene.sun.get_or_init(|| Sun::of(scene));
    let mm = scene.mm_per_unit;
    let w = f.width as usize;
    let depth = &f.depth;
    // The ground lies at the foot of what stands; seen from under it there is none.
    let ground = sun.ground.filter(|_| eye.back.z > 0.02);
    // How far the ground is drawn before it melts into the sky.
    let reach = f64::from(sun.side) / sun.scale * 1.6;
    f.rgba.par_chunks_mut(w * 4).zip(f.pick.par_chunks_mut(w)).enumerate().with_min_len(8).for_each(|(y, (cs, ps))| {
        let py = y as f64 + 0.5;
        let sky_at = (py / (eye.cy * 2.0)) as f32;
        let sky: [f32; 3] = std::array::from_fn(|k| SKY_HIGH[k] + (SKY_LOW[k] - SKY_HIGH[k]) * sky_at);
        // The face of the last pixel: its neighbours show the same one most of the time.
        let mut last: (u32, Option<Face>) = (NOTHING, None);
        for (x, (c, pick)) in cs.as_chunks_mut::<4>().0.iter_mut().zip(ps).enumerate() {
            let i = y * w + x;
            let (id, px) = (ids[i], x as f64 + 0.5);
            let Some(t) = (id != NOTHING).then(|| tri(id)).flatten() else {
                let rgb = ground.and_then(|z| land(eye, sun, (px, py), z, reach, sky)).unwrap_or(sky);
                c[..3].copy_from_slice(&rgb.map(byte));
                continue;
            };
            *pick = (t.handle != Handle::default()).then_some(t.handle);
            if last.0 != id {
                last = (id, Face::new(t, eye, sun, (mm, scene.way)));
            }
            let Some(face) = &last.1 else { continue };
            let z = depth[i];
            let p = eye.point(px, py, z);
            let base = match face.tile {
                Some(tile) => {
                    // Seen at a slant a pixel covers more of the face.
                    let slant = face.n.dot(eye.back).abs().max(0.15).sqrt();
                    let level = tile.level(eye.pixel(z) * mm / slant);
                    tile.smooth(p.dot(face.u) - face.from.0, p.dot(face.v) - face.from.1, level)
                }
                None => face.rgb,
            };
            let lit = if face.sun > 0.0 { face.sun * sun.reaches(p, face.n) } else { 0.0 };
            // Where one face meets another the light is a little lower: it draws the shapes with no line.
            let crease = [(x + 1 < w).then_some(i + 1), (i + w < ids.len()).then_some(i + w)].into_iter().flatten().any(|j| {
                ids[j] != id && {
                    match tri(ids[j]) {
                        None => true,
                        Some(o) if o.handle == t.handle || eye.towards(o).is_some_and(|m| m.dot(face.n) < 0.9) => {
                            eye.towards(o).is_none_or(|m| m.dot(face.n) < 0.9)
                        }
                        // Another object, turned the same way: a step if it is further.
                        Some(_) => (eye.point(px, py, depth[j]) - p).len() > 6.0 * eye.pixel(z),
                    }
                }
            });
            let dim = if crease { 0.70 } else { 1.0 };
            // The sun is a little warm, the sky a little blue.
            let k = [face.sky * 0.97 + lit, face.sky + lit * 0.97, face.sky * 1.05 + lit * 0.88];
            for ((c, b), k) in c.iter_mut().zip(base).zip(k) {
                *c = byte(b * k * dim);
            }
        }
    });
}

/// The ground at a pixel, with the shadows on it, melting into the sky far away.
fn land(eye: &Eye, sun: &Sun, (x, y): (f64, f64), z: f64, reach: f64, sky: [f32; 3]) -> Option<[f32; 3]> {
    let (o, d) = if eye.persp {
        (eye.at, eye.right * (x - eye.cx) + eye.up * (eye.cy - y) - eye.back * eye.focal)
    } else {
        (eye.point(x, y, 0.0), eye.back * -1.0)
    };
    let t = (z - o.z) / d.z;
    if !t.is_finite() || (eye.persp && t <= 0.0) {
        return None;
    }
    let p = o + d * t;
    let far = ((p - sun.target).dot(sun.eye_right).hypot((p - sun.target).dot(sun.eye_up)) / reach) as f32;
    let fade = ((far - 0.35) / 0.65).clamp(0.0, 1.0);
    let k = 0.62 + 0.46 * sun.reaches(p, Vec3::Z);
    Some(std::array::from_fn(|c| (GROUND[c] * k) * (1.0 - fade) + sky[c] * fade))
}

fn byte(x: f32) -> u8 {
    (x * 255.0).clamp(0.0, 255.0) as u8
}
