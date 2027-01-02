//! What a review of the circuits, electric and of water, found.

use cadcraft_doc::{Drawing, Handle, PipeSizingParams, device_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn hd(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

/// A circuit of two runs of `length` mm each that feeds a load of `kw`.
fn circuit(s: &mut Session, length: f64, kw: f64) -> Vec<Value> {
    let r = s.execute("cableadd", &json!({ "points": [[0, 0], [length, 0], [2.0 * length, 0]], "circuit": "TD1-C1", "protection": 16 })).unwrap();
    s.execute("elecdeviceadd", &json!({ "at": [2.0 * length, 0], "kind": "socket", "circuit": "TD1-C1", "power": kw * 1000.0 })).unwrap();
    r["handles"].as_array().unwrap().clone()
}

fn check(s: &mut Session, p: Value) -> Value {
    let r = s.execute("circuitcheck", &p).unwrap();
    r["circuits"].as_array().unwrap().iter().find(|c| c["name"] == "TD1-C1").unwrap().clone()
}

#[test]
fn a_circuit_renamed_takes_the_board_it_feeds_with_it_and_each_object_counts_once() {
    let mut s = metric();
    circuit(&mut s, 5000.0, 1.0);
    let board = s.execute("elecdeviceadd", &json!({ "at": [0, 5000], "kind": "distributionBoard", "name": "TD2", "circuit": "TD1-C1" })).unwrap();
    let r = s.execute("circuitedit", &json!({ "name": "TD1-C1", "rename": "TD1-C2" })).unwrap();
    assert_eq!(r["changed"], 4, "two cables, the socket and the board");
    assert_eq!(device_of(s.doc().unwrap().entity(hd(&board["handles"][0])).unwrap()).unwrap().circuit, "TD1-C2");
}

#[test]
fn a_new_device_never_takes_the_tag_of_one_that_is_there_and_an_assignment_says_its_circuit() {
    let mut s = metric();
    let add = |s: &mut Session, x: i32| {
        hd(&s.execute("elecdeviceadd", &json!({ "at": [x, 0], "kind": "socket", "circuit": "TD1-C1" })).unwrap()["handles"][0])
    };
    let name = |s: &Session, h: Handle| device_of(s.doc().unwrap().entity(h).unwrap()).unwrap().name;
    let (first, second) = (add(&mut s, 0), add(&mut s, 1000));
    s.execute("erase", &json!({ "handles": [first.hex()] })).unwrap();
    let third = add(&mut s, 2000);
    assert_ne!(name(&s, third), name(&s, second));
    assert!(s.execute("circuitassign", &json!({ "handles": [second.hex()] })).is_err());
    assert_eq!(device_of(s.doc().unwrap().entity(second).unwrap()).unwrap().circuit, "TD1-C1");
}

#[test]
fn the_worst_run_of_a_circuit_sizes_it() {
    let mut s = metric();
    let runs = circuit(&mut s, 2000.0, 1.0);
    let before = check(&mut s, json!({}))["thermalSectionMm2"].as_f64().unwrap();
    s.execute("elecedit", &json!({ "handle": runs[1], "ambient": 60, "grouped": 9 })).unwrap();
    assert!(check(&mut s, json!({}))["thermalSectionMm2"].as_f64().unwrap() > before);
}

#[test]
fn no_section_is_given_when_none_keeps_the_voltage_and_a_weak_source_is_told() {
    let mut s = metric();
    circuit(&mut s, 5_000_000.0, 3.0);
    let c = check(&mut s, json!({}));
    assert!(c["thermalSectionMm2"].is_number() && c["requiredSectionMm2"].is_null(), "{c}");

    let mut s = metric();
    circuit(&mut s, 5000.0, 1.0);
    let said = |c: &Value| c["warnings"].to_string().contains("too weak");
    let (strong, weak) = (check(&mut s, json!({})), check(&mut s, json!({ "sourceKa": 0.1 })));
    assert!(!said(&strong) && said(&weak), "{weak}");
    assert!(weak["ikMinA"].as_f64().unwrap() <= 1000.0 * weak["ikMaxKa"].as_f64().unwrap() + 10.0);
}

#[test]
fn a_loss_typed_on_either_leg_counts_once() {
    // The supply and the return, each of one pipe or of two; where the loss is typed: on the return, at its source or at its end.
    for (supply, back, at) in [(1, 1, 0), (1, 2, 0), (1, 2, 1), (2, 1, 0), (2, 2, 0), (2, 2, 1)] {
        let loss = |typed: bool| {
            let mut s = metric();
            let mut leg = |leg: &str, y: i32, n: i32| {
                let pts: Vec<Value> = (0..=n).map(|i| json!([10_000 * i / n, y])).collect();
                let p = json!({ "points": pts, "service": "chilledWater", "leg": leg, "network": "N", "load": 10, "source": true });
                s.execute("pipeadd", &p).unwrap()["handles"].as_array().unwrap().clone()
            };
            leg("supply", 0, supply);
            let returns = leg("return", 2000, back);
            if typed {
                s.execute("pipeedit", &json!({ "handle": returns[at], "deviceLoss": 20 })).unwrap();
            }
            let c = s.doc().unwrap().water_circuits(&PipeSizingParams::default()).unwrap();
            assert_eq!(c.len(), 1);
            c[0].loss_kpa
        };
        let more = loss(true) - loss(false);
        assert!((more - 20.0).abs() < 1e-6, "{supply} and {back} pipes, on {at}: {more}");
    }
}

#[test]
fn a_sloping_trunking_keeps_to_its_side_and_an_elbow_needs_runs_that_meet() {
    let mut s = metric();
    let add = |s: &mut Session, p: Value| s.execute("trunkingadd", &p).unwrap()["handles"].as_array().unwrap().iter().map(hd).collect::<Vec<_>>();
    let start = |s: &Session, h: Handle| s.doc().unwrap().trunking_ends(h).unwrap().1;
    let slope = json!({ "points": [[0, 0]], "rise": 1, "steepness": 45, "angle": 0, "justification": "left" });
    let side = add(&mut s, slope)[0];
    let flat = add(&mut s, json!({ "points": [[0, 0], [1000, 0]], "justification": "left" }))[0];
    assert!(start(&s, side).near(start(&s, flat), 1e-6), "{:?} {:?}", start(&s, side), start(&s, flat));

    let elbows = |from: f64| {
        let mut s = metric();
        add(&mut s, json!({ "points": [[-3000, 0], [0, 0]], "level": 0 }));
        add(&mut s, json!({ "points": [[0, 0]], "level": from, "rise": 1, "steepness": 45, "angle": 0 }));
        s.doc().unwrap().trunking_quantities(Default::default()).iter().map(|q| q.rise_elbows).sum::<usize>()
    };
    assert_eq!((elbows(0.0), elbows(3.0)), (1, 0));
}
