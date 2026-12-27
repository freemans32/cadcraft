//! Plumbing: the flow a pipe has to carry when not every fixture runs at once, and the tube that does.
//!
//! Supply: the base flows of the fixtures times 0.8 / √(n − 1), within a velocity. Drains: Qww = K · √ΣDU, never less than the largest fixture;
//! branches and stacks take the smallest bore of their table, collectors the one that runs half full at their slope (Prandtl-Colebrook, 1 mm).
//! docs/fork/references-normes.md names where the values come from.

use serde::{Deserialize, Serialize};

use crate::{HvacError, PipeGoverning, PipeSizing, Result, Water, WaterTemperature, checked, pressure_gradient, velocity};

/// The number of fixtures the simultaneity formula is published for: more than this.
pub const SMALL_GROUP: usize = 5;
/// The longest branch the table of the branches holds for, m; beyond it is a collector.
pub const MAX_BRANCH_M: f64 = 10.0;
/// The velocity supplies are sized for, m/s: that of the pipes that run through the dwellings (2 m/s is allowed in a basement).
pub const SUPPLY_VELOCITY_MS: f64 = 1.5;
/// Roughness of the inside of a plastic or copper tube, mm.
pub(crate) const SMOOTH_MM: f64 = 0.0015;
/// Kinematic viscosity of waste water, m²/s, and the roughness its collectors are worked out with, m.
const DRAIN_VISCOSITY: f64 = 1.31e-6;
const DRAIN_ROUGHNESS_M: f64 = 0.001;
const GRAVITY: f64 = 9.81;

/// Outer diameter and wall, mm.
const MULTILAYER: [(f64, f64); 8] = [(16.0, 2.0), (20.0, 2.0), (26.0, 3.0), (32.0, 3.0), (40.0, 3.5), (50.0, 4.0), (63.0, 4.5), (75.0, 5.0)];
const COPPER: [(f64, f64); 10] =
    [(12.0, 1.0), (14.0, 1.0), (16.0, 1.0), (18.0, 1.0), (22.0, 1.0), (28.0, 1.0), (35.0, 1.0), (42.0, 1.0), (54.0, 1.0), (76.1, 1.5)];
/// Cross-linked polyethylene, and polyethylene for the pipe laid outdoors from the main (16 bar): usual sizes, to be confirmed in EN ISO 15875 and
/// EN 12201.
const PEX: [(f64, f64); 6] = [(12.0, 1.1), (16.0, 1.5), (20.0, 1.9), (25.0, 2.3), (32.0, 2.9), (40.0, 3.7)];
const PE: [(f64, f64); 9] = [(20.0, 1.9), (25.0, 2.3), (32.0, 2.9), (40.0, 3.7), (50.0, 4.6), (63.0, 5.8), (75.0, 6.8), (90.0, 8.2), (110.0, 10.0)];
/// Stainless press tube, and the pressure plastics (PVC 16 bar, PVC-C, PP-R 20 bar): the usual series, to be confirmed on the maker's sheet.
const STAINLESS: [(f64, f64); 10] =
    [(15.0, 1.0), (18.0, 1.0), (22.0, 1.2), (28.0, 1.2), (35.0, 1.5), (42.0, 1.5), (54.0, 1.5), (76.1, 2.0), (88.9, 2.0), (108.0, 2.0)];
const PVC_PRESSURE: [(f64, f64); 9] =
    [(20.0, 1.5), (25.0, 1.9), (32.0, 2.4), (40.0, 3.0), (50.0, 3.7), (63.0, 4.7), (75.0, 5.6), (90.0, 6.7), (110.0, 8.1)];
const CPVC: [(f64, f64); 7] = [(16.0, 1.8), (20.0, 2.3), (25.0, 2.8), (32.0, 3.6), (40.0, 4.5), (50.0, 5.6), (63.0, 7.0)];
const PPR: [(f64, f64); 9] =
    [(20.0, 3.4), (25.0, 4.2), (32.0, 5.4), (40.0, 6.7), (50.0, 8.3), (63.0, 10.5), (75.0, 12.5), (90.0, 15.0), (110.0, 18.3)];
const PVC: [(f64, f64); 13] = [
    (32.0, 3.2),
    (40.0, 3.2),
    (50.0, 3.2),
    (63.0, 3.2),
    (75.0, 3.2),
    (90.0, 3.2),
    (100.0, 3.2),
    (110.0, 3.2),
    (125.0, 3.2),
    (160.0, 3.2),
    (200.0, 3.9),
    (250.0, 4.9),
    (315.0, 6.2),
];
/// The most a branch carries, l/s, and the smallest bore for it, mm.
const BRANCHES: [(f64, f64); 4] = [(0.4, 25.0), (0.5, 33.0), (1.0, 43.0), (1.5, 56.0)];
/// The most a stack carries, l/s, when its branches come in at more than 45°, and its smallest bore, mm.
const STACKS: [(f64, f64); 8] = [(0.5, 56.0), (1.5, 68.0), (2.0, 73.0), (2.7, 83.0), (4.0, 93.0), (5.8, 117.0), (9.5, 150.0), (16.0, 191.0)];

/// What the supplies are made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SupplyTube {
    #[default]
    Multilayer,
    Copper,
    /// Cross-linked polyethylene (PER).
    Pex,
    /// Polyethylene, for the connection laid outdoors.
    Pe,
    /// Stainless steel joined by press fittings.
    Stainless,
    /// Glued PVC for cold water under pressure.
    PvcPressure,
    /// Chlorinated PVC (PVC-C, "HTA"), glued, for hot water too.
    Cpvc,
    /// Welded polypropylene (PP-R).
    Ppr,
}

impl SupplyTube {
    pub const ALL: [SupplyTube; 8] = [
        SupplyTube::Multilayer,
        SupplyTube::Copper,
        SupplyTube::Pex,
        SupplyTube::Pe,
        SupplyTube::Stainless,
        SupplyTube::PvcPressure,
        SupplyTube::Cpvc,
        SupplyTube::Ppr,
    ];
}

/// How often the fixtures of a building are used: K of the waste water flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrainUse {
    /// A house, offices.
    House,
    /// Flats, a hotel, a school, a hospital, a restaurant.
    #[default]
    Collective,
    /// Public toilets and showers.
    Public,
    Laboratory,
}

impl DrainUse {
    pub fn k(self) -> f64 {
        match self {
            DrainUse::House => 0.5,
            DrainUse::Collective => 0.7,
            DrainUse::Public => 1.0,
            DrainUse::Laboratory => 1.2,
        }
    }
}

/// The share of their base flows that `n` fixtures draw together: 0.8 / √(n − 1), 1 at the most. It is published for more than
/// [`SMALL_GROUP`] fixtures.
pub fn simultaneity(n: usize) -> f64 {
    if n < 2 { 1.0 } else { (0.8 / ((n - 1) as f64).sqrt()).min(1.0) }
}

/// The waste water flow, l/s, of fixtures of `units` in all, the largest of which is `largest`.
pub fn waste_flow_ls(units: f64, largest: f64, usage: DrainUse) -> f64 {
    (usage.k() * units.max(0.0).sqrt()).max(largest)
}

pub(crate) fn tubes(tube: SupplyTube) -> &'static [(f64, f64)] {
    match tube {
        SupplyTube::Multilayer => &MULTILAYER,
        SupplyTube::Copper => &COPPER,
        SupplyTube::Pex => &PEX,
        SupplyTube::Pe => &PE,
        SupplyTube::Stainless => &STAINLESS,
        SupplyTube::PvcPressure => &PVC_PRESSURE,
        SupplyTube::Cpvc => &CPVC,
        SupplyTube::Ppr => &PPR,
    }
}

fn supply_in((od, wall): (f64, f64), flow_ls: f64, water: WaterTemperature) -> Result<PipeSizing> {
    let (inner, flow) = (od - 2.0 * wall, flow_ls * 3.6);
    let gradient = pressure_gradient(flow, inner, SMOOTH_MM, &Water { temperature: water, glycol: None }.fluid())?;
    Ok(PipeSizing { dn_mm: od, inner_mm: inner, velocity_ms: velocity(flow, inner), gradient_pa_m: gradient, governing: PipeGoverning::Minimum })
}

/// The smallest tube that carries `flow_ls` of domestic water within `max_ms`; the largest one, over it, when none does.
pub fn size_supply(flow_ls: f64, water: WaterTemperature, tube: SupplyTube, max_ms: f64) -> Result<PipeSizing> {
    let (flow, limit) = (checked("flow (l/s)", flow_ls, 0.0, 1e5)?, checked("velocity (m/s)", max_ms, 0.1, 10.0)?);
    let mut governing = PipeGoverning::Minimum;
    let mut last = Err(HvacError::BadValue("no tube size".into()));
    for t in tubes(tube) {
        let sized = PipeSizing { governing, ..supply_in(*t, flow, water)? };
        if sized.velocity_ms <= limit {
            return Ok(sized);
        }
        governing = PipeGoverning::Velocity;
        last = Ok(PipeSizing { governing, ..sized });
    }
    last
}

/// What `flow_ls` does in the tube of outer diameter `od_mm` (the closest one made).
pub fn check_supply(flow_ls: f64, od_mm: f64, water: WaterTemperature, tube: SupplyTube) -> Result<PipeSizing> {
    let flow = checked("flow (l/s)", flow_ls, 0.0, 1e5)?;
    let t = closest(tubes(tube), od_mm)?;
    Ok(PipeSizing { dn_mm: od_mm, governing: PipeGoverning::Imposed, ..supply_in(t, flow, water)? })
}

fn closest(tubes: &[(f64, f64)], od_mm: f64) -> Result<(f64, f64)> {
    tubes.iter().min_by(|a, b| (a.0 - od_mm).abs().total_cmp(&(b.0 - od_mm).abs())).copied().ok_or_else(|| HvacError::BadValue("no tube size".into()))
}

/// The velocity, m/s, and the flow, l/s, of a drain of bore `inner_mm` that runs half full at `slope_percent`.
fn half_full(inner_mm: f64, slope_percent: f64) -> (f64, f64) {
    let d = inner_mm / 1000.0;
    let fall = (2.0 * GRAVITY * d * slope_percent / 100.0).sqrt();
    let v = -2.0 * fall * (DRAIN_ROUGHNESS_M / (3.71 * d) + 2.51 * DRAIN_VISCOSITY / (d * fall)).log10();
    (v, 0.5 * std::f64::consts::PI * d * d / 4.0 * v * 1000.0)
}

/// Which part of a drain a pipe is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrainPart {
    /// Close to its fixtures ([`MAX_BRANCH_M`]).
    Branch,
    Collector,
    /// Upright, with more than eleven fixtures on it or not.
    Stack {
        many: bool,
    },
}

fn drains(part: DrainPart, od: f64, inner: f64, flow_ls: f64, slope: f64) -> bool {
    let in_table = |t: &[(f64, f64)]| t.iter().find(|(most, _)| flow_ls <= most + 1e-9).is_some_and(|(_, bore)| inner >= *bore);
    match part {
        DrainPart::Collector => half_full(inner, slope).1 >= flow_ls,
        DrainPart::Branch if flow_ls > 1.5 => drains(DrainPart::Collector, od, inner, flow_ls, slope),
        DrainPart::Branch => in_table(&BRANCHES),
        DrainPart::Stack { many } => in_table(&STACKS) && (!many || od >= 100.0),
    }
}

/// The smallest drain, no smaller than `at_least_mm` across, that takes `flow_ls`; `None` when none is large enough.
pub fn size_drain(flow_ls: f64, part: DrainPart, slope_percent: f64, at_least_mm: f64) -> Result<Option<PipeSizing>> {
    let (flow, slope) = (checked("flow (l/s)", flow_ls, 0.0, 1e5)?, checked("slope (%)", slope_percent, 0.1, 100.0)?);
    Ok(PVC.iter().filter(|(od, _)| *od >= at_least_mm - 1e-6).enumerate().find_map(|(i, (od, wall))| {
        let inner = od - 2.0 * wall;
        let governing = if i == 0 { PipeGoverning::Minimum } else { PipeGoverning::Gradient };
        drains(part, *od, inner, flow, slope).then(|| drain_of(*od, inner, slope, governing))
    }))
}

/// A drain of outer diameter `od_mm`, as it is.
pub fn check_drain(od_mm: f64, slope_percent: f64) -> Result<PipeSizing> {
    let slope = checked("slope (%)", slope_percent, 0.1, 100.0)?;
    let (od, wall) = closest(&PVC, od_mm)?;
    Ok(drain_of(od_mm, od - 2.0 * wall, slope, PipeGoverning::Imposed))
}

fn drain_of(od: f64, inner: f64, slope: f64, governing: PipeGoverning) -> PipeSizing {
    PipeSizing { dn_mm: od, inner_mm: inner, velocity_ms: half_full(inner, slope).0, gradient_pa_m: 0.0, governing }
}

#[cfg(test)]
mod plumbing_tests {
    use super::*;

    #[test]
    fn more_fixtures_draw_a_smaller_share_and_never_need_a_smaller_tube() {
        assert_eq!(simultaneity(1), 1.0);
        let mut last = (0.0, 0.0);
        for n in 1..200 {
            let share = simultaneity(n);
            let flow = 0.2 * n as f64 * share;
            let size = size_supply(flow, WaterTemperature::Cold, SupplyTube::Copper, SUPPLY_VELOCITY_MS).unwrap();
            assert!(size.velocity_ms <= SUPPLY_VELOCITY_MS);
            assert!(n < 3 || flow >= last.0, "{n}: {flow} l/s");
            assert!(size.dn_mm >= last.1 - 1e-9 || n < 6);
            last = (flow, size.dn_mm);
        }
    }

    #[test]
    fn a_half_full_collector_carries_what_the_published_table_gives() {
        // NF DTU 60.11 P2, table 8: DN 100 at 1 cm/m takes 2.5 l/s, at 3 cm/m 4.4 l/s; DN 200 at 1 cm/m 14.2 l/s.
        for (inner, slope, flow) in [(96.0, 1.0, 2.5), (96.0, 3.0, 4.4), (184.0, 1.0, 14.2)] {
            let q = half_full(inner, slope).1;
            assert!((q - flow).abs() < 0.06 * flow, "{inner} mm at {slope} %: {q} l/s for {flow}");
        }
    }

    #[test]
    fn a_drain_grows_with_its_flow_and_what_is_too_much_is_said() {
        for part in [DrainPart::Branch, DrainPart::Collector, DrainPart::Stack { many: false }] {
            let mut last = 0.0;
            for k in 1..=100 {
                let s = size_drain(k as f64 * 0.1, part, 1.0, 0.0).unwrap().unwrap();
                assert!(s.dn_mm >= last, "{part:?} at {k}");
                last = s.dn_mm;
            }
            assert!(size_drain(5000.0, part, 1.0, 0.0).unwrap().is_none());
        }
        assert!(size_drain(0.3, DrainPart::Stack { many: true }, 1.0, 0.0).unwrap().unwrap().dn_mm >= 100.0);
        assert!(size_drain(f64::NAN, DrainPart::Branch, 1.0, 0.0).is_err());
    }
}
