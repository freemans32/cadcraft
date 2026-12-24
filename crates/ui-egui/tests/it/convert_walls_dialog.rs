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
    assert!(!h.get_by_label("Convert").accesskit_node().is_disabled(), "walls are ticked: there is something to convert");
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
    assert!(h.get_by_label("Convert").accesskit_node().is_disabled(), "there is no wall to put the door on");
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
