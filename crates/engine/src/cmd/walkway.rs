//! Crossovers, walkways and platforms: CROSSOVERADD, WALKWAYADD and PLATFORMADD draw one, WALKWAYEDIT changes them, WALKWAYACCESS puts a stair, a ladder, a
//! ramp or a gate where it is clicked, WALKWAYMODEL gives the settings of one to keep and use again.

use cadcraft_doc::{
    AccessKind, Handle, HvacUnits, RailFill, StairBuild, StairShape, StairStyle, TreadKind, WalkAccess, WalkFloorKind, WalkKind, WalkParams,
    WalkSide, WalkSupport, WorkFinish, walk_of,
};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number, other, parse_number};
use super::railing::{change_style, word};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 10_000;
const MAX_MODELS: usize = 100;
/// The room left over what a crossover goes over, and on each side of it, mm.
const CLEAR_OVER_MM: f64 = 50.0;
const CLEAR_SIDE_MM: f64 = 150.0;
/// A platform in front of a unit: its depth, the gap between the two, and its least height, mm.
const UNIT_DEPTH_MM: f64 = 1000.0;
const UNIT_GAP_MM: f64 = 20.0;
const UNIT_LEAST_MM: f64 = 300.0;
/// How near a run or a unit is clicked, mm.
const NEAR_MM: f64 = 1000.0;

macro_rules! settings_doc {
    () => {
        "kind? (walkway|crossover|platform), height? (mm: the top of the floor above its foot), elevation? (m), width? (mm), widths? ([mm] one for each length), rises? ([mm] how much higher each point is), \
         floor? (pressed|welded|composite|chequer|wood), mesh? ([bearing, cross] mm), floorThickness? (mm), panel? (mm), turned? (bearing bars along it), serrated?, edgePlate? (a plate around the floor), \
         beam?, leg? (a section, \"UPN 100\", or a tube \"60x60x4\"), joist? (mm between cross beams), support? (legs|adjustable|pads|ballast|brackets|hangers|ends), supportSpacing? (mm), \
         supportsAt? ([mm] along it; [] for even), brace?, hang? (mm of rod over the floor), finish?, over? (mm: the top of what it goes over, null for nothing), \
         railHeight?, postSpacing?, post?, rail? (mm), railing? ({what RAILADD takes for its make}), sides? ([{edge, on?, fill?, height?}]), side? (one of them, the others as they are), \
         accesses? ([{kind (stair|ladder|cagedLadder|ramp|gate|sliding|chain|open), edge (start|end|left1|right1|side1…), at? (0 to 1), width?, slope? (degrees), riserMax?, foot? (mm), flip?, stair? ({what STAIRADD takes for its make})}]), \
         access? (one more, or {index, remove?, and what changes of it}), holes? ([[[x, y]…]] in the drawing), name?, showLabel?, labelHeight? (mm)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("crossoveradd", "Crossover", |s, p| run_add(s, p, "crossoveradd", WalkKind::Crossover))
            .menu(&["Draw", "Architecture", "Crossover"])
            .params(concat!(
                "{over (the handle of a duct, a pipe or a cable tray) and at? ([x, y] on it): square over it, high enough | points (2 or more), ",
                settings_doc!(),
                "} → {handle, height (mm), areaM2, warnings}",
            ))
            .interactive(|s| Ok(Box::new(WalkAddM::new(s, WalkKind::Crossover)))),
        CommandSpec::new("walkwayadd", "Walkway", |s, p| run_add(s, p, "walkwayadd", WalkKind::Walkway))
            .menu(&["Draw", "Architecture", "Walkway"])
            .params(concat!("{points (2 or more: the middle line; with outline: true, 3 or more: the outline of its floor), ", settings_doc!(), "} → {handle, height (mm), areaM2, warnings}"))
            .interactive(|s| Ok(Box::new(WalkAddM { middle: s.last_used.walk_middle, ..WalkAddM::new(s, WalkKind::Walkway) }))),
        CommandSpec::new("platformadd", "Platform", |s, p| run_add(s, p, "platformadd", WalkKind::Platform))
            .menu(&["Draw", "Architecture", "Platform"])
            .params(concat!("{points (3 or more: its outline) | unit (the handle of an equipment: in front of it, on the side of at? ([x, y])), ", settings_doc!(), "} → {handle, height (mm), areaM2, warnings}"))
            .interactive(|s| Ok(Box::new(WalkAddM::new(s, WalkKind::Platform)))),
        CommandSpec::new("walkwayedit", "Edit Walkway", run_edit)
            .params(concat!("{handle | handles, model? (the name of one kept, or what WALKWAYMODEL gave: everything but its place, its size and its ways up), ", settings_doc!(), "} → {changed}")),
        CommandSpec::new("walkwayaccess", "Walkway Access", run_access)
            .menu(&["Draw", "Architecture", "Walkway Access"])
            .params("{at ([x, y]: near the edge), kind? (stair by default), handle? (the walkway; else the nearest), width? (mm), slope? (degrees)} → {handle, edge, accesses}")
            .interactive(|s| Ok(Box::new(AccessM { last: s.last_used.design.access.clone(), asking: false }))),
        CommandSpec::new("walkwaysetup", "Walkway Settings", |s, p| run_setup(s, p, "walkwaysetup", WalkKind::Walkway))
            .params(concat!("{model? (the name of one kept), ", settings_doc!(), "}: what the next walkway drawn by hand is → {warnings}")),
        CommandSpec::new("crossoversetup", "Crossover Settings", |s, p| run_setup(s, p, "crossoversetup", WalkKind::Crossover))
            .params(concat!("{model? (the name of one kept), ", settings_doc!(), "}: what the next crossover drawn by hand is; over a run, its height comes from it → {warnings}")),
        CommandSpec::new("platformsetup", "Platform Settings", |s, p| run_setup(s, p, "platformsetup", WalkKind::Platform))
            .params(concat!("{model? (the name of one kept), ", settings_doc!(), "}: what the next platform drawn by hand is → {warnings}")),
        CommandSpec::new("walkwayaccesssetup", "Walkway Access Settings", run_access_setup).params(
            "{kind? (stair|ladder|cagedLadder|ramp|gate|sliding|chain|open), width? (mm), slope? (degrees), riserMax?, foot? (mm), flip?, stair? ({what STAIRADD takes for its make})}: what the next \
             way up put by hand is → {}",
        ),
        CommandSpec::new("walkwaymodel", "Walkway Model", run_model).params(
            "{handle, name? (keeps them under this name for every drawing)} → {model}: its settings, to give to WALKWAYEDIT | {name, forget: true} | {list: true} → {models}",
        ),
    ]
}

fn list<'a>(cmd: &str, p: &'a Value, key: &str) -> Result<Option<&'a Vec<Value>>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_array().filter(|a| a.len() <= 1000).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a list"))),
    }
}

pub(super) fn numbers(cmd: &str, p: &Value, key: &str) -> Result<Option<Vec<f64>>> {
    let Some(v) = list(cmd, p, key)? else { return Ok(None) };
    let all: Option<Vec<f64>> = v.iter().map(Value::as_f64).collect();
    all.map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a list of numbers")))
}

/// What only a stair takes.
pub(super) const STAIR_KEYS: &[&str] = &[
    "shape",
    "right",
    "flights",
    "landing",
    "winders",
    "well",
    "spiral",
    "build",
    "tread",
    "treadThickness",
    "nosing",
    "openRisers",
    "railLeft",
    "railRight",
    "railHeight",
    "railSpacing",
    "railing",
];

/// What `p` says of the make of a stair, the rest as it is.
pub(super) fn change_stair(cmd: &str, p: &Value, st: &mut StairStyle) -> Result<()> {
    st.shape = word(cmd, p, "shape", StairShape::ALL, StairShape::parse)?.unwrap_or(st.shape);
    if let Some(b) = word(cmd, p, "build", StairBuild::ALL, StairBuild::parse)? {
        // A stair that is no longer cast is no longer of concrete, and the other way round.
        if b == StairBuild::Slab {
            st.finish = WorkFinish::Concrete;
        } else if st.finish == WorkFinish::Concrete {
            st.finish = WorkFinish::Steel;
        }
        st.build = b;
    }
    st.tread = word(cmd, p, "tread", TreadKind::ALL, TreadKind::parse)?.unwrap_or(st.tread);
    st.finish = word(cmd, p, "finish", WorkFinish::ALL, WorkFinish::parse)?.unwrap_or(st.finish);
    for (key, v) in [
        ("landing", &mut st.landing_mm),
        ("well", &mut st.well_mm),
        ("spiral", &mut st.spiral_deg),
        ("treadThickness", &mut st.tread_mm),
        ("nosing", &mut st.nosing_mm),
        ("railHeight", &mut st.rail_height_mm),
        ("railSpacing", &mut st.rail_spacing_mm),
    ] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    if let Some(n) = number(cmd, p, "winders")? {
        st.winders = if (0.0..=100.0).contains(&n) { n.round() as u32 } else { u32::MAX };
    }
    if let Some(f) = numbers(cmd, p, "flights")? {
        st.flights = f.iter().map(|n| n.clamp(1.0, 1000.0).round() as u32).collect();
    }
    for (key, v) in
        [("right", &mut st.right), ("openRisers", &mut st.open_risers), ("railLeft", &mut st.rail_left), ("railRight", &mut st.rail_right)]
    {
        *v = flag(cmd, p, key)?.unwrap_or(*v);
    }
    match p.get("railing") {
        Some(r) if !r.is_null() => change_style(cmd, r, &mut st.rail),
        _ => Ok(()),
    }
}

fn access(cmd: &str, a: &Value) -> Result<WalkAccess> {
    let kind = word(cmd, a, "kind", AccessKind::ALL, AccessKind::parse)?.unwrap_or_default();
    let edge = str_param(a, "edge").ok_or_else(|| bad(cmd, "each way up needs its `edge`"))?;
    change_access(cmd, a, WalkAccess::new(kind, edge))
}

/// `w` with what `a` says of it. Another kind takes its own usual width and slope.
fn change_access(cmd: &str, a: &Value, mut w: WalkAccess) -> Result<WalkAccess> {
    if let Some(k) = word(cmd, a, "kind", AccessKind::ALL, AccessKind::parse)?.filter(|k| *k != w.kind) {
        w = WalkAccess { at: w.at, foot_mm: w.foot_mm, stair: w.stair, ..WalkAccess::new(k, &w.edge) };
    }
    if let Some(e) = str_param(a, "edge") {
        w.edge = e.trim().to_string();
    }
    for (key, v) in
        [("at", &mut w.at), ("width", &mut w.width_mm), ("slope", &mut w.slope_deg), ("riserMax", &mut w.riser_max_mm), ("foot", &mut w.foot_mm)]
    {
        *v = number(cmd, a, key)?.unwrap_or(*v);
    }
    w.flip = flag(cmd, a, "flip")?.unwrap_or(w.flip);
    if let Some(s) = a.get("stair").filter(|s| !s.is_null()) {
        change_stair(cmd, s, &mut w.stair)?;
    }
    Ok(w)
}

/// What the parameters say of a walkway, the rest as it is. Its holes are given apart: they are in the drawing's coordinates.
fn change(cmd: &str, p: &Value, w: &mut WalkParams) -> Result<()> {
    // Whatever it becomes, its path stays what it was drawn as.
    w.outlined = w.by_outline();
    w.kind = word(cmd, p, "kind", WalkKind::ALL, WalkKind::parse)?.unwrap_or(w.kind);
    for (key, v) in [
        ("height", &mut w.height_mm),
        ("width", &mut w.width_mm),
        ("floorThickness", &mut w.floor_mm),
        ("panel", &mut w.panel_mm),
        ("joist", &mut w.joist_mm),
        ("supportSpacing", &mut w.support_mm),
        ("hang", &mut w.hang_mm),
        ("railHeight", &mut w.rail_height_mm),
        ("postSpacing", &mut w.post_spacing_mm),
        ("post", &mut w.post_mm),
        ("rail", &mut w.rail_mm),
        ("labelHeight", &mut w.label_height_mm),
    ] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    w.elevation_mm = number(cmd, p, "elevation")?.map_or(w.elevation_mm, |m| m * 1000.0);
    for (key, v) in [("widths", &mut w.widths_mm), ("rises", &mut w.rises_mm), ("supportsAt", &mut w.supports_at_mm)] {
        if let Some(n) = numbers(cmd, p, key)? {
            *v = n;
        }
    }
    if let Some(m) = numbers(cmd, p, "mesh")? {
        let [a, b] = m[..] else { return Err(bad(cmd, "`mesh` is [bearing, cross] in mm")) };
        w.mesh_mm = (a, b);
    }
    w.floor = word(cmd, p, "floor", WalkFloorKind::ALL, WalkFloorKind::parse)?.unwrap_or(w.floor);
    w.support = word(cmd, p, "support", WalkSupport::ALL, WalkSupport::parse)?.unwrap_or(w.support);
    w.finish = word(cmd, p, "finish", WorkFinish::ALL, WorkFinish::parse)?.unwrap_or(w.finish);
    for (key, v) in [
        ("turned", &mut w.turned),
        ("serrated", &mut w.serrated),
        ("brace", &mut w.brace),
        ("edgePlate", &mut w.edge_plate),
        ("showLabel", &mut w.show_label),
    ] {
        *v = flag(cmd, p, key)?.unwrap_or(*v);
    }
    for (key, v) in [("beam", &mut w.beam), ("leg", &mut w.leg), ("name", &mut w.name)] {
        if let Some(t) = str_param(p, key) {
            *v = t.trim().to_string();
        }
    }
    if let Some(v) = p.get("over") {
        w.over_mm = if v.is_null() { None } else { number(cmd, p, "over")? };
    }
    if let Some(r) = p.get("railing").filter(|r| !r.is_null()) {
        change_style(cmd, r, &mut w.rail)?;
    }
    if let Some(l) = list(cmd, p, "sides")? {
        w.sides.clear();
        for s in l {
            change_side(cmd, s, &mut w.sides)?;
        }
    }
    if let Some(s) = p.get("side").filter(|s| !s.is_null()) {
        change_side(cmd, s, &mut w.sides)?;
    }
    if let Some(l) = list(cmd, p, "accesses")? {
        w.accesses = l.iter().map(|a| access(cmd, a)).collect::<Result<_>>()?;
    }
    if let Some(a) = p.get("access").filter(|a| !a.is_null()) {
        match a.get("index").and_then(Value::as_u64) {
            None => w.accesses.push(access(cmd, a)?),
            Some(i) => {
                let i = usize::try_from(i).ok().filter(|i| *i < w.accesses.len()).ok_or_else(|| bad(cmd, "there is no such way up"))?;
                let old = w.accesses.remove(i);
                if flag(cmd, a, "remove")? != Some(true) {
                    w.accesses.insert(i, change_access(cmd, a, old)?);
                }
            }
        }
    }
    Ok(())
}

/// What `s` says of the railing of one edge: "all" for its fill or its height gives back that of the rest.
fn change_side(cmd: &str, s: &Value, sides: &mut Vec<WalkSide>) -> Result<()> {
    let edge = str_param(s, "edge").ok_or_else(|| bad(cmd, "each side needs its `edge`"))?.trim();
    let mut one = match sides.iter().position(|x| x.edge.eq_ignore_ascii_case(edge)) {
        Some(i) => sides.remove(i),
        None => WalkSide { edge: edge.into(), on: true, fill: None, height_mm: None },
    };
    one.on = flag(cmd, s, "on")?.unwrap_or(one.on);
    if str_param(s, "fill") == Some("all") {
        one.fill = None;
    } else {
        one.fill = word(cmd, s, "fill", RailFill::ALL, RailFill::parse)?.or(one.fill);
    }
    if str_param(s, "height") == Some("all") {
        one.height_mm = None;
    } else {
        one.height_mm = number(cmd, s, "height")?.or(one.height_mm);
    }
    if !one.on || one.fill.is_some() || one.height_mm.is_some() {
        sides.push(one);
    }
    Ok(())
}

/// The holes `p` lists, in the drawing's coordinates.
fn holes(cmd: &str, p: &Value) -> Result<Option<Vec<Vec<Vec2>>>> {
    let Some(l) = list(cmd, p, "holes")? else { return Ok(None) };
    let ring = |v: &Value| -> Option<Vec<Vec2>> { v.as_array()?.iter().map(super::point_value).collect() };
    l.iter().map(ring).collect::<Option<Vec<_>>>().map(Some).ok_or_else(|| bad(cmd, "`holes` must be lists of [x, y] points"))
}

fn add(s: &mut Session, w: WalkParams) -> Result<Handle> {
    w.check_held().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_walkway(&space, common, w).map_err(doc_err)
}

/// The next walkway of `kind`, mm, over an example of its path; a crossover goes over a duct.
pub(super) fn sample(kind: WalkKind) -> WalkParams {
    let path = match kind {
        WalkKind::Crossover => vec![Vec2::ZERO, Vec2::new(1100.0, 0.0)],
        WalkKind::Walkway => super::design::sample_path(4000.0, 2500.0),
        WalkKind::Platform => [(0.0, 0.0), (3000.0, 0.0), (3000.0, 1800.0), (0.0, 1800.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(),
    };
    let mut w = WalkParams::new("PA", kind, path, HvacUnits::default());
    if kind == WalkKind::Crossover {
        w.over_mm = Some(500.0);
        w.height_mm = w.height_over(500.0, CLEAR_OVER_MM);
    }
    w
}

fn setup_of(s: &mut Session, kind: WalkKind) -> &mut WalkParams {
    let d = &mut s.last_used.design;
    match kind {
        WalkKind::Walkway => &mut d.walkway,
        WalkKind::Crossover => &mut d.crossover,
        WalkKind::Platform => &mut d.platform,
    }
}

fn run_setup(s: &mut Session, p: &Value, cmd: &'static str, kind: WalkKind) -> Result<Value> {
    let mut w = setup_of(s, kind).clone();
    if let Some(n) = str_param(p, "model") {
        w = like(&kept(s, n).ok_or_else(|| bad(cmd, "no model has that name"))?.1, w);
    }
    change(cmd, p, &mut w)?;
    // Its example stays what it is.
    (w.kind, w.outlined) = (kind, false);
    w.validate().and_then(|()| w.check_held()).map_err(doc_err)?;
    let warnings = w.warnings();
    *setup_of(s, kind) = w;
    Ok(json!({ "warnings": warnings }))
}

fn run_access_setup(s: &mut Session, p: &Value) -> Result<Value> {
    let a = change_access("walkwayaccesssetup", p, s.last_used.design.access.clone())?;
    WalkParams { accesses: vec![a.clone()], ..sample(WalkKind::Platform) }.validate().map_err(doc_err)?;
    s.last_used.design.access = a;
    Ok(json!({}))
}

/// A walkway along `path`, made as `last` is when it is drawn by hand.
fn fresh(s: &Session, kind: WalkKind, path: Vec<Vec2>, last: Option<&WalkParams>) -> Result<WalkParams> {
    let name = next_name(s, "PA", |e| walk_of(e).map(|p| p.name))?;
    let w = WalkParams::new(&name, kind, path, HvacUnits::of(s.doc()?));
    let Some(last) = last else { return Ok(w) };
    let mut w = WalkParams {
        name: w.name,
        path: w.path,
        units: w.units,
        over_mm: None,
        widths_mm: Vec::new(),
        rises_mm: Vec::new(),
        supports_at_mm: Vec::new(),
        holes: Vec::new(),
        ..last.clone()
    };
    // What was said of an edge it does not have is left out.
    let (_, names) = w.edges();
    let there = |edge: &str| names.iter().any(|n| n.eq_ignore_ascii_case(edge));
    w.accesses.retain(|a| there(&a.edge));
    w.sides.retain(|a| there(&a.edge));
    Ok(w)
}

/// The path square over run `h` where it passes nearest `at`, and the crossover high enough for it.
fn over_run(s: &Session, h: Handle, at: Vec2, last: Option<&WalkParams>) -> Result<WalkParams> {
    let d = s.doc()?;
    let c = d.crossed_run(h, at).ok_or_else(|| other("Select a duct, a pipe or a cable tray."))?;
    let k = HvacUnits::of(d).mm_per_unit;
    let half = c.along.perp() * ((c.width_mm / 2.0 + CLEAR_SIDE_MM) / k);
    let mut w = fresh(s, WalkKind::Crossover, vec![c.at - half, c.at + half], last)?;
    // A run that does not give its altitude lies on the floor.
    w.elevation_mm = c.top_mm.map_or(0.0, |t| d.floor_under(h, c.at, t - c.high_mm));
    let top = c.top_mm.map_or(c.high_mm, |t| t - w.elevation_mm);
    w.over_mm = Some(top);
    w.height_mm = w.height_over(top, CLEAR_OVER_MM).max(200.0);
    Ok(w)
}

/// The platform in front of the side of unit `h` that faces `at`, at the height of its foot; open on the side of the unit, its stair on the other.
fn before_unit(s: &Session, h: Handle, at: Vec2, last: Option<&WalkParams>) -> Result<WalkParams> {
    let d = s.doc()?;
    let (size, low) = d.laid_unit(h).ok_or_else(|| other("Select a unit."))?;
    let k = HvacUnits::of(d).mm_per_unit;
    let (hx, hy) = (size.0 / 2.0, size.1 / 2.0);
    let near = d.block_point(h, at).ok_or_else(|| other("Select a unit."))? * k;
    // The side it is clicked on, from the unit's own coordinates.
    let on_end = near.x.abs() / hx.max(1.0) > near.y.abs() / hy.max(1.0);
    let (from, along, out) = if on_end {
        let e = near.x.signum();
        (Vec2::new(e * (hx + UNIT_GAP_MM), -hy), Vec2::new(0.0, 2.0 * hy), Vec2::new(e * UNIT_DEPTH_MM, 0.0))
    } else {
        let e = if near.y > 0.0 { 1.0 } else { -1.0 };
        (Vec2::new(-hx, e * (hy + UNIT_GAP_MM)), Vec2::new(2.0 * hx, 0.0), Vec2::new(0.0, e * UNIT_DEPTH_MM))
    };
    let local = [from, from + along, from + along + out, from + out];
    let mut path = local.iter().map(|p| d.world_point(h, *p / k)).collect::<Option<Vec<_>>>().ok_or_else(|| other("Select a unit."))?;
    // Anticlockwise, the side of the unit first.
    if cadcraft_geom::shoelace(&path) < 0.0 {
        path.swap(0, 1);
        path.swap(2, 3);
    }
    let mut w = fresh(s, WalkKind::Platform, path, last)?;
    w.sides.retain(|x| x.edge != "side1");
    w.sides.push(WalkSide { edge: "side1".into(), on: false, fill: None, height_mm: None });
    // The unit is along its first side: what goes up there goes up in front.
    w.accesses.iter_mut().filter(|a| a.edge == "side1").for_each(|a| a.edge = "side3".into());
    w.elevation_mm = d.floor_under(h, at, low);
    w.height_mm = (low - w.elevation_mm).max(UNIT_LEAST_MM);
    Ok(w)
}

/// The unit under `at`, or the nearest within reach of a click.
fn unit_at(s: &Session, at: Vec2) -> Option<Handle> {
    let d = s.doc().ok()?;
    let k = HvacUnits::of(d).mm_per_unit;
    d.space(&s.space())?
        .iter()
        .filter_map(|e| {
            let (size, _) = d.laid_unit(e.handle)?;
            let p = d.block_point(e.handle, at)? * k;
            let out = Vec2::new((p.x.abs() - size.0 / 2.0).max(0.0), (p.y.abs() - size.1 / 2.0).max(0.0)).len();
            (out < NEAR_MM).then_some((out, e.handle))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, h)| h)
}

/// The duct, pipe or cable tray nearest `at`, within reach of a click.
fn run_at(s: &Session, at: Vec2) -> Option<Handle> {
    let d = s.doc().ok()?;
    d.space(&s.space())?
        .iter()
        .filter_map(|e| d.crossed_run(e.handle, at).map(|c| (e.handle, (c.away_mm - c.width_mm / 2.0).max(0.0))))
        .filter(|(_, away)| *away < NEAR_MM)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

fn run_add(s: &mut Session, p: &Value, cmd: &'static str, kind: WalkKind) -> Result<Value> {
    let mut w = match str_param(p, "over").filter(|_| kind == WalkKind::Crossover) {
        Some(h) => {
            let h = Handle::parse_hex(h).ok_or_else(|| bad(cmd, "`over` is not a handle"))?;
            let at = super::point_param(p, "at").or_else(|| s.doc().ok()?.crossed_run(h, Vec2::ZERO).map(|c| c.at)).unwrap_or(Vec2::ZERO);
            over_run(s, h, at, None)?
        }
        None if kind == WalkKind::Platform && str_param(p, "unit").is_some() => {
            let h = str_param(p, "unit").and_then(Handle::parse_hex).ok_or_else(|| bad(cmd, "`unit` is not a handle"))?;
            let at = super::point_param(p, "at").or_else(|| s.doc().ok()?.world_point(h, Vec2::new(0.0, -1.0))).unwrap_or(Vec2::ZERO);
            before_unit(s, h, at, None)?
        }
        None => {
            let raw = list(cmd, p, "points")?.ok_or_else(|| bad(cmd, "`points` is required"))?;
            let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            let mut path = super::distinct_points(&pts.ok_or_else(|| bad(cmd, "`points` must be [x, y] points"))?);
            let outline = kind == WalkKind::Walkway && flag(cmd, p, "outline")? == Some(true);
            if outline || kind == WalkKind::Platform {
                open_ring(&mut path);
            }
            drawn(s, kind, path, outline, None)?
        }
    };
    let mut said = p.clone();
    if said.get("over").is_some_and(Value::is_string)
        && let Some(o) = said.as_object_mut()
    {
        o.remove("over");
    }
    change(cmd, &said, &mut w)?;
    if let Some(h) = holes(cmd, p)? {
        w.holes = h;
    }
    w.validate().map_err(doc_err)?;
    let (height, area, warnings) = (w.height_mm, w.build().floor_m2, w.warnings());
    let h = add(s, w)?;
    Ok(json!({ "handle": h.hex(), "height": height, "areaM2": area, "warnings": warnings }))
}

/// What is drawn by `path`, the outline of its floor when `outline` says so.
fn drawn(s: &Session, kind: WalkKind, path: Vec<Vec2>, outline: bool, last: Option<&WalkParams>) -> Result<WalkParams> {
    let w = fresh(s, kind, path, last)?;
    if !outline || kind == WalkKind::Platform {
        return Ok(w);
    }
    // What went up at its other end goes to the shortest edge left.
    let far: Vec<bool> = w.accesses.iter().map(|a| a.edge == "end").collect();
    let mut w = w.outlined();
    let (ring, names) = w.edges();
    let long = |e: usize| ring[e].xy().dist(ring[(e + 1) % ring.len()].xy());
    let near = w.accesses.first().map(|a| a.edge.clone());
    let other = (0..ring.len()).filter(|e| Some(&names[*e]) != near.as_ref()).min_by(|a, b| long(*a).total_cmp(&long(*b)));
    if let Some(e) = other {
        w.accesses.iter_mut().zip(far).filter(|(_, far)| *far).for_each(|(a, _)| a.edge.clone_from(&names[e]));
    }
    w.sides.clear();
    Ok(w)
}

/// An outline does not repeat its first point.
fn open_ring(path: &mut Vec<Vec2>) {
    if path.len() > 3 && path.first().zip(path.last()).is_some_and(|(a, b)| a.near(*b, 1e-9)) {
        path.pop();
    }
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "walkwayedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} walkways")));
    }
    let model: Option<WalkParams> = match p.get("model").filter(|m| !m.is_null()) {
        Some(Value::String(n)) => Some(kept(s, n).ok_or_else(|| bad(CMD, "no model has that name"))?.1.clone()),
        Some(m) => Some(serde_json::from_value(m.clone()).map_err(|_| bad(CMD, "`model` is what WALKWAYMODEL gives"))?),
        None => None,
    };
    let holes = holes(CMD, p)?;
    let mut next: Vec<(Handle, WalkParams)> = Vec::with_capacity(hs.len());
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let mut w = walk_of(e).ok_or_else(|| other("Select walkways only."))?;
        if let Some(m) = &model {
            w = like(m, w);
        }
        change(CMD, p, &mut w)?;
        if let Some(rings) = &holes {
            w.holes = rings.iter().map(|r| r.iter().filter_map(|q| s.doc().ok()?.block_point(*h, *q)).collect()).collect();
        }
        w.validate().and_then(|()| w.check_held()).map_err(doc_err)?;
        next.push((*h, w));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, w) in &next {
        d.regenerate_walkway(*h, w).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

/// `w` made as `m` is: its own place, size, holes and ways up are kept, these taking the make of the model's stairs.
fn like(m: &WalkParams, w: WalkParams) -> WalkParams {
    let stair = m.accesses.iter().find(|a| a.kind == AccessKind::Stair);
    let accesses = w
        .accesses
        .into_iter()
        .map(|a| match stair.filter(|_| a.kind == AccessKind::Stair) {
            Some(t) => WalkAccess { stair: t.stair.clone(), ..a },
            None => a,
        })
        .collect();
    WalkParams {
        name: w.name,
        kind: w.kind,
        path: w.path,
        outlined: w.outlined,
        height_mm: w.height_mm,
        rises_mm: w.rises_mm,
        width_mm: w.width_mm,
        widths_mm: w.widths_mm,
        elevation_mm: w.elevation_mm,
        holes: w.holes,
        accesses,
        sides: w.sides,
        supports_at_mm: w.supports_at_mm,
        over_mm: w.over_mm,
        units: w.units,
        ..m.clone()
    }
}

/// The model kept under `name`, whatever its case.
fn kept<'a>(s: &'a Session, name: &str) -> Option<&'a (String, WalkParams)> {
    s.last_used.walk_models.iter().find(|m| m.0.eq_ignore_ascii_case(name.trim()))
}

fn run_model(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "walkwaymodel";
    let name = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty());
    if flag(CMD, p, "list")? == Some(true) {
        let names: Vec<&str> = s.last_used.walk_models.iter().map(|m| m.0.as_str()).collect();
        return Ok(json!({ "models": names }));
    }
    if flag(CMD, p, "forget")? == Some(true) {
        let n = name.ok_or_else(|| bad(CMD, "`name` is required"))?.to_string();
        if kept(s, &n).is_none() {
            return Err(bad(CMD, "no model has that name"));
        }
        s.last_used.walk_models.retain(|m| !m.0.eq_ignore_ascii_case(&n));
        return Ok(json!({}));
    }
    let h = str_param(p, "handle").and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "`handle` is required"))?;
    let w = s.doc()?.entity(h).and_then(|e| walk_of(e)).ok_or_else(|| other("Select walkways only."))?;
    let model = serde_json::to_value(&w).map_err(|e| other(e.to_string()))?;
    if let Some(n) = name {
        if n.chars().count() > 80 || n.chars().any(char::is_control) {
            return Err(bad(CMD, "a name has 80 characters at most"));
        }
        let n = n.to_string();
        s.last_used.walk_models.retain(|m| !m.0.eq_ignore_ascii_case(&n));
        if s.last_used.walk_models.len() >= MAX_MODELS {
            return Err(bad(CMD, format!("{MAX_MODELS} models at most are kept")));
        }
        s.last_used.walk_models.push((n, w));
    }
    Ok(json!({ "model": model }))
}

/// Puts a way up on the edge nearest `at`, of the walkway nearest it or of `only`. One of the same edge and place is replaced.
fn access_at(s: &mut Session, at: Vec2, only: Option<Handle>, mut a: WalkAccess) -> Result<(Handle, String, usize)> {
    let d = s.doc()?;
    let store = d.space(&s.space()).ok_or_else(|| other("Cannot find that object."))?;
    let mut best: Option<(f64, Handle, String, f64)> = None;
    for e in store.iter().filter(|e| only.is_none_or(|h| e.handle == h)) {
        if let Some((edge, t, away)) = d.walkway_edge(e.handle, at)
            && best.as_ref().is_none_or(|b| away < b.0)
        {
            best = Some((away, e.handle, edge, t));
        }
    }
    let (_, h, edge, t) = best.ok_or_else(|| other("Select a walkway."))?;
    let mut w = d.entity(h).and_then(|e| walk_of(e)).ok_or_else(|| other("Select a walkway."))?;
    // Clicked near its middle, it goes in the middle.
    (a.edge, a.at) = (edge.clone(), if (t - 0.5).abs() < 0.1 { 0.5 } else { t });
    let (ring, names) = w.edges();
    let long = names.iter().position(|n| *n == edge).map_or(0.0, |k| ring[k].xy().dist(ring[(k + 1) % ring.len()].xy())).max(1.0);
    w.accesses.retain(|b| b.edge != edge || (b.at - a.at).abs() * long >= (b.width_mm.min(long) + a.width_mm.min(long)) / 2.0);
    w.accesses.push(a);
    let n = w.accesses.len();
    s.doc_mut()?.regenerate_walkway(h, &w).map_err(doc_err)?;
    Ok((h, edge, n))
}

fn run_access(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "walkwayaccess";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let only = match str_param(p, "handle") {
        Some(h) => Some(Handle::parse_hex(h).ok_or_else(|| bad(CMD, "`handle` is not a handle"))?),
        None => None,
    };
    let mut a = WalkAccess::new(word(CMD, p, "kind", AccessKind::ALL, AccessKind::parse)?.unwrap_or_default(), "start");
    a.width_mm = number(CMD, p, "width")?.unwrap_or(a.width_mm);
    a.slope_deg = number(CMD, p, "slope")?.unwrap_or(a.slope_deg);
    let (h, edge, n) = access_at(s, at, only, a)?;
    Ok(json!({ "handle": h.hex(), "edge": edge, "accesses": n }))
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive forms
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Point,
    Height,
    Width,
}

struct WalkAddM {
    kind: WalkKind,
    last: WalkParams,
    pts: Vec<Vec2>,
    height_mm: Option<f64>,
    width_mm: Option<f64>,
    /// A crossover drawn by its two ends, not over a run.
    free: bool,
    /// A platform in front of the unit to click.
    unit: bool,
    /// A walkway drawn by its middle line, not by its outline.
    middle: bool,
    ask: Ask,
}

impl WalkAddM {
    fn new(s: &Session, kind: WalkKind) -> Self {
        let d = &s.last_used.design;
        let last = match kind {
            WalkKind::Walkway => &d.walkway,
            WalkKind::Crossover => &d.crossover,
            WalkKind::Platform => &d.platform,
        };
        WalkAddM {
            kind,
            last: last.clone(),
            pts: Vec::new(),
            height_mm: None,
            width_mm: None,
            free: false,
            unit: false,
            middle: false,
            ask: Ask::Point,
        }
    }
    /// A crossover waits for the run it goes over.
    fn wants_run(&self) -> bool {
        self.kind == WalkKind::Crossover && !self.free
    }
    /// The points are the outline of the floor.
    fn outline(&self) -> bool {
        match self.kind {
            WalkKind::Platform => true,
            WalkKind::Walkway => !self.middle,
            WalkKind::Crossover => false,
        }
    }
    fn sized(&self, mut w: WalkParams) -> WalkParams {
        w.height_mm = self.height_mm.unwrap_or(w.height_mm);
        w.width_mm = self.width_mm.unwrap_or(w.width_mm);
        w
    }
    fn finish(&self, s: &mut Session, w: WalkParams) -> Result<Step> {
        let w = self.sized(w);
        let (name, height, warnings) = (w.name.clone(), w.height_mm, w.validate().map(|()| w.warnings()).unwrap_or_default());
        match add(s, w) {
            Ok(_) => {
                s.echo(format!("Walkway {name}: its floor is {height:.0} mm high"));
                warnings.into_iter().for_each(|t| s.echo(t));
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for WalkAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        match self.kind {
            WalkKind::Crossover => "CROSSOVERADD",
            WalkKind::Walkway => "WALKWAYADD",
            WalkKind::Platform => "PLATFORMADD",
        }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Height => {
                return Prompt::new("Enter the height of the floor (mm)", Accept::NUMBER)
                    .default(format!("{:.0}", self.height_mm.unwrap_or(self.last.height_mm)));
            }
            Ask::Width => {
                return Prompt::new("Enter the width of the walkway (mm)", Accept::NUMBER)
                    .default(format!("{:.0}", self.width_mm.unwrap_or(self.last.width_mm)));
            }
            Ask::Point => {}
        }
        if self.wants_run() {
            return Prompt::new("Click the duct, pipe or cable tray to go over", Accept::POINT).kw(&["Free", "Width"]);
        }
        if self.unit {
            return Prompt::new("Click the unit on the side where the platform goes", Accept::POINT).kw(&["Height"]);
        }
        let options: &[&str] = match self.kind {
            WalkKind::Platform => &["Unit", "Height"],
            WalkKind::Walkway if self.middle => &["Outline", "Height", "Width"],
            WalkKind::Walkway => &["Middle line", "Height"],
            WalkKind::Crossover => &["Height", "Width"],
        };
        match (self.pts.len(), self.kind) {
            (0, WalkKind::Platform) => Prompt::new("Specify first corner of the platform", Accept::POINT).kw(options),
            (0, _) if self.outline() => Prompt::new("Specify first corner of the walkway", Accept::POINT).kw(options),
            (0, _) => Prompt::new("Specify start point of the walkway", Accept::POINT).kw(options),
            (n, _) => {
                let words: &[&str] = if self.outline() && n > 2 { &["Close", "Undo"] } else { &["Undo"] };
                Prompt::new("Specify next point", Accept::POINT).kw(words).base_opt(self.pts.last().copied())
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != Ask::Point {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                match parse_number(t).filter(|v| *v > 0.0) {
                    Some(v) if self.ask == Ask::Height => self.height_mm = Some(v),
                    Some(v) => self.width_mm = Some(v),
                    None => {
                        s.echo("Requires a number of millimetres.");
                        return Ok(Step::Continue);
                    }
                }
            }
            self.ask = Ask::Point;
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) if k == "Close" => self.input(s, Input::Enter),
            Input::Keyword(k) => {
                match k.as_str() {
                    "Height" => self.ask = Ask::Height,
                    "Width" => self.ask = Ask::Width,
                    "Free" => self.free = true,
                    "Unit" => self.unit = true,
                    "Outline" | "Middle line" => {
                        self.middle = k == "Middle line";
                        s.last_used.walk_middle = self.middle;
                    }
                    "Undo" => {
                        self.pts.pop();
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) if self.wants_run() => match run_at(s, p) {
                Some(h) => {
                    let w = over_run(s, h, p, Some(&self.last))?;
                    self.finish(s, w)
                }
                None => {
                    s.echo("There is no duct, pipe or cable tray there. Free draws the crossover by its two ends.");
                    Ok(Step::Continue)
                }
            },
            Input::Point(p) if self.unit => match unit_at(s, p) {
                Some(h) => {
                    let w = before_unit(s, h, p, Some(&self.last))?;
                    self.finish(s, w)
                }
                None => {
                    s.echo("There is no unit there.");
                    Ok(Step::Continue)
                }
            },
            Input::Point(p) => {
                if self.pts.len() < cadcraft_doc::MAX_WALK_POINTS && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.pts.push(p);
                }
                if self.kind == WalkKind::Crossover && self.pts.len() == 2 {
                    let w = fresh(s, self.kind, self.pts.clone(), Some(&self.last))?;
                    return self.finish(s, w);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= if self.outline() { 3 } else { 2 } => {
                let mut path = self.pts.clone();
                if self.outline() {
                    open_ring(&mut path);
                }
                let w = drawn(s, self.kind, path, self.outline(), Some(&self.last))?;
                self.finish(s, w)
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        if self.ask != Ask::Point {
            return Vec::new();
        }
        let w = if self.wants_run() {
            run_at(s, c).and_then(|h| over_run(s, h, c, Some(&self.last)).ok())
        } else if self.unit {
            unit_at(s, c).and_then(|h| before_unit(s, h, c, Some(&self.last)).ok())
        } else {
            let mut path = self.pts.clone();
            path.push(c);
            drawn(s, self.kind, path, self.outline(), Some(&self.last)).ok()
        };
        let Some(mut w) = w.map(|w| self.sized(w)) else { return Vec::new() };
        w.show_label = false;
        let Some(at) = w.path.first().copied() else { return Vec::new() };
        w.path.iter_mut().for_each(|p| *p -= at);
        w.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, 0.0)).unwrap_or_default()
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        if self.wants_run() || self.unit {
            return Vec::new();
        }
        let mut pts = self.pts.clone();
        pts.push(c);
        pts.windows(2).map(|w| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: w[0].to3(0.0), b: w[1].to3(0.0) })).collect()
    }
}

struct AccessM {
    last: WalkAccess,
    asking: bool,
}

/// The ways up as they are typed.
const KINDS: [(&str, AccessKind); 7] = [
    ("Stair", AccessKind::Stair),
    ("Ladder", AccessKind::Ladder),
    ("CAged", AccessKind::CagedLadder),
    ("Ramp", AccessKind::Ramp),
    ("Gate", AccessKind::Gate),
    ("CHain", AccessKind::Chain),
    ("Open", AccessKind::Open),
];

impl Interactive for AccessM {
    fn name(&self) -> &'static str {
        "WALKWAYACCESS"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.asking {
            return Prompt::new("Choose the way onto the walkway", Accept::TEXT).kw(&KINDS.map(|k| k.0));
        }
        Prompt::new("Click the edge of the walkway where the stair or the gate goes", Accept::POINT).kw(&["Kind"])
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Keyword(t) | Input::Text(t) if self.asking => {
                let said = KINDS.iter().find(|k| k.0.eq_ignore_ascii_case(t.trim()));
                if let Some((_, k)) = said.filter(|k| k.1 != self.last.kind) {
                    self.last = WalkAccess::new(*k, "side1");
                }
                self.asking = false;
            }
            Input::Enter if self.asking => self.asking = false,
            Input::Keyword(k) if k == "Kind" => self.asking = true,
            Input::Point(p) => match access_at(s, p, None, self.last.clone()) {
                Ok(_) => return Ok(Step::Done),
                Err(e) => s.echo(e.to_string()),
            },
            Input::Enter | Input::Cancel => return Ok(Step::Cancel),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
