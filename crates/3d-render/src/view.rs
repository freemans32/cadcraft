//! An orbiting camera with a parallel projection, and a software renderer: flat-shaded
//! triangles and one-pixel segments with a depth buffer, plus which object each pixel shows
//! (for picking). Works the same with no GPU (CLI, MCP, tests) and in the window.
//!
//! shortcut: the CPU draws every frame; past a few hundred thousand triangles orbiting gets
//! slow. A GPU path (wgpu, WebGL2-compatible) can take the same scene when that matters.

use cadcraft_color::Rgb;
use cadcraft_doc::Handle;
use cadcraft_geom::Vec3;

use crate::{Scene, Seg};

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
    /// Edges only, nothing hidden; an object with no edge of its own (a sphere) shows its outline.
    Wireframe,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::ShadedEdges, Style::Shaded, Style::Hidden, Style::Wireframe];

    pub fn name(self) -> &'static str {
        match self {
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
    let n = w as usize * h as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    for _ in 0..n {
        rgba.extend_from_slice(&[background.0, background.1, background.2, 255]);
    }
    let mut f = Frame { width: w, height: h, rgba, pick: vec![None; n], depth: Vec::new() };
    let mut depth = vec![f64::NEG_INFINITY; n];
    let (back, right, up) = cam.axes();
    let lamp = (back + up * 0.8 - right * 0.5).normalized();
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    // Perspective: `focal` pixels from the eye to the image, the eye `focal / scale` from the
    // target; depth is 1/distance, which is linear on screen. Parallel: depth along `back`.
    let persp = cam.fov > 0.0 && cam.fov < 170.0;
    let focal = f64::from(h) / 2.0 / (cam.fov.to_radians() / 2.0).tan();
    let eye = cam.target + back * (focal / cam.scale);
    let near = focal / cam.scale * 1e-3;
    // A point in the camera's frame: across, up, and how far in front of the eye (perspective).
    let frame = |p: Vec3| {
        if persp {
            let v = p - eye;
            Vec3::new(v.dot(right), v.dot(up), -v.dot(back))
        } else {
            let v = p - cam.target;
            Vec3::new(v.dot(right), v.dot(up), v.dot(back))
        }
    };
    let screen = |q: Vec3| {
        if persp { (cx + q.x * focal / q.z, cy - q.y * focal / q.z, 1.0 / q.z) } else { (cx + q.x * cam.scale, cy - q.y * cam.scale, q.z) }
    };
    // What of a polygon (camera frame) lies in front of the near plane.
    let in_front = |poly: &[Vec3]| -> Vec<Vec3> {
        if !persp {
            return poly.to_vec();
        }
        let mut out = Vec::with_capacity(poly.len() + 1);
        for (k, &a) in poly.iter().enumerate() {
            let b = poly[(k + 1) % poly.len()];
            if a.z >= near {
                out.push(a);
            }
            if (a.z < near) != (b.z < near) {
                out.push(a + (b - a) * ((near - a.z) / (b.z - a.z)));
            }
        }
        out
    };
    let edged: std::collections::HashSet<Handle> =
        if matches!(style, Style::Shaded | Style::Wireframe) { scene.segs.iter().map(|s| s.handle).collect() } else { Default::default() };
    let faced: std::collections::HashSet<Handle> =
        if style == Style::Shaded { scene.tris.iter().map(|t| t.handle).collect() } else { Default::default() };
    let wires: Vec<Seg> = if style == Style::Wireframe { silhouettes(scene, &edged, back) } else { Vec::new() };
    for t in &scene.tris {
        if style == Style::Wireframe {
            continue;
        }
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let len = n.len();
        if len <= 0.0 || !len.is_finite() {
            continue;
        }
        // The face turned towards the eye, lit from above the viewer's left shoulder: faces of
        // the three directions of an isometric view each get their own shade.
        let n = if n.dot(back) < 0.0 { n * (-1.0 / len) } else { n * (1.0 / len) };
        let light = 0.3 + 0.7 * n.dot(lamp).max(0.0);
        let shade = |c: u8| (f64::from(c) * light).round().clamp(0.0, 255.0) as u8;
        let px = if style == Style::Hidden { [background.0, background.1, background.2] } else { [shade(t.rgb.0), shade(t.rgb.1), shade(t.rgb.2)] };
        let poly: Vec<(f64, f64, f64)> = in_front(&t.p.map(frame)).into_iter().map(screen).collect();
        for k in 1..poly.len().saturating_sub(1) {
            let (a, b, c) = (poly[0], poly[k], poly[k + 1]);
            let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            if area.abs() < 1e-12 {
                continue;
            }
            let x0 = a.0.min(b.0).min(c.0).floor().max(0.0) as i64;
            let x1 = a.0.max(b.0).max(c.0).ceil().min(f64::from(w) - 1.0) as i64;
            let y0 = a.1.min(b.1).min(c.1).floor().max(0.0) as i64;
            let y1 = a.1.max(b.1).max(c.1).ceil().min(f64::from(h) - 1.0) as i64;
            // Each barycentric weight is linear along a row (k + m·px): the row's span is where all
            // three are ≥ 0, and the depth is linear along it, so a pixel costs one add and a test.
            let (m0, m1) = ((b.1 - c.1) / area, (c.1 - a.1) / area);
            let m2 = -(m0 + m1);
            let dz = m0 * a.2 + m1 * b.2 + m2 * c.2;
            for y in y0..=y1 {
                let py = y as f64 + 0.5;
                let k0 = (b.0 * (c.1 - py) - (b.1 - py) * c.0) / area;
                let k1 = (c.0 * (a.1 - py) - (c.1 - py) * a.0) / area;
                let k2 = 1.0 - k0 - k1;
                let (mut lo, mut hi) = (x0 as f64 + 0.5, x1 as f64 + 0.5);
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
                if xa > xb || y < 0 || y >= i64::from(h) {
                    continue;
                }
                let row = y as usize * w as usize;
                let mut z = k0 * a.2 + k1 * b.2 + k2 * c.2 + dz * (xa as f64 + 0.5);
                let (i0, i1) = (row + xa as usize, row + xb as usize + 1);
                let (Some(ds), Some(cs), Some(ps)) = (depth.get_mut(i0..i1), f.rgba.get_mut(i0 * 4..i1 * 4), f.pick.get_mut(i0..i1)) else {
                    continue;
                };
                for ((d, c), p) in ds.iter_mut().zip(cs.as_chunks_mut::<4>().0).zip(ps) {
                    if z >= *d {
                        *d = z;
                        c[..3].copy_from_slice(&px);
                        *p = Some(t.handle);
                    }
                    z += dz;
                }
            }
        }
    }
    let mut put = |f: &mut Frame, x: i64, y: i64, z: f64, rgb: Rgb, handle: Handle| {
        if x < 0 || y < 0 || x >= i64::from(w) || y >= i64::from(h) {
            return;
        }
        let i = y as usize * w as usize + x as usize;
        if z >= depth[i] {
            depth[i] = z;
            f.rgba[i * 4..i * 4 + 3].copy_from_slice(&[rgb.0, rgb.1, rgb.2]);
            f.pick[i] = Some(handle);
        }
    };
    // Segments win against the faces they lie on: drawn a little nearer than they are.
    let bias = if persp { 4.0 / focal } else { 2.0 / cam.scale };
    let dark = background.0 as u32 + background.1 as u32 + background.2 as u32 <= 384;
    for s in scene.segs.iter().chain(&wires) {
        if style == Style::Shaded && faced.contains(&s.handle) {
            continue;
        }
        let rgb = if s.aci7 { if dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) } } else { s.rgb };
        let ends = in_front(&[frame(s.a), frame(s.b)]);
        let (Some(&qa), Some(&qb)) = (ends.first(), ends.get(1)) else { continue };
        let (a, b) = (screen(qa), screen(qb));
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().min(4.0 * f64::from(MAX_SIDE));
        if !steps.is_finite() {
            continue;
        }
        let steps = steps.max(1.0) as i64;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let (x, y, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t);
            let z = if persp { z * (1.0 + bias) } else { z + bias };
            put(&mut f, x.floor() as i64, y.floor() as i64, z, rgb, s.handle);
        }
    }
    f.depth = depth;
    f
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
    for s in &scene.segs {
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

/// The outlines seen along `back`: the sides between a triangle turned towards the eye and one
/// turned away (the sides of a cylinder, the rim of a sphere), and the open sides of objects with
/// no edge of their own.
fn silhouettes(scene: &Scene, edged: &std::collections::HashSet<Handle>, back: Vec3) -> Vec<Seg> {
    use std::collections::HashMap;
    let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    let mut sides: HashMap<(Handle, [[u64; 3]; 2]), (Vec3, Vec3, crate::Tri, Vec<bool>)> = HashMap::new();
    for t in &scene.tris {
        let front = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).dot(back) > 0.0;
        for k in 0..3 {
            let (a, b) = (t.p[k], t.p[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            let id = if ka <= kb { [ka, kb] } else { [kb, ka] };
            sides.entry((t.handle, id)).or_insert_with(|| (a, b, *t, Vec::new())).3.push(front);
        }
    }
    // A side that is already an edge of its object is drawn as that edge.
    let drawn: std::collections::HashSet<(Handle, [[u64; 3]; 2])> = scene
        .segs
        .iter()
        .map(|g| {
            let (ka, kb) = (key(g.a), key(g.b));
            (g.handle, if ka <= kb { [ka, kb] } else { [kb, ka] })
        })
        .collect();
    sides.retain(|k, _| !drawn.contains(k));
    sides
        .into_values()
        .filter(|(_, _, t, f)| (f.len() == 1 && !edged.contains(&t.handle)) || f.iter().any(|x| *x) && f.iter().any(|x| !*x))
        .map(|(a, b, t, _)| Seg { a, b, rgb: t.rgb, aci7: false, handle: t.handle, cut: false })
        .collect()
}
