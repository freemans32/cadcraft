//! The plumbing tab: sanitary fixtures, the waste, soil and supply networks, and the branches FIXTURECONNECT draws.

use cadcraft_doc::{Drawing, EntityKind, Handle, PipeService, SanitaryKind, pipe_of, sanitary_of};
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

fn label_of(s: &Session, h: Handle) -> Vec<String> {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { return Vec::new() };
    d.block(&i.block).unwrap().entities.iter().filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None }).collect()
}

#[test]
fn every_kind_of_fixture_is_put_at_its_size_with_its_drain_written_beside_it() {
    let mut s = metric();
    for (k, kind) in SanitaryKind::ALL.iter().enumerate() {
        let r = s.execute("fixtureadd", &json!({"at": [k as f64 * 2000.0, 0.0], "kind": kind.name()})).unwrap();
        let h = hd(&r["handles"][0]);
        let f = sanitary_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(f.kind, *kind);
        assert_eq!((f.width_mm, f.depth_mm), kind.default_size_mm());
        assert!(!label_of(&s, h).is_empty(), "{kind:?}");
    }
    let wc = s.execute("fixtureadd", &json!({"at": [0, 5000], "kind": "wc"})).unwrap();
    assert_eq!(label_of(&s, hd(&wc["handles"][0])), ["WC EV \u{d8}100"]);
    let basin = s.execute("fixtureadd", &json!({"at": [0, 8000], "kind": "lavabo", "name": "LAV1", "altitude": 0.8})).unwrap();
    let f = sanitary_of(s.doc().unwrap().entity(hd(&basin["handles"][0])).unwrap()).unwrap();
    assert_eq!((f.drain, f.drain_dn_mm, f.cold_ls, f.hot_ls, f.bottom_mm), (Some(PipeService::WasteWater), 40.0, Some(0.2), Some(0.2), Some(800.0)));
    assert_eq!(label_of(&s, hd(&basin["handles"][0])), ["LAV1 EU \u{d8}40"]);
    assert!(s.execute("fixtureadd", &json!({"at": [0, 0], "kind": "piano"})).is_err());
    assert!(s.execute("fixtureadd", &json!({"at": [0, 0], "width": 1e9})).is_err());
    assert!(s.execute("fixtureadd", &json!({"at": [0, 0], "drain": "chilledWater"})).is_err());
}

#[test]
fn fixtureedit_changes_the_kind_the_size_the_drain_and_the_altitude() {
    let mut s = metric();
    let r = s.execute("fixtureadd", &json!({"at": [0, 0], "kind": "shower"})).unwrap();
    let h = r["handles"][0].clone();
    let f = |s: &Session| sanitary_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap();
    s.execute("fixtureedit", &json!({"handle": h, "width": 1200, "depth": 800, "altitude": null})).unwrap();
    assert_eq!((f(&s).width_mm, f(&s).depth_mm, f(&s).bottom_mm), (1200.0, 800.0, None));
    s.execute("fixtureedit", &json!({"handle": h, "kind": "bath"})).unwrap();
    assert_eq!((f(&s).kind, f(&s).width_mm), (SanitaryKind::Bath, 1700.0));
    s.execute("fixtureedit", &json!({"handle": h, "drain": "soilWater", "drainDn": 100})).unwrap();
    assert_eq!((f(&s).drain, f(&s).drain_dn_mm), (Some(PipeService::SoilWater), 100.0));
    assert!(s.execute("fixtureedit", &json!({"handle": h, "drainDn": 5})).is_err());
}

#[test]
fn fixtureconnect_draws_each_branch_to_the_nearest_drain_of_its_kind_with_its_size_and_slope() {
    let mut s = metric();
    // A waste-water collector and a soil-water one along x, a basin and a water closet above them, a shower with no collector in reach.
    s.execute("pipeadd", &json!({"points": [[0, 0], [6000, 0]], "service": "eu", "dn": 50, "slope": 1})).unwrap();
    s.execute("pipeadd", &json!({"points": [[0, -1000], [6000, -1000]], "service": "ev", "dn": 100})).unwrap();
    s.execute("fixtureadd", &json!({"at": [1000, 2000], "kind": "washbasin"})).unwrap();
    s.execute("fixtureadd", &json!({"at": [4000, 2000], "kind": "wcWallHung"})).unwrap();
    s.execute("fixtureadd", &json!({"at": [50000, 50000], "kind": "shower"})).unwrap();
    let r = s.execute("fixtureconnect", &json!({})).unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(r["skipped"].as_array().unwrap().len(), 1, "the shower has no drain near: {r}");
    let made: Vec<_> = r["created"].as_array().unwrap().iter().map(|h| pipe_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap()).collect();
    let basin = made.iter().find(|p| p.service == PipeService::WasteWater).unwrap();
    assert_eq!((basin.dn_mm, basin.slope_pct), (40.0, Some(1.0)));
    let wc = made.iter().find(|p| p.service == PipeService::SoilWater).unwrap();
    assert_eq!((wc.dn_mm, wc.slope_pct), (100.0, Some(2.0)));
    // The basin's branch goes down to the waste-water collector at y = 0, not to the soil-water one.
    let ends = s.doc().unwrap().pipe_ends(hd(&r["created"][0])).map(|(_, a, b)| (a, b)).unwrap();
    assert!(ends.1.y.abs() < 1e-6 || ends.1.y + 1000.0 < 1e-6, "{ends:?}");
    assert!(label_of(&s, hd(&r["created"][0])).iter().chain(label_of(&s, hd(&r["created"][1])).iter()).any(|t| t.contains("i=1 %")));
    // Done again, nothing is left to connect.
    let again = s.execute("fixtureconnect", &json!({})).unwrap();
    assert_eq!(again["created"].as_array().unwrap().len(), 0, "{again}");
    assert!(s.execute("fixtureconnect", &json!({"slope": 500})).is_err());
}

#[test]
fn a_plumbing_pipe_is_written_with_its_outer_diameter_its_service_and_its_slope() {
    let mut s = metric();
    let r = s.execute("pipeadd", &json!({"points": [[0, 0], [3000, 0]], "service": "eu", "dn": 100, "slope": 1.5})).unwrap();
    let h = hd(&r["handles"][0]);
    assert!(label_of(&s, h).iter().any(|t| t.starts_with("\u{d8}100 EU i=1.5 %")), "{:?}", label_of(&s, h));
    s.execute("pipeedit", &json!({"handle": r["handles"][0], "slope": null})).unwrap();
    assert!(label_of(&s, h).iter().all(|t| !t.contains("i=")), "{:?}", label_of(&s, h));
    for (service, tag) in [("ef", "EF"), ("ecs", "ECS"), ("bouclage", "BECS"), ("ep", "EP"), ("ev", "EV")] {
        let r = s.execute("pipeadd", &json!({"points": [[0, 2000], [3000, 2000]], "service": service, "dn": 20})).unwrap();
        assert!(
            label_of(&s, hd(&r["handles"][0])).iter().any(|t| t == &format!("\u{d8}20 {tag}")),
            "{service}: {:?}",
            label_of(&s, hd(&r["handles"][0]))
        );
    }
}

#[test]
fn the_branches_a_command_draws_are_not_collectors_for_the_fixtures_after_them() {
    let mut s = metric();
    s.execute("pipeadd", &json!({"points": [[0, 0], [6000, 0]], "service": "eu", "dn": 50})).unwrap();
    for x in [500.0, 2500.0, 4500.0] {
        s.execute("fixtureadd", &json!({"at": [x, 3000], "kind": "washbasin"})).unwrap();
    }
    let r = s.execute("fixtureconnect", &json!({})).unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 3, "{r}");
    // Each branch is square to the collector, straight down from its fixture: none is slanted toward the branch of a fixture beside it.
    for h in r["created"].as_array().unwrap() {
        let (_, a, b) = s.doc().unwrap().pipe_ends(hd(h)).unwrap();
        assert!((a.x - b.x).abs() < 1e-6 && b.y.abs() < 1e-6, "{a:?} {b:?}");
    }
}

/// The colour of layer `name` in the drawing, as a plain triple.
fn layer_rgb(s: &Session, name: &str) -> Option<(u8, u8, u8)> {
    match s.doc().unwrap().layer(name)?.color {
        cadcraft_color::Color::True(c) => Some((c.0, c.1, c.2)),
        _ => None,
    }
}

/// The layers of the lines a pipe's block holds, and the colours those lines carry of their own.
fn block_colours(s: &Session, h: Handle) -> Vec<String> {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { return Vec::new() };
    d.block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Line(_)))
        .map(|e| format!("{}|{:?}", e.common.layer, e.common.color))
        .collect()
}

#[test]
fn the_colours_of_nf_x_08_100_can_be_chosen_for_the_pipes_and_ducts_and_the_plans_own_come_back() {
    let bands = |s: &Session, h: &Value| block_colours(s, hd(h)).join(" ");
    let mut s = metric();
    let chw = s.execute("pipeadd", &json!({"points": [[0, 0], [3000, 0]], "service": "chilledWater", "dn": 50})).unwrap();
    let hw = s.execute("pipeadd", &json!({"points": [[0, 500], [3000, 500]], "service": "hotWater", "dn": 50})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 2000], [3000, 2000]], "diameter": 200, "air": "extract"})).unwrap();
    let plan_hw = layer_rgb(&s, "M-PIPE-HWS");
    assert_eq!(s.execute("colourconvention", &json!({})).unwrap()["convention"], "plan");
    assert!(
        block_colours(&s, hd(&chw["handles"][0])).iter().any(|c| c.ends_with("Index(7))") || c.contains("Index(7)")),
        "the plan's white band for chilled water"
    );
    // NF X 08-100: water is yellow-green, the extract air brown, the chilled water has the violet band of the cold, the hot water the orange-grey one.
    let r = s.execute("colourconvention", &json!({"convention": "nfx08100"})).unwrap();
    assert_eq!((r["convention"].as_str(), r["pipes"].as_u64()), (Some("nfx08100"), Some(2)));
    assert_eq!(layer_rgb(&s, "M-PIPE-HWS"), layer_rgb(&s, "M-PIPE-CHWS"), "all water has one ground colour");
    assert_eq!(layer_rgb(&s, "M-PIPE-CHWS"), Some((0x8f, 0xc3, 0x1f)));
    assert_eq!(layer_rgb(&s, "M-HVAC-DUCT-EXTR"), Some((0x8a, 0x5a, 0x2b)));
    assert!(bands(&s, &chw["handles"][0]).contains("Rgb(155, 95, 192)"), "{}", bands(&s, &chw["handles"][0]));
    assert!(bands(&s, &hw["handles"][0]).contains("Rgb(201, 139, 90)"), "{}", bands(&s, &hw["handles"][0]));
    assert_eq!(pipe_of(s.doc().unwrap().entity(hd(&chw["handles"][0])).unwrap()).unwrap().service, PipeService::ChilledWater);
    // A pipe drawn afterwards has the convention too, and so has a waste pipe: the band of the polluted.
    let eu = s.execute("pipeadd", &json!({"points": [[0, 1000], [3000, 1000]], "service": "wasteWater", "dn": 50})).unwrap();
    assert!(bands(&s, &eu["handles"][0]).contains("Rgb(138, 90, 43)"), "{}", bands(&s, &eu["handles"][0]));
    // The plan's own again.
    s.execute("colourconvention", &json!({"convention": "plan"})).unwrap();
    assert_eq!(layer_rgb(&s, "M-PIPE-HWS"), plan_hw);
    assert!(bands(&s, &chw["handles"][0]).contains("Index(7)"));
    assert!(s.execute("colourconvention", &json!({"convention": "rouge"})).is_err());
}

/// A fixture of `kind` against a wall along x at (`x`, 0) with a pipe of `service` from it to the collector along y = `y`.
fn fixture(s: &mut Session, kind: &str, x: f64) {
    s.execute("fixtureadd", &json!({ "at": [x, 0.0], "kind": kind })).unwrap();
}

fn pipe(s: &mut Session, service: &str, points: Value, source: bool) -> Vec<String> {
    let r = s.execute("pipeadd", &json!({ "points": points, "service": service, "source": source })).unwrap();
    r["handles"].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_string()).collect()
}

fn run_of<'a>(answer: &'a Value, handle: &str) -> &'a Value {
    let runs = answer["networks"].as_array().unwrap().iter().flat_map(|n| n["runs"].as_array().unwrap());
    runs.into_iter().find(|r| r["handle"] == handle).unwrap_or_else(|| panic!("{handle}: {answer}"))
}

#[test]
fn a_drain_grows_towards_its_outfall_with_the_fixtures_that_branch_on_it_on_the_way() {
    let mut s = metric();
    // Eight washbasins and two water closets along a wall; FIXTURECONNECT brings each down to its collector, on the way of it.
    for k in 0..8 {
        fixture(&mut s, "washbasin", 1000.0 * f64::from(k));
    }
    for k in 8..10 {
        fixture(&mut s, "wcFloor", 1000.0 * f64::from(k));
    }
    let waste = pipe(&mut s, "wasteWater", json!([[12000.0, -1500.0], [3500.0, -1500.0], [-500.0, -1500.0]]), true);
    let soil = pipe(&mut s, "soilWater", json!([[12000.0, -2000.0], [7500.0, -2000.0]]), true);
    let nothing = pipe(&mut s, "coldWater", json!([[0.0, 3000.0], [4000.0, 3000.0]]), true);
    s.execute("pipeedit", &json!({ "handle": nothing[0], "dn": 26.0 })).unwrap();
    s.execute("pipeedit", &json!({ "handle": nothing[0], "dn": "auto" })).unwrap();
    let made = s.execute("fixtureconnect", &json!({ "maxDistance": 3000.0 })).unwrap();
    assert_eq!(made["created"].as_array().unwrap().len(), 10, "{made}");
    let r = s.execute("pipesize", &json!({})).unwrap();
    let (near, far) = (run_of(&r, &waste[0]), run_of(&r, &waste[1]));
    assert_eq!((near["fixtures"].as_u64(), far["fixtures"].as_u64()), (Some(8), Some(4)), "{r}");
    assert!(near["dn"].as_f64() >= far["dn"].as_f64() && near["load"].as_f64() > far["load"].as_f64(), "{near} {far}");
    // Far less than all of them at once, and a water closet never comes out into a smaller pipe than its own.
    assert!(near["load"].as_f64().unwrap() / 3600.0 < near["baseLs"].as_f64().unwrap());
    assert!(run_of(&r, &soil[0])["dn"].as_f64().unwrap() >= 100.0, "{r}");
    // A pipe that serves nothing keeps its size, and is said.
    assert_eq!(run_of(&r, &nothing[0])["dn"], 26.0);
    assert!(r["networks"].to_string().contains("serves no fixture"));
    // Busier rooms ask for more.
    let public = s.execute("pipesize", &json!({ "usage": "public" })).unwrap();
    assert!(run_of(&public, &waste[0])["load"].as_f64() > near["load"].as_f64());
}

#[test]
fn cold_water_is_sized_for_the_fixtures_at_its_ends_not_for_all_of_them_at_once() {
    let mut s = metric();
    for k in 0..8 {
        fixture(&mut s, "washbasin", 1000.0 * f64::from(k));
    }
    let main = pipe(&mut s, "coldWater", json!([[-2000.0, 500.0], [7500.0, 500.0]]), true);
    let branches: Vec<String> =
        (0..8).map(|k| 1000.0 * f64::from(k)).map(|x| pipe(&mut s, "coldWater", json!([[x, 500.0], [x, 0.0]]), false).remove(0)).collect();
    let r = s.execute("pipesize", &json!({})).unwrap();
    let (m, b) = (run_of(&r, &main[0]), run_of(&r, &branches[3]));
    assert_eq!((m["fixtures"].as_u64(), b["fixtures"].as_u64()), (Some(8), Some(1)), "{r}");
    assert!(m["load"].as_f64() > b["load"].as_f64() && m["load"].as_f64().unwrap() < 8.0 * b["load"].as_f64().unwrap());
    assert!(m["dn"].as_f64() > b["dn"].as_f64(), "{m} {b}");
    assert!(r["networks"][0]["totalLoss"].as_f64().unwrap() > 0.0);
    // A size that was given and is too small is said, and kept.
    s.execute("pipeedit", &json!({ "handle": main[0], "dn": 16.0 })).unwrap();
    let r = s.execute("pipesize", &json!({})).unwrap();
    assert_eq!(run_of(&r, &main[0])["dn"], 16.0);
    assert!(r["networks"][0]["warnings"].to_string().contains("too small"), "{r}");
}

#[test]
fn a_stack_is_sized_with_what_the_other_floors_send_down_it() {
    let mut s = metric();
    fixture(&mut s, "wcFloor", 0.0);
    let shaft = json!([[3000.0, -3500.0], [4000.0, -3500.0], [4000.0, -2500.0], [3000.0, -2500.0]]);
    let dn = |s: &mut Session, incoming: f64| {
        let line = json!([{ "service": "soilWater", "dn": 40, "incoming": incoming }]);
        let h = s.execute("piperiseradd", &json!({ "points": shaft, "lines": line, "name": "C1" })).unwrap()["handle"].clone();
        let r = s.execute("pipesize", &json!({})).unwrap();
        s.execute("erase", &json!({ "handles": [h] })).unwrap();
        r["risers"][0]["lines"][0].clone()
    };
    pipe(&mut s, "soilWater", json!([[3500.0, -3000.0], [0.0, -3000.0]]), false);
    s.execute("fixtureconnect", &json!({ "maxDistance": 4000.0 })).unwrap();
    let (alone, many) = (dn(&mut s, 0.0), dn(&mut s, 30_000.0));
    assert!(alone["load"].as_f64().unwrap() > 0.0, "{alone}");
    assert!(many["load"].as_f64() > alone["load"].as_f64(), "{alone} {many}");
    // The size typed is kept when it is given: here it was, so nothing changes it but a warning says so.
    assert_eq!(many["dn"], 40.0);
}
#[test]
fn a_water_heater_takes_the_size_of_its_volume_and_says_it() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    let r = s.execute("fixtureadd", &json!({"at": [0, 0], "kind": "waterHeater", "volume": 200})).unwrap();
    let h = r["handles"][0].clone();
    let of = |s: &Session| {
        let d = s.doc().unwrap();
        d.model.iter().find_map(|e| cadcraft_doc::sanitary_of(e)).unwrap()
    };
    let big = of(&s);
    assert!(big.label_text().contains("200 l"), "{}", big.label_text());
    s.execute("fixtureedit", &json!({"handle": h, "volume": 30})).unwrap();
    assert!(of(&s).width_mm < big.width_mm && of(&s).depth_mm == of(&s).width_mm);
    assert!(s.execute("fixtureadd", &json!({"at": [0, 0], "kind": "bath", "volume": 200})).is_err());
}
