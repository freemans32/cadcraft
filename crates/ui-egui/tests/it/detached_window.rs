//! A tool window put in a system window of its own is drawn there and no longer in the main one, hands back the keys it does not use, and closes
//! with its window; the choice is kept across restarts.

use std::cell::RefCell;

use cadcraft_ui_egui::{CadApp, Services, dialogs};
use egui::{Context, Event, ImmediateViewport, Key, Modifiers, Pos2, RawInput, Rect, ViewportEvent, ViewportInfo, vec2};

thread_local! {
    /// What the child window receives, and how many times it was drawn.
    static CHILD: RefCell<(Vec<Event>, bool, usize)> = const { RefCell::new((Vec::new(), false, 0)) };
}

fn render_child(ctx: &Context, mut child: ImmediateViewport<'_>) {
    let (events, close) = CHILD.with(|c| {
        let mut c = c.borrow_mut();
        c.2 += 1;
        (std::mem::take(&mut c.0), std::mem::take(&mut c.1))
    });
    let mut input = RawInput { viewport_id: child.ids.this, events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 500.0))), ..Default::default() };
    let info = ViewportInfo { parent: Some(child.ids.parent), events: if close { vec![ViewportEvent::Close] } else { Vec::new() }, ..Default::default() };
    input.viewports.insert(child.ids.this, info);
    let mut out = ctx.run_ui(input, |ui| (child.viewport_ui_cb)(ui));
    out.textures_delta.clear();
}

fn frame(ctx: &Context, app: &mut CadApp) {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| dialogs::show(app, ui.ctx()));
    out.textures_delta.clear();
}

fn drawn() -> usize {
    CHILD.with(|c| std::mem::take(&mut c.borrow_mut().2))
}

#[test]
fn a_detached_tool_has_a_window_of_its_own_and_gives_back_the_keys_it_does_not_use() {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    Context::set_immediate_viewport_renderer(render_child);
    let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
    app.start("ui.charts");
    frame(&ctx, &mut app);
    assert_eq!(drawn(), 0, "inside the main window until it is detached");

    app.detached.set("charts", true);
    let kept = app.prefs_json();
    CHILD.with(|c| c.borrow_mut().0.push(Event::Key { key: Key::F8, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }));
    frame(&ctx, &mut app);
    assert!(drawn() > 0);
    let mut raw = RawInput::default();
    app.raw_input_hook(&ctx, &mut raw);
    assert!(raw.events.iter().any(|e| matches!(e, Event::Key { key: Key::F8, .. })), "{:?}", raw.events);

    CHILD.with(|c| c.borrow_mut().1 = true);
    frame(&ctx, &mut app);
    assert!(app.ui.dialog.is_none(), "closed with its window");

    let mut again = CadApp::new(cadcraft_engine::Session::new(), Services::default());
    again.load_prefs(&kept);
    assert!(again.detached.is("charts") && !again.detached.is("checks"));
}
