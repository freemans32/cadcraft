//! DUCTNOISE: the noise of a unit heard in the rooms through the drawn ducts.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// A unit, a trunk with a branch, and a terminal in each of two rooms, the second twice as far.
fn plan(units: f64) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = if units == 1.0 { Drawing::new_metric() } else { Drawing::new_imperial() };
    let at = |x: f64, y: f64| json!([x * units, y * units]);
    s.execute("ahuadd", &json!({"at": at(0.0, 0.0)})).unwrap();
    s.execute("airterminaladd", &json!({"at": at(5000.0, 3000.0), "flow": 300})).unwrap();
    s.execute("airterminaladd", &json!({"at": at(15000.0, 0.0), "flow": 300})).unwrap();
    s.execute("ductadd", &json!({"points": [at(0.0, 0.0), at(5000.0, 0.0), at(15000.0, 0.0)], "diameter": 250})).unwrap();
    s.execute("ductadd", &json!({"points": [at(5000.0, 0.0), at(5000.0, 3000.0)], "diameter": 200})).unwrap();
    for (name, x, y) in [("Near", 5000.0, 3000.0), ("Far", 15000.0, 0.0)] {
        let points = [at(x - 2000.0, y - 1500.0), at(x + 2000.0, y - 1500.0), at(x + 2000.0, y + 1500.0), at(x - 2000.0, y + 1500.0)];
        s.execute("spaceadd", &json!({"points": points, "name": name, "use": "office"})).unwrap();
    }
    s
}

fn level(s: &mut Session, p: Value, name: &str) -> f64 {
    let r = s.execute("ductnoise", &p).unwrap();
    r["rooms"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap_or_else(|| panic!("{r}"))["dba"].as_f64().unwrap()
}

#[test]
fn a_silencer_and_the_makers_spectrum_change_the_noise_of_the_rooms() {
    let mut s = plan(1.0);
    let r = s.execute("ductnoise", &json!({"limit": 0})).unwrap();
    assert_eq!(r["rooms"].as_array().unwrap().len(), 2, "{r}");
    assert!(r["rooms"].as_array().unwrap().iter().all(|x| x["over"] == true));
    // What the unit itself loses is not given: it is said, and giving it is louder.
    assert_eq!(r["ductsOnly"], true);
    let base = level(&mut s, json!({}), "Far");
    assert!(level(&mut s, json!({"internalPressure": 300}), "Far") > base);
    assert_eq!(s.execute("ductnoise", &json!({"internalPressure": 300})).unwrap()["ductsOnly"], false);
    // A silencer on the trunk counts once what it takes off is given, and not before. The maker's spectrum is given: the silencer also
    // costs pressure, which the estimated fan would have to make up for with more noise.
    let with = |silencer: Value| json!({"fanSpectrum": [70, 70, 70, 70, 70, 70, 70, 70], "silencer": silencer});
    let taken = json!([5, 5, 5, 5, 5, 5, 5, 5]);
    let base = level(&mut s, with(taken.clone()), "Far");
    s.execute("ductaccessoryadd", &json!({"at": [2500, 0], "type": "silencer"})).unwrap();
    let r = s.execute("ductnoise", &json!({})).unwrap();
    assert!(r["silencers"] == 1 && r["silentSilencers"].as_array().unwrap().len() == 1, "{r}");
    assert!((level(&mut s, with(Value::Null), "Far") - base).abs() < 1e-6);
    assert!((level(&mut s, with(taken), "Far") - (base - 5.0)).abs() < 1e-6);
    let maker = |x: f64| json!({"fanSpectrum": vec![x; 8]});
    assert!((level(&mut s, maker(70.0), "Near") - level(&mut s, maker(60.0), "Near") - 10.0).abs() < 1e-6);
    assert!(s.execute("ductnoise", &json!({"fanSpectrum": [1, 2]})).is_err());
}

#[test]
fn the_noise_is_the_same_in_inches() {
    let (mut mm, mut inches) = (plan(1.0), plan(1.0 / 25.4));
    for name in ["Near", "Far"] {
        let (a, b) = (level(&mut mm, json!({}), name), level(&mut inches, json!({}), name));
        assert!((a - b).abs() < 0.2, "{name}: {a} {b}");
    }
}

#[test]
fn the_noise_of_a_terminal_and_of_a_damper_counts_once_typed_and_their_model_keeps_it() {
    let mut s = plan(1.0);
    let fan = json!({"fanSpectrum": vec![60; 8]});
    let of = |s: &Session, f: fn(&cadcraft_doc::Entity) -> bool| {
        s.doc().unwrap().model.iter().filter(|e| f(e)).map(|e| e.handle.hex()).collect::<Vec<_>>()
    };
    let terminals = of(&s, |e| cadcraft_doc::air_terminal_of(e).is_some());
    let r = s.execute("ductnoise", &fan).unwrap();
    assert_eq!(r["silentTerminals"].as_array().unwrap().len(), 2, "what is not counted is said: {r}");
    let (near, far) = (level(&mut s, fan.clone(), "Near"), level(&mut s, fan.clone(), "Far"));
    // The first terminal is the one of the room Near: the other room hears nothing of it.
    s.execute("airterminaledit", &json!({"handle": terminals[0], "noise": vec![55; 8]})).unwrap();
    assert!(level(&mut s, fan.clone(), "Near") > near + 1.0);
    assert!((level(&mut s, fan.clone(), "Far") - far).abs() < 1e-9);
    // The next one of that model has it from the start.
    s.execute("airterminaladd", &json!({"at": [0, 20000], "flow": 300})).unwrap();
    let added = of(&s, |e| cadcraft_doc::air_terminal_of(e).is_some_and(|t| t.model.noise_db.is_some()));
    assert_eq!(added.len(), 2);
    // A damper on the trunk is heard in both rooms, less in the farther one.
    let quiet = (level(&mut s, fan.clone(), "Near"), level(&mut s, fan.clone(), "Far"));
    let damper = s.execute("ductaccessoryadd", &json!({"at": [2500, 0], "type": "damper"})).unwrap()["handle"].clone();
    assert_eq!(s.execute("ductnoise", &fan).unwrap()["silentAccessories"], json!([damper]));
    s.execute("ductaccessoryedit", &json!({"handle": damper, "noise": vec![75; 8]})).unwrap();
    let loud = (level(&mut s, fan.clone(), "Near"), level(&mut s, fan.clone(), "Far"));
    assert!(loud.0 > quiet.0 + 1.0 && loud.1 > quiet.1 + 1.0 && s.execute("ductnoise", &fan).unwrap()["silentAccessories"] == json!([]));
    // Cleared, it counts no more.
    s.execute("ductaccessoryedit", &json!({"handle": damper, "noise": null})).unwrap();
    assert!((level(&mut s, fan.clone(), "Far") - quiet.1).abs() < 1e-9);
    assert!(s.execute("ductaccessoryedit", &json!({"handle": damper, "noise": [1, 2]})).is_err());
}

#[test]
fn a_silencer_with_its_own_attenuation_needs_no_other() {
    let mut s = plan(1.0);
    let fan = json!({"fanSpectrum": vec![80; 8]});
    let silencer = s.execute("ductaccessoryadd", &json!({"at": [2500, 0], "type": "silencer"})).unwrap()["handle"].clone();
    let bare = level(&mut s, fan.clone(), "Far");
    s.execute("ductaccessoryedit", &json!({"handle": silencer, "attenuation": vec![20; 8]})).unwrap();
    let quiet = level(&mut s, fan.clone(), "Far");
    assert!(quiet < bare - 10.0, "{quiet} < {bare}");
    assert_eq!(s.execute("ductnoise", &fan).unwrap()["silentSilencers"], json!([]));
    // Its own goes before the one given for all.
    let both = level(&mut s, json!({"fanSpectrum": vec![80; 8], "silencer": vec![1; 8]}), "Far");
    assert!((both - quiet).abs() < 1e-9);
    let damper = s.execute("ductaccessoryadd", &json!({"at": [3500, 0], "type": "damper"})).unwrap()["handle"].clone();
    assert!(s.execute("ductaccessoryedit", &json!({"handle": damper, "attenuation": vec![20; 8]})).is_err());
}

#[test]
fn an_insulated_duct_is_quieter_and_one_of_no_known_value_is_said() {
    let fan = json!({"fanSpectrum": vec![80; 8]});
    let far = |change: Value| {
        let mut s = plan(1.0);
        let ducts: Vec<String> = s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::duct_of(e).is_some()).map(|e| e.handle.hex()).collect();
        s.execute("ductedit", &json!({"handles": ducts, "width": 300, "height": 250})).unwrap();
        let mut p = change;
        p["handles"] = json!(ducts);
        s.execute("ductedit", &p).unwrap();
        let bare = s.execute("ductnoise", &fan).unwrap()["takenBare"].as_array().unwrap().len();
        (level(&mut s, fan.clone(), "Far"), bare, ducts.len())
    };
    let (steel, none, _) = far(json!({"flow": "auto"}));
    let (wrapped, ..) = far(json!({"insulation": "outside", "insulationThickness": 30}));
    let (lined, known, _) = far(json!({"insulation": "inside", "insulationThickness": 25}));
    assert!(lined < wrapped && wrapped < steel && none == 0 && known == 0, "{lined} {wrapped} {steel}");
    // A thin lining, and a flexible duct, are counted as bare steel and named.
    let (_, thin, all) = far(json!({"insulation": "inside", "insulationThickness": 10}));
    assert_eq!(thin, all);
    assert_eq!(far(json!({"shape": "round", "flexible": true})).1, all);
}
