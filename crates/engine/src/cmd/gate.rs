//! Gates: GATEADD draws one between two points or puts it in the fence clicked, GATEEDIT changes one, GATESETUP says what the next one is.

use cadcraft_doc::{
    FenceGate, FenceMaterial, FenceParams, GATE_MODELS, GateInfill, GateMotor, GateOpening, GateParams, GatePier, GateSpec, GateTop, Handle,
    HvacUnits, fence_of, gate_of,
};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{DesignLastUsed, doc_err, flag, next_name, number, other, parse_number};
use super::railing::{names_any, word};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;
/// How near a fence a click puts the gate in it, mm.
const NEAR_FENCE_MM: f64 = 300.0;
/// What gives a gate a look of its own in a fence.
const LOOK: [&str; 15] =
    ["model", "height", "clear", "infill", "slat", "gap", "thickness", "top", "tips", "material", "colour", "posts", "post", "postColour", "cap"];

/// What a gate is, as the commands take it.
macro_rules! make_doc {
    () => {
        "model? (slidingslats|swingslats|bars|half|boards|sheet|site|wicket|folding: sets everything below but the side it opens on, then what else is given), \
         kind? (swing|double|unequal|sliding|cantilever|folding), width?, height?, clear? (mm: under the leaves), flip? (opens on the right of its way), \
         hingeEnd? (hinges, or the side it slides to, at the far end), infill? (slats|uprights|bars|boards|solid|half|sheet|mesh|trellis), \
         slat?, gap?, thickness? (mm, null: as is usual), top? (flat|arched|hollow|slanted), tips? (points on the top), material? (steel|aluminium|wood|composite|pvc), colour? (\"#rrggbb\"), \
         posts? (none|metal|wood|render|stone), post? (mm, null: as is usual), postColour?, cap?, motor? (none|arm|underground for hinged leaves, none|rack for sliding ones), \
         open? (%: how far it is drawn open)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("gateadd", "Entrance Gate", run_gateadd)
            .menu(&["Draw", "Architecture", "Entrance Gate"])
            .params(concat!(
                "{points ([[x, y], [x, y]]: the two sides of its way, for a gate alone) | at ([x, y]: the middle of the gate, on a fence or near it), handle? (the fence; else the nearest), ",
                make_doc!(),
                ", ownLook? (in a fence: false takes the look of the fence; default true once its look is given), solid? (with the look of the fence: a solid panel), \
                 elevation? (m), name?, labelHeight? (mm)} → {handle, gates (in the fence) | leaves, warnings}"
            ))
            .interactive(|s| Ok(Box::new(GateAddM { last: s.last_used.design.clone(), ends: Vec::new(), ask: Ask::Point }))),
        CommandSpec::new("gateedit", "Edit Entrance Gate", run_gateedit).params(concat!(
            "{handle | handles: gates, or a fence with gate? (which of its gates, from 0), ",
            make_doc!(),
            ", name?, elevation? (m), showLabel? (a gate alone), at? (mm along the fence), ownLook?, solid?, remove? (true: takes it out of its fence)} → {changed, warnings}"
        )),
        CommandSpec::new("gatesetup", "Entrance Gate Settings", run_gatesetup)
            .params(concat!("{", make_doc!(), ", ownLook? (also in a fence)}: what the next gate drawn by hand is → {}")),
    ]
}

/// A size `p` gives, `null` for the usual one.
fn size(cmd: &str, p: &Value, key: &str, now: Option<f64>) -> Result<Option<f64>> {
    if p.get(key).is_some_and(Value::is_null) { Ok(None) } else { Ok(number(cmd, p, key)?.or(now)) }
}

/// Puts what `p` says in `g`.
fn change(cmd: &str, p: &Value, g: &mut GateSpec) -> Result<()> {
    if let Some(m) = word(cmd, p, "model", &GATE_MODELS, |t| GATE_MODELS.iter().map(|m| m.0).find(|m| m.eq_ignore_ascii_case(t.trim())))? {
        g.set_model(m);
    }
    g.kind = word(cmd, p, "kind", GateOpening::ALL, GateOpening::parse)?.unwrap_or(g.kind);
    g.infill = word(cmd, p, "infill", GateInfill::ALL, GateInfill::parse)?.unwrap_or(g.infill);
    g.top = word(cmd, p, "top", GateTop::ALL, GateTop::parse)?.unwrap_or(g.top);
    g.material = word(cmd, p, "material", FenceMaterial::ALL, FenceMaterial::parse)?.unwrap_or(g.material);
    g.pier = word(cmd, p, "posts", GatePier::ALL, GatePier::parse)?.unwrap_or(g.pier);
    for (key, v) in [("width", &mut g.width_mm), ("height", &mut g.height_mm), ("clear", &mut g.clear_mm), ("open", &mut g.open_pct)] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    for (key, v) in [("slat", &mut g.slat_mm), ("gap", &mut g.gap_mm), ("thickness", &mut g.thick_mm), ("post", &mut g.pier_mm)] {
        *v = size(cmd, p, key, *v)?;
    }
    for (key, v) in [("flip", &mut g.flip), ("hingeEnd", &mut g.hinge_end), ("tips", &mut g.points), ("cap", &mut g.cap)] {
        *v = flag(cmd, p, key)?.unwrap_or(*v);
    }
    for (key, v) in [("colour", &mut g.colour), ("postColour", &mut g.pier_colour)] {
        if let Some(c) = super::roofedge::colour(cmd, p, key)? {
            *v = c;
        }
    }
    match word(cmd, p, "motor", GateMotor::ALL, GateMotor::parse)? {
        Some(m) => g.motor = m,
        // Another kind of gate may not take the motor it had.
        None => g.settle(),
    }
    g.validate().map_err(doc_err)
}

/// Puts what `p` says in the gate `g` of a fence.
fn change_in_fence(cmd: &str, p: &Value, g: &mut FenceGate) -> Result<()> {
    change(cmd, p, &mut g.spec)?;
    g.at_mm = number(cmd, p, "at")?.unwrap_or(g.at_mm);
    g.solid = flag(cmd, p, "solid")?.unwrap_or(g.solid);
    g.own_look = flag(cmd, p, "ownLook")?.unwrap_or(g.own_look || names_any(p, &LOOK));
    Ok(())
}

/// The gate `p` describes, from `at_mm` along a fence.
pub(super) fn fence_gate(cmd: &str, p: &Value, at_mm: f64) -> Result<FenceGate> {
    let kind = word(cmd, p, "kind", GateOpening::ALL, GateOpening::parse)?.unwrap_or(GateOpening::Swing);
    let spec = GateSpec { kind, width_mm: GateSpec::usual_width(kind), ..Default::default() };
    let mut g = FenceGate { at_mm, spec, own_look: false, solid: false };
    let mut said = p.clone();
    if let Some(o) = said.as_object_mut() {
        o.remove("at");
    }
    change_in_fence(cmd, &said, &mut g)?;
    Ok(g)
}

/// The fence nearest `at`, or `only`, with how far it is and how far along it, mm.
fn fence_near(s: &Session, at: Vec2, only: Option<Handle>) -> Result<Option<(f64, f64, Handle)>> {
    let d = s.doc()?;
    let store = d.space(&s.space()).ok_or_else(|| other("Cannot find that object."))?;
    Ok(store
        .iter()
        .filter(|e| only.is_none_or(|h| e.handle == h))
        .filter_map(|e| d.fence_place(e.handle, at).map(|(away, along)| (away, along, e.handle)))
        .min_by(|a, b| a.0.total_cmp(&b.0)))
}

/// Puts gate `g` in fence `h`, its middle `along` mm along it.
fn put_in(s: &mut Session, h: Handle, along: f64, g: FenceGate) -> Result<FenceParams> {
    let mut f = s.doc()?.entity(h).and_then(|e| fence_of(e)).ok_or_else(|| other("Select a fence."))?;
    f.gates.push(FenceGate { at_mm: f.gate_start(along, &g), ..g });
    f.gates.sort_by(|a, b| a.at_mm.total_cmp(&b.at_mm));
    s.doc_mut()?.regenerate_fence(h, &f).map_err(doc_err)?;
    Ok(f)
}

fn add_alone(s: &mut Session, g: &GateParams, at: Vec2, rotation: f64) -> Result<Handle> {
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_gate(&space, common, g, at, rotation).map_err(doc_err)
}

fn run_gateadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gateadd";
    if let Some(at) = super::point_param(p, "at") {
        let only = match str_param(p, "handle") {
            Some(h) => Some(Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`handle` is not a handle"))?),
            None => None,
        };
        let g = fence_gate(CMD, p, 0.0)?;
        let (_, along, h) = fence_near(s, at, only)?.ok_or_else(|| other("Select a fence."))?;
        let f = put_in(s, h, along, g)?;
        return Ok(json!({ "handle": h.hex(), "gates": f.gates.len(), "warnings": f.warnings() }));
    }
    let ends: Option<Vec<Vec2>> = p.get("points").and_then(Value::as_array).and_then(|a| a.iter().map(super::point_value).collect());
    let Some([a, b]) = ends.as_deref() else {
        return Err(bad(CMD, "`points` (the two sides of its way) or `at` (on a fence) is required"));
    };
    let units = HvacUnits::of(s.doc()?);
    let mut spec = GateSpec::default();
    change(CMD, p, &mut spec)?;
    spec.width_mm = a.dist(*b) * units.mm_per_unit;
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "P", |e| gate_of(e).map(|p| p.name))?,
    };
    let mut g = GateParams::new(&name, spec, units);
    g.elevation_mm = number(CMD, p, "elevation")?.map_or(0.0, |m| m * 1000.0);
    g.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(g.label_height_mm);
    g.validate().map_err(doc_err)?;
    let h = add_alone(s, &g, *a, (*b - *a).angle())?;
    Ok(json!({ "handle": h.hex(), "leaves": g.build().leaves, "warnings": [] }))
}

/// What `p` says to a gate that is drawn: its way stays as wide, whatever the model.
fn change_drawn(p: &Value, width_mm: f64) -> Value {
    let mut said = p.clone();
    if let (true, Some(o)) = (names_any(p, &["model"]) && !names_any(p, &["width"]), said.as_object_mut()) {
        o.insert("width".into(), json!(width_mm));
    }
    said
}

fn edit_in_fence(cmd: &str, p: &Value, f: &mut FenceParams) -> Result<()> {
    let k = match p.get("gate").filter(|v| !v.is_null()) {
        Some(v) => v.as_u64().and_then(|k| usize::try_from(k).ok()).filter(|k| *k < f.gates.len()),
        None => (f.gates.len() == 1).then_some(0),
    };
    let k = k.ok_or_else(|| bad(cmd, "`gate` is the number of a gate of the fence, from 0"))?;
    if flag(cmd, p, "remove")?.unwrap_or(false) {
        f.gates.remove(k);
    } else {
        let said = change_drawn(p, f.gates[k].spec.width_mm);
        change_in_fence(cmd, &said, &mut f.gates[k])?;
    }
    f.validate().map_err(doc_err)
}

fn run_gateedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gateedit";
    enum Next {
        Alone(GateParams),
        InFence(FenceParams),
    }
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} gates")));
    }
    let mut next: Vec<(Handle, Next)> = Vec::with_capacity(hs.len());
    let mut warnings = Vec::new();
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        if let Some(mut f) = fence_of(e) {
            edit_in_fence(CMD, p, &mut f)?;
            warnings.extend(f.warnings());
            next.push((*h, Next::InFence(f)));
            continue;
        }
        let mut g = gate_of(e).ok_or_else(|| other("Select gates only."))?;
        change(CMD, &change_drawn(p, g.spec.width_mm), &mut g.spec)?;
        if let Some(n) = str_param(p, "name") {
            g.name = n.trim().to_string();
        }
        g.show_label = flag(CMD, p, "showLabel")?.unwrap_or(g.show_label);
        g.elevation_mm = number(CMD, p, "elevation")?.map_or(g.elevation_mm, |m| m * 1000.0);
        g.validate().map_err(doc_err)?;
        next.push((*h, Next::Alone(g)));
    }
    warnings.sort_unstable();
    warnings.dedup();
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, n) in &next {
        match n {
            Next::Alone(g) => d.regenerate_gate(*h, g),
            Next::InFence(f) => d.regenerate_fence(*h, f),
        }
        .map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len(), "warnings": warnings }))
}

fn run_gatesetup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gatesetup";
    let mut g = s.last_used.design.gate.clone();
    change(CMD, p, &mut g)?;
    let own = flag(CMD, p, "ownLook")?.unwrap_or(s.last_used.design.gate_own_look || names_any(p, &LOOK));
    (s.last_used.design.gate, s.last_used.design.gate_own_look) = (g, own);
    Ok(json!({}))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive form
// ---------------------------------------------------------------------------------------------------------------

/// The ready models, as their options are typed.
const MODELS: [(&str, &str); 9] = [
    ("Sliding", "slidingslats"),
    ("Leaves", "swingslats"),
    ("Bars", "bars"),
    ("Openwork", "half"),
    ("WOod", "boards"),
    ("Cantilever", "sheet"),
    ("Mesh", "site"),
    ("Wicket", "wicket"),
    ("Folding", "folding"),
];
/// How it opens, as its options are typed.
const KINDS: [(&str, GateOpening); 6] = [
    ("Swing", GateOpening::Swing),
    ("Double", GateOpening::Double),
    ("Unequal", GateOpening::Unequal),
    ("SLiding", GateOpening::Sliding),
    ("Cantilever", GateOpening::Cantilever),
    ("Folding", GateOpening::Folding),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Point,
    Model,
    Kind,
    Width,
    Height,
}

/// The two sides of its way, then the side it opens on; or a click on a fence.
struct GateAddM {
    last: DesignLastUsed,
    ends: Vec<Vec2>,
    ask: Ask,
}

impl GateAddM {
    /// The gate between the two ends that opens toward `side`.
    fn placed(&self, s: &Session, name: &str, side: Vec2) -> Option<(GateParams, Vec2, f64)> {
        let [a, b] = self.ends[..] else { return None };
        let units = HvacUnits::of(s.doc().ok()?);
        let spec = GateSpec { width_mm: a.dist(b) * units.mm_per_unit, flip: (b - a).cross(side - a) < 0.0, ..self.last.gate.clone() };
        Some((GateParams::new(name, spec, units), a, (b - a).angle()))
    }

    /// The gate a fence takes, before it has a place in it.
    fn for_fence(&self) -> FenceGate {
        FenceGate { at_mm: 0.0, spec: self.last.gate.clone(), own_look: self.last.gate_own_look, solid: false }
    }

    /// The gate a click at `p` puts in a fence, when it fits there.
    fn in_fence(&self, s: &Session, p: Vec2) -> Option<(GateParams, Vec2, f64)> {
        let (_, along, h) = fence_near(s, p, None).ok()?.filter(|n| n.0 <= NEAR_FENCE_MM)?;
        s.doc().ok()?.gate_in_fence(h, along, &self.for_fence())
    }

    /// `false` when the answer is refused: it is asked again.
    fn answer(&mut self, s: &mut Session, text: &str) -> bool {
        let g = &mut self.last.gate;
        let named = |t: &str| t.eq_ignore_ascii_case(text);
        match self.ask {
            Ask::Model => {
                if let Some((_, m)) = MODELS.iter().find(|m| named(m.0)) {
                    g.set_model(m);
                    self.last.gate_own_look = true;
                }
            }
            Ask::Kind => {
                if let Some((_, k)) = KINDS.iter().find(|k| named(k.0)) {
                    (g.kind, g.width_mm) = (*k, GateSpec::usual_width(*k));
                    g.settle();
                }
            }
            Ask::Width => match parse_number(text).filter(|v| (500.0..=15_000.0).contains(v)) {
                Some(v) => g.width_mm = v,
                None => {
                    s.echo("Requires a width of 500 to 15000 mm.");
                    return false;
                }
            },
            Ask::Height => match parse_number(text).filter(|v| (300.0..=6000.0).contains(v)) {
                Some(v) => g.height_mm = v,
                None => {
                    s.echo("Requires a height of 300 to 6000 mm.");
                    return false;
                }
            },
            Ask::Point => {}
        }
        true
    }

    fn click(&mut self, s: &mut Session, p: Vec2) -> Result<Step> {
        match self.ends[..] {
            [] => {
                if let Some((_, along, h)) = fence_near(s, p, None)?.filter(|n| n.0 <= NEAR_FENCE_MM) {
                    return Ok(match put_in(s, h, along, self.for_fence()) {
                        Ok(f) => {
                            s.last_used.design = self.last.clone();
                            for w in f.warnings() {
                                s.echo(w);
                            }
                            Step::Done
                        }
                        Err(e) => {
                            s.echo(e.to_string());
                            Step::Continue
                        }
                    });
                }
                self.ends.push(p);
            }
            [a] => {
                let width = a.dist(p) * HvacUnits::of(s.doc()?).mm_per_unit;
                if (500.0..=15_000.0).contains(&width) {
                    self.ends.push(p);
                } else {
                    s.echo("Requires a width of 500 to 15000 mm.");
                }
            }
            _ => {
                let name = next_name(s, "P", |e| gate_of(e).map(|p| p.name))?;
                let Some((g, at, rotation)) = self.placed(s, &name, p) else { return Ok(Step::Continue) };
                match add_alone(s, &g, at, rotation) {
                    Ok(_) => {
                        self.last.gate = GateSpec { flip: self.last.gate.flip, ..g.spec.clone() };
                        s.last_used.design = self.last.clone();
                        s.echo(format!("Gate {}", g.label_text()));
                        return Ok(Step::Done);
                    }
                    Err(e) => s.echo(e.to_string()),
                }
            }
        }
        Ok(Step::Continue)
    }
}

impl Interactive for GateAddM {
    fn name(&self) -> &'static str {
        "GATEADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        let g = &self.last.gate;
        match self.ask {
            Ask::Model => Prompt::new("Choose the gate", Accept::TEXT).kw(&MODELS.map(|m| m.0)),
            Ask::Kind => Prompt::new("Choose how the gate opens", Accept::TEXT).kw(&KINDS.map(|k| k.0)),
            Ask::Width => Prompt::new("Enter the width of the gate (mm)", Accept::NUMBER).default(format!("{:.0}", g.width_mm)),
            Ask::Height => Prompt::new("Enter the height of the gate (mm)", Accept::NUMBER).default(format!("{:.0}", g.height_mm)),
            Ask::Point => match self.ends.len() {
                0 => Prompt::new("Specify one side of the way through, or click on a fence", Accept::POINT)
                    .kw(&["Preset", "Kind", "Width", "Height", "Look"]),
                1 => Prompt::new("Specify the other side of the way through", Accept::POINT).kw(&["Undo"]).base_opt(self.ends.last().copied()),
                _ => Prompt::new("Click on the side the gate opens to", Accept::POINT).kw(&["Undo"]),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != Ask::Point {
            if let Input::Text(t) | Input::Keyword(t) = &i
                && !self.answer(s, t.trim())
            {
                return Ok(Step::Continue);
            }
            self.ask = Ask::Point;
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) => match k.as_str() {
                "Preset" => self.ask = Ask::Model,
                "Kind" => self.ask = Ask::Kind,
                "Width" => self.ask = Ask::Width,
                "Height" => self.ask = Ask::Height,
                "Look" => {
                    self.last.gate_own_look = !self.last.gate_own_look;
                    s.echo(if self.last.gate_own_look {
                        "In a fence, the gate keeps its own look."
                    } else {
                        "In a fence, the gate takes the look of the fence."
                    });
                }
                "Undo" => {
                    self.ends.pop();
                }
                _ => {}
            },
            Input::Point(p) => return self.click(s, p),
            Input::Enter | Input::Cancel => return Ok(Step::Cancel),
            _ => {}
        }
        Ok(Step::Continue)
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        if self.ask != Ask::Point {
            return Vec::new();
        }
        let placed = if self.ends.is_empty() { self.in_fence(s, c) } else { self.placed(s, "P", c) };
        let Some((mut g, at, rotation)) = placed else { return Vec::new() };
        g.show_label = false;
        g.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, rotation)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        let Some(a) = self.ends.first() else { return Vec::new() };
        let b = self.ends.get(1).copied().unwrap_or(c);
        vec![cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: a.to3(0.0), b: b.to3(0.0) })]
    }
}
