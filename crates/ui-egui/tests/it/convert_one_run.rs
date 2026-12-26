//! The conversion window, runs one by one: a click on the plan keeps the run under the cursor, not its whole layer.

use cadcraft_engine::Session;
use cadcraft_engine::doc::{EntityKind, duct_of};
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, Services, convertdlg};
use egui::{Event, Modifiers, PointerButton, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

const LAYER: &str = "GAINE SOUFFLAGE";

/// Two ducts of one layer, 2 m apart, drawn as lines or both in one block; the window open on its runs tab.
fn plan(in_a_block: bool) -> Harness<'static, CadApp> {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    app.run("layer.new", json!({ "name": LAYER, "current": true })).unwrap();
    for y in [0, 200, 2000, 2200] {
        app.run("line", json!({ "points": [[0, y], [4000, y]] })).unwrap();
    }
    if in_a_block {
        let all: Vec<String> = app.session.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
        app.run("block", json!({ "name": "PLAN", "handles": all, "base": [0, 0], "mode": "convert" })).unwrap();
    }
    app.run("select", json!({ "clear": true })).unwrap();
    app.run("layer.new", json!({ "name": "0", "current": true })).ok();
    // The ducts to the right of the window.
    app.run("view.set", json!({ "center": [-3000, 1000], "height": 10000 })).unwrap();
    app.canvas.zoom_pending = false;
    convertdlg::open(&mut app);
    app.convert_dlg.as_mut().unwrap().ticked.insert(LAYER.into());
    let mut h = Harness::builder()
        .with_context_setup(cadcraft_ui_egui::framework::install_headless)
        .with_size(vec2(2400.0, 1100.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(5);
    button(&mut h, "Set in detail");
    button(&mut h, "Layers");
    button(&mut h, "Runs: one by one");
    h
}

fn button(h: &mut Harness<'_, CadApp>, name: &str) {
    h.get_all_by_label(name).last().unwrap().click();
    h.run_steps(4);
}

fn click(h: &mut Harness<'_, CadApp>, x: f64, y: f64, modifiers: Modifiers) {
    let pos = h.state().canvas.xf.unwrap().to_screen(Vec2::new(x, y));
    h.event(Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
        h.run_steps(2);
    }
}

/// The heights on the plan of the runs coloured, then of the ducts made.
fn coloured(h: &Harness<'_, CadApp>) -> Vec<f64> {
    h.state().canvas.tints.runs.iter().map(|r| r.0.y).collect()
}

#[test]
fn a_click_on_a_duct_converts_that_duct_alone() {
    for in_a_block in [false, true] {
        let mut h = plan(in_a_block);
        assert!(h.state().session.selection().is_empty(), "nothing selected on arriving");
        // Between the two lines of the lower duct, then beside everything.
        click(&mut h, 1000.0, 100.0, Modifiers::NONE);
        assert_eq!(coloured(&h), [100.0], "in a block: {in_a_block}");
        click(&mut h, 1000.0, 1100.0, Modifiers::NONE);
        assert_eq!(coloured(&h), [100.0]);
        assert!(h.query_by_label_contains("No duct or pipe here").is_some());
        // A second one, taken back.
        click(&mut h, 3000.0, 2050.0, Modifiers::NONE);
        assert_eq!(coloured(&h).len(), 2);
        click(&mut h, 3000.0, 2050.0, Modifiers::SHIFT);
        assert_eq!(coloured(&h), [100.0]);

        button(&mut h, "Convert");
        let d = h.state().session.doc().unwrap();
        assert_eq!(d.model.iter().filter(|e| duct_of(e).is_some()).count(), 1, "in a block: {in_a_block}");
        let lines = |e: &cadcraft_doc::Entity| matches!(e.kind, EntityKind::Line(_)) && e.common.visible;
        let seen = d.model.iter().filter(|e| lines(e)).count() + d.block("PLAN").map_or(0, |b| b.entities.iter().filter(|e| lines(e)).count());
        assert_eq!(seen, 2, "the lines of the other duct stay, in a block: {in_a_block}");
        // It can be converted after, by a click too.
        click(&mut h, 1000.0, 2100.0, Modifiers::NONE);
        assert_eq!(coloured(&h), [2100.0]);
        // So can one drawn while the window is open.
        for y in [-1000, -800] {
            let line = h.state_mut().run("line", json!({ "points": [[0, y], [4000, y]] })).unwrap()["handles"].clone();
            h.state_mut().run("laymch", json!({ "handles": line, "layer": LAYER })).unwrap();
        }
        click(&mut h, 1000.0, -900.0, Modifiers::NONE);
        assert!(coloured(&h).contains(&-900.0));
    }
}
