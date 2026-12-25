//! The Package Drawing window (ETRANSMIT typed or the File menu): what goes in the zip with the drawing and what is missing, before it is written.

use egui::RichText;
use serde_json::{Value, json};

use crate::{CadApp, Pick};

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct PackageState {
    fonts: bool,
    /// What ETRANSMIT says it would pack.
    list: Value,
    message: Option<(String, bool)>,
}

pub fn open(app: &mut CadApp) {
    let mut st = PackageState { fonts: app.package.as_ref().is_some_and(|p| p.fonts), ..PackageState::default() };
    read(app, &mut st);
    app.package = Some(st);
    app.ui.dialog = Some("package".into());
}

fn read(app: &mut CadApp, st: &mut PackageState) {
    st.message = None;
    match app.run("etransmit", json!({ "fonts": st.fonts })) {
        Ok(v) => st.list = v,
        Err(e) => (st.list, st.message) = (Value::Null, Some((e, true))),
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "drawing" => crate::tl!("Drawing"),
        "reference" => crate::tl!("Referenced drawing"),
        "image" => crate::tl!("Picture"),
        "pdf" => crate::tl!("PDF underlay"),
        "plotStyle" => crate::tl!("Plot style table"),
        _ => crate::tl!("Font"),
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.package.is_none() {
        open(app);
    }
    let Some(mut st) = app.package.take() else { return };
    let start = app.canvas.rect.map_or(egui::pos2(240.0, 110.0), |r| r.min + egui::vec2(20.0, 20.0));
    let (mut again, mut save) = (false, false);
    egui::Window::new(crate::tl!("Package Drawing"))
        .id(egui::Id::unique("package_window"))
        .open(open_flag)
        .collapsible(false)
        .default_pos(start)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.label(crate::tl!("One .zip with the drawing and the files it needs. The drawing is not changed."));
            egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| contents(ui, &st.list));
            again = ui
                .checkbox(&mut st.fonts, crate::tl!("Put the font files in too"))
                .on_hover_text(crate::tl!("Many fonts may not be given to others: check their licence."))
                .changed();
            save = ui.add_enabled(st.list["files"].is_array(), egui::Button::new(crate::tl!("Write the .zip..."))).clicked();
            if let Some((text, failed)) = &st.message {
                let color = if *failed { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                ui.label(RichText::new(text).color(color));
            }
        });
    if again {
        read(app, &mut st);
    }
    let fonts = st.fonts;
    // Back in its place first: a file picker can answer within the call, and says its answer in the window.
    app.package = Some(st);
    if save {
        write(app, fonts);
    }
}

fn write(app: &mut CadApp, fonts: bool) {
    let title = app.session.state().map(|s| s.title.clone()).unwrap_or_default();
    let stem = std::path::Path::new(&title).file_stem().map_or_else(|| "plan".to_string(), |n| n.to_string_lossy().into_owned());
    let told = |app: &mut CadApp, message: (String, bool)| {
        if let Some(st) = app.package.as_mut() {
            st.message = Some(message);
        }
    };
    let written = app.pick_then(Pick::Save(format!("{stem}.zip")), move |app, path| {
        let r = app.run("etransmit", json!({ "path": path, "fonts": fonts, "lang": crate::quantitiesdlg::lang() }));
        let message = match &r {
            Ok(v) => (crate::tf!("Written: {path}", path = v["path"].as_str().unwrap_or_default()), false),
            Err(e) => (e.clone(), true),
        };
        told(app, message);
        r
    });
    if written.is_none() {
        told(app, (crate::tl!("No file picker here: use ETRANSMIT with a path.").to_string(), true));
    }
}

fn contents(ui: &mut egui::Ui, list: &Value) {
    egui::Grid::new("package_files").num_columns(3).striped(true).show(ui, |ui| {
        for f in list["files"].as_array().into_iter().flatten() {
            ui.label(f["name"].as_str().unwrap_or_default());
            ui.label(kind_label(f["kind"].as_str().unwrap_or_default()));
            ui.label(crate::tf!("{n} KB", n = f["bytes"].as_u64().unwrap_or(0).div_ceil(1024)));
            ui.end_row();
        }
    });
    let missing: Vec<&Value> = list["missing"].as_array().into_iter().flatten().collect();
    if !missing.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(crate::tf!("Missing: {n}", n = missing.len())).strong().color(ui.visuals().warn_fg_color));
        for m in missing {
            ui.label(format!("{} : {}", m["name"].as_str().unwrap_or_default(), crate::i18n::echo(m["why"].as_str().unwrap_or_default())));
        }
    }
    let fonts: Vec<&str> = list["fonts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !fonts.is_empty() {
        ui.add_space(6.0);
        ui.label(crate::tf!("Fonts the receiver needs: {list}", list = fonts.join(", ")));
    }
}
