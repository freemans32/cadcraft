//! The parameters of the water side of an indoor unit (a fan coil), for EQUIPMENTADD and EQUIPMENTEDIT.

use cadcraft_doc::{EquipmentParams, WaterCoil};
use serde_json::Value;

use super::bad;
use super::equipment::{clearable, number};
use crate::Result;

const KEYS: [&str; 7] = ["coldWater", "hotWater", "waterDn", "hotDn", "drainDn", "waterLoss", "hotLoss"];

/// "7/12": a flow and a return, °C.
fn regime(cmd: &str, p: &Value, key: &str) -> Result<Option<[f64; 2]>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let two = |t: &str| {
        let (a, b) = t.split_once('/')?;
        let n = |x: &str| x.trim().replace(',', ".").parse::<f64>().ok();
        Some([n(a)?, n(b)?])
    };
    v.as_str().and_then(two).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a flow and a return in °C: 7/12")))
}

pub(super) fn apply(cmd: &'static str, p: &Value, e: &mut EquipmentParams) -> Result<()> {
    if let Some(n) = number(cmd, p, "pipes")? {
        let four = match n {
            0.0 => None,
            2.0 => Some(false),
            4.0 => Some(true),
            _ => return Err(bad(cmd, "`pipes` is 0 (refrigerant), 2 or 4")),
        };
        if four.is_some() && !e.kind.takes_water() {
            return Err(bad(cmd, "`pipes` is for a cassette, a ducted, a wall, a ceiling or a floor unit"));
        }
        let now = e.water.unwrap_or_else(|| WaterCoil::new(false, e.capacity_kw.unwrap_or(0.0)));
        e.water = four.map(|four_pipes| WaterCoil { four_pipes, ..now });
    }
    if !e.kind.takes_water() {
        e.water = None;
    }
    if KEYS.iter().all(|k| p.get(*k).is_none()) {
        return Ok(());
    }
    let Some(c) = &mut e.water else { return Err(bad(cmd, "the unit is not a fan coil: give it `pipes` 2 or 4")) };
    if let Some(t) = regime(cmd, p, "coldWater")? {
        c.cold_c = t;
    }
    if let Some(t) = regime(cmd, p, "hotWater")? {
        c.hot_c = t;
    }
    for (key, slot) in [("waterDn", &mut c.dn_mm), ("hotDn", &mut c.hot_dn_mm), ("drainDn", &mut c.drain_mm)] {
        if let Some(v) = number(cmd, p, key)? {
            *slot = v;
        }
    }
    for (key, slot) in [("waterLoss", &mut c.loss_kpa), ("hotLoss", &mut c.hot_loss_kpa)] {
        if let Some(v) = clearable(cmd, p, key)? {
            *slot = v;
        }
    }
    Ok(())
}
