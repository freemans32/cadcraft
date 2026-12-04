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
}

fn three() -> u32 {
    3
}

impl Default for SpaceOptions {
    fn default() -> Self {
        SpaceOptions { main_rooms: 3, multiple_wc: false, show_flow: true, area_m2: None, dwelling: String::new(), self_adjusting: false, hood: false }
    }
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
        if let Some(c) = polygon_centroid(&self.outline)
            && point_in_polygon(&self.outline, c)
        {
            return c;
        }
        let n = self.outline.len();
        for i in 0..n {
            for j in i + 2..n {
                if let (Some(a), Some(b)) = (self.outline.get(i), self.outline.get(j)) {
                    let m = (*a + *b) * 0.5;
                    if point_in_polygon(&self.outline, m) {
                        return m;
                    }
                }
            }
        }
        self.outline.first().copied().unwrap_or(Vec2::ZERO)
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
        if self.options.show_flow {
            lines.push(format!("{flow:.0} m³/h"));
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
