//! The radiators: how one is drawn and connected, and where the ones a heating load asks for go in their rooms: under the windows first, where the
//! cold comes down, else along the longest free wall.

use cadcraft_geom::{Bounds2, Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::equipment::EQUIPMENT_PIECE;
use super::{EquipmentKind, EquipmentModel, HeatLoad, HvacPiece, HvacUnits, equipment_of, invalid, sanitary_of, v3};
use crate::{Drawing, EntityKind, Handle, Line, OpeningKind, OpeningParams, Result};

/// Between a radiator and its wall, and between its ends and what is beside it, mm.
const BEHIND_MM: f64 = 40.0;
const BESIDE_MM: f64 = 100.0;
/// Left free above a radiator, under the sill, mm.
const ABOVE_MM: f64 = 50.0;
/// How far the middle of a window may be from the face of the room's wall, mm: the thickness of an old wall.
const WALL_MM: f64 = 700.0;
/// The lengths made, mm.
const STEP_MM: f64 = 100.0;
const SHORTEST_MM: f64 = 400.0;
const LONGEST_MM: f64 = 3000.0;
/// Under a window a radiator may be longer than it by this much, mm.
const OVER_WINDOW_MM: f64 = 400.0;

/// How a radiator is connected, seen from the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RadiatorSide {
    #[default]
    Left,
    Right,
    /// Flow and return at the bottom, in the middle.
    Below,
}

/// A radiator's connections and its catalogue power.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadiatorFit {
    pub side: RadiatorSide,
    /// Between the flow and the return, mm.
    pub centres_mm: f64,
    /// Whether it has a thermostatic valve.
    pub valve: bool,
    /// Its power as catalogues give it (75/65 °C in a room at 20 °C), W.
    pub dt50_w: Option<f64>,
}

impl RadiatorFit {
    /// A new radiator of `kw` at ΔT 50 K, `height_mm` high.
    pub fn of(kw: Option<f64>, height_mm: f64) -> RadiatorFit {
        RadiatorFit { side: RadiatorSide::Left, centres_mm: (height_mm - 50.0).max(50.0), valve: true, dt50_w: kw.map(|k| k * 1000.0) }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let power = self.dt50_w.is_none_or(|w| w.is_finite() && w > 0.0 && w <= 1.0e6);
        if !(self.centres_mm.is_finite() && (30.0..=3000.0).contains(&self.centres_mm) && power) {
            return Err(invalid("A radiator's connections are 30 to 3000 mm apart and its power is more than 0 W."));
        }
        Ok(())
    }
}

/// The steel panels of a radiator (EN 442 names them by their panels and their fins): its thickness, mm, and about what a metre of it, 600 mm
/// high, gives at ΔT 50 K, W: the maker's sheet gives the exact power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelType {
    #[serde(rename = "11")]
    T11,
    #[serde(rename = "21")]
    T21,
    #[default]
    #[serde(rename = "22")]
    T22,
    #[serde(rename = "33")]
    T33,
}

impl PanelType {
    pub const ALL: [PanelType; 4] = [PanelType::T11, PanelType::T21, PanelType::T22, PanelType::T33];

    pub fn name(self) -> &'static str {
        match self {
            PanelType::T11 => "11",
            PanelType::T21 => "21",
            PanelType::T22 => "22",
            PanelType::T33 => "33",
        }
    }

    pub fn parse(t: &str) -> Option<PanelType> {
        PanelType::ALL.into_iter().find(|p| p.name() == t.trim())
    }

    pub fn thickness_mm(self) -> f64 {
        match self {
            PanelType::T11 => 60.0,
            PanelType::T21 => 70.0,
            PanelType::T22 => 100.0,
            PanelType::T33 => 155.0,
        }
    }

    /// About what a metre `height_mm` high gives at ΔT 50 K, W.
    pub fn usual_w_per_m(self, height_mm: f64) -> f64 {
        let at_600 = match self {
            PanelType::T11 => 1000.0,
            PanelType::T21 => 1250.0,
            PanelType::T22 => 1700.0,
            PanelType::T33 => 2450.0,
        };
        at_600 * (height_mm / 600.0).powf(0.8)
    }
}

/// The radiators to put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiatorAsk {
    pub panels: PanelType,
    pub height_mm: f64,
    /// What a metre gives at ΔT 50 K, W, from the maker's sheet; `None`: about what such a radiator gives.
    pub w_per_m: Option<f64>,
}

impl Default for RadiatorAsk {
    fn default() -> Self {
        RadiatorAsk { panels: PanelType::T22, height_mm: 600.0, w_per_m: None }
    }
}

impl RadiatorAsk {
    pub fn per_metre(&self) -> f64 {
        self.w_per_m.unwrap_or_else(|| self.panels.usual_w_per_m(self.height_mm))
    }

    fn check(&self) -> Result<()> {
        if !(200.0..=2500.0).contains(&self.height_mm) || !(50.0..=20_000.0).contains(&self.per_metre()) {
            return Err(invalid("A radiator is 200 to 2500 mm high and gives 50 to 20000 W a metre."));
        }
        Ok(())
    }
}

/// One radiator to put: its centre, the angle that turns its back to the wall, its length and its catalogue power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiatorSpot {
    pub at: Vec2,
    pub rotation: f64,
    pub length_mm: f64,
    pub dt50_w: f64,
    /// What it gives with the water of the settings, W.
    pub gives_w: f64,
    pub under_window: bool,
}

/// What comes of a room.
#[derive(Clone, Debug, PartialEq)]
pub struct RadiatorRoom {
    pub room: Handle,
    pub name: String,
    /// The catalogue power it takes, W.
    pub needs_w: f64,
    pub spots: Vec<RadiatorSpot>,
    pub state: RadiatorState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadiatorState {
    Placed,
    /// It has radiators already: they are left.
    Has,
    /// The walls have no room for all the power.
    Short,
    /// The water is no warmer than the room.
    TooCold,
}

/// A stretch of a room's wall a radiator can go along, from `a` along `dir`, mm.
pub(super) struct Free {
    pub a: Vec2,
    pub dir: Vec2,
    /// Into the room.
    pub inward: Vec2,
    pub from: f64,
    pub to: f64,
    /// The middle of the window it is under.
    pub window: Option<f64>,
}

impl Free {
    fn length(&self) -> f64 {
        self.to - self.from
    }
}

impl Drawing {
    /// Where the radiators of the rooms of `load` go. Nothing is drawn.
    pub fn radiator_spots(&self, load: &HeatLoad, ask: &RadiatorAsk) -> Result<Vec<RadiatorRoom>> {
        ask.check()?;
        let units = HvacUnits::of(self);
        let mm = units.mm_per_unit;
        let openings = self.openings_in_plan(units, load.settings.drawn_window_height_mm);
        let mut cache = crate::BlockBoundsCache::default();
        let mut taken: Vec<(Bounds2, u64)> = Vec::new();
        let mut radiators: Vec<(Vec2, u64)> = Vec::new();
        for e in self.model.iter() {
            let unit = equipment_of(e);
            if unit.is_none() && sanitary_of(e).is_none() {
                continue;
            }
            let storey = crate::storey_key(&e.common.xdata);
            let b = crate::entity_bounds_cached(self, e, 0, &mut cache);
            let at = Bounds2 { min: b.min * mm, max: b.max * mm };
            if unit.is_some_and(|u| u.kind.is_radiator() || u.kind.is_electric_heater()) {
                radiators.push(((at.min + at.max) * 0.5, storey));
            }
            taken.push((at, storey));
        }
        let mut out = Vec::new();
        for r in &load.rooms {
            let Some((_, outline)) = self.space_outline(r.handle) else { continue };
            let outline: Vec<Vec2> = outline.iter().map(|p| *p * mm).collect();
            // What is on the storey of the room.
            let storey = self.entity(r.handle).map_or(0, |e| crate::storey_key(&e.common.xdata));
            let here = |on: u64| !crate::storeys_apart(on, storey);
            let needs = r.emitter.radiators_dt50_w.filter(|w| w.is_finite());
            let mut room =
                RadiatorRoom { room: r.handle, name: r.name.clone(), needs_w: needs.unwrap_or(0.0), spots: Vec::new(), state: RadiatorState::Placed };
            match needs {
                None => room.state = RadiatorState::TooCold,
                Some(_) if radiators.iter().any(|(p, on)| here(*on) && point_in_polygon(&outline, *p)) => room.state = RadiatorState::Has,
                Some(w) if w >= 1.0 => {
                    let openings: Vec<_> = openings.iter().filter(|o| here(o.2)).map(|(c, o, _)| (*c * mm, o.clone())).collect();
                    let taken: Vec<Bounds2> = taken.iter().filter(|t| here(t.1)).map(|t| t.0).collect();
                    let walls = free_walls(&outline, &openings, &taken, ask);
                    let share = r.total_w / w;
                    room.spots = share_out(w, walls, ask, share).into_iter().map(|s| RadiatorSpot { at: s.at / mm, ..s }).collect();
                    if room.spots.iter().map(|s| s.dt50_w).sum::<f64>() < w - 1.0 {
                        room.state = RadiatorState::Short;
                    }
                }
                Some(_) => {}
            }
            out.push(room);
        }
        Ok(out)
    }
}

/// The stretches of the walls of `outline` (mm) a radiator can go along: under each window high enough, then what doors, French windows,
/// fixtures and units leave of each wall.
pub(super) fn free_walls(outline: &[Vec2], openings: &[(Vec2, OpeningParams)], taken: &[Bounds2], ask: &RadiatorAsk) -> Vec<Free> {
    let bottom = EquipmentKind::Radiator.default_bottom_mm().unwrap_or(0.0);
    let thick = BEHIND_MM + ask.panels.thickness_mm();
    let clockwise = outline.iter().zip(outline.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum::<f64>() < 0.0;
    let edges: Vec<(Vec2, Vec2)> =
        outline.iter().copied().zip(outline.iter().copied().cycle().skip(1)).filter(|(a, b)| a.dist(*b) > SHORTEST_MM).collect();
    // Each opening is on the wall it is closest to.
    let mut on: Vec<Vec<(f64, &OpeningParams)>> = edges.iter().map(|_| Vec::new()).collect();
    for (c, o) in openings {
        let nearest = edges
            .iter()
            .enumerate()
            .filter_map(|(k, (a, b))| {
                let dir = (*b - *a).normalized();
                let t = (*c - *a).dot(dir);
                let off = (*a + dir * t).dist(*c);
                ((0.0..=a.dist(*b)).contains(&t) && off <= WALL_MM).then_some((k, t, off))
            })
            .min_by(|x, y| x.2.total_cmp(&y.2));
        if let Some((k, t, _)) = nearest
            && let Some(list) = on.get_mut(k)
        {
            list.push((t, o));
        }
    }
    let mut out = Vec::new();
    for ((a, b), openings) in edges.iter().zip(&on) {
        let (dir, length) = ((*b - *a).normalized(), a.dist(*b));
        let inward = if clockwise { Vec2::new(dir.y, -dir.x) } else { Vec2::new(-dir.y, dir.x) };
        // What is in the way, as stretches of the wall.
        let mut busy: Vec<(f64, f64)> = Vec::new();
        let mut windows = Vec::new();
        for (t, o) in openings {
            let half = o.width_mm / 2.0;
            if o.kind == OpeningKind::Window && o.sill_mm >= bottom + ask.height_mm + ABOVE_MM {
                windows.push((*t, half));
            } else {
                busy.push((t - half - BESIDE_MM, t + half + BESIDE_MM));
            }
        }
        for g in taken {
            let corners = [g.min, Vec2::new(g.max.x, g.min.y), g.max, Vec2::new(g.min.x, g.max.y)].map(|c| ((c - *a).dot(dir), (c - *a).dot(inward)));
            let span = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(v), m.1.max(v)));
            let ((t0, t1), (n0, n1)) = (span(|c| c.0), span(|c| c.1));
            if n1 > 0.0 && n0 < thick + BESIDE_MM {
                busy.push((t0 - BESIDE_MM, t1 + BESIDE_MM));
            }
        }
        busy.push((length - BESIDE_MM, f64::INFINITY));
        busy.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut from = BESIDE_MM;
        for (b0, b1) in busy {
            if b0 - from >= SHORTEST_MM {
                stretch(&mut out, Free { a: *a, dir, inward, from, to: b0, window: None }, &windows);
            }
            from = from.max(b1);
        }
    }
    out
}

/// `free` cut at its windows: one piece round each, and what is left of the wall beside them.
fn stretch(out: &mut Vec<Free>, free: Free, windows: &[(f64, f64)]) {
    let mut inside: Vec<(f64, f64)> = windows.iter().copied().filter(|(t, _)| (free.from..=free.to).contains(t)).collect();
    inside.sort_by(|a, b| a.0.total_cmp(&b.0));
    if inside.is_empty() {
        out.push(free);
        return;
    }
    let (mut from, mut edge) = (free.from, free.from);
    let mut beside = Vec::new();
    for (k, (t, half)) in inside.iter().enumerate() {
        // Halfway to the next window at the most.
        let next = inside.get(k + 1).map_or(free.to, |n| (t + n.0) / 2.0 - BESIDE_MM / 2.0);
        let reach = (half + OVER_WINDOW_MM / 2.0).min(t - from).min(next - t);
        if 2.0 * reach >= SHORTEST_MM {
            out.push(Free { from: t - reach, to: t + reach, window: Some(*t), ..free });
            beside.push((edge, t - reach - BESIDE_MM));
            edge = t + reach + BESIDE_MM;
        }
        from = next + BESIDE_MM;
    }
    beside.push((edge, free.to));
    out.extend(beside.into_iter().filter(|(from, to)| to - from >= SHORTEST_MM).map(|(from, to)| Free { from, to, window: None, ..free }));
}

/// `free` shared between as many radiators side by side as it takes for `length` mm of them.
fn side_by_side(free: &Free, length: f64) -> Vec<Free> {
    let mut n = (length.min(free.length()) / LONGEST_MM).ceil().max(1.0);
    let each = |n: f64| (free.length() - (n - 1.0) * BESIDE_MM) / n;
    // One more would only take the room between them.
    if n > 1.0 && n * each(n) <= (n - 1.0) * LONGEST_MM {
        n -= 1.0;
    }
    let pitch = each(n) + BESIDE_MM;
    (0..n as usize).map(|k| free.from + k as f64 * pitch).map(|from| Free { from, to: from + each(n), ..*free }).collect()
}

/// The radiators that give `needs_w` in the free stretches: under the windows, the power shared by their width, then along the longest wall.
/// `share`: what a radiator gives for a watt of its catalogue.
fn share_out(needs_w: f64, mut walls: Vec<Free>, ask: &RadiatorAsk, share: f64) -> Vec<RadiatorSpot> {
    let per_mm = ask.per_metre() / 1000.0;
    walls.sort_by(|a, b| (b.window.is_some(), b.length()).partial_cmp(&(a.window.is_some(), a.length())).unwrap_or(std::cmp::Ordering::Equal));
    let mut left = needs_w;
    let mut out = Vec::new();
    let windows = walls.iter().filter(|w| w.window.is_some()).count();
    // As many windows as leave each radiator at least the shortest length.
    let mut used = windows.min((needs_w / per_mm / SHORTEST_MM).floor().max(1.0) as usize);
    let mut width: f64 = walls.iter().take(used).map(Free::length).sum();
    let mut walls = std::collections::VecDeque::from(walls);
    // How many of the next ones share what is left.
    let mut row = 0;
    while let Some(w) = walls.pop_front() {
        if left < 1.0 {
            break;
        }
        if w.window.is_none() && row == 0 {
            let side = side_by_side(&w, left / per_mm);
            row = side.len();
            side.into_iter().rev().for_each(|w| walls.push_front(w));
            continue;
        }
        // Its part of what is left, by its width among the windows still to serve.
        let part = if used > 0 { left * w.length() / width.max(1.0) } else { left / row.max(1) as f64 };
        if w.window.is_none() {
            row -= 1;
        }
        if used > 0 {
            used -= 1;
            width -= w.length();
        }
        let longest = (w.length().min(LONGEST_MM) / STEP_MM).floor() * STEP_MM;
        let length = ((part / per_mm / STEP_MM).ceil() * STEP_MM).max(SHORTEST_MM).min(longest);
        let gives = length * per_mm;
        left -= gives;
        let middle = w.a + w.dir * ((w.from + w.to) / 2.0) + w.inward * (BEHIND_MM + ask.panels.thickness_mm() / 2.0);
        // The back of the symbol is its +y side: turned to the wall.
        let back = w.inward * -1.0;
        out.push(RadiatorSpot {
            at: middle,
            rotation: back.y.atan2(back.x) - std::f64::consts::FRAC_PI_2,
            length_mm: length,
            dt50_w: gives,
            gives_w: gives * share,
            under_window: w.window.is_some(),
        });
    }
    out
}

/// What is drawn inside the outline of a radiator, `hl` by `hw` half sizes, `step` between the columns (drawing units).
pub(super) fn symbol(kind: EquipmentKind, hl: f64, hw: f64, step: f64) -> Vec<HvacPiece> {
    let line = |a: Vec2, b: Vec2| HvacPiece { layer: EQUIPMENT_PIECE, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
    match kind {
        EquipmentKind::ColumnRadiator => {
            let n = ((2.0 * hl / step).round() as usize).clamp(2, 60);
            (1..n).map(|k| -hl + 2.0 * hl * k as f64 / n as f64).map(|x| line(Vec2::new(x, -hw), Vec2::new(x, hw))).collect()
        }
        // The rail stands off its wall by its middle line; the panels are a line each side of the fins.
        EquipmentKind::TowelRail => vec![line(Vec2::new(-hl, 0.0), Vec2::new(hl, 0.0))],
        _ => vec![line(Vec2::new(-hl, 0.5 * hw), Vec2::new(hl, 0.5 * hw)), line(Vec2::new(-hl, -0.5 * hw), Vec2::new(hl, -0.5 * hw))],
    }
}

/// The radiator a new one is, and the type and height one is looked for in by its power.
pub(super) const USUAL_MODEL: &str = "Panel radiator 22 600x1000 1.7 kW";
pub(super) const USUAL_FAMILY: &str = "Panel radiator 22 600x";

/// The radiators of the library: usual sizes, the power about what such radiators give at ΔT 50 K.
pub(super) fn models() -> Vec<EquipmentModel> {
    let model = |name: String, kind, kw: f64, (length_mm, width_mm, height_mm): (f64, f64, f64)| EquipmentModel {
        name,
        kind,
        reference: String::new(),
        capacity_kw: None,
        water: None,
        air_m3h: None,
        noise_dba: None,
        heating_kw: Some(kw),
        electric_kw: None,
        length_mm,
        width_mm,
        height_mm,
        weight_kg: None,
        fans: 0,
        connections: String::new(),
    };
    let mut v = Vec::new();
    for t in PanelType::ALL {
        for height in [300.0, 400.0, 500.0, 600.0, 900.0] {
            for length in [600.0, 800.0, 1000.0, 1200.0, 1400.0, 1600.0, 2000.0] {
                let kw = (t.usual_w_per_m(height) * length / 1000.0 / 10.0).round() / 100.0;
                let name = format!("Panel radiator {} {height}x{length} {kw} kW", t.name());
                v.push(model(name, EquipmentKind::Radiator, kw, (length, t.thickness_mm(), height)));
            }
        }
    }
    for (kw, l, h) in [(0.5, 500.0, 1200.0), (0.75, 500.0, 1700.0)] {
        v.push(model(format!("Towel rail {l}x{h} {kw} kW"), EquipmentKind::TowelRail, kw, (l, 100.0, h)));
    }
    for (kw, l) in [(1.0, 720.0), (1.5, 1080.0)] {
        v.push(model(format!("Column radiator 600x{l} {kw} kW"), EquipmentKind::ColumnRadiator, kw, (l, 140.0, 600.0)));
    }
    v
}
