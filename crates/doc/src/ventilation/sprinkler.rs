//! Sprinklers in the rooms: where to put them so that none covers too much, and what is wrong with the ones drawn. The limits are the ones usually
//! quoted for NF EN 12845; the standard was not read, so they are the user's to confirm and to change.
//!
//! It sees the outline of the rooms only: not the beams, the ducts, the racks or the false ceilings that get in the way of the spray.

use cadcraft_geom::{Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::{DeviceKind, HvacUnits, device_of};
use crate::Handle;

/// How fast a fire would grow in the rooms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FireHazard {
    Light,
    #[default]
    Ordinary,
    High,
}

impl FireHazard {
    pub const ALL: [FireHazard; 3] = [FireHazard::Light, FireHazard::Ordinary, FireHazard::High];

    pub fn name(self) -> &'static str {
        match self {
            FireHazard::Light => "light",
            FireHazard::Ordinary => "ordinary",
            FireHazard::High => "high",
        }
    }

    pub fn parse(text: &str) -> Option<FireHazard> {
        FireHazard::ALL.into_iter().find(|h| h.name().eq_ignore_ascii_case(text.trim()))
    }
}

/// How far apart the sprinklers may be.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprinklerRule {
    pub hazard: FireHazard,
    /// The most a sprinkler covers, m².
    pub area_m2: f64,
    /// The most from one to the next, m; half of it to a wall.
    pub spacing_m: f64,
    /// The least from one to the next, m: closer, one wets the other and it opens late.
    pub least_m: f64,
}

impl SprinklerRule {
    /// The usual limits of a hazard, to confirm.
    pub fn of(hazard: FireHazard) -> SprinklerRule {
        let (area_m2, spacing_m) = match hazard {
            FireHazard::Light => (21.0, 4.6),
            FireHazard::Ordinary => (12.0, 4.0),
            FireHazard::High => (9.0, 3.7),
        };
        SprinklerRule { hazard, area_m2, spacing_m, least_m: 2.0 }
    }

    pub fn is_usable(&self) -> bool {
        (1.0..=50.0).contains(&self.area_m2) && (1.0..=10.0).contains(&self.spacing_m) && (0.0..=self.spacing_m).contains(&self.least_m)
    }

    /// The farthest a place of the room may be from a sprinkler: the corner of the largest rectangle one covers, m.
    pub fn reach_m(&self) -> f64 {
        self.spacing_m.hypot((self.area_m2 / self.spacing_m).min(self.spacing_m)) / 2.0
    }
}

impl Default for SprinklerRule {
    fn default() -> Self {
        SprinklerRule::of(FireHazard::default())
    }
}

/// The sprinklers of a room against the rule.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprinklerReport {
    pub handle: String,
    pub space: String,
    /// The level the room is on; empty when it is on none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    pub area_m2: f64,
    pub sprinklers: usize,
    /// The place of the room the farthest from a sprinkler it sees, m; `None` with no sprinkler.
    pub farthest_m: Option<f64>,
    pub ok: bool,
    pub warnings: Vec<String>,
}

/// The sprinklers to add to a room.
#[derive(Clone, Debug, PartialEq)]
pub struct SprinklerSpots {
    pub room: Handle,
    pub name: String,
    /// The height of the room's ceiling, when it is known, mm.
    pub ceiling_mm: Option<f64>,
    pub spots: Vec<Vec2>,
    /// It has sprinklers already: left as it is.
    pub has: bool,
    /// Too large to be filled in one go.
    pub too_large: bool,
}

/// The most sprinklers laid in a room at once.
const MAX_SPOTS: usize = 2000;
/// The step of the places looked at in a room, m, and how many are at the most.
const STEP_M: f64 = 0.25;
const MAX_PLACES: f64 = 4000.0;
/// What is let go by on a distance or an area, for a drawing is never exact.
const SLACK: f64 = 1.005;

/// A room, in metres.
struct Room {
    handle: Handle,
    name: String,
    area_m2: f64,
    ceiling_mm: Option<f64>,
    outline: Vec<Vec2>,
    storey: u64,
}

fn sides(outline: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    outline.iter().copied().zip(outline.iter().copied().cycle().skip(1))
}

/// Whether the spray goes from `a` to `b` without a wall of the room in its way.
fn sees(outline: &[Vec2], a: Vec2, b: Vec2) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).cross(r - p);
    !sides(outline).any(|(p, q)| side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0)
}

/// The distance from `at` to the nearest sprinkler that wets it.
fn nearest(outline: &[Vec2], heads: &[Vec2], at: Vec2) -> f64 {
    let mut best = f64::INFINITY;
    for h in heads {
        let d = h.dist(at);
        if d < best && sees(outline, *h, at) {
            best = d;
        }
    }
    best
}

/// Places spread over a room.
fn places(r: &Room) -> Vec<Vec2> {
    let (low, high) = r.outline.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(l, h), p| (l.min(*p), h.max(*p)));
    let size = high - low;
    let step = STEP_M.max((size.x * size.y / MAX_PLACES).sqrt());
    let count = |d: f64| (d / step).ceil().clamp(1.0, 2.0 * MAX_PLACES) as usize;
    let (nx, ny) = (count(size.x), count(size.y));
    let mut out = Vec::new();
    for i in 0..nx {
        for j in 0..ny {
            let p = low + Vec2::new(size.x * (i as f64 + 0.5) / nx as f64, size.y * (j as f64 + 0.5) / ny as f64);
            if point_in_polygon(&r.outline, p) {
                out.push(p);
            }
        }
    }
    out
}

/// How many rows and columns of rectangles no larger than the rule's cover `long` by `wide`: the fewest, then the squarest.
fn grid(rule: &SprinklerRule, long: f64, wide: f64) -> Option<(usize, usize)> {
    let least = (long / rule.spacing_m / SLACK).ceil().max(1.0);
    let most = (long * rule.spacing_m / rule.area_m2).ceil().max(least);
    if !most.is_finite() || most > MAX_SPOTS as f64 {
        return None;
    }
    let mut best: Option<(usize, f64, (usize, usize))> = None;
    for nu in least as usize..=most as usize {
        let a = long / nu as f64;
        let nv = (wide / rule.spacing_m).max(a * wide / rule.area_m2) / SLACK;
        let nv = nv.ceil().max(1.0);
        if nv > MAX_SPOTS as f64 {
            continue;
        }
        let (n, odd) = (nu * nv as usize, (a - wide / nv).abs());
        if n <= MAX_SPOTS && best.is_none_or(|(m, o, _)| n < m || (n == m && odd < o)) {
            best = Some((n, odd, (nu, nv as usize)));
        }
    }
    best.map(|(.., g)| g)
}

/// A rectangle along the room's longest wall: its two extents.
type Part = ((f64, f64), (f64, f64));

/// The room cut into rectangles by lines through its corners, the first coordinate of `corners` across the cuts; two that follow one another with the
/// same width are one.
fn strips(corners: &[Vec2]) -> Vec<Part> {
    let mut cuts: Vec<f64> = corners.iter().map(|p| p.x).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < CORNER_M);
    let mut out: Vec<Part> = Vec::new();
    for (x0, x1) in cuts.iter().copied().zip(cuts.iter().copied().skip(1)) {
        let x = (x0 + x1) / 2.0;
        let mut hits: Vec<f64> =
            sides(corners).filter(|(a, b)| (a.x < x) != (b.x < x)).map(|(a, b)| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x)).collect();
        hits.sort_by(f64::total_cmp);
        for &[y0, y1] in hits.as_chunks::<2>().0 {
            let same = |p: &&mut Part| (p.0.1 - x0).abs() < CORNER_M && (p.1.0 - y0).abs() < CORNER_M && (p.1.1 - y1).abs() < CORNER_M;
            match out.iter_mut().find(same) {
                Some(p) => p.0.1 = x1,
                None => out.push(((x0, x1), (y0, y1))),
            }
        }
    }
    out
}

/// Corners nearer than this are on one line, m.
const CORNER_M: f64 = 0.05;
/// A room with more corners than this is filled by its box only.
const MAX_CORNERS: usize = 60;

/// Sprinklers in the middle of the rectangles of each part's grid, those out of the room left out.
fn grids(rule: &SprinklerRule, outline: &[Vec2], parts: &[Part], at: impl Fn(f64, f64) -> Vec2) -> Option<Vec<Vec2>> {
    let mut heads = Vec::new();
    for ((u0, u1), (v0, v1)) in parts {
        let (nu, nv) = grid(rule, u1 - u0, v1 - v0)?;
        let (du, dv) = ((u1 - u0) / nu as f64, (v1 - v0) / nv as f64);
        for k in 0..nu * nv {
            let head = at(u0 + du * ((k / nv) as f64 + 0.5), v0 + dv * ((k % nv) as f64 + 0.5));
            if point_in_polygon(outline, head) {
                heads.push(head);
            }
        }
    }
    (heads.len() <= MAX_SPOTS).then_some(heads)
}

/// One more sprinkler in the middle of each part the others leave dry, in a corner or behind an angle of the walls.
fn wet_the_rest(rule: &SprinklerRule, r: &Room, heads: &mut Vec<Vec2>) -> Option<()> {
    let reach = rule.reach_m();
    let mut dry: Vec<Vec2> = places(r).into_iter().filter(|p| nearest(&r.outline, heads, *p) > reach).collect();
    while let Some(first) = dry.first().copied() {
        let part: Vec<Vec2> = dry.iter().copied().filter(|p| first.dist(*p) <= reach && sees(&r.outline, first, *p)).collect();
        let middle = part.iter().fold(Vec2::default(), |s, p| s + *p) / part.len().max(1) as f64;
        let best = part.iter().copied().min_by(|a, b| a.dist(middle).total_cmp(&b.dist(middle)));
        // It wets the place it was put for, or it goes there.
        let head = best.filter(|h| h.dist(first) <= reach && sees(&r.outline, *h, first)).unwrap_or(first);
        dry.retain(|p| nearest(&r.outline, &[head], *p) > reach);
        heads.push(head);
        if heads.len() > MAX_SPOTS {
            return None;
        }
    }
    Some(())
}

/// Where the sprinklers of a room go, m: its box, or the rectangles it is made of cut one way or the other, whichever has the fewest faults, then the
/// fewest sprinklers. `None` when it takes too many.
fn spots(rule: &SprinklerRule, r: &Room) -> Option<Vec<Vec2>> {
    let along = sides(&r.outline).map(|(a, b)| b - a).max_by(|a, b| a.len().total_cmp(&b.len()))?.normalized();
    let across = along.perp();
    let at = |u: f64, v: f64| along * u + across * v;
    let own: Vec<Vec2> = r.outline.iter().map(|p| Vec2::new(p.dot(along), p.dot(across))).collect();
    let extent = |of: fn(&Vec2) -> f64| own.iter().map(of).fold((f64::MAX, f64::MIN), |e, t| (e.0.min(t), e.1.max(t)));
    let mut ways: Vec<Vec<Part>> = vec![vec![(extent(|p| p.x), extent(|p| p.y))]];
    let square = sides(&own).all(|(a, b)| (a.x - b.x).abs().min((a.y - b.y).abs()) < CORNER_M);
    if square && (5..=MAX_CORNERS).contains(&own.len()) {
        ways.push(strips(&own));
        let turned: Vec<Vec2> = own.iter().map(|p| Vec2::new(p.y, p.x)).collect();
        ways.push(strips(&turned).into_iter().map(|(v, u)| (u, v)).collect());
    }
    let fill = |parts: Vec<Part>| {
        let mut heads = grids(rule, &r.outline, &parts, at)?;
        wet_the_rest(rule, r, &mut heads)?;
        let farthest = places(r).iter().map(|p| nearest(&r.outline, &heads, *p)).fold(0.0, f64::max);
        Some((faults(rule, r, &heads, farthest).len(), heads.len(), heads))
    };
    ways.into_iter().filter_map(fill).min_by_key(|(faults, n, _)| (*faults, *n)).map(|(.., heads)| heads)
}

/// What is wrong with the sprinklers of a room.
fn faults(rule: &SprinklerRule, r: &Room, heads: &[Vec2], farthest: f64) -> Vec<String> {
    let name = &r.name;
    if heads.is_empty() {
        return vec![format!("{name}: no sprinkler")];
    }
    let mut out = Vec::new();
    let needed = (r.area_m2 / rule.area_m2 / SLACK).ceil() as usize;
    if heads.len() < needed {
        out.push(format!("{name}: {} sprinkler(s) for {:.1} m², {needed} at least ({} m² each at the most)", heads.len(), r.area_m2, rule.area_m2));
    }
    if !farthest.is_finite() {
        out.push(format!("{name}: a place of the room is reached by no sprinkler"));
    } else if farthest > rule.reach_m() * SLACK + STEP_M / 10.0 {
        out.push(format!("{name}: a place is {farthest:.2} m from the nearest sprinkler, {:.2} m at the most", rule.reach_m()));
    }
    let next: Vec<f64> = heads
        .iter()
        .enumerate()
        .map(|(i, a)| {
            heads.iter().enumerate().filter(|(j, b)| *j != i && sees(&r.outline, *a, **b)).map(|(_, b)| a.dist(*b)).fold(f64::INFINITY, f64::min)
        })
        .filter(|d| d.is_finite())
        .collect();
    let (closest, loosest) = next.iter().fold((f64::INFINITY, 0.0_f64), |(c, l), d| (c.min(*d), l.max(*d)));
    if closest * SLACK < rule.least_m {
        out.push(format!("{name}: two sprinklers are {closest:.2} m apart, {} m at least", rule.least_m));
    }
    if loosest > rule.spacing_m * SLACK {
        out.push(format!("{name}: a sprinkler is {loosest:.2} m from the next one, {} m at the most", rule.spacing_m));
    }
    out
}

impl crate::Drawing {
    /// The rooms of model space, in metres: `only` these, or all of them.
    fn sprinkler_rooms(&self, only: &[Handle]) -> Vec<Room> {
        let to_m = HvacUnits::of(self).mm_per_unit / 1000.0;
        let mut out: Vec<Room> = self
            .model
            .iter()
            .filter(|e| only.is_empty() || only.contains(&e.handle))
            .filter_map(|e| {
                let (sp, outline) = self.space_outline(e.handle)?;
                Some(Room {
                    handle: e.handle,
                    name: sp.name.clone(),
                    area_m2: sp.area_m2(),
                    ceiling_mm: sp.options.ceiling_height_m.map(|m| m * 1000.0),
                    outline: outline.iter().map(|p| *p * to_m).collect(),
                    storey: crate::storey_key(&e.common.xdata),
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// The sprinklers of model space, in metres, each with its storey.
    fn sprinklers(&self) -> Vec<(Vec2, u64)> {
        let to_m = HvacUnits::of(self).mm_per_unit / 1000.0;
        let at = |e: &crate::Entity| match &e.kind {
            crate::EntityKind::Insert(i) => Some((i.insert.xy() * to_m, crate::storey_key(&e.common.xdata))),
            _ => None,
        };
        self.model.iter().filter(|e| device_of(e).is_some_and(|d| d.kind == DeviceKind::Sprinkler)).filter_map(|e| at(e)).collect()
    }

    /// Where sprinklers go in the rooms `only` (all of them when it is empty) that have none.
    pub fn sprinkler_spots(&self, rule: &SprinklerRule, only: &[Handle]) -> Vec<SprinklerSpots> {
        let to_unit = 1000.0 / HvacUnits::of(self).mm_per_unit;
        let drawn = self.sprinklers();
        let fill = |r: Room| {
            let has = drawn.iter().any(|(p, on)| !crate::storeys_apart(*on, r.storey) && point_in_polygon(&r.outline, *p));
            let found = if has { Some(Vec::new()) } else { spots(rule, &r) };
            SprinklerSpots {
                room: r.handle,
                name: r.name,
                ceiling_mm: r.ceiling_mm,
                has,
                too_large: found.is_none(),
                spots: found.unwrap_or_default().into_iter().map(|p| p * to_unit).collect(),
            }
        };
        self.sprinkler_rooms(only).into_iter().map(fill).collect()
    }

    /// The rooms `only` (all of them when it is empty) with the sprinklers drawn in them, and what is wrong there.
    pub fn sprinkler_reports(&self, rule: &SprinklerRule, only: &[Handle]) -> Vec<SprinklerReport> {
        let drawn = self.sprinklers();
        let check = |r: Room| {
            let heads: Vec<Vec2> =
                drawn.iter().filter(|(p, on)| !crate::storeys_apart(*on, r.storey) && point_in_polygon(&r.outline, *p)).map(|(p, _)| *p).collect();
            let farthest =
                if heads.is_empty() { f64::INFINITY } else { places(&r).iter().map(|p| nearest(&r.outline, &heads, *p)).fold(0.0, f64::max) };
            let warnings = faults(rule, &r, &heads, farthest);
            SprinklerReport {
                handle: r.handle.hex(),
                space: r.name,
                level: self.level_name(r.handle),
                area_m2: (r.area_m2 * 100.0).round() / 100.0,
                sprinklers: heads.len(),
                farthest_m: farthest.is_finite().then_some((farthest * 100.0).round() / 100.0),
                ok: warnings.is_empty(),
                warnings,
            }
        };
        self.sprinkler_rooms(only).into_iter().map(check).collect()
    }
}
