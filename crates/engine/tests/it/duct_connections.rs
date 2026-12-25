//! The duct connection of terminals already placed, and the smallest duct a drawing is sized with.

use cadcraft_doc::{Drawing, Handle, TerminalParams, air_terminal_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn terminal(s: &Session, h: &Value) -> TerminalParams {
    air_terminal_of(s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap()).unwrap()
}

/// A supply unit, a duct of 8 m from it and a terminal at its end; the sized duct.
fn run_to(s: &mut Session, flow: f64, kind: &str) -> (Value, Value) {
    s.execute("ahuadd", &json!({ "at": [-3000, 0], "type": "supplyUnit" })).unwrap();
    let r = s.execute("ductadd", &json!({ "points": [[-1700, 0], [-1700, 8000]] })).unwrap();
    let t = s.execute("airterminaladd", &json!({ "at": [-1700, 8000], "flow": flow, "air": "supply", "type": kind })).unwrap();
    (r["handles"][0].clone(), t["handles"][0].clone())
}

fn segment(r: &Value) -> (f64, String) {
    let g = &r["networks"][0]["segments"][0];
    (g["width"].as_f64().unwrap(), g["governing"].as_str().unwrap().to_string())
}

#[test]
fn the_connection_of_the_terminals_chosen_changes_and_no_other() {
    let mut s = metric();
    let add = |s: &mut Session, x: i32, kind: &str| {
        s.execute("airterminaladd", &json!({ "at": [x, 0], "flow": 200, "type": kind })).unwrap()["handles"][0].clone()
    };
    let t: Vec<Value> = (0..3).map(|k| add(&mut s, k * 2000, "squareCeiling")).collect();
    let grille = add(&mut s, 9000, "rectangular");
    let model = terminal(&s, &t[0]).model;
    s.execute("airterminaledit", &json!({ "handles": [t[0], t[1]], "neck": 315 })).unwrap();
    let neck = |s: &Session, h: &Value| terminal(s, h).model.neck_mm;
    assert_eq!((neck(&s, &t[0]), neck(&s, &t[1]), neck(&s, &t[2])), (315.0, 315.0, model.neck_mm));
    assert_eq!(s.doc().unwrap().air_terminal_model(&model.name), Some(&model), "the model of the drawing is as it was");
    // Counted apart from the others of its model.
    let count =
        s.doc().unwrap().takeoff("").unwrap().terminals.iter().filter(|q| q.model.starts_with(&model.name)).map(|q| q.count).collect::<Vec<_>>();
    assert_eq!(count.iter().sum::<usize>(), 3);
    assert_eq!(count.len(), 2, "{count:?}");
    // Wider than its face: refused, but for a grille and its box.
    assert!(s.execute("airterminaledit", &json!({ "handles": [t[0]], "neck": 700 })).is_err());
    s.execute("airterminaledit", &json!({ "handles": [grille], "neck": 400 })).unwrap();
    // Another model brings its own.
    s.execute("airterminaledit", &json!({ "handles": [t[0]], "model": model.name })).unwrap();
    assert_eq!(neck(&s, &t[0]), model.neck_mm);
}

#[test]
fn a_flexible_duct_that_no_longer_fits_its_terminal_is_in_the_checks() {
    let mut s = metric();
    s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "diameter": 250, "air": "supply" })).unwrap();
    let t = s.execute("airterminaladd", &json!({ "at": [4000, 1500], "flow": 200, "air": "supply" })).unwrap()["handles"][0].clone();
    s.execute("ductconnect", &json!({})).unwrap();
    let wrong = |s: &Session| {
        let d = s.doc().unwrap();
        d.plan_check(&cadcraft_doc::Space::Model).iter().filter(|i| i.kind == "flexNotNeck").map(|i| i.count).sum::<usize>()
    };
    assert_eq!(wrong(&s), 0);
    s.execute("airterminaledit", &json!({ "handles": [t], "neck": 250 })).unwrap();
    assert_eq!(wrong(&s), 1);
}

#[test]
fn ducts_are_no_smaller_than_the_drawing_says_and_the_terminal_gets_a_reducer() {
    let mut s = metric();
    let (duct, valve) = run_to(&mut s, 30.0, "extract");
    // The smallest valve, on a duct of the smallest size made.
    s.execute("airterminaledit", &json!({ "handles": [valve], "neck": 100 })).unwrap();
    let r = s.execute("ductsize", &json!({ "balanceTerminals": false })).unwrap();
    assert_eq!(segment(&r), (125.0, "minimum".into()));
    assert_eq!(terminal(&s, &valve).model.neck_mm, 100.0);
    let reducers =
        |s: &Session| s.doc().unwrap().takeoff("").unwrap().fittings.iter().filter(|f| f.size == "Ø125 / Ø100").map(|f| f.count).sum::<usize>();
    assert_eq!(reducers(&s), 1);

    // A dwelling: kept in the drawing for the next sizing, with nothing sized by the choice alone.
    s.execute("ductsize", &json!({ "minDiameter": 80, "settingsOnly": true })).unwrap();
    assert_eq!(reducers(&s), 1, "not sized again yet");
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(segment(&r).0 < 125.0, "{r}");
    // One set by hand stays, however small.
    s.execute("ductsize", &json!({ "minDiameter": 125, "settingsOnly": true })).unwrap();
    s.execute("ductedit", &json!({ "handles": [duct], "diameter": 80 })).unwrap();
    assert_eq!(segment(&s.execute("ductsize", &json!({})).unwrap()), (80.0, "imposed".into()));
    assert!(s.execute("ductsize", &json!({ "minDiameter": 9000 })).is_err());
    assert_eq!(s.doc().unwrap().duct_sizing.min_diameter_mm, 125.0, "a limit refused is not kept");
}

#[test]
fn a_terminal_goes_to_the_flexible_duct_laid_to_it_not_to_the_run_that_stops_beside_it() {
    // A 600 x 600 terminal 400 mm past the end of its branch, then one 250 mm off the side of the run; without and with its flexible duct.
    for (at, foot) in [([400.0, 8000.0], [0.0, 8000.0]), ([250.0, 4000.0], [0.0, 4000.0])] {
        let mut pressures = Vec::new();
        for flexible in [false, true] {
            let mut s = metric();
            s.execute("ahuadd", &json!({ "at": [-1300, 0], "type": "supplyUnit" })).unwrap();
            s.execute("ductadd", &json!({ "points": [[0, 0], foot], "diameter": 200 })).unwrap();
            if at[1] < 8000.0 {
                s.execute("ductadd", &json!({ "points": [foot, [0, 8000]], "diameter": 200 })).unwrap();
                s.execute("airterminaladd", &json!({ "at": [0, 8000], "flow": 100, "air": "supply" })).unwrap();
            }
            s.execute("airterminaladd", &json!({ "at": at, "flow": 200, "air": "supply" })).unwrap();
            let flex = flexible.then(|| {
                s.execute("ductadd", &json!({ "points": [foot, at], "diameter": 200, "flexible": true })).unwrap()["handles"][0].clone()
            });
            let r = s.execute("ductsize", &json!({ "balanceTerminals": false })).unwrap();
            let net = &r["networks"][0];
            let said = net["warnings"].to_string();
            assert!(!said.contains("leads to no terminal") && !said.contains("not connected"), "{at:?} {flexible}: {said}");
            let segments = net["segments"].as_array().unwrap();
            assert_eq!(net["totalFlow"].as_f64(), Some(if at[1] < 8000.0 { 300.0 } else { 200.0 }), "{at:?} {flexible}: {net}");
            if let Some(flex) = flex {
                assert!(segments.iter().any(|g| g["handle"] == flex && g["flow"] == 200.0), "the terminal is on its flexible duct: {net}");
            }
            pressures.push(net["requiredPressure"].as_f64().unwrap_or_else(|| panic!("{net}")));
        }
        assert!(pressures[1] > pressures[0], "{at:?}: the flexible duct loses pressure too: {pressures:?}");
    }
}
