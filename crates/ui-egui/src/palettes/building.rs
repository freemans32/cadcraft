//! The Tool Sets tabs for building objects: Architecture (wall styles to draw with, wall
//! editing) and HVAC (spaces, air terminals). Their content comes from the drawing (its wall styles), so they are drawn here
//! rather than from a fixed list of tools.

use std::collections::HashMap;

use cadcraft_color::Color;
use cadcraft_doc::{
    AccessoryKind, AhuKind, AirDirection, ComponentFunction, OpeningKind, OpeningStyle, PipeLeg, PipeService, ShutterKind, TerminalKind,
};
use egui::{Rect, Sense, Stroke, pos2, vec2};

use super::{hvachelp, thumbs};
use crate::CadApp;
use crate::theme::Tokens;

/// The building tabs, after Drafting and Modeling.
pub(super) const TABS: &[&str] = &["Architecture", "Furniture", "HVAC", "Plumbing", "Regulation", "Electricity", "Tools"];

/// Where the state of the sections travels while a tab is drawn, and whether the section being drawn is open.
pub(super) fn sections_id() -> egui::Id {
    egui::Id::NULL.with("palette_sections")
}

pub(super) fn open_id() -> egui::Id {
    egui::Id::NULL.with("palette_section_open")
}

/// The header of a section of the HVAC tab: a triangle and its title; clicked, it folds or opens the rows under it (the rows of a
/// closed section are not drawn: see [`row_tip`]). The state is kept as the Options say ([`crate::sections`]).
pub(super) fn header(ui: &mut egui::Ui, title: &str) {
    header_with(ui, title, None);
}

/// [`header`] with an "i" at the right that opens the help of the whole group.
pub(super) fn header_with(ui: &mut egui::Ui, title: &str, help: Option<&'static str>) {
    let t = Tokens::get();
    let key = format!("HVAC/{title}");
    let mut open = ui.data(|d| d.get_temp::<crate::sections::Sections>(sections_id())).is_none_or(|s| s.is_open(&key));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.get_temp_mut_or_default::<crate::sections::Sections>(sections_id()).set(&key, open));
    }
    ui.data_mut(|d| d.insert_temp(open_id(), open));
    let c = pos2(r.left() + 10.0, r.center().y);
    let arrow = if open {
        vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
    } else {
        vec![c + vec2(-2.0, -4.0), c + vec2(-2.0, 4.0), c + vec2(3.0, 0.0)]
    };
    let colour = if resp.hovered() { t.text } else { t.text_dim };
    ui.painter().add(egui::Shape::convex_polygon(arrow, colour, Stroke::NONE));
    ui.painter().text(
        pos2(r.left() + 22.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        crate::i18n::t(title),
        egui::FontId::proportional(12.5),
        t.text,
    );
    crate::icons::describe_control(ui, &resp, title, Some(open), false);
    if let Some(id) = help {
        let i = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(18.0, 18.0));
        let ir = ui.interact(i, resp.id.with("help"), Sense::click());
        let colour = if ir.hovered() { t.text } else { t.text_dim };
        ui.painter().circle_stroke(i.center(), 7.5, Stroke::new(1.0, colour));
        ui.painter().text(i.center(), egui::Align2::CENTER_CENTER, "i", egui::FontId::proportional(11.0), colour);
        crate::icons::describe_control(ui, &ir, "Help", None, false);
        if ir.clicked() {
            hvachelp::request(ui.ctx(), id);
        }
    }
}

pub(super) fn separator(ui: &mut egui::Ui) {
    let t = Tokens::get();
    let (sr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(sr.x_range().shrink(6.0), sr.center().y, Stroke::new(1.0, t.border));
}

/// A full-width button with a small picture drawn by `paint` on its left; true when clicked.
pub(super) fn row_button(ui: &mut egui::Ui, label: &str, selected: bool, paint: impl FnOnce(&egui::Painter, Rect)) -> bool {
    row_tip(ui, label, "", None, selected, paint)
}

/// [`row_button`] with a how-to shown when the pointer rests on it (empty: none).
pub(super) fn row_tip(
    ui: &mut egui::Ui,
    label: &str,
    tip: &str,
    help: Option<&'static str>,
    selected: bool,
    paint: impl FnOnce(&egui::Painter, Rect),
) -> bool {
    // The rows of a section that is folded are not drawn.
    if ui.data(|d| d.get_temp::<bool>(open_id())) == Some(false) {
        return false;
    }
    let t = Tokens::get();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let r = r.shrink2(vec2(6.0, 2.0));
    let p = ui.painter();
    if selected || resp.hovered() {
        p.rect_filled(r, 4.0, if selected { t.tab_active } else { t.chrome_dark });
    }
    paint(p, Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 8.0), vec2(30.0, 16.0)));
    // A name longer than its row is cut, and whole in the tooltip.
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), egui::FontId::proportional(12.0), t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - if help.is_some() { 70.0 } else { 48.0 });
    let text = p.layout_job(job);
    let tip = if tip.is_empty() && text.elided { label } else { tip };
    p.galley(pos2(r.left() + 44.0, r.center().y - text.size().y / 2.0), text, t.text);
    crate::icons::describe_control(ui, &resp, label, Some(selected), false);
    let clicked = resp.clicked();
    // The "i" at the right: the tool's help window.
    if let Some(id) = help {
        let i = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(18.0, 18.0));
        let ir = ui.interact(i, resp.id.with("help"), Sense::click());
        let p = ui.painter();
        p.circle_stroke(i.center(), 7.5, Stroke::new(1.0, if ir.hovered() { t.text } else { t.text_dim }));
        p.text(i.center(), egui::Align2::CENTER_CENTER, "i", egui::FontId::proportional(11.0), if ir.hovered() { t.text } else { t.text_dim });
        crate::icons::describe_control(ui, &ir, "Help", None, false);
        if ir.clicked() {
            hvachelp::request(ui.ctx(), id);
        }
        return if tip.is_empty() { clicked } else { resp.on_hover_text(tip).clicked() || clicked };
    }
    if tip.is_empty() { clicked } else { resp.on_hover_text(tip).clicked() || clicked }
}

/// The "i" at the right of a section's header, which opens the help `help`.
fn section_help(ui: &mut egui::Ui, header: &egui::Response, help: &'static str) {
    let t = Tokens::get();
    let i = Rect::from_center_size(pos2(ui.max_rect().right().min(ui.clip_rect().right()) - 14.0, header.rect.center().y), vec2(18.0, 18.0));
    let ir = ui.interact(i, header.id.with("help"), Sense::click());
    let colour = if ir.hovered() || ir.has_focus() { t.text } else { t.text_dim };
    ui.painter().circle_stroke(i.center(), 7.5, Stroke::new(1.0, colour));
    ui.painter().text(i.center(), egui::Align2::CENTER_CENTER, "i", egui::FontId::proportional(11.0), colour);
    crate::icons::describe_control(ui, &ir, "Help", None, false);
    if ir.clicked() {
        hvachelp::request(ui.ctx(), help);
    }
}

/// A wall style's components side by side, as wide as they are thick.
fn paint_style(p: &egui::Painter, r: Rect, st: &cadcraft_doc::WallStyle) {
    let total = st.thickness().max(1e-9);
    let mut x = r.left();
    for c in &st.components {
        let w = (c.thickness / total) as f32 * r.width();
        // A component with its own colour shows it; one on the layer's colour a shade for what
        // it does, so a wall's make-up reads at a glance.
        let fill = match c.color {
            Color::ByLayer | Color::ByBlock => match c.function {
                ComponentFunction::Structure => egui::Color32::from_rgb(176, 122, 98),
                ComponentFunction::Insulation => egui::Color32::from_rgb(233, 198, 74),
                ComponentFunction::Finish => egui::Color32::from_gray(225),
                ComponentFunction::Membrane => egui::Color32::from_rgb(91, 156, 255),
                ComponentFunction::AirGap => egui::Color32::from_gray(45),
            },
            other => {
                let rgb = other.resolve(Color::Index(8), Color::Index(8));
                egui::Color32::from_rgb(rgb.0, rgb.1, rgb.2)
            }
        };
        p.rect_filled(Rect::from_min_size(pos2(x, r.top()), vec2(w.max(1.0), r.height())), 0.0, fill);
        x += w;
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, egui::Color32::from_gray(40)), egui::StrokeKind::Inside);
}

/// The body of building tab `tab`.
pub(super) fn body(app: &mut CadApp, ui: &mut egui::Ui, tab: &str) {
    match tab {
        "Architecture" => architecture(app, ui),
        "HVAC" => hvac(app, ui),
        "Plumbing" => super::plumbing::body(app, ui),
        "Furniture" => super::furniture::body(app, ui),
        "Regulation" => super::regulation::body(app, ui),
        "Electricity" => super::electricity::body(app, ui),
        "Tools" => super::tools::body(app, ui),
        _ => {}
    }
}

/// A small picture of air terminal `kind` in `r`, as it is drawn in plan.
fn paint_terminal(p: &egui::Painter, r: Rect, kind: TerminalKind) {
    let t = Tokens::get();
    let s = Stroke::new(1.2, t.icon_accent);
    let c = r.center();
    let h = r.height() / 2.0;
    match kind {
        TerminalKind::SquareCeiling => {
            let q = Rect::from_center_size(c, vec2(2.0 * h, 2.0 * h));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            p.circle_stroke(c, h * 0.35, s);
            for corner in [q.left_top(), q.right_top(), q.left_bottom(), q.right_bottom()] {
                p.line_segment([c + (corner - c) * 0.4, corner], s);
            }
        }
        TerminalKind::Round => {
            p.circle_stroke(c, h, s);
            p.circle_stroke(c, h * 0.45, s);
        }
        TerminalKind::Rectangular => {
            let q = Rect::from_center_size(c, vec2(r.width(), h));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            for k in [-0.25f32, 0.0, 0.25] {
                p.line_segment([pos2(q.left() + 2.0, c.y + k * h), pos2(q.right() - 2.0, c.y + k * h)], s);
            }
        }
        TerminalKind::Linear => {
            let q = Rect::from_center_size(c, vec2(r.width(), h * 0.6));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            p.line_segment([pos2(q.left(), c.y), pos2(q.right(), c.y)], s);
        }
        TerminalKind::Louvre => {
            let q = Rect::from_center_size(c, vec2(2.0 * h, 1.4 * h));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            for k in [-0.5, 0.0, 0.5] {
                p.line_segment([pos2(q.left() + 3.0, c.y + k * q.height() * 0.8), pos2(q.right() - 3.0, c.y + k * q.height() * 0.8 - 2.0)], s);
            }
        }
        TerminalKind::Swirl => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * h, 2.0 * h)), 0.0, s, egui::StrokeKind::Inside);
            for k in 0..8u8 {
                let a = f32::from(k) * std::f32::consts::TAU / 8.0;
                p.line_segment([c + egui::Vec2::angled(a) * h * 0.3, c + egui::Vec2::angled(a + 0.4) * h * 0.85], s);
            }
        }
        TerminalKind::Transfer => {
            p.rect_stroke(Rect::from_center_size(c, vec2(r.width(), h * 0.4)), 0.0, s, egui::StrokeKind::Inside);
            for (x, y) in [(-0.2, -0.95), (0.2, 0.95)] {
                p.arrow(c + vec2(x * r.width(), 0.2 * h * f32::signum(y)), vec2(0.0, y * h * 0.75), s);
            }
        }
        TerminalKind::Extract => {
            p.circle_stroke(c, h, s);
            let d = h * 0.7;
            p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
            p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], s);
        }
    }
}

/// A space outline with lines for its label.
fn paint_space(p: &egui::Painter, r: Rect) {
    let t = Tokens::get();
    let s = Stroke::new(1.2, t.icon_accent);
    p.rect_stroke(r, 0.0, s, egui::StrokeKind::Inside);
    p.line_segment([pos2(r.left() + 6.0, r.center().y - 2.0), pos2(r.right() - 6.0, r.center().y - 2.0)], Stroke::new(1.0, t.icon));
    p.line_segment([pos2(r.left() + 9.0, r.center().y + 3.0), pos2(r.right() - 9.0, r.center().y + 3.0)], Stroke::new(1.0, t.icon));
}

/// The label of a direction named in a sizing report.
pub(crate) fn air_label(name: &str) -> &'static str {
    match name {
        "extract" => "Extract",
        "fresh" => "Fresh air",
        "exhaust" => "Exhaust air",
        _ => "Supply",
    }
}

/// What the Design Charts row says, in the HVAC and Architecture tabs.
const CHARTS_TIP: &str = "The tables and rules the sizing tools apply: refrigerant links, water pipes, drains, ducts.";

/// The first row of the HVAC tab: the design charts window (also in the Help menu).
/// The fan coils of the Equipment group: their label, the kind they are drawn as and the model they start with.
const FAN_COILS: [(&str, cadcraft_doc::EquipmentKind, &str); 4] = [
    ("Fan coil, cassette", cadcraft_doc::EquipmentKind::Cassette, "Fan coil cassette 600 2 pipes 3 kW"),
    ("Fan coil, ducted", cadcraft_doc::EquipmentKind::Ducted, "Fan coil ducted 2 pipes 3.5 kW"),
    ("Fan coil, ceiling unit", cadcraft_doc::EquipmentKind::CeilingUnit, "Fan coil ceiling 2 pipes 4 kW"),
    ("Fan coil, floor unit", cadcraft_doc::EquipmentKind::FloorUnit, "Fan coil floor 2 pipes 3 kW"),
];

/// A row of the Equipment group: clicked, it puts the model shown in the list at its right, and a model taken in the list is put too.
struct ModelRow {
    label: &'static str,
    kind: cadcraft_doc::EquipmentKind,
    /// The fan coils of the kind, not the units fed with refrigerant.
    water: bool,
    /// The model it starts with; empty for the first one of the kind.
    first: &'static str,
}

impl ModelRow {
    fn show(
        &self,
        ui: &mut egui::Ui,
        selected: bool,
        models: &dyn Fn() -> Vec<cadcraft_doc::EquipmentModel>,
        picks: &mut HashMap<&'static str, String>,
        paint: impl FnOnce(&egui::Painter, Rect),
    ) -> Option<(cadcraft_doc::EquipmentKind, String)> {
        // The rows of a section that is folded are not drawn.
        if ui.data(|d| d.get_temp::<bool>(open_id())) == Some(false) {
            return None;
        }
        let of_row = |all: &[cadcraft_doc::EquipmentModel]| {
            let mut of = cadcraft_doc::equipment_models_of(all, self.kind);
            of.retain(|m| m.water.is_some() == self.water);
            of
        };
        let now = picks.entry(self.label).or_insert_with(|| match self.first {
            "" => of_row(&cadcraft_doc::standard_equipment_models()).into_iter().next().map_or(String::new(), |m| m.name),
            first => first.to_string(),
        });
        let (whole, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        // In a narrow panel the name of the row comes first: of the list only the arrow is left, the model is in the tooltip.
        let narrow = whole.width() < 2.5 * MODEL_LIST_WIDTH;
        let (list_width, shown) = if narrow { (MODEL_ARROW_WIDTH, String::new()) } else { (MODEL_LIST_WIDTH, short_model(now)) };
        let split = whole.right() - list_width - 6.0;
        let child = |ui: &mut egui::Ui, part: &str, r: Rect| ui.new_child(egui::UiBuilder::new().id_salt((part, self.label)).max_rect(r));
        let name = crate::i18n::t(self.label);
        let mut left = child(ui, "equipment_row", whole.with_max_x(split));
        let mut taken = row_button(&mut left, name, selected, paint);
        let mut right = child(ui, "equipment_model", Rect::from_min_max(pos2(split, whole.top() + 4.0), whole.max - vec2(4.0, 0.0)));
        let list = egui::ComboBox::from_id_salt("model").width(list_width).truncate().selected_text(shown).show_ui(&mut right, |ui| {
            let of = of_row(&models());
            let short: Vec<String> = of.iter().map(|m| short_model(&m.name)).collect();
            for (m, s) in of.iter().zip(&short) {
                // Two models that would read the same keep their whole names.
                let whole = super::objects::model_label(&m.name);
                let text = if short.iter().filter(|x| *x == s).count() > 1 { &whole } else { s };
                if ui.selectable_label(m.name == *now, text).on_hover_text(&whole).clicked() {
                    now.clone_from(&m.name);
                    taken = true;
                }
            }
        });
        let (enabled, said) = (ui.is_enabled(), format!("{}, {name}", crate::i18n::t("Model")));
        list.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, &said));
        list.response.on_hover_text(super::objects::model_label(now));
        taken.then(|| (self.kind, now.clone()))
    }
}

/// The width of the list of models at the right of a row.
const MODEL_LIST_WIDTH: f32 = 92.0;
const MODEL_ARROW_WIDTH: f32 = 26.0;

/// A model of the library by its power alone, with "c" for a compact casing and "s" for a small one; what tells two families of a kind apart goes after it.
/// Any other model keeps its name.
fn short_model(name: &str) -> String {
    let words: Vec<&str> = name.split(' ').collect();
    let whole = || super::objects::model_label(name);
    let [.., power, unit @ ("kW" | "CV")] = words[..] else { return whole() };
    // Only the names of the library are cut: one kept in the drawing may say more.
    if power.parse::<f64>().is_err() || cadcraft_doc::model_name_with(name, str::to_string).is_none() {
        return whole();
    }
    let has = |w: &str| words.iter().any(|x| x.eq_ignore_ascii_case(w));
    let mut out = format!("{power} {unit}");
    for (word, mark) in [("compact", "c"), ("narrow", "s"), ("slim", "s"), ("high-pressure", "HP"), ("multi-split", "multi")] {
        if has(word) {
            out = format!("{out} {mark}");
        }
    }
    for (word, mark) in [("heat-pump", "rev."), ("freezer", "neg.")] {
        if has(word) {
            out = format!("{out} {}", crate::i18n::t(mark));
        }
    }
    if let Some(i) = words.iter().position(|w| *w == "l").filter(|i| *i > 0) {
        out = format!("{out} {} l", words[i - 1]);
    }
    if has("pipes") {
        out = format!("{out} {}T", if name.contains("4 pipes") { 4 } else { 2 });
    }
    out
}

/// The rows of the Equipment group: a row for each kind, then the distribution of indoor units.
fn equipment_rows(
    ui: &mut egui::Ui,
    current: cadcraft_doc::EquipmentKind,
    chosen: &mut Option<(cadcraft_doc::EquipmentKind, String)>,
    distribute: &mut Option<Spread>,
    own: &[(cadcraft_doc::EquipmentKind, String)],
    (models, picks): (&dyn Fn() -> Vec<cadcraft_doc::EquipmentModel>, &mut HashMap<&'static str, String>),
    import: &mut bool,
) {
    // The racks are in the Electricity tab, what heats a room in its own group.
    let heating = |k: cadcraft_doc::EquipmentKind| k.is_radiator() || k.is_heater() || k == cadcraft_doc::EquipmentKind::Manifold;
    for kind in cadcraft_doc::EquipmentKind::ALL.into_iter().filter(|k| !k.is_rack() && !heating(*k)) {
        let row = ModelRow { label: equipment_kind_label(kind), kind, water: false, first: "" };
        let taken = row.show(ui, kind == current, models, picks, |p, r| thumbs::paint_equipment(p, r, kind));
        *chosen = taken.or(chosen.take());
    }
    for (label, kind, first) in FAN_COILS {
        let taken = ModelRow { label, kind, water: true, first }.show(ui, false, models, picks, |p, r| thumbs::paint_fan_coil(p, r, kind));
        *chosen = taken.or(chosen.take());
    }
    header(ui, "Heating");
    for kind in cadcraft_doc::EquipmentKind::ALL.into_iter().filter(|k| heating(*k)) {
        if row_button(ui, crate::i18n::t(equipment_kind_label(kind)), kind == current, |p, r| thumbs::paint_equipment(p, r, kind)) {
            *chosen = Some((kind, String::new()));
        }
    }
    header(ui, "Equipment Tools");
    if row_tip(
        ui,
        crate::i18n::t("Import Equipment Catalogue..."),
        crate::i18n::t("Reads the CSV or Excel table of your supplier: each row becomes a model of the drawing."),
        Some("Import Equipment Catalogue"),
        false,
        thumbs::paint_quantities,
    ) {
        *import = true;
    }
    if !own.is_empty() {
        ui.menu_button(crate::tf!("My models ({n})", n = own.len()), |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (kind, name) in own {
                    if ui.button(name).on_hover_text(crate::i18n::t(equipment_kind_label(*kind))).clicked() {
                        *chosen = Some((*kind, name.clone()));
                        ui.close();
                    }
                }
            });
        });
    }
    if distribute_row(ui, "Distribute Units in a Space", "Spreads indoor units (cassettes, ducted, wall, ceiling or floor units) evenly in a space.")
    {
        *distribute = Some(Spread::Units);
    }
    for (label, show) in [("Show Equipment Sizes", true), ("Hide Equipment Sizes", false)] {
        if row_tip(
            ui,
            crate::i18n::t(label),
            crate::i18n::t("Writes (or takes off) the size beside every equipment of the drawing."),
            None,
            false,
            thumbs::paint_edit_pipe,
        ) {
            *distribute = Some(Spread::Sizes(show));
        }
    }
}

/// A row of the distribution tools: its tip, and the help window ("How the distribution works") that its "i" opens.
fn distribute_row(ui: &mut egui::Ui, label: &str, tip: &str) -> bool {
    row_tip(ui, crate::i18n::t(label), crate::i18n::t(tip), Some("Distribute in a Space"), false, thumbs::paint_distribute)
}

/// The Distribute option of AIRTERMINALADD (air terminals) or of EQUIPMENTADD (`units`: an indoor unit, the kind in use or else a cassette), then the
/// space and the count.
fn start_distribution(app: &mut CadApp, units: bool) {
    let last = &mut app.session.last_used.equipment;
    if units && last.kind.is_outdoor() {
        *last = cadcraft_engine::cmd::EquipmentLastUsed { kind: cadcraft_doc::EquipmentKind::Cassette, model: String::new() };
    }
    app.cmd.buffer.clear();
    app.start(if units { "equipmentadd" } else { "airterminaladd" });
    app.cmdline("Distribute");
}

fn charts_row(ui: &mut egui::Ui, start: &mut Option<&'static str>) {
    if row_tip(ui, crate::i18n::t("Design Charts"), crate::i18n::t(CHARTS_TIP), None, false, thumbs::paint_quantities) {
        *start = Some("ui.charts");
    }
}

/// What a row of the Equipment and Air Terminals groups that works on many objects does.
#[derive(Clone, Copy)]
enum Spread {
    /// Spreads air terminals in a space.
    Terminals,
    /// Spreads indoor units in a space.
    Units,
    /// Shows (or hides) the size written beside every equipment.
    Sizes(bool),
    /// Draws the pipes and ducts in the plan's colours or in those of NF X 08-100.
    Colours(cadcraft_doc::ColourConvention),
}

/// The two rows that choose the colours of the pipes and ducts; the one in use is selected.
fn colour_rows(ui: &mut egui::Ui, now: cadcraft_doc::ColourConvention, chosen: &mut Option<Spread>) {
    use cadcraft_doc::ColourConvention::{NfX08100, Plan};
    for (label, tip, c) in [
        (
            "Plan Colours",
            "The colours plans of the trades use: hot water red, chilled water blue, the supply and the extract air blue and pink.",
            Plan,
        ),
        (
            "NF X 08-100 Colours",
            "The colours of the French standard: water yellow-green with a band for its state (cold violet, hot orange-grey), air light blue, polluted air brown, refrigerants orange-yellow.",
            NfX08100,
        ),
    ] {
        if row_tip(ui, crate::i18n::t(label), crate::i18n::t(tip), None, now == c, thumbs::paint_edit_pipe) {
            *chosen = Some(Spread::Colours(c));
        }
    }
}

fn run_spread(app: &mut CadApp, action: Spread) {
    match action {
        Spread::Terminals => start_distribution(app, false),
        Spread::Units => start_distribution(app, true),
        Spread::Colours(c) => match app.run("colourconvention", serde_json::json!({ "convention": c.name() })) {
            Ok(r) => app.session.echo(crate::tf!("{layers} layer(s) and {pipes} pipe(s) redrawn.", layers = r["layers"], pipes = r["pipes"])),
            Err(e) => app.session.echo(e),
        },
        Spread::Sizes(show) => {
            if let Err(e) = app.run("equipmentsizedisplay", serde_json::json!({ "show": show })) {
                app.session.echo(e);
            }
        }
    }
}

fn hvac(app: &mut CadApp, ui: &mut egui::Ui) {
    let current = app.session.last_used.air_terminal.kind;
    let app_air = app.session.last_used.air_terminal.air;
    let app_convention = app.session.doc().map(|d| d.colour_convention()).unwrap_or_default();
    let mut outdoor: Option<AirDirection> = None;
    let mut start: Option<&'static str> = None;
    let mut terminal: Option<TerminalKind> = None;
    let mut distribute: Option<Spread> = None;
    let mut size = false;
    let sizing = app.session.doc().map(|d| d.duct_sizing).unwrap_or_default();
    let mut limits: Option<serde_json::Value> = None;
    let mut connect = false;
    let unit = app.session.last_used.ahu.kind;
    let mut chosen_unit: Option<AhuKind> = None;
    let accessory = app.session.last_used.accessory.kind;
    let mut chosen_accessory: Option<AccessoryKind> = None;
    let equipment = app.session.last_used.equipment.kind;
    let mut chosen_equipment: Option<(cadcraft_doc::EquipmentKind, String)> = None;
    let own_models: Vec<_> = app.session.doc().map(|d| d.equipment_models.iter().map(|m| (m.kind, m.name.clone())).collect()).unwrap_or_default();
    let mut picks = std::mem::take(&mut app.equipment_picks);
    // A model of another drawing is not in this one.
    picks.retain(|_, m| cadcraft_doc::model_name_with(m, str::to_string).is_some() || own_models.iter().any(|(_, own)| own == m));
    let mut import_catalogue = false;
    let pipe_now = (app.session.last_used.pipe.service, app.session.last_used.pipe.leg);
    let mut chosen_pipe: Option<(PipeService, PipeLeg)> = None;
    let mut material = app.session.last_used.pipe.material;
    let part_now = app.session.last_used.part.model.clone();
    let mut chosen_part: Option<&'static str> = None;
    let mut size_pipes = false;
    let mut name_networks = false;
    let mut check_refrigerant = false;
    let sections = std::mem::take(&mut app.ui.sections);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.data_mut(|d| {
            d.insert_temp(sections_id(), sections);
            d.insert_temp(open_id(), true);
        });
        charts_row(ui, &mut start);
        header(ui, "Spaces");
        if row_button(ui, crate::i18n::t("Space"), false, paint_space) {
            start = Some("spaceadd");
        }
        if row_button(ui, crate::i18n::t("Edit Space"), false, thumbs::paint_edit_space) {
            start = Some("spaceedit");
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Air Terminals");
        for (kind, label) in [
            (TerminalKind::SquareCeiling, "Square ceiling diffuser"),
            (TerminalKind::Round, "Round diffuser"),
            (TerminalKind::Rectangular, "Rectangular grille"),
            (TerminalKind::Linear, "Slot diffuser"),
            (TerminalKind::Swirl, "Swirl diffuser"),
            (TerminalKind::Extract, "Extract valve"),
            (TerminalKind::Transfer, "Transfer grille"),
        ] {
            if row_button(ui, crate::i18n::t(label), kind == current, |p, r| paint_terminal(p, r, kind)) {
                terminal = Some(kind);
            }
        }
        for (air, label) in [(AirDirection::Fresh, "Fresh air louvre"), (AirDirection::Exhaust, "Exhaust louvre")] {
            if row_button(ui, crate::i18n::t(label), current == TerminalKind::Louvre && app_air == air, |p, r| {
                paint_terminal(p, r, TerminalKind::Louvre)
            }) {
                outdoor = Some(air);
            }
        }
        if distribute_row(ui, "Distribute in a Space", "Spreads air terminals evenly in a space, each with its share of the space's flow.") {
            distribute = Some(Spread::Terminals);
        }
        if row_button(ui, crate::i18n::t("Edit Air Terminal"), false, thumbs::paint_edit_terminal) {
            start = Some("airterminaledit");
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Ducts");
        for (kind, label) in [
            (AhuKind::DoubleFlow, "Double-flow unit, horizontal"),
            (AhuKind::SupplyUnit, "Supply unit"),
            (AhuKind::ExtractUnit, "Extract unit"),
            (AhuKind::VmcBox, "Ventilation box"),
            (AhuKind::StackedDoubleFlow, "Double-flow unit, vertical"),
            (AhuKind::RoofFan, "Roof extract fan"),
            (AhuKind::DuctFan, "Duct fan"),
        ] {
            if row_button(ui, crate::i18n::t(label), kind == unit, |p, r| thumbs::paint_ahu(p, r, kind)) {
                chosen_unit = Some(kind);
            }
        }
        // In the order they are drawn: the riser, the ducts, the height zones, then terminals are connected, ducts sized and crossings settled.
        if row_tip(ui, crate::i18n::t("Duct Riser"), crate::i18n::t("Draw the outline of the shaft where the air goes up or down. Type the flow that comes from the other floors on it; sizing gives it its section."), Some("Duct Riser"), false, thumbs::paint_riser) {
            start = Some("riseradd");
        }
        if row_tip(ui, crate::i18n::t("Duct"), crate::i18n::t("Click the points of a run (one duct per segment), seen from above. Leave the direction on auto: sizing finds supply or extract from the terminals the run reaches."), Some("Duct"), false, thumbs::paint_duct) {
            start = Some("ductadd");
        }
        start = laying_rows(ui).or(start);
        if row_tip(ui, crate::i18n::t("Connect Terminals"), crate::i18n::t("Draws a flexible duct from each terminal that no duct reaches to the nearest duct (3 m at most)."), Some("Connect Terminals"), false, thumbs::paint_connect) {
            connect = true;
        }
        if row_tip(ui, crate::i18n::t("Size Ducts"), crate::i18n::t("Sizes every network from its terminals (flows, section, velocity) and writes the result on the ducts. Run it again after any change."), Some("Size Ducts"), false, thumbs::paint_size) {
            size = true;
        }
        limits = super::ductsizes::choices(ui, &sizing);
        if row_tip(ui, crate::i18n::t("Duct Crossing"), crate::i18n::t("Click two ducts that cross: one passes under or over the other, drawn broken or with four 45° elbows."), Some("Duct Crossing"), false, thumbs::paint_crossing) {
            start = Some("ductcross");
        }
        if row_tip(ui, crate::i18n::t("Supports"), crate::i18n::t("Select the ducts, the pipes or the cable trays, then Enter: they are given supports (a trapeze, a clamp on a rod, a wall bracket or an H frame on two feet) every so far. They follow the run and are counted in the quantities."), Some("Supports"), false, thumbs::paint_supports) {
            start = Some("supports");
        }
        if let Some(cmd) = stand_row(ui).or(iso_row(ui)) {
            start = Some(cmd);
        }
        if row_tip(ui, crate::i18n::t("Fabrication Pieces"), crate::i18n::t("Select ducts, or press Enter for all: each run gets a mark and its lengths, elbows and reducers a number, written on the plan and listed for the workshop."), Some("Fabrication Pieces"), false, thumbs::paint_pieces) {
            start = Some("ductpieces");
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Duct Accessories");
        for (kind, label) in [
            (AccessoryKind::Damper, "Damper"),
            (AccessoryKind::MotorDamper, "Motorised damper"),
            (AccessoryKind::VavBox, "Variable air volume box"),
            (AccessoryKind::ConstantFlow, "Constant flow module"),
            (AccessoryKind::FireDamper, "Fire damper"),
            (AccessoryKind::Silencer, "Silencer"),
            (AccessoryKind::FlexConnector, "Flexible connector"),
            (AccessoryKind::Hood, "Covered outlet"),
        ] {
            if row_button(ui, crate::i18n::t(label), kind == accessory, |p, r| thumbs::paint_accessory(p, r, kind)) {
                chosen_accessory = Some(kind);
            }
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Equipment");
        let models = || app.session.doc().map(|d| d.available_equipment_models()).unwrap_or_default();
        equipment_rows(ui, equipment, &mut chosen_equipment, &mut distribute, &own_models, (&models, &mut picks), &mut import_catalogue);
        ui.add_space(6.0);
        separator(ui);
        header_with(ui, "Piping", Some("Piping"));
        super::pipesizes::material_choice(ui, &mut material);
        for &(label, service, leg) in PIPES {
            let selected = pipe_now.0 == service && (!service.has_legs() || pipe_now.1 == leg);
            if row_button(ui, crate::i18n::t(label), selected, |p, r| thumbs::paint_pipe(p, r, service, leg)) {
                chosen_pipe = Some((service, leg));
            }
        }
        if row_tip(
            ui,
            crate::i18n::t("Pipe Riser"),
            crate::i18n::t("The shaft where the pipes of a floor go up or down, with the pipes it holds (chilled water, hot water, change-over, condensate, refrigerant links). The pipes of the floor that end in the shaft, or start in it, are read through it."),
            Some("Pipe Riser"),
            false,
            thumbs::paint_pipe_riser,
        ) {
            start = Some("piperiseradd");
        }
        if row_button(ui, crate::i18n::t("Edit Pipe Riser"), false, thumbs::paint_edit_pipe_riser) {
            start = Some("piperiseredit");
        }
        if row_button(ui, crate::i18n::t("Edit Pipe"), false, thumbs::paint_edit_pipe) {
            start = Some("pipeedit");
        }
        if row_tip(
            ui,
            crate::i18n::t("Air-conditioning trunking"),
            crate::i18n::t("Trunking along a wall for the refrigerant links (80×60…): its elbows, tees and end caps are drawn by themselves, a coupler every 2 m. Vertical: a length rising or dropping at the last point."),
            Some("Trunking"),
            false,
            thumbs::paint_trunking,
        ) {
            use_trunking(&mut app.session.last_used.trunking, cadcraft_doc::TrunkingUsage::Clim);
            start = Some("trunkingadd");
        }
        if row_tip(
            ui,
            crate::i18n::t("Size Pipes"),
            crate::i18n::t("Mark the run that starts at the source of each network, type the load (kW; l/h for a drain) at the free ends, then size: the flow comes from the load, the size from the flow."),
            Some("Size Pipes"),
            false,
            thumbs::paint_size_pipes,
        ) {
            size_pipes = true;
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Pipe Networks");
        colour_rows(ui, app_convention, &mut distribute);
        if row_tip(
            ui,
            crate::i18n::t("Name Networks"),
            crate::i18n::t("Names every pipe network that has no name (CHW1, HW1, COND1…) and gives each its own colour, so that two networks of the same service can be told apart on the plan. A name typed on a pipe in Properties is the name of its whole network."),
            Some("Name Networks"),
            false,
            thumbs::paint_name_networks,
        ) {
            name_networks = true;
        }
        if row_tip(
            ui,
            crate::i18n::t("Network Legend"),
            crate::i18n::t("Puts a legend on the plan: a row for each network, in its colour and line type, with its name, its pipes and their length. It is redrawn when a network is named, renamed or restyled."),
            Some("Network Legend"),
            false,
            thumbs::paint_network_legend,
        ) {
            start = Some("networklegend");
        }
        ui.add_space(6.0);
        separator(ui);
        parts_section(ui, &part_now, &mut chosen_part, &mut start, &mut check_refrigerant);
        ui.add_space(6.0);
        separator(ui);
        tool_sections(ui, &mut start);
    });
    // The state of the sections goes back to the preferences, and the rows of the next tab are drawn.
    app.session.last_used.pipe.material = material;
    app.ui.sections = ui
        .data_mut(|d| {
            d.insert_temp(open_id(), true);
            d.remove_temp::<crate::sections::Sections>(sections_id())
        })
        .unwrap_or_default();
    if !super::toolwindow::show_asked(app, ui.ctx()) {
        hvachelp::show(ui.ctx());
    }
    app.equipment_picks = picks;
    if let Some(kind) = terminal {
        // The type clicked becomes AIRTERMINALADD's, at the smallest size for the flow.
        let last = &mut app.session.last_used.air_terminal;
        (last.kind, last.kind_chosen) = (kind, true);
        last.model.clear();
        last.air = if kind == TerminalKind::Extract { AirDirection::Extract } else { AirDirection::Supply };
        app.cmd.buffer.clear();
        app.start("airterminaladd");
    } else if let Some(air) = outdoor {
        // A louvre on the outside: fresh air comes in through it, exhaust air goes out.
        let last = &mut app.session.last_used.air_terminal;
        (last.kind, last.kind_chosen, last.air) = (TerminalKind::Louvre, true, air);
        last.model.clear();
        app.cmd.buffer.clear();
        app.start("airterminaladd");
    } else if let Some(action) = distribute {
        run_spread(app, action);
    } else if let Some(kind) = chosen_unit {
        // The type clicked becomes AHUADD's, then it starts with it.
        app.session.last_used.ahu.kind = kind;
        (app.session.last_used.ahu.size, app.session.last_used.ahu.flow_m3h) = (None, None);
        app.cmd.buffer.clear();
        app.start("ahuadd");
    } else if let Some((service, leg)) = chosen_pipe {
        // The service clicked becomes PIPEADD's, at its own size, then it starts with it.
        let last = &mut app.session.last_used.pipe;
        (last.service, last.leg, last.dn_mm) = (service, leg, None);
        app.cmd.buffer.clear();
        app.start("pipeadd");
    } else if let Some(name) = chosen_part {
        // The part clicked becomes PIPEPARTADD's model, then it starts with it.
        app.session.last_used.part.model = name.to_string();
        app.cmd.buffer.clear();
        app.start("pipepartadd");
    } else if let Some((kind, model)) = chosen_equipment {
        // The kind clicked becomes EQUIPMENTADD's, at its first model or the fan coil named, then it starts with it.
        app.session.last_used.equipment = cadcraft_engine::cmd::EquipmentLastUsed { kind, model };
        app.cmd.buffer.clear();
        app.start("equipmentadd");
    } else if import_catalogue {
        crate::cataloguedlg::open(app);
    } else if let Some(kind) = chosen_accessory {
        // The type clicked becomes DUCTACCESSORYADD's, then it starts with it.
        app.session.last_used.accessory.kind = kind;
        app.cmd.buffer.clear();
        app.start("ductaccessoryadd");
    } else if connect {
        // DUCTCONNECT asks nothing: it runs at once and says what it did.
        match app.run("ductconnect", serde_json::json!({})) {
            Ok(r) => {
                let n = r["created"].as_array().map_or(0, Vec::len);
                app.session.echo(crate::tf!("Terminals connected: {n}", n = n));
                for k in r["skipped"].as_array().into_iter().flatten() {
                    app.session.echo(format!("{}: {}", k["terminal"].as_str().unwrap_or(""), k["reason"].as_str().unwrap_or("")));
                }
            }
            Err(e) => app.session.echo(e.to_string()),
        }
    } else if check_refrigerant {
        // REFRIGERANTCHECK asks nothing: it runs at once and says what it found.
        match app.run("refrigerantcheck", serde_json::json!({})) {
            Ok(r) => echo_refrigerant(app, &r),
            Err(e) => app.session.echo(e.to_string()),
        }
    } else if name_networks {
        // PIPENETWORK asks nothing: it runs at once and says the networks it found.
        match app.run("pipenetwork", serde_json::json!({})) {
            Ok(r) => echo_networks(app, &r),
            Err(e) => app.session.echo(e.to_string()),
        }
    } else if size_pipes {
        super::pipesizes::run(app);
    } else if let Some(mut limits) = limits {
        limits["settingsOnly"] = serde_json::json!(true);
        if let Err(e) = app.run("ductsize", limits) {
            app.session.echo(e.to_string());
        }
    } else if size {
        // DUCTSIZE asks nothing: it runs at once and says what it did.
        match app.run("ductsize", serde_json::json!({})) {
            Ok(r) => {
                for net in r["networks"].as_array().into_iter().flatten() {
                    let (flow, pa) = (net["totalFlow"].as_f64().unwrap_or(0.0), net["requiredPressure"].as_f64().unwrap_or(0.0));
                    let air = crate::i18n::t(air_label(net["air"].as_str().unwrap_or("")));
                    app.session.echo(crate::tf!(
                        "Ducts sized, {air}: {flow} m³/h, {pa} Pa",
                        air = air,
                        flow = format!("{flow:.0}"),
                        pa = format!("{pa:.0}")
                    ));
                    for w in net["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
                        app.session.echo(w.to_string());
                    }
                }
                app.session.echo(crate::tf!(
                    "Ducts reached from a unit: {reached} of {ducts}",
                    reached = r["reached"].as_u64().unwrap_or(0),
                    ducts = r["ducts"].as_u64().unwrap_or(0)
                ));
                for b in r["balance"].as_array().into_iter().flatten() {
                    app.session.echo(crate::tf!(
                        "Unbalanced unit: {a} {fa} m³/h against {b} {fb} m³/h",
                        a = crate::i18n::t(air_label(b["left"].as_str().unwrap_or(""))),
                        fa = format!("{:.0}", b["leftFlow"].as_f64().unwrap_or(0.0)),
                        b = crate::i18n::t(air_label(b["right"].as_str().unwrap_or(""))),
                        fb = format!("{:.0}", b["rightFlow"].as_f64().unwrap_or(0.0))
                    ));
                }
                for sp in r["spaces"].as_array().into_iter().flatten() {
                    app.session.echo(crate::tf!(
                        "{name} ({air}): the terminals carry {supplied} m³/h, the space needs {needed} m³/h",
                        name = sp["space"].as_str().unwrap_or(""),
                        air = if sp["air"] == "extract" { crate::i18n::t("Extract") } else { crate::i18n::t("Supply") },
                        supplied = format!("{:.0}", sp["supplied"].as_f64().unwrap_or(0.0)),
                        needed = format!("{:.0}", sp["needed"].as_f64().unwrap_or(0.0))
                    ));
                }
            }
            Err(e) => app.session.echo(e.to_string()),
        }
    } else if let Some(cmd) = start {
        app.cmd.buffer.clear();
        app.start(cmd);
    }
}

/// An opening the Architecture tab offers: its label, kind, drawing style, and width, height and sill, mm.
type Preset = (&'static str, OpeningKind, OpeningStyle, (f64, f64, f64));

const DOORS: &[Preset] = &[
    ("Single door", OpeningKind::Door, OpeningStyle::Standard, (900.0, 2100.0, 0.0)),
    ("Double door", OpeningKind::DoubleDoor, OpeningStyle::Standard, (1400.0, 2100.0, 0.0)),
    ("Exterior single door", OpeningKind::Door, OpeningStyle::Standard, (1000.0, 2100.0, 0.0)),
    ("Exterior double door", OpeningKind::DoubleDoor, OpeningStyle::Standard, (1800.0, 2100.0, 0.0)),
    ("Door-window block", OpeningKind::DoubleDoor, OpeningStyle::Standard, (1800.0, 2200.0, 0.0)),
    ("Sliding door", OpeningKind::Door, OpeningStyle::Sliding, (1800.0, 2100.0, 0.0)),
    ("Exterior sliding double door", OpeningKind::DoubleDoor, OpeningStyle::Sliding, (2400.0, 2100.0, 0.0)),
    ("Pocket sliding door", OpeningKind::Door, OpeningStyle::Pocket, (900.0, 2100.0, 0.0)),
    ("Folding single door", OpeningKind::Door, OpeningStyle::Folding, (800.0, 2100.0, 0.0)),
    ("Folding double door", OpeningKind::DoubleDoor, OpeningStyle::Folding, (1600.0, 2100.0, 0.0)),
    ("Pass-through (rectangle)", OpeningKind::Bay, OpeningStyle::Standard, (1000.0, 2100.0, 0.0)),
    ("Elevator door (centre)", OpeningKind::Door, OpeningStyle::CentreParting, (1100.0, 2100.0, 0.0)),
    ("Elevator door (side)", OpeningKind::Door, OpeningStyle::Sliding, (1100.0, 2100.0, 0.0)),
    ("Revolving door", OpeningKind::Door, OpeningStyle::Revolving, (2000.0, 2200.0, 0.0)),
    ("Sliding door on the wall", OpeningKind::Door, OpeningStyle::SurfaceSliding, (900.0, 2100.0, 0.0)),
    ("Door swinging both ways", OpeningKind::Door, OpeningStyle::SwingBoth, (900.0, 2100.0, 0.0)),
    ("Strip curtain", OpeningKind::Door, OpeningStyle::Strip, (1200.0, 2200.0, 0.0)),
];

/// The insulated doors of cold rooms, with the thickness of their leaf, mm.
const COLD_DOORS: &[(Preset, Option<f64>)] = &[
    (("Cold room door, hinged", OpeningKind::Door, OpeningStyle::Standard, (900.0, 2000.0, 0.0)), Some(80.0)),
    (("Cold room double door", OpeningKind::DoubleDoor, OpeningStyle::Standard, (1600.0, 2200.0, 0.0)), Some(80.0)),
    (("Cold room door, sliding", OpeningKind::Door, OpeningStyle::SurfaceSliding, (1200.0, 2200.0, 0.0)), Some(100.0)),
    (("Cold room door, sectional", OpeningKind::Door, OpeningStyle::Sectional, (2400.0, 2600.0, 0.0)), Some(80.0)),
    (("Service door swinging both ways", OpeningKind::DoubleDoor, OpeningStyle::SwingBoth, (1400.0, 2100.0, 0.0)), Some(40.0)),
    (("Fast rolling door", OpeningKind::Door, OpeningStyle::Roller, (2000.0, 2500.0, 0.0)), None),
    (("Cold room strip curtain", OpeningKind::Door, OpeningStyle::Strip, (1000.0, 2000.0, 0.0)), None),
];

const GARAGE_DOORS: &[Preset] = &[
    ("Garage door, tilting out", OpeningKind::Door, OpeningStyle::Tilting, (2400.0, 2000.0, 0.0)),
    ("Garage door, tilting inside", OpeningKind::Door, OpeningStyle::TiltingFlush, (2400.0, 2000.0, 0.0)),
    ("Garage door, sectional", OpeningKind::Door, OpeningStyle::Sectional, (2400.0, 2000.0, 0.0)),
    ("Garage door, side sectional", OpeningKind::Door, OpeningStyle::SectionalSide, (2400.0, 2000.0, 0.0)),
    ("Garage door, rolling", OpeningKind::Door, OpeningStyle::Roller, (2500.0, 2250.0, 0.0)),
    ("Garage door, sliding", OpeningKind::Door, OpeningStyle::SurfaceSliding, (2400.0, 2100.0, 0.0)),
    ("Garage double doors", OpeningKind::DoubleDoor, OpeningStyle::Standard, (2400.0, 2100.0, 0.0)),
];

const WINDOWS: &[Preset] = &[
    ("Window", OpeningKind::Window, OpeningStyle::Standard, (1200.0, 1200.0, 900.0)),
    ("Wide window", OpeningKind::Window, OpeningStyle::Standard, (2400.0, 1200.0, 900.0)),
    ("Casement window, 1 leaf", OpeningKind::Window, OpeningStyle::Casement, (700.0, 1200.0, 900.0)),
    ("Casement window, 2 leaves", OpeningKind::Window, OpeningStyle::DoubleCasement, (1200.0, 1200.0, 900.0)),
    ("French window, 1 leaf", OpeningKind::Window, OpeningStyle::Casement, (800.0, 2150.0, 0.0)),
    ("French window, 2 leaves", OpeningKind::Window, OpeningStyle::DoubleCasement, (1200.0, 2150.0, 0.0)),
    ("Sliding window", OpeningKind::Window, OpeningStyle::Sliding, (1500.0, 1200.0, 900.0)),
    ("Fixed window", OpeningKind::Window, OpeningStyle::Fixed, (1000.0, 1200.0, 900.0)),
    ("Roof window", OpeningKind::Window, OpeningStyle::Skylight, (780.0, 980.0, 0.0)),
];

fn architecture(app: &mut CadApp, ui: &mut egui::Ui) {
    let styles = app.session.doc().map(|d| d.available_wall_styles()).unwrap_or_default();
    let current = app.session.last_used.wall_style.clone();
    let mut draw: Option<String> = None;
    let mut start: Option<&'static str> = None;
    let mut cleanup = false;
    let mut cleanup_structure = false;
    let mut takeoff_structure = false;
    let mut design_start: Option<&'static str> = None;
    let last = app.session.last_used.opening.clone();
    let mut chosen: Option<(Preset, Option<f64>)> = None;
    let mut shutter_chosen: Option<Option<ShutterKind>> = None;
    let mut sections = std::mem::take(&mut app.ui.sections);
    let (levels, level_now, level_others) =
        app.session.doc().map(|d| (d.levels().to_vec(), d.level_view.current.clone(), d.level_view.others)).unwrap_or_default();
    let mut level_action: Option<LevelAction> = None;
    if let Ok(d) = app.session.doc() {
        super::lengths::follow(ui, d);
    }
    let app_slab_kind = app.session.last_used.slab.kind;
    let mut slab_chosen: Option<cadcraft_doc::SlabKind> = None;
    // The section new columns and beams take, and the one chosen in the Structure group this frame.
    let struct_section = app.session.last_used.structure.section.clone();
    let mut struct_chosen: Option<String> = None;
    let mut struct_start: Option<&'static str> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        // A section opens or folds as the Options say and the user left it ([`crate::sections`]); a click on its header changes it.
        let mut section = |ui: &mut egui::Ui, title: &str, first: bool, body: &mut dyn FnMut(&mut egui::Ui)| {
            let key = format!("Architecture/{title}");
            let open = sections.is_open_or(&key, first);
            let shown = egui::CollapsingHeader::new(crate::i18n::t(title)).id_salt(title).open(Some(open)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                body(ui);
            });
            if shown.header_response.clicked() {
                sections.set(&key, !open);
            }
            if title == "Shutters" {
                section_help(ui, &shown.header_response, "Shutters");
            }
        };
        section(ui, "Levels", true, &mut |ui| level_action = levels_group(ui, &levels, &level_now, level_others));
        section(ui, "Walls", true, &mut |ui| {
            for (i, st) in styles.iter().enumerate() {
                let selected = st.name.eq_ignore_ascii_case(&current) || (current.is_empty() && i == 0);
                if row_button(ui, crate::i18n::t(&st.name), selected, |p, r| paint_style(p, r, st)) {
                    draw = Some(st.name.clone());
                }
            }
        });
        let plain = |list: &[Preset]| list.iter().map(|&p| (p, None)).collect::<Vec<_>>();
        for (title, list, open) in [
            ("Doors", plain(DOORS), true),
            ("Cold room doors", COLD_DOORS.to_vec(), false),
            ("Garage doors", plain(GARAGE_DOORS), false),
            ("Windows", plain(WINDOWS), true),
        ] {
            section(ui, title, open, &mut |ui| {
                for &(preset, leaf) in &list {
                    let (label, kind, style, size) = preset;
                    let selected =
                        last.kind == kind && last.style == style && last.leaf == leaf && last.size.unwrap_or_else(|| kind.default_size_mm()) == size;
                    if row_button(ui, crate::i18n::t(label), selected, |p, r| thumbs::paint_opening(p, r, kind, style, size, None)) {
                        chosen = Some((preset, leaf));
                    }
                }
            });
        }
        // A shutter goes to the windows selected, or to those placed next.
        section(ui, "Shutters", false, &mut |ui| {
            for shutter in ShutterKind::ALL.into_iter().map(Some).chain([None]) {
                let label = crate::i18n::t(shutter.map_or("No shutter", ShutterKind::label));
                let paint =
                    |p: &egui::Painter, r| thumbs::paint_opening(p, r, OpeningKind::Window, OpeningStyle::Standard, (1200.0, 1200.0, 900.0), shutter);
                if row_button(ui, label, shutter.is_some() && last.shutter == shutter, paint) {
                    shutter_chosen = Some(shutter);
                }
            }
        });
        section(ui, "Slabs", true, &mut |ui| {
            let last = app_slab_kind;
            for (label, kind) in SLABS {
                if row_button(ui, crate::i18n::t(label), last == *kind, |p, r| thumbs::paint_slab(p, r, *kind)) {
                    slab_chosen = Some(*kind);
                }
            }
        });
        section(ui, "Design", true, &mut |ui| {
            for (label, cmd, paint) in [
                ("Ceiling", "ceilingadd", thumbs::paint_ceiling_grid as fn(&egui::Painter, Rect)),
                ("Ceiling Casing", "ceilingcasing", thumbs::paint_ceiling_casing),
                ("Ceiling Hatch", "ceilinghatch", thumbs::paint_ceiling_hatch),
                ("Stair", "stairadd", thumbs::paint_stair),
                ("Lift", "elevatoradd", thumbs::paint_lift),
                ("Railing", "railadd", thumbs::paint_railing),
                ("Railing Opening", "railopening", thumbs::paint_railing_opening),
                ("Crossover", "crossoveradd", thumbs::paint_crossover),
                ("Walkway", "walkwayadd", thumbs::paint_walkway),
                ("Platform", "platformadd", thumbs::paint_platform),
                ("Walkway Access", "walkwayaccess", thumbs::paint_walkway_access),
                ("Title Block", "titleblockadd", thumbs::paint_title_block),
                ("Curtain Wall", "curtainadd", thumbs::paint_curtain_wall),
                ("Fence", "fenceadd", thumbs::paint_fence),
                ("Entrance Gate", "gateadd", thumbs::paint_gate),
                ("Pergola", "pergolaadd", thumbs::paint_pergola),
                ("Roof", "roofadd", thumbs::paint_roof),
                ("Soffit", "soffitadd", thumbs::paint_soffit),
                ("Roof Frame", "roofframeadd", thumbs::paint_roof_frame),
                ("Photovoltaic Field", "pvadd", thumbs::paint_pv),
                ("Fill with Photovoltaic Modules", "pvfill", thumbs::paint_pv),
                ("Photovoltaic String", "pvstring", thumbs::paint_pv),
                ("Check Photovoltaic Strings", "pvcheck", thumbs::paint_pv),
                ("Building Section", "sectionadd", thumbs::paint_building_section),
            ] {
                if row_tip(ui, crate::i18n::t(label), "", Some(label), false, paint) {
                    design_start = Some(cmd);
                }
            }
        });
        section(ui, "Structure", true, &mut |ui| {
            if let Some(chosen) = section_picker(ui, &struct_section) {
                struct_chosen = Some(chosen);
            }
            if row_tip(ui, crate::i18n::t("Column"), "", Some("Column"), false, thumbs::paint_column) {
                struct_start = Some("columnadd");
            }
            if row_tip(ui, crate::i18n::t("Beam"), "", Some("Beam"), false, thumbs::paint_beam) {
                struct_start = Some("beamadd");
            }
            if row_tip(ui, crate::i18n::t("Edit Structure"), "", Some("Edit Structure"), false, thumbs::paint_edit_structure) {
                struct_start = Some("structedit");
            }
            if row_tip(ui, crate::i18n::t("Structure Joints"), "", Some("Structure Joints"), false, thumbs::paint_junctions) {
                cleanup_structure = true;
            }
            if row_tip(ui, crate::i18n::t("Structure Takeoff"), "", Some("Structure Takeoff"), false, thumbs::paint_struct_takeoff) {
                takeoff_structure = true;
            }
        });
        section(ui, "Tools", true, &mut |ui| {
            if row_tip(ui, crate::i18n::t("Corner Window"), "", Some("Corner Window"), false, thumbs::paint_corner_window) {
                start = Some("cornerwindow");
            }
            if row_button(ui, crate::i18n::t("Edit Slab"), false, thumbs::paint_edit_slab) {
                start = Some("slabedit");
            }
            if row_tip(ui, crate::i18n::t("Slab Opening"), "", Some("Slab Opening"), false, thumbs::paint_slab_opening) {
                start = Some("slabhole");
            }
            if row_tip(ui, crate::i18n::t("Wall Elevation"), "", Some("Wall Elevation"), false, thumbs::paint_elevation) {
                start = Some("wallelevation");
            }
            if row_tip(ui, crate::i18n::t("Convert to Openings"), "", Some("Convert to Openings"), false, thumbs::paint_convert) {
                start = Some("openingconvert");
            }
            if row_button(ui, crate::i18n::t("Edit Wall"), false, thumbs::paint_edit_wall) {
                start = Some("walledit");
            }
            if row_button(ui, crate::i18n::t("Wall Styles"), false, thumbs::paint_wall_styles) {
                start = Some("wallstyleedit");
            }
            if row_tip(ui, crate::i18n::t("Slab Styles"), "", Some("Slab Styles"), false, thumbs::paint_wall_styles) {
                start = Some("slabstyleedit");
            }
            if row_tip(ui, crate::i18n::t("Wall Junctions"), "", Some("Wall Junctions"), false, thumbs::paint_junctions) {
                cleanup = true;
            }
        });
    });
    app.ui.sections = sections;
    // Some tools have a window of their own.
    if !super::toolwindow::show_asked(app, ui.ctx()) {
        hvachelp::show(ui.ctx());
    }
    if let Some(a) = level_action {
        let (cmd, params) = a.command();
        match app.run(cmd, params) {
            Ok(_) => {}
            Err(e) => app.session.echo(e.to_string()),
        }
    }
    if let Some(sec) = struct_chosen {
        app.session.last_used.structure.section = sec;
    }
    if cleanup_structure {
        // STRUCTCLEANUP asks nothing: it cuts the beams at once and says how many.
        match app.run("structcleanup", serde_json::json!({})) {
            Ok(r) => {
                let n = r["regenerated"].as_u64().unwrap_or(0);
                app.session.echo(crate::tf!("Beams cut: {n} redrawn", n = n));
            }
            Err(e) => app.session.echo(e.to_string()),
        }
    }
    if takeoff_structure {
        // STRUCTTAKEOFF asks nothing: it adds up the steel and the slabs and says what it found.
        match app.run("structtakeoff", serde_json::json!({})) {
            Ok(r) => {
                let count = |k: &str| r[k].as_array().map_or(0, |v| v.iter().filter_map(|q| q["count"].as_u64()).sum::<u64>());
                app.session.echo(crate::tf!(
                    "Structure: {c} columns, {b} beams, {kg} kg of steel; {s} slabs, {a} m², {v} m³",
                    c = count("columns"),
                    b = count("beams"),
                    kg = format!("{:.0}", r["steelKg"].as_f64().unwrap_or(0.0)),
                    s = count("slabs"),
                    a = format!("{:.1}", r["slabAreaM2"].as_f64().unwrap_or(0.0)),
                    v = format!("{:.1}", r["slabVolumeM3"].as_f64().unwrap_or(0.0))
                ));
            }
            Err(e) => app.session.echo(e.to_string()),
        }
    }
    if let Some(cmd) = design_start {
        app.cmd.buffer.clear();
        app.start(cmd);
    } else if let Some(cmd) = struct_start {
        app.cmd.buffer.clear();
        app.start(cmd);
    } else if let Some(name) = draw {
        // The style clicked becomes WALLADD's style, then WALLADD starts with it.
        app.session.last_used.wall_style = name;
        app.cmd.buffer.clear();
        app.start("walladd");
    } else if let Some(shutter) = shutter_chosen {
        let selected = app.session.doc().ok().map(|d| {
            let selection = app.session.selection();
            selection.iter().filter(|h| d.entity(**h).and_then(|e| cadcraft_doc::opening_of(e)).is_some()).map(|h| h.hex()).collect::<Vec<_>>()
        });
        match selected.filter(|s| !s.is_empty()) {
            Some(handles) => {
                let params = serde_json::json!({ "handles": handles, "shutter": shutter.map_or("none", ShutterKind::name) });
                if let Err(e) = app.run("openingedit", params) {
                    app.session.echo(e);
                }
            }
            None => {
                let last = &mut app.session.last_used.opening;
                if last.kind != OpeningKind::Window {
                    (last.kind, last.style, last.leaf, last.size) = (OpeningKind::Window, OpeningStyle::Standard, None, None);
                }
                last.shutter = shutter;
                app.cmd.buffer.clear();
                app.start("openingadd");
            }
        }
    } else if let Some(((_, kind, style, size), leaf)) = chosen {
        // The opening clicked becomes OPENINGADD's kind, style and size, then it starts with them.
        let last = &mut app.session.last_used.opening;
        (last.kind, last.style, last.size, last.leaf, last.shutter) = (kind, style, Some(size), leaf, None);
        app.cmd.buffer.clear();
        app.start("openingadd");
    } else if let Some(kind) = slab_chosen {
        // The kind clicked becomes SLABADD's kind (and its own thickness), then it starts.
        app.session.last_used.slab.kind = kind;
        app.session.last_used.slab.thickness_mm = None;
        app.cmd.buffer.clear();
        app.start("slabadd");
    } else if let Some(cmd) = start {
        app.cmd.buffer.clear();
        app.start(cmd);
    } else if cleanup {
        // WALLCLEANUP asks nothing: it runs at once and says what it did.
        match app.run("wallcleanup", serde_json::json!({})) {
            Ok(r) => {
                let n = r["regenerated"].as_u64().unwrap_or(0);
                app.session.echo(crate::tf!("Walls joined: {n} redrawn", n = n));
            }
            Err(e) => app.session.echo(e.to_string()),
        }
    }
}

/// What the Levels group asks for in a frame.
enum LevelAction {
    Current(String),
    Others(&'static str),
    Add { name: String, elevation: Option<f64>, height: Option<f64> },
    Delete(String),
}

impl LevelAction {
    /// The command that does it, and its parameters.
    fn command(self) -> (&'static str, serde_json::Value) {
        use serde_json::json;
        match self {
            LevelAction::Current(name) => ("levelcurrent", json!({ "name": name })),
            LevelAction::Others(mode) => ("levelview", json!({ "others": mode })),
            LevelAction::Add { name, elevation, height } => ("leveladd", json!({ "name": name, "elevation": elevation, "height": height })),
            LevelAction::Delete(name) => ("leveldelete", json!({ "name": name })),
        }
    }
}

/// The Levels group: the level the plan shows (the new objects stand on it), what is done with the others, and a level to add or delete.
fn levels_group(ui: &mut egui::Ui, levels: &[cadcraft_doc::Level], current: &str, others: cadcraft_doc::OtherLevels) -> Option<LevelAction> {
    use cadcraft_doc::OtherLevels;
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let label = ui.label(crate::i18n::t("Level shown"));
        let shown = if current.is_empty() { crate::i18n::t("All levels").to_string() } else { current.to_string() };
        let list = egui::ComboBox::from_id_salt("level_current").width(140.0).selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(current.is_empty(), crate::i18n::t("All levels")).clicked() {
                action = Some(LevelAction::Current(String::new()));
            }
            for l in levels {
                if ui.selectable_label(l.name.eq_ignore_ascii_case(current), &l.name).clicked() {
                    action = Some(LevelAction::Current(l.name.clone()));
                }
            }
        });
        list.response.labelled_by(label.id);
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let label = ui.label(crate::i18n::t("Other levels"));
        let name = |o: OtherLevels| match o {
            OtherLevels::Dim => "Faded",
            OtherLevels::Hide => "Hidden",
            OtherLevels::Show => "Shown",
        };
        let list = egui::ComboBox::from_id_salt("level_others").width(140.0).selected_text(crate::i18n::t(name(others))).show_ui(ui, |ui| {
            for o in [OtherLevels::Dim, OtherLevels::Hide, OtherLevels::Show] {
                if ui.selectable_label(o == others, crate::i18n::t(name(o))).clicked() {
                    action = Some(LevelAction::Others(o.name()));
                }
            }
        });
        list.response.labelled_by(label.id);
    });
    for l in levels {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0);
            ui.label(format!("{}: {}", l.name, super::lengths::pair(ui, " / ", l.elevation_mm, l.height_mm)));
            if ui.small_button(crate::i18n::t("Delete")).clicked() {
                action = Some(LevelAction::Delete(l.name.clone()));
            }
        });
    }
    // A level to add: its name, the height of its floor and of its storey, empty for the usual ones.
    const FLOOR: &str = "Floor (mm)";
    const TALL: &str = "Height (mm)";
    let id = ui.make_persistent_id("level_add");
    let (mut name, mut floor, mut tall) = ui.data_mut(|d| d.get_temp::<(String, String, String)>(id)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let l = ui.label(crate::i18n::t("New level"));
        ui.add(egui::TextEdit::singleline(&mut name).desired_width(80.0).hint_text(crate::i18n::t("Name"))).labelled_by(l.id);
        ui.add(egui::TextEdit::singleline(&mut floor).desired_width(50.0).hint_text(super::lengths::label(ui, FLOOR))).labelled_by(l.id);
        ui.add(egui::TextEdit::singleline(&mut tall).desired_width(50.0).hint_text(super::lengths::label(ui, TALL))).labelled_by(l.id);
        if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(crate::i18n::t("Add"))).clicked() {
            let read = |label: &str, t: &str| super::lengths::read(ui, label, Some(t.to_string()), &mut None);
            action = Some(LevelAction::Add { name: name.trim().to_string(), elevation: read(FLOOR, &floor), height: read(TALL, &tall) });
            (name, floor, tall) = Default::default();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (name, floor, tall)));
    action
}

/// The family and the size of a rolled section, as two lists. Gives the designation chosen this frame ("IPN 200").
pub(super) fn section_lists(ui: &mut egui::Ui, current: &str) -> Option<String> {
    use cadcraft_hvac::{SectionFamily, parse_section, sections_of};
    let parsed = parse_section(current);
    let family = parsed.map_or(SectionFamily::Hea, |s| s.family);
    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_salt("struct_family").width(70.0).selected_text(family.name()).show_ui(ui, |ui| {
        for f in SectionFamily::ALL {
            if ui.selectable_label(f == family, f.name()).clicked() && f != family {
                // The size nearest to the current one in the new family.
                let want = parsed.map_or(200, |s| s.number);
                chosen = sections_of(f).min_by_key(|s| s.number.abs_diff(want)).map(cadcraft_hvac::SteelSection::designation);
            }
        }
    });
    let shown = parsed.map_or(String::from("-"), |s| s.number.to_string());
    egui::ComboBox::from_id_salt("struct_size").width(70.0).selected_text(shown).show_ui(ui, |ui| {
        for s in sections_of(family) {
            if ui.selectable_label(parsed.is_some_and(|p| p.number == s.number), format!("{} ({:.1} kg/m)", s.number, s.kg_m)).clicked() {
                chosen = Some(s.designation());
            }
        }
    });
    chosen
}

/// The section chooser of the Structure group: the family and the size, as two lists. Gives the designation chosen this frame ("IPN 200").
fn section_picker(ui: &mut egui::Ui, current: &str) -> Option<String> {
    let mut chosen: Option<String> = None;
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let name = ui.label(crate::i18n::t("Section"));
        chosen = ui.label_inputs_by(name.id, |ui| section_lists(ui, current));
    });
    // A concrete column or beam of any size: "300x500" (width x height, mm) or "\u{d8}400", Enter to take it.
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let label = ui.label(crate::i18n::t("Concrete (mm)"));
        let id = ui.make_persistent_id("struct_concrete_text");
        let from_current = cadcraft_doc::parse_concrete(current).map(|c| c.designation().trim_start_matches("BA ").to_string());
        let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).or(from_current).unwrap_or_default();
        let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(110.0).hint_text("300x500")).labelled_by(label.id);
        if field.changed() {
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
        }
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            chosen = cadcraft_doc::parse_concrete(&format!("BA {text}")).map(|c| c.designation());
        }
    });
    chosen
}

/// The slabs of the Slabs group: the label and the kind.
const SLABS: &[(&str, cadcraft_doc::SlabKind)] = &[
    ("Floor slab", cadcraft_doc::SlabKind::Floor),
    ("Roof slab", cadcraft_doc::SlabKind::Roof),
    ("Foundation slab", cadcraft_doc::SlabKind::Foundation),
];

/// The Pipework Parts group: the parts used most, the library, and Edit.
fn parts_section(ui: &mut egui::Ui, part_now: &str, chosen_part: &mut Option<&'static str>, start: &mut Option<&'static str>, check: &mut bool) {
    header(ui, "Pipework Parts");
    let fr = crate::i18n::current_language().starts_with("fr");
    for name in COMMON_PARTS {
        let Some(m) = cadcraft_doc::standard_part_model_named(name) else { continue };
        let params = m.params("T", cadcraft_doc::HvacUnits::default());
        let is_box = m.kind == cadcraft_doc::PartKind::BranchBox;
        // The box shown is the one of the last use, when that is a box; a joint, a header and a box show no index and no refrigerant.
        let shown = if is_box {
            cadcraft_doc::standard_part_model_named(part_now).filter(|b| b.kind == cadcraft_doc::PartKind::BranchBox).unwrap_or(m)
        } else {
            m
        };
        let selected = part_now == shown.name;
        if row_button(ui, &shown.short_name(fr), selected, |p, r| thumbs::paint_part(p, r, &params)) {
            *chosen_part = Some(shown.name);
        }
        // A branch box is chosen by its number of outlets.
        if is_box {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                let label = ui.label(crate::i18n::t("Outlets"));
                let combo =
                    egui::ComboBox::from_id_salt("branch_box_outlets").width(70.0).selected_text(shown.outlets.to_string()).show_ui(ui, |ui| {
                        for n in cadcraft_doc::branch_box_outlet_counts(shown.name) {
                            if ui.selectable_label(n == shown.outlets, n.to_string()).clicked()
                                && n != shown.outlets
                                && let Some(b) = cadcraft_doc::branch_box_with_outlets(n, shown.name)
                            {
                                *chosen_part = Some(b.name);
                            }
                        }
                    });
                combo.response.labelled_by(label.id);
            });
        }
    }
    if row_tip(
        ui,
        crate::i18n::t("Library…"),
        crate::i18n::t(
            "All the valves, pumps, vessels, boilers, instruments and refrigerant branches and boxes: click one, then click where it goes, or drag it onto the drawing.",
        ),
        Some("Library…"),
        false,
        thumbs::paint_library,
    ) {
        *start = Some("pipepartmodels");
    }
    if row_button(ui, crate::i18n::t("Edit Pipework Part"), false, thumbs::paint_edit_part) {
        *start = Some("pipepartedit");
    }
    if row_tip(
        ui,
        crate::i18n::t("Check Refrigerant"),
        crate::i18n::t(
            "Follows the refrigerant pipes from each outdoor unit through the joints, headers and branch boxes to the indoor units, counts the units and the capacity index at each outlet, and tells what is over the limits.",
        ),
        Some("Check Refrigerant"),
        false,
        thumbs::paint_check_refrigerant,
    ) {
        *check = true;
    }
}

/// The parts the HVAC tab offers at once: what is used most; the rest is in the library.
const COMMON_PARTS: &[&str] = &[
    "Isolation valve (ball)",
    "Balancing valve (TA)",
    "2-way control valve",
    "3-way control valve",
    "Check valve",
    "Y strainer",
    "Automatic air vent",
    "Circulator (single)",
    "Expansion vessel 24 l",
    "Buffer tank 500 l",
    "Refrigerant Y joint, index below 200",
    "Refrigerant header, index below 290",
    "Branch box, 6 outlets (R32 heat recovery)",
];

/// The pipes of the Piping group: the label, the service and the leg.
const PIPES: &[(&str, PipeService, PipeLeg)] = &[
    ("Chilled water supply", PipeService::ChilledWater, PipeLeg::Supply),
    ("Chilled water return", PipeService::ChilledWater, PipeLeg::Return),
    ("Hot water supply", PipeService::HotWater, PipeLeg::Supply),
    ("Hot water return", PipeService::HotWater, PipeLeg::Return),
    ("Change-over supply", PipeService::ChangeOver, PipeLeg::Supply),
    ("Change-over return", PipeService::ChangeOver, PipeLeg::Return),
    ("Condensate drain", PipeService::Condensate, PipeLeg::Supply),
    ("Refrigerant liquid line", PipeService::RefrigerantLiquid, PipeLeg::Supply),
    ("Refrigerant gas line", PipeService::RefrigerantGas, PipeLeg::Supply),
    ("Refrigerant link (liquid + gas)", PipeService::RefrigerantPair, PipeLeg::Supply),
    ("Refrigerant link, heat recovery (3 tubes)", PipeService::RefrigerantTriple, PipeLeg::Supply),
];

/// The label of an equipment kind in the Tool Sets and in Properties.
pub(crate) fn equipment_kind_label(k: cadcraft_doc::EquipmentKind) -> &'static str {
    use cadcraft_doc::EquipmentKind::{
        Cassette, Chiller, Dehumidifier, DehumidifierWall, Ducted, FloorRack, FloorUnit, HydroFloor, HydroWall, ServerCooler, SplitOutdoor,
        VrfOutdoor, WallRack, WallUnit,
    };
    match k {
        Chiller => "Chiller",
        VrfOutdoor => "VRV outdoor unit",
        SplitOutdoor => "Split outdoor unit",
        cadcraft_doc::EquipmentKind::HeatPumpMonobloc => "Air/water heat pump, monobloc",
        cadcraft_doc::EquipmentKind::HeatPumpSplit => "Air/water heat pump, outdoor unit",
        Cassette => "Cassette",
        Ducted => "Ducted unit",
        WallUnit => "Wall unit",
        cadcraft_doc::EquipmentKind::CeilingUnit => "Ceiling unit",
        FloorUnit => "Floor unit",
        ServerCooler => "Server room cooler",
        Dehumidifier => "Pool dehumidifier (ducted)",
        DehumidifierWall => "Pool dehumidifier (wall)",
        WallRack => "Wall rack",
        FloorRack => "Floor rack",
        HydroWall => "Hydraulic module (wall)",
        HydroFloor => "Hydraulic module (floor, with tank)",
        cadcraft_doc::EquipmentKind::Radiator => "Panel radiator",
        cadcraft_doc::EquipmentKind::TowelRail => "Towel rail",
        cadcraft_doc::EquipmentKind::ColumnRadiator => "Column radiator",
        cadcraft_doc::EquipmentKind::RadiantPanel => "Radiant panel",
        cadcraft_doc::EquipmentKind::Convector => "Electric convector",
        cadcraft_doc::EquipmentKind::ElectricTowelRail => "Electric towel rail",
        cadcraft_doc::EquipmentKind::UnitHeater => "Unit heater",
        cadcraft_doc::EquipmentKind::AirCurtain => "Air curtain",
        cadcraft_doc::EquipmentKind::Manifold => "Heated floor manifold",
        cadcraft_doc::EquipmentKind::CondensingUnit => "Condensing unit (cold room)",
        cadcraft_doc::EquipmentKind::UnitCooler => "Unit cooler (cold room)",
    }
}

/// Says what the refrigerant check found, one line a network and one a warning.
fn echo_refrigerant(app: &mut CadApp, r: &serde_json::Value) {
    let networks = r["networks"].as_array().cloned().unwrap_or_default();
    if networks.is_empty() {
        app.session.echo(crate::tl!("No refrigerant network: draw an outdoor unit, its pipes and its indoor units.").to_string());
    }
    for n in &networks {
        let (units, index) = (n["units"].as_u64().unwrap_or(0), n["index"].as_f64().unwrap_or(0.0));
        app.session.echo(crate::tf!(
            "Refrigerant network: {units} indoor unit(s), capacity index {index}",
            units = units,
            index = format!("{index:.0}")
        ));
        for w in n["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
            app.session.echo(w.to_string());
        }
    }
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
        app.session.echo(w.to_string());
    }
}

/// Says the networks of the drawing, one line each: name, colour, tags and length.
fn echo_networks(app: &mut CadApp, r: &serde_json::Value) {
    let networks = r["networks"].as_array().cloned().unwrap_or_default();
    if networks.is_empty() {
        app.session.echo(crate::tl!("No pipe network: draw pipes first.").to_string());
    }
    for n in &networks {
        let tags: Vec<&str> = n["services"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
        app.session.echo(crate::tf!(
            "Network {name}: {tags}, {pipes} pipe(s), {length} m, colour {color}",
            name = n["name"].as_str().unwrap_or(""),
            tags = tags.join("/"),
            pipes = n["pipes"].as_u64().unwrap_or(0),
            length = format!("{:.0}", n["length"].as_f64().unwrap_or(0.0)),
            color = n["color"].as_str().unwrap_or("")
        ));
    }
}

/// Makes `usage` TRUNKINGADD's use, at its usual size when it changes.
pub(super) fn use_trunking(last: &mut cadcraft_engine::cmd::TrunkingLastUsed, usage: cadcraft_doc::TrunkingUsage) {
    if last.usage != usage {
        (last.usage, last.size) = (usage, None);
    }
}

/// The last sections of the tab: converting a drawing made elsewhere, the quantities and the heating load.
fn tool_sections(ui: &mut egui::Ui, start: &mut Option<&'static str>) {
    header(ui, "Existing drawing");
    if row_tip(
        ui,
        crate::i18n::t("Convert Existing Drawing"),
        crate::i18n::t("Turns the ducts, pipes, units and accessories of a drawing made elsewhere into HVAC objects, with their sizes and lengths."),
        Some("Convert Existing Drawing"),
        false,
        thumbs::paint_quantities,
    ) {
        *start = Some("ductconvert");
    }
    ui.add_space(6.0);
    separator(ui);
    header(ui, "Quantities");
    if row_tip(
        ui,
        crate::i18n::t("HVAC Quantities"),
        crate::i18n::t(
            "Counts the ducts, fittings, terminals, units, risers and equipment of this drawing (one drawing per level), and saves a spreadsheet.",
        ),
        Some("HVAC Quantities"),
        false,
        thumbs::paint_quantities,
    ) {
        *start = Some("hvactakeoff");
    }
    if row_tip(
        ui,
        crate::i18n::t("Heating Load"),
        crate::i18n::t(
            "Works out what each heated room loses on the coldest day, from its walls, windows, height and fresh air, and writes it on the room.",
        ),
        Some("Heating Load"),
        false,
        thumbs::paint_quantities,
    ) {
        *start = Some("heatload");
    }
    if row_tip(
        ui,
        crate::i18n::t("Cooling Load"),
        crate::i18n::t(
            "Works out each cooled room's load hour by hour on a clear summer day (sun on each facade, occupants, lighting, equipment, fresh air) and writes its peak on the room.",
        ),
        Some("Cooling Load"),
        false,
        thumbs::paint_quantities,
    ) {
        *start = Some("coolload");
    }
    if row_tip(
        ui,
        crate::i18n::t("Cold Room"),
        crate::i18n::t(
            "Works out the power a cold room or a freezer needs (panels, goods, door, people, fans), and chooses its condensing unit and its unit coolers.",
        ),
        Some("Cold Room"),
        false,
        thumbs::paint_quantities,
    ) {
        *start = Some("coldroom");
    }
}

/// The row of the stands of the units on a roof.
fn stand_row(ui: &mut egui::Ui) -> Option<&'static str> {
    if row_tip(
        ui,
        crate::i18n::t("Rail Support"),
        crate::i18n::t(
            "Click the first support on the runs, then the last: a row of supports of slotted rail, hung, on the wall or on the floor, on one or more levels. The rail is chosen for what lies on it, and every piece is counted in the quantities.",
        ),
        Some("Rail Support"),
        false,
        thumbs::paint_rail_support,
    ) {
        return Some("railsupportadd");
    }
    let tip = crate::i18n::t(
        "Select the outdoor units, the air handling units or the tanks laid on a roof, then Enter: each is put on a stand, on feet for a flat roof, or made for the slope of a pitched one. It follows the unit and is counted in the quantities.",
    );
    row_tip(ui, crate::i18n::t("Equipment Stands"), tip, Some("Equipment Stands"), false, thumbs::paint_stand).then_some("stand")
}

/// The row of the isometric view.
fn iso_row(ui: &mut egui::Ui) -> Option<&'static str> {
    let tip = crate::i18n::t(
        "Click a pipe or a duct, then Enter, then where the view goes: its whole network is drawn in three dimensions with its sizes, lengths and altitudes. The view follows the plan.",
    );
    row_tip(ui, crate::i18n::t("Isometric View"), tip, Some("Isometric View"), false, thumbs::paint_iso_view).then_some("isoview")
}

/// The rows that lay a run or say where it is flat: the command clicked.
fn laying_rows(ui: &mut egui::Ui) -> Option<&'static str> {
    if row_tip(
        ui,
        crate::i18n::t("Automatic Route"),
        crate::i18n::t(
            "Click the start and the end: the duct or the pipe is laid square to the walls, round the beams, columns, units and runs at its altitude. Type its size and its altitude first if they are not right.",
        ),
        Some("Automatic Route"),
        false,
        thumbs::paint_route,
    ) {
        return Some("autoroute");
    }
    if row_tip(
        ui,
        crate::i18n::t("Height Zone"),
        crate::i18n::t(
            "Draw an outline where ducts have less height (a beam, a low ceiling), seen from above, then type the height available in mm. Ducts crossing it are cut at its edges and sized flat inside. An altitude is optional.",
        ),
        Some("Height Zone"),
        false,
        thumbs::paint_zone,
    ) {
        return Some("zoneadd");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::SectionsMode;
    use crate::{CadApp, Services};
    use cadcraft_engine::Session;
    use egui_kittest::kittest::Queryable;

    fn tab(app: CadApp, name: &'static str) -> egui_kittest::Harness<'static, CadApp> {
        let mut h =
            egui_kittest::Harness::builder().with_size(vec2(400.0, 4500.0)).build_ui_state(move |ui, app: &mut CadApp| body(app, ui, name), app);
        h.run_steps(3);
        h
    }

    fn app(mode: SectionsMode) -> CadApp {
        let mut app = CadApp::new(Session::new(), Services::default());
        app.ui.sections.set_mode(mode);
        app
    }

    #[test]
    fn the_sections_of_the_hvac_tab_are_all_open_or_all_closed_as_the_options_say() {
        let open = tab(app(SectionsMode::Open), "HVAC");
        assert!(open.query_by_label("Edit Space").is_some() && open.query_by_label("Edit Pipe Riser").is_some(), "every row is drawn");
        let closed = tab(app(SectionsMode::Closed), "HVAC");
        assert!(closed.query_by_label("Edit Space").is_none() && closed.query_by_label("Edit Pipe Riser").is_none(), "no row is drawn");
        assert!(closed.query_by_label("Spaces").is_some(), "the headers are");
    }

    #[test]
    fn a_click_on_a_header_folds_its_rows_and_the_last_use_is_remembered_between_runs() {
        let mut hn = tab(app(SectionsMode::Remember), "HVAC");
        assert!(hn.query_by_label("Edit Space").is_some(), "open at first");
        hn.get_by_label("Spaces").click();
        hn.run_steps(3);
        assert!(hn.query_by_label("Edit Space").is_none(), "folded");
        assert!(hn.query_by_label("Edit Air Terminal").is_some(), "the others are not");
        // Kept with the preferences, and back in the next run.
        let prefs = hn.state().prefs_json();
        let mut next = CadApp::new(Session::new(), Services::default());
        next.load_prefs(&prefs);
        assert_eq!(next.ui.sections.mode, SectionsMode::Remember);
        let hn2 = tab(next, "HVAC");
        assert!(hn2.query_by_label("Edit Space").is_none() && hn2.query_by_label("Edit Air Terminal").is_some());
        // Opened again.
        let mut hn = hn2;
        hn.get_by_label("Spaces").click();
        hn.run_steps(3);
        assert!(hn.query_by_label("Edit Space").is_some());
    }

    #[test]
    fn the_architecture_sections_follow_the_same_choice_and_a_click_changes_them() {
        let closed = tab(app(SectionsMode::Closed), "Architecture");
        assert!(closed.query_by_label("Edit Wall").is_none(), "the tools are folded");
        let mut hn = tab(app(SectionsMode::Open), "Architecture");
        assert!(hn.query_by_label("Edit Wall").is_some());
        hn.get_by_label("Tools").click();
        hn.run_steps(3);
        assert!(hn.query_by_label("Edit Wall").is_none(), "folded by a click");
        // Changing the choice applies it at once.
        hn.state_mut().ui.sections.set_mode(SectionsMode::Open);
        hn.run_steps(3);
        assert!(hn.query_by_label("Edit Wall").is_some());
    }

    #[test]
    fn the_structure_group_lists_the_columns_and_beams_and_a_click_starts_the_command_with_the_section() {
        let mut hn = tab(app(SectionsMode::Open), "Architecture");
        for label in ["Structure", "Column", "Beam", "Edit Structure", "Structure Joints"] {
            assert!(hn.query_by_label(label).is_some(), "{label}");
        }
        // The section chooser: its label and the two lists it names.
        assert!(hn.get_all_by_label("Section").count() >= 1);
        hn.get_by_label("Column").click();
        hn.run_steps(3);
        assert!(hn.state().session.running.is_some(), "the command is running");
        // The section new columns take is the one kept by the session.
        assert_eq!(hn.state().session.last_used.structure.section, "HEA 200");
    }

    #[test]
    fn the_design_group_starts_the_ceiling_stair_and_railing_commands() {
        let mut hn = tab(app(SectionsMode::Open), "Architecture");
        for label in ["Design", "Ceiling", "Stair", "Railing"] {
            assert!(hn.query_by_label(label).is_some(), "{label}");
        }
        hn.get_by_label("Stair").click();
        hn.run_steps(3);
        assert!(hn.state().session.running.is_some(), "STAIRADD is running");
    }

    #[test]
    fn the_choice_is_set_and_read_through_the_options_command() {
        let mut app = CadApp::new(Session::new(), Services::default());
        assert_eq!(app.run("options", serde_json::json!({})).unwrap()["paletteSections"], "remember");
        app.run("options", serde_json::json!({"paletteSections": "closed"})).unwrap();
        assert_eq!(app.ui.sections.mode, SectionsMode::Closed);
        assert!(app.run("options", serde_json::json!({"paletteSections": "sometimes"})).is_err());
    }

    #[test]
    fn the_refrigerant_sizes_of_a_new_link_are_set_kept_and_used() {
        let mut app = CadApp::new(Session::new(), Services::default());
        let r = app.run("options", serde_json::json!({"refrigerantLiquid": "1/4", "refrigerantGas": "1/2", "refrigerantHpGas": 22.2})).unwrap();
        assert_eq!(
            (r["refrigerantLiquid"].as_f64(), r["refrigerantGas"].as_f64(), r["refrigerantHpGas"].as_f64()),
            (Some(6.35), Some(12.7), Some(22.2))
        );
        assert!(app.run("options", serde_json::json!({"refrigerantGas": "big"})).is_err());
        // Kept across restarts.
        let prefs = app.prefs_json();
        let mut again = CadApp::new(Session::new(), Services::default());
        again.load_prefs(&prefs);
        assert_eq!(again.session.last_used.pipe.liquid_mm, Some(6.35));
        // A new link starts with them.
        again.run("pipeadd", serde_json::json!({"points": [[0, 0], [3000, 0]], "service": "refrigerantPair"})).unwrap();
        let d = again.run("options", serde_json::json!({"refrigerantLiquid": null})).unwrap();
        assert!(d["refrigerantLiquid"].is_null());
    }

    #[test]
    fn distributing_units_in_a_space_starts_the_equipment_command_at_the_space_with_an_indoor_unit() {
        let mut app = app(SectionsMode::Open);
        // An outdoor unit in use becomes a cassette: only indoor units are spread.
        app.session.last_used.equipment.kind = cadcraft_doc::EquipmentKind::VrfOutdoor;
        let mut h = tab(app, "HVAC");
        h.get_by_label("Distribute Units in a Space").click();
        h.run_steps(3);
        let st = h.state();
        assert_eq!(st.session.last_used.equipment.kind, cadcraft_doc::EquipmentKind::Cassette);
        assert!(st.session.prompt_text().contains("Select space"), "{}", st.session.prompt_text());
    }

    #[test]
    fn the_design_charts_row_is_in_the_hvac_tab_only() {
        let hvac = tab(app(SectionsMode::Open), "HVAC");
        assert!(hvac.query_by_label("Design Charts").is_some());
        for other in ["Architecture", "Electricity"] {
            let t = tab(app(SectionsMode::Open), other);
            assert!(t.query_by_label("Design Charts").is_none(), "{other}");
        }
    }

    #[test]
    fn a_model_is_listed_by_its_power_and_no_two_of_a_row_read_the_same() {
        for (name, short) in
            [("VRV compact 4 CV", "4 CV c"), ("VRV 8 CV", "8 CV"), ("Cassette 600 3.5 kW", "3.5 kW"), ("Slim ducted 2.5 kW", "2.5 kW s")]
        {
            assert_eq!(super::short_model(name), short);
        }
        assert_eq!(super::short_model("My unit 5 kW"), "My unit 5 kW", "a model of the drawing keeps its name");
        let all = cadcraft_doc::standard_equipment_models();
        // What heats has its own rows, without a list.
        let listed =
            |k: &cadcraft_doc::EquipmentKind| !(k.is_rack() || k.is_radiator() || k.is_heater() || *k == cadcraft_doc::EquipmentKind::Manifold);
        for kind in cadcraft_doc::EquipmentKind::ALL.into_iter().filter(listed) {
            for water in [false, true] {
                let of: Vec<_> = all.iter().filter(|m| m.kind == kind && m.water.is_some() == water).map(|m| super::short_model(&m.name)).collect();
                let one: std::collections::BTreeSet<_> = of.iter().collect();
                assert_eq!(one.len(), of.len(), "{kind:?} {of:?}");
            }
        }
    }

    #[test]
    fn a_model_taken_in_the_list_of_a_row_is_put_and_stays_shown() {
        let mut h = tab(app(SectionsMode::Open), "HVAC");
        h.get_by_label("Model, Wall unit").click();
        h.run_steps(3);
        h.get_by_label("3.5 kW").click();
        h.run_steps(3);
        let last = &h.state().session.last_used.equipment;
        assert_eq!((last.kind, last.model.as_str()), (cadcraft_doc::EquipmentKind::WallUnit, "Wall unit 3.5 kW"));
        assert!(h.state().session.active_command_id().is_some_and(|c| c.eq_ignore_ascii_case("equipmentadd")));
        h.state_mut().session.cancel();
        h.get_by_label("Wall unit").click();
        h.run_steps(3);
        assert_eq!(h.state().session.last_used.equipment.model, "Wall unit 3.5 kW", "the row puts what its list shows");
    }
}
