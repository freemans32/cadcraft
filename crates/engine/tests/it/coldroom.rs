//! COLDROOM: the balance of a cold room and the equipment it names, which EQUIPMENTADD places.

use cadcraft_doc::{Drawing, slab_of};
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

#[test]
fn a_room_gets_its_ceiling_and_its_floor_once_and_they_follow_what_is_asked() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let room =
        s.execute("spaceadd", &json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "name": "CF1", "ceilingHeight": 2.6 })).unwrap();
    let slabs = |s: &Session| s.doc().unwrap().model.iter().filter_map(|e| slab_of(e)).collect::<Vec<_>>();
    let first = s.execute("coldroompanels", &json!({ "room": room["handle"], "panel": 80 })).unwrap();
    assert!(first["floor"].is_null());
    let again = s.execute("coldroompanels", &json!({ "room": room["handle"], "panel": 120, "floorPanel": 100, "foam": "polystyrene" })).unwrap();
    assert_eq!(first["ceiling"], again["ceiling"]);
    let all = slabs(&s);
    assert_eq!(all.len(), 2);
    for p in &all {
        assert!((p.area_m2() - 12.0).abs() < 1e-6);
        assert!(p.style.as_ref().unwrap().components[1].name.contains("Polystyrene"));
    }
    // The ceiling is over the height of the room, whatever its thickness.
    let ceiling = all.iter().find(|p| p.elevation_mm > 0.0).unwrap();
    assert!((ceiling.thickness_mm - 120.0).abs() < 1e-6 && (ceiling.elevation_mm - ceiling.thickness_mm - 2600.0).abs() < 1e-6);
    s.undo().unwrap();
    assert_eq!(slabs(&s).len(), 1, "one step back");
    assert!(s.execute("coldroompanels", &json!({ "room": room["handle"], "panel": 5 })).is_err());
}

#[test]
fn the_panels_go_on_the_level_of_their_room_whichever_is_current() {
    let level = |e: &cadcraft_doc::Entity| cadcraft_doc::level_of(e).map(|l| l.to_string());
    let names = ["RDC", "Etage 1", "Etage 2"];
    for current in ["", "RDC", "Etage 1", "Etage 2"] {
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        let mut room = |s: &mut Session| {
            let r = s.execute("spaceadd", &json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "name": "CF" })).unwrap();
            r["handle"].clone()
        };
        // One on no level, then the same on each.
        let mut rooms = vec![room(&mut s)];
        for (i, n) in names.iter().enumerate() {
            s.execute("leveladd", &json!({ "name": n, "elevation": 2800 * i, "height": 2800 })).unwrap();
            s.execute("levelcurrent", &json!({ "name": n })).unwrap();
            rooms.push(room(&mut s));
        }
        s.execute("levelcurrent", &json!({ "name": current })).unwrap();
        for turn in 1..=2 {
            for r in &rooms {
                s.execute("coldroompanels", &json!({ "room": r, "floorPanel": 100 })).unwrap();
            }
            let on: Vec<_> = s.doc().unwrap().model.iter().filter(|e| slab_of(e).is_some()).map(|e| level(e)).collect();
            for l in [None].into_iter().chain(names.map(|n| Some(n.to_string()))) {
                assert_eq!(on.iter().filter(|x| **x == l).count(), 2, "current {current:?}, turn {turn}, {l:?}: {on:?}");
            }
        }
    }
}
