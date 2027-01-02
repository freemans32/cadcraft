//! Crossovers, walkways and platforms: a floor on beams, held up, with railings, and stairs, ladders, ramps and gates on its sides. The three are one object,
//! so that one becomes another without drawing it again. Nothing here checks what it carries.

use cadcraft_geom::{Vec2, Vec3, point_in_polygon, polygon_centroid, shoelace};
use serde::{Deserialize, Serialize};

use super::metalwork::{Metalwork, WorkFill, WorkFinish, WorkQuantity, WorkRole, add_quantities, choices};
use super::part::{line, poly};
use super::railing::{GateKind, RailFill, RailOpening, RailSizes, RailStyle, RailWork, rail_work};
use super::roof::offset_outline;
use super::slab::block_to_world;
use super::stairwork::{StairSizes, StairStyle, StairWork, stair_work};
use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, RawTag, Result};

/// The registered application name and format of a walkway's data.
pub const WALK_APP: &str = "CADCRAFT_WALKWAY";
const WALK_FORMAT: &str = "WALKWAY1";
/// The layers of its structure, of its floor and of its railings.
pub const WALK_LAYER: &str = "A-WALK";
pub const WALK_FLOOR_LAYER: &str = "A-WALK-FLOR";
pub const WALK_RAIL_LAYER: &str = "A-WALK-HRAL";
pub const MAX_WALK_POINTS: usize = 100;
const MAX_ACCESSES: usize = 40;
const MAX_HOLES: usize = 40;
/// Most beams, legs or joints of one walkway in each direction.
const MAX_ROWS: usize = 400;
/// The railings stand this far inside the edge of the floor, mm.
const RAIL_INSET_MM: f64 = 30.0;
/// A floor that climbs more than this, rise over run, has steps.
const STEPPED: f64 = 0.21;

choices! {
    WalkKind {
        Walkway = "walkway", "Walkway";
        Crossover = "crossover", "Crossover";
        Platform = "platform", "Platform";
    }
}

choices! {
    /// What one walks on.
    WalkFloorKind {
        Pressed = "pressed", "Pressed grating";
        Welded = "welded", "Welded grating";
        Composite = "composite", "Composite grating";
        Chequer = "chequer", "Chequer plate";
        Wood = "wood", "Wooden boards";
    }
}

choices! {
    /// What holds it up.
    WalkSupport {
        Legs = "legs", "Legs on base plates";
        Adjustable = "adjustable", "Adjustable feet";
        Pads = "pads", "Soft pads for a waterproof roof";
        Ballast = "ballast", "Weighted feet";
        Brackets = "brackets", "Wall brackets";
        Hangers = "hangers", "Hanging rods";
        Ends = "ends", "Resting on its two ends";
    }
}

choices! {
    /// A way onto it.
    AccessKind {
        Stair = "stair", "Stair";
        Ladder = "ladder", "Ladder";
        CagedLadder = "cagedLadder", "Ladder with a cage";
        Ramp = "ramp", "Ramp";
        Gate = "gate", "Hinged gate";
        Sliding = "sliding", "Sliding gate";
        Chain = "chain", "Chain";
        Open = "open", "Left open";
    }
}

/// A way onto a walkway, on one of its edges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkAccess {
    pub kind: AccessKind,
    /// The edge it is on: "start", "end", "left1", "right2"… of a walkway, "side3" of a platform.
    pub edge: String,
    /// Where its middle is along the edge, 0 to 1.
    pub at: f64,
    pub width_mm: f64,
    /// The slope of a stair or a ramp, degrees.
    pub slope_deg: f64,
    pub riser_max_mm: f64,
    /// The height of the floor it starts from, above the foot of the walkway, mm.
    #[serde(default)]
    pub foot_mm: f64,
    /// A gate opens to the other side.
    #[serde(default)]
    pub flip: bool,
    pub stair: StairStyle,
}

impl WalkAccess {
    pub fn new(kind: AccessKind, edge: &str) -> WalkAccess {
        let (width_mm, slope_deg) = match kind {
            AccessKind::Ladder | AccessKind::CagedLadder => (450.0, 90.0),
            AccessKind::Ramp => (1000.0, 7.0),
            AccessKind::Stair => (800.0, 38.0),
            _ => (900.0, 0.0),
        };
        WalkAccess {
            kind,
            edge: edge.into(),
            at: 0.5,
            width_mm,
            slope_deg,
            riser_max_mm: 200.0,
            foot_mm: 0.0,
            flip: false,
            stair: StairStyle { rail_height_mm: 1100.0, ..StairStyle::metal() },
        }
    }

    /// The steps of a stair that climbs `rise` mm.
    fn steps(&self, rise: f64, width_mm: f64) -> (StairSizes, StairStyle) {
        let risers = ((rise / self.riser_max_mm - 1e-6).ceil() as usize).clamp(1, super::MAX_RISERS).max(self.stair.fewest_risers());
        let riser_mm = rise / risers as f64;
        let going_mm = riser_mm / self.slope_deg.clamp(15.0, 80.0).to_radians().tan();
        // A steep stair has its treads one over the other, so that a foot fits on them.
        let nosing_mm = self.stair.nosing_mm.max((240.0 - going_mm).clamp(0.0, 200.0));
        (StairSizes { width_mm, going_mm, riser_mm, risers }, StairStyle { nosing_mm, ..self.stair.clone() })
    }
}

/// An edge whose railing is not the one of the rest: none, or another fill or height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkSide {
    pub edge: String,
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<RailFill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
}

/// The walkway. A crossover and a walkway follow the middle line of their floor; a platform has its outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkParams {
    pub name: String,
    pub kind: WalkKind,
    /// The middle line, open, or the outline of what is drawn by it ([`WalkParams::by_outline`]), anticlockwise, in the block's coordinates, the first point at the origin.
    pub path: Vec<Vec2>,
    /// A walkway drawn by its outline, as a platform always is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outlined: bool,
    pub width_mm: f64,
    /// The width of each length when they are not all the same, mm; the last one goes on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widths_mm: Vec<f64>,
    /// The top of the floor above its foot, and how much higher each point of the path is, mm.
    pub height_mm: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rises_mm: Vec<f64>,
    #[serde(default)]
    pub elevation_mm: f64,
    /// Holes in a platform, for ducts and columns, in the block's coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Vec2>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accesses: Vec<WalkAccess>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<WalkSide>,
    pub rail_height_mm: f64,
    pub post_spacing_mm: f64,
    pub post_mm: f64,
    pub rail_mm: f64,
    pub rail: RailStyle,
    pub floor: WalkFloorKind,
    /// The mesh of a grating: between its bearing bars, and between its cross bars, mm.
    pub mesh_mm: (f64, f64),
    pub floor_mm: f64,
    /// The longest panel of the floor, mm.
    pub panel_mm: f64,
    /// The bearing bars run along the walkway, not across it.
    #[serde(default)]
    pub turned: bool,
    #[serde(default)]
    pub serrated: bool,
    /// A plate around the floor hides the ends of its bars.
    #[serde(default)]
    pub edge_plate: bool,
    /// The section of its beams ("IPE 120", "UPN 100", or a tube "100x50x4") and of its legs.
    pub beam: String,
    pub leg: String,
    /// The most between two cross beams, and between two supports, mm.
    pub joist_mm: f64,
    pub support: WalkSupport,
    pub support_mm: f64,
    /// Where the supports are along the path, mm, when they are chosen one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports_at_mm: Vec<f64>,
    #[serde(default)]
    pub brace: bool,
    /// The length of hanging rods over the floor, mm.
    pub hang_mm: f64,
    pub finish: WorkFinish,
    /// The top of what it goes over, above its foot, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over_mm: Option<f64>,
    pub show_label: bool,
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

/// The height and the width of a section, mm, its mass per metre, and its name when it is a rolled one.
fn section(text: &str) -> Option<(f64, f64, Option<f64>, Option<String>)> {
    if let Some(s) = cadcraft_hvac::parse_section(text) {
        return Some((s.h_mm, s.b_mm, Some(s.kg_m), Some(s.designation())));
    }
    let t = text.trim().to_ascii_lowercase().replace(['×', '*'], "x").replace(',', ".");
    let v: Vec<f64> = t.split('x').map(|v| v.trim().parse::<f64>().ok()).collect::<Option<_>>()?;
    let ok = |v: f64| (20.0..=1000.0).contains(&v);
    match v[..] {
        [h, b] if ok(h) && ok(b) => Some((h, b, None, None)),
        [h, b, e] if ok(h) && ok(b) && e >= 1.0 && 2.0 * e < h.min(b) => Some((h, b, Some(2.0 * e * (h + b - 2.0 * e) * 7.85e-3), None)),
        _ => None,
    }
}

/// A walkway built, in millimetres from the origin of its block.
#[derive(Clone, Debug, Default)]
pub struct WalkBuilt {
    pub frame: Metalwork,
    pub rails: Vec<RailWork>,
    pub stairs: Vec<PlacedStair>,
    /// The floor: its outline, its joints and its area, m².
    pub outline: Vec<Vec3>,
    pub joints: Vec<(Vec2, Vec2)>,
    pub floor_m2: f64,
    pub ladders: Vec<(Vec2, Vec2)>,
    /// What each ladder is and how high it goes up, mm.
    pub ladder_makes: Vec<(AccessKind, f64)>,
    /// The sizes and the make of each of its `rails`.
    pub rail_makes: Vec<(RailSizes, RailStyle)>,
    pub ramps: Vec<Vec<Vec2>>,
    pub feet: Vec<Vec3>,
}

/// A stair of a walkway: its steps in their own place, turned by `angle` and moved to `at`.
#[derive(Clone, Debug)]
pub struct PlacedStair {
    pub built: StairWork,
    pub sizes: StairSizes,
    pub style: StairStyle,
    pub angle: f64,
    pub at: Vec3,
}

/// The height of the floor whose edge is `ring` at `p` inside it: that of its plane, or of its edges when they are not in one.
fn height_at(ring: &[Vec3], p: Vec2) -> f64 {
    let first = ring.first().map_or(0.0, |q| q.z);
    if ring.iter().all(|q| (q.z - first).abs() < 1e-9) {
        return first;
    }
    // Each corner weighs by the angles its two sides are seen under, and by how near it is (the mean value coordinates of `p`).
    let n = ring.len();
    let to = |i: usize| ring[i % n].xy() - p;
    let mut halves = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (to(i), to(i + 1));
        let (r, s) = (a.len(), b.len());
        let open = r * s + a.dot(b);
        if open <= 1e-9 * (r * s).max(1.0) {
            // On the edge itself.
            return ring[i].z + (ring[(i + 1) % n].z - ring[i].z) * r / (r + s).max(1e-9);
        }
        halves.push(a.cross(b) / open);
    }
    let weight = |i: usize| (halves[(i + n - 1) % n] + halves[i]) / to(i).len().max(1e-9);
    let all: f64 = (0..n).map(weight).sum();
    if all.abs() < 1e-12 { first } else { (0..n).map(|i| weight(i) * ring[i].z).sum::<f64>() / all }
}

impl WalkParams {
    pub fn new(name: &str, kind: WalkKind, path: Vec<Vec2>, units: HvacUnits) -> WalkParams {
        let accesses = match kind {
            WalkKind::Crossover => vec![WalkAccess::new(AccessKind::Stair, "start"), WalkAccess::new(AccessKind::Stair, "end")],
            WalkKind::Walkway => vec![WalkAccess::new(AccessKind::Stair, "start")],
            WalkKind::Platform => vec![WalkAccess::new(AccessKind::Stair, "side1")],
        };
        WalkParams {
            name: name.trim().to_string(),
            kind,
            path,
            outlined: false,
            width_mm: 800.0,
            widths_mm: Vec::new(),
            height_mm: 1000.0,
            rises_mm: Vec::new(),
            elevation_mm: 0.0,
            holes: Vec::new(),
            accesses,
            sides: Vec::new(),
            rail_height_mm: 1100.0,
            post_spacing_mm: 1500.0,
            post_mm: 40.0,
            rail_mm: 40.0,
            rail: RailStyle::work_place(),
            floor: WalkFloorKind::Pressed,
            mesh_mm: (30.0, 30.0),
            floor_mm: 30.0,
            panel_mm: 1000.0,
            turned: false,
            serrated: false,
            edge_plate: false,
            beam: "UPN 100".into(),
            leg: "60x60x4".into(),
            joist_mm: 1000.0,
            support: WalkSupport::Legs,
            support_mm: 2000.0,
            supports_at_mm: Vec::new(),
            brace: false,
            hang_mm: 2000.0,
            finish: WorkFinish::Galvanised,
            over_mm: None,
            show_label: true,
            label_height_mm: 150.0,
            units,
        }
    }

    /// Whether its path is the outline of its floor, not its middle line.
    pub fn by_outline(&self) -> bool {
        self.kind == WalkKind::Platform || self.outlined
    }

    /// The same walkway, its path being the outline of its floor: its ways up go to its shortest edge, an end of it.
    pub fn outlined(mut self) -> WalkParams {
        self.outlined = true;
        let (ring, names) = self.edges();
        let long = |e: usize| ring[e].xy().dist(ring[(e + 1) % ring.len()].xy());
        if let Some(e) = (0..ring.len()).min_by(|a, b| long(*a).total_cmp(&long(*b))) {
            self.accesses.iter_mut().for_each(|a| a.edge.clone_from(&names[e]));
        }
        self
    }

    pub fn validate(&self) -> Result<()> {
        check_name("walkway", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        let usable = |ring: &[Vec2]| ring.iter().all(|p| p.is_finite() && p.x.abs() < 1e12 && p.y.abs() < 1e12);
        let least = if self.by_outline() { 3 } else { 2 };
        if self.path.len() < least || self.path.len() > MAX_WALK_POINTS || !usable(&self.path) {
            return Err(invalid(format!("A walkway has {least} to {MAX_WALK_POINTS} usable points.")));
        }
        let k = self.units.mm_per_unit;
        if self.path.windows(2).any(|w| w[0].dist(w[1]) * k < 10.0) || self.length_mm() > 1.0e6 {
            return Err(invalid("The points of a walkway are 10 mm apart at least, and it is 1000 m long at most."));
        }
        if self.by_outline() && (shoelace(&self.path).abs() * k * k < 1.0e4 || crosses_itself(&self.path)) {
            return Err(invalid("The outline of the floor crosses itself or has no area."));
        }
        if !ok(self.width_mm, 300.0, 20_000.0) || self.widths_mm.len() > MAX_WALK_POINTS || !self.widths_mm.iter().all(|w| ok(*w, 300.0, 20_000.0)) {
            return Err(invalid("A walkway is 300 to 20000 mm wide."));
        }
        if !ok(self.height_mm, 50.0, 50_000.0) || !ok(self.elevation_mm, -1.0e5, 1.0e6) {
            return Err(invalid("The floor of a walkway is 50 to 50000 mm above its foot."));
        }
        if self.rises_mm.len() > MAX_WALK_POINTS || !self.rises_mm.iter().all(|z| z.is_finite() && self.height_mm + z >= 50.0 && *z <= 50_000.0) {
            return Err(invalid("The floor of a walkway is 50 mm above its foot at least, all along."));
        }
        if self.holes.len() > MAX_HOLES || !self.holes.iter().all(|h| (3..=MAX_WALK_POINTS).contains(&h.len()) && usable(h)) {
            return Err(invalid(format!("A platform has at most {MAX_HOLES} holes of 3 points or more.")));
        }
        if self.accesses.len() > MAX_ACCESSES || self.sides.len() > 2 * MAX_WALK_POINTS + 2 {
            return Err(invalid(format!("A walkway has at most {MAX_ACCESSES} ways onto it.")));
        }
        for a in &self.accesses {
            let sized =
                ok(a.at, 0.0, 1.0) && ok(a.width_mm, 300.0, 20_000.0) && ok(a.riser_max_mm, 100.0, 350.0) && ok(a.foot_mm, -50_000.0, 50_000.0);
            if !(sized && ok(a.slope_deg, 0.0, 90.0)) {
                return Err(invalid("A way onto a walkway is 300 to 20000 mm wide, with risers of 100 to 350 mm at most."));
            }
            a.stair.validate()?;
        }
        if !(ok(self.rail_height_mm, 300.0, 3000.0)
            && ok(self.post_spacing_mm, 200.0, 5000.0)
            && ok(self.post_mm, 10.0, 300.0)
            && ok(self.rail_mm, 5.0, 300.0))
        {
            return Err(invalid("The railing of a walkway is 300 to 3000 mm high, with posts 200 to 5000 mm apart."));
        }
        self.rail.validate(self.rail_height_mm)?;
        for h in self.sides.iter().filter_map(|s| s.height_mm) {
            if !ok(h, 300.0, 3000.0) {
                return Err(invalid("The railing of a walkway is 300 to 3000 mm high, with posts 200 to 5000 mm apart."));
            }
            self.rail.validate(h)?;
        }
        if !(ok(self.mesh_mm.0, 5.0, 300.0) && ok(self.mesh_mm.1, 5.0, 300.0) && ok(self.floor_mm, 3.0, 200.0) && ok(self.panel_mm, 200.0, 10_000.0))
        {
            return Err(invalid("A grating has a mesh of 5 to 300 mm, is 3 to 200 mm thick, in panels of 200 to 10000 mm."));
        }
        if section(&self.beam).is_none() || section(&self.leg).is_none() {
            return Err(invalid("A beam is a section of the table (IPE 120, UPN 100) or a tube like 100x50x4."));
        }
        if !(ok(self.joist_mm, 200.0, 10_000.0) && ok(self.support_mm, 300.0, 20_000.0) && ok(self.hang_mm, 100.0, 50_000.0)) {
            return Err(invalid("The supports of a walkway are 300 to 20000 mm apart, its cross beams 200 to 10000 mm."));
        }
        if self.supports_at_mm.len() > MAX_ROWS || !self.supports_at_mm.iter().all(|s| ok(*s, 0.0, 1.0e6)) {
            return Err(invalid("The places of the supports of a walkway are millimetres along it."));
        }
        Ok(())
    }

    /// Refuses what cannot be built though it can be read: a floor lower than its beams, or brackets with no wall to hold them.
    pub fn check_held(&self) -> Result<()> {
        if self.by_outline() && self.support == WalkSupport::Brackets {
            return Err(invalid(
                "Wall brackets hold a walkway drawn by its middle line, the wall on its left: a floor drawn by its outline stands on legs or hangs.",
            ));
        }
        let stands = !matches!(self.support, WalkSupport::Ends | WalkSupport::Hangers);
        if stands && self.under_mm() < 1.0 {
            return Err(invalid("The floor is too low for its beams and its supports: raise it, take a smaller beam, or rest it on its ends."));
        }
        Ok(())
    }

    fn mm(&self, p: Vec2) -> Vec2 {
        p * self.units.mm_per_unit
    }

    /// The length of the middle line, or of the outline of a platform, mm.
    pub fn length_mm(&self) -> f64 {
        let around = if self.by_outline() { self.path.first().zip(self.path.last()).map_or(0.0, |(a, b)| a.dist(*b)) } else { 0.0 };
        (self.path.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() + around) * self.units.mm_per_unit
    }

    fn rise_at(&self, i: usize) -> f64 {
        self.height_mm + self.rises_mm.get(i).copied().unwrap_or(0.0)
    }

    fn width_of(&self, length: usize) -> f64 {
        self.widths_mm.get(length).or(self.widths_mm.last()).copied().unwrap_or(self.width_mm)
    }

    /// The two sides of a walkway's floor at each point of its path: right, then left, mm.
    fn borders(&self) -> (Vec<Vec3>, Vec<Vec3>) {
        let p: Vec<Vec2> = self.path.iter().map(|p| self.mm(*p)).collect();
        let n = p.len();
        let side = |sign: f64| -> Vec<Vec3> {
            let ways: Vec<(Vec2, Vec2)> = (0..n - 1)
                .map(|i| {
                    let d = (p[i + 1] - p[i]).normalized();
                    (d, d.perp() * (sign * self.width_of(i) / 2.0))
                })
                .collect();
            (0..n)
                .map(|i| {
                    let (before, after) = (i.checked_sub(1).map(|k| ways[k]), ways.get(i).copied());
                    let q = match (before, after) {
                        (Some((d0, o0)), Some((d1, o1))) => {
                            // Where the two sides meet; along the same line, halfway between them.
                            let cross = d0.cross(d1);
                            if cross.abs() < 0.05 {
                                p[i] + (o0 + o1) * 0.5
                            } else {
                                let t = ((p[i] + o1) - (p[i] + o0)).cross(d1) / cross;
                                // A very sharp corner is not carried further than twice the width.
                                p[i] + o0 + d0 * t.clamp(-2.0 * o0.len(), 2.0 * o0.len())
                            }
                        }
                        (Some((_, o)), None) | (None, Some((_, o))) => p[i] + o,
                        (None, None) => p[i],
                    };
                    q.to3(self.rise_at(i))
                })
                .collect()
        };
        (side(-1.0), side(1.0))
    }

    /// The outline of the floor, anticlockwise, and the name of each edge.
    pub fn edges(&self) -> (Vec<Vec3>, Vec<String>) {
        if self.by_outline() {
            let mut ring: Vec<Vec3> = self.path.iter().enumerate().map(|(i, p)| self.mm(*p).to3(self.rise_at(i))).collect();
            if shoelace(&self.path) < 0.0 {
                ring.reverse();
            }
            let names = (1..=ring.len()).map(|k| format!("side{k}")).collect();
            return (ring, names);
        }
        let (right, left) = self.borders();
        let n = right.len() - 1;
        let mut names: Vec<String> = (1..=n).map(|k| format!("right{k}")).collect();
        names.push("end".into());
        names.extend((1..=n).rev().map(|k| format!("left{k}")));
        names.push("start".into());
        (right.into_iter().chain(left.into_iter().rev()).collect(), names)
    }

    /// How its floor and its ramps are filled, and what they are made of.
    fn floor_make(&self) -> (WorkFill, WorkFinish) {
        let fill = match self.floor {
            WalkFloorKind::Chequer | WalkFloorKind::Wood => WorkFill::Solid,
            _ => WorkFill::Grating { bearing_mm: self.mesh_mm.0, cross_mm: self.mesh_mm.1 },
        };
        let finish = match self.floor {
            WalkFloorKind::Wood => WorkFinish::Wood,
            WalkFloorKind::Composite => WorkFinish::Composite,
            _ => self.finish,
        };
        (fill, finish)
    }

    /// The floor's plates and joints. A length that climbs too much for a floor has steps.
    fn lay_floor(&self, out: &mut WalkBuilt) {
        let (fill, finish) = self.floor_make();
        if self.by_outline() {
            let holes: Vec<Vec<Vec2>> = self.holes.iter().map(|h| h.iter().map(|p| self.mm(*p)).collect()).collect();
            let flat: Vec<Vec2> = out.outline.iter().map(|p| p.xy()).collect();
            let gone: f64 = holes.iter().map(|h| shoelace(h).abs()).sum();
            // A floor that slopes is larger than it looks from above.
            let corner = out.outline[0];
            let whole = out.outline.windows(2).fold(Vec3::ZERO, |sum, w| sum + (w[0] - corner).cross(w[1] - corner)).len() / 2.0;
            let seen = shoelace(&flat).abs();
            out.floor_m2 = (seen - gone).max(0.0) * (whole / seen.max(1.0)).max(1.0) / 1.0e6;
            let way = self.long_way(&flat);
            for (turn, step) in [(0.0, 1000.0_f64.max(self.panel_mm)), (std::f64::consts::FRAC_PI_2, self.panel_mm)] {
                out.joints.extend(rows(&flat, &holes, way + turn, step));
            }
            let edge = out.outline.clone();
            let z = |p: &Vec2| p.to3(height_at(&edge, *p));
            // The bearing bars go along the first side.
            let first = flat
                .iter()
                .zip(flat.iter().cycle().skip(1))
                .enumerate()
                .max_by(|a, b| a.1.0.dist(*a.1.1).total_cmp(&b.1.0.dist(*b.1.1)))
                .map_or(0, |e| e.0);
            let mut ring = out.outline.clone();
            let n = ring.len();
            ring.rotate_left((first + usize::from(!self.turned)) % n);
            out.frame.plate(ring, self.floor_mm, fill, WorkRole::Floor, finish);
            if let Some(p) = out.frame.plates.last_mut() {
                p.holes = holes.iter().map(|h| h.iter().map(z).collect()).collect();
            }
            return;
        }
        let (right, left) = self.borders();
        for i in 0..right.len() - 1 {
            let (r, l) = ((right[i], right[i + 1]), (left[i], left[i + 1]));
            let long = ((r.0 + l.0) * 0.5).xy().dist(((r.1 + l.1) * 0.5).xy());
            let climb = r.1.z - r.0.z;
            let area = shoelace(&[r.0.xy(), r.1.xy(), l.1.xy(), l.0.xy()]).abs();
            out.floor_m2 += area * (climb / long.max(1.0)).hypot(1.0) / 1.0e6;
            let stepped = climb.abs() > STEPPED * long;
            // The panels are laid square, and cut where the walkway turns.
            let (from, d) = (self.mm(self.path[i]), (self.mm(self.path[i + 1]) - self.mm(self.path[i])).normalized());
            let ring = [r.0, r.1, l.1, l.0];
            let along = |p: &Vec3| (p.xy() - from).dot(d);
            let (low, high) = ring.iter().map(along).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
            let n = if stepped { (climb.abs() / 190.0).ceil() } else { ((high - low) / self.panel_mm - 1e-6).ceil() }.clamp(1.0, MAX_ROWS as f64)
                as usize;
            let at = |k: usize| low + (high - low) * k as f64 / n as f64;
            for k in 0..n {
                let mut q = between(&ring, along, at(k), at(k + 1));
                if q.len() < 3 {
                    continue;
                }
                if stepped {
                    let z = r.0.z + climb * (k as f64 + if climb > 0.0 { 1.0 } else { 0.0 }) / n as f64;
                    q.iter_mut().for_each(|p| p.z = z);
                }
                // Its bearing bars go along its first side: across the walkway, or along it.
                let m = q.len();
                let across = (0..m).max_by(|a, b| {
                    let side = |e: usize| (q[(e + 1) % m] - q[e]).xy().cross(d).abs();
                    side(*a).total_cmp(&side(*b))
                });
                q.rotate_left((across.unwrap_or(0) + usize::from(self.turned)) % m);
                let cut: Vec<Vec2> = q.iter().filter(|p| (along(p) - at(k)).abs() < 0.5).map(|p| p.xy()).collect();
                out.frame.plate(q, self.floor_mm, fill, if stepped { WorkRole::Tread } else { WorkRole::Floor }, finish);
                if let ([a, b], true) = (&cut[..], k > 0) {
                    out.joints.push((*a, *b));
                }
            }
            if i > 0 {
                out.joints.push((r.0.xy(), l.0.xy()));
            }
        }
    }

    /// The way the longest side of a platform goes, radians.
    fn long_way(&self, flat: &[Vec2]) -> f64 {
        let sides = flat.iter().zip(flat.iter().cycle().skip(1));
        sides.max_by(|a, b| a.0.dist(*a.1).total_cmp(&b.0.dist(*b.1))).map_or(0.0, |(a, b)| (*b - *a).angle())
    }

    /// The beams under the floor, and what holds them up.
    fn hold(&self, out: &mut WalkBuilt) {
        let (Some((h, b, _, name)), Some((lh, lb, ..))) = (section(&self.beam), section(&self.leg)) else { return };
        let down = self.floor_mm + h / 2.0;
        let drop = Vec3::new(0.0, 0.0, -down);
        let f = self.finish;
        let beam = |m: &mut Metalwork, a: Vec3, c: Vec3| {
            m.bar(a + drop, c + drop, (b, h, false), WorkRole::Beam, f);
            if let Some(x) = m.bars.last_mut() {
                x.section = name.clone();
            }
        };
        let low = self.floor_mm + h;
        if self.by_outline() {
            let flat: Vec<Vec2> = out.outline.iter().map(|p| p.xy()).collect();
            let holes: Vec<Vec<Vec2>> = self.holes.iter().map(|h| h.iter().map(|p| self.mm(*p)).collect()).collect();
            let inner = offset_outline(&flat, -b / 2.0);
            let ring = out.outline.clone();
            let at = |p: Vec2| p.to3(height_at(&ring, p));
            for (a, c) in inner.iter().zip(inner.iter().cycle().skip(1)) {
                beam(&mut out.frame, at(*a), at(*c));
            }
            let way = self.long_way(&flat);
            for (a, c) in rows(&inner, &holes, way + std::f64::consts::FRAC_PI_2, self.joist_mm) {
                beam(&mut out.frame, at(a), at(c));
            }
            // The legs: at the corners, along the sides, and inside when it is large.
            let legs = offset_outline(&flat, -(lh.max(lb) / 2.0 + 5.0));
            let mut feet: Vec<Vec2> = Vec::new();
            for (a, c) in legs.iter().zip(legs.iter().cycle().skip(1)) {
                let n = (a.dist(*c) / self.support_mm - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
                feet.extend((0..n).map(|k| *a + (*c - *a) * (k as f64 / n as f64)));
            }
            let far = |p: Vec2| flat.iter().zip(flat.iter().cycle().skip(1)).all(|(a, c)| away(p, *a, *c) > self.support_mm * 0.6);
            for (a, c) in rows(&flat, &holes, way + std::f64::consts::FRAC_PI_2, self.support_mm) {
                let n = (a.dist(c) / self.support_mm - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
                feet.extend((1..n).map(|k| a + (c - a) * (k as f64 / n as f64)).filter(|p| far(*p)));
            }
            let turn = way;
            let around = legs.len();
            for p in feet.iter().take(MAX_ROWS * 4) {
                self.support_at(out, *p, (at(*p).z - low, low), turn, (lb, lh));
            }
            if self.brace && around > 2 {
                for (a, c) in legs.iter().zip(legs.iter().cycle().skip(1)) {
                    let n = (a.dist(*c) / self.support_mm - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
                    // One bay braced on each side is enough to hold it.
                    let c = *a + (*c - *a) * (1.0 / n as f64);
                    let high = (at(*a).z - low, at(c).z - low);
                    if high.0.min(high.1) > 400.0 {
                        self.cross(&mut out.frame, *a, c, high);
                    }
                }
            }
            return;
        }
        let (right, left) = self.borders();
        let inset = |a: Vec3, c: Vec3, d: f64| a + (c - a).normalized() * d;
        let mut gone = 0.0;
        let total = self.length_mm();
        let count = (total / self.support_mm - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
        let edge = lh.max(lb) / 2.0 + 5.0;
        let places: Vec<f64> = if self.supports_at_mm.is_empty() {
            (0..=count).map(|k| edge + (total - 2.0 * edge).max(0.0) * k as f64 / count as f64).collect()
        } else {
            self.supports_at_mm.clone()
        };
        let mut before: Option<(Vec3, Vec3)> = None;
        for i in 0..right.len() - 1 {
            let long = self.mm(self.path[i]).dist(self.mm(self.path[i + 1]));
            let at = |t: f64| (right[i] + (right[i + 1] - right[i]) * t, left[i] + (left[i + 1] - left[i]) * t);
            let ends = (at(0.0), at(1.0));
            let (a, c) = (
                (inset(ends.0.0, ends.0.1, b / 2.0), inset(ends.0.1, ends.0.0, b / 2.0)),
                (inset(ends.1.0, ends.1.1, b / 2.0), inset(ends.1.1, ends.1.0, b / 2.0)),
            );
            beam(&mut out.frame, a.0, c.0);
            beam(&mut out.frame, a.1, c.1);
            let n = (long / self.joist_mm - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
            let (from, d) = (self.mm(self.path[i]), (self.mm(self.path[i + 1]) - self.mm(self.path[i])).normalized());
            // Square to the walkway, but for what would go past a corner.
            let square = |x: f64| {
                let on = |a: Vec3, b: Vec3| {
                    let (u, v) = ((a.xy() - from).dot(d), (b.xy() - from).dot(d));
                    a + (b - a) * ((x - u) / (v - u).max(1.0)).clamp(0.0, 1.0)
                };
                (on(right[i], right[i + 1]), on(left[i], left[i + 1]))
            };
            // A length shorter than its beam is wide has both in its middle.
            let end = (b / 2.0 / long).min(0.5);
            for k in usize::from(i > 0)..=n {
                let t = k as f64 / n as f64;
                let (r, l) = if k == 0 || k == n { at(t.clamp(end, 1.0 - end)) } else { square(long * t) };
                beam(&mut out.frame, r, l);
            }
            let last = i + 2 == right.len();
            for s in places.iter().filter(|s| **s >= gone && (**s < gone + long || last && **s <= gone + long + 1.0)) {
                let (r, l) = square((s - gone).clamp(0.0, long));
                let (r, l) = (inset(r, l, edge), inset(l, r, edge));
                let turn = (l - r).xy().angle();
                let under = Vec3::new(0.0, 0.0, -low);
                match self.support {
                    WalkSupport::Ends => {}
                    WalkSupport::Hangers => {
                        for p in [r, l] {
                            out.frame.bar(p + under, p + Vec3::new(0.0, 0.0, self.hang_mm), (14.0, 14.0, true), WorkRole::Leg, f);
                            out.feet.push(p + Vec3::new(0.0, 0.0, self.hang_mm));
                        }
                    }
                    WalkSupport::Brackets => {
                        // The wall is on the left: a strut comes down to it from the far side.
                        let wall = l + under + Vec3::new(0.0, 0.0, -lh / 2.0);
                        out.frame.bar(r + under + Vec3::new(0.0, 0.0, -lh / 2.0), wall, (lb, lh, false), WorkRole::Leg, f);
                        let foot = wall + Vec3::new(0.0, 0.0, -(r.xy().dist(l.xy()) * 0.7).min((l.z - low).max(100.0) * 0.8));
                        out.frame.bar(r + under + Vec3::new(0.0, 0.0, -lh), foot, (lb, lh, false), WorkRole::Brace, f);
                        out.feet.push(foot);
                    }
                    _ => {
                        for p in [r, l] {
                            self.support_at(out, p.xy(), (p.z - low, low), turn, (lb, lh));
                        }
                        if let Some((r0, l0)) = before.filter(|_| self.brace) {
                            for (p, q) in [(r0, r), (l0, l)] {
                                if p.z.min(q.z) - low > 400.0 {
                                    self.cross(&mut out.frame, p.xy(), q.xy(), (p.z - low, q.z - low));
                                }
                            }
                        }
                        before = Some((r, l));
                    }
                }
            }
            gone += long;
        }
    }

    /// Two braces across, between the legs at `a` and `b` that are `high` mm high.
    fn cross(&self, m: &mut Metalwork, a: Vec2, b: Vec2, high: (f64, f64)) {
        for (p, q) in [(a.to3(80.0), b.to3(high.1 - 40.0)), (b.to3(80.0), a.to3(high.0 - 40.0))] {
            m.bar(p, q, (8.0, 40.0, false), WorkRole::Brace, self.finish);
        }
    }

    /// A leg at `p`, `high` mm up to the beam, and its foot; a hanging rod for a platform that hangs. The floor is `low` mm over the underside of the beam.
    fn support_at(&self, out: &mut WalkBuilt, p: Vec2, (high, low): (f64, f64), turn: f64, (wide, deep): (f64, f64)) {
        let f = self.finish;
        let square = |half: f64, z: f64| -> Vec<Vec3> {
            [(-half, -half), (half, -half), (half, half), (-half, half)].iter().map(|(x, y)| (p + Vec2::new(*x, *y).rotate(turn)).to3(z)).collect()
        };
        let foot = match self.support {
            WalkSupport::Hangers => {
                let top = high + low + self.hang_mm;
                out.frame.bar(p.to3(high), p.to3(top), (14.0, 14.0, true), WorkRole::Leg, f);
                out.feet.push(p.to3(top));
                return;
            }
            WalkSupport::Ends | WalkSupport::Brackets => return,
            WalkSupport::Legs => (wide.max(deep) + 60.0, 10.0, f),
            WalkSupport::Adjustable => (wide.max(deep) + 40.0, 15.0, f),
            WalkSupport::Pads => (300.0, 60.0, WorkFinish::Composite),
            WalkSupport::Ballast => (400.0, 100.0, WorkFinish::Concrete),
        };
        if high < 1.0 {
            return;
        }
        let (side, thick, finish): (f64, f64, WorkFinish) = foot;
        let screw = if self.support == WalkSupport::Adjustable { 80.0_f64.min(high / 2.0) } else { 0.0 };
        out.frame.plate(square(side / 2.0, thick.min(high)), thick.min(high), WorkFill::Solid, WorkRole::Foot, finish);
        if screw > 0.0 {
            out.frame.bar(p.to3(thick), p.to3(thick + screw), (24.0, 24.0, true), WorkRole::Leg, f);
        }
        if high - thick - screw > 1.0 {
            out.frame.bar(p.to3(thick + screw), p.to3(high), (wide, deep, false), WorkRole::Leg, f);
            if let Some(b) = out.frame.bars.last_mut() {
                b.turn = turn;
            }
        }
        out.feet.push(p.to3(0.0));
    }

    /// The stairs, ladders, ramps and gates, and the openings they make in the railing: the edge, from where to where, and what closes it.
    fn open_accesses(&self, out: &mut WalkBuilt, names: &[String]) -> Vec<(usize, f64, f64, GateKind, bool)> {
        let mut gaps = Vec::new();
        let n = out.outline.len();
        for a in &self.accesses {
            let Some(e) = names.iter().position(|x| x.eq_ignore_ascii_case(a.edge.trim())) else { continue };
            let (from, to) = (out.outline[e], out.outline[(e + 1) % n]);
            let long = from.xy().dist(to.xy());
            let way = (to - from).xy().normalized();
            let outward = way.perp() * -1.0;
            let width = a.width_mm.min(long - 2.0 * RAIL_INSET_MM).max(100.0);
            let s = (long * a.at).clamp(width / 2.0 + RAIL_INSET_MM, (long - width / 2.0 - RAIL_INSET_MM).max(width / 2.0 + RAIL_INSET_MM));
            let middle = from + (to - from) * (s / long.max(1.0));
            let kind = match a.kind {
                AccessKind::Gate => GateKind::Gate,
                AccessKind::Sliding => GateKind::Sliding,
                AccessKind::Chain => GateKind::Chain,
                _ => GateKind::Open,
            };
            gaps.push((e, s - width / 2.0, s + width / 2.0, kind, a.flip));
            let rise = middle.z - a.foot_mm;
            if rise < 1.0 {
                continue;
            }
            let c = middle.xy();
            match a.kind {
                AccessKind::Stair => {
                    let (sizes, style) = a.steps(rise, width);
                    let built = stair_work(sizes, &style);
                    let angle = way.perp().angle() - built.exit_angle;
                    let at = (c - built.exit.rotate(angle)).to3(a.foot_mm);
                    out.stairs.push(PlacedStair { built, sizes, style, angle, at });
                }
                AccessKind::Ladder | AccessKind::CagedLadder => self.ladder(out, (c, outward), a, middle.z),
                AccessKind::Ramp => {
                    let long = rise / a.slope_deg.clamp(1.0, 45.0).to_radians().tan();
                    let half = way * (width / 2.0);
                    let far = c + outward * long;
                    let (p, q) = ((c - half).to3(middle.z), (c + half).to3(middle.z));
                    let (r, s) = ((far + half).to3(a.foot_mm), (far - half).to3(a.foot_mm));
                    let (fill, finish) = self.floor_make();
                    // Anticlockwise from above: the outer side is on the right of the edge.
                    out.frame.plate(vec![q, p, s, r], self.floor_mm, fill, WorkRole::Floor, finish);
                    let sizes = self.rail_sizes(a.stair.rail_height_mm);
                    let (deep, wide, _, name) = section(&self.beam).unwrap_or((100.0, 50.0, None, None));
                    let d = Vec3::new(0.0, 0.0, -self.floor_mm - deep / 2.0);
                    for (on, top, low, flip) in [(a.stair.rail_left, p, s, true), (a.stair.rail_right, q, r, false)] {
                        // Its foot stays over the ground.
                        let start = Vec3::new(low.x, low.y, (low + d).z.max(a.foot_mm + deep / 2.0));
                        out.frame.bar(start, top + d, (wide, deep, false), WorkRole::Beam, self.finish);
                        if let Some(x) = out.frame.bars.last_mut() {
                            x.section.clone_from(&name);
                        }
                        let style = RailStyle { flip, ..self.rail.clone() };
                        if on && let Some(w) = rail_work(&[low, top], sizes, &style, &[]) {
                            out.rails.push(w);
                            out.rail_makes.push((sizes, style));
                        }
                    }
                    out.floor_m2 += width * long.hypot(rise) / 1.0e6;
                    out.ramps.push([q, p, s, r].iter().map(|p| p.xy()).collect());
                }
                _ => {}
            }
        }
        gaps
    }

    /// An upright ladder in front of the edge at `c`, up to a metre over the floor at `top`.
    fn ladder(&self, out: &mut WalkBuilt, (c, outward): (Vec2, Vec2), a: &WalkAccess, top: f64) {
        let (half, f) = (a.width_mm.min(600.0) / 2.0, self.rail.finish);
        let foot = c + outward * 180.0;
        let along = outward.perp();
        let (l, r) = (foot - along * half, foot + along * half);
        for p in [l, r] {
            out.frame.bar(p.to3(a.foot_mm), p.to3(top + 1100.0), (40.0, 40.0, true), WorkRole::Ladder, f);
        }
        let rungs = ((top - a.foot_mm) / 280.0).floor().clamp(1.0, 200.0) as usize;
        for k in 0..rungs {
            let z = top - 280.0 * k as f64;
            out.frame.bar(l.to3(z), r.to3(z), (25.0, 25.0, true), WorkRole::Ladder, f);
        }
        out.ladders.push((l, r));
        out.ladder_makes.push((a.kind, top - a.foot_mm));
        if a.kind != AccessKind::CagedLadder {
            return;
        }
        // The cage starts over a man's head, and goes on as far as the stiles.
        let (from, to) = (a.foot_mm + 2300.0, top + 1100.0);
        if to - from < 300.0 {
            return;
        }
        let hoop: Vec<Vec2> = (0..=8)
            .map(|k| std::f64::consts::PI * f64::from(k) / 8.0)
            .map(|t| foot - along * (t.cos() * half.max(350.0)) + outward * (t.sin() * 700.0))
            .collect();
        let n = ((to - from) / 900.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let z = from + (to - from) * k as f64 / n as f64;
            for w in hoop.windows(2) {
                out.frame.bar(w[0].to3(z), w[1].to3(z), (5.0, 50.0, false), WorkRole::Cage, f);
            }
        }
        for k in [1, 3, 5, 7] {
            out.frame.bar(hoop[k].to3(from), hoop[k].to3(to), (40.0, 5.0, false), WorkRole::Cage, f);
        }
    }

    fn rail_sizes(&self, height_mm: f64) -> RailSizes {
        RailSizes { height_mm, post_spacing_mm: self.post_spacing_mm, post_mm: self.post_mm, rail_mm: self.rail_mm }
    }

    /// The make of the railing of each edge: none, or its fill and its height.
    fn side_of(&self, name: &str) -> Option<(RailFill, f64)> {
        let own = self.sides.iter().rev().find(|s| s.edge.eq_ignore_ascii_case(name));
        match own {
            Some(s) if !s.on => None,
            Some(s) => Some((s.fill.unwrap_or(self.rail.fill), s.height_mm.unwrap_or(self.rail_height_mm))),
            None => Some((self.rail.fill, self.rail_height_mm)),
        }
    }

    /// Its pieces, its foot at height 0.
    pub fn build(&self) -> WalkBuilt {
        let mut out = WalkBuilt::default();
        let (outline, names) = self.edges();
        out.outline = outline;
        self.lay_floor(&mut out);
        if self.edge_plate {
            let n = out.outline.len();
            for i in 0..n {
                let down = Vec3::new(0.0, 0.0, -self.floor_mm / 2.0);
                let (a, b) = (out.outline[i] + down, out.outline[(i + 1) % n] + down);
                out.frame.bar(a, b, (5.0, self.floor_mm, false), WorkRole::Riser, self.finish);
            }
        }
        self.hold(&mut out);
        let gaps = self.open_accesses(&mut out, &names);
        // The railing stands a little inside, but on the very edge when it is fixed to it.
        let inset = if self.rail.mount == super::RailMount::Side { 0.0 } else { RAIL_INSET_MM };
        let flat: Vec<Vec2> = out.outline.iter().map(|p| p.xy()).collect();
        let mut ring: Vec<Vec3> = offset_outline(&flat, -inset).iter().zip(&out.outline).map(|(p, q)| p.to3(q.z)).collect();
        ring.extend(ring.first().copied());
        let mut makes: Vec<(RailFill, f64)> = Vec::new();
        let sides: Vec<Option<(RailFill, f64)>> = names.iter().map(|n| self.side_of(n)).collect();
        for m in sides.iter().flatten() {
            if !makes.contains(m) {
                makes.push(*m);
            }
        }
        let starts: Vec<f64> = ring
            .windows(2)
            .scan(0.0, |s, w| {
                let at = *s;
                *s += w[0].xy().dist(w[1].xy());
                Some(at)
            })
            .collect();
        for (fill, height) in makes {
            let mut openings: Vec<RailOpening> = Vec::new();
            for (e, side) in sides.iter().enumerate() {
                let long = ring[e].xy().dist(ring[e + 1].xy());
                if *side != Some((fill, height)) {
                    openings.push(RailOpening { at_mm: starts[e], width_mm: long, kind: GateKind::Open, flip: false });
                    continue;
                }
                let (from, way) = (ring[e].xy(), (flat[(e + 1) % flat.len()] - flat[e]).normalized());
                for (_, a, b, kind, flip) in gaps.iter().filter(|g| g.0 == e) {
                    let place = |s: f64| (flat[e] + way * s - from).dot(way).clamp(0.0, long);
                    openings.push(RailOpening { at_mm: starts[e] + place(*a), width_mm: place(*b) - place(*a), kind: *kind, flip: *flip });
                }
            }
            let gap_mm = if fill == self.rail.fill { self.rail.gap_mm } else { fill.usual_gap_mm() };
            let style = RailStyle { fill, gap_mm, corner_posts: true, flip: false, ..self.rail.clone() };
            if let Some(w) = rail_work(&ring, self.rail_sizes(height), &style, &openings) {
                out.rails.push(w);
                out.rail_makes.push((self.rail_sizes(height), style));
            }
        }
        out
    }

    /// All its pieces, at their height in the building.
    pub fn metalwork(&self) -> Metalwork {
        let b = self.build();
        let mut all = b.frame;
        b.rails.into_iter().for_each(|r| all.append(r.work));
        for s in b.stairs {
            let mut m = s.built.all();
            m.place(s.angle, s.at);
            all.append(m);
        }
        all.lift(self.elevation_mm);
        all
    }

    /// What is outside the usual guide marks: they say so, and stop nothing.
    pub fn warnings(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let narrow = (0..self.path.len().max(2) - 1).map(|i| self.width_of(i)).fold(f64::MAX, f64::min);
        if !self.by_outline() {
            if narrow < 600.0 {
                out.push("The way through is less than 600 mm wide.");
            } else if narrow < 800.0 {
                out.push("The way through is less than 800 mm wide: for occasional use only.");
            }
        }
        let (_, names) = self.edges();
        let heights: Vec<Option<(RailFill, f64)>> = names.iter().map(|n| self.side_of(n)).collect();
        if heights.iter().flatten().any(|m| m.1 < 1100.0) {
            out.push("A railing is less than 1100 mm high.");
        }
        let closed = |n: &String| self.accesses.iter().any(|a| a.edge.eq_ignore_ascii_case(n));
        if names.iter().zip(&heights).any(|(n, h)| h.is_none() && !closed(n)) {
            out.push("A side has no railing.");
        }
        if self.rail.fill == RailFill::Rails && (self.rail_height_mm - self.rail.toe_mm) / f64::from(self.rail.mid_rails + 1) > 500.0 {
            out.push("There is more than 500 mm between two rails.");
        }
        if self.rail.toe_mm < 100.0 {
            out.push("The toe board is less than 100 mm high.");
        }
        for s in &self.build().stairs {
            let (walk, slope) = (2.0 * s.sizes.riser_mm + s.sizes.going_mm, (s.sizes.riser_mm / s.sizes.going_mm).atan().to_degrees());
            let said = if slope > 45.5 {
                "A stair is steeper than 45°: it is no longer an ordinary stair."
            } else if slope > 38.5 {
                "A stair is steeper than the usual 30 to 38°."
            } else if !(600.0..=660.0).contains(&walk) {
                "Tread + 2 risers of a stair is not within 600 to 660 mm."
            } else {
                continue;
            };
            if !out.contains(&said) {
                out.push(said);
            }
        }
        if self.over_mm.is_some_and(|top| self.under_mm() < top) {
            out.push("The structure touches what it goes over.");
        }
        out
    }

    /// The height of the underside of its beams above its foot, mm: what is free to go under.
    pub fn under_mm(&self) -> f64 {
        let lowest = self.rises_mm.iter().copied().take(self.path.len()).fold(0.0, f64::min);
        self.height_mm + lowest - self.floor_mm - section(&self.beam).map_or(0.0, |s| s.0)
    }

    /// The height its floor needs to go `clear` mm over something `top` mm high, rounded up to 10 mm.
    pub fn height_over(&self, top: f64, clear: f64) -> f64 {
        ((top + clear + self.height_mm - self.under_mm()) / 10.0).ceil() * 10.0
    }

    pub fn quantities(&self) -> Vec<WorkQuantity> {
        let object = self.kind.label();
        let b = self.build();
        let mesh = format!("{:.0}x{:.0}x{:.0} mm", self.mesh_mm.0, self.mesh_mm.1, self.floor_mm);
        let mut floor = match self.floor {
            WalkFloorKind::Chequer | WalkFloorKind::Wood => format!("{}, {:.0} mm", self.floor.label(), self.floor_mm),
            _ => format!("{}, {mesh}", self.floor.label()),
        };
        if self.serrated {
            floor += ", serrated";
        }
        let panels = b.frame.plates.iter().filter(|p| matches!(p.role, WorkRole::Floor | WorkRole::Tread)).count();
        let count = (!self.by_outline()).then_some(panels);
        let mut list = vec![WorkQuantity { area_m2: Some(b.floor_m2), count, ..WorkQuantity::new(object, "Walking surface", floor) }];
        let weigh = |text: &str, m: f64| section(text).and_then(|s| s.2).map(|kg| kg * m);
        let beams = b.frame.length_m(WorkRole::Beam);
        list.push(WorkQuantity { length_m: Some(beams), mass_kg: weigh(&self.beam, beams), ..WorkQuantity::new(object, "Beam", self.beam.clone()) });
        let legs = b.frame.length_m(WorkRole::Leg);
        if legs > 0.0 {
            let rods = self.support == WalkSupport::Hangers;
            let (what, mass) = if rods { ("14 mm".to_string(), None) } else { (self.leg.clone(), weigh(&self.leg, legs)) };
            list.push(WorkQuantity {
                length_m: Some(legs),
                mass_kg: mass,
                ..WorkQuantity::new(object, if rods { "Hanging rod" } else { "Support leg" }, what)
            });
        }
        if !b.feet.is_empty() {
            list.push(WorkQuantity { count: Some(b.feet.len()), ..WorkQuantity::new(object, "Support", self.support.label()) });
        }
        let braces = b.frame.length_m(WorkRole::Brace);
        if braces > 0.0 {
            list.push(WorkQuantity { length_m: Some(braces), ..WorkQuantity::new(object, "Cross bracing", self.finish.label()) });
        }
        if self.edge_plate {
            list.push(WorkQuantity {
                length_m: Some(b.frame.length_m(WorkRole::Riser)),
                ..WorkQuantity::new(object, "Edge plate", self.finish.label())
            });
        }
        for (kind, high) in &b.ladder_makes {
            let high = format!("{}, {:.2} m", kind.label(), high / 1000.0);
            add_quantities(&mut list, vec![WorkQuantity { count: Some(1), ..WorkQuantity::new(object, "Ladder", high) }]);
        }
        for (r, (sizes, style)) in b.rails.iter().zip(&b.rail_makes) {
            add_quantities(&mut list, r.quantities(object, *sizes, style));
        }
        for s in &b.stairs {
            add_quantities(&mut list, s.built.quantities(object, s.sizes, &s.style));
        }
        list
    }

    pub fn label_text(&self) -> String {
        let m = |v: f64| v / 1000.0;
        if self.by_outline() {
            let k = self.units.mm_per_unit;
            return format!("{} {:.1} m²  +{:.2} m", self.name, shoelace(&self.path).abs() * k * k / 1.0e6, m(self.height_mm));
        }
        format!("{} {:.2} x {:.2} m  +{:.2} m", self.name, m(self.length_mm()), m(self.width_of(0)), m(self.height_mm))
    }

    /// The floor with its joints and holes, the railings, the stairs, ladders and ramps, and the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |p: Vec2| (self.units.to_units(p.x), self.units.to_units(p.y));
        let b = self.build();
        let mut pieces: Vec<HvacPiece> = Vec::new();
        let ring = |r: &[Vec2]| poly(&r.iter().map(|p| u(*p)).collect::<Vec<_>>(), true);
        let mut add = |layer, kind| pieces.push(HvacPiece { layer, kind });
        let flat: Vec<Vec2> = b.outline.iter().map(|p| p.xy()).collect();
        add(WALK_LAYER, ring(&flat));
        if self.by_outline() {
            for h in &self.holes {
                let h: Vec<Vec2> = h.iter().map(|p| self.mm(*p)).collect();
                add(WALK_LAYER, ring(&h));
                if h.len() == 4 {
                    add(WALK_LAYER, line(u(h[0]), u(h[2])));
                    add(WALK_LAYER, line(u(h[1]), u(h[3])));
                }
            }
        }
        for (p, q) in &b.joints {
            add(WALK_FLOOR_LAYER, line(u(*p), u(*q)));
        }
        for (l, r) in &b.ladders {
            let across = (*r - *l).perp().normalized() * 60.0;
            add(WALK_LAYER, ring(&[*l - across, *r - across, *r + across, *l + across]));
            add(WALK_LAYER, line(u(*l), u(*r)));
        }
        let arrow = |add: &mut dyn FnMut(&'static str, EntityKind), way: &[Vec2]| {
            let mut way = way.to_vec();
            way.dedup_by(|a, b| a.dist(*b) < 1.0);
            let [.., from, to] = way[..] else { return };
            add(WALK_LAYER, poly(&way.iter().map(|p| u(*p)).collect::<Vec<_>>(), false));
            let back = (from - to).normalized() * 150.0_f64.min(from.dist(to) / 2.0);
            for s in [-0.5, 0.5] {
                add(WALK_LAYER, line(u(to), u(to + back + back.perp() * s)));
            }
        };
        for r in &b.ramps {
            add(WALK_LAYER, ring(r));
            arrow(&mut add, &[(r[2] + r[3]) * 0.5, (r[0] + r[1]) * 0.5]);
        }
        for s in &b.stairs {
            let at = |p: &Vec2| p.rotate(s.angle) + s.at.xy();
            for o in &s.built.outlines {
                add(WALK_LAYER, ring(&o.iter().map(at).collect::<Vec<_>>()));
            }
            for (p, q) in &s.built.noses {
                add(WALK_LAYER, line(u(at(p)), u(at(q))));
            }
            arrow(&mut add, &s.built.walk.iter().map(at).collect::<Vec<_>>());
            for r in &s.built.rails {
                for p in r.plan(self.rail_mm, HvacUnits { mm_per_unit: 1.0 }, WALK_RAIL_LAYER) {
                    if let Some(kind) = placed_kind(p.kind, s.angle, s.at.xy(), self.units) {
                        add(WALK_RAIL_LAYER, kind);
                    }
                }
            }
        }
        for r in &b.rails {
            pieces.extend(r.plan(self.rail_mm, self.units, WALK_RAIL_LAYER));
        }
        if self.show_label {
            let h = self.units.to_units(self.label_height_mm);
            let middle = if self.by_outline() {
                polygon_centroid(&flat).unwrap_or(flat[0])
            } else {
                // The middle of its longest length.
                let p: Vec<Vec2> = self.path.iter().map(|p| self.mm(*p)).collect();
                p.windows(2).max_by(|a, b| a[0].dist(a[1]).total_cmp(&b[0].dist(b[1]))).map_or(Vec2::ZERO, |w| (w[0] + w[1]) * 0.5)
            };
            let c = u(middle);
            pieces.push(HvacPiece { layer: WALK_LAYER, kind: label(Vec2::new(c.0, c.1), h, self.label_text()) });
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(WALK_APP, WALK_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<WalkParams> {
        let p: WalkParams = xdata::from_xdata(WALK_APP, WALK_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// A piece of a railing drawn in millimetres in the place of its stair, turned and moved to where the stair is, in the drawing's units.
fn placed_kind(kind: EntityKind, angle: f64, to: Vec2, units: HvacUnits) -> Option<EntityKind> {
    let k = units.to_units(1.0);
    let at = |p: Vec2| (p.rotate(angle) + to) * k;
    Some(match kind {
        EntityKind::LwPolyline(mut l) => {
            l.vertices.iter_mut().for_each(|v| v.p = at(v.p));
            l.const_width *= k;
            EntityKind::LwPolyline(l)
        }
        EntityKind::Line(l) => {
            let (a, b) = (at(l.a.xy()), at(l.b.xy()));
            line((a.x, a.y), (b.x, b.y))
        }
        EntityKind::Circle(c) => {
            let p = at(c.center.xy());
            super::part::circle((p.x, p.y), c.radius * k)
        }
        _ => return None,
    })
}

/// The part of the convex `ring` where `along` is from `low` to `high`, in the same order.
fn between(ring: &[Vec3], along: impl Fn(&Vec3) -> f64, low: f64, high: f64) -> Vec<Vec3> {
    let keep = |ring: &[Vec3], over: &dyn Fn(&Vec3) -> f64| -> Vec<Vec3> {
        let mut out = Vec::new();
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (u, v) = (over(a), over(b));
            if u >= 0.0 {
                out.push(*a);
            }
            if (u > 0.0 && v < 0.0) || (u < 0.0 && v > 0.0) {
                out.push(*a + (*b - *a) * (u / (u - v)));
            }
        }
        out.dedup_by(|a, b| (*a - *b).len() < 0.01);
        out
    };
    let part = keep(ring, &|p| along(p) - low);
    keep(&part, &|p| high - along(p))
}

/// Whether two sides of `ring` that do not follow one another cross.
fn crosses_itself(ring: &[Vec2]) -> bool {
    let n = ring.len();
    let side = |a: Vec2, b: Vec2, p: Vec2| (b - a).cross(p - a);
    (0..n).any(|i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (i + 2..n).filter(|j| (j + 1) % n != i).any(|j| {
            let (c, d) = (ring[j], ring[(j + 1) % n]);
            side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
        })
    })
}

/// How far `p` is from the segment `a` `b`.
fn away(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let d = b - a;
    let t = if d.dot(d) > 1e-12 { ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(a + d * t)
}

/// The parts inside `ring`, and outside its `holes`, of parallel lines `step` apart at most, that run at `angle` radians.
fn rows(ring: &[Vec2], holes: &[Vec<Vec2>], angle: f64, step: f64) -> Vec<(Vec2, Vec2)> {
    let turned = |r: &[Vec2]| -> Vec<Vec2> { r.iter().map(|p| p.rotate(-angle)).collect() };
    let outer = turned(ring);
    let holes: Vec<Vec<Vec2>> = holes.iter().map(|h| turned(h)).collect();
    let (low, high) = outer.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let n = ((high - low) / step - 1e-6).ceil().clamp(1.0, MAX_ROWS as f64) as usize;
    let mut out = Vec::new();
    for k in 1..n {
        let y = low + (high - low) * k as f64 / n as f64;
        let mut xs: Vec<f64> = Vec::new();
        for r in std::iter::once(&outer).chain(&holes) {
            for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                if (a.y > y) != (b.y > y) {
                    xs.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for w in xs.as_chunks::<2>().0.iter().filter(|w| w[1] - w[0] > 1.0) {
            out.push((Vec2::new(w[0], y).rotate(angle), Vec2::new(w[1], y).rotate(angle)));
        }
    }
    out
}

/// The walkway an object is, when it is a block reference carrying usable data.
pub fn walk_of(e: &crate::Entity) -> Option<WalkParams> {
    match &e.kind {
        EntityKind::Insert(_) => WalkParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of a walkway's layers.
pub(super) fn walk_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        WALK_LAYER => Some(Color::True(Rgb(0x7f, 0x97, 0xa3))),
        WALK_FLOOR_LAYER => Some(Color::True(Rgb(0x55, 0x66, 0x70))),
        WALK_RAIL_LAYER => Some(Color::True(Rgb(0xe0, 0xb0, 0x20))),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a walkway whose path is given in drawing coordinates.
    pub fn add_walkway(&mut self, space: &crate::Space, mut common: crate::Common, mut p: WalkParams) -> Result<crate::Handle> {
        let at = p.path.first().copied().ok_or_else(|| invalid("A walkway needs a path."))?;
        p.path.iter_mut().chain(p.holes.iter_mut().flatten()).for_each(|v| *v -= at);
        let pieces = p.generate()?;
        common.xdata = xdata::replace(WALK_APP, &common.xdata, p.to_xdata()?);
        common.layer = WALK_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        for l in [WALK_LAYER, WALK_FLOOR_LAYER, WALK_RAIL_LAYER] {
            self.ensure_layer(l);
        }
        self.add(space, common, EntityKind::Insert(crate::Insert { block, insert: v3(at), ..Default::default() }))
    }

    /// Gives walkway `h` the parameters `p` (in the block's coordinates), redrawing it in place.
    pub fn regenerate_walkway(&mut self, h: crate::Handle, p: &WalkParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(WALK_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        for l in [WALK_LAYER, WALK_FLOOR_LAYER, WALK_RAIL_LAYER] {
            self.ensure_layer(l);
        }
        Ok(())
    }

    /// `p` of the drawing in the coordinates of the block that `h` places.
    pub fn block_point(&self, h: crate::Handle, p: Vec2) -> Option<Vec2> {
        match &self.entity(h)?.kind {
            EntityKind::Insert(i) => super::slab::world_to_block(i, p),
            _ => None,
        }
    }

    /// `p` of the block that `h` places, in the drawing's coordinates.
    pub fn world_point(&self, h: crate::Handle, p: Vec2) -> Option<Vec2> {
        match &self.entity(h)?.kind {
            EntityKind::Insert(i) => Some(block_to_world(i, p)),
            _ => None,
        }
    }

    /// The edge of walkway `h` nearest `at` (drawing coordinates): its name, how far along it, 0 to 1, and how far from it, mm.
    pub fn walkway_edge(&self, h: crate::Handle, at: Vec2) -> Option<(String, f64, f64)> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(p)) = (&e.kind, walk_of(e)) else { return None };
        let (ring, names) = p.edges();
        let k = p.units.mm_per_unit;
        let world: Vec<Vec2> = ring.iter().map(|q| block_to_world(i, q.xy() / k)).collect();
        let inside = point_in_polygon(&world, at);
        names
            .into_iter()
            .enumerate()
            .map(|(e, name)| {
                let (a, b) = (world[e], world[(e + 1) % world.len()]);
                let d = b - a;
                let t = if d.dot(d) > 1e-12 { ((at - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
                (name, t, at.dist(a + d * t) * k * if inside { 0.5 } else { 1.0 })
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }
}
