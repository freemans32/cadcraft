//! Spaces: a room's outline with what it is used for and how many people work there, from which
//! the fresh air it needs follows (or a flow the user sets).

use cadcraft_geom::{PolyVertex, Vec2, point_in_polygon, polygon_centroid, shoelace};
use cadcraft_hvac::{RoomUse, dwelling_extract_rate, fresh_air_rate};
use serde::{Deserialize, Serialize};

use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, LwPolyline, RawTag, Result};

/// The registered application name of a space's extended data.
pub const SPACE_APP: &str = "CADCRAFT_SPACE";
/// The layer of a space's block reference, outline and labels.
pub const SPACE_LAYER: &str = "M-SPACE";
/// Most vertices of a space's outline.
pub const MAX_SPACE_VERTICES: usize = 256;
/// Most occupants of one space.
pub const MAX_OCCUPANTS: u32 = 100_000;
/// Largest flow a user may set for one space, m³/h.
pub const MAX_SPACE_FLOW_M3H: f64 = 1_000_000.0;
const XDATA_FORMAT: &str = "SPACE1";

fn yes() -> bool {
    true
}

fn default_label_mm() -> f64 {
    200.0
}

/// A space: what its block reference keeps to regenerate it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceParams {
    pub name: String,
    pub room: RoomUse,
    #[serde(default)]
    pub occupants: u32,
    /// Whether toilets and showers are for collective use (the labour code asks less of a
    /// private one).
    #[serde(default = "yes")]
    pub collective: bool,
    /// A flow the user sets instead of the labour code's, m³/h.
    #[serde(default)]
    pub flow_m3h: Option<f64>,
    /// The closed outline in the block's coordinates (drawing units), without repeating the
    /// first point.
    pub outline: Vec<Vec2>,
    /// The height available above the space's false ceiling for ducts, mm; where it is not set, the
    /// air handling unit's applies.
    #[serde(default)]
    pub void_height_mm: Option<f64>,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    /// Where the label is centred, in the block's coordinates, when it was moved by its grip; `None`: at [`SpaceParams::label_point`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_at: Option<Vec2>,
    #[serde(default)]
    pub units: HvacUnits,
    /// What a room of a dwelling needs, what its label shows and the area given to it.
    #[serde(flatten)]
    pub options: SpaceOptions,
}

/// The settings of a space past its use: the dwelling it is in (for the flows of a dwelling's rooms), whether its label shows its flow,
/// and an area given by hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceOptions {
    /// The main rooms (living room, bedrooms) of the dwelling the room is in.
    #[serde(default = "three")]
    pub main_rooms: u32,
    /// Whether the dwelling has two toilets or more.
    #[serde(default)]
    pub multiple_wc: bool,
    /// Whether the label shows the flow.
    #[serde(default = "yes")]
    pub show_flow: bool,
    /// The area given by hand, m² (the habitable area, say); `None`: that of the outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_m2: Option<f64>,
    /// The dwelling the room is in (\"A12\"…): its rooms are added up to check what it extracts. Empty: in none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dwelling: String,
    /// Whether the dwelling's ventilation adjusts itself to the air (humidity-controlled): its flows are then those of the product's
    /// technical approval, and only the floor of the total holds.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub self_adjusting: bool,
    /// Whether a hood is built in and connected to the kitchen's extract: a lower flow is then allowed, given by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hood: bool,
    /// The height under the ceiling, m (the room's, under a false ceiling if there is one); `None`: not given.
    #[serde(default, rename = "ceilingHeight", skip_serializing_if = "Option::is_none")]
    pub ceiling_height_m: Option<f64>,
    /// Where that height comes from.
    #[serde(default, skip_serializing_if = "HeightSource::is_typed")]
    pub height_source: HeightSource,
    /// The temperature the room is heated to, °C; `None`: [`DEFAULT_WINTER_C`].
    #[serde(default, rename = "winterTemp", skip_serializing_if = "Option::is_none")]
    pub winter_c: Option<f64>,
    /// The temperature the room is cooled to, °C; `None`: [`DEFAULT_SUMMER_C`].
    #[serde(default, rename = "summerTemp", skip_serializing_if = "Option::is_none")]
    pub summer_c: Option<f64>,
    /// Whether the room is heated (an unheated one only lowers what its neighbours lose through the walls they share).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub heated: bool,
    /// Whether the room is cooled.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub cooled: bool,
    /// The emitters of this room alone; `None`: those of the heating load's settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emitter: Option<super::EmitterKind>,
    /// The heating load found by the last calculation, W, written on the label; `None`: not worked out.
    #[serde(default, rename = "heatLoad", skip_serializing_if = "Option::is_none")]
    pub heat_w: Option<f64>,
    /// The peak cooling load found by the last calculation, W, written on the label; `None`: not worked out.
    #[serde(default, rename = "coolLoad", skip_serializing_if = "Option::is_none")]
    pub cool_w: Option<f64>,
}

fn is_true(b: &bool) -> bool {
    *b
}

/// Where a room's height under the ceiling comes from: typed, read on the plan, measured on what is drawn, or supposed (to check).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeightSource {
    #[default]
    Typed,
    /// A text of the plan in or by the room (« HSP 2,50 »).
    Text,
    /// The false ceiling drawn over the room.
    Ceiling,
    /// The walls drawn around the room.
    Walls,
    /// Nothing says: the usual height of its use, to check.
    Supposed,
}

impl HeightSource {
    fn is_typed(&self) -> bool {
        *self == HeightSource::Typed
    }

    pub fn name(self) -> &'static str {
        match self {
            HeightSource::Typed => "typed",
            HeightSource::Text => "text",
            HeightSource::Ceiling => "ceiling",
            HeightSource::Walls => "walls",
            HeightSource::Supposed => "supposed",
        }
    }
}

fn three() -> u32 {
    3
}

impl Default for SpaceOptions {
    fn default() -> Self {
        SpaceOptions {
            main_rooms: 3,
            multiple_wc: false,
            show_flow: true,
            area_m2: None,
            dwelling: String::new(),
            self_adjusting: false,
            hood: false,
            ceiling_height_m: None,
            height_source: HeightSource::Typed,
            winter_c: None,
            summer_c: None,
            heated: true,
            cooled: true,
            emitter: None,
            heat_w: None,
            cool_w: None,
        }
    }
}

/// The temperature a room is heated to when it is given none: the upper limit of heating, on average, of the Code de l'énergie, art. R241-26
/// (dwellings, teaching, offices, premises open to the public and all others but those of R241-28 and R241-29).
pub const DEFAULT_WINTER_C: f64 = 19.0;
/// The temperature a room is cooled to when it is given none: the Code de l'énergie, art. R241-30, lets cooling run only above 26 °C inside.
pub const DEFAULT_SUMMER_C: f64 = 26.0;

/// The lowest and highest height under the ceiling a room is given, m.
pub const CEILING_HEIGHT_RANGE_M: (f64, f64) = (1.0, 50.0);
/// The temperatures a room may be heated to, and cooled to, °C.
pub const WINTER_RANGE_C: (f64, f64) = (5.0, 35.0);
pub const SUMMER_RANGE_C: (f64, f64) = (15.0, 35.0);

/// The height under the ceiling a text of the plan gives, m: « HSP 2,50 », « HSP = 2.70 m », « h.s.p. 250 », « Hauteur sous plafond : 2,60 ».
/// A number above 10 is read in centimetres, above 100 in millimetres.
pub fn ceiling_height_in_text(text: &str) -> Option<f64> {
    let t = text.to_lowercase();
    let start = ["hauteur sous plafond", "h.s.p.", "h.s.p", "hsp", "ceiling height"].iter().find_map(|k| t.find(k).map(|i| i + k.len()))?;
    let rest = t.get(start..)?;
    // Only a few characters (« = », « : », spaces) between the word and the number.
    let skip = rest.char_indices().find(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i)?;
    if rest.get(..skip)?.chars().any(|c| c.is_alphanumeric()) || skip > 6 {
        return None;
    }
    let num: String = rest.get(skip..)?.chars().take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.').collect();
    let v: f64 = num.trim_end_matches(['.', ',']).replace(',', ".").parse().ok()?;
    let m = if v > 1000.0 {
        v / 1000.0
    } else if v > 10.0 {
        v / 100.0
    } else {
        v
    };
    (CEILING_HEIGHT_RANGE_M.0..=CEILING_HEIGHT_RANGE_M.1).contains(&m).then_some(m)
}

/// Most main rooms a dwelling is given.
pub const MAX_MAIN_ROOMS: u32 = 50;

impl SpaceParams {
    /// Checks parameters from a file, a command or a script.
    pub fn validate(&self) -> Result<()> {
        check_name("space", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.void_height_mm.is_some_and(|h| !(h.is_finite() && (20.0..=super::MAX_VOID_MM).contains(&h))) {
            return Err(invalid(format!("The height available is 20 to {} mm.", super::MAX_VOID_MM)));
        }
        if self.options.dwelling.chars().count() > 60 || self.options.dwelling.chars().any(char::is_control) {
            return Err(invalid("A dwelling's name is one line of at most 60 characters."));
        }
        if !(1..=MAX_MAIN_ROOMS).contains(&self.options.main_rooms) {
            return Err(invalid(format!("A dwelling has 1 to {MAX_MAIN_ROOMS} main rooms.")));
        }
        if self.options.area_m2.is_some_and(|a| !(a.is_finite() && a > 0.0 && a <= 1.0e7)) {
            return Err(invalid("A space's area is more than 0 m² and a usable number."));
        }
        let o = &self.options;
        if o.ceiling_height_m.is_some_and(|h| !(h.is_finite() && (CEILING_HEIGHT_RANGE_M.0..=CEILING_HEIGHT_RANGE_M.1).contains(&h))) {
            return Err(invalid(format!("A room's height under the ceiling is {} to {} m.", CEILING_HEIGHT_RANGE_M.0, CEILING_HEIGHT_RANGE_M.1)));
        }
        if o.winter_c.is_some_and(|t| !(t.is_finite() && (WINTER_RANGE_C.0..=WINTER_RANGE_C.1).contains(&t))) {
            return Err(invalid(format!("A room is heated to {} to {} °C.", WINTER_RANGE_C.0, WINTER_RANGE_C.1)));
        }
        if o.summer_c.is_some_and(|t| !(t.is_finite() && (SUMMER_RANGE_C.0..=SUMMER_RANGE_C.1).contains(&t))) {
            return Err(invalid(format!("A room is cooled to {} to {} °C.", SUMMER_RANGE_C.0, SUMMER_RANGE_C.1)));
        }
        if [o.heat_w, o.cool_w].into_iter().flatten().any(|w| !(w.is_finite() && (0.0..=1.0e9).contains(&w))) {
            return Err(invalid("A room's heating load is 0 to 1e9 W."));
        }
        if self.occupants > MAX_OCCUPANTS {
            return Err(invalid(format!("A space has at most {MAX_OCCUPANTS} occupants.")));
        }
        if let Some(f) = self.flow_m3h
            && !(f.is_finite() && f > 0.0 && f <= MAX_SPACE_FLOW_M3H)
        {
            return Err(invalid(format!("A space's flow is more than 0 and at most {MAX_SPACE_FLOW_M3H} m³/h.")));
        }
        if self.outline.len() < 3 || self.outline.len() > MAX_SPACE_VERTICES {
            return Err(invalid(format!("A space's outline has 3 to {MAX_SPACE_VERTICES} points.")));
        }
        if self.outline.iter().any(|p| !p.is_finite() || p.x.abs() > 1e12 || p.y.abs() > 1e12) {
            return Err(invalid("A space's outline has a point that is not a usable number."));
        }
        if shoelace(&self.outline).abs() <= 1e-12 {
            return Err(invalid("A space's outline encloses no area."));
        }
        Ok(())
    }

    /// The floor area, m²: the one given by hand, else the outline's.
    pub fn area_m2(&self) -> f64 {
        self.options.area_m2.unwrap_or_else(|| self.drawn_area_m2())
    }

    /// The area of the outline, m².
    pub fn drawn_area_m2(&self) -> f64 {
        self.units.area_m2(shoelace(&self.outline).abs())
    }

    /// The volume, m³: the floor area by the height under the ceiling, when it is given.
    pub fn volume_m3(&self) -> Option<f64> {
        self.options.ceiling_height_m.map(|h| self.area_m2() * h)
    }

    /// The temperature it is heated to, °C: its own, else [`DEFAULT_WINTER_C`].
    pub fn winter_c(&self) -> f64 {
        self.options.winter_c.unwrap_or(DEFAULT_WINTER_C)
    }

    /// The temperature it is cooled to, °C: its own, else [`DEFAULT_SUMMER_C`].
    pub fn summer_c(&self) -> f64 {
        self.options.summer_c.unwrap_or(DEFAULT_SUMMER_C)
    }

    /// The height under the ceiling usual for its use, m, given when nothing on the plan says: 2.50 in a dwelling, 2.70 in a workplace.
    pub fn usual_ceiling_height_m(&self) -> f64 {
        if self.room.is_dwelling() { 2.5 } else { 2.7 }
    }

    /// The air the space needs, m³/h: the flow the user set, else the labour code's (a workplace) or the order of 1982's (a dwelling).
    pub fn flow(&self) -> Result<f64> {
        if let Some(f) = self.flow_m3h {
            return Ok(f);
        }
        match dwelling_extract_rate(self.room, self.options.main_rooms, self.options.multiple_wc) {
            Some(f) => Ok(f),
            None => fresh_air_rate(self.room, self.occupants, self.collective).map_err(|e| invalid(e.to_string())),
        }
    }

    /// The point labels and terminals are centred on: the outline's centroid, or, for a shape
    /// whose centroid falls outside it (an L or a U), the middle of its first diagonal inside.
    pub fn label_point(&self) -> Vec2 {
        middle_of(&self.outline).or_else(|| self.outline.first().copied()).unwrap_or(Vec2::ZERO)
    }

    /// The outline, then the name, the area and the flow centred one above the other.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let flow = self.flow()?;
        let outline = LwPolyline {
            vertices: self.outline.iter().map(|p| PolyVertex { p: *p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect(),
            closed: true,
            const_width: 0.0,
            elevation: 0.0,
            plinegen: false,
        };
        let h = self.units.to_units(self.label_height_mm);
        let at = self.label_at.unwrap_or_else(|| self.label_point());
        let step = Vec2::new(0.0, 1.6 * h);
        let mut lines = vec![self.name.clone(), format!("{:.1} m²", self.area_m2())];
        if let Some(hsp) = self.options.ceiling_height_m {
            // A supposed height is marked to be checked.
            let doubt = if self.options.height_source == HeightSource::Supposed { " ?" } else { "" };
            lines.push(format!("HSP {hsp:.2} m{doubt}"));
        }
        if self.options.show_flow {
            lines.push(format!("{flow:.0} m³/h"));
        }
        if let Some(w) = self.options.heat_w.filter(|_| self.options.heated) {
            lines.push(format!("Chauffage {w:.0} W"));
        }
        if let Some(w) = self.options.cool_w.filter(|_| self.options.cooled) {
            lines.push(format!("Froid {w:.0} W"));
        }
        let mut pieces = vec![HvacPiece { layer: SPACE_LAYER, kind: EntityKind::LwPolyline(outline) }];
        for (k, text) in lines.into_iter().enumerate() {
            let at = at + step * (1.0 - k as f64);
            pieces.push(HvacPiece { layer: SPACE_LAYER, kind: label(at, h, text) });
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(SPACE_APP, XDATA_FORMAT, self)
    }

    /// The space parameters in an object's extended data, when they are there and usable.
    pub fn from_xdata(tags: &[RawTag]) -> Option<SpaceParams> {
        let p: SpaceParams = xdata::from_xdata(SPACE_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The space an object is, when it is a block reference carrying usable space data.
pub fn space_of(e: &crate::Entity) -> Option<SpaceParams> {
    match &e.kind {
        EntityKind::Insert(_) => SpaceParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds space `p` to `space`, its outline given in drawing coordinates: an anonymous block
    /// with its outline and labels, referenced on [`SPACE_LAYER`] at the outline's first point.
    pub fn add_space(&mut self, space: &crate::Space, mut common: crate::Common, mut p: SpaceParams) -> Result<crate::Handle> {
        let origin = p.outline.first().copied().ok_or_else(|| invalid("A space needs an outline."))?;
        for v in &mut p.outline {
            *v -= origin;
        }
        // Everything that can fail comes before the drawing changes.
        let pieces = p.generate()?;
        common.xdata = xdata::replace(SPACE_APP, &common.xdata, p.to_xdata()?);
        common.layer = SPACE_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(SPACE_LAYER);
        let insert = crate::Insert { block, insert: v3(origin), ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives space `h` the parameters `p` (outline in the block's coordinates), redrawing it in
    /// place.
    pub fn regenerate_space(&mut self, h: crate::Handle, p: &SpaceParams) -> Result<()> {
        let pieces = p.generate()?;
        let old = self.entity(h).ok_or(crate::DocError::NoEntity(h))?.common.xdata.clone();
        let tags = xdata::replace(SPACE_APP, &old, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)
    }

    /// The outline of space `h` in drawing coordinates, with its data: the reference's position,
    /// rotation and scale applied to the outline it keeps.
    pub fn space_outline(&self, h: crate::Handle) -> Option<(SpaceParams, Vec<Vec2>)> {
        let e = self.entity(h)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = space_of(e)?;
        let (s, c) = i.rotation.sin_cos();
        let world = p
            .outline
            .iter()
            .map(|v| {
                let x = v.x * i.scale.x;
                let y = v.y * i.scale.y;
                Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c)
            })
            .collect();
        Some((p, world))
    }

    /// The grips of space `h`: its insertion point (0), which moves the space, and the middle of its label (1), which moves the label alone.
    pub fn space_grips(&self, e: &crate::Entity) -> Option<Vec<Vec2>> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = space_of(e)?;
        let at = p.label_at.unwrap_or_else(|| p.label_point());
        Some(vec![i.insert.xy(), super::slab::block_to_world(i, at)])
    }

    /// Drags grip `index` of space `h` (see [`Self::space_grips`]) to `to`: 0 moves the space, 1 its label (kept where it is put when the space is
    /// redrawn). `Ok(false)` when `h` is not a space or the grip does not exist.
    pub fn stretch_space_grip(&mut self, h: crate::Handle, index: usize, to: Vec2) -> Result<bool> {
        let Some(e) = self.entity(h) else { return Ok(false) };
        let (Some(mut p), EntityKind::Insert(i)) = (space_of(e), &e.kind) else { return Ok(false) };
        if !to.is_finite() {
            return Ok(false);
        }
        match index {
            0 => {
                let d = to - i.insert.xy();
                self.modify_entity(h, |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.insert = v3(i.insert.xy() + d);
                    }
                })?;
            }
            1 => {
                // The point in the block's coordinates: the reference's turn and scale taken back.
                let (s, c) = i.rotation.sin_cos();
                let d = to - i.insert.xy();
                let local = Vec2::new((d.x * c + d.y * s) / i.scale.x, (-d.x * s + d.y * c) / i.scale.y);
                if !local.is_finite() {
                    return Ok(false);
                }
                p.label_at = Some(local);
                self.regenerate_space(h, &p)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    let t = if len2 > 0.0 { (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let q = a + ab * t;
    ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt()
}

/// A point inside `outline`: its centroid, or, for a shape whose centroid falls outside it (an L or a U), the middle of its first diagonal inside.
pub fn middle_of(outline: &[Vec2]) -> Option<Vec2> {
    let inside = |p: &Vec2| point_in_polygon(outline, *p);
    let diagonals = || {
        let n = outline.len();
        (0..n).flat_map(move |i| (i + 2..n).filter_map(move |j| Some((*outline.get(i)? + *outline.get(j)?) * 0.5)))
    };
    polygon_centroid(outline).filter(inside).or_else(|| diagonals().find(inside))
}

/// How far `p` is from closed outline `outline` (0 inside).
fn outline_distance(outline: &[Vec2], p: Vec2) -> f64 {
    if point_in_polygon(outline, p) {
        return 0.0;
    }
    let n = outline.len();
    (0..n).filter_map(|i| Some(segment_distance(p, *outline.get(i)?, *outline.get((i + 1) % n)?))).fold(f64::INFINITY, f64::min)
}

impl crate::Drawing {
    /// The height under the ceiling of room `p` whose outline, in drawing coordinates, is `outline`, read on what model space holds:
    /// a text « HSP … » in the room or within 1 m of it (the nearest), else the false ceiling drawn over it, else the walls around it (the
    /// height most of its sides' walls have), else the usual height of its use, [`HeightSource::Supposed`]. Only what stands on the room's
    /// `level` is read, and what is on none.
    pub fn detect_ceiling_height(&self, p: &SpaceParams, outline: &[Vec2], level: Option<&str>) -> (f64, HeightSource) {
        let reach = p.units.to_units(1000.0);
        let text = self
            .model
            .iter()
            .filter(|e| e.common.visible && crate::taken_on(level, e))
            .filter_map(|e| match &e.kind {
                EntityKind::Text(t) => Some((t.insert.xy(), t.value.as_str())),
                EntityKind::MText(t) => Some((t.insert.xy(), t.contents.as_str())),
                _ => None,
            })
            .filter_map(|(at, s)| Some((outline_distance(outline, at), ceiling_height_in_text(s)?)))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, h)) = text {
            return (h, HeightSource::Text);
        }
        let n = outline.len();
        let inside = (0..n).filter_map(|i| Some((*outline.get(i)? + *outline.get((i + 1) % n)?) * 0.5)).collect::<Vec<_>>();
        if let Some((_, c)) = self.ceiling_over(outline, level) {
            return (c.elevation_mm / 1000.0, HeightSource::Ceiling);
        }
        // The wall along each side, by the middle of the side; the height most sides have, the lowest of equals.
        let mut heights: Vec<(f64, usize)> = Vec::new();
        for mid in &inside {
            let reach = p.units.to_units(400.0);
            let hit = match level {
                Some(_) => self.wall_under_on(*mid, reach, level).or_else(|| self.wall_under_on(*mid, reach, None)),
                None => self.wall_under(*mid, reach),
            };
            let Some(hit) = hit else { continue };
            let Some(w) = self.entity(hit.wall).and_then(|e| crate::wall_of(e)) else { continue };
            let h = (w.height / 10.0).round() / 100.0;
            match heights.iter_mut().find(|(x, _)| (*x - h).abs() < 1e-9) {
                Some(x) => x.1 += 1,
                None => heights.push((h, 1)),
            }
        }
        if let Some((h, _)) = heights.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0)))
            && (CEILING_HEIGHT_RANGE_M.0..=CEILING_HEIGHT_RANGE_M.1).contains(&h)
        {
            return (h, HeightSource::Walls);
        }
        (p.usual_ceiling_height_m(), HeightSource::Supposed)
    }
}

/// What a dwelling extracts against what the order of 1982 asks of it (article 4): its rooms added up.
#[derive(Clone, Debug, PartialEq)]
pub struct DwellingCheck {
    pub name: String,
    /// The main rooms it is given (the most its rooms say), and those drawn in it.
    pub main_rooms: u32,
    pub main_rooms_drawn: usize,
    pub self_adjusting: bool,
    /// What its rooms extract, and its kitchens, m³/h.
    pub extract_m3h: f64,
    pub kitchen_m3h: f64,
    /// The least it must extract, and its kitchen (`None` for a humidity-controlled ventilation).
    pub total_min_m3h: f64,
    pub kitchen_min_m3h: Option<f64>,
}

impl DwellingCheck {
    /// Whether it extracts enough, in all and from its kitchen.
    pub fn ok(&self) -> bool {
        self.extract_m3h + 1e-9 >= self.total_min_m3h && self.kitchen_min_m3h.is_none_or(|k| self.kitchen_m3h + 1e-9 >= k)
    }
}

impl crate::Drawing {
    /// Every dwelling named on rooms of model space, with what it extracts and the least it must, sorted by name.
    pub fn dwelling_checks(&self) -> Vec<DwellingCheck> {
        let mut out: Vec<DwellingCheck> = Vec::new();
        for p in self.model.iter().filter_map(|e| space_of(e)).filter(|p| p.room.is_dwelling()) {
            let name = p.options.dwelling.trim();
            if name.is_empty() {
                continue;
            }
            let i = match out.iter().position(|d| d.name.eq_ignore_ascii_case(name)) {
                Some(i) => i,
                None => {
                    out.push(DwellingCheck {
                        name: name.to_string(),
                        main_rooms: 0,
                        main_rooms_drawn: 0,
                        self_adjusting: false,
                        extract_m3h: 0.0,
                        kitchen_m3h: 0.0,
                        total_min_m3h: 0.0,
                        kitchen_min_m3h: None,
                    });
                    out.len() - 1
                }
            };
            let Some(d) = out.get_mut(i) else { continue };
            d.main_rooms = d.main_rooms.max(p.options.main_rooms);
            d.self_adjusting |= p.options.self_adjusting;
            let flow = p.flow().unwrap_or(0.0);
            match p.room {
                RoomUse::MainRoom => d.main_rooms_drawn += 1,
                RoomUse::Kitchen => {
                    d.kitchen_m3h += flow;
                    d.extract_m3h += flow;
                }
                _ => d.extract_m3h += flow,
            }
        }
        for d in &mut out {
            (d.total_min_m3h, d.kitchen_min_m3h) = cadcraft_hvac::dwelling_minimum(d.main_rooms, d.self_adjusting);
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
}
