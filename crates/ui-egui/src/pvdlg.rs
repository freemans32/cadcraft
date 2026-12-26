//! The Photovoltaic tab of the Quantities window (PVTAKEOFF typed with no parameters): each field's peak power, area, load and estimated yearly
//! production from a yield the user types (nothing is fetched), the materials with a price for each line, and a button that writes them as a workbook.

use cadcraft_doc::PvTakeoff;
use egui::RichText;
use serde_json::json;

use crate::CadApp;
use crate::theme::Tokens;

/// The tab while open.
#[derive(Clone, Debug)]
pub struct PvDlgState {
    /// What a kWc gives in a year where the installation stands, kWh (0: no production shown).
    pub yield_kwh: f64,
    pub path: String,
    pub takeoff: Option<PvTakeoff>,
    pub message: Option<String>,
    pub error: bool,
}

impl Default for PvDlgState {
    fn default() -> Self {
        PvDlgState { yield_kwh: 0.0, path: "photovoltaique.xlsx".into(), takeoff: None, message: None, error: false }
    }
}

fn yield_of(st: &PvDlgState) -> Option<f64> {
    (st.yield_kwh > 0.0).then_some(st.yield_kwh)
}

/// Count the drawing into the tab.
pub fn refresh(app: &mut CadApp) {
    let y = yield_of(&app.pv_dlg);
    match app.session.counted(app.quantities.all_levels) {
        Ok(d) => (app.pv_dlg.takeoff, app.pv_dlg.error) = (Some(d.pv_takeoff(y)), false),
        Err(e) => (app.pv_dlg.message, app.pv_dlg.error) = (Some(e.to_string()), true),
    }
}

/// Open the Quantities window on this tab.
pub fn open(app: &mut CadApp) {
    crate::quantitiesdlg::show_tab(app, crate::quantitiesdlg::Tab::Pv);
}

/// Write the workbook through PVTAKEOFF, with the prices, and say where.
fn export(app: &mut CadApp) {
    let path = std::path::Path::new(&app.pv_dlg.path).with_extension("xlsx").display().to_string();
    let mut params = json!({ "path": path, "allLevels": app.quantities.all_levels });
    if let Some(y) = yield_of(&app.pv_dlg) {
        params["yield"] = json!(y);
    }
    if !app.takeoff_store.settings.prices.is_empty() {
        params["prices"] = json!(app.takeoff_store.settings.prices);
    }
    let r = app.run("pvtakeoff", params);
    let st = &mut app.pv_dlg;
    st.path = path.clone();
    match r {
        Ok(v) => (st.message, st.error) = (Some(crate::tf!("Written: {path}", path = v["path"].as_str().unwrap_or(&path))), false),
        Err(e) => (st.message, st.error) = (Some(e), true),
    }
}

fn num(v: f64) -> String {
    format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
}

fn grid(ui: &mut egui::Ui, id: &str, title: &str, heads: &[&str], rows: Vec<Vec<String>>) {
    if rows.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new(crate::i18n::t(title)).strong()).id_salt(("pv", id)).default_open(true).show(ui, |ui| {
        egui::Grid::new(("pv_grid", id)).striped(true).num_columns(heads.len()).show(ui, |ui| {
            for h in heads {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for r in rows {
                for c in r {
                    ui.label(c);
                }
                ui.end_row();
            }
        });
    });
}

/// The contents of the tab.
pub fn body(app: &mut CadApp, ui: &mut egui::Ui) {
    let warn = Tokens::get().warn;
    let (mut recount, mut excel) = (false, false);
    let mut shown = app.pv_dlg.takeoff.clone();
    if let Some(t) = shown.as_mut() {
        t.costing = Some(t.priced(&app.takeoff_store.settings));
    }
    let settings = &mut app.takeoff_store.settings;
    let st = &mut app.pv_dlg;
    ui.horizontal(|ui| {
        let label = ui.label(crate::tl!("Yield (kWh/kWc per year)"));
        let r = ui
            .add(egui::DragValue::new(&mut st.yield_kwh).speed(10.0).range(0.0..=cadcraft_doc::MAX_PV_YIELD))
            .labelled_by(label.id)
            .on_hover_text(crate::tl!("What one kWc gives in a year where the installation stands, from a local source you trust; 0 for none"));
        recount |= r.changed();
        if ui.button(crate::tl!("Count again")).clicked() {
            recount = true;
        }
        let label = ui.label(crate::tl!("File"));
        ui.add(egui::TextEdit::singleline(&mut st.path).desired_width(220.0)).labelled_by(label.id);
        if ui.button(crate::tl!("Export Excel")).clicked() {
            excel = true;
        }
    });
    if let Some(m) = &st.message {
        ui.label(if st.error { RichText::new(m).color(warn) } else { RichText::new(m) });
    }
    ui.separator();
    if let Some(t) = &shown {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if t.fields.is_empty() {
                ui.label(crate::tl!("No photovoltaic field in the drawing."));
                return;
            }
            ui.label(crate::tf!("Peak power: {kwc} kWc, modules: {m} m², weight: {kg} kg", kwc = num(t.kwc), m = num(t.module_m2), kg = num(t.weight_kg)));
            match t.yearly_kwh {
                Some(e) => ui.label(crate::tf!("Estimated production: {e} kWh per year", e = num(e))),
                None => ui.label(RichText::new(crate::tl!("Type the local yield to estimate the production.")).small()),
            };
            let opt = |v: Option<f64>| v.map_or("—".to_string(), num);
            grid(
                ui,
                "fields",
                "Fields",
                &["Field", "Support", "Modules", "Peak power (kWc)", "Module area (m²)", "Load (kg/m²)", "Estimated production (kWh per year)"],
                t.fields
                    .iter()
                    .map(|f| {
                        vec![
                            f.name.clone(),
                            crate::i18n::t(&f.support).to_string(),
                            f.modules.to_string(),
                            num(f.kwc),
                            num(f.module_m2),
                            num(f.kg_per_m2),
                            opt(f.yearly_kwh),
                        ]
                    })
                    .collect(),
            );
            let mut rows: Vec<Vec<String>> = t.modules.iter().map(|m| vec![if m.name.contains(&m.size) { m.name.clone() } else { format!("{} {}", m.name, m.size) }, m.count.to_string()]).collect();
            rows.push(vec![crate::tl!("Rail").to_string(), format!("{} m", num(t.rails_m))]);
            rows.extend(t.fixings.iter().map(|f| vec![crate::i18n::t(&f.name).to_string(), f.count.to_string()]));
            if t.connector_pairs > 0 {
                rows.push(vec![crate::tl!("Connector pair").to_string(), t.connector_pairs.to_string()]);
            }
            rows.extend(t.devices.iter().map(|q| vec![crate::i18n::t(&q.name).to_string(), q.count.to_string()]));
            rows.extend(t.cables.iter().map(|q| vec![format!("{} {}", crate::tl!("Solar cable"), q.size), format!("{} m", num(q.length_m))]));
            grid(ui, "materials", "Materials", &["Item", "Quantity"], rows);
            ui.label(RichText::new(crate::tl!("The fixings are estimated from the support: check them with the fixing system chosen.")).small());
            if let Some(costing) = &t.costing {
                egui::CollapsingHeader::new(RichText::new(crate::tl!("Prices and cost")).strong()).id_salt("pv_prices").default_open(false).show(ui, |ui| {
                    egui::Grid::new("pv_prices_grid").striped(true).num_columns(5).show(ui, |ui| {
                        for h in ["Group", "Label", "Quantity", "Unit price", "Total"] {
                            ui.strong(crate::i18n::t(h));
                        }
                        ui.end_row();
                        for l in &costing.lines {
                            ui.label(crate::i18n::t(&l.group));
                            ui.label(crate::i18n::t(&l.label));
                            ui.label(format!("{} {}", num(l.quantity), crate::i18n::t(&l.unit)));
                            let mut price = l.unit_price.unwrap_or(0.0);
                            if ui.add(egui::DragValue::new(&mut price).speed(0.1).range(0.0..=1.0e6).suffix(" €")).changed() {
                                if price > 0.0 {
                                    settings.prices.insert(l.key.clone(), price);
                                } else {
                                    settings.prices.remove(&l.key);
                                }
                            }
                            ui.label(l.total.map_or("—".to_string(), |x| format!("{} €", num(x))));
                            ui.end_row();
                        }
                    });
                    ui.label(RichText::new(crate::tf!("Total: {total} € ({n} lines without a price)", total = num(costing.total), n = costing.unpriced)).strong());
                });
            }
        });
    }
    if recount {
        refresh(app);
    }
    if excel {
        export(app);
    }
}
