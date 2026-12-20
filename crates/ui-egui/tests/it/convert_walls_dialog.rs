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
