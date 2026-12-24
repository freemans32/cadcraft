//! The other drawings of the folder, converted with the choices made for this one: the storeys of a building are as many files whose layers have
//! the same names. They are converted at the same time, apart from the drawing shown, into copies.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::RichText;
use serde_json::{Value, json};

use super::ConvertDlgState;
use crate::theme::Tokens;

/// The most drawings listed.
const MAX_LISTED: usize = 60;

/// What the conversion made of the drawings, or why it stopped.
type Answer = Result<Value, String>;

/// The section while the window is open.
#[derive(Clone, Default)]
pub(super) struct Others {
    /// The drawings of the folder, read when the section is opened, and those ticked.
    files: Option<Vec<String>>,
    ticked: BTreeSet<String>,
    /// The conversion under way (shared: the state of the window is cloned).
    waits: Option<std::sync::Arc<std::sync::Mutex<Receiver<Answer>>>>,
    answer: Option<Answer>,
    /// What the last conversion of this drawing was asked: its choices are cleared once it is made.
    pub asked: Option<(Option<Value>, Value)>,
}

impl std::fmt::Debug for Others {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Others").field("files", &self.files).field("ticked", &self.ticked).finish_non_exhaustive()
    }
}

fn suffix() -> &'static str {
    crate::tl!(" - converted")
}

/// The drawings beside `path`, itself and the copies made before left out.
fn beside(path: &str) -> Vec<String> {
    let me = Path::new(path);
    let drawing = |p: &Path| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dwg") || e.eq_ignore_ascii_case("dxf"));
    let copy = |p: &Path| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(suffix()));
    let folder = me.parent().and_then(|d| std::fs::read_dir(d).ok());
    let mut out: Vec<String> = folder
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p != me && drawing(p) && !copy(p))
        .filter_map(|p| p.to_str().map(str::to_string))
        .collect();
    out.sort();
    out.truncate(MAX_LISTED);
    out
}

fn name_of(path: &str) -> &str {
    Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path)
}

/// The section; `path`: the file of the drawing shown.
pub(super) fn section(ui: &mut egui::Ui, st: &mut ConvertDlgState, path: Option<&str>) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let title = crate::tl!("The other plans of the folder, with the same choices");
    egui::CollapsingHeader::new(title).id_salt("convert_others").show(ui, |ui| {
        let Some(path) = path else {
            ui.label(crate::tl!("This drawing has no file yet: open it from the folder of the building."));
            return;
        };
        let files = st.others.files.get_or_insert_with(|| beside(path)).clone();
        if files.is_empty() {
            ui.label(crate::tl!("There is no other plan in the folder of this one."));
            return;
        }
        ui.label(RichText::new(crate::tl!("Each plan ticked is converted into a copy beside it; the plans themselves are not changed.")).small());
        for f in &files {
            let mut on = st.others.ticked.contains(f);
            if ui.checkbox(&mut on, name_of(f)).changed() {
                if on { st.others.ticked.insert(f.clone()) } else { st.others.ticked.remove(f) };
            }
        }
        poll(ui, &mut st.others);
        let waiting = st.others.waits.is_some();
        // What is ticked now, else what the drawing was just converted with.
        let asked = if st.nothing_ticked() { st.others.asked.clone() } else { Some((st.plan_params(), st.params(false))) };
        ui.horizontal(|ui| {
            let ready = !waiting && !st.others.ticked.is_empty() && asked.is_some();
            if ui.add_enabled(ready, egui::Button::new(crate::tl!("Convert the plans ticked"))).clicked()
                && let Some((plan, ducts)) = asked
            {
                start(&mut st.others, plan, ducts, ui.ctx().clone());
            }
            if waiting {
                ui.spinner();
                ui.label(crate::tl!("Conversion under way: you can go on working."));
            }
        });
        if let Some(a) = &st.others.answer {
            report(ui, a);
        }
    });
}

fn start(o: &mut Others, plan: Option<Value>, ducts: Value, ctx: egui::Context) {
    let params = json!({ "files": o.ticked, "plan": plan, "ducts": ducts, "suffix": suffix() });
    let (tx, rx) = std::sync::mpsc::channel();
    let work = move || {
        let r = cadcraft_engine::Session::new().execute("convertfiles", &params).map_err(|e| e.to_string());
        // Nobody waits any more when the window was closed on another drawing.
        let _ = tx.send(r);
        ctx.request_repaint();
    };
    match std::thread::Builder::new().name("convertfiles".into()).spawn(work) {
        Ok(_) => (o.waits, o.answer) = (Some(std::sync::Arc::new(std::sync::Mutex::new(rx))), None),
        Err(e) => o.answer = Some(Err(e.to_string())),
    }
}

fn poll(ui: &egui::Ui, o: &mut Others) {
    let got = match o.waits.as_ref().and_then(|w| w.lock().ok().map(|rx| rx.try_recv())) {
        None => return,
        Some(Err(TryRecvError::Empty)) => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            return;
        }
        Some(Err(TryRecvError::Disconnected)) => Err(crate::tl!("The conversion stopped").to_string()),
        Some(Ok(r)) => r,
    };
    (o.waits, o.answer) = (None, Some(got));
}

fn report(ui: &mut egui::Ui, answer: &Answer) {
    let warn = Tokens::get().warn;
    let v = match answer {
        Ok(v) => v,
        Err(e) => {
            ui.label(RichText::new(e).color(warn));
            return;
        }
    };
    for f in v["files"].as_array().into_iter().flatten() {
        let name = name_of(f["path"].as_str().unwrap_or(""));
        if f["exists"] == true {
            let copy = name_of(f["saved"].as_str().unwrap_or(""));
            ui.label(RichText::new(crate::tf!("{name}: left alone, {copy} is already there", name = name, copy = copy)).color(warn));
            continue;
        }
        if let Some(e) = f["error"].as_str() {
            ui.label(RichText::new(format!("{name}: {e}")).color(warn));
            continue;
        }
        let copy = name_of(f["saved"].as_str().unwrap_or(""));
        ui.label(crate::tf!("{name}: {n} objects made, in {copy}", name = name, n = f["objects"].as_u64().unwrap_or(0), copy = copy));
        let (unknown, problems) = (f["layersUnknown"].as_u64().unwrap_or(0), f["problems"].as_array().map_or(0, Vec::len));
        let guessed = f["blocksUnknown"].as_u64().unwrap_or(0);
        if guessed > 0 {
            ui.label(RichText::new(crate::tf!("Blocks the first plan did not have, read by their names: {n}", n = guessed)).color(warn));
        }
        if unknown > 0 || problems > 0 {
            let text = crate::tf!("Layers the first plan did not have, left as they are: {n}; places to check: {p}", n = unknown, p = problems);
            ui.label(RichText::new(text).color(warn));
        }
    }
}
