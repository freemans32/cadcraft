//! Doors and windows: their frame, leaves of the style the plan says and open as far as it says, and the outer sill of a window.

use std::f64::consts::{FRAC_PI_4, TAU};

use cadcraft_doc::{DoorKind, Frame, Handle, OpeningKind, OpeningParams, OpeningStyle as S, ShutterKind, SillKind};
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

/// What can be turned on the joinery itself: a shutter does not give leaves to a fixed window.
fn turns(op: &OpeningParams) -> (bool, bool) {
    OpeningParams { shutter: None, ..op.clone() }.turns()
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
    /// How thick that leaf is, mm.
    thick: f64,
    /// The finishes of its frame and of a solid leaf.
    frame: &'static str,
    solid: &'static str,
    /// An insulated door of a cold room.
    cold: bool,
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
        let (half, (sin, cos)) = (self.u(self.thick) / 2.0, deg.to_radians().sin_cos());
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
        self.piece(bar, (0.0, self.u(self.thick + 60.0 + LEAF_MM)), (z - 10.0 * up, z + 10.0 * up), "chrome");
        self.piece(plate, (0.0, self.u(self.thick + 14.0)), (z - 120.0 * up, z + 80.0 * up), "chrome");
    }

    /// The insulated leaf of a cold room from 0 to `len`, its hinge or back edge at 0: white between dark seals, a stainless plate at its foot
    /// against the trolleys and a long handle each side.
    fn cold_leaf(&mut self, len: f64, y: f64, z: Span, latch: bool) {
        let (t, seal) = (self.u(self.thick), self.u(14.0));
        self.piece((0.0, len), (y, t), z, "frame");
        self.piece((-seal, len + seal), (y, t * 0.6), (z.0, z.1 + seal), "lacquer");
        let edge = self.u(40.0).min(len / 8.0);
        self.piece((edge, len - edge), (y, t + self.u(6.0)), (z.0 + edge, (z.0 + self.u(550.0)).min(z.1)), "steel");
        if latch && len > self.u(400.0) && z.1 - z.0 > self.u(1300.0) {
            let (x, w) = ((len - self.u(150.0), len - self.u(105.0)), self.u(35.0));
            for face in [-1.0, 1.0] {
                self.piece(x, (y + face * (t / 2.0 + self.u(60.0)), w), (z.0 + self.u(850.0), z.0 + self.u(1350.0)), "chrome");
            }
            for foot in [880.0, 1290.0] {
                self.piece(x, (y, t + self.u(120.0)), (z.0 + self.u(foot), z.0 + self.u(foot + 30.0)), "chrome");
            }
        }
    }

    /// The strap hinges of such a leaf, over both faces.
    fn straps(&mut self, len: f64, (z0, z1): Span) {
        let deep = self.u(self.thick + 16.0);
        for foot in [z0 + self.u(280.0), z1 - self.u(340.0)] {
            self.piece((0.0, len.min(self.u(260.0))), (0.0, deep), (foot, foot + self.u(60.0)), "chrome");
        }
    }

    /// The porthole of a door swung through, so that nobody is met behind it.
    fn porthole(&mut self, len: f64, (z0, z1): Span) {
        let (mid, r) = (len / 2.0, self.u(170.0).min(len / 4.0));
        let (low, high) = (z0 + self.u(1350.0), (z0 + self.u(1350.0) + 2.0 * r).min(z1));
        for face in [-1.0, 1.0] {
            let y = face * (self.u(self.thick) / 2.0 + self.u(4.0));
            let rim = self.u(30.0);
            self.piece((mid - r - rim, mid + r + rim), (y - face * self.u(2.0), self.u(4.0)), (low - rim, high + rim), "lacquer");
            self.glass((mid - r, y + face * self.u(2.0)), (mid + r, y + face * self.u(2.0)), (low, high));
        }
    }

    /// What shuts a fire door by itself: a box at the top of the leaf by its hinge, on the side it opens to, and its arm.
    fn closer(&mut self, top: f64) {
        let unit = self.mm;
        let u = |mm: f64| mm / unit;
        let (body, arm, face) = ((u(60.0), u(290.0)), (u(10.0), u(200.0)), u(self.thick / 2.0));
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
                if s.cold {
                    let through = op.style == S::SwingBoth;
                    s.cold_leaf(len, 0.0, z, !through);
                    if through {
                        s.porthole(len, z);
                    } else {
                        s.straps(len, z);
                    }
                } else {
                    if op.thermal.door == Some(DoorKind::Glazed) {
                        s.sash((0.0, len), 0.0, z);
                    } else {
                        s.piece((0.0, len), (0.0, s.u(s.thick)), z, s.solid);
                    }
                    if len > s.u(400.0) && z.1 - z.0 > s.u(1300.0) {
                        s.lever(len, -1.0, z.0);
                    }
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
        let leaf = (0.0, self.u(self.thick));
        match op.style {
            S::SurfaceSliding | S::Strip | S::Roller | S::Sectional | S::SectionalSide | S::TiltingFlush => self.special_door(op, (a, b), z),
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

    /// Slats or panels one over the other between `z0` and `z1`, `pitch` mm each, a narrow joint between two.
    fn slats(&mut self, x: Span, y: Span, (z0, z1): Span, pitch: f64, finish: &str) {
        let n = ((z1 - z0) / self.u(pitch)).ceil().clamp(0.0, 80.0);
        let (step, joint) = ((z1 - z0) / n.max(1.0), self.u(6.0));
        for k in 0..n as usize {
            let low = z0 + step * k as f64;
            self.piece(x, y, (low, (low + step - joint).max(low)), finish);
            self.piece(x, (y.0, y.1 * 0.4), (low + step - joint, low + step), finish);
        }
    }

    /// The doors that are not a plain swinging or sliding leaf. `a` to `b`: inside the frame. Those on a face stand on that of the side the
    /// door says.
    fn special_door(&mut self, op: &OpeningParams, (a, b): Span, (z0, z1): Span) {
        let out = if op.flip_side { -1.0 } else { 1.0 };
        let face = self.u((op.left_mm - op.right_mm) / 2.0);
        let (t, hw) = (self.u(self.thick), self.u(op.width_mm) / 2.0);
        // Across the wall, `d` into the room from that face.
        let y = |d: f64| out * (face + d);
        let on_face = |from: f64| (y(from + t / 2.0), t);
        let open = (ajar(op) / 100.0).clamp(0.0, 1.0);
        let to = if op.flip_hand { 1.0 } else { -1.0 };
        let wide = (-hw - self.u(80.0), hw + self.u(80.0));
        match op.style {
            S::SurfaceSliding => {
                let run = to * 2.0 * hw * open;
                let gap = self.u(10.0);
                if self.cold {
                    // Its latch is at the edge it leads with when it shuts, away from the side it runs to.
                    let (len, mid) = (wide.1 - wide.0, on_face(gap).0);
                    let from = if op.flip_hand { wide.1 + run } else { wide.0 + run };
                    self.leaf = Some((Vec2::new(from, 0.0), Vec2::new(-to, 0.0), Vec2::new(0.0, 1.0)));
                    self.cold_leaf(len, mid, (z0, z1 + self.u(80.0)), true);
                    self.leaf = None;
                } else {
                    self.piece((wide.0 + run, wide.1 + run), on_face(gap), (z0, z1 + self.u(80.0)), self.solid);
                }
                let rail = if op.flip_hand { (wide.0, wide.1 + 2.0 * hw) } else { (wide.0 - 2.0 * hw, wide.1) };
                self.piece(rail, on_face(gap), (z1 + self.u(90.0), z1 + self.u(140.0)), "steel");
                if self.cold {
                    return;
                }
                let x = run - to * (hw - self.u(60.0));
                self.piece((x - self.u(15.0), x + self.u(15.0)), (y(gap + t + self.u(15.0)), self.u(30.0)), (z0 + self.u(900.0), z0 + self.u(1200.0)), "chrome");
            }
            S::Strip => {
                let n = (op.width_mm / 200.0).ceil().clamp(1.0, 100.0);
                let step = (b - a) / n;
                for k in 0..n as usize {
                    let x = a + step * k as f64;
                    // Each strip laps over the next one, one in front and one behind, its edges seen.
                    let y = self.u(if k % 2 == 0 { -12.0 } else { 12.0 });
                    let end = (x + 1.15 * step).min(b);
                    self.glass((x, y), (end, y), (z0 + self.u(20.0), z1));
                    for edge in [x, end - self.u(6.0)] {
                        self.piece((edge, edge + self.u(6.0)), (y, self.u(5.0)), (z0 + self.u(20.0), z1), "pvc");
                    }
                }
                self.piece((a, b), (0.0, self.u(50.0)), (z1 - self.u(60.0), z1), "steel");
            }
            S::Roller => {
                let low = z0 + (z1 - z0) * open;
                self.slats(wide, on_face(0.0), (low, z1), 100.0, "sheet");
                self.piece(wide, (y(self.u(175.0)), self.u(350.0)), (z1, z1 + self.u(350.0)), "sheet");
            }
            S::SectionalSide => {
                // The panels turn the corner and run along the side wall.
                let run = 2.0 * hw * open;
                let (near, far) = (to * hw, -to * hw);
                let rest = far + to * run;
                let x = (near.min(rest), near.max(rest));
                if open < 1.0 {
                    let n = ((x.1 - x.0) / self.u(500.0)).ceil().clamp(1.0, 40.0);
                    let step = (x.1 - x.0) / n;
                    for k in 0..n as usize {
                        let from = x.0 + step * k as f64;
                        self.piece((from + self.u(4.0), from + step - self.u(4.0)), on_face(0.0), (z0, z1), "sheet");
                    }
                }
                if open > 0.0 {
                    let side = (near - to * t / 2.0 - t / 2.0, near - to * t / 2.0 + t / 2.0);
                    self.piece(side, (y(run / 2.0), run), (z0, z1), "sheet");
                }
                self.piece((near - self.u(20.0), near + self.u(20.0)), (y(hw), 2.0 * hw), (z1, z1 + self.u(40.0)), "steel");
            }
            _ => {
                // Up under the ceiling: what is left upright, what runs along the tracks, and the tracks.
                let len = z1 - z0;
                if open < 1.0 {
                    let pitch = if op.style == S::Sectional { 500.0 } else { len * self.mm };
                    self.slats(wide, on_face(0.0), (z0 + len * open, z1), pitch, "sheet");
                }
                if open > 0.0 {
                    let deep = len * open;
                    let from = if op.style == S::Sectional { len - deep } else { t };
                    self.piece(wide, (y(from + deep / 2.0), deep), (z1, z1 + t), "sheet");
                }
                if op.style == S::Sectional {
                    for x in [wide.0, wide.1] {
                        let x = (x - self.u(20.0), x + self.u(20.0));
                        self.piece(x, (y(len / 2.0), len), (z1 + t, z1 + t + self.u(40.0)), "steel");
                        self.piece(x, (y(t + self.u(20.0)), self.u(40.0)), (z0, z1), "steel");
                    }
                }
            }
        }
    }

    /// The shutter of a window or of a door, outside: on the face its leaves do not swing to, open as far as it says (all of it when it says
    /// nothing).
    fn shutter(&mut self, op: &OpeningParams, (z0, z1): Span) {
        use ShutterKind as K;
        let Some(kind) = op.shutter else { return };
        let out = if op.flip_side { 1.0 } else { -1.0 };
        let face = out * self.u((op.left_mm - op.right_mm) / 2.0);
        let (hw, t) = (self.u(op.width_mm) / 2.0, self.u(30.0));
        let open = (op.shutter_open_pct() / 100.0).clamp(0.0, 1.0);
        // Across the wall from `from` to `to` mm out of the middle, or out of the face.
        let span = |a: f64, b: f64| ((a + b) / 2.0, (b - a).abs());
        let mm = self.mm;
        let proud = move |v: f64| face + out * v / mm;
        let box_h = op.shutter_box_height_mm().map_or(0.0, |mm| self.u(mm));
        match kind {
            K::RollerTunnel | K::RollerLintel | K::RollerInside | K::RollerRenovation | K::RollerBlock => {
                let (at, y, z) = match kind {
                    K::RollerTunnel => (out * self.u(60.0), span(0.0, proud(2.0)), (z1, z1 + box_h)),
                    K::RollerLintel => (out * self.u(60.0), span(-face, proud(2.0)), (z1, z1 + box_h)),
                    K::RollerInside => (out * self.u(60.0), span(-face, -face - out * self.u(250.0)), (z1, z1 + box_h)),
                    K::RollerRenovation => (proud(20.0), span(face, proud(180.0)), (z1, z1 + box_h)),
                    // The box on the window takes the top of the hole.
                    _ => (out * self.u(60.0), span(out * self.u(60.0), -out * self.u(140.0)), (z1 - box_h, z1)),
                };
                let over = hw + self.u(50.0);
                self.piece((-over, over), y, z, "frame");
                for x in [-hw, hw] {
                    self.piece((x - self.u(15.0), x + self.u(15.0)), (at, self.u(30.0)), (z0, z.0.min(z1)), "frame");
                }
                let top = z.0.min(z1);
                self.slats((-hw, hw), (at, self.u(14.0)), (z0 + (top - z0) * open, top), 55.0, "frame");
            }
            K::SwingOne | K::SwingTwo => {
                let one = kind == K::SwingOne;
                let thick = std::mem::replace(&mut self.thick, 30.0);
                let leaves: &[(Span, bool)] =
                    if one { &[((-hw, hw), false)] } else { &[((-hw, 0.0), false), ((0.0, hw), true)] };
                for &(x, at_end) in leaves {
                    let at_end = if one { op.flip_hand } else { at_end };
                    self.hinged(x, at_end, (proud(15.0), out), 180.0 * open, |s, len| {
                        s.piece((s.u(3.0), len - s.u(3.0)), (0.0, t), (z0, z1), "wood");
                        for z in [z0 + (z1 - z0) * 0.15, z1 - (z1 - z0) * 0.15] {
                            s.piece((s.u(20.0), len - s.u(20.0)), (0.0, t + s.u(16.0)), (z - s.u(45.0), z + s.u(45.0)), "wood");
                        }
                    });
                }
                self.thick = thick;
            }
            K::Folding => {
                let reach = (hw * (1.0 - open)).max(self.u(80.0).min(hw));
                self.scene.brush = of("wood");
                for end in [-1.0, 1.0] {
                    let x = |k: usize| end * (hw - reach * k as f64 / 4.0);
                    for k in 0..4 {
                        let (p, q) = if k % 2 == 0 { (0.0, 2.0 * t) } else { (2.0 * t, 0.0) };
                        let (p, q) = (face - out * p, face - out * q);
                        let half = self.u(12.0);
                        let ring = [(x(k), p - half), (x(k + 1), q - half), (x(k + 1), q + half), (x(k), p + half)].map(|(x, y)| self.at(x, y));
                        self.scene.prism(&ring, &[], z0, z1, self.ink, self.handle);
                    }
                }
            }
            K::Sliding => {
                for end in [-1.0, 1.0] {
                    let run = end * hw * open;
                    let x = (run.min(end * hw + run), run.max(end * hw + run));
                    self.piece(x, (proud(20.0) + out * t / 2.0, t), (z0, z1), "wood");
                }
                let reach = 2.0 * hw;
                self.piece((-reach, reach), (proud(20.0) + out * t / 2.0, t), (z1, z1 + self.u(40.0)), "steel");
            }
            K::Blind => {
                self.piece((-hw, hw), span(face, proud(100.0)), (z1, z1 + box_h), "panelGrey");
                let low = z0 + (z1 - z0) * open;
                let n = ((z1 - low) / self.u(80.0)).floor().clamp(0.0, 60.0) as usize;
                for k in 0..n {
                    let z = z1 - self.u(80.0) * (k + 1) as f64;
                    self.bar((-hw, hw), [(proud(20.0), z + self.u(50.0)), (proud(90.0), z + self.u(10.0)), (proud(90.0), z + self.u(16.0)), (proud(20.0), z + self.u(56.0))], "panelGrey");
                }
                for x in [-hw, hw] {
                    self.piece((x - self.u(10.0), x + self.u(10.0)), span(proud(45.0), proud(65.0)), (z0, z1), "panelGrey");
                }
            }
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
        match (turns(op), op.style) {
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
    pub(crate) fn opening(&mut self, op: &OpeningParams, in_panels: bool, world: &dyn Fn(Vec2) -> Vec2, ink: Ink, handle: Handle) {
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
        // A door in a wall of cold room panels, or as thick as one of theirs.
        let cold = door && (in_panels || op.leaf_thickness_mm() >= 70.0);
        let mut hole = Hole { scene: self, world, mid: (left + right) / 2.0, mm: op.units.mm_per_unit, leaf: None, thick: if door { op.leaf_thickness_mm() } else { LEAF_MM }, frame, solid, cold, ink, handle };
        if door && op.style == S::Revolving {
            hole.door(op, (-hw, hw), (z0, z1), (0.0, 1.0));
            return;
        }
        // The side its leaves open to; those of a door are flush with the wall there.
        let out = if op.flip_side { -1.0 } else { 1.0 };
        let face = (left - right) / 2.0;
        let y = if door && turns(op).0 && !matches!(op.style, S::SwingBoth | S::Strip) { out * (face - f / 2.0).max(0.0) } else { 0.0 };
        for x in [(-hw, -hw + f), (hw - f, hw)] {
            hole.piece(x, (y, deep), (z0, z1), frame);
        }
        let within = (-hw + f, hw - f);
        hole.piece(within, (y, deep), (z1 - f, z1), frame);
        hole.shutter(op, (z0, z1));
        if door {
            hole.door(op, within, (z0, z1 - f), (y, out));
        } else {
            hole.piece(within, (0.0, deep), (z0, z0 + f), frame);
            hole.window(op, within, (z0 + f, z1 - f), out);
            hole.sill(op, hw, z0, (-out * deep / 2.0, -out * face), -out);
        }
    }
}
