//! GBXMLOUT: what the file for thermal calculation holds.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// Two rooms side by side with a wall between them, a window outside and a door between.
fn two_rooms(units: f64, mirrored: bool) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = if units == 1.0 { Drawing::new_metric() } else { Drawing::new_imperial() };
    let at = |x: f64, y: f64| json!([if mirrored { -x } else { x } * units, y * units]);
    let wall =
        |s: &mut Session, a: Value, b: Value| s.execute("walladd", &json!({"points": [a, b], "style": "Partition 72/48"})).unwrap()["handle"].clone();
    let south = wall(&mut s, at(0.0, 0.0), at(8000.0, 0.0));
    wall(&mut s, at(8000.0, 0.0), at(8000.0, 4000.0));
    wall(&mut s, at(8000.0, 4000.0), at(0.0, 4000.0));
    wall(&mut s, at(0.0, 4000.0), at(0.0, 0.0));
    let middle = wall(&mut s, at(5000.0, 0.0), at(5000.0, 4000.0));
    for (name, a, b) in [("Séjour <1>", 40.0, 4960.0), ("Cellier", 5040.0, 7960.0)] {
        let points = [at(a, 40.0), at(b, 40.0), at(b, 3960.0), at(a, 3960.0)];
        s.execute("spaceadd", &json!({"points": points, "name": name, "use": "living"})).unwrap();
    }
    s.execute("openingadd", &json!({"wall": south, "distance": 2000.0 * units, "from": "start", "type": "window", "width": 1200, "sill": 900}))
        .unwrap();
    s.execute("openingadd", &json!({"wall": middle, "distance": 2000.0 * units, "from": "start", "type": "door", "width": 830})).unwrap();
    s
}

/// The polygons after `mark`, one for each time it is found, in metres.
fn polygons(xml: &str, mark: &str) -> Vec<Vec<[f64; 3]>> {
    let numbers = |t: &str| t.split("<Coordinate>").skip(1).map(|c| c.split('<').next().unwrap().parse::<f64>().unwrap()).collect::<Vec<_>>();
    xml.split(mark).skip(1).map(|t| numbers(t.split("</PolyLoop>").next().unwrap()).chunks(3).map(|c| [c[0], c[1], c[2]]).collect()).collect()
}

/// The normal of a polygon, as long as twice its area.
fn normal(p: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (k, a) in p.iter().enumerate() {
        let b = p[(k + 1) % p.len()];
        for i in 0..3 {
            n[i] += a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3];
        }
    }
    n
}

#[test]
fn the_file_holds_each_wall_once_facing_out_with_its_openings_in_it() {
    let dir = std::env::temp_dir().join(format!("cadcraft-gbxml-{}", std::process::id()));
    for (units, mirrored) in [(1.0, false), (1.0, true), (1.0 / 25.4, false), (1.0 / 25.4, true)] {
        let mut s = two_rooms(units, mirrored);
        let path = dir.join("plan.xml");
        let r = s.execute("gbxmlout", &json!({"path": path})).unwrap();
        let xml = std::fs::read_to_string(&path).unwrap();
        assert_eq!((r["rooms"].clone(), r["openings"].clone(), r["openingsLeft"].clone()), (json!(2), json!(2), json!(0)), "{units} {mirrored}: {r}");
        assert_eq!(xml.matches("surfaceType=\"InteriorWall\"").count(), 1, "the wall between the rooms is one wall");
        let inner = xml.split("surfaceType=\"InteriorWall\"").nth(1).unwrap().split("</Surface>").next().unwrap();
        assert_eq!(inner.matches("<AdjacentSpaceId").count(), 2);
        assert!(inner.contains("NonSlidingDoor") && xml.contains("Séjour &lt;1&gt;"));
        // The outer walls add up to the outline of the rooms, whatever the units, and face away from the middle of the plan.
        let outer = polygons(&xml, "surfaceType=\"ExteriorWall\"");
        let middle = [if mirrored { -4.0 } else { 4.0 }, 2.0];
        let mut length = 0.0;
        for p in &outer {
            let n = normal(p);
            assert!(n[0] * (p[0][0] - middle[0]) + n[1] * (p[0][1] - middle[1]) > 0.0, "{p:?}");
            length += (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
        }
        assert!((length - 2.0 * (4.92 + 2.92) - 2.0 * 3.92).abs() < 0.05, "{length}");
        // The window is within its wall.
        let (window, wall) =
            (&polygons(&xml, "OperableWindow")[0], outer.iter().find(|p| normal(p)[1] < -1.0 && p.iter().any(|q| q[0].abs() < 1.0)).unwrap());
        for i in 0..3 {
            let range = |p: &[[f64; 3]]| p.iter().fold((f64::MAX, f64::MIN), |r, q| (r.0.min(q[i]), r.1.max(q[i])));
            assert!(range(window).0 >= range(wall).0 && range(window).1 <= range(wall).1);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_drawing_without_rooms_writes_nothing_and_says_why() {
    let mut s = Session::new();
    let path = std::env::temp_dir().join(format!("cadcraft-gbxml-none-{}.xml", std::process::id()));
    assert!(s.execute("gbxmlout", &json!({"path": path})).unwrap_err().to_string().contains("rooms"));
    assert!(!path.exists());
    assert!(s.execute("gbxmlout", &json!({"path": "plan.dxf"})).is_err());
}
