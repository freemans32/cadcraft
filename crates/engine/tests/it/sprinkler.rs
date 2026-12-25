//! SPRINKLERS and SPRINKLERCHECK: the rooms filled keep the limits, and the faults drawn by hand are said.

use cadcraft_doc::{DeviceKind, Drawing, Handle, device_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn with_room(points: Value) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("spaceadd", &json!({ "points": points, "name": "Salle", "flow": 100 })).unwrap();
    s
}

#[test]
fn a_room_is_filled_within_the_limits_whatever_its_shape() {
    let turned: Vec<[f64; 2]> = [[0.0, 0.0], [17000.0, 0.0], [17000.0, 9000.0], [0.0, 9000.0]]
        .iter()
        .map(|p: &[f64; 2]| {
            let (sin, cos) = 0.4_f64.sin_cos();
            [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]
        })
        .collect();
    let shapes = [
        json!([[0, 0], [2500, 0], [2500, 2000], [0, 2000]]),
        json!([[0, 0], [30000, 0], [30000, 1800], [0, 1800]]),
        json!(turned),
        // An L and a U: the middle of their box is outside.
        json!([[0, 0], [20000, 0], [20000, 3000], [4000, 3000], [4000, 15000], [0, 15000]]),
        json!([[0, 0], [15000, 0], [15000, 12000], [11000, 12000], [11000, 4000], [4000, 4000], [4000, 12000], [0, 12000]]),
        json!([[0, 0], [14000, 0], [3000, 11000]]),
    ];
    for shape in shapes {
        let mut last = 0;
        for hazard in ["light", "ordinary", "high"] {
            let mut s = with_room(shape.clone());
            let r = s.execute("sprinklers", &json!({ "hazard": hazard })).unwrap();
            let n = r["created"].as_array().unwrap().len();
            assert!(n >= last.max(1), "{shape} {hazard}: a higher hazard takes no fewer");
            last = n;
            let c = s.execute("sprinklercheck", &json!({})).unwrap();
            let said = c["rooms"][0]["warnings"].as_array().unwrap();
            // Two in a cut corner may be close; nothing may be left without water.
            assert!(said.iter().all(|w| w.as_str().unwrap().contains("apart")), "{shape} {hazard}: {c}");
            assert_eq!(c["rooms"][0]["sprinklers"], n, "all of them are in the room");
            // Asked again, it is left as it is.
            let again = s.execute("sprinklers", &json!({})).unwrap();
            assert_eq!((again["created"].as_array().unwrap().len(), &again["rooms"][0]["state"]), (0, &json!("has")));
        }
    }
}

#[test]
fn a_room_in_an_l_is_filled_as_two_rectangles_away_from_the_walls() {
    let mut s = with_room(json!([[0, 0], [16000, 0], [16000, 4000], [4000, 4000], [4000, 9000], [0, 9000]]));
    let r = s.execute("sprinklers", &json!({ "hazard": "ordinary" })).unwrap();
    let c = s.execute("sprinklercheck", &json!({})).unwrap();
    assert_eq!(c["problems"], 0, "{c}");
    for h in r["created"].as_array().unwrap() {
        let e = s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap();
        let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { panic!() };
        // From the walls of the leg it is in.
        let (x, y) = (i.insert.x, i.insert.y);
        assert!(x > 900.0 && y > 900.0 && (x < 3100.0 || y < 3100.0), "too near a wall: {x} {y}");
    }
}

#[test]
fn what_is_wrong_with_sprinklers_drawn_by_hand_is_said() {
    let faults = |points: Value| {
        let mut s = with_room(json!([[0, 0], [12000, 0], [12000, 3000], [0, 3000]]));
        if points != json!([]) {
            s.execute("elecdeviceadd", &json!({ "points": points, "kind": "sprinkler" })).unwrap();
        }
        let c = s.execute("sprinklercheck", &json!({ "hazard": "ordinary" })).unwrap();
        assert_eq!(c["problems"] == json!(0), c["rooms"][0]["ok"] == json!(true));
        c["rooms"][0]["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let says = |points: Value, words: &str| {
        let f = faults(points);
        assert!(f.iter().any(|w| w.contains(words)), "{words}: {f:?}");
    };
    assert!(faults(json!([[2000, 1500], [6000, 1500], [10000, 1500]])).is_empty());
    says(json!([]), "no sprinkler");
    says(json!([[3000, 1500], [9000, 1500]]), "at least (");
    says(json!([[1000, 1500], [3000, 1500], [5000, 1500]]), "from the nearest");
    says(json!([[2000, 1500], [2500, 1500], [6000, 1500], [10000, 1500]]), "apart");
    says(json!([[1500, 1500], [6000, 1500], [10500, 1500]]), "from the next one");
}

#[test]
fn the_rooms_chosen_only_are_filled_at_their_ceiling_with_the_limits_typed() {
    let mut s = with_room(json!([[0, 0], [8000, 0], [8000, 6000], [0, 6000]]));
    let other = s
        .execute(
            "spaceadd",
            &json!({ "points": [[9000, 0], [17000, 0], [17000, 6000], [9000, 6000]], "name": "Bureau", "flow": 100, "ceilingHeight": 3.2 }),
        )
        .unwrap();
    let id = other["handle"].clone();
    let wide = s.execute("sprinklers", &json!({ "hazard": "ordinary", "rooms": [id] })).unwrap();
    let made: Vec<Handle> = wide["created"].as_array().unwrap().iter().map(|h| Handle::parse_hex(h.as_str().unwrap()).unwrap()).collect();
    assert_eq!(wide["rooms"].as_array().unwrap().len(), 1);
    for h in &made {
        let d = device_of(s.doc().unwrap().entity(*h).unwrap()).unwrap();
        assert_eq!((d.kind, d.height_mm), (DeviceKind::Sprinkler, 3200.0));
    }
    s.execute("undo", &json!({})).unwrap();
    let tight = s.execute("sprinklers", &json!({ "rooms": [id], "area": 6, "spacing": 2.6 })).unwrap();
    assert!(tight["created"].as_array().unwrap().len() > made.len());
    assert!(s.execute("sprinklers", &json!({ "area": 0 })).is_err());
    assert!(s.execute("sprinklers", &json!({ "hazard": "huge" })).is_err());
}
