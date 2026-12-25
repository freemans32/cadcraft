//! The Import Equipment Catalogue window (EQUIPMENTIMPORT typed, or the HVAC tab): the user chooses a supplier's CSV or Excel table, sees which column
//! was taken for what and corrects it, sees the models the rows give and the rows refused, then keeps the models in the drawing.

use std::collections::BTreeMap;

use cadcraft_doc::{CatalogueField, CatalogueOptions, CatalogueRead, EquipmentKind, SheetCell};
use cadcraft_engine::cmd::equipmentimport;
use egui::RichText;
use serde_json::{Map, Value, json};

use crate::CadApp;

/// Models and refused rows shown.
const SHOWN: usize = 200;

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct CatalogueState {
    file: String,
    /// The file's bytes, read again when another sheet is chosen.
    bytes: Vec<u8>,
    sheets: Vec<String>,
    sheet: Option<String>,
    rows: Vec<Vec<SheetCell>>,
    pub options: CatalogueOptions,
    pub read: CatalogueRead,
    pub message: Option<String>,
}

impl CatalogueState {
    /// The table of the file, its sheet and its columns found afresh.
    fn load(&mut self, sheet: Option<String>) {
        self.options.columns = BTreeMap::new();
        match equipmentimport::table_of_bytes(&self.bytes, sheet.as_deref()) {
            Ok((sheets, rows)) => {
                (self.sheets, self.rows, self.sheet, self.message) = (sheets, rows, sheet, None);
                self.interpret();
            }
            Err(e) => {
                (self.rows, self.read) = (Vec::new(), CatalogueRead::default());
                self.message = Some(crate::i18n::echo(&e).into_owned());
            }
        }
    }

    fn interpret(&mut self) {
        match cadcraft_doc::read_equipment_catalogue(&self.rows, &self.options) {
            Ok(r) => self.read = r,
            Err(e) => {
                self.read = CatalogueRead::default();
                self.message = Some(crate::i18n::echo(&e.to_string()).into_owned());
            }
        }
    }
}

/// Whether a file dropped on the window or opened is such a table.
pub(crate) fn is_catalogue_file(name: impl AsRef<std::path::Path>) -> bool {
    name.as_ref().extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("csv"))
}

pub fn open(app: &mut CadApp) {
    let kind = app.session.last_used.equipment.kind;
    let st = app.catalogue.get_or_insert_with(CatalogueState::default);
    if st.rows.is_empty() {
        st.options.kind = kind;
    }
    app.ui.dialog = Some("catalogue".into());
}

/// Show the table in `bytes`, the contents of the file `name`.
pub fn show(app: &mut CadApp, name: &str, bytes: Vec<u8>) {
    open(app);
    if let Some(st) = app.catalogue.as_mut() {
        st.file = std::path::Path::new(name).file_name().map_or_else(|| name.to_string(), |f| f.to_string_lossy().into_owned());
        st.bytes = bytes;
        st.load(None);
    }
}

/// Show the table in the file at `path`.
pub fn show_path(app: &mut CadApp, path: &str) -> Result<Value, String> {
    match equipmentimport::file_bytes(path) {
        Ok(bytes) => {
            show(app, path, bytes);
            Ok(Value::Null)
        }
        Err(why) => {
            open(app);
            if let Some(st) = app.catalogue.as_mut() {
                st.message = Some(why.clone());
            }
            Err(why)
        }
    }
}

/// What a click in the window asks for, done once the window is drawn.
#[derive(Default)]
struct Asked {
    pick: bool,
    sheet: Option<String>,
    again: bool,
    keep: bool,
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.catalogue.is_none() {
        open(app);
    }
    // Over the drawing, clear of the tool sets.
    let start = app.canvas.rect.map_or(egui::pos2(240.0, 110.0), |r| r.min + egui::vec2(20.0, 20.0));
    let can_pick = app.services.pick_catalogue.is_some();
    let Some(st) = app.catalogue.as_mut() else { return };
    let mut asked = Asked::default();
    egui::Window::new(crate::tl!("Import Equipment Catalogue"))
        .id(egui::Id::unique("equipment_catalogue_window"))
        .open(open_flag)
        .collapsible(false)
        .default_pos(start)
        .default_size(egui::vec2(940.0, 560.0))
        .show(ctx, |ui| {
            file_row(ui, st, can_pick, &mut asked);
            if let Some(m) = &st.message {
                ui.label(m);
            }
            if st.rows.is_empty() {
                ui.label(crate::tl!(
                    "Choose the table of your supplier, a .csv or .xlsx file: a row for each model, with its name, length, width and height at least."
                ));
                return;
            }
            ui.separator();
            let height = (ui.available_height() - 64.0).max(160.0);
            ui.horizontal_top(|ui| {
                // The line between the two takes the height there is.
                ui.set_max_height(height);
                ui.vertical(|ui| {
                    ui.set_width(340.0);
                    egui::ScrollArea::vertical()
                        .id_salt("catalogue_columns")
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| columns(ui, st, &mut asked));
                });
                ui.separator();
                egui::ScrollArea::both()
                    .id_salt("catalogue_models")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| ui.vertical(|ui| found(ui, &st.read)));
            });
            ui.separator();
            ui.horizontal(|ui| {
                let n = st.read.models.len();
                if ui.add_enabled(n > 0, egui::Button::new(crate::tl!("Import the models"))).clicked() {
                    asked.keep = true;
                }
                ui.label(crate::tf!("{n} model(s) ready, {m} row(s) refused", n = n, m = st.read.refused_count));
            });
        });
    act(app, asked);
}

fn act(app: &mut CadApp, asked: Asked) {
    if asked.pick {
        let _ = app.pick_then(crate::Pick::Catalogue, |app, path| show_path(app, &path));
    }
    let Some(st) = app.catalogue.as_mut() else { return };
    if let Some(sheet) = asked.sheet {
        st.load(Some(sheet));
    } else if asked.again {
        st.message = None;
        st.interpret();
    }
    if asked.keep {
        // The columns as they are shown, so that the command reads what the window showed.
        let columns: Map<String, Value> =
            CatalogueField::ALL.iter().map(|f| (f.key().to_string(), st.read.columns.get(f).map_or(Value::Null, |i| json!(i + 1)))).collect();
        let params = json!({ "rows": equipmentimport::rows_json(&st.rows), "kind": st.options.kind.name(), "columns": columns });
        let r = app.run("equipmentimport", params);
        if let Some(st) = app.catalogue.as_mut() {
            st.message = Some(match r {
                Ok(v) => {
                    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
                    crate::tf!(
                        "{added} model(s) added, {replaced} replaced. Place them from the HVAC tab, Equipment Tools, My models, or give them to an equipment in Properties, Model.",
                        added = n("added"),
                        replaced = n("replaced")
                    )
                }
                Err(e) => e,
            });
        }
    }
}

fn file_row(ui: &mut egui::Ui, st: &CatalogueState, can_pick: bool, asked: &mut Asked) {
    ui.horizontal(|ui| {
        if ui.add_enabled(can_pick, egui::Button::new(crate::tl!("Choose a file..."))).clicked() {
            asked.pick = true;
        }
        ui.label(&st.file);
        if st.sheets.len() > 1 {
            let label = ui.label(crate::tl!("Sheet"));
            let shown = st.sheet.clone().unwrap_or_else(|| crate::tl!("The first one").to_string());
            egui::ComboBox::from_id_salt("catalogue_sheet")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for s in &st.sheets {
                        if ui.selectable_label(st.sheet.as_ref() == Some(s), s).clicked() {
                            asked.sheet = Some(s.clone());
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        }
    });
}

/// A row for each value a model has: the column it is read from.
fn columns(ui: &mut egui::Ui, st: &mut CatalogueState, asked: &mut Asked) {
    ui.label(RichText::new(crate::tl!("Columns of the file")).strong());
    egui::Grid::new("catalogue_columns_grid").num_columns(2).show(ui, |ui| {
        let kind_label = crate::palettes::building::equipment_kind_label;
        for f in CatalogueField::ALL {
            let label = ui.label(crate::i18n::t(f.label()));
            let now = st.read.columns.get(&f).copied();
            let title = |i: usize| match st.read.headings.get(i).map(|h| h.trim()) {
                Some(h) if !h.is_empty() => h.to_string(),
                _ => crate::tf!("Column {n}", n = i + 1),
            };
            let mut chosen = None;
            egui::ComboBox::from_id_salt(("catalogue_column", f.key()))
                .selected_text(now.map_or("—".to_string(), title))
                .width(190.0)
                .truncate()
                .show_ui(ui, |ui| {
                    if ui.selectable_label(now.is_none(), "—").clicked() {
                        chosen = Some(None);
                    }
                    for i in 0..st.read.headings.len() {
                        if ui.selectable_label(now == Some(i), title(i)).clicked() {
                            chosen = Some(Some(i));
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            if let Some(c) = chosen {
                st.options.columns.insert(f, c);
                asked.again = true;
            }
            ui.end_row();
            // Without a column of types, all the rows are of one.
            if f == CatalogueField::Kind && now.is_none() {
                let label = ui.label(crate::tl!("Type of all the rows"));
                egui::ComboBox::from_id_salt("catalogue_kind")
                    .selected_text(crate::i18n::t(kind_label(st.options.kind)))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for k in EquipmentKind::ALL {
                            asked.again |= ui.selectable_value(&mut st.options.kind, k, crate::i18n::t(kind_label(k))).clicked();
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
            }
        }
    });
}

/// The rows refused, then the models found.
fn found(ui: &mut egui::Ui, r: &CatalogueRead) {
    if r.power_left_out > 0 {
        ui.label(crate::tf!("Power left out for {n} row(s): a VRV outdoor unit takes CV, the others kW.", n = r.power_left_out));
    }
    if !r.refused.is_empty() {
        ui.label(RichText::new(crate::tl!("Rows refused")).strong());
        egui::Grid::new("catalogue_refused").striped(true).num_columns(3).show(ui, |ui| {
            for x in r.refused.iter().take(SHOWN) {
                ui.label(crate::tf!("Row {n}", n = x.line));
                ui.label(crate::i18n::t(x.why));
                ui.label(crate::i18n::echo(&x.value));
                ui.end_row();
            }
        });
    }
    if r.models.is_empty() {
        return;
    }
    ui.label(RichText::new(crate::tl!("Models found")).strong());
    let opt = |v: Option<f64>| v.map_or(String::new(), |x| format!("{:.2}", x).trim_end_matches('0').trim_end_matches('.').to_string());
    egui::Grid::new("catalogue_found").striped(true).num_columns(9).show(ui, |ui| {
        for h in ["Name", "Type", "Reference", "Size (mm)", "Cooling (kW)", "Heating (kW)", "Air (m³/h)", "dB(A)", "Weight (kg)"] {
            ui.strong(crate::i18n::t(h));
        }
        ui.end_row();
        for m in r.models.iter().take(SHOWN) {
            ui.label(&m.name);
            ui.label(crate::i18n::t(crate::palettes::building::equipment_kind_label(m.kind)));
            ui.label(&m.reference);
            ui.label(format!("{:.0}×{:.0}×{:.0}", m.length_mm, m.width_mm, m.height_mm));
            for v in [m.capacity_kw, m.heating_kw, m.air_m3h, m.noise_dba, m.weight_kg] {
                ui.label(opt(v));
            }
            ui.end_row();
        }
    });
    if r.models.len() > SHOWN {
        ui.label(crate::tf!("The first {n} are shown.", n = SHOWN));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::Session;

    #[test]
    fn the_models_kept_are_those_the_window_showed_with_the_columns_corrected() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        app.open_bytes("tarif.csv", b"Gamme;Longueur;Largeur;Hauteur\nE1;600;600;250\nE2;900;600;250\nE3;;600;250\n").unwrap();
        assert_eq!(app.ui.dialog.as_deref(), Some("catalogue"));
        // No heading says the name: every row is refused until the user shows the column.
        assert!(app.catalogue.as_ref().unwrap().read.models.is_empty());
        let st = app.catalogue.as_mut().unwrap();
        st.options.columns.insert(CatalogueField::Name, Some(0));
        st.options.kind = EquipmentKind::Ducted;
        act(&mut app, Asked { again: true, ..Default::default() });
        let shown = app.catalogue.as_ref().unwrap().read.models.clone();
        assert_eq!((shown.len(), app.catalogue.as_ref().unwrap().read.refused_count), (2, 1));
        act(&mut app, Asked { keep: true, ..Default::default() });
        assert_eq!(app.session.doc().unwrap().equipment_models, shown);
    }
}
