//! Recognising the doors and windows of a plan drawn without CADCraft's walls and openings: the block
//! references whose block or layer is named like a door or a window, and whose insertion point lies on a wall, are
//! proposed as openings of that wall, with the width the block takes along it. Nothing is changed here;
//! the caller makes the openings and sets the old blocks aside.

use cadcraft_geom::Vec2;

use crate::extents::entity_bounds;
use crate::{Drawing, EntityKind, Handle, OpeningKind, opening_of, wall_of};

use super::drawn::{DrawnSwing, SWING_DEG, straight_sides};

/// Words that name a door, in a block or a layer name (lower case, without accents).
pub const DOOR_WORDS: &[&str] = &["door", "porte", "puerta"];
/// Words that name a window.
pub const WINDOW_WORDS: &[&str] = &["window", "fenetre", "vitr", "glaz", "ventana", "fenster", "wdw"];
/// Words that say a door has two leaves.
const DOUBLE_WORDS: &[&str] = &["double", "dbl"];
/// The frozen layer the converted blocks are set aside on; blocks on it are not proposed again.
pub const OLD_OPENING_LAYER: &str = "A-OPENING-OLD";
/// A width outside these, mm, is not a door or a window.
const WIDTH_RANGE_MM: (f64, f64) = (300.0, 5000.0);
/// Most block references looked at.
const MAX_CANDIDATES: usize = 20_000;

/// A block reference that is probably a door or a window on a wall.
#[derive(Clone, Debug, PartialEq)]
pub struct OpeningCandidate {
    /// The block reference to replace.
    pub block_ref: Handle,
    pub kind: OpeningKind,
    /// The width the block takes along the wall, rounded to 10 mm.
    pub width_mm: f64,
    /// Where its centre is, drawing coordinates.
    pub centre: Vec2,
    /// The wall it is in, the segment of its centre line and the distance of its centre from that
    /// segment's start (drawing units).
    pub wall: Handle,
    pub segment: usize,
    pub along: f64,
    /// The side the leaf swings to, read from the block's swing arc: true when it is on the right of the wall's direction (the default is the left).
    pub flip_side: bool,
    /// The end the door is hinged at: true when it is the end of the wall segment (the default is the start).
    pub flip_hand: bool,
    /// How far open the leaf is drawn, degrees, when it is not square to the wall.
    pub open_deg: Option<f64>,
    /// Its centre is past the end of the wall: the plan's wall stops at the opening, and the opening belongs in the gap, on the wall's line.
    pub in_gap: bool,
}

/// `text` in lower case with the French accents taken off, to compare names. « porteur » (a bearing wall or post) says no « porte ».
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'e',
            'à' | 'â' | 'À' => 'a',
            'ô' | 'ö' => 'o',
            'î' | 'ï' => 'i',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect::<String>()
        .replace("porteur", "")
}

fn names_one_of(text: &str, words: &[String]) -> bool {
    let text = plain(text);
    words.iter().any(|w| !w.is_empty() && text.contains(w.as_str()))
}

impl Drawing {
    /// The door and window block references of model space (those in `only` when it is given) that
    /// lie on a wall: named like one by `doors` / `windows` (the defaults when empty) in their block
    /// or their layer, a plausible width along the wall, and the insertion point within the wall's thickness.
    /// A reference that is already an opening or a wall is left out.
    pub fn recognise_openings(&self, only: Option<&[Handle]>, doors: &[String], windows: &[String]) -> Vec<OpeningCandidate> {
        let words = |given: &[String], default: &[&str]| -> Vec<String> {
            if given.is_empty() { default.iter().map(|w| (*w).to_string()).collect() } else { given.iter().map(|w| plain(w.trim())).collect() }
        };
        let (doors, windows) = (words(doors, DOOR_WORDS), words(windows, WINDOW_WORDS));
        let double: Vec<String> = DOUBLE_WORDS.iter().map(|w| (*w).to_string()).collect();
        let mut out = Vec::new();
        for e in self.model.iter().take(MAX_CANDIDATES * 4) {
            let EntityKind::Insert(i) = &e.kind else { continue };
            if only.is_some_and(|o| !o.contains(&e.handle))
                || opening_of(e).is_some()
                || wall_of(e).is_some()
                || e.common.layer.eq_ignore_ascii_case(OLD_OPENING_LAYER)
            {
                continue;
            }
            let label = format!("{} {}", i.block, e.common.layer);
            // The block's own name first: a door may be on a layer of doors and windows.
            let by_name = |t: &str| if names_one_of(t, &windows) { Some(true) } else { names_one_of(t, &doors).then_some(false) };
            let window = by_name(&i.block).or_else(|| by_name(&label));
            let kind = if window == Some(true) {
                OpeningKind::Window
            } else if window == Some(false) {
                if names_one_of(&label, &double) { OpeningKind::DoubleDoor } else { OpeningKind::Door }
            } else {
                continue;
            };
            let Some(block) = self.block(&i.block) else { continue };
            // The block at its own size, unturned: its box, and the box's centre as the reference places it.
            let mut flat = e.as_ref().clone();
            // Measured whatever its layer shows: the walls' step may have put the layer aside.
            flat.common.layer = "0".into();
            if let EntityKind::Insert(f) = &mut flat.kind {
                (f.insert, f.rotation, f.cols, f.rows) = (cadcraft_geom::Vec3::ZERO, 0.0, 1, 1);
            }
            let local = entity_bounds(self, &flat, 0);
            if !(local.min.is_finite() && local.max.is_finite()) || block.entities.is_empty() {
                continue;
            }
            let (w, h) = (local.max.x - local.min.x, local.max.y - local.min.y);
            let centre = Vec2::new(i.insert.x, i.insert.y) + ((local.min + local.max) / 2.0).rotate(i.rotation);
            // A door block is drawn with its swing, so its box's centre is beside the wall: the wall
            // is the one the box's centre is nearest, and the block must be in it by its insertion point.
            let Some(hit) = self.wall_under(centre, w.max(h)) else { continue };
            let origin = Vec2::new(i.insert.x, i.insert.y);
            let dir = Vec2::from_angle(hit.angle);
            // The wall's units give the millimetres of a drawing unit.
            let Some(per_unit) = self.entity(hit.wall).and_then(|x| wall_of(x)).map(|p| p.units.mm_per_unit) else { continue };
            // Past the wall's end there is no wall to be in: the insertion point is then between the lines of its faces.
            let in_gap = hit.arc.is_none() && (centre - hit.foot).dot(dir).abs() * per_unit > 1.0;
            let in_wall = if in_gap {
                let side = dir.cross(origin - hit.foot) * per_unit;
                side >= hit.right_mm.min(hit.left_mm) - 1.0 && side <= hit.right_mm.max(hit.left_mm) + 1.0
            } else {
                self.wall_under(origin, 1e-6).is_some_and(|o| o.wall == hit.wall)
            };
            if !in_wall {
                continue;
            }
            // Along the wall, the box's width: its sides turned to the wall's direction.
            let phi = i.rotation - hit.angle;
            let along_wall = w * phi.cos().abs() + h * phi.sin().abs();
            let width_mm = (along_wall * per_unit / 10.0).round() * 10.0;
            if !(WIDTH_RANGE_MM.0..=WIDTH_RANGE_MM.1).contains(&width_mm) {
                continue;
            }
            let (flip_side, flip_hand, open_deg) = if kind == OpeningKind::Door { swing_of(i, block, &hit) } else { (false, false, None) };
            out.push(OpeningCandidate {
                block_ref: e.handle,
                kind,
                width_mm,
                centre,
                wall: hit.wall,
                segment: hit.segment,
                along: hit.along,
                flip_side,
                flip_hand,
                open_deg,
                in_gap,
            });
            if out.len() >= MAX_CANDIDATES {
                break;
            }
        }
        out
    }
}

/// Where a door block's leaf swings, read from the arc of its swing (about the hinge, in the block): the side of the wall it swings to, the end it is
/// hinged at and how far it is drawn open, as `(flip_side, flip_hand, open_deg)`. A block with no such arc is left as the default.
fn swing_of(i: &crate::Insert, block: &crate::Block, hit: &crate::WallHit) -> (bool, bool, Option<f64>) {
    let dir = Vec2::from_angle(hit.angle);
    let world = |p: Vec2| Vec2::new(i.insert.x, i.insert.y) + Vec2::new(p.x * i.scale.x, p.y * i.scale.y).rotate(i.rotation);
    let arcs: Vec<&crate::Arc> = block.entities.iter().filter_map(|e| if let EntityKind::Arc(a) = &e.kind { Some(a) } else { None }).collect();
    // The quarter of a circle first: a door drawn ajar has none, only the widest arc that starts at its closed leaf.
    let sweep = |a: &crate::Arc| (a.end - a.start).rem_euclid(std::f64::consts::TAU);
    let swing = |a: &crate::Arc| {
        let on = |t: f64| world(a.center.xy() + Vec2::from_angle(t) * a.radius);
        DrawnSwing { hinge: world(a.center.xy()), ends: [on(a.start), on(a.end)], tip: on(a.start + sweep(a) / 2.0) }
    };
    let closes = |w: &DrawnSwing| w.ends.iter().any(|p| (*p - w.hinge).normalized().cross(dir).abs() < 0.17);
    let quarter = arcs.iter().copied().find(|a| (60.0..=120.0).contains(&sweep(a).to_degrees())).map(swing);
    let ajar = || {
        let wide = |w: &DrawnSwing| w.hinge.dist(w.ends[0]);
        arcs.iter()
            .copied()
            .filter(|a| SWING_DEG.contains(&sweep(a).to_degrees()))
            .map(swing)
            .filter(closes)
            .max_by(|x, y| wide(x).total_cmp(&wide(y)))
    };
    let Some(w) = quarter.or_else(ajar) else { return (false, false, None) };
    let sides: Vec<(Vec2, Vec2)> = block.entities.iter().flat_map(|e| straight_sides(&e.kind)).map(|(a, b)| (world(a), world(b))).collect();
    let open = if closes(&w) { w.open_deg(dir, hit.foot, &sides) } else { None };
    (dir.cross(w.tip - w.hinge) < 0.0, (w.hinge - hit.foot).dot(dir) > 0.0, open)
}

/// What a block reference takes on the plan, at its own size and unturned: where its box is centred, its size along and across the reference's
/// own axes (drawing units) and its rotation (radians). What a converter needs to put an object of the same size in the same place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockBox {
    pub centre: Vec2,
    pub width: f64,
    pub depth: f64,
    pub rotation: f64,
}

impl Drawing {
    /// The box of the block reference `e`, `None` for what is not one or has nothing drawn.
    pub fn block_box(&self, e: &crate::Entity) -> Option<BlockBox> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let block = self.block(&i.block)?;
        if block.entities.is_empty() {
            return None;
        }
        let mut flat = e.clone();
        // Measured whatever its layer shows.
        flat.common.layer = "0".into();
        if let EntityKind::Insert(f) = &mut flat.kind {
            (f.insert, f.rotation, f.cols, f.rows) = (cadcraft_geom::Vec3::ZERO, 0.0, 1, 1);
        }
        let local = entity_bounds(self, &flat, 0);
        if !(local.min.is_finite() && local.max.is_finite()) {
            return None;
        }
        let centre = Vec2::new(i.insert.x, i.insert.y) + ((local.min + local.max) / 2.0).rotate(i.rotation);
        Some(BlockBox { centre, width: local.max.x - local.min.x, depth: local.max.y - local.min.y, rotation: i.rotation })
    }
}
