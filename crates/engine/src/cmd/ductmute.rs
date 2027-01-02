//! Blocks whose name says nothing on the layers of a ventilation plan: a terminal known by its layer, its size and its outline, a label drawn as
//! a block. What fits neither is left, and said.

use cadcraft_doc::geom::Bounds2 as Bounds;
use cadcraft_doc::{Drawing, Entity, EntityKind, entity_bounds};

use super::ductconvert::{guess, guess_air, guess_layer, has_body};

/// The sides a terminal can have with its arrows, mm.
const TERMINAL_MM: std::ops::RangeInclusive<f64> = 100.0..=1400.0;
/// A longer block is a piece of duct as well as a grille: it is not decided.
const LONGEST: f64 = 1.5;
/// A label drawn as a block holds a text and at most this many objects (its box, its leader).
const TAG_OBJECTS: usize = 6;

/// The terminal a layer says its blocks are: that of its air (« Reprise »), or of its name (« Diffuseurs »).
pub(super) fn terminal_of_layer(layer: &str) -> Option<&'static str> {
    if guess_layer(layer) != "auto" {
        return None;
    }
    match guess_air(layer) {
        "supply" => Some("supplyTerminal"),
        "extract" => Some("extractTerminal"),
        "fresh" => Some("freshTerminal"),
        "exhaust" => Some("exhaustTerminal"),
        _ => Some(guess(layer)).filter(|k| k.ends_with("Terminal")),
    }
}

/// Whether the reference `e` on `layer`, whose name says nothing, is a terminal: a layer that says so, the size of one, and a drawing with an
/// outline all around or a body drawn as four lines, which a piece of duct or an elbow has not. Four lines are not enough in an anonymous block: a
/// short piece of duct exported with its ends is one.
pub(super) fn is_terminal(d: &Drawing, e: &Entity, layer: &str, mm: f64) -> bool {
    let EntityKind::Insert(i) = &e.kind else { return false };
    if terminal_of_layer(layer).is_none() {
        return false;
    }
    let Some(b) = d.block(&i.block) else { return false };
    let mut all = Bounds::EMPTY;
    for x in b.entities.iter().filter(|x| !is_text(x)) {
        all = all.union(&entity_bounds(d, x, 0));
    }
    if all.is_empty() {
        return false;
    }
    let (w, h) = ((all.max.x - all.min.x) * i.scale.x.abs() * mm, (all.max.y - all.min.y) * i.scale.y.abs() * mm);
    TERMINAL_MM.contains(&w)
        && TERMINAL_MM.contains(&h)
        && w.max(h) <= LONGEST * w.min(h)
        && (framed(d, &i.block, &all, 0) || !i.block.starts_with('*') && has_body(d, &i.block, &all, mm))
}

fn is_text(e: &Entity) -> bool {
    matches!(e.kind, EntityKind::Text(_) | EntityKind::MText(_))
}

/// Whether the block has a closed outline or a circle as big as `all`, itself or in a block it holds.
fn framed(d: &Drawing, block: &str, all: &Bounds, depth: u8) -> bool {
    let Some(b) = d.block(block) else { return false };
    let (w, h) = (all.max.x - all.min.x, all.max.y - all.min.y);
    b.entities.iter().any(|e| {
        let big = || {
            let x = entity_bounds(d, e, 0);
            !x.is_empty() && x.max.x - x.min.x >= 0.8 * w && x.max.y - x.min.y >= 0.8 * h
        };
        match &e.kind {
            EntityKind::LwPolyline(p) => p.closed && p.vertices.len() > 3 && big(),
            EntityKind::Circle(_) => big(),
            EntityKind::Insert(i) if depth < 3 && big() => {
                let mut own = Bounds::EMPTY;
                for x in d.block(&i.block).into_iter().flat_map(|b| b.entities.iter()).filter(|x| !is_text(x)) {
                    own = own.union(&entity_bounds(d, x, 0));
                }
                !own.is_empty() && framed(d, &i.block, &own, depth + 1)
            }
            _ => false,
        }
    })
}

/// Whether a block is a label: a text, with little around it.
pub(super) fn is_tag(d: &Drawing, block: &str) -> bool {
    let Some(b) = d.block(block) else { return false };
    b.entities.len() <= TAG_OBJECTS && b.entities.iter().any(|e| is_text(e))
}
