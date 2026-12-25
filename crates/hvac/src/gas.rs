//! Gas in pipes: natural gas and propane at the low pressure of the appliances, and compressed air. The loss is that of Darcy-Weisbach like every other
//! network's, in the gas as it is in the pipe; what limits the size is the pressure lost up to the last appliance.
//!
//! docs/fork/gaz-air-comprime.md names where the values come from and which are to be confirmed.

use serde::{Deserialize, Serialize};

use crate::pipe::{check_pipe, size_pipe};
use crate::{Air, PipeCriteria, PipeMaterial, PipeSizing, Result, checked};

/// The heat in a kilogram of natural gas of type H, MJ (net): what gives its density from its heating value.
const NATURAL_MJ_KG: f64 = 49.6;
/// Net heating value of propane, kWh/m³ (0 °C, 1 atm), and its density there, kg/m³ (its molar mass over the molar volume).
const PROPANE_KWH_M3: f64 = 23.7;
const PROPANE_DENSITY: f64 = 1.97;
/// Dynamic viscosity, Pa·s: usual values, to be confirmed. The loss changes little with them.
const NATURAL_VISCOSITY: f64 = 1.1e-5;
const PROPANE_VISCOSITY: f64 = 0.8e-5;
/// How much a cubic metre at 0 °C is denser than the gas in a pipe at 15 °C.
const PIPE_TO_NORMAL: f64 = 273.15 / 288.15;
const ATMOSPHERE_BAR: f64 = 1.013;
/// The velocity compressed air is sized for, m/s.
const AIR_VELOCITY_MS: f64 = 6.0;

/// What the gas networks are sized with.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GasLimits {
    /// The most the gas may lose from the meter to the last appliance, mbar (to be confirmed in the rules that apply).
    pub gas_loss_mbar: f64,
    /// Net heating value of the natural gas, kWh/m³ (0 °C, 1 atm): the lowest of type H, which asks for the most gas.
    pub natural_kwh_m3: f64,
    /// The pressure of the compressed air above the atmosphere, bar, and the most it may lose, mbar.
    pub air_bar: f64,
    pub air_loss_mbar: f64,
}

impl Default for GasLimits {
    fn default() -> Self {
        GasLimits { gas_loss_mbar: 1.0, natural_kwh_m3: 9.5, air_bar: 7.0, air_loss_mbar: 100.0 }
    }
}

impl GasLimits {
    pub fn checked(self) -> Result<GasLimits> {
        checked("pressure loss allowed for the gas (mbar)", self.gas_loss_mbar, 0.01, 1000.0)?;
        checked("heating value of the gas (kWh/m³)", self.natural_kwh_m3, 1.0, 50.0)?;
        checked("pressure of the compressed air (bar)", self.air_bar, 0.1, 50.0)?;
        checked("pressure loss allowed for the compressed air (mbar)", self.air_loss_mbar, 0.1, 10_000.0)?;
        Ok(self)
    }

    /// Natural gas; the load of its pipes is the heat input of the appliances, kW.
    pub fn natural(&self) -> GasLine {
        self.fuel(self.natural_kwh_m3, self.natural_kwh_m3 * 3.6 / NATURAL_MJ_KG, NATURAL_VISCOSITY)
    }

    pub fn propane(&self) -> GasLine {
        self.fuel(PROPANE_KWH_M3, PROPANE_DENSITY, PROPANE_VISCOSITY)
    }

    fn fuel(&self, kwh_m3: f64, normal_density: f64, viscosity: f64) -> GasLine {
        let density = normal_density * PIPE_TO_NORMAL;
        GasLine {
            m3_per_load: 1.0 / kwh_m3,
            squeezed: PIPE_TO_NORMAL,
            fluid: Air { density, kinematic_viscosity: viscosity / density },
            max_velocity_ms: None,
            max_loss_pa: self.gas_loss_mbar * 100.0,
        }
    }

    /// Compressed air; the load of its pipes is the free air the tools draw, m³/h.
    pub fn compressed_air(&self) -> GasLine {
        let squeezed = (self.air_bar + ATMOSPHERE_BAR) / ATMOSPHERE_BAR;
        let free = Air::default();
        GasLine {
            m3_per_load: 1.0,
            squeezed,
            fluid: Air { density: free.density * squeezed, kinematic_viscosity: free.kinematic_viscosity / squeezed },
            max_velocity_ms: Some(AIR_VELOCITY_MS),
            max_loss_pa: self.air_loss_mbar * 100.0,
        }
    }
}

/// A gas as it runs in the pipes of a network.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasLine {
    /// Cubic metres an hour, as they are counted, for one unit of load.
    m3_per_load: f64,
    /// How many of the cubic metres counted are in one of the pipe.
    squeezed: f64,
    /// The gas in the pipe.
    pub fluid: Air,
    /// `None`: the loss alone limits the size.
    pub max_velocity_ms: Option<f64>,
    /// The most that may be lost from the source to the last end, Pa.
    pub max_loss_pa: f64,
}

impl GasLine {
    /// The flow of `load`, m³/h as they are counted: at 0 °C for a fuel, of free air for compressed air.
    pub fn flow_m3h(&self, load: f64) -> f64 {
        load * self.m3_per_load
    }

    /// The flow in the pipe, m³/h.
    pub fn in_pipe_m3h(&self, flow_m3h: f64) -> f64 {
        flow_m3h / self.squeezed
    }

    /// What `flow_m3h` does in the pipe of nominal size closest to `dn_mm`.
    pub fn check(&self, flow_m3h: f64, dn_mm: f64, material: PipeMaterial) -> Result<PipeSizing> {
        check_pipe(self.in_pipe_m3h(flow_m3h), dn_mm, &self.fluid, material)
    }

    /// The smallest pipe that carries `flow_m3h` and loses no more a metre than `criteria` allow, within the velocity they give or the gas has.
    pub fn size(&self, flow_m3h: f64, criteria: &PipeCriteria) -> Result<PipeSizing> {
        let limit = criteria.max_velocity_ms.or(self.max_velocity_ms).unwrap_or(f64::INFINITY);
        size_pipe(self.in_pipe_m3h(flow_m3h), &self.fluid, criteria, |_| limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The linear formula of Renouard for low pressures, mbar for a metre: 25 078 G Q^1.82 / D^4.82 (published by the Uruguayan ministry of energy).
    #[test]
    fn natural_gas_loses_what_the_formula_of_the_trade_says() {
        let line = GasLimits::default().natural();
        for (kw, dn) in [(24.0, 16.0), (35.0, 22.0), (70.0, 28.0)] {
            let flow = line.flow_m3h(kw);
            let s = line.check(flow, dn, PipeMaterial::Copper).unwrap();
            let density = line.fluid.density / (1.293 * PIPE_TO_NORMAL);
            let renouard = 100.0 * 25_078.0 * density * flow.powf(1.82) / s.inner_mm.powf(4.82);
            assert!((0.7..1.3).contains(&(s.gradient_pa_m / renouard)), "{kw} kW: {} and {renouard} Pa/m", s.gradient_pa_m);
        }
    }

    /// 450 q^1.85 / (d^5 p): bar for a metre, q the free air in l/s, d in mm, p the absolute pressure in bar.
    #[test]
    fn compressed_air_loses_what_the_formula_of_the_trade_says() {
        let line = GasLimits::default().compressed_air();
        for (litres, dn) in [(20.0_f64, 32.0), (80.0, 50.0)] {
            let s = line.check(litres * 3.6, dn, PipeMaterial::Steel).unwrap();
            let trade = 1e5 * 450.0 * litres.powf(1.85) / (s.inner_mm.powi(5) * 8.013);
            assert!((0.6..1.4).contains(&(s.gradient_pa_m / trade)), "{litres} l/s: {} and {trade} Pa/m", s.gradient_pa_m);
        }
    }

    #[test]
    fn a_higher_pressure_takes_a_smaller_pipe_and_propane_less_gas() {
        let at = |bar: f64| GasLimits { air_bar: bar, ..GasLimits::default() }.compressed_air();
        let dn = |l: GasLine| l.size(300.0, &PipeCriteria { max_gradient_pa_m: 100.0, ..PipeCriteria::default() }).unwrap().dn_mm;
        assert!(dn(at(10.0)) < dn(at(1.0)));
        let limits = GasLimits::default();
        assert!(limits.propane().flow_m3h(24.0) < limits.natural().flow_m3h(24.0));
        assert!(GasLimits { air_bar: f64::NAN, ..limits }.checked().is_err());
    }
}
