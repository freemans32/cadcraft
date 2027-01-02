//! A fence: posts at an even spacing along a path, what fills the bays between them (wire mesh, folded panels, slats, boards, trellis, solid panels), a base
//! and gates. [`FenceParams::build`] places every piece once; the plan, the takeoff, the building's file and the 3D view read it. Like the other plan
//! objects it is a block reference to an anonymous block, its data travelling as extended data of its own registered application.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::design::MAX_DESIGN_VERTICES;
use super::gate::{GateBuilt, GateInfill, GateParams, GatePart, GatePier, GateSpec, GateTop};
use super::metalwork::{add_quantities, choices};
use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, WorkQuantity, check_label_height, check_name, hex_colour, invalid, label, v3, xdata};
use crate::{EntityKind, RawTag, Result};

/// The registered application name and format of a fence's data.
pub const FENCE_APP: &str = "CADCRAFT_FENCE";
const FENCE_FORMAT: &str = "FENCE1";
/// The layers of the fence (posts, infill, gates) and of its base.
pub const FENCE_LAYER: &str = "C-FENC";
pub const FENCE_BASE_LAYER: &str = "C-FENC-BASE";
/// Most gates, bays and pieces of one fence.
pub const MAX_FENCE_GATES: usize = 100;
const MAX_BAYS: usize = 4000;
const MAX_PIECES: f64 = 200_000.0;
/// What is left under wood, slats and solid panels that stand on no base, and under a gate, mm.
const CLEAR_MM: f64 = 50.0;
/// A horizontal rail behind boards: its height and its depth, mm.
const RAIL_MM: f64 = 70.0;
const RAIL_DEEP_MM: f64 = 40.0;
/// The mesh of a rigid panel (between the upright wires, between the level ones) and the wire of it, mm.
const PANEL_MESH_MM: [f64; 2] = [50.0, 200.0];
const PANEL_WIRE_MM: f64 = 5.0;
/// How much lower each board is than the highest when their heights vary, as a part of the variation: always the same, so a fence is drawn twice alike.
const VARIED: [f64; 7] = [0.0, 0.6, 0.25, 0.9, 0.4, 1.0, 0.1];

choices! {
    /// What fills the bays.
    FenceInfill {
        Panel = "panel", "Rigid mesh panels";
        PanelSlats = "panelslats", "Rigid mesh panels with privacy slats";
        Mesh = "mesh", "Soft wire mesh";
        Slats = "slats", "Horizontal slats";
        Boards = "boards", "Vertical boards";
        Trellis = "trellis", "Trellis";
        Solid = "solid", "Solid panels";
    }
}

choices! {
    /// What the infill and the metal or wooden posts are made of.
    FenceMaterial {
        Steel = "steel", "Steel";
        Aluminium = "aluminium", "Aluminium";
        Wood = "wood", "Wood";
        Composite = "composite", "Composite";
        Pvc = "pvc", "PVC";
    }
}

choices! {
    /// What the posts are.
    FencePostKind {
        Metal = "metal", "Metal posts";
        Wood = "wood", "Wooden posts";
        Masonry = "masonry", "Masonry piers";
    }
}

choices! {
    /// What the fence stands on.
    FenceBase {
        None = "none", "No base";
        Plank = "plank", "Concrete plank";
        Wall = "wall", "Low wall";
    }
}

choices! {
    /// The face of a low wall and of masonry piers.
    FenceMasonry {
        Render = "render", "Rendered";
        Stone = "stone", "Stone";
    }
}

choices! {
    /// How the fence goes along ground that slopes.
    FenceSlope {
        Raked = "raked", "Follows the ground";
        Stepped = "stepped", "In steps";
    }
}

/// A gate in a fence: where its way through starts along the path, mm, and what it is. Its leaves open on the left of the path as it runs, unless flipped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FenceGate {
    pub at_mm: f64,
    #[serde(flatten)]
    pub spec: GateSpec,
    /// It looks as `spec` says; else it takes the height, the infill, the colours and the posts of the fence.
    #[serde(default)]
    pub own_look: bool,
    /// Filled by a solid panel where it takes the look of the fence.
    #[serde(default)]
    pub solid: bool,
}

/// What a piece is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FencePart {
    /// A horizontal slat, a vertical board, a lath of a trellis, a privacy slat of a mesh panel.
    Slat,
    Board,
    Lath,
    PrivacySlat,
    /// A rail that carries boards, a solid panel.
    Rail,
    Solid,
    /// A concrete plank, a low wall.
    Plank,
    Wall,
}

/// A post: its middle in plan, the way the fence runs there, its foot on the ground and its top without its cap, its side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FencePostPlaced {
    pub at: Vec2,
    pub dir: Vec2,
    pub foot_mm: f64,
    pub top_mm: f64,
    pub side_mm: f64,
}

/// A flat piece that stands up, its ends plumb: from `a` to `b` in plan, its underside and its top at each end, and how thick it is across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FencePlate {
    pub part: FencePart,
    pub a: Vec2,
    pub b: Vec2,
    pub low_mm: [f64; 2],
    pub high_mm: [f64; 2],
    pub thick_mm: f64,
}

/// A piece of wire mesh: its corners as those of a plate, the mesh (between the upright wires, between the level ones), the wire, and the heights over its
/// foot of its folds.
#[derive(Clone, Debug, PartialEq)]
pub struct FenceMesh {
    pub a: Vec2,
    pub b: Vec2,
    pub low_mm: [f64; 2],
    pub high_mm: [f64; 2],
    pub mesh_mm: [f64; 2],
    pub wire_mm: f64,
    pub folds_mm: Vec<f64>,
}

/// Every piece of a fence, millimetres, in the axes of its block; heights are over the level the fence is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FenceBuilt {
    pub posts: Vec<FencePostPlaced>,
    pub plates: Vec<FencePlate>,
    pub meshes: Vec<FenceMesh>,
    /// Each gate as it is drawn, in the order of the fence's own; its colours are those of [`FenceParams::gate_spec`].
    pub gates: Vec<GateBuilt>,
    /// The bays between posts, gates left out.
    pub bays: usize,
}

impl FencePlate {
    pub fn length_mm(&self) -> f64 {
        self.a.dist(self.b)
    }
    /// The length of what runs along it, on the slope when its head slopes.
    pub fn run_mm(&self) -> f64 {
        self.length_mm().hypot(self.high_mm[1] - self.high_mm[0])
    }
    pub fn height_mm(&self) -> f64 {
        (self.high_mm[0] + self.high_mm[1] - self.low_mm[0] - self.low_mm[1]) / 2.0
    }
    pub fn area_m2(&self) -> f64 {
        self.length_mm() * self.height_mm() / 1.0e6
    }
}

fn default_colour() -> String {
    "#383e42".into()
}

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

/// The models ready to draw: their word and their name.
pub const FENCE_MODELS: [(&str, &str); 9] = [
    ("panel", "Rigid mesh panels"),
    ("privacy", "Mesh panels with privacy slats"),
    ("mesh", "Soft wire mesh"),
    ("aluminium", "Aluminium slats"),
    ("openslats", "Open aluminium slats"),
    ("boards", "Vertical wooden boards"),
    ("varied", "Wooden boards of varied heights"),
    ("composite", "Composite slats"),
    ("wall", "Low wall, piers and slats"),
];

/// The fence along a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FenceParams {
    pub name: String,
    /// The path in the block's coordinates (drawing units), the first point at the origin; closed when the last one is there too.
    pub path: Vec<Vec2>,
    /// The height over the ground, base included, mm.
    pub height_mm: f64,
    pub infill: FenceInfill,
    pub material: FenceMaterial,
    /// The colour of the infill and of the posts, "#rrggbb".
    #[serde(default = "default_colour")]
    pub colour: String,
    #[serde(default = "default_colour")]
    pub post_colour: String,
    #[serde(default)]
    pub post: FencePostKind,
    /// The side of a post and the widest spacing of the posts from axis to axis, mm.
    pub post_mm: f64,
    pub spacing_mm: f64,
    #[serde(default = "yes")]
    pub cap: bool,
    #[serde(default)]
    pub base: FenceBase,
    pub base_height_mm: f64,
    pub base_thick_mm: f64,
    #[serde(default)]
    pub masonry: FenceMasonry,
    /// The width of a slat, a board or a lath, what is left between two (0: they touch), and how thick the infill is, mm.
    pub slat_mm: f64,
    pub gap_mm: f64,
    pub thick_mm: f64,
    /// How much lower the lowest board is than the highest, mm.
    #[serde(default)]
    pub vary_mm: f64,
    /// The mesh and the wire of a soft mesh, mm.
    pub mesh_mm: f64,
    pub wire_mm: f64,
    #[serde(default)]
    pub slope: FenceSlope,
    /// The height of the ground at each point of the path, mm; empty: level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ground_mm: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates: Vec<FenceGate>,
    #[serde(default)]
    pub elevation_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

/// A stretch of the path, mm: from `s0` to `s1` along it, on one side.
#[derive(Clone, Copy)]
struct Stretch {
    from: Vec2,
    dir: Vec2,
    s0: f64,
    s1: f64,
    gate: Option<usize>,
    /// Half of the post at each end.
    half: [f64; 2],
}

/// A place to fill: its ends in plan and the heights of its foot and of its head there.
#[derive(Clone, Copy)]
struct Bay {
    a: Vec2,
    b: Vec2,
    low: [f64; 2],
    high: [f64; 2],
}

impl Bay {
    fn plate(&self, part: FencePart, low: [f64; 2], high: [f64; 2], thick_mm: f64) -> FencePlate {
        FencePlate { part, a: self.a, b: self.b, low_mm: low, high_mm: high, thick_mm }
    }
    /// The height at part `t` of the way from `a` to `b`, between its ends' heights.
    fn at(ends: [f64; 2], t: f64) -> f64 {
        ends[0] + (ends[1] - ends[0]) * t
    }
}

impl FenceParams {
    /// A fence of rigid mesh panels, 1.73 m high.
    pub fn new(name: &str, path: Vec<Vec2>, units: HvacUnits) -> FenceParams {
        FenceParams {
            name: name.trim().to_string(),
            path,
            height_mm: 1730.0,
            infill: FenceInfill::Panel,
            material: FenceMaterial::Steel,
            colour: default_colour(),
            post_colour: default_colour(),
            post: FencePostKind::Metal,
            post_mm: 60.0,
            spacing_mm: 2500.0,
            cap: true,
            base: FenceBase::None,
            base_height_mm: 250.0,
            base_thick_mm: 50.0,
            masonry: FenceMasonry::Render,
            slat_mm: 100.0,
            gap_mm: 0.0,
            thick_mm: 20.0,
            vary_mm: 0.0,
            mesh_mm: 50.0,
            wire_mm: 2.5,
            slope: FenceSlope::Stepped,
            ground_mm: Vec::new(),
            gates: Vec::new(),
            elevation_mm: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
        }
    }

    /// Makes it one of [`FENCE_MODELS`]: its path, its ground, its gates and its name stay.
    pub fn set_model(&mut self, model: &str) -> bool {
        if !FENCE_MODELS.iter().any(|m| m.0 == model) {
            return false;
        }
        let fresh = FenceParams::new("C", Vec::new(), self.units);
        let wood = "#a0764a".to_string();
        let mut p = FenceParams {
            name: std::mem::take(&mut self.name),
            path: std::mem::take(&mut self.path),
            ground_mm: std::mem::take(&mut self.ground_mm),
            gates: std::mem::take(&mut self.gates),
            elevation_mm: self.elevation_mm,
            show_label: self.show_label,
            label_height_mm: self.label_height_mm,
            ..fresh
        };
        match model {
            "privacy" => p.infill = FenceInfill::PanelSlats,
            "mesh" => {
                p.infill = FenceInfill::Mesh;
                (p.height_mm, p.post_mm, p.slope) = (1500.0, 50.0, FenceSlope::Raked);
            }
            "aluminium" | "openslats" => {
                (p.infill, p.material, p.height_mm, p.spacing_mm, p.post_mm) = (FenceInfill::Slats, FenceMaterial::Aluminium, 1800.0, 2000.0, 70.0);
                (p.slat_mm, p.thick_mm) = (150.0, 20.0);
                if model == "openslats" {
                    (p.slat_mm, p.gap_mm) = (100.0, 30.0);
                }
            }
            "boards" | "varied" => {
                (p.infill, p.material, p.post, p.slope) = (FenceInfill::Boards, FenceMaterial::Wood, FencePostKind::Wood, FenceSlope::Raked);
                (p.height_mm, p.spacing_mm, p.post_mm) = (1800.0, 1800.0, 90.0);
                (p.slat_mm, p.gap_mm, p.thick_mm) = (120.0, 15.0, 21.0);
                p.vary_mm = if model == "varied" { 300.0 } else { 0.0 };
                (p.colour, p.post_colour) = (wood.clone(), wood);
            }
            "composite" => {
                (p.infill, p.material, p.height_mm, p.spacing_mm, p.post_mm) = (FenceInfill::Slats, FenceMaterial::Composite, 1800.0, 1800.0, 70.0);
                (p.slat_mm, p.thick_mm, p.colour) = (150.0, 20.0, "#6b5847".into());
            }
            "wall" => {
                (p.infill, p.material, p.height_mm, p.spacing_mm) = (FenceInfill::Slats, FenceMaterial::Aluminium, 1700.0, 2500.0);
                (p.slat_mm, p.gap_mm, p.thick_mm) = (100.0, 30.0, 20.0);
                (p.post, p.post_mm, p.post_colour) = (FencePostKind::Masonry, 300.0, "#e6e0d4".into());
                (p.base, p.base_height_mm, p.base_thick_mm) = (FenceBase::Wall, 600.0, 200.0);
            }
            _ => {}
        }
        *self = p;
        true
    }

    pub fn validate(&self) -> Result<()> {
        self.check(true)
    }

    fn check(&self, apart: bool) -> Result<()> {
        check_name("fence", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.path.len() < 2
            || self.path.len() > MAX_DESIGN_VERTICES
            || self.path.iter().any(|p| !p.is_finite() || p.x.abs() > 1e12 || p.y.abs() > 1e12)
        {
            return Err(invalid(format!("A fence's path has 2 to {MAX_DESIGN_VERTICES} usable points.")));
        }
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(self.height_mm, 300.0, 6000.0) && ok(self.spacing_mm, 500.0, 6000.0) && ok(self.post_mm, 20.0, 1000.0)) {
            return Err(invalid("A fence is 300 to 6000 mm high, with posts 20 to 1000 mm wide, 500 to 6000 mm apart."));
        }
        if self.post_mm > self.spacing_mm / 2.0 {
            return Err(invalid("The posts of the fence are too wide for their spacing."));
        }
        if !(ok(self.slat_mm, 20.0, 1000.0) && ok(self.gap_mm, 0.0, 1000.0) && ok(self.thick_mm, 3.0, 200.0)) {
            return Err(invalid("The slats of a fence are 20 to 1000 mm wide and 3 to 200 mm thick, with 0 to 1000 mm between two."));
        }
        if !(ok(self.mesh_mm, 10.0, 300.0) && ok(self.wire_mm, 1.0, 10.0)) {
            return Err(invalid("The mesh of a fence is 10 to 300 mm wide, of wire 1 to 10 mm thick."));
        }
        if !(ok(self.base_height_mm, 50.0, 3000.0) && ok(self.base_thick_mm, 20.0, 1000.0)) {
            return Err(invalid("The base of a fence is 50 to 3000 mm high and 20 to 1000 mm thick."));
        }
        let tall = self.height_mm - self.base_mm();
        if tall < 150.0 {
            return Err(invalid("The base leaves no room for what fills the fence."));
        }
        if !ok(self.vary_mm, 0.0, tall / 2.0) {
            return Err(invalid("The heights of the boards vary by half their height at most."));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("A fence's elevation is not a usable number."));
        }
        if !(self.ground_mm.is_empty() || self.ground_mm.len() == self.path.len()) || self.ground_mm.iter().any(|g| !ok(*g, -1.0e5, 1.0e5)) {
            return Err(invalid("The ground of a fence is one height for each point of its path."));
        }
        if [&self.colour, &self.post_colour].into_iter().any(|c| hex_colour(c).as_ref() != Some(c)) {
            return Err(invalid("The colours of a fence are written \"#rrggbb\"."));
        }
        let len = self.length_mm();
        if !(len.is_finite() && len > 2.0 * self.post_mm) {
            return Err(invalid("The fence is too short."));
        }
        let bays = len / self.spacing_mm + (self.path.len() + 2 * self.gates.len()) as f64;
        // Laths both ways at worst, a slat for each mesh of a panel.
        let pitch = (self.slat_mm + self.gap_mm).min(if self.infill == FenceInfill::PanelSlats { PANEL_MESH_MM[0] } else { f64::MAX });
        if bays > MAX_BAYS as f64 || len / pitch + bays * self.height_mm / pitch > MAX_PIECES {
            return Err(invalid("The fence has too many pieces: draw it in several parts."));
        }
        self.check_gates(apart)
    }

    /// `apart`: two gates too near each other are refused, which a fence saved with them is not.
    fn check_gates(&self, apart: bool) -> Result<()> {
        if self.gates.len() > MAX_FENCE_GATES {
            return Err(invalid(format!("A fence has at most {MAX_FENCE_GATES} gates.")));
        }
        let sides = self.sides();
        let mut taken: Vec<(f64, f64, f64)> = Vec::new();
        for g in &self.gates {
            if !g.at_mm.is_finite() {
                return Err(invalid("The place of a gate along the fence is not a usable number."));
            }
            let (spec, post) = (self.gate_spec(g), self.gate_post(g));
            spec.validate()?;
            let (s0, s1) = (g.at_mm - post / 2.0, g.at_mm + spec.width_mm + post / 2.0);
            if !sides.iter().any(|t| s0 >= t.s0 - 1.0 && s1 <= t.s1 + 1.0) {
                return Err(invalid("A gate and its posts stand on one straight side of the fence."));
            }
            // Between two ways there is at least the wider of their posts, which they may share.
            let (from, to) = (g.at_mm, g.at_mm + spec.width_mm);
            let near = |t: &(f64, f64, f64)| from < t.1 + post.max(t.2) - 1.0 && to > t.0 - post.max(t.2) + 1.0;
            if apart && taken.iter().any(near) {
                return Err(invalid("There is already a gate there."));
            }
            taken.push((from, to, post));
        }
        Ok(())
    }

    /// What gate `g` of this fence is once it has taken the look of the fence, when it does.
    pub fn gate_spec(&self, g: &FenceGate) -> GateSpec {
        if g.own_look {
            return g.spec.clone();
        }
        let (slat, gap) = (self.slat_mm, self.gap_mm);
        let (infill, slat, gap, thick) = match self.infill {
            _ if g.solid => (GateInfill::Solid, slat, gap, self.thick_mm),
            FenceInfill::Panel => (GateInfill::Mesh, slat, PANEL_MESH_MM[0], PANEL_WIRE_MM),
            FenceInfill::PanelSlats => (GateInfill::Uprights, PANEL_MESH_MM[0] - 6.0, 6.0, 2.0),
            FenceInfill::Mesh => (GateInfill::Mesh, slat, self.mesh_mm, self.wire_mm),
            FenceInfill::Slats => (GateInfill::Slats, slat, gap, self.thick_mm),
            FenceInfill::Boards => (GateInfill::Boards, slat, gap, self.thick_mm),
            FenceInfill::Trellis => (GateInfill::Trellis, slat, gap, self.thick_mm),
            FenceInfill::Solid => (GateInfill::Solid, slat, gap, self.thick_mm),
        };
        GateSpec {
            height_mm: self.height_mm,
            clear_mm: CLEAR_MM,
            infill,
            slat_mm: Some(slat),
            gap_mm: Some(gap),
            thick_mm: Some(thick),
            top: GateTop::Flat,
            points: false,
            material: self.material,
            colour: self.colour.clone(),
            pier: GatePier::None,
            ..g.spec.clone()
        }
    }

    /// The side of the posts of gate `g`: its own, or those of the fence.
    fn gate_post(&self, g: &FenceGate) -> f64 {
        if g.own_look && g.spec.pier != GatePier::None { g.spec.pier_side() } else { self.post_mm }
    }

    /// The height of the base, 0 without one.
    pub fn base_mm(&self) -> f64 {
        if self.base == FenceBase::None { 0.0 } else { self.base_height_mm }
    }

    /// The length of the path, mm.
    pub fn length_mm(&self) -> f64 {
        self.path.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() * self.units.mm_per_unit
    }

    /// Gives the ground an even slope, `rise` mm from the first point to the last.
    pub fn set_rise(&mut self, rise: f64) {
        let total = self.length_mm();
        let mut s = 0.0;
        let mut out = vec![0.0];
        for w in self.path.windows(2) {
            s += w[0].dist(w[1]) * self.units.mm_per_unit;
            out.push(if total > 0.0 { rise * s / total } else { 0.0 });
        }
        self.ground_mm = if rise == 0.0 { Vec::new() } else { out };
    }

    /// How much higher the ground is at the last point than at the first, mm.
    pub fn rise_mm(&self) -> f64 {
        self.ground_mm.last().zip(self.ground_mm.first()).map_or(0.0, |(b, a)| b - a)
    }

    /// The height of the ground `s` millimetres along the path, mm.
    pub fn ground_at(&self, s: f64) -> f64 {
        if self.ground_mm.is_empty() {
            return self.elevation_mm;
        }
        let mut at = 0.0;
        for (w, g) in self.path.windows(2).zip(self.ground_mm.windows(2)) {
            let len = w[0].dist(w[1]) * self.units.mm_per_unit;
            if s <= at + len && len > 0.0 {
                return self.elevation_mm + g[0] + (g[1] - g[0]) * ((s - at) / len).clamp(0.0, 1.0);
            }
            at += len;
        }
        self.elevation_mm + self.ground_mm.last().copied().unwrap_or(0.0)
    }

    fn sides(&self) -> Vec<Stretch> {
        let mm = self.units.mm_per_unit;
        let mut s = 0.0;
        let mut out = Vec::new();
        for w in self.path.windows(2) {
            let (a, b) = (w[0] * mm, w[1] * mm);
            let len = a.dist(b);
            if len > 1.0 {
                out.push(Stretch { from: a, dir: (b - a) / len, s0: s, s1: s + len, gate: None, half: [self.post_mm / 2.0; 2] });
            }
            s += len;
        }
        out
    }

    /// The bays and the gates one after the other, from axis to axis of their posts.
    fn stretches(&self) -> Vec<Stretch> {
        let mut gates: Vec<(usize, f64, f64, f64)> = self
            .gates
            .iter()
            .enumerate()
            .map(|(k, g)| (k, self.gate_post(g) / 2.0, g))
            .map(|(k, half, g)| (k, g.at_mm - half, g.at_mm + g.spec.width_mm + half, half))
            .collect();
        gates.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut out = Vec::new();
        for side in self.sides() {
            let (mut s, post) = (side.s0, self.post_mm / 2.0);
            let mut before = post;
            let bays = |from: f64, to: f64, ends: [f64; 2], out: &mut Vec<Stretch>| {
                // Less than its two posts leaves them alone.
                if to - from > ends[0] + ends[1] + 1.0 {
                    // Beside a wider pier the bays are shared out from where a post of the fence would have the same face.
                    let (near, far) = (from + ends[0] - post, to - ends[1] + post);
                    let n = ((far - near) / self.spacing_mm - 1e-6).ceil().max(1.0) as usize;
                    let at = |k: usize| near + (far - near) * k as f64 / n as f64;
                    out.extend((0..n).map(|k| {
                        let (first, last) = (k == 0, k + 1 == n);
                        let half = [if first { ends[0] } else { post }, if last { ends[1] } else { post }];
                        Stretch { s0: if first { from } else { at(k) }, s1: if last { to } else { at(k + 1) }, half, ..side }
                    }));
                }
            };
            for (k, s0, s1, half) in gates.iter().filter(|g| g.1 >= side.s0 - 1.0 && g.2 <= side.s1 + 1.0) {
                bays(s, *s0, [before, *half], &mut out);
                out.push(Stretch { s0: *s0, s1: *s1, gate: Some(*k), half: [*half; 2], ..side });
                (s, before) = (*s1, *half);
            }
            bays(s, side.s1, [before, post], &mut out);
        }
        let starts: Vec<(f64, Vec2)> = self.sides().iter().map(|t| (t.s0, t.from)).collect();
        // `from` becomes the point at `s0`.
        for t in &mut out {
            let (s, from) = starts.iter().rev().find(|(s, _)| *s <= t.s0 + 1.0).copied().unwrap_or((0.0, t.from));
            t.from = from + t.dir * (t.s0 - s);
        }
        out
    }

    pub fn build(&self) -> FenceBuilt {
        let mut out = FenceBuilt::default();
        let base = self.base_mm();
        let mut gates: Vec<(usize, GateBuilt)> = Vec::new();
        let (sides, stretches) = (self.sides(), self.stretches());
        // A first or a last side too short for a bay still has its post at the end of the fence.
        let bare = |t: &&Stretch| !stretches.iter().any(|x| x.s0 < t.s1 - 1.5 && x.s1 > t.s0 + 1.5);
        let alone = |out: &mut FenceBuilt, at: Vec2, dir: Vec2, s: f64| {
            let ground = self.ground_at(s);
            self.add_post(out, at, dir, ground, ground + self.height_mm);
        };
        if let Some(t) = sides.first().filter(bare) {
            alone(&mut out, t.from, t.dir, t.s0);
        }
        for t in &stretches {
            let (a, b) = (t.from, t.from + t.dir * (t.s1 - t.s0));
            let ground = [self.ground_at(t.s0), self.ground_at(t.s1)];
            let high = ground[0].max(ground[1]);
            let level = if self.slope == FenceSlope::Stepped || t.gate.is_some() { [high; 2] } else { ground };
            let top = level.map(|g| g + self.height_mm);
            self.add_post(&mut out, a, t.dir, ground[0], top[0]);
            self.add_post(&mut out, b, t.dir, ground[1], top[1]);
            let (a, b) = (a + t.dir * t.half[0], b - t.dir * t.half[1]);
            if let Some(g) = t.gate.and_then(|k| self.gates.get(k)) {
                let mut built = self.gate_spec(g).build_between(g.spec.open_pct / 100.0, 2.0 * t.half[0]).moved(a, t.dir, high);
                // Its piers go down to the ground, each where it stands.
                for (b, foot) in built.boxes.iter_mut().filter(|b| b.part == GatePart::Pier).zip(ground) {
                    b.low_mm = foot;
                }
                gates.extend(t.gate.map(|k| (k, built)));
                continue;
            }
            out.bays += 1;
            // What fills the bay starts at the faces of its posts: on a slope the ground is not there what it is at their middles.
            let ground = [self.ground_at(t.s0 + t.half[0]), self.ground_at(t.s1 - t.half[1])];
            let level = if self.slope == FenceSlope::Stepped { [high; 2] } else { ground };
            let top = level.map(|g| g + self.height_mm);
            let bay = Bay { a, b, low: level.map(|g| g + base), high: top };
            match self.base {
                FenceBase::None => {}
                FenceBase::Plank => out.plates.push(bay.plate(FencePart::Plank, ground, bay.low, self.base_thick_mm)),
                FenceBase::Wall => out.plates.push(bay.plate(FencePart::Wall, ground, bay.low, self.base_thick_mm)),
            }
            let wire = matches!(self.infill, FenceInfill::Mesh | FenceInfill::Panel | FenceInfill::PanelSlats);
            let clear = if base > 0.0 || wire { 0.0 } else { CLEAR_MM };
            self.fill(&mut out, &Bay { low: bay.low.map(|z| z + clear), ..bay }, self.infill);
        }
        if let Some(t) = sides.last().filter(bare) {
            alone(&mut out, t.from + t.dir * (t.s1 - t.s0), t.dir, t.s1);
        }
        gates.sort_by_key(|g| g.0);
        out.gates = gates.into_iter().map(|g| g.1).collect();
        // Two gates side by side share the pier between them, and its cap.
        let mut piers: Vec<(GatePart, Vec2, f64)> = Vec::new();
        for g in &mut out.gates {
            g.boxes.retain(|b| {
                if !matches!(b.part, GatePart::Pier | GatePart::Cap) {
                    return true;
                }
                let new = piers.iter().all(|(part, at, _)| *part != b.part || at.dist(b.at) > 1.0);
                if new {
                    piers.push((b.part, b.at, b.long_mm));
                }
                new
            });
        }
        // A gate's own pier takes the place of the post of the fence that would be in it.
        let held = |p: &FencePostPlaced, at: Vec2, wide: f64| at.dist(p.at) <= ((wide - p.side_mm) / 2.0).max(0.0) + 1.0;
        out.posts.retain(|p| piers.iter().filter(|q| q.0 == GatePart::Pier).all(|q| !held(p, q.1, q.2)));
        out
    }

    /// A post at `at`, or the one that is there made as tall as both its bays ask.
    fn add_post(&self, out: &mut FenceBuilt, at: Vec2, dir: Vec2, foot_mm: f64, top_mm: f64) {
        // The last ones, and the first for a fence that comes back to it.
        let n = out.posts.len();
        let near = (n.saturating_sub(2)..n).chain((n > 2).then_some(0)).find(|k| out.posts[*k].at.dist(at) < 1.0);
        match near {
            Some(k) => {
                let p = &mut out.posts[k];
                (p.foot_mm, p.top_mm) = (p.foot_mm.min(foot_mm), p.top_mm.max(top_mm));
            }
            None => out.posts.push(FencePostPlaced { at, dir, foot_mm, top_mm, side_mm: self.post_mm }),
        }
    }

    fn fill(&self, out: &mut FenceBuilt, bay: &Bay, infill: FenceInfill) {
        let (long, tall) = (bay.a.dist(bay.b), (bay.high[0] - bay.low[0]).min(bay.high[1] - bay.low[1]));
        if long < 10.0 || tall < 10.0 {
            return;
        }
        let way = (bay.b - bay.a) / long;
        let (slat, gap) = (self.slat_mm, self.gap_mm);
        let upright = |from: f64, to: f64, down: f64, part: FencePart, thick: f64| {
            let (t, u) = (from / long, to / long);
            FencePlate {
                part,
                a: bay.a + way * from,
                b: bay.a + way * to,
                low_mm: [Bay::at(bay.low, t), Bay::at(bay.low, u)],
                high_mm: [Bay::at(bay.high, t) - down, Bay::at(bay.high, u) - down],
                thick_mm: thick,
            }
        };
        let level = |from: f64, to: f64, part: FencePart, thick: f64| bay.plate(part, bay.low.map(|z| z + from), bay.low.map(|z| z + to), thick);
        match infill {
            FenceInfill::Panel | FenceInfill::PanelSlats => {
                // A fold near the foot, one near the head, and others between, no more than 600 mm apart.
                let n = (tall / 600.0).ceil().max(2.0);
                let folds_mm = (0..n as usize).map(|k| 100.0 + (tall - 200.0) * k as f64 / (n - 1.0)).filter(|z| tall > 400.0 && *z < tall).collect();
                out.meshes.push(FenceMesh {
                    a: bay.a,
                    b: bay.b,
                    low_mm: bay.low,
                    high_mm: bay.high,
                    mesh_mm: PANEL_MESH_MM,
                    wire_mm: PANEL_WIRE_MM,
                    folds_mm,
                });
                if infill == FenceInfill::PanelSlats {
                    let w = PANEL_MESH_MM[0];
                    let n = (long / w).floor() as usize;
                    let start = (long - n as f64 * w) / 2.0;
                    out.plates.extend(
                        (0..n).map(|k| upright(start + w * k as f64 + 3.0, start + w * (k + 1) as f64 - 3.0, 0.0, FencePart::PrivacySlat, 2.0)),
                    );
                }
            }
            FenceInfill::Mesh => out.meshes.push(FenceMesh {
                a: bay.a,
                b: bay.b,
                low_mm: bay.low,
                high_mm: bay.high,
                mesh_mm: [self.mesh_mm; 2],
                wire_mm: self.wire_mm,
                folds_mm: Vec::new(),
            }),
            FenceInfill::Slats => out.plates.extend(shares(tall, slat, gap).into_iter().map(|(a, b)| level(a, b, FencePart::Slat, self.thick_mm))),
            FenceInfill::Boards => {
                let boards = shares(long, slat, gap);
                out.plates.extend(
                    boards
                        .into_iter()
                        .enumerate()
                        .map(|(k, (a, b))| upright(a, b, self.vary_mm * VARIED[k % VARIED.len()], FencePart::Board, self.thick_mm)),
                );
                // Two rails, three for high boards, under the lowest of them.
                let most = tall - self.vary_mm;
                let n = if most > 1500.0 { 3 } else { 2 };
                let (first, last) = (0.12 * most, 0.88 * most);
                for k in 0..n {
                    let z = first + (last - first) * k as f64 / (n - 1) as f64;
                    let mut rail = level(z - RAIL_MM / 2.0, z + RAIL_MM / 2.0, FencePart::Rail, RAIL_DEEP_MM);
                    // Behind the boards.
                    let back = way.perp() * ((self.thick_mm + RAIL_DEEP_MM) / 2.0);
                    (rail.a, rail.b) = (rail.a - back, rail.b - back);
                    out.plates.push(rail);
                }
            }
            FenceInfill::Trellis => {
                let back = way.perp() * (self.thick_mm / 4.0);
                let half = self.thick_mm / 2.0;
                let put = |mut p: FencePlate, side: f64| {
                    (p.a, p.b) = (p.a + back * side, p.b + back * side);
                    p
                };
                out.plates.extend(shares(tall, slat, gap).into_iter().map(|(a, b)| put(level(a, b, FencePart::Lath, half), 1.0)));
                out.plates.extend(shares(long, slat, gap).into_iter().map(|(a, b)| put(upright(a, b, 0.0, FencePart::Lath, half), -1.0)));
            }
            FenceInfill::Solid => out.plates.push(bay.plate(FencePart::Solid, bay.low, bay.high, self.thick_mm)),
        }
    }

    /// Every piece to buy. Each length is that of the piece in place: neither cuts nor joints are added.
    pub fn quantities(&self) -> Vec<WorkQuantity> {
        const OBJECT: &str = "Fence";
        let w = self.build();
        let mut out = Vec::new();
        let mut add = |item: &str, detail: String, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>| {
            add_quantities(&mut out, vec![WorkQuantity { count, length_m, area_m2, ..WorkQuantity::new(OBJECT, item, detail) }]);
        };
        let made = format!("{}, {}", self.material.label(), self.colour);
        let side = format!("{0:.0}x{0:.0} mm", self.post_mm);
        let post = match self.post {
            FencePostKind::Masonry => format!("{}, {side}", self.masonry.label()),
            _ => format!("{side}, {}", self.post_colour),
        };
        for p in &w.posts {
            let tall = (p.top_mm - p.foot_mm) / 1000.0;
            add(self.post.label(), format!("{post}, h {tall:.2} m"), Some(1), Some(tall), None);
            if self.cap {
                add("Post cap", side.clone(), Some(1), None, None);
            }
        }
        for m in &w.meshes {
            let run = m.a.dist(m.b).hypot(m.high_mm[1] - m.high_mm[0]);
            let (long, tall) = (m.a.dist(m.b), (m.high_mm[0] - m.low_mm[0] + m.high_mm[1] - m.low_mm[1]) / 2.0);
            let area = Some(long * tall / 1.0e6);
            let mesh = format!("{:.0}x{:.0} mm, {}", m.mesh_mm[0], m.mesh_mm[1], self.colour);
            if self.infill == FenceInfill::Mesh {
                add("Soft wire mesh", format!("{mesh}, h {:.2} m", tall / 1000.0), None, Some(run / 1000.0), area);
                // At the foot, at the head and between them, no more than 600 mm apart.
                let wires = (tall / 600.0).ceil().max(1.0) + 1.0;
                add("Tension wire", String::new(), None, Some(wires * run / 1000.0), None);
            } else {
                add("Rigid mesh panel", format!("{long:.0}x{tall:.0} mm, {}", self.colour), Some(1), None, area);
            }
        }
        for p in &w.plates {
            let (long, tall, run) = (p.length_mm(), p.height_mm(), p.run_mm());
            let m = |v: f64| Some(v / 1000.0);
            let section = |w: f64| format!("{made}, {w:.0}x{:.0} mm", p.thick_mm);
            match p.part {
                FencePart::Slat => add("Horizontal slat", section(tall), Some(1), m(run), None),
                FencePart::Board => add("Vertical board", section(long), Some(1), m(tall), None),
                FencePart::Lath => add("Trellis lath", section(long.min(tall)), Some(1), m(if long > tall { run } else { tall }), None),
                FencePart::PrivacySlat => add("Privacy slat", format!("{long:.0} mm, {}", self.colour), Some(1), m(tall), None),
                FencePart::Rail => add("Rail of the boards", section(tall), Some(1), m(run), None),
                FencePart::Solid => add("Solid panel", made.clone(), Some(1), None, Some(p.area_m2())),
                FencePart::Plank => add("Concrete plank", format!("{tall:.0}x{:.0} mm", p.thick_mm), Some(1), m(run), None),
                FencePart::Wall => {
                    add("Low wall", format!("{}, {tall:.0}x{:.0} mm", self.masonry.label(), p.thick_mm), None, m(long), Some(p.area_m2()))
                }
            }
        }
        let mut counted: Vec<(GatePart, f64)> = Vec::new();
        for g in &self.gates {
            // Its piers go down to the ground, each where it stands.
            let (spec, post) = (self.gate_spec(g), self.gate_post(g));
            let sides = [g.at_mm - post / 2.0, g.at_mm + spec.width_mm + post / 2.0];
            let ground = sides.map(|s| self.ground_at(s));
            let high = ground[0].max(ground[1]);
            // The pier and the cap it shares with another gate are counted once.
            let own = spec.quantities_between(post, ground.map(|z| high - z), |part, end| {
                let new = counted.iter().all(|c| c.0 != part || (c.1 - sides[end]).abs() > 1.0);
                if new {
                    counted.push((part, sides[end]));
                }
                new
            });
            add_quantities(&mut out, own);
        }
        out
    }

    /// What the reader is told.
    pub fn warnings(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let rigid = matches!(self.infill, FenceInfill::Panel | FenceInfill::PanelSlats);
        if rigid && self.slope == FenceSlope::Raked && self.ground_mm.windows(2).any(|g| (g[0] - g[1]).abs() > 1.0) {
            out.push("Rigid mesh panels do not follow a slope: set the fence in steps.");
        }
        if self.gates.iter().any(|g| !self.slides_clear(g)) {
            out.push("A sliding gate has no room to slide along the fence.");
        }
        out
    }

    /// Where gate `g` starts for its middle to be `along` mm along the fence, kept with its posts on that side of it.
    pub fn gate_start(&self, along: f64, g: &FenceGate) -> f64 {
        self.gate_kept(along, along - g.spec.width_mm / 2.0, g)
    }

    /// The nearest to `at` gate `g` can start on the side of the fence `along` is on, mm.
    fn gate_kept(&self, along: f64, at: f64, g: &FenceGate) -> f64 {
        let half = self.gate_post(g) / 2.0;
        match self.sides().into_iter().find(|t| along <= t.s1 + 1e-6) {
            Some(t) => at.min(t.s1 - half - g.spec.width_mm).max(t.s0 + half),
            None => at,
        }
    }

    /// Where the way through gate `g` starts, in the block's coordinates, and the way it goes.
    fn gate_way(&self, g: &FenceGate) -> Option<(Vec2, Vec2)> {
        let t = self.sides().into_iter().find(|t| g.at_mm <= t.s1 + 1e-6)?;
        Some(((t.from + t.dir * (g.at_mm - t.s0)) / self.units.mm_per_unit, t.dir))
    }

    /// Gate `g` as one that stands alone, where its way starts in the block's coordinates, and how it is turned.
    fn gate_alone(&self, g: &FenceGate) -> Option<(GateParams, Vec2, f64)> {
        let (at, dir) = self.gate_way(g)?;
        Some((GateParams::new("P", self.gate_spec(g), self.units), at, dir.angle()))
    }

    /// The grips of its gates in the block's coordinates, three for each: those of a gate that stands alone.
    pub(super) fn gate_grips(&self) -> Vec<Vec2> {
        let of = |g: &FenceGate| {
            let (p, at, turn) = self.gate_alone(g)?;
            Some(p.grips().map(|v| at + v.rotate(turn)))
        };
        self.gates.iter().map(|g| of(g).unwrap_or([Vec2::ZERO; 3])).collect::<Vec<_>>().concat()
    }

    /// Drags grip `index` of its gates to `to`, in the block's coordinates: the start of a way slides the gate along the fence, its end sets its width,
    /// the third the side it opens on. `false` when nothing changes.
    pub(super) fn drag_gate(&mut self, index: usize, to: Vec2) -> bool {
        let k = index / 3;
        let Some((g, (from, dir))) = self.gates.get(k).and_then(|g| Some((g.clone(), self.gate_way(g)?))) else { return false };
        let Some((_, along)) = super::design::place_along(&self.path, to) else { return false };
        let along = along * self.units.mm_per_unit;
        let mut next = g.clone();
        match index % 3 {
            0 => next.at_mm = self.gate_kept(along, along, &g),
            1 => next.spec.width_mm = along - g.at_mm,
            _ => next.spec.flip = dir.cross(to - from) < 0.0,
        }
        let changed = next != g;
        self.gates[k] = next;
        self.gates.sort_by(|a, b| a.at_mm.total_cmp(&b.at_mm));
        changed
    }

    /// Whether a sliding gate has the room it takes, straight, on the side it goes to.
    fn slides_clear(&self, g: &FenceGate) -> bool {
        let Some(room) = g.spec.room_mm(0.0) else { return true };
        let (from, to) = (g.at_mm, g.at_mm + g.spec.width_mm);
        let side = self.sides().into_iter().find(|t| from >= t.s0 - 1.0 && to <= t.s1 + 1.0);
        side.is_some_and(|t| if g.spec.hinge_end { t.s1 - to } else { from - t.s0 } + 1.0 >= room)
    }

    pub fn label_text(&self) -> String {
        format!("{} h={:.2} m", self.name, self.height_mm / 1000.0)
    }

    /// The plan: the base, the posts, a band for what fills each bay, the gates open, and the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let mm = self.units.mm_per_unit;
        let at = |v: Vec2| (v.x / mm, v.y / mm);
        let w = self.build();
        let mut pieces = Vec::new();
        let mut put = |layer: &'static str, kind: EntityKind| pieces.push(HvacPiece { layer, kind });
        let band = |a: Vec2, b: Vec2, thick: f64| {
            let n = (b - a).normalized().perp() * (thick / 2.0);
            [a - n, b - n, b + n, a + n].map(at)
        };
        for p in w.plates.iter().filter(|p| matches!(p.part, FencePart::Plank | FencePart::Wall)) {
            put(FENCE_BASE_LAYER, poly(&band(p.a, p.b, p.thick_mm), true));
        }
        let half = self.post_mm / 2.0;
        for t in self.stretches().iter().filter(|t| t.gate.is_none()) {
            let (a, b) = (t.from + t.dir * t.half[0], t.from + t.dir * (t.s1 - t.s0 - t.half[1]));
            match self.infill {
                FenceInfill::Mesh | FenceInfill::Panel | FenceInfill::PanelSlats => put(FENCE_LAYER, line(at(a), at(b))),
                _ => put(FENCE_LAYER, poly(&band(a, b, self.thick_mm), true)),
            }
        }
        for p in &w.posts {
            let (x, y) = (p.dir * half, p.dir.perp() * half);
            let ring = [p.at - x - y, p.at + x - y, p.at + x + y, p.at - x + y].map(at);
            put(FENCE_LAYER, poly(&ring, true));
            put(FENCE_LAYER, EntityKind::Hatch(super::structure::solid_hatch(&ring)));
        }
        for t in self.stretches() {
            if let Some(g) = t.gate.and_then(|k| self.gates.get(k)) {
                pieces.extend(self.gate_spec(g).plan(2.0 * t.half[0], (t.from + t.dir * t.half[0], t.dir), mm));
            }
        }
        let mut put = |layer: &'static str, kind: EntityKind| pieces.push(HvacPiece { layer, kind });
        if self.show_label {
            // Beside the middle bay, on the side the gates do not open to unless they are flipped.
            let bays: Vec<Stretch> = self.stretches().into_iter().filter(|t| t.gate.is_none()).collect();
            if let Some(t) = bays.get(bays.len() / 2) {
                let (h, text) = (self.units.to_units(self.label_height_mm), self.label_text());
                let side = t.dir.perp() * -1.0;
                let wide = 0.5 * h * text.chars().count() as f64;
                let off = half.max(self.base_thick_mm / 2.0) / mm + h + wide * side.x.abs();
                put(FENCE_LAYER, label((t.from + t.dir * ((t.s1 - t.s0) / 2.0)) / mm + side * off, h, text));
            }
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(FENCE_APP, FENCE_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<FenceParams> {
        let p: FenceParams = xdata::from_xdata(FENCE_APP, FENCE_FORMAT, tags)?;
        p.check(false).is_ok().then_some(p)
    }
}

/// Shares `room` out between pieces `wide` mm wide with about `gap` between two, the first and the last at its ends. Pieces that touch keep their width but
/// the last one, cut to what is left.
pub(super) fn shares(room: f64, wide: f64, gap: f64) -> Vec<(f64, f64)> {
    if gap <= 0.0 {
        let n = (room / wide - 1e-6).ceil().max(1.0) as usize;
        return (0..n).map(|k| (wide * k as f64, (wide * (k + 1) as f64).min(room))).filter(|(a, b)| b - a > 1.0).collect();
    }
    let n = ((room + gap) / (wide + gap)).round().max(1.0);
    // Never one over the other.
    let n = if n * wide > room { (n - 1.0).max(1.0) } else { n };
    if n < 2.0 {
        return vec![(0.0, wide.min(room))];
    }
    let pitch = (room - wide) / (n - 1.0);
    (0..n as usize).map(|k| (pitch * k as f64, pitch * k as f64 + wide)).collect()
}

/// The fence an object is, when it is a block reference carrying usable data.
pub fn fence_of(e: &crate::Entity) -> Option<FenceParams> {
    match &e.kind {
        EntityKind::Insert(_) => FenceParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of a fence's layers.
pub(super) fn fence_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        FENCE_LAYER => Some(Color::True(Rgb(0x6a, 0xa0, 0x5a))),
        FENCE_BASE_LAYER => Some(Color::True(Rgb(0xa0, 0x98, 0x88))),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a fence along `path` (drawing coordinates).
    pub fn add_fence(&mut self, space: &crate::Space, mut common: crate::Common, mut p: FenceParams) -> Result<crate::Handle> {
        let at = p.path.first().copied().ok_or_else(|| invalid("A fence needs a path."))?;
        for v in p.path.iter_mut() {
            *v -= at;
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(FENCE_APP, &common.xdata, p.to_xdata()?);
        common.layer = FENCE_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(FENCE_LAYER);
        let insert = crate::Insert { block, insert: v3(at), ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives fence `h` the parameters `p` (path in the block's coordinates), redrawing it in place.
    pub fn regenerate_fence(&mut self, h: crate::Handle, p: &FenceParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(FENCE_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)
    }

    /// Gate `g` as it would be in fence `h`, its middle `along` mm along it: the gate, where it stands and how it is turned; `None` when it does not fit.
    pub fn gate_in_fence(&self, h: crate::Handle, along: f64, g: &FenceGate) -> Option<(GateParams, Vec2, f64)> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(mut f)) = (&e.kind, fence_of(e)) else { return None };
        let g = FenceGate { at_mm: f.gate_start(along, g), ..g.clone() };
        let (p, at, turn) = f.gate_alone(&g)?;
        f.gates.push(g);
        f.validate().ok()?;
        Some((p, super::slab::block_to_world(i, at), i.rotation + turn))
    }

    /// How far `at` is from fence `h`, and how far along it the nearest point is, mm.
    pub fn fence_place(&self, h: crate::Handle, at: Vec2) -> Option<(f64, f64)> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(p)) = (&e.kind, fence_of(e)) else { return None };
        super::design::place_along(&p.path, super::slab::world_to_block(i, at)?).map(|(a, s)| (a * p.units.mm_per_unit, s * p.units.mm_per_unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GateOpening;

    fn fence(model: &str, path: &[(f64, f64)]) -> FenceParams {
        let mut p = FenceParams::new("CL1", path.iter().map(|&(x, y)| Vec2::new(x, y)).collect(), HvacUnits::default());
        assert!(p.set_model(model));
        p
    }

    fn gate(at_mm: f64, width_mm: f64, kind: GateOpening) -> FenceGate {
        FenceGate { at_mm, spec: GateSpec { width_mm, kind, ..Default::default() }, own_look: false, solid: false }
    }

    /// A fence has a post at each end, even when its first or last side is too short for a bay.
    #[test]
    fn a_side_too_short_for_a_bay_keeps_its_post() {
        for path in [[(0.0, 0.0), (5000.0, 0.0), (5000.0, 50.0)], [(5000.0, 50.0), (5000.0, 0.0), (0.0, 0.0)]] {
            let f = fence("panel", &path);
            f.validate().unwrap();
            let posts = f.build().posts;
            for (x, y) in path {
                assert_eq!(posts.iter().filter(|p| p.at.dist(Vec2::new(x, y)) < 1.0).count(), 1, "{x},{y} {path:?}");
            }
        }
    }

    /// On a slope the lower pier of a gate is longer: what is counted is what is built.
    #[test]
    fn the_piers_of_a_gate_on_a_slope_are_counted_as_long_as_they_are() {
        let mut f = fence("panel", &[(0.0, 0.0), (8000.0, 0.0)]);
        f.set_rise(800.0);
        let g = gate(3000.0, 3000.0, GateOpening::Double);
        f.gates = vec![FenceGate { own_look: true, spec: GateSpec { pier: GatePier::Render, ..g.spec }, ..g }];
        f.validate().unwrap();
        let built: f64 = f.build().gates[0].boxes.iter().filter(|b| b.part == GatePart::Pier).map(|b| b.high_mm - b.low_mm).sum();
        let counted: f64 = f.quantities().iter().filter(|q| q.item == GatePier::Render.label()).filter_map(|q| q.length_m).sum();
        assert!((built / 1000.0 - counted).abs() < 1e-6 && counted > 2.0 * f.gates[0].spec.height_mm / 1000.0, "{built} {counted}");
    }

    fn own(at_mm: f64, width_mm: f64, pier_mm: f64) -> FenceGate {
        let g = gate(at_mm, width_mm, GateOpening::Swing);
        FenceGate { own_look: true, spec: GateSpec { pier: GatePier::Render, pier_mm: Some(pier_mm), cap: true, ..g.spec }, ..g }
    }

    /// Two gates side by side have three piers and three caps, drawn and counted.
    #[test]
    fn the_pier_two_gates_share_is_there_once() {
        let mut f = fence("panel", &[(0.0, 0.0), (8000.0, 0.0)]);
        f.gates = vec![own(1000.0, 1000.0, 350.0), own(2350.0, 1000.0, 350.0)];
        f.validate().unwrap();
        let built = f.build();
        for (part, item) in [(GatePart::Pier, GatePier::Render.label()), (GatePart::Cap, "Post cap")] {
            assert_eq!(built.gates.iter().flat_map(|g| &g.boxes).filter(|b| b.part == part).count(), 3, "{item}");
            let wide = if part == GatePart::Cap { "430x430" } else { "350x350" };
            let counted: usize = f.quantities().iter().filter(|q| q.item == item && q.detail.contains(wide)).filter_map(|q| q.count).sum();
            assert_eq!(counted, 3, "{item} {:?}", f.quantities());
        }
    }

    /// Nothing that fills a bay is inside a wide pier, and no post of the fence is left in one.
    #[test]
    fn a_wide_pier_keeps_the_fence_out_of_it() {
        let mut f = fence("panel", &[(0.0, 0.0), (8000.0, 0.0)]);
        f.infill = FenceInfill::Solid;
        for (first, second) in
            [(own(300.0, 1000.0, 350.0), own(5000.0, 1000.0, 800.0)), (gate(1000.0, 1000.0, GateOpening::Swing), own(2400.0, 1000.0, 400.0))]
        {
            f.gates = vec![first, second];
            f.validate().unwrap();
            let b = f.build();
            for pier in b.gates.iter().flat_map(|g| &g.boxes).filter(|b| b.part == GatePart::Pier) {
                let half = pier.long_mm / 2.0;
                for p in &b.plates {
                    assert!(p.b.x > p.a.x && (p.b.x <= pier.at.x - half + 0.1 || p.a.x >= pier.at.x + half - 0.1), "{p:?} {pier:?}");
                }
                assert!(b.posts.iter().all(|p| (p.at.x - pier.at.x).abs() > half - p.side_mm / 2.0 + 0.9), "{pier:?}");
            }
        }
    }

    /// On a slope the fill keeps its height over the ground all along, and what follows the slope is counted on the slope.
    #[test]
    fn a_raked_fence_follows_the_ground_and_is_counted_along_it() {
        let mut f = fence("panel", &[(0.0, 0.0), (8000.0, 0.0)]);
        (f.infill, f.slope, f.base) = (FenceInfill::Slats, FenceSlope::Raked, FenceBase::None);
        let count = |f: &FenceParams| f.quantities().iter().filter(|q| q.item == "Horizontal slat").filter_map(|q| q.length_m).sum::<f64>();
        let flat = count(&f);
        f.set_rise(6000.0);
        f.validate().unwrap();
        let low = f.build().plates.iter().map(|p| (p.low_mm[0] - f.ground_at(p.a.x)).min(p.low_mm[1] - f.ground_at(p.b.x))).fold(f64::MAX, f64::min);
        assert!((low - CLEAR_MM).abs() < 1e-6, "{low}");
        assert!((count(&f) / flat - 1.25).abs() < 1e-6, "{} {flat}", count(&f));
    }

    /// A gate drawn before it could have a look of its own opens as it was; one with its own piers has them instead of the posts of the fence.
    #[test]
    fn a_gate_takes_the_look_of_the_fence_or_has_its_own() {
        let old = r#"{"atMm":4000.0,"widthMm":3000.0,"kind":"double","solid":true,"flip":true,"hingeEnd":false}"#;
        let g: FenceGate = serde_json::from_str(old).unwrap();
        assert!(g.at_mm == 4000.0 && g.spec.width_mm == 3000.0 && g.spec.kind == GateOpening::Double && g.spec.flip && g.solid && !g.own_look);
        let mut p = fence("boards", &[(0.0, 0.0), (12000.0, 0.0)]);
        p.gates = vec![g];
        p.validate().unwrap();
        let taken = p.build();
        assert!(p.gate_spec(&p.gates[0]).height_mm == p.height_mm && taken.gates.len() == 1);
        p.gates[0].own_look = true;
        p.validate().unwrap();
        let own = p.build();
        let piers: Vec<_> = own.gates[0].boxes.iter().filter(|b| b.part == GatePart::Pier).collect();
        assert!(piers.len() == 2 && own.posts.len() < taken.posts.len());
        for b in piers {
            let half = b.long_mm / 2.0;
            assert!(own.posts.iter().all(|q| q.at.dist(b.at) > half), "no post in a pier");
            assert!(own.plates.iter().all(|q| q.a.x >= b.at.x + half - 1e-6 || q.b.x <= b.at.x - half + 1e-6), "the fence stops at the pier");
        }
    }

    /// Every model: a post at each corner and no two in one place, no bay wider than asked, every piece between its posts, and all of it in the takeoff.
    #[test]
    fn every_model_is_built_between_its_posts_and_counted() {
        for (model, _) in FENCE_MODELS {
            let mut p = fence(model, &[(0.0, 0.0), (9000.0, 0.0), (9000.0, 6000.0), (0.0, 6000.0), (0.0, 0.0)]);
            p.gates = vec![gate(4000.0, 1000.0, GateOpening::Swing)];
            p.validate().unwrap();
            let w = p.build();
            for (k, a) in w.posts.iter().enumerate() {
                assert!(w.posts[k + 1..].iter().all(|b| b.at.dist(a.at) > p.post_mm), "{model}: two posts at {:?}", a.at);
            }
            for c in [(0.0, 0.0), (9000.0, 0.0), (9000.0, 6000.0), (0.0, 6000.0)] {
                assert!(w.posts.iter().any(|q| q.at.dist(Vec2::new(c.0, c.1)) < 1.0), "{model}: no post at {c:?}");
            }
            // A closed fence has as many posts as bays and gates.
            assert_eq!(w.posts.len(), w.bays + 1, "{model}");
            assert!(w.plates.iter().all(|q| q.length_mm() <= p.spacing_mm && q.height_mm() > 0.0), "{model}");
            assert!(w.plates.iter().all(|q| q.low_mm[0] >= 0.0 && q.high_mm[0] <= p.height_mm + 1e-6), "{model}");
            let q = p.quantities();
            let count = |item: &str| q.iter().filter(|l| l.item == item).filter_map(|l| l.count).sum::<usize>();
            assert_eq!(count(p.post.label()), w.posts.len(), "{model}");
            assert_eq!(count("Wicket"), 1, "{model}");
            for (part, in_gate, item) in [
                (FencePart::Slat, Some(GatePart::Slat), "Horizontal slat"),
                (FencePart::Board, Some(GatePart::Board), "Vertical board"),
                (FencePart::PrivacySlat, None, "Privacy slat"),
                (FencePart::Rail, None, "Rail of the boards"),
            ] {
                let of_gate = w.gates.iter().flat_map(|g| &g.pieces).filter(|l| Some(l.part) == in_gate).count();
                assert_eq!(count(item), w.plates.iter().filter(|l| l.part == part).count() + of_gate, "{model}: {item}");
            }
            assert_eq!(FenceParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
        }
    }

    /// On a slope a raked fence follows the ground and a stepped one stays level in each bay, never under the ground; posts stand on it.
    #[test]
    fn a_fence_on_a_slope_follows_it_or_goes_in_steps() {
        let mut p = fence("aluminium", &[(0.0, 0.0), (8000.0, 0.0)]);
        p.set_rise(1000.0);
        for slope in [FenceSlope::Raked, FenceSlope::Stepped] {
            p.slope = slope;
            let w = p.build();
            for q in &w.plates {
                let level = (q.low_mm[0] - q.low_mm[1]).abs() < 1e-6;
                assert_eq!(level, slope == FenceSlope::Stepped);
                assert!(q.low_mm[0] >= p.ground_at(q.a.x) - 1e-6 && q.low_mm[1] >= p.ground_at(q.b.x) - 1e-6);
            }
            assert!(w.posts.iter().all(|q| (q.foot_mm - p.ground_at(q.at.x)).abs() < 1e-6));
        }
        assert!((p.rise_mm() - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn slats_share_their_room_without_overlap() {
        for (room, wide, gap) in [(1750.0, 150.0, 0.0), (1750.0, 100.0, 30.0), (90.0, 100.0, 30.0), (205.0, 100.0, 1.0)] {
            let all = shares(room, wide, gap);
            assert!(!all.is_empty() && all[0].0 == 0.0 && all.iter().all(|s| s.1 <= room + 1e-6 && s.1 > s.0), "{all:?}");
            assert!(all.windows(2).all(|s| s[1].0 >= s[0].1 - 1e-6), "{all:?}");
            assert!(all.len() < 2 || (all[all.len() - 1].1 - room).abs() < 1e-6, "{all:?}");
        }
    }

    #[test]
    fn gates_stand_on_one_side_and_hostile_fences_are_refused() {
        let good = fence("panel", &[(0.0, 0.0), (5000.0, 0.0), (5000.0, 5000.0)]);
        let gate = |at: f64, width: f64| gate(at, width, GateOpening::Double);
        let with = |gates: Vec<FenceGate>| FenceParams { gates, ..good.clone() }.validate();
        assert!(with(vec![gate(500.0, 3000.0), gate(6000.0, 3000.0)]).is_ok());
        assert!(with(vec![gate(3500.0, 3000.0)]).is_err(), "across the corner");
        assert!(with(vec![gate(500.0, 3000.0), gate(2000.0, 1000.0)]).is_err(), "one in the other");
        // They may share a post, never stand in each other's way, whichever was there first.
        let wide = |at: f64| {
            let g = gate(at, 1000.0);
            FenceGate { own_look: true, spec: GateSpec { pier: GatePier::Render, pier_mm: Some(400.0), ..g.spec }, ..g }
        };
        let post = good.post_mm;
        for (a, b, fits) in [
            (gate(1000.0, 1000.0), gate(2000.0 + post, 1000.0), true),
            (gate(1000.0, 1000.0), gate(2000.0, 1000.0), false),
            (gate(1000.0, 1000.0), wide(1900.0), false),
            (gate(1000.0, 1000.0), wide(2000.0 + post), false),
            (gate(1000.0, 1000.0), wide(2400.0), true),
        ] {
            for both in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone()]] {
                assert_eq!(with(both.clone()).is_ok(), fits, "{both:?}");
            }
        }
        // One that was saved with two gates too near stays a fence.
        let near = FenceParams { gates: vec![gate(1000.0, 1000.0), gate(2000.0, 1000.0)], ..good.clone() };
        assert!(FenceParams::from_xdata(&near.to_xdata().unwrap()).is_some());
        assert!(with(vec![gate(f64::NAN, 3000.0)]).is_err() && with(vec![gate(0.0, 1e9)]).is_err());
        for bad in [f64::NAN, f64::INFINITY, -1.0, 1e12] {
            for set in [
                |p: &mut FenceParams, v: f64| p.height_mm = v,
                |p: &mut FenceParams, v: f64| p.spacing_mm = v,
                |p: &mut FenceParams, v: f64| p.slat_mm = v,
                |p: &mut FenceParams, v: f64| p.gap_mm = v,
                |p: &mut FenceParams, v: f64| p.post_mm = v,
                |p: &mut FenceParams, v: f64| p.mesh_mm = v,
            ] {
                let mut p = good.clone();
                set(&mut p, bad);
                assert!(p.validate().is_err());
            }
        }
        assert!(fence("privacy", &[(0.0, 0.0), (1.0e8, 0.0)]).validate().is_err(), "too many pieces");
        assert!(FenceParams { ground_mm: vec![0.0], ..good.clone() }.validate().is_err());
    }
}
