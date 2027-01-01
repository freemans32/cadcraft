//! Fences: FENCEADD draws one along points, FENCEEDIT changes the ones already drawn. GATEADD puts a gate in one.

use cadcraft_doc::{
    FENCE_MODELS, FenceBase, FenceGate, FenceInfill, FenceMasonry, FenceMaterial, FenceParams, FencePostKind, FenceSlope, Handle, HvacUnits, fence_of,
};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{DesignLastUsed, doc_err, flag, next_name, number, other, parse_number};
use super::railing::word;
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;
const MAX_POINTS: usize = cadcraft_doc::MAX_DESIGN_VERTICES;

/// What a fence is made of, as FENCEADD and FENCEEDIT take it.
macro_rules! make_doc {
    () => {
        "model? (panel|privacy|mesh|aluminium|openslats|boards|varied|composite|wall: sets everything below but the gates and the ground, then what else is given), \
         height? (mm over the ground, base included), infill? (panel|panelslats|mesh|slats|boards|trellis|solid), material? (steel|aluminium|wood|composite|pvc), \
         colour?, postColour? (\"#rrggbb\"), posts? (metal|wood|masonry), post? (mm: their side), spacing? (mm: the widest from axis to axis), cap?, \
         base? (none|plank|wall), baseHeight?, baseThickness? (mm), masonry? (render|stone: the low wall and the piers), \
         slat?, gap?, thickness? (mm: the slats, boards or laths; gap 0: they touch), vary? (mm: how much lower the lowest board is), mesh?, wire? (mm: a soft mesh), \
         slope? (raked|stepped), rise? (mm: how much higher the ground is at the last point) | ground? ([mm]: its height at each point; null: level), elevation? (m), \
         gates? ([{at (mm along it), and what GATEADD takes of a gate: width, kind?, solid?, flip?, hingeEnd?, ownLook?…}])"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("fenceadd", "Fence", run_fenceadd)
            .menu(&["Draw", "Architecture", "Fence"])
            .params(concat!(
                "{points (2 or more), closed? (back to the first point), ",
                make_doc!(),
                ", name?, labelHeight? (mm)} → {handle, posts, bays, gates, length (m), warnings}"
            ))
            .interactive(|s| Ok(Box::new(FenceAddM::new(s)))),
        CommandSpec::new("fenceedit", "Edit Fence", run_fenceedit).params(concat!(
            "{handle | handles: fences, name?, ",
            make_doc!(),
            ", showLabel?} → {changed, warnings}"
        )),
        CommandSpec::new("fencesetup", "Fence Settings", run_fencesetup).params(concat!(
            "{",
            make_doc!(),
            "}: what the next fence drawn by hand is → {warnings}"
        )),
    ]
}

/// The gates `p` lists, when it does.
fn gates(cmd: &str, p: &Value) -> Result<Option<Vec<FenceGate>>> {
    let list = match p.get("gates") {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v.as_array().ok_or_else(|| bad(cmd, "`gates` must be a list"))?,
    };
    if list.len() > cadcraft_doc::MAX_FENCE_GATES {
        return Err(bad(cmd, format!("a fence has at most {} gates", cadcraft_doc::MAX_FENCE_GATES)));
    }
    list.iter()
        .map(|g| {
            let at_mm = number(cmd, g, "at")?.ok_or_else(|| bad(cmd, "each gate needs `at` (mm)"))?;
            super::gate::fence_gate(cmd, g, at_mm)
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// Puts what `p` says in `f`.
fn change(cmd: &'static str, p: &Value, f: &mut FenceParams) -> Result<()> {
    if let Some(m) = word(cmd, p, "model", &FENCE_MODELS, |t| FENCE_MODELS.iter().map(|m| m.0).find(|m| m.eq_ignore_ascii_case(t.trim())))? {
        f.set_model(m);
    }
    f.infill = word(cmd, p, "infill", FenceInfill::ALL, FenceInfill::parse)?.unwrap_or(f.infill);
    f.material = word(cmd, p, "material", FenceMaterial::ALL, FenceMaterial::parse)?.unwrap_or(f.material);
    f.post = word(cmd, p, "posts", FencePostKind::ALL, FencePostKind::parse)?.unwrap_or(f.post);
    f.base = word(cmd, p, "base", FenceBase::ALL, FenceBase::parse)?.unwrap_or(f.base);
    f.masonry = word(cmd, p, "masonry", FenceMasonry::ALL, FenceMasonry::parse)?.unwrap_or(f.masonry);
    f.slope = word(cmd, p, "slope", FenceSlope::ALL, FenceSlope::parse)?.unwrap_or(f.slope);
    for (key, v) in [
        ("height", &mut f.height_mm),
        ("post", &mut f.post_mm),
        ("spacing", &mut f.spacing_mm),
        ("baseHeight", &mut f.base_height_mm),
        ("baseThickness", &mut f.base_thick_mm),
        ("slat", &mut f.slat_mm),
        ("gap", &mut f.gap_mm),
        ("thickness", &mut f.thick_mm),
        ("vary", &mut f.vary_mm),
        ("mesh", &mut f.mesh_mm),
        ("wire", &mut f.wire_mm),
    ] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    f.elevation_mm = number(cmd, p, "elevation")?.map_or(f.elevation_mm, |m| m * 1000.0);
    f.cap = flag(cmd, p, "cap")?.unwrap_or(f.cap);
    for (key, v) in [("colour", &mut f.colour), ("postColour", &mut f.post_colour)] {
        if let Some(c) = super::roofedge::colour(cmd, p, key)? {
            *v = c;
        }
    }
    if let Some(rise) = number(cmd, p, "rise")? {
        f.set_rise(rise);
    }
    match p.get("ground") {
        None => {}
        Some(Value::Null) => f.ground_mm = Vec::new(),
        Some(v) => {
            let list = v.as_array().filter(|a| a.len() == f.path.len()).and_then(|a| a.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>());
            f.ground_mm = list.ok_or_else(|| bad(cmd, format!("`ground` is a list of {} heights in mm, one for each point", f.path.len())))?;
        }
    }
    if let Some(list) = gates(cmd, p)? {
        f.gates = list;
    }
    f.validate().map_err(doc_err)
}

fn add_fence(s: &mut Session, f: FenceParams) -> Result<Value> {
    f.validate().map_err(doc_err)?;
    let w = f.build();
    let (length, gates, warnings) = (f.length_mm() / 1000.0, f.gates.len(), f.warnings());
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_fence(&space, common, f).map_err(doc_err)?;
    Ok(json!({ "handle": h.hex(), "posts": w.posts.len(), "bays": w.bays, "gates": gates, "length": length, "warnings": warnings }))
}

fn run_fenceadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "fenceadd";
    let raw = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(CMD, "`points` (2 or more) is required"))?;
    if raw.len() > MAX_POINTS {
        return Err(bad(CMD, format!("a fence has at most {MAX_POINTS} points")));
    }
    let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
    let mut path = super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?);
    if flag(CMD, p, "closed")?.unwrap_or(false) {
        path.extend(path.first().copied());
        path = super::distinct_points(&path);
    }
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "CL", |e| fence_of(e).is_some())?,
    };
    let mut f = FenceParams::new(&name, path, HvacUnits::of(s.doc()?));
    f.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(f.label_height_mm);
    change(CMD, p, &mut f)?;
    add_fence(s, f)
}

fn run_fenceedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "fenceedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} fences")));
    }
    let show = flag(CMD, p, "showLabel")?;
    let mut next: Vec<(Handle, FenceParams)> = Vec::with_capacity(hs.len());
    let mut warnings = Vec::new();
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let mut f = fence_of(e).ok_or_else(|| other("Select fences only."))?;
        if let Some(n) = str_param(p, "name") {
            f.name = n.trim().to_string();
        }
        f.show_label = show.unwrap_or(f.show_label);
        change(CMD, p, &mut f)?;
        warnings.extend(f.warnings());
        next.push((*h, f));
    }
    warnings.sort_unstable();
    warnings.dedup();
    let d = s.doc_mut()?;
    for (h, f) in &next {
        d.regenerate_fence(*h, f).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len(), "warnings": warnings }))
}

fn run_fencesetup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut f = s.last_used.design.fence.clone();
    change("fencesetup", p, &mut f)?;
    f.gates.clear();
    let warnings = f.warnings();
    s.last_used.design.fence = f;
    Ok(json!({ "warnings": warnings }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive forms
// ---------------------------------------------------------------------------------------------------------------

/// The ready models, as their options are typed.
const MODELS: [(&str, &str); 9] = [
    ("Panels", "panel"),
    ("Privacy", "privacy"),
    ("Mesh", "mesh"),
    ("Aluminium", "aluminium"),
    ("Openwork", "openslats"),
    ("Boards", "boards"),
    ("Varied", "varied"),
    ("Composite", "composite"),
    ("Wall", "wall"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FenceAsk {
    Point,
    Kind,
    Height,
}

struct FenceAddM {
    last: DesignLastUsed,
    pts: Vec<Vec2>,
    /// The fence in the drawing, from its first side on: each point makes it longer.
    made: Option<Handle>,
    ask: FenceAsk,
}

impl FenceAddM {
    fn new(s: &Session) -> Self {
        FenceAddM { last: s.last_used.design.clone(), pts: Vec::new(), made: None, ask: FenceAsk::Point }
    }
    fn params(&self, s: &Session, name: &str, path: Vec<Vec2>) -> Result<FenceParams> {
        let rise = self.last.fence.rise_mm();
        let mut f = FenceParams { name: name.into(), path, units: HvacUnits::of(s.doc()?), ground_mm: Vec::new(), ..self.last.fence.clone() };
        if rise != 0.0 {
            f.set_rise(rise);
        }
        Ok(f)
    }
    /// The fence under way, when it is still in the drawing.
    fn current(&self, s: &Session) -> Option<(Handle, FenceParams)> {
        let h = self.made?;
        Some((h, fence_of(s.doc().ok()?.entity(h)?)?))
    }
    /// Makes the fence follow `path`: it appears with its first side, and goes with it.
    fn follow(&mut self, s: &mut Session, mut path: Vec<Vec2>) -> Result<()> {
        let now = self.current(s);
        let Some(at) = path.first().copied().filter(|_| path.len() > 1) else {
            if let Some((h, _)) = now {
                s.doc_mut()?.remove_entity(h);
            }
            self.made = None;
            return Ok(());
        };
        match now {
            Some((h, now)) => {
                path.iter_mut().for_each(|p| *p -= at);
                let f = self.params(s, &now.name, path)?;
                f.validate().map_err(doc_err)?;
                s.doc_mut()?.regenerate_fence(h, &f).map_err(doc_err)?;
            }
            None => {
                let name = next_name(s, "CL", |e| fence_of(e).is_some())?;
                let f = self.params(s, &name, path)?;
                f.validate().map_err(doc_err)?;
                let (space, common) = (s.space(), s.current_common());
                self.made = Some(s.doc_mut()?.add_fence(&space, common, f).map_err(doc_err)?);
                s.last_used.design = self.last.clone();
            }
        }
        Ok(())
    }
    fn finish(&self, s: &mut Session) -> Step {
        if let Some((_, f)) = self.current(s) {
            s.echo(format!("Fence {}: {:.2} m, {} posts", f.label_text(), f.length_mm() / 1000.0, f.build().posts.len()));
        }
        Step::Done
    }
}

impl Interactive for FenceAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "FENCEADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            FenceAsk::Kind => Prompt::new("Choose the fence", Accept::TEXT).kw(&MODELS.map(|m| m.0)),
            FenceAsk::Height => {
                Prompt::new("Enter the height of the fence (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.fence.height_mm))
            }
            FenceAsk::Point => match self.pts.len() {
                0 => Prompt::new("Specify start point of the fence", Accept::POINT).kw(&["Kind", "Height"]),
                1 | 2 => Prompt::new("Specify next point", Accept::POINT).kw(&["Undo"]).base_opt(self.pts.last().copied()),
                _ => Prompt::new("Specify next point", Accept::POINT).kw(&["Close", "Undo"]).base_opt(self.pts.last().copied()),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != FenceAsk::Point {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                if self.ask == FenceAsk::Height {
                    match parse_number(t).filter(|v| (300.0..=6000.0).contains(v)) {
                        Some(v) => self.last.fence.height_mm = v,
                        None => s.echo("Requires a height of 300 to 6000 mm."),
                    }
                } else if let Some((_, m)) = MODELS.iter().find(|m| m.0.eq_ignore_ascii_case(t.trim())) {
                    // Each model has its own height.
                    self.last.fence.set_model(m);
                }
            }
            self.ask = FenceAsk::Point;
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Height" => self.ask = FenceAsk::Height,
                    "Kind" => self.ask = FenceAsk::Kind,
                    "Close" if self.pts.len() >= 3 => {
                        let path = self.pts.iter().chain(self.pts.first()).copied().collect();
                        self.follow(s, path)?;
                        return Ok(self.finish(s));
                    }
                    "Undo" => {
                        self.pts.pop();
                        self.follow(s, self.pts.clone())?;
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                if self.pts.len() < MAX_POINTS && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    // A side that cannot be is refused, and the point with it.
                    self.follow(s, self.pts.iter().copied().chain([p]).collect())?;
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= 2 => Ok(self.finish(s)),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The next side as it will be drawn; the others are in the drawing.
        let Some(at) = self.pts.last().copied().filter(|l| self.ask == FenceAsk::Point && !l.near(c, 1e-9)) else { return Vec::new() };
        let Ok(mut f) = self.params(s, "CL", vec![Vec2::ZERO, c - at]) else { return Vec::new() };
        f.show_label = false;
        f.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, 0.0)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        self.pts.last().map(|l| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: l.to3(0.0), b: c.to3(0.0) })).into_iter().collect()
    }
}
