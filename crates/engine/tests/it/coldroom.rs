//! COLDROOM: the balance of a cold room and the equipment it names, which EQUIPMENTADD places.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::json;

#[test]
fn the_equipment_named_for_a_drawn_room_can_be_placed() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let room =
        s.execute("spaceadd", &json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "name": "CF1", "ceilingHeight": 2.6 })).unwrap();
    let drawn =
        s.execute("coldroom", &json!({ "room": room["handle"], "inside": -20, "panel": 120, "floorPanel": 120, "goodsPerDay": 150 })).unwrap();
    let typed = s
        .execute("coldroom", &json!({ "length": 4, "width": 3, "height": 2.6, "inside": -20, "panel": 120, "floorPanel": 120, "goodsPerDay": 150 }))
        .unwrap();
    let power = |v: &serde_json::Value| v["powerKw"].as_f64().unwrap();
    assert!((power(&drawn) - power(&typed)).abs() < 1e-6, "{drawn} / {typed}");
    assert_eq!(drawn["warnings"], json!([]));
    for (key, at) in [("condensingUnit", [6000, 0]), ("unitCooler", [2000, 2700])] {
        let placed = s.execute("equipmentadd", &json!({ "at": at, "model": drawn[key]["model"] })).unwrap();
        assert_eq!(placed["model"], drawn[key]["model"]);
    }
    // They are no part of a comfort cooling network: its rules say nothing of them.
    let checked = s.execute("refrigerantcheck", &json!({})).unwrap();
    assert_eq!(checked["networks"], json!([]), "{checked}");
}

#[test]
fn what_makes_no_sense_is_refused() {
    let mut s = Session::new();
    for p in [
        json!({ "room": "FFFF" }),
        json!({ "length": 4 }),
        json!({ "goods": "bricks" }),
        json!({ "foam": "" }),
        json!({ "coolers": 1.5 }),
        json!({ "inside": 40 }),
        json!({ "colour": "red" }),
    ] {
        assert!(s.execute("coldroom", &p).is_err(), "{p}");
    }
}
