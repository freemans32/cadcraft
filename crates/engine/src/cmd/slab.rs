//! Slabs in plan: SLABADD draws a floor, roof or foundation slab over a closed outline (points, or a closed
//! polyline), SLABEDIT changes slabs already drawn.

use cadcraft_doc::{Handle, HvacUnits, JoistKind, MAX_SLAB_VERTICES, SlabJoists, SlabKind, SlabParams, WallStyle, WallUnits, slab_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

mod styles;

/// The outline of the room around `q`, bounded by walls (or any lines and polylines that close): the boundary the hatch finds at that point, with the
/// vertices that only carry a wall opening or a hatch break taken out and arcs cut into chords.
pub(super) fn room_outline_at(s: &Session, q: Vec2) -> Result<Vec<Vec2>> {
    let loops = super::hatch::loops_at(s, q)?;
    let outer = loops.into_iter().find(|l| l.outer).ok_or_else(|| other("No closed room around that point: the walls must close."))?;
    let ext = s.doc()?.extents(&s.space());
    let tol = ((ext.width() + ext.height()) * 1e-5).max(1e-6);
    let pts = cadcraft_geom::Polyline { vertices: outer.vertices, closed: true }.tessellate(tol);
    let mut out: Vec<Vec2> = Vec::new();
    for p in pts {
        if !out.last().is_some_and(|l| l.near(p, tol)) {
            out.push(p);
        }
    }
    if out.len() > 3 && out.first().zip(out.last()).is_some_and(|(a, b)| a.near(*b, tol)) {
        out.pop();
    }
    // A vertex on the straight line between its neighbours carries nothing.
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        let len = a.dist(c).max(tol);
        if ((b - a).cross(c - a) / len).abs() <= tol {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    if out.len() > MAX_SLAB_VERTICES {
        return Err(bad("slabadd", format!("the room has more than {MAX_SLAB_VERTICES} corners")));
    }
    Ok(out)
}

/// Most slabs one SLABEDIT changes.
const MAX_EDITED: usize = 10_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("slabadd", "Slab", run_slabadd)
            .menu(&["Draw", "Architecture", "Slab"])
            .params(
                "{points (3 or more) | handle (closed polyline) | inside ([x, y]: a point in a room closed by walls, the slab takes the room's outline), kind?: floor|roof|foundation, name?, style? (SLABSTYLEEDIT: its layers give the thickness), thickness? (mm, without a style), \
                 overhang? (mm, a roof slab only: how far it stands out beyond the outline all round, 0 to 5000, default the last one used or 0), elevation? (m, the top), \
                 pattern? (what it shows: TOP, the default, the face of its top layer; or TILES, BOARDS, CONCRETE, GRAVEL, STRIPS, CARPET, SHEET, a hatch name; empty for none), labelHeight? (mm), joists? (none|concrete|clay|polystyrene: joists and blocks of that kind|timber), joistDepth? (mm: the blocks, or the wooden joists), joistSpacing? (mm), joistWidth? (mm), joistTop? (mm: the topping or the deck), joistAngle? (degrees; null: the short way), text? (a free text written on it, e.g. \"Balcony\"), details? (false: the name, thickness and elevation are not written)} → {handle, area (m²), volume (m³)}",
            )
            .interactive(|s| Ok(Box::new(SlabAddM::new(s)))),
        CommandSpec::new("slabedit", "Edit Slab", run_slabedit).params(
            "{handle | handles, kind?, name?, style? (a slab style, \"\" for none), thickness? (mm, a slab without a style), overhang? (mm, a roof slab), elevation? (m), pattern? (as SLABADD), \
             panelWidth? (mm: a ceiling of sandwich panels, laid out from then on), panelLength? (mm: the longest one, Ts carry the ends of shorter ones), \
             panelAngle? (degrees: the way they run), panelShift? (mm left out of the first one), hangerSpacing? (mm between the hangers of a T), slope? (per cent, 0 for flat), slopeDirection? (degrees: where it falls), \
             joists?, joistDepth?, joistSpacing?, joistWidth?, joistTop?, joistAngle? (as SLABADD), hole? ([[x, y]…], 3 or more: an opening (trémie) in the slab), riserHoles? (true: the shaft of every riser inside the slab becomes an opening), \
             clearHoles? (true: no opening any more), text? (a free text written on it, \"\" for none), details? (false: the name, thickness and elevation are not written)} → {changed, holes}",
        ),
        CommandSpec::new("slabhole", "Slab Opening", run_slabhole)
            .menu(&["Draw", "Architecture", "Slab Opening"])
            .params(
                "{handle, points (3 or more) | riserHoles: true} → {holes}: cuts an opening (trémie) through a slab, from points or from the shafts of the risers inside it; \
                 {stair (its handle), headroom? (mm, 2000)} → {holes, slab}: the opening of a stair in the slab above it",
            )
            .interactive(|_| Ok(Box::new(SlabHoleM { slab: None, pts: Vec::new() }))),
        styles::spec(),
    ]
}

/// What SLABADD remembers between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct SlabLastUsed {
    pub kind: SlabKind,
    /// The thickness the user typed, mm; `None`: the kind's own.
    pub thickness_mm: Option<f64>,
    pub elevation_mm: f64,
    /// The slab style, by name; empty for none.
    pub style: String,
    /// How far a roof slab stands out beyond its outline, mm.
    pub overhang_mm: f64,
}

impl Default for SlabLastUsed {
    fn default() -> Self {
        SlabLastUsed { kind: SlabKind::Floor, thickness_mm: None, elevation_mm: 0.0, style: String::new(), overhang_mm: 0.0 }
    }
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

fn number(cmd: &str, p: &Value, key: &str, min: f64) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            v.as_f64().filter(|x| x.is_finite() && *x >= min).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number of {min} or more")))
        }
    }
}

/// Said when a thickness is given to a slab whose layers make it.
const STYLED: &str = "The thickness of a slab with a style is that of its layers: change the style, or take it off.";
const ROOF_ONLY: &str = "Only a roof slab has an overhang.";

fn overhang_param(cmd: &str, p: &Value) -> Result<Option<f64>> {
    match number(cmd, p, "overhang", 0.0)? {
        Some(v) if v > cadcraft_doc::MAX_OVERHANG_MM => Err(bad(cmd, format!("`overhang` is 0 to {} mm", cadcraft_doc::MAX_OVERHANG_MM))),
        v => Ok(v),
    }
}

fn kind_param(cmd: &str, p: &Value) -> Result<Option<SlabKind>> {
    match str_param(p, "kind") {
        Some(t) => SlabKind::parse(t).map(Some).ok_or_else(|| bad(cmd, "`kind` must be floor, roof or foundation")),
        None => Ok(None),
    }
}

/// Whether slab style `name` is a sandwich panel for a ceiling: its slab is a roof one, whose panels are laid and counted.
fn for_ceiling(s: &Session, name: &str) -> bool {
    !name.is_empty() && s.doc().ok().and_then(|d| styles::named(d, name).ok()).is_some_and(|st| cadcraft_doc::ColdPanel::for_ceiling(&st))
}

/// Puts a ceiling of sandwich panels over the room or the walls below it, its thickness above them.
fn raise_ceiling(d: &cadcraft_doc::Drawing, outline: &[Vec2], on: u64, p: &mut SlabParams) {
    if p.is_panel_ceiling()
        && let Some(under) = d.panel_ceiling_height_mm(outline, on)
    {
        p.elevation_mm = under + p.thickness_mm;
    }
}

/// A new slab over `outline`, with the hatch scale of the drawing's patterns.
fn new_slab(s: &Session, last: &SlabLastUsed, outline: Vec<Vec2>) -> Result<SlabParams> {
    let d = s.doc()?;
    let n = d.model.iter().filter(|e| slab_of(e).is_some()).count() + 1;
    let units = HvacUnits::of(d);
    let mut p = SlabParams::new(&format!("Slab {n}"), last.kind, outline, units);
    p.thickness_mm = last.thickness_mm.unwrap_or_else(|| last.kind.default_thickness_mm());
    p.elevation_mm = last.elevation_mm;
    if !last.style.is_empty() {
        p.set_style(Some(styles::named(d, &last.style)?));
    }
    if last.elevation_mm == 0.0 {
        let on = cadcraft_doc::storey_key(&s.current_common().xdata);
        raise_ceiling(d, &p.outline.clone(), on, &mut p);
    }
    if last.kind == SlabKind::Roof {
        p.overhang_mm = last.overhang_mm;
    }
    let w = WallUnits::of(d);
    p.hatch_scale = (if w.metric_patterns { 1.0 } else { 25.4 }) / w.mm_per_unit;
    Ok(p)
}

fn add_slab(s: &mut Session, common: cadcraft_doc::Common, p: SlabParams) -> Result<(Handle, f64, f64)> {
    let (area, volume) = (p.area_m2(), p.cast_m3());
    let space = s.space();
    let d = s.doc_mut()?;
    let style = p.style.clone();
    let h = d.add_slab(&space, common, p).map_err(doc_err)?;
    styles::keep(d, style.as_ref());
    Ok((h, area, volume))
}

fn run_slabadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "slabadd";
    let mut outline = match (super::curves::handle_param(p, "handle"), p.get("points")) {
        (Some(h), _) => super::hvac::polyline_outline(s.doc()?, h)?,
        (None, None) if p.get("inside").is_some() => {
            let q = p.get("inside").and_then(super::point_value).ok_or_else(|| bad(CMD, "`inside` must be an [x, y] point"))?;
            room_outline_at(s, q)?
        }
        (None, Some(Value::Array(raw))) => {
            if raw.len() > MAX_SLAB_VERTICES + 1 {
                return Err(bad(CMD, format!("a slab has at most {MAX_SLAB_VERTICES} points")));
            }
            let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?)
        }
        _ => return Err(bad(CMD, "`points` (3 or more), `handle` (a closed polyline) or `inside` (a point in a room closed by walls) is required")),
    };
    if outline.len() > 3 && outline.first().zip(outline.last()).is_some_and(|(a, b)| a.near(*b, 1e-12)) {
        outline.pop();
    }
    let mut last = SlabLastUsed::default();
    last.kind = kind_param(CMD, p)?.unwrap_or(last.kind);
    last.thickness_mm = number(CMD, p, "thickness", 1.0)?;
    last.elevation_mm = p.get("elevation").and_then(Value::as_f64).filter(|e| e.is_finite()).map_or(0.0, |e| e * 1000.0);
    last.style = str_param(p, "style").unwrap_or_default().trim().to_string();
    if !last.style.is_empty() && last.thickness_mm.is_some() {
        return Err(bad(CMD, STYLED));
    }
    if p.get("kind").is_none() && for_ceiling(s, &last.style) {
        last.kind = SlabKind::Roof;
    }
    let overhang = overhang_param(CMD, p)?;
    if overhang.is_some_and(|o| o > 0.0) && last.kind != SlabKind::Roof {
        return Err(bad(CMD, ROOF_ONLY));
    }
    last.overhang_mm = overhang.unwrap_or(s.last_used.slab.overhang_mm);
    let mut slab = new_slab(s, &last, outline)?;
    if p.get("elevation").is_some_and(Value::is_number) {
        slab.elevation_mm = last.elevation_mm;
    }
    if let Some(n) = str_param(p, "name") {
        slab.name = n.to_string();
    }
    if let Some(t) = str_param(p, "text") {
        slab.text = t.trim().to_string();
    }
    if let Some(on) = super::design::flag(CMD, p, "details")? {
        slab.details = on;
    }
    if let Some(pat) = p.get("pattern").and_then(Value::as_str) {
        slab.pattern = pat.to_string();
    }
    change_joists(CMD, p, &mut slab)?;
    slab.label_height_mm = number(CMD, p, "labelHeight", 1.0)?.unwrap_or(slab.label_height_mm);
    let (h, area, volume) = add_slab(s, s.current_common(), slab)?;
    if last.kind == SlabKind::Roof {
        s.last_used.slab.overhang_mm = last.overhang_mm;
    }
    Ok(json!({ "handle": h.hex(), "area": area, "volume": volume }))
}

/// Lays a slab of sandwich panel of `style`, its top at `top_mm`, over a room (its space, a point in it and its outline): the one of that kind it already
/// has is changed.
pub(super) fn lay_panel(
    s: &mut Session,
    (room, middle, outline): (Handle, Vec2, &[Vec2]),
    style: WallStyle,
    kind: SlabKind,
    top_mm: f64,
) -> Result<Handle> {
    let d = s.doc()?;
    // The drawing's own of that name, which the user may have changed.
    let style = d.slab_style(&style.name).cloned().unwrap_or(style);
    let storey = d.entity(room).map_or(0, |e| cadcraft_doc::storey_key(&e.common.xdata));
    if let Some((h, mut p)) = d.panel_slab_at(middle, storey, kind == SlabKind::Roof) {
        p.kind = kind;
        p.elevation_mm = top_mm;
        p.set_style(Some(style.clone()));
        let d = s.doc_mut()?;
        d.regenerate_slab(h, &p).map_err(doc_err)?;
        styles::keep(d, Some(&style));
        return Ok(h);
    }
    let mut p = new_slab(s, &SlabLastUsed { kind, elevation_mm: top_mm, ..Default::default() }, outline.to_vec())?;
    p.set_style(Some(style));
    p.details = false;
    if kind == SlabKind::Roof {
        // Over what is in the room: its outline alone.
        p.pattern.clear();
        p.panels = Some(cadcraft_doc::PanelLayout::over(&p.outline));
    }
    Ok(add_slab(s, s.common_beside(room), p)?.0)
}

/// What `p` changes to the way the panels of the ceiling or the floor `sp` are laid.
fn panel_layout(p: &Value, sp: &mut SlabParams) -> Result<()> {
    const CMD: &str = "slabedit";
    let mut q = sp.panels.unwrap_or_else(|| cadcraft_doc::PanelLayout::over(&sp.outline));
    let mut asked = false;
    for (key, v) in [
        ("panelWidth", &mut q.width_mm),
        ("panelLength", &mut q.length_mm),
        ("panelAngle", &mut q.angle_deg),
        ("panelShift", &mut q.shift_mm),
        ("hangerSpacing", &mut q.hanger_mm),
    ] {
        if let Some(x) = number(CMD, p, key, f64::MIN)? {
            (*v, asked) = (x, true);
        }
    }
    let panels = sp.is_panel_ceiling() || sp.is_panel_floor();
    if asked && !panels {
        return Err(other("Only a ceiling or a floor of sandwich panels is laid out: a slab with their style."));
    }
    if asked {
        sp.panels = Some(q);
    } else if !panels {
        sp.panels = None;
    }
    Ok(())
}

/// What `p` says of the joists of slab `sp`, whose thickness follows them.
fn change_joists(cmd: &str, p: &Value, sp: &mut SlabParams) -> Result<()> {
    const KEYS: [&str; 5] = ["joistDepth", "joistSpacing", "joistWidth", "joistTop", "joistAngle"];
    let mut now = match str_param(p, "joists").map(str::trim) {
        Some("none" | "") => {
            sp.joists = None;
            return Ok(());
        }
        Some(t) => {
            let k = JoistKind::parse(t).ok_or_else(|| bad(cmd, "`joists` is one of none, concrete, clay, polystyrene, timber"))?;
            sp.joists.filter(|j| j.kind == k).or(Some(SlabJoists::usual(k)))
        }
        None => sp.joists,
    };
    if !KEYS.iter().any(|k| p.get(k).is_some()) && now == sp.joists {
        return Ok(());
    }
    let Some(j) = &mut now else { return Err(bad(cmd, "the slab has no joists: choose them with `joists` first")) };
    for (key, v) in
        [("joistDepth", &mut j.depth_mm), ("joistSpacing", &mut j.spacing_mm), ("joistWidth", &mut j.width_mm), ("joistTop", &mut j.top_mm)]
    {
        *v = number(cmd, p, key, 0.0)?.unwrap_or(*v);
    }
    match p.get("joistAngle") {
        None => {}
        Some(Value::Null) => j.angle_deg = None,
        Some(v) => j.angle_deg = Some(v.as_f64().filter(|a| a.is_finite()).ok_or_else(|| bad(cmd, "`joistAngle` must be a number"))?),
    }
    sp.set_joists(now);
    Ok(())
}

fn run_slabedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "slabedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(bad(CMD, format!("select 1 to {MAX_EDITED} slabs")));
    }
    let kind = kind_param(CMD, p)?;
    let thickness = number(CMD, p, "thickness", 1.0)?;
    let overhang = overhang_param(CMD, p)?;
    let elevation = p.get("elevation").and_then(Value::as_f64).filter(|e| e.is_finite()).map(|e| e * 1000.0);
    let slope = number(CMD, p, "slope", 0.0)?;
    let slope_direction = p
        .get("slopeDirection")
        .filter(|v| !v.is_null())
        .map(|v| v.as_f64().filter(|x| x.is_finite()))
        .map(|v| v.ok_or_else(|| bad(CMD, "`slopeDirection` must be a number")))
        .transpose()?;
    let clear = p.get("clearHoles").and_then(Value::as_bool).unwrap_or(false);
    let riser_holes = p.get("riserHoles").and_then(Value::as_bool).unwrap_or(false);
    let hole: Option<Vec<Vec2>> = match p.get("hole").filter(|v| !v.is_null()) {
        None => None,
        Some(Value::Array(raw)) if raw.len() <= MAX_SLAB_VERTICES => {
            let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            Some(pts.filter(|v| v.len() >= 3).ok_or_else(|| bad(CMD, "`hole` is 3 or more [x, y] points"))?)
        }
        Some(_) => return Err(bad(CMD, "`hole` is 3 or more [x, y] points")),
    };
    let d = s.doc()?;
    // The style asked for: `Some(None)` takes it off.
    let style = match p.get("style") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => match v.as_str().map(str::trim).ok_or_else(|| bad(CMD, "`style` must be the name of a slab style"))? {
            "" => Some(None),
            name => Some(Some(styles::named(d, name)?)),
        },
    };
    let mut next = Vec::with_capacity(hs.len());
    for h in &hs {
        let mut sp = d.entity(*h).and_then(|e| slab_of(e)).ok_or_else(|| other("Select slabs only."))?;
        sp.kind = kind.unwrap_or(sp.kind);
        if let Some(st) = &style {
            sp.set_style(st.clone());
            if kind.is_none() && st.as_ref().is_some_and(cadcraft_doc::ColdPanel::for_ceiling) {
                sp.kind = SlabKind::Roof;
            }
        }
        if thickness.is_some() && sp.style.is_some() {
            return Err(other(STYLED));
        }
        sp.thickness_mm = thickness.unwrap_or(sp.thickness_mm);
        if sp.kind != SlabKind::Roof {
            if overhang.is_some_and(|o| o > 0.0) {
                return Err(other(ROOF_ONLY));
            }
            sp.overhang_mm = 0.0;
        }
        sp.overhang_mm = overhang.unwrap_or(sp.overhang_mm);
        sp.elevation_mm = elevation.unwrap_or(sp.elevation_mm);
        // A slab on the ground given the style of a ceiling goes up to its place.
        if style.is_some()
            && elevation.is_none()
            && sp.elevation_mm == 0.0
            && let Some(e) = d.entity(*h)
        {
            raise_ceiling(d, &d.slab_outline_world(*h), cadcraft_doc::storey_key(&e.common.xdata), &mut sp);
        }
        sp.slope_pct = slope.unwrap_or(sp.slope_pct);
        sp.slope_direction_deg = slope_direction.unwrap_or(sp.slope_direction_deg);
        panel_layout(p, &mut sp)?;
        change_joists(CMD, p, &mut sp)?;
        if clear {
            sp.holes.clear();
        }
        if let Some(pts) = &hole
            && !d.slab_contains(*h, pts)
        {
            return Err(other("The opening is inside the slab."));
        }
        if let Some(n) = str_param(p, "name") {
            sp.name = n.to_string();
        }
        if let Some(t) = str_param(p, "text") {
            sp.text = t.trim().to_string();
        }
        if let Some(on) = super::design::flag(CMD, p, "details")? {
            sp.details = on;
        }
        if let Some(pat) = p.get("pattern").and_then(Value::as_str) {
            sp.pattern = pat.to_string();
        }
        sp.validate().map_err(doc_err)?;
        next.push((*h, sp));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, sp) in &next {
        d.regenerate_slab(*h, sp).map_err(doc_err)?;
        styles::keep(d, sp.style.as_ref());
    }
    for (h, _) in &next {
        if let Some(outline) = &hole {
            d.add_slab_hole(*h, outline).map_err(doc_err)?;
        }
        if riser_holes {
            add_riser_holes(d, *h)?;
        }
    }
    if let Some(o) = overhang {
        s.last_used.slab.overhang_mm = o;
    }
    let d = s.doc()?;
    let total: usize = next.iter().map(|(h, _)| d.entity(*h).and_then(|e| slab_of(e)).map_or(0, |p| p.holes.len())).sum();
    Ok(json!({ "changed": next.len(), "holes": total }))
}

/// The shafts of the risers inside slab `h` that are not yet openings of it become openings; how many were added.
fn add_riser_holes(d: &mut cadcraft_doc::Drawing, h: Handle) -> Result<usize> {
    let space = cadcraft_doc::Space::Model;
    let storey = d.entity(h).map_or(0, |e| cadcraft_doc::storey_key(&e.common.xdata));
    let shafts: Vec<Vec<Vec2>> = d.riser_shafts(&space, storey).into_iter().filter(|sh| d.slab_contains(h, sh)).collect();
    let have = d.slab_holes_world(h);
    let mut n = 0;
    for sh in shafts {
        // The same shaft, as an opening that is already there: the same corners, in whatever order.
        let known = have.iter().any(|o| o.len() == sh.len() && sh.iter().all(|q| o.iter().any(|r| r.near(*q, 1e-6))));
        if !known {
            d.add_slab_hole(h, &sh).map_err(doc_err)?;
            n += 1;
        }
    }
    Ok(n)
}

/// The headroom left over the steps of a stair, mm.
const HEADROOM_MM: f64 = 2000.0;

/// Cuts the opening of stair `st` in the slab above it, unless there is one there already; the slab.
fn stair_hole(s: &mut Session, st: Handle, headroom: f64) -> Result<Handle> {
    let d = s.doc()?;
    let (slab, ring) = d.stair_opening(st, headroom).ok_or_else(|| other("There is no slab over this stair, at the height it climbs to."))?;
    let middle = ring.iter().fold(Vec2::ZERO, |a, b| a + *b) / ring.len() as f64;
    if d.slab_holes_world(slab).iter().any(|h| cadcraft_geom::point_in_polygon(h, middle)) {
        return Err(other("The slab over this stair is already open there."));
    }
    s.doc_mut()?.add_slab_hole(slab, &ring).map_err(doc_err)?;
    Ok(slab)
}

fn run_slabhole(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "slabhole";
    if let Some(st) = super::curves::handle_param(p, "stair") {
        let headroom = super::design::number(CMD, p, "headroom")?.unwrap_or(HEADROOM_MM);
        let slab = stair_hole(s, st, headroom)?;
        let holes = s.doc()?.entity(slab).and_then(|e| slab_of(e)).map_or(0, |p| p.holes.len());
        return Ok(json!({ "holes": holes, "slab": slab.hex() }));
    }
    let h = super::curves::handle_param(p, "handle").ok_or_else(|| bad(CMD, "`handle` (a slab) is required"))?;
    if s.doc()?.entity(h).and_then(|e| slab_of(e)).is_none() {
        return Err(other("Select a slab."));
    }
    let riser = p.get("riserHoles").and_then(Value::as_bool).unwrap_or(false);
    let pts = match p.get("points") {
        Some(Value::Array(raw)) if raw.len() <= MAX_SLAB_VERTICES => {
            let v: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            Some(v.filter(|v| v.len() >= 3).ok_or_else(|| bad(CMD, "`points` are 3 or more [x, y]"))?)
        }
        Some(Value::Null) | None => None,
        Some(_) => return Err(bad(CMD, "`points` are 3 or more [x, y]")),
    };
    if pts.is_none() && !riser {
        return Err(bad(CMD, "`points` or `riserHoles` is required"));
    }
    let d = s.doc_mut()?;
    if let Some(v) = &pts {
        if !d.slab_contains(h, v) {
            return Err(other("The opening is inside the slab."));
        }
        d.add_slab_hole(h, v).map_err(doc_err)?;
    }
    if riser {
        add_riser_holes(d, h)?;
    }
    let holes = d.entity(h).and_then(|e| slab_of(e)).map_or(0, |p| p.holes.len());
    Ok(json!({ "holes": holes }))
}

/// SLABHOLE at the command line: the slab, then the corners of the opening.
struct SlabHoleM {
    slab: Option<Handle>,
    pts: Vec<Vec2>,
}

impl Interactive for SlabHoleM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "SLABHOLE"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        // A stair already selected opens the slab above it, with nothing to draw.
        if let [h] = s.selection()[..]
            && s.doc()?.entity(h).is_some_and(|e| cadcraft_doc::stair_of(e).is_some())
        {
            match stair_hole(s, h, HEADROOM_MM) {
                Ok(_) => s.echo("Slab opening added."),
                Err(e) => s.echo(e.to_string()),
            }
            return Ok(Step::Done);
        }
        // A slab already selected is the one.
        self.slab = s.selection().into_iter().find(|h| s.doc().ok().and_then(|d| d.entity(*h)).and_then(|e| slab_of(e)).is_some());
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.slab.is_none() {
            return Prompt::new("Select a slab", Accept::SELECT);
        }
        match self.pts.len() {
            0 => Prompt::new("Specify first corner of the opening", Accept::POINT).kw(&["Risers"]),
            1 | 2 => Prompt::new("Specify next corner", Accept::POINT).kw(&["Undo"]).base_opt(self.pts.last().copied()),
            _ => Prompt::new("Specify next corner", Accept::POINT).kw(&["Close", "Undo"]).base_opt(self.pts.last().copied()),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(slab) = self.slab else {
            return match i {
                Input::Pick(hs) => {
                    match hs.iter().copied().find(|h| s.doc().ok().and_then(|d| d.entity(*h)).and_then(|e| slab_of(e)).is_some()) {
                        Some(h) => self.slab = Some(h),
                        None => s.echo("Select a slab."),
                    }
                    Ok(Step::Continue)
                }
                Input::Cancel | Input::Enter => Ok(Step::Cancel),
                _ => Ok(Step::Continue),
            };
        };
        let finish = |me: &mut SlabHoleM, s: &mut Session| -> Result<Step> {
            let d = s.doc_mut()?;
            if !d.slab_contains(slab, &me.pts) {
                s.echo("The opening is inside the slab.");
                return Ok(Step::Continue);
            }
            d.add_slab_hole(slab, &me.pts).map_err(doc_err)?;
            s.echo("Slab opening added.");
            Ok(Step::Done)
        };
        match i {
            Input::Keyword(k) => match k.as_str() {
                "Risers" => {
                    let n = add_riser_holes(s.doc_mut()?, slab)?;
                    s.echo(format!("Openings from the risers: {n}"));
                    Ok(Step::Done)
                }
                "Undo" => {
                    self.pts.pop();
                    Ok(Step::Continue)
                }
                "Close" if self.pts.len() >= 3 => finish(self, s),
                _ => Ok(Step::Continue),
            },
            Input::Point(p) => {
                if self.pts.len() < MAX_SLAB_VERTICES && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= 3 => finish(self, s),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Point,
    Object,
    Walls,
    Kind,
    Thickness,
    Elevation,
    Style,
    Overhang,
}

struct SlabAddM {
    pts: Vec<Vec2>,
    last: SlabLastUsed,
    ask: Ask,
}

impl SlabAddM {
    fn new(s: &Session) -> Self {
        SlabAddM { pts: Vec::new(), last: s.last_used.slab.clone(), ask: Ask::Point }
    }
    fn settings(&self, s: &mut Session) {
        let styled = s.doc().ok().and_then(|d| styles::named(d, &self.last.style).ok()).map(|st| st.thickness());
        let t = styled.or(self.last.thickness_mm).unwrap_or_else(|| self.last.kind.default_thickness_mm());
        s.echo(format!(
            "Current settings: Kind = {}, Thickness = {t:.0} mm, Elevation = {:.2} m",
            self.last.kind.name(),
            self.last.elevation_mm / 1000.0
        ));
        if !self.last.style.is_empty() {
            s.echo(format!("Slab style: {}", self.last.style));
        }
        if self.last.kind == SlabKind::Roof && self.last.overhang_mm > 0.0 {
            s.echo(format!("Overhang: {:.0} mm", self.last.overhang_mm));
        }
    }
    fn finish(&mut self, s: &mut Session, outline: Vec<Vec2>) -> Result<Step> {
        // A style of another drawing is not in this one.
        if !self.last.style.is_empty() && styles::named(s.doc()?, &self.last.style).is_err() {
            self.last.style.clear();
        }
        let p = new_slab(s, &self.last, outline)?;
        if let Err(e) = p.validate() {
            s.echo(e.to_string());
            return Ok(Step::Continue);
        }
        s.last_used.slab = self.last.clone();
        let (_, area, volume) = add_slab(s, s.current_common(), p)?;
        s.echo(format!("Slab: {area:.1} m², {volume:.2} m³"));
        Ok(Step::Done)
    }
    fn option(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, i, text.as_deref()) {
            (Ask::Object, Input::Pick(hs), _) => {
                let Some(&h) = hs.first() else { return Ok(Step::Continue) };
                match super::hvac::polyline_outline(s.doc()?, h) {
                    Ok(outline) => return self.finish(s, outline),
                    Err(e) => {
                        s.echo(e.to_string());
                        return Ok(Step::Continue);
                    }
                }
            }
            (Ask::Kind, _, Some(t)) => {
                self.last.kind = SlabKind::parse(t).ok_or_else(|| other("Choose Floor, Roof or Foundation."))?;
                self.last.thickness_mm = None;
            }
            (Ask::Thickness, _, Some(t)) => {
                self.last.style.clear();
                self.last.thickness_mm =
                    Some(t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 10.0).ok_or_else(|| other("Requires a thickness in mm."))?);
            }
            (Ask::Elevation, _, Some(t)) => {
                self.last.elevation_mm =
                    t.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| other("Requires an elevation in metres."))? * 1000.0;
            }
            (Ask::Style, _, Some(t)) => {
                let t = t.trim();
                if t.is_empty() || t.eq_ignore_ascii_case("none") {
                    self.last.style.clear();
                } else {
                    match styles::named(s.doc()?, t) {
                        Ok(st) => {
                            if cadcraft_doc::ColdPanel::for_ceiling(&st) {
                                self.last.kind = SlabKind::Roof;
                            }
                            self.last.style = st.name;
                        }
                        Err(_) => {
                            let names: Vec<String> = s.doc()?.available_slab_styles().into_iter().map(|st| st.name).collect();
                            s.echo(format!("Slab styles: {}", names.join(", ")));
                            return Ok(Step::Continue);
                        }
                    }
                }
            }
            (Ask::Overhang, _, Some(t)) => {
                let v = super::design::parse_number(t).filter(|v| (0.0..=cadcraft_doc::MAX_OVERHANG_MM).contains(v));
                self.last.overhang_mm = v.ok_or_else(|| other("Requires an overhang of 0 to 5000 mm."))?;
            }
            (Ask::Walls, Input::Point(q), _) => match room_outline_at(s, q) {
                Ok(outline) => return self.finish(s, outline),
                Err(e) => {
                    s.echo(e.to_string());
                    return Ok(Step::Continue);
                }
            },
            (Ask::Object | Ask::Walls, Input::Enter | Input::Cancel, _) => {}
            _ => return Ok(Step::Continue),
        }
        self.ask = Ask::Point;
        self.settings(s);
        Ok(Step::Continue)
    }
}

impl Interactive for SlabAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "SLABADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Object => return Prompt::new("Select a closed polyline", Accept::SELECT),
            Ask::Walls => return Prompt::new("Click inside a room closed by walls", Accept::POINT),
            Ask::Kind => {
                return Prompt::new("Enter slab kind", super::curves::KW).kw(&["Floor", "Roof", "Foundation"]).default(self.last.kind.name());
            }
            Ask::Thickness => {
                let t = self.last.thickness_mm.unwrap_or_else(|| self.last.kind.default_thickness_mm());
                return Prompt::new("Enter thickness (mm)", Accept::NUMBER).default(format!("{t:.0}"));
            }
            Ask::Elevation => {
                return Prompt::new("Enter elevation of the top (m)", Accept::NUMBER).default(format!("{:.2}", self.last.elevation_mm / 1000.0));
            }
            Ask::Style => {
                let now = if self.last.style.is_empty() { "None" } else { &self.last.style };
                return Prompt::new("Enter slab style name", Accept::TEXT).kw(&["None"]).default(now);
            }
            Ask::Overhang => return Prompt::new("Enter the overhang (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.overhang_mm)),
            Ask::Point => {}
        }
        let last = self.pts.last().copied();
        match self.pts.len() {
            0 => {
                let p = Prompt::new("Specify first point of slab", Accept::POINT);
                if self.last.kind == SlabKind::Roof {
                    p.kw(&["Walls", "OBject", "Kind", "STyle", "Thickness", "OVerhang", "Elevation"])
                } else {
                    p.kw(&["Walls", "OBject", "Kind", "STyle", "Thickness", "Elevation"])
                }
            }
            1 | 2 => Prompt::new("Specify next point", Accept::POINT).kw(&["Undo"]).base_opt(last),
            _ => Prompt::new("Specify next point", Accept::POINT).kw(&["Close", "Undo"]).base_opt(last),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != Ask::Point {
            return self.option(s, i);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "OBject" => self.ask = Ask::Object,
                    "Walls" => self.ask = Ask::Walls,
                    "Kind" => self.ask = Ask::Kind,
                    "Thickness" => self.ask = Ask::Thickness,
                    "Elevation" => self.ask = Ask::Elevation,
                    "STyle" => self.ask = Ask::Style,
                    "OVerhang" => self.ask = Ask::Overhang,
                    "Undo" => {
                        self.pts.pop();
                    }
                    "Close" if self.pts.len() >= 3 => return self.finish(s, self.pts.clone()),
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                if self.pts.len() < MAX_SLAB_VERTICES && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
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
