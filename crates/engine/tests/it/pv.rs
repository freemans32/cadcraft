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
    let r = s
        .execute(
            "pvadd",
            &json!({ "at": [0, 0], "module": "g580", "portrait": false, "rows": 3, "columns": 2, "tilt": 12, "azimuth": 180, "ballast": 40 }),
        )
        .unwrap();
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
    s.execute("elecdeviceadd", &json!({ "at": [-3000, 0], "kind": "stringInverter", "name": "OND1", "power": 8000, "pvMaxV": 600, "pvInputs": 2 }))
        .unwrap();
    let r = s.execute("pvadd", &json!({ "at": [0, 0], "rows": 2, "columns": 10, "support": "onroof" })).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    let v = s.execute("pvstring", &json!({ "handle": h, "size": 10 })).unwrap();
    let marks: Vec<(String, u64)> =
        v["strings"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap().into(), x["mppt"].as_u64().unwrap())).collect();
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

/// The quantities: the production follows the yield given, a field on micro-inverters counts one for each pair of modules (whatever is drawn),
/// a price makes a cost and the workbook is written.
#[test]
fn the_quantities_count_the_micro_inverters_and_estimate_the_production() {
    let mut s = session();
    let a = s.execute("pvadd", &json!({ "at": [0, 0], "rows": 2, "columns": 4, "support": "onroof" })).unwrap();
    s.execute("pvadd", &json!({ "at": [0, 20000], "rows": 1, "columns": 5, "microModules": 2, "microPower": 800 })).unwrap();
    s.execute("elecdeviceadd", &json!({ "at": [-3000, 0], "kind": "microInverter", "name": "MO1" })).unwrap();
    let t = s.execute("pvtakeoff", &json!({ "yield": 1100 })).unwrap();
    assert_eq!(t["fields"].as_array().unwrap().len(), 2);
    let kwc = t["kwc"].as_f64().unwrap();
    assert!(kwc > 0.0 && (t["yearlyKwh"].as_f64().unwrap() - (kwc * 1100.0).round()).abs() < 1.0, "{t}");
    let micro = t["devices"].as_array().unwrap().iter().find(|d| d["name"] == "Micro-inverter").unwrap();
    assert_eq!(micro["count"], json!(3), "five modules by pairs, the one drawn among them");
    assert!(t["railsM"].as_f64().unwrap() > 0.0);
    let fix = |name: &str| t["fixings"].as_array().unwrap().iter().any(|f| f["name"] == name);
    assert!(fix("Roof hook") && fix("Trunk cable connector"), "{t}");
    // Without a yield, no production is made up.
    assert!(s.execute("pvtakeoff", &json!({})).unwrap()["yearlyKwh"].is_null());
    assert!(s.execute("pvtakeoff", &json!({ "yield": -5 })).is_err());
    // A price makes a cost, and the workbook is written.
    let dir = std::env::temp_dir().join(format!("cadcraft-pvtakeoff-{}", std::process::id()));
    let path = dir.join("pv.xlsx");
    let t = s.execute("pvtakeoff", &json!({ "prices": { "PV mounting|Rail": 10 }, "path": path.display().to_string() })).unwrap();
    assert!(t["costing"]["total"].as_f64().unwrap() > 0.0 && t["costing"]["unpriced"].as_u64().unwrap() > 0, "{t}");
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(s.execute("pvtakeoff", &json!({ "path": "pv.csv" })).is_err());
    // A module whose voltage is above what a micro-inverter takes is said in the check; the strings' field has nothing to say about micro-inverters.
    let h = a["handle"].as_str().unwrap();
    s.execute("pvedit", &json!({ "handle": h, "microModules": 1, "microPower": 450, "module": { "lengthMm": 1700, "widthMm": 1100, "powerWc": 430, "vocV": 80, "vmpV": 70, "iscA": 10, "impA": 9.5, "weightKg": 21 } })).unwrap();
    let c = s.execute("pvcheck", &json!({})).unwrap();
    let inv = c["inverters"].as_array().unwrap();
    assert!(inv.iter().any(|i| i["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("coldest is above"))), "{c}");
    assert!(s.execute("pvedit", &json!({ "handle": h, "microModules": 9 })).is_err());
}

/// On a roof that was turned the field is on the roof where it is drawn, down its slope, at its height.
#[test]
fn a_field_goes_on_a_roof_that_was_turned() {
    let mut s = session();
    let roof = json!({ "points": [[0, 0], [10000, 0], [10000, 6000], [0, 6000]], "kind": "gable", "pitch": 25, "angle": 0 });
    let r = s.execute("roofadd", &roof).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    let straight = s.execute("pvfill", &json!({ "inside": [5000, 1500] })).unwrap();
    let was = field(&s, straight["handle"].as_str().unwrap());
    s.execute("rotate", &json!({ "handles": [h], "base": [0, 0], "angle": 90 })).unwrap();
    // It now goes from x -6000 to 0 and from y 0 to 10000; its low side was along y 0 and is along x 0.
    let turned = s.execute("pvfill", &json!({ "inside": [-1500, 5000] })).unwrap();
    assert_eq!(turned["modules"], straight["modules"]);
    let f = field(&s, turned["handle"].as_str().unwrap());
    assert!((f.facing_deg - (was.facing_deg + 90.0).rem_euclid(360.0)).abs() < 1e-6 && (f.tilt_deg - 25.0).abs() < 1e-6, "{}", f.facing_deg);
    assert!((f.elevation_mm - was.elevation_mm).abs() < 1e-6);
    let e = s.doc().unwrap().entity(Handle::parse_hex(turned["handle"].as_str().unwrap()).unwrap()).unwrap();
    let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { panic!() };
    for m in f.modules() {
        for c in m.corners.map(|c| c + i.insert.xy()) {
            assert!(c.x < 0.0 && c.x > -6000.0 && c.y > 0.0 && c.y < 10000.0, "{c:?}");
        }
    }
    // Where the roof was, there is none.
    let off = s.execute("pvadd", &json!({ "at": [5000, 1500], "rows": 1, "columns": 1 })).unwrap();
    assert!(field(&s, off["handle"].as_str().unwrap()).support != cadcraft_doc::PvSupport::OnRoof);
    let high = s.execute("pvfill", &json!({ "inside": [-1500, 5000], "elevation": 10 })).unwrap();
    assert_eq!(field(&s, high["handle"].as_str().unwrap()).elevation_mm, 10000.0);
}

/// A field is on micro-inverters or in strings, and a module that is changed is no longer that of the catalogue.
#[test]
fn micro_inverters_take_the_strings_away_and_a_changed_module_is_custom() {
    let mut s = session();
    let r = s.execute("pvadd", &json!({ "at": [0, 0], "rows": 20, "columns": 40 })).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    assert!(s.execute("pvstring", &json!({ "handle": h, "size": 1 })).is_err());
    s.execute("pvstring", &json!({ "handle": h, "size": 10 })).unwrap();
    s.execute("pvedit", &json!({ "handle": h, "microModules": 2 })).unwrap();
    assert!(field(&s, &h).strings.is_empty());
    assert!(s.execute("pvstring", &json!({ "handle": h, "size": 10 })).is_err());
    let id = field(&s, &h).module.id;
    s.execute("pvedit", &json!({ "handle": h, "module": { "powerWc": 435 } })).unwrap();
    let m = field(&s, &h).module;
    assert!(m.id == "custom" && m.id != id && !m.name.contains("430"), "{m:?}");
    s.execute("pvedit", &json!({ "handle": h, "module": id })).unwrap();
    assert_eq!(field(&s, &h).module.id, id);
}

/// The whole is added up before it is rounded.
#[test]
fn the_power_of_many_small_fields_is_not_rounded_field_by_field() {
    let mut s = session();
    for k in 0..20 {
        s.execute("pvadd", &json!({ "at": [0, 5000 * k], "rows": 1, "columns": 1, "module": { "powerWc": 435 } })).unwrap();
    }
    let t = s.execute("pvtakeoff", &json!({ "yield": 1000 })).unwrap();
    assert!((t["kwc"].as_f64().unwrap() - 8.7).abs() < 1e-9 && t["yearlyKwh"].as_f64() == Some(8700.0), "{t}");
}
