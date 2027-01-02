//! The blocks of a plan put as units, terminals and accessories.

use super::lines::close_transitions;
use super::lines::distance;
use super::lines::dot;
use super::reading::block_lines;
use super::reading::reducer_runs;
use super::words::duct_layer;
use super::words::flow_in;
use super::words::leading_number;
use super::words::near_within;
use super::words::plain;
use super::{AHUS, Block, EQUIPMENT, FITTING, Layer, Make, Plan, Seg, TERMINALS, TRANSFER, device_kind, make};
use crate::Result;
use crate::Session;
use cadcraft_doc::Handle;
use cadcraft_geom::Mat3;
use cadcraft_geom::Vec2;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;

/// The body of a unit drawn as a block: the largest closed rectangle of its drawing, square to the block (its arrows, its flaps and its box of
/// terminals left out). Its centre, and its sides along and across the block's axis.
pub(super) fn body(b: &Block, mm: f64) -> Option<(Vec2, (f64, f64))> {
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
pub(in crate::cmd) fn has_body(d: &cadcraft_doc::Drawing, block: &str, all: &cadcraft_doc::geom::Bounds2, mm: f64) -> bool {
    let b = Block {
        name: String::new(),
        handle: Handle(0),
        centre: all.center(),
        size: (all.max.x - all.min.x, all.max.y - all.min.y),
        rotation: 0.0,
        lines: block_lines(d, block, Mat3::IDENTITY),
        layer: String::new(),
        nested: None,
    };
    body(&b, mm).is_some()
}

/// The number written by a device's symbol (« 004 » in a box beside « TH »): the nearest short text with a digit, within five radii.
pub(super) fn symbol_tag(labels: &[(Seg, String)], b: &Block) -> Option<String> {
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
pub(super) fn layer_symbols(layers: &[Layer], plan: &Plan) -> (Vec<Block>, HashMap<String, (String, bool, String)>) {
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
            nested: None,
        }));
        kinds.insert(l.name.clone(), (l.kind.clone(), false, "auto".to_string()));
    }
    (symbols, kinds)
}

/// A model name has 64 characters at most: of a longer block name, the start and the end, which
/// tells the sizes apart.
pub(super) fn model_name(block: &str) -> String {
    let all: Vec<char> = block.chars().filter(|c| !c.is_control()).collect();
    if all.len() <= 64 {
        return all.into_iter().collect();
    }
    all.iter().take(38).chain(['…'].iter()).chain(all.iter().skip(all.len() - 25)).collect()
}

/// What placing the blocks shares: the unit, the labels, the models already kept and the terminals made.
pub(super) struct Placing<'a> {
    pub(super) mm: f64,
    /// The terminals asked for: where, and whether the air comes out of them.
    pub(super) outlets: &'a [(Vec2, bool)],
    pub(super) labels: &'a [(Seg, String)],
    /// The powers given by the user, by block name.
    pub(super) powers: &'a HashMap<String, (Option<f64>, Option<f64>)>,
    /// The library models chosen by the user, by block name.
    pub(super) models: &'a HashMap<String, String>,
    pub(super) saved: HashSet<String>,
    pub(super) terminals: Vec<Value>,
    /// The axes of the ducts just made, where an accessory is put.
    pub(super) axes: Vec<Seg>,
    /// What could not be done of an object that was made all the same.
    pub(super) notes: Vec<String>,
}

/// The cooling and heating powers of an indoor unit, kW: written in the label nearest to it within 1.5 m (« P.F : 3,4kW », « P.C : 4,2kW »;
/// a lone « 3,4 kW » is its cooling), else the cooling one read in its model's code (« FFA35 », « FXDQ20 »: tenths of a kW).
pub(super) fn unit_powers(labels: &[(Seg, String)], name: &str, centre: Vec2, mm: f64) -> (Option<f64>, Option<f64>) {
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
pub(super) fn ducted_supply(outlets: &[(Vec2, bool)], centre: Vec2, axes: [Vec2; 2], mm: f64) -> Option<(Vec2, usize)> {
    let (p, out) = outlets.iter().filter(|o| o.0.dist(centre) * mm <= 5000.0).min_by(|a, b| a.0.dist(centre).total_cmp(&b.0.dist(centre)))?;
    let to = *p - centre;
    let k = if dot(to, axes[0]).abs() >= dot(to, axes[1]).abs() { 0 } else { 1 };
    let sign = dot(to, axes[k]).signum() * if *out { 1.0 } else { -1.0 };
    Some((axes[k] * sign, k))
}

/// Creates the object a block stands for.
pub(super) fn place(s: &mut Session, b: &Block, kind: &str, save: bool, ctx: &mut Placing) -> Result<Value> {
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
                super::super::hvac::run_modeledit(s, &model)?;
            }
            call["model"] = json!(model_name(&b.name));
        }
        // Only a label right by the terminal is its own: further away, it is a duct's.
        let flow = near_within(ctx.labels, Seg { a: b.centre, b: b.centre }, mm, 500.0, flow_in);
        if let Some(q) = flow {
            call["flow"] = json!(q);
        }
        let made = match super::super::hvac::run_airterminaladd(s, &call) {
            Err(_) if call.get("flow").is_some() => {
                // No model carries this flow: the terminal is placed anyway, the flow left to the designer.
                call.as_object_mut().map(|c| c.remove("flow"));
                super::super::hvac::run_airterminaladd(s, &call)?
            }
            other => other?,
        };
        let handles = made["handles"].as_array().cloned().unwrap_or_default();
        ctx.terminals.extend(handles.iter().cloned());
        Ok(Value::Array(handles))
    } else if kind == TRANSFER {
        // The nearest in width: its name says the size of the plan's when none fits.
        let made = super::super::hvac::run_airterminaladd(
            s,
            &json!({ "at": at, "type": "transfer", "flow": near_within(ctx.labels, Seg { a: b.centre, b: b.centre }, mm, 500.0, flow_in), "rotation": b.rotation }),
        )?;
        Ok(made["handles"].clone())
    } else if AHUS.contains(&kind) {
        let call = json!({ "at": at, "type": kind, "width": length, "depth": width, "rotation": b.rotation });
        let made = super::super::duct::run_ahuadd(s, &call)?;
        Ok(json!([made["handle"]]))
    } else if let Some(k) = kind.strip_prefix("control:") {
        let mut call = json!({ "at": at, "kind": k, "rotation": b.rotation });
        if let Some(tag) = symbol_tag(ctx.labels, b) {
            call["name"] = json!(tag);
        }
        let made = super::super::control::run_add(s, &call)?;
        Ok(made["handles"].clone())
    } else if let Some(k) = kind.strip_prefix("elec:") {
        let mut call = json!({ "at": at, "kind": k, "rotation": b.rotation });
        if let Some(tag) = symbol_tag(ctx.labels, b) {
            call["name"] = json!(tag);
        }
        let made = super::super::elec::run_device_add(s, &call)?;
        Ok(made["handles"].clone())
    } else if EQUIPMENT.contains(&kind) {
        let (kind, water) = kind.strip_suffix(":water").map_or((kind, false), |k| (k, true));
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
        let made = super::super::equipment::run_add(s, &call)?;
        // The powers written by the unit, else blank: the library model\'s say nothing about this one; a chosen model keeps its own.
        let (cooling, heating) = if chosen.is_some() { given } else { (cooling, heating) };
        let mut edit = json!({ "handle": made["handle"] });
        if chosen.is_none() || cooling.is_some() {
            edit["capacityKw"] = json!(cooling);
        }
        if chosen.is_none() || heating.is_some() {
            edit["heatingKw"] = json!(heating);
        }
        if water && chosen.is_none() {
            edit["pipes"] = json!(if b.name.to_lowercase().contains("4 tubes") { 4 } else { 2 });
        }
        // The unit is there: what is refused of it is told, and it stays listed.
        if let Err(e) = super::super::equipment::run_edit(s, &edit) {
            ctx.notes.push(format!("{}: {e}", b.name));
        }
        if save
            && ctx.saved.insert(b.name.clone())
            && let Err(e) = super::super::equipment::run_model_save(s, &json!({ "handle": made["handle"], "name": model_name(&b.name) }))
        {
            ctx.notes.push(format!("{}: {e}", b.name));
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
        let made = super::super::duct_acc::run_add(s, &json!({ "at": at, "type": kind }))?;
        Ok(json!([made["handle"]]))
    }
}

/// The reducers drawn as blocks with no duct through them: their two ends are measured on the drawing and each becomes the two runs a reducer
/// joins, CADCraft drawing the cone between them. Returns those turned into runs, by their place in `wanted`, each with the axes of its two runs.
pub(super) fn block_reducers(
    wanted: &[(&Block, &(String, bool, String))],
    makes: &mut Vec<Make>,
    labels: &[(Seg, String)],
    mm: f64,
    warnings: &mut Vec<Value>,
) -> HashMap<usize, [Seg; 2]> {
    let mut reduced = HashMap::new();
    for (k, (b, (kind, _, air))) in wanted.iter().enumerate() {
        let reach = b.size.0.max(b.size.1) / 2.0 + 100.0 / mm;
        if kind != FITTING || makes.iter().any(|m| distance(m.axis, b.centre) <= reach) {
            continue;
        }
        let Some(mut two) = reducer_runs(b, mm) else { continue };
        let layer = Layer { name: b.layer.clone(), kind: "rect".to_string(), ask: json!({ "name": b.layer, "air": air }) };
        close_transitions(&mut two, mm);
        reduced.insert(k, two.map(|r| r.axis));
        makes.extend(two.into_iter().map(|r| make(&layer, r, labels, mm, warnings)));
    }
    reduced
}

/// Around each ducted unit asked for, where its plenums are: its centre, and how far they reach (its half size, the plenum and its collar).
pub(super) fn plenum_zones(wanted: &[(&Block, &(String, bool, String))], mm: f64) -> Vec<(Vec2, f64)> {
    wanted.iter().filter(|(_, (k, _, _))| k.starts_with("ducted")).map(|(b, _)| (b.centre, b.size.0.max(b.size.1) / 2.0 + 300.0 / mm)).collect()
}

/// A fitting drawn as the plenum of a ducted unit (a transition against its side): CADCraft draws the unit's own.
pub(super) fn on_a_plenum(zones: &[(Vec2, f64)], b: &Block) -> bool {
    zones.iter().any(|(c, r)| c.dist(b.centre) <= *r)
}

/// The terminals asked for: where, and whether the air comes out of them.
pub(super) fn outlets_of(wanted: &[(&Block, &(String, bool, String))]) -> Vec<(Vec2, bool)> {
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
pub(super) fn blocks_left(plan: &Plan, placed: &HashSet<Handle>, wanted: &[(&Block, &(String, bool, String))]) -> Vec<Vec2> {
    let used =
        |b: &Block| placed.contains(&b.handle) || plan.opened.iter().any(|(h, _)| *h == b.handle) || wanted.iter().any(|(w, _)| w.handle == b.handle);
    plan.blocks.iter().filter(|b| b.nested.is_none() && duct_layer(&b.layer) && !used(b)).map(|b| b.centre).collect()
}
