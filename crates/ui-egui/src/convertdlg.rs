//! The Convert to Ducts dialog (DUCTCONVERT typed with no parameters, or the HVAC tab): choose the
//! layer, read what would be made, then convert. Everything goes through DUCTCONVERT.

use std::collections::BTreeMap;

use cadcraft_doc::EntityKind;
use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The most disagreeing labels listed.
const MAX_WARNINGS: usize = 50;

/// The dialog while open.
#[derive(Clone, Debug, Default)]
pub struct ConvertDlgState {
    pub layer: String,
    /// `auto`, `supply`, `extract`, `fresh` or `exhaust`.
    pub air: String,
    /// `auto`, `mm`, `cm` or `m`.
    pub unit: String,
    /// The layers that hold lines, with their number.
    layers: BTreeMap<String, usize>,
    /// What DUCTCONVERT would make of the layer.
    pub preview: Option<Value>,
    pub message: Option<String>,
    pub error: bool,
}

/// Open the dialog on the layer of the selected object, or on the only layer with lines.
pub fn open(app: &mut CadApp) {
    let mut st = app.convert_dlg.take().unwrap_or_else(|| ConvertDlgState { air: "auto".into(), unit: "auto".into(), ..Default::default() });
    st.layers.clear();
    st.message = None;
    let selected = app.session.selection();
    if let Ok(d) = app.session.doc() {
        for e in d.model.iter() {
            if matches!(e.kind, EntityKind::Line(_) | EntityKind::LwPolyline(_)) {
                *st.layers.entry(e.common.layer.clone()).or_default() += 1;
            }
            if selected.contains(&e.handle) {
                st.layer = e.common.layer.clone();
            }
        }
    }
    if !st.layers.contains_key(&st.layer) {
        // A drawing with lines on one layer only leaves no choice to make.
        st.layer = st.layers.keys().next().filter(|_| st.layers.len() == 1).cloned().unwrap_or_default();
    }
    app.convert_dlg = Some(st);
    refresh(app);
    app.ui.dialog = Some("ductconvert".into());
}

fn params(st: &ConvertDlgState, preview: bool) -> Value {
    json!({ "layer": st.layer, "air": st.air, "unit": st.unit, "preview": preview })
}

/// Count again what the chosen layer would give.
pub fn refresh(app: &mut CadApp) {
    let Some(p) = app.convert_dlg.as_ref().map(|st| (!st.layer.is_empty()).then(|| params(st, true))) else { return };
    let counted = p.map(|p| app.run("ductconvert", p));
    if let Some(st) = app.convert_dlg.as_mut() {
        st.preview = None;
        match counted {
            Some(Ok(v)) => st.preview = Some(v),
            Some(Err(e)) => (st.message, st.error) = (Some(e), true),
            None => {}
        }
    }
}

pub fn convert(app: &mut CadApp) {
    let Some(p) = app.convert_dlg.as_ref().map(|st| params(st, false)) else { return };
    let done = app.run("ductconvert", p);
    if let Some(st) = app.convert_dlg.as_mut() {
        match done {
            Ok(v) => {
                let n = v["handles"].as_array().map_or(0, Vec::len);
                (st.message, st.error) = (Some(crate::tf!("{n} ducts created. The original lines are kept; Undo removes the ducts.", n = n)), false);
                // A second click would draw them again.
                st.preview = None;
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
}

fn air_name(air: &str) -> &'static str {
    match air {
        "supply" => crate::i18n::t("Supply"),
        "extract" => crate::i18n::t("Extract"),
        "fresh" => crate::i18n::t("Fresh air"),
        "exhaust" => crate::i18n::t("Exhaust"),
        _ => crate::i18n::t("Auto"),
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.convert_dlg.is_none() {
        open(app);
    }
    let warn = Tokens::get().warn;
    let (mut changed, mut convert_clicked) = (false, false);
    let mut show: Option<(f64, f64)> = None;
    let Some(st) = app.convert_dlg.as_mut() else { return };
    egui::Window::new(crate::tl!("Convert to Ducts")).open(open_flag).collapsible(false).default_size(vec2(420.0, 380.0)).show(ctx, |ui| {
        ui.label(RichText::new(crate::tl!("Round ducts drawn as two parallel lines. The original lines are kept.")).small());
        egui::Grid::new("convert_choices").num_columns(2).show(ui, |ui| {
            let label = ui.label(crate::tl!("Layer"));
            egui::ComboBox::from_id_salt("convert_layer")
                .width(260.0)
                .selected_text(st.layer.as_str())
                .show_ui(ui, |ui| {
                    for (name, n) in &st.layers {
                        changed |= ui.selectable_value(&mut st.layer, name.clone(), format!("{name} ({n})")).changed();
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
            let label = ui.label(crate::tl!("Air"));
            egui::ComboBox::from_id_salt("convert_air")
                .selected_text(air_name(&st.air))
                .show_ui(ui, |ui| {
                    for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                        changed |= ui.selectable_value(&mut st.air, a.to_string(), air_name(a)).changed();
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
            let label = ui.label(crate::tl!("Drawn in"));
            egui::ComboBox::from_id_salt("convert_unit")
                .selected_text(if st.unit == "auto" { crate::i18n::t("Auto") } else { st.unit.as_str() })
                .show_ui(ui, |ui| {
                    for u in ["auto", "mm", "cm", "m"] {
                        let shown = if u == "auto" { crate::i18n::t("Auto") } else { u };
                        changed |= ui.selectable_value(&mut st.unit, u.to_string(), shown).changed();
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
        });
        if let Some(m) = &st.message {
            ui.label(if st.error { RichText::new(m).color(warn) } else { RichText::new(m) });
        }
        ui.separator();
        let Some(v) = &st.preview else { return };
        let runs = v["runs"].as_array().map(Vec::as_slice).unwrap_or_default();
        if runs.is_empty() {
            ui.label(RichText::new(crate::tl!("No duct found on this layer.")).color(warn));
        } else {
            egui::Grid::new("convert_runs").striped(true).num_columns(3).show(ui, |ui| {
                for h in ["Diameter", "Runs", "Length (m)"] {
                    ui.strong(crate::i18n::t(h));
                }
                ui.end_row();
                for r in runs {
                    ui.label(format!("Ø{}", r["diameter"]));
                    ui.label(r["count"].to_string());
                    ui.label(format!("{:.2}", r["length"].as_f64().unwrap_or(0.0)));
                    ui.end_row();
                }
            });
        }
        let unit = v["unit"].as_str().unwrap_or("");
        ui.label(crate::tf!(
            "Read in {unit}. Lines not recognized: {lines}. Other objects skipped: {others}.",
            unit = unit,
            lines = v["unrecognized"],
            others = v["skipped"]
        ));
        let warnings = v["warnings"].as_array().map(Vec::as_slice).unwrap_or_default();
        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
            for w in warnings.iter().take(MAX_WARNINGS) {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::tf!("Label Ø{label} beside a duct measured Ø{measured}", label = w["text"], measured = w["measured"]))
                            .color(warn),
                    );
                    if ui.small_button(crate::tl!("Show")).clicked() {
                        show = w["at"][0].as_f64().zip(w["at"][1].as_f64());
                    }
                });
            }
        });
        if ui.add_enabled(!runs.is_empty(), egui::Button::new(crate::tl!("Convert"))).clicked() {
            convert_clicked = true;
        }
    });
    if changed {
        if let Some(st) = app.convert_dlg.as_mut() {
            st.message = None;
        }
        refresh(app);
    }
    if convert_clicked {
        convert(app);
    }
    if let Some((x, y)) = show {
        // Four metres around the label.
        let r = 2000.0 / app.session.doc().map_or(1.0, |d| cadcraft_doc::HvacUnits::of(d).mm_per_unit);
        if let Err(e) = app.run("zoom", json!({ "mode": "window", "p1": [x - r, y - r], "p2": [x + r, y + r] }))
            && let Some(st) = app.convert_dlg.as_mut()
        {
            (st.message, st.error) = (Some(e), true);
        }
    }
}
