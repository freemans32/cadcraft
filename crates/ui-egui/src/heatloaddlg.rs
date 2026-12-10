//! The Heating Load dialog (HEATLOAD typed with no parameters, or the HVAC tab): the drawing's settings for the heating load, and the load
//! of each heated room as a table. Calculate runs HEATLOAD, which keeps the settings and writes the load on each room's label.

use cadcraft_doc::{BuildPeriod, ClimateZone, DoorKind, Frame, Glazing, HeatLoad, HeatLoadSettings, HeatMethod, HeatRoof, ValueSource};
use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The dialog while open.
#[derive(Clone, Debug, Default)]
pub struct HeatLoadDlgState {
    pub settings: HeatLoadSettings,
    pub load: Option<HeatLoad>,
    pub message: Option<String>,
    pub error: bool,
    pub raise: bool,
}

/// Open the dialog on the drawing's settings and its load as it is now.
pub fn open(app: &mut CadApp) {
    let settings = app.session.doc().map(|d| d.heat_load.clone()).unwrap_or_default();
    app.heat_load_dlg = Some(HeatLoadDlgState { settings, raise: true, ..Default::default() });
    preview(app);
    app.ui.dialog = Some("heatload".into());
}

/// Work the load out with the settings shown, without changing the drawing.
fn preview(app: &mut CadApp) {
    let Some(s) = app.heat_load_dlg.as_ref().map(|st| st.settings.clone()) else { return };
    let r = app.session.doc().map_err(|e| e.to_string()).and_then(|d| d.heat_load(&s).map_err(|e| e.to_string()));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        match r {
            Ok(l) => (st.load, st.error) = (Some(l), false),
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
}

/// The parameters of HEATLOAD that give settings `s`.
pub fn params(s: &HeatLoadSettings) -> Value {
    json!({
        "method": match s.method { HeatMethod::Envelope => "envelope", HeatMethod::Express => "express" },
        "zone": s.zone.name(), "period": s.period.key(), "joule": s.joule, "outdoorTemp": s.outdoor_c,
        "roof": match s.roof { HeatRoof::None => "none", HeatRoof::Attic => "attic", HeatRoof::Flat => "flat" },
        "groundFloor": s.ground_floor, "glazing": s.glazing.map_or("auto", Glazing::key), "frame": s.frame.key(), "door": s.door.key(),
        "infiltration": s.infiltration_ach, "recovery": s.recovery, "reheat": s.reheat_w_m2, "unheatedB": s.unheated_b,
        "wallU": s.wall_u, "roofU": s.roof_u, "floorU": s.floor_u, "windowU": s.window_u, "doorU": s.door_u, "bridgesU": s.bridges_u,
        "expressG": s.express_g,
    })
}

/// Run HEATLOAD with the settings shown: they are kept in the drawing and the loads written on the rooms.
fn calculate(app: &mut CadApp) {
    let Some(s) = app.heat_load_dlg.as_ref().map(|st| st.settings.clone()) else { return };
    let r = app.run("heatload", params(&s));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        match r {
            Ok(v) => {
                let total = v["total"].as_f64().unwrap_or(0.0);
                (st.message, st.error) = (Some(crate::tf!("Written on the rooms: {total} W in all", total = format!("{total:.0}"))), false);
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
    preview(app);
}

fn combo<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, label: &str, value: &mut T, all: &[T], name: impl Fn(T) -> &'static str) -> bool {
    let l = ui.label(crate::i18n::t(label));
    let before = *value;
    egui::ComboBox::from_id_salt(id)
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for v in all {
                ui.selectable_value(value, *v, name(*v));
            }
        })
        .response
        .labelled_by(l.id);
    *value != before
}

fn number(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str) -> bool {
    let l = ui.label(crate::i18n::t(label));
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).labelled_by(l.id).changed()
}

/// A value given by hand or that of the tables (`None`), with what the tables give shown beside.
fn by_hand(ui: &mut egui::Ui, label: &str, v: &mut Option<f64>, used: f64) -> bool {
    let mut on = v.is_some();
    let mut changed = ui.checkbox(&mut on, crate::i18n::t(label)).changed();
    if changed {
        *v = on.then_some(used);
    }
    match v {
        Some(x) => changed |= ui.add(egui::DragValue::new(x).range(0.0..=10.0).speed(0.01).max_decimals(2)).changed(),
        None => {
            ui.label(format!("{used:.2}"));
        }
    }
    changed
}

fn source(s: ValueSource) -> &'static str {
    crate::i18n::t(match s {
        ValueSource::Table => "table",
        ValueSource::Estimate => "estimate",
        ValueSource::Typed => "typed",
    })
}

fn settings_ui(ui: &mut egui::Ui, s: &mut HeatLoadSettings) -> bool {
    let mut ch = false;
    let used = s.coefficients();
    egui::Grid::new("heatload_settings").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
        ch |= combo(ui, "hl_method", "Method", &mut s.method, &[HeatMethod::Envelope, HeatMethod::Express], |m| {
            crate::i18n::t(match m {
                HeatMethod::Envelope => "Wall by wall",
                HeatMethod::Express => "Express (G × volume)",
            })
        });
        ch |= number(ui, "Outdoor temperature of reference", &mut s.outdoor_c, -60.0..=30.0, 0.5, " °C");
        ui.end_row();
        ch |= combo(ui, "hl_period", "Built or insulated", &mut s.period, &BuildPeriod::ALL, |p| crate::i18n::t(p.name()));
        ch |= combo(ui, "hl_zone", "Climatic zone", &mut s.zone, &ClimateZone::ALL, |z| z.name());
        ui.end_row();
        ui.label("");
        ch |= ui.checkbox(&mut s.joule, crate::i18n::t("Electric resistance heating")).changed();
        ui.label("");
        ch |= ui.checkbox(&mut s.ground_floor, crate::i18n::t("The floor loses (crawl space, ground, unheated)")).changed();
        ui.end_row();
        ch |= combo(ui, "hl_roof", "Above the rooms", &mut s.roof, &[HeatRoof::None, HeatRoof::Attic, HeatRoof::Flat], |r| {
            crate::i18n::t(match r {
                HeatRoof::None => "A heated level",
                HeatRoof::Attic => "Roof space",
                HeatRoof::Flat => "Flat roof or unheated room",
            })
        });
        let mut glazing = s.glazing;
        let all = [
            None,
            Some(Glazing::Single),
            Some(Glazing::DoubleOld),
            Some(Glazing::DoubleLowE),
            Some(Glazing::DoubleArgon),
            Some(Glazing::TripleArgon),
        ];
        if combo(ui, "hl_glazing", "Glazing", &mut glazing, &all, |g| {
            crate::i18n::t(match g {
                None => "That of the period",
                Some(Glazing::Single) => "Single",
                Some(Glazing::DoubleOld) => "Double 4/6/4",
                Some(Glazing::DoubleLowE) => "Double 4/16/4 low-e",
                Some(Glazing::DoubleArgon) => "Double 4/16/4 argon low-e",
                Some(Glazing::TripleArgon) => "Triple argon low-e",
            })
        }) {
            s.glazing = glazing;
            ch = true;
        }
        ui.end_row();
        ch |= combo(ui, "hl_frame", "Window frames", &mut s.frame, &Frame::ALL, |f| {
            crate::i18n::t(match f {
                Frame::MetalBreak => "Metal with thermal break",
                Frame::Metal => "Metal without thermal break",
                Frame::Pvc => "PVC",
            })
        });
        ch |= combo(ui, "hl_door", "Outer doors", &mut s.door, &DoorKind::ALL, |d| {
            crate::i18n::t(match d {
                DoorKind::Glazed => "Glazed (as the windows)",
                DoorKind::Insulated => "Insulated",
                DoorKind::Wood => "Solid wood or PVC",
                DoorKind::Metal => "Solid metal",
            })
        });
        ui.end_row();
        ch |= number(ui, "Air leaking in (volumes an hour)", &mut s.infiltration_ach, 0.0..=20.0, 0.05, "");
        ch |= number(ui, "Heat recovered (double flow)", &mut s.recovery, 0.0..=0.95, 0.01, "");
        ui.end_row();
        ch |= number(ui, "Warm-up after setback (W/m², 0: none)", &mut s.reheat_w_m2, 0.0..=200.0, 0.5, "");
        ch |= number(ui, "Share lost to an unheated room (b)", &mut s.unheated_b, 0.0..=1.0, 0.01, "");
        ui.end_row();
    });
    egui::CollapsingHeader::new(RichText::new(crate::tl!("Coefficients (W/(m².K))")).strong()).id_salt("hl_coefs").show(ui, |ui| {
        egui::Grid::new("heatload_coefs").num_columns(3).show(ui, |ui| {
            for (label, v, c) in [
                ("Walls", &mut s.wall_u, used.wall),
                ("Roof", &mut s.roof_u, used.roof),
                ("Floor", &mut s.floor_u, used.floor),
                ("Windows", &mut s.window_u, used.window),
                ("Doors", &mut s.door_u, used.door),
                ("Thermal bridges (added to U)", &mut s.bridges_u, used.bridges),
                ("G of the express method (W/(m³.K))", &mut s.express_g, used.express_g),
            ] {
                ch |= by_hand(ui, label, v, c.value);
                ui.label(source(c.source));
                ui.end_row();
            }
        });
        ui.label(crate::tl!(
            "By default: method 3CL-DPE 2021 (order of 31 March 2021), § 3.2 and 3.3. Thermal bridges and G are estimates, to check."
        ));
    });
    ch
}

fn results_ui(ui: &mut egui::Ui, l: &HeatLoad) {
    let warn = Tokens::get().warn;
    if l.rooms.is_empty() {
        ui.label(crate::tl!("No heated room: draw the rooms with Space (Draw > HVAC > Space)."));
        return;
    }
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("heatload_rooms").striped(true).num_columns(11).show(ui, |ui| {
            for h in ["Room", "m²", "HSP", "ΔT", "Walls W", "Windows W", "Roof/floor W", "Bridges W", "Air W", "Total W", "W/m²"] {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for r in &l.rooms {
                ui.label(&r.name);
                ui.label(format!("{:.1}", r.area_m2));
                if r.height_supposed {
                    ui.label(RichText::new(format!("{:.2} ?", r.height_m)).color(warn))
                        .on_hover_text(crate::tl!("Height supposed: give it in the room's properties."));
                } else {
                    ui.label(format!("{:.2}", r.height_m));
                }
                ui.label(format!("{:.0}", r.delta_t));
                ui.label(format!("{:.0}", r.walls_w + r.unheated_w + r.doors_w));
                ui.label(format!("{:.0}", r.windows_w));
                ui.label(format!("{:.0}", r.roof_w + r.floor_w));
                ui.label(format!("{:.0}", r.bridges_w));
                ui.label(format!("{:.0}", r.air_w));
                ui.strong(format!("{:.0}", r.total_w));
                ui.label(format!("{:.0}", r.w_per_m2()));
                ui.end_row();
            }
        });
    });
    ui.label(
        RichText::new(crate::tf!(
            "Total: {w} W for {a} m² ({n} unheated rooms left out)",
            w = format!("{:.0}", l.total_w),
            a = format!("{:.1}", l.area_m2),
            n = l.unheated
        ))
        .strong(),
    );
    ui.label(crate::tl!("A heating power to size the emitters, not a regulatory thermal study."));
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.heat_load_dlg.is_none() {
        open(app);
    }
    let (mut changed, mut calc) = (false, false);
    let Some(st) = app.heat_load_dlg.as_mut() else { return };
    let id = egui::Id::unique("heatload_dialog");
    if std::mem::take(&mut st.raise) {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
    }
    egui::Window::new(crate::tl!("Heating Load")).id(id).open(open_flag).collapsible(false).default_size(vec2(820.0, 600.0)).show(ctx, |ui| {
        changed = settings_ui(ui, &mut st.settings);
        ui.separator();
        ui.horizontal(|ui| {
            calc = ui.button(crate::tl!("Calculate and write on the rooms")).clicked();
            if let Some(m) = &st.message {
                let c = if st.error { Tokens::get().warn } else { ui.visuals().text_color() };
                ui.label(RichText::new(m).color(c));
            }
        });
        ui.separator();
        if let Some(l) = &st.load {
            results_ui(ui, l);
        }
    });
    if changed {
        preview(app);
    }
    if calc {
        calculate(app);
    }
}
