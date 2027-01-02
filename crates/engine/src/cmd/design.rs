//! Design objects in plan: CEILINGADD draws the grid of a false ceiling over a room, STAIRADD a straight stair, RAILADD a railing, DESIGNEDIT changes
//! them. The tile centres of a ceiling grid are where a diffuser or a luminaire of the false ceiling is put (`ceilingSnap` of the air terminals and of the
//! electrical devices).

use cadcraft_doc::{CeilingParams, Handle, HvacUnits, RailParams, StairParams, ceiling_of, rail_of, stair_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Most objects one command draws or changes, and most vertices of an outline or a path.
const MAX_OBJECTS: usize = 10_000;
const MAX_POINTS: usize = cadcraft_doc::MAX_DESIGN_VERTICES;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("ceilingadd", "Ceiling", run_ceilingadd)
            .menu(&["Draw", "Architecture", "Ceiling"])
            .params(concat!(
                "{points (3 or more) | handle (a closed polyline) | inside ([x, y]: a point in a room closed by walls) | space (a room of the HVAC tab: its outline), tile? (\"600x600\", \"1200x600\"…, mm), angle? (degrees), \
                 elevation? (m, the underside of the false ceiling; else the height chosen for the room below, else 2.60. The rooms below take it), ",
                super::ceiling::build_doc!(),
                ", name?, labelHeight? (mm)} → {handle, tiles: {whole, cut}, areaM2}",
            ))
            .interactive(|s| Ok(Box::new(CeilingAddM::new(s, false)))),
        CommandSpec::new("soffitadd", "Soffit", run_soffitadd)
            .menu(&["Draw", "Architecture", "Soffit"])
            .params(concat!(
                "{points (3 or more) | handle (a closed polyline) | inside ([x, y]: a point in a room closed by walls), elevation? (m: its underside, default 2.60), ",
                super::roofedge::soffit_doc!(),
                ", angle? (degrees: the way of the boards, default the first side), name?, labelHeight? (mm)} → {handle, areaM2}: the underside of a porch, a canopy or a balcony; \
                 the one of a roof comes with it (roofedit)",
            ))
            .interactive(|s| Ok(Box::new(CeilingAddM::new(s, true)))),
        CommandSpec::new("stairadd", "Stair", run_stairadd)
            .menu(&["Draw", "Architecture", "Stair"])
            .params(
                "{at ([x, y]: the middle of the first riser), angle? (degrees: the way up along the flight), rise? (mm, floor to floor, default 3000), riserMax? (mm, default 180), \
                 going? (mm, default 280), width? (mm, default 1000), up? (false: the arrow points down), elevation? (m, the lower floor), \
                 shape? (straight|quarter|half|twoQuarters|spiral), right? (turns right on the way up), flights? ([risers of each flight]), landing? (mm, 0 for none), winders? (turning steps in a corner, 0 for a landing), \
                 well? (mm between two flights, or the post of a spiral), spiral? (degrees), build? (slab|sides|centre), tread? (solid|grating|chequer|wood|stone), treadThickness?, nosing? (mm), openRisers?, finish?, \
                 railLeft?, railRight?, railHeight?, railSpacing? (mm), railing? ({what RAILADD takes for its make}), name?, labelHeight? (mm)} \
                 → {handle, risers, riser (mm), run (mm), comfortable (Blondel: 2 riser + going within 600 to 650 mm)}",
            )
            .interactive(|s| Ok(Box::new(StairAddM::new(s)))),
        CommandSpec::new("ceilingsetup", "Ceiling Settings", run_ceilingsetup).params(concat!(
            "{tile? (\"600x600\"…, mm), elevation? (m), ",
            super::ceiling::build_doc!(),
            "}: what the next ceiling drawn by hand is → {}",
        )),
        CommandSpec::new("soffitsetup", "Soffit Settings", run_soffitsetup).params(concat!(
            "{elevation? (m), ",
            super::roofedge::soffit_doc!(),
            "}: what the next soffit is → {}",
        )),
        CommandSpec::new("designedit", "Edit Design Object", run_designedit).params(concat!(
            "{handle | handles: ceiling grids, stairs or railings, name?, elevation? (m; the rooms under a ceiling take it), showLabel?; ceiling: tile? (\"600x1200\"), angle? (degrees), and for a soffit soffitKind?, soffitColour?, soffitBoard?, soffitVent? as SOFFITADD, for a ceiling ",
            super::ceiling::build_doc!(),
            "; stair: rise?, riserMax?, going?, width?, up?, and all STAIRADD takes for its make; \
             railing: height?, postSpacing?, rise? (mm), and all RAILADD takes for its make} → {changed}",
        )),
    ]
}

/// What STAIRADD remembers between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignLastUsed {
    /// The tile of a ceiling grid, mm, and the height of the false ceiling, mm.
    pub tile_mm: (f64, f64),
    pub ceiling_mm: f64,
    /// A stair's rise, riser, tread and width, mm.
    pub rise_mm: f64,
    pub riser_max_mm: f64,
    pub going_mm: f64,
    pub width_mm: f64,
    /// What the last stair was made of.
    pub stair_style: cadcraft_doc::StairStyle,
    /// What the next railing, fence and pergola drawn by hand are (RAILSETUP, FENCESETUP, PERGOLASETUP), each on a short path for its picture.
    pub rail: cadcraft_doc::RailParams,
    pub fence: cadcraft_doc::FenceParams,
    pub pergola: cadcraft_doc::PergolaParams,
    /// What the next walkway, crossover, platform (WALKWAYSETUP…) and way up (WALKWAYACCESSSETUP) drawn by hand are.
    pub walkway: cadcraft_doc::WalkParams,
    pub crossover: cadcraft_doc::WalkParams,
    pub platform: cadcraft_doc::WalkParams,
    pub access: cadcraft_doc::WalkAccess,
    /// What the next curtain wall is (CURTAINSETUP), on a short façade for its picture.
    pub curtain: cadcraft_doc::CurtainParams,
    /// How far a casing traced goes under its ceiling and the room left round a duct boxed in (CEILINGCASINGSETUP), and the side of a hatch
    /// (CEILINGHATCHSETUP), mm.
    pub casing_drop_mm: f64,
    pub casing_gap_mm: f64,
    pub hatch_mm: f64,
    /// What the next gate is, and whether it keeps that look in a fence.
    pub gate: cadcraft_doc::GateSpec,
    pub gate_own_look: bool,
    /// A roof's slope, degrees, and the kind of the last one.
    pub roof_pitch_deg: f64,
    pub roof_pitch_unit: cadcraft_doc::PitchUnit,
    pub roof_kind: cadcraft_doc::RoofKind,
    /// How far the last roof stood out beyond its walls, mm.
    pub roof_overhang_mm: f64,
    /// The gutters, the boards and the soffit of the last roof, and the make of the last soffit drawn by itself.
    pub roof_trim: Option<cadcraft_doc::RoofTrim>,
    pub soffit: cadcraft_doc::SoffitFinish,
    /// What the last ceiling drawn by hand was made of; `None`: tiles on a grid.
    pub ceiling: Option<cadcraft_doc::CeilingBuild>,
    /// Which line a curtain wall's points are (Tab): the middle of its frame or a face.
    pub curtain_justification: super::structure::RunJust,
}

impl Default for DesignLastUsed {
    fn default() -> Self {
        DesignLastUsed {
            tile_mm: (600.0, 600.0),
            ceiling_mm: 2600.0,
            rise_mm: 3000.0,
            riser_max_mm: 180.0,
            going_mm: 280.0,
            width_mm: 1000.0,
            stair_style: cadcraft_doc::StairStyle::default(),
            rail: cadcraft_doc::RailParams::new("G", sample_path(3600.0, 2400.0), Default::default()),
            fence: cadcraft_doc::FenceParams::new("CL", sample_path(5000.0, 2500.0), Default::default()),
            pergola: cadcraft_doc::PergolaParams::new("PG", 4000.0, 3000.0, Default::default()),
            walkway: super::walkway::sample(cadcraft_doc::WalkKind::Walkway),
            crossover: super::walkway::sample(cadcraft_doc::WalkKind::Crossover),
            platform: super::walkway::sample(cadcraft_doc::WalkKind::Platform),
            access: cadcraft_doc::WalkAccess::new(cadcraft_doc::AccessKind::Stair, "side1"),
            curtain: super::curtain::sample(),
            casing_drop_mm: 250.0,
            casing_gap_mm: 50.0,
            hatch_mm: 600.0,
            gate: cadcraft_doc::GateSpec::default(),
            gate_own_look: false,
            roof_pitch_deg: 30.0,
            roof_pitch_unit: cadcraft_doc::PitchUnit::Degrees,
            roof_kind: cadcraft_doc::RoofKind::Gable,
            roof_overhang_mm: 0.0,
            roof_trim: Some(cadcraft_doc::RoofTrim::usual()),
            soffit: cadcraft_doc::SoffitFinish::default(),
            ceiling: None,
            curtain_justification: super::structure::RunJust::Center,
        }
    }
}

/// A corner, mm: the path of an object shown before it is drawn.
pub(super) fn sample_path(long: f64, back: f64) -> Vec<Vec2> {
    vec![Vec2::ZERO, Vec2::new(long, 0.0), Vec2::new(long, back)]
}

pub(super) fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

pub(super) fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

pub(super) fn number(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

/// A slope, degrees: a number of degrees, or a text such as "35%" or "30°", whose sign becomes the unit it is written in.
pub(super) fn pitch(cmd: &str, p: &Value, key: &str, unit: &mut cadcraft_doc::PitchUnit) -> Result<Option<f64>> {
    let Some(t) = p.get(key).and_then(Value::as_str) else { return number(cmd, p, key) };
    let (deg, now) = unit.read(t).ok_or_else(|| bad(cmd, format!("`{key}` is a number of degrees, or a text such as \"35%\"")))?;
    *unit = now;
    Ok(Some(deg))
}

/// The unit `p` asks the slopes to be written in.
pub(super) fn pitch_unit(cmd: &str, p: &Value, unit: &mut cadcraft_doc::PitchUnit) -> Result<()> {
    use cadcraft_doc::PitchUnit;
    *unit = super::railing::word(cmd, p, "pitchUnit", PitchUnit::ALL, PitchUnit::parse)?.unwrap_or(*unit);
    Ok(())
}

pub(super) fn flag(cmd: &str, p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

/// A tile typed as "600x600", "600 x 1200", "60x120" (centimetres when a side is under 100) or a single side for a square one.
pub fn parse_tile(text: &str) -> Option<(f64, f64)> {
    let t = text.trim().to_ascii_lowercase().replace(['×', '*'], "x").replace(',', ".");
    let sides: Vec<f64> = t.split('x').map(|v| v.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0)).collect::<Option<_>>()?;
    // A side under 100 means the tile is told in centimetres (a tile is never that small in millimetres): both sides are.
    let k = if sides.iter().any(|v| *v < 100.0) { 10.0 } else { 1.0 };
    match sides[..] {
        [a] => Some((a * k, a * k)),
        [a, b] => Some((a * k, b * k)),
        _ => None,
    }
}

fn tile_param(cmd: &str, p: &Value) -> Result<Option<(f64, f64)>> {
    match p.get("tile") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) => parse_tile(t).map(Some).ok_or_else(|| bad(cmd, "`tile` is like \"600x600\" or \"600x1200\" (mm)")),
        Some(Value::Number(n)) => n.as_f64().map(|v| Some((v, v))).ok_or_else(|| bad(cmd, "`tile` is like \"600x600\"")),
        Some(_) => Err(bad(cmd, "`tile` is like \"600x600\" or \"600x1200\" (mm)")),
    }
}

pub(super) fn next_name(s: &Session, prefix: &str, name: impl Fn(&cadcraft_doc::Entity) -> Option<String>) -> Result<String> {
    let number = |e: &cadcraft_doc::Entity| name(e)?.strip_prefix(prefix)?.parse::<u32>().ok();
    let last = s.doc()?.model.iter().filter_map(|e| number(e)).max().unwrap_or(0);
    Ok(format!("{prefix}{}", last.saturating_add(1)))
}

/// An object drawn side by side: it is in the drawing from its first side on, and each point makes it longer.
#[derive(Default)]
pub(super) struct Growing(Option<Handle>);

impl Growing {
    /// The object, when it is still in the drawing.
    pub(super) fn current(&self, s: &Session) -> Option<Handle> {
        self.0.filter(|h| s.doc().is_ok_and(|d| d.entity(*h).is_some()))
    }

    /// Makes the object follow `path` (drawing coordinates): `add` draws it with its first side, `redo` draws it again along the path in its block's
    /// coordinates; it goes with its last side.
    pub(super) fn follow(
        &mut self,
        s: &mut Session,
        mut path: Vec<Vec2>,
        add: impl FnOnce(&mut Session, Vec<Vec2>) -> Result<Handle>,
        redo: impl FnOnce(&mut Session, Handle, Vec<Vec2>) -> Result<()>,
    ) -> Result<()> {
        let now = self.current(s);
        let Some(at) = path.first().copied().filter(|_| path.len() > 1) else {
            if let Some(h) = now {
                s.doc_mut()?.remove_entity(h);
            }
            self.0 = None;
            return Ok(());
        };
        let Some(h) = now else {
            self.0 = Some(add(s, path)?);
            return Ok(());
        };
        path.iter_mut().for_each(|p| *p -= at);
        redo(s, h, path)?;
        s.doc_mut()?.move_insert_to(h, at).map_err(doc_err)?;
        Ok(())
    }
}

/// Adds a ceiling at the height chosen for the rooms below, unless its own was `typed`; the rooms take the ceiling's.
fn add_ceiling(s: &mut Session, mut p: CeilingParams, typed: bool) -> Result<(Handle, cadcraft_doc::TileCount)> {
    if !typed && let Some(h) = super::ceilingheight::chosen_under(s, &p.outline)? {
        p.elevation_mm = h * 1000.0;
    }
    p.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_ceiling(&space, common, p).map_err(doc_err)?;
    super::ceilingheight::rooms_follow(s, h)?.into_iter().for_each(|m| s.echo(m));
    let tiles = s.doc()?.entity(h).and_then(|e| ceiling_of(e)).map(|c| c.tiles()).unwrap_or_default();
    Ok((h, tiles))
}

/// The outline of a ceiling or a soffit, as `p` gives it.
fn ceiling_outline(s: &Session, cmd: &str, p: &Value) -> Result<Vec<Vec2>> {
    Ok(if let Some(h) = super::curves::handle_param(p, "space") {
        s.doc()?.space_outline_world(h).ok_or_else(|| other("Select a room of the HVAC tab (a space)."))?
    } else if let Some(h) = super::curves::handle_param(p, "handle") {
        super::hvac::polyline_outline(s.doc()?, h)?
    } else if let Some(q) = p.get("inside").and_then(super::point_value) {
        super::slab::room_outline_at(s, q)?
    } else if let Some(Value::Array(raw)) = p.get("points") {
        if raw.len() > MAX_POINTS + 1 {
            return Err(bad(cmd, format!("a ceiling has at most {MAX_POINTS} points")));
        }
        let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
        let mut v = super::distinct_points(&pts.ok_or_else(|| bad(cmd, "`points` must be [x, y] points"))?);
        if v.len() > 3 && v.first().zip(v.last()).is_some_and(|(a, b)| a.near(*b, 1e-12)) {
            v.pop();
        }
        v
    } else {
        return Err(bad(
            cmd,
            "`points` (3 or more), `handle` (a closed polyline) or `space` (a room) or `inside` (a point in a room closed by walls) is required",
        ));
    })
}

fn run_ceilingadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilingadd";
    let outline = ceiling_outline(s, CMD, p)?;
    let mut last = DesignLastUsed::default();
    if let Some(t) = tile_param(CMD, p)? {
        last.tile_mm = t;
    }
    last.ceiling_mm = number(CMD, p, "elevation")?.map_or(last.ceiling_mm, |m| m * 1000.0);
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "FP", |e| ceiling_of(e).map(|p| p.name))?,
    };
    let mut c = CeilingParams::new(&name, outline, HvacUnits::of(s.doc()?));
    (c.tile_x_mm, c.tile_y_mm, c.elevation_mm) = (last.tile_mm.0, last.tile_mm.1, last.ceiling_mm);
    c.angle_deg = number(CMD, p, "angle")?.unwrap_or(0.0);
    c.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(c.label_height_mm);
    super::ceiling::change_build(CMD, p, &mut c)?;
    let typed = p.get("elevation").is_some_and(|v| !v.is_null());
    let (h, tiles) = add_ceiling(s, c, typed)?;
    super::ceiling::settle_new(s, h, super::ceiling::says_insulation(p))?;
    if !s.doc()?.entity(h).and_then(|e| ceiling_of(e)).is_some_and(|c| c.tiled()) {
        return Ok(json!({ "handle": h.hex(), "areaM2": tiles.area_m2 }));
    }
    Ok(json!({ "handle": h.hex(), "tiles": { "whole": tiles.whole, "cut": tiles.cut }, "areaM2": tiles.area_m2 }))
}

/// A soffit over `outline`: a ceiling lined with boards that go along its first side, unless `angle` says otherwise.
fn soffit(s: &Session, name: Option<&str>, outline: Vec<Vec2>, finish: cadcraft_doc::SoffitFinish) -> Result<CeilingParams> {
    let name = match name {
        Some(n) => n.to_string(),
        None => next_name(s, "SF", |e| ceiling_of(e).filter(|c| c.lining.is_some()).map(|c| c.name))?,
    };
    let along = outline.first().zip(outline.get(1)).map_or(0.0, |(a, b)| (*b - *a).angle().to_degrees());
    let mut c = CeilingParams::new(&name, outline, HvacUnits::of(s.doc()?));
    c.angle_deg = along;
    c.line_with(finish);
    Ok(c)
}

fn run_soffitadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "soffitadd";
    let outline = ceiling_outline(s, CMD, p)?;
    let mut finish = s.last_used.design.soffit.clone();
    super::roofedge::change_finish(CMD, p, &mut finish)?;
    let mut c = soffit(s, str_param(p, "name"), outline, finish)?;
    c.angle_deg = number(CMD, p, "angle")?.unwrap_or(c.angle_deg);
    c.elevation_mm = number(CMD, p, "elevation")?.map_or(c.elevation_mm, |m| m * 1000.0);
    c.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(c.label_height_mm);
    let typed = p.get("elevation").is_some_and(|v| !v.is_null());
    let (h, t) = add_ceiling(s, c, typed)?;
    Ok(json!({ "handle": h.hex(), "areaM2": t.area_m2 }))
}

/// The next ceiling over an invented room, under a slab: millimetres. `built`: never tiles, as for what is only put in plasterboard.
pub fn ceiling_sample(last: &DesignLastUsed, built: bool) -> CeilingParams {
    let mut c = CeilingParams::new("FP", sample_room(4200.0, 3000.0), HvacUnits::default());
    (c.tile_x_mm, c.tile_y_mm) = last.tile_mm;
    c.elevation_mm = last.ceiling_mm;
    c.build = last.ceiling.clone().or_else(|| built.then(cadcraft_doc::CeilingBuild::default));
    if let Some(b) = &mut c.build {
        b.above.support = cadcraft_doc::CeilingSupport::Concrete;
        b.above.under_mm = Some(c.elevation_mm + b.insulation_mm + 350.0);
    }
    c.settle();
    c
}

/// The next soffit, under an invented porch: millimetres.
pub fn soffit_sample(last: &DesignLastUsed) -> CeilingParams {
    let mut c = CeilingParams::new("SF", sample_room(3600.0, 1500.0), HvacUnits::default());
    c.elevation_mm = last.ceiling_mm;
    c.line_with(last.soffit.clone());
    c
}

fn sample_room(long: f64, wide: f64) -> Vec<Vec2> {
    vec![Vec2::ZERO, Vec2::new(long, 0.0), Vec2::new(long, wide), Vec2::new(0.0, wide)]
}

fn run_ceilingsetup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilingsetup";
    let mut last = s.last_used.design.clone();
    last.tile_mm = tile_param(CMD, p)?.unwrap_or(last.tile_mm);
    last.ceiling_mm = number(CMD, p, "elevation")?.map_or(last.ceiling_mm, |m| m * 1000.0);
    let mut tiled = ceiling_sample(&last, false);
    (tiled.build, tiled.tile_x_mm, tiled.tile_y_mm) = (None, last.tile_mm.0, last.tile_mm.1);
    tiled.validate().map_err(doc_err)?;
    let mut c = ceiling_sample(&last, false);
    super::ceiling::change_build(CMD, p, &mut c)?;
    c.validate().map_err(doc_err)?;
    last.ceiling = c.build.as_ref().map(super::ceiling::fresh).filter(|b| b.kind != cadcraft_doc::CeilingKind::Tiles);
    s.last_used.design = last;
    Ok(json!({}))
}

fn run_soffitsetup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "soffitsetup";
    let mut last = s.last_used.design.clone();
    super::roofedge::change_finish(CMD, p, &mut last.soffit)?;
    last.ceiling_mm = number(CMD, p, "elevation")?.map_or(last.ceiling_mm, |m| m * 1000.0);
    soffit_sample(&last).validate().map_err(doc_err)?;
    s.last_used.design = last;
    Ok(json!({}))
}

fn add_stair(s: &mut Session, p: StairParams, at: Vec2, rotation: f64) -> Result<Handle> {
    p.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_stair(&space, common, p, at, rotation).map_err(doc_err)
}

fn stair_from(s: &Session, last: &DesignLastUsed, name: &str) -> Result<StairParams> {
    let mut st = StairParams::new(name, HvacUnits::of(s.doc()?));
    (st.rise_mm, st.riser_max_mm, st.going_mm, st.width_mm) = (last.rise_mm, last.riser_max_mm, last.going_mm, last.width_mm);
    st.style = last.stair_style.clone();
    Ok(st)
}

fn run_stairadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "stairadd";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let mut last = DesignLastUsed::default();
    last.rise_mm = number(CMD, p, "rise")?.unwrap_or(last.rise_mm);
    last.riser_max_mm = number(CMD, p, "riserMax")?.unwrap_or(last.riser_max_mm);
    last.going_mm = number(CMD, p, "going")?.unwrap_or(last.going_mm);
    last.width_mm = number(CMD, p, "width")?.unwrap_or(last.width_mm);
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => next_name(s, "E", |e| stair_of(e).map(|p| p.name))?,
    };
    let mut st = stair_from(s, &last, &name)?;
    st.up = flag(CMD, p, "up")?.unwrap_or(true);
    st.elevation_mm = number(CMD, p, "elevation")?.map_or(0.0, |m| m * 1000.0);
    st.label_height_mm = number(CMD, p, "labelHeight")?.unwrap_or(st.label_height_mm);
    super::walkway::change_stair(CMD, p, &mut st.style)?;
    let angle = number(CMD, p, "angle")?.unwrap_or(0.0).to_radians();
    st.validate().map_err(doc_err)?;
    let (risers, riser, run, comfortable) = (st.risers(), st.riser_mm(), st.run_mm(), st.comfortable());
    let h = add_stair(s, st, at, angle)?;
    Ok(json!({ "handle": h.hex(), "risers": risers, "riser": riser, "run": run, "comfortable": comfortable }))
}

fn run_designedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "designedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} ceiling grids, stairs or railings")));
    }
    let tile = tile_param(CMD, p)?;
    let angle = number(CMD, p, "angle")?;
    let elevation = number(CMD, p, "elevation")?.map(|m| m * 1000.0);
    let (rise, riser_max, going, width) = (number(CMD, p, "rise")?, number(CMD, p, "riserMax")?, number(CMD, p, "going")?, number(CMD, p, "width")?);
    let (height, post_spacing) = (number(CMD, p, "height")?, number(CMD, p, "postSpacing")?);
    let (up, show) = (flag(CMD, p, "up")?, flag(CMD, p, "showLabel")?);
    let name = str_param(p, "name").map(|n| n.trim().to_string());
    enum Next {
        Ceiling(CeilingParams),
        Stair(StairParams),
        Rail(RailParams),
    }
    let mut next: Vec<(Handle, Next)> = Vec::with_capacity(hs.len());
    let (mut remember, mut made) = (None, None);
    for h in &hs {
        let e = s.doc()?.entity(*h).ok_or_else(|| other("Cannot find that object."))?;
        let wrong = |what: &str| bad(CMD, format!("`{what}` does not apply to this object"));
        if let Some(mut c) = ceiling_of(e) {
            if rise.is_some()
                || riser_max.is_some()
                || going.is_some()
                || width.is_some()
                || up.is_some()
                || height.is_some()
                || post_spacing.is_some()
                || super::railing::names_make(p)
                || super::railing::names_any(p, super::walkway::STAIR_KEYS)
            {
                return Err(wrong("rise, riserMax, going, width, up, height, postSpacing, or what a railing or a stair is made of"));
            }
            if let Some((x, y)) = tile {
                (c.tile_x_mm, c.tile_y_mm) = (x, y);
            }
            let soffit_keys = ["soffitKind", "soffitColour", "soffitBoard", "soffitVent"];
            match c.lining.take() {
                Some(_) if tile.is_some() => return Err(wrong("tile")),
                Some(mut f) => {
                    super::roofedge::change_finish(CMD, p, &mut f)?;
                    remember = Some(f.clone());
                    c.line_with(f);
                }
                None if c.build.is_none() && !super::ceiling::names_build(p) && super::railing::names_any(p, &soffit_keys) => {
                    return Err(wrong("what a soffit is made of"));
                }
                None => {}
            }
            if c.build.is_some() && !c.tiled() && (tile.is_some() || angle.is_some()) {
                return Err(wrong("tile, angle: its framework goes by what carries it"));
            }
            super::ceiling::change_build(CMD, p, &mut c)?;
            if let Some(b) = &c.build {
                made = Some(b.clone());
            }
            c.angle_deg = angle.unwrap_or(c.angle_deg);
            c.elevation_mm = elevation.unwrap_or(c.elevation_mm);
            c.show_label = show.unwrap_or(c.show_label);
            if let Some(n) = &name {
                c.name = n.clone();
            }
            c.validate().map_err(doc_err)?;
            next.push((*h, Next::Ceiling(c)));
        } else if let Some(mut st) = stair_of(e) {
            if tile.is_some()
                || angle.is_some()
                || height.is_some()
                || post_spacing.is_some()
                || super::railing::names_any(p, &["fill", "midRails", "mount", "openings"])
            {
                return Err(wrong("tile, angle, height, postSpacing, or what a railing is made of"));
            }
            super::walkway::change_stair(CMD, p, &mut st.style)?;
            st.rise_mm = rise.unwrap_or(st.rise_mm);
            st.riser_max_mm = riser_max.unwrap_or(st.riser_max_mm);
            st.going_mm = going.unwrap_or(st.going_mm);
            st.width_mm = width.unwrap_or(st.width_mm);
            st.up = up.unwrap_or(st.up);
            st.elevation_mm = elevation.unwrap_or(st.elevation_mm);
            st.show_label = show.unwrap_or(st.show_label);
            if let Some(n) = &name {
                st.name = n.clone();
            }
            st.validate().map_err(doc_err)?;
            next.push((*h, Next::Stair(st)));
        } else if let Some(mut r) = rail_of(e) {
            if tile.is_some()
                || angle.is_some()
                || riser_max.is_some()
                || going.is_some()
                || width.is_some()
                || up.is_some()
                || super::railing::names_any(p, super::walkway::STAIR_KEYS)
            {
                return Err(wrong("tile, angle, riserMax, going, width, up, or what a stair is made of"));
            }
            r.height_mm = height.unwrap_or(r.height_mm);
            r.post_spacing_mm = post_spacing.unwrap_or(r.post_spacing_mm);
            r.elevation_mm = elevation.unwrap_or(r.elevation_mm);
            r.rise_mm = rise.unwrap_or(r.rise_mm);
            super::railing::change_make(CMD, p, &mut r)?;
            r.show_label = show.unwrap_or(r.show_label);
            if let Some(n) = &name {
                r.name = n.clone();
            }
            r.validate().map_err(doc_err)?;
            next.push((*h, Next::Rail(r)));
        } else {
            return Err(other("Select ceiling grids, stairs or railings only."));
        }
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, n) in &next {
        match n {
            Next::Ceiling(c) => d.regenerate_ceiling(*h, c),
            Next::Stair(st) => d.regenerate_stair(*h, st),
            Next::Rail(r) => d.regenerate_rail(*h, r),
        }
        .map_err(doc_err)?;
    }
    if let Some(f) = remember {
        s.last_used.design.soffit = f;
    }
    if let Some(b) = made {
        s.last_used.design.ceiling = Some(super::ceiling::fresh(&b)).filter(|b| b.kind != cadcraft_doc::CeilingKind::Tiles);
    }
    if elevation.is_some() {
        for (h, _) in next.iter().filter(|(_, n)| matches!(n, Next::Ceiling(_))) {
            super::ceilingheight::rooms_follow(s, *h)?.into_iter().for_each(|m| s.echo(m));
        }
    }
    Ok(json!({ "changed": next.len() }))
}

pub(super) fn parse_number(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive forms
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum CeilingAsk {
    Point,
    Object,
    Room,
    Walls,
    Tile,
    Kind,
    Elevation,
    /// The height of the ceiling of the room just chosen.
    RoomHeight,
}

struct CeilingAddM {
    /// Whether it draws a soffit: boards in the place of tiles.
    soffit: bool,
    last: DesignLastUsed,
    /// Whether the height was typed in this command.
    typed: bool,
    /// The height chosen for the room picked, m, which the ceiling is offered.
    room_m: f64,
    pts: Vec<Vec2>,
    ask: CeilingAsk,
}

impl CeilingAddM {
    fn new(s: &Session, soffit: bool) -> Self {
        CeilingAddM { soffit, last: s.last_used.design.clone(), typed: false, room_m: 0.0, pts: Vec::new(), ask: CeilingAsk::Point }
    }
    fn settings(&self, s: &mut Session) {
        if self.soffit {
            let (kind, at) = (self.last.soffit.kind.label(), self.last.ceiling_mm / 1000.0);
            return s.echo(format!("Current settings: Material = {kind}, Underside = {at:.2} m"));
        }
        if let Some(b) = &self.last.ceiling {
            return s.echo(format!("Current settings: Ceiling = {}, Underside = {:.2} m", b.kind.label(), self.last.ceiling_mm / 1000.0));
        }
        s.echo(format!(
            "Current settings: Tile = {:.0} x {:.0} mm, Underside = {:.2} m",
            self.last.tile_mm.0,
            self.last.tile_mm.1,
            self.last.ceiling_mm / 1000.0
        ));
    }
    fn finish(&mut self, s: &mut Session, outline: Vec<Vec2>) -> Result<Step> {
        let mut c = if self.soffit {
            soffit(s, None, outline, self.last.soffit.clone())?
        } else {
            let name = next_name(s, "FP", |e| ceiling_of(e).map(|p| p.name))?;
            let mut c = CeilingParams::new(&name, outline, HvacUnits::of(s.doc()?));
            (c.tile_x_mm, c.tile_y_mm) = self.last.tile_mm;
            c.build = self.last.ceiling.clone();
            c.settle();
            c
        };
        c.elevation_mm = self.last.ceiling_mm;
        let name = c.name.clone();
        if let Err(e) = c.validate() {
            s.echo(e.to_string());
            return Ok(Step::Continue);
        }
        s.last_used.design = self.last.clone();
        let (h, t) = add_ceiling(s, c, self.typed)?;
        let at = s.doc()?.entity(h).and_then(|e| ceiling_of(e)).map_or(0.0, |c| c.elevation_mm / 1000.0);
        if self.soffit {
            s.echo(format!("Soffit {name}: {:.2} m², underside at {at:.2} m", t.area_m2));
            return Ok(Step::Done);
        }
        if self.last.ceiling.is_some() {
            s.echo(format!("Ceiling {name}: {:.2} m², underside at {at:.2} m", t.area_m2));
            super::ceiling::settle_new(s, h, false)?;
            return Ok(Step::Done);
        }
        s.echo(format!("Ceiling {name}: {} whole tiles, {} cut, {:.2} m², underside at {at:.2} m", t.whole, t.cut, t.area_m2));
        Ok(Step::Done)
    }
}

impl Interactive for CeilingAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        if self.soffit { "SOFFITADD" } else { "CEILINGADD" }
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            CeilingAsk::Object => return Prompt::new("Select a closed polyline", Accept::SELECT),
            CeilingAsk::Room => return Prompt::new("Select a room (a space)", Accept::SELECT),
            CeilingAsk::Walls => return Prompt::new("Click inside a room closed by walls", Accept::POINT),
            CeilingAsk::Tile if self.soffit => {
                return Prompt::new("Choose the material of the soffit", super::curves::KW)
                    .kw(&["Pvc", "Wood", "Aluminium", "PAnels", "Render"])
                    .default(self.last.soffit.kind.label());
            }
            CeilingAsk::Tile => {
                return Prompt::new("Enter the tile (mm, e.g. 600x600)", Accept::TEXT)
                    .default(format!("{:.0}x{:.0}", self.last.tile_mm.0, self.last.tile_mm.1));
            }
            CeilingAsk::Kind => {
                let words: Vec<&str> = super::ceiling::KINDS.iter().map(|k| k.0).collect();
                let now = self.last.ceiling.as_ref().map_or(cadcraft_doc::CeilingKind::Tiles, |b| b.kind);
                return Prompt::new("Choose how the ceiling is made", super::curves::KW).kw(&words).default(now.label());
            }
            CeilingAsk::Elevation => {
                return Prompt::new("Enter the height of the underside (m)", Accept::NUMBER).default(format!("{:.2}", self.last.ceiling_mm / 1000.0));
            }
            CeilingAsk::RoomHeight => {
                return Prompt::new("Enter the height of the underside (m)", Accept::NUMBER).default(format!("{:.2}", self.room_m));
            }
            CeilingAsk::Point => {}
        }
        let last = self.pts.last().copied();
        match self.pts.len() {
            0 if self.soffit => Prompt::new("Specify first corner of the soffit", Accept::POINT).kw(&["Walls", "OBject", "Material", "Elevation"]),
            0 => Prompt::new("Specify first corner of the ceiling", Accept::POINT).kw(&["Room", "Walls", "OBject", "Kind", "Tile", "Elevation"]),
            1 | 2 => Prompt::new("Specify next corner", Accept::POINT).kw(&["Undo"]).base_opt(last),
            _ => Prompt::new("Specify next corner", Accept::POINT).kw(&["Close", "Undo"]).base_opt(last),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, &i) {
            (CeilingAsk::Object, Input::Pick(hs)) => {
                let Some(&h) = hs.first() else { return Ok(Step::Continue) };
                return match super::hvac::polyline_outline(s.doc()?, h) {
                    Ok(o) => self.finish(s, o),
                    Err(e) => {
                        s.echo(e.to_string());
                        Ok(Step::Continue)
                    }
                };
            }
            (CeilingAsk::Room, Input::Pick(hs)) => {
                let Some(o) = hs.iter().find_map(|h| s.doc().ok()?.space_outline_world(*h)) else {
                    s.echo("Select a room of the HVAC tab (a space).");
                    return Ok(Step::Continue);
                };
                // The height of the room is offered; another can be typed.
                if !self.typed
                    && let Some(h) = super::ceilingheight::chosen_under(s, &o)?
                {
                    (self.pts, self.room_m, self.ask) = (o, h, CeilingAsk::RoomHeight);
                    return Ok(Step::Continue);
                }
                return self.finish(s, o);
            }
            (CeilingAsk::RoomHeight, Input::Cancel) => return Ok(Step::Cancel),
            (CeilingAsk::RoomHeight, _) => {
                match (&i, text.as_deref().and_then(parse_number)) {
                    (Input::Enter, _) => {}
                    (_, Some(v)) => (self.last.ceiling_mm, self.typed) = (v * 1000.0, true),
                    _ => {
                        s.echo("Requires a height in metres.");
                        return Ok(Step::Continue);
                    }
                }
                return self.finish(s, self.pts.clone());
            }
            (CeilingAsk::Walls, Input::Point(q)) => {
                return match super::slab::room_outline_at(s, *q) {
                    Ok(o) => self.finish(s, o),
                    Err(e) => {
                        s.echo(e.to_string());
                        Ok(Step::Continue)
                    }
                };
            }
            (CeilingAsk::Tile, _) if self.soffit => {
                if let Some(k) = text.as_deref().and_then(cadcraft_doc::SoffitKind::parse) {
                    let f = &mut self.last.soffit;
                    (f.kind, f.colour) = (k, k.usual_colour().into());
                }
                self.ask = CeilingAsk::Point;
                self.settings(s);
                return Ok(Step::Continue);
            }
            (CeilingAsk::Kind, _) => {
                if let Some((_, k)) = text.as_deref().and_then(|t| super::ceiling::KINDS.iter().find(|k| k.0.eq_ignore_ascii_case(t))) {
                    let b = self.last.ceiling.take().unwrap_or_default();
                    self.last.ceiling = (*k != cadcraft_doc::CeilingKind::Tiles).then_some(cadcraft_doc::CeilingBuild { kind: *k, ..b });
                }
                self.ask = CeilingAsk::Point;
                self.settings(s);
                return Ok(Step::Continue);
            }
            (CeilingAsk::Tile, _) => {
                match text.as_deref().and_then(parse_tile) {
                    Some(t) => self.last.tile_mm = t,
                    None => s.echo("Requires a tile like 600x600 or 600x1200 (mm)."),
                }
                self.ask = CeilingAsk::Point;
                self.settings(s);
                return Ok(Step::Continue);
            }
            (CeilingAsk::Elevation, _) => {
                match text.as_deref().and_then(parse_number) {
                    Some(v) => (self.last.ceiling_mm, self.typed) = (v * 1000.0, true),
                    None => s.echo("Requires a height in metres."),
                }
                self.ask = CeilingAsk::Point;
                self.settings(s);
                return Ok(Step::Continue);
            }
            (CeilingAsk::Object | CeilingAsk::Room | CeilingAsk::Walls, Input::Enter | Input::Cancel) => {
                self.ask = CeilingAsk::Point;
                return Ok(Step::Continue);
            }
            (CeilingAsk::Object | CeilingAsk::Room | CeilingAsk::Walls, _) => return Ok(Step::Continue),
            _ => {}
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Room" => self.ask = CeilingAsk::Room,
                    "Walls" => self.ask = CeilingAsk::Walls,
                    "OBject" => self.ask = CeilingAsk::Object,
                    "Tile" | "Material" => self.ask = CeilingAsk::Tile,
                    "Kind" => self.ask = CeilingAsk::Kind,
                    "Elevation" => self.ask = CeilingAsk::Elevation,
                    "Undo" => {
                        self.pts.pop();
                    }
                    "Close" if self.pts.len() >= 3 => return self.finish(s, self.pts.clone()),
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
            Input::Enter if self.pts.len() >= 3 => self.finish(s, self.pts.clone()),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        if self.pts.is_empty() || self.ask != CeilingAsk::Point {
            return Vec::new();
        }
        let mut pts = self.pts.clone();
        pts.push(c);
        pts.push(self.pts[0]);
        pts.windows(2).map(|w| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: w[0].to3(0.0), b: w[1].to3(0.0) })).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StairAsk {
    Start,
    Direction,
    Rise,
    Width,
    Going,
    Shape,
    Build,
}

/// The shapes and the makes of a stair as they are typed.
const SHAPES: [(&str, cadcraft_doc::StairShape); 5] = [
    ("Straight", cadcraft_doc::StairShape::Straight),
    ("Quarter", cadcraft_doc::StairShape::Quarter),
    ("Half", cadcraft_doc::StairShape::Half),
    ("Two", cadcraft_doc::StairShape::TwoQuarters),
    ("SPiral", cadcraft_doc::StairShape::Spiral),
];
const BUILDS: [(&str, cadcraft_doc::StairBuild); 3] =
    [("Concrete", cadcraft_doc::StairBuild::Slab), ("Sides", cadcraft_doc::StairBuild::Sides), ("Middle", cadcraft_doc::StairBuild::Centre)];

struct StairAddM {
    last: DesignLastUsed,
    start: Option<Vec2>,
    ask: StairAsk,
}

impl StairAddM {
    fn new(s: &Session) -> Self {
        StairAddM { last: s.last_used.design.clone(), start: None, ask: StairAsk::Start }
    }
    fn settings(&self, s: &mut Session) {
        s.echo(format!(
            "Current settings: Rise = {:.0} mm, Riser = {:.0} mm at most, Tread = {:.0} mm, Width = {:.0} mm",
            self.last.rise_mm, self.last.riser_max_mm, self.last.going_mm, self.last.width_mm
        ));
    }
}

impl Interactive for StairAddM {
    fn name(&self) -> &'static str {
        "STAIRADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            StairAsk::Rise => Prompt::new("Enter the height to climb (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.rise_mm)),
            StairAsk::Width => Prompt::new("Enter the width of the flight (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.width_mm)),
            StairAsk::Going => Prompt::new("Enter the depth of a tread (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.going_mm)),
            StairAsk::Direction => Prompt::new("Specify a point along the way up", Accept::POINT).base_opt(self.start),
            StairAsk::Start => {
                Prompt::new("Specify the middle of the first riser", Accept::POINT).kw(&["Rise", "Width", "Going", "Shape", "Turn", "Build"])
            }
            StairAsk::Shape => Prompt::new("Choose the shape of the stair", Accept::TEXT).kw(&SHAPES.map(|x| x.0)),
            StairAsk::Build => Prompt::new("Choose what carries the steps", Accept::TEXT).kw(&BUILDS.map(|x| x.0)),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        if matches!(self.ask, StairAsk::Rise | StairAsk::Width | StairAsk::Going) {
            match (text.as_deref().and_then(parse_number), self.ask) {
                (Some(v), StairAsk::Rise) => self.last.rise_mm = v,
                (Some(v), StairAsk::Width) => self.last.width_mm = v,
                (Some(v), StairAsk::Going) => self.last.going_mm = v,
                _ => s.echo("Requires a number of millimetres."),
            }
            self.ask = StairAsk::Start;
            self.settings(s);
            return Ok(Step::Continue);
        }
        if matches!(self.ask, StairAsk::Shape | StairAsk::Build) {
            let said = text.unwrap_or_default();
            let st = &mut self.last.stair_style;
            if let Some(x) = SHAPES.iter().find(|x| self.ask == StairAsk::Shape && x.0.eq_ignore_ascii_case(&said)) {
                st.shape = x.1;
            }
            if let Some(x) = BUILDS.iter().find(|x| self.ask == StairAsk::Build && x.0.eq_ignore_ascii_case(&said)) {
                super::walkway::change_stair("stairadd", &json!({ "build": x.1.id() }), st)?;
            }
            self.ask = StairAsk::Start;
            return Ok(Step::Continue);
        }
        match (self.ask, i) {
            (StairAsk::Start, Input::Keyword(k)) => {
                match k.as_str() {
                    "Rise" => self.ask = StairAsk::Rise,
                    "Width" => self.ask = StairAsk::Width,
                    "Going" => self.ask = StairAsk::Going,
                    "Shape" => self.ask = StairAsk::Shape,
                    "Build" => self.ask = StairAsk::Build,
                    "Turn" => {
                        let st = &mut self.last.stair_style;
                        st.right = !st.right;
                        s.echo(if st.right { "The stair turns right on the way up." } else { "The stair turns left on the way up." });
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            (StairAsk::Start, Input::Point(p)) => {
                self.start = Some(p);
                self.ask = StairAsk::Direction;
                Ok(Step::Continue)
            }
            (StairAsk::Direction, Input::Point(p)) => {
                let Some(start) = self.start else { return Ok(Step::Cancel) };
                if start.near(p, 1e-9) {
                    s.echo("Specify a point away from the first riser.");
                    return Ok(Step::Continue);
                }
                let name = next_name(s, "E", |e| stair_of(e).map(|p| p.name))?;
                let st = stair_from(s, &self.last, &name)?;
                let (risers, riser, comfortable) = (st.risers(), st.riser_mm(), st.comfortable());
                match add_stair(s, st, start, (p - start).angle()) {
                    Ok(_) => {
                        s.last_used.design = self.last.clone();
                        s.echo(format!("Stair {name}: {risers} risers of {riser:.0} mm"));
                        if !comfortable {
                            s.echo("Blondel: 2 riser + tread is not within 600 to 650 mm.");
                        }
                        Ok(Step::Done)
                    }
                    Err(e) => {
                        s.echo(e.to_string());
                        Ok(Step::Continue)
                    }
                }
            }
            (_, Input::Enter | Input::Cancel) => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The flight with its treads: on the cursor going right before the first riser, then from it towards the cursor.
        let (at, angle) = match (self.ask, self.start) {
            (StairAsk::Start, _) => (c, 0.0),
            (StairAsk::Direction, Some(start)) if !start.near(c, 1e-9) => (start, (c - start).angle()),
            _ => return Vec::new(),
        };
        let Ok(mut st) = stair_from(s, &self.last, "E") else { return Vec::new() };
        st.show_label = false;
        st.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, angle)).unwrap_or_default()
    }
}
