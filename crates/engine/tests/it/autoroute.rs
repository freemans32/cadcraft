//! AUTOROUTE: the way of a run between two points, round what is at its height.

use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn route(s: &mut Session, p: Value) -> Value {
    s.execute("autoroute", &p).unwrap()
}

fn points(r: &Value) -> Vec<(f64, f64)> {
    r["points"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

fn column(s: &mut Session, x: f64, y: f64) {
    s.execute("columnadd", &json!({ "at": [x, y], "section": "HEB300" })).unwrap();
}

#[test]
fn a_run_goes_round_what_is_at_its_height_and_under_what_is_not() {
    let mut s = session();
    let straight = route(&mut s, json!({ "from": [0, 0], "to": [6000, 0], "diameter": 200, "preview": true }));
    assert_eq!(points(&straight).len(), 2);
    column(&mut s, 3000.0, 0.0);
    let round = route(&mut s, json!({ "from": [0, 0], "to": [6000, 0], "diameter": 200, "altitude": 2.5 }));
    let pts = points(&round);
    assert!(pts.len() > 2 && round["lengthMm"].as_f64() > straight["lengthMm"].as_f64());
    assert_eq!((pts[0], pts[pts.len() - 1]), ((0.0, 0.0), (6000.0, 0.0)));
    // Every piece leaves room for the elbows at its ends.
    let leg = |w: &[(f64, f64)]| (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs();
    assert!(pts.windows(2).all(|w| leg(w) >= 390.0), "{pts:?}");
    // Beside the column, by half of each and the space kept.
    let aside = pts.windows(2).filter(|w| w[0].0.min(w[1].0) < 3000.0 && w[0].0.max(w[1].0) > 3000.0).map(|w| w[0].1.abs()).fold(f64::MAX, f64::min);
    assert!(aside >= 150.0 + 100.0 + 50.0, "{aside}");
    let clashes = s.doc().unwrap().run_clashes(40.0);
    assert!(clashes.clashes.is_empty() && clashes.compared > 1, "{clashes:?}");
    // A duct across the way at another height is passed under; at its height with no end in reach, it closes the way.
    s.execute("ductadd", &json!({ "points": [[-200000, 5000], [200000, 5000]], "diameter": 300, "altitude": 3.0 })).unwrap();
    let under = route(&mut s, json!({ "from": [9000, 0], "to": [9000, 9000], "diameter": 200, "altitude": 2.5, "preview": true }));
    assert_eq!(points(&under).len(), 2);
    let e = s.execute("autoroute", &json!({ "from": [9000, 0], "to": [9000, 9000], "diameter": 200, "altitude": 2.9 })).unwrap_err().to_string();
    assert!(e.contains("There is one at 2.70 m"), "{e}");
}

#[test]
fn a_wall_is_gone_through_square_and_never_along() {
    let mut s = session();
    // A room turned by 30 degrees, in the frame of its walls: u along, v across.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let at = |u: f64, v: f64| json!([u * cos - v * sin, u * sin + v * cos]);
    s.execute("walladd", &json!({ "points": [at(0.0, 0.0), at(8000.0, 0.0), at(8000.0, 6000.0), at(0.0, 6000.0)], "closed": true })).unwrap();
    let r = route(&mut s, json!({ "from": at(2000.0, 3000.0), "to": at(5000.0, 9000.0), "diameter": 160, "altitude": 2.2 }));
    assert_eq!(r["walls"], 1);
    let frame = |(x, y): (f64, f64)| (x * cos + y * sin, y * cos - x * sin);
    let pts: Vec<_> = points(&r).into_iter().map(frame).collect();
    assert_eq!(pts.len(), 3, "one elbow is enough: {pts:?}");
    for w in pts.windows(2) {
        let (du, dv) = ((w[1].0 - w[0].0).abs(), (w[1].1 - w[0].1).abs());
        assert!(du < 0.1 || dv < 0.1, "square to the walls: {pts:?}");
    }
    // Over the top of the wall there is nothing to go through.
    assert_eq!(route(&mut s, json!({ "from": at(2000.0, 3000.0), "to": at(5000.0, 9000.0), "altitude": 4, "preview": true }))["walls"], 0);
    // The straight line between two points in line with a wall is inside it.
    let mut s = session();
    s.execute("walladd", &json!({ "points": [[0, 0], [8000, 0]] })).unwrap();
    let beside = route(&mut s, json!({ "from": [-1000, 0], "to": [9000, 0], "altitude": 2.2, "preview": true }));
    assert!(points(&beside).len() > 2 && beside["walls"] == 0, "{beside}");
    // A wall costs more than it is worth here: the way goes round its end.
    let mut s = session();
    s.execute("walladd", &json!({ "points": [[0, 0], [3000, 0]] })).unwrap();
    let ends = json!({ "from": [2500, -1000], "to": [2500, 1000], "diameter": 160, "altitude": 2.2, "preview": true });
    assert_eq!(route(&mut s, ends.clone())["walls"], 1);
    let mut dear = ends;
    dear["wallCost"] = json!(50);
    assert_eq!(route(&mut s, dear)["walls"], 0);
}

#[test]
fn a_run_leaves_the_duct_and_the_unit_it_starts_on() {
    let mut s = session();
    s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "diameter": 315, "altitude": 2.5 })).unwrap();
    let r = route(&mut s, json!({ "from": [4000, 0], "to": [6000, 3000], "diameter": 200, "altitude": 2.5 }));
    // It leaves the duct square and cuts it there: a tee.
    assert!(points(&r)[1].1 > 200.0, "{r}");
    assert!(s.doc().unwrap().run_clashes(0.0).clashes.is_empty());
    let d = s.doc().unwrap();
    assert_eq!(d.model.iter().filter(|e| d.duct_ends(e.handle).is_some()).count(), 2 + r["handles"].as_array().unwrap().len());
    // A pipe is laid with the settings of its own command, and what has no altitude is said.
    s.execute("pipeadd", &json!({ "points": [[0, 5000], [8000, 5000]], "service": "hotWater" })).unwrap();
    let p = route(&mut s, json!({ "from": [500, 6000], "to": [7000, 4000], "run": "pipe", "service": "chilledWater", "dn": 40, "altitude": 2.0 }));
    assert_eq!(p["noAltitude"], 1);
    assert_eq!(p["handles"].as_array().unwrap().len(), points(&p).len() - 1);
    for bad in [json!({ "from": [0, 0], "to": [0, 0] }), json!({ "from": [0, 0], "to": [1, 0], "run": "road" }), json!({ "from": [0, 0] })] {
        assert!(s.execute("autoroute", &bad).is_err(), "{bad}");
    }
}

#[test]
fn the_prompts_lay_a_route_and_keep_asking_when_there_is_none() {
    let mut s = session();
    s.execute("ductadd", &json!({ "points": [[-200000, 5000], [200000, 5000]], "diameter": 300, "altitude": 2.5 })).unwrap();
    let before = s.doc().unwrap().model.iter().count();
    s.start("autoroute").unwrap();
    for t in ["Size", "200", "1000,0", "1000,9000"] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(s.doc().unwrap().model.iter().count(), before, "nothing leads there at that height");
    for t in ["Altitude", "2", "1000,9000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.doc().unwrap().model.iter().count() > before);
}

#[test]
fn a_run_never_turns_inside_a_wall_on_the_slant() {
    let mut s = session();
    // The long wall gives the building its direction; the other is at 45 degrees to it, on the line x + y = 6000.
    s.execute("walladd", &json!({ "points": [[-20000, -9000], [40000, -9000]] })).unwrap();
    s.execute("walladd", &json!({ "points": [[-6000, 12000], [12000, -6000]] })).unwrap();
    let r = route(&mut s, json!({ "from": [0, 0], "to": [6000, 6000], "diameter": 200, "altitude": 2.2, "preview": true }));
    let pts = points(&r);
    assert!(r["walls"].as_u64() >= Some(1) && pts.len() > 2, "{r}");
    let from_axis = |p: &(f64, f64)| (p.0 + p.1 - 6000.0).abs() / std::f64::consts::SQRT_2;
    assert!(pts.iter().all(|p| from_axis(p) > 200.0), "{pts:?}");
}
