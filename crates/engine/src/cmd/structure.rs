//! Structure in plan: COLUMNADD draws steel columns (IPN, IPE, HEA, HEB, UPN sections), BEAMADD draws beams between points, STRUCTEDIT changes
//! what is drawn, STRUCTCLEANUP cuts the beams at the columns and beams they meet. A point lands on the centre of a column, the end of a beam or the
//! corner of two walls when it is close to one.

use cadcraft_doc::parse_concrete;
use cadcraft_doc::{Handle, HvacUnits, StructKind, StructParams, struct_of};
use cadcraft_geom::Vec2;
use cadcraft_hvac::parse_section;
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Most objects one command draws or changes.
const MAX_OBJECTS: usize = 10_000;
/// How close, in pixels, a point must be to land on a column, a beam's end or a corner of the walls.
const SNAP_PIXELS: f64 = 12.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("columnadd", "Column", run_columnadd)
            .menu(&["Draw", "Architecture", "Column"])
            .params(
                "{at ([x, y]) | points ([[x, y]…]: one column at each), section? (\"HEA 200\": IPN, IPE, HEA, HEB or UPN with its size), name? (the tag; default C1, C2…), \
                 anchor? (center|bottomLeft|bottomRight|topRight|topLeft: the point of the column on the point given, before rotation; center by default), \
                 height? (mm), elevation? (m, the foot), rotation? (degrees), snap? (mm: land on the centre of a column, the end of a beam or the corner of two walls within this distance), \
                 labelHeight? (mm)} → {handles}",
            )
            .interactive(|s| Ok(Box::new(ColumnAddM::new(s)))),
        CommandSpec::new("beamadd", "Beam", run_beamadd)
            .menu(&["Draw", "Architecture", "Beam"])
            .params(
                "{points (2 or more: one beam per segment), section? (\"IPE 240\"), name? (the tag; default B1, B2…), elevation? (m, the underside), snap? (mm, as COLUMNADD), \
                 justification? (center|left|right: the line given is the beam's axis, its left face or its right face as it runs; a face stays on the line when the section changes), \
                 labelHeight? (mm)} → {handles, trimmed (beams cut at a column or a beam)}",
            )
            .interactive(|s| Ok(Box::new(BeamAddM::new(s)))),
        CommandSpec::new("structedit", "Edit Structure", run_structedit).params(
            "{handle | handles, section?, name?, height? (mm, a column), elevation? (m: a column's foot, a beam's underside), rotation? (degrees, a column), rise? (mm: how much higher the far end of a beam is), plate? (mm: the thickness of a steel plate at each end, 0 for none), \
             gusset? (mm: the side of the triangular gussets, 0 for none), showLabel?, labelHeight? (mm)} → {changed}",
        ),
        CommandSpec::new("structtakeoff", "Structure Takeoff", run_structtakeoff)
            .menu(&["Draw", "Architecture", "Structure Takeoff"])
            .params(
                "{level? (a level of the drawing to count), allLevels? (true: the whole building; default: the current level when there is one), path? (a .xlsx workbook, or a text file with `;` between the columns), decimal?: comma|point (the text file, default comma), phase?: all|new|existing|demolish (only the objects on layers of that phase; default all)} → {columns, beams, slabs, steelKg, \
                 slabAreaM2, slabVolumeM3}: the steel columns and beams by section (count, length, mass), the slabs by kind (count, net area and volume), the false ceilings (tiles whole and cut), the stairs and the railings, and panelParts: [{part, panelMm?, count?, lengthM?}], what puts together the sandwich panels of cold rooms (U channels, angles and their covers, shells, skirting, the panels of the ceiling, its Ts and their hangers)",
            ),
        CommandSpec::new("structcleanup", "Structure Joints", run_structcleanup)
            .menu(&["Draw", "Architecture", "Structure Joints"])
            .params("{} → {regenerated}"),
    ]
}

/// What COLUMNADD and BEAMADD remember between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct StructLastUsed {
    /// The section ("HEA 200").
    pub section: String,
    /// A new column's height and foot, mm.
    pub column_height_mm: f64,
    pub column_elevation_mm: f64,
    /// A new beam's underside, mm.
    pub beam_elevation_mm: f64,
    /// Which line a beam is drawn on: its axis or a face (Tab).
    pub beam_justification: RunJust,
    /// The point of a column on the point clicked (Tab): 0 its centre, 1 to 4 the corners of its footprint.
    pub column_anchor: usize,
}

impl Default for StructLastUsed {
    fn default() -> Self {
        StructLastUsed {
            section: "HEA 200".into(),
            column_height_mm: 3000.0,
            column_elevation_mm: 0.0,
            beam_elevation_mm: 3000.0,
            beam_justification: RunJust::Center,
            column_anchor: 0,
        }
    }
}

/// Which line an object drawn along points follows (Tab while it is drawn): its axis, its left face or its right face, as it runs (the
/// object then lies to the right, or to the left, of the line).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunJust {
    #[default]
    Center,
    Left,
    Right,
}

impl RunJust {
    pub(super) fn next(self) -> RunJust {
        match self {
            RunJust::Center => RunJust::Left,
            RunJust::Left => RunJust::Right,
            RunJust::Right => RunJust::Center,
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            RunJust::Center => "Center",
            RunJust::Left => "Left",
            RunJust::Right => "Right",
        }
    }
    pub(super) fn parse(t: &str) -> Option<RunJust> {
        match t.trim().to_ascii_lowercase().as_str() {
            "center" | "centre" | "middle" | "axis" => Some(RunJust::Center),
            "left" => Some(RunJust::Left),
            "right" => Some(RunJust::Right),
            _ => None,
        }
    }
    /// The face on the line: +1 the left one, -1 the right one, `None` the axis.
    pub(super) fn edge(self) -> Option<f64> {
        match self {
            RunJust::Center => None,
            RunJust::Left => Some(1.0),
            RunJust::Right => Some(-1.0),
        }
    }
    /// How far to the left of the line the axis lies, for an object `half` wide on each side.
    pub(super) fn offset(self, half: f64) -> f64 {
        -self.edge().unwrap_or(0.0) * half
    }
    /// `justification` in a call: `None` when it is not given.
    pub(super) fn param(cmd: &str, p: &Value) -> Result<Option<RunJust>> {
        match str_param(p, "justification") {
            None => Ok(None),
            Some(t) => RunJust::parse(t).map(Some).ok_or_else(|| bad(cmd, "`justification` must be center, left or right")),
        }
    }
}

/// The names of the points of a column's footprint that land on the point given (Tab): its centre, then its corners.
const ANCHORS: [&str; 5] = ["Center", "Bottom left", "Bottom right", "Top right", "Top left"];

fn anchor_param(cmd: &str, p: &Value) -> Result<usize> {
    match str_param(p, "anchor").map(|t| t.trim().to_ascii_lowercase()) {
        None => Ok(0),
        Some(t) => ["center", "bottomleft", "bottomright", "topright", "topleft"]
            .iter()
            .position(|n| *n == t.replace([' ', '_', '-'], "").as_str() || (t == "centre" && *n == "center"))
            .ok_or_else(|| bad(cmd, "`anchor` must be center, bottomLeft, bottomRight, topRight or topLeft")),
    }
}

/// Where a column goes for its point `anchor` (see [`ANCHORS`]) to be on `at`, turned `rotation` radians.
fn column_centre(s: &Session, section: &str, anchor: usize, at: Vec2, rotation: f64) -> Result<Vec2> {
    if anchor == 0 {
        return Ok(at);
    }
    let units = HvacUnits::of(s.doc()?);
    let p = StructParams::column_of("", section_of(section)?, units);
    let (hx, hy) = p.half_extent_mm().map_or((0.0, 0.0), |(x, y)| (units.to_units(x), units.to_units(y)));
    let corner = match anchor {
        1 => Vec2::new(-hx, -hy),
        2 => Vec2::new(hx, -hy),
        3 => Vec2::new(hx, hy),
        _ => Vec2::new(-hx, hy),
    };
    Ok(at - corner.rotate(rotation))
}

/// Half the width of a beam of `section` in plan, drawing units.
fn beam_half(s: &Session, section: &str) -> Result<f64> {
    let units = HvacUnits::of(s.doc()?);
    let p = StructParams::beam_of("", section_of(section)?, 1.0, units);
    Ok(p.half_extent_mm().map_or(0.0, |(_, y)| units.to_units(y)))
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

fn number(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

/// The designation of a section typed as a steel one (IPN, IPE, HEA, HEB or UPN with a size) or a concrete one ("BA 300x500", "BA Ø400"), or `None`.
fn designation(text: &str) -> Option<String> {
    parse_section(text).map(|s| s.designation()).or_else(|| parse_concrete(text).map(|c| c.designation()))
}

fn section_param(cmd: &str, p: &Value) -> Result<Option<String>> {
    match str_param(p, "section") {
        Some(t) => designation(t).map(Some).ok_or_else(|| {
            bad(
                cmd,
                format!(
                    "`section` \"{}\" is not in the table (IPN, IPE, HEA, HEB or UPN with a size) nor a concrete section like \"BA 300x500\" or \"BA \u{d8}400\"",
                    t.chars().take(40).collect::<String>()
                ),
            )
        }),
        None => Ok(None),
    }
}

/// The tolerance, drawing units, to land on the structure or the walls: from the `snap` parameter (mm) in a call, from the pixels on screen.
fn snap_tolerance(s: &Session, mm: Option<f64>) -> Result<f64> {
    let units = HvacUnits::of(s.doc()?);
    Ok(match mm {
        Some(mm) => units.to_units(mm.max(0.0)),
        None => {
            let px = s.pixel_size();
            if px.is_finite() && px > 0.0 { px * SNAP_PIXELS } else { 0.0 }
        }
    })
}

fn snapped(s: &Session, p: Vec2, tol: f64) -> Result<Vec2> {
    Ok(s.doc()?.structure_point_near(&s.space(), p, tol).unwrap_or(p))
}

/// The tag a new object of `kind` gets: the next free number after the ones drawn.
fn next_tag(s: &Session, kind: StructKind) -> Result<String> {
    let d = s.doc()?;
    let n = d.model.iter().filter_map(|e| struct_of(e)).filter(|o| o.kind == kind).count() + 1;
    Ok(format!("{}{n}", kind.tag_prefix()))
}

fn section_of(text: &str) -> Result<String> {
    designation(text).ok_or_else(|| other(format!("There is no section \"{}\" in the table.", text.chars().take(40).collect::<String>())))
}

fn add_column(s: &mut Session, last: &StructLastUsed, at: Vec2, rotation: f64, name: Option<&str>) -> Result<(Handle, String)> {
    let tag = match name {
        Some(n) => n.to_string(),
        None => next_tag(s, StructKind::Column)?,
    };
    let mut p = StructParams::column_of(&tag, section_of(&last.section)?, HvacUnits::of(s.doc()?));
    p.height_mm = last.column_height_mm;
    p.elevation_mm = last.column_elevation_mm;
    p.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_column(&space, common, p, at, rotation).map_err(doc_err)?;
    Ok((h, tag))
}

fn add_beam(s: &mut Session, last: &StructLastUsed, a: Vec2, b: Vec2, name: Option<&str>) -> Result<(Handle, String)> {
    if a.near(b, 1e-9) {
        return Err(other("A beam needs two different points."));
    }
    let tag = match name {
        Some(n) => n.to_string(),
        None => next_tag(s, StructKind::Beam)?,
    };
    let mut p = StructParams::beam_of(&tag, section_of(&last.section)?, a.dist(b), HvacUnits::of(s.doc()?));
    p.elevation_mm = last.beam_elevation_mm;
    p.kept_edge = last.beam_justification.edge();
    p.validate().map_err(doc_err)?;
    let (space, common) = (s.space(), s.current_common());
    let h = s.doc_mut()?.add_beam(&space, common, p, a, b).map_err(doc_err)?;
    Ok((h, tag))
}

/// Cuts the beams at the columns and the beams they meet, and says how many were cut.
fn cleanup(s: &mut Session) -> Result<usize> {
    let space = s.space();
    s.doc_mut()?.cleanup_structure(&space).map_err(doc_err)
}

fn points(cmd: &str, p: &Value) -> Result<Vec<Vec2>> {
    let mut pts = super::points_param(p, "points").unwrap_or_default();
    if let Some(at) = super::points_param(p, "at").and_then(|v| v.first().copied()).or_else(|| super::point_param(p, "at")) {
        pts.push(at);
    }
    if pts.len() > MAX_OBJECTS + 1 {
        return Err(bad(cmd, format!("at most {MAX_OBJECTS} objects")));
    }
    Ok(pts)
}

fn run_columnadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "columnadd";
    let pts = points(CMD, p)?;
    if pts.is_empty() {
        return Err(bad(CMD, "`at` or `points` ([x, y]) is required"));
    }
    let mut last = StructLastUsed::default();
    if let Some(sec) = section_param(CMD, p)? {
        last.section = sec;
    }
    last.column_height_mm = number(CMD, p, "height")?.unwrap_or(last.column_height_mm);
    last.column_elevation_mm = number(CMD, p, "elevation")?.map_or(last.column_elevation_mm, |m| m * 1000.0);
    let rotation = number(CMD, p, "rotation")?.unwrap_or(0.0).to_radians();
    let anchor = anchor_param(CMD, p)?;
    let tol = snap_tolerance(s, number(CMD, p, "snap")?)?;
    let label = number(CMD, p, "labelHeight")?;
    let mut handles = Vec::new();
    for at in pts {
        let at = snapped(s, at, tol)?;
        let at = column_centre(s, &last.section, anchor, at, rotation)?;
        let (h, _) = add_column(s, &last, at, rotation, str_param(p, "name").filter(|_| handles.is_empty()))?;
        if let Some(l) = label {
            set_label_height(s, h, l)?;
        }
        handles.push(h.hex());
    }
    cleanup(s)?;
    Ok(json!({ "handles": handles }))
}

fn set_label_height(s: &mut Session, h: Handle, mm: f64) -> Result<()> {
    let mut o = s.doc()?.entity(h).and_then(|e| struct_of(e)).ok_or_else(|| other("Select structural objects only."))?;
    o.label_height_mm = mm;
    o.validate().map_err(doc_err)?;
    s.doc_mut()?.regenerate_struct(h, &o).map_err(doc_err)
}

fn run_beamadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "beamadd";
    let pts = points(CMD, p)?;
    if pts.len() < 2 {
        return Err(bad(CMD, "`points` (two or more [x, y]) is required"));
    }
    let mut last = StructLastUsed::default();
    if let Some(sec) = section_param(CMD, p)? {
        last.section = sec;
    } else {
        last.section = "IPE 240".into();
    }
    last.beam_elevation_mm = number(CMD, p, "elevation")?.map_or(last.beam_elevation_mm, |m| m * 1000.0);
    let tol = snap_tolerance(s, number(CMD, p, "snap")?)?;
    let label = number(CMD, p, "labelHeight")?;
    last.beam_justification = RunJust::param(CMD, p)?.unwrap_or_default();
    let pts: Vec<Vec2> = pts.into_iter().map(|q| snapped(s, q, tol)).collect::<Result<_>>()?;
    let off = last.beam_justification.offset(beam_half(s, &last.section)?);
    let offs = vec![off; pts.len() - 1];
    let mut handles = Vec::new();
    for k in 0..offs.len() {
        {
            let (a, b) = super::duct::shifted(&pts, &offs, k);
            let (h, _) = add_beam(s, &last, a, b, str_param(p, "name").filter(|_| handles.is_empty()))?;
            if let Some(l) = label {
                set_label_height(s, h, l)?;
            }
            handles.push(h.hex());
        }
    }
    let trimmed = cleanup(s)?;
    Ok(json!({ "handles": handles, "trimmed": trimmed }))
}

fn run_structedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "structedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_OBJECTS {
        return Err(bad(CMD, format!("select 1 to {MAX_OBJECTS} structural objects")));
    }
    let section = section_param(CMD, p)?;
    let height = number(CMD, p, "height")?;
    let elevation = number(CMD, p, "elevation")?.map(|m| m * 1000.0);
    let rotation = number(CMD, p, "rotation")?.map(f64::to_radians);
    let (rise, plate, gusset) = (number(CMD, p, "rise")?, number(CMD, p, "plate")?, number(CMD, p, "gusset")?);
    let label = number(CMD, p, "labelHeight")?;
    let show = p.get("showLabel").and_then(Value::as_bool);
    let mut next: Vec<(Handle, StructParams)> = Vec::with_capacity(hs.len());
    let mut shifts: Vec<(Handle, f64)> = Vec::new();
    for h in &hs {
        let mut o = s.doc()?.entity(*h).and_then(|e| struct_of(e)).ok_or_else(|| other("Select structural objects only."))?;
        let before = o.half_extent_mm();
        if let Some(sec) = &section {
            o.section = sec.clone();
        }
        // A beam drawn by a face keeps that face where it was: its axis moves by what its half width gained.
        if let (Some(edge), Some((_, old)), Some((_, new))) = (o.kept_edge, before, o.half_extent_mm())
            && (new - old).abs() > 1e-9
        {
            shifts.push((*h, -edge * o.units.to_units(new - old)));
        }
        if let Some(n) = str_param(p, "name") {
            o.name = n.trim().to_string();
        }
        if let Some(v) = height {
            if o.kind != StructKind::Column {
                return Err(bad(CMD, "`height` is for a column: a beam's length is its two points"));
            }
            o.height_mm = v;
        }
        if rotation.is_some() && o.kind != StructKind::Column {
            return Err(bad(CMD, "`rotation` is for a column: a beam follows its two points"));
        }
        if let Some(v) = rise {
            if o.kind != StructKind::Beam {
                return Err(bad(CMD, "`rise` is for a beam: a column stands upright"));
            }
            o.rise_mm = v;
        }
        o.plate_mm = plate.unwrap_or(o.plate_mm);
        o.gusset_mm = gusset.unwrap_or(o.gusset_mm);
        o.elevation_mm = elevation.unwrap_or(o.elevation_mm);
        o.label_height_mm = label.unwrap_or(o.label_height_mm);
        o.show_label = show.unwrap_or(o.show_label);
        o.validate().map_err(doc_err)?;
        next.push((*h, o));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, o) in &next {
        // A beam changing section changes its cut ends: they are found again below.
        d.regenerate_struct(*h, o).map_err(doc_err)?;
        if let Some(r) = rotation {
            d.modify_entity(*h, |e| {
                if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                    i.rotation = r;
                }
            })
            .map_err(doc_err)?;
        }
    }
    for (h, by) in shifts {
        d.modify_entity(h, |e| {
            if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                let left = Vec2::from_angle(i.rotation).perp() * by;
                i.insert.x += left.x;
                i.insert.y += left.y;
            }
        })
        .map_err(doc_err)?;
    }
    cleanup(s)?;
    Ok(json!({ "changed": next.len() }))
}

fn run_structtakeoff(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "structtakeoff";
    let comma = match str_param(p, "decimal").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("comma") => true,
        Some("point") => false,
        Some(_) => return Err(bad(CMD, "`decimal` is comma or point")),
    };
    let space = s.space();
    let phase = super::archtakeoff::phase_of(p, CMD)?;
    let scope = Scope::counted(CMD, s, p)?;
    let d = scope.drawing(s.doc()?);
    let (read, t) = (d.model.iter().count(), d.in_phase(phase).struct_takeoff(&space));
    drop(d);
    let mut out = serde_json::to_value(&t).map_err(|e| other(e.to_string()))?;
    if let Some(path) = str_param(p, "path").map(str::trim).filter(|x| !x.is_empty()) {
        if path.len() > 1024 || path.contains('\0') {
            return Err(bad(CMD, "`path` is not a usable file name"));
        }
        let path = std::path::Path::new(path);
        crate::file_access::check_write(path).map_err(other)?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        }
        let bytes = if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx")) {
            t.to_xlsx(s.words).map_err(doc_err)?
        } else {
            let mut b = vec![0xEF, 0xBB, 0xBF];
            b.extend_from_slice(t.csv(comma, s.words).as_bytes());
            b
        };
        std::fs::write(path, bytes).map_err(|e| other(format!("Cannot write {}: {e}", path.display())))?;
        out["path"] = json!(path.display().to_string());
    }
    Ok(scope.told(s, read, out))
}

fn run_structcleanup(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({ "regenerated": cleanup(s)? }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Point,
    Section,
    Height,
    Elevation,
    Rotation,
}

fn echo_section(s: &mut Session, text: &str) {
    if let Some(x) = parse_section(text) {
        s.echo(format!("Section {}: {:.0} x {:.0} mm, {:.1} kg/m", x.designation(), x.h_mm, x.b_mm, x.kg_m));
    } else if let Some(c) = parse_concrete(text) {
        s.echo(format!(
            "Section {}: {:.0} x {:.0} mm, {:.0} kg/m",
            c.designation(),
            c.height_mm,
            c.width_mm,
            c.area_m2() * cadcraft_doc::CONCRETE_KG_M3
        ));
    }
}

struct ColumnAddM {
    last: StructLastUsed,
    rotation_deg: f64,
    ask: Ask,
}

impl ColumnAddM {
    fn new(s: &Session) -> Self {
        ColumnAddM { last: s.last_used.structure.clone(), rotation_deg: 0.0, ask: Ask::Point }
    }
    fn settings(&self, s: &mut Session) {
        s.echo(format!(
            "Current settings: Section = {}, Height = {:.0} mm, Elevation = {:.2} m, Rotation = {:.0}, Point = {}",
            self.last.section,
            self.last.column_height_mm,
            self.last.column_elevation_mm / 1000.0,
            self.rotation_deg,
            ANCHORS[self.last.column_anchor.min(ANCHORS.len() - 1)]
        ));
    }
}

fn parse_number(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

impl Interactive for ColumnAddM {
    fn name(&self) -> &'static str {
        "COLUMNADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Section => Prompt::new("Enter the section (e.g. HEA 200 or BA 300x500)", Accept::TEXT).default(self.last.section.clone()),
            Ask::Height => Prompt::new("Enter the height of the column (mm)", Accept::NUMBER).default(format!("{:.0}", self.last.column_height_mm)),
            Ask::Elevation => {
                Prompt::new("Enter the elevation of the foot (m)", Accept::NUMBER).default(format!("{:.2}", self.last.column_elevation_mm / 1000.0))
            }
            Ask::Rotation => Prompt::new("Enter the rotation (degrees)", Accept::NUMBER).default(format!("{:.0}", self.rotation_deg)),
            Ask::Point => Prompt::new("Specify the position of the column", Accept::POINT).kw(&["Section", "Height", "Elevation", "Rotation"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        if self.ask != Ask::Point {
            match (self.ask, text.as_deref()) {
                (Ask::Section, Some(t)) => match designation(t) {
                    Some(d) => {
                        self.last.section = d;
                        echo_section(s, &self.last.section);
                    }
                    None => s.echo("Enter a section of the table (IPN, IPE, HEA, HEB or UPN with a size, e.g. HEA 200) or a concrete one (BA 300x500, BA \u{d8}400)."),
                },
                (Ask::Height, Some(t)) => match parse_number(t).filter(|v| *v >= 10.0) {
                    Some(v) => self.last.column_height_mm = v,
                    None => s.echo("Requires a height in mm."),
                },
                (Ask::Elevation, Some(t)) => match parse_number(t) {
                    Some(v) => self.last.column_elevation_mm = v * 1000.0,
                    None => s.echo("Requires an elevation in metres."),
                },
                (Ask::Rotation, Some(t)) => match parse_number(t) {
                    Some(v) => self.rotation_deg = v,
                    None => s.echo("Requires an angle in degrees."),
                },
                _ => {}
            }
            self.ask = Ask::Point;
            self.settings(s);
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Section" => self.ask = Ask::Section,
                    "Height" => self.ask = Ask::Height,
                    "Elevation" => self.ask = Ask::Elevation,
                    "Rotation" => self.ask = Ask::Rotation,
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                let tol = snap_tolerance(s, None)?;
                let at = snapped(s, p, tol)?;
                let at = column_centre(s, &self.last.section, self.last.column_anchor, at, self.rotation_deg.to_radians())?;
                match add_column(s, &self.last, at, self.rotation_deg.to_radians(), None) {
                    Ok((_, tag)) => {
                        s.last_used.structure = self.last.clone();
                        cleanup(s)?;
                        s.echo(format!("Column {tag} {}", self.last.section));
                    }
                    Err(e) => s.echo(e.to_string()),
                }
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn cycle_alignment(&mut self, s: &mut Session) -> Option<String> {
        if self.ask != Ask::Point {
            return None;
        }
        self.last.column_anchor = (self.last.column_anchor + 1) % ANCHORS.len();
        s.last_used.structure.column_anchor = self.last.column_anchor;
        Some(format!("Point = {}", ANCHORS[self.last.column_anchor]))
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The column as it will stand, filled, with the point Tab chose on the cursor.
        if self.ask != Ask::Point {
            return Vec::new();
        }
        let (Ok(d), Ok(section)) = (s.doc(), section_of(&self.last.section)) else { return Vec::new() };
        let mut p = StructParams::column_of("C", section, HvacUnits::of(d));
        p.show_label = false;
        let rotation = self.rotation_deg.to_radians();
        let Ok(at) = column_centre(s, &self.last.section, self.last.column_anchor, c, rotation) else { return Vec::new() };
        p.preview_column(at, rotation)
    }
}

struct BeamAddM {
    last: StructLastUsed,
    /// The points clicked, and for each beam laid the offset of its axis to the left of the line and the beam.
    pts: Vec<Vec2>,
    offs: Vec<f64>,
    handles: Vec<Handle>,
    ask: Ask,
}

impl BeamAddM {
    fn new(s: &Session) -> Self {
        let mut last = s.last_used.structure.clone();
        // A beam is an IPE or an IPN, not the HEA the columns start with: a column's section is kept only when it was chosen.
        if last.section == StructLastUsed::default().section {
            last.section = "IPE 240".into();
        }
        BeamAddM { last, pts: Vec::new(), offs: Vec::new(), handles: Vec::new(), ask: Ask::Point }
    }
    fn settings(&self, s: &mut Session) {
        s.echo(format!(
            "Current settings: Section = {}, Underside = {:.2} m, Justification = {}",
            self.last.section,
            self.last.beam_elevation_mm / 1000.0,
            self.last.beam_justification.name()
        ));
    }
    /// How far to the left of the line clicked the axis of a beam laid now lies.
    fn offset(&self, s: &Session) -> f64 {
        beam_half(s, &self.last.section).map_or(0.0, |h| self.last.beam_justification.offset(h))
    }
    /// Lays beam `k` again on its axis (its corner with the next one, or its own end when there is none).
    fn relay(&self, s: &mut Session, k: usize) -> Result<()> {
        if let Some(h) = self.handles.get(k).copied() {
            let (a, b) = super::duct::shifted(&self.pts, &self.offs, k);
            s.doc_mut()?.set_beam_axis(h, a, b).map_err(doc_err)?;
        }
        Ok(())
    }
    /// The beam as it will be laid from the last point to `c`.
    fn axis_to(&self, s: &Session, c: Vec2) -> Option<(Vec2, Vec2)> {
        self.pts.last().filter(|l| !l.near(c, 1e-9))?;
        let (mut pts, mut offs) = (self.pts.clone(), self.offs.clone());
        pts.push(c);
        offs.push(self.offset(s));
        Some(super::duct::shifted(&pts, &offs, offs.len() - 1))
    }
}

impl Interactive for BeamAddM {
    fn name(&self) -> &'static str {
        "BEAMADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn cycle_alignment(&mut self, s: &mut Session) -> Option<String> {
        if self.ask != Ask::Point {
            return None;
        }
        self.last.beam_justification = self.last.beam_justification.next();
        s.last_used.structure.beam_justification = self.last.beam_justification;
        Some(format!("Justification = {}", self.last.beam_justification.name()))
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Section => Prompt::new("Enter the section (e.g. IPE 240 or BA 300x500)", Accept::TEXT).default(self.last.section.clone()),
            Ask::Elevation => Prompt::new("Enter the elevation of the underside (m)", Accept::NUMBER)
                .default(format!("{:.2}", self.last.beam_elevation_mm / 1000.0)),
            _ => match self.pts.last().copied() {
                None => Prompt::new("Specify start point of beam", Accept::POINT).kw(&["Section", "Elevation"]),
                last => Prompt::new("Specify next point", Accept::POINT).kw(&["Undo"]).base_opt(last),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        if matches!(self.ask, Ask::Section | Ask::Elevation) {
            match (self.ask, text.as_deref()) {
                (Ask::Section, Some(t)) => match designation(t) {
                    Some(d) => {
                        self.last.section = d;
                        echo_section(s, &self.last.section);
                    }
                    None => s.echo("Enter a section of the table (IPN, IPE, HEA, HEB or UPN with a size, e.g. IPE 240) or a concrete one (BA 300x500, BA \u{d8}400)."),
                },
                (Ask::Elevation, Some(t)) => match parse_number(t) {
                    Some(v) => self.last.beam_elevation_mm = v * 1000.0,
                    None => s.echo("Requires an elevation in metres."),
                },
                _ => {}
            }
            self.ask = Ask::Point;
            self.settings(s);
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) => {
                match k.as_str() {
                    "Section" => self.ask = Ask::Section,
                    "Elevation" => self.ask = Ask::Elevation,
                    "Undo" => {
                        // The last beam goes with its point, and the one before it gets its own end back.
                        self.pts.pop();
                        if let Some(h) = self.handles.pop() {
                            s.doc_mut()?.remove_entity(h);
                            self.offs.pop();
                            if let Some(k) = self.handles.len().checked_sub(1) {
                                self.relay(s, k)?;
                            }
                            cleanup(s)?;
                        }
                    }
                    _ => {}
                }
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                let tol = snap_tolerance(s, None)?;
                let p = snapped(s, p, tol)?;
                if let Some(prev) = self.pts.last().copied() {
                    if prev.near(p, 1e-9) {
                        return Ok(Step::Continue);
                    }
                    self.pts.push(p);
                    self.offs.push(self.offset(s));
                    let k = self.offs.len() - 1;
                    let (a, b) = super::duct::shifted(&self.pts, &self.offs, k);
                    match add_beam(s, &self.last, a, b, None) {
                        Ok((h, tag)) => {
                            self.handles.push(h);
                            // The beam before meets this one at the corner of their faces.
                            if k > 0 {
                                self.relay(s, k - 1)?;
                            }
                            s.last_used.structure = self.last.clone();
                            cleanup(s)?;
                            s.echo(format!("Beam {tag} {}", self.last.section));
                        }
                        Err(e) => {
                            self.pts.pop();
                            self.offs.pop();
                            s.echo(e.to_string());
                        }
                    }
                } else {
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        match self.pts.last() {
            Some(p) => vec![cadcraft_doc::EntityKind::Line(cadcraft_doc::Line { a: p.to3(0.0), b: c.to3(0.0) })],
            None => Vec::new(),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The beam under way, as wide as its section, on the line Tab chose; before the first point, a length of it on the cursor.
        if self.ask != Ask::Point {
            return Vec::new();
        }
        let Ok(d) = s.doc() else { return Vec::new() };
        let units = HvacUnits::of(d);
        let Ok(section) = section_of(&self.last.section) else { return Vec::new() };
        let mut p = StructParams::beam_of("B", section, 1.0, units);
        p.show_label = false;
        let (a, b) = match self.axis_to(s, c) {
            Some(ab) => ab,
            None if self.pts.is_empty() => {
                let at = c + Vec2::new(0.0, self.offset(s));
                (at, at + Vec2::new(units.to_units(1000.0), 0.0))
            }
            None => return Vec::new(),
        };
        p.preview_beam(a, b)
    }
}
