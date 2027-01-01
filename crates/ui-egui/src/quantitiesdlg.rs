//! The Quantities window: one window with a tab for each trade (Architecture, Structure, HVAC and plumbing, Electricity, Photovoltaic, Controls). The HVAC,
//! electrical and controls tabs are the bodies of their own takeoffs ([`takeoffdlg`], [`elecdlg`], [`ctrldlg`]); the Architecture and Structure
//! tabs show what ARCHTAKEOFF and STRUCTTAKEOFF return, so no count is made twice. The commands that used to open a window each open this one on
//! their tab.

use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::emptyhint;
use crate::theme::Tokens;

/// The trades of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Architecture,
    Structure,
    Hvac,
    Elec,
    Pv,
    Controls,
    Losses,
    Circuits,
}

impl Tab {
    const ALL: [Tab; 8] = [Tab::Architecture, Tab::Structure, Tab::Hvac, Tab::Elec, Tab::Pv, Tab::Controls, Tab::Losses, Tab::Circuits];

    fn label(self) -> &'static str {
        match self {
            Tab::Architecture => "Architecture",
            Tab::Structure => "Structure",
            Tab::Hvac => "HVAC and plumbing",
            Tab::Elec => "Electricity",
            Tab::Pv => "Photovoltaic",
            Tab::Controls => "Controls",
            Tab::Losses => "Pressure by room",
            Tab::Circuits => "Water circuits",
        }
    }
}

/// What the window keeps: the tab shown, and the two tabs that have no window of their own before.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub tab: Tab,
    pub raise: bool,
    /// What the last count of the Architecture and Structure tabs returned.
    pub arch: Option<Value>,
    pub structure: Option<Value>,
    pub losses: Option<Value>,
    pub arch_path: String,
    pub struct_path: String,
    /// The phase counted: all, new, existing or demolish.
    pub phase: String,
    pub message: Option<String>,
    pub error: bool,
    /// Whether the counts and the checks take the whole building, not the current level alone.
    pub all_levels: bool,
    /// What the counts shown are about.
    pub counted: Scope,
}

/// The level counted, or none for the whole building.
pub type Scope = Option<String>;

/// What a count made now is about.
pub(crate) fn scope(app: &CadApp) -> Scope {
    if app.quantities.all_levels { None } else { app.session.doc().ok()?.current_level().map(|l| l.name.clone()) }
}

/// Says what is counted, with the choice between the current level and the whole building when there is one.
pub(crate) fn scope_line(app: &mut CadApp, ui: &mut egui::Ui) {
    let Ok(d) = app.session.doc() else { return };
    if d.levels.is_empty() {
        return;
    }
    let level = d.current_level().map(|l| l.name.clone());
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Counted"));
        match level {
            Some(l) => {
                ui.selectable_value(&mut app.quantities.all_levels, false, crate::tf!("Level {l}", l = l));
                ui.selectable_value(&mut app.quantities.all_levels, true, crate::tl!("Whole building"));
            }
            None => {
                ui.label(crate::tl!("Whole building"));
            }
        }
    });
}

/// Counts again what was counted for another level.
fn follow_level(app: &mut CadApp) {
    let now = scope(app);
    if app.quantities.counted == now {
        return;
    }
    app.quantities.counted = now;
    if app.quantities.arch.is_some() {
        refresh_arch(app);
    }
    if app.quantities.structure.is_some() {
        refresh_structure(app);
    }
    if app.quantities.losses.is_some() {
        refresh_losses(app);
    }
    if app.pv_dlg.takeoff.is_some() {
        crate::pvdlg::refresh(app);
    }
    if app.takeoff_dlg.is_some() {
        crate::takeoffdlg::refresh(app);
    }
    if app.elec_dlg.is_some() {
        crate::elecdlg::refresh(app);
    }
    if app.ctrl_dlg.is_some() {
        crate::ctrldlg::refresh(app);
    }
}

/// Open the window on a tab: the tab counts again.
pub fn show_tab(app: &mut CadApp, tab: Tab) {
    app.quantities.tab = tab;
    app.quantities.raise = true;
    app.quantities.message = None;
    app.ui.dialog = Some("quantities".into());
    follow_level(app);
    match tab {
        Tab::Architecture => refresh_arch(app),
        Tab::Structure => refresh_structure(app),
        Tab::Losses => refresh_losses(app),
        Tab::Circuits => crate::circuitdlg::refresh(app),
        Tab::Pv => crate::pvdlg::refresh(app),
        Tab::Hvac | Tab::Elec | Tab::Controls => {}
    }
}

/// Open on the Architecture tab (the QUANTITIES command).
pub fn open(app: &mut CadApp) {
    show_tab(app, Tab::Architecture);
}

pub(crate) fn lang() -> &'static str {
    if crate::i18n::current_language() == "fr" { "fr" } else { "en" }
}

/// OPENINGDIMS chosen or typed: the tags take the language of the interface.
pub fn dimension_openings(app: &mut CadApp) {
    match app.run("openingdims", json!({ "lang": lang() })) {
        Ok(r) => app.session.echo(crate::tf!("Opening dimensions: {d} dimensions, {t} tags", d = n(&r, "dimensions"), t = n(&r, "tags"))),
        Err(e) => app.session.echo(e),
    }
}

/// WALLHOLES chosen or typed: the labels take the language of the interface, and the command line says what was drawn.
pub fn draw_wall_holes(app: &mut CadApp) {
    match app.run("wallholes", json!({ "lang": lang() })) {
        Ok(r) => {
            let count = r["holes"].as_array().map_or(0, Vec::len);
            app.session.echo(crate::tf!("Holes in the walls: {n} drawn, {check} to check (an altitude is missing)", n = count, check = n(&r, "toCheck")));
        }
        Err(e) => app.session.echo(e),
    }
}

fn phase(app: &CadApp) -> &str {
    if app.quantities.phase.is_empty() { "all" } else { &app.quantities.phase }
}

fn refresh_arch(app: &mut CadApp) {
    match app.run("archtakeoff", json!({ "lang": lang(), "phase": phase(app), "allLevels": app.quantities.all_levels })) {
        Ok(v) => app.quantities.arch = Some(v),
        Err(e) => (app.quantities.message, app.quantities.error) = (Some(e), true),
    }
}

fn refresh_losses(app: &mut CadApp) {
    match app.run("roomloss", json!({ "allLevels": app.quantities.all_levels })) {
        Ok(v) => app.quantities.losses = Some(v),
        Err(e) => (app.quantities.message, app.quantities.error) = (Some(e), true),
    }
}

fn losses(app: &mut CadApp, ui: &mut egui::Ui) {
    if ui.button(crate::tl!("Count again")).clicked() {
        refresh_losses(app);
    }
    let Some(mut t) = app.quantities.losses.clone() else { return };
    for list in ["networks", "rooms", "dampers"] {
        for row in t[list].as_array_mut().into_iter().flatten() {
            row["air"] = json!(crate::i18n::t(crate::palettes::building::air_label(row["air"].as_str().unwrap_or(""))));
        }
    }
    let mut go = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.label(crate::tl!("The loss from the unit to the least favoured terminal of each room; the margin is what the damper of the room has to take up."));
        crate::ctrldlg::table(
            ui,
            "loss_networks",
            "Networks",
            &["Unit", "Air", "Required pressure (Pa)"],
            rows(&t, "networks", &[("unit", false), ("air", false), ("requiredPa", true)]),
        );
        crate::ctrldlg::table(
            ui,
            "loss_rooms",
            "Rooms",
            &["Room", "Unit", "Air", "Terminals", "Flow (m³/h)", "Worst loss (Pa)", "Margin (Pa)", "Level"],
            rows(&t, "rooms", &[("room", false), ("unit", false), ("air", false), ("terminals", true), ("flowM3h", true), ("worstPa", true), ("marginPa", true), ("level", false)]),
        );
        go = damper_settings(ui, &t);
    });
    if let Some(h) = go
        && let Err(e) = crate::checksdlg::select_and_go(app, vec![h])
    {
        (app.quantities.message, app.quantities.error) = (Some(e), true);
    }
}

/// What each branch with pressure to spare has to absorb; the object to go to, when one was asked.
fn damper_settings(ui: &mut egui::Ui, t: &Value) -> Option<Value> {
    let list = t["dampers"].as_array().filter(|d| !d.is_empty())?;
    let mut go = None;
    egui::CollapsingHeader::new(RichText::new(crate::tl!("Damper settings")).strong()).id_salt("loss_dampers").default_open(true).show(ui, |ui| {
        ui.label(crate::tl!("What to absorb on each branch so that every terminal gets its flow. The opening of the blade is then read on the chart of the damper's maker, with its flow and its pressure or its ζ."));
        egui::Grid::new("loss_dampers_grid").striped(true).num_columns(9).show(ui, |ui| {
            for h in ["Unit", "Air", "Rooms", "Section", "Flow (m³/h)", "To absorb (Pa)", "ζ", "Where", ""] {
                ui.strong(crate::i18n::t(h));
            }
            ui.end_row();
            for d in list {
                ui.label(s(d, "unit"));
                ui.label(s(d, "air"));
                ui.label(s(d, "rooms"));
                ui.label(s(d, "size"));
                ui.label(n(d, "flowM3h"));
                ui.strong(n(d, "absorbPa"));
                ui.label(n(d, "zeta"));
                if d["byItself"] == true {
                    ui.label(crate::tl!("Held by the flow module"));
                } else if d["damper"] == true {
                    ui.label(crate::tl!("Damper drawn"));
                } else if d["atTerminal"] == true {
                    ui.label(crate::tl!("At the terminal itself"));
                } else {
                    ui.label(RichText::new(crate::tl!("No damper drawn: to add")).color(crate::theme::Tokens::get().warn));
                }
                if ui.small_button(crate::tl!("Show")).clicked() {
                    go = Some(d["handle"].clone());
                }
                ui.end_row();
            }
        });
    });
    go
}

fn refresh_structure(app: &mut CadApp) {
    match app.run("structtakeoff", json!({ "phase": phase(app), "allLevels": app.quantities.all_levels })) {
        Ok(v) => app.quantities.structure = Some(v),
        Err(e) => (app.quantities.message, app.quantities.error) = (Some(e), true),
    }
}

/// Write the tab's file, `.xlsx` or `.csv`.
fn export(app: &mut CadApp, command: &str, extension: &str) {
    let path = if command == "archtakeoff" { app.quantities.arch_path.clone() } else { app.quantities.struct_path.clone() };
    let path = std::path::Path::new(&path).with_extension(extension).display().to_string();
    let mut params = json!({ "path": path, "phase": phase(app), "allLevels": app.quantities.all_levels });
    if command == "archtakeoff" {
        params["lang"] = json!(lang());
    }
    let r = app.run(command, params);
    if command == "archtakeoff" {
        app.quantities.arch_path = path.clone();
    } else {
        app.quantities.struct_path = path.clone();
    }
    match r {
        Ok(v) => (app.quantities.message, app.quantities.error) = (Some(crate::tf!("Written: {path}", path = v["path"].as_str().unwrap_or(&path))), false),
        Err(e) => (app.quantities.message, app.quantities.error) = (Some(e), true),
    }
}

/// A number of the answer, as text.
fn n(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::Number(x) => crate::ctrldlg::num(x.as_f64().unwrap_or(0.0)),
        _ => String::new(),
    }
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

/// The rows of a list of the answer, one cell for each (key, is a number) of `cols`.
/// [`rows`] with the columns `said`, texts of the program, in the interface language.
fn said_rows(v: &Value, list: &str, cols: &[(&str, bool)], said: &[usize]) -> Vec<Vec<String>> {
    let mut all = rows(v, list, cols);
    for r in &mut all {
        for c in said {
            if let Some(cell) = r.get_mut(*c) {
                *cell = crate::i18n::report(cell);
            }
        }
    }
    all
}

fn rows(v: &Value, list: &str, cols: &[(&str, bool)]) -> Vec<Vec<String>> {
    v[list].as_array().map_or_else(Vec::new, |a| a.iter().map(|q| cols.iter().map(|(k, num)| if *num { n(q, k) } else { s(q, k) }).collect()).collect())
}

/// The rows of the metalwork: its names in the interface language, and each part of its details that has a name.
fn metalwork_rows(t: &Value) -> Vec<Vec<String>> {
    let cols = [("object", false), ("item", false), ("detail", false), ("count", true), ("lengthM", true), ("areaM2", true), ("massKg", true)];
    said_rows(t, "metalwork", &cols, &[0, 1, 2])
}

/// The rows of the openings, `r`, with the words of the kinds, the styles and the shutters.
fn opening_rows(t: &Value, r: &[Vec<String>]) -> Vec<Vec<String>> {
    let known: Vec<cadcraft_doc::OpeningQuantity> = serde_json::from_value(t["openings"].clone()).unwrap_or_default();
    let mut all = r.to_vec();
    for (r, q) in all.iter_mut().zip(&known) {
        for (i, label) in [(1, q.kind_label()), (2, q.style_label()), (9, q.shutter_label())] {
            if let Some(cell) = r.get_mut(i) {
                *cell = crate::i18n::t(label).to_string();
            }
        }
    }
    all
}

fn file_bar(ui: &mut egui::Ui, path: &mut String, refresh: &mut bool, excel: &mut bool, csv: &mut bool) {
    ui.horizontal(|ui| {
        if ui.button(crate::tl!("Count again")).clicked() {
            *refresh = true;
        }
        let label = ui.label(crate::tl!("File"));
        ui.add(egui::TextEdit::singleline(path).desired_width(260.0)).labelled_by(label.id);
        if ui.button(crate::tl!("Export Excel")).clicked() {
            *excel = true;
        }
        if ui.button(crate::tl!("Export CSV")).clicked() {
            *csv = true;
        }
    });
}

fn architecture(app: &mut CadApp, ui: &mut egui::Ui) {
    if app.quantities.arch_path.is_empty() {
        app.quantities.arch_path = "architecture.xlsx".into();
    }
    let (mut refresh, mut excel, mut csv) = (false, false, false);
    file_bar(ui, &mut app.quantities.arch_path, &mut refresh, &mut excel, &mut csv);
    let t = app.quantities.arch.clone();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let Some(t) = &t else { return };
        let tot = &t["totals"];
        ui.label(crate::tf!(
            "Walls: {len} m, {area} m² net, {vol} m³; doors: {d}, windows: {w}, bays: {b}; rooms: {r} m²; furniture: {f}",
            len = n(tot, "wallLengthM"),
            area = n(tot, "wallNetM2"),
            vol = n(tot, "wallVolumeM3"),
            d = n(tot, "doors"),
            w = n(tot, "windows"),
            b = n(tot, "bays"),
            r = n(tot, "roomAreaM2"),
            f = n(tot, "furniture")
        ));
        crate::ctrldlg::table(
            ui,
            "arch_walls",
            "Walls by style",
            &["Style", "Count", "Length (m)", "Gross area (m²)", "Openings (m²)", "Net area (m²)", "Volume (m³)"],
            said_rows(t, "walls", &[("style", false), ("count", true), ("lengthM", true), ("grossM2", true), ("openingsM2", true), ("netM2", true), ("volumeM3", true)], &[0]),
        );
        crate::ctrldlg::table(
            ui,
            "arch_layers",
            "Wall layers",
            &["Style", "Layer", "Thickness (mm)", "Area (m²)", "Volume (m³)", "Pieces", "Pieces in posts", "Posts"],
            said_rows(t, "wallLayers", &[("style", false), ("layer", false), ("thicknessMm", true), ("areaM2", true), ("volumeM3", true), ("pieces", true), ("postPieces", true), ("posts", true)], &[0, 1]),
        );
        crate::ctrldlg::table(
            ui,
            "arch_studs",
            "Studs of the framed walls",
            &["Style", "Role", "Component", "Width (mm)", "Depth (mm)", "Length (mm)", "Count", "Total length (m)"],
            {
                let mut v = said_rows(t, "studs", &[("style", false), ("component", false), ("component", false), ("widthMm", true), ("depthMm", true), ("lengthMm", true), ("count", true), ("totalLengthM", true)], &[0, 2]);
                let rail = |i: usize| t["studs"][i]["rail"].as_bool().unwrap_or(false);
                for (i, r) in v.iter_mut().enumerate() {
                    if let Some(cell) = r.get_mut(1) {
                        *cell = crate::i18n::t(if rail(i) { "Rails" } else { "Studs" }).to_string();
                    }
                }
                v
            },
        );
        crate::ctrldlg::table(
            ui,
            "arch_openings",
            "Doors and windows",
            &["Tag", "Type", "Style", "Width (mm)", "Height (mm)", "Sill (mm)", "Count", "Area (m²)", "Fire rating", "Shutter"],
            opening_rows(t, &rows(t, "openings", &[("tag", false), ("kind", false), ("style", false), ("widthMm", true), ("heightMm", true), ("sillMm", true), ("count", true), ("areaM2", true), ("fire", false), ("shutter", false)])),
        );
        let mut sills = rows(t, "sills", &[("kind", false), ("count", true), ("lengthM", true)]);
        for kind in sills.iter_mut().filter_map(|r| r.first_mut()) {
            *kind = crate::i18n::t(cadcraft_doc::SillKind::parse(kind).unwrap_or_default().label()).to_string();
        }
        crate::ctrldlg::table(ui, "arch_sills", "Outer sills", &["Type", "Count", "Length (m)"], sills);
        crate::ctrldlg::table(
            ui,
            "arch_rooms",
            "Rooms",
            &["Room", "Area (m²)", "Perimeter (m)", "Height (m)", "Volume (m³)", "Wall area (m²)", "Level"],
            rows(t, "rooms", &[("name", false), ("areaM2", true), ("perimeterM", true), ("heightM", true), ("volumeM3", true), ("wallM2", true), ("level", false)]),
        );
        crate::ctrldlg::table(ui, "arch_furniture", "Furniture", &["Furniture", "Width (mm)", "Depth (mm)", "Count"], said_rows(t, "furniture", &[("name", false), ("widthMm", true), ("depthMm", true), ("count", true)], &[0]));
    });
    if refresh {
        refresh_arch(app);
    }
    if excel {
        export(app, "archtakeoff", "xlsx");
    }
    if csv {
        export(app, "archtakeoff", "csv");
    }
}

fn structure(app: &mut CadApp, ui: &mut egui::Ui) {
    if app.quantities.struct_path.is_empty() {
        app.quantities.struct_path = "structure.xlsx".into();
    }
    let (mut refresh, mut excel, mut csv) = (false, false, false);
    file_bar(ui, &mut app.quantities.struct_path, &mut refresh, &mut excel, &mut csv);
    let t = app.quantities.structure.clone();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let Some(t) = &t else { return };
        ui.label(crate::tf!(
            "Steel: {kg} kg, concrete: {c} m³; slabs: {a} m², {v} m³; stairs: {st}, railings: {r} ({rl} m)",
            kg = n(t, "steelKg"),
            c = n(t, "concreteM3"),
            a = n(t, "slabAreaM2"),
            v = n(t, "slabVolumeM3"),
            st = n(t, "stairs"),
            r = n(t, "railings"),
            rl = n(t, "railingLengthM")
        ));
        let section = [("section", false), ("count", true), ("lengthM", true), ("massKg", true), ("volumeM3", true)];
        let heads = ["Section", "Count", "Length (m)", "Mass (kg)", "Volume (m³)"];
        crate::ctrldlg::table(ui, "struct_columns", "Structural columns", &heads, rows(t, "columns", &section));
        crate::ctrldlg::table(ui, "struct_beams", "Beams", &heads, rows(t, "beams", &section));
        let mut slabs =
            rows(t, "slabs", &[("kind", false), ("style", false), ("count", true), ("areaM2", true), ("volumeM3", true), ("holes", true), ("holesAreaM2", true)]);
        for r in &mut slabs {
            if let [kind, style, ..] = r.as_mut_slice() {
                let name = cadcraft_doc::SlabKind::parse(kind).unwrap_or_default().label();
                (*kind, *style) = (crate::i18n::t(name).to_string(), crate::i18n::style(style));
            }
        }
        crate::ctrldlg::table(
            ui,
            "struct_slabs",
            "Slabs",
            &["Kind", "Style", "Count", "Area (m²)", "Volume (m³)", "Openings", "Openings area (m²)"],
            slabs,
        );
        if t["slabLayers"].as_array().is_some_and(|a| !a.is_empty()) {
            crate::ctrldlg::table(
                ui,
                "struct_slab_layers",
                "Slab layers",
                &["Material", "Thickness (mm)", "Area (m²)", "Volume (m³)"],
                said_rows(t, "slabLayers", &[("layer", false), ("thicknessMm", true), ("areaM2", true), ("volumeM3", true)], &[0]),
            );
        }
        let mut parts = rows(t, "panelParts", &[("part", false), ("panelMm", true), ("count", true), ("lengthM", true)]);
        for part in parts.iter_mut().filter_map(|r| r.first_mut()) {
            *part = crate::i18n::t(part).to_string();
        }
        crate::ctrldlg::table(ui, "struct_panel_parts", "Parts of the cold room panels", &["Part", "Panel (mm)", "Count", "Length (m)"], parts);
        for text in t["panelNotes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            ui.label(egui::RichText::new(format!("⚠ {}", crate::i18n::t(text))).color(ui.visuals().warn_fg_color));
        }
        crate::ctrldlg::table(
            ui,
            "struct_ceilings",
            "Ceilings",
            &["Ceiling", "Tile", "Whole tiles", "Cut tiles", "Area (m²)"],
            rows(t, "ceilings", &[("name", false), ("tile", false), ("whole", true), ("cut", true), ("areaM2", true)]),
        );
        if t["roofs"].as_u64().unwrap_or(0) > 0 {
            ui.label(crate::tf!("Roofs: {n}, {plan} m² in plan, {slope} m² of slope", n = n(t, "roofs"), plan = n(t, "roofPlanM2"), slope = n(t, "roofAreaM2")));
        }
        if t["metalwork"].is_array() {
            // What makes the ceilings and the floors apart from the railings.
            let (inside, works): (Vec<_>, Vec<_>) =
                t["metalwork"].as_array().into_iter().flatten().cloned().partition(|q| matches!(q["object"].as_str(), Some("Ceiling" | "Slab")));
            for (id, title, list) in [("struct_metalwork", "Railings and metalwork", works), ("struct_inside", "Ceilings and floors", inside)] {
                if !list.is_empty() {
                    let columns = ["Object", "Part", "Type", "Count", "Length (m)", "Area (m²)", "Mass (kg)"];
                    crate::ctrldlg::table(ui, id, title, &columns, metalwork_rows(&serde_json::json!({ "metalwork": list })));
                }
            }
        }
        if t["timber"].is_array() {
            let mut list = rows(
                t,
                "timber",
                &[("part", false), ("section", false), ("class", false), ("count", true), ("lengthM", true), ("volumeM3", true), ("massKg", true)],
            );
            for part in list.iter_mut().filter_map(|r| r.first_mut()) {
                *part = crate::i18n::t(part).to_string();
            }
            crate::ctrldlg::table(
                ui,
                "struct_timber",
                "Roof frames",
                &["Part", "Section", "Class", "Count", "Length (m)", "Volume (m³)", "Mass (kg)"],
                list,
            );
        }
        if t["pergolas"].is_array() {
            crate::ctrldlg::table(
                ui,
                "struct_pergolas",
                "Pergolas",
                &["Pergola", "Width (mm)", "Depth (mm)", "Area (m²)", "Posts", "Beams (m)", "Blades", "Length of blades (m)"],
                rows(
                    t,
                    "pergolas",
                    &[
                        ("name", false),
                        ("widthMm", true),
                        ("depthMm", true),
                        ("areaM2", true),
                        ("posts", true),
                        ("beamM", true),
                        ("blades", true),
                        ("bladeM", true),
                    ],
                ),
            );
        }
        if t["curtainWalls"].as_u64().unwrap_or(0) > 0 {
            ui.label(crate::tf!(
                "Curtain walls: {n}, {p} panels, {a} m², mullions {m} m, transoms {t} m",
                n = n(t, "curtainWalls"),
                p = n(t, "curtainPanels"),
                a = n(t, "curtainAreaM2"),
                m = n(t, "curtainMullionM"),
                t = n(t, "curtainTransomM")
            ));
        }
    });
    if refresh {
        refresh_structure(app);
    }
    if excel {
        export(app, "structtakeoff", "xlsx");
    }
    if csv {
        export(app, "structtakeoff", "csv");
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    let warn = Tokens::get().warn;
    let raise = std::mem::take(&mut app.quantities.raise);
    let tool = crate::detach::Tool { key: "quantities", title: crate::tl!("Quantities").to_string(), size: vec2(880.0, 600.0), raise, scroll: false };
    let steps = crate::stepsline::of(app, ctx);
    let mut step = None;
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open_flag, |ui| {
        // A tab opened by hand reads the drawing the first time it is shown.
        let tab = app.quantities.tab;
        let here = if tab == Tab::Losses { crate::stepsline::Step::Network } else { crate::stepsline::Step::Quantities };
        step = step.or(crate::stepsline::line(ui, &steps, here));
        let mut chosen = tab;
        ui.horizontal(|ui| {
            for t in Tab::ALL {
                if ui.selectable_label(chosen == t, crate::i18n::t(t.label())).clicked() {
                    chosen = t;
                }
            }
        });
        if app.quantities.tab != Tab::Circuits {
            scope_line(app, ui);
            follow_level(app);
        }
        if matches!(app.quantities.tab, Tab::Architecture | Tab::Structure) {
            let before = phase(app).to_string();
            ui.horizontal(|ui| {
                ui.label(crate::tl!("Phase"));
                for (id, label) in [("all", "All"), ("new", "New"), ("existing", "Existing"), ("demolish", "To demolish")] {
                    if ui.selectable_label(before == id, crate::i18n::t(label)).clicked() {
                        app.quantities.phase = id.to_string();
                    }
                }
            });
            if phase(app) != before {
                refresh_arch(app);
                refresh_structure(app);
            }
        }
        if let Some(m) = app.quantities.message.clone() {
            ui.label(if app.quantities.error { RichText::new(m).color(warn) } else { RichText::new(m) });
        }
        ui.separator();
        if chosen != tab {
            app.quantities.tab = chosen;
            app.quantities.message = None;
            match chosen {
                Tab::Architecture => refresh_arch(app),
                Tab::Structure => refresh_structure(app),
                Tab::Losses => refresh_losses(app),
                Tab::Circuits => crate::circuitdlg::refresh(app),
                Tab::Pv => crate::pvdlg::refresh(app),
                Tab::Hvac if app.takeoff_dlg.is_none() => crate::takeoffdlg::open_tab(app),
                Tab::Elec if app.elec_dlg.is_none() => crate::elecdlg::open_tab(app),
                Tab::Controls if app.ctrl_dlg.is_none() => crate::ctrldlg::open_tab(app),
                _ => {}
            }
        }
        let reads = match app.quantities.tab {
            Tab::Architecture => &emptyhint::ARCHITECTURE,
            Tab::Structure => &emptyhint::STRUCTURE,
            Tab::Hvac => &emptyhint::HVAC,
            Tab::Elec => &emptyhint::ELECTRICITY,
            Tab::Pv => &emptyhint::PHOTOVOLTAIC,
            Tab::Controls => &emptyhint::CONTROLS,
            Tab::Losses => &emptyhint::DUCTS,
            Tab::Circuits => &emptyhint::PIPES,
        };
        emptyhint::or_say(app, ui, reads);
        match app.quantities.tab {
            Tab::Architecture => architecture(app, ui),
            Tab::Structure => structure(app, ui),
            Tab::Hvac => crate::takeoffdlg::body(app, ui),
            Tab::Elec => crate::elecdlg::body(app, ui),
            Tab::Pv => crate::pvdlg::body(app, ui),
            Tab::Controls => crate::ctrldlg::body(app, ui),
            Tab::Losses => losses(app, ui),
            Tab::Circuits => crate::circuitdlg::body(app, ui),
        }
    });
    app.detached = detached;
    crate::stepsline::go(app, step);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counts_follow_the_current_level_and_the_whole_building_can_be_asked_for() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        app.run("new", json!({})).unwrap();
        for (name, y) in [("Ground", 0.0), ("First", 9000.0)] {
            app.run("leveladd", json!({ "name": name })).unwrap();
            app.run("levelcurrent", json!({ "name": name })).unwrap();
            app.run("walladd", json!({ "points": [[0.0, y], [5000.0, y]] })).unwrap();
        }
        let walls = |app: &CadApp| app.quantities.arch.as_ref().unwrap()["totals"]["wallLengthM"].as_f64().unwrap();
        open(&mut app);
        let one = walls(&app);
        let frame = |app: &mut CadApp| {
            let ctx = egui::Context::default();
            ctx.run_ui(egui::RawInput::default(), |ui| dialog(app, ui.ctx(), &mut true)).textures_delta.clear();
        };
        app.quantities.all_levels = true;
        frame(&mut app);
        assert!(one > 0.0 && walls(&app) > one, "the whole building");
        app.quantities.all_levels = false;
        frame(&mut app);
        assert_eq!(walls(&app), one, "the current level again");
    }

    /// A cold room's walls and ceiling: the file says the program's words in French and keeps the user's.
    #[test]
    fn the_files_are_written_in_the_language_of_the_interface() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        app.run("new", json!({})).unwrap();
        let axis = json!([[0.0, 0.0], [4000.0, 0.0], [4000.0, 3000.0], [0.0, 3000.0]]);
        app.run("walladd", json!({ "points": axis, "closed": true, "style": "Cold room panel, polyurethane" })).unwrap();
        app.run("slabadd", json!({ "points": axis, "style": "Cold room ceiling panel" })).unwrap();
        let dir = std::env::temp_dir().join(format!("cadcraft-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = String::new();
        crate::i18n::with_language("fr", || {
            for command in ["archtakeoff", "structtakeoff"] {
                let path = dir.join(format!("{command}.csv"));
                app.run(command, json!({ "path": path.display().to_string() })).unwrap();
                text += &std::fs::read_to_string(&path).unwrap();
            }
        });
        std::fs::remove_dir_all(&dir).unwrap();
        for word in ["Cold room", "Walls", "Slab", "Length", "Panel part", "panel"] {
            assert!(!text.contains(word), "{word} in {text}");
        }
        assert!(text.contains(crate::i18n::with_language("fr", || crate::i18n::t("Slab").to_string()).as_str()), "{text}");
    }
}
