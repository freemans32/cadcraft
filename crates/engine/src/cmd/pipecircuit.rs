//! PIPECIRCUIT: the water circuits, supply and return together: the loop that loses the most, against the head of the circulator, the water
//! there is, and the expansion vessel. The drawing is not changed.

use cadcraft_doc::{CircuitPump, PipeService, WaterCircuit};
use cadcraft_hvac::{Vessel, VesselAsk, expansion_vessel};
use serde_json::{Value, json};

use super::CommandSpec;
use super::pipe::{glycol_json, number, sizing_param};
use crate::{EngineError, Result, Session};

/// The valve most heating circuits have, bar, when none is given.
const VALVE_BAR: f64 = 3.0;
/// The water a circuit is filled with, °C, when nothing says how cold it gets.
const COLDEST_C: f64 = 10.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new("pipecircuit", "Water Circuits", run).report_only().menu(&["Draw", "HVAC", "Water Circuits"]).params(
        "{+ the sizing settings of pipesize; staticHeight? (m, from the vessel to the highest point: no vessel is worked out without it), safetyValve? (bar, default 3), \
         coldest? (°C, default 10) and hottest? (°C, default 80, 40 for chilled water), otherWater? (l, what the generator and the devices hold)} \
         → {circuits: [{service, network, loadKw, flowM3h, lossKpa (the whole loop), supplyKpa, returnKpa, devicesKpa, worst (the supply pipe that ends at its device), returnSupposed, \
         unmatched: [handle], noDeviceLoss: [handle], noSourceLoss, pumps: [{handle, name, needsM3h, flowM3h, headKpa, state: enough|short|unknown}], pipeWaterL, waterL, glycol, coldest, hottest, \
         vessel: null | {volumeL, swellsL, reserveL, gasBar, fillBar, lastBar} | {error}, vesselDrawn: null | {handle, volumeL, state}}], supposed: [the settings nobody gave]}: \
         each device is followed there and back, so a reversed return is judged on its real loop; the drawing is not changed",
    )]
}

/// Whether a circulator does: it has the head of the loop and the flow it needs.
fn state(pump: &CircuitPump, loss_kpa: f64) -> &'static str {
    match (pump.head_kpa, pump.flow_m3h) {
        (Some(h), _) if h < loss_kpa => "short",
        // A hundredth: what the flow was rounded by when it was typed.
        (_, Some(f)) if f < pump.needs_m3h * 0.99 => "short",
        (Some(_), Some(_)) => "enough",
        _ => "unknown",
    }
}

fn vessel_json(v: &Vessel) -> Value {
    json!({
        "volumeL": v.volume_l, "swellsL": v.swells_l, "reserveL": v.reserve_l, "expansionPercent": v.expansion * 100.0,
        "gasBar": v.gas_bar, "fillBar": v.fill_bar, "lastBar": v.last_bar,
    })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipecircuit";
    let sizing = sizing_param(CMD, p)?;
    let (height, valve) = (number(CMD, p, "staticHeight", 0.0)?, number(CMD, p, "safetyValve", 0.5)?);
    let (coldest, hottest) = (number(CMD, p, "coldest", -40.0)?, number(CMD, p, "hottest", -40.0)?);
    let other_water = number(CMD, p, "otherWater", 0.0)?;
    let circuits = s.doc()?.water_circuits(&sizing).map_err(|e| EngineError::Other(e.to_string()))?;
    let one = |c: &WaterCircuit| {
        let hot = hottest.unwrap_or(if c.service == PipeService::ChilledWater { 40.0 } else { 80.0 });
        let cold = coldest.unwrap_or(COLDEST_C);
        let water_l = c.water_l + other_water.unwrap_or(0.0);
        let vessel = height.map(|height_m| {
            expansion_vessel(&VesselAsk {
                water_l,
                glycol: c.glycol,
                coldest_c: cold,
                hottest_c: hot,
                height_m,
                valve_bar: valve.unwrap_or(VALVE_BAR),
            })
        });
        let needs = vessel.as_ref().and_then(|v| v.as_ref().ok()).map(|v| v.volume_l);
        let drawn = c.vessel.map(|(h, l)| {
            let state = l.zip(needs).map_or("unknown", |(have, need)| if have < need { "short" } else { "enough" });
            json!({ "handle": h.hex(), "volumeL": l, "state": state })
        });
        // Two circulators share the loop in a way the drawing does not say.
        let alone = c.pumps.len() == 1;
        let pumps: Vec<Value> = c
            .pumps
            .iter()
            .map(|q| {
                let state = if alone { state(q, c.loss_kpa) } else { "unknown" };
                json!({ "handle": q.handle.hex(), "name": q.name, "needsM3h": q.needs_m3h, "flowM3h": q.flow_m3h, "headKpa": q.head_kpa, "state": state })
            })
            .collect();
        let hex = |hs: &[cadcraft_doc::Handle]| hs.iter().map(|h| h.hex()).collect::<Vec<_>>();
        json!({
            "service": c.service.name(), "network": c.network, "loadKw": c.load_kw, "flowM3h": c.flow_m3h, "glycol": glycol_json(c.glycol),
            "lossKpa": c.loss_kpa, "supplyKpa": c.supply_kpa, "returnKpa": c.return_kpa, "devicesKpa": c.device_kpa, "worst": c.worst.hex(),
            "returnSupposed": c.return_supposed, "unmatched": hex(&c.unmatched), "noDeviceLoss": hex(&c.no_device_loss), "noSourceLoss": c.no_source_loss,
            "pumps": pumps, "pipeWaterL": c.water_l, "waterL": water_l, "coldest": cold, "hottest": hot,
            "vessel": vessel.map(|v| v.map_or_else(|e| json!({ "error": e.to_string() }), |v| vessel_json(&v))), "vesselDrawn": drawn,
        })
    };
    let circuits: Vec<Value> = circuits.iter().map(one).collect();
    let given = [("staticHeight", height), ("safetyValve", valve), ("coldest", coldest), ("hottest", hottest), ("otherWater", other_water)];
    let supposed: Vec<&str> = given.iter().filter(|(_, v)| v.is_none()).map(|(k, _)| *k).collect();
    Ok(super::noting_storeys(s, &[cadcraft_doc::PIPE_APP], json!({ "circuits": circuits, "supposed": supposed })))
}
