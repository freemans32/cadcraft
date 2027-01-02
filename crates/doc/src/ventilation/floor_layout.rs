//! The heated floors a heating load asks for: for each room the spacing that gives its power, the loops it takes, and their way from the manifold. The ways
//! are found first, the nearest loop first, each round those before it; the loops then cover what the ways leave. Nothing is drawn here.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use cadcraft_geom::{Bounds2, Vec2, point_in_polygon};
use cadcraft_hvac::FloorBuild;

use super::floor_path::{Cells, LEAD_MM, Region, TUBE_CLEAR_MM, beside, best_cells};
use super::radiators::free_walls;
use super::slab::block_to_world;
use super::{
    EquipmentKind, FloorLoopParams, FloorShape, HeatLoad, HvacUnits, MAX_MANIFOLD_OUTLETS, RadiatorAsk, RoomLoad, SlabKind, StructKind, equipment_of,
    floor_loop_of, furniture_of, invalid, manifold_length_mm, sanitary_of, slab_of, space_of, struct_of,
};
use crate::{Drawing, EntityKind, Handle, Insert, OpeningKind, OpeningParams, Result};

/// The ways from the manifold are found on squares this wide, mm: two tubes, and as much between two ways.
const WAY_MM: f64 = 2.0 * LEAD_MM;
/// The axis of a way stays this far from a wall, mm.
const WAY_CLEAR_MM: f64 = LEAD_MM / 2.0 + TUBE_CLEAR_MM;
/// How far a way may go under a partition, squares, and what each costs next to one on a free floor (along a wall, elsewhere).
const UNDER_WALL: usize = 7;
const COST_WALL: u32 = 400;
const COST_EDGE: u32 = 10;
const COST_OPEN: u32 = 20;
const EDGE_MM: f64 = 300.0;
/// A chimney or a stove is kept this much further than the rest, mm (200 mm in all, NF EN 1264-4 as makers quote it).
const FIRE_MM: f64 = 150.0;
/// The most squares, and the most loops of a room.
const MAX_SQUARES: usize = 4_000_000;
const MAX_LOOPS: usize = 40;
/// A loop that would heat less is not worth its outlet, m².
const MIN_LOOP_M2: f64 = 1.0;
/// The most a covering may resist over a heated floor, m².K/W.
const MAX_COVERING_R: f64 = 0.15;
/// The furniture that never moves.
const FIXED: [&str; 9] = ["baseUnit", "worktop", "island", "tallUnit", "wardrobe", "fireplace", "woodStove", "barCounter", "reception"];

/// The floors to lay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorAsk {
    pub shape: FloorShape,
    /// The spacings to choose from, mm: by steps of 50 mm.
    pub min_pitch_mm: f64,
    pub max_pitch_mm: f64,
    /// The longest loop, m, there and back; and the most it may lose, kPa.
    pub max_length_m: f64,
    pub max_loss_kpa: f64,
    pub edge_mm: f64,
    pub depth_mm: f64,
    pub build: FloorBuild,
    /// A room on a slab whose covering is known has that covering, in place of the one of `build`.
    pub covering_of_slab: bool,
}

impl Default for FloorAsk {
    fn default() -> Self {
        FloorAsk {
            shape: FloorShape::Spiral,
            min_pitch_mm: 100.0,
            max_pitch_mm: 200.0,
            max_length_m: 120.0,
            max_loss_kpa: 25.0,
            edge_mm: 100.0,
            depth_mm: 65.0,
            build: FloorBuild::default(),
            covering_of_slab: true,
        }
    }
}

impl FloorAsk {
    fn check(&self) -> Result<()> {
        let step = |v: f64| v.is_finite() && (100.0..=350.0).contains(&v) && (v / 50.0).fract().abs() < 1e-9;
        if !step(self.min_pitch_mm) || !step(self.max_pitch_mm) || self.min_pitch_mm > self.max_pitch_mm {
            return Err(invalid("The spacings of a heated floor are 100 to 350 mm, by steps of 50 mm."));
        }
        let limits = (20.0..=500.0).contains(&self.max_length_m)
            && (1.0..=200.0).contains(&self.max_loss_kpa)
            && (TUBE_CLEAR_MM..=1000.0).contains(&self.edge_mm);
        if !(0.0..=1000.0).contains(&self.depth_mm) {
            return Err(invalid("The tube of a heated floor is 0 to 1000 mm under the finished floor."));
        }
        if !limits {
            return Err(invalid("A loop is 20 to 500 m long at the most, loses 1 to 200 kPa at the most and stays 50 to 1000 mm from the walls."));
        }
        self.build.check().map_err(|e| invalid(e.to_string()))
    }

    /// The spacings, the widest first.
    fn pitches(&self) -> impl Iterator<Item = f64> {
        let (lo, n) = (self.min_pitch_mm, ((self.max_pitch_mm - self.min_pitch_mm) / 50.0).round() as i32);
        (0..=n).rev().map(move |k| lo + 50.0 * f64::from(k))
    }
}

/// What comes of a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorState {
    Placed,
    /// It has a heated floor or radiators already: it is left.
    Has,
    /// It asks for nothing.
    NoNeed,
    /// The water is no warmer than the room.
    TooCold,
    /// No loop fits between its walls and what stands in it.
    TooSmall,
    /// No way was found from the manifold.
    NoWay,
}

/// What is not right in a room that has its floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorTrouble {
    /// It gives less than the room asks for.
    Short,
    /// The floor would have to be warmer than it may.
    TooWarm,
    /// A loop is longer, or loses more, than asked.
    TooLong,
    LosesTooMuch,
    /// A loop goes under a partition: no door on its way.
    UnderWall,
    /// Its covering holds back more heat than the calculation goes up to, which is what was taken.
    Insulating,
    /// A loop found no way or no room: part of the floor is left.
    Partly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FloorRoom {
    pub room: Handle,
    pub name: String,
    pub needs_w: f64,
    pub gives_w: f64,
    pub state: FloorState,
    pub troubles: Vec<FloorTrouble>,
    /// The manifold its loops leave from: its place in [`FloorPlan::manifolds`].
    pub manifold: usize,
    /// The loops, in the drawing's coordinates, with the length of their tube, m.
    pub loops: Vec<(FloorLoopParams, f64)>,
}

/// A manifold the loops leave from: one of the drawing, or a new one.
#[derive(Clone, Debug, PartialEq)]
pub struct FloorManifold {
    pub handle: Option<Handle>,
    pub name: String,
    pub at: Vec2,
    pub rotation: f64,
    /// Its loops when it has the new ones too.
    pub outlets: u32,
    depth_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloorPlan {
    pub manifolds: Vec<FloorManifold>,
    pub rooms: Vec<FloorRoom>,
}

/// A room to heat, in millimetres of the drawing.
struct Task {
    /// Its place in the rooms of the plan.
    index: usize,
    outline: Vec<Vec2>,
    needs_w: f64,
    inside_c: f64,
    /// The floor asked, with the covering of its own slab; and whether that covering is past [`MAX_COVERING_R`].
    build: FloorBuild,
    insulating: bool,
}

/// What the drawing has that the tubes go round, in millimetres of the drawing.
#[derive(Default)]
struct Site {
    rooms: Vec<Vec<Vec2>>,
    walls: Vec<Vec<Vec2>>,
    doors: Vec<(Vec2, f64)>,
    fixed: Vec<Vec<Vec2>>,
    /// The tubes laid already, and the floors they cover.
    laid: Vec<Vec<Vec2>>,
}

fn middle(poly: &[Vec2]) -> Vec2 {
    cadcraft_geom::polygon_centroid(poly).unwrap_or_else(|| Bounds2::from_points(poly.iter().copied()).center())
}

/// `poly` cut to what is on the side `n` of the line through `at`.
fn cut(poly: &[Vec2], at: f64, n: Vec2) -> Vec<Vec2> {
    let side = |p: Vec2| p.dot(n) - at;
    let mut out = Vec::new();
    for (a, b) in poly.iter().copied().zip(poly.iter().copied().cycle().skip(1)) {
        let (u, v) = (side(a), side(b));
        if u >= 0.0 {
            out.push(a);
        }
        if (u > 0.0 && v < 0.0) || (u < 0.0 && v > 0.0) {
            out.push(a.lerp(b, u / (u - v)));
        }
    }
    out
}

fn cut_to(poly: &[Vec2], b: &Bounds2) -> Vec<Vec2> {
    let (x, y) = (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0));
    cut(&cut(&cut(&cut(poly, b.min.x, x), -b.max.x, -x), b.min.y, y), -b.max.y, -y)
}

impl Drawing {
    /// The objects of the plan a storey sees: its own, and those on no level.
    fn on_floor(&self, storey: u64) -> impl Iterator<Item = &std::sync::Arc<crate::Entity>> {
        self.model.iter().filter(move |e| !crate::storeys_apart(crate::storey_key(&e.common.xdata), storey))
    }

    /// What the tubes of a heated floor go round.
    fn floor_site(&self, openings: &[(Vec2, OpeningParams)], mm: f64, storey: u64) -> Site {
        let mut site = Site::default();
        let world = |i: &Insert, v: &[Vec2]| v.iter().map(|p| block_to_world(i, *p) * mm).collect::<Vec<_>>();
        // A box of `w` by `d` mm, its back (the block's +y) at `back`.
        let boxed = |i: &Insert, w: f64, d: f64, back: f64, more: f64| {
            let (x, y0, y1) = ((w / 2.0 + more) / mm, (back - d - more) / mm, (back + more) / mm);
            world(i, &[Vec2::new(-x, y0), Vec2::new(x, y0), Vec2::new(x, y1), Vec2::new(-x, y1)])
        };
        for e in self.on_floor(storey) {
            let EntityKind::Insert(i) = &e.kind else { continue };
            if let Some(p) = space_of(e) {
                site.rooms.push(world(i, &p.outline));
            } else if let Some(q) = equipment_of(e) {
                // What hangs on a wall or under the ceiling leaves the floor free.
                if super::equipment_low(&q) < 100.0 {
                    site.fixed.push(boxed(i, q.length_mm, q.width_mm, q.width_mm / 2.0, 0.0));
                }
            } else if let Some(p) = sanitary_of(e) {
                site.fixed.push(boxed(i, p.width_mm, p.depth_mm, 0.0, 0.0));
            } else if let Some(p) = furniture_of(e) {
                if FIXED.iter().any(|f| f.eq_ignore_ascii_case(&p.model)) {
                    let fire = if matches!(p.model.as_str(), "fireplace" | "woodStove") { FIRE_MM } else { 0.0 };
                    site.fixed.push(boxed(i, p.width_mm, p.depth_mm, 0.0, fire));
                }
            } else if let Some(p) = floor_loop_of(e) {
                site.laid.push(world(i, &p.outline));
                let line: Vec<Vec2> = world(i, &p.lead);
                if line.len() > 1 {
                    site.laid.push(ribbon(&line));
                }
            } else if struct_of(e).is_some_and(|p| p.kind == StructKind::Column) || super::stair_of(e).is_some() || super::elevator_of(e).is_some() {
                let b = self.drawn_box(i);
                site.fixed.push(world(i, &b.corners()));
            }
            for w in crate::ifc::wall_quads(e) {
                site.walls.push(w.into_iter().map(|p| p * mm).collect());
            }
            for h in self.slab_holes_world(e.handle) {
                site.fixed.push(h.into_iter().map(|p| p * mm).collect());
            }
        }
        site.fixed.extend(self.riser_shafts(&crate::Space::Model, storey).into_iter().map(|s| s.into_iter().map(|p| p * mm).collect()));
        site.doors = openings.iter().filter(|(_, o)| o.kind != OpeningKind::Window || o.sill_mm < 50.0).map(|(c, o)| (*c, o.width_mm)).collect();
        site
    }

    /// The box of what a block draws, in its own coordinates.
    fn drawn_box(&self, i: &Insert) -> Bounds2 {
        let mut b = Bounds2::from_points([]);
        for e in self.blocks.get(&i.block).into_iter().flat_map(|k| k.entities.iter()) {
            if !matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_)) {
                b = b.union(&crate::entity_bounds(self, e, 0));
            }
        }
        b
    }

    /// The heated floors of the rooms of `load`: the loops, and the manifold they leave from when the drawing has none.
    // Each storey has its loops and its manifolds.
    pub fn floor_plan(&self, load: &HeatLoad, ask: &FloorAsk) -> Result<FloorPlan> {
        ask.check()?;
        let mut storeys: Vec<(u64, Vec<&RoomLoad>)> = Vec::new();
        for r in &load.rooms {
            let storey = self.entity(r.handle).map_or(0, |e| crate::storey_key(&e.common.xdata));
            match storeys.iter_mut().find(|s| s.0 == storey) {
                Some(s) => s.1.push(r),
                None => storeys.push((storey, vec![r])),
            }
        }
        let mut plan = FloorPlan::default();
        for (storey, rooms) in storeys {
            let mut found = self.floor_plan_on(storey, &rooms, load, ask)?;
            for m in found.manifolds.iter_mut().filter(|m| m.handle.is_none()) {
                // Its name is that of no other manifold.
                let names: Vec<String> = self.model.iter().filter_map(|e| equipment_of(e)).map(|q| q.name).collect();
                let known = |n: &String| names.contains(n) || plan.manifolds.iter().any(|o| o.name == *n);
                let name = (1..).map(|n| format!("C{n}")).find(|n| !known(n)).unwrap_or_default();
                for (p, _) in found.rooms.iter_mut().flat_map(|r| &mut r.loops).filter(|(p, _)| p.manifold == m.name) {
                    p.tag = p.tag.replacen(&m.name, &name, 1);
                    p.manifold.clone_from(&name);
                }
                m.name = name;
            }
            let before = plan.manifolds.len();
            found.rooms.iter_mut().for_each(|r| r.manifold += before);
            plan.manifolds.append(&mut found.manifolds);
            plan.rooms.append(&mut found.rooms);
        }
        Ok(plan)
    }

    /// What the slab under a room puts over a heated floor, m².K/W ([`super::slab_top::covering_r`]): the highest of those under its middle.
    // ponytail: one covering a room; a room with two of them is drawn as two.
    fn covering_under(&self, outline: &[Vec2], storey: u64) -> Option<f64> {
        let middle = super::middle_of(outline)?;
        let slabs = self.on_floor(storey).filter_map(|e| Some((e.handle, slab_of(e)?)));
        let under = slabs.filter(|(h, p)| p.kind != SlabKind::Roof && self.slab_contains(*h, &[middle]));
        let (_, top) = under.max_by(|a, b| a.1.elevation_mm.total_cmp(&b.1.elevation_mm))?;
        super::slab_top::covering_r(top.style.as_ref()?)
    }

    fn floor_plan_on(&self, storey: u64, rooms: &[&RoomLoad], load: &HeatLoad, ask: &FloorAsk) -> Result<FloorPlan> {
        let units = HvacUnits::of(self);
        let mm = units.mm_per_unit;
        let openings: Vec<(Vec2, OpeningParams)> = self
            .openings_in_plan(units, load.settings.drawn_window_height_mm)
            .into_iter()
            .filter(|o| !crate::storeys_apart(o.2, storey))
            .map(|(c, o, _)| (c * mm, o))
            .collect();
        let mut site = self.floor_site(&openings, mm, storey);
        let mut plan = FloorPlan::default();
        let mut tasks = Vec::new();
        let emitters: Vec<Vec2> = self
            .on_floor(storey)
            .filter_map(|e| match &e.kind {
                EntityKind::Insert(i) if equipment_of(e).is_some_and(|q| q.kind.is_radiator()) => Some(i.insert.xy() * mm),
                _ => None,
            })
            .chain(self.on_floor(storey).filter_map(|e| Some(self.floor_loop_middle(e.handle)? * mm)))
            .collect();
        let water = load.settings.emitters;
        for r in rooms {
            // Not a room that is to be heated otherwise.
            if !load.takes(r, crate::EmitterKind::Underfloor) {
                continue;
            }
            let Some((_, outline)) = self.space_outline(r.handle) else { continue };
            let own = ask.covering_of_slab.then(|| self.covering_under(&outline, storey)).flatten();
            let outline: Vec<Vec2> = outline.iter().map(|p| *p * mm).collect();
            let state = if emitters.iter().any(|p| point_in_polygon(&outline, *p)) {
                FloorState::Has
            } else if r.total_w < 1.0 {
                FloorState::NoNeed
            } else if water.flow_c.min(water.return_c) <= r.inside_c {
                FloorState::TooCold
            } else {
                let r_m2kw = own.unwrap_or(ask.build.covering_r);
                let build = FloorBuild { covering_r: r_m2kw.min(MAX_COVERING_R), ..ask.build };
                let insulating = r_m2kw > MAX_COVERING_R;
                tasks.push(Task { index: plan.rooms.len(), outline, needs_w: r.total_w, inside_c: r.inside_c, build, insulating });
                FloorState::NoWay
            };
            plan.rooms.push(FloorRoom {
                room: r.handle,
                name: r.name.clone(),
                needs_w: r.total_w,
                gives_w: 0.0,
                state,
                troubles: Vec::new(),
                manifold: 0,
                loops: Vec::new(),
            });
        }
        if tasks.is_empty() {
            return Ok(plan);
        }
        // The loops a manifold has, and the highest number in their marks.
        let mut given: HashMap<String, (u32, u32)> = HashMap::new();
        for p in self.on_floor(storey).filter_map(|e| floor_loop_of(e)) {
            // The number after the last point of its mark: the next one is after the highest.
            let n = p.tag.rsplit('.').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0).min(100_000);
            let last = given.entry(p.manifold).or_default();
            *last = (last.0 + 1, last.1.max(n));
        }
        for e in self.on_floor(storey) {
            if let (EntityKind::Insert(i), Some(q)) = (&e.kind, equipment_of(e))
                && q.kind == EquipmentKind::Manifold
            {
                plan.manifolds.push(FloorManifold {
                    handle: Some(e.handle),
                    outlets: given.get(&q.name).map_or(0, |g| g.0),
                    name: q.name,
                    at: i.insert.xy() * mm,
                    rotation: i.rotation,
                    depth_mm: q.width_mm,
                });
            }
        }
        if plan.manifolds.is_empty() {
            plan.manifolds.push(new_manifold(&site, &openings, &tasks, ask, units)?);
        }
        for k in 0..plan.manifolds.len() {
            let near = |t: &Task| {
                let c = middle(&t.outline);
                (0..plan.manifolds.len()).min_by(|a, b| plan.manifolds[*a].at.dist(c).total_cmp(&plan.manifolds[*b].at.dist(c)))
            };
            let mine: Vec<&Task> = tasks.iter().filter(|t| near(t) == Some(k)).collect();
            if mine.is_empty() {
                continue;
            }
            let m = plan.manifolds[k].clone();
            let mut group = Group { site: &site, ask, water: (water.flow_c, water.return_c), manifold: &m, units, turn: m.rotation };
            let found = group.solve(&mine)?;
            let (mut number, mut outlets) = (given.get(&m.name).map_or(0, |g| g.1), m.outlets);
            for (t, r) in mine.iter().zip(found) {
                let Some(room) = plan.rooms.get_mut(t.index) else { continue };
                room.manifold = k;
                (room.state, room.troubles, room.gives_w) = (r.state, r.troubles, r.gives_w);
                for (mut p, length) in r.loops {
                    (number, outlets) = (number + 1, outlets + 1);
                    p.tag = format!("{}.{number}", m.name);
                    p.manifold = m.name.clone();
                    p.room = room.name.clone();
                    room.loops.push((p, length));
                }
            }
            for (p, _) in plan.rooms.iter().filter(|r| r.manifold == k).flat_map(|r| &r.loops) {
                site.laid.push(p.outline.iter().map(|q| *q * mm).collect());
                site.laid.push(ribbon(&p.lead.iter().map(|q| *q * mm).collect::<Vec<_>>()));
            }
            plan.manifolds[k].outlets = outlets;
        }
        for m in &mut plan.manifolds {
            m.at = m.at / mm;
        }
        Ok(plan)
    }
}

/// The floor the two tubes of a way take, as a polygon.
fn ribbon(line: &[Vec2]) -> Vec<Vec2> {
    let mut v = beside(line, LEAD_MM / 2.0);
    v.extend(beside(line, -LEAD_MM / 2.0).into_iter().rev());
    v
}

/// Where a manifold goes: on a free stretch of wall without a window, where the ways to all the rooms are the shortest.
fn new_manifold(site: &Site, openings: &[(Vec2, OpeningParams)], tasks: &[Task], ask: &FloorAsk, units: HvacUnits) -> Result<FloorManifold> {
    /// The places the ways are measured from, the nearest to the rooms as the crow flies.
    const TRIED: usize = 16;
    let loops = |t: &Task| (cadcraft_geom::shoelace(&t.outline).abs() / 1000.0 / ask.max_pitch_mm / ask.max_length_m).ceil().max(1.0);
    let length = manifold_length_mm(tasks.iter().map(loops).sum::<f64>().min(200.0) as u32);
    let boxes: Vec<Bounds2> = site.fixed.iter().map(|p| Bounds2::from_points(p.iter().copied())).collect();
    let centres: Vec<(Vec2, f64)> = tasks.iter().map(|t| (middle(&t.outline), loops(t))).collect();
    let mut places: Vec<(f64, FloorManifold)> = Vec::new();
    for room in &site.rooms {
        let mut here = Vec::new();
        for w in free_walls(room, openings, &boxes, &RadiatorAsk { height_mm: 1200.0, ..RadiatorAsk::default() }) {
            if w.window.is_some() || w.to - w.from < length {
                continue;
            }
            let back = -w.inward;
            let rotation = back.y.atan2(back.x) - std::f64::consts::FRAC_PI_2;
            // Its two ends and its middle.
            for t in [w.from + length / 2.0, (w.from + w.to) / 2.0, w.to - length / 2.0] {
                let p = w.a + w.dir * t;
                let far: f64 = centres.iter().map(|(c, n)| ((c.x - p.x).abs() + (c.y - p.y).abs()) * n).sum();
                let at = p + w.inward * (MANIFOLD_DEPTH_MM / 2.0);
                here.push((far, FloorManifold { handle: None, name: "C1".into(), at, rotation, outlets: 0, depth_mm: MANIFOLD_DEPTH_MM }));
            }
        }
        // Not all in one room.
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        places.extend(here.into_iter().take(4));
    }
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, FloorManifold)> = None;
    for (_, m) in places.into_iter().take(TRIED) {
        let group = Group { site, ask, water: (0.0, 0.0), manifold: &m, units, turn: m.rotation };
        let ways = Ways::new(&group, group.first(), 2, std::iter::empty())?;
        let far = ways.flood(ways.at(group.first()), &[]);
        let cost: f64 =
            centres.iter().map(|(c, n)| ways.at(group.turned(*c)).and_then(|k| far.get(k)).map_or(f64::from(u32::MAX), |d| f64::from(*d)) * n).sum();
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, m));
        }
    }
    best.map(|b| b.1).ok_or_else(|| invalid("No wall has room for the manifold: put one with Equipment, type manifold, then start again."))
}

/// The depth of the cabinet of a manifold, mm.
pub(super) const MANIFOLD_DEPTH_MM: f64 = 120.0;

/// What a room gets.
struct Found {
    state: FloorState,
    troubles: Vec<FloorTrouble>,
    gives_w: f64,
    loops: Vec<(FloorLoopParams, f64)>,
}

/// The rooms of one manifold. Everything is worked out along its axes: the wall is up, its loops leave downwards.
struct Group<'a> {
    site: &'a Site,
    ask: &'a FloorAsk,
    water: (f64, f64),
    manifold: &'a FloorManifold,
    units: HvacUnits,
    turn: f64,
}

/// The way of a loop: its squares, from its first cell to its outlet, and those round that cell.
struct Way {
    squares: Vec<usize>,
    round: Vec<usize>,
}

impl Way {
    fn all(&self) -> impl Iterator<Item = usize> + '_ {
        // The two meet in the cell.
        self.round.iter().chain(self.squares.iter().filter(|k| !self.round.contains(k))).copied()
    }
}

/// One stretch of a room, a loop's.
struct Strip {
    task: usize,
    region: Region,
    centres: Vec<Vec2>,
    pitch: f64,
    lead: Vec<Vec2>,
    under_wall: bool,
}

/// A room with its spacing and its cells.
struct Chosen {
    region: Region,
    cells: Option<Cells>,
    gives_w_m2: f64,
}

impl Group<'_> {
    fn turned(&self, p: Vec2) -> Vec2 {
        (p - self.manifold.at).rotate(-self.turn)
    }

    /// The square under the middle of the manifold: the grids of the rooms are set on the same squares.
    fn first(&self) -> Vec2 {
        Vec2::new(0.0, -self.manifold.depth_mm / 2.0 - WAY_CLEAR_MM)
    }

    fn polys(&self, v: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
        v.iter().map(|p| p.iter().map(|q| self.turned(*q)).collect()).collect()
    }

    fn solve(&mut self, tasks: &[&Task]) -> Result<Vec<Found>> {
        let first = self.first();
        let solid: Vec<Vec<Vec2>> = [self.polys(&self.site.fixed), self.polys(&self.site.laid)].concat();
        let walls = self.polys(&self.site.walls);
        let mut chosen = Vec::new();
        for t in tasks {
            let outline: Vec<Vec2> = t.outline.iter().map(|p| self.turned(*p)).collect();
            // A partition that stands in the room; those round it are its outline.
            let b = Bounds2::from_points(outline.iter().copied());
            let within = |p: &&Vec<Vec2>| Bounds2::from_points(p.iter().copied()).intersects(&b);
            let stands = |p: &&Vec<Vec2>| point_in_polygon(&outline, middle(p));
            let avoid = solid.iter().filter(within).chain(walls.iter().filter(stands)).cloned().collect();
            chosen.push(self.choose(t, Region { outline, avoid, edge: self.ask.edge_mm }, first)?);
        }
        let mut counts: Vec<usize> = tasks.iter().zip(&chosen).map(|(t, c)| self.loops_at_first(t, c)).collect();
        let mut found = Vec::new();
        for _ in 0..6 {
            found = self.lay_all(tasks, &chosen, &counts, first)?;
            let mut again = false;
            for ((f, n), c) in found.iter().zip(&mut counts).zip(&chosen) {
                let long = f.troubles.iter().any(|t| matches!(t, FloorTrouble::TooLong | FloorTrouble::LosesTooMuch));
                if long && *n < columns(c).len().min(MAX_LOOPS) {
                    *n += 1;
                    again = true;
                }
            }
            if !again {
                break;
            }
        }
        Ok(found)
    }

    /// The widest spacing that gives the room its power, else the closest one.
    fn choose(&self, t: &Task, region: Region, first: Vec2) -> Result<Chosen> {
        let mut out = Chosen { region, cells: None, gives_w_m2: 0.0 };
        for pitch in self.ask.pitches() {
            let Some(cells) = best_cells(&out.region, pitch, first, WAY_MM).filter(|c| !c.free.is_empty()) else { continue };
            let q = t.build.output_w_m2(pitch, self.water.0, self.water.1, t.inside_c).map_err(|e| invalid(e.to_string()))?;
            let gives = q * cells.area_m2(cells.free.len());
            if out.cells.as_ref().is_none_or(|c| gives > out.gives_w_m2 * c.area_m2(c.free.len())) {
                (out.cells, out.gives_w_m2) = (Some(cells), q);
            }
            if gives >= t.needs_w {
                break;
            }
        }
        Ok(out)
    }

    fn loops_at_first(&self, t: &Task, c: &Chosen) -> usize {
        let Some(cells) = &c.cells else { return 0 };
        let tube_m = cells.area_m2(cells.free.len()) * 1000.0 / cells.pitch;
        let way_m = 2.0 * middle(&t.outline).dist(self.manifold.at) / 1000.0;
        let each = (self.ask.max_length_m - way_m).max(self.ask.max_length_m / 4.0);
        ((tube_m / each).ceil() as usize).clamp(1, columns(c).len().clamp(1, MAX_LOOPS))
    }

    /// Every loop, each room cut in as many as `counts` says.
    fn lay_all(&self, tasks: &[&Task], chosen: &[Chosen], counts: &[usize], first: Vec2) -> Result<Vec<Found>> {
        let mut strips: Vec<Strip> = Vec::new();
        for (k, (c, n)) in chosen.iter().zip(counts).enumerate() {
            strips.extend(strips_of(k, c, *n));
        }
        let mut ways = Ways::new(self, first, self.manifold.outlets + strips.len() as u32, strips.iter().map(|s| s.region.bounds()))?;
        self.lead_all(&mut ways, &mut strips);
        let ribbons: Vec<Vec<Vec2>> = strips.iter().map(|s| if s.lead.len() > 1 { ribbon(&s.lead) } else { Vec::new() }).collect();
        let mut out = Vec::new();
        for (k, (t, c)) in tasks.iter().zip(chosen).enumerate() {
            let mine: Vec<(usize, &Strip)> = strips.iter().enumerate().filter(|(_, s)| s.task == k).collect();
            out.push(self.fill(t, c, &mine, &ribbons));
        }
        Ok(out)
    }

    /// Finds the way of every loop. When some find none, the loops of their rooms leave the manifold in the other order, or the room the manifold
    /// is in comes after the others, whose tubes heat it as they go by: what loses the least is kept.
    fn lead_all(&self, ways: &mut Ways, strips: &mut [Strip]) {
        let fan = ways.fan(strips);
        let gates = ways.gates(fan.len());
        let mut leads: Vec<(usize, Vec<usize>)> = fan.into_iter().zip(gates).collect();
        let of = |k: usize| strips.get(k).map(|s| s.task);
        let here = strips.iter().find(|s| point_in_polygon(&s.region.outline, ways.first)).map(|s| s.task);
        let kept = ways.taken.clone();
        let mut best: Option<(usize, Vec<(usize, Option<Way>)>)> = None;
        for late in [None, here, None, here] {
            ways.taken.clone_from(&kept);
            let found = negotiate(ways, strips, &leads, late);
            let mut worst = Vec::new();
            let mut lost = 0;
            for (k, w) in &found {
                let n = w.as_ref().map_or(if of(*k) == here { 1 } else { 6 }, |w| if ways.under(w) { 2 } else { 0 });
                lost += n;
                if n > 0 && of(*k) != here {
                    worst.push(of(*k));
                }
            }
            if best.as_ref().is_none_or(|b| lost < b.0) {
                best = Some((lost, found));
            }
            if lost == 0 {
                break;
            }
            if late.is_some() || here.is_none() {
                worst.sort_unstable();
                worst.dedup();
                for t in worst {
                    let (at, mut who): (Vec<usize>, Vec<usize>) =
                        leads.iter().enumerate().filter(|(_, l)| of(l.0) == t).map(|(n, l)| (n, l.0)).unzip();
                    who.reverse();
                    for (n, k) in at.into_iter().zip(who) {
                        if let Some(l) = leads.get_mut(n) {
                            l.0 = k;
                        }
                    }
                }
            }
        }
        for (k, way) in best.into_iter().flat_map(|b| b.1) {
            if let (Some(s), Some(w)) = (strips.get_mut(k), way) {
                s.under_wall = ways.under(&w);
                s.lead = ways.line(&w, self.manifold.depth_mm);
            }
        }
    }

    /// The loops of a room, their ways found.
    fn fill(&self, t: &Task, c: &Chosen, strips: &[(usize, &Strip)], ribbons: &[Vec<Vec2>]) -> Found {
        let mut f = Found { state: FloorState::TooSmall, troubles: Vec::new(), gives_w: 0.0, loops: Vec::new() };
        let Some(cells) = &c.cells else { return f };
        let mut trouble = |x: FloorTrouble| {
            if !f.troubles.contains(&x) {
                f.troubles.push(x);
            }
        };
        let mm = self.units.mm_per_unit;
        let back = |v: &[Vec2]| v.iter().map(|p| (self.manifold.at + p.rotate(self.turn)) / mm).collect::<Vec<_>>();
        let mut laid = Vec::new();
        for (k, s) in strips {
            if s.lead.len() < 2 {
                f.state = FloorState::NoWay;
                trouble(FloorTrouble::Partly);
                continue;
            }
            // Only what is near this loop, and only the part that is.
            let near = s.region.bounds().expand(2.0 * cells.pitch);
            let others = ribbons.iter().enumerate().filter(|(j, r)| j != k && !r.is_empty()).map(|(_, r)| r);
            let avoid =
                s.region.avoid.iter().chain(others).map(|p| cut_to(p, &near)).filter(|p| p.len() > 2 && cadcraft_geom::shoelace(p).abs() > 1.0);
            let mut p = FloorLoopParams::new("C1.1", back(&s.region.outline), self.units);
            p.avoid = avoid.map(|p| back(&p)).collect();
            p.lead = back(&s.lead);
            p.angle_deg = self.turn.to_degrees();
            (p.shape, p.pitch_mm, p.edge_mm) = (self.ask.shape, cells.pitch, self.ask.edge_mm);
            (p.build, p.depth_mm) = (t.build, self.ask.depth_mm);
            p.delta_k = (self.water.0 - self.water.1).clamp(0.5, 50.0);
            match p.tube() {
                Ok(tube) if tube.heated_m2 >= MIN_LOOP_M2 => {
                    if s.under_wall {
                        trouble(FloorTrouble::UnderWall);
                    }
                    laid.push((p, tube));
                }
                _ => trouble(FloorTrouble::Partly),
            }
        }
        let heated: f64 = laid.iter().map(|(_, t)| t.heated_m2).sum();
        if heated <= 0.0 {
            f.troubles.clear();
            return f;
        }
        f.state = FloorState::Placed;
        if t.insulating {
            trouble(FloorTrouble::Insulating);
        }
        f.gives_w = heated * c.gives_w_m2;
        if f.gives_w < t.needs_w - 1.0 {
            // The hottest a floor may be, or the water?
            let most = t.build.output_w_m2(cells.pitch, 90.0, 85.0, t.inside_c).unwrap_or(0.0);
            trouble(if c.gives_w_m2 >= most - 0.1 { FloorTrouble::TooWarm } else { FloorTrouble::Short });
        }
        let each = (t.needs_w / heated).min(c.gives_w_m2);
        for (p, tube) in &mut laid {
            p.power_w = (each * tube.heated_m2).round();
            if tube.length_m > self.ask.max_length_m {
                trouble(FloorTrouble::TooLong);
            }
            if p.water(tube).is_ok_and(|w| w.loss_kpa > self.ask.max_loss_kpa) {
                trouble(FloorTrouble::LosesTooMuch);
            }
        }
        f.loops = laid.into_iter().map(|(p, t)| (p, t.length_m)).collect();
        f
    }
}

/// The ways of the loops from their outlets, `leads`. All are drawn as if alone, then drawn again and again, a square several want being dearer
/// each time, until each has its own: whichever has another way takes it. What is still shared at the end goes to the first; the loops of the
/// room `late` take what the others leave.
fn negotiate(ways: &mut Ways, strips: &[Strip], leads: &[(usize, Vec<usize>)], late: Option<usize>) -> Vec<(usize, Option<Way>)> {
    const ROUNDS: usize = 25;
    let is_late = |k: usize| late.is_some() && strips.get(k).map(|s| s.task) == late;
    let mut found: Vec<(usize, &[usize], Option<Way>)> = leads.iter().map(|(k, g)| (*k, g.as_slice(), None)).collect();
    ways.wanted.fill(0);
    ways.dear.fill(0);
    for _ in 0..ROUNDS {
        for (k, gate, way) in found.iter_mut().filter(|x| !is_late(x.0)) {
            if let Some(w) = way.take() {
                ways.count(&w, false);
            }
            *way = strips.get(*k).and_then(|s| ways.way_to(s, gate));
            if let Some(w) = way {
                ways.count(w, true);
            }
        }
        if !ways.dearer() {
            break;
        }
    }
    let shared = |w: &Option<Way>| w.as_ref().is_none_or(|w| w.all().any(|k| ways.wanted.get(k).is_some_and(|n| *n > 1)));
    let (rest, own): (Vec<_>, Vec<_>) = found.into_iter().partition(|(.., w)| shared(w));
    ways.take(own.iter().filter_map(|x| x.2.as_ref()).flat_map(Way::all));
    ways.wanted.fill(0);
    ways.dear.fill(0);
    let mut out: Vec<(usize, Option<Way>)> = own.into_iter().map(|(k, _, w)| (k, w)).collect();
    // The late ones after those that lost.
    let (last, lost): (Vec<_>, Vec<_>) = rest.into_iter().partition(|x| is_late(x.0));
    for (k, gate, _) in lost.into_iter().chain(last) {
        let way = strips.get(k).and_then(|s| ways.way_to(s, gate));
        ways.take(way.iter().flat_map(Way::all));
        out.push((k, way));
    }
    out
}

/// The columns of the cells of a room across its longer way, with how many cells each has.
fn columns(c: &Chosen) -> Vec<(i32, usize)> {
    let Some(cells) = &c.cells else { return Vec::new() };
    let b = c.region.bounds();
    let wide = b.width() >= b.height();
    let mut n: HashMap<i32, usize> = HashMap::new();
    for (i, j) in &cells.free {
        *n.entry(if wide { *i } else { *j }).or_default() += 1;
    }
    let mut v: Vec<(i32, usize)> = n.into_iter().collect();
    v.sort_unstable();
    v
}

/// A room cut in `n` stretches of about as many cells across its longer way.
fn strips_of(task: usize, c: &Chosen, n: usize) -> Vec<Strip> {
    let Some(cells) = &c.cells else { return Vec::new() };
    let b = c.region.bounds();
    let axis = if b.width() >= b.height() { Vec2::new(1.0, 0.0) } else { Vec2::new(0.0, 1.0) };
    let cols = columns(c);
    let n = n.clamp(1, cols.len().max(1));
    // The first column of each stretch.
    let total: usize = cols.iter().map(|x| x.1).sum();
    let mut starts = vec![0usize];
    let mut done = 0;
    for (k, (_, count)) in cols.iter().enumerate() {
        done += count;
        let left = n - starts.len();
        if left > 0 && (done * n >= total * starts.len() || cols.len() - (k + 1) <= left) && k + 1 < cols.len() {
            starts.push(k + 1);
        }
    }
    let at = |k: usize| cols.get(k).map(|x| cells.origin.dot(axis) + f64::from(x.0) * 2.0 * cells.pitch);
    // The tubes of two stretches are a spacing apart.
    let slack = c.region.edge - cells.pitch / 2.0;
    let mut out = Vec::new();
    for (s, from) in starts.iter().enumerate() {
        let to = starts.get(s + 1).copied();
        let lo = if s > 0 { at(*from).map(|x| x - cells.pitch - slack) } else { None };
        let hi = to.and_then(|t| at(t - 1)).map(|x| x + cells.pitch + slack);
        let mut outline = c.region.outline.clone();
        if let Some(x) = lo {
            outline = cut(&outline, x, axis);
        }
        if let Some(x) = hi {
            outline = cut(&outline, -x, -axis);
        }
        let (a, z) = (at(*from).unwrap_or(f64::MIN), to.and_then(|t| at(t - 1)).unwrap_or(f64::MAX));
        let mut centres: Vec<Vec2> = cells.free.iter().map(|q| cells.centre(*q)).filter(|p| (a - 1.0..=z + 1.0).contains(&p.dot(axis))).collect();
        centres.sort_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
        let region = Region { outline, avoid: c.region.avoid.clone(), edge: c.region.edge };
        out.push(Strip { task, region, centres, pitch: cells.pitch, lead: Vec::new(), under_wall: false });
    }
    out
}

/// The squares the ways go through, and what each costs (0: shut).
struct Ways {
    first: Vec2,
    /// The lowest square, and how many each way.
    low: (i64, i64),
    size: (usize, usize),
    cost: Vec<u32>,
    taken: Vec<bool>,
    /// How many loops want each square, and what it costs more for having been wanted by several.
    wanted: Vec<u32>,
    dear: Vec<u32>,
}

impl Ways {
    fn new(g: &Group, first: Vec2, outlets: u32, floors: impl Iterator<Item = Bounds2>) -> Result<Ways> {
        let rooms = g.polys(&g.site.rooms);
        let mut b = Bounds2::from_points([first]);
        for f in floors.chain(rooms.iter().map(|r| Bounds2::from_points(r.iter().copied()))) {
            b = b.union(&f);
        }
        let index = |v: f64, o: f64| ((v - o) / WAY_MM).floor() as i64;
        let low = (index(b.min.x, first.x) - 1, index(b.min.y, first.y) - 1);
        let high = (index(b.max.x, first.x) + 2, index(b.max.y, first.y) + 2);
        let size = ((high.0 - low.0 + 1).max(1) as usize, (high.1 - low.1 + 1).max(1) as usize);
        if size.0.checked_mul(size.1).is_none_or(|n| n > MAX_SQUARES) {
            return Err(invalid("The floor is too large for one manifold: put several, or choose rooms."));
        }
        let mut w = Ways {
            first,
            low,
            size,
            cost: vec![0; size.0 * size.1],
            taken: vec![false; size.0 * size.1],
            wanted: vec![0; size.0 * size.1],
            dear: vec![0; size.0 * size.1],
        };
        for r in &rooms {
            w.paint(r, 0.0, |c| {
                if *c == 0 {
                    *c = COST_OPEN
                }
            });
        }
        for r in &rooms {
            w.along(r, EDGE_MM, |c| {
                if *c == COST_OPEN {
                    *c = COST_EDGE
                }
            });
        }
        for r in &rooms {
            w.along(r, WAY_CLEAR_MM, |c| *c = 0);
        }
        for q in g.polys(&g.site.walls) {
            w.paint(&q, WAY_CLEAR_MM, |c| *c = 0);
        }
        for (at, width) in &g.site.doors {
            w.disc(g.turned(*at), width / 2.0 - WAY_CLEAR_MM);
        }
        w.under_walls();
        for q in g.polys(&g.site.fixed).iter().chain(&g.polys(&g.site.laid)) {
            w.paint(q, WAY_CLEAR_MM, |c| *c = 0);
        }
        // No tube goes back under the manifold.
        let (x, y) = (manifold_length_mm(outlets) / 2.0, g.manifold.depth_mm / 2.0);
        w.paint(&Bounds2::new(Vec2::new(-x, -y), Vec2::new(x, y + WAY_MM)).corners(), 0.0, |c| *c = 0);
        Ok(w)
    }

    fn square(&self, i: i64, j: i64) -> Option<usize> {
        let (x, y) = (usize::try_from(i - self.low.0).ok()?, usize::try_from(j - self.low.1).ok()?);
        (x < self.size.0 && y < self.size.1).then_some(y * self.size.0 + x)
    }

    fn at(&self, p: Vec2) -> Option<usize> {
        self.square(((p.x - self.first.x) / WAY_MM).round() as i64, ((p.y - self.first.y) / WAY_MM).round() as i64)
    }

    fn point(&self, k: usize) -> Vec2 {
        let (x, y) = ((k % self.size.0) as i64 + self.low.0, (k / self.size.0) as i64 + self.low.1);
        self.first + Vec2::new(x as f64, y as f64) * WAY_MM
    }

    /// The squares in a box, with their centres.
    fn boxed(&self, b: &Bounds2) -> Vec<(usize, Vec2)> {
        let clamp = |v: f64, n: usize| (v.max(0.0) as usize).min(n.saturating_sub(1));
        let from = |v: f64, o: f64, l: i64| ((v - o) / WAY_MM).floor() - l as f64;
        let (x0, x1) =
            (clamp(from(b.min.x, self.first.x, self.low.0), self.size.0), clamp(from(b.max.x, self.first.x, self.low.0) + 1.0, self.size.0));
        let (y0, y1) =
            (clamp(from(b.min.y, self.first.y, self.low.1), self.size.1), clamp(from(b.max.y, self.first.y, self.low.1) + 1.0, self.size.1));
        (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| y * self.size.0 + x)).map(|k| (k, self.point(k))).collect()
    }

    /// Does `f` to the squares in `poly` and to those within `by` of it.
    fn paint(&mut self, poly: &[Vec2], by: f64, f: impl Fn(&mut u32)) {
        let b = Bounds2::from_points(poly.iter().copied());
        for (k, _) in self.boxed(&b).into_iter().filter(|(_, p)| point_in_polygon(poly, *p)) {
            if let Some(c) = self.cost.get_mut(k) {
                f(c);
            }
        }
        if by > 0.0 {
            self.along(poly, by, f);
        }
    }

    /// Does `f` to the squares within `by` of the sides of `poly`.
    fn along(&mut self, poly: &[Vec2], by: f64, f: impl Fn(&mut u32)) {
        for (a, b) in poly.iter().copied().zip(poly.iter().copied().cycle().skip(1)) {
            let d = b - a;
            let far = |p: Vec2| (a + d * ((p - a).dot(d) / d.len2().max(1e-9)).clamp(0.0, 1.0)).dist(p);
            for (k, _) in self.boxed(&Bounds2::new(a, b).expand(by)).into_iter().filter(|(_, p)| far(*p) < by - 0.5) {
                if let Some(c) = self.cost.get_mut(k) {
                    f(c);
                }
            }
        }
    }

    fn disc(&mut self, at: Vec2, radius: f64) {
        for (k, p) in self.boxed(&Bounds2::new(at, at).expand(radius.max(0.0))) {
            if p.dist(at) <= radius
                && let Some(c) = self.cost.get_mut(k)
                && *c == 0
            {
                *c = COST_OPEN;
            }
        }
    }

    /// A way may go under a wall, for want of a door: the shut squares near a free one, dear.
    fn under_walls(&mut self) {
        let free: Vec<bool> = self.cost.iter().map(|c| *c > 0).collect();
        let (w, h) = self.size;
        let spread = |from: &[bool], lines: usize, long: usize, at: fn(usize, usize, usize) -> usize| {
            let mut to = vec![false; from.len()];
            for l in 0..lines {
                for back in [false, true] {
                    let mut since = usize::MAX;
                    for n in 0..long {
                        let k = at(l, if back { long - 1 - n } else { n }, w);
                        since = if from.get(k).copied().unwrap_or(false) { 0 } else { since.saturating_add(1) };
                        if since <= UNDER_WALL
                            && let Some(t) = to.get_mut(k)
                        {
                            *t = true;
                        }
                    }
                }
            }
            to
        };
        let wide = spread(&spread(&free, h, w, |l, n, w| l * w + n), w, h, |l, n, w| n * w + l);
        for (c, near) in self.cost.iter_mut().zip(wide) {
            if *c == 0 && near {
                *c = COST_WALL;
            }
        }
    }

    fn beside(&self, k: usize) -> [Option<usize>; 4] {
        let (w, h) = self.size;
        let (x, y) = (k % w, k / w);
        [(x + 1 < w).then_some(k + 1), (y + 1 < h).then_some(k + w), x.checked_sub(1).map(|_| k - 1), y.checked_sub(1).map(|_| k - w)]
    }

    fn take(&mut self, squares: impl Iterator<Item = usize>) {
        for k in squares {
            if let Some(t) = self.taken.get_mut(k) {
                *t = true;
            }
        }
    }

    fn under(&self, w: &Way) -> bool {
        w.squares.iter().any(|k| self.cost.get(*k) == Some(&COST_WALL))
    }

    fn is_taken(&self, k: usize) -> bool {
        self.taken.get(k).copied().unwrap_or(true)
    }

    /// What a square costs: `None` when no way goes there.
    fn price(&self, k: usize) -> Option<u32> {
        let own = self.cost.get(k).copied().filter(|c| *c > 0 && !self.is_taken(k))?;
        let (wanted, dear) = (self.wanted.get(k)?, self.dear.get(k)?);
        Some(own + dear + wanted * (COST_OPEN + 2 * dear))
    }

    fn count(&mut self, w: &Way, more: bool) {
        for k in w.all() {
            if let Some(n) = self.wanted.get_mut(k) {
                *n = if more { *n + 1 } else { n.saturating_sub(1) };
            }
        }
    }

    /// Makes what several want dearer: whether there is any.
    fn dearer(&mut self) -> bool {
        let mut any = false;
        for (d, n) in self.dear.iter_mut().zip(&self.wanted).filter(|(_, n)| **n > 1) {
            *d = (*d + COST_OPEN * (n - 1)).min(100 * COST_WALL);
            any = true;
        }
        any
    }

    /// The loops one beside the other as they leave the manifold, from its left to its right, so that no way has to cross another: the
    /// shortest ways are a tree, and their order is that of its branches.
    fn fan(&self, strips: &[Strip]) -> Vec<usize> {
        let far = self.flood(self.at(self.first), &[]);
        let mut ways: Vec<(usize, Vec<usize>, Vec2)> = Vec::new();
        for (n, s) in strips.iter().enumerate() {
            let Some(mut way) = self.nearest(s, &far) else { continue };
            let Some(mut k) = way.last().copied() else { continue };
            while let Some(b) = self.before(k, &far, None) {
                k = b.0;
                way.push(k);
            }
            way.reverse();
            ways.push((n, way, middle(&s.region.outline)));
        }
        // Which side of `a` is what `b` does where they part: over 0 to its left, which is the manifold's right.
        let side = |a: &(usize, Vec<usize>, Vec2), b: &(usize, Vec<usize>, Vec2)| {
            let same = a.1.iter().zip(&b.1).take_while(|(x, y)| x == y).count().max(1);
            let at = self.point(a.1.get(same - 1).copied().unwrap_or(0));
            let from = if same > 1 { at - self.point(a.1.get(same - 2).copied().unwrap_or(0)) } else { Vec2::new(0.0, -1.0) };
            let turn = |w: &(usize, Vec<usize>, Vec2)| {
                let to = w.1.get(same).map_or(w.2, |k| self.point(*k)) - at;
                from.cross(to).atan2(from.dot(to))
            };
            turn(a).total_cmp(&turn(b))
        };
        // One at a time where it goes: the sides of three ways that stop one on the other may not agree.
        let mut order: Vec<usize> = Vec::new();
        for (k, w) in ways.iter().enumerate() {
            let at = order.iter().position(|o| ways.get(*o).is_some_and(|o| side(w, o).is_lt())).unwrap_or(order.len());
            order.insert(at, k);
        }
        order.into_iter().filter_map(|k| ways.get(k).map(|w| w.0)).collect()
    }

    /// The outlets of `n` loops, from the left to the right: each a straight way out, the longer the nearer to the middle, for those of the
    /// sides to turn before those of the middle. Their squares are taken.
    fn gates(&mut self, n: usize) -> Vec<Vec<usize>> {
        let most = i64::from(MAX_MANIFOLD_OUTLETS);
        let open = |w: &Ways, i: i64, j: i64| w.square(i, j).filter(|k| w.cost.get(*k).is_some_and(|c| (1..COST_WALL).contains(c)));
        let mut at: Vec<i64> =
            (0..2 * most).map(|k| if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 }).filter(|i| open(self, *i, 0).is_some()).take(n).collect();
        at.sort_unstable();
        let out: Vec<Vec<usize>> =
            at.iter().enumerate().map(|(r, i)| (0..=r.min(at.len() - 1 - r) as i64).map_while(|j| open(self, *i, -j)).collect()).collect();
        self.take(out.iter().flatten().copied());
        out
    }

    /// The squares whose way would be too near the tubes of a cell with its centre in `k`.
    fn round(&self, k: usize, pitch: f64) -> impl Iterator<Item = usize> {
        let (at, by) = (self.point(k), pitch / 2.0 + WAY_CLEAR_MM - 1.0);
        let near = move |p: Vec2| (p.x - at.x).abs() < by && (p.y - at.y).abs() < by;
        self.boxed(&Bounds2::new(at, at).expand(by)).into_iter().filter(move |(_, p)| near(*p)).map(|x| x.0)
    }

    /// The end of the way to the first cell of a loop of `s`, the nearest to the manifold: from the middle of the cell, straight out until
    /// the way may turn without touching the tubes of the cell.
    fn nearest(&self, s: &Strip, far: &[u32]) -> Option<Vec<usize>> {
        let long = ((s.pitch / 2.0 + WAY_CLEAR_MM) / WAY_MM).ceil() as usize;
        let mut best: Option<(u32, Vec<usize>)> = None;
        for root in s.centres.iter().filter_map(|p| self.at(*p)) {
            // Its tubes clear of the ways already there.
            let mut shared = 0u32;
            let mut free = true;
            for k in self.round(root, s.pitch) {
                free &= !self.is_taken(k);
                shared = shared.saturating_add(self.wanted.get(k).zip(self.dear.get(k)).map_or(0, |(w, d)| d + w * (COST_OPEN + 2 * d)));
            }
            if !free {
                continue;
            }
            for side in 0..4 {
                let (mut run, mut cost) = (vec![root], shared);
                while let Some(k) = run.last().filter(|_| run.len() <= long).and_then(|k| self.beside(*k)[side]) {
                    cost = cost.saturating_add(self.price(k).unwrap_or(u32::MAX));
                    run.push(k);
                }
                let to = run.last().and_then(|k| far.get(*k)).map_or(u32::MAX, |d| d.saturating_add(cost));
                if to < u32::MAX && run.len() > long && best.as_ref().is_none_or(|b| to < b.0) {
                    best = Some((to, run));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The square before `k` on its way, and the side it is on: `came` if it is as good.
    fn before(&self, k: usize, far: &[u32], came: Option<usize>) -> Option<(usize, usize)> {
        let to = far.get(k)?.checked_sub(self.price(k)?)?;
        let ways = self.beside(k);
        let good = |s: usize| ways.get(s).copied().flatten().filter(|n| far.get(*n) == Some(&to)).map(|n| (n, s));
        came.into_iter().chain(0..4).find_map(good)
    }

    /// What it costs to get to each square from `from`; not much further than the nearest of `goals`, if any.
    fn flood(&self, from: Option<usize>, goals: &[usize]) -> Vec<u32> {
        let mut last = u32::MAX;
        let mut far = vec![u32::MAX; self.cost.len()];
        let mut heap: BinaryHeap<Reverse<(u32, usize)>> = BinaryHeap::new();
        if let Some((k, f)) = from.and_then(|k| Some((k, far.get_mut(k)?))) {
            *f = 0;
            heap.push(Reverse((0, k)));
        }
        while let Some(Reverse((d, k))) = heap.pop() {
            if far.get(k).is_none_or(|f| d > *f) {
                continue;
            }
            if d > last {
                break;
            }
            if last == u32::MAX && goals.contains(&k) {
                last = d.saturating_add(COST_WALL);
            }
            for n in self.beside(k).into_iter().flatten() {
                let Some(c) = self.price(n) else { continue };
                let to = d.saturating_add(c);
                if far.get(n).is_some_and(|f| to < *f) {
                    far[n] = to;
                    heap.push(Reverse((to, n)));
                }
            }
        }
        far
    }

    /// The way from the outlet `gate` to the nearest cell of `s`.
    fn way_to(&self, s: &Strip, gate: &[usize]) -> Option<Way> {
        let start = gate.last().copied()?;
        let goals: Vec<usize> = s.centres.iter().filter_map(|p| self.at(*p)).collect();
        let mut far = self.flood(Some(start), &goals);
        let mut squares = self.nearest(s, &far).or_else(|| {
            far = self.flood(Some(start), &[]);
            self.nearest(s, &far)
        })?;
        let (root, mut k) = (squares.first().copied()?, squares.last().copied()?);
        let mut came: Option<usize> = None;
        // Back to the manifold, straight on while it costs no more.
        while k != start {
            let (b, side) = self.before(k, &far, came)?;
            (k, came) = (b, Some(side));
            squares.push(k);
        }
        squares.extend(gate.iter().rev().skip(1));
        Some(Way { squares, round: self.round(root, s.pitch).collect() })
    }

    /// The line of a way, from the manifold.
    fn line(&self, w: &Way, depth_mm: f64) -> Vec<Vec2> {
        let points: Vec<Vec2> = w.squares.iter().rev().map(|k| self.point(*k)).collect();
        let mut line: Vec<Vec2> = points.first().map(|p| Vec2::new(p.x, -depth_mm / 2.0)).into_iter().collect();
        for p in points {
            if let [.., a, b] = line[..]
                && (b - a).cross(p - b).abs() < 1e-6
                && (b - a).dot(p - b) >= 0.0
            {
                line.pop();
            }
            line.push(p);
        }
        line
    }
}
