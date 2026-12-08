//! The Convert to Ducts window (DUCTCONVERT typed with no parameters, or the HVAC tab): the layers
//! as in the layer manager, ticked ones selected on the drawing, then converted. Everything goes
//! through DUCTCONVERT, SELECT and LAYER.SET.

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_color::Color;
use cadcraft_doc::EntityKind;
use egui::{RichText, Sense, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The most disagreeing labels listed.
const MAX_WARNINGS: usize = 50;

/// One layer that holds objects in model space.
#[derive(Clone, Debug)]
struct Row {
    name: String,
    color: Color,
    on: bool,
    frozen: bool,
    objects: usize,
    /// The ducts DUCTCONVERT finds on it; `None`: too many lines to read.
    ducts: Option<u64>,
}

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct ConvertDlgState {
    rows: Vec<Row>,
    /// The ticked layers.
    pub ticked: BTreeSet<String>,
    /// The air direction chosen for a layer; absent: `auto`.
    airs: BTreeMap<String, String>,
    /// `auto`, `mm`, `cm` or `m`.
    pub unit: String,
    search: String,
    only_ducts: bool,
    by_ducts: bool,
    /// What DUCTCONVERT would make of the ticked layers.
    pub preview: Option<Value>,
    pub message: Option<String>,
    pub error: bool,
}

impl ConvertDlgState {
    fn shown(&self, r: &Row) -> bool {
        (!self.only_ducts || r.ducts != Some(0)) && r.name.to_lowercase().contains(&self.search.to_lowercase())
    }

    fn params(&self, preview: bool) -> Value {
        let layers: Vec<Value> = self.ticked.iter().map(|n| json!({ "name": n, "air": self.airs.get(n).map_or("auto", String::as_str) })).collect();
        json!({ "layers": layers, "unit": self.unit, "preview": preview })
    }

    fn fail(&mut self, e: String) {
        (self.message, self.error) = (Some(e), true);
    }
}

/// Read the layers again, with the ducts each holds.
fn read_layers(app: &mut CadApp) {
    let Ok(d) = app.session.doc() else { return };
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lines: BTreeSet<&str> = BTreeSet::new();
    for e in d.model.iter() {
        *count.entry(e.common.layer.as_str()).or_default() += 1;
        if matches!(e.kind, EntityKind::Line(_) | EntityKind::LwPolyline(_)) {
            lines.insert(e.common.layer.as_str());
        }
    }
    let mut rows: Vec<Row> = count
        .iter()
        .filter_map(|(name, n)| {
            let l = d.layer(name)?;
            Some(Row { name: (*name).to_string(), color: l.color, on: l.on, frozen: l.frozen, objects: *n, ducts: Some(0) })
        })
        .collect();
    let with_lines: Vec<String> = lines.iter().map(|n| (*n).to_string()).collect();
    let Some(unit) = app.convert_dlg.as_ref().map(|s| s.unit.clone()) else { return };
    let mut error = None;
    if !with_lines.is_empty() {
        match app.run("ductconvert", json!({ "layers": with_lines, "unit": unit, "preview": true })) {
            Ok(v) => {
                for found in v["layers"].as_array().into_iter().flatten() {
                    if let Some(r) = rows.iter_mut().find(|r| found["name"].as_str() == Some(r.name.as_str())) {
                        r.ducts = found["ducts"].as_u64();
                    }
                }
            }
            Err(e) => error = Some(e),
        }
    }
    if let Some(st) = app.convert_dlg.as_mut() {
        st.ticked.retain(|n| rows.iter().any(|r| &r.name == n));
        st.rows = rows;
        if let Some(e) = error {
            st.fail(e);
        }
    }
}

/// Open the window, ticking the layers of the selected objects.
pub fn open(app: &mut CadApp) {
    let mut st = app.convert_dlg.take().unwrap_or_else(|| ConvertDlgState { unit: "auto".into(), ..Default::default() });
    st.message = None;
    let selected: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Ok(d) = app.session.doc()
        && !selected.is_empty()
    {
        st.ticked = d.model.iter().filter(|e| selected.contains(&e.handle)).map(|e| e.common.layer.clone()).collect();
    }
    app.convert_dlg = Some(st);
    read_layers(app);
    ticked_changed(app);
    app.ui.dialog = Some("ductconvert".into());
}

/// Select the objects of the ticked layers on the drawing.
fn highlight(app: &mut CadApp) {
    let Some(st) = app.convert_dlg.as_ref() else { return };
    let Ok(d) = app.session.doc() else { return };
    let handles: Vec<String> = d.model.iter().filter(|e| st.ticked.contains(&e.common.layer)).map(|e| e.handle.hex()).collect();
    let p = if handles.is_empty() { json!({ "clear": true }) } else { json!({ "handles": handles }) };
    if let Err(e) = app.run("select", p)
        && let Some(st) = app.convert_dlg.as_mut()
    {
        st.fail(e);
    }
}

/// Count again what the ticked layers would give.
pub fn refresh(app: &mut CadApp) {
    let Some(p) = app.convert_dlg.as_ref().map(|st| (!st.ticked.is_empty()).then(|| st.params(true))) else { return };
    let counted = p.map(|p| app.run("ductconvert", p));
    if let Some(st) = app.convert_dlg.as_mut() {
        st.preview = None;
        match counted {
            Some(Ok(v)) => st.preview = Some(v),
            Some(Err(e)) => st.fail(e),
            None => {}
        }
    }
}

fn ticked_changed(app: &mut CadApp) {
    if let Some(st) = app.convert_dlg.as_mut() {
        st.message = None;
    }
    refresh(app);
    highlight(app);
}

pub fn convert(app: &mut CadApp) {
    let Some(p) = app.convert_dlg.as_ref().map(|st| st.params(false)) else { return };
    let done = app.run("ductconvert", p);
    if let Some(st) = app.convert_dlg.as_mut() {
        match done {
            Ok(v) => {
                let n = v["handles"].as_array().map_or(0, Vec::len);
                (st.message, st.error) = (Some(crate::tf!("{n} ducts created. The original lines are kept; Undo removes the ducts.", n = n)), false);
                // A second click would draw them again.
                st.preview = None;
            }
            Err(e) => st.fail(e),
        }
    }
    // The new ducts are objects of their layers.
    let kept = app.convert_dlg.as_ref().map(|s| (s.message.clone(), s.error));
    read_layers(app);
    if let (Some(st), Some(kept)) = (app.convert_dlg.as_mut(), kept) {
        (st.message, st.error) = kept;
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

/// The table of layers. Returns whether the ticks or an air direction changed, and a layer to show or hide.
fn table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> (bool, Option<Value>) {
    let (mut changed, mut layer_set) = (false, None);
    let rows: Vec<Row> = {
        let mut rows: Vec<Row> = st.rows.iter().filter(|r| st.shown(r)).cloned().collect();
        if st.by_ducts {
            rows.sort_by_key(|r| std::cmp::Reverse(r.ducts));
        }
        rows
    };
    egui::ScrollArea::both().id_salt("convert_layers").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("convert_layers_grid").striped(true).num_columns(6).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
            if ui.button(crate::tl!("Layer")).clicked() {
                st.by_ducts = false;
            }
            ui.strong(crate::tl!("Color"));
            ui.strong(crate::tl!("Visibility"));
            ui.strong(crate::tl!("Objects"));
            if ui.button(crate::tl!("Ducts")).clicked() {
                st.by_ducts = true;
            }
            ui.strong(crate::tl!("Air"));
            ui.end_row();
            for r in &rows {
                let mut on = st.ticked.contains(&r.name);
                if ui.checkbox(&mut on, r.name.as_str()).changed() {
                    changed = true;
                    if on {
                        st.ticked.insert(r.name.clone());
                    } else {
                        st.ticked.remove(&r.name);
                    }
                }
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    crate::layers::swatch(ui.painter(), rect, r.color);
                    ui.label(crate::i18n::t(&r.color.name()).to_string());
                });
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
                ui.label(r.objects.to_string());
                ui.label(r.ducts.map_or_else(|| "?".to_string(), |n| n.to_string()));
                if on {
                    let air = st.airs.get(&r.name).cloned().unwrap_or_else(|| "auto".into());
                    egui::ComboBox::from_id_salt(("convert_air", &r.name)).selected_text(air_name(&air)).show_ui(ui, |ui| {
                        for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                            if ui.selectable_label(air == a, air_name(a)).clicked() {
                                st.airs.insert(r.name.clone(), a.to_string());
                                changed = true;
                            }
                        }
                    });
                } else {
                    ui.label("—");
                }
                ui.end_row();
            }
        });
    });
    (changed, layer_set)
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.convert_dlg.is_none() {
        open(app);
    }
    let warn = Tokens::get().warn;
    let (mut ticks, mut unit_changed, mut convert_clicked, mut zoom) = (false, false, false, false);
    let mut layer_set = None;
    let mut show: Option<(f64, f64)> = None;
    let Some(st) = app.convert_dlg.as_mut() else { return };
    egui::Window::new(crate::tl!("Convert to Ducts")).open(open_flag).collapsible(true).default_size(vec2(900.0, 560.0)).show(ctx, |ui| {
        ui.label(RichText::new(crate::tl!("Round ducts drawn as two parallel lines. The original lines are kept.")).small());
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(crate::tl!("Search"));
            ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(180.0)).labelled_by(label.id);
            ui.checkbox(&mut st.only_ducts, crate::tl!("Only layers with ducts"));
            if ui.button(crate::tl!("Tick all shown")).clicked() {
                let names: Vec<String> = st.rows.iter().filter(|r| st.shown(r)).map(|r| r.name.clone()).collect();
                st.ticked.extend(names);
                ticks = true;
            }
            if ui.button(crate::tl!("Untick all")).clicked() {
                st.ticked.clear();
                ticks = true;
            }
            let label = ui.label(crate::tl!("Drawn in"));
            egui::ComboBox::from_id_salt("convert_unit")
                .selected_text(if st.unit == "auto" { crate::i18n::t("Auto") } else { st.unit.as_str() })
                .show_ui(ui, |ui| {
                    for u in ["auto", "mm", "cm", "m"] {
                        let shown = if u == "auto" { crate::i18n::t("Auto") } else { u };
                        unit_changed |= ui.selectable_value(&mut st.unit, u.to_string(), shown).changed();
                    }
                })
                .response
                .labelled_by(label.id);
        });
        ui.separator();
        let height = (ui.available_height() - 210.0).max(120.0);
        let (changed, set) = table(ui, st, height);
        ticks |= changed;
        layer_set = set;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(crate::tf!("Layers ticked: {n}", n = st.ticked.len()));
            if ui.add_enabled(!st.ticked.is_empty(), egui::Button::new(crate::tl!("Zoom to selection"))).clicked() {
                zoom = true;
            }
            let ready = st.preview.as_ref().is_some_and(|v| v["runs"].as_array().is_some_and(|r| !r.is_empty()));
            if ui.add_enabled(ready, egui::Button::new(crate::tl!("Convert"))).clicked() {
                convert_clicked = true;
            }
        });
        if let Some(m) = &st.message {
            ui.label(if st.error { RichText::new(m).color(warn) } else { RichText::new(m) });
        }
        let Some(v) = &st.preview else { return };
        egui::ScrollArea::vertical().id_salt("convert_result").auto_shrink([false, false]).show(ui, |ui| {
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
            for w in v["warnings"].as_array().into_iter().flatten().take(MAX_WARNINGS) {
                ui.horizontal(|ui| {
                    let text = crate::tf!("Label Ø{label} beside a duct measured Ø{measured}", label = w["text"], measured = w["measured"]);
                    ui.label(RichText::new(text).color(warn));
                    if ui.small_button(crate::tl!("Show")).clicked() {
                        show = w["at"][0].as_f64().zip(w["at"][1].as_f64());
                    }
                });
            }
        });
    });
    // Closing leaves nothing selected by the window.
    if !*open_flag {
        if let Some(st) = app.convert_dlg.as_mut() {
            st.ticked.clear();
        }
        highlight(app);
        return;
    }
    let mut failed = None;
    if let Some(p) = layer_set {
        failed = app.run("layer.set", p).err();
        read_layers(app);
        highlight(app);
    }
    if unit_changed {
        read_layers(app);
    }
    if ticks || unit_changed {
        ticked_changed(app);
    }
    if convert_clicked {
        convert(app);
    }
    if zoom {
        highlight(app);
        failed = app.run("zoom", json!({ "mode": "object" })).err();
    }
    if let Some((x, y)) = show {
        // Four metres around the label.
        let r = 2000.0 / app.session.doc().map_or(1.0, |d| cadcraft_doc::HvacUnits::of(d).mm_per_unit);
        failed = app.run("zoom", json!({ "mode": "window", "p1": [x - r, y - r], "p2": [x + r, y + r] })).err();
    }
    if let (Some(e), Some(st)) = (failed, app.convert_dlg.as_mut()) {
        st.fail(e);
    }
}
