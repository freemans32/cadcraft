//! ROOMLOSS: the pressure each room asks of the fan, room by room. For each terminal the losses of the runs from the unit to it are added
//! (friction, fittings, the terminal's own); a room takes its worst terminal, and the margin to the network's critical path says how much
//! the damper of that room has to close. The drawing is not changed: sizing is computed as DUCTSIZE does, without applying it.

use std::collections::BTreeMap;

use cadcraft_geom::{Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::{EngineError, Result, Session};

/// How far from a room's outline a terminal can be and still be that room's (mm): a terminal in the thickness of the wall.
const NEAR_MM: f64 = 300.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("roomloss", "Pressure by Room", run).menu(&["Draw", "HVAC", "Pressure by Room"]).params(
            "{+ the sizing criteria of ductsize} → {rooms: [{room, handle, unit, air, terminals, flowM3h, worstPa, marginPa}], networks: [{unit, air, requiredPa}]}: for each room, the loss from the unit to \\
             its least favoured terminal, and how far it is under the critical run (the pressure the damper of the room has to take); terminals in no room are listed as a room with no name",
        ),
    ]
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn distance(outline: &[Vec2], p: Vec2) -> f64 {
    (0..outline.len())
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let ab = b - a;
            let t = if ab.dot(ab) > 0.0 { ((p - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
            (p - (a + ab * t)).len()
        })
        .fold(f64::INFINITY, f64::min)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let criteria = super::duct::criteria(p)?;
    let d = s.doc()?;
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    // The rooms: name, handle and outline.
    let rooms: Vec<(String, String, Vec<Vec2>)> =
        d.model.iter().filter_map(|e| d.space_outline(e.handle).map(|(sp, o)| (sp.name, e.handle.hex(), o))).collect();
    let mut by_room: BTreeMap<(String, String, String, String), (usize, f64, f64)> = BTreeMap::new();
    let mut networks = Vec::new();
    for net in d.duct_networks().map_err(|e| other(e.to_string()))? {
        if net.network.segments.is_empty() {
            continue;
        }
        let report = super::duct::size_with_reducers(&net.network, &criteria).map_err(|e| other(e.to_string()))?;
        let unit = d
            .entity(net.ahu)
            .and_then(|e| cadcraft_doc::ahu_of(e).map(|a| a.name).or_else(|| cadcraft_doc::riser_of(e).map(|r| r.name)))
            .unwrap_or_else(|| net.ahu.hex());
        networks.push(json!({"unit": unit, "air": net.air.name(), "requiredPa": (report.required_pressure_pa * 10.0).round() / 10.0}));
        // The loss from the unit to the end of each segment.
        let n = net.network.segments.len();
        let upto: Vec<f64> = (0..n)
            .map(|i| {
                let (mut at, mut sum) = (Some(i), 0.0);
                let mut guard = 0;
                while let Some(k) = at {
                    sum += report.segments.get(k).map_or(0.0, |r| r.total_pa);
                    at = net.network.segments.get(k).and_then(|x| x.parent);
                    guard += 1;
                    if guard > n {
                        break;
                    }
                }
                sum
            })
            .collect();
        for (i, seg) in net.network.segments.iter().enumerate() {
            let Some(term) = seg.terminal else { continue };
            let Some((_, a, b)) = net.ducts.get(i).and_then(|h| d.duct_ends(*h)) else { continue };
            let end = if net.entered_at_end.get(i).copied().unwrap_or(false) { a } else { b };
            let near = rooms
                .iter()
                .enumerate()
                .map(|(k, (_, _, o))| (k, if point_in_polygon(o, end) { 0.0 } else { distance(o, end) }))
                .filter(|(_, dist)| *dist <= NEAR_MM / mm)
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .map(|(k, _)| k);
            let (name, handle) = near.map_or((String::new(), String::new()), |k| (rooms[k].0.clone(), rooms[k].1.clone()));
            let key = (name, handle, unit.clone(), net.air.name().to_string());
            let e = by_room.entry(key).or_insert((0, 0.0, 0.0));
            e.0 += 1;
            e.1 += term.flow_m3h;
            e.2 = e.2.max(upto[i]);
        }
    }
    let required: BTreeMap<(String, String), f64> = networks
        .iter()
        .filter_map(|n| Some(((n["unit"].as_str()?.to_string(), n["air"].as_str()?.to_string()), n["requiredPa"].as_f64()?)))
        .collect();
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let rows: Vec<Value> = by_room
        .into_iter()
        .map(|((room, handle, unit, air), (terminals, flow, worst))| {
            let req = required.get(&(unit.clone(), air.clone())).copied().unwrap_or(worst);
            json!({"room": room, "handle": handle, "unit": unit, "air": air, "terminals": terminals, "flowM3h": flow.round(), "worstPa": r1(worst), "marginPa": r1((req - worst).max(0.0))})
        })
        .collect();
    Ok(json!({"rooms": rows, "networks": networks}))
}
