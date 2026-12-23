//! Photovoltaic fields: PVADD, PVFILL, PVEDIT, the strings (PVSTRING) and their check (PVCHECK).

use cadcraft_doc::{Handle, pv_array_of, roof_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    s
}

fn field(s: &Session, h: &str) -> cadcraft_doc::PvArrayParams {
    pv_array_of(s.doc().unwrap().entity(Handle::parse_hex(h).unwrap()).unwrap()).unwrap()
}

/// A field added on a pan of a roof faces down it at the roof's slope.
#[test]
fn a_field_added_on_a_roof_takes_the_slope_and_the_way_of_the_pan() {
    let mut s = session();
    s.execute("roofadd", &json!({ "points": [[0, 0], [10000, 0], [10000, 8000], [0, 8000]], "kind": "gable", "pitch": 25, "angle": 0 })).unwrap();
    // The south pan (low y): it falls towards -y.
    let r = s.execute("pvadd", &json!({ "at": [2000, 500], "rows": 2, "columns": 3 })).unwrap();
    let f = field(&s, r["handle"].as_str().unwrap());
    assert!((f.tilt_deg - 25.0).abs() < 1e-6, "{}", f.tilt_deg);
    assert!((f.facing_deg - 270.0).abs() < 1e-6, "{}", f.facing_deg);
    assert_eq!(r["modules"], json!(6));
    // The other pan falls the other way.
    let r = s.execute("pvadd", &json!({ "at": [2000, 7000], "rows": 1, "columns": 1 })).unwrap();
    assert!((field(&s, r["handle"].as_str().unwrap()).facing_deg - 90.0).abs() < 1e-6);
}

/// With no roof the field is a ballasted one and the options are taken.
#[test]
fn a_field_with_no_roof_under_it_is_ballasted_and_takes_what_is_asked() {
    let mut s = session();
    let r = s.execute("pvadd", &json!({ "at": [0, 0], "module": "g580", "portrait": false, "rows": 3, "columns": 2, "tilt": 12, "azimuth": 180, "ballast": 40 })).unwrap();
    let f = field(&s, r["handle"].as_str().unwrap());
    assert_eq!((f.support, f.module.id.as_str(), f.portrait, f.tilt_deg), (cadcraft_doc::PvSupport::Ballast, "g580", false, 12.0));
    // South on a plan with north up.
    assert!((f.azimuth_deg() - 180.0).abs() < 1e-6);
    assert!(r["kgPerM2"].as_f64().unwrap() > 0.0 && (r["kwc"].as_f64().unwrap() - 3.48).abs() < 1e-9);
    assert!(s.execute("pvadd", &json!({ "at": [0, 0], "module": "nope" })).is_err());
    assert!(s.execute("pvadd", &json!({ "at": [0, 0], "colour": 1 })).is_err());
    assert!(s.execute("pvadd", &json!({ "at": [0, 0], "rows": 0 })).is_err());
}

/// The fill keeps off an obstacle and one undo takes the field away.
#[test]
fn a_fill_keeps_off_the_obstacles_and_one_undo_takes_it_back() {
    let mut s = session();
    s.execute("pline", &json!({ "points": [[0, 0], [12000, 0], [12000, 8000], [0, 8000]], "closed": true })).unwrap();
    let outline = s.doc().unwrap().model.iter().next().unwrap().handle.hex();
    s.execute("pline", &json!({ "points": [[5000, 3000], [5600, 3000], [5600, 3600], [5000, 3600]], "closed": true })).unwrap();
    let obstacle = s.doc().unwrap().model.iter().last().unwrap().handle.hex();
    let bare = s.execute("pvfill", &json!({ "handle": outline, "tilt": 0 })).unwrap();
    s.undo().ok();
    let with = s.execute("pvfill", &json!({ "handle": outline, "tilt": 0, "obstacles": [obstacle] })).unwrap();
    assert!(with["modules"].as_u64() < bare["modules"].as_u64(), "{bare} {with}");
    let before = s.doc().unwrap().model.len();
    s.undo().ok();
    assert!(s.doc().unwrap().model.len() < before);
    assert!(s.execute("pvfill", &json!({ "handle": outline, "rows": 3 })).is_err());
}

/// An edit changes the field in place and keeps the modules taken out.
#[test]
fn an_edit_changes_the_field_and_a_bad_value_changes_nothing() {
    let mut s = session();
    let r = s.execute("pvadd", &json!({ "at": [0, 0], "rows": 2, "columns": 2 })).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    s.execute("pvedit", &json!({ "handle": h, "removed": [[0, 1]], "columns": 3 })).unwrap();
    let f = field(&s, &h);
    assert_eq!((f.columns, f.removed.clone()), (3, vec![(0, 1)]));
    assert!(s.execute("pvedit", &json!({ "handle": h, "tilt": 200 })).is_err());
    assert_eq!(field(&s, &h).tilt_deg, f.tilt_deg);
    let _: Value = r;
    assert!(roof_of(s.doc().unwrap().entity(Handle::parse_hex(&h).unwrap()).unwrap()).is_none());
}

/// Strings split by size go round the inputs of the drawing's inverter, keep their modules and are checked; a string too long for the coldest is signalled.
#[test]
fn strings_go_to_the_inputs_of_the_inverter_and_a_too_long_one_is_signalled() {
    let mut s = session();
    s.execute("elecdeviceadd", &json!({ "at": [-3000, 0], "kind": "stringInverter", "name": "OND1", "power": 8000, "pvMaxV": 600, "pvInputs": 2 })).unwrap();
    let r = s.execute("pvadd", &json!({ "at": [0, 0], "rows": 2, "columns": 10, "support": "onroof" })).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    let v = s.execute("pvstring", &json!({ "handle": h, "size": 10 })).unwrap();
    let marks: Vec<(String, u64)> = v["strings"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap().into(), x["mppt"].as_u64().unwrap())).collect();
    assert_eq!(marks, vec![("1.1".into(), 1), ("2.1".into(), 2)]);
    let f = field(&s, &h);
    assert!(f.modules().iter().all(|m| m.string.is_some()));
    let c = s.execute("pvcheck", &json!({})).unwrap();
    assert_eq!(c["problems"], json!(0), "{c}");
    assert!(s.execute("pvstring", &json!({ "handle": h, "size": 4 })).is_err(), "no module is left");
    // One string of the 20 modules is too long for a 600 V input at -10 °C.
    s.execute("pvstring", &json!({ "handle": h, "clear": true })).unwrap();
    s.execute("pvstring", &json!({ "handle": h, "size": 20, "mppt": 1 })).unwrap();
    let c = s.execute("pvcheck", &json!({})).unwrap();
    let problems = c["strings"][0]["problems"].as_array().unwrap();
    assert!(problems.iter().any(|p| p.as_str().unwrap().contains("coldest is above the inverter's highest")), "{c}");
    // A string clicked module by module, and a module already in a string is refused.
    s.execute("pvstring", &json!({ "handle": h, "clear": true })).unwrap();
    let centre = |m: &cadcraft_doc::PvPlaced| m.corners.iter().fold(cadcraft_geom::Vec2::ZERO, |a, p| a + *p) * 0.25;
    let f = field(&s, &h);
    let pts: Vec<Value> = f.modules().iter().take(3).map(|m| json!([centre(m).x, centre(m).y])).collect();
    s.execute("pvstring", &json!({ "handle": h, "points": pts })).unwrap();
    assert_eq!(field(&s, &h).strings[0].modules.len(), 3);
    assert!(s.execute("pvstring", &json!({ "handle": h, "points": [pts[0]] })).is_err());
}
