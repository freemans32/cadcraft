//! Pergolas in plan: PERGOLAADD draws one along a façade, PERGOLAEDIT changes the ones already drawn.

use cadcraft_doc::{Handle, HvacUnits, PergolaParams, pergola_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number, other, parse_number};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("pergolaadd", "Pergola", run_pergolaadd)
            .menu(&["Draw", "Architecture", "Pergola"])
            .params(
                "{at ([x, y]: the corner on the building's side), width (mm, along the building), depth (mm, to the left of the width as it runs), angle? (degrees: the way the width runs), \
                 height? (mm: the top of the frame, default 2500), beam? (mm: the height of the frame), post? (mm: the side of the posts), blade? (mm: the width of a blade), \
                 open? (degrees the blades are turned: 0 closed, 90 upright), attached? (true: fixed to the building, no posts on its side), elevation? (m), name?, labelHeight? (mm)} \
                 → {handle, area (m²), posts, blades}",
            )
            .interactive(|s| Ok(Box::new(PergolaAddM { last: s.last_used.design.pergola.clone(), ends: Vec::new(), asking_height: false }))),
        CommandSpec::new("pergolaedit", "Edit Pergola", run_pergolaedit).params(
            "{handle | handles: pergolas, name?, width?, depth?, height?, beam?, post?, blade? (mm), open? (degrees), attached?, elevation? (m), showLabel?} → {changed}",
        ),
        CommandSpec::new("pergolasetup", "Pergola Settings", |s, p| {
            let mut g = s.last_used.design.pergola.clone();
            change("pergolasetup", p, &mut g)?;
            s.last_used.design.pergola = g;
            Ok(json!({}))
        })
        .params(
            "{width?, depth? (mm: for its picture; two clicks and a third give them), height?, beam?, post?, blade? (mm), open? (degrees), attached?, elevation? (m)}: \
             what the next pergola drawn by hand is → {}",
        ),
    ]
}

/// What the parameters say of a pergola, the rest as it is.
fn change(cmd: &str, p: &Value, g: &mut PergolaParams) -> Result<()> {
    for (key, value) in [
        ("width", &mut g.width_mm),
        ("depth", &mut g.depth_mm),
        ("height", &mut g.height_mm),
        ("beam", &mut g.beam_mm),
        ("post", &mut g.post_mm),
        ("blade", &mut g.blade_mm),
        ("open", &mut g.blade_deg),
        ("labelHeight", &mut g.label_height_mm),
    ] {
        *value = number(cmd, p, key)?.unwrap_or(*value);
    }
    g.elevation_mm = number(cmd, p, "elevation")?.map_or(g.elevation_mm, |m| m * 1000.0);
    g.attached = flag(cmd, p, "attached")?.unwrap_or(g.attached);
    g.show_label = flag(cmd, p, "showLabel")?.unwrap_or(g.show_label);
    if let Some(n) = str_param(p, "name") {
        g.name = n.trim().to_string();
    }
    g.validate().map_err(doc_err)
}

fn add(s: &mut Session, g: &PergolaParams, at: Vec2, rotation: f64) -> Result<Handle> {
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_pergola(&space, common, g, at, rotation).map_err(doc_err)
}

fn run_pergolaadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pergolaadd";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let size = |key: &str| number(CMD, p, key)?.ok_or_else(|| bad(CMD, format!("`{key}` (mm) is required")));
    let mut g = PergolaParams::new(&next_name(s, "PG", |e| pergola_of(e).map(|p| p.name))?, size("width")?, size("depth")?, HvacUnits::of(s.doc()?));
    change(CMD, p, &mut g)?;
    let angle = number(CMD, p, "angle")?.unwrap_or(0.0).to_radians();
    let (n, h) = (g.count(), add(s, &g, at, angle)?);
    Ok(json!({ "handle": h.hex(), "area": n.area_m2, "posts": n.posts, "blades": n.blades }))
}

fn run_pergolaedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pergolaedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} pergolas")));
    }
    let mut next: Vec<(Handle, PergolaParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let mut g = pergola_of(e).ok_or_else(|| other("Select pergolas only."))?;
        change(CMD, p, &mut g)?;
        next.push((*h, g));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, g) in &next {
        d.regenerate_pergola(*h, g).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive form
// ---------------------------------------------------------------------------------------------------------------

/// The two ends of its side along the building, then a point on its far side.
struct PergolaAddM {
    last: PergolaParams,
    ends: Vec<Vec2>,
    asking_height: bool,
}

impl PergolaAddM {
    /// The pergola whose far side goes by `far`, with its corner and its rotation; the width runs so that its depth is on that side.
    fn placed(&self, s: &Session, name: &str, far: Vec2) -> Option<(PergolaParams, Vec2, f64)> {
        let [a, b] = self.ends[..] else { return None };
        let units = HvacUnits::of(s.doc().ok()?);
        let (from, to) = if (b - a).cross(far - a) >= 0.0 { (a, b) } else { (b, a) };
        let along = (to - from).normalized();
        let depth = along.cross(far - from);
        let (width_mm, depth_mm) = (from.dist(to) * units.mm_per_unit, depth * units.mm_per_unit);
        let g = PergolaParams { name: name.into(), width_mm, depth_mm, units, ..self.last.clone() };
        Some((g, from, along.angle()))
    }

    fn finish(&self, s: &mut Session, far: Vec2) -> Result<Step> {
        let name = next_name(s, "PG", |e| pergola_of(e).map(|p| p.name))?;
        let Some((g, at, rotation)) = self.placed(s, &name, far) else { return Ok(Step::Continue) };
        match add(s, &g, at, rotation) {
            Ok(_) => {
                let n = g.count();
                s.last_used.design.pergola = self.last.clone();
                s.echo(format!("Pergola {name}: {:.1} m², {} posts, {} blades", n.area_m2, n.posts, n.blades));
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for PergolaAddM {
    fn name(&self) -> &'static str {
        "PERGOLAADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.asking_height {
            return Prompt::new("Enter the height of the pergola (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.height_mm));
        }
        match self.ends.len() {
            0 => Prompt::new("Specify first corner of the pergola, along the building", Accept::POINT).kw(&["Height", "Attached"]),
            1 => Prompt::new("Specify second corner, along the building", Accept::POINT).kw(&["Undo"]).base_opt(self.ends.last().copied()),
            _ => Prompt::new("Specify the far side of the pergola", Accept::POINT).kw(&["Undo"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.asking_height {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                match parse_number(t).filter(|v| (1800.0..=6000.0).contains(v)) {
                    Some(v) => self.last.height_mm = v,
                    None => {
                        s.echo("Requires a height of 1800 to 6000 mm.");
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
                    "Attached" => {
                        self.last.attached = !self.last.attached;
                        s.echo(if self.last.attached { "The pergola is fixed to the building." } else { "The pergola stands free." });
                    }
                    "Undo" => {
                        self.ends.pop();
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) if self.ends.len() == 2 => self.finish(s, p),
            Input::Point(p) => {
                if !self.ends.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.ends.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        if self.asking_height {
            return Vec::new();
        }
        let Some((mut g, at, rotation)) = self.placed(s, "PG", c) else { return Vec::new() };
        g.show_label = false;
        g.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, rotation)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        let Some(a) = self.ends.first() else { return Vec::new() };
        let b = self.ends.get(1).copied().unwrap_or(c);
        vec![cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: a.to3(0.0), b: b.to3(0.0) })]
    }
}
