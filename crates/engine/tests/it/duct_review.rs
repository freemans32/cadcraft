//! What a review of the duct commands found: each was wrong once.

use cadcraft_doc::{AirDirection, Handle, accessory_of, duct_of};
use cadcraft_engine::{Input, Session};
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    s
}

fn duct(s: &mut Session, p: Value) -> Handle {
    let before: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.execute("ductadd", &p).unwrap();
    s.doc().unwrap().model.iter().filter(|e| duct_of(e).is_some()).map(|e| e.handle).find(|h| !before.contains(h)).unwrap()
}

#[test]
fn a_command_that_fails_half_way_leaves_the_drawing_as_it_was() {
    let mut s = session();
    let a = duct(&mut s, json!({ "points": [[0, 0], [4000, 0]], "diameter": 200 }));
    let b = duct(&mut s, json!({ "points": [[0, 20], [4000, 20]], "diameter": 400 }));
    let before = s.doc().unwrap().clone();
    // The gap is drawn, then the elbows are refused: parallel ducts do not cross.
    assert!(s.execute("ductcross", &json!({ "under": a.hex(), "over": b.hex(), "jog": "over" })).is_err());
    assert!(s.doc().unwrap().duct_ends(a) == before.duct_ends(a), "no gap is left");
    let count = s.doc().unwrap().model.len();
    assert!(s.execute("ductaccessoryadd", &json!({ "at": [1000, 0], "type": "vavBox", "minFlow": -1 })).is_err());
    assert_eq!(s.doc().unwrap().model.len(), count);
}

#[test]
fn a_parameter_of_the_wrong_sort_is_refused_and_the_noise_of_a_new_accessory_is_kept() {
    let mut s = session();
    let a = duct(&mut s, json!({ "points": [[0, 0], [4000, 0]], "diameter": 200 }));
    let b = duct(&mut s, json!({ "points": [[2000, -2000], [2000, 2000]], "diameter": 200 }));
    for (id, bad) in [
        ("ductcross", json!({ "under": a.hex() })),
        ("ductcross", json!({ "under": a.hex(), "over": b.hex(), "jog": true })),
        ("ductaccessoryadd", json!({ "at": [1000, 0], "type": 123 })),
        ("ductaccessoryadd", json!({ "at": [1000, 0], "type": "silencer", "noise": [1, 2, 3, 4, 5, 6, 7, 8, "x"] })),
        ("ductaccessoryadd", json!({ "at": [1000, 0], "type": "damper", "attenuation": [1, 2, 3, 4, 5, 6, 7, 8] })),
    ] {
        assert!(s.execute(id, &bad).is_err(), "{id} {bad}");
    }
    let r = s.execute("ductaccessoryadd", &json!({ "at": [1000, 0], "type": "silencer", "attenuation": [1, 2, 3, 4, 5, 6, 7, 8] })).unwrap();
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    assert!(accessory_of(s.doc().unwrap().entity(h).unwrap()).unwrap().attenuation_db.is_some());
}

#[test]
fn a_sloping_duct_passes_over_or_under_by_the_height_it_has_at_each_crossing() {
    let mut s = session();
    let slope = duct(&mut s, json!({ "points": [[0, 0], [8000, 0]], "diameter": 200, "altitude": 2.0 }));
    s.execute("ductedit", &json!({ "handles": [slope.hex()], "endAltitude": 4.0 })).unwrap();
    let low = duct(&mut s, json!({ "points": [[2000, -2000], [2000, 2000]], "diameter": 200, "altitude": 3.0 }));
    let high = duct(&mut s, json!({ "points": [[6000, -2000], [6000, 2000]], "diameter": 200, "altitude": 3.0 }));
    s.doc_mut().unwrap().cross_ducts_by_altitude(30.0).unwrap();
    let broken = |h| !duct_of(s.doc().unwrap().entity(h).unwrap()).unwrap().gaps_mm.is_empty();
    assert_eq!((broken(slope), broken(low), broken(high)), (true, false, true));
}

#[test]
fn a_duct_that_goes_over_another_clears_it_from_where_both_are() {
    let mut s = session();
    let small = duct(&mut s, json!({ "points": [[0, 0], [9000, 0]], "diameter": 200, "altitude": 3.0 }));
    let big = duct(&mut s, json!({ "points": [[4500, -3000], [4500, 3000]], "diameter": 1000, "altitude": 3.0 }));
    let jog = s.doc_mut().unwrap().jog_duct_around(small, big, false, None, 30.0).unwrap();
    assert!(jog.shift_mm > 1000.0, "its underside goes over the other's top: {}", jog.shift_mm);
}

#[test]
fn clashes_are_found_across_a_long_column_inside_a_slope_and_in_an_unrelated_trunking() {
    let mut s = session();
    let clashes = |s: &Session| s.doc().unwrap().run_clashes(0.0).clashes.len();
    // A pipe that goes up through another laid level above it, side by side.
    s.execute("pipeadd", &json!({ "points": [[0, 0], [8000, 0]], "service": "hotWater", "altitude": 3.0 })).unwrap();
    s.execute("pipeadd", &json!({ "points": [[0, 5], [8000, 5]], "service": "chilledWater", "altitude": 2.0 })).unwrap();
    assert_eq!(clashes(&s), 0);
    let gas = s.doc().unwrap().model.iter().last().unwrap().handle;
    s.execute("pipeedit", &json!({ "handles": [gas.hex()], "endAltitude": 4.0 })).unwrap();
    assert_eq!(clashes(&s), 1);
    // A condensate pipe along its trunking is in it; one square across it is not.
    let mut s = session();
    s.execute("trunkingadd", &json!({ "points": [[0, 0], [8000, 0]], "usage": "clim", "level": 2.5 })).unwrap();
    s.execute("pipeadd", &json!({ "points": [[1000, 0], [7000, 0]], "service": "condensate", "altitude": 2.52 })).unwrap();
    assert_eq!(clashes(&s), 0);
    s.execute("pipeadd", &json!({ "points": [[4000, -3000], [4000, 3000]], "service": "condensate", "altitude": 2.52 })).unwrap();
    assert!(clashes(&s) >= 1);
    // Through the far part of a long column.
    let mut s = session();
    s.execute("columnadd", &json!({ "at": [0, 0], "section": "BA 200x1000", "height": 3000 })).unwrap();
    s.execute("pipeadd", &json!({ "points": [[-2000, 400], [2000, 400]], "service": "hotWater", "altitude": 2.0 })).unwrap();
    assert_eq!(clashes(&s), 1);
}

#[test]
fn the_shaft_of_a_lift_is_kept_clear_on_every_storey_it_goes_through() {
    let mut s = session();
    for (n, z) in [("Ground", 0), ("First", 3000), ("Second", 6000), ("Top", 20000)] {
        s.execute("leveladd", &json!({ "name": n, "elevation": z, "height": 3000 })).unwrap();
    }
    s.execute("levelcurrent", &json!({ "name": "Ground" })).unwrap();
    s.execute("elevatoradd", &json!({ "at": [3000, 0], "travel": 6, "stops": 3 })).unwrap();
    let mut met = Vec::new();
    for n in ["First", "Top"] {
        s.execute("levelcurrent", &json!({ "name": n })).unwrap();
        s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "diameter": 200, "altitude": 2.5 })).unwrap();
        met.push(s.doc().unwrap().run_clashes(0.0).clashes.len());
    }
    assert_eq!(met, [1, 1], "on the first floor, not far above the shaft");
}

#[test]
fn a_duct_end_near_a_zone_does_not_stop_the_cuts_farther_on() {
    let mut s = session();
    duct(&mut s, json!({ "points": [[0, 0], [6000, 0]], "diameter": 800 }));
    s.execute("zoneadd", &json!({ "points": [[300, -2000], [1500, -2000], [1500, 2000], [300, 2000]], "voidHeight": 400 })).unwrap();
    s.execute("ahuadd", &json!({ "at": [-500, 0], "width": 1000, "depth": 600 })).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(r["ducts"], 2, "cut where it leaves the zone, its start being too near the other side: {r}");
}

#[test]
fn deleting_the_marks_keeps_to_the_ducts_already_selected() {
    let mut s = session();
    let a = duct(&mut s, json!({ "points": [[0, 0], [4000, 0]], "diameter": 200 }));
    let b = duct(&mut s, json!({ "points": [[0, 3000], [4000, 3000]], "diameter": 200 }));
    s.execute("ductpieces", &json!({})).unwrap();
    s.set_selection(vec![a]);
    s.start("ductpieces").unwrap();
    s.input(Input::Keyword("Delete".into())).unwrap();
    let mark = |h| duct_of(s.doc().unwrap().entity(h).unwrap()).unwrap().piece_mark;
    assert!(mark(a).is_empty() && !mark(b).is_empty());
}

#[test]
fn a_terminal_takes_the_duct_within_reach_rather_than_a_better_one_too_far() {
    let mut s = session();
    let far = duct(&mut s, json!({ "points": [[0, 3100], [6000, 3100]], "diameter": 200, "air": "extract" }));
    duct(&mut s, json!({ "points": [[0, -1100], [6000, -1100]], "diameter": 200 }));
    s.execute("airterminaladd", &json!({ "at": [3000, 0], "flow": 60, "air": "extract" })).unwrap();
    let r = s.execute("ductconnect", &json!({})).unwrap();
    assert_eq!(r["skipped"].as_array().map(Vec::len), Some(0), "{r}");
    assert_eq!(duct_of(s.doc().unwrap().entity(far).unwrap()).unwrap().air, AirDirection::Extract);
}
