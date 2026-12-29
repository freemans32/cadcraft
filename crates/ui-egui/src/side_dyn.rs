//! The distance to the end of the wall, typed on the plan while an opening is being put ([`SideDistances`]): the two
//! provisional dimensions show as fields. What is typed goes into the active one, the left one first, and holds the opening at that distance;
//! Tab takes the figure to the other side, where typing again replaces it; Enter puts the opening; Esc gives it back to the mouse.
//!
//! As for the grips ([`crate::grip_dyn`]), the command line's text is the active field's text, and text that is no number goes to the command.

use cadcraft_engine::{Input, SideDistances};
use cadcraft_geom::Vec2;

use crate::CadApp;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SideDyn {
    /// The right field is the active one.
    second: bool,
    /// The figure Tab brought to the active field; what is typed next takes its place.
    carried: Option<String>,
}

/// The distance typed (drawing units) and the side it is on.
fn typed(app: &CadApp) -> Option<(bool, f64)> {
    let st = &app.canvas.side_dyn;
    let text = Some(app.cmd.buffer.trim()).filter(|t| !t.is_empty()).or(st.carried.as_deref())?;
    Some((st.second, cadcraft_engine::units::parse_distance(text).filter(|v| v.is_finite())?))
}

/// Where the cursor is, when the running command shows its two distances there and the value boxes are on.
fn cursor(app: &CadApp) -> Option<Vec2> {
    shown(app).and(app.canvas.cursor)
}

/// The two distances on show at the cursor.
pub(crate) fn shown(app: &CadApp) -> Option<SideDistances> {
    crate::cmdline::dyn_frame(app)?;
    app.session.side_distances(app.canvas.cursor?)
}

/// The place the typed distance holds the opening at, on the wall under `p`; `None` when nothing holds it.
pub fn constrain(app: &mut CadApp, p: Vec2) -> Option<Vec2> {
    if !app.session.prompting() {
        app.canvas.side_dyn = SideDyn::default();
    }
    crate::cmdline::dyn_frame(app)?;
    let (second, v) = typed(app)?;
    app.session.side_distances(p)?;
    app.session.side_point(p, second, v).ok()
}

/// Tab with a figure typed: it goes to the other side. `false` when nothing is typed (Tab then does its usual thing).
pub fn tab(app: &mut CadApp) -> bool {
    if cursor(app).is_none() || typed(app).is_none() {
        return false;
    }
    let text = app.cmd.buffer.trim().to_owned();
    app.cmd.clear_entry();
    let st = &mut app.canvas.side_dyn;
    st.second = !st.second;
    if !text.is_empty() {
        st.carried = Some(text);
    }
    true
}

/// Enter with a figure typed: the opening goes there, or the command says why it cannot. `false` when nothing is typed.
pub fn submit(app: &mut CadApp) -> bool {
    let (Some(c), Some((second, v))) = (cursor(app), typed(app)) else { return false };
    let done = app.session.side_point(c, second, v).and_then(|p| app.session.input(Input::Point(p)));
    clear(app);
    if let Err(e) = done {
        app.session.echo(e.to_string());
    }
    true
}

/// Forgets what is typed: the opening follows the mouse again. Whether there was something.
pub fn clear(app: &mut CadApp) -> bool {
    let held = cursor(app).is_some() && typed(app).is_some();
    app.canvas.side_dyn = SideDyn::default();
    if held {
        app.cmd.clear_entry();
    }
    held
}

/// Draws the two fields on the dimensions; `false` when there are none.
pub(crate) fn draw(app: &CadApp, p: &egui::Painter) -> bool {
    let (Some(xf), Some(sides)) = (app.canvas.xf, shown(app)) else { return false };
    let font = crate::theme::small();
    let st = &app.canvas.side_dyn;
    for (i, (at, live)) in sides.at.iter().zip(&sides.text).enumerate() {
        let active = (i == 1) == st.second;
        let entry = if app.cmd.buffer.is_empty() { st.carried.as_deref() } else { Some(app.cmd.buffer.as_str()) }.filter(|_| active);
        crate::grip_dyn::field(p, xf.to_screen(*at), entry.unwrap_or(live), &font, active, false, entry.is_none());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Pos2, Rect, vec2};

    fn run_frame(app: &mut CadApp, ctx: &egui::Context, events: Vec<Event>) {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        });
        out.textures_delta.clear();
    }

    fn key(key: Key) -> Vec<Event> {
        vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]
    }

    /// Where the openings are along the wall drawn on the X axis.
    fn places(app: &CadApp) -> Vec<f64> {
        let d = app.session.doc().unwrap();
        d.model
            .iter()
            .filter(|e| cadcraft_doc::opening_of(e).is_some())
            .filter_map(|e| match &e.kind {
                cadcraft_doc::EntityKind::Insert(i) => Some(i.insert.x),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_distance_typed_on_the_left_or_after_tab_on_the_right_places_the_opening() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        app.run("walladd", serde_json::json!({"points": [[0, 0], [8000, 0]]})).unwrap();
        let ctx = egui::Context::default();
        crate::framework::install_headless(&ctx);
        run_frame(&mut app, &ctx, Vec::new());
        app.run("zoom", serde_json::json!({"mode": "extents"})).unwrap();
        run_frame(&mut app, &ctx, Vec::new());
        app.start("openingadd");
        let at = app.canvas.xf.unwrap().to_screen(Vec2::new(4100.0, 0.0));
        run_frame(&mut app, &ctx, vec![Event::PointerMoved(at)]);
        assert!(app.session.side_distances(app.canvas.cursor.unwrap()).is_some(), "the cursor is on the wall");

        run_frame(&mut app, &ctx, vec![Event::Text("900".into())]);
        run_frame(&mut app, &ctx, key(Key::Enter));
        let left = places(&app);
        assert_eq!(left.len(), 1);
        // Typed again, Tab takes the figure to the other side: the same place seen from the other end.
        run_frame(&mut app, &ctx, vec![Event::Text("900".into())]);
        run_frame(&mut app, &ctx, key(Key::Tab));
        run_frame(&mut app, &ctx, key(Key::Enter));
        let both = places(&app);
        assert!(both.len() == 2 && (both[0] + both[1] - 8000.0).abs() < 1e-6 && both[0] < both[1], "{both:?}");

        // Too far: refused, nothing is put. Esc then gives the opening back to the mouse, the command goes on.
        run_frame(&mut app, &ctx, vec![Event::Text("7900".into())]);
        run_frame(&mut app, &ctx, key(Key::Enter));
        assert_eq!(places(&app).len(), 2);
        run_frame(&mut app, &ctx, vec![Event::Text("500".into())]);
        run_frame(&mut app, &ctx, key(Key::Escape));
        assert!(app.cmd.buffer.is_empty() && app.session.active_command_id() == Some("openingadd"));
    }
}
