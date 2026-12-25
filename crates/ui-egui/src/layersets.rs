//! Layer sets: the saved layer states as a quick switcher in the Layers palette.
//!
//! Choosing a state restores what it covers, as the Layer Properties manager does. The save button stores the layers' current state under
//! a name: a new name makes a new state, an existing name updates that state. A right-click renames or deletes the state shown. The field
//! shows the state the layers match, or "Unsaved Layer State". "At Open" is always in the list: the layers on and off, frozen and locked as
//! when the drawing was opened, kept for the session only.

use egui::{Key, Rect, RichText, Sense, pos2, vec2};
use serde_json::json;

use crate::CadApp;
use crate::icons::{self, Icon};
use crate::theme::Tokens;

/// The saved layer state the field names: the one last restored in this drawing (`picked`, by the palette, the Layer Properties Manager or
/// the command line) while the layers still match it; else, of the states the layers match, the one whose mask covers the most properties
/// (the first of equals), as a narrow state matches wherever a fuller one does; `None` when no saved state matches. Its index in
/// `d.layer_states`.
fn shown_state(d: &cadcraft_doc::Drawing, picked: Option<&str>) -> Option<usize> {
    let applied = |s: &cadcraft_doc::LayerState| cadcraft_engine::cmd::layer_state_is_applied(d, s);
    if let Some((i, _)) = d.layer_states.iter().enumerate().find(|(_, s)| Some(s.name.as_str()) == picked && applied(s)) {
        return Some(i);
    }
    let covered = |s: &cadcraft_doc::LayerState| (s.mask & cadcraft_doc::LayerState::ALL & !512).count_ones();
    let mut best: Option<(usize, u32)> = None;
    for (i, s) in d.layer_states.iter().enumerate() {
        let n = covered(s);
        if best.is_none_or(|(_, b)| n > b) && applied(s) {
            best = Some((i, n));
        }
    }
    best.map(|(i, _)| i)
}

/// Naming a set in place: (renaming this set, or saving when `None`; the text; focus given).
type Naming = (Option<String>, String, bool);

pub(crate) fn switcher(app: &mut CadApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    let Ok(st) = app.session.state() else { return };
    let d = &*st.doc;
    let edit_id = ui.scope_id().with("layerset_name");
    let mut editing: Option<Naming> = ui.data(|m| m.get_temp(edit_id));
    let names: Vec<String> = d.layer_states.iter().map(|st| st.name.clone()).collect();
    let row = shown_state(d, st.restored_layer_state.as_deref());
    let shown = row.and_then(|i| names.get(i)).cloned();
    let mut act: Option<(&str, serde_json::Value)> = None;
    // A name entered: the field stays until the command took it.
    let mut commit: Option<(&str, serde_json::Value)> = None;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let w = ui.available_width() - 40.0;
        if let Some((renaming, text, ready)) = editing.as_mut() {
            let resp = ui.add_sized(
                vec2(w, 24.0),
                egui::TextEdit::singleline(text).id(egui::Id::unique("layerset_name_field")).hint_text(crate::tl!("Layer state name")),
            );
            if !*ready {
                // Focus until the field has it (the command line takes typing from a field without focus),
                // then the offered name selected once, so typing replaces it.
                if !resp.has_focus() {
                    resp.request_focus();
                } else {
                    if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), resp.id) {
                        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
                        state.cursor.set_char_range(Some(all));
                        state.store(ui.ctx(), resp.id);
                    }
                    *ready = true;
                }
            } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                editing = None;
            } else if resp.lost_focus() {
                // Enter saves; a click elsewhere is no answer, so nothing is overwritten by it.
                let name = text.trim().to_string();
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                match renaming {
                    _ if !enter || name.is_empty() => editing = None,
                    Some(from) if *from == name => editing = None,
                    Some(from) => commit = Some(("layerstate.rename", json!({ "from": from.clone(), "to": name }))),
                    None => commit = Some(("layerstate.save", json!({ "name": name }))),
                }
            }
            return;
        }
        let label = shown.clone().unwrap_or_else(|| crate::tl!("Unsaved Layer State").to_string());
        // Drawn like the current-layer field above. The list has an id of its own: the right-click
        // menu shares the field's default popup id and closes that popup on every left click.
        let (rect, combo) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
        ui.painter().rect_filled(rect, 3.0, t.control);
        let combo_focused = combo.has_focus();
        // A long name is cut short before the chevron, and shown whole on hover.
        let mut job = egui::text::LayoutJob::simple_singleline(label.clone(), crate::theme::body(), t.text);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 30.0).max(0.0));
        let galley = ui.painter().layout_job(job);
        let combo = if galley.elided { combo.on_hover_text(&label) } else { combo };
        ui.painter().galley(pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, t.text);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(12.0, 12.0)), Icon::ChevronDown, false);
        combo.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &label));
        egui::Popup::from_toggle_button_response(&combo).id(ui.scope_id().with("layerset_list")).width(w).show(|ui| {
            egui::ScrollArea::vertical().id_salt("layer_states_menu").max_height(crate::palettes::LAYER_MENU_HEIGHT).show(ui, |ui| {
                let mut rows = Vec::with_capacity(names.len());
                for (i, n) in names.iter().enumerate() {
                    let r = ui.selectable_label(row == Some(i), n);
                    if r.clicked() {
                        act = Some(("layerstate.restore", json!({ "name": n })));
                        ui.close();
                    }
                    let focused = r.has_focus();
                    rows.push((r, focused));
                }
                crate::palettes::arrow_through_layer_names(ui, &rows, combo_focused, row);
            });
            if names.is_empty() {
                ui.label(RichText::new(crate::tl!("No saved layer states")).color(t.text_dim));
            }
            if !names.iter().any(|n| n == cadcraft_engine::AT_OPEN) {
                ui.separator();
                let r =
                    ui.selectable_label(false, cadcraft_engine::AT_OPEN).on_hover_text(crate::tl!("Switches layers on and off, frozen and locked"));
                if r.clicked() {
                    act = Some(("layerstate.restore", json!({ "name": cadcraft_engine::AT_OPEN, "only": "visibility" })));
                    ui.close();
                }
            }
        });
        combo.context_menu(|ui| {
            let Some(n) = &shown else {
                ui.label(RichText::new(crate::tl!("Unsaved Layer State")).color(t.text_dim));
                return;
            };
            if ui.button(crate::tl!("Rename")).clicked() {
                editing = Some((Some(n.clone()), n.clone(), false));
                ui.close();
            }
            if ui.button(crate::tl!("Delete")).clicked() {
                act = Some(("layerstate.delete", json!({ "name": n })));
            }
        });
        if icons::button(ui, Icon::Save, 24.0, "Save Layer State", false).clicked() {
            // The set shown is offered: Enter updates it, another name makes a new one.
            let offer = shown.clone().unwrap_or_default();
            editing = Some((None, offer, false));
        }
    });
    if let Some((id, p)) = commit {
        if app.run(id, p).is_ok() {
            editing = None;
        } else if let Some(e) = editing.as_mut() {
            // Taken or not allowed: the message is on the command line; the text stays, selected.
            e.2 = false;
        }
    }
    if let Some((id, p)) = act {
        let _ = app.run(id, p);
    }
    ui.data_mut(|m| match editing {
        Some(e) => {
            m.insert_temp(edit_id, e);
        }
        None => {
            m.remove::<Naming>(edit_id);
        }
    });
}
