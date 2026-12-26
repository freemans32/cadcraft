//! The heights of what gives none, by one rule for the plan and the 3D view: a unit under the ceiling or on the wall as its kind is fitted, a
//! duct level with the unit it goes to, a drain rising from its outlet.

use std::collections::HashMap;

use cadcraft_geom::Vec2;

use super::{DuctParams, DuctShape, EquipmentKind, EquipmentParams, HvacUnits, equipment_of};
use crate::wall::Placement;
use crate::{Drawing, Entity, EntityKind, Handle};

/// Where a run with no altitude is taken to be, mm: under a usual ceiling.
pub const USUAL_ALTITUDE_MM: f64 = 2500.0;

/// How far from the opening of a unit, or from the side of a duct, the end of a duct still goes on it, mm.
const MEET_MM: f64 = 100.0;

/// The height of the floor an object stands on, as a key; 0 for one in a plane that is not level: its points are world points.
fn storey(d: &Drawing, e: &Entity) -> i64 {
    let n = e.common.extrusion;
    let tilted = n.is_finite() && n.len() > 1e-12 && n.x.hypot(n.y) > 1e-3 * n.len();
    let floor = if tilted { 0.0 } else { d.level_elevation_mm(e) / HvacUnits::of(d).mm_per_unit.max(1e-12) };
    (floor * 16.0).round() as i64
}

/// The underside of a unit, mm: the one it gives, else under the ceiling, high on the wall or on the floor as its kind is fitted.
pub fn equipment_low(q: &EquipmentParams) -> f64 {
    use EquipmentKind as Q;
    let fitted = match q.kind {
        Q::Cassette | Q::Ducted | Q::CeilingUnit => USUAL_ALTITUDE_MM - q.height_mm,
        Q::WallUnit => 2000.0,
        Q::DehumidifierWall | Q::WallRack | Q::HydroWall => 1500.0 - q.height_mm / 2.0,
        Q::Radiator | Q::ColumnRadiator | Q::RadiantPanel | Q::Convector => 150.0,
        Q::TowelRail | Q::ElectricTowelRail => 600.0,
        Q::UnitHeater => 2500.0,
        Q::AirCurtain => 2200.0,
        Q::Manifold => 400.0,
        _ => 0.0,
    };
    q.bottom_mm.unwrap_or(fitted.max(0.0))
}

/// The width and the height of a duct, mm.
pub fn section(p: &DuctParams) -> (f64, f64) {
    if p.shape == DuctShape::Round { (p.diameter_mm, p.diameter_mm) } else { (p.width_mm, p.height_mm) }
}

/// The undersides, mm, of the ducts that give no altitude and go to a ducted unit: the first has its axis on the unit's opening, those joined
/// to it are level with it.
pub fn laid_ducts(d: &Drawing) -> HashMap<Handle, f64> {
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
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
            Some((e.handle, storey(d, e), section(&p), [a, b]))
        })
        .collect();
    let mut todo = Vec::new();
    for (e, q) in units {
        let EntityKind::Insert(i) = &e.kind else { continue };
        let place = Placement { insert: Vec2::new(i.insert.x, i.insert.y), rotation: i.rotation, scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()) };
        let (floor, axis) = ( storey(d, e), equipment_low(&q) + q.height_mm / 2.0);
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

/// How much higher than the outlet each drain with a slope is at its start and its end, mm: going up its network from where it lets out.
pub fn drain_rises(d: &Drawing, mm: f64) -> HashMap<Handle, (f64, f64)> {
    struct Drain {
        h: Handle,
        storey: u64,
        up: Vec2,
        down: Vec2,
        forward: bool,
        slope: f64,
    }
    let runs: Vec<Drain> = d
        .model
        .iter()
        .filter_map(|e| {
            let (p, a, b) = d.pipe_ends(e.handle).filter(|p| p.0.service.is_gravity_drain())?;
            let forward = p.flow_forward?;
            let (up, down) = if forward { (a, b) } else { (b, a) };
            Some(Drain { h: e.handle, storey: crate::storey_key(&e.common.xdata), up, down, forward, slope: p.slope_pct.unwrap_or(0.0) / 100.0 })
        })
        .collect();
    let near = 20.0 / mm;
    // The run each one lets out into: at its upper end, or anywhere along it, but not at the outlet they share.
    // ponytail: every pair is looked at; a grid of the ends if a drawing ever has thousands of drains.
    let into = |r: &Drain| {
        runs.iter().position(|n| {
            let (len, v) = (n.up.dist(n.down), n.down - n.up);
            let t = if len > 1e-9 { ((r.down - n.up).dot(v) / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
            n.h != r.h && n.storey == r.storey && r.down.dist(n.down) > near && (n.up + v * t).dist(r.down) <= near
        })
    };
    let next: Vec<Option<usize>> = runs.iter().map(into).collect();
    let rise = |mut k: usize| {
        let mut total = 0.0;
        // As many steps as there are runs: a loop ends.
        for _ in 0..runs.len() {
            let Some(n) = next[k] else { break };
            total += runs[n].slope * runs[k].down.dist(runs[n].down) * mm;
            k = n;
        }
        total
    };
    let ends = runs.iter().enumerate().map(|(k, r)| (r, rise(k))).map(|(r, low)| {
        let high = low + r.slope * r.up.dist(r.down) * mm;
        (r.h, if r.forward { (high, low) } else { (low, high) })
    });
    ends.filter(|(_, r)| r.0 != r.1 || r.0 != 0.0).collect()
}
