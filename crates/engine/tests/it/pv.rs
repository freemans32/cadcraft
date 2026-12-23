//! Photovoltaic fields: PVADD, PVFILL and PVEDIT.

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
