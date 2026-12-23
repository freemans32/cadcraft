//! Doors and windows: their frame, and leaves of the style the plan says, shut.

use std::f64::consts::{FRAC_PI_4, TAU};

use cadcraft_doc::{Handle, OpeningKind, OpeningParams, OpeningStyle as S};
use cadcraft_geom::Vec2;

use crate::finish::{GLASS_FINISH, of};
use crate::scene::{GLASS, Ink, Scene};

/// Face width of a door or window frame, of a glazed leaf's, and the thickness of a leaf, mm.
const FRAME_MM: f64 = 60.0;
const STILE_MM: f64 = 45.0;
const LEAF_MM: f64 = 40.0;
/// How high a door's handle is, mm.
const HANDLE_MM: f64 = 1050.0;

/// An opening in its own axes: x along the wall from its middle, y across from the middle of the wall, both drawing units.
struct Hole<'a> {
    scene: &'a mut Scene,
    world: &'a dyn Fn(Vec2) -> Vec2,
    mid: f64,
    mm: f64,
    ink: Ink,
    handle: Handle,
}

type Span = (f64, f64);

impl Hole<'_> {
    fn u(&self, mm: f64) -> f64 {
        mm / self.mm
    }

    fn at(&self, x: f64, y: f64) -> Vec2 {
        (self.world)(Vec2::new(x, self.mid + y))
    }

    /// A piece `deep` across the wall about `y`.
    fn piece(&mut self, x: Span, (y, deep): Span, (z0, z1): Span, finish: &str) {
        let (y0, y1) = (y - deep / 2.0, y + deep / 2.0);
        let ring = [(x.0, y0), (x.1, y0), (x.1, y1), (x.0, y1)].map(|(x, y)| self.at(x, y));
        self.scene.brush = of(finish);
        self.scene.prism(&ring, &[], z0, z1, self.ink, self.handle);
    }

    fn glass(&mut self, a: (f64, f64), b: (f64, f64), (z0, z1): Span) {
        let (a, b) = (self.at(a.0, a.1), self.at(b.0, b.1));
        self.scene.brush = GLASS_FINISH;
        self.scene.quad([a.to3(z0), b.to3(z0), b.to3(z1), a.to3(z1)], GLASS, self.handle);
    }

    /// A leaf of glass in its own frame.
    fn sash(&mut self, x: Span, y: f64, z: Span) {
        let (s, deep) = (self.u(STILE_MM), (y, self.u(LEAF_MM)));
        self.piece((x.0, x.0 + s), deep, z, "frame");
        self.piece((x.1 - s, x.1), deep, z, "frame");
        self.piece((x.0 + s, x.1 - s), deep, (z.0, z.0 + s), "frame");
        self.piece((x.0 + s, x.1 - s), deep, (z.1 - s, z.1), "frame");
        self.glass((x.0 + s, y), (x.1 - s, y), (z.0 + s, z.1 - s));
    }

    /// A lever each side of a leaf at its edge `x`, pointing along `way`.
    fn lever(&mut self, x: f64, way: f64, foot: f64) {
        let along = |a: f64, b: f64, h: &Self| {
            let (a, b) = (x + way * h.u(a), x + way * h.u(b));
            (a.min(b), a.max(b))
        };
        let (bar, plate) = (along(45.0, 165.0, self), along(35.0, 75.0, self));
        let (z, up) = (foot + self.u(HANDLE_MM), self.u(1.0));
        self.piece(bar, (0.0, self.u(LEAF_MM + 100.0)), (z - 10.0 * up, z + 10.0 * up), "chrome");
        self.piece(plate, (0.0, self.u(LEAF_MM + 14.0)), (z - 120.0 * up, z + 80.0 * up), "chrome");
    }

    /// Leaves that swing: one, its hinge at an end, or two.
    fn swing(&mut self, (a, b): Span, z: Span, two: bool, hinge_at_end: bool) {
        let gap = self.u(2.0);
        let leaves: &[Span] = if two { &[(a, -gap), (gap, b)] } else { &[(a, b)] };
        for &(x0, x1) in leaves {
            self.piece((x0, x1), (0.0, self.u(LEAF_MM)), z, "wood");
            if x1 - x0 > self.u(400.0) && z.1 - z.0 > self.u(1300.0) {
                // On the side away from the hinge: for two leaves, the middle.
                let at_end = if two { x1 < 0.0 } else { !hinge_at_end };
                self.lever(if at_end { x1 } else { x0 }, if at_end { -1.0 } else { 1.0 }, z.0);
            }
        }
    }

    /// Two leaves of glass past each other.
    fn slide(&mut self, (a, b): Span, z: Span) {
        let (off, over) = (self.u(LEAF_MM + 6.0) / 2.0, self.u(STILE_MM) / 2.0);
        self.sash((a, over), off, z);
        self.sash((-over, b), -off, z);
    }

    fn door(&mut self, op: &OpeningParams, (a, b): Span, z: Span) {
        let leaf = (0.0, self.u(LEAF_MM));
        match op.style {
            S::Sliding => self.slide((a, b), z),
            S::Pocket => {
                self.piece((a, b), leaf, z, "wood");
                // A pull let into the leaf, away from the pocket.
                let (w, h) = (self.u(40.0), self.u(80.0));
                let x = if op.flip_hand { b - self.u(90.0) } else { a + self.u(50.0) };
                let mid = z.0 + self.u(HANDLE_MM);
                self.piece((x, x + w), (0.0, self.u(LEAF_MM + 4.0)), (mid - h, mid + h), "chrome");
            }
            S::Folding => {
                let (n, half, fold) = (((b - a) / self.u(400.0)).round().clamp(2.0, 12.0) as usize / 2 * 2, self.u(15.0), self.u(55.0));
                let point = |k: usize| (a + (b - a) * k as f64 / n as f64, if k.is_multiple_of(2) { -fold } else { fold });
                self.scene.brush = of("wood");
                for k in 0..n {
                    let ((x0, y0), (x1, y1)) = (point(k), point(k + 1));
                    let ring = [(x0, y0 - half), (x1, y1 - half), (x1, y1 + half), (x0, y0 + half)].map(|(x, y)| self.at(x, y));
                    self.scene.prism(&ring, &[], z.0, z.1, self.ink, self.handle);
                }
            }
            S::Tilting => {
                // A garage door: ribs across, a handle low in the middle.
                let n = ((z.1 - z.0) / self.u(450.0)).round().clamp(2.0, 12.0);
                let step = (z.1 - z.0) / n;
                self.piece((a, b), (0.0, self.u(LEAF_MM - 16.0)), z, "sheet");
                for k in 0..n as usize {
                    let low = z.0 + step * k as f64;
                    self.piece((a, b), leaf, (low + self.u(8.0), low + step - self.u(8.0)), "sheet");
                }
                let (w, low) = (self.u(70.0), z.0 + step * 1.5);
                self.piece((-w, w), (0.0, self.u(LEAF_MM + 60.0)), (low, low + self.u(20.0)), "chrome");
            }
            S::CentreParting => {
                // The doors of a lift.
                let gap = self.u(3.0);
                self.piece((a, -gap), leaf, z, "steel");
                self.piece((gap, b), leaf, z, "steel");
            }
            S::Revolving => self.revolve(b, z),
            _ => self.swing((a, b), z, op.kind == OpeningKind::DoubleDoor, op.flip_hand),
        }
    }

    /// Four wings of glass in a drum: its sides of glass, open to both sides of the wall.
    fn revolve(&mut self, r: f64, (z0, z1): Span) {
        let (top, s, n) = (z1 - self.u(120.0), self.u(STILE_MM), 24);
        let on = |r: f64, t: f64| (r * t.cos(), r * t.sin());
        for k in 0..4 {
            let t = FRAC_PI_4 + TAU / 4.0 * f64::from(k);
            self.glass((0.0, 0.0), on(r - s, t), (z0, top));
            let (x, y) = on(r - s, t);
            self.piece((x - s / 2.0, x + s / 2.0), (y, s), (z0, top), "frame");
        }
        self.piece((-s / 2.0, s / 2.0), (0.0, s), (z0, top), "frame");
        for k in 0..n {
            let (t0, t1) = (TAU * f64::from(k) / f64::from(n), TAU * f64::from(k + 1) / f64::from(n));
            // The quarter at each jamb.
            if ((t0 + t1) / 2.0).cos().abs() > FRAC_PI_4.cos() {
                self.glass(on(r, t0), on(r, t1), (z0, top));
            }
        }
        let ring: Vec<Vec2> = (0..n).map(|k| on(r, TAU * f64::from(k) / f64::from(n))).map(|(x, y)| self.at(x, y)).collect();
        self.scene.brush = of("frame");
        self.scene.prism(&ring, &[], top, z1, self.ink, self.handle);
    }

    fn window(&mut self, op: &OpeningParams, (a, b): Span, z: Span) {
        let (gap, mid) = (self.u(2.0), (z.0 + z.1) / 2.0);
        let mut leaf = |x: Span, handle: Option<f64>| {
            self.sash(x, 0.0, z);
            if let Some(x) = handle {
                let w = self.u(12.0);
                self.piece((x - w, x + w), (0.0, self.u(LEAF_MM + 70.0)), (mid - self.u(60.0), mid + self.u(60.0)), "chrome");
            }
        };
        let inner = STILE_MM / 2.0 / op.units.mm_per_unit;
        match op.style {
            S::DoubleCasement => {
                leaf((a, -gap), None);
                leaf((gap, b), Some(gap + inner));
            }
            S::Casement => leaf((a, b), Some(if op.flip_hand { a + inner } else { b - inner })),
            S::Sliding | S::CentreParting => self.slide((a, b), z),
            _ => self.glass((a, 0.0), (b, 0.0), z),
        }
    }
}

impl Scene {
    /// A door or a window in its wall; a bay is only the hole.
    pub(crate) fn opening(&mut self, op: &OpeningParams, world: &dyn Fn(Vec2) -> Vec2, ink: Ink, handle: Handle) {
        let u = |mm: f64| op.units.to_units(mm);
        let (hw, f) = (u(op.width_mm) / 2.0, u(FRAME_MM));
        let (z0, z1) = (u(op.sill_mm), u(op.sill_mm + op.height_mm));
        if op.kind == OpeningKind::Bay || hw <= f || z1 - z0 <= 2.0 * f {
            return;
        }
        let mid = (u(op.left_mm) + u(op.right_mm)) / 2.0;
        let mut hole = Hole { scene: self, world, mid, mm: op.units.mm_per_unit, ink, handle };
        let door = op.kind != OpeningKind::Window;
        if door && op.style == S::Revolving {
            hole.door(op, (-hw, hw), (z0, z1));
            return;
        }
        for x in [(-hw, -hw + f), (hw - f, hw)] {
            hole.piece(x, (0.0, f), (z0, z1), "frame");
        }
        let within = (-hw + f, hw - f);
        hole.piece(within, (0.0, f), (z1 - f, z1), "frame");
        if door {
            hole.door(op, within, (z0, z1 - f));
        } else {
            hole.piece(within, (0.0, f), (z0, z0 + f), "frame");
            hole.window(op, within, (z0 + f, z1 - f));
        }
    }
}
