//! Fences: FENCEADD draws one along points, FENCEEDIT changes the ones already drawn, FENCEGATE puts a gate in one.

use cadcraft_doc::{
    FENCE_MODELS, FenceBase, FenceGate, FenceGateKind, FenceInfill, FenceMasonry, FenceMaterial, FenceParams, FencePostKind, FenceSlope, Handle,
    HvacUnits, fence_of,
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
         gates? ([{at, width (mm along it), kind? (swing|double|sliding), solid?, flip? (opens on the right), hingeEnd?}])"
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
        CommandSpec::new("fenceedit", "Edit Fence", run_fenceedit)
            .params(concat!("{handle | handles: fences, name?, ", make_doc!(), ", showLabel?} → {changed, warnings}")),
        CommandSpec::new("fencegate", "Fence Gate", run_fencegate)
            .menu(&["Draw", "Architecture", "Fence Gate"])
            .params(
                "{at ([x, y]: the middle of the gate, on the fence or near it), handle? (the fence; else the nearest), width? (mm, default 1000 for a swing gate, 3000 for two leaves, 3500 for a sliding one), \
                 kind? (swing|double|sliding), solid? (a solid panel; else as the fence is), flip? (opens, or slides, on the right of the fence as it was drawn), hingeEnd? (hinges, or the side it slides to, at the far end)} \
                 → {handle, gates, warnings}",
            )
            .interactive(|_| Ok(Box::new(GateM { kind: FenceGateKind::Swing, width_mm: usual_width(FenceGateKind::Swing), solid: false, ask: GateAsk::Point }))),
    ]
}

/// The width of a gate nobody chose, mm.
fn usual_width(k: FenceGateKind) -> f64 {
    match k {
        FenceGateKind::Swing => 1000.0,
        FenceGateKind::Double => 3000.0,
        FenceGateKind::Sliding => 3500.0,
    }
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
            gate(cmd, g, at_mm)
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// The gate `p` describes, from `at_mm` along the fence.
fn gate(cmd: &str, p: &Value, at_mm: f64) -> Result<FenceGate> {
    let kind = word(cmd, p, "kind", FenceGateKind::ALL, FenceGateKind::parse)?.unwrap_or_default();
    Ok(FenceGate {
        at_mm,
        width_mm: number(cmd, p, "width")?.unwrap_or_else(|| usual_width(kind)),
        kind,
        solid: flag(cmd, p, "solid")?.unwrap_or(false),
        flip: flag(cmd, p, "flip")?.unwrap_or(false),
        hinge_end: flag(cmd, p, "hingeEnd")?.unwrap_or(false),
    })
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

/// Puts a gate in the fence nearest `at`, or in `only`, its middle there.
fn gate_at(s: &mut Session, at: Vec2, only: Option<Handle>, g: FenceGate) -> Result<(Handle, FenceParams)> {
    let d = s.doc()?;
    let store = d.space(&s.space()).ok_or_else(|| other("Cannot find that object."))?;
    let (_, along, h) = store
        .iter()
        .filter(|e| only.is_none_or(|h| e.handle == h))
        .filter_map(|e| d.fence_place(e.handle, at).map(|(away, along)| (away, along, e.handle)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or_else(|| other("Select a fence."))?;
    let mut f = d.entity(h).and_then(|e| fence_of(e)).ok_or_else(|| other("Select a fence."))?;
    f.gates.push(FenceGate { at_mm: f.gate_start(along, g.width_mm), ..g });
    f.gates.sort_by(|a, b| a.at_mm.total_cmp(&b.at_mm));
    s.doc_mut()?.regenerate_fence(h, &f).map_err(doc_err)?;
    Ok((h, f))
}

fn run_fencegate(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "fencegate";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let only = match str_param(p, "handle") {
        Some(h) => Some(Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`handle` is not a handle"))?),
        None => None,
    };
    let g = gate(CMD, p, 0.0)?;
    let (h, f) = gate_at(s, at, only, g)?;
    Ok(json!({ "handle": h.hex(), "gates": f.gates.len(), "warnings": f.warnings() }))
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
    ask: FenceAsk,
}

impl FenceAddM {
    fn new(s: &Session) -> Self {
        FenceAddM { last: s.last_used.design.clone(), pts: Vec::new(), ask: FenceAsk::Point }
    }
    fn params(&self, s: &Session, name: &str, path: Vec<Vec2>) -> Result<FenceParams> {
        let mut f = FenceParams::new(name, path, HvacUnits::of(s.doc()?));
        f.set_model(self.last.fence_model);
        f.height_mm = self.last.fence_height_mm.unwrap_or(f.height_mm);
        Ok(f)
    }
    fn finish(&mut self, s: &mut Session, path: Vec<Vec2>) -> Result<Step> {
        let name = next_name(s, "CL", |e| fence_of(e).is_some())?;
        let f = self.params(s, &name, path)?;
        let made = f.label_text();
        match add_fence(s, f) {
            Ok(r) => {
                s.last_used.design = self.last.clone();
                s.echo(format!("Fence {made}: {:.2} m, {} posts", r["length"].as_f64().unwrap_or(0.0), r["posts"]));
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for FenceAddM {
    fn name(&self) -> &'static str {
        "FENCEADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            FenceAsk::Kind => Prompt::new("Choose the fence", Accept::TEXT).kw(&MODELS.map(|m| m.0)),
            FenceAsk::Height => {
                let p = Prompt::new("Enter the height of the fence (mm)", Accept::NUMBER);
                match self.last.fence_height_mm {
                    Some(h) => p.default(format!("{h:.0}")),
                    None => p,
                }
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
                        Some(v) => self.last.fence_height_mm = Some(v),
                        None => s.echo("Requires a height of 300 to 6000 mm."),
                    }
                } else if let Some((_, m)) = MODELS.iter().find(|m| m.0.eq_ignore_ascii_case(t.trim())) {
                    // Each model has its own height.
                    (self.last.fence_model, self.last.fence_height_mm) = (m, None);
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
                        let mut path = self.pts.clone();
                        path.push(path[0]);
                        return self.finish(s, path);
                    }
                    "Undo" => {
                        self.pts.pop();
                    }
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
            Input::Enter if self.pts.len() >= 2 => self.finish(s, self.pts.clone()),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The fence as it will be drawn.
        let mut pts = self.pts.clone();
        if self.ask != FenceAsk::Point || pts.is_empty() || pts.last().is_some_and(|l| l.near(c, 1e-9)) {
            return Vec::new();
        }
        pts.push(c);
        let at = pts[0];
        let Ok(mut f) = self.params(s, "CL", pts.iter().map(|v| *v - at).collect()) else { return Vec::new() };
        f.show_label = false;
        f.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, 0.0)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        let mut pts = self.pts.clone();
        pts.push(c);
        pts.windows(2).map(|w| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: w[0].to3(0.0), b: w[1].to3(0.0) })).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GateAsk {
    Point,
    Width,
    Kind,
}

struct GateM {
    kind: FenceGateKind,
    width_mm: f64,
    solid: bool,
    ask: GateAsk,
}

impl Interactive for GateM {
    fn name(&self) -> &'static str {
        "FENCEGATE"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            GateAsk::Point => Prompt::new("Click on the fence where the gate goes", Accept::POINT).kw(&["Kind", "Width", "Opaque"]),
            GateAsk::Width => Prompt::new("Enter the width of the gate (mm)", Accept::NUMBER).default(format!("{:.0}", self.width_mm)),
            GateAsk::Kind => Prompt::new("Choose how the gate opens", Accept::TEXT).kw(&["Swing", "Double", "Sliding"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, i) {
            (GateAsk::Width, _) => {
                match text.as_deref().and_then(parse_number).filter(|v| (500.0..=15_000.0).contains(v)) {
                    Some(v) => self.width_mm = v,
                    None if text.is_some() => s.echo("Requires a width of 500 to 15000 mm."),
                    None => {}
                }
                self.ask = GateAsk::Point;
            }
            (GateAsk::Kind, _) => {
                if let Some(k) = text.as_deref().and_then(FenceGateKind::parse) {
                    (self.kind, self.width_mm) = (k, usual_width(k));
                }
                self.ask = GateAsk::Point;
            }
            (_, Input::Keyword(k)) if k == "Width" => self.ask = GateAsk::Width,
            (_, Input::Keyword(k)) if k == "Kind" => self.ask = GateAsk::Kind,
            (_, Input::Keyword(k)) if k == "Opaque" => {
                self.solid = !self.solid;
                s.echo(if self.solid { "The gate is filled by a solid panel." } else { "The gate is filled as the fence is." });
            }
            (_, Input::Point(p)) => {
                let g = FenceGate { at_mm: 0.0, width_mm: self.width_mm, kind: self.kind, solid: self.solid, flip: false, hinge_end: false };
                match gate_at(s, p, None, g) {
                    Ok((_, f)) => {
                        for w in f.warnings() {
                            s.echo(w);
                        }
                        return Ok(Step::Done);
                    }
                    Err(e) => s.echo(e.to_string()),
                }
            }
            (_, Input::Enter | Input::Cancel) => return Ok(Step::Cancel),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
