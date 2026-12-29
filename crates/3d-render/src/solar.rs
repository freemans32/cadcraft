//! Photovoltaic fields: each module where the field says it is (`PvArrayParams::modules`), its rails, and what holds them.

use std::collections::{BTreeMap, HashMap};

use cadcraft_color::Rgb;
use cadcraft_doc::{DeviceKind, EntityKind, Handle, PV_STRING_LAYER, PvArrayParams, PvCells, PvFrame, PvGlass, PvPlaced, PvSupport};
use cadcraft_geom::{Vec2, Vec3};

use crate::finish::of;
use crate::mounts::Module;
use crate::scene::{Ink, Scene, darker};

/// The frame's face round the glass, and the side of a rail, mm.
const RIM_MM: f64 = 14.0;
const RAIL_MM: f64 = 40.0;
/// The band that shows a string on the glass, mm.
const BAND_MM: f64 = 60.0;
/// The most supports along a row.
const MAX_LEGS: usize = 200;

/// What stands under a field: how far apart, how thick, and how far in from its two edges (a share of its depth).
struct Legs {
    every_mm: f64,
    wide_mm: f64,
    inset: f64,
}

fn legs_of(s: PvSupport) -> Option<Legs> {
    match s {
        PvSupport::Ballast => Some(Legs { every_mm: 1200.0, wide_mm: 35.0, inset: 0.06 }),
        PvSupport::Ground => Some(Legs { every_mm: 2500.0, wide_mm: 80.0, inset: 0.18 }),
        PvSupport::Canopy => Some(Legs { every_mm: 5000.0, wide_mm: 180.0, inset: 0.22 }),
        PvSupport::OnRoof | PvSupport::Integrated | PvSupport::Facade => None,
    }
}

impl Scene {
    pub(crate) fn solar(&mut self, p: &PvArrayParams, world: &dyn Fn(Vec2) -> Vec2, mm: f64, (k, h): (Ink, Handle)) {
        let u = |v: f64| v / mm;
        let modules = p.modules();
        let cells = of(match (p.cells, p.glass) {
            (PvCells::Black, PvGlass::Backsheet) => "cellsBlack",
            (PvCells::Black, PvGlass::GlassGlass) => "cellsBlackClear",
            (PvCells::Blue, PvGlass::Backsheet) => "cellsBlue",
            (PvCells::Blue, PvGlass::GlassGlass) => "cellsBlueClear",
        });
        let frame = of(if p.frame == PvFrame::Black { "dark" } else { "chrome" });
        let back = if p.glass == PvGlass::GlassGlass { cells } else { of("ceramic") };
        let (rgb, edge) = (k.face(), Ink { rgb: darker(k.face()), aci7: false });
        // The middle of each module's underside, and the way it faces.
        let mut middles: HashMap<(u32, u32), (Vec3, Vec3)> = HashMap::new();
        let corner = |m: &PvPlaced, j: usize| world(m.corners[j]).to3(u(m.heights_mm[j]));
        for m in &modules {
            let low = [0, 1, 2, 3].map(|j| corner(m, j));
            let (along, up) = ((low[1] - low[0]).normalized(), (low[3] - low[0]).normalized());
            let n = along.cross(up);
            // On a wall it already faces out.
            let n = if n.z < -1e-6 { n * -1.0 } else { n };
            middles.insert((m.row, m.column), ((low[0] + low[2]) * 0.5, n));
            let top = low.map(|q| q + n * u(p.module.thickness_mm));
            let (a, b) = (along * u(RIM_MM), up * u(RIM_MM));
            let glass = [top[0] + a + b, top[1] - a + b, top[2] - a - b, top[3] + a - b];
            self.brush = cells;
            self.quad(glass, rgb, h);
            self.brush = back;
            self.quad(low, rgb, h);
            self.brush = frame;
            for j in 0..4 {
                let q = (j + 1) % 4;
                self.quad([top[j], top[q], glass[q], glass[j]], rgb, h);
                self.quad([low[j], low[q], top[q], top[j]], rgb, h);
                self.seg(top[j], top[q], edge, h);
            }
        }
        self.strings(p, &middles, mm, (k, h));
        // A micro-inverter under the first module of each group it takes.
        if let Some(size) = DeviceKind::MicroInverter.default_box_mm().filter(|_| p.micro_modules > 0) {
            for m in modules.iter().step_by(p.micro_modules as usize) {
                let q = [0, 1, 2, 3].map(|j| corner(m, j));
                self.module_box(&(q, u(p.clearance_mm)), ((q[0] + q[2]) * 0.5).xy(), size, mm, (k, h));
            }
        }
        if p.support == PvSupport::Integrated {
            return;
        }
        self.brush = of("chrome");
        let under = Vec3::Z * u(RAIL_MM / 2.0);
        for r in p.rail_lines() {
            let at = |q: Vec2| world(q).to3(u(r.height_mm)) - under;
            self.bar(at(r.a), at(r.b), u(RAIL_MM), (k, h));
        }
        let Some(legs) = legs_of(p.support) else { return };
        // The first and the last module of each row.
        let mut rows: BTreeMap<u32, (&PvPlaced, &PvPlaced)> = BTreeMap::new();
        for m in &modules {
            let e = rows.entry(m.row).or_insert((m, m));
            (e.0, e.1) = (if m.column < e.0.column { m } else { e.0 }, if m.column > e.1.column { m } else { e.1 });
        }
        // A rack stands under each row; a canopy, under the whole slope.
        let ends =
            |low: (&PvPlaced, &PvPlaced), high: (&PvPlaced, &PvPlaced)| [corner(low.0, 0), corner(low.1, 1), corner(high.1, 2), corner(high.0, 3)];
        let planes: Vec<[Vec3; 4]> = if p.support.in_racks() {
            rows.values().map(|r| ends(*r, *r)).collect()
        } else {
            rows.values().next().zip(rows.values().last()).map(|(low, high)| ends(*low, *high)).into_iter().collect()
        };
        for q in planes {
            self.legs(q, &legs, (u(p.elevation_mm), p.support == PvSupport::Ballast), mm, (k, h));
        }
    }

    /// The strings of a field: the lead from module to module under them, and over the glass, lines of the colour the string has on the plan.
    fn strings(&mut self, p: &PvArrayParams, middles: &HashMap<(u32, u32), (Vec3, Vec3)>, mm: f64, (k, h): (Ink, Handle)) {
        if p.strings.is_empty() {
            return;
        }
        let u = |v: f64| v / mm;
        // The plan's own lines, one for each string of two modules or more, tell its colours.
        let colours: Vec<Rgb> = p
            .generate()
            .unwrap_or_default()
            .iter()
            .filter(|x| x.layer.starts_with(PV_STRING_LAYER) && matches!(x.kind, EntityKind::LwPolyline(_)))
            .map(|x| x.layer.rsplit_once('#').and_then(|(_, hex)| u32::from_str_radix(hex, 16).ok()))
            .map(|c| c.map_or(k.face(), |c| Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)))
            .collect();
        let wired = p.strings.iter().map(|s| s.modules.iter().filter_map(|m| middles.get(m)).collect::<Vec<_>>()).filter(|v| v.len() > 1);
        for (at, rgb) in wired.zip(colours) {
            for w in at.windows(2) {
                let [(a, n), (b, m)] = w else { continue };
                self.brush = of("dark");
                self.bar(*a - *n * u(12.0), *b - *m * u(12.0), u(12.0), (k, h));
                let along = (*b - *a).normalized();
                // From one rack to the next the lead goes down, not through the air.
                if along.dot(*n).abs() > 0.05 {
                    continue;
                }
                let (over, side) = (*n * u(p.module.thickness_mm + 6.0), along.cross(*n) * u(BAND_MM / 2.0));
                // Lines, as the plan's other marks: the real lead is under the modules, so the realistic style shows none.
                for off in [side * -1.0, side * 0.0, side] {
                    self.seg(*a + over + off, *b + over + off, Ink { rgb, aci7: false }, h);
                }
            }
        }
    }

    /// A micro-inverter or an optimiser `size` (thick, wide, deep, mm) fitted under a module at `at`, in its slope, with its two leads.
    pub(crate) fn module_box(&mut self, (q, free): &Module, at: Vec2, size: (f64, f64, f64), mm: f64, (k, h): (Ink, Handle)) {
        let u = |v: f64| v / mm;
        let (along, up) = ((q[1] - q[0]).normalized(), (q[3] - q[0]).normalized());
        let n = along.cross(up);
        let n = if n.z < 0.0 { n * -1.0 } else { n };
        if n.z < 1e-6 {
            return;
        }
        let z = q[0].z - ((at.x - q[0].x) * n.x + (at.y - q[0].y) * n.y) / n.z;
        // Between the module and the roof, as far as there is room.
        let room = free * n.z - u(8.0);
        let thick = if room > u(10.0) { u(size.0).min(room) } else { u(size.0) };
        let (a, b) = (along * u(size.1 / 2.0), up * u(size.2 / 2.0));
        let top = at.to3(z) - n * u(5.0);
        let ring = |c: Vec3| [c - a - b, c + a - b, c + a + b, c - a + b];
        let (low, high) = (ring(top - n * thick), ring(top));
        self.brush = of("sheet");
        self.quad(low, k.face(), h);
        self.quad(high, k.face(), h);
        for j in 0..4 {
            let m = (j + 1) % 4;
            self.quad([low[j], low[m], high[m], high[j]], k.face(), h);
            self.seg(low[j], low[m], Ink { rgb: darker(k.face()), aci7: false }, h);
        }
        self.brush = of("dark");
        for s in [-0.5, 0.5] {
            let from = top - n * (thick / 2.0) + a * s - b;
            self.bar(from, from - up * u(90.0), u(9.0), (k, h));
        }
    }

    /// Pairs of legs down to `ground` under the plane `q` (lower left, lower right, upper right, upper left), a beam on each pair; on a flat
    /// roof they stand on blocks.
    fn legs(&mut self, q: [Vec3; 4], legs: &Legs, (ground, blocks): (f64, bool), mm: f64, (k, h): (Ink, Handle)) {
        let u = |v: f64| v / mm;
        let long = (q[1] - q[0]).len();
        let wide = u(legs.wide_mm);
        let n = ((long / u(legs.every_mm)).ceil().max(1.0) as usize).min(MAX_LEGS);
        let along = (q[1] - q[0]) * (1.0 / long.max(1e-9));
        // In from the ends, so that no leg stands out.
        let first = wide.min(long / 4.0);
        for j in 0..=n {
            let side = along * (first + (long - 2.0 * first) * j as f64 / n as f64);
            let (low, high) = (q[0] + side, q[3] + side);
            let drop = Vec3::Z * (u(RAIL_MM) + wide / 2.0);
            let at = |t: f64| low + (high - low) * t - drop;
            self.brush = of("galvanised");
            self.bar(at(0.02), at(0.98), wide, (k, h));
            for t in [legs.inset, 1.0 - legs.inset] {
                let top = at(t);
                let foot = Vec3::new(top.x, top.y, ground);
                self.brush = of("galvanised");
                if top.z - foot.z > u(20.0) {
                    self.bar(foot, top, wide, (k, h));
                }
                if blocks {
                    let (a, b) = (along.xy() * u(200.0), along.xy().perp() * u(100.0));
                    let c = foot.xy();
                    self.brush = of("concrete");
                    self.prism(&[c - a - b, c + a - b, c + a + b, c - a + b], &[], ground, ground + u(60.0).min((top.z - ground).max(u(10.0))), k, h);
                }
            }
        }
    }
}
