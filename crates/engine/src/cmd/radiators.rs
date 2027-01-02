//! RADIATORS: puts in each heated room the radiators its heating load asks for, under its windows or along a free wall.

use cadcraft_doc::{EquipmentKind, EquipmentParams, Handle, HvacUnits, PanelType, RadiatorAsk, RadiatorFit, RadiatorState, equipment_of};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "radiators";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Place Radiators", run).menu(&["Draw", "HVAC", "Place Radiators"]).params(
        "{type? (11|21|22|33: the panels; default 22), height? (mm, default 600), perMetre? (W a metre at ΔT 50 K, from the maker's sheet; default: about what such a radiator gives), \
         rooms? ([handle]: these rooms only), allLevels? (true: the whole building; default: the current level when there is one)} → {created: [handle], perMetre, rooms: [{handle, name, needs (W at ΔT 50 K), gives, state: placed|has (radiators already, left)|short (no room on the walls for all the power)|tooCold (the water is no warmer than the room), \
         radiators: [{handle, length (mm), power (W at ΔT 50 K), gives (W with the water of HEATLOAD), underWindow}]}]}: \
         the heating load is worked out with the settings HEATLOAD keeps",
    )]
}

fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(CMD, format!("`{key}` must be a number"))),
    }
}

fn state_name(s: RadiatorState) -> &'static str {
    match s {
        RadiatorState::Placed => "placed",
        RadiatorState::Has => "has",
        RadiatorState::Short => "short",
        RadiatorState::TooCold => "tooCold",
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["type", "height", "perMetre", "rooms", "allLevels"])?;
    let scope = Scope::of(CMD, s, p)?;
    let mut ask = RadiatorAsk::default();
    if let Some(t) = p.get("type").filter(|t| !t.is_null()) {
        let name = t.as_str().map_or_else(|| t.to_string(), str::to_string);
        ask.panels = PanelType::parse(&name).ok_or_else(|| bad(CMD, "`type` is 11, 21, 22 or 33"))?;
    }
    ask.height_mm = number(p, "height")?.unwrap_or(ask.height_mm);
    ask.w_per_m = number(p, "perMetre")?;
    let only: Option<Vec<Handle>> = match p.get("rooms") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let list = v.as_array().ok_or_else(|| bad(CMD, "`rooms` must be a list of handles"))?;
            Some(
                list.iter()
                    .map(|h| h.as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "`rooms` must be handles")))
                    .collect::<Result<_>>()?,
            )
        }
    };
    let d = s.doc()?;
    let mut load = d.heat_load(&d.heat_load).map_err(|e| bad(CMD, e.to_string()))?;
    let whole = load.clone();
    load.rooms.retain(|r| match &only {
        Some(o) => o.contains(&r.handle),
        None => scope.has(d, r.handle) && whole.takes(r, cadcraft_doc::EmitterKind::Radiators),
    });
    // The radiators are asked for whatever the emitters of the settings are.
    let mut settings = load.settings.emitters;
    settings.kind = cadcraft_doc::EmitterKind::Radiators;
    for r in &mut load.rooms {
        r.emitter = cadcraft_doc::emitter_need(&settings, r.total_w, r.area_m2, r.inside_c);
    }
    let rooms = d.radiator_spots(&load, &ask).map_err(|e| bad(CMD, e.to_string()))?;
    let units = HvacUnits::of(d);
    let mut next = d.model.iter().filter(|e| equipment_of(e).is_some_and(|q| q.kind.is_radiator())).count();
    let space = s.space();
    let (mut created, mut out) = (Vec::new(), Vec::new());
    for room in &rooms {
        let mut list = Vec::new();
        let common = s.common_beside(room.room);
        for spot in &room.spots {
            next += 1;
            let model = cadcraft_doc::EquipmentModel {
                name: String::new(),
                kind: EquipmentKind::Radiator,
                reference: format!("{} {:.0}x{:.0}", ask.panels.name(), ask.height_mm, spot.length_mm),
                capacity_kw: None,
                water: None,
                air_m3h: None,
                noise_dba: None,
                // To 10 W: it is written beside the radiator.
                heating_kw: Some((spot.gives_w / 10.0).round() / 100.0),
                electric_kw: None,
                length_mm: spot.length_mm,
                width_mm: ask.panels.thickness_mm(),
                height_mm: ask.height_mm,
                weight_kg: None,
                fans: 0,
                connections: String::new(),
            };
            let mut q = EquipmentParams::from_model(&model, &format!("RAD{next}"), units);
            // Its reference says its size.
            q.show_size = false;
            q.radiator = Some(RadiatorFit::of(Some(spot.dt50_w / 1000.0), ask.height_mm));
            let h = s.doc_mut()?.add_equipment(&space, common.clone(), &q, spot.at, spot.rotation).map_err(|e| EngineError::Other(e.to_string()))?;
            created.push(h.hex());
            list.push(
                json!({ "handle": h.hex(), "length": spot.length_mm, "power": spot.dt50_w, "gives": spot.gives_w, "underWindow": spot.under_window }),
            );
        }
        let gives: f64 = room.spots.iter().map(|x| x.dt50_w).sum();
        match room.state {
            RadiatorState::Short => {
                s.echo(format!("{}: no room on the walls for all the power, {gives:.0} W of {:.0} W placed", room.name, room.needs_w));
            }
            RadiatorState::Has => s.echo(format!("{}: it has radiators already, left as they are", room.name)),
            RadiatorState::TooCold => s.echo(format!("{}: the water is no warmer than the room", room.name)),
            RadiatorState::Placed => {}
        }
        out.push(json!({ "handle": room.room.hex(), "name": room.name, "needs": room.needs_w, "gives": gives, "state": state_name(room.state), "radiators": list }));
    }
    if rooms.is_empty() {
        let away = s.doc()?.only_attached_holds(&[cadcraft_doc::SPACE_APP]);
        s.echo(if away { super::IN_THE_STOREYS } else { "No heated room: draw the rooms with Space (Draw > HVAC > Space)." });
    } else {
        s.echo(format!("Radiators placed: {} in {} rooms", created.len(), rooms.iter().filter(|r| !r.spots.is_empty()).count()));
    }
    let n = created.len();
    Ok(scope.told(s, n, json!({ "created": created, "perMetre": ask.per_metre(), "rooms": out })))
}
