//! Heated floors, tubes in a screed: what a square metre gives for a spacing and a water, and what a loop of tube loses.
//!
//! The output is `KH × ΔθH`, the form of the type A floors of NF EN 1264-2: the screed over the tubes, the covering, the spacing and the tube's diameter.
//! The standard itself was not read: the factors were checked against the design tables a tube maker publishes (40 W/m² for 12 K at a spacing of 150 mm under
//! a covering of 0.10 m²·K/W, a 16 mm tube).

use serde::{Deserialize, Serialize};

use crate::{Air, Result, WaterTemperature, checked, friction::pressure_gradient, pipe::water_flow_m3h, velocity};

/// The highest mean temperature of the floor where people stay, °C, for a room at 20 °C: 9 K over the room's.
const SURFACE_RISE_K: f64 = 9.0;
/// Between the room and the floor, W/(m²·K), and the screed the factors are given for, m and W/(m·K).
const ALPHA: f64 = 10.8;
const SCREED_M: f64 = 0.045;
/// The walls of a plastic tube are smooth, mm.
const TUBE_ROUGHNESS_MM: f64 = 0.007;

/// A heated floor: what is over the tubes, and the tubes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FloorBuild {
    /// The thermal resistance of the covering, m²·K/W: about 0.01 for tiles, 0.10 for parquet, 0.15 at the most.
    pub covering_r: f64,
    /// The conductivity of the screed, W/(m·K).
    pub screed_lambda: f64,
    /// The tube's outer diameter and the thickness of its wall, mm.
    pub tube_mm: f64,
    pub wall_mm: f64,
}

impl Default for FloorBuild {
    fn default() -> Self {
        FloorBuild { covering_r: 0.02, screed_lambda: 1.2, tube_mm: 16.0, wall_mm: 1.5 }
    }
}

impl FloorBuild {
    pub fn check(&self) -> Result<()> {
        checked("resistance of the floor covering (m²·K/W)", self.covering_r, 0.0, 0.15)?;
        checked("conductivity of the screed (W/(m·K))", self.screed_lambda, 0.3, 3.0)?;
        checked("tube diameter (mm)", self.tube_mm, 10.0, 32.0)?;
        checked("thickness of the tube (mm)", self.wall_mm, 0.5, self.tube_mm / 4.0)?;
        Ok(())
    }

    /// What a square metre gives, W, with tubes `pitch_mm` apart and water going in at `flow_c` and out at `return_c`, in a room at `inside_c`: never
    /// more than the warmest floor allowed gives. 0 when the water is no warmer than the room.
    pub fn output_w_m2(&self, pitch_mm: f64, flow_c: f64, return_c: f64, inside_c: f64) -> Result<f64> {
        self.check()?;
        let t = checked("spacing (mm)", pitch_mm, 50.0, 375.0)? / 1000.0;
        let (a, b) = (flow_c - inside_c, return_c - inside_c);
        if !(a.is_finite() && b.is_finite()) || a <= 0.0 || b <= 0.0 {
            return Ok(0.0);
        }
        let over = if (a - b).abs() < 1e-6 { a } else { (a - b) / (a / b).ln() };
        let r = self.covering_r;
        let covering = (1.0 / ALPHA + SCREED_M) / (1.0 / ALPHA + SCREED_M / self.screed_lambda + r);
        let spacing = table(r, &[(0.0, 1.23), (0.05, 1.188), (0.10, 1.156), (0.15, 1.134)]).powf(1.0 - t / 0.075);
        let diameter = table(t, &[(0.05, 1.013), (0.10, 1.025), (0.15, 1.034), (0.20, 1.040), (0.30, 1.049), (0.375, 1.051)])
            .powf(250.0 * (self.tube_mm / 1000.0 - 0.020));
        Ok((6.7 * covering * spacing * diameter * over).min(8.92 * SURFACE_RISE_K.powf(1.1)))
    }

    /// A loop of `length_m` of this tube that brings `power_w`, the water losing `delta_k` in it.
    pub fn hydraulics(&self, power_w: f64, delta_k: f64, length_m: f64) -> Result<LoopFlow> {
        self.check()?;
        let flow = water_flow_m3h(power_w / 1000.0, delta_k)?;
        let inner = self.tube_mm - 2.0 * self.wall_mm;
        let water: Air = WaterTemperature::Mixed.fluid();
        let loss = pressure_gradient(flow, inner, TUBE_ROUGHNESS_MM, &water)? * checked("length (m)", length_m, 0.0, 10_000.0)?;
        Ok(LoopFlow { flow_l_min: flow * 1000.0 / 60.0, velocity_ms: velocity(flow, inner), loss_kpa: loss / 1000.0 })
    }
}

/// The value of a table at `x`, between two of its lines when it falls there.
fn table(x: f64, lines: &[(f64, f64)]) -> f64 {
    let after = lines.iter().position(|(a, _)| x <= *a).unwrap_or(lines.len());
    match (after.checked_sub(1).and_then(|k| lines.get(k)), lines.get(after)) {
        (Some((x0, y0)), Some((x1, y1))) => y0 + (y1 - y0) * (x - x0) / (x1 - x0),
        (Some((_, y)), None) | (None, Some((_, y))) => *y,
        (None, None) => 1.0,
    }
}

/// The water of a loop: its flow, its speed and what it loses along the tube, the manifold's valves not counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopFlow {
    pub flow_l_min: f64,
    pub velocity_ms: f64,
    pub loss_kpa: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_floor_gives_what_a_published_design_table_says_and_no_more_than_its_surface_allows() {
        let f = FloorBuild { covering_r: 0.10, ..FloorBuild::default() };
        // 12 K between the water and the room.
        let q = f.output_w_m2(150.0, 32.01, 31.99, 20.0).unwrap();
        assert!((q - 40.0).abs() < 2.0, "{q} W/m²");
        let at = |f: &FloorBuild, pitch: f64, water: f64| f.output_w_m2(pitch, water, water - 5.0, 20.0).unwrap();
        assert!(at(&f, 100.0, 35.0) > at(&f, 200.0, 35.0) && at(&FloorBuild::default(), 150.0, 35.0) > at(&f, 150.0, 35.0));
        assert!(at(&f, 100.0, 80.0) == at(&f, 100.0, 90.0), "the surface has its limit");
        assert_eq!(at(&f, 100.0, 19.0), 0.0);
    }
}
