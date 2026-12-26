//! What is fitted to a duct or a pipe and says no height: a valve or a damper has its axis on its run, a control device (`height_mm` 0) sits on the
//! duct, the pipe, the valve or the damper beside its symbol.

use std::collections::HashMap;

use cadcraft_doc::{
    AccessoryKind, AccessoryParams, ControlKind, DeviceKind, Drawing, DuctParams, DuctShape, Entity, EntityKind, Handle, PartKind, PartParams, PipeService,
    RiserSize, accessory_of, ahu_of, control_of, device_of, ducted_terminal_of, laid_ducts, part_of, pv_array_of,
};
use cadcraft_geom::{Vec2, Vec3};

use crate::scene::{DEFAULT_ALTITUDE_MM, TERMINAL_MM, floor_of, storey, wall_place};
use crate::shapes::{Axis, Kit, Of, part_axis};

/// How far from the side of a run a symbol can be and still belong to it, mm.
const REACH_MM: f64 = 300.0;

/// How far from a connection of an air unit the end of its duct can be, mm.
const PORT_REACH_MM: f64 = 100.0;

/// The width and the height of a duct, mm.
pub(crate) fn section(p: &DuctParams) -> (f64, f64) {
    if p.shape == DuctShape::Round { (p.diameter_mm, p.diameter_mm) } else { (p.width_mm, p.height_mm) }
}

/// How the end of a round duct comes down to the diffuser under it: an elbow, then straight down to its neck.
#[derive(Clone, Copy)]
pub(crate) struct Neck {
    /// The middle of the diffuser.
    pub at: Vec2,
    /// The radius of the elbow, on its axis, mm.
    pub radius_mm: f64,
    /// Where the duct ends, on the neck, and how wide the neck is, mm.
    pub low_mm: f64,
    pub wide_mm: f64,
}

/// The least radius of an elbow, in diameters: tighter, it would cross itself.
const TIGHTEST: f64 = 0.4;

/// How one end of a duct whose axis is at `axis` mm comes down to `at`; `None`: it has no room for an elbow there, or already has something else.
fn neck(d: &Drawing, (duct, at_end): (Handle, bool), axis: f64, mm: f64, (at, low_mm, wide_mm): (Vec2, f64, f64)) -> Option<Neck> {
    let (p, a, b) = d.duct_ends(duct)?;
    let long = a.dist(b) * mm;
    let trim = if at_end { p.trim_end_mm } else { p.trim_start_mm };
    let taken = trim > 0.0
        || p.cut_deg[usize::from(at_end)] != 0.0
        || p.elbow.is_some_and(|e| e.at_end == at_end)
        || p.reducer.is_some_and(|r| r.at_end == at_end)
        || p.steps.iter().any(|s| (s.at_mm > long / 2.0) == at_end);
    let (x0, x1) = p.straight_range();
    let radius_mm = (axis - low_mm).min(p.diameter_mm).min((x1 - x0) * mm * 0.45);
    (p.shape == DuctShape::Round && !taken && radius_mm >= TIGHTEST * p.diameter_mm).then_some(Neck { at, radius_mm, low_mm, wide_mm })
}

/// The ends of a duct that come down to a diffuser: its start, its end.
pub(crate) type Necks = [Option<Neck>; 2];
/// How high the axis of the duct over a diffuser is, mm, and its width.
type Stems = HashMap<Handle, (f64, f64)>;

/// The ducts that end over a diffuser. A round one bends down to it; for another, the diffuser gives the length that goes up to it.
fn stems(d: &Drawing, mm: f64, runs: &[(Handle, Carrier)]) -> (Stems, HashMap<Handle, Necks>) {
    let (mut stems, mut necks) = (Stems::new(), HashMap::<Handle, Necks>::new());
    for e in d.model.iter() {
        let (Some(t), EntityKind::Insert(i)) = (ducted_terminal_of(e), &e.kind) else { continue };
        let (c, floor, across) = (i.insert.xy(), storey(floor_of(d, e)), t.model.width_mm.min(t.model.depth_mm));
        let ends = runs.iter().filter(|(_, r)| r.air && r.floor == floor).flat_map(|(h, r)| {
            [(r.ends.0, r.tops.0, false), (r.ends.1, r.tops.1, true)].map(|(p, top, at_end)| (p.dist(c) * mm, top - r.tall_mm / 2.0, (*h, at_end), r))
        });
        let near = ends.filter(|n| n.0 <= across / 2.0).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, axis, end, r)) = near else { continue };
        // On its neck, not at its very top.
        let low = t.bottom_mm.unwrap_or(DEFAULT_ALTITUDE_MM) + TERMINAL_MM * 0.8;
        match neck(d, end, axis, mm, (c, low, t.model.neck_mm.min(across * 0.9))) {
            Some(n) => necks.entry(end.0).or_default()[usize::from(end.1)] = Some(n),
            None => {
                stems.insert(e.handle, (axis, 2.0 * r.half_mm));
            }
        }
    }
    (stems, necks)
}

/// The duct on a connection of an air unit: the height of its axis, mm, and its section.
pub(crate) type OnPort = Option<(f64, RiserSize)>;

/// The duct each connection of the air units has, in the order of [`cadcraft_doc::AhuParams::port_tips`].
fn on_ports(d: &Drawing, mm: f64, laid: &HashMap<Handle, f64>) -> HashMap<Handle, Vec<OnPort>> {
    let units: Vec<(&Entity, _)> = d.model.iter().filter_map(|e| Some((&**e, ahu_of(e)?))).collect();
    if units.is_empty() {
        return HashMap::new();
    }
    let mut ends = Vec::new();
    for e in d.model.iter() {
        let Some((p, a, b)) = d.duct_ends(e.handle) else { continue };
        let ((w, t), low) = (section(&p), p.altitude_mm().or(laid.get(&e.handle).copied()).unwrap_or(DEFAULT_ALTITUDE_MM));
        let size = match p.shape {
            DuctShape::Round => RiserSize::Round { diameter_mm: w },
            DuctShape::Rectangular => RiserSize::Rectangular { width_mm: w, height_mm: t },
        };
        let floor = storey(floor_of(d, e));
        ends.extend([(a, low), (b, p.end_level_mm.unwrap_or(low))].map(|(at, low)| (floor, at, p.air, (low + t / 2.0, size))));
    }
    let ports = |(e, u): (&Entity, cadcraft_doc::AhuParams)| {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let (floor, place, roles) = (storey(floor_of(d, e)), wall_place(i), u.roles());
        // Two connections one over the other are told apart by their air.
        let duct = |(k, (tip, _)): (usize, (Vec2, Vec2))| {
            let at = place.to_world(tip);
            let near = ends.iter().filter(|n| n.0 == floor && roles.get(k) == Some(&n.2)).map(|n| (n.1.dist(at) * mm, n.3));
            near.filter(|n| n.0 <= PORT_REACH_MM).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
        };
        Some((e.handle, u.port_tips().into_iter().enumerate().map(duct).collect()))
    };
    units.into_iter().filter_map(ports).collect()
}

/// Where a device sits: on the axis of its run, the way the run goes, and the height of the run's top, mm.
#[derive(Clone, Copy)]
pub(crate) struct Mount {
    pub at: Vec2,
    pub along: Vec2,
    pub top_mm: f64,
}

/// Something a device can sit on: its axis, half its width, its thickness, and its top at both ends, mm.
struct Carrier {
    floor: i64,
    air: bool,
    ends: (Vec2, Vec2),
    half_mm: f64,
    tall_mm: f64,
    /// A rectangular duct.
    flat: bool,
    tops: (f64, f64),
}

/// Whether a kind goes on air (`Some(true)`), on water (`Some(false)`), or on either; `Err` when it goes on no run.
fn medium(k: ControlKind) -> Result<Option<bool>, ()> {
    use ControlKind as C;
    match k {
        C::DuctTemperature | C::DamperActuator => Ok(Some(true)),
        C::WaterTemperature | C::ValveActuator | C::EnergyMeter => Ok(Some(false)),
        C::DifferentialPressure | C::Flow | C::RoomTemperature | C::Humidity | C::Co2 | C::Voc => Ok(None),
        _ => Err(()),
    }
}

/// A duct or a pipe.
fn run(d: &Drawing, e: &Entity, rises: &HashMap<Handle, (f64, f64)>, laid: &HashMap<Handle, f64>) -> Option<Carrier> {
    let floor = storey(floor_of(d, e));
    if let Some((p, a, b)) = d.duct_ends(e.handle) {
        let (w, t) = section(&p);
        let low = p.altitude_mm().or(laid.get(&e.handle).copied()).unwrap_or(DEFAULT_ALTITUDE_MM);
        let tops = (low + t, p.end_level_mm.unwrap_or(low) + t);
        return Some(Carrier { floor, air: true, ends: (a, b), half_mm: w / 2.0, tall_mm: t, flat: p.shape == DuctShape::Rectangular, tops });
    }
    let (p, a, b) = d.pipe_ends(e.handle)?;
    let tube = match p.service {
        PipeService::RefrigerantPair | PipeService::RefrigerantTriple => p.dn_mm.max(p.gas_dn_mm).max(p.gas2_dn_mm),
        _ => p.outer_diameter_mm(),
    };
    let tall = tube + 2.0 * p.insulation_mm;
    let (top, rise) = (p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM) + tall, rises.get(&e.handle).copied().unwrap_or_default());
    Some(Carrier {
        floor,
        air: false,
        ends: (a, b),
        half_mm: p.plan_width_mm() / 2.0,
        tall_mm: tall,
        flat: false,
        tops: (top + rise.0, top + rise.1),
    })
}

/// A duct accessory, with the section of the rectangular duct it is on: of itself it knows a diameter only (a hood has its own size).
fn sized(d: &Drawing, e: &Entity, mm: f64, runs: &[Carrier]) -> Option<AccessoryParams> {
    let (mut a, EntityKind::Insert(i)) = (accessory_of(e)?, &e.kind) else { return None };
    if a.kind != AccessoryKind::Hood && a.height_mm.is_none() {
        let (c, floor) = (i.insert.xy(), storey(floor_of(d, e)));
        let on = runs
            .iter()
            .filter(|r| r.flat && r.floor == floor)
            .find(|r| r.near(c, mm).is_some_and(|n| n.1.at.dist(c) * mm <= a.length_mm / 2.0 + 20.0));
        if let Some(r) = on {
            (a.diameter_mm, a.height_mm) = (2.0 * r.half_mm, Some(r.tall_mm));
        }
    }
    Some(a)
}

/// Whether a part stands on the floor when its altitude is not said.
fn stands(k: PartKind) -> bool {
    matches!(k, PartKind::ExpansionVessel | PartKind::Tank | PartKind::DecouplingBottle | PartKind::Boiler | PartKind::HeatExchanger)
}

/// The height of a part, mm: its own, else the usual one of what stands on the floor, and as much as its width for what is on a pipe.
pub(crate) fn part_height(p: &PartParams) -> f64 {
    p.height_mm.unwrap_or(if stands(p.kind) { p.kind.default_height_mm() } else { p.width_mm })
}

/// A valve, a pump, a damper… and its underside, mm: the one given, else what puts its axis on the axis of its run, else the floor for what stands on it.
fn fitting(d: &Drawing, e: &Entity, mm: f64, runs: &[Carrier]) -> Option<(Carrier, f64)> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let (air, long, wide, tall, axis, given, usual) = if let Some(p) = part_of(e) {
        let tall = part_height(&p);
        let usual = if stands(p.kind) { 0.0 } else { DEFAULT_ALTITUDE_MM + p.dn_mm.unwrap_or(0.0) / 2.0 - tall / 2.0 };
        (false, p.length_mm, p.width_mm, tall, part_axis(p.kind), p.bottom_mm, usual)
    } else {
        let a = sized(d, e, mm, runs)?;
        (true, a.length_mm, a.diameter_mm, a.height_mm.unwrap_or(a.diameter_mm), Some(0.5), a.bottom_mm, DEFAULT_ALTITUDE_MM)
    };
    let (c, floor) = (i.insert.xy(), storey(floor_of(d, e)));
    let on_run = || {
        let near = runs.iter().filter(|r| r.floor == floor && r.air == air).filter_map(|r| r.near(c, mm));
        // Its run may stop at its two ends.
        let (_, m, thick) = near.filter(|n| n.1.at.dist(c) * mm <= long / 2.0 + 20.0).min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(m.top_mm - thick / 2.0 - tall * axis?)
    };
    let low = given.or_else(on_run).unwrap_or(usual);
    let half = Vec2::from_angle(i.rotation) * (long / mm / 2.0);
    Some((Carrier { floor, air, ends: (c - half, c + half), half_mm: wide / 2.0, tall_mm: tall, flat: false, tops: (low + tall, low + tall) }, low))
}

impl Carrier {
    /// How far `p` is from its side, mm, where on it that is, and how thick it is.
    fn near(&self, p: Vec2, mm: f64) -> Option<(f64, Mount, f64)> {
        let ((a, b), len) = (self.ends, self.ends.0.dist(self.ends.1));
        if len <= 1e-9 {
            return None;
        }
        let along = (b - a) / len;
        let t = along.dot(p - a).clamp(0.0, len);
        let at = a + along * t;
        let top_mm = self.tops.0 + (self.tops.1 - self.tops.0) * t / len;
        Some(((at.dist(p) * mm - self.half_mm).max(0.0), Mount { at, along, top_mm }, self.tall_mm))
    }
}

/// Where everything that is fitted to a run is.
#[derive(Default)]
pub(crate) struct Mounts {
    /// The devices with no height that have a run beside them.
    pub devices: HashMap<Handle, Mount>,
    /// The undersides of the valves, pumps, dampers…, mm.
    pub undersides: HashMap<Handle, f64>,
    /// The duct accessories, at their size.
    pub accessories: HashMap<Handle, AccessoryParams>,
    /// The photovoltaic modules, by floor, when something is fitted under them: the underside of each and the height free below it.
    pub modules: Vec<(i64, Module)>,
    /// The undersides of the ducts that take the height of their unit, mm.
    pub laid: HashMap<Handle, f64>,
    /// The diffusers that go up to the duct over them: the height of its axis and its width, mm.
    pub stems: Stems,
    /// The ducts that bend down to a diffuser.
    pub necks: HashMap<Handle, Necks>,
    /// The ducts on the connections of the air units.
    pub ports: HashMap<Handle, Vec<OnPort>>,
}

pub(crate) fn mounts(d: &Drawing, mm: f64, rises: &HashMap<Handle, (f64, f64)>) -> Mounts {
    let laid = laid_ducts(d);
    let runs: Vec<(Handle, Carrier)> = d.model.iter().filter_map(|e| Some((e.handle, run(d, e, rises, &laid)?))).collect();
    let (stems, necks) = stems(d, mm, &runs);
    let mut carriers: Vec<Carrier> = runs.into_iter().map(|r| r.1).collect();
    let fittings: Vec<_> = d.model.iter().filter_map(|e| Some((e.handle, fitting(d, e, mm, &carriers)?))).collect();
    let undersides = fittings.iter().map(|(h, f)| (*h, f.1)).collect();
    let accessories = d.model.iter().filter_map(|e| Some((e.handle, sized(d, e, mm, &carriers)?))).collect();
    carriers.extend(fittings.into_iter().map(|f| f.1.0));
    let mount = |e: &Entity| {
        let c = control_of(e).filter(|c| c.height_mm <= 0.0)?;
        let (EntityKind::Insert(i), Ok(want)) = (&e.kind, medium(c.kind)) else { return None };
        let floor = storey(floor_of(d, e));
        let near = carriers.iter().filter(|c| c.floor == floor && want.is_none_or(|w| w == c.air)).filter_map(|c| c.near(i.insert.xy(), mm));
        // The nearest one; over a valve and its pipe, the higher.
        near.filter(|n| n.0 <= REACH_MM).min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.top_mm.total_cmp(&a.1.top_mm))).map(|m| m.1)
    };
    let devices = d.model.iter().filter_map(|e| Some((e.handle, mount(e)?))).collect();
    let ports = on_ports(d, mm, &laid);
    Mounts { devices, undersides, accessories, modules: modules(d, mm), laid, stems, necks, ports }
}

/// The underside of a photovoltaic module and the height free below it, drawing units.
pub(crate) type Module = ([Vec3; 4], f64);

/// What is fitted under a photovoltaic module.
pub(crate) fn under_module(k: DeviceKind) -> bool {
    matches!(k, DeviceKind::MicroInverter | DeviceKind::Optimiser)
}

fn modules(d: &Drawing, mm: f64) -> Vec<(i64, Module)> {
    if !d.model.iter().any(|e| device_of(e).is_some_and(|v| under_module(v.kind))) {
        return Vec::new();
    }
    let field = |e: &Entity| {
        let (Some(p), EntityKind::Insert(i)) = (pv_array_of(e), &e.kind) else { return Vec::new() };
        let (floor, place) = (storey(floor_of(d, e)), wall_place(i));
        p.modules()
            .iter()
            .map(|m| (floor, ([0, 1, 2, 3].map(|j| place.to_world(m.corners[j]).to3(m.heights_mm[j] / mm)), p.clearance_mm / mm)))
            .collect()
    };
    d.model.iter().flat_map(|e| field(e)).collect()
}

impl Mounts {
    /// The module over a point of a floor.
    pub fn module_over(&self, floor: f64, p: Vec2) -> Option<&Module> {
        let inside = |q: &[Vec3; 4]| {
            let side = |j: usize| (q[(j + 1) % 4].xy() - q[j].xy()).cross(p - q[j].xy());
            (0..4).all(|j| side(j) >= 0.0) || (0..4).all(|j| side(j) <= 0.0)
        };
        self.modules.iter().find(|(f, q)| *f == storey(floor) && inside(&q.0)).map(|m| &m.1)
    }
}

impl Kit<'_> {
    /// A control device on a run: x along it, z 0 at its top.
    pub(crate) fn mounted(&mut self, kind: ControlKind) {
        use ControlKind as C;
        let stem = |s: &mut Self, x: f64, up: f64, r: f64, m: Of| s.rod((x, 0.0, 0.0), Axis::Z, (-15.0, up), r, m);
        match kind {
            C::ValveActuator => {
                // Its yoke, its body and the wheel that opens it by hand.
                stem(self, 0.0, 45.0, 14.0, Of::Steel);
                self.rod((0.0, 0.0, 0.0), Axis::Z, (45.0, 130.0), 42.0, Of::Panel);
                self.rod((0.0, 0.0, 0.0), Axis::Z, (130.0, 146.0), 24.0, Of::Dark);
                self.rod((0.0, 0.0, 85.0), Axis::X, (40.0, 62.0), 9.0, Of::Dark);
            }
            C::DamperActuator => {
                self.block((-75.0, 75.0), (-45.0, 45.0), (0.0, 62.0), Of::Panel);
                self.block((-60.0, -10.0), (-30.0, 30.0), (62.0, 65.0), Of::White);
                self.rod((42.0, 0.0, 0.0), Axis::Z, (62.0, 82.0), 20.0, Of::Steel);
                self.block((-80.0, -75.0), (-8.0, 8.0), (18.0, 34.0), Of::Dark);
            }
            C::DifferentialPressure => {
                // Its two pressure taps.
                stem(self, -28.0, 40.0, 5.0, Of::Red);
                stem(self, 28.0, 40.0, 5.0, Of::Dark);
                self.block((-45.0, 45.0), (-28.0, 28.0), (40.0, 100.0), Of::White);
                self.block((-32.0, 32.0), (-20.0, 20.0), (100.0, 102.0), Of::Dark);
            }
            C::EnergyMeter => {
                stem(self, 0.0, 30.0, 16.0, Of::Steel);
                self.block((-55.0, 55.0), (-42.0, 42.0), (30.0, 78.0), Of::White);
                self.block((-38.0, 38.0), (-6.0, 26.0), (78.0, 80.0), Of::Dark);
            }
            _ => {
                // A probe: its flange, its stem and its head with the cable gland.
                self.rod((0.0, 0.0, 0.0), Axis::Z, (0.0, 6.0), 24.0, Of::Steel);
                stem(self, 0.0, 35.0, 7.0, Of::Steel);
                self.block((-36.0, 36.0), (-30.0, 30.0), (35.0, 85.0), Of::White);
                self.rod((0.0, 0.0, 58.0), Axis::X, (36.0, 54.0), 8.0, Of::Dark);
            }
        }
    }
}
