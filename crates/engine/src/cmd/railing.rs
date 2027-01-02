//! Railings: RAILADD draws one along points or around a slab, RAILOPENING puts a gate or an opening in one. What a railing is made of is read here for
//! every command that takes it.

use cadcraft_doc::{
    GateKind, Handle, HvacUnits, RailEnds, RailFill, RailFixing, RailMount, RailOpening, RailParams, RailProfile, RailStyle, WorkFinish, rail_of,
};
use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use serde_json::{Value, json};

use super::design::{DesignLastUsed, Growing, doc_err, flag, next_name, number, other, parse_number};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_POINTS: usize = cadcraft_doc::MAX_DESIGN_VERTICES;
/// How far inside the edge of a slab its railing stands, mm.
const INSET_MM: f64 = 60.0;

/// What a railing is made of, as the commands take it.
macro_rules! make_doc {
    () => {
        "fill? (rails|bars|mesh|cables|perforated|sheet|glass|open), midRails? (rails under the handrail), gap? (mm between bars or cables, or the side of a mesh), \
     profile? (square|round|flat), post? (mm), rail? (mm: the handrail), toe? (mm: the toe board, 0 for none), mount? (embedded|plates|side|ballast), fixing? (fixed|removable|folding), \
     ends? (straight|returned), lean? (degrees inwards), lowRail? (mm: a second handrail, 0 for none), cornerPosts?, flip? (the outer side is on the left of its line), \
     finish? (galvanised|steel|grey|yellow|white|stainless|aluminium|wood|composite)"
    };
}
const MAKE_KEYS: [&str; 16] = [
    "fill",
    "midRails",
    "gap",
    "profile",
    "post",
    "rail",
    "toe",
    "mount",
    "fixing",
    "ends",
    "lean",
    "lowRail",
    "cornerPosts",
    "flip",
    "finish",
    "openings",
];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("railadd", "Railing", run_railadd)
            .menu(&["Draw", "Architecture", "Railing"])
            .params(concat!(
                "{points (2 or more) | slab (a slab's handle: around its edge, on it), inset? (mm inside that edge), height? (mm, default 1000), postSpacing? (mm, default 1200), elevation? (m), \
                 rise? (mm: how much higher the last point is than the first, for a stair; negative: down), ",
                make_doc!(),
                ", openings? ([{at (mm along it), width (mm), kind? (gate|sliding|chain|open), flip?}]), name?, labelHeight? (mm)} → {handle, posts, length (m, of the handrail)}",
            ))
            .interactive(|s| Ok(Box::new(RailAddM::new(s)))),
        CommandSpec::new("railopening", "Railing Opening", run_railopening)
            .menu(&["Draw", "Architecture", "Railing Opening"])
            .params(
                "{at ([x, y]: the middle of the opening, on the railing or near it), handle? (the railing; else the nearest), width? (mm, default 900), kind? (gate|sliding|chain|open), flip? (opens to the other side)} \
                 → {handle, openings}",
            )
            .interactive(|_| Ok(Box::new(OpeningM { width_mm: 900.0, kind: GateKind::Gate, ask: OpeningAsk::Point }))),
        CommandSpec::new("railsetup", "Railing Settings", run_railsetup).params(concat!(
            "{height? (mm), postSpacing? (mm), elevation? (m), rise? (mm), ",
            make_doc!(),
            "}: what the next railing drawn by hand is → {}"
        )),
    ]
}

/// The word given for `key`, when it is one of `all`.
pub(super) fn word<T>(cmd: &str, p: &Value, key: &str, all: &[(&str, &str)], parse: impl Fn(&str) -> Option<T>) -> Result<Option<T>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().and_then(parse).map(Some).ok_or_else(|| {
            let words: Vec<&str> = all.iter().map(|a| a.0).collect();
            bad(cmd, format!("`{key}` is one of {}", words.join(", ")))
        }),
    }
}

/// Whether `p` says what a railing is made of.
pub(super) fn names_make(p: &Value) -> bool {
    names_any(p, &MAKE_KEYS)
}

/// Whether `p` gives one of `keys`.
pub(super) fn names_any(p: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|k| p.get(k).is_some_and(|v| !v.is_null()))
}

/// What `p` says of the make of a railing, the rest as it is.
pub(super) fn change_style(cmd: &str, p: &Value, st: &mut RailStyle) -> Result<()> {
    if let Some(f) = word(cmd, p, "fill", RailFill::ALL, RailFill::parse)? {
        if f != st.fill {
            st.gap_mm = f.usual_gap_mm();
        }
        st.fill = f;
    }
    if let Some(n) = number(cmd, p, "midRails")? {
        st.mid_rails = if (0.0..=100.0).contains(&n) { n.round() as u32 } else { u32::MAX };
    }
    for (key, v) in [("gap", &mut st.gap_mm), ("toe", &mut st.toe_mm), ("lean", &mut st.lean_deg), ("lowRail", &mut st.low_rail_mm)] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    st.profile = word(cmd, p, "profile", RailProfile::ALL, RailProfile::parse)?.unwrap_or(st.profile);
    st.mount = word(cmd, p, "mount", RailMount::ALL, RailMount::parse)?.unwrap_or(st.mount);
    st.fixing = word(cmd, p, "fixing", RailFixing::ALL, RailFixing::parse)?.unwrap_or(st.fixing);
    st.ends = word(cmd, p, "ends", RailEnds::ALL, RailEnds::parse)?.unwrap_or(st.ends);
    st.finish = word(cmd, p, "finish", WorkFinish::ALL, WorkFinish::parse)?.unwrap_or(st.finish);
    st.corner_posts = flag(cmd, p, "cornerPosts")?.unwrap_or(st.corner_posts);
    st.flip = flag(cmd, p, "flip")?.unwrap_or(st.flip);
    Ok(())
}

/// The openings `p` lists, when it does.
fn openings(cmd: &str, p: &Value) -> Result<Option<Vec<RailOpening>>> {
    let list = match p.get("openings") {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v.as_array().ok_or_else(|| bad(cmd, "`openings` must be a list"))?,
    };
    if list.len() > cadcraft_doc::MAX_RAIL_OPENINGS {
        return Err(bad(cmd, format!("a railing has at most {} openings", cadcraft_doc::MAX_RAIL_OPENINGS)));
    }
    list.iter()
        .map(|o| {
            let size = |key: &str| number(cmd, o, key)?.ok_or_else(|| bad(cmd, format!("each opening needs `{key}` (mm)")));
            let kind = word(cmd, o, "kind", GateKind::ALL, GateKind::parse)?.unwrap_or_default();
            Ok(RailOpening { at_mm: size("at")?, width_mm: size("width")?, kind, flip: flag(cmd, o, "flip")?.unwrap_or(false) })
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// What `p` says of the make of railing `r`.
pub(super) fn change_make(cmd: &str, p: &Value, r: &mut RailParams) -> Result<()> {
    change_style(cmd, p, &mut r.style)?;
    r.post_mm = number(cmd, p, "post")?.unwrap_or(r.post_mm);
    r.rail_mm = number(cmd, p, "rail")?.unwrap_or(r.rail_mm);
    if let Some(list) = openings(cmd, p)? {
        r.openings = list;
    }
    Ok(())
}

fn add_rail(s: &mut Session, p: RailParams) -> Result<(Handle, usize, f64)> {
    p.validate().map_err(doc_err)?;
    let (posts, length) = (p.posts().len(), p.handrail_mm() / 1000.0);
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_rail(&space, common, p).map_err(doc_err)?;
    Ok((h, posts, length))
}

/// The path around slab `h`, `inset` millimetres inside its edge, its outer side on the right, and the elevation of the slab, mm.
fn around_slab(s: &Session, h: Handle, inset: f64) -> Result<(Vec<Vec2>, f64)> {
    let d = s.doc()?;
    let (mut path, z) = d.slab_edge(h, inset).ok_or_else(|| other("Select a slab."))?;
    if shoelace(&path) < 0.0 {
        path.reverse();
    }
    path.extend(path.first().copied());
    Ok((path, z))
}

/// The slab under `at`: the smallest that holds it.
fn slab_at(s: &Session, at: Vec2) -> Option<Handle> {
    let d = s.doc().ok()?;
    d.space(&s.space())?
        .iter()
        .filter_map(|e| d.slab_edge(e.handle, 0.0).map(|(o, _)| (e.handle, o)))
        .filter(|(_, o)| point_in_polygon(o, at))
        .min_by(|a, b| shoelace(&a.1).abs().total_cmp(&shoelace(&b.1).abs()))
        .map(|(h, _)| h)
}

/// What `p` says of the sizes and the make of railing `r`.
fn change_sizes(cmd: &str, p: &Value, r: &mut RailParams) -> Result<()> {
    for (key, v) in [("height", &mut r.height_mm), ("postSpacing", &mut r.post_spacing_mm), ("rise", &mut r.rise_mm)] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    r.elevation_mm = number(cmd, p, "elevation")?.map_or(r.elevation_mm, |m| m * 1000.0);
    change_make(cmd, p, r)
}

fn run_railsetup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut r = s.last_used.design.rail.clone();
    change_sizes("railsetup", p, &mut r)?;
    r.openings.clear();
    r.validate().map_err(doc_err)?;
    s.last_used.design.rail = r;
    Ok(json!({}))
}

fn run_railadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "railadd";
    let (path, on) = match str_param(p, "slab") {
        Some(h) => {
            let h = Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`slab` is not a handle"))?;
            around_slab(s, h, number(CMD, p, "inset")?.unwrap_or(INSET_MM))?
        }
        None => {
            let raw = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(CMD, "`points` (2 or more) or `slab` is required"))?;
            if raw.len() > MAX_POINTS {
                return Err(bad(CMD, format!("a railing has at most {MAX_POINTS} points")));
            }
            let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            (super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?), 0.0)
        }
    };
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "G", |e| rail_of(e).map(|p| p.name))?,
    };
    let mut r = RailParams::new(&name, path, HvacUnits::of(s.doc()?));
    r.elevation_mm = on;
    change_sizes(CMD, p, &mut r)?;
    r.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(r.label_height_mm);
    let (h, posts, length) = add_rail(s, r)?;
    Ok(json!({ "handle": h.hex(), "posts": posts, "length": length }))
}

/// Puts an opening in the railing nearest `at`, or in `only`.
fn open_at(s: &mut Session, at: Vec2, only: Option<Handle>, o: RailOpening) -> Result<(Handle, usize)> {
    let d = s.doc()?;
    let store = d.space(&s.space()).ok_or_else(|| other("Cannot find that object."))?;
    let mut best: Option<(f64, Handle, f64)> = None;
    for e in store.iter().filter(|e| only.is_none_or(|h| e.handle == h)) {
        if let Some((dist, along)) = d.rail_place(e.handle, at)
            && best.is_none_or(|b| dist < b.0)
        {
            best = Some((dist, e.handle, along));
        }
    }
    let (_, h, along) = best.ok_or_else(|| other("Select a railing."))?;
    let mut r = d.entity(h).and_then(|e| rail_of(e)).ok_or_else(|| other("Select a railing."))?;
    let at_mm = (along - o.width_mm / 2.0).clamp(0.0, (r.length_mm() - o.width_mm).max(0.0));
    r.openings.push(RailOpening { at_mm, ..o });
    r.openings.sort_by(|a, b| a.at_mm.total_cmp(&b.at_mm));
    if r.openings.windows(2).any(|w| w[0].at_mm + w[0].width_mm > w[1].at_mm + 1.0) {
        return Err(other("There is already an opening there."));
    }
    s.doc_mut()?.regenerate_rail(h, &r).map_err(doc_err)?;
    Ok((h, r.openings.len()))
}

fn run_railopening(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "railopening";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let only = match str_param(p, "handle") {
        Some(h) => Some(Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`handle` is not a handle"))?),
        None => None,
    };
    let width_mm = number(CMD, p, "width")?.unwrap_or(900.0);
    let kind = word(CMD, p, "kind", GateKind::ALL, GateKind::parse)?.unwrap_or_default();
    let (h, n) = open_at(s, at, only, RailOpening { at_mm: 0.0, width_mm, kind, flip: flag(CMD, p, "flip")?.unwrap_or(false) })?;
    Ok(json!({ "handle": h.hex(), "openings": n }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive forms
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum RailAsk {
    Point,
    Height,
    Fill,
    Slab,
}

struct RailAddM {
    last: DesignLastUsed,
    pts: Vec<Vec2>,
    made: Growing,
    ask: RailAsk,
}

/// The options of the fill, as they are typed, and the fill each is.
const FILLS: [(&str, RailFill); 6] = [
    ("Tubes", RailFill::Rails),
    ("Bars", RailFill::Bars),
    ("Mesh", RailFill::Mesh),
    ("Cables", RailFill::Cables),
    ("Perforated", RailFill::Perforated),
    ("Glass", RailFill::Glass),
];

impl RailAddM {
    fn new(s: &Session) -> Self {
        RailAddM { last: s.last_used.design.clone(), pts: Vec::new(), made: Growing::default(), ask: RailAsk::Point }
    }
    fn params(&self, s: &Session, name: &str, path: Vec<Vec2>) -> Result<RailParams> {
        Ok(RailParams { name: name.into(), path, units: HvacUnits::of(s.doc()?), ..self.last.rail.clone() })
    }
    /// Makes the railing follow `path`, `on` the elevation of the slab it goes around, mm.
    fn follow(&mut self, s: &mut Session, path: Vec<Vec2>, on: f64) -> Result<()> {
        let mut made = std::mem::take(&mut self.made);
        let add = |s: &mut Session, path| {
            let mut r = self.params(s, &next_name(s, "G", |e| rail_of(e).map(|p| p.name))?, path)?;
            r.elevation_mm += on;
            let (h, ..) = add_rail(s, r)?;
            s.last_used.design = self.last.clone();
            Ok(h)
        };
        let redo = |s: &mut Session, h, path| {
            let name = s.doc()?.entity(h).and_then(|e| rail_of(e)).map_or_else(String::new, |r| r.name);
            let r = self.params(s, &name, path)?;
            s.doc_mut()?.regenerate_rail(h, &r).map_err(doc_err)
        };
        let done = made.follow(s, path, add, redo);
        self.made = made;
        done
    }
    fn finish(&self, s: &mut Session) -> Step {
        if let Some(r) = self.made.current(s).and_then(|h| rail_of(s.doc().ok()?.entity(h)?)) {
            s.echo(format!("Railing {}: {:.2} m, {} posts", r.name, r.handrail_mm() / 1000.0, r.posts().len()));
        }
        Step::Done
    }
}

impl Interactive for RailAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "RAILADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            RailAsk::Height => {
                Prompt::new("Enter the height of the railing (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.rail.height_mm))
            }
            RailAsk::Fill => Prompt::new("Choose what fills the railing", Accept::TEXT).kw(&FILLS.map(|f| f.0)),
            RailAsk::Slab => Prompt::new("Click in the slab to put the railing around", Accept::POINT),
            RailAsk::Point if self.pts.is_empty() => Prompt::new("Specify start point of the railing", Accept::POINT).kw(&["Height", "Fill", "Slab"]),
            RailAsk::Point => {
                let words: &[&str] = if self.pts.len() > 2 { &["Close", "Undo"] } else { &["Undo"] };
                Prompt::new("Specify next point", Accept::POINT).kw(words).base_opt(self.pts.last().copied())
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.ask, &i) {
            (RailAsk::Height, _) => {
                if let Input::Text(t) | Input::Keyword(t) = &i {
                    match parse_number(t).filter(|v| (300.0..=3000.0).contains(v)) {
                        Some(v) => self.last.rail.height_mm = v,
                        None => {
                            s.echo("Requires a height of 300 to 3000 mm.");
                            return Ok(Step::Continue);
                        }
                    }
                }
                self.ask = RailAsk::Point;
                return Ok(Step::Continue);
            }
            (RailAsk::Fill, _) => {
                if let Input::Text(t) | Input::Keyword(t) = &i
                    && let Some((_, f)) = FILLS.iter().find(|f| f.0.eq_ignore_ascii_case(t.trim()))
                {
                    self.last.rail.style.fill = *f;
                    self.last.rail.style.gap_mm = f.usual_gap_mm();
                }
                self.ask = RailAsk::Point;
                return Ok(Step::Continue);
            }
            (RailAsk::Slab, Input::Point(p)) => {
                let Some(h) = slab_at(s, *p) else {
                    s.echo("There is no slab there.");
                    return Ok(Step::Continue);
                };
                let inset = if self.last.rail.style.mount == RailMount::Side { 0.0 } else { INSET_MM };
                let (path, z) = around_slab(s, h, inset)?;
                self.follow(s, path, z)?;
                return Ok(self.finish(s));
            }
            _ => {}
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Height" => self.ask = RailAsk::Height,
                    "Fill" => self.ask = RailAsk::Fill,
                    "Slab" => self.ask = RailAsk::Slab,
                    "Close" if self.pts.len() > 2 => {
                        self.follow(s, self.pts.iter().chain(self.pts.first()).copied().collect(), 0.0)?;
                        return Ok(self.finish(s));
                    }
                    "Undo" => {
                        self.pts.pop();
                        self.follow(s, self.pts.clone(), 0.0)?;
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                if self.pts.len() < MAX_POINTS && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    // A side that cannot be is refused, and the point with it.
                    self.follow(s, self.pts.iter().copied().chain([p]).collect(), 0.0)?;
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
        let Some(at) = self.pts.last().copied().filter(|l| self.ask == RailAsk::Point && !l.near(c, 1e-9)) else { return Vec::new() };
        let Ok(mut r) = self.params(s, "G", vec![Vec2::ZERO, c - at]) else { return Vec::new() };
        r.show_label = false;
        r.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, 0.0)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        self.pts.last().map(|l| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: l.to3(0.0), b: c.to3(0.0) })).into_iter().collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpeningAsk {
    Point,
    Width,
    Kind,
}

struct OpeningM {
    width_mm: f64,
    kind: GateKind,
    ask: OpeningAsk,
}

impl Interactive for OpeningM {
    fn name(&self) -> &'static str {
        "RAILOPENING"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            OpeningAsk::Point => Prompt::new("Click on the railing where the opening goes", Accept::POINT).kw(&["Width", "Kind"]),
            OpeningAsk::Width => Prompt::new("Enter the width of the opening (mm)", Accept::NUMBER).default(format!("{:.0}", self.width_mm)),
            OpeningAsk::Kind => Prompt::new("Choose what closes the opening", Accept::TEXT).kw(&["Gate", "Sliding", "Chain", "Open"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, i) {
            (OpeningAsk::Width, _) => {
                match text.as_deref().and_then(parse_number).filter(|v| (100.0..=20_000.0).contains(v)) {
                    Some(v) => self.width_mm = v,
                    None if text.is_some() => {
                        s.echo("Requires a number of millimetres.");
                        return Ok(Step::Continue);
                    }
                    None => {}
                }
                self.ask = OpeningAsk::Point;
            }
            (OpeningAsk::Kind, _) => {
                self.kind = text.as_deref().and_then(GateKind::parse).unwrap_or(self.kind);
                self.ask = OpeningAsk::Point;
            }
            (_, Input::Keyword(k)) if k == "Width" => self.ask = OpeningAsk::Width,
            (_, Input::Keyword(k)) if k == "Kind" => self.ask = OpeningAsk::Kind,
            (_, Input::Point(p)) => match open_at(s, p, None, RailOpening { at_mm: 0.0, width_mm: self.width_mm, kind: self.kind, flip: false }) {
                Ok(_) => return Ok(Step::Done),
                Err(e) => s.echo(e.to_string()),
            },
            (_, Input::Enter | Input::Cancel) => return Ok(Step::Cancel),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
