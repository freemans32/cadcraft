//! The stand of a unit laid on a roof: a frame on feet for a flat one, a frame that follows the slope for a pitched one, or rubber blocks. It is a setting of the unit, which it
//! follows when the unit is moved, turned or resized. One rule says where its rails and its feet are, for the plan, the take-off and the 3D view.

use cadcraft_geom::{Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::slab::block_to_world;
use super::{AhuKind, HvacPiece, HvacUnits, PartKind, SUPPORT_FOOT_MM, SUPPORT_LAYER, SUPPORT_SPACING_MM, SupportQuantity, invalid, v3};
use crate::{Drawing, Entity, EntityKind, Handle, Insert, Line, Result};

/// The heights a stand can be asked, mm: from the roof to the underside of the unit.
pub const STAND_HEIGHT_MM: (f64, f64) = (100.0, 5000.0);
/// The greatest distance between two feet until the user gives theirs, mm. No source was read for it: it is shown as to confirm.
pub const STAND_SPACING_MM: f64 = 2000.0;
/// The steepest roof a stand is made for, degrees.
pub const MAX_STAND_SLOPE_DEG: f64 = 60.0;
/// How far the rails go beyond the unit, mm.
const BEYOND_MM: f64 = 50.0;
/// How far the bars laid on a pitched roof go beyond the arms, mm.
const BAR_MM: f64 = 150.0;
/// A deck this far under the zero of a level is still the one its units stand on, mm: a roof slab falls towards its outlets.
const BELOW_ZERO_MM: f64 = 1000.0;
/// How far over the underside of a unit that has no stand yet the deck it is to stand on may be, mm.
const IN_THE_DECK_MM: f64 = 500.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StandKind {
    /// Rails and cross rails on posts, each on a foot laid on a flat roof or on the ground.
    #[default]
    Feet,
    /// Two arms that make up for the slope, on two bars laid across a pitched roof.
    Pitched,
    /// Blocks of recycled rubber laid on a flat roof or on the ground, each with an aluminium rail on top the unit is bolted to.
    Rubber,
}

/// A block of [`StandKind::Rubber`]: a size that is sold.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RubberBlock {
    /// Its length and its height in all, mm: how a command and a file name it.
    pub key: &'static str,
    pub length_mm: f64,
    pub width_mm: f64,
    /// The block with its rail, without what raises it.
    pub block_mm: f64,
    /// The plain rubber block under it, 0 for none.
    pub raise_mm: f64,
    /// The most it bears, kg. The sheets of four sellers were read and do not agree: these are the lowest, to be checked with the maker.
    pub load_kg: f64,
}

/// The rail on a rubber block, mm wide and high; its top is the top of the block.
pub const RUBBER_RAIL_MM: (f64, f64) = (40.0, 20.0);

/// The rubber blocks, the low ones first.
pub const RUBBER_BLOCKS: [RubberBlock; 9] = [
    rubber("250x50", 250.0, (130.0, 50.0, 0.0), 82.0),
    rubber("400x50", 400.0, (130.0, 50.0, 0.0), 128.0),
    rubber("500x50", 500.0, (130.0, 50.0, 0.0), 134.0),
    rubber("250x95", 250.0, (180.0, 95.0, 0.0), 82.0),
    rubber("400x95", 400.0, (180.0, 95.0, 0.0), 128.0),
    rubber("600x95", 600.0, (180.0, 95.0, 0.0), 224.0),
    rubber("1000x95", 1000.0, (180.0, 95.0, 0.0), 295.0),
    rubber("600x215", 600.0, (180.0, 95.0, 120.0), 224.0),
    rubber("1000x215", 1000.0, (180.0, 95.0, 120.0), 295.0),
];

const fn rubber(key: &'static str, length_mm: f64, (width_mm, block_mm, raise_mm): (f64, f64, f64), load_kg: f64) -> RubberBlock {
    RubberBlock { key, length_mm, width_mm, block_mm, raise_mm, load_kg }
}

impl RubberBlock {
    pub fn height_mm(&self) -> f64 {
        self.block_mm + self.raise_mm
    }

    pub fn parse(t: &str) -> Option<RubberBlock> {
        let t: String = t.to_lowercase().replace('\u{d7}', "x").chars().filter(|c| !c.is_whitespace()).collect();
        RUBBER_BLOCKS.into_iter().find(|b| b.key == t)
    }

    /// The block for a unit `across` deep when none is chosen: the shortest of the usual height that is as long, else the longest.
    fn fitting(across: f64) -> RubberBlock {
        let usual = |b: &&RubberBlock| b.block_mm == 95.0 && b.raise_mm == 0.0;
        let longest = RUBBER_BLOCKS[6];
        RUBBER_BLOCKS.iter().filter(usual).find(|b| b.length_mm >= across).copied().unwrap_or(longest)
    }
}

impl StandKind {
    pub const ALL: [StandKind; 3] = [StandKind::Feet, StandKind::Pitched, StandKind::Rubber];

    pub fn key(self) -> &'static str {
        match self {
            StandKind::Feet => "feet",
            StandKind::Pitched => "pitched",
            StandKind::Rubber => "rubber",
        }
    }

    /// Its name in a take-off and in the interface.
    pub fn name(self) -> &'static str {
        match self {
            StandKind::Feet => "Frame on feet",
            StandKind::Pitched => "Frame for a pitched roof",
            StandKind::Rubber => "Rubber blocks with a rail",
        }
    }

    pub fn parse(t: &str) -> Option<StandKind> {
        StandKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(t.trim()))
    }

    /// The height a stand starts with, mm; on rubber blocks the one of the block counts ([`UnitStand::rubber_block`]).
    pub fn starting_height_mm(self) -> f64 {
        match self {
            StandKind::Feet => 400.0,
            StandKind::Pitched => 100.0,
            StandKind::Rubber => 95.0,
        }
    }
}

/// The side of the unit the roof falls towards, seen from above with the unit not turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Downhill {
    #[default]
    Front,
    Right,
    Back,
    Left,
}

impl Downhill {
    pub const ALL: [Downhill; 4] = [Downhill::Front, Downhill::Right, Downhill::Back, Downhill::Left];

    pub fn key(self) -> &'static str {
        match self {
            Downhill::Front => "front",
            Downhill::Right => "right",
            Downhill::Back => "back",
            Downhill::Left => "left",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Downhill::Front => "Front",
            Downhill::Right => "Right",
            Downhill::Back => "Back",
            Downhill::Left => "Left",
        }
    }

    pub fn parse(t: &str) -> Option<Downhill> {
        Downhill::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(t.trim()))
    }

    /// The way down in the unit's own axes, one unit long.
    pub fn way(self) -> Vec2 {
        match self {
            Downhill::Front => Vec2::new(0.0, -1.0),
            Downhill::Right => Vec2::new(1.0, 0.0),
            Downhill::Back => Vec2::new(0.0, 1.0),
            Downhill::Left => Vec2::new(-1.0, 0.0),
        }
    }
}

/// The stand a unit has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitStand {
    pub kind: StandKind,
    /// The greatest distance between two feet, mm. `None` until the user gives theirs: a starting value, to confirm, is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing_mm: Option<f64>,
    /// A pitched roof: its slope, degrees, and the side of the unit it falls towards.
    #[serde(default)]
    pub slope_deg: f64,
    /// A pitched roof: how high the unit is over it at its high side, mm; `None` for the starting height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_mm: Option<f64>,
    #[serde(default)]
    pub downhill: Downhill,
    /// The length and the height of the rubber blocks, mm, one of [`RUBBER_BLOCKS`]; `None`: the one that fits the unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rubber_mm: Option<(f64, f64)>,
}

/// The parts of a stand in plan, in the unit's own axes, mm from its centre.
#[derive(Clone, Debug, Default, PartialEq)]
struct Frame {
    rails: Vec<(Vec2, Vec2)>,
    cross: Vec<(Vec2, Vec2)>,
    /// Where it stands on the roof.
    feet: Vec<Vec2>,
    /// Half the size of a foot, zero for none to draw.
    foot: Vec2,
}

/// Places from `-reach` to `reach`, never further apart than `spacing`.
fn spread(reach: f64, spacing: f64) -> Vec<f64> {
    // A span a hair longer than whole steps does not take one more.
    let n = (2.0 * reach / spacing - 1e-6).ceil().clamp(1.0, 1000.0);
    (0..=n as usize).map(|k| reach * (2.0 * k as f64 / n - 1.0)).collect()
}

impl UnitStand {
    /// The rubber block chosen; `None` for the one that fits the unit.
    pub fn chosen_block(&self) -> Option<RubberBlock> {
        self.rubber_mm.and_then(|(l, h)| RUBBER_BLOCKS.into_iter().find(|b| (b.length_mm, b.height_mm()) == (l, h)))
    }

    /// The rubber blocks under a unit of that length and width, mm; `None` for another kind of stand.
    pub fn rubber_block(&self, (length, width): (f64, f64)) -> Option<RubberBlock> {
        (self.kind == StandKind::Rubber).then(|| self.chosen_block().unwrap_or_else(|| RubberBlock::fitting(length.min(width))))
    }

    pub fn validate(&self) -> Result<()> {
        if self.rubber_mm.is_some() && self.chosen_block().is_none() {
            return Err(invalid(format!("The rubber blocks are {}.", RUBBER_BLOCKS.map(|b| b.key).join(", "))));
        }
        if self.spacing_mm.is_some_and(|s| !(s.is_finite() && (SUPPORT_SPACING_MM.0..=SUPPORT_SPACING_MM.1).contains(&s))) {
            return Err(invalid(format!("The spacing of supports is {} to {} mm.", SUPPORT_SPACING_MM.0, SUPPORT_SPACING_MM.1)));
        }
        if !(self.slope_deg.is_finite() && (0.0..=MAX_STAND_SLOPE_DEG).contains(&self.slope_deg)) {
            return Err(invalid(format!("The slope under a stand is 0 to {MAX_STAND_SLOPE_DEG} degrees.")));
        }
        if self.high_mm.is_some_and(|h| !(h.is_finite() && (STAND_HEIGHT_MM.0..=STAND_HEIGHT_MM.1).contains(&h))) {
            return Err(invalid(format!("The height of a stand is {} to {} mm.", STAND_HEIGHT_MM.0, STAND_HEIGHT_MM.1)));
        }
        Ok(())
    }

    fn frame(&self, (length, width): (f64, f64)) -> Frame {
        let both = |x: f64| [-x, x];
        // Along the longer side and across it.
        let (u, v, long, short) = if length >= width {
            (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), length, width)
        } else {
            (Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0), width, length)
        };
        match self.kind {
            StandKind::Rubber => {
                let b = self.rubber_block((length, width)).unwrap_or(RUBBER_BLOCKS[6]);
                let half = b.length_mm / 2.0;
                let along = spread(
                    (long / 2.0 - BEYOND_MM - b.width_mm / 2.0).max(b.width_mm / 2.0),
                    self.spacing_mm.unwrap_or(STAND_SPACING_MM).max(b.width_mm),
                );
                // A block much shorter than the unit is deep goes under each side of it.
                let across = if b.length_mm >= 0.7 * short { vec![0.0] } else { spread((short / 2.0 - half).max(half), f64::MAX) };
                let feet: Vec<Vec2> = along.iter().flat_map(|x| across.iter().map(move |y| u * *x + v * *y)).collect();
                Frame {
                    rails: feet.iter().map(|p| (*p - v * half, *p + v * half)).collect(),
                    cross: Vec::new(),
                    feet,
                    foot: if length >= width { Vec2::new(b.width_mm / 2.0, half) } else { Vec2::new(half, b.width_mm / 2.0) },
                }
            }
            StandKind::Feet => {
                // The rails go along the longer side.
                let spacing = self.spacing_mm.unwrap_or(STAND_SPACING_MM).max(SUPPORT_FOOT_MM);
                let (end, side) = (long / 2.0 + BEYOND_MM, (short / 2.0 + BEYOND_MM).max(SUPPORT_FOOT_MM / 2.0));
                // Two feet side by side never overlap.
                let along = spread((end - SUPPORT_FOOT_MM / 2.0).max(SUPPORT_FOOT_MM / 2.0), spacing);
                let across = spread(side, spacing);
                Frame {
                    rails: across.iter().map(|y| (v * *y - u * end, v * *y + u * end)).collect(),
                    cross: along.iter().map(|x| (u * *x - v * side, u * *x + v * side)).collect(),
                    feet: along.iter().flat_map(|x| across.iter().map(move |y| u * *x + v * *y)).collect(),
                    foot: Vec2::new(SUPPORT_FOOT_MM / 2.0, SUPPORT_FOOT_MM / 2.0),
                }
            }
            StandKind::Pitched => {
                let s = self.downhill.way();
                let t = s.perp();
                let of = |w: Vec2| w.x.abs() * length + w.y.abs() * width;
                let (end, arm) = (of(s) / 2.0 + BEYOND_MM, (of(t) / 2.0 - 2.0 * BEYOND_MM).max(BEYOND_MM));
                Frame {
                    rails: both(arm).map(|y| (t * y - s * end, t * y + s * end)).to_vec(),
                    cross: both(end).map(|x| (s * x - t * (arm + BAR_MM), s * x + t * (arm + BAR_MM))).to_vec(),
                    feet: both(end).into_iter().flat_map(|x| both(arm).map(|y| s * x + t * y)).collect(),
                    foot: Vec2::ZERO,
                }
            }
        }
    }

    /// How far the stand goes beyond the front and the back of the unit in plan, mm.
    pub(super) fn beyond_mm(&self, size: (f64, f64)) -> f64 {
        let f = self.frame(size);
        let bars = f.rails.iter().chain(&f.cross).flat_map(|r| [r.0.y.abs(), r.1.y.abs()]);
        bars.chain(f.feet.iter().map(|p| p.y.abs() + f.foot.y)).fold(0.0, f64::max) - size.1 / 2.0
    }

    /// The stand in plan, in the unit's own axes.
    pub(super) fn pieces(&self, size: (f64, f64), units: HvacUnits) -> Vec<HvacPiece> {
        let f = self.frame(size);
        let line = |(a, b): (Vec2, Vec2)| HvacPiece {
            layer: SUPPORT_LAYER,
            kind: EntityKind::Line(Line { a: v3(a * units.to_units(1.0)), b: v3(b * units.to_units(1.0)) }),
        };
        let mut out: Vec<HvacPiece> = f.rails.into_iter().chain(f.cross).map(line).collect();
        if f.foot != Vec2::ZERO {
            let (w, h) = (f.foot.x, f.foot.y);
            for p in f.feet {
                let c = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| p + Vec2::new(x, y));
                out.extend((0..4).map(|k| line((c[k], c[(k + 1) % 4]))));
            }
        }
        out
    }
}

/// Where a stand rests: its place in the drawing and the height of what is under it, mm above the zero of the unit's level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandFoot {
    pub at: Vec2,
    pub deck_mm: f64,
}

/// The stand of a unit in drawing coordinates.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandPlace {
    pub kind: StandKind,
    /// The bars under the unit: the rails of a frame on feet; the arms of a pitched one, from the high end to the low one; the rail on each rubber block,
    /// as long as the block.
    pub rails: Vec<(Vec2, Vec2)>,
    /// The bars across the rails: on them for a frame on feet; laid on the roof for a pitched one, the high one first; none on rubber blocks.
    pub cross: Vec<(Vec2, Vec2)>,
    /// The feet; the ends of the arms of a pitched frame, the two high ones first, in the order of the arms; the middle of each
    /// rubber block, in the order of the rails.
    pub feet: Vec<StandFoot>,
    /// The underside of the unit, mm above the zero of its level, and how high it is over the highest foot.
    pub low_mm: f64,
    pub height_mm: f64,
    /// What each foot bears when the unit's weight is known and evenly shared, kg.
    pub load_kg: Option<f64>,
    /// The blocks of [`StandKind::Rubber`].
    pub block: Option<RubberBlock>,
}

/// What a unit can stand on: the top of a slab or a roof.
#[derive(Clone, Debug)]
pub struct Deck {
    insert: Insert,
    outline: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
    /// Its height, mm, is the least of `g · p + c`, `p` in the block.
    terms: Vec<(Vec2, f64)>,
    /// The height of its level, mm.
    floor_mm: f64,
}

impl Deck {
    /// Its height at `at`, mm above the drawing's zero, and how it rises there (mm for a mm, in the drawing's axes).
    fn at(&self, at: Vec2, mm_per_unit: f64) -> Option<(f64, Vec2)> {
        let p = super::slab::world_to_block(&self.insert, at)?;
        if !point_in_polygon(&self.outline, p) || self.holes.iter().any(|h| point_in_polygon(h, p)) {
            return None;
        }
        let (z, g) = self.terms.iter().map(|(g, c)| (g.dot(p) + c, *g)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        // How far one goes in the block for one unit each way in the drawing: an insert that is scaled flattens its slope or steepens it.
        let rise = |way: Vec2| super::slab::world_to_block(&self.insert, at + way).map(|q| g.dot(q - p));
        let turned = Vec2::new(rise(Vec2::new(1.0, 0.0))?, rise(Vec2::new(0.0, 1.0))?);
        Some((self.floor_mm + z, turned * (1.0 / mm_per_unit)))
    }
}

/// What a stand needs of the unit on it.
struct Stood {
    stand: Option<UnitStand>,
    size: (f64, f64),
    low_mm: f64,
    weight_kg: Option<f64>,
}

fn stood(e: &Entity) -> Option<Stood> {
    if let Some(q) = super::equipment_of(e) {
        let low_mm = super::equipment_low(&q);
        return q.kind.takes_stand().then_some(Stood { stand: q.stand, size: (q.length_mm, q.width_mm), low_mm, weight_kg: q.weight_kg });
    }
    if let Some(a) = super::ahu_of(e) {
        let low_mm = a.bottom_mm.unwrap_or(0.0);
        return a.kind.takes_stand().then_some(Stood { stand: a.stand, size: (a.width_mm, a.depth_mm), low_mm, weight_kg: a.weight_kg });
    }
    let p = super::part_of(e).filter(|p| p.kind.takes_stand())?;
    Some(Stood { stand: p.stand, size: (p.length_mm, p.width_mm), low_mm: p.bottom_mm.unwrap_or(0.0), weight_kg: p.weight_kg })
}

impl super::EquipmentKind {
    /// Whether it can be laid on a roof, and so on a stand.
    pub fn takes_stand(self) -> bool {
        self.is_outdoor() || self == super::EquipmentKind::Dehumidifier
    }
}

impl AhuKind {
    /// Whether it can be laid on a stand: a roof fan has its curb, a duct fan hangs.
    pub fn takes_stand(self) -> bool {
        !matches!(self, AhuKind::RoofFan | AhuKind::DuctFan)
    }
}

impl PartKind {
    /// Whether it can be laid on a stand: the pumps, the vessels and what makes heat.
    pub fn takes_stand(self) -> bool {
        matches!(
            self,
            PartKind::Pump
                | PartKind::DoublePump
                | PartKind::ExpansionVessel
                | PartKind::Tank
                | PartKind::DecouplingBottle
                | PartKind::Boiler
                | PartKind::HeatExchanger
        )
    }
}

impl Drawing {
    /// The slabs and the roofs of model space a unit can stand on.
    pub fn decks(&self) -> Vec<Deck> {
        let one = |e: &std::sync::Arc<Entity>| {
            let EntityKind::Insert(i) = &e.kind else { return None };
            let (outline, holes, terms) = if let Some(s) = super::slab_of(e).filter(|s| s.kind != super::SlabKind::Foundation) {
                let toward = Vec2::from_angle(s.slope_direction_deg.to_radians());
                let fall = s.slope_pct / 100.0 * s.units.mm_per_unit;
                let start = s.outline.iter().map(|p| p.dot(toward)).fold(f64::MAX, f64::min);
                (s.edge_outline(), s.holes.clone(), vec![(toward * -fall, s.elevation_mm + start * fall)])
            } else {
                let r = super::roof_of(e)?;
                (r.eaves_outline(), Vec::new(), r.height_terms())
            };
            Some(Deck { insert: i.clone(), outline, holes, terms, floor_mm: self.level_elevation_mm(e) })
        };
        self.model.iter().filter_map(one).collect()
    }

    /// The stand of unit `h`; `None` for what takes none.
    pub fn unit_stand(&self, h: Handle) -> Option<Option<UnitStand>> {
        self.entity(h).and_then(|e| stood(e)).map(|u| u.stand)
    }

    /// The underside of unit `h`, mm above the zero of its level; `None` for what takes no stand.
    pub fn unit_low_mm(&self, h: Handle) -> Option<f64> {
        self.entity(h).and_then(|e| stood(e)).map(|u| u.low_mm)
    }

    /// The length and the width of unit `h` and its underside, mm above the zero of its level; `None` for what is not laid on a floor or a roof.
    pub fn laid_unit(&self, h: Handle) -> Option<((f64, f64), f64)> {
        self.entity(h).and_then(|e| stood(e)).map(|u| (u.size, u.low_mm))
    }

    /// The slab or roof under `at`, below an object `h` that is `low_mm` over the zero of its level: its height over that zero, mm, 0 for none.
    pub fn floor_under(&self, h: Handle, at: Vec2, low_mm: f64) -> f64 {
        self.entity(h).map_or(0.0, |e| self.deck_under(&self.decks(), at, self.level_elevation_mm(e), low_mm))
    }

    /// Gives unit `h` that stand, or takes it away, and puts its underside at `low_mm` when it is given. `Ok(false)` when it takes none.
    pub fn set_unit_stand(&mut self, h: Handle, stand: Option<UnitStand>, low_mm: Option<f64>) -> Result<bool> {
        if let Some(s) = &stand {
            s.validate()?;
        }
        let Some(e) = self.entity(h) else { return Ok(false) };
        let Some(u) = stood(e) else { return Ok(false) };
        if let Some(mut q) = super::equipment_of(e) {
            q.stand = stand;
            q.bottom_mm = low_mm.or(q.bottom_mm);
            self.regenerate_equipment(h, &q)?;
        } else if let Some(mut a) = super::ahu_of(e) {
            a.stand = stand;
            if let Some(low) = low_mm {
                // Its connections go up and down with the unit.
                a.port_levels_mm.iter_mut().flatten().for_each(|l| *l += low - u.low_mm);
                a.bottom_mm = Some(low);
            }
            self.regenerate_ahu(h, &a)?;
        } else if let Some(mut p) = super::part_of(e) {
            p.stand = stand;
            p.bottom_mm = low_mm.or(p.bottom_mm);
            self.regenerate_part(h, &p)?;
        }
        Ok(true)
    }

    /// What is under `at` for a unit of the level at `floor_mm` whose underside is at `low_mm`: the highest deck not over it, else the zero of the level.
    fn deck_under(&self, decks: &[Deck], at: Vec2, floor_mm: f64, low_mm: f64) -> f64 {
        let mm = HvacUnits::of(self).mm_per_unit;
        let tops = decks.iter().filter_map(|d| d.at(at, mm)).map(|(z, _)| z - floor_mm);
        tops.filter(|z| (-BELOW_ZERO_MM..=low_mm + 1.0).contains(z)).reduce(f64::max).unwrap_or(low_mm.min(0.0))
    }

    /// The stand `stand` set for unit `h` and the underside, mm, that puts the unit `height_mm` over what is under it. A pitched frame takes the slope of
    /// the roof drawn there; `None` in the second place when it needs one and there is none.
    pub fn stand_on_deck(&self, h: Handle, mut stand: UnitStand, height_mm: f64, decks: &[Deck]) -> Option<(UnitStand, Option<f64>)> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(u)) = (&e.kind, stood(e)) else { return None };
        let (floor, units) = (self.level_elevation_mm(e), HvacUnits::of(self));
        let place = |p: Vec2| block_to_world(i, p * units.to_units(1.0));
        let centre = place(Vec2::ZERO);
        if stand.kind != StandKind::Pitched {
            // A unit put at the zero of its level may be in the thickness of the roof drawn there.
            let tops = stand.frame(u.size).feet.into_iter().map(|p| self.deck_under(decks, place(p), floor, u.low_mm + IN_THE_DECK_MM));
            return Some((stand, tops.reduce(f64::max).map(|z| z + height_mm)));
        }
        stand.high_mm = Some(height_mm);
        let roofs = decks.iter().filter_map(|d| d.at(centre, units.mm_per_unit)).filter(|(z, g)| *z >= floor - BELOW_ZERO_MM && g.len() > 0.01);
        // The highest one that is not over the unit; for a unit still under them all, the lowest.
        let over = |z: f64| (z - floor - u.low_mm - IN_THE_DECK_MM).max(0.0);
        let best = roofs.min_by(|a, b| over(a.0).total_cmp(&over(b.0)).then(b.0.total_cmp(&a.0)));
        let Some((z, rise)) = best else { return Some((stand, None)) };
        // The side of the unit nearest to the way down, and the slope that way.
        let way = |s: Downhill| (place(s.way()) - centre).normalized();
        stand.downhill = Downhill::ALL.into_iter().max_by(|a, b| way(*a).dot(-rise).total_cmp(&way(*b).dot(-rise)))?;
        let tan = way(stand.downhill).dot(-rise).max(0.0);
        stand.slope_deg = tan.atan().to_degrees().min(MAX_STAND_SLOPE_DEG);
        let high = stand.frame(u.size).feet.first().map_or(0.0, |p| -p.dot(stand.downhill.way()));
        Some((stand, Some(z - floor + tan * high + height_mm)))
    }

    /// The stand of unit `h`: what the 3D view draws, and what the plan and the take-off count. `decks` are the drawing's ([`Drawing::decks`]).
    pub fn stand_of(&self, h: Handle, decks: &[Deck]) -> Option<StandPlace> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let u = stood(e)?;
        let s = u.stand?;
        let f = s.frame(u.size);
        let floor = self.level_elevation_mm(e);
        let place = |p: Vec2| block_to_world(i, p * HvacUnits::of(self).to_units(1.0));
        let down = s.downhill.way();
        let high = f.feet.first().map_or(0.0, |p| p.dot(down));
        let deck = |p: Vec2| match s.kind {
            StandKind::Feet | StandKind::Rubber => self.deck_under(decks, place(p), floor, u.low_mm),
            StandKind::Pitched => u.low_mm - s.high_mm.unwrap_or(s.kind.starting_height_mm()) - (p.dot(down) - high) * s.slope_deg.to_radians().tan(),
        };
        let bars = |v: &[(Vec2, Vec2)]| v.iter().map(|(a, b)| (place(*a), place(*b))).collect();
        let feet: Vec<StandFoot> = f.feet.iter().map(|p| StandFoot { at: place(*p), deck_mm: deck(*p) }).collect();
        Some(StandPlace {
            kind: s.kind,
            rails: bars(&f.rails),
            cross: bars(&f.cross),
            low_mm: u.low_mm,
            height_mm: u.low_mm - feet.iter().map(|f| f.deck_mm).reduce(f64::max).unwrap_or(u.low_mm),
            load_kg: u.weight_kg.map(|w| w / feet.len().max(1) as f64),
            feet,
            block: s.rubber_block(u.size),
        })
    }

    /// The stands of model space as the take-off counts them: the frames by size, then their feet.
    pub(super) fn stand_quantities(&self) -> Vec<SupportQuantity> {
        let mut out = Vec::new();
        for e in self.model.iter() {
            let Some((u, s)) = stood(e).and_then(|u| u.stand.map(|s| (u, s))) else { continue };
            let feet = s.kind == StandKind::Feet;
            let line = |name: &str, size: String, count| SupportQuantity {
                name: name.into(),
                run: "Equipment".into(),
                size,
                spacing_mm: if feet { s.spacing_mm.unwrap_or(STAND_SPACING_MM) } else { 0.0 },
                to_confirm: feet && s.spacing_mm.is_none(),
                count,
            };
            if let Some(b) = s.rubber_block(u.size) {
                let count = s.frame(u.size).feet.len();
                let size = |high: f64| format!("{:.0}x{:.0}x{high:.0}", b.length_mm, b.width_mm);
                out.push(line("Rubber block with its rail", size(b.block_mm), count));
                if b.raise_mm > 0.0 {
                    out.push(line("Block under a rubber block", size(b.raise_mm), count));
                }
                continue;
            }
            out.push(line(s.kind.name(), format!("{:.0}x{:.0}", u.size.0, u.size.1), 1));
            if feet {
                out.push(line("Foot of a frame", format!("{SUPPORT_FOOT_MM:.0}x{SUPPORT_FOOT_MM:.0}"), s.frame(u.size).feet.len()));
            }
        }
        out
    }
}
