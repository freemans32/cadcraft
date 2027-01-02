//! RADIATORS: the radiators a heating load asks for, where they go and what is left alone.

use cadcraft_doc::{Drawing, EntityKind, Handle, equipment_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// A room of 4.8 m by 3.8 m in walls of 200 mm, its outline turned one way or the other, at `k` drawing units a millimetre.
fn room(k: f64, clockwise: bool) -> (Session, Vec<String>) {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = if k == 1.0 { Drawing::new_metric() } else { Drawing::new_imperial() };
    let at = |v: [[f64; 2]; 4]| v.map(|p| [p[0] * k, p[1] * k]);
    let corners = at([[0.0, 0.0], [5000.0, 0.0], [5000.0, 4000.0], [0.0, 4000.0]]);
    let walls: Vec<String> = (0..4)
        .map(|i| {
            s.execute("walladd", &json!({ "points": [corners[i], corners[(i + 1) % 4]], "height": 2500 })).unwrap()["handle"].as_str().unwrap().into()
        })
        .collect();
    let mut inner = at([[100.0, 100.0], [4900.0, 100.0], [4900.0, 3900.0], [100.0, 3900.0]]);
    if clockwise {
        inner.reverse();
    }
    s.execute("spaceadd", &json!({ "points": inner, "name": "Bureau", "use": "office" })).unwrap();
    (s, walls)
}

/// The middle and the half sizes along x and y of radiator `h`, mm.
fn place(s: &Session, h: &Value, k: f64) -> (f64, f64, f64, f64) {
    let d = s.doc().unwrap();
    let e = d.entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap();
    let EntityKind::Insert(i) = &e.kind else { panic!("a block") };
    let q = equipment_of(e).unwrap();
    let (sin, cos) = i.rotation.sin_cos();
    let half = |a: f64, b: f64| (a.abs() * q.length_mm + b.abs() * q.width_mm) / 2.0;
    (i.insert.x / k, i.insert.y / k, half(cos, sin), half(sin, cos))
}

#[test]
fn a_radiator_goes_under_the_window_its_back_to_the_wall_and_gives_what_the_room_loses() {
    for (k, clockwise) in [(1.0, false), (1.0, true), (1.0 / 25.4, false)] {
        let (mut s, walls) = room(k, clockwise);
        // In the wall at the top (y = 4000), 3.4 m from the left.
        s.execute("openingadd", &json!({ "wall": walls[2], "distance": 1000.0 * k, "from": "start", "type": "window", "width": 1200 })).unwrap();
        let load = s.execute("heatload", &json!({})).unwrap();
        let r = s.execute("radiators", &json!({})).unwrap();
        let radiators = r["rooms"][0]["radiators"].as_array().unwrap();
        assert!(r["rooms"][0]["state"] == "placed" && radiators.iter().any(|x| x["underWindow"] == true), "{r}");
        let gives: f64 = radiators.iter().map(|x| x["gives"].as_f64().unwrap()).sum();
        assert!(gives >= load["total"].as_f64().unwrap() - 1.0, "{gives} W for {load}");
        for x in radiators {
            let (cx, cy, hx, hy) = place(&s, &x["handle"], k);
            assert!(cx - hx > 100.0 && cx + hx < 4900.0 && cy - hy > 100.0 && cy + hy < 3900.0, "inside the room: {cx} {cy} {hx} {hy}");
            if x["underWindow"] == true {
                assert!(cy + hy > 3800.0 && hx > hy, "along the top wall: {cx} {cy} {hx} {hy}");
            }
        }
        // Asked again, the room has its radiators: they are left.
        let again = s.execute("radiators", &json!({})).unwrap();
        assert!(again["rooms"][0]["state"] == "has" && again["created"].as_array().unwrap().is_empty(), "{again}");
    }
}

#[test]
fn a_door_and_a_french_window_are_kept_clear_and_a_lack_of_room_is_said() {
    let (mut s, walls) = room(1.0, false);
    s.execute("openingadd", &json!({ "wall": walls[0], "distance": 500, "from": "start", "type": "door", "width": 900 })).unwrap();
    s.execute("openingadd", &json!({ "wall": walls[2], "distance": 800, "from": "start", "type": "window", "width": 2400, "sill": 0 })).unwrap();
    let r = s.execute("radiators", &json!({})).unwrap();
    let radiators = r["rooms"][0]["radiators"].as_array().unwrap().clone();
    assert!(!radiators.is_empty(), "{r}");
    for x in &radiators {
        assert_eq!(x["underWindow"], false);
        let (cx, cy, hx, hy) = place(&s, &x["handle"], 1.0);
        let door = cy - hy < 300.0 && cx - hx < 1400.0 && cx + hx > 500.0;
        // The French window: from 1800 to 4200 along the top wall, which runs from right to left.
        let bay = cy + hy > 3700.0 && cx - hx < 4200.0 && cx + hx > 1800.0;
        assert!(!door && !bay, "{cx} {cy} {hx} {hy}");
    }
    s.execute("undo", &json!({})).unwrap();
    // Radiators that give next to nothing: every wall is taken, and the rest is said.
    let r = s.execute("radiators", &json!({ "perMetre": 60 })).unwrap();
    assert!(r["rooms"][0]["state"] == "short" && r["rooms"][0]["gives"].as_f64() < r["rooms"][0]["needs"].as_f64(), "{r}");
}

#[test]
fn a_long_wall_takes_as_many_radiators_as_the_power_asks_for() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("spaceadd", &json!({ "points": [[0, 0], [30000, 0], [30000, 30000], [0, 30000]], "name": "Hall", "use": "office" })).unwrap();
    // A catalogue number may be given as a number.
    let r = s.execute("radiators", &json!({ "type": 33, "height": 900 })).unwrap();
    let room = &r["rooms"][0];
    let list = room["radiators"].as_array().unwrap();
    assert!(room["needs"].as_f64().unwrap() > 10_000.0 && room["state"] == "placed" && list.len() > 4, "{r}");
    let boxes: Vec<_> = list.iter().map(|x| place(&s, &x["handle"], 1.0)).collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!((a.0 - b.0).abs() >= a.2 + b.2 || (a.1 - b.1).abs() >= a.3 + b.3, "{a:?} on {b:?}");
        }
    }
    assert!(s.execute("radiators", &json!({ "type": 12 })).is_err());
}
