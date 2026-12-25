//! ISOVIEW: the network it shows, its true lengths and heights, and how it follows the plan.

use cadcraft_doc::{Drawing, EntityKind, Handle};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn pipe(s: &mut Session, points: Value, more: Value) -> String {
    let mut p = json!({ "points": points, "service": "coldWater" });
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    s.execute("pipeadd", &p).unwrap()["handles"][0].as_str().unwrap().to_string()
}

/// The lengths of the lines of a view and its texts.
fn picture(s: &Session, view: &Value) -> (Vec<f64>, Vec<String>) {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(Handle::parse_hex(view.as_str().unwrap()).unwrap()).unwrap().kind else { panic!() };
    let (mut lines, mut texts) = (Vec::new(), Vec::new());
    for e in d.block(&i.block).unwrap().entities.iter() {
        match &e.kind {
            EntityKind::Line(l) => lines.push((l.b.x - l.a.x).hypot(l.b.y - l.a.y)),
            EntityKind::Text(t) => texts.push(t.value.clone()),
            _ => {}
        }
    }
    (lines, texts)
}

fn has(lines: &[f64], long: f64) -> bool {
    lines.iter().any(|l| (l - long).abs() < 1.0)
}

#[test]
fn a_network_is_shown_at_its_true_lengths_with_the_vertical_where_the_level_changes() {
    let mut s = metric();
    let low = pipe(&mut s, json!([[0, 0], [4000, 0]]), json!({ "altitude": 0.4 }));
    pipe(&mut s, json!([[4000, 0], [4000, 3000]]), json!({ "altitude": 2.6 }));
    // A branch from the middle of it with no altitude, a hot pipe and a cold one far away.
    pipe(&mut s, json!([[4000, 1500], [6500, 1500]]), json!({}));
    pipe(&mut s, json!([[0, 0], [0, -5000]]), json!({ "service": "domesticHotWater" }));
    pipe(&mut s, json!([[0, 20000], [7000, 20000]]), json!({}));
    let r = s.execute("isoview", &json!({ "handles": [low], "at": [0, -20000] })).unwrap();
    assert_eq!((&r["runs"], &r["rises"], &r["noAltitude"]), (&json!(3), &json!(1), &json!(1)), "{r}");
    let (lines, texts) = picture(&s, &r["handle"]);
    assert!([4000.0, 3000.0, 2500.0, 2200.0].iter().all(|l| has(&lines, *l)), "along the three directions: {lines:?}");
    assert!((r["lengthM"].as_f64().unwrap() - 11.7).abs() < 0.01, "{r}");
    assert!(texts.iter().any(|t| t.contains("2.20 m")) && texts.contains(&"+0.40".to_string()) && texts.contains(&"+2.60".to_string()), "{texts:?}");
    // From another corner: the same lengths.
    s.execute("isoviewedit", &json!({ "handles": [r["handle"]], "turn": 1 })).unwrap();
    assert!(has(&picture(&s, &r["handle"]).0, 4000.0));
    assert!(s.execute("isoviewedit", &json!({ "handles": [r["handle"]], "turn": 4 })).is_err());
    assert!(s.execute("isoviewedit", &json!({ "handles": [low], "turn": 1 })).is_err());
}

#[test]
fn the_view_follows_the_plan() {
    let mut s = metric();
    let a = pipe(&mut s, json!([[0, 0], [4000, 0]]), json!({ "altitude": 1 }));
    let whole = s.execute("isoview", &json!({ "handles": [a], "at": [0, -20000] })).unwrap()["handle"].clone();
    let one = s.execute("isoview", &json!({ "handles": [a], "whole": false, "at": [20000, -20000] })).unwrap()["handle"].clone();
    pipe(&mut s, json!([[4000, 0], [4000, 3300]]), json!({ "altitude": 1 }));
    assert!(has(&picture(&s, &whole).0, 3300.0), "a pipe drawn later is in the view of the network");
    assert!(!has(&picture(&s, &one).0, 3300.0), "and not in the view of one run");
    s.execute("pipeedit", &json!({ "handles": [a], "altitude": 1.75 })).unwrap();
    assert!(has(&picture(&s, &whole).0, 750.0), "the rise between them");
    // The run it was asked from is gone, not its network.
    let mut t = metric();
    let first = pipe(&mut t, json!([[0, 0], [4000, 0]]), json!({}));
    pipe(&mut t, json!([[4000, 0], [4000, 3000]]), json!({}));
    let view = t.execute("isoview", &json!({ "handles": [first], "at": [0, -20000] })).unwrap()["handle"].clone();
    t.execute("erase", &json!({ "handles": [first] })).unwrap();
    pipe(&mut t, json!([[4000, 3000], [6100, 3000]]), json!({}));
    let (lines, _) = picture(&t, &view);
    assert!(has(&lines, 2100.0) && !has(&lines, 4000.0), "{lines:?}");
    // The runs gone, the picture is left.
    let before = picture(&s, &one);
    s.execute("erase", &json!({ "handles": [a] })).unwrap();
    assert_eq!(picture(&s, &one), before);
}

#[test]
fn the_view_still_follows_the_plan_once_saved_and_opened_again() {
    cadcraft_io::dwg_worker::allow_in_process();
    for name in ["a.dwg", "a.dxf"] {
        let mut s = metric();
        let a = pipe(&mut s, json!([[0, 0], [4000, 0]]), json!({ "altitude": 1 }));
        s.execute("isoview", &json!({ "handles": [a], "at": [0, -20000] })).unwrap();
        let bytes = cadcraft_io::write(s.doc().unwrap(), name).unwrap();
        *s.doc_mut().unwrap() = cadcraft_io::read(&bytes, name).unwrap();
        let view = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::iso_view_of(e).is_some()).unwrap().handle.hex();
        pipe(&mut s, json!([[4000, 0], [4000, 3300]]), json!({ "altitude": 1 }));
        assert!(has(&picture(&s, &json!(view)).0, 3300.0), "{name}");
    }
}

#[test]
fn a_valve_joins_the_two_pipes_it_is_between_and_is_named() {
    let mut s = metric();
    let a = pipe(&mut s, json!([[0, 0], [1470, 0]]), json!({ "altitude": 1.25 }));
    pipe(&mut s, json!([[1530, 0], [3000, 0]]), json!({}));
    s.execute("pipepartadd", &json!({ "at": [1500, 0], "kind": "isolationValve", "name": "V7" })).unwrap();
    let r = s.execute("isoview", &json!({ "handles": [a], "at": [0, -20000] })).unwrap();
    let (_, texts) = picture(&s, &r["handle"]);
    assert!(texts.contains(&"V7".to_string()), "{texts:?}");
    assert_eq!(r["runs"], 2, "the pipes on both sides are in it: {r}");
    assert_eq!(texts.iter().filter(|t| *t == "+1.25").count(), 2, "the second takes the altitude of the first: {texts:?}");
}

#[test]
fn what_is_put_on_the_runs_is_named_and_the_view_follows_it() {
    let mut s = metric();
    let a = pipe(&mut s, json!([[0, 0], [3000, 0]]), json!({ "altitude": 1 }));
    let duct = s.execute("ductadd", &json!({ "points": [[0, 9000], [5000, 9000]], "diameter": 160 })).unwrap()["handles"][0].clone();
    let water = s.execute("isoview", &json!({ "handles": [a], "at": [0, -20000] })).unwrap()["handle"].clone();
    let air = s.execute("isoview", &json!({ "handles": [duct], "at": [20000, -20000] })).unwrap()["handle"].clone();
    let shows = |s: &Session, view: &Value, text: &str| picture(s, view).1.iter().any(|t| t == text);
    // Nothing but the unit, the valve or the terminal changes.
    let unit = s.execute("equipmentadd", &json!({ "at": [3300, 0], "kind": "cassette", "name": "UI-4" })).unwrap();
    assert!(shows(&s, &water, "UI-4"), "{unit}");
    s.execute("pipepartadd", &json!({ "at": [1500, 0], "kind": "isolationValve", "name": "V9" })).unwrap();
    assert!(shows(&s, &water, "V9"));
    s.execute("airterminaladd", &json!({ "at": [5000, 9000], "flow": 180, "air": "supply" })).unwrap();
    assert!(shows(&s, &air, "180 m³/h") && !shows(&s, &water, "180 m³/h"));
}

#[test]
fn a_duct_and_the_prompts_draw_a_view_too() {
    let mut s = metric();
    let d = s.execute("ductadd", &json!({ "points": [[0, 0], [5000, 0], [5000, 2000]], "diameter": 250, "altitude": 2.5 })).unwrap()["handles"][0]
        .clone();
    s.execute("select", &json!({ "handles": [d] })).unwrap();
    s.start("isoview").unwrap();
    s.cmdline("T").unwrap();
    s.cmdline("0,-9000").unwrap();
    let view = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::iso_view_of(e).is_some()).unwrap();
    assert_eq!(cadcraft_doc::iso_view_of(view).unwrap().turn, 1);
    let (lines, texts) = picture(&s, &json!(view.handle.hex()));
    assert!(has(&lines, 5000.0) && has(&lines, 2000.0), "{lines:?}");
    assert!(texts.iter().any(|t| t.starts_with("Ø250")), "{texts:?}");
    s.execute("walladd", &json!({ "points": [[0, 9000], [3000, 9000]] })).unwrap();
    let wall = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::wall_of(e).is_some()).unwrap().handle.hex();
    assert!(s.execute("isoview", &json!({ "handles": [wall], "at": [0, 0] })).is_err());
}
