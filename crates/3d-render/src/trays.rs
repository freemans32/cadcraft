//! Cable trays: an open section, perforated or in welded wire, and the cables that lie in them.

use cadcraft_doc::{Drawing, Handle, HvacUnits, TrunkingParams, TrunkingUsage};
use cadcraft_geom::{Vec2, Vec3};

use crate::finish::of;
use crate::runs::Station;
use crate::scene::{DEFAULT_ALTITUDE_MM, Ink, Scene, floor_of, storey};

/// The sheet of a perforated tray and the wire of the other, as they are shown, mm.
const SHEET_MM: f64 = 3.0;
const WIRE_MM: f64 = 5.0;
/// Between the wires along a tray, and between those across it or its rows of slots, mm; a long run has them further apart.
const MESH_MM: f64 = 50.0;
const EVERY_MM: f64 = 100.0;
const MOST: f64 = 200.0;
/// The axis of a cable above the bottom of its tray, mm.
const IN_TRAY_MM: f64 = 15.0;

/// A box of a section: across the run and up from its bottom, mm.
type Part = ((f64, f64), (f64, f64));

/// The bottom and the two sides of an open section, `t` thick.
fn open(p: &TrunkingParams, t: f64) -> [Part; 3] {
    let (w, h) = (p.width_mm / 2.0, p.height_mm);
    [((-w, w), (0.0, t)), ((-w, -w + t), (t, h)), ((w - t, w), (t, h))]
}

/// What runs the whole length of a tray.
fn along(p: &TrunkingParams) -> Vec<Part> {
    if p.usage != TrunkingUsage::WireTray {
        return open(p, SHEET_MM).to_vec();
    }
    let (w, h, t) = (p.width_mm - WIRE_MM, p.height_mm, WIRE_MM);
    let n = (w / MESH_MM).round().clamp(1.0, 20.0);
    let bottom = (0..=n as u32).map(|k| (w * (f64::from(k) / n - 0.5), 0.0));
    let sides = [-w / 2.0, w / 2.0].into_iter().flat_map(|x| [(x, h / 2.0), (x, h - t)]);
    bottom.chain(sides).map(|(x, y)| ((x - t / 2.0, x + t / 2.0), (y, y + t))).collect()
}

/// Where the wires across, or the slots, are on a length `len` (mm).
fn places(len: f64) -> impl Iterator<Item = f64> {
    let n = (len / EVERY_MM).floor().clamp(1.0, MOST);
    (0..n as u32).map(move |k| len * (f64::from(k) + 0.5) / n)
}

/// The slots of a perforated tray in its bottom, across it, mm.
fn slots(p: &TrunkingParams) -> Vec<(f64, f64)> {
    let n = (p.width_mm / MESH_MM).floor().clamp(1.0, 12.0);
    let pitch = p.width_mm / n;
    (0..n as u32).map(|k| pitch * (f64::from(k) + 0.5) - p.width_mm / 2.0).map(|x| (x - pitch * 0.16, x + pitch * 0.16)).collect()
}

impl Scene {
    /// A level cable tray along `path`, the bottom of its section at the path; its straight part is from `ends.0` to `ends.1`.
    pub(crate) fn tray(&mut self, p: &TrunkingParams, path: &[Station], ends: (Vec3, Vec3), mm: f64, ink: (Ink, Handle)) {
        self.brush = of("galvanised");
        for part in along(p) {
            self.carry(path, &section(part, mm), true, ink);
        }
        let len = (ends.1 - ends.0).len();
        if len <= 1e-9 {
            return;
        }
        let dir = (ends.1 - ends.0) * (1.0 / len);
        let side = Vec3::new(-dir.y, dir.x, 0.0);
        for s in places(len * mm) {
            let at = |v: f64| Station { p: ends.0 + dir * (v / mm), wide: 1.0, tall: 1.0, across: 0.0, lift: 0.0 };
            if p.usage == TrunkingUsage::WireTray {
                for part in open(p, WIRE_MM) {
                    self.carry(&[at(s - WIRE_MM / 2.0), at(s + WIRE_MM / 2.0)], &section(part, mm), true, ink);
                }
                continue;
            }
            self.brush = of("dark");
            for (x0, x1) in slots(p) {
                // Seen from under it and from over it.
                for z in [-0.4, SHEET_MM + 0.4] {
                    let q = [(s - 25.0, x0), (s + 25.0, x0), (s + 25.0, x1), (s - 25.0, x1)];
                    let q = q.map(|(v, x)| at(v).p + side * (x / mm) + Vec3::new(0.0, 0.0, z / mm));
                    self.quad(q, ink.0.face(), ink.1);
                }
            }
        }
    }

    /// A vertical length of trunking or of tray: as in plan, its width is centred on its point, along the wall, and its depth goes away from it.
    pub(crate) fn trunking_rise(&mut self, p: &TrunkingParams, world: &dyn Fn(Vec2) -> Vec2, rise: f64, mm: f64, (k, h): (Ink, Handle)) {
        let level = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
        let z = (level.min(level + rise), level.max(level + rise));
        let post = |s: &mut Scene, ((x0, x1), (y0, y1)): Part, z: (f64, f64)| {
            let ring = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| world(Vec2::new(x / mm, y / mm)));
            s.prism(&ring, &[], z.0 / mm, z.1 / mm, k, h);
        };
        if !p.usage.is_tray() {
            self.brush = of("ceramic");
            return post(self, ((-p.width_mm / 2.0, p.width_mm / 2.0), (0.0, p.height_mm)), z);
        }
        self.brush = of("galvanised");
        for part in along(p) {
            post(self, part, z);
        }
        if p.usage == TrunkingUsage::WireTray {
            for s in places(z.1 - z.0) {
                for part in open(p, WIRE_MM) {
                    post(self, part, (z.0 + s - WIRE_MM / 2.0, z.0 + s + WIRE_MM / 2.0));
                }
            }
        }
    }
}

fn section(((x0, x1), (y0, y1)): Part, mm: f64) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| (x / mm, y / mm))
}

/// A level tray cables can lie in: its floor, its ends, half its width in drawing units, and the height of a cable in it, mm.
pub(crate) struct Tray {
    floor: i64,
    ends: (Vec2, Vec2),
    half: f64,
    height_mm: f64,
}

pub(crate) fn trays(d: &Drawing) -> Vec<Tray> {
    let mm = HvacUnits::of(d).mm_per_unit;
    let level = d.model.iter().filter_map(|e| Some((e, d.trunking_ends(e.handle)?)));
    level
        .filter(|(_, (p, ..))| p.usage.is_tray() && p.rise_mm.is_none())
        .map(|(e, (p, a, b))| Tray {
            floor: storey(floor_of(d, e)),
            ends: (a, b),
            half: p.width_mm / 2.0 / mm,
            height_mm: p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM) + IN_TRAY_MM,
        })
        .collect()
}

/// Where a cable from `a` to `b` lies in trays: from and to, along it, and its height there, mm; in order, none over another.
pub(crate) fn lying(trays: &[Tray], floor: f64, (a, b): (Vec2, Vec2)) -> Vec<(f64, f64, f64)> {
    let len = a.dist(b);
    if len <= 1e-9 {
        return Vec::new();
    }
    let dir = (b - a) / len;
    let mut all: Vec<(f64, f64, f64)> = trays
        .iter()
        .filter(|t| t.floor == storey(floor))
        .filter_map(|t| {
            let at = |p: Vec2| ((p - a).dot(dir), (p - a).dot(dir.perp()));
            let ((x0, y0), (x1, y1)) = (at(t.ends.0), at(t.ends.1));
            // Along it and in its width all the way.
            if (x1 - x0).abs() <= (y1 - y0).abs() * 4.0 || y0.abs() > t.half || y1.abs() > t.half {
                return None;
            }
            // Its end at a corner of the tray is in the tray.
            let (mut s, mut e) = (x0.min(x1).max(0.0), x0.max(x1).min(len));
            if s < t.half {
                s = 0.0;
            }
            if e > len - t.half {
                e = len;
            }
            (e - s > t.half).then_some((s, e, t.height_mm))
        })
        .collect();
    all.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for (s, e, z) in all {
        let from = out.last().map_or(s, |l| s.max(l.1));
        if e > from {
            out.push((from, e, z));
        }
    }
    out
}
