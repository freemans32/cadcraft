//! A plan received as plain lines, converted: the rooms, the piers, the ducts and their air come out as they are drawn.

use cadcraft_doc::{Drawing, air_terminal_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn new() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn on(s: &mut Session, layer: &str) {
    if s.doc().unwrap().layer(layer).is_none() {
        s.execute("layer.new", &json!({ "name": layer })).unwrap();
    }
    s.execute("layer.current", &json!({ "name": layer })).unwrap();
}

fn line(s: &mut Session, a: [f64; 2], b: [f64; 2]) {
    s.execute("line", &json!({ "points": [a, b] })).unwrap();
}

/// The two edges of a duct `d` wide from `a` to `b`, along x or y.
fn duct(s: &mut Session, a: [f64; 2], b: [f64; 2], d: f64) {
    let (x, y) = if a[0] == b[0] { (d / 2.0, 0.0) } else { (0.0, d / 2.0) };
    for k in [-1.0, 1.0] {
        line(s, [a[0] + k * x, a[1] + k * y], [b[0] + k * x, b[1] + k * y]);
    }
}

/// The ducts of the drawing: their diameter, their air, their ends.
fn ducts(s: &Session) -> Vec<(f64, &'static str, [[f64; 2]; 2])> {
    let d = s.doc().unwrap();
    let ends = d.model.iter().filter_map(|e| d.duct_ends(e.handle)).filter(|x| !x.0.flexible);
    ends.map(|(p, a, b)| (p.diameter_mm, p.air.name(), [[a.x, a.y], [b.x, b.y]])).collect()
}

fn convert(s: &mut Session, layers: Value) -> Value {
    s.execute("ductconvert", &json!({ "layers": layers })).unwrap()
}

#[test]
fn the_air_announced_is_the_air_of_the_ducts_made() {
    let mut s = new();
    on(&mut s, "CVC-REPRISE");
    duct(&mut s, [0.0, 0.0], [5000.0, 0.0], 200.0);
    let r = convert(&mut s, json!([{"name": "CVC-REPRISE", "air": "auto"}]));
    assert_eq!(r["layerAir"]["CVC-REPRISE"], "extract");
    assert!(!ducts(&s).is_empty() && ducts(&s).iter().all(|d| d.1 == r["layerAir"]["CVC-REPRISE"]), "{:?}", ducts(&s));
}

#[test]
fn a_duct_keeps_its_end_past_a_branch() {
    for tail in [0.0, 100.0, 200.0, 300.0, 500.0, 800.0] {
        let mut s = new();
        on(&mut s, "CVC-SOUFFLAGE");
        // The branch leaves the side of the duct, `tail` before its end.
        duct(&mut s, [0.0, 0.0], [20_000.0, 0.0], 200.0);
        duct(&mut s, [20_000.0 - tail - 62.5, 100.0], [20_000.0 - tail - 62.5, 2000.0], 125.0);
        convert(&mut s, json!([{"name": "CVC-SOUFFLAGE", "air": "supply"}]));
        let far = ducts(&s).iter().filter(|d| d.0 == 200.0).flat_map(|d| d.2).map(|p| p[0]).fold(0.0, f64::max);
        assert!(far > 20_000.0 - 100.0 && (tail < 200.0 || (far - 20_000.0).abs() < 1.0), "{tail}: the duct stops at {far}");
        // The branch reaches the axis of the duct, where the duct is cut.
        let foot = ducts(&s).into_iter().find(|d| d.0 == 125.0).unwrap().2.into_iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        assert!(foot[1].abs() < 1.0, "{tail}: {foot:?}");
        let cut = ducts(&s).iter().filter(|d| d.0 == 200.0).flat_map(|d| d.2).any(|p| (p[0] - foot[0]).abs() < 1.0);
        assert!(cut, "{tail}: {:?}", ducts(&s));
    }
}

/// A square block of 600 at each of `at`, named `name`.
fn grilles(s: &mut Session, name: &str, at: &[[f64; 2]]) {
    on(s, "CVC-DIVERS");
    let r = s.execute("pline", &json!({"points": [[-300, -300], [300, -300], [300, 300], [-300, 300]], "closed": true})).unwrap();
    let h = r["handles"].as_array().cloned().unwrap_or_else(|| vec![r["handle"].clone()]);
    s.execute("block", &json!({"name": name, "base": [0, 0], "handles": h, "keep": "delete"})).unwrap();
    for p in at {
        s.execute("insert", &json!({"name": name, "at": p})).unwrap();
    }
}

#[test]
fn a_return_grille_goes_to_the_return_duct_and_a_grille_past_a_branch_to_its_end() {
    let mut s = new();
    for (layer, y) in [("CVC-SOUFFLAGE", 300.0), ("CVC-REPRISE", -300.0)] {
        on(&mut s, layer);
        duct(&mut s, [0.0, y], [5000.0, y], 200.0);
    }
    on(&mut s, "CVC-SOUFFLAGE");
    duct(&mut s, [1000.0, 400.0], [1000.0, 2500.0], 160.0);
    grilles(&mut s, "BE160", &[[3000.0, 0.0]]);
    grilles(&mut s, "S600", &[[1000.0, 2900.0]]);
    let layers = json!([{"name": "CVC-SOUFFLAGE", "air": "auto"}, {"name": "CVC-REPRISE", "air": "auto"}]);
    let blocks = json!([{"name": "BE160", "as": "extractTerminal"}, {"name": "S600", "as": "supplyTerminal"}]);
    let r = s.execute("ductconvert", &json!({"layers": layers, "blocks": blocks, "connectTerminals": true})).unwrap();
    assert_eq!(r["problems"], json!([]));
    let d = s.doc().unwrap();
    assert_eq!(d.model.iter().filter(|e| air_terminal_of(e).is_some()).count(), 2);
    // Where each connection leaves the network: the end of the run on the terminal is not the one.
    let made: Vec<_> = d.model.iter().filter_map(|e| d.duct_ends(e.handle)).filter(|x| x.0.kind == cadcraft_doc::DuctKind::Connection).collect();
    let touches = |x: f64, y: f64| made.iter().flat_map(|m| [m.1, m.2]).any(|p| (p.x - x).abs() < 1.0 && (p.y - y).abs() < 1.0);
    assert!(touches(3000.0, -300.0) && !touches(3000.0, 300.0), "the return duct, as near as the supply one");
    assert!(touches(1000.0, 2500.0), "the end of the branch");
    let nets = d.duct_networks().unwrap();
    assert!(nets.iter().all(|n| n.unconnected.is_empty()), "every grille is reached");
}

/// A room of 5 × 4 m, its walls as two faces 200 mm apart, a doorway of 1000 at its corner with its leaf open inside, a basin by the wall.
fn washroom() -> Session {
    let mut s = new();
    on(&mut s, "A-MURS");
    for k in [0.0, 200.0] {
        line(&mut s, [-k, -k], [5000.0 + k, -k]);
        line(&mut s, [5000.0 + k, -k], [5000.0 + k, 4000.0 + k]);
        line(&mut s, [5000.0 + k, 4000.0 + k], [-k, 4000.0 + k]);
        line(&mut s, [-k, -k], [-k, 100.0]);
        line(&mut s, [-k, 1100.0], [-k, 4000.0 + k]);
    }
    for y in [100.0, 1100.0] {
        line(&mut s, [0.0, y], [-200.0, y]);
    }
    on(&mut s, "A-PORTES");
    line(&mut s, [0.0, 100.0], [1000.0, 100.0]);
    s.execute("arc", &json!({"center": [0, 100], "radius": 1000, "start": 0, "end": 90})).unwrap();
    on(&mut s, "A-TEXTES");
    s.execute("text", &json!({"at": [2500, 2500], "height": 200, "text": "SANITAIRES"})).unwrap();
    s
}

#[test]
fn a_room_goes_to_its_walls_behind_an_open_door_and_a_fixture_neither_names_nor_bounds_one() {
    let mut s = washroom();
    s.execute("planconvert", &json!({"apply": true, "rooms": false})).unwrap();
    let doors = s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::opening_of(e).is_some()).count();
    assert_eq!(doors, 1, "the door is converted");
    s.execute("fixtureadd", &json!({"at": [2500, 4000], "kind": "wc", "rotation": 0})).unwrap();
    s.execute("fixtureadd", &json!({"at": [4000, 4000], "kind": "washbasin", "rotation": 0})).unwrap();
    let r = s.execute("spacedetect", &json!({})).unwrap();
    let rooms = r["rooms"].as_array().unwrap();
    assert!(rooms.len() == 1 && rooms[0]["name"] == "SANITAIRES", "{r}");
    assert!((rooms[0]["area"].as_f64().unwrap() - 20.0).abs() < 0.05, "{r}");
}

#[test]
fn the_wall_between_two_windows_is_not_a_wall_across_and_the_windows_keep_their_width() {
    let mut s = new();
    on(&mut s, "A-MURS");
    let windows = [[800.0, 2600.0], [3100.0, 4900.0]];
    for y in [0.0, 120.0, 320.0] {
        for (a, b) in [(-1000.0, 800.0), (2600.0, 3100.0), (4900.0, 9000.0)] {
            line(&mut s, [a, y], [b, y]);
        }
    }
    for x in windows.into_iter().flatten() {
        line(&mut s, [x, 0.0], [x, 320.0]);
    }
    on(&mut s, "A-FENETRES");
    for [a, b] in windows {
        for y in [0.0, 125.0, 195.0, 320.0] {
            line(&mut s, [a, y], [b, y]);
        }
        for x in [a, b] {
            line(&mut s, [x, 125.0], [x, 195.0]);
        }
    }
    s.execute("planconvert", &json!({"apply": true})).unwrap();
    let d = s.doc().unwrap();
    let walls: Vec<_> = d.model.iter().filter_map(|e| cadcraft_doc::wall_of(e)).collect();
    assert!(!walls.is_empty() && walls.iter().all(|w| w.style.thickness() < 400.0), "no wall as thick as the pier is wide");
    let widths: Vec<f64> = d.model.iter().filter_map(|e| cadcraft_doc::opening_of(e)).map(|o| o.width_mm).collect();
    assert!(!widths.is_empty() && widths.iter().all(|w| (w - 1800.0).abs() < 5.0), "{widths:?}");
}
