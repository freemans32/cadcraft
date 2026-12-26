//! The Checks window: what looks wrong in the drawing, in three tabs. Plan (CHECKPLAN's list: openings that overlap or are too tall, empty walls,
//! rooms with no name), Rooms (ROOMCHECK: area and windows of each room against limits typed here) and Clashes (CLASHES: ducts through beams and
//! columns). Each row can be shown: its objects are selected and the view goes to them.

use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::emptyhint;
use crate::theme::Tokens;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Plan,
    Rooms,
    Clashes,
    Noise,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Plan, Tab::Rooms, Tab::Clashes, Tab::Noise];

    fn label(self) -> &'static str {
        match self {
            Tab::Plan => "Plan",
            Tab::Rooms => "Rooms",
            Tab::Clashes => "Clashes",
            Tab::Noise => "Noise",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub tab: Tab,
    pub plan: Option<Value>,
    pub rooms: Option<Value>,
    pub clashes: Option<Value>,
    pub noise: crate::noisetab::State,
    /// "bedroom=9; living=15": the smallest area of the rooms whose name has the text.
    pub minimums: String,
    pub daylight: String,
    pub clearance: String,
    /// The altitude to give to what has none, m; empty: the usual one.
    pub altitude: Option<String>,
    pub message: Option<String>,
    pub error: bool,
    /// What the check shown is about.
    pub counted: crate::quantitiesdlg::Scope,
}

/// Open the window on a tab and run its check.
pub fn show_tab(app: &mut CadApp, tab: Tab) {
    app.checks.tab = tab;
    app.ui.dialog = Some("checks".into());
    run(app, tab);
}

fn fail(app: &mut CadApp, e: String) {
    (app.checks.message, app.checks.error) = (Some(e), true);
}

/// The limits typed: `name=area` separated by `;`.
fn minimums(text: &str) -> Result<Vec<Value>, String> {
    text.split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            let (name, area) = t.split_once('=').ok_or_else(|| crate::tf!("A limit is written name=area, such as bedroom=9: {t}", t = t))?;
            let area: f64 = area.trim().replace(',', ".").parse().map_err(|_| crate::tf!("Not a number: {t}", t = area.trim()))?;
            Ok(json!({ "match": name.trim(), "areaM2": area }))
        })
        .collect()
}

fn number(text: &str) -> Result<Option<f64>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.replace(',', ".").parse().map(Some).map_err(|_| crate::tf!("Not a number: {t}", t = t))
}

fn run(app: &mut CadApp, tab: Tab) {
    app.checks.message = None;
    app.checks.counted = crate::quantitiesdlg::scope(app);
    let all = app.quantities.all_levels;
    let result = match tab {
        Tab::Plan => app.run("plancheck", json!({ "allLevels": all })).map(|v| app.checks.plan = Some(v)),
        Tab::Rooms => (|| {
            let mut p = json!({ "minimums": minimums(&app.checks.minimums)?, "allLevels": all });
            if let Some(d) = number(&app.checks.daylight)? {
                p["daylightRatio"] = json!(d);
            }
            app.run("roomcheck", p).map(|v| app.checks.rooms = Some(v))
        })(),
        Tab::Noise => crate::noisetab::run(app),
        Tab::Clashes => (|| {
            let mut p = json!({ "allLevels": all });
            if let Some(c) = number(&app.checks.clearance)? {
                p["clearance"] = json!(c);
            }
            app.run("clashes", p).map(|v| app.checks.clashes = Some(v))
        })(),
    };
    if let Err(e) = result {
        fail(app, e);
    }
}

/// Select the objects and go to them on the plan.
pub(crate) fn select_and_go(app: &mut CadApp, handles: Vec<Value>) -> Result<Value, String> {
    app.run("select", json!({ "handles": handles.clone() })).and_then(|_| app.run("zoom", json!({ "mode": "object", "handles": handles })))
}

/// Select the objects and go to them, or say why not.
fn show(app: &mut CadApp, handles: Vec<Value>) {
    if let Err(e) = select_and_go(app, handles) {
        fail(app, e);
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "openingOverlap" => "Two openings overlap",
        "openingOutside" => "An opening goes past its wall",
        "openingTooTall" => "An opening is taller than its wall",
        "wallEmpty" => "A wall has no height or no length",
        "roomUnnamed" => "A room has no name",
        "roomNoArea" => "A room has no area",
        "flexNotNeck" => "A flexible duct is not of the diameter of its terminal",
        "ceilingNotRoom" => "The false ceiling is not at the height of the room below",
        "roomNameTwice" => "Two rooms have the same name",
        "tooSmall" => "Smaller than the limit",
        "daylightLow" => "Windows under the limit",
        _ => "Other",
    }
}

fn strings(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn plan(app: &mut CadApp, ui: &mut egui::Ui) {
    let Some(r) = app.checks.plan.clone() else { return };
    let issues = strings(&r["issues"]);
    if issues.is_empty() {
        ui.label(crate::tl!("Nothing wrong found."));
    }
    let mut go = None;
    for i in &issues {
        ui.horizontal(|ui| {
            ui.label(format!("{} : {}", crate::i18n::t(kind_label(i["kind"].as_str().unwrap_or_default())), i["count"]));
            if ui.button(crate::tl!("Show")).clicked() {
                go = Some(strings(&i["handles"]));
            }
        });
    }
    if let Some(h) = go {
        show(app, h);
    }
}

fn rooms(app: &mut CadApp, ui: &mut egui::Ui) {
    let mut again = false;
    egui::Grid::new("checks_rooms_limits").num_columns(2).show(ui, |ui| {
        let l = ui.label(crate::tl!("Smallest areas (name=m², separated by ;)"));
        ui.add(egui::TextEdit::singleline(&mut app.checks.minimums).desired_width(300.0)).labelled_by(l.id);
        ui.end_row();
        let l = ui.label(crate::tl!("Smallest windows / floor ratio"));
        ui.add(egui::TextEdit::singleline(&mut app.checks.daylight).desired_width(80.0)).labelled_by(l.id);
        ui.end_row();
    });
    if ui.button(crate::tl!("Check again")).clicked() {
        again = true;
    }
    let warn = Tokens::get().warn;
    let mut go = None;
    if let Some(r) = app.checks.rooms.clone() {
        egui::Grid::new("checks_rooms").striped(true).num_columns(7).show(ui, |ui| {
            for h in ["Room", "Level", "Area (m²)", "Windows (m²)", "Windows / floor", "Problems", ""] {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for room in strings(&r["rooms"]) {
                let bad: Vec<&str> = room["issues"].as_array().map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect());
                ui.label(room["name"].as_str().unwrap_or_default());
                ui.label(room["level"].as_str().unwrap_or_default());
                ui.label(crate::ctrldlg::num(room["areaM2"].as_f64().unwrap_or(0.0)));
                ui.label(crate::ctrldlg::num(room["windowM2"].as_f64().unwrap_or(0.0)));
                ui.label(crate::ctrldlg::num(room["daylightRatio"].as_f64().unwrap_or(0.0)));
                let text = bad.iter().map(|k| crate::i18n::t(kind_label(k))).collect::<Vec<_>>().join(", ");
                ui.label(if bad.is_empty() { RichText::new(text) } else { RichText::new(text).color(warn) });
                if ui.button(crate::tl!("Show")).clicked() {
                    go = Some(vec![room["handle"].clone()]);
                }
                ui.end_row();
            }
        });
    }
    if let Some(h) = go {
        show(app, h);
    }
    if again {
        run(app, Tab::Rooms);
    }
}

fn met_label(kind: &str) -> &'static str {
    match kind {
        "duct" => "Duct",
        "pipe" => "Pipe",
        "trunking" => "Trunking",
        "unit" => "Unit",
        "beam" => "Beam",
        "lift" => "Lift",
        _ => "Column",
    }
}

/// The networks and the units that run into each other or into the structure.
fn runs(ui: &mut egui::Ui, r: &Value, altitude: &mut Option<String>, go: &mut Option<Vec<Value>>) -> bool {
    let mut fill = false;
    let met = strings(&r["runs"]);
    ui.strong(crate::tl!("Ducts, pipes, trunking and units between them"));
    ui.label(crate::tf!("{n} clash(es) among {c} elements whose altitude is known", n = met.len(), c = r["compared"]));
    if r["noAltitude"].as_u64().unwrap_or(0) > 0 {
        ui.label(
            RichText::new(crate::tf!("Not compared: {n} elements give no altitude. Type it in Properties.", n = r["noAltitude"]))
                .color(Tokens::get().warn),
        );
        ui.horizontal(|ui| {
            let l = ui.label(crate::tl!("Altitude of the underside (m)"));
            let usual = format!("{:.2}", cadcraft_doc::USUAL_ALTITUDE_MM / 1000.0);
            let typed = altitude.get_or_insert_default();
            ui.add(egui::TextEdit::singleline(typed).desired_width(80.0).hint_text(usual))
                .labelled_by(l.id)
                .on_hover_text(crate::tl!("Empty: 2.50 m, and each duct keeps the height worked out for it"));
            fill = ui.button(crate::tl!("Give an altitude to all that have none")).clicked();
        });
    }
    egui::Grid::new("checks_runs").striped(true).num_columns(4).show(ui, |ui| {
        for h in ["First", "Second", "Height shared (mm)", ""] {
            ui.strong(crate::i18n::t(h));
        }
        ui.end_row();
        for c in met {
            for k in 0..2 {
                ui.label(crate::i18n::t(met_label(c["kinds"][k].as_str().unwrap_or_default())));
            }
            ui.label(format!("{:.0}", c["shared"].as_f64().unwrap_or(0.0)));
            if ui.button(crate::tl!("Show")).clicked() {
                *go = Some(vec![c["a"].clone(), c["b"].clone()]);
            }
            ui.end_row();
        }
    });
    fill
}

/// Gives the altitude typed to what has none, compares again and says what was changed.
fn fill_altitudes(app: &mut CadApp) {
    let typed = app.checks.altitude.clone().unwrap_or_default();
    let made = number(&typed).and_then(|a| {
        app.run("altitudefill", {
            let all = app.quantities.all_levels;
            a.map_or(json!({ "allLevels": all }), |a| json!({ "altitude": a, "allLevels": all }))
        })
    });
    match made {
        Ok(r) => {
            run(app, Tab::Clashes);
            let left =
                crate::tf!("Left as they are: {d} sloping pipes, {u} units on the floor, on a wall or outdoors.", d = r["drains"], u = r["units"]);
            if app.checks.message.is_none() {
                let changed = crate::tf!("{n} elements were given the altitude.", n = r["changed"]);
                (app.checks.message, app.checks.error) = (Some(format!("{changed} {left}")), false);
            }
        }
        Err(e) => fail(app, e),
    }
}

fn clashes(app: &mut CadApp, ui: &mut egui::Ui) {
    let (mut again, mut fill) = (false, false);
    ui.horizontal(|ui| {
        let l = ui.label(crate::tl!("Room kept around the structure (mm)"));
        ui.add(egui::TextEdit::singleline(&mut app.checks.clearance).desired_width(80.0)).labelled_by(l.id);
        if ui.button(crate::tl!("Check again")).clicked() {
            again = true;
        }
    });
    let mut go = None;
    if let Some(r) = app.checks.clashes.clone() {
        fill = runs(ui, &r, &mut app.checks.altitude, &mut go);
        ui.add_space(8.0);
        ui.strong(crate::tl!("Ducts against the structure"));
        // With no column or beam, « 0 » would be read as a check that passed.
        if emptyhint::or_say(app, ui, &emptyhint::FRAME) {
            frame(ui, &r, &mut go);
        }
    }
    if let Some(h) = go {
        show(app, h);
    }
    if fill {
        fill_altitudes(app);
    } else if again {
        run(app, Tab::Clashes);
    }
}

/// The ducts that meet a beam or a column.
fn frame(ui: &mut egui::Ui, r: &Value, go: &mut Option<Vec<Value>>) {
    ui.label(crate::tf!("Certain: {c}, to confirm (a duct has no altitude): {u}", c = r["certain"], u = r["uncertain"]));
    egui::Grid::new("checks_clashes").striped(true).num_columns(5).show(ui, |ui| {
        for h in ["Duct", "Structure", "Tag", "Altitude known", ""] {
            ui.strong(crate::i18n::t(h));
        }
        ui.end_row();
        for c in strings(&r["clashes"]) {
            ui.label(c["duct"].as_str().unwrap_or_default());
            ui.label(crate::i18n::t(if c["kind"] == "beam" { "Beam" } else { "Column" }));
            ui.label(c["tag"].as_str().unwrap_or_default());
            ui.label(crate::i18n::t(if c["certain"] == true { "Yes" } else { "No" }));
            if ui.button(crate::tl!("Show")).clicked() {
                *go = Some(vec![c["duct"].clone(), c["other"].clone()]);
            }
            ui.end_row();
        }
    });
}

fn noise(app: &mut CadApp, ui: &mut egui::Ui) {
    let (go, again) = crate::noisetab::body(app, ui);
    if let Some(h) = go {
        show(app, h);
    }
    if again {
        run(app, Tab::Noise);
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    let warn = Tokens::get().warn;
    let tool = crate::detach::Tool { key: "checks", title: crate::tl!("Checks").to_string(), size: vec2(760.0, 480.0), raise: false, scroll: false };
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open_flag, |ui| {
        let tab = app.checks.tab;
        let mut chosen = tab;
        ui.horizontal(|ui| {
            for t in Tab::ALL {
                if ui.selectable_label(chosen == t, crate::i18n::t(t.label())).clicked() {
                    chosen = t;
                }
            }
        });
        crate::quantitiesdlg::scope_line(app, ui);
        if let Some(m) = app.checks.message.clone() {
            ui.label(if app.checks.error { RichText::new(m).color(warn) } else { RichText::new(m) });
        }
        ui.separator();
        if chosen != tab || app.checks.counted != crate::quantitiesdlg::scope(app) {
            app.checks.tab = chosen;
            run(app, chosen);
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // With nothing to check, « nothing wrong found » would be read as a check that passed.
            let tab = app.checks.tab;
            let reads: &[&emptyhint::Reads] = match tab {
                Tab::Plan => &[&emptyhint::ARCHITECTURE],
                Tab::Rooms => &[&emptyhint::ROOMS],
                Tab::Clashes => &[&emptyhint::NETWORKS],
                Tab::Noise => &[&emptyhint::DUCTS, &emptyhint::ROOMS],
            };
            if !reads.iter().all(|r| emptyhint::or_say(app, ui, r)) {
                return;
            }
            match tab {
                Tab::Plan => plan(app, ui),
                Tab::Rooms => rooms(app, ui),
                Tab::Clashes => clashes(app, ui),
                Tab::Noise => noise(app, ui),
            }
        });
    });
    app.detached = detached;
}
