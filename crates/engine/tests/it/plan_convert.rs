//! Converting a whole plan drawn elsewhere: each layer and block gets a role from its name, doubts are reported, a role can be changed,
//! and the conversion makes the CADCraft objects.

use std::sync::Arc;

use cadcraft_doc::{Block, Drawing, Entity, EntityKind, Handle, Line};
use cadcraft_engine::Session;
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

fn plan() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let d = s.doc_mut().unwrap();
    for name in ["Canapé 3 places", "Lavabo", "Bloc anonyme"] {
        let mut b = Block::new(name);
        let line = |a: (f64, f64), z: (f64, f64)| Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(z.0, z.1, 0.0) }));
        let (w, h) = if name.starts_with("Canap") { (2000.0, 900.0) } else { (600.0, 450.0) };
        for (a, z) in [((0.0, 0.0), (w, 0.0)), ((w, 0.0), (w, h)), ((w, h), (0.0, h)), ((0.0, h), (0.0, 0.0))] {
            b.entities.push(line(a, z));
        }
        d.blocks.insert(name.into(), Arc::new(b));
    }
    s
}

fn on(s: &mut Session, layer: &str, command: &str, params: Value) {
    s.execute("layer", &json!({ "name": layer })).ok();
    s.execute("setvar", &json!({ "name": "CLAYER", "value": layer })).ok();
    s.execute(command, &params).unwrap();
}

fn drawn(s: &mut Session) {
    for (y, layer) in [(0.0, "A-MURS"), (200.0, "A-MURS")] {
        on(s, layer, "line", json!({ "points": [[0, y], [5000, y]] }));
    }
    for (y, layer) in [(4000.0, "A-MURS"), (4200.0, "A-MURS")] {
        on(s, layer, "line", json!({ "points": [[0, y], [5000, y]] }));
    }
    on(s, "TOIT", "pline", json!({ "points": [[0, 0], [5000, 0], [5000, 4200], [0, 4200]], "closed": true }));
    on(s, "POTEAUX", "circle", json!({ "center": [1000, 1000], "radius": 150 }));
    on(s, "MOBILIER", "insert", json!({ "name": "Canapé 3 places", "at": [1000, 1500] }));
    on(s, "MOBILIER", "insert", json!({ "name": "Bloc anonyme", "at": [3000, 1500] }));
    on(s, "SANITAIRES", "insert", json!({ "name": "Lavabo", "at": [4000, 3000] }));
    on(s, "COTES", "line", json!({ "points": [[0, -500], [5000, -500]] }));
    on(s, "Calque 12", "line", json!({ "points": [[0, -900], [5000, -900]] }));
}

fn role_of(r: &Value, list: &str, name: &str) -> (String, String, Option<String>) {
    let row = r[list].as_array().unwrap().iter().find(|x| x["name"] == json!(name)).unwrap_or_else(|| panic!("{name} is listed"));
    (row["role"].as_str().unwrap().into(), row["how"].as_str().unwrap().into(), row["doubt"].as_str().map(str::to_string))
}

#[test]
fn each_layer_and_block_gets_a_role_from_its_name_and_what_says_nothing_is_flagged() {
    let mut s = plan();
    drawn(&mut s);
    let r = s.execute("planconvert", &json!({})).unwrap();
    for (layer, role) in [("A-MURS", "wall"), ("TOIT", "roof"), ("POTEAUX", "column"), ("MOBILIER", "furniture"), ("SANITAIRES", "sanitary"), ("COTES", "ignore")] {
        assert_eq!(role_of(&r, "layers", layer).0, role, "{layer}");
    }
    // A layer whose name says nothing is not converted, and the caller is told.
    assert_eq!(role_of(&r, "layers", "Calque 12"), ("none".into(), "none".into(), None));
    assert!(r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == json!("unknownLayers")));
    // Blocks: by their own name, else by their layer, marked as a doubt.
    assert_eq!(role_of(&r, "blocks", "Canapé 3 places").0, "furniture");
    assert_eq!(role_of(&r, "blocks", "Lavabo").0, "sanitary");
    assert_eq!(role_of(&r, "blocks", "Bloc anonyme"), ("furniture".into(), "content".into(), Some("fromLayer".into())));
    // Nothing was changed by looking.
    assert!(s.doc().unwrap().model.iter().all(|e| e.common.layer != "A-CONVERT-OLD"));
}

#[test]
fn a_layer_whose_content_does_not_fit_its_name_is_doubtful_and_a_role_can_be_chosen() {
    let mut s = plan();
    drawn(&mut s);
    // A roof layer with no closed outline.
    on(&mut s, "TOIT-LIGNES", "line", json!({ "points": [[0, 0], [100, 100]] }));
    let r = s.execute("planconvert", &json!({})).unwrap();
    assert_eq!(role_of(&r, "layers", "TOIT-LIGNES"), ("roof".into(), "name".into(), Some("noClosed".into())));
    // Chosen by hand instead.
    let r = s.execute("planconvert", &json!({ "layers": { "Calque 12": "beam" } })).unwrap();
    assert_eq!(role_of(&r, "layers", "Calque 12").0, "beam");
    assert_eq!(role_of(&r, "layers", "Calque 12").1, "chosen");
    assert!(s.execute("planconvert", &json!({ "layers": { "Calque 12": "castle" } })).is_err());
}

#[test]
fn converting_makes_the_objects_in_one_undo_step_and_sets_the_blocks_aside() {
    let mut s = plan();
    drawn(&mut s);
    let before = s.doc().unwrap().model.len();
    let r = s.execute("planconvert", &json!({ "apply": true, "layers": { "Calque 12": "none" } })).unwrap();
    let done = r["done"].as_array().unwrap();
    let made = |role: &str| done.iter().find(|d| d["role"] == json!(role)).map_or(0, |d| d["made"].as_u64().unwrap());
    assert_eq!(made("wall"), 2, "{done:?}");
    assert_eq!(made("roof"), 1, "{done:?}");
    assert_eq!(made("column"), 1, "{done:?}");
    assert_eq!(made("furniture"), 2, "{done:?}");
    assert_eq!(made("sanitary"), 1, "{done:?}");
    assert!(s.doc().unwrap().model.len() > before);
    // The converted blocks are on a frozen layer of their own, not erased.
    let d = s.doc().unwrap();
    assert!(d.layer("A-CONVERT-OLD").unwrap().frozen);
    assert!(d.model.iter().any(|e| e.common.layer == "A-CONVERT-OLD"));
    // One Undo takes the whole conversion back.
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().model.len(), before);
}

#[test]
fn doors_drawn_as_a_swing_arc_become_doors_on_the_wall_they_stand_in() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for y in [0.0, 200.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [5000, y]] }));
    }
    // The leaf closed along the wall, hinged at 1000: the arc it sweeps open.
    on(&mut s, "A-PORTE", "arc", json!({ "center": [1000, 100], "radius": 900, "start": 0, "end": 90 }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["wall", "door"] })).unwrap();
    let door = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "door").expect("the doors step ran");
    assert_eq!(door["made"], json!(1), "{r}");
    assert_eq!(s.execute("archtakeoff", &json!({})).unwrap()["totals"]["doors"], json!(1));
    // Its width is the arc's radius.
    let w = s.execute("archtakeoff", &json!({})).unwrap()["openings"][0]["widthMm"].as_f64().unwrap();
    assert!((w - 900.0).abs() < 1.0, "{w}");
}

#[test]
fn walls_take_the_library_style_nearest_their_thickness_and_their_layer_is_turned_off() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // A thin partition (70 mm between its faces) and a thick wall (330 mm).
    for (y, x1) in [(0.0, 3000.0), (70.0, 3000.0)] {
        on(&mut s, "A-CLOISON", "line", json!({ "points": [[0, y], [x1, y]] }));
    }
    for y in [2000.0, 2330.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [6000, y]] }));
    }
    let listed = s.execute("wallconvert", &json!({ "layers": ["A-CLOISON", "A-MURS"] })).unwrap();
    let style_of = |t: f64| listed["groups"].as_array().unwrap().iter().find(|g| (g["thickness"].as_f64().unwrap() - t).abs() < 1.0).map(|g| g["style"].as_str().unwrap().to_string());
    assert_eq!(style_of(70.0).as_deref(), Some("Partition 72/48"), "{listed}");
    assert_eq!(style_of(330.0).as_deref(), Some("Concrete block 200 + EPS 100 + plasterboard"), "{listed}");
    // A style chosen for a thickness wins.
    let chosen = s.execute("wallconvert", &json!({ "layers": ["A-CLOISON"], "styles": { "70": "Plaster block 70" } })).unwrap();
    assert_eq!(chosen["groups"][0]["style"], json!("Plaster block 70"));
    // Converting: the walls are made with those styles and the layers they came from are turned off.
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["wall"] })).unwrap();
    let off: Vec<&str> = r["turnedOff"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(off.contains(&"A-MURS") && off.contains(&"A-CLOISON"), "{r}");
    assert!(!s.doc().unwrap().layer("A-MURS").unwrap().on);
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let styles: Vec<&str> = t["walls"].as_array().unwrap().iter().filter_map(|w| w["style"].as_str()).collect();
    assert!(styles.contains(&"Partition 72/48"), "{styles:?}");
    // One undo gives the layers back.
    s.cmdline("u").unwrap();
    assert!(s.doc().unwrap().layer("A-MURS").unwrap().on);
}

#[test]
fn doors_and_windows_wait_for_the_walls() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    on(&mut s, "A-PORTE", "arc", json!({ "center": [1000, 100], "radius": 900, "start": 0, "end": 90 }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["door"] })).unwrap();
    let door = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "door").unwrap();
    assert_eq!(door["made"], json!(0), "{r}");
    assert!(door["notes"][0].as_str().unwrap().contains("convert the walls first"), "{r}");
}

#[test]
fn furniture_drawn_as_closed_outlines_becomes_furniture() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    on(&mut s, "A-MOBILIER", "pline", json!({ "points": [[0, 0], [1600, 0], [1600, 900], [0, 900]], "closed": true }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["furniture"] })).unwrap();
    let f = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "furniture").unwrap();
    assert_eq!(f["made"], json!(1), "{r}");
}

#[test]
fn a_door_drawn_as_its_leaf_rectangle_in_a_wall_gap_becomes_a_door_and_closes_the_gap() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // A wall of two faces that stops 1 m at the doorway, and the leaf drawn as a thin rectangle in it.
    for y in [0.0, 200.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [2000, y]] }));
        on(&mut s, "A-MURS", "line", json!({ "points": [[3000, y], [5000, y]] }));
    }
    on(&mut s, "A-PORTE", "pline", json!({ "points": [[2050, 80], [2950, 80], [2950, 120], [2050, 120]], "closed": true }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["wall", "door"] })).unwrap();
    let door = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "door").unwrap();
    assert_eq!(door["made"], json!(1), "{r}");
    let w = s.execute("archtakeoff", &json!({})).unwrap()["openings"][0]["widthMm"].as_f64().unwrap();
    // A leaf 900 long in a gap of 1000: the door is no wider than the gap.
    assert!((500.0..=1000.0).contains(&w), "{w}");
}

#[test]
fn a_wall_drawn_with_one_line_is_made_only_when_a_thickness_is_given() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    on(&mut s, "A-MURS", "line", json!({ "points": [[0, 0], [4000, 0]] }));
    assert_eq!(s.execute("wallconvert", &json!({ "layers": ["A-MURS"] })).unwrap()["walls"].as_array().unwrap().len(), 0);
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "single": 100 })).unwrap();
    let w = &r["walls"].as_array().unwrap()[0];
    assert_eq!(w["thickness"], json!(100.0), "{r}");
    assert!(s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "single": 5 })).is_err());
}

#[test]
fn converted_walls_take_their_layer_colour_whatever_the_current_colour() {
    let mut s = plan();
    drawn(&mut s);
    s.execute("setvar", &json!({"name": "CECOLOR", "value": 7})).unwrap();
    s.execute("planconvert", &json!({"apply": true, "roles": ["wall"]})).unwrap();
    let d = s.doc().unwrap();
    let wall = d.model.iter().find(|e| matches!(&e.kind, EntityKind::Insert(_)) && e.common.layer == "A-WALL");
    assert!(wall.is_some_and(|e| e.common.color == cadcraft_color::Color::ByLayer));
}

#[test]
fn pieces_the_user_says_go_together_are_added_up_into_one_wall_made_of_their_layers() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // 340 mm: a render coat of 20, a brick of 200 and a lining of 120, a line at each face of each.
    for y in [0.0, 20.0, 220.0, 340.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [5000, y]] }));
    }
    // As found, the pieces are listed apart; the user says which go together, or all of them are added up.
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"] })).unwrap();
    let thick: Vec<f64> = r["groups"].as_array().unwrap().iter().map(|g| g["thickness"].as_f64().unwrap()).collect();
    assert_eq!(thick, [120.0, 220.0], "{r}");
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "combine": [["120", "220"]] })).unwrap();
    let groups = r["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{r}");
    assert_eq!(groups[0]["thickness"], json!(340.0), "{r}");
    let layers: Vec<f64> = groups[0]["layers"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert_eq!(layers.len(), 3, "{r}");
    assert!((layers.iter().sum::<f64>() - 340.0).abs() < 1.0, "{layers:?}");
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "combine": [["60", "70"]] })).unwrap();
    assert_eq!(r["groups"].as_array().unwrap().len(), 2, "other thicknesses are not added up: {r}");
    assert_eq!(s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "stack": true })).unwrap()["groups"].as_array().unwrap().len(), 1);
    // Each layer given its type: the wall is made of them.
    let made = s
        .execute(
            "wallconvert",
            &json!({ "layers": ["A-MURS"], "apply": true, "combine": [["120", "220"]], "layerTypes": { "340": ["Exterior render", "Clay brick", "Glass wool"] } }),
        )
        .unwrap();
    let style = made["groups"][0]["style"].as_str().unwrap();
    assert!(style.contains("Exterior render") && style.contains("Glass wool"), "{style}");
    let names: Vec<String> = s.doc().unwrap().wall_style(style).unwrap().components.iter().map(|c| c.name.clone()).collect();
    assert_eq!(names, ["Exterior render", "Clay brick", "Glass wool"]);
}

#[test]
fn a_partition_drawn_with_a_line_at_each_layer_is_one_wall_from_face_to_face() {
    // Board 15 | wool 40 | board 15: four lines, 70 mm in all. Each line pairs with the nearest one at least 50 mm away, which makes two walls of
    // 55 mm, 15 mm apart: the wall is the two together, not the first of them.
    let mut s = plan();
    for y in [0.0, 15.0, 55.0, 70.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [4000, y]] }));
    }
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"] })).unwrap();
    let groups = r["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{r}");
    assert_eq!(groups[0]["thickness"].as_f64(), Some(70.0), "{r}");
    assert_eq!(groups[0]["layers"], json!([15.0, 40.0, 15.0]), "{r}");
}

#[test]
fn a_stretch_of_a_thick_wall_without_its_lining_is_part_of_that_wall() {
    // 340 mm over 5 m, then 1.2 m past a 1 m opening where only the render and the brick are drawn (the lining stops at the opening).
    let mut s = plan();
    for y in [0.0, 20.0, 220.0, 340.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [5000, y]] }));
    }
    for y in [0.0, 20.0, 220.0] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[6000, y], [7200, y]] }));
    }
    let r = s.execute("wallconvert", &json!({ "layers": ["A-MURS"], "stack": true })).unwrap();
    let groups = r["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{r}");
    assert_eq!(groups[0]["thickness"].as_f64(), Some(340.0), "{r}");
    assert_eq!(groups[0]["count"].as_u64(), Some(2), "{r}");
}

#[test]
fn a_furniture_block_becomes_the_model_the_user_chose() {
    let mut s = plan();
    on(&mut s, "MOBILIER", "insert", json!({ "name": "Bloc anonyme", "at": [3000, 1500] }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["furniture"], "furnitureModels": { "Bloc anonyme": "table6" } })).unwrap();
    let f = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "furniture").unwrap();
    assert_eq!(f["made"], json!(1), "{r}");
    let made = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::furniture_of(e)).expect("a piece of furniture");
    assert_eq!(made.model, "table6");
}

#[test]
fn slabs_roofs_and_columns_drawn_with_hatches_lines_or_open_shapes_are_converted() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // A roof drawn as its outline and its ridge, in lines; a column drawn as four lines; a slab as a hatched area.
    for (a, b) in [([0, 0], [8000, 0]), ([8000, 0], [8000, 5000]), ([8000, 5000], [0, 5000]), ([0, 5000], [0, 0]), ([0, 2500], [8000, 2500])] {
        on(&mut s, "A-TOIT", "line", json!({ "points": [a, b] }));
    }
    for (a, b) in [([0, 0], [300, 0]), ([300, 0], [300, 300]), ([300, 300], [0, 300]), ([0, 300], [0, 0])] {
        on(&mut s, "S-POTEAUX", "line", json!({ "points": [a, b] }));
    }
    on(&mut s, "BORD", "pline", json!({ "points": [[0, 6000], [4000, 6000], [4000, 9000], [0, 9000]], "closed": true }));
    on(&mut s, "A-DALLES", "hatch", json!({ "points": [[2000, 7500]], "pattern": "SOLID" }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["roof", "column", "slab"] })).unwrap();
    let made = |role: &str| r["done"].as_array().unwrap().iter().find(|d| d["role"] == role).map(|d| d["made"].as_u64().unwrap_or(0));
    assert_eq!(made("roof"), Some(1), "{r}");
    assert_eq!(made("column"), Some(1), "{r}");
    assert_eq!(made("slab"), Some(1), "{r}");
}

#[test]
fn a_sanitary_block_becomes_the_fixture_the_user_chose_even_when_its_name_says_nothing() {
    let mut s = plan();
    on(&mut s, "SANITAIRES", "insert", json!({ "name": "Bloc anonyme", "at": [3000, 1500] }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["sanitary"], "blocks": { "Bloc anonyme": "sanitary" }, "sanitaryKinds": { "Bloc anonyme": "shower" } })).unwrap();
    let f = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "sanitary").unwrap();
    assert_eq!(f["made"], json!(1), "{r}");
    let made = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::sanitary_of(e)).expect("a fixture");
    assert_eq!(made.kind, cadcraft_doc::SanitaryKind::Shower);
}

/// A plan's wall lines stop at its windows and doors: each opening goes where its block is, in the gap, and the wall runs through; whether
/// the block's insertion point is at one end of the gap or in its middle.
#[test]
fn door_and_window_blocks_in_the_gaps_of_a_wall_stay_where_they_are_drawn() {
    use cadcraft_doc::{Arc as ArcShape, opening_of, wall_of};
    use cadcraft_geom::Vec2;
    for middle in [false, true] {
        let mut s = plan();
        let d = s.doc_mut().unwrap();
        let line = |a: (f64, f64), z: (f64, f64)| Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(z.0, z.1, 0.0) }));
        let x0 = if middle { -600.0 } else { 0.0 };
        let mut window = Block::new("FENETRE_120");
        for y in [-100.0, 0.0, 100.0] {
            window.entities.push(line((x0, y), (x0 + 1200.0, y)));
        }
        d.blocks.insert(window.name.clone(), Arc::new(window));
        let mut door = Block::new("PORTE_90");
        door.entities.push(line((0.0, 0.0), (0.0, 900.0)));
        let swing = ArcShape { center: Vec3::ZERO, radius: 900.0, start: 0.0, end: std::f64::consts::FRAC_PI_2 };
        door.entities.push(Entity::new(Handle(0), EntityKind::Arc(swing)));
        d.blocks.insert(door.name.clone(), Arc::new(door));
        for y in [0.0, 200.0] {
            for (a, b) in [(0, 2000), (3200, 6000), (6900, 10000)] {
                on(&mut s, "MURS", "line", json!({ "points": [[a, y], [b, y]] }));
            }
        }
        on(&mut s, "FENETRES", "insert", json!({ "name": "FENETRE_120", "at": [2000.0 - x0, 100] }));
        on(&mut s, "PORTES", "insert", json!({ "name": "PORTE_90", "at": [6000, 100] }));
        s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
        let d = s.doc().unwrap();
        let mut at: Vec<(f64, f64)> = d
            .model
            .iter()
            .filter(|e| opening_of(e).is_some())
            .filter_map(|e| match &e.kind {
                EntityKind::Insert(i) => Some((i.insert.x, opening_of(e)?.width_mm)),
                _ => None,
            })
            .collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(at.len(), 2, "{at:?}");
        assert!((at[0].0 - 2600.0).abs() < 60.0 && (at[1].0 - 6450.0).abs() < 60.0, "each in its own gap: {at:?}");
        assert!(at[0].1 > 1000.0 && at[1].1 > 700.0, "as wide as drawn: {at:?}");
        for x in [2100.0, 2600.0, 3100.0, 6100.0, 6450.0, 6800.0] {
            let p = Vec2::new(x, 100.0);
            let hit = d.wall_under(p, 1e-6).filter(|h| h.foot.dist(p) < 1.0);
            assert!(hit.is_some_and(|h| d.entity(h.wall).is_some_and(|e| wall_of(e).is_some())), "no wall at {x}");
        }
    }
}

/// « Murs porteurs » are walls and not « portes »; « Fen » is a window; a door on a layer of doors and windows stays a door.
#[test]
fn bearing_walls_are_no_doors_and_a_block_says_what_it_is_before_its_layer() {
    use cadcraft_doc::{OpeningKind, opening_of};
    let mut s = plan();
    let d = s.doc_mut().unwrap();
    for (name, w) in [("Porte 83", 830.0), ("Fen 140", 1400.0)] {
        let mut b = Block::new(name);
        b.entities.push(Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(w, 0.0, 0.0) })));
        d.blocks.insert(b.name.clone(), Arc::new(b));
    }
    for (a, b) in [(0, 2000), (2830, 5000), (6400, 9000)] {
        on(&mut s, "A-Murs porteurs", "rectang", json!({ "p1": [a, 0], "p2": [b, 300] }));
    }
    for (name, x) in [("Porte 83", 2000), ("Fen 140", 5000)] {
        on(&mut s, "Portes et fenetres", "insert", json!({ "name": name, "at": [x, 150] }));
    }
    let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
    assert_eq!(role_of(&r, "layers", "A-Murs porteurs").0, "wall");
    assert_eq!((role_of(&r, "blocks", "Porte 83").0, role_of(&r, "blocks", "Fen 140").0), ("door".into(), "window".into()));
    let mut kinds: Vec<_> = s.doc().unwrap().model.iter().filter_map(opening_of_kind).collect();
    kinds.sort_by_key(|k| *k == OpeningKind::Window);
    assert_eq!(kinds, [OpeningKind::Door, OpeningKind::Window], "{r}");
    fn opening_of_kind(e: &std::sync::Arc<Entity>) -> Option<OpeningKind> {
        opening_of(e).map(|o| o.kind)
    }
}

/// Walls drawn as closed outlines: a partition that ends against a window does not keep the window out of its wall, and the short return
/// beside a door does not make the wall it ends thicker.
#[test]
fn a_partition_against_a_window_and_a_return_beside_a_door_leave_the_wall_as_it_is() {
    use cadcraft_doc::{opening_of, wall_of};
    let mut s = plan();
    let mut b = Block::new("Fen 140");
    b.entities.push(Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(-700.0, 0.0, 0.0), b: Vec3::new(700.0, 0.0, 0.0) })));
    s.doc_mut().unwrap().blocks.insert(b.name.clone(), Arc::new(b));
    // West wall 300 thick with its return of 100 at the foot, then the north wall with a gap from 5600 to 7000 and a partition ending in it.
    let west = json!([[0, 0], [400, 0], [400, 300], [300, 300], [300, 8700], [5600, 8700], [5600, 9000], [0, 9000]]);
    on(&mut s, "MURS", "pline", json!({ "points": west, "closed": true }));
    on(&mut s, "MURS", "rectang", json!({ "p1": [7000, 8700], "p2": [12000, 9000] }));
    on(&mut s, "MURS", "rectang", json!({ "p1": [5950, 300], "p2": [6050, 8700] }));
    on(&mut s, "MENUISERIES", "insert", json!({ "name": "Fen 140", "at": [6300, 8850] }));
    let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.model.iter().filter(|e| opening_of(e).is_some()).count(), 1, "{}", r["done"]);
    let thick = |x: f64, y: f64| d.wall_under(cadcraft_geom::Vec2::new(x, y), 1.0).and_then(|h| wall_of(d.entity(h.wall)?)).map(|w| w.style.thickness());
    assert!(thick(150.0, 5000.0).is_some_and(|t| t < 350.0) && thick(6300.0, 8850.0).is_some_and(|t| t > 200.0), "{:?}", thick(150.0, 5000.0));
}

/// The outline of a room follows the inner face of its wall straight past a window: no zigzag in the window's reveal.
#[test]
fn the_outline_of_a_room_with_a_window_has_four_corners() {
    use cadcraft_geom::Vec2;
    // The window in the middle of the bottom wall, then in its left corner, where a sorted walk begins.
    for cx in [3000.0, 1500.0] {
    let mut s = plan();
    let d = s.doc_mut().unwrap();
    let line = |a: (f64, f64), z: (f64, f64)| Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(z.0, z.1, 0.0) }));
    let mut window = Block::new("FENETRE");
    for y in [-100.0, 0.0, 100.0] {
        window.entities.push(line((-600.0, y), (600.0, y)));
    }
    d.blocks.insert(window.name.clone(), Arc::new(window));
    // A room of 6000 by 4000 inside walls of 200; the bottom wall stops at a window of 1200.
    for y in [0.0, 200.0] {
        for (a, b) in [(0.0, cx - 600.0), (cx + 600.0, 6200.0)] {
            on(&mut s, "MURS", "line", json!({ "points": [[a, y], [b, y]] }));
        }
    }
    on(&mut s, "MURS", "line", json!({ "points": [[0, 4200], [6200, 4200]] }));
    on(&mut s, "MURS", "line", json!({ "points": [[0, 4400], [6200, 4400]] }));
    for x in [0, 200, 6000, 6200] {
        on(&mut s, "MURS", "line", json!({ "points": [[x, 0], [x, 4400]] }));
    }
    on(&mut s, "FENETRES", "insert", json!({ "name": "FENETRE", "at": [cx, 100] }));
    on(&mut s, "TEXTE", "text", json!({ "at": [2500, 2000], "height": 200, "text": "SEJOUR" }));
    s.execute("planconvert", &json!({ "apply": true })).unwrap();
    let d = s.doc().unwrap();
    let room = d.model.iter().find(|e| cadcraft_doc::space_of(e).is_some()).expect("a room");
    let outline: Vec<Vec2> = d.space_outline_world(room.handle).unwrap();
    assert_eq!(outline.len(), 4, "{outline:?}");
    }
}

/// The walls of one building all have their exterior layer outside, whichever way their lines were drawn.
#[test]
fn the_insulated_side_of_every_exterior_wall_faces_outward() {
    use cadcraft_doc::wall_of;
    let mut s = plan();
    // 4340 by 3340 outside; lines at the faces and at 20, 220 in from the outside: render 20, brick 200, wool 120.
    for inset in [0.0, 20.0, 220.0, 340.0] {
        let (x0, y0, x1, y1) = (inset, inset, 4340.0 - inset, 3340.0 - inset);
        // The sides are drawn in different directions.
        for (a, b) in [((x0, y0), (x1, y0)), ((x1, y1), (x1, y0)), ((x1, y1), (x0, y1)), ((x0, y0), (x0, y1))] {
            on(&mut s, "MURS", "line", json!({ "points": [[a.0, a.1], [b.0, b.1]] }));
        }
    }
    let types = json!({ "340": ["Exterior render", "Clay brick", "Glass wool"] });
    s.execute("planconvert", &json!({ "apply": true, "rooms": false, "wallLayerTypes": types, "wallStack": true })).unwrap();
    let d = s.doc().unwrap();
    // The path is in the block's coordinates: from the point the wall was inserted at.
    let walls: Vec<_> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some((i.insert.xy(), wall_of(e)?)),
            _ => None,
        })
        .collect();
    assert_eq!(walls.len(), 4);
    let centre = cadcraft_geom::Vec2::new(2170.0, 1670.0);
    for (at, w) in walls {
        let (a, b) = (at + w.path[0], at + w.path[1]);
        let mid = (a + b) * 0.5;
        let left = cadcraft_geom::Vec2::new(-(b - a).y, (b - a).x);
        // The left of the path is the exterior face: it points away from the building's centre.
        assert!(left.dot(mid - centre) > 0.0, "{a:?} {b:?}");
        assert_eq!(w.style.components[0].thickness.round(), 20.0, "{:?}", w.style.components.iter().map(|c| c.thickness).collect::<Vec<_>>());
    }
}

/// A block with a projector written beside it stays its symbol, and a tiny contour on the roof layer is no roof.
#[test]
fn a_projector_stays_a_symbol_and_a_tiny_roof_outline_is_not_a_roof() {
    let mut s = plan();
    on(&mut s, "MOBILIER", "insert", json!({ "name": "Bloc anonyme", "at": [3000, 1500] }));
    on(&mut s, "MOBILIER", "text", json!({ "at": [3300, 1500], "height": 100, "text": "projecteur" }));
    on(&mut s, "TOIT", "pline", json!({ "points": [[0, 0], [20000, 0], [20000, 10000], [0, 10000]], "closed": true }));
    on(&mut s, "TOIT", "pline", json!({ "points": [[0, 0], [600, 0], [600, 400], [0, 400]], "closed": true }));
    let r = s.execute("planconvert", &json!({ "apply": true, "roles": ["furniture", "roof"] })).unwrap();
    let made = |role: &str| r["done"].as_array().unwrap().iter().find(|d| d["role"] == role).map(|d| d["made"].as_u64().unwrap_or(0));
    assert_eq!(made("furniture"), Some(0), "{r}");
    assert_eq!(made("roof"), Some(1), "{r}");
}

/// A U-shaped building has a court: the walls round the court have their exterior layer on the court side too, window or not.
#[test]
fn the_exterior_layer_is_outside_in_the_court_of_a_u_shaped_building() {
    use cadcraft_doc::wall_of;
    use cadcraft_geom::Vec2;
    let mut s = plan();
    let d = s.doc_mut().unwrap();
    let mut window = Block::new("FENETRE");
    for y in [-100.0, 0.0, 100.0] {
        window.entities.push(Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(-600.0, y, 0.0), b: Vec3::new(600.0, y, 0.0) })));
    }
    d.blocks.insert(window.name.clone(), Arc::new(window));
    let contour = |t: f64| {
        vec![(t, t), (12000.0 - t, t), (12000.0 - t, 9000.0 - t), (8000.0 + t, 9000.0 - t), (8000.0 + t, 4000.0 + t), (4000.0 - t, 4000.0 + t), (4000.0 - t, 9000.0 - t), (t, 9000.0 - t)]
    };
    for (k, inset) in [0.0, 20.0, 220.0, 340.0].into_iter().enumerate() {
        let c = contour(inset);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            // One side in two is drawn the other way round.
            let (a, b) = if (i + k) % 2 == 0 { (a, b) } else { (b, a) };
            on(&mut s, "MURS", "line", json!({ "points": [[a.0, a.1], [b.0, b.1]] }));
        }
    }
    on(&mut s, "FENETRES", "insert", json!({ "name": "FENETRE", "at": [6000, 170] }));
    let types = json!({ "340": ["Exterior render", "Clay brick", "Glass wool"] });
    s.execute("planconvert", &json!({ "apply": true, "rooms": false, "wallLayerTypes": types, "wallStack": true })).unwrap();
    let d = s.doc().unwrap();
    let outline: Vec<Vec2> = contour(0.0).iter().map(|p| Vec2::new(p.0, p.1)).collect();
    let inside = |p: Vec2| {
        (0..outline.len()).filter(|&i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        }).count() % 2 == 1
    };
    let walls: Vec<_> = d.model.iter().filter_map(|e| match &e.kind {
        EntityKind::Insert(i) => Some((i.insert.xy(), wall_of(e)?)),
        _ => None,
    }).collect();
    assert!(walls.len() >= 8, "{}", walls.len());
    for (at, w) in walls {
        let (a, b) = (at + w.path[0], at + w.path[1]);
        let left = Vec2::new(-(b - a).y, (b - a).x).normalized();
        assert!(!inside((a + b) * 0.5 + left * 300.0), "{a:?} {b:?}: the left face is inside the building");
    }
}

/// Windows drawn as lines (a frame, its glass, a sill) in the gaps the wall lines leave: one window per gap at the gap's width, the wall
/// whole through it; two windows beside a pier of 100; a gap with no window line stays a passage; a layer of window marks makes nothing;
/// and the same with the building askew on the page.
#[test]
fn windows_drawn_as_lines_in_the_gaps_of_a_wall_become_windows_as_wide_as_the_gap() {
    use cadcraft_doc::{OpeningKind, opening_of, wall_of};
    use cadcraft_geom::Vec2;
    for deg in [0.0_f64, 17.0] {
        let (c, sn) = (deg.to_radians().cos(), deg.to_radians().sin());
        let r = |x: f64, y: f64| [x * c - y * sn, x * sn + y * c];
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        for y in [0.0, 200.0] {
            for (a, b) in [(0.0, 2000.0), (3200.0, 3300.0), (4500.0, 6000.0), (7000.0, 9000.0)] {
                on(&mut s, "MURS", "line", json!({ "points": [r(a, y), r(b, y)] }));
            }
        }
        for (x0, x1) in [(2000.0, 3200.0), (3300.0, 4500.0)] {
            for y in [50.0, 100.0, 150.0] {
                on(&mut s, "FENETRES", "line", json!({ "points": [r(x0, y), r(x1, y)] }));
            }
            for x in [x0, x1] {
                on(&mut s, "FENETRES", "line", json!({ "points": [r(x, 0.0), r(x, 200.0)] }));
            }
            // The sill, longer than the gap, outside the wall.
            on(&mut s, "FENETRES", "line", json!({ "points": [r(x0 - 100.0, -60.0), r(x1 + 100.0, -60.0)] }));
        }
        // The gap from 6000 to 7000 has no window line, only a mark across it.
        on(&mut s, "Marques de fenêtre", "line", json!({ "points": [r(6500.0, -300.0), r(6500.0, 500.0)] }));
        let res = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
        assert_eq!(role_of(&res, "layers", "Marques de fenêtre").0, "ignore");
        let d = s.doc().unwrap();
        let widths: Vec<f64> = d.model.iter().filter_map(|e| opening_of(e)).filter(|o| o.kind == OpeningKind::Window).map(|o| o.width_mm).collect();
        assert_eq!(widths.len(), 2, "{deg}°: {widths:?} {}", res["done"]);
        assert!(widths.iter().all(|w| (1000.0..=1200.0 + 1.0).contains(w)), "{deg}°: {widths:?}");
        let wall_at = |x: f64| {
            let p = Vec2::new(r(x, 100.0)[0], r(x, 100.0)[1]);
            d.wall_under(p, 1e-6).filter(|h| h.foot.dist(p) < 1.0).is_some_and(|h| d.entity(h.wall).is_some_and(|e| wall_of(e).is_some()))
        };
        assert!(wall_at(2600.0) && wall_at(3900.0), "{deg}°: the wall runs through the windows");
        assert!(!wall_at(6500.0), "{deg}°: the gap without window lines stays a passage");
    }
}

/// A wall drawn as three layers side by side (180, 98 and 73), each with its gap at the same place and window lines across them all: one
/// window, in the thickest layer, and an opening without frame in the others, so the hole goes through the whole wall and is counted once.
#[test]
fn a_window_across_a_wall_drawn_in_several_layers_is_one_window() {
    use cadcraft_doc::{OpeningKind, opening_of};
    use cadcraft_geom::Vec2;
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for y in [0.0, 180.0, 278.0, 351.0] {
        for (a, b) in [(0.0, 3000.0), (4300.0, 8000.0)] {
            on(&mut s, "MURS", "line", json!({ "points": [[a, y], [b, y]] }));
        }
    }
    for y in [60.0, 120.0, 220.0, 320.0] {
        on(&mut s, "FENETRES", "line", json!({ "points": [[3000, y], [4300, y]] }));
    }
    for x in [3000.0, 4300.0] {
        on(&mut s, "FENETRES", "line", json!({ "points": [[x, 0], [x, 351]] }));
    }
    let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
    let d = s.doc().unwrap();
    let kinds: Vec<OpeningKind> = d.model.iter().filter_map(|e| opening_of(e)).map(|o| o.kind).collect();
    assert_eq!(kinds.iter().filter(|k| **k == OpeningKind::Window).count(), 1, "{kinds:?} {}", r["done"]);
    // Each layer is whole through the bay (the hole is the openings'), and each has one opening there.
    // ...with the layer's own thickness: a gap closed with the piece of the layer beside it leaves a slit in the facade.
    for (y, t) in [(90.0, 180.0), (229.0, 98.0), (314.5, 73.0)] {
        let p = Vec2::new(3650.0, y);
        let hit = d.wall_under(p, 1e-6).filter(|h| h.foot.dist(p) < 1.0);
        let thick = hit.and_then(|h| cadcraft_doc::wall_of(d.entity(h.wall)?)).map(|w| w.style.thickness());
        assert!(thick.is_some_and(|x| (x - t).abs() < 1.0), "layer {t} at {y}: {thick:?}");
    }
    assert_eq!(kinds.len(), 3, "one opening in each layer: {kinds:?}");
}

/// Two windows of the thick layer on either side of a pier face one wide gap of the thin layer: they stay two windows.
#[test]
fn two_windows_of_one_layer_facing_one_gap_of_another_stay_two() {
    use cadcraft_doc::{OpeningKind, opening_of};
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // A 180 mm layer (faces y = 0 and 180) with gaps 3000-3500 and 3900-4400 either side of a pier; a 98 mm layer (180 to 278) with one gap
    // 3000-4400 facing both.
    for y in [0.0, 180.0] {
        for (a, b) in [(0.0, 3000.0), (3500.0, 3900.0), (4400.0, 8000.0)] {
            on(&mut s, "MURS", "line", json!({ "points": [[a, y], [b, y]] }));
        }
    }
    for (a, b) in [(0.0, 3000.0), (4400.0, 8000.0)] {
        on(&mut s, "MURS", "line", json!({ "points": [[a, 278.0], [b, 278.0]] }));
    }
    for (a, b) in [(3000.0, 3500.0), (3900.0, 4400.0)] {
        for y in [40.0, 80.0] {
            on(&mut s, "FENETRES", "line", json!({ "points": [[a, y], [b, y]] }));
        }
    }
    on(&mut s, "FENETRES", "line", json!({ "points": [[3000, 250], [4400, 250]] }));
    let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
    let d = s.doc().unwrap();
    let kinds: Vec<OpeningKind> = d.model.iter().filter_map(|e| opening_of(e)).map(|o| o.kind).collect();
    assert_eq!(kinds.iter().filter(|k| **k == OpeningKind::Window).count(), 2, "{kinds:?} {}", r["done"]);
}

/// Two parallel lines on a layer that says nothing are ducts only when something of the plan says so.
#[test]
fn parallel_lines_on_a_silent_layer_are_no_duct_until_the_plan_says_so() {
    let base = |s: &mut Session| {
        for y in [0, 200] {
            on(s, "A-MURS", "line", json!({ "points": [[0, y], [5000, y]] }));
        }
        for y in [2000, 2160] {
            on(s, "XX", "line", json!({ "points": [[0, y], [5000, y]] }));
        }
    };
    let ducts = |s: &mut Session| {
        let r = s.execute("planconvert", &json!({ "apply": true })).unwrap();
        (role_of(&r, "layers", "XX"), s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::duct_of(e).is_some()).count())
    };
    let doubt = Some("looksLikeDucts".to_string());
    let mut s = plan();
    base(&mut s);
    assert_eq!(ducts(&mut s), (("none".into(), "content".into(), doubt.clone()), 0));

    // The size of a door or window written beside it is not a duct's.
    let mut s = plan();
    base(&mut s);
    on(&mut s, "XX", "text", json!({ "text": "900x2100", "at": [2500, 2300], "height": 100 }));
    assert_eq!(ducts(&mut s).1, 0);

    for says in ["Ø160", "630 m³/h"] {
        let mut s = plan();
        base(&mut s);
        on(&mut s, "XX", "text", json!({ "text": says, "at": [2500, 2300], "height": 100 }));
        assert_eq!(ducts(&mut s), (("hvac".into(), "content".into(), doubt.clone()), 1), "{says}");
    }

    // A named ventilation layer says it too, a shaft does not.
    for (name, made) in [("SOUFFLAGE", 1), ("GAINE TECHNIQUE", 0)] {
        let mut s = plan();
        base(&mut s);
        on(&mut s, name, "circle", json!({ "center": [9000, 9000], "radius": 300 }));
        assert_eq!(ducts(&mut s).1, made, "{name}");
    }
}

/// A room with a door, `u` drawing units to the millimetre, in a drawing that declares `insunits`; the door is in a block when `block`.
fn room_declared(u: f64, insunits: i64, block: bool) -> Session {
    let mut s = plan();
    let line = |s: &mut Session, layer: &str, a: (f64, f64), b: (f64, f64)| on(s, layer, "line", json!({ "points": [[a.0 * u, a.1 * u], [b.0 * u, b.1 * u]] }));
    for (a, b) in [((0.0, 0.0), (5000.0, 0.0)), ((5000.0, 0.0), (5000.0, 4000.0)), ((5000.0, 4000.0), (0.0, 4000.0)), ((0.0, 4000.0), (0.0, 0.0))] {
        line(&mut s, "A-MURS", a, b);
    }
    for (a, b) in [((200.0, 200.0), (4800.0, 200.0)), ((4800.0, 200.0), (4800.0, 3800.0)), ((4800.0, 3800.0), (200.0, 3800.0)), ((200.0, 3800.0), (200.0, 200.0))] {
        line(&mut s, "A-MURS", a, b);
    }
    let leaf = Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(2000.0 * u, 200.0 * u, 0.0), b: Vec3::new(2000.0 * u, 1100.0 * u, 0.0) }));
    let swing = Entity::new(
        Handle(0),
        EntityKind::Arc(cadcraft_doc::Arc { center: Vec3::new(2000.0 * u, 200.0 * u, 0.0), radius: 900.0 * u, start: 0.0, end: std::f64::consts::FRAC_PI_2 }),
    );
    if block {
        let mut b = Block::new("PORTE 90");
        b.entities.push(leaf);
        b.entities.push(swing);
        s.doc_mut().unwrap().blocks.insert("PORTE 90".into(), Arc::new(b));
        on(&mut s, "A-PORTES", "insert", json!({ "name": "PORTE 90", "at": [0, 0] }));
    } else {
        s.execute("layer", &json!({ "name": "A-PORTES" })).unwrap();
        s.execute("setvar", &json!({ "name": "CLAYER", "value": "A-PORTES" })).unwrap();
        for e in [leaf, swing] {
            s.add_entity(e.kind).unwrap();
        }
    }
    s.doc_mut().unwrap().header.set_i64("INSUNITS", insunits);
    s
}

/// A plan that declares another unit than the one it is drawn in gives the walls of the same plan declared right, and the drawing takes the
/// real unit; a plan in inches stays in inches.
#[test]
fn a_plan_is_read_in_the_unit_it_is_drawn_in_whatever_it_declares() {
    let made = |s: &mut Session| {
        let r = s.execute("planconvert", &json!({ "apply": true })).unwrap();
        let d = s.doc().unwrap();
        let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
        let mut walls: Vec<(i64, i64)> = d
            .model
            .iter()
            .filter_map(|e| cadcraft_doc::wall_of(e))
            .map(|w| ((w.path.windows(2).map(|p| p[0].dist(p[1])).sum::<f64>() * mm).round() as i64, w.style.thickness().round() as i64))
            .collect();
        walls.sort_unstable();
        (walls, r["unit"].as_str().unwrap().to_string(), r["unitDeclared"].as_str().unwrap().to_string(), mm)
    };
    let (right, ..) = made(&mut room_declared(1.0, 4, false));
    assert!(right.len() >= 4, "{right:?}");
    for (u, insunits, block, declared, unit, mm) in
        [(1.0, 6, false, "m", "mm", 1.0), (1.0, 5, true, "cm", "mm", 1.0), (0.001, 4, true, "mm", "m", 1000.0), (0.1, 5, false, "cm", "cm", 10.0), (1.0 / 25.4, 1, true, "in", "in", 25.4)]
    {
        let got = made(&mut room_declared(u, insunits, block));
        assert_eq!((got.0.len(), got.1.as_str(), got.2.as_str(), got.3), (right.len(), unit, declared, mm), "{unit} declared {declared}");
        assert!(got.0.iter().zip(&right).all(|(a, b)| (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 1), "{:?} is {right:?}", got.0);
    }
    // The unit asked for wins, and looking changes nothing.
    let mut s = room_declared(1.0, 6, false);
    assert_eq!(s.execute("planconvert", &json!({})).unwrap()["unit"], json!("mm"));
    assert_eq!(s.execute("planconvert", &json!({ "unit": "m" })).unwrap()["unit"], json!("m"));
    assert_eq!(cadcraft_doc::HvacUnits::of(s.doc().unwrap()).mm_per_unit, 1000.0);
}

/// Layers named in English, Spanish and German are read, a word inside another one is not, and the role says no doubt it answers itself.
#[test]
fn layers_named_in_other_languages_are_read_without_useless_doubts() {
    let mut s = plan();
    let expected = [
        ("A-PUERTA", "door"),
        ("IDOORE", "door"),
        ("TÜREN", "door"),
        ("A-VENTANA", "window"),
        ("WDW", "window"),
        ("E-B-MULL", "window"),
        ("FENSTER", "window"),
        ("A-CASEMENT", "none"),
        ("A-MURO", "wall"),
        ("WAND", "wall"),
        ("E-B-SHEL", "wall"),
        ("E-S-COLM", "column"),
        ("E-F-PLMB", "sanitary"),
        ("A-BATHROOM DOOR", "door"),
        ("A-FURN", "furniture"),
        ("E-F-CASE", "furniture"),
        ("A-STRS", "stair"),
        ("Escaliers", "stair"),
        ("MUR ESCALIER", "wall"),
        ("TITLE", "ignore"),
        ("CL", "none"),
        ("A-CLOISON", "wall"),
        ("A-COTA", "ignore"),
        ("A-DOOR", "door"),
        ("A-WINDOW", "window"),
        ("POTEAUX", "column"),
    ];
    for (layer, _) in expected {
        on(&mut s, layer, "pline", json!({ "points": [[0, 0], [300, 0], [300, 300]], "closed": true }));
        on(&mut s, layer, "arc", json!({ "center": [0, 0], "radius": 10, "start": 0, "end": 90 }));
    }
    let r = s.execute("planconvert", &json!({})).unwrap();
    for (layer, role) in expected {
        let (got, _, doubt) = role_of(&r, "layers", layer);
        assert_eq!(got, role, "{layer}");
        assert!(doubt.is_none_or(|d| d != "alsoSays:wall"), "{layer} says no wall");
    }
}

/// A plan exported from a building model: each wall (with its door), slab and beam in a block of its own, placed once, turned or mirrored.
/// The same objects are made as from the same lines drawn flat, and the blocks come back whole, on the layer of what was converted.
#[test]
fn elements_each_in_its_own_block_are_converted_as_if_drawn_flat() {
    let made = |scale: Option<(f64, f64)>, rotation: f64| {
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        let layers = ["A-MURS", "A-PORTES", "A-DALLES", "S-POUTRES"];
        for l in layers {
            s.doc_mut().unwrap().ensure_layer(l);
        }
        let line = |layer: &str, a: (f64, f64), z: (f64, f64)| {
            let mut e = Entity::new(Handle(0), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(z.0, z.1, 0.0) }));
            e.common.layer = layer.into();
            e
        };
        let insert = |layer: &str, name: &str, at: (f64, f64)| {
            let mut e = Entity::new(Handle(0), EntityKind::Insert(cadcraft_doc::Insert { block: name.into(), insert: Vec3::new(at.0, at.1, 0.0), ..Default::default() }));
            e.common.layer = layer.into();
            e
        };
        let pline = |layer: &str, pts: &[(f64, f64)]| {
            let vertices = pts.iter().map(|p| cadcraft_geom::PolyVertex { p: cadcraft_geom::Vec2::new(p.0, p.1), ..Default::default() }).collect();
            let mut e = Entity::new(Handle(0), EntityKind::LwPolyline(cadcraft_doc::LwPolyline { vertices, closed: true, elevation: 0.0, const_width: 0.0, plinegen: false }));
            e.common.layer = layer.into();
            e
        };
        let d = s.doc_mut().unwrap();
        // The leaf of a door of 900 mm, seen open.
        let mut door = Block::new("Porte 900");
        for (a, z) in [((0.0, 0.0), (900.0, 0.0)), ((0.0, 0.0), (0.0, 900.0)), ((0.0, 900.0), (900.0, 0.0))] {
            let mut e = line("0", a, z);
            e.handle = d.new_handle();
            door.entities.push(e);
        }
        d.blocks.insert("Porte 900".into(), Arc::new(door));
        let wall = vec![
            line("A-MURS", (0.0, 0.0), (6000.0, 0.0)),
            line("A-MURS", (0.0, 200.0), (6000.0, 200.0)),
            insert("A-PORTES", "Porte 900", (2000.0, 100.0)),
        ];
        let slab = vec![pline("A-DALLES", &[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 4000.0)])];
        // A beam seen from above: the four sides of its outline.
        let sides = [(0.0, 2000.0), (6000.0, 2000.0), (6000.0, 2300.0), (0.0, 2300.0)];
        let beam: Vec<Entity> = (0..4).map(|i| line("S-POUTRES", sides[i], sides[(i + 1) % 4])).collect();
        match scale {
            None => {
                for mut e in wall.into_iter().chain(slab).chain([line("S-POUTRES", (0.0, 2150.0), (6000.0, 2150.0))]) {
                    e.handle = d.new_handle();
                    d.model.push(e);
                }
            }
            Some((x, y)) => {
                for (name, layer, content) in [("Mur de base [123]", "A-MURS", wall), ("Sol [124]", "A-DALLES", slab), ("Element [125]", "S-POUTRES", beam)] {
                    let mut b = Block::new(name);
                    for mut e in content {
                        e.handle = d.new_handle();
                        b.entities.push(e);
                    }
                    d.blocks.insert(name.into(), Arc::new(b));
                    let mut e = insert(layer, name, (1000.0, 500.0));
                    if let EntityKind::Insert(i) = &mut e.kind {
                        (i.scale, i.rotation) = (Vec3::new(x, y, 1.0), rotation);
                    }
                    e.handle = d.new_handle();
                    d.model.push(e);
                }
            }
        }
        // Something drawn over them.
        on(&mut s, "NOTES", "circle", json!({ "center": [1500, 600], "radius": 50 }));
        let r = s.execute("planconvert", &json!({ "apply": true })).unwrap();
        let d = s.doc().unwrap();
        let place = |f: &dyn Fn(&Entity) -> bool| d.model.iter().position(|e| f(e));
        let note = place(&|e| matches!(e.kind, EntityKind::Circle(_)));
        let over = d.model.iter().enumerate().filter(|(_, e)| matches!(&e.kind, EntityKind::Insert(i) if i.block.ends_with(']'))).all(|(n, _)| Some(n) < note);
        assert!(over, "what was drawn over the blocks still is");
        assert!(place(&|e| cadcraft_doc::wall_of(e).is_some()) > note, "what is made is over the drawing");
        let count = |f: &dyn Fn(&Entity) -> bool| d.model.iter().filter(|e| f(e)).count();
        let objects = (
            count(&|e| cadcraft_doc::wall_of(e).is_some()),
            count(&|e| cadcraft_doc::opening_of(e).is_some()),
            count(&|e| cadcraft_doc::slab_of(e).is_some()),
            count(&|e| cadcraft_doc::struct_of(e).is_some()),
        );
        let kept = count(&|e| matches!(&e.kind, EntityKind::Insert(i) if i.block.ends_with(']')) && e.common.layer == "A-CONVERT-OLD");
        let loose = count(&|e| matches!(e.kind, EntityKind::Line(_)));
        (objects, kept, loose, r)
    };
    let (flat, ..) = made(None, 0.0);
    assert_eq!(flat, (1, 1, 1, 1));
    for (scale, rotation) in [((1.0, 1.0), 0.0), ((1.0, 1.0), 0.7), ((-1.0, 1.0), 0.0)] {
        let (objects, kept, loose, r) = made(Some(scale), rotation);
        assert_eq!(objects, flat, "{scale:?} {rotation} {}", r["done"]);
        assert_eq!((kept, loose), (3, 0), "the blocks are set aside whole, nothing is left of what they were read through");
    }
}

/// Two rooms side by side in walls drawn as lines on `A-MURS`, their doors as a leaf and a quarter circle on a layer that says nothing: one in
/// the wall between them, one against the corner of the outer wall. `door(radius)` changes the leaf of both.
fn rooms_with_doors_on(layer: &str, radius: f64) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let wall = |s: &mut Session, pts: Value| on(s, "A-MURS", "pline", json!({ "points": pts, "closed": true }));
    // Outer walls 200 thick around 8000 x 4000, open at the bottom from x 200 to 1100, against the left corner.
    wall(&mut s, json!([[200, 200], [200, 3800], [3900, 3800], [3900, 2400], [4100, 2400], [4100, 3800], [7800, 3800], [7800, 200], [4100, 200], [4100, 1500], [3900, 1500], [3900, 200], [1100, 200], [1100, 0], [8000, 0], [8000, 4000], [0, 4000], [0, 0], [200, 0]]));
    for (hinge, start) in [([4100.0, 1500.0], 0.0), ([1100.0, 200.0], 90.0)] {
        on(&mut s, layer, "arc", json!({ "center": hinge, "radius": radius, "start": start, "end": start + 90.0 }));
    }
    s
}

#[test]
fn a_swing_in_the_gap_of_a_wall_is_a_door_whatever_its_layer() {
    let made = |layer: &str, radius: f64| {
        let mut s = rooms_with_doors_on(layer, radius);
        s.execute("planconvert", &json!({ "apply": true })).unwrap();
        let doors: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::opening_of(e)).collect();
        (doors.len(), doors.iter().all(|o| o.kind == cadcraft_doc::OpeningKind::Door))
    };
    assert_eq!(made("Calque 12", 900.0), (2, true), "one between two ends of a wall, one between an end and a corner");
    assert_eq!(made("Calque 12", 400.0).0, 0, "an arc much smaller than the gap is no door");
    // A layer that says what it holds is believed.
    assert_eq!(made("COTES", 900.0).0, 0);

    // Two leaves of 900 in one gap of 1800 are one door.
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for x in [0, 4800] {
        on(&mut s, "A-MURS", "pline", json!({ "points": [[x, 0], [x + 3000, 0], [x + 3000, 200], [x, 200]], "closed": true }));
    }
    for (hinge, start) in [(3000, 0.0), (4800, 90.0)] {
        on(&mut s, "Calque 12", "arc", json!({ "center": [hinge, 200], "radius": 900, "start": start, "end": start + 90.0 }));
    }
    s.execute("planconvert", &json!({ "apply": true })).unwrap();
    let doors: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::opening_of(e)).collect();
    assert_eq!(doors.iter().map(|o| o.kind).collect::<Vec<_>>(), [cadcraft_doc::OpeningKind::DoubleDoor]);
    assert_eq!(s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::wall_of(e).is_some()).count(), 3, "the gap is closed once");
}

/// Three layers (180, 98 and 73) with a bay of 1250 and one of 500 either side of a short pier: the openings of a bay face one another in every
/// layer, whatever the pier; one that cannot be put at its place is left, never moved.
#[test]
fn the_openings_of_a_small_bay_face_one_another_in_every_layer() {
    for pier in [100.0, 150.0, 200.0, 300.0, 500.0, 900.0] {
        let (a, b) = (3000.0, 4250.0);
        let (c, e) = (b + pier, b + pier + 500.0);
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        for y in [0.0, 180.0, 278.0, 351.0] {
            for (p, q) in [(0.0, a), (b, c), (e, 9000.0)] {
                on(&mut s, "MURS", "line", json!({ "points": [[p, y], [q, y]] }));
            }
        }
        for (p, q) in [(a, b), (c, e)] {
            for y in [60.0, 120.0, 220.0, 320.0] {
                on(&mut s, "FENETRES", "line", json!({ "points": [[p, y], [q, y]] }));
            }
            for x in [p, q] {
                on(&mut s, "FENETRES", "line", json!({ "points": [[x, 0], [x, 351]] }));
            }
        }
        let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
        let mut at: Vec<(f64, f64, f64)> = Vec::new();
        for x in s.doc().unwrap().model.iter() {
            if let (Some(o), EntityKind::Insert(i)) = (cadcraft_doc::opening_of(x), &x.kind) {
                at.push((i.insert.x, i.insert.y, o.width_mm));
            }
        }
        for (x, y, w) in &at {
            let mid = if *w > 800.0 { (a + b) / 2.0 } else { (c + e) / 2.0 };
            assert!((x - mid).abs() < 20.0, "pier {pier}: {w} wide at {x},{y} instead of {mid} {}", r["done"]);
        }
        assert_eq!(at.len(), 6, "pier {pier}: {at:?} {}", r["done"]);
    }
}

/// A room between walls that are each a block: it is traced on their faces, not on the insulation drawn inside them on a layer of its own.
#[test]
fn a_room_between_walls_in_blocks_is_traced_on_their_faces() {
    let area = |insulation: bool| {
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        for l in ["A-MURS", "A-MURS-ISOLANT"] {
            s.doc_mut().unwrap().ensure_layer(l);
        }
        // Four walls 300 thick around 4000 x 3000: each a block on the walls' layer, its faces on layer 0.
        for (i, (x, y, w, h)) in [(0, 0, 4600, 300), (0, 3300, 4600, 300), (0, 300, 300, 3000), (4300, 300, 300, 3000)].into_iter().enumerate() {
            let last = |s: &Session| s.doc().unwrap().model.last().unwrap().handle.hex();
            on(&mut s, "0", "pline", json!({ "points": [[x, y], [x + w, y], [x + w, y + h], [x, y + h]], "closed": true }));
            let mut handles = vec![last(&s)];
            // Strokes drawn past the face, as loose insulation is.
            for k in (0..if insulation { w.max(h) / 100 } else { 0 }).filter(|_| i == 0) {
                on(&mut s, "A-MURS-ISOLANT", "line", json!({ "points": [[x + 100 * k, y + 100], [x + 100 * k + 100, y + 340]] }));
                handles.push(last(&s));
            }
            let name = format!("Mur [{i}]");
            s.execute("block", &json!({ "name": name, "base": [0, 0], "handles": handles })).unwrap();
            let h = last(&s);
            s.execute("laymch", &json!({ "handles": [h], "layer": "A-MURS" })).unwrap();
        }
        s.execute("text", &json!({ "at": [2000, 1500], "height": 200, "text": "Bureau" })).unwrap();
        s.execute("planconvert", &json!({ "apply": true })).unwrap();
        let areas: Vec<f64> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::space_of(e)).map(|r| r.area_m2()).collect();
        assert_eq!(areas.len(), 1);
        areas[0]
    };
    let (bare, filled) = (area(false), area(true));
    assert!((bare - filled).abs() < 0.01, "{bare} {filled}");
}

/// What a conversion leaves is said by reason, with where it is, so that the window can go there.
#[test]
fn what_is_left_is_given_with_its_reason_and_its_place() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for y in [0, 200] {
        on(&mut s, "A-MURS", "line", json!({ "points": [[0, y], [8000, y]] }));
    }
    // A door in the wall, and one far from any.
    for (x, y) in [(3000, 200), (3000, 20000)] {
        on(&mut s, "A-PORTES", "arc", json!({ "center": [x, y], "radius": 900, "start": 0, "end": 90 }));
    }
    let r = s.execute("planconvert", &json!({ "apply": true, "rooms": false })).unwrap();
    let doors = r["done"].as_array().unwrap().iter().find(|d| d["role"] == "door").unwrap();
    assert_eq!((doors["made"].as_u64(), doors["skipped"].as_u64()), (Some(1), Some(1)));
    let left = doors["left"].as_array().unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0]["at"][0][1].as_f64().unwrap() > 15000.0, "the place of the one left: {left:?}");
}
