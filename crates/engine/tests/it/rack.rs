//! The supports of slotted rail: what they carry, how they are laid, and everything they are counted with.

use cadcraft_doc::{Handle, RailSize, rack_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn rack(s: &Session, r: &Value) -> cadcraft_doc::RackParams {
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    rack_of(s.doc().unwrap().entity(h).unwrap()).unwrap()
}

#[test]
fn a_rail_carries_less_on_a_longer_span_or_an_arm_and_more_when_double() {
    for (id, _) in RailSize::ALL {
        let r = RailSize::parse(id).unwrap();
        let on = |span: f64| r.carries_kg(false, span, false);
        assert!(on(500.0) > on(1000.0) && on(1000.0) > on(2000.0), "{id}: {} {} {}", on(500.0), on(1000.0), on(2000.0));
        assert!(r.carries_kg(false, 600.0, true) < on(600.0), "{id}: an arm carries less");
        assert_eq!(r.has_double(), r.carries_kg(true, 1500.0, false) > 0.0, "{id}");
        assert!(!r.has_double() || r.carries_kg(true, 2000.0, false) > on(2000.0), "{id}: two carry more than one");
    }
}

#[test]
fn a_row_reads_the_runs_that_lie_on_it_and_takes_the_rail_they_need() {
    let mut s = session();
    s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "width": 600, "height": 400, "altitude": 2.5 })).unwrap();
    // Away from the rail: it does not weigh on it.
    s.execute("ductadd", &json!({ "points": [[0, 3000], [8000, 3000]], "width": 600, "height": 400, "altitude": 2.5 })).unwrap();
    let r = s.execute("railsupportadd", &json!({ "at": [1000, 0], "to": [7000, 0], "span": 1000, "spacing": 2000, "elevation": 2.5 })).unwrap();
    let light = rack(&s, &r);
    assert_eq!(r["count"], 4, "{r}");
    assert!(light.load_kg > 5.0 && light.load_kg < 100.0, "{r}");
    assert_eq!(r["enough"], true, "{r}");
    // Wider apart, each carries more.
    let far = s.execute("railsupportadd", &json!({ "at": [1000, 0], "to": [7000, 0], "span": 1000, "spacing": 3000, "elevation": 2.5 })).unwrap();
    assert!(rack(&s, &far).load_kg > light.load_kg);
    // A load that is typed is kept, and a heavier one takes a stronger rail.
    let h = r["handle"].clone();
    s.execute("railsupportedit", &json!({ "handle": h, "load": 300 })).unwrap();
    let heavy = rack(&s, &r);
    assert!(heavy.load_kg == 300.0 && heavy.used().kg_m() > light.used().kg_m() && heavy.used().enough);
    // One that is imposed stays, and says that it is too weak.
    s.execute("railsupportedit", &json!({ "handle": h, "rail": "41x21x1.5", "load": 1000 })).unwrap();
    assert!(!rack(&s, &r).used().enough);
    s.execute("railsupportedit", &json!({ "handle": h, "rail": "auto", "load": null })).unwrap();
    assert_eq!(rack(&s, &r).load_kg, light.load_kg, "read again");
}

#[test]
fn every_piece_of_a_rail_support_is_counted() {
    let count = |mount: &str, more: Value| {
        let mut s = session();
        let mut p = json!({ "at": [0, 0], "to": [4000, 0], "spacing": 2000, "mount": mount, "levels": 2, "height": 900, "load": 40 });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        s.execute("railsupportadd", &p).unwrap();
        let q = s.doc().unwrap().rail_quantities();
        move |item: &str| q.iter().find(|q| q.item == item).and_then(|q| q.count).unwrap_or(0)
    };
    let hung = count("rods", json!({}));
    assert_eq!((hung("Rail"), hung("Threaded rod"), hung("Nut"), hung("Rail end cap")), (6, 6, 24, 12));
    let frame = count("floor", json!({ "bracket": "small" }));
    let large = count("floor", json!({ "bracket": "large" }));
    // Three frames: two posts and two rails each, a bracket in each corner.
    assert_eq!((frame("Rail"), frame("Rail bracket"), frame("Plate for an upright rail")), (12, 12, 6));
    assert_eq!(large("Bolt with its slot nut"), 2 * frame("Bolt with its slot nut"), "two holes on each side, or one");
    let wall = count("wall", json!({ "strut": true, "caps": false }));
    assert_eq!((wall("Wall plate of an arm"), wall("Strut under an arm"), wall("Rail end cap")), (6, 6, 0));
    assert!(wall("Plug or anchor") > 0 && hung("Plug or anchor") > 0 && frame("Plug or anchor") > 0);
}

#[test]
fn the_supports_of_a_duct_can_be_made_of_rail() {
    let mut s = session();
    let r = s.execute("ductadd", &json!({ "points": [[0, 0], [8000, 0]], "width": 600, "height": 400 })).unwrap();
    let h = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::duct_of(e).is_some()).unwrap().handle;
    s.execute("supports", &json!({ "handles": [h.hex()], "kind": "trapeze", "spacing": 2 })).unwrap();
    assert!(s.doc().unwrap().rail_quantities().is_empty(), "nobody asked for a rail: {r}");
    s.execute("supports", &json!({ "handles": [h.hex()], "rail": "auto" })).unwrap();
    let d = s.doc().unwrap();
    let (used, load) = d.run_rail(h).unwrap();
    assert!(used.enough && load.unwrap() > 5.0);
    let q = d.rail_quantities();
    let rail = q.iter().find(|q| q.item == "Rail").unwrap();
    assert_eq!(rail.count, Some(d.supports_of(h).len()));
    assert!(rail.length_m.unwrap() > 0.6 * rail.count.unwrap() as f64 && q.iter().any(|q| q.item == "Threaded rod"));
}

#[test]
fn rail_supports_nobody_can_build_are_refused() {
    let mut s = session();
    for p in [
        json!({ "span": 1e9 }),
        json!({ "levels": 0 }),
        json!({ "levels": 5, "height": 200 }),
        json!({ "count": 1e12 }),
        json!({ "rail": "41x41x2.5", "double": true }),
        json!({ "rod": 9 }),
        json!({ "load": -1 }),
        json!({ "to": [1e12, 0] }),
    ] {
        let mut all = json!({ "at": [0, 0] });
        all.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
        assert!(s.execute("railsupportadd", &all).is_err(), "{p}");
    }
}

#[test]
fn a_beam_slopes_and_takes_plates_and_gussets_that_are_counted() {
    let mut s = session();
    let r = s.execute("beamadd", &json!({ "points": [[0, 0], [4000, 0]], "section": "IPE 200", "elevation": 3 })).unwrap();
    let h = r["handles"][0].clone();
    let beam = |s: &Session| cadcraft_doc::struct_of(s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap()).unwrap();
    let flat = beam(&s);
    s.execute("structedit", &json!({ "handle": h, "rise": 1000, "plate": 12, "gusset": 150 })).unwrap();
    let slope = beam(&s);
    assert!(slope.mass_kg() > flat.mass_kg() && slope.top_mm() > flat.top_mm() + 999.0);
    let q = s.doc().unwrap().struct_takeoff(&cadcraft_doc::Space::Model).metalwork;
    let count = |item: &str| q.iter().filter(|q| q.item == item).filter_map(|q| q.count).sum::<usize>();
    assert_eq!((count("Steel plate"), count("Gusset"), count("Bolt of an end plate")), (2, 2, 8), "{q:?}");
    let ifc = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    assert!(ifc.contains("IFCBEAM("), "it is still a beam in the file");
    let c = s.execute("columnadd", &json!({ "at": [9000, 0], "section": "BA 300x300" })).unwrap();
    assert!(s.execute("structedit", &json!({ "handle": c["handles"][0], "plate": 10 })).is_err(), "a concrete column has none");
    assert!(s.execute("structedit", &json!({ "handle": h, "rise": 1e9 })).is_err());
}
