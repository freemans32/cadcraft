//! The architecture quantities: walls by style and layer with the openings taken off, openings by type with their tags, rooms, furniture; and
//! QUANTITIES, which gathers the takeoffs of every trade.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::{Value, json};

const BRICK: &str = "Brick 200 + mineral wool 120 + plasterboard";

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_else(|| panic!("{k} in {v}"))
}

#[test]
fn walls_are_added_up_by_style_and_layer_with_the_openings_taken_off() {
    let mut s = metric();
    let w = s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    s.execute("openingadd", &json!({"wall": w, "distance": 500, "from": "start", "type": "door"})).unwrap();
    s.execute("openingadd", &json!({"wall": w, "distance": 500, "from": "end", "type": "window"})).unwrap();
    s.execute("openingadd", &json!({"wall": w, "distance": 2000, "from": "start", "type": "door"})).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let wall = &t["walls"][0];
    assert_eq!(wall["style"], json!(BRICK));
    // Length by height, minus what the openings take.
    assert!((f(wall, "grossM2") - 5.0 * 2.5).abs() < 0.05, "{wall}");
    assert!(f(wall, "openingsM2") > 0.0 && f(wall, "netM2") < f(wall, "grossM2"));
    assert!((f(wall, "netM2") + f(wall, "openingsM2") - f(wall, "grossM2")).abs() < 0.02);
    // Every layer covers the net area; the volume is that by the thickness.
    let layers = t["wallLayers"].as_array().unwrap();
    assert_eq!(layers.len(), 4);
    let brick = layers.iter().find(|l| l["layer"] == json!("Clay brick")).unwrap();
    assert!((f(brick, "areaM2") - f(wall, "netM2")).abs() < 0.02);
    assert!((f(brick, "volumeM3") - f(wall, "netM2") * 0.2).abs() < 0.02);
    // Two doors of one size share a tag; the window has its own.
    let openings = t["openings"].as_array().unwrap();
    let doors = openings.iter().find(|o| o["kind"] == json!("door")).unwrap();
    assert_eq!(doors["count"], json!(2));
    assert_eq!(doors["tag"], json!("D1"));
    assert_eq!(openings.iter().find(|o| o["kind"] == json!("window")).unwrap()["tag"], json!("W1"));
    assert_eq!((t["totals"]["doors"].as_u64(), t["totals"]["windows"].as_u64()), (Some(2), Some(1)));
    // French tags.
    let fr = s.execute("archtakeoff", &json!({"lang": "fr"})).unwrap();
    assert!(fr["openings"].as_array().unwrap().iter().any(|o| o["tag"] == json!("P1")));
    assert!(s.execute("archtakeoff", &json!({"lang": "de"})).is_err());
}

#[test]
fn rooms_and_furniture_are_listed_and_the_file_is_written() {
    let mut s = metric();
    s.execute("spaceadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "name": "Salon", "use": "mainRoom"})).unwrap();
    s.execute("furnitureadd", &json!({"at": [1000, 1000], "model": "sofa3"})).unwrap();
    s.execute("furnitureadd", &json!({"at": [2000, 1000], "model": "sofa3"})).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let sofa = t["furniture"].as_array().unwrap().iter().find(|x| x["count"] == json!(2)).expect("two sofas of one size make one line");
    assert!(sofa["name"].as_str().unwrap().to_lowercase().contains("sofa"));
    assert_eq!(t["totals"]["furniture"], json!(2));
    let room = &t["rooms"][0];
    assert_eq!(room["name"], json!("Salon"), "{t}");
    assert!((f(room, "areaM2") - 12.0).abs() < 0.1, "{room}");
    assert!((f(room, "perimeterM") - 14.0).abs() < 0.1);
    // The workbook and the text file are written where asked, inside the automation roots.
    let dir = std::env::temp_dir().join(format!("arch-takeoff-{}", std::process::id()));
    for name in ["m.xlsx", "m.csv"] {
        let path = dir.join(name);
        let r = s.execute("archtakeoff", &json!({"path": path.to_string_lossy()})).unwrap();
        assert!(std::fs::metadata(r["path"].as_str().unwrap()).unwrap().len() > 50, "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn quantities_gathers_every_trade_in_one_answer() {
    let mut s = metric();
    let q = s.execute("quantities", &json!({"level": "RDC"})).unwrap();
    for trade in ["architecture", "structure", "hvac", "electrical", "controls"] {
        assert!(q[trade].is_object(), "{trade} in {q}");
    }
}

#[test]
fn opening_dimensions_stack_a_row_of_parts_and_a_whole_row_and_tag_each_opening() {
    let mut s = metric();
    let w = s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    s.execute("openingadd", &json!({"wall": w, "distance": 1500, "from": "start", "type": "door"})).unwrap();
    s.execute("openingadd", &json!({"wall": w, "distance": 4000, "from": "start", "type": "window"})).unwrap();
    let count = |s: &mut Session, kind: &str| {
        s.doc().unwrap().space(&s.space()).unwrap().iter().filter(|e| format!("{:?}", e.kind).to_lowercase().starts_with(kind)).count()
    };
    let before = (count(&mut s, "dim"), count(&mut s, "text"));
    let r = s.execute("openingdims", &json!({"lang": "fr"})).unwrap();
    // The parts: wall, door, wall, window, wall (five), and the whole piece.
    assert_eq!((r["dimensions"].as_u64(), r["tags"].as_u64()), (Some(6), Some(2)), "{r}");
    assert_eq!(count(&mut s, "dim") - before.0, 6);
    assert_eq!(count(&mut s, "text") - before.1, 5, "a tag and a height for each opening, and the sill of the window");
    assert_eq!(r["heights"], json!(2));
    // One undo step puts the drawing back.
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(count(&mut s, "dim"), before.0);
    assert!(s.execute("openingdims", &json!({"side": "up"})).is_err());
}

#[test]
fn plan_check_flags_overlapping_and_too_tall_openings_and_is_quiet_on_a_good_plan() {
    let mut s = metric();
    let w = s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    s.execute("openingadd", &json!({"wall": w, "distance": 1500, "from": "start", "type": "door"})).unwrap();
    let ok = s.execute("plancheck", &json!({})).unwrap();
    assert_eq!(ok["total"], json!(0), "{ok}");
    // A second door at the same place, and a window whose top is above the wall.
    s.execute("openingadd", &json!({"wall": w, "distance": 1600, "from": "start", "type": "door"})).unwrap();
    s.execute("openingadd", &json!({"wall": w, "distance": 4000, "from": "start", "type": "window", "height": 1800, "sill": 1200})).unwrap();
    let r = s.execute("plancheck", &json!({})).unwrap();
    let kinds: Vec<&str> = r["issues"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"openingOverlap"), "{r}");
    assert!(kinds.contains(&"openingTooTall"), "{r}");
}

#[test]
fn phases_move_objects_to_a_layer_made_from_their_own_and_back() {
    let mut s = metric();
    let h = s.execute("line", &json!({"points": [[0, 0], [1000, 0]]})).unwrap()["handles"][0].clone();
    s.execute("laymch", &json!({"handles": [h], "layer": "WALLS"})).unwrap();
    let layer_of =
        |s: &mut Session| s.doc().unwrap().entity(cadcraft_doc::Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap().common.layer.clone();
    assert_eq!(layer_of(&mut s), "WALLS");
    s.execute("phasedemolish", &json!({"handles": [h]})).unwrap();
    assert_eq!(layer_of(&mut s), "WALLS-DEMOL");
    let l = s.doc().unwrap().layer("WALLS-DEMOL").unwrap().clone();
    assert_eq!(l.linetype, "DASHED");
    assert!(s.doc().unwrap().linetype("DASHED").is_some(), "the dashed line type is loaded");
    s.execute("phaseexisting", &json!({"handles": [h]})).unwrap();
    assert_eq!(layer_of(&mut s), "WALLS-EXIST", "a phase is changed from the base layer, not stacked");
    s.execute("phasenew", &json!({"handles": [h]})).unwrap();
    assert_eq!(layer_of(&mut s), "WALLS");
}

#[test]
fn room_check_counts_the_windows_of_a_room_and_uses_only_the_limits_it_is_given() {
    let mut s = metric();
    s.execute("spaceadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "name": "Salon", "use": "mainRoom"})).unwrap();
    let w = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    s.execute("openingadd", &json!({"wall": w, "distance": 2000, "from": "start", "type": "window", "width": 1500, "height": 1200})).unwrap();
    // No limit given: the rooms are only listed.
    let r = s.execute("roomcheck", &json!({})).unwrap();
    assert_eq!(r["problems"], json!(0), "{r}");
    let room = &r["rooms"][0];
    assert!((room["areaM2"].as_f64().unwrap() - 12.0).abs() < 0.1, "{r}");
    assert!((room["windowM2"].as_f64().unwrap() - 1.8).abs() < 0.01, "the window is the room's: {r}");
    // The user's limits.
    let r = s.execute("roomcheck", &json!({"minimums": [{"match": "salon", "areaM2": 15}], "daylightRatio": 0.2})).unwrap();
    assert_eq!(r["rooms"][0]["issues"], json!(["tooSmall", "daylightLow"]), "{r}");
    let r = s.execute("roomcheck", &json!({"minimums": [{"match": "salon", "areaM2": 9}], "daylightRatio": 0.1})).unwrap();
    assert_eq!(r["problems"], json!(0), "{r}");
    assert!(s.execute("roomcheck", &json!({"minimums": [{"match": "x"}]})).is_err());
}

#[test]
fn clashes_find_a_duct_through_a_beam_only_where_the_heights_overlap() {
    let mut s = metric();
    s.execute("beamadd", &json!({"points": [[0, 0], [4000, 0]], "section": "IPE 240", "elevation": 2.5})).unwrap();
    let duct = |s: &mut Session, x: f64, altitude: Option<f64>| {
        let h = s.execute("ductadd", &json!({"points": [[x, -2000], [x, 2000]], "diameter": 200})).unwrap()["handles"][0].clone();
        if let Some(a) = altitude {
            s.execute("ductedit", &json!({"handle": h, "altitude": a})).unwrap();
        }
        h
    };
    let low = duct(&mut s, 1000.0, Some(2.4));
    duct(&mut s, 2000.0, Some(3.5));
    duct(&mut s, 3000.0, None);
    duct(&mut s, 6000.0, Some(2.4));
    let r = s.execute("clashes", &json!({})).unwrap();
    assert_eq!(
        (r["certain"].as_u64(), r["uncertain"].as_u64()),
        (Some(1), Some(1)),
        "above the beam and away from it: no clash; no altitude: uncertain. {r}"
    );
    assert_eq!(r["clashes"].as_array().unwrap().iter().find(|c| c["certain"] == json!(true)).unwrap()["duct"], low.clone());
    // Room kept around the beam turns the duct just above it into a clash.
    let r = s.execute("clashes", &json!({"clearance": 1000})).unwrap();
    assert_eq!(r["certain"], json!(2), "{r}");
}

#[test]
fn a_takeoff_can_be_made_for_one_phase() {
    let mut s = metric();
    let new = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    let old = s.execute("walladd", &json!({"points": [[0, 3000], [4000, 3000]], "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
    s.execute("phasedemolish", &json!({"handles": [old]})).unwrap();
    let metres = |s: &mut Session, phase: &str| -> f64 {
        let t = s.execute("archtakeoff", &json!({"phase": phase})).unwrap();
        t["walls"].as_array().unwrap().iter().map(|w| w["lengthM"].as_f64().unwrap()).sum()
    };
    let (all, new_only, demol) = (metres(&mut s, "all"), metres(&mut s, "new"), metres(&mut s, "demolish"));
    assert!(new_only < all && demol < all && (new_only + demol - all).abs() < 1e-6, "{all} {new_only} {demol}");
    assert!(s.execute("archtakeoff", &json!({"phase": "later"})).is_err());
    let _ = new;
}

#[test]
fn the_studs_of_a_framed_wall_are_counted_in_the_architecture_takeoff() {
    let mut s = Session::new();
    s.execute("setvar", &json!({"name": "INSUNITS", "value": 4})).unwrap();
    s.execute("walladd", &json!({"points": [[0, 0], [3000, 0]], "style": "Timber frame 145 + wood fibre", "justification": "center"})).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let studs = t["studs"].as_array().unwrap();
    let timber = studs.iter().find(|q| q["component"].as_str().is_some_and(|c| c.starts_with("Studs 145"))).expect("timber studs");
    assert_eq!((timber["widthMm"].as_f64(), timber["depthMm"].as_f64(), timber["lengthMm"].as_f64()), (Some(45.0), Some(145.0), Some(3000.0)));
    let count = timber["count"].as_u64().unwrap();
    assert!(count >= 5);
    // The total length is the count by the length of one: a stud is cut from a 3 m board whatever the height of the wall.
    assert_eq!(timber["totalLengthM"].as_f64(), Some(count as f64 * 3.0));
}

#[test]
fn doubling_the_studs_of_one_wall_changes_its_count_and_can_go_to_the_whole_style() {
    let mut s = metric();
    s.execute("walladd", &json!({ "points": [[0, 0], [3000, 0]], "style": "Partition 72/48", "height": 2000 })).unwrap();
    let h = s.doc().unwrap().model.iter().find(|e| matches!(e.kind, cadcraft_doc::EntityKind::Insert(_))).unwrap().handle.hex();
    let count = |s: &mut Session| {
        let t = s.execute("archtakeoff", &json!({})).unwrap();
        t["studs"].as_array().unwrap().iter().filter(|x| x["rail"] != json!(true)).map(|x| x["count"].as_u64().unwrap()).sum::<u64>()
    };
    let before = count(&mut s);
    assert!(before > 0);
    let core = s
        .doc()
        .unwrap()
        .model
        .iter()
        .find_map(|e| cadcraft_doc::wall_of(e))
        .unwrap()
        .style
        .components
        .iter()
        .position(|c| c.studs.is_some())
        .unwrap();
    s.execute("walledit", &json!({ "handles": [h], "studs": [{ "index": core, "doubled": true }] })).unwrap();
    assert_eq!(count(&mut s), before * 2);
    assert!(s.execute("walledit", &json!({ "handles": [h], "studs": [{ "index": 99, "doubled": true }] })).is_err());
}

#[test]
fn bricks_sheets_and_panels_are_counted_with_a_post_of_hollow_pieces_at_each_corner() {
    let mut s = metric();
    // A closed room of four walls drawn as one closed wall: four corners.
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "closed": true, "style": BRICK, "height": 2500})).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let layers = t["wallLayers"].as_array().unwrap();
    let layer = |name: &str| layers.iter().find(|l| l["layer"] == json!(name)).unwrap_or_else(|| panic!("{name} in {t}"));
    let brick = layer("Clay brick");
    assert_eq!(brick["posts"], json!(4));
    // 2.5 m of height in courses of 200 mm: 13 hollow pieces per post.
    assert_eq!(brick["postPieces"], json!(52));
    // The wall is 20 m long: 50 m² at 10 pieces a m², the posts among them, 5 % more bought.
    let pieces = brick["pieces"].as_u64().unwrap();
    assert!((520..=540).contains(&pieces), "{pieces}");
    // Sheets of plasterboard and panels of wool are counted, with no post.
    assert!(layer("Plasterboard")["pieces"].as_u64().unwrap() >= 17);
    assert_eq!(layer("Mineral wool")["posts"], json!(0));
    assert!(layer("Mineral wool")["pieces"].as_u64().unwrap() > 60);
    // A wall that is not closed and not free at its ends has a post at each end (it meets other walls).
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": BRICK, "height": 2500})).unwrap();
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    assert_eq!(t["wallLayers"].as_array().unwrap().iter().find(|l| l["layer"] == json!("Clay brick")).unwrap()["posts"], json!(2));
}

fn clashes(s: &mut Session) -> Vec<(String, String)> {
    let r = s.execute("clashes", &json!({})).unwrap();
    let kind = |c: &Value, k: usize| c["kinds"][k].as_str().unwrap().to_string();
    r["runs"].as_array().unwrap().iter().map(|c| (kind(c, 0).min(kind(c, 1)), kind(c, 0).max(kind(c, 1)))).collect()
}

#[test]
fn networks_at_the_same_height_clash_and_what_is_joined_or_apart_does_not() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0], [6000, 5000]], "width": 400, "height": 300, "altitude": 2.5})).unwrap();
    assert!(clashes(&mut s).is_empty(), "an elbow joins two ducts");
    // Under the duct, then through it.
    let pipe = |s: &mut Session, y: f64, altitude: Option<f64>| {
        let p = json!({"points": [[3000.0, y - 1000.0], [3000.0, y + 1000.0]], "service": "coldWater", "dn": 32, "altitude": altitude});
        s.execute("pipeadd", &p).unwrap()["handles"][0].clone()
    };
    let h = pipe(&mut s, 0.0, Some(2.3));
    assert!(clashes(&mut s).is_empty());
    s.execute("pipeedit", &json!({"handle": h, "altitude": 2.6})).unwrap();
    assert_eq!(clashes(&mut s), [("duct".to_string(), "pipe".to_string())]);
    // One with no altitude is not compared, and is counted.
    s.execute("pipeedit", &json!({"handle": h, "altitude": null})).unwrap();
    let r = s.execute("clashes", &json!({})).unwrap();
    assert!(r["runs"].as_array().unwrap().is_empty() && r["noAltitude"] == 1, "{r}");
    // A tee of the same water is no clash; other water at that height is.
    let main = s.execute("pipeadd", &json!({"points": [[0, 9000], [6000, 9000]], "service": "coldWater", "dn": 40, "altitude": 2.6})).unwrap();
    assert_eq!(main["handles"].as_array().unwrap().len(), 1);
    s.execute("pipeadd", &json!({"points": [[2000, 9000], [2000, 10000]], "service": "coldWater", "dn": 20, "altitude": 2.6})).unwrap();
    assert!(clashes(&mut s).is_empty());
    s.execute("pipeadd", &json!({"points": [[4000, 8000], [4000, 10000]], "service": "hotWater", "dn": 32, "altitude": 2.6})).unwrap();
    assert_eq!(clashes(&mut s), [("pipe".to_string(), "pipe".to_string())]);
}

#[test]
fn a_unit_keeps_the_pipes_that_go_to_it_and_clashes_with_those_that_go_through() {
    let mut s = metric();
    s.execute("equipmentadd", &json!({"at": [0, 0], "kind": "cassette", "altitude": 2.5})).unwrap();
    s.execute("pipeadd", &json!({"points": [[3000, 0], [200, 0]], "service": "chilledWater", "dn": 25, "altitude": 2.6})).unwrap();
    assert!(clashes(&mut s).is_empty(), "it ends in the unit");
    s.execute("pipeadd", &json!({"points": [[100, -3000], [100, 3000]], "service": "wasteWater", "dn": 50, "altitude": 2.6})).unwrap();
    assert!(clashes(&mut s).contains(&("pipe".to_string(), "unit".to_string())));
    // A ducted unit with the duct that leaves its plenum.
    s.execute("equipmentadd", &json!({"at": [20000, 0], "kind": "ducted", "altitude": 2.7})).unwrap();
    let unit = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::equipment_of(e).filter(|q| q.kind.takes_ducts())).unwrap();
    let face = unit.width_mm / 2.0 + unit.plenum_mm;
    let before = clashes(&mut s).len();
    s.execute("ductadd", &json!({"points": [[20000.0, -face], [20000.0, -face - 3000.0]], "width": 600, "height": 200, "altitude": 2.75})).unwrap();
    assert_eq!(clashes(&mut s).len(), before);
    // A beam above them all: clear, then low enough to be met.
    let beam = s.execute("beamadd", &json!({"points": [[1500, -3000], [1500, 3000]], "section": "IPE 240", "elevation": 3.0})).unwrap()["handles"][0]
        .clone();
    assert!(!clashes(&mut s).iter().any(|c| c.0 == "beam"));
    s.execute("structedit", &json!({"handle": beam, "elevation": 2.5})).unwrap();
    assert!(clashes(&mut s).contains(&("beam".to_string(), "pipe".to_string())));
}

#[test]
fn clashes_are_the_same_in_inches_and_in_a_mirrored_plan() {
    let count = |inches: bool, side: f64| {
        let mut s = metric();
        if inches {
            *s.doc_mut().unwrap() = Drawing::new_imperial();
        }
        let u = if inches { 1.0 / 25.4 } else { 1.0 };
        let at = |x: f64, y: f64| json!([x * u * side, y * u]);
        s.execute("beamadd", &json!({"points": [at(0.0, 0.0), at(6000.0, 0.0)], "section": "IPE 240", "elevation": 2.5})).unwrap();
        s.execute("pipeadd", &json!({"points": [at(5000.0, -1000.0), at(5000.0, 1000.0)], "service": "coldWater", "dn": 32, "altitude": 2.6}))
            .unwrap();
        s.execute("pipeadd", &json!({"points": [at(7000.0, -1000.0), at(7000.0, 1000.0)], "service": "coldWater", "dn": 32, "altitude": 2.6}))
            .unwrap();
        clashes(&mut s).len()
    };
    assert_eq!([count(false, 1.0), count(true, 1.0), count(false, -1.0), count(true, -1.0)], [1; 4]);
}

#[test]
fn one_altitude_is_given_to_all_that_have_none_and_one_undo_takes_it_back() {
    let mut s = metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]], "diameter": 250})).unwrap();
    let kept = s.execute("ductadd", &json!({"points": [[0, 3000], [6000, 3000]], "diameter": 250, "altitude": 3.1})).unwrap();
    s.execute("pipeadd", &json!({"points": [[3000, -1000], [3000, 1000]], "service": "coldWater", "dn": 32})).unwrap();
    s.execute("pipeadd", &json!({"points": [[0, 6000], [6000, 6000]], "service": "wasteWater", "dn": 100, "slope": 2})).unwrap();
    s.execute("trunkingadd", &json!({"points": [[0, 8000], [6000, 8000]]})).unwrap();
    s.execute("equipmentadd", &json!({"at": [20000, 0], "kind": "chiller"})).unwrap();
    let before = s.execute("clashes", &json!({})).unwrap();
    let r = s.execute("altitudefill", &json!({"altitude": 2.7})).unwrap();
    assert_eq!(r, json!({"changed": 3, "drains": 1, "units": 1}));
    let after = s.execute("clashes", &json!({})).unwrap();
    assert!(before["runs"].as_array().unwrap().is_empty() && after["runs"].as_array().unwrap().len() == 1, "{after}");
    let level = |s: &Session, h: &Value| {
        let h = u64::from_str_radix(h.as_str().unwrap(), 16).unwrap();
        cadcraft_doc::duct_of(s.doc().unwrap().entity(cadcraft_doc::Handle(h)).unwrap()).unwrap().level_mm
    };
    assert_eq!(level(&s, &kept["handles"][0]), Some(3100.0), "a given altitude is never changed");
    assert_eq!(s.execute("altitudefill", &json!({})).unwrap()["changed"], 0);
    s.execute("undo", &json!({})).unwrap();
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.execute("clashes", &json!({})).unwrap()["noAltitude"], before["noAltitude"]);
    assert!(s.execute("altitudefill", &json!({"altitude": -1})).is_err());
}

/// The texts of the opening dimensions, whatever way the wall was drawn: their size is the one asked, they read from the bottom or the right of the
/// sheet, and a window says its sill.
#[test]
fn opening_dimensions_are_as_high_as_asked_read_the_right_way_up_and_say_the_sill() {
    use cadcraft_doc::EntityKind;
    // Drawn each way along both axes.
    for (points, flat) in [([[0, 0], [6000, 0]], true), ([[6000, 0], [0, 0]], true), ([[0, 0], [0, 6000]], false), ([[0, 6000], [0, 0]], false)] {
        let mut s = metric();
        let w = s.execute("walladd", &json!({"points": points, "style": BRICK, "height": 2500})).unwrap()["handle"].clone();
        s.execute("openingadd", &json!({"wall": w, "distance": 1500, "from": "start", "type": "door"})).unwrap();
        s.execute("openingadd", &json!({"wall": w, "distance": 4000, "from": "start", "type": "window", "sill": 900})).unwrap();
        let r = s.execute("openingdims", &json!({"lang": "fr", "textHeight": 180})).unwrap();
        assert_eq!((r["heights"].as_u64(), r["sills"].as_u64()), (Some(2), Some(1)));
        let d = s.doc().unwrap();
        let mut seen = Vec::new();
        for e in d.model.iter() {
            match &e.kind {
                EntityKind::Text(t) => {
                    let turn = t.rotation.to_degrees().rem_euclid(360.0);
                    let right_way = if t.value.starts_with(['P', 'F']) || flat { 0.0 } else { 90.0 };
                    assert!((turn - right_way).abs() < 1e-6, "{} is turned {turn}", t.value);
                    seen.push(t.value.clone());
                }
                EntityKind::Dimension(m) => {
                    let mut style = d.dim_style(&m.style).unwrap().clone();
                    style.apply_fields(&m.overrides);
                    assert!((style.text_height * style.scale - 180.0).abs() < 1e-6);
                }
                _ => {}
            }
        }
        assert!(seen.iter().any(|t| t == "Al. 90"), "{seen:?}");
    }
}
