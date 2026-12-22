//! perso-3d (FORK-3D.md): Insert ▸ Building Storey, the window that puts a building together from one
//! drawing per storey: the storeys already there, and the next one (its file, its level's name and
//! heights). It acts through STOREYATTACH.

use serde_json::{Value, json};

use crate::{CadApp, Pick};

#[derive(Clone, Default)]
struct Form {
    path: String,
    level: String,
    floor: String,
    height: String,
    /// What the last storey attached, or refused, said.
    message: String,
}

fn form_id() -> egui::Id {
    egui::Id::unique("perso3d.storeys")
}

/// STOREYATTACH from the menu or typed with nothing opens the window.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "storeyattach" || !params.is_null() {
        return None;
    }
    app.ui.dialog = Some("storeys3d".into());
    Some(Ok(Value::Null))
}

/// A length typed in millimetres; empty is none.
fn millimetres(text: &str) -> Result<Option<f64>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.replace(',', ".").parse().map(Some).map_err(|_| crate::tf!("Not a number: {t}", t = t))
}

/// Attach the storey of the form.
fn attach(app: &mut CadApp, f: &Form) -> Result<Value, String> {
    let mut p = json!({ "path": f.path, "level": f.level });
    for (k, v) in [("elevation", millimetres(&f.floor)?), ("height", millimetres(&f.height)?)] {
        if let Some(v) = v {
            p[k] = json!(v);
        }
    }
    app.run("storeyattach", p)
}

/// The storeys attached: the level, its floor and height, and the drawing on it.
fn storeys(d: &cadcraft_doc::Drawing) -> Vec<(String, String)> {
    let mut v: Vec<(f64, String, String)> = d
        .model
        .iter()
        .filter_map(|e| {
            let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { return None };
            let b = d.block(&i.block).filter(|b| b.xref_path.is_some())?;
            let l = d.level(&cadcraft_doc::level_of(e)?)?;
            Some((l.elevation_mm, format!("{}: {:.0} / {:.0} mm", l.name, l.elevation_mm, l.height_mm), b.name.clone()))
        })
        .collect();
    // The top storey first, as in the building.
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().map(|(_, level, file)| (level, file)).collect()
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut f: Form = ctx.data_mut(|d| d.get_temp(form_id()).unwrap_or_default());
    let (mut pick, mut go) = (false, false);
    egui::Window::new(crate::tl!("Building Storeys")).id(form_id().with("window")).open(open).default_pos([300.0, 120.0]).default_width(420.0).resizable(true).show(ctx, |ui| {
        let Ok(doc) = app.session.doc() else {
            ui.label(crate::tl!("No drawing open"));
            return;
        };
        ui.label(crate::tl!("Each storey is a drawing of its own, attached here at its height. The 3D view shows them all."));
        ui.add_space(6.0);
        let there = storeys(doc);
        if there.is_empty() {
            ui.weak(crate::tl!("No storey yet"));
        }
        egui::Grid::new("storeys3d.list").num_columns(2).striped(true).show(ui, |ui| {
            for (level, file) in &there {
                ui.label(level);
                ui.label(file);
                ui.end_row();
            }
        });
        ui.separator();
        // On a level already there, its heights stand.
        let known = doc.level(f.level.trim()).is_some();
        egui::Grid::new("storeys3d.add").num_columns(2).show(ui, |ui| {
            let l = ui.label(crate::tl!("Drawing file"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut f.path).desired_width(240.0)).labelled_by(l.id);
                pick = ui.add_enabled(app.services.pick_open.is_some(), egui::Button::new(crate::tl!("Browse..."))).clicked();
            });
            ui.end_row();
            let l = ui.label(crate::tl!("Level"));
            ui.add(egui::TextEdit::singleline(&mut f.level).desired_width(240.0)).labelled_by(l.id);
            ui.end_row();
            for (label, text, hint) in
                [("Floor (mm)", &mut f.floor, "On top of the highest storey"), ("Height (mm)", &mut f.height, "2800")]
            {
                let l = ui.label(crate::i18n::t(label));
                ui.add_enabled(!known, egui::TextEdit::singleline(text).desired_width(240.0).hint_text(crate::i18n::t(hint))).labelled_by(l.id);
                ui.end_row();
            }
        });
        if known {
            ui.weak(crate::tl!("This level is already there: its heights are kept."));
        }
        ui.add_space(6.0);
        go = ui.add_enabled(!f.path.trim().is_empty(), egui::Button::new(crate::tl!("Add the storey"))).clicked();
        if !f.message.is_empty() {
            ui.label(&f.message);
        }
    });
    if go {
        if app.session.doc().is_ok_and(|d| d.level(f.level.trim()).is_some()) {
            (f.floor, f.height) = Default::default();
        }
        f = match attach(app, &f) {
            Ok(r) => Form { message: crate::tf!("Storey added: {l}", l = r["level"].as_str().unwrap_or_default()), ..Form::default() },
            Err(message) => Form { message, ..f },
        };
    }
    ctx.data_mut(|d| d.insert_temp(form_id(), f));
    if pick {
        let c = ctx.clone();
        // A refusal is already in the status bar.
        let _ = app.pick_then(Pick::Open, move |app, picked| {
            let path = crate::xrefs::relative_to_host(app, &picked);
            let stem = std::path::Path::new(&picked).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            c.data_mut(|d| {
                let f: &mut Form = d.get_temp_mut_or_default(form_id());
                (f.path, f.level, f.message) = (path, stem, String::new());
            });
            Ok(Value::Null)
        });
    }
}
