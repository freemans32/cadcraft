//! Water with glycol: what keeps an outdoor circuit from freezing makes it heavier, thicker and a poorer carrier of heat.
//!
//! Density, viscosity, specific heat and freezing point: the polynomials of Å. Melinder, Properties of Secondary Working Fluids for Indirect
//! Systems, International Institute of Refrigeration, 2010, as published in the CoolProp project (MIT licence), in the temperature and in the
//! share of glycol by mass, 0 to 60 %.

use serde::{Deserialize, Serialize};

use crate::{Air, Result, WaterTemperature, checked};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GlycolKind {
    /// Propylene glycol (MPG): the one to use where drinking water is near.
    Propylene,
    /// Ethylene glycol (MEG): poisonous.
    Ethylene,
}

/// The glycol of a water network.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Glycol {
    pub kind: GlycolKind,
    /// Its share of the mixture, % by mass.
    pub percent: f64,
}

/// The polynomials of a mixture: rows by power of the temperature less `t0` (K), columns by power of the share less `x0`.
struct Mixture {
    t0: f64,
    x0: f64,
    density: [[f64; 6]; 4],
    /// Of the natural logarithm of the viscosity, Pa.s.
    viscosity: [[f64; 6]; 4],
    specific_heat: [[f64; 6]; 4],
    /// The freezing point, K, by power of the share alone.
    freezing: [f64; 6],
}

const PROPYLENE: Mixture = Mixture {
    t0: 305.8583,
    x0: 0.307031,
    density: [
        [1018.0, 76.04, -24.98, -155.0, -113.1, 234.2],
        [-0.5406, -0.945, 0.27, 2.829, -2.221, 0.0],
        [-0.002666, 0.005541, -0.004018, -0.007175, 0.0, 0.0],
        [1.347e-05, -1.343e-05, 3.376e-05, 0.0, 0.0, 0.0],
    ],
    viscosity: [
        [-6.224055, 3.328, 0.5453, -3.9, -1.587, 35.64],
        [-0.03045, -0.03984, -0.00086, 0.1054, 0.04475, 0.0],
        [0.0002525, 0.0004332, -0.0001593, -0.001589, 0.0, 0.0],
        [-1.399e-06, -1.86e-06, -4.465e-07, 0.0, 0.0, 0.0],
    ],
    specific_heat: [
        [3882.0, -1304.0, -1598.0, 353.9, 5000.0, -4959.0],
        [2.699, 5.07, 0.9534, 31.02, -71.35, 0.0],
        [-0.001659, -0.004752, 0.1167, -0.295, 0.0, 0.0],
        [-1.032e-05, 0.0001522, -0.000487, 0.0, 0.0, 0.0],
    ],
    freezing: [259.9, -66.31, -109.4, -228.3, -340.9, 146.5],
};

const ETHYLENE: Mixture = Mixture {
    t0: 304.878,
    x0: 0.308462,
    density: [
        [1034.0, 131.1, 0.749, -106.2, -96.23, 489.1],
        [-0.4781, -0.6876, 0.7855, 1.229, -7.211, 0.0],
        [-0.002692, 0.004805, -0.003995, -0.01153, 0.0, 0.0],
        [4.725e-06, 1.69e-06, 4.982e-05, 0.0, 0.0, 0.0],
    ],
    viscosity: [
        [-6.437255, 2.471, 0.03328, 1.659, 3.089, -18.65],
        [-0.0255, -0.01171, 0.01086, 0.003157, 0.01831, 0.0],
        [0.0001782, 0.0001052, 0.0001051, 0.0004063, 0.0, 0.0],
        [-7.669e-07, -1.634e-06, -6.475e-06, 0.0, 0.0, 0.0],
    ],
    specific_heat: [
        [3737.0, -1799.0, -993.3, 2610.0, 1537.0, -16180.0],
        [2.93, 10.46, 3.516, -1.189, -42.72, 0.0],
        [-0.004675, -0.04147, 0.05109, -0.1643, 0.0, 0.0],
        [-1.389e-05, 1.847e-05, -0.0007138, 0.0, 0.0, 0.0],
    ],
    freezing: [257.9, -80.8, -133.4, -72.93, 100.6, 11.4],
};

/// Σ c[i] · x^i.
fn poly(c: &[f64], x: f64) -> f64 {
    c.iter().rev().fold(0.0, |s, k| s * x + k)
}

impl Glycol {
    pub fn checked(self) -> Result<Glycol> {
        checked("glycol (% by mass)", self.percent, 0.0, 60.0)?;
        Ok(self)
    }

    fn mixture(self) -> &'static Mixture {
        match self.kind {
            GlycolKind::Propylene => &PROPYLENE,
            GlycolKind::Ethylene => &ETHYLENE,
        }
    }

    fn at(self, of: impl Fn(&'static Mixture) -> &'static [[f64; 6]; 4], t_c: f64) -> f64 {
        let m = self.mixture();
        let (t, x) = (t_c + 273.15 - m.t0, self.percent / 100.0 - m.x0);
        of(m).iter().rev().fold(0.0, |s, row| s * t + poly(row, x))
    }

    /// Its density at `t_c` °C, kg/m³.
    pub(crate) fn density(self, t_c: f64) -> f64 {
        self.at(|m| &m.density, t_c)
    }

    /// The mixture at `t_c` °C as a fluid.
    fn fluid(self, t_c: f64) -> Air {
        let density = self.density(t_c);
        Air { density, kinematic_viscosity: self.at(|m| &m.viscosity, t_c).exp() / density }
    }

    /// The heat a cubic metre of the mixture carries per kelvin at `t_c` °C, J/(m³.K).
    fn volumetric_heat(self, t_c: f64) -> f64 {
        self.density(t_c) * self.at(|m| &m.specific_heat, t_c)
    }

    /// The temperature the mixture starts to freeze at, °C.
    pub fn freezes_c(self) -> f64 {
        let m = self.mixture();
        poly(&m.freezing, self.percent / 100.0 - m.x0) - 273.15
    }
}

/// What runs in a water network: water at its temperature, with glycol or without.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    pub temperature: WaterTemperature,
    pub glycol: Option<Glycol>,
}

impl From<WaterTemperature> for Water {
    fn from(temperature: WaterTemperature) -> Self {
        Water { temperature, glycol: None }
    }
}

impl Water {
    /// The glycol there is: none at 0 %.
    fn mixed(self) -> Option<(Glycol, f64)> {
        let t_c = match self.temperature {
            WaterTemperature::Cold => 10.0,
            WaterTemperature::Mixed => 30.0,
            WaterTemperature::Hot => 70.0,
        };
        self.glycol.filter(|g| g.percent > 0.0).map(|g| (g, t_c))
    }

    /// Its density and viscosity.
    pub fn fluid(self) -> Air {
        self.mixed().map_or_else(|| self.temperature.fluid(), |(g, t)| g.fluid(t))
    }

    /// The flow, m³/h, that carries `load_kw` for a temperature difference of `delta_t_k`: more with glycol, which carries less heat.
    pub fn flow_m3h(self, load_kw: f64, delta_t_k: f64) -> Result<f64> {
        let flow = crate::water_flow_m3h(load_kw, delta_t_k)?;
        Ok(self.mixed().map_or(flow, |(g, t)| flow * crate::pipe::WATER_VOLUMETRIC_HEAT / g.volumetric_heat(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PipeCriteria, check_water_pipe};

    /// The two ends of the data meet: the mixture without glycol is the water of the other tables, which come from elsewhere.
    #[test]
    fn a_mixture_without_glycol_is_water() {
        for kind in [GlycolKind::Propylene, GlycolKind::Ethylene] {
            let none = Glycol { kind, percent: 0.0 };
            for (t, water) in [(10.0, WaterTemperature::Cold), (30.0, WaterTemperature::Mixed), (70.0, WaterTemperature::Hot)] {
                let (a, b) = (none.fluid(t), water.fluid());
                assert!(
                    (a.density / b.density - 1.0).abs() < 0.01 && (a.kinematic_viscosity / b.kinematic_viscosity - 1.0).abs() < 0.03,
                    "{kind:?} {t}"
                );
                assert!((none.volumetric_heat(t) / crate::pipe::WATER_VOLUMETRIC_HEAT - 1.0).abs() < 0.03);
            }
            assert!(none.freezes_c().abs() < 0.1);
        }
    }

    #[test]
    fn more_glycol_freezes_later_and_costs_flow_and_pressure() {
        for kind in [GlycolKind::Propylene, GlycolKind::Ethylene] {
            for temperature in [WaterTemperature::Cold, WaterTemperature::Mixed, WaterTemperature::Hot] {
                // A pipe wide enough for the flow to stay turbulent: where a thick mixture turns laminar, the loss drops.
                let mut last: Option<(f64, f64, f64)> = None;
                for percent in [0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
                    let g = Glycol { kind, percent };
                    let water = Water { temperature, glycol: Some(g) };
                    let flow = water.flow_m3h(100.0, 5.0).unwrap();
                    let now = (-g.freezes_c(), flow, check_water_pipe(flow, 80.0, water, &PipeCriteria::default()).unwrap().gradient_pa_m);
                    if let Some(l) = last {
                        // At 10 % the heavier mixture may make up for its lesser heat: the flow is then that of water, give or take 1 %.
                        assert!(now.0 > l.0 && now.1 > l.1 * 0.99 && now.2 > l.2, "{kind:?} {temperature:?} {percent}: {now:?} after {l:?}");
                    }
                    last = Some(now);
                }
            }
        }
    }
}
