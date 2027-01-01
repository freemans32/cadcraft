//! The library of the user's models: the window that asks where to keep the first model brought in from a file, and the two settings of Options.

use egui::RichText;
use serde_json::{Map, Value, json};

use crate::{CadApp, Pick};

pub const DIALOG: &str = "modelfolder";
/// Set by the Options row: a folder is to be chosen with the system's window.
const ASKED: &str = "cc_options_model_library_pick";

/// A model came in while no folder was chosen: ask for one, once nothing else is going on.
pub fn resume(app: &mut CadApp) {
    if app.session.models.waiting.is_none() {
        return;
    }
    if app.services.no_file_system {
        app.session.models.waiting = None;
    } else if app.ui.dialog.is_none() && !app.session.prompting() {
        app.ui.dialog = Some(DIALOG.into());
    }
}

/// The folder proposed: « My models » in the user's documents.
pub fn proposed() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from).filter(|h| h.is_absolute())?;
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home }.join(crate::tl!("My models")))
}

/// Keeps the models in `folder` from now on, and the one waiting; the Blocks palette lists it.
pub fn keep_in(app: &mut CadApp, folder: &str) -> Result<Value, String> {
    let mut p = json!({ "folder": folder });
    if let Some(file) = app.session.models.waiting.take() {
        p["file"] = json!(file);
    }
    let r = app.run("modellibrary", p).inspect_err(|e| app.set_status(e.clone()))?;
    app.run("blocklibraries", json!({ "op": "add", "path": folder }))?;
    app.libraries_changed = true;
    Ok(r)
}

/// Asks for a folder with the system's window.
pub fn choose(app: &mut CadApp) {
    let _ = app.pick_then_open(Pick::Folder, |app, folder| keep_in(app, &folder));
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let proposed = proposed().map(|p| p.to_string_lossy().into_owned());
    let (mut make, mut pick, mut later) = (false, false, false);
    egui::Window::new(crate::tl!("Keep your models"))
        .id(egui::Id::unique("cc_model_folder"))
        .open(open)
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(crate::tl!(
                "The models you import can be copied in a folder, to place them again from the Blocks palette. Where do you want to keep them?"
            ));
            if let Some(p) = &proposed {
                ui.add_space(6.0);
                make = ui.button(crate::tl!("Create the folder \"My models\"")).clicked();
                ui.label(RichText::new(p).small().color(crate::theme::Tokens::get().text_dim));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pick = app.services.pick_folder.is_some() && ui.button(crate::tl!("Choose a folder...")).clicked();
                later = ui.button(crate::tl!("Not now")).clicked();
            });
            ui.add_space(4.0);
            ui.label(RichText::new(crate::tl!("This can be changed in Options, Open and Save.")).small().color(crate::theme::Tokens::get().text_dim));
        });
    if later || crate::framework::escape_pressed(ctx) {
        *open = false;
    }
    if make && let Some(p) = proposed {
        *open = keep_in(app, &p).is_err();
    } else if pick {
        // The model stays waiting for the answer.
        app.ui.dialog = None;
        let waiting = app.session.models.waiting.take();
        let _ = app.pick_then_open(Pick::Folder, move |app, folder| {
            app.session.models.waiting = waiting;
            keep_in(app, &folder)
        });
    }
    if !*open {
        app.session.models.waiting = None;
    }
}

/// The rows of Options.
pub fn options_rows(app: &CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    let caption = ui.label(crate::tl!("Library of your models"));
    ui.horizontal(|ui| {
        let id = egui::Id::unique("cc_options_model_library");
        let current = app.session.models.folder.clone().unwrap_or_default();
        let mut path = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.clone());
        let r = ui.add(egui::TextEdit::singleline(&mut path).desired_width(240.0)).labelled_by(caption.id);
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(id, path.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
            if path.trim() != current {
                changes.insert("modelLibrary".into(), json!(path.trim()));
            }
        }
        if app.services.pick_folder.is_some() && ui.button(crate::tl!("Choose...")).clicked() {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(ASKED), true));
        }
    });
    ui.end_row();
    ui.label("");
    let mut copy = app.session.models.copy;
    if ui.checkbox(&mut copy, crate::tl!("Copy the imported models there")).changed() {
        changes.insert("copyModels".into(), json!(copy));
    }
    ui.end_row();
}

/// Once the Options are drawn: the folder asked for there.
pub fn after_options(app: &mut CadApp, ctx: &egui::Context) {
    if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(ASKED))).is_some() {
        choose(app);
    }
}

#[cfg(test)]
mod tests {
    use crate::{CadApp, Services};

    /// A model that waits for a folder opens the window once the command is over; on the web nothing is asked.
    #[test]
    fn a_waiting_model_asks_for_a_folder_except_on_the_web() {
        for web in [false, true] {
            let mut app = CadApp::new(cadcraft_engine::Session::new(), Services { no_file_system: web, ..Services::default() });
            app.session.models.waiting = Some("/nowhere/tub.ifc".into());
            app.session.start("line").unwrap();
            super::resume(&mut app);
            assert_eq!(app.ui.dialog, None);
            app.session.cancel();
            super::resume(&mut app);
            assert_eq!(app.ui.dialog.is_some(), !web);
        }
    }

    /// The folder and the choice to copy come back with the profile.
    #[test]
    fn the_library_is_kept_in_the_profile() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
        app.run("options", serde_json::json!({ "modelLibrary": "/home/x/Models", "copyModels": false })).unwrap();
        let mut again = CadApp::new(cadcraft_engine::Session::new(), Services::default());
        again.load_profile(&app.profile_json());
        assert_eq!(again.session.models, app.session.models);
        assert_eq!((again.session.models.folder.as_deref(), again.session.models.copy), (Some("/home/x/Models"), false));
    }
}
