//! WALLHOLES: the holes of the networks in the walls, on the plan.

use cadcraft_doc::{Drawing, wall_hole_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session(d: Drawing) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = d;
    s
}

fn drawn(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| wall_hole_of(e).is_some()).count()
}

fn holes(s: &mut Session) -> Vec<Value> {
    let r = s.execute("wallholes", &json!({})).unwrap();
    assert_eq!(drawn(s), r["holes"].as_array().unwrap().len(), "what is drawn is what is said");
    r["holes"].as_array().unwrap().clone()
}

/// A wall of 200 mm along x from 0 to 6 m, in the unit of the drawing (`u` units for a millimetre).
fn wall(s: &mut Session, u: f64) {
    s.execute("walladd", &json!({"points": [[0, 0], [6000.0 * u, 0]], "height": 2700})).unwrap();
}

fn duct(s: &mut Session, u: f64, x: f64, low: Option<f64>) {
    let at = |y: f64| json!([x * u, y * u]);
    s.execute("ductadd", &json!({"points": [at(-1500.0), at(1500.0)], "width": 400, "height": 200, "altitude": low})).unwrap();
}

#[test]
fn a_duct_through_a_wall_gives_one_hole_and_a_second_run_replaces_it() {
    for (d, u) in [(Drawing::new_metric(), 1.0), (Drawing::new_imperial(), 1.0 / 25.4)] {
        let mut s = session(d);
        wall(&mut s, u);
        duct(&mut s, u, 1500.0, Some(2.2));
        duct(&mut s, u, 4000.0, None);
        let found = holes(&mut s);
        assert_eq!(found.len(), 2, "{found:?}");
        let sure = found.iter().find(|h| h["certain"] == true).unwrap();
        assert_eq!((sure["width"].clone(), sure["height"].clone(), sure["bottom"].clone()), (json!(500.0), json!(300.0), json!(2150.0)), "50 mm all round");
        assert!(found.iter().any(|h| h["certain"] == false), "an altitude nobody gave is to check: {found:?}");
        // Again, then undone and erased.
        assert_eq!(holes(&mut s).len(), 2);
        s.execute("wallholes", &json!({"erase": true})).unwrap();
        assert_eq!(drawn(&s), 0);
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(drawn(&s), 2);
    }
}

#[test]
fn no_hole_through_an_open_door_nor_for_a_duct_along_the_wall_and_near_ones_are_one() {
    let mut s = session(Drawing::new_metric());
    wall(&mut s, 1.0);
    s.execute("openingadd", &json!({"type": "door", "at": [1500, 0], "width": 900, "height": 2100})).unwrap();
    // Through the door under its lintel, then over it.
    duct(&mut s, 1.0, 1500.0, Some(1.0));
    assert!(holes(&mut s).is_empty());
    duct(&mut s, 1.0, 1500.0, Some(2.3));
    assert_eq!(holes(&mut s).len(), 1);
    // Along the wall, in it.
    s.execute("ductadd", &json!({"points": [[2500, -20], [5500, 20]], "width": 100, "height": 100, "altitude": 2.0})).unwrap();
    assert_eq!(holes(&mut s).len(), 1);
    // Two side by side, their clearances meeting.
    duct(&mut s, 1.0, 4000.0, Some(2.2));
    duct(&mut s, 1.0, 4450.0, Some(2.2));
    let found = holes(&mut s);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|h| h["runs"].as_array().unwrap().len() == 2));
}
