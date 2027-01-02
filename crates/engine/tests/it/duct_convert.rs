//! DUCTCONVERT on a plan drawn the way other software exports it: two lines per duct, one per pipe,
//! blocks for terminals.

use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric_on(layer: &str) -> Session {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 4);
    s.execute("layer.new", &json!({ "name": layer, "current": true })).unwrap();
    s
}

fn lines(s: &mut Session, all: &[([f64; 2], [f64; 2])]) {
    for (a, b) in all {
        s.execute("line", &json!({ "points": [a, b] })).unwrap();
    }
}

fn runs(v: &Value) -> Vec<(String, f64)> {
    v["runs"].as_array().unwrap().iter().map(|r| (r["size"].as_str().unwrap().to_string(), r["length"].as_f64().unwrap())).collect()
}

fn count(s: &Session) -> usize {
    s.doc().unwrap().model.iter().count()
}

#[test]
fn two_line_ducts_become_ducts_with_an_elbow_and_a_tee() {
    let mut s = metric_on("EXT");
    // 315: 5 m east then 3 m north. A 160 branch, 2 m, leaves its side. The north edge of the trunk
    // is open where the branch leaves.
    lines(
        &mut s,
        &[
            ([0.0, -157.5], [5157.5, -157.5]),
            ([0.0, 157.5], [1920.0, 157.5]),
            ([2080.0, 157.5], [4842.5, 157.5]),
            ([5157.5, -157.5], [5157.5, 3000.0]),
            ([4842.5, 157.5], [4842.5, 3000.0]),
            ([1920.0, 157.5], [1920.0, 2157.5]),
            ([2080.0, 157.5], [2080.0, 2157.5]),
        ],
    );
    let before = count(&s);
    let seen = s.execute("ductconvert", &json!({ "layer": "EXT", "preview": true })).unwrap();
    assert_eq!(count(&s), before, "a preview draws nothing");
    let lengths = runs(&seen);
    assert_eq!(lengths.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Ø160", "Ø315"]);
    assert!((lengths[1].1 - 8.0).abs() < 0.01, "the elbow is measured to its corner: {lengths:?}");
    assert!(lengths[0].1 > 2.1, "the branch reaches the axis of the trunk: {lengths:?}");

    let two = s.execute("ductconvert", &json!({ "layers": ["EXT", { "name": "0" }, "ext"], "preview": true })).unwrap();
    assert_eq!(runs(&two), lengths, "a name given twice counts once, a layer with no duct adds nothing");

    let done = s.execute("ductconvert", &json!({ "layers": [{ "name": "EXT", "air": "extract" }] })).unwrap();
    assert_eq!(done["problems"], json!([]));
    assert_eq!(done["handles"].as_array().unwrap().len(), 4, "the trunk is cut at the tee");
    s.execute("undo", &Value::Null).unwrap();
    assert_eq!(count(&s), before, "one undo removes the whole conversion");
}

#[test]
fn rectangular_ducts_take_their_height_from_the_label_and_pipes_their_size() {
    let mut s = metric_on("RECT");
    lines(&mut s, &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 500.0], [4000.0, 500.0])]);
    s.execute("layer.new", &json!({ "name": "FRIGO", "current": true })).unwrap();
    // Both tubes of one link, drawn side by side.
    lines(&mut s, &[([0.0, 5000.0], [3000.0, 5000.0]), ([0.0, 5060.0], [3000.0, 5060.0])]);
    for (at, value) in [([1000.0, 700.0], "500x300 Ai:2.75"), ([1000.0, 5200.0], "3/8\" - 5/8\"")] {
        s.execute("text", &json!({ "at": at, "text": value, "height": 100 })).unwrap();
    }
    let both = json!({ "layers": [{ "name": "RECT", "as": "rect" }, { "name": "FRIGO", "as": "refrigerantPair" }] });
    let done = s.execute("ductconvert", &both).unwrap();
    assert_eq!(done["problems"], json!([]));
    assert_eq!(done["warnings"], json!([]), "the label gives the height");
    let sizes: Vec<String> = runs(&done).into_iter().map(|r| r.0).collect();
    assert_eq!(sizes, ["500x300", "3/8 - 5/8"]);
    assert_eq!(done["handles"].as_array().unwrap().len(), 2, "one link, not one per tube");
}

#[test]
fn blocks_become_terminals_and_units_and_can_be_kept_as_models() {
    let mut s = metric_on("TERM");
    lines(&mut s, &[([0.0, 0.0], [600.0, 0.0]), ([600.0, 0.0], [600.0, 600.0]), ([600.0, 600.0], [0.0, 600.0]), ([0.0, 600.0], [0.0, 0.0])]);
    let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": all })).unwrap();
    s.execute("block", &json!({ "name": "Bouche de reprise - Collet 200-5936155-CVC", "base": [0, 0] })).unwrap();
    s.execute("insert", &json!({ "name": "Bouche de reprise - Collet 200-5936155-CVC", "at": [2000, 0] })).unwrap();
    s.execute("text", &json!({ "at": [2300, 900], "text": "630 m³/h", "height": 100 })).unwrap();
    let before = count(&s);
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    let block = seen["blocks"].as_array().unwrap().iter().find(|b| b["guess"] == "extractTerminal").unwrap().clone();
    assert_eq!(block["name"], "Bouche de reprise - Collet 200", "the export's numbers are left out");

    let done = s.execute("ductconvert", &json!({ "blocks": [{ "name": block["name"], "as": "extractTerminal", "save": true }] })).unwrap();
    assert_eq!(done["problems"], json!([]));
    assert!(count(&s) > before);
    s.execute("undo", &Value::Null).unwrap();
    assert_eq!(count(&s), before);
}

#[test]
fn a_fitting_block_gives_its_air_to_the_converted_ducts_it_sits_on() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, -125.0], [4000.0, -125.0]), ([0.0, 125.0], [4000.0, 125.0])]);
    s.execute("layer.new", &json!({ "name": "BLOCS", "current": true })).unwrap();
    lines(
        &mut s,
        &[
            ([1900.0, -100.0], [2100.0, -100.0]),
            ([2100.0, -100.0], [2100.0, 100.0]),
            ([2100.0, 100.0], [1900.0, 100.0]),
            ([1900.0, 100.0], [1900.0, -100.0]),
        ],
    );
    let all: Vec<String> = s.doc().unwrap().model.iter().filter(|e| e.common.layer == "BLOCS").map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": all })).unwrap();
    s.execute("block", &json!({ "name": "Coude Gaine", "base": [1900, -100] })).unwrap();
    s.execute("insert", &json!({ "name": "Coude Gaine", "at": [1900, -100] })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    assert_eq!(seen["blocks"][0]["guess"], "fitting");
    let ask = |at: &str| json!({ "layers": ["EXT"], "blocks": [{ "name": "Coude Gaine", "as": "fitting", "air": at }] });
    s.execute("ductconvert", &ask("supply")).unwrap();
    let before = s.execute("hvactakeoff", &json!({})).unwrap().to_string().to_lowercase();
    assert!(!before.contains("extract"), "{before}");
    s.execute("undo", &Value::Null).unwrap();
    let done = s.execute("ductconvert", &ask("extract")).unwrap();
    assert_eq!(done["problems"], json!([]), "the block sits on the duct");
    let handles = done["handles"].as_array().unwrap().clone();
    let air = s.execute("hvactakeoff", &json!({})).unwrap();
    assert!(air.to_string().to_lowercase().contains("extract"), "{air}");
    assert!(!handles.is_empty());
}

#[test]
fn a_duct_drawn_with_its_axis_is_one_duct_and_a_layer_that_is_off_is_not_read() {
    let mut s = metric_on("EXT");
    // Two edges 600 apart and the axis between them, as some exports draw a duct; and a round one beside it.
    lines(
        &mut s,
        &[
            ([0.0, 0.0], [4000.0, 0.0]),
            ([0.0, 300.0], [4000.0, 300.0]),
            ([0.0, 600.0], [4000.0, 600.0]),
            ([0.0, 3000.0], [4000.0, 3000.0]),
            ([0.0, 3250.0], [4000.0, 3250.0]),
        ],
    );
    let seen = s.execute("ductconvert", &json!({ "layers": ["EXT"], "preview": true })).unwrap();
    let sizes: Vec<String> = runs(&seen).into_iter().map(|r| r.0).collect();
    assert_eq!(sizes, ["600x300", "Ø250"], "the axis is not a duct edge: {seen}");
    s.execute("layer.set", &json!({ "name": "EXT", "on": false })).unwrap();
    let off = s.execute("ductconvert", &json!({ "layers": ["EXT"], "preview": true })).unwrap();
    assert!(runs(&off).is_empty(), "what CADCraft or the user hid is left alone");
}

#[test]
fn a_run_can_be_changed_or_left_out_by_its_key() {
    let mut s = metric_on("EXT");
    lines(
        &mut s,
        &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 250.0], [4000.0, 250.0]), ([0.0, 3000.0], [4000.0, 3000.0]), ([0.0, 3250.0], [4000.0, 3250.0])],
    );
    let seen = s.execute("ductconvert", &json!({ "layers": ["EXT"], "preview": true })).unwrap();
    let keys: Vec<String> = seen["list"].as_array().unwrap().iter().map(|r| r["key"].as_str().unwrap().to_string()).collect();
    assert_eq!(keys.len(), 2);
    let edits = json!([{ "key": keys[0], "skip": true }, { "key": keys[1], "as": "rect", "size": "600x300", "air": "extract" }]);
    let seen = s.execute("ductconvert", &json!({ "layers": ["EXT"], "edits": edits, "preview": true })).unwrap();
    let sizes: Vec<String> = runs(&seen).into_iter().map(|r| r.0).collect();
    assert_eq!(sizes, ["600x300"], "one run is left out, the other is now rectangular: {seen}");
    let done = s.execute("ductconvert", &json!({ "layers": ["EXT"], "edits": edits })).unwrap();
    assert_eq!(done["problems"], json!([]));
    assert_eq!(done["handles"].as_array().unwrap().len(), 1);
    // The list still says what the run was, so a window can tell a change from what was found.
    let run = seen["list"].as_array().unwrap().iter().find(|r| r["key"] == json!(keys[1])).unwrap();
    assert_eq!((run["as"].as_str(), run["found"].as_str()), (Some("rect"), Some("round")), "{run}");
}

#[test]
fn an_unlabelled_run_joining_a_rectangular_duct_of_its_width_is_rectangular_too() {
    let mut s = metric_on("RET");
    // 800 is also a round size: only the label on the first run says it is rectangular.
    lines(
        &mut s,
        &[
            ([0.0, -400.0], [5000.0, -400.0]),
            ([0.0, 400.0], [4200.0, 400.0]),
            ([5000.0, -400.0], [5000.0, 3000.0]),
            ([4200.0, 400.0], [4200.0, 3000.0]),
        ],
    );
    s.execute("text", &json!({ "at": [1000.0, 700.0], "text": "800x400", "height": 100 })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "layers": ["RET"], "preview": true })).unwrap();
    let kinds: Vec<&str> = seen["list"].as_array().unwrap().iter().map(|r| r["as"].as_str().unwrap()).collect();
    assert!(kinds.iter().all(|k| *k == "rect"), "{kinds:?}");
}

#[test]
fn converting_can_hide_what_was_converted_and_only_that() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 250.0], [4000.0, 250.0])]);
    s.execute("layer.new", &json!({ "name": "OTHER", "current": true })).unwrap();
    lines(&mut s, &[([0.0, 9000.0], [4000.0, 9000.0])]);
    let source_lines = |s: &Session| {
        s.doc()
            .unwrap()
            .model
            .iter()
            .filter(|e| e.common.layer == "EXT" && e.common.visible && matches!(e.kind, cadcraft_doc::EntityKind::Line(_)))
            .count()
    };
    assert_eq!(source_lines(&s), 2);
    let done = s.execute("ductconvert", &json!({ "layers": ["EXT"], "hide": true })).unwrap();
    assert_eq!(done["problems"], json!([]));
    assert_eq!(source_lines(&s), 0, "the two source lines are hidden");
    let others = s.doc().unwrap().model.iter().filter(|e| e.common.layer == "OTHER" && e.common.visible).count();
    assert_eq!(others, 1, "a line outside the converted runs stays");
}

#[test]
fn a_tee_on_a_change_of_size_puts_the_reducer_past_the_tee() {
    let mut s = metric_on("AIR");
    // A 315 run ends at the tee of a 250 branch; the 160 run starts at the same point.
    lines(
        &mut s,
        &[
            ([0.0, -157.5], [3000.0, -157.5]),
            ([0.0, 157.5], [3000.0, 157.5]),
            ([3000.0, -80.0], [8000.0, -80.0]),
            ([3000.0, 80.0], [8000.0, 80.0]),
            ([2875.0, 300.0], [2875.0, 3000.0]),
            ([3125.0, 300.0], [3125.0, 3000.0]),
        ],
    );
    let seen = s.execute("ductconvert", &json!({ "layer": "AIR", "preview": true })).unwrap();
    let list = seen["list"].as_array().unwrap();
    let start_of = |size: &str| {
        list.iter().filter(|r| r["size"] == size).map(|r| r["a"][0].as_f64().unwrap().min(r["b"][0].as_f64().unwrap())).fold(f64::MAX, f64::min)
    };
    let piece = list.iter().find(|r| r["size"] == "Ø315" && (r["a"][0].as_f64().unwrap() - r["b"][0].as_f64().unwrap()).abs() < 400.0);
    assert!(piece.is_some(), "a short run of the wide size goes from the tee to the reducer: {list:?}");
    assert!(start_of("Ø160") > 3000.0 + 100.0, "the narrow run starts after the tee, where the cone is: {list:?}");
}

#[test]
fn a_branch_beside_a_change_of_size_does_not_pull_the_reducer_along() {
    let mut s = metric_on("AIR");
    // A 315 run, a 300 mm gap with a 250 branch in it, then a 160 run: the reducer stays between the two runs.
    lines(
        &mut s,
        &[
            ([0.0, -157.5], [3000.0, -157.5]),
            ([0.0, 157.5], [3000.0, 157.5]),
            ([3300.0, -80.0], [8000.0, -80.0]),
            ([3300.0, 80.0], [8000.0, 80.0]),
            ([2975.0, 300.0], [2975.0, 3000.0]),
            ([3225.0, 300.0], [3225.0, 3000.0]),
        ],
    );
    let seen = s.execute("ductconvert", &json!({ "layer": "AIR", "preview": true })).unwrap();
    let list = seen["list"].as_array().unwrap();
    let x = |r: &Value, k: &str| r[k][0].as_f64().unwrap();
    let wide_end = list.iter().filter(|r| r["size"] == "Ø315").map(|r| x(r, "a").max(x(r, "b"))).fold(0.0, f64::max);
    let narrow_start = list.iter().filter(|r| r["size"] == "Ø160").map(|r| x(r, "a").min(x(r, "b"))).fold(f64::MAX, f64::min);
    assert!((2990.0..3100.0).contains(&wide_end), "the wide run ends by the reducer, not at the branch: {list:?}");
    assert!((wide_end - narrow_start).abs() < 1.0, "the runs meet: {list:?}");
}

#[test]
fn the_copies_an_export_numbers_are_listed_as_one_block() {
    let name = cadcraft_engine::converted_block_name;
    assert_eq!(name("Coude - 1D-V2-CVC-TOITURE BAT 3"), name("Coude - 1D"));
    assert_eq!(name("Coude - 1D-V10-CVC-TOITURE BAT 3"), name("Coude - 1D"));
    assert_eq!(name("Coude - 1D-6050100-CVC-TOITURE BAT 3"), name("Coude - 1D"));
    assert_ne!(name("Grille - V2"), name("Grille"), "a variant that is part of the name stays");
}

#[test]
fn a_size_label_says_the_air_of_the_run_it_sits_by() {
    let mut s = metric_on("RES");
    lines(&mut s, &[([0.0, -125.0], [4000.0, -125.0]), ([0.0, 125.0], [4000.0, 125.0])]);
    let guess = |s: &mut Session| {
        let seen = s.execute("ductconvert", &json!({ "layers": ["RES"], "preview": true })).unwrap();
        seen["list"][0]["guess"].as_str().unwrap().to_string()
    };
    assert_eq!(guess(&mut s), "auto", "nothing says");
    s.execute("text", &json!({ "at": [1000.0, 400.0], "text": "A.R-250", "height": 100 })).unwrap();
    assert_eq!(guess(&mut s), "extract");
}

#[test]
fn a_rectangular_elbow_stays_rectangular_when_its_width_is_the_other_side_of_the_label() {
    let mut s = metric_on("RET");
    // The first run is 400 wide and says 800x400; the leg is 800 wide with no label: 800 is also a round size.
    lines(
        &mut s,
        &[
            ([0.0, -200.0], [5000.0, -200.0]),
            ([0.0, 200.0], [4200.0, 200.0]),
            ([5000.0, -200.0], [5000.0, 3000.0]),
            ([4200.0, 200.0], [4200.0, 3000.0]),
        ],
    );
    s.execute("text", &json!({ "at": [1000.0, 500.0], "text": "800x400", "height": 100 })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "layers": ["RET"], "preview": true })).unwrap();
    let kinds: Vec<&str> = seen["list"].as_array().unwrap().iter().map(|r| r["as"].as_str().unwrap()).collect();
    assert!(!kinds.is_empty() && kinds.iter().all(|k| *k == "rect"), "{kinds:?}");
}

#[test]
fn a_block_picked_on_the_plan_converts_only_the_references_picked() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, 0.0], [100.0, 0.0]), ([100.0, 0.0], [100.0, 100.0]), ([100.0, 100.0], [0.0, 100.0]), ([0.0, 100.0], [0.0, 0.0])]);
    let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": all })).unwrap();
    s.execute("block", &json!({ "name": "Grille", "base": [0, 0] })).unwrap();
    let a = s.execute("insert", &json!({ "name": "Grille", "at": [1000, 1000] })).unwrap();
    s.execute("insert", &json!({ "name": "Grille", "at": [3000, 1000] })).unwrap();
    let first = a["handle"].as_str().unwrap().to_string();
    let ask = |only: Value| json!({ "blocks": [{ "name": "Grille", "as": "supplyTerminal", "only": only }], "hide": true });
    let done = s.execute("ductconvert", &ask(json!([first]))).unwrap();
    assert_eq!(done["handles"].as_array().unwrap().len(), 1, "one reference picked, one terminal: {done}");
    let hidden = s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, cadcraft_doc::EntityKind::Insert(_)) && !e.common.visible).count();
    assert_eq!(hidden, 1, "only the picked reference is hidden");
}

#[test]
fn a_link_with_no_size_label_takes_the_size_typed_for_its_run() {
    let mut s = metric_on("FRIGO");
    lines(&mut s, &[([0.0, 5000.0], [3000.0, 5000.0]), ([0.0, 5060.0], [3000.0, 5060.0])]);
    let ask = |edits: Value| json!({ "layers": [{ "name": "FRIGO", "as": "refrigerantPair" }], "edits": edits });
    let seen = s
        .execute(
            "ductconvert",
            &ask(json!([]))
                .as_object()
                .map(|o| {
                    let mut o = o.clone();
                    o.insert("preview".into(), json!(true));
                    Value::Object(o)
                })
                .unwrap(),
        )
        .unwrap();
    assert_eq!(seen["list"][0]["size"], "?", "nothing says the size: {seen}");
    let key = seen["list"][0]["key"].clone();
    let done = s.execute("ductconvert", &ask(json!([{ "key": key, "size": "1/4 - 1/2" }]))).unwrap();
    assert_eq!(done["problems"], json!([]), "{done}");
    assert_eq!(runs(&done)[0].0, "1/4 - 1/2");
    assert_eq!(done["handles"].as_array().unwrap().len(), 1);
}

#[test]
fn a_layer_converted_whole_is_turned_off_and_one_left_in_part_is_not() {
    let mut s = metric_on("EXT");
    lines(
        &mut s,
        &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 250.0], [4000.0, 250.0]), ([0.0, 3000.0], [4000.0, 3000.0]), ([0.0, 3250.0], [4000.0, 3250.0])],
    );
    let on = |s: &Session| s.doc().unwrap().layers.iter().find(|l| l.name == "EXT").unwrap().on;
    let seen = s.execute("ductconvert", &json!({ "layers": ["EXT"], "preview": true })).unwrap();
    let key = seen["list"][0]["key"].clone();
    s.execute("ductconvert", &json!({ "layers": ["EXT"], "hide": true, "edits": [{ "key": key, "skip": true }] })).unwrap();
    assert!(on(&s), "a run was left out: the layer stays");
    s.execute("undo", &Value::Null).unwrap();
    s.execute("ductconvert", &json!({ "layers": ["EXT"], "hide": true })).unwrap();
    assert!(!on(&s), "every run was drawn: the layer is off");
    s.execute("undo", &Value::Null).unwrap();
    assert!(on(&s), "one undo brings it back");
}

#[test]
fn a_block_can_become_an_air_handling_unit() {
    let mut s = metric_on("BLOC");
    lines(&mut s, &[([0.0, 0.0], [2000.0, 0.0]), ([2000.0, 0.0], [2000.0, 1000.0]), ([2000.0, 1000.0], [0.0, 1000.0]), ([0.0, 1000.0], [0.0, 0.0])]);
    let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": all })).unwrap();
    s.execute("block", &json!({ "name": "Caisson VMC", "base": [0, 0] })).unwrap();
    s.execute("insert", &json!({ "name": "Caisson VMC", "at": [5000, 5000] })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    assert_eq!(seen["blocks"][0]["guess"], "vmcBox");
    let done = s.execute("ductconvert", &json!({ "blocks": [{ "name": "Caisson VMC", "as": "vmcBox" }] })).unwrap();
    assert_eq!(done["problems"], json!([]), "{done}");
    assert!(s.doc().unwrap().model.iter().any(|e| cadcraft_doc::ahu_of(e).is_some()), "the unit was drawn");
}

#[test]
fn a_layer_with_something_left_visible_is_not_turned_off() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 250.0], [4000.0, 250.0]), ([0.0, 9000.0], [300.0, 9300.0])]);
    s.execute("ductconvert", &json!({ "layers": ["EXT"], "hide": true })).unwrap();
    let ext = s.doc().unwrap().layers.iter().find(|l| l.name == "EXT").unwrap().on;
    assert!(ext, "a connection that was not converted must stay on screen");
}

#[test]
fn a_label_across_a_duct_is_not_its_own_and_vmc_by_its_end_says_extract() {
    let mut s = metric_on("RES");
    lines(&mut s, &[([0.0, -100.0], [5000.0, -100.0]), ([0.0, 100.0], [5000.0, 100.0])]);
    let guess = |s: &mut Session| {
        let seen = s.execute("ductconvert", &json!({ "layers": ["RES"], "preview": true })).unwrap();
        seen["list"][0]["guess"].as_str().unwrap().to_string()
    };
    // The label of another duct, written across this one by its middle.
    s.execute("text", &json!({ "at": [2500.0, -600.0], "text": "A.S-ø200-50 m³/h", "height": 90, "rotation": 90 })).unwrap();
    assert_eq!(guess(&mut s), "auto", "a label across the duct belongs to the duct it crosses");
    // The riser at its end says mechanical extract.
    s.execute("text", &json!({ "at": [5150.0, 250.0], "text": "VMC 3-ø200", "height": 90 })).unwrap();
    assert_eq!(guess(&mut s), "extract");
}

#[test]
fn a_duct_that_says_nothing_takes_the_air_of_the_duct_it_is_joined_to() {
    let mut s = metric_on("RES");
    // An L: a long run, then a branch up from its end.
    lines(
        &mut s,
        &[
            ([0.0, 100.0], [4900.0, 100.0]),
            ([0.0, -100.0], [5100.0, -100.0]),
            ([4900.0, 100.0], [4900.0, 3000.0]),
            ([5100.0, -100.0], [5100.0, 3000.0]),
        ],
    );
    // A long text written along the run: only its far end comes within reach of a short piece, as on real plans.
    s.execute("text", &json!({ "at": [300.0, 250.0], "text": "A.R-ø200-Ai:2.85-100 m³/h", "height": 90 })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "layers": ["RES"], "preview": true })).unwrap();
    let list = seen["list"].as_array().unwrap();
    assert!(list.len() >= 2, "{list:?}");
    assert!(list.iter().all(|r| r["guess"] == "extract"), "{list:?}");
}

#[test]
fn block_and_layer_names_say_what_they_are_word_by_word() {
    let mut s = metric_on("VRV BUREAUX RDC");
    lines(&mut s, &[([0.0, 0.0], [4000.0, 0.0])]);
    s.execute("layer.new", &json!({ "name": "BLOCS", "current": true })).unwrap();
    for name in [
        "Clapet Coupe Feu rectangulaire",
        "Bouche de soufflage - Collet rond à face rectangulaire",
        "CLEV-Bouche VMC - Ø125",
        "Thermostat d'ambiance",
        "Ventilo-convecteur gainable 4 tubes",
        "Ventilo-convecteur",
    ] {
        lines(&mut s, &[([0.0, 0.0], [600.0, 0.0]), ([600.0, 0.0], [600.0, 600.0])]);
        let drawn: Vec<String> = s
            .doc()
            .unwrap()
            .model
            .iter()
            .filter(|e| e.common.layer == "BLOCS" && matches!(e.kind, cadcraft_doc::EntityKind::Line(_)))
            .map(|e| e.handle.hex())
            .collect();
        s.execute("select", &json!({ "handles": drawn })).unwrap();
        s.execute("block", &json!({ "name": name, "base": [0, 0] })).unwrap();
        s.execute("insert", &json!({ "name": name, "at": [5000, 5000] })).unwrap();
    }
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    let guess = |n: &str| seen["blocks"].as_array().unwrap().iter().find(|b| b["name"] == n).map(|b| b["guess"].as_str().unwrap().to_string());
    // The « cta » of « rectangulaire » is not an air handling unit.
    assert_eq!(guess("Clapet Coupe Feu rectangulaire").as_deref(), Some("fireDamper"));
    assert_eq!(guess("Bouche de soufflage - Collet rond à face rectangulaire").as_deref(), Some("supplyTerminal"));
    assert_eq!(guess("CLEV-Bouche VMC - Ø125").as_deref(), Some("extractTerminal"));
    assert_eq!(guess("Thermostat d'ambiance").as_deref(), Some("control:thermostat"));
    // A fan coil is known by its shape too; the word alone is left to the user.
    assert_eq!(guess("Ventilo-convecteur gainable 4 tubes").as_deref(), Some("ducted:water"));
    assert_eq!(guess("Ventilo-convecteur").as_deref(), Some("ignore"));
    assert_eq!(seen["layerKind"]["VRV BUREAUX RDC"], "refrigerantPair");
    let done = s.execute("ductconvert", &json!({ "blocks": [{ "name": "Ventilo-convecteur gainable 4 tubes", "as": "ducted:water" }] })).unwrap();
    assert_eq!(done["objects"], 2, "{done}");
    let unit = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::equipment_of(e)).unwrap();
    assert!(unit.water.is_some_and(|c| c.four_pipes), "{unit:?}");
}

#[test]
fn circles_drawn_by_hand_become_devices_tagged_with_the_number_beside_them() {
    let mut s = metric_on("Madoka");
    for (x, n) in [(0.0, "004"), (5000.0, "005")] {
        s.execute("circle", &json!({ "center": [x, 0.0], "radius": 130 })).unwrap();
        s.execute("text", &json!({ "at": [x - 100.0, -50.0], "text": "TH", "height": 125 })).unwrap();
        s.execute("mtext", &json!({ "at": [x + 300.0, 80.0], "text": format!("{{\\fArial|b0|i0|c0|p34;{n}}}"), "height": 125 })).unwrap();
    }
    // The wire to the unit, on the same layer, is not part of the symbol.
    s.execute("line", &json!({ "points": [[0.0, 0.0], [0.0, 3000.0]] })).unwrap();
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    assert_eq!(seen["layerKind"]["Madoka"], "control:thermostat");
    let done = s.execute("ductconvert", &json!({ "layers": [{ "name": "Madoka", "as": "control:thermostat" }], "hide": true })).unwrap();
    assert_eq!(done["problems"], json!([]));
    let d = s.doc().unwrap();
    let mut tags: Vec<String> = d.model.iter().filter_map(|e| cadcraft_doc::control_of(e)).map(|c| c.name).collect();
    tags.sort();
    assert_eq!(tags, ["004", "005"]);
    let visible = |kind: fn(&cadcraft_doc::EntityKind) -> bool| {
        d.model.iter().filter(|e| e.common.layer == "Madoka" && e.common.visible && kind(&e.kind)).count()
    };
    assert_eq!(
        visible(|k| matches!(k, cadcraft_doc::EntityKind::Circle(_) | cadcraft_doc::EntityKind::Text(_) | cadcraft_doc::EntityKind::MText(_))),
        0
    );
    assert_eq!(visible(|k| matches!(k, cadcraft_doc::EntityKind::Line(_))), 1, "the wire stays");
}

/// Draws the lines given on the current layer and makes them a block inserted at `at`.
fn block_of(s: &mut Session, name: &str, drawn: &[([f64; 2], [f64; 2])], at: [f64; 2]) {
    let before: std::collections::HashSet<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    lines(s, drawn);
    let new: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).filter(|h| !before.contains(h)).collect();
    s.execute("select", &json!({ "handles": new })).unwrap();
    s.execute("block", &json!({ "name": name, "base": [0, 0], "keep": "delete" })).unwrap();
    s.execute("insert", &json!({ "name": name, "at": at })).unwrap();
}

fn square(side: f64) -> Vec<([f64; 2], [f64; 2])> {
    let h = side / 2.0;
    vec![([-h, -h], [h, -h]), ([h, -h], [h, h]), ([h, h], [-h, h]), ([-h, h], [-h, -h])]
}

#[test]
fn bellows_become_a_flexible_duct_carrying_its_terminals_air_on_a_layer_that_was_off() {
    let mut s = metric_on("TERM");
    block_of(&mut s, "Bouche de soufflage 600x600", &square(600.0), [0.0, 1200.0]);
    s.execute("layer.new", &json!({ "name": "SOUPLES", "current": true })).unwrap();
    // A bellows 200 wide from 300 to 1100: a rung and two folds every 73 mm.
    let mut folds = Vec::new();
    let mut y = 300.0;
    while y + 73.0 <= 1100.0 {
        folds.push(([-63.5, y], [63.5, y]));
        folds.push(([-63.5, y], [-100.0, y + 36.5]));
        folds.push(([-100.0, y + 36.5], [-63.5, y + 73.0]));
        folds.push(([63.5, y], [100.0, y + 36.5]));
        folds.push(([100.0, y + 36.5], [63.5, y + 73.0]));
        y += 73.0;
    }
    lines(&mut s, &folds);
    // CADCraft's own layers turned off in the drawing: what is made on them must show.
    for name in ["M-HVAC-DUCT", "M-HVAC-DUCT-SUP", "M-HVAC-DIFF", "M-HVAC-SUPPLY"] {
        s.execute("layer.new", &json!({ "name": name })).unwrap();
        s.execute("layer.set", &json!({ "name": name, "on": false })).unwrap();
    }
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    assert!(seen["found"]["SOUPLES"].as_u64().unwrap() >= 1, "a layer of bellows alone is found");
    let done = s
        .execute(
            "ductconvert",
            &json!({ "layers": ["SOUPLES"], "blocks": [{ "name": "Bouche de soufflage 600x600", "as": "supplyTerminal" }], "hide": true }),
        )
        .unwrap();
    assert_eq!(done["problems"], json!([]));
    let d = s.doc().unwrap();
    let flex: Vec<_> = d.model.iter().filter_map(|e| Some((e, cadcraft_doc::duct_of(e)?))).filter(|(_, p)| p.flexible).collect();
    assert_eq!(flex.len(), 1);
    assert!((flex[0].1.diameter_mm - 200.0).abs() < 1.0);
    assert_eq!(flex[0].1.air, cadcraft_doc::AirDirection::Supply);
    for (e, _) in &flex {
        assert!(d.layers.iter().any(|l| l.name == e.common.layer && l.on), "{} is on", e.common.layer);
    }
}

#[test]
fn a_ducted_unit_blows_towards_its_supply_terminal_and_a_cassette_is_chosen_by_its_power() {
    let mut s = metric_on("CVC");
    // The unit is drawn 789 wide along its block's X: its air goes along Y, where the supply terminal is.
    block_of(
        &mut s,
        "Unité gainable fxdq20",
        &[
            ([-394.5, -321.5], [394.5, -321.5]),
            ([394.5, -321.5], [394.5, 321.5]),
            ([394.5, 321.5], [-394.5, 321.5]),
            ([-394.5, 321.5], [-394.5, -321.5]),
        ],
        [0.0, 0.0],
    );
    block_of(&mut s, "Bouche de soufflage 600", &square(600.0), [0.0, -1200.0]);
    // A cassette's arrows make its drawing 1374 wide; its label gives its power.
    let mut cassette = square(570.0);
    for (a, b) in [([0.0, 400.0], [0.0, 687.0]), ([0.0, -400.0], [0.0, -687.0]), ([400.0, 0.0], [687.0, 0.0]), ([-400.0, 0.0], [-687.0, 0.0])] {
        cassette.push((a, b));
    }
    block_of(&mut s, "Cassette 4 voies", &cassette, [5000.0, 0.0]);
    s.execute("mtext", &json!({ "at": [5400.0, 900.0], "text": "FFA35A9\\PP.C : 4,2kW\\PP.F : 3,4kW", "height": 100 })).unwrap();
    let done = s
        .execute(
            "ductconvert",
            &json!({ "blocks": [
                { "name": "Unité gainable fxdq20", "as": "ducted" },
                { "name": "Bouche de soufflage 600", "as": "supplyTerminal" },
                { "name": "Cassette 4 voies", "as": "cassette" }
            ] }),
        )
        .unwrap();
    assert_eq!(done["problems"], json!([]));
    let d = s.doc().unwrap();
    let units: Vec<_> = d.model.iter().filter_map(|e| Some((e, cadcraft_doc::equipment_of(e)?))).collect();
    let (unit, ducted) = units.iter().find(|(_, p)| p.kind == cadcraft_doc::EquipmentKind::Ducted).unwrap();
    assert!(ducted.length_mm > ducted.width_mm, "its long side is across its air: {} x {}", ducted.length_mm, ducted.width_mm);
    // A ducted unit blows out of its front (-Y of its block): turned, that side faces the terminal below it.
    let cadcraft_doc::EntityKind::Insert(i) = &unit.kind else { panic!("a unit is a block") };
    let front = (i.rotation.sin(), -i.rotation.cos());
    assert!(front.1 < -0.99, "it blows down, towards the terminal: {front:?}");
    let (_, cassette) = units.iter().find(|(_, p)| p.kind == cadcraft_doc::EquipmentKind::Cassette).unwrap();
    assert!(cassette.length_mm < 1000.0, "sized by its power, not by its arrows");
    assert!(cassette.capacity_kw.is_some_and(|k| (k - 3.4).abs() < 0.01));
}

#[test]
fn converted_objects_take_their_layers_colour_whatever_the_current_colour() {
    let mut s = metric_on("EXT");
    // The drawing's current colour is green (CECOLOR 3), as some plans come.
    s.doc_mut().unwrap().header.set_i64("CECOLOR", 3);
    lines(&mut s, &[([0.0, -100.0], [3000.0, -100.0]), ([0.0, 100.0], [3000.0, 100.0])]);
    let before: std::collections::HashSet<_> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.execute("ductconvert", &json!({ "layer": "EXT" })).unwrap();
    let d = s.doc().unwrap();
    let made: Vec<_> = d.model.iter().filter(|e| !before.contains(&e.handle)).collect();
    assert!(!made.is_empty());
    assert!(made.iter().all(|e| e.common.color == cadcraft_color::Color::from_aci(256)), "made ByLayer");
    assert_eq!(d.header.i64("CECOLOR", 256), 3, "the current colour is put back");
}

#[test]
fn the_power_given_to_a_unit_wins_over_the_one_its_label_says() {
    let mut s = metric_on("CVC");
    let mut cassette = square(570.0);
    for (a, b) in [([0.0, 400.0], [0.0, 687.0]), ([0.0, -400.0], [0.0, -687.0]), ([400.0, 0.0], [687.0, 0.0]), ([-400.0, 0.0], [-687.0, 0.0])] {
        cassette.push((a, b));
    }
    block_of(&mut s, "Cassette 4 voies", &cassette, [5000.0, 0.0]);
    s.execute("mtext", &json!({ "at": [5400.0, 900.0], "text": "P.F : 3,4kW", "height": 100 })).unwrap();
    let done = s
        .execute("ductconvert", &json!({ "blocks": [{ "name": "Cassette 4 voies", "as": "cassette", "capacityKw": 5.6, "heatingKw": 6.3 }] }))
        .unwrap();
    assert_eq!(done["problems"], json!([]));
    let unit = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::equipment_of(e)).expect("a unit");
    assert_eq!((unit.capacity_kw, unit.heating_kw), (Some(5.6), Some(6.3)));
}

#[test]
fn the_lines_and_polylines_of_a_layer_become_cables_of_a_circuit_and_a_section() {
    let mut s = metric_on("ELEC");
    // A single line, and a polyline of two segments.
    s.execute("line", &json!({ "points": [[0, 0], [4000, 0]] })).unwrap();
    s.execute("pline", &json!({ "points": [[0, 1000], [3000, 1000], [3000, 3000]] })).unwrap();
    let before = s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::cable_of(e).is_some()).count();
    assert_eq!(before, 0);
    let r =
        s.execute("ductconvert", &json!({ "layers": [{ "name": "ELEC", "as": "cable:lighting", "circuit": "TD1-C2", "size": "3G1.5" }] })).unwrap();
    assert_eq!(r["problems"], json!([]), "{r}");
    let cables: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| cadcraft_doc::cable_of(e)).collect();
    assert_eq!(cables.len(), 3, "one run per segment: {r}");
    assert!(cables.iter().all(|c| c.usage == cadcraft_doc::CableUsage::Lighting && c.circuit == "TD1-C2"));
    // The preview counts them too, so the window can offer to convert.
    let p = s.execute("ductconvert", &json!({ "layers": [{ "name": "ELEC", "as": "cable:lighting" }], "preview": true })).unwrap();
    assert_eq!(p["objects"], json!(3), "{p}");
    assert!(s.execute("ductconvert", &json!({ "layers": [{ "name": "ELEC", "as": "cable:nonsense" }] })).is_err());
}

#[test]
fn a_library_model_chosen_for_a_unit_gives_its_size_and_its_power() {
    let mut s = metric_on("CVC");
    let mut cassette = square(570.0);
    for (a, b) in [([0.0, 400.0], [0.0, 687.0]), ([0.0, -400.0], [0.0, -687.0]), ([400.0, 0.0], [687.0, 0.0]), ([-400.0, 0.0], [-687.0, 0.0])] {
        cassette.push((a, b));
    }
    block_of(&mut s, "Cassette 4 voies", &cassette, [5000.0, 0.0]);
    let done =
        s.execute("ductconvert", &json!({ "blocks": [{ "name": "Cassette 4 voies", "as": "cassette", "model": "Cassette 950 10 kW" }] })).unwrap();
    assert_eq!(done["problems"], json!([]), "{done}");
    let unit = s.doc().unwrap().model.iter().find_map(|e| cadcraft_doc::equipment_of(e)).expect("a unit");
    assert_eq!((unit.length_mm, unit.capacity_kw), (950.0, Some(10.0)));
}

/// A drawing in millimetres holding the definitions `blocks` (name, [(layer, object)]) and those layers.
fn with_blocks(layers: &[&str], blocks: Vec<(&str, Vec<(&str, cadcraft_doc::EntityKind)>)>) -> Session {
    let mut d = cadcraft_doc::Drawing::new_metric();
    d.header.set_i64("INSUNITS", 4);
    for (name, objects) in blocks {
        let mut b = cadcraft_doc::Block::new(name);
        for (layer, kind) in objects {
            let mut e = cadcraft_doc::Entity::new(d.new_handle(), kind);
            e.common.layer = layer.into();
            b.entities.push(e);
        }
        d.blocks.insert(name.into(), std::sync::Arc::new(b));
    }
    let mut s = Session::empty();
    s.open_drawing(d, "assembly", None);
    for l in layers {
        s.execute("layer.new", &json!({ "name": l })).unwrap();
    }
    s
}

fn seg(a: [f64; 2], b: [f64; 2]) -> cadcraft_doc::EntityKind {
    cadcraft_doc::EntityKind::Line(cadcraft_doc::Line {
        a: cadcraft_doc::geom::Vec3::new(a[0], a[1], 0.0),
        b: cadcraft_doc::geom::Vec3::new(b[0], b[1], 0.0),
    })
}

fn outline(layer: &'static str, half: f64) -> Vec<(&'static str, cadcraft_doc::EntityKind)> {
    let c = [[-half, -half], [half, -half], [half, half], [-half, half]];
    (0..4).map(|k| (layer, seg(c[k], c[(k + 1) % 4]))).collect()
}

fn reference(block: &str, at: [f64; 2], rotation: f64, scale_x: f64) -> cadcraft_doc::EntityKind {
    cadcraft_doc::EntityKind::Insert(cadcraft_doc::Insert {
        block: block.into(),
        insert: cadcraft_doc::geom::Vec3::new(at[0], at[1], 0.0),
        scale: cadcraft_doc::geom::Vec3::new(scale_x, 1.0, 1.0),
        rotation,
        ..Default::default()
    })
}

/// Where the objects `done` made are: a reference's point, else the middle of its box.
fn made_at(s: &Session, done: &Value) -> Vec<cadcraft_doc::geom::Vec2> {
    let d = s.doc().unwrap();
    done["handles"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| d.entity(cadcraft_doc::Handle::parse_hex(h.as_str()?)?))
        .map(|e| match &e.kind {
            cadcraft_doc::EntityKind::Insert(i) => i.insert.xy(),
            _ => {
                let b = cadcraft_doc::entity_bounds(d, e, 0);
                (b.min + b.max) * 0.5
            }
        })
        .collect()
}

/// An assembly pasted as one anonymous block (a unit, a diffuser on the supply layer, a grille on the return one, a supply duct) is opened:
/// each piece is converted where the reference puts it, turned or mirrored, the unit becomes a ducted unit, and the reference is set aside.
#[test]
fn an_assembly_block_is_converted_piece_by_piece_where_it_is_placed() {
    let mut unit = outline("0", 500.0);
    unit.extend([
        ("Soufflage", reference("Diffuseur", [2000.0, 0.0], 0.0, 1.0)),
        ("Reprise", reference("Grille 600x600", [-2000.0, 0.0], 0.0, 1.0)),
        ("Soufflage", seg([500.0, -125.0], [1800.0, -125.0])),
        ("Soufflage", seg([500.0, 125.0], [1800.0, 125.0])),
    ]);
    let mut s = with_blocks(
        &["Soufflage", "Reprise", "Unites"],
        vec![("Diffuseur", outline("0", 300.0)), ("Grille 600x600", outline("0", 300.0)), ("A$C1F2E3D4C", unit)],
    );
    let turned = s
        .doc_mut()
        .unwrap()
        .add(
            &cadcraft_doc::Space::Model,
            cadcraft_doc::Common { layer: "Unites".into(), ..Default::default() },
            reference("A$C1F2E3D4C", [10000.0, 0.0], std::f64::consts::FRAC_PI_2, 1.0),
        )
        .unwrap();
    let mirrored = s
        .doc_mut()
        .unwrap()
        .add(
            &cadcraft_doc::Space::Model,
            cadcraft_doc::Common { layer: "Unites".into(), ..Default::default() },
            reference("A$C1F2E3D4C", [20000.0, 0.0], 0.0, -1.0),
        )
        .unwrap();
    let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
    let guess = |name: &str| seen["blocks"].as_array().unwrap().iter().find(|b| b["name"] == name).map(|b| b["guess"].clone()).unwrap_or_default();
    assert_eq!(guess("A$C1F2E3D4C"), "ducted", "{seen}");
    assert_eq!(guess("Grille 600x600"), "extractTerminal", "the return layer says the air: {seen}");
    assert_eq!(guess("Diffuseur"), "supplyTerminal");

    let ask = json!({
        "layers": ["Soufflage"],
        "blocks": [{ "name": "A$C1F2E3D4C", "as": "ducted" }, { "name": "Grille 600x600", "as": "extractTerminal" }, { "name": "Diffuseur", "as": "supplyTerminal" }],
        "hide": true,
    });
    let done = s.execute("ductconvert", &ask).unwrap();
    assert_eq!(done["problems"], json!([]), "{done}");
    assert_eq!(runs(&done).len(), 1, "the two supply ducts are one size: {done}");
    assert_eq!(runs(&done)[0].0, "Ø250");
    let at = made_at(&s, &done);
    let near = |x: f64, y: f64| at.iter().any(|p| (p.x - x).abs() < 50.0 && (p.y - y).abs() < 50.0);
    // Turned a quarter: +x of the block goes up; mirrored: it goes left.
    for (x, y, what) in [
        (10000.0, 2000.0, "turned diffuser"),
        (10000.0, -2000.0, "turned grille"),
        (18000.0, 0.0, "mirrored diffuser"),
        (22000.0, 0.0, "mirrored grille"),
        (10000.0, 0.0, "turned unit"),
        (20000.0, 0.0, "mirrored unit"),
    ] {
        assert!(near(x, y), "{what} at {x}, {y}: {at:?}");
    }
    let d = s.doc().unwrap();
    assert!([turned, mirrored].iter().all(|h| !d.entity(*h).unwrap().common.visible), "the assemblies are set aside");
}

/// A straight duct drawn as an anonymous block (its two edges and its axis) is a duct; so is a thick polyline on a duct layer, and not on another.
#[test]
fn a_duct_drawn_as_a_block_or_a_thick_polyline_is_a_duct() {
    let mut s = with_blocks(
        &["Reprise", "Murs"],
        vec![
            (
                "*U12",
                vec![("0", seg([0.0, -125.0], [3000.0, -125.0])), ("0", seg([0.0, 0.0], [3000.0, 0.0])), ("0", seg([0.0, 125.0], [3000.0, 125.0]))],
            ),
            ("Grille", outline("0", 300.0)),
        ],
    );
    let on = |layer: &str| cadcraft_doc::Common { layer: layer.into(), ..Default::default() };
    let duct = s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Reprise"), reference("*U12", [0.0, 0.0], 0.0, 1.0)).unwrap();
    // The same duct turned, and a grille on the return layer that nothing is asked of: announced as left.
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Reprise"), reference("*U12", [0.0, 9000.0], 0.3, 1.0)).unwrap();
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Reprise"), reference("Grille", [0.0, -5000.0], 0.0, 1.0)).unwrap();
    let thick = |y: f64| {
        cadcraft_doc::EntityKind::LwPolyline(cadcraft_doc::LwPolyline {
            vertices: vec![
                cadcraft_doc::geom::PolyVertex { p: cadcraft_doc::geom::Vec2::new(0.0, y), ..Default::default() },
                cadcraft_doc::geom::PolyVertex { p: cadcraft_doc::geom::Vec2::new(4000.0, y), ..Default::default() },
            ],
            closed: false,
            const_width: 200.0,
            elevation: 0.0,
            plinegen: false,
        })
    };
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Reprise"), thick(3000.0)).unwrap();
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Murs"), thick(6000.0)).unwrap();
    let seen = s.execute("ductconvert", &json!({ "layers": ["Reprise", "Murs"], "preview": true })).unwrap();
    let counted: Vec<(String, u64)> =
        seen["runs"].as_array().unwrap().iter().map(|r| (r["size"].as_str().unwrap().to_string(), r["count"].as_u64().unwrap())).collect();
    assert_eq!(counted, [("Ø200".to_string(), 1), ("Ø250".to_string(), 2)], "the blocks and the polyline on the return layer, not the wall: {seen}");
    let done = s.execute("ductconvert", &json!({ "layers": ["Reprise"], "hide": true })).unwrap();
    assert!(!s.doc().unwrap().entity(duct).unwrap().common.visible, "the block drawing the duct is set aside: {done}");
    assert_eq!(done["blocksLeft"], 1, "the grille is left, not the ducts drawn as blocks: {done}");
}

/// A trunk with branches on both sides is cut at each of them, as when each duct is drawn by hand after the others.
#[test]
fn a_trunk_is_cut_at_every_branch_of_the_conversion() {
    let at = [1500.0, 3000.0, 4200.0, 7000.0];
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, -157.5], [9000.0, -157.5]), ([0.0, 157.5], [9000.0, 157.5])]);
    for (i, x) in at.iter().enumerate() {
        let (from, to) = if i % 2 == 0 { (157.5, 2157.5) } else { (-157.5, -2157.5) };
        lines(&mut s, &[([x - 80.0, from], [x - 80.0, to]), ([x + 80.0, from], [x + 80.0, to])]);
    }
    s.execute("ductconvert", &json!({ "layers": ["EXT"] })).unwrap();
    let ends = |s: &Session| {
        let d = s.doc().unwrap();
        let mut v: Vec<[i64; 4]> = d
            .model
            .iter()
            .filter_map(|e| d.duct_ends(e.handle))
            .map(|(_, a, b)| [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)].map(|c| c.round() as i64))
            .collect();
        v.sort_unstable();
        v
    };
    let made = ends(&s);
    let trunk: Vec<(i64, i64)> = made.iter().filter(|r| r[1] == 0 && r[3] == 0).map(|r| (r[0], r[2])).collect();
    assert_eq!(trunk, [(0, 1500), (1500, 3000), (3000, 4200), (4200, 7000), (7000, 9000)]);

    let mut by_hand = metric_on("EXT");
    by_hand.execute("ductadd", &json!({ "points": [[0, 0], [9000, 0]], "diameter": 315 })).unwrap();
    for (i, x) in at.iter().enumerate() {
        by_hand.execute("ductadd", &json!({ "points": [[x, 0], [x, if i % 2 == 0 { 2157.5 } else { -2157.5 }]], "diameter": 160 })).unwrap();
    }
    assert_eq!(ends(&by_hand), made);
}

/// The assembly of a unit whose supply diffuser has a name that says nothing: its layer, its size and its outline say it. The same block on a
/// layer that says nothing, or too big, is left; the axes drawn through the unit are not its body.
#[test]
fn a_diffuser_with_a_name_that_says_nothing_is_known_by_its_layer() {
    let mut unit = outline("Appareils", 500.0);
    unit.extend([
        ("Soufflage", reference("ZK77", [2000.0, 0.0], 0.0, 1.0)),
        ("Reprise", reference("Grille 600x600", [-2000.0, 0.0], 0.0, 1.0)),
        ("AXES", seg([-9000.0, 0.0], [9000.0, 0.0])),
    ]);
    let blocks = || vec![("ZK77", outline("0", 300.0)), ("Grille 600x600", outline("0", 300.0)), ("*U7", unit.clone())];
    let on = |layer: &str| cadcraft_doc::Common { layer: layer.into(), ..Default::default() };
    let made = |layer: &str, scale: f64| {
        let mut s = with_blocks(&["Soufflage", "Reprise", "Appareils", "AXES", "Divers"], blocks());
        let mut r = reference("ZK77", [0.0, 9000.0], 0.4, 1.0);
        if let cadcraft_doc::EntityKind::Insert(i) = &mut r {
            i.scale = cadcraft_doc::geom::Vec3::new(scale, scale, 1.0);
        }
        s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on(layer), r).unwrap();
        let seen = s.execute("ductconvert", &json!({ "preview": true })).unwrap();
        seen["blocks"].as_array().unwrap().iter().find(|b| b["name"] == "ZK77").map(|b| b["guess"].clone()).unwrap_or_default()
    };
    assert_eq!(made("Soufflage", 1.0), "supplyTerminal");
    assert_eq!(made("Reprise", 1.0), "extractTerminal");
    assert_eq!(made("Divers", 1.0), "ignore");
    assert_eq!(made("Soufflage", 5.0), "ignore", "3 m wide: no diffuser");

    let mut s = with_blocks(&["Soufflage", "Reprise", "Appareils", "AXES"], blocks());
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on("Appareils"), reference("*U7", [10000.0, 0.0], 0.0, 1.0)).unwrap();
    s.execute("planconvert", &json!({ "apply": true })).unwrap();
    let d = s.doc().unwrap();
    let mut airs: Vec<String> = d.model.iter().filter_map(|e| cadcraft_doc::air_terminal_of(e)).map(|t| format!("{:?}", t.air)).collect();
    airs.sort();
    assert_eq!(airs.len(), 2, "a return grille and a supply diffuser: {airs:?}");
    assert_ne!(airs[0], airs[1]);
    let units: Vec<_> = d.model.iter().filter_map(|e| cadcraft_doc::equipment_of(e)).collect();
    assert_eq!(units.len(), 1, "the unit between them");
}

/// The size of a refrigerant link is often a block holding a text: it is read where the reference puts it.
#[test]
fn a_label_drawn_as_a_block_gives_its_size() {
    let mut drawn = metric_on("X");
    drawn.execute("text", &json!({ "at": [0, 0], "height": 100, "text": "3/8\" - 5/8\"" })).unwrap();
    let text = drawn.doc().unwrap().model.iter().next().unwrap().kind.clone();
    let mut s = with_blocks(&["Liaisons VRV"], vec![("*U9", vec![("0", text)])]);
    let on = || cadcraft_doc::Common { layer: "Liaisons VRV".into(), ..Default::default() };
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on(), seg([50_000.0, 0.0], [58_000.0, 0.0])).unwrap();
    s.doc_mut().unwrap().add(&cadcraft_doc::Space::Model, on(), reference("*U9", [53_000.0, 150.0], 0.0, 1.0)).unwrap();
    let r = s.execute("ductconvert", &json!({ "layers": [{ "name": "Liaisons VRV", "as": "refrigerantPair" }], "preview": true })).unwrap();
    assert!(runs(&r)[0].0.contains("3/8"), "{}", r["runs"]);
}

#[test]
fn heaters_and_fans_are_proposed_on_plain_names_only() {
    for (name, kind) in [
        ("Aérotherme 20kW", "unitHeater"),
        ("Rideau d'air chaud", "airCurtain"),
        ("Panneau rayonnant 1500W", "radiantPanel"),
        ("Tourelle d'extraction T1", "roofFan"),
        ("Extracteur de gaine 200", "ductFan"),
        ("Extincteur CO2", "elec:fireExtinguisher"),
        ("RIA 33", "elec:fireHoseReel"),
        ("Tête sprinkler", "elec:sprinkler"),
        ("Borne WiFi", "elec:wiFiAccessPoint"),
        ("Interphone hall", "elec:intercom"),
        // Smoke extraction and a fan coil whose unit is not said are left alone.
        ("Tourelle de désenfumage", "ignore"),
        ("Ventilo-convecteur", "ignore"),
    ] {
        let mut s = metric_on("BLOC");
        lines(&mut s, &[([0.0, 0.0], [600.0, 0.0]), ([600.0, 0.0], [600.0, 600.0]), ([600.0, 600.0], [0.0, 600.0]), ([0.0, 600.0], [0.0, 0.0])]);
        let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
        s.execute("select", &json!({ "handles": all })).unwrap();
        s.execute("block", &json!({ "name": name, "base": [0, 0] })).unwrap();
        s.execute("insert", &json!({ "name": name, "at": [5000, 5000] })).unwrap();
        let seen = s.execute("ductconvert", &json!({"preview": true})).unwrap();
        assert_eq!(seen["blocks"][0]["guess"], kind, "{name}: {seen}");
    }
}

/// Two ducts of one layer, 2 m apart; in the drawing, or both in one block.
fn two_ducts(in_a_block: bool) -> Session {
    let mut s = metric_on("GAINE SOUFFLAGE");
    lines(
        &mut s,
        &[([0.0, 0.0], [4000.0, 0.0]), ([0.0, 200.0], [4000.0, 200.0]), ([0.0, 2000.0], [4000.0, 2000.0]), ([0.0, 2200.0], [4000.0, 2200.0])],
    );
    if in_a_block {
        let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
        s.execute("block", &json!({ "name": "PLAN", "handles": all, "base": [0, 0], "mode": "convert" })).unwrap();
        assert_eq!(count(&s), 1);
    }
    s
}

#[test]
fn a_run_asked_for_alone_is_the_only_one_made_and_only_its_lines_go() {
    for in_a_block in [false, true] {
        let mut s = two_ducts(in_a_block);
        let ask = |s: &mut Session, more: Value| {
            let mut p = json!({ "layers": ["GAINE SOUFFLAGE"], "hide": true });
            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            s.execute("ductconvert", &p).unwrap()
        };
        let seen = ask(&mut s, json!({ "preview": true }));
        let key = seen["list"].as_array().unwrap().iter().find(|r| r["a"][1].as_f64() < Some(1000.0)).unwrap()["key"].clone();
        assert_eq!(seen["list"].as_array().unwrap().len(), 2);

        let kept = ask(&mut s, json!({ "preview": true, "only": [key] }));
        assert_eq!((kept["list"].as_array().unwrap().len(), kept["runs"][0]["count"].as_u64()), (2, Some(1)), "the other stays listed");
        let done = ask(&mut s, json!({ "only": [key] }));
        assert_eq!(done["handles"].as_array().unwrap().len(), 1, "{done}");

        // The other one is still drawn, and the only one left to convert.
        let d = s.doc().unwrap();
        let left: Vec<bool> = match in_a_block {
            true => d.block("PLAN").unwrap().entities.iter().map(|e| e.common.visible).collect(),
            false => d.model.iter().filter(|e| matches!(e.kind, cadcraft_doc::EntityKind::Line(_))).map(|e| e.common.visible).collect(),
        };
        assert_eq!(left, [false, false, true, true], "in a block: {in_a_block}");
        let after = ask(&mut s, json!({ "preview": true }));
        let after = after["list"].as_array().unwrap();
        assert!(after.len() == 1 && after[0]["a"][1].as_f64() > Some(1000.0), "{after:?}");
    }
}

/// Makes all that is drawn a block `name` based at the origin, with one reference there.
fn all_in_block(s: &mut Session, name: &str) {
    let all: Vec<String> = s.doc().unwrap().model.iter().filter(|e| e.common.visible).map(|e| e.handle.hex()).collect();
    s.execute("select", &json!({ "handles": all })).unwrap();
    s.execute("block", &json!({ "name": name, "base": [0, 0] })).unwrap();
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> [([f64; 2], [f64; 2]); 4] {
    [([x, y], [x + w, y]), ([x + w, y], [x + w, y + h]), ([x + w, y + h], [x, y + h]), ([x, y + h], [x, y])]
}

#[test]
fn an_empty_list_of_picked_references_converts_none() {
    let mut s = metric_on("EXT");
    lines(&mut s, &rectangle(0.0, 0.0, 300.0, 300.0));
    all_in_block(&mut s, "Grille");
    let ask = |only: Value| json!({ "blocks": [{ "name": "Grille", "as": "supplyTerminal", "only": only }], "preview": true });
    assert_eq!(s.execute("ductconvert", &ask(json!([]))).unwrap()["objects"], json!(0));
    assert_eq!(s.execute("ductconvert", &ask(json!(null))).unwrap()["objects"], json!(1));
    assert!(s.execute("ductconvert", &ask(json!("AB"))).is_err(), "not a list");
}

#[test]
fn runs_with_the_same_middle_are_edited_apart() {
    let mut s = metric_on("EXT");
    // Two ducts crossing at their middles.
    lines(
        &mut s,
        &[
            ([-3000.0, -100.0], [3000.0, -100.0]),
            ([-3000.0, 100.0], [3000.0, 100.0]),
            ([-157.5, -4000.0], [-157.5, 4000.0]),
            ([157.5, -4000.0], [157.5, 4000.0]),
        ],
    );
    let seen = s.execute("ductconvert", &json!({ "layer": "EXT", "preview": true })).unwrap();
    let keys: std::collections::HashSet<&str> = seen["list"].as_array().unwrap().iter().filter_map(|r| r["key"].as_str()).collect();
    assert_eq!(keys.len(), seen["list"].as_array().unwrap().len(), "each run has its own name: {seen}");
}

#[test]
fn changing_the_air_of_a_run_keeps_its_height() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, 0.0], [5000.0, 0.0]), ([0.0, 600.0], [5000.0, 600.0])]);
    let layer = json!([{ "name": "EXT", "as": "rect", "height": 250 }]);
    let seen = s.execute("ductconvert", &json!({ "layers": layer, "preview": true })).unwrap();
    let key = seen["list"][0]["key"].clone();
    let edited = s.execute("ductconvert", &json!({ "layers": layer, "preview": true, "edits": [{ "key": key, "air": "extract" }] })).unwrap();
    assert_eq!(edited["list"][0]["size"], seen["list"][0]["size"]);
}

#[test]
fn a_long_edge_facing_two_pieces_gives_two_ducts() {
    let mut s = metric_on("EXT");
    lines(&mut s, &[([0.0, 0.0], [9000.0, 0.0]), ([0.0, 250.0], [4000.0, 250.0]), ([5000.0, 250.0], [9000.0, 250.0])]);
    let seen = s.execute("ductconvert", &json!({ "layers": [{ "name": "EXT", "as": "round" }], "preview": true })).unwrap();
    let length: f64 = runs(&seen).iter().map(|r| r.1).sum();
    assert!(length > 7.9, "both pieces are ducts: {seen}");
    assert_eq!(seen["unrecognized"], json!(0), "{seen}");
}

#[test]
fn a_pipe_is_cut_where_a_branch_ends_on_it() {
    let mut s = metric_on("EF");
    lines(&mut s, &[([0.0, 0.0], [6000.0, 0.0]), ([3000.0, 0.0], [3000.0, 2000.0])]);
    let seen = s.execute("ductconvert", &json!({ "layers": [{ "name": "EF", "as": "coldWater" }], "preview": true })).unwrap();
    assert_eq!(seen["list"].as_array().unwrap().len(), 3, "the trunk is two runs: {seen}");
}

#[test]
fn a_block_turned_by_any_angle_has_its_own_size_and_angle() {
    let size = |turn: f64| {
        let mut s = metric_on("EXT");
        lines(&mut s, &rectangle(0.0, 0.0, 1200.0, 400.0));
        all_in_block(&mut s, "CTA");
        s.execute("insert", &json!({ "name": "CTA", "at": [5000, 5000], "rotation": turn })).unwrap();
        let done = s.execute("ductconvert", &json!({ "blocks": [{ "name": "CTA", "as": "doubleFlow" }] })).unwrap();
        assert_eq!(done["problems"], json!([]), "{done}");
        let d = s.doc().unwrap();
        // (The last one: the reference put at the angle.)
        let h = cadcraft_doc::Handle::parse_hex(done["handles"].as_array().unwrap().last().unwrap().as_str().unwrap()).unwrap();
        let cadcraft_doc::EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a block") };
        let b = d
            .block(&i.block)
            .unwrap()
            .entities
            .iter()
            .fold(cadcraft_doc::geom::Bounds2::EMPTY, |a, e| a.union(&cadcraft_doc::entity_bounds(d, e, 0)));
        (b.max.x - b.min.x, b.max.y - b.min.y)
    };
    let (a, b) = (size(0.0), size(30.0));
    assert!((a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0, "turned, it is as big: {a:?} {b:?}");
}

#[test]
fn what_is_drawn_beside_a_duct_in_a_block_stays_on_screen() {
    let mut s = metric_on("GAINE SOUFFLAGE");
    lines(&mut s, &[([0.0, 0.0], [5000.0, 0.0]), ([0.0, 250.0], [5000.0, 250.0])]);
    s.execute("layer.new", &json!({ "name": "MOBILIER", "current": true })).unwrap();
    lines(&mut s, &rectangle(1000.0, 3000.0, 800.0, 600.0));
    all_in_block(&mut s, "ENSEMBLE");
    let done = s.execute("ductconvert", &json!({ "layers": ["GAINE SOUFFLAGE"], "hide": true })).unwrap();
    assert!(!done["handles"].as_array().unwrap().is_empty(), "{done}");
    let d = s.doc().unwrap();
    let shown = d.model.iter().any(|e| e.common.visible && matches!(&e.kind, cadcraft_doc::EntityKind::Insert(i) if i.block == "ENSEMBLE"));
    assert!(shown, "the furniture of the block was not converted");
    let inside: Vec<bool> = d.block("ENSEMBLE").unwrap().entities.iter().map(|e| e.common.visible).collect();
    assert_eq!(inside.iter().filter(|v| !**v).count(), 2, "only the two edges of the duct are hidden: {inside:?}");
}

#[test]
fn the_lines_of_a_cable_are_hidden_once_it_is_made() {
    let mut s = metric_on("CFO");
    lines(&mut s, &[([0.0, 0.0], [5000.0, 0.0]), ([5000.0, 0.0], [5000.0, 3000.0])]);
    let before: Vec<_> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    let done = s.execute("ductconvert", &json!({ "layers": [{ "name": "CFO", "as": "cable:power", "size": 2.5 }], "hide": true })).unwrap();
    assert_eq!(done["problems"], json!([]));
    let d = s.doc().unwrap();
    assert!(before.iter().all(|h| !d.entity(*h).unwrap().common.visible), "the cable replaces them");
}
