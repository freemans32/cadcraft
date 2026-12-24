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
    assert!(r["silencers"] == 1 && r["silencersCounted"] == false, "{r}");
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
