//! The Sheet Set window (SHEETSET typed, the File menu or the Tools tab): the sheets of the drawing with what their title blocks say, changed in place;
//! for the sheets checked, one common title block, the numbers, the scales, a revision, and one PDF of them all.

use std::collections::BTreeSet;

use cadcraft_doc::Sheet;
use egui::RichText;
use serde_json::{Value, json};

use crate::{CadApp, Pick};

/// The fields of a sheet changed in the window: the parameter of SHEETSET and the width of its box.
const FIELDS: [(&str, f32); 5] = [("number", 80.0), ("title", 230.0), ("index", 40.0), ("date", 80.0), ("scale", 80.0)];

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct SheetSetState {
    sheets: Vec<Sheet>,
    /// The boxes of each sheet, as typed.
    typed: Vec<[String; 5]>,
    /// The drawing and its revision the sheets were read from.
    read: Option<(u64, u64)>,
    /// The sheets left out of what the buttons do.
    unchecked: BTreeSet<String>,
    from: String,
    add: bool,
    prefix: String,
    start: String,
    revision: [String; 4],
    /// What the last action said, and whether it failed.
    message: Option<(String, bool)>,
}

pub fn open(app: &mut CadApp) {
    let mut st = app.sheet_set.take().unwrap_or_else(|| SheetSetState { add: true, start: "1".into(), ..SheetSetState::default() });
    (st.read, st.message) = (None, None);
    app.sheet_set = Some(st);
    app.ui.dialog = Some("sheetset".into());
}

fn said(s: &Sheet) -> [String; 5] {
    [&s.number, &s.title, &s.index, &s.date, &s.scale].map(Clone::clone)
}

fn refresh(app: &CadApp, st: &mut SheetSetState) {
    let Ok(now) = app.session.state().map(|s| (s.uid, s.revision)) else { return };
    if st.read == Some(now) {
        return;
    }
    if st.read.is_some_and(|r| r.0 != now.0) {
        st.unchecked.clear();
    }
    st.read = Some(now);
    st.sheets = app.session.doc().map(|d| d.sheets()).unwrap_or_default();
    st.typed = st.sheets.iter().map(said).collect();
    if !st.sheets.iter().any(|s| s.layout == st.from && s.title_block.is_some()) {
        st.from = st.sheets.iter().find(|s| s.title_block.is_some()).map_or_else(String::new, |s| s.layout.clone());
    }
}

/// What a click asks for, done once the window is drawn.
enum Asked {
    Run(Value),
    Plot,
    List,
    TitleBlock(cadcraft_doc::Handle),
    Show(String),
}

impl SheetSetState {
    fn checked(&self) -> Vec<String> {
        self.sheets.iter().map(|s| s.layout.clone()).filter(|n| !self.unchecked.contains(n)).collect()
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.sheet_set.is_none() {
        open(app);
    }
    let Some(mut st) = app.sheet_set.take() else { return };
    refresh(app, &mut st);
    let start = app.canvas.rect.map_or(egui::pos2(240.0, 110.0), |r| r.min + egui::vec2(20.0, 20.0));
    let mut asked = None;
    egui::Window::new(crate::tl!("Sheet Set"))
        .id(egui::Id::unique("sheet_set_window"))
        .open(open_flag)
        .collapsible(false)
        .default_pos(start)
        .default_width(960.0)
        .show(ctx, |ui| {
            egui::ScrollArea::both()
                .id_salt("sheet_set_rows")
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| rows(ui, &mut st, &mut asked));
            ui.separator();
            ui.label(RichText::new(crate::tf!("For the {n} sheet(s) checked", n = st.checked().len())).strong());
            let any = !st.checked().is_empty();
            ui.add_enabled_ui(any, |ui| actions(ui, &mut st, &mut asked));
            if let Some((text, failed)) = &st.message {
                let color = if *failed { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                ui.label(RichText::new(text).color(color));
            }
        });
    let sheets = st.checked();
    // Back in its place first: a file picker can answer within the call, and says its answer in the window.
    app.sheet_set = Some(st);
    if let Some(a) = asked
        && let Some(message) = act(app, sheets, a)
        && let Some(st) = app.sheet_set.as_mut()
    {
        st.message = Some(message);
    }
}

fn rows(ui: &mut egui::Ui, st: &mut SheetSetState, asked: &mut Option<Asked>) {
    let order: Vec<String> = st.sheets.iter().map(|s| s.layout.clone()).collect();
    egui::Grid::new("sheet_set").num_columns(10).min_col_width(18.0).show(ui, |ui| {
        for head in [
            "",
            "",
            crate::tl!("Layout"),
            crate::tl!("Sheet number"),
            crate::tl!("Title"),
            crate::tl!("Rev."),
            crate::tl!("Date"),
            crate::tl!("Scale"),
            crate::tl!("Views"),
            crate::tl!("Paper"),
        ] {
            ui.label(RichText::new(head).strong());
        }
        ui.end_row();
        for (i, (sheet, typed)) in st.sheets.iter().zip(&mut st.typed).enumerate() {
            ui.push_id(("sheet", i), |ui| {
                let mut on = !st.unchecked.contains(&sheet.layout);
                // The name is told to screen readers; the box itself has no text.
                let check = ui.checkbox(&mut on, "").on_hover_text(crate::tf!("Include the sheet {name}", name = sheet.layout));
                check.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, crate::tf!("Include the sheet {name}", name = sheet.layout))
                });
                if check.changed() {
                    if on {
                        st.unchecked.remove(&sheet.layout);
                    } else {
                        st.unchecked.insert(sheet.layout.clone());
                    }
                }
            });
            ui.push_id(("move", i), |ui| {
                ui.horizontal(|ui| {
                    for (glyph, tip, to) in
                        [("⏶", crate::tl!("Before"), i.checked_sub(1)), ("⏷", crate::tl!("After"), Some(i + 1).filter(|k| *k < order.len()))]
                    {
                        if ui.add_enabled(to.is_some(), egui::Button::new(glyph)).on_hover_text(tip).clicked()
                            && let Some(to) = to
                        {
                            let mut new = order.clone();
                            new.swap(i, to);
                            *asked = Some(Asked::Run(json!({ "order": new })));
                        }
                    }
                });
            });
            if ui.button(&sheet.layout).on_hover_text(crate::tl!("Show this sheet")).clicked() {
                *asked = Some(Asked::Show(sheet.layout.clone()));
            }
            if let Some(h) = sheet.title_block {
                let was = said(sheet);
                for (((key, width), text), was) in FIELDS.iter().zip(typed.iter_mut()).zip(&was) {
                    let edit =
                        ui.add_sized([*width, ui.spacing().interact_size.y], egui::TextEdit::singleline(text).id_salt((*key, i)).char_limit(200));
                    if edit.lost_focus() && text.trim() != was {
                        *asked = Some(Asked::Run(json!({ "sheets": [{ "layout": sheet.layout, *key: text.trim() }] })));
                    }
                }
                ui.label(&sheet.view_scale);
                ui.horizontal(|ui| {
                    ui.label(&sheet.paper);
                    if ui.button(crate::tl!("Title block")).clicked() {
                        *asked = Some(Asked::TitleBlock(h));
                    }
                });
            } else {
                ui.label("");
                ui.label(RichText::new(crate::tl!("No title block")).italics());
                (0..3).for_each(|_| {
                    ui.label("");
                });
                ui.label(&sheet.view_scale);
                ui.label(&sheet.paper);
            }
            ui.end_row();
        }
    });
}

fn field(ui: &mut egui::Ui, label: &str, text: &mut String, width: f32) {
    let l = ui.label(label);
    ui.add(egui::TextEdit::singleline(text).desired_width(width).char_limit(80)).labelled_by(l.id);
}

fn actions(ui: &mut egui::Ui, st: &mut SheetSetState, asked: &mut Option<Asked>) {
    let checked = st.checked();
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(crate::tl!("Common title block, taken from"));
        egui::ComboBox::from_id_salt("sheet_set_from")
            .selected_text(st.from.as_str())
            .show_ui(ui, |ui| {
                for s in st.sheets.iter().filter(|s| s.title_block.is_some()) {
                    ui.selectable_value(&mut st.from, s.layout.clone(), &s.layout);
                }
            })
            .response
            .labelled_by(l.id);
        ui.checkbox(&mut st.add, crate::tl!("Add one to the sheets without"));
        if ui
            .add_enabled(!st.from.is_empty(), egui::Button::new(crate::tl!("Give it to the sheets")))
            .on_hover_text(crate::tl!("The project, the address, the parties, the pictures and the common cells. The number, the title, the revisions, the date and the scale of each sheet stay."))
            .on_disabled_hover_text(crate::tl!("Fill in the title block of one sheet first."))
            .clicked()
        {
            *asked = Some(Asked::Run(json!({ "layouts": checked, "from": st.from, "add": st.add })));
        }
    });
    ui.horizontal_wrapped(|ui| {
        field(ui, crate::tl!("Numbers: prefix"), &mut st.prefix, 80.0);
        field(ui, crate::tl!("from"), &mut st.start, 40.0);
        let start = st.start.trim().parse::<u64>().ok();
        if ui.add_enabled(start.is_some(), egui::Button::new(crate::tl!("Number in this order"))).clicked() {
            *asked = Some(Asked::Run(json!({ "layouts": checked, "numbering": { "prefix": st.prefix, "start": start } })));
        }
        ui.separator();
        if ui.button(crate::tl!("Write the scale of the views")).clicked() {
            *asked = Some(Asked::Run(json!({ "layouts": checked, "viewScales": true })));
        }
    });
    ui.horizontal_wrapped(|ui| {
        let labels = [crate::tl!("Revision"), crate::tl!("Date"), crate::tl!("What changed"), crate::tl!("By")];
        for ((text, label), width) in st.revision.iter_mut().zip(labels).zip([40.0, 80.0, 220.0, 60.0]) {
            field(ui, label, text, width);
        }
        let [index, date, nature, by] = &st.revision;
        if ui.add_enabled(!index.trim().is_empty(), egui::Button::new(crate::tl!("Add the revision"))).clicked() {
            *asked = Some(Asked::Run(json!({ "layouts": checked, "revision": { "index": index, "date": date, "nature": nature, "by": by } })));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(crate::tl!("Plot to one PDF...")).clicked() {
            *asked = Some(Asked::Plot);
        }
        if ui.button(crate::tl!("Place the list of sheets...")).on_hover_text(crate::tl!("A table that follows the title blocks.")).clicked() {
            *asked = Some(Asked::List);
        }
    });
}

/// What SHEETSET answered, for the user.
fn told(v: &Value) -> String {
    let mut text = crate::tf!("{n} title block(s) changed.", n = v["changed"].as_u64().unwrap_or(0));
    for l in v["left"].as_array().into_iter().flatten() {
        let part = |key: &str| l[key].as_str().unwrap_or_default();
        text.push_str(&format!("\n{}{}", crate::tf!("{name}: ", name = part("layout")), crate::i18n::echo(part("why"))));
    }
    text
}

/// Does what was asked for `sheets`; what the window then says, and whether it failed.
fn act(app: &mut CadApp, sheets: Vec<String>, asked: Asked) -> Option<(String, bool)> {
    let result = match asked {
        Asked::Run(p) => app.run("sheetset", p).map(|v| Some(told(&v))),
        Asked::Show(name) => app.run("layout.set", json!({ "name": name })).map(|_| None),
        Asked::TitleBlock(h) => {
            crate::titleblockdlg::open(app, Some(h));
            app.ui.dialog = Some("titleblock".into());
            Ok(None)
        }
        Asked::List => {
            crate::scheduledlg::open_sheets(app);
            Ok(None)
        }
        Asked::Plot => {
            let stem = app.session.state().map(|s| s.title.clone()).unwrap_or_default();
            let stem = std::path::Path::new(&stem).file_stem().map_or_else(|| "plan".to_string(), |n| n.to_string_lossy().into_owned());
            let plotted = app.pick_then(Pick::Save(format!("{stem}.pdf")), move |app, path| {
                let r = app.run("plot", json!({ "path": path, "layouts": sheets }));
                if let Some(st) = app.sheet_set.as_mut() {
                    st.message = Some(match &r {
                        Ok(v) => (crate::tf!("{n} page(s) in {path}", n = v["pages"].as_u64().unwrap_or(0), path = path), false),
                        Err(e) => (e.clone(), true),
                    });
                }
                r
            });
            plotted.unwrap_or_else(|| Err(crate::tl!("No file picker here: use PLOT with a path.").to_string())).map(|_| None)
        }
    };
    match result {
        Ok(text) => text.map(|t| (t, false)),
        Err(e) => Some((e, true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picker_that_answers_at_once_still_says_what_it_did() {
        let mut app = CadApp::new(
            cadcraft_engine::Session::new(),
            crate::Services { pick_save: Some(Box::new(|_| Some("/nowhere/plan.pdf".into()))), ..Default::default() },
        );
        app.run("new", json!({})).unwrap();
        open(&mut app);
        let message = act(&mut app, vec!["No such sheet".into()], Asked::Plot);
        assert!(message.is_some_and(|m| m.1), "the refusal is told");
        assert!(app.sheet_set.as_ref().is_some_and(|s| s.message.is_some()), "and by the window itself, for a picker that answers later");
    }
}
