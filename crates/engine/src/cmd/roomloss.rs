//! ROOMLOSS: the pressure each room asks of the fan, room by room. For each terminal the losses of the runs from the unit to it are added
//! (friction, fittings, the terminal's own); a room takes its worst terminal, and the margin to the network's critical path says how much
//! the damper of that room has to close. The drawing is not changed: sizing is computed as DUCTSIZE does, without applying it.

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_geom::{Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::CommandSpec;
use super::scope::Scope;
use crate::{EngineError, Result, Session};

/// How far from a room's outline a terminal can be and still be that room's (mm): a terminal in the thickness of the wall.
const NEAR_MM: f64 = 300.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("roomloss", "Pressure by Room", run).menu(&["Draw", "HVAC", "Pressure by Room"]).params(
            "{allLevels? (true: the whole building; default: the current level when there is one), + the sizing criteria of ductsize} → {rooms: [{room, handle, level, unit, air, terminals, flowM3h, worstPa, marginPa}], networks: [{unit, air, requiredPa}], dampers: [{unit, air, handle (the damper, or the duct when none is drawn), damper (whether one is drawn), atTerminal, size, flowM3h, absorbPa, zeta, rooms}]}: for each room, the loss from the unit to \\
             its least favoured terminal, and how far it is under the critical run (the pressure the damper of the room has to take); terminals in no room are listed as a room with no name; dampers: what each branch with pressure to spare has to absorb, on top of what its damper already loses, so that every way takes what the unit supplies",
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
    let criteria = super::duct::criteria(s.doc()?, p)?;
    let d = s.doc()?;
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    // The rooms: name, handle and outline.
    let scope = Scope::of("roomloss", s, p)?;
    let storey = |h| d.entity(h).map_or(0, |e| cadcraft_doc::storey_key(&e.common.xdata));
    let rooms: Vec<(String, String, Vec<Vec2>, u64)> =
        d.model.iter().filter_map(|e| d.space_outline(e.handle).map(|(sp, o)| (sp.name, e.handle.hex(), o, storey(e.handle)))).collect();
    let mut by_room: BTreeMap<(String, String, String, String), (usize, f64, f64)> = BTreeMap::new();
    let mut networks = Vec::new();
    let mut dampers = Vec::new();
    for net in d.duct_networks().map_err(|e| other(e.to_string()))? {
        if net.network.segments.is_empty() || !net.ducts.iter().any(|h| scope.has(d, *h)) {
            continue;
        }
        let report = super::duct::size_with_reducers(&net.network, &criteria).map_err(|e| other(e.to_string()))?;
        let unit = d
            .entity(net.ahu)
            .and_then(|e| cadcraft_doc::ahu_of(e).map(|a| a.name).or_else(|| cadcraft_doc::riser_of(e).map(|r| r.name)))
            .unwrap_or_else(|| net.ahu.hex());
        networks.push(json!({"unit": unit, "air": net.air.name(), "requiredPa": (report.required_pressure_pa * 10.0).round() / 10.0}));
        let balancing = cadcraft_hvac::balance(&net.network, &report).map_err(|e| other(e.to_string()))?;
        let mut served = vec![BTreeSet::new(); net.network.segments.len()];
        for (i, seg) in net.network.segments.iter().enumerate() {
            let Some(term) = seg.terminal else { continue };
            let Some((_, a, b)) = net.ducts.get(i).and_then(|h| d.duct_ends(*h)) else { continue };
            if !net.ducts.get(i).is_some_and(|h| scope.has(d, *h)) {
                continue;
            }
            let own = net.ducts.get(i).map_or(0, |h| storey(*h));
            let end = if net.entered_at_end.get(i).copied().unwrap_or(false) { a } else { b };
            let near = rooms
                .iter()
                .enumerate()
                .filter(|(_, r)| !cadcraft_doc::storeys_apart(r.3, own))
                .map(|(k, (_, _, o, _))| (k, if point_in_polygon(o, end) { 0.0 } else { distance(o, end) }))
                .filter(|(_, dist)| *dist <= NEAR_MM / mm)
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .map(|(k, _)| k);
            let (name, handle) = near.map_or((String::new(), String::new()), |k| (rooms[k].0.clone(), rooms[k].1.clone()));
            let key = (name, handle, unit.clone(), net.air.name().to_string());
            let e = by_room.entry(key).or_insert((0, 0.0, 0.0));
            e.0 += 1;
            e.1 += term.flow_m3h;
            e.2 = e.2.max(balancing.to_terminal_pa.get(i).copied().flatten().unwrap_or(0.0));
            // The room is served by every segment on the way to it (the network has no loop: it was sized).
            let mut at = near.map(|k| (i, rooms[k].0.clone()));
            while let Some((k, name)) = at {
                served[k].insert(name.clone());
                at = net.network.segments[k].parent.map(|p| (p, name));
            }
        }
        dampers.extend(settings(&net, &report, &balancing, &served, &unit));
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
            let level = cadcraft_doc::Handle::parse_hex(&handle).map(|h| d.level_name(h)).unwrap_or_default();
            json!({"room": room, "handle": handle, "level": level, "unit": unit, "air": air, "terminals": terminals, "flowM3h": flow.round(), "worstPa": r1(worst), "marginPa": r1((req - worst).max(0.0))})
        })
        .collect();
    let served = rows.len();
    let r = scope.told(s, served, json!({"rooms": rows, "networks": networks, "dampers": dampers}));
    Ok(super::noting_storeys(s, &[cadcraft_doc::DUCT_APP], r))
}

/// The least a setting is worth saying, Pa.
const LEAST_PA: f64 = 1.0;

/// What each branch of `net` has to absorb, the most first, with the damper drawn on it when there is one before it splits.
fn settings(
    net: &cadcraft_doc::DuctNetwork,
    report: &cadcraft_hvac::NetworkReport,
    balancing: &cadcraft_hvac::Balancing,
    served: &[BTreeSet<String>],
    unit: &str,
) -> Vec<Value> {
    let segments = &net.network.segments;
    let mut children = vec![Vec::new(); segments.len()];
    for (i, s) in segments.iter().enumerate() {
        if let Some(c) = s.parent.and_then(|p| children.get_mut(p)) {
            c.push(i);
        }
    }
    let damper_of = |start: usize| {
        let mut at = start;
        loop {
            // A constant flow module or a VAV box takes it up by itself.
            if let Some((h, _)) = net.regulators.iter().find(|(_, i)| *i == at) {
                return Some((*h, true));
            }
            if let Some((h, _)) = net.dampers.iter().find(|(_, i)| *i == at) {
                return Some((*h, false));
            }
            match children.get(at).map(Vec::as_slice) {
                Some([next]) if segments[at].terminal.is_none() => at = *next,
                _ => return None,
            }
        }
    };
    let mut out: Vec<(f64, Value)> = Vec::new();
    for (i, (seg, r)) in segments.iter().zip(&report.segments).enumerate() {
        let at_terminal = seg.terminal.map_or(0.0, |t| t.flow_m3h);
        for (pa, flow, terminal) in [(balancing.at_start_pa[i], r.flow_m3h, false), (balancing.at_terminal_pa[i], at_terminal, true)] {
            let Some(duct) = net.ducts.get(i).filter(|_| pa >= LEAST_PA) else { continue };
            let damper = if terminal { None } else { damper_of(i) };
            let size = match r.section {
                cadcraft_hvac::Section::Round => format!("Ø{:.0}", r.diameter_mm),
                cadcraft_hvac::Section::Rectangular => format!("{:.0}×{:.0}", r.width_mm, r.height_mm),
            };
            // The loss coefficient that absorbs it, on the dynamic pressure of the branch: what a damper's chart is read with.
            let dynamic = cadcraft_hvac::Air::default().dynamic_pressure(r.velocity);
            let zeta = (!terminal && dynamic > 0.0).then(|| (pa / dynamic * 10.0).round() / 10.0);
            let rooms: Vec<&str> = served[i].iter().map(String::as_str).collect();
            out.push((
                pa,
                json!({
                    "unit": unit, "air": net.air.name(), "handle": damper.map_or(*duct, |x| x.0).hex(), "damper": damper.is_some(), "byItself": damper.is_some_and(|x| x.1), "atTerminal": terminal,
                    "size": size, "flowM3h": flow.round(), "absorbPa": (pa * 10.0).round() / 10.0, "zeta": zeta, "rooms": rooms.join(", "),
                }),
            ));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|x| x.1).collect()
}
