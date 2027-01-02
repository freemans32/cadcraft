//! Curtain walls in plan: CURTAINADD draws a glazed façade along a path, CURTAINEDIT changes the ones already drawn.

use cadcraft_doc::{CurtainFill, CurtainGlazing, CurtainParams, Handle, HvacUnits, curtain_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{DesignLastUsed, Growing, doc_err, flag, next_name, number, other, parse_number};
use super::{CommandSpec, bad, str_param};

use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;
const MAX_POINTS: usize = cadcraft_doc::MAX_DESIGN_VERTICES;

use super::structure::RunJust;

/// What a curtain wall is made of, as CURTAINADD and CURTAINEDIT take it.
macro_rules! grid_doc {
    () => {
        "bays? ([mm]: the width of each module from the start, the next ones even; [] for all even), \
         transoms? (a number: so many, the first at the height of a sill; [mm]: their heights over the foot; null: one every `transom`), \
         panels? ([{bay?, row?, fill: glazed|solid|window|door}], bay from 1 at the first point, row from 1 at the foot, all of them without it; a door takes the foot of its module), \
         glazing? (clear|tinted|opal|mirror), colour? (\"#rrggbb\": the frame and the solid panels), outsideRight? (outside, where the doors open, is on the right of the points as they run; default the left)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("curtainadd", "Curtain Wall", run_curtainadd)
            .menu(&["Draw", "Architecture", "Curtain Wall"])
            .params(
                concat!(
                    "{points (2 or more), height? (mm, default 3000), panel? (mm: the widest a module is, default 1500), transom? (mm: the transoms, default 1200), depth? (mm: the frame, default 100), ",
                    grid_doc!(),
                    ", elevation? (m: the foot), name?, labelHeight? (mm), justification? (center|left|right: the points are the middle of the frame, its left face or its right face as it runs)} \
                     → {handle, panels, mullions, transoms, area (m²), glazedArea, solidArea (m²), doors, windows, length (m), warnings}"
                ),
            )
            .interactive(|s| Ok(Box::new(CurtainAddM::new(s)))),
        CommandSpec::new("curtainedit", "Edit Curtain Wall", run_curtainedit).params(
            concat!("{handle | handles: curtain walls, name?, height?, panel?, transom?, depth?, ", grid_doc!(), ", elevation? (m), showLabel?} → {changed}"),
        ),
        CommandSpec::new("curtainsetup", "Curtain Wall Settings", run_curtainsetup).params(concat!(
            "{height?, panel?, transom?, depth?, ",
            grid_doc!(),
            ", elevation? (m)}: what the next curtain wall drawn by hand is; `panels` are those of a façade of 6 m then 3 m, and a longer one goes on as its last module → {warnings}",
        )),
    ]
}

/// Puts what `p` says of the sizes and the grid in `c`.
fn set_grid(cmd: &'static str, p: &Value, c: &mut CurtainParams) -> Result<()> {
    let list = |key: &str| -> Result<Option<Vec<f64>>> {
        let Some(v) = p.get(key).and_then(Value::as_array) else { return Ok(None) };
        if v.len() > 5000 {
            return Err(bad(cmd, format!("`{key}` is too long")));
        }
        v.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a list of sizes in mm")))
    };
    c.height_mm = number(cmd, p, "height")?.unwrap_or(c.height_mm);
    c.panel_mm = number(cmd, p, "panel")?.unwrap_or(c.panel_mm);
    if let Some(v) = number(cmd, p, "transom")? {
        // Their spacing typed takes the place of the heights set before.
        (c.transom_mm, c.transoms_mm) = (v, None);
    }
    c.depth_mm = number(cmd, p, "depth")?.unwrap_or(c.depth_mm);
    c.elevation_mm = number(cmd, p, "elevation")?.map_or(c.elevation_mm, |m| m * 1000.0);
    c.outside_right = flag(cmd, p, "outsideRight")?.unwrap_or(c.outside_right);
    c.colour = super::roofedge::colour(cmd, p, "colour")?.unwrap_or_else(|| c.colour.clone());
    if let Some(t) = str_param(p, "glazing") {
        c.glazing = CurtainGlazing::parse(t).ok_or_else(|| bad(cmd, "`glazing` is clear, tinted, opal or mirror"))?;
    }
    if let Some(w) = list("bays")? {
        c.bays_mm = w;
    } else if p.get("bays").is_some() {
        return Err(bad(cmd, "`bays` is a list of widths in mm"));
    }
    match p.get("transoms") {
        None => {}
        Some(Value::Null) => c.transoms_mm = None,
        Some(Value::Array(_)) => c.transoms_mm = list("transoms")?,
        Some(v) => {
            let n = v
                .as_f64()
                .filter(|n| (0.0..=40.0).contains(n) && n.fract() == 0.0)
                .ok_or_else(|| bad(cmd, "`transoms` is how many there are, 0 to 40, or the list of their heights in mm"))?;
            c.transoms_mm = Some(c.shared_transoms(n as usize));
        }
    }
    c.validate().map_err(doc_err)?;
    let Some(panels) = p.get("panels") else { return Ok(()) };
    let panels = panels.as_array().filter(|a| a.len() <= 5000).ok_or_else(|| bad(cmd, "`panels` is a list of {bay, row, fill}"))?;
    let (bays, rows) = (c.modules().len(), c.levels().len() + 1);
    for one in panels {
        let fill =
            str_param(one, "fill").and_then(CurtainFill::parse).ok_or_else(|| bad(cmd, "the `fill` of a panel is glazed, solid, window or door"))?;
        let place = |key: &str, most: usize| -> Result<std::ops::Range<usize>> {
            match one.get(key) {
                None | Some(Value::Null) => Ok(0..most),
                Some(v) => match v.as_u64().and_then(|v| usize::try_from(v).ok()).filter(|v| (1..=most).contains(v)) {
                    Some(v) => Ok(v - 1..v),
                    None => Err(bad(cmd, format!("`{key}` of a panel is 1 to {most}"))),
                },
            }
        };
        let (over, up) = (place("bay", bays)?, place("row", rows)?);
        let up = if fill == CurtainFill::Door { 0..1 } else { up };
        if over.len() * up.len() + c.cells.len() > 10_000 {
            return Err(bad(cmd, "too many panels are set one by one"));
        }
        for (bay, row) in over.flat_map(|b| up.clone().map(move |r| (b, r))) {
            c.set_cell(bay, row, fill);
        }
    }
    c.validate().map_err(doc_err)
}

/// The path of a curtain wall `depth_mm` deep whose points clicked are the line `just` says: its middle, its corners at the corners of
/// the shifted segments.
fn justified(s: &Session, pts: &[Vec2], just: RunJust, depth_mm: f64) -> Result<Vec<Vec2>> {
    let off = just.offset(HvacUnits::of(s.doc()?).to_units(depth_mm) / 2.0);
    if off == 0.0 || pts.len() < 2 {
        return Ok(pts.to_vec());
    }
    let offs = vec![off; pts.len() - 1];
    let mut out = vec![super::duct::shifted(pts, &offs, 0).0];
    out.extend((0..offs.len()).map(|k| super::duct::shifted(pts, &offs, k).1));
    Ok(out)
}

/// A façade with a corner, mm, for the picture of the next one: outside is on its left.
pub(super) fn sample() -> CurtainParams {
    CurtainParams::new("MR", vec![Vec2::ZERO, Vec2::new(6000.0, 0.0), Vec2::new(6000.0, -3000.0)], HvacUnits::default())
}

fn run_curtainsetup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut c = s.last_used.design.curtain.clone();
    set_grid("curtainsetup", p, &mut c)?;
    let warnings = c.warnings();
    s.last_used.design.curtain = c;
    Ok(json!({ "warnings": warnings }))
}

/// A curtain wall made as `last` is along the points clicked: the modules past those of `last` are as its last one without a door.
fn made(s: &Session, last: &DesignLastUsed, name: &str, pts: &[Vec2]) -> Result<CurtainParams> {
    let (path, units) = (justified(s, pts, last.curtain_justification, last.curtain.depth_mm)?, HvacUnits::of(s.doc()?));
    let last = &last.curtain;
    let mut c = CurtainParams { name: name.into(), path, units, ..last.clone() };
    if c.validate().is_err() {
        // Said when it is added.
        return Ok(c);
    }
    let (known, there) = (last.modules().len(), c.modules().len());
    c.cells.retain(|x| x.bay < there);
    if let Some(like) = (0..known).rev().find(|b| !last.has_door(*b)) {
        let fills: Vec<_> = last.cells.iter().filter(|x| x.bay == like).copied().collect();
        c.cells.extend((known..there).flat_map(|bay| fills.iter().map(move |x| cadcraft_doc::CurtainCell { bay, ..*x })));
    }
    Ok(c)
}

fn add_curtain(s: &mut Session, p: CurtainParams) -> Result<(Handle, cadcraft_doc::CurtainCount, f64)> {
    p.validate().map_err(doc_err)?;
    let (count, length) = (p.count(), p.length_mm() / 1000.0);
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_curtain(&space, common, p).map_err(doc_err)?;
    Ok((h, count, length))
}

fn run_curtainadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "curtainadd";
    let raw = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(CMD, "`points` (2 or more) is required"))?;
    if raw.len() > MAX_POINTS {
        return Err(bad(CMD, format!("a curtain wall has at most {MAX_POINTS} points")));
    }
    let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
    let path = super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?);
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "MR", |e| curtain_of(e).map(|p| p.name))?,
    };
    let mut c = CurtainParams::new(&name, path, HvacUnits::of(s.doc()?));
    c.height_mm = s.last_used.design.curtain.height_mm;
    c.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(c.label_height_mm);
    let just = RunJust::param(CMD, p)?.unwrap_or_default();
    // The line the modules are measured on is the middle of the frame.
    c.path = justified(s, &c.path, just, number(CMD, p, "depth")?.unwrap_or(c.depth_mm))?;
    set_grid(CMD, p, &mut c)?;
    let warnings = c.warnings();
    let (h, n, length) = add_curtain(s, c)?;
    Ok(json!({ "handle": h.hex(), "panels": n.panels, "mullions": n.mullions, "transoms": n.transoms, "area": n.area_m2, "glazedArea": n.glazed_m2,
        "solidArea": n.solid_m2, "doors": n.doors, "windows": n.windows, "length": length, "warnings": warnings }))
}

fn run_curtainedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "curtainedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} curtain walls")));
    }
    let show = flag(CMD, p, "showLabel")?;
    let name = str_param(p, "name").map(|n| n.trim().to_string());
    let mut next: Vec<(Handle, CurtainParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let mut c = curtain_of(e).ok_or_else(|| other("Select curtain walls only."))?;
        set_grid(CMD, p, &mut c)?;
        c.show_label = show.unwrap_or(c.show_label);
        if let Some(n) = &name {
            c.name = n.clone();
        }
        c.validate().map_err(doc_err)?;
        next.push((*h, c));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, c) in &next {
        d.regenerate_curtain(*h, c).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive form
// ---------------------------------------------------------------------------------------------------------------

struct CurtainAddM {
    last: DesignLastUsed,
    pts: Vec<Vec2>,
    made: Growing,
    asking_height: bool,
}

impl CurtainAddM {
    fn new(s: &Session) -> Self {
        CurtainAddM { last: s.last_used.design.clone(), pts: Vec::new(), made: Growing::default(), asking_height: false }
    }
    /// Makes the façade follow the points `pts`, its frame on the side chosen.
    fn follow(&mut self, s: &mut Session, pts: &[Vec2]) -> Result<()> {
        let mut grown = std::mem::take(&mut self.made);
        let path = if pts.len() > 1 { justified(s, pts, self.last.curtain_justification, self.last.curtain.depth_mm) } else { Ok(pts.to_vec()) };
        let add = |s: &mut Session, _| {
            let c = made(s, &self.last, &next_name(s, "MR", |e| curtain_of(e).map(|p| p.name))?, pts)?;
            let (h, ..) = add_curtain(s, c)?;
            s.last_used.design = self.last.clone();
            Ok(h)
        };
        let redo = |s: &mut Session, h, path| {
            let name = s.doc()?.entity(h).and_then(|e| curtain_of(e)).map_or_else(String::new, |c| c.name);
            let c = CurtainParams { path, ..made(s, &self.last, &name, pts)? };
            s.doc_mut()?.regenerate_curtain(h, &c).map_err(doc_err)
        };
        let done = path.and_then(|path| grown.follow(s, path, add, redo));
        self.made = grown;
        done
    }
    fn finish(&self, s: &mut Session) -> Step {
        if let Some(c) = self.made.current(s).and_then(|h| curtain_of(s.doc().ok()?.entity(h)?)) {
            let n = c.count();
            s.echo(format!("Curtain wall {}: {:.2} m, {} panels, {:.1} m²", c.name, c.length_mm() / 1000.0, n.panels, n.area_m2));
        }
        Step::Done
    }
}

impl Interactive for CurtainAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "CURTAINADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.asking_height {
            return Prompt::new("Enter the height of the curtain wall (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.curtain.height_mm));
        }
        match self.pts.len() {
            0 => Prompt::new("Specify start point of the curtain wall", Accept::POINT).kw(&["Height"]),
            n => {
                let words: &[&str] = if n > 2 { &["Close", "Undo"] } else { &["Undo"] };
                Prompt::new("Specify next point", Accept::POINT).kw(words).base_opt(self.pts.last().copied())
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.asking_height {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                match parse_number(t).filter(|v| (300.0..=100_000.0).contains(v)) {
                    Some(v) => self.last.curtain.height_mm = v,
                    None => {
                        s.echo("Requires a height of 300 to 100000 mm.");
                        return Ok(Step::Continue);
                    }
                }
            }
            self.asking_height = false;
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Height" => self.asking_height = true,
                    "Close" if self.pts.len() > 2 => {
                        self.follow(s, &self.pts.iter().chain(self.pts.first()).copied().collect::<Vec<_>>())?;
                        return Ok(self.finish(s));
                    }
                    "Undo" => {
                        self.pts.pop();
                        self.follow(s, &self.pts.clone())?;
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                if self.pts.len() < MAX_POINTS && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    // A side that cannot be is refused, and the point with it.
                    self.follow(s, &self.pts.iter().copied().chain([p]).collect::<Vec<_>>())?;
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= 2 => Ok(self.finish(s)),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn cycle_alignment(&mut self, s: &mut Session) -> Option<String> {
        if self.asking_height {
            return None;
        }
        self.last.curtain_justification = self.last.curtain_justification.next();
        s.last_used.design.curtain_justification = self.last.curtain_justification;
        // The sides placed go to the side chosen too.
        if let Err(e) = self.follow(s, &self.pts.clone()) {
            s.echo(e.to_string());
        }
        Some(format!("Justification = {}", self.last.curtain_justification.name()))
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The façade as it will be drawn, its frame on the side Tab chose.
        let mut pts = self.pts.clone();
        if self.asking_height || pts.is_empty() || pts.last().is_some_and(|l| l.near(c, 1e-9)) {
            return Vec::new();
        }
        pts.push(c);
        let Ok(mut p) = made(s, &self.last, "MR", &pts) else { return Vec::new() };
        p.show_label = false;
        let at = p.path[0];
        p.path.iter_mut().for_each(|v| *v -= at);
        p.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, 0.0)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        let mut pts = self.pts.clone();
        pts.push(c);
        pts.windows(2).map(|w| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: w[0].to3(0.0), b: w[1].to3(0.0) })).collect()
    }
}
