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
