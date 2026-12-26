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
    run(&mut s, "leveladd", json!({"name": "First", "height": 2600}));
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
