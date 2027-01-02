//! Trunking (goulotte): TRUNKINGADD lays runs of trunking for air conditioning or electrical cables one segment at a time, and its vertical lengths
//! (rising or dropping along a wall); TRUNKINGEDIT changes runs already laid. Their elbows, tees and end caps are drawn as soon as they are laid
//! ([`super::arch::after_command`]).

use cadcraft_doc::{Drawing, EntityKind, Handle, TrunkingParams, TrunkingUsage};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, str_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Most points one TRUNKINGADD takes, and most runs one TRUNKINGEDIT changes.
const MAX_POINTS: usize = 512;
const MAX_EDITED: usize = 10_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("trunkingadd", "Trunking", run_trunkingadd)
            .menu(&["Draw", "HVAC", "Trunking"])
            .params(
                "{points (2 or more: one run per segment; or 1 with `rise`), usage?: clim|electric|perforatedTray|wireTray (default clim), size? (\"80x60\", width × height mm) | width? and height? (mm; default 80×60 for clim, 60×40 electric, 200×60 for a cable tray), reserve? (percent of a cable tray to leave free), \
                 level? (m: how high it is laid, written on it), rise? (m, above 0 up, below 0 down: a vertical length at the last point, its width along the last segment, or along `angle`, degrees), \
                 angle?, labelHeight? (mm), justification? (center|left|right: the points are the axis, the left side or the right side of the run as it goes)} → {handles}",
            )
            .interactive(|s| Ok(Box::new(TrunkingAddM::new(s)))),
        CommandSpec::new("trunkingedit", "Edit Trunking", run_trunkingedit).params(
            "{handle | handles, usage?, size? (\"80x60\") | width? and/or height? (mm), level? (m or null), rise? (m, a vertical length only), couplers? (false: the couplers every 2 m are not drawn; still counted), \
             label? (false: the label is not drawn), extra? (m, 0 to 1000), reserve? (percent of a cable tray to leave free, or null), subnetwork? (a name, \"\" to take the runs out), subnetworkColour? (#rrggbb for every run of the sub-network, or null)} → {changed}",
        ),
        CommandSpec::new("trayfill", "Cable Tray Fill", run_trayfill).menu(&["Draw", "Electricity", "Cable Tray Fill"]).params(
            "{handles? (the trays; default: all), allLevels? (true: the whole building; default: the current level when there is one), laying? (false: the cables are left as they are; default: those in a tray take its letter, E, or F with one conductor)} → {trays: [{handle, size, cables, unknown (cables with no section, not counted), \
             fillPercent, reservePercent, ok, enoughMm (the narrowest tray of that height that suits)}], lettered}: the cables drawn along each tray, at its fullest place; their diameters are estimated from their conductors",
        ),
    ]
}

fn run_trayfill(s: &mut Session, p: &Value) -> Result<Value> {
    let only = if p.get("handles").is_some() || p.get("handle").is_some() { super::arch::handles_param("trayfill", p)? } else { Vec::new() };
    let scope = Scope::of("trayfill", s, p)?;
    let (mut trays, mut letters) = s.doc()?.tray_fill(&only);
    if only.is_empty() {
        let d = s.doc()?;
        trays.retain(|t| Handle::parse_hex(&t.handle).is_some_and(|h| scope.has(d, h)));
        letters.retain(|(h, _)| scope.has(d, *h));
    }
    let mut lettered = 0;
    if !letters.is_empty() && p.get("laying").and_then(Value::as_bool).unwrap_or(true) {
        lettered = s.doc_mut()?.give_tray_letters(&letters).map_err(doc_err)?;
    }
    let n = trays.len();
    Ok(scope.told(s, n, json!({ "trays": trays, "lettered": lettered })))
}

/// What TRUNKINGADD remembers between uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrunkingLastUsed {
    pub usage: TrunkingUsage,
    /// The size typed, (width, height) mm; `None`: the usage's usual one.
    pub size: Option<(f64, f64)>,
    /// Which line the points are (Tab): the axis or a side.
    pub justification: RunJust,
}

impl TrunkingLastUsed {
    fn size(&self) -> (f64, f64) {
        self.size.unwrap_or_else(|| self.usage.default_size())
    }
}

use super::structure::RunJust;

/// How far to the left of the points clicked the axis of a run `width_mm` wide lies.
fn offset(just: RunJust, p: &TrunkingParams) -> f64 {
    just.offset(p.width_mm / 2.0 / p.units.mm_per_unit)
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

fn number(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

/// A size written "80x60", "80×60" or "80 60": (width, height) mm.
pub fn parse_size(text: &str) -> Option<(f64, f64)> {
    let t = text.trim().to_ascii_lowercase().replace(['×', '*', 'x'], " ");
    let mut it = t.split_whitespace().map(|v| v.replace(',', ".").parse::<f64>().ok());
    let (w, h) = (it.next()??, it.next()??);
    (it.next().is_none() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
}

fn usage_param(cmd: &str, p: &Value) -> Result<Option<TrunkingUsage>> {
    str_param(p, "usage")
        .map(|u| TrunkingUsage::parse(u).ok_or_else(|| bad(cmd, "`usage` is clim, electric, perforatedTray or wireTray")))
        .transpose()
}

/// The size a call gives: `size`, or `width` and `height` (one alone keeps the other side of `current`).
fn size_param(cmd: &str, p: &Value, current: (f64, f64)) -> Result<Option<(f64, f64)>> {
    if let Some(t) = str_param(p, "size") {
        return parse_size(t).map(Some).ok_or_else(|| bad(cmd, "`size` is written width x height, mm: \"80x60\""));
    }
    let (w, h) = (number(cmd, p, "width")?, number(cmd, p, "height")?);
    Ok((w.is_some() || h.is_some()).then(|| (w.unwrap_or(current.0), h.unwrap_or(current.1))))
}

/// `level` (m) as mm: `Some(None)` clears it.
fn level_param(cmd: &str, p: &Value) -> Result<Option<Option<f64>>> {
    match p.get("level") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(_) => Ok(Some(number(cmd, p, "level")?.map(|m| m * 1000.0))),
    }
}

fn params(s: &Session, usage: TrunkingUsage, size: (f64, f64)) -> Result<TrunkingParams> {
    let units = cadcraft_doc::HvacUnits::of(s.doc()?);
    let mut p = TrunkingParams::new(usage, units);
    (p.width_mm, p.height_mm) = size;
    Ok(p)
}

fn add_run(s: &mut Session, p: &TrunkingParams, a: Vec2, b: Vec2) -> Result<Handle> {
    if !a.is_finite() || !b.is_finite() || a.near(b, 1e-9) {
        return Err(other("A trunking needs two different points."));
    }
    TrunkingParams { length: a.dist(b), ..p.clone() }.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_trunking(&space, common, p.clone(), a, b).map_err(doc_err)
}

fn add_rise(s: &mut Session, p: &TrunkingParams, at: Vec2, angle: f64, rise_mm: f64) -> Result<Handle> {
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_trunking_rise(&space, common, p.clone(), at, angle, rise_mm).map_err(doc_err)
}

fn run_trunkingadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "trunkingadd";
    let pts = super::points_param(p, "points").filter(|v| !v.is_empty()).ok_or_else(|| bad(CMD, "`points` ([x, y], one or more) is required"))?;
    if pts.len() > MAX_POINTS {
        return Err(bad(CMD, format!("at most {MAX_POINTS} points")));
    }
    let rise = number(CMD, p, "rise")?.map(|m| m * 1000.0);
    if pts.len() < 2 && rise.is_none() {
        return Err(bad(CMD, "two points or more, or one with `rise`"));
    }
    let usage = usage_param(CMD, p)?.unwrap_or_default();
    let size = size_param(CMD, p, usage.default_size())?.unwrap_or_else(|| usage.default_size());
    let mut tp = params(s, usage, size)?;
    if let Some(l) = level_param(CMD, p)? {
        tp.level_mm = l;
    }
    if let Some(h) = number(CMD, p, "labelHeight")? {
        tp.label_height_mm = h;
    }
    tp.reserve_percent = number(CMD, p, "reserve")?;
    let just = RunJust::param(CMD, p)?.unwrap_or_default();
    let offs = vec![offset(just, &tp); pts.len().saturating_sub(1)];
    let mut handles = Vec::new();
    for k in 0..offs.len() {
        let (a, b) = super::duct::shifted(&pts, &offs, k);
        handles.push(add_run(s, &tp, a, b)?.hex());
    }
    if let (Some(r), Some(at)) = (rise, pts.last().copied()) {
        let angle = match number(CMD, p, "angle")? {
            Some(deg) => deg.to_radians(),
            None => pts.len().checked_sub(2).and_then(|i| pts.get(i)).map_or(0.0, |a| (at - *a).angle()),
        };
        handles.push(add_rise(s, &tp, at, angle, r)?.hex());
    }
    Ok(json!({ "handles": handles }))
}

fn run_trunkingedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "trunkingedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(bad(CMD, format!("select 1 to {MAX_EDITED} trunking runs")));
    }
    let usage = usage_param(CMD, p)?;
    let level = level_param(CMD, p)?;
    let rise = number(CMD, p, "rise")?.map(|m| m * 1000.0);
    let couplers = match p.get("couplers") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(CMD, "`couplers` must be true or false"))?),
    };
    let label = super::elec::label_param(CMD, p)?;
    let extra = number(CMD, p, "extra")?;
    let sub = super::subnet::SubnetEdit::read(CMD, p)?;
    let d: &Drawing = s.doc()?;
    let mut next: Vec<(Handle, TrunkingParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let (mut tp, ..) = d.trunking_ends(*h).ok_or_else(|| other("Select trunking only."))?;
        if let Some(u) = usage {
            tp.usage = u;
        }
        if let Some((w, ht)) = size_param(CMD, p, (tp.width_mm, tp.height_mm))? {
            (tp.width_mm, tp.height_mm) = (w, ht);
            // A vertical length is as long as it is wide, in plan.
            if tp.rise_mm.is_some() {
                tp.length = tp.units.to_units(w);
            }
        }
        if let Some(l) = level {
            tp.level_mm = l;
        }
        if let Some(r) = rise {
            if tp.rise_mm.is_none() {
                return Err(bad(CMD, "`rise` is for a vertical length"));
            }
            tp.rise_mm = Some(r);
        }
        if let Some(show) = couplers {
            tp.hide_couplers = !show;
        }
        if let Some(show) = label {
            tp.hide_label = !show;
        }
        tp.extra_m = extra.unwrap_or(tp.extra_m);
        if p.get("reserve").is_some() {
            tp.reserve_percent = number(CMD, p, "reserve")?;
        }
        sub.name_run(&mut tp.subnetwork, &mut tp.subnetwork_colour, |n| {
            super::subnet::known_colour(
                d.model
                    .iter()
                    .filter_map(|e| cadcraft_doc::trunking_of(e))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(|x| (x.subnetwork.as_str(), x.subnetwork_colour.as_deref())),
                n,
            )
        });
        tp.validate().map_err(doc_err)?;
        next.push((*h, tp));
    }
    // A colour given to a sub-network goes to all of its runs, selected or not.
    if let Some(c) = &sub.colour {
        let names: Vec<String> = next.iter().map(|(_, x)| x.subnetwork.clone()).filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            return Err(bad(CMD, "name a sub-network before giving it a colour"));
        }
        for (_, x) in next.iter_mut().filter(|(_, x)| !x.subnetwork.is_empty()) {
            x.subnetwork_colour.clone_from(c);
        }
        let others: Vec<(Handle, TrunkingParams)> = d
            .model
            .iter()
            .filter(|e| !hs.contains(&e.handle))
            .filter_map(|e| cadcraft_doc::trunking_of(e).map(|x| (e.handle, x)))
            .filter(|(_, x)| names.iter().any(|n| n.eq_ignore_ascii_case(&x.subnetwork)))
            .map(|(h, mut x)| {
                x.subnetwork_colour.clone_from(c);
                (h, x)
            })
            .collect();
        next.extend(others);
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, tp) in &next {
        d.regenerate_trunking(*h, tp).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Point,
    Usage,
    Size,
    Rise,
}

struct TrunkingAddM {
    last: TrunkingLastUsed,
    pts: Vec<Vec2>,
    handles: Vec<Handle>,
    /// The runs laid between the points, and the offset of each one's axis to the left of the points.
    runs: Vec<Handle>,
    offs: Vec<f64>,
    ask: Ask,
}

impl TrunkingAddM {
    fn new(s: &Session) -> Self {
        TrunkingAddM { last: s.last_used.trunking.clone(), pts: Vec::new(), handles: Vec::new(), runs: Vec::new(), offs: Vec::new(), ask: Ask::Point }
    }

    fn size_text(&self) -> String {
        let (w, h) = self.last.size();
        format!("{w}x{h}")
    }

    fn settings(&self, s: &mut Session) {
        s.echo(format!(
            "Current settings: Usage = {}, Size = {}, Justification = {}",
            self.last.usage.name(),
            self.size_text(),
            self.last.justification.name()
        ));
    }

    fn params(&self, s: &Session) -> Result<TrunkingParams> {
        params(s, self.last.usage, self.last.size())
    }

    fn point(&mut self, s: &mut Session, p: Vec2) -> Result<Step> {
        if let Some(last) = self.pts.last().copied() {
            if last.near(p, 1e-9) {
                return Ok(Step::Continue);
            }
            let tp = self.params(s)?;
            let (mut pts, mut offs) = (self.pts.clone(), self.offs.clone());
            pts.push(p);
            offs.push(offset(self.last.justification, &tp));
            let (a, b) = super::duct::shifted(&pts, &offs, offs.len() - 1);
            match add_run(s, &tp, a, b) {
                Ok(h) => {
                    self.handles.push(h);
                    self.runs.push(h);
                    (self.pts, self.offs) = (pts, offs);
                    // The run before meets this one at the corner of their sides.
                    self.relay(s, self.runs.len().saturating_sub(2))?;
                    s.last_used.trunking = self.last.clone();
                }
                Err(e) => s.echo(e.to_string()),
            }
            s.last_point = p;
            return Ok(Step::Continue);
        }
        self.pts.push(p);
        s.last_point = p;
        Ok(Step::Continue)
    }

    /// Puts the end of run `k` back on the corner of its line with the next one (its own end when it is the last).
    fn relay(&self, s: &mut Session, k: usize) -> Result<()> {
        if let Some(h) = self.runs.get(k).copied() {
            let (_, b) = super::duct::shifted(&self.pts, &self.offs, k);
            s.doc_mut()?.stretch_trunking_grip(h, 2, b).map_err(doc_err)?;
        }
        Ok(())
    }

    /// The vertical length at the last point, its width along the last segment.
    fn rise(&mut self, s: &mut Session, metres: f64) -> Result<()> {
        let Some(at) = self.pts.last().copied() else { return Ok(()) };
        let angle = self.pts.len().checked_sub(2).and_then(|i| self.pts.get(i)).map_or(0.0, |a| (at - *a).angle());
        let tp = self.params(s)?;
        let h = add_rise(s, &tp, at, angle, metres * 1000.0)?;
        self.handles.push(h);
        s.last_used.trunking = self.last.clone();
        Ok(())
    }

    fn option(&mut self, s: &mut Session, i: &Input) -> Result<Step> {
        let text = match i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        let ask = std::mem::replace(&mut self.ask, Ask::Point);
        match (ask, text.as_deref()) {
            (Ask::Usage, Some(t)) => {
                let u = TrunkingUsage::parse(t).ok_or_else(|| other("Enter Clim, Electric, Perforated or Wire."))?;
                // Another use starts at its usual size.
                if u != self.last.usage {
                    self.last.size = None;
                }
                self.last.usage = u;
            }
            (Ask::Size, Some(t)) => self.last.size = Some(parse_size(t).ok_or_else(|| other("Enter the size as width x height, mm: 80x60."))?),
            (Ask::Rise, Some(t)) => {
                let m = t
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|m| m.is_finite() && *m != 0.0)
                    .ok_or_else(|| other("Requires a height in metres, not 0."))?;
                self.rise(s, m)?;
                return Ok(Step::Continue);
            }
            _ => {}
        }
        self.settings(s);
        Ok(Step::Continue)
    }
}

impl Interactive for TrunkingAddM {
    fn name(&self) -> &'static str {
        "TRUNKINGADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Usage => {
                Prompt::new("Enter trunking use", super::curves::KW).kw(&["Clim", "Electric", "Perforated", "Wire"]).default(match self.last.usage {
                    TrunkingUsage::Clim => "Clim",
                    TrunkingUsage::Electric => "Electric",
                    TrunkingUsage::PerforatedTray => "Perforated",
                    TrunkingUsage::WireTray => "Wire",
                })
            }
            Ask::Size => Prompt::new("Enter trunking size (width x height, mm)", Accept::TEXT).default(self.size_text()),
            Ask::Rise => Prompt::new("Enter height of the vertical length (m, negative: down)", Accept::TEXT),
            Ask::Point => match self.pts.last().copied() {
                None => Prompt::new("Specify start point of trunking", Accept::POINT).kw(&["Usage", "Size"]),
                last => Prompt::new("Specify next point", Accept::POINT).kw(&["Vertical", "Size", "Undo"]).base_opt(last),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != Ask::Point {
            return self.option(s, &i);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Usage" => self.ask = Ask::Usage,
                    "Size" => self.ask = Ask::Size,
                    "Vertical" if !self.pts.is_empty() => self.ask = Ask::Rise,
                    "Undo" => {
                        if let Some(h) = self.handles.pop() {
                            let was_run = self.runs.last() == Some(&h);
                            s.doc_mut()?.remove_entity(h);
                            if was_run {
                                self.pts.pop();
                                self.runs.pop();
                                self.offs.pop();
                                if let Some(k) = self.runs.len().checked_sub(1) {
                                    self.relay(s, k)?;
                                }
                            }
                        } else {
                            self.pts.pop();
                        }
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => self.point(s, p),
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<EntityKind> {
        self.pts.last().map(|l| vec![EntityKind::Line(cadcraft_doc::Line { a: l.to3(0.0), b: c.to3(0.0) })]).unwrap_or_default()
    }
    fn cycle_alignment(&mut self, s: &mut Session) -> Option<String> {
        if self.ask != Ask::Point {
            return None;
        }
        self.last.justification = self.last.justification.next();
        s.last_used.trunking.justification = self.last.justification;
        Some(format!("Justification = {}", self.last.justification.name()))
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The run under way, as wide as it will be, on the side Tab chose.
        let (Ask::Point, Some(last), Ok(p)) = (self.ask, self.pts.last().copied(), self.params(s)) else { return Vec::new() };
        if last.near(c, 1e-9) {
            return Vec::new();
        }
        let (mut pts, mut offs) = (self.pts.clone(), self.offs.clone());
        pts.push(c);
        offs.push(offset(self.last.justification, &p));
        let (a, b) = super::duct::shifted(&pts, &offs, offs.len() - 1);
        let p = TrunkingParams { length: a.dist(b), ..p };
        p.generate(false).map(|pieces| cadcraft_doc::preview_entities(pieces, a, (b - a).angle())).unwrap_or_default()
    }
}
