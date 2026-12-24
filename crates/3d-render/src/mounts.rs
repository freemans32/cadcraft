//! What is fitted to a duct or a pipe and says no height: a valve or a damper has its axis on its run, a control device (`height_mm` 0) sits on the
//! duct, the pipe, the valve or the damper beside its symbol.

use std::collections::HashMap;

use cadcraft_doc::{
    AccessoryKind, AccessoryParams, ControlKind, DeviceKind, Drawing, DuctParams, DuctShape, Entity, EntityKind, EquipmentKind, EquipmentParams, Handle,
    PipeService, accessory_of, air_terminal_of, control_of, device_of, equipment_of, part_of, pv_array_of,
};
use cadcraft_geom::{Vec2, Vec3};

use crate::scene::{DEFAULT_ALTITUDE_MM, floor_of, storey, wall_place};
use crate::shapes::{Axis, Kit, Of, part_axis};

/// How far from the side of a run a symbol can be and still belong to it, mm.
const REACH_MM: f64 = 300.0;

/// How far from the opening of a unit, or from the side of a duct, the end of a duct still goes on it, mm.
const MEET_MM: f64 = 100.0;

/// The underside of a unit, mm: the one it gives, else under the ceiling, high on the wall or on the floor as its kind is fitted.
pub(crate) fn equipment_low(q: &EquipmentParams) -> f64 {
    use EquipmentKind as Q;
    let fitted = match q.kind {
        Q::Cassette | Q::Ducted | Q::CeilingUnit => DEFAULT_ALTITUDE_MM - q.height_mm,
        Q::WallUnit => 2000.0,
        Q::DehumidifierWall | Q::WallRack | Q::HydroWall => 1500.0 - q.height_mm / 2.0,
        _ => 0.0,
    };
    q.bottom_mm.unwrap_or(fitted.max(0.0))
}

/// The width and the height of a duct, mm.
pub(crate) fn section(p: &DuctParams) -> (f64, f64) {
    if p.shape == DuctShape::Round { (p.diameter_mm, p.diameter_mm) } else { (p.width_mm, p.height_mm) }
}

/// The undersides, mm, of the ducts that give no altitude and go to a ducted unit: the first has its axis on the unit's opening, those joined
/// to it are level with it.
pub fn laid_ducts(d: &Drawing) -> HashMap<Handle, f64> {
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit.max(1e-12);
    let mut laid = HashMap::new();
    let units: Vec<_> = d.model.iter().filter_map(|e| Some((e, equipment_of(e).filter(|q| q.kind.takes_ducts())?))).collect();
    if units.is_empty() {
        return laid;
    }
    let runs: Vec<_> = d
        .model
        .iter()
        .filter_map(|e| {
            let (p, a, b) = d.duct_ends(e.handle).filter(|r| r.0.altitude_mm().is_none())?;
            Some((e.handle, storey(floor_of(d, e)), section(&p), [a, b]))
        })
        .collect();
    let mut todo = Vec::new();
    for (e, q) in units {
        let EntityKind::Insert(i) = &e.kind else { continue };
        let (place, floor, axis) = (wall_place(i), storey(floor_of(d, e)), equipment_low(&q) + q.height_mm / 2.0);
        // Its box with its plenums and the spigots that stand out of them.
        let (hx, hy) = (q.length_mm / 2.0 + MEET_MM, q.width_mm / 2.0 + q.plenum_mm + 0.12 * q.length_mm.min(q.width_mm) + MEET_MM);
        let on = |p: &Vec2| {
            let l = place.to_local(*p) * mm;
            l.x.abs() <= hx && l.y.abs() <= hy
        };
        todo.extend(runs.iter().enumerate().filter(|(_, r)| r.1 == floor && r.3.iter().any(on)).map(|(k, r)| (k, axis - r.2.1 / 2.0)));
    }
    let near = |p: Vec2, [a, b]: [Vec2; 2], half: f64| {
        let along = b - a;
        let t = (along.dot(p - a) / along.dot(along).max(1e-12)).clamp(0.0, 1.0);
        (a + along * t).dist(p) * mm <= half + MEET_MM
    };
    while let Some((k, low)) = todo.pop() {
        let Some((h, floor, (w, _), ends)) = runs.get(k) else { continue };
        if laid.contains_key(h) {
            continue;
        }
        laid.insert(*h, low);
        let joined = |r: &(Handle, i64, (f64, f64), [Vec2; 2])| {
            r.1 == *floor && !laid.contains_key(&r.0) && (r.3.iter().any(|p| near(*p, *ends, w / 2.0)) || ends.iter().any(|p| near(*p, r.3, r.2.0 / 2.0)))
        };
        todo.extend(runs.iter().enumerate().filter(|(_, r)| joined(r)).map(|(k, _)| (k, low)));
    }
    laid
}

/// How high the axis of the duct that ends over a diffuser is, mm, and its width: its last length comes down to it.
fn stems(d: &Drawing, mm: f64, runs: &[Carrier]) -> HashMap<Handle, (f64, f64)> {
    let stem = |e: &Entity| {
        let (t, EntityKind::Insert(i)) = (air_terminal_of(e)?, &e.kind) else { return None };
        let (c, floor, reach) = (i.insert.xy(), storey(floor_of(d, e)), t.model.width_mm.min(t.model.depth_mm) / 2.0);
        let ends = runs.iter().filter(|r| r.air && r.floor == floor).flat_map(|r| [(r.ends.0, r.tops.0, r), (r.ends.1, r.tops.1, r)]);
        ends.map(|(p, top, r)| (p.dist(c) * mm, (top - r.tall_mm / 2.0, 2.0 * r.half_mm)))
            .filter(|n| n.0 <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|n| n.1)
    };
    d.model.iter().filter_map(|e| Some((e.handle, stem(e)?))).collect()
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

/// A valve, a pump, a damper… and its underside, mm: the one given, else what puts its axis on the axis of its run.
fn fitting(d: &Drawing, e: &Entity, mm: f64, runs: &[Carrier]) -> Option<(Carrier, f64)> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let (air, long, wide, tall, axis, given, usual) = if let Some(p) = part_of(e) {
        let tall = p.height_mm.unwrap_or(p.width_mm);
        let usual = DEFAULT_ALTITUDE_MM + p.dn_mm.unwrap_or(0.0) / 2.0 - tall / 2.0;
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
    /// The ducts that come down to a diffuser: the height of their axis and their width, mm.
    pub stems: HashMap<Handle, (f64, f64)>,
}

pub(crate) fn mounts(d: &Drawing, mm: f64, rises: &HashMap<Handle, (f64, f64)>) -> Mounts {
    let laid = laid_ducts(d);
    let mut carriers: Vec<Carrier> = d.model.iter().filter_map(|e| run(d, e, rises, &laid)).collect();
    let stems = stems(d, mm, &carriers);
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
    Mounts { devices, undersides, accessories, modules: modules(d, mm), laid, stems }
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
