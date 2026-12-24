//! The automatic conversion: what it is asked, what it is unsure of, and what it answers.

use super::offices::Store;
use super::tables::air_name;
use super::tables::doubt_text;
use super::tables::next_place;
use super::{BlockRow, ConvertDlgState, MAX_WARNINGS, colors, is_annotation, points};
use crate::theme::Tokens;
use egui::RichText;
use serde_json::Value;

/// The choice of the unit the plan is drawn in; whether it was changed.
pub(super) fn unit_choice(ui: &mut egui::Ui, st: &mut ConvertDlgState) -> bool {
    let label = ui.label(crate::tl!("Drawn in"));
    let auto = match &st.units {
        Some((found, _)) if st.unit == "auto" => format!("{} ({found})", crate::i18n::t("Auto")),
        _ => crate::i18n::t("Auto").to_string(),
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt("convert_unit")
        .selected_text(if st.unit == "auto" { auto.as_str() } else { st.unit.as_str() })
        .show_ui(ui, |ui| {
            for u in ["auto", "mm", "cm", "m", "in", "ft"] {
                let shown = if u == "auto" { crate::i18n::t("Auto") } else { u };
                changed |= ui.selectable_value(&mut st.unit, u.to_string(), shown).changed();
            }
        })
        .response
        .labelled_by(label.id);
    changed
}

/// A run to show on the drawing: its two ends and its layer.
pub(super) type ShownRun = ([f64; 2], [f64; 2], String);

/// What the automatic tab asks of the window after a frame.
#[derive(Default)]
pub(super) struct AutoAsk {
    /// Tick everything again.
    pub(super) again: bool,
    /// The colours on the plan were turned on or off.
    pub(super) recolour: bool,
    /// A place to show, and the run there to highlight.
    pub(super) show: Option<(f64, f64)>,
    pub(super) run: Option<ShownRun>,
    /// A run to fix on the Runs tab.
    pub(super) fix: Option<String>,
    /// A run's air or its leaving out changed.
    pub(super) edited: bool,
    /// A doubtful layer or block was ticked or unticked.
    pub(super) ticked: bool,
}

/// The layers and blocks whose meaning was read but is not sure, each to tick or leave, with the reason. How many there are, and whether one changed.
pub(super) fn doubtful_list(ui: &mut egui::Ui, st: &mut ConvertDlgState, kept: &Store) -> (usize, bool) {
    let (layers, blocks) = (st.doubtful_layers(kept), st.doubtful_blocks(kept));
    let total = layers.len() + blocks.len();
    if total == 0 {
        return (0, false);
    }
    ui.label(RichText::new(crate::tl!("To confirm: tick what is right")).strong());
    let mut changed = false;
    let label = |kind: &str| crate::i18n::t(cadcraft_engine::plan_roles().iter().find(|r| r.id == kind).map_or("", |r| r.label)).to_string();
    for name in layers {
        let Some(row) = st.rows.iter().find(|r| r.name == name) else { continue };
        let Some(kind) = row.plan.building().map(str::to_string) else { continue };
        let text = crate::tf!("Layer {name}: {role}. {why}", name = name, role = label(&kind), why = doubt_text(&row.plan)).to_string();
        let mut on = st.ticked.contains(&name);
        if ui.checkbox(&mut on, text).changed() {
            changed = true;
            if on {
                let c = st.choices.entry(name.clone()).or_default();
                if c.kind == "auto" {
                    c.kind = kind;
                }
                st.ticked.insert(name);
            } else {
                st.ticked.remove(&name);
            }
        }
    }
    for name in blocks {
        let Some(row) = st.blocks.iter().find(|b| b.name == name) else { continue };
        let role = row.plan.building().map(label).unwrap_or_default();
        let text =
            crate::tf!("Block {name} (× {n}): {role}. {why}", n = row.count, name = name, role = role, why = doubt_text(&row.plan)).to_string();
        let mut on = st.ticked_blocks.contains(&name);
        if ui.checkbox(&mut on, text).changed() {
            changed = true;
            if on {
                st.ticked_blocks.insert(name);
            } else {
                st.ticked_blocks.remove(&name);
            }
        }
    }
    ui.separator();
    (total, changed)
}

/// The automatic tab: what was ticked and what is doubtful, each with its air to choose, a box to leave it out, a way to see it or fix it.
pub(super) fn auto_panel(ui: &mut egui::Ui, st: &mut ConvertDlgState, kept: &Store, height: f32) -> AutoAsk {
    let mut ask = AutoAsk::default();
    let warn = Tokens::get().warn;
    ask.again = ui.button(crate::tl!("Analyse the drawing again")).clicked();
    ask.recolour = colors::legend(ui, st);
    let list: Vec<Value> = st.preview.as_ref().and_then(|v| v["list"].as_array()).cloned().unwrap_or_default();
    egui::ScrollArea::vertical().id_salt("convert_auto").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        let to_confirm = doubtful_list(ui, st, kept);
        ask.ticked = to_confirm.1;
        if st.preview.is_none() {
            if to_confirm.0 == 0 {
                ui.label(crate::tl!("Nothing to convert was found."));
            }
            return;
        }
        let mut doubts = to_confirm.0;
        for r in &list {
            let Some(key) = r["key"].as_str() else { continue };
            let layer = r["layer"].as_str().unwrap_or("");
            let size = r["size"].as_str().unwrap_or("");
            let mut e = st.edits.get(key).cloned().unwrap_or_default();
            let is_duct = matches!(r["as"].as_str(), Some("round" | "rect"));
            let no_size = size == "?" && e.size.trim().is_empty();
            let no_air = is_duct && r["air"].as_str().is_none_or(|a| a == "auto") && r["guess"].as_str().is_none_or(|a| a == "auto");
            // A doubt stays listed once answered, so the answer can be seen and changed.
            if !(no_size || no_air || e.skip) {
                continue;
            }
            doubts += 1;
            let before = (e.skip, e.air.clone());
            let text = if no_size {
                crate::tf!("{layer}: size not found", layer = layer).to_string()
            } else {
                crate::tf!("{layer}: air direction not found ({size})", layer = layer, size = size).to_string()
            };
            ui.horizontal(|ui| {
                ui.checkbox(&mut e.skip, crate::tl!("Ignore")).on_hover_text(crate::tl!("Leave this run out of the conversion"));
                let answered = e.skip || (!no_size && !e.air.is_empty());
                ui.label(if answered { RichText::new(text) } else { RichText::new(text).color(warn) });
                if is_duct && !e.skip {
                    let shown = if e.air.is_empty() { crate::tl!("Choose the air") } else { air_name(&e.air) };
                    egui::ComboBox::from_id_salt(("convert_auto_air", key)).selected_text(shown).show_ui(ui, |ui| {
                        for a in ["supply", "extract", "fresh", "exhaust"] {
                            ui.selectable_value(&mut e.air, a.to_string(), air_name(a));
                        }
                    });
                }
                if ui.small_button(crate::tl!("Show")).clicked() {
                    let pt = |k: &str| Some([r[k][0].as_f64()?, r[k][1].as_f64()?]);
                    if let (Some(a), Some(b)) = (pt("a"), pt("b")) {
                        ask.show = Some(((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0));
                        ask.run = Some((a, b, layer.to_string()));
                    }
                }
                if no_size && ui.small_button(crate::tl!("Fix in Runs")).clicked() {
                    ask.fix = Some(key.to_string());
                }
            });
            if (e.skip, e.air.clone()) != before {
                ask.edited = true;
                if e.is_empty() {
                    st.edits.remove(key);
                } else {
                    st.edits.insert(key.to_string(), e);
                }
            }
        }
        let Some(v) = &st.preview else { return };
        let mut line = |ui: &mut egui::Ui, text: String, at: Vec<(f64, f64)>| {
            doubts += 1;
            ui.horizontal(|ui| {
                ask.show = ask.show.or(next_place(ui, &text, &at));
                ui.label(RichText::new(text).color(warn));
            });
        };
        for w in v["warnings"].as_array().into_iter().flatten().take(MAX_WARNINGS) {
            let measured = w["measured"].as_str().unwrap_or("");
            let text = if w["what"] == "height" {
                crate::tf!("No size label: {size} supposed", size = measured).to_string()
            } else {
                crate::tf!(
                    "Label Ø{label} beside a duct measured Ø{measured}",
                    label = w["text"].as_str().unwrap_or("").trim_start_matches('Ø'),
                    measured = measured.trim_start_matches('Ø')
                )
                .to_string()
            };
            line(ui, text, w["at"][0].as_f64().zip(w["at"][1].as_f64()).into_iter().collect());
        }
        let left: Vec<&str> = st.rows.iter().filter(|r| r.ducts.is_some_and(|n| n > 0) && is_annotation(&r.name)).map(|r| r.name.as_str()).collect();
        if !left.is_empty() {
            line(ui, crate::tf!("Layers left out, they look like annotations: {names}", names = left.join(", ")).to_string(), Vec::new());
        }
        let unknown: Vec<&BlockRow> = st.blocks.iter().filter(|b| st.block_choices.get(&b.name).is_none_or(|c| c.kind == "ignore")).collect();
        if !unknown.is_empty() {
            let total: u64 = unknown.iter().map(|b| b.count).sum();
            line(ui, crate::tf!("{n} blocks are not recognised and stay as they are (see the Blocks tab)", n = total).to_string(), Vec::new());
        }
        let none =
            st.rows.iter().filter(|r| r.plan.role == "none" && r.objects > 0 && r.ducts.is_none_or(|n| n == 0) && !is_annotation(&r.name)).count();
        if none > 0 {
            line(
                ui,
                crate::tf!("{n} layers are not recognised and stay as they are: choose what each is on the Layers tab", n = none).to_string(),
                Vec::new(),
            );
        }
        if let Some(left) = v["blocksLeft"].as_u64().filter(|n| *n > 0) {
            line(ui, crate::tf!("{n} blocks on ventilation layers are not converted", n = left).to_string(), points(&v["blocksLeftAt"]));
        }
        let lines = v["unrecognized"].as_u64().unwrap_or(0);
        if lines > 0 {
            line(ui, crate::tf!("{n} lines are not part of a recognised run", n = lines).to_string(), points(&v["unrecognizedAt"]));
        }
        if doubts == 0 {
            ui.label(crate::tl!("Nothing doubtful: Convert makes everything."));
        }
    });
    ask
}

/// What the plan conversion did, one line per step.
pub(super) fn plan_summary(v: &Value) -> String {
    let mut text = String::new();
    for step in v["done"].as_array().into_iter().flatten() {
        let label = crate::i18n::t(step["label"].as_str().unwrap_or(""));
        let (made, skipped) = (step["made"].as_u64().unwrap_or(0), step["skipped"].as_u64().unwrap_or(0));
        text.push_str(&crate::tf!("{label}: {made} made, {skipped} left as they were", label = label, made = made, skipped = skipped));
        if let Some(e) = step["error"].as_str() {
            text.push_str(&format!(" ({e})"));
        }
        text.push('\n');
        for note in step["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            text.push_str("  · ");
            text.push_str(crate::i18n::t(note));
            text.push('\n');
        }
    }
    text
}
