//! The sill, flashing and drip of the windows: changed on several at once, kept under a name, and the sills counted by type.

use cadcraft_doc::{Drawing, Handle, OpeningParams, SillKind, opening_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// A wall with a window at each of `places` and a door at its far end; their handles.
fn house(places: &[i32]) -> (Session, Vec<Value>, Value) {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("walladd", &json!({ "points": [[0, 0], [12000, 0]] })).unwrap();
    let mut add = |x: i32, kind: &str| s.execute("openingadd", &json!({ "at": [x, 0], "type": kind })).unwrap()["handle"].clone();
    let windows = places.iter().map(|x| add(*x, "window")).collect();
    let door = add(11000, "door");
    (s, windows, door)
}

fn window(s: &Session, h: &Value) -> OpeningParams {
    opening_of(s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap()).unwrap()
}

#[test]
fn a_window_style_keeps_the_sill_and_every_window_of_the_style_follows_it() {
    let (mut s, w, door) = house(&[1000, 3000, 5000, 7000]);
    s.execute("openingedit", &json!({ "handles": [w[0], w[1]], "sillKind": "terracotta", "flashing": 20 })).unwrap();
    assert!(w[..2].iter().all(|h| window(&s, h).sill() == SillKind::Terracotta && window(&s, h).flashing_mm > 0.0), "both at once");

    s.execute("openingedit", &json!({ "handles": [w[0]], "saveStyle": "Rue" })).unwrap();
    s.execute("openingedit", &json!({ "handles": [w[2]], "windowStyle": "Rue" })).unwrap();
    assert_eq!(window(&s, &w[2]).finish(), window(&s, &w[0]).finish());
    // Kept again under the same name with another sill: the windows of the style follow, the others do not.
    s.execute("openingedit", &json!({ "handles": [w[0]], "sillKind": "brick", "saveStyle": "Rue" })).unwrap();
    assert_eq!(window(&s, &w[2]).sill(), SillKind::Brick);
    assert_eq!(window(&s, &w[1]).sill(), SillKind::Terracotta, "it has the choices, not the style");

    // Changed by itself, a window leaves its style; its width is not one of the choices.
    s.execute("openingedit", &json!({ "handles": [w[2]], "width": 900 })).unwrap();
    assert_eq!(window(&s, &w[2]).window_style, "Rue");
    s.execute("openingedit", &json!({ "handles": [w[2]], "sillKind": "none" })).unwrap();
    assert!(window(&s, &w[2]).window_style.is_empty());

    assert!(s.execute("openingedit", &json!({ "handles": [w[3]], "windowStyle": "Cour" })).is_err(), "no such style");
    assert!(s.execute("openingedit", &json!({ "handles": [door], "saveStyle": "Rue" })).is_err(), "a door has none");

    // The next window placed by hand has the style kept last.
    for t in ["openingadd", "Type", "Window", "9000,0", ""] {
        s.cmdline(t).unwrap();
    }
    let last = s.doc().unwrap().model.iter().filter_map(|e| opening_of(e)).last().unwrap();
    assert_eq!((last.window_style.as_str(), last.sill()), ("Rue", SillKind::Brick));
}

#[test]
fn the_sills_are_counted_by_type_with_their_length() {
    let (mut s, w, _) = house(&[1000, 3000, 5000]);
    s.execute("openingedit", &json!({ "handles": [w[0]], "sillKind": "zinc" })).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let of = |k: &str| t["sills"].as_array().unwrap().iter().find(|q| q["kind"] == json!(k)).cloned().unwrap_or_default();
    let (zinc, concrete) = (of("zinc"), of("concrete"));
    assert_eq!((zinc["count"].as_u64(), concrete["count"].as_u64()), (Some(1), Some(2)), "the door has no sill: {t}");
    let each = zinc["lengthM"].as_f64().unwrap();
    assert!(each > window(&s, &w[0]).width_mm / 1000.0, "with what goes past each side");
    assert!((concrete["lengthM"].as_f64().unwrap() - 2.0 * each).abs() < 0.02);

    s.execute("openingedit", &json!({ "handles": w, "sillKind": "none" })).unwrap();
    assert_eq!(s.execute("archtakeoff", &json!({})).unwrap()["sills"], json!([]));
}
