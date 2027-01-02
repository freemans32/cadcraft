//! Design objects: CEILINGADD (the grid of a false ceiling), STAIRADD, RAILADD and DESIGNEDIT, and the terminals and luminaires put at the centre of a tile.

use cadcraft_doc::{CeilingParams, Drawing, EntityKind, Handle, RailParams, StairParams, ceiling_of, rail_of, stair_of};
use cadcraft_engine::Session;
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn hd(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

fn ceiling(s: &Session, h: Handle) -> CeilingParams {
    ceiling_of(s.doc().unwrap().entity(h).unwrap()).expect("a ceiling grid")
}

fn stair(s: &Session, h: Handle) -> StairParams {
    stair_of(s.doc().unwrap().entity(h).unwrap()).expect("a stair")
}

fn rail(s: &Session, h: Handle) -> RailParams {
    rail_of(s.doc().unwrap().entity(h).unwrap()).expect("a railing")
}

fn at(s: &Session, h: Handle) -> Vec2 {
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.insert.xy(),
        k => panic!("{k:?}"),
    }
}

#[test]
fn a_ceiling_grid_is_drawn_over_points_a_polyline_or_a_room_and_counts_its_tiles() {
    let mut s = metric();
    let r = s.execute("ceilingadd", &json!({"points": [[0, 0], [3000, 0], [3000, 2400], [0, 2400]], "tile": "600x600", "elevation": 2.7})).unwrap();
    assert_eq!((r["tiles"]["whole"].as_u64(), r["tiles"]["cut"].as_u64(), r["areaM2"].as_f64()), (Some(20), Some(0), Some(7.2)), "{r}");
    let c = ceiling(&s, hd(&r["handle"]));
    assert_eq!((c.name.as_str(), c.tile_x_mm, c.elevation_mm), ("FP1", 600.0, 2700.0));
    // Over a closed polyline, with a long tile typed in centimetres and a name; and over a room of the HVAC tab.
    let pl = s.execute("pline", &json!({"points": [[5000, 0], [8000, 0], [8000, 2400], [5000, 2400]], "closed": true})).unwrap();
    let r2 = s.execute("ceilingadd", &json!({"handle": pl["handle"], "tile": "60x120", "name": "Salle"})).unwrap();
    assert_eq!(ceiling(&s, hd(&r2["handle"])).tile_y_mm, 1200.0);
    let room = s.execute("spaceadd", &json!({"points": [[0, 5000], [4000, 5000], [4000, 8000], [0, 8000]], "name": "Bureau"})).unwrap();
    let r3 = s.execute("ceilingadd", &json!({"space": room["handle"]})).unwrap();
    assert!(r3["areaM2"].as_f64().unwrap() > 11.0, "{r3}");
    // Nothing to draw over, a flat room, a silly tile and a tile too small for the room are refused with nothing added.
    let n = s.doc().unwrap().model.len();
    for bad in [
        json!({}),
        json!({"points": [[0, 0], [1, 0], [2, 0]]}),
        json!({"points": [[0, 0], [1000, 0], [1000, 1000]], "tile": "x"}),
        json!({"points": [[0, 0], [1000, 0], [1000, 1000]], "tile": "5x5000000"}),
        json!({"points": [[0, 0], [3000, 0], [3000, 2400]], "angle": "x"}),
        json!({"points": [[0, 0], [3.0e9, 0], [3.0e9, 3.0e9]]}),
        json!({"space": "0"}),
    ] {
        assert!(s.execute("ceilingadd", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.doc().unwrap().model.len(), n);
}

#[test]
fn terminals_and_luminaires_go_to_the_centre_of_the_ceiling_tile_when_asked() {
    let mut s = metric();
    s.execute("ceilingadd", &json!({"points": [[1000, 500], [4000, 500], [4000, 2900], [1000, 2900]]})).unwrap();
    // Tiles start at the corner (1000, 500): the one under (1100, 600) is centred on (1300, 800).
    let d = s.execute("airterminaladd", &json!({"at": [1100, 600], "ceilingSnap": true, "flow": 100})).unwrap();
    assert!(at(&s, hd(&d["handles"][0])).near(Vec2::new(1300.0, 800.0), 1e-9), "{:?}", at(&s, hd(&d["handles"][0])));
    let free = s.execute("airterminaladd", &json!({"at": [1100, 600], "flow": 100})).unwrap();
    assert!(at(&s, hd(&free["handles"][0])).near(Vec2::new(1100.0, 600.0), 1e-9), "without the option it stays where it is");
    let l = s.execute("elecdeviceadd", &json!({"at": [3950, 2850], "kind": "recessedLight600x600", "ceilingSnap": true})).unwrap();
    assert!(at(&s, hd(&l["handles"][0])).near(Vec2::new(3700.0, 2600.0), 1e-9));
    // Outside every ceiling the point is kept.
    let out = s.execute("elecdeviceadd", &json!({"at": [9000, 9000], "kind": "socket", "ceilingSnap": true})).unwrap();
    assert!(at(&s, hd(&out["handles"][0])).near(Vec2::new(9000.0, 9000.0), 1e-9));
}

#[test]
fn by_hand_and_when_moved_a_square_face_takes_the_place_of_a_tile() {
    let mut s = metric();
    s.execute("ceilingadd", &json!({"points": [[1000, 500], [4000, 500], [4000, 2900], [1000, 2900]]})).unwrap();
    s.cmdline("elecdeviceadd").unwrap();
    s.cmdline("Type").unwrap();
    s.cmdline("recessedLight600x600").unwrap();
    s.cmdline("1100,600").unwrap();
    s.cmdline("").unwrap();
    let light = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::device_of(e).is_some()).unwrap().handle;
    assert!(at(&s, light).near(Vec2::new(1300.0, 800.0), 1e-9), "{:?}", at(&s, light));
    s.execute("move", &json!({"handles": [light.hex()], "delta": [1450, 750]})).unwrap();
    assert!(at(&s, light).near(Vec2::new(2500.0, 1400.0), 1e-9), "{:?}", at(&s, light));
    // Moved out of the ceiling, it goes where it is put.
    s.execute("move", &json!({"handles": [light.hex()], "delta": [5000, 17]})).unwrap();
    assert!(at(&s, light).near(Vec2::new(7500.0, 1417.0), 1e-9), "{:?}", at(&s, light));
}

#[test]
fn a_stair_has_its_risers_and_says_when_it_is_uncomfortable_and_is_edited() {
    let mut s = metric();
    let r = s.execute("stairadd", &json!({"at": [0, 0], "angle": 90, "rise": 3000, "name": "Escalier A"})).unwrap();
    assert_eq!((r["risers"].as_u64(), r["comfortable"].as_bool()), (Some(17), Some(true)), "{r}");
    let h = hd(&r["handle"]);
    assert_eq!(stair(&s, h).name, "Escalier A");
    // Shallow treads: told, and still drawn.
    let u = s.execute("stairadd", &json!({"at": [5000, 0], "going": 200})).unwrap();
    assert_eq!(u["comfortable"], false);
    // Edited: a higher floor needs more risers; the arrow turns down; the label goes.
    s.execute("designedit", &json!({"handle": h.hex(), "rise": 3400, "up": false, "showLabel": false, "width": 1200})).unwrap();
    let st = stair(&s, h);
    assert_eq!((st.risers(), st.up, st.show_label, st.width_mm), (19, false, false, 1200.0));
    for bad in [
        json!({"at": [0, 0], "rise": 0}),
        json!({"at": [0, 0], "width": "wide"}),
        json!({"at": [0, 0], "going": 5}),
        json!({"angle": 10}),
        json!({"at": [0, 0], "up": "yes"}),
    ] {
        assert!(s.execute("stairadd", &bad).is_err(), "{bad}");
    }
    // What does not apply to a stair is refused, with nothing changed.
    assert!(s.execute("designedit", &json!({"handle": h.hex(), "tile": "600x600"})).is_err());
    assert!(s.execute("designedit", &json!({"handle": h.hex(), "height": 900})).is_err());
    assert_eq!(stair(&s, h).rise_mm, 3400.0);
}

#[test]
fn a_railing_has_posts_and_a_height_and_commands_work_from_the_command_line() {
    let mut s = metric();
    let r = s.execute("railadd", &json!({"points": [[0, 0], [3000, 0], [3000, 1200]], "height": 1100})).unwrap();
    assert_eq!((r["posts"].as_u64(), r["length"].as_f64()), (Some(5), Some(4.2)), "{r}");
    let h = hd(&r["handle"]);
    assert_eq!(rail(&s, h).height_mm, 1100.0);
    s.execute("designedit", &json!({"handle": h.hex(), "postSpacing": 600, "height": 900, "name": "Garde-corps escalier"})).unwrap();
    let p = rail(&s, h);
    assert_eq!((p.post_spacing_mm, p.height_mm, p.name.as_str()), (600.0, 900.0, "Garde-corps escalier"));
    // Up a stair: the handrail is longer than its path.
    let up = s.execute("railadd", &json!({"points": [[0, 0], [3000, 0]], "rise": 1700})).unwrap();
    assert!(up["length"].as_f64().unwrap() > 3.0, "{up}");
    s.execute("designedit", &json!({"handle": up["handle"], "rise": -500})).unwrap();
    assert_eq!(rail(&s, hd(&up["handle"])).rise_mm, -500.0);
    s.execute("designedit", &json!({"handle": h.hex(), "elevation": 3.5})).unwrap();
    assert_eq!((rail(&s, h).elevation_mm, rail(&s, h).height_mm), (3500.0, 900.0), "raised on its slab, no taller");
    for bad in [
        json!({"points": [[0, 0]]}),
        json!({"points": [[0, 0], [0, 0]]}),
        json!({"points": [[0, 0], [1000, 0]], "height": 10}),
        json!({"points": "x"}),
    ] {
        assert!(s.execute("railadd", &bad).is_err(), "{bad}");
    }
    // At the command line: a ceiling over four corners, a stair from a point along its way up, a railing along three points.
    for t in ["ceilingadd", "t", "60x120", "0,10000", "3000,10000", "3000,12400", "0,12400", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none(), "{:?}", s.log);
    assert!(s.doc().unwrap().model.iter().any(|e| ceiling_of(e).is_some_and(|c| c.tile_y_mm == 1200.0)));
    for t in ["stairadd", "w", "1200", "10000,0", "10000,6000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none(), "{:?}", s.log);
    let st = s.doc().unwrap().model.iter().find_map(|e| stair_of(e).filter(|x| x.width_mm == 1200.0)).expect("the stair, 1200 wide");
    assert_eq!(st.risers(), 17);
    for t in ["railadd", "h", "1050", "0,20000", "2000,20000", "2000,22000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.doc().unwrap().model.iter().any(|e| rail_of(e).is_some_and(|x| x.height_mm == 1050.0 && x.path.len() == 3)));
}

#[test]
fn the_takeoff_counts_the_ceiling_tiles_the_stairs_and_the_railings_too() {
    let mut s = metric();
    s.execute("ceilingadd", &json!({"points": [[0, 0], [3100, 0], [3100, 2500], [0, 2500]]})).unwrap();
    s.execute("stairadd", &json!({"at": [5000, 0], "rise": 3000})).unwrap();
    s.execute("stairadd", &json!({"at": [9000, 0], "rise": 1800})).unwrap();
    s.execute("railadd", &json!({"points": [[0, 4000], [3000, 4000]]})).unwrap();
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert_eq!((t["ceilings"][0]["whole"].as_u64(), t["ceilings"][0]["cut"].as_u64()), (Some(20), Some(10)), "{t}");
    // 17 and 10 risers: two stairs and 27 risers; one railing of 3 m.
    assert_eq!(
        (t["stairs"].as_u64(), t["risers"].as_u64(), t["railings"].as_u64(), t["railingLengthM"].as_f64()),
        (Some(2), Some(27), Some(1), Some(3.0)),
        "{t}"
    );
}

#[test]
fn a_curtain_wall_is_drawn_counted_and_edited() {
    use cadcraft_doc::curtain_of;
    let mut s = metric();
    let r = s.execute("curtainadd", &json!({"points": [[0, 0], [6000, 0], [6000, 3000]], "height": 3600, "panel": 1500})).unwrap();
    // 9 m at 1500: 6 bays, 7 mullions; 3.6 m at 1200: 3 rows, 18 panels; 32.4 m².
    assert_eq!((r["panels"].as_u64(), r["mullions"].as_u64(), r["transoms"].as_u64()), (Some(18), Some(7), Some(2)), "{r}");
    assert!((r["area"].as_f64().unwrap() - 32.4).abs() < 1e-9);
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    s.execute("curtainedit", &json!({"handle": r["handle"], "panel": 3000, "name": "FAC"})).unwrap();
    let c = curtain_of(s.doc().unwrap().entity(h).unwrap()).expect("a curtain wall");
    assert_eq!((c.name.as_str(), c.panel_mm), ("FAC", 3000.0));
    for bad in
        [json!({"points": [[0, 0]]}), json!({"points": [[0, 0], [1000, 0]], "panel": 5}), json!({"points": [[0, 0], [1000, 0]], "height": "tall"})]
    {
        assert!(s.execute("curtainadd", &bad).is_err(), "{bad}");
    }
    assert!(s.execute("curtainedit", &json!({"handle": "FFFF", "panel": 1500})).is_err());
    // The interactive form draws the same.
    for t in ["curtainadd", "0,5000", "4000,5000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.doc().unwrap().model.iter().filter(|e| curtain_of(e).is_some()).count() == 2);
    // The takeoff counts them: the first wall is now 3000 mm panels (3 bays, 4 mullions), 3.6 m high.
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert_eq!(t["curtainWalls"].as_u64(), Some(2), "{t}");
    assert!(t["curtainAreaM2"].as_f64().unwrap() > 32.0, "{t}");
}

#[test]
fn a_curtain_wall_takes_its_grid_its_panels_and_its_doors() {
    use cadcraft_doc::curtain_of;
    let mut s = metric();
    let r = s
        .execute(
            "curtainadd",
            &json!({"points": [[0, 0], [6000, 0], [6000, 3000]], "height": 3000, "bays": [900], "transoms": 2, "glazing": "opal", "colour": "#AA3322",
                    "panels": [{"row": 1, "fill": "solid"}, {"bay": 2, "fill": "door"}, {"bay": 3, "row": 3, "fill": "window"}]}),
        )
        .unwrap();
    assert_eq!((r["doors"].as_u64(), r["windows"].as_u64()), (Some(1), Some(1)), "{r}");
    let sum = r["glazedArea"].as_f64().unwrap() + r["solidArea"].as_f64().unwrap();
    assert!(r["solidArea"].as_f64().unwrap() > 0.0 && (sum - r["area"].as_f64().unwrap()).abs() < 1e-9, "{r}");
    let edit = |s: &mut Session, mut p: Value| {
        p["handle"] = r["handle"].clone();
        s.execute("curtainedit", &p)
    };
    let wall = |s: &Session| curtain_of(s.doc().unwrap().entity(hd(&r["handle"])).unwrap()).unwrap();
    // No transom at all, then by their heights, then a spacing again.
    edit(&mut s, json!({"transoms": 0})).unwrap();
    assert!(wall(&s).levels().is_empty());
    edit(&mut s, json!({"transoms": [1000, 2200]})).unwrap();
    assert_eq!(wall(&s).levels(), [1000.0, 2200.0]);
    edit(&mut s, json!({"transom": 1500})).unwrap();
    assert_eq!(wall(&s).levels(), [1500.0]);
    for bad in [
        json!({"bays": [5]}),
        json!({"bays": 3}),
        json!({"transoms": 2.5}),
        json!({"transoms": [2000, 1000]}),
        json!({"glazing": "green"}),
        json!({"colour": "red"}),
        json!({"panels": [{"bay": 99, "fill": "solid"}]}),
        json!({"panels": [{"bay": 1}]}),
        json!({"panels": 3}),
    ] {
        assert!(edit(&mut s, bad.clone()).is_err(), "{bad}");
    }
    // The opening light of the third row is there again with it.
    edit(&mut s, json!({"transoms": 2})).unwrap();
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    let lines = t["metalwork"].as_array().unwrap();
    assert!(lines.iter().any(|q| q["item"] == "Glazed door") && lines.iter().any(|q| q["item"] == "Corner mullion"), "{t}");
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    assert!(text.contains(".CURTAIN_PANEL.") && text.contains("IFCDOOR(") && text.contains("IFCWINDOW("));
}

#[test]
fn a_roof_frame_goes_on_the_walls_and_its_roof_on_the_rafters() {
    use cadcraft_doc::{frame_of, roof_of};
    let handle = |v: &serde_json::Value| cadcraft_doc::Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap();
    let mut s = metric();
    let walls = json!({"points": [[0, 0], [12000, 0], [12000, 8000], [0, 8000], [0, 0]], "height": 2600, "justification": "center"});
    s.execute("walladd", &walls).unwrap();
    let r = s.execute("roofadd", &json!({"inside": [6000, 4000], "pitch": 35, "overhang": 400, "angle": 0})).unwrap();
    let roof = |s: &Session| roof_of(s.doc().unwrap().entity(handle(&r)).unwrap()).unwrap();
    let before = roof(&s).elevation_mm;
    let f = s.execute("roofframeadd", &json!({"inside": [6000, 4000], "department": "73", "altitude": 900})).unwrap();
    let frame = |s: &Session| frame_of(s.doc().unwrap().entity(handle(&f)).unwrap()).unwrap();
    let p = frame(&s);
    assert!(
        (p.span_mm - 8000.0).abs() < 1.0 && (p.length_mm - 12000.0).abs() < 1.0,
        "from the axis of a wall to that of the other: {} {}",
        p.span_mm,
        p.length_mm
    );
    assert_eq!((p.elevation_mm, p.pitch_deg), (2600.0, 35.0));
    assert!(roof(&s).elevation_mm > before, "the roof is laid on the rafters");
    assert_eq!(f["study"]["holds"], true, "{f}");
    // Another slope: the roof follows, and the sections still hold.
    let e = s.execute("roofframeedit", &json!({"handle": f["handle"], "pitch": 45, "model": "collar", "sections": {"purlin": "100x300"}})).unwrap();
    assert_eq!(roof(&s).pitch_deg, 45.0);
    assert_eq!(e["study"]["holds"], true, "{e}");
    assert_eq!(frame(&s).sections["purlin"], "100x300");
    assert!(s.execute("roofframeedit", &json!({"handle": f["handle"], "sections": {"tie": "75x200"}})).is_err(), "a raised tie has no tie beam");
    assert!(s.execute("roofframeedit", &json!({"handle": f["handle"], "department": "99"})).is_err());
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert!(t["timber"].as_array().is_some_and(|l| l.iter().any(|q| q["part"] == "Purlin" && q["volumeM3"].as_f64() > Some(0.0))), "{t}");
    s.execute("roofframeelevation", &json!({"handle": f["handle"], "at": [30000, 0]})).unwrap();
    let path = std::env::temp_dir().join(format!("cadcraft-frame-{}.xlsx", std::process::id()));
    s.execute("roofframenote", &json!({"handle": f["handle"], "path": path.to_string_lossy(), "lang": "fr"})).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() > 1000);
    std::fs::remove_file(path).unwrap();
    // An L is refused in words, not covered by a rectangle.
    let l = json!({"points": [[0, 20000], [9000, 20000], [9000, 24000], [4000, 24000], [4000, 30000], [0, 30000]]});
    let l = s.execute("roofadd", &l).unwrap();
    assert!(s.execute("roofframeadd", &json!({"roof": l["handle"]})).is_err());
}

#[test]
fn the_roof_of_a_wing_follows_its_frame_to_the_valley_and_a_section_shows_the_frames() {
    use cadcraft_doc::roof_of;
    let mut s = metric();
    // A building in a T: the ridge of the wing runs along y, onto the first slope of the main roof.
    let roof = |s: &mut Session, pts: serde_json::Value, angle: f64| {
        s.execute("roofadd", &json!({"points": pts, "pitch": 40, "overhang": 400, "angle": angle})).unwrap()["handle"].clone()
    };
    let main = roof(&mut s, json!([[0, 0], [16000, 0], [16000, 8000], [0, 8000]]), 0.0);
    let wing = roof(&mut s, json!([[5000, -7000], [11000, -7000], [11000, 0], [5000, 0]]), 90.0);
    let elevation = json!(2.6);
    s.execute("roofframeadd", &json!({"roof": main, "model": "traditional", "elevation": elevation})).unwrap();
    let f = s.execute("roofframeadd", &json!({"roof": wing, "model": "traditional", "elevation": elevation, "valley": "end"})).unwrap();
    let h = Handle::parse_hex(wing.as_str().unwrap()).unwrap();
    // The main frame knows the wing it carries, and forgets it with its valley.
    let carried = |s: &Session| s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::frame_of(e)?.wing).map(|w| w.span_mm).collect::<Vec<_>>();
    assert_eq!(carried(&s), [6000.0]);
    let tip = |s: &Session| {
        let d = s.doc().unwrap();
        let r = roof_of(d.entity(h).unwrap()).unwrap();
        r.outline.iter().map(|p| d.world_point(h, *p).unwrap()).fold(Vec2::new(0.0, f64::MIN), |a, p| if p.y > a.y { p } else { a })
    };
    // Two roofs of the same slope: the valley goes as far as half the span of the wing, over its middle.
    let t = tip(&s);
    assert!((t.x - 8000.0).abs() < 1.0 && (t.y - 3000.0).abs() < 50.0, "{t:?}");
    s.execute("roofframeedit", &json!({"handle": f["handle"], "valley": "none"})).unwrap();
    assert!(tip(&s).y.abs() < 1.0, "a gable again: {:?}", tip(&s));
    assert!(carried(&s).is_empty());
    s.execute("roofframeedit", &json!({"handle": f["handle"], "valley": "end", "valleyPitch": 30})).unwrap();
    assert!(tip(&s).y > t.y + 500.0, "a gentler slope is met farther");
    // Across the main building, the section shows its purlins cut and a truss behind them.
    let across = s.execute("sectionadd", &json!({"a": [2000, -1000], "b": [2000, 9000], "name": "A"})).unwrap();
    assert!(across["frames"].as_u64() > Some(3), "{across}");
    assert_eq!(s.execute("sectionadd", &json!({"a": [30000, 0], "b": [30000, 9000], "name": "B"})).unwrap()["frames"], 0);
}

#[test]
fn a_pergola_is_drawn_counted_and_edited() {
    use cadcraft_doc::pergola_of;
    let mut s = metric();
    let r = s.execute("pergolaadd", &json!({"at": [0, 0], "width": 4500, "depth": 3500, "name": "P"})).unwrap();
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    s.execute("pergolaedit", &json!({"handle": r["handle"], "attached": true, "open": 90})).unwrap();
    let g = pergola_of(s.doc().unwrap().entity(h).unwrap()).expect("a pergola");
    assert!(g.attached && (g.posts().len() as u64) < r["posts"].as_u64().unwrap(), "{g:?}");
    assert!(s.execute("pergolaadd", &json!({"at": [0, 0], "width": 4500})).is_err());
    assert!(s.execute("pergolaedit", &json!({"handle": r["handle"], "blade": 5000})).is_err());
    // Clicked, its depth goes to the side of the third point, whichever way the first two run.
    for (first, second) in [("0,-1000", "4000,-1000"), ("14000,-1000", "10000,-1000")] {
        for t in ["pergolaadd", first, second, "2000,-4000"] {
            s.cmdline(t).unwrap();
        }
    }
    let d = s.doc().unwrap();
    let mut middles = Vec::new();
    for e in d.model.iter() {
        let (Some(g), cadcraft_doc::EntityKind::Insert(i)) = (pergola_of(e).filter(|g| g.name != "P"), &e.kind) else { continue };
        middles.push(i.insert.xy() + Vec2::new(g.width_mm / 2.0, g.depth_mm / 2.0).rotate(i.rotation));
    }
    assert!(middles.len() == 2 && middles.iter().all(|m| m.y < -1000.0 && m.y > -4000.0), "{middles:?}");
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert_eq!(t["pergolas"].as_array().map(Vec::len), Some(3), "{t}");
}

#[test]
fn a_roof_is_drawn_from_points_or_from_a_room_and_edited() {
    use cadcraft_doc::{RoofKind, roof_of};
    let mut s = metric();
    let r = s.execute("roofadd", &json!({"points": [[0, 0], [10000, 0], [10000, 6000], [0, 6000]], "pitch": 30})).unwrap();
    let t30 = 30f64.to_radians().tan();
    assert!((r["rise"].as_f64().unwrap() - 3.0 * t30).abs() < 1e-9 && (r["ridge"].as_f64().unwrap() - 10.0).abs() < 1e-9, "{r}");
    assert!((r["planArea"].as_f64().unwrap() - 60.0).abs() < 1e-9);
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    s.execute("roofedit", &json!({"handle": r["handle"], "kind": "hip", "pitch": 40, "name": "TOIT"})).unwrap();
    let p = roof_of(s.doc().unwrap().entity(h).unwrap()).expect("a roof");
    assert_eq!((p.kind, p.pitch_deg, p.name.as_str()), (RoofKind::Hip, 40.0, "TOIT"));
    for bad in [
        json!({"points": [[0, 0], [1000, 0]]}),
        json!({"points": [[0, 0], [1000, 0], [0, 1000]], "pitch": 95}),
        json!({"points": [[0, 0], [1000, 0], [0, 1000]], "kind": "dome"}),
    ] {
        assert!(s.execute("roofadd", &bad).is_err(), "{bad}");
    }
    assert!(s.execute("roofedit", &json!({"handle": "FFFF", "pitch": 20})).is_err());
    // From a room closed by walls.
    s.execute("walladd", &json!({"points": [[20000, 0], [26000, 0], [26000, 4000], [20000, 4000], [20000, 0]], "thickness": 200})).unwrap();
    let w = s.execute("roofadd", &json!({"inside": [23000, 2000]})).unwrap();
    assert!((20.0..27.0).contains(&w["planArea"].as_f64().unwrap()), "{w}");
    // The interactive form.
    for t in ["roofadd", "0,10000", "8000,10000", "8000,14000", ""] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(s.doc().unwrap().model.iter().filter(|e| roof_of(e).is_some()).count(), 3);
}

#[test]
fn a_roof_over_walls_starts_at_the_height_of_those_walls_unless_asked_otherwise() {
    use cadcraft_doc::roof_of;
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]], "thickness": 200, "height": 2700})).unwrap();
    let eaves = |s: &Session, r: &Value| {
        let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        roof_of(s.doc().unwrap().entity(h).unwrap()).unwrap().elevation_mm
    };
    let on = s.execute("roofadd", &json!({"inside": [3000, 2000]})).unwrap();
    assert_eq!(eaves(&s, &on), 2700.0, "{on}");
    let asked = s.execute("roofadd", &json!({"inside": [3000, 2000], "elevation": 3.2})).unwrap();
    assert_eq!(eaves(&s, &asked), 3200.0);
    let bare = s.execute("roofadd", &json!({"points": [[20000, 0], [26000, 0], [26000, 4000], [20000, 4000]]})).unwrap();
    assert_eq!(eaves(&s, &bare), 3000.0, "no wall under it: the default");
}

#[test]
fn a_roof_stands_out_beyond_its_walls_by_its_overhang_given_edited_or_asked_at_the_command_line() {
    use cadcraft_doc::roof_of;
    let mut s = metric();
    let walls = json!([[0, 0], [10000, 0], [10000, 6000], [0, 6000]]);
    let plain = s.execute("roofadd", &json!({"points": walls, "pitch": 30})).unwrap();
    let wide =
        s.execute("roofadd", &json!({"points": [[0, 10000], [10000, 10000], [10000, 16000], [0, 16000]], "pitch": 30, "overhang": 500})).unwrap();
    assert!((plain["planArea"].as_f64().unwrap() - 60.0).abs() < 1e-9 && (wide["planArea"].as_f64().unwrap() - 77.0).abs() < 1e-9, "{plain} {wide}");
    assert!((plain["rise"].as_f64().unwrap() - wide["rise"].as_f64().unwrap()).abs() < 1e-9, "the top does not move");
    assert!((plain["ridge"].as_f64().unwrap() - 10.0).abs() < 1e-9);
    assert!((wide["ridge"].as_f64().unwrap() - 11.0).abs() < 1e-9, "the ridge runs to the edge of the roof");
    // Edited: 1 m instead, then none.
    s.execute("roofedit", &json!({"handle": wide["handle"], "overhang": 1000})).unwrap();
    let h = Handle::parse_hex(wide["handle"].as_str().unwrap()).unwrap();
    assert_eq!(roof_of(s.doc().unwrap().entity(h).unwrap()).unwrap().overhang_mm, 1000.0);
    s.execute("roofedit", &json!({"handle": wide["handle"], "overhang": 0})).unwrap();
    assert_eq!(roof_of(s.doc().unwrap().entity(h).unwrap()).unwrap().overhang_mm, 0.0);
    for bad in [json!({"overhang": -1}), json!({"overhang": 6000})] {
        assert!(s.execute("roofedit", &json!({"handle": wide["handle"], "overhang": bad["overhang"]})).is_err(), "{bad}");
    }
    // At the command line: the option Overhang, remembered for the next roof.
    for t in ["roofadd", "overhang", "400", "0,30000", "6000,30000", "6000,34000", "0,34000", "close"] {
        s.cmdline(t).unwrap();
    }
    let last = s.doc().unwrap().model.iter().filter_map(|e| roof_of(e)).find(|r| r.overhang_mm == 400.0);
    assert!(last.is_some(), "a roof with the overhang typed");
}

/// The handle a drawing command returned: `handle`, or the first of `handles`.
fn made(r: &Value) -> Handle {
    hd(if r["handle"].is_string() { &r["handle"] } else { &r["handles"][0] })
}

#[test]
fn objects_drawn_by_an_outline_or_a_path_are_reshaped_by_their_vertex_grips_and_moved_by_their_middle() {
    let mut s = metric();
    let square = json!([[0, 0], [4000, 0], [4000, 4000], [0, 4000]]);
    let slab = made(&s.execute("slabadd", &json!({"points": square})).unwrap());
    let g = s.grips_of(slab).unwrap();
    // The middle first, then each corner.
    assert!(g[0].near(Vec2::new(2000.0, 2000.0), 1e-6), "{g:?}");
    assert!(g[3].near(Vec2::new(4000.0, 4000.0), 1e-6), "{g:?}");
    s.execute("grip.stretch", &json!({"handle": slab.hex(), "index": 3, "to": [6000, 5000]})).unwrap();
    let g = s.grips_of(slab).unwrap();
    assert!(g[3].near(Vec2::new(6000.0, 5000.0), 1e-6), "the corner went where it was dragged: {g:?}");
    assert!(g[1].near(Vec2::new(0.0, 0.0), 1e-6), "the other corners stay: {g:?}");
    // The middle moves it whole.
    let before = s.grips_of(slab).unwrap();
    s.execute("grip.stretch", &json!({"handle": slab.hex(), "index": 0, "to": [before[0].x + 1000.0, before[0].y]})).unwrap();
    let after = s.grips_of(slab).unwrap();
    assert!(after[1].near(before[1] + Vec2::new(1000.0, 0.0), 1e-6), "{after:?}");
    // A curtain wall's first point moves and the rest of its path stays where it was.
    let wall = made(&s.execute("curtainadd", &json!({"points": [[0, 10000], [5000, 10000], [5000, 14000]]})).unwrap());
    s.execute("grip.stretch", &json!({"handle": wall.hex(), "index": 1, "to": [-1000, 9000]})).unwrap();
    let g = s.grips_of(wall).unwrap();
    assert!(g[1].near(Vec2::new(-1000.0, 9000.0), 1e-6), "{g:?}");
    assert!(g[2].near(Vec2::new(5000.0, 10000.0), 1e-6) && g[3].near(Vec2::new(5000.0, 14000.0), 1e-6), "{g:?}");
    // A shape that is no shape leaves the slab as it was.
    let before = s.grips_of(slab).unwrap();
    let _ = s.execute("grip.stretch", &json!({"handle": slab.hex(), "index": 2, "to": [before[1].x, before[1].y]}));
    let _ = s.execute("grip.stretch", &json!({"handle": slab.hex(), "index": 3, "to": [before[1].x, before[1].y]}));
    assert!(s.grips_of(slab).unwrap().len() == before.len());
}

#[test]
fn trunking_and_curtain_walls_follow_the_side_tab_chose_and_their_corners_stay_joined() {
    let mut s = metric();
    // Drawn to the right by its left side, the 80 mm run lies below the line; the two runs meet at the corner of their sides.
    let r = s.execute("trunkingadd", &json!({"points": [[0, 0], [3000, 0], [3000, 3000]], "size": "80x60", "justification": "left"})).unwrap();
    let ends = |s: &Session, k: usize| {
        let (_, a, b) = s.doc().unwrap().trunking_ends(hd(&r["handles"][k])).unwrap();
        (a, b)
    };
    let (a0, b0) = ends(&s, 0);
    let (a1, _) = ends(&s, 1);
    assert!(a0.y < 0.0 && (a0.y + 40.0).abs() < 1e-6, "{a0:?}");
    assert!(b0.near(a1, 1e-6), "the runs meet: {b0:?} {a1:?}");
    // The same with the command line and Tab.
    s.cmdline("trunkingadd").unwrap();
    s.cmdline("0,5000").unwrap();
    assert!(s.cycle_alignment());
    assert!(!s.preview(Vec2::new(3000.0, 5000.0)).is_empty());
    s.cmdline("3000,5000").unwrap();
    s.cmdline("u").unwrap();
    s.cmdline("").unwrap();
    // A curtain wall drawn by its right face stands to the left of its points.
    let wall = made(&s.execute("curtainadd", &json!({"points": [[0, 10000], [5000, 10000]], "justification": "right"})).unwrap());
    let g = s.grips_of(wall).unwrap();
    assert!(g[1].y > 10000.0 && g[2].y > 10000.0, "{g:?}");
    assert!(s.execute("curtainadd", &json!({"points": [[0, 0], [1000, 0]], "justification": "outside"})).is_err());
}

#[test]
fn stairadd_shows_the_flight_with_its_treads_while_it_is_placed() {
    let mut s = metric();
    s.cmdline("stairadd").unwrap();
    let before = s.preview(Vec2::new(0.0, 0.0));
    assert!(before.len() > 2, "the flight and its treads on the cursor: {}", before.len());
    s.cmdline("0,0").unwrap();
    assert!(s.preview(Vec2::new(0.0, 3000.0)).len() > 2, "then towards the way up");
    s.cmdline("").unwrap();
}

/// A 4 x 3 m room at `x`, its height under the ceiling typed when given.
fn room(s: &mut Session, x: f64, height: Option<f64>) -> Value {
    s.execute("spaceadd", &json!({"points": [[x, 0], [x + 4000.0, 0], [x + 4000.0, 3000], [x, 3000]], "use": "office", "ceilingHeight": height}))
        .unwrap()["handle"]
        .clone()
}

fn hsp(s: &Session, room: &Value) -> (Option<f64>, &'static str) {
    let o = cadcraft_doc::space_of(s.doc().unwrap().entity(hd(room)).unwrap()).unwrap().options;
    (o.ceiling_height_m, o.height_source.name())
}

#[test]
fn a_false_ceiling_and_the_room_below_keep_the_same_height() {
    let mut s = metric();
    let a = room(&mut s, 0.0, Some(2.45));
    let c = s.execute("ceilingadd", &json!({"space": a})).unwrap()["handle"].clone();
    let up = |s: &Session| ceiling(s, hd(&c)).elevation_mm / 1000.0;
    assert_eq!((up(&s), hsp(&s, &a)), (2.45, (Some(2.45), "typed")), "the ceiling is put at the height typed for the room");

    s.execute("designedit", &json!({"handle": c, "elevation": 2.7})).unwrap();
    assert_eq!(hsp(&s, &a), (Some(2.7), "ceiling"), "the room follows its ceiling");
    s.execute("spaceedit", &json!({"handle": a, "ceilingHeight": 2.3})).unwrap();
    assert_eq!((up(&s), hsp(&s, &a).0), (2.3, Some(2.3)), "the ceiling follows its room");
    s.execute("undo", &Value::Null).unwrap();
    assert_eq!((up(&s), hsp(&s, &a).0), (2.7, Some(2.7)), "one undo takes back both");

    // The ceiling erased, the room keeps its height; a room with no ceiling changes alone.
    s.execute("erase", &json!({"handles": [c]})).unwrap();
    assert_eq!(hsp(&s, &a).0, Some(2.7));
}

#[test]
fn a_height_nobody_chose_follows_the_ceiling() {
    let mut s = metric();
    let a = room(&mut s, 0.0, None);
    s.execute("spaceedit", &json!({"handle": a, "ceilingHeight": "auto"})).unwrap();
    assert_eq!(hsp(&s, &a).1, "supposed");
    s.execute("ceilingadd", &json!({"space": a, "elevation": 2.4})).unwrap();
    assert_eq!(hsp(&s, &a), (Some(2.4), "ceiling"));
}

#[test]
fn a_ceiling_over_two_rooms_does_not_move_for_one_and_says_so() {
    let mut s = metric();
    let (a, b) = (room(&mut s, 0.0, None), room(&mut s, 4000.0, None));
    let c = s.execute("ceilingadd", &json!({"points": [[0, 0], [8000, 0], [8000, 3000], [0, 3000]], "elevation": 2.6})).unwrap()["handle"].clone();
    let r = s.execute("spaceedit", &json!({"handle": a, "ceilingHeight": 2.4})).unwrap();
    assert_eq!((ceiling(&s, hd(&c)).elevation_mm, hsp(&s, &b).0), (2600.0, Some(2.6)));
    assert!(r["notes"][0].as_str().unwrap().contains("stays"), "{r}");
    let twice = s.execute("plancheck", &json!({})).unwrap();
    assert!(twice["issues"].as_array().unwrap().iter().any(|i| i["kind"] == "ceilingNotRoom"), "{twice}");
    // Both rooms at once: the ceiling goes with them.
    s.execute("spaceedit", &json!({"handles": [a, b], "ceilingHeight": 2.4})).unwrap();
    assert_eq!(ceiling(&s, hd(&c)).elevation_mm, 2400.0);
}

#[test]
fn the_ceiling_of_the_storey_above_is_not_the_rooms() {
    let mut s = metric();
    for (level, elevation) in [("Ground", 0), ("First", 3)] {
        s.execute("leveladd", &json!({"name": level, "elevation": elevation})).unwrap();
    }
    s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
    s.execute("ceilingadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "elevation": 2.2})).unwrap();
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    let a = room(&mut s, 0.0, Some(2.5));
    s.execute("spaceedit", &json!({"handle": a, "ceilingHeight": "auto"})).unwrap();
    assert_eq!(hsp(&s, &a).1, "supposed");
    s.execute("spaceedit", &json!({"handle": a, "ceilingHeight": 2.5})).unwrap();
    assert!(s.doc().unwrap().model.iter().filter_map(|e| ceiling_of(e)).all(|c| c.elevation_mm == 2200.0));
}

/// At the command line, the height of the room picked is offered and another can be typed.
#[test]
fn ceilingadd_offers_the_height_of_the_room() {
    let mut s = metric();
    let a = room(&mut s, 0.0, Some(2.45));
    for (typed, wanted) in [("", 2450.0), ("2.35", 2350.0)] {
        s.start("ceilingadd").unwrap();
        s.input(cadcraft_engine::Input::Keyword("Room".into())).unwrap();
        s.input(cadcraft_engine::Input::Pick(vec![hd(&a)])).unwrap();
        s.cmdline(typed).unwrap();
        let last = s.doc().unwrap().model.iter().filter_map(|e| ceiling_of(e)).last().unwrap();
        assert_eq!(last.elevation_mm, wanted);
        assert_eq!(hsp(&s, &a).0, Some(wanted / 1000.0));
        s.execute("undo", &Value::Null).unwrap();
    }
}

/// Under a false ceiling, what is placed with no altitude goes with it: a diffuser in it, a hung unit and its duct over it, the hole in the wall at
/// the duct.
#[test]
fn what_is_hung_goes_with_the_false_ceiling() {
    let mut s = metric();
    let c = s.execute("ceilingadd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "elevation": 2.4})).unwrap()["handle"].clone();
    let bottom = |s: &Session, r: &Value| cadcraft_doc::air_terminal_of(s.doc().unwrap().entity(hd(&r["handles"][0])).unwrap()).unwrap().bottom_mm;
    let within = s.execute("airterminaladd", &json!({"at": [2000, 2000], "flow": 100})).unwrap();
    let outside = s.execute("airterminaladd", &json!({"at": [20000, 2000], "flow": 100})).unwrap();
    let typed = s.execute("airterminaladd", &json!({"at": [3000, 2000], "flow": 100, "altitude": 2.1})).unwrap();
    assert_eq!((bottom(&s, &within), bottom(&s, &typed)), (Some(2400.0), Some(2100.0)));
    assert_ne!(bottom(&s, &outside), Some(2400.0));

    let unit = s.execute("ahuadd", &json!({"at": [4000, 3000]})).unwrap();
    let hung = cadcraft_doc::ahu_of(s.doc().unwrap().entity(hd(&unit["handle"])).unwrap()).unwrap().bottom_mm.unwrap();
    assert!(hung > 2400.0 && hung < 2700.0, "{hung}");

    s.execute("walladd", &json!({"points": [[8000, 0], [8000, 6000]], "height": 3000})).unwrap();
    let duct = s.execute("ductadd", &json!({"points": [[6000, 1000], [10000, 1000]], "diameter": 200})).unwrap();
    let low = cadcraft_doc::laid_ducts(s.doc().unwrap())[&hd(&duct["handles"][0])];
    assert!(low > 2400.0 && low < 2700.0, "{low}");
    let holes = s.execute("wallholes", &json!({"clearance": 0})).unwrap();
    assert!((holes["holes"][0]["bottom"].as_f64().unwrap() - low).abs() < 1.0, "{holes}");

    s.execute("designedit", &json!({"handle": c, "elevation": 2.6})).unwrap();
    assert!(cadcraft_doc::laid_ducts(s.doc().unwrap())[&hd(&duct["handles"][0])] > 2600.0);
}

#[test]
fn lighting_cables_are_drawn_as_dashed_arcs_and_keep_their_length() {
    let mut s = metric();
    let add = |s: &mut Session, usage: &str| {
        let r = s.execute("cableadd", &json!({"points": [[0, 0], [2000, 0]], "usage": usage})).unwrap();
        hd(&r["handles"][0])
    };
    let lit = add(&mut s, "lighting");
    let power = add(&mut s, "power");
    let cable = |s: &Session, h| cadcraft_doc::cable_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    assert!(cable(&s, lit).arc && !cable(&s, power).arc);
    assert!((cable(&s, lit).length_m() - cable(&s, power).length_m()).abs() < 1e-9);
    s.execute("elecedit", &json!({"handles": [lit.hex()], "arc": false})).unwrap();
    assert!(!cable(&s, lit).arc);
}

#[test]
fn a_railing_goes_around_a_slab_and_takes_a_gate_where_it_is_clicked() {
    let mut s = metric();
    let slab = s.execute("slabadd", &json!({"points": [[0, 0], [5000, 0], [5000, 4000], [0, 4000]], "elevation": 3.5})).unwrap();
    let r = s.execute("railadd", &json!({"slab": slab["handle"], "fill": "bars", "toe": 100, "finish": "galvanised"})).unwrap();
    let h = hd(&r["handle"]);
    let p = rail(&s, h);
    assert_eq!(p.elevation_mm, 3500.0, "it stands on the slab");
    assert!(p.length_mm() < 18_000.0 && p.length_mm() > 17_000.0, "just inside its edge");
    assert_eq!((p.style.fill.id(), p.style.toe_mm, p.style.finish.id()), ("bars", 100.0, "galvanised"));
    // A gate near the middle of the south side, then another in the same place.
    let gate = json!({"at": [2500, -80], "width": 1000});
    assert_eq!(s.execute("railopening", &gate).unwrap()["openings"], json!(1));
    assert!(s.execute("railopening", &gate).is_err(), "there is one already");
    assert!(rail(&s, h).handrail_mm() < p.handrail_mm());
    // Changed and taken away, then what is not a railing's.
    s.execute("designedit", &json!({"handle": h.hex(), "openings": [], "fill": "mesh", "mount": "side"})).unwrap();
    let q = rail(&s, h);
    assert!(q.openings.is_empty() && q.style.fill.id() == "mesh" && q.style.gap_mm < p.style.gap_mm, "a mesh is finer than bars");
    for bad in [json!({"fill": "gold"}), json!({"midRails": -4}), json!({"openings": 3}), json!({"openings": [{"at": 0}]})] {
        let mut b = bad.clone();
        b["handle"] = json!(h.hex());
        assert!(s.execute("designedit", &b).is_err(), "{bad}");
    }
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    let lines = t["metalwork"].as_array().unwrap();
    assert!(lines.iter().any(|l| l["item"] == "Railing post" && l["count"].as_u64() > Some(4)), "{lines:?}");
}

#[test]
fn a_stair_of_another_make_is_added_changed_and_opens_the_slab_above() {
    let mut s = metric();
    let slab = s.execute("slabadd", &json!({"points": [[-1000, -4000], [9000, -4000], [9000, 4000], [-1000, 4000]], "elevation": 3.0})).unwrap();
    let r = s
        .execute(
            "stairadd",
            &json!({"at": [0, 0], "rise": 3000, "shape": "half", "build": "sides", "tread": "wood", "railing": {"fill": "bars"}, "railLeft": true}),
        )
        .unwrap();
    let h = hd(&r["handle"]);
    let st = stair(&s, h);
    assert_eq!((st.style.shape.id(), st.style.build.id(), st.style.rail.fill.id(), st.style.rail_left), ("half", "sides", "bars", true));
    let o = s.execute("slabhole", &json!({"stair": h.hex()})).unwrap();
    assert_eq!((&o["slab"], &o["holes"]), (&slab["handle"], &json!(1)));
    assert!(s.execute("slabhole", &json!({"stair": h.hex()})).is_err(), "it is open already");
    s.execute("designedit", &json!({"handle": h.hex(), "shape": "spiral", "spiral": 300})).unwrap();
    assert_eq!(stair(&s, h).style.shape.id(), "spiral");
    for bad in [json!({"shape": "knot"}), json!({"fill": "bars"}), json!({"winders": -3}), json!({"flights": "two"})] {
        let mut b = bad.clone();
        b["handle"] = json!(h.hex());
        assert!(s.execute("designedit", &b).is_err(), "{bad}");
    }
    // Far from any slab, there is nothing to open.
    let far = s.execute("stairadd", &json!({"at": [50000, 0]})).unwrap();
    assert!(s.execute("slabhole", &json!({"stair": far["handle"]})).is_err());
}

fn walk(s: &Session, h: Handle) -> cadcraft_doc::WalkParams {
    cadcraft_doc::walk_of(s.doc().unwrap().entity(h).unwrap()).expect("a walkway")
}

#[test]
fn a_crossover_goes_square_over_the_duct_that_is_clicked() {
    let mut s = metric();
    let duct =
        s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]], "shape": "rectangular", "width": 800, "height": 400, "altitude": 0})).unwrap();
    let duct = duct["handles"].get(0).or(duct.get("handle")).cloned().unwrap_or_else(|| panic!("{duct}"));
    let r = s.execute("crossoveradd", &json!({"over": duct, "at": [3000, 100]})).unwrap();
    let w = walk(&s, hd(&r["handle"]));
    assert!(w.length_mm() > 800.0 && w.under_mm() > 400.0, "{} {}", w.length_mm(), w.under_mm());
    assert!((w.path[1] - w.path[0]).x.abs() < 1e-6, "square over it");
    assert!(!w.warnings().iter().any(|t| t.contains("touches")));
    // The same by clicking the duct.
    s.start("crossoveradd").unwrap();
    s.cmdline("4000,50").unwrap();
    assert!(s.running.is_none(), "one click is enough");
    let n = s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::walk_of(e).is_some()).count();
    assert_eq!(n, 2);
}

#[test]
fn a_walkway_takes_a_way_up_where_it_is_clicked_and_is_changed_side_by_side() {
    let mut s = metric();
    let r = s.execute("walkwayadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000]], "width": 1000, "accesses": []})).unwrap();
    let h = hd(&r["handle"]);
    let a = s.execute("walkwayaccess", &json!({"at": [3000, -700], "kind": "cagedLadder"})).unwrap();
    assert_eq!((&a["edge"], &a["accesses"]), (&json!("right1"), &json!(1)));
    let edit = |s: &mut Session, mut v: serde_json::Value| {
        v["handle"] = json!(h.hex());
        s.execute("walkwayedit", &v)
    };
    edit(&mut s, json!({"access": {"index": 0, "kind": "stair", "slope": 45, "stair": {"shape": "quarter"}}})).unwrap();
    let w = walk(&s, h);
    assert_eq!((w.accesses.len(), w.accesses[0].kind.id(), w.accesses[0].slope_deg, w.accesses[0].stair.shape.id()), (1, "stair", 45.0, "quarter"));
    edit(&mut s, json!({"side": {"edge": "left1", "on": false}, "floor": "chequer", "support": "hangers", "railing": {"fill": "mesh"}})).unwrap();
    edit(&mut s, json!({"side": {"edge": "left2", "height": 1300}})).unwrap();
    assert_eq!(walk(&s, h).sides.len(), 2);
    edit(&mut s, json!({"side": {"edge": "left1", "on": true}})).unwrap();
    edit(&mut s, json!({"access": {"index": 0, "remove": true}})).unwrap();
    let w = walk(&s, h);
    assert!(w.sides.len() == 1 && w.accesses.is_empty());
    // Its make given to another, which keeps its place.
    let m = s.execute("walkwaymodel", &json!({"handle": h.hex()})).unwrap();
    let o = hd(&s.execute("platformadd", &json!({"points": [[0, 9000], [3000, 9000], [3000, 11000]]})).unwrap()["handle"]);
    s.execute("walkwayedit", &json!({"handle": o.hex(), "model": m["model"]})).unwrap();
    let q = walk(&s, o);
    assert_eq!((q.floor.id(), q.kind.id(), q.path.len(), q.accesses.len()), ("chequer", "platform", 3, 1));
    for bad in [
        json!({"floor": "gold"}),
        json!({"access": {"index": 9}}),
        json!({"beam": "x"}),
        json!({"mesh": [1]}),
        json!({"model": 3}),
        json!({"width": -1}),
    ] {
        assert!(edit(&mut s, bad.clone()).is_err(), "{bad}");
    }
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert!(t["metalwork"].as_array().unwrap().iter().any(|l| l["item"] == "Walking surface" && l["areaM2"].as_f64() > Some(5.0)));
}

#[test]
fn a_platform_stands_in_front_of_the_side_of_the_unit_that_is_clicked() {
    let mut s = metric();
    let u = s.execute("ahuadd", &json!({"at": [0, 0], "width": 3000, "depth": 1500, "height": 1500})).unwrap();
    let r = s.execute("platformadd", &json!({"unit": u["handle"], "at": [0, 3000]})).unwrap();
    let h = hd(&r["handle"]);
    let w = walk(&s, h);
    let cadcraft_doc::EntityKind::Insert(i) = &s.doc().unwrap().entity(h).unwrap().kind else { panic!() };
    assert!(w.path.iter().all(|p| p.y + i.insert.y > 740.0), "on the side clicked");
    assert!(w.sides.iter().any(|x| !x.on), "open towards the unit");
    // On a roof, a crossover stands on the roof, not on the floor below.
    s.execute("slabadd", &json!({"points": [[9000, 0], [19000, 0], [19000, 9000], [9000, 9000]], "elevation": 3.5})).unwrap();
    let r = s
        .execute("ductadd", &json!({"points": [[10000, 4000], [18000, 4000]], "shape": "rectangular", "width": 500, "height": 300, "altitude": 3.8}))
        .unwrap();
    let duct = r["handles"].get(0).cloned().unwrap();
    let c = s.execute("crossoveradd", &json!({"over": duct})).unwrap();
    let w = walk(&s, hd(&c["handle"]));
    assert!(w.elevation_mm == 3500.0 && w.height_mm < 1500.0, "{} {}", w.elevation_mm, w.height_mm);
}

#[test]
fn a_roof_has_its_gutters_by_itself_and_its_neighbour_takes_none_of_them() {
    use cadcraft_doc::{RoofEdge, roof_of};
    let mut s = metric();
    let main =
        s.execute("roofadd", &json!({"points": [[0, 0], [16000, 0], [16000, 8000], [0, 8000]], "overhang": 400, "pitch": 40, "angle": 0})).unwrap();
    let roof = |s: &Session, r: &serde_json::Value| {
        roof_of(s.doc().unwrap().entity(Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap()).unwrap()).unwrap()
    };
    assert_eq!(roof(&s, &main).works().gutters.len(), 2);
    // A wing square to it: the gutter stops on each side of it.
    let wing = s
        .execute("roofadd", &json!({"points": [[5000, -7000], [11000, -7000], [11000, 0], [5000, 0]], "overhang": 400, "pitch": 40, "angle": 90}))
        .unwrap();
    assert_eq!(roof(&s, &main).works().gutters.len(), 3);
    // The choices go to the roof, a wrong one is refused, and the next roof takes them.
    let edit = json!({"handle": main["handle"], "gutterMaterial": "copper", "soffitKind": "wood", "sides": [{"edge": 2, "gutter": false}]});
    s.execute("roofedit", &edit).unwrap();
    let r = roof(&s, &main);
    assert_eq!(r.works().gutters.len(), 2);
    assert_ne!(r.trim.as_ref().unwrap().gutters.as_ref().unwrap().colour, roof(&s, &wing).trim.unwrap().gutters.unwrap().colour);
    for bad in [json!({"gutterMaterial": "gold"}), json!({"sides": [{"edge": 9}]}), json!({"boardColour": "red"})] {
        let mut p = bad.clone();
        p["handle"] = main["handle"].clone();
        assert!(s.execute("roofedit", &p).is_err(), "{bad}");
    }
    let next = s.execute("roofadd", &json!({"points": [[40000, 0], [50000, 0], [50000, 8000], [40000, 8000]]})).unwrap();
    let t = roof(&s, &next).trim.unwrap();
    assert!(t.sides.is_empty() && t.gutters.unwrap().material == cadcraft_doc::GutterMaterial::Copper);
    // Taken off, there is nothing left, and nothing to set.
    s.execute("roofedit", &json!({"handle": next["handle"], "gutters": false, "boards": false, "soffit": false})).unwrap();
    assert!(roof(&s, &next).trim.is_none());
    assert!(s.execute("roofedit", &json!({"handle": next["handle"], "pipeSize": 100})).is_err());
    assert!(roof(&s, &main).sides().iter().any(|e| e.1 == RoofEdge::Verge));
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert!(t["metalwork"].as_array().is_some_and(|l| l.iter().any(|q| q["item"] == "Gutter")), "{t}");
}

#[test]
fn a_roof_and_its_frame_follow_each_other() {
    use cadcraft_doc::{FrameModel, frame_of, roof_of};
    let mut s = metric();
    let handle = |v: &serde_json::Value| Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap();
    let r = s.execute("roofadd", &json!({"points": [[0, 0], [12000, 0], [12000, 8000], [0, 8000]], "pitch": 35, "overhang": 400})).unwrap();
    let f = s.execute("roofframeadd", &json!({"roof": r["handle"]})).unwrap();
    assert!(s.execute("roofframeadd", &json!({"roof": r["handle"]})).is_err(), "one frame is enough");
    let roof = |s: &Session| roof_of(s.doc().unwrap().entity(handle(&r)).unwrap()).unwrap();
    let frame = |s: &Session| frame_of(s.doc().unwrap().entity(handle(&f)).unwrap()).unwrap();
    // The roof changes, the frame follows, and it still carries the roof.
    s.execute("roofedit", &json!({"handle": r["handle"], "pitch": 42, "overhang": 600})).unwrap();
    assert_eq!((frame(&s).pitch_deg, frame(&s).overhang_mm, frame(&s).gable_mm), (42.0, 600.0, 600.0));
    s.execute("roofedit", &json!({"handle": r["handle"], "kind": "shed", "pitch": 15})).unwrap();
    assert_eq!(frame(&s).model, FrameModel::Mono);
    // The frame changes, the roof follows.
    s.execute("roofframeedit", &json!({"handle": f["handle"], "model": "traditional", "pitch": 30, "overhang": 300})).unwrap();
    assert_eq!((roof(&s).kind, roof(&s).pitch_deg, roof(&s).overhang_mm), (cadcraft_doc::RoofKind::Gable, 30.0, 300.0));
    // What a frame cannot be leaves it as it is; the roof is still what was asked.
    s.execute("roofedit", &json!({"handle": r["handle"], "pitch": 3})).unwrap();
    assert_eq!((roof(&s).pitch_deg, frame(&s).pitch_deg), (3.0, 30.0));
}

#[test]
fn a_slope_is_given_in_percent_or_in_degrees_and_the_roof_and_its_frame_keep_that_unit() {
    use cadcraft_doc::{PitchUnit, frame_of, roof_of};
    let mut s = metric();
    let handle = |v: &serde_json::Value| Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap();
    let r = s.execute("roofadd", &json!({"points": [[0, 0], [12000, 0], [12000, 8000], [0, 8000]], "pitch": "50%"})).unwrap();
    assert!((r["rise"].as_f64().unwrap() - 2.0).abs() < 1e-9, "half of 4 m: {r}");
    let f = s.execute("roofframeadd", &json!({"roof": r["handle"]})).unwrap();
    let roof = |s: &Session| roof_of(s.doc().unwrap().entity(handle(&r)).unwrap()).unwrap();
    let frame = |s: &Session| frame_of(s.doc().unwrap().entity(handle(&f)).unwrap()).unwrap();
    assert_eq!((roof(&s).pitch_unit, frame(&s).pitch_unit), (PitchUnit::Percent, PitchUnit::Percent));
    // The unit alone changes how it is written, not the slope.
    let before = (roof(&s).pitch_deg, frame(&s).pitch_deg);
    s.execute("roofframeedit", &json!({"handle": f["handle"], "pitchUnit": "degrees"})).unwrap();
    assert_eq!((roof(&s).pitch_unit, frame(&s).pitch_unit), (PitchUnit::Degrees, PitchUnit::Degrees));
    assert_eq!((roof(&s).pitch_deg, frame(&s).pitch_deg), before);
    s.execute("roofedit", &json!({"handle": r["handle"], "pitch": "70,5 %"})).unwrap();
    assert!((frame(&s).pitch_deg.to_radians().tan() - 0.705).abs() < 1e-9 && frame(&s).pitch_unit == PitchUnit::Percent);
    assert!(s.execute("roofedit", &json!({"handle": r["handle"], "pitch": "steep"})).is_err());
    assert!(s.execute("roofedit", &json!({"handle": r["handle"], "pitchUnit": "gradians"})).is_err());
    // At the command line, a number alone is in the unit last used.
    for t in ["roofadd", "pitch", "40%", "pitch", "45", "0,30000", "6000,30000", "6000,34000", "0,34000", "close"] {
        s.cmdline(t).unwrap();
    }
    let typed = s.doc().unwrap().model.iter().filter_map(|e| roof_of(e)).any(|r| (r.pitch_deg.to_radians().tan() - 0.45).abs() < 1e-9);
    assert!(typed, "a roof of 45 %");
}

#[test]
fn a_soffit_is_drawn_by_itself_with_its_boards() {
    let mut s = metric();
    let r = s
        .execute(
            "soffitadd",
            &json!({"points": [[0, 0], [4000, 0], [4000, 1500], [0, 1500]], "soffitKind": "wood", "soffitBoard": 100, "elevation": 2.4}),
        )
        .unwrap();
    assert_eq!(r["areaM2"], 6.0);
    let h = Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
    let lines = |c: &CeilingParams| c.generate().unwrap().iter().filter(|p| matches!(p.kind, EntityKind::Line(_))).count();
    let boards = lines(&ceiling(&s, h));
    s.execute("designedit", &json!({"handle": r["handle"], "soffitBoard": 300})).unwrap();
    assert!(lines(&ceiling(&s, h)) < boards && lines(&ceiling(&s, h)) > 0, "wider boards, fewer lines");
    s.execute("designedit", &json!({"handle": r["handle"], "soffitKind": "render"})).unwrap();
    assert_eq!(lines(&ceiling(&s, h)), 0);
    assert!(s.execute("designedit", &json!({"handle": r["handle"], "tile": "600x600"})).is_err());
    let grid = s.execute("ceilingadd", &json!({"points": [[0, 5000], [3000, 5000], [3000, 7400], [0, 7400]]})).unwrap();
    assert!(s.execute("designedit", &json!({"handle": grid["handle"], "soffitKind": "pvc"})).is_err());
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert_eq!(t["ceilings"].as_array().map(Vec::len), Some(1), "a soffit is not a tiled ceiling: {t}");
    for t in ["soffitadd", "m", "wood", "0,10000", "3000,10000", "3000,12000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.doc().unwrap().model.iter().filter_map(|e| ceiling_of(e)).any(|c| c.lining.is_some_and(|f| f.kind == cadcraft_doc::SoffitKind::Wood)));
}

#[test]
fn a_side_of_a_roof_has_its_own_slope_and_overhang() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    let r = s
        .execute(
            "roofadd",
            &json!({"points": [[0, 0], [10000, 0], [10000, 8000], [0, 8000]], "kind": "gable", "pitch": 30, "overhang": 400, "elevation": 3}),
        )
        .unwrap();
    let h = r["handle"].clone();
    let roof = |s: &Session| {
        let h = cadcraft_doc::Handle::parse_hex(h.as_str().unwrap()).unwrap();
        cadcraft_doc::roof_of(s.doc().unwrap().entity(h).unwrap()).unwrap()
    };
    let even = roof(&s).count();
    // The general computation gives an even roof what the simple one does.
    s.execute("roofedit", &json!({"handle": h, "sides": [{"edge": 0, "overhang": 400}]})).unwrap();
    let same = roof(&s).count();
    for (a, b) in [(even.plan_m2, same.plan_m2), (even.area_m2, same.area_m2), (even.rise_m, same.rise_m), (even.ridge_m, same.ridge_m)] {
        assert!((a - b).abs() < 1e-6, "{even:?} {same:?}");
    }
    s.execute("roofedit", &json!({"handle": h, "sides": [{"edge": 0, "pitch": 45, "overhang": 1000}]})).unwrap();
    let steep = roof(&s);
    assert!(steep.count().rise_m > even.rise_m && steep.count().plan_m2 > even.plan_m2 && (steep.count().ridge_m - even.ridge_m).abs() < 1e-6);
    // Both slopes start at the walls, at the same height, and only that side goes further out.
    let height = |x: f64, y: f64| steep.height_terms().iter().map(|(g, c)| g.dot(cadcraft_geom::Vec2::new(x, y)) + c).fold(f64::MAX, f64::min);
    assert!((height(5000.0, 0.0) - height(5000.0, 8000.0)).abs() < 1e-6);
    let eaves = steep.eaves_outline();
    let (low, high) = eaves.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.y), m.1.max(p.y)));
    assert!(-low > high - 8000.0 + 1.0);
    // A verge has no slope of its own, a frame has the same slope on both sides, and the whole comes back.
    assert!(s.execute("roofedit", &json!({"handle": h, "sides": [{"edge": 1, "pitch": 20}]})).is_err());
    assert!(s.execute("roofframeadd", &json!({"roof": h})).is_err());
    s.execute("roofedit", &json!({"handle": h, "sides": [{"edge": 0, "pitch": null, "overhang": null}]})).unwrap();
    assert_eq!(roof(&s).count(), even);
}

#[test]
fn walkwayadd_draws_by_the_outline_or_by_the_middle_line_and_keeps_the_choice() {
    let mut s = metric();
    let last = |s: &Session| cadcraft_doc::walk_of(s.doc().unwrap().model.last().unwrap()).unwrap();
    s.cmdline("walkwayadd").unwrap();
    for p in ["0,0", "6000,0", "6000,900", "0,900", ""] {
        s.cmdline(p).unwrap();
    }
    let w = last(&s);
    assert!(w.by_outline() && w.path.len() == 4);
    // The make of a walkway, or another kind, does not change what its points are.
    let h = s.doc().unwrap().model.last().unwrap().handle;
    for kind in ["platform", "walkway"] {
        s.execute("walkwayedit", &json!({"handle": h.hex(), "kind": kind})).unwrap();
        assert!(last(&s).by_outline(), "{kind}");
    }
    s.cmdline("walkwayadd").unwrap();
    for p in ["M", "0,5000", "6000,5000", ""] {
        s.cmdline(p).unwrap();
    }
    assert!(!last(&s).by_outline());
    s.cmdline("walkwayadd").unwrap();
    assert!(s.prompt_text().contains("Outline"), "the middle line is still the way: {}", s.prompt_text());
}

/// A fence is in the drawing from its first side on: a mistake takes back one side, Esc keeps those placed, and the click that closes it finds its start.
#[test]
fn a_fence_grows_side_by_side_and_closes_on_its_first_point() {
    use cadcraft_doc::fence_of;
    let mut s = metric();
    let points = |s: &Session| s.doc().unwrap().model.iter().filter_map(|e| fence_of(e)).map(|f| f.path.len()).collect::<Vec<_>>();
    let mut seen = Vec::new();
    for t in ["fenceadd", "0,0", "6000,0", "6000,6000", "undo", "6000,5000", "0,5000"] {
        s.cmdline(t).unwrap();
        seen.push(points(&s));
    }
    assert_eq!(seen, [vec![], vec![], vec![2], vec![3], vec![2], vec![3], vec![4]]);
    // The start of the fence, not the corner of its post.
    let near = |s: &Session, at: Vec2, mode: u32| {
        let hit = cadcraft_engine::snap::osnap(s.doc().unwrap(), &cadcraft_doc::Space::Model, at, 150.0, mode, None, false);
        s.snap_drawn(hit, at, 150.0, mode, None).map(|h| h.point)
    };
    use cadcraft_engine::snap::mode;
    let all = mode::END | mode::MID | mode::INT | mode::NEA;
    assert!(near(&s, Vec2::new(25.0, 35.0), all).unwrap().near(Vec2::ZERO, 1e-6));
    assert!(near(&s, Vec2::new(3010.0, 20.0), all).unwrap().near(Vec2::new(3000.0, 0.0), 1e-6));
    s.input(cadcraft_engine::Input::Point(Vec2::ZERO)).unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(points(&s), [5]);
    s.execute("undo", &json!({})).unwrap();
    assert!(points(&s).is_empty());
    for t in ["fenceadd", "0,0", "6000,0", "6000,6000"] {
        s.cmdline(t).unwrap();
    }
    s.cancel();
    assert_eq!(points(&s), [3]);
}

/// What the setup commands say is what is drawn next, on any path; a setting that cannot be is refused and the last one stays.
#[test]
fn the_next_fence_and_railing_are_what_was_set_up() {
    let mut s = metric();
    s.execute("fencesetup", &json!({"model": "aluminium", "height": 1500, "rise": 400, "colour": "#AA5500"})).unwrap();
    s.execute("railsetup", &json!({"fill": "glass", "height": 1100, "post": 50, "rise": 300})).unwrap();
    assert!(s.execute("fencesetup", &json!({"height": 1e9})).is_err() && s.execute("railsetup", &json!({"height": 1})).is_err());
    for id in ["fenceadd", "railadd"] {
        for t in [id, "0,0", "9000,0", "9000,4000", "3000,4000", ""] {
            s.cmdline(t).unwrap();
        }
    }
    let d = s.doc().unwrap();
    let f = d.model.iter().find_map(|e| cadcraft_doc::fence_of(e)).unwrap();
    assert_eq!((f.infill.id(), f.height_mm, f.colour.as_str(), f.path.len()), ("slats", 1500.0, "#aa5500", 4));
    assert!((f.rise_mm() - 400.0).abs() < 1e-6);
    let r = d.model.iter().find_map(|e| rail_of(e)).unwrap();
    assert_eq!((r.style.fill.id(), r.height_mm, r.post_mm, r.rise_mm), ("glass", 1100.0, 50.0, 300.0));
}

/// A railing and a curtain wall are in the drawing from their first side on, as a fence: a mistake takes back one side, Esc keeps those placed.
#[test]
fn a_railing_and_a_curtain_wall_grow_side_by_side() {
    let points = |s: &Session| {
        let of = |e: &cadcraft_doc::Entity| rail_of(e).map(|r| r.path.len()).or_else(|| cadcraft_doc::curtain_of(e).map(|c| c.path.len()));
        s.doc().unwrap().model.iter().filter_map(|e| of(e)).collect::<Vec<_>>()
    };
    for id in ["railadd", "curtainadd"] {
        let mut s = metric();
        let mut seen = Vec::new();
        for t in [id, "0,0", "6000,0", "6000,6000", "undo", "undo", "6000,0", "6000,5000", "0,5000"] {
            s.cmdline(t).unwrap();
            seen.push(points(&s));
        }
        assert_eq!(seen, [vec![], vec![], vec![2], vec![3], vec![2], vec![], vec![2], vec![3], vec![4]], "{id}");
        s.cmdline("close").unwrap();
        assert!(s.running.is_none() && points(&s) == [5], "{id}: {}", s.prompt_text());
        s.execute("undo", &json!({})).unwrap();
        assert!(points(&s).is_empty(), "{id}");
        for t in [id, "0,0", "6000,0", "6000,6000"] {
            s.cmdline(t).unwrap();
        }
        s.cancel();
        assert_eq!(points(&s), [3], "{id}");
    }
    // Tab moves the sides already placed to the side chosen, and one undo takes it all back.
    let mut s = metric();
    for t in ["curtainadd", "0,0", "6000,0"] {
        s.cmdline(t).unwrap();
    }
    let at = |s: &Session| {
        let d = s.doc().unwrap();
        let e = d.model.iter().find(|e| cadcraft_doc::curtain_of(e).is_some()).unwrap();
        d.entity_grips(e)[1]
    };
    let middle = at(&s);
    assert!(s.cycle_alignment());
    assert!((at(&s).y - middle.y).abs() > 1.0);
    s.cmdline("").unwrap();
    s.execute("undo", &json!({})).unwrap();
    assert!(points(&s).is_empty());
}

/// The gate is seen on the fence before the click, where the click puts it, and only where it fits; its grips then slide it, widen it and turn it.
#[test]
fn a_gate_is_seen_on_a_fence_before_the_click_then_moved_by_its_grips() {
    use cadcraft_doc::fence_of;
    let mut s = metric();
    let f = s.execute("fenceadd", &json!({"points": [[1000, 2000], [1000, 14000], [9000, 14000]]})).unwrap();
    let h = hd(&f["handle"]);
    let fence = |s: &Session| fence_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    let grips = |s: &Session| s.doc().unwrap().entity_grips(s.doc().unwrap().entity(h).unwrap());
    s.execute("gatesetup", &json!({"kind": "double", "width": 3000})).unwrap();
    s.cmdline("gateadd").unwrap();
    assert!(s.preview(Vec2::new(5000.0, 5000.0)).is_empty(), "away from the fence");
    let ghost = s.preview(Vec2::new(1100.0, 8000.0));
    assert!(!ghost.is_empty() && fence(&s).gates.is_empty());
    s.cmdline("1100,8000").unwrap();
    assert!(!s.prompting() && fence(&s).gates.len() == 1);
    let before = grips(&s);
    let [start, end, side] = before[4..7] else { panic!("{before:?}") };
    assert!(start.near(Vec2::new(1000.0, 6500.0), 1e-6) && end.near(Vec2::new(1000.0, 9500.0), 1e-6) && side.x < 1000.0, "{before:?}");
    // Along the fence, whatever the distance to it; kept off its corner.
    s.grip_edit(h, 4, Vec2::new(1400.0, 3000.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    assert!(grips(&s)[4].near(Vec2::new(1000.0, 3000.0), 1e-6) && grips(&s)[5].near(Vec2::new(1000.0, 6000.0), 1e-6));
    s.grip_edit(h, 4, Vec2::new(1000.0, 13900.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    assert!(grips(&s)[5].y < 14000.0 && grips(&s)[4].y > 9000.0, "{:?}", grips(&s));
    s.grip_edit(h, 4, Vec2::new(4000.0, 14100.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    assert!(grips(&s)[4].near(Vec2::new(4000.0, 14000.0), 1e-6), "round the corner: {:?}", grips(&s));
    s.grip_edit(h, 5, Vec2::new(8000.0, 14050.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    assert!((fence(&s).gates[0].spec.width_mm - 4000.0).abs() < 1e-6);
    s.grip_edit(h, 6, Vec2::new(6000.0, 13000.0), cadcraft_engine::grips::GripMode::Stretch).unwrap();
    assert!(fence(&s).gates[0].spec.flip && grips(&s)[6].y < 14000.0);
    // No wider than its side, and no gate on a gate.
    let was = fence(&s);
    let _ = s.grip_edit(h, 5, Vec2::new(20000.0, 14000.0), cadcraft_engine::grips::GripMode::Stretch);
    assert_eq!(fence(&s), was);
    s.cmdline("gateadd").unwrap();
    assert!(s.preview(Vec2::new(6000.0, 14000.0)).is_empty());
}

/// An edit of several objects changes them all or none: one that was scaled cannot be redrawn. Its grip does not turn it either.
#[test]
fn an_edit_that_one_object_refuses_changes_none() {
    let mut s = metric();
    let scale = |s: &mut Session, h| {
        s.doc_mut()
            .unwrap()
            .modify_entity(h, |e| {
                if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                    (i.scale.x, i.scale.y) = (2.0, 2.0);
                }
            })
            .unwrap();
    };
    for (add, edit) in [
        (json!(["fenceadd", {"points": [[0, 0], [9000, 0]]}]), json!(["fenceedit", {"height": 1111}])),
        (json!(["gateadd", {"points": [[0, 3000], [3000, 3000]]}]), json!(["gateedit", {"height": 1111}])),
        (json!(["pergolaadd", {"at": [0, 6000], "width": 4000, "depth": 3000}]), json!(["pergolaedit", {"height": 2222}])),
        (json!(["railadd", {"points": [[0, 12000], [5000, 12000]]}]), json!(["designedit", {"height": 999}])),
    ] {
        let id = edit[0].as_str().unwrap().to_string();
        let mut new = || hd(&s.execute(add[0].as_str().unwrap(), &add[1]).unwrap()["handle"]);
        let (a, b) = (new(), new());
        scale(&mut s, b);
        let xdata = |s: &Session| s.doc().unwrap().entity(a).unwrap().common.xdata.clone();
        let before = xdata(&s);
        let mut p = edit[1].clone();
        p["handles"] = json!([a.hex(), b.hex()]);
        assert!(s.execute(&id, &p).is_err() && xdata(&s) == before, "{id}");
        p["handles"] = json!([a.hex()]);
        s.execute(&id, &p).unwrap();
        assert!(xdata(&s) != before, "{id}");
        if id == "gateedit" {
            let place = |s: &Session| match &s.doc().unwrap().entity(b).unwrap().kind {
                cadcraft_doc::EntityKind::Insert(i) => i.rotation,
                _ => f64::NAN,
            };
            let was = place(&s);
            let _ = s.grip_edit(b, 1, Vec2::new(0.0, 6000.0), cadcraft_engine::grips::GripMode::Stretch);
            assert_eq!(place(&s), was);
        }
    }
}

/// A value that is refused is asked again, and a point far away is refused before anything is counted.
#[test]
fn a_refused_value_is_asked_again() {
    for (id, option, bad, good) in [
        ("fenceadd", "height", "299", "1500"),
        ("gateadd", "width", "5", "2000"),
        ("gateadd", "height", "5", "1500"),
        ("pergolaadd", "height", "1000", "2600"),
        ("railadd", "height", "5", "1100"),
        ("curtainadd", "height", "5", "3200"),
        ("walkwayadd", "height", "-5", "900"),
        ("roofadd", "overhang", "-5", "400"),
    ] {
        let mut s = metric();
        s.cmdline(id).unwrap();
        let first = s.prompt_text();
        s.cmdline(option).unwrap();
        let asked = s.prompt_text();
        assert_ne!(first, asked, "{id} {option}");
        s.cmdline(bad).unwrap();
        assert_eq!(s.prompt_text(), asked, "{id} {option}");
        s.cmdline(good).unwrap();
        assert_ne!(s.prompt_text(), asked, "{id} {option}");
    }
    let mut s = metric();
    for t in ["pergolaadd", "0,0", "4000,0", "0,1000000000000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.prompting() && s.doc().unwrap().model.iter().next().is_none());
    s.cmdline("0,3000").unwrap();
    assert!(!s.prompting() && s.doc().unwrap().model.iter().count() == 1);
}

/// What a window sets is what is drawn next by hand, and what cannot be is refused and changes nothing.
#[test]
fn the_other_tools_draw_what_was_set_up() {
    let mut s = metric();
    for (id, p) in [
        ("roofsetup", json!({"kind": "hip", "pitch": "50%"})),
        ("roofframesetup", json!({"spacing": 900})),
        ("platformsetup", json!({"support": "ballast", "height": 1400})),
        ("walkwaysetup", json!({"width": 1100})),
        ("walkwayaccesssetup", json!({"kind": "ladder"})),
        ("ceilingsetup", json!({"ceilingKind": "furring", "board": "fire", "elevation": 2.4})),
        ("soffitsetup", json!({"soffitKind": "aluminium"})),
        ("ceilingcasingsetup", json!({"drop": 300})),
        ("ceilinghatchsetup", json!({"size": 500})),
        ("curtainsetup", json!({"height": 3200, "panels": [{"row": 1, "fill": "solid"}, {"bay": 2, "fill": "door"}]})),
        ("railsupportsetup", json!({"mount": "floor", "levels": 2})),
    ] {
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let was = (s.last_used.design.clone(), s.last_used.rack.clone());
    for (id, p) in [
        ("roofsetup", json!({"pitch": 89.9})),
        ("roofframesetup", json!({"spacing": -5})),
        ("platformsetup", json!({"height": 1e9})),
        ("crossoversetup", json!({"width": 1})),
        ("walkwayaccesssetup", json!({"width": 1e9})),
        ("ceilingsetup", json!({"tile": "1x1"})),
        ("ceilingsetup", json!({"insulationThickness": 1e9})),
        ("soffitsetup", json!({"soffitBoard": 1e9})),
        ("ceilingcasingsetup", json!({"gap": 60, "drop": 1e9})),
        ("ceilinghatchsetup", json!({"size": 1})),
        ("curtainsetup", json!({"height": 1})),
        ("railsupportsetup", json!({"levels": 9})),
    ] {
        assert!(s.execute(id, &p).is_err(), "{id} {p}");
    }
    assert!((s.last_used.design.clone(), s.last_used.rack.clone()) == was);
    for typed in [
        &["roofadd", "0,0", "9000,0", "9000,6000", "0,6000", ""][..],
        &["platformadd", "20000,0", "24000,0", "24000,3000", "20000,3000", ""],
        &["ceilingadd", "0,10000", "4000,10000", "4000,13000", "0,13000", ""],
        &["soffitadd", "0,20000", "4000,20000", "4000,21000", "0,21000", ""],
        &["ceilinghatch", "1000,11000", ""],
        &["ceilingcasing", "points", "2000,10000", "3000,10000", "3000,13000", "2000,13000", "", ""],
        &["curtainadd", "0,30000", "18000,30000", ""],
        &["railsupportadd", "0,40000", "6000,40000"],
    ] {
        for t in typed {
            s.cmdline(t).unwrap();
        }
        assert!(s.running.is_none(), "{typed:?}: {}", s.prompt_text());
    }
    let d = s.doc().unwrap();
    let roof = d.model.iter().find_map(|e| cadcraft_doc::roof_of(e)).unwrap();
    assert!(roof.kind == cadcraft_doc::RoofKind::Hip && (roof.pitch_deg - 0.5f64.atan().to_degrees()).abs() < 1e-6);
    let platform = d.model.iter().find_map(|e| cadcraft_doc::walk_of(e)).unwrap();
    assert_eq!((platform.support.id(), platform.height_mm), ("ballast", 1400.0));
    let ceilings: Vec<_> = d.model.iter().filter_map(|e| cadcraft_doc::ceiling_of(e)).collect();
    let (ceiling, soffit) = (ceilings[0].build.as_ref().unwrap(), ceilings[1].lining.as_ref().unwrap());
    assert_eq!((ceiling.board.id(), soffit.kind.id(), ceilings[0].elevation_mm), ("fire", "aluminium", 2400.0));
    assert_eq!((ceiling.hatches[0].size_mm, ceiling.drops[0].drop_mm), (500.0, 300.0));
    // A façade longer than the one of the picture goes on the same: solid at its foot, and one door only.
    let w = d.model.iter().find_map(|e| cadcraft_doc::curtain_of(e)).unwrap();
    let foot: Vec<_> = w.build().panels.iter().filter(|p| p.row == 0).map(|p| p.fill.id()).collect();
    assert!(foot.len() > 6 && foot.iter().enumerate().all(|(k, f)| *f == if k == 1 { "door" } else { "solid" }), "{foot:?}");
    let rack = d.model.iter().find_map(|e| cadcraft_doc::rack_of(e)).unwrap();
    assert_eq!((rack.mount.id(), rack.levels, rack.elevation_mm), ("floor", 2, 0.0));
}

/// The tools that make their object at the end: the sides already placed are found too, and the click back on the start closes.
#[test]
fn the_outline_being_drawn_is_snapped_to_and_closed_by_a_click_on_its_start() {
    use cadcraft_engine::snap::mode;
    for id in ["slabadd", "roofadd", "platformadd", "ceilingadd"] {
        let mut s = metric();
        for t in [id, "0,0", "6000,0", "6000,5000", "0,5000"] {
            s.cmdline(t).unwrap();
        }
        let hit = s.snap_drawn(None, Vec2::new(20.0, 30.0), 100.0, mode::END, None).expect(id);
        assert!(hit.point.near(Vec2::ZERO, 1e-9), "{id}");
        let before = s.doc().unwrap().model.iter().count();
        s.input(cadcraft_engine::Input::Point(hit.point)).unwrap();
        assert!(s.running.is_none() && s.doc().unwrap().model.iter().count() > before, "{id}: {}", s.prompt_text());
    }
}

#[test]
fn a_fence_is_drawn_with_its_gate_changed_and_counted() {
    use cadcraft_doc::fence_of;
    let mut s = metric();
    // Typed: the kind, the height, three corners, closed.
    for t in ["fenceadd", "kind", "boards", "height", "1600", "0,0", "10000,0", "10000,8000", "close"] {
        s.cmdline(t).unwrap();
    }
    let h = s.doc().unwrap().model.iter().find(|e| fence_of(e).is_some()).map(|e| e.handle).expect("a fence");
    let fence = |s: &Session| fence_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    let f = fence(&s);
    assert_eq!((f.infill.id(), f.height_mm, f.path.len()), ("boards", 1600.0, 4));
    // A gate clicked near a corner keeps off it; a second one in the same place is refused, and the fence stays as it was.
    let gate = json!({"at": [9900, 100], "kind": "double", "width": 3000});
    assert_eq!(s.execute("gateadd", &gate).unwrap()["gates"], json!(1));
    assert!(s.execute("gateadd", &gate).is_err());
    assert_eq!(fence(&s).gates.len(), 1);
    // The first corner moved by its grip: the fence stays closed.
    assert!(s.doc_mut().unwrap().stretch_outline_grip(h, 1, Vec2::new(-1000.0, -1000.0)).unwrap());
    let f = fence(&s);
    assert!(f.path[0].near(f.path[3], 1e-6) && f.length_mm() > 30_000.0);
    s.execute("fenceedit", &json!({"handle": h.hex(), "model": "wall", "rise": 800, "colour": "#AA5500"})).unwrap();
    let f = fence(&s);
    assert!(f.gates.len() == 1 && f.base.id() == "wall" && f.colour == "#aa5500" && (f.rise_mm() - 800.0).abs() < 1e-6);
    for bad in [
        json!({"infill": "gold"}),
        json!({"colour": "red"}),
        json!({"ground": [0]}),
        json!({"gates": [{"at": -5000}]}),
        json!({"height": 1e9}),
        json!({"model": 3}),
    ] {
        let mut b = bad.clone();
        b["handle"] = json!(h.hex());
        assert!(s.execute("fenceedit", &b).is_err(), "{bad}");
    }
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    let of = |item: &str| {
        t["metalwork"].as_array().unwrap().iter().filter(|l| (l["object"] == "Fence" || l["object"] == "Entrance Gate") && l["item"] == item).count()
    };
    for item in ["Masonry piers", "Post cap", "Low wall", "Horizontal slat", "Frame of a gate", "Swing gate, two leaves"] {
        assert!(of(item) > 0, "{item}: {t}");
    }
}

#[test]
fn a_gate_is_drawn_alone_or_in_a_fence_set_up_changed_and_counted() {
    use cadcraft_doc::{GateOpening, fence_of, gate_of};
    let mut s = metric();
    // What the window of the tool sets is what the next gate drawn by hand is.
    s.execute("gatesetup", &json!({"model": "bars", "height": 1800})).unwrap();
    assert!(s.execute("gatesetup", &json!({"motor": "rack"})).is_err(), "a rack moves a sliding gate");
    for t in ["gateadd", "0,0", "0,4000", "-2000,1000"] {
        s.cmdline(t).unwrap();
    }
    let h = s.doc().unwrap().model.iter().find(|e| gate_of(e).is_some()).map(|e| e.handle).expect("a gate");
    let gate = |s: &Session| gate_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
    let g = gate(&s);
    assert!(g.spec.infill.id() == "bars" && g.spec.height_mm == 1800.0 && g.spec.width_mm == 4000.0 && !g.spec.flip, "it opens on the left: {g:?}");
    // Its grips: the far end turns it and sets its width, the third one the side it opens on, the first one moves it.
    let grips = s.doc().unwrap().entity_grips(s.doc().unwrap().entity(h).unwrap());
    assert!(grips.len() >= 3 && grips[1].near(Vec2::new(0.0, 4000.0), 1e-6) && grips[2].x < 0.0, "{grips:?}");
    let d = s.doc_mut().unwrap();
    assert!(d.stretch_outline_grip(h, 1, Vec2::new(3000.0, 0.0)).unwrap() && d.stretch_outline_grip(h, 2, Vec2::new(1500.0, -900.0)).unwrap());
    assert!(!d.stretch_outline_grip(h, 1, Vec2::new(10.0, 0.0)).unwrap(), "too narrow");
    let g = gate(&s);
    assert!((g.spec.width_mm - 3000.0).abs() < 1e-6 && g.spec.flip);
    // Another model keeps its way; another kind drops the motor it cannot have.
    s.execute("gateedit", &json!({"handle": h.hex(), "model": "swingslats"})).unwrap();
    assert!(gate(&s).spec.motor.id() == "arm" && (gate(&s).spec.width_mm - 3000.0).abs() < 1e-6);
    s.execute("gateedit", &json!({"handle": h.hex(), "kind": "sliding", "slat": 80})).unwrap();
    assert!(gate(&s).spec.motor.id() == "none" && gate(&s).spec.slat_mm == Some(80.0));
    s.execute("gateedit", &json!({"handle": h.hex(), "slat": null})).unwrap();
    assert_eq!(gate(&s).spec.slat_mm, None);
    for bad in [
        json!({"motor": "arm"}),
        json!({"kind": "flying"}),
        json!({"width": 1e9}),
        json!({"colour": "red"}),
        json!({"open": 200}),
        json!({"tips": 2}),
    ] {
        let mut b = bad.clone();
        b["handle"] = json!(h.hex());
        assert!(s.execute("gateedit", &b).is_err(), "{bad}");
    }

    // On a fence, one click: with the look of the fence, then its own, then out of it.
    let f = s.execute("fenceadd", &json!({"points": [[0, 20000], [20000, 20000]], "model": "boards"})).unwrap();
    let fh = cadcraft_doc::Handle::parse_hex(f["handle"].as_str().unwrap()).unwrap();
    let fence = |s: &Session| fence_of(s.doc().unwrap().entity(fh).unwrap()).unwrap();
    s.execute("gatesetup", &json!({"kind": "double", "ownLook": false})).unwrap();
    for t in ["gateadd", "10000,20100"] {
        s.cmdline(t).unwrap();
    }
    assert!(!s.prompting() && fence(&s).gates.len() == 1 && !fence(&s).gates[0].own_look);
    s.execute("gateedit", &json!({"handle": fh.hex(), "infill": "sheet", "posts": "stone"})).unwrap();
    let g = fence(&s).gates.remove(0);
    assert!(g.own_look && g.spec.infill.id() == "sheet" && g.spec.kind == GateOpening::Double);
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    let of = |item: &str| t["metalwork"].as_array().unwrap().iter().filter(|l| l["object"] == "Entrance Gate" && l["item"] == item).count();
    for item in ["Perforated sheet", "Stone piers", "Ground rail", "Horizontal slat", "Lock and handle", "Hinge of a gate"] {
        assert!(of(item) > 0, "{item}: {t}");
    }
    s.execute("gateedit", &json!({"handle": fh.hex(), "gate": 0, "remove": true})).unwrap();
    assert!(fence(&s).gates.is_empty() && s.execute("gateedit", &json!({"handle": fh.hex(), "open": 10})).is_err());
}

#[test]
fn a_roof_takes_back_its_gutter_when_the_one_that_covered_it_goes_away() {
    use cadcraft_doc::roof_of;
    let mut s = metric();
    let main =
        s.execute("roofadd", &json!({"points": [[0, 0], [16000, 0], [16000, 8000], [0, 8000]], "overhang": 400, "pitch": 40, "angle": 0})).unwrap();
    let wing = json!({"points": [[5000, -7000], [11000, -7000], [11000, 0], [5000, 0]], "overhang": 400, "pitch": 40, "angle": 90});
    let wing = s.execute("roofadd", &wing).unwrap();
    let runs = |s: &Session| {
        let h = Handle::parse_hex(main["handle"].as_str().unwrap()).unwrap();
        roof_of(s.doc().unwrap().entity(h).unwrap()).unwrap().works().gutters.len()
    };
    assert_eq!(runs(&s), 3);
    s.execute("move", &json!({"handles": [wing["handle"]], "delta": [0, -20000]})).unwrap();
    assert_eq!(runs(&s), 2);
    s.execute("move", &json!({"handles": [wing["handle"]], "delta": [0, 20000]})).unwrap();
    assert_eq!(runs(&s), 3);
    s.execute("erase", &json!({"handles": [wing["handle"]]})).unwrap();
    assert_eq!(runs(&s), 2);
}

#[test]
fn a_verge_under_a_shed_is_covered_at_both_ends() {
    let mut s = metric();
    let low = json!({"points": [[0, 0], [10000, 0], [10000, 6000], [0, 6000]], "pitch": 30, "angle": 0, "elevation": 3, "overhang": 0});
    let low = s.execute("roofadd", &low).unwrap();
    let shed = json!({"points": [[9000, -500], [12000, -500], [12000, 6500], [9000, 6500]], "kind": "shed", "pitch": 2, "angle": 90, "elevation": 4, "overhang": 0});
    s.execute("roofadd", &shed).unwrap();
    let r = cadcraft_doc::roof_of(s.doc().unwrap().entity(Handle::parse_hex(low["handle"].as_str().unwrap()).unwrap()).unwrap()).unwrap();
    let t = r.trim.unwrap();
    let on: Vec<_> = t.covered.iter().filter(|c| c.edge == 1).map(|c| (c.from, c.to)).collect();
    assert!(on.len() == 2 && on[0].0 < 1e-6 && on[0].1 < 0.5 && on[1].0 > 0.5 && on[1].1 > 1.0 - 1e-6, "{on:?}");
}

#[test]
fn a_roof_square_to_a_frame_is_not_laid_on_it_and_a_number_is_never_used_twice() {
    use cadcraft_doc::roof_of;
    let mut s = metric();
    let pts = json!([[0, 0], [12000, 0], [12000, 8000], [0, 8000]]);
    let roof = s.execute("roofadd", &json!({"points": pts, "pitch": 20, "angle": 90})).unwrap();
    s.execute("roofframeadd", &json!({"points": [[0, 0], [12000, 0], [0, 8000]], "pitch": 35, "model": "traditional", "elevation": 2.6})).unwrap();
    let r = |s: &Session| roof_of(s.doc().unwrap().entity(Handle::parse_hex(roof["handle"].as_str().unwrap()).unwrap()).unwrap()).unwrap();
    assert_eq!(r(&s).pitch_deg, 20.0);
    // The first of two roofs is erased: the next one does not take the name of the second.
    let second = s.execute("roofadd", &json!({"points": [[30000, 0], [40000, 0], [40000, 8000], [30000, 8000]]})).unwrap();
    s.execute("erase", &json!({"handles": [roof["handle"]]})).unwrap();
    let third = s.execute("roofadd", &json!({"points": [[50000, 0], [60000, 0], [60000, 8000], [50000, 8000]]})).unwrap();
    let name =
        |v: &serde_json::Value| roof_of(s.doc().unwrap().entity(Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap()).unwrap()).unwrap().name;
    assert_ne!(name(&second), name(&third));
}

#[test]
fn a_frame_counts_the_widest_of_the_wings_that_are_left() {
    let mut s = metric();
    let add = |s: &mut Session, p: serde_json::Value| s.execute("roofframeadd", &p).unwrap()["handle"].clone();
    let main = add(&mut s, json!({"points": [[0, 0], [24000, 0], [0, 9000]], "model": "traditional", "elevation": 2.6, "pitch": 40}));
    let wing = |x: i32, w: i32| json!({"points": [[x + w, -7000], [x + w, 0], [x, -7000]], "model": "traditional", "elevation": 2.6, "pitch": 40, "valley": "end"});
    add(&mut s, wing(3000, 5000));
    let wide = add(&mut s, wing(13000, 7000));
    let carried = |s: &Session| {
        let h = Handle::parse_hex(main.as_str().unwrap()).unwrap();
        cadcraft_doc::frame_of(s.doc().unwrap().entity(h).unwrap()).unwrap().wing.map(|w| w.span_mm.round())
    };
    assert_eq!(carried(&s), Some(7000.0));
    // Both at once: the carrier, edited with the wing, still learns that it is gone.
    s.execute("roofframeedit", &json!({"handles": [wide, main], "valley": "none"})).unwrap();
    assert_eq!(carried(&s), Some(5000.0));
}
