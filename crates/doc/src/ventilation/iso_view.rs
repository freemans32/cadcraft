//! The isometric view of a network of pipes or ducts, with its sizes, lengths and altitudes: a picture beside the plan that follows it. The three
//! directions are drawn at their true length (30 degrees to the right, 30 to the left, up), so it is measured along them at the plan's scale.
//!
//! It is one block reference that keeps the runs it shows: the ones chosen, or every run joined to the first. A change of altitude between two runs that
//! meet is drawn as the vertical pipe it asks for, with its height.

use std::collections::BTreeSet;

use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::part::{circle, line};
use super::{HvacPiece, HvacUnits, check_label_height, invalid, label, v3, xdata};
use crate::{Common, Drawing, EntityKind, Handle, RawTag, Result, Space};

/// The registered application name of a view's extended data, and its layer (the lines are on the layers of their runs).
pub const ISO_VIEW_APP: &str = "CADCRAFT_ISOVIEW";
pub const ISO_VIEW_LAYER: &str = "M-ISOM";
const XDATA_FORMAT: &str = "ISOVIEW1";
/// Most runs a view shows.
const MAX_RUNS: usize = 800;
/// Two ends nearer than this meet, mm; the wider run's own width when that is more.
const MEET_MM: f64 = 10.0;
const MEET_WIDTHS: f64 = 0.75;
/// A change of altitude smaller than this is not drawn, mm.
const LEAST_RISE_MM: f64 = 5.0;
/// The width of a character for its height, to keep the texts apart.
const CHAR: f64 = 0.8;

fn default_label_mm() -> f64 {
    100.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsoViewParams {
    /// The runs shown, by handle. For the whole network, the ones of its last drawing: it is read again from the first that is still there.
    pub runs: Vec<String>,
    /// Every run joined to the first is shown, the ones drawn later too.
    #[serde(default)]
    pub whole: bool,
    /// The corner it is seen from: quarters of a turn, 0 to 3.
    #[serde(default)]
    pub turn: u8,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

impl IsoViewParams {
    pub fn new(runs: &[Handle], whole: bool, units: HvacUnits) -> IsoViewParams {
        let runs = runs.iter().take(if whole { 1 } else { usize::MAX }).map(|h| h.hex()).collect();
        IsoViewParams { runs, whole, turn: 0, label_height_mm: default_label_mm(), units }
    }

    pub fn validate(&self) -> Result<()> {
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.runs.is_empty() || self.runs.len() > MAX_RUNS {
            return Err(invalid(format!("An isometric view shows 1 to {MAX_RUNS} runs.")));
        }
        if self.turn > 3 {
            return Err(invalid("The view is turned by 0 to 3 quarters."));
        }
        Ok(())
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(ISO_VIEW_APP, XDATA_FORMAT, self)
    }
}

/// The settings of the isometric view `e` is, when it is one.
pub fn iso_view_of(e: &crate::Entity) -> Option<IsoViewParams> {
    let p: IsoViewParams = xdata::from_xdata(ISO_VIEW_APP, XDATA_FORMAT, &e.common.xdata)?;
    p.validate().is_ok().then_some(p)
}

/// What a view was made of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IsoViewSummary {
    pub runs: usize,
    /// The vertical lengths drawn where the altitude changes.
    pub rises: usize,
    /// The runs with no altitude: drawn at the one of a run they meet, else at zero.
    pub no_altitude: usize,
    /// The length of the runs and the rises, m.
    pub length_m: f64,
}

/// A run in space, mm.
struct Line3 {
    handle: Handle,
    /// Its network: only runs of the same one, on the same storey, are joined.
    kind: (bool, u8, u8, u64),
    a: Vec2,
    b: Vec2,
    levels: Option<(f64, f64)>,
    width: f64,
    layer: &'static str,
    size: String,
    length_m: f64,
}

impl Line3 {
    fn end(&self, second: bool) -> Vec2 {
        if second { self.b } else { self.a }
    }

    fn level_at(&self, share: f64) -> Option<f64> {
        self.levels.map(|(a, b)| a + (b - a) * share)
    }

    /// Where along the run, 0 to 1, a point is when it is on it.
    fn share_of(&self, p: Vec2, width: f64) -> Option<f64> {
        let reach = MEET_MM.max(MEET_WIDTHS * self.width.max(width));
        if p.near(self.a, reach) {
            return Some(0.0);
        }
        if p.near(self.b, reach) {
            return Some(1.0);
        }
        let along = self.b - self.a;
        let t = (p - self.a).dot(along) / along.dot(along).max(1e-9);
        ((0.0..=1.0).contains(&t) && p.near(self.a + along * t, reach)).then_some(t)
    }

    fn joins(&self, o: &Line3) -> bool {
        self.kind == o.kind
            && [false, true].iter().any(|k| o.share_of(self.end(*k), self.width).is_some() || self.share_of(o.end(*k), o.width).is_some())
    }
}

/// A part in the line of the pipes (a valve, a pump) or a unit at the end of a run, mm: where it is, and what it is called.
struct Bridge {
    at: Vec2,
    name: String,
    along: Vec2,
    half: Vec2,
}

impl Bridge {
    fn holds(&self, p: Vec2, width: f64) -> bool {
        let (d, reach) = (p - self.at, MEET_MM.max(MEET_WIDTHS * width));
        d.dot(self.along).abs() <= self.half.x + reach && d.dot(self.along.perp()).abs() <= self.half.y + reach
    }

    /// Whether it is between the two runs.
    fn between(&self, a: &Line3, b: &Line3) -> bool {
        let on = |r: &Line3| self.holds(r.a, r.width) || self.holds(r.b, r.width);
        a.kind == b.kind && on(a) && on(b)
    }
}

/// A vertical length at a point.
struct Rise {
    at: Vec2,
    low: f64,
    high: f64,
    run: usize,
}

/// The altitudes of the runs that have none: the one of a run they meet, step by step, else zero. How many had none.
fn fill_levels(runs: &mut [Line3], bridges: &[Bridge]) -> usize {
    let mut left: Vec<usize> = (0..runs.len()).filter(|i| runs.get(*i).is_some_and(|r| r.levels.is_none())).collect();
    let missing = left.len();
    loop {
        let found: Vec<(usize, f64)> = left
            .iter()
            .filter_map(|i| {
                let r = runs.get(*i)?;
                let met = |o: &Line3| {
                    let onto = [false, true].iter().find_map(|k| o.share_of(r.end(*k), r.width));
                    let from = || [false, true].iter().find(|k| r.share_of(o.end(**k), o.width).is_some()).map(|k| f64::from(u8::from(*k)));
                    // On the other side of a valve.
                    let through = || {
                        let b = bridges.iter().find(|b| b.between(r, o))?;
                        Some(f64::from(u8::from(!b.holds(o.a, o.width))))
                    };
                    (o.kind == r.kind).then(|| onto.or_else(from)).flatten().or_else(through).and_then(|t| o.level_at(t))
                };
                runs.iter().find_map(met).map(|z| (*i, z))
            })
            .collect();
        if found.is_empty() {
            break;
        }
        for (i, z) in &found {
            if let Some(r) = runs.get_mut(*i) {
                r.levels = Some((*z, *z));
            }
        }
        left.retain(|i| !found.iter().any(|(k, _)| k == i));
    }
    for i in left {
        if let Some(r) = runs.get_mut(i) {
            r.levels = Some((0.0, 0.0));
        }
    }
    missing
}

/// The vertical lengths where an end of a run meets another at another altitude.
fn rises(runs: &[Line3]) -> Vec<Rise> {
    let mut out: Vec<Rise> = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        for k in [false, true] {
            let (at, Some(z)) = (r.end(k), r.level_at(f64::from(u8::from(k)))) else { continue };
            // From this end to the nearest altitude it meets: the others are reached from there.
            let met = runs
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != i && o.kind == r.kind)
                .filter_map(|(_, o)| o.share_of(at, r.width).and_then(|t| o.level_at(t)));
            let Some(other) = met.min_by(|a, b| (a - z).abs().total_cmp(&(b - z).abs())).filter(|o| (o - z).abs() > LEAST_RISE_MM) else { continue };
            let (low, high) = (z.min(other), z.max(other));
            let same = |x: &Rise| {
                x.at.near(at, MEET_MM.max(MEET_WIDTHS * r.width)) && (x.low - low).abs() < LEAST_RISE_MM && (x.high - high).abs() < LEAST_RISE_MM
            };
            if !out.iter().any(same) {
                out.push(Rise { at, low, high, run: i });
            }
        }
    }
    out
}

/// The point of the picture a place is seen at, from the corner `turn`.
fn seen(turn: u8, p: Vec2, z: f64) -> Vec2 {
    let p = (0..turn).fold(p, |q, _| q.perp());
    let (sin, cos) = std::f64::consts::FRAC_PI_6.sin_cos();
    Vec2::new((p.x - p.y) * cos, (p.x + p.y) * sin + z)
}

/// The texts of a picture, put where they do not write over one another or over a line.
struct Labels {
    height: f64,
    taken: Vec<(Vec2, Vec2)>,
    lines: Vec<(Vec2, Vec2)>,
    pieces: Vec<HvacPiece>,
}

impl Labels {
    fn free(&self, low: Vec2, high: Vec2) -> bool {
        !self.taken.iter().any(|(l, h)| low.x < h.x && l.x < high.x && low.y < h.y && l.y < high.y)
    }

    /// Whether a line passes through the text.
    fn struck(&self, text: &str, at: Vec2, angle: f64) -> bool {
        let (w, h) = self.sides(text);
        self.lines.iter().any(|(a, b)| {
            let (a, b) = ((*a - at).rotate(-angle), (*b - at).rotate(-angle));
            // What of the line is left between the two sides, then between the two others.
            let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
            for (p, d, half) in [(a.x, b.x - a.x, w), (a.y, b.y - a.y, h)] {
                if d.abs() < 1e-9 {
                    if p.abs() > half {
                        return false;
                    }
                    continue;
                }
                let (u, v) = ((-half - p) / d, (half - p) / d);
                (t0, t1) = (t0.max(u.min(v)), t1.min(u.max(v)));
            }
            t0 < t1
        })
    }

    /// Half the width and half the height of a text.
    fn sides(&self, text: &str) -> (f64, f64) {
        (text.chars().count() as f64 * self.height * CHAR / 2.0, self.height * 0.6)
    }

    fn half(&self, text: &str, angle: f64) -> Vec2 {
        let (w, h) = self.sides(text);
        let (s, c) = (angle.sin().abs(), angle.cos().abs());
        Vec2::new(w * c + h * s, w * s + h * c)
    }

    /// Writes `text` at the first of the places that is free, else at the first.
    fn write(&mut self, text: &str, places: &[(Vec2, f64)]) {
        let is_free = |(at, angle): &&(Vec2, f64)| {
            let half = self.half(text, *angle);
            self.free(*at - half, *at + half) && !self.struck(text, *at, *angle)
        };
        let Some((at, angle)) = places.iter().find(is_free).or(places.first()).copied() else { return };
        let half = self.half(text, angle);
        self.taken.push((at - half, at + half));
        let mut kind = label(at, self.height, text.to_string());
        if let EntityKind::Text(t) = &mut kind {
            t.rotation = angle;
        }
        self.pieces.push(HvacPiece { layer: ISO_VIEW_LAYER, kind });
    }

    /// Writes `text` along the line from `a` to `b`, above or below it, or beside it when it is too short.
    fn along(&mut self, text: &str, a: Vec2, b: Vec2) {
        let long = a.dist(b);
        let width = text.chars().count() as f64 * self.height * CHAR;
        let (a, b) = if b.x < a.x - 1e-6 || ((b.x - a.x).abs() <= 1e-6 && b.y < a.y) { (b, a) } else { (a, b) };
        let way = (b - a).normalized();
        let aside = way.perp() * self.height;
        let mut places = Vec::new();
        if width <= long {
            for t in [0.5, 0.35, 0.65, 0.2, 0.8] {
                let at = a.lerp(b, t);
                places.extend([(at + aside, way.angle()), (at - aside, way.angle())]);
            }
        } else {
            let mid = a.lerp(b, 0.5);
            let off = Vec2::new(width / 2.0 + self.height, 0.0);
            let lift = Vec2::new(0.0, self.height * 1.5);
            places.extend([mid + off, mid - off, mid + off + lift, mid - off - lift, mid + off - lift, mid - off + lift].map(|p| (p, 0.0)));
        }
        self.write(text, &places);
    }

    /// Writes an altitude beside a point.
    fn altitude(&mut self, z: f64, at: Vec2) {
        self.beside(&format!("{:+.2}", z / 1000.0), at);
    }

    fn beside(&mut self, text: &str, at: Vec2) {
        let (x, y) = (text.chars().count() as f64 * self.height * CHAR / 2.0 + self.height, self.height * 1.2);
        self.write(text, &[(x, 0.0), (-x, 0.0), (x, y), (x, -y), (-x, y), (-x, -y)].map(|(x, y)| (at + Vec2::new(x, y), 0.0)));
    }
}

impl Drawing {
    /// The parts in the line of the pipes on `storeys`.
    fn iso_bridges(&self, units: HvacUnits, storeys: &[u64]) -> Vec<Bridge> {
        let mm = units.mm_per_unit;
        let of = |b: super::pipe_network::Equip| {
            let (_, part) = b.part?;
            let name = if part.name.trim().is_empty() { part.kind.name().to_string() } else { part.name.trim().to_string() };
            Some(Bridge { at: b.centre * mm, name, along: Vec2::from_angle(b.rotation), half: Vec2::new(b.half_length, b.half_width) * mm })
        };
        self.part_bridges().into_iter().filter(|b| storeys.contains(&b.storey)).filter_map(of).collect()
    }

    /// The units on `storeys` the runs end on, with what is written of each: its name, the flow of an air terminal.
    fn iso_units(&self, storeys: &[u64]) -> Vec<Bridge> {
        let of = |e: &crate::Entity| {
            let EntityKind::Insert(i) = &e.kind else { return None };
            let along = Vec2::from_angle(i.rotation);
            // (the insertion point of a fixture is on its wall)
            let (name, units, width, depth, back) = if let Some(p) = super::equipment_of(e) {
                (p.name, p.units, p.length_mm, p.width_mm, 0.0)
            } else if let Some(p) = super::ahu_of(e) {
                (p.name, p.units, p.width_mm, p.depth_mm, 0.0)
            } else if let Some(p) = super::sanitary_of(e) {
                let name = if p.name.trim().is_empty() { p.kind.code().to_string() } else { p.name };
                (name, p.units, p.width_mm, p.depth_mm, p.depth_mm / 2.0)
            } else {
                let t = super::ducted_terminal_of(e)?;
                (format!("{:.0} m³/h", t.flow_m3h), t.units, t.model.width_mm, t.model.depth_mm, 0.0)
            };
            let at = Vec2::new(i.insert.x, i.insert.y) * units.mm_per_unit - along.perp() * (back * i.scale.y);
            let half = Vec2::new(width * i.scale.x.abs(), depth * i.scale.y.abs()) / 2.0;
            (!name.trim().is_empty()).then_some(Bridge { at, name, along, half })
        };
        self.model.iter().filter(|e| storeys.contains(&crate::storey_key(&e.common.xdata))).filter_map(|e| of(e)).collect()
    }

    /// The run `h` is, in space.
    fn line3(&self, h: Handle) -> Option<Line3> {
        let storey = crate::storey_key(&self.entity(h)?.common.xdata);
        if let Some((p, a, b)) = self.pipe_ends(h) {
            let mm = p.units.mm_per_unit;
            return Some(Line3 {
                handle: h,
                kind: (true, p.service as u8, if p.service.has_legs() { p.leg as u8 } else { 0 }, storey),
                a: a * mm,
                b: b * mm,
                levels: p.level_mm.map(|z| (z, p.end_level_mm.unwrap_or(z))),
                width: p.plan_width_mm(),
                layer: p.layer(),
                size: p.size_text(),
                length_m: p.length_m(),
            });
        }
        let (p, a, b) = self.duct_ends(h)?;
        let mm = p.units.mm_per_unit;
        Some(Line3 {
            handle: h,
            kind: (false, p.air as u8, 0, storey),
            a: a * mm,
            b: b * mm,
            levels: p.altitude_mm().map(|z| (z, p.end_level_mm.unwrap_or(z))),
            width: p.plan_width_mm(),
            layer: p.layer(),
            size: p.size_label(),
            length_m: p.length_m(),
        })
    }

    /// The runs a view shows as they are now; none when they are gone.
    fn iso_runs(&self, p: &IsoViewParams, bridges: &[Bridge]) -> Vec<Line3> {
        let chosen = p.runs.iter().filter_map(|h| Handle::parse_hex(h)).filter_map(|h| self.line3(h).map(|r| (h, r)));
        if !p.whole {
            return chosen.map(|(_, r)| r).collect();
        }
        let Some((seed, first)) = chosen.into_iter().next() else { return Vec::new() };
        let mut left: Vec<Line3> =
            self.model.iter().filter(|e| e.handle != seed).filter_map(|e| self.line3(e.handle)).filter(|r| r.kind == first.kind).collect();
        let mut out = vec![first];
        let mut next = 0;
        while let Some(r) = out.get(next) {
            let (joined, others): (Vec<Line3>, Vec<Line3>) = left.into_iter().partition(|o| r.joins(o) || bridges.iter().any(|b| b.between(r, o)));
            out.extend(joined);
            left = others;
            next += 1;
        }
        out
    }

    /// The picture of a view, its lower left corner at the origin.
    pub fn iso_view_pieces(&self, p: &IsoViewParams) -> Result<(IsoViewSummary, Vec<HvacPiece>)> {
        self.iso_view_drawn(p).map(|(_, summary, pieces)| (summary, pieces))
    }

    /// The same with the settings to keep: a view of the whole network remembers the runs it showed.
    fn iso_view_drawn(&self, p: &IsoViewParams) -> Result<(IsoViewParams, IsoViewSummary, Vec<HvacPiece>)> {
        p.validate()?;
        let storeys: Vec<u64> =
            p.runs.iter().filter_map(|h| self.entity(Handle::parse_hex(h)?)).map(|e| crate::storey_key(&e.common.xdata)).collect();
        let bridges = self.iso_bridges(p.units, &storeys);
        let mut runs = self.iso_runs(p, &bridges);
        if runs.is_empty() {
            return Err(invalid("The isometric view shows ducts and pipes: choose at least one."));
        }
        if runs.len() > MAX_RUNS {
            return Err(invalid(format!("An isometric view shows 1 to {MAX_RUNS} runs.")));
        }
        let no_altitude = fill_levels(&mut runs, &bridges);
        let rises = rises(&runs);
        let at = |q: Vec2, z: f64| seen(p.turn, q, z);
        let mut lines: Vec<(&'static str, Vec2, Vec2, String)> = Vec::new();
        for r in &rises {
            let Some(run) = runs.get(r.run) else { continue };
            lines.push((run.layer, at(r.at, r.low), at(r.at, r.high), format!("{}  {:.2} m", run.size, (r.high - r.low) / 1000.0)));
        }
        let mut levels: Vec<(f64, Vec2)> = Vec::new();
        let units = self.iso_units(&storeys);
        let mut ends: Vec<(&str, Vec2)> = Vec::new();
        let mut parts: Vec<(&Bridge, f64, &Line3)> = Vec::new();
        for (i, r) in runs.iter().enumerate() {
            let (z0, z1) = r.levels.unwrap_or_default();
            let (a, b) = (at(r.a, z0), at(r.b, z1));
            lines.push((r.layer, a, b, format!("{}  {:.2} m", r.size, r.length_m)));
            if r.kind.0 {
                for b in &bridges {
                    if let Some(t) = [false, true].iter().find(|k| b.holds(r.end(**k), r.width)).map(|k| f64::from(u8::from(*k))) {
                        parts.push((b, z0 + (z1 - z0) * t, r));
                    }
                }
            }
            // The altitude is written where a run is free, and at each end of a rise.
            for (k, z, seen_at) in [(false, z0, a), (true, z1, b)] {
                let free = !runs.iter().enumerate().any(|(j, o)| j != i && o.kind == r.kind && o.share_of(r.end(k), r.width).is_some());
                if free && !bridges.iter().any(|b| b.holds(r.end(k), r.width)) {
                    levels.push((z, seen_at));
                    let on = units.iter().filter(|u| u.holds(r.end(k), r.width));
                    ends.extend(on.min_by(|u, v| u.at.dist(r.end(k)).total_cmp(&v.at.dist(r.end(k)))).map(|u| (u.name.as_str(), seen_at)));
                }
            }
        }
        // A part is drawn once, as a bow tie in the line of its pipe, which it closes.
        let mut drawn: Vec<Vec2> = Vec::new();
        let mut names = Vec::new();
        for (b, z, r) in parts {
            if drawn.iter().any(|q| q.near(b.at, MEET_MM)) {
                continue;
            }
            drawn.push(b.at);
            let half = b.along * b.half.x.max(p.label_height_mm * 0.6);
            let side = b.along.perp() * (p.label_height_mm * 0.5);
            let q = |v: Vec2| at(b.at + v, z);
            for (from, to) in [(-half - side, -half + side), (-half + side, half - side), (half - side, half + side), (half + side, -half - side)] {
                lines.push((r.layer, q(from), q(to), String::new()));
            }
            names.push((b.name.as_str(), at(b.at, z)));
        }
        for r in &rises {
            levels.extend([(r.low, at(r.at, r.low)), (r.high, at(r.at, r.high))]);
        }
        let mut done = BTreeSet::new();
        levels.retain(|(z, q)| done.insert([z.round() as i64, (q.x / MEET_MM).round() as i64, (q.y / MEET_MM).round() as i64]));
        let mut labels =
            Labels { height: p.label_height_mm, taken: Vec::new(), lines: lines.iter().map(|l| (l.1, l.2)).collect(), pieces: Vec::new() };
        for (_, a, b, text) in lines.iter().filter(|l| !l.3.is_empty()) {
            labels.along(text, *a, *b);
        }
        for (name, q) in ends.into_iter().chain(names) {
            labels.beside(name, q);
        }
        for (z, q) in &levels {
            labels.altitude(*z, *q);
        }
        let mut pieces: Vec<HvacPiece> = lines.iter().map(|(layer, a, b, _)| HvacPiece { layer, kind: line((a.x, a.y), (b.x, b.y)) }).collect();
        pieces.extend(levels.iter().map(|(_, q)| HvacPiece { layer: ISO_VIEW_LAYER, kind: circle((q.x, q.y), p.label_height_mm / 5.0) }));
        let corners = labels.taken.iter().copied().chain(lines.iter().map(|(_, a, b, _)| (a.min(*b), a.max(*b))));
        let low = corners.fold(Vec2::new(f64::MAX, f64::MAX), |l, (a, _)| l.min(a));
        pieces.extend(labels.pieces);
        let summary = IsoViewSummary {
            runs: runs.len(),
            rises: rises.len(),
            no_altitude,
            length_m: runs.iter().map(|r| r.length_m).sum::<f64>() + rises.iter().map(|r| (r.high - r.low) / 1000.0).sum::<f64>(),
        };
        for x in &mut pieces {
            place(&mut x.kind, low, p.units);
        }
        let mut kept = p.clone();
        if p.whole {
            kept.runs = runs.iter().map(|r| r.handle.hex()).collect();
        }
        Ok((kept, summary, pieces))
    }

    /// Adds a view with its lower left corner at `at`.
    pub fn add_iso_view(&mut self, space: &Space, mut common: Common, p: &IsoViewParams, at: Vec2) -> Result<(Handle, IsoViewSummary)> {
        if !at.is_finite() {
            return Err(invalid("An isometric view needs a usable place."));
        }
        let (kept, summary, pieces) = self.iso_view_drawn(p)?;
        common.xdata = xdata::replace(ISO_VIEW_APP, &common.xdata, kept.to_xdata()?);
        common.layer = ISO_VIEW_LAYER.into();
        self.ensure_layer(ISO_VIEW_LAYER);
        let block = self.hvac_block(pieces, &common.layer);
        let h = self.add(space, common, EntityKind::Insert(crate::Insert { block, insert: v3(at), ..Default::default() }))?;
        Ok((h, summary))
    }

    /// Redraws view `h` with the settings `p`.
    pub fn regenerate_iso_view(&mut self, h: Handle, p: &IsoViewParams) -> Result<IsoViewSummary> {
        let (kept, summary, pieces) = self.iso_view_drawn(p)?;
        let old = self.entity(h).ok_or(crate::DocError::NoEntity(h))?.common.xdata.clone();
        let tags = xdata::replace(ISO_VIEW_APP, &old, kept.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        Ok(summary)
    }

    /// Whether model space has isometric views and something they show was added, changed or erased since `before` (an older state of this drawing).
    pub fn iso_views_touched_since(&self, before: &Drawing) -> bool {
        let shown = |e: &crate::Entity| {
            matches!(e.kind, EntityKind::Insert(_))
                && (super::pipe_of(e).is_some()
                    || super::duct_of(e).is_some()
                    || super::part_of(e).is_some()
                    || super::equipment_of(e).is_some()
                    || super::ahu_of(e).is_some()
                    || super::sanitary_of(e).is_some()
                    || super::ducted_terminal_of(e).is_some())
        };
        self.model.iter().any(|e| iso_view_of(e).is_some()) && self.model.changes_since(&before.model).any(|e| shown(e))
    }

    /// Redraws the isometric views of model space from the runs as they are now. A view whose runs are gone is left as it is.
    pub fn refresh_iso_views(&mut self) {
        let views: Vec<(Handle, IsoViewParams)> = self.model.iter().filter_map(|e| iso_view_of(e).map(|p| (e.handle, p))).collect();
        for (h, p) in views {
            let _ = self.regenerate_iso_view(h, &p);
        }
    }
}

/// Moves a piece drawn in mm so that `low` is the origin, in drawing units.
fn place(kind: &mut EntityKind, low: Vec2, units: HvacUnits) {
    let to = |p: &mut Vec3| (p.x, p.y) = (units.to_units(p.x - low.x), units.to_units(p.y - low.y));
    match kind {
        EntityKind::Line(l) => {
            to(&mut l.a);
            to(&mut l.b);
        }
        EntityKind::Circle(c) => {
            to(&mut c.center);
            c.radius = units.to_units(c.radius);
        }
        EntityKind::Text(t) => {
            to(&mut t.insert);
            if let Some(a) = &mut t.align_pt {
                to(a);
            }
            t.height = units.to_units(t.height);
        }
        _ => {}
    }
}
