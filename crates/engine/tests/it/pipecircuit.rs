//! PIPECIRCUIT: a supply and its return read as one loop.

use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    s
}

fn pipe(s: &mut Session, leg: &str, points: Value, source: bool) -> String {
    let r = s.execute("pipeadd", &json!({"points": points, "service": "hotWater", "leg": leg, "source": source, "network": "Radiateurs"})).unwrap();
    r["handles"][0].as_str().unwrap().to_string()
}

/// Two units of 10 kW fed one after the other, the second 10 m further.
fn supply(s: &mut Session) -> [String; 3] {
    for x in [10_000, 20_000] {
        s.execute("equipmentadd", &json!({"at": [x, -2500], "kind": "cassette", "heatingKw": 10, "length": 800, "width": 800, "height": 300})).unwrap();
    }
    let first = pipe(s, "supply", json!([[0, 0], [10_000, 0]]), true);
    pipe(s, "supply", json!([[10_000, 0], [20_000, 0]]), false);
    let near = pipe(s, "supply", json!([[10_000, 0], [10_000, -2400]]), false);
    [first, near, pipe(s, "supply", json!([[20_000, 0], [20_000, -2400]]), false)]
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v}"))
}

#[test]
fn the_loop_is_the_supply_the_devices_and_the_return_and_the_circulator_is_judged_on_it() {
    let mut s = metric();
    let [first, _, far] = supply(&mut s);
    let alone = s.execute("pipecircuit", &json!({})).unwrap()["circuits"][0].clone();
    assert_eq!(alone["returnSupposed"], true, "{alone}");
    assert!((number(&alone["lossKpa"]) - 2.0 * number(&alone["supplyKpa"])).abs() < 1e-9);
    // The return the same way back, a little aside.
    pipe(&mut s, "return", json!([[0, -5000], [10_000, -5000]]), true);
    pipe(&mut s, "return", json!([[10_000, -5000], [20_000, -5000]]), false);
    pipe(&mut s, "return", json!([[10_000, -5000], [10_000, -2600]]), false);
    let far_back = pipe(&mut s, "return", json!([[20_000, -5000], [20_000, -2600]]), false);
    // The device typed on both its pipes is one device.
    s.execute("pipeedit", &json!({"handles": [far, far_back], "deviceLoss": 12})).unwrap();
    s.execute("pipeedit", &json!({"handles": [first], "deviceLoss": 8})).unwrap();
    let r = s.execute("pipecircuit", &json!({"staticHeight": 8, "otherWater": 40})).unwrap();
    let c = r["circuits"][0].clone();
    assert_eq!((c["returnSupposed"].clone(), c["worst"].clone(), c["noDeviceLoss"].as_array().unwrap().len()), (json!(false), json!(far), 1), "{c}");
    assert!((number(&c["devicesKpa"]) - 20.0).abs() < 1e-9, "{c}");
    let nets = s.execute("pipesize", &json!({})).unwrap();
    let pipes: f64 = nets["networks"].as_array().unwrap().iter().map(|n| number(&n["totalLoss"])).sum();
    assert!((number(&c["lossKpa"]) - pipes - 20.0).abs() < 1e-9, "{c} {pipes}");
    assert!((number(&c["waterL"]) - number(&c["pipeWaterL"]) - 40.0).abs() < 1e-9 && number(&c["vessel"]["volumeL"]) > number(&c["vessel"]["swellsL"]));
    // A circulator in the line: too weak, then enough.
    let pump = s.execute("pipepartadd", &json!({"at": [5000, 0], "kind": "pump"})).unwrap()["handle"].clone();
    s.execute("pipepartedit", &json!({"handles": [pump], "head": 15, "flow": 5})).unwrap();
    let state = |s: &mut Session| s.execute("pipecircuit", &json!({})).unwrap()["circuits"][0]["pumps"][0]["state"].clone();
    assert_eq!(state(&mut s), "short");
    s.execute("pipepartedit", &json!({"handles": [pump], "head": 60})).unwrap();
    assert_eq!(state(&mut s), "enough");
}

#[test]
fn a_reversed_return_is_judged_on_its_real_loop() {
    let mut s = metric();
    supply(&mut s);
    // The first fed is the last to come back.
    pipe(&mut s, "return", json!([[30_000, -5000], [20_000, -5000]]), true);
    pipe(&mut s, "return", json!([[20_000, -5000], [10_000, -5000]]), false);
    pipe(&mut s, "return", json!([[10_000, -5000], [10_000, -2600]]), false);
    pipe(&mut s, "return", json!([[20_000, -5000], [20_000, -2600]]), false);
    let c = s.execute("pipecircuit", &json!({})).unwrap()["circuits"][0].clone();
    let nets = s.execute("pipesize", &json!({})).unwrap();
    let worst_ends: f64 = nets["networks"].as_array().unwrap().iter().map(|n| number(&n["totalLoss"])).sum();
    assert!(number(&c["lossKpa"]) < 0.9 * worst_ends, "{c} {worst_ends}");
}
