//! Lifts, rail supports, stands and walkways: what a review of them found.

use cadcraft_doc::{Handle, elevator_of, rack_of, walk_of};
use cadcraft_engine::{Input, Session};
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn add(s: &mut Session, cmd: &str, p: Value) -> Handle {
    let r = s.execute(cmd, &p).unwrap();
    Handle::parse_hex(r["handle"].as_str().or(r["handles"][0].as_str()).unwrap()).unwrap()
}

#[test]
fn a_lift_starts_at_the_lowest_storey_and_its_door_fits_the_car() {
    let mut s = session();
    for (n, z) in [("R+2", 6000.0), ("R+3", 9000.0)] {
        s.execute("leveladd", &json!({ "name": n, "elevation": z })).unwrap();
    }
    s.execute("levelcurrent", &json!({ "name": "" })).unwrap();
    let h = add(&mut s, "elevatoradd", json!({ "at": [0, 0] }));
    let lift = |s: &Session| elevator_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!(lift(&s).elevation_mm, 6000.0);
    s.execute("elevatoredit", &json!({ "handles": [h.hex()], "carHeight": 1900 })).unwrap();
    assert!(lift(&s).door_height_mm <= 1900.0);
    assert!(s.execute("elevatoredit", &json!({ "handles": [h.hex()], "doorHeight": 2100 })).is_err());
}

#[test]
fn a_frame_on_the_floor_is_on_the_floor_unless_its_height_is_given() {
    let mut s = session();
    for (said, z) in [(json!({ "at": [0, 0], "mount": "floor" }), 0.0), (json!({ "at": [0, 0], "mount": "floor", "elevation": 0.5 }), 500.0)] {
        let h = add(&mut s, "railsupportadd", said);
        assert_eq!(rack_of(s.doc().unwrap().entity(h).unwrap()).unwrap().elevation_mm, z);
    }
}

#[test]
fn a_run_askew_weighs_more_and_one_that_slopes_is_held_where_it_crosses() {
    let mut s = session();
    let row = |s: &mut Session, y: i32| {
        let r = json!({ "at": [1000, y], "to": [7000, y], "span": 1000, "spacing": 6000, "elevation": 2.5 });
        let h = add(s, "railsupportadd", r);
        let p = rack_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
        s.doc().unwrap().rack_load(&p, cadcraft_geom::Vec2::new(1000.0, f64::from(y)), 0.0, 0)
    };
    let duct = |points: Value| json!({ "points": points, "width": 300, "height": 200, "altitude": 2.5 });
    s.execute("ductadd", &duct(json!([[0, 0], [8000, 0]]))).unwrap();
    // At 45 degrees, over the first support only.
    s.execute("ductadd", &duct(json!([[0, 19000], [2000, 21000]]))).unwrap();
    let (straight, askew) = (row(&mut s, 0), row(&mut s, 20000));
    assert!((askew.kg / straight.kg - 2f64.sqrt()).abs() < 1e-6, "{straight:?} {askew:?}");
}

#[test]
fn a_unit_stands_on_its_own_roof_and_not_on_the_one_over_it() {
    let mut s = session();
    let outline = json!([[-6000, -4000], [6000, -4000], [6000, 4000], [-6000, 4000]]);
    for z in [3, 12] {
        s.execute("roofadd", &json!({ "points": outline, "kind": "gable", "pitch": 25, "elevation": z })).unwrap();
    }
    // Under both, it goes on the first one; raised over that one, it stays on it.
    let unit = add(&mut s, "equipmentadd", json!({ "at": [0, -2000], "kind": "splitOutdoor" }));
    s.execute("stand", &json!({ "handles": [unit.hex()], "kind": "pitched" })).unwrap();
    let low = s.doc().unwrap().unit_low_mm(unit).unwrap();
    assert!(low > 3000.0 && low < 6000.0, "{low}");
    s.execute("stand", &json!({ "handles": [unit.hex()], "height": 900 })).unwrap();
    let higher = s.doc().unwrap().unit_low_mm(unit).unwrap();
    assert!(higher > low && higher < 6000.0, "{higher}");
}

#[test]
fn the_prompts_of_a_stand_leave_a_unit_over_its_roof_at_its_altitude() {
    let mut s = session();
    let unit = add(&mut s, "ahuadd", json!({ "at": [0, 0], "type": "supplyUnit", "altitude": 0.6 }));
    s.start("stand").unwrap();
    s.input(Input::Pick(vec![unit])).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.doc().unwrap().unit_stand(unit).unwrap().is_some());
    assert_eq!(s.doc().unwrap().unit_low_mm(unit), Some(600.0));
}

#[test]
fn a_model_leaves_a_walkway_its_width_and_its_ways_up() {
    let mut s = session();
    let path = json!([[0, 0], [5000, 0]]);
    let stair = |w: i32| json!([{ "kind": "stair", "edge": "start", "width": w }]);
    let model = add(&mut s, "walkwayadd", json!({ "points": path, "width": 800, "accesses": stair(800), "floor": "wood" }));
    let own = add(&mut s, "walkwayadd", json!({ "points": path, "width": 1400, "accesses": stair(1200) }));
    let m = s.execute("walkwaymodel", &json!({ "handle": model.hex() })).unwrap()["model"].clone();
    s.execute("walkwayedit", &json!({ "handles": [own.hex()], "model": m })).unwrap();
    let of = |h: Handle| walk_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!((of(own).width_mm, of(own).accesses[0].width_mm), (1400.0, 1200.0));
    assert_eq!(of(own).floor, of(model).floor);
    assert!(s.execute("walkwayedit", &json!({ "handles": [own.hex()], "height": 80 })).is_err());
}
