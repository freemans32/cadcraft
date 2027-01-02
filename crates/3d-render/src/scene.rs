//! The drawing's model space as triangles and segments in 3D, in drawing units, Z up:
//! - 3D objects as they are (lines, 3D polylines, 3D faces, polyface meshes);
//! - other 2D objects as the plan draws them (`cadcraft_render::build`: linetypes, text, hatches,
//!   blocks), lifted to their elevation, their thickness extruded into vertical faces;
//! - building objects as solids, with the sizes the IFC export gives them: walls (cut where
//!   their openings are), slabs, columns, beams, ducts, pipes, equipment, units, terminals,
//!   furniture, fixtures, roofs (their slopes), stairs (a flight on its sloping slab) and rails (posts,
//!   handrail and two rails), doors and windows (frame, glass, leaves), electrical devices (their fitting at its
//!   height), false ceilings, curtain walls, cable trays. Spaces keep their plan.

use std::collections::{HashMap, HashSet};
use std::f64::consts::FRAC_PI_2;
use std::sync::{Arc, OnceLock};

use crate::facade::{Grid, way_of};
use crate::finish::{self, GLASS_FINISH, Place, of};
use crate::glazing::Glazing;
use crate::heaters::unit_place;
use crate::mounts::{Mounts, mounts, part_height, under_module};
use crate::runs::{CABLE_MM, DuctEnd, pipe_finish, round};
use crate::shapes::{Axis, Kit, Of};
use crate::trays::{Tray, lying, mouths, trays};
use crate::turns::{Turn, Turned, turns};
use crate::water::heater_height;
use cadcraft_color::{Color, Rgb};
use cadcraft_doc::{
    ColdPanel,
    PipeRiserParams, RiserParams,
    DeviceKind, Drawing, Entity, EntityKind, Handle, HvacUnits, Space, StructKind, WallJustification, ahu_of, air_terminal_of, any_riser_of,
    ceiling_of, control_of, curtain_of, device_of, drain_rises, elevator_of, equipment_low, equipment_of, furniture_of, opening_of, part_of, pergola_of, pipe_riser_of,
    FrameParams, frame_of, pv_array_of, rail_of, roof_of, sanitary_of, slab_of, stair_of, struct_of, walk_of, wall_of,
};
use cadcraft_geom::{point_in_polygon, Bounds2, Mat4, Vec2, Vec3};
use cadcraft_render::{DisplayList, Kind, Options, triangulate_evenodd};
use rayon::prelude::*;

/// Most triangles and segments a scene holds; past it the rest is left out and [`Scene::truncated`] says so.
pub const MAX_ITEMS: usize = 4_000_000;
/// Sides of the polygon a round duct or pipe is drawn with.
const ROUND_SIDES: usize = 16;
/// Height of a terminal, mm.
pub(crate) const TERMINAL_MM: f64 = 100.0;
/// The altitude of a run or a terminal nothing places, mm (as the IFC export).
pub const DEFAULT_ALTITUDE_MM: f64 = cadcraft_doc::USUAL_ALTITUDE_MM;
/// The extended data of the reference of a 2D drawing of a view: it belongs to the plan and stands in no scene.
pub const VIEW_APP: &str = "CADCRAFT_VIEW";

/// Such a drawing, or the isometric view of a network.
fn is_view(e: &Entity) -> bool {
    e.common.xdata.iter().any(|t| t.code == 1001 && [VIEW_APP, cadcraft_doc::ISO_VIEW_APP].iter().any(|a| t.value.trim().eq_ignore_ascii_case(a)))
}
/// How far from a wall the symbol of a device is still on it, mm.
const BESIDE_MM: f64 = 500.0;
/// A false ceiling's thickness and a curtain wall's mullion, mm.
const CEILING_MM: f64 = 20.0;
const MULLION_MM: f64 = 50.0;
pub(crate) const GLASS: Rgb = Rgb(150, 190, 220);
/// The colour faces of colour 7 are shaded from.
const LIGHT_GREY: Rgb = Rgb(200, 200, 200);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub p: [Vec3; 3],
    pub rgb: Rgb,
    pub handle: Handle,
    /// In an attached storey (`handle` is its reference): the object of its block this belongs to; 0 for none.
    pub part: Handle,
    /// What it is made of in the realistic style, by number ([`crate::finish::finish`]); 0: its colour.
    pub finish: u8,
    /// The openings of a grating, a mesh or a perforated sheet, and the way its bars go (`metalwork::covers`); 0: it is whole.
    pub open: [u8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: Vec3,
    pub b: Vec3,
    pub rgb: Rgb,
    /// Colour 7: drawn white on a dark background, black on a light one.
    pub aci7: bool,
    pub handle: Handle,
    /// Where a section's plane cuts a face ([`Scene::cut`]).
    pub cut: bool,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub tris: Vec<Tri>,
    pub segs: Vec<Seg>,
    /// The floors of the rooms, for the realistic style alone.
    pub floors: Vec<Tri>,
    pub mm_per_unit: f64,
    /// The north, degrees counter-clockwise from +Y (`$NORTHDIRECTION`): it turns the sun.
    pub north: f64,
    /// The way its walls run: floors are laid along it.
    pub(crate) way: Vec2,
    /// Points to snap to that are on no edge: the middle of a duct's or a pipe's ends, the centre of a circle or an arc.
    pub centres: Vec<Vec3>,
    /// Something was left out: [`MAX_ITEMS`], or the plan's own budgets (`DisplayList::truncated`).
    pub truncated: bool,
    /// What the sun reaches, worked out the first time it is needed.
    pub(crate) sun: OnceLock<crate::light::Sun>,
    /// Where the sun is ([`Scene::set_sun`]).
    pub(crate) sun_at: Option<(f64, f64)>,
    /// [`Scene::loose`], once asked for.
    loose: OnceLock<Vec<Seg>>,
    /// What the wireframe style needs to find the outlines, once asked for.
    pub(crate) outlines: OnceLock<crate::view::Outlines>,
    /// The finish the next faces take.
    pub(crate) brush: u8,
    /// The [`Tri::open`] the next faces take.
    pub(crate) pierced: [u8; 2],
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            tris: Vec::new(),
            segs: Vec::new(),
            floors: Vec::new(),
            mm_per_unit: 1.0,
            north: 0.0,
            way: Vec2::new(1.0, 0.0),
            centres: Vec::new(),
            truncated: false,
            sun: OnceLock::new(),
            sun_at: None,
            loose: OnceLock::new(),
            outlines: OnceLock::new(),
            brush: 0,
            pierced: [0, 0],
        }
    }
}

/// The scenes of the blocks and attached drawings already met, by name (lower case) and whether
/// the reference stands on a level, and which blocks hold volumes.
#[derive(Default)]
struct Parts {
    scenes: HashMap<(String, bool), Arc<Scene>>,
    volumes: HashMap<String, bool>,
}

impl Parts {
    /// The scene of block `b` as reference `e` shows it, built the first time: its key.
    fn scene(&mut self, d: &Drawing, e: &Entity, b: &cadcraft_doc::Block, depth: usize) -> (String, bool) {
        // On a level, the whole drawing stands on it; on none, its objects keep the levels this
        // drawing knows by name.
        let placed = cadcraft_doc::level_of(e).is_some();
        // What takes its colour from the reference: ByBlock, and the ByLayer of layer 0.
        let layer = d.layer(&e.common.layer).map_or(Color::Index(7), |l| l.color);
        let own = match e.common.color {
            Color::ByLayer => layer,
            Color::ByBlock => Color::Index(7),
            c => c,
        };
        let taken = |x: &Entity| match x.common.color {
            Color::ByBlock => Some(own),
            Color::ByLayer if x.common.layer == "0" => Some(layer),
            _ => None,
        };
        let colours = b.entities.iter().any(|x| taken(x).is_some());
        let key = (if colours { format!("{}|{own:?}|{layer:?}", b.name.to_ascii_lowercase()) } else { b.name.to_ascii_lowercase() }, placed);
        if !self.scenes.contains_key(&key) {
            // Held while it is built, so a block that holds itself ends there.
            self.scenes.insert(key.clone(), Arc::default());
            let mut inner = block_drawing(d, b, placed);
            if colours {
                inner.model.modify_each(taken, |x, c| x.common.color = c);
            }
            let scene = Scene::of(&inner, depth - 1, self);
            self.scenes.insert(key.clone(), Arc::new(scene));
        }
        key
    }

    /// The scenes of the storeys attached to `d`, each built on a thread of its own.
    fn storeys(d: &Drawing, depth: usize) -> Parts {
        let mut met: HashSet<(&str, bool)> = HashSet::new();
        let refs: Vec<_> = d
            .model
            .iter()
            .filter_map(|e| {
                let EntityKind::Insert(i) = &e.kind else { return None };
                let b = d.block(&i.block).filter(|b| b.xref_path.is_some() && depth > 0)?;
                met.insert((b.name.as_str(), cadcraft_doc::level_of(e).is_some())).then_some((e, b))
            })
            .collect();
        let built = refs.into_par_iter().filter_map(|(e, b)| {
            let mut own = Parts::default();
            if !own.volumes(d, b) {
                return None;
            }
            let key = own.scene(d, e, b, depth);
            own.scenes.remove(&key).map(|s| (key, s))
        });
        Parts { scenes: built.collect(), ..Parts::default() }
    }

    /// Whether block `b` holds a 3D object or a building object, in itself or in what it refers to.
    fn volumes(&mut self, d: &Drawing, b: &cadcraft_doc::Block) -> bool {
        let key = b.name.to_ascii_lowercase();
        if let Some(v) = self.volumes.get(&key) {
            return *v;
        }
        // Also what a block that holds itself answers.
        self.volumes.insert(key.clone(), false);
        let found = b.entities.iter().any(|e| match &e.kind {
            EntityKind::Face3d(_) | EntityKind::PolyfaceMesh(_) => true,
            // Strokes up a wall.
            EntityKind::Line(l) => l.a.z != l.b.z,
            EntityKind::Polyline3d(p) => p.points.windows(2).any(|w| w[0].z != w[1].z),
            EntityKind::Insert(i) => {
                let ours = |t: &cadcraft_doc::RawTag| t.code == 1001 && t.value.starts_with("CADCRAFT_") && t.value != cadcraft_doc::LEVEL_APP;
                e.common.xdata.iter().any(ours) || d.block(&i.block).is_some_and(|c| self.volumes(d, c))
            }
            _ => false,
        });
        self.volumes.insert(key, found);
        found
    }
}

/// What the drawing's surfaces are made of where an object says nothing, and what its walls leave outside, by floor.
pub(crate) struct Looks {
    finishes: [u8; 7],
    outside: HashMap<i64, Option<Grid>>,
    /// The straight pieces of the walls, by floor: the first and the last two corners are its faces.
    walls: HashMap<i64, Vec<[Vec2; 4]>>,
    /// The electrical and control devices a cable may go to: where their symbol is, where they really are, and their height, mm.
    drops: Vec<(Vec2, Vec2, f64)>,
    /// The units a cable may feed: centre and turn, half sizes (drawing units), how high their top is (mm).
    units: Vec<(Vec2, f64, Vec2, f64)>,
    /// The ends of the rectangular ducts, for the reducers that meet them.
    joined: Vec<DuctEnd>,
    /// How much higher its two ends are than where a drain lets out, mm.
    pub rises: HashMap<Handle, (f64, f64)>,
    /// What each pipe run comes down by at its two ends, mm.
    pub ramps: HashMap<Handle, (f64, f64)>,
    /// Where the valves, the dampers and the probes are on their runs.
    pub mounts: Mounts,
    /// The cable trays.
    trays: Vec<Tray>,
    /// The ends of the runs, for the risers that take them.
    ends: Vec<RunEnd>,
    elbows: Elbows,
    /// The floors that are a flat roof: most of their walls are no higher than a parapet.
    roofs: Vec<i64>,
    /// The rooms given a wall finish of their own: floor, outline, finish.
    rooms: Vec<(i64, Vec<Vec2>, u8)>,
    /// The pitched roofs: the floor they are on, where they are placed (point, turn, scale) and their data.
    pitched: Vec<(i64, Vec2, f64, Vec2, cadcraft_doc::RoofParams)>,
    /// By run, the bends into risers at its two ends; by riser, what its runs draw for it.
    turns: HashMap<Handle, [Option<Turn>; 2]>,
    turned: HashMap<Handle, Turned>,
    /// The slabs and the roofs the units stand on; none is looked for when no unit has a stand.
    decks: Vec<cadcraft_doc::Deck>,
}

/// Cells the walls are laid on to tell the outside, and the thinnest wall that can have a face outdoors, mm.
const OUTSIDE_CELL_MM: f64 = 100.0;
const THINNEST_OUTER_MM: f64 = 120.0;
/// The widest gap in the outer walls that is still a window the plan's conversion did not recognise, mm.
const WIDEST_GAP_MM: f64 = 4000.0;

/// How far the next length of the same pipe lies under each end of a run, mm: where the two heights differ, the higher run
/// comes down to the other by 45° elbows. The next length is the one that starts where this one ends, or a little further on
/// in line with it (past a branch fitting).
fn pipe_ramps(d: &Drawing, mm: f64) -> HashMap<Handle, (f64, f64)> {
    let runs: Vec<_> = d
        .model
        .iter()
        .filter_map(|e| d.pipe_ends(e.handle).filter(|r| !r.0.service.is_gravity_drain()).map(|(p, a, b)| (e.handle, floor_of(d, e), p, a, b)))
        .collect();
    // Where a run that rises or drops already makes the change of height, none is added.
    let rising: Vec<(i64, Vec2, Vec2)> = runs.iter().filter(|r| r.2.rise_mm().abs() >= 1.0).map(|r| (storey(r.1), r.3, r.4)).collect();
    let level = |p: &cadcraft_doc::PipeParams| p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
    runs.iter()
        .filter_map(|(h, floor, p, a, b)| {
            let way = (*b - *a) / a.dist(*b).max(1e-9);
            if p.rise_mm().abs() >= 1.0 {
                return None;
            }
            let under = |end: Vec2| {
                if rising.iter().any(|(f, a, b)| *f == storey(*floor) && a.dist(end).min(b.dist(end)) * mm <= 30.0) {
                    return 0.0;
                }
                runs.iter()
                    .filter(|r| r.0 != *h && r.1 == *floor && r.2.service == p.service)
                    .flat_map(|r| [(r.3, level(&r.2)), (r.4, level(&r.2))])
                    .filter(|(at, _)| {
                        let off = *at - end;
                        off.len() * mm <= 350.0 && off.dot(way.perp()).abs() * mm <= 120.0
                    })
                    .min_by(|x, y| x.0.dist(end).total_cmp(&y.0.dist(end)))
                    .map_or(0.0, |(_, other)| (level(p) - other).max(0.0))
            };
            let ramps = (under(*a), under(*b));
            (ramps != (0.0, 0.0)).then_some((*h, ramps))
        })
        .collect()
}

/// What a cable may feed that is no electrical device: its length and width in plan and how high its top is, mm.
fn fed(e: &Entity, mounts: &Mounts) -> Option<(f64, f64, f64)> {
    use cadcraft_doc::{AccessoryKind as A, PartKind as P, SanitaryKind as S};
    let under = || mounts.undersides.get(&e.handle).copied().unwrap_or(DEFAULT_ALTITUDE_MM);
    if let Some(q) = equipment_of(e) {
        Some((q.length_mm, q.width_mm, equipment_low(&q) + q.height_mm))
    } else if let Some(a) = ahu_of(e) {
        let (tall, z0) = unit_place(&a);
        Some((a.width_mm, a.depth_mm, z0 + tall))
    } else if let Some(f) = sanitary_of(e) {
        let tall = match f.kind {
            S::WaterHeater => heater_height(&f),
            S::WashingMachine | S::Dishwasher => 850.0,
            _ => return None,
        };
        // Its point is on the wall, the appliance in front of it.
        Some((f.width_mm, f.depth_mm * 2.0, f.bottom_mm.unwrap_or(f.kind.default_bottom_mm()) + tall))
    } else if let Some(p) = part_of(e).filter(|p| matches!(p.kind, P::Pump | P::DoublePump | P::ControlValve | P::ThreeWayValve | P::PicValve)) {
        Some((p.length_mm, p.width_mm, under() + part_height(&p)))
    } else if let Some((o, head)) = opening_of(e).and_then(|o| o.shutter_box_height_mm().map(|b| (o.sill_mm + o.height_mm + b, o)).map(|(h, o)| (o, h))) {
        // A shutter's motor is in its box, over the window.
        Some((o.width_mm, (o.left_mm + o.right_mm) * 2.0, head))
    } else if let Some(p) = elevator_of(e) {
        // A lift with no machine room is fed on top of its car.
        Some((p.car_width_mm * 2.0, p.car_depth_mm * 2.0, p.elevation_mm + p.car_height_mm))
    } else {
        let a = mounts.accessories.get(&e.handle).filter(|a| matches!(a.kind, A::MotorDamper | A::FireDamper))?;
        Some((a.length_mm, a.diameter_mm, under() + a.diameter_mm))
    }
}

/// The curved elbows between a run that rises or drops and the level runs of its kind it meets.
#[derive(Default)]
struct Elbows {
    /// By rising run, its part into each level run, mm.
    stubs: HashMap<Handle, crate::runs::Stubs>,
    /// By level run, how much shorter it is at each end, mm.
    trims: HashMap<Handle, [f64; 2]>,
}

/// A duct, a pipe or a length of trunking, as its elbows see it.
struct Leg {
    h: Handle,
    /// What it may go on with: of one floor, one service or use.
    of: (i64, u8, std::mem::Discriminant<cadcraft_doc::PipeService>, std::mem::Discriminant<cadcraft_doc::TrunkingUsage>),
    ends: (Vec2, Vec2),
    /// The height of its underside at its two ends, mm.
    z: [f64; 2],
    /// The radius of its elbows about the axis, mm.
    radius: f64,
}

fn legs(d: &Drawing, mm: f64, laid: &HashMap<Handle, f64>, drains: &HashMap<Handle, (f64, f64)>) -> Vec<Leg> {
    let (no_service, no_use) = (std::mem::discriminant(&cadcraft_doc::PipeService::RefrigerantPair), std::mem::discriminant(&cadcraft_doc::TrunkingUsage::WireTray));
    d.model
        .iter()
        .filter_map(|e| {
            let (h, floor) = (e.handle, storey(floor_of(d, e)));
            if let Some((p, a, b)) = d.duct_ends(h) {
                let low = p.level_mm.or_else(|| laid.get(&h).copied()).or_else(|| p.altitude_mm()).unwrap_or(DEFAULT_ALTITUDE_MM);
                return Some(Leg { h, of: (floor, 0, no_service, no_use), ends: (a, b), z: [low, p.end_level_mm.unwrap_or(low)], radius: p.plan_depth_mm() });
            }
            if let Some((p, a, b)) = d.pipe_ends(h) {
                let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
                let tall = crate::runs::tubes(&p).into_iter().fold(0.0_f64, |m, d| m.max(d + 2.0 * p.insulation_mm));
                // A drain lies higher by its slope, unless it says its two heights.
                let up = drains.get(&h).copied().unwrap_or_default();
                let z = p.end_level_mm.map_or([low + up.0, low + up.1], |e| [low, e]);
                return Some(Leg { h, of: (floor, 1, std::mem::discriminant(&p.service), no_use), ends: (a, b), z, radius: (1.5 * tall).max(40.0) });
            }
            let (p, a, b) = d.trunking_ends(h)?;
            if p.rise_mm.is_some() {
                return None;
            }
            let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
            let of = (floor, 2, no_service, std::mem::discriminant(&p.usage));
            Some(Leg { h, of, ends: (a, b), z: [low, p.end_level_mm.unwrap_or(low)], radius: crate::turns::tray_radius(p.height_mm) })
        })
        .filter(|l| l.ends.0.dist(l.ends.1) * mm > 1e-6)
        .collect()
}

/// A run rises or drops when its two ends are not at one height; one that slopes as a drain does is no such run.
fn rising(d: &Drawing, l: &Leg) -> bool {
    (l.z[1] - l.z[0]).abs() >= 1.0 && !d.pipe_ends(l.h).is_some_and(|(p, ..)| p.end_level_mm.is_none())
}

fn run_elbows(d: &Drawing, mm: f64, laid: &HashMap<Handle, f64>, drains: &HashMap<Handle, (f64, f64)>) -> Elbows {
    let (up, level): (Vec<Leg>, Vec<Leg>) = legs(d, mm, laid, drains).into_iter().partition(|l| rising(d, l));
    let mut out = Elbows::default();
    for l in &up {
        let (a, b) = l.ends;
        let (rise, long) = ((l.z[1] - l.z[0]).abs(), a.dist(b) * mm);
        // Straight up or down, it has hardly any length in plan.
        let (turn, half, corners) = if long <= 30.0 { (FRAC_PI_2, rise / 2.0, [(a + b) / 2.0; 2]) } else { (rise.atan2(long), long.hypot(rise) / 2.0, [a, b]) };
        for (k, (corner, z)) in corners.into_iter().zip(l.z).enumerate() {
            let met = level.iter().filter(|q| q.of == l.of).find_map(|q| {
                [(0, q.ends.0, q.z[0], q.ends.1), (1, q.ends.1, q.z[1], q.ends.0)]
                    .into_iter()
                    .find(|(_, at, high, _)| at.dist(corner) * mm <= 30.0 && (high - z).abs() < 1.0)
                    .map(|(end, at, _, other)| (q.h, end, at, (other - at).normalized(), at.dist(other) * mm))
            });
            let Some((q, end, at, on, q_long)) = met else { continue };
            let tangent = (l.radius * (turn / 2.0).tan()).min(half).min(0.9 * q_long);
            if let Some(s) = out.stubs.entry(l.h).or_default().get_mut(k) {
                *s = Some(on * tangent);
            }
            if let Some(t) = out.trims.entry(q).or_default().get_mut(end) {
                *t = (tangent - at.dist(corner) * mm).max(0.0);
            }
        }
    }
    out
}

/// What a riser may take: air, pipes or cables.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Carried {
    Air,
    Pipes,
    Cables,
}

/// An end of a level run, which a riser may take: its floor, the point, and how high the run goes from and to, mm.
pub(crate) struct RunEnd {
    pub floor: i64,
    pub what: Carried,
    pub at: Vec2,
    pub z: (f64, f64),
    pub handle: Handle,
    /// Its first end or its second.
    pub end: usize,
    /// From the other end to this one.
    pub dir: Vec2,
    pub wide_mm: f64,
    /// The pipes of the run, over their lagging, mm.
    pub tubes: Vec<f64>,
}

/// How near the edge of a shaft an end may stop and still be joined to it, mm.
const SHAFT_REACH_MM: f64 = 100.0;

fn run_ends(d: &Drawing, laid: &HashMap<Handle, f64>, rises: &HashMap<Handle, (f64, f64)>) -> Vec<RunEnd> {
    let mut ends = Vec::new();
    for e in d.model.iter() {
        let h = e.handle;
        let (mut wide, mut tubes) = (0.0, Vec::new());
        let (what, at, low, tall, rise) = if let Some((p, a, b)) = d.duct_ends(h) {
            let low = p.altitude_mm().or_else(|| laid.get(&h).copied()).unwrap_or(DEFAULT_ALTITUDE_MM);
            let tall = if p.shape == cadcraft_doc::DuctShape::Round { p.diameter_mm } else { p.height_mm };
            (Carried::Air, [a, b], low, tall, (0.0, 0.0))
        } else if let Some((p, a, b)) = d.pipe_ends(h) {
            let tall = p.outer_diameter_mm() + 2.0 * p.insulation_mm;
            tubes = crate::runs::tubes(&p).into_iter().map(|d| d + 2.0 * p.insulation_mm).filter(|d| *d > 0.0).collect();
            wide = p.plan_width_mm();
            (Carried::Pipes, [a, b], p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM), tall, rises.get(&h).copied().unwrap_or_default())
        } else if let Some((p, a, b)) = d.trunking_ends(h) {
            (Carried::Cables, [a, b], p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM), p.height_mm, (0.0, 0.0))
        } else {
            continue;
        };
        let floor = storey(floor_of(d, e));
        ends.extend([(0, at[0], at[1], rise.0), (1, at[1], at[0], rise.1)].map(|(end, at, from, r)| RunEnd {
            floor,
            what,
            at,
            z: (low + r, low + r + tall),
            handle: h,
            end,
            dir: (at - from).normalized(),
            wide_mm: wide,
            tubes: tubes.clone(),
        }));
    }
    ends
}

/// Whether an air or a cable riser goes to the floor above, and to the floor below.
pub(crate) fn riser_sides(r: &RiserParams) -> (bool, bool) {
    if !r.is_cable() {
        let (above, below) = r.ends();
        return (above.is_some(), below.is_some());
    }
    let through = r.cable.lines.iter().any(|l| l.passes_through());
    (through || r.up, through || !r.up)
}

/// The same for pipes: a line that takes a part here and a part further goes through.
pub(crate) fn pipe_sides(r: &PipeRiserParams) -> (bool, bool) {
    let through = r.lines.iter().any(|l| l.incoming.zip(l.load).is_some_and(|(part, all)| part > 0.0 && all > part));
    (through || r.up, through || !r.up)
}

/// What the first and the last layer of a wall show, each (seen indoors, seen outdoors).
fn wall_faces(e: &Entity, w: &cadcraft_doc::WallParams, roof: bool, looks: &Looks) -> [(u8, u8); 2] {
    let (outer, inner) = (looks.on(e, Place::ExteriorWall), looks.on(e, Place::InteriorWall));
    // A cold room panel shows its sheets, indoors as outdoors.
    let sheets = ColdPanel::of(&w.style).map(|p| p.faces);
    let chosen = finish::chosen_of(&e.common.xdata, &[Place::ExteriorWall, Place::InteriorWall]);
    // A special plasterboard keeps its colour until a paint is chosen.
    let unpainted = finish::chosen(&e.common.xdata, Place::InteriorWall).is_none() && inner == Place::InteriorWall.default_finish();
    let layers = [w.style.components.first(), w.style.components.last()];
    std::array::from_fn(|k| {
        if let Some(f) = sheets.and_then(|s| finish::panel_face(s[k], chosen)) {
            return (f, f);
        }
        // Behind a parapet is outdoors too.
        if roof {
            return (outer, outer);
        }
        (layers[k].and_then(|c| c.board).filter(|_| unpainted).map_or(inner, finish::board), outer)
    })
}

/// How far in from the outer face of a wall a cable comes down before going out, mm.
const WALL_IN_MM: f64 = 450.0;

/// A wall lower than this is a parapet, mm.
const PARAPET_MM: f64 = 1500.0;

/// The floors where the parapets are longer than the other walls: one walks there on a flat roof.
fn roof_storeys(d: &Drawing) -> Vec<i64> {
    // By floor, the length of the parapets less that of the other walls.
    let mut low: HashMap<i64, f64> = HashMap::new();
    for e in d.model.iter() {
        let Some(w) = wall_of(e) else { continue };
        let len: f64 = w.centreline().windows(2).map(|s| s[0].dist(s[1])).sum();
        *low.entry(storey(floor_of(d, e))).or_default() += if w.height < PARAPET_MM { len } else { -len };
    }
    low.into_iter().filter(|s| s.1 > 0.0).map(|s| s.0).collect()
}

fn pitched(d: &Drawing) -> Vec<(i64, Vec2, f64, Vec2, cadcraft_doc::RoofParams)> {
    let placed = |e: &Arc<Entity>| match &e.kind {
        EntityKind::Insert(i) => roof_of(e).map(|r| (storey(floor_of(d, e)), i.insert.xy(), i.rotation, Vec2::new(i.scale.x, i.scale.y), r)),
        _ => None,
    };
    d.model.iter().filter_map(placed).collect()
}

/// The thickness of a covering lying on a frame, mm.
const COVER_MM: f64 = 25.0;

/// How far the covering under `at` stands over the planes of its roof, mm, when it is thick: the insulating core of a panel, and
/// the lift of a covering lying on a frame.
fn panel_lift(d: &Drawing, at: Vec2, floor: f64, looks: &Looks) -> f64 {
    let under = d.model.iter().filter(|e| storey(floor_of(d, e)) == storey(floor)).find_map(|e| {
        let (r, EntityKind::Insert(i)) = (roof_of(e)?, &e.kind) else { return None };
        let (s, c) = i.rotation.sin_cos();
        let world = move |p: Vec2| Vec2::new(i.insert.x + p.x * i.scale.x * c - p.y * i.scale.y * s, i.insert.y + p.x * i.scale.x * s + p.y * i.scale.y * c);
        let ring: Vec<Vec2> = r.eaves_outline().iter().map(|p| world(*p)).collect();
        point_in_polygon(&ring, at).then_some((e, r, world))
    });
    let Some((e, r, world)) = under else { return 0.0 };
    let place = if steepest(&r) > 6.0 { Place::Roof } else { Place::FlatRoof };
    let brush = finish::chosen_of(&e.common.xdata, &[Place::Roof, Place::FlatRoof]).unwrap_or(looks.usual(place));
    let core = crate::tiles::SHEETS.iter().find(|(name, _)| finish::of(name) == brush).map_or(0.0, |(_, s)| s.core);
    if core > 0.0 && frame_under(d, &r, &world, floor).is_some() { core + COVER_MM } else { core }
}

/// The steepest slope of roof `r`, degrees: what tells its covering from that of a flat roof.
fn steepest(r: &cadcraft_doc::RoofParams) -> f64 {
    (0..r.outline.len()).filter_map(|edge| r.pitch_of(edge)).reduce(f64::max).unwrap_or(r.pitch_deg)
}

/// The frame roof `r` lies on, placed by `world` on `floor`: its middle is under the roof and the planes start where its
/// timber or its steel ends, lower by what the outline stands out beyond the axis of the walls.
fn frame_under(d: &Drawing, r: &cadcraft_doc::RoofParams, world: &dyn Fn(Vec2) -> Vec2, floor: f64) -> Option<FrameParams> {
    let ring: Vec<Vec2> = r.outline.iter().map(|p| world(*p)).collect();
    let across = Vec2::from_angle(r.angle_deg.to_radians()).perp();
    let (low, high) = r.outline.iter().map(|p| p.dot(across)).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    d.model.iter().filter(|e| storey(floor_of(d, e)) == storey(floor)).find_map(|e| {
        let (f, EntityKind::Insert(i)) = (frame_of(e)?, &e.kind) else { return None };
        let (x, y) = (f.units.to_units(f.length_mm / 2.0) * i.scale.x, f.units.to_units(f.span_mm / 2.0) * i.scale.y);
        let (s, c) = i.rotation.sin_cos();
        let middle = Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c);
        let out = ((high - low) * r.units.mm_per_unit - f.span_mm) / 2.0;
        let laid = f.cover_mm() - out * f.pitch_deg.to_radians().tan();
        (point_in_polygon(&ring, middle) && (r.elevation_mm - laid).abs() < 5.0).then_some(f)
    })
}

/// Whether `q` is in the shaft `ring`, or no farther than `reach` from its edge.
pub(crate) fn near_ring(ring: &[Vec2], q: Vec2, reach: f64) -> bool {
    point_in_polygon(ring, q)
        || ring.iter().zip(ring.iter().cycle().skip(1)).any(|(a, b)| {
            let e = *b - *a;
            let t = ((q - *a).dot(e) / e.dot(e).max(1e-12)).clamp(0.0, 1.0);
            (*a + e * t).dist(q) <= reach
        })
}

/// From and to what height above its floor a riser is drawn, mm. It goes from the runs it takes to the floor above when it
/// goes up, else from its floor up to them; with none, to the floor above or just over the usual runs. One that goes
/// `through` the floor goes from it to the floor above.
pub(crate) fn riser_span(up: bool, through: bool, height_mm: Option<f64>, taken: Option<(f64, f64)>) -> (f64, f64) {
    let storey = height_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
    match taken {
        _ if through => (0.0, taken.map_or(storey, |t| storey.max(t.1))),
        Some((low, high)) if up => (low, storey.max(high)),
        Some((_, high)) => (0.0, high),
        None => (0.0, if up { storey } else { storey.min(DEFAULT_ALTITUDE_MM + 200.0) }),
    }
}

/// A floor's height as a key.
pub(crate) fn storey(floor: f64) -> i64 {
    (floor * 16.0).round() as i64
}

impl Looks {
    /// How far the walls of `floor` stand out of the outline of roof `r`, mm: half their thickness where it follows their axis.
    fn face_out(&self, r: &cadcraft_doc::RoofParams, world: &dyn Fn(Vec2) -> Vec2, floor: f64) -> f64 {
        let ring: Vec<Vec2> = r.outline.iter().map(|p| world(*p)).collect();
        let reach = r.units.to_units(WALL_IN_MM);
        let mut out: f64 = 0.0;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let len = a.dist(*b);
            let along = (*b - *a) * (1.0 / len.max(1e-12));
            let side = along.perp();
            let outward = if point_in_polygon(&ring, a.lerp(*b, 0.5) + side * (reach * 0.01)) { -side } else { side };
            // The sides of the walls that run along this side of the roof, outside it.
            for quad in self.walls.get(&storey(floor)).into_iter().flatten() {
                for (p, q) in quad.iter().zip(quad.iter().cycle().skip(1)) {
                    let middle = p.lerp(*q, 0.5) - *a;
                    let d = middle.dot(outward);
                    let run = (*q - *p).normalized();
                    if run.cross(along).abs() < 0.02 && (-reach..=len + reach).contains(&middle.dot(along)) && d <= reach {
                        out = out.max(d);
                    }
                }
            }
        }
        out * r.units.mm_per_unit
    }

    /// What one walks on at `floor` when nothing says: the floor of a room, or the felt of a flat roof.
    fn underfoot(&self, floor: f64) -> Place {
        if self.roofs.contains(&storey(floor)) { Place::FlatRoof } else { Place::Floor }
    }

    /// The heights of the runs of `floor` that end in the shaft `ring`, or within `reach` of its edge.
    /// The height a cable between `a` and `b` is laid at, when not above a ceiling: on the ground outside the walls, under a
    /// roof that comes lower than the ceiling would.
    fn lay(&self, floor: f64, (a, b): (Vec2, Vec2), mm: f64) -> Option<f64> {
        let mid = a.lerp(b, 0.5);
        let ground = CABLE_MM / 2.0 / mm;
        if self.grid(floor).is_some_and(|g| [a, mid, b].iter().all(|p| g.outside(*p))) {
            return Some(ground);
        }
        let under = |(_, at, turn, scale, r): &(i64, Vec2, f64, Vec2, cadcraft_doc::RoofParams), p: Vec2| {
            let (s, c) = turn.sin_cos();
            let q = p - *at;
            let local = Vec2::new((q.x * c + q.y * s) / scale.x, (q.y * c - q.x * s) / scale.y);
            point_in_polygon(&r.eaves_outline(), local)
                .then(|| r.units.to_units(r.height_terms().iter().map(|(g, k)| g.dot(local) + k).fold(f64::INFINITY, f64::min)))
        };
        let low = self.pitched.iter().filter(|r| r.0 == storey(floor)).flat_map(|r| [a, mid, b].into_iter().filter_map(move |p| under(r, p)));
        let low = low.reduce(f64::min)?;
        (low < (DEFAULT_ALTITUDE_MM + 100.0) / mm).then(|| (low - 60.0 / mm).max(ground))
    }

    /// Where a cable from `a` to `b` runs: the trays it follows, and the height it is laid at otherwise.
    /// The elbows of run `h`: its parts into the runs it meets when it rises, and how much shorter it is when one rising meets it.
    fn bent(&self, h: Handle) -> (crate::runs::Stubs, [f64; 2]) {
        (self.elbows.stubs.get(&h).copied().unwrap_or_default(), self.elbows.trims.get(&h).copied().unwrap_or_default())
    }

    fn cable_course(&self, floor: f64, (a, b): (Vec2, Vec2), mm: f64) -> (Vec<crate::trays::Lying>, Option<f64>) {
        let (mut lie, lay) = (lying(&self.trays, floor, (a, b)), self.lay(floor, (a, b), mm));
        if let Some(out) = self.leaves(floor, (a, b), mm).filter(|_| lay.is_none()) {
            // Whatever tray it follows indoors, it is out of it once outside.
            let (from, to) = if out.0 > 0.0 { (0.0, out.0) } else { (out.1, a.dist(b)) };
            lie.retain_mut(|l| {
                (l.0, l.1) = (l.0.max(from), l.1.min(to));
                l.0 < l.1
            });
            lie.insert(if out.0 > 0.0 { lie.len() } else { 0 }, (out.0, out.1, out.2, out.2));
        }
        (lie, lay)
    }

    /// The part of a cable from `a` to `b` that is outdoors when only one of its ends is, from just inside the wall: it comes down
    /// there and goes on along the ground. As a run lying lower: from, to (along it) and height, mm.
    fn leaves(&self, floor: f64, (a, b): (Vec2, Vec2), mm: f64) -> Option<(f64, f64, f64)> {
        let g = self.grid(floor)?;
        let (first, last) = (g.outside(a), g.outside(b));
        if first == last {
            return None;
        }
        let (mut inside, mut out) = if last { (0.0, 1.0) } else { (1.0, 0.0) };
        for _ in 0..20 {
            let mid = (inside + out) / 2.0;
            if g.outside(a.lerp(b, mid)) { out = mid } else { inside = mid }
        }
        let len = a.dist(b);
        // The outline of the building is the outer face of its walls.
        let x = inside * len + if last { -WALL_IN_MM / mm } else { WALL_IN_MM / mm };
        let x = x.clamp(0.0, len);
        Some(if last { (x, len, CABLE_MM / 2.0) } else { (0.0, x, CABLE_MM / 2.0) })
    }

    /// Whether nothing is above `at`: the floor of a flat roof, or outside the walls.
    fn open_sky(&self, floor: f64, at: Vec2) -> bool {
        self.roofs.contains(&storey(floor)) || self.grid(floor).is_some_and(|g| g.outside(at))
    }

    fn taken(&self, floor: f64, what: Carried, ring: &[Vec2], reach: f64) -> Option<(f64, f64)> {
        let runs = self.ends.iter().filter(|r| r.floor == storey(floor) && r.what == what && near_ring(ring, r.at, reach)).map(|r| r.z);
        runs.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    fn of(d: &Drawing, mm: f64) -> Looks {
        let mut quads: HashMap<i64, Vec<[Vec2; 4]>> = HashMap::new();
        for e in d.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            if let Some(w) = wall_of(e) {
                quads.entry(storey(floor_of(d, e))).or_default().extend(wall_pieces(&w, &wall_place(i)).iter().map(|p| p.quad));
            } else if let Some(c) = curtain_of(e) {
                let (place, half) = (wall_place(i), c.depth_mm.max(MULLION_MM) / mm / 2.0);
                let path: Vec<Vec2> = c.path.iter().map(|p| place.to_world(*p)).collect();
                quads.entry(storey(floor_of(d, e))).or_default().extend(path.windows(2).filter(|s| s[0].dist(s[1]) > 1e-9).map(|s| {
                    let side = ((s[1] - s[0]) / s[0].dist(s[1])).perp() * half;
                    [s[0] + side, s[1] + side, s[1] - side, s[0] - side]
                }));
            }
        }
        let outside = quads.iter().map(|(k, q)| (*k, Grid::shut(q, OUTSIDE_CELL_MM / mm, WIDEST_GAP_MM / mm).filter(Grid::closed))).collect();
        let rises = drain_rises(d, mm);
        let mounts = mounts(d, mm, &rises);
        let mut looks = Looks { finishes: finish::defaults(d), outside, walls: quads, drops: Vec::new(), units: Vec::new(), elbows: Elbows::default(), joined: Vec::new(), rises, ramps: pipe_ramps(d, mm), mounts, trays: trays(d), ends: Vec::new(), roofs: roof_storeys(d), rooms: Vec::new(), pitched: pitched(d), turns: HashMap::new(), turned: HashMap::new(), decks: if d.model.iter().any(|e| d.unit_stand(e.handle).flatten().is_some()) { d.decks() } else { Vec::new() } };
        looks.ends = run_ends(d, &looks.mounts.laid, &looks.rises);
    looks.elbows = run_elbows(d, mm, &looks.mounts.laid, &looks.rises);
        (looks.turns, looks.turned) = turns(d, &looks.ends, SHAFT_REACH_MM / mm);
        looks.rooms = d
            .model
            .iter()
            .filter_map(|e| {
                let EntityKind::Insert(i) = &e.kind else { return None };
                let finish = finish::chosen(&e.common.xdata, Place::InteriorWall)?;
                let place = wall_place(i);
                Some((storey(floor_of(d, e)), cadcraft_doc::space_of(e)?.outline.iter().map(|p| place.to_world(*p)).collect(), finish))
            })
            .collect();
        for (p, a, b) in d.model.iter().filter_map(|e| d.duct_ends(e.handle)).filter(|r| r.0.shape == cadcraft_doc::DuctShape::Rectangular) {
            looks.joined.extend([a, b].map(|at| (at, p.width_mm, p.height_mm)));
        }
        for e in d.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            if let Some(m) = looks.mounts.devices.get(&e.handle) {
                looks.drops.push((i.insert.xy(), m.at, m.top_mm + 60.0));
                continue;
            }
            if let Some((long, wide, top)) = fed(e, &looks.mounts) {
                looks.units.push((i.insert.xy(), i.rotation, Vec2::new(long, wide) / 2.0 / mm, top));
                continue;
            }
            let device = device_of(e).map(|v| match v.kind {
                k if under_module(k) => {
                    let over = looks.mounts.module_over(floor_of(d, e), i.insert.xy());
                    (over.map_or(v.height_mm, |q| (q.0[0].z + q.0[2].z) / 2.0 * mm), false)
                }
                k if hangs(k) || k == DeviceKind::Panel => (v.height_mm, false),
                // The cables come into a box from above.
                k => (v.height_mm + k.default_box_mm().map_or(0.0, |_| v.board_mm().0), true),
            });
            let Some((level, on_wall)) = device.or_else(|| control_of(e).map(|c| (c.height_mm, true))) else { continue };
            let at = Vec2::new(i.insert.x, i.insert.y);
            let real = if on_wall { looks.face_near(floor_of(d, e), at, BESIDE_MM / mm, Vec2::ZERO).map_or(at, |f| f.0) } else { at };
            looks.drops.push((at, real, level));
        }
        // A board is wide: a cable that stops by either side of it goes to it too.
        let sides: Vec<_> = d
            .model
            .iter()
            .filter_map(|e| {
                let EntityKind::Insert(i) = &e.kind else { return None };
                let v = device_of(e).filter(|v| v.kind == DeviceKind::Panel)?;
                let at = i.insert.xy();
                let half = Vec2::new(i.rotation.cos(), i.rotation.sin()) * (v.board_mm().1 / 2.0 / mm);
                let &(_, real, level) = looks.drops.iter().find(|q| q.0 == at)?;
                Some([(at + half, real, level), (at - half, real, level)])
            })
            .flatten()
            .collect();
        looks.drops.extend(sides);
        looks
    }

    /// The finish of `place` on `e`: chosen for it, or the drawing's.
    fn on(&self, e: &Entity, place: Place) -> u8 {
        finish::chosen(&e.common.xdata, place).unwrap_or(self.usual(place))
    }

    fn usual(&self, place: Place) -> u8 {
        Place::ALL.iter().position(|p| *p == place).and_then(|k| self.finishes.get(k)).copied().unwrap_or(0)
    }

    /// The wall face nearest `p` on a floor, no further than `reach`, that looks along `way` (any when zero): the point of it, and the way it looks.
    fn face_near(&self, floor: f64, p: Vec2, reach: f64, way: Vec2) -> Option<(Vec2, Vec2)> {
        let mut best: Option<(f64, Vec2, Vec2)> = None;
        for q in self.walls.get(&storey(floor))? {
            let middle = q.iter().fold(Vec2::ZERO, |s, c| s + *c) / 4.0;
            for (a, b) in [(q[0], q[1]), (q[3], q[2])] {
                let len = a.dist(b);
                if len <= 1e-9 {
                    continue;
                }
                let dir = (b - a) / len;
                let t = dir.dot(p - a);
                let on = a + dir * t;
                let far = on.dist(p);
                let n = if dir.perp().dot(a - middle) >= 0.0 { dir.perp() } else { dir.perp() * -1.0 };
                if t >= 0.0 && t <= len && far <= reach && n.dot(way) >= 0.0 && best.is_none_or(|b| b.0 > far) {
                    best = Some((far, on, n));
                }
            }
        }
        best.map(|(_, on, n)| (on, n))
    }

    fn grid(&self, floor: f64) -> Option<&Grid> {
        self.outside.get(&storey(floor))?.as_ref()
    }
}

/// The colour of an object as the plan resolved it.
#[derive(Clone, Copy)]
pub(crate) struct Ink {
    pub rgb: Rgb,
    pub aci7: bool,
}

/// Whether a device goes to no wall: it hangs from the ceiling, or lies in the floor.
fn hangs(k: DeviceKind) -> bool {
    use DeviceKind as D;
    matches!(k, D::Light | D::Recessed | D::DownLight | D::StripLight | D::Presence | D::SmokeDetector | D::HeatDetector | D::FloorBox | D::WifiAccessPoint | D::Sprinkler)
}

/// Whether its symbol is drawn as it is seen from above, its front to −y.
fn drawn_forward(k: DeviceKind) -> bool {
    hangs(k) || k == DeviceKind::Camera
}

/// What a concrete column of sides `b` and `h` covers, about its middle.
fn column_foot(b: f64, h: f64, round: bool) -> Vec<Vec2> {
    if round {
        return (0..32).map(|k| Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 32.0) * (b / 2.0)).collect();
    }
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| Vec2::new(x * b, y * h)).to_vec()
}

/// The middle of an outline's corners.
fn centre(ring: &[Vec2]) -> Vec2 {
    ring.iter().fold(Vec2::ZERO, |s, p| s + *p) / ring.len().max(1) as f64
}

/// A point of a thing hung on the wall face `on`, looking along `n`: x along the wall, −y out of it.
fn on_face((on, n): (Vec2, Vec2), p: Vec2) -> Vec2 {
    on + n.perp() * p.x - n * p.y
}

impl Ink {
    pub fn face(self) -> Rgb {
        if self.aci7 { LIGHT_GREY } else { self.rgb }
    }
}

impl Scene {
    /// The smallest box holding every point, `None` for an empty scene.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let pts = self.tris.iter().flat_map(|t| t.p).chain(self.segs.iter().flat_map(|s| [s.a, s.b]));
        pts.fold(None, |b, p| {
            let (lo, hi) = b.unwrap_or((p, p));
            Some((Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z))))
        })
    }

    /// These objects alone (an attached storey is its reference), to see where they are.
    pub fn of_objects(&self, objects: &[Handle]) -> Scene {
        let tris = self.tris.iter().filter(|t| objects.contains(&t.handle)).copied().collect();
        let segs = self.segs.iter().filter(|s| objects.contains(&s.handle)).copied().collect();
        Scene { tris, segs, ..self.like() }
    }

    /// The model space of `d`.
    /// The first triangle the line from `o` along `d` meets, seen from the eye, and where along
    /// `d`: `both` for a parallel view's line, which runs both ways.
    pub fn hit(&self, o: Vec3, d: Vec3, both: bool) -> Option<(f64, &Tri)> {
        let mut best: Option<(f64, &Tri)> = None;
        for t in &self.tris {
            let [a, b, c] = t.p;
            // Möller–Trumbore.
            let (e1, e2) = (b - a, c - a);
            let q = d.cross(e2);
            let det = e1.dot(q);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = o - a;
            let u = s.dot(q) / det;
            let r = s.cross(e1);
            let v = d.dot(r) / det;
            let k = e2.dot(r) / det;
            if u < 0.0 || v < 0.0 || u + v > 1.0 || !(both || k > 0.0) || best.is_some_and(|(bk, _)| bk <= k) {
                continue;
            }
            best = Some((k, t));
        }
        best
    }

    /// The faces of one object of an attached storey, alone, to show it apart.
    pub fn only(&self, storey: Handle, part: Handle) -> Scene {
        let tris = self.tris.iter().filter(|t| t.handle == storey && t.part == part).copied().collect();
        Scene { tris, ..self.like() }
    }

    pub fn of_model(d: &Drawing) -> Scene {
        Scene::of(d, cadcraft_doc::MAX_BLOCK_DEPTH, &mut Parts::storeys(d, cadcraft_doc::MAX_BLOCK_DEPTH))
    }

    /// [`Scene::of_model`], going at most `depth` references deep.
    fn of(d: &Drawing, depth: usize, parts: &mut Parts) -> Scene {
        let ext = d.model.iter().filter(|e| !is_view(e)).fold(Bounds2::default(), |b, e| {
            let eb = cadcraft_doc::extent_bounds(d, e);
            if eb.is_empty() {
                b
            } else if b.is_empty() {
                eb
            } else {
                b.union(&eb)
            }
        });
        let size = if ext.is_empty() { 1.0 } else { ext.min.dist(ext.max).max(1e-9) };
        // About half a pixel of a 2500-pixel view of the whole drawing.
        let opts = Options { tolerance: size * 2e-4, min_dash: size * 4e-4, ..Options::default() };
        // The storeys shown as volumes are not drawn as plans too, nor are the 2D drawings of views.
        let left_out: Vec<Handle> = d
            .model
            .iter()
            .filter(|e| {
                let EntityKind::Insert(i) = &e.kind else { return false };
                is_view(e)
                    || depth > 0 && e.common.extrusion == Vec3::Z && d.block(&i.block).is_some_and(|b| b.xref_path.is_some() && parts.volumes(d, b))
            })
            .map(|e| e.handle)
            .collect();
        let dl = if left_out.is_empty() {
            cadcraft_render::build(d, &Space::Model, &opts)
        } else {
            let mut rest = d.clone();
            for h in left_out {
                rest.model.remove(h);
            }
            cadcraft_render::build(&rest, &Space::Model, &opts)
        };
        let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
        let looks = Looks::of(d, mm);
        let mut s = Scene {
            truncated: dl.truncated,
            mm_per_unit: mm,
            north: d.header.f64("NORTHDIRECTION", 0.0).to_degrees(),
            way: way_of(looks.walls.values().flatten()),
            ..Scene::default()
        };
        let ink: HashMap<Handle, Ink> = dl.prims.iter().rev().map(|p| (p.handle, Ink { rgb: p.color, aci7: p.aci7 })).collect();
        let mut solid: HashSet<Handle> = HashSet::new();
        let mut storeys: Vec<f64> = Vec::new();
        // A floor slab switched off (its layer, or hidden) takes every floor of its storey with it: one looks up at the ceiling.
        let bare: Vec<f64> = d
            .model
            .iter()
            .filter(|e| slab_of(e).is_some_and(|s| s.kind == cadcraft_doc::SlabKind::Floor))
            .filter(|e| !e.common.visible || d.layer(&e.common.layer).is_some_and(|l| !l.visible()))
            .map(|e| floor_of(d, e))
            .collect();
        for e in d.model.iter() {
            // An object the plan does not draw (a 3D face with every edge hidden) takes its own colour.
            let k = ink.get(&e.handle).copied().unwrap_or_else(|| own_ink(d, e));
            if is_view(e) || !e.common.visible || d.layer(&e.common.layer).is_some_and(|l| !l.visible()) || d.hidden_by_level(e) {
                continue;
            }
            s.brush = 0;
            if wall_of(e).is_some() && !storeys.contains(&floor_of(d, e)) {
                storeys.push(floor_of(d, e));
            }
            if let Some(r) = cadcraft_doc::space_of(e)
                && !bare.contains(&floor_of(d, e))
            {
                s.room(d, e, &r, &looks);
            }
            let (t0, g0, c0, f0) = (s.tris.len(), s.segs.len(), s.centres.len(), s.floors.len());
            if let EntityKind::Circle(cadcraft_doc::Circle { center, .. }) | EntityKind::Arc(cadcraft_doc::Arc { center, .. }) = &e.kind
                && e.common.extrusion == Vec3::Z
            {
                s.centres.push(*center + Vec3::Z * floor_of(d, e));
            }
            if s.object(d, e, k, mm, &looks) || s.reference(d, e, depth, parts) {
                solid.insert(e.handle);
                let floor = floor_of(d, e);
                if floor != 0.0 {
                    s.tris[t0..].iter_mut().chain(&mut s.floors[f0..]).flat_map(|t| &mut t.p).for_each(|p| p.z += floor);
                    s.segs[g0..].iter_mut().flat_map(|g| [&mut g.a, &mut g.b]).for_each(|p| p.z += floor);
                    s.centres[c0..].iter_mut().for_each(|p| p.z += floor);
                }
            } else if s.in_own_plane(d, e, k, &opts) {
                solid.insert(e.handle);
            }
        }
        s.brush = 0;
        // The walls show where a room ends: its outline is a line on the floor beside them. Its label stays.
        let walled = d.model.iter().filter(|e| cadcraft_doc::space_of(e).is_some() && storeys.contains(&floor_of(d, e))).map(|e| e.handle).collect();
        for floor in storeys {
            if !bare.contains(&floor) {
                s.ground(floor, &looks);
            }
        }
        s.plan(d, &dl, &ink, &solid, &walled);
        s
    }

    /// The scene cut by the plane through `o` square to `n`: what is on the side `n` points to
    /// goes, and where the plane cuts a face, a line in colour 7 (the section's outline).
    pub fn cut(&self, o: Vec3, n: Vec3) -> Scene {
        let mut s = self.like();
        let side = |p: Vec3| (p - o).dot(n);
        let cross = |a: Vec3, b: Vec3, da: f64, db: f64| a + (b - a) * (da / (da - db));
        s.centres = self.centres.iter().copied().filter(|p| side(*p) <= 0.0).collect();
        s.floors = self.floors.iter().copied().filter(|t| t.p.iter().all(|p| side(*p) <= 0.0)).collect();
        for t in &self.tris {
            s.brush = t.finish;
            let d = t.p.map(side);
            if d.iter().all(|&v| v <= 0.0) {
                s.tri(t.p, t.rgb, t.handle);
                continue;
            }
            if d.iter().all(|&v| v > 0.0) {
                continue;
            }
            // Keep the part behind the plane, and draw where the plane cuts the face.
            let mut kept: Vec<Vec3> = Vec::with_capacity(4);
            let mut on: Vec<Vec3> = Vec::with_capacity(2);
            for j in 0..3 {
                let (a, b, da, db) = (t.p[j], t.p[(j + 1) % 3], d[j], d[(j + 1) % 3]);
                if da <= 0.0 {
                    kept.push(a);
                }
                if (da <= 0.0) != (db <= 0.0) {
                    let x = cross(a, b, da, db);
                    kept.push(x);
                    on.push(x);
                }
            }
            for j in 1..kept.len().saturating_sub(1) {
                s.tri([kept[0], kept[j], kept[j + 1]], t.rgb, t.handle);
            }
            if let [a, b] = on[..] {
                s.seg(a, b, Ink { rgb: t.rgb, aci7: true }, t.handle);
                if let Some(g) = s.segs.last_mut() {
                    g.cut = true;
                }
            }
        }
        for g in &self.segs {
            let (da, db) = (side(g.a), side(g.b));
            let k = Ink { rgb: g.rgb, aci7: g.aci7 };
            match (da <= 0.0, db <= 0.0) {
                (true, true) => {
                    s.seg(g.a, g.b, k, g.handle);
                    if let Some(last) = s.segs.last_mut() {
                        last.cut = g.cut;
                    }
                }
                (true, false) => s.seg(g.a, cross(g.a, g.b, da, db), k, g.handle),
                (false, true) => s.seg(cross(g.a, g.b, da, db), g.b, k, g.handle),
                (false, false) => {}
            }
        }
        s
    }

    /// What of the scene is above or below `outline` (a plan polygon), or all the rest (`inverted`): a clipped reference.
    fn within(&self, outline: &[Vec2], inverted: bool) -> Scene {
        let n = outline.len();
        let turn = |r: &[Vec2], j: usize| {
            let (a, b, c) = (r[j], r[(j + 1) % r.len()], r[(j + 2) % r.len()]);
            (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
        };
        let convex = (0..n).all(|j| turn(outline, j) >= 0.0) || (0..n).all(|j| turn(outline, j) <= 0.0);
        // Convex parts: the outline itself, or its triangles.
        let parts: Vec<Vec<Vec2>> = if convex {
            vec![outline.to_vec()]
        } else {
            triangulate_evenodd(&[outline.to_vec()]).as_chunks::<3>().0.iter().map(|t| t.to_vec()).collect()
        };
        let mut s = self.like();
        let mut rest = None;
        for ring in &parts {
            let area: f64 = (0..ring.len()).map(|j| (ring[j], ring[(j + 1) % ring.len()])).map(|(a, b)| a.x * b.y - a.y * b.x).sum();
            // Inside each side: `n · p ≤ c`.
            let sides: Vec<(Vec3, f64)> = (0..ring.len())
                .map(|j| {
                    let (a, b) = (ring[j], ring[(j + 1) % ring.len()]);
                    let n = Vec3::new(b.y - a.y, a.x - b.x, 0.0) * area.signum();
                    (n, n.dot(a.to3(0.0)))
                })
                .collect();
            if !inverted {
                self.part(&sides, &mut s);
                continue;
            }
            // Past one side, and inside those before it: what is outside, each piece once.
            let from: &Scene = rest.as_ref().unwrap_or(self);
            let mut out = self.like();
            for (j, (n, c)) in sides.iter().enumerate() {
                let mut past = sides[..j].to_vec();
                past.push((*n * -1.0, -c));
                from.part(&past, &mut out);
            }
            rest = Some(out);
        }
        rest.unwrap_or(s)
    }

    /// Puts in `s` what of the scene is inside all of `sides`, each `n · p ≤ c`.
    fn part(&self, sides: &[(Vec3, f64)], s: &mut Scene) {
        let keep = |mut poly: Vec<Vec3>, closed: bool| {
            for (n, c) in sides {
                if poly.iter().all(|p| n.dot(*p) <= *c) {
                    continue;
                }
                let mut out = Vec::with_capacity(poly.len() + 1);
                let m = poly.len();
                for j in 0..m {
                    let (a, b) = (poly[j], poly[(j + 1) % m]);
                    let (da, db) = (n.dot(a) - c, n.dot(b) - c);
                    if da <= 0.0 {
                        out.push(a);
                    }
                    if (closed || j + 1 < m) && (da <= 0.0) != (db <= 0.0) {
                        out.push(a + (b - a) * (da / (da - db)));
                    }
                }
                poly = out;
            }
            poly
        };
        for t in &self.tris {
            let p = keep(t.p.to_vec(), true);
            for j in 1..p.len().saturating_sub(1) {
                s.paint([p[0], p[j], p[j + 1]], t.rgb, t.finish, t.handle);
            }
        }
        for t in &self.floors {
            let p = keep(t.p.to_vec(), true);
            s.floors.extend((1..p.len().saturating_sub(1)).map(|j| Tri { p: [p[0], p[j], p[j + 1]], ..*t }));
        }
        for g in &self.segs {
            if let [a, b] = keep(vec![g.a, g.b], false)[..] {
                s.seg(a, b, Ink { rgb: g.rgb, aci7: g.aci7 }, g.handle);
            }
        }
        s.centres.extend(self.centres.iter().filter(|p| sides.iter().all(|(n, c)| n.dot(**p) <= *c)));
    }

    /// An empty scene to put parts of this one in.
    fn like(&self) -> Scene {
        Scene { truncated: self.truncated, mm_per_unit: self.mm_per_unit, north: self.north, way: self.way, ..Scene::default() }
    }

    fn full(&mut self) -> bool {
        let full = self.tris.len() + self.segs.len() >= MAX_ITEMS;
        self.truncated |= full;
        full
    }

    pub(crate) fn tri(&mut self, p: [Vec3; 3], rgb: Rgb, handle: Handle) {
        if !self.full() {
            self.tris.push(Tri { p, rgb, handle, part: Handle::default(), finish: self.brush, open: self.pierced });
        }
    }

    /// A face made of `finish`.
    pub(crate) fn paint(&mut self, p: [Vec3; 3], rgb: Rgb, finish: u8, handle: Handle) {
        let was = std::mem::replace(&mut self.brush, finish);
        self.tri(p, rgb, handle);
        self.brush = was;
    }

    /// The segments of the objects that have no face: the lines and texts, all that shows of them.
    pub(crate) fn loose(&self) -> &[Seg] {
        self.loose.get_or_init(|| {
            let faced: HashSet<Handle> = self.tris.iter().map(|t| t.handle).collect();
            self.segs.iter().filter(|s| !faced.contains(&s.handle)).copied().collect()
        })
    }

    pub(crate) fn seg(&mut self, a: Vec3, b: Vec3, k: Ink, handle: Handle) {
        if !self.full() {
            self.segs.push(Seg { a, b, rgb: k.rgb, aci7: k.aci7, handle, cut: false });
        }
    }

    pub(crate) fn quad(&mut self, q: [Vec3; 4], rgb: Rgb, h: Handle) {
        self.tri([q[0], q[1], q[2]], rgb, h);
        self.tri([q[0], q[2], q[3]], rgb, h);
    }

    /// An object drawn in 3D by itself (a 3D object or a building object): true when it was,
    /// so the plan leaves it out.
    fn object(&mut self, d: &Drawing, e: &Entity, k: Ink, mm: f64, looks: &Looks) -> bool {
        let h = e.handle;
        match &e.kind {
            EntityKind::Line(l) => {
                self.seg(l.a, l.b, k, h);
                self.thick(&[l.a, l.b], e.common.thickness, k, h);
                true
            }
            EntityKind::Polyline3d(p) => {
                let n = p.points.len();
                let pieces = if p.closed { n } else { n.saturating_sub(1) };
                for i in 0..pieces {
                    if let (Some(a), Some(b)) = (p.points.get(i), p.points.get((i + 1) % n)) {
                        self.seg(*a, *b, k, h);
                    }
                }
                true
            }
            EntityKind::Face3d(f) => {
                let c = f.corners;
                self.quad(c, k.face(), h);
                for i in 0..4 {
                    if f.hidden_edges & (1 << i) == 0 {
                        self.seg(c[i], c[(i + 1) % 4], k, h);
                    }
                }
                true
            }
            EntityKind::PolyfaceMesh(m) => {
                let was = self.brush;
                self.brush = finish::chosen(&e.common.xdata, Place::Solid).unwrap_or(looks.usual(Place::Solid));
                for f in &m.faces {
                    let Some(face) = m.face3d(f) else { continue };
                    let c = face.corners;
                    self.tri([c[0], c[1], c[2]], k.face(), h);
                    if c[3] != c[2] {
                        self.tri([c[0], c[2], c[3]], k.face(), h);
                    }
                    for i in 0..4 {
                        if face.hidden_edges & (1 << i) == 0 && c[i] != c[(i + 1) % 4] {
                            self.seg(c[i], c[(i + 1) % 4], k, h);
                        }
                    }
                }
                self.brush = was;
                true
            }
            EntityKind::Insert(i) => self.heated_floor(d, h, mm) || self.building(d, e, i, k, mm, looks),
            _ => false,
        }
    }

    /// A reference to a block or an attached drawing that holds volumes (a storey's walls, a 3D
    /// block): the block's own scene, put where the reference is. False for any other, which the
    /// plan draws.
    // ponytail: an inverted XCLIP shows the whole block; a mirrored or tilted extrusion stays with the plan.
    fn reference(&mut self, d: &Drawing, e: &Entity, depth: usize, parts: &mut Parts) -> bool {
        let EntityKind::Insert(i) = &e.kind else { return false };
        let Some(b) = d.block(&i.block).filter(|_| depth > 0 && e.common.extrusion == Vec3::Z) else { return false };
        if !parts.volumes(d, b) {
            return false;
        }
        let key = parts.scene(d, e, b, depth);
        let Some(mut part) = parts.scenes.get(&key).cloned() else { return false };
        if let Some(clip) = i.clip.as_ref().filter(|c| c.active()) {
            part = Arc::new(part.within(&clip.polygon(), clip.inverted));
        }
        self.truncated |= part.truncated;
        let (sn, cs) = i.rotation.sin_cos();
        let turn = |x: f64, y: f64| Vec3::new(x * cs - y * sn, x * sn + y * cs, 0.0);
        // A building of attached storeys has their way.
        if self.way == Vec2::new(1.0, 0.0) {
            self.way = turn(part.way.x, part.way.y).xy();
        }
        for (row, col) in (0..i.rows.max(1)).flat_map(|r| (0..i.cols.max(1)).map(move |c| (r, c))) {
            if self.full() {
                break;
            }
            let o = i.insert + turn(f64::from(col) * i.col_spacing, f64::from(row) * i.row_spacing);
            let at = |p: Vec3| {
                let v = p - b.base;
                o + turn(v.x * i.scale.x, v.y * i.scale.y) + Vec3::Z * (v.z * i.scale.z)
            };
            let from = self.tris.len();
            for t in &part.tris {
                self.paint(t.p.map(at), t.rgb, t.finish, e.handle);
            }
            self.tris.iter_mut().skip(from).zip(&part.tris).for_each(|(n, t)| n.part = t.handle);
            self.floors.extend(part.floors.iter().map(|t| Tri { p: t.p.map(at), handle: e.handle, ..*t }));
            for g in &part.segs {
                self.seg(at(g.a), at(g.b), Ink { rgb: g.rgb, aci7: g.aci7 }, e.handle);
            }
            self.centres.extend(part.centres.iter().map(|p| at(*p)));
        }
        true
    }

    /// Lets what was drawn since `from` (its triangles, its lines) fall by `fall` for a length of 1 toward the angle `way`, from the highest edge of `outline`.
    fn tilt(&mut self, from: (usize, usize), outline: &[Vec2], fall: f64, way: f64) {
        if !(fall > 0.0 && fall.is_finite() && way.is_finite()) {
            return;
        }
        let toward = Vec2::from_angle(way);
        let start = outline.iter().map(|p| p.dot(toward)).fold(f64::MAX, f64::min);
        let lower = |p: &mut Vec3| p.z -= (Vec2::new(p.x, p.y).dot(toward) - start) * fall;
        self.tris.iter_mut().skip(from.0).flat_map(|t| &mut t.p).for_each(lower);
        self.segs.iter_mut().skip(from.1).flat_map(|s| [&mut s.a, &mut s.b]).for_each(lower);
    }

    /// A building object as solids (sizes as the IFC export writes them); false for any other block reference.
    fn building(&mut self, d: &Drawing, e: &Entity, i: &cadcraft_doc::Insert, k: Ink, mm: f64, looks: &Looks) -> bool {
        let h = e.handle;
        let u = |v: f64| v / mm;
        let world = |p: Vec2| {
            let (s, c) = i.rotation.sin_cos();
            let (x, y) = (p.x * i.scale.x, p.y * i.scale.y);
            Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c)
        };
        self.supports(d, e, mm, looks);
        self.stand(d, e, mm, &looks.decks);
        if let Some(w) = wall_of(e) {
            self.wall(d, e, &w, i, k, looks);
        } else if let Some(op) = opening_of(e) {
            self.opening(&op, in_panels(d, h), &world, k, h);
        } else if let Some(sl) = slab_of(e) {
            // To its edge: a roof slab may stand out beyond the walls.
            let (mut outline, high): (Vec<Vec2>, f64) = (sl.edge_outline().into_iter().map(world).collect(), sl.edge_elevation_mm());
            if sl.kind == cadcraft_doc::SlabKind::Floor {
                outline = recessed(&outline, u(RECESS_MM));
            }
            let holes: Vec<Vec<Vec2>> = sl.holes.iter().map(|r| r.iter().map(|p| world(*p)).collect()).collect();
            // Its top is what one walks on or what keeps the rain out; a floor outside the walls is a terrace.
            let place = match sl.kind {
                cadcraft_doc::SlabKind::Roof => Some(Place::FlatRoof),
                cadcraft_doc::SlabKind::Floor => {
                    let mid = outline.iter().fold(Vec2::ZERO, |a, p| a + *p) / outline.len().max(1) as f64;
                    let out = looks.grid(floor_of(d, e)).is_some_and(|g| g.outside(mid));
                    Some(if out { Place::ExteriorFloor } else { looks.underfoot(floor_of(d, e)) })
                }
                cadcraft_doc::SlabKind::Foundation => None,
            };
            // Its own finish, else that of its top layer, else the drawing's.
            let top = finish::chosen_of(&e.common.xdata, &[Place::Floor, Place::ExteriorFloor, Place::FlatRoof]).or_else(|| {
                let (place, usual) = place.map(|p| (p, looks.usual(p)))?;
                sl.top_face().and_then(|f| finish::of_face(f, place, usual)).or(Some(usual))
            });
            // A cold room panel shows its two sheets: the one of the ceiling is seen from under it.
            let chosen = finish::chosen_of(&e.common.xdata, &[Place::ExteriorWall, Place::InteriorWall]);
            let sheets = sl.style.as_ref().and_then(ColdPanel::of).map(|p| p.faces.map(|f| finish::panel_face(f, chosen)));
            let [over, under] = sheets.unwrap_or_default();
            let top = finish::chosen_of(&e.common.xdata, &[Place::Floor, Place::ExteriorFloor, Place::FlatRoof]).or(over).or(top);
            self.brush = of("concrete");
            let (t0, s0, z0, z1) = (self.tris.len(), self.segs.len(), u(high - sl.thickness_mm), u(high));
            match &sl.joists {
                // A floor on joists is a topping over them, not a solid slab.
                Some(j) => {
                    let split = (z1 - u(j.top_mm)).max(z0);
                    self.prism(&outline, &holes, split, z1, k, h);
                    self.paint_flat(t0, [(z1, top), (split, under)]);
                    let lines: Vec<[Vec2; 2]> = sl.joist_lines().iter().map(|l| l.map(world)).collect();
                    self.joist_floor(&outline, &holes, (z0, split), j, &lines, (mm, h));
                }
                None => {
                    self.prism(&outline, &holes, z0, z1, k, h);
                    self.paint_flat(t0, [(z1, top), (z0, under)]);
                }
            }
            self.tilt((t0, s0), &outline, sl.slope_pct / 100.0, sl.slope_direction_deg.to_radians());
        } else if let Some(st) = struct_of(e) {
            return self.structure(e, &st, &world, (k, h), mm);
        } else if let Some((mut p, a, b)) = d.duct_ends(h) {
            p.level_mm = p.level_mm.or_else(|| looks.mounts.laid.get(&h).copied());
            let bent = looks.bent(h);
            if p.is_vertical() {
                self.vertical_duct(&p, (a, b), bent.0, mm, (k, h));
            } else {
                let turns = looks.turns.get(&h).copied().unwrap_or_default();
            self.duct(&p, (a, b), (&looks.joined, looks.mounts.necks.get(&h).copied().unwrap_or_default(), turns, bent), mm, (k, h));
            }
        } else if let Some((p, a, b)) = d.trunking_ends(h) {
            match p.rise_mm.filter(|r| r.abs() > 1e-9) {
                Some(rise) => self.trunking_rise(&p, &world, rise, mm, (k, h)),
                None => {
                    let turns = looks.turns.get(&h).copied().unwrap_or_default();
                    self.trunking(&p, (a, b), (&mouths(&looks.trays, floor_of(d, e), &p, (a, b), p.straight_range()), turns, looks.bent(h)), mm, (k, h));
                }
            }
        } else if let Some(c) = ceiling_of(e) {
            self.ceiling(c, &world, (k, h));
        } else if let Some(c) = curtain_of(e) {
            self.curtain(&c, &world, k, h, mm);
        } else if let Some((p, a, b)) = d.pipe_ends(h) {
            let ramps = looks.ramps.get(&h).copied().unwrap_or_default();
            let bent = looks.bent(h);
            if p.is_vertical() {
                self.vertical_pipe(&p, (a, b), bent.0, mm, (k, h));
            } else {
                let turns = looks.turns.get(&h).copied().unwrap_or_default();
                self.pipe(&p, (a, b), looks.rises.get(&h).copied().unwrap_or_default(), (ramps, turns, bent), mm, (k, h));
            }
        } else if let Some((p, a, b)) = d.cable_ends(h) {
            let floor = floor_of(d, e);
            let (lie, lay) = looks.cable_course(floor, (a, b), mm);
            self.cable(&p, (a, b), (&looks.drops, &looks.units, &lie, lay), mm, (k, h));
        } else if self.whole(d, e, &world, k, mm, looks) {
        } else if let Some(f) = cadcraft_doc::fence_of(e) {
            self.fence(&f, &world, k, h, mm);
        } else if let Some(g) = cadcraft_doc::gate_of(e) {
            self.gate(&g.build(), &g.spec, &world, h, mm);
        } else if let Some(st) = stair_of(e) {
            self.metalwork(&st.metalwork(), st.units, &world, (k, h));
        } else if let Some(r) = cadcraft_doc::rack_of(e) {
            self.rack(&r, &world, (k, h));
        } else if let Some(r) = rail_of(e) {
            if let Some(work) = r.build() {
                self.metalwork(&work.work, r.units, &world, (k, h));
            }
        } else if let Some(w) = walk_of(e) {
            self.metalwork(&w.metalwork(), w.units, &world, (k, h));
        } else if let Some(p) = frame_of(e) {
            self.roof_frame(&p, e.common.color != cadcraft_color::Color::ByLayer, &world, (k, h));
        } else if let Some(q) = equipment_of(e) {
            Kit { scene: self, place: &world, z0: equipment_low(&q), mm, ink: k, handle: h }.equipment(&q);
        } else if let Some(a) = ahu_of(e) {
            let (tall, z0) = unit_place(&a);
            Kit { scene: self, place: &world, z0, mm, ink: k, handle: h }.ahu(&a, tall, looks.mounts.ports.get(&h).map_or(&[], Vec::as_slice), !looks.open_sky(floor_of(d, e), world(Vec2::ZERO)));
        } else if let Some(t) = air_terminal_of(e) {
            let z0 = t.bottom_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
            let mut kit = Kit { scene: self, place: &world, z0, mm, ink: k, handle: h };
            kit.terminal(&t.model, TERMINAL_MM);
            // The duct over it comes down to its neck.
            if let Some((axis, wide)) = looks.mounts.stems.get(&h).filter(|s| s.0 > z0 + TERMINAL_MM) {
                kit.rod((0.0, 0.0, 0.0), Axis::Z, (TERMINAL_MM, axis - z0), wide.min(t.model.neck_mm) / 2.0, Of::Galvanised);
            }
        } else {
            return self.fitting(d, e, i, (k, mm), looks);
        }
        true
    }

    /// A fitting of the services as a solid: a control device, a pipework part, a duct accessory
    /// or a riser's shaft; false for any other block reference.
    fn fitting(&mut self, d: &Drawing, e: &Entity, i: &cadcraft_doc::Insert, (k, mm): (Ink, f64), looks: &Looks) -> bool {
        let h = e.handle;
        let at = Vec2::new(i.insert.x, i.insert.y);
        let u = |v: f64| v / mm;
        let world = |p: Vec2| {
            let (s, c) = i.rotation.sin_cos();
            let (x, y) = (p.x * i.scale.x, p.y * i.scale.y);
            Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c)
        };
        // What stands against a wall and was put on its axis comes out to its face.
        let out_of_wall = || {
            let front = world(Vec2::new(0.0, -1.0)) - at;
            let face = looks.face_near(floor_of(d, e), at, u(BESIDE_MM), front).filter(|(on, n)| n.dot(*on - at) > 0.0);
            face.map_or(Vec2::ZERO, |(on, _)| on - at)
        };
        if let Some((dv, q)) = device_of(e).filter(|v| under_module(v.kind)).and_then(|v| Some((v, looks.mounts.module_over(floor_of(d, e), at)?))) {
            self.module_box(q, at, dv.board_mm(), mm, (k, h));
        } else if let Some(dv) = device_of(e) {
            let hangs = hangs(dv.kind);
            let board = dv.kind == DeviceKind::Panel;
            let near = |reach: f64| looks.face_near(floor_of(d, e), at, u(reach), Vec2::ZERO);
            // A board keeps its place, its back to the wall; the rest is put on the wall it is beside.
            let back = board && near(dv.board_mm().2).is_some_and(|(_, n)| n.dot(world(Vec2::new(0.0, -1.0)) - at) < 0.0);
            let wall = if hangs || board { None } else { near(BESIDE_MM) };
            // Away from a wall, a symbol's stem or half circle shows the way it looks: +y.
            let turn = if drawn_forward(dv.kind) || board && !back { 1.0 } else { -1.0 };
            // Any other box is centred on its place, its front towards −y, unless it goes to a wall.
            let boxed = !board && dv.kind.default_box_mm().is_some();
            let free = |p: Vec2| if boxed { world(p + Vec2::new(0.0, u(dv.board_mm().2 / 2.0))) } else { world(p * turn) };
            let place = |p: Vec2| wall.map_or_else(|| free(p), |w| on_face(w, p));
            let mut kit = Kit { scene: self, place: &place, z0: 0.0, mm, ink: k, handle: h };
            kit.device(&dv);
            if dv.kind == DeviceKind::ChargingPoint && wall.is_none() {
                kit.post(dv.height_mm - dv.board_mm().0 / 2.0, -dv.board_mm().2 / 2.0);
            }
        } else if let Some(p) = pergola_of(e) {
            Kit { scene: self, place: &world, z0: p.elevation_mm, mm, ink: k, handle: h }.pergola(&p);
        } else if let Some(f) = furniture_of(e) {
            let out = out_of_wall();
            let place = |p: Vec2| world(p) + out;
            Kit { scene: self, place: &place, z0: f.bottom_mm.unwrap_or(0.0), mm, ink: k, handle: h }.furniture(&f);
        } else if let Some(f) = sanitary_of(e) {
            let z0 = f.bottom_mm.unwrap_or(f.kind.default_bottom_mm());
            let out = out_of_wall();
            let place = |p: Vec2| world(p) + out;
            Kit { scene: self, place: &place, z0, mm, ink: k, handle: h }.sanitary(&f);
        } else if let Some(c) = control_of(e).filter(|c| c.height_mm > 0.0) {
            // At its fitting height.
            let wall = looks.face_near(floor_of(d, e), at, u(BESIDE_MM), Vec2::ZERO);
            let place = |p: Vec2| wall.map_or_else(|| world(p), |w| on_face(w, p));
            Kit { scene: self, place: &place, z0: 0.0, mm, ink: k, handle: h }.control(c.kind, c.height_mm);
        } else if let Some((c, m)) = control_of(e).zip(looks.mounts.devices.get(&h)) {
            let place = |p: Vec2| m.at + m.along * p.x + m.along.perp() * p.y;
            Kit { scene: self, place: &place, z0: m.top_mm, mm, ink: k, handle: h }.mounted(c.kind);
        } else if let Some(pt) = part_of(e) {
            // A valve, a pump or a vessel.
            let tall = part_height(&pt);
            let z0 = looks.mounts.undersides.get(&h).copied().unwrap_or(DEFAULT_ALTITUDE_MM);
            // Lagged as its pipes are.
            if pt.insulation_mm > 0.0 {
                self.brush = of(if pt.kind.is_refrigerant() { "ceramic" } else { "dark" });
            }
            Kit { scene: self, place: &world, z0, mm, ink: k, handle: h }.part(&pt, (pt.length_mm, pt.width_mm, tall));
        } else if let Some(ac) = looks.mounts.accessories.get(&h) {
            let z0 = looks.mounts.undersides.get(&h).copied().unwrap_or(DEFAULT_ALTITUDE_MM);
            Kit { scene: self, place: &world, z0, mm, ink: k, handle: h }.accessory(ac);
        } else if let Some((r, middle)) = any_riser_of(e).map(|r| (r.clone(), centre(&r.outline))) {
            // A riser goes floor to floor, or from or to the run it takes: its duct, else its shaft.
            let ring: Vec<Vec2> = r.outline.iter().map(|p| world(*p)).collect();
            let what = if r.is_cable() { Carried::Cables } else { Carried::Air };
            let (above, below) = riser_sides(&r);
            let taken = looks.taken(floor_of(d, e), what, &ring, u(SHAFT_REACH_MM));
            let mut z = riser_span(above, above && below, r.height_mm, taken);
            let turned = looks.turned.get(&h);
            if let Some(bend) = turned.and_then(|t| t.ladder_mm) {
                z = if above { (bend, z.1.max(bend)) } else { (z.0.min(bend), bend) };
            }
            if r.is_cable() {
                self.cable_ladder(&r, &world, z, mm, (k, h));
                return true;
            }
            if turned.is_some() {
                // Its duct is the run's, turned up or down.
                return true;
            }
            // In the colour of its air, as the ones its runs draw, unless it was given its own.
            let k = if e.common.color == cadcraft_color::Color::ByLayer { air_ink(d, r.air).unwrap_or(k) } else { k };
            // The sections it has below and above this floor, where they are known.
            let (up, down) = r.ends();
            match (down.and_then(|e| e.size), up.and_then(|e| e.size)) {
                (Some(low), Some(high)) => {
                    let split = taken.unwrap_or(((z.0 + z.1) / 2.0, (z.0 + z.1) / 2.0));
                    self.riser_through(world(middle), (low, high), z, split, mm, (k, h));
                }
                (Some(size), None) | (None, Some(size)) => self.riser_duct(world(middle), size, z, mm, (k, h)),
                (None, None) => self.prism(&ring, &[], u(z.0), u(z.1), k, h),
            }
        } else if let Some(r) = pipe_riser_of(e) {
            // Its pipes side by side in the shaft.
            let (ring, middle): (Vec<Vec2>, _) = (r.outline.iter().map(|p| world(*p)).collect(), centre(&r.outline));
            let (above, below) = pipe_sides(&r);
            let z = riser_span(above, above && below, r.height_mm, looks.taken(floor_of(d, e), Carried::Pipes, &ring, u(SHAFT_REACH_MM)));
            let tubes = r.lines.iter().flat_map(|l| [l.dn_mm, l.gas_dn_mm, l.gas2_dn_mm].map(|d| (d, l.insulation_mm, l.service)));
            let pipes: Vec<(f64, &str)> = tubes.filter(|d| d.0 > 0.0).map(|(d, i, s)| (d + 2.0 * i, pipe_finish(s, None, i > 0.0))).collect();
            let none = pipes.is_empty();
            // Those their runs turn into the shaft are theirs to draw, each the nearest in size; the others stand beside them.
            let turned = looks.turned.get(&h);
            let mut left = pipes;
            for d in turned.iter().flat_map(|t| &t.pipes) {
                if let Some(k) = (0..left.len()).min_by(|a, b| (left[*a].0 - d).abs().total_cmp(&(left[*b].0 - d).abs())) {
                    left.remove(k);
                }
            }
            let (across, mut x) = match turned {
                Some(t) => (t.beside.0, t.beside.1 + 30.0),
                None => (Vec2::new(1.0, 0.0), -(left.iter().map(|p| p.0).sum::<f64>() + 30.0 * left.len().saturating_sub(1) as f64) / 2.0),
            };
            // `across` is the drawing's already, `middle` still the block's.
            let at = world(middle);
            for &(d, made) in &left {
                self.upright(at + across * u(x + d / 2.0), (u(z.0), u(z.1)), &round(u(d / 2.0)), made, (k, h));
                x += d + 30.0;
            }
            if none {
                self.prism(&ring, &[], u(z.0), u(z.1), k, h);
            }
        } else {
            return false;
        }
        true
    }

    /// A curtain wall: glass along its path, mullions every panel and at the ends, transoms
    /// every row and at the foot and the head.
    /// A curtain wall from the pieces the plan and the take-off read: uprights, rails and what fills each cell.
    fn curtain(&mut self, c: &cadcraft_doc::CurtainParams, world: &dyn Fn(Vec2) -> Vec2, k: Ink, h: Handle, mm: f64) {
        use cadcraft_doc::{CURTAIN_BAR_MM, CURTAIN_SOLID_MM, CurtainFill, CurtainGlazing};
        let u = |v: f64| v / mm;
        let built = c.build();
        let at = |p: Vec2| world(p / mm);
        let rgb = u32::from_str_radix(c.colour.trim_start_matches('#'), 16).map_or(k.face(), |n| Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        let ink = Ink { rgb, aci7: false };
        let (z0, z1) = (u(c.elevation_mm), u(c.elevation_mm + c.height_mm));
        for m in &built.mullions {
            self.brush = 0;
            let ring: Vec<Vec2> = c.mullion_ring(m).iter().map(|p| at(*p)).collect();
            self.prism(&ring, &[], z0, z1, ink, h);
        }
        for r in &built.rails {
            self.brush = 0;
            self.run((at(r.a), at(r.b)), u(c.elevation_mm + r.z_mm), (u(c.depth_mm), u(CURTAIN_BAR_MM)), false, rgb, h);
        }
        for p in &built.panels {
            let (a, b) = (at(p.a), at(p.b));
            let (low, high) = (u(c.elevation_mm + p.z0_mm), u(c.elevation_mm + p.z1_mm));
            let len = a.dist(b);
            if len <= 1e-9 || high <= low {
                continue;
            }
            let dir = (b - a) * (1.0 / len);
            if p.fill == CurtainFill::Solid {
                let side = dir.perp() * (u(CURTAIN_SOLID_MM) / 2.0);
                self.brush = 0;
                self.prism(&[a - side, b - side, b + side, a + side], &[], low, high, ink, h);
                continue;
            }
            // Clear and tinted glass are seen through; milky and mirror glass are not.
            let (brush, glass) = match c.glazing {
                CurtainGlazing::Clear => (GLASS_FINISH, GLASS),
                CurtainGlazing::Tinted => (GLASS_FINISH, Rgb(90, 110, 120)),
                CurtainGlazing::Opal => (0, Rgb(232, 234, 232)),
                CurtainGlazing::Mirror => (0, Rgb(150, 176, 200)),
            };
            self.brush = brush;
            self.quad([a.to3(low), b.to3(low), b.to3(high), a.to3(high)], glass, h);
            if matches!(p.fill, CurtainFill::Window | CurtainFill::Door) {
                // Its own frame inside the cell, and the handle of a door outside and in.
                self.brush = 0;
                let (w, deep) = (u(CURTAIN_BAR_MM), dir.perp() * (u(c.depth_mm) * 0.3));
                let on = |t: f64| a + dir * t;
                for (from, to) in [(w / 2.0, w * 1.5), (len - w * 1.5, len - w / 2.0)] {
                    self.prism(&[on(from) - deep, on(to) - deep, on(to) + deep, on(from) + deep], &[], low, high, ink, h);
                }
                for z in [low, high - w] {
                    self.run((on(w * 1.5), on(len - w * 1.5)), z + w / 2.0, (deep.len() * 2.0, w), false, rgb, h);
                }
                if p.fill == CurtainFill::Door {
                    let t = len - w * 2.5;
                    let out = dir.perp() * (u(c.depth_mm) * 0.6);
                    for side in [out, -out] {
                        let q = [on(t) + side, on(t + w / 3.0) + side, on(t + w / 3.0) + side * 1.15, on(t) + side * 1.15];
                        self.prism(&q, &[], low + u(850.0), low + u(1350.0), Ink { rgb: Rgb(200, 204, 208), aci7: false }, h);
                    }
                }
            }
        }
    }

    /// A wall: each straight piece of its centre line between its two faces, from the floor to
    /// its height, less its openings (below the sill and above the head stay).
    fn wall(&mut self, d: &Drawing, e: &Entity, w: &cadcraft_doc::WallParams, i: &cadcraft_doc::Insert, k: Ink, looks: &Looks) {
        let h = e.handle;
        let grid = looks.grid(floor_of(d, e)).filter(|_| w.thickness() >= w.units.to_units(THINNEST_OUTER_MM));
        let plain = of("casing");
        self.brush = plain;
        let [first, last] = wall_faces(e, w, looks.underfoot(floor_of(d, e)) == Place::FlatRoof, looks);
        let place = wall_place(i);
        let path: Vec<Vec2> = w.centreline().iter().map(|p| place.to_world(*p)).collect();
        let top = w.units.to_units(w.height);
        let openings = openings_of(d, h, w, &path);
        for WallPiece { seg, a, dir, len, quad } in wall_pieces(w, &place) {
            // What each of its two faces is made of, by the way it looks: along `across`, or against it.
            let across = dir.perp();
            let middle = quad.iter().fold(Vec2::ZERO, |s, q| s + *q) / 4.0;
            let made = |f: Vec2, t: Vec2, (inner, outer): (u8, u8)| {
                let n = if (f - middle).dot(across) >= 0.0 { across } else { across * -1.0 };
                (n, if grid.is_some_and(|g| g.seen(f, t, n) > 0.3) { outer } else { inner })
            };
            let faces = [made(quad[0], quad[1], first), made(quad[3], quad[2], last)];
            // A face running past several rooms is cut where one with a finish of its own begins or ends.
            let rooms: Vec<_> = looks.rooms.iter().filter(|r| r.0 == storey(floor_of(d, e))).collect();
            let mut splits: Vec<f64> = rooms.iter().flat_map(|r| r.1.iter().map(|p| dir.dot(*p - a))).filter(|t| *t > 0.0 && *t < len).collect();
            splits.sort_by(f64::total_cmp);
            splits.dedup_by(|x, y| (*x - *y).abs() < len * 1e-6);
            let (t0, s0) = (self.tris.len(), self.segs.len());
            let quad = quad.to_vec();
            // The band of the piece from `t0` to `t1` along it (cut square where that is not an end).
            let span = |t0: f64, t1: f64| {
                let mut q = quad.clone();
                if t0 > 1e-9 {
                    q = clip(&q, dir * -1.0, dir.dot(a) + t0);
                }
                if t1 < len - 1e-9 {
                    q = clip(&q, dir, -dir.dot(a) - t1);
                }
                q
            };
            // Bands along the piece: (from, to, bottom, top) with the openings' gaps.
            let mut cuts: Vec<(f64, f64, f64, f64)> = openings.iter().filter(|o| o.0 == seg).map(|o| (o.1, o.2, o.3, o.4)).collect();
            cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
            // Where bands meet, no edge up the wall: only the openings' jambs, from sill to head.
            let ends: Vec<f64> = cuts.iter().flat_map(|c| [c.0, c.1]).chain(splits.iter().copied()).collect();
            let eps = len * 1e-9 + 1e-9;
            let seam = |p: Vec2| {
                let t = dir.dot(p - a);
                t > eps && t < len - eps && ends.iter().any(|e| (e - t).abs() <= eps.max(1e-6 * len))
            };
            let glass = w.style.glazed_above_mm.map(|g| w.units.to_units(g)).filter(|g| *g < top).unwrap_or(top);
            let glazing = Glazing { start: a + across * (middle - a).dot(across), dir, thick: w.thickness(), mm: w.units.mm_per_unit };
            let band = |s: &mut Scene, t0: f64, t1: f64, z0: f64, z1: f64| {
                let mut from = t0;
                for to in splits.iter().copied().filter(|t| *t > t0 && *t < t1).chain([t1]) {
                    s.prism_cut(&span(from, to), &[], (z0, z1.min(glass)), k, h, &seam);
                    s.glazed(&glazing, (from, to), (z0.max(glass), z1), k, h);
                    from = to;
                }
            };
            let mut at = 0.0;
            for &(from, to, sill, head) in &cuts {
                let (from, to) = (from.clamp(at, len), to.clamp(at, len));
                if from > at {
                    band(self, at, from, 0.0, top);
                }
                if to > from {
                    if sill > 0.0 {
                        band(self, from, to, 0.0, sill.min(top));
                    }
                    if head < top {
                        band(self, from, to, head.max(0.0), top);
                    }
                    let edge = Ink { rgb: darker(k.face()), aci7: false };
                    let (z0, z1) = (sill.max(0.0), head.min(top));
                    for t in [from, to] {
                        for q in [&quad[0], &quad[3]] {
                            let off = *q - a - dir * dir.dot(*q - a);
                            let p = a + dir * t + off;
                            if z1 > z0 {
                                self.seg(Vec3::new(p.x, p.y, z0), Vec3::new(p.x, p.y, z1), edge, h);
                            }
                        }
                    }
                }
                at = at.max(to);
            }
            if at < len {
                band(self, at, len, 0.0, top);
            }
            // An end that stops on another wall is inside it, or flush with its far face: not to be seen.
            let last = path.len().saturating_sub(2);
            // Its upright edges are seen at a corner only (each layer has its own cut there), not where it stops along a wall.
            let j = &w.joints;
            let ends = [
                (quad[0], quad[3], seg == 0 && j.start.is_some(), !j.start_layers.is_empty()),
                (quad[1], quad[2], seg == last && j.end.is_some(), !j.end_layers.is_empty()),
            ];
            for (p, q, _, corner) in ends.into_iter().filter(|e| e.2 && !w.closed) {
                let along = (q - p).normalized();
                let on = |v: &Vec3| (v.xy() - p).cross(along).abs() < 1e-6 * len.max(1.0);
                let mine = self.tris.split_off(t0.min(self.tris.len()));
                self.tris.extend(mine.into_iter().filter(|t| !t.p.iter().all(on)));
                let mine = self.segs.split_off(s0.min(self.segs.len()));
                self.segs.extend(mine.into_iter().filter(|s| (corner && s.a.z != s.b.z) || !(on(&s.a) && on(&s.b))));
            }
            // Nor across its top or its foot where two of its bands meet.
            let mine = self.segs.split_off(s0.min(self.segs.len()));
            let joint = |s: &Seg| {
                s.a.z == s.b.z && (s.a.z == top || s.a.z == 0.0) && seam(s.a.xy()) && seam(s.b.xy()) && (s.b - s.a).xy().dot(dir).abs() < eps
            };
            self.segs.extend(mine.into_iter().filter(|s| !joint(s)));
            self.paint_faces(t0, plain, (middle, across), &faces, &rooms);
        }
    }

    /// Gives the level triangles from `t0` on the finish of their height, where one is given.
    fn paint_flat(&mut self, t0: usize, faces: [(f64, Option<u8>); 2]) {
        for t in &mut self.tris[t0..] {
            if let Some(f) = faces.iter().find(|(z, _)| t.p.iter().all(|p| p.z == *z)).and_then(|f| f.1) {
                t.finish = f;
            }
        }
    }

    /// Gives the upright triangles of a wall piece, from `t0` on, the finish of the face they are on.
    fn paint_faces(&mut self, t0: usize, plain: u8, (middle, across): (Vec2, Vec2), faces: &[(Vec2, u8)], rooms: &[&(i64, Vec<Vec2>, u8)]) {
        for t in &mut self.tris[t0..] {
            let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalized();
            if t.finish != plain || n.z.abs() >= 0.5 || Vec2::new(n.x, n.y).dot(across).abs() <= 0.7 {
                continue;
            }
            let on = (t.p[0].xy() - middle).dot(across);
            if let Some((way, f)) = faces.iter().find(|(way, _)| way.dot(across) * on >= 0.0) {
                // Just off the face, in the room it looks into.
                let off = (t.p[0] + t.p[1] + t.p[2]).xy() / 3.0 + *way * (50.0 / self.mm_per_unit);
                t.finish = rooms.iter().find(|r| point_in_polygon(&r.1, off)).map_or(*f, |r| r.2);
            }
        }
    }

    /// The floor within a storey's walls where no room gives one: under the rooms' own. It is no object: it has no handle.
    fn ground(&mut self, floor: f64, looks: &Looks) {
        let z = floor - 10.0 / self.mm_per_unit;
        for c in looks.grid(floor).map(Grid::inside).unwrap_or_default() {
            let c = c.map(|p| p.to3(z));
            for p in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                self.floors.push(Tri { p, rgb: LIGHT_GREY, handle: Handle::default(), part: Handle::default(), finish: looks.usual(looks.underfoot(floor)), open: [0, 0] });
            }
        }
    }

    /// A room's floor, a little under the floor line, so that a slab there shows instead.
    fn room(&mut self, d: &Drawing, e: &Entity, r: &cadcraft_doc::SpaceParams, looks: &Looks) {
        let EntityKind::Insert(i) = &e.kind else { return };
        let place = wall_place(i);
        // A finish chosen for this room is laid over a floor slab; else the slab shows.
        let chosen = finish::chosen_of(&e.common.xdata, &[Place::Floor, Place::ExteriorFloor, Place::FlatRoof]);
        let lift = if chosen.is_some() { 2.0 } else { -5.0 };
        let z = floor_of(d, e) + lift / self.mm_per_unit;
        let finish = chosen.unwrap_or_else(|| looks.usual(looks.underfoot(floor_of(d, e))));
        let outline: Vec<Vec2> = r.outline.iter().map(|p| place.to_world(*p)).collect();
        for t in triangulate_evenodd(&[outline]).as_chunks::<3>().0 {
            self.floors.push(Tri { p: t.map(|p| p.to3(z)), rgb: LIGHT_GREY, handle: e.handle, part: Handle::default(), finish, open: [0, 0] });
        }
    }

    /// A roof, a photovoltaic field or a lift.
    fn whole(&mut self, d: &Drawing, e: &Entity, world: &dyn Fn(Vec2) -> Vec2, k: Ink, mm: f64, looks: &Looks) -> bool {
        if let Some(p) = pv_array_of(e) {
            let from = (self.tris.len(), self.segs.len());
            self.solar(&p, world, mm, (k, e.handle));
            let at = p.modules().first().map(|m| world(m.corners[0]));
            let up = Vec3::Z * at.map_or(0.0, |at| panel_lift(d, at, floor_of(d, e), looks) / mm);
            self.tris.iter_mut().skip(from.0).for_each(|t| t.p = t.p.map(|q| q + up));
            self.segs.iter_mut().skip(from.1).for_each(|s| (s.a, s.b) = (s.a + up, s.b + up));
        } else if let Some(r) = roof_of(e) {
            self.roof(&r, world, k, e, (looks, frame_under(d, &r, world, floor_of(d, e)), floor_of(d, e)));
        } else if let Some(p) = elevator_of(e) {
            self.elevator(d, e, &p, world, k);
        } else {
            return false;
        }
        true
    }

    /// A roof: each of its planes over the part of the eaves' outline where it is the lowest
    /// (`height_terms`), so the ridge and the hips fall where the planes meet.
    fn roof(&mut self, r: &cadcraft_doc::RoofParams, world: &dyn Fn(Vec2) -> Vec2, k: Ink, e: &Entity, (looks, frame, floor): (&Looks, Option<FrameParams>, f64)) {
        let h = e.handle;
        // Lying on a frame, the covering has a thickness above its planes, which are the top of the timber.
        let thick = if frame.is_some() { r.units.to_units(COVER_MM) } else { 0.0 };
        let place = if steepest(r) > 6.0 { Place::Roof } else { Place::FlatRoof };
        self.brush = finish::chosen_of(&e.common.xdata, &[Place::Roof, Place::FlatRoof]).unwrap_or(looks.usual(place));
        let sheet = crate::tiles::SHEETS.iter().find(|(name, _)| finish::of(name) == self.brush).map(|(_, s)| s);
        let core = sheet.map_or(0.0, |s| s.core);
        let thick = thick + r.units.to_units(core);
        let terms = r.height_terms();
        let eaves = r.eaves_outline();
        let z = |(g, c): (Vec2, f64), p: Vec2| r.units.to_units(g.dot(p) + c);
        let (rgb, edge) = (k.face(), Ink { rgb: darker(k.face()), aci7: false });
        // Clay tiles and steel sheets have their shape; the other coverings are flat. A sheet takes the colour given to the roof.
        let own = e.common.color != cadcraft_color::Color::ByLayer;
        let covering = match sheet {
            Some(_) if own => 0,
            Some(_) => finish::of("lacquer"),
            None => self.brush,
        };
        let tones = [("clayTiles", ["tileA", "tileB", "tileC"]), ("clayTilesBrown", ["tileD", "tileE", "tileF"])]
            .into_iter()
            .find(|(name, _)| finish::of(name) == covering)
            .map(|(_, t)| t.map(finish::of));
        let mm = 1.0 / r.units.mm_per_unit;
        for (i, &ti) in terms.iter().enumerate() {
            self.brush = covering;
            let mut area = eaves.clone();
            for (j, &tj) in terms.iter().enumerate() {
                if j != i {
                    // Keep where plane i is not above plane j: (gi − gj)·p + ci − cj ≤ 0.
                    area = clip(&area, ti.0 - tj.0, ti.1 - tj.1);
                }
            }
            if area.len() < 3 {
                continue;
            }
            let lift = |p: Vec2| {
                let q = world(p);
                Vec3::new(q.x, q.y, z(ti, p) + thick)
            };
            let slope = crate::tiles::Slope { area: &area, g: ti.0 * r.units.mm_per_unit, mm };
            let shaped = crate::quality::level() > crate::quality::LOW && match sheet {
                Some(sheet) => self.sheeted(&slope, &lift, sheet, (rgb, h)),
                None => tones.is_some_and(|tones| self.tiled(&slope, &lift, tones, (rgb, h))),
            };
            if !shaped {
                for t in triangulate_evenodd(&[area.clone()]).as_chunks::<3>().0 {
                    self.tri([lift(t[0]), lift(t[1]), lift(t[2])], rgb, h);
                }
            }
            // Where this plane meets a later one: a hip or the ridge.
            if let Some(cap) = tones.map(|t| t[0]).or(sheet.map(|_| covering)) {
                for (p, q) in area.iter().zip(area.iter().cycle().skip(1)) {
                    let level = |t: (Vec2, f64), p: Vec2| (z(t, p) - z(ti, p)).abs() < mm;
                    if terms.iter().skip(i + 1).any(|&t| level(t, *p) && level(t, *q)) {
                        self.ridge_tiles((lift(*p), lift(*q)), mm, cap, (rgb, h));
                    }
                }
            }
            self.brush = covering;
            for j in 0..area.len() {
                let (a, b) = (lift(area[j]), lift(area[(j + 1) % area.len()]));
                self.seg(a, b, edge, h);
                if thick > 0.0 {
                    let under = Vec3::new(0.0, 0.0, thick);
                    // The edge of a panel shows its core.
                    if core > 0.0 {
                        self.brush = finish::of("foam");
                    }
                    self.quad([a, b, b - under, a - under], rgb, h);
                    self.brush = covering;
                }
            }
        }
        self.brush = looks.on(e, Place::ExteriorWall);
        // The gables: over each side of the walls' outline, from the eaves up to the roof, broken
        // where the plane above it changes.
        let top = |p: Vec2| terms.iter().map(|&t| z(t, p)).fold(f64::INFINITY, f64::min) + thick;
        // On a frame the planes start over the walls, at the top of its timber: the walls go on up to them.
        let eave = r.units.to_units(frame.as_ref().map_or(r.elevation_mm, |f| f.elevation_mm.min(r.elevation_mm)));
        // The two sides of the point of a wing lie on the next roof: no wall there.
        let square = frame.as_ref().filter(|f| f.valley != cadcraft_doc::FrameValley::None).map(|_| Vec2::from_angle(r.angle_deg.to_radians()));
        // On a frame they stand on the outer face of the walls, which the roof's outline may follow by their axis.
        let ring = match &frame {
            Some(_) => {
                let mut flush = cadcraft_doc::RoofParams { overhang_mm: looks.face_out(r, world, floor), ..r.clone() };
                // No side keeps its own overhang there.
                flush.own_sides.iter_mut().for_each(|side| side.overhang_mm = None);
                flush.eaves_outline()
            }
            None => r.outline.clone(),
        };
        let n = ring.len();
        for j in 0..n {
            let (a, b) = (ring[j], ring[(j + 1) % n]);
            if square.is_some_and(|ridge| {
                let d = (b - a).normalized();
                d.dot(ridge).abs() > 0.01 && d.cross(ridge).abs() > 0.01
            }) {
                continue;
            }
            let mut at = vec![0.0, 1.0];
            for (i, &ti) in terms.iter().enumerate() {
                for &tj in &terms[i + 1..] {
                    let (g, c) = (ti.0 - tj.0, ti.1 - tj.1);
                    let (fa, fb) = (g.dot(a) + c, g.dot(b) + c);
                    if fa * fb < 0.0 {
                        at.push(fa / (fa - fb));
                    }
                }
            }
            at.sort_by(f64::total_cmp);
            let ring: Vec<(Vec2, f64)> = at.iter().map(|&t| a + (b - a) * t).map(|p| (p, top(p))).collect();
            if ring.iter().all(|(_, zt)| *zt <= eave + 1e-9) {
                continue;
            }
            let base = |p: Vec2| {
                let q = world(p);
                Vec3::new(q.x, q.y, eave)
            };
            let high = |(p, zt): (Vec2, f64)| {
                let q = world(p);
                Vec3::new(q.x, q.y, zt.max(eave))
            };
            for w in ring.windows(2) {
                self.quad([base(w[0].0), base(w[1].0), high(w[1]), high(w[0])], rgb, h);
            }
        }
        self.roof_edges(r, world, thick, h);
    }

    /// A column or a beam of concrete, wood or steel, with the plates and gussets of a steel one.
    fn structure(&mut self, e: &Entity, st: &cadcraft_doc::StructParams, world: &dyn Fn(Vec2) -> Vec2, (k, h): (Ink, Handle), mm: f64) -> bool {
            let Some(sec) = st.profile() else { return false };
        let from = (self.tris.len(), self.segs.len());
            self.brush = of("concrete");
            let su = |v: f64| st.units.to_units(v);
            let column = st.kind == StructKind::Column;
            if let Some(steel) = sec.steel {
                // In its own colour when it has one, else in its rust paint.
                self.brush = if e.common.color == cadcraft_color::Color::ByLayer { of("primer") } else { 0 };
                if column {
                    let ring: Vec<Vec2> =
                        cadcraft_doc::StructParams::section_outline_mm(steel).iter().map(|&(x, y)| world(Vec2::new(su(x), su(y)))).collect();
                    self.prism(&ring, &[], su(st.elevation_mm), su(st.elevation_mm + st.height_mm), k, h);
                } else {
                    let ends = (world(Vec2::new(su(st.trim_start_mm), 0.0)), world(Vec2::new(st.length - su(st.trim_end_mm), 0.0)));
                    self.steel_beam(st, ends, su(st.elevation_mm + steel.h_mm / 2.0), mm, (k, h));
                }
            } else {
            let local: Vec<Vec2> = if column {
                column_foot(su(sec.b_mm), su(sec.h_mm), sec.concrete.is_some_and(|c| c.round))
            } else {
                let (x0, x1, half) = (su(st.trim_start_mm), st.length - su(st.trim_end_mm), su(sec.b_mm) / 2.0);
                vec![Vec2::new(x0, -half), Vec2::new(x1, -half), Vec2::new(x1, half), Vec2::new(x0, half)]
            };
            let ring: Vec<Vec2> = local.iter().map(|p| world(*p)).collect();
            let tall = if column { st.height_mm } else { sec.h_mm };
            self.prism(&ring, &[], su(st.elevation_mm), su(st.elevation_mm + tall), k, h);
        }
        // ponytail: a sloping beam is the flat one sheared, so its height upright is that of its section.
        if st.kind == StructKind::Beam && st.rise_mm != 0.0 {
            let (a, b) = (world(Vec2::ZERO), world(Vec2::new(st.length, 0.0)));
            let along = (b - a) * (1.0 / a.dist(b).max(1e-9).powi(2));
            let rise = su(st.rise_mm);
            let lift = |p: &mut Vec3| p.z += (Vec2::new(p.x, p.y) - a).dot(along) * rise;
            self.tris.iter_mut().skip(from.0).flat_map(|t| &mut t.p).for_each(lift);
            self.segs.iter_mut().skip(from.1).flat_map(|s| [&mut s.a, &mut s.b]).for_each(lift);
        }
        self.metalwork(&st.fittings(), st.units, world, (k, h));
        true
    }

    /// A false ceiling: its tiles; a soffit under a porch or a balcony: boards of its colour.
    fn ceiling(&mut self, c: cadcraft_doc::CeilingParams, world: &dyn Fn(Vec2) -> Vec2, (k, h): (Ink, Handle)) {
        let u = |mm: f64| c.units.to_units(mm);
        let outline: Vec<Vec2> = c.outline.iter().map(|p| world(*p)).collect();
        let (z0, z1) = (u(c.elevation_mm), u(c.elevation_mm + CEILING_MM));
        if c.build.is_some() {
            self.built_ceiling(&c, &outline, world, k, h);
            return;
        }
        let Some(lining) = &c.lining else {
            self.brush = finish::ceiling(c.tile_x_mm, c.tile_y_mm);
            self.prism(&outline, &[], z0, z1, k, h);
            return;
        };
        let rgb = u32::from_str_radix(lining.colour.trim_start_matches('#'), 16).map_or(k.rgb, |n| Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        self.brush = 0;
        self.prism(&outline, &[], z0, z1, Ink { rgb, aci7: false }, h);
        if lining.kind.boards() {
            self.soffit_boards(&outline, (z0, c.angle_deg, u(c.tile_y_mm)), rgb, h);
        }
    }

    /// A vertical prism: `outline` (with `holes`) from `z0` up to `z1`, with its edges drawn.
    pub(crate) fn prism(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], z0: f64, z1: f64, k: Ink, h: Handle) {
        self.prism_cut(outline, holes, (z0, z1), k, h, &|_| false);
    }

    /// [`Scene::prism`] without the vertical edges at the points `seam` names (where a wall's
    /// bands meet).
    fn prism_cut(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], (z0, z1): (f64, f64), k: Ink, h: Handle, seam: &dyn Fn(Vec2) -> bool) {
        if outline.len() < 3 || !z0.is_finite() || !z1.is_finite() || z1 <= z0 {
            return;
        }
        let rgb = k.face();
        let mut loops = vec![outline.to_vec()];
        loops.extend(holes.iter().filter(|r| r.len() >= 3).cloned());
        let caps = triangulate_evenodd(&loops);
        for t in caps.as_chunks::<3>().0 {
            let at = |p: Vec2, z: f64| Vec3::new(p.x, p.y, z);
            self.tri([at(t[0], z0), at(t[1], z0), at(t[2], z0)], rgb, h);
            self.tri([at(t[0], z1), at(t[1], z1), at(t[2], z1)], rgb, h);
        }
        let edge = Ink { rgb: darker(rgb), aci7: false };
        for r in &loops {
            let n = r.len();
            for j in 0..n {
                let (p, q) = (r[j], r[(j + 1) % n]);
                let (p0, q0, q1, p1) = (Vec3::new(p.x, p.y, z0), Vec3::new(q.x, q.y, z0), Vec3::new(q.x, q.y, z1), Vec3::new(p.x, p.y, z1));
                self.quad([p0, q0, q1, p1], rgb, h);
                self.seg(p0, q0, edge, h);
                self.seg(p1, q1, edge, h);
                if !seam(p) {
                    self.seg(p0, p1, edge, h);
                }
            }
        }
    }

    /// A duct or pipe from `a` to `b`, its section centred at height `z`: round (`size.0` across)
    /// or `size.0` wide and `size.1` high.
    fn run(&mut self, (a, b): (Vec2, Vec2), z: f64, size: (f64, f64), round: bool, rgb: Rgb, h: Handle) {
        let len = a.dist(b);
        if !(len > 1e-9 && size.0 > 0.0 && size.1 > 0.0) {
            return;
        }
        let d = (b - a) / len;
        let side = Vec3::new(-d.y, d.x, 0.0);
        let up = Vec3::new(0.0, 0.0, 1.0);
        let ring: Vec<(f64, f64)> = if round {
            (0..ROUND_SIDES)
                .map(|j| (std::f64::consts::TAU * j as f64 / ROUND_SIDES as f64).sin_cos())
                .map(|(s, c)| (c * size.0 / 2.0, s * size.0 / 2.0))
                .collect()
        } else {
            let (hw, hh) = (size.0 / 2.0, size.1 / 2.0);
            vec![(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
        };
        let (a3, b3) = (Vec3::new(a.x, a.y, z), Vec3::new(b.x, b.y, z));
        let at = |c: Vec3, (x, y): (f64, f64)| c + side * x + up * y;
        self.centres.extend([a3, b3]);
        let n = ring.len();
        for j in 0..n {
            let (p, q) = (ring[j], ring[(j + 1) % n]);
            self.quad([at(a3, p), at(a3, q), at(b3, q), at(b3, p)], rgb, h);
        }
        // The ends, as fans (the section is convex).
        for j in 1..n.saturating_sub(1) {
            self.tri([at(a3, ring[0]), at(a3, ring[j]), at(a3, ring[j + 1])], rgb, h);
            self.tri([at(b3, ring[0]), at(b3, ring[j]), at(b3, ring[j + 1])], rgb, h);
        }
    }

    /// Vertical faces of a 2D polyline `thickness` high (none at zero), and its copy on top.
    fn thick(&mut self, pts: &[Vec3], thickness: f64, k: Ink, h: Handle) {
        if thickness == 0.0 || !thickness.is_finite() {
            return;
        }
        let up = Vec3::new(0.0, 0.0, thickness);
        for w in pts.windows(2) {
            self.quad([w[0], w[1], w[1] + up, w[0] + up], k.face(), h);
            self.seg(w[0] + up, w[1] + up, k, h);
        }
    }

    /// Everything else as the plan draws it, at its object's elevation; without the outline of the rooms of `walled`, the first thing their block draws.
    fn plan(&mut self, d: &Drawing, dl: &DisplayList, ink: &HashMap<Handle, Ink>, solid: &HashSet<Handle>, walled: &HashSet<Handle>) {
        let mut last: Option<(Handle, f64, f64)> = None;
        for p in &dl.prims {
            if solid.contains(&p.handle) {
                continue;
            }
            let (z, thickness) = match last {
                Some((h, z, t)) if h == p.handle => (z, t),
                _ => {
                    let zt = d.model.get(p.handle).map_or((0.0, 0.0), |e| (elevation(e) + floor_of(d, e), e.common.thickness));
                    last = Some((p.handle, zt.0, zt.1));
                    if walled.contains(&p.handle) && matches!(p.kind, Kind::Polyline) {
                        continue;
                    }
                    zt
                }
            };
            let k = ink.get(&p.handle).copied().unwrap_or(Ink { rgb: p.color, aci7: p.aci7 });
            self.prim(dl, p, k, thickness, &|q| q.to3(z));
        }
    }

    /// A primitive of a display list, its points put in space by `at`.
    fn prim(&mut self, dl: &DisplayList, p: &cadcraft_render::DPrim, k: Ink, thickness: f64, at: &dyn Fn(Vec2) -> Vec3) {
        let (s, n) = (p.start as usize, p.len as usize);
        match p.kind {
            Kind::Polyline => {
                let Some(v) = dl.verts.get(s..s + n) else { return };
                let pts: Vec<Vec3> = v.iter().map(|q| at(*q)).collect();
                for w in pts.windows(2) {
                    self.seg(w[0], w[1], k, p.handle);
                }
                self.thick(&pts, thickness, k, p.handle);
            }
            Kind::Tris => {
                let Some(v) = dl.tris.get(s..s + n) else { return };
                for t in v.as_chunks::<3>().0 {
                    self.tri([at(t[0]), at(t[1]), at(t[2])], k.face(), p.handle);
                }
            }
            Kind::Mask | Kind::Point | Kind::Infinite { .. } | Kind::Image { .. } => {}
        }
    }

    /// An object in a tilted plane (a dimension or a text on a facade, a circle on a wall), drawn
    /// in that plane; false for any other. The plan's own rules (`cadcraft_render`'s `ocs`): its
    /// 3D points are world points, a polyline's and a hatch's are in the plane's frame.
    fn in_own_plane(&mut self, d: &Drawing, e: &Entity, k: Ink, opts: &Options) -> bool {
        if !tilted(e) {
            return false;
        }
        let m = Mat4::ocs(e.common.extrusion);
        let axis = |x: f64, y: f64, z: f64| m.apply(Vec3::new(x, y, z));
        let (ax, ay, n) = (axis(1.0, 0.0, 0.0), axis(0.0, 1.0, 0.0), axis(0.0, 0.0, 1.0));
        let own = |p: &mut Vec3| *p = Vec3::new(p.dot(ax), p.dot(ay), p.dot(n));
        let mut kind = e.kind.clone();
        let z = match &mut kind {
            EntityKind::Circle(c) => {
                own(&mut c.center);
                c.center.z
            }
            EntityKind::Arc(a) => {
                own(&mut a.center);
                a.center.z
            }
            EntityKind::LwPolyline(p) => p.elevation,
            EntityKind::Hatch(h) => h.elevation,
            EntityKind::Text(t) => {
                own(&mut t.insert);
                t.align_pt.iter_mut().for_each(own);
                t.insert.z
            }
            EntityKind::MText(t) => {
                own(&mut t.insert);
                t.insert.z
            }
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                s.corners.iter_mut().for_each(own);
                s.corners[0].z
            }
            EntityKind::Dimension(dm) => {
                [&mut dm.defpt, &mut dm.text_mid, &mut dm.p13, &mut dm.p14, &mut dm.p15, &mut dm.p16].into_iter().for_each(own);
                // Drawn from its points: its block, if a file gave one, is not in this frame.
                dm.block = None;
                dm.insertion_point = Vec3::ZERO;
                dm.defpt.z
            }
            _ => return false,
        };
        let mut flat = Entity { handle: e.handle, common: e.common.clone(), kind };
        flat.common.extrusion = Vec3::Z;
        let dl = cadcraft_render::build_entities(d, [&flat], opts);
        for p in &dl.prims {
            self.prim(&dl, p, k, 0.0, &|q| m.apply(q.to3(z)));
        }
        true
    }
}

/// `e` as the plan draws it, whatever its height: its strokes and fills, and its own colour (and whether that is colour 7).
pub fn strokes(d: &Drawing, e: &Entity) -> (Scene, (Rgb, bool)) {
    let b = cadcraft_doc::extent_bounds(d, e);
    let size = if b.is_empty() { 1.0 } else { b.min.dist(b.max).max(1e-9) };
    let opts = Options { tolerance: size * 1e-3, min_dash: size * 1e-3, ..Options::default() };
    let dl = cadcraft_render::build_entities(d, [e], &opts);
    let mut s = Scene { truncated: dl.truncated, ..Scene::default() };
    for p in &dl.prims {
        s.prim(&dl, p, Ink { rgb: p.color, aci7: p.aci7 }, 0.0, &|q| q.to3(0.0));
    }
    let k = own_ink(d, e);
    (s, (k.rgb, k.aci7))
}

/// How far the edge of a floor stands back, mm: it is often drawn to the outer face of the walls, and the wall of the storey below, which goes up past
/// it, would be in the same plane.
const RECESS_MM: f64 = 5.0;

/// `ring` with its edges moved in by `by`.
fn recessed(ring: &[Vec2], by: f64) -> Vec<Vec2> {
    let n = ring.len();
    let area: f64 = (0..n).map(|i| ring[i].cross(ring[(i + 1) % n])).sum();
    let inward = |a: Vec2, b: Vec2| (b - a).normalized().perp() * area.signum();
    let corner = |i: usize| {
        let (at, before, after) = (ring[i], inward(ring[(i + n - 1) % n], ring[i]), inward(ring[i], ring[(i + 1) % n]));
        // Where the two edges moved in meet; a sharp corner moves by a few times `by` at the most.
        at + (before + after) * (by / (1.0 + before.dot(after)).max(0.3))
    };
    (0..n).map(corner).collect()
}

/// Whether an object lies in a plane that is not level: its points are world points, whatever its
/// level.
pub fn tilted(e: &Entity) -> bool {
    let n = e.common.extrusion;
    n.is_finite() && n.len() > 1e-12 && n.x.hypot(n.y) > 1e-3 * n.len()
}

/// The height of the floor an object's own heights are counted from, drawing units: its level's
/// ([`Drawing::level_elevation_mm`]); 0 for one in a tilted plane.
pub fn floor_of(d: &Drawing, e: &Entity) -> f64 {
    if tilted(e) { 0.0 } else { d.level_elevation_mm(e) / HvacUnits::of(d).mm_per_unit.max(1e-12) }
}

/// Where a 2D object stands: its elevation, or the Z of its base point.
fn elevation(e: &Entity) -> f64 {
    match &e.kind {
        EntityKind::Circle(c) => c.center.z,
        EntityKind::Arc(a) => a.center.z,
        EntityKind::LwPolyline(p) => p.elevation,
        EntityKind::Insert(i) => i.insert.z,
        EntityKind::Point(p) => p.p.z,
        EntityKind::Ellipse(l) => l.center.z,
        EntityKind::Text(t) => t.insert.z,
        EntityKind::MText(t) => t.insert.z,
        EntityKind::Hatch(h) => h.elevation,
        EntityKind::Dimension(d) => d.defpt.z,
        _ => 0.0,
    }
}

fn own_ink(d: &Drawing, e: &Entity) -> Ink {
    let layer = d.layer(&e.common.layer).map_or(cadcraft_color::Color::Index(7), |l| l.color);
    let aci7 = matches!(e.common.color, cadcraft_color::Color::Index(7) | cadcraft_color::Color::ByBlock)
        || (e.common.color == cadcraft_color::Color::ByLayer && matches!(layer, cadcraft_color::Color::Index(7)));
    Ink { rgb: e.common.color.resolve(layer, cadcraft_color::Color::Index(7)), aci7 }
}

/// The colour of the ducts of an air, else of its arrows.
fn air_ink(d: &Drawing, air: cadcraft_doc::AirDirection) -> Option<Ink> {
    use cadcraft_doc::AirDirection as A;
    let (duct, arrows) = match air {
        A::Supply => ("M-HVAC-DUCT-SUP", "M-HVAC-SUPPLY"),
        A::Extract => ("M-HVAC-DUCT-EXTR", "M-HVAC-EXTRACT"),
        A::Fresh => ("M-HVAC-DUCT-FRESH", "M-HVAC-FRESH"),
        A::Exhaust => ("M-HVAC-DUCT-EXH", "M-HVAC-EXHAUST"),
    };
    let layer = d.layer(duct).or_else(|| d.layer(arrows))?.color;
    Some(Ink { rgb: layer.resolve(layer, cadcraft_color::Color::Index(7)), aci7: matches!(layer, cadcraft_color::Color::Index(7)) })
}

/// Whether the opening `h` is in a wall of cold room panels.
fn in_panels(d: &Drawing, h: Handle) -> bool {
    let wall = d.opening_host(h).and_then(|(_, hit)| d.entity(hit.wall)).and_then(|wall| wall_of(wall));
    wall.is_some_and(|w| ColdPanel::of(&w.style).is_some())
}

pub(crate) fn darker(c: Rgb) -> Rgb {
    Rgb(c.0 / 2, c.1 / 2, c.2 / 2)
}

/// The part of `poly` where `g · p + c ≤ 0` (one pass of Sutherland–Hodgman).
pub(crate) fn clip(poly: &[Vec2], g: Vec2, c: f64) -> Vec<Vec2> {
    let f = |p: Vec2| g.dot(p) + c;
    let mut out = Vec::with_capacity(poly.len() + 2);
    for (j, &a) in poly.iter().enumerate() {
        let b = poly[(j + 1) % poly.len()];
        let (fa, fb) = (f(a), f(b));
        if fa <= 0.0 {
            out.push(a);
        }
        if (fa < 0.0 && fb > 0.0) || (fa > 0.0 && fb < 0.0) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    out
}

/// The openings the wall keeps (`joints.openings`), each with its sill and head (drawing
/// units) read from the door or window found at its middle: (segment, from, to, sill, head).
/// One of another level than the wall's cuts the wall above or below it, not this one.
pub(crate) fn openings_of(d: &Drawing, wall: Handle, w: &cadcraft_doc::WallParams, path: &[Vec2]) -> Vec<(usize, f64, f64, f64, f64)> {
    let floor = d.entity(wall).map_or(0.0, |e| d.level_elevation_mm(e));
    let reach = w.thickness().max(1e-9);
    let n = path.len().max(1);
    let found: Vec<(Vec2, f64, f64, bool)> = d
        .model
        .iter()
        .filter_map(|o| match (&o.kind, opening_of(o)) {
            (EntityKind::Insert(oi), Some(op)) => {
                let here = (d.level_elevation_mm(o) - floor).abs() < 1.0;
                Some((Vec2::new(oi.insert.x, oi.insert.y), op.units.to_units(op.sill_mm), op.units.to_units(op.sill_mm + op.height_mm), here))
            }
            _ => None,
        })
        .collect();
    w.joints
        .openings
        .iter()
        .filter_map(|c| {
            let (a, b) = (*path.get(c.segment)?, *path.get((c.segment + 1) % n)?);
            let len = a.dist(b);
            let mid = a + (b - a) * (((c.from + c.to) / 2.0) / len.max(1e-12));
            // A cut with no door or window found at it is a bay: open full height.
            let near = found.iter().filter(|f| f.0.dist(mid) <= reach + (c.to - c.from) / 2.0);
            // This level's own first, then the nearest.
            match near.min_by(|x, y| y.3.cmp(&x.3).then(x.0.dist(mid).total_cmp(&y.0.dist(mid)))) {
                None => Some((c.segment, c.from, c.to, 0.0, f64::INFINITY)),
                Some(f) => f.3.then_some((c.segment, c.from, c.to, f.1, f.2)),
            }
        })
        .collect()
}

/// How a wall's block stands in the drawing.
pub(crate) fn wall_place(i: &cadcraft_doc::Insert) -> cadcraft_doc::Placement {
    cadcraft_doc::Placement {
        insert: Vec2::new(i.insert.x, i.insert.y),
        rotation: i.rotation,
        scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
    }
}

/// A straight piece of a wall in the drawing: its segment of the centre line (from `a` along `dir`), and what it covers: the start
/// and end of one face, then the end and start of the other.
pub(crate) struct WallPiece {
    pub seg: usize,
    pub a: Vec2,
    pub dir: Vec2,
    pub len: f64,
    pub quad: [Vec2; 4],
}

/// The pieces of a wall between its two faces, mitred against one another, its free ends cut as the plan cuts them.
pub(crate) fn wall_pieces(w: &cadcraft_doc::WallParams, place: &cadcraft_doc::Placement) -> Vec<WallPiece> {
    let path: Vec<Vec2> = w.centreline().iter().map(|p| place.to_world(*p)).collect();
    let thick = w.thickness();
    let o0 = match w.justification {
        WallJustification::Left => 0.0,
        WallJustification::Center => thick / 2.0,
        WallJustification::Right => thick,
    };
    let o1 = o0 - thick;
    let side = if place.scale.x * place.scale.y < 0.0 { -1.0 } else { 1.0 };
    let n = path.len();
    let pieces = if w.closed { n } else { n.saturating_sub(1) };
    let mut out = Vec::new();
    for seg in 0..pieces {
        let (Some(&a), Some(&b)) = (path.get(seg), path.get((seg + 1) % n)) else { continue };
        let len = a.dist(b);
        if len <= 1e-9 {
            continue;
        }
        let dir = (b - a) / len;
        let (mut s0, mut e0) = face_ends(&path, w.closed, seg, o0 * side);
        let (mut s1, mut e1) = face_ends(&path, w.closed, seg, o1 * side);
        // A free end stops where the plan stops it, on the walls it meets: each face on its own layer's cut.
        let cut = |p: Vec2, layer: Option<&cadcraft_doc::EndCut>, whole: &Option<cadcraft_doc::EndCut>| {
            let Some(c) = layer.or(whole.as_ref()) else { return p };
            let (q, e) = (place.to_world(c.point), place.to_world(c.point + c.dir) - place.to_world(c.point));
            let den = dir.cross(e);
            let t = (q - p).cross(e) / den;
            // Not along a cut that leaves far away.
            if den.abs() > 1e-9 && t.is_finite() && t.abs() <= len.max(8.0 * thick) { p + dir * t } else { p }
        };
        if !w.closed && seg == 0 {
            (s0, s1) = (cut(s0, w.joints.start_layers.first(), &w.joints.start), cut(s1, w.joints.start_layers.last(), &w.joints.start));
        }
        if !w.closed && seg + 1 == pieces {
            (e0, e1) = (cut(e0, w.joints.end_layers.first(), &w.joints.end), cut(e1, w.joints.end_layers.last(), &w.joints.end));
        }
        out.push(WallPiece { seg, a, dir, len, quad: [s0, e0, e1, s1] });
    }
    out
}

/// What a reference to block `b` shows, as a drawing of its own: the block's objects with the tables of `d`, in the block's units. `placed`: the
/// reference stands on a level, so its objects are counted from that floor and not from the levels of `d`.
pub fn block_drawing(d: &Drawing, b: &cadcraft_doc::Block, placed: bool) -> Drawing {
    let mut inner = d.clone();
    inner.model = b.entities.clone();
    inner.layouts = Default::default();
    inner.level_view = Default::default();
    if placed {
        inner.levels.clear();
    }
    if b.units != 0 {
        inner.header.set("INSUNITS", cadcraft_doc::HVal::Int(i64::from(b.units)));
    }
    inner
}

/// Where the line `o` to the left of piece `seg` of `path` starts and ends: where it meets the
/// same line of the piece before and after (a mitre), square at the ends of an open path, and
/// square too where the turn is so sharp that the mitre would reach far away.
fn face_ends(path: &[Vec2], closed: bool, seg: usize, o: f64) -> (Vec2, Vec2) {
    let n = path.len();
    let line = |k: usize| {
        let (a, b) = (path[k % n], path[(k + 1) % n]);
        let d = (b - a) / a.dist(b).max(1e-300);
        (a + Vec2::new(-d.y, d.x) * o, d)
    };
    let (p, d) = line(seg);
    let len = path[seg].dist(path[(seg + 1) % n]);
    let pieces = if closed { n } else { n - 1 };
    // Where the line through `q` along `e` crosses this one, as a distance along this one.
    let meet = |(q, e): (Vec2, Vec2)| {
        let den = d.x * e.y - d.y * e.x;
        (den.abs() > 1e-9)
            .then(|| ((q.x - p.x) * e.y - (q.y - p.y) * e.x) / den)
            .filter(|t| t.is_finite() && (*t - 0.0).abs() < len + 4.0 * o.abs() + 1.0)
    };
    let start = if closed || seg > 0 { meet(line((seg + pieces - 1) % pieces)).filter(|t| t.abs() <= 4.0 * o.abs().max(1e-9)) } else { None };
    let end = if closed || seg + 1 < pieces { meet(line((seg + 1) % pieces)).filter(|t| (t - len).abs() <= 4.0 * o.abs().max(1e-9)) } else { None };
    (p + d * start.unwrap_or(0.0), p + d * end.unwrap_or(len))
}
