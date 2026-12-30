//! What the equipment of a building looks like: diffusers and grilles, air conditioning units,
//! heat pumps, air handling units, pumps and vessels. Shapes of our own, of the kind each thing
//! is, put together from a few simple solids inside the size the drawing gives it. The front of
//! a unit is −y in its own frame, as its plan has it.

use std::f64::consts::TAU;

use cadcraft_color::Rgb;
use cadcraft_doc::{AccessoryParams, HoodModel, PergolaParams, AhuKind, AhuParams, EquipmentKind, EquipmentParams, Handle, PartKind, PartParams, RadiatorSide, RiserSize, TerminalKind, TerminalModel};
use cadcraft_geom::{Vec2, Vec3};

use crate::finish::{GLASS_FINISH, of};
use crate::mounts::OnPort;
use crate::scene::{GLASS, Ink, Scene, darker};

/// Sides of a round part.
const SIDES: usize = 20;
/// Marks that keep their colour in every style.
const RED: Rgb = Rgb(200, 40, 35);
const YELLOW: Rgb = Rgb(240, 200, 30);
const GREEN: Rgb = Rgb(20, 145, 75);
const LAMP: Rgb = Rgb(255, 250, 225);
/// Lacquered aluminium: a pergola's frame and posts, and its lighter blades.
pub(crate) const ANTHRACITE: Rgb = Rgb(72, 76, 82);
pub(crate) const PALE_ALUMINIUM: Rgb = Rgb(186, 190, 194);

/// What a part is made of.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Of {
    /// Painted sheet, the colour of the object in the drawing's own styles.
    Case,
    Panel,
    Galvanised,
    Steel,
    /// Taps, sinks, handles.
    Chrome,
    Copper,
    /// The fins of a coil.
    Coil,
    /// Openings, grilles seen from outside, plinths.
    Dark,
    /// Ceramic, white plastic, linen.
    White,
    /// White sheet with upright water ways stamped in it.
    Stamped,
    /// Dark sheet.
    Sheet,
    Wood,
    Fabric,
    /// What gives light.
    Lamp,
    Red,
    Yellow,
    Green,
    Glass,
}

#[derive(Clone, Copy)]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}

pub(crate) type Span = (f64, f64);

/// Builds an object's parts in its own frame: x along it, y across (−y the front), z up from its
/// underside, all in mm.
pub(crate) struct Kit<'a> {
    pub scene: &'a mut Scene,
    /// From the object's frame (drawing units, on the plan) to the drawing.
    pub place: &'a dyn Fn(Vec2) -> Vec2,
    /// The height of its underside, mm.
    pub z0: f64,
    pub mm: f64,
    pub ink: Ink,
    pub handle: Handle,
}

impl Kit<'_> {
    pub(crate) fn at(&self, x: f64, y: f64, z: f64) -> Vec3 {
        (self.place)(Vec2::new(x / self.mm, y / self.mm)).to3((self.z0 + z) / self.mm)
    }

    /// Faces of `poly` (convex) made of `m`; `edges`: its outline drawn too.
    pub(crate) fn face(&mut self, poly: &[Vec3], m: Of, edges: bool) {
        let own = self.ink.face();
        let (rgb, finish) = match m {
            Of::Case => (own, of("casing")),
            Of::Panel => (own, of("panelGrey")),
            Of::Galvanised => (own, of("galvanised")),
            Of::Steel => (own, of("steel")),
            Of::Copper => (own, of("copper")),
            Of::Coil => (darker(own), of("coil")),
            Of::Dark => (darker(own), of("dark")),
            Of::White => (own, of("ceramic")),
            Of::Stamped => (own, of("stamped")),
            Of::Sheet => (own, of("sheet")),
            Of::Chrome => (own, of("chrome")),
            Of::Wood => (own, of("wood")),
            Of::Fabric => (own, of("fabric")),
            Of::Lamp => (LAMP, of("lamp")),
            Of::Red => (RED, of("red")),
            Of::Yellow => (YELLOW, of("yellow")),
            Of::Green => (GREEN, of("green")),
            Of::Glass => (GLASS, GLASS_FINISH),
        };
        for k in 1..poly.len().saturating_sub(1) {
            self.scene.paint([poly[0], poly[k], poly[k + 1]], rgb, finish, self.handle);
        }
        if edges {
            let ink = Ink { rgb: darker(own), aci7: false };
            for k in 0..poly.len() {
                self.scene.seg(poly[k], poly[(k + 1) % poly.len()], ink, self.handle);
            }
        }
    }

    /// A box.
    pub(crate) fn block(&mut self, x: Span, y: Span, z: Span, m: Of) {
        self.taper((x, y, z.0), (x, y, z.1), m);
    }

    /// A box whose top is not the size of its bottom.
    pub(crate) fn taper(&mut self, (x0, y0, z0): (Span, Span, f64), (x1, y1, z1): (Span, Span, f64), m: Of) {
        let ring = |s: &Self, x: Span, y: Span, z: f64| [s.at(x.0, y.0, z), s.at(x.1, y.0, z), s.at(x.1, y.1, z), s.at(x.0, y.1, z)];
        let (a, b) = (ring(self, x0, y0, z0), ring(self, x1, y1, z1));
        self.face(&a, m, true);
        self.face(&b, m, true);
        self.sides(&a, &b, m, true);
    }

    /// The faces between two outlines of as many points.
    pub(crate) fn sides(&mut self, a: &[Vec3], b: &[Vec3], m: Of, edges: bool) {
        for k in 0..a.len() {
            let n = (k + 1) % a.len();
            self.face(&[a[k], a[n], b[n], b[k]], m, false);
            if edges {
                let ink = Ink { rgb: darker(self.ink.face()), aci7: false };
                self.scene.seg(a[k], b[k], ink, self.handle);
            }
        }
    }

    /// A circle about (`x`, `y`, `z`), square to `axis`.
    pub(crate) fn circle(&self, (x, y, z): (f64, f64, f64), axis: Axis, r: f64) -> Vec<Vec3> {
        (0..SIDES)
            .map(|k| (k as f64 / SIDES as f64 * TAU).sin_cos())
            .map(|(s, c)| match axis {
                Axis::X => self.at(x, y + c * r, z + s * r),
                Axis::Y => self.at(x + c * r, y, z + s * r),
                Axis::Z => self.at(x + c * r, y + s * r, z),
            })
            .collect()
    }

    /// A round part along `axis` from `from` to `to`, `r0` wide at one end and `r1` at the other; the
    /// middle is `c` (its number along the axis is not looked at).
    pub(crate) fn cone(&mut self, c: (f64, f64, f64), axis: Axis, (from, to): Span, (r0, r1): Span, m: Of, closed: bool) {
        let on = |t: f64| match axis {
            Axis::X => (t, c.1, c.2),
            Axis::Y => (c.0, t, c.2),
            Axis::Z => (c.0, c.1, t),
        };
        let (a, b) = (self.circle(on(from), axis, r0), self.circle(on(to), axis, r1));
        self.sides(&a, &b, m, false);
        if closed {
            self.face(&a, m, true);
            self.face(&b, m, true);
        }
    }

    pub(crate) fn rod(&mut self, c: (f64, f64, f64), axis: Axis, span: Span, r: f64, m: Of) {
        self.cone(c, axis, span, (r, r), m, true);
    }

    /// A fan of radius `r` in its shroud: from `inside` to `out` along `axis`, seen from `out`.
    pub(crate) fn fan(&mut self, c: (f64, f64, f64), axis: Axis, inside: f64, out: f64, r: f64) {
        self.cone(c, axis, (inside, out), (r, r), Of::Case, false);
        let on = |t: f64| match axis {
            Axis::X => (t, c.1, c.2),
            Axis::Y => (c.0, t, c.2),
            Axis::Z => (c.0, c.1, t),
        };
        let back = self.circle(on(inside), axis, r);
        self.face(&back, Of::Dark, false);
        let (rim, lip) = (self.circle(on(out), axis, r), self.circle(on(out), axis, r * 0.94));
        self.sides(&rim, &lip, Of::Case, false);
        self.outline(&rim);
        // Five blades, each turned a little out of the plane, about the hub.
        let blade = |s: &Self, a: f64, q: f64, t: f64| {
            let (sn, cs) = a.sin_cos();
            let (p, h) = (on(inside + (out - inside) * t), r * q);
            match axis {
                Axis::X => s.at(p.0, p.1 + cs * h, p.2 + sn * h),
                Axis::Y => s.at(p.0 + cs * h, p.1, p.2 + sn * h),
                Axis::Z => s.at(p.0 + cs * h, p.1 + sn * h, p.2),
            }
        };
        for k in 0..5 {
            let a = k as f64 / 5.0 * TAU;
            let q =
                [blade(self, a, 0.18, 0.25), blade(self, a + 0.15, 0.90, 0.25), blade(self, a + 0.85, 0.90, 0.7), blade(self, a + 0.75, 0.18, 0.7)];
            self.face(&q, Of::Steel, false);
        }
        let mid = inside + (out - inside) * 0.8;
        self.rod(c, axis, (inside, mid), r * 0.2, Of::Case);
        // The guard: spokes over it, in the plane of the lip.
        for k in 0..8 {
            let (a, w) = (k as f64 / 8.0 * TAU, 0.012);
            let q = [
                blade(self, a - w * 4.0, 0.2, 1.0),
                blade(self, a - w, 0.95, 1.0),
                blade(self, a + w, 0.95, 1.0),
                blade(self, a + w * 4.0, 0.2, 1.0),
            ];
            self.face(&q, Of::Steel, false);
        }
    }

    pub(crate) fn outline(&mut self, ring: &[Vec3]) {
        let ink = Ink { rgb: darker(self.ink.face()), aci7: false };
        for k in 0..ring.len() {
            self.scene.seg(ring[k], ring[(k + 1) % ring.len()], ink, self.handle);
        }
    }

    /// `profile` (y, z), convex, drawn out along x.
    pub(crate) fn along(&mut self, x: Span, profile: &[(f64, f64)], m: Of) {
        let ring = |s: &Self, x: f64| profile.iter().map(|&(y, z)| s.at(x, y, z)).collect::<Vec<_>>();
        let (a, b) = (ring(self, x.0), ring(self, x.1));
        self.face(&a, m, true);
        self.face(&b, m, true);
        self.sides(&a, &b, m, true);
    }

    /// A grille of level blades on an upright face at `y`, looking to −y (or +y when `back`): a dark opening and tilted blades in front of it, `deep` in all.
    pub(crate) fn louvre(&mut self, x: Span, z: Span, y: f64, deep: f64, back: bool, step: f64) {
        let out = if back { -1.0 } else { 1.0 };
        let hole = [
            self.at(x.0, y + out * deep, z.0),
            self.at(x.1, y + out * deep, z.0),
            self.at(x.1, y + out * deep, z.1),
            self.at(x.0, y + out * deep, z.1),
        ];
        self.face(&hole, Of::Dark, true);
        let n = (((z.1 - z.0) / step).round() as usize).clamp(1, 30);
        let pitch = (z.1 - z.0) / n as f64;
        for k in 0..n {
            let low = z.0 + pitch * k as f64;
            let q = [
                self.at(x.0, y, low),
                self.at(x.1, y, low),
                self.at(x.1, y + out * deep * 0.8, low + pitch * 0.62),
                self.at(x.0, y + out * deep * 0.8, low + pitch * 0.62),
            ];
            self.face(&q, Of::Case, true);
        }
    }

    /// Blades along x under a ceiling: a dark opening at `z.1` and blades down to `z.0`.
    pub(crate) fn blades(&mut self, x: Span, y: Span, z: Span, step: f64) {
        let hole = [self.at(x.0, y.0, z.1), self.at(x.1, y.0, z.1), self.at(x.1, y.1, z.1), self.at(x.0, y.1, z.1)];
        self.face(&hole, Of::Dark, true);
        let n = (((y.1 - y.0) / step).round() as usize).clamp(1, 30);
        let pitch = (y.1 - y.0) / n as f64;
        for k in 0..n {
            let a = y.0 + pitch * k as f64;
            let q = [self.at(x.0, a, z.0), self.at(x.1, a, z.0), self.at(x.1, a + pitch * 0.6, z.1), self.at(x.0, a + pitch * 0.6, z.1)];
            self.face(&q, Of::Case, true);
        }
    }

    /// The four sides of a frame round an opening.
    pub(crate) fn frame(&mut self, x: Span, y: Span, z: Span, wide: f64) {
        self.block(x, (y.0, y.0 + wide), z, Of::Case);
        self.block(x, (y.1 - wide, y.1), z, Of::Case);
        self.block((x.0, x.0 + wide), (y.0 + wide, y.1 - wide), z, Of::Case);
        self.block((x.1 - wide, x.1), (y.0 + wide, y.1 - wide), z, Of::Case);
    }

    /// A duct connection of `size` out of an upright side: `axis` X or Y, from `from` to `to`, its middle at `c`.
    pub(crate) fn collar(&mut self, c: (f64, f64, f64), axis: Axis, span: Span, size: RiserSize) {
        let s = (span.0.min(span.1), span.0.max(span.1));
        match size {
            RiserSize::Round { diameter_mm } => {
                // Open, with the bead its duct is pushed over.
                let r = diameter_mm / 2.0;
                self.cone(c, axis, s, (r, r), Of::Galvanised, false);
                let (mid, bead) = ((s.0 + s.1) / 2.0, ((s.1 - s.0) * 0.12).min(12.0));
                self.rod(c, axis, (mid - bead, mid + bead), r + 6.0, Of::Galvanised);
                for t in [s.0, s.1] {
                    let ring = self.circle(if matches!(axis, Axis::X) { (t, c.1, c.2) } else { (c.0, t, c.2) }, axis, r);
                    self.face(&ring, Of::Dark, true);
                }
            }
            RiserSize::Rectangular { width_mm, height_mm } => {
                let (w, z) = (width_mm / 2.0, (c.2 - height_mm / 2.0, c.2 + height_mm / 2.0));
                match axis {
                    Axis::X => self.block(s, (c.1 - w, c.1 + w), z, Of::Galvanised),
                    _ => self.block((c.0 - w, c.0 + w), s, z, Of::Galvanised),
                }
            }
        }
    }

    // ---------- diffusers and grilles ----------

    /// A terminal `tall` high: its face at the ceiling, its neck above.
    pub fn terminal(&mut self, t: &TerminalModel, tall: f64) {
        let (hx, hy) = (t.width_mm / 2.0, t.depth_mm / 2.0);
        let (x, y) = ((-hx, hx), (-hy, hy));
        let neck = (t.neck_mm / 2.0).min(hx.min(hy) * 0.9);
        let up = tall * 0.45;
        match t.kind {
            TerminalKind::SquareCeiling => {
                // Cones one in the other, each hanging a little lower than its opening.
                self.frame(x, y, (0.0, tall * 0.08), hx.min(hy) * 0.10);
                for k in [0.88, 0.64, 0.40] {
                    let (a, b) = (k, k - 0.15);
                    let ring = |s: &Self, k: f64, z: f64| {
                        [s.at(-hx * k, -hy * k, z), s.at(hx * k, -hy * k, z), s.at(hx * k, hy * k, z), s.at(-hx * k, hy * k, z)]
                    };
                    let (low, high) = (ring(self, a, tall * 0.02), ring(self, b, up * 0.9));
                    self.sides(&low, &high, Of::Case, true);
                    self.outline(&low);
                }
                self.block((-hx * 0.16, hx * 0.16), (-hy * 0.16, hy * 0.16), (tall * 0.02, tall * 0.10), Of::Case);
                let ring = |s: &Self, k: f64, z: f64| {
                    [s.at(-hx * k, -hy * k, z), s.at(hx * k, -hy * k, z), s.at(hx * k, hy * k, z), s.at(-hx * k, hy * k, z)]
                };
                let (low, high) = (ring(self, 0.95, tall * 0.08), ring(self, 0.9, up));
                self.sides(&low, &high, Of::Galvanised, true);
                self.taper(((-hx * 0.9, hx * 0.9), (-hy * 0.9, hy * 0.9), up), ((-neck, neck), (-neck, neck), up * 1.5), Of::Galvanised);
                self.rod((0.0, 0.0, 0.0), Axis::Z, (up * 1.5, tall), neck, Of::Galvanised);
            }
            TerminalKind::Round | TerminalKind::Extract => {
                let r = hx.min(hy);
                self.cone((0.0, 0.0, 0.0), Axis::Z, (0.0, tall * 0.12), (r * 0.86, r), Of::Case, false);
                let rings: &[f64] = if t.kind == TerminalKind::Round { &[0.84, 0.60, 0.36] } else { &[0.84] };
                for k in rings {
                    self.cone((0.0, 0.0, 0.0), Axis::Z, (tall * 0.02, up * 0.9), (r * k, r * (k - 0.16)), Of::Case, false);
                }
                // The middle: a small plate, or an extract valve's large rounded disc.
                let disc = if t.kind == TerminalKind::Round { 0.16 } else { 0.55 };
                self.cone((0.0, 0.0, 0.0), Axis::Z, (0.0, tall * 0.14), (r * disc * 0.7, r * disc), Of::Case, true);
                self.cone((0.0, 0.0, 0.0), Axis::Z, (tall * 0.12, up), (r, r), Of::Galvanised, false);
                let back = self.circle((0.0, 0.0, up * 0.95), Axis::Z, r);
                self.face(&back, Of::Dark, false);
                let top = self.circle((0.0, 0.0, up), Axis::Z, r);
                self.face(&top, Of::Galvanised, true);
                self.rod((0.0, 0.0, 0.0), Axis::Z, (up, tall), neck.min(r * 0.95), Of::Galvanised);
            }
            TerminalKind::Swirl => self.swirl(t, tall),
            TerminalKind::Transfer => self.transfer(t),
            TerminalKind::Rectangular | TerminalKind::Louvre => {
                let w = (hx.min(hy) * 0.14).clamp(8.0, 40.0);
                self.frame(x, y, (0.0, tall * 0.12), w);
                self.blades(
                    (-hx + w, hx - w),
                    (-hy + w, hy - w),
                    (tall * 0.01, tall * 0.11),
                    if t.kind == TerminalKind::Louvre { 60.0 } else { 28.0 },
                );
                self.block((-hx + w * 0.6, hx - w * 0.6), (-hy + w * 0.6, hy - w * 0.6), (tall * 0.12, tall), Of::Galvanised);
            }
            TerminalKind::Linear => {
                let n = f64::from(t.slots.max(1));
                let (pitch, bar) = (2.0 * hy / (n + 0.4), 2.0 * hy / (n + 0.4) * 0.4);
                for k in 0..=t.slots.max(1) {
                    let a = -hy + pitch * f64::from(k);
                    self.block(x, (a, (a + bar).min(hy)), (0.0, tall * 0.25), Of::Case);
                }
                self.block(x, (-hy * 0.98, hy * 0.98), (tall * 0.25, tall * 0.30), Of::Dark);
                self.block((-hx, hx), (-hy * 0.9, hy * 0.9), (tall * 0.30, tall), Of::Galvanised);
            }
        }
        // A connection wider than the face takes a plenum box as wide as it, over the ceiling.
        let box_half = t.neck_mm * 0.54;
        if matches!(t.kind, TerminalKind::Rectangular | TerminalKind::Linear) && box_half > hx.min(hy) {
            self.block((-hx.max(box_half), hx.max(box_half)), (-hy.max(box_half), hy.max(box_half)), (tall * 0.6, tall), Of::Galvanised);
        }
    }

    /// A swirl diffuser: a plate with slots all round, a tilted vane in each, its plenum box and its neck over it.
    fn swirl(&mut self, t: &TerminalModel, tall: f64) {
        let (hx, hy) = (t.width_mm / 2.0, t.width_mm / 2.0);
        let (x, y, r) = ((-hx, hx), (-hy, hy), hx.min(hy));
        self.block(x, y, (tall * 0.04, tall * 0.10), Of::Case);
        let n = ((r / 14.0).round() as u32).clamp(12, 28);
        let at = |s: &Self, a: f64, k: f64, z: f64| s.at(a.cos() * r * k, a.sin() * r * k, tall * z);
        for k in 0..n {
            let a = f64::from(k) * TAU / f64::from(n);
            // Wider away from the middle; each slot turned from the radius, as its air is.
            let (d, turn) = (TAU / f64::from(n) * 0.32, 0.22);
            let slot = [at(self, a - d, 0.34, 0.035), at(self, a + d, 0.34, 0.035), at(self, a + turn + d, 0.90, 0.035), at(self, a + turn - d, 0.90, 0.035)];
            self.face(&slot, Of::Dark, false);
            let vane = [at(self, a - d, 0.36, 0.03), at(self, a, 0.36, 0.0), at(self, a + turn, 0.88, 0.0), at(self, a + turn - d, 0.88, 0.03)];
            self.face(&vane, Of::Case, true);
        }
        self.cone((0.0, 0.0, 0.0), Axis::Z, (0.0, tall * 0.04), (r * 0.10, r * 0.14), Of::Case, true);
        let neck = (t.neck_mm / 2.0).min(r * 0.9);
        self.block((-hx * 0.94, hx * 0.94), (-hy * 0.94, hy * 0.94), (tall * 0.10, tall * 0.8), Of::Galvanised);
        self.rod((0.0, 0.0, 0.0), Axis::Z, (tall * 0.8, tall), neck, Of::Galvanised);
    }

    /// A transfer grille, upright in its door or its wall: a frame and its blades on each side.
    fn transfer(&mut self, t: &TerminalModel) {
        /// Through a door leaf and out of it on both sides, mm.
        const HALF: f64 = 28.0;
        let (hx, h) = (t.width_mm / 2.0, t.depth_mm);
        let w = (h * 0.12).clamp(10.0, 25.0);
        self.block((-hx + w, hx - w), (-HALF * 0.5, HALF * 0.5), (w, h - w), Of::Dark);
        for (x, z) in [((-hx, hx), (0.0, w)), ((-hx, hx), (h - w, h)), ((-hx, -hx + w), (w, h - w)), ((hx - w, hx), (w, h - w))] {
            self.block(x, (-HALF, HALF), z, Of::Case);
        }
        for (y, back) in [(-HALF * 0.9, false), (HALF * 0.9, true)] {
            self.louvre((-hx + w, hx - w), (w, h - w), y, HALF * 0.4, back, 22.0);
        }
    }

    // ---------- outdoors ----------

    /// A pergola: posts, the frame and the beams between its bays, and the blades turned as they are set; open, the sky shows between them.
    pub(crate) fn pergola(&mut self, p: &PergolaParams) {
        let (w, d, post, half) = (p.width_mm, p.depth_mm, p.post_mm, p.post_mm / 2.0);
        let (top, under) = (p.height_mm, p.height_mm - p.beam_mm);
        self.ink = Ink { rgb: ANTHRACITE, aci7: false };
        for c in p.posts() {
            self.block((c.x - half, c.x + half), (c.y - half, c.y + half), (0.0, under), Of::Dark);
        }
        for y in [(0.0, post), (d - post, d)] {
            self.block((0.0, w), y, (under, top), Of::Dark);
        }
        let n = p.bays();
        for k in 0..=n {
            let x = (w - post) * k as f64 / n as f64;
            self.block((x, x + post), (post, d - post), (under, top), Of::Dark);
        }
        self.ink = Ink { rgb: PALE_ALUMINIUM, aci7: false };
        let axes = p.blade_axes();
        // Closed, each reaches the next: a full roof.
        let step = (d - 2.0 * post) / axes.len().max(1) as f64;
        let (wide, thick, middle) = (p.blade_mm.max(step) / 2.0, 15.0, (under + top) / 2.0);
        let (s, c) = p.blade_deg.to_radians().sin_cos();
        for y in axes {
            let at = |a: f64, b: f64| (y + a * c - b * s, middle + a * s + b * c);
            let profile = [at(-wide, -thick), at(wide, -thick), at(wide, thick), at(-wide, thick)];
            for x in p.blade_spans() {
                self.along(x, &profile, Of::Panel);
                // Its gutter along one edge: what tells the blades apart.
                self.along(x, &[at(wide - 22.0, thick), at(wide, thick), at(wide, thick + 3.0), at(wide - 22.0, thick + 3.0)], Of::Dark);
            }
        }
    }

    // ---------- air conditioning, heat pumps, racks ----------

    /// A low box blowing forward: its fans on the front, one over the other on a tall one.
    fn front_blowing(&mut self, q: &EquipmentParams, (hx, hy, h): (f64, f64, f64)) {
        use EquipmentKind as K;
        let (x, y) = ((-hx, hx), (-hy, hy));
        let foot = h * 0.05;
        self.feet(x, y, foot);
        let face = -hy + hy * 0.12;
        self.block(x, (face, hy), (foot, h), Of::Case);
        self.louvre((-hx * 0.92, hx * 0.92), (foot + h * 0.06, h * 0.94), hy, 1.0, true, 1e9);
        let n = q.fans.max(1) as usize;
        let stacked = n > 1 && h > q.length_mm * 0.9;
        let (cols, rows) = if stacked { (1, n) } else { (n, 1) };
        // The room to the right of the fans holds the compressor and the connections.
        let (wide, high) = (2.0 * hx * 0.76, h * 0.92 - foot);
        let r = 0.45 * (wide / cols as f64).min(high / rows as f64);
        for k in 0..n {
            let (col, row) = if stacked { (0, k) } else { (k, 0) };
            let cx = -hx + 2.0 * hx * 0.02 + (col as f64 + 0.5) * wide / cols as f64;
            let cz = foot + h * 0.03 + (row as f64 + 0.5) * high / rows as f64;
            self.fan((cx, 0.0, cz), Axis::Y, face - 1.0, -hy, r);
            // A VRF's fans are behind flat guard bars.
            if q.kind == K::VrfOutdoor {
                for i in -2..=2 {
                    let z = cz + f64::from(i) * r * 0.36;
                    self.block((cx - r, cx + r), (-hy - 4.0, -hy), (z - 4.0, z + 4.0), Of::Dark);
                }
            }
        }
        // Its service door: the full height on a VRF, which also has a cap and a base band; half of it on a split.
        let door = if q.kind == K::VrfOutdoor {
            self.block(x, (face - 14.0, hy), (h * 0.965, h), Of::Case);
            self.block(x, (face - 14.0, face), (foot, foot + h * 0.05), Of::Case);
            0.95
        } else {
            0.45
        };
        self.block((hx * 0.62, hx * 0.98), (face - 6.0, face), (foot + h * 0.05, h * door), Of::Case);
        if q.kind == K::HeatPumpMonobloc {
            self.water_stubs((hx, hy, h));
        }
    }

    pub fn equipment(&mut self, q: &EquipmentParams) {
        use EquipmentKind as K;
        if let Some(c) = &q.water {
            self.fan_coil(q, c);
        }
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let (x, y) = ((-hx, hx), (-hy, hy));
        match q.kind {
            K::Chiller => self.chiller(q),
            K::VrfOutdoor if q.width_mm >= 600.0 => {
                // A tall cabinet: coils behind and on the sides, panels in front, the fans on top.
                let (foot, deck) = (h * 0.05, h * 0.92);
                self.feet(x, y, foot);
                self.block((-hx + 25.0, hx - 25.0), (-hy + 25.0, hy - 25.0), (foot, deck * 0.98), Of::Coil);
                self.corners(x, y, (foot, deck), 45.0);
                self.block(x, (-hy, -hy + 40.0), (foot, h * 0.46), Of::Case);
                self.block(x, (-hy, -hy + 40.0), (h * 0.47, h * 0.60), Of::Case);
                self.block(x, y, (foot, h * 0.09), Of::Case);
                self.block(x, y, (deck * 0.94, deck), Of::Case);
                for (c, r) in fans(q, 1) {
                    self.fan((c.x, c.y, 0.0), Axis::Z, deck, h, r);
                }
            }
            // A narrow VRF unit blows forward too, the compact one and the tall one with two fans.
            K::VrfOutdoor | K::SplitOutdoor | K::HeatPumpSplit | K::HeatPumpMonobloc | K::CondensingUnit => {
                self.front_blowing(q, (hx, hy, h));
            }
            K::UnitCooler => self.unit_cooler(q),
            K::Cassette => {
                let panel = (h * 0.12).clamp(20.0, 45.0);
                self.block((-hx * 0.9, hx * 0.9), (-hy * 0.9, hy * 0.9), (panel, h), Of::Galvanised);
                self.block(x, y, (panel * 0.3, panel), Of::Case);
                // Under it, the return grille in the middle and an outlet with its flap along each side.
                let g = hx.min(hy) * 0.52;
                self.blades((-g, g), (-g, g), (0.0, panel * 0.29), 30.0);
                self.frame((-g * 1.06, g * 1.06), (-g * 1.06, g * 1.06), (0.0, panel * 0.3), g * 0.06);
                let (a, b, c) = (0.72, 0.84, 0.62);
                for s in [-1.0, 1.0] {
                    let side = |lo: f64, hi: f64, half: f64| ((s * lo * half).min(s * hi * half), (s * lo * half).max(s * hi * half));
                    self.block((-hx * c, hx * c), side(a, b, hy), (panel * 0.1, panel * 0.3), Of::Dark);
                    self.block(side(a, b, hx), (-hy * c, hy * c), (panel * 0.1, panel * 0.3), Of::Dark);
                    self.block((-hx * c, hx * c), side(b, b + 0.03, hy), (0.0, panel * 0.3), Of::Case);
                    self.block(side(b, b + 0.03, hx), (-hy * c, hy * c), (0.0, panel * 0.3), Of::Case);
                }
            }
            K::Ducted | K::Dehumidifier => {
                self.block(x, y, (0.0, h), if q.kind == K::Ducted { Of::Galvanised } else { Of::Case });
                let plenum = if q.kind.takes_ducts() { q.plenum_mm } else { 0.0 };
                if plenum > 0.0 {
                    self.block((-hx * 0.98, hx * 0.98), (hy, hy + plenum), (h * 0.06, h * 0.94), Of::Galvanised);
                    self.block((-hx * 0.98, hx * 0.98), (-hy - plenum, -hy), (h * 0.06, h * 0.94), Of::Galvanised);
                }
                let (face, out) = (hy + plenum, 0.24 * hx.min(hy));
                for p in &q.air_ports {
                    let s = if p.inlet { 1.0 } else { -1.0 };
                    self.collar((p.along_mm, 0.0, h / 2.0), Axis::Y, (s * face, s * (face + out)), p.size);
                }
                if q.air_ports.is_empty() {
                    self.block((-hx * 0.4, hx * 0.4), (-face - out, -face), (h * 0.2, h * 0.8), Of::Galvanised);
                    self.block((-hx * 0.55, hx * 0.55), (face, face + out), (h * 0.2, h * 0.8), Of::Galvanised);
                }
                // The service panel under it, and the electrical box on its end: the other one when its water comes in there.
                let end = if q.water.is_some() { (-hx - 60.0, -hx) } else { (hx, hx + 60.0) };
                self.block((-hx * 0.6, hx * 0.35), (-hy * 0.7, hy * 0.7), (-2.0, 0.0), Of::Case);
                self.block(end, (-hy * 0.5, hy * 0.3), (h * 0.2, h * 0.8), Of::Case);
            }
            K::WallUnit | K::DehumidifierWall => {
                let p = [
                    (hy, 0.0),
                    (hy, h),
                    (-hy * 0.45, h),
                    (-hy * 0.88, h * 0.90),
                    (-hy, h * 0.70),
                    (-hy, h * 0.36),
                    (-hy * 0.80, h * 0.16),
                    (-hy * 0.10, 0.0),
                ];
                self.along(x, &p, Of::Case);
                // The outlet and its flap, low on the front; the intake on top.
                let slot = [(-hy * 1.0, h * 0.34), (-hy * 0.82, h * 0.15), (-hy * 0.80, h * 0.17), (-hy * 0.97, h * 0.36)];
                self.along((-hx * 0.86, hx * 0.86), &slot, Of::Dark);
                let (a, b) = (self.at(-hx * 0.84, -hy * 0.99, h * 0.22), self.at(hx * 0.84, -hy * 0.99, h * 0.22));
                let (c, d) = (self.at(hx * 0.84, -hy * 0.70, h * 0.10), self.at(-hx * 0.84, -hy * 0.70, h * 0.10));
                self.face(&[a, b, c, d], Of::Case, true);
                self.block((-hx * 0.86, hx * 0.86), (-hy * 0.3, hy * 0.7), (h - 1.0, h), Of::Dark);
            }
            K::CeilingUnit => {
                // Thin, its front lifted: air in from below at the back, out along the front.
                let p = [(hy, h * 0.10), (hy, h), (-hy * 0.80, h), (-hy, h * 0.80), (-hy, h * 0.52), (-hy * 0.35, 0.06 * h)];
                self.along(x, &p, Of::Case);
                self.along((-hx * 0.88, hx * 0.88), &[(-hy, h * 0.56), (-hy, h * 0.78), (-hy * 0.99, h * 0.78), (-hy * 0.99, h * 0.56)], Of::Dark);
                self.blades((-hx * 0.85, hx * 0.85), (-hy * 0.25, hy * 0.85), (0.0, h * 0.06), 35.0);
            }
            K::FloorUnit => {
                self.block((-hx * 0.96, hx * 0.96), (-hy * 0.8, hy), (0.0, h * 0.10), Of::Dark);
                self.block(x, y, (h * 0.10, h * 0.97), Of::Case);
                self.block((-hx * 0.98, hx * 0.98), (-hy - 0.5, -hy), (h * 0.16, h * 0.78), Of::Case);
                self.block((-hx * 0.85, hx * 0.85), (-hy * 0.6, hy * 0.5), (h * 0.97, h * 0.975), Of::Dark);
                let n = 7;
                for k in 0..n {
                    let a = -hy * 0.6 + 1.1 * hy * k as f64 / f64::from(n);
                    self.block((-hx * 0.85, hx * 0.85), (a, a + hy * 0.05), (h * 0.975, h), Of::Case);
                }
            }
            K::ServerCooler | K::FloorRack | K::WallRack => {
                let foot = if q.kind == K::WallRack { 0.0 } else { h * 0.03 };
                if foot > 0.0 {
                    self.block((-hx * 0.94, hx * 0.94), (-hy * 0.94, hy * 0.94), (0.0, foot), Of::Dark);
                }
                self.block(x, (-hy + 30.0, hy), (foot, h), Of::Steel);
                // The door: a perforated sheet in its frame, or a window on the equipment.
                let (a, b, z) = (hx * 0.90, h - 40.0_f64.min(h * 0.08), (foot + 40.0_f64.min(h * 0.08), h));
                self.block(x, (-hy, -hy + 30.0), (foot, z.0), Of::Dark);
                self.block(x, (-hy, -hy + 30.0), (b, h), Of::Dark);
                self.block((-hx, -a), (-hy, -hy + 30.0), (z.0, b), Of::Dark);
                self.block((a, hx), (-hy, -hy + 30.0), (z.0, b), Of::Dark);
                if q.kind == K::ServerCooler {
                    self.block((-a, a), (-hy + 8.0, -hy + 29.0), (z.0, b), Of::Coil);
                } else {
                    let n = ((b - z.0) / 133.0).floor().clamp(1.0, 20.0) as usize;
                    let step = (b - z.0) / n as f64;
                    for k in 0..n {
                        let low = z.0 + step * k as f64;
                        // A patch panel and its ports, a switch and its lights, a server.
                        self.block((-a, a), (-hy + 22.0, -hy + 29.0), (low, low + step * 0.9), if k % 3 == 1 { Of::Panel } else { Of::Dark });
                        let (r, m) = if k % 3 == 1 { (9.0, Of::Dark) } else { (4.0, Of::Green) };
                        for p in 0..if k % 3 == 2 { 2 } else { 12 } {
                            let (x, z) = (-a * 0.86 + 1.72 * a * (f64::from(p) + 0.5) / 12.0, low + step * 0.45);
                            self.block((x - r, x + r), (-hy + 20.0, -hy + 22.0), (z - r, z + r), m);
                        }
                    }
                    let pane = [self.at(-a, -hy + 5.0, z.0), self.at(a, -hy + 5.0, z.0), self.at(a, -hy + 5.0, b), self.at(-a, -hy + 5.0, b)];
                    self.face(&pane, Of::Glass, false);
                }
                self.block((a * 0.92, a * 0.97), (-hy - 12.0, -hy), (h * 0.45, h * 0.55), Of::Steel);
            }
            K::Radiator | K::TowelRail | K::ElectricTowelRail | K::ColumnRadiator => self.radiator(q),
            K::RadiantPanel | K::Convector | K::UnitHeater | K::AirCurtain => self.heater(q),
            K::Manifold => self.manifold(q),
            K::HydroWall | K::HydroFloor => {
                let low = if q.kind == K::HydroWall { h * 0.05 } else { h * 0.03 };
                if q.kind == K::HydroWall {
                    for k in 0..4 {
                        self.rod(((-0.6 + 0.4 * f64::from(k)) * hx, -0.2 * hy, 0.0), Axis::Z, (0.0, low), 0.09 * hx.min(hy), Of::Copper);
                    }
                } else {
                    self.block((-hx * 0.94, hx * 0.94), (-hy * 0.9, hy * 0.94), (0.0, low), Of::Dark);
                }
                self.block(x, (-hy + 12.0, hy), (low, h), Of::Case);
                // The front in one or two panels, the display on the upper one.
                let split = if q.kind == K::HydroWall { h * 0.30 } else { h * 0.62 };
                self.block((-hx * 0.985, hx * 0.985), (-hy, -hy + 12.0), (low + 4.0, split - 4.0), Of::Case);
                self.block((-hx * 0.985, hx * 0.985), (-hy, -hy + 12.0), (split + 4.0, h - 4.0), Of::Case);
                let (cz, r) = (split + (h - split) * 0.55, hx * 0.24);
                self.block((-r, r), (-hy - 3.0, -hy), (cz - r * 0.45, cz + r * 0.45), Of::Dark);
            }
        }
    }

    /// The unit cooler of a cold room, under its ceiling: the coil behind, the fans blowing out in front, the drip tray below.
    fn unit_cooler(&mut self, q: &EquipmentParams) {
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let (front, tray) = (-hy * 0.82, h * 0.12);
        self.block((-hx * 0.96, hx * 0.96), (front, hy * 0.96), (tray, h * 0.96), Of::Coil);
        for x in [(-hx, -hx * 0.96), (hx * 0.96, hx)] {
            self.block(x, (front, hy), (tray, h), Of::Case);
        }
        self.block((-hx, hx), (front, hy), (h * 0.96, h), Of::Case);
        // The front, and a fan in its ring for each it has.
        self.block((-hx * 0.96, hx * 0.96), (front, front + hy * 0.06), (tray, h * 0.96), Of::Case);
        let (n, high) = (q.fans.clamp(1, 16), h * 0.96 - tray);
        let wide = 2.0 * hx * 0.94 / f64::from(n);
        for k in 0..n {
            let x = -hx * 0.94 + wide * (f64::from(k) + 0.5);
            self.fan((x, 0.0, tray + high / 2.0), Axis::Y, front - 1.0, -hy, 0.45 * wide.min(high));
        }
        // Lower at the back, where it lets out.
        self.along((-hx, hx), &[(front, tray), (hy, tray), (hy, 0.0), (hy * 0.7, 0.0), (front, tray * 0.6)], Of::Case);
    }

    /// A radiator, its back (+y) to the wall: steel panels with fins between them, a towel rail or columns; its valves, and the pipes that go into the wall.
    fn radiator(&mut self, q: &EquipmentParams) {
        use EquipmentKind as K;
        /// Between the back of a radiator and its wall, mm: as RADIATORS puts them.
        const BEHIND: f64 = 40.0;
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let wall = hy + BEHIND;
        match q.kind {
            K::TowelRail | K::ElectricTowelRail => {
                let r = (h * 0.02).clamp(8.0, 18.0).min(hx * 0.2);
                for x in [-hx + r, hx - r] {
                    self.rod((x, 0.0, 0.0), Axis::Z, (0.0, h), r, Of::White);
                    for z in [h * 0.12, h * 0.88] {
                        self.rod((x, 0.0, z), Axis::Y, (0.0, wall), r * 0.5, Of::White);
                    }
                }
                // The bars, by groups with room for a towel between them.
                let n = ((h / 70.0).round() as usize).clamp(4, 30);
                for k in (0..n).filter(|k| k % 6 != 5) {
                    let z = r * 2.0 + (h - 4.0 * r) * k as f64 / (n - 1) as f64;
                    self.rod((0.0, -r * 0.6, z), Axis::X, (-hx + r, hx - r), r * 0.7, Of::White);
                }
                if q.kind == K::ElectricTowelRail {
                    // Its heater and its control, at the foot of the right upright.
                    self.block((hx - r * 2.5, hx + r * 0.5), (-r * 1.6, r * 1.6), (-90.0, 0.0), Of::White);
                    self.block((hx - r * 2.0, hx), (-r * 1.6 - 2.0, -r * 1.6), (-60.0, -25.0), Of::Dark);
                }
            }
            K::ColumnRadiator => {
                // Elements side by side, each of columns between a round top and a round foot.
                let n = ((2.0 * hx / 60.0).round() as usize).clamp(2, 40);
                let step = 2.0 * hx / n as f64;
                let rows = ((2.0 * hy / 45.0).round() as usize).clamp(2, 4);
                let (r, bar) = ((hy / rows as f64 * 0.62).min(step * 0.42), (h * 0.09).min(50.0));
                for k in 0..n {
                    let x = -hx + step * (k as f64 + 0.5);
                    for z in [0.0, h - bar] {
                        self.block((x - step * 0.45, x + step * 0.45), (-hy, hy), (z, z + bar), Of::White);
                    }
                    for c in 0..rows {
                        let y = -hy + 2.0 * hy * (c as f64 + 0.5) / rows as f64;
                        self.block((x - r, x + r), (y - r, y + r), (bar, h - bar), Of::White);
                    }
                }
            }
            _ => {
                // One panel, two, or three by its thickness, the first to the room.
                let sheet = (hy * 0.4).min(14.0);
                let n = if q.width_mm < 65.0 { 1 } else if q.width_mm < 130.0 { 2 } else { 3 };
                for k in 0..n {
                    let y = -hy + if n > 1 { (2.0 * hy - sheet) * k as f64 / (n - 1) as f64 } else { 0.0 };
                    self.block((-hx, hx), (y, y + sheet), (0.0, h), Of::White);
                }
                self.block((-hx + 15.0, hx - 15.0), (-hy + sheet, hy - if n > 1 { sheet } else { 0.0 }), (h * 0.06, h * 0.95), Of::Coil);
                // The water ways stamped in the front, the grille over the fins, the closed ends.
                self.block((-hx + 20.0, hx - 20.0), (-hy - 5.0, -hy), (h * 0.07, h * 0.93), Of::Stamped);
                if n > 1 {
                    self.block((-hx, hx), (-hy + sheet, hy - sheet), (h - 4.0, h - 2.0), Of::Dark);
                    let bars = ((2.0 * hx / 40.0).round() as usize).clamp(4, 80);
                    for k in 0..=bars {
                        let x = -hx + 4.0 + (2.0 * hx - 8.0) * k as f64 / bars as f64;
                        self.block((x - 4.0, x + 4.0), (-hy + sheet, hy - sheet), (h - 2.0, h), Of::White);
                    }
                    for x in [-hx, hx - 2.0] {
                        self.block((x, x + 2.0), (-hy + sheet, hy - sheet), (0.0, h), Of::White);
                    }
                }
                for x in [-hx * 0.7, hx * 0.7] {
                    self.block((x - 15.0, x + 15.0), (hy, wall), (h * 0.1, h * 0.9), Of::Steel);
                }
            }
        }
        let Some(fit) = q.radiator else { return };
        // Seen from the room, its left is −x. The flow on top with the thermostat, the return below; both at the bottom in the middle otherwise.
        let r = 9.0;
        let (flow, back) = match fit.side {
            RadiatorSide::Below => ((-fit.centres_mm.min(hx) / 2.0, -30.0), (fit.centres_mm.min(hx) / 2.0, -30.0)),
            side => {
                let x = if side == RadiatorSide::Left { -hx - 30.0 } else { hx + 30.0 };
                let half = fit.centres_mm.min(h - 20.0).max(20.0) / 2.0;
                ((x, h / 2.0 + half), (x, h / 2.0 - half))
            }
        };
        for (x, z) in [flow, back] {
            if fit.side == RadiatorSide::Below {
                self.rod((x, 0.0, 0.0), Axis::Z, (z, 0.0), r, Of::Chrome);
            } else {
                self.rod((0.0, 0.0, z), Axis::X, if x < 0.0 { (x, -hx) } else { (hx, x) }, r, Of::Chrome);
            }
            self.rod((x, 0.0, z), Axis::Y, (-r * 1.5, wall), r, Of::Chrome);
        }
        if fit.valve {
            self.cone((flow.0, 0.0, flow.1), Axis::Y, (-hy - 55.0, -r), (19.0, 23.0), Of::White, true);
        }
    }

    /// An air-cooled chiller or heat pump: a skid, coils along both sides, the control cabinet at one
    /// end, and the fans over a deck.
    fn chiller(&mut self, q: &EquipmentParams) {
        let (hx, hy, h) = (q.length_mm / 2.0, q.width_mm / 2.0, q.height_mm);
        let (skid, deck) = (h * 0.07, h * 0.86);
        self.block((-hx, hx), (-hy, -hy * 0.86), (0.0, skid), Of::Steel);
        self.block((-hx, hx), (hy * 0.86, hy), (0.0, skid), Of::Steel);
        let cab = (hx * 0.24).min(700.0);
        self.block((-hx, -hx + cab), (-hy, hy), (skid, deck), Of::Case);
        for y in [-0.48, 0.48] {
            self.block((-hx - 0.1, -hx + 1.0), ((y - 0.46) * hy, (y + 0.46) * hy), (skid + h * 0.03, deck - h * 0.03), Of::Panel);
        }
        self.block((-hx - 3.0, -hx), (hy * 0.2, hy * 0.5), (h * 0.55, h * 0.65), Of::Dark);
        // The coils, between posts at each fan's bay, over a panel hiding the compressors.
        let row = fans(q, 1).len().div_ceil(if two_rows(q) { 2 } else { 1 }).max(1);
        let from = -hx + cab;
        self.block((from, hx - 5.0), (-hy * 0.93, hy * 0.93), (h * 0.30, deck - 1.0), Of::Coil);
        self.block((from, hx - 2.0), (-hy * 0.97, hy * 0.97), (skid, h * 0.30), Of::Panel);
        for k in 0..=row {
            let c = from + (hx - from) * k as f64 / row as f64;
            let (a, b) = ((c - 30.0).max(from), (c + 30.0).min(hx));
            self.block((a, b), (-hy, -hy * 0.93), (skid, deck), Of::Case);
            self.block((a, b), (hy * 0.93, hy), (skid, deck), Of::Case);
        }
        self.block((-hx, hx), (-hy, hy), (deck, deck + h * 0.03), Of::Case);
        for (c, r) in fans(q, 0) {
            self.fan((c.x, c.y, 0.0), Axis::Z, deck + h * 0.03, h, r);
        }
    }

    fn feet(&mut self, x: Span, y: Span, tall: f64) {
        let w = (x.1 - x.0) * 0.12;
        for a in [x.0 + w, x.1 - 2.0 * w] {
            self.block((a, a + w), y, (0.0, tall), Of::Dark);
        }
    }

    fn corners(&mut self, x: Span, y: Span, z: Span, w: f64) {
        for a in [x.0, x.1 - w] {
            for b in [y.0, y.1 - w] {
                self.block((a, a + w), (b, b + w), z, Of::Case);
            }
        }
    }

    // ---------- air handling units ----------

    /// An air handling unit `h` high: panels in an aluminium frame on a base, doors with their
    /// handles on the front, and its connections; a ventilation box is a sheet box with its motor.
    /// `ducts`: what is on each connection.
    pub(crate) fn ahu(&mut self, a: &AhuParams, h: f64, ducts: &[OnPort], hung: bool) {
        let (hx, hy) = (a.width_mm / 2.0, a.depth_mm / 2.0);
        let roles = a.roles();
        let stacked = a.kind == AhuKind::StackedDoubleFlow;
        // The underside and the section of each connection the hoods go on, in the order of `hoods()`.
        let mut hooded = Vec::new();
        for (k, (tip, dir)) in a.port_tips().into_iter().enumerate() {
            let s = dir.x.signum();
            let (tx, ty) = (tip.x * a.units.mm_per_unit, tip.y * a.units.mm_per_unit);
            let duct = ducts.get(k).copied().flatten();
            // Its own size, else its duct's, else one that fits: a third of the end.
            let room = if stacked { h * 0.36 } else { h * 0.6 };
            let size = a
                .port_sizes
                .get(k)
                .copied()
                .flatten()
                .or(duct.map(|d| d.1))
                .unwrap_or(RiserSize::Round { diameter_mm: (hy * if roles.len() > 2 && !stacked { 0.7 } else { 1.1 }).min(room) });
            let tall = match size {
                RiserSize::Round { diameter_mm } => diameter_mm,
                RiserSize::Rectangular { height_mm, .. } => height_mm,
            };
            let mid = if stacked { h * if k % 2 == 0 { 0.74 } else { 0.28 } } else if a.kind == AhuKind::DuctFan { h * 0.5 } else { h * 0.52 };
            // Its underside at the altitude given to it, else at its duct's, when that is on the unit.
            let set = a.port_levels_mm.get(k).copied().flatten();
            let given = set.or(duct.map(|d| d.0 - d.1.height_mm() / 2.0)).map(|z| z - self.z0 + tall / 2.0).filter(|z| (0.0..=h).contains(z));
            let z = given.unwrap_or(mid);
            self.collar((0.0, ty, z), Axis::X, (s * hx, tx), size);
            if roles.get(k) == Some(&a.hood_on()) {
                hooded.push((z - tall / 2.0, size));
            }
        }
        // The hood of its connection, no wider nor higher than it, its underside at the connection's.
        for ((start, dir, hood), (z, size)) in a.hoods().into_iter().zip(hooded) {
            let (sx, sy) = (start.x * a.units.mm_per_unit, start.y * a.units.mm_per_unit);
            let section = (size.width_mm(), size.height_mm(), matches!(size, RiserSize::Round { .. }));
            self.hood(&hood, (sx, sy, z), dir.x.signum(), section);
        }
        match a.kind {
            AhuKind::RoofFan => return self.roof_fan((hx, hy, h)),
            AhuKind::DuctFan => return self.duct_fan((hx, hy, h)),
            _ => {}
        }
        if a.kind == AhuKind::VmcBox {
            self.block((-hx, hx), (-hy, hy), (0.0, h * 0.94), Of::Galvanised);
            self.block((-hx * 0.8, hx * 0.8), (-hy * 0.8, hy * 0.8), (h * 0.94, h), Of::Galvanised);
            self.block((-hx * 0.45, hx * 0.45), (-hy - 6.0, -hy), (h * 0.15, h * 0.8), Of::Panel);
            self.block((hx * 0.55, hx * 0.85), (-hy - 40.0, -hy), (h * 0.35, h * 0.65), Of::Dark);
            return;
        }
        if a.kind == AhuKind::DoubleFlow {
            return self.flat_unit((hx, hy, h), hung);
        }
        let foot = (h * 0.08).clamp(40.0, 120.0);
        let bar = (h.min(2.0 * hy) * 0.035).clamp(15.0, 50.0);
        self.block((-hx, hx), (-hy, -hy + bar * 1.5), (0.0, foot), Of::Steel);
        self.block((-hx, hx), (hy - bar * 1.5, hy), (0.0, foot), Of::Steel);
        let sections = (a.width_mm / 850.0).round().clamp(2.0, 10.0) as usize;
        let decks = if stacked { 2u32 } else { 1 };
        self.block((-hx + 4.0, hx - 4.0), (-hy + 4.0, hy - 4.0), (foot + 4.0, h - 4.0), Of::Case);
        // The frame: rails along, posts between the sections.
        for k in 0..=decks {
            let z = foot + (h - foot - bar) * f64::from(k) / f64::from(decks);
            for y in [(-hy, -hy + bar), (hy - bar, hy)] {
                self.block((-hx, hx), y, (z, z + bar), Of::Steel);
            }
            for x in [(-hx, -hx + bar), (hx - bar, hx)] {
                self.block(x, (-hy + bar, hy - bar), (z, z + bar), Of::Steel);
            }
        }
        let wide = (2.0 * hx - bar) / sections as f64;
        for k in 0..=sections {
            let c = -hx + wide * k as f64;
            for y in [(-hy, -hy + bar), (hy - bar, hy)] {
                self.block((c, c + bar), y, (foot + bar, h - bar), Of::Steel);
            }
        }
        for k in 0..sections {
            for j in 0..decks {
                let c = -hx + wide * k as f64 + bar;
                let low = foot + (h - foot - bar) * f64::from(j) / f64::from(decks) + bar;
                let high = low + (h - foot - bar) / f64::from(decks) - bar;
                // Every other section opens: two handles, and a window on the fans.
                if (k + j as usize).is_multiple_of(2) {
                    for z in [low + (high - low) * 0.2, low + (high - low) * 0.72] {
                        self.block((c + wide * 0.78, c + wide * 0.83), (-hy - 25.0, -hy + 4.0), (z, z + (high - low) * 0.09), Of::Dark);
                    }
                    if k == 0 || k + 2 >= sections {
                        self.rod(
                            (c + wide * 0.42, 0.0, (low + high) / 2.0),
                            Axis::Y,
                            (-hy - 6.0, -hy + 4.0),
                            (wide * 0.16).min((high - low) * 0.3),
                            Of::Dark,
                        );
                    }
                }
            }
        }
    }

    /// A hood going out of the side of a unit towards `s` (±1) from `start`, on a connection `w` wide and `h` high: a gooseneck turned
    /// down, else a casing under its roof, its face a mesh, finer against birds.
    fn hood(&mut self, a: &AccessoryParams, (sx, sy, z): (f64, f64, f64), s: f64, (w, h, round): (f64, f64, bool)) {
        let out = a.length_mm.max(150.0);
        if a.hood_model == HoodModel::Gooseneck {
            let outer = self.place;
            let step = self.mm;
            // The frame of the hood: its start at the connection, x going out.
            let place = move |p: Vec2| outer(Vec2::new(sx / step + s * p.x, sy / step + s * p.y));
            let mut own = Kit { scene: &mut *self.scene, place: &place, z0: self.z0 + z, mm: self.mm, ink: self.ink, handle: self.handle };
            own.cowl(a, (w, h, round));
            return;
        }
        let (front, y) = (sx + s * out, w / 2.0);
        // Its roof leans to the front.
        let side = |k: &Self, y: f64| [k.at(sx, y, z), k.at(sx, y, z + h), k.at(front, y, z + h * 0.85), k.at(front, y, z)];
        let (l, r) = (side(self, sy - y), side(self, sy + y));
        self.face(&l, Of::Galvanised, true);
        self.face(&r, Of::Galvanised, true);
        self.face(&[l[1], r[1], r[2], l[2]], Of::Galvanised, true);
        self.face(&[l[0], r[0], r[3], l[3]], Of::Galvanised, true);
        // The dark behind the mesh, set back in the casing.
        let back = front - s * out * 0.3;
        let dark = [self.at(back, sy - y, z), self.at(back, sy + y, z), self.at(back, sy + y, z + h * 0.85), self.at(back, sy - y, z + h * 0.85)];
        self.face(&dark, Of::Dark, false);
        let gap: f64 = if a.hood_model == HoodModel::BirdMesh { 30.0 } else { 70.0 };
        let x = (front.min(front - s * 4.0), front.max(front - s * 4.0));
        let top = h * 0.85;
        for k in 0..=((w / gap) as u32).min(80) {
            let c = sy - y + (w - 5.0) * f64::from(k) / f64::from(((w / gap) as u32).clamp(1, 80));
            self.block(x, (c, c + 5.0), (z, z + top), Of::Galvanised);
        }
        for k in 0..=((top / gap) as u32).min(80) {
            let c = z + (top - 5.0) * f64::from(k) / f64::from(((top / gap) as u32).clamp(1, 80));
            self.block(x, (sy - y, sy + y), (c, c + 5.0), Of::Galvanised);
        }
    }

    /// A double-flow unit hung under a ceiling: a low casing of dark sheet, its long side in screwed
    /// panels, one of them with a handle, and its isolator.
    fn flat_unit(&mut self, (hx, hy, h): (f64, f64, f64), hung: bool) {
        self.block((-hx, hx), (-hy, hy), (0.0, h), Of::Sheet);
        for x in [(-hx - 2.0, -hx), (hx, hx + 2.0)] {
            self.block(x, (-hy + 20.0, hy - 20.0), (20.0, h - 20.0), Of::Dark);
        }
        let front = -hy;
        let joints = [-1.0, -0.84, -0.68, -0.42, 0.34, 0.86, 1.0].map(|k| k * hx);
        for w in joints.windows(2) {
            let (a, b) = (w[0] + 3.0, w[1] - 3.0);
            self.block((a, b), (front - 3.0, front), (4.0, h - 4.0), Of::Sheet);
            for (x, z) in [(a + 18.0, 22.0), (b - 18.0, 22.0), (a + 18.0, h - 22.0), (b - 18.0, h - 22.0)] {
                self.rod((x, 0.0, z), Axis::Y, (front - 6.0, front - 3.0), 5.0, Of::Steel);
            }
        }
        // The handle of the filters' door.
        let (x, z) = (-hx * 0.06, h * 0.5);
        let grip = (h * 0.17).min(90.0);
        for s in [-1.0, 1.0] {
            self.block((x - 11.0, x + 11.0), (front - 42.0, front - 3.0), (z + s * grip - 11.0, z + s * grip + 11.0), Of::Dark);
        }
        self.block((x - 11.0, x + 11.0), (front - 56.0, front - 40.0), (z - grip - 11.0, z + grip + 11.0), Of::Dark);
        // The isolator, two sockets under it, the glands over it and the plates.
        let x = hx * 0.34 + 75.0;
        self.isolator((x, front - 3.0, h * 0.55));
        for k in [-22.0, 22.0] {
            self.block((x + k - 15.0, x + k + 15.0), (front - 20.0, front - 3.0), (h * 0.55 - 100.0, h * 0.55 - 62.0), Of::Dark);
        }
        for k in [-28.0, 0.0, 28.0] {
            self.rod((x + k, 0.0, h * 0.86), Axis::Y, (front - 18.0, front - 3.0), 10.0, Of::Dark);
        }
        self.block((hx * 0.34 - 170.0, hx * 0.34 - 40.0), (front - 5.0, front - 3.0), (h * 0.78, h * 0.94), Of::White);
        self.block((hx * 0.86 - 120.0, hx * 0.86 - 25.0), (front - 5.0, front - 3.0), (h * 0.86, h * 0.94), Of::White);
        // What it hangs from.
        for (x, y) in [(-0.8, -1.0), (0.8, -1.0), (-0.8, 1.0), (0.8, 1.0)].into_iter().filter(|_| hung) {
            let (x, y) = (x * hx, y * (hy + 22.0));
            self.block((x - 25.0, x + 25.0), ((y - 22.0).min(y + 22.0), y + 22.0), (h - 6.0, h), Of::Steel);
            self.rod((x, y, 0.0), Axis::Z, (h, h + 150.0), 5.0, Of::Steel);
        }
    }

    // ---------- pumps, vessels, valves ----------

    /// A part of the pipework in a box `size` (long, wide, high), its underside at 0.
    pub fn part(&mut self, pt: &PartParams, (l, w, h): (f64, f64, f64)) {
        use PartKind as P;
        let kind = pt.kind;
        let (hx, hy) = (l / 2.0, w / 2.0);
        let c = (0.0, 0.0, h / 2.0);
        match kind {
            P::Tank | P::ExpansionVessel | P::DecouplingBottle | P::Deaerator | P::DirtSeparator | P::AirVent => {
                // Upright, with rounded ends; one that has a power is a water heater with its heat pump on it.
                let r = hx.min(hy);
                let whole = h;
                let h = if kind == P::Tank && pt.power_kw.is_some() { h * 0.7 } else { h };
                if h < whole {
                    self.tank_head(r, (h, whole));
                }
                let dome = (r * 0.45).min(h * 0.2);
                self.cone(c, Axis::Z, (0.0, h * 0.06), (r * 0.6, r * 0.6), Of::Dark, true);
                self.cone(c, Axis::Z, (h * 0.05, h * 0.05 + dome), (r * 0.6, r), Of::Case, true);
                self.cone(c, Axis::Z, (h * 0.05 + dome, h - dome), (r, r), Of::Case, false);
                self.cone(c, Axis::Z, (h - dome, h - dome * 0.35), (r, r * 0.72), Of::Case, false);
                self.cone(c, Axis::Z, (h - dome * 0.35, h), (r * 0.72, r * 0.25), Of::Case, true);
            }
            P::Pump | P::DoublePump => {
                // The body on the pipe with its flanges, and the motor standing over it.
                let r = (hy * 0.5).min(h * 0.22);
                let axis = (0.0, 0.0, h * 0.3);
                self.rod(axis, Axis::X, (-hx, hx), r * 0.75, Of::Steel);
                for s in [(-hx, -hx * 0.88), (hx * 0.88, hx)] {
                    self.rod(axis, Axis::X, s, r * 1.2, Of::Steel);
                }
                let at: &[f64] = if kind == P::Pump { &[0.0] } else { &[-0.45, 0.45] };
                for y in at {
                    let c = (0.0, y * hy, 0.0);
                    let wide = (hy * if at.len() > 1 { 0.5 } else { 0.95 }).min(hx * 0.8);
                    self.rod(c, Axis::Z, (0.0, h * 0.5), wide, Of::Steel);
                    self.rod(c, Axis::Z, (h * 0.5, h * 0.92), wide * 0.8, Of::Case);
                    self.rod(c, Axis::Z, (h * 0.92, h), wide * 0.6, Of::Dark);
                }
            }
            P::Boiler => {
                self.block((-hx, hx), (-hy + 10.0, hy), (h * 0.04, h), Of::Case);
                self.block((-hx * 0.94, hx * 0.94), (-hy * 0.9, hy * 0.94), (0.0, h * 0.04), Of::Dark);
                self.block((-hx * 0.97, hx * 0.97), (-hy, -hy + 10.0), (h * 0.06, h * 0.72), Of::Case);
                self.block((-hx * 0.5, hx * 0.5), (-hy + 2.0, -hy + 10.0), (h * 0.80, h * 0.92), Of::Dark);
            }
            P::HeatExchanger => {
                // Plates pressed between two ends.
                self.block((-hx, -hx * 0.8), (-hy, hy), (0.0, h), Of::Case);
                self.block((hx * 0.6, hx * 0.8), (-hy, hy), (0.0, h), Of::Case);
                self.block((-hx * 0.8, hx * 0.6), (-hy * 0.88, hy * 0.88), (h * 0.05, h * 0.95), Of::Coil);
                for (y, z) in [(-0.5, 0.15), (0.5, 0.15), (-0.5, 0.85), (0.5, 0.85)] {
                    self.rod((0.0, y * hy, z * h), Axis::X, (hx * 0.8, hx), hy.min(h / 2.0) * 0.18, Of::Steel);
                }
            }
            P::Manifold | P::RefnetHeader => self.header(pt, (l, w, h)),
            P::BranchBox => {
                self.block((-hx, hx), (-hy, hy), (0.0, h), Of::Galvanised);
                self.block((-hx * 0.9, hx * 0.2), (-hy - 4.0, -hy), (h * 0.1, h * 0.9), Of::Panel);
                let n = pt.outlets.max(1);
                for k in 0..n {
                    let x = -hx + l * (f64::from(k) + 0.5) / f64::from(n);
                    for (z, r) in [(0.3, 6.0), (0.65, 10.0)] {
                        self.rod((x, 0.0, z * h), Axis::Y, (hy, hy + 60.0), r, Of::Copper);
                    }
                }
            }
            P::RefnetJoint => {
                let r = (hy * 0.35).min(h * 0.4) + pt.insulation_mm;
                self.rod((0.0, 0.0, h / 2.0), Axis::X, (-hx, hx), r, Of::Copper);
                self.rod((0.0, hy * 0.6, h / 2.0), Axis::X, (-hx * 0.2, hx), r * 0.8, Of::Copper);
                self.block((-hx * 0.35, -hx * 0.1), (-r, hy * 0.6 + r * 0.8), (h / 2.0 - r, h / 2.0 + r), Of::Copper);
            }
            P::Reducer => {
                let r = hy.min(h / 2.0);
                self.cone(c, Axis::X, (-hx, -hx * 0.4), (r, r), Of::Steel, true);
                self.cone(c, Axis::X, (-hx * 0.4, hx * 0.4), (r, r * 0.65), Of::Steel, false);
                self.cone(c, Axis::X, (hx * 0.4, hx), (r * 0.65, r * 0.65), Of::Steel, true);
            }
            P::FlexConnector => {
                let r = hy.min(h / 2.0);
                for s in [(-hx, -hx * 0.75), (hx * 0.75, hx)] {
                    self.rod(c, Axis::X, s, r, Of::Steel);
                }
                for k in 0..5 {
                    let x = hx * (-0.75 + 0.3 * f64::from(k));
                    self.cone(c, Axis::X, (x, x + hx * 0.15), (r * 0.6, r * 0.85), Of::Dark, false);
                    self.cone(c, Axis::X, (x + hx * 0.15, x + hx * 0.3), (r * 0.85, r * 0.6), Of::Dark, false);
                }
            }
            P::Thermometer | P::PressureGauge | P::Sensor => {
                // A dial on its stem, facing the front.
                let r = hx.min(h * 0.32).max(20.0);
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h * 0.2, h - r), r * 0.18, Of::Copper);
                self.rod((0.0, 0.0, h - r), Axis::Y, (-r * 0.45, r * 0.2), r, Of::Dark);
                let face = self.circle((0.0, -r * 0.45 - 1.0, h - r), Axis::Y, r * 0.86);
                self.face(&face, Of::White, false);
                self.block((-r * 0.05, r * 0.05), (-r * 0.45 - 3.0, -r * 0.45 - 1.5), (h - r, h - r * 0.35), Of::Red);
            }
            P::FlowMeter | P::EnergyMeter | P::FillingGroup | P::Disconnector => {
                let r = hy.min(h / 2.0) * 0.5;
                self.rod(c, Axis::X, (-hx, hx), r * 0.75, Of::Copper);
                self.rod(c, Axis::X, (-hx * 0.45, hx * 0.45), r, Of::Copper);
                self.block((-hx * 0.4, hx * 0.4), (-hy * 0.8, hy * 0.8), (h * 0.72, h), Of::Panel);
                self.block((-hx * 0.28, hx * 0.28), (-hy * 0.8 - 2.0, -hy * 0.8), (h * 0.80, h * 0.94), Of::Dark);
            }
            P::ControlValve | P::ThreeWayValve | P::PicValve => {
                // Its body, and the actuator over it.
                let r = hy.min(h / 2.0) * 0.5;
                let axis = (0.0, 0.0, h * 0.32);
                self.rod(axis, Axis::X, (-hx, hx), r * 0.75, Of::Steel);
                for s in [(-hx, -hx * 0.82), (hx * 0.82, hx)] {
                    self.rod(axis, Axis::X, s, r * 1.15, Of::Steel);
                }
                if kind == P::ThreeWayValve {
                    self.rod(axis, Axis::Y, (-hy, 0.0), r * 0.75, Of::Steel);
                }
                self.rod((0.0, 0.0, 0.0), Axis::Z, (h * 0.32, h * 0.6), r * 0.35, Of::Steel);
                self.block((-hx * 0.42, hx * 0.42), (-hy * 0.8, hy * 0.8), (h * 0.58, h), Of::Panel);
                self.block((-hx * 0.42, hx * 0.42), (-hy * 0.8 - 1.0, -hy * 0.8), (h * 0.74, h * 0.80), Of::Green);
            }
            P::CheckValve | P::Strainer => {
                let r = hy.min(h / 2.0) * 0.6;
                self.rod(c, Axis::X, (-hx, hx), r * 0.7, Of::Steel);
                self.rod(c, Axis::X, (-hx * 0.4, hx * 0.4), r, Of::Steel);
                for s in [(-hx, -hx * 0.84), (hx * 0.84, hx)] {
                    self.rod(c, Axis::X, s, r * 1.2, Of::Steel);
                }
                if kind == P::Strainer {
                    // The basket's branch, down.
                    self.rod((hx * 0.15, 0.0, 0.0), Axis::Z, (0.0, h / 2.0), r * 0.6, Of::Steel);
                }
            }
            P::IsolationValve | P::ButterflyValve | P::DrainValve => {
                // A quarter-turn valve: its body and its lever along the pipe.
                let r = hy.min(h / 2.0) * 0.6;
                let body = if kind == P::ButterflyValve { hx * 0.35 } else { hx };
                self.rod(c, Axis::X, (-body, body), r, Of::Steel);
                self.rod(c, Axis::X, (-hx, hx), r * 0.75, Of::Steel);
                for s in [(-body, -body * 0.8), (body * 0.8, body)] {
                    self.rod(c, Axis::X, s, r * 1.15, Of::Steel);
                }
                self.rod(c, Axis::Z, (h / 2.0, h * 0.95), r * 0.22, Of::Steel);
                self.block((-r * 0.25, hx.max(r * 2.0)), (-r * 0.18, r * 0.18), (h * 0.93, h), Of::Red);
            }
            _ => {
                // A fitting on the pipe: a body between two flanges, its stem and its handwheel.
                let r = hy.min(h / 2.0) * 0.55;
                self.rod(c, Axis::X, (-hx, hx), r * 0.7, Of::Steel);
                self.cone(c, Axis::X, (-hx * 0.55, 0.0), (r * 0.7, r), Of::Steel, false);
                self.cone(c, Axis::X, (0.0, hx * 0.55), (r, r * 0.7), Of::Steel, false);
                for s in [(-hx, -hx * 0.86), (hx * 0.86, hx)] {
                    self.rod(c, Axis::X, s, r, Of::Steel);
                }
                self.rod(c, Axis::Z, (h / 2.0, h * 0.94), r * 0.22, Of::Steel);
                self.rod(c, Axis::Z, (h * 0.92, h), r * 0.9, Of::Dark);
            }
        }
    }
}

/// Where the pipe goes through a part, as a share of its height from its underside; `None` for what does not sit on a pipe.
pub(crate) fn part_axis(k: PartKind) -> Option<f64> {
    use PartKind as P;
    match k {
        P::Tank | P::ExpansionVessel | P::DecouplingBottle | P::Boiler | P::HeatExchanger | P::BranchBox => None,
        P::AirVent => Some(0.0),
        P::Thermometer | P::PressureGauge | P::Sensor => Some(0.2),
        P::Pump | P::DoublePump => Some(0.3),
        P::ControlValve | P::ThreeWayValve | P::PicValve => Some(0.32),
        _ => Some(0.5),
    }
}

fn two_rows(q: &EquipmentParams) -> bool {
    q.fans >= 4 && q.width_mm >= 1600.0
}

/// Where the fans of a unit are and their radius, mm, as its plan draws them; at least `least`.
fn fans(q: &EquipmentParams, least: u32) -> Vec<(Vec2, f64)> {
    let n = q.fans.max(least).min(64) as usize;
    let (hl, hw) = (q.length_mm / 2.0, q.width_mm / 2.0);
    let rows = if two_rows(q) { 2 } else { 1 };
    let cols = n.div_ceil(rows).max(1);
    let d = 0.8 * (2.0 * hl / cols as f64).min(2.0 * hw / rows as f64);
    (0..n)
        .map(|i| {
            let (row, col) = (i / cols, i % cols);
            (Vec2::new(-hl + (col as f64 + 0.5) * 2.0 * hl / cols as f64, hw - (row as f64 + 0.5) * 2.0 * hw / rows as f64), d / 2.0)
        })
        .collect()
}
