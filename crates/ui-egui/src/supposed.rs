//! How a value nobody gave shows, the same everywhere: in the colour of a warning and in words, so it is not taken for one that was typed.

use egui::{Response, RichText, Ui};

use crate::theme::Tokens;

/// The word beside a supposed value; `why` says where to give the real one.
pub fn mark(ui: &mut Ui, why: &str) -> Response {
    ui.label(RichText::new(crate::tl!("supposed")).color(Tokens::get().warn)).on_hover_text(why)
}

/// A supposed value itself, with the word.
pub fn value(ui: &mut Ui, text: &str, why: &str) -> Response {
    ui.label(RichText::new(format!("{text} ({})", crate::tl!("supposed"))).color(Tokens::get().warn)).on_hover_text(why)
}
