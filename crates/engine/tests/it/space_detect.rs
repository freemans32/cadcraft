//! SPACEDETECT finds the rooms of a plan drawn elsewhere by their names, traced on its walls, and the loads then count its window blocks.

use cadcraft_engine::Session;
use serde_json::json;

fn line(s: &mut Session, a: [f64; 2], b: [f64; 2]) {
    s.execute("line", &json!({ "points": [a, b] })).unwrap();
}

/// Two rooms of 4 × 4 m drawn with lines on MURS, a doorway of 900 mm between them, a window block on the left, the names in them.
fn plan() -> Session {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "MURS", "current": true })).unwrap();
    for (a, b) in [([0.0, 0.0], [8000.0, 0.0]), ([8000.0, 0.0], [8000.0, 4000.0]), ([8000.0, 4000.0], [0.0, 4000.0]), ([0.0, 4000.0], [0.0, 0.0])] {
        line(&mut s, a, b);
    }
    line(&mut s, [4000.0, 0.0], [4000.0, 1500.0]);
    line(&mut s, [4000.0, 2400.0], [4000.0, 4000.0]);
    // A window: a block of its own on the outer wall, named as another program names it.
    s.execute("layer.new", &json!({ "name": "MENUISERIES", "current": true })).unwrap();
    line(&mut s, [-100.0, -600.0], [100.0, -600.0]);
    line(&mut s, [100.0, -600.0], [100.0, 600.0]);
    line(&mut s, [100.0, 600.0], [-100.0, 600.0]);
    line(&mut s, [-100.0, 600.0], [-100.0, -600.0]);
    let fresh: Vec<String> = s.doc().unwrap().model.iter().filter(|e| e.common.layer == "MENUISERIES").map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": fresh })).unwrap();
    s.execute("block", &json!({ "name": "FENETRE_120", "base": [0, 0], "keep": "delete" })).unwrap();
    s.execute("insert", &json!({ "name": "FENETRE_120", "at": [0, 2000] })).unwrap();
    s.execute("layer.new", &json!({ "name": "TEXTES", "current": true })).unwrap();
    s.execute("text", &json!({ "at": [1500, 2000], "height": 200, "text": "Bureau 1" })).unwrap();
    s.execute("text", &json!({ "at": [5000, 2000], "height": 200, "text": "Salle de réunion" })).unwrap();
    s
}

#[test]
fn rooms_are_found_by_their_names_on_the_walls_and_their_window_blocks_count() {
    let mut s = plan();
    let listed = s.execute("spacedetect", &json!({})).unwrap();
    assert_eq!(listed["rooms"].as_array().unwrap().len(), 2, "{listed}");
    assert!(s.doc().unwrap().model.iter().all(|e| cadcraft_doc::space_of(e).is_none()), "listing adds nothing");
    let made = s.execute("spacedetect", &json!({ "apply": true })).unwrap();
    let rooms = made["rooms"].as_array().unwrap();
    // Each room is the 4 × 4 m it is drawn, the doorway closed.
    for r in rooms {
        assert!((r["area"].as_f64().unwrap() - 16.0).abs() < 0.5, "{r}");
    }
    let meeting = rooms.iter().find(|r| r["name"] == "Salle de réunion").unwrap();
    let office = rooms.iter().find(|r| r["name"] == "Bureau 1").unwrap();
    assert!(meeting["occupants"].as_u64().unwrap() > office["occupants"].as_u64().unwrap());
    // Found again, the rooms already made are left.
    assert!(s.execute("spacedetect", &json!({ "apply": true })).unwrap()["rooms"].as_array().unwrap().is_empty());
    let heat = s.execute("heatload", &json!({})).unwrap();
    let windows = |n: &str| heat["rooms"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap()["windows"].as_f64().unwrap();
    assert!(windows("Bureau 1") > 1.0 && windows("Salle de réunion") == 0.0, "{heat}");
}

/// Two offices drawn elsewhere: walls as their two faces (200 mm outside, a 100 mm partition with a doorway), a window as three lines on
/// the joinery layer, the names; all of it in a block, itself in a block, as a background brought from elsewhere.
fn nested_plan() -> Session {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "A-MURS", "current": true })).unwrap();
    // Walls drawn as two faces 200 mm apart, a doorway of 900 mm in the partition at x = 4000 (its jambs closed by short lines).
    for (a, b) in [
        ([0.0, 0.0], [8000.0, 0.0]),
        ([8000.0, 0.0], [8000.0, 4000.0]),
        ([8000.0, 4000.0], [0.0, 4000.0]),
        ([0.0, 4000.0], [0.0, 0.0]),
        ([-200.0, -200.0], [8200.0, -200.0]),
        ([8200.0, -200.0], [8200.0, 4200.0]),
        ([8200.0, 4200.0], [-200.0, 4200.0]),
        ([-200.0, 4200.0], [-200.0, -200.0]),
        ([3950.0, 0.0], [3950.0, 1500.0]),
        ([4050.0, 0.0], [4050.0, 1500.0]),
        ([3950.0, 1500.0], [4050.0, 1500.0]),
        ([3950.0, 2400.0], [3950.0, 4000.0]),
        ([4050.0, 2400.0], [4050.0, 4000.0]),
        ([3950.0, 2400.0], [4050.0, 2400.0]),
    ] {
        line(&mut s, a, b);
    }
    // A window drawn as three lines in the left wall, on the joinery layer.
    s.execute("layer.new", &json!({ "name": "A-MENUISERIES EXT", "current": true })).unwrap();
    for x in [-200.0, -100.0, 0.0] {
        line(&mut s, [x, 1400.0], [x, 2600.0]);
    }
    s.execute("layer.new", &json!({ "name": "A-TEXTES", "current": true })).unwrap();
    s.execute("text", &json!({ "at": [1500, 2000], "height": 200, "text": "Bureau 1" })).unwrap();
    s.execute("text", &json!({ "at": [5000, 2000], "height": 200, "text": "Bureau 2" })).unwrap();
    // All of it in a block, itself in a block, as a background brought from elsewhere.
    for name in ["FOND", "PLAN"] {
        let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
        s.execute("select", &json!({ "handles": all })).unwrap();
        s.execute("block", &json!({ "name": name, "base": [0, 0], "keep": "delete" })).unwrap();
        s.execute("insert", &json!({ "name": name, "at": [0, 0] })).unwrap();
    }
    s
}

#[test]
fn a_plan_whose_walls_names_and_windows_are_lines_in_a_block_within_a_block_is_found_too() {
    let mut s = nested_plan();
    let made = s.execute("spacedetect", &json!({ "apply": true })).unwrap();
    let rooms = made["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 2, "{made}");
    for r in rooms {
        // Each room is the inside of its walls, the doorway closed: about 3.95 × 4 m.
        assert!((r["area"].as_f64().unwrap() - 15.8).abs() < 1.0, "{r}");
    }
    let heat = s.execute("heatload", &json!({})).unwrap();
    let windows = |n: &str| heat["rooms"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap()["windows"].as_f64().unwrap();
    assert!(windows("Bureau 1") > 1.0 && windows("Bureau 2") == 0.0, "{heat}");
}

#[test]
fn walls_drawn_as_two_lines_become_walls_as_thick_as_they_are_apart() {
    let mut s = nested_plan();
    let before = s.doc().unwrap().model.iter().count();
    let listed = s.execute("wallconvert", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().model.iter().count(), before, "listing adds nothing");
    let thick: Vec<f64> = listed["walls"].as_array().unwrap().iter().map(|w| w["thickness"].as_f64().unwrap()).collect();
    assert!(thick.iter().filter(|t| **t == 200.0).count() >= 4 && thick.contains(&100.0), "{listed}");
    let made = s.execute("wallconvert", &json!({ "apply": true, "library": false })).unwrap();
    assert_eq!(made["handles"].as_array().unwrap().len(), thick.len());
    // The rooms found on the plan; their walls, of a material not known (no library style asked), keep the table's U.
    s.execute("spacedetect", &json!({ "apply": true })).unwrap();
    let heat = s.execute("heatload", &json!({})).unwrap();
    let rooms = heat["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 2, "{heat}");
    assert!(rooms.iter().all(|r| r["walls"].as_f64().unwrap() > 0.0 && r["wallsFromStyles"].as_f64().unwrap() == 0.0), "{heat}");
}

#[test]
fn with_shown_the_walls_are_read_on_every_layer_left_on_whatever_its_name() {
    let mut s = nested_plan();
    s.execute("layer.new", &json!({ "name": "CALQUE 7", "current": true })).unwrap();
    line(&mut s, [0.0, 9000.0], [5000.0, 9000.0]);
    line(&mut s, [0.0, 9150.0], [5000.0, 9150.0]);
    let on = |v: &serde_json::Value| v["walls"].as_array().unwrap().iter().filter(|w| w["layer"] == "CALQUE 7").count();
    assert_eq!(on(&s.execute("wallconvert", &json!({})).unwrap()), 0, "a name that says nothing of walls is not read");
    assert_eq!(on(&s.execute("wallconvert", &json!({ "shown": true })).unwrap()), 1);
    s.execute("layer.set", &json!({ "name": "CALQUE 7", "on": false })).unwrap();
    assert_eq!(on(&s.execute("wallconvert", &json!({ "shown": true })).unwrap()), 0, "a layer turned off is not read");
}

#[test]
fn a_room_tag_block_names_its_room_by_its_name_attribute_whatever_the_words() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "MURS", "current": true })).unwrap();
    for (a, b) in [([0.0, 0.0], [8000.0, 0.0]), ([8000.0, 0.0], [8000.0, 4000.0]), ([8000.0, 4000.0], [0.0, 4000.0]), ([0.0, 4000.0], [0.0, 0.0])] {
        line(&mut s, a, b);
    }
    line(&mut s, [4000.0, 0.0], [4000.0, 4000.0]);
    // A tag: the room's name and its area, as attributes of a block.
    s.execute("layer.new", &json!({ "name": "ETIQUETTES", "current": true })).unwrap();
    let mut parts = Vec::new();
    for (tag, y) in [("NOM_LOCAL", 0), ("SURFACE", -300)] {
        parts.push(
            s.execute("attdef", &json!({ "tag": tag, "default": "x", "at": [0, y], "height": 200 })).unwrap()["handle"].as_str().unwrap().to_string(),
        );
    }
    s.execute("block", &json!({ "name": "ETIQ", "base": [0, 0], "handles": parts, "keep": "delete" })).unwrap();
    s.execute("insert", &json!({ "name": "ETIQ", "at": [1500, 2000], "attribs": { "NOM_LOCAL": "Bidule", "SURFACE": "16 m²" } })).unwrap();
    s.execute("insert", &json!({ "name": "ETIQ", "at": [5500, 2000], "attribs": { "NOM_LOCAL": "Chambre 2", "SURFACE": "16 m²" } })).unwrap();
    let found = s.execute("spacedetect", &json!({})).unwrap();
    let rooms = found["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 2, "{found}");
    let room = |n: &str| rooms.iter().find(|r| r["name"] == n).unwrap_or_else(|| panic!("{n}: {found}"));
    assert!(room("Bidule")["doubt"].as_str().is_some_and(|d| d.contains("not known")), "an unknown word is a room to check");
    assert_eq!(room("Chambre 2")["use"]["use"], "mainRoom", "a dwelling's bedroom is a main room");
}

#[test]
fn an_open_plan_is_shared_between_its_names_into_its_corners_a_door_swing_is_no_wall_and_an_unheated_room_is_not_heated() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "MURS", "current": true })).unwrap();
    for (a, b) in [([0.0, 0.0], [10000.0, 0.0]), ([10000.0, 0.0], [10000.0, 4000.0]), ([10000.0, 4000.0], [0.0, 4000.0]), ([0.0, 4000.0], [0.0, 0.0])]
    {
        line(&mut s, a, b);
    }
    // A partition with a doorway at its top; the door, its leaf open into the living room, on the doors' layer.
    line(&mut s, [6000.0, 0.0], [6000.0, 3000.0]);
    s.execute("layer.new", &json!({ "name": "PORTES", "current": true })).unwrap();
    line(&mut s, [6000.0, 3000.0], [5100.0, 3000.0]);
    s.execute("arc", &json!({ "center": [6000, 3000], "radius": 900, "start": 90, "end": 180 })).unwrap();
    // A kitchen open onto the living room, no wall between them.
    s.execute("layer.new", &json!({ "name": "TEXTES", "current": true })).unwrap();
    for (at, name) in [([1500, 2000], "Cuisine"), ([4500, 2000], "Séjour"), ([8000, 2000], "Local non chauffé")] {
        s.execute("text", &json!({ "at": at, "height": 200, "text": name })).unwrap();
    }
    let made = s.execute("spacedetect", &json!({ "apply": true })).unwrap();
    let rooms = made["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 3, "{made}");
    let room = |n: &str| rooms.iter().find(|r| r["name"] == n).unwrap_or_else(|| panic!("{n}: {made}"));
    assert_eq!(room("Local non chauffé")["heated"], false);
    let open = room("Cuisine")["area"].as_f64().unwrap() + room("Séjour")["area"].as_f64().unwrap();
    assert!(open < 24.5 && open > 23.0, "the open plan is shared out whole: {made}");
    let d = s.doc().unwrap();
    let outline = |n: &str| {
        let e = d.model.iter().find(|e| cadcraft_doc::space_of(e).is_some_and(|sp| sp.name == n)).unwrap();
        d.space_outline_world(e.handle).unwrap()
    };
    let inside = |n: &str, p: [f64; 2]| cadcraft_geom::point_in_polygon(&outline(n), cadcraft_geom::Vec2::new(p[0], p[1]));
    assert!(inside("Cuisine", [80.0, 80.0]) && inside("Cuisine", [80.0, 3920.0]), "into the corners");
    assert!(inside("Séjour", [5750.0, 3250.0]), "the door's swing is the room's");
    assert!(!inside("Séjour", [2000.0, 2000.0]) && !inside("Cuisine", [5000.0, 2000.0]));
}

#[test]
fn walls_on_a_layer_turned_off_still_close_the_rooms() {
    let mut s = plan();
    s.execute("layer.set", &json!({ "name": "MURS", "on": false })).unwrap();
    let found = s.execute("spacedetect", &json!({})).unwrap();
    let rooms = found["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 2, "{found}");
    assert!(rooms.iter().all(|r| r["area"].as_f64().unwrap() < 17.0), "{found}");
}

#[test]
fn windows_drawn_as_lines_joined_along_a_facade_count_for_the_rooms_they_are_in_front_of() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "MURS", "current": true })).unwrap();
    for (a, b) in [([0.0, 0.0], [8000.0, 0.0]), ([8000.0, 0.0], [8000.0, 4000.0]), ([8000.0, 4000.0], [0.0, 4000.0]), ([0.0, 4000.0], [0.0, 0.0])] {
        line(&mut s, a, b);
    }
    line(&mut s, [4000.0, 0.0], [4000.0, 4000.0]);
    // The same window in front of each room, and a glazing up the left wall, all touching a line run along the facade.
    s.execute("layer.new", &json!({ "name": "MENUISERIES", "current": true })).unwrap();
    for x in [1400.0, 5400.0] {
        line(&mut s, [x, 0.0], [x + 1200.0, 0.0]);
        line(&mut s, [x, -200.0], [x + 1200.0, -200.0]);
    }
    line(&mut s, [-200.0, -200.0], [8000.0, -200.0]);
    line(&mut s, [-200.0, -200.0], [-200.0, 4000.0]);
    s.execute("layer.new", &json!({ "name": "TEXTES", "current": true })).unwrap();
    s.execute("text", &json!({ "at": [1500, 2000], "height": 200, "text": "Bureau 1" })).unwrap();
    s.execute("text", &json!({ "at": [5500, 2000], "height": 200, "text": "Bureau 2" })).unwrap();
    s.execute("spacedetect", &json!({ "apply": true })).unwrap();
    let heat = s.execute("heatload", &json!({})).unwrap();
    let windows = |n: &str| heat["rooms"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap()["windows"].as_f64().unwrap();
    let (a, b) = (windows("Bureau 1"), windows("Bureau 2"));
    assert!(a > 0.0 && b > 0.0, "{heat}");
    assert!(a > b, "the left room has the glazing up its wall too: {heat}");
}

#[test]
fn a_room_does_not_change_with_what_is_drawn_far_from_it() {
    let area = |far: bool| {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
        s.execute("layer.new", &json!({"name": "A-MURS", "current": true})).unwrap();
        // A round end, and a wall that stops just short of the next one.
        s.execute("line", &json!({"points": [[5000, 0], [0, 0], [0, 4000], [4997, 4000]]})).unwrap();
        s.execute("arc", &json!({"center": [5000, 2000], "radius": 2000, "start": -90, "end": 90})).unwrap();
        s.execute("text", &json!({"at": [2500, 2000], "height": 200, "text": "BUREAU"})).unwrap();
        if far {
            s.execute("line", &json!({"points": [[2_000_000, 0], [2_000_000, 100]]})).unwrap();
        }
        let r = s.execute("spacedetect", &json!({})).unwrap();
        r["rooms"][0]["area"].as_f64().unwrap_or_else(|| panic!("no room: {r}"))
    };
    let (alone, with) = (area(false), area(true));
    assert!((alone - with).abs() < 1e-6, "{alone} then {with}");
}
