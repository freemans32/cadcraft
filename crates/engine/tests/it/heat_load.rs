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

#[test]
fn coolload_writes_each_rooms_peak_and_gives_the_buildings_below_their_sum() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for x in [0, 5000] {
        let room = json!({"points": [[x, 0], [x + 5000, 0], [x + 5000, 4000], [x, 4000]], "name": format!("B{x}"), "use": "office", "occupants": 2, "ceilingHeight": 2.7});
        s.execute("spaceadd", &room).unwrap();
    }
    let r = s.execute("coolload", &json!({"outdoorMax": 33, "roof": "flat"})).unwrap();
    let peak = r["peak"].as_f64().unwrap();
    assert!(peak > 0.0 && peak <= r["sumOfPeaks"].as_f64().unwrap() + 1e-6);
    assert_eq!(s.doc().unwrap().heat_load.cooling.outdoor_max_c, 33.0);
    assert!(s.doc().unwrap().model.iter().filter_map(|e| space_of(e)).all(|p| p.options.cool_w.is_some_and(|w| w > 0.0)));
    // Each room gets an indoor unit, and the outdoor group covers at least the building's peak.
    assert!(r["rooms"].as_array().unwrap().iter().all(|r| r["unit"].is_string()), "{r}");
    assert!(r["outdoor"]["cooling"].as_f64().unwrap() >= peak - 1e-6 && r["outdoor"]["unit"].is_string(), "{r}");
    assert!(s.execute("coolload", &json!({"month": 13})).is_err());
}

#[test]
fn a_department_gives_the_zone_and_with_a_table_the_outdoor_temperature_colder_higher_up() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let room = json!({"points": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "name": "Bureau", "use": "office", "ceilingHeight": 2.7});
    s.execute("spaceadd", &room).unwrap();
    s.execute("heatload", &json!({"department": "06"})).unwrap();
    assert_eq!(s.doc().unwrap().heat_load.zone, cadcraft_doc::ClimateZone::H3, "the Alpes-Maritimes are in H3");
    let table = "06;B\nB;200;-2\nB;1000;-9\n";
    let low = s.execute("heatload", &json!({"baseTemps": table, "altitude": 100})).unwrap();
    let high = s.execute("heatload", &json!({"baseTemps": table, "altitude": 800})).unwrap();
    assert!(s.doc().unwrap().heat_load.outdoor_c < -2.0, "the higher band is colder");
    assert!(high["total"].as_f64().unwrap() > low["total"].as_f64().unwrap());
    assert!(s.execute("heatload", &json!({"department": "99"})).is_err(), "an unknown department is refused");
    assert!(s.execute("heatload", &json!({"baseTemps": table, "altitude": 3000})).is_err(), "a site above the table is told");
}

/// Until someone says what is above and below the rooms, the result says that neither is counted; a heated level said is an answer.
#[test]
fn a_roof_and_a_floor_nobody_chose_are_said_not_counted() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("spaceadd", &json!({"points": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "name": "Bureau", "ceilingHeight": 2.5})).unwrap();
    let silent = s.execute("heatload", &json!({})).unwrap();
    assert_eq!(silent["notCounted"], json!(["roof", "floor"]));
    assert_eq!(s.execute("heatload", &json!({"method": "express"})).unwrap()["notCounted"], json!([]), "G is of the whole building");
    let heated = s.execute("heatload", &json!({"method": "envelope", "roof": "none"})).unwrap();
    assert_eq!((&heated["notCounted"], &heated["total"]), (&json!(["floor"]), &silent["total"]));
    let lost = s.execute("heatload", &json!({"roof": "flat", "groundFloor": true})).unwrap();
    assert_eq!(lost["notCounted"], json!([]));
    assert!(lost["total"].as_f64() > silent["total"].as_f64());
    // Back to not chosen.
    assert_eq!(s.execute("heatload", &json!({"roof": null, "groundFloor": null})).unwrap()["notCounted"], json!(["roof", "floor"]));
}

/// The outdoor temperatures are said to be supposed until they are given; the same value given is no longer supposed.
#[test]
fn an_outdoor_temperature_nobody_gave_is_said_supposed() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let first = s.execute("heatload", &json!({})).unwrap();
    assert_eq!(first["supposed"], json!(["outdoorTemp"]));
    let t = first["settings"]["outdoorC"].clone();
    assert_eq!(s.execute("heatload", &json!({"outdoorTemp": t})).unwrap()["supposed"], json!([]));
    assert_eq!(s.execute("heatload", &json!({"outdoorTemp": null})).unwrap()["supposed"], json!(["outdoorTemp"]));
    assert_eq!(s.execute("coolload", &json!({})).unwrap()["supposed"], json!(["outdoorMax"]));
    assert_eq!(s.execute("coolload", &json!({"outdoorMax": 35})).unwrap()["supposed"], json!([]));
}

/// The report says each assumption and where it comes from, in the language asked, and leaves the drawing as it was.
#[test]
fn heatreport_writes_the_loads_and_what_they_rest_on() {
    let dir = std::env::temp_dir().join(format!("cadcraft-heatreport-{}", std::process::id()));
    let path = dir.join("bilan.xlsx");
    let write = |s: &mut Session, more: serde_json::Value| {
        let mut p = json!({"path": path.display().to_string(), "title": "Maison & jardin"});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        s.execute("heatreport", &p)
    };
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    assert!(write(&mut s, json!({})).is_err(), "a drawing without rooms has nothing to report");
    let room = json!({"points": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "name": "Séjour", "use": "living", "ceilingHeight": 2.7});
    s.execute("spaceadd", &room).unwrap();
    let before = s.doc().unwrap().heat_load.clone();
    let r = write(&mut s, json!({"lang": "fr", "wallU": 0.31})).unwrap();
    assert!(r["total"].as_f64().unwrap() > 0.0);
    assert_eq!(s.doc().unwrap().heat_load, before);
    let read = || String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    let fr = read();
    for said in ["Hypothèses", "Séjour", "Maison &amp; jardin", "Supposée, à vérifier", "0.31"] {
        assert!(fr.contains(said), "{said}");
    }
    // The outdoor temperature once given is no longer said to be supposed.
    let count = |t: &str, w: &str| t.matches(w).count();
    write(&mut s, json!({"lang": "fr", "outdoorTemp": -9})).unwrap();
    assert!(count(&read(), "Supposée, à vérifier") < count(&fr, "Supposée, à vérifier"));
    write(&mut s, json!({})).unwrap();
    assert!(read().contains("Assumptions"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(s.execute("heatreport", &json!({"path": "bilan.csv"})).is_err());
}

/// The closed zone nobody drew as a room is said with a point in it, SPACEDETECT makes a room there, and the load no longer counts its walls as outer ones.
#[test]
fn a_zone_without_a_room_is_said_and_made_a_room_from_its_point() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 4000], [0, 4000]], "closed": true})).unwrap();
    s.execute("walladd", &json!({"points": [[4000, 0], [4000, 4000]]})).unwrap();
    s.execute("spaceadd", &json!({"points": [[150, 150], [3850, 150], [3850, 3850], [150, 3850]], "name": "Bureau", "use": "office", "ceilingHeight": 2.7})).unwrap();
    let before = s.execute("heatload", &json!({})).unwrap();
    let zones = before["bareZones"].as_array().unwrap();
    assert_eq!(zones.len(), 1, "{before}");
    let made = s.execute("spacedetect", &json!({"at": zones[0]["at"], "name": "Couloir", "apply": true})).unwrap();
    assert_eq!(made["rooms"].as_array().unwrap().len(), 1, "{made}");
    let after = s.execute("heatload", &json!({})).unwrap();
    assert!(after["bareZones"].as_array().unwrap().is_empty(), "{after}");
    let bureau = |v: &serde_json::Value| v["rooms"].as_array().unwrap().iter().find(|r| r["name"] == "Bureau").unwrap()["total"].as_f64().unwrap();
    assert!(bureau(&after) < bureau(&before));
}

/// The recovery typed on the unit is counted until one is typed for the load, and comes back with null.
#[test]
fn the_units_recovery_is_counted_until_one_is_typed() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("ahuadd", &json!({"at": [0, 9000], "name": "CTA1", "kind": "doubleFlow"})).unwrap();
    let h = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::ahu_of(e).is_some()).unwrap().handle;
    assert!(s.execute("heatload", &json!({})).unwrap()["recoveryFrom"].is_null(), "never made up");
    s.execute("ahuedit", &json!({"handle": h.hex(), "recovery": 0.8})).unwrap();
    let from = |s: &mut Session, p: serde_json::Value| {
        let r = s.execute("heatload", &p).unwrap();
        (r["settings"]["recovery"].as_f64().unwrap(), r["recoveryFrom"].as_str().map(str::to_string))
    };
    assert_eq!(from(&mut s, json!({})), (0.8, Some("CTA1".into())));
    assert_eq!(from(&mut s, json!({"recovery": 0})), (0.0, None));
    assert_eq!(from(&mut s, json!({})), (0.0, None), "the typed value stays");
    assert_eq!(from(&mut s, json!({"recovery": null})), (0.8, Some("CTA1".into())));
    s.execute("ahuedit", &json!({"handle": h.hex(), "recovery": null})).unwrap();
    assert_eq!(from(&mut s, json!({})), (0.0, None));
    assert!(s.execute("ahuedit", &json!({"handle": h.hex(), "recovery": 80})).is_err());
}

#[test]
fn a_rooms_own_emitters_are_chosen_and_given_back_by_spaceedit() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let room = json!({"points": [[0, 0], [2000, 0], [2000, 1500], [0, 1500]], "name": "WC", "use": "wc", "ceilingHeight": 2.5});
    let h = s.execute("spaceadd", &room).unwrap()["handle"].clone();
    s.execute("spaceedit", &json!({"handles": [h], "emitter": "electric"})).unwrap();
    let own = s.execute("heatload", &json!({})).unwrap();
    assert_eq!(own["rooms"][0]["ownEmitter"], "electric");
    assert!(own["rooms"][0]["emitter"]["electricW"].as_f64().unwrap() > 0.0);
    s.execute("spaceedit", &json!({"handles": [h], "emitter": null})).unwrap();
    assert!(s.execute("heatload", &json!({})).unwrap()["rooms"][0]["ownEmitter"].is_null());
}
