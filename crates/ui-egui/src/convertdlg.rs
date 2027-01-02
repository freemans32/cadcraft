//! The Convert Existing Drawing window (DUCTCONVERT typed with no parameters, or the HVAC tab): one
//! tab for the layers (ducts, pipes, refrigerant links), one for the blocks (terminals, units,
//! accessories). What is ticked is selected on the drawing, then converted. Everything goes through
//! DUCTCONVERT, SELECT and LAYER.SET.

mod picking;

mod auto;

mod tables;

mod colors;
mod offices;
mod others;

pub use offices::Store;
pub(crate) use picking::plan_click;

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_color::Color;
use cadcraft_geom::Vec2;
use egui::{RichText, vec2};
use serde_json::{Value, json};

use self::auto::{ShownRun, auto_panel, plan_summary, unit_choice};
use self::picking::{auto_tick, follow_selection, highlight, is_annotation, select_run, select_ticked, select_wall_pieces};
use self::tables::{block_table, is_unit, kind_label, next_place, runs_table, search_combo, table, wall_layer_names, wall_style_names};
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
    KINDS.get_or_init(|| {
        BLOCK_KINDS.iter().copied().chain(cadcraft_engine::plan_roles().iter().filter(|r| r.blocks).map(|r| (r.id, r.label))).collect()
    })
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
const BLOCK_KINDS: [(&str, &str); 74] = [
    ("ignore", "Ignore"),
    ("fitting", "Elbow or fitting"),
    ("supplyTerminal", "Supply terminal"),
    ("extractTerminal", "Extract terminal"),
    ("freshTerminal", "Fresh air grille"),
    ("exhaustTerminal", "Exhaust grille"),
    ("transferTerminal", "Transfer grille"),
    ("cassette", "Cassette"),
    ("ducted", "Ducted unit"),
    ("wallUnit", "Wall unit"),
    ("ceilingUnit", "Ceiling unit"),
    ("floorUnit", "Floor unit"),
    ("splitOutdoor", "Split outdoor unit"),
    ("vrfOutdoor", "VRF outdoor unit"),
    ("chiller", "Chiller"),
    ("heatPumpMonobloc", "Air/water heat pump, monobloc"),
    ("heatPumpSplit", "Air/water heat pump, outdoor unit"),
    ("cassette:water", "Fan coil, cassette"),
    ("ducted:water", "Fan coil, ducted"),
    ("ceilingUnit:water", "Fan coil, ceiling unit"),
    ("floorUnit:water", "Fan coil, floor unit"),
    ("doubleFlow", "Air handling unit (double flow)"),
    ("supplyUnit", "Air handling unit (supply)"),
    ("extractUnit", "Air handling unit (extract)"),
    ("vmcBox", "Ventilation box (VMC)"),
    ("stackedDoubleFlow", "Compact air handling unit"),
    ("roofFan", "Roof extract fan"),
    ("ductFan", "Duct fan"),
    ("radiantPanel", "Radiant panel"),
    ("convector", "Electric convector"),
    ("electricTowelRail", "Electric towel rail"),
    ("unitHeater", "Unit heater"),
    ("airCurtain", "Air curtain"),
    ("damper", "Damper"),
    ("motorDamper", "Motorised damper"),
    ("vavBox", "Variable air volume box"),
    ("constantFlow", "Constant flow module"),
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
    ("elec:doubleSocket", "Double socket"),
    ("elec:socketBlock", "Socket block"),
    ("elec:floorBox", "Floor box"),
    ("elec:32ASocket", "32 A socket"),
    ("elec:switch", "Switch"),
    ("elec:presenceDetector", "Presence detector"),
    ("elec:ceilingLight", "Ceiling light"),
    ("elec:recessedLight600x600", "Recessed light 600x600"),
    ("elec:downlight", "Downlight"),
    ("elec:emergencyLight", "Emergency light"),
    ("elec:distributionBoard", "Distribution board"),
    ("elec:smokeDetector", "Smoke detector"),
    ("elec:heatDetector", "Heat detector"),
    ("elec:manualCallPoint", "Manual call point"),
    ("elec:siren", "Siren"),
    ("elec:warningLight", "Warning light"),
    ("elec:fireAlarmPanel", "Fire alarm panel"),
    ("elec:fireExtinguisher", "Fire extinguisher"),
    ("elec:fireHoseReel", "Fire hose reel"),
    ("elec:sprinkler", "Sprinkler"),
    ("elec:wiFiAccessPoint", "Wi-Fi access point"),
    ("elec:camera", "Camera"),
    ("elec:accessReader", "Access reader"),
    ("elec:intercom", "Intercom"),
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
    /// The runs clicked on the plan, by key: on the runs tab only those are converted (`None`: all the listed ones but those unticked).
    kept: Option<BTreeSet<String>>,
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
    /// The state of the drawing the preview was read from.
    read: u64,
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
    show_pieces: Option<Value>,
    /// The walls of the thickness shown alone on the plan: the axis and the width of each.
    shown_walls: Vec<(Vec2, Vec2, f64)>,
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
    /// The runs to convert alone, when they are chosen one by one.
    fn only(&self) -> Option<&BTreeSet<String>> {
        self.kept.as_ref().filter(|_| self.tab == Tab::Runs)
    }

    /// Counts the runs kept one by one in the preview there is: reading a big plan again at each click takes seconds. Whether that is all there
    /// is to do.
    fn recount(&mut self) -> bool {
        let (Some(only), Some(v)) = (self.only().cloned(), self.preview.as_mut()) else { return false };
        let mut totals: BTreeMap<(String, String), (usize, f64)> = BTreeMap::new();
        for r in v["list"].as_array_mut().into_iter().flatten() {
            let kept = r["key"].as_str().is_some_and(|k| only.contains(k) && !self.edits.get(k).is_some_and(|e| e.skip));
            r["skip"] = json!(!kept);
            if kept {
                let text = |k: &str| r[k].as_str().unwrap_or("").to_string();
                let t = totals.entry((text("as"), text("size"))).or_default();
                *t = (t.0 + 1, t.1 + r["length"].as_f64().unwrap_or(0.0));
            }
        }
        v["runs"] = totals.iter().map(|((kind, size), (n, m))| json!({ "as": kind, "size": size, "count": n, "length": m })).collect();
        v["objects"] = json!(0);
        true
    }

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
                self.block_choices.get(n).map(|c| {
                    let mut v = json!({ "name": n, "as": c.kind, "save": c.save, "air": if c.air.is_empty() { "auto" } else { c.air.as_str() } });
                    // (An empty list would be none of them.)
                    if let Some(picked) = self.picked_blocks.get(n).filter(|h| !h.is_empty()) {
                        v["only"] = json!(picked);
                    }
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
        let mut p = json!({ "layers": layers, "blocks": blocks, "edits": edits, "unit": self.read_unit(), "preview": preview, "connectTerminals": self.connect_terminals, "hide": !preview && !self.keep_originals });
        if let Some(only) = self.only() {
            p["only"] = json!(only);
        }
        p
    }

    /// What the plan conversion is asked: the ticked layers and blocks of the kinds it makes (all the others are told `none`, so only what is
    /// ticked is converted), `None` when nothing of the sort is ticked.
    fn plan_params(&self) -> Option<Value> {
        if self.only().is_some() {
            return None;
        }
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
        let layers: serde_json::Map<String, Value> = self
            .rows
            .iter()
            .map(|r| (r.name.clone(), json!(if self.ticked.contains(&r.name) { layer_kind(&r.name).unwrap_or("none") } else { "none" })))
            .collect();
        let blocks: serde_json::Map<String, Value> = self
            .blocks
            .iter()
            .map(|b| (b.name.clone(), json!(if self.ticked_blocks.contains(&b.name) { block_kind(&b.name).unwrap_or("none") } else { "none" })))
            .collect();
        let models: serde_json::Map<String, Value> = self
            .ticked_blocks
            .iter()
            .filter_map(|n| self.block_choices.get(n).filter(|c| !c.model.is_empty()).map(|c| (n.clone(), json!(c.model))))
            .collect();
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
                let plan_of =
                    plan["blocks"].as_array().and_then(|a| a.iter().find(|x| x["name"] == json!(name))).map(Detected::of).unwrap_or_default();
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
                    kept.unwrap_or(BlockChoice {
                        kind: guess.to_string(),
                        save: false,
                        air: b["air"].as_str().unwrap_or("auto").to_string(),
                        model: String::new(),
                        cooling: String::new(),
                        heating: String::new(),
                    })
                });
            }
            // Blocks only the plan conversion knows (furniture, fixtures, columns…) are listed too.
            for b in plan["blocks"].as_array().into_iter().flatten() {
                let Some(name) = b["name"].as_str().filter(|n| !st.blocks.iter().any(|r| r.name == *n)) else { continue };
                let plan_of = Detected::of(b);
                if plan_of.element() {
                    continue;
                }
                st.blocks.push(BlockRow {
                    name: name.to_string(),
                    count: b["count"].as_u64().unwrap_or(0),
                    air: "auto".into(),
                    plan: plan_of.clone(),
                });
                let kind = plan_of.building().unwrap_or("ignore").to_string();
                let kept = app.convert_store.block(name).cloned();
                st.block_choices.entry(name.to_string()).or_insert_with(|| {
                    kept.unwrap_or(BlockChoice {
                        kind,
                        save: false,
                        air: "auto".into(),
                        model: String::new(),
                        cooling: String::new(),
                        heating: String::new(),
                    })
                });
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
    if untouched {
        auto_tick(app)
    } else {
        ticked_changed(app)
    }
    app.ui.dialog = Some("ductconvert".into());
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
        let (types, stack, combine) =
            app.convert_dlg.as_ref().map(|s| (json!(s.wall_layer_types), s.wall_stack, json!(s.wall_combos))).unwrap_or_default();
        let unit = app.convert_dlg.as_ref().map_or("auto", ConvertDlgState::read_unit).to_string();
        app.run("wallconvert", json!({ "unit": unit, "layers": wall_layers, "styles": styles, "single": single, "layerTypes": types, "stack": stack, "combine": combine })).map(|v| v["groups"].as_array().cloned().unwrap_or_default()).unwrap_or_default()
    };
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.has_walls, st.wall_groups) = (has_walls, groups);
        st.read = app.session.state().map_or(0, |s| s.revision);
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
    // (Runs chosen one by one: all the rest is left on purpose.)
    let alone = app.convert_dlg.as_ref().is_some_and(|st| st.only().is_some());
    if let Ok(v) = &done
        && !alone
    {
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
                    text.push_str(&crate::tf!(
                        "{n} objects created. The originals are hidden; Undo brings them back and removes the new objects.",
                        n = n
                    ));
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
                if !alone {
                    st.others.asked = Some(asked);
                }
                // A second click would draw them again.
                st.preview = None;
                if alone {
                    // The next runs are clicked on the same layers.
                    st.kept = Some(BTreeSet::new());
                } else {
                    st.ticked.clear();
                    st.ticked_blocks.clear();
                    st.picked_blocks.clear();
                }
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
    if alone {
        refresh(app);
    }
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
    let (on_a_layout, mut to_model) = (picking::on_a_layout(app), false);
    let Some(st) = app.convert_dlg.as_mut() else { return };
    let path = app.session.state().ok().and_then(|s| s.path.clone());
    let store = &mut app.convert_store;
    let mut office = false;
    let mut share = store.split;
    let tool = crate::detach::Tool {
        key: "convert",
        title: crate::tl!("Convert Existing Drawing").to_string(),
        size: vec2(820.0, 585.0),
        raise: false,
        scroll: false,
    };
    crate::detach::show(&mut app.detached, ctx, tool, open_flag, |ui| {
        step = step.or(crate::stepsline::line(ui, &steps, crate::stepsline::Step::Plan));
        let tab_before = st.tab;
        ui.label(RichText::new(crate::tl!("Beta tool, with plenty of room for improvement: check and correct the result.")).color(warn));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.tab, Tab::Auto, crate::tl!("Automatic conversion"));
            if ui.selectable_label(st.tab != Tab::Auto, crate::tl!("Set in detail")).clicked() && st.tab == Tab::Auto {
                st.tab = if st.detail == Tab::Auto { Tab::Layers } else { st.detail };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| guide |= ui.button(crate::tl!("Guide")).clicked());
        });
        if st.tab != Tab::Auto {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.tab, Tab::Layers, crate::tl!("Layers"));
                ui.selectable_value(&mut st.tab, Tab::Blocks, crate::tl!("Blocks"));
                ui.selectable_value(&mut st.tab, Tab::Runs, crate::tl!("Runs: one by one"));
            });
            st.detail = st.tab;
        }
        switched |= st.tab != tab_before;
        let help = if st.tab == Tab::Auto {
            crate::tl!(
                "What the window is sure of is ticked: Convert makes it. What is doubtful is listed below: tick it if it is right, choose its air, or correct it under Set in detail."
            )
        } else if st.tab == Tab::Runs {
            crate::tl!(
                "Every run found on the ticked layers: change its type, size or air, or leave it out. Click a run on the drawing to convert it alone; click others to add them, Shift+click to take one back."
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
        if on_a_layout && st.tab == Tab::Runs {
            to_model |= picking::to_the_model_tab(ui);
        }
        office |= offices::line(ui, store, st);
        let kept = &*store;
        if let Some((unit, declared)) = st.units.clone().filter(|(u, d)| u != d) {
            ui.horizontal_wrapped(|ui| {
                let text = crate::tf!(
                    "⚠ The drawing says it is in {declared}, but its doors, walls or ducts are drawn in {unit}: it is read in {unit}.",
                    declared = declared,
                    unit = unit
                );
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
                if st.tab == Tab::Runs {
                    if ui.button(crate::tl!("Keep all")).clicked() {
                        st.kept = None;
                        st.edits.values_mut().for_each(|e| e.skip = false);
                        edited = true;
                    }
                    if ui.button(crate::tl!("Keep none")).clicked() {
                        st.kept = Some(BTreeSet::new());
                        edited |= !st.recount();
                    }
                } else if ui.button(crate::tl!("Tick all shown")).clicked() {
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
                if st.tab != Tab::Runs && ui.button(crate::tl!("Untick all")).clicked() {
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
            again |= a.again;
            recolour |= a.recolour;
            ticks |= a.ticked;
            edited |= a.edited;
            show = show.or(a.show);
            shown_run = shown_run.take().or(a.run);
            if let Some(key) = a.fix {
                st.focus = Some(key);
                (st.tab, st.reveal) = (Tab::Runs, true);
                switched = true;
            }
            ui.separator();
        } else {
            // At least the header and three rows above, the buttons and three rows below.
            let split = crate::splitbar::Split::new(ui, share, height + tables::ROW, (4.5 * tables::ROW, 5.0 * tables::ROW));
            let size = vec2(ui.available_width(), split.top);
            ui.allocate_ui(size, |ui| {
                ui.set_min_size(size);
                // Its header and its horizontal scroll bar are not in the height of a table.
                let height = split.top - 1.5 * tables::ROW;
                if st.tab == Tab::Runs {
                    let (changed, run) = runs_table(ui, st, height);
                    edited |= changed;
                    show = show.or(run);
                } else if st.tab == Tab::Blocks {
                    ticks |= block_table(ui, st, height);
                } else {
                    let (changed, set) = table(ui, st, height);
                    ticks |= changed;
                    layer_set = layer_set.take().or(set);
                }
            });
            split.bar(ui, crate::tl!("Share of the table and of the result below"), &mut share);
        }
        ui.horizontal_wrapped(|ui| {
            // (The button of the automatic conversion says how many.)
            if let Some(only) = st.only() {
                ui.label(crate::tf!("Runs kept: {n}", n = only.len()));
            } else if st.tab != Tab::Auto {
                ui.label(crate::tf!("Ticked: {layers} layers, {blocks} blocks", layers = st.ticked.len(), blocks = st.ticked_blocks.len()));
            }
            if ui.add_enabled(!st.nothing_ticked(), egui::Button::new(crate::tl!("Zoom to selection"))).clicked() {
                zoom = true;
            }
            // Ducts or blocks to convert, or walls, doors, a roof… ticked (which DUCTCONVERT has nothing to count for).
            let ready = st.preview.as_ref().is_some_and(|v| v["runs"].as_array().is_some_and(|r| !r.is_empty()) || v["objects"].as_u64() > Some(0))
                || st.plan_params().is_some();
            let waits = st.only().is_none() && st.waits_for_walls();
            let label = if st.tab == Tab::Auto {
                let confirmed = st.doubtful_layers(kept).iter().any(|n| st.ticked.contains(n))
                    || st.doubtful_blocks(kept).iter().any(|n| st.ticked_blocks.contains(n));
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
        let one_by_one = st.only().is_some();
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
            } else if one_by_one {
                ui.label(crate::tl!("No run kept: click one on the drawing, or tick it in the list."));
            } else if !st.ticked.is_empty() && !plan_only {
                ui.label(RichText::new(crate::tl!("No run found on the ticked layers.")).color(warn));
            }
            if waits {
                ui.label(
                    RichText::new(crate::tl!("Convert the walls first: doors and windows are put on walls, and the drawing has none.")).color(warn),
                );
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
                        let shown = if g["found"] == json!(false) {
                            crate::tf!("{style} (no library style is near)", style = crate::i18n::t(&current))
                        } else {
                            crate::i18n::t(&current).to_string()
                        };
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
                            st.show_pieces = Some(g.clone());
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
                                    let shown = if now.is_empty() {
                                        format!("{t:.0}: {}", crate::tl!("Unknown material"))
                                    } else {
                                        format!("{t:.0}: {}", crate::i18n::t(&now))
                                    };
                                    let mut items = vec![(String::new(), crate::tl!("Unknown material").to_string())];
                                    items.extend(wall_layer_names().iter().map(|n| (n.clone(), crate::i18n::t(n).to_string())));
                                    let (response, chosen) = search_combo(ui, ("convert_wall_layer", &key, i), &shown, 150.0, &items, &now);
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::ComboBox,
                                            true,
                                            crate::tf!("Layer {n} of the {t} mm walls", n = i + 1, t = key),
                                        )
                                    });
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
                    let add = ui
                        .add_enabled(st.wall_pick.len() > 1, egui::Button::new(crate::tl!("Add up the ticked pieces")))
                        .on_hover_text(crate::i18n::t("The ticked pieces that touch side by side become one wall, whose thickness is their sum"));
                    if add.clicked() {
                        let pick: Vec<String> = std::mem::take(&mut st.wall_pick).into_iter().collect();
                        st.wall_combos.retain(|c| !c.iter().any(|k| pick.contains(k)));
                        st.wall_combos.push(pick);
                        edited = true;
                    }
                    let mut undo = None;
                    for (i, c) in st.wall_combos.iter().enumerate() {
                        if ui
                            .small_button(format!("{} \u{2715}", c.join(" + ")))
                            .on_hover_text(crate::i18n::t("Separate these pieces again"))
                            .clicked()
                        {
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
    app.convert_store.split = share;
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
    } else if switched {
        highlight(app);
        // Runs chosen one by one count on their own tab only.
        edited |= app.convert_dlg.as_ref().is_some_and(|s| s.kept.is_some());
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
    if to_model {
        failed = app.run("layout.set", json!({ "name": "Model" })).err();
    }
    if convert_clicked {
        convert(app);
        highlight(app);
    }
    if zoom && let Some((lo, hi)) = app.convert_dlg.as_ref().filter(|s| s.tab == Tab::Runs).and_then(picking::runs_box) {
        failed = app.run("zoom", json!({ "mode": "window", "p1": [lo.x, lo.y], "p2": [hi.x, hi.y] })).err();
    } else if zoom {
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
    app.canvas.tints.runs = app.convert_dlg.as_ref().map(|st| [picking::kept_runs(st), st.shown_walls.clone()].concat()).unwrap_or_default();
    if let (Some(e), Some(st)) = (failed, app.convert_dlg.as_mut()) {
        st.fail(e);
    }
}
