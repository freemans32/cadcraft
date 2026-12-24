//! DUCTCONVERT: turns a drawing made elsewhere into CADCraft HVAC objects, layer by layer for the
//! runs (round and rectangular ducts drawn as two lines, pipes and refrigerant links drawn as one)
//! and block by block for terminals, units and duct accessories. Elbows, tees and reducers are
//! drawn by CADCraft where the runs meet. The original objects stay.

use std::collections::{BTreeMap, HashMap, HashSet};

use cadcraft_doc::{EntityKind, HAlign, Handle, HvacUnits};
use cadcraft_geom::{Mat3, Vec2};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, str_param};
use crate::{Result, Session};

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
const EQUIPMENT: [&str; 8] = ["cassette", "ducted", "wallUnit", "ceilingUnit", "floorUnit", "splitOutdoor", "vrfOutdoor", "chiller"];
/// A block that is an elbow, a tee or another fitting is not made: CADCraft draws them. It tells the air of the ducts it sits on.
const FITTING: &str = "fitting";
/// The air handling units a block can become: a CTA, a ventilation box (caisson VMC).
const AHUS: [&str; 5] = ["doubleFlow", "supplyUnit", "extractUnit", "vmcBox", "stackedDoubleFlow"];
const ACCESSORIES: [&str; 4] = ["damper", "fireDamper", "silencer", "flexConnector"];
/// What a block may become through the controls and the electrical tools: `control:<kind of CONTROLADD>`, `elec:<kind of ELECDEVICEADD>`.
const CONTROLS: [&str; 9] =
    ["thermostat", "roomTemperature", "co2", "humidity", "occupancy", "vrfRemote", "valveActuator", "damperActuator", "controller"];
const ELEC: [&str; 8] =
    ["socket", "switch", "presenceDetector", "ceilingLight", "recessedLight600x600", "downlight", "emergencyLight", "distributionBoard"];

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
/// layer was given (`circuit`, `size`: « 3G1.5 », or a number in mm²). Returns the handles made and the runs refused.
fn make_cables(s: &mut Session, cables: &[(String, &Layer, Vec<Seg>)], mm: f64) -> (Vec<Value>, Vec<String>) {
    let (mut handles, mut problems, mut count) = (Vec::new(), Vec::new(), 0);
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
            match super::elec::run_cable_add(s, &call) {
                Ok(v) => handles.extend(v["handles"].as_array().cloned().unwrap_or_default()),
                Err(e) => problems.push(format!("{}: {e}", layer.name)),
            }
        }
    }
    (handles, problems)
}

/// Whether `kind` is a control device or an electrical device a block can become.
fn device_kind(kind: &str) -> bool {
    kind.strip_prefix("control:").is_some_and(|k| CONTROLS.contains(&k)) || kind.strip_prefix("elec:").is_some_and(|k| ELEC.contains(&k))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new("ductconvert", "Convert Existing Drawing", run).menu(&["Draw", "HVAC", "Convert Existing Drawing"]).params(
        "{layers?: [name | {name, as?: round|rect|<a pipe service>|<a device, as for blocks: each circle of the layer becomes one>, air?, height? (mm, a rectangular duct with no WxH label; default 300), \
         size? (a pipe with no label: DN, or a refrigerant tube \"3/8\"), gas?}] (or layer: one name), blocks?: [{name (without the export's numbers), \
         as: fitting (an elbow or tee: `air` is given to the converted ducts it sits on)|supplyTerminal|extractTerminal|freshTerminal|exhaustTerminal|cassette|ducted|wallUnit|ceilingUnit|floorUnit|splitOutdoor|vrfOutdoor|chiller|damper|fireDamper|silencer|flexConnector|control:<thermostat, roomTemperature, co2, humidity, occupancy, vrfRemote, valveActuator, \
         damperActuator, controller>|elec:<socket, switch, presenceDetector, ceilingLight, recessedLight600x600, downlight, emergencyLight, distributionBoard>, \
         save? (true: keep it as a model of the drawing), only? (handles: just those references), air? (for a fitting: auto|supply|extract|fresh|exhaust)}], connectTerminals? (flexible ducts to the new terminals), edits? ([{key (from `list`), skip?, as?: round|rect|<a pipe service>, size? (\"250\", \"600x300\", \"3/8 - 5/8\", a DN), air?}]: run by run changes), unit?: auto|mm|cm|m, hide? (hide the lines and blocks that were converted), preview?} → \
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

/// What names a run across previews: the middle of its axis in millimetres, with the unit read.
fn key_of(axis: Seg) -> String {
    let m = (axis.a + axis.b) * 0.5;
    format!("{:.1},{:.1}", m.x, m.y)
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
    /// Drawn inside a reference whose name says nothing (an assembly of a unit, its terminals and its ducts): `handle` is that reference's.
    nested: bool,
}

struct Plan {
    layers: HashMap<String, Drawn>,
    blocks: Vec<Block>,
    /// What a block is when its name does not say it: an assembly holding supply and return terminals is a ducted unit, a terminal inside one carries
    /// the air of its layer.
    guesses: HashMap<String, &'static str>,
    /// The references whose drawing gave duct lines to their layers (a straight or flexible duct drawn as a block), with those lines.
    opened: Vec<(Handle, Vec<Seg>)>,
    /// Each text with the line it spans (along its direction, its likely length).
    labels: Vec<(Seg, String)>,
}

/// Where a reference puts the drawing of its block, from the frame it is drawn in (`outer`: the drawing's, or the block holding it).
fn placing(d: &cadcraft_doc::Drawing, i: &cadcraft_doc::Insert, outer: Mat3) -> Mat3 {
    let base = d.block(&i.block).map_or(Vec2::ZERO, |b| b.base.xy());
    outer.then_before(i.transform(base))
}

/// The straight lines of a block's definition where `m` puts them.
fn block_lines(d: &cadcraft_doc::Drawing, block: &str, m: Mat3) -> Vec<Seg> {
    let Some(def) = d.block(block) else { return Vec::new() };
    def.entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some(Seg { a: m.apply(l.a.xy()), b: m.apply(l.b.xy()) }),
            _ => None,
        })
        .take(200)
        .collect()
}

/// Whether a layer's name says it holds ducts: an air (« Soufflage », « Reprise »…) or ducts, and nothing of pipes or wiring.
fn duct_layer(name: &str) -> bool {
    let n = name.to_lowercase();
    guess_layer(&n) == "auto" && (guess_air(&n) != "auto" || says(&n, &["gaine", "duct", "ventil", "aéraulique", "aeraulique"]))
}

/// Whether a layer's name says it holds axes: they run far out of what they are the middle of.
fn axis_layer(name: &str) -> bool {
    says(&name.to_lowercase(), &["axe", "axis"])
}

/// The straight sides of a polyline, where `m` puts them; a thick one (a constant width) on a duct layer gives its two edges instead, the
/// two lines a duct of that width is read from. Returns the number of arcs left out.
fn polyline_lines(p: &cadcraft_doc::LwPolyline, m: Mat3, thick: bool, out: &mut Vec<Seg>) -> usize {
    let close = p.vertices.first().filter(|_| p.closed);
    let half = if thick && !p.closed && p.const_width > 0.0 { p.const_width / 2.0 } else { 0.0 };
    let mut arcs = 0;
    for (u, v) in p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)) {
        if u.bulge != 0.0 {
            arcs += 1;
        } else if half > 0.0 {
            let n = (v.p - u.p).normalized();
            let side = Vec2::new(-n.y, n.x) * half;
            for k in [1.0, -1.0] {
                out.push(Seg { a: m.apply(u.p + side * k), b: m.apply(v.p + side * k) });
            }
        } else {
            out.push(Seg { a: m.apply(u.p), b: m.apply(v.p) });
        }
    }
    arcs
}

/// At most this many objects are read inside the references whose name says nothing, for the whole drawing.
const MAX_NESTED: usize = 200_000;

/// What is read inside the references whose name says nothing.
struct Nested<'a> {
    d: &'a cadcraft_doc::Drawing,
    hidden: &'a HashSet<String>,
    /// How many objects may still be read.
    budget: usize,
    /// Millimetres per drawing unit, as well as it is known before the plan is read.
    mm: f64,
    /// The drawing of the unit: the lines not on a duct layer.
    body: Vec<Seg>,
    /// The lines given to duct layers.
    ducts: Vec<Seg>,
}

impl Nested<'_> {
    /// What a reference whose name says nothing holds, where `m` puts it: the blocks whose name says something become blocks of the plan (`top`
    /// is the reference drawn in the drawing, set aside when they are converted), the lines on duct layers join their layer (a straight duct or a
    /// flexible one drawn as an anonymous block), the others are the drawing of the unit. Those whose name says nothing are opened in turn.
    fn read(&mut self, plan: &mut Plan, block: &str, m: Mat3, (top, layer): (Handle, &str), depth: u8) {
        let d = self.d;
        let Some(def) = d.block(block) else { return };
        for e in def.entities.iter() {
            if self.budget == 0 {
                return;
            }
            self.budget -= 1;
            // An object on layer 0 takes the layer of its reference.
            let on = if e.common.layer == "0" { layer } else { e.common.layer.as_str() };
            if self.hidden.contains(&on.to_lowercase()) {
                continue;
            }
            match &e.kind {
                EntityKind::Insert(i) => {
                    let name = base_name(&i.block);
                    if guess(&name) != "ignore" || super::ductmute::is_terminal(d, e, on, self.mm) {
                        plan.blocks.extend(nested_block(d, e, i, m, (top, on), name));
                    } else if depth < 4 {
                        self.read(plan, &i.block, placing(d, i, m), (top, on), depth + 1);
                    }
                }
                EntityKind::Line(l) => {
                    let seg = Seg { a: m.apply(l.a.xy()), b: m.apply(l.b.xy()) };
                    if duct_layer(on) {
                        plan.layers.entry(on.to_lowercase()).or_default().lines.push(seg);
                        self.ducts.push(seg);
                    } else if self.body.len() < 2000 && !axis_layer(on) {
                        self.body.push(seg);
                    }
                }
                EntityKind::LwPolyline(p) => {
                    if duct_layer(on) {
                        let drawn = plan.layers.entry(on.to_lowercase()).or_default();
                        let from = drawn.lines.len();
                        drawn.skipped += polyline_lines(p, m, true, &mut drawn.lines);
                        self.ducts.extend(drawn.lines.get(from..).unwrap_or_default().iter().copied());
                    } else if self.body.len() < 2000 && !axis_layer(on) {
                        polyline_lines(p, m, false, &mut self.body);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The box around `points` along the axes turned by `r` (radians): its centre and its sides along and across.
fn turned_box(points: impl Iterator<Item = Vec2> + Clone, r: f64) -> (Vec2, (f64, f64)) {
    let (u, v) = (Vec2::new(r.cos(), r.sin()), Vec2::new(-r.sin(), r.cos()));
    let span = |a: Vec2| points.clone().map(|c| dot(c, a)).fold((f64::MAX, f64::MIN), |s, t| (s.0.min(t), s.1.max(t)));
    let (su, sv) = (span(u), span(v));
    (u * ((su.0 + su.1) / 2.0) + v * ((sv.0 + sv.1) / 2.0), (su.1 - su.0, sv.1 - sv.0))
}

/// A block drawn inside another, where the reference holding it puts it: its box turned with it, its lines, the air its layer says.
fn nested_block(d: &cadcraft_doc::Drawing, e: &cadcraft_doc::Entity, i: &cadcraft_doc::Insert, outer: Mat3, (top, layer): (Handle, &str), name: String) -> Option<Block> {
    let b = cadcraft_doc::entity_bounds(d, e, 0);
    if b.is_empty() {
        return None;
    }
    let x = outer.apply_vec(Vec2::new(i.rotation.cos(), i.rotation.sin()));
    let r = x.y.atan2(x.x);
    let (centre, size) = turned_box(b.corners().iter().map(|c| outer.apply(*c)), r);
    (centre.is_finite() && size.0 > 0.0 && size.1 > 0.0).then(|| Block {
        name,
        handle: top,
        centre,
        size,
        rotation: r.to_degrees(),
        lines: block_lines(d, &i.block, placing(d, i, outer)),
        layer: layer.to_string(),
        nested: true,
    })
}

/// The two runs a reducer drawn as a block stands for, from its slanted sides: the wide and the narrow one,
/// each along its half of the block. `None` when the block has no slanted sides (it is not a taper).
fn reducer_runs(b: &Block, mm: f64) -> Option<[Run; 2]> {
    // The block's own x axis, where the reference turned it.
    let along = b.rotation.to_radians();
    let u = Vec2::new(along.cos(), along.sin());
    let n = Vec2::new(-u.y, u.x);
    let at = |p: Vec2| ((p - b.centre).dot(u), (p - b.centre).dot(n));
    let slanted: Vec<((f64, f64), (f64, f64))> =
        b.lines.iter().map(|l| (at(l.a), at(l.b))).filter(|(p, q)| (p.0 - q.0).abs() > 1.0 / mm && (p.1 - q.1).abs() > 1.0 / mm).collect();
    if slanted.is_empty() {
        return None;
    }
    let (x0, x1) = slanted.iter().flat_map(|(p, q)| [p.0, q.0]).fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
    let width = |x: f64| {
        let ys: Vec<f64> = slanted
            .iter()
            .filter(|(p, q)| p.0.min(q.0) - 1e-6 <= x && x <= p.0.max(q.0) + 1e-6)
            .map(|(p, q)| p.1 + (q.1 - p.1) * ((x - p.0) / (q.0 - p.0)))
            .collect();
        ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min)
    };
    let (w0, w1) = (width(x0) * mm, width(x1) * mm);
    if !(w0.is_finite() && w1.is_finite()) || (w0 - w1).abs() < 5.0 || w0.min(w1) < 50.0 {
        return None;
    }
    let mid = (x0 + x1) / 2.0;
    let pt = |x: f64| b.centre + u * x;
    let round = |w: f64| (w / 5.0).round() * 5.0;
    Some([Run { d: round(w0), axis: Seg { a: pt(x0), b: pt(mid) } }, Run { d: round(w1), axis: Seg { a: pt(mid), b: pt(x1) } }])
}

/// A block's name without the numbers an export gives each copy (`Grille-5936155-CVC` → `Grille`).
fn base_name(name: &str) -> String {
    let numbered = |part: &str| {
        let digits = part.strip_prefix('V').unwrap_or(part);
        digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && (part.starts_with('V') || digits.len() >= 5)
    };
    let parts: Vec<&str> = name.split('-').collect();
    // `V2-CVC-…`: the copy number of an export, one digit or more, before the project's suffix.
    let copy = |i: usize| {
        let p = parts[i];
        p.strip_prefix('V').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
            && parts.get(i + 1).is_some_and(|n| n.starts_with("CVC"))
    };
    let keep = (1..parts.len()).find(|&i| numbered(parts[i]) || copy(i)).unwrap_or(parts.len());
    parts.get(..keep).map_or_else(|| name.to_string(), |p| p.join("-"))
}

/// The air a block's name says it carries: `auto` keeps the air of the ducts it sits on.
pub(super) fn guess_air(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["reprise", "extrait", "extraction", "extract"]) {
        "extract"
    } else if has(&["air neuf", "fresh"]) {
        "fresh"
    } else if has(&["rejet", "exhaust"]) {
        "exhaust"
    } else if has(&["soufflage", "supply"]) {
        "supply"
    } else {
        "auto"
    }
}

/// The air a size label says by its prefix: `A.R-600x400` (return), `A.S-` (supply), `A.N-` (fresh), `Rejet …`.
fn label_air(text: &str) -> &'static str {
    let t = text.trim().to_lowercase();
    let b = t.as_bytes();
    if b.len() >= 4 && b[0] == b'a' && b[1] == b'.' && !b[3].is_ascii_alphanumeric() {
        return match b[2] {
            b'r' | b'e' | b'v' => "extract",
            b's' => "supply",
            b'n' => "fresh",
            _ => "auto",
        };
    }
    if t.starts_with("rejet") {
        return "exhaust";
    }
    // Mechanical ventilation (« VMC 3-ø125 », by a riser): extract.
    let word = |w: &str| t.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    if word("vmc") { "extract" } else { "auto" }
}

/// How label `label` relates to run `axis`, `reach` drawing units at most from it: 0 written along it (a label beside or in a duct runs
/// with it), 1 by one of its ends (a riser's or a terminal's, written any way); `None` otherwise: a label across a run, by its middle,
/// belongs to the duct it crosses.
fn label_for(axis: Seg, label: Seg, reach: f64) -> Option<u8> {
    if label_distance(axis, label) > reach {
        return None;
    }
    let along = label.a.dist(label.b) > 0.0 && axis.a.dist(axis.b) > 0.0 && cross(dir(axis), dir(label)).abs() < 0.26;
    if along { Some(0) } else { [axis.a, axis.b].iter().any(|e| distance(label, *e) <= reach).then_some(1) }
}

/// The air a run seems to carry, from what is drawn: its layer's name, else the label right by it
/// (70 cm, written along it or by one of its ends), else the nearest block within 1.5 m that says one (a grille, a unit). `auto` when nothing says.
fn air_guess(m: &Make, blocks: &[Block], labels: &[(Seg, String)], mm: f64) -> &'static str {
    let by_layer = guess_air(&m.layer);
    if by_layer != "auto" {
        return by_layer;
    }
    let reach = 700.0 / mm;
    let by_label = labels
        .iter()
        .filter_map(|(at, t)| Some((label_for(m.axis, *at, reach)?, label_distance(m.axis, *at), Some(label_air(t)).filter(|a| *a != "auto")?)))
        // A label written along the run first, the nearest.
        .min_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)))
        .map(|x| (x.1, x.2));
    if let Some((_, a)) = by_label {
        return a;
    }
    let reach = 1500.0 / mm;
    blocks
        .iter()
        .map(|b| (distance(m.axis, b.centre), guess_air(&b.name)))
        .filter(|(d, a)| *d <= reach && *a != "auto")
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map_or("auto", |x| x.1)
}

/// The air of each run: what [`air_guess`] reads, else, for a duct that says nothing, the air of the ducts it is joined to (an end on
/// another's axis or end), passed on from duct to duct; a duct joined to ducts of different airs stays unknown.
fn air_guesses(makes: &[Make], blocks: &[Block], labels: &[(Seg, String)], mm: f64) -> Vec<&'static str> {
    let mut air: Vec<&'static str> = makes.iter().map(|m| air_guess(m, blocks, labels, mm)).collect();
    let duct = |m: &Make| matches!(m.kind.as_str(), "round" | "rect");
    let joined = |x: &Make, y: &Make| {
        let reach = ((x.d.max(y.d)) / 2.0 + 100.0) / mm;
        [x.axis.a, x.axis.b].iter().any(|p| distance(y.axis, *p) <= reach) || [y.axis.a, y.axis.b].iter().any(|p| distance(x.axis, *p) <= reach)
    };
    // ponytail: quadratic in the runs of one plan (a few hundred); a grid of cells if plans get far bigger.
    for _ in 0..makes.len().min(200) {
        let mut changed = false;
        for (i, m) in makes.iter().enumerate() {
            if air.get(i) != Some(&"auto") || !duct(m) {
                continue;
            }
            let mut found: Option<&'static str> = None;
            let mut mixed = false;
            for (j, o) in makes.iter().enumerate() {
                let Some(&a) = air.get(j) else { continue };
                if i == j || a == "auto" || !duct(o) || !joined(m, o) {
                    continue;
                }
                match found {
                    Some(f) if f != a => mixed = true,
                    _ => found = Some(a),
                }
            }
            if let (Some(a), false, Some(slot)) = (found, mixed, air.get_mut(i)) {
                *slot = a;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    air
}

/// Whether `name` (lower case) says one of `words`: a word of four letters or less starts a word of the name (« CTA », « VMC », a model
/// code such as « fxdq20 »: not the « cta » of « rectangulaire »), a longer one is anywhere in it, and one written `=case` is a whole word of it
/// (not « casement »).
pub(super) fn says(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| {
        if let Some(whole) = w.strip_prefix('=') {
            name.split(|c: char| !c.is_alphanumeric()).any(|t| t == whole)
        } else if w.chars().count() <= 4 && w.chars().all(char::is_alphanumeric) {
            name.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w))
        } else {
            name.contains(w)
        }
    })
}

/// What a block's name says it is.
pub(super) fn guess(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| says(&n, words);
    if has(&["coude", "piquage", "transformation", "bouchon", "manchon", "elbow", "reducer", "té"]) {
        "fitting"
    } else if has(&["bouche", "grille", "diffuseur", "terminal", "diffuser"]) {
        // A mechanical ventilation terminal (« Bouche VMC ») extracts.
        if has(&["reprise", "extrait", "extraction", "extract", "return", "vmc"]) {
            "extractTerminal"
        } else if has(&["air neuf", "fresh"]) {
            "freshTerminal"
        } else if has(&["rejet", "exhaust"]) {
            "exhaustTerminal"
        } else {
            "supplyTerminal"
        }
    } else if has(&["caisson", "vmc"]) {
        "vmcBox"
    } else if has(&["cta", "floway", "centrale de traitement", "air handling"]) {
        "doubleFlow"
    } else if has(&["coupe-feu", "coupe feu", "ccf", "fire damper"]) {
        "fireDamper"
    } else if has(&["silencieux", "piege a son", "piège à son", "silencer"]) {
        "silencer"
    } else if has(&["manchette"]) {
        "flexConnector"
    } else if has(&["registre", "damper"]) || n.starts_with("mr ") || n.starts_with("mr-") {
        "damper"
    } else if has(&["cassette", "fxfq", "fxzq", "ffq"]) {
        "cassette"
    } else if has(&["gainable", "ducted", "fxsq", "fxmq", "fxdq"]) {
        "ducted"
    } else if has(&["mural", "wall unit", "fxaq"]) {
        "wallUnit"
    } else if has(&["groupe", "drv", "vrv", "vrf", "rxys", "rxyq"]) {
        "vrfOutdoor"
    } else {
        guess_device(&n)
    }
}

/// What a block's name (lower case) says of a control or electrical device, else `ignore`.
fn guess_device(n: &str) -> &'static str {
    let has = |words: &[&str]| says(n, words);
    if has(&["thermostat"]) {
        "control:thermostat"
    } else if has(&["télécommande", "telecommande", "madoka", "commande murale", "remote"]) {
        "control:vrfRemote"
    } else if has(&["co2"]) {
        "control:co2"
    } else if has(&["hygrométrie", "hygrometrie", "humidité", "humidite"]) && has(&["sonde", "capteur", "sensor"]) {
        "control:humidity"
    } else if has(&["sonde", "capteur", "temperature sensor"]) {
        "control:roomTemperature"
    } else if has(&["servomoteur", "actionneur", "actuator"]) {
        if has(&["registre", "damper"]) { "control:damperActuator" } else { "control:valveActuator" }
    } else if has(&["automate", "régulateur", "regulateur", "controller"]) {
        "control:controller"
    } else if has(&["détecteur de présence", "detecteur de presence", "presence detector"]) {
        "elec:presenceDetector"
    } else if has(&["prise", "socket"]) {
        "elec:socket"
    } else if has(&["interrupteur", "switch"]) {
        "elec:switch"
    } else if has(&["baes", "bloc autonome", "emergency"]) {
        "elec:emergencyLight"
    } else if has(&["dalle led", "600x600"]) {
        "elec:recessedLight600x600"
    } else if has(&["spot", "downlight"]) {
        "elec:downlight"
    } else if has(&["luminaire", "plafonnier", "hublot"]) {
        "elec:ceilingLight"
    } else if has(&["tableau électrique", "tableau electrique", "tgbt", "coffret"]) {
        "elec:distributionBoard"
    } else {
        "ignore"
    }
}

/// What a layer's name says its lines are: a network of pipes (« VRV … », « Liaisons frigo », « Condensats », « Eau glacée »…), symbols
/// of control devices drawn by hand (« Thermostat », « Madoka »: each circle a device), wiring to leave out (`ignore`), else `auto` (ducts,
/// found by their two edges).
pub(super) fn guess_layer(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| says(&n, words);
    // A wired remote control of a VRF (« Madoka ») is the room's thermostat.
    if has(&["thermostat", "madoka"]) {
        "control:thermostat"
    } else if has(&["aidoo", "telecommande", "télécommande"]) {
        "control:vrfRemote"
    } else if has(&["sonde"]) {
        "control:roomTemperature"
    } else if has(&["bus", "cable", "câble", "elec", "élec", "regul", "régul", "gtb", "courant"]) {
        "ignore"
    } else if has(&["condensat"]) {
        "condensate"
    } else if has(&["vrv", "vrf", "drv", "frigo", "cuivre", "r32", "r410", "split"]) {
        "refrigerantPair"
    } else if has(&["eau glacée", "eau glacee", "eau froide glacée"]) {
        "chilledWater"
    } else if has(&["chauffage", "eau chaude"]) {
        "hotWater"
    } else if has(&["eau froide"]) {
        "coldWater"
    } else if has(&["ecs"]) {
        "domesticHotWater"
    } else if has(&["eaux usées", "eaux usees", "evacuation", "évacuation"]) {
        "wasteWater"
    } else {
        "auto"
    }
}

/// What the reference `b` becomes, its name being asked to become `kind`: a name that says nothing can be on the supply layer here and on the
/// return layer there, and each reference then has the air of its own layer, unless another kind than the one read was chosen.
fn kind_here<'a>(plan: &Plan, b: &Block, kind: &'a str) -> &'a str {
    let read = guess(&b.name) == "ignore" && plan.guesses.get(&b.name).is_some_and(|g| *g == kind && g.ends_with("Terminal"));
    super::ductmute::terminal_of_layer(&b.layer).filter(|_| read).unwrap_or(kind)
}

/// Whether the block holds, at any depth, one whose name says what it is. `known` keeps the answer of each block at each depth: many hold the same ones.
fn holds_named(d: &cadcraft_doc::Drawing, block: &str, depth: u8, known: &mut HashMap<(String, u8), bool>) -> bool {
    let key = (block.to_lowercase(), depth);
    if let Some(found) = known.get(&key) {
        return *found;
    }
    let found = d.block(block).into_iter().flat_map(|b| b.entities.iter()).any(|e| match &e.kind {
        EntityKind::Insert(i) => guess(&base_name(&i.block)) != "ignore" || (depth < 4 && holds_named(d, &i.block, depth + 1, known)),
        _ => false,
    });
    known.insert(key, found);
    found
}

/// A text with the line it spans.
fn text_label(t: &cadcraft_doc::Text) -> (Seg, String) {
    let start = match t.halign {
        HAlign::Center | HAlign::Middle => 0.5,
        HAlign::Right => 1.0,
        _ => 0.0,
    };
    let at = if start > 0.0 { t.align_pt.unwrap_or(t.insert).xy() } else { t.insert.xy() };
    (text_span(at, t.rotation, t.height, &t.value, 0.0, start), t.value.clone())
}

fn label_of(k: &EntityKind) -> Option<(Seg, String)> {
    match k {
        EntityKind::Text(t) => Some(text_label(t)),
        EntityKind::MText(t) => {
            // 1..=9: TL TC TR ML MC MR BL BC BR.
            let start = f64::from((t.attach.clamp(1, 9) - 1) % 3) * 0.5;
            Some((text_span(t.insert.xy(), t.rotation, t.height, &t.contents, t.width, start), t.contents.clone()))
        }
        _ => None,
    }
}

fn read(s: &Session, mm: f64) -> Result<Plan> {
    let d = s.doc()?;
    let mut plan = Plan { layers: HashMap::new(), blocks: Vec::new(), guesses: HashMap::new(), opened: Vec::new(), labels: Vec::new() };
    // A layer that is off or frozen is not part of the plan being read (often what CADCraft already drew).
    let hidden: HashSet<String> = d.layers.iter().filter(|l| !l.on || l.frozen).map(|l| l.name.to_lowercase()).collect();
    let mut known = HashMap::new();
    let mut nested = Nested { d, hidden: &hidden, budget: MAX_NESTED, mm, body: Vec::new(), ducts: Vec::new() };
    for e in d.model.iter() {
        // (Nor is what CADCraft made: there is nothing to convert in it.)
        if hidden.contains(&e.common.layer.to_lowercase()) || super::planelements::made_here(e) {
            continue;
        }
        plan.labels.extend(label_of(&e.kind));
        if let EntityKind::Insert(i) = &e.kind {
            plan.labels.extend(i.attribs.iter().filter(|a| !a.invisible).map(|a| text_label(&a.text)));
            // A label drawn as a block (the size of a pipe, the flow of a duct).
            if super::ductmute::is_tag(d, &i.block) {
                let m = placing(d, i, Mat3::IDENTITY);
                let texts = d.block(&i.block).into_iter().flat_map(|b| b.entities.iter()).filter_map(|x| label_of(&x.kind));
                plan.labels.extend(texts.map(|(at, t)| (Seg { a: m.apply(at.a), b: m.apply(at.b) }, t)));
            }
        }
        let drawn = plan.layers.entry(e.common.layer.to_lowercase()).or_default();
        match &e.kind {
            EntityKind::Line(l) => drawn.lines.push(Seg { a: l.a.xy(), b: l.b.xy() }),
            EntityKind::LwPolyline(p) => drawn.skipped += polyline_lines(p, Mat3::IDENTITY, duct_layer(&e.common.layer), &mut drawn.lines),
            EntityKind::Text(_) | EntityKind::MText(_) => {}
            EntityKind::Circle(c) => drawn.circles.push((c.center.xy(), c.radius, e.handle)),
            EntityKind::Insert(i) => {
                drawn.skipped += 1;
                let b = cadcraft_doc::entity_bounds(d, e, 0);
                let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
                if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
                    continue;
                }
                // The box is square to the drawing: it gives the sides of a block turned by quarters only.
                let quarters = i.rotation / std::f64::consts::FRAC_PI_2;
                let square = (quarters - quarters.round()).abs() < 0.02;
                let across = square && (quarters.round() as i64).rem_euclid(2) == 1;
                let name = base_name(&i.block);
                let m = placing(d, i, Mat3::IDENTITY);
                let mut block = Block {
                    name: name.clone(),
                    handle: e.handle,
                    centre: (b.min + b.max) * 0.5,
                    size: if across { (h, w) } else { (w, h) },
                    rotation: if square { i.rotation.to_degrees() } else { 0.0 },
                    lines: block_lines(d, &i.block, m),
                    layer: e.common.layer.clone(),
                    nested: false,
                };
                let mute = guess(&name) == "ignore";
                if mute && super::ductmute::is_terminal(d, e, &e.common.layer, mm) && !holds_named(d, &i.block, 0, &mut known) {
                    plan.guesses.insert(name.clone(), nested_kind(&block));
                } else if mute {
                    let from = plan.blocks.len();
                    nested.body.clear();
                    nested.read(&mut plan, &i.block, m, (e.handle, &e.common.layer), 0);
                    let x = m.apply_vec(Vec2::new(1.0, 0.0));
                    assembly(&mut plan, from, &mut block, std::mem::take(&mut nested.body), x.y.atan2(x.x));
                    if !nested.ducts.is_empty() {
                        plan.opened.push((e.handle, std::mem::take(&mut nested.ducts)));
                    }
                }
                plan.blocks.push(block);
            }
            _ => drawn.skipped += 1,
        }
    }
    for l in plan.layers.values_mut() {
        l.lines.retain(|l| l.a.is_finite() && l.b.is_finite() && l.a.dist(l.b) > 0.0);
    }
    Ok(plan)
}

/// The terminal a block inside an assembly is, the air of its layer winning over its name (a « grille » on the return layer extracts).
fn nested_kind(b: &Block) -> &'static str {
    let kind = guess(&b.name);
    // Read as a terminal though its name says nothing: its layer said so.
    if kind == "ignore" {
        return super::ductmute::terminal_of_layer(&b.layer).unwrap_or(kind);
    }
    if !kind.ends_with("Terminal") {
        return kind;
    }
    match guess_air(&b.layer) {
        "supply" => "supplyTerminal",
        "extract" => "extractTerminal",
        "fresh" => "freshTerminal",
        "exhaust" => "exhaustTerminal",
        _ => kind,
    }
}

/// What the blocks read inside one reference (`plan.blocks[from..]`) make of it: their kinds by the air of their layers, and when they supply
/// and return air, the reference is a ducted unit, measured on the drawing between them (`body`).
fn assembly(plan: &mut Plan, from: usize, block: &mut Block, body: Vec<Seg>, turned: f64) {
    let kinds: Vec<(String, &'static str)> = plan.blocks.get(from..).unwrap_or_default().iter().map(|b| (b.name.clone(), nested_kind(b))).collect();
    let has = |k: &str| kinds.iter().any(|x| x.1 == k);
    if has("supplyTerminal") && has("extractTerminal") && !body.is_empty() {
        plan.guesses.insert(block.name.clone(), "ducted");
        // Measured on its own drawing, turned as the reference is: the ducts and terminals it holds are not the unit.
        (block.centre, block.size) = turned_box(body.iter().flat_map(|s| [s.a, s.b]), turned);
        block.rotation = turned.to_degrees();
        block.lines = body;
    }
    for (name, kind) in kinds {
        if kind != guess(&name) {
            plan.guesses.insert(name, kind);
        }
    }
}

/// The number that starts `t`.
fn leading_number(t: &str) -> Option<f64> {
    let digits: String = t.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    digits.replace(',', ".").parse().ok()
}

/// The diameter a label gives (`Ø315`, `DN 250`, `%%c160`).
fn diameter_in(text: &str) -> Option<f64> {
    ["Ø", "ø", "⌀", "%%c", "%%C", "DN"].iter().find_map(|mark| leading_number(text.split_once(mark)?.1).filter(|d| (6.0..=2000.0).contains(d)))
}

/// The sides a label gives a rectangular duct (`600x300`).
fn sides_in(text: &str) -> Option<(f64, f64)> {
    text.match_indices(['x', 'X', '×']).find_map(|(i, mark)| {
        let before = text.get(..i)?.trim_end();
        let start =
            before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + before.get(j..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8));
        let w = leading_number(before.get(start..)?)?;
        let h = leading_number(text.get(i + mark.len()..)?)?;
        ((50.0..=3000.0).contains(&w) && (50.0..=3000.0).contains(&h)).then_some((w, h))
    })
}

/// The altitude of the underside a label gives, metres (`Ai:2.78`).
fn altitude_in(text: &str) -> Option<f64> {
    leading_number(text.split_once("Ai:")?.1).filter(|a| (0.0..=100.0).contains(a))
}

/// The air flow a label gives, m³/h.
fn flow_in(text: &str) -> Option<f64> {
    let before = ["m³/h", "m3/h", "m^3/h"].iter().find_map(|u| text.split_once(u))?.0;
    // The last number before the unit (`A.S-ø250-Ai:2.78-630 m³/h` → 630); the unit may be on the next line.
    let before = before.trim_end().trim_end_matches("\\P").trim_end();
    let start =
        before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + before.get(j..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8));
    leading_number(before.get(start..)?).filter(|q| *q > 0.0 && *q < 1.0e6)
}

/// The refrigerant tubes a label gives, in inches (`3/8" - 5/8"`): the liquid, then the gas.
fn tubes_in(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split(|c: char| !(c.is_ascii_digit() || c == '/')).filter(|w| !w.is_empty()).collect();
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if matches!(*w, "1/4" | "3/8" | "1/2" | "5/8" | "3/4" | "7/8" | "1/8") {
            let whole = i.checked_sub(1).and_then(|j| words.get(j)).filter(|p| matches!(**p, "1" | "2" | "3"));
            out.push(whole.map_or_else(|| (*w).to_string(), |n| format!("{n} {w}")));
        }
    }
    out
}

/// The nearest label within 1.5 m of `run` from which `read` gets something.
fn near<T>(labels: &[(Seg, String)], axis: Seg, mm: f64, read: impl Fn(&str) -> Option<T>) -> Option<T> {
    near_within(labels, axis, mm, 1500.0, read)
}

/// The nearest label within `reach` millimetres from which `read` gets something.
fn near_within<T>(labels: &[(Seg, String)], axis: Seg, mm: f64, reach: f64, read: impl Fn(&str) -> Option<T>) -> Option<T> {
    labels
        .iter()
        .filter_map(|(p, text)| {
            let d = label_distance(axis, *p);
            if d > reach / mm {
                return None;
            }
            Some((d, read(text)?))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|x| x.1)
}

/// The line a text spans along its direction (`rotation`, radians) from `at`, `start` being where `at` falls on it (0 its start, 0.5
/// its middle, 1 its end): `width` long when it is given (a multiline text's), else about as long as its characters.
fn text_span(at: Vec2, rotation: f64, height: f64, text: &str, width: f64, start: f64) -> Seg {
    let chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let len = if width > 0.0 { width.min(chars * height) } else { chars * height * 0.8 };
    let d = Vec2::new(rotation.cos(), rotation.sin());
    let a = at - d * (len * start);
    if !(a.is_finite() && len.is_finite()) {
        return Seg { a: at, b: at };
    }
    Seg { a, b: a + d * len }
}

/// How far a label's line comes from `axis`: 0 where they cross.
fn label_distance(axis: Seg, label: Seg) -> f64 {
    let (r, q) = (axis.b - axis.a, label.b - label.a);
    let den = cross(r, q);
    if den.abs() > f64::MIN_POSITIVE {
        let t = cross(label.a - axis.a, q) / den;
        let u = cross(label.a - axis.a, r) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    distance(axis, label.a).min(distance(axis, label.b)).min(distance(label, axis.a)).min(distance(label, axis.b))
}

fn distance(axis: Seg, p: Vec2) -> f64 {
    let r = axis.b - axis.a;
    let t = (dot(p - axis.a, r) / dot(r, r).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    p.dist(axis.a + r * t)
}

fn dir(s: Seg) -> Vec2 {
    (s.b - s.a) * (1.0 / s.a.dist(s.b))
}

fn cross(u: Vec2, v: Vec2) -> f64 {
    u.x * v.y - u.y * v.x
}

fn dot(u: Vec2, v: Vec2) -> f64 {
    u.x * v.x + u.y * v.y
}

/// Joins lines on one straight line separated by less than `gap`: the edge of a duct is open where
/// a branch leaves it.
fn merge(mut lines: Vec<Seg>, gap: f64) -> Vec<Seg> {
    lines.sort_by(|x, y| y.a.dist(y.b).total_cmp(&x.a.dist(x.b)));
    // Each straight line: an origin, a direction and the intervals drawn on it.
    let mut straights: Vec<(Vec2, Vec2, Vec<(f64, f64)>)> = Vec::new();
    for l in lines {
        let on = |o: Vec2, u: Vec2, p: Vec2| cross(u, p - o).abs() < gap * 1e-3;
        let span = |o: Vec2, u: Vec2| {
            let (t, v) = (dot(l.a - o, u), dot(l.b - o, u));
            (t.min(v), t.max(v))
        };
        match straights.iter_mut().find(|(o, u, _)| on(*o, *u, l.a) && on(*o, *u, l.b)) {
            Some((o, u, spans)) => spans.push(span(*o, *u)),
            None => straights.push((l.a, dir(l), vec![span(l.a, dir(l))])),
        }
    }
    let mut out = Vec::new();
    for (o, u, mut spans) in straights {
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (t0, t1) in spans {
            match joined.last_mut() {
                Some(last) if t0 - last.1 <= gap => last.1 = last.1.max(t1),
                _ => joined.push((t0, t1)),
            }
        }
        out.extend(joined.into_iter().map(|(t0, t1)| Seg { a: o + u * t0, b: o + u * t1 }));
    }
    out
}

/// Two parallel lines a duct's width apart are a duct: its runs (their axes) and the lines left alone. A round duct is a standard diameter wide, a rectangular one 100 to 1500 mm.
/// `mm` is millimetres per drawing unit.
fn pair(lines: &[Seg], mm: f64, round: bool) -> (Vec<Run>, Vec<Seg>) {
    // (share of the shorter line covered, covered length, the two lines, the run)
    let mut found = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let (u, len) = (dir(*l), l.a.dist(l.b));
        for (j, m) in lines.iter().enumerate().skip(i + 1) {
            if cross(u, dir(*m)).abs() > 0.01 {
                continue;
            }
            let apart = cross(u, m.a - l.a);
            let measured = apart.abs() * mm;
            let width = if round {
                DIAMETERS.into_iter().find(|d| (d - measured).abs() <= (d * 0.02).max(2.0))
            } else {
                (99.0..=1501.0).contains(&measured).then(|| (measured / 5.0).round() * 5.0)
            };
            let Some(d) = width else { continue };
            let (t, v) = (dot(m.a - l.a, u), dot(m.b - l.a, u));
            let (t0, t1) = (t.min(v).max(0.0), t.max(v).min(len));
            // Shorter than it is wide: the folds of a flexible duct or a fitting, not a run.
            // A rectangular section has no standard width: a short piece is the fold of a fitting, not a run.
            let standard = DIAMETERS.iter().any(|d| (d - measured).abs() <= (d * 0.02).max(2.0));
            if t1 - t0 <= apart.abs() * if standard { 1.0 } else { 2.0 } {
                continue;
            }
            // Another parallel line between the two, over most of their length: the two are not one duct.
            // One right in the middle is the axis some exports draw: it is no obstacle.
            let side_of = |k: usize, n: &Seg| -> Option<(f64, f64)> {
                if k == i || k == j || cross(u, dir(*n)).abs() > 0.01 {
                    return None;
                }
                let (p, q) = (dot(n.a - l.a, u), dot(n.b - l.a, u));
                Some((cross(u, n.a - l.a), (p.max(q).min(t1) - p.min(q).max(t0)).max(0.0)))
            };
            let mid_tol = (apart.abs() * 0.08).max(2.0 / mm);
            let between = lines.iter().enumerate().any(|(k, n)| {
                let Some((off, covered)) = side_of(k, n) else { return false };
                let inside = off * apart > 0.0 && off.abs() > 1.0 / mm && off.abs() < apart.abs() - 1.0 / mm;
                inside && (off.abs() - apart.abs() / 2.0).abs() > mid_tol && covered >= 0.5 * (t1 - t0)
            });
            // One of the two is the axis of a wider duct: its other edge is as far beyond it as the first is before it.
            let axis_of_wider = lines.iter().enumerate().any(|(k, n)| {
                let Some((off, covered)) = side_of(k, n) else { return false };
                let beyond = off * apart > 0.0 && (off.abs() - 2.0 * apart.abs()).abs() <= mid_tol * 2.0;
                let behind = off * apart < 0.0 && (off.abs() - apart.abs()).abs() <= mid_tol * 2.0;
                (beyond || behind) && covered >= 0.5 * (t1 - t0)
            });
            if between || axis_of_wider {
                continue;
            }
            let half = Vec2::new(-u.y, u.x) * (apart / 2.0);
            let share = ((t1 - t0) / len.min(m.a.dist(m.b)) * 1000.0).round();
            found.push((share, t1 - t0, i, j, Run { d, axis: Seg { a: l.a + u * t0 + half, b: l.a + u * t1 + half } }));
        }
    }
    // A rectangular duct has any width: of two partners, the nearer is the other edge.
    found.sort_by(|x, y| {
        let nearer = if round { std::cmp::Ordering::Equal } else { x.4.d.total_cmp(&y.4.d) };
        y.0.total_cmp(&x.0).then(nearer).then(y.1.total_cmp(&x.1))
    });
    let mut used = HashSet::new();
    let mut runs = Vec::new();
    for (_, _, i, j, run) in found {
        if !used.contains(&i) && !used.contains(&j) {
            used.extend([i, j]);
            runs.push(run);
        }
    }
    (runs, lines.iter().enumerate().filter(|(i, _)| !used.contains(i)).map(|(_, l)| *l).collect())
}

/// A pipe is drawn as one line: pieces under 100 mm are symbols; where both tubes of a link are
/// drawn, side by side within 150 mm, the longer stands for the link.
fn single_lines(lines: &[Seg], mm: f64, link: bool) -> Vec<Run> {
    let mut lines: Vec<Seg> = merge(lines.to_vec(), 50.0 / mm).into_iter().filter(|l| l.a.dist(l.b) >= 100.0 / mm).collect();
    lines.sort_by(|x, y| y.a.dist(y.b).total_cmp(&x.a.dist(x.b)));
    let mut runs: Vec<Run> = Vec::new();
    for l in lines {
        let twin = link
            && runs.iter().any(|k| {
                let u = dir(k.axis);
                cross(u, dir(l)).abs() < 0.02 && cross(u, l.a - k.axis.a).abs() <= 150.0 / mm && distance(k.axis, (l.a + l.b) * 0.5) <= 160.0 / mm
            });
        if !twin {
            runs.push(Run { d: 50.0, axis: l });
        }
    }
    runs
}

/// Where the straight lines of two axes cross, and how far along `p` that is (0 at `a`, 1 at `b`).
/// `None` when their angle has a sine under `min_sine`.
fn meet(p: Seg, q: Seg, min_sine: f64) -> Option<(Vec2, f64)> {
    let (r, s) = (p.b - p.a, q.b - q.a);
    let den = cross(r, s);
    if den.abs() <= min_sine * p.a.dist(p.b) * q.a.dist(q.b) {
        return None;
    }
    let t = cross(q.a - p.a, s) / den;
    Some((p.a + r * t, t))
}

/// The end of `s` nearer to `p`.
fn near_end(s: &mut Seg, p: Vec2) -> &mut Vec2 {
    if s.a.dist(p) <= s.b.dist(p) { &mut s.a } else { &mut s.b }
}

/// Makes the runs a network: two neighbouring axes are carried to their crossing (an elbow), and a
/// branch stopping at the side of a run reaches its axis, which is cut there (a tee).
fn connect(runs: &mut Vec<Run>, mm: f64, locked: &[[bool; 2]]) {
    let mut rest: &mut [Run] = runs;
    let mut first = 0;
    while let Some((g, tail)) = rest.split_first_mut() {
        for (k, h) in tail.iter_mut().enumerate() {
            let Some((p, _)) = meet(g.axis, h.axis, 1e-6) else { continue };
            let reach = 3.0 * g.d.max(h.d) / mm;
            let end = |s: &Seg| usize::from(s.a.dist(p) > s.b.dist(p));
            // The end of a run that meets a run of another size in line is where the reducer goes: a branch near it does not take it.
            let held = |i: usize, e: usize| locked.get(i).is_some_and(|l| l[e]);
            let (hg, hh) = (held(first, end(&g.axis)), held(first + 1 + k, end(&h.axis)));
            let (u, v) = (near_end(&mut g.axis, p), near_end(&mut h.axis, p));
            if u.dist(p) <= reach && v.dist(p) <= reach && !(hg && hh) {
                if !hg {
                    *u = p;
                }
                if !hh {
                    *v = p;
                }
            }
        }
        rest = tail;
        first += 1;
    }
    let branches = runs.len();
    for h in 0..branches {
        for first in [true, false] {
            let Some(branch) = runs.get(h).copied() else { continue };
            let (end, other) = if first { (branch.axis.a, branch.axis.b) } else { (branch.axis.b, branch.axis.a) };
            let tee = runs.iter().enumerate().filter(|(g, _)| *g != h).find_map(|(g, trunk)| {
                let (p, t) = meet(trunk.axis, Seg { a: other, b: end }, 0.3)?;
                let gap = end.dist(p);
                (t > 0.01 && t < 0.99 && gap > 1.0 / mm && gap <= 0.75 * trunk.d / mm + 1.0 / mm).then_some((g, p, *trunk))
            });
            let Some((g, p, trunk)) = tee else { continue };
            if let Some(b) = runs.get_mut(h) {
                if first {
                    b.axis.a = p;
                } else {
                    b.axis.b = p;
                }
            }
            if let Some(t) = runs.get_mut(g) {
                t.axis.b = p;
                runs.push(Run { d: trunk.d, axis: Seg { a: p, b: trunk.axis.b } });
            }
        }
    }
}

/// The ends of runs that face a run in line of another width, within the reach of a transition: `[start, end]` of each run.
fn transition_ends(runs: &[Run], mm: f64) -> Vec<[bool; 2]> {
    let mut out = vec![[false; 2]; runs.len()];
    for (i, g) in runs.iter().enumerate() {
        for (j, h) in runs.iter().enumerate().skip(i + 1) {
            let u = dir(g.axis);
            if g.d == h.d || cross(u, dir(h.axis)).abs() > 0.01 || cross(u, h.axis.a - g.axis.a).abs() > 20.0 / mm {
                continue;
            }
            let facing = |s: Seg, p: Vec2| usize::from(s.a.dist(p) > s.b.dist(p));
            let end = |s: Seg, e: usize| if e == 0 { s.a } else { s.b };
            let ea = facing(g.axis, (h.axis.a + h.axis.b) * 0.5);
            let eb = facing(h.axis, end(g.axis, ea));
            if end(g.axis, ea).dist(end(h.axis, eb)) <= 3.0 * g.d.max(h.d) / mm {
                out[i][ea] = true;
                out[j][eb] = true;
            }
        }
    }
    out
}

/// Two runs in line, of other widths, with the gap of a transition between them, meet at its
/// middle: CADCraft draws the reducer there.
fn close_transitions(runs: &mut [Run], mm: f64) {
    let mut rest = runs;
    while let Some((g, tail)) = rest.split_first_mut() {
        for h in tail.iter_mut() {
            let u = dir(g.axis);
            if g.d == h.d || cross(u, dir(h.axis)).abs() > 0.01 || cross(u, h.axis.a - g.axis.a).abs() > 20.0 / mm {
                continue;
            }
            let reach = 3.0 * g.d.max(h.d) / mm;
            let p = near_end(&mut g.axis, (h.axis.a + h.axis.b) * 0.5);
            let q = near_end(&mut h.axis, *p);
            if p.dist(*q) <= reach {
                // The cone of the reducer starts where the wide run ends and lies along the narrow one: the narrow run keeps its own end
                // and the wide one stops a cone's length from it (the middle if the gap is shorter than the cone).
                let (wide, narrow) = if g.d > h.d { (*p, *q) } else { (*q, *p) };
                let cone = (g.d - h.d).abs() / 2.0 / 15f64.to_radians().tan() / mm;
                let gap = wide.dist(narrow);
                let meet = if gap > cone { narrow + (wide - narrow) * (cone / gap) } else { (*p + *q) * 0.5 };
                (*p, *q) = (meet, meet);
            }
        }
        rest = tail;
    }
}

/// A run of one width meeting an in-line run of another at the point where a branch arrives (a tee on the change of size): the reducer is drawn past the tee,
/// as a drawer would, so both runs move there. A short piece of the wide run, 0.7 of its width, goes from the tee to the reducer; the narrow run starts there.
fn lift_reducers(runs: &mut Vec<Run>, mm: f64) {
    let mut added = Vec::new();
    for i in 0..runs.len() {
        for j in 0..runs.len() {
            let (wide, narrow) = (runs[i], runs[j]);
            if i == j || wide.d <= narrow.d || cross(dir(wide.axis), dir(narrow.axis)).abs() > 0.01 {
                continue;
            }
            let (w_end, n_end) = (*near_end(&mut runs[i].axis, narrow.axis.a), *near_end(&mut runs[j].axis, wide.axis.a));
            let (w_end, n_end) = if w_end.dist(n_end) <= 2.0 / mm { (w_end, n_end) } else { continue };
            let branch = runs.iter().enumerate().any(|(k, r)| {
                k != i
                    && k != j
                    && (r.axis.a.dist(w_end) <= 2.0 / mm || r.axis.b.dist(w_end) <= 2.0 / mm)
                    && cross(dir(r.axis), dir(wide.axis)).abs() > 0.5
            });
            let far = if narrow.axis.a.dist(n_end) < narrow.axis.b.dist(n_end) { narrow.axis.b } else { narrow.axis.a };
            let shift = 0.7 * wide.d / mm;
            let room = far.dist(n_end);
            if !branch || room < shift + 300.0 / mm {
                continue;
            }
            let meet = n_end + (far - n_end) * (shift / room);
            // The wide run stops at the tee; a short piece of it goes on to the reducer.
            added.push(Run { d: wide.d, axis: Seg { a: w_end, b: meet } });
            *near_end(&mut runs[j].axis, n_end) = meet;
        }
    }
    runs.extend(added);
}

/// The runs of the lines of a layer, and the lines left alone. Lines too far from each other to be one duct are looked at apart: the storeys of
/// a building drawn side by side cost each its own size, not that of all.
fn detect(lines: &[Seg], mm: f64, kind: &str) -> (Vec<Run>, Vec<Seg>) {
    let (mut runs, mut left) = (Vec::new(), Vec::new());
    for near in clusters(lines, mm) {
        let (r, l) = detect_near(&near, mm, kind);
        runs.extend(r);
        left.extend(l);
    }
    (runs, left)
}

/// The lines in groups at least 3 m apart: the two edges of a duct are at most 1.5 m from each other, and its axis can be drawn between them.
fn clusters(lines: &[Seg], mm: f64) -> Vec<Vec<Seg>> {
    let cell = 3100.0 / mm;
    let span = |a: f64, b: f64| ((a.min(b) / cell).floor() as i64, (a.max(b) / cell).floor() as i64);
    // A plan with a line across a thousand cells is one group.
    let wide = |l: &Seg| {
        let ((x0, x1), (y0, y1)) = (span(l.a.x, l.b.x), span(l.a.y, l.b.y));
        x1.saturating_sub(x0).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1)) > 1000
    };
    if lines.len() < 200 || lines.iter().any(wide) {
        return vec![lines.to_vec()];
    }
    // The cells the box of each line covers; cells side by side are one group.
    let mut group: HashMap<(i64, i64), Option<usize>> = HashMap::new();
    for l in lines {
        let ((x0, x1), (y0, y1)) = (span(l.a.x, l.b.x), span(l.a.y, l.b.y));
        group.extend((x0..=x1).flat_map(|x| (y0..=y1).map(move |y| ((x, y), None))));
    }
    let mut out: Vec<Vec<Seg>> = Vec::new();
    for l in lines {
        let start = (span(l.a.x, l.b.x).0, span(l.a.y, l.b.y).0);
        let mut todo = vec![start];
        while let Some((x, y)) = todo.pop() {
            if let Some(g @ None) = group.get_mut(&(x, y)) {
                *g = Some(out.len());
                todo.extend((x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))));
            }
        }
        let at = group.get(&start).copied().flatten().unwrap_or(0);
        if at >= out.len() {
            out.push(Vec::new());
        }
        if let Some(g) = out.get_mut(at) {
            g.push(*l);
        }
    }
    out
}

/// Whether a group of the lines of a layer is too big to be looked at.
fn too_many(lines: &[Seg], mm: f64) -> bool {
    lines.len() > MAX_LINES && clusters(lines, mm).iter().any(|c| c.len() > MAX_LINES)
}

fn detect_near(lines: &[Seg], mm: f64, kind: &str) -> (Vec<Run>, Vec<Seg>) {
    if PIPES.contains(&kind) {
        let mut runs = single_lines(lines, mm, kind.starts_with("refrigerantPair") || kind.starts_with("refrigerantTriple"));
        connect(&mut runs, mm, &[]);
        return (runs, Vec::new());
    }
    let (mut runs, alone) = pair(&merge(lines.to_vec(), 300.0 / mm), mm, kind == "round");
    // A round duct is as wide as a standard diameter: its width is that diameter, not the width rounded to 5.
    for r in &mut runs {
        if let Some(d) = DIAMETERS.iter().find(|d| (**d - r.d).abs() <= 2.0) {
            r.d = *d;
        }
    }
    let locked = transition_ends(&runs, mm);
    connect(&mut runs, mm, &locked);
    close_transitions(&mut runs, mm);
    lift_reducers(&mut runs, mm);
    runs.retain(|r| r.axis.a.dist(r.axis.b) * mm >= 50.0);
    (runs, alone)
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
    Make { kind: kind.to_string(), found: kind.to_string(), layer: layer.name.clone(), tubes, d: run.d, size, axis: run.axis, length, call }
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

/// Whether the line from `a` to `b` lies along one of the runs drawn (`done`: axis and width, mm), within 20 mm of its edges.
fn in_footprint(done: &[(Seg, f64)], mm: f64, a: Vec2, b: Vec2) -> bool {
    done.iter().any(|(axis, d)| {
        let reach = (d / 2.0 + 20.0) / mm;
        distance(*axis, a) <= reach && distance(*axis, b) <= reach
    })
}

/// Hides what was converted, so the drawing shows the new objects alone: the lines that lie inside the
/// footprint of a run that was drawn (the bends of elbows too), and the references of the blocks that were placed.
fn hide_sources(
    s: &mut Session,
    asked: &[Layer],
    done: &[(Seg, f64)],
    placed: &HashSet<Handle>,
    spots: &[(String, Vec2, f64)],
    off: &[String],
    mm: f64,
) -> Result<()> {
    let wanted: HashSet<String> = asked.iter().map(|l| l.name.to_lowercase()).collect();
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
    let inside = |a: Vec2, b: Vec2| in_footprint(done, mm, a, b);
    let hide: Vec<_> = s
        .doc()?
        .model
        .iter()
        .filter(|e| e.common.visible)
        .filter(|e| {
            placed.contains(&e.handle)
                || in_symbol(e)
                || match &e.kind {
                    EntityKind::Line(l) => wanted.contains(&e.common.layer.to_lowercase()) && inside(l.a.xy(), l.b.xy()),
                    EntityKind::LwPolyline(p) => {
                        let close = p.vertices.first().filter(|_| p.closed);
                        wanted.contains(&e.common.layer.to_lowercase())
                            && p.vertices.len() > 1
                            && p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)).all(|(u, v)| inside(u.p, v.p))
                    }
                    // The bend of an elbow: its two ends lie on the edges of the runs it joins.
                    EntityKind::Arc(a) => {
                        let at = |t: f64| Vec2::new(a.center.x + a.radius * t.cos(), a.center.y + a.radius * t.sin());
                        wanted.contains(&e.common.layer.to_lowercase()) && inside(at(a.start), at(a.end))
                    }
                    EntityKind::Insert(_) => placed.contains(&e.handle),
                    _ => false,
                }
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
        let (w, h) = match size.as_deref().and_then(sides_in) {
            Some(x) => x,
            None => (size.as_deref().and_then(leading_number).unwrap_or(m.d), 300.0),
        };
        m.call = json!({ "points": points, "width": w, "height": h, "air": air });
        (m.d, m.size) = (w, format!("{w}x{h}"));
    } else {
        let d = size.as_deref().and_then(leading_number).unwrap_or(m.d);
        m.call = json!({ "points": points, "diameter": d, "air": air });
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
            return Err(bad(CMD, format!("`as` is auto, round, rect, one of {} a device (control:…, elec:…) or a cable (cable:power, cable:lighting, cable:data, cable:safety, cable:bus, cable:remote)", PIPES.join(", "))));
        }
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            out.push(Layer { name: name.to_string(), kind: kind.to_string(), ask: item.clone() });
        }
    }
    Ok(out)
}

/// The references picked on the plan for a block (`only`: handles), by block name.
fn picked_blocks(p: &Value) -> HashMap<String, HashSet<Handle>> {
    let mut out = HashMap::new();
    for item in p.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        let Some(name) = str_param(item, "name") else { continue };
        let only: HashSet<Handle> = item["only"].as_array().into_iter().flatten().filter_map(|v| v.as_str().and_then(Handle::parse_hex)).collect();
        if !only.is_empty() {
            out.insert(name.to_string(), only);
        }
    }
    out
}

/// The flexible ducts drawn as bellows: clusters of short lines joined end to end (the folds), long and narrow, not on a run already found. Each
/// becomes a round run along its middle, as wide as it is drawn.
fn bellows(lines: &[Seg], runs: &[Run], mm: f64) -> Vec<Run> {
    let short: Vec<&Seg> = lines.iter().filter(|l| l.a.dist(l.b) * mm <= 250.0).collect();
    let tol = 15.0 / mm;
    let cell = |p: Vec2| ((p.x / tol).floor() as i64, (p.y / tol).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, l) in short.iter().enumerate() {
        for p in [l.a, l.b] {
            grid.entry(cell(p)).or_default().push(i);
        }
    }
    let mut parent: Vec<usize> = (0..short.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, l) in short.iter().enumerate() {
        for p in [l.a, l.b] {
            let (cx, cy) = cell(p);
            for k in (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))) {
                for &j in grid.get(&k).into_iter().flatten() {
                    if j != i && (short[j].a.dist(p) <= tol || short[j].b.dist(p) <= tol) {
                        let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                        parent[a] = b;
                    }
                }
            }
        }
    }
    // Sorted, so the objects are made in the same order at every run.
    let mut groups: BTreeMap<usize, Vec<Vec2>> = BTreeMap::new();
    for (i, l) in short.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().extend([l.a, l.b]);
    }
    let mut found = Vec::new();
    for pts in groups.values().filter(|p| p.len() >= 20) {
        let n = pts.len() as f64;
        let mean = pts.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + *p) * (1.0 / n);
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for p in pts {
            let q = *p - mean;
            sxx += q.x * q.x;
            syy += q.y * q.y;
            sxy += q.x * q.y;
        }
        let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let (u, v) = (Vec2::new(angle.cos(), angle.sin()), Vec2::new(-angle.sin(), angle.cos()));
        let span = |w: Vec2| pts.iter().map(|p| dot(*p - mean, w)).fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        let ((t0, t1), (s0, s1)) = (span(u), span(v));
        let (long, wide) = ((t1 - t0) * mm, (s1 - s0) * mm);
        if long < 300.0 || long < 2.5 * wide || !(80.0..=520.0).contains(&wide) {
            continue;
        }
        let Some(d) = DIAMETERS.into_iter().min_by(|a, b| (a - wide).abs().total_cmp(&(b - wide).abs())) else { continue };
        let mid = mean + v * ((s0 + s1) / 2.0);
        let axis = Seg { a: mid + u * t0, b: mid + u * t1 };
        if runs.iter().any(|r| distance(r.axis, (axis.a + axis.b) * 0.5) <= r.d / mm / 2.0) {
            continue;
        }
        found.push(Run { d, axis });
    }
    found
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

/// The body of a unit drawn as a block: the largest closed rectangle of its drawing, square to the block (its arrows, its flaps and its box of
/// terminals left out). Its centre, and its sides along and across the block's axis.
fn body(b: &Block, mm: f64) -> Option<(Vec2, (f64, f64))> {
    let r = b.rotation.to_radians();
    let (u, v) = (Vec2::new(r.cos(), r.sin()), Vec2::new(-r.sin(), r.cos()));
    let tol = 5.0 / mm;
    // Each side in the block's frame: (fixed coordinate, from, to).
    let (mut along, mut across): (Vec<(f64, f64, f64)>, Vec<(f64, f64, f64)>) = (Vec::new(), Vec::new());
    for l in &b.lines {
        let (a, c) = ((dot(l.a, u), dot(l.a, v)), (dot(l.b, u), dot(l.b, v)));
        if (a.1 - c.1).abs() <= tol && (a.0 - c.0).abs() > tol {
            along.push((a.1, a.0.min(c.0), a.0.max(c.0)));
        } else if (a.0 - c.0).abs() <= tol && (a.1 - c.1).abs() > tol {
            across.push((a.0, a.1.min(c.1), a.1.max(c.1)));
        }
    }
    let side = |sides: &[(f64, f64, f64)], at: f64, from: f64, to: f64| {
        sides.iter().any(|s| (s.0 - at).abs() <= tol && s.1 <= from + tol && s.2 >= to - tol)
    };
    let mut best: Option<(f64, f64, f64, f64)> = None;
    for (i, h) in along.iter().enumerate() {
        for k in &along[i + 1..] {
            let (lo, hi) = (h.0.min(k.0), h.0.max(k.0));
            if hi - lo <= tol || (h.1 - k.1).abs() > tol || (h.2 - k.2).abs() > tol {
                continue;
            }
            let (from, to) = (h.1.max(k.1), h.2.min(k.2));
            if (to - from) * (hi - lo) > best.map_or(0.0, |b| (b.1 - b.0) * (b.3 - b.2)) && side(&across, from, lo, hi) && side(&across, to, lo, hi) {
                best = Some((from, to, lo, hi));
            }
        }
    }
    let (u0, u1, v0, v1) = best?;
    let ((w, h), (bw, bh)) = ((u1 - u0, v1 - v0), b.size);
    // Too small a part of the block to be its body (a grille, a flap).
    (w * h >= 0.1 * bw * bh).then(|| (u * ((u0 + u1) / 2.0) + v * ((v0 + v1) / 2.0), (w, h)))
}

/// Whether the definition of `block`, as big as `all`, has the body of a unit or of a terminal in it: a closed rectangle of lines.
pub(super) fn has_body(d: &cadcraft_doc::Drawing, block: &str, all: &cadcraft_doc::geom::Bounds2, mm: f64) -> bool {
    let b = Block {
        name: String::new(),
        handle: Handle(0),
        centre: all.center(),
        size: (all.max.x - all.min.x, all.max.y - all.min.y),
        rotation: 0.0,
        lines: block_lines(d, block, Mat3::IDENTITY),
        layer: String::new(),
        nested: false,
    };
    body(&b, mm).is_some()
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

/// A multiline text without its formatting codes: `{\\fArial|b0;004}` is `004`, a new line (`\\P`) a space.
pub(super) fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                // These take a value up to `;`.
                Some('f' | 'F' | 'H' | 'C' | 'c' | 'T' | 'Q' | 'W' | 'A' | 'p') => {
                    chars.by_ref().find(|c| *c == ';');
                }
                Some('P' | 'X' | '~') => out.push(' '),
                Some('\\') => out.push('\\'),
                _ => {}
            },
            '{' | '}' => {}
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

/// The number written by a device's symbol (« 004 » in a box beside « TH »): the nearest short text with a digit, within five radii.
fn symbol_tag(labels: &[(Seg, String)], b: &Block) -> Option<String> {
    let reach = 2.5 * b.size.0.max(b.size.1);
    labels
        .iter()
        .map(|(at, t)| (at.a.dist(b.centre), plain(t)))
        .filter(|(d, t)| *d <= reach && t.chars().any(|c| c.is_ascii_digit()) && t.chars().count() <= 12 && !t.contains('\n'))
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|x| x.1)
}

/// The symbols of the layers converted as devices: each circle (one of several drawn about the same centre) as a block named after its
/// layer, with what the layer becomes.
fn layer_symbols(layers: &[Layer], plan: &Plan) -> (Vec<Block>, HashMap<String, (String, bool, String)>) {
    let (mut symbols, mut kinds) = (Vec::new(), HashMap::new());
    for l in layers.iter().filter(|l| device_kind(&l.kind)) {
        let Some(d) = plan.layers.get(&l.name.to_lowercase()) else { continue };
        let mut circles = d.circles.clone();
        circles.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut kept: Vec<(Vec2, f64, Handle)> = Vec::new();
        for c in circles {
            if !kept.iter().any(|k| k.0.dist(c.0) <= k.1) {
                kept.push(c);
            }
        }
        symbols.extend(kept.into_iter().map(|(centre, r, handle)| Block {
            name: l.name.clone(),
            handle,
            centre,
            size: (2.0 * r, 2.0 * r),
            rotation: 0.0,
            lines: Vec::new(),
            layer: l.name.clone(),
            nested: false,
        }));
        kinds.insert(l.name.clone(), (l.kind.clone(), false, "auto".to_string()));
    }
    (symbols, kinds)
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

/// A model name has 64 characters at most: of a longer block name, the start and the end, which
/// tells the sizes apart.
fn model_name(block: &str) -> String {
    let all: Vec<char> = block.chars().filter(|c| !c.is_control()).collect();
    if all.len() <= 64 {
        return all.into_iter().collect();
    }
    all.iter().take(38).chain(['…'].iter()).chain(all.iter().skip(all.len() - 25)).collect()
}

/// What placing the blocks shares: the unit, the labels, the models already kept and the terminals made.
struct Placing<'a> {
    mm: f64,
    /// The terminals asked for: where, and whether the air comes out of them.
    outlets: &'a [(Vec2, bool)],
    labels: &'a [(Seg, String)],
    /// The powers given by the user, by block name.
    powers: &'a HashMap<String, (Option<f64>, Option<f64>)>,
    /// The library models chosen by the user, by block name.
    models: &'a HashMap<String, String>,
    saved: HashSet<String>,
    terminals: Vec<Value>,
    /// The axes of the ducts just made, where an accessory is put.
    axes: Vec<Seg>,
}

/// The cooling and heating powers of an indoor unit, kW: written in the label nearest to it within 1.5 m (« P.F : 3,4kW », « P.C : 4,2kW »;
/// a lone « 3,4 kW » is its cooling), else the cooling one read in its model's code (« FFA35 », « FXDQ20 »: tenths of a kW).
fn unit_powers(labels: &[(Seg, String)], name: &str, centre: Vec2, mm: f64) -> (Option<f64>, Option<f64>) {
    let kw = |t: &str| leading_number(t.trim_start_matches([' ', ':', '=']));
    let label = labels
        .iter()
        .map(|(at, t)| (at.a.dist(centre).min(at.b.dist(centre)), plain(t)))
        .filter(|(d, t)| *d * mm <= 1500.0 && t.to_lowercase().contains("kw"))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1.to_lowercase().replace(['\n', '\\'], " "));
    let after = |t: &str, marks: &[&str]| marks.iter().find_map(|m| kw(t.split_once(m)?.1)).filter(|k| (0.5..=200.0).contains(k));
    let (mut cooling, mut heating) = (None, None);
    if let Some(t) = &label {
        cooling = after(t, &["p.f", "pf", "froid", "cooling"]);
        heating = after(t, &["p.c", "pc", "chaud", "heating"]);
        if cooling.is_none() && heating.is_none() {
            cooling = t.find("kw").and_then(|i| {
                let before = t.get(..i)?.trim_end();
                let start = before.rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).map_or(0, |j| j + 1);
                kw(before.get(start..)?)
            });
        }
    }
    // The code of the model, in the name or in the label: letters then two or three digits (« FFA35 »).
    let code = |t: &str| {
        t.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|w| {
            let digits: String = w.chars().skip_while(char::is_ascii_alphabetic).take_while(char::is_ascii_digit).collect();
            let letters = w.chars().take_while(char::is_ascii_alphabetic).count();
            ((2..=4).contains(&letters) && (2..=3).contains(&digits.len())).then(|| digits.parse::<f64>().ok().map(|n| n / 10.0)).flatten()
        })
    };
    let cooling = cooling.or_else(|| code(&name.to_uppercase())).or_else(|| label.as_deref().and_then(|t| code(&t.to_uppercase())));
    (cooling, heating)
}

/// Where a ducted unit blows: towards its nearest supply terminal, or away from its nearest return, within 5 m, along whichever of its two axes
/// points most to it. The direction, and which axis (0: along the block).
fn ducted_supply(outlets: &[(Vec2, bool)], centre: Vec2, axes: [Vec2; 2], mm: f64) -> Option<(Vec2, usize)> {
    let (p, out) = outlets.iter().filter(|o| o.0.dist(centre) * mm <= 5000.0).min_by(|a, b| a.0.dist(centre).total_cmp(&b.0.dist(centre)))?;
    let to = *p - centre;
    let k = if dot(to, axes[0]).abs() >= dot(to, axes[1]).abs() { 0 } else { 1 };
    let sign = dot(to, axes[k]).signum() * if *out { 1.0 } else { -1.0 };
    Some((axes[k] * sign, k))
}

/// Creates the object a block stands for.
fn place(s: &mut Session, b: &Block, kind: &str, save: bool, ctx: &mut Placing) -> Result<Value> {
    let mm = ctx.mm;
    let at = json!([b.centre.x, b.centre.y]);
    let (length, width) = ((b.size.0 * mm).round(), (b.size.1 * mm).round());
    if let Some((_, air)) = TERMINALS.iter().find(|t| t.0 == kind) {
        let mut call = json!({ "at": at, "air": air, "rotation": b.rotation });
        if save {
            if ctx.saved.insert(b.name.clone()) {
                let shape = if (length - width).abs() < 0.1 * length { "squareCeiling" } else { "rectangular" };
                let mut model = json!({ "name": model_name(&b.name), "type": shape, "width": length, "depth": width });
                if let Some(neck) = b.name.to_lowercase().split_once("collet").and_then(|x| leading_number(x.1)) {
                    model["neck"] = json!(neck);
                }
                super::hvac::run_modeledit(s, &model)?;
            }
            call["model"] = json!(model_name(&b.name));
        }
        // Only a label right by the terminal is its own: further away, it is a duct's.
        let flow = near_within(ctx.labels, Seg { a: b.centre, b: b.centre }, mm, 500.0, flow_in);
        if let Some(q) = flow {
            call["flow"] = json!(q);
        }
        let made = match super::hvac::run_airterminaladd(s, &call) {
            Err(_) if call.get("flow").is_some() => {
                // No model carries this flow: the terminal is placed anyway, the flow left to the designer.
                call.as_object_mut().map(|c| c.remove("flow"));
                super::hvac::run_airterminaladd(s, &call)?
            }
            other => other?,
        };
        let handles = made["handles"].as_array().cloned().unwrap_or_default();
        ctx.terminals.extend(handles.iter().cloned());
        Ok(Value::Array(handles))
    } else if AHUS.contains(&kind) {
        let call = json!({ "at": at, "type": kind, "width": length, "depth": width, "rotation": b.rotation });
        let made = super::duct::run_ahuadd(s, &call)?;
        Ok(json!([made["handle"]]))
    } else if let Some(k) = kind.strip_prefix("control:") {
        let mut call = json!({ "at": at, "kind": k, "rotation": b.rotation });
        if let Some(tag) = symbol_tag(ctx.labels, b) {
            call["name"] = json!(tag);
        }
        let made = super::control::run_add(s, &call)?;
        Ok(made["handles"].clone())
    } else if let Some(k) = kind.strip_prefix("elec:") {
        let mut call = json!({ "at": at, "kind": k, "rotation": b.rotation });
        if let Some(tag) = symbol_tag(ctx.labels, b) {
            call["name"] = json!(tag);
        }
        let made = super::elec::run_device_add(s, &call)?;
        Ok(made["handles"].clone())
    } else if EQUIPMENT.contains(&kind) {
        // Measured on its body, not on its arrows; a ducted unit is turned to blow towards its nearest supply (or away from its nearest return).
        let (centre, (along, across)) = body(b, mm).unwrap_or((b.centre, b.size));
        let r = b.rotation.to_radians();
        let axes = [Vec2::new(r.cos(), r.sin()), Vec2::new(-r.sin(), r.cos())];
        let blows = (kind == "ducted").then(|| ducted_supply(ctx.outlets, centre, axes, mm)).flatten();
        let (length, width, rotation) = match blows {
            Some((s, k)) => {
                let (l, w) = if k == 0 { (across, along) } else { (along, across) };
                ((l * mm).round(), (w * mm).round(), s.x.atan2(-s.y).to_degrees())
            }
            None => ((along * mm).round(), (across * mm).round(), b.rotation),
        };
        let mut call = json!({ "at": [centre.x, centre.y], "kind": kind, "length": length, "width": width, "rotation": rotation });
        let (read_cooling, read_heating) = unit_powers(ctx.labels, &b.name, centre, mm);
        // What the user wrote wins over what the drawing says.
        let given = ctx.powers.get(&b.name).copied().unwrap_or_default();
        let (cooling, heating) = (given.0.or(read_cooling), given.1.or(read_heating));
        // A cassette is chosen by its power (its drawing holds its arrows and its panel, not its size).
        if kind == "cassette"
            && let Some(kw) = cooling
        {
            call.as_object_mut().map(|c| (c.remove("length"), c.remove("width")));
            call["capacity"] = json!(kw);
        }
        // A model the user chose from the library: its sizes and powers, turned as the block is.
        let chosen = ctx.models.get(&b.name);
        if let Some(m) = chosen {
            call = json!({ "at": [centre.x, centre.y], "model": m, "rotation": rotation });
        }
        let made = super::equipment::run_add(s, &call)?;
        // The powers written by the unit, else blank: the library model\'s say nothing about this one; a chosen model keeps its own.
        let (cooling, heating) = if chosen.is_some() { given } else { (cooling, heating) };
        let mut edit = json!({ "handle": made["handle"] });
        if chosen.is_none() || cooling.is_some() {
            edit["capacityKw"] = json!(cooling);
        }
        if chosen.is_none() || heating.is_some() {
            edit["heatingKw"] = json!(heating);
        }
        super::equipment::run_edit(s, &edit)?;
        if save && ctx.saved.insert(b.name.clone()) {
            super::equipment::run_model_save(s, &json!({ "handle": made["handle"], "name": model_name(&b.name) }))?;
        }
        Ok(json!([made["handle"]]))
    } else {
        // The symbol is drawn on its duct, not always to the millimetre: it goes to the nearest axis within 300 mm.
        let reach = 300.0 / mm;
        let nearest = ctx.axes.iter().map(|a| (distance(*a, b.centre), *a)).filter(|n| n.0 <= reach).min_by(|x, y| x.0.total_cmp(&y.0));
        let at = nearest.map_or(at, |(_, a)| {
            let r = a.b - a.a;
            let t = (dot(b.centre - a.a, r) / dot(r, r).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let p = a.a + r * t;
            json!([p.x, p.y])
        });
        let made = super::duct_acc::run_add(s, &json!({ "at": at, "type": kind }))?;
        Ok(json!([made["handle"]]))
    }
}

/// The reducers drawn as blocks with no duct through them: their two ends are measured on the drawing and each becomes the two runs a reducer
/// joins, CADCraft drawing the cone between them. Returns the references that were turned into runs.
fn block_reducers(
    wanted: &[(&Block, &(String, bool, String))],
    makes: &mut Vec<Make>,
    labels: &[(Seg, String)],
    mm: f64,
    warnings: &mut Vec<Value>,
) -> HashSet<Handle> {
    let mut reduced = HashSet::new();
    for (b, (kind, _, air)) in wanted {
        let reach = b.size.0.max(b.size.1) / 2.0 + 100.0 / mm;
        if kind != FITTING || makes.iter().any(|m| distance(m.axis, b.centre) <= reach) {
            continue;
        }
        let Some(mut two) = reducer_runs(b, mm) else { continue };
        let layer = Layer { name: b.layer.clone(), kind: "rect".to_string(), ask: json!({ "name": b.layer, "air": air }) };
        close_transitions(&mut two, mm);
        makes.extend(two.into_iter().map(|r| make(&layer, r, labels, mm, warnings)));
        reduced.insert(b.handle);
    }
    reduced
}

/// Around each ducted unit asked for, where its plenums are: its centre, and how far they reach (its half size, the plenum and its collar).
fn plenum_zones(wanted: &[(&Block, &(String, bool, String))], mm: f64) -> Vec<(Vec2, f64)> {
    wanted.iter().filter(|(_, (k, _, _))| k == "ducted").map(|(b, _)| (b.centre, b.size.0.max(b.size.1) / 2.0 + 300.0 / mm)).collect()
}

/// A fitting drawn as the plenum of a ducted unit (a transition against its side): CADCraft draws the unit's own.
fn on_a_plenum(zones: &[(Vec2, f64)], b: &Block) -> bool {
    zones.iter().any(|(c, r)| c.dist(b.centre) <= *r)
}

/// The terminals asked for: where, and whether the air comes out of them.
fn outlets_of(wanted: &[(&Block, &(String, bool, String))]) -> Vec<(Vec2, bool)> {
    wanted
        .iter()
        .filter_map(|(b, (k, _, _))| match k.as_str() {
            "supplyTerminal" => Some((b.centre, true)),
            "extractTerminal" => Some((b.centre, false)),
            _ => None,
        })
        .collect()
}

/// Where the references on duct layers are of which nothing was made.
fn blocks_left(plan: &Plan, placed: &HashSet<Handle>, wanted: &[(&Block, &(String, bool, String))]) -> Vec<Vec2> {
    let used = |b: &Block| placed.contains(&b.handle) || plan.opened.iter().any(|(h, _)| *h == b.handle) || wanted.iter().any(|(w, _)| w.handle == b.handle);
    plan.blocks.iter().filter(|b| !b.nested && duct_layer(&b.layer) && !used(b)).map(|b| b.centre).collect()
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
    lines.iter().filter(|l| !in_footprint(&made, mm, l.a, l.b) && !in_block(l)).map(|l| (l.a + l.b) * 0.5).collect()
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
    let texts: Vec<&(Seg, String)> = plan.labels.iter().filter(|(_, t)| flow_in(t).is_some() || diameter_in(t).is_some_and(|d| d >= 80.0) || sides_in(t).is_some()).collect();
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
    let plan = read(s, known.map_or(HvacUnits::of(s.doc()?).mm_per_unit, |u| u.1))?;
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
    let only = picked_blocks(p);
    let (symbols, symbol_kinds) = layer_symbols(&layers, &plan);
    let wanted: Vec<(&Block, &(String, bool, String))> = plan
        .blocks
        .iter()
        .filter(|b| only.get(&b.name).is_none_or(|h| h.contains(&b.handle)))
        .filter_map(|b| Some((b, blocks.get(&b.name)?)))
        .chain(symbols.iter().filter_map(|b| Some((b, symbol_kinds.get(&b.name)?))))
        .collect();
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
    let edits: HashMap<String, &Value> =
        p.get("edits").and_then(Value::as_array).into_iter().flatten().filter_map(|e| Some((str_param(e, "key")?.to_string(), e))).collect();
    let mut problems_edit = Vec::new();
    let mut partial: HashSet<String> = HashSet::new();
    makes.retain_mut(|m| {
        let Some(e) = edits.get(&key_of(m.axis)) else { return true };
        if bool_or(e, "skip", false) {
            partial.insert(m.layer.to_lowercase());
            return false;
        }
        if let Err(x) = apply_edit(m, e) {
            problems_edit.push(format!("{}: {x}", m.size));
        }
        true
    });
    settle_pipes(&mut makes, &layers, mm);
    // (what, size) → number of runs and length in metres.
    let mut totals: BTreeMap<(&str, &str), (usize, f64)> = BTreeMap::new();
    for m in &makes {
        let t = totals.entry((&m.kind, &m.size)).or_default();
        *t = (t.0 + 1, t.1 + m.length);
    }
    let (mut handles, mut problems): (Vec<Value>, Vec<String>) = (Vec::new(), too_big.into_iter().chain(problems_edit).collect());
    let outlets = outlets_of(&wanted);
    let (powers, models) = (asked_powers(p), asked_models(p));
    let mut placed: HashSet<Handle> = HashSet::new();
    let mut ctx = Placing { mm, outlets: &outlets, labels: &plan.labels, powers: &powers, models: &models, saved: HashSet::new(), terminals: Vec::new(), axes: Vec::new() };
    if !preview && !(makes.is_empty() && wanted.is_empty() && cables.is_empty()) {
        // The rest of the HVAC tools reads the unit of the drawing: it must be the real one.
        if mm != declared {
            s.doc_mut()?.header.set_i64("INSUNITS", insunits);
        }
        let (made_cables, cable_problems) = make_cables(s, &cables, mm);
        handles.extend(made_cables);
        problems.extend(cable_problems);
        let mut refuse = |what: &str, e: crate::EngineError| {
            if problems.len() < MAX_PROBLEMS {
                problems.push(format!("{what}: {e}"));
            }
        };
        let mut ducts: Vec<(Seg, Vec<Value>)> = Vec::new();
        let mut runs = super::duct::Runs::of(s.doc()?);
        // What was really drawn: the footprints of the runs, and the block names placed.
        let mut done: Vec<(Seg, f64)> = Vec::new();
        for m in &makes {
            let made = if PIPES.contains(&m.kind.as_str()) { super::pipe::pipeadd_unnamed(s, &m.call) } else { super::duct::ductadd_among(s, &m.call, &mut runs) };
            match made {
                Ok(v) => {
                    let new = v["handles"].as_array().cloned().unwrap_or_default();
                    done.push((m.axis, if PIPES.contains(&m.kind.as_str()) { 0.0 } else { m.d }));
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
        for (b, (kind, save, air)) in &wanted {
            if reduced.contains(&b.handle) {
                placed.insert(b.handle);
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
                        placed.insert(b.handle);
                    }
                } else if replaced {
                    placed.insert(b.handle);
                }
                continue;
            }
            match place(s, b, kind_here(&plan, b, kind), *save, &mut ctx) {
                Ok(v) => {
                    placed.insert(b.handle);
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
        show_made(s, &handles)?;
        if bool_or(p, "hide", false) {
            let off: Vec<String> = layers
                .iter()
                .filter(|l| {
                    !partial.contains(&l.name.to_lowercase()) && (device_kind(&l.kind) || cable_kind(&l.kind) || makes.iter().any(|m| m.layer.eq_ignore_ascii_case(&l.name)))
                })
                .map(|l| l.name.clone())
                .collect();
            // The drawing of each symbol made a device (its letters, its number in a box beside it): within five radii of its circle.
            let spots: Vec<(String, Vec2, f64)> =
                symbols.iter().filter(|b| placed.contains(&b.handle)).map(|b| (b.layer.to_lowercase(), b.centre, 2.5 * b.size.0)).collect();
            // A duct drawn as a block is set aside once the runs made cover all its lines.
            placed.extend(plan.opened.iter().filter(|(_, l)| l.iter().all(|l| in_footprint(&done, mm, l.a, l.b))).map(|(h, _)| *h));
            hide_sources(s, &layers, &done, &placed, &spots, &off, mm)?;
        }
    }

    let mut names: BTreeMap<&str, usize> = BTreeMap::new();
    for b in &plan.blocks {
        *names.entry(&b.name).or_default() += 1;
    }
    // Layers are matched whatever their case: report them as the drawing writes them.
    let found: serde_json::Map<String, Value> =
        s.doc()?.layers.iter().filter_map(|l| Some((l.name.clone(), json!(found.get(&l.name.to_lowercase())?)))).collect();
    // The air most of a layer's runs seem to carry.
    let guesses = air_guesses(&makes, &plan.blocks, &plan.labels, mm);
    let mut votes: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (m, g) in makes.iter().zip(&guesses) {
        *votes.entry((m.layer.as_str(), *g)).or_default() += 1;
    }
    let layer_air: serde_json::Map<String, Value> = votes
        .iter()
        .filter(|((_, a), _)| *a != "auto")
        .fold(BTreeMap::<&str, (&str, usize)>::new(), |mut best, ((l, a), n)| {
            if best.get(l).is_none_or(|b| b.1 < *n) {
                best.insert(l, (a, *n));
            }
            best
        })
        .into_iter()
        .map(|(l, (a, _))| (l.to_string(), json!(a)))
        .collect();
    // A layer with no run read yet still says something by its name.
    let mut layer_air = layer_air;
    for name in found.keys() {
        if !layer_air.contains_key(name) && guess_air(name) != "auto" {
            layer_air.insert(name.clone(), json!(guess_air(name)));
        }
    }
    let blocks_left = blocks_left(&plan, &placed, &wanted);
    Ok(json!({
        "unit": unit,
        "runs": totals.iter().map(|((kind, size), (n, m))| json!({ "as": kind, "size": size, "count": n, "length": m })).collect::<Vec<_>>(),
        "found": found,
        "labelled": if preview { labelled(&plan, mm) } else { 0 },
        "layerAir": layer_air,
        "layerSymbols": plan.layers.iter().filter(|(_, d)| !d.circles.is_empty()).map(|(n, d)| (n.clone(), json!(d.circles.len()))).collect::<serde_json::Map<_, _>>(),
        "layerKind": s.doc()?.layers.iter().map(|l| (l.name.clone(), json!(guess_layer(&l.name)))).filter(|(_, k)| k != "auto").collect::<serde_json::Map<_, _>>(),
        "blocks": names.iter().map(|(name, n)| json!({ "name": name, "count": n, "guess": plan.guesses.get(*name).copied().unwrap_or_else(|| guess(name)), "air": guess_air(name),
            "fromLayer": guess(name) == "ignore" && plan.guesses.get(*name).is_some_and(|g| g.ends_with("Terminal")),
            "nested": plan.blocks.iter().filter(|b| b.name == **name).all(|b| b.nested) })).collect::<Vec<_>>(),
        "objects": wanted.len() + cable_lines(&cables),
        "list": makes.iter().zip(&guesses).take(MAX_LIST).map(|(m, guess)| {
            let (a, b) = (m.axis.a, m.axis.b);
            json!({
                "key": key_of(m.axis), "layer": m.layer, "as": m.kind, "found": m.found, "size": m.size, "a": [a.x, a.y], "b": [b.x, b.y], "length": m.length,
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
