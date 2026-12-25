//! TRUNKINGADD lays trunking runs with their fittings drawn as they meet (flat elbows, tees, end caps) and a coupler every 2 m; a vertical length
//! rises or drops at a point; TRUNKINGEDIT changes the size; the take-offs count it all.

use cadcraft_doc::{Drawing, EntityKind, Handle, TrunkingUsage, trunking_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn hd(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

fn lines_in(s: &Session, h: Handle) -> usize {
    let d = s.doc().unwrap();
    let Some(EntityKind::Insert(i)) = d.entity(h).map(|e| &e.kind) else { panic!("not a block reference") };
    d.block(&i.block).unwrap().entities.iter().filter(|e| matches!(e.kind, EntityKind::Line(_))).count()
}

#[test]
fn trunking_gets_its_elbow_tee_end_caps_and_couplers_and_the_take_off_counts_them() {
    let mut s = metric();
    // An L along two walls, a branch ending on the side of the first run, and a rise at the far end.
    let l = s.execute("trunkingadd", &json!({"points": [[0, 0], [5000, 0], [5000, 3000]], "size": "80x60"})).unwrap();
    let branch = s.execute("trunkingadd", &json!({"points": [[2500, 1500], [2500, 0]]})).unwrap();
    s.execute("trunkingadd", &json!({"points": [[5000, 3000]], "rise": 2.2})).unwrap();
    let d = s.doc().unwrap();
    let runs: Vec<_> = l["handles"].as_array().unwrap().iter().map(|h| trunking_of(d.entity(hd(h)).unwrap()).unwrap()).collect();
    assert_eq!(runs.iter().filter(|r| r.elbow.is_some()).count(), 1, "one flat elbow at the corner");
    assert!(runs[0].cap_start && !runs[0].cap_end, "the free start is closed, the corner is not");
    assert!(!runs[1].cap_end, "the end at the rise goes on up, no end cap");
    let b = trunking_of(d.entity(hd(&branch["handles"][0])).unwrap()).unwrap();
    assert!(b.tee_end && b.trim_end_mm > 0.0, "the branch stops at the side of the run it joins");
    // 5 m less the elbow: couplers at 2 m and 4 m; 3 m less the elbow: one at 2 m.
    assert_eq!(runs[0].couplers() + runs[1].couplers(), 3);
    let q = d.trunking_quantities(TrunkingUsage::Clim);
    let q80 = q.iter().find(|q| q.size == "80×60").unwrap();
    assert_eq!((q80.elbows, q80.tees, q80.rises), (1, 1, 1));
    assert!((q80.length_m - (5.0 + 3.0 + 1.5 + 2.2)).abs() < 0.01, "the rise is counted with the runs: {}", q80.length_m);
    assert_eq!(q80.bars, 6, "11.7 m takes six 2 m lengths");
    assert!(d.trunking_quantities(TrunkingUsage::Electric).is_empty());
    let t = s.execute("hvactakeoff", &json!({})).unwrap();
    assert!(t.to_string().contains("\"trunking\""), "the HVAC take-off lists the trunking");
}

#[test]
fn trunkingedit_redraws_at_the_new_size_and_hides_the_couplers() {
    let mut s = metric();
    let r = s.execute("trunkingadd", &json!({"points": [[0, 0], [6000, 0]], "usage": "electric"})).unwrap();
    let h = hd(&r["handles"][0]);
    let before = lines_in(&s, h);
    s.execute("trunkingedit", &json!({"handle": h.hex(), "size": "100x40", "couplers": false})).unwrap();
    let t = trunking_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!((t.width_mm, t.height_mm), (100.0, 40.0));
    assert!(lines_in(&s, h) < before, "the couplers are no longer drawn");
    assert_eq!(t.couplers(), 2, "but still counted");
    assert!(s.execute("trunkingedit", &json!({"handle": h.hex(), "size": "big"})).is_err());
}

#[test]
fn a_cable_tray_says_how_full_it_is_and_gives_its_cables_their_letter() {
    let mut s = metric();
    let r = s.execute("trunkingadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000]], "usage": "wireTray", "size": "100x30", "reserve": 45})).unwrap();
    let first = r["handles"][0].clone();
    let layings = |s: &Session| -> Vec<&'static str> { s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::cable_of(e)).map(|c| c.laying.name()).collect() };
    // Two along it, one crossing it, one beside it, one along it with no section.
    for (points, section) in [
        (json!([[100, 20], [5000, 20]]), json!("5G50")),
        (json!([[3000, -20], [5900, -20]]), json!("1x240")),
        (json!([[2000, -900], [2000, 900]]), json!("5G16")),
        (json!([[0, 300], [6000, 300]]), json!("5G16")),
        (json!([[0, 0], [6000, 0]]), json!(null)),
    ] {
        s.execute("cableadd", &json!({"points": points, "section": section})).unwrap();
    }
    let before = layings(&s);
    let look = s.execute("trayfill", &json!({"handles": [first], "laying": false})).unwrap();
    assert_eq!(layings(&s), before, "only looked at");
    let t = &look["trays"][0];
    assert_eq!((t["cables"].as_u64(), t["unknown"].as_u64()), (Some(3), Some(1)), "{look}");
    let fill = t["fillPercent"].as_f64().unwrap();
    // Alone, the larger cable takes less; the reserve asks for a wider tray, which then suits.
    s.execute("trayfill", &json!({})).unwrap();
    assert_eq!(layings(&s), ["E", "F", "B", "B", "E"]);
    assert_eq!(t["ok"], false, "{look}");
    let wide = t["enoughMm"].as_f64().unwrap();
    s.execute("trunkingedit", &json!({"handle": first, "width": wide})).unwrap();
    let after = s.execute("trayfill", &json!({"handles": [first]})).unwrap();
    assert_eq!(after["trays"][0]["ok"], true);
    assert!(after["trays"][0]["fillPercent"].as_f64().unwrap() < fill && wide > 100.0);
    // Counted apart from the trunking, in 3 m lengths, elbow included.
    let d = s.doc().unwrap();
    let q = d.elec_takeoff("", &Default::default()).unwrap();
    assert!(q.trunking.is_empty() && q.trays.iter().map(|t| t.elbows).sum::<usize>() == 1 && q.trays.iter().all(|t| t.size.starts_with("CDF")));
}
