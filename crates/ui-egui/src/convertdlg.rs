//! The Convert Existing Drawing window (DUCTCONVERT typed with no parameters, or the HVAC tab): one
//! tab for the layers (ducts, pipes, refrigerant links), one for the blocks (terminals, units,
//! accessories). What is ticked is selected on the drawing, then converted. Everything goes through
//! DUCTCONVERT, SELECT and LAYER.SET.

mod colors;
mod offices;
mod others;

pub use offices::Store;

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_color::Color;
use cadcraft_doc::EntityKind;
use egui::{RichText, Sense, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The most disagreeing labels listed.
const MAX_WARNINGS: usize = 50;

/// One layer that holds objects in model space.
#[derive(Clone, Debug)]
struct Row {
    name: String,
    color: Color,
    on: bool,
    frozen: bool,
    objects: usize,
    /// The ducts DUCTCONVERT finds on it; `None`: too many lines to read.
    ducts: Option<u64>,
    /// The air its name or its runs seem to carry (`auto`: nothing says).
    air: String,
    /// What its name says it holds: a pipe service, devices drawn as circles (`control:…`), `ignore`, else `auto` (ducts).
    guess: String,
    /// Its circles (the symbols of devices drawn by hand).
    circles: u64,
    /// What the plan conversion reads of its name and content: a role id, how (`name`, `content`, `none`) and what is doubtful.
    plan: Detected,
}

/// What the plan conversion detected for a layer or a block.
#[derive(Clone, Debug, Default)]
struct Detected {
    role: String,
    how: String,
    doubt: Option<String>,
}

impl Detected {
    fn of(v: &Value) -> Detected {
        Detected {
            role: v["role"].as_str().unwrap_or("none").to_string(),
            how: v["how"].as_str().unwrap_or("none").to_string(),
            doubt: v["doubt"].as_str().map(str::to_string),
        }
    }
    /// A role the plan conversion makes objects of (not « leave it », not none, not HVAC, which the rest of the window handles).
    fn building(&self) -> Option<&str> {
        is_plan(&self.role).then_some(self.role.as_str())
    }
    /// A block that is one wall, one slab… of a plan exported from a model: it is converted with its layer, and has no choice of its own.
    fn element(&self) -> bool {
        cadcraft_engine::plan_roles().iter().any(|r| r.id == self.role && !r.blocks)
    }
}

impl Row {
    /// Whether it holds something shown: what is on a layer turned off or frozen is not converted unless asked for (a conversion leaves the
    /// originals there).
    fn seen(&self) -> bool {
        self.objects > 0 && self.on && !self.frozen
    }
}

/// Whether `kind` is made by the plan conversion (a wall, a roof, a piece of furniture…) and not by DUCTCONVERT.
fn is_plan(kind: &str) -> bool {
    cadcraft_engine::plan_roles().iter().any(|r| r.id == kind)
}

/// The kinds a layer can be converted as: the HVAC ones of the window, then what the plan conversion knows (so a new tool appears here by itself).
fn layer_kinds() -> &'static [(&'static str, &'static str)] {
    static KINDS: std::sync::OnceLock<Vec<(&'static str, &'static str)>> = std::sync::OnceLock::new();
    KINDS.get_or_init(|| LAYER_KINDS.iter().copied().chain(cadcraft_engine::plan_roles().iter().map(|r| (r.id, r.label))).collect())
}

/// The kinds a block can become: the HVAC ones, then the plan conversion's that a block can be.
fn block_kinds() -> &'static [(&'static str, &'static str)] {
    static KINDS: std::sync::OnceLock<Vec<(&'static str, &'static str)>> = std::sync::OnceLock::new();
    KINDS.get_or_init(|| BLOCK_KINDS.iter().copied().chain(cadcraft_engine::plan_roles().iter().filter(|r| r.blocks).map(|r| (r.id, r.label))).collect())
}

/// What a doubt says, for the person converting.
fn doubt_text(d: &Detected) -> String {
    match d.doubt.as_deref() {
        Some("noLines") => crate::tl!("It holds no line to make it from").to_string(),
        Some("noClosed") => crate::tl!("It holds no closed outline to make it from").to_string(),
        Some("noSymbols") => crate::tl!("It holds no circle, small outline or block to make it from").to_string(),
        Some("noBlocks") => crate::tl!("It holds no block").to_string(),
        Some("looksLikeDucts") => crate::tl!("Its lines look like ducts, but its name does not say so: windows and stairs look the same").to_string(),
        Some("fromLayer") => crate::tl!("Its name says nothing: taken from its layer").to_string(),
        Some(other) if other.starts_with("alsoSays:") => {
            let role = other.trim_start_matches("alsoSays:");
            let label = cadcraft_engine::plan_roles().iter().find(|r| r.id == role).map_or(role, |r| r.label);
            crate::tf!("The name also says: {role}", role = crate::i18n::t(label)).to_string()
        }
        _ if d.how == "none" => crate::tl!("Nothing in the name says what it is").to_string(),
        _ if d.how == "content" => crate::tl!("Taken from what it holds, not from its name").to_string(),
        _ => String::new(),
    }
}

/// The cell that says what the name was read as, with a mark and the reason when that is doubtful.
fn detected_cell(ui: &mut egui::Ui, d: &Detected) {
    let label = match d.role.as_str() {
        "none" => crate::tl!("Not recognised").to_string(),
        "ignore" => crate::tl!("Leave as it is").to_string(),
        "hvac" => crate::tl!("HVAC").to_string(),
        "stair" => crate::tl!("Stairs").to_string(),
        id => cadcraft_engine::plan_roles().iter().find(|r| r.id == id).map_or_else(|| id.to_string(), |r| crate::i18n::t(r.label).to_string()),
    };
    if doubtful(d) {
        let text = doubt_text(d);
        ui.label(RichText::new(format!("⚠ {label}")).color(Tokens::get().warn)).on_hover_text(text);
    } else {
        ui.label(label);
    }
}

/// Whether the detection deserves a look: the name did not settle it, or what it holds does not fit.
fn doubtful(d: &Detected) -> bool {
    d.doubt.is_some() || d.how == "content" || (d.how == "none" && d.role == "none")
}

/// What a layer can be converted as: the DUCTCONVERT value and its label.
const LAYER_KINDS: [(&str, &str); 25] = [
    ("auto", "Ducts (round or rectangular)"),
    ("round", "Round duct"),
    ("rect", "Rectangular duct"),
    ("refrigerantPair", "Refrigerant link"),
    ("refrigerantTriple", "Heat recovery link"),
    ("refrigerantLiquid", "Liquid line"),
    ("refrigerantGas", "Gas line"),
    ("condensate", "Condensate"),
    ("chilledWater", "Chilled water"),
    ("hotWater", "Heating water"),
    ("changeOver", "Change-over water"),
    ("coldWater", "Cold water"),
    ("domesticHotWater", "Domestic hot water"),
    ("wasteWater", "Waste water"),
    ("control:thermostat", "Thermostats (one per circle)"),
    ("control:vrfRemote", "Remote controls (one per circle)"),
    ("control:roomTemperature", "Temperature sensors (one per circle)"),
    ("control:co2", "CO2 sensors (one per circle)"),
    ("elec:socket", "Sockets (one per circle)"),
    ("cable:power", "Power cables (one per line)"),
    ("cable:lighting", "Lighting cables (one per line)"),
    ("cable:data", "Data cables (one per line)"),
    ("cable:safety", "Safety cables (one per line)"),
    ("cable:bus", "Bus cables (one per line)"),
    ("cable:remote", "Remote control cables (one per line)"),
];

/// What a block can become.
const BLOCK_KINDS: [(&str, &str); 40] = [
    ("ignore", "Ignore"),
    ("fitting", "Elbow or fitting"),
    ("supplyTerminal", "Supply terminal"),
    ("extractTerminal", "Extract terminal"),
    ("freshTerminal", "Fresh air grille"),
    ("exhaustTerminal", "Exhaust grille"),
    ("cassette", "Cassette"),
    ("ducted", "Ducted unit"),
    ("wallUnit", "Wall unit"),
    ("ceilingUnit", "Ceiling unit"),
    ("floorUnit", "Floor unit"),
    ("splitOutdoor", "Split outdoor unit"),
    ("vrfOutdoor", "VRF outdoor unit"),
    ("chiller", "Chiller"),
    ("doubleFlow", "Air handling unit (double flow)"),
    ("supplyUnit", "Air handling unit (supply)"),
    ("extractUnit", "Air handling unit (extract)"),
    ("vmcBox", "Ventilation box (VMC)"),
    ("stackedDoubleFlow", "Compact air handling unit"),
    ("damper", "Damper"),
    ("fireDamper", "Fire damper"),
    ("silencer", "Silencer"),
    ("flexConnector", "Flexible connector"),
    ("control:thermostat", "Thermostat"),
    ("control:roomTemperature", "Temperature sensor"),
    ("control:co2", "CO2 sensor"),
    ("control:humidity", "Humidity sensor"),
    ("control:occupancy", "Occupancy sensor"),
    ("control:vrfRemote", "VRF remote control"),
    ("control:valveActuator", "Valve actuator"),
    ("control:damperActuator", "Damper actuator"),
    ("control:controller", "Controller"),
    ("elec:socket", "Socket"),
    ("elec:switch", "Switch"),
    ("elec:presenceDetector", "Presence detector"),
    ("elec:ceilingLight", "Ceiling light"),
    ("elec:recessedLight600x600", "Recessed light 600x600"),
    ("elec:downlight", "Downlight"),
    ("elec:emergencyLight", "Emergency light"),
    ("elec:distributionBoard", "Distribution board"),
];

/// The tabs of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    Layers,
    Runs,
    Blocks,
    /// Everything the window is sure of, ticked at once, with what is doubtful listed.
    #[default]
    Auto,
}

/// What the user changed on one run: left empty, the run stays as detected.
#[derive(Clone, Debug, Default)]
struct RunEdit {
    skip: bool,
    kind: String,
    size: String,
    air: String,
}

impl RunEdit {
    fn is_empty(&self) -> bool {
        !self.skip && self.kind.is_empty() && self.size.trim().is_empty() && self.air.is_empty()
    }
}

/// How a layer is converted, kept from one drawing to the next (in the preferences).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LayerChoice {
    #[serde(rename = "as")]
    kind: String,
    air: String,
    height: f64,
    size: String,
    gas: String,
    /// For cables: the circuit they are on (« TD1-C3 »); `size` is their section (« 3G1.5 »).
    #[serde(default)]
    circuit: String,
}

impl Default for LayerChoice {
    fn default() -> Self {
        LayerChoice { kind: "auto".into(), air: "auto".into(), height: 300.0, size: String::new(), gas: String::new(), circuit: String::new() }
    }
}

/// How a block is converted, kept from one drawing to the next (in the preferences).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BlockChoice {
    #[serde(rename = "as")]
    kind: String,
    /// Keep it as a model of the drawing.
    #[serde(default)]
    save: bool,
    /// For a fitting: the air of the ducts it sits on (`auto`: left as the layer says).
    #[serde(default)]
    air: String,
    /// For an indoor or outdoor unit: its cooling and heating powers, kW, as typed (empty: read from the drawing).
    #[serde(default)]
    cooling: String,
    #[serde(default)]
    heating: String,
    /// For furniture: the id of the catalogue model it becomes (empty: the nearest in size).
    #[serde(default)]
    model: String,
}

/// One block name drawn in model space.
#[derive(Clone, Debug)]
struct BlockRow {
    name: String,
    count: u64,
    /// The air its name says (`auto`: nothing says).
    air: String,
    plan: Detected,
}

/// What the last conversion left for one reason, and where.
#[derive(Clone, Debug)]
struct LeftOver {
    why: String,
    count: u64,
    at: Vec<(f64, f64)>,
}

impl LeftOver {
    fn of(why: &str, count: &Value, at: &Value) -> Option<LeftOver> {
        let count = count.as_u64().filter(|n| *n > 0)?;
        Some(LeftOver { why: why.to_string(), count, at: points(at) })
    }
}

fn points(at: &Value) -> Vec<(f64, f64)> {
    at.as_array().into_iter().flatten().filter_map(|p| p[0].as_f64().zip(p[1].as_f64())).collect()
}

/// A button that goes from one of the places `at` to the next at each click.
fn next_place(ui: &mut egui::Ui, key: &str, at: &[(f64, f64)]) -> Option<(f64, f64)> {
    let id = egui::Id::unique(("convert_place", key));
    let next = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let place = *at.get(next % at.len().max(1))?;
    let text = if at.len() == 1 { crate::tl!("Show").to_string() } else { crate::tf!("Show {n} of {all}", n = next % at.len() + 1, all = at.len()).to_string() };
    let clicked = ui.small_button(text).on_hover_text(crate::tl!("Goes to it on the plan; click again for the next one.")).clicked();
    if clicked {
        ui.data_mut(|d| d.insert_temp(id, next + 1));
    }
    clicked.then_some(place)
}

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct ConvertDlgState {
    rows: Vec<Row>,
    blocks: Vec<BlockRow>,
    /// The ticked layers.
    pub ticked: BTreeSet<String>,
    ticked_blocks: BTreeSet<String>,
    /// Blocks picked on the drawing: just those references (handles) are converted, not all the blocks of that name.
    picked_blocks: BTreeMap<String, Vec<String>>,
    choices: BTreeMap<String, LayerChoice>,
    block_choices: BTreeMap<String, BlockChoice>,
    /// The library models of the units (name, kind), for the model chosen for a unit block.
    unit_models: Vec<(String, String)>,
    tab: Tab,
    /// The last of the three tabs under « Set in detail » (`Auto`: none yet).
    detail: Tab,
    /// What was changed run by run, by the key of the run.
    edits: BTreeMap<String, RunEdit>,
    /// The run picked on the drawing: highlighted in the list, which scrolls to it once.
    focus: Option<String>,
    /// A pick on the drawing: scroll the list to the first ticked row, once.
    reveal: bool,
    /// Leave the converted lines and blocks visible (by default they are hidden).
    keep_originals: bool,
    /// The selection as the window left it: a different one was made by the user on the drawing.
    shown: std::collections::HashSet<cadcraft_doc::Handle>,
    connect_terminals: bool,
    /// `auto`, or the unit the plan is said to be drawn in.
    pub unit: String,
    /// The unit the plan was found to be drawn in, and the one the drawing declares.
    units: Option<(String, String)>,
    search: String,
    only_ducts: bool,
    by_ducts: bool,
    /// What DUCTCONVERT would make of what is ticked.
    pub preview: Option<Value>,
    /// The wall pieces the ticked wall layers hold, by thickness, with the style each would take (WALLCONVERT's `groups`).
    wall_groups: Vec<Value>,
    /// The library style chosen for a thickness (mm, as text), instead of the nearest.
    wall_styles: BTreeMap<String, String>,
    /// The type of each layer of the walls of a thickness (mm, as text), chosen from the individual layers: the wall is made of them.
    wall_layer_types: BTreeMap<String, Vec<String>>,
    /// Every wall drawn side by side is added up into one wall (on when the dialog opens; else only the pieces said to go together are).
    wall_stack: bool,
    /// The thicknesses (mm, as text) the user says go together: each list is one wall made of those pieces.
    wall_combos: Vec<Vec<String>>,
    /// The thicknesses ticked in the table, to be added up.
    wall_pick: BTreeSet<String>,
    /// Thickness (mm, as typed) of a wall made from a line with no face across from it; empty or 0: such lines are left.
    wall_single: String,
    /// The height of the walls made, mm (empty: 2500).
    wall_height: String,
    /// The other plans of the folder, to convert with the same choices.
    others: others::Others,
    /// The name typed for a new design office.
    new_office: String,
    /// The drawing this is about: the choices made for a plan are not those of the next one.
    drawing: Option<u64>,
    /// What the last conversion left, to go and see.
    left: Vec<LeftOver>,
    /// The plan is not coloured by what its objects become.
    plain: bool,
    /// The colours on the plan: each with what it stands for and its number of objects.
    legend: Vec<(egui::Color32, &'static str, usize)>,
    /// The wall pieces of a thickness to show on the drawing, asked by a Show button.
    show_pieces: Option<Vec<Value>>,
    /// Whether the drawing already has walls: doors and windows are put on them.
    has_walls: bool,
    pub message: Option<String>,
    pub error: bool,
}

/// Whether a wall height text is empty (2500) or a number of 500 to 20000.
fn height_text_ok(t: &str) -> bool {
    t.trim().is_empty() || t.trim().replace(',', ".").parse::<f64>().is_ok_and(|v| (500.0..=20000.0).contains(&v))
}

impl ConvertDlgState {
    /// The unit the plan is read in: the one chosen, else the one found from its doors, walls and ducts.
    fn read_unit(&self) -> &str {
        match &self.units {
            Some((found, _)) if self.unit == "auto" => found,
            _ => &self.unit,
        }
    }

    fn shown(&self, r: &Row) -> bool {
        (!self.only_ducts || r.ducts != Some(0)) && r.name.to_lowercase().contains(&self.search.to_lowercase())
    }

    fn block_shown(&self, r: &BlockRow) -> bool {
        r.name.to_lowercase().contains(&self.search.to_lowercase())
    }

    /// The layers the automatic conversion leaves for the user to tick: what they are was read, but not surely.
    fn doubtful_layers(&self, kept: &Store) -> Vec<String> {
        let sure = |r: &Row| kept.layer(&r.name).is_some() || is_annotation(&r.name) || !doubtful(&r.plan);
        self.rows.iter().filter(|r| r.seen() && r.plan.building().is_some() && !sure(r)).map(|r| r.name.clone()).collect()
    }

    /// The same for the blocks.
    fn doubtful_blocks(&self, kept: &Store) -> Vec<String> {
        let sure = |b: &BlockRow| kept.block(&b.name).is_some() || !doubtful(&b.plan);
        self.blocks.iter().filter(|b| b.plan.building().is_some() && !sure(b)).map(|b| b.name.clone()).collect()
    }

    fn nothing_ticked(&self) -> bool {
        self.ticked.is_empty() && self.ticked_blocks.is_empty()
    }

    fn params(&self, preview: bool) -> Value {
        let layers: Vec<Value> = self
            .ticked
            .iter()
            .filter(|n| !self.choices.get(*n).is_some_and(|c| is_plan(&c.kind)))
            .map(|n| {
                let c = self.choices.get(n).cloned().unwrap_or_default();
                let mut v = json!({ "name": n, "as": c.kind, "air": c.air, "height": c.height });
                if !c.size.trim().is_empty() {
                    v["size"] = json!(c.size.trim());
                }
                if !c.gas.trim().is_empty() {
                    v["gas"] = json!(c.gas.trim());
                }
                if !c.circuit.trim().is_empty() {
                    v["circuit"] = json!(c.circuit.trim());
                }
                v
            })
            .collect();
        let blocks: Vec<Value> = self
            .ticked_blocks
            .iter()
            .filter(|n| !self.block_choices.get(*n).is_some_and(|c| is_plan(&c.kind)))
            .filter_map(|n| {
                self.block_choices
                    .get(n)
                    .map(|c| {
                        let mut v = json!({ "name": n, "as": c.kind, "save": c.save, "air": if c.air.is_empty() { "auto" } else { c.air.as_str() }, "only": self.picked_blocks.get(n).cloned().unwrap_or_default() });
                        if is_unit(&c.kind) && !c.model.is_empty() {
                            v["model"] = json!(c.model);
                        }
                        for (key, typed) in [("capacityKw", &c.cooling), ("heatingKw", &c.heating)] {
                            if let Ok(kw) = typed.trim().replace(',', ".").parse::<f64>() {
                                v[key] = json!(kw);
                            }
                        }
                        v
                    })
            })
            .collect();
        let edits: Vec<Value> = self
            .edits
            .iter()
            .filter(|(_, e)| !e.is_empty())
            .map(|(key, e)| {
                let mut v = json!({ "key": key, "skip": e.skip });
                for (name, value) in [("as", &e.kind), ("size", &e.size), ("air", &e.air)] {
                    if !value.trim().is_empty() {
                        v[name] = json!(value.trim());
                    }
                }
                v
            })
            .collect();
        json!({ "layers": layers, "blocks": blocks, "edits": edits, "unit": self.read_unit(), "preview": preview, "connectTerminals": self.connect_terminals, "hide": !preview && !self.keep_originals })
    }

    /// What the plan conversion is asked: the ticked layers and blocks of the kinds it makes (all the others are told `none`, so only what is
    /// ticked is converted), `None` when nothing of the sort is ticked.
    fn plan_params(&self) -> Option<Value> {
        // What was chosen for the layer, else what its name says (a layer ticked without touching « Convert as » is converted as it was read).
        let layer_kind = |n: &String| {
            let chosen = self.choices.get(n).map(|c| c.kind.as_str()).filter(|k| is_plan(k));
            chosen.or_else(|| {
                let auto = self.choices.get(n).is_none_or(|c| c.kind == "auto");
                self.rows.iter().find(|r| &r.name == n).filter(|_| auto).and_then(|r| r.plan.building())
            })
        };
        let block_kind = |n: &String| {
            let chosen = self.block_choices.get(n).map(|c| c.kind.as_str()).filter(|k| is_plan(k));
            chosen.or_else(|| {
                let auto = self.block_choices.get(n).is_none_or(|c| c.kind == "auto");
                self.blocks.iter().find(|b| &b.name == n).filter(|_| auto).and_then(|b| b.plan.building())
            })
        };
        let layers: serde_json::Map<String, Value> =
            self.rows.iter().map(|r| (r.name.clone(), json!(if self.ticked.contains(&r.name) { layer_kind(&r.name).unwrap_or("none") } else { "none" }))).collect();
        let blocks: serde_json::Map<String, Value> = self
            .blocks
            .iter()
            .map(|b| (b.name.clone(), json!(if self.ticked_blocks.contains(&b.name) { block_kind(&b.name).unwrap_or("none") } else { "none" })))
            .collect();
        let models: serde_json::Map<String, Value> =
            self.ticked_blocks.iter().filter_map(|n| self.block_choices.get(n).filter(|c| !c.model.is_empty()).map(|c| (n.clone(), json!(c.model)))).collect();
        let roles: BTreeSet<&str> = self.ticked.iter().filter_map(layer_kind).chain(self.ticked_blocks.iter().filter_map(block_kind)).collect();
        (!roles.is_empty()).then(|| json!({ "apply": true, "unit": self.read_unit(), "layers": layers, "blocks": blocks, "roles": roles, "aside": !self.keep_originals, "wallStyles": self.wall_styles, "wallLayerTypes": self.wall_layer_types, "wallStack": self.wall_stack, "wallCombine": self.wall_combos, "wallSingle": self.single_mm(), "wallHeight": self.height_mm(), "furnitureModels": models, "sanitaryKinds": models }))
    }

    /// Whether the wall height field is empty (2500) or a number of 500 to 20000.
    fn height_ok(&self) -> bool {
        height_text_ok(&self.wall_height)
    }

    fn height_mm(&self) -> f64 {
        self.wall_height.trim().replace(',', ".").parse::<f64>().ok().filter(|v| (500.0..=20000.0).contains(v)).unwrap_or(2500.0)
    }

    fn single_mm(&self) -> f64 {
        self.wall_single.trim().replace(',', ".").parse::<f64>().ok().filter(|v| (10.0..=2000.0).contains(v)).unwrap_or(0.0)
    }

    /// The ticked layers that are walls, as the plan conversion would read them.
    fn wall_layers(&self) -> Vec<String> {
        let kind = |n: &String| {
            let chosen = self.choices.get(n).map(|c| c.kind.as_str()).filter(|k| *k != "auto");
            chosen.or_else(|| self.rows.iter().find(|r| &r.name == n).map(|r| r.guess.as_str())).map(str::to_string)
        };
        self.ticked.iter().filter(|n| kind(n).as_deref() == Some("wall")).cloned().collect()
    }

    /// Doors or windows ticked while the drawing has no wall and none is ticked to be made: they are put on walls.
    fn waits_for_walls(&self) -> bool {
        let Some(p) = self.plan_params() else { return false };
        let roles: Vec<&str> = p["roles"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        roles.iter().any(|r| *r == "door" || *r == "window") && !self.has_walls && !roles.contains(&"wall")
    }

    fn fail(&mut self, e: String) {
        (self.message, self.error) = (Some(e), true);
    }
}

/// Read the layers and blocks again, with the ducts each layer holds.
fn read_layers(app: &mut CadApp) {
    let Some(unit) = app.convert_dlg.as_ref().map(|s| s.unit.clone()) else { return };
    let uid = app.session.state().ok().map(|s| s.uid);
    // What the names of the layers and blocks say they are, for everything but the HVAC, and the unit all is read in.
    let plan = app.run("planconvert", json!({ "unit": unit })).unwrap_or(Value::Null);
    let units = plan["unit"].as_str().zip(plan["unitDeclared"].as_str()).map(|(u, d)| (u.to_string(), d.to_string()));
    let counted = app.run("ductconvert", json!({ "unit": units.as_ref().map_or(unit.as_str(), |u| u.0.as_str()), "preview": true }));
    let detected = |list: &str, name: &str| plan[list].as_array().and_then(|a| a.iter().find(|x| x["name"] == json!(name))).map(Detected::of);
    let Ok(d) = app.session.doc() else { return };
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for e in d.model.iter().filter(|e| !cadcraft_engine::made_here(e)) {
        *count.entry(e.common.layer.as_str()).or_default() += 1;
    }
    // The layers that are only inside the blocks of a plan exported from a model (its doors, in the blocks of its walls).
    for l in plan["layers"].as_array().into_iter().flatten() {
        if let (Some(name), Some(n)) = (l["name"].as_str(), l["objects"].as_u64()) {
            count.entry(name).or_insert(n as usize);
        }
    }
    let found = counted.as_ref().ok().map(|v| v["found"].clone()).unwrap_or_default();
    let counted_air = counted.as_ref().ok().map(|v| v["layerAir"].clone()).unwrap_or_default();
    let rows: Vec<Row> = count
        .iter()
        .filter_map(|(name, n)| {
            let l = d.layer(name)?;
            let plan_of = detected("layers", name).unwrap_or_default();
            let mut guess = counted.as_ref().ok().and_then(|v| v["layerKind"][*name].as_str()).unwrap_or("auto").to_string();
            // A layer that is walls, a roof, furniture… is not read as ducts, though two parallel lines look like one.
            if let Some(role) = plan_of.building() {
                guess = role.to_string();
            } else if guess == "auto" && plan_of.role != "hvac" && !plan_of.role.is_empty() {
                // Nor is a layer the plan conversion does not take for ventilation: windows and stairs are parallel lines too.
                guess = "ignore".into();
            }
            Some(Row {
                name: (*name).to_string(),
                color: l.color,
                on: l.on,
                frozen: l.frozen,
                objects: *n,
                ducts: found[*name].as_u64(),
                air: counted_air[*name].as_str().unwrap_or("auto").to_string(),
                guess,
                plan: plan_of,
                circles: counted.as_ref().ok().and_then(|v| v["layerSymbols"][name.to_lowercase()].as_u64()).unwrap_or(0),
            })
        })
        .collect();
    let Some(st) = app.convert_dlg.as_mut() else { return };
    if st.drawing.is_none() {
        st.drawing = uid;
        app.convert_store.recognise(rows.iter().map(|r| r.name.as_str()));
    }
    // A layer converted before in another drawing is converted the same way.
    for r in &rows {
        if let Some(kept) = app.convert_store.layer(&r.name) {
            st.choices.entry(r.name.clone()).or_insert_with(|| kept.clone());
        }
    }
    st.units = units;
    st.ticked.retain(|n| rows.iter().any(|r| &r.name == n));
    st.rows = rows;
    match counted {
        Ok(v) => {
            st.blocks.clear();
            for b in v["blocks"].as_array().into_iter().flatten() {
                let Some(name) = b["name"].as_str() else { continue };
                let plan_of = plan["blocks"].as_array().and_then(|a| a.iter().find(|x| x["name"] == json!(name))).map(Detected::of).unwrap_or_default();
                if plan_of.element() {
                    continue;
                }
                st.blocks.push(BlockRow {
                    name: name.to_string(),
                    count: b["count"].as_u64().unwrap_or(0),
                    air: b["air"].as_str().unwrap_or("auto").to_string(),
                    plan: plan_of.clone(),
                });
                let guess = plan_of.building().unwrap_or_else(|| b["guess"].as_str().unwrap_or("ignore"));
                let kept = app.convert_store.block(name).cloned();
                st.block_choices.entry(name.to_string()).or_insert_with(|| {
                    kept.unwrap_or(BlockChoice { kind: guess.to_string(), save: false, air: b["air"].as_str().unwrap_or("auto").to_string(), model: String::new(), cooling: String::new(), heating: String::new() })
                });
            }
            // Blocks only the plan conversion knows (furniture, fixtures, columns…) are listed too.
            for b in plan["blocks"].as_array().into_iter().flatten() {
                let Some(name) = b["name"].as_str().filter(|n| !st.blocks.iter().any(|r| r.name == *n)) else { continue };
                let plan_of = Detected::of(b);
                if plan_of.element() {
                    continue;
                }
                st.blocks.push(BlockRow { name: name.to_string(), count: b["count"].as_u64().unwrap_or(0), air: "auto".into(), plan: plan_of.clone() });
                let kind = plan_of.building().unwrap_or("ignore").to_string();
                let kept = app.convert_store.block(name).cloned();
                st.block_choices.entry(name.to_string()).or_insert_with(|| kept.unwrap_or(BlockChoice { kind, save: false, air: "auto".into(), model: String::new(), cooling: String::new(), heating: String::new() }));
            }
            st.ticked_blocks.retain(|n| st.blocks.iter().any(|b| &b.name == n));
            if let Ok(d) = app.session.doc() {
                st.unit_models = d.available_equipment_models().iter().map(|m| (m.name.clone(), m.kind.name().to_string())).collect();
            }
        }
        Err(e) => st.fail(e),
    }
}

/// Whether the window was opened for another drawing than the one shown.
fn of_another_drawing(app: &CadApp) -> bool {
    let of = app.convert_dlg.as_ref().and_then(|st| st.drawing);
    of.is_some() && of != app.session.state().ok().map(|s| s.uid)
}

/// Open the window: the layers of the selected objects ticked, or, with none selected, all that is sure.
pub fn open(app: &mut CadApp) {
    if of_another_drawing(app) {
        app.convert_dlg = None;
    }
    let mut st = app.convert_dlg.take().unwrap_or_else(|| ConvertDlgState { unit: "auto".into(), wall_stack: true, ..Default::default() });
    st.message = None;
    let selected: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Ok(d) = app.session.doc()
        && !selected.is_empty()
    {
        st.ticked = d.model.iter().filter(|e| selected.contains(&e.handle)).map(|e| e.common.layer.clone()).collect();
        st.tab = Tab::Layers;
    }
    app.convert_dlg = Some(st);
    read_layers(app);
    let untouched = app.convert_dlg.as_mut().is_some_and(|st| {
        let first = st.nothing_ticked();
        if first {
            st.tab = Tab::Auto;
        }
        first
    });
    if untouched { auto_tick(app) } else { ticked_changed(app) }
    app.ui.dialog = Some("ductconvert".into());
}

/// Show on the drawing what is ticked: in colours on the automatic tab, selected on the others, where the selection is what ticks.
fn highlight(app: &mut CadApp) {
    let (auto, on) = app.convert_dlg.as_ref().map_or((false, false), |st| (st.tab == Tab::Auto, !st.plain));
    colors::show(app, auto && on);
    select_ticked(app, !auto);
}

/// Select the objects of the ticked layers and blocks on the drawing, or nothing.
fn select_ticked(app: &mut CadApp, on: bool) {
    let Some(st) = app.convert_dlg.as_ref() else { return };
    let Ok(d) = app.session.doc() else { return };
    // Each tab shows what it is about: the ticked blocks alone on the blocks tab, the ticked layers elsewhere.
    let blocks = st.tab == Tab::Blocks;
    let ticked = |e: &cadcraft_doc::Entity| {
        if blocks {
            matches!(&e.kind, EntityKind::Insert(i) if {
                let name = cadcraft_engine::converted_block_name(&i.block);
                st.ticked_blocks.contains(&name) && st.picked_blocks.get(&name).is_none_or(|h| h.contains(&e.handle.hex()))
            })
        } else {
            st.ticked.contains(&e.common.layer)
        }
    };
    let handles: Vec<String> = d.model.iter().filter(|e| on && ticked(e)).map(|e| e.handle.hex()).collect();
    let p = if handles.is_empty() { json!({ "clear": true }) } else { json!({ "handles": handles }) };
    let done = app.run("select", p);
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

/// What the user selects on the drawing while the window is open is what gets ticked: the layers of
/// the objects, or on the blocks tab their block names.
fn follow_selection(app: &mut CadApp) {
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    let Some(st) = app.convert_dlg.as_mut() else { return };
    if now.is_empty() || now == st.shown {
        return;
    }
    let Ok(d) = app.session.doc() else { return };
    let picked: Vec<_> = d.model.iter().filter(|e| now.contains(&e.handle)).collect();
    if st.tab == Tab::Blocks {
        let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for e in &picked {
            if let EntityKind::Insert(i) = &e.kind {
                let n = cadcraft_engine::converted_block_name(&i.block);
                if st.blocks.iter().any(|b| b.name == n) {
                    by_name.entry(n).or_default().push(e.handle.hex());
                }
            }
        }
        if by_name.is_empty() {
            st.shown = now;
            return;
        }
        st.ticked_blocks = by_name.keys().cloned().collect();
        st.picked_blocks = by_name;
    } else {
        let layers = picked.iter().map(|e| e.common.layer.clone()).filter(|n| st.rows.iter().any(|r| &r.name == n));
        if st.tab == Tab::Runs {
            st.ticked.extend(layers);
        } else {
            st.ticked = layers.collect();
        }
    }
    let centres: Vec<(f64, f64)> = picked
        .iter()
        .map(|e| {
            let b = cadcraft_doc::entity_bounds(d, e, 0);
            ((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0)
        })
        .collect();
    st.shown = now;
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.search, st.only_ducts, st.reveal) = (String::new(), false, true);
    }
    ticked_changed(app);
    // The run nearest the picked object, in the list of runs.
    let Some(st) = app.convert_dlg.as_mut() else { return };
    let per_unit = match st.preview.as_ref().and_then(|v| v["unit"].as_str()) {
        Some("cm") => 10.0,
        Some("m") => 1000.0,
        Some("in") => 25.4,
        Some("ft") => 304.8,
        _ => 1.0,
    };
    let reach = 1000.0 / per_unit;
    let mut best: Option<(f64, String)> = None;
    for r in st.preview.as_ref().and_then(|v| v["list"].as_array()).into_iter().flatten() {
        let pt = |k: &str| Some((r[k][0].as_f64()?, r[k][1].as_f64()?));
        let (Some(a), Some(b), Some(key)) = (pt("a"), pt("b"), r["key"].as_str()) else { continue };
        for c in &centres {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((c.0 - a.0) * dx + (c.1 - a.1) * dy) / (dx * dx + dy * dy).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let dist = (c.0 - a.0 - dx * t).hypot(c.1 - a.1 - dy * t);
            if dist <= reach && best.as_ref().is_none_or(|x| dist < x.0) {
                best = Some((dist, key.to_string()));
            }
        }
    }
    if let Some((_, key)) = best {
        (st.focus, st.reveal) = (Some(key), true);
    }
}

/// Count again what the ticked layers would give.
pub fn refresh(app: &mut CadApp) {
    let Some(p) = app.convert_dlg.as_ref().map(|st| (!st.nothing_ticked()).then(|| st.params(true))) else { return };
    // Only walls, a roof, furniture… ticked: nothing for DUCTCONVERT to read, and an empty list would ask it to read everything.
    let hvac = |p: &Value| p["layers"].as_array().is_some_and(|a| !a.is_empty()) || p["blocks"].as_array().is_some_and(|a| !a.is_empty());
    let counted = p.map(|p| if hvac(&p) { app.run("ductconvert", p) } else { Ok(json!({ "list": [], "warnings": [], "unrecognized": 0 })) });
    let has_walls = app.session.doc().is_ok_and(|d| d.model.iter().any(|e| cadcraft_doc::wall_of(e).is_some()));
    let wall_layers = app.convert_dlg.as_ref().map(ConvertDlgState::wall_layers).unwrap_or_default();
    // The wall pieces the ticked wall layers hold, and the style each thickness would take.
    let groups = if wall_layers.is_empty() {
        Vec::new()
    } else {
        let styles = app.convert_dlg.as_ref().map(|s| json!(s.wall_styles)).unwrap_or_default();
        let single = app.convert_dlg.as_ref().map_or(0.0, ConvertDlgState::single_mm);
        let (types, stack, combine) = app.convert_dlg.as_ref().map(|s| (json!(s.wall_layer_types), s.wall_stack, json!(s.wall_combos))).unwrap_or_default();
        let unit = app.convert_dlg.as_ref().map_or("auto", ConvertDlgState::read_unit).to_string();
        app.run("wallconvert", json!({ "unit": unit, "layers": wall_layers, "styles": styles, "single": single, "layerTypes": types, "stack": stack, "combine": combine })).map(|v| v["groups"].as_array().cloned().unwrap_or_default()).unwrap_or_default()
    };
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.has_walls, st.wall_groups) = (has_walls, groups);
        st.preview = None;
        match counted {
            Some(Ok(v)) => {
                // The ticked layers have been read: what their runs carry is better than their name.
                for r in &mut st.rows {
                    if let Some(a) = v["layerAir"][r.name.as_str()].as_str() {
                        r.air = a.to_string();
                    }
                }
                st.preview = Some(v);
            }
            Some(Err(e)) => st.fail(e),
            None => {}
        }
    }
}

/// The choice of the unit the plan is drawn in; whether it was changed.
fn unit_choice(ui: &mut egui::Ui, st: &mut ConvertDlgState) -> bool {
    let label = ui.label(crate::tl!("Drawn in"));
    let auto = match &st.units {
        Some((found, _)) if st.unit == "auto" => format!("{} ({found})", crate::i18n::t("Auto")),
        _ => crate::i18n::t("Auto").to_string(),
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt("convert_unit")
        .selected_text(if st.unit == "auto" { auto.as_str() } else { st.unit.as_str() })
        .show_ui(ui, |ui| {
            for u in ["auto", "mm", "cm", "m", "in", "ft"] {
                let shown = if u == "auto" { crate::i18n::t("Auto") } else { u };
                changed |= ui.selectable_value(&mut st.unit, u.to_string(), shown).changed();
            }
        })
        .response
        .labelled_by(label.id);
    changed
}

/// Layers that hold annotations, not networks: their parallel lines are not ducts.
fn is_annotation(name: &str) -> bool {
    let n = name.to_lowercase();
    ["ifc", "annot", "etiquet", "étiquet", "cote", "texte", "text", "txt", "cartouche", "axe", "hachure", "hatch"].iter().any(|w| n.contains(w))
}

/// Tick every layer that holds ducts and every block the window knows how to convert.
fn auto_tick(app: &mut CadApp) {
    if let Some(st) = app.convert_dlg.as_mut() {
        let (unsure, unsure_blocks) = (st.doubtful_layers(&app.convert_store), st.doubtful_blocks(&app.convert_store));
        // Ducts where two-line runs were found; pipes and devices where the layer's name says so (and it holds lines or circles).
        let kept = &app.convert_store;
        st.ticked = st
            .rows
            .iter()
            .filter(|r| {
                // What was chosen for the layer in another drawing comes first.
                if let Some(k) = kept.layer(&r.name) {
                    return k.kind != "ignore" && r.seen();
                }
                !is_annotation(&r.name)
                    && r.seen()
                    && !unsure.contains(&r.name)
                    && match r.guess.as_str() {
                        "ignore" => false,
                        "auto" => r.ducts.is_some_and(|n| n > 0),
                        g if g.starts_with("control:") || g.starts_with("elec:") => r.circles > 0,
                        _ => r.objects > 0,
                    }
            })
            .map(|r| r.name.clone())
            .collect();
        for r in st.rows.iter().filter(|r| r.guess != "auto" && r.guess != "ignore" && st.ticked.contains(&r.name)) {
            let c = st.choices.entry(r.name.clone()).or_default();
            if c.kind == "auto" {
                c.kind = r.guess.clone();
            }
        }
        st.ticked_blocks =
            st.blocks.iter().filter(|r| st.block_choices.get(&r.name).is_some_and(|c| c.kind != "ignore") && !unsure_blocks.contains(&r.name)).map(|r| r.name.clone()).collect();
        st.picked_blocks.clear();
    }
    ticked_changed(app);
}

/// A run to show on the drawing: its two ends and its layer.
type ShownRun = ([f64; 2], [f64; 2], String);

/// What the automatic tab asks of the window after a frame.
#[derive(Default)]
struct AutoAsk {
    /// Tick everything again.
    again: bool,
    /// The colours on the plan were turned on or off.
    recolour: bool,
    /// A place to show, and the run there to highlight.
    show: Option<(f64, f64)>,
    run: Option<ShownRun>,
    /// A run to fix on the Runs tab.
    fix: Option<String>,
    /// A run's air or its leaving out changed.
    edited: bool,
    /// A doubtful layer or block was ticked or unticked.
    ticked: bool,
}

/// The layers and blocks whose meaning was read but is not sure, each to tick or leave, with the reason. How many there are, and whether one changed.
fn doubtful_list(ui: &mut egui::Ui, st: &mut ConvertDlgState, kept: &Store) -> (usize, bool) {
    let (layers, blocks) = (st.doubtful_layers(kept), st.doubtful_blocks(kept));
    let total = layers.len() + blocks.len();
    if total == 0 {
        return (0, false);
    }
    ui.label(RichText::new(crate::tl!("To confirm: tick what is right")).strong());
    let mut changed = false;
    let label = |kind: &str| crate::i18n::t(cadcraft_engine::plan_roles().iter().find(|r| r.id == kind).map_or("", |r| r.label)).to_string();
    for name in layers {
        let Some(row) = st.rows.iter().find(|r| r.name == name) else { continue };
        let Some(kind) = row.plan.building().map(str::to_string) else { continue };
        let text = crate::tf!("Layer {name}: {role}. {why}", name = name, role = label(&kind), why = doubt_text(&row.plan)).to_string();
        let mut on = st.ticked.contains(&name);
        if ui.checkbox(&mut on, text).changed() {
            changed = true;
            if on {
                let c = st.choices.entry(name.clone()).or_default();
                if c.kind == "auto" {
                    c.kind = kind;
                }
                st.ticked.insert(name);
            } else {
                st.ticked.remove(&name);
            }
        }
    }
    for name in blocks {
        let Some(row) = st.blocks.iter().find(|b| b.name == name) else { continue };
        let role = row.plan.building().map(label).unwrap_or_default();
        let text = crate::tf!("Block {name} (× {n}): {role}. {why}", n = row.count, name = name, role = role, why = doubt_text(&row.plan)).to_string();
        let mut on = st.ticked_blocks.contains(&name);
        if ui.checkbox(&mut on, text).changed() {
            changed = true;
            if on {
                st.ticked_blocks.insert(name);
            } else {
                st.ticked_blocks.remove(&name);
            }
        }
    }
    ui.separator();
    (total, changed)
}

/// The automatic tab: what was ticked and what is doubtful, each with its air to choose, a box to leave it out, a way to see it or fix it.
fn auto_panel(ui: &mut egui::Ui, st: &mut ConvertDlgState, kept: &Store, height: f32) -> AutoAsk {
    let mut ask = AutoAsk::default();
    let warn = Tokens::get().warn;
    ask.again = ui.button(crate::tl!("Analyse the drawing again")).clicked();
    ask.recolour = colors::legend(ui, st);
    let list: Vec<Value> = st.preview.as_ref().and_then(|v| v["list"].as_array()).cloned().unwrap_or_default();
    egui::ScrollArea::vertical().id_salt("convert_auto").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        let to_confirm = doubtful_list(ui, st, kept);
        ask.ticked = to_confirm.1;
        if st.preview.is_none() {
            if to_confirm.0 == 0 {
                ui.label(crate::tl!("Nothing to convert was found."));
            }
            return;
        }
        let mut doubts = to_confirm.0;
        for r in &list {
            let Some(key) = r["key"].as_str() else { continue };
            let layer = r["layer"].as_str().unwrap_or("");
            let size = r["size"].as_str().unwrap_or("");
            let mut e = st.edits.get(key).cloned().unwrap_or_default();
            let is_duct = matches!(r["as"].as_str(), Some("round" | "rect"));
            let no_size = size == "?" && e.size.trim().is_empty();
            let no_air = is_duct && r["air"].as_str().is_none_or(|a| a == "auto") && r["guess"].as_str().is_none_or(|a| a == "auto");
            // A doubt stays listed once answered, so the answer can be seen and changed.
            if !(no_size || no_air || e.skip) {
                continue;
            }
            doubts += 1;
            let before = (e.skip, e.air.clone());
            let text = if no_size {
                crate::tf!("{layer}: size not found", layer = layer).to_string()
            } else {
                crate::tf!("{layer}: air direction not found ({size})", layer = layer, size = size).to_string()
            };
            ui.horizontal(|ui| {
                ui.checkbox(&mut e.skip, crate::tl!("Ignore")).on_hover_text(crate::tl!("Leave this run out of the conversion"));
                let answered = e.skip || (!no_size && !e.air.is_empty());
                ui.label(if answered { RichText::new(text) } else { RichText::new(text).color(warn) });
                if is_duct && !e.skip {
                    let shown = if e.air.is_empty() { crate::tl!("Choose the air") } else { air_name(&e.air) };
                    egui::ComboBox::from_id_salt(("convert_auto_air", key)).selected_text(shown).show_ui(ui, |ui| {
                        for a in ["supply", "extract", "fresh", "exhaust"] {
                            ui.selectable_value(&mut e.air, a.to_string(), air_name(a));
                        }
                    });
                }
                if ui.small_button(crate::tl!("Show")).clicked() {
                    let pt = |k: &str| Some([r[k][0].as_f64()?, r[k][1].as_f64()?]);
                    if let (Some(a), Some(b)) = (pt("a"), pt("b")) {
                        ask.show = Some(((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0));
                        ask.run = Some((a, b, layer.to_string()));
                    }
                }
                if no_size && ui.small_button(crate::tl!("Fix in Runs")).clicked() {
                    ask.fix = Some(key.to_string());
                }
            });
            if (e.skip, e.air.clone()) != before {
                ask.edited = true;
                if e.is_empty() {
                    st.edits.remove(key);
                } else {
                    st.edits.insert(key.to_string(), e);
                }
            }
        }
        let Some(v) = &st.preview else { return };
        let mut line = |ui: &mut egui::Ui, text: String, at: Vec<(f64, f64)>| {
            doubts += 1;
            ui.horizontal(|ui| {
                ask.show = ask.show.or(next_place(ui, &text, &at));
                ui.label(RichText::new(text).color(warn));
            });
        };
        for w in v["warnings"].as_array().into_iter().flatten().take(MAX_WARNINGS) {
            let measured = w["measured"].as_str().unwrap_or("");
            let text = if w["what"] == "height" {
                crate::tf!("No size label: {size} supposed", size = measured).to_string()
            } else {
                crate::tf!(
                    "Label Ø{label} beside a duct measured Ø{measured}",
                    label = w["text"].as_str().unwrap_or("").trim_start_matches('Ø'),
                    measured = measured.trim_start_matches('Ø')
                )
                .to_string()
            };
            line(ui, text, w["at"][0].as_f64().zip(w["at"][1].as_f64()).into_iter().collect());
        }
        let left: Vec<&str> = st.rows.iter().filter(|r| r.ducts.is_some_and(|n| n > 0) && is_annotation(&r.name)).map(|r| r.name.as_str()).collect();
        if !left.is_empty() {
            line(ui, crate::tf!("Layers left out, they look like annotations: {names}", names = left.join(", ")).to_string(), Vec::new());
        }
        let unknown: Vec<&BlockRow> = st.blocks.iter().filter(|b| st.block_choices.get(&b.name).is_none_or(|c| c.kind == "ignore")).collect();
        if !unknown.is_empty() {
            let total: u64 = unknown.iter().map(|b| b.count).sum();
            line(ui, crate::tf!("{n} blocks are not recognised and stay as they are (see the Blocks tab)", n = total).to_string(), Vec::new());
        }
        let none = st.rows.iter().filter(|r| r.plan.role == "none" && r.objects > 0 && r.ducts.is_none_or(|n| n == 0) && !is_annotation(&r.name)).count();
        if none > 0 {
            line(ui, crate::tf!("{n} layers are not recognised and stay as they are: choose what each is on the Layers tab", n = none).to_string(), Vec::new());
        }
        if let Some(left) = v["blocksLeft"].as_u64().filter(|n| *n > 0) {
            line(ui, crate::tf!("{n} blocks on ventilation layers are not converted", n = left).to_string(), points(&v["blocksLeftAt"]));
        }
        let lines = v["unrecognized"].as_u64().unwrap_or(0);
        if lines > 0 {
            line(ui, crate::tf!("{n} lines are not part of a recognised run", n = lines).to_string(), points(&v["unrecognizedAt"]));
        }
        if doubts == 0 {
            ui.label(crate::tl!("Nothing doubtful: Convert makes everything."));
        }
    });
    ask
}

/// Select the lines a run was read from, so it stands out on the drawing: those of its layer within half a metre of it.
/// Selects the lines the wall pieces of a thickness were found from, and zooms to them.
fn select_wall_pieces(app: &mut CadApp, pieces: &[Value]) {
    let Ok(d) = app.session.doc() else { return };
    let reach = 500.0 / cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let boxes: Vec<(f64, f64, f64, f64, String)> = pieces
        .iter()
        .filter_map(|p| {
            let (a, b) = (&p["a"], &p["b"]);
            let (ax, ay, bx, by) = (a[0].as_f64()?, a[1].as_f64()?, b[0].as_f64()?, b[1].as_f64()?);
            Some((ax.min(bx) - reach, ay.min(by) - reach, ax.max(bx) + reach, ay.max(by) + reach, p["layer"].as_str()?.to_string()))
        })
        .collect();
    let handles: Vec<String> = d
        .model
        .iter()
        .filter(|e| e.common.visible)
        .filter(|e| {
            let bb = cadcraft_doc::entity_bounds(d, e, 0);
            boxes.iter().any(|(x0, y0, x1, y1, l)| e.common.layer.eq_ignore_ascii_case(l) && bb.min.x >= *x0 && bb.min.y >= *y0 && bb.max.x <= *x1 && bb.max.y <= *y1)
        })
        .map(|e| e.handle.hex())
        .collect();
    if handles.is_empty() {
        return;
    }
    let done = app.run("select", json!({ "handles": handles })).and_then(|_| app.run("zoom", json!({ "mode": "object" })));
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

fn select_run(app: &mut CadApp, (a, b, layer): &ShownRun) {
    let Ok(d) = app.session.doc() else { return };
    let reach = 500.0 / cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let (lo, hi) = ((a[0].min(b[0]) - reach, a[1].min(b[1]) - reach), (a[0].max(b[0]) + reach, a[1].max(b[1]) + reach));
    let handles: Vec<String> = d
        .model
        .iter()
        .filter(|e| e.common.visible && e.common.layer.eq_ignore_ascii_case(layer))
        .filter(|e| {
            let bb = cadcraft_doc::entity_bounds(d, e, 0);
            bb.min.x >= lo.0 && bb.min.y >= lo.1 && bb.max.x <= hi.0 && bb.max.y <= hi.1
        })
        .map(|e| e.handle.hex())
        .collect();
    if handles.is_empty() {
        return;
    }
    let done = app.run("select", json!({ "handles": handles }));
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        // The window's own selection: not a pick to follow.
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

fn ticked_changed(app: &mut CadApp) {
    if let Some(st) = app.convert_dlg.as_mut() {
        st.message = None;
    }
    refresh(app);
    // On the runs tab the picked objects stay as the user selected them.
    if app.convert_dlg.as_ref().is_some_and(|s| s.tab != Tab::Runs) {
        highlight(app);
    }
}

/// What the plan conversion did, one line per step.
fn plan_summary(v: &Value) -> String {
    let mut text = String::new();
    for step in v["done"].as_array().into_iter().flatten() {
        let label = crate::i18n::t(step["label"].as_str().unwrap_or(""));
        let (made, skipped) = (step["made"].as_u64().unwrap_or(0), step["skipped"].as_u64().unwrap_or(0));
        text.push_str(&crate::tf!("{label}: {made} made, {skipped} left as they were", label = label, made = made, skipped = skipped));
        if let Some(e) = step["error"].as_str() {
            text.push_str(&format!(" ({e})"));
        }
        text.push('\n');
        for note in step["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            text.push_str("  · ");
            text.push_str(crate::i18n::t(note));
            text.push('\n');
        }
    }
    text
}

pub fn convert(app: &mut CadApp) {
    // The walls, openings, roof, furniture… first, then the HVAC: one Undo takes back each.
    let Some(asked) = app.convert_dlg.as_ref().map(|st| (st.plan_params(), st.params(false))) else { return };
    let plan_done = asked.0.clone().map(|p| app.run("planconvert", p));
    let Some(p) = app.convert_dlg.as_ref().map(|st| st.params(false)) else { return };
    let hvac_asked = p["layers"].as_array().is_some_and(|a| !a.is_empty()) || p["blocks"].as_array().is_some_and(|a| !a.is_empty());
    let done = match (&plan_done, hvac_asked) {
        (Some(_), false) => Ok(json!({ "handles": [] })),
        _ => app.run("ductconvert", p),
    };
    let mut left: Vec<LeftOver> = Vec::new();
    for l in plan_done.iter().flatten().flat_map(|v| v["done"].as_array()).flatten().flat_map(|step| step["left"].as_array()).flatten() {
        left.extend(LeftOver::of(l["why"].as_str().unwrap_or(""), &l["count"], &l["at"]));
    }
    if let Ok(v) = &done {
        left.extend(LeftOver::of("Lines that are part of no duct or pipe", &v["unrecognized"], &v["unrecognizedAt"]));
        left.extend(LeftOver::of("Blocks on ventilation layers not converted", &v["blocksLeft"], &v["blocksLeftAt"]));
    }
    let plan_text = match &plan_done {
        Some(Ok(v)) => Some(plan_summary(v)),
        Some(Err(e)) => Some(e.clone()),
        None => None,
    };
    if let Some(st) = app.convert_dlg.as_mut() {
        match done {
            Ok(v) => {
                let n = v["handles"].as_array().map_or(0, Vec::len);
                let mut text = plan_text.unwrap_or_default();
                if hvac_asked || plan_done.is_none() {
                    text.push_str(&crate::tf!("{n} objects created. The originals are hidden; Undo brings them back and removes the new objects.", n = n));
                }
                for p in v["problems"].as_array().into_iter().flatten() {
                    text.push('\n');
                    text.push_str(p.as_str().unwrap_or(""));
                }
                st.left = left;
                (st.message, st.error) = (Some(text), v["problems"].as_array().is_some_and(|p| !p.is_empty()));
                // Layers changed by hand are converted the same way in the next drawing.
                for name in &st.ticked {
                    if let Some(c) = st.choices.get(name)
                        && (c.kind != "auto" || c.air != "auto")
                    {
                        app.convert_store.keep_layer(name, c.clone());
                    }
                }
                // Blocks are converted the same way in the next drawing.
                for name in &st.ticked_blocks {
                    if let Some(c) = st.block_choices.get(name) {
                        app.convert_store.keep_block(name, c.clone());
                    }
                }
                st.others.asked = Some(asked);
                // A second click would draw them again.
                st.preview = None;
                st.ticked.clear();
                st.ticked_blocks.clear();
                st.picked_blocks.clear();
            }
            Err(e) => st.fail(e),
        }
    }
    // The new objects are on layers of their own.
    let kept = app.convert_dlg.as_ref().map(|s| (s.message.clone(), s.error));
    read_layers(app);
    if let (Some(st), Some(kept)) = (app.convert_dlg.as_mut(), kept) {
        (st.message, st.error) = kept;
    }
}

fn air_name(air: &str) -> &'static str {
    match air {
        "supply" => crate::i18n::t("Supply"),
        "extract" => crate::i18n::t("Extract"),
        "fresh" => crate::i18n::t("Fresh air"),
        "exhaust" => crate::i18n::t("Exhaust"),
        _ => crate::i18n::t("Auto"),
    }
}

/// A table whose header stays in place while the rows scroll: one fixed width per column.
fn fixed_table<'a>(ui: &'a mut egui::Ui, id: &str, widths: &[f32], height: f32) -> egui_extras::TableBuilder<'a> {
    let mut t = egui_extras::TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .auto_shrink([false, false])
        .max_scroll_height(height)
        .min_scrolled_height(0.0)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
    for w in widths {
        t = t.column(egui_extras::Column::exact(*w));
    }
    t
}

const ROW: f32 = 26.0;

/// The table of layers. Returns whether the ticks or a choice changed, and a layer to show or hide.
fn table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> (bool, Option<Value>) {
    let (mut changed, mut layer_set) = (false, None);
    let rows: Vec<Row> = {
        let mut rows: Vec<Row> = st.rows.iter().filter(|r| st.shown(r)).cloned().collect();
        if st.by_ducts {
            rows.sort_by_key(|r| std::cmp::Reverse(r.ducts));
        }
        rows
    };
    let reveal = if st.reveal { rows.iter().position(|r| st.ticked.contains(&r.name)) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_layers").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_layers_grid", &[260.0, 120.0, 90.0, 70.0, 70.0, 130.0, 210.0, 170.0, 130.0, 260.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            h.col(|ui| {
                if ui.button(crate::tl!("Layer")).clicked() {
                    st.by_ducts = false;
                }
            });
            for name in ["Color", "Visibility", "Objects"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
            h.col(|ui| {
                if ui.button(crate::tl!("Ducts")).clicked() {
                    st.by_ducts = true;
                }
            });
            h.col(|ui| {
                ui.strong(crate::tl!("Detected air"));
            });
            h.col(|ui| {
                ui.strong(crate::tl!("Detected as"));
            });
            for name in ["Convert as", "Air", "Size if unlabelled"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, rows.len(), |mut row| {
                let r = &rows[row.index()];
                let mut on = st.ticked.contains(&r.name);
                row.col(|ui| {
                    if ui.checkbox(&mut on, r.name.as_str()).changed() {
                        changed = true;
                        if on {
                            st.ticked.insert(r.name.clone());
                        } else {
                            st.ticked.remove(&r.name);
                        }
                    }
                });
                row.col(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    crate::layers::swatch(ui.painter(), rect, r.color);
                    ui.label(crate::i18n::t(&r.color.name()).to_string());
                });
                row.col(|ui| {
                    let state = if r.frozen {
                        crate::i18n::t("Frozen")
                    } else if r.on {
                        crate::i18n::t("Visible")
                    } else {
                        crate::i18n::t("Off")
                    };
                    if ui.small_button(state).on_hover_text(crate::tl!("Show or hide this layer")).clicked() {
                        let show = r.frozen || !r.on;
                        layer_set =
                            Some(if show { json!({ "name": r.name, "on": true, "frozen": false }) } else { json!({ "name": r.name, "on": false }) });
                    }
                });
                row.col(|ui| {
                    ui.label(r.objects.to_string());
                });
                row.col(|ui| {
                    ui.label(r.ducts.map_or_else(|| "?".to_string(), |n| n.to_string()));
                });
                row.col(|ui| {
                    ui.label(if r.air == "auto" { "—" } else { air_name(&r.air) });
                });
                row.col(|ui| detected_cell(ui, &r.plan));
                if on {
                    // A layer ticked for the first time takes what its name says it is (walls, furniture…), not the duct reading of two lines.
                    let c = st.choices.entry(r.name.clone()).or_insert_with(|| LayerChoice {
                        kind: if is_plan(&r.guess) { r.guess.clone() } else { "auto".into() },
                        ..LayerChoice::default()
                    });
                    row.col(|ui| changed |= choose_kind(ui, ("convert_as", &r.name), layer_kinds(), &mut c.kind));
                    let duct = matches!(c.kind.as_str(), "auto" | "round" | "rect");
                    row.col(|ui| {
                        if duct {
                            egui::ComboBox::from_id_salt(("convert_air", &r.name)).selected_text(air_name(&c.air)).show_ui(ui, |ui| {
                                for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                                    changed |= ui.selectable_value(&mut c.air, a.to_string(), air_name(a)).changed();
                                }
                            });
                        } else {
                            ui.label("—");
                        }
                    });
                    row.col(|ui| changed |= layer_extra(ui, c));
                } else {
                    for _ in 0..3 {
                        row.col(|ui| {
                            ui.label("—");
                        });
                    }
                }
            });
        });
    });
    (changed, layer_set)
}

/// The names of the wall styles a converted wall can take: the library's.
fn wall_layer_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| cadcraft_doc::standard_wall_layers().into_iter().map(|c| c.name).collect())
}

/// A drop-down list with a search field at its top: typing narrows the list. Returns the combo's response and the value (the first of an item) chosen.
fn search_combo<S: std::hash::Hash + std::fmt::Debug>(ui: &mut egui::Ui, salt: S, shown: &str, width: f32, items: &[(String, String)], current: &str) -> (egui::Response, Option<String>) {
    let filter_id = ui.scope_id().with(("search_combo_filter", &salt));
    let mut chosen = None;
    let combo = egui::ComboBox::from_id_salt(&salt).selected_text(shown).width(width).show_ui(ui, |ui| {
        let mut filter: String = ui.memory(|m| m.data.get_temp(filter_id)).unwrap_or_default();
        let field = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(crate::i18n::t("Type to search")).desired_width(width - 16.0));
        if !field.has_focus() && filter.is_empty() {
            field.request_focus();
        }
        ui.memory_mut(|m| m.data.insert_temp(filter_id, filter.clone()));
        let wanted = filter.trim().to_lowercase();
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (value, label) in items {
                if (wanted.is_empty() || label.to_lowercase().contains(&wanted) || value.to_lowercase().contains(&wanted))
                    && ui.selectable_label(value == current, label).clicked()
                {
                    chosen = Some(value.clone());
                }
            }
        });
    });
    if combo.inner.is_none() || chosen.is_some() {
        ui.memory_mut(|m| m.data.remove::<String>(filter_id));
    }
    (combo.response, chosen)
}

fn wall_style_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| cadcraft_doc::standard_wall_styles().into_iter().filter(|s| s.glazed_above_mm.is_none()).map(|s| s.name).collect())
}

fn kind_label(kinds: &[(&str, &'static str)], kind: &str) -> &'static str {
    crate::i18n::t(kinds.iter().find(|k| k.0 == kind).map_or("Ignore", |k| k.1))
}

/// A list of kinds; returns whether the choice changed.
fn choose_kind(ui: &mut egui::Ui, id: (&str, &str), kinds: &[(&str, &'static str)], kind: &mut String) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).width(150.0).selected_text(kind_label(kinds, kind)).show_ui(ui, |ui| {
        for (value, label) in kinds {
            changed |= ui.selectable_value(kind, (*value).to_string(), crate::i18n::t(label)).changed();
        }
    });
    changed
}

/// Whether a block of this kind is an indoor or outdoor unit, which has a power.
fn is_unit(kind: &str) -> bool {
    matches!(kind, "cassette" | "ducted" | "wallUnit" | "ceilingUnit" | "floorUnit" | "splitOutdoor" | "vrfOutdoor" | "chiller")
}

/// The catalogue entry a block becomes (a piece of furniture, a fixture, a unit of the library): a list with a box to find it by typing
/// (a name, a group or an id); empty: the nearest in size, or what the name says. `options` are (id, English label, group).
fn model_combo(ui: &mut egui::Ui, block: &str, options: &[(String, String, String)], model: &mut String) -> bool {
    let mut changed = false;
    let auto = crate::i18n::t("Nearest in size");
    let shown = options.iter().find(|o| &o.0 == model).map_or_else(|| auto.to_string(), |o| crate::i18n::t(&o.1).to_string());
    egui::ComboBox::from_id_salt(("convert_block_model", block)).width(210.0).selected_text(shown).show_ui(ui, |ui| {
        let filter_id = ui.make_persistent_id(("convert_block_model_filter", block));
        let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
        let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(crate::i18n::t("Type to search")).desired_width(190.0));
        r.request_focus();
        let needle = filter.trim().to_lowercase();
        ui.data_mut(|d| d.insert_temp(filter_id, filter));
        if needle.is_empty() {
            changed |= ui.selectable_value(model, String::new(), auto.to_string()).changed();
        }
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (id, label, group) in options {
                let text = crate::i18n::t(label);
                let hay = format!("{text} {label} {group} {id}").to_lowercase();
                if needle.is_empty() || hay.contains(&needle) {
                    changed |= ui.selectable_value(model, id.clone(), text.to_string()).changed();
                }
            }
        });
    });
    changed
}

/// The entries a block of this kind can become: furniture, sanitary fixtures or the library's units of that kind; empty for the other kinds.
fn model_options(kind: &str, units: &[(String, String)]) -> Vec<(String, String, String)> {
    match kind {
        "furniture" => cadcraft_doc::furniture_models().iter().map(|m| (m.id.to_string(), m.label.to_string(), m.group.to_string())).collect(),
        "sanitary" => cadcraft_doc::SanitaryKind::ALL.iter().map(|k| (k.name().to_string(), k.label().to_string(), "Sanitary".to_string())).collect(),
        k if is_unit(k) => units.iter().filter(|(_, u)| u == k).map(|(n, _)| (n.clone(), n.clone(), kind.to_string())).collect(),
        _ => Vec::new(),
    }
}

/// The last choice of a ticked layer: the height of a rectangular duct, or the size of a pipe with no label.
fn layer_extra(ui: &mut egui::Ui, c: &mut LayerChoice) -> bool {
    let mut changed = false;
    if c.kind == "rect" || c.kind == "auto" {
        let height = ui.label(crate::tl!("Height"));
        changed |= ui.add(egui::DragValue::new(&mut c.height).range(50.0..=3000.0).suffix(" mm")).labelled_by(height.id).changed();
    } else if c.kind == "round" {
        ui.label("—");
    } else if c.kind.starts_with("cable:") {
        let circuit = ui.label(crate::tl!("Circuit"));
        changed |= ui.add(egui::TextEdit::singleline(&mut c.circuit).hint_text("TD1-C1").desired_width(70.0)).labelled_by(circuit.id).changed();
        let section = ui.label(crate::tl!("Section"));
        changed |= ui.add(egui::TextEdit::singleline(&mut c.size).hint_text("3G1.5").desired_width(60.0)).labelled_by(section.id).changed();
    } else {
        let refrigerant = c.kind.starts_with("refrigerant");
        let size = ui.label(if refrigerant { crate::tl!("Tube") } else { "DN" });
        changed |= ui.add(egui::TextEdit::singleline(&mut c.size).desired_width(46.0)).labelled_by(size.id).changed();
        if matches!(c.kind.as_str(), "refrigerantPair" | "refrigerantTriple") {
            let gas = ui.label(crate::tl!("Gas"));
            changed |= ui.add(egui::TextEdit::singleline(&mut c.gas).desired_width(46.0)).labelled_by(gas.id).changed();
        }
    }
    changed
}

/// The table of runs, one by one. Returns whether an edit changed, and a run to show.
fn runs_table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> (bool, Option<(f64, f64)>) {
    const ROWS: usize = 400;
    let (mut changed, mut show) = (false, None);
    let list: Vec<Value> = st.preview.as_ref().and_then(|v| v["list"].as_array()).cloned().unwrap_or_default();
    if list.is_empty() {
        ui.label(crate::tl!("No run yet: tick a layer, or pick an object on the drawing."));
        return (false, None);
    }
    let needle = st.search.to_lowercase();
    let has = |r: &Value, k: &str| r[k].as_str().is_some_and(|l| l.to_lowercase().contains(&needle));
    let shown: Vec<&Value> = list.iter().filter(|r| needle.is_empty() || has(r, "layer") || has(r, "size")).take(ROWS).collect();
    let accent = Tokens::get().accent;
    let reveal = if st.reveal { shown.iter().position(|r| st.focus.as_deref() == r["key"].as_str()) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_run_list").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_runs_grid", &[60.0, 150.0, 190.0, 170.0, 150.0, 130.0, 90.0, 90.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            for name in ["Keep", "Layer", "Convert as", "Size", "Air", "Detected air", "Length (m)", ""] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, shown.len(), |mut row| {
                let r = shown[row.index()];
                let Some(key) = r["key"].as_str() else { return };
                let detected = r["found"].as_str().or(r["as"].as_str()).unwrap_or("round");
                let mut e = st.edits.get(key).cloned().unwrap_or_default();
                let before = (e.skip, e.kind.clone(), e.size.clone(), e.air.clone());
                let mut on = !e.skip;
                row.col(|ui| {
                    ui.checkbox(&mut on, "");
                });
                e.skip = !on;
                let name = r["layer"].as_str().unwrap_or("");
                let focused = st.focus.as_deref() == Some(key);
                row.col(|ui| {
                    ui.label(if focused { RichText::new(name).strong().color(accent) } else { RichText::new(name) });
                });
                let mut kind = if e.kind.is_empty() { detected.to_string() } else { e.kind.clone() };
                row.col(|ui| {
                    let kinds: Vec<_> = LAYER_KINDS.iter().filter(|k| k.0 != "auto").copied().collect();
                    choose_kind(ui, ("convert_run_kind", key), &kinds, &mut kind);
                });
                e.kind = if kind == detected { String::new() } else { kind.clone() };
                row.col(|ui| {
                    // A size nothing on the plan gives (`?`) is asked for: type it here (3/8 - 5/8, a DN, 600x300, 250).
                    let hint = match r["size"].as_str() {
                        Some("?") | None => RichText::new(crate::tl!("Not found: type it")).color(accent),
                        Some(size) => RichText::new(size),
                    };
                    ui.add(egui::TextEdit::singleline(&mut e.size).hint_text(hint).desired_width(150.0));
                });
                let duct = matches!(kind.as_str(), "round" | "rect");
                row.col(|ui| {
                    if duct {
                        let shown_air = if e.air.is_empty() { crate::tl!("Layer's") } else { air_name(&e.air) };
                        egui::ComboBox::from_id_salt(("convert_run_air", key)).selected_text(shown_air).show_ui(ui, |ui| {
                            ui.selectable_value(&mut e.air, String::new(), crate::tl!("Layer's"));
                            for a in ["supply", "extract", "fresh", "exhaust"] {
                                ui.selectable_value(&mut e.air, a.to_string(), air_name(a));
                            }
                        });
                    } else {
                        ui.label("—");
                    }
                });
                // What the plan says: the air asked of the layer, else what its name or the blocks near it say.
                row.col(|ui| {
                    let asked = r["air"].as_str().filter(|a| *a != "auto");
                    let guess = r["guess"].as_str().filter(|a| *a != "auto");
                    ui.label(match (duct, asked.or(guess)) {
                        (true, Some(a)) => air_name(a).to_string(),
                        (true, None) => crate::tl!("Not found").to_string(),
                        _ => "—".to_string(),
                    });
                });
                row.col(|ui| {
                    ui.label(format!("{:.2}", r["length"].as_f64().unwrap_or(0.0)));
                });
                row.col(|ui| {
                    if ui.small_button(crate::tl!("Show")).clicked() {
                        let mid = |i: usize| Some((r["a"][i].as_f64()? + r["b"][i].as_f64()?) / 2.0);
                        show = mid(0).zip(mid(1));
                    }
                });
                if (e.skip, e.kind.clone(), e.size.clone(), e.air.clone()) != before {
                    changed = true;
                    if e.is_empty() {
                        st.edits.remove(key);
                    } else {
                        st.edits.insert(key.to_string(), e);
                    }
                }
            });
        });
    });
    if list.len() > ROWS {
        ui.label(crate::tf!("{n} more runs: use the search to find them.", n = list.len() - ROWS));
    }
    (changed, show)
}

/// The table of blocks. Returns whether the ticks or a choice changed.
fn block_table(ui: &mut egui::Ui, st: &mut ConvertDlgState, height: f32) -> bool {
    let mut changed = false;
    let rows: Vec<BlockRow> = st.blocks.iter().filter(|r| st.block_shown(r)).cloned().collect();
    if rows.is_empty() {
        ui.label(crate::tl!("This drawing has no block in model space."));
        return false;
    }
    let reveal = if st.reveal { rows.iter().position(|r| st.ticked_blocks.contains(&r.name)) } else { None };
    if reveal.is_some() {
        st.reveal = false;
    }
    egui::ScrollArea::horizontal().id_salt("convert_blocks").auto_shrink([false, true]).max_height(height + 2.0 * ROW).show(ui, |ui| {
        let mut t = fixed_table(ui, "convert_blocks_grid", &[420.0, 70.0, 130.0, 210.0, 190.0, 230.0, 150.0, 130.0, 200.0], height);
        if let Some(i) = reveal {
            t = t.scroll_to_row(i, Some(egui::Align::Center));
        }
        t.header(ROW, |mut h| {
            for name in ["Block", "Count", "Detected air", "Detected as", "Becomes", "Model", "Power (kW)", "Air", "Library"] {
                h.col(|ui| {
                    ui.strong(crate::i18n::t(name));
                });
            }
        })
        .body(|body| {
            body.rows(ROW, rows.len(), |mut row| {
                let r = &rows[row.index()];
                let mut on = st.ticked_blocks.contains(&r.name);
                row.col(|ui| {
                    let short: String = r.name.chars().take(70).collect();
                    if ui.checkbox(&mut on, short).on_hover_text(r.name.as_str()).changed() {
                        changed = true;
                        st.picked_blocks.remove(&r.name);
                        if on {
                            st.ticked_blocks.insert(r.name.clone());
                        } else {
                            st.ticked_blocks.remove(&r.name);
                        }
                    }
                });
                row.col(|ui| {
                    let n = st.picked_blocks.get(&r.name).filter(|_| on).map_or(r.count.to_string(), |h| format!("{} / {}", h.len(), r.count));
                    ui.label(n);
                });
                row.col(|ui| {
                    ui.label(if r.air == "auto" { "—" } else { air_name(&r.air) });
                });
                row.col(|ui| detected_cell(ui, &r.plan));
                let Some(c) = st.block_choices.get_mut(&r.name) else { return };
                row.col(|ui| changed |= choose_kind(ui, ("convert_block", &r.name), block_kinds(), &mut c.kind));
                // Which piece (a table, a sofa, a washbasin, a library unit) is chosen here, by typing a word to find it.
                row.col(|ui| {
                    let kind = if c.kind == "auto" { r.plan.building().unwrap_or("") } else { c.kind.as_str() };
                    let options = model_options(kind, &st.unit_models);
                    if options.is_empty() {
                        ui.label("—");
                    } else {
                        changed |= model_combo(ui, &r.name, &options, &mut c.model);
                    }
                });
                // The power of a unit: cooling and heating, kW; left empty, what the drawing says (a label near it, the code of its model).
                row.col(|ui| {
                    if is_unit(&c.kind) {
                        for (typed, hint) in [(&mut c.cooling, crate::i18n::t("Cooling")), (&mut c.heating, crate::i18n::t("Heating"))] {
                            changed |= ui.add(egui::TextEdit::singleline(typed).hint_text(hint).desired_width(60.0)).changed();
                        }
                    } else {
                        ui.label("—");
                    }
                });
                row.col(|ui| {
                    if c.kind == "fitting" {
                        egui::ComboBox::from_id_salt(("convert_block_air", &r.name)).selected_text(air_name(&c.air)).show_ui(ui, |ui| {
                            for a in ["auto", "supply", "extract", "fresh", "exhaust"] {
                                changed |= ui.selectable_value(&mut c.air, a.to_string(), air_name(a)).changed();
                            }
                        });
                    } else {
                        ui.label("—");
                    }
                });
                // Terminals and units have models; accessories do not.
                row.col(|ui| {
                    if c.kind.ends_with("Terminal")
                        || matches!(
                            c.kind.as_str(),
                            "cassette" | "ducted" | "wallUnit" | "ceilingUnit" | "floorUnit" | "splitOutdoor" | "vrfOutdoor" | "chiller"
                        )
                    {
                        changed |= ui.checkbox(&mut c.save, crate::tl!("Save as new model")).changed();
                    } else {
                        c.save = false;
                        ui.label("—");
                    }
                });
            });
        });
    });
    changed
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.convert_dlg.is_none() || of_another_drawing(app) {
        open(app);
    }
    follow_selection(app);
    let warn = Tokens::get().warn;
    let (mut ticks, mut unit_changed, mut convert_clicked, mut zoom, mut edited) = (false, false, false, false, false);
    let mut layer_set = None;
    let (mut guide, mut again) = (false, false);
    let (mut switched, mut recolour) = (false, false);
    let mut show: Option<(f64, f64)> = None;
    let mut shown_run: Option<ShownRun> = None;
    let steps = crate::stepsline::of(app, ctx);
    let mut step = None;
    let Some(st) = app.convert_dlg.as_mut() else { return };
    let path = app.session.state().ok().and_then(|s| s.path.clone());
    let store = &mut app.convert_store;
    let mut office = false;
    let tool = crate::detach::Tool { key: "convert", title: crate::tl!("Convert Existing Drawing").to_string(), size: vec2(820.0, 560.0), raise: false, scroll: false };
    crate::detach::show(&mut app.detached, ctx, tool, open_flag, |ui| {
        step = crate::stepsline::line(ui, &steps, crate::stepsline::Step::Plan);
        let tab_before = st.tab;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.tab, Tab::Auto, crate::tl!("Automatic conversion"));
            if ui.selectable_label(st.tab != Tab::Auto, crate::tl!("Set in detail")).clicked() && st.tab == Tab::Auto {
                st.tab = if st.detail == Tab::Auto { Tab::Layers } else { st.detail };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| guide = ui.button(crate::tl!("Guide")).clicked());
        });
        if st.tab != Tab::Auto {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.tab, Tab::Layers, crate::tl!("Layers"));
                ui.selectable_value(&mut st.tab, Tab::Blocks, crate::tl!("Blocks"));
                ui.selectable_value(&mut st.tab, Tab::Runs, crate::tl!("Runs: one by one"));
            });
            st.detail = st.tab;
        }
        switched = st.tab != tab_before;
        let help = if st.tab == Tab::Auto {
            crate::tl!(
                "What the window is sure of is ticked: Convert makes it. What is doubtful is listed below: tick it if it is right, choose its air, or correct it under Set in detail."
            )
        } else if st.tab == Tab::Runs {
            crate::tl!(
                "Every run found on the ticked layers: change its type, size or air, or leave it out. Pick an object on the drawing to find its run in the list."
            )
        } else if st.tab == Tab::Blocks {
            crate::tl!(
                "Doors, windows, furniture, sanitary fixtures, columns, terminals, units and duct accessories drawn as blocks. A block that says nothing of itself is taken from its layer. Convert the ducts first or at the same time: an accessory sits on a duct."
            )
        } else {
            crate::tl!(
                "Each layer is read by its name: walls, roof, slabs, columns, beams, furniture, ducts, pipes… The column Detected as says what was understood, with a warning mark when it is doubtful; change Convert as to correct it. Ducts are two parallel lines, pipes and refrigerant links one."
            )
        };
        ui.label(RichText::new(help).small());
        office = offices::line(ui, store, st);
        let kept = &*store;
        if let Some((unit, declared)) = st.units.clone().filter(|(u, d)| u != d) {
            ui.horizontal_wrapped(|ui| {
                let text = crate::tf!("⚠ The drawing says it is in {declared}, but its doors, walls or ducts are drawn in {unit}: it is read in {unit}.", declared = declared, unit = unit);
                ui.label(RichText::new(text).color(warn));
                if st.tab == Tab::Auto {
                    unit_changed |= unit_choice(ui, st);
                }
            });
        }
        if st.tab != Tab::Auto {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(crate::tl!("Search"));
            ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(180.0)).labelled_by(label.id);
            if st.tab == Tab::Layers {
                ui.checkbox(&mut st.only_ducts, crate::tl!("Only layers with ducts"));
            }
            if ui.button(crate::tl!("Tick all shown")).clicked() {
                if st.tab == Tab::Blocks {
                    // Only what the window knows how to convert.
                    let names: Vec<String> = st
                        .blocks
                        .iter()
                        .filter(|r| st.block_shown(r) && st.block_choices.get(&r.name).is_some_and(|c| c.kind != "ignore"))
                        .map(|r| r.name.clone())
                        .collect();
                    st.picked_blocks.clear();
                    st.ticked_blocks.extend(names);
                } else {
                    let names: Vec<String> = st.rows.iter().filter(|r| st.shown(r)).map(|r| r.name.clone()).collect();
                    st.ticked.extend(names);
                }
                ticks = true;
            }
            if ui.button(crate::tl!("Untick all")).clicked() {
                st.ticked.clear();
                st.ticked_blocks.clear();
                st.picked_blocks.clear();
                ticks = true;
            }
            unit_changed |= unit_choice(ui, st);
        });
        }
        ui.separator();
        // The list above and the result below (the wall pieces, the totals) share the window: the result keeps at least 210 points and 40 % of what there is,
        // so stretching the window gives it room too.
        let room = ui.available_height();
        let height = (room - (room * 0.4).max(210.0)).max(120.0);
        if st.tab == Tab::Auto {
            let a = auto_panel(ui, st, kept, height);
            again = a.again;
            recolour = a.recolour;
            ticks |= a.ticked;
            edited |= a.edited;
            show = show.or(a.show);
            shown_run = a.run;
            if let Some(key) = a.fix {
                st.focus = Some(key);
                (st.tab, st.reveal) = (Tab::Runs, true);
                switched = true;
            }
        } else if st.tab == Tab::Runs {
            let (changed, run) = runs_table(ui, st, height);
            edited |= changed;
            show = show.or(run);
        } else if st.tab == Tab::Blocks {
            ticks |= block_table(ui, st, height);
        } else {
            let (changed, set) = table(ui, st, height);
            ticks |= changed;
            layer_set = set;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            // (The button of the automatic conversion says how many.)
            if st.tab != Tab::Auto {
                ui.label(crate::tf!("Ticked: {layers} layers, {blocks} blocks", layers = st.ticked.len(), blocks = st.ticked_blocks.len()));
            }
            if ui.add_enabled(!st.nothing_ticked(), egui::Button::new(crate::tl!("Zoom to selection"))).clicked() {
                zoom = true;
            }
            // Ducts or blocks to convert, or walls, doors, a roof… ticked (which DUCTCONVERT has nothing to count for).
            let ready = st.preview.as_ref().is_some_and(|v| v["runs"].as_array().is_some_and(|r| !r.is_empty()) || v["objects"].as_u64() > Some(0))
                || st.plan_params().is_some();
            let waits = st.waits_for_walls();
            let label = if st.tab == Tab::Auto {
                let confirmed = st.doubtful_layers(kept).iter().any(|n| st.ticked.contains(n)) || st.doubtful_blocks(kept).iter().any(|n| st.ticked_blocks.contains(n));
                let (layers, blocks) = (st.ticked.len(), st.ticked_blocks.len());
                if confirmed {
                    crate::tf!("Convert what is ticked ({layers} layers, {blocks} blocks)", layers = layers, blocks = blocks).to_string()
                } else {
                    crate::tf!("Convert what is sure ({layers} layers, {blocks} blocks)", layers = layers, blocks = blocks).to_string()
                }
            } else {
                crate::tl!("Convert").to_string()
            };
            if ui.add_enabled(ready && !waits && st.height_ok(), egui::Button::new(label)).clicked() {
                convert_clicked = true;
            }
            ui.checkbox(&mut st.connect_terminals, crate::tl!("Connect the new terminals with flexible ducts"));
            ui.checkbox(&mut st.keep_originals, crate::tl!("Keep the originals visible"));
        });
        others::section(ui, st, path.as_deref());
        if let Some(m) = &st.message {
            // A report is as long as what was made: it scrolls, and leaves room for what is below it.
            let height = if st.preview.is_none() { f32::INFINITY } else { ui.available_height() * 0.4 };
            egui::ScrollArea::vertical().id_salt("convert_report").max_height(height).show(ui, |ui| {
                if !st.left.is_empty() {
                    ui.label(RichText::new(crate::tl!("Left as they were: go and see")).strong());
                    for l in &st.left {
                        ui.horizontal_wrapped(|ui| {
                            show = show.or(next_place(ui, &l.why, &l.at));
                            ui.label(RichText::new(format!("{}: {}", crate::i18n::t(&l.why), l.count)).color(warn));
                        });
                    }
                    ui.separator();
                }
                ui.label(if st.error { RichText::new(m).color(warn) } else { RichText::new(m) });
            });
        }
        let has_wall_layers = !st.wall_layers().is_empty();
        let Some(v) = &st.preview else { return };
        // Only walls, doors, a roof… ticked: the answer of DUCTCONVERT is empty and says nothing of them.
        let plan_only = st.plan_params().is_some() && v["unit"].is_null();
        let waits = st.waits_for_walls();
        egui::ScrollArea::vertical().id_salt("convert_result").auto_shrink([false, false]).show(ui, |ui| {
            let runs = v["runs"].as_array().map(Vec::as_slice).unwrap_or_default();
            if !runs.is_empty() {
                egui::Grid::new("convert_runs").striped(true).num_columns(4).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
                    for h in ["Network", "Size", "Runs", "Length (m)"] {
                        ui.strong(crate::i18n::t(h));
                    }
                    ui.end_row();
                    for r in runs {
                        ui.label(kind_label(&LAYER_KINDS, r["as"].as_str().unwrap_or("")));
                        ui.label(r["size"].as_str().unwrap_or(""));
                        ui.label(r["count"].to_string());
                        ui.label(format!("{:.2}", r["length"].as_f64().unwrap_or(0.0)));
                        ui.end_row();
                    }
                });
            } else if !st.ticked.is_empty() && !plan_only {
                ui.label(RichText::new(crate::tl!("No run found on the ticked layers.")).color(warn));
            }
            if waits {
                ui.label(RichText::new(crate::tl!("Convert the walls first: doors and windows are put on walls, and the drawing has none.")).color(warn));
            }
            if !st.wall_groups.is_empty() || has_wall_layers {
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Lines alone as walls of (mm, 0 = leave them)"));
                    let r = ui.add(egui::TextEdit::singleline(&mut st.wall_single).hint_text("0").desired_width(60.0));
                    if r.lost_focus() && r.changed() {
                        edited = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Wall height (mm)"));
                    let r = ui.add(egui::TextEdit::singleline(&mut st.wall_height).hint_text("2500").desired_width(60.0));
                    if r.changed() {
                        edited = true;
                    }
                    if !height_text_ok(&st.wall_height) {
                        ui.colored_label(ui.visuals().error_fg_color, crate::tl!("The wall height is a number of millimetres from 500 to 20000."));
                    }
                });
                if ui.checkbox(&mut st.wall_stack, crate::tl!("Add up all the pieces drawn side by side automatically")).changed() {
                    edited = true;
                }
            }
            if !st.wall_groups.is_empty() {
                ui.label(RichText::new(crate::tl!("Wall pieces found, by thickness")).strong());
                egui::Grid::new("convert_wall_groups").striped(true).num_columns(6).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
                    for h in ["", "Thickness (mm)", "Pieces", "Length (m)", "Wall style", ""] {
                        ui.strong(if h.is_empty() { "" } else { crate::i18n::t(h) });
                    }
                    ui.end_row();
                    for g in st.wall_groups.clone() {
                        let key = format!("{:.0}", g["thickness"].as_f64().unwrap_or(0.0));
                        let sizes: Vec<f64> = g["layers"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
                        let mut picked = st.wall_pick.contains(&key);
                        if ui.checkbox(&mut picked, "").on_hover_text(crate::i18n::t("Tick the pieces that go together, then Add up")).changed() {
                            if picked {
                                st.wall_pick.insert(key.clone());
                            } else {
                                st.wall_pick.remove(&key);
                            }
                        }
                        if sizes.len() > 1 {
                            ui.label(format!("{key} = {}", sizes.iter().map(|t| format!("{t:.0}")).collect::<Vec<_>>().join(" + ")));
                        } else {
                            ui.label(&key);
                        }
                        ui.label(g["count"].to_string());
                        ui.label(format!("{:.2}", g["length"].as_f64().unwrap_or(0.0)));
                        let current = g["style"].as_str().unwrap_or("").to_string();
                        let shown = if g["found"] == json!(false) { crate::tf!("{style} (no library style is near)", style = crate::i18n::t(&current)) } else { crate::i18n::t(&current).to_string() };
                        let items: Vec<(String, String)> = wall_style_names().iter().map(|n| (n.clone(), crate::i18n::t(n).to_string())).collect();
                        let (response, chosen) = search_combo(ui, ("convert_wall_style", &key), &shown, 330.0, &items, &current);
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::tf!("Wall style for {t} mm", t = key)));
                        if let Some(name) = chosen {
                            // A style chosen replaces the layers chosen one by one.
                            st.wall_layer_types.remove(&key);
                            st.wall_styles.insert(key.clone(), name);
                            edited = true;
                        }
                        if ui.button(crate::tl!("Show")).on_hover_text(crate::tf!("Select the {t} mm pieces on the drawing", t = key)).clicked() {
                            st.show_pieces = g["pieces"].as_array().cloned();
                        }
                        ui.end_row();
                        // The layers found in the wall, each of a type chosen from the individual layers.
                        if sizes.len() > 1 {
                            ui.label("");
                            ui.label(RichText::new(crate::tl!("Layers of the wall")).weak());
                            ui.label("");
                            ui.label("");
                            ui.horizontal(|ui| {
                                let kinds = st.wall_layer_types.get(&key).cloned().unwrap_or_default();
                                for (i, t) in sizes.iter().enumerate() {
                                    let now = kinds.get(i).cloned().unwrap_or_default();
                                    let shown = if now.is_empty() { format!("{t:.0}: {}", crate::tl!("Unknown material")) } else { format!("{t:.0}: {}", crate::i18n::t(&now)) };
                                    let mut items = vec![(String::new(), crate::tl!("Unknown material").to_string())];
                                    items.extend(wall_layer_names().iter().map(|n| (n.clone(), crate::i18n::t(n).to_string())));
                                    let (response, chosen) = search_combo(ui, ("convert_wall_layer", &key, i), &shown, 150.0, &items, &now);
                                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::tf!("Layer {n} of the {t} mm walls", n = i + 1, t = key)));
                                    if let Some(name) = chosen {
                                        let list = st.wall_layer_types.entry(key.clone()).or_default();
                                        list.resize(sizes.len(), String::new());
                                        if let Some(slot) = list.get_mut(i) {
                                            *slot = name;
                                        }
                                        st.wall_styles.remove(&key);
                                        edited = true;
                                    }
                                }
                            });
                            ui.label("");
                            ui.end_row();
                        }
                    }
                });
                // The pieces ticked go together: one wall made of them.
                ui.horizontal_wrapped(|ui| {
                    let add = ui.add_enabled(st.wall_pick.len() > 1, egui::Button::new(crate::tl!("Add up the ticked pieces"))).on_hover_text(crate::i18n::t(
                        "The ticked pieces that touch side by side become one wall, whose thickness is their sum",
                    ));
                    if add.clicked() {
                        let pick: Vec<String> = std::mem::take(&mut st.wall_pick).into_iter().collect();
                        st.wall_combos.retain(|c| !c.iter().any(|k| pick.contains(k)));
                        st.wall_combos.push(pick);
                        edited = true;
                    }
                    let mut undo = None;
                    for (i, c) in st.wall_combos.iter().enumerate() {
                        if ui.small_button(format!("{} \u{2715}", c.join(" + "))).on_hover_text(crate::i18n::t("Separate these pieces again")).clicked() {
                            undo = Some(i);
                        }
                    }
                    if let Some(i) = undo {
                        st.wall_combos.remove(i);
                        edited = true;
                    }
                });
            }
            if plan_only {
                let objects: usize = st.rows.iter().filter(|r| st.ticked.contains(&r.name)).map(|r| r.objects).sum();
                ui.label(crate::tf!("To convert by name: {n} objects on the ticked layers.", n = objects));
            }
            if v["objects"].as_u64() > Some(0) {
                ui.label(crate::tf!("Blocks to convert: {n}", n = v["objects"]));
            }
            let unit = v["unit"].as_str().unwrap_or("");
            if !plan_only && !unit.is_empty() {
                ui.label(crate::tf!(
                    "Read in {unit}. Lines not recognized: {lines}. Other objects skipped: {others}.",
                    unit = unit,
                    lines = v["unrecognized"],
                    others = v["skipped"]
                ));
            }
            for w in v["warnings"].as_array().into_iter().flatten().take(MAX_WARNINGS) {
                ui.horizontal(|ui| {
                    let measured = w["measured"].as_str().unwrap_or("");
                    let text = if w["what"] == "height" {
                        crate::tf!("No size label: {size} supposed", size = measured)
                    } else {
                        crate::tf!(
                            "Label Ø{label} beside a duct measured Ø{measured}",
                            label = w["text"].as_str().unwrap_or("").trim_start_matches('Ø'),
                            measured = measured.trim_start_matches('Ø')
                        )
                    };
                    ui.label(RichText::new(text).color(warn));
                    if ui.small_button(crate::tl!("Show")).clicked() {
                        show = w["at"][0].as_f64().zip(w["at"][1].as_f64());
                    }
                });
            }
        });
    });
    // Closing, or going to another step, leaves nothing selected by the window.
    if !*open_flag || step.is_some() {
        if let Some(st) = app.convert_dlg.as_mut() {
            st.ticked.clear();
            st.ticked_blocks.clear();
        }
        highlight(app);
        crate::stepsline::go(app, step);
        return;
    }
    let mut failed = None;
    if let Some(p) = layer_set {
        failed = app.run("layer.set", p).err();
        read_layers(app);
        highlight(app);
    }
    if unit_changed {
        read_layers(app);
    }
    if guide {
        app.ui.dialog = Some("convertguide".into());
    }
    // A tab shows its own objects on the drawing.
    if switched && app.convert_dlg.as_ref().is_some_and(|s| s.tab == Tab::Auto) {
        auto_tick(app);
    } else if switched && app.convert_dlg.as_ref().is_some_and(|s| s.tab != Tab::Runs) {
        highlight(app);
    }
    if recolour {
        highlight(app);
    }
    if office && let Some(st) = app.convert_dlg.as_mut() {
        // What was proposed came from the other office.
        st.choices.clear();
        st.block_choices.clear();
    }
    if again || office {
        read_layers(app);
        auto_tick(app);
    } else if ticks || unit_changed {
        ticked_changed(app);
    } else if edited {
        refresh(app);
    }
    if let Some(p) = app.convert_dlg.as_mut().and_then(|st| st.show_pieces.take()) {
        select_wall_pieces(app, &p);
    }
    if convert_clicked {
        convert(app);
        highlight(app);
    }
    if zoom {
        select_ticked(app, true);
        failed = app.run("zoom", json!({ "mode": "object" })).err();
        highlight(app);
    }
    if let Some((x, y)) = show {
        // Twelve metres around the place: enough of the plan to see where it is.
        let r = 6000.0 / app.session.doc().map_or(1.0, |d| cadcraft_doc::HvacUnits::of(d).mm_per_unit);
        failed = app.run("zoom", json!({ "mode": "window", "p1": [x - r, y - r], "p2": [x + r, y + r] })).err();
    }
    if let Some(run) = shown_run {
        select_run(app, &run);
    }
    if let (Some(e), Some(st)) = (failed, app.convert_dlg.as_mut()) {
        st.fail(e);
    }
}
