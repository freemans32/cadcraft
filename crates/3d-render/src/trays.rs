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
    /// A level cable tray along `path`, the bottom of its section at the path; its straight part is from `ends.0` to `ends.1`, its sides open at `mouths`.
    pub(crate) fn tray(&mut self, p: &TrunkingParams, path: &[Station], (ends, mouths): ((Vec3, Vec3), &[Mouth]), mm: f64, ink: (Ink, Handle)) {
        self.brush = of("galvanised");
        for part in along(p) {
            let open: Vec<&Mouth> = mouths.iter().filter(|m| m.cuts(part)).collect();
            for piece in between(path, ends, &open) {
                self.carry(&piece, &section(part, mm), true, ink);
            }
        }
        let len = (ends.1 - ends.0).len();
        if len <= 1e-9 {
            return;
        }
        let dir = (ends.1 - ends.0) * (1.0 / len);
        let side = Vec3::new(-dir.y, dir.x, 0.0);
        for s in places(len * mm) {
            let at = |v: f64| Station::at(ends.0 + dir * (v / mm));
            if p.usage == TrunkingUsage::WireTray {
                let here = |part: &Part| !mouths.iter().any(|m| m.cuts(*part) && m.from <= s / mm && s / mm <= m.to);
                for part in open(p, WIRE_MM).into_iter().filter(here) {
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

/// Where a branch comes into the side of a tray: from and to, drawing units along its straight part, and whether that is its left side.
pub(crate) struct Mouth {
    pub from: f64,
    pub to: f64,
    left: bool,
}

impl Mouth {
    /// Whether it cuts a part of the section: those that stand on its side.
    fn cuts(&self, ((x0, x1), (y0, _)): Part) -> bool {
        y0 > 0.0 && (x0 + x1 > 0.0) == self.left
    }
}

/// The lengths of `path` left between the mouths, which are in order along its straight part.
fn between(path: &[Station], ends: (Vec3, Vec3), mouths: &[&Mouth]) -> Vec<Vec<Station>> {
    let len = (ends.1 - ends.0).len();
    let place = |p: Vec3| path.iter().position(|s| (s.p - p).len() < 1e-6 * len.max(1.0));
    let (Some(first), Some(last)) = (place(ends.0), place(ends.1)) else { return vec![path.to_vec()] };
    if mouths.is_empty() || len <= 1e-9 {
        return vec![path.to_vec()];
    }
    let at = |x: f64| Station { p: ends.0 + (ends.1 - ends.0) * (x / len), ..path[first] };
    let (mut out, mut piece) = (Vec::new(), path[..=first].to_vec());
    for m in mouths {
        piece.push(at(m.from));
        out.push(std::mem::replace(&mut piece, vec![at(m.to)]));
    }
    piece.extend_from_slice(&path[last..]);
    out.push(piece);
    out
}

/// The mouths of the tray from `a` to `b`, along its straight part `span`: where another at its height ends on its side.
pub(crate) fn mouths(trays: &[Tray], floor: f64, p: &TrunkingParams, (a, b): (Vec2, Vec2), span: (f64, f64)) -> Vec<Mouth> {
    let (len, height) = (a.dist(b), p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM) + IN_TRAY_MM);
    if len <= 1e-9 || !p.usage.is_tray() {
        return Vec::new();
    }
    let (dir, half) = ((b - a) / len, p.units.to_units(p.width_mm) / 2.0);
    let at = |v: Vec2| ((v - a).dot(dir), (v - a).dot(dir.perp()));
    let mut all: Vec<Mouth> = Vec::new();
    for t in trays.iter().filter(|t| t.floor == storey(floor) && t.height_mm.iter().any(|h| (h - height).abs() < 1.0)) {
        for (end, other) in [t.ends, (t.ends.1, t.ends.0)] {
            let ((x, y), (_, away)) = (at(end), at(other));
            let (from, to) = (x - t.half - span.0, x + t.half - span.0);
            // It ends on this one, comes from beyond its side, and has room between its ends.
            if y.abs() <= half * 1.1 && away.abs() > half * 1.1 && from > 0.0 && to < span.1 - span.0 {
                all.push(Mouth { from, to, left: away > 0.0 });
            }
        }
    }
    all.sort_by(|m, n| m.from.total_cmp(&n.from));
    // Two that meet are one.
    all.dedup_by(|n, m| m.left == n.left && n.from <= m.to && {
        m.to = m.to.max(n.to);
        true
    });
    all
}

fn section(((x0, x1), (y0, y1)): Part, mm: f64) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| (x / mm, y / mm))
}

/// A level tray cables can lie in: its floor, its ends, half its width in drawing units, and the height of a cable in it, mm.
pub(crate) struct Tray {
    floor: i64,
    ends: (Vec2, Vec2),
    half: f64,
    /// Where cables lie in it at its two ends, mm.
    height_mm: [f64; 2],
}

/// A stretch of a cable in a tray: from and to, along it, and its height there at each, mm.
pub(crate) type Lying = (f64, f64, f64, f64);

pub(crate) fn trays(d: &Drawing) -> Vec<Tray> {
    let mm = HvacUnits::of(d).mm_per_unit;
    let level = d.model.iter().filter_map(|e| Some((e, d.trunking_ends(e.handle)?)));
    level
        .filter(|(_, (p, ..))| p.usage.is_tray() && p.rise_mm.is_none())
        .map(|(e, (p, a, b))| Tray {
            floor: storey(floor_of(d, e)),
            ends: (a, b),
            half: p.width_mm / 2.0 / mm,
            height_mm: {
                let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
                [low + IN_TRAY_MM, p.end_level_mm.unwrap_or(low) + IN_TRAY_MM]
            },
        })
        .collect()
}

/// Where a cable from `a` to `b` lies in trays: from and to, along it, and its height there, mm; in order, none over another.
pub(crate) fn lying(trays: &[Tray], floor: f64, (a, b): (Vec2, Vec2)) -> Vec<Lying> {
    let len = a.dist(b);
    if len <= 1e-9 {
        return Vec::new();
    }
    let dir = (b - a) / len;
    let mut all: Vec<Lying> = trays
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
            // The height of the tray where a place of the cable is beside it.
            let z = |x: f64| t.height_mm[0] + (t.height_mm[1] - t.height_mm[0]) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            (e - s > t.half).then_some((s, e, z(s), z(e)))
        })
        .collect();
    all.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out: Vec<Lying> = Vec::new();
    for (s, e, z0, z1) in all {
        let from = out.last().map_or(s, |l| s.max(l.1));
        if e > from {
            out.push((from, e, z0 + (z1 - z0) * (from - s) / (e - s), z1));
        }
    }
    out
}
