//! What a review of the pipes, their parts, their risers and their supports found.

use cadcraft_doc::{Drawing, EntityKind, Handle, PipeParams, part_of, pipe_riser_of};
use cadcraft_engine::Session;
use cadcraft_engine::geom::Vec2;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn hd(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

fn pipes(s: &mut Session, p: Value) -> Vec<Handle> {
    s.execute("pipeadd", &p).unwrap()["handles"].as_array().unwrap().iter().map(hd).collect()
}

fn pipe(s: &Session, h: Handle) -> (PipeParams, Vec2, Vec2) {
    s.doc().unwrap().pipe_ends(h).unwrap()
}

fn all_pipes(s: &Session) -> Vec<(PipeParams, Vec2, Vec2)> {
    let d = s.doc().unwrap();
    d.model.iter().filter_map(|e| d.pipe_ends(e.handle)).collect()
}

#[test]
fn a_new_part_never_takes_the_tag_of_one_that_is_there() {
    let mut s = metric();
    let add = |s: &mut Session, x: i32| s.execute("pipepartadd", &json!({ "at": [x, 0], "model": "Isolation valve (ball)" })).unwrap();
    let first = add(&mut s, 0);
    let second = add(&mut s, 1000);
    s.execute("erase", &json!({ "handles": [first["handle"]] })).unwrap();
    assert_ne!(add(&mut s, 2000)["name"], second["name"]);
}

#[test]
fn the_pipes_follow_the_length_of_the_part_between_them() {
    let mut s = metric();
    pipes(&mut s, json!({ "points": [[0, 0], [5000, 0]], "service": "chilledWater", "dn": 50, "network": "CTA" }));
    let part = s.execute("pipepartadd", &json!({ "at": [2000, 0], "model": "Isolation valve (ball)" })).unwrap();
    // What is not drawn between the two pipes is the part.
    let gap = |s: &Session| 5000.0 - all_pipes(s).iter().map(|(_, a, b)| a.dist(*b)).sum::<f64>();
    for length in [400.0, 80.0] {
        s.execute("pipepartedit", &json!({ "handle": part["handle"], "length": length })).unwrap();
        assert!((gap(&s) - length).abs() < 1e-6, "{} for {length}", gap(&s));
    }
    // Longer than the pipe beside it: refused, and nothing has moved.
    assert!(s.execute("pipepartedit", &json!({ "handle": part["handle"], "length": 4500 })).is_err());
    assert!((gap(&s) - 80.0).abs() < 1e-6);
    // Another model keeps its network.
    s.execute("pipepartedit", &json!({ "handle": part["handle"], "model": "Balancing valve (TA)" })).unwrap();
    assert_eq!(part_of(s.doc().unwrap().entity(hd(&part["handle"])).unwrap()).unwrap().network, "CTA");
}

#[test]
fn a_pipe_cut_by_a_part_keeps_its_length_and_its_elbow_once() {
    let mut s = metric();
    let run = pipes(&mut s, json!({ "points": [[0, 0], [0, 3000], [6000, 3000]], "service": "hotWater", "dn": 50 }))[1];
    s.execute("pipeedit", &json!({ "handle": run.hex(), "extra": 5 })).unwrap();
    s.doc_mut().unwrap().draw_pipe_elbows(&cadcraft_doc::Space::Model).unwrap();
    let elbows = |s: &Session| all_pipes(s).iter().filter(|(p, ..)| p.elbow.is_some()).count();
    assert_eq!(elbows(&s), 1);
    s.execute("pipepartadd", &json!({ "at": [3000, 3000], "model": "Isolation valve (ball)" })).unwrap();
    let all = all_pipes(&s);
    assert_eq!((all.len(), elbows(&s)), (3, 1));
    assert!((all.iter().map(|(p, ..)| p.extra_m).sum::<f64>() - 5.0).abs() < 1e-9);
}

#[test]
fn a_route_serves_its_load_once() {
    let mut s = metric();
    pipes(&mut s, json!({ "points": [[0, 0], [5000, 0], [5000, 4000]], "service": "chilledWater", "load": 10, "source": true }));
    let r = s.execute("pipesize", &json!({})).unwrap();
    assert!((r["networks"][0]["totalLoad"].as_f64().or(r["networks"][0]["load"].as_f64()).unwrap() - 10.0).abs() < 1e-9, "{r}");
}

#[test]
fn a_drain_is_sized_for_its_own_slope_and_a_size_given_is_checked() {
    let sized = |edit: Value| {
        let mut s = metric();
        let h = pipes(&mut s, json!({ "points": [[0, 0], [5000, 0]], "service": "condensate", "load": 400, "source": true }))[0];
        let mut e = edit;
        e["handle"] = json!(h.hex());
        s.execute("pipeedit", &e).unwrap();
        let r = s.execute("pipesize", &json!({})).unwrap();
        (pipe(&s, h).0, r["networks"][0]["warnings"].to_string() + &r["warnings"].to_string())
    };
    let (flat, steep) = (sized(json!({ "slope": 0.2 })).0, sized(json!({ "slope": 5 })).0);
    assert!(flat.dn_mm > steep.dn_mm, "{} then {}", flat.dn_mm, steep.dn_mm);
    let (kept, said) = sized(json!({ "slope": 0.2, "dn": 20 }));
    assert_eq!(kept.dn_mm, 20.0);
    assert!(said.contains("too small"), "{said}");
}

#[test]
fn renaming_a_network_leaves_the_other_names_alone() {
    let mut s = metric();
    let h = pipes(&mut s, json!({ "points": [[0, 0], [5000, 0], [9000, 0]], "service": "chilledWater" }));
    let d = s.doc_mut().unwrap();
    for (h, name) in h.iter().zip(["Nord", "Sud"]) {
        let (mut p, ..) = d.pipe_ends(*h).unwrap();
        p.network = name.into();
        d.regenerate_pipe(*h, &p).unwrap();
    }
    d.rename_pipe_network("Nord", "Est").unwrap();
    assert_eq!(h.iter().map(|h| pipe(&s, *h).0.network).collect::<Vec<_>>(), ["Est", "Sud"]);
}

#[test]
fn a_waste_water_line_goes_down_and_turning_a_scaled_riser_keeps_its_place() {
    let mut s = metric();
    let r = s
        .execute(
            "piperiseradd",
            &json!({ "points": [[0, 0], [600, 0], [600, 600], [0, 600]], "name": "CT1", "lines": [{ "service": "wasteWater" }] }),
        )
        .unwrap();
    let h = hd(&r["handle"]);
    let riser = pipe_riser_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert!(!riser.lines[0].flows_up(true));
    assert!(s.execute("piperiseredit", &json!({ "handle": h.hex(), "line": { "index": 1, "direction": "up" } })).is_err());
    let d = s.doc_mut().unwrap();
    d.modify_entity(h, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            (i.scale.x, i.scale.y) = (2.0, 2.0);
        }
    })
    .unwrap();
    let centre = |d: &Drawing| d.pipe_riser_outline(h).unwrap().1.iter().fold(Vec2::ZERO, |a, p| a + *p * 0.25);
    let before = centre(d);
    d.turn_riser(h, 1.0).unwrap();
    assert!(centre(d).near(before, 1e-6), "{:?} then {:?}", before, centre(d));
}

#[test]
fn a_support_under_a_link_is_as_low_as_its_largest_tube_and_counts_a_run_once() {
    let mut s = metric();
    let h = pipes(&mut s, json!({ "points": [[0, 0], [6000, 0]], "service": "refrigerantPair", "dn": "3/8", "gas": "1 1/8", "altitude": 2.5 }))[0];
    let r = s.execute("supports", &json!({ "handles": [h.hex(), h.hex()], "spacing": 1.5 })).unwrap();
    let places = s.doc().unwrap().supports_of(h);
    assert_eq!(r["supports"], json!(places.len()), "{r}");
    assert!(places[0].height_mm > 28.0, "{}", places[0].height_mm);
}

#[test]
fn the_top_of_a_sloping_run_is_read_where_it_is_crossed() {
    let mut s = metric();
    let h = pipes(&mut s, json!({ "points": [[0, 0], [6000, 0]], "service": "chilledWater", "dn": 50, "altitude": 1 }))[0];
    s.execute("pipeedit", &json!({ "handle": h.hex(), "endAltitude": 2 })).unwrap();
    let d = s.doc().unwrap();
    let top = |x: f64| d.crossed_run(h, Vec2::new(x, 0.0)).unwrap().top_mm.unwrap();
    assert!((top(6000.0) - top(0.0) - 1000.0).abs() < 1.0, "{} {}", top(0.0), top(6000.0));
}

#[test]
fn a_hair_of_pipe_in_a_straight_run_is_no_cross() {
    let mut s = metric();
    pipes(&mut s, json!({ "points": [[0, 0], [5000, 0], [5005, 0], [9000, 0]], "service": "chilledWater", "dn": 50 }));
    assert!(s.doc().unwrap().pipe_fittings().is_empty(), "{:?}", s.doc().unwrap().pipe_fittings());
}

#[test]
fn a_flow_no_pipe_takes_is_told() {
    let warned = |load: f64| {
        let mut s = metric();
        pipes(&mut s, json!({ "points": [[0, 0], [5000, 0]], "service": "chilledWater", "load": load, "source": true }));
        s.execute("pipesize", &json!({})).unwrap().to_string().contains("no larger tube")
    };
    assert!(!warned(50.0) && warned(200_000.0));
}
