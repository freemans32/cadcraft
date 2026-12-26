//! perso-3d (FORK-3D.md): Insert ▸ Building Storey, the window that puts a building together from one
//! drawing per storey: the storeys already there, and the next one (its file, its level's name and
//! heights). It acts through STOREYATTACH, STOREYSPLIT for a drawing that holds every storey, and BUILDINGASSEMBLE for a folder with a drawing each.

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
    /// What BUILDINGTAKEOFF answered when it was last asked.
    quantities: Option<Value>,
    /// The storeys STOREYFIND saw in the drawing, side by side.
    found: Option<Vec<Row>>,
    /// Where their drawings go, and the height of a storey typed for all.
    folder: String,
    /// The folder with a drawing per storey, what BUILDINGASSEMBLE saw in it, and the search under way (shared: the form is cloned).
    from: Option<String>,
    files: Vec<FileRow>,
    waits: Option<Waits>,
}

type Waits = std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<Result<Value, String>>>>;

/// A drawing of the folder, as it will be attached.
#[derive(Clone)]
struct FileRow {
    path: String,
    name: String,
    height: String,
    on: bool,
    aligned: bool,
    at: Value,
    error: Option<String>,
}

/// A storey of a drawing that holds them all, as it will be split off.
#[derive(Clone)]
struct Row {
    layout: String,
    name: String,
    height: String,
    on: bool,
    aligned: bool,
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

/// Look for the storeys the drawing holds side by side.
fn look(app: &mut CadApp, f: &mut Form) {
    f.message.clear();
    match app.run("storeyfind", json!({})) {
        Ok(r) => {
            let row = |x: &Value| Row {
                layout: x["layout"].as_str().unwrap_or_default().into(),
                name: x["name"].as_str().unwrap_or_default().into(),
                height: "2800".into(),
                on: x["use"] == json!(true),
                aligned: x["aligned"] == json!(true),
            };
            let rows: Vec<Row> = r["storeys"].as_array().into_iter().flatten().filter(|x| x["objects"].as_u64() > Some(0)).map(row).collect();
            if rows.is_empty() {
                f.message = crate::tl!("No storey found: each storey needs a layout that shows it.").into();
            }
            // Beside the plan, in a folder of its own.
            let path = app.session.docs.get(app.session.active).and_then(|d| d.path.clone()).unwrap_or_default();
            f.folder = if path.is_empty() { String::new() } else { std::path::Path::new(&path).with_extension("").to_string_lossy().into_owned() + " - " + crate::tl!("storeys") };
            f.found = (!rows.is_empty()).then_some(rows);
        }
        Err(e) => f.message = e,
    }
}

/// Split the drawing into the storeys kept, and open the building.
fn split(app: &mut CadApp, f: &Form) -> Result<Value, String> {
    let mut storeys = Vec::new();
    for r in f.found.iter().flatten().filter(|r| r.on) {
        storeys.push(json!({ "layout": r.layout, "name": r.name, "height": millimetres(&r.height)? }));
    }
    app.run("storeysplit", json!({ "folder": f.folder.trim(), "storeys": storeys }))
}

/// The storeys found: which to keep, their names and heights. Whether to split now.
fn found_rows(ui: &mut egui::Ui, rows: &mut [Row], folder: &mut String) -> bool {
    egui::Grid::new("storeys3d.found").num_columns(4).striped(true).show(ui, |ui| {
        for label in ["Layout", "Level", "Height (mm)", ""] {
            ui.strong(if label.is_empty() { "" } else { crate::i18n::t(label) });
        }
        ui.end_row();
        for r in rows.iter_mut().rev() {
            ui.checkbox(&mut r.on, &r.layout);
            ui.add_enabled(r.on, egui::TextEdit::singleline(&mut r.name).desired_width(110.0));
            ui.add_enabled(r.on, egui::TextEdit::singleline(&mut r.height).desired_width(60.0));
            if !r.aligned && r.on {
                ui.label(crate::tl!("Check its position")).on_hover_text(crate::tl!("Too few lines in common with the other storeys: it is placed as its layout shows it."));
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(crate::tl!("Folder"));
        ui.add(egui::TextEdit::singleline(folder).desired_width(300.0)).labelled_by(l.id);
    });
    ui.weak(crate::tl!("One DWG per storey is written there, with its walls and openings converted. This drawing is not changed. A large plan takes about a minute."));
    let ready = rows.iter().any(|r| r.on) && !folder.trim().is_empty();
    ui.add_enabled(ready, egui::Button::new(crate::tl!("Create the building"))).clicked()
}

/// Look for the storeys of the folder, apart from the window: its drawings are all read.
fn look_in_folder(f: &mut Form, ctx: &egui::Context) {
    f.message.clear();
    f.files.clear();
    let (params, ctx) = (json!({ "folder": f.from.as_deref().unwrap_or_default().trim(), "preview": true }), ctx.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let work = move || {
        // Nobody waits any more when the window was closed.
        let _ = tx.send(cadcraft_engine::Session::new().execute("buildingassemble", &params).map_err(|e| e.to_string()));
        ctx.request_repaint();
    };
    match std::thread::Builder::new().name("buildingassemble".into()).spawn(work) {
        Ok(_) => f.waits = Some(std::sync::Arc::new(std::sync::Mutex::new(rx))),
        Err(e) => f.message = e.to_string(),
    }
}

/// Take what the search found, once it is done.
fn folder_read(f: &mut Form) {
    use std::sync::mpsc::TryRecvError;
    let got = match f.waits.as_ref().and_then(|w| w.lock().ok().map(|rx| rx.try_recv())) {
        None | Some(Err(TryRecvError::Empty)) => return,
        Some(Err(TryRecvError::Disconnected)) => Err(crate::tl!("The search stopped").to_string()),
        Some(Ok(r)) => r,
    };
    f.waits = None;
    let row = |x: &Value| FileRow {
        path: x["path"].as_str().unwrap_or_default().into(),
        name: x["name"].as_str().unwrap_or_default().into(),
        height: x["height"].as_f64().map(|h| format!("{h:.0}")).unwrap_or_default(),
        on: x["use"] == json!(true),
        aligned: x["aligned"] == json!(true),
        at: x["at"].clone(),
        error: x["error"].as_str().map(str::to_string),
    };
    match got {
        Ok(r) => f.files = r["storeys"].as_array().into_iter().flatten().map(row).collect(),
        Err(e) => f.message = e,
    }
}

/// The folder with a drawing per storey: which to take, their names and heights. (Look for them, assemble them.)
fn folder_ui(ui: &mut egui::Ui, f: &mut Form, beside: Option<&str>) -> (bool, bool) {
    let mut look = false;
    let from = f.from.get_or_insert_with(|| {
        let folder = beside.and_then(|p| std::path::Path::new(p).parent());
        folder.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    });
    ui.label(crate::tl!("Or a folder with a drawing per storey:"));
    ui.horizontal(|ui| {
        let l = ui.label(crate::tl!("Folder"));
        ui.add(egui::TextEdit::singleline(from).desired_width(240.0)).labelled_by(l.id);
        look = ui.add_enabled(f.waits.is_none() && !from.trim().is_empty(), egui::Button::new(crate::tl!("Find the storeys"))).clicked();
        if f.waits.is_some() {
            ui.spinner();
        }
    });
    if f.files.is_empty() {
        return (look, false);
    }
    egui::Grid::new("storeys3d.files").num_columns(4).striped(true).show(ui, |ui| {
        for label in ["Drawing file", "Level", "Height (mm)", ""] {
            ui.strong(if label.is_empty() { "" } else { crate::i18n::t(label) });
        }
        ui.end_row();
        for r in f.files.iter_mut().rev() {
            let file = std::path::Path::new(&r.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ui.add_enabled(r.error.is_none(), egui::Checkbox::new(&mut r.on, file));
            ui.add_enabled(r.on, egui::TextEdit::singleline(&mut r.name).desired_width(110.0).min_size(egui::vec2(110.0, 0.0)));
            ui.add_enabled(r.on, egui::TextEdit::singleline(&mut r.height).desired_width(60.0).min_size(egui::vec2(60.0, 0.0)));
            if let Some(e) = &r.error {
                ui.label(crate::tl!("Not read")).on_hover_text(e);
            } else if r.on && !r.aligned {
                ui.label(crate::tl!("Check its position")).on_hover_text(crate::tl!("Too few walls in common with the other storeys: it is placed where it is drawn."));
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
    ui.weak(crate::tl!("The building is a new drawing in this folder that attaches the storeys. Their drawings are not changed."));
    let make = ui.add_enabled(f.files.iter().any(|r| r.on), egui::Button::new(crate::tl!("Assemble the building"))).clicked();
    (look, make)
}

/// Attach the storeys kept in a new drawing, and open it.
fn assemble(app: &mut CadApp, f: &Form) -> Result<Value, String> {
    let mut storeys = Vec::new();
    for r in f.files.iter().filter(|r| r.on) {
        storeys.push(json!({ "path": r.path, "name": r.name, "height": millimetres(&r.height)?, "at": r.at }));
    }
    app.run("buildingassemble", json!({ "storeys": storeys }))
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

/// The quantities by storey: a row each, the total, then the façades by the way they face.
fn quantities(ui: &mut egui::Ui, q: &Value) {
    const COLUMNS: [(&str, &str); 8] = [
        ("Footprint (m²)", "footprintM2"),
        ("Rooms (m²)", "roomAreaM2"),
        ("Walls, net (m²)", "wallNetM2"),
        ("Walls (m³)", "wallVolumeM3"),
        ("Doors", "doors"),
        ("Windows", "windows"),
        ("Ducts (m)", "ductLengthM"),
        ("Pipes (m)", "pipeLengthM"),
    ];
    let number = |v: &Value| v.as_u64().map(|n| n.to_string()).or_else(|| v.as_f64().map(|x| format!("{x:.2}"))).unwrap_or_default();
    let storeys = q["storeys"].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |s: &Value| match s["level"].as_str().filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => crate::tl!("No level").to_string(),
    };
    egui::ScrollArea::horizontal().id_salt("storeys3d.scroll").show(ui, |ui| {
        egui::Grid::new("storeys3d.quantities").striped(true).show(ui, |ui| {
            ui.strong(crate::tl!("Level"));
            for (label, _) in COLUMNS {
                ui.strong(crate::i18n::t(label));
            }
            ui.end_row();
            for (who, row) in storeys.iter().rev().map(|s| (name(s), s)).chain([(crate::tl!("Total").to_string(), &q["totals"])]) {
                ui.label(who);
                for (_, key) in COLUMNS {
                    ui.label(number(&row[key]));
                }
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        egui::Grid::new("storeys3d.facades").striped(true).show(ui, |ui| {
            for label in ["Façades", "Gross (m²)", "Openings (m²)", "Net (m²)"] {
                ui.strong(crate::i18n::t(label));
            }
            ui.end_row();
            for f in q["facades"].as_array().into_iter().flatten() {
                ui.label(crate::i18n::t(f["side"].as_str().unwrap_or_default()));
                for key in ["grossM2", "openingsM2", "netM2"] {
                    ui.label(number(&f[key]));
                }
                ui.end_row();
            }
        });
    });
    for w in q["warnings"].as_array().into_iter().flatten() {
        let n = w["name"].as_str().unwrap_or_default();
        ui.label(match w["code"].as_str().unwrap_or_default() {
            "scaled" => crate::tf!("{n} is attached at another scale: its quantities are those of its file.", n = n),
            "notLoaded" => crate::tf!("{n} is not loaded: it is not counted.", n = n),
            "nested" => crate::tf!("{n} has drawings attached of its own: they are not counted.", n = n),
            _ => crate::tf!("{n}: the outer walls have a gap, so inner faces are counted in the façades.", n = n),
        });
    }
}

/// Count, and write the workbook at `path` when it is given.
fn count(app: &mut CadApp, path: Option<String>) -> Result<Value, String> {
    let lang = if crate::i18n::current_language() == "fr" { "fr" } else { "en" };
    app.run("buildingtakeoff", json!({ "path": path, "lang": lang }))
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut f: Form = ctx.data_mut(|d| d.get_temp(form_id()).unwrap_or_default());
    let (mut pick, mut go, mut counts, mut save) = (false, false, false, false);
    let (mut finds, mut splits, mut looks, mut makes) = (false, false, false, false);
    folder_read(&mut f);
    let beside = app.session.docs.get(app.session.active).and_then(|d| d.path.clone());
    let tool = crate::detach::Tool { key: "storeys3d", title: crate::tl!("Building Storeys").to_string(), size: egui::vec2(440.0, 520.0), raise: false, scroll: true };
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open, |ui| {
        let Ok(doc) = app.session.doc() else {
            ui.label(crate::tl!("No drawing open"));
            return;
        };
        ui.label(crate::tl!("Each storey is a drawing of its own, attached here at its height. The 3D view shows them all."));
        ui.add_space(6.0);
        let there = storeys(doc);
        if there.is_empty() {
            ui.weak(crate::tl!("No storey yet"));
            // A plan with every storey side by side is taken apart; not a building already put together.
            ui.add_space(4.0);
            finds |= ui.add_enabled(!cfg!(target_arch = "wasm32"), egui::Button::new(crate::tl!("Find the storeys in this drawing"))).clicked();
            if let Some(rows) = &mut f.found {
                splits |= found_rows(ui, rows, &mut f.folder);
            }
            if !cfg!(target_arch = "wasm32") {
                ui.add_space(6.0);
                let (look, make) = folder_ui(ui, &mut f, beside.as_deref());
                looks |= look;
                makes |= make;
            }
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
                pick |= ui.add_enabled(app.services.pick_open.is_some(), egui::Button::new(crate::tl!("Browse..."))).clicked();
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
        go |= ui.add_enabled(!f.path.trim().is_empty(), egui::Button::new(crate::tl!("Add the storey"))).clicked();
        if !f.message.is_empty() {
            ui.label(&f.message);
        }
        ui.separator();
        ui.horizontal(|ui| {
            counts |= ui.button(crate::tl!("Count the quantities")).clicked();
            save |= ui.add_enabled(app.services.pick_save.is_some(), egui::Button::new(crate::tl!("Save as Excel..."))).clicked();
        });
        if let Some(q) = &f.quantities {
            quantities(ui, q);
        }
    });
    app.detached = detached;
    if go {
        if app.session.doc().is_ok_and(|d| d.level(f.level.trim()).is_some()) {
            (f.floor, f.height) = Default::default();
        }
        f = match attach(app, &f) {
            Ok(r) => Form { message: crate::tf!("Storey added: {l}", l = r["level"].as_str().unwrap_or_default()), ..Form::default() },
            Err(message) => Form { message, ..f },
        };
    }
    if finds {
        look(app, &mut f);
    }
    if looks {
        look_in_folder(&mut f, ctx);
    }
    if splits || makes {
        match if makes { assemble(app, &f) } else { split(app, &f) } {
            Ok(r) => f = Form { message: crate::tf!("Building created: {path}", path = r["building"].as_str().unwrap_or_default()), ..Form::default() },
            Err(e) => f.message = e,
        }
    }
    if counts {
        match count(app, None) {
            Ok(q) => (f.quantities, f.message) = (Some(q), String::new()),
            Err(e) => f.message = e,
        }
    }
    ctx.data_mut(|d| d.insert_temp(form_id(), f));
    if save {
        let c = ctx.clone();
        let _ = app.pick_then(Pick::Save(format!("{}.xlsx", crate::tl!("Building Quantities"))), move |app, path| {
            let path = if path.to_ascii_lowercase().ends_with(".xlsx") { path } else { format!("{path}.xlsx") };
            // After the file dialog the language of the window is no longer set.
            let (q, message) = crate::i18n::with_language(app.language(), || {
                count(app, Some(path.clone())).map(|q| (q, crate::tf!("Written: {path}", path = path)))
            })?;
            c.data_mut(|d| {
                let f: &mut Form = d.get_temp_mut_or_default(form_id());
                (f.quantities, f.message) = (Some(q), message);
            });
            Ok(Value::Null)
        });
    }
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
