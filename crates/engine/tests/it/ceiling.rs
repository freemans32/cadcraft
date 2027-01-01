//! Ceilings that are more than a grid of tiles, the floors carried by joists, and what follows them.

use cadcraft_doc::{CeilingInsulation, CeilingKind, CeilingParams, CeilingSupport, Drawing, Handle, ceiling_of, frame_of, slab_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn at(v: &Value) -> Handle {
    Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap()
}

fn ceiling(s: &Session, v: &Value) -> CeilingParams {
    ceiling_of(s.doc().unwrap().entity(at(v)).unwrap()).unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn counted(s: &mut Session, object: &str) -> Vec<Value> {
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    t["metalwork"].as_array().into_iter().flatten().filter(|q| q["object"] == object).cloned().collect()
}

/// A house of 10 by 8 m under trussed rafters.
fn under_trusses(s: &mut Session) -> Value {
    s.execute("roofframeadd", &json!({"points": [[0, 0], [10000, 0], [0, 8000]], "model": "trussedW", "elevation": 2.7, "pitch": 35})).unwrap()
}

#[test]
fn a_ceiling_under_trusses_hangs_from_every_one_it_needs_and_the_frame_takes_its_weight() {
    let mut s = session();
    let f = under_trusses(&mut s);
    let c = s.execute("ceilingadd", &json!({"points": rect(200.0, 200.0, 5000.0, 4000.0), "ceilingKind": "furring", "elevation": 2.5})).unwrap();
    let p = ceiling(&s, &c);
    let b = p.build.clone().unwrap();
    assert_eq!(b.above.support, CeilingSupport::Trusses);
    assert!(b.insulation != CeilingInsulation::None && b.vapour, "under a roof space it is insulated by itself");
    let (w, st) = (p.works(), p.study());
    // The furring goes across the trusses, which run along y.
    assert!(!w.members.is_empty() && w.members.iter().all(|(a, b)| (a.y - b.y).abs() < 1.0), "{:?}", w.members.first());
    assert!(st.warnings.is_empty() && st.hangers_mm > 0.0 && st.hangers_mm <= 1201.0, "{st:?}");
    // Every hanger is on a truss and goes up.
    let on_truss = |x: f64| b.above.bearers.iter().any(|l| (l[0].x - x).abs() < 1.0);
    assert!(w.hangers.iter().all(|(a, z)| z.z > a.z && on_truss(a.x)));
    let frame = |s: &Session| frame_of(s.doc().unwrap().entity(at(&f)).unwrap()).unwrap();
    assert!(frame(&s).drawn_ceiling_kg_m2.is_some_and(|kg| (kg - st.kg_m2).abs() < 0.1));
    // A heavier insulation closes the furring up, and the frame knows it.
    s.execute("designedit", &json!({"handle": c["handle"], "insulation": "rockWool", "insulationThickness": 400})).unwrap();
    let heavy = ceiling(&s, &c).study();
    assert!(heavy.pitch_mm < st.pitch_mm);
    assert!(frame(&s).drawn_ceiling_kg_m2.is_some_and(|kg| kg > st.kg_m2));
    // Trusses set further apart leave gaps the furring does not span: it is said.
    s.execute("roofframeedit", &json!({"handle": f["handle"], "spacing": 600})).unwrap();
    assert!(ceiling(&s, &c).build.unwrap().above.bearers.len() > b.above.bearers.len() || b.above.bearers.len() > 15);
    // Without its ceiling, the frame counts again the one it supposes.
    s.execute("erase", &json!({"handles": [c["handle"]]})).unwrap();
    assert_eq!(frame(&s).drawn_ceiling_kg_m2, None);
}

#[test]
fn a_ceiling_under_a_block_floor_hangs_between_its_joists_and_the_slab_counts_them() {
    let mut s = session();
    let slab = s.execute("slabadd", &json!({"points": rect(0.0, 0.0, 6000.0, 4000.0), "elevation": 3.0, "joists": "concrete"})).unwrap();
    let p = slab_of(s.doc().unwrap().entity(at(&slab)).unwrap()).unwrap();
    let j = p.joists.unwrap();
    assert_eq!(p.thickness_mm, j.height_mm());
    assert!(p.joist_lines().iter().all(|l| (l[0].x - l[1].x).abs() < 1.0), "the joists go the short way");
    assert!(p.cast_m3() < p.volume_m3());
    let c = s.execute("ceilingadd", &json!({"points": rect(0.0, 0.0, 6000.0, 4000.0), "ceilingKind": "furring", "elevation": 2.6})).unwrap();
    let q = ceiling(&s, &c);
    let b = q.build.clone().unwrap();
    assert_eq!((b.above.support, b.insulation), (CeilingSupport::Blocks, CeilingInsulation::None));
    assert!((b.above.under_mm.unwrap() - (3000.0 - p.thickness_mm)).abs() < 1.0);
    // Each thing is counted once: the blocks with the slab, the furring with the ceiling.
    let (floor, ceil) = (counted(&mut s, "Slab"), counted(&mut s, "Ceiling"));
    let has = |l: &[Value], item: &str| l.iter().any(|q| q["item"] == item);
    assert!(has(&floor, "Floor block") && !has(&ceil, "Floor block"), "{floor:?}");
    assert!(has(&ceil, "Furring") && has(&ceil, "Hanger") && has(&ceil, "Plasterboard") && !has(&floor, "Furring"), "{ceil:?}");
    // The slab goes up, the hangers follow.
    let long = |c: &CeilingParams| c.works().hangers.iter().map(|(a, b)| b.z - a.z).fold(0.0, f64::max);
    let before = long(&q);
    s.execute("slabedit", &json!({"handle": slab["handle"], "elevation": 3.2})).unwrap();
    assert!(long(&ceiling(&s, &c)) > before + 100.0);
    s.execute("undo", &json!({})).unwrap();
    assert!((long(&ceiling(&s, &c)) - before).abs() < 1.0, "one Undo takes both back");
    // A topping that is too thin is refused, and a solid slab has no joists to set.
    assert!(s.execute("slabedit", &json!({"handle": slab["handle"], "joistTop": 20})).is_err());
    s.execute("slabedit", &json!({"handle": slab["handle"], "joists": "none"})).unwrap();
    assert_eq!(ceiling(&s, &c).build.unwrap().above.support, CeilingSupport::Concrete);
    assert!(s.execute("slabedit", &json!({"handle": slab["handle"], "joistDepth": 200})).is_err());
}

#[test]
fn studs_go_the_short_way_and_say_when_the_room_is_too_wide() {
    let mut s = session();
    let mut span = |w: f64| {
        let c = s.execute("ceilingadd", &json!({"points": rect(0.0, w * 10.0, 9000.0, w), "ceilingKind": "studs", "elevation": 2.4})).unwrap();
        ceiling(&s, &c).study()
    };
    let (narrow, wide, hall) = (span(1500.0), span(3000.0), span(7000.0));
    assert!((narrow.span_m - 1.5).abs() < 0.01 && narrow.warnings.is_empty(), "{narrow:?}");
    assert!(wide.warnings.is_empty() && wide.stud != narrow.stud);
    assert!(!hall.warnings.is_empty());
}

#[test]
fn a_duct_under_a_ceiling_is_boxed_in_and_a_hatch_opens_it() {
    let mut s = session();
    let c = s.execute("ceilingadd", &json!({"points": rect(0.0, 0.0, 6000.0, 4000.0), "ceilingKind": "furring", "elevation": 2.6})).unwrap();
    let d = s.execute("ductadd", &json!({"points": [[-1000, 2000], [7000, 2000]], "width": 400, "height": 200, "altitude": 2.3})).unwrap();
    let duct = d["handles"][0].clone();
    let r = s.execute("ceilingcasing", &json!({"duct": duct})).unwrap();
    assert!(r["drop"].as_f64().unwrap() > 300.0, "under the duct: {r}");
    let p = ceiling(&s, &c);
    let ring = &p.build.as_ref().unwrap().drops[0].outline;
    let (lo, hi) = ring.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.x), a.1.max(q.x)));
    assert!((hi - lo - 6000.0).abs() < 1.0, "it stops at the walls");
    let boards = |s: &mut Session| counted(s, "Ceiling").iter().find(|q| q["item"] == "Plasterboard").and_then(|q| q["areaM2"].as_f64()).unwrap();
    let boxed = boards(&mut s);
    s.execute("ceilinghatch", &json!({"at": [1000, 1000]})).unwrap();
    assert!(s.execute("ceilinghatch", &json!({"at": [9000, 9000]})).is_err(), "no ceiling there");
    assert_eq!(ceiling(&s, &c).works().hatches.len(), 1);
    s.execute("ceilingcasing", &json!({"handle": c["handle"], "clear": true})).unwrap();
    assert!(boards(&mut s) < boxed);
}

#[test]
fn a_sloping_ceiling_hangs_from_the_rafters_above_it() {
    let mut s = session();
    s.execute("roofframeadd", &json!({"points": [[0, 0], [8000, 0], [0, 8000]], "model": "traditional", "elevation": 2.7, "pitch": 40})).unwrap();
    let c = s
        .execute(
            "ceilingadd",
            &json!({"points": rect(500.0, 500.0, 5000.0, 2500.0), "ceilingKind": "furring", "elevation": 2.4, "ceilingSlope": 40, "slopeToward": 90}),
        )
        .unwrap();
    let p = ceiling(&s, &c);
    assert_eq!(p.build.as_ref().unwrap().above.support, CeilingSupport::Rafters);
    let w = p.works();
    assert!(!w.hangers.is_empty());
    let (low, high) = w.members.iter().fold((f64::MAX, f64::MIN), |a, m| (a.0.min(m.0.z), a.1.max(m.0.z)));
    assert!(high > low + 1000.0, "it climbs with the roof");
    let area = counted(&mut s, "Ceiling").iter().find(|q| q["item"] == "Insulation").and_then(|q| q["areaM2"].as_f64()).unwrap();
    assert!(area > p.tiles().area_m2 * 1.2, "measured along the slope");
}

#[test]
fn a_grid_of_tiles_stays_one_and_a_ceiling_typed_by_hand_keeps_its_kind() {
    let mut s = session();
    let g = s.execute("ceilingadd", &json!({"points": rect(0.0, 0.0, 3000.0, 2400.0)})).unwrap();
    assert!(ceiling(&s, &g).build.is_none() && ceiling(&s, &g).tiled());
    s.execute("designedit", &json!({"handle": g["handle"], "ceilingKind": "panelling"})).unwrap();
    assert!(!ceiling(&s, &g).tiled());
    s.execute("designedit", &json!({"handle": g["handle"], "ceilingKind": "tiles"})).unwrap();
    assert_eq!(ceiling(&s, &g).tiles().whole, 20);
    for t in ["ceilingadd", "k", "furring", "0,10000", "3000,10000", "3000,12000", ""] {
        s.cmdline(t).unwrap();
    }
    let furring = |s: &Session| {
        s.doc()
            .unwrap()
            .model
            .iter()
            .filter_map(|e| ceiling_of(e))
            .filter(|c| c.build.as_ref().is_some_and(|b| b.kind == CeilingKind::Furring))
            .count()
    };
    assert_eq!(furring(&s), 1);
    // The next one is made the same way.
    for t in ["ceilingadd", "0,20000", "3000,20000", "3000,22000", ""] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(furring(&s), 2);
    assert!(
        s.execute("ceilingadd", &json!({"points": rect(0.0, 0.0, 3000.0, 2400.0), "ceilingKind": "furring", "insulationThickness": 9000})).is_err()
    );
}

#[test]
fn an_insulated_ceiling_under_a_roof_is_what_the_room_loses_through() {
    let mut s = session();
    under_trusses(&mut s);
    s.execute("spaceadd", &json!({"points": rect(200.0, 200.0, 5000.0, 4000.0)})).unwrap();
    let roof_w = |s: &mut Session| {
        let r = s
            .execute("heatload", &json!({"roof": "attic", "period": "from1948"}))
            .unwrap_or_else(|_| s.execute("heatload", &json!({"roof": "attic"})).unwrap());
        r["rooms"][0]["roofW"].as_f64().unwrap()
    };
    let bare = roof_w(&mut s);
    let c = s
        .execute(
            "ceilingadd",
            &json!({"points": rect(200.0, 200.0, 5000.0, 4000.0), "ceilingKind": "furring", "insulation": "glassWool", "insulationThickness": 300}),
        )
        .unwrap();
    let thick = roof_w(&mut s);
    s.execute("designedit", &json!({"handle": c["handle"], "insulationThickness": 100})).unwrap();
    let thin = roof_w(&mut s);
    assert!(thick < thin && thin > 0.0, "{bare} {thin} {thick}");
}

#[test]
fn a_cold_room_ceiling_is_a_roof_slab_and_is_counted_whatever_its_kind() {
    let mut s = session();
    let slab = |s: &mut Session, more: Value| {
        let mut p = json!({"points": rect(0.0, 0.0, 4000.0, 3000.0), "style": "Cold room ceiling panel"});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let r = s.execute("slabadd", &p).unwrap();
        slab_of(s.doc().unwrap().entity(at(&r)).unwrap()).unwrap().kind
    };
    assert_eq!(slab(&mut s, json!({})), cadcraft_doc::SlabKind::Roof);
    let count = |s: &mut Session| {
        let t = s.execute("structtakeoff", &json!({})).unwrap();
        t["panelParts"].as_array().into_iter().flatten().find(|q| q["part"] == "Ceiling panel").map_or(0, |q| q["count"].as_u64().unwrap())
    };
    let one = count(&mut s);
    assert!(one > 0);
    assert_eq!(slab(&mut s, json!({"kind": "floor"})), cadcraft_doc::SlabKind::Floor);
    assert_eq!(count(&mut s), 2 * one);
}

#[test]
fn the_takeoff_counts_blown_wool_by_weight_and_the_profiles_of_a_grid() {
    let mut s = session();
    let room = rect(0.0, 0.0, 6000.0, 4000.0);
    let c = s
        .execute("ceilingadd", &json!({"points": room, "ceilingKind": "furring", "insulation": "blownGlassWool", "insulationThickness": 300}))
        .unwrap();
    let find = |s: &mut Session, item: &str| {
        let t = s.execute("structtakeoff", &json!({})).unwrap();
        t["metalwork"].as_array().into_iter().flatten().find(|q| q["item"] == item).cloned().unwrap_or(Value::Null)
    };
    let glass = find(&mut s, "Insulation")["massKg"].as_f64().unwrap();
    let bags = find(&mut s, "Bag of insulation")["count"].as_u64().unwrap();
    assert!(glass > 0.0 && bags > 0 && !find(&mut s, "Joint filler").is_null());
    s.execute("designedit", &json!({"handle": c["handle"], "insulation": "blownRockWool"})).unwrap();
    assert!(find(&mut s, "Insulation")["massKg"].as_f64().unwrap() > glass, "rock wool is heavier");
    // Under a grid of tiles, larger ones take fewer profiles.
    s.execute("designedit", &json!({"handle": c["handle"], "ceilingKind": "tiles", "insulation": "none"})).unwrap();
    let profiles = |s: &mut Session| {
        ["Main runner", "Cross tee"].iter().filter_map(|i| find(s, i)["lengthM"].as_f64()).inspect(|l| assert!(*l > 0.0)).sum::<f64>()
    };
    let small = profiles(&mut s);
    s.execute("designedit", &json!({"handle": c["handle"], "tile": "1200x600"})).unwrap();
    let large = profiles(&mut s);
    assert!(large > 0.0 && large < small);
    assert!(find(&mut s, "Hanger")["count"].as_u64().unwrap() > 0 && find(&mut s, "Insulation").is_null());
}
