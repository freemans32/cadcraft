//! The Wall Styles dialog (WALLSTYLEEDIT typed with no parameters, or the Architecture tab): the
//! drawing's wall styles and the standard ones in a list, and for the one selected its layers, side
//! by side from one face to the other: name, thickness, function, hatch, priority. Apply sends the
//! edited style to WALLSTYLEEDIT, which redraws the walls that use it; New copies the selected style
//! under a new name. The dialog edits a copy and never touches the drawing until Apply.

use cadcraft_doc::{Board, ComponentFunction, Insulant, WallComponent, WallStyle};
use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The dialog while open.
#[derive(Clone, Debug, Default)]
pub struct WallStyleDlgState {
    /// The styles of the slabs instead of those of the walls.
    pub slab: bool,
    /// The style the list has selected, by name.
    pub selected: String,
    /// The selected style as edited, and as it was when loaded.
    pub draft: Option<WallStyle>,
    pub loaded: Option<WallStyle>,
    /// The name field of New, while it is shown.
    pub new_name: Option<String>,
    pub error: Option<String>,
    /// Opened from the heating load, which comes back when this is closed.
    pub from_load: bool,
    /// WALLSTYLEEDIT typed again while open: bring the window to the front on the next frame.
    pub raise: bool,
}

const FUNCTIONS: [(ComponentFunction, &str); 5] = [
    (ComponentFunction::Structure, "Structure"),
    (ComponentFunction::Insulation, "Insulation"),
    (ComponentFunction::Finish, "Finish"),
    (ComponentFunction::Membrane, "Membrane"),
    (ComponentFunction::AirGap, "Air gap"),
];

/// Open the dialog; open already, bring it forward.
pub fn open(app: &mut CadApp) {
    open_for(app, false);
}

/// The same for the styles of the slabs (SLABSTYLEEDIT).
pub fn open_slabs(app: &mut CadApp) {
    open_for(app, true);
}

fn open_for(app: &mut CadApp, slab: bool) {
    if app.ui.dialog.as_deref() == Some("wallstyles")
        && let Some(st) = app.wall_style_dlg.as_mut().filter(|st| st.slab == slab)
    {
        st.raise = true;
        return;
    }
    app.wall_style_dlg = Some(WallStyleDlgState { slab, ..Default::default() });
    app.ui.dialog = Some("wallstyles".into());
}

/// Open the dialog on `style` from the heating load.
pub fn open_at(app: &mut CadApp, style: &WallStyle, slab: bool) {
    let mut st = WallStyleDlgState { slab, from_load: true, ..Default::default() };
    load(&mut st, style);
    app.wall_style_dlg = Some(st);
    app.ui.dialog = Some("wallstyles".into());
}

fn styles(app: &CadApp, slab: bool) -> Vec<WallStyle> {
    app.session.doc().map(|d| if slab { d.available_slab_styles() } else { d.available_wall_styles() }).unwrap_or_default()
}

/// Whether the drawing holds a style of its own named `name` (a standard style is not deleted).
fn in_drawing(app: &CadApp, slab: bool, name: &str) -> bool {
    app.session.doc().is_ok_and(|d| if slab { d.slab_style(name) } else { d.wall_style(name) }.is_some())
}

/// The command that changes the styles shown.
fn command(slab: bool) -> &'static str {
    if slab { "slabstyleedit" } else { "wallstyleedit" }
}

fn load(st: &mut WallStyleDlgState, style: &WallStyle) {
    st.selected = style.name.clone();
    st.draft = Some(style.clone());
    st.loaded = Some(style.clone());
    st.error = None;
}

/// The parameters of the WALLSTYLEEDIT call that gives the style its edited make-up.
fn call(style: &WallStyle) -> Value {
    json!({
        "name": style.name,
        "description": style.description,
        "components": style.components,
        "defaultHeight": style.default_height,
    })
}

/// Send the edited style: a new name makes a copy of a standard style and renames one of the drawing's.
pub fn apply(app: &mut CadApp) {
    let Some(st) = app.wall_style_dlg.as_ref() else { return };
    let (Some(draft), Some(loaded)) = (st.draft.clone(), st.loaded.clone()) else { return };
    let (slab, mut params) = (st.slab, call(&draft));
    let cmd = command(slab);
    let renamed = !draft.name.eq_ignore_ascii_case(&loaded.name);
    let result = if renamed && in_drawing(app, slab, &loaded.name) {
        app.run(cmd, json!({ "name": loaded.name, "rename": draft.name })).and_then(|_| app.run(cmd, params))
    } else {
        if renamed {
            params["copyFrom"] = json!(loaded.name);
        }
        app.run(cmd, params)
    };
    let fresh = styles(app, slab).into_iter().find(|s| s.name.eq_ignore_ascii_case(&draft.name));
    let Some(st) = app.wall_style_dlg.as_mut() else { return };
    match result {
        Ok(_) => {
            st.error = None;
            if let Some(s) = fresh {
                load(st, &s);
            }
        }
        Err(e) => st.error = Some(e),
    }
}

/// New style `name`, a copy of the selected one.
pub fn create(app: &mut CadApp, name: &str) {
    let Some((slab, from)) = app.wall_style_dlg.as_ref().map(|s| (s.slab, s.selected.clone())).filter(|s| !s.1.is_empty()) else { return };
    let cmd = command(slab);
    let result = app.run(cmd, json!({ "name": name.trim(), "copyFrom": from }));
    let fresh = styles(app, slab).into_iter().find(|s| s.name.eq_ignore_ascii_case(name.trim()));
    let Some(st) = app.wall_style_dlg.as_mut() else { return };
    match result {
        Ok(_) => {
            st.new_name = None;
            if let Some(s) = fresh {
                load(st, &s);
            }
            st.error = None;
        }
        Err(e) => st.error = Some(e),
    }
}

pub fn delete(app: &mut CadApp) {
    let Some((slab, name)) = app.wall_style_dlg.as_ref().map(|s| (s.slab, s.selected.clone())).filter(|s| !s.1.is_empty()) else { return };
    let cmd = command(slab);
    let result = app.run(cmd, json!({ "delete": name }));
    let first = styles(app, slab).into_iter().next();
    let Some(st) = app.wall_style_dlg.as_mut() else { return };
    match result {
        Ok(_) => {
            st.draft = None;
            st.loaded = None;
            st.selected.clear();
            if let Some(s) = first {
                load(st, &s);
            }
        }
        Err(e) => st.error = Some(e),
    }
}

fn function_label(f: ComponentFunction) -> &'static str {
    FUNCTIONS.iter().find(|x| x.0 == f).map_or("Structure", |x| x.1)
}

/// A name in the language of the window, kept as it is until it is typed over. While it is typed it shows as typed.
fn name_field(ui: &mut egui::Ui, id: egui::Id, name: &mut String, width: f32) -> egui::Response {
    let typing: Option<String> = ui.data(|d| d.get_temp(id)).filter(|_| ui.memory(|m| m.has_focus(id)));
    let mut text = typing.unwrap_or_else(|| crate::i18n::t(name).to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id).desired_width(width).min_size(egui::vec2(width, 0.0)));
    if r.changed() {
        name.clone_from(&text);
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    }
    r
}

/// The insulant of layer `i`, chosen from a list, and its λ, which can be typed.
fn insulant(ui: &mut egui::Ui, i: usize, c: &mut WallComponent) {
    let shown = match (c.insulant, c.lambda) {
        (Some(k), _) => k.label(),
        (None, Some(_)) => "Another insulant",
        (None, None) => "From the name",
    };
    ui.horizontal(|ui| {
        let combo = egui::ComboBox::from_id_salt(("wallstyle_insulant", i)).selected_text(crate::i18n::t(shown)).width(130.0).show_ui(ui, |ui| {
            if ui.selectable_label(c.insulant.is_none() && c.lambda.is_none(), crate::tl!("From the name")).clicked() {
                (c.insulant, c.lambda) = (None, None);
            }
            // Only a framed layer can have nothing in it.
            for k in Insulant::ALL.into_iter().filter(|k| *k != Insulant::AirGap || c.studs.is_some()) {
                if ui.selectable_label(c.insulant == Some(k), crate::i18n::t(k.label())).clicked() {
                    (c.insulant, c.lambda) = (Some(k), None);
                }
            }
        });
        combo.response.on_hover_text(crate::tl!(
            "What insulates this layer, between its studs when it has some. The λ are orders of magnitude, to check against the product."
        ));
        if let Some(cadcraft_doc::LayerResistance::Conductivity(mut l)) = cadcraft_doc::component_resistance(c)
            && ui.add(egui::DragValue::new(&mut l).speed(0.001).range(0.01..=2.0).max_decimals(3).prefix("λ ")).changed()
        {
            c.lambda = Some(l);
        }
    });
}

/// The kind of plasterboard of layer `i`, and what each is for.
fn board(ui: &mut egui::Ui, i: usize, c: &mut WallComponent) {
    let what = |b: Option<Board>| match b {
        None => ("Standard", "Dry rooms, partitions and ceilings."),
        Some(Board::MoistureResistant) => {
            ("Moisture resistant", "Damp rooms: bathroom, kitchen, laundry. Not where water runs without a waterproofing.")
        }
        Some(Board::FireResistant) => {
            ("Fire resistant", "Holds longer in a fire: ducts, boiler rooms, garages. The rating is that of the whole tested assembly.")
        }
        Some(Board::Acoustic) => ("Acoustic", "Lets less noise through: bedrooms, offices, between dwellings."),
        Some(Board::HighHardness) => ("High hardness", "Takes knocks and holds what is hung on it: corridors, schools, stairs."),
    };
    ui.horizontal(|ui| {
        let combo =
            egui::ComboBox::from_id_salt(("wallstyle_board", i)).selected_text(crate::i18n::t(what(c.board).0)).width(130.0).show_ui(ui, |ui| {
                for b in std::iter::once(None).chain(Board::ALL.map(Some)) {
                    let (label, use_) = what(b);
                    if ui.selectable_label(c.board == b, crate::i18n::t(label)).on_hover_text(crate::i18n::t(use_)).clicked() {
                        c.set_board(b);
                    }
                }
            });
        combo.response.on_hover_text(crate::i18n::t(what(c.board).1));
        conductivity(ui, c);
    });
}

/// How well a layer insulates, as the U counts it; in the colour of a warning when its material is not known.
fn conductivity(ui: &mut egui::Ui, c: &WallComponent) {
    use cadcraft_doc::LayerResistance as L;
    let r = |x: f64| crate::tf!("R {r} m².K/W", r = format!("{x:.2}"));
    let text = match cadcraft_doc::component_resistance(c) {
        Some(L::Conductivity(l)) => format!("λ {l} W/(m.K)"),
        Some(L::PerMm(x)) => r(x * c.thickness),
        Some(L::Fixed(x)) => r(x),
        Some(L::Ventilated) => crate::tl!("ventilated: not counted, nor what is beyond").to_string(),
        None => {
            let t = RichText::new(crate::tl!("unknown material")).color(Tokens::get().warn);
            ui.label(t).on_hover_text(crate::tl!("The U is read from the names of the layers: name the material, such as concrete, mineral wool or plasterboard."));
            return;
        }
    };
    ui.label(text);
}

/// The covering put on top of a slab style.
fn floor_covering(ui: &mut egui::Ui, style: &mut WallStyle) {
    let menu = ui.menu_button(crate::tl!("Floor covering"), |ui| {
        for c in cadcraft_doc::floor_coverings() {
            if ui.button(crate::i18n::t(&c.name)).clicked() {
                cadcraft_doc::set_floor_covering(style, c);
                ui.close();
            }
        }
    });
    menu.response.on_hover_text(crate::tl!("Puts a covering on top of the slab, in place of the one it has."));
}

/// The face of each side, the foam and the thickness of a cold room panel, wall or floor (`slab`); nothing for another style.
fn cold_panel(ui: &mut egui::Ui, style: &mut WallStyle, slab: bool) {
    let Some(was) = cadcraft_doc::ColdPanel::of(style) else { return };
    let mut p = was;
    let pick = |ui: &mut egui::Ui, label: &'static str, names: &[&'static str], at: &mut usize| {
        let l = ui.label(crate::i18n::t(label));
        let shown = crate::i18n::t(names.get(*at).copied().unwrap_or_default());
        let combo = egui::ComboBox::from_id_salt(("wallstyle_panel", label)).selected_text(shown).width(170.0).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(at, i, crate::i18n::t(n));
            }
        });
        combo.response.labelled_by(l.id);
    };
    egui::Grid::new("wallstyle_panel").num_columns(4).show(ui, |ui| {
        let faces = &cadcraft_doc::PANEL_FACES;
        let sheets = &faces[..cadcraft_doc::PANEL_SHEETS];
        let [first, second] = &mut p.faces;
        if slab {
            pick(ui, "Top face", faces, first);
            pick(ui, "Underside", sheets, second);
        } else {
            pick(ui, "Sheet, outer face", sheets, first);
            pick(ui, "Sheet, inner face", sheets, second);
        }
        ui.end_row();
        pick(ui, "Foam", &cadcraft_doc::PANEL_CORES, &mut p.core);
        let l = ui.label(crate::tl!("Panel thickness (mm)"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut p.thickness_mm).speed(1.0).range(20.0..=400.0)).labelled_by(l.id);
            ui.menu_button(crate::tl!("Usual sizes"), |ui| {
                for mm in cadcraft_doc::PANEL_SIZES_MM {
                    if ui.button(format!("{mm:.0} mm")).clicked() {
                        p.thickness_mm = mm;
                        ui.close();
                    }
                }
            });
        });
        ui.end_row();
    });
    if p != was {
        p.apply(style);
    }
}

/// The layers of the style as a table; true when a layer was added, moved or removed.
fn layers(ui: &mut egui::Ui, style: &mut WallStyle, patterns: &[&'static str]) {
    let mut remove = None;
    let mut swap = None;
    let n = style.components.len();
    egui::ScrollArea::both().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("wallstyle_layers").striped(true).num_columns(11).show(ui, |ui| {
            let mut head = Vec::new();
            for h in ["", "Material", "Thickness (mm)", "Insulating power", "Function", "Hatch", "Scale", "Angle", "Priority", "", ""] {
                head.push(ui.strong(if h.is_empty() { "" } else { crate::i18n::t(h) }).id);
            }
            ui.end_row();
            for (i, c) in style.components.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, egui::Button::new("^").small()).on_hover_text(crate::i18n::t("Move up")).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("v").small()).on_hover_text(crate::i18n::t("Move down")).clicked() {
                        swap = Some((i, i + 1));
                    }
                });
                name_field(ui, egui::Id::unique(("wallstyle_layer", i)), &mut c.name, 190.0).labelled_by(head[1]);
                let membrane = c.function == ComponentFunction::Membrane;
                if membrane {
                    c.thickness = 0.0;
                }
                ui.add_enabled(!membrane, egui::DragValue::new(&mut c.thickness).speed(1.0).range(0.0..=5000.0)).labelled_by(head[2]);
                if c.function == ComponentFunction::Insulation || c.studs.is_some() {
                    insulant(ui, i, c);
                } else if c.is_board() {
                    board(ui, i, c);
                } else {
                    conductivity(ui, c);
                }
                let combo = egui::ComboBox::from_id_salt(("wallstyle_function", i))
                    .selected_text(crate::i18n::t(function_label(c.function)))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (f, label) in FUNCTIONS {
                            ui.selectable_value(&mut c.function, f, crate::i18n::t(label));
                        }
                    });
                combo.response.labelled_by(head[4]);
                let shown = if c.pattern.is_empty() { crate::i18n::t("None").to_string() } else { c.pattern.clone() };
                let combo = egui::ComboBox::from_id_salt(("wallstyle_pattern", i)).selected_text(shown).width(110.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut c.pattern, String::new(), crate::i18n::t("None"));
                    ui.selectable_value(&mut c.pattern, "SOLID".to_string(), "SOLID");
                    for p in patterns {
                        ui.selectable_value(&mut c.pattern, (*p).to_string(), *p);
                    }
                });
                combo.response.labelled_by(head[5]);
                ui.add(egui::DragValue::new(&mut c.pattern_scale).speed(0.1).range(0.01..=1000.0)).labelled_by(head[6]);
                ui.add(egui::DragValue::new(&mut c.pattern_angle).speed(1.0).range(-360.0..=360.0)).labelled_by(head[7]);
                ui.add(egui::DragValue::new(&mut c.priority).speed(1.0).range(0..=1000)).labelled_by(head[8]);
                if ui.small_button("x").on_hover_text(crate::i18n::t("Remove layer")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    });
    if let Some((a, b)) = swap {
        style.components.swap(a, b);
    }
    if let Some(i) = remove {
        style.components.remove(i);
    }
}

/// The studs of the framed layers: size, spacing, doubled, and the wall height above which they are doubled (0: never).
fn studs(ui: &mut egui::Ui, style: &mut WallStyle) {
    if style.components.iter().all(|c| c.studs.is_none()) {
        return;
    }
    ui.add_space(4.0);
    ui.strong(crate::tl!("Studs"));
    egui::Grid::new("wallstyle_studs").striped(true).num_columns(8).show(ui, |ui| {
        let mut head = Vec::new();
        for h in ["Material", "Width (mm)", "Spacing (mm)", "Doubled studs", "Double above (mm)", "Rails at the top", "Rails at the bottom", "Rail length (mm)"] {
            head.push(ui.strong(crate::i18n::t(h)).id);
        }
        ui.end_row();
        for c in style.components.iter_mut() {
            let Some(st) = c.studs.as_mut() else { continue };
            ui.label(crate::i18n::t(&c.name));
            ui.add(egui::DragValue::new(&mut st.width_mm).speed(1.0).range(1.0..=2000.0)).labelled_by(head[1]);
            ui.add(egui::DragValue::new(&mut st.spacing_mm).speed(5.0).range(st.width_mm..=5000.0)).labelled_by(head[2]);
            ui.checkbox(&mut st.doubled, "").labelled_by(head[3]);
            let mut above = st.double_above_mm.unwrap_or(0.0);
            ui.add(egui::DragValue::new(&mut above).speed(10.0).range(0.0..=20_000.0)).labelled_by(head[4]);
            st.double_above_mm = (above > 0.0).then_some(above);
            ui.add(egui::DragValue::new(&mut st.rails_top).range(0..=10)).labelled_by(head[5]);
            ui.add(egui::DragValue::new(&mut st.rails_bottom).range(0..=10)).labelled_by(head[6]);
            let mut bar = st.rail_length_mm.unwrap_or(0.0);
            ui.add(egui::DragValue::new(&mut bar).speed(100.0).range(0.0..=20_000.0)).labelled_by(head[7]);
            st.rail_length_mm = (bar > 0.0).then_some(bar);
            ui.end_row();
        }
    });
}

/// The pieces of the layers (bricks, blocks, sheets, panels): their face, the waste, and the posts of hollow pieces at the corners.
fn pieces(ui: &mut egui::Ui, style: &mut WallStyle) {
    if style.components.iter().all(|c| c.pieces.is_none()) {
        return;
    }
    ui.add_space(4.0);
    ui.strong(crate::tl!("Bricks, blocks, sheets and panels"));
    egui::Grid::new("wallstyle_pieces").striped(true).num_columns(5).show(ui, |ui| {
        let mut head = Vec::new();
        for h in ["Material", "Piece length (mm)", "Piece height (mm)", "Waste (%)", "Posts at the corners"] {
            head.push(ui.strong(crate::i18n::t(h)).id);
        }
        ui.end_row();
        for c in style.components.iter_mut() {
            let Some(p) = c.pieces.as_mut() else { continue };
            ui.label(crate::i18n::t(&c.name));
            ui.add(egui::DragValue::new(&mut p.length_mm).speed(1.0).range(1.0..=20_000.0)).labelled_by(head[1]);
            ui.add(egui::DragValue::new(&mut p.height_mm).speed(1.0).range(1.0..=20_000.0)).labelled_by(head[2]);
            ui.add(egui::DragValue::new(&mut p.waste_pct).speed(0.5).range(0.0..=100.0)).labelled_by(head[3]);
            ui.checkbox(&mut p.corner_posts, "").labelled_by(head[4]);
            ui.end_row();
        }
    });
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.wall_style_dlg.is_none() {
        open(app);
    }
    let slab = app.wall_style_dlg.as_ref().is_some_and(|s| s.slab);
    let all = styles(app, slab);
    // A first look selects the first style.
    if let Some(st) = app.wall_style_dlg.as_mut()
        && st.draft.is_none()
        && let Some(first) = all.first()
    {
        load(st, first);
    }
    let own: Vec<bool> = all.iter().map(|s| in_drawing(app, slab, &s.name)).collect();
    let patterns: Vec<&'static str> = cadcraft_doc::library::standard_patterns().into_iter().map(|p| p.name).collect();
    let warn = Tokens::get().warn;
    let (mut apply_clicked, mut create_name, mut delete_clicked, mut close, mut cancel_new) = (false, None::<String>, false, false, false);
    let Some(st) = app.wall_style_dlg.as_mut() else { return };
    let id = egui::Id::unique("wallstyles_dialog");
    if std::mem::take(&mut st.raise) {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
    }
    egui::Window::new(if slab { crate::tl!("Slab Styles") } else { crate::tl!("Wall Styles") }).id(id).open(open_flag).collapsible(false).default_size(vec2(1180.0, 520.0)).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                ui.strong(crate::tl!("Styles"));
                egui::ScrollArea::vertical().max_height(300.0).id_salt("wallstyle_list").show(ui, |ui| {
                    for (s, mine) in all.iter().zip(&own) {
                        let text = RichText::new(crate::i18n::style(&s.name));
                        let text = if *mine { text } else { text.weak() };
                        if ui.selectable_label(st.selected.eq_ignore_ascii_case(&s.name), text).clicked() {
                            load(st, s);
                        }
                    }
                });
                ui.add_space(6.0);
                match st.new_name.as_mut() {
                    Some(name) => {
                        ui.label(crate::tl!("Name of the new style"));
                        let r = ui.text_edit_singleline(name);
                        ui.horizontal(|ui| {
                            let ok = ui.add_enabled(!name.trim().is_empty(), egui::Button::new(crate::tl!("Create"))).clicked()
                                || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty());
                            if ok {
                                create_name = Some(name.clone());
                            }
                            cancel_new = ui.button(crate::tl!("Cancel")).clicked();
                        });
                    }
                    None => {
                        if ui.button(crate::tl!("New style (copy of the selected one)")).clicked() {
                            st.new_name = Some(String::new());
                        }
                        let can_delete = own.iter().zip(&all).any(|(m, s)| *m && s.name.eq_ignore_ascii_case(&st.selected));
                        if ui.add_enabled(can_delete, egui::Button::new(crate::tl!("Delete style"))).clicked() {
                            delete_clicked = true;
                        }
                    }
                }
            });
            if cancel_new {
                st.new_name = None;
            }
            ui.separator();
            ui.vertical(|ui| {
                let standard = !own.iter().zip(&all).any(|(m, s)| *m && s.name.eq_ignore_ascii_case(&st.selected));
                let modified = st.draft != st.loaded;
                if let Some(d) = st.draft.as_mut() {
                    egui::Grid::new("wallstyle_head").num_columns(2).show(ui, |ui| {
                        let l = ui.label(crate::tl!("Name"));
                        name_field(ui, egui::Id::unique("wallstyle_name"), &mut d.name, 260.0).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(crate::tl!("Description"));
                        name_field(ui, egui::Id::unique("wallstyle_description"), &mut d.description, 420.0).labelled_by(l.id);
                        ui.end_row();
                        if !slab {
                            let l = ui.label(crate::tl!("Default height (mm)"));
                            ui.add(egui::DragValue::new(&mut d.default_height).speed(10.0).range(100.0..=50_000.0)).labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                    ui.add_space(4.0);
                    ui.strong(if slab { crate::tl!("Layers, from the top down") } else { crate::tl!("Layers, from one face to the other") });
                    if slab {
                        floor_covering(ui, d);
                    }
                    cold_panel(ui, d, slab);
                    layers(ui, d, &patterns);
                    studs(ui, d);
                    pieces(ui, d);
                    if ui.button(crate::tl!("Add layer")).clicked() {
                        d.components.push(WallComponent::new("Layer", 100.0, ComponentFunction::Structure));
                    }
                    ui.label(format!("{}: {:.0} mm", crate::tl!("Total thickness"), d.thickness()));
                    if slab {
                        let u = |k| cadcraft_doc::slab_style_u(d, k, false);
                        ui.label(match (u(cadcraft_doc::SlabKind::Floor), u(cadcraft_doc::SlabKind::Roof)) {
                            (Some(f), Some(r)) => {
                                crate::tf!("U worked out: {f} W/(m².K) as a floor, {r} as a roof", f = format!("{f:.2}"), r = format!("{r:.2}"))
                            }
                            _ => crate::tl!("U not known: the name of a layer does not say its material.").to_string(),
                        });
                    } else if d.glazed_above_mm.is_none() {
                        ui.strong(match cadcraft_doc::wall_style_u(d) {
                            Some(u) => crate::tf!("U worked out: {u} W/(m².K)", u = format!("{u:.2}")),
                            None => crate::tl!("U not known: the name of a layer does not say its material.").to_string(),
                        });
                    }
                    if standard {
                        ui.label(RichText::new(crate::tl!("A standard style: Apply keeps a copy of it in the drawing.")).small());
                    }
                }
                if let Some(e) = &st.error {
                    ui.label(RichText::new(e).color(warn));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(modified, egui::Button::new(crate::tl!("Apply"))).clicked() {
                        apply_clicked = true;
                    }
                    if modified {
                        ui.label(RichText::new(crate::tl!("Modified")).color(warn));
                    }
                    if ui.button(crate::tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });
    });
    if let Some(n) = create_name {
        create(app, &n);
    }
    if delete_clicked {
        delete(app);
    }
    if apply_clicked {
        apply(app);
    }
    if close {
        *open_flag = false;
    }
    if !*open_flag && app.wall_style_dlg.as_mut().is_some_and(|st| std::mem::take(&mut st.from_load)) {
        app.ui.dialog = Some("heatload".into());
    }
}
