//! The ducts and the air handling units of a drawing: added, redrawn, stretched and cut.

use super::super::AirDirection;
use super::super::invalid;
use super::super::v3;
use super::super::xdata;
use super::ahu::AHU_APP;
use super::ahu::AHU_LAYER;
use super::ahu::AhuParams;
use super::{CoverMark, DUCT_APP, DUCT_INSULATION_LAYER, DuctJog, DuctParams, DuctStep, ReducerShape, duct_of, interior_cut, reads_upside_down};
use crate::EntityKind;
use crate::Result;
use cadcraft_geom::Vec2;

/// The collars of a unit in drawing coordinates.
fn collars(i: &crate::Insert, p: &AhuParams) -> Vec<Vec2> {
    p.port_tips().into_iter().map(|(tip, _)| super::super::slab::block_to_world(i, tip)).collect()
}

impl crate::Drawing {
    /// Adds unit `p` centred at `at`, its width turned `rotation` radians from the x axis.
    pub fn add_ahu(&mut self, space: &crate::Space, mut common: crate::Common, p: &AhuParams, at: Vec2, rotation: f64) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A unit needs a usable position and angle."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(AHU_APP, &common.xdata, p.to_xdata()?);
        common.layer = AHU_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(AHU_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives unit `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_ahu(&mut self, h: crate::Handle, p: &AhuParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(AHU_APP, &e.common.xdata, p.to_xdata()?);
        // The ducts on its collars stay on them when its size moves them.
        let before = match (&e.kind, super::ahu_of(e)) {
            (EntityKind::Insert(i), Some(old)) => Some((collars(i, &old), collars(i, p), 0.8 * old.half().x.min(old.half().y))),
            _ => None,
        };
        self.regenerate_hvac(h, pieces, tags)?;
        if let Some((before, after, reach)) = before {
            self.follow_collars(h, &before, &after, reach)?;
        }
        Ok(())
    }

    /// Adds a duct from `a` to `b`; its `length` is set from the two points.
    pub fn add_duct(&mut self, space: &crate::Space, mut common: crate::Common, mut p: DuctParams, a: Vec2, b: Vec2) -> Result<crate::Handle> {
        if !a.is_finite() || !b.is_finite() {
            return Err(invalid("A duct needs usable end points."));
        }
        p.length = a.dist(b);
        let rotation = (b - a).angle();
        let pieces = p.generate(reads_upside_down(rotation))?;
        self.prepare_covers(&p);
        common.xdata = xdata::replace(DUCT_APP, &common.xdata, p.to_xdata()?);
        common.layer = p.layer().into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(p.layer());
        if p.insulation.is_some() {
            self.ensure_layer(DUCT_INSULATION_LAYER);
        }
        let insert = crate::Insert { block, insert: v3(a), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives duct `h` the parameters `p` (its length as it is now), redrawing it in place.
    pub fn regenerate_duct(&mut self, h: crate::Handle, p: &DuctParams) -> Result<()> {
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let EntityKind::Insert(i) = &e.kind else { return Err(invalid("The object is not a block reference.")) };
        let pieces = p.generate(reads_upside_down(i.rotation))?;
        let tags = xdata::replace(DUCT_APP, &e.common.xdata, p.to_xdata()?);
        let air_before = duct_of(e).map(|q| q.air);
        self.prepare_covers(p);
        self.regenerate_hvac(h, pieces, tags)?;
        if p.insulation.is_some() {
            self.ensure_layer(DUCT_INSULATION_LAYER);
        }
        // The run's layer follows its air direction.
        let layer = p.layer();
        self.modify_entity(h, |e| e.common.layer = layer.into())?;
        // The ducts that pass under this one have their mask and dashes on its layer: they follow it.
        if air_before.is_some_and(|a| a != p.air) {
            self.follow_cover_layer(h, p.air)?;
        }
        Ok(())
    }

    /// What drawing the crossings of `p` needs: the dashed linetype (in the drawing's units) and no
    /// frame round the masks.
    pub(super) fn prepare_covers(&mut self, p: &DuctParams) {
        if p.covers.is_empty() {
            return;
        }
        if !self.linetypes.iter().any(|l| l.name.eq_ignore_ascii_case("HVAC_HIDDEN")) {
            let unit = |mm: f64| mm / p.units.mm_per_unit;
            self.linetypes.push(crate::Linetype::simple("HVAC_HIDDEN", "Hidden sides of ducts", &[unit(150.0), -unit(100.0)]));
        }
        // The masks' own frames would draw a rectangle round every crossing.
        if self.header.i64("WIPEOUTFRAME", 1) == 1 {
            self.header.set_i64("WIPEOUTFRAME", 0);
        }
    }

    /// The ducts that pass under `over` take its new air direction (their masks are on its layer).
    pub(super) fn follow_cover_layer(&mut self, over: crate::Handle, air: AirDirection) -> Result<()> {
        let dependents: Vec<(crate::Handle, DuctParams)> = self
            .model
            .iter()
            .filter_map(|e| duct_of(e).filter(|p| p.covers.iter().any(|c| c.over == over.0 && c.over_air != air)).map(|p| (e.handle, p)))
            .collect();
        for (h, mut p) in dependents {
            for c in &mut p.covers {
                if c.over == over.0 {
                    c.over_air = air;
                }
            }
            self.regenerate_duct(h, &p)?;
        }
        Ok(())
    }

    /// Duct `h` with its data and its two ends in drawing coordinates.
    pub fn duct_ends(&self, h: crate::Handle) -> Option<(DuctParams, Vec2, Vec2)> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = duct_of(e)?;
        let a = Vec2::new(i.insert.x, i.insert.y);
        let b = a + Vec2::from_angle(i.rotation) * (p.length * i.scale.x);
        Some((p, a, b))
    }

    /// The grips of an object: those of a duct or pipe run are its two ends and its middle (0 and 2 stretch
    /// an end, 1 moves the run); any other object has its own shape's grips.
    pub fn entity_grips(&self, e: &crate::Entity) -> Vec<Vec2> {
        let mut grips = self.shape_grips(e);
        // The label of an object drawn by CadCraft has a grip of its own, after the others.
        grips.extend(self.label_grip(e));
        grips
    }

    /// The index of the label grip of `e` among [`Self::entity_grips`], when it has one.
    pub fn label_grip_index(&self, e: &crate::Entity) -> Option<usize> {
        self.label_grip(e).map(|_| self.shape_grips(e).len())
    }

    /// The grips of an object without its label's.
    pub(super) fn shape_grips(&self, e: &crate::Entity) -> Vec<Vec2> {
        if let EntityKind::Insert(i) = &e.kind
            && let Some(p) = duct_of(e)
        {
            let a = Vec2::new(i.insert.x, i.insert.y);
            let b = a + Vec2::from_angle(i.rotation) * (p.length * i.scale.x);
            let mut grips = vec![a, a.mid(b), b];
            // A reducer has a grip where its cone ends: drag it along the run to change the cone's length.
            if let Some(red) = p.reducer {
                let (x0, x1) = p.straight_range();
                grips.push(a + Vec2::from_angle(i.rotation) * ((if red.at_end { x1 } else { x0 }) * i.scale.x));
                // Then one at each corner of the cone's trapezoid: the two on the junction, the two at the far end.
                let (along, up) = (Vec2::from_angle(i.rotation), Vec2::from_angle(i.rotation + std::f64::consts::FRAC_PI_2));
                for c in p.reducer_corners().unwrap_or_default() {
                    grips.push(a + along * (c.x * i.scale.x) + up * (c.y * i.scale.y));
                }
            }
            return grips;
        }
        if let Some((_, a, b)) = self.pipe_ends(e.handle) {
            return vec![a, a.mid(b), b];
        }
        if let Some((_, a, b)) = self.cable_ends(e.handle) {
            return vec![a, a.mid(b), b];
        }
        if let Some((_, a, b)) = self.beam_ends(e.handle) {
            return vec![a, a.mid(b), b];
        }
        if let Some((p, a, b)) = self.trunking_ends(e.handle) {
            return if p.rise_mm.is_some() { vec![a] } else { vec![a, a.mid(b), b] };
        }
        if let Some(g) = self.outline_grips(e) {
            return g;
        }
        if let Some(g) = self.wall_grips(e) {
            return g;
        }
        if let Some(g) = self.titleblock_grips(e) {
            return g;
        }
        e.kind.grips()
    }

    /// Puts the block of run `h` at `at`, turned `rotation`, and draws it again there with `draw`; where that is refused, the block goes back where it was.
    pub(in crate::ventilation) fn relay_run(
        &mut self,
        h: crate::Handle,
        at: Vec2,
        rotation: f64,
        draw: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<bool> {
        let Some(EntityKind::Insert(before)) = self.entity(h).map(|e| e.kind.clone()) else { return Ok(false) };
        let place = |d: &mut Self, at: cadcraft_geom::Vec3, rotation: f64| {
            d.modify_entity(h, |e| {
                if let EntityKind::Insert(ins) = &mut e.kind {
                    (ins.insert, ins.rotation) = (at, rotation);
                }
            })
        };
        place(self, v3(at), rotation)?;
        if let Err(e) = draw(self) {
            place(self, before.insert, before.rotation)?;
            return Err(e);
        }
        Ok(true)
    }

    /// Drags grip `index` of duct `h` (see [`Self::entity_grips`]) to `to`, redrawing the run.
    /// `Ok(false)` when `h` is not a duct, the grip does not exist or the run would be degenerate.
    /// Gaps, jogs and steps measured from the start follow an end that moves; those that no
    /// longer fit the run are dropped.
    pub fn stretch_duct_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some((mut p, a, b)) = self.duct_ends(h) else { return Ok(false) };
        if !to.is_finite() || index > 7 || (index >= 3 && p.reducer.is_none()) {
            return Ok(false);
        }
        let Some(EntityKind::Insert(i)) = self.entity(h).map(|e| e.kind.clone()) else { return Ok(false) };
        if index >= 3 {
            // The reducer's cone: grip 3 is where it ends on the axis (its length), 4 and 5 the corners on the junction (above, below the axis), 6 and
            // 7 the corners at its far end. A corner goes where it is dragged, along the run and across it.
            let Some(red) = p.reducer else { return Ok(false) };
            if i.scale.x <= 0.0 {
                return Ok(false);
            }
            let x = (to - a).dot(Vec2::from_angle(i.rotation)) / i.scale.x;
            let (trim0, trim1) = (p.units.to_units(p.trim_start_mm), p.units.to_units(p.trim_end_mm));
            let u_mm = p.units.mm_per_unit * if red.at_end { p.length - trim1 - x } else { x - trim0 };
            let room_mm = p.units.mm_per_unit * (p.length - trim0 - trim1);
            if !u_mm.is_finite() || room_mm < 2.0 {
                return Ok(false);
            }
            let r = p.units.to_units(p.plan_width_mm()) / 2.0;
            let now_mm = p.cone().map_or(0.0, |c| c.1 * p.units.mm_per_unit);
            let mut shape = p.reducer_shape.unwrap_or(ReducerShape {
                near_mm: [0.0; 2],
                far_mm: [now_mm; 2],
                near_across_mm: [red.across_mm; 2],
                far_across_mm: [0.0; 2],
            });
            // Where the pointer is across the run (mm from the axis, above it as the run reads), and where the corner's side is: a corner takes the difference.
            let up = Vec2::from_angle(i.rotation + std::f64::consts::FRAC_PI_2);
            let y_mm = p.units.mm_per_unit * (to - a).dot(up) / i.scale.y;
            let (r_mm, r0_mm) = (r * p.units.mm_per_unit, p.cone().map_or(0.0, |c| c.0 * p.units.mm_per_unit));
            let side = if index.is_multiple_of(2) { 1.0 } else { -1.0 };
            let across = |side_mm: f64| (y_mm - side * side_mm).clamp(-1.0e5, 1.0e5);
            match index {
                3 if p.reducer_shape.is_none() => p.reducer_len_mm = Some(u_mm.clamp(1.0, room_mm)),
                3 => {
                    let by = u_mm.clamp(1.0, room_mm) - shape.far_mm[0].max(shape.far_mm[1]);
                    shape.far_mm = shape.far_mm.map(|f| (f + by).clamp(1.0, room_mm));
                    p.reducer_shape = Some(shape);
                }
                4 | 5 => {
                    shape.near_mm[index - 4] = u_mm.clamp(-room_mm, room_mm);
                    shape.near_across_mm[index - 4] = across(r0_mm);
                    p.reducer_shape = Some(shape);
                }
                _ => {
                    shape.far_mm[index - 6] = u_mm.clamp(1.0, room_mm);
                    shape.far_across_mm[index - 6] = across(r_mm);
                    p.reducer_shape = Some(shape);
                }
            }
            self.regenerate_duct(h, &p)?;
            return Ok(true);
        }
        // A vertical run has one place in plan: whichever grip is taken, it goes as it is.
        let (d, index) = match index {
            0 if p.is_vertical() => (to - a, 1),
            2 if p.is_vertical() => (to - b, 1),
            _ => (to - a.mid(b), index),
        };
        let (na, nb) = match index {
            0 => (to, b),
            1 => (a + d, b + d),
            _ => (a, to),
        };
        let units = p.units.mm_per_unit;
        if i.scale.x <= 0.0 || na.dist(nb) * units < 1.0 {
            return Ok(false);
        }
        // In the block's own lengths, as what is marked along the run.
        let len = na.dist(nb) / i.scale.x;
        let (old_mm, new_mm) = (p.length * units, len * units);
        if index != 1 {
            let dl = if index == 0 { new_mm - old_mm } else { 0.0 };
            p.gaps_mm = p.gaps_mm.iter().map(|g| [g[0] + dl, g[1] + dl]).filter(|g| g[0] >= 0.0 && g[1] <= new_mm).collect();
            p.covers = p
                .covers
                .iter()
                .map(|c| CoverMark { gap_mm: c.gap_mm.map(|v| v + dl), dash_mm: c.dash_mm.map(|v| v + dl), ..*c })
                .filter(|c| c.gap_mm[0] >= 0.0 && c.gap_mm[1] <= new_mm && c.dash_mm[0] >= 0.0 && c.dash_mm[1] <= new_mm)
                .collect();
            p.jogs = p
                .jogs
                .iter()
                .map(|j| DuctJog { centre_mm: j.centre_mm + dl, ..*j })
                .filter(|j| j.elbows_mm()[0] >= 0.0 && j.elbows_mm()[3] <= new_mm)
                .collect();
            p.steps = p
                .steps
                .iter()
                .map(|s| DuctStep { at_mm: s.at_mm + dl, ..*s })
                .filter(|s| s.at_mm >= 0.0 && s.at_mm + s.shift_mm.abs() <= new_mm)
                .collect();
        }
        p.length = len;
        self.relay_run(h, na, (nb - na).angle(), |d| d.regenerate_duct(h, &p))
    }

    /// Cuts the duct under `at` in two, when `at` is inside it and not at an end, so a branch can
    /// start there: the first part keeps `h`, the second is new. `None` when `at` is not on the
    /// duct's interior (see [`interior_cut`]).
    pub fn split_duct_at(&mut self, space: &crate::Space, h: crate::Handle, at: Vec2, tol: f64) -> Result<Option<crate::Handle>> {
        let Some((p, a, b)) = self.duct_ends(h) else { return Ok(None) };
        let Some(cut) = interior_cut(a, b, p.units.to_units(p.plan_width_mm()), at, tol) else { return Ok(None) };
        let common = self.entity(h).ok_or(crate::DocError::NoEntity(h))?.common.clone();
        // The stretches it passes under stay where they were, each on the part it lies on.
        let first_len = a.dist(cut);
        let cut_mm = first_len * p.units.mm_per_unit;
        let rest_mm = cut.dist(b) * p.units.mm_per_unit;
        let clip = |g: &[f64; 2], lo: f64, hi: f64| {
            let (f, t) = (g[0].max(lo), g[1].min(hi));
            (f < t).then_some([f - lo, t - lo])
        };
        // A jog lies on one part, or is dropped when the cut falls inside it.
        let jogs_in = |lo: f64, hi: f64| -> Vec<DuctJog> {
            p.jogs
                .iter()
                .filter(|j| j.elbows_mm()[0] >= lo - 1e-6 && j.elbows_mm()[3] <= hi + 1e-6)
                .map(|j| DuctJog { centre_mm: j.centre_mm - lo, ..*j })
                .collect()
        };
        let covers_in = |lo: f64, hi: f64| -> Vec<CoverMark> {
            p.covers
                .iter()
                .filter_map(|c| {
                    let gap_mm = clip(&c.gap_mm, lo, hi)?;
                    let dash_mm = clip(&c.dash_mm, lo, hi).unwrap_or([gap_mm[0], gap_mm[0]]);
                    Some(CoverMark { gap_mm, dash_mm, ..*c })
                })
                .collect()
        };
        // A run that slopes is cut at the height it has there.
        let at_cut = p.end_level_mm.and_then(|_| p.altitude_along_mm(first_len));
        // The elbow and the cone stay at the end they are at, when that part has room for them: nothing is at the cut.
        let (trim0, trim1) = (Some(p.trim_start_mm).filter(|t| *t < cut_mm), Some(p.trim_end_mm).filter(|t| *t < rest_mm));
        let elbow_at = |at_end: bool, fits: bool| p.elbow.filter(|e| fits && e.at_end == at_end);
        let reducer_at = |at_end: bool| {
            let r = p.reducer.filter(|r| r.at_end == at_end);
            (r, r.and(p.reducer_len_mm), r.and(p.reducer_shape))
        };
        let (near, far) = (reducer_at(false), reducer_at(true));
        let first = DuctParams {
            length: first_len,
            elbow: elbow_at(false, trim0.is_some()),
            trim_start_mm: trim0.unwrap_or(0.0),
            trim_end_mm: 0.0,
            cap_end: false,
            reducer: near.0,
            reducer_len_mm: near.1,
            reducer_shape: near.2,
            end_level_mm: at_cut,
            gaps_mm: p.gaps_mm.iter().filter_map(|g| clip(g, 0.0, cut_mm)).collect(),
            covers: covers_in(0.0, cut_mm),
            jogs: jogs_in(0.0, cut_mm),
            // An end cut on the slant stays at that end: the two parts meet square.
            cut_deg: [p.cut_deg[0], 0.0],
            cut_down: [p.cut_down[0], false],
            steps: Vec::new(),
            ..p.clone()
        };
        let second_params = DuctParams {
            elbow: elbow_at(true, trim1.is_some()),
            trim_start_mm: 0.0,
            trim_end_mm: trim1.unwrap_or(0.0),
            cap_start: false,
            reducer: far.0,
            reducer_len_mm: far.1,
            reducer_shape: far.2,
            // The length added by hand is counted once, on the first part.
            extra_m: 0.0,
            level_mm: at_cut.or(p.level_mm),
            gaps_mm: p.gaps_mm.iter().filter_map(|g| clip(g, cut_mm, cut_mm + rest_mm)).collect(),
            covers: covers_in(cut_mm, cut_mm + rest_mm),
            jogs: jogs_in(cut_mm, cut_mm + rest_mm),
            cut_deg: [0.0, p.cut_deg[1]],
            cut_down: [false, p.cut_down[1]],
            steps: Vec::new(),
            // The mark in the workshop stays with the first part: two runs with one mark would give their pieces the same numbers.
            piece_mark: String::new(),
            ..p
        };
        self.regenerate_duct(h, &first)?;
        let second = self.add_duct(space, common, second_params, cut, b)?;
        Ok(Some(second))
    }
}
