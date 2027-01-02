//! UNDERFLOOR: puts in each heated room the loops of a heated floor its heating load asks for, and their manifold. FLOORLOOPEDIT changes loops placed;
//! FLOORLOOPS is the setting table of the manifolds.

use cadcraft_doc::{
    EntityKind, EquipmentKind, EquipmentParams, FloorAsk, FloorLoopParams, FloorManifold, FloorShape, FloorState, FloorTrouble, Handle, HvacUnits,
    equipment_of, floor_loop_of, manifold_length_mm, standard_equipment_models,
};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "underfloor";
const EDIT: &str = "floorloopedit";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Place Heated Floors", run).menu(&["Draw", "HVAC", "Place Heated Floors"]).params(
            "{rooms? ([handle]: these rooms only), allLevels? (true: the whole building; default: the current level when there is one), replace? (true: lays the loops of these rooms again), shape?: spiral|serpentine (default spiral), \
             maxPitch? (mm, default 200) and minPitch? (100; by steps of 50), maxLength? (m of tube a loop, default 120), maxLoss? (kPa a loop, default 25), \
             edge? (mm from the walls, default 100, 50 at the least), tube? (outer diameter, mm, default 16), wall? (mm, default 1.5), covering? (m²·K/W; default: that of the slab under each room when its style tells it, else 0.02), \
             screed? (W/(m·K), default 1.2), depth? (mm from the finished floor to the axis of the tube, default 65)} \
             → {created: [handle], manifolds: [{handle, name, outlets, new}], rooms: [{handle, name, needs (W), gives, state: placed|has (a heated floor or radiators already, left)|noNeed| \
             tooCold (the water is no warmer than the room)|tooSmall|noWay (no way from the manifold), troubles: [short|tooWarm (the floor would be over 29 °C)|tooLong|losesTooMuch| \
             underWall (a loop goes under a partition)|insulating (the covering resists more than 0.15 m²·K/W, which is taken)|partly (a loop did not fit)], loops: [{handle, tag, pitch, length (m), power (W)}]}]}: \
             the heating load and the water are those of the settings HEATLOAD keeps; the loops leave the manifold of the drawing, else a new one is put on a free wall",
        ),
        CommandSpec::new(EDIT, "Edit Heated Floor Loop", run_edit).menu(&["Modify", "HVAC", "Heated Floor Loop"]).params(
            "{handle | handles, tag?, pitch? (mm between the tubes), edge? (mm from the walls), shape?: spiral|serpentine, tube? (outer diameter, mm), wall? (mm), covering? (m²·K/W), \
             depth? (mm under the finished floor), power? (W the loop must bring), drop? (K its water loses)} → {edited}: the tube is laid again",
        ),
        CommandSpec::new("floorloops", "Heated Floor Settings", run_settings).report_only().menu(&["Draw", "HVAC", "Heated Floor Settings"]).params(
            "→ {loops: [{handle, tag, manifold, room, pitchMm, tubeMm, wallMm, lengthM, powerW, flowLMin, velocityMs, lossKpa, toSetKpa (what its valve takes off, to lose as much as the \
             worst loop of its manifold)}]}: the drawing is not changed",
        ),
    ]
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    EngineError::Other(e.to_string())
}

fn number(cmd: &'static str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

fn shape(cmd: &'static str, p: &Value) -> Result<Option<FloorShape>> {
    str_param(p, "shape").map(|t| FloorShape::parse(t).ok_or_else(|| bad(cmd, "`shape` is spiral or serpentine"))).transpose()
}

fn state_name(s: FloorState) -> &'static str {
    match s {
        FloorState::Placed => "placed",
        FloorState::Has => "has",
        FloorState::NoNeed => "noNeed",
        FloorState::TooCold => "tooCold",
        FloorState::TooSmall => "tooSmall",
        FloorState::NoWay => "noWay",
    }
}

fn trouble_name(t: FloorTrouble) -> &'static str {
    match t {
        FloorTrouble::Short => "short",
        FloorTrouble::TooWarm => "tooWarm",
        FloorTrouble::TooLong => "tooLong",
        FloorTrouble::LosesTooMuch => "losesTooMuch",
        FloorTrouble::UnderWall => "underWall",
        FloorTrouble::Insulating => "insulating",
        FloorTrouble::Partly => "partly",
    }
}

fn ask_of(p: &Value) -> Result<FloorAsk> {
    let mut ask = FloorAsk::default();
    ask.shape = shape(CMD, p)?.unwrap_or(ask.shape);
    for (key, v) in [
        ("minPitch", &mut ask.min_pitch_mm),
        ("maxPitch", &mut ask.max_pitch_mm),
        ("maxLength", &mut ask.max_length_m),
        ("maxLoss", &mut ask.max_loss_kpa),
        ("edge", &mut ask.edge_mm),
        ("depth", &mut ask.depth_mm),
        ("tube", &mut ask.build.tube_mm),
        ("wall", &mut ask.build.wall_mm),
        ("covering", &mut ask.build.covering_r),
        ("screed", &mut ask.build.screed_lambda),
    ] {
        *v = number(CMD, p, key)?.unwrap_or(*v);
    }
    ask.covering_of_slab = p.get("covering").is_none_or(Value::is_null);
    Ok(ask)
}

fn handles(cmd: &'static str, p: &Value, key: &str) -> Result<Option<Vec<Handle>>> {
    let one = |v: &Value| v.as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(cmd, format!("`{key}` must be handles")));
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(list)) => list.iter().map(one).collect::<Result<_>>().map(Some),
        Some(v) => Ok(Some(vec![one(v)?])),
    }
}

/// The manifold `m` as the drawing keeps it, with the outlets its loops take, on the level of `room`.
fn put_manifold(s: &mut Session, m: &FloorManifold, room: Handle) -> Result<Handle> {
    let outlets = m.outlets.max(2);
    let (space, common) = (s.space(), s.common_beside(room));
    if let Some(h) = m.handle {
        let q = s.doc()?.entity(h).and_then(|e| equipment_of(e));
        if let Some(mut q) = q.filter(|q| q.outlets < outlets) {
            (q.outlets, q.length_mm) = (outlets, manifold_length_mm(outlets));
            s.doc_mut()?.regenerate_equipment(h, &q).map_err(doc_err)?;
        }
        return Ok(h);
    }
    let model =
        standard_equipment_models().into_iter().find(|q| q.kind == EquipmentKind::Manifold).ok_or_else(|| bad(CMD, "no manifold in the library"))?;
    let units = HvacUnits::of(s.doc()?);
    let mut q = EquipmentParams::from_model(&model, &m.name, units);
    (q.outlets, q.length_mm) = (outlets, manifold_length_mm(outlets));
    q.model = String::new();
    q.show_size = false;
    s.doc_mut()?.add_equipment(&space, common, &q, m.at, m.rotation).map_err(doc_err)
}

fn say(s: &mut Session, r: &cadcraft_doc::FloorRoom) {
    let name = &r.name;
    match r.state {
        FloorState::Has => s.echo(format!("{name}: it has a heated floor or radiators already, left as it is")),
        FloorState::TooCold => s.echo(format!("{name}: the water is no warmer than the room")),
        FloorState::TooSmall => s.echo(format!("{name}: too small for a loop, or too full")),
        FloorState::NoWay => s.echo(format!("{name}: no way left for its tubes from the manifold")),
        FloorState::Placed | FloorState::NoNeed => {}
    }
    if r.state != FloorState::Placed {
        return;
    }
    for t in &r.troubles {
        s.echo(match t {
            FloorTrouble::Short => format!("{name}: the floor gives {:.0} W of the {:.0} W asked", r.gives_w, r.needs_w),
            FloorTrouble::TooWarm => format!("{name}: {:.0} W of the {:.0} W asked, the floor being no warmer than it may", r.gives_w, r.needs_w),
            FloorTrouble::TooLong => format!("{name}: a loop is longer than the most asked"),
            FloorTrouble::LosesTooMuch => format!("{name}: a loop loses more than the most asked"),
            FloorTrouble::UnderWall => format!("{name}: a loop goes under a partition, no door is on its way"),
            FloorTrouble::Insulating => format!("{name}: its floor covering holds back too much heat for a heated floor, 0.15 m²·K/W is taken"),
            FloorTrouble::Partly => format!("{name}: part of the floor is left, a loop did not fit"),
        });
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    const KEYS: [&str; 14] = [
        "allLevels",
        "rooms",
        "replace",
        "shape",
        "minPitch",
        "maxPitch",
        "maxLength",
        "maxLoss",
        "edge",
        "tube",
        "wall",
        "covering",
        "screed",
        "depth",
    ];
    reject_unknown_params(CMD, p, &KEYS)?;
    let ask = ask_of(p)?;
    let only = handles(CMD, p, "rooms")?;
    let scope = Scope::of(CMD, s, p)?;
    let d = s.doc()?;
    let mut load = d.heat_load(&d.heat_load).map_err(|e| bad(CMD, e.to_string()))?;
    load.rooms.retain(|r| only.as_ref().map_or_else(|| scope.has(d, r.handle), |o| o.contains(&r.handle)));
    if p.get("replace").and_then(Value::as_bool) == Some(true) {
        let storey = |h: Handle| d.entity(h).map_or(0, |e| cadcraft_doc::storey_key(&e.common.xdata));
        let outlines: Vec<_> = load.rooms.iter().filter_map(|r| Some((storey(r.handle), d.space_outline(r.handle)?.1))).collect();
        let old: Vec<Handle> = d
            .model
            .iter()
            .filter(|e| match (&e.kind, d.floor_loop_middle(e.handle)) {
                (EntityKind::Insert(_), Some(c)) => {
                    outlines.iter().any(|(on, o)| !cadcraft_doc::storeys_apart(*on, storey(e.handle)) && cadcraft_geom::point_in_polygon(o, c))
                }
                _ => false,
            })
            .map(|e| e.handle)
            .collect();
        let d = s.doc_mut()?;
        for h in old {
            d.remove_entity(h);
        }
    }
    let plan = s.doc()?.floor_plan(&load, &ask).map_err(|e| bad(CMD, e.to_string()))?;
    let mut created = Vec::new();
    let mut manifolds = Vec::new();
    for (k, m) in plan.manifolds.iter().enumerate() {
        let Some(first) = plan.rooms.iter().find(|r| r.manifold == k && !r.loops.is_empty()) else { continue };
        let h = put_manifold(s, m, first.room)?;
        if m.handle.is_none() {
            created.push(h.hex());
        }
        if m.outlets > 12 {
            s.echo(format!("{}: {} loops: several manifolds are more usual, put another one nearer to some of the rooms", m.name, m.outlets));
        }
        manifolds.push(json!({ "handle": h.hex(), "name": m.name, "outlets": m.outlets, "new": m.handle.is_none() }));
    }
    let space = s.space();
    let (mut rooms, mut laid) = (Vec::new(), 0);
    for r in &plan.rooms {
        let mut loops = Vec::new();
        let common = s.common_beside(r.room);
        for (q, length) in &r.loops {
            let h = s.doc_mut()?.add_floor_loop(&space, common.clone(), q.clone()).map_err(doc_err)?;
            created.push(h.hex());
            laid += 1;
            loops.push(json!({ "handle": h.hex(), "tag": q.tag, "pitch": q.pitch_mm, "length": length, "power": q.power_w }));
        }
        say(s, r);
        let troubles: Vec<&str> = r.troubles.iter().map(|t| trouble_name(*t)).collect();
        rooms.push(json!({ "handle": r.room.hex(), "name": r.name, "needs": r.needs_w, "gives": r.gives_w, "state": state_name(r.state), "troubles": troubles, "loops": loops }));
    }
    if plan.rooms.is_empty() {
        let away = s.doc()?.only_attached_holds(&[cadcraft_doc::SPACE_APP]);
        s.echo(if away { super::IN_THE_STOREYS } else { "No heated room: draw the rooms with Space (Draw > HVAC > Space)." });
    } else {
        s.echo(format!("Heated floors: {laid} loops in {} rooms", plan.rooms.iter().filter(|r| !r.loops.is_empty()).count()));
    }
    Ok(scope.told(s, laid, json!({ "created": created, "manifolds": manifolds, "rooms": rooms })))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(EDIT, p, &["handle", "handles", "tag", "pitch", "edge", "shape", "tube", "wall", "covering", "depth", "power", "drop"])?;
    let hs = match handles(EDIT, p, "handles")? {
        Some(v) => v,
        None => handles(EDIT, p, "handle")?.ok_or_else(|| bad(EDIT, "`handle` or `handles` is needed"))?,
    };
    let form = shape(EDIT, p)?;
    let mut next: Vec<(Handle, FloorLoopParams)> = Vec::new();
    for h in hs {
        let mut q = s.doc()?.entity(h).and_then(|e| floor_loop_of(e)).ok_or_else(|| bad(EDIT, "select heated floor loops only"))?;
        if let Some(t) = str_param(p, "tag") {
            q.tag = t.trim().to_string();
        }
        q.shape = form.unwrap_or(q.shape);
        for (key, v) in [
            ("pitch", &mut q.pitch_mm),
            ("edge", &mut q.edge_mm),
            ("tube", &mut q.build.tube_mm),
            ("wall", &mut q.build.wall_mm),
            ("covering", &mut q.build.covering_r),
            ("depth", &mut q.depth_mm),
            ("power", &mut q.power_w),
            ("drop", &mut q.delta_k),
        ] {
            *v = number(EDIT, p, key)?.unwrap_or(*v);
        }
        // Every loop is laid before one is changed.
        q.tube().map_err(doc_err)?;
        next.push((h, q));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, q) in &next {
        d.regenerate_floor_loop(*h, q).map_err(doc_err)?;
    }
    Ok(json!({ "edited": next.len() }))
}

fn run_settings(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("floorloops", p, &[])?;
    let loops = s.doc()?.loop_settings();
    if loops.is_empty() {
        s.echo("No heated floor: place them with Place Heated Floors.");
    }
    for q in &loops {
        s.echo(format!(
            "{}  {}  {:.0} m  {:.2} l/min  {:.1} kPa  to set: {:.1} kPa",
            q.tag, q.room, q.length_m, q.flow_l_min, q.loss_kpa, q.to_set_kpa
        ));
    }
    Ok(json!({ "loops": loops }))
}
