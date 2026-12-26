//! The lists of the window: the layers, the blocks, the runs found, and the choices of each row.

use super::{BlockRow, ConvertDlgState, Detected, LAYER_KINDS, LayerChoice, Row, block_kinds, doubtful, is_plan, layer_kinds};
use crate::theme::Tokens;
use egui::RichText;
use egui::Sense;
use egui::vec2;
use serde_json::Value;
use serde_json::json;

/// What a doubt says, for the person converting.
pub(super) fn doubt_text(d: &Detected) -> String {
    match d.doubt.as_deref() {
        Some("noLines") => crate::tl!("It holds no line to make it from").to_string(),
        Some("noClosed") => crate::tl!("It holds no closed outline to make it from").to_string(),
        Some("noSymbols") => crate::tl!("It holds no circle, small outline or block to make it from").to_string(),
        Some("noBlocks") => crate::tl!("It holds no block").to_string(),
        Some("looksLikeDucts") => crate::tl!("Its lines look like ducts, but its name does not say so: windows and stairs look the same").to_string(),
        Some("fromLayer") => crate::tl!("Its name says nothing: taken from its layer").to_string(),
        Some(other) if other.starts_with("alsoSays:") => {
            let role = other.trim_start_matches("alsoSays:");
            let label = cadcraft_engine::plan_roles().iter().find(|r| r.id == role).map_or(role, |r| r.label);
            crate::tf!("The name also says: {role}", role = crate::i18n::t(label)).to_string()
        }
        _ if d.how == "none" => crate::tl!("Nothing in the name says what it is").to_string(),
        _ if d.how == "content" => crate::tl!("Taken from what it holds, not from its name").to_string(),
        _ => String::new(),
    }
}

/// The cell that says what the name was read as, with a mark and the reason when that is doubtful.
pub(super) fn detected_cell(ui: &mut egui::Ui, d: &Detected) {
    let label = match d.role.as_str() {
        "none" => crate::tl!("Not recognised").to_string(),
        "ignore" => crate::tl!("Leave as it is").to_string(),
        "hvac" => crate::tl!("HVAC").to_string(),
        "stair" => crate::tl!("Stairs").to_string(),
        id => cadcraft_engine::plan_roles().iter().find(|r| r.id == id).map_or_else(|| id.to_string(), |r| crate::i18n::t(r.label).to_string()),
    };
    if doubtful(d) {
        let text = doubt_text(d);
        ui.label(RichText::new(format!("⚠ {label}")).color(Tokens::get().warn)).on_hover_text(text);
    } else {
        ui.label(label);
    }
}

/// A button that goes from one of the places `at` to the next at each click.
pub(super) fn next_place(ui: &mut egui::Ui, key: &str, at: &[(f64, f64)]) -> Option<(f64, f64)> {
    let id = egui::Id::unique(("convert_place", key));
    let next = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let place = *at.get(next % at.len().max(1))?;
    let text = if at.len() == 1 {
        crate::tl!("Show").to_string()
    } else {
        crate::tf!("Show {n} of {all}", n = next % at.len() + 1, all = at.len()).to_string()
    };
    let clicked = ui.small_button(text).on_hover_text(crate::tl!("Goes to it on the plan; click again for the next one.")).clicked();
    if clicked {
        ui.data_mut(|d| d.insert_temp(id, next + 1));
    }
    clicked.then_some(place)
}

pub(super) fn air_name(air: &str) -> &'static str {
    match air {
        "supply" => crate::i18n::t("Supply"),
        "extract" => crate::i18n::t("Extract"),
        "fresh" => crate::i18n::t("Fresh air"),
        "exhaust" => crate::i18n::t("Exhaust"),
        _ => crate::i18n::t("Auto"),
    }
}

/// A table whose header stays in place while the rows scroll: one fixed width per column.
pub(super) fn fixed_table<'a>(ui: &'a mut egui::Ui, id: &str, widths: &[f32], height: f32) -> egui_extras::TableBuilder<'a> {
    let mut t = egui_extras::TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .auto_shrink([false, false])
        .max_scroll_height(height)
        .min_scrolled_height(0.0)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
    for w in widths {
        t = t.column(egui_extras::Column::exact(*w));
    }
    t
}

pub(super) const ROW: f32 = 26.0;

/// The table of layers. Returns whether the ticks or a choice changed, and a layer to show or hide.
pub(super) fn table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> (bool, Option<Value>) {
    let (mut changed, mut layer_set) = (false, None);
    let rows: Vec<Row> = {
        let mut rows: Vec<Row> = st.rows.iter().filter(|r| st.shown(r)).cloned().collect();
        if st.by_ducts {
            rows.sort_by_key(|r| std::cmp::Reverse(r.ducts));
        }
        rows
    };
    let reveal = if st.reveal { rows.iter().position(|r| st.ticked.contains(&r.name)) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_layers").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_layers_grid", &[260.0, 120.0, 90.0, 70.0, 70.0, 130.0, 210.0, 170.0, 130.0, 260.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            h.col(|ui| {
                if ui.button(crate::tl!("Layer")).clicked() {
                    st.by_ducts = false;
                }
            });
            for name in ["Color", "Visibility", "Objects"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
            h.col(|ui| {
                if ui.button(crate::tl!("Ducts")).clicked() {
                    st.by_ducts = true;
                }
            });
            h.col(|ui| {
                ui.strong(crate::tl!("Detected air"));
            });
            h.col(|ui| {
                ui.strong(crate::tl!("Detected as"));
            });
            for name in ["Convert as", "Air", "Size if unlabelled"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, rows.len(), |mut row| {
                let r = &rows[row.index()];
                let mut on = st.ticked.contains(&r.name);
                row.col(|ui| {
                    if ui.checkbox(&mut on, r.name.as_str()).changed() {
                        changed = true;
                        if on {
                            st.ticked.insert(r.name.clone());
                        } else {
                            st.ticked.remove(&r.name);
                        }
                    }
                });
                row.col(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    crate::layers::swatch(ui.painter(), rect, r.color);
                    ui.label(crate::i18n::t(&r.color.name()).to_string());
                });
                row.col(|ui| {
                    let state = if r.frozen {
                        crate::i18n::t("Frozen")
                    } else if r.on {
                        crate::i18n::t("Visible")
                    } else {
                        crate::i18n::t("Off")
                    };
                    if ui.small_button(state).on_hover_text(crate::tl!("Show or hide this layer")).clicked() {
                        let show = r.frozen || !r.on;
                        layer_set =
                            Some(if show { json!({ "name": r.name, "on": true, "frozen": false }) } else { json!({ "name": r.name, "on": false }) });
                    }
                });
                row.col(|ui| {
                    ui.label(r.objects.to_string());
                });
                row.col(|ui| {
                    ui.label(r.ducts.map_or_else(|| "?".to_string(), |n| n.to_string()));
                });
                row.col(|ui| {
                    ui.label(if r.air == "auto" { "—" } else { air_name(&r.air) });
                });
                row.col(|ui| detected_cell(ui, &r.plan));
                if on {
                    // A layer ticked for the first time takes what its name says it is (walls, furniture…), not the duct reading of two lines.
                    let c = st.choices.entry(r.name.clone()).or_insert_with(|| LayerChoice {
                        kind: if is_plan(&r.guess) { r.guess.clone() } else { "auto".into() },
                        ..LayerChoice::default()
                    });
                    row.col(|ui| changed |= choose_kind(ui, ("convert_as", &r.name), layer_kinds(), &mut c.kind));
                    let duct = matches!(c.kind.as_str(), "auto" | "round" | "rect");
                    row.col(|ui| {
                        if duct {
                            egui::ComboBox::from_id_salt(("convert_air", &r.name)).selected_text(air_name(&c.air)).show_ui(ui, |ui| {
                                for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                                    changed |= ui.selectable_value(&mut c.air, a.to_string(), air_name(a)).changed();
                                }
                            });
                        } else {
                            ui.label("—");
                        }
                    });
                    row.col(|ui| changed |= layer_extra(ui, c));
                } else {
                    for _ in 0..3 {
                        row.col(|ui| {
                            ui.label("—");
                        });
                    }
                }
            });
        });
    });
    (changed, layer_set)
}

/// The names of the wall styles a converted wall can take: the library's.
pub(super) fn wall_layer_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| cadcraft_doc::standard_wall_layers().into_iter().map(|c| c.name).collect())
}

/// A drop-down list with a search field at its top: typing narrows the list. Returns the combo's response and the value (the first of an item) chosen.
pub(super) fn search_combo<S: std::hash::Hash + std::fmt::Debug>(
    ui: &mut egui::Ui,
    salt: S,
    shown: &str,
    width: f32,
    items: &[(String, String)],
    current: &str,
) -> (egui::Response, Option<String>) {
    let filter_id = ui.scope_id().with(("search_combo_filter", &salt));
    let mut chosen = None;
    let combo = egui::ComboBox::from_id_salt(&salt).selected_text(shown).width(width).show_ui(ui, |ui| {
        let mut filter: String = ui.memory(|m| m.data.get_temp(filter_id)).unwrap_or_default();
        let field = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(crate::i18n::t("Type to search")).desired_width(width - 16.0));
        if !field.has_focus() && filter.is_empty() {
            field.request_focus();
        }
        ui.memory_mut(|m| m.data.insert_temp(filter_id, filter.clone()));
        let wanted = filter.trim().to_lowercase();
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (value, label) in items {
                if (wanted.is_empty() || label.to_lowercase().contains(&wanted) || value.to_lowercase().contains(&wanted))
                    && ui.selectable_label(value == current, label).clicked()
                {
                    chosen = Some(value.clone());
                }
            }
        });
    });
    if combo.inner.is_none() || chosen.is_some() {
        ui.memory_mut(|m| m.data.remove::<String>(filter_id));
    }
    (combo.response, chosen)
}

pub(super) fn wall_style_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| cadcraft_doc::standard_wall_styles().into_iter().filter(|s| s.glazed_above_mm.is_none()).map(|s| s.name).collect())
}

pub(super) fn kind_label(kinds: &[(&str, &'static str)], kind: &str) -> &'static str {
    crate::i18n::t(kinds.iter().find(|k| k.0 == kind).map_or("Ignore", |k| k.1))
}

/// A list of kinds; returns whether the choice changed.
pub(super) fn choose_kind(ui: &mut egui::Ui, id: (&str, &str), kinds: &[(&str, &'static str)], kind: &mut String) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).width(150.0).selected_text(kind_label(kinds, kind)).show_ui(ui, |ui| {
        for (value, label) in kinds {
            changed |= ui.selectable_value(kind, (*value).to_string(), crate::i18n::t(label)).changed();
        }
    });
    changed
}

/// Whether a block of this kind is an indoor or outdoor unit, which has a power.
pub(super) fn is_unit(kind: &str) -> bool {
    let kind = kind.strip_suffix(":water").unwrap_or(kind);
    matches!(kind, "cassette" | "ducted" | "wallUnit" | "ceilingUnit" | "floorUnit" | "splitOutdoor" | "vrfOutdoor" | "chiller" | "heatPumpMonobloc" | "heatPumpSplit" | "radiantPanel" | "convector" | "electricTowelRail" | "unitHeater" | "airCurtain")
}

/// The catalogue entry a block becomes (a piece of furniture, a fixture, a unit of the library): a list with a box to find it by typing
/// (a name, a group or an id); empty: the nearest in size, or what the name says. `options` are (id, English label, group).
pub(super) fn model_combo(ui: &mut egui::Ui, block: &str, options: &[(String, String, String)], model: &mut String) -> bool {
    let mut changed = false;
    let auto = crate::i18n::t("Nearest in size");
    let shown = options.iter().find(|o| &o.0 == model).map_or_else(|| auto.to_string(), |o| crate::i18n::t(&o.1).to_string());
    egui::ComboBox::from_id_salt(("convert_block_model", block)).width(210.0).selected_text(shown).show_ui(ui, |ui| {
        let filter_id = ui.make_persistent_id(("convert_block_model_filter", block));
        let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
        let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(crate::i18n::t("Type to search")).desired_width(190.0));
        r.request_focus();
        let needle = filter.trim().to_lowercase();
        ui.data_mut(|d| d.insert_temp(filter_id, filter));
        if needle.is_empty() {
            changed |= ui.selectable_value(model, String::new(), auto.to_string()).changed();
        }
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (id, label, group) in options {
                let text = crate::i18n::t(label);
                let hay = format!("{text} {label} {group} {id}").to_lowercase();
                if needle.is_empty() || hay.contains(&needle) {
                    changed |= ui.selectable_value(model, id.clone(), text.to_string()).changed();
                }
            }
        });
    });
    changed
}

/// The entries a block of this kind can become: furniture, sanitary fixtures or the library's units of that kind; empty for the other kinds.
pub(super) fn model_options(kind: &str, units: &[(String, String)]) -> Vec<(String, String, String)> {
    match kind {
        "furniture" => cadcraft_doc::furniture_models().iter().map(|m| (m.id.to_string(), m.label.to_string(), m.group.to_string())).collect(),
        "sanitary" => cadcraft_doc::SanitaryKind::ALL.iter().map(|k| (k.name().to_string(), k.label().to_string(), "Sanitary".to_string())).collect(),
        k if is_unit(k) => units.iter().filter(|(_, u)| u == k).map(|(n, _)| (n.clone(), n.clone(), kind.to_string())).collect(),
        _ => Vec::new(),
    }
}

/// The last choice of a ticked layer: the height of a rectangular duct, or the size of a pipe with no label.
pub(super) fn layer_extra(ui: &mut egui::Ui, c: &mut LayerChoice) -> bool {
    let mut changed = false;
    if c.kind == "rect" || c.kind == "auto" {
        let height = ui.label(crate::tl!("Height"));
        changed |= ui.add(egui::DragValue::new(&mut c.height).range(50.0..=3000.0).suffix(" mm")).labelled_by(height.id).changed();
    } else if c.kind == "round" {
        ui.label("—");
    } else if c.kind.starts_with("cable:") {
        let circuit = ui.label(crate::tl!("Circuit"));
        changed |= ui.add(egui::TextEdit::singleline(&mut c.circuit).hint_text("TD1-C1").desired_width(70.0)).labelled_by(circuit.id).changed();
        let section = ui.label(crate::tl!("Section"));
        changed |= ui.add(egui::TextEdit::singleline(&mut c.size).hint_text("3G1.5").desired_width(60.0)).labelled_by(section.id).changed();
    } else {
        let refrigerant = c.kind.starts_with("refrigerant");
        let size = ui.label(if refrigerant { crate::tl!("Tube") } else { "DN" });
        changed |= ui.add(egui::TextEdit::singleline(&mut c.size).desired_width(46.0)).labelled_by(size.id).changed();
        if matches!(c.kind.as_str(), "refrigerantPair" | "refrigerantTriple") {
            let gas = ui.label(crate::tl!("Gas"));
            changed |= ui.add(egui::TextEdit::singleline(&mut c.gas).desired_width(46.0)).labelled_by(gas.id).changed();
        }
    }
    changed
}

/// The table of runs, one by one. Returns whether an edit changed, and a run to show.
pub(super) fn runs_table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> (bool, Option<(f64, f64)>) {
    let (mut changed, mut kept, mut show) = (false, false, None);
    let list: Vec<Value> = st.preview.as_ref().and_then(|v| v["list"].as_array()).cloned().unwrap_or_default();
    if list.is_empty() {
        ui.label(crate::tl!("No run yet: tick a layer, or click a duct or a pipe on the drawing."));
        return (false, None);
    }
    let needle = st.search.to_lowercase();
    let has = |r: &Value, k: &str| r[k].as_str().is_some_and(|l| l.to_lowercase().contains(&needle));
    let shown: Vec<&Value> = list.iter().filter(|r| needle.is_empty() || has(r, "layer") || has(r, "size")).collect();
    let accent = Tokens::get().accent;
    let reveal = if st.reveal { shown.iter().position(|r| st.focus.as_deref() == r["key"].as_str()) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_run_list").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_runs_grid", &[60.0, 150.0, 190.0, 170.0, 150.0, 130.0, 90.0, 90.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            for name in ["Keep", "Layer", "Convert as", "Size", "Air", "Detected air", "Length (m)", ""] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, shown.len(), |mut row| {
                let r = shown[row.index()];
                let Some(key) = r["key"].as_str() else { return };
                let detected = r["found"].as_str().or(r["as"].as_str()).unwrap_or("round");
                let mut e = st.edits.get(key).cloned().unwrap_or_default();
                let before = (e.skip, e.kind.clone(), e.size.clone(), e.air.clone());
                let mut on = !e.skip && st.kept.as_ref().is_none_or(|k| k.contains(key));
                row.col(|ui| {
                    if ui.checkbox(&mut on, "").changed() {
                        e.skip = !on && st.kept.is_none();
                        if let Some(k) = &mut st.kept {
                            if on {
                                k.insert(key.to_string())
                            } else {
                                k.remove(key)
                            };
                            kept = true;
                        }
                    }
                });
                let name = r["layer"].as_str().unwrap_or("");
                let focused = st.focus.as_deref() == Some(key);
                row.col(|ui| {
                    ui.label(if focused { RichText::new(name).strong().color(accent) } else { RichText::new(name) });
                });
                let mut kind = if e.kind.is_empty() { detected.to_string() } else { e.kind.clone() };
                row.col(|ui| {
                    let kinds: Vec<_> = LAYER_KINDS.iter().filter(|k| k.0 != "auto").copied().collect();
                    choose_kind(ui, ("convert_run_kind", key), &kinds, &mut kind);
                });
                e.kind = if kind == detected { String::new() } else { kind.clone() };
                row.col(|ui| {
                    // A size nothing on the plan gives (`?`) is asked for: type it here (3/8 - 5/8, a DN, 600x300, 250).
                    let hint = match r["size"].as_str() {
                        Some("?") | None => RichText::new(crate::tl!("Not found: type it")).color(accent),
                        Some(size) => RichText::new(size),
                    };
                    ui.add(egui::TextEdit::singleline(&mut e.size).hint_text(hint).desired_width(150.0));
                });
                let duct = matches!(kind.as_str(), "round" | "rect");
                row.col(|ui| {
                    if duct {
                        let shown_air = if e.air.is_empty() { crate::tl!("Layer's") } else { air_name(&e.air) };
                        egui::ComboBox::from_id_salt(("convert_run_air", key)).selected_text(shown_air).show_ui(ui, |ui| {
                            ui.selectable_value(&mut e.air, String::new(), crate::tl!("Layer's"));
                            for a in ["supply", "extract", "fresh", "exhaust"] {
                                ui.selectable_value(&mut e.air, a.to_string(), air_name(a));
                            }
                        });
                    } else {
                        ui.label("—");
                    }
                });
                // What the plan says: the air asked of the layer, else what its name or the blocks near it say.
                row.col(|ui| {
                    let asked = r["air"].as_str().filter(|a| *a != "auto");
                    let guess = r["guess"].as_str().filter(|a| *a != "auto");
                    ui.label(match (duct, asked.or(guess)) {
                        (true, Some(a)) => air_name(a).to_string(),
                        (true, None) => crate::tl!("Not found").to_string(),
                        _ => "—".to_string(),
                    });
                });
                row.col(|ui| {
                    ui.label(format!("{:.2}", r["length"].as_f64().unwrap_or(0.0)));
                });
                row.col(|ui| {
                    if ui.small_button(crate::tl!("Show")).clicked() {
                        let mid = |i: usize| Some((r["a"][i].as_f64()? + r["b"][i].as_f64()?) / 2.0);
                        show = mid(0).zip(mid(1));
                    }
                });
                if (e.skip, e.kind.clone(), e.size.clone(), e.air.clone()) != before {
                    changed = true;
                    if e.is_empty() {
                        st.edits.remove(key);
                    } else {
                        st.edits.insert(key.to_string(), e);
                    }
                }
            });
        });
    });
    changed |= kept && !st.recount();
    (changed, show)
}

/// The table of blocks. Returns whether the ticks or a choice changed.
pub(super) fn block_table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> bool {
    let mut changed = false;
    let rows: Vec<BlockRow> = st.blocks.iter().filter(|r| st.block_shown(r)).cloned().collect();
    if rows.is_empty() {
        ui.label(crate::tl!("This drawing has no block in model space."));
        return false;
    }
    let reveal = if st.reveal { rows.iter().position(|r| st.ticked_blocks.contains(&r.name)) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_blocks").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_blocks_grid", &[420.0, 70.0, 130.0, 210.0, 190.0, 230.0, 150.0, 130.0, 200.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            for name in ["Block", "Count", "Detected air", "Detected as", "Becomes", "Model", "Power (kW)", "Air", "Library"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, rows.len(), |mut row| {
                let r = &rows[row.index()];
                let mut on = st.ticked_blocks.contains(&r.name);
                row.col(|ui| {
                    let short: String = r.name.chars().take(70).collect();
                    if ui.checkbox(&mut on, short).on_hover_text(r.name.as_str()).changed() {
                        changed = true;
                        st.picked_blocks.remove(&r.name);
                        if on {
                            st.ticked_blocks.insert(r.name.clone());
                        } else {
                            st.ticked_blocks.remove(&r.name);
                        }
                    }
                });
                row.col(|ui| {
                    let n = st.picked_blocks.get(&r.name).filter(|_| on).map_or(r.count.to_string(), |h| format!("{} / {}", h.len(), r.count));
                    ui.label(n);
                });
                row.col(|ui| {
                    ui.label(if r.air == "auto" { "—" } else { air_name(&r.air) });
                });
                row.col(|ui| detected_cell(ui, &r.plan));
                let Some(c) = st.block_choices.get_mut(&r.name) else { return };
                row.col(|ui| changed |= choose_kind(ui, ("convert_block", &r.name), block_kinds(), &mut c.kind));
                // Which piece (a table, a sofa, a washbasin, a library unit) is chosen here, by typing a word to find it.
                row.col(|ui| {
                    let kind = if c.kind == "auto" { r.plan.building().unwrap_or("") } else { c.kind.as_str() };
                    let options = model_options(kind, &st.unit_models);
                    if options.is_empty() {
                        ui.label("—");
                    } else {
                        changed |= model_combo(ui, &r.name, &options, &mut c.model);
                    }
                });
                // The power of a unit: cooling and heating, kW; left empty, what the drawing says (a label near it, the code of its model).
                row.col(|ui| {
                    if is_unit(&c.kind) {
                        for (typed, hint) in [(&mut c.cooling, crate::i18n::t("Cooling")), (&mut c.heating, crate::i18n::t("Heating"))] {
                            changed |= ui.add(egui::TextEdit::singleline(typed).hint_text(hint).desired_width(60.0)).changed();
                        }
                    } else {
                        ui.label("—");
                    }
                });
                row.col(|ui| {
                    if c.kind == "fitting" {
                        egui::ComboBox::from_id_salt(("convert_block_air", &r.name)).selected_text(air_name(&c.air)).show_ui(ui, |ui| {
                            for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                                changed |= ui.selectable_value(&mut c.air, a.to_string(), air_name(a)).changed();
                            }
                        });
                    } else {
                        ui.label("—");
                    }
                });
                // Terminals and units have models; accessories do not.
                row.col(|ui| {
                    if c.kind.ends_with("Terminal") || is_unit(&c.kind) {
                        changed |= ui.checkbox(&mut c.save, crate::tl!("Save as new model")).changed();
                    } else {
                        c.save = false;
                        ui.label("—");
                    }
                });
            });
        });
    });
    changed
}
