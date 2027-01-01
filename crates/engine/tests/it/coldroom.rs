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
        let room = |s: &mut Session| {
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

#[test]
fn the_parts_of_the_panels_follow_the_corners_the_doors_and_the_ceiling() {
    // A room of 8 m by 3 m inside, its walls of 100 mm drawn on their axis, with a door of 900 mm.
    let build = |notch: bool| {
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        let inside = if notch {
            json!([[0, 0], [8000, 0], [8000, 2000], [7000, 2000], [7000, 3000], [0, 3000]])
        } else {
            json!([[0, 0], [8000, 0], [8000, 3000], [0, 3000]])
        };
        let axis = if notch {
            json!([[-50, -50], [8050, -50], [8050, 2050], [7050, 2050], [7050, 3050], [-50, 3050]])
        } else {
            json!([[-50, -50], [8050, -50], [8050, 3050], [-50, 3050]])
        };
        s.execute(
            "walladd",
            &json!({ "points": axis, "closed": true, "height": 2500, "justification": "center", "style": "Cold room panel, polyurethane" }),
        )
        .unwrap();
        s.execute("openingadd", &json!({ "at": [2000, -50], "type": "door", "width": 900 })).unwrap();
        let room = s.execute("spaceadd", &json!({ "points": inside, "name": "CF", "ceilingHeight": 2.5 })).unwrap()["handle"].clone();
        (s, room)
    };
    let part = |s: &mut Session, name: &str, key: &str| {
        let t = s.execute("structtakeoff", &json!({})).unwrap();
        t["panelParts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|q| q["part"].as_str().unwrap().contains(name))
            .map(|q| q[key].as_f64().unwrap())
            .sum::<f64>()
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02, "{a} for {b}");
    let (mut s, room) = build(false);
    // Without a ceiling: the four corners only, no shell; the door has no skirting.
    near(part(&mut s, "no. 1", "lengthM"), 4.0 * 2.5);
    near(part(&mut s, "Skirting", "lengthM"), 22.0 - 0.9);
    near(part(&mut s, "Outside", "lengthM"), 4.0 * 2.5);
    assert_eq!(part(&mut s, "shell", "count"), 0.0);
    let ceiling = s.execute("coldroompanels", &json!({ "room": room })).unwrap()["ceiling"].clone();
    near(part(&mut s, "no. 1", "lengthM"), 4.0 * 2.5 + 22.0);
    near(part(&mut s, "no. 2", "lengthM"), 4.0 * 2.5 + 22.0);
    assert_eq!(part(&mut s, "shell", "count"), 4.0);
    // Panels across the room need no T; along it, 8 m being past the longest, one carries them.
    assert_eq!((part(&mut s, "Ceiling panel", "count"), part(&mut s, "Ceiling T", "lengthM")), (7.0, 0.0));
    s.execute("slabedit", &json!({ "handle": ceiling, "panelAngle": 0, "panelWidth": 1000 })).unwrap();
    assert_eq!(part(&mut s, "Ceiling panel", "count"), 6.0);
    near(part(&mut s, "Ceiling T", "lengthM"), 3.0);
    assert!(part(&mut s, "Hanger", "count") > 0.0);
    // Laid again, the ceiling keeps the way it was laid out.
    s.execute("coldroompanels", &json!({ "room": room, "panel": 120 })).unwrap();
    assert_eq!(part(&mut s, "Ceiling panel", "count"), 6.0);
    assert!(s.execute("slabedit", &json!({ "handle": ceiling, "panelWidth": 1 })).is_err());
    // A corner that comes into the room: five inside corners, and five outside with the one in the room.
    let (mut s, room) = build(true);
    s.execute("coldroompanels", &json!({ "room": room })).unwrap();
    assert_eq!(part(&mut s, "shell", "count"), 5.0);
    near(part(&mut s, "Outside", "lengthM"), 6.0 * 2.5);
}

#[test]
fn a_partition_between_two_cold_rooms_has_no_corner_outside() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let style = "Cold room panel, polyurethane";
    s.execute("walladd", &json!({ "points": [[-50, -50], [8150, -50], [8150, 3050], [-50, 3050]], "closed": true, "height": 2500, "justification": "center", "style": style })).unwrap();
    s.execute("walladd", &json!({ "points": [[4050, -50], [4050, 3050]], "height": 2500, "justification": "center", "style": style })).unwrap();
    for x in [0, 4100] {
        s.execute(
            "spaceadd",
            &json!({ "points": [[x, 0], [x + 4000, 0], [x + 4000, 3000], [x, 3000]], "name": format!("CF{x}"), "ceilingHeight": 2.5 }),
        )
        .unwrap();
    }
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    let of = |name: &str| {
        t["panelParts"].as_array().unwrap().iter().find(|q| q["part"].as_str().unwrap().contains(name)).unwrap()["lengthM"].as_f64().unwrap()
    };
    assert!((of("no. 1") - 8.0 * 2.5).abs() < 0.02, "{t}");
    assert!((of("Outside") - 4.0 * 2.5).abs() < 0.02, "{t}");
}

#[test]
fn slabs_drawn_by_hand_with_the_styles_of_a_cold_room_are_its_ceiling_and_its_floor() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let inside = json!([[0, 0], [4000, 0], [4000, 3000], [0, 3000]]);
    let axis = json!([[-50, -50], [4050, -50], [4050, 3050], [-50, 3050]]);
    s.execute(
        "walladd",
        &json!({ "points": axis, "closed": true, "height": 2700, "justification": "center", "style": "Cold room panel, polyurethane" }),
    )
    .unwrap();
    // The ceiling is a plain slab first, the floor has its style from the start.
    let ceiling = s.execute("slabadd", &json!({ "points": inside })).unwrap()["handle"].clone();
    s.execute("slabadd", &json!({ "points": inside, "style": "Cold room floor panel" })).unwrap();
    s.execute("slabedit", &json!({ "handle": ceiling, "style": "Cold room ceiling panel" })).unwrap();
    let top = |s: &Session, h: &serde_json::Value| {
        let h = cadcraft_doc::Handle::parse_hex(h.as_str().unwrap()).unwrap();
        slab_of(s.doc().unwrap().entity(h).unwrap()).unwrap().elevation_mm
    };
    // It stands on the walls, and stays where it is put.
    assert!((top(&s, &ceiling) - 2800.0).abs() < 1e-6, "{}", top(&s, &ceiling));
    let low = s.execute("slabadd", &json!({ "points": inside, "style": "Cold room ceiling panel", "elevation": 0 })).unwrap()["handle"].clone();
    assert_eq!(top(&s, &low), 0.0);
    s.execute("erase", &json!({ "handles": [low] })).unwrap();
    let room = s.execute("spaceadd", &json!({ "points": inside, "name": "CF" })).unwrap()["handle"].clone();
    let count = |s: &mut Session, name: &str| {
        let t = s.execute("structtakeoff", &json!({})).unwrap();
        t["panelParts"].as_array().unwrap().iter().filter(|q| q["part"] == name).map(|q| q["count"].as_u64().unwrap()).sum::<u64>()
    };
    let (up, down) = (count(&mut s, "Ceiling panel"), count(&mut s, "Floor panel"));
    assert!(up > 0 && down > 0, "{up} {down}");
    assert_eq!(count(&mut s, "Corner shell"), 4, "the corners under the ceiling");
    // The sizing reads the floor: less comes in than through a bare one.
    let power = |s: &mut Session, p: serde_json::Value| s.execute("coldroom", &p).unwrap()["powerKw"].as_f64().unwrap();
    assert!(power(&mut s, json!({ "room": room, "inside": -20 })) < power(&mut s, json!({ "room": room, "inside": -20, "floorPanel": null })));
    // Laid by the button after that: the same two, not two more.
    s.execute("coldroompanels", &json!({ "room": room, "floorPanel": 100 })).unwrap();
    assert_eq!((count(&mut s, "Ceiling panel"), count(&mut s, "Floor panel")), (up, down));
    s.execute("slabedit", &json!({ "handle": ceiling, "panelWidth": 600 })).unwrap();
    assert!(count(&mut s, "Ceiling panel") > up);
}
