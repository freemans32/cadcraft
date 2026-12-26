//! Two storeys drawn one over the other in plan: their ducts, pipes and equipment never meet, unless a riser holds both.

use cadcraft_doc::{Drawing, Handle, level_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn hd(v: &Value) -> Handle {
    let one = v["handle"].as_str().or_else(|| v["handles"][0].as_str()).or_else(|| v.as_str());
    Handle::parse_hex(one.unwrap_or_else(|| panic!("no handle in {v}"))).unwrap()
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn building() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    run(&mut s, "leveladd", json!({"name": "Ground", "elevation": 0, "height": 2800}));
    run(&mut s, "leveladd", json!({"name": "First", "height": 2900}));
    s
}

fn on(s: &mut Session, level: &str) {
    run(s, "levelcurrent", json!({ "name": level }));
}

/// A little of every network, moved by `x`.
fn storey(s: &mut Session, level: &str, x: i32) {
    on(s, level);
    run(s, "ahuadd", json!({"at": [x, 0], "type": "supplyUnit"}));
    for at in [[x + 9000, 0], [x + 5000, 3000], [x + 7000, 1500]] {
        run(s, "airterminaladd", json!({"at": at, "flow": 180, "air": "supply", "type": "squareCeiling"}));
    }
    run(s, "ductadd", json!({"points": [[x + 1300, 0], [x + 9000, 0]], "air": "supply"}));
    run(s, "ductadd", json!({"points": [[x + 5000, 0], [x + 5000, 3000]], "air": "supply"}));
    run(s, "pipeadd", json!({"points": [[x, -9000], [x + 5000, -9000], [x + 5000, -6000]], "service": "chilledWater", "load": 25, "source": true}));
    run(s, "pipeadd", json!({"points": [[x + 5000, -9000], [x + 5000, -12000]], "service": "chilledWater", "load": 25}));
    run(s, "pipeadd", json!({"points": [[x, -20000], [x + 6000, -20000]], "service": "wasteWater"}));
    for k in [1000, 3000] {
        run(s, "fixtureadd", json!({"at": [x + k, -19000], "kind": "washbasin"}));
    }
    run(s, "equipmentadd", json!({"at": [x, -30000], "kind": "vrfOutdoor", "capacityKw": 8}));
    run(s, "pipeadd", json!({"points": [[x + 400, -30000], [x + 6000, -30000]], "service": "refrigerantPair"}));
    run(s, "equipmentadd", json!({"at": [x + 6000, -30000], "kind": "cassette", "capacityKw": 2.5}));
}

/// What the objects of `level` hold, in their order.
fn state(s: &Session, level: &str) -> Vec<String> {
    let d = s.doc().unwrap();
    d.model
        .iter()
        .filter(|e| level_of(e).as_deref() == Some(level))
        .filter_map(|e| {
            let ends = |a: cadcraft_geom::Vec2, b: cadcraft_geom::Vec2| format!("{a:?} {b:?}");
            d.duct_ends(e.handle)
                .map(|(p, a, b)| format!("{p:?} {}", ends(a, b)))
                .or_else(|| {
                    // The numbers given to the networks go on from one storey to the next.
                    d.pipe_ends(e.handle).map(|(p, a, b)| format!("{:?} {}", cadcraft_doc::PipeParams { network: String::new(), ..p }, ends(a, b)))
                })
                .or_else(|| cadcraft_doc::ducted_terminal_of(e).map(|t| format!("{t:?}")))
                .or_else(|| d.trunking_ends(e.handle).map(|(t, a, b)| format!("{t:?} {}", ends(a, b))))
        })
        .collect()
}

/// The ground floor is the same in both.
fn same(both: &Session, one: &Session, when: &str) {
    let (a, b) = (state(both, "Ground"), state(one, "Ground"));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a, b, "{when}");
    }
    assert_eq!(a.len(), b.len(), "{when}");
}

const COMMANDS: [&str; 7] = ["ductconnect", "ductsize", "fixtureconnect", "pipesize", "pipenetwork", "pipefittings", "refrigerantcheck"];

#[test]
fn a_storey_drawn_above_changes_nothing_of_the_networks_below() {
    // Right above, and a little aside, its runs across those below.
    for x in [0, 700] {
        let mut both = building();
        storey(&mut both, "Ground", 0);
        storey(&mut both, "First", x);
        on(&mut both, "Ground");
        let mut one = building();
        storey(&mut one, "Ground", 0);
        same(&both, &one, &format!("{x}, the first floor drawn"));
        // The whole building.
        on(&mut both, "");
        for id in COMMANDS {
            let (a, b) = (run(&mut one, id, json!({})), run(&mut both, id, json!({})));
            same(&both, &one, &format!("{x} {id}"));
            // As much on each storey.
            for list in ["networks", "fittings", "created", "unconnected"] {
                let n = |v: &Value| v[list].as_array().map(Vec::len);
                assert_eq!(n(&b), n(&a).map(|n| 2 * n), "{x} {id} {list}: {b}");
            }
            if id == "refrigerantcheck" {
                assert_eq!(b["networks"][0]["units"], a["networks"][0]["units"], "{b}");
            }
        }
        assert_eq!(state(&both, "First").len(), state(&both, "Ground").len(), "{x}: what was drawn is on the level of what it joins");
    }
}

#[test]
fn a_riser_takes_the_air_from_one_storey_to_the_other() {
    let flow = |riser_on: Option<&str>, incoming: Option<f64>| {
        let mut s = building();
        on(&mut s, "Ground");
        run(&mut s, "ahuadd", json!({"at": [0, 0], "type": "supplyUnit"}));
        run(&mut s, "ductadd", json!({"points": [[1300, 0], [4000, 0], [9000, 0]], "air": "supply"}));
        run(&mut s, "airterminaladd", json!({"at": [4000, 0], "flow": 100, "air": "supply", "type": "squareCeiling"}));
        let riser = riser_on.map(|level| {
            on(&mut s, level);
            run(&mut s, "riseradd", json!({"at": [9000, 0], "width": 600, "depth": 400, "air": "supply", "incomingFlow": incoming}))
        });
        on(&mut s, "First");
        run(&mut s, "ductadd", json!({"points": [[9100, 0], [9100, 5000]], "air": "supply"}));
        run(&mut s, "airterminaladd", json!({"at": [9100, 5000], "flow": 250, "air": "supply", "type": "squareCeiling"}));
        on(&mut s, "");
        let out = run(&mut s, "ductsize", json!({}));
        let carried = riser.and_then(|r| cadcraft_doc::riser_of(s.doc().unwrap().entity(hd(&r)).unwrap()).unwrap().flow_m3h);
        (out["networks"][0]["totalFlow"].as_f64().unwrap(), carried)
    };
    assert_eq!(flow(None, None), (100.0, None), "without a riser the storeys do not meet");
    for level in ["Ground", "First"] {
        assert_eq!(flow(Some(level), None), (350.0, Some(250.0)), "the riser on {level}");
    }
    // The flow of the other floors typed on it: it stands for them, they are not counted twice.
    assert_eq!(flow(Some("Ground"), Some(600.0)).0, 700.0);
}

#[test]
fn a_pipe_riser_takes_the_water_from_one_storey_to_the_other() {
    let load = |riser: bool| {
        let mut s = building();
        // The far storey is drawn first: the network still starts at its source.
        on(&mut s, "First");
        run(&mut s, "pipeadd", json!({"points": [[5000, 0], [5000, 4000]], "service": "chilledWater", "load": 25}));
        on(&mut s, "Ground");
        run(&mut s, "pipeadd", json!({"points": [[0, 0], [5000, 0]], "service": "chilledWater", "source": true}));
        if riser {
            run(&mut s, "piperiseradd", json!({"points": [[4700, -200], [5300, -200], [5300, 200], [4700, 200]], "lines": ["CHW-S", "CHW-R"]}));
        }
        let out = run(&mut s, "pipesize", json!({}));
        let loads: Vec<f64> = out["networks"].as_array().unwrap().iter().map(|n| n["totalLoad"].as_f64().unwrap()).collect();
        (loads, out["risers"][0]["lines"][0]["load"].as_f64())
    };
    assert_eq!(load(false).0, [0.0], "without a riser the storeys do not meet");
    assert_eq!(load(true), (vec![25.0], Some(25.0)));
}

#[test]
fn a_pipe_riser_takes_the_refrigerant_to_the_units_of_the_other_storey() {
    let units = |riser: bool| {
        let mut s = building();
        on(&mut s, "Ground");
        run(&mut s, "equipmentadd", json!({"at": [0, 0], "kind": "vrfOutdoor", "capacityKw": 8}));
        run(&mut s, "pipeadd", json!({"points": [[400, 0], [5000, 0]], "service": "refrigerantPair"}));
        if riser {
            run(&mut s, "piperiseradd", json!({"points": [[4700, -200], [5300, -200], [5300, 200], [4700, 200]], "lines": ["REF"]}));
        }
        on(&mut s, "First");
        run(&mut s, "pipeadd", json!({"points": [[5100, 0], [5100, 6000]], "service": "refrigerantPair"}));
        run(&mut s, "equipmentadd", json!({"at": [5100, 6000], "kind": "cassette", "capacityKw": 2.5}));
        let r = run(&mut s, "refrigerantcheck", json!({}));
        (r["networks"][0]["units"].as_u64().unwrap(), r["unconnected"].as_array().unwrap().len())
    };
    assert_eq!((units(false), units(true)), ((0, 1), (1, 0)));
}

#[test]
fn a_run_drawn_with_no_current_level_takes_the_level_of_what_it_starts_on() {
    let mut s = building();
    on(&mut s, "Ground");
    run(&mut s, "ductadd", json!({"points": [[0, 0], [8000, 0]], "air": "supply"}));
    run(&mut s, "pipeadd", json!({"points": [[0, 5000], [8000, 5000]], "service": "chilledWater"}));
    on(&mut s, "");
    let made = [
        run(&mut s, "ductadd", json!({"points": [[4000, 0], [4000, 2000]], "air": "supply"})),
        run(&mut s, "ductaccessoryadd", json!({"at": [2000, 0], "type": "damper"})),
        run(&mut s, "pipeadd", json!({"points": [[4000, 5000], [4000, 7000]], "service": "chilledWater"})),
        run(&mut s, "pipepartadd", json!({"at": [2000, 5000], "kind": "checkValve"})),
    ];
    let d = s.doc().unwrap();
    for m in &made {
        assert_eq!(level_of(d.entity(hd(m)).unwrap()).as_deref(), Some("Ground"), "{m}");
    }
    let free = run(&mut s, "ductadd", json!({"points": [[20000, 0], [24000, 0]]}));
    assert_eq!(level_of(s.doc().unwrap().entity(hd(&free)).unwrap()), None, "one that joins nothing is on none");
}

/// A room 5 m deep with its walls and its window, `wide` mm from the left.
fn room(s: &mut Session, level: &str, wide: i32) {
    on(s, level);
    let south = run(s, "walladd", json!({"points": [[0, 0], [wide, 0]]}));
    for w in [[[wide, 0], [wide, 5000]], [[wide, 5000], [0, 5000]], [[0, 5000], [0, 0]]] {
        run(s, "walladd", json!({ "points": w }));
    }
    run(s, "openingadd", json!({"wall": south["handle"], "distance": 1500, "from": "start", "type": "window", "width": 1200}));
    let points = [[100, 100], [wide - 100, 100], [wide - 100, 4900], [100, 4900]];
    run(s, "spaceadd", json!({"points": points, "name": level, "use": "office", "ceilingHeight": 2.5}));
}

#[test]
fn a_room_loses_through_the_walls_of_its_own_storey_and_nothing_to_the_heated_room_above_or_below() {
    let ask = || json!({"roof": "flat", "groundFloor": true, "floorOver": "outside"});
    let load = |upper: Option<i32>, command: &str| {
        let mut s = building();
        room(&mut s, "Ground", 8000);
        if let Some(wide) = upper {
            room(&mut s, "First", wide);
        }
        let out = run(&mut s, command, if command == "heatload" { ask() } else { json!({"roof": "flat"}) });
        let of = |name: &str| out["rooms"].as_array().unwrap().iter().find(|r| r["name"] == name).cloned().unwrap_or_default();
        (of("Ground"), of("First"))
    };
    let n = |v: &Value, key: &str| v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"));
    let (alone, _) = load(None, "heatload");
    let (low, high) = load(Some(8000), "heatload");
    for key in ["walls", "windows", "doors"] {
        assert_eq!((n(&low, key), n(&high, key)), (n(&alone, key), n(&alone, key)), "{key}");
    }
    assert!(n(&alone, "windows") > 0.0 && n(&alone, "roof") > 0.0 && n(&alone, "floor") > 0.0, "{alone}");
    assert_eq!((n(&low, "roof"), n(&high, "floor")), (0.0, 0.0), "a heated room on the other side");
    assert_eq!((n(&low, "floor"), n(&high, "roof")), (n(&alone, "floor"), n(&alone, "roof")));
    assert!(n(&low, "total") < n(&alone, "total"));
    // The storey above goes over a part of the room only.
    let (low, high) = load(Some(4000), "heatload");
    assert!(n(&low, "roof") > 0.0 && n(&low, "roof") < n(&alone, "roof") && n(&high, "floor") == 0.0, "{low}");
    let ((alone, _), (low, high)) = (load(None, "coolload"), load(Some(8000), "coolload"));
    assert!(n(&low, "peak") < n(&alone, "peak"), "no sun on a roof that is a floor: {low}");
    assert_eq!(n(&high, "peak"), n(&alone, "peak"));
}

#[test]
fn the_file_for_thermal_calculation_puts_each_opening_on_its_storey_and_a_roof_only_where_nothing_is_above() {
    let mut s = building();
    room(&mut s, "Ground", 8000);
    room(&mut s, "First", 8000);
    run(&mut s, "heatload", json!({"roof": "flat", "groundFloor": true}));
    let model = s.doc().unwrap().to_gbxml("Test").unwrap();
    let count = |what: &str| model.xml.matches(what).count();
    assert_eq!((model.openings, model.openings_left), (2, 0));
    assert_eq!((count("surfaceType=\"Roof\""), count("surfaceType=\"Ceiling\"")), (1, 1));
    // Alone on the ground, the room under it goes beyond what is above: its roof is one.
    let mut s = building();
    room(&mut s, "Ground", 8000);
    room(&mut s, "First", 3000);
    run(&mut s, "heatload", json!({"roof": "flat"}));
    assert_eq!(s.doc().unwrap().to_gbxml("Test").unwrap().xml.matches("surfaceType=\"Roof\"").count(), 2);
}

/// The ends of runs drawn at the same place on two storeys: a grip takes those of its storey along, not the others.
#[test]
fn a_grip_moves_the_runs_of_its_storey_only() {
    for (add, more) in [("ductadd", json!({"diameter": 200})), ("pipeadd", json!({"service": "hotWater"})), ("trunkingadd", json!({"usage": "clim"}))]
    {
        let mut s = building();
        let mut first = Value::Null;
        for level in ["Ground", "First"] {
            on(&mut s, level);
            for points in [[[0, 0], [3000, 0]], [[3000, 0], [3000, 3000]]] {
                let mut p = more.clone();
                p["points"] = json!(points);
                run(&mut s, add, p);
            }
            if level == "Ground" {
                first = json!(s.doc().unwrap().model.iter().next().unwrap().handle.hex());
            }
        }
        on(&mut s, "Ground");
        let (ground, above) = (state(&s, "Ground"), state(&s, "First"));
        run(&mut s, "grip.stretch", json!({"handle": first, "index": 2, "to": [3500, 0]}));
        assert_ne!(state(&s, "Ground"), ground, "{add}");
        assert_eq!(state(&s, "First"), above, "{add}");
    }
}

#[test]
fn what_a_room_or_a_duct_meets_is_on_its_storey() {
    let mut s = building();
    for level in ["Ground", "First"] {
        room(&mut s, level, 8000);
    }
    for level in ["Ground", "First"] {
        on(&mut s, level);
        let of = |e: &&std::sync::Arc<cadcraft_doc::Entity>| cadcraft_doc::space_of(e).is_some() && level_of(e).as_deref() == Some(level);
        let room = s.doc().unwrap().model.iter().find(of).unwrap().handle.hex();
        run(&mut s, "sprinklers", json!({ "rooms": [room] }));
    }
    let heads = |s: &mut Session| {
        run(s, "sprinklercheck", json!({"allLevels": true}))["rooms"].as_array().unwrap().iter().map(|r| r["sprinklers"].clone()).collect::<Vec<_>>()
    };
    let once = heads(&mut s);
    let below = |e: &cadcraft_doc::Entity| cadcraft_doc::device_of(e).is_some() && level_of(e).as_deref() == Some("Ground");
    let gone: Vec<String> = s.doc().unwrap().model.iter().filter(|e| below(e)).map(|e| e.handle.hex()).collect();
    run(&mut s, "erase", json!({ "handles": gone }));
    let left = heads(&mut s);
    assert!(once.iter().all(|n| n.as_u64() > Some(0)) && left.contains(&json!(0)) && left != once, "{once:?} {left:?}");
    // Upstairs, a beam and a riser.
    on(&mut s, "First");
    run(&mut s, "beamadd", json!({"points": [[0, 2500], [8000, 2500]], "section": "IPE 240", "elevation": 2.4}));
    run(&mut s, "riseradd", json!({"at": [4000, 1000], "width": 300, "depth": 300, "air": "exhaust"}));
    on(&mut s, "Ground");
    let duct = run(&mut s, "ductadd", json!({"points": [[4000, 500], [4000, 4500]], "diameter": 200, "level": 2.5}));
    assert!(duct["handles"].is_array() || duct["handle"].is_string(), "{duct}");
    assert!(s.doc().unwrap().duct_struct_clashes(50.0).is_empty(), "the beam is a storey higher");
    let slab = run(&mut s, "slabadd", json!({"points": [[0, 0], [8000, 0], [8000, 5000], [0, 5000]]}));
    assert_eq!(run(&mut s, "slabhole", json!({"handle": slab["handle"], "riserHoles": true}))["holes"], 0);
}

/// The objects of `level` as they are, all of them.
fn whole(s: &Session, level: &str) -> Vec<String> {
    s.doc().unwrap().model.iter().filter(|e| level_of(e).as_deref() == Some(level)).map(|e| format!("{e:?}")).collect()
}

/// An office with a network of air, water and its drain, a wall the duct goes through and a room to heat.
fn office(s: &mut Session, level: &str) {
    room(s, level, 8000);
    run(s, "ductadd", json!({"points": [[4000, 2500], [12000, 2500]], "diameter": 200, "air": "supply"}));
    run(s, "pipeadd", json!({"points": [[1000, 4000], [7000, 4000]], "service": "hotWater", "leg": "supply", "source": true}));
    run(s, "trunkingadd", json!({"points": [[1000, 4500], [7000, 4500]], "usage": "perforatedTray", "size": "200x60"}));
    run(s, "fixtureadd", json!({"at": [2000, 1000], "kind": "sink"}));
    run(s, "pipeadd", json!({"points": [[500, 2000], [7000, 2000]], "service": "wasteWater"}));
    run(s, "text", json!({"at": [3000, 3000], "text": "HSP 2.40", "height": 100}));
}

/// The commands that take the whole drawing: the level shown, else each level with nothing mixed, or all of them when asked.
#[test]
fn a_command_for_the_whole_drawing_takes_the_current_level() {
    let heat = |s: &mut Session| {
        run(s, "heatload", json!({"roof": "none", "emitter": "underfloor", "flowTemp": 40, "returnTemp": 35}));
    };
    for (id, ask) in [
        ("ductpieces", json!({})),
        ("supports", json!({"all": true})),
        ("wallholes", json!({})),
        ("altitudefill", json!({})),
        ("radiators", json!({})),
        ("underfloor", json!({})),
        ("sprinklers", json!({})),
        ("openingdims", json!({})),
        ("fixtureconnect", json!({})),
        ("trayfill", json!({})),
        ("pipenetwork", json!({})),
        ("pipesize", json!({})),
        ("find", json!({"find": "2.40", "replace": "2.50"})),
    ] {
        let mut one = building();
        office(&mut one, "Ground");
        heat(&mut one);
        let alone = whole(&one, "Ground");
        run(&mut one, id, ask.clone());
        let drawn = whole(&one, "Ground").len();
        assert!(id == "trayfill" || whole(&one, "Ground") != alone, "{id} does nothing here");
        let mut both = building();
        office(&mut both, "Ground");
        office(&mut both, "First");
        heat(&mut both);
        let start = both.doc().unwrap().clone();
        // On the ground floor: as when it is alone, and nothing upstairs.
        on(&mut both, "Ground");
        let above = whole(&both, "First");
        let said = run(&mut both, id, ask.clone());
        assert_eq!((whole(&both, "Ground").len(), whole(&both, "First") == above), (drawn, true), "{id}");
        assert!(id == "find" || said["level"] == "Ground", "{id}: {said}");
        // The whole building, asked for from a level or with none current: each storey gets its own.
        for current in ["First", ""] {
            *both.doc_mut().unwrap() = start.clone();
            on(&mut both, current);
            let mut all = ask.clone();
            if !current.is_empty() {
                all["allLevels"] = json!(true);
            }
            let before = both.doc().unwrap().model.iter().count();
            run(&mut both, id, all);
            let (low, high) = (whole(&both, "Ground").len(), whole(&both, "First").len());
            assert_eq!((low, high), (drawn, drawn), "{id}, {current:?} current");
            assert_eq!(both.doc().unwrap().model.iter().count() - before, 2 * (drawn - alone.len()), "{id}: all on a level");
        }
    }
}

/// The checks and the takeoffs: the current level gives what it gives alone, and the whole building mixes nothing.
#[test]
fn a_count_is_about_the_current_level_or_each_level_apart() {
    let fit = |s: &mut Session, level: &str| {
        office(s, level);
        let of = |e: &&std::sync::Arc<cadcraft_doc::Entity>| cadcraft_doc::space_of(e).is_some() && level_of(e).as_deref() == Some(level);
        let room = s.doc().unwrap().model.iter().find(of).unwrap().handle.hex();
        run(s, "spaceedit", json!({"handle": room, "name": "Office"}));
        run(s, "elecdeviceadd", json!({"at": [3000, 2000], "kind": "downlight", "flux": 900, "circuit": "TD1-C1", "power": 50}));
        run(s, "elecdeviceadd", json!({"at": [3000, 1000], "kind": "exitSign"}));
        run(s, "elecdeviceadd", json!({"at": [500, 500], "kind": "panel", "name": "TD1"}));
        run(s, "sprinklers", json!({}));
    };
    let (mut one, mut both) = (building(), building());
    fit(&mut one, "Ground");
    fit(&mut both, "Ground");
    fit(&mut both, "First");
    let rooms = |v: &Value| -> Vec<Value> {
        let list = v["rooms"].as_array().or(v["spaces"].as_array()).unwrap().iter().cloned();
        list.map(|mut r| {
            r["handle"].take();
            r
        })
        .collect()
    };
    on(&mut both, "Ground");
    let before = both.doc().unwrap().clone();
    for id in ["lightingcheck", "emergencycheck", "sprinklercheck", "roomcheck", "archtakeoff"] {
        let alone = rooms(&run(&mut one, id, json!({})));
        assert_eq!(alone.len(), 1, "{id}");
        let said = run(&mut both, id, json!({}));
        assert_eq!((rooms(&said), &said["level"]), (alone.clone(), &json!("Ground")), "{id}");
        // The whole building: the same twice, each room with its level.
        let all = rooms(&run(&mut both, id, json!({"allLevels": true})));
        assert_eq!(all.len(), 2, "{id}");
        for level in ["Ground", "First"] {
            let mut same = all.iter().find(|r| r["level"] == level).unwrap_or_else(|| panic!("{id} {level}")).clone();
            same["level"] = json!("Ground");
            assert_eq!(same, alone[0], "{id} {level}");
        }
    }
    for (id, figure) in [
        ("hvactakeoff", "/totals/ductLengthM"),
        ("hvactakeoff", "/totals/pipeLengthM"),
        ("electakeoff", "/installedPowerW"),
        ("structtakeoff", "/slabAreaM2"),
        ("archtakeoff", "/totals/wallLengthM"),
    ] {
        let n = |s: &mut Session, p: Value| run(s, id, p).pointer(figure).and_then(Value::as_f64).unwrap_or_else(|| panic!("{id} {figure}"));
        let (alone, here, all) = (n(&mut one, json!({})), n(&mut both, json!({})), n(&mut both, json!({"allLevels": true})));
        assert_eq!((here, all), (alone, 2.0 * alone), "{id} {figure}");
        if id != "structtakeoff" && id != "archtakeoff" {
            assert_eq!(n(&mut both, json!({"level": "First"})), alone, "{id}: the level named");
        }
    }
    let levels = run(&mut both, "hvactakeoff", json!({"allLevels": true}))["levels"].clone();
    assert_eq!(levels.as_array().map(Vec::len), Some(both.doc().unwrap().levels.len()), "{levels}");
    // One name on two storeys is no mistake; one board twice is told, and its circuit stays whole.
    let twice = |v: &Value| v["issues"].as_array().unwrap().iter().any(|i| i["kind"] == "roomNameTwice");
    assert!(!twice(&run(&mut both, "plancheck", json!({"allLevels": true}))));
    let told = |v: &Value| v["warnings"].to_string().contains("TD1 is drawn 2 times");
    assert!(told(&run(&mut both, "circuitcheck", json!({}))) && !told(&run(&mut one, "circuitcheck", json!({}))));
    assert!(both.doc().unwrap().model == before.model, "a count changes nothing");
}

/// The definition of a block two storeys share is not changed from one of them.
#[test]
fn set_by_layer_keeps_the_blocks_of_the_other_storey() {
    let mut s = building();
    on(&mut s, "Ground");
    let made = run(&mut s, "airterminaladd", json!({"at": [2000, 2000], "flow": 120}));
    run(&mut s, "copy", json!({"handles": made["handles"], "from": [0, 0], "to": [0, 100]}));
    let copy = s.doc().unwrap().model.iter().last().unwrap().handle.hex();
    run(&mut s, "levelset", json!({"handle": copy, "level": "First"}));
    let of = |e: &&std::sync::Arc<cadcraft_doc::Entity>| level_of(e).as_deref() == Some("Ground");
    let here: Vec<String> = s.doc().unwrap().model.iter().filter(of).map(|e| e.handle.hex()).collect();
    let block = |s: &Session| {
        let d = s.doc().unwrap();
        let cadcraft_doc::EntityKind::Insert(i) = &d.model.iter().next().unwrap().kind else { panic!() };
        format!("{:?}", d.block(&i.block))
    };
    let blocks: std::collections::BTreeSet<String> =
        s.doc().unwrap().model.iter().filter_map(|e| if let cadcraft_doc::EntityKind::Insert(i) = &e.kind { Some(i.block.clone()) } else { None }).collect();
    let was = block(&s);
    let r = run(&mut s, "setbylayer", json!({ "handles": here }));
    assert_eq!((blocks.len(), block(&s) == was, r["blocksShared"].as_u64()), (1, true, Some(1)), "{r}");
    on(&mut s, "");
    run(&mut s, "setbylayer", json!({ "handles": here }));
    assert_ne!(block(&s), was, "all the levels shown");
}

#[test]
fn blocks_are_counted_on_the_current_level() {
    let mut s = building();
    run(&mut s, "line", json!({"points": [[0, 0], [100, 0]]}));
    let line = s.doc().unwrap().model.iter().last().unwrap().handle.hex();
    run(&mut s, "block", json!({"name": "Seat", "base": [0, 0], "handles": [line], "keep": "delete"}));
    for (level, n) in [("Ground", 2), ("First", 1)] {
        on(&mut s, level);
        for x in 0..n {
            run(&mut s, "insert", json!({"name": "Seat", "at": [x * 1000, 0]}));
        }
    }
    for (ask, n) in [(json!({"block": "Seat"}), 1), (json!({"block": "Seat", "allLevels": true}), 3)] {
        assert_eq!(run(&mut s, "count", ask)["count"], n);
    }
    assert_eq!(run(&mut s, "counttable", json!({"at": [0, 5000]}))["level"], "First");
}
