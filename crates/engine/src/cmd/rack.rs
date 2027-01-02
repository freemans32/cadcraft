//! Supports made of slotted rail: RAILSUPPORTADD sets out a row of them along the runs they hold, RAILSUPPORTEDIT changes them.

use cadcraft_doc::{EntityKind, Handle, HvacUnits, RackBracket, RackMount, RackParams, RailSize, rack_of, storey_key};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number, other, parse_number};
use super::railing::word;
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;

macro_rules! settings_doc {
    () => {
        "mount? (rods|rails|wall|floor), span? (mm), levels? (1 to 5), height? (mm: from the lowest rail to the ceiling, or from the floor to the highest rail), count?, spacing? (mm), \
         rail? (41x21x1.5|41x21x2|41x41x2|41x41x2.5|41x62x2.5|auto: the lightest that carries the load), double? (two back to back), slotDown?, caps?, \
         load? (kg on each level of each support; null: read from the ducts and the pipes that lie on it), rod? (8|10|12), bracket? (large|small), strut?, otherSide? (the wall is on the other side), \
         elevation? (m: the top of the lowest rail, or the floor under a frame), name?, showLabel?, labelHeight? (mm)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("railsupportadd", "Rail Support", run_add)
            .menu(&["Draw", "HVAC", "Rail Support"])
            .params(concat!(
                "{at ([x, y]: the middle of the first support), to? ([x, y]: the last one; as many as the spacing asks are put between) | rotation? (degrees: the way the runs go), ",
                settings_doc!(),
                "} → {handle, count, rail, carriesKg, loadKg, enough, unknown (runs on it whose weight is not known), warnings}",
            ))
            .interactive(|s| Ok(Box::new(RackAddM::new(s)))),
        CommandSpec::new("railsupportsetup", "Rail Support Settings", run_setup)
            .params(concat!("{", settings_doc!(), "}: what the next rail supports drawn by hand are → {rail, carriesKg, enough, warnings}")),
        CommandSpec::new("railsupportedit", "Edit Rail Support", run_edit)
            .params(concat!("{handle | handles, ", settings_doc!(), "} → {changed, unknown}")),
    ]
}

/// What the parameters say of a rail support, the rest as it is.
fn change(cmd: &str, p: &Value, r: &mut RackParams) -> Result<()> {
    r.mount = word(cmd, p, "mount", RackMount::ALL, RackMount::parse)?.unwrap_or(r.mount);
    r.bracket = word(cmd, p, "bracket", RackBracket::ALL, RackBracket::parse)?.unwrap_or(r.bracket);
    for (key, v) in [("span", &mut r.span_mm), ("height", &mut r.height_mm), ("spacing", &mut r.spacing_mm), ("labelHeight", &mut r.label_height_mm)]
    {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    // What is not a usable count is refused with the rest.
    for (key, v) in [("levels", &mut r.levels), ("count", &mut r.count), ("rod", &mut r.rod_mm)] {
        if let Some(n) = number(cmd, p, key)? {
            *v = if (0.0..=10_000.0).contains(&n) { n.round() as u32 } else { u32::MAX };
        }
    }
    if str_param(p, "rail").is_some_and(|t| t.eq_ignore_ascii_case("auto")) {
        r.rail.size = None;
    } else {
        r.rail.size = word(cmd, p, "rail", RailSize::ALL, RailSize::parse)?.or(r.rail.size);
    }
    for (key, v) in [
        ("double", &mut r.rail.double),
        ("slotDown", &mut r.slot_down),
        ("caps", &mut r.caps),
        ("strut", &mut r.strut),
        ("otherSide", &mut r.flip),
        ("showLabel", &mut r.show_label),
    ] {
        *v = flag(cmd, p, key)?.unwrap_or(*v);
    }
    match p.get("load") {
        None => {}
        Some(Value::Null) => r.load_read = true,
        Some(_) => {
            r.load_kg = number(cmd, p, "load")?.unwrap_or(r.load_kg);
            r.load_read = false;
        }
    }
    r.elevation_mm = number(cmd, p, "elevation")?.map_or(r.elevation_mm, |m| m * 1000.0);
    if let Some(n) = str_param(p, "name") {
        r.name = n.trim().to_string();
    }
    Ok(())
}

/// Reads what lies on it, when its load is not typed. Returns the runs whose weight is not known.
fn read_load(s: &Session, r: &mut RackParams, at: Vec2, rotation: f64, storey: u64) -> Result<Vec<Handle>> {
    let load = s.doc()?.rack_load(r, at, rotation, storey);
    // Nothing on it yet: the load it had stays.
    if r.load_read && !load.runs.is_empty() {
        r.load_kg = load.kg.min(10_000.0);
    }
    Ok(load.unknown)
}

fn add(s: &mut Session, mut r: RackParams, at: Vec2, rotation: f64) -> Result<(Handle, RackParams, Vec<Handle>)> {
    let (space, common) = (s.space(), s.common_at(&[at]));
    r.validate().map_err(doc_err)?;
    let unknown = read_load(s, &mut r, at, rotation, storey_key(&common.xdata))?;
    let h = s.doc_mut()?.add_rack(&space, common, &r, at, rotation).map_err(doc_err)?;
    Ok((h, r, unknown))
}

fn fresh(s: &Session) -> Result<RackParams> {
    Ok(RackParams::new(&next_name(s, "SR", |e| rack_of(e).map(|p| p.name))?, HvacUnits::of(s.doc()?)))
}

/// The row from `at` to `to`: its direction, with as many supports as the spacing asks, evenly set out.
fn lay(r: &mut RackParams, at: Vec2, to: Vec2) -> f64 {
    let long = at.dist(to) * r.units.mm_per_unit;
    if long < 1.0 {
        return 0.0;
    }
    let gaps = (long / r.spacing_mm.max(1.0) - 1e-6).ceil().clamp(1.0, 10_000.0);
    r.count = gaps as u32 + 1;
    r.spacing_mm = long / gaps;
    (to - at).angle()
}

fn point(cmd: &str, p: &Value, key: &str) -> Result<Option<Vec2>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => super::point_value(v).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be an [x, y] point"))),
    }
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "railsupportadd";
    let at = point(CMD, p, "at")?.ok_or_else(|| bad(CMD, "`at` is required"))?;
    let mut r = fresh(s)?;
    let was = r.mount;
    change(CMD, p, &mut r)?;
    if r.mount != was && p.get("elevation").is_none_or(Value::is_null) {
        r.elevation_mm = usual_elevation(&r);
    }
    let mut rotation = number(CMD, p, "rotation")?.unwrap_or(0.0).to_radians();
    if let Some(to) = point(CMD, p, "to")? {
        r.validate().map_err(doc_err)?;
        rotation = lay(&mut r, at, to);
    }
    let (h, r, unknown) = add(s, r, at, rotation)?;
    let used = r.used();
    let unknown: Vec<String> = unknown.iter().map(|h| h.hex()).collect();
    Ok(json!({
        "handle": h.hex(), "count": r.count, "rail": used.text(), "carriesKg": used.carries_kg, "loadKg": r.load_kg,
        "enough": used.enough, "unknown": unknown, "warnings": r.warnings(),
    }))
}

/// Three of the next rail supports, mm.
pub fn rack_sample(s: &Session) -> RackParams {
    let r = s.last_used.rack.clone().unwrap_or_else(|| RackParams::new("SR", HvacUnits::default()));
    RackParams { count: 3, units: HvacUnits::default(), ..r }
}

fn run_setup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut r = rack_sample(s);
    let was = r.mount;
    change("railsupportsetup", p, &mut r)?;
    if r.mount != was && p.get("elevation").is_none() {
        r.elevation_mm = usual_elevation(&r);
    }
    r.validate().map_err(doc_err)?;
    let (used, warnings) = (r.used(), r.warnings());
    s.last_used.rack = Some(r);
    Ok(json!({ "rail": used.text(), "carriesKg": used.carries_kg, "enough": used.enough, "warnings": warnings }))
}

/// A frame stands on the floor, the others are over the heads.
fn usual_elevation(r: &RackParams) -> f64 {
    if r.mount == RackMount::Floor { 0.0 } else { r.elevation_mm.max(2500.0) }
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "railsupportedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} rail supports")));
    }
    let (mut next, mut unknown) = (Vec::with_capacity(hs.len()), Vec::new());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let (EntityKind::Insert(i), Some(mut r)) = (&e.kind, rack_of(e)) else { return Err(other("Select rail supports only.")) };
        let (at, rotation, storey) = (Vec2::new(i.insert.x, i.insert.y), i.rotation, storey_key(&e.common.xdata));
        change(CMD, p, &mut r)?;
        r.validate().map_err(doc_err)?;
        unknown.extend(read_load(s, &mut r, at, rotation, storey)?.iter().map(|h| h.hex()));
        next.push((*h, r));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, r) in &next {
        d.regenerate_rack(*h, r).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len(), "unknown": unknown }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive form
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Point,
    Mount,
    Span,
    Levels,
    Height,
    Spacing,
}

/// The ways to hold it, as they are typed.
const MOUNTS: [(&str, RackMount); 4] =
    [("Rods", RackMount::Rods), ("RAils", RackMount::Rails), ("Wall", RackMount::Wall), ("Floor", RackMount::Floor)];

struct RackAddM {
    r: RackParams,
    at: Option<Vec2>,
    ask: Ask,
}

impl RackAddM {
    fn new(s: &Session) -> Self {
        // The settings of the last one laid serve again.
        let r = s.last_used.rack.clone().unwrap_or_else(|| RackParams::new("SR", HvacUnits::default()));
        RackAddM { r, at: None, ask: Ask::Point }
    }

    fn row(&self, s: &Session, at: Vec2, to: Option<Vec2>) -> Option<(RackParams, f64)> {
        let mut r = RackParams { units: HvacUnits::of(s.doc().ok()?), count: 1, ..self.r.clone() };
        let rotation = to.map_or(0.0, |to| lay(&mut r, at, to));
        Some((r, rotation))
    }

    fn finish(&mut self, s: &mut Session, at: Vec2, to: Option<Vec2>) -> Result<Step> {
        let Some((mut r, rotation)) = self.row(s, at, to) else { return Ok(Step::Cancel) };
        r.name = next_name(s, "SR", |e| rack_of(e).map(|p| p.name))?;
        match add(s, r, at, rotation) {
            Ok((_, r, unknown)) => {
                let used = r.used();
                s.last_used.rack = Some(self.r.clone());
                s.echo(format!(
                    "Rail support {}: {} in the row, rail {}, {:.0} kg on a level out of {:.0} kg",
                    r.name,
                    r.count,
                    used.text(),
                    r.load_kg,
                    used.carries_kg
                ));
                if !used.enough {
                    s.echo("The rail is overloaded: take a stronger rail, two back to back, or a shorter span.");
                }
                if !unknown.is_empty() {
                    s.echo("The weight of the cable trays on it is not known: type the load in Properties.");
                }
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for RackAddM {
    fn name(&self) -> &'static str {
        "RAILSUPPORTADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        let number = |text: &str, v: f64| Prompt::new(text, Accept::NUMBER).default(format!("{v:.0}"));
        match self.ask {
            Ask::Mount => Prompt::new("Choose how the rail support is held", Accept::TEXT).kw(&MOUNTS.map(|m| m.0)),
            Ask::Span => number("Enter the span of the rail (mm)", self.r.span_mm),
            Ask::Levels => number("Enter the number of levels", f64::from(self.r.levels)),
            Ask::Height => number("Enter the height of the rail support (mm)", self.r.height_mm),
            Ask::Spacing => number("Enter the greatest distance between two supports (mm)", self.r.spacing_mm),
            Ask::Point if self.at.is_none() => Prompt::new("Click the middle of the first support, on the runs it holds", Accept::POINT)
                .kw(&["Mount", "SPan", "Levels", "Height", "Distance"]),
            Ask::Point => Prompt::new("Click the last support, or press Enter for one alone", Accept::POINT).kw(&["Undo"]).base_opt(self.at),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != Ask::Point {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                if self.ask == Ask::Mount {
                    if let Some((_, m)) = MOUNTS.iter().find(|m| m.0.eq_ignore_ascii_case(t.trim())) {
                        self.r.mount = *m;
                        self.r.elevation_mm = usual_elevation(&self.r);
                    }
                } else {
                    let mut next = self.r.clone();
                    match (parse_number(t).filter(|v| (1.0..=100_000.0).contains(v)), self.ask) {
                        (Some(v), Ask::Span) => next.span_mm = v,
                        (Some(v), Ask::Levels) => next.levels = v.round() as u32,
                        (Some(v), Ask::Height) => next.height_mm = v,
                        (Some(v), _) => next.spacing_mm = v,
                        (None, _) => {
                            s.echo("Requires a number of millimetres.");
                            self.ask = Ask::Point;
                            return Ok(Step::Continue);
                        }
                    }
                    match next.validate() {
                        Ok(()) => self.r = next,
                        Err(e) => s.echo(e.to_string()),
                    }
                }
            }
            self.ask = Ask::Point;
            return Ok(Step::Continue);
        }
        match (i, self.at) {
            (Input::Keyword(k), _) => {
                match k.as_str() {
                    "Mount" => self.ask = Ask::Mount,
                    "SPan" => self.ask = Ask::Span,
                    "Levels" => self.ask = Ask::Levels,
                    "Height" => self.ask = Ask::Height,
                    "Distance" => self.ask = Ask::Spacing,
                    "Undo" => self.at = None,
                    _ => {}
                }
                Ok(Step::Continue)
            }
            (Input::Point(p), None) => {
                self.at = Some(p);
                Ok(Step::Continue)
            }
            (Input::Point(p), Some(at)) => self.finish(s, at, Some(p)),
            (Input::Enter, Some(at)) => self.finish(s, at, None),
            (Input::Enter | Input::Cancel, _) => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        if self.ask != Ask::Point {
            return Vec::new();
        }
        let (at, to) = match self.at {
            None => (c, None),
            Some(at) => (at, Some(c)),
        };
        let Some((mut r, rotation)) = self.row(s, at, to) else { return Vec::new() };
        r.show_label = false;
        r.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, rotation)).unwrap_or_default()
    }
}
