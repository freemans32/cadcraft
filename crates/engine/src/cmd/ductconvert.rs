//! DUCTCONVERT: turns a drawing made elsewhere into CADCraft HVAC objects, layer by layer for the
//! runs (round and rectangular ducts drawn as two lines, pipes and refrigerant links drawn as one)
//! and block by block for terminals, units and duct accessories. Elbows, tees and reducers are
//! drawn by CADCraft where the runs meet. The original objects stay.

mod placing_blocks;

mod reading;

mod words;

mod lines;

use std::collections::{BTreeMap, HashMap, HashSet};

use cadcraft_doc::{EntityKind, Handle, HvacUnits};
use cadcraft_geom::{Mat3, Vec2};
use serde_json::{Value, json};

use self::lines::{bellows, detect, distance, in_footprint, too_many};
pub(super) use self::placing_blocks::has_body;
use self::placing_blocks::{Placing, block_reducers, blocks_left, layer_symbols, on_a_plenum, outlets_of, place, plenum_zones};
use self::reading::{kind_here, placing, read};
use self::words::{air_guesses, altitude_in, base_name, diameter_in, flow_in, label_distance, leading_number, near, near_within, sides_in, tubes_in};
pub(super) use self::words::{guess, guess_air, guess_layer, plain};
use super::{CommandSpec, bad, bool_or, str_param};
use crate::{Result, Session};
pub(super) use cadcraft_doc::says;

/// Standard round duct diameters, mm.
const DIAMETERS: [f64; 18] =
    [80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 355.0, 400.0, 450.0, 500.0, 560.0, 630.0, 710.0, 800.0, 900.0, 1000.0, 1250.0];
/// Pairing compares every line with every other: a layer beyond this is refused.
const MAX_LINES: usize = 8000;
/// The most blocks converted in one call, and the most refusals reported.
const MAX_BLOCKS: usize = 2000;
const MAX_PROBLEMS: usize = 20;
/// The most runs listed in a preview.
const MAX_LIST: usize = 3000;
/// What a layer of single lines can be (a PIPEADD service).
const PIPES: [&str; 11] = [
    "refrigerantPair",
    "refrigerantTriple",
    "refrigerantLiquid",
    "refrigerantGas",
    "condensate",
    "chilledWater",
    "hotWater",
    "changeOver",
    "coldWater",
    "domesticHotWater",
    "wasteWater",
];
/// What a block can become, after `ignore`.
const TERMINALS: [(&str, &str); 4] =
    [("supplyTerminal", "supply"), ("extractTerminal", "extract"), ("freshTerminal", "fresh"), ("exhaustTerminal", "exhaust")];
const EQUIPMENT: [&str; 19] = [
    "cassette",
    "ducted",
    "wallUnit",
    "ceilingUnit",
    "floorUnit",
    "splitOutdoor",
    "vrfOutdoor",
    "chiller",
    "heatPumpMonobloc",
    "heatPumpSplit",
    "radiantPanel",
    "convector",
    "electricTowelRail",
    "unitHeater",
    "airCurtain",
    // The same units fed with water: fan coils.
    "cassette:water",
    "ducted:water",
    "ceilingUnit:water",
    "floorUnit:water",
];
/// A block that is an elbow, a tee or another fitting is not made: CADCraft draws them. It tells the air of the ducts it sits on.
const FITTING: &str = "fitting";
/// The air handling units a block can become: a CTA, a ventilation box (caisson VMC).
const AHUS: [&str; 7] = ["doubleFlow", "supplyUnit", "extractUnit", "vmcBox", "stackedDoubleFlow", "roofFan", "ductFan"];
const ACCESSORIES: [&str; 7] = ["damper", "fireDamper", "silencer", "flexConnector", "motorDamper", "vavBox", "constantFlow"];
/// A transfer grille: a terminal no duct ends on.
const TRANSFER: &str = "transferTerminal";
/// What a block may become through the controls and the electrical tools: `control:<kind of CONTROLADD>`, `elec:<kind of ELECDEVICEADD>`.
const CONTROLS: [&str; 9] =
    ["thermostat", "roomTemperature", "co2", "humidity", "occupancy", "vrfRemote", "valveActuator", "damperActuator", "controller"];

/// Whether `kind` is `cable:<usage>`: a layer whose lines (and polylines) are electrical cables of that usage.
fn cable_kind(kind: &str) -> bool {
    kind.strip_prefix("cable:").is_some_and(|u| cadcraft_doc::CableUsage::parse(u).is_some())
}

/// The layers asked as cables, each with its usage and its lines.
fn cable_layers<'a>(layers: &'a [Layer], plan: &Plan) -> Vec<(String, &'a Layer, Vec<Seg>)> {
    layers
        .iter()
        .filter(|l| cable_kind(&l.kind))
        .filter_map(|l| Some((l.kind.strip_prefix("cable:")?.to_string(), l, plan.layers.get(&l.name.to_lowercase())?.lines.clone())))
        .collect()
}

/// How many lines the cable layers hold.
fn cable_lines(cables: &[(String, &Layer, Vec<Seg>)]) -> usize {
    cables.iter().map(|c| c.2.len()).sum()
}

/// Most cable runs one conversion makes.
const MAX_CABLES: usize = 3000;

/// The cables of `layers` of a cable kind: each chain of lines joined end to end is one `cableadd`, on the circuit and with the section the
/// layer was given (`circuit`, `size`: « 3G1.5 », or a number in mm²). Returns the handles made, the runs refused and where the made ones are.
fn make_cables(s: &mut Session, cables: &[(String, &Layer, Vec<Seg>)], mm: f64) -> (Vec<Value>, Vec<String>, Vec<Footprint>) {
    let (mut handles, mut problems, mut made, mut count) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for (usage, layer, lines) in cables {
        let mut chains: Vec<Vec<Vec2>> = Vec::new();
        for l in lines.iter().filter(|l| l.a.dist(l.b) * mm >= 100.0) {
            match chains.last_mut() {
                Some(c) if c.last().is_some_and(|e| e.dist(l.a) * mm <= 5.0) => c.push(l.b),
                _ => chains.push(vec![l.a, l.b]),
            }
        }
        for c in chains {
            if count >= MAX_CABLES {
                problems.push(format!("{}: at most {MAX_CABLES} cables at a time", layer.name));
                break;
            }
            count += 1;
            let mut call = json!({ "points": c.iter().map(|p| json!([p.x, p.y])).collect::<Vec<_>>(), "usage": usage });
            for (key, from) in [("circuit", "circuit"), ("section", "size")] {
                if let Some(v) = str_param(&layer.ask, from).map(str::trim).filter(|v| !v.is_empty()) {
                    call[key] = json!(v);
                }
            }
            if let Some(mm2) = layer.ask.get("size").and_then(Value::as_f64) {
                call["section"] = json!(mm2);
            }
            match super::elec::run_cable_add(s, &call) {
                Ok(v) => {
                    handles.extend(v["handles"].as_array().cloned().unwrap_or_default());
                    let axes = c.iter().zip(c.iter().skip(1)).map(|(a, b)| Seg { a: *a, b: *b });
                    made.extend(axes.map(|axis| Footprint { layer: layer.name.to_lowercase(), axis, d: 0.0 }));
                }
                Err(e) => problems.push(format!("{}: {e}", layer.name)),
            }
        }
    }
    (handles, problems, made)
}

/// Whether `kind` is a control device or an electrical device a block can become.
fn device_kind(kind: &str) -> bool {
    kind.strip_prefix("control:").is_some_and(|k| CONTROLS.contains(&k))
        || kind.strip_prefix("elec:").is_some_and(|k| cadcraft_doc::DeviceKind::parse(k).is_some())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new("ductconvert", "Convert Existing Drawing", run).menu(&["Draw", "HVAC", "Convert Existing Drawing"]).params(
        "{layers?: [name | {name, as?: round|rect|<a pipe service>|<a device, as for blocks: each circle of the layer becomes one>, air?, height? (mm, a rectangular duct with no WxH label; default 300), \
         size? (a pipe with no label: DN, or a refrigerant tube \"3/8\"), gas?}] (or layer: one name), blocks?: [{name (without the export's numbers), \
         as: fitting (an elbow or tee: `air` is given to the converted ducts it sits on)|supplyTerminal|extractTerminal|freshTerminal|exhaustTerminal|cassette|ducted|wallUnit|ceilingUnit|floorUnit|splitOutdoor|vrfOutdoor|chiller|damper|fireDamper|silencer|flexConnector|control:<thermostat, roomTemperature, co2, humidity, occupancy, vrfRemote, valveActuator, \
         damperActuator, controller>|elec:<socket, switch, presenceDetector, ceilingLight, recessedLight600x600, downlight, emergencyLight, distributionBoard>, \
         save? (true: keep it as a model of the drawing), only? (handles: just those references), air? (for a fitting: auto|supply|extract|fresh|exhaust)}], connectTerminals? (flexible ducts to the new terminals), edits? ([{key (from `list`), skip?, as?: round|rect|<a pipe service>, size? (\"250\", \"600x300\", \"3/8 - 5/8\", a DN), air?}]: run by run changes), only? (keys from `list`: just those runs are made and their lines hidden, nothing else: no other run, no block, no device, no cable), unit?: auto|mm|cm|m, hide? (hide the lines and blocks that were converted), preview?} → \
         {unit, runs: [{as, size, count, length (m)}], found: {layer: round ducts}, layerKind: {layer: what its name says (refrigerantPair, condensate…, control:thermostat…, ignore)}, layerSymbols: {layer (lower case): circles}, blocks: [{name, count, guess (an assembly of a unit and its terminals: ducted), nested (only seen inside a block whose name says nothing), fromLayer (a terminal by its layer, its size and its outline: its name says nothing)}], objects, unrecognized, unrecognizedAt ([[x, y]]: where those lines are, by 2 m squares), warnings, problems, handles, blocksLeft and blocksLeftAt (references on duct layers nothing is made of)}",
    )]
}

#[derive(Clone, Copy)]
struct Seg {
    a: Vec2,
    b: Vec2,
}

#[derive(Clone, Copy)]
struct Run {
    d: f64,
    axis: Seg,
}

/// What names a run across previews: its layer and the two ends of its axis in millimetres, with the unit read, whichever it is drawn from.
fn key_of(layer: &str, axis: Seg, mm: f64) -> String {
    let (a, b) = if (axis.a.x, axis.a.y) <= (axis.b.x, axis.b.y) { (axis.a, axis.b) } else { (axis.b, axis.a) };
    format!("{}:{:.1},{:.1}:{:.1},{:.1}", layer.to_lowercase(), a.x * mm, a.y * mm, b.x * mm, b.y * mm)
}

/// A layer asked for, and what it holds.
struct Layer {
    name: String,
    kind: String,
    ask: Value,
}

/// The straight lines of a layer in model space.
#[derive(Default)]
struct Drawn {
    lines: Vec<Seg>,
    skipped: usize,
    /// Its circles: centre, radius, handle (a symbol drawn by hand: a thermostat, a remote control).
    circles: Vec<(Vec2, f64, Handle)>,
}

/// A reference to a block: where its drawing is, and how big.
struct Block {
    name: String,
    handle: Handle,
    centre: Vec2,
    /// Along and across the reference's own axis, drawing units.
    size: (f64, f64),
    rotation: f64,
    /// The straight lines of its drawing, in the drawing's coordinates (a reducer drawn as a block is measured on them).
    lines: Vec<Seg>,
    layer: String,
    /// Drawn inside a reference whose name says nothing (an assembly of a unit, its terminals and its ducts): `handle` is that reference's,
    /// and this is its own in the block that holds it.
    nested: Option<Handle>,
}

/// Where a run was made: its axis, its width in mm, and the layer (lower case) whose lines it replaces.
struct Footprint {
    layer: String,
    axis: Seg,
    d: f64,
}

/// What was made, to hide what it replaces.
struct Replaced<'a> {
    done: &'a [Footprint],
    /// The layers, in lower case, whose lines the runs replace, and those not all of whose runs were made: their lines go with their own runs only.
    from: HashSet<String>,
    partial: &'a HashSet<String>,
    /// The blocks made inside a reference: that reference, and the block in the one that holds it.
    nested: HashSet<(Handle, Handle)>,
    mm: f64,
}

impl Replaced<'_> {
    /// Whether the line from `a` to `b`, on `layer`, is part of a run made.
    fn covers(&self, layer: &str, a: Vec2, b: Vec2) -> bool {
        let layer = layer.to_lowercase();
        let own = self.partial.contains(&layer);
        let runs = self.done.iter().filter(|f| !own || f.layer == layer).map(|f| (f.axis, f.d));
        in_footprint(runs, self.mm, a, b)
    }

    /// Whether all that shows in `block`, drawn in the reference `top` where `m` puts it, was made: the reference can then go whole.
    fn whole(&self, d: &cadcraft_doc::Drawing, top: Handle, (block, layer): (&str, &str), m: Mat3, depth: u8) -> bool {
        let Some(def) = d.block(block) else { return false };
        def.entities.iter().filter(|e| e.common.visible).all(|e| {
            let on = if e.common.layer == "0" { layer } else { e.common.layer.as_str() };
            let wanted = self.from.contains(&on.to_lowercase());
            match &e.kind {
                EntityKind::Insert(i) => {
                    self.nested.contains(&(top, e.handle)) || (depth < 5 && self.whole(d, top, (&i.block, on), placing(d, i, m), depth + 1))
                }
                EntityKind::Line(_) | EntityKind::LwPolyline(_) => wanted && along(&e.kind, m, &|a, b| self.covers(on, a, b)),
                // The size or the flow of the duct goes with it.
                EntityKind::Text(t) => wanted || says_duct(&t.value),
                EntityKind::MText(t) => wanted || says_duct(&t.contents),
                _ => wanted,
            }
        })
    }
}

/// Whether a text is the size, the flow or the altitude of a duct.
fn says_duct(t: &str) -> bool {
    flow_in(t).is_some() || diameter_in(t).is_some() || sides_in(t).is_some() || altitude_in(t).is_some()
}

impl Plan {
    /// Adds to each layer asked for its lines inside the references whose name says nothing.
    fn open_layers(&mut self, layers: &[Layer]) {
        for l in layers {
            let name = l.name.to_lowercase();
            for (top, seg) in self.inner.remove(&name).unwrap_or_default() {
                self.layers.entry(name.clone()).or_default().lines.push(seg);
                match self.opened.iter_mut().find(|o| o.0 == top) {
                    Some(o) => o.1.push(seg),
                    None => self.opened.push((top, vec![seg])),
                }
            }
        }
    }
}

struct Plan {
    layers: HashMap<String, Drawn>,
    blocks: Vec<Block>,
    /// What a block is when its name does not say it: an assembly holding supply and return terminals is a ducted unit, a terminal inside one carries
    /// the air of its layer.
    guesses: HashMap<String, &'static str>,
    /// The references whose drawing gave duct lines to their layers (a straight or flexible duct drawn as a block), with those lines.
    opened: Vec<(Handle, Vec<Seg>)>,
    /// The lines on the other layers inside those references, by layer in lower case: they are read when that layer is asked for.
    inner: HashMap<String, Vec<(Handle, Seg)>>,
    /// Each text with the line it spans (along its direction, its likely length).
    labels: Vec<(Seg, String)>,
}

/// A run to create: what it is, its size as the totals show it, and the PIPEADD or DUCTADD call.
struct Make {
    kind: String,
    /// What the run was before the user changed it (`kind` is what it becomes).
    found: String,
    layer: String,
    /// For a pipe: the sizes its labels give (a refrigerant link: liquid, then gas; else the DN).
    tubes: Vec<String>,
    /// The width of the section as drawn, mm.
    d: f64,
    size: String,
    axis: Seg,
    length: f64,
    call: Value,
    /// Left out of the conversion: listed, and not made.
    skip: bool,
}

/// The labels that disagree with the diameter of the round run nearest to them (within 1.5 m).
fn disagreements(runs: &[Run], labels: &[(Seg, String)], mm: f64) -> Vec<Value> {
    labels
        .iter()
        .filter_map(|(p, text)| {
            let d = diameter_in(text).filter(|_| sides_in(text).is_none())?;
            let run = runs.iter().min_by(|x, y| label_distance(x.axis, *p).total_cmp(&label_distance(y.axis, *p)))?;
            let at = (p.a + p.b) * 0.5;
            (label_distance(run.axis, *p) <= 1500.0 / mm && run.d != d)
                .then(|| json!({ "what": "diameter", "at": [at.x, at.y], "text": format!("Ø{d}"), "measured": format!("Ø{}", run.d) }))
        })
        .collect()
}

/// Round or rectangular, for a layer that holds both: what a label beside the run says, else what its width is.
fn duct_shape(run: &Run, labels: &[(Seg, String)], mm: f64) -> &'static str {
    let close = |a: f64, b: f64| (a - b).abs() <= b * 0.03 + 2.0;
    if near(labels, run.axis, mm, |t| sides_in(t).filter(|(a, b)| close(*a, run.d) || close(*b, run.d))).is_some() {
        return "rect";
    }
    if near(labels, run.axis, mm, |t| diameter_in(t).filter(|d| close(*d, run.d) && sides_in(t).is_none())).is_some() {
        return "round";
    }
    if DIAMETERS.iter().any(|d| close(run.d, *d)) { "round" } else { "rect" }
}

/// The run of `layer` with the size its width and labels give.
fn make(layer: &Layer, run: Run, labels: &[(Seg, String)], mm: f64, warnings: &mut Vec<Value>) -> Make {
    let points = json!([[run.axis.a.x, run.axis.a.y], [run.axis.b.x, run.axis.b.y]]);
    let length = run.axis.a.dist(run.axis.b) * mm / 1000.0;
    let at = [run.axis.a.x, run.axis.a.y];
    let warn = |w: &mut Vec<Value>, what: &str, text: String, measured: String| {
        w.push(json!({ "what": what, "at": at, "text": text, "measured": measured, "layer": layer.name }));
    };
    let air = str_param(&layer.ask, "air").unwrap_or("auto");
    let kind = if layer.kind == "auto" { duct_shape(&run, labels, mm) } else { layer.kind.as_str() };
    let mut tubes: Vec<String> = Vec::new();
    let (size, mut call) = if PIPES.contains(&kind) {
        let call = json!({ "points": points, "service": layer.kind });
        // The size comes from a label right by the run (70 cm); the runs with none take it from the runs they join.
        tubes = if layer.kind.starts_with("refrigerant") {
            near_within(labels, run.axis, mm, 700.0, |t| Some(tubes_in(t)).filter(|v| !v.is_empty())).unwrap_or_default()
        } else {
            near_within(labels, run.axis, mm, 700.0, diameter_in).map(|d| vec![d.to_string()]).unwrap_or_default()
        };
        let size = String::new();
        (size, call)
    } else if kind == "rect" {
        let width = run.d;
        let labelled = near(labels, run.axis, mm, |t| {
            let (a, b) = sides_in(t)?;
            if (a - width).abs() <= width * 0.03 {
                Some(b)
            } else if (b - width).abs() <= width * 0.03 {
                Some(a)
            } else {
                None
            }
        });
        let height = labelled.unwrap_or_else(|| layer.ask["height"].as_f64().filter(|h| (50.0..=3000.0).contains(h)).unwrap_or(300.0));
        if labelled.is_none() {
            warn(warnings, "height", String::new(), format!("{width}x{height}"));
        }
        // `flexible` is said every time: the duct tool keeps the last one used.
        (format!("{width}x{height}"), json!({ "points": points, "width": width, "height": height, "air": air, "flexible": false }))
    } else {
        (format!("Ø{}", run.d), json!({ "points": points, "diameter": run.d, "air": air, "flexible": false }))
    };
    if let Some(a) = near(labels, run.axis, mm, altitude_in) {
        call["altitude"] = json!(a);
    }
    Make {
        kind: kind.to_string(),
        found: kind.to_string(),
        layer: layer.name.clone(),
        tubes,
        d: run.d,
        size,
        axis: run.axis,
        length,
        call,
        skip: false,
    }
}

/// A run with no label that joins a rectangular duct of its own width is the same duct (an elbow or a
/// piece cut by a branch), even when that width is also a standard diameter.
fn settle_shapes(makes: &mut [Make], layers: &[Layer], labels: &[(Seg, String)], mm: f64) {
    let close = |a: f64, b: f64| (a - b).abs() <= b * 0.03 + 2.0;
    let joins = |a: &Seg, b: &Seg| [a.a, a.b].iter().any(|p| [b.a, b.b].iter().any(|q| p.dist(*q) <= 300.0 / mm));
    loop {
        let found: Vec<(usize, String)> = (0..makes.len())
            .filter(|&i| makes[i].kind == "round" && layers.iter().any(|l| l.name == makes[i].layer && l.kind == "auto"))
            .filter(|&i| near(labels, makes[i].axis, mm, |t| diameter_in(t).filter(|d| close(*d, makes[i].d))).is_none())
            .filter_map(|i| {
                // The run it joins is a rectangular one with this width as its width or its height.
                let side = |n: &Make| close(n.d, makes[i].d) || n.size.split('x').filter_map(|v| v.parse::<f64>().ok()).any(|v| close(v, makes[i].d));
                let n = makes.iter().find(|n| n.kind == "rect" && side(n) && joins(&n.axis, &makes[i].axis))?;
                Some((i, n.size.clone()))
            })
            .collect();
        if found.is_empty() {
            return;
        }
        for (i, size) in found {
            let _ = apply_edit(&mut makes[i], &json!({ "as": "rect", "size": size }));
        }
    }
}

/// Gives the pipes with no size label the size of the pipes they join, then what the layer says, and writes every size into its call.
fn settle_pipes(makes: &mut [Make], layers: &[Layer], mm: f64) {
    let near_end = |a: &Seg, b: &Seg| [a.a, a.b].iter().any(|p| [b.a, b.b].iter().any(|q| p.dist(*q) <= 200.0 / mm));
    let mut known: Vec<usize> = (0..makes.len()).filter(|i| PIPES.contains(&makes[*i].kind.as_str()) && !makes[*i].tubes.is_empty()).collect();
    let mut pending: Vec<usize> = (0..makes.len()).filter(|i| PIPES.contains(&makes[*i].kind.as_str()) && makes[*i].tubes.is_empty()).collect();
    loop {
        let found: Vec<(usize, Vec<String>)> = pending
            .iter()
            .filter_map(|&i| {
                let from = known.iter().find(|&&j| makes[j].kind == makes[i].kind && near_end(&makes[i].axis, &makes[j].axis))?;
                Some((i, makes[*from].tubes.clone()))
            })
            .collect();
        if found.is_empty() {
            break;
        }
        for (i, t) in found {
            makes[i].tubes = t;
            pending.retain(|k| *k != i);
            known.push(i);
        }
    }
    for m in makes.iter_mut().filter(|m| PIPES.contains(&m.kind.as_str())) {
        if m.tubes.is_empty()
            && let Some(l) = layers.iter().find(|l| l.name == m.layer)
        {
            m.tubes.extend(str_param(&l.ask, "size").map(str::to_string));
            m.tubes.extend(str_param(&l.ask, "gas").map(str::to_string));
        }
        let refrigerant = m.kind.starts_with("refrigerant");
        if let Some(first) = m.tubes.first() {
            m.call["dn"] = if refrigerant { json!(first) } else { json!(leading_number(first)) };
        }
        if let Some(gas) = m.tubes.get(1).filter(|_| matches!(m.kind.as_str(), "refrigerantPair" | "refrigerantTriple")) {
            m.call["gas"] = json!(gas);
        }
        m.size = match (m.tubes.is_empty(), refrigerant) {
            (true, _) => "?".to_string(),
            (false, true) => m.tubes.join(" - "),
            (false, false) => format!("DN{}", m.tubes[0]),
        };
    }
}

/// Hides what was converted, so the drawing shows the new objects alone: the lines that lie inside the
/// footprint of a run that was drawn (the bends of elbows too), and the references of the blocks that were placed.
fn hide_sources(s: &mut Session, made: &Replaced, placed: &HashSet<Handle>, spots: &[(String, Vec2, f64)], off: &[String]) -> Result<()> {
    let d = s.doc()?;
    // A piece of a symbol: on its layer, its middle near the symbol, and small (the wire drawn from it to its unit stays).
    let in_symbol = |e: &cadcraft_doc::Entity| {
        let layer = e.common.layer.to_lowercase();
        spots.iter().any(|(l, c, r)| {
            *l == layer && {
                let at = match &e.kind {
                    EntityKind::Text(t) => Some(t.insert.xy()),
                    EntityKind::MText(t) => Some(t.insert.xy()),
                    _ => None,
                };
                let b = cadcraft_doc::entity_bounds(d, e, 0);
                let mid = at.unwrap_or_else(|| Vec2::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0));
                mid.dist(*c) <= *r && (at.is_some() || (b.max.x - b.min.x).hypot(b.max.y - b.min.y) <= 2.0 * r)
            }
        })
    };
    let hide: Vec<_> = s
        .doc()?
        .model
        .iter()
        .filter(|e| e.common.visible)
        .filter(|e| {
            placed.contains(&e.handle)
                || in_symbol(e)
                || (made.from.contains(&e.common.layer.to_lowercase()) && along(&e.kind, Mat3::IDENTITY, &|a, b| made.covers(&e.common.layer, a, b)))
        })
        .map(|e| e.handle)
        .collect();
    // A layer is turned off only when nothing visible is left on it: the pieces that were not converted (connections, symbols) must stay on screen.
    let gone: HashSet<Handle> = hide.iter().copied().collect();
    let off: Vec<&String> = off
        .iter()
        .filter(|n| {
            s.doc().is_ok_and(|d| d.model.iter().all(|e| !e.common.layer.eq_ignore_ascii_case(n) || !e.common.visible || gone.contains(&e.handle)))
        })
        .collect();
    let doc = s.doc_mut()?;
    for h in hide {
        let _ = doc.modify_entity(h, |e| e.common.visible = false);
    }
    for name in off {
        if let Some(l) = doc.layer_mut(name) {
            l.on = false;
        }
    }
    Ok(())
}

/// Whether an object placed by `m` is lines that all lie along the runs made (`inside`).
fn along(kind: &EntityKind, m: Mat3, inside: &dyn Fn(Vec2, Vec2) -> bool) -> bool {
    match kind {
        EntityKind::Line(l) => inside(m.apply(l.a.xy()), m.apply(l.b.xy())),
        EntityKind::LwPolyline(p) => {
            let close = p.vertices.first().filter(|_| p.closed);
            p.vertices.len() > 1 && p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)).all(|(u, v)| inside(m.apply(u.p), m.apply(v.p)))
        }
        // The bend of an elbow: its two ends lie on the edges of the runs it joins.
        EntityKind::Arc(a) => {
            let at = |t: f64| m.apply(Vec2::new(a.center.x + a.radius * t.cos(), a.center.y + a.radius * t.sin()));
            inside(at(a.start), at(a.end))
        }
        _ => false,
    }
}

/// Hides, inside the references that hold more than what was made (a whole plan can be one block), the lines of the runs and the blocks made. A block drawn at
/// several places is left as it is: its other references would lose them too.
fn hide_inside(s: &mut Session, made: &Replaced, tops: &[Handle]) -> Result<()> {
    let d = s.doc()?;
    let mut drawn: HashMap<String, usize> = HashMap::new();
    let all = d.model.iter().chain(d.layouts.iter().flat_map(|l| l.entities.iter())).chain(d.blocks.values().flat_map(|b| b.entities.iter()));
    for e in all {
        if let EntityKind::Insert(i) = &e.kind {
            *drawn.entry(i.block.to_lowercase()).or_default() += 1;
        }
    }
    let mut next: Vec<(&cadcraft_doc::Entity, Mat3, (Handle, &str), u8)> =
        tops.iter().filter_map(|h| d.entity(*h)).map(|e| (&**e, Mat3::IDENTITY, (e.handle, e.common.layer.as_str()), 0)).collect();
    let mut hide: Vec<(String, Handle)> = Vec::new();
    while let Some((e, outer, (top, layer), depth)) = next.pop() {
        let EntityKind::Insert(i) = &e.kind else { continue };
        let Some(b) = d.block(&i.block).filter(|b| b.xref_path.is_none() && drawn.get(&i.block.to_lowercase()) == Some(&1)) else { continue };
        let m = placing(d, i, outer);
        for e in b.entities.iter().filter(|e| e.common.visible) {
            // An object on layer 0 takes the layer of its reference.
            let on = if e.common.layer == "0" { layer } else { e.common.layer.as_str() };
            if matches!(e.kind, EntityKind::Insert(_)) && !made.nested.contains(&(top, e.handle)) {
                if depth < 5 {
                    next.push((e, m, (top, on), depth + 1));
                }
            } else if made.nested.contains(&(top, e.handle))
                || (made.from.contains(&on.to_lowercase()) && along(&e.kind, m, &|a, b| made.covers(on, a, b)))
            {
                hide.push((b.name.clone(), e.handle));
            }
        }
    }
    let doc = s.doc_mut()?;
    for (name, h) in hide {
        if let Some(b) = doc.blocks.get_mut(&name) {
            std::sync::Arc::make_mut(b).entities.modify(h, |e| e.common.visible = false);
        }
    }
    Ok(())
}

/// What the user changed on one run of the preview: it is named by its `key`.
fn apply_edit(m: &mut Make, e: &Value) -> Result<()> {
    const CMD: &str = "ductconvert";
    let kind = str_param(e, "as").unwrap_or(&m.kind).to_string();
    if !["round", "rect"].contains(&kind.as_str()) && !PIPES.contains(&kind.as_str()) {
        return Err(bad(CMD, format!("a run cannot become `{kind}`")));
    }
    let size = str_param(e, "size").map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let air = str_param(e, "air").or_else(|| m.call["air"].as_str()).unwrap_or("auto").to_string();
    let keep = |call: &Value, key: &str| call.get(key).cloned();
    let (points, altitude) = (m.call["points"].clone(), keep(&m.call, "altitude"));
    let pipe = PIPES.contains(&kind.as_str());
    if pipe {
        m.call = json!({ "points": points, "service": kind });
        // A refrigerant size is read as `3/8 - 5/8`, a water one as a DN; with none given, a pipe keeps its own.
        m.tubes = match (&size, kind.starts_with("refrigerant")) {
            (Some(t), true) => t.split(" - ").map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
            (Some(t), false) => vec![t.clone()],
            (None, _) if PIPES.contains(&m.kind.as_str()) => m.tubes.clone(),
            (None, _) => Vec::new(),
        };
    } else if kind == "rect" {
        // With no other height given, it keeps the one it has.
        let height = m.call["height"].as_f64().unwrap_or(300.0);
        let (w, h) = match size.as_deref().and_then(sides_in) {
            Some(x) => x,
            None => (size.as_deref().and_then(leading_number).unwrap_or(m.d), height),
        };
        m.call = json!({ "points": points, "width": w, "height": h, "air": air });
        (m.d, m.size) = (w, format!("{w}x{h}"));
    } else {
        let d = size.as_deref().and_then(leading_number).unwrap_or(m.d);
        let flexible = keep(&m.call, "flexible");
        m.call = json!({ "points": points, "diameter": d, "air": air });
        if let Some(f) = flexible {
            m.call["flexible"] = f;
        }
        (m.d, m.size) = (d, format!("Ø{d}"));
    }
    if let Some(a) = altitude {
        m.call["altitude"] = a;
    }
    m.kind = kind;
    Ok(())
}

/// The layers asked for.
fn asked_layers(p: &Value) -> Result<Vec<Layer>> {
    const CMD: &str = "ductconvert";
    let one = str_param(p, "layer").map(|n| vec![json!({ "name": n, "air": p.get("air") })]);
    let list = p.get("layers").and_then(Value::as_array).cloned().or(one).unwrap_or_default();
    let mut out = Vec::new();
    // A layer named twice would be drawn twice.
    let mut seen = HashSet::new();
    for item in list {
        let name = item.as_str().or_else(|| str_param(&item, "name")).ok_or_else(|| bad(CMD, "each of `layers` is a name or {name, as?, air?}"))?;
        let kind = str_param(&item, "as").unwrap_or("auto");
        if !["auto", "round", "rect"].contains(&kind) && !PIPES.contains(&kind) && !device_kind(kind) && !cable_kind(kind) {
            return Err(bad(
                CMD,
                format!(
                    "`as` is auto, round, rect, one of {} a device (control:…, elec:…) or a cable (cable:power, cable:lighting, cable:data, cable:safety, cable:bus, cable:remote)",
                    PIPES.join(", ")
                ),
            ));
        }
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            out.push(Layer { name: name.to_string(), kind: kind.to_string(), ask: item.clone() });
        }
    }
    Ok(out)
}

/// The references picked on the plan for a block (`only`: handles, none of them for an empty list), by block name.
fn picked_blocks(p: &Value) -> Result<HashMap<String, HashSet<Handle>>> {
    let mut out = HashMap::new();
    for item in p.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        let Some(name) = str_param(item, "name") else { continue };
        let Some(list) = item.get("only").filter(|v| !v.is_null()) else { continue };
        let only: Option<HashSet<Handle>> = list.as_array().and_then(|a| a.iter().map(|v| v.as_str().and_then(Handle::parse_hex)).collect());
        out.insert(name.to_string(), only.ok_or_else(|| bad("ductconvert", "`only` of a block is a list of handles"))?);
    }
    Ok(out)
}

/// The flexible ducts of a layer, round whatever the layer, each with the air of the terminal at one of its ends when nothing else says it.
fn flex_makes(
    layer: &Layer,
    lines: &[Seg],
    runs: &[Run],
    labels: &[(Seg, String)],
    wanted: &[(&Block, &(String, bool, String))],
    mm: f64,
    warnings: &mut Vec<Value>,
) -> Vec<Make> {
    if PIPES.contains(&layer.kind.as_str()) {
        return Vec::new();
    }
    let found = bellows(lines, runs, mm);
    let round = Layer { name: layer.name.clone(), kind: "round".to_string(), ask: layer.ask.clone() };
    found
        .iter()
        .map(|r| {
            let mut m = make(&round, *r, labels, mm, warnings);
            m.call["flexible"] = json!(true);
            if m.call["air"].as_str().is_none_or(|a| a == "auto")
                && let Some(air) = end_terminal_air(wanted, r.axis, mm)
            {
                m.call["air"] = json!(air);
            }
            m
        })
        .collect()
}

/// The air of the terminal at one end of a flexible duct (its centre within 600 mm of the end).
fn end_terminal_air(wanted: &[(&Block, &(String, bool, String))], axis: Seg, mm: f64) -> Option<&'static str> {
    wanted
        .iter()
        .filter_map(|(b, (kind, _, _))| Some((TERMINALS.iter().find(|t| t.0 == kind)?.1, b.centre.dist(axis.a).min(b.centre.dist(axis.b)))))
        .filter(|(_, d)| *d * mm <= 600.0)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|x| x.0)
}

/// Turns on the layers the new objects are on, and those inside their blocks: a drawing may keep them off, and what was made would not show.
fn show_made(s: &mut Session, handles: &[Value]) -> Result<()> {
    let made: HashSet<&str> = handles.iter().filter_map(Value::as_str).collect();
    let d = s.doc()?;
    let (mut layers, mut blocks, mut seen) = (HashSet::new(), Vec::new(), HashSet::new());
    for e in d.model.iter().filter(|e| made.contains(e.handle.hex().as_str())) {
        layers.insert(e.common.layer.clone());
        if let EntityKind::Insert(i) = &e.kind {
            blocks.push(i.block.clone());
        }
    }
    while let Some(name) = blocks.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        for e in d.block(&name).map(|b| b.entities.iter().cloned().collect::<Vec<_>>()).unwrap_or_default() {
            layers.insert(e.common.layer.clone());
            if let EntityKind::Insert(i) = &e.kind {
                blocks.push(i.block.clone());
            }
        }
    }
    let doc = s.doc_mut()?;
    for n in layers.iter().filter(|n| n.as_str() != "0") {
        if let Some(l) = doc.layer_mut(n) {
            l.on = true;
            l.frozen = false;
        }
    }
    Ok(())
}

/// The powers the user gave to the units, by block name: cooling and heating, kW (what is not given is read from the drawing as before).
fn asked_powers(p: &Value) -> HashMap<String, (Option<f64>, Option<f64>)> {
    let kw = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite() && *x > 0.0 && *x <= 5000.0);
    p.get("blocks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| Some((str_param(b, "name")?.to_string(), (kw(b, "capacityKw"), kw(b, "heatingKw")))))
        .filter(|(_, (c, h))| c.is_some() || h.is_some())
        .collect()
}

/// The library models the user chose for the units, by block name.
fn asked_models(p: &Value) -> HashMap<String, String> {
    p.get("blocks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| Some((str_param(b, "name")?.to_string(), str_param(b, "model")?.trim().to_string())))
        .filter(|(_, m)| !m.is_empty())
        .collect()
}

/// The blocks asked for, by name: what each becomes and whether it is kept as a model.
fn asked_blocks(p: &Value) -> Result<HashMap<String, (String, bool, String)>> {
    const CMD: &str = "ductconvert";
    let mut out = HashMap::new();
    for item in p.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        let name = str_param(item, "name").ok_or_else(|| bad(CMD, "each of `blocks` is {name, as, save?}"))?;
        let kind = str_param(item, "as").unwrap_or("ignore");
        if kind == "ignore" {
            continue;
        }
        if kind != FITTING
            && kind != TRANSFER
            && !TERMINALS.iter().any(|t| t.0 == kind)
            && !EQUIPMENT.contains(&kind)
            && !AHUS.contains(&kind)
            && !ACCESSORIES.contains(&kind)
            && !device_kind(kind)
        {
            return Err(bad(CMD, format!("a block cannot become `{kind}`")));
        }
        out.insert(name.to_string(), (kind.to_string(), bool_or(item, "save", false), str_param(item, "air").unwrap_or("auto").to_string()));
    }
    Ok(out)
}

/// The middles of those of `lines` that are part of nothing that is made: neither along a run (an elbow's bend, the end of a duct), nor a fold of a flexible duct,
/// nor in the drawing of a block that becomes an object.
fn not_covered(lines: &[Seg], runs: &[Run], flexible: &[Make], wanted: &[(&Block, &(String, bool, String))], mm: f64) -> Vec<Vec2> {
    let made: Vec<(Seg, f64)> = runs.iter().map(|r| (r.axis, r.d)).chain(flexible.iter().map(|m| (m.axis, m.d))).collect();
    let in_block = |l: &Seg| {
        wanted.iter().any(|(b, _)| {
            let reach = b.size.0.max(b.size.1) / 2.0 + 20.0 / mm;
            l.a.dist(b.centre) <= reach && l.b.dist(b.centre) <= reach
        })
    };
    lines.iter().filter(|l| !in_footprint(made.iter().copied(), mm, l.a, l.b) && !in_block(l)).map(|l| (l.a + l.b) * 0.5).collect()
}

/// What each layer would give as ducts of any section, flexible ones drawn as bellows included (a layer may hold nothing else).
fn layer_counts(plan: &Plan, mm: f64) -> BTreeMap<String, usize> {
    plan.layers
        .iter()
        .filter(|(_, d)| !too_many(&d.lines, mm))
        .map(|(name, d)| {
            let runs = detect(&d.lines, mm, "auto").0;
            (name.clone(), runs.len() + bellows(&d.lines, &runs, mm).len())
        })
        .collect()
}

/// How many texts of the plan are the size or the air flow of a duct: `Ø160` or `630 m³/h` beside a run, or `400x200` beside one as wide as a side
/// (a window has its size written beside it too, but is no wider than its wall).
fn labelled(plan: &Plan, mm: f64) -> usize {
    let texts: Vec<&(Seg, String)> =
        plan.labels.iter().filter(|(_, t)| flow_in(t).is_some() || diameter_in(t).is_some_and(|d| d >= 80.0) || sides_in(t).is_some()).collect();
    if texts.is_empty() {
        return 0;
    }
    let runs: Vec<Run> = plan.layers.values().filter(|d| !too_many(&d.lines, mm)).flat_map(|d| detect(&d.lines, mm, "auto").0).collect();
    let on = |(at, t): &(Seg, String), r: &Run| {
        let fits = |side: f64| (side - r.d).abs() <= 0.1 * r.d;
        (flow_in(t).is_some() || diameter_in(t).is_some_and(|d| d >= 80.0) || sides_in(t).is_some_and(|(w, h)| fits(w) || fits(h)))
            && label_distance(r.axis, *at) * mm <= 500.0
    };
    texts.iter().filter(|t| runs.iter().any(|r| on(t, r))).count()
}

/// The unit `known` (asked, or shown by the doors and walls of the plan), or else the drawing's own unless another finds more round ducts on its
/// layers (exports often declare a wrong one).
fn drawn_unit(d: &cadcraft_doc::Drawing, plan: &Plan, known: Option<(&'static str, f64, i64)>) -> (&'static str, f64, i64) {
    if let Some(unit) = known {
        return unit;
    }
    let declared = super::planunit::declared(d);
    let round = |mm: f64| plan.layers.values().filter(|d| !too_many(&d.lines, mm)).map(|d| detect(&d.lines, mm, "round").0.len()).sum::<usize>();
    let mut best = (round(declared.1), declared);
    for unit in super::planunit::ALL.into_iter().take(3).filter(|u| *u != declared) {
        let n = round(unit.1);
        if n > best.0 {
            best = (n, unit);
        }
    }
    best.1
}

/// The layers to convert, and what is said of those with too much on them, which are left.
fn without_big(layers: Vec<Layer>, plan: &Plan, mm: f64) -> (Vec<Layer>, Vec<String>) {
    let (big, layers): (Vec<Layer>, Vec<Layer>) =
        layers.into_iter().partition(|l| plan.layers.get(&l.name.to_lowercase()).is_some_and(|d| too_many(&d.lines, mm)));
    (layers, big.iter().map(|l| format!("layer `{}` has more than {MAX_LINES} lines", l.name)).collect())
}

/// DUCTCONVERT makes its objects ByLayer whatever the drawing's current colour, so each network shows in its layer's colour; the
/// current colour is put back after.
fn run(s: &mut Session, p: &Value) -> Result<Value> {
    if bool_or(p, "preview", false) {
        return convert(s, p);
    }
    let h = &mut s.doc_mut()?.header;
    let kept = (h.vars.remove("CECOLOR"), h.vars.remove("CECOLOR_RGB"));
    let done = convert(s, p);
    if let Ok(d) = s.doc_mut() {
        for (name, v) in [("CECOLOR", kept.0), ("CECOLOR_RGB", kept.1)] {
            if let Some(v) = v {
                d.header.set(name, v);
            }
        }
    }
    done
}

/// The air most of the runs of each layer seem to carry, by its name in lower case; a layer (`read`) with no run read yet still says something by
/// its name.
fn layer_airs<'a>(makes: &[Make], guesses: &[&'static str], read: impl Iterator<Item = &'a String>) -> BTreeMap<String, &'static str> {
    let mut votes: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
    for (m, g) in makes.iter().zip(guesses).filter(|(_, g)| **g != "auto") {
        *votes.entry((m.layer.to_lowercase(), *g)).or_default() += 1;
    }
    let mut best: BTreeMap<String, (&'static str, usize)> = BTreeMap::new();
    for ((l, a), n) in votes {
        if best.get(&l).is_none_or(|b| b.1 < n) {
            best.insert(l, (a, n));
        }
    }
    let by_name = read.map(|n| (n.to_lowercase(), guess_air(n))).filter(|(_, a)| *a != "auto");
    by_name.chain(best.into_iter().map(|(l, (a, _))| (l, a))).collect()
}

/// The air announced is the air made: a duct whose air was left to be found takes what the plan says of it, else what it says of its layer.
fn settle_airs(makes: &mut [Make], guesses: &[&'static str], layer_air: &BTreeMap<String, &'static str>) {
    for (m, guess) in makes.iter_mut().zip(guesses).filter(|(m, _)| m.call["air"] == "auto") {
        let of_layer = layer_air.get(&m.layer.to_lowercase()).copied().unwrap_or("auto");
        m.call["air"] = json!(if *guess == "auto" { of_layer } else { guess });
    }
}

/// Of the runs to make, by (what, size): how many and their length in metres.
fn totals(makes: &[Make]) -> BTreeMap<(&str, &str), (usize, f64)> {
    let mut out: BTreeMap<(&str, &str), (usize, f64)> = BTreeMap::new();
    for m in makes.iter().filter(|m| !m.skip) {
        let t = out.entry((&m.kind, &m.size)).or_default();
        *t = (t.0 + 1, t.1 + m.length);
    }
    out
}

/// Applies what the user changed run by run (`edits`) and leaves out the runs not asked for (`only`). Returns the layers, in lower case, not
/// all of whose runs are made, and the changes refused.
fn edit_runs(makes: &mut [Make], p: &Value, mm: f64) -> (HashSet<String>, Vec<String>) {
    let edits: HashMap<&str, &Value> =
        p.get("edits").and_then(Value::as_array).into_iter().flatten().filter_map(|e| Some((str_param(e, "key")?, e))).collect();
    let only: Option<HashSet<&str>> = p.get("only").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect());
    let (mut partial, mut problems) = (HashSet::new(), Vec::new());
    for m in makes {
        let key = key_of(&m.layer, m.axis, mm);
        let edit = edits.get(key.as_str());
        m.skip = edit.is_some_and(|e| bool_or(e, "skip", false)) || only.as_ref().is_some_and(|k| !k.contains(key.as_str()));
        if m.skip {
            partial.insert(m.layer.to_lowercase());
        } else if let Some(Err(x)) = edit.map(|e| apply_edit(m, e)) {
            problems.push(format!("{}: {x}", m.size));
        }
    }
    (partial, problems)
}

/// The layers whose lines the objects made replace, in lower case, and those of which nothing is left to make. Of the runs asked for one by one
/// (`one_by_one`), only their own lines go.
fn layers_made(layers: &[Layer], makes: &[Make], partial: &HashSet<String>, one_by_one: bool) -> (HashSet<String>, Vec<String>) {
    if one_by_one {
        return (makes.iter().filter(|m| !m.skip).map(|m| m.layer.to_lowercase()).collect(), Vec::new());
    }
    let whole = |l: &&Layer| {
        !partial.contains(&l.name.to_lowercase())
            && (device_kind(&l.kind) || cable_kind(&l.kind) || makes.iter().any(|m| m.layer.eq_ignore_ascii_case(&l.name)))
    };
    (layers.iter().map(|l| l.name.to_lowercase()).collect(), layers.iter().filter(whole).map(|l| l.name.clone()).collect())
}

fn convert(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ductconvert";
    let layers = asked_layers(p)?;
    let blocks = asked_blocks(p)?;
    let asked = super::planunit::asked(CMD, p)?;
    let preview = bool_or(p, "preview", false);
    if !preview && layers.is_empty() && blocks.is_empty() {
        return Err(bad(CMD, "`layers` or `blocks` is required"));
    }
    let known = asked.or_else(|| super::planunit::real(s.doc().ok()?));
    let mut plan = read(s, known.map_or(HvacUnits::of(s.doc()?).mm_per_unit, |u| u.1))?;
    plan.open_layers(&layers);
    let plan = plan;
    let drawn = |name: &str| plan.layers.get(&name.to_lowercase());
    let declared = HvacUnits::of(s.doc()?).mm_per_unit;
    let (unit, mm, insunits) = drawn_unit(s.doc()?, &plan, known);
    let (layers, too_big) = without_big(layers, &plan, mm);
    if let Some(m) = too_big.first().filter(|_| layers.is_empty() && blocks.is_empty()) {
        return Err(bad(CMD, m));
    }
    // What each layer would give as ducts of any section, in the unit chosen.
    let found = layer_counts(&plan, mm);

    // `only` on a block: just the references picked on the plan, not all that carry its name.
    let only = picked_blocks(p)?;
    let (symbols, symbol_kinds) = layer_symbols(&layers, &plan);
    // What each reference becomes, settled once for all that reads it.
    let becomes: Vec<(&Block, (String, bool, String))> = plan
        .blocks
        .iter()
        .filter(|b| only.get(&b.name).is_none_or(|h| h.contains(&b.handle)))
        .filter_map(|b| {
            let (kind, save, air) = blocks.get(&b.name)?;
            Some((b, (kind_here(&plan, b, kind).to_string(), *save, air.clone())))
        })
        .collect();
    let wanted: Vec<(&Block, &(String, bool, String))> =
        becomes.iter().map(|(b, k)| (*b, k)).chain(symbols.iter().filter_map(|b| Some((b, symbol_kinds.get(&b.name)?)))).collect();
    if wanted.len() > MAX_BLOCKS {
        return Err(bad(CMD, format!("at most {MAX_BLOCKS} blocks at a time")));
    }
    let (mut warnings, mut makes, mut round) = (Vec::new(), Vec::new(), Vec::new());
    let (mut alone, mut skipped) = (Vec::new(), 0);
    let mut flexes: Vec<Make> = Vec::new();
    let cables = cable_layers(&layers, &plan);
    for layer in &layers {
        let Some(d) = drawn(&layer.name) else { continue };
        // A layer of symbols drawn by hand: its circles become devices, its lines are their drawing.
        if device_kind(&layer.kind) || cable_kind(&layer.kind) {
            continue;
        }
        let (runs, left) = detect(&d.lines, mm, &layer.kind);
        let flexible = flex_makes(layer, &d.lines, &runs, &plan.labels, &wanted, mm, &mut warnings);
        alone.extend(not_covered(&left, &runs, &flexible, &wanted, mm));
        flexes.extend(flexible);
        skipped += d.skipped;
        for r in runs {
            let m = make(layer, r, &plan.labels, mm, &mut warnings);
            if m.kind == "round" {
                round.push(r);
            }
            makes.push(m);
        }
    }
    // A reducer drawn as a block with no duct through it (nothing of its own to give its air to): its two ends are measured on the drawing and it
    // becomes the two runs a reducer joins, CADCraft drawing the cone between them.
    let reduced = block_reducers(&wanted, &mut makes, &plan.labels, mm, &mut warnings);
    warnings.extend(disagreements(&round, &plan.labels, mm));
    settle_shapes(&mut makes, &layers, &plan.labels, mm);
    // The flexible ducts stay round whatever their neighbours.
    makes.append(&mut flexes);
    for m in &mut makes {
        m.found = m.kind.clone();
    }
    // What the user changed run by run, before the sizes are settled and counted.
    let one_by_one = p.get("only").is_some_and(Value::is_array);
    let (mut partial, problems_edit) = edit_runs(&mut makes, p, mm);
    settle_pipes(&mut makes, &layers, mm);
    let guesses = air_guesses(&makes, &plan.blocks, &plan.labels, mm);
    let layer_air = layer_airs(&makes, &guesses, found.keys());
    settle_airs(&mut makes, &guesses, &layer_air);
    let totals = totals(&makes);
    let (mut handles, mut problems): (Vec<Value>, Vec<String>) = (Vec::new(), too_big.into_iter().chain(problems_edit).collect());
    let outlets = outlets_of(&wanted);
    let (powers, models) = (asked_powers(p), asked_models(p));
    let mut placed: HashSet<Handle> = HashSet::new();
    let mut ctx = Placing {
        mm,
        outlets: &outlets,
        labels: &plan.labels,
        powers: &powers,
        models: &models,
        saved: HashSet::new(),
        terminals: Vec::new(),
        axes: Vec::new(),
        notes: Vec::new(),
    };
    // What was really drawn: the footprints of the runs, and the blocks made inside a reference.
    let mut done: Vec<Footprint> = Vec::new();
    let mut nested: HashSet<(Handle, Handle)> = HashSet::new();
    if !preview && !(makes.is_empty() && wanted.is_empty() && cables.is_empty()) {
        // The rest of the HVAC tools reads the unit of the drawing: it must be the real one.
        if mm != declared {
            s.doc_mut()?.header.set_i64("INSUNITS", insunits);
        }
        if !one_by_one {
            let (made_cables, cable_problems, cable_runs) = make_cables(s, &cables, mm);
            done.extend(cable_runs);
            handles.extend(made_cables);
            problems.extend(cable_problems);
        }
        let mut refuse = |what: &str, e: crate::EngineError| {
            if problems.len() < MAX_PROBLEMS {
                problems.push(format!("{what}: {e}"));
            }
        };
        let mut ducts: Vec<(Seg, Vec<Value>)> = Vec::new();
        let mut runs = super::duct::Runs::of(s.doc()?);
        for m in makes.iter().filter(|m| !m.skip) {
            let made = if PIPES.contains(&m.kind.as_str()) {
                super::pipe::pipeadd_unnamed(s, &m.call)
            } else {
                super::duct::ductadd_among(s, &m.call, &mut runs)
            };
            match made {
                Ok(v) => {
                    let new = v["handles"].as_array().cloned().unwrap_or_default();
                    done.push(Footprint { layer: m.layer.to_lowercase(), axis: m.axis, d: if PIPES.contains(&m.kind.as_str()) { 0.0 } else { m.d } });
                    if !PIPES.contains(&m.kind.as_str()) {
                        ducts.push((m.axis, new.clone()));
                        ctx.axes.push(m.axis);
                    }
                    handles.extend(new);
                }
                Err(e) => {
                    partial.insert(m.layer.to_lowercase());
                    refuse(&m.size, e);
                }
            }
        }
        // A pipe drawn on a named network takes its name.
        super::network::propagate(s);
        let plenums = plenum_zones(&wanted, mm);
        // Units and terminals first: an accessory needs the duct it sits on.
        for (k, (b, (kind, save, air))) in wanted.iter().enumerate() {
            // (What is made inside a reference is set aside there: the reference may hold much more.)
            let set_aside = |placed: &mut HashSet<Handle>, nested: &mut HashSet<(Handle, Handle)>| match b.nested {
                Some(own) => nested.insert((b.handle, own)),
                None => placed.insert(b.handle),
            };
            if let Some(axes) = reduced.get(&k) {
                // (A reducer is two runs: its drawing goes once both are made.)
                if axes.iter().all(|a| done.iter().any(|f| f.axis.a.near(a.a, 1e-9) && f.axis.b.near(a.b, 1e-9))) {
                    set_aside(&mut placed, &mut nested);
                }
                continue;
            }
            if one_by_one {
                continue;
            }
            if kind == FITTING {
                // The ducts just made that pass through the block.
                let reach = b.size.0.max(b.size.1) / 2.0 + 100.0 / mm;
                let near: Vec<Value> = ducts.iter().filter(|d| distance(d.0, b.centre) <= reach).flat_map(|d| d.1.clone()).collect();
                // Hidden only where CADCraft draws its own elbow or tee: two runs end at it. A transition or a branch fitting it does not draw stays on screen.
                let ends = ducts
                    .iter()
                    .filter(|d| distance(Seg { a: d.0.a, b: d.0.a }, b.centre).min(distance(Seg { a: d.0.b, b: d.0.b }, b.centre)) <= reach)
                    .count();
                let replaced = ends >= 2 || on_a_plenum(&plenums, b);
                if air != "auto" {
                    if near.is_empty() {
                        refuse(
                            &b.name,
                            bad(
                                CMD,
                                "it gives its air to the ducts it sits on, and none of the ticked layers has a duct through it (tick the layer of those ducts, or leave it ignored)",
                            ),
                        );
                    } else if let Err(e) = super::duct::run_ductedit(s, &json!({ "handles": near, "air": air })) {
                        refuse(&b.name, e);
                    } else if replaced {
                        set_aside(&mut placed, &mut nested);
                    }
                } else if replaced {
                    set_aside(&mut placed, &mut nested);
                }
                continue;
            }
            match place(s, b, kind, *save, &mut ctx) {
                Ok(v) => {
                    set_aside(&mut placed, &mut nested);
                    handles.extend(v.as_array().into_iter().flatten().cloned());
                }
                Err(e) => refuse(&b.name, e),
            }
        }
        if bool_or(p, "connectTerminals", false)
            && !ctx.terminals.is_empty()
            && let Err(e) = super::duct::run_ductconnect(s, &json!({ "terminals": ctx.terminals }))
        {
            refuse("connect", e);
        }
        problems.extend(ctx.notes.drain(..).take(MAX_PROBLEMS));
        show_made(s, &handles)?;
        if bool_or(p, "hide", false) {
            let (from, off) = layers_made(&layers, &makes, &partial, one_by_one);
            // The drawing of each symbol made a device (its letters, its number in a box beside it): within five radii of its circle.
            let spots: Vec<(String, Vec2, f64)> =
                symbols.iter().filter(|b| placed.contains(&b.handle)).map(|b| (b.layer.to_lowercase(), b.centre, 2.5 * b.size.0)).collect();
            let made = Replaced { done: &done, from, partial: &partial, nested, mm };
            // A reference that was opened goes whole once all it shows is made; else what was made goes, inside it.
            let mut tops: Vec<Handle> =
                plan.opened.iter().map(|(h, _)| *h).chain(made.nested.iter().map(|n| n.0)).filter(|h| !placed.contains(h)).collect();
            tops.sort();
            tops.dedup();
            let d = s.doc()?;
            let (whole, some): (Vec<Handle>, Vec<Handle>) = tops.into_iter().partition(|h| {
                d.entity(*h).is_some_and(|e| match &e.kind {
                    EntityKind::Insert(i) => made.whole(d, *h, (&i.block, &e.common.layer), placing(d, i, Mat3::IDENTITY), 0),
                    _ => false,
                })
            });
            placed.extend(whole);
            hide_inside(s, &made, &some)?;
            hide_sources(s, &made, &placed, &spots, &off)?;
        }
    }

    let mut names: BTreeMap<&str, usize> = BTreeMap::new();
    for b in &plan.blocks {
        *names.entry(&b.name).or_default() += 1;
    }
    // Layers are matched whatever their case: report them as the drawing writes them.
    let found: serde_json::Map<String, Value> =
        s.doc()?.layers.iter().filter_map(|l| Some((l.name.clone(), json!(found.get(&l.name.to_lowercase())?)))).collect();
    let blocks_left = blocks_left(&plan, &placed, &wanted);
    Ok(json!({
        "unit": unit,
        "runs": totals.iter().map(|((kind, size), (n, m))| json!({ "as": kind, "size": size, "count": n, "length": m })).collect::<Vec<_>>(),
        "found": found,
        "labelled": if preview { labelled(&plan, mm) } else { 0 },
        "layerAir": s.doc()?.layers.iter().filter_map(|l| Some((l.name.clone(), json!(layer_air.get(&l.name.to_lowercase())?)))).collect::<serde_json::Map<_, _>>(),
        "layerSymbols": plan.layers.iter().filter(|(_, d)| !d.circles.is_empty()).map(|(n, d)| (n.clone(), json!(d.circles.len()))).collect::<serde_json::Map<_, _>>(),
        "layerKind": s.doc()?.layers.iter().map(|l| (l.name.clone(), json!(guess_layer(&l.name)))).filter(|(_, k)| k != "auto").collect::<serde_json::Map<_, _>>(),
        "blocks": names.iter().map(|(name, n)| json!({ "name": name, "count": n, "guess": plan.guesses.get(*name).copied().unwrap_or_else(|| guess(name)), "air": guess_air(name),
            "fromLayer": guess(name) == "ignore" && plan.guesses.get(*name).is_some_and(|g| g.ends_with("Terminal")),
            "nested": plan.blocks.iter().filter(|b| b.name == **name).all(|b| b.nested.is_some()) })).collect::<Vec<_>>(),
        "objects": if one_by_one { 0 } else { wanted.len() + cable_lines(&cables) },
        "list": makes.iter().zip(&guesses).take(MAX_LIST).map(|(m, guess)| {
            let (a, b) = (m.axis.a, m.axis.b);
            json!({
                "key": key_of(&m.layer, m.axis, mm), "skip": m.skip, "width": m.d, "layer": m.layer, "as": m.kind, "found": m.found, "size": m.size, "a": [a.x, a.y], "b": [b.x, b.y], "length": m.length,
                "air": m.call["air"], "guess": guess,
            })
        }).collect::<Vec<_>>(),
        "unrecognized": alone.len(),
        "unrecognizedAt": super::planleft::places(alone.iter().copied(), 2000.0 / mm),
        "skipped": skipped,
        "warnings": warnings,
        "problems": problems,
        "handles": handles,
        // The references on duct layers nothing was made of (asked for or not): they stay as drawn.
        "blocksLeft": blocks_left.len(),
        "blocksLeftAt": super::planleft::places(blocks_left.iter().copied(), 1.0 / mm),
    }))
}

/// The name a block is listed under, for the window that selects its references.
pub fn block_name(name: &str) -> String {
    base_name(name)
}
