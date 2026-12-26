//! The Heating Load dialog (HEATLOAD typed with no parameters, or the HVAC tab): the drawing's settings for the heating load, and the load
//! of each heated room as a table. Calculate runs HEATLOAD, which keeps the settings and writes the load on each room's label.

use cadcraft_doc::{
    BuildPeriod, ClimateZone, CoolLoad, CoolingSettings, DoorKind, EmitterKind, EmitterNeed, FloorOver, FloorShape, Frame, Glazing, HeatLoad,
    HeatLoadSettings, HeatMethod, HeatRoof, Insulation, Shading, ValueSource,
};
use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::palettes::objects::opening_thermal::glazing_label;

use crate::CadApp;
use crate::theme::Tokens;

/// The dialog while open.
#[derive(Clone, Debug, Default)]
pub struct HeatLoadDlgState {
    /// The rooms are in the drawings attached to this one.
    away: bool,
    /// The drawing and its revision the results are of, and the settings it had then.
    of: (u64, u64),
    kept: HeatLoadSettings,
    /// The last calculation took too long to be done again at each change, and the drawing changed since.
    slow: bool,
    stale: bool,
    /// The double-flow units of the drawing, with the heat they recover.
    air_units: Vec<(String, Option<f64>)>,
    pub settings: HeatLoadSettings,
    pub load: Option<HeatLoad>,
    /// Whether the cooling tab is shown, and its result.
    pub cooling: bool,
    pub cool: Option<CoolLoad>,
    /// The indoor unit proposed for each room of `cool`, in its order.
    pub units: Vec<Option<String>>,
    /// The split outdoor unit proposed for the building, when one is strong enough.
    pub outdoor: Option<String>,
    /// The split outdoor unit proposed for each dwelling of `cool`, in its order.
    pub dwelling_units: Vec<Option<String>>,
    /// How many of the units proposed do not say what they heat.
    pub winter_unknown: usize,
    pub message: Option<String>,
    pub error: bool,
    pub raise: bool,
    /// Convert the walls on every layer shown, not only those whose name says wall.
    pub shown_layers: bool,
    /// The radiators to put: their panels and their height, mm.
    pub panels: cadcraft_doc::PanelType,
    pub panel_height: f64,
    /// The heated floors to lay: how the tube goes, and the widest spacing, mm.
    pub floor_shape: FloorShape,
    pub floor_pitch: u32,
}

/// Open the dialog on the drawing's settings and its load as it is now.
pub fn open(app: &mut CadApp) {
    let settings = app.session.doc().map(|d| d.heat_load.clone()).unwrap_or_default();
    app.heat_load_dlg = Some(HeatLoadDlgState { settings: settings.clone(), kept: settings, raise: true, panel_height: 600.0, floor_pitch: 200, ..Default::default() });
    preview(app);
    app.ui.dialog = Some("heatload".into());
}

/// The longest a calculation may take to be done again by itself at each change of the drawing.
const QUICK: std::time::Duration = std::time::Duration::from_millis(250);

/// Follows the drawing: works the load out again when it changed, or says so when that takes too long. Another drawing brings its own settings.
fn follow(app: &mut CadApp) {
    let Ok(d) = app.session.state() else { return };
    let (now, settings) = ((d.uid, d.revision), &d.doc.heat_load);
    let Some(st) = app.heat_load_dlg.as_mut().filter(|st| st.of != now) else { return };
    let same = st.of.0 == now.0;
    // Settings changed by a command, or undone, are those to show.
    if !same || *settings != st.kept {
        (st.settings, st.kept) = (settings.clone(), settings.clone());
    }
    if same && st.slow {
        st.stale = true;
    } else {
        preview(app);
    }
}

/// Makes a room of a closed zone that has none (SPACEDETECT).
fn create_room(app: &mut CadApp, z: cadcraft_doc::BareZone) {
    let r = app.run("spacedetect", json!({ "at": [z.at.x, z.at.y], "name": crate::tl!("Room"), "apply": true }));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        (st.message, st.error) = match r {
            Ok(v) if v["rooms"].as_array().is_some_and(|a| !a.is_empty()) => {
                (Some(crate::tl!("Room created: give its name and its use, and say whether it is heated, in its Properties.").to_string()), false)
            }
            Ok(_) => (Some(crate::tl!("The walls around this zone are not closed: draw the room with Space.").to_string()), true),
            Err(e) => (Some(e), true),
        };
    }
    preview(app);
}

/// Shows a zone on the plan.
fn show_zone(app: &mut CadApp, z: cadcraft_doc::BareZone) {
    let mm = app.session.doc().map_or(1.0, |d| cadcraft_doc::HvacUnits::of(d).mm_per_unit);
    let height = (4.0 * z.area_m2.sqrt()).max(6.0) * 1000.0 / mm;
    if let Err(e) = app.run("zoom", json!({ "mode": "center", "center": [z.at.x, z.at.y], "height": height }))
        && let Some(st) = app.heat_load_dlg.as_mut()
    {
        (st.message, st.error) = (Some(e), true);
    }
}

/// Find the rooms of a plan drawn elsewhere by their names (SPACEDETECT), and say how many.
fn find_rooms(app: &mut CadApp) {
    let r = app.run("spacedetect", json!({ "apply": true }));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        match r {
            Ok(v) => {
                let (n, left) = (v["rooms"].as_array().map_or(0, Vec::len), v["skipped"].as_array().map_or(0, Vec::len));
                let doubts = v["rooms"].as_array().map_or(0, |a| a.iter().filter(|r| !r["doubt"].is_null()).count());
                (st.message, st.error) =
                    (Some(crate::tf!("Rooms found: {n}, {d} to check, {left} names without an outline", n = n, d = doubts, left = left)), n == 0);
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
    preview(app);
}

/// Make CADCraft walls of the walls drawn as lines (WALLCONVERT), and say how many.
fn convert_walls(app: &mut CadApp) {
    let shown = app.heat_load_dlg.as_ref().is_some_and(|st| st.shown_layers);
    let r = app.run("wallconvert", json!({ "apply": true, "shown": shown }));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        match r {
            Ok(v) => {
                let n = v["walls"].as_array().map_or(0, Vec::len);
                let m: f64 = v["walls"].as_array().map_or(0.0, |a| a.iter().filter_map(|w| w["length"].as_f64()).sum());
                (st.message, st.error) =
                    (Some(crate::tf!("Walls made: {n} ({m} m); give their layers in Wall Styles for their U", n = n, m = format!("{m:.0}"))), n == 0);
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
    preview(app);
}

/// Open the dialog on its cooling tab.
pub fn open_cooling(app: &mut CadApp) {
    open(app);
    if let Some(st) = app.heat_load_dlg.as_mut() {
        st.cooling = true;
    }
}

/// Work the load out with the settings shown, without changing the drawing.
fn preview(app: &mut CadApp) {
    let away = app.session.doc().is_ok_and(|d| d.only_attached_holds(&[cadcraft_doc::SPACE_APP]));
    let of = app.session.state().map_or((0, 0), |d| (d.uid, d.revision));
    let air_units = app.session.doc().map(|d| d.double_flow_units()).unwrap_or_default();
    if let Some(st) = app.heat_load_dlg.as_mut() {
        (st.away, st.of, st.air_units, st.stale) = (away, of, air_units, false);
    }
    // The web has no clock to read: the load is always worked out again there.
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    let Some(s) = app.heat_load_dlg.as_ref().map(|st| st.settings.clone()) else { return };
    let r = app
        .session
        .doc()
        .map_err(|e| e.to_string())
        .and_then(|d| Ok((d.heat_load(&s).map_err(|e| e.to_string())?, d.cool_load(&s).map_err(|e| e.to_string())?)));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            st.slow = started.elapsed() > QUICK;
        }
        match r {
            Ok((l, c)) => {
                let models = app.session.doc().map(|d| d.available_equipment_models()).unwrap_or_default();
                let fluid = s.cooling.unit_fluid;
                let units: Vec<Option<cadcraft_doc::EquipmentModel>> = c
                    .rooms
                    .iter()
                    .map(|r| {
                        let heat_w = l.rooms.iter().find(|h| h.handle == r.handle).map_or(0.0, |h| h.total_w);
                        cadcraft_doc::unit_for(&models, (s.cooling.unit_kind, fluid), r.peak.total_w(), heat_w)
                    })
                    .collect();
                st.winter_unknown = units.iter().flatten().filter(|m| m.heating_kw.is_none()).count();
                st.units = units.into_iter().map(|m| m.map(|m| crate::palettes::objects::model_label(&m.name))).collect();
                st.dwelling_units = c
                    .dwellings
                    .iter()
                    .map(|dw| {
                        let heating = l.dwellings.iter().find(|h| h.name == dw.name).map_or(0.0, |h| h.total_w);
                        cadcraft_doc::unit_for(&models, (fluid.outdoor_kind(), fluid), dw.peak_w, heating)
                            .map(|m| crate::palettes::objects::model_label(&m.name))
                    })
                    .collect();
                st.outdoor = cadcraft_doc::unit_for(&models, (fluid.outdoor_kind(), fluid), c.peak_w, l.total_w)
                    .map(|m| crate::palettes::objects::model_label(&m.name));
                (st.load, st.cool, st.error) = (Some(l), Some(c), false);
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
}

/// The parameters of HEATLOAD that give settings `s`.
pub fn params(s: &HeatLoadSettings) -> Value {
    let c = &s.cooling;
    let method = match s.method {
        HeatMethod::Envelope => "envelope",
        HeatMethod::Express => "express",
        HeatMethod::Detailed => "detailed",
    };
    let insulation = match s.insulation {
        Insulation::None => "none",
        Insulation::Inside => "inside",
        Insulation::Outside => "outside",
    };
    let emitter = match s.emitters.kind {
        EmitterKind::Radiators => "radiators",
        EmitterKind::Underfloor => "underfloor",
        EmitterKind::Units => "units",
        EmitterKind::Electric => "electric",
    };
    let roof = match s.roof {
        HeatRoof::None => "none",
        HeatRoof::Attic => "attic",
        HeatRoof::Flat => "flat",
    };
    let unit_kind = match c.unit_kind {
        cadcraft_doc::EquipmentKind::Ducted => "ducted",
        cadcraft_doc::EquipmentKind::WallUnit => "wall",
        cadcraft_doc::EquipmentKind::CeilingUnit => "ceiling",
        cadcraft_doc::EquipmentKind::FloorUnit => "floor",
        _ => "cassette",
    };
    // In two parts: one `json!` of them all is past the macro's depth.
    let mut v = json!({
        "method": method, "insulation": insulation,
        "zone": s.zone.name(), "department": s.department, "altitude": s.altitude_m, "period": s.period.key(), "joule": s.joule,
        "glazing": s.glazing.map_or("auto", Glazing::key), "frame": s.frame.key(), "door": s.door.key(),
        "emitter": emitter,
        "flowTemp": s.emitters.flow_c, "returnTemp": s.emitters.return_c,
        "infiltration": (!s.infiltration_by_period).then_some(s.infiltration_ach), "recovery": s.recovery_typed().then_some(s.recovery), "recoveryUnit": s.recovery_unit, "reheat": s.reheat_w_m2, "unheatedB": s.unheated_b,
        "wallU": s.wall_u, "roofU": s.roof_u, "floorU": s.floor_u, "windowU": s.window_u, "doorU": s.door_u, "bridgesU": s.bridges_u,
        "expressG": s.express_g,
    });
    let cooling = json!({
        "latitude": c.latitude_deg, "north": c.north_typed.then_some(c.north_deg), "month": c.month, "dailyRange": c.daily_range_k,
        "outdoorRh": c.outdoor_rh, "insideRh": c.inside_rh, "solarFactor": c.solar_factor, "shading": c.shading.key(),
        "absorptance": c.absorptance, "personSensible": c.person_sensible_w, "personLatent": c.person_latent_w, "lighting": c.lighting_w_m2,
        "equipment": c.equipment_w_m2, "occupiedFrom": c.occupied_from, "occupiedTo": c.occupied_to, "storage": c.storage,
        "unitKind": unit_kind, "unitFluid": c.unit_fluid.name(),
    });
    if let (Some(all), Value::Object(more)) = (v.as_object_mut(), cooling) {
        all.extend(more);
        // A value nobody gave is sent as such.
        all.insert("outdoorTemp".into(), json!((!s.outdoor_supposed()).then_some(s.outdoor_c)));
        all.insert("outdoorMax".into(), json!((!c.outdoor_supposed()).then_some(c.outdoor_max_c)));
        all.insert("wallUForAll".into(), json!(s.wall_u_for_all));
        all.insert("innerU".into(), json!(s.inner_u));
        all.insert("airAdded".into(), json!(s.air_added));
        let over = match s.floor_over {
            FloorOver::Outside => "outside",
            FloorOver::CrawlSpace => "crawlSpace",
            FloorOver::Ground => "ground",
        };
        all.insert("floorOver".into(), json!(over));
        // Until what is above and below the rooms is chosen, the result says that they are not counted.
        all.insert("roof".into(), json!((s.roof_chosen || s.roof != HeatRoof::None).then_some(roof)));
        all.insert("groundFloor".into(), json!((s.floor_chosen || s.ground_floor).then_some(s.ground_floor)));
    }
    v
}

/// Run HEATLOAD with the settings shown: they are kept in the drawing and the loads written on the rooms.
fn calculate(app: &mut CadApp) {
    let Some((s, cooling)) = app.heat_load_dlg.as_ref().map(|st| (st.settings.clone(), st.cooling)) else { return };
    let r = app.run(if cooling { "coolload" } else { "heatload" }, params(&s));
    if let Some(st) = app.heat_load_dlg.as_mut() {
        match r {
            Ok(v) => {
                let total = v[if cooling { "peak" } else { "total" }].as_f64().unwrap_or(0.0);
                (st.message, st.error) = (Some(crate::tf!("Written on the rooms: {total} W in all", total = format!("{total:.0}"))), false);
            }
            Err(e) => (st.message, st.error) = (Some(e), true),
        }
    }
    preview(app);
}

/// Works the load out with the settings shown, then puts the radiators it asks for (RADIATORS).
fn place_radiators(app: &mut CadApp) {
    calculate(app);
    let Some(ask) = app.heat_load_dlg.as_ref().filter(|st| !st.error).map(|st| json!({ "type": st.panels.name(), "height": st.panel_height })) else {
        return;
    };
    let r = app.run("radiators", ask);
    if let Some(st) = app.heat_load_dlg.as_mut() {
        (st.message, st.error) = match r {
            Ok(v) => {
                let state = |k: &str| v["rooms"].as_array().into_iter().flatten().filter(|r| r["state"] == k).count();
                let n = v["created"].as_array().map_or(0, Vec::len);
                let said = crate::tf!(
                    "Radiators placed: {n}. Rooms that have some already: {has}. Rooms without enough wall: {short}.",
                    n = n,
                    has = state("has"),
                    short = state("short")
                );
                (Some(said.to_string()), state("short") + state("tooCold") > 0)
            }
            Err(e) => (Some(e), true),
        };
    }
}

/// Works the load out with the settings shown, then lays the heated floors it asks for (UNDERFLOOR).
fn place_floors(app: &mut CadApp) {
    calculate(app);
    let Some(ask) = app.heat_load_dlg.as_ref().filter(|st| !st.error).map(|st| json!({ "shape": st.floor_shape.name(), "maxPitch": st.floor_pitch }))
    else {
        return;
    };
    let r = app.run("underfloor", ask);
    if let Some(st) = app.heat_load_dlg.as_mut() {
        (st.message, st.error) = match r {
            Ok(v) => {
                let rooms = || v["rooms"].as_array().into_iter().flatten();
                let state = |k: &str| rooms().filter(|r| r["state"] == k).count();
                let loops: usize = rooms().filter_map(|r| r["loops"].as_array()).map(Vec::len).sum();
                let trouble = rooms().filter(|r| r["troubles"].as_array().is_some_and(|t| !t.is_empty())).count();
                let none = state("tooSmall") + state("noWay") + state("tooCold");
                let said = crate::tf!(
                    "Loops laid: {n}. Rooms heated already: {has}. Rooms without a floor: {none}. Rooms to look at: {trouble} (see the command line).",
                    n = loops,
                    has = state("has"),
                    none = none,
                    trouble = trouble
                );
                (Some(said.to_string()), none + trouble > 0)
            }
            Err(e) => (Some(e), true),
        };
    }
}

/// Choose where the report goes, then write it (HEATREPORT) with the settings shown.
fn report(app: &mut CadApp) {
    let start = crate::takeoffdlg::beside_drawing(app, crate::tl!("heat-load.xlsx").to_string());
    let asked = app.pick_then(crate::Pick::Save(start), |app, path| {
        write_report(app, &path);
        Ok(Value::Null)
    });
    if asked.is_none()
        && let Some(st) = app.heat_load_dlg.as_mut()
    {
        (st.message, st.error) = (Some(crate::tl!("There is no file dialog here: use the HEATREPORT command with a file name.").to_string()), true);
    }
}

fn write_report(app: &mut CadApp, path: &str) {
    let Some(settings) = app.heat_load_dlg.as_ref().map(|st| st.settings.clone()) else { return };
    let title = app
        .session
        .state()
        .ok()
        .and_then(|st| st.path.clone())
        .and_then(|p| std::path::Path::new(&p).file_stem().map(|n| n.to_string_lossy().into_owned()));
    let mut all = params(&settings);
    all["path"] = json!(std::path::Path::new(path).with_extension("xlsx").display().to_string());
    all["title"] = json!(title.unwrap_or_default());
    all["lang"] = json!(crate::i18n::current_language());
    let r = app.run("heatreport", all);
    if let Some(st) = app.heat_load_dlg.as_mut() {
        (st.message, st.error) = match r {
            Ok(v) => (Some(crate::tf!("Written: {path}", path = v["path"].as_str().unwrap_or(path))), false),
            Err(e) => (Some(e), true),
        };
    }
}

/// Work the load out with the settings shown, which keeps them in the drawing, then write the rooms for a calculation program (GBXMLOUT).
fn export_thermal(app: &mut CadApp) {
    calculate(app);
    if app.heat_load_dlg.as_ref().is_none_or(|st| st.error) {
        return;
    }
    let start = crate::takeoffdlg::beside_drawing(app, crate::tl!("thermal-calculation.xml").to_string());
    let asked = app.pick_then(crate::Pick::Save(start), |app, path| {
        let r = app.run("gbxmlout", json!({ "path": std::path::Path::new(&path).with_extension("xml").display().to_string() }));
        if let Some(st) = app.heat_load_dlg.as_mut() {
            (st.message, st.error) = match r {
                Ok(v) => {
                    let said = crate::tf!(
                        "Written: {path}. Rooms: {r}, walls: {w}, doors and windows: {o}, not found in a wall: {l}",
                        path = v["path"].as_str().unwrap_or_default(),
                        r = v["rooms"],
                        w = v["walls"],
                        o = v["openings"],
                        l = v["openingsLeft"]
                    );
                    (Some(said), false)
                }
                Err(e) => (Some(e), true),
            };
        }
        Ok(Value::Null)
    });
    if asked.is_none()
        && let Some(st) = app.heat_load_dlg.as_mut()
    {
        (st.message, st.error) = (Some(crate::tl!("There is no file dialog here: use the GBXMLOUT command with a file name.").to_string()), true);
    }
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

/// The air leaking in: that of the period until a figure is typed, and said which.
fn infiltration(ui: &mut egui::Ui, s: &mut HeatLoadSettings) -> bool {
    let l = ui.label(crate::i18n::t("Air leaking in (volumes an hour)"));
    let mut ch = false;
    ui.horizontal(|ui| {
        let mut v = s.infiltration();
        if ui.add(egui::DragValue::new(&mut v).range(0.0..=20.0).speed(0.05)).labelled_by(l.id).changed() {
            (s.infiltration_ach, s.infiltration_by_period, ch) = (v, false, true);
        }
        if s.infiltration_by_period {
            ui.label(crate::tl!("by the period, to check"));
        } else if ui.button(crate::tl!("Follow the period")).clicked() {
            (s.infiltration_by_period, ch) = (true, true);
        }
    });
    ch
}

/// The warm-up power after a setback, by how the heating is run, W/m²: orders of magnitude to check, for who does not know the figure.
const REHEAT_USES: [(f64, &str); 3] = [
    (0.0, "Heating kept on, or restarted ahead"),
    (10.0, "Light setback at night (2 to 3 °C)"),
    (18.0, "Deep setback or weekend off, short restart"),
];

/// The warm-up chosen by the use it stands for; the figure itself stays beside, to type another.
fn reheat_by_use(ui: &mut egui::Ui, value: &mut f64) -> bool {
    let name = |v: f64| crate::i18n::t(REHEAT_USES.iter().find(|u| u.0 == v).map_or("Another value", |u| u.1));
    let l = ui.label(crate::tl!("Warm-up, by how the heating is run"));
    let before = *value;
    egui::ComboBox::from_id_salt("hl_reheat_use")
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for (v, _) in REHEAT_USES {
                ui.selectable_value(value, v, name(v));
            }
        })
        .response
        .labelled_by(l.id)
        .on_hover_text(crate::tl!(
            "The warm-up is the power added to bring a room back to temperature after its heating was lowered. These are orders of magnitude, to check in NF EN 12831 and NF P52-612/CN."
        ));
    *value != before
}

fn number(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str) -> bool {
    let l = ui.label(crate::i18n::t(label));
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).labelled_by(l.id).changed()
}

/// An outdoor temperature, marked as supposed until it is typed or said right.
fn outdoor(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, supposed: bool) -> bool {
    let l = ui.label(crate::i18n::t(label));
    ui.horizontal(|ui| {
        let mut given = ui.add(egui::DragValue::new(v).range(range).speed(0.5).suffix(" °C")).labelled_by(l.id).changed();
        if supposed {
            let why = crate::tl!("Nobody gave it: type that of the site.");
            crate::supposed::mark(ui, why);
            given |= ui.small_button(crate::tl!("It is right")).on_hover_text(crate::tl!("Keep this value as that of the site.")).clicked();
        }
        given
    })
    .inner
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

/// The narrowest screen, in points, the settings fit in with two fields a row.
const TWO_FIELDS_WIDTH: f32 = 1150.0;

/// Between the two fields of a row: on a narrow screen the second goes on a row of its own.
fn next_field(ui: &mut egui::Ui, narrow: bool) {
    if narrow {
        ui.end_row();
    }
}

/// The settings everyone gives.
fn settings_ui(ui: &mut egui::Ui, s: &mut HeatLoadSettings, narrow: bool, load: Option<&HeatLoad>, air_units: &[(String, Option<f64>)]) -> bool {
    let mut ch = false;
    egui::Grid::new("heatload_settings").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
        let supposed = s.outdoor_supposed();
        if outdoor(ui, "Outdoor temperature of reference", &mut s.outdoor_c, -60.0..=30.0, supposed) {
            (s.outdoor_chosen, ch) = (true, true);
        }
        next_field(ui, narrow);
        ch |= combo(ui, "hl_period", "Year, for the parts not described", &mut s.period, &BuildPeriod::ALL, |p| crate::i18n::t(p.name()));
        ui.end_row();
        let mut floor = (s.floor_chosen || s.ground_floor).then(|| s.ground_floor.then_some(s.floor_over));
        let all = [None, Some(None), Some(Some(FloorOver::Ground)), Some(Some(FloorOver::CrawlSpace)), Some(Some(FloorOver::Outside))];
        if combo(ui, "hl_floor", "Below the rooms", &mut floor, &all, |f| {
            crate::i18n::t(match f {
                None => "To choose (not counted)",
                Some(None) => "A heated level",
                Some(Some(FloorOver::Ground)) => "The ground (slab on it)",
                Some(Some(FloorOver::CrawlSpace)) => "A crawl space or an unheated basement",
                Some(Some(FloorOver::Outside)) => "The outside (open space below)",
            })
        }) {
            let over = floor.flatten();
            (s.floor_chosen, s.ground_floor, s.floor_over, ch) = (floor.is_some(), over.is_some(), over.unwrap_or_default(), true);
        }
        next_field(ui, narrow);
        let mut roof = (s.roof_chosen || s.roof != HeatRoof::None).then_some(s.roof);
        let all = [None, Some(HeatRoof::None), Some(HeatRoof::Attic), Some(HeatRoof::Flat)];
        if combo(ui, "hl_roof", "Above the rooms", &mut roof, &all, |r| {
            crate::i18n::t(match r {
                None => "To choose (else the roof slab drawn)",
                Some(HeatRoof::None) => "A heated level",
                Some(HeatRoof::Attic) => "Roof space",
                Some(HeatRoof::Flat) => "Flat roof or unheated room",
            })
        }) {
            (s.roof_chosen, s.roof, ch) = (roof.is_some(), roof.unwrap_or_default(), true);
        }
        ui.end_row();
        let all = [
            None,
            Some(Glazing::Single),
            Some(Glazing::DoubleOld),
            Some(Glazing::DoubleLowE),
            Some(Glazing::DoubleArgon),
            Some(Glazing::TripleArgon),
        ];
        ch |= combo(ui, "hl_glazing", "Glazing", &mut s.glazing, &all, |g| {
            crate::i18n::t(match g {
                None => "That of the period",
                Some(g) => glazing_label(g),
            })
        });
        next_field(ui, narrow);
        ch |= combo(ui, "hl_frame", "Window frames", &mut s.frame, &Frame::ALL, |f| {
            crate::i18n::t(f.material())
        });
        ui.end_row();
        ch |= crate::heatparts::recovery(ui, s, load, air_units);
        ui.end_row();
        let e = &mut s.emitters;
        ch |= combo(ui, "hl_emitter", "Emitters", &mut e.kind, &EmitterKind::ALL, |k| crate::i18n::t(k.label()));
        if matches!(e.kind, EmitterKind::Radiators | EmitterKind::Underfloor) {
            next_field(ui, narrow);
            let l = ui.label(crate::tl!("Water flow / return (°C)"));
            // Both in one cell: a fifth column would be past the edge of the window.
            ui.horizontal(|ui| {
                ch |= ui.add(egui::DragValue::new(&mut e.flow_c).range(20.0..=95.0).speed(0.5).suffix(" °C")).labelled_by(l.id).changed();
                ch |= ui.add(egui::DragValue::new(&mut e.return_c).range(15.0..=95.0).speed(0.5).suffix(" °C")).labelled_by(l.id).changed();
            });
            e.return_c = e.return_c.min(e.flow_c);
        }
        ui.end_row();
    });
    if let Some(l) = load.filter(|l| !l.rooms.is_empty()) {
        ui.label(RichText::new(crate::heatparts::period_note(l)).weak());
    }
    ch
}

/// The settings that are right as they are for most drawings.
fn advanced_ui(ui: &mut egui::Ui, s: &mut HeatLoadSettings, narrow: bool, recovery: f64) -> bool {
    let mut ch = false;
    let used = s.coefficients();
    egui::Grid::new("heatload_advanced").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
        ch |= combo(ui, "hl_method", "Method", &mut s.method, &[HeatMethod::Envelope, HeatMethod::Detailed, HeatMethod::Express], |m| {
            crate::i18n::t(match m {
                HeatMethod::Envelope => "Wall by wall",
                HeatMethod::Detailed => "Detailed (bridges by junction, Uw worked out)",
                HeatMethod::Express => "Express (G × volume)",
            })
        });
        next_field(ui, narrow);
        ch |= combo(ui, "hl_zone", "Climatic zone", &mut s.zone, &ClimateZone::ALL, |z| z.name());
        ui.end_row();
        if s.method == HeatMethod::Detailed {
            ch |= combo(ui, "hl_insulation", "Insulation of the walls", &mut s.insulation, &Insulation::ALL, |i| {
                crate::i18n::t(match i {
                    Insulation::None => "No insulation",
                    Insulation::Inside => "Inside (lining)",
                    Insulation::Outside => "Outside (ITE)",
                })
            });
            next_field(ui, narrow);
            ui.label(crate::tl!("ψ of the junctions: usual values, to check"));
            ui.end_row();
        }
        ui.label("");
        ch |= ui.checkbox(&mut s.joule, crate::i18n::t("Electric resistance heating")).changed();
        next_field(ui, narrow);
        ch |= combo(ui, "hl_door", "Outer doors", &mut s.door, &DoorKind::ALL, |d| {
            crate::i18n::t(d.describe())
        });
        ui.end_row();
        ch |= infiltration(ui, s);
        if recovery > 0.0 {
            next_field(ui, narrow);
            ch |= combo(ui, "hl_air", "Fresh air and leaks", &mut s.air_added, &[false, true], |both| {
                crate::i18n::t(if both { "Added up" } else { "The larger of the two" })
            });
        }
        ui.end_row();
        ch |= reheat_by_use(ui, &mut s.reheat_w_m2);
        next_field(ui, narrow);
        ch |= number(ui, "Warm-up after setback (W/m², 0: none)", &mut s.reheat_w_m2, 0.0..=200.0, 0.5, "");
        ui.end_row();
        ch |= number(ui, "Share lost to an unheated room (b)", &mut s.unheated_b, 0.0..=1.0, 0.01, "");
        ui.end_row();
    });
    egui::Grid::new("heatload_coefs").num_columns(3).show(ui, |ui| {
        for (label, v, c) in [
            ("Thermal bridges (added to U)", &mut s.bridges_u, used.bridges),
            ("G of the express method (W/(m³.K))", &mut s.express_g, used.express_g),
        ] {
            ch |= by_hand(ui, label, v, c.value);
            let from = RichText::new(source(c.source));
            // An estimate is a supposed value: in its colour.
            ui.label(if c.source == ValueSource::Estimate { from.color(crate::theme::Tokens::get().warn) } else { from });
            ui.end_row();
        }
    });
    ui.label(crate::tl!(
        "By default: method 3CL-DPE 2021 (order of 31 March 2021), § 3.2 and 3.3. Thermal bridges and G are estimates, to check."
    ));
    ch
}

fn cooling_ui(ui: &mut egui::Ui, c: &mut CoolingSettings, glazing_g: f64, drawn_north: f64, narrow: bool) -> bool {
    let mut ch = false;
    // Until a direction is typed, the north is the drawing's.
    if !c.north_typed {
        c.north_deg = drawn_north;
    }
    egui::Grid::new("coolload_settings").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
        ch |= number(ui, "Latitude (degrees north)", &mut c.latitude_deg, -66.0..=66.0, 0.1, " °");
        next_field(ui, narrow);
        if number(ui, "North on the plan (degrees from x, 90: up)", &mut c.north_deg, -360.0..=360.0, 1.0, " °") {
            c.north_typed = true;
            ch = true;
        }
        if c.north_typed && ui.button(crate::tl!("Use the north of the drawing")).clicked() {
            c.north_typed = false;
            ch = true;
        }
        ui.end_row();
        let l = ui.label(crate::tl!("Month"));
        let mut m = c.month as f64;
        if ui.add(egui::DragValue::new(&mut m).range(1.0..=12.0).speed(0.1).max_decimals(0)).labelled_by(l.id).changed() {
            c.month = m as u32;
            ch = true;
        }
        next_field(ui, narrow);
        let supposed = c.outdoor_supposed();
        if outdoor(ui, "Outdoor temperature at the hottest hour", &mut c.outdoor_max_c, 0.0..=55.0, supposed) {
            (c.outdoor_chosen, ch) = (true, true);
        }
        ui.end_row();
        ch |= number(ui, "Day-night difference", &mut c.daily_range_k, 0.0..=30.0, 0.5, " K");
        next_field(ui, narrow);
        ch |= number(ui, "Outdoor humidity at that hour (0 to 1)", &mut c.outdoor_rh, 0.0..=1.0, 0.01, "");
        ui.end_row();
        ch |= number(ui, "Humidity kept inside (0 to 1)", &mut c.inside_rh, 0.0..=1.0, 0.01, "");
        next_field(ui, narrow);
        ch |= combo(ui, "cl_shading", "Sun protection", &mut c.shading, &Shading::ALL, |s| {
            crate::i18n::t(match s {
                Shading::None => "None",
                Shading::Inner => "Blind inside",
                Shading::Outer => "Blind or shade outside",
            })
        });
        ui.end_row();
        ch |= by_hand(ui, "Solar factor of the windows (g)", &mut c.solar_factor, glazing_g * c.shading.factor());
        next_field(ui, narrow);
        ch |= number(ui, "Sun absorbed by the walls (0.4 light, 0.8 dark)", &mut c.absorptance, 0.0..=1.0, 0.01, "");
        ui.end_row();
        ch |= number(ui, "Occupant, sensible", &mut c.person_sensible_w, 0.0..=1000.0, 1.0, " W");
        next_field(ui, narrow);
        ch |= number(ui, "Occupant, latent", &mut c.person_latent_w, 0.0..=1000.0, 1.0, " W");
        ui.end_row();
        ch |= number(ui, "Lighting", &mut c.lighting_w_m2, 0.0..=500.0, 0.5, " W/m²");
        next_field(ui, narrow);
        ch |= number(ui, "Equipment", &mut c.equipment_w_m2, 0.0..=5000.0, 0.5, " W/m²");
        ui.end_row();
        let mut from = c.occupied_from as f64;
        let mut to = c.occupied_to as f64;
        let l = ui.label(crate::tl!("Occupied from (solar hour)"));
        ch |= ui.add(egui::DragValue::new(&mut from).range(0.0..=24.0).speed(0.1).max_decimals(0)).labelled_by(l.id).changed();
        next_field(ui, narrow);
        let l = ui.label(crate::tl!("to"));
        ch |= ui.add(egui::DragValue::new(&mut to).range(0.0..=24.0).speed(0.1).max_decimals(0)).labelled_by(l.id).changed();
        (c.occupied_from, c.occupied_to) = (from as u32, (to as u32).max(from as u32));
        ui.end_row();
        ch |= number(ui, "Share of the sun that is load at once (1: prudent)", &mut c.storage, 0.0..=1.0, 0.01, "");
        // The building's inertia: a quick way to set that share.
        let mut inertia = c.storage;
        next_field(ui, narrow);
        if combo(ui, "cl_inertia", "Inertia of the building", &mut inertia, &[1.0, 0.8, 0.65], |v| {
            crate::i18n::t(if v == 1.0 {
                "Light inertia"
            } else if v == 0.8 {
                "Medium inertia"
            } else if v == 0.65 {
                "Heavy inertia"
            } else {
                "By hand"
            })
        }) {
            c.storage = inertia;
            ch = true;
        }
        use cadcraft_doc::EquipmentKind as K;
        next_field(ui, narrow);
        ch |= combo(
            ui,
            "cl_unit",
            "Indoor units proposed",
            &mut c.unit_kind,
            &[K::Cassette, K::Ducted, K::WallUnit, K::CeilingUnit, K::FloorUnit],
            |k| {
                crate::i18n::t(match k {
                    K::Ducted => "Ducted",
                    K::WallUnit => "Wall-mounted",
                    K::CeilingUnit => "Ceiling-suspended",
                    K::FloorUnit => "Floor-standing",
                    _ => "Cassette",
                })
            },
        );
        ui.end_row();
        use cadcraft_doc::UnitFluid as F;
        ch |= combo(ui, "cl_unit_fluid", "Fed with", &mut c.unit_fluid, &F::ALL, |f| {
            crate::i18n::t(match f {
                F::Refrigerant => "Refrigerant",
                F::TwoPipes => "Water, 2 pipes",
                F::FourPipes => "Water, 4 pipes",
            })
        });
        ui.end_row();
    });
    ui.label(crate::tl!("Clear sky worked out for the latitude and the month, solar hours (summer time is about 2 h ahead). Solar factors, protections and gains per occupant are estimates, to check."));
    ch
}

fn cool_results_ui(
    ui: &mut egui::Ui,
    c: &CoolLoad,
    storage: f64,
    units: &[Option<String>],
    outdoor: Option<&str>,
    dwelling_units: &[Option<String>],
    winter_unknown: usize,
) {
    if c.rooms.is_empty() {
        ui.label(crate::tl!("No cooled room: draw the rooms with Space (Draw > HVAC > Space)."));
        return;
    }
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("coolload_rooms").striped(true).num_columns(11).show(ui, |ui| {
            for h in ["Room", "m²", "Peak hour", "Sun W", "Walls W", "Gains W", "Air W", "Latent W", "Total W", "W/m²", "Unit proposed"] {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for (i, r) in c.rooms.iter().enumerate() {
                let p = &r.peak;
                ui.label(&r.name);
                ui.label(format!("{:.1}", r.area_m2));
                ui.label(format!("{} h", p.hour));
                ui.label(format!("{:.0}", p.solar_w));
                ui.label(format!("{:.0}", p.envelope_w));
                ui.label(format!("{:.0}", p.people_w + p.lighting_w + p.equipment_w));
                ui.label(format!("{:.0}", p.air_w));
                ui.label(format!("{:.0}", p.latent_w));
                ui.strong(format!("{:.0}", p.total_w()));
                ui.label(format!("{:.0}", r.w_per_m2()));
                match units.get(i).cloned().flatten() {
                    Some(u) => ui.label(u),
                    None => ui.label(RichText::new(crate::tl!("None strong enough")).color(Tokens::get().warn)),
                };
                ui.end_row();
            }
        });
    });
    ui.label(
        RichText::new(crate::tf!(
            "Building: {w} W at {h} h (the rooms' peaks add up to {s} W)",
            w = format!("{:.0}", c.peak_w),
            h = c.peak_hour,
            s = format!("{:.0}", c.sum_of_peaks_w)
        ))
        .strong(),
    );
    if let (Some(light), Some(medium), Some(heavy)) = (c.peak_storing(storage, 1.0), c.peak_storing(storage, 0.8), c.peak_storing(storage, 0.65)) {
        let w = |v: f64| format!("{v:.0}");
        ui.label(crate::tf!(
            "By the building's inertia: light {l} W, medium {m} W, heavy {h} W (estimates, to check).",
            l = w(light),
            m = w(medium),
            h = w(heavy)
        ));
        if storage >= 1.0 {
            ui.label(
                RichText::new(crate::tl!(
                    "Light inertia counted: the walls store nothing of the sun. It is the prudent value; the units may be larger than needed."
                ))
                .color(Tokens::get().warn),
            );
        }
    }
    if winter_unknown > 0 {
        let text = crate::tf!("Units proposed whose heating power is not known: {n}. The winter is not checked for them.", n = winter_unknown);
        ui.label(RichText::new(format!("⚠ {text}")).color(Tokens::get().warn));
    }
    ui.label(crate::tl!("Each room's peak sizes its indoor unit; the building's sizes the outdoor unit."));
    for (dw, unit) in c.dwellings.iter().zip(dwelling_units.iter().chain(std::iter::repeat(&None))) {
        ui.label(crate::tf!(
            "Dwelling {n}: {w} W at {h} h, outdoor unit {u}",
            n = dw.name,
            w = format!("{:.0}", dw.peak_w),
            h = dw.peak_hour,
            u = unit.as_deref().unwrap_or("—")
        ));
    }
    match outdoor {
        Some(u) => ui.label(crate::tf!("Outdoor unit proposed: {u}", u = u)),
        None => ui.label(
            RichText::new(crate::tl!("No outdoor unit of the library is strong enough: several groups, or another system."))
                .color(Tokens::get().warn),
        ),
    };
}

/// What a room's emitters must give: radiators' catalogue power, or a floor's W/m² and surface temperature, in the warning colour when
/// they can't give the load.
fn emitter_ui(ui: &mut egui::Ui, e: &EmitterNeed) {
    if let Some(w) = e.electric_w {
        ui.label(format!("{w:.0} W"));
        return;
    }
    let text = match (e.radiators_dt50_w, e.floor_w_m2, e.floor_surface_c) {
        (Some(w), _, _) => crate::tf!("{w} W at ΔT 50", w = format!("{w:.0}")),
        (_, Some(q), Some(t)) => format!("{q:.0} W/m², {t:.1} °C"),
        _ if !e.enough => crate::tl!("Water too cool").to_string(),
        _ => String::new(),
    };
    if e.enough {
        ui.label(text);
    } else {
        ui.label(RichText::new(format!("{text} !")).color(Tokens::get().warn))
            .on_hover_text(crate::tl!("The emitters can't give this load: warmer water, another emitter or a second one."));
    }
}

/// Says what the load leaves out because nobody chose what is above or below the rooms (the cooling load takes no floor).
fn left_out_ui(ui: &mut egui::Ui, s: &HeatLoadSettings, load: Option<&HeatLoad>, cooling: bool) {
    let drawn = load.is_some_and(|l| l.settings.not_counted().0 && !l.not_counted().0);
    let (roof, floor) = s.not_counted();
    let left = match (!drawn && (roof || (cooling && s.roof == HeatRoof::None && !s.roof_chosen)), floor && !cooling) {
        (true, true) => crate::tl!("Roof and lowest floor not counted: choose what is above and below the rooms."),
        (true, false) => crate::tl!("Roof not counted: choose what is above the rooms."),
        (false, true) => crate::tl!("Lowest floor not counted: choose what is below the rooms."),
        (false, false) => return,
    };
    ui.label(RichText::new(format!("⚠ {left}")).color(Tokens::get().warn));
}

/// What was asked on a room's row of the results.
enum RowAsk {
    /// Its emitters.
    Emitter(cadcraft_doc::Handle, Option<EmitterKind>),
    /// Place an electric radiator of this model.
    Place(String),
}

/// The smallest wall convector of the drawing's models that gives `w` watts, else the strongest there is.
fn electric_heater(models: &[cadcraft_doc::EquipmentModel], w: f64) -> Option<&cadcraft_doc::EquipmentModel> {
    let convectors = || models.iter().filter(|m| m.kind == cadcraft_doc::EquipmentKind::Convector);
    let gives = |m: &&cadcraft_doc::EquipmentModel| m.heating_kw.unwrap_or(0.0);
    convectors()
        .filter(|m| gives(m) * 1000.0 >= w)
        .min_by(|a, b| gives(a).total_cmp(&gives(b)))
        .or_else(|| convectors().max_by(|a, b| gives(a).total_cmp(&gives(b))))
}

/// The emitters of one room: chosen from a list, and what they must give.
fn row_emitter(ui: &mut egui::Ui, r: &cadcraft_doc::RoomLoad, settings: EmitterKind, models: &[cadcraft_doc::EquipmentModel]) -> Option<RowAsk> {
    let mut ask = None;
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let balance = crate::tf!("Of the balance ({k})", k = crate::i18n::t(settings.label()));
            let shown = r.own_emitter.map_or_else(|| balance.clone(), |k| crate::i18n::t(k.label()).to_string());
            let list = egui::ComboBox::from_id_salt(("hl_room_emitter", r.handle)).width(120.0).selected_text(shown).show_ui(ui, |ui| {
                for k in std::iter::once(None).chain(EmitterKind::ALL.map(Some)) {
                    let label = k.map_or_else(|| balance.clone(), |k| crate::i18n::t(k.label()).to_string());
                    if ui.selectable_label(r.own_emitter == k, label).clicked() {
                        ask = Some(RowAsk::Emitter(r.handle, k));
                    }
                }
            });
            list.response.on_hover_text(crate::tl!("The emitters of this room alone."));
            emitter_ui(ui, &r.emitter);
        });
        if let Some(m) = r.emitter.electric_w.and_then(|w| electric_heater(models, w)) {
            let short = m.heating_kw.unwrap_or(0.0) * 1000.0 < r.total_w;
            ui.horizontal(|ui| {
                ui.label(crate::palettes::objects::model_label(&m.name));
                if short {
                    ui.label(RichText::new("!").color(Tokens::get().warn))
                        .on_hover_text(crate::tl!("No single model is strong enough: place several."));
                }
                if ui.button(crate::tl!("Place")).on_hover_text(crate::tl!("Then click where it goes on the plan.")).clicked() {
                    ask = Some(RowAsk::Place(m.name.clone()));
                }
            });
        }
    });
    ask
}

/// `away`: the rooms are in the drawings attached to this one.
fn results_ui(ui: &mut egui::Ui, l: &HeatLoad, away: bool, models: &[cadcraft_doc::EquipmentModel]) -> Option<RowAsk> {
    let mut ask = None;
    if l.rooms.is_empty() {
        ui.label(if away {
            crate::tl!("What this reads is in the attached storeys: open the drawing of each storey.")
        } else {
            crate::tl!("No heated room: draw the rooms with Space (Draw > HVAC > Space).")
        });
        return None;
    }
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("heatload_rooms").striped(true).num_columns(12).show(ui, |ui| {
            for h in ["Room", "m²", "HSP", "ΔT", "Walls W", "Windows W", "Roof/floor W", "Bridges W", "Air W", "Total W", "W/m²", "Emitters"] {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for r in &l.rooms {
                ui.label(&r.name);
                ui.label(format!("{:.1}", r.area_m2));
                if r.height_supposed {
                    crate::supposed::value(ui, &format!("{:.2}", r.height_m), crate::tl!("Height supposed: give it in the room's properties."));
                } else {
                    ui.label(format!("{:.2}", r.height_m));
                }
                ui.label(format!("{:.0}", r.delta_t));
                ui.label(format!("{:.0}", r.walls_w + r.unheated_w + r.cooler_w + r.doors_w));
                ui.label(format!("{:.0}", r.windows_w));
                ui.label(format!("{:.0}", r.roof_w + r.floor_w));
                ui.label(format!("{:.0}", r.bridges_w));
                ui.label(format!("{:.0}", r.air_w));
                ui.strong(format!("{:.0}", r.total_w));
                ui.label(format!("{:.0}", r.w_per_m2()));
                // The rooms of the attached storeys are chosen in their own drawing.
                if away {
                    emitter_ui(ui, &r.emitter);
                } else {
                    ask = row_emitter(ui, r, l.settings.emitters.kind, models).or(ask.take());
                }
                ui.end_row();
            }
        });
    });
    for dw in &l.dwellings {
        ui.label(crate::tf!(
            "Dwelling {n}: {w} W for {a} m² ({r} rooms)",
            n = dw.name,
            w = format!("{:.0}", dw.total_w),
            a = format!("{:.1}", dw.area_m2),
            r = dw.rooms
        ));
    }
    ui.label(
        RichText::new(crate::tf!(
            "Total: {w} W for {a} m² ({n} unheated rooms left out)",
            w = format!("{:.0}", l.total_w),
            a = format!("{:.1}", l.area_m2),
            n = l.unheated
        ))
        .strong(),
    );
    if l.building_w() < l.total_w {
        ui.label(crate::tf!(
            "Rooms added up: {w} W, to size the emitters. Building: {b} W, without what the rooms give each other, to size the boiler or the heat pump. The sources differ on which one to keep: follow the text your contract asks for.",
            w = format!("{:.0}", l.total_w),
            b = format!("{:.0}", l.building_w())
        ));
    }
    if l.settings.recovery > 0.0 && l.settings.method != HeatMethod::Express {
        let (larger, added) = l.by_air();
        ui.label(crate::tf!(
            "Fresh air and leaks: {l} W with the larger of the two, {a} W with both added up. Which one to keep is to check in the standard.",
            l = format!("{larger:.0}"),
            a = format!("{added:.0}")
        ));
    }
    if let Some((u, ratio, own)) = l.floor_ue {
        ui.label(crate::tf!(
            "Lowest floor: U {u} instead of {upb}, the ground keeping it warmer (method 3CL-DPE 2021, 2S/P = {r}).",
            u = format!("{u:.2}"),
            upb = format!("{own:.2}"),
            r = format!("{:.0}", ratio.min(99.0))
        ));
    }
    ui.label(crate::tl!("A heating power to size the emitters, not a regulatory thermal study."));
    ask
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.heat_load_dlg.is_none() {
        open(app);
    }
    follow(app);
    let (mut changed, mut calc, mut find, mut walls, mut hand_over, mut radiators, mut thermal, mut floors, mut refresh) =
        (false, false, false, false, false, false, false, false, false);
    let (mut style, mut ask, mut row) = (None, None, None);
    let drawn_north = 90.0 + app.session.doc().map_or(0.0, |d| d.header.f64("NORTHDIRECTION", 0.0)).to_degrees();
    let steps = crate::stepsline::of(app, ctx);
    let mut step = None;
    let Some(st) = app.heat_load_dlg.as_mut() else { return };
    let base_temps = &mut app.base_temps;
    let raise = std::mem::take(&mut st.raise);
    let tool = crate::detach::Tool {
        key: "heatload",
        title: crate::tl!("Heating and Cooling Load").to_string(),
        size: vec2(900.0, 860.0),
        raise,
        scroll: true,
    };
    crate::detach::show(&mut app.detached, ctx, tool, open_flag, |ui| {
        step = step.or(crate::stepsline::line(ui, &steps, crate::stepsline::Step::Load));
        // Its settings one below the other in a narrow screen or window.
        let narrow = ui.ctx().content_rect().width() < TWO_FIELDS_WIDTH;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.cooling, false, crate::tl!("Heating"));
            ui.selectable_value(&mut st.cooling, true, crate::tl!("Cooling"));
        });
        ui.separator();
        if let Some(l) = st.load.as_ref().filter(|l| !l.rooms.is_empty()) {
            egui::CollapsingHeader::new(RichText::new(crate::tl!("What loses heat: walls, roof, floor, windows")).strong())
                .id_salt("hl_parts")
                .default_open(!st.cooling)
                .show(ui, |ui| {
                    let (typed, open) = crate::heatparts::table(ui, &mut st.settings, l);
                    changed |= typed;
                    style = style.take().or(open);
                });
        }
        egui::CollapsingHeader::new(RichText::new(crate::tl!("Settings")).strong())
            .id_salt("hl_walls")
            .default_open(!st.cooling)
            .show(ui, |ui| changed |= settings_ui(ui, &mut st.settings, narrow, st.load.as_ref(), &st.air_units));
        egui::CollapsingHeader::new(RichText::new(crate::tl!("Advanced settings")).strong()).id_salt("hl_advanced").show(ui, |ui| {
            let recovery = st.load.as_ref().map_or(st.settings.recovery, |l| l.settings.recovery);
            changed |= advanced_ui(ui, &mut st.settings, narrow, recovery);
        });
        egui::CollapsingHeader::new(RichText::new(crate::tl!("Site: department and altitude")).strong())
            .id_salt("hl_site")
            .show(ui, |ui| changed |= crate::climatemap::site_ui(ui, &mut st.settings, base_temps));
        if st.cooling {
            let g = cadcraft_doc::glazing_g(st.settings.glazing());
            changed |= cooling_ui(ui, &mut st.settings.cooling, g, drawn_north, narrow);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
                calc |= ui.button(crate::tl!("Calculate and write on the rooms")).clicked();
                refresh |= ui
                    .button(crate::tl!("Refresh from the plan"))
                    .on_hover_text(crate::tl!("Works everything out again from the plan as it is now. It is done by itself when the plan changes, unless the plan is too large."))
                    .clicked();
                if st.stale {
                    ui.label(RichText::new(crate::tl!("The plan has changed: refresh.")).color(Tokens::get().warn));
                }
                hand_over |= ui
                    .button(crate::tl!("Report to hand over (Excel)"))
                    .on_hover_text(crate::tl!("The results, every assumption with where it comes from, and the heating and cooling loads room by room."))
                    .clicked();
                thermal |= ui
                    .button(crate::tl!("Export for Thermal Calculation"))
                    .on_hover_text(crate::tl!(
                        "Writes a gbXML file, which most thermal and regulatory calculation programs read: the rooms, walls, windows, doors, floors and roofs with the U-values above. Calculates first, so that the file has these settings. No calculation program has opened such a file yet: check what it reads."
                    ))
                    .clicked();
                let wanted = |k| st.settings.emitters.kind == k || st.load.as_ref().is_some_and(|l| l.rooms.iter().any(|r| r.own_emitter == Some(k)));
                let to_place = !st.cooling && wanted(EmitterKind::Radiators);
                radiators |= to_place
                    && ui
                        .button(crate::tl!("Place the radiators"))
                        .on_hover_text(crate::tl!(
                            "Puts in each heated room the radiators its heating load asks for: under the windows, else along a free wall. A room that has radiators keeps them. Their power is about what steel panels give: check it on the maker's sheet."
                        ))
                        .clicked();
                if to_place {
                    let l = ui.label(crate::tl!("Panels"));
                    let list = egui::ComboBox::from_id_salt("hl_panels").width(50.0).selected_text(st.panels.name()).show_ui(ui, |ui| {
                        for p in cadcraft_doc::PanelType::ALL {
                            ui.selectable_value(&mut st.panels, p, p.name());
                        }
                    });
                    list.response.labelled_by(l.id);
                    number(ui, "Height", &mut st.panel_height, 200.0..=2500.0, 10.0, " mm");
                }
                let floor = !st.cooling && wanted(EmitterKind::Underfloor);
                floors |= floor
                    && ui
                        .button(crate::tl!("Place the heated floor"))
                        .on_hover_text(crate::tl!(
                            "Lays in each heated room the loops its heating load asks for, from the manifold and back: the widest spacing that gives the power without a floor too warm to walk on, round the sanitary fixtures and the fixed furniture. The manifold of the drawing is used, else one is put on a free wall. A room that has an emitter keeps it."
                        ))
                        .clicked();
                if floor {
                    use crate::palettes::floorloop::shape_label;
                    let l = ui.label(crate::tl!("Laying pattern"));
                    let list = egui::ComboBox::from_id_salt("hl_floor_shape").width(90.0).selected_text(crate::i18n::t(shape_label(st.floor_shape))).show_ui(ui, |ui| {
                        for s in [FloorShape::Spiral, FloorShape::Serpentine] {
                            ui.selectable_value(&mut st.floor_shape, s, crate::i18n::t(shape_label(s)));
                        }
                    });
                    list.response.labelled_by(l.id);
                    let l = ui.label(crate::tl!("Widest spacing"));
                    let list = egui::ComboBox::from_id_salt("hl_floor_pitch").width(70.0).selected_text(format!("{} mm", st.floor_pitch)).show_ui(ui, |ui| {
                        for p in [100, 150, 200, 250, 300] {
                            ui.selectable_value(&mut st.floor_pitch, p, format!("{p} mm"));
                        }
                    });
                    list.response.labelled_by(l.id);
                }
                find |= ui
                    .button(crate::tl!("Find the rooms on the plan"))
                    .on_hover_text(crate::tl!("For a plan drawn elsewhere: each room name becomes a space traced on the walls around it."))
                    .clicked();
                walls |= ui
                    .button(crate::tl!("Convert the walls of the plan"))
                    .on_hover_text(crate::tl!(
                        "For a plan drawn elsewhere: each pair of parallel lines 5 to 70 cm apart becomes a CADCraft wall as thick, the lines left as they are."
                    ))
                    .clicked();
                ui.checkbox(&mut st.shown_layers, crate::tl!("Every layer shown"))
                    .on_hover_text(crate::tl!("Turn off the layers that are not walls first, then the walls are read on every layer left on, whatever its name."));
                if let Some(m) = &st.message {
                    let c = if st.error { Tokens::get().warn } else { ui.visuals().text_color() };
                    ui.label(RichText::new(m).color(c));
                }
            });
        ui.separator();
        left_out_ui(ui, &st.settings, st.load.as_ref(), st.cooling);
        if let Some(l) = &st.load {
            ask = ask.take().or(crate::heatparts::warnings(ui, l, &st.air_units));
        }
        if st.cooling {
            if let Some(c) = &st.cool {
                cool_results_ui(ui, c, st.settings.cooling.storage, &st.units, st.outdoor.as_deref(), &st.dwelling_units, st.winter_unknown);
            }
        } else if let Some(l) = &st.load {
            let electric = l.rooms.iter().any(|r| r.emitter.electric_w.is_some());
            let models = app.session.doc().ok().filter(|_| electric).map(|d| d.available_equipment_models()).unwrap_or_default();
            row = results_ui(ui, l, st.away, &models);
        }
    });
    if changed || refresh {
        preview(app);
    }
    match ask {
        Some(crate::heatparts::Ask::Show(z)) => show_zone(app, z),
        Some(crate::heatparts::Ask::Room(z)) => create_room(app, z),
        None => {}
    }
    if let Some((style, slab)) = style {
        crate::wallstyledlg::open_at(app, &style, slab);
    }
    crate::stepsline::go(app, step);
    match row {
        Some(RowAsk::Emitter(room, kind)) => {
            if let Err(e) = app.run("spaceedit", json!({ "handles": [room.hex()], "emitter": kind }))
                && let Some(st) = app.heat_load_dlg.as_mut()
            {
                (st.message, st.error) = (Some(e), true);
            }
        }
        Some(RowAsk::Place(model)) => {
            app.session.last_used.equipment = cadcraft_engine::cmd::EquipmentLastUsed { kind: cadcraft_doc::EquipmentKind::Convector, model };
            app.start("equipmentadd");
        }
        None => {}
    }
    if calc {
        calculate(app);
    }
    if hand_over {
        report(app);
    }
    if thermal {
        export_thermal(app);
    }
    if radiators {
        place_radiators(app);
    }
    if floors {
        place_floors(app);
    }
    if find {
        find_rooms(app);
    }
    if walls {
        convert_walls(app);
    }
}

#[cfg(test)]
mod tests {
    /// The window sends the north only when one was typed: otherwise the drawing's north stays in charge.
    #[test]
    fn the_north_is_sent_only_when_typed() {
        let mut s = cadcraft_doc::HeatLoadSettings::default();
        assert!(super::params(&s)["north"].is_null());
        s.cooling.north_typed = true;
        assert!(super::params(&s)["north"].is_number());
    }
}
