//! The heights of what gives none, by one rule for the plan and the 3D view: a unit under the ceiling or on the wall as its kind is fitted, a
//! duct over the false ceiling or level with the unit it goes to, a drain rising from its outlet.

use std::collections::HashMap;

use cadcraft_geom::{Line, Segment, Vec2, intersect_segments, point_in_polygon};

use super::{DuctParams, DuctShape, EquipmentKind, EquipmentParams, HvacUnits, equipment_of};
use crate::wall::Placement;
use crate::{Drawing, Entity, EntityKind, Handle};

/// The underside of a duct that gives no altitude and has no false ceiling below, mm: that of a new hung air unit.
pub const USUAL_DUCT_MM: f64 = 2700.0;

/// The room left between a false ceiling and what is hung over it, mm.
pub const ABOVE_CEILING_MM: f64 = 100.0;

/// Where a pipe, a cable tray or a trunking with no altitude is taken to be, mm: under a usual ceiling.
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
        Q::Cassette | Q::Ducted | Q::CeilingUnit | Q::UnitCooler => USUAL_ALTITUDE_MM - q.height_mm,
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

/// A duct that gives no altitude: what it is, the storey it is on, its section (mm) and its ends.
struct Bare {
    handle: Handle,
    params: DuctParams,
    floor: i64,
    level: u64,
    size: (f64, f64),
    ends: [Vec2; 2],
}

fn ducts(d: &Drawing, wanted: impl Fn(&DuctParams) -> bool) -> Vec<Bare> {
    let one = |e: &std::sync::Arc<Entity>| {
        let (params, a, b) = d.duct_ends(e.handle).filter(|r| wanted(&r.0))?;
        let (floor, level, size) = (storey(d, e), crate::storey_key(&e.common.xdata), section(&params));
        Some(Bare { handle: e.handle, params, floor, level, size, ends: [a, b] })
    };
    d.model.iter().filter_map(one).collect()
}

/// The ducts with an altitude that is not the one of the air unit's connection they are on: which end is on it, and the underside, mm, it gives them.
pub(super) fn off_their_connection(d: &Drawing) -> Vec<(Handle, bool, f64)> {
    let runs = ducts(d, |p| p.altitude_mm().is_some());
    let own = |k: usize, at_end: bool| runs[k].params.altitude_at_mm(at_end).unwrap_or(0.0);
    // One altitude for a run between two units, always the same one.
    let given: std::collections::BTreeMap<usize, (bool, f64)> =
        on_air_units(d, &runs, HvacUnits::of(d).mm_per_unit.max(1e-12), own).into_iter().map(|(k, e, low)| (k, (e, low))).collect();
    given.into_iter().filter(|(k, (e, low))| (own(*k, *e) - low).abs() > 0.5).map(|(k, (e, low))| (runs[k].handle, e, low)).collect()
}

/// The ducts that give no altitude and are on a connection of an air unit, with the underside, mm, they have from it.
pub(super) fn from_their_connection(d: &Drawing) -> HashMap<Handle, f64> {
    let runs = ducts(d, |p| p.altitude_mm().is_none());
    let on = on_air_units(d, &runs, HvacUnits::of(d).mm_per_unit.max(1e-12), |_, _| USUAL_DUCT_MM);
    if on.is_empty() {
        return HashMap::new();
    }
    let laid = laid_ducts(d);
    on.into_iter().filter_map(|(k, ..)| laid.get(&runs[k].handle).map(|low| (runs[k].handle, *low))).collect()
}

/// The undersides, mm, of all the ducts that give no altitude. Those joined to each other are level: [`ABOVE_CEILING_MM`] over the highest false
/// ceiling of their storey they go over, else at [`USUAL_DUCT_MM`]. One that would miss the air unit it goes to is on its connection, one that
/// goes to a ducted unit has its axis on the unit's opening, and the ducts joined to it follow.
pub fn laid_ducts(d: &Drawing) -> HashMap<Handle, f64> {
    let runs = ducts(d, |p| p.altitude_mm().is_none());
    if runs.is_empty() {
        return HashMap::new();
    }
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
    let group = joined(&runs, mm);
    let ceilings = Ceilings::of(d);
    let mut tops: Vec<Option<f64>> = vec![None; runs.len()];
    for (r, g) in runs.iter().zip(&group) {
        let over = ceilings.highest(r.level, r.ends[0], r.ends[1]);
        tops[*g] = tops[*g].into_iter().chain(over).max_by(f64::total_cmp);
    }
    let mut lows: Vec<f64> = tops.into_iter().map(|t| t.map_or(USUAL_DUCT_MM, |top| top + ABOVE_CEILING_MM)).collect();
    for (k, _, low) in on_air_units(d, &runs, mm, |k, _| lows[group[k]]) {
        lows[group[k]] = low;
    }
    for (k, low) in on_ducted_units(d, &runs, mm) {
        lows[group[k]] = low;
    }
    runs.iter().zip(&group).map(|(r, g)| (r.handle, lows[*g])).collect()
}

/// The group of each duct, the ones joined to each other having the same: the end of the one is on the other.
fn joined(runs: &[Bare], mm: f64) -> Vec<usize> {
    let near = |p: Vec2, r: &Bare| {
        let [a, b] = r.ends;
        let along = b - a;
        let t = (along.dot(p - a) / along.dot(along).max(1e-12)).clamp(0.0, 1.0);
        (a + along * t).dist(p) * mm <= r.size.0 / 2.0 + MEET_MM
    };
    let reach = |r: &Bare| (r.size.0 / 2.0 + MEET_MM) / mm;
    let (left, right) = (|r: &Bare| r.ends[0].x.min(r.ends[1].x) - reach(r), |r: &Bare| r.ends[0].x.max(r.ends[1].x) + reach(r));
    // From left to right: only those that begin before one ends can meet it.
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by(|a, b| left(&runs[*a]).total_cmp(&left(&runs[*b])));
    let mut parent: Vec<usize> = (0..runs.len()).collect();
    fn root(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for (n, &i) in order.iter().enumerate() {
        let (r, end) = (&runs[i], right(&runs[i]));
        for &j in order[n + 1..].iter().take_while(|j| left(&runs[**j]) <= end) {
            let o = &runs[j];
            if r.floor == o.floor && (o.ends.iter().any(|p| near(*p, r)) || r.ends.iter().any(|p| near(*p, o))) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    (0..runs.len()).map(|k| root(&mut parent, k)).collect()
}

/// The false ceilings of model space: the storey, the outline in drawing coordinates and the height, mm, of each.
struct Ceilings(Vec<(u64, Vec<Vec2>, f64)>);

impl Ceilings {
    fn of(d: &Drawing) -> Ceilings {
        let one = |e: &std::sync::Arc<Entity>| {
            let (EntityKind::Insert(i), Some(c)) = (&e.kind, super::ceiling_of(e)) else { return None };
            let outline = c.outline.iter().map(|v| super::slab::block_to_world(i, *v)).collect();
            Some((crate::storey_key(&e.common.xdata), outline, c.elevation_mm))
        };
        Ceilings(d.model.iter().filter_map(one).collect())
    }

    /// The height, mm, of the highest one of `level` that the run from `a` to `b` goes over.
    fn highest(&self, level: u64, a: Vec2, b: Vec2) -> Option<f64> {
        let crosses = |outline: &[Vec2]| {
            let (run, n) = (Segment::Line(Line { a, b }), outline.len());
            let side = |k: usize| Segment::Line(Line { a: outline[k], b: outline[(k + 1) % n] });
            point_in_polygon(outline, a) || point_in_polygon(outline, b) || (0..n).any(|k| !intersect_segments(&run, &side(k)).is_empty())
        };
        self.0.iter().filter(|c| !crate::storeys_apart(c.0, level) && crosses(&c.1)).map(|c| c.2).max_by(f64::total_cmp)
    }
}

/// The underside, mm, a duct along `path` on the current level has when it gives no altitude and goes to no unit.
pub fn usual_duct_low(d: &Drawing, path: &[Vec2]) -> f64 {
    let level = d.current_level().map_or(0, |l| crate::storey_key(&crate::with_level(&[], &l.name)));
    let ceilings = Ceilings::of(d);
    let over = path.windows(2).filter_map(|w| ceilings.highest(level, w[0], w[1])).max_by(f64::total_cmp);
    over.map_or(USUAL_DUCT_MM, |top| top + ABOVE_CEILING_MM)
}

/// Where something `tall_mm` high is hung at `at` on the current level, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung {
    pub low_mm: f64,
    /// The false ceiling below it.
    pub ceiling_mm: Option<f64>,
    /// The underside of the slab over it, when it does not fit below.
    pub too_high_for_mm: Option<f64>,
}

/// The height a new hung unit is put at: [`ABOVE_CEILING_MM`] over the false ceiling, less when the slab leaves no room for it, but never under
/// the ceiling; [`USUAL_DUCT_MM`] where there is none.
pub fn hung_at(d: &Drawing, at: Vec2, tall_mm: f64) -> Hung {
    let level = d.current_level();
    let key = level.map_or(0, |l| crate::storey_key(&crate::with_level(&[], &l.name)));
    let floor = level.map_or(0.0, |l| l.elevation_mm);
    // The slab drawn over the point, else the floor above.
    let slabs = d.model.iter().filter_map(|e| {
        let (EntityKind::Insert(i), Some(s)) = (&e.kind, super::slab_of(e)) else { return None };
        let outline: Vec<Vec2> = s.outline.iter().map(|v| super::slab::block_to_world(i, *v)).collect();
        let under = d.level_elevation_mm(e) + s.elevation_mm - s.thickness_mm - floor;
        (under > 1000.0 && point_in_polygon(&outline, at)).then_some(under)
    });
    let top = slabs.chain(level.map(|l| l.height_mm)).min_by(f64::total_cmp);
    let ceiling_mm = Ceilings::of(d).highest(key, at, at);
    let low_mm = match (ceiling_mm, top) {
        (Some(c), Some(top)) => (c + ABOVE_CEILING_MM).min(top - tall_mm).max(c),
        (Some(c), None) => c + ABOVE_CEILING_MM,
        (None, _) => USUAL_DUCT_MM,
    };
    Hung { low_mm, ceiling_mm, too_high_for_mm: top.filter(|t| low_mm + tall_mm > t + 1.0) }
}

fn place_of(i: &crate::Insert) -> Placement {
    Placement { insert: Vec2::new(i.insert.x, i.insert.y), rotation: i.rotation, scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()) }
}

/// The ducts on the connections of the air units, with their undersides: at the altitude the connection was given, else level with it when the
/// height they have (`low_of`, at the end on it) is not on the unit. A unit that gives neither moves nothing.
fn on_air_units(d: &Drawing, runs: &[Bare], mm: f64, low_of: impl Fn(usize, bool) -> f64) -> Vec<(usize, bool, f64)> {
    let mut out = Vec::new();
    for e in d.model.iter() {
        let (EntityKind::Insert(i), Some(u)) = (&e.kind, super::ahu_of(e)) else { continue };
        let (floor, place) = (storey(d, e), place_of(i));
        for (n, ((tip, _), air)) in u.port_tips().into_iter().zip(u.roles()).enumerate() {
            let at = place.to_world(tip);
            let far = |r: &Bare| r.ends[0].dist(at).min(r.ends[1].dist(at)) * mm;
            let on = runs.iter().enumerate().filter(|(_, r)| r.floor == floor && (r.params.air == air || !r.params.air_set) && far(r) <= MEET_MM);
            let Some((k, r)) = on.min_by(|a, b| far(a.1).total_cmp(&far(b.1))) else { continue };
            let (half, at_end) = (r.size.1 / 2.0, r.ends[1].dist(at) < r.ends[0].dist(at));
            if let Some(given) = u.port_levels_mm.get(n).copied().flatten() {
                out.push((k, at_end, given));
            } else if let Some(bottom) = u.bottom_mm {
                let tall = u.casing_height_mm();
                if !(bottom..=bottom + tall).contains(&(low_of(k, at_end) + half)) {
                    out.push((k, at_end, bottom + tall * u.port_middle(n) - half));
                }
            }
        }
    }
    out
}

/// The ducts that go to a ducted unit, with the underside that puts their axis on the unit's opening.
fn on_ducted_units(d: &Drawing, runs: &[Bare], mm: f64) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for e in d.model.iter() {
        let (EntityKind::Insert(i), Some(q)) = (&e.kind, equipment_of(e).filter(|q| q.kind.takes_ducts())) else { continue };
        let (floor, place, axis) = (storey(d, e), place_of(i), equipment_low(&q) + q.height_mm / 2.0);
        // Its box with its plenums and the spigots that stand out of them.
        let (hx, hy) = (q.length_mm / 2.0 + MEET_MM, q.width_mm / 2.0 + q.plenum_mm + 0.12 * q.length_mm.min(q.width_mm) + MEET_MM);
        let on = |p: &Vec2| {
            let l = place.to_local(*p) * mm;
            l.x.abs() <= hx && l.y.abs() <= hy
        };
        out.extend(runs.iter().enumerate().filter(|(_, r)| r.floor == floor && r.ends.iter().any(on)).map(|(k, r)| (k, axis - r.size.1 / 2.0)));
    }
    out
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
        /// It goes up or down by the altitudes of its ends.
        steep: bool,
    }
    let runs: Vec<Drain> = d
        .model
        .iter()
        .filter_map(|e| {
            let (p, a, b) = d.pipe_ends(e.handle).filter(|p| p.0.service.is_gravity_drain())?;
            let forward = p.flow_forward?;
            let (up, down) = if forward { (a, b) } else { (b, a) };
            Some(Drain {
                h: e.handle,
                storey: crate::storey_key(&e.common.xdata),
                up,
                down,
                forward,
                slope: p.slope_pct.unwrap_or(0.0) / 100.0,
                steep: p.end_level_mm.is_some(),
            })
        })
        .collect();
    let near = 20.0 / mm;
    // The run each one lets out into: at its upper end, or anywhere along it, but not at the outlet they share.
    // ponytail: every pair is looked at; a grid of the ends if a drawing ever has thousands of drains.
    let into = |r: &Drain| {
        // What is above a vertical drain has its own altitude: the slopes below it are not added.
        if r.steep || runs.iter().any(|n| n.steep && n.storey == r.storey && n.up.dist(r.down).min(n.down.dist(r.down)) <= near) {
            return None;
        }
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
