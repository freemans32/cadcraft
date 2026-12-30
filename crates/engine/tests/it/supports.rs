//! SUPPORTS: the supports of ducts, pipes and cable trays follow the run, and are counted.

use cadcraft_doc::{EntityKind, Handle, SUPPORT_LAYER, SupportKind};
use cadcraft_engine::Session;
use cadcraft_engine::geom::Vec2;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn run(s: &mut Session, cmd: &str, p: Value) -> Handle {
    let r = s.execute(cmd, &p).unwrap();
    Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap()
}

/// The pieces of the run's block on the layer of the supports.
fn drawn(s: &Session, h: Handle) -> usize {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a run is a block") };
    d.block(&i.block).unwrap().entities.iter().filter(|e| e.common.layer == SUPPORT_LAYER).count()
}

#[test]
fn supports_are_never_further_apart_than_the_spacing_and_follow_the_run() {
    let mut s = session();
    let a = run(&mut s, "ductadd", json!({ "points": [[0, 0], [7000, 0]], "width": 400, "height": 200, "altitude": 2.5 }));
    let b = run(&mut s, "ductadd", json!({ "points": [[7000, 0], [12000, 0]], "width": 400, "height": 200, "altitude": 2.5 }));
    s.execute("supports", &json!({ "handles": [a.hex(), b.hex()], "spacing": 1.5 })).unwrap();
    let d = s.doc().unwrap();
    let mut xs: Vec<f64> = [a, b].iter().flat_map(|h| d.supports_of(*h)).map(|p| p.at.x).collect();
    xs.sort_by(f64::total_cmp);
    // From one run to the next as along a run.
    assert!(xs.windows(2).all(|w| w[1] - w[0] <= 1500.0 + 1e-6), "{xs:?}");
    let place = &d.supports_of(a)[0];
    assert_eq!((place.kind, place.low_mm), (SupportKind::Trapeze, Some(2500.0)));
    // Its two rods are on each side of the duct, clear of it.
    assert!(place.rods.len() == 2 && place.rods.iter().all(|r| (r.y.abs() > 200.0) && (r.x - place.at.x).abs() < 1e-6));
    let (count, pieces) = (d.supports_of(a).len(), drawn(&s, a));
    assert!(pieces > 0);
    // Stretched, the run takes more of them, drawn as they are counted.
    s.doc_mut().unwrap().stretch_duct_grip(a, 0, Vec2::new(-9000.0, 0.0)).unwrap();
    let after = s.doc().unwrap().supports_of(a).len();
    assert!(after > count && drawn(&s, a) * count == pieces * after, "{count} → {after}");
    s.execute("supports", &json!({ "handles": [a.hex()], "remove": true })).unwrap();
    assert_eq!((s.doc().unwrap().supports_of(a).len(), drawn(&s, a)), (0, 0));
}

#[test]
fn each_run_takes_its_usual_support_and_the_take_off_says_what_is_to_confirm() {
    let mut s = session();
    let pipe = run(&mut s, "pipeadd", json!({ "points": [[0, 0], [6000, 0]], "service": "chilledWater", "dn": 50 }));
    let tray = run(&mut s, "trunkingadd", json!({ "points": [[0, 2000], [6000, 2000]], "usage": "perforatedTray" }));
    let trunking = run(&mut s, "trunkingadd", json!({ "points": [[0, 4000], [6000, 4000]], "usage": "clim" }));
    let line = run(&mut s, "line", json!({ "points": [[0, 9000], [6000, 9000]] }));
    let r = s.execute("supports", &json!({ "handles": [pipe.hex(), tray.hex(), trunking.hex(), line.hex()] })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["skipped"].as_u64(), r["toConfirm"].as_u64()), (Some(2), Some(2), Some(2)));
    let d = s.doc().unwrap();
    assert_eq!((d.supports_of(pipe)[0].kind, d.supports_of(tray)[0].kind), (SupportKind::Clamp, SupportKind::Trapeze));
    let q = d.support_quantities();
    assert!(q.len() == 2 && q.iter().all(|x| x.to_confirm));
    let total: usize = q.iter().map(|x| x.count).sum();
    assert_eq!(total as u64, r["supports"].as_u64().unwrap());
    // A spacing given is no longer to confirm; the kind stays.
    s.execute("supports", &json!({ "handles": [pipe.hex()], "spacing": 2 })).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.supports_of(pipe)[0].kind, SupportKind::Clamp);
    assert_eq!(d.support_quantities().iter().filter(|x| x.to_confirm).count(), 1);
    // A bracket has a plate on the side asked, and no rod.
    s.execute("supports", &json!({ "handles": [tray.hex()], "kind": "bracket" })).unwrap();
    let plate = |s: &Session| s.doc().unwrap().supports_of(tray)[0].plate.unwrap().y;
    let one = plate(&s);
    s.execute("supports", &json!({ "handles": [tray.hex()], "otherSide": true })).unwrap();
    assert!((one - 2000.0) * (plate(&s) - 2000.0) < 0.0 && s.doc().unwrap().supports_of(tray)[0].rods.is_empty());
}

#[test]
fn hostile_spacings_are_refused_and_change_nothing() {
    let mut s = session();
    let h = run(&mut s, "ductadd", json!({ "points": [[0, 0], [7000, 0]] }));
    for bad in [json!(0), json!(-1), json!(1e300), json!("x"), json!(0.001)] {
        assert!(s.execute("supports", &json!({ "handles": [h.hex()], "spacing": bad })).is_err());
    }
    assert!(s.execute("supports", &json!({ "handles": [h.hex()], "kind": "rope" })).is_err());
    assert!(s.doc().unwrap().supports_of(h).is_empty());
}

#[test]
fn typed_at_the_prompt_the_settings_apply_to_the_selection() {
    let mut s = session();
    let h = run(&mut s, "ductadd", json!({ "points": [[0, 0], [7000, 0]] }));
    s.start("supports").unwrap();
    for t in ["Spacing", "1,2", "Kind", "Trapeze"] {
        s.cmdline(t).unwrap();
    }
    s.input(cadcraft_engine::Input::Pick(vec![h])).unwrap();
    s.input(cadcraft_engine::Input::Enter).unwrap();
    assert!(s.running.is_none());
    let places = s.doc().unwrap().supports_of(h);
    assert!(places.iter().all(|p| p.kind == SupportKind::Trapeze) && places.windows(2).all(|w| w[1].at.x - w[0].at.x <= 1200.0 + 1e-6));
    // One undo takes them away.
    s.execute("undo", &json!({})).unwrap();
    assert!(s.doc().unwrap().supports_of(h).is_empty());
}

#[test]
fn a_frame_on_feet_has_a_post_clear_of_each_side_of_the_duct_and_a_foot_under_each() {
    let mut s = session();
    let h = run(&mut s, "ductadd", json!({ "points": [[0, 0], [7000, 0]], "width": 900, "height": 700, "altitude": 0.5 }));
    s.execute("supports", &json!({ "handles": [h.hex()], "kind": "trapeze" })).unwrap();
    let hung = drawn(&s, h);
    s.execute("supports", &json!({ "handles": [h.hex()], "kind": "feet" })).unwrap();
    let place = s.doc().unwrap().supports_of(h)[0].clone();
    assert_eq!((place.kind, place.rods.len()), (SupportKind::Feet, 2));
    assert!(place.rods[0].y * place.rods[1].y < 0.0 && place.rods.iter().all(|r| r.y.abs() > 450.0), "{place:?}");
    assert!(drawn(&s, h) > hung, "the feet show on the plan");
    let q = s.doc().unwrap().support_quantities();
    assert!(q.len() == 1 && q[0].name == SupportKind::Feet.name() && q[0].count == s.doc().unwrap().supports_of(h).len());
}
