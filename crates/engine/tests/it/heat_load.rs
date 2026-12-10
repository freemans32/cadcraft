//! HEATLOAD works out each heated room's heating load, keeps the settings it is given in the drawing and writes the load on the rooms.

use cadcraft_doc::{BuildPeriod, Drawing, space_of};
use cadcraft_engine::Session;
use serde_json::json;

#[test]
fn heatload_keeps_its_settings_and_writes_the_load_on_each_room() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let room =
        json!({"points": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "name": "Bureau", "use": "office", "occupants": 2, "ceilingHeight": 2.7});
    s.execute("spaceadd", &room).unwrap();
    let old = s.execute("heatload", &json!({})).unwrap();
    let new = s.execute("heatload", &json!({"period": 2015})).unwrap();
    assert!(new["total"].as_f64().unwrap() < old["total"].as_f64().unwrap());
    // The period stays for the next calculation, and the room's label carries the last load.
    assert_eq!(s.doc().unwrap().heat_load.period, BuildPeriod::From2013);
    let again = s.execute("heatload", &json!({})).unwrap();
    assert_eq!(again["total"], new["total"]);
    let kept = s.doc().unwrap().model.iter().find_map(|e| space_of(e)).unwrap().options.heat_w.unwrap();
    assert!((kept - new["total"].as_f64().unwrap()).abs() <= 0.5);
    assert!(s.execute("heatload", &json!({"perod": 2015})).is_err(), "a misspelt setting is refused");
}
