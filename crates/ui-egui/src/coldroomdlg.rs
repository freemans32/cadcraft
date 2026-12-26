//! The Cold Room window (COLDROOM typed with no parameters, or the HVAC tab): a room and how it is used, what it needs over a day, and the condensing unit and
//! the unit coolers that give it, each with a button that places it. It works out again at each change; the drawing changes only when a unit is placed.

use cadcraft_doc::{ColdChoice, ColdGoods, ColdRoom, ColdRoomLoad, EquipmentKind, Handle, PANEL_CORES};
use egui::{RichText, Ui};
use serde_json::json;

use crate::CadApp;

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct ColdRoomState {
    pub room: ColdRoom,
    /// The space the sizes come from, by its name; the sizes typed else.
    space: Option<(Handle, String)>,
    length_m: f64,
    width_m: f64,
    message: Option<String>,
}

pub fn open(app: &mut CadApp) {
    if app.cold_room.is_none() {
        let mut st = ColdRoomState { length_m: 4.0, width_m: 3.0, ..Default::default() };
        typed_sizes(&mut st);
        app.cold_room = Some(st);
    }
    if selected_space(app).is_some() {
        take_space(app);
    }
    app.ui.dialog = Some("coldroom".into());
}

fn selected_space(app: &CadApp) -> Option<Handle> {
    let d = app.session.doc().ok()?;
    app.session.selection().into_iter().find(|h| d.space_outline(*h).is_some())
}

/// The sizes of the room selected on the plan.
fn take_space(app: &mut CadApp) {
    let found = selected_space(app);
    let (Some(st), Ok(d)) = (app.cold_room.as_mut(), app.session.doc()) else { return };
    st.message = None;
    match found.and_then(|h| st.room.set_space(d, h).and(d.space_outline(h)).map(|(p, _)| (h, p.name))) {
        Some(space) => st.space = Some(space),
        None => st.message = Some(crate::tl!("Select a room (Space) on the plan first.").to_string()),
    }
}

fn typed_sizes(st: &mut ColdRoomState) {
    st.space = None;
    (st.room.area_m2, st.room.perimeter_m) = (st.length_m * st.width_m, 2.0 * (st.length_m + st.width_m));
}

/// Lays the panels of the ceiling, and of the floor when it has some, over the room taken from the plan.
fn lay_panels(app: &mut CadApp) {
    let Some((r, h)) = app.cold_room.as_ref().and_then(|st| Some((&st.room, st.space.as_ref()?.0))) else { return };
    let foam = if r.panel_core == 0 { "polyurethane" } else { "polystyrene" };
    let ask = json!({ "room": h.hex(), "height": r.height_m, "panel": r.panel_mm, "foam": foam, "floorPanel": r.floor_mm });
    let message = match app.run("coldroompanels", ask) {
        Ok(v) if v["floor"].is_null() => crate::tl!("The ceiling is laid.").to_string(),
        Ok(_) => crate::tl!("The ceiling and the floor are laid.").to_string(),
        Err(e) => e,
    };
    if let Some(st) = app.cold_room.as_mut() {
        st.message = Some(message);
    }
}

/// A label and its number.
fn number(ui: &mut Ui, label: &'static str, value: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64) -> bool {
    let l = ui.label(crate::i18n::t(label));
    ui.add(egui::DragValue::new(value).speed(speed).range(range).max_decimals(2)).labelled_by(l.id).changed()
}

fn choice(ui: &mut Ui, label: &'static str, names: &[&'static str], at: &mut usize) {
    let l = ui.label(crate::i18n::t(label));
    let shown = crate::i18n::t(names.get(*at).copied().unwrap_or_default());
    let combo = egui::ComboBox::from_id_salt(("coldroom", label)).selected_text(shown).width(170.0).show_ui(ui, |ui| {
        for (i, n) in names.iter().enumerate() {
            ui.selectable_value(at, i, crate::i18n::t(n));
        }
    });
    combo.response.labelled_by(l.id);
}

/// The room itself: its sizes, its panels and its temperatures.
fn the_room(ui: &mut Ui, st: &mut ColdRoomState) {
    egui::Grid::new("coldroom_room").num_columns(4).show(ui, |ui| {
        if let Some((_, name)) = &st.space {
            ui.label(crate::tl!("Room"));
            ui.label(RichText::new(format!("{name}, {:.1} m²", st.room.area_m2)).strong());
        } else if number(ui, "Length (m)", &mut st.length_m, 0.8..=60.0, 0.05) | number(ui, "Width (m)", &mut st.width_m, 0.8..=60.0, 0.05) {
            typed_sizes(st);
        }
        ui.end_row();
        let r = &mut st.room;
        number(ui, "Height (m)", &mut r.height_m, 1.0..=15.0, 0.05);
        let usual = r.usual_goods_c();
        if number(ui, "Room temperature (°C)", &mut r.inside_c, -30.0..=15.0, 0.2) {
            r.around_c = r.around_c.max(r.inside_c);
            // The goods follow the room until their own temperature is typed.
            if (r.goods_c - usual).abs() < 1e-9 {
                r.goods_c = r.usual_goods_c();
            }
        }
        ui.end_row();
        number(ui, "Air around the room (°C)", &mut r.around_c, r.inside_c..=50.0, 0.2);
        number(ui, "Hottest air at the condensing unit (°C)", &mut r.outdoor_c, -20.0..=60.0, 0.2);
        ui.end_row();
        choice(ui, "Foam", &PANEL_CORES, &mut r.panel_core);
        number(ui, "Panel thickness (mm)", &mut r.panel_mm, 20.0..=400.0, 1.0);
        ui.end_row();
        let mut insulated = r.floor_mm.is_some();
        if ui.checkbox(&mut insulated, crate::tl!("Insulated floor")).changed() {
            r.floor_mm = insulated.then_some(r.panel_mm);
        }
        ui.label("");
        if let Some(mm) = r.floor_mm.as_mut() {
            number(ui, "Floor panel (mm)", mm, 20.0..=400.0, 1.0);
        }
        ui.end_row();
    });
}

/// What goes in it and who.
fn the_use(ui: &mut Ui, r: &mut ColdRoom) {
    egui::Grid::new("coldroom_use").num_columns(4).show(ui, |ui| {
        let mut at = ColdGoods::ALL.iter().position(|g| *g == r.goods).unwrap_or(0);
        choice(ui, "Goods", &ColdGoods::ALL.map(ColdGoods::name), &mut at);
        r.goods = ColdGoods::ALL.get(at).copied().unwrap_or_default();
        number(ui, "Goods in each day (kg)", &mut r.goods_kg_day, 0.0..=1.0e6, 5.0);
        ui.end_row();
        number(ui, "Goods come in at (°C)", &mut r.goods_c, -40.0..=90.0, 0.2);
        if r.goods == ColdGoods::FruitAndVegetables {
            number(ui, "Goods kept (kg)", &mut r.stored_kg, 0.0..=1.0e7, 10.0);
        }
        ui.end_row();
        number(ui, "People in the room", &mut r.people, 0.0..=100.0, 0.1);
        number(ui, "Hours a day with somebody in it", &mut r.presence_h, 0.0..=24.0, 0.05);
        ui.end_row();
        let mut k = r.difference();
        if number(ui, "Room to refrigerant (K)", &mut k, 3.0..=15.0, 0.1) {
            r.difference_k = Some(k);
        }
        let mut n = r.coolers.unwrap_or(0);
        let l = ui.label(crate::tl!("Unit coolers (0: automatic)"));
        if ui.add(egui::DragValue::new(&mut n).speed(0.05).range(0..=cadcraft_doc::MAX_COLD_COOLERS)).labelled_by(l.id).changed() {
            r.coolers = (n > 0).then_some(n);
        }
        ui.end_row();
    });
}

/// What the room needs, part by part.
fn needs(ui: &mut Ui, l: &ColdRoomLoad) {
    ui.label(RichText::new(crate::tf!("Cooling power needed: {kw} kW", kw = format!("{:.2}", l.power_kw))).strong().size(16.0));
    ui.label(crate::tf!(
        "{day} kWh a day, brought in {h} h; evaporating at {te} °C",
        day = format!("{:.1}", l.day_kwh()),
        h = format!("{:.0}", l.run_h),
        te = format!("{:.0}", l.evaporating_c)
    ));
    egui::Grid::new("coldroom_parts").striped(true).num_columns(3).show(ui, |ui| {
        for (name, kwh) in [
            ("Walls, ceiling and floor", l.panels_kwh),
            ("Goods that come in", l.goods_kwh),
            ("Breathing of the fruit and vegetables", l.breathing_kwh),
            ("Air of the door", l.air_kwh),
            ("People", l.people_kwh),
            ("Lighting", l.light_kwh),
            ("Fans and defrosting", l.fans_kwh),
        ] {
            if kwh > 0.0 {
                ui.label(crate::i18n::t(name));
                ui.label(format!("{kwh:.1} kWh"));
                ui.label(format!("{:.0} %", 100.0 * kwh / l.day_kwh().max(1e-9)));
                ui.end_row();
            }
        }
    });
    ui.label(
        RichText::new(crate::tf!("Panels: U {u}, floor: U {f} W/(m²·K)", u = format!("{:.2}", l.panel_u), f = format!("{:.2}", l.floor_u))).small(),
    );
}

/// One unit chosen, with the button that places it.
fn chosen(ui: &mut Ui, label: &'static str, c: Option<&ColdChoice>) -> Option<String> {
    let c = c?;
    let mut place = None;
    let count = if c.count > 1 { format!("{} × ", c.count) } else { String::new() };
    ui.label(crate::i18n::t(label));
    ui.label(RichText::new(format!("{count}{}", crate::palettes::objects::model_label(&c.model))).strong());
    ui.label(crate::tf!("gives {kw} kW here", kw = format!("{:.2}", c.gives_kw)));
    let button = ui.button(crate::tl!("Place on the plan"));
    button.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {}", crate::tl!("Place on the plan"), crate::i18n::t(label)))
    });
    if button.clicked() {
        place = Some(c.model.clone());
    }
    ui.end_row();
    place
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.cold_room.is_none() {
        open(app);
    }
    let start = app.canvas.rect.map_or(egui::pos2(240.0, 110.0), |r| r.min + egui::vec2(20.0, 20.0));
    let Some(st) = app.cold_room.as_mut() else { return };
    let (mut take, mut lay, mut place) = (false, false, None);
    egui::Window::new(crate::tl!("Cold Room"))
        .id(egui::Id::unique("coldroom_window"))
        .open(open_flag)
        .collapsible(false)
        .default_pos(start)
        .default_width(640.0)
        .default_height(660.0)
        .vscroll(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                take = ui.button(crate::tl!("Take the room selected on the plan")).clicked();
                if st.space.is_some() && ui.button(crate::tl!("Type the sizes")).clicked() {
                    typed_sizes(st);
                }
                lay = ui
                    .add_enabled(st.space.is_some(), egui::Button::new(crate::tl!("Lay the ceiling and floor panels")))
                    .on_hover_text(crate::tl!(
                        "Draws a ceiling of these panels over the room, and its floor when it is insulated. Again: they follow what is typed here."
                    ))
                    .on_disabled_hover_text(crate::tl!("Take a room of the plan first."))
                    .clicked();
            });
            if let Some(m) = &st.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
            the_room(ui, st);
            ui.separator();
            the_use(ui, &mut st.room);
            ui.separator();
            match st.room.load() {
                Ok(l) => {
                    needs(ui, &l);
                    ui.separator();
                    egui::Grid::new("coldroom_units").num_columns(4).show(ui, |ui| {
                        let outdoor = chosen(ui, "Condensing unit", l.condensing_unit.as_ref()).map(|m| (EquipmentKind::CondensingUnit, m));
                        place = chosen(ui, "Unit cooler", l.unit_cooler.as_ref()).map(|m| (EquipmentKind::UnitCooler, m)).or(outdoor);
                    });
                    if !l.refrigerant.is_empty() {
                        ui.label(crate::tf!("Power given for {fluid}.", fluid = l.refrigerant));
                    }
                    for n in &l.notes {
                        ui.colored_label(ui.visuals().warn_fg_color, crate::i18n::t(n.text()));
                    }
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, crate::i18n::echo(&e.to_string()));
                }
            }
            ui.label(
                RichText::new(crate::tl!("A first sizing: have the choice confirmed by the maker of the units, with the lengths of pipe.")).small(),
            );
        });
    if take {
        take_space(app);
    }
    if lay {
        lay_panels(app);
    }
    if let Some((kind, model)) = place {
        app.session.last_used.equipment = cadcraft_engine::cmd::EquipmentLastUsed { kind, model };
        app.cmd.buffer.clear();
        app.start("equipmentadd");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::Session;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_unit_shown_is_the_one_the_plan_is_given() {
        let mut app = CadApp::new(Session::new(), Services::default());
        app.start("coldroom");
        assert_eq!(app.ui.dialog.as_deref(), Some("coldroom"));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 1000.0)).build_ui_state(
            |ui, app: &mut CadApp| {
                let mut open = true;
                dialog(app, &ui.ctx().clone(), &mut open);
            },
            app,
        );
        h.run_steps(3);
        let chosen = h.state().cold_room.as_ref().and_then(|s| s.room.load().ok()).and_then(|l| l.unit_cooler).map(|c| c.model);
        h.get_by_label("Place on the plan: Unit cooler").click();
        h.run_steps(3);
        assert_eq!(Some(h.state().session.last_used.equipment.model.clone()), chosen);
        assert!(h.state().session.active_command_id().is_some(), "the placing has started");
    }
}
