use cadcraft_doc::{Drawing, OpeningParams, OpeningStyle, ShutterKind, Space, opening_of};
use cadcraft_engine::Session;
use serde_json::json;

fn openings(d: &Drawing) -> Vec<OpeningParams> {
    d.model.iter().filter_map(|e| opening_of(e)).collect()
}

#[test]
fn a_window_takes_a_shutter_and_a_cold_room_door_its_thick_leaf() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("walladd", &json!({"points": [[0, 0], [8000, 0]]})).unwrap();
    let window = s.execute("openingadd", &json!({"at": [2000, 0], "type": "window", "shutter": "rollerTunnel", "shutterOpen": 40})).unwrap();
    s.execute("openingadd", &json!({"at": [5000, 0], "type": "door", "style": "surfaceSliding", "leaf": 100, "openDeg": 50})).unwrap();
    let got = openings(s.doc().unwrap());
    assert!(got.iter().any(|o| o.shutter == Some(ShutterKind::RollerTunnel) && o.shutter_box_height_mm() > Some(0.0)));
    assert!(got.iter().any(|o| o.style == OpeningStyle::SurfaceSliding && o.leaf_thickness_mm() > 90.0 && o.turns() == (true, true)));
    // The schedule tells the windows with a shutter from the others.
    s.execute("openingadd", &json!({"at": [7000, 0], "type": "window"})).unwrap();
    let t = s.doc().unwrap().arch_takeoff(&Space::Model, false);
    assert_eq!(t.openings.iter().filter(|q| q.kind == "window").count(), 2, "{:?}", t.openings);
    for bad in [json!({"shutter": "curtain"}), json!({"shutterOpen": 120}), json!({"leaf": 2000})] {
        let mut p = bad.clone();
        p["handle"] = window["handle"].clone();
        assert!(s.execute("openingedit", &p).is_err(), "{bad}");
    }
    s.execute("openingedit", &json!({"handle": window["handle"], "shutter": "none"})).unwrap();
    assert!(openings(s.doc().unwrap()).iter().all(|o| o.shutter.is_none() && o.shutter_open.is_none()));
}
