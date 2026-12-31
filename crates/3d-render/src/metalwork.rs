//! Railings, walkways and stairs: the bars and plates the drawing says they are built of (`cadcraft_doc::Metalwork`, the same pieces as on the plan and in
//! the take-off), and the timber or the steel of a roof frame. An open floor or infill is one face pierced where it is drawn, not thousands of bars.

use cadcraft_doc::{FrameParams, FramePiece, HvacUnits, Metalwork, WorkBar, WorkFill, WorkFinish, WorkPlate};
use cadcraft_geom::{Vec2, Vec3};
use cadcraft_render::triangulate_evenodd;

use crate::finish::{GLASS_FINISH, of};
use crate::scene::{GLASS, Ink, Scene, darker};

/// The sides a round tube is given.
const SIDES: usize = 8;

const PERFORATED: u8 = 1 << 6;
const MESH: u8 = 2 << 6;
const GRATING: u8 = 3 << 6;

/// What the face of a floor or an infill is pierced with ([`covers`]); 0: nothing.
fn pierced(fill: WorkFill) -> u8 {
    let step = |mm: f64, by: f64, most: f64| (mm / by).round().clamp(1.0, most) as u8;
    match fill {
        WorkFill::Solid | WorkFill::Glass => 0,
        WorkFill::Perforated => PERFORATED,
        WorkFill::Mesh { pitch_mm } => MESH | step(pitch_mm, 5.0, 63.0),
        WorkFill::Grating { bearing_mm, cross_mm } => GRATING | ((step(bearing_mm, 5.0, 8.0) - 1) << 3) | (step(cross_mm, 12.5, 8.0) - 1),
    }
}

/// Whether a pierced face has matter at `p` (mm), `n` its normal, `way` the direction its bars follow. Where a pixel (`px`, `py`, `pixel` mm wide) is too wide
/// to show the openings, only its share of pixels is kept.
pub(crate) fn covers([code, way]: [u8; 2], p: Vec3, n: Vec3, pixel: f64, (px, py): (usize, usize)) -> bool {
    let low = code & 63;
    // Pitch and width of the matter along the bars, then across them.
    let ((pu, wu), (pv, wv)): ((f64, f64), (f64, f64)) = match code & GRATING {
        PERFORATED => ((40.0, 15.0), (40.0, 15.0)),
        MESH => {
            let pitch = f64::from(low) * 5.0;
            ((pitch, 5.0), (pitch, 5.0))
        }
        GRATING => ((f64::from((low & 7) + 1) * 12.5, 6.0), (f64::from((low >> 3) + 1) * 5.0, 5.0)),
        _ => return true,
    };
    let along = Vec2::from_angle(f64::from(way) / 256.0 * std::f64::consts::PI);
    let (u, v) = if n.z.abs() > 0.7 {
        (p.x * along.x + p.y * along.y, p.y * along.x - p.x * along.y)
    } else {
        let flat = Vec2::new(-n.y, n.x).normalized();
        (p.x * flat.x + p.y * flat.y, p.z)
    };
    if pixel > wu.min(wv) {
        const DITHER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        let share: f64 = 1.0 - (1.0 - wu / pu).max(0.0) * (1.0 - wv / pv).max(0.0);
        return f64::from(DITHER.get((py % 4) * 4 + px % 4).copied().unwrap_or(0)) < share.max(0.3) * 16.0;
    }
    u.rem_euclid(pu) < wu || v.rem_euclid(pv) < wv
}

fn finish_of(f: WorkFinish) -> u8 {
    of(match f {
        WorkFinish::Galvanised => "galvanised",
        WorkFinish::Steel => "steel",
        WorkFinish::Grey => "sheet",
        WorkFinish::Yellow => "yellow",
        WorkFinish::White => "casing",
        WorkFinish::Stainless => "chrome",
        WorkFinish::Aluminium => "frame",
        WorkFinish::Wood => "wood",
        WorkFinish::Composite => "pvc",
        WorkFinish::Concrete => "concrete",
        WorkFinish::Glass => return GLASS_FINISH,
    })
}

/// Where the pieces of one object go: `world` takes a point of its block (drawing units) to the drawing.
struct Laid<'a> {
    units: HvacUnits,
    world: &'a dyn Fn(Vec2) -> Vec2,
    k: Ink,
    h: cadcraft_doc::Handle,
    /// The slot of its rails looks down.
    slot_down: bool,
}

impl Laid<'_> {
    fn at(&self, p: Vec3) -> Vec3 {
        (self.world)(Vec2::new(self.units.to_units(p.x), self.units.to_units(p.y))).to3(self.units.to_units(p.z))
    }

    fn bar(&self, scene: &mut Scene, b: &WorkBar) {
        let (a, end) = (self.at(b.a), self.at(b.b));
        let (wide, high) = (self.units.to_units(b.wide_mm), self.units.to_units(b.high_mm));
        if !((end - a).len() > 1e-9 && wide > 0.0 && high > 0.0) {
            return;
        }
        let d = (end - a).normalized();
        // The width is level and across; an upright bar has it where it is turned to.
        let side = if d.x.hypot(d.y) > 1e-6 {
            Vec3::new(-d.y, d.x, 0.0).normalized()
        } else {
            ((self.world)(Vec2::from_angle(b.turn)) - (self.world)(Vec2::ZERO)).normalized().to3(0.0)
        };
        let up = d.cross(side).normalized();
        let (x, y) = (wide / 2.0, high / 2.0);
        let rings: Vec<Vec<Vec2>> = match b.section.as_deref() {
            Some(s) if s.ends_with("rail") => {
                // A channel with its lips turned in; two back to back are one over the other.
                let unit = self.units.to_units(1.0);
                let channel = |low: f64, high: f64, down: bool| {
                    let (t, g, lip) = (2.5 * unit, 11.0 * unit, 9.0 * unit);
                    let ring = [
                        (-x, low), (x, low), (x, high), (g, high), (g, high - lip), (g + t, high - lip), (g + t, high - t), (x - t, high - t),
                        (x - t, low + t), (-x + t, low + t), (-x + t, high - t), (-g - t, high - t), (-g - t, high - lip), (-g, high - lip), (-g, high), (-x, high),
                    ];
                    // Turned over when the slot looks down.
                    ring.iter().map(|&(x, y)| Vec2::new(x, if down { low + high - y } else { y })).collect::<Vec<_>>()
                };
                if s.starts_with("2 x") { vec![channel(0.0, y, false), channel(-y, 0.0, true)] } else { vec![channel(-y, y, self.slot_down)] }
            }
            section => vec![match section {
            _ if b.round => (0..SIDES).map(|j| Vec2::from_angle(std::f64::consts::TAU * j as f64 / SIDES as f64)).map(|c| Vec2::new(c.x * x, c.y * y)).collect(),
            Some(s) => {
                let (web, flange) = (wide * 0.06, high * 0.07);
                let (tall, flat) = (y - flange, |r: &[(f64, f64)]| r.iter().map(|&(x, y)| Vec2::new(x, y)).collect());
                if s.starts_with('U') {
                    flat(&[(-x, -y), (x, -y), (x, -tall), (-x + web, -tall), (-x + web, tall), (x, tall), (x, y), (-x, y)])
                } else {
                    let w = web / 2.0;
                    flat(&[(-x, -y), (x, -y), (x, -tall), (w, -tall), (w, tall), (x, tall), (x, y), (-x, y), (-x, tall), (-w, tall), (-w, -tall), (-x, -tall)])
                }
            }
            _ => vec![Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)],
            }],
        };
        let rgb = self.k.face();
        let edge = Ink { rgb: darker(rgb), aci7: false };
        let point = |end: Vec3, c: Vec2| end + side * c.x + up * c.y;
        for (p, q) in rings.iter().flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1))) {
            let [p0, q0, q1, p1] = [point(a, *p), point(a, *q), point(end, *q), point(end, *p)];
            scene.quad([p0, q0, q1, p1], rgb, self.h);
            if !b.round {
                scene.seg(p0, p1, edge, self.h);
                scene.seg(p0, q0, edge, self.h);
                scene.seg(p1, q1, edge, self.h);
            }
        }
        for t in triangulate_evenodd(&rings).as_chunks::<3>().0 {
            for z in [a, end] {
                scene.tri(t.map(|c| point(z, c)), rgb, self.h);
            }
        }
    }

    /// A piece of a roof frame: its section drawn along its axis, its height along its own `up`.
    fn beam(&self, scene: &mut Scene, q: &FramePiece) {
        let side = q.side();
        let outline = q.size.outline();
        let at = |end: Vec3, c: Vec2| self.at(end + side * c.x + q.up * c.y);
        let rgb = self.k.face();
        let edge = Ink { rgb: darker(rgb), aci7: false };
        for ring in &outline {
            // A round rod has no edges along it.
            let sharp = ring.len() <= 12;
            for (c, d) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let [p0, q0, q1, p1] = [at(q.a, *c), at(q.a, *d), at(q.b, *d), at(q.b, *c)];
                scene.quad([p0, q0, q1, p1], rgb, self.h);
                if sharp {
                    scene.seg(p0, p1, edge, self.h);
                }
                scene.seg(p0, q0, edge, self.h);
                scene.seg(p1, q1, edge, self.h);
            }
        }
        for t in triangulate_evenodd(&outline).as_chunks::<3>().0 {
            for end in [q.a, q.b] {
                scene.tri(t.map(|c| at(end, c)), rgb, self.h);
            }
        }
    }

    /// A haunch of a portal: a flat triangle, `thick` mm along the ridge.
    fn haunch(&self, scene: &mut Scene, t: [Vec3; 3], thick: f64) {
        let rgb = self.k.face();
        let edge = Ink { rgb: darker(rgb), aci7: false };
        let half = Vec3::new(thick / 2.0, 0.0, 0.0);
        let (a, b) = (t.map(|p| self.at(p - half)), t.map(|p| self.at(p + half)));
        scene.tri(a, rgb, self.h);
        scene.tri(b, rgb, self.h);
        for ((p0, q0), (p1, q1)) in a.iter().zip(a.iter().cycle().skip(1)).zip(b.iter().zip(b.iter().cycle().skip(1))) {
            scene.quad([*p0, *q0, *q1, *p1], rgb, self.h);
            scene.seg(*p0, *q0, edge, self.h);
            scene.seg(*p1, *q1, edge, self.h);
        }
    }

    fn plate(&self, scene: &mut Scene, p: &WorkPlate) {
        let loops: Vec<Vec<Vec3>> = std::iter::once(&p.outline).chain(&p.holes).filter(|r| r.len() >= 3).map(|r| r.iter().map(|q| self.at(*q)).collect()).collect();
        let Some(outline) = loops.first() else { return };
        let Some(&origin) = outline.first() else { return };
        // Newell: the normal of the face that is seen, whatever its corners.
        let n = outline.iter().zip(outline.iter().cycle().skip(1)).fold(Vec3::new(0.0, 0.0, 0.0), |n, (a, b)| {
            n + Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y))
        });
        if n.len() <= 1e-12 || !n.len().is_finite() {
            return;
        }
        let n = n.normalized();
        let Some(e1) = outline.iter().map(|q| *q - origin).find(|d| d.len() > 1e-9).map(Vec3::normalized) else { return };
        let e2 = n.cross(e1);
        let flat: Vec<Vec<Vec2>> = loops.iter().map(|r| r.iter().map(|q| Vec2::new((*q - origin).dot(e1), (*q - origin).dot(e2))).collect()).collect();
        let glass = matches!(p.fill, WorkFill::Glass) || p.finish == WorkFinish::Glass;
        let open = pierced(p.fill);
        let rgb = if glass { GLASS } else { self.k.face() };
        let edge = Ink { rgb: darker(rgb), aci7: false };
        let thick = if glass || open != 0 { 0.0 } else { self.units.to_units(p.thick_mm).max(0.0) };
        let brush = scene.brush;
        if glass {
            scene.brush = GLASS_FINISH;
        }
        // The bars of an open floor follow the first side of its outline.
        let way = (e1.y.atan2(e1.x).rem_euclid(std::f64::consts::PI) / std::f64::consts::PI * 256.0) as u8;
        scene.pierced = [open, way];
        for t in triangulate_evenodd(&flat).as_chunks::<3>().0 {
            let face = t.map(|c| origin + e1 * c.x + e2 * c.y);
            scene.tri(face, rgb, self.h);
            if thick > 0.0 {
                scene.tri(face.map(|q| q - n * thick), rgb, self.h);
            }
        }
        scene.pierced = [0, 0];
        for r in &loops {
            for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                scene.seg(*a, *b, edge, self.h);
                if thick > 0.0 {
                    let (low_a, low_b) = (*a - n * thick, *b - n * thick);
                    scene.quad([*a, *b, low_b, low_a], rgb, self.h);
                    scene.seg(low_a, low_b, edge, self.h);
                    scene.seg(*a, low_a, edge, self.h);
                }
            }
        }
        scene.brush = brush;
    }
}

impl Scene {
    /// The timber or the steel of a roof frame, placed by `world`; `own`: in the colour the user gave it.
    pub(crate) fn roof_frame(&mut self, p: &FrameParams, own: bool, world: &dyn Fn(Vec2) -> Vec2, (k, h): (Ink, cadcraft_doc::Handle)) {
        let laid = Laid { units: p.units, world, k, h, slot_down: false };
        for q in p.pieces() {
            // The grain follows the piece: along a lying one, up an upright or steep one.
            let along = q.b - q.a;
            let lying = along.z.abs() < along.x.hypot(along.y);
            self.brush = match () {
                () if own => 0,
                () if q.size.is_steel() => of("galvanised"),
                () => of(if lying { "woodLong" } else { "wood" }),
            };
            laid.beam(self, &q);
        }
        self.brush = if own { 0 } else { of("galvanised") };
        for t in p.haunches() {
            laid.haunch(self, t, p.haunch_mm());
        }
    }

    /// The pieces of a railing, a walkway or a stair, placed by `world`.
    pub(crate) fn metalwork(&mut self, m: &Metalwork, units: HvacUnits, world: &dyn Fn(Vec2) -> Vec2, (k, h): (Ink, cadcraft_doc::Handle)) {
        let laid = Laid { units, world, k, h, slot_down: false };
        for b in &m.bars {
            self.brush = finish_of(b.finish);
            laid.bar(self, b);
        }
        for p in &m.plates {
            self.brush = finish_of(p.finish);
            laid.plate(self, p);
        }
    }

    /// A support in slotted rail: its bars, and a cap on each end that has one.
    pub(crate) fn rack(&mut self, p: &cadcraft_doc::RackParams, world: &dyn Fn(Vec2) -> Vec2, (k, h): (Ink, cadcraft_doc::Handle)) {
        let built = p.build();
        let laid = Laid { units: p.units, world, k, h, slot_down: p.slot_down };
        for b in &built.work.bars {
            self.brush = finish_of(b.finish);
            laid.bar(self, b);
        }
        for plate in &built.work.plates {
            self.brush = finish_of(plate.finish);
            laid.plate(self, plate);
        }
        let high = p.used().high_mm() + 4.0;
        self.brush = 0;
        for &(at, way) in &built.caps {
            let cap = cadcraft_doc::WorkBar {
                a: at,
                b: at + way * 7.0,
                wide_mm: 45.0,
                high_mm: high,
                round: false,
                turn: way.y.atan2(way.x),
                section: None,
                role: cadcraft_doc::WorkRole::Brace,
                finish: cadcraft_doc::WorkFinish::Galvanised,
            };
            let dark = Ink { rgb: cadcraft_color::Rgb(40, 40, 42), aci7: false };
            Laid { units: p.units, world, k: dark, h, slot_down: false }.bar(self, &cap);
        }
    }
}
