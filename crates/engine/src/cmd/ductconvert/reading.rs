//! The plan as it is drawn: the lines, the blocks and the texts of its layers, block references within blocks included.

use super::lines::dot;
use super::words::axis_layer;
use super::words::base_name;
use super::words::duct_layer;
use super::words::guess;
use super::words::guess_air;
use super::words::text_span;
use super::{Block, Plan, Run, Seg};
use crate::Result;
use crate::Session;
use cadcraft_doc::EntityKind;
use cadcraft_doc::HAlign;
use cadcraft_doc::Handle;
use cadcraft_geom::Mat3;
use cadcraft_geom::Vec2;
use std::collections::HashMap;
use std::collections::HashSet;

/// Where a reference puts the drawing of its block, from the frame it is drawn in (`outer`: the drawing's, or the block holding it).
pub(super) fn placing(d: &cadcraft_doc::Drawing, i: &cadcraft_doc::Insert, outer: Mat3) -> Mat3 {
    let base = d.block(&i.block).map_or(Vec2::ZERO, |b| b.base.xy());
    outer.then_before(i.transform(base))
}

/// The straight lines of a block's definition where `m` puts them.
pub(super) fn block_lines(d: &cadcraft_doc::Drawing, block: &str, m: Mat3) -> Vec<Seg> {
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

/// The straight sides of a polyline, where `m` puts them; a thick one (a constant width) on a duct layer gives its two edges instead, the
/// two lines a duct of that width is read from. Returns the number of arcs left out.
pub(super) fn polyline_lines(p: &cadcraft_doc::LwPolyline, m: Mat3, thick: bool, out: &mut Vec<Seg>) -> usize {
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
pub(super) const MAX_NESTED: usize = 200_000;

/// What is read inside the references whose name says nothing.
pub(super) struct Nested<'a> {
    pub(super) d: &'a cadcraft_doc::Drawing,
    pub(super) hidden: &'a HashSet<String>,
    /// How many objects may still be read.
    pub(super) budget: usize,
    /// Millimetres per drawing unit, as well as it is known before the plan is read.
    pub(super) mm: f64,
    /// The drawing of the unit: the lines not on a duct layer.
    pub(super) body: Vec<Seg>,
    /// The lines given to duct layers.
    pub(super) ducts: Vec<Seg>,
    /// The texts: those of a reference that holds ducts say what they are.
    pub(super) labels: Vec<(Seg, String)>,
}

impl Nested<'_> {
    /// What a reference whose name says nothing holds, where `m` puts it: the blocks whose name says something become blocks of the plan (`top`
    /// is the reference drawn in the drawing, set aside when they are converted), the lines on duct layers join their layer (a straight duct or a
    /// flexible one drawn as an anonymous block), the others are the drawing of the unit. Those whose name says nothing are opened in turn.
    pub(super) fn read(&mut self, plan: &mut Plan, block: &str, m: Mat3, (top, layer): (Handle, &str), depth: u8) {
        let d = self.d;
        let Some(def) = d.block(block) else { return };
        for e in def.entities.iter() {
            if self.budget == 0 {
                return;
            }
            self.budget -= 1;
            // An object on layer 0 takes the layer of its reference.
            let on = if e.common.layer == "0" { layer } else { e.common.layer.as_str() };
            if !e.common.visible || self.hidden.contains(&on.to_lowercase()) {
                continue;
            }
            let put = |(at, t): (Seg, String)| (Seg { a: m.apply(at.a), b: m.apply(at.b) }, t);
            self.labels.extend(label_of(&e.kind).map(put));
            match &e.kind {
                EntityKind::Insert(i) => {
                    self.labels.extend(i.attribs.iter().filter(|a| !a.invisible).map(|a| put(text_label(&a.text))));
                    let name = base_name(&i.block);
                    if guess(&name) != "ignore" || super::super::ductmute::is_terminal(d, e, on, self.mm) {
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
                    } else {
                        plan.inner.entry(on.to_lowercase()).or_default().push((top, seg));
                        if self.body.len() < 2000 && !axis_layer(on) {
                            self.body.push(seg);
                        }
                    }
                }
                EntityKind::LwPolyline(p) => {
                    if duct_layer(on) {
                        let drawn = plan.layers.entry(on.to_lowercase()).or_default();
                        let from = drawn.lines.len();
                        drawn.skipped += polyline_lines(p, m, true, &mut drawn.lines);
                        self.ducts.extend(drawn.lines.get(from..).unwrap_or_default().iter().copied());
                    } else {
                        let mut sides = Vec::new();
                        polyline_lines(p, m, false, &mut sides);
                        plan.inner.entry(on.to_lowercase()).or_default().extend(sides.iter().map(|l| (top, *l)));
                        if self.body.len() < 2000 && !axis_layer(on) {
                            self.body.extend(sides);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The box around `points` along the axes turned by `r` (radians): its centre and its sides along and across.
pub(super) fn turned_box(points: impl Iterator<Item = Vec2> + Clone, r: f64) -> (Vec2, (f64, f64)) {
    let (u, v) = (Vec2::new(r.cos(), r.sin()), Vec2::new(-r.sin(), r.cos()));
    let span = |a: Vec2| points.clone().map(|c| dot(c, a)).fold((f64::MAX, f64::MIN), |s, t| (s.0.min(t), s.1.max(t)));
    let (su, sv) = (span(u), span(v));
    (u * ((su.0 + su.1) / 2.0) + v * ((sv.0 + sv.1) / 2.0), (su.1 - su.0, sv.1 - sv.0))
}

/// The box of the drawing of `block` where `m` puts it, along the axes turned by `r`: measured in the block's own frame, not on a box square to
/// the drawing, which is larger than what is turned in it.
fn own_box(d: &cadcraft_doc::Drawing, block: &str, m: Mat3, r: f64) -> Option<(Vec2, (f64, f64))> {
    let b = d.block(block)?.entities.iter().fold(cadcraft_geom::Bounds2::EMPTY, |all, e| all.union(&cadcraft_doc::entity_bounds(d, e, 0)));
    (!b.is_empty()).then(|| turned_box(b.corners().iter().map(|c| m.apply(*c)), r))
}

/// A block drawn inside another, where the reference holding it puts it: its box turned with it, its lines, the air its layer says.
pub(super) fn nested_block(
    d: &cadcraft_doc::Drawing,
    e: &cadcraft_doc::Entity,
    i: &cadcraft_doc::Insert,
    outer: Mat3,
    (top, layer): (Handle, &str),
    name: String,
) -> Option<Block> {
    let x = outer.apply_vec(Vec2::new(i.rotation.cos(), i.rotation.sin()));
    let r = x.y.atan2(x.x);
    let (centre, size) = own_box(d, &i.block, placing(d, i, outer), r)?;
    (centre.is_finite() && size.0 > 0.0 && size.1 > 0.0).then(|| Block {
        name,
        handle: top,
        centre,
        size,
        rotation: r.to_degrees(),
        lines: block_lines(d, &i.block, placing(d, i, outer)),
        layer: layer.to_string(),
        nested: Some(e.handle),
    })
}

/// The two runs a reducer drawn as a block stands for, from its slanted sides: the wide and the narrow one,
/// each along its half of the block. `None` when the block has no slanted sides (it is not a taper).
pub(super) fn reducer_runs(b: &Block, mm: f64) -> Option<[Run; 2]> {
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

/// What the reference `b` becomes, its name being asked to become `kind`: a name that says nothing can be on the supply layer here and on the
/// return layer there, and each reference then has the air of its own layer, unless another kind than the one read was chosen.
pub(super) fn kind_here<'a>(plan: &Plan, b: &Block, kind: &'a str) -> &'a str {
    let named = guess(&b.name);
    let read = plan.guesses.get(&b.name).copied().unwrap_or(named) == kind && kind.ends_with("Terminal");
    if read && b.nested.is_some() {
        return nested_kind(b);
    }
    super::super::ductmute::terminal_of_layer(&b.layer).filter(|_| read && named == "ignore").unwrap_or(kind)
}

/// Whether the block holds, at any depth, one whose name says what it is. `known` keeps the answer of each block at each depth: many hold the same ones.
pub(super) fn holds_named(d: &cadcraft_doc::Drawing, block: &str, depth: u8, known: &mut HashMap<(String, u8), bool>) -> bool {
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
pub(super) fn text_label(t: &cadcraft_doc::Text) -> (Seg, String) {
    let start = match t.halign {
        HAlign::Center | HAlign::Middle => 0.5,
        HAlign::Right => 1.0,
        _ => 0.0,
    };
    let at = if start > 0.0 { t.align_pt.unwrap_or(t.insert).xy() } else { t.insert.xy() };
    (text_span(at, t.rotation, t.height, &t.value, 0.0, start), t.value.clone())
}

pub(super) fn label_of(k: &EntityKind) -> Option<(Seg, String)> {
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

pub(super) fn read(s: &Session, mm: f64) -> Result<Plan> {
    let d = s.doc()?;
    let mut plan =
        Plan { layers: HashMap::new(), blocks: Vec::new(), guesses: HashMap::new(), opened: Vec::new(), inner: HashMap::new(), labels: Vec::new() };
    // A layer that is off or frozen is not part of the plan being read (often what CADCraft already drew).
    let hidden: HashSet<String> = d.layers.iter().filter(|l| !l.on || l.frozen).map(|l| l.name.to_lowercase()).collect();
    let mut known = HashMap::new();
    let mut nested = Nested { d, hidden: &hidden, budget: MAX_NESTED, mm, body: Vec::new(), ducts: Vec::new(), labels: Vec::new() };
    for e in d.model.iter() {
        // (Nor is what CADCraft made: there is nothing to convert in it.)
        // (Nor what is hidden: the lines a first conversion made ducts of.)
        if !e.common.visible || hidden.contains(&e.common.layer.to_lowercase()) || super::super::planelements::made_here(e) {
            continue;
        }
        plan.labels.extend(label_of(&e.kind));
        if let EntityKind::Insert(i) = &e.kind {
            plan.labels.extend(i.attribs.iter().filter(|a| !a.invisible).map(|a| text_label(&a.text)));
            // A label drawn as a block (the size of a pipe, the flow of a duct).
            if super::super::ductmute::is_tag(d, &i.block) {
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
                // The box is square to the drawing: it gives the sides of a block turned by quarters only; any other is measured on its own axes.
                let quarters = i.rotation / std::f64::consts::FRAC_PI_2;
                let square = (quarters - quarters.round()).abs() < 0.02;
                let across = square && (quarters.round() as i64).rem_euclid(2) == 1;
                let name = base_name(&i.block);
                let m = placing(d, i, Mat3::IDENTITY);
                let measured = if square { None } else { own_box(d, &i.block, m, i.rotation) };
                let (centre, size) = measured.unwrap_or(((b.min + b.max) * 0.5, if across { (h, w) } else { (w, h) }));
                let mut block = Block {
                    name: name.clone(),
                    handle: e.handle,
                    centre,
                    size,
                    rotation: i.rotation.to_degrees(),
                    lines: block_lines(d, &i.block, m),
                    layer: e.common.layer.clone(),
                    nested: None,
                };
                let mute = guess(&name) == "ignore";
                if mute && super::super::ductmute::is_terminal(d, e, &e.common.layer, mm) && !holds_named(d, &i.block, 0, &mut known) {
                    plan.guesses.insert(name.clone(), nested_kind(&block));
                } else if mute {
                    let from = plan.blocks.len();
                    nested.body.clear();
                    nested.labels.clear();
                    nested.read(&mut plan, &i.block, m, (e.handle, &e.common.layer), 0);
                    let x = m.apply_vec(Vec2::new(1.0, 0.0));
                    assembly(&mut plan, from, &mut block, std::mem::take(&mut nested.body), x.y.atan2(x.x));
                    if !nested.ducts.is_empty() {
                        // (a label drawn as a block was read above)
                        if !super::super::ductmute::is_tag(d, &i.block) {
                            plan.labels.append(&mut nested.labels);
                        }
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
pub(super) fn nested_kind(b: &Block) -> &'static str {
    let kind = guess(&b.name);
    // Read as a terminal though its name says nothing: its layer said so.
    if kind == "ignore" {
        return super::super::ductmute::terminal_of_layer(&b.layer).unwrap_or(kind);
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
pub(super) fn assembly(plan: &mut Plan, from: usize, block: &mut Block, body: Vec<Seg>, turned: f64) {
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
