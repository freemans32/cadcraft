//! What the drawn slabs change to the losses of a room: under a roof slab, or on a floor slab, whose layers are known, the U is that of the layers in
//! place of the table's. A value given by hand is before both.
//!
//! A roof slab is also an answer to « what is above the rooms »: until somebody says it, the rooms under one lose through it. A floor slab is not: one
//! is drawn in every storey, and nothing in it says that the storey below is cold.

use cadcraft_geom::{Bounds2, Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::{FloorOver, HeatLoadSettings, HeatRoof, Rooms, ValueSource};
use crate::ventilation::slab::block_to_world;
use crate::ventilation::{SlabKind, slab_of, slab_style_u};
use crate::{Drawing, EntityKind, Handle, WallStyle};

/// A room is looked at in this many points along each side of its box.
const POINTS: usize = 24;

/// A slab style that gave its U to the losses, and the area of rooms it was counted over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlabUse {
    pub roof: bool,
    pub style: String,
    pub u: f64,
    pub area_m2: f64,
}

struct Slab {
    roof: bool,
    outline: Vec<Vec2>,
    bounds: Bounds2,
    level_mm: f64,
    style: WallStyle,
    u: f64,
}

/// The roof, or the lowest floor, of a room.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cover {
    /// The area that loses, m², and its U added up, W/K.
    pub m2: f64,
    pub ua: f64,
    /// Each style that gave its U, with its area, m².
    pub styles: Vec<(WallStyle, f64, f64)>,
}

/// The slabs of model space whose layers are known.
pub(crate) struct Slabs {
    slabs: Vec<Slab>,
    levels: Vec<f64>,
}

impl Slabs {
    pub fn of(d: &Drawing, rooms: &Rooms, s: &HeatLoadSettings) -> Slabs {
        let mut slabs = Vec::new();
        for e in d.model.iter() {
            let (EntityKind::Insert(i), Some(p)) = (&e.kind, slab_of(e)) else { continue };
            let roof = p.kind == SlabKind::Roof;
            let sheltered = if roof { s.roof == HeatRoof::Attic } else { s.floor_over == FloorOver::CrawlSpace };
            let Some((style, u)) = p.style.as_ref().and_then(|st| Some((st.clone(), slab_style_u(st, p.kind, sheltered)?))) else { continue };
            // The walls' outline, not the edge: what stands out beyond the walls loses nothing.
            let outline: Vec<Vec2> = p.outline.iter().map(|q| block_to_world(i, *q)).collect();
            let bounds = Bounds2::from_points(outline.iter().copied());
            slabs.push(Slab { roof, outline, bounds, level_mm: d.level_elevation_mm(e), style, u });
        }
        let level = |h: Handle| d.entity(h).map_or(0.0, |e| d.level_elevation_mm(e));
        let levels = if slabs.is_empty() { Vec::new() } else { rooms.iter().map(|r| level(r.0)).collect() };
        Slabs { slabs, levels }
    }

    /// The slab over (or under) point `p` of room `k`: the nearest above its level (or below it) with no other room between them.
    fn at(&self, rooms: &Rooms, k: usize, p: Vec2, roof: bool) -> Option<usize> {
        let own = self.levels.get(k).copied()?;
        // Upwards for a roof, downwards for a floor.
        let from = |level: f64| if roof { level - own } else { own - level };
        let covers = |s: &Slab| s.roof == roof && from(s.level_mm) >= -1.0 && s.bounds.contains(p) && point_in_polygon(&s.outline, p);
        let (i, far) =
            self.slabs.iter().enumerate().filter(|(_, s)| covers(s)).map(|(i, s)| (i, from(s.level_mm))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let between = self.levels.iter().zip(rooms).any(|(l, r)| from(*l) > 1.0 && from(*l) <= far + 1.0 && point_in_polygon(&r.2, p));
        (!between).then_some(i)
    }

    /// The share of room `k` each slab covers.
    // shortcut: counted on a grid of points, exact for a room wholly under one slab and within a few per cent otherwise; clip the outlines if it matters.
    fn shares(&self, rooms: &Rooms, k: usize, roof: bool) -> Vec<(usize, f64)> {
        let Some((_, _, outline)) = rooms.get(k).filter(|_| self.slabs.iter().any(|s| s.roof == roof)) else { return Vec::new() };
        let b = Bounds2::from_points(outline.iter().copied());
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut inside = 0_usize;
        for n in 0..POINTS * POINTS {
            let at = |n: usize| (n as f64 + 0.5) / POINTS as f64;
            let p = Vec2::new(b.min.x + b.width() * at(n % POINTS), b.min.y + b.height() * at(n / POINTS));
            if !point_in_polygon(outline, p) {
                continue;
            }
            inside += 1;
            if let Some(i) = self.at(rooms, k, p, roof) {
                match found.iter_mut().find(|f| f.0 == i) {
                    Some(f) => f.1 += 1,
                    None => found.push((i, 1)),
                }
            }
        }
        found.into_iter().map(|(i, n)| (i, n as f64 / inside as f64)).collect()
    }

    /// The roof of room `k`, of `area` m², `u` being the U of the settings.
    pub fn roof(&self, rooms: &Rooms, k: usize, area: f64, s: &HeatLoadSettings, u: super::Coefficient) -> Cover {
        let counted = s.roof != HeatRoof::None;
        if !counted && s.roof_chosen {
            return Cover::default();
        }
        self.cover(self.shares(rooms, k, true), (area, counted), u, &|u| u)
    }

    /// The lowest floor of room `k`, `loses` giving what a floor of some U really loses with (over the ground, a crawl space).
    pub fn floor(&self, rooms: &Rooms, k: usize, area: f64, s: &HeatLoadSettings, u: super::Coefficient, loses: &dyn Fn(f64) -> f64) -> Cover {
        if !s.ground_floor {
            return Cover::default();
        }
        self.cover(self.shares(rooms, k, false), (area, true), u, loses)
    }

    fn cover(&self, shares: Vec<(usize, f64)>, (area, counted): (f64, bool), u: super::Coefficient, loses: &dyn Fn(f64) -> f64) -> Cover {
        let plain = loses(u.value);
        if shares.is_empty() {
            let m2 = if counted { area } else { 0.0 };
            return Cover { m2, ua: m2 * plain, styles: Vec::new() };
        }
        let under: f64 = shares.iter().map(|s| s.1).sum();
        let rest = if counted { (1.0 - under).max(0.0) * area } else { 0.0 };
        let mut c = Cover { m2: rest, ua: rest * plain, styles: Vec::new() };
        for (i, share) in shares {
            let (Some(slab), m2) = (self.slabs.get(i), share * area) else { continue };
            c.m2 += m2;
            if u.source == ValueSource::Typed {
                c.ua += m2 * plain;
            } else {
                c.ua += m2 * loses(slab.u);
                c.styles.push((slab.style.clone(), slab.u, m2));
            }
        }
        c
    }
}

/// Adds what `c` took from the styles to `uses`.
pub(crate) fn add_uses(uses: &mut Vec<SlabUse>, c: &Cover, roof: bool) {
    for (style, u, m2) in &c.styles {
        match uses.iter_mut().find(|x| x.roof == roof && x.style == style.name && x.u == *u) {
            Some(x) => x.area_m2 += m2,
            None => uses.push(SlabUse { roof, style: style.name.clone(), u: *u, area_m2: *m2 }),
        }
    }
}
