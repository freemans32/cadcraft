//! The emergency lighting of the rooms against the arrêté of 14 December 2011 (workplaces; article R4227-14 of the Code du travail), articles 5, 6 and 9:
//! what is drawn, how far apart and, when it is typed, its flux. The autonomy (an hour at the least, article 7) and the levels of the standard
//! NF EN 1838 stay the designer's to check.

use cadcraft_geom::{Vec2, point_in_polygon};
use cadcraft_hvac::RoomLighting;
use serde::{Deserialize, Serialize};

use super::elec_report::class_of;
use super::{DeviceKind, HvacUnits, device_of};

/// One room against what is asked of its emergency lighting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyReport {
    pub space: String,
    /// The level the room is on; empty when it is on none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    pub area_m2: f64,
    pub occupants: u32,
    /// Emergency lights (ambient and escape) and exit signs drawn in the room.
    pub emergency_lights: usize,
    pub exit_signs: usize,
    pub ok: bool,
    pub warnings: Vec<String>,
}

/// From this many people a room has escape lighting, whatever its way out (article 5).
const ESCAPE_OCCUPANTS: u32 = 20;
/// The most between two units of an escape route, m (article 5), and the length from which it has two of them (article 9).
const ESCAPE_STEP_M: f64 = 15.0;
/// The occupancy from which a room is asked for anti-panic lighting: 100 people and more than one person for ten square metres (article 6).
const ANTI_PANIC_OCCUPANTS: u32 = 100;
/// The least flux of anti-panic lighting, lm/m², and the most between two units for their height (article 6).
const ANTI_PANIC_LM_M2: f64 = 5.0;
const ANTI_PANIC_STEP: f64 = 4.0;

struct Unit {
    storey: u64,
    at: Vec2,
    kind: DeviceKind,
    height_mm: f64,
    flux_lm: Option<f64>,
}

/// The widest step to go from any of `points` to all the others by the nearest ones. Walls are not seen: the way round them is longer still.
fn widest_step(points: &[Vec2]) -> f64 {
    let Some((first, others)) = points.split_first() else { return 0.0 };
    let mut left: Vec<(Vec2, f64)> = others.iter().map(|p| (*p, p.dist(*first))).collect();
    let mut widest = 0.0_f64;
    while let Some(k) = (0..left.len()).min_by(|a, b| left.get(*a).map_or(0.0, |x| x.1).total_cmp(&left.get(*b).map_or(0.0, |x| x.1))) {
        let (at, step) = left.swap_remove(k);
        widest = widest.max(step);
        for (p, d) in &mut left {
            *d = d.min(p.dist(at));
        }
    }
    widest
}

/// The longer way of a room, along its longest side or across it.
fn long_way(outline: &[Vec2]) -> f64 {
    let sides = outline.iter().zip(outline.iter().cycle().skip(1)).map(|(a, b)| *b - *a);
    let along = sides.max_by(|a, b| a.len().total_cmp(&b.len())).unwrap_or_default().normalized();
    let extent = |way: Vec2| {
        let (low, high) = outline.iter().map(|p| p.dot(way)).fold((f64::MAX, f64::MIN), |r, t| (r.0.min(t), r.1.max(t)));
        high - low
    };
    extent(along).max(extent(along.perp()))
}

/// What is missing in an escape route.
fn escape_route(units: &[&Unit], length_m: f64, to_m: f64) -> Vec<String> {
    let widest = widest_step(&units.iter().map(|u| u.at).collect::<Vec<_>>()) * to_m;
    match units.len() {
        0 => vec!["an escape route: no emergency light or exit sign is drawn in it".into()],
        1 if length_m > ESCAPE_STEP_M => vec![format!("an escape route {length_m:.0} m long with one unit: over 15 m, two at least are asked")],
        _ if widest > ESCAPE_STEP_M => vec![format!("{widest:.1} m between two units of an escape route: 15 m at most")],
        _ => Vec::new(),
    }
}

/// What is missing in a crowded room.
fn anti_panic(units: &[&Unit], people: u32, area_m2: f64, to_m: f64) -> Vec<String> {
    let lights: Vec<&&Unit> = units.iter().filter(|u| u.kind == DeviceKind::Emergency).collect();
    if lights.is_empty() {
        return vec![format!("{people} people for {area_m2:.0} m²: anti-panic lighting is asked, and no emergency light is drawn")];
    }
    let mut out = Vec::new();
    if lights.len() == 1 {
        out.push("anti-panic lighting: two units at least are asked, and one is drawn".to_string());
    }
    // The flux counts only when it is typed for every unit.
    let flux: Option<f64> = lights.iter().map(|u| u.flux_lm.filter(|f| *f > 0.0)).sum();
    let least = ANTI_PANIC_LM_M2 * area_m2;
    if let Some(flux) = flux.filter(|f| *f < least) {
        out.push(format!("{flux:.0} lm of anti-panic lighting: {least:.0} lm at least are asked (5 per m²)"));
    }
    let widest = widest_step(&lights.iter().map(|u| u.at).collect::<Vec<_>>()) * to_m;
    let most = ANTI_PANIC_STEP * lights.iter().map(|u| u.height_mm).fold(f64::MAX, f64::min) / 1000.0;
    if widest > most && most > 0.0 {
        out.push(format!("{widest:.1} m between two anti-panic units: {most:.1} m at most, four times their height"));
    }
    out
}

impl crate::Drawing {
    /// The spaces of model space with the emergency devices drawn in them, and what is missing there.
    pub fn emergency_reports(&self) -> Vec<EmergencyReport> {
        let to_m = HvacUnits::of(self).mm_per_unit / 1000.0;
        let units = self.model.iter().filter_map(|e| {
            let d = device_of(e).filter(|d| d.kind.is_emergency())?;
            let crate::EntityKind::Insert(i) = &e.kind else { return None };
            Some(Unit { storey: crate::storey_key(&e.common.xdata), at: i.insert.xy(), kind: d.kind, height_mm: d.height_mm, flux_lm: d.flux_lm })
        });
        let units: Vec<Unit> = units.collect();
        let mut out = Vec::new();
        for e in self.model.iter() {
            let Some((sp, outline)) = self.space_outline(e.handle) else { continue };
            let own = crate::storey_key(&e.common.xdata);
            let inside: Vec<&Unit> = units.iter().filter(|u| !crate::storeys_apart(u.storey, own) && point_in_polygon(&outline, u.at)).collect();
            let count = |kind: DeviceKind| inside.iter().filter(|u| u.kind == kind).count();
            let area = sp.area_m2();
            let name = sp.name.to_lowercase();
            let mut warnings = Vec::new();
            let route = class_of(&sp.name) == RoomLighting::Circulation || ["escalier", "stair"].iter().any(|w| name.contains(w));
            if route {
                warnings.extend(escape_route(&inside, long_way(&outline) * to_m, to_m));
            }
            if sp.occupants >= ANTI_PANIC_OCCUPANTS && f64::from(sp.occupants) * 10.0 > area {
                warnings.extend(anti_panic(&inside, sp.occupants, area, to_m));
            } else if sp.occupants >= ESCAPE_OCCUPANTS && inside.is_empty() && !route {
                warnings.push(format!("{} people: from 20, escape lighting is asked, and no emergency light or exit sign is drawn", sp.occupants));
            }
            out.push(EmergencyReport {
                space: sp.name.clone(),
                level: self.level_name(e.handle),
                area_m2: (area * 100.0).round() / 100.0,
                occupants: sp.occupants,
                emergency_lights: count(DeviceKind::Emergency),
                exit_signs: count(DeviceKind::ExitSign),
                ok: warnings.is_empty(),
                warnings,
            });
        }
        out.sort_by(|a, b| a.space.cmp(&b.space));
        out
    }
}
