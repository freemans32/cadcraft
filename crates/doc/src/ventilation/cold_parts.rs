//! What puts the sandwich panels of cold rooms together, counted from the plan: the U channels the walls stand in, the angles inside the corners with the
//! cover clipped on them, the shells where three of them meet, the skirting, the angles outside the corners, and the panels of the ceiling with the Ts that
//! carry them, and those of the floor. Lengths as laid, nothing added for the cuts.
//!
//! The panels of a ceiling span 6 m at the most by default, what makers' sheets give for 100 mm (5.50 m for 80 mm); no sheet read gives the distance between
//! the hangers of a T: 1.20 m to start with. Both are changed on the ceiling.

use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use serde::{Deserialize, Serialize};

use super::arch_takeoff::path_length;
use super::{CeilingParams, HvacUnits, SlabParams, invalid, middle_of, slab_of};
use crate::{ColdPanel, Drawing, EntityKind, Result, wall_of};

/// How far a room's outline may be from the face of its walls, mm.
const REACH_MM: f64 = 100.0;
/// An opening that goes down to the floor has no sill higher than this, mm.
const SILL_MM: f64 = 50.0;

/// How the panels of a ceiling are laid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelLayout {
    /// The width a panel covers, and the longest one, mm: past it, Ts carry the ends of shorter ones, all as long.
    pub width_mm: f64,
    pub length_mm: f64,
    /// The direction of the panels, degrees, and how much of the first one is left out, mm.
    pub angle_deg: f64,
    pub shift_mm: f64,
    /// Between the hangers of a T, mm.
    pub hanger_mm: f64,
}

impl Default for PanelLayout {
    fn default() -> Self {
        PanelLayout { width_mm: 1150.0, length_mm: 6000.0, angle_deg: 0.0, shift_mm: 0.0, hanger_mm: 1200.0 }
    }
}

/// The panels of a ceiling as laid: the joints along them, the Ts across them and the hangers of those, in the slab's coordinates.
pub struct LaidPanels {
    pub joints: Vec<(Vec2, Vec2)>,
    pub tees: Vec<(Vec2, Vec2)>,
    pub hangers: Vec<Vec2>,
    /// How many panels, cut ones included, and how long each is, mm.
    pub count: usize,
    pub length_mm: f64,
}

impl PanelLayout {
    /// The usual layout over `outline`: the panels across the room, along the shorter side of its box.
    pub fn over(outline: &[Vec2]) -> PanelLayout {
        let b = cadcraft_geom::Bounds2::from_points(outline.iter().copied());
        PanelLayout { angle_deg: if b.width() > b.height() { 90.0 } else { 0.0 }, ..PanelLayout::default() }
    }

    pub fn validate(&self) -> Result<()> {
        let within = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !within(self.width_mm, 300.0, 3000.0) || !within(self.length_mm, 500.0, 20_000.0) {
            return Err(invalid("A ceiling panel is 300 to 3000 mm wide and 0.5 to 20 m long."));
        }
        if !within(self.hanger_mm, 300.0, 6000.0) || !within(self.shift_mm, 0.0, self.width_mm) || !self.angle_deg.is_finite() {
            return Err(invalid("The hangers of a T are 300 to 6000 mm apart, and the shift of the panels is at most their width."));
        }
        Ok(())
    }

    /// The panels over `outline`, none where one of `holes` takes its whole place; `None` when there would be too many.
    pub fn lay(&self, outline: &[Vec2], holes: &[Vec<Vec2>], units: HvacUnits) -> Option<LaidPanels> {
        let mut grid = CeilingParams::new("P", outline.to_vec(), units);
        (grid.angle_deg, grid.origin) = (self.angle_deg, *outline.first()?);
        let (lo, hi) = grid.frame_bounds();
        let span = (hi.x - lo.x) * units.mm_per_unit;
        // Rounded so that a room of twice the length takes two panels.
        let along = (span / self.length_mm - 1e-6).ceil().max(1.0);
        (grid.tile_x_mm, grid.tile_y_mm) = (span / along, self.width_mm);
        grid.origin = grid.out_of_frame(Vec2::new(lo.x, lo.y - units.to_units(self.shift_mm)));
        // (Counted whole: a strip a hair wide has its row of panels too.)
        let rows = ((hi.y - lo.y) * units.mm_per_unit / self.width_mm).ceil() + 1.0;
        if !along.is_finite() || along * rows > 10_000.0 {
            return None;
        }
        let tees = grid.lines(true);
        let step = units.to_units(self.hanger_mm);
        let hangers = tees.iter().flat_map(|(a, b)| {
            let n = (a.dist(*b) / step - 1e-6).ceil().max(1.0) as usize;
            (1..n).map(move |k| a.lerp(*b, k as f64 / n as f64))
        });
        let n = grid.tiles_around(holes);
        Some(LaidPanels { joints: grid.lines(false), hangers: hangers.collect(), tees, count: n.whole + n.cut, length_mm: grid.tile_x_mm })
    }
}

/// A part that puts the panels together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPart {
    pub part: String,
    /// The thickness of the panels it is for, mm; none when it does not follow it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_m: Option<f64>,
}

/// The parts, in the order they are put up.
pub const PANEL_PARTS: [&str; 10] = [
    "Floor U channel",
    "Skirting",
    "Inside corner angle (no. 1)",
    "Inside corner cover (no. 2)",
    "Corner shell",
    "Outside corner angle",
    "Ceiling panel",
    "Ceiling T",
    "Hanger of a ceiling T",
    "Floor panel",
];
/// Their places in it.
const CHANNEL: usize = 0;
const SKIRTING: usize = 1;
const ANGLE: usize = 2;
const COVER: usize = 3;
const SHELL: usize = 4;
const OUTSIDE: usize = 5;
const PANEL: usize = 6;
const TEE: usize = 7;
const HANGER: usize = 8;
const FLOOR: usize = 9;

#[derive(Default)]
struct Parts(std::collections::BTreeMap<(usize, u64), (usize, f64)>);

impl Parts {
    fn add(&mut self, part: usize, panel_mm: f64, count: usize, length_mm: f64) {
        let q = self.0.entry((part, (panel_mm * 10.0).round() as u64)).or_default();
        *q = (q.0 + count, q.1 + length_mm);
    }

    fn list(self) -> Vec<PanelPart> {
        let one = |((part, mm), (count, length)): ((usize, u64), (usize, f64))| {
            (count > 0 || length > 0.0).then(|| PanelPart {
                part: PANEL_PARTS.get(part).copied().unwrap_or_default().into(),
                panel_mm: (mm > 0).then_some(mm as f64 / 10.0),
                count: (count > 0).then_some(count),
                length_m: (length > 0.0).then_some((length / 10.0).round() / 100.0),
            })
        };
        self.0.into_iter().filter_map(one).collect()
    }
}

/// A wall of panels, in millimetres of the drawing.
struct Wall {
    quads: Vec<Vec<Vec2>>,
    panel_mm: f64,
    height_mm: f64,
    storey: u64,
}

/// What of the line from `a` along the unit vector `d` is in the convex `quad`, mm from `a`.
fn through(quad: &[Vec2], a: Vec2, d: Vec2) -> Option<(f64, f64)> {
    let turn = shoelace(quad).signum();
    let (mut lo, mut hi) = (f64::MIN, f64::MAX);
    for (p, q) in quad.iter().zip(quad.iter().cycle().skip(1)) {
        let side = *q - *p;
        let (out, speed) = (side.cross(a - *p) * turn, side.cross(d) * turn);
        if speed.abs() < 1e-9 * side.len() {
            if out < 0.0 {
                return None;
            }
        } else if speed > 0.0 {
            lo = lo.max(-out / speed);
        } else {
            hi = hi.min(-out / speed);
        }
    }
    (hi - lo > 1e-6).then_some((lo, hi))
}

/// A side of a room, in millimetres: from `a` along `d`, the outside on the side of `n`, and what of it is along panels.
struct Side<'a> {
    a: Vec2,
    d: Vec2,
    n: Vec2,
    len: f64,
    on: Vec<(f64, f64)>,
    /// The walls it runs along, each from where to where.
    walls: Vec<((f64, f64), &'a Wall)>,
}

impl<'a> Side<'a> {
    fn new(a: Vec2, b: Vec2, walls: &[&'a Wall]) -> Side<'a> {
        let len = a.dist(b);
        let d = (b - a) / len.max(1e-9);
        let n = -d.perp();
        let mut on: Vec<(f64, f64)> = Vec::new();
        let mut along = Vec::new();
        for w in walls {
            for (q, step) in w.quads.iter().flat_map(|q| [5.0, REACH_MM / 2.0, REACH_MM].map(|s| (q, s))) {
                if let Some((u, v)) = through(q, a + n * step, d).map(|(u, v)| (u.max(0.0), v.min(len))).filter(|(u, v)| v - u > 1.0) {
                    // The wall it runs along, not one it meets.
                    if v - u > w.panel_mm * 1.5 || v - u > 0.9 * len {
                        on.push((u, v));
                        along.push(((u, v), *w));
                    }
                }
            }
        }
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (u, v) in on {
            match joined.last_mut() {
                Some(l) if u <= l.1 + 1.0 => l.1 = l.1.max(v),
                _ => joined.push((u, v)),
            }
        }
        Side { a, d, n, len, on: joined, walls: along }
    }

    /// The wall it runs along at `at` mm from its start, or the nearest to there.
    fn wall(&self, at: f64) -> Option<&'a Wall> {
        let off = |(u, v): (f64, f64)| (u - at).max(at - v).max(0.0);
        self.walls.iter().min_by(|x, y| off(x.0).total_cmp(&off(y.0))).map(|x| x.1)
    }

    fn along(&self) -> f64 {
        self.on.iter().map(|(u, v)| v - u).sum()
    }

    /// What the doors take of it, mm.
    fn doors(&self, doors: &[(Vec2, f64, u64)]) -> f64 {
        let reach = self.walls.iter().map(|w| w.1.panel_mm).fold(0.0, f64::max) + REACH_MM;
        let mine = doors.iter().filter(|(c, _, _)| {
            let (x, y) = ((*c - self.a).dot(self.d), (*c - self.a).dot(self.n));
            (0.0..=reach).contains(&y) && self.on.iter().any(|(u, v)| (*u..=*v).contains(&x))
        });
        mine.map(|x| x.1).sum()
    }

    /// How far out the panel's other face is at `at` mm from its start.
    fn outer(&self, at: f64) -> Option<f64> {
        let w = self.wall(at)?;
        let cuts = w.quads.iter().filter_map(|q| through(q, self.a + self.d * at, self.n));
        cuts.filter(|(lo, hi)| *lo <= REACH_MM && *hi > 1.0).map(|c| c.1).max_by(f64::total_cmp)
    }
}

/// Whether the walls of two sides that meet at the end of `s` make a corner that is seen from outside: none goes on past it.
fn seen_outside(s: &Side, next: &Side, all: &[&Vec<Vec2>]) -> bool {
    let back = |len: f64| (len / 2.0).min(REACH_MM);
    let (Some(p), Some(q)) = (s.outer(s.len - back(s.len)), next.outer(back(next.len))) else { return false };
    let det = s.n.cross(next.n);
    let corner = next.a + Vec2::new(p * next.n.y - q * s.n.y, q * s.n.x - p * next.n.x) / det;
    let inside = |v: Vec2| all.iter().any(|w| point_in_polygon(w, v));
    let (e, far) = (15.0, 45.0);
    !inside(corner + s.d * far - s.n * e) && !inside(corner - next.d * far - next.n * e)
}

impl Drawing {
    /// The ceiling (or the floor) of sandwich panels drawn over `middle` on `storey`.
    pub fn panel_slab_at(&self, middle: Vec2, on: u64, ceiling: bool) -> Option<(crate::Handle, SlabParams)> {
        self.model.iter().filter(|e| crate::storey_key(&e.common.xdata) == on).find_map(|e| {
            let p = slab_of(e).filter(|p| if ceiling { p.is_panel_ceiling() } else { p.is_panel_floor() })?;
            self.slab_contains(e.handle, &[middle]).then_some((e.handle, p))
        })
    }

    /// How high the underside of a ceiling over `outline` is, mm: the height of the room it covers, else of the cold room walls it stands on.
    pub fn panel_ceiling_height_mm(&self, outline: &[Vec2], on: u64) -> Option<f64> {
        let middle = middle_of(outline)?;
        let here = || self.model.iter().filter(|e| !crate::storeys_apart(crate::storey_key(&e.common.xdata), on));
        let room = here().find_map(|e| {
            let (p, room) = self.space_outline(e.handle)?;
            p.options.ceiling_height_m.filter(|_| point_in_polygon(&room, middle)).map(|h| h * 1000.0)
        });
        let around = cadcraft_geom::Bounds2::from_points(outline.iter().copied());
        let walls = here().filter_map(|e| {
            let w = wall_of(e).filter(|w| ColdPanel::of(&w.style).is_some())?;
            let b = around.expand(HvacUnits::of(self).to_units(w.style.thickness() + REACH_MM));
            // (A wall that goes past the ceiling at both ends has no corner by it.)
            let sides: [&dyn Fn(Vec2) -> f64; 4] = [&|p| p.x - b.min.x, &|p| b.max.x - p.x, &|p| p.y - b.min.y, &|p| b.max.y - p.y];
            let quads = crate::ifc::wall_quads(e);
            let near = quads.iter().any(|q| !sides.iter().fold(q.to_vec(), |ring, keep| crate::entity::clip_half_plane(&ring, keep)).is_empty());
            near.then_some(w.height)
        });
        room.or_else(|| walls.max_by(f64::total_cmp))
    }

    /// The parts that put together the sandwich panels of `space`: those of the walls, of the rooms most of whose walls are such panels, and of the
    /// ceilings.
    pub fn panel_parts(&self, space: &crate::Space) -> Vec<PanelPart> {
        let mut parts = Parts::default();
        let Some(store) = self.space(space) else { return Vec::new() };
        let mm = HvacUnits::of(self).mm_per_unit;
        let storey = |e: &crate::Entity| crate::storey_key(&e.common.xdata);
        let big = |v: &[Vec2]| v.iter().map(|p| *p * mm).collect::<Vec<_>>();
        let mut walls = Vec::new();
        let mut handles = std::collections::BTreeSet::new();
        let mut every: Vec<(u64, Vec<Vec2>)> = Vec::new();
        for e in store.iter() {
            let Some(w) = wall_of(e) else { continue };
            let quads: Vec<_> = crate::ifc::wall_quads(e).iter().map(|q| big(q)).collect();
            every.extend(quads.iter().map(|q| (storey(e), q.clone())));
            let Some(p) = ColdPanel::of(&w.style) else { continue };
            parts.add(CHANNEL, p.thickness_mm, 0, path_length(&w.centreline(), w.closed) * w.units.mm_per_unit);
            handles.insert(e.handle);
            walls.push(Wall { quads, panel_mm: p.thickness_mm, height_mm: w.height, storey: storey(e) });
        }
        let mut doors = Vec::new();
        for e in store.iter().filter(|_| !walls.is_empty()) {
            let Some((p, hit)) = self.opening_host(e.handle).filter(|(_, hit)| handles.contains(&hit.wall)) else { continue };
            let (EntityKind::Insert(i), Some(w)) = (&e.kind, self.entity(hit.wall).and_then(|e| wall_of(e))) else { continue };
            if p.sill_mm < SILL_MM {
                doors.push((i.insert.xy() * mm, p.width_mm, storey(e)));
                parts.add(CHANNEL, w.style.thickness(), 0, -p.width_mm);
            }
        }
        let panels: Vec<(crate::Handle, u64, SlabParams)> = store.iter().filter_map(|e| Some((e.handle, storey(e), slab_of(e)?))).collect();
        let (ceilings, others): (Vec<_>, Vec<_>) = panels.into_iter().partition(|(_, _, p)| p.is_panel_ceiling());
        for (_, _, p) in others.iter().filter(|(_, _, p)| p.is_panel_floor()) {
            let Some(laid) = p.laid_panels() else { continue };
            parts.add(FLOOR, p.thickness_mm, laid.count, laid.count as f64 * laid.length_mm);
        }
        for (_, _, p) in &ceilings {
            let Some(laid) = p.laid_panels() else { continue };
            let tees: f64 = laid.tees.iter().map(|(a, b)| a.dist(*b)).sum();
            parts.add(PANEL, p.thickness_mm, laid.count, laid.count as f64 * laid.length_mm);
            parts.add(TEE, 0.0, 0, tees * p.units.mm_per_unit);
            parts.add(HANGER, 0.0, laid.hangers.len(), 0.0);
        }
        for e in store.iter().filter(|_| !walls.is_empty()) {
            let Some((room, outline)) = self.space_outline(e.handle) else { continue };
            let on = storey(e);
            let ceiling =
                middle_of(&outline).is_some_and(|m| ceilings.iter().any(|(h, s, _)| !crate::storeys_apart(*s, on) && self.slab_contains(*h, &[m])));
            let near: Vec<&Wall> = walls.iter().filter(|w| !crate::storeys_apart(w.storey, on)).collect();
            let all: Vec<&Vec<Vec2>> = every.iter().filter(|w| !crate::storeys_apart(w.0, on)).map(|w| &w.1).collect();
            let doors: Vec<_> = doors.iter().filter(|x| !crate::storeys_apart(x.2, on)).copied().collect();
            let mut outline = big(&outline);
            if shoelace(&outline) < 0.0 {
                outline.reverse();
            }
            let next = outline.iter().cycle().skip(1);
            let sides: Vec<Side> = outline.iter().zip(next).filter(|(a, b)| a.dist(**b) > 1.0).map(|(a, b)| Side::new(*a, *b, &near)).collect();
            room_parts(&mut parts, &sides, &doors, &all, room.options.ceiling_height_m.map(|h| h * 1000.0), ceiling);
        }
        parts.list()
    }

    /// Why some of `parts` are not counted: the rooms they are read from are not drawn as such.
    pub fn panel_notes(&self, space: &crate::Space, parts: &[PanelPart]) -> Vec<String> {
        let Some(store) = self.space(space) else { return Vec::new() };
        let mut out = Vec::new();
        if store.iter().any(|e| wall_of(e).is_some_and(|w| ColdPanel::of(&w.style).is_some()))
            && !parts.iter().any(|p| p.part == PANEL_PARTS[SKIRTING])
        {
            out.push("Put a room (a space) in the cold room to count the skirtings and the corner angles.".into());
        }
        out
    }
}

/// The parts seen in a room, and those outside its corners, when most of its walls are panels.
fn room_parts(parts: &mut Parts, sides: &[Side], doors: &[(Vec2, f64, u64)], all: &[&Vec<Vec2>], height_mm: Option<f64>, ceiling: bool) {
    let along: f64 = sides.iter().map(Side::along).sum();
    if along < 0.5 * sides.iter().map(|s| s.len).sum::<f64>() {
        return;
    }
    parts.add(SKIRTING, 0.0, 0, (along - sides.iter().map(|s| s.doors(doors)).sum::<f64>()).max(0.0));
    if ceiling {
        parts.add(ANGLE, 0.0, 0, along);
        parts.add(COVER, 0.0, 0, along);
    }
    for (s, next) in sides.iter().zip(sides.iter().cycle().skip(1)) {
        let ends = s.on.last().is_some_and(|x| x.1 > s.len - REACH_MM) && next.on.first().is_some_and(|x| x.0 < REACH_MM);
        let (Some(a), Some(b), true) = (s.wall(s.len), next.wall(0.0), ends) else { continue };
        let turn = s.d.cross(next.d);
        if turn.abs() < 0.1 {
            continue;
        }
        let height = height_mm.unwrap_or(a.height_mm.min(b.height_mm));
        if turn < 0.0 {
            // A corner that comes into the room is covered as one outside is.
            parts.add(OUTSIDE, a.panel_mm.max(b.panel_mm), 0, height);
            continue;
        }
        parts.add(ANGLE, 0.0, 0, height);
        parts.add(COVER, 0.0, 0, height);
        if ceiling {
            parts.add(SHELL, 0.0, 1, 0.0);
        }
        if seen_outside(s, next, all) {
            parts.add(OUTSIDE, a.panel_mm.max(b.panel_mm), 0, a.height_mm.max(b.height_mm));
        }
    }
}
