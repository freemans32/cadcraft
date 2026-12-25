//! Doors and windows: their frame, leaves of the style the plan says and open as far as it says, and the outer sill of a window.

use std::f64::consts::{FRAC_PI_4, TAU};

use cadcraft_doc::{DoorKind, Frame, Handle, OpeningKind, OpeningParams, OpeningStyle as S, SillKind};
use cadcraft_geom::{Vec2, Vec3};

use crate::finish::{GLASS_FINISH, of};
use crate::scene::{GLASS, Ink, Scene, darker};

/// Face width of a door or window frame, of a glazed leaf's, and the thickness of a leaf, mm.
const FRAME_MM: f64 = 60.0;
const STILE_MM: f64 = 45.0;
const LEAF_MM: f64 = 40.0;
/// How high a door's handle is, mm.
const HANDLE_MM: f64 = 1050.0;
/// A window's frame: its face width and its depth across the wall, as the plan draws them, mm.
const WINDOW_FRAME_MM: (f64, f64) = (50.0, 100.0);
/// How high the outer sill is over the foot of the hole, at the frame and at the face of the wall, and what it falls by beyond, per mm.
const SILL_TOP_MM: (f64, f64) = (30.0, 12.0);
const SILL_FALL: f64 = 0.1;

/// How far its leaves are open in 3D: as far as it says, else shut. The plan draws a door that says nothing open, which is its symbol; here it would
/// leave a hole in every façade.
fn ajar(op: &OpeningParams) -> f64 {
    op.open_deg.unwrap_or(0.0)
}

/// What the frame of an opening looks like: of the material it says, else as a painted one.
fn frame_finish(op: &OpeningParams) -> &'static str {
    match op.thermal.frame {
        None | Some(Frame::Pvc) => "frame",
        Some(Frame::Wood) => "wood",
        // Wood covered with metal shows its metal from the façade.
        Some(Frame::MetalBreak | Frame::Metal | Frame::WoodMetal) => "chrome",
    }
}

/// An opening in its own axes: x along the wall from its middle, y across from the middle of the wall, both drawing units.
struct Hole<'a> {
    scene: &'a mut Scene,
    world: &'a dyn Fn(Vec2) -> Vec2,
    mid: f64,
    mm: f64,
    /// A leaf being drawn: x runs from its hinge and y across it, from this point along these two ways.
    leaf: Option<(Vec2, Vec2, Vec2)>,
    /// The finishes of its frame and of a solid leaf.
    frame: &'static str,
    solid: &'static str,
    ink: Ink,
    handle: Handle,
}

type Span = (f64, f64);

impl Hole<'_> {
    fn u(&self, mm: f64) -> f64 {
        mm / self.mm
    }

    fn at(&self, x: f64, y: f64) -> Vec2 {
        let p = self.leaf.map_or(Vec2::new(x, y), |(o, along, across)| o + along * x + across * y);
        (self.world)(Vec2::new(p.x, self.mid + p.y))
    }

    /// A piece `deep` across the wall about `y`.
    fn piece(&mut self, x: Span, (y, deep): Span, (z0, z1): Span, finish: &str) {
        let (y0, y1) = (y - deep / 2.0, y + deep / 2.0);
        let ring = [(x.0, y0), (x.1, y0), (x.1, y1), (x.0, y1)].map(|(x, y)| self.at(x, y));
        self.scene.brush = of(finish);
        self.scene.prism(&ring, &[], z0, z1, self.ink, self.handle);
    }

    /// A bar along x with the four corners `side` (y, z) for its section.
    fn bar(&mut self, (x0, x1): Span, side: [(f64, f64); 4], finish: &str) {
        let (rgb, h) = (self.ink.face(), self.handle);
        let edge = Ink { rgb: darker(rgb), aci7: false };
        let [a, b] = [x0, x1].map(|x| side.map(|(y, z)| self.at(x, y).to3(z)));
        self.scene.brush = of(finish);
        self.scene.quad(a, rgb, h);
        self.scene.quad(b, rgb, h);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.scene.quad([a[i], a[j], b[j], b[i]], rgb, h);
            for (p, q) in [(a[i], a[j]), (b[i], b[j]), (a[i], b[i])] {
                self.scene.seg(p, q, edge, h);
            }
        }
    }

    /// Draws a leaf of the hole between `x0` and `x1`, its middle at `y` when shut, hinged at one end and open by `deg` towards `out` (1 or −1
    /// across the wall). `draw` gets its length; the hinge is at 0, and the side it opens to at positive y.
    fn hinged(&mut self, (x0, x1): Span, at_end: bool, (y, out): Span, deg: f64, draw: impl FnOnce(&mut Self, f64)) {
        let (half, (sin, cos)) = (self.u(LEAF_MM) / 2.0, deg.to_radians().sin_cos());
        let (hinge, way) = if at_end { (x1, -1.0) } else { (x0, 1.0) };
        let (along, out) = (Vec2::new(way, 0.0), Vec2::new(0.0, out));
        let across = out * cos - along * sin;
        // It turns about its edge on the side it opens to.
        let origin = Vec2::new(hinge, y) + out * half - across * half;
        self.leaf = Some((origin, along * cos + out * sin, across));
        draw(self, x1 - x0);
        self.leaf = None;
    }

    fn glass(&mut self, a: (f64, f64), b: (f64, f64), (z0, z1): Span) {
        let (a, b) = (self.at(a.0, a.1), self.at(b.0, b.1));
        self.scene.brush = GLASS_FINISH;
        self.scene.quad([a.to3(z0), b.to3(z0), b.to3(z1), a.to3(z1)], GLASS, self.handle);
    }

    /// A leaf of glass in its own frame.
    fn sash(&mut self, x: Span, y: f64, z: Span) {
        let (s, deep) = (self.u(STILE_MM), (y, self.u(LEAF_MM)));
        self.piece((x.0, x.0 + s), deep, z, self.frame);
        self.piece((x.1 - s, x.1), deep, z, self.frame);
        self.piece((x.0 + s, x.1 - s), deep, (z.0, z.0 + s), self.frame);
        self.piece((x.0 + s, x.1 - s), deep, (z.1 - s, z.1), self.frame);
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

    /// What shuts a fire door by itself: a box at the top of the leaf by its hinge, on the side it opens to, and its arm.
    fn closer(&mut self, top: f64) {
        let unit = self.mm;
        let u = |mm: f64| mm / unit;
        let (body, arm, face) = ((u(60.0), u(290.0)), (u(10.0), u(200.0)), u(LEAF_MM / 2.0));
        let (box_z, arm_z) = ((top - u(85.0), top - u(30.0)), (top - u(26.0), top - u(18.0)));
        self.piece(body, (face + u(22.0), u(44.0)), box_z, "steel");
        self.piece(arm, (face + u(22.0), u(18.0)), arm_z, "steel");
    }

    /// Leaves that swing: one, its hinge at an end, or two; `side`: where they are across the wall, and the way they open.
    fn swing(&mut self, (a, b): Span, z: Span, op: &OpeningParams, side: Span) {
        let two = op.kind == OpeningKind::DoubleDoor;
        let gap = self.u(2.0);
        let leaves: &[Span] = if two { &[(a, -gap), (gap, b)] } else { &[(a, b)] };
        for &(x0, x1) in leaves {
            let at_end = if two { x0 > 0.0 } else { op.flip_hand };
            self.hinged((x0, x1), at_end, side, ajar(op), |s, len| {
                if op.thermal.door == Some(DoorKind::Glazed) {
                    s.sash((0.0, len), 0.0, z);
                } else {
                    s.piece((0.0, len), (0.0, s.u(LEAF_MM)), z, s.solid);
                }
                if len > s.u(400.0) && z.1 - z.0 > s.u(1300.0) {
                    s.lever(len, -1.0, z.0);
                }
                if op.fire_ei.is_some() && len > s.u(400.0) {
                    s.closer(z.1);
                }
            });
        }
    }

    /// Two leaves of glass past each other, the first run behind the second by `open` percent.
    fn slide(&mut self, (a, b): Span, z: Span, open: f64) {
        let (off, over) = (self.u(LEAF_MM + 6.0) / 2.0, self.u(STILE_MM) / 2.0);
        let run = (b - over) * (open / 100.0).clamp(0.0, 1.0);
        self.sash((a + run, over + run), off, z);
        self.sash((-over, b), -off, z);
    }

    fn door(&mut self, op: &OpeningParams, (a, b): Span, z: Span, side: Span) {
        let leaf = (0.0, self.u(LEAF_MM));
        match op.style {
            S::Sliding => self.slide((a, b), z, ajar(op)),
            S::Pocket => {
                self.piece((a, b), leaf, z, self.solid);
                // A pull let into the leaf, away from the pocket.
                let (w, h) = (self.u(40.0), self.u(80.0));
                let x = if op.flip_hand { b - self.u(90.0) } else { a + self.u(50.0) };
                let mid = z.0 + self.u(HANDLE_MM);
                self.piece((x, x + w), (0.0, self.u(LEAF_MM + 4.0)), (mid - h, mid + h), "chrome");
            }
            S::Folding => {
                let (n, half, fold) = (((b - a) / self.u(400.0)).round().clamp(2.0, 12.0) as usize / 2 * 2, self.u(15.0), self.u(55.0));
                let point = |k: usize| (a + (b - a) * k as f64 / n as f64, if k.is_multiple_of(2) { -fold } else { fold });
                self.scene.brush = of(self.solid);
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
            _ => self.swing((a, b), z, op, side),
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
            self.piece((x - s / 2.0, x + s / 2.0), (y, s), (z0, top), self.frame);
        }
        self.piece((-s / 2.0, s / 2.0), (0.0, s), (z0, top), self.frame);
        for k in 0..n {
            let (t0, t1) = (TAU * f64::from(k) / f64::from(n), TAU * f64::from(k + 1) / f64::from(n));
            // The quarter at each jamb.
            if ((t0 + t1) / 2.0).cos().abs() > FRAC_PI_4.cos() {
                self.glass(on(r, t0), on(r, t1), (z0, top));
            }
        }
        let ring: Vec<Vec2> = (0..n).map(|k| on(r, TAU * f64::from(k) / f64::from(n))).map(|(x, y)| self.at(x, y)).collect();
        self.scene.brush = of(self.frame);
        self.scene.prism(&ring, &[], top, z1, self.ink, self.handle);
    }

    /// The leaves of a window, opening to the side `out` (1 or −1).
    fn window(&mut self, op: &OpeningParams, (a, b): Span, z: Span, out: f64) {
        let (gap, mid) = (self.u(2.0), (z.0 + z.1) / 2.0);
        let mut leaf = |x: Span, at_end: bool, handle: bool| {
            self.hinged(x, at_end, (0.0, out), ajar(op), |s, len| {
                s.sash((0.0, len), 0.0, z);
                if handle {
                    let (x, w) = (len - s.u(STILE_MM / 2.0), s.u(12.0));
                    // On the inside only.
                    let deep = s.u(35.0);
                    s.piece((x - w, x + w), ((s.u(LEAF_MM) + deep) / 2.0, deep), (mid - s.u(60.0), mid + s.u(60.0)), "chrome");
                }
                if op.has_drip() {
                    s.drip((s.u(5.0), len - s.u(5.0)), z.0);
                }
            });
        };
        // What the plan draws with leaves says which: with one, the hinge can be at either end.
        match (op.turns(), op.style) {
            ((true, false), _) => {
                leaf((a, -gap), false, false);
                leaf((gap, b), true, true);
            }
            ((true, true), _) => leaf((a, b), op.flip_hand, true),
            (_, S::Sliding | S::CentreParting) => self.slide((a, b), z, ajar(op)),
            _ => self.glass((a, 0.0), (b, 0.0), z),
        }
    }

    /// The nosing at the foot of a leaf, on its outer side, that throws the rain off the frame.
    fn drip(&mut self, x: Span, foot: f64) {
        let (y, z) = (-self.u(LEAF_MM) / 2.0, |mm: f64| foot + mm / self.mm);
        let nose = y - self.u(28.0);
        self.bar(x, [(y, z(6.0)), (nose, z(2.0)), (nose, z(9.0)), (y, z(38.0))], "frame");
    }

    /// The outer sill, from the frame (`from`) over the foot of the hole and out of the wall's face, and the flashing over it. `half`: half the
    /// hole's width; `out`: the way out of the wall.
    fn sill(&mut self, op: &OpeningParams, half: f64, foot: f64, (from, face): Span, out: f64) {
        let mm = self.mm;
        let u = |v: f64| v / mm;
        let (kind, reach, over) = (op.sill(), u(op.sill_out_mm), u(op.sill_over_mm));
        // Its top, `up` over it, at the frame and beyond the face by `d`.
        let inner = |up: f64| (from, foot + u(SILL_TOP_MM.0 + up));
        let outer = |d: f64, up: f64| (face + out * d, foot + u(SILL_TOP_MM.1 + up) - d * SILL_FALL);
        let (finish, thick) = match kind {
            SillKind::None => ("", 0.0),
            SillKind::Concrete => ("concrete", 50.0),
            SillKind::Stone => ("cutStone", 50.0),
            SillKind::Terracotta => ("terracotta", 25.0),
            SillKind::Brick => ("clay", 65.0),
            SillKind::Aluminium => ("panelGrey", 3.0),
            SillKind::Zinc => ("galvanised", 3.0),
        };
        if kind != SillKind::None {
            let (at_face, edge) = (outer(0.0, 0.0), outer(reach, 0.0));
            let low = edge.1 - u(thick);
            self.bar((-half, half), [inner(0.0), at_face, (face, foot), (from, foot)], finish);
            let sheet = thick < 10.0;
            let under = if sheet { at_face.1 - u(thick) } else { low };
            let long = (-half - over, half + over);
            self.bar(long, [at_face, edge, (edge.0, low), (face, under)], finish);
            if sheet {
                // Folded down at its edge.
                let (y, back) = (edge.0, edge.0 - out * u(thick));
                self.bar(long, [(y, low), (back, low), (back, low - u(35.0)), (y, low - u(35.0))], finish);
            }
            // From one joint to the next, as the plan draws them.
            let step = match kind {
                SillKind::Terracotta => 200.0,
                SillKind::Brick => 70.0,
                _ => 0.0,
            };
            if step > 0.0 {
                self.joints(op.sill_length_mm() / step, half, long, [inner(1.0), outer(0.0, 1.0), outer(reach + u(1.0), 1.0)], low);
            }
        }
        if op.style != S::Skylight && op.flashing_mm > 0.0 {
            let d = u(op.flashing_mm);
            let (x, up, down) = ((-half, half), 6.0, 3.0);
            self.bar(x, [inner(up), outer(0.0, up), outer(0.0, down), inner(down)], "frame");
            self.bar(x, [outer(0.0, up), outer(d, up), outer(d, down), outer(0.0, down)], "frame");
            if d > reach {
                let ((y, z), t) = (outer(d, down), out * u(2.0));
                self.bar(x, [(y, z), (y - t, z), (y - t, z - u(20.0)), (y, z - u(20.0))], "frame");
            }
        }
    }

    /// The mortar between the `n` tiles or bricks of a sill `long`: a line over the top `path` (y, z) and down to `low` in front.
    fn joints(&mut self, n: f64, half: f64, long: Span, [inner, face, edge]: [(f64, f64); 3], low: f64) {
        let (n, w) = (n.round().max(1.0) as u32, self.u(4.0));
        let (rgb, h) = (darker(self.ink.face()), self.handle);
        self.scene.brush = of("concrete");
        for k in 1..n {
            let x = long.0 + (long.1 - long.0) * f64::from(k) / f64::from(n);
            let within = x.abs() + w < half;
            let path = [within.then_some(inner), Some(face), Some(edge), Some((edge.0, low))];
            for pair in path.windows(2) {
                let [Some(p), Some(q)] = pair else { continue };
                let on = |x: f64, (y, z): (f64, f64)| -> Vec3 { self.at(x, y).to3(z) };
                let quad = [on(x - w, *p), on(x + w, *p), on(x + w, *q), on(x - w, *q)];
                self.scene.quad(quad, rgb, h);
            }
        }
    }
}

impl Scene {
    /// A door or a window in its wall; a bay is only the hole.
    pub(crate) fn opening(&mut self, op: &OpeningParams, world: &dyn Fn(Vec2) -> Vec2, ink: Ink, handle: Handle) {
        let u = |mm: f64| op.units.to_units(mm);
        let door = op.kind != OpeningKind::Window;
        let (left, right) = (u(op.left_mm), u(op.right_mm));
        let (f, deep) = if door { (u(FRAME_MM), u(FRAME_MM)) } else { (u(WINDOW_FRAME_MM.0), u(WINDOW_FRAME_MM.1).min(left - right)) };
        let hw = u(op.width_mm) / 2.0;
        let (z0, z1) = (u(op.sill_mm), u(op.sill_mm + op.height_mm));
        if op.kind == OpeningKind::Bay || hw <= f || z1 - z0 <= 2.0 * f {
            return;
        }
        let frame = frame_finish(op);
        let solid = if op.thermal.door == Some(DoorKind::Metal) { "steel" } else { "wood" };
        let mut hole = Hole { scene: self, world, mid: (left + right) / 2.0, mm: op.units.mm_per_unit, leaf: None, frame, solid, ink, handle };
        if door && op.style == S::Revolving {
            hole.door(op, (-hw, hw), (z0, z1), (0.0, 1.0));
            return;
        }
        // The side its leaves open to; those of a door are flush with the wall there.
        let out = if op.flip_side { -1.0 } else { 1.0 };
        let face = (left - right) / 2.0;
        let y = if door && op.turns().0 { out * (face - f / 2.0).max(0.0) } else { 0.0 };
        for x in [(-hw, -hw + f), (hw - f, hw)] {
            hole.piece(x, (y, deep), (z0, z1), frame);
        }
        let within = (-hw + f, hw - f);
        hole.piece(within, (y, deep), (z1 - f, z1), frame);
        if door {
            hole.door(op, within, (z0, z1 - f), (y, out));
        } else {
            hole.piece(within, (0.0, deep), (z0, z0 + f), frame);
            hole.window(op, within, (z0 + f, z1 - f), out);
            hole.sill(op, hw, z0, (-out * deep / 2.0, -out * face), -out);
        }
    }
}
