//! AHUADD places an air handling unit; DUCTADD draws round duct runs, one per segment, and cuts a
//! run another starts on; DUCTEDIT changes them; DUCTSIZE sizes each network from its terminals.

use cadcraft_doc::{AccessoryKind, Drawing, DuctKind, EntityKind, Handle, accessory_of, ahu_of, duct_of};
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

fn ducts(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| duct_of(e).is_some()).count()
}

/// A unit, a trunk to a tee with a branch up and one straight on, a terminal at each end.
fn network(s: &mut Session) -> (Value, Value) {
    let unit = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let trunk = s.execute("ductadd", &json!({"points": [[750, 0], [6000, 0], [9000, 0]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[6000, 0], [6000, 3000]]})).unwrap();
    s.execute("airterminaladd", &json!({"at": [9000, 0], "flow": 300})).unwrap();
    s.execute("airterminaladd", &json!({"at": [6000, 3000], "flow": 200})).unwrap();
    (unit, trunk)
}

#[test]
fn ahuadd_places_a_numbered_unit() {
    let mut s = metric();
    let a = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let b = s.execute("ahuadd", &json!({"at": [5000, 0], "name": "CTA bureaux", "width": 2000, "depth": 900, "rotation": 90})).unwrap();
    assert_eq!(a["name"], "CTA1");
    assert_eq!(b["name"], "CTA bureaux");
    let u = ahu_of(s.doc().unwrap().entity(hd(&b["handle"])).unwrap()).unwrap();
    assert_eq!((u.width_mm, u.depth_mm), (2000.0, 900.0));
    for bad in [json!({}), json!({"at": [0, 0], "width": -1}), json!({"at": [0, 0], "name": " "})] {
        assert!(s.execute("ahuadd", &bad).is_err(), "{bad}");
    }
}

#[test]
fn ductadd_draws_one_duct_per_segment_and_a_run_started_on_another_cuts_it() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "diameter": 315})).unwrap();
    assert_eq!(r["handles"].as_array().unwrap().len(), 2);
    assert_eq!(ducts(&s), 2);
    let first = duct_of(s.doc().unwrap().entity(hd(&r["handles"][0])).unwrap()).unwrap();
    assert!(first.imposed && first.diameter_mm == 315.0 && (first.length - 4000.0).abs() < 1e-9);
    // A branch started in the middle of the first run cuts it in two.
    s.execute("ductadd", &json!({"points": [[1000, 0], [1000, -2000]]})).unwrap();
    assert_eq!(ducts(&s), 4);
    let first = duct_of(s.doc().unwrap().entity(hd(&r["handles"][0])).unwrap()).unwrap();
    assert!((first.length - 1000.0).abs() < 1e-6, "{}", first.length);
    for bad in [
        json!({}),
        json!({"points": [[0, 0]]}),
        json!({"points": [[0, 0], [0, 0]]}),
        json!({"points": [[0, 0], [1, 1]], "diameter": 1}),
        json!({"points": [[0, 0], [1, 1]], "kind": "huge"}),
    ] {
        assert!(s.execute("ductadd", &bad).is_err(), "{bad}");
    }
}

#[test]
fn ductadd_at_the_command_line_draws_runs_and_undoes_the_last() {
    let mut s = metric();
    for t in ["ductadd", "d", "250", "0,0", "3000,0", "3000,2000", "u", "6000,0", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    // 0,0 → 3000,0 → 3000,2000 is undone, so the next click draws from 3000,0 to 6000,0.
    assert_eq!(ducts(&s), 2);
    let d = s.doc().unwrap();
    let ends: Vec<_> = d.model.iter().filter_map(|e| d.duct_ends(e.handle)).map(|(p, a, b)| (p.diameter_mm, a.x, b.x)).collect();
    assert_eq!(ends, [(250.0, 0.0, 3000.0), (250.0, 3000.0, 6000.0)]);
}

#[test]
fn ductedit_changes_the_diameter_kind_and_gives_the_choice_back_to_sizing() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [2000, 0]]})).unwrap();
    let h = r["handles"][0].clone();
    assert_eq!(s.execute("ductedit", &json!({"handle": h, "diameter": 400, "kind": "main"})).unwrap()["changed"], 1);
    let p = duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap();
    assert!(p.imposed && p.diameter_mm == 400.0 && p.kind == DuctKind::Main);
    s.execute("ductedit", &json!({"handle": h, "diameter": "auto"})).unwrap();
    assert!(!duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().imposed);
    for bad in [json!({"handle": h, "diameter": 3}), json!({"handle": h, "diameter": "wide"}), json!({"handle": h, "kind": "x"}), json!({})] {
        assert!(s.execute("ductedit", &bad).is_err(), "{bad}");
    }
    // Something that is not a duct is refused, and nothing changes.
    let unit = s.execute("ahuadd", &json!({"at": [0, 5000]})).unwrap();
    assert!(s.execute("ductedit", &json!({"handles": [h, unit["handle"]], "diameter": 500})).is_err());
    assert_eq!(duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().diameter_mm, 400.0);
}

#[test]
fn ductsize_sizes_the_network_and_writes_it_back() {
    let mut s = metric();
    let (unit, trunk) = network(&mut s);
    let r = s.execute("ductsize", &json!({})).unwrap();
    let net = &r["networks"][0];
    assert_eq!(net["ahu"], unit["handle"]);
    assert_eq!(net["totalFlow"], 500.0);
    assert!(net["requiredPressure"].as_f64().unwrap() > 0.0);
    assert_eq!(net["segments"].as_array().unwrap().len(), 3);
    assert!(net["warnings"].as_array().unwrap().is_empty(), "{net}");
    let d = s.doc().unwrap();
    let t = duct_of(d.entity(hd(&trunk["handles"][0])).unwrap()).unwrap();
    assert_eq!(t.flow_m3h, Some(500.0));
    assert_eq!(t.diameter_mm, net["segments"][0]["diameter"].as_f64().unwrap());
    assert!(ahu_of(d.entity(hd(&unit["handle"])).unwrap()).unwrap().flow_m3h == Some(500.0));
    // Tighter limits give larger ducts.
    let before = t.diameter_mm;
    s.execute("ductsize", &json!({"maxVelocityMain": 2.0})).unwrap();
    let t = duct_of(s.doc().unwrap().entity(hd(&trunk["handles"][0])).unwrap()).unwrap();
    assert!(t.diameter_mm > before);
    // Undo puts the sizes back.
    s.cmdline("u").unwrap();
    let t = duct_of(s.doc().unwrap().entity(hd(&trunk["handles"][0])).unwrap()).unwrap();
    assert_eq!(t.diameter_mm, before);
}

#[test]
fn ductsize_says_what_it_cannot_size() {
    let mut s = metric();
    assert!(s.execute("ductsize", &json!({})).is_err(), "no unit");
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(r["networks"][0]["warnings"][0].as_str().unwrap().contains("no duct"));
    assert!(s.execute("ductsize", &json!({"ahu": "ZZZ"})).is_err());
    assert!(s.execute("ductsize", &json!({"maxGradient": -1})).is_err());
}

/// The sports hall: a unit turned a quarter turn, a duct up from it drawn first, then a run
/// along the terminals that crosses the duct's end.
#[test]
fn ductsize_cuts_a_run_the_stub_ends_on_and_compares_the_terminals_with_the_space() {
    let mut s = metric();
    s.execute("spaceadd", &json!({"points": [[-4000, 0], [4000, 0], [4000, 6000], [-4000, 6000]], "name": "Salle", "flow": 1200})).unwrap();
    let unit = s.execute("ahuadd", &json!({"at": [0, 1000], "rotation": 90})).unwrap();
    // Up from the unit's face to the middle of the run laid afterwards, its end a radius off the axis.
    s.execute("ductadd", &json!({"points": [[0, 1800], [100, 4000]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[-3000, 4000], [-1000, 4000], [1000, 4000], [3000, 4000]]})).unwrap();
    for x in [-3000, -1000, 1000, 3000] {
        s.execute("airterminaladd", &json!({"at": [x, 4000], "flow": 300})).unwrap();
    }
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(r["cuts"], 1, "{r}");
    let net = &r["networks"][0];
    assert_eq!(net["ahu"], unit["handle"]);
    assert_eq!(net["totalFlow"], 1200.0, "{net}");
    assert_eq!(net["segments"].as_array().unwrap().len(), 5, "the stub and the run's four pieces");
    assert!(net["warnings"].as_array().unwrap().is_empty(), "{net}");
    assert!(r["spaces"].as_array().unwrap().is_empty(), "1200 m³/h supplied, 1200 needed");
    // Twice the terminals: the space is said to get more than it needs.
    for x in [-3000, 3000] {
        s.execute("airterminaladd", &json!({"at": [x, 500], "flow": 300})).unwrap();
    }
    let r = s.execute("ductsize", &json!({"balanceTerminals": false})).unwrap();
    assert_eq!(r["spaces"][0]["supplied"], 1800.0);
    assert_eq!(r["spaces"][0]["needed"], 1200.0);
    assert!(r["networks"][0]["warnings"][0].as_str().unwrap().contains("reached by no duct"));
}

/// The sports hall again, with a double-flux unit: four supply diffusers and four extract valves,
/// each side carrying the 1200 m³/h the hall needs.
#[test]
fn a_double_flux_unit_carries_the_flow_of_the_space_in_both_directions() {
    let mut s = metric();
    s.execute("spaceadd", &json!({"points": [[-4000, -4000], [4000, -4000], [4000, 4000], [-4000, 4000]], "name": "Salle", "flow": 1200})).unwrap();
    let unit = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    // From each face, up (or down) to the middle, then an arm to each side with its terminals on it.
    for (air, y) in [("supply", 1), ("extract", -1)] {
        s.execute("ductadd", &json!({"points": [[0, 400 * y], [0, 2500 * y]], "air": air})).unwrap();
        for end in [-3000, 3000] {
            s.execute("ductadd", &json!({"points": [[0, 2500 * y], [end, 2500 * y]], "air": air})).unwrap();
        }
    }
    for x in [-3000, -1000, 1000, 3000] {
        s.execute("airterminaladd", &json!({"at": [x, 2500], "flow": 300})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, -2500], "flow": 300, "air": "extract", "type": "squareCeiling"})).unwrap();
    }
    let r = s.execute("ductsize", &json!({})).unwrap();
    let nets = r["networks"].as_array().unwrap();
    assert_eq!(nets.iter().map(|n| n["air"].as_str().unwrap()).collect::<Vec<_>>(), ["supply", "extract"], "{r}");
    assert!(nets.iter().all(|n| n["totalFlow"] == 1200.0 && n["warnings"].as_array().unwrap().is_empty()), "{r}");
    assert!(r["spaces"].as_array().unwrap().is_empty(), "{r}");
    let u = cadcraft_doc::ahu_of(s.doc().unwrap().entity(hd(&unit["handle"])).unwrap()).unwrap();
    assert_eq!((u.flow_m3h, u.extract_flow_m3h), (Some(1200.0), Some(1200.0)));
}

fn accessories(s: &Session) -> Vec<(Handle, cadcraft_doc::AccessoryParams)> {
    s.doc().unwrap().model.iter().filter_map(|e| accessory_of(e).map(|a| (e.handle, a))).collect()
}

#[test]
fn ductaccessoryadd_sits_on_the_duct_with_its_diameter_and_direction() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [0, 4000]], "diameter": 315})).unwrap();
    let r = s.execute("ductaccessoryadd", &json!({"at": [60, 2000], "type": "fireDamper"})).unwrap();
    let a = &accessories(&s)[0].1;
    assert_eq!((a.kind, a.diameter_mm, a.length_mm), (AccessoryKind::FireDamper, 315.0, 300.0));
    let (x, y, rot) = match &s.doc().unwrap().entity(hd(&r["handle"])).unwrap().kind {
        cadcraft_doc::EntityKind::Insert(i) => (i.insert.x, i.insert.y, i.rotation),
        _ => panic!("not a block reference"),
    };
    assert!((x.abs() < 1e-9) && (y - 2000.0).abs() < 1e-9, "on the axis, not where it was clicked");
    assert!((rot - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "along the duct");
    for bad in [
        json!({"at": [3000, 2000]}),
        json!({"at": [0, 5000]}),
        json!({"at": [0, 100], "type": "valve"}),
        json!({"at": [0, 100], "length": -1}),
        json!({"at": [0, 100], "zeta": "a"}),
        json!({}),
    ] {
        assert!(s.execute("ductaccessoryadd", &bad).is_err(), "{bad}");
    }
    assert_eq!(accessories(&s).len(), 1);
}

#[test]
fn ductaccessoryadd_at_the_command_line_places_several_and_remembers_the_type() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]]})).unwrap();
    for t in ["ductaccessoryadd", "s", "1500,0", "f", "4000,0", "3000,500", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    let kinds: Vec<_> = accessories(&s).iter().map(|(_, a)| a.kind).collect();
    assert_eq!(kinds, [AccessoryKind::Silencer, AccessoryKind::FireDamper], "the click off the duct placed nothing");
    // The next use starts with the last type.
    s.cmdline("ductaccessoryadd").unwrap();
    s.cmdline("2500,0").unwrap();
    s.cmdline("").unwrap();
    assert_eq!(accessories(&s)[2].1.kind, AccessoryKind::FireDamper);
}

#[test]
fn ductaccessoryedit_changes_the_loss_and_clears_it_back_to_the_default() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
    let r = s.execute("ductaccessoryadd", &json!({"at": [2000, 0]})).unwrap();
    let h = r["handle"].clone();
    s.execute("ductaccessoryedit", &json!({"handle": h, "zeta": 1.2, "length": 400})).unwrap();
    let a = &accessories(&s)[0].1;
    assert_eq!((a.zeta, a.length_mm), (Some(1.2), 400.0));
    s.execute("ductaccessoryedit", &json!({"handle": h, "type": "silencer", "pressureDrop": 45})).unwrap();
    assert_eq!(accessories(&s)[0].1.loss(), cadcraft_doc::Loss::Pascals(45.0));
    s.execute("ductaccessoryedit", &json!({"handle": h, "pressureDrop": null, "zeta": null})).unwrap();
    assert_eq!(accessories(&s)[0].1.loss(), AccessoryKind::Silencer.default_loss());
    let duct = s.doc().unwrap().model.iter().find_map(|e| duct_of(e).map(|_| e.handle)).unwrap();
    assert!(s.execute("ductaccessoryedit", &json!({"handles": [h, duct.hex()], "length": 100})).is_err(), "a duct is not an accessory");
    assert!(s.execute("ductaccessoryedit", &json!({"handle": h, "length": 0})).is_err());
    assert_eq!(accessories(&s)[0].1.length_mm, 400.0);
}

#[test]
fn ductsize_counts_the_accessories_and_the_reducers_in_the_pressure() {
    let mut s = metric();
    network(&mut s);
    let base = s.execute("ductsize", &json!({})).unwrap()["networks"][0]["requiredPressure"].as_f64().unwrap();
    // A reducer on every change of diameter: the network's own sizing, without them, asks less.
    let plain = {
        let net = s.doc().unwrap().duct_networks().unwrap().remove(0);
        let sized = cadcraft_hvac::size_network(&net.network, &cadcraft_hvac::DesignCriteria::default()).unwrap();
        sized.required_pressure_pa
    };
    assert!(base > plain, "{base} vs {plain}: the reducers add their loss");
    // A silencer of 30 Pa on the trunk adds 30 Pa.
    s.execute("ductaccessoryadd", &json!({"at": [3000, 0], "type": "silencer"})).unwrap();
    let with = s.execute("ductsize", &json!({})).unwrap();
    let with = with["networks"][0]["requiredPressure"].as_f64().unwrap();
    assert!((with - base - 30.0).abs() < 1e-6, "{with} vs {base}");
    // An accessory on no duct is named.
    let h = s.execute("ductaccessoryadd", &json!({"at": [3000, 0]})).unwrap()["handle"].clone();
    s.execute("move", &json!({"handles": [h], "from": [0, 0], "to": [0, 5000]})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(r["networks"][0]["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("accessory at")), "{r}");
}

#[test]
fn an_unreached_terminal_says_how_far_the_nearest_duct_end_is() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 0], [3000, 0]]})).unwrap();
    // 2 m past the duct's end, and of the other air direction.
    s.execute("airterminaladd", &json!({"at": [5000, 0], "flow": 150})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    let ws: Vec<&str> = r["networks"][0]["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
    let w = ws.iter().find(|w| w.starts_with("the terminal")).expect("the terminal is named");
    assert!(w.contains("2000 mm away") && w.contains("supply duct"), "{w}");
}

/// A short duct drops from the trunk to the edge of the terminal's face, as a snap to the face lands.
#[test]
fn ductsize_reaches_a_terminal_by_the_edge_of_its_face() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 0], [3000, 0], [6000, 0]]})).unwrap();
    for x in [3000, 6000] {
        s.execute("ductadd", &json!({"points": [[x, 0], [x, -700]]})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, -1000], "flow": 150})).unwrap();
    }
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(r["networks"][0]["totalFlow"], 300.0, "{r}");
    assert!(r["networks"][0]["warnings"].as_array().unwrap().is_empty(), "{r}");
}

fn bounds_x(es: &[cadcraft_doc::Entity]) -> (f64, f64) {
    use cadcraft_doc::EntityKind;
    let mut xs = Vec::new();
    for e in es {
        match &e.kind {
            EntityKind::Line(l) => xs.extend([l.a.x, l.b.x]),
            EntityKind::Circle(c) => xs.extend([c.center.x - c.radius, c.center.x + c.radius]),
            EntityKind::LwPolyline(p) => xs.extend(p.vertices.iter().map(|v| v.p.x)),
            _ => {}
        }
    }
    (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max))
}

#[test]
fn a_terminal_is_seen_under_the_cursor_as_soon_as_its_type_is_chosen() {
    let mut s = metric();
    s.cmdline("airterminaladd").unwrap();
    let at = cadcraft_geom::Vec2::new(5000.0, 3000.0);
    // Before any click, with the default type: the 600 mm face is centred on the cursor.
    let p = s.preview(at);
    assert!(!p.is_empty(), "the terminal is drawn before the click");
    let (lo, hi) = bounds_x(&p);
    assert!(lo < 5000.0 - 300.0 && hi > 5000.0 + 300.0, "{lo} {hi}");
    // Choosing another type changes it at once; the arrows are on the supply layer.
    s.cmdline("t").unwrap();
    s.cmdline("g").unwrap();
    assert!(s.preview(at).iter().any(|e| e.common.layer == "M-HVAC-SUPPLY"));
    // After the click it follows the cursor's direction: a grille, turned toward it, changes its width along x.
    s.cmdline("5000,3000").unwrap();
    let turned = s.preview(cadcraft_geom::Vec2::new(5000.0, 6000.0));
    let straight = s.preview(cadcraft_geom::Vec2::new(8000.0, 3000.0));
    assert_ne!(bounds_x(&turned), bounds_x(&straight));
    s.cmdline("").unwrap();
    s.cmdline("").unwrap();
    assert!(s.preview(at).is_empty(), "nothing once the command ends");
}

#[test]
fn the_unit_the_duct_and_the_accessory_are_seen_before_they_are_placed() {
    let mut s = metric();
    s.cmdline("ahuadd").unwrap();
    assert!(!s.preview(cadcraft_geom::Vec2::new(0.0, 0.0)).is_empty(), "the unit");
    s.cmdline("").unwrap();
    s.cmdline("ductadd").unwrap();
    assert!(!s.preview(cadcraft_geom::Vec2::new(1000.0, 0.0)).is_empty(), "a stretch of duct hangs on the cursor before the first point");
    s.cmdline("0,0").unwrap();
    let p = s.preview(cadcraft_geom::Vec2::new(4000.0, 0.0));
    assert!(p.iter().filter(|e| matches!(e.kind, cadcraft_doc::EntityKind::LwPolyline(_))).count() >= 2, "the two sides of the duct");
    s.cmdline("4000,0").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("ductaccessoryadd").unwrap();
    assert!(!s.preview(cadcraft_geom::Vec2::new(2000.0, 90.0)).is_empty(), "on the duct");
    assert!(s.preview(cadcraft_geom::Vec2::new(2000.0, 3000.0)).is_empty(), "off the duct");
}

#[test]
fn ductadd_draws_a_flexible_duct_and_ductedit_changes_the_material() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [1000, 0]], "diameter": 125, "flexible": true})).unwrap();
    let h = r["handles"][0].clone();
    assert!(duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().flexible);
    s.execute("ductedit", &json!({"handle": h, "flexible": false})).unwrap();
    assert!(!duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().flexible);
    assert!(s.execute("ductadd", &json!({"points": [[0, 0], [1000, 0]], "flexible": "yes"})).is_err());
    // At the command line: the Material keyword.
    for t in ["ductadd", "m", "f", "0,500", "1000,500", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).filter(|p| p.flexible).count() == 1);
}

#[test]
fn ductedit_moves_a_duct_to_the_layer_of_its_air_direction() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [1000, 0]]})).unwrap();
    let h = hd(&r["handles"][0]);
    assert_eq!(s.doc().unwrap().entity(h).unwrap().common.layer, "M-HVAC-DUCT-SUP");
    s.execute("ductedit", &json!({"handle": r["handles"][0], "air": "extract"})).unwrap();
    assert_eq!(s.doc().unwrap().entity(h).unwrap().common.layer, "M-HVAC-DUCT-EXTR");
    assert!(s.doc().unwrap().layer("M-HVAC-DUCT-EXTR").is_some());
}

/// Three diffusers beside a trunk, each a few hundred millimetres from it; the middle one is on the
/// other side and a fourth, of the other air direction, has no duct of its own.
#[test]
fn ductconnect_draws_flexible_ducts_from_the_trunk_to_the_terminals() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 0], [8000, 0]], "diameter": 250})).unwrap();
    for (x, y) in [(2000, 1500), (4000, -1200), (6000, 1500)] {
        s.execute("airterminaladd", &json!({"at": [x, y], "flow": 150})).unwrap();
    }
    s.execute("airterminaladd", &json!({"at": [3000, 9000], "flow": 100, "air": "extract", "type": "squareCeiling"})).unwrap();
    let r = s.execute("ductconnect", &json!({})).unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 6, "a rigid collar and a flexible duct for each, the trunk being wider than the neck: {r}");
    assert_eq!(r["skipped"].as_array().unwrap().len(), 1, "the extract terminal has no duct near");
    let flex: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).filter(|p| p.flexible)).collect();
    assert_eq!(flex.len(), 3);
    // Each is as wide as the neck of its diffuser, imposed, and about as long as the offset.
    let necks: Vec<f64> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::air_terminal_of(e)).map(|t| t.model.neck_mm).collect();
    assert!(necks.windows(2).all(|w| w[0] == w[1]), "one model for all: {necks:?}");
    assert!(flex.iter().all(|p| p.diameter_mm == necks[0] && p.imposed && p.kind == DuctKind::Connection));
    assert!(flex.iter().all(|p| p.length > 600.0 && p.length < 1600.0), "{:?}", flex.iter().map(|p| p.length).collect::<Vec<_>>());
    // The trunk was cut where each starts, and the whole network now sizes: three diffusers of 150.
    let sized = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(sized["networks"][0]["totalFlow"], 450.0, "{sized}");
    // Nothing is left to connect.
    let again = s.execute("ductconnect", &json!({})).unwrap();
    assert_eq!(again["created"].as_array().unwrap().len(), 0);
    // A distance limit and a bad handle.
    assert!(s.execute("ductconnect", &json!({"terminals": ["ZZZ"]})).is_err());
    assert!(s.execute("ductconnect", &json!({"maxDistance": -5})).is_err());
}

/// The sports hall as drawn (measured off a screenshot): a unit turned a quarter turn above a main
/// of four runs, its duct dropping to the main's upper line, and four ducts leaving the main's
/// LOWER line to the centres of four 600 mm diffusers.
#[test]
fn ductsize_sizes_the_sports_hall_as_drawn() {
    let mut s = metric();
    s.execute("spaceadd", &json!({"points": [[-500, -2500], [9000, -2500], [9000, 3500], [-500, 3500]], "name": "Salle de sport", "flow": 1200}))
        .unwrap();
    let unit = s.execute("ahuadd", &json!({"at": [4260, 1200], "rotation": 90})).unwrap();
    s.execute("ductadd", &json!({"points": [[4260, 450], [4260, 100]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 0], [2820, 0], [4260, 0], [5640, 0], [8490, 0]]})).unwrap();
    for x in [0, 2820, 5640, 8490] {
        s.execute("ductadd", &json!({"points": [[x, -100], [x, -570]]})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, -570], "flow": 300, "model": "SQ600-200"})).unwrap();
    }
    let r = s.execute("ductsize", &json!({})).unwrap();
    let net = &r["networks"][0];
    assert_eq!(net["ahu"], unit["handle"], "{r}");
    assert_eq!(net["totalFlow"], 1200.0, "{r}");
    assert!(net["warnings"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(net["segments"].as_array().unwrap().len(), 9, "{r}");
    assert!(r["spaces"].as_array().unwrap().is_empty(), "{r}");
}

#[test]
fn ductsize_names_the_ducts_no_unit_reaches_and_how_far_the_nearest_end_is() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 0], [3000, 0]]})).unwrap();
    // A second run 400 mm past the first one's end: not touching it.
    s.execute("ductadd", &json!({"points": [[3400, 0], [6000, 0]]})).unwrap();
    s.execute("airterminaladd", &json!({"at": [3000, 0], "flow": 100})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!((r["ducts"].as_u64(), r["reached"].as_u64()), (Some(2), Some(1)), "{r}");
    let w: Vec<&str> = r["networks"][0]["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
    assert!(w.iter().any(|w| w.contains("is not connected to a unit") && w.contains("400 mm away")), "{w:?}");
}

/// The same hall, the terminals set to extract and the ducts left as they were drawn.
#[test]
fn ductsize_works_on_extract_terminals_with_ducts_nobody_set() {
    let mut s = metric();
    let unit = s.execute("ahuadd", &json!({"at": [4260, 1200], "rotation": 90})).unwrap();
    s.execute("ductadd", &json!({"points": [[4260, 450], [4260, 100]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 0], [2820, 0], [4260, 0], [5640, 0], [8490, 0]]})).unwrap();
    for x in [0, 2820, 5640, 8490] {
        s.execute("ductadd", &json!({"points": [[x, -100], [x, -570]]})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, -570], "flow": 300, "air": "extract", "type": "squareCeiling"})).unwrap();
    }
    let r = s.execute("ductsize", &json!({})).unwrap();
    let net = &r["networks"][0];
    assert_eq!((net["air"].as_str(), net["totalFlow"].as_f64()), (Some("extract"), Some(1200.0)), "{r}");
    assert!(net["warnings"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!((r["ducts"].as_u64(), r["reached"].as_u64()), (Some(9), Some(9)));
    let u = cadcraft_doc::ahu_of(s.doc().unwrap().entity(hd(&unit["handle"])).unwrap()).unwrap();
    assert_eq!((u.flow_m3h, u.extract_flow_m3h), (None, Some(1200.0)));
    // A duct whose direction was set by hand to supply is left alone, and the message says what to do.
    let first = s.doc().unwrap().model.iter().find_map(|e| duct_of(e).map(|_| e.handle)).unwrap();
    s.execute("ductedit", &json!({"handle": first.hex(), "air": "supply"})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(r["networks"][0]["totalFlow"].as_f64().unwrap_or(0.0) < 1200.0, "{r}");
    s.execute("ductedit", &json!({"handle": first.hex(), "air": "auto"})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(r["networks"][0]["totalFlow"], 1200.0, "back on auto, it works again: {r}");
}

fn sections(s: &Session) -> Vec<(cadcraft_doc::DuctShape, f64, f64)> {
    s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).map(|p| (p.shape, p.width_mm, p.height_mm)).collect()
}

/// A unit and a trunk to four diffusers of 300 m³/h each by connections, all under a zone with `void`
/// mm available (none when `None`). Returns the zone's handle, or null.
fn hall(s: &mut Session, void: Option<f64>) -> Value {
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let mut from = 500;
    for x in [2000, 4000, 6000, 8000] {
        s.execute("ductadd", &json!({"points": [[from, 0], [x, 0]]})).unwrap();
        s.execute("ductadd", &json!({"points": [[x, 0], [x, -1500]]})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, -1500], "flow": 300})).unwrap();
        from = x;
    }
    match void {
        Some(v) => {
            s.execute("zoneadd", &json!({"points": [[-1000, -2500], [9500, -2500], [9500, 1000], [-1000, 1000]], "voidHeight": v})).unwrap()["handle"]
                .clone()
        }
        None => Value::Null,
    }
}

#[test]
fn ductsize_makes_the_trunk_rectangular_where_the_height_available_is_too_small_for_a_round_one() {
    let mut s = metric();
    let zone = hall(&mut s, Some(350.0));
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(r["networks"][0]["warnings"].as_array().unwrap().is_empty(), "{r}");
    let segs = r["networks"][0]["segments"].as_array().unwrap();
    let rect: Vec<_> = segs.iter().filter(|g| g["section"] == "rectangular").collect();
    assert!(!rect.is_empty() && rect.len() < segs.len(), "some rectangular, some round: {r}");
    assert!(rect.iter().all(|g| g["height"] == 250.0 && g["width"].as_f64().unwrap() % 50.0 == 0.0), "{r}");
    assert!(segs.iter().filter(|g| g["section"] == "round").all(|g| g["diameter"].as_f64().unwrap() <= 250.0));
    assert!(sections(&s).iter().any(|x| x.0 == cadcraft_doc::DuctShape::Rectangular));
    // A smaller margin gives taller ducts.
    let r = s.execute("ductsize", &json!({"margin": 50})).unwrap();
    assert!(r["networks"][0]["segments"].as_array().unwrap().iter().filter(|g| g["section"] == "rectangular").all(|g| g["height"] == 300.0), "{r}");
    assert!(s.execute("ductsize", &json!({"margin": -1})).is_err());
    // Without the zone, all round, as before.
    s.execute("erase", &json!({"handles": [zone]})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(r["networks"][0]["segments"].as_array().unwrap().iter().all(|g| g["section"] == "round"), "{r}");
    assert!(sections(&s).iter().all(|x| x.0 == cadcraft_doc::DuctShape::Round), "the rectangle goes back to round");
    // A height too small for any duct says so.
    let tiny = s.execute("zoneadd", &json!({"points": [[-1000, -2500], [9500, -2500], [9500, 1000], [-1000, 1000]], "voidHeight": 180})).unwrap();
    let e = s.execute("ductsize", &json!({})).unwrap_err().to_string();
    assert!(e.contains("below the smallest duct side"), "{e}");
    assert!(s.execute("zoneedit", &json!({"handle": tiny["handle"], "voidHeight": 10})).is_err());
}

#[test]
fn a_space_gives_the_height_where_no_zone_does_and_a_zone_wins_over_it() {
    let mut s = metric();
    hall(&mut s, None);
    // A room over the whole trunk with 250 mm available: 150 after the margin.
    let sp = s.execute("spaceadd", &json!({"points": [[-500, -2000], [9000, -2000], [9000, 500], [-500, 500]], "voidHeight": 250})).unwrap();
    let r = s.execute("ductsize", &json!({"balanceTerminals": false})).unwrap();
    let heights = |r: &Value| -> Vec<f64> {
        r["networks"][0]["segments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["section"] == "rectangular")
            .map(|g| g["height"].as_f64().unwrap())
            .collect()
    };
    assert!(!heights(&r).is_empty() && heights(&r).iter().all(|h| *h == 150.0), "{r}");
    // A zone over the same area with 350 wins: the ducts are taller (250).
    let z = s.execute("zoneadd", &json!({"points": [[-500, -2000], [9000, -2000], [9000, 500], [-500, 500]], "voidHeight": 350})).unwrap();
    let r = s.execute("ductsize", &json!({"balanceTerminals": false})).unwrap();
    assert!(heights(&r).iter().all(|h| *h == 250.0), "{r}");
    s.execute("erase", &json!({"handles": [z["handle"]]})).unwrap();
    // Clearing the space's height leaves nothing to size to: all round.
    s.execute("spaceedit", &json!({"handle": sp["handle"], "voidHeight": null})).unwrap();
    let r = s.execute("ductsize", &json!({"balanceTerminals": false})).unwrap();
    assert!(heights(&r).is_empty(), "{r}");
    assert!(s.execute("spaceedit", &json!({"handle": sp["handle"], "voidHeight": -3})).is_err());
}

#[test]
fn zoneadd_and_zoneedit_draw_and_change_a_zone_and_ductsize_cuts_a_duct_that_crosses_it() {
    let mut s = metric();
    assert!(s.execute("zoneadd", &json!({"points": [[0, 0], [1000, 0], [1000, 500]]})).is_err(), "a height is required");
    assert!(s.execute("zoneadd", &json!({"points": [[0, 0], [1000, 0]], "voidHeight": 250})).is_err(), "three points at least");
    assert!(s.execute("zoneadd", &json!({"points": [[0, 0], [1000, 0], [1000, 500]], "voidHeight": 5})).is_err());
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 0], [9000, 0]]})).unwrap();
    s.execute("airterminaladd", &json!({"at": [9000, 0], "flow": 400})).unwrap();
    let z = s
        .execute(
            "zoneadd",
            &json!({"points": [[3000, -800], [5000, -800], [5000, 800], [3000, 800]], "voidHeight": 250, "altitude": 2.45, "name": "Poutre"}),
        )
        .unwrap();
    assert_eq!(z["name"], "Poutre");
    // The zone cuts the duct as soon as it is drawn (in and out of the beam), so sizing finds it in three pieces and has nothing more to cut.
    assert_eq!(s.doc().unwrap().model.iter().filter(|e| duct_of(e).is_some()).count(), 3);
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(r["cuts"], 0, "already cut: {r}");
    let segs = r["networks"][0]["segments"].as_array().unwrap();
    assert_eq!(segs.len(), 3, "{r}");
    assert_eq!(segs[1]["section"], "rectangular", "flat under the beam: {r}");
    assert!(segs[0]["section"] == "round" && segs[2]["section"] == "round");
    let under = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).find(|p| p.shape == cadcraft_doc::DuctShape::Rectangular).unwrap();
    assert_eq!((under.height_mm, under.bottom_mm), (150.0, Some(2450.0)));
    // Editing: the height and the altitude, then no altitude.
    s.execute("zoneedit", &json!({"handle": z["handle"], "voidHeight": 300, "altitude": 2.7})).unwrap();
    let zp = cadcraft_doc::zone_of(s.doc().unwrap().entity(hd(&z["handle"])).unwrap()).unwrap();
    assert_eq!((zp.void_height_mm, zp.bottom_mm), (300.0, Some(2700.0)));
    s.execute("zoneedit", &json!({"handle": z["handle"], "altitude": null})).unwrap();
    assert_eq!(cadcraft_doc::zone_of(s.doc().unwrap().entity(hd(&z["handle"])).unwrap()).unwrap().bottom_mm, None);
    let h = s.doc().unwrap().model.iter().find_map(|e| duct_of(e).map(|_| e.handle)).unwrap();
    assert!(s.execute("zoneedit", &json!({"handles": [z["handle"], h.hex()], "voidHeight": 200})).is_err(), "a duct is not a zone");
    // At the command line: Height and Altitude options, then the points.
    for t in ["zoneadd", "h", "400", "a", "2.1", "0,3000", "2000,3000", "2000,4000", ""] {
        s.cmdline(t).unwrap();
    }
    let n = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| cadcraft_doc::zone_of(e))
        .filter(|z| z.void_height_mm == 400.0 && z.bottom_mm == Some(2100.0))
        .count();
    assert_eq!(n, 1);
}

#[test]
fn a_rectangular_section_can_be_imposed_when_drawing_editing_or_typing_it() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [3000, 0]], "width": 400, "height": 250})).unwrap();
    let h = r["handles"][0].clone();
    let p = duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap();
    assert_eq!((p.shape, p.width_mm, p.height_mm, p.imposed), (cadcraft_doc::DuctShape::Rectangular, 400.0, 250.0, true));
    assert!((p.diameter_mm - 343.3).abs() < 0.1, "the equivalent diameter: {}", p.diameter_mm);
    assert!(s.execute("ductadd", &json!({"points": [[0, 0], [3000, 0]], "width": 400})).is_err());
    // Editing: a round diameter replaces it, width and height bring it back, auto gives it to sizing.
    s.execute("ductedit", &json!({"handle": h, "diameter": 315})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap();
    assert_eq!((p.shape, p.diameter_mm, p.width_mm), (cadcraft_doc::DuctShape::Round, 315.0, 0.0));
    s.execute("ductedit", &json!({"handle": h, "width": 600, "height": 200})).unwrap();
    assert_eq!(sections(&s), [(cadcraft_doc::DuctShape::Rectangular, 600.0, 200.0)]);
    // A side alone changes that side and keeps the other (a duct drawn with one side only is still refused, above).
    s.execute("ductedit", &json!({"handle": h, "height": 250})).unwrap();
    assert_eq!(sections(&s), [(cadcraft_doc::DuctShape::Rectangular, 600.0, 250.0)]);
    s.execute("ductedit", &json!({"handle": h, "width": 500})).unwrap();
    assert_eq!(sections(&s), [(cadcraft_doc::DuctShape::Rectangular, 500.0, 250.0)]);
    assert!(s.execute("ductedit", &json!({"handle": h, "width": 3, "height": 200})).is_err());
    s.execute("ductedit", &json!({"handle": h, "diameter": "auto"})).unwrap();
    assert!(!duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().imposed);
    // At the command line: 400x250 in the Diameter option.
    for t in ["ductadd", "d", "500x300", "0,1000", "2000,1000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(sections(&s).contains(&(cadcraft_doc::DuctShape::Rectangular, 500.0, 300.0)));
    s.cmdline("ductadd").unwrap();
    s.cmdline("d").unwrap();
    assert!(s.cmdline("big").is_err() || s.running.is_some(), "a bad size is refused, the command goes on");
}

#[test]
fn ductsize_keeps_an_imposed_rectangle_and_takes_its_aspect_limit_from_its_parameters() {
    let mut s = metric();
    hall(&mut s, Some(350.0));
    let first = s.doc().unwrap().model.iter().find_map(|e| duct_of(e).map(|_| e.handle)).unwrap();
    s.execute("ductedit", &json!({"handle": first.hex(), "width": 800, "height": 200})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(first).unwrap()).unwrap();
    assert_eq!((p.width_mm, p.height_mm), (800.0, 200.0));
    // A tighter aspect ratio makes the others taller... narrower: none wider than 3 times its height.
    s.execute("ductedit", &json!({"handle": first.hex(), "diameter": "auto"})).unwrap();
    let r = s.execute("ductsize", &json!({"maxAspect": 2.0, "sideStep": 25})).unwrap();
    let ok = r["networks"][0]["segments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["section"] == "rectangular")
        .all(|g| g["width"].as_f64().unwrap() <= 2.0 * g["height"].as_f64().unwrap() && g["width"].as_f64().unwrap() % 25.0 == 0.0);
    assert!(ok, "{r}");
    assert!(s.execute("ductsize", &json!({"maxAspect": 0})).is_err());
    assert!(s.execute("ductsize", &json!({"sideStep": -5})).is_err());
}

#[test]
fn ahuadd_draws_the_kind_of_unit_asked_for_at_its_own_size() {
    let mut s = metric();
    let ahu = |s: &Session, h: &Value| cadcraft_doc::ahu_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap();
    let df = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    assert_eq!((ahu(&s, &df["handle"]).kind, ahu(&s, &df["handle"]).width_mm), (cadcraft_doc::AhuKind::DoubleFlow, 2000.0));
    let vmc = s.execute("ahuadd", &json!({"at": [5000, 0], "type": "vmc"})).unwrap();
    let v = ahu(&s, &vmc["handle"]);
    assert_eq!((v.kind, v.width_mm, v.depth_mm), (cadcraft_doc::AhuKind::VmcBox, 700.0, 550.0));
    let big = s.execute("ahuadd", &json!({"at": [9000, 0], "type": "supplyUnit", "width": 4000})).unwrap();
    assert_eq!((ahu(&s, &big["handle"]).width_mm, ahu(&s, &big["handle"]).depth_mm), (4000.0, 900.0), "the width given, the depth of the kind");
    assert!(s.execute("ahuadd", &json!({"at": [0, 0], "type": "boiler"})).is_err());
    // Editing the type keeps the size; at the command line the Type keyword draws the next one that way.
    s.execute("ahuedit", &json!({"handle": vmc["handle"], "type": "extractUnit"})).unwrap();
    assert_eq!((ahu(&s, &vmc["handle"]).kind, ahu(&s, &vmc["handle"]).width_mm), (cadcraft_doc::AhuKind::ExtractUnit, 700.0));
    for t in ["ahuadd", "t", "df", "0,5000", "0", "", ""] {
        s.cmdline(t).unwrap();
    }
    let n = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::ahu_of(e)).filter(|a| a.kind == cadcraft_doc::AhuKind::DoubleFlow).count();
    assert_eq!(n, 2);
}

/// A double-flux unit with its four connections: supply and extract on its right, fresh air and
/// exhaust on its left, each a duct to a terminal of its own direction (ducts left on auto).
fn four_connections(s: &mut Session, fresh: f64) -> Vec<Value> {
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    s.execute("ductadd", &json!({"points": [[1100, 250], [5000, 250]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[5000, -250], [1100, -250]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[-5000, 250], [-1100, 250]]})).unwrap();
    s.execute("ductadd", &json!({"points": [[-1100, -250], [-5000, -250]]})).unwrap();
    vec![
        s.execute("airterminaladd", &json!({"at": [5000, 250], "flow": 300})).unwrap(),
        s.execute("airterminaladd", &json!({"at": [5000, -250], "flow": 280, "air": "extract", "type": "squareCeiling"})).unwrap(),
        s.execute("airterminaladd", &json!({"at": [-5000, 250], "flow": fresh, "air": "fresh"})).unwrap(),
        s.execute("airterminaladd", &json!({"at": [-5000, -250], "flow": 280, "air": "exhaust"})).unwrap(),
    ]
}

#[test]
fn a_louvre_is_the_terminal_of_fresh_air_and_exhaust_and_ductsize_sizes_the_four_directions() {
    let mut s = metric();
    let ts = four_connections(&mut s, 300.0);
    let kinds: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::air_terminal_of(e)).map(|t| (t.model.kind, t.air)).collect();
    assert!(kinds.contains(&(cadcraft_doc::TerminalKind::Louvre, cadcraft_doc::AirDirection::Fresh)), "{kinds:?}");
    assert!(kinds.contains(&(cadcraft_doc::TerminalKind::Louvre, cadcraft_doc::AirDirection::Exhaust)));
    let r = s.execute("ductsize", &json!({})).unwrap();
    let nets = r["networks"].as_array().unwrap();
    assert_eq!(nets.iter().map(|n| n["air"].as_str().unwrap()).collect::<Vec<_>>(), ["supply", "extract", "fresh", "exhaust"], "{r}");
    assert_eq!(nets.iter().map(|n| n["totalFlow"].as_f64().unwrap()).collect::<Vec<_>>(), [300.0, 280.0, 300.0, 280.0]);
    assert!(nets.iter().all(|n| n["warnings"].as_array().unwrap().is_empty()), "{r}");
    assert!(r["balance"].as_array().unwrap().is_empty(), "fresh air matches the supply and the exhaust the extract: {r}");
    assert_eq!((r["ducts"].as_u64(), r["reached"].as_u64()), (Some(4), Some(4)));
    let unit = cadcraft_doc::ahu_of(s.doc().unwrap().model.iter().find(|e| cadcraft_doc::ahu_of(e).is_some()).unwrap()).unwrap();
    assert_eq!((unit.fresh_flow_m3h, unit.exhaust_flow_m3h), (Some(300.0), Some(280.0)));
    // The fresh air a unit takes in no longer matches what it blows out: the sizing says so.
    s.execute("airterminaledit", &json!({"handle": ts[2]["handles"][0], "flow": 200})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    let b = r["balance"].as_array().unwrap();
    assert_eq!(b.len(), 1, "{r}");
    assert_eq!(
        (b[0]["left"].as_str(), b[0]["right"].as_str(), b[0]["leftFlow"].as_f64(), b[0]["rightFlow"].as_f64()),
        (Some("supply"), Some("fresh"), Some(300.0), Some(200.0))
    );
    assert!(s.execute("airterminaladd", &json!({"at": [0, 5000], "air": "sideways"})).is_err());
}

#[test]
fn ductedit_can_fix_a_duct_to_fresh_air_or_exhaust_and_ductadd_takes_them_as_options() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [2000, 0]], "air": "fresh"})).unwrap();
    let h = hd(&r["handles"][0]);
    let p = duct_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!((p.air, p.air_set), (cadcraft_doc::AirDirection::Fresh, true));
    assert_eq!(s.doc().unwrap().entity(h).unwrap().common.layer, "M-HVAC-DUCT-FRESH");
    s.execute("ductedit", &json!({"handle": r["handles"][0], "air": "exhaust"})).unwrap();
    assert_eq!(s.doc().unwrap().entity(h).unwrap().common.layer, "M-HVAC-DUCT-EXH");
    s.execute("ductedit", &json!({"handle": r["handles"][0], "air": "auto"})).unwrap();
    assert!(!duct_of(s.doc().unwrap().entity(h).unwrap()).unwrap().air_set);
    // At the command line: the Air keyword takes Fresh and Exhaust.
    for t in ["ductadd", "a", "fresh", "0,500", "1000,500", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(
        s.doc()
            .unwrap()
            .model
            .iter()
            .filter_map(|e| duct_of(e))
            .any(|p| p.air == cadcraft_doc::AirDirection::Fresh && p.air_set && p.length > 900.0 && p.length < 1100.0)
    );
}

#[test]
fn ahuedit_sets_the_direction_of_each_collar() {
    let mut s = Session::new();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let h = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::ahu_of(e).is_some()).unwrap().handle;
    let ports = |s: &Session| cadcraft_doc::ahu_of(s.doc().unwrap().entity(h).unwrap()).unwrap().roles();
    assert_eq!(ports(&s).len(), 4);
    s.execute("ahuedit", &json!({"handle": h, "ports": ["extract", "exhaust", "supply", "fresh"]})).unwrap();
    assert_eq!(ports(&s)[3], cadcraft_doc::AirDirection::Fresh);
    assert!(s.execute("ahuedit", &json!({"handle": h, "ports": ["supply"]})).is_err(), "one role per collar");
    assert!(s.execute("ahuedit", &json!({"handle": h, "ports": ["up", "up", "up", "up"]})).is_err());
    s.execute("ahuedit", &json!({"handle": h, "type": "supplyUnit"})).unwrap();
    assert_eq!(ports(&s).len(), 2, "a change of kind restores that kind's roles");
}

#[test]
fn ductsize_sizes_fresh_air_and_exhaust_ducts_that_end_in_the_open_and_sets_their_direction() {
    let mut s = metric();
    four_connections(&mut s, 300.0);
    // Take the two louvres away: the fresh air and exhaust ducts now end in a wall passage nobody drew.
    let louvres: Vec<Handle> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter(|e| cadcraft_doc::air_terminal_of(e).is_some_and(|t| t.model.kind == cadcraft_doc::TerminalKind::Louvre))
        .map(|e| e.handle)
        .collect();
    assert_eq!(louvres.len(), 2);
    s.execute("erase", &json!({"handles": louvres.iter().map(|h| h.hex()).collect::<Vec<_>>()})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    let nets = r["networks"].as_array().unwrap();
    assert_eq!(nets.iter().map(|n| n["air"].as_str().unwrap()).collect::<Vec<_>>(), ["supply", "extract", "fresh", "exhaust"], "{r}");
    // Fresh air takes the supply's flow, exhaust the extract's.
    assert_eq!(nets.iter().map(|n| n["totalFlow"].as_f64().unwrap()).collect::<Vec<_>>(), [300.0, 280.0, 300.0, 280.0], "{r}");
    let airs: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).map(|p| p.air)).collect();
    assert_eq!(airs.iter().filter(|a| **a == cadcraft_doc::AirDirection::Fresh).count(), 1, "{airs:?}");
    assert_eq!(airs.iter().filter(|a| **a == cadcraft_doc::AirDirection::Exhaust).count(), 1, "{airs:?}");
}

#[test]
fn ahuadd_and_ahuedit_take_the_height_the_make_and_the_weight_of_the_unit() {
    let mut s = metric();
    let r = s
        .execute("ahuadd", &json!({"at": [0, 0], "width": 1600, "depth": 1510, "height": 1659, "model": "CIAT FLOWAY RHE 5000", "weight": 600}))
        .unwrap();
    let h = hd(&r["handle"]);
    let a = ahu_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!((a.height_mm, a.weight_kg, a.model.as_str()), (Some(1659.0), Some(600.0), "CIAT FLOWAY RHE 5000"));
    s.execute("ahuedit", &json!({"handle": r["handle"], "height": 1800, "weight": null, "depth": 1400})).unwrap();
    let a = ahu_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!((a.height_mm, a.weight_kg, a.depth_mm), (Some(1800.0), None, 1400.0));
    assert!(s.execute("ahuedit", &json!({"handle": r["handle"], "height": -3})).is_err());
}

#[test]
fn the_connections_of_a_unit_follow_its_altitude_and_a_kind_with_fewer_collars() {
    let mut s = metric();
    let r = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    let unit = |s: &Session| ahu_of(s.doc().unwrap().entity(hd(&r["handle"])).unwrap()).unwrap();
    s.execute("ahuedit", &json!({"handle": r["handle"], "altitude": 1, "portLevels": [2, null, 1.5, 1.5], "portSizes": [200, 200, 200, 200]}))
        .unwrap();
    s.execute("ahuedit", &json!({"handle": r["handle"], "altitude": 3})).unwrap();
    assert_eq!(unit(&s).port_levels_mm, [Some(4000.0), None, Some(3500.0), Some(3500.0)]);
    s.execute("ahuedit", &json!({"handle": r["handle"], "type": "supplyUnit"})).unwrap();
    assert_eq!((unit(&s).port_levels_mm.len(), unit(&s).port_sizes.len()), (2, 2));
}

#[test]
fn ductsize_shares_the_flow_a_space_asks_between_its_terminals_and_leaves_unequal_ones() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [-3000, 2500]})).unwrap();
    let room = [[0, 0], [6000, 0], [6000, 5000], [0, 5000]];
    let sp = s.execute("spaceadd", &json!({"points": room, "name": "RDC", "flow": 790})).unwrap();
    let placed = s.execute("airterminaladd", &json!({"space": sp["handle"], "count": 9})).unwrap();
    let handles: Vec<Handle> = placed["handles"].as_array().unwrap().iter().map(hd).collect();
    let flows = |s: &Session| -> Vec<f64> {
        handles.iter().map(|h| cadcraft_doc::air_terminal_of(s.doc().unwrap().entity(*h).unwrap()).unwrap().flow_m3h).collect()
    };
    assert!(flows(&s).iter().all(|f| (f - 790.0 / 9.0).abs() < 1e-6));
    // The space is asked for more afterwards: sizing shares 3500 m³/h between the 9, rounded up to 10.
    s.execute("spaceedit", &json!({"handle": sp["handle"], "flow": 3500})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(flows(&s), vec![390.0; 9], "{r}");
    let done = r["rebalanced"].as_array().unwrap();
    assert_eq!((done.len(), done[0]["terminals"].as_u64(), done[0]["to"].as_f64()), (1, Some(9), Some(390.0)), "{r}");
    assert!(done[0].get("error").is_none(), "{r}");
    // Done once: a second sizing has nothing to change.
    assert!(s.execute("ductsize", &json!({})).unwrap()["rebalanced"].as_array().unwrap().is_empty());
    // One terminal set apart is a choice: the others stay too, and `balanceTerminals: false` leaves all.
    s.execute("airterminaledit", &json!({"handle": placed["handles"][0], "flow": 100})).unwrap();
    s.execute("spaceedit", &json!({"handle": sp["handle"], "flow": 2000})).unwrap();
    assert!(s.execute("ductsize", &json!({})).unwrap()["rebalanced"].as_array().unwrap().is_empty());
    assert_eq!(flows(&s)[0], 100.0);
    s.execute("airterminaledit", &json!({"handles": placed["handles"], "flow": 150})).unwrap();
    assert!(s.execute("ductsize", &json!({"balanceTerminals": false})).unwrap()["rebalanced"].as_array().unwrap().is_empty());
    assert_eq!(flows(&s), vec![150.0; 9]);
}

#[test]
fn ductcross_lists_the_crossings_ductsize_reports_the_ones_left_and_the_one_under_is_drawn_broken() {
    let mut s = metric();
    let a = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "diameter": 200})).unwrap();
    let b = s.execute("ductadd", &json!({"points": [[2000, -1500], [2000, 1500]], "diameter": 160})).unwrap();
    let (over, under) = (a["handles"][0].clone(), b["handles"][0].clone());
    let list = s.execute("ductcross", &json!({})).unwrap();
    assert_eq!(list["crossings"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["crossings"][0]["resolved"], false);
    let r = s.execute("ductcross", &json!({"under": under, "over": over, "clearance": 50})).unwrap();
    assert_eq!(r["gap"], json!([1500.0 - 150.0, 1500.0 + 150.0]), "{r}");
    assert_eq!(s.execute("ductcross", &json!({})).unwrap()["crossings"][0]["resolved"], true);
    // DUCTSIZE names the crossings still to draw (none now); a new crossing is named.
    s.execute("ahuadd", &json!({"at": [-3000, 0]})).unwrap();
    assert!(s.execute("ductsize", &json!({})).unwrap()["crossings"].as_array().unwrap().is_empty());
    s.execute("ductadd", &json!({"points": [[3000, -1000], [3000, 1000]], "diameter": 160})).unwrap();
    let out = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(out["crossings"].as_array().unwrap().len(), 1, "{out}");
    assert_eq!(out["crossings"][0]["at"], json!([3000.0, 0.0]));
    // Drawn whole again.
    assert_eq!(s.execute("ductcross", &json!({"clear": [under]})).unwrap()["cleared"], 1);
    assert_eq!(s.execute("ductcross", &json!({})).unwrap()["crossings"].as_array().unwrap().iter().filter(|c| c["resolved"] == true).count(), 0);
    assert!(s.execute("ductcross", &json!({"under": under, "over": under})).is_err());
}

#[test]
fn ductcross_with_jog_makes_the_named_duct_rise_or_dip_by_four_elbows_and_ductsize_counts_them() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [-3000, 0]})).unwrap();
    let a = s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]], "diameter": 200, "air": "supply"})).unwrap();
    let b = s.execute("ductadd", &json!({"points": [[3000, -3000], [3000, 3000]], "diameter": 200, "air": "extract"})).unwrap();
    let (over, under) = (a["handles"][0].clone(), b["handles"][0].clone());
    let r = s.execute("ductcross", &json!({"under": under, "over": over, "jog": "under", "shift": 300})).unwrap();
    assert_eq!(r["jog"]["down"], true, "{r}");
    assert_eq!(r["jog"]["shift"], 300.0);
    let jogs = |s: &Session, h: &Value| cadcraft_doc::duct_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap().jogs.len();
    assert_eq!((jogs(&s, &under), jogs(&s, &over)), (1, 0), "the duct that dips makes the elbows, the other stays straight");
    // The elbows over: the other way round.
    let r = s.execute("ductcross", &json!({"under": under, "over": over, "jog": "over"})).unwrap();
    assert_eq!(r["jog"]["down"], false, "{r}");
    assert_eq!(jogs(&s, &over), 1);
    assert!(s.execute("ductcross", &json!({"under": under, "over": over, "jog": "sideways"})).is_err());
    // Drawn whole again: no gap, no elbows.
    s.execute("ductcross", &json!({"clear": [under, over]})).unwrap();
    assert_eq!((jogs(&s, &under), jogs(&s, &over)), (0, 0));
}

#[test]
fn a_long_run_to_a_single_terminal_is_a_branch_not_a_connection_so_it_is_not_sized_at_the_connection_velocity() {
    // 350 m³/h: a round Ø200 runs at 3.1 m/s, under a branch's 4 m/s but over a connection's 2.5 m/s.
    let diameter = |len: f64, kind: Option<&str>| {
        let mut s = metric();
        s.execute("ahuadd", &json!({"at": [-3000, 0], "type": "supplyUnit"})).unwrap();
        let d = s.execute("ductadd", &json!({"points": [[-1700, 0], [-1700, len]]})).unwrap();
        if let Some(k) = kind {
            s.execute("ductedit", &json!({"handle": d["handles"][0], "kind": k})).unwrap();
        }
        s.execute("airterminaladd", &json!({"at": [-1700, len], "flow": 350, "air": "supply"})).unwrap();
        let r = s.execute("ductsize", &json!({})).unwrap();
        r["networks"][0]["segments"][0]["diameter"].as_f64().unwrap()
    };
    assert_eq!(diameter(1500.0, None), 250.0, "a drop of 1.5 m is a connection: 2.5 m/s");
    assert_eq!(diameter(8000.0, None), 200.0, "8 m is a branch: 4 m/s");
    // What the user sets stays: a long run given as a connection is sized as one.
    assert_eq!(diameter(8000.0, Some("connection")), 250.0);
    assert_eq!(diameter(1500.0, Some("branch")), 200.0);
}

#[test]
fn ductsize_records_the_type_it_gave_a_run_left_on_auto_and_the_kind_edit_forgets_it() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [-3000, 0], "type": "supplyUnit"})).unwrap();
    let long = s.execute("ductadd", &json!({"points": [[-1700, 0], [-1700, 8000]]})).unwrap();
    let short = s.execute("ductadd", &json!({"points": [[-2500, 0], [-2500, 1500]]})).unwrap();
    s.execute("airterminaladd", &json!({"at": [-1700, 8000], "flow": 350, "air": "supply"})).unwrap();
    s.execute("airterminaladd", &json!({"at": [-2500, 1500], "flow": 350, "air": "supply"})).unwrap();
    let found = |s: &Session, h: &Value| cadcraft_doc::duct_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap().kind_found;
    assert_eq!(found(&s, &long["handles"][0]), None, "not sized yet");
    s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(found(&s, &long["handles"][0]), Some(DuctKind::Main), "a long run on the trunk");
    assert_eq!(found(&s, &short["handles"][0]), Some(DuctKind::Connection));
    s.execute("ductedit", &json!({"handle": long["handles"][0], "kind": "main"})).unwrap();
    assert_eq!(found(&s, &long["handles"][0]), None, "the type was set by hand");
}

#[test]
fn the_orifice_of_a_collar_is_joined_to_the_duct_that_starts_on_it_by_a_reducer_sized_for_the_flow() {
    let mut s = metric();
    let u = s.execute("ahuadd", &json!({"at": [0, 0], "type": "supplyUnit"})).unwrap();
    // The supply collar (right) is 800 x 400, the fresh air one (left) 315.
    s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": [315, "800x400"]})).unwrap();
    let unit = ahu_of(s.doc().unwrap().entity(hd(&u["handle"])).unwrap()).unwrap();
    assert_eq!(unit.port_sizes.len(), 2);
    let d = s.execute("ductadd", &json!({"points": [[1300, 0], [6000, 0]], "air": "supply"})).unwrap();
    s.execute("airterminaladd", &json!({"at": [6000, 0], "flow": 300, "air": "supply"})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(hd(&d["handles"][0])).unwrap()).unwrap();
    // The duct is the size its 300 m³/h ask, not the orifice's; the reducer takes the orifice's width down to it.
    assert!(p.width_mm < 800.0 && p.diameter_mm < 400.0, "{:?} {} {}", p.shape, p.width_mm, p.diameter_mm);
    let red = p.reducer.expect("a reducer between the unit and the duct");
    assert_eq!(red.from_mm, 800.0);
    assert!(!red.at_end, "at the unit's end, the duct's start");
    // A size set by hand is kept, and the reducer goes to it.
    s.execute("ductedit", &json!({"handle": d["handles"][0], "diameter": 250})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(hd(&d["handles"][0])).unwrap()).unwrap();
    assert_eq!((p.shape, p.diameter_mm, p.reducer.map(|r| r.from_mm)), (cadcraft_doc::DuctShape::Round, 250.0, Some(800.0)));
    // An orifice of the duct's own width needs none.
    s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": [315, 250]})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    assert!(duct_of(s.doc().unwrap().entity(hd(&d["handles"][0])).unwrap()).unwrap().reducer.is_none());
    assert!(s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": ["wide"]})).is_err());
    assert!(s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": [1, 2, 3]})).is_err(), "a supply unit has two collars");
}

#[test]
fn a_double_flux_unit_is_made_horizontal_or_vertical_by_its_type_and_keeps_the_sizes_of_its_orifices() {
    let mut s = metric();
    let u = s.execute("ahuadd", &json!({"at": [0, 0], "type": "horizontal"})).unwrap();
    let kind = |s: &Session| ahu_of(s.doc().unwrap().entity(hd(&u["handle"])).unwrap()).unwrap();
    assert_eq!(kind(&s).kind, cadcraft_doc::AhuKind::DoubleFlow);
    s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": [null, null, "1000x400", 250]})).unwrap();
    s.execute("ahuedit", &json!({"handle": u["handle"], "type": "vertical"})).unwrap();
    let v = kind(&s);
    assert_eq!(v.kind, cadcraft_doc::AhuKind::StackedDoubleFlow);
    assert_eq!(v.port_sizes.len(), 4, "the sizes stay");
    // Its collars are the stacked ones: the two of an end at one point.
    let tips = v.port_tips();
    assert_eq!((tips[0].0, tips[2].0), (tips[1].0, tips[3].0));
    s.execute("ahuedit", &json!({"handle": u["handle"], "type": "horizontal"})).unwrap();
    assert_eq!(kind(&s).kind, cadcraft_doc::AhuKind::DoubleFlow);
}

#[test]
fn ductcross_draws_a_duct_under_another_it_runs_inside_of_and_lists_it_as_an_overlap() {
    let mut s = metric();
    let big = s.execute("ductadd", &json!({"points": [[0, 0], [0, -3000]], "diameter": 650})).unwrap();
    let small = s.execute("ductadd", &json!({"points": [[0, 0], [0, -2000]], "diameter": 200})).unwrap();
    let list = s.execute("ductcross", &json!({})).unwrap();
    let c = &list["crossings"][0];
    assert_eq!((c["overlap"].as_bool(), c["resolved"].as_bool(), c["a"].clone()), (Some(true), Some(false), small["handles"][0].clone()), "{list}");
    let r = s.execute("ductcross", &json!({"under": small["handles"][0], "over": big["handles"][0]})).unwrap();
    assert_eq!(r["gap"], json!([0.0, 2000.0]), "{r}");
    assert_eq!(s.execute("ductcross", &json!({})).unwrap()["crossings"][0]["resolved"], true);
}

#[test]
fn a_run_started_inside_the_width_of_another_cuts_it_and_the_narrower_still_passes_under_the_whole_run() {
    let mut s = metric();
    // The extract (650) down, then the supply (200) from the same point, down inside it and turning away: the
    // turn starts on the axis of the wide one, which is cut there into two pieces.
    s.execute("ductadd", &json!({"points": [[0, 0], [0, -3000]], "diameter": 650})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 0], [0, -2000], [-3000, -2000]], "diameter": 200})).unwrap();
    let ducts = |s: &Session| -> Vec<(Handle, cadcraft_doc::DuctParams, cadcraft_geom::Vec2, cadcraft_geom::Vec2)> {
        let d = s.doc().unwrap();
        d.model.iter().filter_map(|e| d.duct_ends(e.handle).map(|(p, a, b)| (e.handle, p, a, b))).collect()
    };
    let all = ducts(&s);
    let wide: Vec<_> = all.iter().filter(|x| x.1.diameter_mm == 650.0).collect();
    assert_eq!(wide.len(), 2, "the wide duct was cut in two where the turn starts");
    let small = all.iter().find(|x| x.1.diameter_mm == 200.0 && (x.2.x - x.3.x).abs() < 1e-6).unwrap().0;
    // Naming the lower piece, the one the click may reach, is enough: the narrower passes under the whole run.
    let lower = wide.iter().find(|x| x.2.y.min(x.3.y) < -2500.0).unwrap().0;
    let r = s.execute("ductcross", &json!({"under": small.hex(), "over": lower.hex()})).unwrap();
    assert_eq!(r["gap"], json!([0.0, 2000.0]), "{r}");
    // Named the wrong way round, the same.
    s.execute("ductcross", &json!({"clear": [small.hex()]})).unwrap();
    let r = s.execute("ductcross", &json!({"under": lower.hex(), "over": small.hex()})).unwrap();
    assert_eq!(r["gap"], json!([0.0, 2000.0]), "{r}");
    // The one that turns away comes out from under the edge.
    let turn = all.iter().find(|x| x.1.diameter_mm == 200.0 && (x.2.y - x.3.y).abs() < 1e-6).unwrap().0;
    let r = s.execute("ductcross", &json!({"under": turn.hex(), "over": lower.hex(), "clearance": 30})).unwrap();
    let hi = r["gap"][1].as_f64().unwrap();
    assert!((hi - 355.0).abs() < 1e-6, "{r}");
}

#[test]
fn a_height_given_to_a_run_makes_the_step_between_runs_at_other_levels_and_the_lower_of_two_crossing_ducts_goes_under() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
    // Two joined runs of the supply, the second 250 mm higher than the first; a terminal at its end.
    let a = s.execute("ductadd", &json!({"points": [[800, -300], [3000, -300]], "diameter": 200, "air": "supply", "altitude": 2.5})).unwrap();
    let b = s.execute("ductadd", &json!({"points": [[3000, -300], [6000, -300]], "diameter": 200, "air": "supply", "altitude": 2.75})).unwrap();
    s.execute("airterminaladd", &json!({"at": [6000, -300], "flow": 200, "air": "supply"})).unwrap();
    // A duct that crosses the second one, lower than it, and one at the same level as it.
    let low = s.execute("ductadd", &json!({"points": [[4500, -2000], [4500, 1500]], "diameter": 200, "altitude": 2.0})).unwrap();
    let same = s.execute("ductadd", &json!({"points": [[5300, -2000], [5300, 1500]], "diameter": 200, "altitude": 2.75})).unwrap();
    let p = |s: &Session, h: &Value| cadcraft_doc::duct_of(s.doc().unwrap().entity(hd(&h["handles"][0])).unwrap()).unwrap();
    assert_eq!((p(&s, &a).level_mm, p(&s, &b).level_mm), (Some(2500.0), Some(2750.0)));
    let out = s.execute("ductsize", &json!({})).unwrap();
    assert!(out["stepWarnings"].as_array().unwrap().is_empty(), "{out}");
    let (pa, pb) = (p(&s, &a), p(&s, &b));
    assert!(pa.steps.is_empty(), "the first run is where the unit leaves it");
    assert_eq!(pb.steps.len(), 1, "{:?}", pb.steps);
    assert_eq!((pb.steps[0].at_mm, pb.steps[0].shift_mm), (0.0, 250.0), "up 250 mm at the start of the second run");
    // The altitude is written on the label.
    let labels = |s: &Session, h: &Value| -> Vec<String> {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(hd(&h["handles"][0])).unwrap().kind else { return Vec::new() };
        d.block(&i.block)
            .unwrap()
            .entities
            .iter()
            .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None })
            .collect()
    };
    assert!(labels(&s, &b).iter().any(|t| t.contains("Ai:2.75")), "{:?}", labels(&s, &b));
    assert!(labels(&s, &b).iter().any(|t| t == "+250 \u{b7} 45\u{b0}"), "the step is written: {:?}", labels(&s, &b));
    // The lower duct passes under where it crosses; the one at the same level is left.
    assert_eq!(out["autoCrossed"], 1, "{out}");
    assert_eq!(p(&s, &low).gaps_mm.len(), 1);
    assert!(p(&s, &same).gaps_mm.is_empty() && p(&s, &b).gaps_mm.is_empty());
    // A run too short for its step is named. The altitude can be given back to its zone.
    s.execute("ductedit", &json!({"handle": b["handles"][0], "altitude": null})).unwrap();
    assert_eq!(p(&s, &b).level_mm, None);
    assert!(s.execute("ductedit", &json!({"handle": a["handles"][0], "altitude": "high"})).is_err());
}

#[test]
fn duct_grips_stretch_an_end_move_the_run_and_drag_the_runs_that_meet_there() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "diameter": 315})).unwrap();
    let hs: Vec<Handle> = r["handles"].as_array().unwrap().iter().map(hd).collect();
    let ends = |s: &Session, h: Handle| s.doc().unwrap().duct_ends(h).map(|(p, a, b)| (p.length, a, b)).unwrap();
    let grips = s.grips_of(hs[0]).unwrap_or_default();
    assert_eq!(grips.len(), 4, "grips_of gives the duct's two ends, its middle and its label, as the drawing does");
    let d = s.doc().unwrap();
    assert_eq!(d.entity_grips(d.entity(hs[0]).unwrap()).len(), 4);
    // Select both runs, drag the shared corner: both follow.
    s.set_selection(hs.clone());
    s.grip_edit(hs[0], 2, cadcraft_geom::Vec2::new(5000.0, 500.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    let (l0, _, b0) = ends(&s, hs[0]);
    let (_, a1, _) = ends(&s, hs[1]);
    assert!(b0.dist(cadcraft_geom::Vec2::new(5000.0, 500.0)) < 1e-6);
    assert!(a1.dist(cadcraft_geom::Vec2::new(5000.0, 500.0)) < 1e-6);
    assert!((l0 - 5000.0f64.hypot(500.0)).abs() < 1e-6);
    // The middle grip moves the whole run.
    s.set_selection(hs[..1].to_vec());
    let (_, a, b) = ends(&s, hs[0]);
    s.grip_edit(hs[0], 1, a.mid(b) + cadcraft_geom::Vec2::new(0.0, 100.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    let (_, a2, b2) = ends(&s, hs[0]);
    assert!((a2.y - a.y - 100.0).abs() < 1e-6 && (b2.y - b.y - 100.0).abs() < 1e-6);
    // Dragging an end onto the other end is refused.
    assert!(s.grip_edit(hs[0], 0, b2, cadcraft_engine::grips::GripMode::Stretch).is_err());
}

#[test]
fn the_sizing_counts_the_loss_of_the_reducer_from_the_units_orifice_to_the_duct() {
    let pressure = |sizes: Value| {
        let mut s = metric();
        let u = s.execute("ahuadd", &json!({"at": [0, 0], "type": "supplyUnit"})).unwrap();
        s.execute("ahuedit", &json!({"handle": u["handle"], "portSizes": sizes})).unwrap();
        s.execute("ductadd", &json!({"points": [[1300, 0], [6000, 0]], "air": "supply"})).unwrap();
        s.execute("airterminaladd", &json!({"at": [6000, 0], "flow": 300, "air": "supply"})).unwrap();
        let r = s.execute("ductsize", &json!({})).unwrap();
        r["networks"][0]["requiredPressure"].as_f64().unwrap()
    };
    let (none, wide) = (pressure(json!([null, null])), pressure(json!([null, "800x400"])));
    assert!(wide > none, "the reducer adds its loss: {wide} against {none}");
}

/// The supply drawn first, 80 mm up, then the extract over it on the same route, 900 mm up, both from the stacked
/// collars of a vertical unit to a riser each (as on a roof plan): each keeps its own air direction, whichever was drawn first.
fn superposed_roof(supply_first: bool) -> (Session, Vec<Handle>, Vec<Handle>) {
    let mut s = metric();
    let u = s.execute("ahuadd", &json!({"at": [0, 0], "type": "vertical"})).unwrap();
    let tip = ahu_of(s.doc().unwrap().entity(hd(&u["handle"])).unwrap()).unwrap().port_tips()[2].0;
    let p = tip.x;
    s.execute("riseradd", &json!({"at": [5000, 3400], "width": 800, "depth": 600, "air": "supply", "incomingFlow": 7000})).unwrap();
    s.execute("riseradd", &json!({"at": [7500, 3400], "width": 800, "depth": 600, "air": "extract", "incomingFlow": 7000})).unwrap();
    let mut supply = Vec::new();
    let mut extract = Vec::new();
    let mut add_supply = |s: &mut Session| {
        for pts in [json!([[p, 0], [5000, 0]]), json!([[5000, 0], [5000, 3100]])] {
            supply.push(hd(&s.execute("ductadd", &json!({"points": pts, "altitude": 0.08})).unwrap()["handles"][0]));
        }
    };
    let mut add_extract = |s: &mut Session| {
        for pts in [json!([[p, 0], [5000, 0]]), json!([[5000, 0], [7500, 0]]), json!([[7500, 0], [7500, 3100]])] {
            extract.push(hd(&s.execute("ductadd", &json!({"points": pts, "altitude": 0.9})).unwrap()["handles"][0]));
        }
    };
    if supply_first {
        add_supply(&mut s);
        s.execute("ductsize", &json!({})).unwrap();
        add_extract(&mut s);
    } else {
        add_extract(&mut s);
        s.execute("ductsize", &json!({})).unwrap();
        add_supply(&mut s);
    }
    s.execute("ductsize", &json!({})).unwrap();
    (s, supply, extract)
}

#[test]
fn two_ducts_one_over_the_other_from_stacked_collars_keep_their_air_whichever_was_drawn_first() {
    for supply_first in [true, false] {
        let (s, supply, extract) = superposed_roof(supply_first);
        let air = |h: &Handle| duct_of(s.doc().unwrap().entity(*h).unwrap()).unwrap().air;
        assert!(
            supply.iter().all(|h| air(h) == cadcraft_doc::AirDirection::Supply),
            "supply first {supply_first}: {:?}",
            supply.iter().map(air).collect::<Vec<_>>()
        );
        assert!(
            extract.iter().all(|h| air(h) == cadcraft_doc::AirDirection::Extract),
            "supply first {supply_first}: {:?}",
            extract.iter().map(air).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_duct_keeps_the_air_direction_a_sizing_gave_it_when_a_later_edit_leaves_both_readings_possible() {
    let (mut s, supply, extract) = superposed_roof(true);
    let air = |s: &Session, h: &Handle| duct_of(s.doc().unwrap().entity(*h).unwrap()).unwrap().air;
    // The middle run of the extract is brought down to the altitude of the supply: at the junction both are at one
    // altitude, and either reading reaches a riser. The directions stay as they were found.
    s.execute("ductedit", &json!({"handle": extract[1].hex(), "altitude": 0.08})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    assert!(supply.iter().all(|h| air(&s, h) == cadcraft_doc::AirDirection::Supply), "{:?}", supply.iter().map(|h| air(&s, h)).collect::<Vec<_>>());
    assert!(
        extract.iter().all(|h| air(&s, h) == cadcraft_doc::AirDirection::Extract),
        "{:?}",
        extract.iter().map(|h| air(&s, h)).collect::<Vec<_>>()
    );
}

#[test]
fn a_step_is_drawn_on_the_straight_part_of_its_run_and_not_over_the_bend_at_its_end() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0], "type": "supplyUnit"})).unwrap();
    s.execute("riseradd", &json!({"at": [4000, 3600], "width": 800, "depth": 600, "air": "supply", "incomingFlow": 3000})).unwrap();
    // A run along, then up to the riser: 2.7 m up, 0.8 m lower than the run before it, turning 90° at the corner.
    s.execute("ductadd", &json!({"points": [[1300, 0], [4000, 0]], "air": "supply", "altitude": 0.9})).unwrap();
    let up = s.execute("ductadd", &json!({"points": [[4000, 0], [4000, 3300]], "air": "supply", "altitude": 0.08})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(hd(&up["handles"][0])).unwrap()).unwrap();
    let length_mm = p.length * p.units.mm_per_unit;
    let step = p.steps.first().expect("a step to the lower level");
    assert!(p.trim_start_mm > 0.0, "the run leaves the corner by a bend: {}", p.trim_start_mm);
    assert!(
        step.at_mm >= p.trim_start_mm - 1e-6 && step.at_mm + step.shift_mm.abs() <= length_mm - p.trim_end_mm + 1e-6,
        "the two elbows of the step ({:.0} to {:.0}) are on the straight part ({:.0} to {:.0})",
        step.at_mm,
        step.at_mm + step.shift_mm.abs(),
        p.trim_start_mm,
        length_mm - p.trim_end_mm
    );
}

#[test]
fn a_riser_with_a_part_for_another_floor_says_it_at_the_lower_end_and_its_section_can_be_typed() {
    use cadcraft_doc::riser_of;
    let mut s = metric();
    let r = s
        .execute(
            "riseradd",
            &json!({"at": [0, 0], "width": 800, "depth": 600, "air": "extract", "direction": "up", "incomingFlow": 660, "flow": 2620, "size": 400}),
        )
        .unwrap();
    let h = hd(&r["handle"]);
    let texts = |s: &Session| -> Vec<String> {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a block reference") };
        d.block(&i.block)
            .unwrap()
            .entities
            .iter()
            .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None })
            .collect()
    };
    assert_eq!(texts(&s).len(), 2, "{:?}", texts(&s));
    s.execute("riseredit", &json!({"handle": h.hex(), "incomingSize": "250"})).unwrap();
    assert!(texts(&s).iter().any(|t| t.ends_with("Ø250-660 m³/h")), "{:?}", texts(&s));
    assert_eq!(riser_of(s.doc().unwrap().entity(h).unwrap()).unwrap().incoming_size.map(|x| x.width_mm()), Some(250.0));
    s.execute("riseredit", &json!({"handle": h.hex(), "incomingSize": null})).unwrap();
    assert!(riser_of(s.doc().unwrap().entity(h).unwrap()).unwrap().incoming_size.is_none());
    assert!(s.execute("riseredit", &json!({"handle": h.hex(), "incomingSize": "huge"})).is_err());
}

#[test]
fn the_elbows_are_drawn_when_the_runs_are_laid_and_follow_a_move_without_sizing() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [3000, 0], [3000, 3000], [6000, 3000]], "diameter": 200})).unwrap();
    let ducts = |s: &Session| -> Vec<(Handle, cadcraft_doc::DuctParams)> {
        s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).map(|p| (e.handle, p))).collect()
    };
    let elbows = |s: &Session| ducts(s).iter().filter(|(_, p)| p.elbow.is_some()).count();
    assert_eq!(ducts(&s).len(), 3);
    assert_eq!(elbows(&s), 2, "two bends, two elbows, with no sizing");
    // Moving the last run away takes its elbow off.
    let last = ducts(&s).iter().find(|(_, p)| p.trim_end_mm == 0.0 && p.trim_start_mm > 0.0).map(|(h, _)| *h).expect("the last run");
    s.execute("move", &json!({"handles": [last.hex()], "from": [0, 0], "to": [0, 2000]})).unwrap();
    assert_eq!(elbows(&s), 1);
    // An undo brings the elbow back.
    s.execute("undo", &json!({})).ok();
    assert_eq!(elbows(&s), 2);
}

#[test]
fn the_offcut_of_a_round_length_cut_at_an_elbow_goes_on_in_the_next_run_so_the_sleeves_come_every_3_m_of_duct() {
    let mut s = metric();
    // Two runs of 2.5 m with an elbow between them: neither is long enough for a sleeve of its own, but the duct is 4.6 m long.
    s.execute("ductadd", &json!({"points": [[0, 0], [2500, 0], [2500, 2500]], "diameter": 200})).unwrap();
    let ducts: Vec<cadcraft_doc::DuctParams> = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).collect();
    assert_eq!(ducts.len(), 2);
    assert_eq!(ducts.iter().map(|p| p.sleeve_count()).sum::<usize>(), 1, "one sleeve, in the second run");
    let used: Vec<f64> = ducts.iter().map(|p| p.piece_used_mm).collect();
    assert!(used.iter().any(|u| *u > 2000.0) && used.contains(&0.0), "the first run's offcut goes on in the second: {used:?}");
}

#[test]
fn a_rectangular_run_counts_its_pieces_from_its_own_start() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [2000, 0], [2000, 2000]], "width": 400, "height": 250})).unwrap();
    let ducts: Vec<cadcraft_doc::DuctParams> = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).collect();
    assert_eq!(ducts.len(), 2);
    assert!(ducts.iter().all(|p| p.piece_used_mm == 0.0), "no offcut goes on in a rectangular run");
}

#[test]
fn a_drawing_made_before_the_offcut_rule_is_redrawn_when_opened() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [2500, 0], [2500, 2500]], "diameter": 200})).unwrap();
    // As an older version saved it: every run counts its 3 m from its own start.
    let runs: Vec<(Handle, cadcraft_doc::DuctParams)> = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).map(|p| (e.handle, p))).collect();
    for (h, p) in runs {
        let p = cadcraft_doc::DuctParams { piece_used_mm: 0.0, piece_from_end: false, ..p };
        s.doc_mut().unwrap().regenerate_duct(h, &p).unwrap();
    }
    assert_eq!(s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).map(|p| p.sleeve_count()).sum::<usize>(), 0);
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |bytes, name| cadcraft_io::read(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let bytes = cadcraft_io::write(s.doc().unwrap(), "plan.dxf").unwrap();
    let mut s = Session::new();
    s.execute("open", &json!({ "data": cadcraft_engine::cmd::file::base64_encode(&bytes), "name": "plan.dxf" })).unwrap();
    let sleeves: usize = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).map(|p| p.sleeve_count()).sum();
    assert_eq!(sleeves, 1, "the sleeve the offcut gives is there when the drawing is opened");
}

#[test]
fn a_duct_is_insulated_outside_or_inside_with_a_thickness_at_creation_and_by_edit() {
    let mut s = metric();
    let r =
        s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "diameter": 250, "insulation": "outside", "insulationThickness": 40})).unwrap();
    let h = Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
    let ins = |s: &Session| duct_of(s.doc().unwrap().entity(h).unwrap()).unwrap().insulation.map(|i| (i.side.name(), i.thickness_mm));
    assert_eq!(ins(&s), Some(("Outside", 40.0)));
    // The side alone keeps the thickness; a thickness alone changes it; "none" takes it off.
    s.execute("ductedit", &json!({"handle": r["handles"][0], "insulation": "inside"})).unwrap();
    assert_eq!(ins(&s), Some(("Inside", 40.0)));
    s.execute("ductedit", &json!({"handle": r["handles"][0], "insulationThickness": 25})).unwrap();
    assert_eq!(ins(&s), Some(("Inside", 25.0)));
    s.execute("ductedit", &json!({"handle": r["handles"][0], "insulation": "none"})).unwrap();
    assert_eq!(ins(&s), None);
    // A side that is neither, a thickness that is out of range or a lining that closes the duct is refused, and nothing changes.
    for bad in [
        json!({"insulation": "around"}),
        json!({"insulation": "outside", "insulationThickness": 1}),
        json!({"insulation": "inside", "insulationThickness": 150}),
    ] {
        let mut p = bad.clone();
        p["handle"] = r["handles"][0].clone();
        assert!(s.execute("ductedit", &p).is_err(), "{bad}");
    }
    assert_eq!(ins(&s), None);
    // The takeoff counts it.
    s.execute("ductedit", &json!({"handle": r["handles"][0], "insulation": "outside"})).unwrap();
    let t = s.execute("hvactakeoff", &json!({"level": "R+1"})).unwrap();
    assert!(t.to_string().contains("ductInsulation"), "{t}");
}

#[test]
fn a_flow_typed_on_a_unit_or_on_a_run_is_kept_by_sizing_and_auto_gives_it_back() {
    let mut s = metric();
    let (unit, trunk) = network(&mut s);
    let h = hd(&unit["handle"]);
    let flow = |s: &Session| ahu_of(s.doc().unwrap().entity(h).unwrap()).unwrap().flow_m3h;
    let trunk0 = hd(&trunk["handles"][0]);
    let trunk_flow = |s: &Session| duct_of(s.doc().unwrap().entity(trunk0).unwrap()).unwrap().flow_m3h;
    // The terminals add up to 500 m³/h; 800 typed on the unit is the flow of the run that leaves it, and of the unit.
    s.execute("ahuedit", &json!({"handle": unit["handle"], "flow": 800})).unwrap();
    let out = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(out["networks"][0]["totalFlow"].as_f64(), Some(800.0), "{out}");
    assert_eq!((flow(&s), trunk_flow(&s)), (Some(800.0), Some(800.0)));
    let again = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(again["networks"][0]["totalFlow"].as_f64(), Some(800.0), "sizing twice keeps it");
    // Auto: the terminals decide again.
    s.execute("ahuedit", &json!({"handle": unit["handle"], "flow": "auto"})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    assert_eq!((flow(&s), trunk_flow(&s)), (Some(500.0), Some(500.0)));
    // A flow typed on a run: the branch up (200 m³/h from its terminal) carries 350, and the run above it takes it in.
    let branch = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| duct_of(e).map(|p| (e.handle, p)))
        .find(|(_, p)| (p.length - 3000.0).abs() < 1e-6 && p.flow_m3h == Some(200.0))
        .map(|(h, _)| h)
        .expect("the branch");
    s.execute("ductedit", &json!({"handle": branch.hex(), "flow": 350})).unwrap();
    let out = s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(out["networks"][0]["totalFlow"].as_f64(), Some(650.0), "300 + the 350 typed: {out}");
    let b = duct_of(s.doc().unwrap().entity(branch).unwrap()).unwrap();
    assert_eq!((b.flow_m3h, b.flow_set), (Some(350.0), true));
    s.execute("ductedit", &json!({"handle": branch.hex(), "flow": "auto"})).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    assert_eq!(duct_of(s.doc().unwrap().entity(branch).unwrap()).unwrap().flow_m3h, Some(200.0));
    // Bad flows are refused.
    for bad in [json!({"flow": -5}), json!({"flow": 1.0e12}), json!({"flow": "lots"})] {
        let mut p = bad.clone();
        p["handle"] = unit["handle"].clone();
        assert!(s.execute("ahuedit", &p).is_err(), "{bad}");
        p["handle"] = trunk["handles"][0].clone();
        assert!(s.execute("ductedit", &p).is_err(), "{bad}");
    }
}

#[test]
fn several_round_ducts_become_rectangular_by_a_side_typed_or_by_the_shape_and_back() {
    use cadcraft_doc::DuctShape;
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "diameter": 200})).unwrap();
    let hs: Vec<Value> = r["handles"].as_array().unwrap().clone();
    assert_eq!(hs.len(), 3);
    let get = |s: &Session, h: &Value| duct_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap();
    // A width alone, on all three: rectangular, that wide, as high as the diameter was.
    s.execute("ductedit", &json!({"handles": hs, "width": 400})).unwrap();
    for h in &hs {
        let p = get(&s, h);
        assert_eq!((p.shape, p.width_mm, p.height_mm, p.imposed), (DuctShape::Rectangular, 400.0, 200.0, true));
    }
    // A height alone keeps the width.
    s.execute("ductedit", &json!({"handles": hs, "height": 300})).unwrap();
    assert!(hs.iter().all(|h| {
        let p = get(&s, h);
        (p.width_mm, p.height_mm) == (400.0, 300.0)
    }));
    // Back to round, then rectangular by the shape: the diameter wide, three quarters of it high to 50 mm.
    s.execute("ductedit", &json!({"handles": hs, "shape": "round"})).unwrap();
    assert!(hs.iter().all(|h| get(&s, h).shape == DuctShape::Round));
    let d = get(&s, &hs[0]).diameter_mm;
    s.execute("ductedit", &json!({"handles": hs, "shape": "rectangular"})).unwrap();
    for h in &hs {
        let p = get(&s, h);
        assert_eq!((p.shape, p.width_mm), (DuctShape::Rectangular, d));
        assert_eq!(p.height_mm, ((d * 0.75 / 50.0).round() * 50.0).max(100.0));
    }
    // Bad input is refused, and nothing changes.
    for bad in [json!({"shape": "oval"}), json!({"width": -5}), json!({"height": 1.0e9})] {
        let mut p = bad.clone();
        p["handles"] = json!(hs);
        assert!(s.execute("ductedit", &p).is_err(), "{bad}");
    }
    assert!(hs.iter().all(|h| get(&s, h).shape == DuctShape::Rectangular));
}

#[test]
fn the_elbow_follows_a_change_of_size_and_the_passage_from_round_to_rectangular_by_a_command() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "diameter": 200})).unwrap();
    let radius = |s: &Session| s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).find_map(|p| p.elbow.map(|e| e.radius_mm));
    assert_eq!(radius(&s), Some(200.0));
    s.execute("ductedit", &json!({"handles": r["handles"], "diameter": 315})).unwrap();
    assert_eq!(radius(&s), Some(315.0), "the new diameter");
    s.execute("ductedit", &json!({"handles": r["handles"], "shape": "rectangular"})).unwrap();
    // The runs are 315 wide (and 250 high) now: the elbow is that wide.
    assert_eq!(radius(&s), Some(315.0));
    s.execute("ductedit", &json!({"handles": r["handles"], "width": 600})).unwrap();
    assert_eq!(radius(&s), Some(600.0), "the width of the rectangular run");
    s.execute("ductedit", &json!({"handles": r["handles"], "shape": "round"})).unwrap();
    assert!(radius(&s).is_some_and(|r| r > 0.0 && r < 600.0), "{:?}", radius(&s));
}

#[test]
fn the_reducer_is_drawn_by_the_commands_that_lay_and_resize_the_runs() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [8000, 0]], "diameter": 200})).unwrap();
    let reducers = |s: &Session| s.doc().unwrap().model.iter().filter_map(|e| duct_of(e)).filter_map(|p| p.reducer).collect::<Vec<_>>();
    assert!(reducers(&s).is_empty(), "same size");
    let last = r["handles"].as_array().unwrap().last().unwrap().clone();
    s.execute("ductedit", &json!({"handles": [last], "diameter": 315})).unwrap();
    assert_eq!(reducers(&s).iter().map(|r| r.from_mm).collect::<Vec<_>>(), vec![200.0], "a cone from the first run, as soon as the run is resized");
    s.execute("ductedit", &json!({"handles": r["handles"], "diameter": 315})).unwrap();
    assert!(reducers(&s).is_empty(), "equal again");
    s.execute("ductedit", &json!({"handles": r["handles"], "shape": "rectangular", "width": 500, "height": 300})).unwrap();
    assert!(reducers(&s).is_empty());
    s.execute("ductedit", &json!({"handles": [last], "width": 800})).unwrap();
    assert_eq!(reducers(&s).iter().map(|r| r.from_mm).collect::<Vec<_>>(), vec![500.0]);
}

#[test]
fn a_duct_drawn_on_a_collar_with_a_size_has_its_cone_at_once_and_follows_the_collar_when_it_is_resized() {
    let mut s = metric();
    s.execute("ahuadd", &json!({"at": [0, 0], "type": "doubleFlow"})).unwrap();
    let h = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::ahu_of(e).map(|_| e.handle)).unwrap();
    s.execute("ahuedit", &json!({"handle": h.hex(), "portSizes": [null, null, "1500x300", null]})).unwrap();
    let ahu = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::ahu_of(e).map(|a| (e.handle, a))).unwrap();
    let tip = ahu.1.port_tips()[2].0;
    let r = s.execute("ductadd", &json!({"points": [[tip.x, tip.y], [tip.x + 4000.0, tip.y]], "width": 1000, "height": 200})).unwrap();
    let reducer = |s: &Session| duct_of(s.doc().unwrap().entity(hd(&r["handles"][0])).unwrap()).unwrap().reducer.map(|r| r.from_mm);
    assert_eq!(reducer(&s), Some(1500.0), "the 1500 mm collar and the 1000 mm duct: a cone, without sizing");
    s.execute("ahuedit", &json!({"handle": ahu.0.hex(), "portSizes": [null, null, "1000x300", null]})).unwrap();
    assert_eq!(reducer(&s), Some(1000.0), "as wide as the collar now, but not as high");
    s.execute("ahuedit", &json!({"handle": ahu.0.hex(), "portSizes": [null, null, "1000x200", null]})).unwrap();
    assert_eq!(reducer(&s), None, "the size of the collar");
    s.execute("ahuedit", &json!({"handle": ahu.0.hex(), "portSizes": [null, null, "800x300", null]})).unwrap();
    assert_eq!(reducer(&s), Some(800.0));
}

#[test]
fn a_duct_laid_across_a_height_zone_is_cut_made_flat_and_given_the_zones_altitude_with_its_steps_at_once() {
    let mut s = metric();
    // A lone Ø300 duct (no unit, no terminal: sizing would leave it out), then a zone of 250 mm across it at an altitude.
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [0, 9000]], "diameter": 300})).unwrap();
    assert_eq!(r["handles"].as_array().unwrap().len(), 1);
    s.execute("zoneadd", &json!({"points": [[-1000, 3000], [1000, 3000], [1000, 6000], [-1000, 6000]], "voidHeight": 250, "altitude": 2.0})).unwrap();
    let pieces = |s: &Session| {
        let mut v: Vec<_> =
            s.doc().unwrap().model.iter().filter_map(|e| s.doc().unwrap().duct_ends(e.handle).map(|(p, a, _)| (e.handle, p, a))).collect();
        v.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));
        v
    };
    let got = pieces(&s);
    assert_eq!(got.len(), 3, "cut where it enters and leaves the zone");
    let (outer, inside) = (&got[0].1, &got[1].1);
    assert_eq!((outer.shape, outer.diameter_mm), (cadcraft_doc::DuctShape::Round, 300.0), "outside the zone, as it was");
    // 250 mm less the margin of 100 is 150 mm high; the same air section as Ø300 (70 686 mm²) is 500 mm wide (471 rounded up to 50).
    assert_eq!((inside.shape, inside.height_mm, inside.width_mm), (cadcraft_doc::DuctShape::Rectangular, 150.0, 500.0), "{inside:?}");
    assert_eq!(inside.bottom_mm, Some(2000.0), "the altitude of the zone's underside");
    assert!(inside.steps.is_empty() && got[2].1.steps.is_empty(), "the outer pieces have no altitude: no step yet");
    // Give the two outer pieces an altitude of 2.70 m: the steps down into the zone and up out of it are drawn at once.
    s.execute("ductedit", &json!({"handles": [got[0].0.hex(), got[2].0.hex()], "altitude": 2.7})).unwrap();
    let got = pieces(&s);
    assert!(got[1].1.steps.iter().any(|st| (st.shift_mm - 700.0).abs() < 1.0 || (st.shift_mm + 700.0).abs() < 1.0), "{:?}", got[1].1.steps);
    assert!(got[2].1.steps.iter().any(|st| (st.shift_mm.abs() - 700.0).abs() < 1.0), "{:?}", got[2].1.steps);
    // A typed round section does not stay under the beam: Ø355 laid in the zone becomes flat as well.
    let typed = s.execute("ductadd", &json!({"points": [[600, 3500], [600, 5500]], "diameter": 355})).unwrap();
    let p = duct_of(s.doc().unwrap().entity(hd(&typed["handles"][0])).unwrap()).unwrap();
    // Ø355 is 98 979 mm²: 150 mm high, 700 mm wide (660 rounded up to 50). It stays a section the user typed.
    assert_eq!((p.shape, p.height_mm, p.width_mm, p.imposed), (cadcraft_doc::DuctShape::Rectangular, 150.0, 700.0, true), "{p:?}");
}

#[test]
fn the_underside_of_a_unit_an_equipment_a_terminal_an_accessory_and_a_part_can_be_given_an_altitude_written_beside_it() {
    let mut s = metric();
    let altitude = |s: &Session, h: &Value| -> Option<f64> {
        let e = s.doc().unwrap().entity(hd(h)).unwrap();
        cadcraft_doc::ahu_of(e)
            .map(|a| a.bottom_mm)
            .or_else(|| cadcraft_doc::equipment_of(e).map(|q| q.bottom_mm))
            .or_else(|| cadcraft_doc::air_terminal_of(e).map(|t| t.bottom_mm))
            .or_else(|| cadcraft_doc::accessory_of(e).map(|a| a.bottom_mm))
            .or_else(|| cadcraft_doc::part_of(e).map(|p| p.bottom_mm))
            .unwrap()
    };
    let ahu = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap()["handle"].clone();
    let equip = s.execute("equipmentadd", &json!({"at": [0, 3000], "kind": "ducted"})).unwrap()["handle"].clone();
    let term = s.execute("airterminaladd", &json!({"at": [3000, 0], "flow": 200})).unwrap()["handles"][0].clone();
    s.execute("ductadd", &json!({"points": [[500, 0], [2500, 0]]})).unwrap();
    s.execute("ductaccessoryadd", &json!({"at": [1500, 0], "type": "damper"})).unwrap();
    let acc = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::accessory_of(e).is_some()).map(|e| json!(e.handle.hex())).unwrap();
    let part = s.execute("pipepartadd", &json!({"at": [6000, 0], "model": "Balancing valve (TA)"})).unwrap()["handle"].clone();
    for (cmd, h) in [("ahuedit", &ahu), ("equipmentedit", &equip), ("airterminaledit", &term), ("ductaccessoryedit", &acc), ("pipepartedit", &part)] {
        s.execute(cmd, &json!({"handle": h, "altitude": null})).unwrap();
        assert_eq!(altitude(&s, h), None, "{cmd}");
        s.execute(cmd, &json!({"handle": h, "altitude": 2.5})).unwrap();
        assert_eq!(altitude(&s, h), Some(2500.0), "{cmd}");
        assert!(s.execute(cmd, &json!({"handle": h, "altitude": "high"})).is_err(), "{cmd}");
        s.execute(cmd, &json!({"handle": h, "altitude": null})).unwrap();
        assert_eq!(altitude(&s, h), None, "{cmd}: null gives it back");
        s.execute(cmd, &json!({"handle": h, "altitude": 3.1})).unwrap();
    }
    // The altitude is written beside the element ("Ai:3.10"), on its label or spec block.
    let texts = |h: &Value| -> Vec<String> {
        let d = s.doc().unwrap();
        let e = d.entity(hd(h)).unwrap();
        let EntityKind::Insert(i) = &e.kind else { return Vec::new() };
        d.blocks
            .get(&i.block)
            .map(|b| b.entities.iter().filter_map(|x| if let EntityKind::Text(t) = &x.kind { Some(t.value.clone()) } else { None }).collect())
            .unwrap_or_default()
    };
    for (name, h) in [("ahu", &ahu), ("equipment", &equip), ("terminal", &term), ("accessory", &acc), ("part", &part)] {
        assert!(texts(h).iter().any(|t| t.contains("Ai:3.10")), "{name}: {:?}", texts(h));
    }
}

#[test]
fn new_equipment_units_and_terminals_start_at_the_altitudes_asked_and_they_can_be_changed() {
    let mut s = metric();
    let altitude = |s: &Session, h: &Value| -> Option<f64> {
        let e = s.doc().unwrap().entity(hd(h)).unwrap();
        cadcraft_doc::equipment_of(e)
            .map(|q| q.bottom_mm)
            .or_else(|| cadcraft_doc::ahu_of(e).map(|a| a.bottom_mm))
            .or_else(|| cadcraft_doc::air_terminal_of(e).map(|t| t.bottom_mm))
            .unwrap()
    };
    // Equipment: cassette 2.5 m, wall unit 2 m, ceiling unit 2 m, ducted 2.7 m, console 0 m; the ones that stand outdoors have none.
    for (kind, mm) in [
        ("cassette", Some(2500.0)),
        ("wallUnit", Some(2000.0)),
        ("ceilingUnit", Some(2000.0)),
        ("ducted", Some(2700.0)),
        ("floorUnit", Some(0.0)),
        ("chiller", None),
    ] {
        let r = s.execute("equipmentadd", &json!({"at": [0, 0], "kind": kind})).unwrap();
        assert_eq!(altitude(&s, &r["handle"]), mm, "{kind}");
    }
    // Changed when it is asked for, at the placing or later.
    let r = s.execute("equipmentadd", &json!({"at": [0, 0], "kind": "cassette", "altitude": 3.0})).unwrap();
    assert_eq!(altitude(&s, &r["handle"]), Some(3000.0));
    s.execute("equipmentedit", &json!({"handle": r["handle"], "altitude": null})).unwrap();
    assert_eq!(altitude(&s, &r["handle"]), None);
    // Another model of the same kind keeps the altitude it was given.
    s.execute("equipmentedit", &json!({"handle": r["handle"], "altitude": 2.2})).unwrap();
    s.execute("equipmentedit", &json!({"handle": r["handle"], "capacityKw": 5})).unwrap();
    assert_eq!(altitude(&s, &r["handle"]), Some(2200.0));
    // A horizontal double-flow unit hangs at 2.70 m, the other units have none.
    let dbl = s.execute("ahuadd", &json!({"at": [0, 5000], "type": "doubleFlow"})).unwrap();
    let sup = s.execute("ahuadd", &json!({"at": [0, 9000], "type": "supplyUnit"})).unwrap();
    let own = s.execute("ahuadd", &json!({"at": [0, 12000], "type": "doubleFlow", "altitude": 3.4})).unwrap();
    assert_eq!((altitude(&s, &dbl["handle"]), altitude(&s, &sup["handle"]), altitude(&s, &own["handle"])), (Some(2700.0), None, Some(3400.0)));
    // Every terminal, grille or diffuser, is at 2.50 m.
    let t = s.execute("airterminaladd", &json!({"at": [3000, 0], "flow": 200})).unwrap();
    let g = s.execute("airterminaladd", &json!({"at": [4000, 0], "flow": 200, "type": "grille"})).unwrap();
    let o = s.execute("airterminaladd", &json!({"at": [5000, 0], "flow": 200, "altitude": 2.9})).unwrap();
    assert_eq!(
        (altitude(&s, &t["handles"][0]), altitude(&s, &g["handles"][0]), altitude(&s, &o["handles"][0])),
        (Some(2500.0), Some(2500.0), Some(2900.0))
    );
}

#[test]
fn ductconnect_gives_a_rigid_collar_with_the_cone_of_a_reduction_where_the_trunk_is_wider_than_the_flexible() {
    let mut s = metric();
    // A rigid Ø315 trunk along x and a terminal with a narrower neck two metres away from it.
    s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]], "diameter": 315})).unwrap();
    let t = s.execute("airterminaladd", &json!({"at": [3000, 2000], "flow": 150})).unwrap();
    let neck = cadcraft_doc::air_terminal_of(s.doc().unwrap().entity(hd(&t["handles"][0])).unwrap()).unwrap().model.neck_mm;
    let r = s.execute("ductconnect", &json!({})).unwrap();
    let created: Vec<Handle> = r["created"].as_array().unwrap().iter().map(hd).collect();
    assert_eq!(created.len(), 2, "a rigid collar and the flexible duct: {r}");
    let (collar, flex) =
        (duct_of(s.doc().unwrap().entity(created[0]).unwrap()).unwrap(), duct_of(s.doc().unwrap().entity(created[1]).unwrap()).unwrap());
    assert!(!collar.flexible && flex.flexible);
    assert_eq!((collar.diameter_mm, flex.diameter_mm), (neck, neck), "both as wide as the neck");
    // The collar starts on the axis of the trunk: the cone is on it, from the trunk's width, at once.
    assert_eq!(collar.reducer.map(|r| (r.from_mm, r.at_end)), Some((315.0, false)), "{collar:?}");
    assert!(flex.reducer.is_none(), "a flexible duct takes no cone");
    // The flexible goes on from the end of the collar to the terminal, in line with it.
    let ends = |h: Handle| s.doc().unwrap().duct_ends(h).map(|(_, a, b)| (a, b)).unwrap();
    assert!(ends(created[0]).1.dist(ends(created[1]).0) < 1e-6 && ends(created[1]).1.dist(cadcraft_geom::Vec2::new(3000.0, 2000.0)) < 1e-6);
    // A terminal too near the trunk for a collar gets the flexible duct alone, as before; a neck as wide as the trunk needs no cone.
    let t2 = s.execute("airterminaladd", &json!({"at": [5000, 300], "flow": 150})).unwrap();
    let near = s.execute("ductconnect", &json!({"terminals": t2["handles"]})).unwrap();
    assert_eq!(near["created"].as_array().unwrap().len(), 1, "{near}");
}

#[test]
fn an_extract_terminal_is_a_d125_unless_another_size_is_named() {
    let mut s = metric();
    let neck = |s: &Session, r: &Value| cadcraft_doc::air_terminal_of(s.doc().unwrap().entity(hd(&r["handles"][0])).unwrap()).unwrap().model;
    // A small flow would have taken the smallest model: the extract ones start at Ø125.
    let small = s.execute("airterminaladd", &json!({"at": [0, 0], "flow": 30, "air": "extract"})).unwrap();
    assert_eq!((neck(&s, &small).kind, neck(&s, &small).neck_mm), (cadcraft_doc::TerminalKind::Extract, 125.0), "{:?}", neck(&s, &small));
    // A bigger flow takes the next size that carries it; another size can be named.
    let big = s.execute("airterminaladd", &json!({"at": [1000, 0], "flow": 120, "air": "extract"})).unwrap();
    assert!(neck(&s, &big).neck_mm >= 125.0 && neck(&s, &big).max_flow_m3h >= 120.0);
    let named = s.execute("airterminaladd", &json!({"at": [2000, 0], "flow": 30, "air": "extract", "model": "EX100"})).unwrap();
    assert_eq!(neck(&s, &named).neck_mm, 100.0);
    // Supply terminals are as before: the smallest that carries the flow.
    let supply = s.execute("airterminaladd", &json!({"at": [3000, 0], "flow": 30})).unwrap();
    assert!(neck(&s, &supply).max_flow_m3h >= 30.0);
}

#[test]
fn a_building_section_shows_the_terminals_ducts_units_and_equipment_the_line_crosses_at_their_altitudes() {
    let mut s = metric();
    // Along x at y = 500: a double-flow unit (2.70 m), a duct across the line (typed at 2.60 m, Ø250), a diffuser (2.50 m) and a cassette (2.50 m).
    s.execute("ahuadd", &json!({"at": [-2000, 500], "type": "doubleFlow", "height": 1200})).unwrap();
    s.execute("ductadd", &json!({"points": [[1000, -500], [1000, 1500]], "diameter": 250, "altitude": 2.6})).unwrap();
    s.execute("airterminaladd", &json!({"at": [3000, 500], "flow": 150})).unwrap();
    s.execute("equipmentadd", &json!({"at": [5000, 500], "kind": "cassette"})).unwrap();
    // One that is off the line is not drawn.
    s.execute("airterminaladd", &json!({"at": [3000, 4000], "flow": 150})).unwrap();
    let r = s.execute("sectionadd", &json!({"a": [-4000, 500], "b": [7000, 500], "name": "H"})).unwrap();
    assert_eq!((r["ducts"].as_u64(), r["terminals"].as_u64(), r["equipment"].as_u64()), (Some(1), Some(1), Some(2)), "{r}");
    let d = s.doc().unwrap();
    let block = d.model.iter().find_map(|e| match &e.kind {
        EntityKind::Insert(i) if e.common.layer == "A-SECT" => Some(i.block.clone()),
        _ => None,
    });
    let pieces: Vec<&EntityKind> = d.blocks.get(&block.unwrap()).unwrap().entities.iter().map(|e| &e.kind).collect();
    // The round duct across the line is a circle Ø250 whose underside is at 2.60 m: its centre at 2.725 m.
    let circle = pieces.iter().find_map(|k| if let EntityKind::Circle(c) = k { Some(c) } else { None }).expect("a circle for the duct");
    assert!((circle.radius - 125.0).abs() < 1e-6 && (circle.center.y - 2725.0).abs() < 1e-6, "{circle:?}");
    // The rectangles of the unit (from 2.70 m, 1200 high), the diffuser (from 2.50 m) and the cassette (from 2.50 m).
    let bottoms: Vec<f64> = pieces
        .iter()
        .filter_map(|k| if let EntityKind::LwPolyline(l) = k { l.vertices.iter().map(|v| v.p.y).reduce(f64::min) } else { None })
        .collect();
    for want in [2700.0, 2500.0] {
        assert!(bottoms.iter().any(|b| (b - want).abs() < 1e-6), "{want} in {bottoms:?}");
    }
    assert!(bottoms.iter().filter(|b| (**b - 2500.0).abs() < 1e-6).count() >= 2, "the diffuser and the cassette: {bottoms:?}");
}

#[test]
fn a_zone_writes_mm_after_the_height_and_a_free_note_under_it() {
    let mut s = metric();
    let z = s
        .execute("zoneadd", &json!({"points": [[0, 0], [3000, 0], [3000, 600], [0, 600]], "voidHeight": 250, "name": "P3", "note": "Sous poutre"}))
        .unwrap();
    let h = hd(&z["handle"]);
    let zone = |s: &Session| cadcraft_doc::zone_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert_eq!(zone(&s).note, "Sous poutre");
    assert_eq!(zone(&s).text(), "P3 - Hauteur disponible 250 mm");
    s.execute("zoneedit", &json!({"handle": z["handle"], "note": "Sous IPE 600"})).unwrap();
    assert_eq!(zone(&s).note, "Sous IPE 600");
    // Nothing clears it; a long one is refused.
    s.execute("zoneedit", &json!({"handle": z["handle"], "note": ""})).unwrap();
    assert_eq!(zone(&s).note, "");
    assert!(s.execute("zoneedit", &json!({"handle": z["handle"], "note": "x".repeat(300)})).is_err());
}

#[test]
fn a_duct_of_another_air_going_through_a_joint_does_not_stop_its_elbow_and_two_stacked_ducts_are_not_a_joint() {
    let mut s = metric();
    let elbow_of = |s: &Session, h: &Value| duct_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap().elbow;
    // An extract duct turns at (2000, 0) while a supply duct goes straight through that point, at another height.
    s.execute("ductadd", &json!({"points": [[0, 0], [2000, 0]], "air": "extract", "diameter": 250})).unwrap();
    let turn = s.execute("ductadd", &json!({"points": [[2000, 0], [2000, 2000]], "air": "extract", "diameter": 250})).unwrap();
    s.execute("ductadd", &json!({"points": [[1000, 0], [3000, 0]], "air": "supply", "diameter": 250, "altitude": 2.0})).unwrap();
    s.execute("ductedit", &json!({"handle": turn["handles"][0], "diameter": 250})).unwrap();
    assert!(elbow_of(&s, &turn["handles"][0]).is_some(), "the supply duct that goes through is another network");
    // Two ducts of two airs that start at the same point (the stacked outlets of a unit) are not an elbow between them.
    let sup = s.execute("ductadd", &json!({"points": [[0, 5000], [2000, 5000]], "air": "supply", "diameter": 400})).unwrap();
    let ext = s.execute("ductadd", &json!({"points": [[0, 5000], [0, 7000]], "air": "extract", "diameter": 400})).unwrap();
    assert!(elbow_of(&s, &sup["handles"][0]).is_none() && elbow_of(&s, &ext["handles"][0]).is_none());
}

#[test]
fn ductaccessoryadd_hood_covers_the_end_of_a_duct_and_goes_free_elsewhere() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [0, 4000]], "diameter": 315})).unwrap();
    let r = s.execute("ductaccessoryadd", &json!({"at": [0, 3800], "type": "hood"})).unwrap();
    assert!(r["duct"].is_string(), "{r}");
    let at = |s: &Session, r: &serde_json::Value| match &s.doc().unwrap().entity(hd(&r["handle"])).unwrap().kind {
        cadcraft_doc::EntityKind::Insert(i) => (i.insert.x, i.insert.y, i.rotation),
        _ => panic!("not a block reference"),
    };
    let (x, y, rot) = at(&s, &r);
    assert!(x.abs() < 1e-9 && (3990.0..=4000.0).contains(&y), "at the end of the duct, not where it was clicked");
    assert!((rot - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "pointing out of the duct");
    assert_eq!(accessories(&s)[0].1.diameter_mm, 315.0);

    let r = s.execute("ductaccessoryadd", &json!({"at": [5000, 5000], "type": "hood"})).unwrap();
    assert!(r["duct"].is_null(), "{r}");
    let (x, y, _) = at(&s, &r);
    assert_eq!((x, y), (5000.0, 5000.0), "free, where it was put");
}

#[test]
fn ductaccessoryedit_sets_a_hoods_size_and_air_and_moves_it_to_the_layer_of_that_air() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [0, 4000]], "diameter": 315})).unwrap();
    let r = s.execute("ductaccessoryadd", &json!({"at": [0, 3800], "type": "hood"})).unwrap();
    s.execute("ductaccessoryedit", &json!({"handle": r["handle"], "width": 500, "height": 300, "air": "fresh"})).unwrap();
    let a = &accessories(&s)[0].1;
    assert_eq!((a.diameter_mm, a.height_mm, a.air), (500.0, Some(300.0), Some(cadcraft_doc::AirDirection::Fresh)));
    let e = s.doc().unwrap().entity(hd(&r["handle"])).unwrap();
    assert_eq!(e.common.layer, a.layer(), "drawn in the colour of its air");
    s.execute("ductaccessoryedit", &json!({"handle": r["handle"], "height": 0, "air": null})).unwrap();
    let a = &accessories(&s)[0].1;
    assert_eq!((a.height_mm, a.air), (None, None));
    assert!(s.execute("ductaccessoryedit", &json!({"handle": r["handle"], "air": "steam"})).is_err());
}

#[test]
fn a_hood_set_by_hand_stops_following_its_duct_and_follows_again_when_told() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [0, 4000]], "diameter": 315})).unwrap();
    let r = s.execute("ductaccessoryadd", &json!({"at": [0, 3800], "type": "hood"})).unwrap();
    assert!(!accessories(&s)[0].1.fixed, "it follows from the start");
    s.execute("ductaccessoryedit", &json!({"handle": r["handle"], "width": 500})).unwrap();
    assert!(accessories(&s)[0].1.fixed);
    s.execute("ductaccessoryedit", &json!({"handle": r["handle"], "follow": true})).unwrap();
    let a = &accessories(&s)[0].1;
    assert!(!a.fixed && a.diameter_mm == 315.0, "back to the duct's width: {a:?}");
}

#[test]
fn a_reducers_cone_has_a_grip_at_each_corner_and_takes_any_shape_until_told_to_go_back() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [3000, 0], [6000, 0]], "diameter": 500})).unwrap();
    let last = r["handles"].as_array().unwrap().last().unwrap().clone();
    s.execute("ductedit", &json!({"handles": [last.clone()], "shape": "rectangular", "width": 900, "height": 720})).unwrap();
    let params = |s: &Session| duct_of(s.doc().unwrap().entity(hd(&last)).unwrap()).unwrap();
    let grips = |s: &Session| {
        let d = s.doc().unwrap();
        d.entity_grips(d.entity(hd(&last)).unwrap())
    };
    let before = grips(&s);
    assert_eq!(before.len(), 9, "three for the run, one for the cone's length, one at each corner of the cone, then the label's");
    // The corners are across the run from each other (near the junction: the round duct's width; at the far end: the run's).
    assert!(before[4].y > before[5].y && before[6].y > before[7].y && (before[6].y - before[7].y) > (before[4].y - before[5].y));
    // The far corner above goes on along the run: the cone gets longer on that side only.
    s.execute("grip.stretch", &json!({"handle": last.clone(), "index": 6, "to": [before[6].x + 700.0, before[6].y]})).unwrap();
    let after = grips(&s);
    assert!(after[6].x > before[6].x + 600.0 && (after[7].x - before[7].x).abs() < 1e-6, "one side only");
    assert!((after[6].y - before[6].y).abs() < 1e-6, "dragged along the run only, it stays where its side is");
    // Dragged across as well it goes where it is dragged: onto the corner of a duct that is not in line, say.
    s.execute("grip.stretch", &json!({"handle": last.clone(), "index": 7, "to": [before[7].x + 100.0, before[7].y - 150.0]})).unwrap();
    let moved = grips(&s);
    assert!((moved[7].y - (before[7].y - 150.0)).abs() < 1e-6 && (moved[7].x - (before[7].x + 100.0)).abs() < 1e-6, "{:?}", moved[7]);
    assert!((moved[6].y - before[6].y).abs() < 1e-6, "the other corners stay");
    // A corner on the junction slides along the run: the junction is slanted.
    s.execute("grip.stretch", &json!({"handle": last.clone(), "index": 5, "to": [before[5].x + 300.0, before[5].y]})).unwrap();
    assert!(grips(&s)[5].x > before[5].x + 200.0 && (grips(&s)[4].x - before[4].x).abs() < 1e-6);
    assert!(params(&s).reducer_shape.is_some());
    // It goes back to the symmetric cone when asked.
    s.execute("ductedit", &json!({"handles": [last.clone()], "coneAuto": true})).unwrap();
    assert!(params(&s).reducer_shape.is_none() && params(&s).reducer.is_some());
    assert_eq!(grips(&s).len(), 9);
}

#[test]
fn a_run_laid_over_the_end_of_another_on_the_same_line_does_not_give_that_one_a_reducer() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [3000, 0], [6000, 0]], "diameter": 500})).unwrap();
    let hs = r["handles"].as_array().unwrap().clone();
    s.execute("ductedit", &json!({"handles": [hs[1].clone()], "shape": "rectangular", "width": 900, "height": 720})).unwrap();
    let first = |s: &Session| duct_of(s.doc().unwrap().entity(hd(&hs[0])).unwrap()).unwrap().reducer;
    assert!(first(&s).is_none());
    // The wider run's start dragged back over the round one: it is no trunk the round run branches from.
    s.execute("grip.stretch", &json!({"handle": hs[1].clone(), "index": 0, "to": [2000, 0]})).unwrap();
    assert!(first(&s).is_none(), "{:?}", first(&s));
    // A run that really ends on the side of another still takes the cone from it.
    let t = s.execute("ductadd", &json!({"points": [[4000, 2000], [4000, 0]], "diameter": 200})).unwrap();
    let branch = duct_of(s.doc().unwrap().entity(hd(&t["handles"][0])).unwrap()).unwrap().reducer;
    assert!(branch.is_some_and(|b| b.from_mm > 800.0), "{branch:?}");
}

#[test]
fn tab_chooses_which_edge_of_the_duct_follows_the_points_clicked_and_the_corners_stay_joined() {
    let mut s = metric();
    let ends = |s: &Session| -> Vec<(cadcraft_geom::Vec2, cadcraft_geom::Vec2)> {
        let d = s.doc().unwrap();
        d.model.iter().filter_map(|e| d.duct_ends(e.handle)).map(|(_, a, b)| (a, b)).collect()
    };
    // Middle at first: the points are the axis. Tab: the bottom edge follows them, the duct (200 wide) is above; Tab again: the top edge.
    s.cmdline("ductadd").unwrap();
    s.cmdline("0,0").unwrap();
    s.cmdline("3000,0").unwrap();
    assert!(s.cycle_alignment());
    s.cmdline("3000,3000").unwrap();
    let r = ends(&s);
    assert_eq!(r.len(), 2);
    assert!(r[0].0.y.abs() < 1e-6 && r[0].1.y.abs() < 1e-6, "the first run kept the axis: {r:?}");
    s.cmdline("").unwrap();
    // The bottom edge: the axis lies above the line clicked, and a corner joins two runs that follow the same edge.
    s.cmdline("ductadd").unwrap();
    assert!(s.cycle_alignment(), "the choice is kept for the next duct: now the top edge");
    s.cmdline("").unwrap();
    s.cmdline("ductadd").unwrap();
    s.cmdline("0,5000").unwrap();
    s.cmdline("3000,5000").unwrap();
    s.cmdline("3000,8000").unwrap();
    s.cmdline("").unwrap();
    let r = ends(&s);
    // The second duct: the top edge follows the line at y = 5000, so the duct hangs below it, and the two runs meet at one corner.
    let second: Vec<_> = r.iter().filter(|(a, b)| a.y > 4000.0 && b.y > 4000.0).collect();
    assert_eq!(second.len(), 2, "{r:?}");
    let flat = second.iter().find(|(a, b)| (a.y - b.y).abs() < 1e-6).unwrap();
    let up = second.iter().find(|(a, b)| (a.x - b.x).abs() < 1e-6).unwrap();
    assert!(flat.0.y < 5000.0, "the duct hangs below the line followed: {flat:?}");
    assert!(flat.1.near(up.0, 1e-6), "the runs meet at the corner: {flat:?} {up:?}");
    // A command with nothing to change does not take it.
    s.cmdline("line").unwrap();
    assert!(!s.cycle_alignment());
}

#[test]
fn the_labels_of_objects_turned_any_way_never_read_upside_down() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
    let objects: Vec<Value> = [
        ("ahuadd", json!({"at": [-3000, 3000]})),
        ("airterminaladd", json!({"at": [5000, 3000], "flow": 100})),
        ("ductaccessoryadd", json!({"at": [2000, 0]})),
        ("equipmentadd", json!({"at": [9000, 3000], "kind": "cassette", "name": "UI1"})),
    ]
    .into_iter()
    .map(|(add, p)| {
        let r = s.execute(add, &p).unwrap();
        r.get("handle").unwrap_or(&r["handles"][0]).clone()
    })
    .collect();
    // Every text of an object, as it reads in the drawing: its angle, and whether it is upside down.
    let upside_down = |s: &Session, h: &Value| {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(hd(h)).unwrap().kind else { panic!("{h}") };
        let texts: Vec<f64> = d
            .block(&i.block)
            .unwrap()
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Text(t) => Some((i.rotation + t.rotation).rem_euclid(std::f64::consts::TAU)),
                _ => None,
            })
            .collect();
        assert!(!texts.is_empty(), "{h}: has a label");
        texts.iter().any(|a| *a > std::f64::consts::FRAC_PI_2 + 1e-6 && *a < 3.0 * std::f64::consts::FRAC_PI_2 - 1e-6)
    };
    for angle in [90, 180, 225, 270] {
        for h in &objects {
            s.execute("rotate", &json!({ "handles": [h], "base": [0, 0], "angle": angle })).unwrap();
            assert!(!upside_down(&s, h), "{h} turned {angle}°: its label reads upside down");
        }
    }
}

#[test]
fn the_duct_joined_to_a_dragged_end_follows_it_unless_asked_to_stay() {
    let start = |s: &Session, h: Handle| s.doc().unwrap().duct_ends(h).unwrap().1;
    let laid = || {
        let mut s = metric();
        let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "diameter": 315})).unwrap();
        let hs: Vec<Handle> = r["handles"].as_array().unwrap().iter().map(hd).collect();
        // Only the first run is selected.
        s.set_selection(vec![hs[0]]);
        (s, hs)
    };
    let corner = cadcraft_geom::Vec2::new(4000.0, 0.0);
    let to = cadcraft_geom::Vec2::new(4500.0, 500.0);
    // Dragged by its grip: the run joined at that end follows it.
    let (mut s, hs) = laid();
    s.start_grip_edit(&[(hs[0], 2)]).unwrap();
    s.cmdline("4500,500").unwrap();
    assert!(start(&s, hs[1]).dist(to) < 1e-6, "the joined run follows");
    // With the Alone option, it stays.
    let (mut s, hs) = laid();
    s.start_grip_edit(&[(hs[0], 2)]).unwrap();
    s.cmdline("Alone").unwrap();
    s.cmdline("4500,500").unwrap();
    assert!(start(&s, hs[1]).dist(corner) < 1e-6, "Alone: the joined run stays");
    assert!(s.doc().unwrap().duct_ends(hs[0]).unwrap().2.dist(to) < 1e-6, "the dragged end moved");
    // The same in JSON: `follow: false`.
    let (mut s, hs) = laid();
    s.execute("grip.stretch", &json!({"handle": hs[0].hex(), "index": 2, "to": [4500, 500], "follow": false})).unwrap();
    assert!(start(&s, hs[1]).dist(corner) < 1e-6);
    s.execute("grip.stretch", &json!({"handle": hs[0].hex(), "index": 2, "to": [4000, 0]})).unwrap();
    s.execute("grip.stretch", &json!({"handle": hs[0].hex(), "index": 2, "to": [4500, 500]})).unwrap();
    assert!(start(&s, hs[1]).dist(to) < 1e-6);
}

#[test]
fn a_duct_laid_by_an_edge_keeps_that_edge_on_the_line_when_it_is_made_wider() {
    let mut s = metric();
    // Laid by the bottom edge (Tab once): an L along y = 0 then up x = 3000; the duct hangs to the left of the line, Ø200.
    s.cmdline("ductadd").unwrap();
    assert!(s.cycle_alignment());
    for t in ["0,0", "3000,0", "3000,3000", ""] {
        s.cmdline(t).unwrap();
    }
    let runs = |s: &Session| -> Vec<(Handle, f64, cadcraft_geom::Vec2, cadcraft_geom::Vec2)> {
        let d = s.doc().unwrap();
        d.model.iter().filter_map(|e| d.duct_ends(e.handle).map(|(p, a, b)| (e.handle, p.plan_width_mm(), a, b))).collect()
    };
    let before = runs(&s);
    assert_eq!(before.len(), 2);
    let r0 = before[0].1 / 2.0;
    let flat = |r: &[(Handle, f64, cadcraft_geom::Vec2, cadcraft_geom::Vec2)]| *r.iter().find(|x| (x.2.y - x.3.y).abs() < 1e-6).unwrap();
    let up = |r: &[(Handle, f64, cadcraft_geom::Vec2, cadcraft_geom::Vec2)]| *r.iter().find(|x| (x.2.x - x.3.x).abs() < 1e-6).unwrap();
    assert!((flat(&before).2.y - r0).abs() < 1e-6, "the bottom edge on y = 0");
    // Both made Ø400: the edges stay on the lines clicked, and the corner stays joined.
    let hs: Vec<String> = before.iter().map(|x| x.0.hex()).collect();
    s.execute("ductedit", &json!({"handles": hs, "diameter": 400})).unwrap();
    let after = runs(&s);
    let (f, u) = (flat(&after), up(&after));
    assert!((f.1 - 400.0).abs() < 1e-6);
    assert!((f.2.y - 200.0).abs() < 1e-6, "the bottom edge still on y = 0: {f:?}");
    assert!((u.2.x - 2800.0).abs() < 1e-6, "the right edge still on x = 3000: {u:?}");
    let corner = cadcraft_geom::Vec2::new(2800.0, 200.0);
    assert!([f.2, f.3].iter().any(|p| p.dist(corner) < 1e-6) && [u.2, u.3].iter().any(|p| p.dist(corner) < 1e-6), "{f:?} {u:?}");
}

#[test]
fn the_pipe_or_cable_joined_to_a_dragged_end_follows_it_unless_asked_to_stay() {
    for (add, p) in [
        ("pipeadd", json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "service": "chilledWater", "dn": 50})),
        ("cableadd", json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "circuit": "TD1-C1", "usage": "power"})),
    ] {
        let start = |s: &Session, h: Handle| {
            let d = s.doc().unwrap();
            d.pipe_ends(h).map(|(_, a, _)| a).or_else(|| d.cable_ends(h).map(|(_, a, _)| a)).unwrap()
        };
        let laid = || {
            let mut s = metric();
            let r = s.execute(add, &p).unwrap();
            let hs: Vec<Handle> = r["handles"].as_array().unwrap().iter().map(hd).collect();
            let first_end = |s: &Session, h| start(s, h).dist(cadcraft_geom::Vec2::ZERO) < 1e-6;
            // The run from 0,0 first.
            let (a, b) = if first_end(&s, hs[0]) { (hs[0], hs[1]) } else { (hs[1], hs[0]) };
            s.set_selection(vec![a]);
            (s, a, b)
        };
        let (mut s, a, b) = laid();
        s.start_grip_edit(&[(a, 2)]).unwrap();
        s.cmdline("4500,500").unwrap();
        assert!(start(&s, b).dist(cadcraft_geom::Vec2::new(4500.0, 500.0)) < 1e-6, "{add}: the joined run follows");
        let (mut s, a, b) = laid();
        s.start_grip_edit(&[(a, 2)]).unwrap();
        s.cmdline("Alone").unwrap();
        s.cmdline("4500,500").unwrap();
        assert!(start(&s, b).dist(cadcraft_geom::Vec2::new(4000.0, 0.0)) < 1e-6, "{add}: Alone, the joined run stays");
    }
}

#[test]
fn the_label_of_a_duct_or_a_pipe_can_be_left_off_and_shown_again() {
    let mut s = metric();
    let duct = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "diameter": 315})).unwrap()["handles"][0].clone();
    let pipe =
        s.execute("pipeadd", &json!({"points": [[0, 2000], [4000, 2000]], "service": "chilledWater", "dn": 50})).unwrap()["handles"][0].clone();
    let texts = |s: &Session, h: &Value| {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(hd(h)).unwrap().kind else { panic!() };
        d.block(&i.block).unwrap().entities.iter().filter(|e| matches!(e.kind, EntityKind::Text(_))).count()
    };
    for (edit, h) in [("ductedit", &duct), ("pipeedit", &pipe)] {
        let shown = texts(&s, h);
        assert!(shown > 0, "{edit}: a label at first");
        s.execute(edit, &json!({"handles": [h], "label": false})).unwrap();
        assert!(texts(&s, h) < shown, "{edit}: the label is left off");
        s.execute(edit, &json!({"handles": [h], "label": true})).unwrap();
        assert_eq!(texts(&s, h), shown, "{edit}: shown again");
        assert!(s.execute(edit, &json!({"handles": [h], "label": "no"})).is_err());
    }
}

#[test]
fn ducts_and_cables_have_sub_networks_with_their_length_and_a_duct_an_extra_length() {
    let mut s = metric();
    let r = s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000]], "diameter": 315})).unwrap();
    let ducts: Vec<Value> = r["handles"].as_array().unwrap().clone();
    let drawn = duct_of(s.doc().unwrap().entity(hd(&ducts[0])).unwrap()).unwrap().length_m();
    s.execute("ductedit", &json!({"handles": [ducts[0]], "extra": 1.5})).unwrap();
    let longer = duct_of(s.doc().unwrap().entity(hd(&ducts[0])).unwrap()).unwrap().length_m();
    assert!((longer - drawn - 1.5).abs() < 1e-9, "the duct's extra length is counted");
    s.execute("ductedit", &json!({"handles": [ducts[0]], "subnetwork": "Bureaux", "subnetworkColour": "#00a0ff"})).unwrap();
    s.execute("ductedit", &json!({"handles": [ducts[1]], "subnetwork": "bureaux"})).unwrap();
    let colour = |s: &Session, h: &Value| duct_of(s.doc().unwrap().entity(hd(h)).unwrap()).unwrap().subnetwork_colour;
    assert_eq!(colour(&s, &ducts[1]).as_deref(), Some("#00a0ff"), "a duct named into it takes its colour");
    let t = s.execute("hvactakeoff", &json!({})).unwrap();
    let subs = t["subnetworks"].as_array().unwrap();
    assert_eq!(subs.len(), 1, "{subs:?}");
    assert_eq!((subs[0]["kind"].as_str(), subs[0]["count"].as_u64()), (Some("duct"), Some(2)));
    assert!(subs[0]["lengthM"].as_f64().unwrap() > 7.0, "{subs:?}");
    // A cable's sub-network is in the electrical take-off.
    let c =
        s.execute("cableadd", &json!({"points": [[0, 5000], [6000, 5000]], "circuit": "TD1-C1", "usage": "power"})).unwrap()["handles"][0].clone();
    s.execute("elecedit", &json!({"handles": [c], "subnetwork": "Prises bureau", "subnetworkColour": "#ff0000"})).unwrap();
    let e = s.execute("electakeoff", &json!({})).unwrap();
    let subs = e["subnetworks"].as_array().unwrap();
    assert_eq!((subs.len(), subs[0]["name"].as_str(), subs[0]["kind"].as_str()), (1, Some("Prises bureau"), Some("cable")), "{subs:?}");
    assert!(s.execute("elecedit", &json!({"handles": [c], "subnetworkColour": "red"})).is_err());
}

#[test]
fn the_label_of_any_object_moves_by_its_grip_and_stays_where_it_was_put_when_the_object_changes() {
    let mut s = metric();
    let unit = s.execute("ahuadd", &json!({"at": [0, 0], "rotation": 30})).unwrap()["handle"].clone();
    let duct = s.execute("ductadd", &json!({"points": [[0, 5000], [4000, 5000]], "diameter": 315})).unwrap()["handles"][0].clone();
    let grip = |s: &Session, h: &Value| {
        let d = s.doc().unwrap();
        let e = d.entity(hd(h)).unwrap();
        (d.label_grip_index(e).unwrap(), d.label_grip(e).unwrap())
    };
    for (h, edit, change) in [(&unit, "ahuedit", json!({"name": "CTA bureaux"})), (&duct, "ductedit", json!({"diameter": 400}))] {
        let (i, at) = grip(&s, h);
        let to = at + cadcraft_geom::Vec2::new(300.0, 700.0);
        s.execute("grip.stretch", &json!({"handle": h, "index": i, "to": [to.x, to.y]})).unwrap();
        assert!(grip(&s, h).1.dist(to) < 1.0, "{edit}: the label is where it was put");
        // Changed and drawn again: the label stays moved (its text may be longer, its middle about the same).
        let mut change = change;
        change["handle"] = h.clone();
        s.execute(edit, &change).unwrap();
        assert!(grip(&s, h).1.dist(to) < 400.0, "{edit}: still moved after the change: {:?} against {to:?}", grip(&s, h).1);
        // The object moved: the label goes with it.
        let before = grip(&s, h).1;
        s.execute("move", &json!({"handles": [h], "delta": [1000, 0]})).unwrap();
        assert!(grip(&s, h).1.dist(before + cadcraft_geom::Vec2::new(1000.0, 0.0)) < 1e-6, "{edit}: the label goes with the object");
    }
}

#[test]
fn a_hood_takes_a_model_and_a_unit_has_one_on_its_fresh_or_its_exhaust_collar() {
    let mut s = metric();
    // A hood of each model, free: each drawn its own way, counted under its model.
    let mut shapes = Vec::new();
    for (k, model) in ["standard", "birdMesh", "gooseneck", "roofCap"].iter().enumerate() {
        let h = s.execute("ductaccessoryadd", &json!({"at": [k as f64 * 3000.0, 10000], "type": "hood", "model": model})).unwrap()["handle"].clone();
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(hd(&h)).unwrap().kind else { panic!() };
        let kinds: Vec<String> = d.block(&i.block).unwrap().entities.iter().map(|e| format!("{:?}", std::mem::discriminant(&e.kind))).collect();
        shapes.push(kinds);
    }
    for k in 1..4 {
        assert_ne!(shapes[k], shapes[0], "model {k} is drawn otherwise than the standard hood");
    }
    // A double-flux unit with hoods: its block has more pieces, and the take-off counts two hoods.
    let unit = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap()["handle"].clone();
    let pieces = |s: &Session| {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(hd(&unit)).unwrap().kind else { panic!() };
        d.block(&i.block).unwrap().entities.len()
    };
    let bare = pieces(&s);
    s.execute("ahuedit", &json!({"handles": [unit], "hoods": "gooseneck"})).unwrap();
    assert!(pieces(&s) > bare, "the hoods are drawn on the unit");
    // One hood, on the air chosen (fresh by default), never on both.
    let hood_airs = |s: &mut Session| -> Vec<String> {
        let t = s.execute("hvactakeoff", &json!({})).unwrap();
        t["accessories"].as_array().unwrap().iter().filter(|c| c["name"] == "Gooseneck").map(|c| c["size"].to_string()).collect()
    };
    let fresh = hood_airs(&mut s);
    assert_eq!(fresh.len(), 2, "the free one and the unit's one: {fresh:?}");
    s.execute("ahuedit", &json!({"handles": [unit], "hoodAir": "exhaust"})).unwrap();
    let exhaust = hood_airs(&mut s);
    assert_eq!(exhaust.len(), 2, "still one on the unit: {exhaust:?}");
    assert_ne!(fresh, exhaust, "the unit's hood moved to the other air");
    assert!(s.execute("ahuedit", &json!({"handles": [unit], "hoodAir": "supply"})).is_err(), "a hood goes on fresh or exhaust air only");
    s.execute("ahuedit", &json!({"handles": [unit], "hoods": "none"})).unwrap();
    assert_eq!(pieces(&s), bare);
    assert!(s.execute("ahuedit", &json!({"handles": [unit], "hoods": "chimney"})).is_err());
}

#[test]
fn a_drawing_with_ducts_is_not_modified_by_opening_it() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [2500, 0], [2500, 2500]], "diameter": 200})).unwrap();
    s.execute("line", &json!({"points": [[0, 0], [10, 10]]})).unwrap();
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |bytes, name| cadcraft_io::read(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let bytes = cadcraft_io::write(s.doc().unwrap(), "plan.dxf").unwrap();
    let mut s = Session::new();
    s.execute("open", &json!({ "data": cadcraft_engine::cmd::file::base64_encode(&bytes), "name": "plan.dxf" })).unwrap();
    assert!(!s.state().unwrap().is_dirty(), "nothing was changed by the user");
}

#[test]
fn roomloss_gives_each_room_the_loss_to_its_worst_terminal_without_changing_the_drawing() {
    let mut s = metric();
    network(&mut s);
    s.execute("spaceadd", &json!({"points": [[7000, -1000], [10000, -1000], [10000, 1000], [7000, 1000]], "name": "Loin"})).unwrap();
    s.execute("spaceadd", &json!({"points": [[5000, 2000], [7000, 2000], [7000, 4000], [5000, 4000]], "name": "Pres"})).unwrap();
    let before = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).map(|p| p.diameter_mm)).collect::<Vec<_>>();
    let r = s.execute("roomloss", &json!({})).unwrap();
    let rooms = r["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 2, "{r}");
    let flow = |name: &str| rooms.iter().find(|x| x["room"] == name).unwrap()["flowM3h"].as_f64().unwrap();
    assert_eq!((flow("Loin"), flow("Pres")), (300.0, 200.0), "{r}");
    assert!(rooms.iter().all(|x| x["worstPa"].as_f64().unwrap() > 0.0), "{r}");
    assert!(rooms.iter().any(|x| x["marginPa"].as_f64().unwrap() < 1e-9), "the room on the critical path has no margin: {r}");
    let required = r["networks"][0]["requiredPa"].as_f64().unwrap();
    assert!(rooms.iter().all(|x| x["worstPa"].as_f64().unwrap() <= required + 0.11), "{r}");
    let after = s.doc().unwrap().model.iter().filter_map(|e| duct_of(e).map(|p| p.diameter_mm)).collect::<Vec<_>>();
    assert_eq!(before, after, "nothing was sized");
}

/// The branch with pressure to spare has it to absorb, at the damper drawn on it; once that is typed on the damper the network is balanced.
#[test]
fn roomloss_says_what_each_damper_has_to_absorb() {
    let mut s = metric();
    network(&mut s);
    let r = s.execute("roomloss", &json!({})).unwrap();
    let first = r["dampers"][0].clone();
    assert!(first["absorbPa"].as_f64().unwrap() > 0.0 && first["damper"] == false, "{r}");
    let h = hd(&first["handle"]);
    let (_, a, b) = s.doc().unwrap().duct_ends(h).unwrap();
    let at = (a + b) * 0.5;
    let damper = s.execute("ductaccessoryadd", &json!({"type": "damper", "at": [at.x, at.y]})).unwrap();
    let r = s.execute("roomloss", &json!({})).unwrap();
    let set = r["dampers"].as_array().unwrap().iter().find(|d| d["damper"] == true).unwrap_or_else(|| panic!("{damper} {r}")).clone();
    // Its own loss, open, counts already: a little less is left to absorb.
    let left = set["absorbPa"].as_f64().unwrap();
    assert!(left <= first["absorbPa"].as_f64().unwrap());
    s.execute("ductaccessoryedit", &json!({"handles": [set["handle"]], "pressureDrop": first["absorbPa"]})).unwrap();
    let r = s.execute("roomloss", &json!({})).unwrap();
    assert!(r["dampers"].as_array().unwrap().iter().all(|d| d["handle"] != set["handle"]), "{r}");
}

#[test]
fn a_constant_flow_module_fixes_the_flow_of_its_branch_and_says_when_the_terminals_disagree() {
    let mut s = metric();
    network(&mut s);
    let flow_at_unit = |s: &mut Session| {
        let r = s.execute("ductsize", &json!({})).unwrap();
        (r["networks"][0]["totalFlow"].as_f64().unwrap(), r["networks"][0]["warnings"].to_string())
    };
    assert_eq!(flow_at_unit(&mut s).0, 500.0);
    // On the branch of 200 m³/h, with no flow yet: the branch keeps its own, and it is said.
    let h = s.execute("ductaccessoryadd", &json!({"at": [6000, 1500], "type": "constantFlow"})).unwrap()["handle"].clone();
    let (q, w) = flow_at_unit(&mut s);
    assert_eq!(q, 500.0);
    assert!(w.contains("no flow is set"), "{w}");
    s.execute("ductaccessoryedit", &json!({"handle": h, "maxFlow": 120, "pressureDrop": 60})).unwrap();
    let (q, w) = flow_at_unit(&mut s);
    assert_eq!(q, 420.0, "300 straight on, 120 through the module");
    assert!(w.contains("add up to 200") && !w.contains("supposed"), "{w}");
    // A box carries its largest flow; a range the wrong way round is refused.
    s.execute("ductaccessoryedit", &json!({"handle": h, "type": "vavBox", "minFlow": 50, "maxFlow": 260})).unwrap();
    let (q, w) = flow_at_unit(&mut s);
    assert_eq!(q, 560.0);
    assert!(!w.contains("VAV"), "{w}");
    assert!(s.execute("ductaccessoryedit", &json!({"handle": h, "minFlow": 400})).is_err());
    // The flows leave with the kind that has them.
    s.execute("ductaccessoryedit", &json!({"handle": h, "type": "motorDamper"})).unwrap();
    assert_eq!(accessories(&s)[0].1.max_flow_m3h, None);
    assert_eq!(flow_at_unit(&mut s).0, 500.0);
}

#[test]
fn a_transfer_grille_is_never_said_to_lack_a_duct() {
    let mut s = metric();
    network(&mut s);
    s.execute("airterminaladd", &json!({"at": [3000, 4000], "type": "transfer", "flow": 90})).unwrap();
    let r = s.execute("ductsize", &json!({})).unwrap();
    assert!(!r["networks"][0]["warnings"].to_string().contains("the terminal at"), "{r}");
    assert_eq!(r["networks"][0]["totalFlow"], 500.0);
    let c = s.execute("ductconnect", &json!({})).unwrap();
    assert!(c["created"].as_array().unwrap().is_empty() && c["skipped"].as_array().unwrap().is_empty(), "{c}");
}

#[test]
fn a_unit_takes_the_smallest_model_that_moves_the_flow_of_its_network() {
    let mut s = metric();
    network(&mut s);
    let unit = |s: &Session| {
        let d = s.doc().unwrap();
        d.model.iter().find_map(|e| cadcraft_doc::ahu_of(e).map(|a| (e.handle.hex(), a))).unwrap()
    };
    let (h, before) = unit(&s);
    assert!(s.execute("ahuedit", &json!({"handle": h, "forFlow": "network"})).is_err(), "nothing is sized yet");
    assert_eq!(unit(&s).1, before);
    s.execute("ductsize", &json!({})).unwrap();
    s.execute("ahuedit", &json!({"handle": h, "forFlow": "network"})).unwrap();
    let small = unit(&s).1;
    let range = cadcraft_doc::ahu_models(small.kind);
    let best = range.iter().find(|m| m.flow_m3h >= 500.0).unwrap();
    assert_eq!((small.width_mm, small.height_mm, small.port_sizes[0]), (best.length_mm, Some(best.height_mm), Some(best.port)));
    s.execute("ahuedit", &json!({"handle": h, "forFlow": 9000})).unwrap();
    assert!(unit(&s).1.depth_mm > small.depth_mm && unit(&s).1.weight_kg > small.weight_kg);
    assert!(s.execute("ahuedit", &json!({"handle": h, "forFlow": 50000})).is_err());
    assert!(range.windows(2).all(|w| w[0].length_mm <= w[1].length_mm && w[0].weight_kg < w[1].weight_kg));
}

#[test]
fn a_roof_fan_and_a_duct_fan_carry_the_flow_of_what_they_extract() {
    for kind in ["roofFan", "ductFan"] {
        let mut s = metric();
        let u = s.execute("ahuadd", &json!({"at": [0, 0], "type": kind, "forFlow": 800})).unwrap()["handle"].clone();
        let (tip, _) = {
            let d = s.doc().unwrap();
            d.model.iter().find_map(|e| cadcraft_doc::ahu_of(e)).unwrap().port_tips()[0]
        };
        s.execute("ductadd", &json!({"points": [[tip.x, tip.y], [tip.x - 4000.0, tip.y]]})).unwrap();
        s.execute("airterminaladd", &json!({"at": [tip.x - 4000.0, tip.y], "type": "extract", "flow": 90})).unwrap();
        let r = s.execute("ductsize", &json!({})).unwrap();
        assert_eq!(r["networks"][0]["totalFlow"], 90.0, "{kind}: {r}");
        s.execute("ahuedit", &json!({"handle": u, "forFlow": "network"})).unwrap();
        let a = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::ahu_of(e)).unwrap();
        let best = cadcraft_doc::ahu_models(a.kind).into_iter().find(|m| m.flow_m3h >= 90.0).unwrap();
        assert_eq!(a.port_sizes[0], Some(best.port));
    }
}

/// A unit that changes size keeps its ducts: they go with their collars, stay straight, and the network has the same flow; a run that ends on a terminal, which
/// stays where it is, is still connected at both ends.
#[test]
fn ducts_follow_the_collars_of_a_unit_that_changes_size() {
    use cadcraft_geom::Vec2;
    let mut s = metric();
    let unit = s.execute("ahuadd", &json!({"at": [0, 0], "type": "doubleFlow", "name": "CTA1"})).unwrap()["handle"].clone();
    s.execute("ahuedit", &json!({"handle": unit, "forFlow": 3000})).unwrap();
    let tips = |s: &Session| -> Vec<Vec2> {
        cadcraft_doc::ahu_of(s.doc().unwrap().entity(hd(&unit)).unwrap()).unwrap().port_tips().into_iter().map(|(t, _)| t).collect()
    };
    let start = tips(&s);
    // Each duct on the right turns a corner; those on the left go straight to a terminal.
    for (k, t) in start.iter().enumerate().filter(|(_, t)| t.x > 0.0) {
        let (x, y) = (5000.0 + 1500.0 * k as f64, if t.y > 0.0 { 6000.0 } else { -6000.0 });
        s.execute("ductadd", &json!({"points": [[t.x, t.y], [x, t.y], [x, y]]})).unwrap();
        let kind = if k == 2 { "supply" } else { "extract" };
        s.execute("airterminaladd", &json!({"at": [x, y], "air": kind, "flow": 150})).unwrap();
        s.execute("airterminaladd", &json!({"at": [x, y / 2.0], "air": kind, "flow": 100})).unwrap();
    }
    let read = |s: &mut Session| {
        let r = s.execute("ductsize", &json!({})).unwrap();
        let nets = r["networks"].as_array().unwrap().clone();
        nets.iter()
            .map(|n| (n["air"].as_str().unwrap().to_string(), n["totalFlow"].as_f64().unwrap(), n["segments"].as_array().unwrap().len()))
            .collect::<Vec<_>>()
    };
    let before = read(&mut s);
    assert!(before.iter().filter(|n| n.1 > 0.0).count() == 2, "{before:?}");
    for q in [400.0, 6000.0, 1000.0] {
        s.execute("ahuedit", &json!({"handle": unit, "forFlow": q})).unwrap();
        assert!(tips(&s).iter().zip(&start).any(|(a, b)| a.dist(*b) > 50.0), "the collars moved");
        let d = s.doc().unwrap();
        let ends: Vec<(Vec2, Vec2)> = d.model.iter().filter_map(|e| d.duct_ends(e.handle)).map(|(_, a, b)| (a, b)).collect();
        assert_eq!(read(&mut s), before, "for {q}");
        assert!(ends.iter().all(|(a, b)| (a.x - b.x).abs() < 1e-3 || (a.y - b.y).abs() < 1e-3), "still square: {ends:?}");
        assert!(tips(&s).iter().filter(|t| t.x > 0.0).all(|t| ends.iter().any(|(a, b)| a.dist(*t) < 1.0 || b.dist(*t) < 1.0)), "on the collars");
    }
}

#[test]
fn an_end_of_a_duct_is_cut_downwards_with_a_mesh_and_made_square_again() {
    let mut s = metric();
    let h =
        s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "width": 500, "height": 300, "air": "exhaust"})).unwrap()["handles"][0].clone();
    let end = |s: &Session| cadcraft_doc::duct_of(s.doc().unwrap().entity(hd(&h)).unwrap()).unwrap().mesh_end_mm(true);
    let meshes = |s: &mut Session| s.execute("hvactakeoff", &json!({})).unwrap()["accessories"].as_array().unwrap().len();
    s.execute("ductedit", &json!({"handles": [h], "cutEnd": 30})).unwrap();
    assert_eq!((end(&s), meshes(&mut s)), (None, 0), "cut sideways, without a mesh");
    s.execute("ductedit", &json!({"handles": [h], "cutEndWay": "down"})).unwrap();
    assert!(end(&s).is_some_and(|mm| mm < 300.0), "the angle typed is kept: {:?}", end(&s));
    assert_eq!(meshes(&mut s), 1);
    s.execute("ductedit", &json!({"handles": [h], "cutEnd": null})).unwrap();
    assert_eq!((end(&s), meshes(&mut s)), (None, 0));
    s.execute("ductedit", &json!({"handles": [h], "cutEndWay": "down"})).unwrap();
    assert!(end(&s).is_some(), "a square end asked to open downwards gets a slant");
    assert!(s.execute("ductedit", &json!({"handles": [h], "cutEndWay": "up"})).is_err());
}

#[test]
fn an_end_is_cut_as_far_as_the_elbow_before_it_and_no_further() {
    let mut s = metric();
    let hs = s
        .execute("ductadd", &json!({"points": [[0, 0], [2500, 0], [2500, -1500]], "width": 800, "height": 400, "air": "exhaust"}))
        .unwrap()["handles"]
        .clone();
    let last = hs[1].clone();
    let duct = |s: &Session| cadcraft_doc::duct_of(s.doc().unwrap().entity(hd(&last)).unwrap()).unwrap();
    let p = duct(&s);
    let straight = p.length - p.trim_start_mm;
    assert!(p.trim_start_mm > 0.0 && p.length / 2.0 < 800.0 && straight > 800.0, "a slant longer than half the run, in what the elbow leaves");
    s.execute("ductedit", &json!({"handles": [last], "cutEnd": 45})).unwrap();
    assert!((duct(&s).cut_drawn_deg(true) - 45.0).abs() < 1e-6);
    let e = s.execute("ductedit", &json!({"handles": [last], "cutEnd": 60})).unwrap_err().to_string();
    assert!(e.contains("straight part"), "{e}");
    // Made wider since, the duct keeps an end cut within its straight part.
    let wide = cadcraft_doc::DuctParams { width_mm: 1200.0, ..duct(&s) };
    let deg = wide.cut_drawn_deg(true);
    assert!(deg > 0.0 && deg < 45.0 && 1200.0 * deg.to_radians().tan() <= straight + 1e-6, "{deg}");
    wide.generate(false).unwrap();
}

/// Every duct of the drawing: what it is and where it starts and ends.
fn laid(s: &Session) -> Vec<(cadcraft_doc::DuctParams, cadcraft_geom::Vec2, cadcraft_geom::Vec2)> {
    let d = s.doc().unwrap();
    d.model.iter().filter_map(|e| d.duct_ends(e.handle)).collect()
}

fn typed(s: &mut Session, lines: &[&str]) {
    for t in lines {
        s.cmdline(t).unwrap();
    }
}

#[test]
fn a_duct_goes_straight_up_from_the_floor_and_on_at_the_height_it_reached() {
    let mut s = metric();
    // From the floor, 3 m up; there is no run before it, so its way in plan is asked; then a run at the top.
    typed(&mut s, &["ductadd", "0,0", "Vertical", "0", "3", "90", "1000,0", "5000,0", ""]);
    assert!(s.running.is_none());
    let runs = laid(&s);
    let [(up, a, b), (on, c, _)] = &runs[..] else { panic!("{}", runs.len()) };
    assert!(up.is_vertical() && up.level_mm == Some(0.0) && up.end_level_mm == Some(3000.0));
    assert!((up.length_m() - 3.0).abs() < 0.01 && a.dist(*b) < up.plan_width_mm());
    assert!(c.near(*b, 1e-6) && on.level_mm == Some(3000.0) && on.end_level_mm.is_none());
    // No change of level is added to the run it leads to, and its plan shows its section.
    assert!(on.steps.is_empty() && on.elbow.is_none());
    assert!(up.generate(false).unwrap().iter().any(|p| matches!(p.kind, EntityKind::Circle(_))));
    // A run begun later on it goes on from its free end, at the altitude it has there.
    let mut s = metric();
    typed(&mut s, &["ductadd", "0,0", "Vertical", "0", "3", "90", "1000,0", "", "ductadd", "0,0", "0,4000", ""]);
    let runs = laid(&s);
    assert!(runs[1].1.near(runs[0].2, 1e-6) && runs[1].0.level_mm == Some(3000.0));
    // Dragging either of its ends takes it along whole.
    let h = s.doc().unwrap().model.iter().next().unwrap().handle;
    assert!(s.doc_mut().unwrap().stretch_duct_grip(h, 2, cadcraft_geom::Vec2::new(500.0, 900.0)).unwrap());
    assert!(laid(&s)[0].0.is_vertical());
}

#[test]
fn a_duct_slopes_at_the_angle_typed_towards_the_mouse_and_undo_takes_it_back() {
    let mut s = metric();
    // Straight on, then 45° down towards the top of the drawing, then level again.
    typed(&mut s, &["ductadd", "0,0", "4000,0", "Vertical", "2.5", "-1.5", "45", "4000,9000", "4000,6000", ""]);
    let runs = laid(&s);
    let [(first, ..), (slope, a, b), (last, c, _)] = &runs[..] else { panic!("{}", runs.len()) };
    assert!((a.dist(*b) - 1500.0).abs() < 1e-6 && (b.x - a.x).abs() < 1e-6 && b.y > a.y);
    assert!((slope.rise_mm() + 1500.0).abs() < 1e-6 && !slope.is_vertical());
    // The run before had no altitude: it is at the one the slope starts from.
    assert_eq!((first.level_mm, last.level_mm), (Some(2500.0), Some(1000.0)));
    assert!(c.near(*b, 1e-6) && first.steps.is_empty() && last.steps.is_empty());
    // Undo after a vertical length goes back to the run before it, whichever edge it is laid by.
    let mut s = metric();
    typed(&mut s, &["ductadd", "0,0"]);
    s.cycle_alignment();
    typed(&mut s, &["4000,0", "Vertical", "1", "2", "90"]);
    let runs = laid(&s);
    assert!(runs.len() == 2 && runs[1].1.near(runs[0].2, 1e-6) && runs[1].0.is_vertical());
    typed(&mut s, &["u", "4000,3000", ""]);
    let runs = laid(&s);
    assert!(runs.len() == 2 && runs.iter().all(|r| !r.0.is_vertical()));
    // What will not do is asked again, nothing is drawn.
    let mut s = metric();
    typed(&mut s, &["ductadd", "0,0", "Vertical", "abc", "0", "0", "3", "5", "60", "1000,0", ""]);
    let runs = laid(&s);
    assert!(runs.len() == 1 && runs[0].0.rise_mm() == 3000.0 && !runs[0].0.is_vertical());
    for bad in [json!({"points": [[0, 0]]}), json!({"points": [[0, 0]], "rise": 0}), json!({"points": [[0, 0]], "rise": 2, "slope": 5})] {
        assert!(s.execute("ductadd", &bad).is_err(), "{bad}");
    }
}

#[test]
fn sizing_goes_through_a_vertical_duct_and_counts_its_length_and_its_elbows() {
    // At the top of a slope the run turns in plan as well: a square elbow there, a slanted one at its foot.
    for (slope, elbows) in [(90, (2, 0)), (45, (1, 1))] {
        let mut s = metric();
        s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap();
        s.execute("ductadd", &json!({"points": [[750, 0], [5000, 0]], "altitude": 0.5, "rise": 3, "slope": slope})).unwrap();
        let end = laid(&s)[1].2;
        // One that crosses the foot in plan, at the top: it is not joined to the run below.
        s.execute("ductadd", &json!({"points": [[end.x, end.y], [end.x, 4000]], "altitude": 3.5})).unwrap();
        s.execute("airterminaladd", &json!({"at": [end.x, 4000], "flow": 600})).unwrap();
        let r = s.execute("ductsize", &json!({})).unwrap();
        let net = &r["networks"][0];
        assert_eq!(net["segments"].as_array().unwrap().len(), 3, "{net}");
        assert_eq!(net["totalFlow"], 600.0);
        assert!(laid(&s).iter().all(|d| d.0.flow_m3h == Some(600.0) && d.0.steps.is_empty()), "{slope}");
        let t = s.doc().unwrap().takeoff("").unwrap();
        let count = |name: &str| t.fittings.iter().filter(|f| f.name == name).map(|f| f.count).sum::<usize>();
        assert_eq!((count("Elbow 90°"), count("Elbow 45°")), elbows, "{slope}");
        let length: f64 = t.ducts.iter().map(|d| d.length_m).sum();
        let drawn: f64 = laid(&s).iter().map(|d| d.0.length_m()).sum();
        assert!((length - drawn).abs() < 0.02 && length > 4.25 + 3.0 + 3.9, "{length} {drawn}");
    }
}

#[test]
fn a_duct_goes_down_from_a_short_run_that_has_its_height_from_the_unit() {
    let mut s = metric();
    let unit = s.execute("ahuadd", &json!({"at": [0, 0]})).unwrap()["handle"].clone();
    s.execute("ahuedit", &json!({"handle": unit, "altitude": 1.0})).unwrap();
    // A stub with no altitude of its own on the connection, then a run laid near the floor.
    let tip = ahu_of(s.doc().unwrap().entity(hd(&unit)).unwrap()).unwrap().port_tips().into_iter().map(|t| t.0).find(|t| t.x > 0.0).unwrap();
    let (x, y) = (tip.x + 400.0, tip.y);
    s.execute("ductadd", &json!({"points": [[tip.x, y], [x, y]], "diameter": 355})).unwrap();
    s.execute("ductadd", &json!({"points": [[x, y], [x, y - 5600.0]], "diameter": 355, "altitude": 0.1})).unwrap();
    let runs = laid(&s);
    assert!(runs[0].0.level_mm.is_none() && runs[1].0.steps.len() == 1, "{:?}", runs[1].0.steps);
    assert!(runs[1].0.steps[0].shift_mm < -500.0);
    // The stub is short and has the cone from a wider connection: the corner still gets its elbow, beside the cone, with the way down after it.
    s.execute("ahuedit", &json!({"handle": unit, "portSizes": [400, 400, 400, 400]})).unwrap();
    let runs = laid(&s);
    assert!(runs[0].0.reducer.is_some(), "{:?}", runs[0].0);
    assert!(runs.iter().filter(|r| r.0.elbow.is_some()).count() == 1, "{:?}", runs[0].0);
    let (stub, down) = (&runs[0].0, &runs[1].0);
    let (from, to) = stub.straight_range();
    assert!(from > 0.0 && to > from && stub.trim_end_mm > 0.0 && down.steps[0].at_mm >= down.trim_start_mm - 1e-6);
}
