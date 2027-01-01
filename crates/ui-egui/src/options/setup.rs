//! The setup assistant: the settings most people choose once, a step at a time. It has no setting of its own: each step shows what is set and
//! changes it through OPTIONS, like the Options dialog, whose rows it shares. Only whether it comes back at the next start is kept for it.
//!
//! The open step is part of the dialog name (`"setup:units"`), so `ui.set` can show any of them.

use egui::{Align2, Color32, FontId, Painter, Rect, RichText, Stroke, StrokeKind, Theme, pos2, vec2};
use serde_json::{Map, Value, json};

use super::dialog as rows;
use crate::theme::{ThemePref, Tokens};
use crate::{CadApp, Pick};

/// A step: what it changes goes in the map, for OPTIONS.
#[derive(Clone, Copy)]
pub struct Step {
    /// Its name in the dialog's (`"setup:<id>"`).
    pub id: &'static str,
    /// In English, translated where it is shown.
    pub title: &'static str,
    pub hint: &'static str,
    pub draw: fn(&mut CadApp, &mut egui::Ui, &mut Map<String, Value>),
}

/// What another build of CADCraft adds to the assistant.
#[derive(Default)]
pub struct Extra {
    /// Steps shown after the mouse.
    pub steps: Vec<Step>,
    /// Drawn under the summary of the last step.
    pub end: Option<fn(&mut CadApp, &mut egui::Ui)>,
}

const WELCOME: Step = Step {
    id: "welcome",
    title: "Welcome",
    hint: "A few settings, one at a time. Everything can be changed later in Options, and you can leave whenever you like.",
    draw: welcome,
};
const LOOK: Step = Step { id: "look", title: "Look of the interface", hint: "The change shows at once.", draw: look };
const UNITS: Step =
    Step { id: "units", title: "Units and template", hint: "For new drawings. A drawing opened from a file keeps its own units.", draw: units };
const SAVING: Step = Step { id: "saving", title: "Saving and updates", hint: "So that nothing is lost.", draw: saving };
const MOUSE: Step = Step { id: "mouse", title: "Mouse and drawing", hint: "How the view and the right button behave.", draw: mouse };
const LIBRARY: Step = Step {
    id: "library",
    title: "Folder of your models",
    hint: "The 3D models and the blocks kept here can be placed in all your drawings.",
    draw: library,
};
const READY: Step =
    Step { id: "ready", title: "Everything is ready", hint: "Here are your choices. Click a step on the left to change one.", draw: ready };

fn steps(app: &CadApp) -> Vec<Step> {
    let mut all = vec![WELCOME, LOOK, UNITS, SAVING, MOUSE];
    all.extend(&app.setup.steps);
    if !app.services.no_file_system {
        all.push(LIBRARY);
    }
    all.push(READY);
    all
}

/// Opens the assistant as the app starts, unless the user asked not to see it again.
pub fn at_start(app: &mut CadApp) {
    if app.options.setup_at_start && app.ui.dialog.is_none() {
        app.ui.dialog = Some("setup".into());
    }
}

/// The units of someone who has no settings yet: metric, except where the system's region is the United States.
pub fn new_profile(app: &mut CadApp) {
    let region = app.system_languages.first().and_then(|l| l.split(['.', '@']).next()?.split(['-', '_']).nth(1));
    app.session.settings.measureinit = !region.is_some_and(|r| r.eq_ignore_ascii_case("US"));
    renew_blank(app);
}

const WIDTH: f32 = 610.0;
const HEIGHT: f32 = 400.0;

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, name: &str, open: &mut bool) {
    let steps = steps(app);
    let at = name.strip_prefix("setup:").and_then(|id| steps.iter().position(|s| s.id == id)).unwrap_or(0);
    let Some(step) = steps.get(at).copied() else { return };
    // What the drawing made before the first choice was made from.
    let before = egui::Id::unique("cc_setup_before");
    if ctx.data(|d| d.get_temp::<String>(before)).is_none() {
        ctx.data_mut(|d| d.insert_temp(before, start_of_drawings(app)));
    }
    let (mut go, mut leave) = (None, false);
    let mut changes = Map::new();
    egui::Window::new(crate::tl!("Setup Assistant"))
        .id(egui::Id::unique("cc_setup"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.set_width(WIDTH + 220.0);
            let height = HEIGHT.min(ctx.content_rect().height() - 130.0).max(120.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for (i, s) in steps.iter().enumerate() {
                        if ui.selectable_label(i == at, format!("{}. {}", i + 1, crate::i18n::t(s.title))).clicked() {
                            go = Some(i);
                        }
                    }
                });
                ui.add_space(12.0);
                egui::ScrollArea::vertical().id_salt(step.id).max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_height(height);
                        ui.set_width(ui.available_width());
                        let title = ui.label(RichText::new(crate::i18n::t(step.title)).heading().strong());
                        // The step changes while the focus stays on the button: a screen reader says which one came.
                        ctx.accesskit_node_builder(title.id, |n| n.set_live(egui::accesskit::Live::Polite));
                        ui.label(RichText::new(crate::i18n::t(step.hint)).color(Tokens::get().text_dim));
                        ui.add_space(14.0);
                        (step.draw)(app, ui, &mut changes);
                    });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                let mut again = app.options.setup_at_start;
                if ui.checkbox(&mut again, crate::tl!("Show at the next start")).changed() {
                    changes.insert("setupAtStart".into(), json!(again));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = at + 1 == steps.len();
                    let words = match at {
                        _ if last => crate::tl!("Finish setup"),
                        0 => crate::tl!("Begin"),
                        _ => crate::tl!("Next step"),
                    };
                    let next = ui.button(RichText::new(words).strong());
                    if ui.memory(|m| m.focused().is_none()) && ctx.data_mut(|d| d.get_temp::<bool>(egui::Id::unique(FOCUSED)).is_none()) {
                        next.request_focus();
                        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(FOCUSED), true));
                    }
                    if next.clicked() {
                        if last { leave = true } else { go = Some(at + 1) }
                    }
                    if ui.add_enabled(at > 0, egui::Button::new(crate::tl!("Previous step"))).clicked() {
                        go = at.checked_sub(1);
                    }
                    leave |= ui.button(crate::tl!("Leave the assistant")).clicked();
                });
            });
        });
    if !changes.is_empty() {
        let _ = app.run("options", Value::Object(changes));
    }
    rows::after_rows(app, ctx);
    if let Some(s) = go.and_then(|i| steps.get(i)) {
        app.ui.dialog = Some(format!("setup:{}", s.id));
    }
    let settings = ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(DRAFTING))).unwrap_or(false);
    if settings {
        let mut shown = true;
        crate::dialogs::dsettings(app, ctx, &mut shown);
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(DRAFTING), shown));
    }
    if leave || (!settings && crate::framework::escape_pressed(ctx)) {
        *open = false;
    }
    if !*open {
        let was = ctx.data_mut(|d| {
            d.remove::<bool>(egui::Id::unique(DRAFTING));
            d.remove::<bool>(egui::Id::unique(FOCUSED));
            d.remove_temp::<String>(before)
        });
        if was.is_some_and(|w| w != start_of_drawings(app)) {
            renew_blank(app);
        }
    }
}

/// Whether the Drafting Settings are open over the assistant, and whether its first button was given the keyboard (egui temp data).
const DRAFTING: &str = "cc_setup_drafting";
const FOCUSED: &str = "cc_setup_focused";

/// The settings a new drawing is made from.
fn start_of_drawings(app: &CadApp) -> String {
    let s = &app.session.settings;
    format!("{} {} {}", s.measureinit, s.new_drawing_unit, s.qnewtemplate)
}

/// The blank drawing the app started on is made again with the units and the template just chosen, when nothing was done in it.
fn renew_blank(app: &mut CadApp) {
    let [only] = app.session.docs.as_slice() else { return };
    let blank = !only.is_dirty() && only.path.is_none() && only.undo.is_empty() && only.redo.is_empty() && only.doc.model.iter().next().is_none();
    if !blank || app.session.prompting() {
        return;
    }
    let named = app.session.untitled_counter;
    app.session.untitled_counter = named.saturating_sub(1);
    if app.run("new", json!({})).is_ok() {
        let _ = app.run("close", json!({ "index": 0 }));
    } else {
        app.session.untitled_counter = named;
    }
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong());
}

/// Cards side by side, one of them chosen: the one clicked. `draw` paints the picture of a card, when they have one.
fn cards(ui: &mut egui::Ui, items: &[(&str, &str)], chosen: Option<usize>, draw: Option<fn(&Painter, Rect, usize)>) -> Option<usize> {
    const GAP: f32 = 10.0;
    const PAD: f32 = 10.0;
    const PICTURE: f32 = 62.0;
    let t = Tokens::get();
    let n = items.len().max(1) as f32;
    let width = ((ui.available_width() - GAP * (n - 1.0)) / n).clamp(60.0, 230.0);
    let lay = |text: &str, size: f32, c: Color32| ui.painter().layout(text.to_string(), FontId::proportional(size), c, width - 2.0 * PAD);
    let texts: Vec<_> = items.iter().map(|(a, b)| (lay(a, 14.0, t.text), lay(b, 12.0, t.text_dim))).collect();
    let high = texts.iter().map(|(a, b)| a.size().y + if b.text().is_empty() { 0.0 } else { b.size().y + 2.0 }).fold(0.0, f32::max);
    let above = if draw.is_some() { PICTURE + 8.0 } else { 0.0 };
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, ((a, b), (name, more))) in texts.into_iter().zip(items).enumerate() {
            let on = chosen == Some(i);
            let (r, resp) = ui.allocate_exact_size(vec2(width, above + high + 2.0 * PAD), egui::Sense::click());
            let label = if more.is_empty() { (*name).to_string() } else { format!("{name}, {more}") };
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
            let p = ui.painter();
            let edge = if on || resp.has_focus() { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
            p.rect(r, 6.0, if resp.hovered() { t.control_hover } else { t.control }, edge, StrokeKind::Inside);
            if resp.has_focus() {
                p.rect_stroke(r.expand(2.5), 8.0, Stroke::new(1.5, t.text), StrokeKind::Inside);
            }
            // The mark of the chosen card: the colour of its edge is not the only sign.
            let mark = pos2(r.right() - 13.0, r.top() + 13.0);
            let inner = r.shrink(PAD);
            if let Some(draw) = draw {
                draw(&p.with_clip_rect(r), Rect::from_min_size(inner.min, vec2(inner.width() - 14.0, PICTURE)), i);
            }
            p.circle_stroke(mark, 6.0, Stroke::new(1.5, if on { t.accent } else { t.text_dim }));
            if on {
                p.circle_filled(mark, 3.5, t.accent);
            }
            let top = inner.min + vec2(0.0, above);
            let below = top + vec2(0.0, a.size().y + 2.0);
            p.galley(top, a, t.text);
            p.galley(below, b, t.text_dim);
            if resp.clicked() && !on {
                clicked = Some(i);
            }
        }
    });
    clicked
}

fn tip(ui: &mut egui::Ui, text: &str) {
    ui.add_space(14.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(text);
    });
}

fn welcome(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    use crate::i18n::Preference as P;
    caption(ui, crate::tl!("Interface language"));
    let all = [P::French, P::English, P::Auto];
    let now = app.ui.interface_language;
    let names = all.map(|p| (p.name(), ""));
    if let Some(i) = cards(ui, &names, all.iter().position(|p| *p == now), None) {
        changes.insert("interfaceLanguage".into(), json!(all[i].code()));
    }
    ui.add_space(8.0);
    rows::grid(ui, "setup_language", |ui| {
        rows::language_row(ui, app, changes);
        ui.end_row();
    });
    tip(ui, crate::tl!("You already have settings? The assistant shows them as they are, and changes only what you change."));
}

fn look(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    let all = [ThemePref::Dark, ThemePref::Light, ThemePref::System];
    let names = all.map(|t| (rows::theme_label(t), ""));
    if let Some(i) = cards(ui, &names, all.iter().position(|t| *t == app.ui.theme), Some(screen)) {
        changes.insert("theme".into(), json!(all[i].as_str()));
    }
    ui.add_space(14.0);
    rows::grid(ui, "setup_look", |ui| {
        rows::scale_row(ui, app, changes);
        ui.end_row();
    });
    ui.add_space(6.0);
    rows::system_cursor_row(ui, app, changes);
}

/// A small window in the dark colours, the light ones, or half of each.
fn screen(p: &Painter, r: Rect, i: usize) {
    let part = |t: Tokens, clip: Rect| {
        let p = p.with_clip_rect(clip);
        p.rect(r, 3.0, t.canvas, Stroke::new(1.0, t.border), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 9.0)), 2.0, t.chrome);
        p.rect_filled(Rect::from_min_max(pos2(r.right() - 30.0, r.top() + 9.0), r.max), 0.0, t.panel);
        let room = Rect::from_min_max(r.min + vec2(14.0, 19.0), r.max - vec2(44.0, 10.0));
        p.rect_stroke(room, 0.0, Stroke::new(1.5, t.canvas_ink), StrokeKind::Middle);
        p.line_segment([room.center_top(), room.center_bottom()], Stroke::new(1.5, t.accent));
    };
    let (dark, light) = (Tokens::of(Theme::Dark), Tokens::of(Theme::Light));
    match i {
        0 => part(dark, r),
        1 => part(light, r),
        _ => {
            part(dark, Rect::from_min_max(r.min, r.center_bottom()));
            part(light, Rect::from_min_max(r.center_top(), r.max));
        }
    }
}

fn units(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    let metric = app.session.settings.measureinit;
    let names = [(crate::tl!("Metric"), crate::tl!("millimetres, centimetres or metres")), (crate::tl!("Imperial"), crate::tl!("inches or feet"))];
    if let Some(i) = cards(ui, &names, Some(usize::from(!metric)), Some(ruler)) {
        changes.insert("MEASUREINIT".into(), json!(i32::from(i == 0)));
    }
    ui.add_space(14.0);
    rows::grid(ui, "setup_units", |ui| {
        rows::drawing_unit_row(ui, app, changes);
        ui.end_row();
    });
    rows::hint(ui, crate::tl!("What « 1 » is worth when you type a length."));
    if !app.services.no_file_system {
        ui.add_space(12.0);
        rows::grid(ui, "setup_template", |ui| {
            rows::template_row(app, ui, changes);
            ui.end_row();
        });
        rows::hint(ui, crate::tl!("Your title block and your layers, if you have one; its units then count. Empty: a blank drawing."));
    }
}

/// A ruler: ten small marks between the large ones, or eight.
fn ruler(p: &Painter, r: Rect, i: usize) {
    let t = Tokens::get();
    let body = Rect::from_center_size(r.center(), vec2(r.width().min(150.0), 34.0));
    p.rect(body, 3.0, t.panel, Stroke::new(1.0, t.text_dim), StrokeKind::Inside);
    let (marks, tall) = if i == 0 { (20, 10) } else { (16, 8) };
    for k in 1..marks {
        let x = body.left() + body.width() * k as f32 / marks as f32;
        let h = if k % tall == 0 {
            18.0
        } else if k * 2 % tall == 0 {
            12.0
        } else {
            7.0
        };
        p.line_segment([pos2(x, body.top()), pos2(x, body.top() + h)], Stroke::new(1.0, t.text));
    }
}

fn saving(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    rows::grid(ui, "setup_saving", |ui| {
        rows::save_format_row(ui, app, changes);
        ui.end_row();
        rows::autosave_row(ui, changes);
        ui.end_row();
        rows::backup_row(ui, changes);
        ui.end_row();
    });
    rows::hint(ui, crate::tl!("0 minutes turns automatic save off."));
    rows::updates_row(ui, app, changes);
}

fn mouse(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    caption(ui, crate::tl!("Mouse wheel"));
    let names = [
        (crate::tl!("Wheel forward: closer"), crate::tl!("backward: farther")),
        (crate::tl!("Wheel forward: farther"), crate::tl!("backward: closer")),
    ];
    if let Some(i) = cards(ui, &names, Some(usize::from(app.session.settings.zoomwheel)), Some(wheel)) {
        changes.insert("ZOOMWHEEL".into(), json!(i));
    }
    ui.add_space(12.0);
    caption(ui, crate::tl!("Right-click during a command"));
    let names =
        [(crate::tl!("Quick click: Enter"), crate::tl!("held: the menu")), (crate::tl!("Always the menu"), crate::tl!("Enter with the keyboard"))];
    let o = &app.options;
    let now = if o.time_sensitive_right_click { Some(0) } else { (o.right_click_command == super::CommandClick::Menu).then_some(1) };
    if let Some(i) = cards(ui, &names, now, None) {
        changes.insert("timeSensitiveRightClick".into(), json!(i == 0));
        if i == 1 {
            changes.insert("rightClickCommand".into(), json!(super::CommandClick::Menu.as_str()));
        }
    }
    ui.add_space(12.0);
    ui.label(crate::tl!("Snap, grid, polar tracking and Dynamic Input:"));
    if ui.button(crate::tl!("Drafting Settings...")).clicked() {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(DRAFTING), true));
    }
}

/// A mouse, its wheel turned forward, and the drawing that grows or shrinks.
fn wheel(p: &Painter, r: Rect, i: usize) {
    let t = Tokens::get();
    let line = Stroke::new(1.5, t.text);
    let body = Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 4.0), vec2(34.0, 54.0));
    p.rect_stroke(body, 17.0, line, StrokeKind::Inside);
    p.rect_filled(Rect::from_center_size(body.center_top() + vec2(0.0, 16.0), vec2(6.0, 14.0)), 3.0, t.accent);
    p.arrow(pos2(body.right() + 14.0, r.bottom() - 12.0), vec2(0.0, -36.0), Stroke::new(2.0, t.accent));
    let c = pos2(body.right() + 62.0, r.center().y);
    let (small, large) = (Rect::from_center_size(c, vec2(18.0, 14.0)), Rect::from_center_size(c, vec2(52.0, 42.0)));
    let (from, to) = if i == 0 { (small, large) } else { (large, small) };
    p.rect_stroke(from, 0.0, Stroke::new(1.0, t.text_faint), StrokeKind::Middle);
    p.rect_stroke(to, 0.0, Stroke::new(2.0, t.text), StrokeKind::Middle);
}

fn library(app: &mut CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    rows::grid(ui, "setup_library", |ui| crate::modelsdlg::options_rows(app, ui, changes));
    rows::hint(ui, crate::tl!("The IFC and 3D DWG files of the makers. Nothing is ever overwritten."));
    if app.session.models.folder.is_none()
        && let Some(folder) = crate::modelsdlg::proposed()
    {
        ui.add_space(6.0);
        if ui.button(crate::tl!("Create the folder \"My models\"")).clicked() {
            let _ = crate::modelsdlg::keep_in(app, &folder.to_string_lossy());
        }
        rows::hint(ui, &folder.to_string_lossy());
    }
    ui.add_space(12.0);
    caption(ui, crate::tl!("Other libraries"));
    rows::hint(ui, crate::tl!("A folder of your company, with its drawings and its blocks."));
    if app.services.pick_folder.is_some() && ui.button(crate::tl!("Add a folder...")).clicked() {
        let _ = app.pick_then_open(Pick::Folder, |app, folder| {
            let r = app.run("blocklibraries", json!({ "op": "add", "path": folder })).inspect_err(|e| app.set_status(e.clone()))?;
            app.libraries_changed = true;
            Ok(r)
        });
    }
    tip(ui, crate::tl!("You can skip this step: CADCraft asks for the folder the first time you import a model."));
}

fn ready(app: &mut CadApp, ui: &mut egui::Ui, _: &mut Map<String, Value>) {
    let s = &app.session.settings;
    let o = &app.options;
    let mut list = vec![
        (crate::tl!("Interface language"), app.ui.interface_language.name().to_string()),
        (crate::tl!("Interface theme"), rows::theme_label(app.ui.theme).to_string()),
        (crate::tl!("Interface scale"), format!("{} %", (o.interface_scale * 100.0).round())),
        (crate::tl!("Drawing unit"), crate::i18n::t(rows::drawing_unit(app)).to_string()),
        (crate::tl!("Save new drawings as"), app.ui.save_format.as_str().to_uppercase()),
        (
            crate::tl!("Automatic save every"),
            match cadcraft_engine::autosave::savetime() {
                0 => crate::tl!("Off").to_string(),
                m => format!("{m} {}", crate::tl!("min")),
            },
        ),
        (crate::tl!("Mouse wheel"), if s.zoomwheel { crate::tl!("Wheel forward: farther") } else { crate::tl!("Wheel forward: closer") }.to_string()),
        (
            crate::tl!("Right-click during a command"),
            if o.time_sensitive_right_click {
                crate::tl!("Quick click: Enter")
            } else if o.right_click_command == super::CommandClick::Menu {
                crate::tl!("Always the menu")
            } else {
                crate::tl!("As set in Options")
            }
            .to_string(),
        ),
    ];
    if !app.services.no_file_system {
        if !s.qnewtemplate.is_empty() {
            list.insert(4, (crate::tl!("Default template"), s.qnewtemplate.clone()));
        }
        list.push((
            crate::tl!("Library of your models"),
            app.session.models.folder.clone().unwrap_or_else(|| crate::tl!("to be chosen later").into()),
        ));
    }
    rows::grid(ui, "setup_ready", |ui| {
        for (what, value) in list {
            ui.label(RichText::new(what).color(Tokens::get().text_dim));
            ui.label(value);
            ui.end_row();
        }
    });
    if let Some(end) = app.setup.end {
        ui.add_space(12.0);
        end(app, ui);
    }
    tip(ui, crate::tl!("To see this assistant again: menu Help, Setup Assistant."));
}

#[cfg(test)]
mod tests {
    use crate::{CadApp, Services};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    fn harness() -> Harness<'static, CadApp> {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
        super::at_start(&mut app);
        // The fonts of the app are not all there in a test.
        Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .allow_missing_glyphs()
            .build_ui_state(|ui, app: &mut CadApp| crate::dialogs::show(app, ui.ctx()), app)
    }

    /// Every step draws and is reached with the button alone; the blank drawing takes the unit chosen on the way, and nothing else is open at the end.
    #[test]
    fn the_steps_follow_each_other_and_the_blank_drawing_takes_the_unit() {
        let mut h = harness();
        h.run();
        let steps = super::steps(h.state());
        h.get_by_label("Begin").click();
        h.run();
        for s in &steps[1..steps.len() - 1] {
            assert_eq!(h.state().ui.dialog.as_deref(), Some(format!("setup:{}", s.id).as_str()));
            if s.id == "units" {
                h.get_by_label_contains("Metric").click();
                h.run();
                h.state_mut().run("options", json!({ "NEWDRAWINGUNIT": 6 })).unwrap();
            }
            h.get_by_label("Next step").click();
            h.run();
        }
        h.get_by_label("Finish setup").click();
        h.run();
        let app = h.state();
        assert_eq!(app.ui.dialog, None);
        assert_eq!(app.session.docs.len(), 1);
        assert_eq!(app.session.doc().unwrap().header.i64("INSUNITS", 0), 6);
    }

    /// Without settings the blank drawing is in millimetres, or in inches in the United States.
    #[test]
    fn a_new_profile_is_metric_but_in_the_united_states() {
        for (tag, unit) in [("fr-FR", 4), ("en-GB", 4), ("fr", 4), ("en-US", 1), ("en_US.UTF-8", 1)] {
            let mut app = CadApp::new(cadcraft_engine::Session::new(), Services::default());
            app.system_languages = vec![tag.into()];
            super::new_profile(&mut app);
            assert_eq!(app.session.docs.len(), 1);
            assert_eq!(app.session.doc().unwrap().header.i64("INSUNITS", 0), unit, "{tag}");
        }
    }

    /// A drawing with something in it is left alone, and the assistant comes back until it is told not to.
    #[test]
    fn a_used_drawing_is_kept_and_the_choice_to_come_back_too() {
        let mut h = harness();
        h.run();
        h.state_mut().run("line", json!({ "points": [[0, 0], [5, 5]] })).unwrap();
        h.state_mut().run("options", json!({ "MEASUREINIT": 1 })).unwrap();
        h.get_by_label("Show at the next start").click();
        h.run();
        h.get_by_label("Leave the assistant").click();
        h.run();
        let app = h.state();
        assert_eq!(app.session.doc().unwrap().model.iter().count(), 1);
        let mut again = CadApp::new(cadcraft_engine::Session::new(), Services::default());
        again.load_profile(&app.profile_json());
        super::at_start(&mut again);
        assert_eq!(again.ui.dialog, None);
    }
}
