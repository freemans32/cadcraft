//! NEWDRAWINGUNIT: new drawings in millimetres, centimetres or metres, inches or feet, and what the tools make and count in each.

use cadcraft_engine::Session;
use serde_json::{Value, json};

fn unit(s: &mut Session) -> i64 {
    s.execute("new", &json!({})).unwrap();
    s.doc().unwrap().header.i64("INSUNITS", 0)
}

/// The unit counts only in its own system, comes back with the profile, and a value that is none of them is refused.
#[test]
fn new_drawings_take_the_unit_of_the_system_chosen() {
    let mut s = Session::new();
    s.execute("options", &json!({ "MEASUREINIT": 1, "NEWDRAWINGUNIT": 5 })).unwrap();
    assert_eq!(unit(&mut s), 5);
    let mut again = Session::new();
    cadcraft_engine::cmd::options::restore(&mut again, &cadcraft_engine::cmd::options::profile(&s));
    assert_eq!(unit(&mut again), 5);
    s.execute("options", &json!({ "MEASUREINIT": 0 })).unwrap();
    assert_eq!(unit(&mut s), 1, "centimetres are no imperial unit");
    s.execute("options", &json!({ "NEWDRAWINGUNIT": 2 })).unwrap();
    assert_eq!(unit(&mut s), 2);
    assert!(s.execute("options", &json!({ "NEWDRAWINGUNIT": 3 })).is_err());
}

/// The numbers of `v`, in order, and its other values as they are: two takeoffs are compared without the rounding of their coordinates.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            (x - y).abs() <= 0.011 + 1e-6 * x.abs()
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| same(p, q))),
        _ => a == b,
    }
}

/// The same small building drawn in millimetres, centimetres and metres gives the same quantities: walls, openings, slab, ducts, pipes, fence.
#[test]
fn a_building_counts_the_same_in_millimetres_centimetres_and_metres() {
    let count = |insunits: i64, k: f64| {
        let mut s = Session::new();
        s.execute("options", &json!({ "MEASUREINIT": 1, "NEWDRAWINGUNIT": insunits })).unwrap();
        assert_eq!(unit(&mut s), insunits);
        let at = |l: &[[f64; 2]]| json!(l.iter().map(|p| [p[0] * k, p[1] * k]).collect::<Vec<_>>());
        let w = s.execute("walladd", &json!({ "points": at(&[[0.0, 0.0], [5000.0, 0.0], [5000.0, 4000.0]]) })).unwrap()["handle"].clone();
        s.execute("openingadd", &json!({ "wall": w, "distance": 1000.0 * k, "from": "start", "type": "door" })).unwrap();
        s.execute("slabadd", &json!({ "points": at(&[[0.0, 0.0], [5000.0, 0.0], [5000.0, 4000.0], [0.0, 4000.0]]) })).unwrap();
        s.execute("ductadd", &json!({ "points": at(&[[500.0, 1000.0], [4500.0, 1000.0], [4500.0, 3500.0]]), "diameter": 200 })).unwrap();
        s.execute("pipeadd", &json!({ "points": at(&[[500.0, 2000.0], [3500.0, 2000.0]]), "service": "hotWater" })).unwrap();
        s.execute("fenceadd", &json!({ "points": at(&[[0.0, 9000.0], [9000.0, 9000.0]]) })).unwrap();
        s.execute("quantities", &json!({})).unwrap()
    };
    let mm = count(4, 1.0);
    assert!(mm.to_string().len() > 500, "{mm}");
    for (insunits, k) in [(5, 0.1), (6, 0.001)] {
        let other = count(insunits, k);
        assert!(same(&mm, &other), "INSUNITS {insunits}:\n{mm}\n{other}");
    }
}
