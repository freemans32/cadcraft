//! The Convert Existing Drawing window converts what is not ducts too: with only a walls layer ticked, Convert is available.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services, convertdlg, dialogs, theme};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

#[test]
fn convert_is_available_with_only_a_walls_layer_ticked() {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    app.run("laymch", json!({"handles": [], "layer": "A-MURS"})).ok();
    for y in [0.0, 200.0] {
        let h = app.run("line", json!({"points": [[0, y], [5000, y]]})).unwrap()["handles"][0].clone();
        app.run("laymch", json!({"handles": [h], "layer": "A-MURS"})).unwrap();
    }
    convertdlg::open(&mut app);
    // Ticked by hand, without choosing what to convert it as.
    app.convert_dlg.as_mut().unwrap().ticked.insert("A-MURS".into());
    convertdlg::refresh(&mut app);
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    assert!(!h.get_by_label_contains("Convert what is").accesskit_node().is_disabled(), "walls are ticked: there is something to convert");
}

fn dialog_with(layers: &[(&str, &str, serde_json::Value)], ticked: &[&str]) -> Harness<'static, CadApp> {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    for (layer, command, params) in layers {
        let made = app.run(command, params.clone()).unwrap();
        let h = if made["handles"].is_array() { made["handles"][0].clone() } else { made["handle"].clone() };
        app.run("laymch", json!({"handles": [h], "layer": layer})).unwrap();
    }
    convertdlg::open(&mut app);
    for t in ticked {
        app.convert_dlg.as_mut().unwrap().ticked.insert((*t).into());
    }
    convertdlg::refresh(&mut app);
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    h
}

#[test]
fn the_wall_pieces_are_listed_by_thickness_with_the_style_each_takes() {
    let walls = [("A-MURS", "line", json!({"points": [[0, 0], [5000, 0]]})), ("A-MURS", "line", json!({"points": [[0, 70], [5000, 70]]}))];
    let h = dialog_with(&walls, &["A-MURS"]);
    assert!(h.query_by_label("Wall pieces found, by thickness").is_some());
    assert!(h.query_by_label("Pieces").is_some(), "the table of the pieces is there");
}

#[test]
fn doors_cannot_be_converted_before_the_walls() {
    let h = dialog_with(&[("A-PORTE", "arc", json!({"center": [1000, 100], "radius": 900, "start": 0, "end": 90}))], &["A-PORTE"]);
    assert!(h.get_by_label_contains("Convert what is").accesskit_node().is_disabled(), "there is no wall to put the door on");
    assert!(h.query_by_label_contains("Convert the walls first").is_some());
}

/// The automatic tab leaves a layer whose lines only look like ducts, and says when the drawing declares another unit than its own.
#[test]
fn the_automatic_tab_ticks_no_layer_that_only_looks_like_ducts_and_tells_the_unit() {
    let line = |layer, y| (layer, "line", json!({"points": [[0, y], [5000, y]]}));
    let mut h = dialog_with(&[line("A-MURS", 0), line("A-MURS", 200), line("XX", 2000), line("XX", 2160)], &[]);
    h.get_by_label("Automatic conversion").click();
    h.run_steps(4);
    let ticked = |h: &Harness<'static, CadApp>| h.state().convert_dlg.as_ref().unwrap().ticked.iter().cloned().collect::<Vec<_>>();
    assert_eq!(ticked(&h), ["A-MURS"]);
    assert!(h.query_by_label_contains("The drawing says it is in").is_none());

    h.state_mut().session.doc_mut().unwrap().header.set_i64("INSUNITS", 6);
    convertdlg::open(h.state_mut());
    h.run_steps(4);
    assert!(h.query_by_label_contains("The drawing says it is in m").is_some());
}

/// A plan exported from a model has a block for each wall: ticking the walls' layer converts them, without a row for each block.
#[test]
fn walls_each_in_a_block_are_converted_with_their_layer() {
    let line = |y| ("A-MURS", "line", json!({"points": [[0, y], [5000, y]]}));
    let mut h = dialog_with(&[line(0), line(200)], &[]);
    let app = h.state_mut();
    let lines: Vec<String> = app.session.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
    app.run("block", json!({"name": "Mur [12]", "base": [0, 0], "handles": lines})).unwrap();
    let block = app.session.doc().unwrap().model.iter().next().unwrap().handle.hex();
    app.run("laymch", json!({"handles": [block], "layer": "A-MURS"})).unwrap();
    convertdlg::open(app);
    h.run_steps(2);
    h.get_by_label("Set in detail").click();
    h.run_steps(4);
    h.get_by_label("Blocks").click();
    h.run_steps(4);
    assert!(h.query_by_label("Mur [12]").is_none(), "an element of the building has no choice of its own");
    h.get_by_label("Automatic conversion").click();
    h.run_steps(4);
    h.get_by_label_contains("Convert what is").click();
    h.run_steps(4);
    let walls = h.state().session.doc().unwrap().model.iter().filter(|e| cadcraft_doc::wall_of(e).is_some()).count();
    assert_eq!(walls, 1);
}

/// Opened on a plan, the window has already ticked what it is sure of; a layer whose name says two things waits to be confirmed.
#[test]
fn what_is_sure_is_ticked_at_opening_and_what_is_doubtful_waits_for_a_tick() {
    let line = |layer, y| (layer, "line", json!({"points": [[0, y], [5000, y]]}));
    let mut h = dialog_with(&[line("A-MURS", 0), line("A-MURS", 200), line("POUTRES MURS", 3000), line("POUTRES MURS", 3200)], &[]);
    let ticked = |h: &Harness<'static, CadApp>| h.state().convert_dlg.as_ref().unwrap().ticked.iter().cloned().collect::<Vec<_>>();
    assert_eq!(ticked(&h), ["A-MURS"]);
    assert!(h.query_by_label_contains("Convert what is sure").is_some());
    h.get_by_label_contains("Layer POUTRES MURS").click();
    h.run_steps(4);
    assert_eq!(ticked(&h), ["A-MURS", "POUTRES MURS"]);
    h.get_by_label_contains("Convert what is ticked").click();
    h.run_steps(4);
    let made = |of: &dyn Fn(&cadcraft_doc::Entity) -> bool| h.state().session.doc().unwrap().model.iter().any(|e| of(e));
    assert!(made(&|e| cadcraft_doc::wall_of(e).is_some()) && made(&|e| cadcraft_doc::struct_of(e).is_some()));
}

/// After a conversion, what was left is listed with its reason, and a button goes to it on the plan.
#[test]
fn a_door_left_by_the_conversion_is_gone_to_by_its_button() {
    let line = |y| ("A-MURS", "line", json!({"points": [[0, y], [5000, y]]}));
    let door = |x, y| ("A-PORTE", "arc", json!({"center": [x, y], "radius": 900, "start": 0, "end": 90}));
    let mut h = dialog_with(&[line(0), line(200), door(1000, 200), door(1000, 40000)], &[]);
    h.get_by_label_contains("Convert what is").click();
    h.run_steps(4);
    assert!(h.query_by_label_contains("Doors or windows with no wall under them: 1").is_some());
    assert!(h.query_by_label_contains("To confirm").is_none(), "what was just made is not to be converted again");
    h.get_by_label("Show").click();
    h.run_steps(4);
    let centre = h.state().session.state().unwrap().view().center;
    assert!((centre.y - 40000.0).abs() < 2000.0, "{centre:?}");
}

/// Once made, nothing is left ticked: neither a second click nor a new analysis converts the originals, now hidden, a second time.
#[test]
fn a_second_conversion_does_not_draw_the_walls_again() {
    let line = |y| ("A-MURS", "line", json!({"points": [[0, y], [5000, y]]}));
    let mut h = dialog_with(&[line(0), line(200)], &[]);
    h.get_by_label_contains("Convert what is").click();
    h.run_steps(4);
    let again = |h: &Harness<'static, CadApp>| h.get_by_label_contains("Convert what is").accesskit_node().is_disabled();
    assert!(again(&h));
    h.get_by_label("Analyse the drawing again").click();
    h.run_steps(4);
    assert!(again(&h));
}

/// Before converting, each object is in the colour of what it becomes; turned off, converted or closed, the plan is itself again.
#[test]
fn the_plan_shows_in_colours_what_the_conversion_will_make() {
    let line = |l, y| (l, "line", json!({"points": [[0, y], [5000, y]]}));
    let door = ("A-PORTE", "arc", json!({"center": [1000, 200], "radius": 900, "start": 0, "end": 90}));
    let mut h = dialog_with(&[line("A-MURS", 0), line("A-MURS", 200), door, line("DIVERS", 9000)], &[]);
    let color = |h: &Harness<'static, CadApp>, l: &str| {
        let e = h.state().session.doc().unwrap().model.iter().find(|e| e.common.layer == l).unwrap().handle;
        h.state().canvas.tints.color_of(e)
    };
    assert!(color(&h, "A-MURS").is_some() && color(&h, "A-PORTE").is_some());
    assert_ne!(color(&h, "A-MURS"), color(&h, "A-PORTE"));
    assert_eq!(color(&h, "DIVERS"), None);
    assert!(h.state().session.selection().is_empty(), "the colours take the place of the selection");
    assert!(h.query_by_label("Walls and structure: 2").is_some());
    h.get_by_label("Show in colours on the plan").click();
    h.run_steps(4);
    assert!(h.state().canvas.tints.is_empty());
    h.get_by_label("Show in colours on the plan").click();
    h.run_steps(4);
    assert!(!h.state().canvas.tints.is_empty());
    h.state_mut().ui.dialog = None;
    h.run_steps(4);
    assert!(h.state().canvas.tints.is_empty());
}

/// The bar below the tables gives the upper half what it takes from the lower one, by hand or with the arrows, and leaves each its least height.
#[test]
fn the_bar_between_the_table_and_the_result_shares_the_height() {
    let line = |y| ("A-MURS", "line", json!({"points": [[0, y], [5000, y]]}));
    let mut h = dialog_with(&[line(0), line(200)], &["A-MURS"]);
    h.get_by_label("Set in detail").click();
    h.run_steps(4);
    let bar = |h: &Harness<'static, CadApp>| h.get_by_label("Share of the table and of the result below").rect();
    let button = |h: &Harness<'static, CadApp>| h.get_by_label("Convert").rect();
    let (usual, below) = (bar(&h), button(&h).top() - bar(&h).bottom());
    let drag = |h: &mut Harness<'static, CadApp>, by: f32| {
        let from = bar(h).center();
        h.drag_at(from);
        h.run_steps(2);
        h.hover_at(from + egui::vec2(0.0, by));
        h.run_steps(2);
        h.drop_at(from + egui::vec2(0.0, by));
        h.run_steps(4);
    };
    drag(&mut h, -40.0);
    let moved = bar(&h);
    assert!((usual.top() - moved.top() - 40.0).abs() < 1.5, "{usual:?} {moved:?}");
    assert!((button(&h).top() - moved.bottom() - below).abs() < 1.5, "what is below follows the bar");
    let kept = h.state().prefs_json();

    drag(&mut h, -2000.0);
    let highest = bar(&h);
    assert!(highest.top() > h.get_by_label("Layer").rect().bottom() + 40.0, "rows are left above");
    drag(&mut h, 2000.0);
    let lowest = bar(&h);
    assert!(lowest.top() > highest.top() && button(&h).bottom() + 40.0 < 800.0, "the buttons and rows are left below: {lowest:?}");

    h.key_press(egui::Key::ArrowUp);
    h.run_steps(4);
    assert!(bar(&h).top() < lowest.top(), "the bar has the focus: the arrows move it");
    h.key_press(egui::Key::Home);
    h.run_steps(4);
    assert!((bar(&h).top() - usual.top()).abs() < 1.5, "back to the usual share");

    h.state_mut().load_prefs(&kept);
    h.run_steps(4);
    assert!((bar(&h).top() - moved.top()).abs() < 1.5, "kept from one session to the next");
}
