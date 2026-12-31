//! Where a wing runs onto the slope of the next roof: the snow gathers along the two valleys, and that roof carries the end of the wing.
//!
//! The snow is that of roofs side by side: at its most along the valley, down to the usual one at the ridges. The places are the hardest ones, whatever the
//! real place of the rafters: the wing has its valley in the middle of a rafter, and a truss of the next roof stands under it.

use serde::{Deserialize, Serialize};

use super::calc::Shape;
use super::{FrameParams, FrameValley};

/// The wing that runs onto a frame, which carries its end.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameWing {
    /// Between the axes of its walls, mm.
    pub span_mm: f64,
    pub pitch_deg: f64,
    /// On each of its slopes, between the wall and the ridge.
    pub purlins: u32,
}

impl FrameParams {
    /// What the next roof has to know of this one when it runs onto it.
    pub fn as_wing(&self) -> Option<FrameWing> {
        (self.valley != FrameValley::None).then_some(FrameWing { span_mm: self.span_mm, pitch_deg: self.pitch_deg, purlins: self.purlins })
    }

    /// The shape factor of the snow at the bottom of a valley: it goes by the mean of the two slopes.
    pub(super) fn valley_shape(&self) -> Option<f64> {
        let own = (self.valley != FrameValley::None).then(|| self.valley_pitch_deg.unwrap_or(self.pitch_deg));
        let next = own.into_iter().chain(self.wing.map(|w| w.pitch_deg)).reduce(f64::max)?;
        Some(0.8 + 0.8 * ((self.pitch_deg + next) / 2.0).min(30.0) / 30.0)
    }
}

/// The mean snow over the first span from the valley, of the `spans` up to the ridge.
pub(super) fn first_span(valley: f64, usual: f64, spans: usize) -> f64 {
    valley.max(usual) - (valley - usual).max(0.0) / (2 * spans.max(1)) as f64
}

/// The end of a wing over the frame that carries it, m. What it leaves there is given in m² of the wing seen from above.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    run: f64,
    /// How far the ridge of the wing goes over the next slope, and the step of its purlins, seen from above.
    reach: f64,
    step: f64,
    spans: f64,
    pub cos: f64,
}

impl Landing {
    pub fn of(p: &FrameParams) -> Option<Landing> {
        let w = p.wing?;
        let (run, slope) = (w.span_mm / 2000.0, w.pitch_deg.to_radians());
        let spans = f64::from(w.purlins + 1);
        Some(Landing { run, reach: run * slope.tan() / p.pitch_deg.to_radians().tan(), step: run / spans, spans, cos: slope.cos() })
    }

    /// The most that comes down at one point of a rafter, the rafters being `every` m apart: the end of the ridge, or that of the purlin under it with the
    /// feet of the rafters cut on the valley.
    pub fn on_rafter(&self, every: f64) -> f64 {
        let ridge = self.step * self.reach / 2.0;
        let feet = self.step / 2.0 * every * self.reach / self.run;
        ridge.max(ridge * (self.spans - 1.0) / self.spans + feet)
    }

    /// What one valley leaves on a purlin `d` m from the wall seen from above, the purlins being `step` m apart, and how far the other valley crosses it.
    fn crossing(&self, d: f64, step: f64) -> (f64, f64) {
        let t = d / self.reach;
        if t > 1.0 + 1e-9 {
            return (0.0, 0.0);
        }
        let left = self.run * (1.0 - t).max(0.0);
        // The purlins of the wing do not come down between two of the frame: the wider of the two steps counts.
        let strip = step.max(self.reach / self.spans);
        (strip * (self.step.min(left) + t * self.run) / 2.0, 2.0 * left)
    }

    /// The even load, m² for each m, that bends the hardest loaded purlin like what the valleys leave on it.
    pub fn on_purlin(&self, s: &Shape) -> f64 {
        let (step, gap) = (s.step * s.angle.cos(), s.gap);
        let most = |k: usize| {
            let (load, apart) = self.crossing(k as f64 * step, step);
            load * (gap / 4.0).max((gap - apart) / 2.0)
        };
        (1..=s.purlins + 1).map(most).fold(0.0, f64::max) * 8.0 / (gap * gap)
    }

    /// What reaches a truss through its purlin `d` m from the wall.
    pub fn on_truss(&self, d: f64, s: &Shape) -> f64 {
        let (load, apart) = self.crossing(d, s.step * s.angle.cos());
        load * (1.0 + (1.0 - apart / s.gap).max(0.0))
    }
}
