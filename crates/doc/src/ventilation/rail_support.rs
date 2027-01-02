//! A support made of slotted steel rail 41 mm wide: hung from threaded rods or from rails, on wall brackets, or a frame on the floor, with one to three
//! levels, set out in a row along the runs it holds. The rail is chosen for the load of a level, or imposed. Only the rail is checked: not the rods, the
//! plugs, the brackets or the frame.

use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::metalwork::choices;
use super::part::{circle, line};
use super::{
    HvacPiece, HvacUnits, Metalwork, WorkFill, WorkFinish, WorkQuantity, WorkRole, check_label_height, check_name, invalid, label, v3, xdata,
};
use crate::{EntityKind, Handle, RawTag, Result};

/// The registered application name and format of its data, and its layer.
pub const RACK_APP: &str = "CADCRAFT_RAILSUPPORT";
const RACK_FORMAT: &str = "RAILSUPPORT1";
pub const RACK_LAYER: &str = "M-HVAC-SUPPORT-RAIL";
/// The width of every rail, mm.
pub const RAIL_WIDE_MM: f64 = 41.0;
/// How far a rail hung from rods goes beyond them, mm.
const PAST_ROD_MM: f64 = 50.0;
/// The plate at the foot or the head of an upright rail, and the plate of a wall bracket, mm.
const PLATE_MM: (f64, f64) = (140.0, 120.0);
const PLATE_THICK_MM: f64 = 8.0;
/// A run this much over or under a rail still lies on it, mm.
const LIES_MM: f64 = 60.0;
const GRAVITY: f64 = 9.81;
const YOUNG: f64 = 210_000.0;
/// The most a rail bends: its span over this.
const BEND: f64 = 200.0;

choices! {
    /// The rails, by width x height x thickness, mm.
    RailSize {
        R21x15 = "41x21x1.5", "41x21x1.5";
        R21x2 = "41x21x2", "41x21x2";
        R41x2 = "41x41x2", "41x41x2";
        R41x25 = "41x41x2.5", "41x41x2.5";
        R62x25 = "41x62x2.5", "41x62x2.5";
    }
}

choices! {
    /// How a rail support is held.
    RackMount {
        Rods = "rods", "Hung on threaded rods";
        Rails = "rails", "Hung on rails";
        Wall = "wall", "On wall brackets";
        Floor = "floor", "Frame on the floor";
    }
}

choices! {
    /// The bracket in the corner under a crossbar.
    RackBracket {
        Large = "large", "Large, 2 + 2 holes";
        Small = "small", "Small, 1 + 1 hole";
    }
}

impl RackBracket {
    /// The length of each of its two sides, mm, and the holes in each.
    pub fn sides(self) -> (f64, usize) {
        match self {
            RackBracket::Large => (95.0, 2),
            RackBracket::Small => (50.0, 1),
        }
    }
}

/// What a maker's sheet gives of a rail: mass, kg/m; second moment of area, cm⁴; section modulus, cm³; allowed stress, N/mm²; the most it may carry, N.
#[derive(Clone, Copy, Debug)]
struct RailData {
    kg_m: f64,
    i_cm4: f64,
    w_cm3: f64,
    stress: f64,
    most_n: f64,
}

impl RailSize {
    pub fn high_mm(self) -> f64 {
        match self {
            RailSize::R21x15 | RailSize::R21x2 => 21.0,
            RailSize::R41x2 | RailSize::R41x25 => 41.0,
            RailSize::R62x25 => 62.0,
        }
    }

    /// `None` when the rail is not made in two back to back.
    fn data(self, double: bool) -> Option<RailData> {
        let d = |kg_m, i_cm4, w_cm3, stress, most_n| Some(RailData { kg_m, i_cm4, w_cm3, stress, most_n });
        match (self, double) {
            (RailSize::R21x15, false) => d(1.08, 0.767, 0.695, 162.0, f64::INFINITY),
            (RailSize::R21x2, false) => d(1.45, 0.8894, 0.839, 162.0, f64::INFINITY),
            (RailSize::R41x2, false) => d(2.08, 4.9736, 2.451, 188.0, f64::INFINITY),
            (RailSize::R41x25, false) => d(2.53, 5.8103, 2.839, 188.0, f64::INFINITY),
            (RailSize::R62x25, false) => d(3.38, 17.209, 5.671, 188.0, f64::INFINITY),
            (RailSize::R21x2, true) => d(2.9, 5.2844, 2.516, 188.0, 3080.0),
            (RailSize::R41x2, true) => d(4.16, 30.6876, 7.485, 188.0, 6563.0),
            (RailSize::R62x25, true) => d(6.76, 111.7528, 18.025, 188.0, 13_646.0),
            _ => None,
        }
    }

    pub fn has_double(self) -> bool {
        self.data(true).is_some()
    }

    /// The most it carries, spread along `span_mm`, its own weight taken off, kg: an arm held at one end, or a rail held at both. 0 when its own weight
    /// is already too much, or when it is not made double.
    pub fn carries_kg(self, double: bool, span_mm: f64, arm: bool) -> f64 {
        let Some(d) = self.data(double) else { return 0.0 };
        let (i, w, l) = (d.i_cm4 * 1e4, d.w_cm3 * 1e3, span_mm.max(1.0));
        let (strong, stiff) = if arm { (2.0, 8.0) } else { (8.0, 384.0 / 5.0) };
        let n = (strong * w * d.stress / l).min(stiff * YOUNG * i / BEND / (l * l)).min(d.most_n);
        (n / GRAVITY - d.kg_m * l / 1000.0).max(0.0)
    }
}

/// The rail asked for: one size, or the lightest that carries the load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RailPick {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<RailSize>,
    /// Two rails back to back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub double: bool,
}

/// The rail that is used.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RailUsed {
    pub size: RailSize,
    pub double: bool,
    /// What it carries on this span, kg, and whether that is enough.
    pub carries_kg: f64,
    pub enough: bool,
}

impl RailPick {
    pub fn validate(&self) -> Result<()> {
        if self.double && self.size.is_some_and(|s| !s.has_double()) {
            return Err(invalid("This rail is not made double: choose 41x21x2, 41x41x2 or 41x62x2.5."));
        }
        Ok(())
    }

    /// The rail for `load_kg` spread along `span_mm`: the one imposed, else the lightest that carries it, else the strongest there is.
    pub fn used(&self, load_kg: f64, span_mm: f64, arm: bool) -> RailUsed {
        let one = |size: RailSize| {
            let carries_kg = size.carries_kg(self.double, span_mm, arm);
            RailUsed { size, double: self.double, carries_kg, enough: carries_kg > 0.0 && carries_kg >= load_kg }
        };
        if let Some(s) = self.size {
            return one(s);
        }
        // From the lightest to the heaviest, which is also from the weakest to the strongest.
        let all = [RailSize::R21x15, RailSize::R21x2, RailSize::R41x2, RailSize::R41x25, RailSize::R62x25];
        let mut fits = all.into_iter().filter(|s| !self.double || s.has_double()).map(one);
        fits.find(|r| r.enough).unwrap_or_else(|| one(RailSize::R62x25))
    }
}

impl RailUsed {
    pub fn kg_m(&self) -> f64 {
        self.size.data(self.double).map_or(0.0, |d| d.kg_m)
    }

    pub fn high_mm(&self) -> f64 {
        self.size.high_mm() * if self.double { 2.0 } else { 1.0 }
    }

    /// As it is listed: "41x41x2", "2 x 41x41x2".
    pub fn text(&self) -> String {
        if self.double { format!("2 x {}", self.size.label()) } else { self.size.label().to_string() }
    }
}

/// A row of rail supports. Its first one crosses the origin of its block; the row goes along x and the rails along y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RackParams {
    pub name: String,
    #[serde(default)]
    pub mount: RackMount,
    /// Between the two rods or posts, or the length of an arm, mm.
    pub span_mm: f64,
    pub levels: u32,
    /// From the lowest rail to the ceiling, or from the floor to the highest rail; on a wall, the levels share it, mm.
    pub height_mm: f64,
    pub count: u32,
    pub spacing_mm: f64,
    #[serde(default)]
    pub rail: RailPick,
    /// The slot of a single rail is on its underside.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slot_down: bool,
    #[serde(default = "yes")]
    pub caps: bool,
    /// What each level of each support carries, kg, and whether it was read from the runs that lie on it.
    pub load_kg: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub load_read: bool,
    /// The threaded rods: 8, 10 or 12 mm.
    #[serde(default = "default_rod")]
    pub rod_mm: u32,
    #[serde(default)]
    pub bracket: RackBracket,
    /// A strut under each arm.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strut: bool,
    /// The wall is on the other side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// The top of the lowest rail, or the floor under a frame, above the zero of the building, mm.
    #[serde(default)]
    pub elevation_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

fn yes() -> bool {
    true
}

fn default_rod() -> u32 {
    10
}

fn default_label_mm() -> f64 {
    150.0
}

/// A bracket in the corner under a rail: the corner, the way to the middle of the rail, and the length of its sides, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RackCorner {
    pub at: Vec3,
    pub inward: Vec2,
    pub side_mm: f64,
    /// The holes in each side.
    pub holes: usize,
}

/// Every piece of a row of supports, in millimetres: the rails, the rods, the plates and the struts, then the brackets and the caps.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RackBuilt {
    pub work: Metalwork,
    pub corners: Vec<RackCorner>,
    /// The end of each rail that has a cap, and the way out of it.
    pub caps: Vec<(Vec3, Vec3)>,
}

impl RackParams {
    pub fn new(name: &str, units: HvacUnits) -> RackParams {
        RackParams {
            name: name.trim().to_string(),
            mount: RackMount::Rods,
            span_mm: 800.0,
            levels: 1,
            height_mm: 800.0,
            count: 1,
            spacing_mm: 2000.0,
            rail: RailPick::default(),
            slot_down: false,
            caps: true,
            load_kg: 50.0,
            load_read: true,
            rod_mm: default_rod(),
            bracket: RackBracket::Large,
            strut: false,
            flip: false,
            elevation_mm: 2500.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("rail support", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        self.rail.validate()?;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(self.span_mm, 200.0, 3000.0) && ok(self.height_mm, 100.0, 6000.0) && ok(self.spacing_mm, 100.0, 10_000.0)) {
            return Err(invalid("A rail support spans 200 to 3000 mm, is 100 to 6000 mm high, and stands 100 to 10000 mm from the next."));
        }
        if !((1..=5).contains(&self.levels) && (1..=500).contains(&self.count)) {
            return Err(invalid("A rail support has 1 to 5 levels, and there are 1 to 500 in a row."));
        }
        // Two levels never touch.
        if self.levels > 1 && self.step_mm() < 150.0 {
            return Err(invalid("The levels of a rail support are at least 150 mm apart: make it higher, or take a level away."));
        }
        if !ok(self.load_kg, 0.0, 10_000.0) {
            return Err(invalid("The load of a level is 0 to 10000 kg."));
        }
        if ![8, 10, 12].contains(&self.rod_mm) {
            return Err(invalid("The threaded rods are M8, M10 or M12."));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("The elevation of a rail support is not a usable number."));
        }
        Ok(())
    }

    fn arm(&self) -> bool {
        self.mount == RackMount::Wall
    }

    /// The rail it is made of.
    pub fn used(&self) -> RailUsed {
        self.rail.used(self.load_kg, self.span_mm, self.arm())
    }

    fn step_mm(&self) -> f64 {
        self.height_mm / f64::from(self.levels.max(1))
    }

    /// The top of the rail of each level, from the lowest, above the zero of the building, mm.
    pub fn tops_mm(&self) -> Vec<f64> {
        let first = if self.mount == RackMount::Floor { 1 } else { 0 };
        (0..self.levels).map(|k| self.elevation_mm + self.step_mm() * f64::from(k + first)).collect()
    }

    /// Where each support is along the row, mm.
    fn places(&self) -> impl Iterator<Item = f64> + '_ {
        (0..self.count).map(|k| f64::from(k) * self.spacing_mm)
    }

    pub fn length_mm(&self) -> f64 {
        f64::from(self.count.saturating_sub(1)) * self.spacing_mm
    }

    /// What is worth saying of it; the first ones stop nothing.
    pub fn warnings(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !self.used().enough {
            out.push("The rail is overloaded: take a stronger rail, two back to back, or a shorter span.");
        }
        out.push("Only the rail is checked. The rods, the plugs, the brackets and the frame are not.");
        out
    }

    pub fn build(&self) -> RackBuilt {
        let mut b = RackBuilt::default();
        let used = self.used();
        let (high, half, tops) = (used.high_mm(), self.span_mm / 2.0, self.tops_mm());
        let metal = WorkFinish::Galvanised;
        let section = format!("{} rail", used.text());
        let top_of_all = tops.last().copied().unwrap_or(0.0);
        let ceiling = self.elevation_mm + self.height_mm;
        let sign = if self.flip { -1.0 } else { 1.0 };
        for x in self.places() {
            let at = |y: f64, z: f64| Vec3::new(x, y, z);
            let rail = |b: &mut RackBuilt, p: Vec3, q: Vec3, role: WorkRole| {
                b.work.bar(p, q, (RAIL_WIDE_MM, high, false), role, metal);
                if let Some(l) = b.work.bars.last_mut() {
                    l.section = Some(section.clone());
                }
            };
            let plate = |b: &mut RackBuilt, y: f64, z: f64| {
                let (w, d) = (PLATE_MM.0 / 2.0, PLATE_MM.1 / 2.0);
                let ring = [(-d, -w), (d, -w), (d, w), (-d, w)].map(|(i, j)| Vec3::new(x + i, y + j, z)).to_vec();
                b.work.plate(ring, PLATE_THICK_MM, WorkFill::Solid, WorkRole::Foot, metal);
            };
            let caps = |b: &mut RackBuilt, ends: &[(f64, f64)], z: f64| {
                if self.caps {
                    b.caps.extend(ends.iter().map(|(y, way)| (at(*y, z), Vec3::new(0.0, *way, 0.0))));
                }
            };
            match self.mount {
                RackMount::Rods => {
                    let end = half + PAST_ROD_MM;
                    for t in &tops {
                        rail(&mut b, at(-end, t - high / 2.0), at(end, t - high / 2.0), WorkRole::Rail);
                        caps(&mut b, &[(-end, -1.0), (end, 1.0)], t - high / 2.0);
                    }
                    let low = tops.first().copied().unwrap_or(0.0) - high - 40.0;
                    let d = f64::from(self.rod_mm);
                    for y in [-half, half] {
                        b.work.bar(at(y, low), at(y, ceiling), (d, d, true), WorkRole::Leg, metal);
                    }
                }
                RackMount::Rails | RackMount::Floor => {
                    let floor = self.mount == RackMount::Floor;
                    let (z0, z1) = if floor {
                        (self.elevation_mm + PLATE_THICK_MM, top_of_all + 60.0)
                    } else {
                        (tops.first().copied().unwrap_or(0.0) - high - 200.0, ceiling - PLATE_THICK_MM)
                    };
                    for s in [-1.0, 1.0] {
                        // The upright rail is outside the span, its slot inwards.
                        let y = s * (half + high / 2.0);
                        rail(&mut b, at(y, z0), at(y, z1), WorkRole::Post);
                        plate(&mut b, y, if floor { self.elevation_mm + PLATE_THICK_MM } else { ceiling });
                        if self.caps {
                            let (z, up) = if floor { (z1, 1.0) } else { (z0, -1.0) };
                            b.caps.push((at(y, z), Vec3::new(0.0, 0.0, up)));
                        }
                    }
                    for t in &tops {
                        rail(&mut b, at(-half, t - high / 2.0), at(half, t - high / 2.0), WorkRole::Rail);
                        let (side_mm, holes) = self.bracket.sides();
                        for s in [-1.0, 1.0] {
                            b.corners.push(RackCorner { at: at(s * half, t - high), inward: Vec2::new(0.0, -s), side_mm, holes });
                        }
                    }
                }
                RackMount::Wall => {
                    let (wall, tip) = (-sign * half, sign * half);
                    for t in &tops {
                        let z = t - high / 2.0;
                        rail(&mut b, at(wall + sign * PLATE_THICK_MM, z), at(tip, z), WorkRole::Rail);
                        caps(&mut b, &[(tip, sign)], z);
                        let (w, h) = (RAIL_WIDE_MM / 2.0 + 25.0, high / 2.0 + 45.0);
                        let ring = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(i, j)| Vec3::new(x + i, wall + sign * PLATE_THICK_MM, z + j));
                        let mut ring = ring.to_vec();
                        if self.flip {
                            ring.reverse();
                        }
                        b.work.plate(ring, PLATE_THICK_MM, WorkFill::Solid, WorkRole::Foot, metal);
                        if self.strut {
                            let reach = self.span_mm * 0.55;
                            b.work.bar(
                                at(wall, z - high / 2.0 - reach * 0.8),
                                at(wall + sign * reach, z - high / 2.0),
                                (30.0, 5.0, false),
                                WorkRole::Brace,
                                metal,
                            );
                        }
                    }
                }
            }
        }
        b
    }

    /// All its pieces, the brackets among them.
    pub fn metalwork(&self) -> Metalwork {
        let mut b = self.build();
        for c in &b.corners {
            let way = c.inward.to3(0.0);
            let flat = Vec3::new(0.0, 0.0, 2.5);
            b.work.bar(c.at - flat, c.at + way * c.side_mm - flat, (40.0, 5.0, false), WorkRole::Brace, WorkFinish::Galvanised);
            // The upright side: 40 mm along the row, 5 mm across it.
            b.work.bar(
                c.at + way * 2.5,
                c.at + way * 2.5 - Vec3::new(0.0, 0.0, c.side_mm),
                (40.0, 5.0, false),
                WorkRole::Brace,
                WorkFinish::Galvanised,
            );
        }
        b.work
    }

    /// Everything there is to buy, piece by piece.
    pub fn quantities(&self) -> Vec<WorkQuantity> {
        const OBJECT: &str = "Rail support";
        let (b, used) = (self.build(), self.used());
        let n = |item: &str, detail: String, count: usize| WorkQuantity { count: Some(count), ..WorkQuantity::new(OBJECT, item, detail) };
        let mut out = vec![n("Support", self.mount.label().into(), self.count as usize)];
        let rail_m = b.work.length_m(WorkRole::Rail) + b.work.length_m(WorkRole::Post);
        let cut = b.work.count(WorkRole::Rail) + b.work.count(WorkRole::Post);
        out.push(WorkQuantity { length_m: Some(rail_m), mass_kg: Some(rail_m * used.kg_m()), ..n("Rail", used.text(), cut) });
        let size = format!("M{}", self.rod_mm);
        let mut plugs = 0;
        let rods = b.work.count(WorkRole::Leg);
        if rods > 0 {
            out.push(WorkQuantity { length_m: Some(b.work.length_m(WorkRole::Leg)), ..n("Threaded rod", size.clone(), rods) });
            // Each rail is held between two nuts, with a square washer on each side.
            let nuts = rods * self.levels as usize * 2;
            out.push(n("Nut", size.clone(), nuts));
            out.push(n("Square washer", size.clone(), nuts));
            plugs += rods;
        }
        if !b.corners.is_empty() {
            out.push(n("Rail bracket", self.bracket.label().into(), b.corners.len()));
            let bolts = b.corners.iter().map(|c| 2 * c.holes).sum();
            out.push(n("Bolt with its slot nut", "M10".into(), bolts));
            out.push(n("Plate for an upright rail", String::new(), b.work.count(WorkRole::Foot)));
            plugs += 2 * b.work.count(WorkRole::Foot);
        } else if self.arm() {
            out.push(n("Wall plate of an arm", String::new(), b.work.count(WorkRole::Foot)));
            plugs += 2 * b.work.count(WorkRole::Foot);
        }
        let struts = b.work.count(WorkRole::Brace);
        if struts > 0 {
            out.push(WorkQuantity { length_m: Some(b.work.length_m(WorkRole::Brace)), ..n("Strut under an arm", "30x5".into(), struts) });
            // One end on the arm, the other on the wall.
            out.push(n("Bolt with its slot nut", "M10".into(), struts));
            plugs += struts;
        }
        out.push(n("Plug or anchor", if rods > 0 { size } else { "M10".into() }, plugs));
        if !b.caps.is_empty() {
            let each = if used.double { 2 } else { 1 };
            out.push(n("Rail end cap", used.size.label().into(), each * b.caps.len()));
        }
        out
    }

    pub fn label_text(&self) -> String {
        let levels = if self.levels > 1 { format!(" ({})", self.levels) } else { String::new() };
        format!("{} {}{levels}", self.name, self.used().text())
    }

    /// The plan: each rail between its two sides, the rods or the posts, the plates, the row, and the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |p: Vec2| p * self.units.to_units(1.0);
        let mut out = Vec::new();
        let mut add = |kind| out.push(HvacPiece { layer: RACK_LAYER, kind });
        let ring = |add: &mut dyn FnMut(EntityKind), c: [Vec2; 4]| {
            for k in 0..4 {
                let (a, b) = (u(c[k]), u(c[(k + 1) % 4]));
                add(line((a.x, a.y), (b.x, b.y)));
            }
        };
        // The levels are one over the other: one is drawn for each support.
        let shown = RackParams { levels: 1, ..self.clone() }.build();
        for b in &shown.work.bars {
            let (p, q) = (b.a.xy(), b.b.xy());
            match b.role {
                WorkRole::Rail => {
                    let w = Vec2::new(b.wide_mm / 2.0, 0.0);
                    ring(&mut add, [p - w, p + w, q + w, q - w]);
                }
                WorkRole::Leg => {
                    let c = u(p);
                    add(circle((c.x, c.y), self.units.to_units(15.0)));
                }
                WorkRole::Post => {
                    let (w, d) = (b.wide_mm / 2.0, b.high_mm / 2.0);
                    ring(&mut add, [(-w, -d), (w, -d), (w, d), (-w, d)].map(|(i, j)| p + Vec2::new(i, j)));
                }
                _ => {}
            }
        }
        for p in &shown.work.plates {
            if self.arm() {
                let (a, b) = (u(p.outline[0].xy()), u(p.outline[1].xy()));
                add(line((a.x, a.y), (b.x, b.y)));
            } else if let [a, b, c, d] = p.outline[..] {
                ring(&mut add, [a.xy(), b.xy(), c.xy(), d.xy()]);
            }
        }
        if self.show_label {
            let h = self.units.to_units(self.label_height_mm);
            let at = u(Vec2::new(self.length_mm() / 2.0, self.span_mm / 2.0 + PLATE_MM.0)) + Vec2::new(0.0, h);
            out.push(HvacPiece { layer: RACK_LAYER, kind: label(at, h, self.label_text()) });
        }
        Ok(out)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(RACK_APP, RACK_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<RackParams> {
        let p: RackParams = xdata::from_xdata(RACK_APP, RACK_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The rail support an object is, when it is a block reference carrying usable data.
pub fn rack_of(e: &crate::Entity) -> Option<RackParams> {
    match &e.kind {
        EntityKind::Insert(_) => RackParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of its layer.
pub(super) fn rack_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    (name == RACK_LAYER).then_some(Color::True(Rgb(0xb8, 0xa0, 0x60)))
}

/// The column headings of the table of rails, in English (the interface and the workbook translate them).
pub const RAIL_COLUMNS: [&str; 6] = ["Object", "Part", "Type", "Count", "Length (m)", "Mass (kg)"];

/// What a row of supports carries, read from the runs that lie on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RackLoad {
    /// The most one level of one support carries, kg.
    pub kg: f64,
    /// The ducts and pipes that were counted, and the runs whose weight is not known (a cable tray and its cables).
    pub runs: Vec<Handle>,
    pub unknown: Vec<Handle>,
}

impl crate::Drawing {
    /// Adds a row of rail supports whose first one is at `at`, the row going along `rotation`, radians.
    pub fn add_rack(&mut self, space: &crate::Space, mut common: crate::Common, p: &RackParams, at: Vec2, rotation: f64) -> Result<Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A rail support needs a usable place."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(RACK_APP, &common.xdata, p.to_xdata()?);
        common.layer = RACK_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(RACK_LAYER);
        self.add(space, common, EntityKind::Insert(crate::Insert { block, insert: v3(at), rotation, ..Default::default() }))
    }

    /// Gives rail support `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_rack(&mut self, h: Handle, p: &RackParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(RACK_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(RACK_LAYER);
        Ok(())
    }

    /// What lies on the rail support `p` placed at `at` and turned by `rotation`, on the storey `storey` ([`crate::storey_key`]). Each run weighs on a support
    /// for the distance to the next one; one that does not give its altitude lies on the lowest level.
    pub fn rack_load(&self, p: &RackParams, at: Vec2, rotation: f64, storey: u64) -> RackLoad {
        let k = p.units.to_units(1.0);
        let (along, across) = (Vec2::from_angle(rotation), Vec2::from_angle(rotation).perp());
        let tops = p.tops_mm();
        let mut out = RackLoad::default();
        let mut loads = vec![vec![0.0; tops.len()]; p.count as usize];
        for e in self.model.iter().filter(|e| crate::storey_key(&e.common.xdata) == storey) {
            let Some(run) = self.held_run(e.handle) else { continue };
            let (a, b) = run.ends;
            let mut lies = false;
            for (i, x) in p.places().enumerate() {
                let c = at + along * (x * k);
                let d = b - a;
                // Where the axis of the run crosses the line of the rail.
                let run_on = d.dot(along);
                if run_on.abs() < 0.5 * d.len() {
                    continue;
                }
                let t = (c - a).dot(along) / run_on;
                let off = (a + d * t - c).dot(across).abs();
                if !(-1e-9..=1.0 + 1e-9).contains(&t) || off > p.span_mm / 2.0 * k {
                    continue;
                }
                // The level it lies on there: a run that slopes may go from one to the next.
                let level = run.low_mm.map_or(Some(0), |(l0, l1)| tops.iter().rposition(|top| (l0 + (l1 - l0) * t - top).abs() <= LIES_MM));
                let Some(level) = level else { continue };
                lies = true;
                if let Some(kg) = run.kg_m {
                    // A run askew is longer between two supports than they are apart.
                    loads[i][level] += kg * p.spacing_mm / 1000.0 * d.len() / run_on.abs();
                }
            }
            if lies {
                if run.kg_m.is_some() { &mut out.runs } else { &mut out.unknown }.push(e.handle);
            }
        }
        out.kg = loads.into_iter().flatten().fold(0.0, f64::max);
        out
    }
}
