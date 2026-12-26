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

/// A wall of 200 mm along x from 0 to 6 m, 3 m high, in the unit of the drawing (`u` units for a millimetre).
fn wall(s: &mut Session, u: f64) {
    s.execute("walladd", &json!({"points": [[0, 0], [6000.0 * u, 0]], "height": 3000})).unwrap();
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

#[test]
fn a_duct_that_says_no_height_is_pierced_level_with_the_unit_it_goes_to_and_a_drain_at_the_height_of_its_slope() {
    let mut s = session(Drawing::new_metric());
    wall(&mut s, 1.0);
    duct(&mut s, 1.0, 1500.0, None);
    let free = holes(&mut s)[0]["bottom"].as_f64().unwrap();
    // The unit is put at the end of the duct, its underside given.
    let unit = s.execute("equipmentadd", &json!({"at": [1500, 1800], "kind": "ducted", "name": "UI1"})).unwrap()["handle"].clone();
    s.execute("equipmentedit", &json!({"handles": [unit], "altitude": 2.0})).unwrap();
    let on_unit = holes(&mut s);
    let low = on_unit[0]["bottom"].as_f64().unwrap();
    assert!(low < free && low > 1900.0, "level with the unit, not under the usual ceiling: {low} {free}");
    assert_eq!(on_unit[0]["certain"], false, "nobody gave it");
    // A drain of 2 % that lets out 1 m behind the wall, 1 m above the floor: higher in the wall, by the slope over the way there (1 m, and the wall is 200 mm thick).
    s.execute("pipeadd", &json!({"points": [[4000, 1000], [4000, -3000]], "source": true, "service": "condensate", "dn": 32, "altitude": 1.0, "slope": 2, "load": 10})).unwrap();
    s.execute("pipesize", &json!({})).unwrap();
    let all = holes(&mut s);
    let drain = all.iter().find(|h| h["bottom"].as_f64().unwrap() < 1500.0).unwrap();
    assert!((970.0..=974.0).contains(&drain["bottom"].as_f64().unwrap()) && drain["certain"] == true, "{drain}");
}

#[test]
fn a_duct_taken_to_pass_over_a_low_wall_is_said() {
    let mut s = session(Drawing::new_metric());
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "height": 2500})).unwrap();
    duct(&mut s, 1.0, 1500.0, None);
    duct(&mut s, 1.0, 4000.0, Some(2.8));
    let r = s.execute("wallholes", &json!({})).unwrap();
    assert_eq!((r["holes"].as_array().unwrap().len(), &r["over"]), (0, &json!(1)), "the one nobody gave an altitude: {r}");
}

#[test]
fn walls_that_are_in_the_attached_storeys_are_said_to_be_there() {
    let mut storey = session(Drawing::new_metric());
    wall(&mut storey, 1.0);
    let mut s = session(Drawing::new_metric());
    let mut block = cadcraft_doc::Block::new("R+1");
    block.entities = storey.doc().unwrap().model.clone();
    s.doc_mut().unwrap().blocks.insert("R+1".into(), std::sync::Arc::new(block.clone()));
    assert!(s.execute("wallholes", &json!({})).unwrap()["note"].is_null(), "a block of the drawing is no storey");
    block.xref_path = Some("r1.dwg".into());
    s.doc_mut().unwrap().blocks.insert("R+1".into(), std::sync::Arc::new(block));
    assert!(s.execute("wallholes", &json!({})).unwrap()["note"].is_string());
    wall(&mut s, 1.0);
    assert!(s.execute("wallholes", &json!({})).unwrap()["note"].is_null(), "it has its own");
}
