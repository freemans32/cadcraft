//! Tool windows that can leave the main window: a box « Detach » puts one in a system window of its own, to be moved to another screen. The choice
//! is kept across restarts, with the size each window was left at. Where there is only one system window (the web), there is no box and the window stays inside.

use std::collections::BTreeMap;

use egui::{Context, Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel, vec2};
use serde::{Deserialize, Serialize};

use crate::CadApp;

/// The smallest window of a detached tool, in points.
const LEAST: Vec2 = vec2(480.0, 360.0);

/// Where the user left a tool window.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Place {
    /// In a window of its own.
    #[serde(default)]
    out: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<[f32; 2]>,
    /// The top left, where the system tells it (Wayland does not).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<[f32; 2]>,
    /// `at` was seen since the start: its screen is still there.
    #[serde(skip)]
    seen: bool,
}

/// What a window was opened with. It is asked for again unchanged at each frame: another size or position would move the window under the user's hand.
#[derive(Clone, Copy)]
struct Opened {
    frame: u64,
    size: Vec2,
    at: Option<Pos2>,
}

/// The tool windows the user detached, by key.
#[derive(Default)]
pub struct Detached {
    places: BTreeMap<String, Place>,
    opened: BTreeMap<&'static str, Opened>,
    /// What was typed in a detached window that none of its fields took: the drawing's shortcuts and command line read it.
    typed: Vec<egui::Event>,
    modifiers: Option<egui::Modifiers>,
    /// The top left of the drawing area: a tool window opens there the first time, below the menu and the toolbars.
    pub start: Pos2,
}

impl Detached {
    pub fn prefs(&self) -> serde_json::Value {
        serde_json::json!(self.places)
    }

    pub fn load_prefs(&mut self, v: &serde_json::Value) {
        self.places = match v.as_array() {
            // Before the places were kept: the keys of the detached windows alone.
            Some(keys) => keys.iter().filter_map(|k| Some((k.as_str()?.to_string(), Place { out: true, ..Default::default() }))).collect(),
            None => serde_json::from_value(v.clone()).unwrap_or_default(),
        };
    }

    pub fn is(&self, key: &str) -> bool {
        self.places.get(key).is_some_and(|p| p.out)
    }

    pub fn set(&mut self, key: &str, detached: bool) {
        self.places.entry(key.to_string()).or_default().out = detached;
    }

    /// The size and position to open `tool` with: where it was left, inside the screen.
    fn opening(&mut self, ctx: &Context, tool: &Tool) -> Opened {
        let frame = ctx.cumulative_frame_nr();
        let screen = ctx.input(|i| i.viewport().monitor_size).filter(|s| s.x > 0.0 && s.y > 0.0);
        let place = self.places.get(tool.key).cloned().unwrap_or_default();
        let finite = |v: [f32; 2]| v.iter().all(|x| x.is_finite()).then_some(v);
        let wanted = place.size.and_then(finite).map_or(tool.size, Vec2::from);
        let size = wanted.min(screen.map_or(Vec2::INFINITY, |s| s * 0.9)).max(LEAST);
        // A position from an earlier session may be on a screen that is no longer there: only one on the first screen is sure.
        let sure = |at: Pos2| place.seen || screen.is_some_and(|s| Rect::from_min_size(Pos2::ZERO, s - LEAST.min(s)).contains(at));
        let new = Opened { frame, size, at: place.at.and_then(finite).map(Pos2::from).filter(|at| sure(*at)) };
        let opened = self
            .opened
            .entry(tool.key)
            .and_modify(|o| {
                if frame > o.frame + 1 {
                    *o = new
                }
            })
            .or_insert(new);
        opened.frame = frame;
        *opened
    }

    /// Keeps the size and position the window of `key` has now.
    fn left_at(&mut self, key: &str, size: Vec2, at: Option<Pos2>) {
        let place = self.places.entry(key.to_string()).or_default();
        place.size = Some(size.round().into());
        if let Some(at) = at {
            (place.at, place.seen) = (Some(at.round().into()), true);
        }
    }
}

/// A tool window. `raise` brings it to the front this frame.
pub struct Tool {
    pub key: &'static str,
    pub title: String,
    pub size: Vec2,
    pub raise: bool,
    /// Whether the whole content scrolls (a window whose tables scroll by themselves does without).
    pub scroll: bool,
}

/// The system window of tool `key`.
pub fn viewport(key: &str) -> ViewportId {
    ViewportId::from_hash_of(("tool window", key))
}

/// Shows `tool` inside the main window, or in its own when it is detached. egui may draw a frame twice (a list that opens is measured first), and what
/// is not drawn the second time closes: `content` is then called again, without the clicks. It adds what was clicked (`|=`) to what it knows already.
pub fn show(detached: &mut Detached, ctx: &Context, tool: Tool, open: &mut bool, mut content: impl FnMut(&mut Ui)) {
    let possible = !cfg!(target_arch = "wasm32") && !ctx.embed_viewports();
    if possible && detached.is(tool.key) {
        own_window(detached, ctx, &tool, open, content);
        return;
    }
    let id = egui::Id::unique(("tool window", tool.key));
    if tool.raise {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
    }
    // It stays in the screen, with a margin for its frame and title.
    let screen = ctx.content_rect();
    egui::Window::new(tool.title)
        .id(id)
        .open(open)
        .default_pos(detached.start + vec2(16.0, 16.0))
        .default_size(tool.size.min(screen.size() * 0.9))
        .max_width((screen.width() - 32.0).max(200.0))
        .max_height((screen.height() - 80.0).max(200.0))
        .vscroll(tool.scroll)
        .show(ctx, |ui| {
            if possible {
                detach_box(detached, ui, tool.key);
            }
            content(ui);
        });
}

fn detach_box(detached: &mut Detached, ui: &mut Ui, key: &str) {
    let mut out = detached.is(key);
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        let shown = ui.checkbox(&mut out, crate::tl!("Detach")).on_hover_text(crate::tl!("In a window of its own, that can go on another screen."));
        if shown.changed() {
            detached.set(key, out);
        }
    });
}

/// Above the other windows while one of CADCraft's has the keyboard, so that a click on the drawing does not hide it. The file dialog and the other
/// programs take the keyboard, and a question asked in the main window has to be seen: the window is then an ordinary one. Not on Windows, where the
/// file dialog stops the program before the level could change. Wayland knows no levels: there, a rule of the desktop on the app id does it.
fn level(ctx: &Context, blocked: bool) -> WindowLevel {
    let ours = ctx.input(|i| i.raw.viewports.values().any(|v| v.focused == Some(true)));
    if ours && !blocked && !cfg!(target_os = "windows") { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }
}

fn own_window(detached: &mut Detached, ctx: &Context, tool: &Tool, open: &mut bool, mut content: impl FnMut(&mut Ui)) {
    let blocked = ctx.memory(|m| m.top_modal_layer()).is_some();
    let window = viewport(tool.key);
    let opened = detached.opening(ctx, tool);
    let mut builder = ViewportBuilder::default()
        .with_title(tool.title.clone())
        // Its own app id: the desktops that tile their windows can float this one.
        .with_app_id(format!("{}.dialog", crate::os_window::app_id()))
        .with_min_inner_size(LEAST)
        .with_inner_size(opened.size)
        .with_window_level(level(ctx, blocked));
    if let Some(at) = opened.at {
        builder = builder.with_position(at);
    }
    ctx.show_viewport_immediate(window, builder, |ui, _| {
        egui::CentralPanel::default().show(ui, |ui| {
            // A question asked in the main window waits for its answer.
            if blocked {
                ui.disable();
            }
            detach_box(detached, ui, tool.key);
            if tool.scroll {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, &mut content);
            } else {
                content(ui);
            }
        });
        let (whole, at) = ui.input(|i| {
            let v = i.viewport();
            ([v.minimized, v.maximized, v.fullscreen].contains(&Some(true)), v.outer_rect.map(|r| r.min))
        });
        if !whole {
            detached.left_at(tool.key, ui.ctx().content_rect().size(), at);
        }
        if ui.input(|i| i.viewport().close_requested()) {
            *open = false;
        }
        if ui.memory(|m| m.focused().is_none()) && !blocked {
            let (typed, modifiers) =
                ui.input(|i| (i.events.iter().filter(|e| crate::docking::forwarded(e)).cloned().collect::<Vec<_>>(), i.modifiers));
            if !typed.is_empty() {
                detached.typed.extend(typed);
                detached.modifiers = Some(modifiers);
            }
        }
    });
    if tool.raise {
        ctx.send_viewport_cmd_to(window, ViewportCommand::Focus);
    }
}

/// Hands what was typed in the detached windows to the main one.
pub fn forward(app: &mut CadApp, ctx: &Context) {
    let typed = std::mem::take(&mut app.detached.typed);
    let modifiers = app.detached.modifiers.take();
    app.forward_native_input(ctx, typed, modifiers);
}
