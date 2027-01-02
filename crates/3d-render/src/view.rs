//! An orbiting camera with a parallel projection, and a software renderer: flat-shaded
//! triangles and one-pixel segments with a depth buffer, plus which object each pixel shows
//! (for picking). Works the same with no GPU (CLI, MCP, tests) and in the window.
//!
//! The image is filled in bands, on every core there is (one on the web).
//!
//! shortcut: the CPU draws every frame; past a million triangles orbiting gets slow. A GPU path
//! (wgpu, WebGL2-compatible) can take the same scene when that matters.

use cadcraft_color::Rgb;
use cadcraft_doc::Handle;
use cadcraft_geom::Vec3;

use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

use crate::{Scene, Seg, Tri};

/// Largest image side, pixels.
pub const MAX_SIDE: u32 = 8192;
/// Steepest look up or down, degrees: straight down has no "up" on screen.
const MAX_PITCH: f64 = 89.9;

/// Looks at `target` from the direction `yaw` (degrees from +X, counter-clockwise seen from
/// above) and `pitch` (degrees above the XY plane), `scale` pixels per drawing unit at the
/// target. `fov`: 0 for a parallel view, else the angle the image's height spans (degrees), the
/// eye as far from the target as that scale needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    pub scale: f64,
    pub fov: f64,
}

/// The angle a perspective view spans, degrees: about a 35 mm lens's.
pub const PERSPECTIVE_FOV: f64 = 50.0;

impl Default for Camera {
    /// The south-east isometric view: from +X, −Y, +Z.
    fn default() -> Self {
        Camera { target: Vec3::new(0.0, 0.0, 0.0), yaw: -45.0, pitch: 35.264, scale: 1.0, fov: 0.0 }
    }
}

impl Camera {
    /// From the eye towards the target, then the screen's right and up.
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let (y, p) = (self.yaw.to_radians(), self.pitch.clamp(-MAX_PITCH, MAX_PITCH).to_radians());
        let back = Vec3::new(p.cos() * y.cos(), p.cos() * y.sin(), p.sin());
        let right = Vec3::new(-y.sin(), y.cos(), 0.0);
        let up = back.cross(right);
        (back, right, up)
    }

    /// The camera at this yaw and pitch that shows `scene` whole in `width` × `height`.
    pub fn fit(scene: &Scene, yaw: f64, pitch: f64, width: u32, height: u32) -> Camera {
        let mut c = Camera { yaw, pitch, ..Camera::default() };
        let Some((lo, hi)) = scene.bounds() else { return c };
        c.target = (lo + hi) * 0.5;
        let (_, right, up) = c.axes();
        // Every point on screen: centre on what they span (a box's corners would leave room for
        // its empty corners, beside an L-shaped wall).
        let (mut r0, mut r1, mut u0, mut u1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in scene.tris.iter().flat_map(|t| t.p).chain(scene.segs.iter().flat_map(|s| [s.a, s.b])) {
            let v = p - c.target;
            (r0, r1, u0, u1) = (r0.min(v.dot(right)), r1.max(v.dot(right)), u0.min(v.dot(up)), u1.max(v.dot(up)));
        }
        c.target = c.target + right * ((r0 + r1) / 2.0) + up * ((u0 + u1) / 2.0);
        let (w, h) = (r1 - r0, u1 - u0);
        let s = (f64::from(width) / w.max(1e-9)).min(f64::from(height) / h.max(1e-9)) * 0.9;
        c.scale = if s.is_finite() && s > 0.0 { s } else { 1.0 };
        c
    }

    /// Turn by `dyaw` and `dpitch` degrees about the target.
    pub fn orbit(&mut self, dyaw: f64, dpitch: f64) {
        self.yaw = (self.yaw + dyaw).rem_euclid(360.0);
        self.pitch = (self.pitch + dpitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Move the target by `dx`, `dy` pixels on screen.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let (_, right, up) = self.axes();
        self.target = self.target - right * (dx / self.scale) + up * (dy / self.scale);
    }

    /// The line through pixel (`x`, `y`) of a `width` × `height` image: a point on it and its
    /// direction, away from the eye.
    pub fn ray(&self, x: f64, y: f64, width: u32, height: u32) -> (Vec3, Vec3) {
        let (back, right, up) = self.axes();
        let (dx, dy) = (x - f64::from(width) / 2.0, f64::from(height) / 2.0 - y);
        if self.fov > 0.0 && self.fov < 170.0 {
            let focal = f64::from(height) / 2.0 / (self.fov.to_radians() / 2.0).tan();
            let eye = self.target + back * (focal / self.scale);
            (eye, (right * dx + up * dy - back * focal).normalized())
        } else {
            (self.target + right * (dx / self.scale) + up * (dy / self.scale), back * -1.0)
        }
    }

    /// Where point `p` shows in a `width` × `height` image (`None`: behind the eye).
    pub fn project(&self, p: Vec3, width: u32, height: u32) -> Option<(f64, f64)> {
        let (back, right, up) = self.axes();
        let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        if self.fov > 0.0 && self.fov < 170.0 {
            let focal = cy / (self.fov.to_radians() / 2.0).tan();
            let v = p - (self.target + back * (focal / self.scale));
            let depth = -v.dot(back);
            (depth > 1e-9).then(|| (cx + v.dot(right) * focal / depth, cy - v.dot(up) * focal / depth))
        } else {
            let v = p - self.target;
            Some((cx + v.dot(right) * self.scale, cy - v.dot(up) * self.scale))
        }
    }

    /// How near point `p` is, as [`Frame::depth`] says it, in an image `height` pixels high.
    pub fn depth(&self, p: Vec3, height: u32) -> f64 {
        let (back, ..) = self.axes();
        if self.fov > 0.0 && self.fov < 170.0 {
            let focal = f64::from(height) / 2.0 / (self.fov.to_radians() / 2.0).tan();
            1.0 / -(p - (self.target + back * (focal / self.scale))).dot(back)
        } else {
            (p - self.target).dot(back)
        }
    }

    /// Where pixel (`x`, `y`) meets the plane through `o` square to `n`, if it looks towards it.
    pub fn on_plane_through(&self, x: f64, y: f64, width: u32, height: u32, o: Vec3, n: Vec3) -> Option<Vec3> {
        let (e, d) = self.ray(x, y, width, height);
        let t = (o - e).dot(n) / d.dot(n);
        (t.is_finite() && (t > 0.0 || self.fov <= 0.0)).then(|| e + d * t)
    }

    /// Where pixel (`x`, `y`) meets the plane at height `z`, if it looks towards it.
    pub fn on_plane(&self, x: f64, y: f64, width: u32, height: u32, z: f64) -> Option<Vec3> {
        let (o, d) = self.ray(x, y, width, height);
        let t = (z - o.z) / d.z;
        // Parallel: the line runs both ways; perspective: only in front of the eye.
        let ok = t.is_finite() && (t > 0.0 || self.fov <= 0.0);
        ok.then(|| o + d * t)
    }

    /// Zoom by `factor` (above 1: closer).
    pub fn zoom(&mut self, factor: f64) {
        if factor.is_finite() && factor > 0.0 {
            self.scale = (self.scale * factor).clamp(1e-12, 1e12);
        }
    }
}

/// A rendered image: RGBA pixels, row by row from the top, and the object at each pixel.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub pick: Vec<Option<Handle>>,
    /// How near each pixel's nearest item is: larger is nearer (perspective: 1 / distance).
    pub depth: Vec<f64>,
}

impl Frame {
    /// The object shown at pixel (`x`, `y`), if any.
    pub fn picked(&self, x: u32, y: u32) -> Option<Handle> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pick.get(y as usize * self.width as usize + x as usize).copied().flatten()
    }
}

/// Draw `scene` seen by `cam` on `background`, `width` × `height` pixels (1 to [`MAX_SIDE`]).
/// How faces and edges are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Shaded faces and their edges.
    #[default]
    ShadedEdges,
    /// Shaded faces; the edges of objects that have faces are left out.
    Shaded,
    /// Faces in the background colour, hiding what is behind them, and edges.
    Hidden,
    /// What things are made of ([`crate::finish`]), in the sun, with their shadows; no edges.
    Realistic,
    /// Edges only, nothing hidden; an object with no edge of its own (a sphere) shows its outline.
    Wireframe,
}

impl Style {
    pub const ALL: [Style; 5] = [Style::Realistic, Style::ShadedEdges, Style::Shaded, Style::Hidden, Style::Wireframe];

    pub fn name(self) -> &'static str {
        match self {
            Style::Realistic => "Realistic",
            Style::ShadedEdges => "Shaded with edges",
            Style::Shaded => "Shaded",
            Style::Hidden => "Hidden Lines",
            Style::Wireframe => "Wireframe",
        }
    }
}

/// [`render_styled`] shaded with edges.
pub fn render(scene: &Scene, cam: &Camera, width: u32, height: u32, background: Rgb) -> Frame {
    render_styled(scene, cam, width, height, background, Style::ShadedEdges)
}

pub fn render_styled(scene: &Scene, cam: &Camera, width: u32, height: u32, background: Rgb, style: Style) -> Frame {
    let (w, h) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    let eye = Eye::new(cam, w, h);
    let real = style == Style::Realistic;
    // The rooms' floors are only there for the realistic style.
    let none: &[Tri] = &[];
    let faces = [if style == Style::Wireframe { none } else { &scene.tris }, if real { &scene.floors } else { none }];
    let (solid, glass) = eye.flats(faces, real);
    let tri = |id: u32| faces[0].get(id as usize).or_else(|| faces[1].get((id as usize).checked_sub(faces[0].len())?));
    // Gratings and meshes are laid after the rest, pixel by pixel where they have matter.
    let (open, solid): (Vec<Flat>, Vec<Flat>) = solid.into_iter().partition(|f| tri(f.id).is_some_and(|t| t.open[0] != 0));
    let (mut depth, mut ids) = nearest(&solid, w, h);
    eye.pierce(&open, &tri, scene.mm_per_unit, w, (&mut depth, &mut ids));
    let mut f = Frame { width: w, height: h, rgba: vec![255; w as usize * h as usize * 4], pick: vec![None; depth.len()], depth };
    if real {
        crate::light::shade(scene, &eye, &ids, &tri, &mut f);
        f.glaze(&glass, &tri);
    } else {
        let lamp = (eye.back + eye.up * 0.8 - eye.right * 0.5).normalized();
        let bg = [background.0, background.1, background.2];
        let px: Vec<[u8; 3]> = faces[0]
            .par_iter()
            .with_min_len(4096)
            .map(|t| {
                if style == Style::Hidden {
                    return bg;
                }
                // The face turned towards the eye, lit from above the viewer's left shoulder: faces of
                // the three directions of an isometric view each get their own shade.
                let light = 0.3 + 0.7 * eye.towards(t).map_or(0.0, |n| n.dot(lamp)).max(0.0);
                [t.rgb.0, t.rgb.1, t.rgb.2].map(|c| (f64::from(c) * light).round().clamp(0.0, 255.0) as u8)
            })
            .collect();
        let row = w as usize;
        f.rgba.par_chunks_mut(row * 4).zip(f.pick.par_chunks_mut(row)).zip(ids.par_chunks(row)).with_min_len(16).for_each(|((cs, ps), is)| {
            for ((c, p), id) in cs.as_chunks_mut::<4>().0.iter_mut().zip(ps).zip(is) {
                c[..3].copy_from_slice(px.get(*id as usize).unwrap_or(&bg));
                *p = faces[0].get(*id as usize).map(|t| t.handle);
            }
        });
    }
    // A room's name is not written on its floor; nor in pieces on what lies there.
    let named: Vec<Seg> = if real {
        let floors: HashSet<Handle> = scene.floors.iter().map(|t| t.handle).collect();
        scene.loose().iter().filter(|s| !(s.aci7 && floors.contains(&s.handle))).copied().collect()
    } else {
        Vec::new()
    };
    let segs: &[Seg] = match style {
        Style::Realistic => &named,
        Style::Shaded => scene.loose(),
        _ => &scene.segs,
    };
    // Without their outlines, faces with no edge of their own would not show where they are not shaded.
    let wires: Vec<Seg> = if matches!(style, Style::Hidden | Style::Wireframe) { silhouettes(scene, eye.back) } else { Vec::new() };
    let dark = background.0 as u32 + background.1 as u32 + background.2 as u32 <= 384;
    let ink = if dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) };
    f.lines(&eye, [segs, &wires], (!real).then_some(ink));
    f
}

/// No face at a pixel.
pub(crate) const NOTHING: u32 = u32::MAX;

/// A camera and an image size, ready to put points on the image.
pub(crate) struct Eye {
    pub back: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    target: Vec3,
    scale: f64,
    /// Perspective: `focal` pixels from the eye to the image, the eye `focal / scale` from the
    /// target; depth is 1/distance, which is linear on screen. Parallel: depth along `back`.
    pub persp: bool,
    pub focal: f64,
    pub at: Vec3,
    near: f64,
    pub cx: f64,
    pub cy: f64,
}

/// A triangle on the image (across, down, depth), and its number.
pub(crate) struct Flat {
    p: [(f64, f64, f64); 3],
    id: u32,
}

impl Eye {
    pub(crate) fn new(cam: &Camera, w: u32, h: u32) -> Eye {
        let (back, right, up) = cam.axes();
        let focal = f64::from(h) / 2.0 / (cam.fov.to_radians() / 2.0).tan();
        let away = focal / cam.scale;
        let persp = cam.fov > 0.0 && cam.fov < 170.0;
        Eye {
            back,
            right,
            up,
            target: cam.target,
            scale: cam.scale,
            persp,
            focal,
            at: cam.target + back * if persp { away } else { 0.0 },
            near: away * 1e-3,
            cx: f64::from(w) / 2.0,
            cy: f64::from(h) / 2.0,
        }
    }

    /// A point in the camera's frame: across, up, and how far in front of the eye (parallel: along `back`).
    fn frame(&self, p: Vec3) -> Vec3 {
        let v = p - self.at;
        let z = v.dot(self.back);
        Vec3::new(v.dot(self.right), v.dot(self.up), if self.persp { -z } else { z })
    }

    fn screen(&self, q: Vec3) -> (f64, f64, f64) {
        if self.persp {
            (self.cx + q.x * self.focal / q.z, self.cy - q.y * self.focal / q.z, 1.0 / q.z)
        } else {
            (self.cx + q.x * self.scale, self.cy - q.y * self.scale, q.z)
        }
    }

    /// The point shown at pixel position (`x`, `y`) with this depth.
    pub(crate) fn point(&self, x: f64, y: f64, depth: f64) -> Vec3 {
        let (dx, dy) = (x - self.cx, self.cy - y);
        if self.persp {
            self.at + (self.right * dx + self.up * dy - self.back * self.focal) * (1.0 / (depth * self.focal))
        } else {
            self.target + self.right * (dx / self.scale) + self.up * (dy / self.scale) + self.back * depth
        }
    }

    /// How much of the drawing a pixel covers at this depth, drawing units.
    pub(crate) fn pixel(&self, depth: f64) -> f64 {
        if self.persp { 1.0 / (depth * self.focal) } else { 1.0 / self.scale }
    }

    /// What of a polygon (camera frame) lies in front of the near plane.
    fn in_front(&self, poly: &[Vec3]) -> Vec<Vec3> {
        let mut out = Vec::with_capacity(poly.len() + 1);
        for (k, &a) in poly.iter().enumerate() {
            let b = poly[(k + 1) % poly.len()];
            if a.z >= self.near {
                out.push(a);
            }
            if (a.z < self.near) != (b.z < self.near) {
                out.push(a + (b - a) * ((self.near - a.z) / (b.z - a.z)));
            }
        }
        out
    }

    /// The normal of a face on the side the eye is, `None` for a face with no area.
    pub(crate) fn towards(&self, t: &Tri) -> Option<Vec3> {
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let len = n.len();
        let side = if self.persp { n.dot(self.at - t.p[0]) } else { n.dot(self.back) };
        (len > 0.0 && len.is_finite()).then(|| n * (if side < 0.0 { -1.0 } else { 1.0 } / len))
    }

    /// The faces on the image, and apart (`split`) those of glass. A face's number counts through both lists.
    pub(crate) fn flats(&self, faces: [&[Tri]; 2], split: bool) -> (Vec<Flat>, Vec<Flat>) {
        let (w, h) = (self.cx * 2.0, self.cy * 2.0);
        let one = |(id, t): (usize, &Tri)| -> [Option<Flat>; 2] {
            let id = id as u32;
            let q = t.p.map(|p| self.frame(p));
            let flat = |p: [Vec3; 3]| {
                let p = p.map(|q| self.screen(q));
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
                let off = |f: &dyn Fn(&(f64, f64, f64)) -> bool| p.iter().all(f);
                let out = off(&|q| q.0 < 0.0) || off(&|q| q.0 > w) || off(&|q| q.1 < 0.0) || off(&|q| q.1 > h);
                // Too small to have the middle of a pixel in it: it would fill none.
                let missed = |v: [f64; 3]| {
                    let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
                    (lo - 0.5).ceil() > (hi - 0.5).floor()
                };
                let none = missed(p.map(|q| q.0)) || missed(p.map(|q| q.1));
                (area.abs() >= 1e-12 && area.is_finite() && !out && !none).then_some(Flat { p, id })
            };
            if !self.persp || q.iter().all(|p| p.z >= self.near) {
                return [flat(q), None];
            }
            let r = self.in_front(&q);
            [r.get(..3).and_then(|r| flat([r[0], r[1], r[2]])), r.get(..4).and_then(|r| flat([r[0], r[2], r[3]]))]
        };
        let clear = |f: &Flat| split && faces[0].get(f.id as usize).is_some_and(|t| t.finish == crate::finish::GLASS_FINISH);
        // The realistic style shows things, not the plan's marks on them.
        let shown = |(_, t): &(usize, &Tri)| !(split && t.finish == crate::finish::PLAN_MARK);
        let all = faces[0].par_iter().chain(faces[1].par_iter()).enumerate().with_min_len(4096).filter(shown);
        all.flat_map_iter(|x| one(x).into_iter().flatten()).partition(|f| !clear(f))
    }
}

impl Eye {
    fn pierce<'a>(&self, open: &[Flat], tri: &(impl Fn(u32) -> Option<&'a Tri> + Sync), mm: f64, w: u32, (depth, ids): (&mut [f64], &mut [u32])) {
        if open.is_empty() {
            return;
        }
        let h = (depth.len() / w.max(1) as usize) as u32;
        let size = band(w, h);
        depth.par_chunks_mut(size).zip(ids.par_chunks_mut(size)).enumerate().for_each(|(k, (ds, is))| {
            let (first, end) = rows(k, size, ds.len(), w);
            cover(open, w, (first, end), |id, i0, i1, mut z, dz| {
                let (Some(ds), Some(is), Some(t)) = (ds.get_mut(i0..i1), is.get_mut(i0..i1), tri(id)) else { return };
                let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalized();
                for (j, (d, i)) in ds.iter_mut().zip(is).enumerate() {
                    if z >= *d {
                        let at = i0 + j;
                        let (x, y) = (at % w as usize, first as usize + at / w as usize);
                        let p = self.point(x as f64 + 0.5, y as f64 + 0.5, z) * mm;
                        if crate::metalwork::covers(t.open, p, n, self.pixel(z) * mm, (x, y)) {
                            (*d, *i) = (z, id);
                        }
                    }
                    z += dz;
                }
            });
        });
    }
}

/// How many bands the image is cut into: each is filled on its own, by whichever core is free.
fn band(w: u32, h: u32) -> usize {
    (h as usize).div_ceil(rayon::current_num_threads() * 2).max(8) * w as usize
}

/// Walks the pixels of rows `y0` to `y1` that `flats` cover: `row` gets a face's number, where its
/// stretch of a row starts and ends (counted from the start of row `y0`), the depth there and its step.
fn cover(flats: &[Flat], w: u32, (y0, y1): (i64, i64), mut row: impl FnMut(u32, usize, usize, f64, f64)) {
    let (top, end) = (y0 as f64, y1 as f64);
    for Flat { p: [a, b, c], id } in flats {
        let (lo, hi) = (a.1.min(b.1).min(c.1), a.1.max(b.1).max(c.1));
        if hi < top || lo > end {
            continue;
        }
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        let x0 = a.0.min(b.0).min(c.0).floor().max(0.0);
        let x1 = a.0.max(b.0).max(c.0).ceil().min(f64::from(w) - 1.0);
        let (from, to) = (lo.floor().max(top) as i64, hi.ceil().min(end - 1.0) as i64);
        // Each barycentric weight is linear along a row (k + m·px): the row's span is where all
        // three are ≥ 0, and the depth is linear along it, so a pixel costs one add and a test.
        let (m0, m1) = ((b.1 - c.1) / area, (c.1 - a.1) / area);
        let m2 = -(m0 + m1);
        let dz = m0 * a.2 + m1 * b.2 + m2 * c.2;
        for y in from..=to {
            let py = y as f64 + 0.5;
            let k0 = (b.0 * (c.1 - py) - (b.1 - py) * c.0) / area;
            let k1 = (c.0 * (a.1 - py) - (c.1 - py) * a.0) / area;
            let k2 = 1.0 - k0 - k1;
            let (mut lo, mut hi) = (x0 + 0.5, x1 + 0.5);
            for (k, m) in [(k0, m0), (k1, m1), (k2, m2)] {
                if m > 0.0 {
                    lo = lo.max(-k / m);
                } else if m < 0.0 {
                    hi = hi.min(-k / m);
                } else if k < 0.0 {
                    hi = f64::NEG_INFINITY;
                }
            }
            if lo > hi {
                continue;
            }
            let xa = ((lo - 0.5).ceil() as i64).max(0);
            let xb = ((hi - 0.5).floor() as i64).min(i64::from(w) - 1);
            if xa > xb {
                continue;
            }
            let start = (y - y0) as usize * w as usize;
            row(*id, start + xa as usize, start + xb as usize + 1, k0 * a.2 + k1 * b.2 + k2 * c.2 + dz * (xa as f64 + 0.5), dz);
        }
    }
}

/// The nearest face at each pixel and its depth ([`NOTHING`] and −∞ where there is none).
pub(crate) fn nearest(flats: &[Flat], w: u32, h: u32) -> (Vec<f64>, Vec<u32>) {
    let n = w as usize * h as usize;
    let (mut depth, mut ids) = (vec![f64::NEG_INFINITY; n], vec![NOTHING; n]);
    let size = band(w, h);
    depth.par_chunks_mut(size).zip(ids.par_chunks_mut(size)).enumerate().for_each(|(k, (ds, is))| {
        cover(flats, w, rows(k, size, ds.len(), w), |id, i0, i1, mut z, dz| {
            let (Some(ds), Some(is)) = (ds.get_mut(i0..i1), is.get_mut(i0..i1)) else { return };
            for (d, i) in ds.iter_mut().zip(is) {
                if z >= *d {
                    (*d, *i) = (z, id);
                }
                z += dz;
            }
        });
    });
    (depth, ids)
}

/// The rows of band `k`: the first, and the one after the last.
fn rows(k: usize, size: usize, len: usize, w: u32) -> (i64, i64) {
    let first = (k * size / w as usize) as i64;
    (first, first + (len / w as usize) as i64)
}

impl Frame {
    /// Lays the panes of glass over what is behind them.
    fn glaze<'a>(&mut self, glass: &[Flat], tri: &(impl Fn(u32) -> Option<&'a Tri> + Sync)) {
        if glass.is_empty() {
            return;
        }
        let (w, size) = (self.width, band(self.width, self.height));
        let bands = self.rgba.par_chunks_mut(size * 4).zip(self.pick.par_chunks_mut(size)).zip(self.depth.par_chunks_mut(size));
        bands.enumerate().for_each(|(k, ((cs, ps), ds))| {
            cover(glass, w, rows(k, size, ds.len(), w), |id, i0, i1, mut z, dz| {
                let (Some(ds), Some(cs), Some(ps), Some(t)) = (ds.get_mut(i0..i1), cs.get_mut(i0 * 4..i1 * 4), ps.get_mut(i0..i1), tri(id)) else {
                    return;
                };
                for ((d, c), p) in ds.iter_mut().zip(cs.as_chunks_mut::<4>().0).zip(ps) {
                    if z >= *d {
                        *d = z;
                        *p = Some(t.handle);
                        for (c, g) in c.iter_mut().zip([t.rgb.0, t.rgb.1, t.rgb.2]) {
                            *c = ((u16::from(*c) * 5 + u16::from(g) * 3) / 8) as u8;
                        }
                    }
                    z += dz;
                }
            });
        });
    }

    /// Draws the segments; colour 7 in `ink`.
    fn lines(&mut self, eye: &Eye, segs: [&[Seg]; 2], ink: Option<Rgb>) {
        // Segments win against the faces they lie on: drawn a little nearer than they are.
        let bias = if eye.persp { 4.0 / eye.focal } else { 2.0 / eye.scale };
        let nearer = |z: f64| if eye.persp { z * (1.0 + bias) } else { z + bias };
        let (wf, hf) = (f64::from(self.width), f64::from(self.height));
        // Each on the image: its ends, how many steps, its colour.
        type Stroke = ((f64, f64, f64), (f64, f64, f64), f64, Option<Rgb>, Handle);
        let stroke = |s: &Seg| -> Option<Stroke> {
            let (mut qa, mut qb) = (eye.frame(s.a), eye.frame(s.b));
            if eye.persp && (qa.z < eye.near || qb.z < eye.near) {
                let ends = eye.in_front(&[qa, qb]);
                (qa, qb) = (*ends.first()?, *ends.get(1)?);
            }
            let (a, b) = (eye.screen(qa), eye.screen(qb));
            let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().min(4.0 * f64::from(MAX_SIDE));
            let out = a.0.max(b.0) < 0.0 || a.0.min(b.0) > wf || a.1.max(b.1) < 0.0 || a.1.min(b.1) > hf;
            (steps.is_finite() && !out).then(|| (a, b, steps.max(1.0), if s.aci7 { ink } else { Some(s.rgb) }, s.handle))
        };
        let (w, size) = (self.width, band(self.width, self.height));
        // Cut in pieces, for each its strokes and the ones every band may show, in their order: a band does not go through all of them.
        let tall = (size / (w as usize).max(1)).max(1) as f64;
        let count = (self.height as usize).div_ceil(tall as usize);
        let piece = |segs: &[Seg]| {
            let (mut strokes, mut by) = (Vec::with_capacity(segs.len()), vec![Vec::new(); count]);
            for s in segs.iter().filter_map(stroke) {
                let (from, to) = ((s.0.1.min(s.1.1).max(0.0) / tall) as usize, (s.0.1.max(s.1.1).max(0.0) / tall) as usize);
                for band in by.iter_mut().take(to.saturating_add(1)).skip(from) {
                    band.push(strokes.len() as u32);
                }
                strokes.push(s);
            }
            (strokes, by)
        };
        let pieces: Vec<(Vec<Stroke>, Vec<Vec<u32>>)> = segs[0].par_chunks(8192).chain(segs[1].par_chunks(8192)).map(piece).collect();
        let bands = self.rgba.par_chunks_mut(size * 4).zip(self.pick.par_chunks_mut(size)).zip(self.depth.par_chunks_mut(size));
        bands.enumerate().for_each(|(k, ((cs, ps), ds))| {
            let (y0, y1) = rows(k, size, ds.len(), w);
            let (top, end) = (y0 as f64, y1 as f64);
            let mine = pieces.iter().flat_map(|(strokes, by)| by.get(k).into_iter().flatten().filter_map(|i| strokes.get(*i as usize)));
            for &(a, b, steps, rgb, handle) in mine {
                if a.1.max(b.1) < top || a.1.min(b.1) >= end {
                    continue;
                }
                // The steps that can fall in this band.
                let dy = b.1 - a.1;
                let (mut from, mut to) = (0.0, steps);
                if dy.abs() > 1e-9 {
                    let (t0, t1) = ((top - a.1) / dy * steps, (end - a.1) / dy * steps);
                    (from, to) = (t0.min(t1).floor().clamp(0.0, steps), t0.max(t1).ceil().clamp(0.0, steps));
                }
                for k in from as i64..=to as i64 {
                    let t = k as f64 / steps;
                    let (x, y) = ((a.0 + (b.0 - a.0) * t).floor(), (a.1 + dy * t).floor());
                    if x < 0.0 || x >= wf || y < top || y >= end {
                        continue;
                    }
                    let (i, z) = ((y - top) as usize * w as usize + x as usize, nearer(a.2 + (b.2 - a.2) * t));
                    let (Some(d), Some(c), Some(p)) = (ds.get_mut(i), cs.get_mut(i * 4..i * 4 + 3), ps.get_mut(i)) else { continue };
                    if z >= *d {
                        *d = z;
                        // Without an ink: black on what is light, white on what is dark; where the object already has its line, that.
                        let light = || c.iter().map(|v| u32::from(*v)).sum::<u32>() > 330;
                        match rgb {
                            Some(r) => c.copy_from_slice(&[r.0, r.1, r.2]),
                            None if *p == Some(handle) => {}
                            None => c.fill(if light() { 0 } else { 255 }),
                        }
                        *p = Some(handle);
                    }
                }
            }
        });
    }
}

/// The parts of the scene's edges seen from `cam` (parallel projection) with hidden lines left
/// out, as a drawing of `width` pixels across would show them: each visible piece with the edge
/// it is part of.
pub fn visible_segments(scene: &Scene, cam: &Camera, width: u32, height: u32) -> Vec<(Vec3, Vec3, Seg)> {
    let cam = Camera { fov: 0.0, ..*cam };
    let f = render_styled(scene, &cam, width, height, Rgb(0, 0, 0), Style::Hidden);
    let (back, right, up) = cam.axes();
    let (cx, cy) = (f64::from(f.width) / 2.0, f64::from(f.height) / 2.0);
    let at = |p: Vec3| {
        let v = p - cam.target;
        (cx + v.dot(right) * cam.scale, cy - v.dot(up) * cam.scale, v.dot(back))
    };
    // As the render draws them: a little nearer than they are, and a pixel's worth of slack.
    let slack = 1.0 / cam.scale;
    let seen = |x: f64, y: f64, z: f64| {
        let (x, y) = (x.floor(), y.floor());
        if x < 0.0 || y < 0.0 || x >= f64::from(f.width) || y >= f64::from(f.height) {
            return false;
        }
        f.depth.get(y as usize * f.width as usize + x as usize).is_some_and(|d| z + 2.0 / cam.scale + slack >= *d)
    };
    let mut out = Vec::new();
    let wires = silhouettes(scene, back);
    for s in scene.segs.iter().chain(&wires) {
        let (a, b) = (at(s.a), at(s.b));
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().min(4.0 * f64::from(MAX_SIDE));
        if !steps.is_finite() {
            continue;
        }
        let steps = steps.max(1.0) as i64;
        let mut from: Option<f64> = None;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let vis = seen(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t);
            match (vis, from) {
                (true, None) => from = Some(t),
                (false, Some(t0)) => {
                    let t1 = (k - 1).max(0) as f64 / steps as f64;
                    if t1 > t0 {
                        out.push((s.a + (s.b - s.a) * t0, s.a + (s.b - s.a) * t1, *s));
                    }
                    from = None;
                }
                _ => {}
            }
        }
        if let Some(t0) = from
            && t0 < 1.0
        {
            out.push((s.a + (s.b - s.a) * t0, s.b, *s));
        }
    }
    out
}

/// The sides of the faces that can show as outlines. Which faces share a side does not change
/// with the view, and finding it is most of the work: it is kept with the scene.
#[derive(Clone, Debug)]
pub(crate) struct Outlines {
    /// The sides seen from anywhere: where two faces make a sharp angle, and the open sides of objects with no edge of their own.
    always: Vec<Seg>,
    /// The other sides, each with where its faces end in `faces`.
    sides: Vec<(Seg, usize)>,
    faces: Vec<u32>,
}

impl Outlines {
    fn of(scene: &Scene) -> Outlines {
        let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let side = |a: Vec3, b: Vec3, h: Handle| {
            let (ka, kb) = (key(a), key(b));
            (h, if ka <= kb { [ka, kb] } else { [kb, ka] })
        };
        let edged: HashSet<Handle> = scene.segs.iter().map(|s| s.handle).collect();
        let mut shared: HashMap<(Handle, [[u64; 3]; 2]), (Seg, Vec<u32>)> = HashMap::new();
        for (i, t) in scene.tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t.p[k], t.p[(k + 1) % 3]);
                let seg = Seg { a, b, rgb: t.rgb, aci7: false, handle: t.handle, cut: false };
                shared.entry(side(a, b, t.handle)).or_insert_with(|| (seg, Vec::new())).1.push(i as u32);
            }
        }
        // A side that is already an edge of its object is drawn as that edge.
        for g in &scene.segs {
            shared.remove(&side(g.a, g.b, g.handle));
        }
        // A face's direction, whichever way round its corners go; nothing for one without an area.
        let normal = |f: &u32| scene.tris.get(*f as usize).map_or(Vec3::ZERO, |t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalized());
        // More than 35° apart: a corner of a section, not a facet of a round one.
        let sharp = |faces: &[u32]| {
            let first = faces.first().map_or(Vec3::ZERO, normal);
            faces.iter().skip(1).map(normal).any(|n| first.len() > 0.5 && n.len() > 0.5 && first.dot(n).abs() < 0.82)
        };
        let mut out = Outlines { always: Vec::new(), sides: Vec::new(), faces: Vec::new() };
        for (seg, faces) in shared.into_values() {
            if sharp(&faces) {
                out.always.push(seg);
            } else if faces.len() > 1 {
                out.faces.extend(faces);
                out.sides.push((seg, out.faces.len()));
            } else if !edged.contains(&seg.handle) {
                out.always.push(seg);
            }
        }
        out
    }
}

/// The outlines seen along `back`: the sides between a triangle turned towards the eye and one
/// turned away (the sides of a cylinder, the rim of a sphere), and the open sides of objects with
/// no edge of their own.
fn silhouettes(scene: &Scene, back: Vec3) -> Vec<Seg> {
    let kept = scene.outlines.get_or_init(|| Outlines::of(scene));
    let front: Vec<bool> = scene.tris.par_iter().with_min_len(4096).map(|t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).dot(back) > 0.0).collect();
    let mut out = kept.always.clone();
    let mut from = 0;
    for (seg, end) in &kept.sides {
        let turned = |f: &u32| front.get(*f as usize).copied().unwrap_or(false);
        let faces = kept.faces.get(from..*end).unwrap_or(&[]);
        if faces.iter().any(turned) && !faces.iter().all(turned) {
            out.push(*seg);
        }
        from = *end;
    }
    out
}
