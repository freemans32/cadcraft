//! A floor carried by joists: concrete joists with blocks between them under a concrete topping, or wooden joists under a deck. It is a part of the slab, so
//! the slab keeps its outline, its openings and its style; the ceiling under it reads where the joists are.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::metalwork::choices;
use super::{CeilingParams, CeilingSupport, SlabParams, WorkQuantity, invalid};
use crate::Result;

/// How far a joist is from the next, mm, and how wide it is under the blocks.
const SPACING_MM: f64 = 600.0;
const HEEL_MM: f64 = 110.0;
/// The length of a block along the joists, mm.
const BLOCK_LENGTH_MM: f64 = 200.0;
const FOAM_LENGTH_MM: f64 = 1_200.0;
const MAX_JOISTS: usize = 400;

choices! {
    /// What carries a floor.
    JoistKind {
        ConcreteBlocks = "concrete", "Joists and concrete blocks";
        ClayBlocks = "clay", "Joists and clay blocks";
        FoamBlocks = "polystyrene", "Joists and polystyrene blocks";
        Timber = "timber", "Wooden joists";
    }
}

/// The joists of a floor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlabJoists {
    pub kind: JoistKind,
    /// The height of the blocks, or of the wooden joists, mm.
    pub depth_mm: f64,
    /// Between the axes of two joists, mm.
    pub spacing_mm: f64,
    /// The width of a joist seen from below, mm.
    pub width_mm: f64,
    /// The concrete topping over the blocks, or the deck on the joists, mm.
    pub top_mm: f64,
    /// The way they go, degrees; `None`: the short way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_deg: Option<f64>,
}

impl SlabJoists {
    /// The usual floor of a kind.
    pub fn usual(kind: JoistKind) -> SlabJoists {
        let (depth_mm, spacing_mm, width_mm, top_mm) = match kind {
            JoistKind::ConcreteBlocks | JoistKind::ClayBlocks => (160.0, SPACING_MM, HEEL_MM, 40.0),
            JoistKind::FoamBlocks => (150.0, SPACING_MM, HEEL_MM, 50.0),
            JoistKind::Timber => (225.0, 400.0, 75.0, 22.0),
        };
        SlabJoists { kind, depth_mm, spacing_mm, width_mm, top_mm, angle_deg: None }
    }

    pub fn height_mm(&self) -> f64 {
        self.depth_mm + self.top_mm
    }

    pub fn support(&self) -> CeilingSupport {
        if self.kind == JoistKind::Timber { CeilingSupport::Joists } else { CeilingSupport::Blocks }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let within = |v: f64, lo: f64, hi: f64| (lo..=hi).contains(&v);
        if !(within(self.depth_mm, 80.0, 600.0) && within(self.width_mm, 30.0, 300.0) && within(self.top_mm, 10.0, 200.0)) {
            return Err(invalid("The joists of a floor are 80 to 600 mm high and 30 to 300 mm wide, under 10 to 200 mm."));
        }
        // Blocks are not made wider.
        let most = if self.kind == JoistKind::Timber { 1_000.0 } else { 750.0 };
        if !within(self.spacing_mm, 250.0, most) || self.spacing_mm < self.width_mm + 50.0 {
            return Err(invalid("The joists are 250 to 750 mm apart, 1000 mm for wooden ones."));
        }
        if self.angle_deg.is_some_and(|a| !a.is_finite()) {
            return Err(invalid("The way the joists go is not a usable number."));
        }
        // shortcut: the least toppings of the page of the makers' federation; a floor in an earthquake zone or with point loads asks for its own study.
        let least = match self.kind {
            JoistKind::ConcreteBlocks | JoistKind::ClayBlocks => 40.0,
            JoistKind::FoamBlocks => 50.0,
            JoistKind::Timber => 10.0,
        };
        if self.top_mm < least {
            return Err(invalid("The topping is at least 40 mm over blocks, 50 mm over polystyrene ones."));
        }
        Ok(())
    }
}

impl SlabParams {
    /// Gives the slab joists, its thickness theirs when no style makes it.
    pub fn set_joists(&mut self, joists: Option<SlabJoists>) {
        self.joists = joists;
        if let Some(j) = joists.filter(|_| self.style.is_none()) {
            self.thickness_mm = j.height_mm();
        }
    }

    /// The axes of the joists, in the block's coordinates.
    pub fn joist_lines(&self) -> Vec<[Vec2; 2]> {
        let Some(j) = &self.joists else { return Vec::new() };
        let mut grid = CeilingParams::new("J", self.outline.clone(), self.units);
        let mut laid = |angle: f64| {
            grid.angle_deg = angle;
            grid.origin = Vec2::ZERO;
            let (low, high) = grid.frame_bounds();
            grid.origin = grid.out_of_frame(low);
            let pitch = self.units.to_units(j.spacing_mm);
            let lines = if (high.y - low.y) / pitch > MAX_JOISTS as f64 { Vec::new() } else { grid.lines_every(pitch, false) };
            (lines, high.x - low.x)
        };
        let side =
            (0..self.outline.len()).map(|i| self.outline[(i + 1) % self.outline.len()] - self.outline[i]).max_by(|a, b| a.len().total_cmp(&b.len()));
        let along = side.map_or(0.0, |s| s.angle().to_degrees());
        let lines = match j.angle_deg {
            Some(a) => laid(a).0,
            None => {
                let (one, other) = (laid(along), laid(along + 90.0));
                if one.1 < other.1 { one.0 } else { other.0 }
            }
        };
        lines.into_iter().map(|(a, b)| [a, b]).collect()
    }

    /// The concrete cast on the site over and between the blocks, m³, or the whole of a plain slab. The wooden floors have none.
    pub fn cast_m3(&self) -> f64 {
        let Some(j) = &self.joists else { return self.volume_m3() };
        if j.kind == JoistKind::Timber {
            return 0.0;
        }
        // Between two rows of blocks: half of the joist's width, the rest of the height over its heel.
        let rib = j.width_mm * (j.depth_mm - 50.0).max(0.0) / j.spacing_mm;
        self.area_m2() * (j.top_mm + rib) / 1000.0
    }

    /// The joists and what goes with them, for the takeoff.
    pub fn joist_quantities(&self) -> Vec<WorkQuantity> {
        let Some(j) = &self.joists else { return Vec::new() };
        let lines = self.joist_lines();
        let length: f64 = lines.iter().map(|l| l[0].dist(l[1])).sum::<f64>() * self.units.mm_per_unit / 1000.0;
        let area = self.area_m2();
        let line = |item: &str, detail: String| WorkQuantity::new("Slab", item, detail);
        if j.kind == JoistKind::Timber {
            return vec![
                WorkQuantity {
                    count: Some(lines.len()),
                    length_m: Some(length),
                    ..line("Joist", format!("{:.0} x {:.0} mm", j.width_mm, j.depth_mm))
                },
                WorkQuantity { area_m2: Some(area), ..line("Deck", format!("{:.0} mm", j.top_mm)) },
            ];
        }
        let block = if j.kind == JoistKind::FoamBlocks { FOAM_LENGTH_MM } else { BLOCK_LENGTH_MM };
        let blocks = (area * 1.0e6 / (j.spacing_mm * block)).ceil() as usize;
        vec![
            WorkQuantity { count: Some(lines.len()), length_m: Some(length), ..line("Concrete joist", format!("{:.0} mm apart", j.spacing_mm)) },
            WorkQuantity { count: Some(blocks), ..line("Floor block", format!("{}, {:.0} mm", j.kind.label(), j.depth_mm)) },
            WorkQuantity { area_m2: Some(area), ..line("Concrete topping", format!("{:.0} mm, {:.2} m³", j.top_mm, self.cast_m3())) },
            WorkQuantity { area_m2: Some(area), ..line("Welded mesh", String::new()) },
        ]
    }
}
