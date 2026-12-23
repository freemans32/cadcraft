//! perso-3d (FORK-3D.md): object snaps, ortho and polar tracking in the 3D view. What the scene
//! offers to snap to is projected once for a camera ([`Near`]), so moving the pointer over a whole
//! building stays quick; what a wall hides offers nothing.

use std::sync::Arc;

use cadcraft_3d_render::{Frame, Scene};
use cadcraft_engine::snap::{mode, ortho_at, tracking::TrackConfig};
use cadcraft_engine::ucs::UcsFrame;
use cadcraft_geom::{Vec2, Vec3};
use egui::Pos2;

use crate::main3d::Shown;

/// How near the pointer a snap point must show, points.
pub(crate) const APERTURE: f32 = 10.0;
/// How near a polar direction the pointer must be for the point to follow it, points.
const POLAR_REACH: f32 = 8.0;

/// A point the pointer snaps to, and the snap that found it ([`mode`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Snap3 {
    pub at: Vec3,
    pub mode: u32,
}

/// Where the scene's edges and points show, for one camera and one size of the view.
#[derive(Default)]
pub(crate) struct Near {
    key: Option<(cadcraft_3d_render::Camera, [u32; 2], u64)>,
    scene: Arc<Scene>,
    /// Each edge, on screen.
    segs: Vec<(u32, [Pos2; 2])>,
    /// The corners of the objects that have no edge, and the centres.
    points: Vec<(Pos2, Vec3, u32)>,
}

impl Near {
    /// Brought up to what is shown; `stamp` tells the scene.
    pub fn update(&mut self, scene: &Arc<Scene>, v: &Shown, stamp: u64) {
        let key = Some((v.cam, v.size, stamp));
        if self.key == key {
            return;
        }
        self.key = key;
        self.scene = Arc::clone(scene);
        let reach = v.rect.expand(APERTURE);
        let on = |p: Pos2| reach.contains(p);
        self.segs.clear();
        self.points.clear();
        for (i, s) in scene.segs.iter().enumerate() {
            if let (Some(a), Some(b)) = (v.screen(s.a), v.screen(s.b))
                && reach.intersects(egui::Rect::from_two_pos(a, b))
                && let Ok(i) = u32::try_from(i)
            {
                self.segs.push((i, [a, b]));
            }
        }
        let edged: std::collections::HashSet<_> = scene.segs.iter().map(|s| s.handle).collect();
        let corners = scene.tris.iter().filter(|t| !edged.contains(&t.handle)).flat_map(|t| t.p).map(|p| (p, mode::END));
        let centres = scene.centres.iter().map(|p| (*p, mode::CEN));
        self.points.extend(corners.chain(centres).filter_map(|(p, m)| v.screen(p).filter(|q| on(*q)).map(|q| (q, p, m))));
    }

    /// The snap point nearest `at` within [`APERTURE`] that `osmode` asks for and that shows in
    /// `frame`; failing those, the nearest point of an edge. `base` is where a perpendicular starts.
    pub fn snap(&self, v: &Shown, at: Pos2, osmode: u32, base: Option<Vec3>, frame: Option<&Frame>) -> Option<Snap3> {
        if osmode & mode::OFF != 0 {
            return None;
        }
        let mut found: Vec<(f32, Snap3)> = Vec::new();
        let mut consider = |p: Vec3, m: u32| {
            if let Some(d) = v.screen(p).map(|q| q.distance(at)).filter(|d| *d <= APERTURE) {
                found.push((d, Snap3 { at: p, mode: m }));
            }
        };
        if osmode & (mode::END | mode::CEN) != 0 {
            self.points.iter().filter(|(q, _, m)| osmode & m != 0 && q.distance(at) <= APERTURE).for_each(|(_, p, m)| consider(*p, *m));
        }
        // The edges that pass by the pointer. ponytail: a fraction on screen is taken along the edge, which
        // in perspective is not quite the same; exact in the parallel views one draws in.
        let near: Vec<(Vec3, Vec3, Pos2, Pos2, f32)> = self
            .segs
            .iter()
            .filter_map(|&(i, [p, q])| {
                let (d, l2) = (q - p, (q - p).length_sq());
                let t = if l2 > 0.0 { ((at - p).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let s = self.scene.segs.get(i as usize).filter(|_| (p + d * t).distance(at) <= APERTURE)?;
                Some((s.a, s.b, p, q, t))
            })
            .collect();
        for &(a, b, ..) in &near {
            if osmode & mode::END != 0 {
                consider(a, mode::END);
                consider(b, mode::END);
            }
            if osmode & mode::MID != 0 {
                consider((a + b) * 0.5, mode::MID);
            }
            if osmode & mode::PER != 0
                && let Some(p) = base.and_then(|p| foot(p, a, b))
            {
                consider(p, mode::PER);
            }
        }
        if osmode & mode::INT != 0 {
            for (i, &(a, b, p, q, _)) in near.iter().take(64).enumerate() {
                for &(_, _, r, w, _) in near.iter().take(64).skip(i + 1) {
                    let (d1, d2) = (q - p, w - r);
                    let den = d1.x * d2.y - d1.y * d2.x;
                    if den.abs() < 1e-6 {
                        continue;
                    }
                    let t = ((r - p).x * d2.y - (r - p).y * d2.x) / den;
                    let k = ((r - p).x * d1.y - (r - p).y * d1.x) / den;
                    // Inside both: where they meet at an end, that end is the point.
                    if (0.001..=0.999).contains(&t) && (0.001..=0.999).contains(&k) {
                        consider(a + (b - a) * f64::from(t), mode::INT);
                    }
                }
            }
        }
        let shows = |p: Vec3| frame.is_none_or(|f| visible(f, v, p));
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, s)) = found.into_iter().find(|(_, s)| shows(s.at)) {
            return Some(s);
        }
        if osmode & mode::NEA == 0 {
            return None;
        }
        let mut on: Vec<(f32, Vec3)> = near.iter().map(|&(a, b, p, q, t)| ((p + (q - p) * t).distance(at), a + (b - a) * f64::from(t))).collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        on.into_iter().map(|(_, p)| p).find(|p| shows(*p)).map(|p| Snap3 { at: p, mode: mode::NEA })
    }
}

/// Whether point `p` shows in `f`: nothing nearer on the pixels about it.
fn visible(f: &Frame, v: &Shown, p: Vec3) -> bool {
    let k = f64::from(f.width) / f64::from(v.size[0].max(1));
    let Some((x, y)) = v.cam.project(p, v.size[0], v.size[1]) else { return false };
    let (x, y) = ((x * k).floor() as i64, (y * k).floor() as i64);
    let depth = v.cam.depth(p, v.size[1]);
    // Two points of the screen nearer than the farthest thing about it still counts: an edge is on its own faces.
    let slack = if v.cam.fov > 0.0 { depth.abs() * 5e-3 } else { 3.0 / (v.cam.scale * k) };
    let mut any = false;
    for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
        let (x, y) = (x + dx, y + dy);
        if x < 0 || y < 0 || x >= i64::from(f.width) || y >= i64::from(f.height) {
            continue;
        }
        any = true;
        if f.depth.get(y as usize * f.width as usize + x as usize).is_none_or(|d| *d <= depth + slack) {
            return true;
        }
    }
    !any
}

/// Where the perpendicular from `p` meets the segment `a`-`b` (`None`: beyond its ends).
fn foot(p: Vec3, a: Vec3, b: Vec3) -> Option<Vec3> {
    let d = b - a;
    let t = (p - a).dot(d) / d.dot(d);
    (0.0..=1.0).contains(&t).then(|| a + d * t)
}

/// `w`, on the plane of `u`, held to a direction from `base`: along the plane's axes with ortho, on
/// a polar direction when it is near one. The point, and the polar angle followed (radians).
pub(crate) fn along(v: &Shown, u: &UcsFrame, s: &cadcraft_engine::Settings, shift: bool, base: Vec3, w: Vec3) -> (Vec3, Option<f64>) {
    let (b, p) = (u.to_ucs3(base), u.to_ucs3(w));
    // On the plane, whatever the base's own height.
    let world = |q: Vec2| u.to_wcs3(q.to3(p.z));
    if s.orthomode != shift {
        return (world(ortho_at(b.xy(), p.xy(), 0.0)), None);
    }
    let mut own = s.clone();
    own.ucs_angle = 0.0;
    let d = p.xy() - b.xy();
    let Some(here) = v.screen(w) else { return (w, None) };
    TrackConfig::new(&own, 0.0)
        .polar_angles
        .into_iter()
        .filter_map(|a| {
            let dir = Vec2::from_angle(a);
            let k = d.dot(dir);
            let q = world(b.xy() + dir * k);
            (k > 0.0).then_some(())?;
            Some((v.screen(q)?.distance(here), q, a))
        })
        .filter(|(off, ..)| *off <= POLAR_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((w, None), |(_, q, a)| (q, Some(a)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_3d_render::{Camera, Style, render_styled};
    use egui::{Rect, pos2, vec2};
    use serde_json::json;

    fn house() -> (Arc<Scene>, Shown, Frame) {
        let mut s = cadcraft_engine::Session::new();
        // A box 100 wide in front of a line behind it; seen from the south.
        s.execute("box", &json!({"corner": [0, 0, 0], "length": 100, "width": 50, "height": 80})).unwrap();
        s.execute("line", &json!({"points": [[40, 200], [60, 200]]})).unwrap();
        s.execute("circle", &json!({"center": [300, 0], "radius": 20})).unwrap();
        let scene = Arc::new(Scene::of_model(s.doc().unwrap()));
        let cam = Camera::fit(&scene, -90.0, 10.0, 800, 600);
        let v = Shown { rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)), cam, size: [800, 600], ppp: 1.0 };
        let f = render_styled(&scene, &cam, 800, 600, cadcraft_color::Rgb(0, 0, 0), Style::ShadedEdges);
        (scene, v, f)
    }

    /// The pointer near a corner takes it, near the middle of an edge the middle, near a circle's
    /// centre the centre; the ends of what a box hides are not offered, nor anything with the snaps off.
    #[test]
    fn snaps_take_what_shows() {
        let (scene, v, f) = house();
        let mut n = Near::default();
        n.update(&scene, &v, 1);
        let all = mode::END | mode::MID | mode::CEN | mode::INT;
        let by = |p: Vec3, os: u32| n.snap(&v, v.screen(p).unwrap() + vec2(3.0, 2.0), os, None, Some(&f));
        let (corner, mid, centre) = (Vec3::new(100.0, 0.0, 80.0), Vec3::new(50.0, 0.0, 80.0), Vec3::new(300.0, 0.0, 0.0));
        for (p, m) in [(corner, mode::END), (mid, mode::MID), (centre, mode::CEN)] {
            let s = by(p, all).unwrap();
            assert!((s.at - p).len() < 1e-6 && s.mode == m, "{p:?}: {s:?}");
        }
        let hidden = Vec3::new(60.0, 200.0, 0.0);
        assert!(by(hidden, mode::END).is_none_or(|s| (s.at - hidden).len() > 1.0), "through the box");
        assert_eq!(n.snap(&v, v.screen(hidden).unwrap(), mode::END, None, None).unwrap().at, hidden, "offered where nothing is hidden");
        assert!(by(corner, all | mode::OFF).is_none());
    }

    /// Ortho keeps to the plane's axes on a façade as on the ground, Shift turns it over, and
    /// polar tracking only takes a point near one of its directions.
    #[test]
    fn a_point_is_held_to_the_planes_directions() {
        let (_, v, _) = house();
        let u = UcsFrame { origin: Vec3::new(0.0, 0.0, 0.0), x: Vec3::new(1.0, 0.0, 0.0), y: Vec3::Z };
        let mut s = cadcraft_engine::Settings { orthomode: true, polarmode: false, ..Default::default() };
        let (base, w) = (Vec3::new(10.0, 0.0, 10.0), Vec3::new(70.0, 0.0, 14.0));
        assert_eq!(along(&v, &u, &s, false, base, w).0, Vec3::new(70.0, 0.0, 10.0));
        assert_eq!(along(&v, &u, &s, true, base, w).0, w, "Shift lets go");
        s = cadcraft_engine::Settings { orthomode: false, polarmode: true, ..s };
        let (p, a) = along(&v, &u, &s, false, base, Vec3::new(70.0, 0.0, 10.5));
        assert!((p.z - 10.0).abs() < 1e-9 && a == Some(0.0), "{p:?} {a:?}");
        let far = Vec3::new(70.0, 0.0, 60.0);
        assert_eq!(along(&v, &u, &s, false, base, far), (far, None));
    }

    /// The foot of a perpendicular lies square to the base, and only within the segment.
    #[test]
    fn a_perpendicular_foot_stays_on_its_edge() {
        let (a, b) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(10.0, 0.0, 1.0));
        let p = Vec3::new(4.0, 3.0, 5.0);
        let f = foot(p, a, b).unwrap();
        assert!((p - f).dot(b - a).abs() < 1e-9 && (f - a).len() < 10.0, "{f:?}");
        assert!(foot(Vec3::new(12.0, 3.0, 0.0), a, b).is_none());
        assert!(foot(p, a, a).is_none(), "an edge of no length has no foot");
    }
}
