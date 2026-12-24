//! The way from one view to the next, walked on screen as if the cube had been turned by hand. The view itself changes at once: commands,
//! picks and the view's history only know where it goes, and what is drawn catches up.

use cadcraft_3d_render::Camera;
use cadcraft_engine::View;

/// How long the way takes, seconds: quick, but seen.
const SECONDS: f64 = 0.35;
/// The most one frame moves on, seconds: a slow frame (a large building, or its volumes being made) must not skip the way.
const FRAME: f64 = 0.07;

/// How far along the way the screen is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Way {
    done: f64,
    last: Option<f64>,
}

impl Way {
    /// How far along it is at time `now` (seconds), 0 to 1, slow at both ends; `None` once there.
    pub fn at(&mut self, now: f64) -> Option<f64> {
        let step = self.last.map_or(0.0, |t| (now - t).clamp(0.0, FRAME));
        self.last = Some(now);
        self.done += step / SECONDS;
        (self.done < 1.0).then_some(self.done * self.done * (3.0 - 2.0 * self.done))
    }
}

/// `k` of the way from `a` to `b`.
fn mix(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

/// The same for a zoom: as many times larger in each frame.
fn mix_zoom(a: f64, b: f64, k: f64) -> f64 {
    if a > 0.0 && b > 0.0 { a * (b / a).powf(k) } else { b }
}

/// From angle `a` to `b`, the short way round a `turn`.
fn mix_angle(a: f64, b: f64, turn: f64, k: f64) -> f64 {
    let half = turn / 2.0;
    a + ((b - a + half).rem_euclid(turn) - half) * k
}

/// The camera `k` of the way from `a` to `b`.
pub fn camera(a: &Camera, b: &Camera, k: f64) -> Camera {
    Camera {
        target: a.target + (b.target - a.target) * k,
        yaw: mix_angle(a.yaw, b.yaw, 360.0, k),
        pitch: mix(a.pitch, b.pitch, k),
        scale: mix_zoom(a.scale, b.scale, k),
        fov: b.fov,
    }
}

/// The view of the plan `k` of the way from `a` to `b`.
pub fn plan(a: &View, b: &View, k: f64) -> View {
    View {
        center: a.center + (b.center - a.center) * k,
        height: mix_zoom(a.height, b.height, k),
        twist: mix_angle(a.twist, b.twist, std::f64::consts::TAU, k),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The screen shows the way, by the short side, even when its frames are slow; it then stops.
    #[test]
    fn a_view_is_reached_by_the_short_way_and_in_several_frames() {
        let from = Camera { yaw: 170.0, pitch: 0.0, scale: 1.0, ..Camera::default() };
        let to = Camera { yaw: -100.0, pitch: 60.0, scale: 4.0, ..Camera::default() };
        for frame in [0.016, 3.0] {
            let (mut way, mut now, mut seen) = (Way::default(), 0.0, Vec::new());
            while let Some(k) = way.at(now) {
                seen.push(camera(&from, &to, k));
                now += frame;
                assert!(seen.len() < 1000, "it never stops");
            }
            assert!(seen.len() > 3, "{frame}: {} frames", seen.len());
            assert_eq!(seen[0], camera(&from, &to, 0.0));
            assert!(seen.windows(2).all(|w| w[0].yaw < w[1].yaw && w[0].pitch < w[1].pitch && w[0].scale < w[1].scale));
            assert!(seen.iter().all(|c| (170.0..=260.0).contains(&c.yaw)));
        }
        let end = camera(&from, &to, 1.0);
        assert!((end.yaw - to.yaw).rem_euclid(360.0) < 1e-9 && (end.scale - to.scale).abs() < 1e-9);
    }
}
