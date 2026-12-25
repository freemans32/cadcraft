//! A glazed partition: its glass over its sill, between the posts and the rails of its frame.

use cadcraft_doc::Handle;
use cadcraft_geom::Vec2;

use crate::finish::{GLASS_FINISH, of};
use crate::scene::{GLASS, Ink, Scene};

/// Face width of the frame, and the widest pane, mm.
const FRAME_MM: f64 = 45.0;
const PANE_MM: f64 = 1200.0;

/// Where the glass of a straight piece of wall goes: its middle line from `start` along `dir`, `thick` across, `mm` millimetres to the unit.
pub(crate) struct Glazing {
    pub start: Vec2,
    pub dir: Vec2,
    pub thick: f64,
    pub mm: f64,
}

impl Scene {
    pub(crate) fn glazed(&mut self, g: &Glazing, (from, to): (f64, f64), (z0, z1): (f64, f64), k: Ink, h: Handle) {
        let frame = FRAME_MM / g.mm;
        if to - from <= 1e-9 || z1 - z0 <= 1e-9 {
            return;
        }
        let was = std::mem::replace(&mut self.brush, of("frame"));
        let side = g.dir.perp() * (g.thick / 2.0);
        let bar = |s: &mut Scene, a: f64, b: f64, z: (f64, f64)| {
            let (p, q) = (g.start + g.dir * a, g.start + g.dir * b);
            s.prism(&[p - side, q - side, q + side, p + side], &[], z.0, z.1, k, h);
        };
        if to - from <= 2.0 * frame || z1 - z0 <= 2.0 * frame {
            // Too small for a pane: all frame.
            bar(self, from, to, (z0, z1));
            self.brush = was;
            return;
        }
        // ponytail: at most 500 panes a piece, wider past it.
        let panes = ((to - from) * g.mm / PANE_MM).ceil().clamp(1.0, 500.0);
        let step = (to - from - frame) / panes;
        for n in 0..=panes as u32 {
            let a = from + step * f64::from(n);
            bar(self, a, a + frame, (z0, z1));
            if n > 0 {
                bar(self, a - step + frame, a, (z0, z0 + frame));
                bar(self, a - step + frame, a, (z1 - frame, z1));
            }
        }
        self.brush = GLASS_FINISH;
        let (p, q, low, high) = (g.start + g.dir * from, g.start + g.dir * to, z0 + frame, z1 - frame);
        self.quad([p.to3(low), q.to3(low), q.to3(high), p.to3(high)], GLASS, h);
        self.brush = was;
    }
}
