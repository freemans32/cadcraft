//! What finishes the edges of a roof: the gutters and their downpipes along the low edges, the fascia boards, and the soffit under the overhang. They follow
//! the roof by themselves: the sides are read from its slopes, the sizes from the area of roof each downpipe takes. The plan, the section, the 3D view
//! and the takeoff all read [`RoofWorks`].
//!
//! The areas a gutter and a downpipe take are those of the CAPEB leaflet "Évacuation des eaux pluviales" (half-round gutter laid at 5 mm/m, 3 l/min per m²).

use cadcraft_geom::{Vec2, Vec3, point_in_polygon, shoelace};
use serde::{Deserialize, Serialize};

use super::metalwork::choices;
use super::part::{circle, poly};
use super::{HvacPiece, RoofParams, WorkQuantity, invalid};
use crate::Result;

pub const GUTTER_LAYER: &str = "A-ROOF-GUTR";
/// Two edges this close in height are level, mm.
const LEVEL_MM: f64 = 10.0;
/// The girth of a gutter (the width of sheet it is bent from, mm) and the area of roof it takes for each downpipe, m² in plan.
const GIRTHS: [(f64, f64); 3] = [(250.0, 35.0), (330.0, 95.0), (400.0, 180.0)];
/// The inner diameter of a downpipe, mm, and the area of roof it takes, m² in plan.
const PIPES: [(f64, f64); 11] = [
    (60.0, 40.0),
    (70.0, 55.0),
    (80.0, 71.0),
    (90.0, 91.0),
    (100.0, 113.0),
    (110.0, 136.0),
    (120.0, 161.0),
    (130.0, 190.0),
    (140.0, 220.0),
    (150.0, 253.0),
    (160.0, 287.0),
];
/// The least downpipe the tool chooses by itself, mm.
const USUAL_PIPE_MM: f64 = 80.0;
/// How far a downpipe is from the end of its gutter, and from the wall, mm.
const PIPE_INSET_MM: f64 = 350.0;
const PIPE_GAP_MM: f64 = 30.0;
/// The most between two brackets of a gutter and between two collars of a downpipe, mm.
const BRACKET_MM: f64 = 500.0;
const COLLAR_MM: f64 = 2_000.0;
/// The height of the cast iron foot of a downpipe, mm.
const SHOE_MM: f64 = 1_000.0;
/// The thickness of a fascia board, mm.
const BOARD_MM: f64 = 22.0;
/// Where the soffit is under the slope when there is no fascia board, mm, and how far above the bottom of the board otherwise.
const SOFFIT_DROP_MM: f64 = 150.0;
const SOFFIT_LAP_MM: f64 = 10.0;
/// The shortest stretch of edge that is fitted out, mm.
const SHORTEST_MM: f64 = 200.0;
const MAX_PIPES_BY_HAND: usize = 20;

choices! {
    /// The shape of a gutter.
    GutterShape {
        HalfRound = "halfRound", "Half-round";
        Square = "square", "Square";
        Moulded = "moulded", "Moulded";
        OnSlope = "onSlope", "Laid on the slope";
    }
}

choices! {
    /// What a gutter and its downpipes are made of.
    GutterMaterial {
        Zinc = "zinc", "Natural zinc";
        Weathered = "weathered", "Pre-weathered zinc";
        Aluminium = "aluminium", "Lacquered aluminium";
        Steel = "steel", "Lacquered steel";
        Copper = "copper", "Copper";
        Pvc = "pvc", "PVC";
    }
}

impl GutterMaterial {
    pub fn usual_colour(self) -> &'static str {
        match self {
            GutterMaterial::Zinc => "#a9b2b6",
            GutterMaterial::Weathered => "#5f676b",
            GutterMaterial::Aluminium => "#3a4045",
            GutterMaterial::Steel => "#7a2f22",
            GutterMaterial::Copper => "#b06a3f",
            GutterMaterial::Pvc => "#e4e2da",
        }
    }
}

choices! {
    /// Where the downpipes of each stretch of gutter are, seen from outside.
    PipePlaces {
        Ends = "ends", "One at each end";
        Right = "right", "One on the right";
        Left = "left", "One on the left";
        Three = "three", "Both ends and the middle";
    }
}

choices! {
    /// What a fascia board is made of.
    BoardMaterial {
        Painted = "painted", "Painted wood";
        Stained = "stained", "Stained wood";
        Aluminium = "aluminium", "Lacquered aluminium";
        Pvc = "pvc", "PVC";
        Zinc = "zinc", "Natural zinc";
    }
}

impl BoardMaterial {
    pub fn usual_colour(self) -> &'static str {
        match self {
            BoardMaterial::Painted => "#efe9dc",
            BoardMaterial::Stained => "#8a5a34",
            BoardMaterial::Aluminium => "#3a4045",
            BoardMaterial::Pvc => "#f2f1ec",
            BoardMaterial::Zinc => "#8d979c",
        }
    }
}

choices! {
    /// What a soffit is made of.
    SoffitKind {
        Pvc = "pvc", "PVC boards";
        Wood = "wood", "Wood boards";
        Aluminium = "aluminium", "Aluminium strips";
        Panels = "panels", "Painted panels";
        Render = "render", "Render";
    }
}

impl SoffitKind {
    pub fn usual_colour(self) -> &'static str {
        match self {
            SoffitKind::Pvc => "#f6f6f3",
            SoffitKind::Wood => "#b07a48",
            SoffitKind::Aluminium => "#4a5157",
            SoffitKind::Panels => "#e9e4d8",
            SoffitKind::Render => "#e3d8c4",
        }
    }

    /// Whether it is laid board by board.
    pub fn boards(self) -> bool {
        matches!(self, SoffitKind::Pvc | SoffitKind::Wood | SoffitKind::Aluminium)
    }
}

choices! {
    /// How the air goes through a soffit.
    SoffitVent {
        None = "none", "None";
        Perforated = "perforated", "Perforated boards";
        Grille = "grille", "Continuous grille";
    }
}

/// `text` as a colour written `#rrggbb` in lower case.
pub fn hex_colour(text: &str) -> Option<String> {
    let t = text.trim().trim_start_matches('#');
    (t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", t.to_ascii_lowercase()))
}

/// The gutters of a roof and their downpipes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gutters {
    pub shape: GutterShape,
    pub material: GutterMaterial,
    pub colour: String,
    /// The girth asked for, mm; `None`: the least that takes the water.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub girth_mm: Option<f64>,
    pub places: PipePlaces,
    /// The diameter asked for, mm (the side of a square one); `None`: the least that takes the water, 80 or more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipe_mm: Option<f64>,
    #[serde(default)]
    pub square_pipes: bool,
    /// Whether the foot of each downpipe is of cast iron.
    #[serde(default)]
    pub shoe: bool,
    /// The height of the foot of the downpipes above the floor of the storey, mm: under zero for a roof upstairs.
    #[serde(default)]
    pub foot_mm: f64,
}

impl Default for Gutters {
    fn default() -> Self {
        let material = GutterMaterial::default();
        Gutters {
            shape: GutterShape::default(),
            material,
            colour: material.usual_colour().into(),
            girth_mm: None,
            places: PipePlaces::default(),
            pipe_mm: None,
            square_pipes: false,
            shoe: true,
            foot_mm: 0.0,
        }
    }
}

/// The boards that close the edges of a roof.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FasciaBoards {
    pub material: BoardMaterial,
    pub colour: String,
    pub height_mm: f64,
}

impl Default for FasciaBoards {
    fn default() -> Self {
        let material = BoardMaterial::default();
        FasciaBoards { material, colour: material.usual_colour().into(), height_mm: 180.0 }
    }
}

/// What closes the underside of an overhang, or of a porch or a balcony.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoffitFinish {
    pub kind: SoffitKind,
    pub colour: String,
    /// The width of a board, mm.
    pub board_mm: f64,
    /// Whether the boards go across, from the edge to the wall.
    #[serde(default)]
    pub across: bool,
    #[serde(default)]
    pub vent: SoffitVent,
}

impl Default for SoffitFinish {
    fn default() -> Self {
        let kind = SoffitKind::default();
        SoffitFinish { kind, colour: kind.usual_colour().into(), board_mm: 200.0, across: false, vent: SoffitVent::Perforated }
    }
}

impl SoffitFinish {
    pub fn validate(&self) -> Result<()> {
        if hex_colour(&self.colour).is_none() {
            return Err(invalid("A colour is written #rrggbb."));
        }
        if !(50.0..=600.0).contains(&self.board_mm) {
            return Err(invalid("A soffit board is 50 to 600 mm wide."));
        }
        Ok(())
    }

    /// What `area_m2` of it takes: the area, the boards and, for `vent_m` of edge, the grille.
    pub fn quantities(&self, object: &str, area_m2: f64, vent_m: f64) -> Vec<WorkQuantity> {
        let mut out = vec![quantity(object, "Soffit", self.kind.label().into(), None, None, Some(area_m2))];
        if self.kind.boards() {
            let detail = format!("{}, {:.0} mm", self.kind.label(), self.board_mm);
            out.push(quantity(object, "Soffit boards", detail, None, Some(area_m2 * 1000.0 / self.board_mm), None));
        }
        if self.vent == SoffitVent::Grille && vent_m > 0.0 {
            out.push(quantity(object, "Vent grille", String::new(), None, Some(vent_m), None));
        }
        out
    }
}

/// The soffit under the overhang of a roof.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoofSoffit {
    #[serde(flatten)]
    pub finish: SoffitFinish,
    /// Whether it follows the slope along the low edges, instead of being level.
    #[serde(default)]
    pub sloping: bool,
    /// Whether it goes on under the verges.
    pub verges: bool,
}

impl Default for RoofSoffit {
    fn default() -> Self {
        RoofSoffit { finish: SoffitFinish::default(), sloping: false, verges: true }
    }
}

/// What one side of a roof has that the others do not: `None` is what its place on the roof gives it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoofSide {
    /// The side of the outline: from this point to the next one.
    pub edge: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutter: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soffit: Option<bool>,
    /// The downpipes put by hand: how far each is from the left end of the side seen from outside, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipes_mm: Option<Vec<f64>>,
}

/// A stretch of a side that is under another roof: nothing goes there. From 0 to 1 along the side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoveredSide {
    pub edge: usize,
    pub from: f64,
    pub to: f64,
}

/// What finishes the edges of a roof.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoofTrim {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutters: Option<Gutters>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boards: Option<FasciaBoards>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soffit: Option<RoofSoffit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<RoofSide>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered: Vec<CoveredSide>,
}

impl RoofTrim {
    /// Gutters, fascia boards and soffit, all usual.
    pub fn usual() -> RoofTrim {
        RoofTrim {
            gutters: Some(Gutters::default()),
            boards: Some(FasciaBoards::default()),
            soffit: Some(RoofSoffit::default()),
            ..Default::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.gutters.is_none() && self.boards.is_none() && self.soffit.is_none()
    }

    pub fn side(&self, edge: usize) -> Option<&RoofSide> {
        self.sides.iter().find(|s| s.edge == edge)
    }

    /// The choices of side `edge`, made if there are none.
    pub fn side_mut(&mut self, edge: usize) -> &mut RoofSide {
        let at = self.sides.iter().position(|s| s.edge == edge).unwrap_or_else(|| {
            self.sides.push(RoofSide { edge, ..Default::default() });
            self.sides.len() - 1
        });
        &mut self.sides[at]
    }

    pub fn validate(&self) -> Result<()> {
        let max = super::MAX_DESIGN_VERTICES;
        let colours = [self.gutters.as_ref().map(|g| &g.colour), self.boards.as_ref().map(|b| &b.colour)];
        if colours.into_iter().flatten().any(|c| hex_colour(c).is_none()) {
            return Err(invalid("A colour is written #rrggbb."));
        }
        if let Some(g) = &self.gutters {
            if g.girth_mm.is_some_and(|v| !(150.0..=1000.0).contains(&v)) {
                return Err(invalid("The girth of a gutter is 150 to 1000 mm."));
            }
            if g.pipe_mm.is_some_and(|v| !(40.0..=300.0).contains(&v)) {
                return Err(invalid("A downpipe is 40 to 300 mm across."));
            }
            if !(g.foot_mm.is_finite() && g.foot_mm.abs() <= 1.0e5) {
                return Err(invalid("The foot of the downpipes is not at a usable height."));
            }
        }
        if self.boards.as_ref().is_some_and(|b| !(80.0..=600.0).contains(&b.height_mm)) {
            return Err(invalid("A fascia board is 80 to 600 mm high."));
        }
        if let Some(s) = &self.soffit {
            s.finish.validate()?;
        }
        let place = |v: &f64| v.is_finite() && (0.0..=1.0e6).contains(v);
        if self.sides.len() > max
            || self.sides.iter().filter_map(|s| s.pipes_mm.as_ref()).any(|p| p.len() > MAX_PIPES_BY_HAND || !p.iter().all(place))
        {
            return Err(invalid(format!("A side of a roof has at most {MAX_PIPES_BY_HAND} downpipes, each at a distance from its left end.")));
        }
        if self.covered.len() > max * 4 || self.covered.iter().any(|c| !(0.0 <= c.from && c.from <= c.to && c.to <= 1.0)) {
            return Err(invalid("A covered side of a roof is not usable."));
        }
        Ok(())
    }
}

/// What a side of a roof is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoofEdge {
    /// Where the water comes down.
    Low,
    /// The top of a single slope.
    High,
    /// Along the slope, over a gable.
    Verge,
    /// Neither: the valley of a wing, or a wall at an angle.
    Other,
}

/// A stretch of gutter. `a` to `b` is its upper line against the board, on its left end seen from outside for `a`.
#[derive(Clone, Debug, PartialEq)]
pub struct GutterRun {
    pub edge: usize,
    pub a: Vec3,
    pub b: Vec3,
    /// The way out of the building.
    pub out: Vec2,
    pub girth_mm: f64,
    /// Whether each end turns the corner into the next gutter: no end cap, a mitre.
    pub joined: (bool, bool),
    /// The roof it takes the water of, m² in plan, for each downpipe.
    pub m2_per_pipe: f64,
    /// Whether the gutter and its downpipes are large enough for it.
    pub enough: bool,
}

/// A downpipe: the line of its axis from the gutter to its foot.
#[derive(Clone, Debug, PartialEq)]
pub struct DownPipe {
    pub edge: usize,
    pub points: Vec<Vec3>,
    pub size_mm: f64,
    /// The height of its cast iron foot, mm: 0 for none.
    pub shoe_mm: f64,
}

impl DownPipe {
    pub fn length_mm(&self) -> f64 {
        self.points.windows(2).map(|w| (w[1] - w[0]).len()).sum()
    }
}

/// A board: its inner face is the outline, its thickness goes out.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeBoard {
    pub edge: usize,
    pub kind: RoofEdge,
    pub outline: [Vec3; 4],
    pub out: Vec2,
    pub thick_mm: f64,
}

/// A piece of soffit: its underside, and the way its boards go.
#[derive(Clone, Debug, PartialEq)]
pub struct SoffitPiece {
    pub edge: usize,
    pub outline: [Vec3; 4],
    pub boards: Vec3,
}

impl SoffitPiece {
    pub fn area_m2(&self) -> f64 {
        let [a, b, c, d] = self.outline;
        ((b - a).cross(c - a).len() + (c - a).cross(d - a).len()) / 2.0 / 1.0e6
    }
}

/// The pieces along the edges of a roof, in millimetres: x and y from the origin of its block, z above the floor of the storey.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoofWorks {
    pub gutters: Vec<GutterRun>,
    pub pipes: Vec<DownPipe>,
    pub boards: Vec<EdgeBoard>,
    pub soffits: Vec<SoffitPiece>,
}

/// The section of a gutter, mm: from the board outwards, and up; for one laid on the slope, a stop standing on the covering.
pub fn gutter_profile(shape: GutterShape, girth_mm: f64) -> Vec<(f64, f64)> {
    let g = girth_mm;
    match shape {
        GutterShape::HalfRound => {
            let r = 0.24 * g;
            let arc = (0..=12).map(|i| std::f64::consts::PI * (1.0 + f64::from(i) / 12.0));
            arc.map(|a| (r + r * a.cos(), r * a.sin())).chain([(2.0 * r + 8.0, 8.0), (2.0 * r + 12.0, -6.0)]).collect()
        }
        GutterShape::Square => vec![(0.0, 20.0), (0.0, -0.32 * g), (0.36 * g, -0.32 * g), (0.36 * g, 0.0), (0.36 * g - 12.0, 0.0)],
        GutterShape::Moulded => vec![
            (0.0, 20.0),
            (0.0, -0.3 * g),
            (0.2 * g, -0.3 * g),
            (0.24 * g, -0.24 * g),
            (0.33 * g, -0.18 * g),
            (0.37 * g, -0.1 * g),
            (0.4 * g, -0.08 * g),
            (0.4 * g, 0.0),
            (0.38 * g, 0.0),
        ],
        GutterShape::OnSlope => vec![(0.0, 0.0), (0.0, 0.32 * g), (-12.0, 0.32 * g)],
    }
}

/// How far a gutter stands out of the board, mm; one laid on the slope is behind the edge instead.
fn gutter_width(shape: GutterShape, girth_mm: f64) -> f64 {
    match shape {
        GutterShape::HalfRound => 0.48 * girth_mm,
        GutterShape::Square => 0.36 * girth_mm,
        GutterShape::Moulded => 0.4 * girth_mm,
        GutterShape::OnSlope => -0.42 * girth_mm,
    }
}

/// The least size of `table` that takes `m2`, and whether there is one.
fn least(table: &[(f64, f64)], m2: f64, from: f64) -> f64 {
    let last = table.last().map_or(from, |t| t.0);
    table.iter().find(|t| t.0 >= from && t.1 >= m2).map_or(last, |t| t.0)
}

/// What a size takes, m²: that of the last line of `table` that is no larger.
fn takes(table: &[(f64, f64)], size: f64) -> f64 {
    table.iter().filter(|t| t.0 <= size + 1e-9).map(|t| t.1).fold(0.0, f64::max)
}

fn quantity(object: &str, item: &str, detail: String, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>) -> WorkQuantity {
    WorkQuantity { object: object.into(), item: item.into(), detail, count, length_m, area_m2, mass_kg: None }
}

/// The part of `outline` where `below(p) <= 0`, an affine function.
pub(crate) fn cut_by(outline: &[Vec2], below: impl Fn(Vec2) -> f64) -> Vec<Vec2> {
    let mut out = Vec::new();
    for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let (x, y) = (below(*a), below(*b));
        if x <= 0.0 {
            out.push(*a);
        }
        if (x < 0.0 && y > 0.0) || (x > 0.0 && y < 0.0) {
            out.push(*a + (*b - *a) * (x / (x - y)));
        }
    }
    out
}

/// A side of the roof, in millimetres, from its left end seen from outside.
struct Side {
    edge: usize,
    a: Vec2,
    b: Vec2,
    /// The same corners on the wall, and where the next sides are.
    wall: (Vec2, Vec2),
    out: Vec2,
    kind: RoofEdge,
    /// The slope over it: its place in the height terms.
    plane: usize,
}

impl Side {
    fn len(&self) -> f64 {
        self.a.dist(self.b)
    }
}

impl RoofParams {
    /// The height of the surface of the roof at `p` (mm from the origin of the block), mm, and the slope it is on.
    fn surface(&self, terms: &[(Vec2, f64)], p: Vec2) -> (f64, usize) {
        let q = p / self.units.mm_per_unit;
        terms.iter().enumerate().map(|(k, (g, c))| (g.dot(q) + c, k)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((self.elevation_mm, 0))
    }

    /// Where the line from `a` to `b` (mm) goes from one slope to another, 0 to 1 along it and beyond.
    fn slope_steps(&self, terms: &[(Vec2, f64)], a: Vec2, b: Vec2) -> Vec<f64> {
        let (a, b) = (a / self.units.mm_per_unit, b / self.units.mm_per_unit);
        let mut steps = Vec::new();
        for (i, (g, c)) in terms.iter().enumerate() {
            for (h, d) in terms.iter().skip(i + 1) {
                let over = |p: Vec2| (*g - *h).dot(p) + c - d;
                let (x, y) = (over(a), over(b));
                if (x - y).abs() > 1e-9 {
                    steps.push(x / (x - y));
                }
            }
        }
        steps
    }

    /// The boards of `side`, when it has one.
    fn boards_of<'a>(&self, trim: &'a RoofTrim, side: &Side) -> Option<&'a FasciaBoards> {
        let wanted = trim.side(side.edge).and_then(|o| o.board).unwrap_or(side.kind != RoofEdge::Other);
        trim.boards.as_ref().filter(|_| wanted)
    }

    fn roof_sides(&self) -> Vec<Side> {
        let (mm, n) = (self.units.mm_per_unit, self.outline.len());
        let (eaves, terms) = (self.eaves_outline(), self.height_terms());
        let ccw = shoelace(&self.outline) >= 0.0;
        (0..n)
            .filter_map(|edge| {
                let next = (edge + 1) % n;
                // From left to right seen from outside.
                let (i, j) = if ccw { (edge, next) } else { (next, edge) };
                let (a, b) = (*eaves.get(i)? * mm, *eaves.get(j)? * mm);
                let way = b - a;
                if way.len() < 1.0 {
                    return None;
                }
                let out = Vec2::new(way.y, -way.x).normalized();
                let plane = self.surface(&terms, (a + b) * 0.5).1;
                let up = terms.get(plane)?.0.normalized();
                let (along, across) = (up.dot(way.normalized()), up.dot(out));
                let kind = if along.abs() < 0.2 {
                    if across < 0.0 { RoofEdge::Low } else { RoofEdge::High }
                } else if across.abs() < 0.2 {
                    RoofEdge::Verge
                } else {
                    RoofEdge::Other
                };
                Some(Side { edge, a, b, wall: (*self.outline.get(i)? * mm, *self.outline.get(j)? * mm), out, kind, plane })
            })
            .collect()
    }

    /// The sides of the roof: what each is, and its length at the edge, mm.
    pub fn sides(&self) -> Vec<(usize, RoofEdge, f64)> {
        self.roof_sides().iter().map(|s| (s.edge, s.kind, s.len())).collect()
    }

    /// The stretches of `side` no other roof covers, from 0 to 1 from its left end.
    fn free(&self, trim: &RoofTrim, side: &Side) -> Vec<(f64, f64)> {
        let mut cuts: Vec<(f64, f64)> = trim.covered.iter().filter(|c| c.edge == side.edge).map(|c| (c.from, c.to)).collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut from, mut out) = (0.0, Vec::new());
        for (a, b) in cuts.into_iter().chain([(1.0, 1.0)]) {
            if (a - from) * side.len() >= SHORTEST_MM {
                out.push((from, a));
            }
            from = from.max(b);
        }
        out
    }

    /// The parts of the sides of this roof that `other` covers, where `here` gives a point of this block in that of the other roof (both in millimetres).
    pub fn covered_by(&self, other: &RoofParams, here: impl Fn(Vec2) -> Option<Vec2>) -> Vec<CoveredSide> {
        let (terms, theirs) = (self.height_terms(), other.height_terms());
        let ring: Vec<Vec2> = other.eaves_outline().iter().map(|p| *p * other.units.mm_per_unit).collect();
        let mut out: Vec<CoveredSide> = Vec::new();
        for s in self.roof_sides() {
            let (Some(a), Some(b)) = (here(s.a), here(s.b)) else { continue };
            // Where the side goes in or out of the other roof, and where it goes under or over it.
            let mut steps = vec![0.0, 1.0];
            for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (way, edge) = (b - a, *q - *p);
                let d = way.cross(edge);
                if d.abs() > 1e-9 {
                    steps.push((*p - a).cross(edge) / d);
                }
            }
            let height = |t: f64| self.surface(&terms, s.a.lerp(s.b, t)).0;
            // Its height goes straight only as far as it stays on one of its slopes.
            let mut flats: Vec<f64> = self.slope_steps(&terms, s.a, s.b).into_iter().chain([0.0, 1.0]).filter(|t| (0.0..=1.0).contains(t)).collect();
            flats.sort_by(f64::total_cmp);
            for w in flats.windows(2).filter(|w| w[1] - w[0] > 1e-9) {
                for (g, c) in &theirs {
                    let over = |t: f64| g.dot(a.lerp(b, t) / other.units.mm_per_unit) + c - height(t);
                    let (x, y) = (over(w[0]), over(w[1]));
                    if (x - y).abs() > 1e-9 {
                        steps.push(w[0] + (w[1] - w[0]) * x / (x - y));
                    }
                }
            }
            steps.extend(flats);
            steps.retain(|t| (0.0..=1.0).contains(t));
            steps.sort_by(f64::total_cmp);
            for w in steps.windows(2) {
                let (from, to, mid) = (w[0], w[1], (w[0] + w[1]) / 2.0);
                let p = a.lerp(b, mid);
                if to - from > 1e-9 && point_in_polygon(&ring, p) && other.surface(&theirs, p).0 > height(mid) + 1.0 {
                    match out.last_mut().filter(|c| c.edge == s.edge && c.to >= from - 1e-9) {
                        Some(c) => c.to = to,
                        None => out.push(CoveredSide { edge: s.edge, from, to }),
                    }
                }
            }
        }
        out
    }

    /// The low edges that are not level with those they meet at a corner, for their own pitch or overhang, each with the overhang that would level it, mm.
    pub fn uneven_edges(&self) -> Vec<(usize, f64)> {
        let sides = self.roof_sides();
        let low = |edge: usize| sides.iter().any(|s| s.edge == edge && s.kind == RoofEdge::Low);
        let (n, usual) = (self.outline.len(), self.overhang_mm * self.pitch_deg.to_radians().tan());
        sides
            .iter()
            .filter(|s| low(s.edge) && (low((s.edge + 1) % n) || low((s.edge + n - 1) % n)))
            .filter_map(|s| {
                let slope = self.pitch_of(s.edge)?.to_radians().tan();
                ((self.overhang_of(s.edge) * slope - usual).abs() > LEVEL_MM).then(|| (s.edge, usual / slope))
            })
            .collect()
    }

    /// The gutters, the downpipes, the boards and the soffit: none for a roof without trim.
    pub fn works(&self) -> RoofWorks {
        let mut w = RoofWorks::default();
        let Some(trim) = &self.trim else { return w };
        let (sides, terms) = (self.roof_sides(), self.height_terms());
        for s in &sides {
            let boards = self.boards_of(trim, s);
            let drop = boards.map_or(SOFFIT_DROP_MM, |b| b.height_mm - SOFFIT_LAP_MM);
            let own = trim.side(s.edge);
            for (from, to) in self.free(trim, s) {
                // The side in pieces that each lie on one slope.
                let mut steps = vec![from, to];
                steps.extend(self.slope_steps(&terms, s.a, s.b));
                steps.retain(|t| (from..=to).contains(t));
                steps.sort_by(f64::total_cmp);
                for p in steps.windows(2).filter(|p| (p[1] - p[0]) * s.len() > 1.0) {
                    let (a, b) = (s.a.lerp(s.b, p[0]), s.a.lerp(s.b, p[1]));
                    let (za, zb) = (self.surface(&terms, a).0, self.surface(&terms, b).0);
                    if let Some(board) = boards {
                        let h = board.height_mm;
                        let outline = [a.to3(za), b.to3(zb), b.to3(zb - h), a.to3(za - h)];
                        w.boards.push(EdgeBoard { edge: s.edge, kind: s.kind, outline, out: s.out, thick_mm: BOARD_MM });
                    }
                    let wanted =
                        |f: &&RoofSoffit| own.and_then(|o| o.soffit).unwrap_or(s.kind != RoofEdge::Other && (s.kind != RoofEdge::Verge || f.verges));
                    if let Some(f) = trim.soffit.as_ref().filter(wanted).filter(|_| self.overhang_of(s.edge) > 1.0) {
                        // At a corner it goes to the corner of the wall, elsewhere straight back.
                        let back = |t: f64, p: Vec2| match t {
                            t if t < 1e-9 => s.wall.0,
                            t if t > 1.0 - 1e-9 => s.wall.1,
                            _ => p - s.out * self.overhang_of(s.edge),
                        };
                        let (c, d) = (back(p[1], b), back(p[0], a));
                        let level = s.kind == RoofEdge::Low && !f.sloping;
                        let under = |q: Vec2, z: f64| q.to3(if level { z } else { self.surface(&terms, q).0 } - drop);
                        let outline = [under(a, za), under(b, zb), under(c, zb), under(d, za)];
                        let boards = if f.finish.across { outline[3] - outline[0] } else { outline[1] - outline[0] };
                        w.soffits.push(SoffitPiece { edge: s.edge, outline, boards: boards.normalized() });
                    }
                }
            }
        }
        if let Some(g) = &trim.gutters {
            self.lay_gutters(&mut w, trim, g, &sides);
        }
        w
    }

    fn lay_gutters(&self, w: &mut RoofWorks, trim: &RoofTrim, g: &Gutters, sides: &[Side]) {
        let terms = self.height_terms();
        // Each stretch: its side, where it is on it, and the downpipes on it, mm from the left end of the side.
        let mut runs: Vec<(&Side, f64, f64)> = Vec::new();
        for s in sides.iter().filter(|s| trim.side(s.edge).and_then(|o| o.gutter).unwrap_or(s.kind == RoofEdge::Low)) {
            runs.extend(self.free(trim, s).into_iter().map(|(from, to)| (s, from, to)));
        }
        // How high a side is at one of its ends: a low edge is level, at the height of its own slope.
        let high = |s: &Side, end: Vec2| match terms.get(s.plane).filter(|_| s.kind == RoofEdge::Low) {
            Some((up, c)) => up.dot(end / self.units.mm_per_unit) + c,
            None => self.surface(&terms, end).0,
        };
        // The stretch that goes on round the corner at the right end of `k`, at the same height.
        let after = |k: usize| {
            let (s, _, to) = *runs.get(k)?;
            runs.iter().position(|(o, from, _)| {
                o.edge != s.edge && to > 1.0 - 1e-9 && *from < 1e-9 && o.a.dist(s.b) < 1.0 && (high(o, o.a) - high(s, s.b)).abs() <= LEVEL_MM
            })
        };
        let nexts: Vec<Option<usize>> = (0..runs.len()).map(after).collect();
        // The stretches the water goes through together have one number.
        let mut chain: Vec<usize> = (0..runs.len()).collect();
        for (k, n) in nexts.iter().enumerate().filter_map(|(k, n)| Some((k, (*n)?))) {
            let (keep, gone) = (chain[k], chain[n]);
            chain.iter_mut().filter(|c| **c == gone).for_each(|c| *c = keep);
        }
        let pipes: Vec<Vec<f64>> = runs
            .iter()
            .enumerate()
            .map(|(k, (s, from, to))| {
                let (lo, hi) = (from * s.len(), to * s.len());
                if let Some(by_hand) = trim.side(s.edge).and_then(|o| o.pipes_mm.as_ref()) {
                    return by_hand.iter().copied().filter(|x| (lo..=hi).contains(x)).collect();
                }
                // Where the next side stands out by its own, the wall under this one starts further in.
                let inset = |wall: Vec2, end: Vec2, at_end: bool| {
                    let past = if at_end && !self.own_sides.is_empty() { (wall - end).cross(s.out).abs() } else { 0.0 };
                    PIPE_INSET_MM.max(past)
                };
                let (left, right) = (lo + inset(s.wall.0, s.a, *from < 1e-9), hi - inset(s.wall.1, s.b, *to > 1.0 - 1e-9));
                let middle = (lo + hi) / 2.0;
                if hi - lo < 4.0 * PIPE_INSET_MM || left >= right {
                    return vec![middle];
                }
                match g.places {
                    // A corner has one downpipe, not one for each side.
                    PipePlaces::Ends if nexts[k].is_some() => vec![left],
                    PipePlaces::Ends => vec![left, right],
                    PipePlaces::Left => vec![left],
                    PipePlaces::Right => vec![right],
                    PipePlaces::Three if nexts[k].is_some() => vec![left, middle],
                    PipePlaces::Three => vec![left, middle, right],
                }
            })
            .collect();
        // The water of a slope goes to the gutters under it, by their length.
        let slope_m2 = |plane: usize| {
            let own = terms[plane];
            let part = terms
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != plane)
                .fold(self.eaves_outline(), |left, (_, o)| cut_by(&left, |p| (own.0 - o.0).dot(p) + own.1 - o.1));
            self.units.area_m2(shoelace(&part).abs())
        };
        let run_len = |(s, from, to): &(&Side, f64, f64)| (to - from) * s.len();
        let water: Vec<f64> = runs
            .iter()
            .map(|r| {
                let same: f64 = runs.iter().filter(|o| o.0.plane == r.0.plane).map(run_len).sum();
                slope_m2(r.0.plane) * run_len(r) / same.max(1e-9)
            })
            .collect();
        for (k, (s, from, to)) in runs.iter().enumerate() {
            let mine = |j: &usize| chain[*j] == chain[k];
            let m2: f64 = (0..runs.len()).filter(mine).map(|j| water[j]).sum();
            let count: usize = (0..runs.len()).filter(mine).map(|j| pipes[j].len()).sum();
            let each = m2 / count.max(1) as f64;
            let girth = g.girth_mm.unwrap_or_else(|| least(&GIRTHS, each, 0.0));
            let size = g.pipe_mm.unwrap_or_else(|| least(&PIPES, each, USUAL_PIPE_MM));
            let boards = self.boards_of(trim, s);
            let board = if boards.is_some() { BOARD_MM } else { 0.0 };
            let place = |t: f64| {
                let p = s.a.lerp(s.b, t);
                let on = if g.shape == GutterShape::OnSlope { p + s.out * gutter_width(g.shape, girth) } else { p + s.out * board };
                let q = if g.shape == GutterShape::OnSlope { on } else { p };
                // A steeper slope next to it goes lower at the corner.
                on.to3(high(s, q))
            };
            w.gutters.push(GutterRun {
                edge: s.edge,
                a: place(*from),
                b: place(*to),
                out: s.out,
                girth_mm: girth,
                joined: (nexts.contains(&Some(k)), nexts[k].is_some()),
                m2_per_pipe: each,
                enough: count > 0 && takes(&GIRTHS, girth) >= each && takes(&PIPES, size) >= each,
            });
            for x in &pipes[k] {
                let top = place(x / s.len());
                let hang = if g.shape == GutterShape::OnSlope { 20.0 } else { 0.3 * girth };
                let from = top + (s.out * (gutter_width(g.shape, girth) / 2.0)).to3(-hang);
                // Down along the wall.
                let edge = s.a.lerp(s.b, x / s.len());
                let foot = edge - s.out * (self.overhang_of(s.edge) - size / 2.0 - PIPE_GAP_MM);
                let low = (from.z - 100.0).min(edge.to3(top.z).z - boards.map_or(0.0, |b| b.height_mm) - 50.0);
                let bend = (from.xy() - foot).len();
                let knee = low - 0.45 * bend;
                let mut points = vec![from, from.xy().to3(low), foot.to3(knee), foot.to3(g.foot_mm)];
                if knee <= g.foot_mm {
                    // Too low for an elbow: straight down.
                    points = vec![from, from.xy().to3(g.foot_mm.min(from.z - 1.0))];
                } else if bend < 20.0 {
                    points.drain(1..3);
                }
                let shoe_mm = if g.shoe { SHOE_MM.min((knee - g.foot_mm).max(0.0) / 2.0) } else { 0.0 };
                w.pipes.push(DownPipe { edge: s.edge, points, size_mm: size, shoe_mm });
            }
        }
    }

    /// The gutters and the downpipes in plan: the boards and the soffit are under the roof.
    pub(super) fn trim_pieces(&self) -> Vec<HvacPiece> {
        let Some(g) = self.trim.as_ref().and_then(|t| t.gutters.as_ref()) else { return Vec::new() };
        let (w, units) = (self.works(), self.units);
        let ring = |d: f64| self.outline_at(d);
        let mut pieces = Vec::new();
        let sides = self.roof_sides();
        for r in &w.gutters {
            let Some(s) = sides.iter().find(|s| s.edge == r.edge) else { continue };
            let wide = gutter_width(g.shape, r.girth_mm);
            let base = (r.a.xy() - s.a).dot(s.out);
            // The two long lines of the gutter; round a corner, up to the mitre.
            let line = |d: f64| {
                let corner = |end: Vec2, joined: bool, wall: Vec2| {
                    if !joined {
                        return (end + s.out * d) / units.mm_per_unit;
                    }
                    let k = self.outline.iter().position(|p| (*p * units.mm_per_unit).dist(wall) < 1.0);
                    k.and_then(|k| ring(base + d).get(k).copied()).unwrap_or_else(|| (end + s.out * d) / units.mm_per_unit)
                };
                (corner(r.a.xy(), r.joined.0, s.wall.0), corner(r.b.xy(), r.joined.1, s.wall.1))
            };
            let far = if g.shape == GutterShape::OnSlope { 0.02 * r.girth_mm } else { wide };
            let ((a, b), (d, c)) = (line(0.0), line(far));
            let pts: Vec<(f64, f64)> = [a, b, c, d].iter().map(|p| (p.x, p.y)).collect();
            pieces.push(HvacPiece { layer: GUTTER_LAYER, kind: poly(&pts, true) });
        }
        for p in &w.pipes {
            let (Some(first), Some(last)) = (p.points.first(), p.points.last()) else { continue };
            let (top, foot) = (first.xy() / units.mm_per_unit, last.xy() / units.mm_per_unit);
            let r = units.to_units(p.size_mm / 2.0);
            let kind = if g.square_pipes {
                let u = Vec2::from_angle(self.angle_deg.to_radians()) * r;
                let v = u.perp();
                let corners: Vec<(f64, f64)> = [foot - u - v, foot + u - v, foot + u + v, foot - u + v].iter().map(|q| (q.x, q.y)).collect();
                poly(&corners, true)
            } else {
                circle((foot.x, foot.y), r)
            };
            pieces.push(HvacPiece { layer: GUTTER_LAYER, kind });
            if top.dist(foot) > r {
                pieces.push(HvacPiece { layer: GUTTER_LAYER, kind: super::part::line((top.x, top.y), (foot.x, foot.y)) });
            }
        }
        pieces
    }

    /// What finishes the edges, piece by piece, for the takeoff.
    pub fn trim_quantities(&self) -> Vec<WorkQuantity> {
        const OBJECT: &str = "Roof";
        let Some(trim) = &self.trim else { return Vec::new() };
        let w = self.works();
        let mut out = Vec::new();
        let mut add = |q: WorkQuantity| super::metalwork::add_quantities(&mut out, vec![q]);
        let m = |mm: f64| Some(mm / 1000.0);
        if let Some(g) = &trim.gutters {
            for r in &w.gutters {
                let len = (r.b - r.a).len();
                let detail = format!("{}, {:.0} mm, {}", g.shape.label(), r.girth_mm, g.material.label());
                add(quantity(OBJECT, "Gutter", detail.clone(), None, m(len), None));
                add(quantity(OBJECT, "Gutter bracket", detail.clone(), Some((len / BRACKET_MM).ceil() as usize + 1), None, None));
                let caps = usize::from(!r.joined.0) + usize::from(!r.joined.1);
                if caps > 0 {
                    add(quantity(OBJECT, "Gutter end cap", detail.clone(), Some(caps), None, None));
                }
                if r.joined.1 {
                    add(quantity(OBJECT, "Gutter corner", detail, Some(1), None, None));
                }
            }
            for p in &w.pipes {
                let shape = if g.square_pipes { "Square" } else { "Round" };
                let detail = format!("{shape}, {:.0} mm, {}", p.size_mm, g.material.label());
                let len = p.length_mm() - p.shoe_mm;
                add(quantity(OBJECT, "Downpipe", detail.clone(), Some(1), m(len), None));
                if p.points.len() > 3 {
                    add(quantity(OBJECT, "Downpipe elbow", detail.clone(), Some(2), None, None));
                }
                add(quantity(OBJECT, "Downpipe collar", detail, Some((len / COLLAR_MM).ceil() as usize + 1), None, None));
                if p.shoe_mm > 0.0 {
                    add(quantity(OBJECT, "Cast iron foot", format!("{:.0} mm", p.size_mm), Some(1), m(p.shoe_mm), None));
                }
            }
        }
        if let Some(b) = &trim.boards {
            for e in &w.boards {
                let item = if e.kind == RoofEdge::Verge { "Verge board" } else { "Fascia board" };
                let len = (e.outline[1] - e.outline[0]).len();
                add(quantity(OBJECT, item, format!("{}, {:.0} mm", b.material.label(), b.height_mm), None, m(len), m(len * b.height_mm / 1000.0)));
            }
        }
        if let Some(f) = trim.soffit.as_ref().filter(|_| !w.soffits.is_empty()) {
            let area = w.soffits.iter().map(SoffitPiece::area_m2).sum();
            let vent: f64 = w.soffits.iter().map(|p| (p.outline[1] - p.outline[0]).len()).sum();
            f.finish.quantities(OBJECT, area, vent / 1000.0).into_iter().for_each(&mut add);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HvacUnits, RoofKind};

    fn roof(kind: RoofKind, w: f64, h: f64) -> RoofParams {
        let o = vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)];
        RoofParams { kind, overhang_mm: 400.0, trim: Some(RoofTrim::usual()), ..RoofParams::new("T1", o, HvacUnits::default()) }
    }

    #[test]
    fn gutters_go_along_the_low_edges_only_and_boards_all_round() {
        let gable = roof(RoofKind::Gable, 10000.0, 7000.0).works();
        assert_eq!(gable.gutters.iter().map(|g| g.edge).collect::<Vec<_>>(), [0, 2]);
        assert!(gable.gutters.iter().all(|g| g.joined == (false, false) && g.enough && g.a.z == g.b.z));
        // A verge has one board on each slope, the ridge between them.
        let verges: Vec<_> = gable.boards.iter().filter(|b| b.kind == RoofEdge::Verge).collect();
        assert_eq!((gable.boards.len(), verges.len()), (6, 4));
        assert!(verges.iter().all(|b| (b.outline[0].z - b.outline[1].z).abs() > 1000.0));
        // The downpipes come back against the walls and go down to the ground.
        for p in &gable.pipes {
            let foot = p.points.last().unwrap();
            assert!(foot.z == 0.0 && (foot.y < 0.0 || foot.y > 7000.0) && (foot.y > -200.0 && foot.y < 7200.0), "{p:?}");
        }
        let shed = roof(RoofKind::Shed, 10000.0, 7000.0).works();
        assert_eq!(shed.gutters.len(), 1);
        assert!(shed.boards.iter().any(|b| b.kind == RoofEdge::High));
        // Round a hip roof the gutter is one, with a downpipe at each corner.
        let hip = roof(RoofKind::Hip, 10000.0, 7000.0).works();
        assert!(hip.gutters.len() == 4 && hip.gutters.iter().all(|g| g.joined == (true, true)));
        assert_eq!(hip.pipes.len(), 4);
        // Without trim, as the roofs drawn before: nothing.
        assert_eq!(RoofParams { trim: None, ..roof(RoofKind::Hip, 10000.0, 7000.0) }.works(), RoofWorks::default());
    }

    #[test]
    fn the_way_the_outline_is_drawn_changes_nothing() {
        let r = roof(RoofKind::Gable, 10000.0, 7000.0);
        let mut back = r.clone();
        back.outline = vec![Vec2::ZERO, Vec2::new(0.0, 7000.0), Vec2::new(10000.0, 7000.0), Vec2::new(10000.0, 0.0)];
        let ends = |r: &RoofParams| {
            let mut all: Vec<_> = r.works().gutters.iter().map(|g| (g.a.x.round(), g.a.y.round(), g.b.x.round(), g.out.y.round())).collect();
            all.sort_by(|a, b| a.1.total_cmp(&b.1));
            all
        };
        assert_eq!(ends(&r), ends(&back));
    }

    #[test]
    fn a_larger_roof_takes_larger_gutters_and_a_size_too_small_says_so() {
        let size = |r: &RoofParams| {
            let w = r.works();
            (w.gutters[0].girth_mm, w.pipes[0].size_mm, w.gutters[0].enough)
        };
        let (small, big) = (size(&roof(RoofKind::Gable, 8000.0, 6000.0)), size(&roof(RoofKind::Gable, 24000.0, 14000.0)));
        assert!(small.0 < big.0 && small.1 < big.1 && small.2 && big.2, "{small:?} {big:?}");
        let mut r = roof(RoofKind::Gable, 24000.0, 14000.0);
        r.trim.as_mut().unwrap().gutters.as_mut().unwrap().girth_mm = Some(250.0);
        assert!(!size(&r).2);
        // The water of the whole roof goes to its gutters, once.
        let r = roof(RoofKind::Hip, 12000.0, 8000.0);
        let w = r.works();
        assert!((w.gutters[0].m2_per_pipe * w.pipes.len() as f64 - r.count().plan_m2).abs() < 0.01);
    }

    #[test]
    fn a_gutter_stays_level_beside_a_steeper_slope_and_the_overhang_that_levels_the_edges_is_given() {
        let mut r = roof(RoofKind::Hip, 8000.0, 6000.0);
        assert!(r.uneven_edges().is_empty());
        r.own_sides = vec![crate::ventilation::OwnSide { edge: 1, pitch_deg: Some(60.0), overhang_mm: None }];
        let w = r.works();
        assert!(w.gutters.len() == 4 && w.gutters.iter().all(|g| (g.a.z - g.b.z).abs() < 1e-6), "{:?}", w.gutters);
        let uneven = r.uneven_edges();
        assert!(uneven.len() == 1 && uneven[0].0 == 1 && uneven[0].1 < r.overhang_mm, "{uneven:?}");
        r.own_sides[0].overhang_mm = Some(uneven[0].1);
        let w = r.works();
        assert!(r.uneven_edges().is_empty() && w.gutters.iter().all(|g| (g.a.z - w.gutters[0].a.z).abs() < 1.0), "{:?}", w.gutters);
    }

    #[test]
    fn a_side_can_differ_and_nothing_hangs_under_another_roof() {
        let mut r = roof(RoofKind::Gable, 10000.0, 7000.0);
        let t = r.trim.as_mut().unwrap();
        t.side_mut(2).gutter = Some(false);
        t.side_mut(0).pipes_mm = Some(vec![3000.0]);
        let w = r.works();
        assert_eq!((w.gutters.len(), w.pipes.len()), (1, 1));
        assert!((w.pipes[0].points[0].x - (3000.0 - 400.0)).abs() < 1e-6, "from the left end of the edge");
        // A wing as high as this roof takes the middle of its low edge; a porch under it takes nothing.
        let r = roof(RoofKind::Gable, 10000.0, 7000.0);
        let mut wing = roof(RoofKind::Gable, 4000.0, 6000.0);
        wing.angle_deg = 90.0;
        let here = |p: Vec2| Some(p - Vec2::new(3000.0, -5000.0));
        let covered = r.covered_by(&wing, here);
        assert_eq!(covered.len(), 1, "{covered:?}");
        let mut cut = r.clone();
        cut.trim.as_mut().unwrap().covered = covered;
        assert_eq!(cut.works().gutters.iter().filter(|g| g.edge == 0).count(), 2);
        assert!(r.covered_by(&RoofParams { elevation_mm: 500.0, ..wing }, here).is_empty());
    }

    #[test]
    fn the_takeoff_counts_every_piece_and_hostile_values_are_refused() {
        let r = roof(RoofKind::Gable, 10000.0, 7000.0);
        let q = r.trim_quantities();
        let of = |item: &str| q.iter().find(|q| q.item == item).unwrap_or_else(|| panic!("{item}: {q:?}"));
        assert!((of("Gutter").length_m.unwrap() - 2.0 * 10.8).abs() < 1e-6);
        assert_eq!((of("Downpipe").count, of("Gutter end cap").count), (Some(4), Some(4)));
        // The soffit goes all round: the area of the roof's edge less that of the walls, a little more along the verges, that slope.
        let ring = r.count().plan_m2 - 70.0;
        assert!((ring..ring * 1.1).contains(&of("Soffit").area_m2.unwrap()));
        assert_eq!(RoofParams::from_xdata(&r.to_xdata().unwrap()).unwrap(), r);
        let spoil: [fn(&mut RoofTrim); 5] = [
            |t| t.gutters.as_mut().unwrap().girth_mm = Some(f64::NAN),
            |t| t.gutters.as_mut().unwrap().colour = "zinc".into(),
            |t| t.boards.as_mut().unwrap().height_mm = 1.0e9,
            |t| t.soffit.as_mut().unwrap().finish.board_mm = 0.0,
            |t| t.side_mut(0).pipes_mm = Some(vec![f64::INFINITY]),
        ];
        for f in spoil {
            let mut bad = r.clone();
            f(bad.trim.as_mut().unwrap());
            assert!(bad.generate().is_err());
        }
    }
}
