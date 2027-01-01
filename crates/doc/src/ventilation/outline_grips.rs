//! The grips of the objects drawn by an outline or a path (slabs, ceilings, roofs, zones, shafts, rooms, curtain walls, fences, railings and walkways): one
//! at each vertex to reshape the object, and one in its middle to move it. The gates of a fence have theirs after those.

use cadcraft_geom::Vec2;

use super::slab::{block_to_world, world_to_block};
use crate::{EntityKind, Result};

/// An object drawn by its outline (closed) or its path (open), with its data.
enum Shaped {
    Slab(super::SlabParams),
    Ceiling(super::CeilingParams),
    Roof(super::RoofParams),
    Zone(super::ZoneParams),
    Riser(super::RiserParams),
    PipeRiser(super::PipeRiserParams),
    Space(super::SpaceParams),
    Curtain(super::CurtainParams),
    Fence(Box<super::FenceParams>),
    Rail(super::RailParams),
    Walk(Box<super::WalkParams>),
}

impl Shaped {
    fn of(e: &crate::Entity) -> Option<Shaped> {
        if !matches!(e.kind, EntityKind::Insert(_)) {
            return None;
        }
        super::slab_of(e)
            .map(Shaped::Slab)
            .or_else(|| super::ceiling_of(e).map(Shaped::Ceiling))
            .or_else(|| super::roof_of(e).map(Shaped::Roof))
            .or_else(|| super::zone_of(e).map(Shaped::Zone))
            .or_else(|| super::any_riser_of(e).map(Shaped::Riser))
            .or_else(|| super::pipe_riser_of(e).map(Shaped::PipeRiser))
            .or_else(|| super::space_of(e).map(Shaped::Space))
            .or_else(|| super::curtain_of(e).map(Shaped::Curtain))
            .or_else(|| super::fence_of(e).map(|p| Shaped::Fence(Box::new(p))))
            .or_else(|| super::rail_of(e).map(Shaped::Rail))
            .or_else(|| super::walk_of(e).map(|p| Shaped::Walk(Box::new(p))))
    }
    fn points(&mut self) -> &mut Vec<Vec2> {
        match self {
            Shaped::Slab(p) => &mut p.outline,
            Shaped::Ceiling(p) => &mut p.outline,
            Shaped::Roof(p) => &mut p.outline,
            Shaped::Zone(p) => &mut p.outline,
            Shaped::Riser(p) => &mut p.outline,
            Shaped::PipeRiser(p) => &mut p.outline,
            Shaped::Space(p) => &mut p.outline,
            Shaped::Curtain(p) => &mut p.path,
            Shaped::Fence(p) => &mut p.path,
            Shaped::Rail(p) => &mut p.path,
            Shaped::Walk(p) => &mut p.path,
        }
    }
    /// A path keeps its first point at the block's origin.
    fn starts_at_origin(&self) -> bool {
        matches!(self, Shaped::Curtain(_) | Shaped::Fence(_) | Shaped::Rail(_) | Shaped::Walk(_))
    }
    /// A room's first two grips are its point and its label: its vertices come after.
    fn first_vertex_grip(&self) -> usize {
        if matches!(self, Shaped::Space(_)) { 2 } else { 1 }
    }
}

/// Whether `e` is an object drawn by an outline or a path, with a grip at each vertex.
pub fn outlined(e: &crate::Entity) -> bool {
    Shaped::of(e).is_some() || super::gate_of(e).is_some()
}

impl crate::Drawing {
    /// The grips of an object drawn by an outline or a path: its middle (it moves the object), then each vertex (for a room: its point, its
    /// label, then the vertices). `None` for any other object.
    pub(super) fn outline_grips(&self, e: &crate::Entity) -> Option<Vec<Vec2>> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        if let Some(g) = self.gate_grips(e) {
            return Some(g);
        }
        let mut shaped = Shaped::of(e)?;
        let first = shaped.first_vertex_grip();
        let world: Vec<Vec2> = shaped.points().iter().map(|p| block_to_world(i, *p)).collect();
        let mut grips = match &shaped {
            Shaped::Space(_) => self.space_grips(e)?,
            _ => vec![middle(&world)?],
        };
        debug_assert_eq!(grips.len(), first);
        grips.extend(world);
        if let Shaped::Fence(p) = &shaped {
            grips.extend(p.gate_grips().into_iter().map(|v| block_to_world(i, v)));
        }
        Some(grips)
    }

    /// Drags grip `index` of the object `h` drawn by an outline or a path (see [`Self::outline_grips`]) to `to`: its middle moves it, a
    /// vertex reshapes it. `Ok(false)` when `h` is no such object, the grip does not exist or the shape would not be one.
    pub fn stretch_outline_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some(e) = self.entity(h) else { return Ok(false) };
        if super::gate_of(e).is_some() {
            return if to.is_finite() { self.stretch_gate_grip(h, index, to) } else { Ok(false) };
        }
        let (Some(mut shaped), EntityKind::Insert(i)) = (Shaped::of(e), &e.kind) else { return Ok(false) };
        if !to.is_finite() {
            return Ok(false);
        }
        let i = i.clone();
        let first = shaped.first_vertex_grip();
        if index < first {
            if let Shaped::Space(_) = shaped {
                return self.stretch_space_grip(h, index, to);
            }
            // The middle: the whole object moves.
            let world: Vec<Vec2> = shaped.points().iter().map(|p| block_to_world(&i, *p)).collect();
            let Some(mid) = middle(&world) else { return Ok(false) };
            let d = to - mid;
            return self.move_insert_to(h, i.insert.xy() + d);
        }
        let Some(local) = world_to_block(&i, to) else { return Ok(false) };
        if let Shaped::Fence(p) = &mut shaped
            && let Some(k) = index.checked_sub(first + p.path.len())
        {
            return Ok(p.drag_gate(k, local) && self.regenerate_fence(h, p).is_ok());
        }
        // A path that comes back to its first point stays closed: both ends move.
        let is_path = shaped.starts_at_origin();
        let (k, pts) = (index - first, shaped.points());
        let last = pts.len().saturating_sub(1);
        let closed = is_path && last > 2 && pts[0].near(pts[last], 1e-9);
        let Some(v) = pts.get_mut(k) else { return Ok(false) };
        *v = local;
        if closed && (k == 0 || k == last) {
            (pts[0], pts[last]) = (local, local);
        }
        // A path's first point stays at the block's origin: the reference moves to it instead.
        let mut insert = i.insert.xy();
        if shaped.starts_at_origin() {
            let pts = shaped.points();
            let o = pts[0];
            for p in pts.iter_mut() {
                *p -= o;
            }
            if let Shaped::Walk(p) = &mut shaped {
                p.holes.iter_mut().flatten().for_each(|v| *v -= o);
            }
            insert = block_to_world(&i, o);
        }
        let old = self.entity(h).cloned();
        if insert != i.insert.xy() {
            self.move_insert_to(h, insert)?;
        }
        let done = match &shaped {
            Shaped::Slab(p) => self.regenerate_slab(h, p),
            Shaped::Ceiling(p) => self.regenerate_ceiling(h, p),
            Shaped::Roof(p) => self.regenerate_roof(h, p),
            Shaped::Zone(p) => self.regenerate_zone(h, p),
            Shaped::Riser(p) => self.regenerate_riser(h, p),
            Shaped::PipeRiser(p) => self.regenerate_pipe_riser(h, p),
            Shaped::Space(p) => self.regenerate_space(h, p),
            Shaped::Curtain(p) => self.regenerate_curtain(h, p),
            Shaped::Fence(p) => self.regenerate_fence(h, p),
            Shaped::Rail(p) => self.regenerate_rail(h, p),
            Shaped::Walk(p) => self.regenerate_walkway(h, p),
        };
        // A shape refused (crossing itself, too small) leaves the object as it was.
        if done.is_err() {
            if let Some(old) = old {
                let _ = self.modify_entity(h, |e| *e = (*old).clone());
            }
            return Ok(false);
        }
        Ok(true)
    }
}

/// The middle of the points: their average.
fn middle(pts: &[Vec2]) -> Option<Vec2> {
    if pts.is_empty() {
        return None;
    }
    let sum = pts.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + *p);
    Some(sum * (1.0 / pts.len() as f64))
}
