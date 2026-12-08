//! DUCTCONVERT on a plan drawn the way other software exports it: two lines per duct.

use cadcraft_engine::Session;
use serde_json::{Value, json};

#[test]
fn two_line_ducts_become_ducts_with_an_elbow_and_a_tee() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": "EXT", "current": true })).unwrap();
    // 315: 5 m east then 3 m north. A 160 branch, 2 m, leaves its side. The north edge of the trunk
    // is open where the branch leaves.
    for (a, b) in [
        ([0.0, -157.5], [5157.5, -157.5]),
        ([0.0, 157.5], [1920.0, 157.5]),
        ([2080.0, 157.5], [4842.5, 157.5]),
        ([5157.5, -157.5], [5157.5, 3000.0]),
        ([4842.5, 157.5], [4842.5, 3000.0]),
        ([1920.0, 157.5], [1920.0, 2157.5]),
        ([2080.0, 157.5], [2080.0, 2157.5]),
    ] {
        s.execute("line", &json!({ "points": [a, b] })).unwrap();
    }
    let before = s.doc().unwrap().model.iter().count();
    let seen = s.execute("ductconvert", &json!({ "layer": "EXT", "preview": true })).unwrap();
    assert_eq!(s.doc().unwrap().model.iter().count(), before, "a preview draws nothing");
    let lengths: Vec<(i64, f64)> =
        seen["runs"].as_array().unwrap().iter().map(|r| (r["diameter"].as_i64().unwrap(), r["length"].as_f64().unwrap())).collect();
    assert_eq!(lengths.iter().map(|l| l.0).collect::<Vec<_>>(), [160, 315]);
    assert!((lengths[1].1 - 8.0).abs() < 0.01, "the elbow is measured to its corner: {lengths:?}");
    assert!(lengths[0].1 > 2.1, "the branch reaches the axis of the trunk: {lengths:?}");

    // Several layers: each is read on its own, one that holds no duct adds nothing, and a name given twice counts once.
    let two = s.execute("ductconvert", &json!({ "layers": ["EXT", { "name": "0" }, "ext"], "preview": true })).unwrap();
    assert_eq!(two["layers"], json!([{ "name": "EXT", "ducts": 3 + 1 }, { "name": "0", "ducts": 0 }]));
    assert_eq!(two["runs"], seen["runs"]);

    let done = s.execute("ductconvert", &json!({ "layers": [{ "name": "EXT", "air": "extract" }] })).unwrap();
    assert_eq!(done["handles"].as_array().unwrap().len(), 4, "the trunk is cut at the tee");
    s.execute("undo", &Value::Null).unwrap();
    assert_eq!(s.doc().unwrap().model.iter().count(), before, "one undo removes the whole conversion");
}
