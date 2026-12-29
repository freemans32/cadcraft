//! The windows that read CADCraft objects, opened on a plan drawn elsewhere: they say what is missing and offer the conversion; and the
//! heating load's settings stay inside a small screen.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services, checksdlg, dialogs, heatloaddlg, quantitiesdlg, theme};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn window(app: CadApp, size: egui::Vec2) -> Harness<'static, CadApp> {
    let mut h = Harness::builder().with_size(size).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(6);
    h
}

fn plain_plan() -> CadApp {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    app.run("line", json!({"points": [[0, 0], [5000, 0]]})).unwrap();
    app
}

#[test]
fn an_empty_tab_offers_the_conversion_and_a_check_with_nothing_to_read_does_not_pass() {
    let mut app = plain_plan();
    quantitiesdlg::show_tab(&mut app, quantitiesdlg::Tab::Architecture);
    let mut h = window(app, egui::vec2(1200.0, 800.0));
    h.get_by_label("Convert Existing Drawing").click();
    h.run_steps(4);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("ductconvert"), "the button opens the conversion");

    let mut app = plain_plan();
    checksdlg::show_tab(&mut app, checksdlg::Tab::Plan);
    let h = window(app, egui::vec2(1200.0, 800.0));
    assert!(h.query_by_label("Convert Existing Drawing").is_some() && h.query_by_label("Nothing wrong found.").is_none());

    // With a wall to read, the check answers.
    let mut app = plain_plan();
    app.run("walladd", json!({"points": [[0, 0], [5000, 0]]})).unwrap();
    checksdlg::show_tab(&mut app, checksdlg::Tab::Plan);
    let h = window(app, egui::vec2(1200.0, 800.0));
    assert!(h.query_by_label("Convert Existing Drawing").is_none() && h.query_by_label("Nothing wrong found.").is_some());
}

#[test]
fn the_heating_load_settings_stay_inside_a_small_screen() {
    for width in [760.0, 1280.0] {
        let mut app = plain_plan();
        heatloaddlg::open(&mut app);
        let mut h = window(app, egui::vec2(width, 1400.0));
        h.get_by_label("Advanced settings").click();
        h.run_steps(20);
        for label in ["Water flow / return (°C)", "Climatic zone"] {
            for node in h.query_all_by_label(label) {
                assert!(node.rect().right() <= width, "{label} at {:?} on a screen of {width}", node.rect());
            }
            assert!(h.query_all_by_label(label).count() > 0, "{label} is there");
        }
    }
}

#[test]
fn show_colours_the_walls_of_one_thickness_alone_then_the_whole_plan_again() {
    let mut app = plain_plan();
    app.run("layer.new", json!({"name": "MURS", "current": true})).unwrap();
    let mut wall = |y: f64, thick: f64| {
        let r = app.run("line", json!({"points": [[0, y], [6000, y]]})).unwrap();
        app.run("line", json!({"points": [[0, y + thick], [6000, y + thick]]})).unwrap();
        cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap()
    };
    let (thin, thick) = (wall(5000.0, 100.0), wall(10000.0, 200.0));
    app.start("ductconvert");
    let mut h = window(app, egui::vec2(1400.0, 1400.0));
    let coloured = |h: &Harness<'static, CadApp>, w| h.state().canvas.tints.color_of(w).is_some();
    assert!(coloured(&h, thin) && coloured(&h, thick), "the window colours every wall");
    let click = |h: &mut Harness<'static, CadApp>| {
        h.get_all_by_label("Show").next().unwrap().click();
        h.run_steps(4);
    };
    click(&mut h);
    assert!(coloured(&h, thin) && !coloured(&h, thick), "only the walls asked for");
    click(&mut h);
    assert!(coloured(&h, thin) && coloured(&h, thick), "asked again, the whole plan");
}
