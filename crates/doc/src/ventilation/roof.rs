//! A roof in plan: a shed, a gable or a hip roof over an outline, with its ridge, its hips, the arrows of the falls, and the quantities (plan area, true area,
//! ridge height). Like the other plan objects it is a block reference to an anonymous block, its data travelling as extended data of its own application.

use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use serde::{Deserialize, Serialize};

use super::design::MAX_DESIGN_VERTICES;
use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, RawTag, Result};

pub const ROOF_APP: &str = "CADCRAFT_ROOF";
const ROOF_FORMAT: &str = "ROOF1";
pub const ROOF_LAYER: &str = "A-ROOF";

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The most a roof stands out beyond the walls, mm.
pub const MAX_OVERHANG_MM: f64 = 5_000.0;

/// `outline` moved outward by `d` (drawing units; a negative one moves it in): each corner is where the two edges moved by `d` meet (a mitre, no longer than
/// four times `d` at a sharp corner). It is meant for the plain outlines of buildings: a deep notch with a large `d` may fold on itself.
pub(super) fn offset_outline(outline: &[Vec2], d: f64) -> Vec<Vec2> {
    offset_sides(outline, &vec![d; outline.len()])
}

/// The same with a distance for each side, the side `i` going from the point `i` to the next one.
pub(super) fn offset_sides(outline: &[Vec2], by: &[f64]) -> Vec<Vec2> {
    if by.iter().all(|d| *d == 0.0) || outline.len() < 3 || by.len() != outline.len() {
        return outline.to_vec();
    }
    // The outward side of an edge is its right for a counter-clockwise outline and its left for a clockwise one.
    let sign = if shoelace(outline) >= 0.0 { 1.0 } else { -1.0 };
    let n = outline.len();
    let normal = |a: Vec2, b: Vec2| {
        let e = b - a;
        let len = e.len();
        if len <= 1e-12 { Vec2::ZERO } else { Vec2::new(e.y, -e.x) / len * sign }
    };
    (0..n)
        .map(|i| {
            let (prev, at, next) = (outline[(i + n - 1) % n], outline[i], outline[(i + 1) % n]);
            let (n0, n1) = (normal(prev, at), normal(at, next));
            let (d0, d1) = (by[(i + n - 1) % n], by[i]);
            let turn = n0.cross(n1);
            if d0 != d1 && turn.abs() > 1e-6 {
                // Where the two sides moved out meet.
                let v = Vec2::new(d0 * n1.y - d1 * n0.y, d1 * n0.x - d0 * n1.x) / turn;
                let most = 4.0 * d0.abs().max(d1.abs());
                return at + if v.len() > most { v / v.len() * most } else { v };
            }
            let k = 1.0 + n0.dot(n1);
            let mut v = if k.abs() < 1e-9 { n0 } else { (n0 + n1) / k };
            if v.len() > 4.0 {
                v = v / v.len() * 4.0;
            }
            at + v * d0.max(d1)
        })
        .collect()
}

/// The shape of a roof.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoofKind {
    /// One slope, rising towards one side.
    Shed,
    /// Two slopes meeting at a ridge along the middle.
    #[default]
    Gable,
    /// Four slopes: the ridge is shortened by a hip at each end.
    Hip,
}

impl RoofKind {
    pub const ALL: [RoofKind; 3] = [RoofKind::Shed, RoofKind::Gable, RoofKind::Hip];

    pub fn name(self) -> &'static str {
        match self {
            RoofKind::Shed => "Shed",
            RoofKind::Gable => "Gable",
            RoofKind::Hip => "Hip",
        }
    }

    pub fn parse(text: &str) -> Option<RoofKind> {
        match text.trim().to_ascii_lowercase().as_str() {
            "shed" | "mono" | "monopitch" | "lean-to" => Some(RoofKind::Shed),
            "gable" | "dual" | "duopitch" | "pitched" => Some(RoofKind::Gable),
            "hip" | "hipped" => Some(RoofKind::Hip),
            _ => None,
        }
    }
}

/// How the slope of a roof or of its frame is typed and written: it is kept in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PitchUnit {
    #[default]
    Degrees,
    Percent,
}

impl PitchUnit {
    pub const ALL: &'static [(&'static str, &'static str)] = &[("degrees", "Degrees (°)"), ("percent", "Percent (%)")];

    pub fn parse(t: &str) -> Option<PitchUnit> {
        match t.trim() {
            "degrees" => Some(PitchUnit::Degrees),
            "percent" => Some(PitchUnit::Percent),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        Self::ALL[usize::from(self == PitchUnit::Percent)].1
    }

    pub fn symbol(self) -> &'static str {
        if self == PitchUnit::Percent { "%" } else { "°" }
    }

    /// A slope of `deg` degrees in this unit.
    pub fn of(self, deg: f64) -> f64 {
        if self == PitchUnit::Percent { deg.to_radians().tan() * 100.0 } else { deg }
    }

    /// A slope of `deg` degrees as it is typed, without its unit.
    pub fn number(self, deg: f64) -> String {
        format!("{}", (self.of(deg) * 100.0).round() / 100.0)
    }

    /// A slope of `deg` degrees as a plan writes it.
    pub fn text(self, deg: f64) -> String {
        match self {
            PitchUnit::Degrees => format!("{deg:.0}°"),
            PitchUnit::Percent => format!("{} %", (self.of(deg) * 10.0).round() / 10.0),
        }
    }

    /// The slope typed in `t`, degrees, and its unit: that of its sign, this one without any.
    pub fn read(self, t: &str) -> Option<(f64, PitchUnit)> {
        let t = t.trim();
        let (number, unit) = match (t.strip_suffix('%'), t.strip_suffix('°')) {
            (Some(n), _) => (n, PitchUnit::Percent),
            (_, Some(n)) => (n, PitchUnit::Degrees),
            _ => (t, self),
        };
        let v = number.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())?;
        Some((if unit == PitchUnit::Percent { (v / 100.0).atan().to_degrees() } else { v }, unit))
    }

    pub(super) fn is_degrees(&self) -> bool {
        *self == PitchUnit::Degrees
    }
}

/// A roof over an outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoofParams {
    pub name: String,
    pub kind: RoofKind,
    /// The outline at the eaves in the block's coordinates (drawing units), the first point at the origin.
    pub outline: Vec<Vec2>,
    /// The slope, degrees from the horizontal, and how it is written.
    pub pitch_deg: f64,
    #[serde(default, skip_serializing_if = "PitchUnit::is_degrees")]
    pub pitch_unit: PitchUnit,
    /// The direction of the ridge, degrees from the x axis (of the fall's side for a shed: the fall goes across it).
    pub angle_deg: f64,
    /// The height of the eaves above the floor, mm: where the roof's planes start, on the line of the outline (the wall plate).
    #[serde(default)]
    pub elevation_mm: f64,
    /// How far the roof stands out beyond the outline all round, mm (the outline is the walls': the roof's own edge is that outline moved out by this).
    /// The planes go on past the walls at the same slope, so the edge of the roof is lower than the wall plate by this times the slope.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub overhang_mm: f64,
    /// The sides that have a slope or an overhang of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_sides: Vec<OwnSide>,
    /// The gutters, the boards and the soffit along its edges; none for a roof of before they came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trim: Option<super::RoofTrim>,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

/// What one side of a roof has of its own: `None` is what the whole roof has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnSide {
    /// The side of the outline: from this point to the next one.
    pub edge: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overhang_mm: Option<f64>,
}

/// What a roof is: its areas and heights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoofCount {
    /// The area in plan, and the true area of the slopes, m².
    pub plan_m2: f64,
    pub area_m2: f64,
    /// The rise from the eaves to the top, m, and the length of the ridge, m (0 for a shed or a pyramid).
    pub rise_m: f64,
    pub ridge_m: f64,
}

/// The frame of a roof: the ridge's direction and across it, with the extent of an outline in them.
struct Frame {
    u: Vec2,
    v: Vec2,
    u_min: f64,
    u_max: f64,
    v_min: f64,
    v_max: f64,
}

impl Frame {
    fn at(&self, u: f64, v: f64) -> Vec2 {
        self.u * u + self.v * v
    }
}

impl RoofParams {
    /// A gable roof of 30° over `outline`, the ridge along the first side.
    pub fn new(name: &str, outline: Vec<Vec2>, units: HvacUnits) -> RoofParams {
        let angle_deg = match (outline.first(), outline.get(1)) {
            (Some(a), Some(b)) => (*b - *a).angle().to_degrees(),
            _ => 0.0,
        };
        RoofParams {
            name: name.trim().to_string(),
            kind: RoofKind::Gable,
            outline,
            pitch_deg: 30.0,
            pitch_unit: PitchUnit::Degrees,
            angle_deg,
            elevation_mm: 3000.0,
            overhang_mm: 0.0,
            own_sides: Vec::new(),
            trim: None,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("roof", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.outline.len() < 3
            || self.outline.len() > MAX_DESIGN_VERTICES
            || self.outline.iter().any(|p| !p.is_finite() || p.x.abs() > 1e12 || p.y.abs() > 1e12)
        {
            return Err(invalid(format!("A roof's outline has 3 to {MAX_DESIGN_VERTICES} usable points.")));
        }
        let pitches = self.own_sides.iter().filter_map(|s| s.pitch_deg).chain([self.pitch_deg]);
        if pitches.into_iter().any(|p| !(1.0..=80.0).contains(&p)) || !self.angle_deg.is_finite() {
            return Err(invalid("A roof's slope is 1 to 80° (1.75 to 567 %)."));
        }
        let overhangs = self.own_sides.iter().filter_map(|s| s.overhang_mm).chain([self.overhang_mm]);
        if overhangs.into_iter().any(|o| !(0.0..=MAX_OVERHANG_MM).contains(&o)) {
            return Err(invalid(format!("A roof's overhang is 0 to {MAX_OVERHANG_MM} mm.")));
        }
        if self.own_sides.len() > self.outline.len() || self.own_sides.iter().any(|s| s.edge >= self.outline.len()) {
            return Err(invalid("A roof has no such side."));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("A roof's eaves height is not a usable number."));
        }
        if shoelace(&self.outline).abs() * self.units.mm_per_unit * self.units.mm_per_unit <= 1.0 {
            return Err(invalid("A roof's outline encloses an area."));
        }
        self.trim.as_ref().map_or(Ok(()), super::RoofTrim::validate)
    }

    /// The edge of the roof: the outline moved out by the overhang (the outline itself when there is none).
    pub fn eaves_outline(&self) -> Vec<Vec2> {
        self.outline_at(0.0)
    }

    /// The outline `more` mm beyond the edge of the roof.
    pub(super) fn outline_at(&self, more: f64) -> Vec<Vec2> {
        let by: Vec<f64> = (0..self.outline.len()).map(|e| self.units.to_units(self.overhang_of(e) + more)).collect();
        offset_sides(&self.outline, &by)
    }

    fn own_side(&self, edge: usize) -> Option<&OwnSide> {
        self.own_sides.iter().find(|s| s.edge == edge)
    }

    /// How far side `edge` stands out, mm.
    pub fn overhang_of(&self, edge: usize) -> f64 {
        self.own_side(edge).and_then(|s| s.overhang_mm).unwrap_or(self.overhang_mm)
    }

    /// The way up from side `edge`, across it.
    fn way_in(&self, edge: usize) -> Vec2 {
        let side = self.outline[(edge + 1) % self.outline.len()] - self.outline[edge];
        side.normalized().perp() * if shoelace(&self.outline) >= 0.0 { 1.0 } else { -1.0 }
    }

    /// The slope that goes up along `way`, degrees: that of the side it starts from.
    fn pitch_along(&self, way: Vec2) -> f64 {
        let own = self.own_sides.iter().filter(|s| s.edge < self.outline.len() && self.way_in(s.edge).dot(way) > 0.99);
        own.filter_map(|s| s.pitch_deg).next().unwrap_or(self.pitch_deg)
    }

    /// The ways up of its slopes.
    fn ways(&self) -> Vec<Vec2> {
        let u = Vec2::from_angle(self.angle_deg.to_radians());
        let v = u.perp();
        match self.kind {
            RoofKind::Shed => vec![v],
            RoofKind::Gable => vec![v, -v],
            RoofKind::Hip => vec![v, -v, u, -u],
        }
    }

    /// The slope that starts from side `edge`, degrees; `None` for a side no slope starts from.
    pub fn pitch_of(&self, edge: usize) -> Option<f64> {
        let way = self.way_in(edge);
        self.ways().into_iter().find(|w| w.dot(way) > 0.99).map(|w| self.pitch_along(w))
    }

    /// Whether a slope is not that of the others.
    pub fn has_own_pitch(&self) -> bool {
        self.ways().into_iter().any(|w| (self.pitch_along(w) - self.pitch_deg).abs() > 1e-9)
    }

    /// Gives side `edge` its own slope or overhang, or takes it back with `None`. The sides one slope starts from have the same.
    pub fn set_side(&mut self, edge: usize, change: impl Fn(&mut OwnSide)) {
        let mut own = self.own_side(edge).copied().unwrap_or(OwnSide { edge, ..OwnSide::default() });
        let way = self.way_in(edge);
        let same: Vec<usize> = (0..self.outline.len()).filter(|e| self.way_in(*e).dot(way) > 0.99).collect();
        // The slope may be written on another of its sides.
        let (mine, shared) = (own.pitch_deg, self.own_sides.iter().filter(|s| same.contains(&s.edge)).find_map(|s| s.pitch_deg));
        own.pitch_deg = shared;
        change(&mut own);
        if own.pitch_deg == shared {
            own.pitch_deg = mine;
        } else {
            self.own_sides.iter_mut().filter(|s| same.contains(&s.edge)).for_each(|s| s.pitch_deg = None);
        }
        self.own_sides.retain(|s| s.edge != edge && (s.pitch_deg.is_some() || s.overhang_mm.is_some()));
        if own.pitch_deg.is_some() || own.overhang_mm.is_some() {
            self.own_sides.push(own);
        }
    }

    /// The part of `outline` under each slope: where its plane is the lowest.
    fn shares(&self, outline: &[Vec2]) -> Vec<Vec<Vec2>> {
        let terms = self.height_terms();
        let height = |t: &(Vec2, f64), p: Vec2| t.0.dot(p) + t.1;
        let share = |k: usize| {
            let others = terms.iter().enumerate().filter(|(j, _)| *j != k);
            others.fold(outline.to_vec(), |left, (_, o)| super::cut_by(&left, |p| height(&terms[k], p) - height(o, p)))
        };
        (0..terms.len()).map(share).collect()
    }

    /// Its slopes as they are in space, overhangs included: millimetres, from the origin of its block and the floor.
    pub fn slopes(&self) -> Vec<Vec<cadcraft_geom::Vec3>> {
        let k = self.units.mm_per_unit;
        let shares = self.shares(&self.eaves_outline());
        shares.iter().zip(self.height_terms()).map(|(s, t)| s.iter().map(|p| (*p * k).to3(t.0.dot(*p) + t.1)).collect()).collect()
    }

    /// The ridge and the hips: the two slopes each is between, and its ends. One that goes over a notch of the outline is in several pieces.
    fn creases(&self, outline: &[Vec2]) -> Vec<(usize, usize, Vec2, Vec2)> {
        let terms = self.height_terms();
        let near = 1e-9 * outline.iter().map(|p| p.len()).fold(1.0, f64::max);
        let mut out = Vec::new();
        for (k, (g, c)) in terms.iter().enumerate() {
            for (j, (h, d)) in terms.iter().enumerate().skip(k + 1) {
                // Both slopes are at the same height along this line: `from` is a point of it.
                let (across, off) = (*g - *h, c - d);
                let square = across.dot(across);
                if square < 1e-18 {
                    continue;
                }
                let (from, way) = (across * (-off / square), across.normalized().perp());
                // Where no other slope is lower, then where it goes in and out of the outline.
                let (mut lo, mut hi) = (f64::MIN, f64::MAX);
                for (o, e) in terms.iter().enumerate().filter(|(i, _)| *i != k && *i != j).map(|(_, t)| t) {
                    let (rise, over) = ((*o - *g).dot(way), (*o - *g).dot(from) + e - c);
                    if rise.abs() > 1e-9 {
                        let at = -over / rise;
                        if rise > 0.0 { lo = lo.max(at) } else { hi = hi.min(at) }
                    } else if over < 0.0 {
                        hi = f64::MIN;
                    }
                }
                let mut steps: Vec<f64> = vec![lo, hi];
                for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
                    let side = *b - *a;
                    let turn = way.cross(side);
                    if turn.abs() > 1e-12 {
                        let (u, t) = ((*a - from).cross(way) / turn, (*a - from).cross(side) / turn);
                        if (-1e-9..=1.0 + 1e-9).contains(&u) && t > lo && t < hi {
                            steps.push(t);
                        }
                    }
                }
                steps.retain(|t| t.abs() < 1e13);
                steps.sort_by(f64::total_cmp);
                for w in steps.windows(2).filter(|w| w[1] - w[0] > near && w[0] >= lo && w[1] <= hi) {
                    if point_in_polygon(outline, from + way * ((w[0] + w[1]) / 2.0)) {
                        out.push((k, j, from + way * w[0], from + way * w[1]));
                    }
                }
            }
        }
        out
    }

    /// Its areas and its heights. The roof covers the edge of its eaves; the rise is measured over the walls, where the planes start.
    pub fn count(&self) -> RoofCount {
        let (k, terms, eaves) = (self.units.mm_per_unit, self.height_terms(), self.eaves_outline());
        let area_m2 = self.shares(&eaves).iter().zip(&terms).map(|(s, t)| self.units.area_m2(shoelace(s).abs()) * (t.0.len() / k).hypot(1.0)).sum();
        let over_walls = self.shares(&self.outline);
        let top = over_walls.iter().zip(&terms).flat_map(|(s, t)| s.iter().map(|p| t.0.dot(*p) + t.1)).fold(self.elevation_mm, f64::max);
        let ridge = self
            .creases(&eaves)
            .iter()
            .filter(|c| terms[c.0].0.normalized().dot(terms[c.1].0.normalized()) < -0.99)
            .map(|c| c.2.dist(c.3))
            .sum::<f64>();
        RoofCount {
            plan_m2: self.units.area_m2(shoelace(&eaves).abs()),
            area_m2,
            rise_m: (top - self.elevation_mm) / 1000.0,
            ridge_m: ridge * k / 1000.0,
        }
    }

    /// The frame of the walls' outline, which gives the rise.
    fn frame(&self) -> Frame {
        self.frame_of(&self.outline)
    }

    fn frame_of(&self, outline: &[Vec2]) -> Frame {
        let a = self.angle_deg.to_radians();
        let (u, v) = (Vec2::new(a.cos(), a.sin()), Vec2::new(-a.sin(), a.cos()));
        let (mut u_min, mut u_max, mut v_min, mut v_max) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in outline {
            let (pu, pv) = (p.dot(u), p.dot(v));
            (u_min, u_max, v_min, v_max) = (u_min.min(pu), u_max.max(pu), v_min.min(pv), v_max.max(pv));
        }
        Frame { u, v, u_min, u_max, v_min, v_max }
    }

    /// The height of the roof's surface, mm, as the least of these affine functions of a point of the block (drawing units): `terms()[k] = (g, c)` is
    /// `g · p + c`. The planes start at the walls' outline at the eaves' elevation and rise at the slope, so a point beyond the walls (the overhang) is lower,
    /// and the surface is the lowest of the planes: a shed's one, a gable's two, a hip roof's four.
    pub fn height_terms(&self) -> Vec<(Vec2, f64)> {
        let f = self.frame();
        let k = self.units.mm_per_unit;
        // `a · p` in drawing units makes `a · p * k` millimetres.
        let plane = |dir: Vec2, from: f64| {
            let tan = self.pitch_along(dir).to_radians().tan();
            (dir * (tan * k), self.elevation_mm - tan * k * from)
        };
        let (up_v, down_v) = (plane(f.v, f.v_min), plane(-f.v, -f.v_max));
        match self.kind {
            RoofKind::Shed => vec![up_v],
            RoofKind::Gable => vec![up_v, down_v],
            RoofKind::Hip => vec![up_v, down_v, plane(f.u, f.u_min), plane(-f.u, -f.u_max)],
        }
    }

    pub fn label_text(&self) -> String {
        let n = self.count();
        let mut pitches: Vec<String> = self.ways().into_iter().map(|w| self.pitch_unit.text(self.pitch_along(w))).collect();
        pitches.dedup();
        format!("{} {} {} top {:+.2} m", self.name, self.kind.name(), pitches.join(" / "), self.elevation_mm / 1000.0 + n.rise_m)
    }

    /// The outline, the ridge and the hips, the arrows of the falls, and the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        // The roof is drawn on the edge of its eaves; the walls' outline is drawn inside it when the roof stands out beyond it.
        let eaves = self.eaves_outline();
        let f = self.frame_of(&eaves);
        let pts: Vec<(f64, f64)> = eaves.iter().map(|p| (p.x, p.y)).collect();
        let mut pieces = vec![HvacPiece { layer: ROOF_LAYER, kind: poly(&pts, true) }];
        if (0..self.outline.len()).any(|e| self.overhang_of(e) > 0.0) {
            let walls: Vec<(f64, f64)> = self.outline.iter().map(|p| (p.x, p.y)).collect();
            pieces.push(HvacPiece { layer: ROOF_LAYER, kind: poly(&walls, true) });
        }
        let (vm, um) = ((f.v_min + f.v_max) / 2.0, (f.u_min + f.u_max) / 2.0);
        let seg = |a: Vec2, b: Vec2| HvacPiece { layer: ROOF_LAYER, kind: line((a.x, a.y), (b.x, b.y)) };
        // An arrow of a fall: from `at` along `dir`, with a head.
        let size = ((f.u_max - f.u_min).min(f.v_max - f.v_min) / 6.0).max(1e-9);
        let arrow_of = |pieces: &mut Vec<HvacPiece>, at: Vec2, dir: Vec2, size: f64| {
            let tip = at + dir * size;
            let side = Vec2::new(-dir.y, dir.x);
            pieces.push(seg(at, tip));
            pieces.push(seg(tip, tip - dir * (size * 0.3) + side * (size * 0.18)));
            pieces.push(seg(tip, tip - dir * (size * 0.3) - side * (size * 0.18)));
        };
        let arrow = |pieces: &mut Vec<HvacPiece>, at: Vec2, dir: Vec2| arrow_of(pieces, at, dir, size);
        pieces.extend(self.creases(&eaves).iter().map(|c| seg(c.2, c.3)));
        match self.kind {
            _ if !self.own_sides.is_empty() || self.kind == RoofKind::Hip => {
                for (share, t) in self.shares(&eaves).iter().zip(self.height_terms()).filter(|(s, _)| s.len() > 2) {
                    let middle = share.iter().fold(Vec2::ZERO, |m, p| m + *p) / share.len() as f64;
                    let down = -t.0.normalized();
                    let reach = share.iter().map(|p| p.dot(down)).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
                    let size = size.min((reach.1 - reach.0) * 0.5);
                    arrow_of(&mut pieces, middle - down * (size / 2.0), down, size);
                }
            }
            RoofKind::Shed => arrow(&mut pieces, f.at(um, vm + size / 2.0), -f.v),
            RoofKind::Gable | RoofKind::Hip => {
                arrow(&mut pieces, f.at(um, vm - size * 0.4), -f.v);
                arrow(&mut pieces, f.at(um, vm + size * 0.4), f.v);
            }
        }
        pieces.extend(self.trim_pieces());
        if self.show_label {
            let h = self.units.to_units(self.label_height_mm);
            pieces.push(HvacPiece { layer: ROOF_LAYER, kind: label(f.at(um, vm) + Vec2::new(0.0, -1.5 * h), h, self.label_text()) });
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(ROOF_APP, ROOF_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<RoofParams> {
        let p: RoofParams = xdata::from_xdata(ROOF_APP, ROOF_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The roof an object is, when it is a block reference carrying usable data.
pub fn roof_of(e: &crate::Entity) -> Option<RoofParams> {
    match &e.kind {
        EntityKind::Insert(_) => RoofParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

pub(super) fn roof_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        ROOF_LAYER => Some(Color::True(Rgb(0xc0, 0x70, 0x58))),
        super::GUTTER_LAYER => Some(Color::True(Rgb(0x6f, 0x9f, 0xb8))),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a roof over `p.outline` (drawing coordinates).
    pub fn add_roof(&mut self, space: &crate::Space, mut common: crate::Common, mut p: RoofParams) -> Result<crate::Handle> {
        let at = p.outline.first().copied().ok_or_else(|| invalid("A roof needs an outline."))?;
        for v in p.outline.iter_mut() {
            *v -= at;
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(ROOF_APP, &common.xdata, p.to_xdata()?);
        common.layer = ROOF_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(ROOF_LAYER);
        if p.trim.as_ref().is_some_and(|t| t.gutters.is_some()) {
            self.ensure_layer(super::GUTTER_LAYER);
        }
        let insert = crate::Insert { block, insert: v3(at), ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives roof `h` the parameters `p` (outline in the block's coordinates), redrawing it in place.
    pub fn regenerate_roof(&mut self, h: crate::Handle, p: &RoofParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(ROOF_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(ROOF_LAYER);
        if p.trim.as_ref().is_some_and(|t| t.gutters.is_some()) {
            self.ensure_layer(super::GUTTER_LAYER);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, h: f64) -> RoofParams {
        let o = vec![Vec2::new(0.0, 0.0), Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)];
        RoofParams::new("T1", o, HvacUnits::default())
    }

    #[test]
    fn a_slope_is_read_and_written_in_degrees_or_in_percent() {
        let (deg, unit) = PitchUnit::Degrees.read(" 35,5 % ").unwrap();
        assert!(unit == PitchUnit::Percent && (deg.to_radians().tan() - 0.355).abs() < 1e-12);
        assert_eq!(unit.number(deg), "35.5");
        assert_eq!(PitchUnit::Percent.read("30°"), Some((30.0, PitchUnit::Degrees)));
        assert_eq!(unit.read(&unit.number(deg)).map(|r| r.1), Some(unit), "without a sign it stays in its unit");
        assert!(unit.read("steep").is_none() && unit.read("%").is_none());
        let mut r = RoofParams::new("T1", vec![Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 6.0), Vec2::new(0.0, 6.0)], HvacUnits::default());
        (r.pitch_deg, r.pitch_unit) = (deg, unit);
        assert!(r.label_text().contains("35.5 %"), "{}", r.label_text());
    }

    #[test]
    fn a_gable_roof_rises_by_half_its_span_times_the_slope() {
        let r = rect(10000.0, 6000.0);
        let n = r.count();
        // The ridge runs along the first side (10 m); the span across is 6 m: 3 m × tan 30°.
        assert!((n.rise_m - 3.0 * 30f64.to_radians().tan()).abs() < 1e-9, "{n:?}");
        assert!((n.ridge_m - 10.0).abs() < 1e-9 && (n.plan_m2 - 60.0).abs() < 1e-9);
        assert!((n.area_m2 - 60.0 / 30f64.to_radians().cos()).abs() < 1e-9);
    }

    #[test]
    fn a_hip_roof_shortens_its_ridge_by_the_span_and_a_shed_has_none() {
        let mut r = rect(10000.0, 6000.0);
        r.kind = RoofKind::Hip;
        let n = r.count();
        assert!((n.ridge_m - 4.0).abs() < 1e-9, "10 - 6: {n:?}");
        r.kind = RoofKind::Shed;
        let n = r.count();
        assert!(n.ridge_m == 0.0 && (n.rise_m - 6.0 * 30f64.to_radians().tan()).abs() < 1e-9, "{n:?}");
        // A square hip roof is a pyramid: no ridge.
        let mut p = rect(6000.0, 6000.0);
        p.kind = RoofKind::Hip;
        assert_eq!(p.count().ridge_m, 0.0);
    }

    #[test]
    fn each_kind_draws_and_keeps_its_data() {
        for kind in RoofKind::ALL {
            let mut r = rect(8000.0, 5000.0);
            r.kind = kind;
            let pieces = r.generate().unwrap();
            let lines = pieces.iter().filter(|p| matches!(p.kind, EntityKind::Line(_))).count();
            // Shed: 3 (an arrow). Gable: ridge + 2 arrows. Hip: ridge + 4 hips + an arrow for each of its 4 slopes.
            assert_eq!(
                lines,
                match kind {
                    RoofKind::Shed => 3,
                    RoofKind::Gable => 7,
                    RoofKind::Hip => 17,
                },
                "{kind:?}"
            );
            assert_eq!(RoofParams::from_xdata(&r.to_xdata().unwrap()), Some(r));
        }
    }

    #[test]
    fn a_ridge_stays_over_the_outline_whatever_its_shape() {
        let roof = |pts: &[(f64, f64)], kind: RoofKind, angle: f64| {
            let o = pts.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
            RoofParams { kind, angle_deg: angle, show_label: false, ..RoofParams::new("T1", o, HvacUnits::default()) }
        };
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
        // A U, its notch up then down: the ridge stops on each side of the notch.
        let u =
            [(0.0, 0.0), (10000.0, 0.0), (10000.0, 8000.0), (7000.0, 8000.0), (7000.0, 2000.0), (3000.0, 2000.0), (3000.0, 8000.0), (0.0, 8000.0)];
        for turned in [false, true] {
            let o: Vec<_> = u.iter().map(|&(x, y)| if turned { (10000.0 - x, 8000.0 - y) } else { (x, y) }).collect();
            let r = roof(&o, RoofKind::Gable, 0.0);
            assert!(close(r.count().ridge_m, 6.0), "{:?}", r.count());
            let level =
                |p: &HvacPiece| matches!(&p.kind, EntityKind::Line(l) if close(l.a.y, 4000.0) && close(l.b.y, 4000.0) && !close(l.a.x, l.b.x));
            assert_eq!(r.generate().unwrap().iter().filter(|p| level(p)).count(), 2);
        }
        // Four slopes over a house whose first side is the short one: the ridge goes along the long one.
        let n = roof(&[(0.0, 0.0), (6000.0, 0.0), (6000.0, 10000.0), (0.0, 10000.0)], RoofKind::Hip, 0.0).count();
        assert!(close(n.ridge_m, 4.0), "{n:?}");
        // Nothing of the ridge nor of the hips leaves a triangle.
        let t = [(0.0, 0.0), (10000.0, 0.0), (0.0, 6000.0)];
        let r = roof(&t, RoofKind::Hip, 0.0);
        assert!(close(r.count().ridge_m, 2.0), "{:?}", r.count());
        let inside = |q: Vec2| q.x / 10000.0 + q.y / 6000.0 < 1.0 + 1e-6;
        assert!(r.creases(&r.outline).iter().all(|c| inside(c.2) && inside(c.3)));
    }

    #[test]
    fn a_slope_taken_back_from_any_of_its_sides_is_taken_back() {
        let l = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 4000.0), (4000.0, 4000.0), (4000.0, 8000.0), (0.0, 8000.0)];
        let mut r = RoofParams::new("T1", l.iter().map(|&(x, y)| Vec2::new(x, y)).collect(), HvacUnits::default());
        r.set_side(2, |s| s.pitch_deg = Some(45.0));
        r.set_side(4, |s| s.overhang_mm = Some(300.0));
        assert_eq!((r.pitch_of(2), r.pitch_of(4)), (Some(45.0), Some(45.0)), "an overhang leaves the slope alone");
        r.set_side(4, |s| s.pitch_deg = None);
        assert_eq!((r.pitch_of(2), r.overhang_of(4)), (Some(30.0), 300.0));
    }

    #[test]
    fn hostile_roofs_are_refused() {
        let mut r = rect(8000.0, 5000.0);
        for pitch in [f64::NAN, 0.0, 90.0, -3.0] {
            r.pitch_deg = pitch;
            assert!(r.validate().is_err());
        }
        r.pitch_deg = 30.0;
        r.angle_deg = f64::INFINITY;
        assert!(r.validate().is_err());
        let flat = RoofParams::new("T", vec![Vec2::new(0.0, 0.0), Vec2::new(1000.0, 0.0), Vec2::new(2000.0, 0.0)], HvacUnits::default());
        assert!(flat.validate().is_err());
    }
}

#[cfg(test)]
mod overhang_tests {
    use super::*;

    fn rect(w: f64, h: f64, overhang: f64) -> RoofParams {
        let o = vec![Vec2::new(0.0, 0.0), Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)];
        RoofParams { overhang_mm: overhang, ..RoofParams::new("T1", o, HvacUnits::default()) }
    }

    #[test]
    fn the_edge_of_the_roof_is_the_outline_moved_out_all_round_whatever_its_direction() {
        let mut r = rect(10000.0, 6000.0, 500.0);
        let e = r.eaves_outline();
        let (xs, ys): (Vec<f64>, Vec<f64>) = e.iter().map(|p| (p.x, p.y)).unzip();
        let ext = |v: &[f64]| (v.iter().cloned().fold(f64::MAX, f64::min), v.iter().cloned().fold(f64::MIN, f64::max));
        assert_eq!((ext(&xs), ext(&ys)), ((-500.0, 10500.0), (-500.0, 6500.0)));
        // Clockwise gives the same edge.
        r.outline.reverse();
        let e2 = r.eaves_outline();
        let (xs2, ys2): (Vec<f64>, Vec<f64>) = e2.iter().map(|p| (p.x, p.y)).unzip();
        assert_eq!((ext(&xs2), ext(&ys2)), ((-500.0, 10500.0), (-500.0, 6500.0)));
        // An L-shaped outline moves out on every side, its inner corner too.
        let l = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(8000.0, 0.0),
            Vec2::new(8000.0, 4000.0),
            Vec2::new(4000.0, 4000.0),
            Vec2::new(4000.0, 8000.0),
            Vec2::new(0.0, 8000.0),
        ];
        let o = offset_outline(&l, 500.0);
        assert!(o.contains(&Vec2::new(-500.0, -500.0)) && o.contains(&Vec2::new(8500.0, 4500.0)) && o.contains(&Vec2::new(4500.0, 4500.0)), "{o:?}");
        assert!(shoelace(&o).abs() > shoelace(&l).abs());
    }

    #[test]
    fn the_roof_covers_its_edge_the_ridge_runs_to_it_and_the_top_stays_where_the_walls_give_it() {
        let (plain, over) = (rect(10000.0, 6000.0, 0.0), rect(10000.0, 6000.0, 500.0));
        let (a, b) = (plain.count(), over.count());
        // 11 m x 7 m is roofed instead of 10 m x 6 m, along a ridge of 11 m; the rise is from the walls' 6 m span.
        assert!((b.plan_m2 - 77.0).abs() < 1e-9 && (b.ridge_m - 11.0).abs() < 1e-9, "{b:?}");
        assert!((b.rise_m - a.rise_m).abs() < 1e-12);
        assert!((b.area_m2 - 77.0 / 30f64.to_radians().cos()).abs() < 1e-9);
        assert_eq!(plain.label_text().replace("T1", ""), over.label_text().replace("T1", ""), "the top is the same");
        // A hip roof's ridge does not move: its hips start at the corners of the edge.
        let (mut h0, mut h1) = (plain.clone(), over.clone());
        (h0.kind, h1.kind) = (RoofKind::Hip, RoofKind::Hip);
        assert!((h0.count().ridge_m - h1.count().ridge_m).abs() < 1e-9);
        // The walls' outline is drawn inside the edge, and the data keeps the overhang.
        let polys = |r: &RoofParams| r.generate().unwrap().iter().filter(|p| matches!(p.kind, EntityKind::LwPolyline(_))).count();
        assert_eq!((polys(&plain), polys(&over)), (1, 2));
        assert_eq!(RoofParams::from_xdata(&over.to_xdata().unwrap()), Some(over.clone()));
        // Without one, the data is what it was before the overhang existed.
        assert!(!String::from_utf8_lossy(&serde_json::to_vec(&plain).unwrap()).contains("overhang"));
    }

    #[test]
    fn an_overhang_beyond_the_limits_is_refused() {
        for v in [-1.0, f64::NAN, MAX_OVERHANG_MM + 1.0, f64::INFINITY] {
            assert!(rect(8000.0, 5000.0, v).validate().is_err(), "{v}");
        }
        assert!(rect(8000.0, 5000.0, MAX_OVERHANG_MM).validate().is_ok());
    }
}
