//! Roofs in plan: ROOFADD draws a shed, gable or hip roof over an outline (points, a closed polyline, or a room closed by walls), ROOFEDIT changes the ones
//! already drawn.

use cadcraft_doc::{Handle, HvacUnits, PitchUnit, RoofKind, RoofParams, roof_of, wall_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{DesignLastUsed, doc_err, flag, next_name, number, other, parse_number, pitch, pitch_unit};
use super::{CommandSpec, bad, str_param};

use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;
const MAX_POINTS: usize = cadcraft_doc::MAX_DESIGN_VERTICES;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("roofadd", "Roof", run_roofadd)
            .menu(&["Draw", "Architecture", "Roof"])
            .params(concat!(
                "{points (3 or more) | handle (a closed polyline) | inside ([x, y]: a point in a room closed by walls), kind? (shed, gable, hip: default gable), pitch? (degrees, or a text such as \"35%\"; \
                 default 30), pitchUnit? (degrees or percent: how the slopes are written), angle? (degrees: the direction of the ridge, default the first side), elevation? (m: the eaves, where the planes start on the outline, default the height of the walls under the roof, else 3), overhang? (mm: how far the roof stands out beyond the outline all round, 0 to 5000, default the last one used or 0; the \
                 outline is then drawn inside the roof's edge, the roof's area is that of its edge, the ridge of a gable runs to it and the top stays where the outline gives it), name?, labelHeight? (mm), and what finishes its edges, as the last roof: ",
                super::roofedge::trim_doc!(),
                "} → {handle, planArea (m²), area (m²: the slopes), rise (m), ridge (m)}",
            ))
            .interactive(|s| Ok(Box::new(RoofAddM::new(s)))),
        CommandSpec::new("roofedit", "Edit Roof", run_roofedit).params(concat!(
            "{handle | handles: roofs, name?, kind?, pitch? (degrees, or a text such as \"35%\"), pitchUnit? (degrees or percent), angle?, elevation? (m), overhang? (mm), showLabel?, ",
            super::roofedge::trim_doc!(),
            "} → {changed}; the roof frame the roof lies on takes its new shape",
        )),
        CommandSpec::new("roofsetup", "Roof Settings", run_roofsetup).params(concat!(
            "{kind?, pitch? (degrees, or a text such as \"35%\"), pitchUnit? (degrees or percent), overhang? (mm), ",
            super::roofedge::trim_doc!(),
            "}: what the next roof is → {}",
        )),
    ]
}

fn kind_param(cmd: &str, p: &Value) -> Result<Option<RoofKind>> {
    match p.get("kind") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) => RoofKind::parse(t).map(Some).ok_or_else(|| bad(cmd, "`kind` is shed, gable or hip")),
        Some(_) => Err(bad(cmd, "`kind` is shed, gable or hip")),
    }
}

fn add_roof(s: &mut Session, p: RoofParams) -> Result<(Handle, cadcraft_doc::RoofCount)> {
    p.validate().map_err(doc_err)?;
    let count = p.count();
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_roof(&space, common, p).map_err(doc_err)?;
    super::roofedge::fit_neighbours(s, &[h])?;
    Ok((h, count))
}

/// Distance from `p` to the segment `a`-`b`.
pub(super) fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    let t = if len2 > 0.0 { (((p - a).x * ab.x + (p - a).y * ab.y) / len2).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(a + ab * t)
}

/// The height of the walls the roof stands on (mm): the tallest wall of the space that runs along the outline, within its own thickness. `None` when
/// no wall is under the roof, so the eaves keep their default.
pub(super) fn eaves_over_walls(s: &Session, outline: &[Vec2]) -> Option<f64> {
    let d = s.doc().ok()?;
    let store = d.space(&s.space())?;
    let mut best: Option<f64> = None;
    // With a level current, only its walls count: the storey below is not the one the roof stands on.
    let current = Some(d.level_view.current.as_str()).filter(|c| !c.is_empty());
    for (h, w) in store
        .iter()
        .filter(|e| current.is_none_or(|c| cadcraft_doc::same_level(Some(c), cadcraft_doc::level_of(e).as_deref())))
        .filter_map(|e| Some((e.handle, wall_of(e)?)))
    {
        let tol = w.units.to_units(w.thickness()).max(1e-9);
        let Some(line) = w.centreline().iter().map(|p| d.world_point(h, *p)).collect::<Option<Vec<_>>>() else { continue };
        let mid = |a: Vec2, b: Vec2| (a + b) * 0.5;
        let along = line.windows(2).any(|seg| {
            [seg[0], mid(seg[0], seg[1]), seg[1]]
                .iter()
                .all(|q| (0..outline.len()).any(|i| dist_to_segment(*q, outline[i], outline[(i + 1) % outline.len()]) <= tol))
        });
        if along {
            best = Some(best.map_or(w.height, |b| b.max(w.height)));
        }
    }
    best
}

/// The storey height of the current level, when the plan shows one: where the eaves are with no wall under the roof.
pub(super) fn level_height(s: &Session) -> Option<f64> {
    s.doc().ok()?.current_level().map(|l| l.height_mm)
}

fn run_roofadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "roofadd";
    let mut outline = if let Some(h) = super::curves::handle_param(p, "handle") {
        super::hvac::polyline_outline(s.doc()?, h)?
    } else if let Some(q) = p.get("inside").and_then(super::point_value) {
        super::slab::room_outline_at(s, q)?
    } else if let Some(Value::Array(raw)) = p.get("points") {
        if raw.len() > MAX_POINTS + 1 {
            return Err(bad(CMD, format!("a roof has at most {MAX_POINTS} points")));
        }
        let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
        super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?)
    } else {
        return Err(bad(CMD, "`points` (3 or more), `handle` (a closed polyline) or `inside` (a point in a room closed by walls) is required"));
    };
    if outline.len() > 3 && outline.first().zip(outline.last()).is_some_and(|(a, b)| a.near(*b, 1e-12)) {
        outline.pop();
    }
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "T", |e| roof_of(e).map(|p| p.name))?,
    };
    let last = s.last_used.design.clone();
    let mut r = RoofParams::new(&name, outline, HvacUnits::of(s.doc()?));
    r.kind = kind_param(CMD, p)?.unwrap_or(last.roof_kind);
    r.pitch_unit = last.roof_pitch_unit;
    r.pitch_deg = pitch(CMD, p, "pitch", &mut r.pitch_unit)?.unwrap_or(last.roof_pitch_deg);
    pitch_unit(CMD, p, &mut r.pitch_unit)?;
    r.angle_deg = number(CMD, p, "angle")?.unwrap_or(r.angle_deg);
    let on_walls = eaves_over_walls(s, &r.outline).or_else(|| level_height(s));
    r.elevation_mm = number(CMD, p, "elevation")?.map_or(on_walls.unwrap_or(r.elevation_mm), |m| m * 1000.0);
    r.overhang_mm = number(CMD, p, "overhang")?.unwrap_or(last.roof_overhang_mm);
    r.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(r.label_height_mm);
    r.trim = super::roofedge::new_trim(s, &last.roof_trim);
    super::roofedge::change_trim(CMD, p, &mut r)?;
    let (h, n) = add_roof(s, r)?;
    Ok(json!({ "handle": h.hex(), "planArea": n.plan_m2, "area": n.area_m2, "rise": n.rise_m, "ridge": n.ridge_m }))
}

/// The next roof, over an invented building: millimetres.
pub fn roof_sample(last: &DesignLastUsed) -> RoofParams {
    let (long, wide) = (9000.0, 7000.0);
    let outline = vec![Vec2::ZERO, Vec2::new(long, 0.0), Vec2::new(long, wide), Vec2::new(0.0, wide)];
    RoofParams {
        kind: last.roof_kind,
        pitch_deg: last.roof_pitch_deg,
        pitch_unit: last.roof_pitch_unit,
        overhang_mm: last.roof_overhang_mm,
        trim: last.roof_trim.clone(),
        ..RoofParams::new("T", outline, HvacUnits::default())
    }
}

fn run_roofsetup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut r = roof_sample(&s.last_used.design);
    change("roofsetup", p, &mut r)?;
    r.validate().map_err(doc_err)?;
    if let Some(t) = &mut r.trim {
        t.sides.clear();
    }
    let last = &mut s.last_used.design;
    (last.roof_kind, last.roof_pitch_deg, last.roof_pitch_unit, last.roof_overhang_mm) = (r.kind, r.pitch_deg, r.pitch_unit, r.overhang_mm);
    last.roof_trim = r.trim;
    Ok(json!({}))
}

/// What `p` says of the shape of `r` and of what finishes its edges, the rest as it is.
fn change(cmd: &str, p: &Value, r: &mut RoofParams) -> Result<()> {
    r.kind = kind_param(cmd, p)?.unwrap_or(r.kind);
    r.pitch_deg = pitch(cmd, p, "pitch", &mut r.pitch_unit)?.unwrap_or(r.pitch_deg);
    r.angle_deg = number(cmd, p, "angle")?.unwrap_or(r.angle_deg);
    r.elevation_mm = number(cmd, p, "elevation")?.map_or(r.elevation_mm, |m| m * 1000.0);
    r.overhang_mm = number(cmd, p, "overhang")?.unwrap_or(r.overhang_mm);
    super::roofedge::change_trim(cmd, p, r)?;
    pitch_unit(cmd, p, &mut r.pitch_unit)
}

fn run_roofedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "roofedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} roofs")));
    }
    let show = flag(CMD, p, "showLabel")?;
    let name = str_param(p, "name").map(|n| n.trim().to_string());
    let mut next: Vec<(Handle, RoofParams, RoofParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let old = roof_of(e).ok_or_else(|| other("Select roofs only."))?;
        let mut r = old.clone();
        change(CMD, p, &mut r)?;
        r.show_label = show.unwrap_or(r.show_label);
        if let Some(n) = &name {
            r.name = n.clone();
        }
        r.validate().map_err(doc_err)?;
        next.push((*h, old, r));
    }
    let d = s.doc_mut()?;
    for (h, _, r) in &next {
        d.regenerate_roof(*h, r).map_err(doc_err)?;
    }
    for (h, old, _) in &next {
        super::frame::follow_roof(s, *h, old)?;
    }
    super::roofedge::fit_neighbours(s, &hs)?;
    if let Some((_, old, r)) = next.first()
        && old.pitch_unit != r.pitch_unit
    {
        s.last_used.design.roof_pitch_unit = r.pitch_unit;
    }
    if next.iter().any(|(_, old, r)| old.trim != r.trim) {
        super::roofedge::remember(s, next[0].0)?;
    }
    Ok(json!({ "changed": next.len() }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive form
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Point,
    Walls,
    Kind,
    Pitch,
    Overhang,
}

struct RoofAddM {
    last: DesignLastUsed,
    pts: Vec<Vec2>,
    ask: Ask,
}

impl RoofAddM {
    fn new(s: &Session) -> Self {
        RoofAddM { last: s.last_used.design.clone(), pts: Vec::new(), ask: Ask::Point }
    }
    fn finish(&mut self, s: &mut Session, outline: Vec<Vec2>) -> Result<Step> {
        let name = next_name(s, "T", |e| roof_of(e).map(|p| p.name))?;
        let mut r = RoofParams::new(&name, outline, HvacUnits::of(s.doc()?));
        (r.kind, r.overhang_mm) = (self.last.roof_kind, self.last.roof_overhang_mm);
        (r.pitch_deg, r.pitch_unit) = (self.last.roof_pitch_deg, self.last.roof_pitch_unit);
        if let Some(h) = eaves_over_walls(s, &r.outline).or_else(|| level_height(s)) {
            r.elevation_mm = h;
        }
        r.trim = super::roofedge::new_trim(s, &self.last.roof_trim);
        match add_roof(s, r) {
            Ok((_, n)) => {
                s.last_used.design = self.last.clone();
                s.echo(format!("Roof {name}: {:.1} m² in plan, {:.1} m² of slopes, rise {:.2} m", n.plan_m2, n.area_m2, n.rise_m));
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for RoofAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "ROOFADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        s.echo(format!(
            "Current settings: Kind = {}, Pitch = {}, Overhang = {:.0}",
            self.last.roof_kind.name(),
            self.last.roof_pitch_unit.text(self.last.roof_pitch_deg),
            self.last.roof_overhang_mm
        ));
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Walls => Prompt::new("Click inside a room closed by walls", Accept::POINT),
            Ask::Kind => Prompt::new("Enter roof kind", super::curves::KW).kw(&["Shed", "Gable", "Hip"]).default(self.last.roof_kind.name()),
            Ask::Pitch => {
                let ask = match self.last.roof_pitch_unit {
                    PitchUnit::Degrees => "Enter the pitch (degrees, or a number followed by %)",
                    PitchUnit::Percent => "Enter the pitch (%, or a number followed by °)",
                };
                Prompt::new(ask, Accept::NUMBER).default(self.last.roof_pitch_unit.number(self.last.roof_pitch_deg))
            }
            Ask::Overhang => Prompt::new("Enter the overhang (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.roof_overhang_mm)),
            Ask::Point => match self.pts.len() {
                0 => Prompt::new("Specify first corner of the roof", Accept::POINT).kw(&["Walls", "Kind", "Pitch", "Overhang"]),
                1 | 2 => Prompt::new("Specify next corner", Accept::POINT).kw(&["Undo"]).base_opt(self.pts.last().copied()),
                _ => Prompt::new("Specify next corner", Accept::POINT).kw(&["Close", "Undo"]).base_opt(self.pts.last().copied()),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.ask, &i) {
            (Ask::Walls, Input::Point(q)) => {
                return match super::slab::room_outline_at(s, *q) {
                    Ok(o) => self.finish(s, o),
                    Err(e) => {
                        s.echo(e.to_string());
                        Ok(Step::Continue)
                    }
                };
            }
            (Ask::Kind, Input::Text(t) | Input::Keyword(t)) => {
                match RoofKind::parse(t) {
                    Some(k) => self.last.roof_kind = k,
                    None => {
                        s.echo("Choose Shed, Gable or Hip.");
                        return Ok(Step::Continue);
                    }
                }
                self.ask = Ask::Point;
                return Ok(Step::Continue);
            }
            (Ask::Pitch, Input::Text(t) | Input::Keyword(t)) => {
                match self.last.roof_pitch_unit.read(t).filter(|v| (1.0..=80.0).contains(&v.0)) {
                    Some(v) => (self.last.roof_pitch_deg, self.last.roof_pitch_unit) = v,
                    None => {
                        s.echo("Requires a pitch of 1 to 80° (1.75 to 567 %).");
                        return Ok(Step::Continue);
                    }
                }
                self.ask = Ask::Point;
                return Ok(Step::Continue);
            }
            (Ask::Overhang, Input::Text(t) | Input::Keyword(t)) => {
                match parse_number(t).filter(|v| (0.0..=cadcraft_doc::MAX_OVERHANG_MM).contains(v)) {
                    Some(v) => self.last.roof_overhang_mm = v,
                    None => {
                        s.echo("Requires an overhang of 0 to 5000 mm.");
                        return Ok(Step::Continue);
                    }
                }
                self.ask = Ask::Point;
                return Ok(Step::Continue);
            }
            (Ask::Point, _) => {}
            _ => {
                self.ask = Ask::Point;
                return Ok(Step::Continue);
            }
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Walls" => self.ask = Ask::Walls,
                    "Kind" => self.ask = Ask::Kind,
                    "Pitch" => self.ask = Ask::Pitch,
                    "Overhang" => self.ask = Ask::Overhang,
                    "Undo" => {
                        self.pts.pop();
                    }
                    "Close" if self.pts.len() >= 3 => return self.finish(s, self.pts.clone()),
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                if self.pts.len() < MAX_POINTS && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= 3 => self.finish(s, self.pts.clone()),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        if self.pts.is_empty() || self.ask != Ask::Point {
            return Vec::new();
        }
        let mut pts = self.pts.clone();
        pts.push(c);
        if let Some(first) = self.pts.first() {
            pts.push(*first);
        }
        pts.windows(2)
            .filter_map(|w| Some(cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: w.first()?.to3(0.0), b: w.get(1)?.to3(0.0) })))
            .collect()
    }
}
