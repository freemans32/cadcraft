//! ELEVATORADD and ELEVATOREDIT: a lift, its shaft, and what reads them.

use cadcraft_doc::{Drawing, ElevatorParams, Handle, Space, elevator_of};
use cadcraft_engine::Session;
use serde_json::json;

fn session() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn lift(s: &Session, h: Handle) -> ElevatorParams {
    elevator_of(s.doc().unwrap().entity(h).unwrap()).expect("a lift")
}

fn add(s: &mut Session, p: serde_json::Value) -> Handle {
    let r = s.execute("elevatoradd", &p).unwrap();
    Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap()
}

#[test]
fn a_lift_has_the_car_of_its_load_and_serves_the_storeys_of_the_drawing() {
    let mut s = session();
    for (n, z) in [("RDC", 0.0), ("R+1", 3000.0), ("R+2", 6200.0)] {
        s.execute("leveladd", &json!({ "name": n, "elevation": z })).unwrap();
    }
    let (small, big) = (add(&mut s, json!({ "at": [0, 0], "load": 450 })), add(&mut s, json!({ "at": [9000, 0], "load": 1000, "angle": 90 })));
    let (a, b) = (lift(&s, small), lift(&s, big));
    assert!((a.travel_mm - 6200.0).abs() < 1e-6 && a.stops == 3);
    assert!(b.car_depth_mm > a.car_depth_mm && b.shaft_depth_mm > b.car_depth_mm && b.persons() > a.persons() && a.wheelchair());
    // Every line of it stays in its shaft but the text.
    let d = s.doc().unwrap();
    assert!(b.plan_mm()[1].0.x > 0.0 && b.plan_mm()[1].1.y < b.plan_mm()[0].1.y);
    let sheet = d.struct_takeoff(&Space::Model).lifts;
    assert_eq!(sheet.len(), 2);
    // Another car keeps the room round it; an edit that cannot be built changes nothing.
    let own = add(&mut s, json!({ "at": [20000, 0], "car": "1300x1500", "name": "MC1" }));
    assert!(lift(&s, own).shaft_width_mm >= 1300.0 + 400.0 && lift(&s, own).name == "MC1");
    s.execute("elevatoredit", &json!({ "handles": [own.hex()], "door": 1000, "doorType": "centre", "through": true, "stops": 2 })).unwrap();
    let edited = lift(&s, own);
    // The counterweight on the other side: the shaft is the other way about the door.
    s.execute("elevatoredit", &json!({ "handles": [own.hex()], "counterweight": "right" })).unwrap();
    let (was, now) = (edited.plan_mm()[0], lift(&s, own).plan_mm()[0]);
    assert!((was.0.y + now.1.y).abs() < 1e-6 && (was.1.y + now.0.y).abs() < 1e-6);
    s.execute("elevatoredit", &json!({ "handles": [own.hex()], "counterweight": "left" })).unwrap();
    assert!(edited.through && edited.stops == 2 && edited.door_mm == 1000.0);
    for bad in [json!({ "shaft": "1000x1000" }), json!({ "door": 1400 }), json!({ "stops": 1 }), json!({ "car": "big" }), json!({ "travel": -3 })] {
        let mut p = bad;
        p["handles"] = json!([own.hex()]);
        assert!(s.execute("elevatoredit", &p).is_err(), "{p}");
    }
    assert_eq!(lift(&s, own), edited);
}

#[test]
fn nothing_goes_through_the_shaft_of_a_lift() {
    let mut s = session();
    add(&mut s, json!({ "at": [3000, 0] }));
    s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "diameter": 200, "altitude": 2.5 })).unwrap();
    let met: Vec<&str> = s.doc().unwrap().run_clashes(0.0).clashes.iter().flat_map(|c| [c.kinds.0.name(), c.kinds.1.name()]).collect();
    assert!(met.contains(&"lift") && met.contains(&"duct"), "{met:?}");
    let r = s.execute("autoroute", &json!({ "from": [0, 200], "to": [8000, 200], "altitude": 2.0, "preview": true })).unwrap();
    assert!(r["points"].as_array().unwrap().len() > 2, "{r}");
}

#[test]
fn the_prompts_place_a_lift_with_its_load() {
    let mut s = session();
    s.start("elevatoradd").unwrap();
    for t in ["Load", "1275", "0,0", "0,5000"] {
        s.cmdline(t).unwrap();
    }
    let d = s.doc().unwrap();
    let all: Vec<_> = d.model.iter().filter_map(|e| elevator_of(e)).collect();
    assert!(all.len() == 1 && all[0].load_kg == 1275.0);
}
