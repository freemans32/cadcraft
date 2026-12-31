//! What a ceiling is made of when it is more than a grid of tiles: plasterboard on furring hung from what is above, plasterboard on studs that span from wall
//! to wall, panelling on battens, or plaster under a slab, with the insulation and the vapour barrier laid on it. The plan, the section, the 3D view and the
//! takeoff all read [`CeilingWorks`].
//!
//! The spacings, the loads of the hangers and the spans of the studs are those a maker of plasterboard publishes for its ceilings (2023).

use cadcraft_geom::{Vec2, Vec3, point_in_polygon, shoelace};
use serde::{Deserialize, Serialize};

use super::metalwork::choices;
use super::part::{circle, poly};
use super::slab::{block_to_world, world_to_block};
use super::{CeilingParams, HvacPiece, SoffitFinish, SoffitKind, WorkQuantity, invalid};
use crate::{EntityKind, Result};

/// The framework of a ceiling: its furring, its studs or its battens, and the hangers.
pub const CEILING_FRAME_LAYER: &str = "A-CLNG-FRAM";

/// The thickness of a plasterboard, mm.
const BOARD_MM: f64 = 12.5;
const BOARD_WIDTH_MM: f64 = 1_200.0;
const BOARD_LENGTH_MM: f64 = 2_500.0;
/// The most between two hangers of a line of furring, mm, and the pressure of the wind a ceiling is counted with, kg/m².
const HANGER_MM: f64 = 1_200.0;
const PRESSURE_KG_M2: f64 = 10.0;
const FURRING_MM: (f64, f64) = (47.0, 18.0);
const BATTEN_MM: (f64, f64) = (40.0, 27.0);
const BATTEN_PITCH_MM: f64 = 500.0;
const STUD_PITCH_MM: f64 = 600.0;
const PLASTER_MM: f64 = 12.0;
/// The weight of a coat of plaster, kg/m², and of a panelling with its battens.
const PLASTER_KG_M2: f64 = 18.0;
const PANELLING_KG_M2: f64 = 8.0;
/// The heaviest insulation the spacings are given for, kg/m².
const MAX_INSULATION_KG_M2: f64 = 15.0;
/// The filler of the joints, kg for a m² of ceiling, and how far apart the edge track is fixed, mm: the maker's figures.
const FILLER_KG_M2: f64 = 0.33;
const TRACK_FIXING_MM: f64 = 600.0;
/// How wide a roll of vapour barrier is, m: its edges are taped, and it is taped to the walls.
const VAPOUR_ROLL_M: f64 = 1.5;
/// The most lines of what carries a ceiling that it keeps.
const MAX_BEARERS: usize = 400;
const MAX_HANGERS: usize = 20_000;
const MAX_DROPS: usize = 50;

/// How far studs of each size span by themselves, m, one board or two, with an insulation of at most 6, 10 and 15 kg/m²: the studs alone, then in pairs.
/// The size and the width of a stud are in mm.
type Spans = [[f64; 3]; 2];
const STUDS: [(&str, f64, bool, Spans, Spans); 8] = [
    ("M48", 48.0, false, [[1.85, 1.75, 1.65], [1.65, 1.60, 1.55]], [[1.75, 1.70, 1.60], [1.60, 1.55, 1.50]]),
    ("M70", 70.0, false, [[2.55, 2.45, 2.30], [2.30, 2.25, 2.15]], [[2.45, 2.35, 2.25], [2.20, 2.10, 2.05]]),
    ("M90", 90.0, false, [[3.10, 2.95, 2.80], [2.80, 2.70, 2.60]], [[2.95, 2.85, 2.70], [2.65, 2.60, 2.50]]),
    ("M100", 100.0, false, [[3.30, 3.20, 3.05], [3.00, 2.90, 2.80]], [[3.20, 3.10, 2.95], [2.85, 2.80, 2.70]]),
    ("2 M90", 90.0, true, [[3.80, 3.65, 3.50], [3.50, 3.35, 3.25]], [[3.70, 3.55, 3.40], [3.30, 3.20, 3.10]]),
    ("2 M100", 100.0, true, [[4.10, 3.95, 3.75], [3.75, 3.65, 3.50]], [[4.00, 3.85, 3.65], [3.60, 3.50, 3.35]]),
    ("M150", 150.0, false, [[4.80, 4.55, 4.35], [4.35, 4.20, 4.05]], [[4.60, 4.45, 4.25], [4.15, 4.00, 3.90]]),
    ("2 M150", 150.0, true, [[5.90, 5.65, 5.40], [5.40, 5.25, 5.05]], [[5.70, 5.50, 5.25], [5.15, 5.00, 4.85]]),
];

choices! {
    /// How a ceiling is made.
    CeilingKind {
        Tiles = "tiles", "Tiles on a grid";
        Furring = "furring", "Plasterboard on furring";
        Studs = "studs", "Plasterboard without hangers";
        Panelling = "panelling", "Panelling on battens";
        Plaster = "plaster", "Plaster";
    }
}

choices! {
    /// The plasterboard of a ceiling.
    BoardType {
        Standard = "standard", "Standard board";
        Moisture = "moisture", "Board for damp rooms";
        Fire = "fire", "Fire board";
        Acoustic = "acoustic", "Acoustic board";
    }
}

choices! {
    /// What a ceiling is insulated with.
    CeilingInsulation {
        None = "none", "No insulation";
        GlassWool = "glassWool", "Glass wool";
        RockWool = "rockWool", "Rock wool";
        BlownGlassWool = "blownGlassWool", "Blown glass wool";
        BlownRockWool = "blownRockWool", "Blown rock wool";
        Cellulose = "cellulose", "Blown cellulose";
        WoodFibre = "woodFibre", "Wood fibre";
    }
}

choices! {
    /// What a ceiling hangs from.
    CeilingSupport {
        Unknown = "unknown", "Nothing drawn above";
        Trusses = "trusses", "Roof trusses";
        Joists = "joists", "Wooden joists";
        Rafters = "rafters", "Rafters";
        Concrete = "concrete", "Concrete floor";
        Blocks = "blocks", "Joists and blocks";
        Steel = "steel", "Steel beams";
    }
}

choices! {
    /// What of a ceiling is drawn on the plan, besides its outline.
    CeilingShown {
        Framework = "framework", "Framework and hangers";
        Boards = "boards", "Joints of the boards";
        Outline = "outline", "Outline only";
    }
}

impl BoardType {
    /// The weight of one board, kg/m².
    fn kg_m2(self) -> f64 {
        if matches!(self, BoardType::Fire | BoardType::Acoustic) { 13.0 } else { 10.0 }
    }

    /// The colour of its face, as sold.
    pub fn colour(self) -> &'static str {
        match self {
            BoardType::Standard => "#efece4",
            BoardType::Moisture => "#a9cdb0",
            BoardType::Fire => "#e3b3b0",
            BoardType::Acoustic => "#a9c3e0",
        }
    }
}

impl CeilingInsulation {
    /// Its weight, kg/m³, and its conductivity, W/(m.K): usual ones, the sheet of the product has its own.
    fn makes(self) -> (f64, f64) {
        match self {
            CeilingInsulation::None => (0.0, 1.0),
            CeilingInsulation::GlassWool => (15.0, 0.035),
            CeilingInsulation::RockWool => (30.0, 0.036),
            CeilingInsulation::BlownGlassWool => (13.0, 0.046),
            CeilingInsulation::BlownRockWool => (23.0, 0.045),
            CeilingInsulation::Cellulose => (30.0, 0.040),
            CeilingInsulation::WoodFibre => (50.0, 0.038),
        }
    }

    /// Whether it is blown over the ceiling, not laid in rolls or panels.
    pub fn blown(self) -> bool {
        matches!(self, CeilingInsulation::BlownGlassWool | CeilingInsulation::BlownRockWool | CeilingInsulation::Cellulose)
    }

    /// What a bag of it weighs, kg, where the sheets read say so.
    fn bag_kg(self) -> Option<f64> {
        match self {
            CeilingInsulation::BlownGlassWool => Some(17.0),
            CeilingInsulation::BlownRockWool => Some(20.0),
            _ => None,
        }
    }
}

impl CeilingSupport {
    /// What one hanger carries, kg, and the heaviest ceiling, kg/m², the wind included.
    fn limits(self) -> (f64, f64) {
        match self {
            CeilingSupport::Unknown | CeilingSupport::Trusses | CeilingSupport::Joists | CeilingSupport::Rafters => (38.0, 55.0),
            CeilingSupport::Concrete | CeilingSupport::Steel => (55.0, 76.0),
            CeilingSupport::Blocks => (63.0, 88.0),
        }
    }

    /// Whether hangers go anywhere under it, and not only on its bearers.
    fn plain(self) -> bool {
        matches!(self, CeilingSupport::Unknown | CeilingSupport::Concrete)
    }

    fn wooden(self) -> bool {
        matches!(self, CeilingSupport::Trusses | CeilingSupport::Joists | CeilingSupport::Rafters)
    }
}

/// What is above a ceiling, read from the drawing when it is drawn and when one of the two changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingAbove {
    pub support: CeilingSupport,
    /// Its underside above the floor of the storey, mm; `None` when nothing is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under_mm: Option<f64>,
    /// The trusses, the joists or the beams, as lines in the block's coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bearers: Vec<[Vec2; 2]>,
}

/// A part of a ceiling that is lower than the rest, as the casing of a duct.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingDrop {
    /// Its outline in the block's coordinates.
    pub outline: Vec<Vec2>,
    /// How far under the ceiling it goes, mm.
    pub drop_mm: f64,
}

/// A hatch to get above a ceiling, or any square opening in it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingHatch {
    /// Its centre in the block's coordinates, along the framework.
    pub at: Vec2,
    pub size_mm: f64,
}

/// The slope of a ceiling under the rafters, its height being that of its lowest edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingSlope {
    pub deg: f64,
    /// The way it goes up, degrees, in the block's coordinates.
    pub toward_deg: f64,
}

/// What a ceiling is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingBuild {
    pub kind: CeilingKind,
    #[serde(default)]
    pub board: BoardType,
    /// How many boards one on the other, 1 or 2.
    pub layers: usize,
    /// The boards of a panelling.
    pub panelling: SoffitFinish,
    #[serde(default)]
    pub insulation: CeilingInsulation,
    pub insulation_mm: f64,
    #[serde(default)]
    pub vapour: bool,
    /// The spacing of the furring when it is imposed, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_mm: Option<f64>,
    #[serde(default)]
    pub shown: CeilingShown,
    #[serde(default)]
    pub above: CeilingAbove,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drops: Vec<CeilingDrop>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatches: Vec<CeilingHatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slope: Option<CeilingSlope>,
}

impl Default for CeilingBuild {
    fn default() -> Self {
        let wood = SoffitKind::Wood;
        CeilingBuild {
            kind: CeilingKind::Furring,
            board: BoardType::Standard,
            layers: 1,
            panelling: SoffitFinish {
                kind: wood,
                colour: wood.usual_colour().into(),
                board_mm: 100.0,
                vent: super::SoffitVent::None,
                ..SoffitFinish::default()
            },
            insulation: CeilingInsulation::None,
            insulation_mm: 100.0,
            vapour: false,
            pitch_mm: None,
            shown: CeilingShown::Framework,
            above: CeilingAbove::default(),
            drops: Vec::new(),
            hatches: Vec::new(),
            slope: None,
        }
    }
}

/// A layer of a ceiling: from one height above the floor to another, mm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CeilingLayer {
    Boards,
    Framework,
    Vapour,
    Insulation,
}

/// Every piece of a ceiling, in millimetres: x and y from the origin of its block, z above the floor of the storey.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeilingWorks {
    /// The layers from the bottom up.
    pub layers: Vec<(CeilingLayer, f64, f64)>,
    /// The furring, the studs or the battens: the axis of each, at the middle of its height, and its width and height.
    pub members: Vec<(Vec3, Vec3)>,
    pub member_mm: (f64, f64),
    /// The hangers, from the framework up to what carries it.
    pub hangers: Vec<(Vec3, Vec3)>,
    /// The joints of the boards.
    pub joints: Vec<(Vec2, Vec2)>,
    /// The lower parts: their outline, their underside, and where they meet the ceiling.
    pub drops: Vec<(Vec<Vec2>, f64, f64)>,
    /// The hatches, as outlines.
    pub hatches: Vec<[Vec2; 4]>,
}

/// What the tool works out of a ceiling, and what is wrong with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeilingStudy {
    /// The weight of the ceiling with its insulation, kg/m².
    pub kg_m2: f64,
    /// Between two lines of furring, studs or battens, mm.
    pub pitch_mm: f64,
    /// The most between two hangers of a line, mm, what one carries and what it can, kg.
    pub hangers_mm: f64,
    pub hanger_kg: f64,
    pub hanger_can_kg: f64,
    /// The studs chosen, and how far they span, m.
    pub stud: &'static str,
    pub span_m: f64,
    /// The resistance of the insulation, m².K/W.
    pub r: f64,
    /// The room between the ceiling and what is above, mm.
    pub void_mm: Option<f64>,
    /// What is wrong, in English.
    pub warnings: Vec<&'static str>,
}

impl CeilingBuild {
    /// Moves what it keeps in the block's coordinates by `by`.
    pub(super) fn move_by(&mut self, by: Vec2) {
        let bearers = self.above.bearers.iter_mut().flatten();
        for p in bearers.chain(self.drops.iter_mut().flat_map(|d| &mut d.outline)).chain(self.hatches.iter_mut().map(|h| &mut h.at)) {
            *p += by;
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        self.panelling.validate()?;
        if !(1..=2).contains(&self.layers) {
            return Err(invalid("A ceiling has one plasterboard or two."));
        }
        if !(20.0..=600.0).contains(&self.insulation_mm) {
            return Err(invalid("The insulation of a ceiling is 20 to 600 mm thick."));
        }
        if self.pitch_mm.is_some_and(|p| !(200.0..=1_200.0).contains(&p)) {
            return Err(invalid("The furring of a ceiling is 200 to 1200 mm apart."));
        }
        let near = |p: &Vec2| p.is_finite() && p.x.abs() <= 1e12 && p.y.abs() <= 1e12;
        if self.above.bearers.len() > MAX_BEARERS
            || !self.above.bearers.iter().flatten().all(near)
            || self.above.under_mm.is_some_and(|v| !(v.is_finite() && v.abs() <= 1.0e6))
        {
            return Err(invalid("What carries the ceiling is not usable."));
        }
        if self.drops.len() > MAX_DROPS
            || self.drops.iter().any(|d| {
                !(20.0..=2_000.0).contains(&d.drop_mm)
                    || !(3..=200).contains(&d.outline.len())
                    || !d.outline.iter().all(near)
                    || shoelace(&d.outline).abs() <= 1e-12
            })
        {
            return Err(invalid("A lower part of a ceiling has 3 to 200 points and goes down 20 to 2000 mm."));
        }
        if self.hatches.len() > MAX_DROPS || self.hatches.iter().any(|h| !near(&h.at) || !(200.0..=1_500.0).contains(&h.size_mm)) {
            return Err(invalid("A ceiling hatch is 200 to 1500 mm wide."));
        }
        if self.slope.is_some_and(|s| !(0.0..=75.0).contains(&s.deg) || !s.toward_deg.is_finite()) {
            return Err(invalid("A ceiling slopes by 0 to 75 degrees."));
        }
        if self.slope.is_some_and(|s| s.deg > 0.0) && !self.drops.is_empty() {
            return Err(invalid("A sloping ceiling has no lower part."));
        }
        Ok(())
    }

    /// The weight of the insulation, kg/m²: none under a slab that is plastered.
    fn insulation_kg_m2(&self) -> f64 {
        if self.kind == CeilingKind::Plaster { 0.0 } else { self.insulation.makes().0 * self.insulation_mm / 1000.0 }
    }

    fn insulated(&self) -> bool {
        self.insulation_kg_m2() > 0.0
    }

    /// Which column of the tables the insulation is in.
    fn column(&self) -> usize {
        match self.insulation_kg_m2() {
            kg if kg < 6.0 => 0,
            kg if kg <= 10.0 => 1,
            _ => 2,
        }
    }

    /// The spacing of the lines of the framework, mm.
    pub fn pitch(&self) -> f64 {
        let own = match self.kind {
            CeilingKind::Studs => STUD_PITCH_MM,
            CeilingKind::Panelling => BATTEN_PITCH_MM,
            _ if self.board == BoardType::Moisture => 400.0,
            _ => [600.0, 500.0, 400.0][self.column()],
        };
        self.pitch_mm.unwrap_or(own)
    }

    /// The thickness of what is seen from below, mm.
    pub fn lining_mm(&self) -> f64 {
        match self.kind {
            CeilingKind::Tiles => 15.0,
            CeilingKind::Furring | CeilingKind::Studs => BOARD_MM * self.layers as f64,
            CeilingKind::Panelling => 10.0,
            CeilingKind::Plaster => PLASTER_MM,
        }
    }

    fn kg_m2(&self) -> f64 {
        self.insulation_kg_m2()
            + match self.kind {
                CeilingKind::Tiles => 5.0,
                CeilingKind::Furring | CeilingKind::Studs => self.board.kg_m2() * self.layers as f64,
                CeilingKind::Panelling => PANELLING_KG_M2,
                CeilingKind::Plaster => PLASTER_KG_M2,
            }
    }

    /// The stud that spans `span_m`, with its height, or the strongest one.
    fn stud(&self, span_m: f64) -> (&'static str, f64, bool) {
        let heavy = self.board.kg_m2() > 10.0;
        let reach = |s: &(&str, f64, bool, Spans, Spans)| (if heavy { s.4 } else { s.3 })[self.layers.min(2) - 1][self.column()];
        let found = STUDS.iter().find(|s| reach(s) >= span_m - 1e-6);
        found.or(STUDS.last()).map_or(("", 48.0, false), |s| (s.0, s.1, found.is_some()))
    }
}

/// The places along a line from `from` to `to` where it hangs: on some of `on`, as far apart as `most` allows, or anywhere when there is none to choose from.
fn hang_at((from, to): (f64, f64), mut on: Vec<f64>, plain: bool, most: f64) -> Vec<f64> {
    if plain {
        // Not further than a quarter of the spacing from the walls.
        let inset = (most / 4.0).min((to - from) / 4.0);
        let n = ((to - from - 2.0 * inset) / most).ceil().max(1.0) as usize;
        return (0..=n).map(|k| from + inset + (to - from - 2.0 * inset) * k as f64 / n as f64).collect();
    }
    on.sort_by(f64::total_cmp);
    on.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut out: Vec<f64> = Vec::new();
    for (k, x) in on.iter().enumerate() {
        let skip = out.last().is_some_and(|last| on.get(k + 1).is_some_and(|next| next - last <= most + 1e-6));
        if !skip {
            out.push(*x);
        }
    }
    out
}

impl CeilingParams {
    /// Whether it is a grid of tiles, where a diffuser or a luminaire takes the place of one.
    pub fn tiled(&self) -> bool {
        self.lining.is_none() && self.build.as_ref().is_none_or(|b| b.kind == CeilingKind::Tiles)
    }

    /// Turns the framework square to what carries it, or along the longest side, and starts it from a corner. Studs go the short way.
    pub fn settle(&mut self) {
        let Some(b) = self.build.as_ref().filter(|b| b.kind != CeilingKind::Tiles) else { return };
        let kind = b.kind;
        let side =
            (0..self.outline.len()).map(|i| self.outline[(i + 1) % self.outline.len()] - self.outline[i]).max_by(|a, b| a.len().total_cmp(&b.len()));
        let along = side.map_or(0.0, |s| s.angle().to_degrees());
        let bearer = b.above.bearers.iter().map(|l| l[1] - l[0]).max_by(|a, b| a.len().total_cmp(&b.len()));
        // Its area is measured, its tiles are not counted.
        (self.tile_x_mm, self.tile_y_mm) = (5_000.0, 5_000.0);
        let mut turned = |angle: f64| {
            self.angle_deg = angle.rem_euclid(180.0);
            self.origin = Vec2::ZERO;
            let corner = self.frame_bounds().0;
            self.origin = self.out_of_frame(corner);
            self.members_mm().iter().map(|(a, b)| a.dist(*b)).fold(0.0, f64::max)
        };
        if kind == CeilingKind::Studs {
            let (one, other) = (turned(along), turned(along + 90.0));
            turned(if one < other { along } else { along + 90.0 });
        } else {
            turned(bearer.map_or(along, |d| d.angle().to_degrees() + 90.0));
        }
    }

    /// How much higher the ceiling is over `p` (the block's coordinates) than at its lowest edge, mm.
    pub fn lift_mm(&self, p: Vec2) -> f64 {
        let Some(s) = self.build.as_ref().and_then(|b| b.slope) else { return 0.0 };
        let way = Vec2::from_angle(s.toward_deg.to_radians());
        let low = self.outline.iter().map(|q| q.dot(way)).fold(f64::MAX, f64::min);
        (p.dot(way) - low) * self.units.mm_per_unit * s.deg.to_radians().tan()
    }

    /// The lines of the framework, in the block's coordinates.
    fn members_mm(&self) -> Vec<(Vec2, Vec2)> {
        self.build.as_ref().map_or_else(Vec::new, |b| self.lines_every(self.units.to_units(b.pitch()), false))
    }

    /// Every piece of a ceiling that is not a plain grid of tiles.
    pub fn works(&self) -> CeilingWorks {
        let mut w = CeilingWorks::default();
        let Some(b) = &self.build else { return w };
        let (k, low) = (self.units.mm_per_unit, self.elevation_mm);
        let mut z = low;
        let mut layer = |what, mm: f64| {
            w.layers.push((what, z, z + mm));
            z += mm;
        };
        layer(CeilingLayer::Boards, b.lining_mm());
        let lines = if matches!(b.kind, CeilingKind::Tiles | CeilingKind::Plaster) { Vec::new() } else { self.members_mm() };
        w.member_mm = match b.kind {
            CeilingKind::Furring => FURRING_MM,
            CeilingKind::Panelling => BATTEN_MM,
            CeilingKind::Studs => (40.0, b.stud(lines.iter().map(|(p, q)| p.dist(*q)).fold(0.0, f64::max) * k / 1000.0).1),
            CeilingKind::Tiles | CeilingKind::Plaster => (0.0, 0.0),
        };
        if !lines.is_empty() {
            layer(CeilingLayer::Framework, w.member_mm.1);
        }
        if b.insulated() {
            // Between the studs it takes their height; over a furring it is laid on it.
            if b.vapour {
                layer(CeilingLayer::Vapour, 1.0);
            }
            layer(CeilingLayer::Insulation, b.insulation_mm);
        }
        let axis = low + b.lining_mm() + w.member_mm.1 / 2.0;
        let up = |p: Vec2, z: f64| (p * k).to3(z + self.lift_mm(p));
        if matches!(b.kind, CeilingKind::Furring | CeilingKind::Panelling)
            && let Some(top) = b.above.under_mm.filter(|t| *t > low + b.lining_mm() + w.member_mm.1)
        {
            for (p, q) in &lines {
                let (len, way) = (p.dist(*q) * k, (*q - *p).normalized());
                let cross = |l: &[Vec2; 2]| {
                    let (d, e) = (*q - *p, l[1] - l[0]);
                    let den = d.cross(e);
                    let (t, u) = ((l[0] - *p).cross(e) / den, (l[0] - *p).cross(d) / den);
                    (den.abs() > 1e-12 && (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t * len)
                };
                let on: Vec<f64> = b.above.bearers.iter().filter_map(cross).collect();
                for at in hang_at((0.0, len), on, b.above.support.plain(), HANGER_MM) {
                    if w.hangers.len() < MAX_HANGERS {
                        let at = *p + way * (at / k);
                        w.hangers.push((up(at, axis), up(at, top)));
                    }
                }
            }
        }
        w.members = lines.iter().map(|(p, q)| (up(*p, axis), up(*q, axis))).collect();
        w.joints = match b.kind {
            // The boards go across the furring, their ends on one of its lines.
            CeilingKind::Furring | CeilingKind::Studs => {
                let long = self.lines_every(self.units.to_units(BOARD_WIDTH_MM), true);
                let ends = self.lines_every(self.units.to_units((BOARD_LENGTH_MM / b.pitch()).floor().max(1.0) * b.pitch()), false);
                long.into_iter().chain(ends).collect()
            }
            CeilingKind::Panelling if b.panelling.kind.boards() => self.lines_every(self.units.to_units(b.panelling.board_mm), true),
            _ => Vec::new(),
        };
        w.drops = b.drops.iter().map(|d| (d.outline.iter().map(|p| *p * k).collect(), low - d.drop_mm, low)).collect();
        let (x, y) = (Vec2::from_angle(self.angle_deg.to_radians()), Vec2::from_angle(self.angle_deg.to_radians()).perp());
        w.hatches = b
            .hatches
            .iter()
            .map(|h| [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(u, v)| h.at * k + (x * u + y * v) * (h.size_mm / 2.0)))
            .collect();
        w
    }

    /// What the tool works out of the ceiling.
    pub fn study(&self) -> CeilingStudy {
        let Some(b) = &self.build else { return CeilingStudy::default() };
        let w = self.works();
        let mut st = CeilingStudy { kg_m2: b.kg_m2(), pitch_mm: b.pitch(), ..CeilingStudy::default() };
        if b.insulated() {
            st.r = b.insulation_mm / 1000.0 / b.insulation.makes().1;
        }
        let framed = w.layers.iter().filter(|l| l.0 != CeilingLayer::Insulation).map(|l| l.2).fold(self.elevation_mm, f64::max);
        st.void_mm = b.above.under_mm.map(|t| t - self.elevation_mm - b.lining_mm());
        let mut say = |bad: bool, text: &'static str| {
            if bad {
                st.warnings.push(text);
            }
        };
        say(b.above.under_mm.is_some_and(|t| t < framed - 1.0 && b.kind != CeilingKind::Plaster), "There is no room for it under what is above.");
        say(b.insulation_kg_m2() > MAX_INSULATION_KG_M2, "The insulation is too heavy to lie on a ceiling: more than 15 kg/m².");
        say(
            b.insulated() && !b.vapour && matches!(b.above.support, CeilingSupport::Trusses | CeilingSupport::Rafters),
            "Under a roof space, a vapour barrier is missing on the warm side.",
        );
        let solid = matches!(b.above.support, CeilingSupport::Unknown | CeilingSupport::Concrete | CeilingSupport::Blocks);
        say(b.kind == CeilingKind::Plaster && !solid, "Plaster needs a slab or blocks above it.");
        // What fills the void between joists or trusses goes up between them.
        let filled = w.layers.last().filter(|l| l.0 == CeilingLayer::Insulation).map_or(0.0, |l| l.2);
        say(
            !b.above.support.wooden() && b.above.under_mm.is_some_and(|t| filled > t + 1.0),
            "The insulation is thicker than the room above the ceiling.",
        );
        let loose = b.insulated() && b.insulation.blown();
        say(loose && b.kind == CeilingKind::Tiles, "Blown insulation needs a closed ceiling: take rolls over tiles.");
        say(loose && b.slope.is_some_and(|s| s.deg > 0.0), "Blown insulation slides on a sloped ceiling: take rolls or panels.");
        if b.kind == CeilingKind::Studs {
            let span = w.members.iter().map(|(p, q)| (*q - *p).len()).fold(0.0, f64::max) / 1000.0;
            let (name, _, enough) = b.stud(span);
            say(!enough, "The room is too wide for studs without hangers: take furring.");
            (st.stud, st.span_m) = (name, span);
        }
        if b.kind == CeilingKind::Furring && !w.hangers.is_empty() {
            // Along each line, the widest gap between two hangers, and from the walls, where an edge track carries the end.
            let mut widest: f64 = 0.0;
            for (p, q) in &w.members {
                let len = (*q - *p).len();
                let way = (*q - *p) * (1.0 / len.max(1e-9));
                let on =
                    |h: &(Vec3, Vec3)| ((h.0 - *p).cross(way).len() < 1.0).then(|| (h.0 - *p).dot(way)).filter(|t| (-1.0..=len + 1.0).contains(t));
                let mut at: Vec<f64> = w.hangers.iter().filter_map(on).collect();
                at.extend([0.0, len]);
                at.sort_by(f64::total_cmp);
                widest = at.windows(2).map(|w| w[1] - w[0]).fold(widest, f64::max);
            }
            let (can, most) = b.above.support.limits();
            st.hangers_mm = widest;
            st.hanger_kg = (st.kg_m2 + PRESSURE_KG_M2) * st.pitch_mm * widest / 1.0e6;
            st.hanger_can_kg = can;
            let mut say = |bad: bool, text: &'static str| {
                if bad {
                    st.warnings.push(text);
                }
            };
            say(widest > HANGER_MM + 1.0, "What carries the ceiling is more than 1.20 m apart: a main framework has to go between.");
            say(st.hanger_kg > can || st.kg_m2 + PRESSURE_KG_M2 > most, "The ceiling is too heavy for its hangers.");
        }
        st
    }

    /// The profiles and the hangers of a grid of tiles: main runners 1.20 m apart at most, long tees across them, short ones between.
    fn grid_quantities(&self) -> Vec<WorkQuantity> {
        let k = self.units.mm_per_unit;
        let metres = |pitch: f64, vertical: bool| {
            self.lines_every(self.units.to_units(pitch), vertical).iter().map(|(a, b)| a.dist(*b)).sum::<f64>() * k / 1000.0
        };
        let (x, y) = (self.tile_x_mm, self.tile_y_mm);
        // The main runners go along the long side of a tile that is not square.
        let (tile, vertical, across) = if x <= y { (x, true, y) } else { (y, false, x) };
        let apart = tile * (HANGER_MM / tile + 1e-9).floor().max(1.0);
        let mains = metres(apart, vertical);
        let around = (0..self.outline.len()).map(|i| self.outline[i].dist(self.outline[(i + 1) % self.outline.len()])).sum::<f64>() * k / 1000.0;
        let line = |item: &str, length: f64| WorkQuantity { length_m: Some(length), ..WorkQuantity::new("Ceiling", item, "T24") };
        let hangers: usize = self
            .lines_every(self.units.to_units(apart), vertical)
            .iter()
            .map(|(a, b)| hang_at((0.0, a.dist(*b) * k), Vec::new(), true, HANGER_MM).len())
            .sum();
        let mut out = vec![line("Main runner", mains), line("Cross tee", metres(across, !vertical) + metres(tile, vertical) - mains)];
        out.push(WorkQuantity { length_m: Some(around), ..WorkQuantity::new("Ceiling", "Wall angle", "") });
        out.push(WorkQuantity { count: Some(hangers), ..WorkQuantity::new("Ceiling", "Hanger", "Tiles on a grid") });
        out.retain(|q| q.length_m.is_none_or(|l| l > 1e-9) && q.count != Some(0));
        out
    }

    /// What the ceiling takes, for the takeoff.
    pub fn build_quantities(&self) -> Vec<WorkQuantity> {
        let grid = if self.tiled() { self.grid_quantities() } else { Vec::new() };
        let Some(b) = &self.build else { return grid };
        let (w, k) = (self.works(), self.units.mm_per_unit);
        let around = |pts: &[Vec2]| (0..pts.len()).map(|i| pts[i].dist(pts[(i + 1) % pts.len()])).sum::<f64>() * k / 1000.0;
        // The upright faces of a lower part: not the one against a wall.
        let on_wall = |p: Vec2| {
            (0..self.outline.len()).any(|i| cadcraft_geom::Line::new(self.outline[i], self.outline[(i + 1) % self.outline.len()]).dist(p) * k < 30.0)
        };
        let edges_m = |d: &CeilingDrop| {
            let n = d.outline.len();
            let open = |i: &usize| !on_wall((d.outline[*i] + d.outline[(i + 1) % n]) * 0.5);
            (0..n).filter(open).map(|i| d.outline[i].dist(d.outline[(i + 1) % n])).sum::<f64>() * k / 1000.0
        };
        let faces: f64 = b.drops.iter().map(|d| edges_m(d) * d.drop_mm / 1000.0).sum();
        let corners: f64 = b.drops.iter().map(edges_m).sum();
        // On the slope, not in plan.
        let area = self.tiles().area_m2 / b.slope.map_or(1.0, |s| s.deg.to_radians().cos());
        let faced = area + faces;
        let mut out: Vec<WorkQuantity> = grid;
        let mut put = |item: &str, detail: String, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>| {
            out.push(WorkQuantity { count, length_m, area_m2, ..WorkQuantity::new("Ceiling", item, detail) })
        };
        let members: f64 = w.members.iter().map(|(p, q)| (*q - *p).len()).sum::<f64>() / 1000.0;
        let size = format!("{:.0} x {:.0} mm", w.member_mm.0, w.member_mm.1);
        match b.kind {
            CeilingKind::Tiles => {}
            CeilingKind::Furring | CeilingKind::Studs => {
                // With 5 % for the offcuts, as the maker counts it.
                put("Plasterboard", b.board.label().into(), None, None, Some(faced * 1.05 * b.layers as f64));
                if b.kind == CeilingKind::Furring {
                    put("Furring", size, None, Some(members), None);
                } else {
                    put("Stud", self.study().stud.into(), None, Some(members), None);
                }
                let edge = around(&self.outline);
                put("Edge track", String::new(), None, Some(edge), None);
                put("Edge track fixing", String::new(), Some((edge * 1000.0 / TRACK_FIXING_MM).ceil() as usize), None, None);
                let screws = match b.pitch() {
                    p if p <= 400.0 => (15.0, 5.0),
                    p if p <= 500.0 => (12.0, 4.0),
                    _ => (10.0, 3.0),
                };
                put("Board screw", String::new(), Some((faced * (screws.0 + if b.layers > 1 { screws.1 } else { 0.0 })).ceil() as usize), None, None);
                put("Jointing tape", String::new(), None, Some(faced * 1.4), None);
                if corners > 0.0 {
                    // A casing hangs on a line of track under the ceiling and one at its foot, with an upright every 60 cm.
                    let uprights: f64 = b.drops.iter().map(|d| (edges_m(d) * 1000.0 / STUD_PITCH_MM).ceil() * d.drop_mm / 1000.0).sum();
                    put("Casing framework", String::new(), None, Some(2.0 * corners + uprights), None);
                    put("Corner tape", String::new(), None, Some(corners), None);
                }
            }
            CeilingKind::Panelling => {
                put("Panelling", b.panelling.kind.label().into(), None, None, Some(area));
                if b.panelling.kind.boards() {
                    put("Panelling boards", format!("{:.0} mm", b.panelling.board_mm), None, Some(area * 1000.0 / b.panelling.board_mm), None);
                }
                put("Batten", size, None, Some(members), None);
            }
            CeilingKind::Plaster => put("Plaster", format!("{PLASTER_MM:.0} mm"), None, None, Some(area)),
        }
        if !w.hangers.is_empty() {
            put("Hanger", b.above.support.label().into(), Some(w.hangers.len()), None, None);
            put("Hanger fixing", b.above.support.label().into(), Some(w.hangers.len()), None, None);
        }
        for h in &b.hatches {
            put("Ceiling hatch", format!("{0:.0} x {0:.0} mm", h.size_mm), Some(1), None, None);
        }
        if b.insulated() {
            put("Insulation", format!("{}, {:.0} mm", b.insulation.label(), b.insulation_mm), None, None, Some(area));
            if b.vapour {
                put("Vapour barrier", String::new(), None, None, Some(area * 1.1));
                put("Vapour barrier tape", String::new(), None, Some(area / VAPOUR_ROLL_M + around(&self.outline)), None);
            }
            let kg = area * b.insulation_kg_m2();
            if let Some(bag) = b.insulation.bag_kg() {
                put("Bag of insulation", format!("{bag:.0} kg"), Some((kg / bag).ceil() as usize), None, None);
            }
            if let Some(q) = out.iter_mut().find(|q| q.item == "Insulation") {
                q.mass_kg = Some(kg);
            }
        }
        if matches!(b.kind, CeilingKind::Furring | CeilingKind::Studs) {
            out.push(WorkQuantity { mass_kg: Some(faced * FILLER_KG_M2), ..WorkQuantity::new("Ceiling", "Joint filler", "") });
        }
        if b.kind == CeilingKind::Plaster {
            out.iter_mut().filter(|q| q.item == "Plaster").for_each(|q| q.mass_kg = Some(area * PLASTER_KG_M2));
        }
        out
    }

    /// The plan of a ceiling that is not a plain grid of tiles, besides its outline and its label.
    pub(super) fn build_pieces(&self) -> Vec<HvacPiece> {
        let Some(b) = &self.build else { return Vec::new() };
        let w = self.works();
        let line = |a: Vec2, b: Vec2| EntityKind::Line(crate::Line { a: a.to3(0.0), b: b.to3(0.0) });
        let mut out: Vec<HvacPiece> = Vec::new();
        if b.shown == CeilingShown::Boards {
            out.extend(w.joints.iter().map(|(a, b)| HvacPiece { layer: super::CEILING_GRID_LAYER, kind: line(*a, *b) }));
        }
        if b.shown == CeilingShown::Framework {
            let flat = |p: Vec3| p.xy() * (1.0 / self.units.mm_per_unit);
            out.extend(w.members.iter().map(|(a, b)| HvacPiece { layer: CEILING_FRAME_LAYER, kind: line(flat(*a), flat(*b)) }));
            let r = self.units.to_units(25.0);
            out.extend(w.hangers.iter().map(|(a, _)| HvacPiece { layer: CEILING_FRAME_LAYER, kind: circle((flat(*a).x, flat(*a).y), r) }));
        }
        for h in &w.hatches {
            let p = h.map(|p| p * (1.0 / self.units.mm_per_unit));
            out.push(HvacPiece { layer: super::CEILING_LAYER, kind: poly(&p.map(|p| (p.x, p.y)), true) });
            out.push(HvacPiece { layer: super::CEILING_LAYER, kind: line(p[0], p[2]) });
        }
        out.extend(
            b.drops
                .iter()
                .map(|d| HvacPiece { layer: super::CEILING_LAYER, kind: poly(&d.outline.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), true) }),
        );
        out
    }
}

/// The pieces of `f` a ceiling hangs from, level or along the slope of the rafters.
fn frame_bearers(f: &super::FrameParams, sloping: bool) -> Vec<super::FramePiece> {
    use super::FramePart::{Principal, Rafter, Tie};
    let level = |p: &super::FramePiece| (p.a.z - p.b.z).abs() < 1.0;
    let mut all = f.pieces();
    let rafters = if all.iter().any(|p| p.part == Rafter) { Rafter } else { Principal };
    all.retain(|p| if sloping { p.part == rafters && !level(p) } else { p.part == Tie && level(p) });
    all
}

impl crate::Drawing {
    /// What is above a ceiling: the lowest of the roof frames, the slabs and the beams over it, else the floor above. `outline` is the ceiling's and `key`
    /// its storey; `slope` goes for one under the rafters, its way up in the drawing. Heights are above the floor of the storey, from the lowest edge of
    /// the ceiling when it slopes, and only what is over `over_mm` counts. Lines are in the drawing's coordinates.
    pub fn above_ceiling(&self, outline: &[Vec2], key: u64, over_mm: f64, slope: Option<CeilingSlope>) -> CeilingAbove {
        let mut best = CeilingAbove::default();
        let Some(middle) = super::middle_of(outline) else { return best };
        let level = self.levels.iter().find(|l| crate::storey_key(&crate::with_level(&[], &l.name)) == key);
        let floor = level.map_or(0.0, |l| l.elevation_mm);
        let mut take = |a: CeilingAbove| {
            if a.under_mm.is_some_and(|t| t > over_mm && best.under_mm.is_none_or(|b| t < b)) {
                best = a;
            }
        };
        let slope = slope.filter(|s| s.deg > 0.0);
        let mut beams: Vec<([Vec2; 2], f64)> = Vec::new();
        for e in self.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            let up = self.level_elevation_mm(e) - floor;
            if let Some(f) = super::frame_of(e) {
                if !world_to_block(i, middle).is_some_and(|p| point_in_polygon(&f.corners(), p)) {
                    continue;
                }
                let k = f.units.mm_per_unit;
                let flat = |p: Vec3| block_to_world(i, p.xy() * (1.0 / k));
                let way = slope.map(|s| Vec2::from_angle(s.toward_deg.to_radians()));
                let low = way.map_or(0.0, |w| outline.iter().map(|p| p.dot(w)).fold(f64::MAX, f64::min));
                let lift = |p: Vec2| way.zip(slope).map_or(0.0, |(w, s)| (p.dot(w) - low) * k * s.deg.to_radians().tan());
                let pieces: Vec<_> = frame_bearers(&f, way.is_some())
                    .into_iter()
                    // Of the slope the ceiling is under: the rafters that go up its way.
                    .filter(|p| way.is_none_or(|w| (flat(p.b) - flat(p.a)).dot(w) * (p.b.z - p.a.z) > 0.0))
                    .collect();
                let under = pieces
                    .iter()
                    .flat_map(|p| {
                        let cos = ((p.b - p.a).xy().len() / p.length_mm().max(1e-9)).max(0.1);
                        // Only over the ceiling: a rafter goes on past it on both sides.
                        let half = p.size.h / 2.0 / cos;
                        let m = (p.a + p.b) * 0.5;
                        [m.z - half - lift(flat(m))]
                    })
                    .fold(f64::MAX, f64::min);
                let mut bearers: Vec<[Vec2; 2]> = Vec::new();
                // A tie in several lengths is one line.
                for p in &pieces {
                    let (a, b) = (flat(p.a), flat(p.b));
                    let near = |l: &&mut [Vec2; 2]| (a - l[0]).cross((l[1] - l[0]).normalized()).abs() * k < 60.0;
                    match bearers.iter_mut().find(near) {
                        Some(l) => {
                            let way = (l[1] - l[0]).normalized();
                            let mut at = [l[0], l[1], a, b];
                            at.sort_by(|p, q| p.dot(way).total_cmp(&q.dot(way)));
                            *l = [at[0], at[3]];
                        }
                        None => bearers.push([a, b]),
                    }
                }
                let support = match (f.model.steel(), slope) {
                    (true, _) => CeilingSupport::Steel,
                    (_, Some(_)) => CeilingSupport::Rafters,
                    _ => CeilingSupport::Trusses,
                };
                take(CeilingAbove { support, under_mm: (!pieces.is_empty()).then_some(under + up), bearers });
            } else if slope.is_some() {
                // Under the rafters, nothing else carries it.
            } else if let Some(s) = super::slab_of(e) {
                if !world_to_block(i, middle).is_some_and(|p| point_in_polygon(&s.outline, p)) {
                    continue;
                }
                let under_mm = Some(up + s.elevation_mm - s.thickness_mm);
                let bearers = s.joist_lines().iter().map(|l| l.map(|p| block_to_world(i, p))).collect();
                take(CeilingAbove { support: s.joists.map_or(CeilingSupport::Concrete, |j| j.support()), under_mm, bearers });
            } else if let Some(o) = super::struct_of(e).filter(|o| o.kind == super::StructKind::Beam && o.concrete().is_none()) {
                let ends = [Vec2::ZERO, Vec2::new(o.length, 0.0)].map(|p| block_to_world(i, p));
                let line = |a: Vec2, b: Vec2| cadcraft_geom::Segment::Line(cadcraft_geom::Line::new(a, b));
                let beam = line(ends[0], ends[1]);
                let crosses = |k: usize| !cadcraft_geom::intersect_segments(&beam, &line(outline[k], outline[(k + 1) % outline.len()])).is_empty();
                let meets = point_in_polygon(outline, ends[0].lerp(ends[1], 0.5)) || (0..outline.len()).any(crosses);
                // A ceiling hangs under the lower end of a beam that slopes.
                let low = up + o.elevation_mm + o.rise_mm.min(0.0);
                if meets && low > over_mm {
                    beams.push((ends, low));
                }
            }
        }
        // One beam alone carries no ceiling.
        if beams.len() > 1 {
            let under_mm = beams.iter().map(|b| b.1).min_by(f64::total_cmp);
            take(CeilingAbove { support: CeilingSupport::Steel, under_mm, bearers: beams.iter().map(|b| b.0).collect() });
        }
        if best.under_mm.is_none() && slope.is_none() {
            best.under_mm = level.map(|l| l.height_mm).filter(|h| *h > over_mm);
        }
        best.bearers.truncate(MAX_BEARERS);
        best
    }

    /// The lower part of ceiling `h` that boxes in duct `duct`, `gap_mm` round it: `None` when the duct does not come out under the ceiling, or is not
    /// under it.
    pub fn casing_of_duct(&self, h: crate::Handle, duct: crate::Handle, gap_mm: f64) -> Option<CeilingDrop> {
        let (p, a, b) = self.duct_ends(duct)?;
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(c)) = (&e.kind, super::ceiling_of(e)) else { return None };
        let low = match (p.altitude_at_mm(false), p.altitude_at_mm(true)) {
            (Some(x), Some(y)) => x.min(y),
            _ => *super::laid_ducts(self).get(&duct)?,
        };
        let (wide, _) = super::run_heights::section(&p);
        let drop_mm = c.elevation_mm - low + gap_mm;
        if low >= c.elevation_mm {
            return None;
        }
        let (a, b) = (world_to_block(i, a)?, world_to_block(i, b)?);
        let (way, half) = ((b - a).normalized(), c.units.to_units(wide / 2.0 + gap_mm));
        let side = way.perp();
        let mut ring = c.outline.clone();
        for keep in [&(|q: Vec2| (q - a).dot(way)) as &dyn Fn(Vec2) -> f64, &|q| (b - q).dot(way), &|q| half - (q - a).dot(side), &|q| {
            half + (q - a).dot(side)
        }] {
            ring = crate::entity::clip_half_plane(&ring, keep);
        }
        ring.dedup_by(|p, q| p.near(*q, 1e-9));
        (ring.len() > 2 && shoelace(&ring).abs() > 1e-12).then_some(CeilingDrop { outline: ring, drop_mm })
    }

    /// Ceiling `h` once it has read again what it hangs from and turned its framework to it. `None` when nothing changes, or for a plain grid of tiles.
    pub fn refitted_ceiling(&self, h: crate::Handle) -> Option<CeilingParams> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(mut c)) = (&e.kind, super::ceiling_of(e)) else { return None };
        let b = c.build.as_ref()?;
        let outline: Vec<Vec2> = c.outline.iter().map(|p| block_to_world(i, *p)).collect();
        // The way up of the block, turned and mirrored with it.
        let slope = b.slope.map(|s| {
            let up = block_to_world(i, Vec2::from_angle(s.toward_deg.to_radians())) - block_to_world(i, Vec2::ZERO);
            CeilingSlope { toward_deg: up.angle().to_degrees(), ..s }
        });
        let mut above = self.above_ceiling(&outline, crate::storey_key(&e.common.xdata), c.elevation_mm, slope);
        for p in above.bearers.iter_mut().flatten() {
            // Rounded, so that reading the same thing twice gives the same.
            let q = world_to_block(i, *p)?;
            *p = Vec2::new((q.x * 1e6).round() / 1e6, (q.y * 1e6).round() / 1e6);
        }
        above.under_mm = above.under_mm.map(|z| (z * 100.0).round() / 100.0);
        let b = c.build.as_mut()?;
        if b.above == above {
            return None;
        }
        b.above = above;
        c.settle();
        Some(c)
    }
}
