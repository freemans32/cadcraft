//! A gate across a way through: hinged, sliding or folding leaves, what fills them, the shape of their top, the piers and the motor. It stands alone
//! ([`GateParams`], a block reference like the other plan objects) or in a fence ([`super::FenceGate`]); both are built by [`GateSpec`], whose pieces the
//! plan, the takeoff, the building's file, the picture of the tool and the 3D view read.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_8};

use cadcraft_geom::{PolyVertex, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::fence::{FENCE_LAYER, FenceMaterial, shares};
use super::metalwork::{add_quantities, choices};
use super::part::{line, poly};
use super::slab::{block_to_world, world_to_block};
use super::{HvacPiece, HvacUnits, WorkQuantity, check_label_height, check_name, hex_colour, invalid, label, v3, xdata};
use crate::{EntityKind, LwPolyline, RawTag, Result};

/// The registered application name and format of a gate's data.
pub const GATE_APP: &str = "CADCRAFT_GATE";
const GATE_FORMAT: &str = "GATE1";
/// The object its parts are listed under in the takeoff.
const OBJECT: &str = "Entrance Gate";
/// The bars of the frame of a leaf: seen from the front, and across, mm.
const FRAME_MM: f64 = 50.0;
const FRAME_DEEP_MM: f64 = 40.0;
/// What is left between a leaf and its post or the next leaf, mm.
const PLAY_MM: f64 = 15.0;
/// The widest gate of one leaf that is a wicket, mm.
const WICKET_MM: f64 = 1500.0;
/// The small leaf of an unequal pair, mm.
const SMALL_LEAF_MM: f64 = 1000.0;
/// The part of its width a cantilever leaf goes on behind the post, to balance it.
const TAIL: f64 = 0.4;
/// The part of the height a half-open gate is solid to, and that of the piers over that of the gate.
const HALF: f64 = 0.45;
const PIER_OVER: f64 = 1.12;
/// The widest step of a curved top, mm.
const CURVE_STEP_MM: f64 = 100.0;
/// A point over the top: its height and its width; the spacing of the points over what has no bars, mm.
const POINT_MM: [f64; 2] = [110.0, 44.0];
const POINT_PITCH_MM: f64 = 125.0;

choices! {
    /// How a gate opens.
    GateOpening {
        Swing = "swing", "Swing gate, one leaf";
        Double = "double", "Swing gate, two leaves";
        Unequal = "unequal", "Swing gate, two unequal leaves";
        Sliding = "sliding", "Sliding gate on a rail";
        Cantilever = "cantilever", "Cantilever sliding gate";
        Folding = "folding", "Folding gate, four leaves";
    }
}

choices! {
    /// What fills the leaves.
    GateInfill {
        Slats = "slats", "Horizontal slats";
        Uprights = "uprights", "Vertical slats";
        Bars = "bars", "Bars";
        Boards = "boards", "Vertical boards";
        Solid = "solid", "Solid panel";
        Half = "half", "Solid below, bars above";
        Sheet = "sheet", "Perforated sheet";
        Mesh = "mesh", "Wire mesh";
        Trellis = "trellis", "Trellis";
    }
}

choices! {
    /// The shape of the top of the leaves, over the whole way.
    GateTop {
        Flat = "flat", "Flat top";
        Arched = "arched", "Arched top";
        Hollow = "hollow", "Hollow top";
        Slanted = "slanted", "Slanted top";
    }
}

choices! {
    /// What the leaves hang on.
    GatePier {
        None = "none", "No posts";
        Metal = "metal", "Metal posts";
        Wood = "wood", "Wooden posts";
        Render = "render", "Rendered piers";
        Stone = "stone", "Stone piers";
    }
}

choices! {
    /// What moves the leaves.
    GateMotor {
        None = "none", "No motor";
        Arm = "arm", "Arm motor";
        Underground = "underground", "Underground motor";
        Rack = "rack", "Rack motor";
    }
}

/// The models ready to draw: their word and their name.
pub const GATE_MODELS: [(&str, &str); 9] = [
    ("slidingslats", "Sliding, slats"),
    ("swingslats", "Two leaves, slats"),
    ("bars", "Bars and points"),
    ("half", "Half open, hollow top"),
    ("boards", "Wooden gate, boards"),
    ("sheet", "Cantilever, perforated sheet"),
    ("site", "Site gate, mesh"),
    ("wicket", "Wicket"),
    ("folding", "Folding, industrial"),
];

/// What a gate is: its way through, its leaves, its piers and its motor. `hinge_end` and `flip` are those of a way that runs from its start to its end:
/// its leaves open on its left unless `flip`, and one leaf hangs (or slides to) the start unless `hinge_end`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GateSpec {
    pub kind: GateOpening,
    /// The way through between the posts, the height of the leaves over the ground at the posts, and what is left under them, mm.
    pub width_mm: f64,
    pub height_mm: f64,
    pub clear_mm: f64,
    pub flip: bool,
    pub hinge_end: bool,
    pub infill: GateInfill,
    /// The width of a slat, a board or a bar, what is left between two (the opening of a mesh) and how thick they are, mm; `None`: as is usual.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slat_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thick_mm: Option<f64>,
    pub top: GateTop,
    pub points: bool,
    pub material: FenceMaterial,
    /// The colour of the leaves and of the piers, "#rrggbb".
    pub colour: String,
    pub pier: GatePier,
    /// The side of a pier, mm; `None`: as is usual.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pier_mm: Option<f64>,
    pub pier_colour: String,
    pub cap: bool,
    pub motor: GateMotor,
    /// How far it is drawn open, 0 to 100.
    pub open_pct: f64,
}

impl Default for GateSpec {
    fn default() -> GateSpec {
        GateSpec {
            kind: GateOpening::Double,
            width_mm: 3500.0,
            height_mm: 1600.0,
            clear_mm: 50.0,
            flip: false,
            hinge_end: false,
            infill: GateInfill::Slats,
            slat_mm: None,
            gap_mm: None,
            thick_mm: None,
            top: GateTop::Flat,
            points: false,
            material: FenceMaterial::Aluminium,
            colour: "#383e42".into(),
            pier: GatePier::Render,
            pier_mm: None,
            pier_colour: "#d9d0c0".into(),
            cap: true,
            motor: GateMotor::None,
            open_pct: 35.0,
        }
    }
}

/// What a piece of a gate is: those of the leaves first, flat ([`GatePiece`]), then the blocks ([`GateBox`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatePart {
    Frame,
    Slat,
    Upright,
    Bar,
    Board,
    Lath,
    Solid,
    /// A sheet full of holes, a wire mesh: one piece as large as what they fill.
    Sheet,
    Mesh,
    /// A point over the top.
    Point,
    Pier,
    Cap,
    Rail,
    Roller,
    Carriage,
    Guide,
    Receiver,
    Stop,
    Hinge,
    Lock,
    Motor,
    Rack,
    Photocell,
    Light,
}

/// A flat piece of a leaf, upright: its lower edge from one end to the other, then its upper edge back, as many points on each (so `outline[i]` stands
/// under `outline[len - 1 - i]`, and the strips between two such pairs are convex). Its thickness is half on each side.
#[derive(Clone, Debug, PartialEq)]
pub struct GatePiece {
    pub part: GatePart,
    pub leaf: usize,
    pub outline: Vec<Vec3>,
    pub thick_mm: f64,
}

/// A block: its middle in plan, the way its length runs, its length, its depth, its foot and its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateBox {
    pub part: GatePart,
    pub at: Vec2,
    pub dir: Vec2,
    pub long_mm: f64,
    pub deep_mm: f64,
    pub low_mm: f64,
    pub high_mm: f64,
}

/// Every piece of a gate, millimetres: the way runs along +x from the origin, +y is on its left, the ground at 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GateBuilt {
    pub pieces: Vec<GatePiece>,
    pub boxes: Vec<GateBox>,
    /// The number of leaves.
    pub leaves: usize,
}

impl GateBuilt {
    /// The same with its way starting at `at` toward `dir`, its ground at `lift`.
    pub(super) fn moved(mut self, at: Vec2, dir: Vec2, lift: f64) -> GateBuilt {
        let put = |v: Vec2| at + dir * v.x + dir.perp() * v.y;
        for p in self.pieces.iter_mut().flat_map(|p| p.outline.iter_mut()) {
            *p = put(p.xy()).to3(p.z + lift);
        }
        for b in &mut self.boxes {
            b.at = put(b.at);
            b.dir = dir * b.dir.x + dir.perp() * b.dir.y;
            b.low_mm += lift;
            b.high_mm += lift;
        }
        self
    }
}

impl GatePiece {
    /// Its size along the leaf and up, mm.
    pub fn size_mm(&self) -> [f64; 2] {
        let n = self.outline.len() / 2;
        let along = self.outline.first().zip(self.outline.get(n.saturating_sub(1))).map_or(0.0, |(a, b)| a.xy().dist(b.xy()));
        let (low, high) = self.outline.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.z), h.max(p.z)));
        [along, (high - low).max(0.0)]
    }
    pub fn area_m2(&self) -> f64 {
        let n = self.outline.len();
        let o = &self.outline;
        (1..n / 2).map(|i| (o[n - i].z - o[i - 1].z + o[n - 1 - i].z - o[i].z) / 2.0 * o[i].xy().dist(o[i - 1].xy())).sum::<f64>() / 1.0e6
    }
    /// The length of a narrow piece: its longer way, along its slope when it has one.
    fn run_mm(&self) -> f64 {
        let [along, up] = self.size_mm();
        let n = self.outline.len() / 2;
        let edge: f64 = self.outline[..n].windows(2).map(|w| (w[1] - w[0]).len()).sum();
        if along < up && along < 2.0 * FRAME_MM { up } else { edge }
    }
}

/// A leaf: the point it starts from and the way it runs, where that is across the way through when shut, its width, and what goes on behind its start.
#[derive(Clone, Copy, Debug)]
struct Leaf {
    at: Vec2,
    dir: Vec2,
    from: f64,
    side: f64,
    width: f64,
    tail: f64,
}

/// The widths, the gaps and the thickness usual for an infill, mm.
fn usual(infill: GateInfill) -> (f64, f64, f64) {
    match infill {
        GateInfill::Slats | GateInfill::Uprights => (100.0, 20.0, 20.0),
        GateInfill::Bars | GateInfill::Half => (28.0, 97.0, 28.0),
        GateInfill::Boards => (125.0, 0.0, 22.0),
        GateInfill::Solid => (100.0, 20.0, 20.0),
        GateInfill::Sheet => (100.0, 20.0, 3.0),
        GateInfill::Mesh => (100.0, 100.0, 5.0),
        GateInfill::Trellis => (40.0, 60.0, 20.0),
    }
}

/// Shares `room` between pieces `wide` mm wide with the same gap between two and at both ends, `gap` at most.
fn spaced(room: f64, wide: f64, gap: f64) -> Vec<(f64, f64)> {
    if gap <= 0.0 {
        return shares(room, wide, 0.0);
    }
    let n = ((room - gap) / (wide + gap) - 1e-6).ceil().max(1.0);
    let n = if n * wide > room { (room / wide).floor() } else { n };
    let left = (room - n * wide) / (n + 1.0);
    (0..n as usize).map(|k| left + (wide + left) * k as f64).map(|a| (a, a + wide)).collect()
}

impl GateSpec {
    /// One of [`GATE_MODELS`], `None` for another word.
    pub fn model(model: &str) -> Option<GateSpec> {
        let steel = |colour: &str| GateSpec { material: FenceMaterial::Steel, colour: colour.into(), ..Default::default() };
        let metal = |s: GateSpec| GateSpec { pier: GatePier::Metal, pier_colour: s.colour.clone(), ..s };
        Some(match model {
            "slidingslats" => GateSpec { kind: GateOpening::Sliding, motor: GateMotor::Rack, ..Default::default() },
            "swingslats" => GateSpec { motor: GateMotor::Arm, ..Default::default() },
            "bars" => GateSpec {
                infill: GateInfill::Bars,
                top: GateTop::Arched,
                points: true,
                pier: GatePier::Stone,
                pier_colour: "#b9ab94".into(),
                ..steel("#23282b")
            },
            "half" => GateSpec { infill: GateInfill::Half, top: GateTop::Hollow, colour: "#2f4a3a".into(), ..Default::default() },
            "boards" => GateSpec {
                infill: GateInfill::Boards,
                material: FenceMaterial::Wood,
                colour: "#9a6a3c".into(),
                pier: GatePier::Wood,
                pier_colour: "#7a5230".into(),
                ..Default::default()
            },
            "sheet" => metal(GateSpec {
                kind: GateOpening::Cantilever,
                width_mm: 5000.0,
                infill: GateInfill::Sheet,
                motor: GateMotor::Rack,
                ..steel("#383e42")
            }),
            "site" => metal(GateSpec { width_mm: 4000.0, height_mm: 2000.0, infill: GateInfill::Mesh, cap: false, ..steel("#3f6b4f") }),
            "wicket" => GateSpec { kind: GateOpening::Swing, width_mm: 1000.0, ..Default::default() },
            "folding" => {
                metal(GateSpec { kind: GateOpening::Folding, width_mm: 6000.0, height_mm: 2000.0, infill: GateInfill::Uprights, ..steel("#383e42") })
            }
            _ => return None,
        })
    }

    /// Makes it one of [`GATE_MODELS`]: the side it opens on, its hinges and how far it is drawn open stay.
    pub fn set_model(&mut self, model: &str) -> bool {
        let Some(m) = GateSpec::model(model) else { return false };
        *self = GateSpec { flip: self.flip, hinge_end: self.hinge_end, open_pct: self.open_pct, ..m };
        true
    }

    /// The width of a gate of a kind nobody gave one, mm.
    pub fn usual_width(kind: GateOpening) -> f64 {
        match kind {
            GateOpening::Swing => 1000.0,
            GateOpening::Double | GateOpening::Unequal => 3000.0,
            GateOpening::Sliding | GateOpening::Cantilever => 3500.0,
            GateOpening::Folding => 6000.0,
        }
    }

    /// The motors that move a gate of this kind: their words and their names.
    pub fn motors(&self) -> &'static [(&'static str, &'static str)] {
        const HINGED: &[(&str, &str)] = &[("none", "No motor"), ("arm", "Arm motor"), ("underground", "Underground motor")];
        const SLIDING: &[(&str, &str)] = &[("none", "No motor"), ("rack", "Rack motor")];
        match self.kind {
            GateOpening::Folding => &HINGED[..1],
            _ if self.slides() => SLIDING,
            _ => HINGED,
        }
    }

    /// Takes away a motor that cannot move it.
    pub fn settle(&mut self) {
        if !self.motors().iter().any(|m| m.0 == self.motor.id()) {
            self.motor = GateMotor::None;
        }
    }

    pub fn slides(&self) -> bool {
        matches!(self.kind, GateOpening::Sliding | GateOpening::Cantilever)
    }

    /// The side of its piers, mm; 0 without any.
    pub fn pier_side(&self) -> f64 {
        let usual = match self.pier {
            GatePier::None => return 0.0,
            GatePier::Metal => 120.0,
            GatePier::Wood => 150.0,
            GatePier::Render => 350.0,
            GatePier::Stone => 400.0,
        };
        self.pier_mm.unwrap_or(usual)
    }

    /// The width of a slat, a board or a bar, the gap between two and their thickness, mm.
    pub fn slat(&self) -> (f64, f64, f64) {
        let (w, g, t) = usual(self.infill);
        (self.slat_mm.unwrap_or(w), self.gap_mm.unwrap_or(g), self.thick_mm.unwrap_or(t))
    }

    /// The room a sliding gate takes along the fence on the side it goes to, its post included, mm.
    pub fn room_mm(&self, pier_mm: f64) -> Option<f64> {
        self.slides().then(|| self.width_mm * if self.kind == GateOpening::Cantilever { 1.0 + TAIL } else { 1.0 } + pier_mm)
    }

    /// The top of the leaves `x` mm across the way.
    fn top_at(&self, x: f64) -> f64 {
        let (h, t) = (self.height_mm, (x / self.width_mm).clamp(0.0, 1.0));
        let bow = (std::f64::consts::PI * t).sin();
        match self.top {
            GateTop::Flat => h,
            GateTop::Arched => h * (1.0 + 0.16 * bow),
            GateTop::Hollow => h * (1.0 - 0.2 * bow),
            GateTop::Slanted => h * (1.0 - 0.3 * if self.hinge_end { 1.0 - t } else { t }),
        }
    }

    pub fn validate(&self) -> Result<()> {
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        let within = |v: Option<f64>, lo: f64, hi: f64| v.is_none_or(|v| ok(v, lo, hi));
        if !ok(self.width_mm, 500.0, 15_000.0) {
            return Err(invalid("A gate is 500 to 15000 mm wide."));
        }
        if !(ok(self.height_mm, 300.0, 6000.0) && ok(self.clear_mm, 0.0, 500.0)) {
            return Err(invalid("A gate is 300 to 6000 mm high, 0 to 500 mm over the ground."));
        }
        let lowest = [0.0, 0.5, 1.0].map(|t| self.top_at(t * self.width_mm)).into_iter().fold(f64::MAX, f64::min);
        if lowest - self.clear_mm < 4.0 * FRAME_MM {
            return Err(invalid("The gate is too low for the shape of its top."));
        }
        if !(within(self.slat_mm, 5.0, 1000.0) && within(self.gap_mm, 0.0, 1000.0) && within(self.thick_mm, 1.0, 200.0)) {
            return Err(invalid("The slats of a gate are 5 to 1000 mm wide and 1 to 200 mm thick, with 0 to 1000 mm between two."));
        }
        if self.infill == GateInfill::Mesh && self.slat().1 < 10.0 {
            return Err(invalid("The mesh of a gate is 10 mm wide at least."));
        }
        if !within(self.pier_mm, 20.0, 1500.0) {
            return Err(invalid("The posts of a gate are 20 to 1500 mm wide."));
        }
        if self.leaves(0.0, 0.0).iter().any(|l| l.width < 2.0 * PLAY_MM + 3.0 * FRAME_MM) {
            return Err(invalid("The leaves of the gate are too narrow for their frame."));
        }
        if !ok(self.open_pct, 0.0, 100.0) {
            return Err(invalid("A gate is drawn 0 to 100 % open."));
        }
        if [&self.colour, &self.pier_colour].into_iter().any(|c| hex_colour(c).as_ref() != Some(c)) {
            return Err(invalid("The colours of a gate are written \"#rrggbb\"."));
        }
        if !self.motors().iter().any(|m| m.0 == self.motor.id()) {
            return Err(invalid("That motor does not move a gate of this kind."));
        }
        Ok(())
    }

    /// The colour of a piece, "#rrggbb".
    pub fn colour_of(&self, part: GatePart) -> &str {
        match part {
            GatePart::Pier => &self.pier_colour,
            GatePart::Cap if matches!(self.pier, GatePier::Render | GatePier::Stone) => "#8d8a83",
            GatePart::Cap => &self.pier_colour,
            GatePart::Motor | GatePart::Photocell => "#e8e8e6",
            GatePart::Light => "#f0a030",
            GatePart::Rail | GatePart::Roller | GatePart::Carriage | GatePart::Hinge | GatePart::Lock | GatePart::Stop | GatePart::Rack => "#5a5d60",
            _ => &self.colour,
        }
    }

    /// 1 when it opens on the left of its way, -1 on the right.
    fn hand(&self) -> f64 {
        if self.flip { -1.0 } else { 1.0 }
    }

    /// The leaves `open` of the way open (0 to 1), between posts `pier` mm deep.
    fn leaves(&self, open: f64, pier: f64) -> Vec<Leaf> {
        let (w, hand) = (self.width_mm, self.hand());
        let (from, side) = if self.hinge_end { (w, -1.0) } else { (0.0, 1.0) };
        if self.slides() {
            // It runs beside its posts.
            let at = Vec2::new(from - side * open * w, hand * (pier / 2.0 + FRAME_DEEP_MM + 20.0));
            let tail = if self.kind == GateOpening::Cantilever { TAIL * w } else { 0.0 };
            return vec![Leaf { at, dir: Vec2::new(side, 0.0), from, side, width: w, tail }];
        }
        let (s, c) = (open * FRAC_PI_2).sin_cos();
        let hung =
            |from: f64, side: f64, width: f64| Leaf { at: Vec2::new(from, 0.0), dir: Vec2::new(side * c, hand * s), from, side, width, tail: 0.0 };
        match self.kind {
            GateOpening::Double => vec![hung(0.0, 1.0, w / 2.0), hung(w, -1.0, w / 2.0)],
            GateOpening::Unequal => {
                let small = SMALL_LEAF_MM.min(w / 2.0);
                let first = if self.hinge_end { w - small } else { small };
                vec![hung(0.0, 1.0, first), hung(w, -1.0, w - first)]
            }
            GateOpening::Folding => {
                // Folded flat enough to leave the way, never quite: the two leaves of a side stay apart.
                let (s, c) = (open * 1.45).sin_cos();
                let q = w / 4.0;
                let pair = |from: f64, side: f64| {
                    let first = Leaf { at: Vec2::new(from, 0.0), dir: Vec2::new(side * c, hand * s), from, side, width: q, tail: 0.0 };
                    [first, Leaf { at: first.at + first.dir * q, dir: Vec2::new(side * c, -hand * s), from: from + side * q, ..first }]
                };
                [pair(0.0, 1.0), pair(w, -1.0)].concat()
            }
            _ => vec![hung(from, side, w)],
        }
    }

    /// Every piece of a gate that stands alone, `open` of the way open (0 to 1).
    pub fn build_open(&self, open: f64) -> GateBuilt {
        self.build_between(open, self.pier_side())
    }

    /// Every piece as it is drawn, between posts `pier` mm wide; its own piers are there when it has some.
    pub(super) fn build_between(&self, open: f64, pier: f64) -> GateBuilt {
        let leaves = self.leaves(open.clamp(0.0, 1.0), pier);
        let mut out = GateBuilt { leaves: leaves.len(), ..Default::default() };
        if self.pier != GatePier::None {
            let top = self.height_mm * PIER_OVER;
            for x in [-pier / 2.0, self.width_mm + pier / 2.0] {
                let post = GateBox {
                    part: GatePart::Pier,
                    at: Vec2::new(x, 0.0),
                    dir: Vec2::new(1.0, 0.0),
                    long_mm: pier,
                    deep_mm: pier,
                    low_mm: 0.0,
                    high_mm: top,
                };
                out.boxes.push(post);
                if self.cap {
                    let wide = pier + if pier > 200.0 { 80.0 } else { 20.0 };
                    out.boxes.push(GateBox { part: GatePart::Cap, long_mm: wide, deep_mm: wide, low_mm: top, high_mm: top + 50.0, ..post });
                }
            }
        }
        for (k, l) in leaves.iter().enumerate() {
            self.add_leaf(&mut out, k, l);
        }
        self.add_fittings(&mut out, &leaves, pier);
        self.add_motor(&mut out, &leaves, pier);
        out
    }

    /// The frame of leaf `k`, what fills it, and its points.
    fn add_leaf(&self, out: &mut GateBuilt, k: usize, l: &Leaf) {
        let top = |t: f64| self.top_at(l.from + l.side * t);
        let (low, a, b) = (self.clear_mm, PLAY_MM, l.width - PLAY_MM);
        let mut put = |part: GatePart, (t0, t1): (f64, f64), lo: &dyn Fn(f64) -> f64, hi: &dyn Fn(f64) -> f64, thick_mm: f64| {
            out.pieces.extend(strips(t0, t1, lo, hi, self.top == GateTop::Flat).into_iter().map(|s| GatePiece {
                part,
                leaf: k,
                outline: s.into_iter().map(|(t, z)| (l.at + l.dir * t).to3(z)).collect(),
                thick_mm,
            }));
        };
        let (c, d) = (a + FRAME_MM, b - FRAME_MM);
        let (sill, head) = (low + FRAME_MM, |t: f64| top(t) - FRAME_MM);
        put(GatePart::Frame, (a, c), &|_| low, &top, FRAME_DEEP_MM);
        put(GatePart::Frame, (d, b), &|_| low, &top, FRAME_DEEP_MM);
        put(GatePart::Frame, (c, d), &|_| low, &|_| sill, FRAME_DEEP_MM);
        put(GatePart::Frame, (c, d), &head, &top, FRAME_DEEP_MM);
        if l.tail > 0.0 {
            // The beam that balances it, and its brace.
            put(GatePart::Frame, (-l.tail, a), &|_| low, &|_| sill, FRAME_DEEP_MM);
            let rise = |t: f64| low + (top(a) - FRAME_MM - low) * (t + l.tail) / (a + l.tail);
            put(GatePart::Frame, (-l.tail, a), &rise, &|t| rise(t) + FRAME_MM, FRAME_DEEP_MM);
        }
        let (wide, gap, thick) = self.slat();
        let across = |gap: f64| spaced(d - c, wide, gap).into_iter().map(move |(x, y)| (c + x, c + y));
        let tall = (0..=8).map(|i| head(c + (d - c) * f64::from(i) / 8.0)).fold(0.0, f64::max) - sill;
        let mut posts: Vec<(f64, f64)> = Vec::new();
        match self.infill {
            GateInfill::Slats => {
                for (x, y) in spaced(tall, wide, gap) {
                    put(GatePart::Slat, (c, d), &|_| sill + x, &|t| (sill + y).min(head(t)), thick);
                }
            }
            GateInfill::Uprights | GateInfill::Bars | GateInfill::Boards => {
                let part = match self.infill {
                    GateInfill::Uprights => GatePart::Upright,
                    GateInfill::Bars => GatePart::Bar,
                    _ => GatePart::Board,
                };
                posts = across(gap).collect();
                for s in &posts {
                    put(part, *s, &|_| sill, &head, thick);
                }
            }
            GateInfill::Half => {
                let mid = (self.height_mm * HALF).max(sill + FRAME_MM);
                put(GatePart::Solid, (c, d), &|_| sill, &|t| mid.min(head(t)), thick);
                put(GatePart::Frame, (c, d), &|_| mid, &|t| (mid + FRAME_MM).min(head(t)), FRAME_DEEP_MM);
                posts = across(gap).collect();
                for s in &posts {
                    put(GatePart::Bar, *s, &|_| mid + FRAME_MM, &head, thick);
                }
            }
            GateInfill::Solid => put(GatePart::Solid, (c, d), &|_| sill, &head, thick),
            GateInfill::Sheet => put(GatePart::Sheet, (c, d), &|_| sill, &head, thick),
            GateInfill::Mesh => put(GatePart::Mesh, (c, d), &|_| sill, &head, thick),
            GateInfill::Trellis => {
                for (x, y) in spaced(tall, wide, gap) {
                    put(GatePart::Lath, (c, d), &|_| sill + x, &|t| (sill + y).min(head(t)), thick / 2.0);
                }
                for s in across(gap) {
                    put(GatePart::Lath, s, &|_| sill, &head, thick / 2.0);
                }
            }
        }
        if self.points {
            if posts.is_empty() {
                posts = spaced(b - a, 28.0, POINT_PITCH_MM - 28.0).into_iter().map(|(x, y)| (a + x, a + y)).collect();
            }
            for m in posts.iter().map(|(x, y)| (x + y) / 2.0) {
                let half = POINT_MM[1] / 2.0;
                let [p, q, r] = [(m - half, top(m)), (m, top(m)), (m + half, top(m))].map(|(t, z)| (l.at + l.dir * t).to3(z));
                let over = |v: Vec3, by: f64| Vec3::new(v.x, v.y, v.z + by);
                let outline = vec![p, q, r, over(r, 1.0), over(q, POINT_MM[0]), over(p, 1.0)];
                out.pieces.push(GatePiece { part: GatePart::Point, leaf: k, outline, thick_mm: 12.0 });
            }
        }
    }

    /// What carries and holds the leaves: hinges, lock, stops, rail, rollers, carriages and guides.
    fn add_fittings(&self, out: &mut GateBuilt, leaves: &[Leaf], pier: f64) {
        let (w, clear, x) = (self.width_mm, self.clear_mm, Vec2::new(1.0, 0.0));
        let mut put = |part: GatePart, at: Vec2, dir: Vec2, [long_mm, deep_mm]: [f64; 2], low_mm: f64, high_mm: f64| {
            out.boxes.push(GateBox { part, at, dir, long_mm, deep_mm, low_mm, high_mm });
        };
        // The lock is at the free end of the leaf that shuts last: the second of a pair has none.
        let last = if self.kind == GateOpening::Folding { 1 } else { 0 };
        if let Some(l) = leaves.get(last) {
            let (t, z) = (l.width - PLAY_MM - FRAME_MM - 60.0, (self.height_mm * 0.6).min(1000.0));
            put(GatePart::Lock, l.at + l.dir * t, l.dir, [130.0, 90.0], z, z + 30.0);
        }
        let foot = clear.max(30.0);
        if let (true, Some(l)) = (self.slides(), leaves.first()) {
            let (off, back) = (l.at.y, -l.side);
            let at = |s: f64| Vec2::new(l.from + back * s, off);
            let canti = self.kind == GateOpening::Cantilever;
            // Where it stops, shut and open.
            let far = if canti { w * (1.0 + TAIL) } else { w };
            for s in [-w - 30.0, far + 30.0] {
                put(GatePart::Stop, at(s), x, [60.0, 60.0], 0.0, foot + 100.0);
            }
            let post = pier / 2.0;
            put(GatePart::Guide, Vec2::new(l.from + back * post, off), x, [200.0, 120.0], self.top_at(l.from) - 60.0, self.top_at(l.from));
            if canti {
                for s in [pier + 150.0, (TAIL * w - 150.0).max(pier + 400.0)] {
                    put(GatePart::Carriage, at(s), x, [250.0, 120.0], 0.0, foot);
                }
                put(GatePart::Receiver, Vec2::new(l.from + l.side * (w + post), off), x, [120.0, 100.0], foot, foot + 200.0);
            } else {
                put(GatePart::Rail, Vec2::new(l.from, off), x, [2.0 * w, 40.0], 0.0, 15.0);
                for t in [0.12, 0.88] {
                    put(GatePart::Roller, l.at + l.dir * (w * t), x, [120.0, 30.0], 10.0, clear + 10.0);
                }
            }
            return;
        }
        for l in leaves {
            let high = self.top_at(l.from);
            for z in [clear + 150.0, high - 200.0] {
                put(GatePart::Hinge, l.at, l.dir, [40.0, 50.0], z, z + 50.0);
            }
        }
        // A stop holds each side open.
        for l in self.leaves(1.0, pier).iter().filter(|l| l.at.y == 0.0) {
            put(GatePart::Stop, l.at + l.dir * (l.width - 60.0), x, [60.0, 60.0], 0.0, foot);
        }
    }

    /// The motors and what they need: a rack, a pair of photocells, a flashing light.
    fn add_motor(&self, out: &mut GateBuilt, leaves: &[Leaf], pier: f64) {
        let (w, hand, x) = (self.width_mm, self.hand(), Vec2::new(1.0, 0.0));
        let mut put = |part: GatePart, at: Vec2, dir: Vec2, [long_mm, deep_mm]: [f64; 2], low_mm: f64, high_mm: f64| {
            out.boxes.push(GateBox { part, at, dir, long_mm, deep_mm, low_mm, high_mm });
        };
        match self.motor {
            GateMotor::None => return,
            GateMotor::Arm => {
                for l in leaves {
                    let (long, z) = (0.35 * l.width, self.height_mm * 0.4);
                    let out = l.dir.perp() * (l.side * hand * 80.0);
                    put(GatePart::Motor, l.at + l.dir * (long / 2.0 + 60.0) + out, l.dir, [long, 100.0], z, z + 90.0);
                }
            }
            GateMotor::Underground => {
                for l in leaves {
                    put(GatePart::Motor, l.at + Vec2::new(l.side * 130.0, 0.0), x, [300.0, 250.0], -200.0, 0.0);
                }
            }
            GateMotor::Rack => {
                if let Some(l) = leaves.first() {
                    let beside = l.at.y + hand * (FRAME_DEEP_MM / 2.0);
                    put(GatePart::Motor, Vec2::new(l.from - l.side * (pier + 190.0), beside + hand * 130.0), x, [280.0, 200.0], 0.0, 340.0);
                    let low = self.clear_mm + 10.0;
                    put(GatePart::Rack, l.at + l.dir * (w / 2.0) + Vec2::new(0.0, hand * 35.0), x, [w, 30.0], low, low + 30.0);
                }
            }
        }
        for s in [-25.0, w + 25.0] {
            put(GatePart::Photocell, Vec2::new(s, -hand * (pier / 2.0 + 25.0)), x, [50.0, 50.0], 500.0, 600.0);
        }
        let over = if self.pier == GatePier::None { self.height_mm } else { self.height_mm * PIER_OVER + 50.0 };
        let post = if self.hinge_end { w + pier / 2.0 } else { -pier / 2.0 };
        put(GatePart::Light, Vec2::new(post, 0.0), x, [80.0, 80.0], over, over + 110.0);
    }

    /// Every piece to buy, for posts `pier` mm wide. Each length is that of the piece in place: neither cuts nor joints are added.
    ///
    /// `counts` says whether its pier or its cap at its start (0) or at its end (1) is counted with it.
    pub(super) fn quantities_between(&self, pier: f64, down: [f64; 2], mut counts: impl FnMut(GatePart, usize) -> bool) -> Vec<WorkQuantity> {
        let mut w = self.build_between(0.0, pier);
        for (b, down) in w.boxes.iter_mut().filter(|b| b.part == GatePart::Pier).zip(down) {
            b.low_mm -= down;
        }
        w.boxes.retain(|b| !matches!(b.part, GatePart::Pier | GatePart::Cap) || counts(b.part, usize::from(b.at.x > 0.0)));
        let mut out = Vec::new();
        let mut add = |item: &str, detail: String, count: Option<usize>, length: Option<f64>, area_m2: Option<f64>| {
            let length_m = length.map(|v| v / 1000.0);
            add_quantities(&mut out, vec![WorkQuantity { count, length_m, area_m2, ..WorkQuantity::new(OBJECT, item, detail) }]);
        };
        let made = format!("{}, {}", self.material.label(), self.colour);
        let kind = if self.kind == GateOpening::Swing && self.width_mm <= WICKET_MM { "Wicket" } else { self.kind.label() };
        add(kind, format!("{made}, {:.0}x{:.0} mm", self.width_mm, self.height_mm), Some(1), None, None);
        let seen: f64 = self.leaf_area_m2();
        add("Leaves of a gate", self.infill.label().into(), Some(w.leaves), None, Some(seen));
        for p in &w.pieces {
            let ([along, up], thick) = (p.size_mm(), p.thick_mm);
            let section = |v: f64| format!("{made}, {v:.0}x{thick:.0} mm");
            match p.part {
                GatePart::Frame => {
                    add("Frame of a gate", format!("{FRAME_MM:.0}x{FRAME_DEEP_MM:.0} mm, {}", self.colour), None, Some(p.run_mm()), None)
                }
                GatePart::Slat => add("Horizontal slat", section(up), Some(1), Some(along), None),
                GatePart::Upright => add("Vertical slat", section(along), Some(1), Some(up), None),
                GatePart::Bar => add("Bar of a gate", section(along), Some(1), Some(up), None),
                GatePart::Board => add("Vertical board", section(along), Some(1), Some(up), None),
                GatePart::Lath => add("Trellis lath", section(along.min(up)), Some(1), Some(along.max(up)), None),
                GatePart::Solid => add("Solid panel", made.clone(), Some(1), None, Some(p.area_m2())),
                GatePart::Sheet => add("Perforated sheet", made.clone(), Some(1), None, Some(p.area_m2())),
                GatePart::Mesh => {
                    add("Mesh of a gate", format!("{0:.0}x{0:.0} mm, {1}", self.slat().1, self.colour), Some(1), None, Some(p.area_m2()))
                }
                GatePart::Point => add("Point of a gate", self.colour.clone(), Some(1), None, None),
                _ => {}
            }
        }
        for b in &w.boxes {
            let (item, detail, long) = match b.part {
                GatePart::Pier => {
                    (self.pier.label(), format!("{:.0}x{:.0} mm, {}", b.long_mm, b.deep_mm, self.pier_colour), Some(b.high_mm - b.low_mm))
                }
                GatePart::Cap => ("Post cap", format!("{:.0}x{:.0} mm", b.long_mm, b.deep_mm), None),
                GatePart::Rail => ("Ground rail", String::new(), Some(b.long_mm)),
                GatePart::Roller => ("Roller of a gate", String::new(), None),
                GatePart::Carriage => ("Cantilever carriage", String::new(), None),
                GatePart::Guide => ("Top guide", String::new(), None),
                GatePart::Receiver => ("Receiver of a gate", String::new(), None),
                GatePart::Stop => ("Stop of a gate", String::new(), None),
                GatePart::Hinge => ("Hinge of a gate", String::new(), None),
                GatePart::Lock => ("Lock and handle", String::new(), None),
                GatePart::Motor => (self.motor.label(), String::new(), None),
                GatePart::Rack => ("Rack of a gate", String::new(), Some(b.long_mm)),
                GatePart::Photocell => ("Photocell", String::new(), None),
                GatePart::Light => ("Flashing light", String::new(), None),
                _ => continue,
            };
            add(item, detail, Some(1), long, None);
        }
        out
    }

    /// The area of the leaves seen from the front, m².
    fn leaf_area_m2(&self) -> f64 {
        let n = 64;
        let step = self.width_mm / f64::from(n);
        (0..n).map(|k| (self.top_at((f64::from(k) + 0.5) * step) - self.clear_mm) * step).sum::<f64>() / 1.0e6
    }

    /// The plan of a gate between posts `pier` mm wide, its way starting at `at` toward `dir` (mm), `mm` to a drawing unit: its piers, its leaves where they
    /// are drawn open, the way they go, its motors.
    pub(super) fn plan(&self, pier: f64, (at, dir): (Vec2, Vec2), mm: f64) -> Vec<HvacPiece> {
        let world = |v: Vec2| at + dir * v.x + dir.perp() * v.y;
        let to = |v: Vec2| (world(v).x / mm, world(v).y / mm);
        let mut pieces = Vec::new();
        let mut put = |kind: EntityKind| pieces.push(HvacPiece { layer: FENCE_LAYER, kind });
        let open = self.open_pct / 100.0;
        let band = |mid: Vec2, dir: Vec2, long: f64, deep: f64| {
            let (x, y) = (dir * (long / 2.0), dir.perp() * (deep / 2.0));
            [mid - x - y, mid + x - y, mid + x + y, mid - x + y].map(to)
        };
        for b in self.build_between(open, pier).boxes {
            let ring = band(b.at, b.dir, b.long_mm, b.deep_mm);
            match b.part {
                GatePart::Pier => {
                    put(poly(&ring, true));
                    put(EntityKind::Hatch(super::structure::solid_hatch(&ring)));
                }
                GatePart::Motor => put(poly(&ring, true)),
                _ => {}
            }
        }
        let leaves = self.leaves(open, pier);
        for l in &leaves {
            put(poly(&band(l.at + l.dir * ((l.width - l.tail) / 2.0), l.dir, l.width + l.tail, FRAME_DEEP_MM), true));
        }
        if let (true, Some(l)) = (self.slides(), leaves.first()) {
            // Beside the leaf, all the way it goes.
            let y = l.at.y + self.hand() * (FRAME_DEEP_MM + 40.0);
            put(line(to(Vec2::new(l.from + l.side * self.width_mm, y)), to(Vec2::new(l.from - l.side * (self.width_mm + l.tail), y))));
            return pieces;
        }
        if self.kind == GateOpening::Folding {
            return pieces;
        }
        for (shut, wide) in self.leaves(0.0, pier).iter().zip(self.leaves(1.0, pier)) {
            let (a, b) = (shut.at + shut.dir * shut.width, wide.at + wide.dir * wide.width);
            let turn = FRAC_PI_8.tan() * (shut.dir.cross(wide.dir)).signum();
            let vertex = |v: Vec2, bulge: f64| PolyVertex { p: world(v) / mm, bulge, start_width: 0.0, end_width: 0.0 };
            let vertices = vec![vertex(a, turn), vertex(b, 0.0)];
            put(EntityKind::LwPolyline(LwPolyline { vertices, closed: false, const_width: 0.0, elevation: 0.0, plinegen: false }));
        }
        pieces
    }
}

/// What is between `lo` and `hi` from `t0` to `t1`, each part as its lower edge then its upper edge back; nothing where `hi` is not over `lo`.
fn strips(t0: f64, t1: f64, lo: &dyn Fn(f64) -> f64, hi: &dyn Fn(f64) -> f64, straight: bool) -> Vec<Vec<(f64, f64)>> {
    const LEAST: f64 = 0.5;
    if t1 - t0 < 1.0 {
        return Vec::new();
    }
    let n = if straight { 1.0 } else { ((t1 - t0) / CURVE_STEP_MM).ceil() };
    let room = |t: f64| hi(t) - lo(t) - LEAST;
    let mut runs: Vec<Vec<f64>> = vec![Vec::new()];
    let mut before: Option<f64> = None;
    for t in (0..=n as usize).map(|k| t0 + (t1 - t0) * k as f64 / n) {
        let now = room(t) >= 0.0;
        if let Some(p) = before.filter(|p| (room(*p) >= 0.0) != now) {
            // Where the two meet, as if they were straight from one step to the next.
            let (a, b) = (room(p), room(t));
            let cross = p + (t - p) * a / (a - b);
            if now {
                runs.push(vec![cross]);
            } else if let Some(r) = runs.last_mut() {
                r.push(cross);
            }
        }
        if let (true, Some(r)) = (now, runs.last_mut()) {
            r.push(t);
        }
        before = Some(t);
    }
    let long = |r: &Vec<f64>| r.len() > 1 && r[r.len() - 1] - r[0] > 1.0;
    runs.iter()
        .filter(|r| long(r))
        .map(|r| {
            let low = r.iter().map(|t| (*t, lo(*t)));
            low.chain(r.iter().rev().map(|t| (*t, hi(*t).max(lo(*t) + LEAST)))).collect()
        })
        .collect()
}

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

/// A gate that stands alone. The origin of its block is the start of its way, which runs along +x.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GateParams {
    pub name: String,
    pub spec: GateSpec,
    /// The ground it stands on, mm.
    #[serde(default)]
    pub elevation_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

impl GateParams {
    pub fn new(name: &str, spec: GateSpec, units: HvacUnits) -> GateParams {
        GateParams { name: name.trim().to_string(), spec, elevation_mm: 0.0, show_label: true, label_height_mm: default_label_mm(), units }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("gate", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("A gate's elevation is not a usable number."));
        }
        self.spec.validate()
    }

    /// Every piece as it is drawn, mm, in the axes of its block; heights count its elevation.
    pub fn build(&self) -> GateBuilt {
        self.spec.build_open(self.spec.open_pct / 100.0).moved(Vec2::ZERO, Vec2::new(1.0, 0.0), self.elevation_mm)
    }

    pub fn quantities(&self) -> Vec<WorkQuantity> {
        self.spec.quantities_between(self.spec.pier_side(), [0.0; 2], |_, _| true)
    }

    pub fn label_text(&self) -> String {
        format!("{} {:.2} x {:.2} m", self.name, self.spec.width_mm / 1000.0, self.spec.height_mm / 1000.0)
    }

    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let (s, mm) = (&self.spec, self.units.mm_per_unit);
        let mut pieces = s.plan(s.pier_side(), (Vec2::ZERO, Vec2::new(1.0, 0.0)), mm);
        if self.show_label {
            // On the side it does not open to.
            let h = self.units.to_units(self.label_height_mm);
            let at = Vec2::new(s.width_mm / 2.0 / mm, -s.hand() * (s.pier_side().max(100.0) / 2.0 / mm + 1.2 * h));
            pieces.push(HvacPiece { layer: FENCE_LAYER, kind: label(at, h, self.label_text()) });
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(GATE_APP, GATE_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<GateParams> {
        let p: GateParams = xdata::from_xdata(GATE_APP, GATE_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }

    /// Its grips in its block: the start of its way, its end, and the side it opens on.
    pub(super) fn grips(&self) -> [Vec2; 3] {
        let (s, mm) = (&self.spec, self.units.mm_per_unit);
        let w = s.width_mm / mm;
        [Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w / 2.0, s.hand() * (s.pier_side() / 2.0 + 400.0) / mm)]
    }
}

/// The gate an object is, when it is a block reference carrying usable data.
pub fn gate_of(e: &crate::Entity) -> Option<GateParams> {
    match &e.kind {
        EntityKind::Insert(_) => GateParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a gate whose way starts at `at` (drawing coordinates) and runs at `rotation`.
    pub fn add_gate(&mut self, space: &crate::Space, mut common: crate::Common, p: &GateParams, at: Vec2, rotation: f64) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A gate needs a usable place."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(GATE_APP, &common.xdata, p.to_xdata()?);
        common.layer = FENCE_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(FENCE_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives gate `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_gate(&mut self, h: crate::Handle, p: &GateParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(GATE_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)
    }

    /// The grips of a gate: the start of its way, which moves it, the end, which turns it and sets its width, and the side it opens on.
    pub(super) fn gate_grips(&self, e: &crate::Entity) -> Option<Vec<Vec2>> {
        let (EntityKind::Insert(i), Some(p)) = (&e.kind, gate_of(e)) else { return None };
        Some(p.grips().map(|v| block_to_world(i, v)).to_vec())
    }

    /// Drags grip `index` of gate `h` (see [`Self::gate_grips`]) to `to`; `Ok(false)` when it would no longer be one.
    pub(super) fn stretch_gate_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some(e) = self.entity(h) else { return Ok(false) };
        let (EntityKind::Insert(i), Some(mut p)) = (&e.kind, gate_of(e)) else { return Ok(false) };
        let (from, Some(local)) = (i.insert.xy(), world_to_block(i, to)) else { return Ok(false) };
        match index {
            0 => return self.move_insert_to(h, to),
            1 => {
                p.spec.width_mm = from.dist(to) * p.units.mm_per_unit;
                if p.validate().is_err() {
                    return Ok(false);
                }
                // Turned once it could be redrawn.
                self.regenerate_gate(h, &p)?;
                let turn = local.angle();
                self.modify_entity(h, |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.rotation += turn;
                    }
                })?;
                return Ok(true);
            }
            2 if (local.y < 0.0) != p.spec.flip => p.spec.flip = !p.spec.flip,
            _ => return Ok(false),
        }
        self.regenerate_gate(h, &p)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every() -> impl Iterator<Item = (String, GateSpec)> {
        let tops = [GateTop::Flat, GateTop::Arched, GateTop::Hollow, GateTop::Slanted];
        GATE_MODELS.iter().flat_map(move |(m, _)| {
            tops.into_iter().flat_map(move |top| {
                [false, true].map(|hinge_end| (format!("{m} {} {hinge_end}", top.id()), GateSpec { top, hinge_end, ..GateSpec::model(m).unwrap() }))
            })
        })
    }

    /// Shut, whatever its kind and its top: its leaves fill the way and stay between its posts and over the ground, and every piece is a good strip.
    #[test]
    fn a_shut_gate_fills_its_way_and_stays_in_it() {
        for (name, s) in every() {
            s.validate().unwrap();
            let w = s.build_open(0.0);
            let (mut left, mut right) = (f64::MAX, f64::MIN);
            for p in &w.pieces {
                let (n, [along, up]) = (p.outline.len(), p.size_mm());
                assert!(n >= 4 && n % 2 == 0 && along > 0.0 && up > 0.0 && p.area_m2() > 0.0, "{name}: {p:?}");
                for i in 0..n / 2 {
                    let (a, b) = (p.outline[i], p.outline[n - 1 - i]);
                    assert!(a.xy().dist(b.xy()) < 1e-6 && b.z > a.z, "{name}: {p:?}");
                    assert!(a.z >= s.clear_mm - 1e-6 && b.z <= s.height_mm * 1.16 + POINT_MM[0] + 1e-6, "{name}: {p:?}");
                    (left, right) = (left.min(a.x), right.max(a.x));
                }
            }
            let tail = if s.kind == GateOpening::Cantilever { TAIL * s.width_mm } else { 0.0 };
            let (l, r) = if s.hinge_end { (0.0, s.width_mm + tail) } else { (-tail, s.width_mm) };
            assert!((left - l).abs() <= PLAY_MM + 1e-6 && (right - r).abs() <= PLAY_MM + 1e-6, "{name}: {left} {right}");
        }
    }

    /// Open, the way is free; the leaves go on the side asked for.
    #[test]
    fn an_open_gate_leaves_its_way_free_on_the_side_it_opens() {
        for (name, s) in every() {
            for flip in [false, true] {
                let s = GateSpec { flip, ..s.clone() };
                let w = s.build_open(1.0);
                let middle = (0.3 * s.width_mm)..(0.7 * s.width_mm);
                for v in w.pieces.iter().flat_map(|p| &p.outline) {
                    assert!(!middle.contains(&v.x), "{name}: {v:?}");
                    assert!(v.y * s.hand() >= -1e-6, "{name}: {v:?}");
                }
            }
        }
    }

    /// Nothing built is missing from the takeoff, and no gate has a motor that cannot move it.
    #[test]
    fn every_piece_is_counted() {
        for (name, s) in every() {
            let w = s.build_open(0.0);
            let q = s.quantities_between(s.pier_side(), [0.0; 2], |_, _| true);
            let count = |item: &str| q.iter().filter(|l| l.item == item).filter_map(|l| l.count).sum::<usize>();
            for (part, item) in [
                (GatePart::Slat, "Horizontal slat"),
                (GatePart::Upright, "Vertical slat"),
                (GatePart::Bar, "Bar of a gate"),
                (GatePart::Board, "Vertical board"),
                (GatePart::Point, "Point of a gate"),
            ] {
                assert_eq!(count(item), w.pieces.iter().filter(|p| p.part == part).count(), "{name}: {item}");
            }
            let boxes: usize = ["Post cap", "Ground rail", "Hinge of a gate", "Lock and handle", "Photocell", "Stop of a gate", s.pier.label()]
                .map(count)
                .iter()
                .sum();
            let there = [GatePart::Cap, GatePart::Rail, GatePart::Hinge, GatePart::Lock, GatePart::Photocell, GatePart::Stop, GatePart::Pier];
            assert_eq!(boxes, w.boxes.iter().filter(|b| there.contains(&b.part)).count(), "{name}");
            for kind in [GateOpening::Swing, GateOpening::Folding, GateOpening::Sliding] {
                let mut s = GateSpec { kind, ..s.clone() };
                s.settle();
                s.validate().unwrap();
            }
        }
    }

    #[test]
    fn hostile_gates_are_refused_and_a_gate_keeps_its_data() {
        let good = GateParams::new("P1", GateSpec::default(), HvacUnits::default());
        assert_eq!(GateParams::from_xdata(&good.to_xdata().unwrap()).as_ref(), Some(&good));
        for bad in [f64::NAN, f64::INFINITY, -1.0, 1e12] {
            for set in [
                |s: &mut GateSpec, v: f64| s.width_mm = v,
                |s: &mut GateSpec, v: f64| s.height_mm = v,
                |s: &mut GateSpec, v: f64| s.clear_mm = v,
                |s: &mut GateSpec, v: f64| s.slat_mm = Some(v),
                |s: &mut GateSpec, v: f64| s.gap_mm = Some(v),
                |s: &mut GateSpec, v: f64| s.pier_mm = Some(v),
                |s: &mut GateSpec, v: f64| s.open_pct = v,
            ] {
                let mut p = good.clone();
                set(&mut p.spec, bad);
                assert!(p.generate().is_err());
            }
        }
        let with = |s: GateSpec| s.validate().is_err();
        assert!(with(GateSpec { motor: GateMotor::Rack, ..Default::default() }));
        assert!(with(GateSpec { colour: "red".into(), ..Default::default() }));
        assert!(with(GateSpec { infill: GateInfill::Mesh, gap_mm: Some(0.0), ..Default::default() }));
    }
}
