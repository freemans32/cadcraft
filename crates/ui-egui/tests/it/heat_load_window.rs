//! The heating load window says where its figures come from: each part of the building with the origin of its U, what the drawing lacks, and results
//! that follow the drawing.

use cadcraft_doc::{Drawing, LossKind, LossSource, layer_resistance, standard_slab_styles, standard_wall_layers, standard_wall_styles};
use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services, dialogs, heatloaddlg, i18n, theme};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

/// Two rooms wide of walls, the left one drawn as a room.
fn app() -> CadApp {
    let mut app = CadApp::new(Session::new(), Services::default());
    *app.session.doc_mut().unwrap() = Drawing::new_metric();
    let style = "Concrete block 200 + EPS 100 + plasterboard";
    app.run("walladd", json!({"points": [[0, 0], [8000, 0], [8000, 4000], [0, 4000]], "closed": true, "style": style})).unwrap();
    app.run("walladd", json!({"points": [[4000, 0], [4000, 4000]], "style": "Partition 72/48"})).unwrap();
    let room = json!({"points": [[200, 200], [3900, 200], [3900, 3800], [200, 3800]], "name": "Bureau", "use": "office", "ceilingHeight": 2.7});
    app.run("spaceadd", room).unwrap();
    app
}

fn window(app: CadApp) -> Harness<'static, CadApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1600.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            theme::apply(ui.ctx(), egui::Theme::Dark, false);
            dialogs::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(4);
    h
}

fn total(h: &Harness<'static, CadApp>) -> f64 {
    h.state().heat_load_dlg.as_ref().unwrap().load.as_ref().unwrap().total_w
}

/// The closed zone without a room is said, its button makes the room, and the figure follows without another click.
#[test]
fn a_zone_without_a_room_is_said_and_its_button_makes_it_a_room() {
    let mut a = app();
    heatloaddlg::open(&mut a);
    let mut h = window(a);
    assert!(h.query_by_label_contains("without a room").is_some());
    let before = total(&h);
    h.get_by_label("Create the room").click();
    h.run_steps(4);
    assert!(h.query_by_label_contains("without a room").is_none(), "it is a room now");
    assert_eq!(h.state().session.doc().unwrap().model.iter().filter(|e| cadcraft_doc::space_of(e).is_some()).count(), 2);
    assert!(total(&h) != before);
}

/// A change of the plan made outside the window is in its results on the next frame.
#[test]
fn the_results_follow_the_drawing() {
    let mut a = app();
    heatloaddlg::open(&mut a);
    let mut h = window(a);
    let before = total(&h);
    h.state_mut().run("openingadd", json!({"at": [1500, 0], "type": "window", "width": 1200})).unwrap();
    h.run_steps(2);
    assert!(total(&h) > before, "the window loses more than the wall it replaces");
}

/// The box on the line of a wall whose layers are known gives every outer wall the typed U; unticked, the layers are back.
#[test]
fn a_u_typed_on_the_line_of_a_wall_replaces_its_layers() {
    let mut a = app();
    heatloaddlg::open(&mut a);
    let mut h = window(a);
    let source = |h: &Harness<'static, CadApp>| {
        let dlg = h.state().heat_load_dlg.as_ref().unwrap();
        dlg.load.as_ref().unwrap().parts.iter().filter(|p| p.kind == LossKind::OuterWall).map(|p| p.source).collect::<Vec<_>>()
    };
    assert!(source(&h).contains(&LossSource::Layers));
    let tick = |h: &mut Harness<'static, CadApp>| {
        h.get_all_by_role_and_label(egui::accesskit::Role::CheckBox, "Type a U: Outer wall").next().unwrap().click();
        h.run_steps(3);
    };
    tick(&mut h);
    assert!(source(&h).iter().all(|s| *s == LossSource::Typed));
    tick(&mut h);
    assert!(source(&h).contains(&LossSource::Layers));
}

/// The style opened from the table comes back to the load when it is closed.
#[test]
fn closing_the_style_opened_from_the_load_goes_back_to_it() {
    let mut a = app();
    heatloaddlg::open(&mut a);
    let mut h = window(a);
    h.get_all_by_label("Style").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("wallstyles"));
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("heatload"));
}

/// What the window sends to HEATLOAD gives back the same recovery, whether typed, a unit's or nobody's.
#[test]
fn the_recovery_shown_is_the_one_sent() {
    for (recovery, chosen, unit) in [(0.0, false, None), (0.0, true, None), (0.5, true, None), (0.0, false, Some("CTA2".to_string()))] {
        let mut a = app();
        let s = cadcraft_doc::HeatLoadSettings { recovery, recovery_chosen: chosen, recovery_unit: unit, ..Default::default() };
        a.run("heatload", heatloaddlg::params(&s)).unwrap();
        let kept = &a.session.doc().unwrap().heat_load;
        assert_eq!((kept.recovery, kept.recovery_chosen, &kept.recovery_unit), (s.recovery, s.recovery_chosen, &s.recovery_unit));
    }
}

/// A layer read in French insulates as it does in English: its name says its material in both.
#[test]
fn the_supplied_layers_keep_their_material_in_french() {
    let styles = standard_wall_styles().into_iter().chain(standard_slab_styles());
    for c in styles.flat_map(|s| s.components).chain(standard_wall_layers()).chain(cadcraft_doc::floor_coverings()) {
        let fr = i18n::tr("fr", &c.name);
        assert_eq!(layer_resistance(fr), layer_resistance(&c.name), "{} / {fr}", c.name);
    }
}
