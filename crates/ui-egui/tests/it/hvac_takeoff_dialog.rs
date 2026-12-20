//! The HVAC Quantities dialog opens from the command with no parameters, shows the quantities of the
//! level as tables and writes the spreadsheet.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services, dialogs, takeoffdlg, theme};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

#[test]
fn the_quantities_dialog_shows_the_tables_and_exports_the_spreadsheet() {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    app.run("ahuadd", json!({"at": [0, 0]})).unwrap();
    app.run("ductadd", json!({"points": [[800, -300], [4000, -300]], "diameter": 200, "air": "supply"})).unwrap();
    app.run("airterminaladd", json!({"at": [4000, -300], "flow": 200, "air": "supply"})).unwrap();
    // JSON calls keep the JSON form; typed, the command opens the dialog.
    app.run("hvactakeoff", json!({})).unwrap();
    assert!(app.ui.dialog.is_none());
    app.start("hvactakeoff");
    assert_eq!(app.ui.dialog.as_deref(), Some("quantities"));
    let t = app.takeoff_dlg.as_ref().unwrap().takeoff.clone().unwrap();
    assert_eq!((t.totals.duct_count, t.totals.terminals), (1, 1));
    let mut h = Harness::builder().with_size(egui::vec2(1000.0, 800.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    assert!(h.query_all_by_label("Ø200").count() >= 2, "the section of the duct and its sleeve (one each 3 m) are in the tables");
    assert!(h.query_by_label("CTA1").is_some(), "the unit is listed");
    // Export: the file is written, and its place said.
    let path = std::env::temp_dir().join(format!("cadcraft-takeoff-dialog-{}.csv", std::process::id()));
    h.state_mut().takeoff_dlg.as_mut().unwrap().path = path.to_str().unwrap().to_string();
    takeoffdlg::export(h.state_mut());
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert!(text.contains("Ø200"), "{text}");
    assert!(!h.state().takeoff_dlg.as_ref().unwrap().error, "{:?}", h.state().takeoff_dlg.as_ref().unwrap().message);
    // The Excel button writes a workbook (the extension becomes .xlsx) with the calculation note.
    let xlsx = path.with_extension("xlsx");
    takeoffdlg::export_excel(h.state_mut());
    let bytes = std::fs::read(&xlsx).unwrap();
    std::fs::remove_file(&xlsx).ok();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert!(String::from_utf8_lossy(&bytes).contains("Calculation note"));
    assert!(!h.state().takeoff_dlg.as_ref().unwrap().error);
}

#[test]
fn the_quantities_window_has_a_tab_for_each_trade_and_the_architecture_one_lists_the_walls_and_doors() {
    use cadcraft_ui_egui::quantitiesdlg::Tab;
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    let w = app.run("walladd", json!({"points": [[0, 0], [5000, 0]], "height": 2500})).unwrap()["handle"].clone();
    app.run("openingadd", json!({"wall": w, "distance": 1000, "from": "start", "type": "door"})).unwrap();
    // The architecture command opens the same window as the others, on its own tab.
    app.start("archtakeoff");
    assert_eq!((app.ui.dialog.as_deref(), app.quantities.tab), (Some("quantities"), Tab::Architecture));
    let mut h = Harness::builder().with_size(egui::vec2(1000.0, 800.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    assert!(h.query_by_label("D1").is_some(), "the door has its tag");
    // The other trades are tabs of the same window.
    for tab in ["Structure", "HVAC and plumbing", "Electricity", "Controls", "Pressure by room"] {
        h.get_by_label(tab).click();
        h.run_steps(4);
    }
    assert_eq!(h.state().quantities.tab, Tab::Losses);
    assert!(h.state().quantities.losses.is_some(), "the loss by room was computed when its tab was opened");
    assert_eq!(h.state().ui.dialog.as_deref(), Some("quantities"));
}

#[test]
fn the_checks_window_lists_what_is_wrong_and_the_rooms_use_the_limits_typed() {
    use cadcraft_ui_egui::checksdlg::Tab;
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    let w = app.run("walladd", json!({"points": [[0, 0], [5000, 0]], "height": 2500})).unwrap()["handle"].clone();
    app.run("openingadd", json!({"wall": w, "distance": 1000, "from": "start", "type": "door"})).unwrap();
    app.run("openingadd", json!({"wall": w, "distance": 1100, "from": "start", "type": "door"})).unwrap();
    app.run("spaceadd", json!({"points": [[0, 0], [5000, 0], [5000, 3000], [0, 3000]], "name": "Salon", "use": "mainRoom"})).unwrap();
    app.start("plancheck");
    assert_eq!((app.ui.dialog.as_deref(), app.checks.tab), (Some("checks"), Tab::Plan));
    assert!(app.checks.plan.as_ref().is_some_and(|p| p["total"].as_u64() > Some(0)), "two doors on top of each other");
    app.checks.minimums = "salon=20".into();
    let mut h = Harness::builder().with_size(egui::vec2(1000.0, 800.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    h.get_by_label("Rooms").click();
    h.run_steps(4);
    assert_eq!(h.state().checks.tab, Tab::Rooms);
    let r = h.state().checks.rooms.clone().expect("the rooms were checked");
    assert_eq!(r["problems"], json!(1), "Salon is 15 m², under the 20 typed: {r}");
    h.get_by_label("Clashes").click();
    h.run_steps(4);
    assert_eq!(h.state().checks.tab, Tab::Clashes);
}
