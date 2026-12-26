//! What the heating load is made of, part of the building by part: each make-up of wall, the roof, the lowest floor, the windows and the doors, with
//! the U it was counted with, where that U comes from and the heat it loses; and the closed zones that no room fills, whose walls are taken for outer ones.

use cadcraft_geom::{Bounds2, Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::{
    DoorKind, FloorOver, Frame, Glazing, HeatLoad, HeatLoadSettings, HeatMethod, Hole, OpeningHeat, Rooms, UsedCoefficients, ValueSource, Walls,
};
use crate::{OpeningParams, WallStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LossKind {
    OuterWall,
    /// A wall to a room that is not heated.
    UnheatedWall,
    /// A wall to a room heated less.
    CoolerWall,
    Roof,
    Floor,
    Window,
    Door,
}

/// Where the U of a part comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LossSource {
    /// The layers of the style drawn.
    Layers,
    /// Given by hand.
    Typed,
    /// The tables for the period of construction: nothing says how the part is made.
    Period,
    /// The table's value for the frame, the glass or the kind of door chosen.
    Chosen,
    /// An estimate of CADCraft, to check.
    Estimate,
}

/// A part of the building that loses heat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LossPart {
    pub kind: LossKind,
    /// The style of the wall or slab drawn there, when there is one.
    pub style: Option<WallStyle>,
    pub frame: Option<Frame>,
    pub glazing: Option<Glazing>,
    pub door: Option<DoorKind>,
    /// Whether the U is the opening's own: the general choice changes nothing to it.
    pub own: bool,
    /// The U it loses with (the ground counted for a floor on it), W/(m².K).
    pub u: f64,
    pub source: LossSource,
    pub area_m2: f64,
    pub watts: f64,
}

impl LossPart {
    pub(super) fn new(kind: LossKind, (u, source): (f64, LossSource), (area_m2, watts): (f64, f64)) -> Self {
        LossPart { kind, style: None, frame: None, glazing: None, door: None, own: false, u, source, area_m2, watts }
    }
    pub(super) fn styled(self, style: Option<&WallStyle>) -> Self {
        LossPart { style: style.cloned(), ..self }
    }
}

/// Adds `p` to the part made the same, or as a new one.
pub(super) fn add(parts: &mut Vec<LossPart>, p: LossPart) {
    if p.area_m2 <= 0.0 {
        return;
    }
    match parts.iter_mut().find(|x| LossPart { area_m2: p.area_m2, watts: p.watts, ..(*x).clone() } == p) {
        Some(x) => (x.area_m2, x.watts) = (x.area_m2 + p.area_m2, x.watts + p.watts),
        None => parts.push(p),
    }
}

/// A value of the settings: typed, else that of the period or an estimate.
fn general(source: ValueSource) -> LossSource {
    match source {
        ValueSource::Typed => LossSource::Typed,
        ValueSource::Table => LossSource::Period,
        ValueSource::Estimate => LossSource::Estimate,
    }
}

impl HeatLoadSettings {
    /// Where the U of an outer wall comes from, as [`HeatLoadSettings::outer_wall_u`] takes it.
    pub(super) fn outer_wall_from(&self, layers: Option<f64>, c: &UsedCoefficients) -> LossSource {
        if layers.is_some() && !(self.wall_u_for_all && self.wall_u.is_some()) { LossSource::Layers } else { general(c.wall.source) }
    }

    /// The same for [`HeatLoadSettings::unheated_wall_u`].
    pub(super) fn unheated_wall_from(&self, layers: Option<f64>, c: &UsedCoefficients) -> LossSource {
        match (layers, self.inner_u) {
            (Some(_), _) => LossSource::Layers,
            (None, Some(_)) => LossSource::Typed,
            (None, None) => general(c.wall.source),
        }
    }

    /// A wall between two heated rooms.
    pub(super) fn inner_wall_from(&self, layers: Option<f64>, c: &UsedCoefficients) -> LossSource {
        if layers.is_some() { LossSource::Layers } else { general(c.inner.source) }
    }

    /// The roof or the floor no known slab gives the U of.
    pub(super) fn slab_from(source: ValueSource) -> LossSource {
        general(source)
    }

    /// The part opening `o` is, which loses as `heat` says over `hole`.
    pub(super) fn opening_part(&self, o: &OpeningParams, hole: &Hole, heat: &OpeningHeat, dt: f64) -> LossPart {
        let t = &o.thermal;
        let door = o.is_door().then(|| t.door.unwrap_or(self.door));
        let general_typed = if door.is_some() { self.door_u } else { self.window_u };
        let typed = heat.own == Some(ValueSource::Typed) || (heat.own.is_none() && general_typed.is_some());
        // The glass of the period when nobody chose one.
        let glass = t.glazing.or(self.glazing);
        let source = if typed {
            LossSource::Typed
        } else if heat.glazed && glass.is_none() {
            LossSource::Period
        } else {
            LossSource::Chosen
        };
        let made = !typed && heat.glazed;
        LossPart {
            door,
            frame: made.then(|| t.frame.unwrap_or(self.frame)),
            glazing: made.then(|| glass.unwrap_or_else(|| self.glazing())),
            own: heat.own.is_some(),
            ..LossPart::new(if door.is_some() { LossKind::Door } else { LossKind::Window }, (heat.u, source), (hole.m2, hole.m2 * heat.u * dt))
        }
    }
}

/// What the period of construction still decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodUse {
    pub parts: Vec<LossKind>,
    /// The thermal bridges added to U, or the G of the express method.
    pub bridges: bool,
    pub express: bool,
}

impl PeriodUse {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && !self.bridges && !self.express
    }
}

impl HeatLoad {
    /// What the period of construction decides in this load.
    pub fn period_use(&self) -> PeriodUse {
        let s = &self.settings;
        if s.method == HeatMethod::Express {
            return PeriodUse { express: s.express_g.is_none() && !self.rooms.is_empty(), ..Default::default() };
        }
        let mut parts: Vec<LossKind> = self.parts.iter().filter(|p| p.source == LossSource::Period).map(|p| p.kind).collect();
        // What a floor over the ground loses depends on whether the building is from before 2001, whatever its U.
        if s.floor_over == FloorOver::Ground && self.parts.iter().any(|p| p.kind == LossKind::Floor) {
            parts.push(LossKind::Floor);
        }
        parts.sort();
        parts.dedup();
        PeriodUse { parts, bridges: s.method == HeatMethod::Envelope && s.bridges_u.is_none() && !self.rooms.is_empty(), express: false }
    }

    /// The area of roof that takes the U of the period, no roof slab whose layers are known being drawn over it, m².
    pub fn roof_by_period_m2(&self) -> f64 {
        self.parts.iter().filter(|p| p.kind == LossKind::Roof && p.source == LossSource::Period).map(|p| p.area_m2).sum::<f64>() + 0.0
    }
}

/// A zone closed by the walls drawn that no room fills: the walls of the rooms on it are counted as outer walls.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BareZone {
    /// A point inside it.
    pub at: Vec2,
    pub area_m2: f64,
    /// The area of wall counted as outer that gives onto it.
    pub walls_m2: f64,
}

/// The side of a cell of the grid the zones are looked for on, mm, and the most cells along a side.
const CELL_MM: f64 = 100.0;
const MOST_CELLS: f64 = 1500.0;
/// The least zone said, m²: a shaft or the gap between a room and its wall is none.
const LEAST_M2: f64 = 1.0;

/// The closed zones without a room, `outer` being the pieces of outer wall: a point just beyond each, its area, m², and its storey.
pub(super) fn bare_zones(rooms: &Rooms, walls: &Walls, outer: &[(Vec2, f64, u64)]) -> Vec<BareZone> {
    let mut storeys: Vec<u64> = Vec::new();
    for o in outer {
        if !storeys.contains(&o.2) {
            storeys.push(o.2);
        }
    }
    storeys.into_iter().flat_map(|storey| bare_zones_on(storey, rooms, walls, outer)).collect()
}

// The plan on a grid, the outside filled in from its edge over what is neither a wall nor a room: what is left is closed.
fn bare_zones_on(storey: u64, rooms: &Rooms, walls: &Walls, outer: &[(Vec2, f64, u64)]) -> Vec<BareZone> {
    let lines = || walls.lines.iter().filter(|w| !crate::storeys_apart(w.3.storey, storey));
    let rooms = || rooms.iter().filter(|r| !crate::storeys_apart(r.3, storey));
    let Some(units) = rooms().next().map(|r| r.1.units) else { return Vec::new() };
    if lines().next().is_none() {
        return Vec::new();
    }
    let corners = lines().flat_map(|w| [w.0, w.1]).chain(rooms().flat_map(|r| r.2.iter().copied()));
    let (b, thick) = (Bounds2::from_points(corners), lines().fold(0.0_f64, |m, w| m.max(w.2)));
    let b = Bounds2 { min: b.min - Vec2::new(thick, thick), max: b.max + Vec2::new(thick, thick) };
    let side = b.width().max(b.height());
    let cell = units.to_units(CELL_MM).max(side / MOST_CELLS);
    if !(side.is_finite() && cell > 0.0) {
        return Vec::new();
    }
    // Two cells around, so that the outside goes all the way round.
    let lo = b.min - Vec2::new(2.0 * cell, 2.0 * cell);
    let (nx, ny) = ((b.width() / cell) as usize + 5, (b.height() / cell) as usize + 5);
    let cell_of = |p: Vec2| {
        let q = (p - lo) / cell;
        (q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < nx && (q.y as usize) < ny).then(|| q.y as usize * nx + q.x as usize)
    };
    let centre = |i: usize| lo + Vec2::new((i % nx) as f64 + 0.5, (i / nx) as f64 + 0.5) * cell;
    const FREE: u32 = 0;
    const TAKEN: u32 = 1;
    const OUTSIDE: u32 = 2;
    let mut grid = vec![FREE; nx * ny];
    for &(from, to, half, _) in lines() {
        let d = (to - from) / from.dist(to).max(1e-9);
        // Its two faces and its middle, as far as the corner it makes with the next one.
        let (from, to) = (from - d * half, to + d * half);
        let steps = (from.dist(to) / (cell * 0.4)).ceil().max(1.0) as usize;
        for (k, side) in (0..=steps).flat_map(|k| [-half, 0.0, half].map(|side| (k, side))) {
            let at = from + (to - from) * (k as f64 / steps as f64) + Vec2::new(-d.y, d.x) * side;
            if let Some(g) = cell_of(at).and_then(|i| grid.get_mut(i)) {
                *g = TAKEN;
            }
        }
    }
    for (_, _, outline, _) in rooms() {
        let rb = Bounds2::from_points(outline.iter().copied());
        let (Some(first), Some(last)) = (cell_of(rb.min), cell_of(rb.max)) else { continue };
        for y in first / nx..=last / nx {
            for i in y * nx + first % nx..=y * nx + last % nx {
                if point_in_polygon(outline, centre(i))
                    && let Some(g) = grid.get_mut(i)
                {
                    *g = TAKEN;
                }
            }
        }
    }
    // Fills from cell `i` with `mark`, and says how many cells it took.
    let mut fill = |i: usize, mark: u32| {
        let (mut todo, mut n) = (vec![i], 0_usize);
        while let Some(i) = todo.pop() {
            match grid.get_mut(i) {
                Some(g) if *g == FREE => *g = mark,
                _ => continue,
            }
            n += 1;
            todo.extend((i % nx > 0).then(|| i - 1));
            todo.extend((i % nx + 1 < nx).then_some(i + 1));
            todo.extend(i.checked_sub(nx));
            todo.extend((i + nx < nx * ny).then_some(i + nx));
        }
        (n, grid.get(i).copied())
    };
    fill(0, OUTSIDE);
    let mut zones: Vec<BareZone> = Vec::new();
    for &(at, m2, _) in outer.iter().filter(|o| o.2 == storey) {
        let Some(i) = cell_of(at) else { continue };
        let next = OUTSIDE + 1 + zones.len() as u32;
        let (n, found) = fill(i, next);
        if n > 0 {
            zones.push(BareZone { at, area_m2: units.area_m2(n as f64 * cell * cell), walls_m2: m2 });
        } else if let Some(z) = found.and_then(|g| g.checked_sub(OUTSIDE + 1)).and_then(|k| zones.get_mut(k as usize)) {
            z.walls_m2 += m2;
        }
    }
    zones.retain(|z| z.area_m2 >= LEAST_M2);
    zones
}
