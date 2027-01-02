//! Timber and steel roof frames: ROOFFRAMEADD puts one under a roof, over a room or between points, ROOFFRAMEEDIT changes the ones drawn, ROOFFRAMECHECK gives the
//! study of one, ROOFFRAMEELEVATION draws a truss of it seen straight on, ROOFFRAMENOTE writes its calculation note, ROOFFRAMECOVER lays the roof on it.

use cadcraft_doc::{
    BuildingUse, FrameCover, FrameModel, FrameParams, FramePart, FrameSection, FrameStudy, FrameValley, FrameWing, Handle, HvacUnits, RoofKind,
    RoofParams, SnowZone, SoilClass, Terrain, TimberClass, WallJustification, WindRegion, frame_climate, frame_note, frame_of, roof_of, wall_of,
};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number, other, pitch, pitch_unit};
use super::railing::word;
use super::walkway::numbers;
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_OBJECTS: usize = 1000;
const NOTE: &str = "roofframenote";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("roofframeadd", "Roof Frame", run_add)
            .menu(&["Draw", "Architecture", "Roof Frame"])
            .params(
                "{roof (the handle of a rectangular roof) | inside ([x, y]: a point under a roof, or in a rectangular room closed by walls) | points ([a, b, c]: a and b on the axis of the first \
                 wall, along the ridge, c on the axis of the other one), the settings of roofframeedit} → {handle, span, length (mm), study}",
            )
            .interactive(|_| Ok(Box::new(FrameAddM::default()))),
        CommandSpec::new("roofframeedit", "Edit Roof Frame", run_edit).params(
            "{handle | handles: roof frames, model? (traditional, collar, trussedW, trussedLoft, mono, portal and steelTruss in steel), span?, length? (mm: between the axes of the walls, along the ridge), pitchUnit? (degrees or percent: how the slopes are written), pitch? (degrees, or a text such as \"35%\"), overhang? (mm, \
     seen from above), gableOverhang? (mm: past the axis of a gable wall), valley? (none, start, end: the end that runs onto the slope of the next roof), valleyPitch? \
     (degrees: the slope of that roof, null: the same), wingSpan? (mm: between the walls of a wing that runs onto this frame, 0: none; set by itself when the frame of the wing is drawn), \
     wingPitch? (degrees), wingPurlins? (on each slope of the wing), trussHeight? (mm: a steel truss over its posts), elevation? (m: the top of the walls or of the posts above the floor), wallHeight? (mm: above the ground, for the wind), hipped? (four slopes), spacing? (mm: the most between two \
     trusses), trussesAt? ([mm]: their places along the ridge, empty: evenly spaced), purlins? (on each slope, between the wall and the ridge), rafterSpacing? (mm), uprightPurlins?, \
     loftHeight?, loftWidth? (mm), department? (33, 2A: sets the snow and the wind; null: none), snowZone? (A1, A2, B1, B2, C1, C2, D, E), altitude? (m), snowGuards?, windRegion? (1 to 4), \
     terrain? (0, II, IIIa, IIIb, IV), relief? (1 on flat land), openDoor?, cover? (tiles, smallPlain, largePlain, barrel, slate, zinc, steel), insulation? (mm), ceiling?, solar?, \
     hung? (kg/m²), fire? (0, 15 or 30 min), seismicZone? (1 to 5), soil? (A to E), building? (1 to 4), timber? (C18, C24, C30), target? (0.3 to 1: the strength a chosen section uses at \
     most), sections? ({part: \"75x225\", \"IPE 200\", \"80x80x4\" or \"D20\", or null to let the tool choose}, the parts being principal, tie, kingPost, strut, stud, web, \
     collar, purlin, rafter, hip, post, brace), name?, showLabel?, \
     labelHeight? (mm)} → {changed, study (of the first)}: the sections not chosen by hand are worked out again, and a roof laid on the frame follows it",
        ),
        CommandSpec::new("roofframecheck", "Check Roof Frame", run_check).params(
            "{handle} → {holds, sections: [{part, section, used, by, when}], joints: [{name, count, force, unit, fix, size, used, ok}], bearing (kN), snow, wind (kN/m²), bend (mm), warnings}: sized in \
             advance, an engineer checks it before anything is ordered",
        ),
        CommandSpec::new("roofframeelevation", "Roof Frame Elevation", run_elevation)
            .menu(&["Draw", "Architecture", "Roof Frame Elevation"])
            .params("{handle, at ([x, y]: the top of the first wall)} → {handle}: a truss seen straight on, with its sections; a picture made now, it does not follow later changes")
            .interactive(|s| Ok(Box::new(ElevationM { frame: s.selection().into_iter().find(|h| frame(s, *h).is_ok()) }))),
        CommandSpec::new(NOTE, "Roof Frame Calculation Note", run_note)
            .params("{handle, path (the .xlsx file to write), lang?: fr|en} → {path}: the sections, the assumptions, the joints and the timber of the frame"),
        CommandSpec::new("roofframecover", "Lay the Roof on the Frame", run_cover)
            .params("{handle} → {roofs}: the roofs over the frame take its slope and lie on its rafters"),
        CommandSpec::new("roofframesetup", "Roof Frame Settings", run_setup)
            .params("{the settings of roofframeedit; span and length are those of its example}: what the next roof frame is → {study}: that of the example"),
    ]
}

/// What the parameters say of a frame, the rest as it is; its sections are chosen again.
fn change(cmd: &str, p: &Value, f: &mut FrameParams) -> Result<FrameStudy> {
    if let Some(m) = word(cmd, p, "model", FrameModel::ALL, FrameModel::parse)? {
        f.take_model(m);
    }
    match p.get("department") {
        None => {}
        Some(Value::Null) => f.department = None,
        Some(v) => {
            let code = v.as_str().map(str::trim).unwrap_or_default();
            let Some((snow, wind)) = frame_climate(code) else { return Err(bad(cmd, "`department` is a code such as 33 or 2A")) };
            (f.department, f.snow_zone, f.wind_region) = (Some(code.to_ascii_uppercase()), snow, wind);
        }
    }
    for (key, v) in [
        ("span", &mut f.span_mm),
        ("length", &mut f.length_mm),
        ("overhang", &mut f.overhang_mm),
        ("gableOverhang", &mut f.gable_mm),
        ("trussHeight", &mut f.truss_height_mm),
        ("wallHeight", &mut f.eaves_mm),
        ("spacing", &mut f.spacing_mm),
        ("rafterSpacing", &mut f.rafter_mm),
        ("loftHeight", &mut f.loft_height_mm),
        ("loftWidth", &mut f.loft_width_mm),
        ("altitude", &mut f.altitude_m),
        ("relief", &mut f.relief),
        ("insulation", &mut f.insulation_mm),
        ("hung", &mut f.hung_kg_m2),
        ("fire", &mut f.fire_min),
        ("target", &mut f.target),
        ("labelHeight", &mut f.label_height_mm),
    ] {
        *v = number(cmd, p, key)?.unwrap_or(*v);
    }
    f.pitch_deg = pitch(cmd, p, "pitch", &mut f.pitch_unit)?.unwrap_or(f.pitch_deg);
    f.valley = word(cmd, p, "valley", FrameValley::ALL, FrameValley::parse)?.unwrap_or(f.valley);
    if p.get("valleyPitch").is_some() {
        f.valley_pitch_deg = pitch(cmd, p, "valleyPitch", &mut f.pitch_unit)?;
    }
    let mut w = f.wing.unwrap_or(FrameWing { span_mm: 0.0, pitch_deg: f.pitch_deg, purlins: f.purlins });
    w.span_mm = number(cmd, p, "wingSpan")?.unwrap_or(w.span_mm);
    w.pitch_deg = pitch(cmd, p, "wingPitch", &mut f.pitch_unit)?.unwrap_or(w.pitch_deg);
    pitch_unit(cmd, p, &mut f.pitch_unit)?;
    w.purlins = number(cmd, p, "wingPurlins")?.map_or(w.purlins, |n| n.round().clamp(0.0, 1000.0) as u32);
    f.wing = (w.span_mm != 0.0).then_some(w);
    // Another spacing gives back evenly spaced trusses.
    if number(cmd, p, "spacing")?.is_some() {
        f.trusses_at_mm.clear();
    }
    f.elevation_mm = number(cmd, p, "elevation")?.map_or(f.elevation_mm, |m| m * 1000.0);
    if let Some(n) = number(cmd, p, "purlins")? {
        f.purlins = n.round().clamp(0.0, 1000.0) as u32;
    }
    if let Some(n) = number(cmd, p, "seismicZone")? {
        f.seismic_zone = n.round().clamp(0.0, 9.0) as u8;
    }
    if let Some(at) = numbers(cmd, p, "trussesAt")? {
        f.trusses_at_mm = at;
    }
    for (key, v) in [
        ("hipped", &mut f.hipped),
        ("uprightPurlins", &mut f.upright_purlins),
        ("snowGuards", &mut f.snow_guards),
        ("openDoor", &mut f.open_door),
        ("ceiling", &mut f.ceiling),
        ("solar", &mut f.solar),
        ("showLabel", &mut f.show_label),
    ] {
        *v = flag(cmd, p, key)?.unwrap_or(*v);
    }
    f.snow_zone = word(cmd, p, "snowZone", SnowZone::ALL, SnowZone::parse)?.unwrap_or(f.snow_zone);
    f.wind_region = word(cmd, p, "windRegion", WindRegion::ALL, WindRegion::parse)?.unwrap_or(f.wind_region);
    f.terrain = word(cmd, p, "terrain", Terrain::ALL, Terrain::parse)?.unwrap_or(f.terrain);
    f.cover = word(cmd, p, "cover", FrameCover::ALL, FrameCover::parse)?.unwrap_or(f.cover);
    f.soil = word(cmd, p, "soil", SoilClass::ALL, SoilClass::parse)?.unwrap_or(f.soil);
    f.building = word(cmd, p, "building", BuildingUse::ALL, BuildingUse::parse)?.unwrap_or(f.building);
    f.timber = word(cmd, p, "timber", TimberClass::ALL, TimberClass::parse)?.unwrap_or(f.timber);
    if let Some(n) = str_param(p, "name") {
        f.name = n.trim().to_string();
    }
    match p.get("sections") {
        None | Some(Value::Null) => {}
        Some(Value::Object(list)) => {
            for (part, size) in list {
                let part = FramePart::parse(part)
                    .filter(|x| f.model.parts(f.hipped).contains(x))
                    .ok_or_else(|| bad(cmd, format!("this frame has no `{part}`")))?;
                f.by_hand.retain(|x| *x != part);
                if !size.is_null() {
                    let s = size.as_str().and_then(FrameSection::parse).ok_or_else(|| {
                        other("A section of timber is written like 75x225, 20 to 2000 mm; one of steel like IPE 200, or 80x80x4 for a tube, and D20 for a brace.")
                    })?;
                    f.sections.insert(part.id().into(), s.name());
                    f.by_hand.push(part);
                }
            }
        }
        Some(_) => return Err(bad(cmd, "`sections` is an object, such as {\"purlin\": \"75x225\"}")),
    }
    f.choose_sections().map_err(doc_err)
}

fn study_json(f: &FrameParams, st: &FrameStudy) -> Value {
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    let b = &st.bearing;
    json!({
        "holds": st.holds(),
        "used": r(st.worst()),
        "sections": st.checks.iter().map(|c| json!({
            "part": c.part.id(), "label": f.part_label(c.part), "section": f.section(c.part).name(), "class": f.class_of(c.part),
            "byHand": f.by_hand.contains(&c.part), "used": r(c.rate), "by": c.by, "when": c.when
        })).collect::<Vec<_>>(),
        "joints": st.joints.iter().map(|j| json!({
            "name": j.name, "count": j.count, "force": r(j.force_kn), "unit": j.unit, "fix": j.fix, "size": j.size, "used": j.rate.map(r), "ok": j.ok
        })).collect::<Vec<_>>(),
        "bearing": { "down": r(b.down), "side": r(b.side), "downSafe": r(b.down_safe), "upSafe": r(b.up_safe), "sideSafe": r(b.side_safe) },
        "snow": r(st.snow.roof), "exceptionalSnow": r(st.snow.exceptional), "valleySnow": r(st.snow.valley), "wind": r(st.wind.peak),
        "bend": r(st.bend_mm), "bendUsed": r(st.bend_rate), "lean": r(st.lean_mm), "alongWind": r(st.along_wind), "alongQuake": r(st.along_quake),
        "warnings": st.warnings,
    })
}

fn frame(s: &Session, h: Handle) -> Result<FrameParams> {
    let e = s.doc()?.entity(h).ok_or_else(|| other("Cannot find that object."))?;
    frame_of(e).ok_or_else(|| other("Select roof frames only."))
}

fn one(s: &Session, cmd: &str, p: &Value) -> Result<(Handle, FrameParams)> {
    let h = super::curves::handle_param(p, "handle").ok_or_else(|| bad(cmd, "`handle` is the roof frame"))?;
    Ok((h, frame(s, h)?))
}

// ---------------------------------------------------------------------------------------------------------------
// Where a new frame goes
// ---------------------------------------------------------------------------------------------------------------

/// A rectangle of the drawing: the corner on the first wall, the way of the ridge, its length and its span in drawing units.
#[derive(Clone, Copy)]
struct Place {
    at: Vec2,
    way: Vec2,
    length: f64,
    span: f64,
}

impl Place {
    /// The rectangle of `outline` along `way`; `None` when the outline is another shape.
    fn of(outline: &[Vec2], way: Vec2) -> Option<Place> {
        let across = way.perp();
        let range = |d: Vec2| outline.iter().map(|p| p.dot(d)).fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        let ((l0, l1), (s0, s1)) = (range(way), range(across));
        let (length, span) = (l1 - l0, s1 - s0);
        let full = cadcraft_geom::shoelace(outline).abs() > 0.98 * length * span;
        (full && length > 0.0 && span > 0.0).then_some(Place { at: way * l0 + across * s0, way, length, span })
    }

    /// Moves each side onto the axis of the wall that runs along it, when there is one: the trusses lie on the walls, not on their faces.
    fn on_walls(self, s: &Session) -> Result<Place> {
        let d = s.doc()?;
        let Some(store) = d.space(&s.space()) else { return Ok(self) };
        let across = self.way.perp();
        let (l0, s0) = (self.at.dot(self.way), self.at.dot(across));
        // Each side: the way it runs, the way out of it, how far out it is, and where it starts and ends.
        let mut sides = [
            (self.way, across, s0, (l0, l0 + self.length)),
            (self.way, across, s0 + self.span, (l0, l0 + self.length)),
            (across, self.way, l0, (s0, s0 + self.span)),
            (across, self.way, l0 + self.length, (s0, s0 + self.span)),
        ];
        let mut best = [f64::MAX; 4];
        let asked = sides;
        let current = Some(d.level_view.current.as_str()).filter(|c| !c.is_empty());
        let here = |e: &cadcraft_doc::Entity| current.is_none_or(|c| cadcraft_doc::same_level(Some(c), cadcraft_doc::level_of(e).as_deref()));
        for w in store.iter().filter(|e| here(e)).filter_map(|e| wall_of(e)) {
            let near = w.units.to_units(w.thickness()) * 1.05;
            // The path may be a face of the wall: its middle is beside it.
            let aside = w.units.to_units(w.thickness())
                * match w.justification {
                    WallJustification::Left => -0.5,
                    WallJustification::Center => 0.0,
                    WallJustification::Right => 0.5,
                };
            let mut line = w.centreline();
            if w.closed {
                line.extend(line.first().copied());
            }
            for seg in line.windows(2) {
                let run = (seg[1] - seg[0]).normalized();
                let seg = [seg[0] + run.perp() * aside, seg[1] + run.perp() * aside];
                for (k, (way, out, from, ends)) in asked.iter().enumerate() {
                    let (a, b) = (seg[0].dot(*way), seg[1].dot(*way));
                    let over = a.max(b).min(ends.1) - a.min(b).max(ends.0);
                    let off = (seg[0].dot(*out) - from).abs();
                    if run.cross(*way).abs() < 0.01 && over > 0.3 * (ends.1 - ends.0) && off <= near && off < best[k] {
                        best[k] = off;
                        sides[k].2 = seg[0].dot(*out);
                    }
                }
            }
        }
        let (s0, s1, l0, l1) = (sides[0].2, sides[1].2, sides[2].2, sides[3].2);
        Ok(Place { at: self.way * l0 + across * s0, way: self.way, length: l1 - l0, span: s1 - s0 })
    }

    /// The frame asked for between a wall `a`-`b` and a point `c` of the other one.
    fn between(a: Vec2, b: Vec2, c: Vec2) -> Option<Place> {
        let (a, b) = if (b - a).cross(c - a) >= 0.0 { (a, b) } else { (b, a) };
        let way = (b - a).normalized();
        let p = Place { at: a, way, length: a.dist(b), span: way.cross(c - a) };
        (p.length > 0.0 && p.span > 0.0).then_some(p)
    }
}

/// The settings a new frame starts from: those of the last one, else what the drawing knows of its site.
/// The next frame, over an example of its size: the last one drawn or set up, else a traditional one on the site of the heat load.
pub fn frame_sample(s: &Session) -> FrameParams {
    s.last_used.frame.clone().unwrap_or_else(|| {
        let mut f = FrameParams::new("CH", 8000.0, 10_000.0, HvacUnits::default());
        on_site(s, &mut f);
        // A frame that cannot be worked out says so in its study.
        let _ = f.choose_sections();
        f
    })
}

/// Gives `f` the site of the heat load of the drawing, when it has one.
fn on_site(s: &Session, f: &mut FrameParams) {
    let Ok(d) = s.doc() else { return };
    let Some((code, (snow, wind))) = d.heat_load.department.as_deref().and_then(|c| Some((c, frame_climate(c)?))) else { return };
    (f.department, f.snow_zone, f.wind_region) = (Some(code.to_string()), snow, wind);
    f.altitude_m = d.heat_load.altitude_m.clamp(0.0, 2000.0);
}

fn run_setup(s: &mut Session, p: &Value) -> Result<Value> {
    let mut f = frame_sample(s);
    let st = change("roofframesetup", p, &mut f)?;
    let study = study_json(&f, &st);
    s.last_used.frame = Some(f);
    Ok(json!({ "study": study }))
}

fn fresh(s: &Session, place: &Place) -> Result<FrameParams> {
    let d = s.doc()?;
    let units = HvacUnits::of(d);
    let k = units.mm_per_unit;
    let name = next_name(s, "CH", |e| frame_of(e).map(|p| p.name))?;
    let mut f = FrameParams::new(&name, place.span * k, place.length * k, units);
    if let Some(last) = &s.last_used.frame {
        f = FrameParams { name, span_mm: f.span_mm, length_mm: f.length_mm, units, trusses_at_mm: Vec::new(), by_hand: Vec::new(), ..last.clone() };
        // Four slopes need a length the building may not have.
        f.hipped = f.hipped && f.length_mm >= f.span_mm + 1000.0;
        (f.valley, f.wing) = (FrameValley::None, None);
    } else {
        on_site(s, &mut f);
    }
    let corners = [place.at, place.at + place.way * place.length].into_iter().flat_map(|p| [p, p + place.way.perp() * place.span]);
    let [a, b, c, e] = corners.collect::<Vec<_>>()[..] else { return Ok(f) };
    if let Some(h) = super::roof::eaves_over_walls(s, &[a, c, e, b]).or_else(|| super::roof::level_height(s)) {
        f.elevation_mm = h;
    }
    f.eaves_mm = (f.elevation_mm + d.current_level().map_or(0.0, |l| l.elevation_mm)).clamp(500.0, 50_000.0);
    Ok(f)
}

const UNEVEN: &str = "The slopes of this roof are not the same: a roof frame has the same slope on both sides.";

/// The frame of a roof: its shape, its slope and its overhang are those of the roof.
fn under_roof(s: &Session, h: Handle) -> Result<(FrameParams, Place)> {
    let d = s.doc()?;
    let r = d.entity(h).and_then(|e| roof_of(e)).ok_or_else(|| other("Select a roof."))?;
    if r.has_own_pitch() {
        return Err(other(UNEVEN));
    }
    let world = |p: Vec2| d.world_point(h, p).ok_or_else(|| other("Select a roof."));
    let outline = r.outline.iter().map(|p| world(*p)).collect::<Result<Vec<_>>>()?;
    let way = (world(Vec2::from_angle(r.angle_deg.to_radians()))? - world(Vec2::ZERO)?).normalized();
    let edge = Place::of(&outline, way)
        .ok_or_else(|| other("A roof frame covers a rectangle: for another shape, give one frame to each part of the building with Points."))?;
    let place = edge.on_walls(s)?;
    let mut f = fresh(s, &place)?;
    let model = match (r.kind, f.model) {
        (RoofKind::Shed, _) => FrameModel::Mono,
        (RoofKind::Hip, _) | (_, FrameModel::Mono) => FrameModel::Traditional,
        (_, m) => m,
    };
    f.take_model(model);
    f.hipped = r.kind == RoofKind::Hip;
    f.valley = FrameValley::None;
    f.gable_mm = (r.overhang_mm + (edge.length - place.length) * f.units.mm_per_unit / 2.0).clamp(0.0, 1500.0);
    (f.pitch_deg, f.pitch_unit) = (r.pitch_deg, r.pitch_unit);
    f.overhang_mm = (r.overhang_mm + (edge.span - place.span) * f.units.mm_per_unit / 2.0).clamp(0.0, 1500.0);
    if !on_a_wall(s, &outline) {
        f.elevation_mm = r.elevation_mm;
    }
    Ok((f, place))
}

/// Whether a frame of the storey of `roof` covers `middle`.
fn frame_there(s: &Session, roof: Handle, middle: Vec2) -> bool {
    let Some((d, store)) = s.doc().ok().and_then(|d| Some((d, d.space(&s.space())?))) else { return false };
    let mine = d.entity(roof).map(|e| cadcraft_doc::level_of(e));
    store
        .iter()
        .filter(|e| Some(cadcraft_doc::level_of(e)) == mine)
        .any(|e| frame_of(e).is_some_and(|f| d.block_point(e.handle, middle).is_some_and(|q| cadcraft_geom::point_in_polygon(&f.corners(), q))))
}

fn on_a_wall(s: &Session, outline: &[Vec2]) -> bool {
    super::roof::eaves_over_walls(s, outline).is_some()
}

/// The frame of a rectangular room: its ridge goes the long way.
fn over_room(s: &Session, q: Vec2) -> Result<(FrameParams, Place)> {
    let outline = super::slab::room_outline_at(s, q)?;
    let long = (0..outline.len())
        .map(|i| outline[(i + 1) % outline.len()] - outline[i])
        .max_by(|a, b| a.len().total_cmp(&b.len()))
        .ok_or_else(|| other("No closed room around that point: the walls must close."))?;
    // Always the same way round, whichever side was drawn first.
    let way = if long.x < -1e-9 || (long.x.abs() <= 1e-9 && long.y < 0.0) { -long } else { long }.normalized();
    let place = Place::of(&outline, way)
        .ok_or_else(|| other("A roof frame covers a rectangle: for another shape, give one frame to each part of the building with Points."))?;
    let place = place.on_walls(s)?;
    Ok((fresh(s, &place)?, place))
}

/// The roof under `at`.
fn roof_at(s: &Session, at: Vec2) -> Option<Handle> {
    let d = s.doc().ok()?;
    let store = d.space(&s.space())?;
    store.iter().filter(|e| d.is_visible(e)).find_map(|e| {
        let r = roof_of(e)?;
        let q = d.block_point(e.handle, at)?;
        cadcraft_geom::point_in_polygon(&r.eaves_outline(), q).then_some(e.handle)
    })
}

fn under_or_over(s: &Session, q: Vec2) -> Result<(FrameParams, Place)> {
    match roof_at(s, q) {
        Some(h) => under_roof(s, h),
        None => over_room(s, q),
    }
}

/// Draws the frame and lays the roof over it on its rafters.
fn put(s: &mut Session, f: &FrameParams, place: &Place) -> Result<Handle> {
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_frame(&space, common, f, place.at, place.way.angle()).map_err(doc_err)?;
    s.last_used.frame = Some(f.clone());
    lay_roofs(s, h, None)?;
    tell_carrier(s, h, None)?;
    Ok(h)
}

/// Tells the frame that wing `h` runs onto what it carries, and works its sections out again. A wing that ran onto it when it was `before` is forgotten;
/// of several wings, the widest counts.
fn tell_carrier(s: &mut Session, h: Handle, before: Option<&FrameParams>) -> Result<()> {
    let f = frame(s, h)?;
    let d = s.doc()?;
    // The end of its ridge: over the frame that carries it, square to its own.
    let tip = |h: Handle, f: &FrameParams| {
        let x = if f.valley == FrameValley::Start { -f.valley_mm() } else { f.length_mm + f.valley_mm() };
        d.world_point(h, Vec2::new(f.units.to_units(x), f.units.to_units(f.span_mm / 2.0)))
    };
    let way = |h: Handle| Some((d.world_point(h, Vec2::new(1.0, 0.0))? - d.world_point(h, Vec2::ZERO)?).normalized());
    let old = before.and_then(FrameParams::as_wing);
    let ends: Vec<Vec2> = [Some(&f), before].into_iter().flatten().filter(|f| f.as_wing().is_some()).filter_map(|f| tip(h, f)).collect();
    let Some(store) = d.space(&s.space()).filter(|_| !ends.is_empty()) else { return Ok(()) };
    let mine = d.entity(h).map(|e| cadcraft_doc::level_of(e));
    let frames: Vec<(Handle, FrameParams, Vec2)> =
        store.iter().filter(|e| Some(cadcraft_doc::level_of(e)) == mine).filter_map(|e| Some((e.handle, frame_of(e)?, way(e.handle)?))).collect();
    let wings: Vec<(Vec2, Vec2, FrameWing)> = frames.iter().filter_map(|(w, f, along)| Some((tip(*w, f)?, *along, f.as_wing()?))).collect();
    let along = way(h);
    let mut next = Vec::new();
    for (carrier, g, across) in frames.iter().filter(|(c, g, _)| *c != h && g.model.takes_valley()) {
        let over = |p: &Vec2| d.block_point(*carrier, *p).is_some_and(|q| cadcraft_geom::point_in_polygon(&g.corners(), q));
        let square = |w: Vec2| w.dot(*across).abs() <= 0.1;
        if !ends.iter().any(over) || !along.is_some_and(square) {
            continue;
        }
        // All the wings drawn that end on it, and the one given by hand.
        let kept = g.wing.filter(|w| Some(*w) != old);
        let drawn = wings.iter().filter(|(end, along, _)| square(*along) && over(end)).map(|w| w.2);
        let wing = drawn.chain(kept).max_by(|a, b| a.span_mm.total_cmp(&b.span_mm));
        if wing != g.wing {
            next.push((*carrier, FrameParams { wing, ..g.clone() }, g.clone()));
        }
    }
    for (h, mut g, old) in next {
        let st = g.choose_sections().map_err(doc_err)?;
        s.doc_mut()?.regenerate_frame(h, &g).map_err(doc_err)?;
        lay_roofs(s, h, Some(&old))?;
        let text = if g.wing.is_some() { "now carries the wing" } else { "no longer carries a wing" };
        s.echo(format!("Roof frame {}: {text}, {:.0} % of its strength used", g.name, st.worst() * 100.0));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// The roof on the frame
// ---------------------------------------------------------------------------------------------------------------

/// Where the planes of roof `r` start when it lies on frame `f`, mm: its outline may be outside the axis of the walls.
fn laid_mm(f: &FrameParams, r: &RoofParams) -> f64 {
    let across = Vec2::from_angle(r.angle_deg.to_radians()).perp();
    let (lo, hi) = r.outline.iter().map(|p| p.dot(across)).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    f.cover_mm() - ((hi - lo) * r.units.mm_per_unit - f.span_mm) / 2.0 * f.pitch_deg.to_radians().tan()
}

/// The outline of roof `r` over frame `f` of a wing: a rectangle, with a point where its ridge meets the slope of the next roof.
fn wing_outline(d: &cadcraft_doc::Drawing, (h, f): (Handle, &FrameParams), (over, r): (Handle, &RoofParams)) -> Vec<Vec2> {
    let k = f.units.mm_per_unit;
    let local = |p: &Vec2| Some(d.block_point(h, d.world_point(over, *p)?)? * k);
    let Some(now) = r.outline.iter().map(local).collect::<Option<Vec<_>>>() else { return r.outline.clone() };
    let ends = |v: fn(&Vec2) -> f64| now.iter().map(v).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    let ((x0, x1), (y0, y1)) = (ends(|p| p.x), ends(|p| p.y));
    // How far the outline is outside the axis of the wall at the end that stays a gable: the least of the two, the other one has a point.
    let out = (-x0).min(x1 - f.length_mm);
    let (from, to) = (-out, f.length_mm + out);
    let reach = f.valley_mm();
    // Below the axis of the walls the valley goes on, the other way.
    let back = -y0 * reach / (f.span_mm / 2.0);
    let middle = (y0 + y1) / 2.0;
    let ring = match f.valley {
        FrameValley::None => vec![Vec2::new(from, y0), Vec2::new(to, y0), Vec2::new(to, y1), Vec2::new(from, y1)],
        FrameValley::Start => vec![Vec2::new(back, y0), Vec2::new(to, y0), Vec2::new(to, y1), Vec2::new(back, y1), Vec2::new(-reach, middle)],
        FrameValley::End => {
            let x = f.length_mm;
            vec![Vec2::new(from, y0), Vec2::new(x - back, y0), Vec2::new(x + reach, middle), Vec2::new(x - back, y1), Vec2::new(from, y1)]
        }
    };
    ring.iter().map(|p| d.block_point(over, d.world_point(h, *p * (1.0 / k))?)).collect::<Option<Vec<_>>>().unwrap_or_else(|| r.outline.clone())
}

/// The roof frames take the weight of the ceilings drawn under them in the place of the one they suppose, and give it back when there is none left.
pub(super) fn take_ceilings(s: &mut Session) -> Result<()> {
    let d = s.doc()?;
    let hung: Vec<(Option<String>, Vec2, f64)> = d
        .model
        .iter()
        .filter_map(|e| {
            let c = cadcraft_doc::ceiling_of(e)?;
            let b = c.build.as_ref().filter(|b| !b.above.bearers.is_empty())?;
            use cadcraft_doc::CeilingSupport::{Rafters, Steel, Trusses};
            let on = matches!(b.above.support, Trusses | Rafters | Steel) && b.kind != cadcraft_doc::CeilingKind::Studs;
            on.then_some((cadcraft_doc::level_of(e), d.world_point(e.handle, cadcraft_doc::middle_of(&c.outline)?)?, c.study().kg_m2))
        })
        .collect();
    let mut next = Vec::new();
    for e in d.model.iter() {
        let Some(f) = frame_of(e) else { continue };
        let level = cadcraft_doc::level_of(e);
        let under = |p: Vec2| d.block_point(e.handle, p).is_some_and(|q| cadcraft_geom::point_in_polygon(&f.corners(), q));
        // The heaviest: every truss is made for it.
        let kg = hung.iter().filter(|c| c.0 == level && under(c.1)).map(|c| c.2).max_by(f64::total_cmp);
        if kg.map(|v| (v * 10.0).round()) != f.drawn_ceiling_kg_m2.map(|v| (v * 10.0).round()) {
            next.push((e.handle, FrameParams { drawn_ceiling_kg_m2: kg, ..f.clone() }, f));
        }
    }
    for (h, mut f, old) in next {
        let st = match f.choose_sections() {
            Ok(st) => st,
            Err(e) => {
                s.echo(format!("Roof frame {} cannot carry its ceiling: {e}", f.name));
                continue;
            }
        };
        s.doc_mut()?.regenerate_frame(h, &f).map_err(doc_err)?;
        lay_roofs(s, h, Some(&old))?;
        let used = st.worst() * 100.0;
        match f.drawn_ceiling_kg_m2 {
            Some(kg) => s.echo(format!("Roof frame {}: carries the ceiling drawn under it, {kg:.1} kg/m², {used:.0} % of its strength used", f.name)),
            None => s.echo(format!("Roof frame {}: counts again the ceiling it supposes, {used:.0} % of its strength used", f.name)),
        }
    }
    Ok(())
}

/// Gives the roofs over frame `h` its slope and lays them on its rafters: every one, or those that lay on it when it was `before`.
fn lay_roofs(s: &mut Session, h: Handle, before: Option<&FrameParams>) -> Result<usize> {
    let f = frame(s, h)?;
    let d = s.doc()?;
    let half = Vec2::new(f.units.to_units(f.length_mm / 2.0), f.units.to_units(f.span_mm / 2.0));
    let Some(middle) = d.world_point(h, half) else { return Ok(0) };
    let Some(store) = d.space(&s.space()) else { return Ok(0) };
    let mine = d.entity(h).map(|e| cadcraft_doc::level_of(e));
    // Which way the slope over the first wall goes up.
    let up = |h: Handle, v: Vec2| Some((d.world_point(h, v)? - d.world_point(h, Vec2::ZERO)?).normalized());
    let rises = up(h, Vec2::Y);
    let mut next = Vec::new();
    for e in store.iter().filter(|e| Some(cadcraft_doc::level_of(e)) == mine) {
        let Some(mut r) = roof_of(e) else { continue };
        let same = rises.zip(up(e.handle, Vec2::from_angle(r.angle_deg.to_radians()).perp())).map_or(0.0, |(a, b)| a.dot(b));
        // A single slope goes up one way only.
        if (if r.kind == RoofKind::Shed { same } else { same.abs() }) < 0.99 {
            continue;
        }
        let over = d.block_point(e.handle, middle).is_some_and(|q| cadcraft_geom::point_in_polygon(&r.outline, q));
        let lay = before.is_none_or(|b| (r.elevation_mm - laid_mm(b, &r)).abs() < 1.0 && (r.pitch_deg - b.pitch_deg).abs() < 1e-6);
        // A roof of two slopes does not lie on a frame of one.
        if over && lay && !r.has_own_pitch() && (r.kind == RoofKind::Shed) == (before.unwrap_or(&f).model == FrameModel::Mono) {
            if let Some(b) = before {
                r.overhang_mm = (r.overhang_mm + f.overhang_mm - b.overhang_mm).max(0.0);
                r.kind = match f.model {
                    FrameModel::Mono => RoofKind::Shed,
                    _ if f.hipped => RoofKind::Hip,
                    _ => RoofKind::Gable,
                };
            }
            (r.pitch_deg, r.pitch_unit) = (f.pitch_deg, f.pitch_unit);
            r.elevation_mm = laid_mm(&f, &r);
            if r.kind == RoofKind::Gable && (f.valley != FrameValley::None || before.is_some_and(|b| b.valley != FrameValley::None)) {
                r.outline = wing_outline(d, (h, &f), (e.handle, &r));
            }
            next.push((e.handle, r));
        }
    }
    for (h, r) in &next {
        s.doc_mut()?.regenerate_roof(*h, r).map_err(doc_err)?;
        s.echo(format!("Roof {}: laid on the rafters, its planes start at {:.2} m", r.name, r.elevation_mm / 1000.0));
    }
    super::roofedge::fit_neighbours(s, &next.iter().map(|(h, _)| *h).collect::<Vec<_>>())?;
    Ok(next.len())
}

/// Gives the frames that roof `h` lay on, when it was `old`, the shape it has now, chooses their sections again and lays the roof back on them. A frame that
/// cannot take that shape stays as it is, and says why.
pub(super) fn follow_roof(s: &mut Session, h: Handle, old: &RoofParams) -> Result<()> {
    let d = s.doc()?;
    let Some(now) = d.entity(h).and_then(|e| roof_of(e)) else { return Ok(()) };
    let shape = |r: &RoofParams| (r.kind, r.pitch_deg, r.pitch_unit, r.angle_deg, r.elevation_mm, r.overhang_mm, r.has_own_pitch());
    let Some(store) = d.space(&s.space()).filter(|_| shape(&now) != shape(old)) else { return Ok(()) };
    let mine = d.entity(h).map(|e| cadcraft_doc::level_of(e));
    let (mut next, mut turned, mut uneven) = (Vec::new(), Vec::new(), Vec::new());
    for e in store.iter().filter(|e| Some(cadcraft_doc::level_of(e)) == mine) {
        let Some(f) = frame_of(e) else { continue };
        let half = Vec2::new(f.units.to_units(f.length_mm / 2.0), f.units.to_units(f.span_mm / 2.0));
        let middle = d.world_point(e.handle, half).and_then(|p| d.block_point(h, p));
        let under = middle.is_some_and(|q| cadcraft_geom::point_in_polygon(&old.outline, q));
        let laid = (old.elevation_mm - laid_mm(&f, old)).abs() < 1.0 && (old.pitch_deg - f.pitch_deg).abs() < 1e-6;
        if !(under && laid && (old.kind == RoofKind::Shed) == (f.model == FrameModel::Mono)) {
            continue;
        }
        if now.has_own_pitch() {
            uneven.push(f.name);
            continue;
        }
        if now.angle_deg != old.angle_deg {
            turned.push(f.name);
            continue;
        }
        let mut g = f.clone();
        if now.kind != old.kind {
            match now.kind {
                RoofKind::Shed => g.take_model(FrameModel::Mono),
                RoofKind::Hip => g.take_model(FrameModel::Traditional),
                RoofKind::Gable if g.model == FrameModel::Mono => g.take_model(FrameModel::Traditional),
                RoofKind::Gable => {}
            }
            g.hipped = now.kind == RoofKind::Hip;
        }
        let wider = now.overhang_mm - old.overhang_mm;
        (g.pitch_deg, g.pitch_unit) = (now.pitch_deg, now.pitch_unit);
        (g.overhang_mm, g.gable_mm) = ((g.overhang_mm + wider).max(0.0), (g.gable_mm + wider).max(0.0));
        g.elevation_mm += now.elevation_mm - old.elevation_mm;
        next.push((e.handle, f, g));
    }
    for name in uneven {
        s.echo(format!("Roof frame {name}: it does not follow its roof, whose slopes are not the same"));
    }
    for name in turned {
        s.echo(format!("Roof frame {name}: the ridge has turned, draw the frame again"));
    }
    for (frame, before, mut g) in next {
        let st = match g.choose_sections() {
            Ok(st) => st,
            Err(e) => {
                s.echo(format!("Roof frame {} cannot follow its roof: {e}", g.name));
                continue;
            }
        };
        s.doc_mut()?.regenerate_frame(frame, &g).map_err(doc_err)?;
        lay_roofs(s, frame, None)?;
        tell_carrier(s, frame, Some(&before))?;
        s.echo(format!("Roof frame {}: follows its roof, {:.0} % of its strength used", g.name, st.worst() * 100.0));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------------------------

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "roofframeadd";
    let (mut f, place) = if let Some(h) = super::curves::handle_param(p, "roof") {
        let (f, place) = under_roof(s, h)?;
        if frame_there(s, h, place.at + (place.way * place.length + place.way.perp() * place.span) * 0.5) {
            return Err(other("A roof frame is already under this roof."));
        }
        (f, place)
    } else if let Some(q) = p.get("inside").and_then(super::point_value) {
        under_or_over(s, q)?
    } else if let Some(Value::Array(v)) = p.get("points") {
        let pts = v.iter().map(super::point_value).collect::<Option<Vec<_>>>().unwrap_or_default();
        let [a, b, c] = pts[..] else { return Err(bad(CMD, "`points` is three [x, y] points: two on a wall, one on the other")) };
        let place = Place::between(a, b, c).ok_or_else(|| other("The other wall must be away from the first one."))?;
        (fresh(s, &place)?, place)
    } else {
        return Err(bad(CMD, "`roof` (a roof), `inside` (a point under a roof or in a room) or `points` (three points) is required"));
    };
    let st = change(CMD, p, &mut f)?;
    let h = put(s, &f, &place)?;
    Ok(json!({ "handle": h.hex(), "span": f.span_mm, "length": f.length_mm, "study": study_json(&f, &st) }))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "roofframeedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} roof frames")));
    }
    // Every frame is worked out before any is changed.
    let mut next = Vec::with_capacity(hs.len());
    for h in &hs {
        let old = frame(s, *h)?;
        let mut f = old.clone();
        change(CMD, p, &mut f)?;
        next.push((*h, old, f));
    }
    for (h, old, f) in &next {
        s.doc_mut()?.regenerate_frame(*h, f).map_err(doc_err)?;
        lay_roofs(s, *h, Some(old))?;
    }
    // Once all are drawn: one of them may carry another.
    for (h, old, _) in &next {
        tell_carrier(s, *h, Some(old))?;
    }
    let study = match next.first() {
        Some((h, ..)) => {
            let f = frame(s, *h)?;
            Some(study_json(&f, &f.study().map_err(doc_err)?))
        }
        None => None,
    };
    s.last_used.frame = next.first().map(|n| n.2.clone());
    Ok(json!({ "changed": next.len(), "study": study }))
}

fn run_check(s: &mut Session, p: &Value) -> Result<Value> {
    let (_, f) = one(s, "roofframecheck", p)?;
    let st = f.study().map_err(doc_err)?;
    Ok(study_json(&f, &st))
}

fn run_elevation(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "roofframeelevation";
    let (h, _) = one(s, CMD, p)?;
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    Ok(json!({ "handle": elevation(s, h, at)?.hex() }))
}

fn elevation(s: &mut Session, h: Handle, at: Vec2) -> Result<Handle> {
    let f = frame(s, h)?;
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_frame_elevation(&space, common, &f, at).map_err(doc_err)
}

fn run_note(s: &mut Session, p: &Value) -> Result<Value> {
    let (_, f) = one(s, NOTE, p)?;
    let path = str_param(p, "path").map(str::trim).filter(|x| !x.is_empty() && x.len() <= 1024 && !x.contains('\0'));
    let path = std::path::Path::new(path.ok_or_else(|| bad(NOTE, "`path` is the .xlsx file to write"))?);
    if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx")) {
        return Err(bad(NOTE, "`path` is an .xlsx file"));
    }
    let st = f.study().map_err(doc_err)?;
    let bytes = frame_note(&f, &st, str_param(p, "lang").unwrap_or("en")).map_err(doc_err)?;
    crate::file_access::check_write(path).map_err(other)?;
    let failed = |e: std::io::Error| other(format!("Cannot write {}: {e}", path.display()));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    std::fs::write(path, bytes).map_err(failed)?;
    Ok(json!({ "path": path.display().to_string() }))
}

fn run_cover(s: &mut Session, p: &Value) -> Result<Value> {
    let (h, _) = one(s, "roofframecover", p)?;
    match lay_roofs(s, h, None)? {
        0 => Err(other("No roof of the same shape is over this frame.")),
        n => Ok(json!({ "roofs": n })),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Interactive forms
// ---------------------------------------------------------------------------------------------------------------

/// A click under a roof or in a room, or three points.
#[derive(Default)]
struct FrameAddM {
    by_points: bool,
    pts: Vec<Vec2>,
}

impl FrameAddM {
    fn finish(&self, s: &mut Session, found: Result<(FrameParams, Place)>) -> Result<Step> {
        let drawn = found.and_then(|(mut f, place)| {
            let st = f.choose_sections().map_err(doc_err)?;
            put(s, &f, &place)?;
            Ok((f, st))
        });
        match drawn {
            Ok((f, st)) => {
                s.echo(format!("Roof frame {}: {} trusses, the most used section at {:.0} %", f.name, f.built_trusses().len(), st.worst() * 100.0));
                s.echo("Its loads, its wind and its sections are in Properties. An engineer checks it before anything is ordered.");
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for FrameAddM {
    fn name(&self) -> &'static str {
        "ROOFFRAMEADD"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.by_points, self.pts.len()) {
            (false, _) => Prompt::new("Click under a roof, or inside a rectangular room", Accept::POINT).kw(&["Points"]),
            (_, 0) => Prompt::new("Specify a corner, on the axis of a wall that carries the frame", Accept::POINT).kw(&["Room"]),
            (_, 1) => {
                Prompt::new("Specify the other end of that wall, along the ridge", Accept::POINT).kw(&["Undo"]).base_opt(self.pts.last().copied())
            }
            _ => Prompt::new("Specify a point on the axis of the other wall", Accept::POINT).kw(&["Undo"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Points" => self.by_points = true,
                    "Room" => self.by_points = false,
                    "Undo" => {
                        self.pts.pop();
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(q) if !self.by_points => {
                let found = under_or_over(s, q);
                self.finish(s, found)
            }
            Input::Point(c) => match self.pts[..] {
                [a, b] => {
                    let found = Place::between(a, b, c)
                        .ok_or_else(|| other("The other wall must be away from the first one."))
                        .and_then(|place| Ok((fresh(s, &place)?, place)));
                    self.finish(s, found)
                }
                _ => {
                    if !self.pts.last().is_some_and(|l| l.near(c, 1e-9)) {
                        self.pts.push(c);
                    }
                    Ok(Step::Continue)
                }
            },
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        let line = |a: Vec2, b: Vec2| cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: a.to3(0.0), b: b.to3(0.0) });
        match self.pts[..] {
            [a] => vec![line(a, c)],
            [a, b] => Place::between(a, b, c).map_or_else(Vec::new, |p| {
                let (l, w) = (p.way * p.length, p.way.perp() * p.span);
                vec![line(p.at, p.at + l), line(p.at + l, p.at + l + w), line(p.at + l + w, p.at + w), line(p.at + w, p.at)]
            }),
            _ => Vec::new(),
        }
    }
}

struct ElevationM {
    frame: Option<Handle>,
}

impl Interactive for ElevationM {
    fn name(&self) -> &'static str {
        "ROOFFRAMEELEVATION"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.frame {
            None => Prompt::new("Select a roof frame", Accept::SELECT),
            Some(_) => Prompt::new("Specify where the elevation goes: the top of its first wall", Accept::POINT),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.frame, i) {
            (None, Input::Pick(hs)) => {
                self.frame = hs.into_iter().find(|h| frame(s, *h).is_ok());
                if self.frame.is_none() {
                    s.echo("Select roof frames only.");
                }
                Ok(Step::Continue)
            }
            (Some(h), Input::Point(at)) => match elevation(s, h, at) {
                Ok(_) => Ok(Step::Done),
                Err(e) => {
                    s.echo(e.to_string());
                    Ok(Step::Cancel)
                }
            },
            (_, Input::Enter | Input::Cancel) => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
}
