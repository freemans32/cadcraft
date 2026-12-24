//! PROJECTSTEPS: how far the study of a building is.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::json;

#[test]
fn a_step_goes_on_as_the_study_does() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let empty = s.execute("projectsteps", &json!({})).unwrap();
    assert!(["plan", "rooms", "load", "network"].iter().all(|k| empty[k]["total"] == 0), "{empty}");
    s.execute("walladd", &json!({"points": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "closed": true, "height": 2500})).unwrap();
    s.execute("spaceadd", &json!({"points": [[100, 100], [4900, 100], [4900, 3900], [100, 3900]], "name": "Bureau", "use": "office"})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 6000], [4000, 6000]], "width": 400, "height": 200})).unwrap();
    let drawn = s.execute("projectsteps", &json!({})).unwrap();
    assert_eq!((drawn["load"]["done"].clone(), drawn["load"]["total"].clone()), (json!(0), json!(1)), "{drawn}");
    assert_eq!(drawn["network"], json!({"done": 0, "total": 1}), "no flow yet");
    s.execute("heatload", &json!({"labels": true})).unwrap();
    assert_eq!(s.execute("projectsteps", &json!({})).unwrap()["load"]["done"], 1);
}
