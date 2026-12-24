//! A bar to drag between the two halves of a tool window, a table above and its detail below. The share of the height the table takes is what is
//! kept, so that it holds when the window changes size.

use egui::{Response, Sense, Ui, vec2};

use crate::theme::Tokens;

/// The height of the bar, with room to take hold of it.
const BAR: f32 = 10.0;
/// How far an arrow key moves it.
const STEP: f32 = 24.0;

/// How the height of a window is shared.
pub struct Split {
    /// The height of the upper half.
    pub top: f32,
    /// What the two halves share.
    room: f32,
    /// The least height of the upper half and of the lower one.
    least: (f32, f32),
}

impl Split {
    /// Shares what is left of `ui`: `share` of it for the upper half, or `usual` points of it when the user has moved nothing.
    pub fn new(ui: &Ui, share: Option<f32>, usual: f32, least: (f32, f32)) -> Self {
        let room = (ui.available_height() - BAR - 2.0 * ui.spacing().item_spacing.y).max(1.0);
        let mut split = Self { top: 0.0, room, least };
        split.top = split.bounded(share.filter(|s| s.is_finite()).map_or(usual, |s| s * room));
        split
    }

    /// `top` leaving each half its least height; in a window too small for both, they shrink alike.
    fn bounded(&self, top: f32) -> f32 {
        let (above, below) = self.least;
        if above + below >= self.room { self.room * above / (above + below) } else { top.clamp(above, self.room - below) }
    }

    /// The bar, below the upper half. Dragged, or moved with the arrows once it has the focus, it changes `share`; a double click or Home forgets it.
    pub fn bar(&self, ui: &mut Ui, name: &str, share: &mut Option<f32>) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::click_and_drag());
        let response = response
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(crate::tl!("Drag to share the height, or use the Up and Down arrows. Double-click or Home: back to the usual share."));
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let mut wanted = None;
        if let (true, Some(p)) = (response.dragged(), response.interact_pointer_pos()) {
            wanted = Some(self.top + p.y - rect.center().y);
        }
        if response.has_focus() {
            // The arrows move the bar, not the focus.
            let filter = egui::EventFilter { vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
            let count = |key| ui.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, key)) as f32;
            let steps = count(egui::Key::ArrowDown) - count(egui::Key::ArrowUp);
            if steps != 0.0 {
                wanted = Some(self.top + steps * STEP);
            }
        }
        if let Some(top) = wanted {
            *share = Some(self.bounded(top) / self.room);
        }
        if response.double_clicked() || (response.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Home))) {
            *share = None;
        }
        self.describe(ui, &response, name);
        let tokens = Tokens::get();
        let hot = response.hovered() || response.dragged() || response.has_focus();
        let (width, color) = if hot { (3.0, tokens.accent) } else { (1.0, tokens.text_dim) };
        ui.painter().hline(rect.x_range(), rect.center().y, egui::Stroke::new(width, color));
        // A thicker middle says there is something to take hold of.
        let grip = egui::Rect::from_center_size(rect.center(), vec2(36.0, 4.0));
        ui.painter().rect_filled(grip, 2.0, color);
        response
    }

    fn describe(&self, ui: &Ui, response: &Response, name: &str) {
        let percent = |top: f32| f64::from((top / self.room * 100.0).round());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_orientation(egui::accesskit::Orientation::Horizontal);
            node.set_numeric_value(percent(self.top));
            node.set_min_numeric_value(percent(self.bounded(0.0)));
            node.set_max_numeric_value(percent(self.bounded(self.room)));
        });
    }
}
