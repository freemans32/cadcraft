//! What the drawn slabs change to the losses of a room: under a roof slab, or on a floor slab, whose layers are known, the U is that of the layers in
//! place of the table's. A value given by hand is before both.
//!
//! A roof slab is also an answer to « what is above the rooms »: until somebody says it, the rooms under one lose through it. A floor slab is not: one
//! is drawn in every storey, and nothing in it says that the storey below is cold.
//!
//! Under or over a heated room of another storey, nothing is lost.

use cadcraft_geom::{Bounds2, Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::{FloorOver, HeatLoadSettings, HeatRoof, Rooms, ValueSource};
use crate::ventilation::slab::block_to_world;
use crate::ventilation::{CeilingSupport, SlabKind, ceiling_of, middle_of, slab_of, slab_style_u};
use crate::{ComponentFunction, Drawing, EntityKind, Handle, WallComponent, WallStyle};

/// A room is looked at in this many points along each side of its box.
const POINTS: usize = 24;
/// The resistance of the still air on each side of a ceiling, m².K/W.
const STILL_AIR: f64 = 0.10;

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

/// What is over (or under) a room, as shares of it: each slab, the rooms of the other storeys, and those of them that are heated.
#[derive(Default)]
struct Shares {
    slabs: Vec<(usize, f64)>,
    covered: f64,
    heated: f64,
}

/// The roof, or the lowest floor, of a room.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cover {
    /// The area that loses, m², and its U added up, W/K.
    pub m2: f64,
    pub ua: f64,
    /// What is under (or over) a heated room of another storey, m², which loses nothing, and under (or over) any room, heated or not.
    pub shared_m2: f64,
    pub rooms_m2: f64,
    /// Each style that gave its U, with its area, m².
    pub styles: Vec<(WallStyle, f64, f64)>,
}

/// The slabs of model space whose layers are known.
pub(crate) struct Slabs {
    slabs: Vec<Slab>,
    levels: Vec<f64>,
}

/// Puts before the roof slabs the ceilings with an insulation of their own: under a roof space they are what the rooms lose through, under a roof slab whose
/// layers are known the two add up. One under a floor changes nothing.
fn insulated_ceilings(d: &Drawing, s: &HeatLoadSettings, slabs: &mut Vec<Slab>) {
    let mut found = Vec::new();
    for e in d.model.iter() {
        let (EntityKind::Insert(i), Some(c)) = (&e.kind, ceiling_of(e)) else { continue };
        let (r, Some(b)) = (c.study().r, &c.build) else { continue };
        let outline: Vec<Vec2> = c.outline.iter().map(|q| block_to_world(i, *q)).collect();
        let (Some(middle), true) = (middle_of(&outline), r > 0.0) else { continue };
        let level_mm = d.level_elevation_mm(e);
        let above = slabs
            .iter()
            .filter(|x| x.roof && x.level_mm >= level_mm - 1.0 && point_in_polygon(&x.outline, middle))
            .min_by(|x, y| x.level_mm.total_cmp(&y.level_mm));
        let under_roof = matches!(b.above.support, CeilingSupport::Trusses | CeilingSupport::Rafters) || s.roof != HeatRoof::None;
        if above.is_none() && !under_roof {
            continue;
        }
        let u = above.map_or(1.0 / (r + 2.0 * STILL_AIR), |x| 1.0 / (r + 1.0 / x.u));
        let layer = WallComponent::new(b.insulation.label(), b.insulation_mm, ComponentFunction::Insulation);
        let mut style = above.map_or_else(
            || WallStyle { name: String::new(), description: String::new(), components: Vec::new(), default_height: 2500.0, glazed_above_mm: None },
            |x| x.style.clone(),
        );
        style.name = c.name.clone();
        style.components.push(layer);
        let bounds = Bounds2::from_points(outline.iter().copied());
        found.push(Slab { roof: true, outline, bounds, level_mm, style, u });
    }
    // Of two at the same level, the first is taken.
    found.append(slabs);
    *slabs = found;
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
        insulated_ceilings(d, s, &mut slabs);
        let level = |h: Handle| d.entity(h).map_or(0.0, |e| d.level_elevation_mm(e));
        let levels: Vec<f64> = rooms.iter().map(|r| level(r.0)).collect();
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

    /// The room of another storey right over (or under) point `p` of room `k`, among `others`.
    fn room_at(&self, rooms: &Rooms, k: usize, others: &[usize], p: Vec2) -> Option<usize> {
        let own = self.levels.get(k).copied()?;
        others
            .iter()
            .filter(|i| rooms.get(**i).is_some_and(|r| point_in_polygon(&r.2, p)))
            .filter_map(|i| Some((*i, (self.levels.get(*i)? - own).abs())))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The share of room `k` that is over heated rooms of the storeys below.
    pub fn over_heated(&self, rooms: &Rooms, k: usize) -> f64 {
        self.shares(rooms, k, false).heated
    }

    /// The share of room `k` each slab covers, and that the rooms of the other storeys do.
    // shortcut: counted on a grid of points, exact for a room wholly under one slab and within a few per cent otherwise; clip the outlines if it matters.
    fn shares(&self, rooms: &Rooms, k: usize, roof: bool) -> Shares {
        let (Some((_, _, outline, _)), Some(own)) = (rooms.get(k), self.levels.get(k)) else { return Shares::default() };
        let b = Bounds2::from_points(outline.iter().copied());
        // The rooms of the storeys over it (or under it) that may be there.
        let beyond = |l: f64| if roof { l - own > 1.0 } else { own - l > 1.0 };
        let near = |r: &Vec<Vec2>| {
            let o = Bounds2::from_points(r.iter().copied());
            o.min.x < b.max.x && b.min.x < o.max.x && o.min.y < b.max.y && b.min.y < o.max.y
        };
        let others: Vec<usize> = self.levels.iter().zip(rooms).enumerate().filter(|(_, (l, r))| beyond(**l) && near(&r.2)).map(|(i, _)| i).collect();
        if others.is_empty() && !self.slabs.iter().any(|s| s.roof == roof) {
            return Shares::default();
        }
        let (mut covered, mut heated) = (0_usize, 0_usize);
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut inside = 0_usize;
        for n in 0..POINTS * POINTS {
            let at = |n: usize| (n as f64 + 0.5) / POINTS as f64;
            let p = Vec2::new(b.min.x + b.width() * at(n % POINTS), b.min.y + b.height() * at(n / POINTS));
            if !point_in_polygon(outline, p) {
                continue;
            }
            inside += 1;
            if let Some(r) = self.room_at(rooms, k, &others, p).and_then(|i| rooms.get(i)) {
                covered += 1;
                if r.1.options.heated {
                    heated += 1;
                    continue;
                }
            }
            if let Some(i) = self.at(rooms, k, p, roof) {
                match found.iter_mut().find(|f| f.0 == i) {
                    Some(f) => f.1 += 1,
                    None => found.push((i, 1)),
                }
            }
        }
        let share = |n: usize| n as f64 / inside.max(1) as f64;
        Shares { slabs: found.into_iter().map(|(i, n)| (i, share(n))).collect(), covered: share(covered), heated: share(heated) }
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

    fn cover(&self, shares: Shares, (area, counted): (f64, bool), u: super::Coefficient, loses: &dyn Fn(f64) -> f64) -> Cover {
        let plain = loses(u.value);
        let under: f64 = shares.slabs.iter().map(|s| s.1).sum();
        let rest = if counted { (1.0 - shares.heated - under).max(0.0) * area } else { 0.0 };
        let mut c = Cover { m2: rest, ua: rest * plain, shared_m2: shares.heated * area, rooms_m2: shares.covered * area, styles: Vec::new() };
        for (i, share) in shares.slabs {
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
