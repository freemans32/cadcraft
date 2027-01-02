//! The expansion vessel of a closed heating or chilled water circuit, with a membrane.
//!
//! Vn = (e · Va + Vv) / (1 − Pa / Pe), in absolute pressures: the water that swells and the reserve, over the share of the vessel the gas
//! gives up between its first pressure and the last one the safety valve leaves. The margins (0.3 bar above the height of water, 0.5 bar or
//! 10 % under the valve, a reserve of 0.5 % and 3 litres at the least) are those published by the makers and by the Belgian building
//! research centre; docs/fork/references-normes.md names them.

use crate::{Glycol, GlycolKind, HvacError, Result, checked};

/// The pressure of a metre of a fluid of 1000 kg/m³, bar.
const BAR_PER_M: f64 = 0.0981;

/// The least a cold circuit is filled to, bar.
const LEAST_FILL_BAR: f64 = 1.0;

/// What the vessel is worked out from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VesselAsk {
    /// The water of the whole circuit, l.
    pub water_l: f64,
    pub glycol: Option<Glycol>,
    /// The coldest (when it is filled) and the hottest the water gets, °C.
    pub coldest_c: f64,
    pub hottest_c: f64,
    /// The height of the highest point of the circuit above the vessel, m.
    pub height_m: f64,
    /// The pressure the safety valve opens at, bar.
    pub valve_bar: f64,
}

/// An expansion vessel; the pressures are read on a gauge, bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vessel {
    /// How much the water swells, as a share of itself, and in litres.
    pub expansion: f64,
    pub swells_l: f64,
    pub reserve_l: f64,
    /// The smallest nominal volume that does, l.
    pub volume_l: f64,
    /// What the gas is inflated to before the vessel is connected, and what the cold circuit is filled to.
    pub gas_bar: f64,
    pub fill_bar: f64,
    pub last_bar: f64,
}

/// The share by which the water of a circuit swells from `coldest_c` to `hottest_c`.
pub fn water_expansion(glycol: Option<Glycol>, coldest_c: f64, hottest_c: f64) -> Result<f64> {
    let g = glycol.unwrap_or(Glycol { kind: GlycolKind::Propylene, percent: 0.0 }).checked()?;
    // The data of the mixtures stop at 100 °C.
    let (cold, hot) = (checked("coldest water (°C)", coldest_c, -40.0, 100.0)?, checked("hottest water (°C)", hottest_c, -40.0, 100.0)?);
    if hot <= cold {
        return Err(HvacError::BadValue("the hottest water is not hotter than the coldest".into()));
    }
    Ok((g.density(cold) / g.density(hot) - 1.0).max(0.0))
}

pub fn expansion_vessel(ask: &VesselAsk) -> Result<Vessel> {
    let water = checked("water of the circuit (l)", ask.water_l, 0.0, 1e7)?;
    let height = checked("height above the vessel (m)", ask.height_m, 0.0, 500.0)?;
    let valve = checked("safety valve (bar)", ask.valve_bar, 0.5, 100.0)?;
    let expansion = water_expansion(ask.glycol, ask.coldest_c, ask.hottest_c)?;
    // A mixture is heavier than water.
    let density = ask.glycol.unwrap_or(Glycol { kind: GlycolKind::Propylene, percent: 0.0 }).checked()?.density(ask.coldest_c);
    vessel_for(expansion, water, height * BAR_PER_M * density / 1000.0, valve)
}

fn vessel_for(expansion: f64, water_l: f64, static_bar: f64, valve_bar: f64) -> Result<Vessel> {
    let mut gas_bar = static_bar + 0.3;
    let last_bar = valve_bar - (valve_bar * 0.1).max(0.5);
    let least = (gas_bar + 0.2).max(LEAST_FILL_BAR);
    if last_bar <= least {
        return Err(HvacError::BadValue(format!(
            "a safety valve of {valve_bar:.1} bar is too low for this height of water: the circuit is filled at {least:.1} bar"
        )));
    }
    let (swells_l, reserve_l) = (expansion * water_l, (0.005 * water_l).max(3.0));
    let mut volume_l = (swells_l + reserve_l) / (1.0 - (gas_bar + 1.0) / (last_bar + 1.0));
    // Filled cold, the vessel holds its reserve and no more: what is over it would take the room of the water that swells.
    let mut fill_bar = (gas_bar + 1.0) / (1.0 - reserve_l / volume_l) - 1.0;
    if fill_bar < LEAST_FILL_BAR {
        // A low building: filled to the least, the gas follows.
        fill_bar = LEAST_FILL_BAR;
        volume_l = swells_l / (1.0 - (fill_bar + 1.0) / (last_bar + 1.0)) + reserve_l;
        gas_bar = (fill_bar + 1.0) * (1.0 - reserve_l / volume_l) - 1.0;
    }
    Ok(Vessel { expansion, swells_l, reserve_l, volume_l, gas_bar, fill_bar, last_bar })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worked example of a maker's published guide: 1000 l, 5.029 % of expansion, 2.3 bar of water, a valve of 4 bar: 276.45 l, inflated
    /// to 2.6 bar; and its table of expansions from 10 °C.
    #[test]
    fn the_published_example_and_table_are_found_again() {
        let v = vessel_for(0.05029, 1000.0, 2.3, 4.0).unwrap();
        assert!((v.volume_l - 276.45).abs() < 0.01 && (v.gas_bar - 2.6).abs() < 1e-9, "{v:?}");
        for (t, percent) in [(40.0, 0.8), (60.0, 1.7), (80.0, 2.9), (90.0, 3.6)] {
            assert!((water_expansion(None, 10.0, t).unwrap() * 100.0 - percent).abs() < 0.1, "{t}");
        }
    }

    #[test]
    fn filled_cold_the_vessel_keeps_the_room_the_water_swells_into() {
        for height_m in [0.0, 5.0, 12.0, 18.0] {
            let ask = VesselAsk { water_l: 800.0, glycol: None, coldest_c: 10.0, hottest_c: 80.0, height_m, valve_bar: 3.0 };
            let v = expansion_vessel(&ask).unwrap();
            // The gas at each pressure, in litres: what it gives up between the two is what swells.
            let gas = |bar: f64| v.volume_l * (v.gas_bar + 1.0) / (bar + 1.0);
            assert!((gas(v.fill_bar) - gas(v.last_bar) - v.swells_l).abs() < 1e-6, "{height_m}: {v:?}");
            assert!((v.volume_l - gas(v.fill_bar) - v.reserve_l).abs() < 1e-6 && v.gas_bar < v.fill_bar, "{height_m}: {v:?}");
            let glycol = Some(Glycol { kind: GlycolKind::Propylene, percent: 40.0 });
            assert!(height_m < 12.0 || expansion_vessel(&VesselAsk { glycol, ..ask }).unwrap().gas_bar > v.gas_bar, "heavier");
        }
    }

    #[test]
    fn a_valve_too_low_for_the_building_is_refused() {
        let ask = VesselAsk { water_l: 500.0, glycol: None, coldest_c: 10.0, hottest_c: 80.0, height_m: 10.0, valve_bar: 3.0 };
        assert!(expansion_vessel(&ask).is_ok());
        assert!(expansion_vessel(&VesselAsk { height_m: 25.0, ..ask }).is_err());
        assert!(expansion_vessel(&VesselAsk { hottest_c: 5.0, ..ask }).is_err());
    }
}
