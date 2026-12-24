//! Tool windows that can leave the main window: a box « Detach » puts one in a system window of its own, to be moved to another screen. The choice
//! is kept across restarts. Where there is only one system window (the web), there is no box and the window stays inside.

use std::collections::BTreeSet;

use egui::{Context, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId};

use crate::CadApp;

/// The windows the user detached, by key.
#[derive(Default)]
pub struct Detached {
    keys: BTreeSet<String>,
    /// What was typed in a detached window that none of its fields took: the drawing's shortcuts and command line read it.
    typed: Vec<egui::Event>,
    modifiers: Option<egui::Modifiers>,
    /// The top left of the drawing area: a tool window opens there the first time, below the menu and the toolbars.
    pub start: egui::Pos2,
}

impl Detached {
    pub fn prefs(&self) -> serde_json::Value {
        serde_json::json!(self.keys)
    }

    pub fn load_prefs(&mut self, v: &serde_json::Value) {
        self.keys = v.as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect();
    }

    pub fn is(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub fn set(&mut self, key: &str, detached: bool) {
        if detached {
            self.keys.insert(key.to_string());
        } else {
            self.keys.remove(key);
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

/// Shows `tool` inside the main window, or in its own when it is detached.
pub fn show(detached: &mut Detached, ctx: &Context, tool: Tool, open: &mut bool, content: impl FnOnce(&mut Ui)) {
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
        .default_pos(detached.start + egui::vec2(16.0, 16.0))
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

fn own_window(detached: &mut Detached, ctx: &Context, tool: &Tool, open: &mut bool, content: impl FnOnce(&mut Ui)) {
    let blocked = ctx.memory(|m| m.top_modal_layer()).is_some();
    let window = viewport(tool.key);
    let builder = ViewportBuilder::default().with_title(tool.title.clone()).with_app_id(crate::os_window::app_id()).with_inner_size(tool.size);
    let mut content = Some(content);
    ctx.show_viewport_immediate(window, builder, |ui, _| {
        let Some(content) = content.take() else { return };
        egui::CentralPanel::default().show(ui, |ui| {
            // A question asked in the main window waits for its answer.
            if blocked {
                ui.disable();
            }
            detach_box(detached, ui, tool.key);
            if tool.scroll {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, content);
            } else {
                content(ui);
            }
        });
        if ui.input(|i| i.viewport().close_requested()) {
            *open = false;
        }
        if ui.memory(|m| m.focused().is_none()) && !blocked {
            let (typed, modifiers) = ui.input(|i| (i.events.iter().filter(|e| crate::docking::forwarded(e)).cloned().collect::<Vec<_>>(), i.modifiers));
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
