//! The elements of a plan exported from a building model: each wall, slab or beam is one block, of a name of its own, placed once on the layer
//! of its kind. The steps of PLANCONVERT read objects, not blocks: for the time of the conversion each such block is replaced by the objects
//! it holds, where they are, turned or mirrored as it is; afterwards the block comes back as it was.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use cadcraft_doc::{Drawing, Entity, EntityKind, Handle, Space};
use cadcraft_geom::Vec2;

use crate::{Result, Session};

/// The roles whose objects are read inside the blocks of their layer.
pub(super) const ELEMENTS: &[&str] = &["wall", "slab", "ceiling", "roof", "beam", "rail"];
/// A beam or a railing drawn as its outline is at most this wide, mm, and at least twice as long.
const WIDEST_MM: f64 = 1000.0;

/// Whether `e` is an object CADCraft made (a wall, a door…): a block too, but nothing to convert.
pub(super) fn made_here(e: &Entity) -> bool {
    e.common.xdata.iter().any(|t| t.code == 1001 && t.value.starts_with("CADCRAFT_"))
}

/// The axis of what is drawn by `lines` when it is a long narrow outline (a beam seen from above): the middle of its box, along its longest
/// line.
pub(super) fn axis(lines: &[Vec<Vec2>], mm: f64) -> Option<[Vec2; 2]> {
    let (a, b) = lines.iter().flat_map(|l| l.windows(2)).map(|w| (w[0], w[1])).max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1)))?;
    let along = (b - a).normalized();
    if along == Vec2::ZERO {
        return None;
    }
    let across = Vec2::new(-along.y, along.x);
    let span =
        |dir: Vec2| lines.iter().flatten().map(|p| (*p - a).dot(dir)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let ((l0, l1), (w0, w1)) = (span(along), span(across));
    let width = (w1 - w0) * mm;
    let middle = a + across * ((w0 + w1) / 2.0);
    (width > 1.0 && width <= WIDEST_MM && (l1 - l0) >= 2.0 * (w1 - w0)).then_some([middle + along * l0, middle + along * l1])
}

/// The blocks taken out for the time of the conversion, and the objects put in their place.
#[derive(Default)]
pub(super) struct Opened {
    blocks: Vec<Arc<Entity>>,
    pieces: Vec<Handle>,
    /// The place of each object in the drawing order before, from 1; empty when no block was opened.
    ranks: HashMap<Handle, usize>,
}

/// The lines of `pieces`, for the axis of a beam.
fn lines(pieces: &[Entity]) -> Vec<Vec<Vec2>> {
    pieces
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some(vec![l.a.xy(), l.b.xy()]),
            EntityKind::LwPolyline(p) => {
                let mut v: Vec<Vec2> = p.vertices.iter().map(|v| v.p).collect();
                if p.closed {
                    v.extend(v.first().copied());
                }
                Some(v)
            }
            _ => None,
        })
        .collect()
}

/// Replaces the blocks `names` (role → names) by what they hold. The layer of a piece on layer 0 is the block's.
pub(super) fn open(s: &mut Session, names: &BTreeMap<String, Vec<String>>, mm: f64) -> Result<Opened> {
    let mut out = Opened::default();
    let d = s.doc()?;
    let mut found: Vec<(Handle, Vec<Entity>)> = Vec::new();
    for e in d.model.iter() {
        let EntityKind::Insert(i) = &e.kind else { continue };
        if made_here(e) {
            continue;
        }
        let name = super::ductconvert::block_name(&i.block);
        let Some(role) = ELEMENTS.iter().find(|r| names.get(**r).is_some_and(|l| l.iter().any(|n| n.eq_ignore_ascii_case(&name)))) else { continue };
        let Some(mut pieces) = super::modify::explode_kind(d, e) else { continue };
        // A beam or a railing is drawn as its outline: it is one object along the middle, not one for each side.
        if matches!(*role, "beam" | "rail")
            && let Some([a, b]) = axis(&lines(&pieces), mm)
        {
            let v3 = |p: Vec2| cadcraft_geom::Vec3 { x: p.x, y: p.y, z: 0.0 };
            pieces = vec![Entity { handle: Handle(0), common: e.common.clone(), kind: EntityKind::Line(cadcraft_doc::Line { a: v3(a), b: v3(b) }) }];
        }
        found.push((e.handle, pieces));
    }
    if found.is_empty() {
        return Ok(out);
    }
    out.ranks = d.model.iter().enumerate().map(|(i, e)| (e.handle, i + 1)).collect();
    let d = s.doc_mut()?;
    for (h, pieces) in found {
        let Some(block) = d.remove_entity(h) else { continue };
        out.blocks.push(block);
        for mut p in pieces {
            p.handle = d.new_handle();
            out.pieces.push(p.handle);
            if let Some(m) = d.space_mut(&Space::Model) {
                m.push(p);
            }
        }
    }
    Ok(out)
}

/// Takes the pieces out again and puts the blocks back; those on a layer of `converted` go on `aside`, which
/// is told by the answer.
pub(super) fn close(d: &mut Drawing, opened: Opened, converted: &[String], aside: &str) -> bool {
    let mut any = false;
    let mut ranks = opened.ranks;
    for h in opened.pieces {
        d.remove_entity(h);
    }
    // What the conversion sent behind the drawing stays behind, what it drew over stays over, and each block is again where it was between
    // the others: a filled wall must not hide what was drawn on it.
    for e in d.model.iter().take_while(|e| !ranks.contains_key(&e.handle)).map(|e| e.handle).collect::<Vec<_>>() {
        ranks.insert(e, 0);
    }
    for b in opened.blocks {
        let mut e = Arc::unwrap_or_clone(b);
        if converted.iter().any(|l| l.eq_ignore_ascii_case(&e.common.layer)) {
            e.common.layer = aside.to_string();
            any = true;
        }
        if let Some(m) = d.space_mut(&Space::Model) {
            m.push(e);
        }
    }
    if !ranks.is_empty()
        && let Some(m) = d.space_mut(&Space::Model)
    {
        m.sort_by_key(|e| ranks.get(&e.handle).copied().unwrap_or(usize::MAX));
    }
    any
}
