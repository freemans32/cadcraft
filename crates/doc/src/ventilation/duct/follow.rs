//! The ducts on a unit's collars stay on them when the unit changes size: each end goes with its collar, and the run stays straight by taking along
//! what follows it, as far as the first run that can take the difference by its length.

use cadcraft_geom::Vec2;

use super::super::elbows::RunParams;
use super::super::{HvacUnits, accessory_of, ahu_of, ducted_terminal_of, equipment_of, riser_of};
use super::{AXIS_REACH, DuctParams, duct_of};
use crate::{EntityKind, Handle, Result, level_of, same_level};

/// Two ends this close are on one node, mm.
const MEET_MM: f64 = 10.0;

struct Run {
    handle: Handle,
    params: DuctParams,
    ends: [Vec2; 2],
    half: f64,
    /// How far each end goes.
    by: [Vec2; 2],
    done: bool,
}

impl Run {
    /// How far `p` is along the run and from its axis, both as they were before anything moved.
    fn place(&self, p: Vec2) -> (f64, f64) {
        let d = (self.ends[1] - self.ends[0]).normalized();
        ((p - self.ends[0]).dot(d), (p - self.ends[0]).cross(d).abs())
    }
    fn len(&self) -> f64 {
        self.ends[0].dist(self.ends[1])
    }
}

impl crate::Drawing {
    /// Takes the ducts that end on the collars `before` of unit `h` (drawing coordinates) to where the same collars are now (`after`, in the same order). `reach`: how far
    /// from a collar an end is still on it.
    pub(super) fn follow_collars(&mut self, h: Handle, before: &[Vec2], after: &[Vec2], reach: f64) -> Result<()> {
        let units = HvacUnits::of(self);
        let still = units.to_units(0.01);
        if before.len() != after.len() || before.iter().zip(after).all(|(a, b)| a.dist(*b) <= still) {
            return Ok(());
        }
        let Some(space) = self.space_of(h).and_then(|s| self.space(&s)) else { return Ok(()) };
        let level = self.entity(h).and_then(|e| level_of(e));
        let here = |e: &crate::Entity| same_level(level.as_deref(), level_of(e).as_deref());
        let tol = units.to_units(MEET_MM);
        let mut runs: Vec<Run> = Vec::new();
        for e in space.iter().filter(|e| here(e)) {
            if let (Some(p), Some((_, a, b))) = (duct_of(e), self.duct_ends(e.handle)) {
                let half = p.units.to_units(p.plan_width_mm()) / 2.0;
                runs.push(Run { handle: e.handle, params: p, ends: [a, b], half, by: [Vec2::ZERO; 2], done: false });
            }
        }
        // What stays where it is, with how far from its centre a duct is still on it.
        let mut fixed: Vec<(Vec2, f64)> = Vec::new();
        for e in space.iter().filter(|e| e.handle != h && here(e)) {
            let EntityKind::Insert(i) = &e.kind else { continue };
            let half = ducted_terminal_of(e)
                .map(|t| t.half())
                .or(ahu_of(e).map(|a| a.half()))
                .or(equipment_of(e).map(|q| Vec2::new(q.units.to_units(q.length_mm), q.units.to_units(q.width_mm)) / 2.0));
            if let Some(half) = half {
                fixed.push((i.insert.xy(), half.len() + tol));
            } else if let Some(r) = riser_of(e) {
                fixed.extend(r.outline.iter().map(|q| (super::super::slab::block_to_world(i, *q), tol)));
                fixed.push((i.insert.xy(), tol));
            }
        }
        // The ends on the collars.
        let mut todo: Vec<(usize, usize, Vec2)> = Vec::new();
        for (k, r) in runs.iter().enumerate() {
            for (side, end) in r.ends.iter().enumerate() {
                let on = before.iter().zip(after).filter(|(b, _)| b.dist(*end) <= reach);
                if let Some((b, a)) = on.min_by(|x, y| x.0.dist(*end).total_cmp(&y.0.dist(*end))) {
                    todo.push((k, side, *a - *b));
                }
            }
        }
        let mut accessories: Vec<(Handle, Vec2)> = Vec::new();
        while let Some((k, side, by)) = todo.pop() {
            let Some(r) = runs.get_mut(k).filter(|r| !r.done && r.len() > still) else { continue };
            r.done = true;
            let d = (r.ends[1] - r.ends[0]).normalized();
            let across = by - d * by.dot(d);
            let (far, len, half) = (r.ends[1 - side], r.len(), r.half);
            // A run that ends on something that stays goes askew: only its end on the collar's side moves.
            let held = fixed.iter().any(|(at, reach)| at.dist(far) <= *reach);
            let other = if held { Vec2::ZERO } else { across };
            if let Some(b) = r.by.get_mut(side) {
                *b = by;
            }
            if let Some(b) = r.by.get_mut(1 - side) {
                *b = other;
            }
            if other.len() <= still {
                continue;
            }
            // What is on it goes with it: the next runs, the branches and the accessories.
            let Some(run) = runs.get(k) else { continue };
            let on = |p: Vec2, reach: f64| {
                let (t, off) = run.place(p);
                (off <= reach && t >= -reach && t <= len + reach).then_some(())
            };
            for (j, o) in runs.iter().enumerate().filter(|(j, o)| *j != k && !o.done && run.params.same_network(&o.params)) {
                for (s, end) in o.ends.iter().enumerate() {
                    let near_collar = before.iter().any(|b| b.dist(*end) <= tol);
                    if !near_collar && (far.dist(*end) <= tol.max(2.0 * AXIS_REACH * half) || on(*end, tol.max(half)).is_some()) {
                        todo.push((j, s, other));
                        break;
                    }
                }
            }
            for e in space.iter().filter(|e| here(e) && accessory_of(e).is_some()) {
                if let EntityKind::Insert(i) = &e.kind
                    && on(i.insert.xy(), tol.max(2.0 * AXIS_REACH * half)).is_some()
                    && !accessories.iter().any(|a| a.0 == e.handle)
                {
                    accessories.push((e.handle, other));
                }
            }
        }
        for r in runs.iter().filter(|r| r.done) {
            let [a, b] = r.ends;
            let [na, nb] = [a + r.by[0], b + r.by[1]];
            // As a whole first, which keeps the marks on it, then by the end that goes farther or less far.
            let whole = if r.by[0].len() <= r.by[1].len() { r.by[0] } else { r.by[1] };
            if whole.len() > still {
                self.stretch_duct_grip(r.handle, 1, a.mid(b) + whole)?;
            }
            if na.dist(a + whole) > still {
                self.stretch_duct_grip(r.handle, 0, na)?;
            }
            if nb.dist(b + whole) > still {
                self.stretch_duct_grip(r.handle, 2, nb)?;
            }
        }
        for (h, by) in accessories {
            self.modify_entity(h, |e| {
                if let EntityKind::Insert(i) = &mut e.kind {
                    (i.insert.x, i.insert.y) = (i.insert.x + by.x, i.insert.y + by.y);
                }
            })?;
        }
        Ok(())
    }
}
