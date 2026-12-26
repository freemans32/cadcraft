//! A tool window put in a system window of its own is drawn there and no longer in the main one, hands back the keys it does not use, and closes
//! with its window; the choice is kept across restarts.

use std::cell::RefCell;

use cadcraft_ui_egui::{CadApp, Services, dialogs};
use egui::{
    Context, Event, ImmediateViewport, Key, Modifiers, Pos2, RawInput, Rect, Vec2, ViewportBuilder, ViewportEvent, ViewportInfo, WindowLevel, pos2,
    vec2,
};

thread_local! {
    /// What the child window receives, and how many times it was drawn.
    static CHILD: RefCell<(Vec<Event>, bool, usize)> = const { RefCell::new((Vec::new(), false, 0)) };
    /// What the child window was asked to be, and the size and position the user gives it.
    static ASKED: RefCell<ViewportBuilder> = RefCell::new(ViewportBuilder::default());
    static GIVEN: RefCell<Rect> = const { RefCell::new(Rect::from_min_max(Pos2::ZERO, pos2(700.0, 500.0))) };
}

fn render_child(ctx: &Context, mut child: ImmediateViewport<'_>) {
    let (events, close) = CHILD.with(|c| {
        let mut c = c.borrow_mut();
        c.2 += 1;
        (std::mem::take(&mut c.0), std::mem::take(&mut c.1))
    });
    ASKED.with(|a| *a.borrow_mut() = child.builder.clone());
    let given = GIVEN.with(|g| *g.borrow());
    let mut input =
        RawInput { viewport_id: child.ids.this, events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, given.size())), ..Default::default() };
    let info = ViewportInfo {
        outer_rect: Some(given),
        parent: Some(child.ids.parent),
        events: if close { vec![ViewportEvent::Close] } else { Vec::new() },
        ..Default::default()
    };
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

fn main_frame(ctx: &Context, app: &mut CadApp, focused: bool, monitor: Vec2) -> ViewportBuilder {
    let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
    let info = ViewportInfo { focused: Some(focused), monitor_size: Some(monitor), ..Default::default() };
    input.viewports.insert(egui::ViewportId::ROOT, info);
    let mut out = ctx.run_ui(input, |ui| dialogs::show(app, ui.ctx()));
    out.textures_delta.clear();
    ASKED.with(|a| a.borrow().clone())
}

fn charts_detached(prefs: &str) -> (Context, CadApp) {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    Context::set_immediate_viewport_renderer(render_child);
    let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
    app.load_prefs(prefs);
    app.start("ui.charts");
    (ctx, app)
}

/// The window opens again as the user left it, a smaller screen bounds it, and while it is open nothing asks it to move or change its size.
#[test]
fn a_detached_window_opens_as_it_was_left_and_inside_the_screen() {
    // The list of keys alone, as it was kept before the sizes.
    let (ctx, mut app) = charts_detached(r#"{"detachedWindows":["charts"]}"#);
    let monitor = vec2(1920.0, 1080.0);
    let first = main_frame(&ctx, &mut app, true, monitor);
    assert_ne!(first.app_id.as_deref(), Some(cadcraft_ui_egui::os_window::app_id()), "a desktop can tell it from the main window");
    let left = Rect::from_min_size(pos2(300.0, 200.0), vec2(1000.0, 700.0));
    GIVEN.with(|g| *g.borrow_mut() = left);
    main_frame(&ctx, &mut app, true, monitor);
    let after = main_frame(&ctx, &mut app, true, monitor);
    assert_eq!((after.inner_size, after.position), (first.inner_size, first.position), "resized by the user: not asked back");

    let kept = app.prefs_json();
    let (ctx, mut again) = charts_detached(&kept);
    let opened = main_frame(&ctx, &mut again, true, monitor);
    assert_eq!((opened.inner_size, opened.position), (Some(left.size()), Some(left.min)));

    let small = vec2(800.0, 600.0);
    let (ctx, mut again) = charts_detached(&kept.replace("300.0", "5000.0"));
    let opened = main_frame(&ctx, &mut again, true, small);
    assert!(opened.inner_size.is_some_and(|s| s.x < small.x && s.y < small.y), "{:?}", opened.inner_size);
    assert_eq!(opened.position, None, "its screen may be gone");
}

/// The window is above the drawing, but not above the file dialog, which takes the keyboard.
#[test]
#[cfg(not(target_os = "windows"))]
fn a_detached_window_is_on_top_only_while_the_program_has_the_keyboard() {
    let (ctx, mut app) = charts_detached(r#"{"detachedWindows":["charts"]}"#);
    let monitor = vec2(1920.0, 1080.0);
    assert_eq!(main_frame(&ctx, &mut app, true, monitor).window_level, Some(WindowLevel::AlwaysOnTop));
    assert_eq!(main_frame(&ctx, &mut app, false, monitor).window_level, Some(WindowLevel::Normal));
}

thread_local! {
    /// The lists and buttons of the child window (its value or name, and its middle), and whether a list is open.
    static CONTROLS: RefCell<(Vec<(egui::accesskit::Role, String, Pos2)>, bool)> = const { RefCell::new((Vec::new(), false)) };
}

/// Draws the child window, twice when it is clicked, as egui does each time something has to be measured first.
fn render_child_with_controls(ctx: &Context, mut child: ImmediateViewport<'_>) {
    let events = CHILD.with(|c| std::mem::take(&mut c.borrow_mut().0));
    let mut input = RawInput {
        viewport_id: child.ids.this,
        events,
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
        ..Default::default()
    };
    input.viewports.insert(child.ids.this, ViewportInfo { parent: Some(child.ids.parent), ..Default::default() });
    let mut open = false;
    let mut out = ctx.run_ui(input, |ui| {
        if ui.input(|i| i.pointer.any_click()) {
            ui.ctx().request_discard("test: force a second pass");
        }
        (child.viewport_ui_cb)(ui);
        open = egui::Popup::is_any_open(ui.ctx());
    });
    out.textures_delta.clear();
    let nodes = out.platform_output.accesskit_update.map(|u| u.nodes).unwrap_or_default();
    let controls = nodes.iter().filter_map(|(_, n)| {
        let b = n.bounds()?;
        let name = n.label().or(n.value()).unwrap_or_default().to_string();
        Some((n.role(), name, pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)))
    });
    CONTROLS.with(|c| *c.borrow_mut() = (controls.collect(), open));
}

/// The heating load window, detached and drawn.
fn heat_load_detached() -> (Context, CadApp) {
    let ctx = Context::default();
    ctx.enable_accesskit();
    ctx.set_embed_viewports(false);
    Context::set_immediate_viewport_renderer(render_child_with_controls);
    let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
    app.detached.set("heatload", true);
    app.start("heatload");
    for _ in 0..3 {
        frame(&ctx, &mut app);
    }
    (ctx, app)
}

fn click(ctx: &Context, app: &mut CadApp, wanted: impl Fn(egui::accesskit::Role, &str) -> bool) {
    let pos = CONTROLS.with(|c| c.borrow().0.iter().find(|(role, name, _)| wanted(*role, name)).map(|c| c.2)).expect("the control is in the window");
    let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for events in [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![], vec![]] {
        CHILD.with(|c| c.borrow_mut().0 = events);
        frame(ctx, app);
    }
}

/// Opening a list has the window drawn twice in one frame, to measure the list: the second time must draw it too.
#[test]
fn a_list_of_a_detached_window_opens_and_stays_open() {
    let (ctx, mut app) = heat_load_detached();
    assert!(!CONTROLS.with(|c| c.borrow().1));
    click(&ctx, &mut app, |role, _| role == egui::accesskit::Role::ComboBox);
    assert!(CONTROLS.with(|c| c.borrow().1), "the list is open after the click");
}

/// The second time a frame is drawn sees no click: it must not make the window forget the one of the first time.
#[test]
fn a_button_of_a_detached_window_works_in_a_frame_drawn_twice() {
    let (ctx, mut app) = heat_load_detached();
    let said = |app: &CadApp| app.heat_load_dlg.as_ref().and_then(|d| d.message.clone());
    let before = said(&app);
    click(&ctx, &mut app, |_, name| name == "Find the rooms on the plan");
    assert_ne!(said(&app), before, "the button did its work");
}
