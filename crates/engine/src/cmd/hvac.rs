//! Ventilation in plan: SPACEADD draws a space (a room's outline, its use and occupants, the
//! fresh air it needs), AIRTERMINALADD places diffusers and grilles one by one or spread over a
//! space, AIRTERMINALMODELEDIT lists, creates, changes and deletes the drawing's air terminal
//! models; SPACEEDIT and AIRTERMINALEDIT change spaces and terminals already drawn.

use cadcraft_doc::{
    AirDirection, Distribution, Drawing, EntityKind, Handle, HeightSource, HvacUnits, MAX_DISTRIBUTED, MAX_SPACE_VERTICES, SpaceParams, TerminalKind,
    TerminalModel, TerminalParams, distribute_in_polygon, hung_at, smallest_model_for, space_of, standard_air_terminal_models,
};
use cadcraft_geom::Vec2;
use cadcraft_hvac::RoomUse;
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("spaceadd", "Space", run_spaceadd)
            .menu(&["Draw", "HVAC", "Space"])
            .params(
                "{points | handle (closed polyline), name?, use?: office|meeting|lightWorkshop|workshop|toilet|shower|\
                 showerToilet|sanitary|washbasins (a workplace) | kitchen|bathroom|wetRoom|wc|mainRoom (a dwelling), building?: tertiary|dwelling (the use \
                 becomes one of that building when it is not), occupants? (0 or more), fixtures?, collective?, mainRooms? (of the dwelling, for its flows), \
                 multipleWc? (the dwelling has two toilets or more), dwelling? (its name: its rooms are added up by DWELLINGCHECK), selfAdjusting? \
                 (humidity-controlled ventilation: flows of the product's approval, by hand), hood? (a kitchen with a hood connected: a lower flow, by hand), \
                 flow? (m³/h), showFlow? (false: the label does not show the flow), area? (m², \
                 given by hand; null: the outline's), voidHeight? (mm available above the false ceiling for ducts), labelHeight? (mm), \
                 ceilingHeight? (m under the ceiling, or \"auto\": read on the plan from a text HSP…, the false ceiling, the walls, else the \
                 usual one of its use, marked supposed), winterTemp? summerTemp? (°C it is heated and cooled to; null: 19 and 26, Code de l'énergie R241-26 and R241-30), heated? cooled?} \
                 → {handle, area (m²), flow (m³/h), ceilingHeight (m), heightSource: typed|text|ceiling|walls|supposed, volume (m³), winterTemp, summerTemp}",
            )
            .interactive(|s| Ok(Box::new(SpaceAddM::new(s)))),
        CommandSpec::new("dwellingcheck", "Dwelling Check", run_dwellingcheck)
            .menu(&["Draw", "HVAC", "Dwelling Check"])
            .params("{} → {dwellings: [{name, mainRooms, mainRoomsDrawn, selfAdjusting, extract, kitchen, totalMin, kitchenMin, ok}]} (order of 24 March 1982, art. 4)"),
        CommandSpec::new("airterminaladd", "Air Terminal", run_airterminaladd)
            .menu(&["Draw", "HVAC", "Air Terminal"])
            .params(
                "{at | space (handle) with count? or rows?+cols?, model? | type?: squareCeiling|round|rectangular|linear|extract, \
                 flow? (m³/h per terminal; spread over a space: its flow shared), air?: supply|extract|fresh|exhaust, rotation? (degrees), \
                 ceilingSnap? (true: at the centre of the ceiling tile it is on, see CEILINGADD), labelHeight? (mm)} → {handles, model, flow}",
            )
            .interactive(|s| Ok(Box::new(TerminalAddM::new(s)))),
        CommandSpec::new("spaceedit", "Edit Space", run_spaceedit)
            .params(
                "{handle | handles, name?, use?, building?: tertiary|dwelling, occupants?, fixtures?, collective?, mainRooms?, multipleWc?, dwelling?, \
                 selfAdjusting?, hood?, showFlow?, \
                 area? (m²; null: the outline's), flow? (m³/h; null: the labour code's or the dwelling order's), \
                 voidHeight? (mm available above the false ceiling for ducts; null: the unit's), ceilingHeight? (m, \"auto\" or null), \
                 winterTemp? summerTemp? (°C or null), heated? cooled?} \
                 → {regenerated, flow, ceilingHeight, heightSource, volume, winterTemp, summerTemp, notes (the false ceiling over the rooms follows a height given; one that also covers rooms of another height stays, and it is said)}",
            )
            .interactive(|s| Ok(Box::new(SpaceEditM::new(s)))),
        CommandSpec::new("airterminaledit", "Edit Air Terminal", run_airterminaledit)
            .params(
                "{handle | handles, model? (a name or auto), type?, flow? (m³/h), air?: supply|extract|fresh|exhaust, rotation? (degrees), altitude? (m: the underside, or null), \
                 neck? (mm: the duct connection of these terminals alone, their model and the others keep theirs), noise? (8 numbers, or null: the sound power they make themselves, dB from 63 to 8000 Hz, from the maker's sheet; \
                 their model keeps it)} \
                 → {regenerated}",
            )
            .interactive(|s| Ok(Box::new(TerminalEditM::new(s)))),
        CommandSpec::new("airterminalmodeledit", "Air Terminal Models", run_modeledit).menu(&["Draw", "HVAC", "Air Terminal Models"]).params(
            "{} → {models} | {name, type?, width? (mm), depth? (mm), slots?, neck? (mm), maxFlow? (m³/h), pressureDrop? (Pa), noise? (8 numbers: its own sound power, dB from 63 to 8000 Hz), copyFrom?} \
             → {model} | {delete: name}",
        ),
    ]
}

/// What AIRTERMINALADD remembers between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalLastUsed {
    pub kind: TerminalKind,
    /// The type was chosen (a tool of the palette, the Type option or a model): it stays whatever the air. Otherwise it follows the air.
    pub kind_chosen: bool,
    /// The model chosen, or empty for the smallest that carries the flow.
    pub model: String,
    pub flow_m3h: f64,
    pub air: AirDirection,
}

impl Default for TerminalLastUsed {
    fn default() -> Self {
        TerminalLastUsed { kind: TerminalKind::SquareCeiling, kind_chosen: false, model: String::new(), flow_m3h: 150.0, air: AirDirection::Supply }
    }
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

// =====================================================================================
// SPACEADD
// =====================================================================================

fn room_use(text: &str, fixtures: u32) -> Option<RoomUse> {
    Some(match text.trim().to_ascii_lowercase().as_str() {
        "office" => RoomUse::Office,
        "meeting" | "dining" | "sales" => RoomUse::DiningSalesMeeting,
        "lightworkshop" | "light" => RoomUse::LightWorkshop,
        "workshop" => RoomUse::OtherWorkshop,
        "toilet" => RoomUse::Toilet,
        "shower" => RoomUse::Shower,
        "showertoilet" => RoomUse::ShowerWithToilet,
        "sanitary" => RoomUse::GroupedSanitary { fixtures },
        "washbasins" => RoomUse::GroupedWashbasins { fixtures },
        "kitchen" => RoomUse::Kitchen,
        "bathroom" => RoomUse::Bathroom,
        "wetroom" | "otherwetroom" => RoomUse::OtherWetRoom,
        "wc" => RoomUse::Wc,
        "mainroom" | "living" | "bedroom" => RoomUse::MainRoom,
        _ => return None,
    })
}

fn room_name(r: RoomUse) -> &'static str {
    match r {
        RoomUse::Office => "Office",
        RoomUse::DiningSalesMeeting => "Meeting",
        RoomUse::LightWorkshop => "LIght",
        RoomUse::OtherWorkshop => "Workshop",
        RoomUse::Toilet => "Toilet",
        RoomUse::Shower => "SHower",
        RoomUse::ShowerWithToilet => "ShowerToilet",
        RoomUse::GroupedSanitary { .. } => "SAnitary",
        RoomUse::GroupedWashbasins { .. } => "WAshbasins",
        RoomUse::Kitchen => "Kitchen",
        RoomUse::Bathroom => "Bathroom",
        RoomUse::OtherWetRoom => "WEtroom",
        RoomUse::Wc => "WC",
        RoomUse::MainRoom => "MAinroom",
    }
}

const ROOM_KEYWORDS: &[&str] = &[
    "Office",
    "Meeting",
    "LIght",
    "Workshop",
    "Toilet",
    "SHower",
    "ShowerToilet",
    "SAnitary",
    "WAshbasins",
    "Kitchen",
    "Bathroom",
    "WEtroom",
    "WC",
    "MAinroom",
];

/// The room a space of `building` (tertiary: a workplace, dwelling: a home) takes when it changes building: its own when it is of
/// that building, else the first use of it.
fn in_building(room: RoomUse, dwelling: bool) -> RoomUse {
    match (room.is_dwelling(), dwelling) {
        (a, b) if a == b => room,
        (_, true) => RoomUse::MainRoom,
        (_, false) => RoomUse::Office,
    }
}

/// `building` in a call: `Some(true)` for a dwelling.
fn building_param(cmd: &str, p: &Value) -> Result<Option<bool>> {
    match str_param(p, "building").map(|t| t.trim().to_ascii_lowercase()) {
        None => Ok(None),
        Some(t) if t == "tertiary" || t == "workplace" => Ok(Some(false)),
        Some(t) if t == "dwelling" || t == "housing" || t == "residential" => Ok(Some(true)),
        Some(_) => Err(bad(cmd, "`building` must be tertiary or dwelling")),
    }
}

/// The options of a space a call gives (`mainRooms`, `multipleWc`, `showFlow`, `area` with null for the outline's) over `o`.
fn space_options(cmd: &str, p: &Value, mut o: cadcraft_doc::SpaceOptions) -> Result<cadcraft_doc::SpaceOptions> {
    if p.get("mainRooms").is_some_and(|v| !v.is_null()) {
        o.main_rooms = u32_param(cmd, p, "mainRooms", 3)?;
    }
    if let Some(v) = p.get("multipleWc").and_then(Value::as_bool) {
        o.multiple_wc = v;
    }
    if let Some(v) = p.get("showFlow").and_then(Value::as_bool) {
        o.show_flow = v;
    }
    match p.get("area") {
        None => {}
        Some(Value::Null) => o.area_m2 = None,
        Some(_) => o.area_m2 = positive_param(cmd, p, "area")?,
    }
    match p.get("emitter") {
        None => {}
        Some(v) if v.is_null() || v.as_str() == Some("auto") => o.emitter = None,
        Some(v) => {
            let kind = serde_json::from_value(v.clone()).map_err(|_| bad(cmd, "`emitter` is radiators, underfloor, units, electric or auto"))?;
            o.emitter = Some(kind);
        }
    }
    if let Some(name) = str_param(p, "dwelling") {
        o.dwelling = name.trim().to_string();
    }
    if let Some(v) = p.get("selfAdjusting").and_then(Value::as_bool) {
        o.self_adjusting = v;
    }
    if let Some(v) = p.get("hood").and_then(Value::as_bool) {
        o.hood = v;
    }
    // A height typed (m), null for none; "auto" is read on the plan by the caller, which has the outline.
    match p.get("ceilingHeight") {
        None => {}
        Some(Value::String(t)) if t == "auto" => {}
        Some(Value::Null) => (o.ceiling_height_m, o.height_source) = (None, HeightSource::Typed),
        Some(_) => (o.ceiling_height_m, o.height_source) = (positive_param(cmd, p, "ceilingHeight")?, HeightSource::Typed),
    }
    for (key, slot) in [("winterTemp", &mut o.winter_c), ("summerTemp", &mut o.summer_c)] {
        match p.get(key) {
            None => {}
            Some(Value::Null) => *slot = None,
            Some(v) => *slot = Some(v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("`{key}` must be a number (°C)")))?),
        }
    }
    if let Some(v) = p.get("heated").and_then(Value::as_bool) {
        o.heated = v;
    }
    if let Some(v) = p.get("cooled").and_then(Value::as_bool) {
        o.cooled = v;
    }
    Ok(o)
}

/// Whether a call asks for the height under the ceiling to be read on the plan.
fn height_auto(p: &Value) -> bool {
    p.get("ceilingHeight").and_then(Value::as_str) == Some("auto")
}

/// Reads the height under the ceiling of space `p` (outline `world`, drawing coordinates) on the plan.
fn detect_height(d: &Drawing, p: &mut SpaceParams, world: &[Vec2], level: Option<&str>) {
    let (h, from) = d.detect_ceiling_height(p, world, level);
    (p.options.ceiling_height_m, p.options.height_source) = (Some(h), from);
}

/// What a call returns about a space's height and volume.
fn height_value(p: &SpaceParams) -> Value {
    json!({
        "ceilingHeight": p.options.ceiling_height_m, "heightSource": p.options.height_source.name(), "volume": p.volume_m3(),
        "winterTemp": p.winter_c(), "summerTemp": p.summer_c(),
    })
}

/// DWELLINGCHECK: what each dwelling extracts against what the order of 1982 asks of it (article 4).
fn run_dwellingcheck(s: &mut Session, _p: &Value) -> Result<Value> {
    let checks = s.doc()?.dwelling_checks();
    if checks.is_empty() {
        s.echo("No dwelling: give the rooms of a dwelling its name (Properties, Dwelling).");
    }
    let mut out = Vec::new();
    for d in &checks {
        // One line per fact, each with text between its values, so the command line can translate them.
        s.echo(format!(
            "Dwelling {}, {} main rooms: {:.0} m³/h extracted of {:.0} at the least: {}",
            d.name,
            d.main_rooms,
            d.extract_m3h,
            d.total_min_m3h,
            if d.ok() { "OK" } else { "NOT ENOUGH" }
        ));
        if let Some(k) = d.kitchen_min_m3h {
            s.echo(format!("Dwelling {}: kitchen {:.0} m³/h of {k:.0} at the least", d.name, d.kitchen_m3h));
        }
        if d.self_adjusting {
            s.echo(format!("Dwelling {}: humidity-controlled", d.name));
        }
        if d.main_rooms_drawn as u32 != d.main_rooms {
            s.echo(format!("Dwelling {}: {} main rooms drawn", d.name, d.main_rooms_drawn));
        }
        out.push(json!({
            "name": d.name, "mainRooms": d.main_rooms, "mainRoomsDrawn": d.main_rooms_drawn, "selfAdjusting": d.self_adjusting,
            "extract": d.extract_m3h, "kitchen": d.kitchen_m3h, "totalMin": d.total_min_m3h, "kitchenMin": d.kitchen_min_m3h, "ok": d.ok(),
        }));
    }
    Ok(json!({ "dwellings": out }))
}

fn spaces_count(d: &Drawing) -> usize {
    d.model.iter().filter(|e| space_of(e).is_some()).count()
}

/// The vertices of closed polyline `h`, refusing arcs: a space's outline is straight.
pub(super) fn polyline_outline(d: &Drawing, h: Handle) -> Result<Vec<Vec2>> {
    let e = d.entity(h).ok_or_else(|| other("Cannot find that object."))?;
    match &e.kind {
        EntityKind::LwPolyline(p) if p.closed => {
            if p.vertices.iter().any(|v| v.bulge.abs() > 1e-9) {
                return Err(other("The polyline has arcs: a space's outline is made of straight segments."));
            }
            Ok(p.vertices.iter().map(|v| v.p).collect())
        }
        _ => Err(other("Select a closed polyline.")),
    }
}

fn add_space(s: &mut Session, p: SpaceParams) -> Result<(Handle, f64, f64)> {
    let area = p.area_m2();
    let flow = p.flow().map_err(doc_err)?;
    let space = s.space();
    let common = s.current_common();
    let h = s.doc_mut()?.add_space(&space, common, p).map_err(doc_err)?;
    // Drawn under a false ceiling: its height typed moves the ceiling, one not given is the ceiling's.
    let mut said = super::ceilingheight::ceilings_follow(s, &[h])?;
    if s.doc()?.entity(h).and_then(|e| space_of(e)).is_some_and(|p| p.options.ceiling_height_m.is_none())
        && let Some((ceiling, _)) = s.doc()?.ceiling_of_room(h)
    {
        said.extend(super::ceilingheight::rooms_follow(s, ceiling)?);
    }
    said.into_iter().for_each(|m| s.echo(m));
    Ok((h, area, flow))
}

fn u32_param(cmd: &str, p: &Value, key: &str, default: u32) -> Result<u32> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        // A whole number, written 20 or 20.0: a palette field sends the second.
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(f)).map(|f| f as u64))
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number"))),
    }
}

fn positive_param(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite() && *x > 0.0).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a positive number"))),
    }
}

fn run_spaceadd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "spaceadd";
    let mut outline = match (super::curves::handle_param(p, "handle"), p.get("points")) {
        (Some(h), _) => polyline_outline(s.doc()?, h)?,
        (None, Some(Value::Array(raw))) => {
            if raw.len() > MAX_SPACE_VERTICES + 1 {
                return Err(bad(CMD, format!("a space has at most {MAX_SPACE_VERTICES} points")));
            }
            let pts: Option<Vec<Vec2>> = raw.iter().map(super::point_value).collect();
            super::distinct_points(&pts.ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?)
        }
        _ => return Err(bad(CMD, "`points` (3 or more) or `handle` (a closed polyline) is required")),
    };
    if outline.len() > 3 && outline.first().zip(outline.last()).is_some_and(|(a, b)| a.near(*b, 1e-12)) {
        outline.pop();
    }
    let fixtures = u32_param(CMD, p, "fixtures", 1)?;
    let room = match str_param(p, "use") {
        Some(t) => room_use(t, fixtures).ok_or_else(|| bad(CMD, "unknown `use`"))?,
        None => RoomUse::Office,
    };
    let room = building_param(CMD, p)?.map_or(room, |dwelling| in_building(room, dwelling));
    let options = space_options(CMD, p, cadcraft_doc::SpaceOptions::default())?;
    let d = s.doc()?;
    let name = str_param(p, "name").map(str::to_string).unwrap_or_else(|| format!("Space {}", spaces_count(d) + 1));
    let mut space = SpaceParams {
        name,
        room,
        occupants: u32_param(CMD, p, "occupants", 1)?,
        collective: bool_or(p, "collective", true),
        flow_m3h: positive_param(CMD, p, "flow")?,
        void_height_mm: positive_param(CMD, p, "voidHeight")?,
        outline,
        label_height_mm: positive_param(CMD, p, "labelHeight")?.unwrap_or(200.0),
        label_at: None,
        options,
        units: HvacUnits::of(d),
    };
    if height_auto(p) {
        let world = space.outline.clone();
        detect_height(d, &mut space, &world, d.current_level().map(|l| l.name.as_str()));
    }
    let (h, area, flow) = add_space(s, space)?;
    let height = s.doc()?.entity(h).and_then(|e| space_of(e)).map(|p| height_value(&p)).unwrap_or_default();
    Ok(
        json!({ "handle": h.hex(), "area": area, "flow": flow, "ceilingHeight": height["ceilingHeight"], "heightSource": height["heightSource"], "volume": height["volume"] }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpaceAsk {
    Point,
    Object,
    Name,
    Use,
    Occupants,
    Fixtures,
    Flow,
}

struct SpaceAddM {
    pts: Vec<Vec2>,
    name: String,
    room: RoomUse,
    occupants: u32,
    /// A flow the user set, m³/h.
    flow: Option<f64>,
    ask: SpaceAsk,
}

impl SpaceAddM {
    fn new(s: &Session) -> Self {
        let n = s.doc().map(spaces_count).unwrap_or(0) + 1;
        SpaceAddM { pts: Vec::new(), name: format!("Space {n}"), room: RoomUse::Office, occupants: 1, flow: None, ask: SpaceAsk::Point }
    }
    fn params(&self, s: &Session, outline: Vec<Vec2>) -> Result<SpaceParams> {
        Ok(SpaceParams {
            name: self.name.clone(),
            room: self.room,
            occupants: self.occupants,
            collective: true,
            flow_m3h: self.flow,
            void_height_mm: None,
            outline,
            label_height_mm: 200.0,
            label_at: None,
            options: Default::default(),
            units: HvacUnits::of(s.doc()?),
        })
    }
    fn settings(&self, s: &mut Session) {
        let flow = self.flow.map(|f| format!("{f:.0} m³/h")).unwrap_or_else(|| "labour code".into());
        s.echo(format!("Current settings: Name = {}, Use = {}, Occupants = {}, Flow = {flow}", self.name, room_name(self.room), self.occupants));
    }
    /// Adds the space; the points stay when it can't be added, with the reason.
    fn finish(&mut self, s: &mut Session, outline: Vec<Vec2>) -> Result<Step> {
        let p = self.params(s, outline)?;
        if let Err(e) = p.validate() {
            s.echo(e.to_string());
            return Ok(Step::Continue);
        }
        let (_, area, flow) = add_space(s, p)?;
        s.echo(format!("{}: {area:.1} m², {flow:.0} m³/h", self.name));
        Ok(Step::Done)
    }
    fn keyword(&mut self, s: &mut Session, k: &str) -> Result<Step> {
        match k {
            "OBject" => self.ask = SpaceAsk::Object,
            "Name" => self.ask = SpaceAsk::Name,
            "Use" => self.ask = SpaceAsk::Use,
            "OCcupants" => self.ask = SpaceAsk::Occupants,
            "Flow" => self.ask = SpaceAsk::Flow,
            "Undo" => {
                self.pts.pop();
            }
            "Close" if self.pts.len() >= 3 => return self.finish(s, self.pts.clone()),
            _ => {}
        }
        Ok(Step::Continue)
    }
    fn option(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = match &i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, i, text.as_deref()) {
            (SpaceAsk::Object, Input::Pick(hs), _) => {
                let Some(&h) = hs.first() else { return Ok(Step::Continue) };
                match polyline_outline(s.doc()?, h) {
                    Ok(outline) => return self.finish(s, outline),
                    Err(e) => {
                        s.echo(e.to_string());
                        return Ok(Step::Continue);
                    }
                }
            }
            (SpaceAsk::Name, _, Some(t)) if !t.is_empty() => self.name = t.to_string(),
            (SpaceAsk::Use, _, Some(t)) => {
                let fixtures = 1;
                self.room = room_use(t, fixtures).ok_or_else(|| other("Choose one of the listed uses."))?;
                if matches!(self.room, RoomUse::GroupedSanitary { .. } | RoomUse::GroupedWashbasins { .. }) {
                    self.ask = SpaceAsk::Fixtures;
                    return Ok(Step::Continue);
                }
            }
            (SpaceAsk::Occupants, _, Some(t)) => {
                self.occupants = t
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n <= cadcraft_doc::MAX_OCCUPANTS)
                    .ok_or_else(|| other("Requires a whole number of occupants."))?;
            }
            (SpaceAsk::Fixtures, _, Some(t)) => {
                let n = t.parse::<u32>().ok().filter(|n| *n >= 1 && *n <= 10_000).ok_or_else(|| other("Requires a whole number of fixtures."))?;
                self.room = match self.room {
                    RoomUse::GroupedWashbasins { .. } => RoomUse::GroupedWashbasins { fixtures: n },
                    _ => RoomUse::GroupedSanitary { fixtures: n },
                };
            }
            (SpaceAsk::Flow, _, Some(t)) => {
                // 0 goes back to the labour code's flow.
                let f = t.parse::<f64>().ok().filter(|f| f.is_finite() && *f >= 0.0 && *f <= cadcraft_doc::MAX_SPACE_FLOW_M3H);
                self.flow = match f.ok_or_else(|| other("Requires a flow in m³/h (0 for the labour code's)."))? {
                    0.0 => None,
                    f => Some(f),
                };
            }
            (SpaceAsk::Object, Input::Enter | Input::Cancel, _) => {}
            _ => return Ok(Step::Continue),
        }
        self.ask = SpaceAsk::Point;
        self.settings(s);
        Ok(Step::Continue)
    }
}

impl Interactive for SpaceAddM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "SPACEADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            SpaceAsk::Object => return Prompt::new("Select a closed polyline", Accept::SELECT),
            SpaceAsk::Name => return Prompt::new("Enter space name", Accept::TEXT).default(self.name.clone()),
            SpaceAsk::Use => return Prompt::new("Enter space use", super::curves::KW).kw(ROOM_KEYWORDS).default(room_name(self.room)),
            SpaceAsk::Occupants => return Prompt::new("Enter number of occupants", Accept::NUMBER).default(self.occupants.to_string()),
            SpaceAsk::Fixtures => return Prompt::new("Enter number of fixtures", Accept::NUMBER).default("1"),
            SpaceAsk::Flow => {
                return Prompt::new("Enter flow (m³/h, 0 for the labour code)", Accept::NUMBER).default(format!("{:.0}", self.flow.unwrap_or(0.0)));
            }
            SpaceAsk::Point => {}
        }
        let last = self.pts.last().copied();
        match self.pts.len() {
            0 => Prompt::new("Specify first point of space", Accept::POINT).kw(&["OBject", "Name", "Use", "OCcupants", "Flow"]),
            1 | 2 => Prompt::new("Specify next point", Accept::POINT).kw(&["Undo"]).base_opt(last),
            _ => Prompt::new("Specify next point", Accept::POINT).kw(&["Close", "Undo"]).base_opt(last),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != SpaceAsk::Point {
            return self.option(s, i);
        }
        match i {
            Input::Keyword(k) => self.keyword(s, &k),
            Input::Point(p) => {
                if self.pts.len() < MAX_SPACE_VERTICES && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.pts.push(p);
                }
                Ok(Step::Continue)
            }
            Input::Enter if self.pts.len() >= 3 => self.finish(s, self.pts.clone()),
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<EntityKind> {
        let mut pts = self.pts.clone();
        if pts.is_empty() || self.ask != SpaceAsk::Point {
            return Vec::new();
        }
        pts.push(c);
        if let Some(first) = self.pts.first() {
            pts.push(*first);
        }
        pts.windows(2).filter_map(|w| Some(EntityKind::Line(cadcraft_doc::Line { a: w.first()?.to3(0.0), b: w.get(1)?.to3(0.0) }))).collect()
    }
}

// =====================================================================================
// AIRTERMINALADD
// =====================================================================================

fn model_named(d: &Drawing, name: &str) -> Result<TerminalModel> {
    d.available_air_terminal_models()
        .into_iter()
        .find(|m| m.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| other(format!("Cannot find air terminal model \"{}\".", name.trim())))
}

/// The model to place: `model` when one is named, else the smallest of `kind` for `flow`.
fn choose_model(d: &Drawing, model: &str, kind: TerminalKind, flow: f64) -> Result<TerminalModel> {
    if !model.trim().is_empty() {
        return model_named(d, model);
    }
    smallest_model_for(&d.available_air_terminal_models(), kind, flow)
        .ok_or_else(|| other(format!("No {} model carries {flow:.0} m³/h: place more terminals, or add a larger model.", kind.name())))
}

/// Places one terminal of `model` per point; a standard model used is copied into the drawing.
/// `look` is the label's height and the altitude of the underside, mm, when it was given: else it is at the height of the false ceiling over it,
/// or the usual one of its kind.
fn place(
    s: &mut Session,
    model: TerminalModel,
    flow: f64,
    air: AirDirection,
    look: (f64, Option<Option<f64>>),
    at: &[Vec2],
    rotation: f64,
) -> Result<Vec<Handle>> {
    let (label_mm, given) = look;
    let bottom_mm = given.unwrap_or(Some(model.kind.usual_bottom_mm()));
    let mut p = TerminalParams { model, flow_m3h: flow, air, label_height_mm: label_mm, bottom_mm, units: HvacUnits::of(s.doc()?) };
    p.validate().map_err(doc_err)?;
    let space = s.space();
    let common = s.current_common();
    let d = s.doc_mut()?;
    let mut handles = Vec::with_capacity(at.len());
    for pt in at {
        if given.is_none() && p.model.kind.in_ceiling() {
            p.bottom_mm = hung_at(d, *pt, 0.0).ceiling_mm.or(bottom_mm);
        }
        handles.push(d.add_air_terminal(&space, common.clone(), &p, *pt, rotation).map_err(doc_err)?);
    }
    if d.air_terminal_model(&p.model.name).is_none() {
        d.air_terminal_models.push(p.model.clone());
    }
    Ok(handles)
}

/// Points spread over space `h` and the flow per terminal (the space's flow shared, unless
/// `flow` is given).
fn spread(d: &Drawing, h: Handle, how: Distribution, flow: Option<f64>) -> Result<(Vec<Vec2>, f64)> {
    let (sp, outline) = d.space_outline(h).ok_or_else(|| other("Select a space."))?;
    let pts = distribute_in_polygon(&outline, how).map_err(doc_err)?;
    let total = sp.flow().map_err(doc_err)?;
    let each = flow.unwrap_or(total / pts.len().max(1) as f64);
    Ok((pts, each))
}

/// The kind of terminal a direction starts with: a diffuser for supply, a valve for extract, a
/// louvre on the outside of the building for fresh air and exhaust.
fn default_kind(air: AirDirection) -> TerminalKind {
    match air {
        AirDirection::Supply => TerminalKind::SquareCeiling,
        AirDirection::Extract => TerminalKind::Extract,
        AirDirection::Fresh | AirDirection::Exhaust => TerminalKind::Louvre,
    }
}

pub(super) fn run_airterminaladd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "airterminaladd";
    let air = match str_param(p, "air") {
        Some(t) => AirDirection::parse(t).ok_or_else(|| bad(CMD, "`air` must be supply, extract, fresh or exhaust"))?,
        None => AirDirection::Supply,
    };
    let kind = match str_param(p, "type") {
        Some(t) => TerminalKind::parse(t).ok_or_else(|| bad(CMD, "unknown `type`"))?,
        None => default_kind(air),
    };
    let flow = positive_param(CMD, p, "flow")?;
    let rotation = super::f64_or(p, "rotation", 0.0).to_radians();
    let label_mm = positive_param(CMD, p, "labelHeight")?.unwrap_or(100.0);
    let (points, each) = match (super::curves::handle_param(p, "space"), super::point_param(p, "at")) {
        (Some(h), _) => {
            let count = |k| u32_param(CMD, p, k, 0).map(|n| n as usize);
            let how = match (count("rows")?, count("cols")?, count("count")?) {
                (r, c, _) if r > 0 && c > 0 => Distribution::Grid { rows: r, cols: c },
                (_, _, n) => Distribution::Count(n.max(1)),
            };
            spread(s.doc()?, h, how, flow)?
        }
        (None, Some(at)) => (vec![at], flow.unwrap_or(TerminalLastUsed::default().flow_m3h)),
        _ => return Err(bad(CMD, "`at` ([x, y]) or `space` (a space's handle) is required")),
    };
    // In a false ceiling the terminals are put at the centre of the tile they are on.
    let points: Vec<Vec2> = if p.get("ceilingSnap").and_then(Value::as_bool).unwrap_or(false) {
        let space = s.space();
        points.into_iter().map(|q| s.doc().ok().and_then(|d| d.ceiling_tile_centre(&space, q)).unwrap_or(q)).collect()
    } else {
        points
    };
    let model = choose_model(s.doc()?, str_param(p, "model").unwrap_or(""), kind, each)?;
    let name = model.name.clone();
    let bottom = super::altitude_param(CMD, p)?;
    let handles = place(s, model, each, air, (label_mm, bottom), &points, rotation)?;
    Ok(json!({ "handles": handles.iter().map(|h| h.hex()).collect::<Vec<_>>(), "model": name, "flow": each }))
}

#[derive(Clone, Copy, PartialEq)]
enum TermAsk {
    Location,
    Rotation(Vec2),
    Type,
    Size,
    Flow,
    Air,
    Space,
    Count(Handle),
}

struct TerminalAddM {
    last: TerminalLastUsed,
    ask: TermAsk,
    /// The point of the face the cursor holds: Tab goes round them.
    anchor: super::Anchor,
}

impl TerminalAddM {
    fn new(s: &Session) -> Self {
        TerminalAddM { last: s.last_used.air_terminal.clone(), ask: TermAsk::Location, anchor: super::Anchor::CENTRE }
    }
    fn settings(&self, s: &mut Session) {
        let size = if self.last.model.is_empty() { "Auto".to_string() } else { self.last.model.clone() };
        s.echo(format!(
            "Current settings: Type = {}, Size = {size}, Flow = {:.0} m³/h, Air = {}",
            self.last.kind.keyword(),
            self.last.flow_m3h,
            self.last.air.name()
        ));
    }
    fn remember(&self, s: &mut Session) {
        s.last_used.air_terminal = self.last.clone();
    }
    /// Where the terminal's centre is when the cursor holds its anchor at `at`, the terminal turned by `rotation`.
    fn origin(&self, d: &Drawing, at: Vec2, rotation: f64) -> Vec2 {
        match choose_model(d, &self.last.model, self.last.kind, self.last.flow_m3h) {
            Ok(m) => self.anchor.origin_for(at, HvacUnits::of(d), m.width_mm, m.depth_mm, false, rotation),
            Err(_) => at,
        }
    }
    fn place_at(&mut self, s: &mut Session, at: &[Vec2], flow: f64, rotation: f64) -> Result<()> {
        let model = choose_model(s.doc()?, &self.last.model, self.last.kind, flow)?;
        let name = model.name.clone();
        // By hand, a square face put in a false ceiling takes the place of a tile (a script asks for it: ceilingSnap).
        let (space, mut turn) = (s.space(), rotation);
        let mut seated = at.to_vec();
        if let Some(face) = model.square_face_mm() {
            let d = s.doc()?;
            for p in &mut seated {
                if let Some(seat) = d.ceiling_seat(&space, *p, rotation, face) {
                    (*p, turn) = seat;
                }
            }
        }
        let n = place(s, model, flow, self.last.air, (100.0, None), &seated, turn)?.len();
        s.echo(format!("{n} × {name}, {flow:.0} m³/h"));
        self.remember(s);
        Ok(())
    }
    fn text(i: &Input) -> Option<String> {
        match i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        }
    }
    fn option(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = Self::text(&i);
        match (self.ask, &i, text.as_deref()) {
            (TermAsk::Type, _, Some(t)) => {
                self.last.kind = TerminalKind::parse(t).ok_or_else(|| other("Choose one of the listed types."))?;
                self.last.kind_chosen = true;
                self.last.model.clear();
            }
            (TermAsk::Size, _, Some("?")) => {
                let kind = self.last.kind;
                let names: Vec<String> = s
                    .doc()?
                    .available_air_terminal_models()
                    .into_iter()
                    .filter(|m| m.kind == kind)
                    .map(|m| format!("{} ({:.0} m³/h)", m.name, m.max_flow_m3h))
                    .collect();
                s.echo(format!("Models: {}", names.join(", ")));
                return Ok(Step::Continue);
            }
            (TermAsk::Size, _, Some(t)) if t.eq_ignore_ascii_case("auto") => self.last.model.clear(),
            (TermAsk::Size, _, Some(t)) if !t.is_empty() => {
                let m = model_named(s.doc()?, t)?;
                (self.last.kind, self.last.kind_chosen) = (m.kind, true);
                self.last.model = m.name;
            }
            (TermAsk::Flow, _, Some(t)) => {
                self.last.flow_m3h = t
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite() && *f > 0.0 && *f <= cadcraft_doc::MAX_TERMINAL_FLOW_M3H)
                    .ok_or_else(|| other("Requires a positive flow in m³/h."))?;
            }
            (TermAsk::Air, _, Some(t)) => {
                self.last.air = AirDirection::parse(t).ok_or_else(|| other("Enter Supply, Extract, Fresh or Exhaust."))?;
                if !self.last.kind_chosen {
                    self.last.kind = default_kind(self.last.air);
                }
            }
            (TermAsk::Space, Input::Pick(hs), _) => {
                let d = s.doc()?;
                match hs.iter().find(|h| d.space_outline(**h).is_some()) {
                    Some(&h) => self.ask = TermAsk::Count(h),
                    None => s.echo("Select a space."),
                }
                return Ok(Step::Continue);
            }
            (TermAsk::Count(h), _, Some(t)) => return self.distribute(s, h, t),
            (TermAsk::Count(h), Input::Enter, _) => return self.distribute(s, h, "1"),
            (TermAsk::Rotation(at), _, _) => {
                let angle = match (&i, text.as_deref()) {
                    (Input::Point(p), _) => (*p - at).y.atan2((*p - at).x),
                    (_, Some(t)) => {
                        t.parse::<f64>().ok().filter(|a| a.is_finite()).ok_or_else(|| other("Requires an angle in degrees."))?.to_radians()
                    }
                    _ => 0.0,
                };
                let flow = self.last.flow_m3h;
                let centre = self.origin(s.doc()?, at, angle);
                self.place_at(s, &[centre], flow, angle)?;
            }
            (_, Input::Enter | Input::Cancel, _) => {}
            _ => return Ok(Step::Continue),
        }
        self.ask = TermAsk::Location;
        self.settings(s);
        Ok(Step::Continue)
    }
    /// Spreads terminals over space `h`: `t` is a count, or rows × columns ("2x3").
    fn distribute(&mut self, s: &mut Session, h: Handle, t: &str) -> Result<Step> {
        let parse = |x: &str| x.trim().parse::<usize>().ok().filter(|n| (1..=MAX_DISTRIBUTED).contains(n));
        let how = match t.split_once(['x', 'X', '×', '*']) {
            Some((r, c)) => Distribution::Grid {
                rows: parse(r).ok_or_else(|| other("Enter rows x columns, as 2x3."))?,
                cols: parse(c).ok_or_else(|| other("Enter rows x columns, as 2x3."))?,
            },
            None => Distribution::Count(parse(t).ok_or_else(|| other(format!("Enter 1 to {MAX_DISTRIBUTED} terminals, or rows x columns.")))?),
        };
        let (pts, each) = spread(s.doc()?, h, how, None)?;
        self.place_at(s, &pts, each, 0.0)?;
        Ok(Step::Done)
    }
}

impl Interactive for TerminalAddM {
    fn name(&self) -> &'static str {
        "AIRTERMINALADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn cycle_alignment(&mut self, _s: &mut Session) -> Option<String> {
        matches!(self.ask, TermAsk::Location | TermAsk::Rotation(_)).then(|| {
            self.anchor = self.anchor.next();
            format!("Insertion point = {}", self.anchor.name())
        })
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            TermAsk::Location => Prompt::new("Specify location of air terminal", Accept::POINT).kw(&["Type", "Size", "Flow", "Air", "Distribute"]),
            TermAsk::Rotation(at) => Prompt::new("Specify rotation angle", Accept::POINT_OR_NUMBER).base(at).default("0"),
            TermAsk::Type => Prompt::new("Enter air terminal type", super::curves::KW)
                .kw(&["Square", "Round", "Grille", "Linear", "Extract", "SWirl", "Transfer"])
                .default(self.last.kind.keyword()),
            TermAsk::Size => Prompt::new("Enter model name or [Auto/?]", Accept::TEXT).default(if self.last.model.is_empty() {
                "Auto".to_string()
            } else {
                self.last.model.clone()
            }),
            TermAsk::Flow => Prompt::new("Enter flow per terminal (m³/h)", Accept::NUMBER).default(format!("{:.0}", self.last.flow_m3h)),
            TermAsk::Air => {
                Prompt::new("Enter air direction", super::curves::KW).kw(&["Supply", "Extract", "Fresh", "Exhaust"]).default(match self.last.air {
                    AirDirection::Supply => "Supply",
                    AirDirection::Extract => "Extract",
                    AirDirection::Fresh => "Fresh",
                    AirDirection::Exhaust => "Exhaust",
                })
            }
            TermAsk::Space => Prompt::new("Select space", Accept::SELECT),
            TermAsk::Count(_) => Prompt::new("Enter number of terminals or rows x columns", Accept::TEXT).default("1"),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != TermAsk::Location {
            return self.option(s, i);
        }
        match i {
            Input::Keyword(k) => {
                self.ask = match k.as_str() {
                    "Type" => TermAsk::Type,
                    "Size" => TermAsk::Size,
                    "Flow" => TermAsk::Flow,
                    "Air" => TermAsk::Air,
                    "Distribute" => TermAsk::Space,
                    _ => TermAsk::Location,
                };
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                self.ask = TermAsk::Rotation(p);
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, _c: Vec2) -> Vec<EntityKind> {
        Vec::new()
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The terminal as chosen, under the cursor at once, then turned toward it once placed.
        let Ok(d) = s.doc() else { return Vec::new() };
        let Ok(model) = choose_model(d, &self.last.model, self.last.kind, self.last.flow_m3h) else { return Vec::new() };
        let p = TerminalParams {
            model,
            flow_m3h: self.last.flow_m3h,
            air: self.last.air,
            label_height_mm: 100.0,
            bottom_mm: None,
            units: HvacUnits::of(d),
        };
        let (at, turn) = match self.ask {
            TermAsk::Location => (self.origin(d, c, 0.0), 0.0),
            TermAsk::Rotation(at) if !c.near(at, 1e-9) => {
                let a = (c - at).angle();
                (self.origin(d, at, a), a)
            }
            TermAsk::Rotation(at) => (self.origin(d, at, 0.0), 0.0),
            _ => return Vec::new(),
        };
        let (at, turn) = p.model.square_face_mm().and_then(|face| d.ceiling_seat(&s.space(), at, turn, face)).unwrap_or((at, turn));
        p.preview(at, turn)
    }
}

// =====================================================================================
// AIRTERMINALMODELEDIT
// =====================================================================================

fn model_value(m: &TerminalModel, standard: bool) -> Value {
    let mut v = serde_json::to_value(m).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.insert("standard".into(), json!(standard));
    }
    v
}

pub(super) fn run_modeledit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "airterminalmodeledit";
    if let Some(name) = str_param(p, "delete") {
        let d = s.doc_mut()?;
        let before = d.air_terminal_models.len();
        d.air_terminal_models.retain(|m| !m.name.eq_ignore_ascii_case(name.trim()));
        if d.air_terminal_models.len() == before {
            return Err(other(format!("The drawing has no air terminal model \"{}\".", name.trim())));
        }
        return Ok(json!({ "deleted": name.trim() }));
    }
    let Some(name) = str_param(p, "name") else {
        let d = s.doc()?;
        let models: Vec<Value> = d.available_air_terminal_models().iter().map(|m| model_value(m, d.air_terminal_model(&m.name).is_none())).collect();
        return Ok(json!({ "models": models }));
    };
    let d = s.doc()?;
    let base = match str_param(p, "copyFrom") {
        Some(from) => model_named(d, from)?,
        None => model_named(d, name).ok().unwrap_or_else(|| {
            standard_air_terminal_models().into_iter().next().unwrap_or(TerminalModel {
                name: String::new(),
                kind: TerminalKind::SquareCeiling,
                width_mm: 600.0,
                depth_mm: 600.0,
                slots: 0,
                neck_mm: 160.0,
                max_flow_m3h: 250.0,
                pressure_drop_pa: 15.0,
                noise_db: None,
            })
        }),
    };
    let mut m = TerminalModel { name: name.trim().to_string(), ..base };
    if let Some(t) = str_param(p, "type") {
        m.kind = TerminalKind::parse(t).ok_or_else(|| bad(CMD, "unknown `type`"))?;
        if m.kind == TerminalKind::Linear && m.slots == 0 {
            m.slots = 2;
        }
    }
    if let Some(w) = positive_param(CMD, p, "width")? {
        m.width_mm = w;
        if matches!(m.kind, TerminalKind::SquareCeiling | TerminalKind::Round | TerminalKind::Extract) {
            m.depth_mm = w;
        }
    }
    m.depth_mm = positive_param(CMD, p, "depth")?.unwrap_or(m.depth_mm);
    m.neck_mm = positive_param(CMD, p, "neck")?.unwrap_or(m.neck_mm);
    m.max_flow_m3h = positive_param(CMD, p, "maxFlow")?.unwrap_or(m.max_flow_m3h);
    if let Some(v) = p.get("pressureDrop").filter(|v| !v.is_null()) {
        m.pressure_drop_pa = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| bad(CMD, "`pressureDrop` must be zero or positive"))?;
    }
    if let Some(v) = p.get("slots").filter(|v| !v.is_null()) {
        m.slots = v.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or_else(|| bad(CMD, "`slots` must be a whole number"))?;
    }
    m.noise_db = super::ductnoise::noise_param(CMD, p, "noise")?.unwrap_or(m.noise_db);
    m.validate().map_err(doc_err)?;
    let d = s.doc_mut()?;
    match d.air_terminal_models.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&m.name)) {
        Some(x) => *x = m.clone(),
        None => d.air_terminal_models.push(m.clone()),
    }
    Ok(json!({ "model": model_value(&m, false) }))
}

// =====================================================================================
// SPACEEDIT
// =====================================================================================

/// What SPACEEDIT changes; `None` keeps the space's own value.
#[derive(Clone, Default)]
struct SpaceChange {
    name: Option<String>,
    room: Option<RoomUse>,
    occupants: Option<u32>,
    collective: Option<bool>,
    /// `Some(None)` goes back to the labour code's flow.
    flow: Option<Option<f64>>,
    /// The height available above the false ceiling, mm; `Some(None)` leaves it to the unit's.
    void_height: Option<Option<f64>>,
    /// `Some(true)`: the spaces go into a dwelling (their use one of a dwelling), `Some(false)` a workplace.
    dwelling: Option<bool>,
    /// The options given (`mainRooms`, `multipleWc`, `showFlow`, `area`, the heating and cooling ones), as JSON, laid over each space's own.
    options: Option<Value>,
    /// Whether the height under the ceiling is read on the plan.
    auto_height: bool,
}

/// Most objects one edit changes.
const MAX_EDITED: usize = 10_000;

fn selected_spaces(d: &Drawing, hs: &[Handle]) -> Result<Vec<(Handle, SpaceParams)>> {
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(other(format!("Select 1 to {MAX_EDITED} spaces.")));
    }
    hs.iter().map(|&h| d.entity(h).and_then(|e| space_of(e)).map(|p| (h, p)).ok_or_else(|| other("Select spaces only."))).collect()
}

/// Gives every space of `hs` the change; nothing changes when one of them can't take it.
fn edit_spaces(s: &mut Session, hs: &[Handle], c: &SpaceChange) -> Result<(Vec<f64>, Vec<Value>)> {
    let mut next = Vec::new();
    let d = s.doc()?;
    for (h, mut p) in selected_spaces(d, hs)? {
        if let Some(n) = &c.name {
            p.name = n.clone();
        }
        if let Some(r) = c.room {
            p.room = r;
        }
        if let Some(o) = c.occupants {
            p.occupants = o;
        }
        if let Some(col) = c.collective {
            p.collective = col;
        }
        if let Some(f) = c.flow {
            p.flow_m3h = f;
        }
        if let Some(v) = c.void_height {
            p.void_height_mm = v;
        }
        if let Some(dw) = c.dwelling {
            p.room = in_building(p.room, dw);
        }
        if let Some(o) = &c.options {
            p.options = space_options("spaceedit", o, p.options.clone())?;
        }
        if c.auto_height
            && let Some((_, world)) = d.space_outline(h)
        {
            let level = d.level_name(h);
            detect_height(d, &mut p, &world, Some(level.as_str()).filter(|l| !l.is_empty()));
        }
        p.validate().map_err(doc_err)?;
        next.push((h, p));
    }
    let d = s.doc_mut()?;
    let mut flows = Vec::with_capacity(next.len());
    for (h, p) in &next {
        d.regenerate_space(*h, p).map_err(doc_err)?;
        flows.push(p.flow().map_err(doc_err)?);
    }
    Ok((flows, next.iter().map(|(_, p)| height_value(p)).collect()))
}

fn run_spaceedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "spaceedit";
    let hs = super::arch::handles_param(CMD, p)?;
    let fixtures = u32_param(CMD, p, "fixtures", 1)?;
    let mut c = SpaceChange {
        name: str_param(p, "name").map(str::to_string),
        room: match str_param(p, "use") {
            Some(t) => Some(room_use(t, fixtures).ok_or_else(|| bad(CMD, "unknown `use`"))?),
            None => None,
        },
        occupants: match p.get("occupants") {
            None | Some(Value::Null) => None,
            Some(_) => Some(u32_param(CMD, p, "occupants", 0)?),
        },
        collective: p.get("collective").and_then(Value::as_bool),
        flow: match p.get("flow") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(_) => Some(positive_param(CMD, p, "flow")?),
        },
        void_height: match p.get("voidHeight") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(_) => Some(positive_param(CMD, p, "voidHeight")?),
        },
        dwelling: building_param(CMD, p)?,
        options: [
            "mainRooms",
            "multipleWc",
            "showFlow",
            "area",
            "dwelling",
            "selfAdjusting",
            "hood",
            "emitter",
            "ceilingHeight",
            "winterTemp",
            "summerTemp",
            "heated",
            "cooled",
        ]
        .iter()
        .any(|k| p.get(*k).is_some())
        .then(|| p.clone()),
        auto_height: height_auto(p),
    };
    // `fixtures` alone changes the count of the spaces' grouped sanitary rooms or washbasins.
    if c.room.is_none() && p.get("fixtures").is_some_and(|v| !v.is_null()) {
        let d = s.doc()?;
        if let Some((_, first)) = selected_spaces(d, &hs)?.first() {
            c.room = match first.room {
                RoomUse::GroupedSanitary { .. } => Some(RoomUse::GroupedSanitary { fixtures }),
                RoomUse::GroupedWashbasins { .. } => Some(RoomUse::GroupedWashbasins { fixtures }),
                _ => None,
            };
        }
    }
    let (flows, heights) = edit_spaces(s, &hs, &c)?;
    let notes = if p.get("ceilingHeight").is_some() { super::ceilingheight::ceilings_follow(s, &hs)? } else { Vec::new() };
    notes.iter().for_each(|m| s.echo(m.clone()));
    let one = |v: Vec<Value>| if v.len() == 1 { v.into_iter().next().unwrap_or(Value::Null) } else { Value::Array(v) };
    Ok(json!({
        "regenerated": flows.len(),
        "flow": one(flows.into_iter().map(|f| json!(f)).collect()),
        "ceilingHeight": one(heights.iter().map(|v| v["ceilingHeight"].clone()).collect()),
        "heightSource": one(heights.iter().map(|v| v["heightSource"].clone()).collect()),
        "volume": one(heights.iter().map(|v| v["volume"].clone()).collect()),
        "winterTemp": one(heights.iter().map(|v| v["winterTemp"].clone()).collect()),
        "summerTemp": one(heights.iter().map(|v| v["summerTemp"].clone()).collect()),
        "notes": notes,
    }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditAsk {
    Select,
    Option,
    Name,
    Use,
    Occupants,
    Flow,
    Type,
    Size,
    Air,
    Rotation,
}

fn picked(s: &Session, hs: Vec<Handle>, keep: impl Fn(&cadcraft_doc::Entity) -> bool) -> Vec<Handle> {
    s.doc().map(|d| hs.into_iter().filter(|h| d.entity(*h).is_some_and(|e| keep(e))).collect()).unwrap_or_default()
}

fn text_of(i: &Input) -> Option<String> {
    match i {
        Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
        _ => None,
    }
}

struct SpaceEditM {
    spaces: Vec<Handle>,
    ask: EditAsk,
}

impl SpaceEditM {
    fn new(s: &Session) -> Self {
        let spaces = picked(s, s.selection(), |e| space_of(e).is_some());
        let ask = if spaces.is_empty() { EditAsk::Select } else { EditAsk::Option };
        SpaceEditM { spaces, ask }
    }
    fn apply(&mut self, s: &mut Session, c: SpaceChange) -> Result<Step> {
        match edit_spaces(s, &self.spaces, &c) {
            Ok((f, _)) => {
                s.echo(format!("{} space(s) changed: {}", f.len(), f.iter().map(|f| format!("{f:.0} m³/h")).collect::<Vec<_>>().join(", ")))
            }
            Err(e) => s.echo(e.to_string()),
        }
        self.ask = EditAsk::Option;
        Ok(Step::Continue)
    }
}

impl Interactive for SpaceEditM {
    fn name(&self) -> &'static str {
        "SPACEEDIT"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            EditAsk::Select => Prompt::new("Select spaces", Accept::SELECT),
            EditAsk::Name => Prompt::new("Enter space name", Accept::TEXT),
            EditAsk::Use => Prompt::new("Enter space use", super::curves::KW).kw(ROOM_KEYWORDS),
            EditAsk::Occupants => Prompt::new("Enter number of occupants", Accept::NUMBER),
            EditAsk::Flow => Prompt::new("Enter flow (m³/h, 0 for the labour code)", Accept::NUMBER),
            _ => Prompt::new("Enter an option", super::curves::KW).kw(&["Name", "Use", "OCcupants", "Flow"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = text_of(&i);
        match (self.ask, i, text) {
            (EditAsk::Select, Input::Pick(hs), _) => {
                let new = picked(s, hs, |e| space_of(e).is_some());
                for h in new {
                    if !self.spaces.contains(&h) {
                        self.spaces.push(h);
                    }
                }
                Ok(Step::Continue)
            }
            (EditAsk::Select, Input::Enter, _) if !self.spaces.is_empty() => {
                self.ask = EditAsk::Option;
                Ok(Step::Continue)
            }
            (EditAsk::Select | EditAsk::Option, Input::Enter | Input::Cancel, _) => Ok(Step::Done),
            (EditAsk::Option, _, Some(k)) => {
                self.ask = match k.as_str() {
                    "Name" => EditAsk::Name,
                    "Use" => EditAsk::Use,
                    "OCcupants" => EditAsk::Occupants,
                    "Flow" => EditAsk::Flow,
                    _ => EditAsk::Option,
                };
                Ok(Step::Continue)
            }
            (EditAsk::Name, _, Some(t)) if !t.is_empty() => self.apply(s, SpaceChange { name: Some(t), ..SpaceChange::default() }),
            (EditAsk::Use, _, Some(t)) => match room_use(&t, 1) {
                Some(r) => self.apply(s, SpaceChange { room: Some(r), ..SpaceChange::default() }),
                None => Ok(Step::Continue),
            },
            (EditAsk::Occupants, _, Some(t)) => match t.parse::<u32>() {
                Ok(n) => self.apply(s, SpaceChange { occupants: Some(n), ..SpaceChange::default() }),
                Err(_) => {
                    s.echo("Requires a whole number of occupants.");
                    Ok(Step::Continue)
                }
            },
            (EditAsk::Flow, _, Some(t)) => match t.parse::<f64>().ok().filter(|f| f.is_finite() && *f >= 0.0) {
                Some(f) => self.apply(s, SpaceChange { flow: Some((f > 0.0).then_some(f)), ..SpaceChange::default() }),
                None => {
                    s.echo("Requires a flow in m³/h (0 for the labour code's).");
                    Ok(Step::Continue)
                }
            },
            (_, Input::Enter | Input::Cancel, _) => {
                self.ask = EditAsk::Option;
                Ok(Step::Continue)
            }
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, _c: Vec2) -> Vec<EntityKind> {
        Vec::new()
    }
}

// =====================================================================================
// AIRTERMINALEDIT
// =====================================================================================

/// What AIRTERMINALEDIT changes; `None` keeps the terminal's own value.
#[derive(Clone, Default)]
struct TerminalChange {
    /// A model name, or "auto" for the smallest of the terminal's kind for its flow.
    model: Option<String>,
    kind: Option<TerminalKind>,
    flow: Option<f64>,
    air: Option<AirDirection>,
    /// The duct connection of these terminals, mm: neither their model nor the other terminals change.
    neck: Option<f64>,
    /// Radians.
    rotation: Option<f64>,
    /// The altitude of the underside, mm: given, or cleared.
    altitude: Option<Option<f64>>,
    /// The noise they make themselves, from the maker's sheet: given, or cleared. Their model keeps it for the next ones.
    noise: Option<Option<[f64; 8]>>,
}

fn selected_terminals(d: &Drawing, hs: &[Handle]) -> Result<Vec<(Handle, TerminalParams)>> {
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(other(format!("Select 1 to {MAX_EDITED} air terminals.")));
    }
    hs.iter()
        .map(|&h| d.entity(h).and_then(|e| cadcraft_doc::air_terminal_of(e)).map(|p| (h, p)).ok_or_else(|| other("Select air terminals only.")))
        .collect()
}

/// Gives every terminal of `hs` the change; nothing changes when one of them can't take it.
fn edit_terminals(s: &mut Session, hs: &[Handle], c: &TerminalChange) -> Result<usize> {
    let d = s.doc()?;
    let mut next = Vec::new();
    for (h, mut p) in selected_terminals(d, hs)? {
        if let Some(f) = c.flow {
            p.flow_m3h = f;
        }
        if let Some(a) = c.air {
            p.air = a;
        }
        if let Some(b) = c.altitude {
            p.bottom_mm = b;
        }
        let auto = c.model.as_deref().is_some_and(|m| m.trim().eq_ignore_ascii_case("auto"));
        match (&c.model, c.kind) {
            (Some(m), _) if !auto => p.model = model_named(d, m)?,
            (_, Some(k)) => p.model = choose_model(d, "", k, p.flow_m3h)?,
            _ if auto => p.model = choose_model(d, "", p.model.kind, p.flow_m3h)?,
            _ => {}
        }
        p.model.noise_db = c.noise.unwrap_or(p.model.noise_db);
        let library = p.model.clone();
        if let Some(neck) = c.neck {
            p.model = p.model.with_neck(neck).map_err(doc_err)?;
        }
        p.validate().map_err(doc_err)?;
        next.push((h, p, library));
    }
    let d = s.doc_mut()?;
    for (h, p, library) in &next {
        d.regenerate_air_terminal(*h, p).map_err(doc_err)?;
        if let Some(r) = c.rotation {
            d.modify_entity(*h, |e| {
                if let EntityKind::Insert(i) = &mut e.kind {
                    i.rotation = r;
                }
            })
            .map_err(doc_err)?;
        }
        if d.air_terminal_model(&p.model.name).is_none() {
            d.air_terminal_models.push(library.clone());
        }
        if let Some((noise, m)) = c.noise.zip(d.air_terminal_models.iter_mut().find(|m| m.name.eq_ignore_ascii_case(&library.name))) {
            m.noise_db = noise;
        }
    }
    Ok(next.len())
}

/// Gives the terminals of each space the flow it asks, shared between them: what DUCTSIZE does first,
/// so the flow set on a space after its terminals were placed reaches them. Only the terminals of a
/// direction (supply, extract) that all carry the same flow are changed: unequal flows are a choice
/// and stay. The share is rounded up to 10 m³/h, and a terminal whose model can't carry it takes the
/// smallest one that can. What it did, by space and direction.
pub(super) fn rebalance_terminals(s: &mut Session, scope: &super::scope::Scope) -> Result<Vec<Value>> {
    let d = s.doc()?;
    let terminals: Vec<(Handle, Vec2, TerminalParams, u64)> = d
        .model
        .iter()
        .filter_map(|e| match (&e.kind, cadcraft_doc::ducted_terminal_of(e)) {
            (EntityKind::Insert(i), Some(t)) => Some((e.handle, Vec2::new(i.insert.x, i.insert.y), t, cadcraft_doc::storey_key(&e.common.xdata))),
            _ => None,
        })
        .collect();
    let mut done = vec![false; terminals.len()];
    let mut plan: Vec<(String, AirDirection, Vec<(Handle, bool)>, f64, f64)> = Vec::new();
    for e in d.model.iter().filter(|e| scope.takes(e)) {
        let Some((sp, outline)) = d.space_outline(e.handle) else { continue };
        let Ok(need) = sp.flow() else { continue };
        let storey = cadcraft_doc::storey_key(&e.common.xdata);
        for air in [AirDirection::Supply, AirDirection::Extract] {
            let group: Vec<usize> = (0..terminals.len())
                .filter(|&i| {
                    !done[i] && terminals[i].3 == storey && terminals[i].2.air == air && cadcraft_geom::point_in_polygon(&outline, terminals[i].1)
                })
                .collect();
            for &i in &group {
                done[i] = true;
            }
            let flows: Vec<f64> = group.iter().map(|&i| terminals[i].2.flow_m3h).collect();
            let (Some(lo), Some(hi)) = (flows.iter().copied().reduce(f64::min), flows.iter().copied().reduce(f64::max)) else { continue };
            let each = ((need / flows.len() as f64) / 10.0 - 1e-9).ceil() * 10.0;
            if hi - lo > 0.01 * hi || (each - lo).abs() < 0.5 || !(each > 0.0 && each <= cadcraft_doc::MAX_TERMINAL_FLOW_M3H) {
                continue;
            }
            let members = group.iter().map(|&i| (terminals[i].0, terminals[i].2.model.max_flow_m3h < each)).collect();
            plan.push((sp.name.clone(), air, members, lo, each));
        }
    }
    let mut report = Vec::new();
    for (space, air, members, from, to) in plan {
        let mut error = None;
        for (h, bigger) in &members {
            let c = TerminalChange { model: bigger.then(|| "auto".to_string()), flow: Some(to), ..TerminalChange::default() };
            if let Err(e) = edit_terminals(s, &[*h], &c) {
                error = Some(e.to_string());
                break;
            }
        }
        let mut entry = json!({ "space": space, "air": air.name(), "terminals": members.len(), "from": from, "to": to });
        if let Some(e) = error {
            entry["error"] = json!(e);
        }
        report.push(entry);
    }
    Ok(report)
}

fn run_airterminaledit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "airterminaledit";
    let hs = super::arch::handles_param(CMD, p)?;
    let c = TerminalChange {
        model: str_param(p, "model").map(str::to_string),
        kind: match str_param(p, "type") {
            Some(t) => Some(TerminalKind::parse(t).ok_or_else(|| bad(CMD, "unknown `type`"))?),
            None => None,
        },
        flow: positive_param(CMD, p, "flow")?,
        air: match str_param(p, "air") {
            Some(t) => Some(AirDirection::parse(t).ok_or_else(|| bad(CMD, "`air` must be supply, extract, fresh or exhaust"))?),
            None => None,
        },
        rotation: match p.get("rotation") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_f64().filter(|a| a.is_finite()).ok_or_else(|| bad(CMD, "`rotation` must be a number"))?.to_radians()),
        },
        neck: positive_param(CMD, p, "neck")?,
        altitude: super::altitude_param(CMD, p)?,
        noise: super::ductnoise::noise_param(CMD, p, "noise")?,
    };
    let n = edit_terminals(s, &hs, &c)?;
    Ok(json!({ "regenerated": n }))
}

struct TerminalEditM {
    terminals: Vec<Handle>,
    ask: EditAsk,
}

impl TerminalEditM {
    fn new(s: &Session) -> Self {
        let terminals = picked(s, s.selection(), |e| cadcraft_doc::air_terminal_of(e).is_some());
        let ask = if terminals.is_empty() { EditAsk::Select } else { EditAsk::Option };
        TerminalEditM { terminals, ask }
    }
    fn apply(&mut self, s: &mut Session, c: TerminalChange) -> Result<Step> {
        match edit_terminals(s, &self.terminals, &c) {
            Ok(n) => s.echo(format!("{n} air terminal(s) changed.")),
            Err(e) => s.echo(e.to_string()),
        }
        self.ask = EditAsk::Option;
        Ok(Step::Continue)
    }
}

impl Interactive for TerminalEditM {
    fn name(&self) -> &'static str {
        "AIRTERMINALEDIT"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            EditAsk::Select => Prompt::new("Select air terminals", Accept::SELECT),
            EditAsk::Type => {
                Prompt::new("Enter air terminal type", super::curves::KW).kw(&["Square", "Round", "Grille", "Linear", "Extract", "SWirl", "Transfer"])
            }
            EditAsk::Size => Prompt::new("Enter model name or [Auto/?]", Accept::TEXT),
            EditAsk::Flow => Prompt::new("Enter flow per terminal (m³/h)", Accept::NUMBER),
            EditAsk::Air => Prompt::new("Enter air direction", super::curves::KW).kw(&["Supply", "Extract", "Fresh", "Exhaust"]),
            EditAsk::Rotation => Prompt::new("Specify rotation angle", Accept::NUMBER),
            _ => Prompt::new("Enter an option", super::curves::KW).kw(&["Type", "Size", "Flow", "Air", "Rotation"]),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let text = text_of(&i);
        match (self.ask, i, text) {
            (EditAsk::Select, Input::Pick(hs), _) => {
                let new = picked(s, hs, |e| cadcraft_doc::air_terminal_of(e).is_some());
                for h in new {
                    if !self.terminals.contains(&h) {
                        self.terminals.push(h);
                    }
                }
                Ok(Step::Continue)
            }
            (EditAsk::Select, Input::Enter, _) if !self.terminals.is_empty() => {
                self.ask = EditAsk::Option;
                Ok(Step::Continue)
            }
            (EditAsk::Select | EditAsk::Option, Input::Enter | Input::Cancel, _) => Ok(Step::Done),
            (EditAsk::Option, _, Some(k)) => {
                self.ask = match k.as_str() {
                    "Type" => EditAsk::Type,
                    "Size" => EditAsk::Size,
                    "Flow" => EditAsk::Flow,
                    "Air" => EditAsk::Air,
                    "Rotation" => EditAsk::Rotation,
                    _ => EditAsk::Option,
                };
                Ok(Step::Continue)
            }
            (EditAsk::Type, _, Some(t)) => match TerminalKind::parse(&t) {
                Some(k) => self.apply(s, TerminalChange { kind: Some(k), ..TerminalChange::default() }),
                None => Ok(Step::Continue),
            },
            (EditAsk::Size, _, Some(t)) if t == "?" => {
                let names: Vec<String> =
                    s.doc()?.available_air_terminal_models().into_iter().map(|m| format!("{} ({:.0} m³/h)", m.name, m.max_flow_m3h)).collect();
                s.echo(format!("Models: {}", names.join(", ")));
                Ok(Step::Continue)
            }
            (EditAsk::Size, _, Some(t)) if !t.is_empty() => self.apply(s, TerminalChange { model: Some(t), ..TerminalChange::default() }),
            (EditAsk::Flow, _, Some(t)) => match t.parse::<f64>().ok().filter(|f| f.is_finite() && *f > 0.0) {
                Some(f) => self.apply(s, TerminalChange { flow: Some(f), ..TerminalChange::default() }),
                None => {
                    s.echo("Requires a positive flow in m³/h.");
                    Ok(Step::Continue)
                }
            },
            (EditAsk::Air, _, Some(t)) => match AirDirection::parse(&t) {
                Some(a) => self.apply(s, TerminalChange { air: Some(a), ..TerminalChange::default() }),
                None => Ok(Step::Continue),
            },
            (EditAsk::Rotation, _, Some(t)) => match t.parse::<f64>().ok().filter(|a| a.is_finite()) {
                Some(a) => self.apply(s, TerminalChange { rotation: Some(a.to_radians()), ..TerminalChange::default() }),
                None => Ok(Step::Continue),
            },
            (_, Input::Enter | Input::Cancel, _) => {
                self.ask = EditAsk::Option;
                Ok(Step::Continue)
            }
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, _c: Vec2) -> Vec<EntityKind> {
        Vec::new()
    }
}
