//! What a railing, a walkway or a stair is built of: bars, plates and floors with their place in space. The plan, the 3D view, the building's file and the
//! takeoff all read the same pieces, so that they always agree.

use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A choice of a fixed list: the word it is written with in the data and the commands, and the English label shown.
macro_rules! choices {
    ($(#[$m:meta])* $name:ident { $first:ident = $fid:literal, $flabel:literal; $($var:ident = $id:literal, $label:literal;)* }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { #[default] #[serde(rename = $fid)] $first, $(#[serde(rename = $id)] $var),* }
        impl $name {
            /// Every choice: its word and its label.
            pub const ALL: &'static [(&'static str, &'static str)] = &[($fid, $flabel), $(($id, $label)),*];
            pub fn id(self) -> &'static str {
                match self { $name::$first => $fid, $($name::$var => $id),* }
            }
            pub fn label(self) -> &'static str {
                match self { $name::$first => $flabel, $($name::$var => $label),* }
            }
            /// The choice a word names, whatever its case.
            pub fn parse(text: &str) -> Option<$name> {
                let t = text.trim();
                if t.eq_ignore_ascii_case($fid) { return Some($name::$first); }
                $(if t.eq_ignore_ascii_case($id) { return Some($name::$var); })*
                None
            }
        }
    };
}
pub(super) use choices;

choices! {
    /// What a piece is made of, or covered with.
    WorkFinish {
        Galvanised = "galvanised", "Galvanised steel";
        Steel = "steel", "Raw steel";
        Grey = "grey", "Painted dark grey";
        Yellow = "yellow", "Painted safety yellow";
        White = "white", "Painted white";
        Stainless = "stainless", "Stainless steel";
        Aluminium = "aluminium", "Aluminium";
        Wood = "wood", "Wood";
        Composite = "composite", "Composite";
        Concrete = "concrete", "Concrete";
        Glass = "glass", "Glass";
    }
}

/// What a piece does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkRole {
    Post,
    Handrail,
    Rail,
    Infill,
    ToeBoard,
    Gate,
    Beam,
    Leg,
    Brace,
    Foot,
    Floor,
    Tread,
    Riser,
    Ladder,
    Cage,
}

/// How a plate is filled.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkFill {
    Solid,
    /// A sheet full of small holes.
    Perforated,
    Glass,
    /// A wire mesh, the side of its openings, mm.
    Mesh {
        pitch_mm: f64,
    },
    /// A grating: the pitch of its bearing bars and of its cross bars, mm. The bearing bars run along the first side of the plate.
    Grating {
        bearing_mm: f64,
        cross_mm: f64,
    },
}

/// A straight bar between two points of its axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkBar {
    pub a: Vec3,
    pub b: Vec3,
    /// Its width, level and across, and its height, across too; an upright bar has its width along `turn`.
    pub wide_mm: f64,
    pub high_mm: f64,
    pub round: bool,
    /// Where the width of an upright bar goes, radians.
    pub turn: f64,
    /// The rolled section it is, when it is one ("IPE 160").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    pub role: WorkRole,
    pub finish: WorkFinish,
}

/// A flat plate: its outline is its upper face (or its outer one), with holes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkPlate {
    pub outline: Vec<Vec3>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Vec3>>,
    pub thick_mm: f64,
    pub fill: WorkFill,
    pub role: WorkRole,
    pub finish: WorkFinish,
}

/// The pieces of an object, in millimetres: x and y from the origin of its block, z from the zero of the building.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metalwork {
    pub bars: Vec<WorkBar>,
    pub plates: Vec<WorkPlate>,
}

impl Metalwork {
    pub(super) fn bar(&mut self, a: Vec3, b: Vec3, (wide_mm, high_mm, round): (f64, f64, bool), role: WorkRole, finish: WorkFinish) {
        if (b - a).len() > 1.0 {
            let turn = (b - a).xy().angle();
            self.bars.push(WorkBar { a, b, wide_mm, high_mm, round, turn, section: None, role, finish });
        }
    }

    pub(super) fn plate(&mut self, outline: Vec<Vec3>, thick_mm: f64, fill: WorkFill, role: WorkRole, finish: WorkFinish) {
        self.plates.push(WorkPlate { outline, holes: Vec::new(), thick_mm, fill, role, finish });
    }

    pub fn append(&mut self, mut other: Metalwork) {
        self.bars.append(&mut other.bars);
        self.plates.append(&mut other.plates);
    }

    /// Moves it up by `z`, mm.
    pub(super) fn lift(&mut self, z: f64) {
        self.bars.iter_mut().flat_map(|b| [&mut b.a, &mut b.b]).for_each(|p| p.z += z);
        self.plates.iter_mut().flat_map(|p| p.outline.iter_mut().chain(p.holes.iter_mut().flatten())).for_each(|p| p.z += z);
    }

    /// Turns it by `angle` radians about the origin, then moves it to `to`, mm.
    pub(super) fn place(&mut self, angle: f64, to: Vec3) {
        let at = |p: &mut Vec3| *p = p.xy().rotate(angle).to3(p.z) + to;
        for b in &mut self.bars {
            at(&mut b.a);
            at(&mut b.b);
            b.turn += angle;
        }
        self.plates.iter_mut().flat_map(|p| p.outline.iter_mut().chain(p.holes.iter_mut().flatten())).for_each(at);
    }

    /// The length of the bars that do `role`, m.
    pub fn length_m(&self, role: WorkRole) -> f64 {
        self.bars.iter().filter(|b| b.role == role).map(|b| (b.b - b.a).len()).sum::<f64>() / 1000.0
    }

    pub fn count(&self, role: WorkRole) -> usize {
        self.bars.iter().filter(|b| b.role == role).count() + self.plates.iter().filter(|p| p.role == role).count()
    }
}

/// A line of the takeoff of railings, walkways and stairs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkQuantity {
    /// The kind of object it is a part of ("Railing"), the part, and its size or its make.
    pub object: String,
    pub item: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_m2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
}

impl WorkQuantity {
    pub(super) fn new(object: &str, item: &str, detail: impl Into<String>) -> WorkQuantity {
        WorkQuantity { object: object.into(), item: item.into(), detail: detail.into(), count: None, length_m: None, area_m2: None, mass_kg: None }
    }
}

/// Adds `more` to the lines of the same part and size in `list`, or as lines of their own.
pub(super) fn add_quantities(list: &mut Vec<WorkQuantity>, more: Vec<WorkQuantity>) {
    fn sum<T: std::ops::Add<Output = T> + Copy>(a: Option<T>, b: Option<T>) -> Option<T> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        }
    }
    for q in more {
        match list.iter_mut().find(|l| (&l.object, &l.item, &l.detail) == (&q.object, &q.item, &q.detail)) {
            Some(l) => {
                l.count = sum(l.count, q.count);
                l.length_m = sum(l.length_m, q.length_m);
                l.area_m2 = sum(l.area_m2, q.area_m2);
                l.mass_kg = sum(l.mass_kg, q.mass_kg);
            }
            None => list.push(q),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A line carried through its corners
// ---------------------------------------------------------------------------------------------------------------

/// A path in space (mm), with what is `out` of it on its right-hand side.
pub(super) struct Track {
    pub p: Vec<Vec3>,
    /// The sideways direction at each point: a line set `d` out of the path goes by `p + d * m`.
    m: Vec<Vec2>,
    /// The length in plan up to each point.
    pub s: Vec<f64>,
    pub closed: bool,
}

impl Track {
    /// `None` when the path has no length.
    pub fn new(points: &[Vec3]) -> Option<Track> {
        let mut p: Vec<Vec3> = Vec::with_capacity(points.len());
        for q in points {
            if p.last().is_none_or(|l: &Vec3| l.xy().dist(q.xy()) > 0.5) {
                p.push(*q);
            }
        }
        if p.len() < 2 {
            return None;
        }
        let closed = p.len() > 3 && p[0].xy().dist(p[p.len() - 1].xy()) < 1.0;
        let right: Vec<Vec2> = p.windows(2).map(|w| (w[1].xy() - w[0].xy()).normalized().perp() * -1.0).collect();
        let last = right.len() - 1;
        let join = |a: Vec2, b: Vec2| {
            let k = 1.0 + a.dot(b);
            // A path that nearly turns back on itself has no sharp corner to carry a line through.
            if k < 0.15 { b } else { (a + b) * (1.0 / k) }
        };
        let m = (0..p.len())
            .map(|i| match i {
                0 if closed => join(right[last], right[0]),
                0 => right[0],
                i if i > last && closed => join(right[last], right[0]),
                i if i > last => right[last],
                i => join(right[i - 1], right[i]),
            })
            .collect();
        let mut s = vec![0.0];
        for w in p.windows(2) {
            s.push(s[s.len() - 1] + w[0].xy().dist(w[1].xy()));
        }
        Some(Track { p, m, s, closed })
    }

    pub fn total(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    /// The straight piece `s` is on; at a corner, the one that starts there.
    pub fn piece_at(&self, s: f64) -> usize {
        self.s[1..self.s.len() - 1].iter().take_while(|v| s >= **v - 1e-6).count()
    }

    /// The point `s` along piece `i`, `out` sideways and `up` above it.
    pub fn on(&self, i: usize, s: f64, out: f64, up: f64) -> Vec3 {
        let t = ((s - self.s[i]) / (self.s[i + 1] - self.s[i])).clamp(0.0, 1.0);
        let side = |k: usize| self.p[k] + (self.m[k] * out).to3(up);
        let (a, b) = (side(i), side(i + 1));
        a + (b - a) * t
    }

    /// The way the path goes at `s`, radians.
    pub fn angle(&self, s: f64) -> f64 {
        let i = self.piece_at(s);
        (self.p[i + 1].xy() - self.p[i].xy()).angle()
    }

    /// The straight pieces between `a` and `b`: which one, from where to where.
    pub fn pieces(&self, a: f64, b: f64) -> Vec<(usize, f64, f64)> {
        (0..self.p.len() - 1).map(|i| (i, a.max(self.s[i]), b.min(self.s[i + 1]))).filter(|(_, a, b)| b - a > 0.5).collect()
    }
}
