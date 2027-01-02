//! perso-3d (FORK-3D.md): the holes the ducts, the pipes and the trunking need in the walls and the slabs, for the trades that make them. A run that
//! goes through a wall gives a hole as wide as it is there, with its clearance; holes that touch are one. What goes up or down a shaft gives the
//! hole of its shaft in the slab, once for the two storeys it joins.

use crate::scene::{pipe_sides, riser_sides};
use cadcraft_doc::{
    Drawing, Entity, EntityKind, Handle, HvacUnits, any_riser_of, drain_rises, laid_ducts, level_of, pipe_riser_of, trunking_of, wall_of,
};
use cadcraft_geom::{Vec2, Vec3};
use rayon::prelude::*;

use crate::conflicts::{Body, Key};
use crate::mounts::section;
use crate::scene::{DEFAULT_ALTITUDE_MM, block_drawing, floor_of, openings_of, storey, wall_pieces, wall_place};

/// The most holes listed.
pub const MAX_HOLES: usize = 5000;
/// A run at less than this angle to a wall (its sine) runs along it.
const ALONG: f64 = 0.2;
/// Two shafts nearer than this are the same one on two storeys, mm.
const SAME_MM: f64 = 300.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    /// The wall; `None` for a hole in a slab.
    pub wall: Option<Key>,
    /// What goes through it.
    pub runs: Vec<(Key, Body)>,
    /// Its middle, drawing units.
    pub at: Vec3,
    /// Its size, mm: a height for a wall, the other side for a slab. A round one is as high as it is wide.
    pub width_mm: f64,
    pub height_mm: f64,
    pub round: bool,
    /// Its underside above the floor of the storey, mm; 0 for a slab.
    pub bottom_mm: f64,
    /// How thick the wall is, mm; 0 for a slab.
    pub thick_mm: f64,
    /// Every height is known; false when a run says none, and stands at that of its ducted unit or at the usual one.
    pub certain: bool,
}

/// A run that can go through a wall: its axis, the size of its section, its underside at both ends, mm.
struct Run {
    handle: Handle,
    floor: i64,
    body: Body,
    ends: (Vec2, Vec2),
    wide: f64,
    tall: f64,
    round: bool,
    lows: (f64, f64),
    certain: bool,
}

fn runs(d: &Drawing, mm: f64) -> Vec<Run> {
    let (laid, rises) = (laid_ducts(d), drain_rises(d, mm));
    let run = |e: &std::sync::Arc<Entity>| {
        let (handle, floor) = (e.handle, storey(floor_of(d, e)));
        if let Some((p, a, b)) = d.duct_ends(e.handle) {
            let (low, (wide, tall)) = (p.altitude_mm().or(laid.get(&e.handle).copied()), section(&p));
            let (at, round) = (low.unwrap_or(DEFAULT_ALTITUDE_MM), p.shape == cadcraft_doc::DuctShape::Round);
            let lows = (at, p.end_level_mm.unwrap_or(at));
            return Some(Run { handle, floor, body: Body::Duct, ends: (a, b), wide, tall, round, lows, certain: p.altitude_mm().is_some() });
        }
        if let Some((p, a, b)) = d.pipe_ends(e.handle) {
            let wide = p.plan_width_mm();
            let tall = p.outer_diameter_mm().max(p.dn_mm).max(p.gas_dn_mm) + 2.0 * p.insulation_mm;
            let (low, round) = (p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM), wide <= tall * 1.2);
            // A drain with a slope is higher at one end.
            let up = rises.get(&e.handle).copied().unwrap_or_default();
            let lows = p.end_level_mm.map_or((low + up.0, low + up.1), |end| (low, end));
            return Some(Run { handle, floor, body: Body::Pipe, ends: (a, b), wide, tall, round, lows, certain: p.level_mm.is_some() });
        }
        let (p, a, b) = d.trunking_ends(e.handle)?;
        let low = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
        let (wide, tall) = (p.width_mm, p.height_mm);
        Some(Run { handle, floor, body: Body::Trunking, ends: (a, b), wide, tall, round: false, lows: (low, p.end_level_mm.unwrap_or(low)), certain: p.level_mm.is_some() })
    };
    d.model.iter().filter(|e| !d.hidden_by_level(e)).filter_map(run).filter(|r| r.ends.0.dist(r.ends.1) > 1e-9 && r.wide > 0.0 && r.tall > 0.0).collect()
}

/// A hole on the face of a wall: along it and up it, mm.
struct Cut {
    along: (f64, f64),
    up: (f64, f64),
    round: bool,
    runs: Vec<(Handle, Body)>,
    certain: bool,
}

/// The cuts that touch, made into one.
fn merged(mut cuts: Vec<Cut>) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    while let Some(mut c) = cuts.pop() {
        while let Some(k) = cuts.iter().position(|o| c.along.0 < o.along.1 && o.along.0 < c.along.1 && c.up.0 < o.up.1 && o.up.0 < c.up.1) {
            let o = cuts.swap_remove(k);
            let same = o.runs.iter().all(|r| c.runs.contains(r));
            c.along = (c.along.0.min(o.along.0), c.along.1.max(o.along.1));
            c.up = (c.up.0.min(o.up.0), c.up.1.max(o.up.1));
            c.round &= same;
            c.certain &= o.certain;
            c.runs.extend(o.runs);
        }
        out.push(c);
    }
    out
}

/// The holes of one drawing, in its own units and named by its own objects.
/// `tall` is the height of the storey, mm, when its objects say no level.
fn of_storey(d: &Drawing, gap: f64, tall: Option<f64>) -> Vec<Hole> {
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
    let own = |h: Handle| (h, Handle(0));
    let mut out = Vec::new();
    let all = runs(d, mm);
    for e in d.model.iter().filter(|e| !d.hidden_by_level(e)) {
        let floor = floor_of(d, e);
        if let (Some(w), EntityKind::Insert(i)) = (wall_of(e), &e.kind)
            && !all.is_empty()
        {
            let place = wall_place(i);
            let path: Vec<Vec2> = w.centreline().iter().map(|p| place.to_world(*p)).collect();
            let (open, top, thick) = (openings_of(d, e.handle, &w, &path), w.units.to_units(w.height) * mm, w.thickness() * mm);
            for piece in wall_pieces(&w, &place) {
                let (dir, n) = (piece.dir, piece.dir.perp());
                let middle = piece.quad.iter().fold(Vec2::ZERO, |s, q| s + *q) / 4.0;
                let cut = |r: &Run| {
                    let ((a, b), len) = (r.ends, r.ends.0.dist(r.ends.1));
                    // One straight up or down goes through no wall: its hole is in a slab.
                    if len * mm <= 30.0 && (r.lows.1 - r.lows.0).abs() >= 100.0 {
                        return None;
                    }
                    let (from, to) = ((a - middle).dot(n), (b - middle).dot(n));
                    // From one side of the middle of the wall to the other: a run cut in two there counts once.
                    if (from <= 0.0) == (to <= 0.0) {
                        return None;
                    }
                    let t = from / (from - to);
                    let along = (a + (b - a) * t - piece.a).dot(dir);
                    let low = r.lows.0 + (r.lows.1 - r.lows.0) * t;
                    let (sin, cos) = ((to - from).abs() / len, ((b - a).dot(dir) / len).abs());
                    if !(0.0..=piece.len).contains(&along) || sin < ALONG || low >= top || low + r.tall <= 0.0 {
                        return None;
                    }
                    let axis = (low + r.tall / 2.0) / mm;
                    if open.iter().any(|o| o.0 == piece.seg && (o.1..=o.2).contains(&along) && (o.3..=o.4).contains(&axis)) {
                        return None;
                    }
                    // Askew, it takes more of the wall.
                    let half = (r.wide / sin + thick * cos / sin) / 2.0 + gap;
                    let round = r.round && cos < 0.1;
                    let (at, up) = (along * mm, (low - gap, low + r.tall + gap));
                    Some(Cut { along: (at - half, at + half), up, round, runs: vec![(r.handle, r.body)], certain: r.certain })
                };
                let on = storey(floor);
                for c in merged(all.iter().filter(|r| r.floor == on).filter_map(cut).collect()) {
                    let at = middle + dir * ((c.along.0 + c.along.1) / 2.0 / mm - (middle - piece.a).dot(dir));
                    out.push(Hole {
                        wall: Some(own(e.handle)),
                        runs: c.runs.into_iter().map(|(h, b)| (own(h), b)).collect(),
                        at: at.to3(floor + (c.up.0 + c.up.1) / 2.0 / mm),
                        width_mm: c.along.1 - c.along.0,
                        height_mm: c.up.1 - c.up.0,
                        round: c.round,
                        bottom_mm: c.up.0,
                        thick_mm: thick,
                        certain: c.certain,
                    });
                }
            }
        }
        let tall = storey_height(d, e).or(tall);
        out.extend(shaft(e, floor, tall, mm).into_iter().flatten().flatten());
        out.extend(climb(e, floor, tall, gap, mm).into_iter().flatten().flatten());
        out.extend(upright(d, e, floor, tall, gap, mm).into_iter().flatten().flatten());
    }
    out
}

/// The height of the storey `e` is on, mm.
fn storey_height(d: &Drawing, e: &Entity) -> Option<f64> {
    d.level(&level_of(e)?).map(|l| l.height_mm).filter(|h| *h > 0.0)
}

/// The holes of a shaft: in the slab over its storey when it goes up, in the one under it when it goes down.
fn shaft(e: &Entity, floor: f64, tall: Option<f64>, mm: f64) -> Option<[Option<Hole>; 2]> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let (outline, (above, below), height, body) = if let Some(r) = any_riser_of(e) {
        (r.outline.clone(), riser_sides(&r), r.height_mm, if r.is_cable() { Body::Trunking } else { Body::Duct })
    } else {
        let r = pipe_riser_of(e)?;
        (r.outline.clone(), pipe_sides(&r), r.height_mm, Body::Pipe)
    };
    let place = wall_place(i);
    let ring: Vec<Vec2> = outline.iter().map(|p| place.to_world(*p)).collect();
    // Measured along its first side.
    let way = ring.windows(2).map(|w| w[1] - w[0]).find(|v| v.len() > 1e-9).map(|v| v / v.len())?;
    let span = |ax: Vec2| ring.iter().map(|p| p.dot(ax)).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
    let ((x0, x1), (y0, y1)) = (span(way), span(way.perp()));
    let at = way * ((x0 + x1) / 2.0) + way.perp() * ((y0 + y1) / 2.0);
    let over = tall.or(height).unwrap_or(DEFAULT_ALTITUDE_MM) / mm;
    let hole = |z: f64| Hole {
        wall: None,
        runs: vec![((e.handle, Handle(0)), body)],
        at: at.to3(floor + z),
        width_mm: (x1 - x0) * mm,
        height_mm: (y1 - y0) * mm,
        round: false,
        bottom_mm: 0.0,
        thick_mm: 0.0,
        certain: true,
    };
    Some([above.then(|| hole(over)), below.then(|| hole(0.0))])
}

/// The holes of a vertical length of trunking: in the slab over its storey, in the one under it, when it goes that far.
fn climb(e: &Entity, floor: f64, tall: Option<f64>, gap: f64, mm: f64) -> Option<[Option<Hole>; 2]> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let p = trunking_of(e)?;
    let (low, rise) = (p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM), p.rise_mm?);
    let at = wall_place(i).to_world(Vec2::new(0.0, p.height_mm / 2.0 / mm));
    let hole = |z: f64| Hole {
        wall: None,
        runs: vec![((e.handle, Handle(0)), Body::Trunking)],
        at: at.to3(floor + z / mm),
        width_mm: p.width_mm + 2.0 * gap,
        height_mm: p.height_mm + 2.0 * gap,
        round: false,
        bottom_mm: 0.0,
        thick_mm: 0.0,
        certain: p.level_mm.is_some(),
    };
    let over = tall.filter(|t| low.max(low + rise) > *t && low.min(low + rise) < *t);
    let under = (low.min(low + rise) < 0.0 && low.max(low + rise) > 0.0).then_some(0.0);
    Some([over.map(hole), under.map(hole)])
}

/// The holes of a duct or a pipe straight up or down: in the slabs it goes through, as for a length of trunking.
fn upright(d: &Drawing, e: &Entity, floor: f64, tall: Option<f64>, gap: f64, mm: f64) -> Option<[Option<Hole>; 2]> {
    let (body, (a, b), (low, high), (wide, deep), round, certain) = if let Some((p, a, b)) = d.duct_ends(e.handle) {
        let round = p.shape == cadcraft_doc::DuctShape::Round;
        (Body::Duct, (a, b), (p.altitude_mm()?, p.end_level_mm?), (p.plan_width_mm(), p.plan_depth_mm()), round, p.is_vertical())
    } else {
        let (p, a, b) = d.pipe_ends(e.handle)?;
        let deep = p.outer_diameter_mm().max(p.dn_mm).max(p.gas_dn_mm) + 2.0 * p.insulation_mm;
        (Body::Pipe, (a, b), (p.level_mm?, p.end_level_mm?), (p.plan_width_mm(), deep), p.plan_width_mm() <= deep * 1.2, p.is_vertical())
    };
    if !certain {
        return None;
    }
    let hole = |z: f64| Hole {
        wall: None,
        runs: vec![((e.handle, Handle(0)), body)],
        at: ((a + b) / 2.0).to3(floor + z / mm),
        width_mm: wide + 2.0 * gap,
        height_mm: deep + 2.0 * gap,
        round,
        bottom_mm: 0.0,
        thick_mm: 0.0,
        certain: true,
    };
    let over = tall.filter(|t| low.max(high) > *t && low.min(high) < *t);
    let under = (low.min(high) < 0.0 && low.max(high) > 0.0).then_some(0.0);
    Some([over.map(hole), under.map(hole)])
}

/// The holes `d` and its attached storeys need, with `gap_mm` free around what goes through, storey by storey. As in the 3D view, a level the plan
/// leaves out is left out here.
pub fn holes(d: &Drawing, gap_mm: f64) -> Vec<Hole> {
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
    let mut found = of_storey(d, gap_mm, None);
    let storeys: Vec<_> = d.model.iter().filter(|e| !d.hidden_by_level(e)).collect();
    let attached = storeys.into_par_iter().filter_map(|e| {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let b = d.block(&i.block).filter(|b| b.xref_path.is_some())?;
        let base = floor_of(d, e) + i.insert.z;
        let (sn, cs) = i.rotation.sin_cos();
        let mut own = of_storey(&block_drawing(d, b, level_of(e).is_some()), gap_mm, storey_height(d, e));
        for h in &mut own {
            let v = Vec2::new((h.at.x - b.base.x) * i.scale.x, (h.at.y - b.base.y) * i.scale.y);
            h.at = Vec3::new(i.insert.x + v.x * cs - v.y * sn, i.insert.y + v.x * sn + v.y * cs, base + h.at.z * i.scale.z);
            let inner = |k: Key| (e.handle, k.0);
            h.wall = h.wall.map(inner);
            h.runs.iter_mut().for_each(|r| r.0 = inner(r.0));
        }
        Some(own)
    });
    found.extend(attached.collect::<Vec<_>>().into_iter().flatten());
    // The shaft that goes up from a storey and down from the next is one hole.
    let mut out: Vec<Hole> = Vec::new();
    for h in found {
        let same = |o: &Hole| {
            o.wall.is_none()
                && h.runs.first().map(|r| r.1) == o.runs.first().map(|r| r.1)
                && o.at.xy().dist(h.at.xy()) * mm < SAME_MM
                && (o.at.z - h.at.z).abs() * mm < 1000.0
        };
        if h.wall.is_some() || !out.iter().any(same) {
            out.push(h);
        }
    }
    out.truncate(MAX_HOLES);
    out
}
