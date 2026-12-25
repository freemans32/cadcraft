//! Schedules: a table of the drawing that keeps what it lists (which objects, which columns, which filters) and is filled again from the
//! objects of model space after a change. It is a `TABLE`, so it is styled, broken, printed and saved like any other; its settings are in
//! its extended data.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{DoorKind, Frame, Glazing, invalid, xdata};
use crate::{Entity, EntityKind, Handle, OpeningKind, RawTag, Result, Table, TableCell};

/// The registered application name of a schedule's extended data.
pub const SCHEDULE_APP: &str = "CADCRAFT_SCHEDULE";
const XDATA_FORMAT: &str = "SCHEDULE1";
/// Most rows of objects a schedule writes (a table has at most 2,000 rows).
pub const MAX_SCHEDULE_ROWS: usize = 1900;
pub const MAX_SCHEDULE_COLUMNS: usize = 30;
pub const MAX_SCHEDULE_FILTERS: usize = 20;
const MAX_TEXT: usize = 80;
const MAX_WORDS: usize = 200;

/// What a schedule lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleKind {
    #[default]
    Rooms,
    Walls,
    Doors,
    Windows,
    Slabs,
    Equipment,
    AirTerminals,
    Ducts,
    Pipes,
    Devices,
    Sanitary,
    Furniture,
    /// The sheets of the drawing, as their title blocks say.
    Sheets,
    /// The pieces of the ducts marked for the workshop.
    Pieces,
}

/// A column a schedule can have.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ScheduleField {
    pub id: &'static str,
    /// The heading, in English, with its unit.
    pub label: &'static str,
    /// The decimals of a number; `None` for a text.
    pub decimals: Option<usize>,
    /// Whether the numbers of several objects add up.
    pub sum: bool,
}

const fn text(id: &'static str, label: &'static str) -> ScheduleField {
    ScheduleField { id, label, decimals: None, sum: false }
}
const fn number(id: &'static str, label: &'static str, decimals: usize) -> ScheduleField {
    ScheduleField { id, label, decimals: Some(decimals), sum: false }
}
const fn amount(id: &'static str, label: &'static str, decimals: usize) -> ScheduleField {
    ScheduleField { id, label, decimals: Some(decimals), sum: true }
}

const NAME: ScheduleField = text("name", "Name");
const TYPE: ScheduleField = text("type", "Type");
const SIZE: ScheduleField = text("size", "Size");
const CIRCUIT: ScheduleField = text("circuit", "Circuit");
const LENGTH_MM: ScheduleField = number("length", "Length (mm)", 0);
const WIDTH: ScheduleField = number("width", "Width (mm)", 0);
const DEPTH: ScheduleField = number("depth", "Depth (mm)", 0);
const HEIGHT: ScheduleField = number("height", "Height (mm)", 0);
const THICKNESS: ScheduleField = number("thickness", "Thickness (mm)", 0);
const LENGTH_M: ScheduleField = amount("length", "Length (m)", 2);
const AREA: ScheduleField = amount("area", "Area (m²)", 2);
const VOLUME: ScheduleField = amount("volume", "Volume (m³)", 2);
const FLOW: ScheduleField = amount("flow", "Air flow (m³/h)", 0);
const POWER_W: ScheduleField = amount("power", "Power (W)", 0);
const ROOM: ScheduleField = text("room", "Room");

const ROOMS: &[ScheduleField] = &[NAME, TYPE, AREA, number("perimeter", "Perimeter (m)", 2), VOLUME, amount("occupants", "Occupants", 0), FLOW];
const WALLS: &[ScheduleField] = &[
    text("style", "Style"),
    THICKNESS,
    LENGTH_M,
    HEIGHT,
    AREA,
    amount("netArea", "Area without openings (m²)", 2),
    amount("volume", "Volume without openings (m³)", 2),
];
const OPENINGS: &[ScheduleField] =
    &[text("tag", "Tag"), TYPE, text("style", "Style"), WIDTH, HEIGHT, number("sill", "Sill (mm)", 0), AREA, text("fire", "Fire rating"), text("frame", "Material"), text("glazing", "Glazing"), number("u", "Uw or Ud (W/(m².K))", 2)];
const SLABS: &[ScheduleField] =
    &[NAME, TYPE, text("style", "Style"), THICKNESS, number("elevation", "Altitude (mm)", 0), AREA, VOLUME, number("u", "U (W/(m².K))", 2)];
const EQUIPMENT: &[ScheduleField] = &[
    NAME,
    TYPE,
    text("model", "Model"),
    text("reference", "Reference"),
    amount("cooling", "Cooling (kW)", 2),
    amount("heating", "Heating (kW)", 2),
    amount("electric", "Electric power (kW)", 2),
    FLOW,
    number("noise", "Noise (dB(A))", 0),
    LENGTH_MM,
    WIDTH,
    HEIGHT,
    amount("weight", "Weight (kg)", 1),
    CIRCUIT,
    text("address", "Address"),
    ROOM,
];
const TERMINALS: &[ScheduleField] = &[
    NAME,
    TYPE,
    text("air", "Air"),
    FLOW,
    WIDTH,
    DEPTH,
    number("neck", "Duct connection (mm)", 0),
    number("pressure", "Pressure drop (Pa)", 0),
    ROOM,
];
const DUCTS: &[ScheduleField] = &[
    SIZE,
    text("air", "Air"),
    LENGTH_M,
    number("flow", "Air flow (m³/h)", 0),
    number("velocity", "Velocity (m/s)", 2),
    number("insulation", "Insulation (mm)", 0),
];
const PIPES: &[ScheduleField] = &[
    text("service", "Service"),
    text("leg", "Supply or return"),
    SIZE,
    LENGTH_M,
    text("network", "Network"),
    number("flow", "Water flow (m³/h)", 2),
    number("velocity", "Velocity (m/s)", 2),
    number("insulation", "Insulation (mm)", 0),
];
const DEVICES: &[ScheduleField] = &[NAME, TYPE, CIRCUIT, POWER_W, number("height", "Height (mm)", 0), text("address", "Address"), ROOM];
const SANITARY: &[ScheduleField] =
    &[NAME, TYPE, WIDTH, DEPTH, number("drain", "Drain (mm)", 0), amount("cold", "Cold water (l/s)", 2), amount("hot", "Hot water (l/s)", 2), ROOM];
const FURNITURE: &[ScheduleField] = &[NAME, WIDTH, DEPTH, HEIGHT, POWER_W, ROOM];
const SHEETS: &[ScheduleField] = &[
    text("number", "Sheet number"),
    text("title", "Title"),
    text("index", "Revision"),
    text("date", "Date"),
    text("scale", "Scale"),
    text("paper", "Paper"),
    text("layout", "Layout"),
];
const PIECES: &[ScheduleField] = &[
    text("mark", "Mark"),
    text("type", "Type"),
    SIZE,
    text("detail", "Detail"),
    number("length", "Length (mm)", 0),
    text("air", "Air"),
    number("insulation", "Insulation (mm)", 0),
    amount("weight", "Weight (kg)", 1),
    text("accessories", "Accessories"),
    text("level", "Level"),
    amount("count", "Count", 0),
];
/// The columns every kind has but the sheets and the pieces.
const COMMON: &[ScheduleField] = &[text("level", "Level"), text("phase", "Phase"), text("layer", "Layer"), amount("count", "Count", 0)];

impl ScheduleKind {
    pub const ALL: [ScheduleKind; 14] = [
        ScheduleKind::Rooms,
        ScheduleKind::Walls,
        ScheduleKind::Doors,
        ScheduleKind::Windows,
        ScheduleKind::Slabs,
        ScheduleKind::Equipment,
        ScheduleKind::AirTerminals,
        ScheduleKind::Ducts,
        ScheduleKind::Pipes,
        ScheduleKind::Devices,
        ScheduleKind::Sanitary,
        ScheduleKind::Furniture,
        ScheduleKind::Sheets,
        ScheduleKind::Pieces,
    ];

    /// The name commands take.
    pub fn name(self) -> &'static str {
        match self {
            ScheduleKind::Rooms => "rooms",
            ScheduleKind::Walls => "walls",
            ScheduleKind::Doors => "doors",
            ScheduleKind::Windows => "windows",
            ScheduleKind::Slabs => "slabs",
            ScheduleKind::Equipment => "equipment",
            ScheduleKind::AirTerminals => "airTerminals",
            ScheduleKind::Ducts => "ducts",
            ScheduleKind::Pipes => "pipes",
            ScheduleKind::Devices => "devices",
            ScheduleKind::Sanitary => "sanitary",
            ScheduleKind::Furniture => "furniture",
            ScheduleKind::Sheets => "sheets",
            ScheduleKind::Pieces => "pieces",
        }
    }

    pub fn parse(text: &str) -> Option<ScheduleKind> {
        ScheduleKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(text.trim()))
    }

    /// The columns it can have, its own first.
    pub fn fields(self) -> impl Iterator<Item = ScheduleField> {
        let own = match self {
            ScheduleKind::Rooms => ROOMS,
            ScheduleKind::Walls => WALLS,
            ScheduleKind::Doors | ScheduleKind::Windows => OPENINGS,
            ScheduleKind::Slabs => SLABS,
            ScheduleKind::Equipment => EQUIPMENT,
            ScheduleKind::AirTerminals => TERMINALS,
            ScheduleKind::Ducts => DUCTS,
            ScheduleKind::Pipes => PIPES,
            ScheduleKind::Devices => DEVICES,
            ScheduleKind::Sanitary => SANITARY,
            ScheduleKind::Furniture => FURNITURE,
            ScheduleKind::Sheets => SHEETS,
            ScheduleKind::Pieces => PIECES,
        };
        let common = if matches!(self, ScheduleKind::Sheets | ScheduleKind::Pieces) { &[] } else { COMMON };
        own.iter().chain(common).copied()
    }

    pub fn field(self, id: &str) -> Option<ScheduleField> {
        self.fields().find(|f| f.id.eq_ignore_ascii_case(id.trim()))
    }

    /// The columns a new schedule of it starts with.
    pub fn usual_columns(self) -> &'static [&'static str] {
        match self {
            ScheduleKind::Rooms => &["name", "level", "area", "perimeter", "volume"],
            ScheduleKind::Walls => &["style", "thickness", "count", "length", "netArea"],
            ScheduleKind::Doors => &["tag", "type", "width", "height", "fire", "count"],
            ScheduleKind::Windows => &["tag", "style", "width", "height", "sill", "area", "count"],
            ScheduleKind::Slabs => &["name", "type", "thickness", "area", "volume"],
            ScheduleKind::Equipment => &["name", "type", "reference", "cooling", "heating", "electric", "room"],
            ScheduleKind::AirTerminals => &["name", "air", "flow", "count"],
            ScheduleKind::Ducts => &["size", "air", "length"],
            ScheduleKind::Pipes => &["service", "size", "length"],
            ScheduleKind::Devices => &["circuit", "type", "power", "count"],
            ScheduleKind::Sanitary => &["type", "width", "depth", "count"],
            ScheduleKind::Furniture => &["name", "width", "depth", "count"],
            ScheduleKind::Pieces => &["mark", "type", "size", "detail", "length", "air", "weight"],
            ScheduleKind::Sheets => &["number", "title", "index", "date", "scale", "paper"],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleColumn {
    pub field: String,
    /// The heading; empty: the field's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub heading: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleTest {
    #[default]
    Is,
    IsNot,
    Contains,
    AtLeast,
    AtMost,
    Empty,
    Filled,
}

impl ScheduleTest {
    pub const ALL: [ScheduleTest; 7] = [
        ScheduleTest::Is,
        ScheduleTest::IsNot,
        ScheduleTest::Contains,
        ScheduleTest::AtLeast,
        ScheduleTest::AtMost,
        ScheduleTest::Empty,
        ScheduleTest::Filled,
    ];

    /// Whether it compares with a value.
    pub fn takes_value(self) -> bool {
        !matches!(self, ScheduleTest::Empty | ScheduleTest::Filled)
    }
}

/// Only the objects whose `field` passes `test` are listed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleFilter {
    pub field: String,
    #[serde(default)]
    pub test: ScheduleTest,
    #[serde(default)]
    pub value: String,
}

/// What a schedule lists and how.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleParams {
    pub kind: ScheduleKind,
    pub columns: Vec<ScheduleColumn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<ScheduleFilter>,
    /// The field the rows are sorted by; empty: the columns, from the first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sort: String,
    /// Rows that say the same are one, and their amounts are added.
    #[serde(default)]
    pub group: bool,
    /// A last row with the amounts added.
    #[serde(default)]
    pub totals: bool,
    /// French tags (P1, F1) and a decimal comma.
    #[serde(default)]
    pub french: bool,
    /// How the values of the drawing's own vocabulary are written ("cassette" → "Cassette 4 voies", "total" → "Total").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub words: BTreeMap<String, String>,
}

/// What a schedule says now.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ScheduleRows {
    pub headings: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// The objects listed.
    pub objects: usize,
    /// Rows past the most a table holds, not written.
    pub left_out: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    None,
    Text(String),
    Number(f64),
}

impl From<Option<f64>> for Value {
    fn from(v: Option<f64>) -> Value {
        v.filter(|x| x.is_finite()).map_or(Value::None, Value::Number)
    }
}
impl From<f64> for Value {
    fn from(v: f64) -> Value {
        Some(v).into()
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Value {
        if v.trim().is_empty() { Value::None } else { Value::Text(v.trim().to_string()) }
    }
}
impl From<String> for Value {
    fn from(v: String) -> Value {
        v.as_str().into()
    }
}

/// Names in the order a person counts them: "F2" before "F10".
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    let digits = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = String::new();
        while let Some(c) = it.next_if(char::is_ascii_digit) {
            n.push(c);
        }
        n.trim_start_matches('0').to_string()
    };
    loop {
        let o = match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (x, y) = (digits(&mut a), digits(&mut b));
                x.len().cmp(&y.len()).then(x.cmp(&y))
            }
            (Some(x), Some(y)) => {
                a.next();
                b.next();
                x.to_lowercase().cmp(y.to_lowercase())
            }
        };
        if o != Ordering::Equal {
            return o;
        }
    }
}

/// What the fields need beyond the object itself, read once.
#[derive(Default)]
struct Around {
    rooms: Vec<(String, Vec<Vec2>)>,
    tags: BTreeMap<Handle, String>,
    /// The area the openings take off each wall, m².
    opened: BTreeMap<Handle, f64>,
}

impl ScheduleParams {
    pub fn new(kind: ScheduleKind) -> ScheduleParams {
        let columns = kind.usual_columns().iter().map(|f| ScheduleColumn { field: (*f).to_string(), heading: String::new() }).collect();
        ScheduleParams { kind, columns, ..ScheduleParams::default() }
    }

    pub fn validate(&self) -> Result<()> {
        let short = |t: &str| t.chars().count() <= MAX_TEXT && !t.chars().any(char::is_control);
        if self.columns.is_empty() || self.columns.len() > MAX_SCHEDULE_COLUMNS {
            return Err(invalid(format!("A schedule has 1 to {MAX_SCHEDULE_COLUMNS} columns.")));
        }
        if self.filters.len() > MAX_SCHEDULE_FILTERS || self.words.len() > MAX_WORDS {
            return Err(invalid(format!("A schedule has at most {MAX_SCHEDULE_FILTERS} filters and {MAX_WORDS} words.")));
        }
        let named =
            self.columns.iter().map(|c| &c.field).chain(self.filters.iter().map(|f| &f.field)).chain(Some(&self.sort).filter(|s| !s.is_empty()));
        for f in named {
            if self.kind.field(f).is_none() {
                return Err(invalid(format!("A schedule of {} has no field called {f}.", self.kind.name())));
            }
        }
        let written =
            self.columns.iter().map(|c| &c.heading).chain(self.filters.iter().map(|f| &f.value)).chain(self.words.iter().flat_map(|(k, v)| [k, v]));
        if !written.into_iter().all(|t| short(t)) {
            return Err(invalid(format!("The texts of a schedule have at most {MAX_TEXT} characters, without control characters.")));
        }
        for f in self.filters.iter().filter(|f| matches!(f.test, ScheduleTest::AtLeast | ScheduleTest::AtMost)) {
            if parse_number(&f.value).is_none() {
                return Err(invalid(format!("The filter on {} needs a number.", f.field)));
            }
        }
        Ok(())
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        self.validate()?;
        xdata::to_xdata(SCHEDULE_APP, XDATA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<ScheduleParams> {
        let p: ScheduleParams = xdata::from_xdata(SCHEDULE_APP, XDATA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }

    /// The extended data of a table that becomes this schedule, or stays one with other settings.
    pub fn with_xdata(&self, tags: &[RawTag]) -> Result<Vec<RawTag>> {
        Ok(xdata::replace(SCHEDULE_APP, tags, self.to_xdata()?))
    }

    fn word<'a>(&'a self, text: &'a str) -> &'a str {
        self.words.get(text).map_or(text, String::as_str)
    }

    fn written(&self, field: &ScheduleField, v: &Value) -> String {
        match v {
            Value::None => String::new(),
            Value::Text(t) => self.word(t).to_string(),
            Value::Number(n) => {
                let t = format!("{n:.*}", field.decimals.unwrap_or(2));
                if self.french { t.replace('.', ",") } else { t }
            }
        }
    }

    fn passes(&self, f: &ScheduleFilter, v: &Value) -> bool {
        // A text is compared as it is written in the table, or as the drawing has it.
        let same = |t: &str| t.eq_ignore_ascii_case(f.value.trim()) || self.word(t).to_lowercase() == f.value.trim().to_lowercase();
        let is = || match v {
            Value::None => f.value.trim().is_empty(),
            Value::Text(t) => same(t),
            Value::Number(n) => parse_number(&f.value).is_some_and(|x| (x - n).abs() < 0.005),
        };
        match f.test {
            ScheduleTest::Is => is(),
            ScheduleTest::IsNot => !is(),
            ScheduleTest::Contains => match v {
                Value::Text(t) => self.word(t).to_lowercase().contains(&f.value.trim().to_lowercase()),
                _ => false,
            },
            ScheduleTest::AtLeast | ScheduleTest::AtMost => match (v, parse_number(&f.value)) {
                (Value::Number(n), Some(x)) if f.test == ScheduleTest::AtLeast => *n >= x - 1e-9,
                (Value::Number(n), Some(x)) => *n <= x + 1e-9,
                _ => false,
            },
            ScheduleTest::Empty => *v == Value::None,
            ScheduleTest::Filled => *v != Value::None,
        }
    }
}

/// A number typed with a comma or a point.
fn parse_number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite())
}

/// The schedule a table is, when it carries usable schedule data.
pub fn schedule_of(e: &Entity) -> Option<ScheduleParams> {
    matches!(e.kind, EntityKind::Table(_)).then(|| ScheduleParams::from_xdata(&e.common.xdata))?
}

impl crate::Drawing {
    /// What schedule `p` lists now, from the objects of model space. Nothing is drawn.
    pub fn schedule_rows(&self, p: &ScheduleParams) -> Result<ScheduleRows> {
        p.validate()?;
        let around = self.around(p);
        let columns: Vec<ScheduleField> = p.columns.iter().filter_map(|c| p.kind.field(&c.field)).collect();
        let sort = p.kind.field(&p.sort);
        let mut found: Vec<(Value, Vec<Value>)> = Vec::new();
        let read: Vec<Vec<(&str, Value)>> = match p.kind {
            ScheduleKind::Sheets => self.sheets().iter().map(sheet_fields).collect(),
            ScheduleKind::Pieces => self.duct_pieces().iter().map(piece_fields).collect(),
            _ => self.model.iter().filter_map(|e| self.scheduled(p.kind, e, &around)).collect(),
        };
        for read in read {
            let value = |id: &str| read.iter().find(|(k, _)| *k == id).map_or(Value::None, |(_, v)| v.clone());
            if p.filters.iter().all(|f| p.kind.field(&f.field).is_some_and(|k| p.passes(f, &value(k.id)))) {
                found.push((sort.map_or(Value::None, |f| value(f.id)), columns.iter().map(|c| value(c.id)).collect()));
            }
        }
        let objects = found.len();
        if p.group {
            found = grouped(p, &columns, found);
        }
        let order = |a: &Value, b: &Value| match (a, b) {
            (Value::Number(x), Value::Number(y)) => x.total_cmp(y),
            (Value::Text(x), Value::Text(y)) => natural(p.word(x), p.word(y)),
            // What is not given comes last.
            (a, b) => (*a == Value::None).cmp(&(*b == Value::None)),
        };
        found.sort_by(|a, b| {
            let rest = a.1.iter().zip(&b.1).map(|(x, y)| order(x, y)).find(|o| *o != Ordering::Equal);
            order(&a.0, &b.0).then(rest.unwrap_or(Ordering::Equal))
        });
        let write = |r: &[Value]| -> Vec<String> { columns.iter().zip(r).map(|(c, v)| p.written(c, v)).collect() };
        let mut rows: Vec<Vec<String>> = found.iter().take(MAX_SCHEDULE_ROWS).map(|(_, r)| write(r)).collect();
        if p.totals && !found.is_empty() {
            let all = found.iter().fold(vec![Value::None; columns.len()], |sum, (_, r)| add(&columns, sum, r));
            let mut last = write(&all);
            // The word is written in the first column that has no sum.
            if let Some(cell) = last.iter_mut().find(|c| c.is_empty()) {
                *cell = p.words.get("total").cloned().unwrap_or_else(|| "Total".into());
            }
            rows.push(last);
        }
        let headings =
            p.columns.iter().zip(&columns).map(|(c, f)| if c.heading.is_empty() { f.label.to_string() } else { c.heading.clone() }).collect();
        Ok(ScheduleRows { headings, rows, objects, left_out: found.len().saturating_sub(MAX_SCHEDULE_ROWS) })
    }

    fn around(&self, p: &ScheduleParams) -> Around {
        let uses = |id: &str| {
            p.columns.iter().map(|c| &c.field).chain(p.filters.iter().map(|f| &f.field)).chain(Some(&p.sort)).any(|f| f.eq_ignore_ascii_case(id))
        };
        let mut a = Around::default();
        if uses("room") {
            a.rooms = self
                .model
                .iter()
                .filter(|e| super::space_of(e).is_some())
                .filter_map(|e| self.space_outline(e.handle).map(|(s, w)| (s.name, w)))
                .collect();
        }
        match p.kind {
            ScheduleKind::Doors | ScheduleKind::Windows if uses("tag") => {
                let t = self.arch_takeoff(&crate::Space::Model, p.french);
                a.tags = t.openings.iter().flat_map(|o| o.handles.iter().map(|h| (*h, o.tag.clone()))).collect();
            }
            ScheduleKind::Walls => {
                for (o, hit) in self.model.iter().filter_map(|e| self.opening_host(e.handle)) {
                    *a.opened.entry(hit.wall).or_default() += o.width_mm * o.height_mm / 1.0e6;
                }
            }
            _ => {}
        }
        a
    }

    /// The fields of `e`, when it is an object of `kind`.
    fn scheduled(&self, kind: ScheduleKind, e: &Entity, around: &Around) -> Option<Vec<(&'static str, Value)>> {
        let mut v = match kind {
            // Not objects of the drawing: read by `sheet_fields` and `piece_fields`.
            ScheduleKind::Sheets | ScheduleKind::Pieces => return None,
            ScheduleKind::Rooms => {
                let s = super::space_of(e)?;
                let round = super::arch_takeoff::path_length(&s.outline, true) * s.units.mm_per_unit / 1000.0;
                vec![
                    ("name", s.name.as_str().into()),
                    ("type", super::name_of_room(s.room).into()),
                    ("area", s.area_m2().into()),
                    ("perimeter", round.into()),
                    ("volume", s.volume_m3().into()),
                    ("occupants", Some(f64::from(s.occupants)).filter(|n| *n > 0.0).into()),
                    ("flow", s.flow().ok().into()),
                ]
            }
            ScheduleKind::Walls => {
                let w = crate::wall_of(e)?;
                let length = super::arch_takeoff::path_length(&w.centreline(), w.closed) * w.units.mm_per_unit / 1000.0;
                let gross = length * w.height / 1000.0;
                let net = (gross - around.opened.get(&e.handle).copied().unwrap_or(0.0)).max(0.0);
                vec![
                    ("style", w.style.name.as_str().into()),
                    ("thickness", w.style.thickness().into()),
                    ("length", length.into()),
                    ("height", w.height.into()),
                    ("area", gross.into()),
                    ("netArea", net.into()),
                    ("volume", (net * w.style.thickness() / 1000.0).into()),
                ]
            }
            ScheduleKind::Doors | ScheduleKind::Windows => {
                let o = crate::opening_of(e)?;
                let heat = self.heat_load.opening_heat(&self.heat_load.coefficients(), &o);
                let own_frame = o.thermal.frame.filter(|_| heat.glazed).map(Frame::material);
                if (o.kind == OpeningKind::Window) != (kind == ScheduleKind::Windows) || o.kind == OpeningKind::Bay {
                    return None;
                }
                vec![
                    ("tag", around.tags.get(&e.handle).map_or("", String::as_str).into()),
                    ("type", o.kind.name().into()),
                    ("style", o.style.name().into()),
                    ("width", o.width_mm.into()),
                    ("height", o.height_mm.into()),
                    ("sill", o.sill_mm.into()),
                    ("area", (o.width_mm * o.height_mm / 1.0e6).into()),
                    ("fire", o.fire_text().into()),
                    // What the opening says of itself: the general choice of the heating load is not a choice made for it.
                    ("frame", o.thermal.door.filter(|_| !heat.glazed).map(DoorKind::describe).or(own_frame).unwrap_or("").into()),
                    ("glazing", heat.glazing.map_or("", Glazing::describe).into()),
                    ("u", heat.own.map_or_else(|| "".into(), |_| heat.u.into())),
                ]
            }
            ScheduleKind::Slabs => {
                let s = super::slab_of(e)?;
                vec![
                    ("name", s.name.as_str().into()),
                    ("type", s.kind.name().into()),
                    ("style", s.style.as_ref().map_or("", |x| x.name.as_str()).into()),
                    ("u", s.u().into()),
                    ("thickness", s.thickness_mm.into()),
                    ("elevation", s.elevation_mm.into()),
                    ("area", s.area_m2().into()),
                    ("volume", (s.area_m2() * s.thickness_mm / 1000.0).into()),
                ]
            }
            ScheduleKind::Equipment => {
                let q = super::equipment_of(e)?;
                vec![
                    ("name", q.name.as_str().into()),
                    ("type", q.kind.name().into()),
                    ("model", q.model.as_str().into()),
                    ("reference", q.reference.as_str().into()),
                    ("cooling", q.capacity_kw.into()),
                    ("heating", q.heating_kw.into()),
                    ("electric", q.electric_kw.into()),
                    ("flow", q.air_m3h.into()),
                    ("noise", q.noise_dba.into()),
                    ("length", q.length_mm.into()),
                    ("width", q.width_mm.into()),
                    ("height", q.height_mm.into()),
                    ("weight", q.weight_kg.into()),
                    ("circuit", q.circuit.as_str().into()),
                    ("address", q.address.as_str().into()),
                ]
            }
            ScheduleKind::AirTerminals => {
                let t = super::air_terminal_of(e)?;
                vec![
                    ("name", t.model.name.as_str().into()),
                    ("type", t.model.kind.name().into()),
                    ("air", t.air.name().into()),
                    ("flow", t.flow_m3h.into()),
                    ("width", t.model.width_mm.into()),
                    ("depth", t.model.depth_mm.into()),
                    ("neck", t.model.neck_mm.into()),
                    ("pressure", t.model.pressure_drop_pa.into()),
                ]
            }
            ScheduleKind::Ducts => {
                let d = super::duct_of(e)?;
                vec![
                    ("size", d.size_label().into()),
                    ("air", d.air.name().into()),
                    ("length", (d.length * d.units.mm_per_unit / 1000.0).into()),
                    ("flow", d.flow_m3h.into()),
                    ("velocity", d.velocity.into()),
                    ("insulation", d.insulation.map(|i| i.thickness_mm).into()),
                ]
            }
            ScheduleKind::Pipes => {
                let d = super::pipe_of(e)?;
                vec![
                    ("service", d.service.name().into()),
                    ("leg", if d.service.has_legs() { d.leg.name() } else { "" }.into()),
                    ("size", d.size_text().into()),
                    ("length", d.length_m().into()),
                    ("network", d.network.as_str().into()),
                    ("flow", d.flow_m3h.into()),
                    ("velocity", d.velocity.into()),
                    ("insulation", Some(d.insulation_mm).filter(|t| *t > 0.0).into()),
                ]
            }
            ScheduleKind::Devices => {
                let d = super::device_of(e)?;
                vec![
                    ("name", d.name.as_str().into()),
                    ("type", d.kind.name().into()),
                    ("circuit", d.circuit.as_str().into()),
                    ("power", Some(d.power_w).filter(|w| *w > 0.0).into()),
                    ("height", d.height_mm.into()),
                    ("address", d.address.as_str().into()),
                ]
            }
            ScheduleKind::Sanitary => {
                let s = super::sanitary_of(e)?;
                vec![
                    ("name", s.name.as_str().into()),
                    ("type", s.kind.name().into()),
                    ("width", s.width_mm.into()),
                    ("depth", s.depth_mm.into()),
                    ("drain", Some(s.drain_dn_mm).filter(|d| s.drain.is_some() && *d > 0.0).into()),
                    ("cold", s.cold_ls.into()),
                    ("hot", s.hot_ls.into()),
                ]
            }
            ScheduleKind::Furniture => {
                let f = super::furniture_of(e)?;
                vec![
                    ("name", f.name.as_str().into()),
                    ("width", f.width_mm.into()),
                    ("depth", f.depth_mm.into()),
                    ("height", f.height_mm.into()),
                    ("power", f.power_w.into()),
                ]
            }
        };
        if let EntityKind::Insert(i) = &e.kind {
            let at = Vec2::new(i.insert.x, i.insert.y);
            let room = around.rooms.iter().find(|(_, outline)| cadcraft_geom::point_in_polygon(outline, at));
            v.push(("room", room.map_or("", |r| r.0.as_str()).into()));
        }
        v.push(("level", crate::level_of(e).unwrap_or_default().into()));
        v.push(("phase", super::Phase::of_layer(&e.common.layer).name().into()));
        v.push(("layer", e.common.layer.as_str().into()));
        v.push(("count", 1.0.into()));
        Some(v)
    }

    /// Fills every schedule again, wherever it is placed. Returns how many said something else than before.
    pub fn refresh_schedules(&mut self) -> usize {
        let all: Vec<(Handle, ScheduleParams)> = std::iter::once(&self.model)
            .chain(self.layouts.iter().map(|l| &l.entities))
            .flat_map(|s| s.iter())
            .filter_map(|e| Some((e.handle, schedule_of(e)?)))
            .collect();
        let mut changed = 0;
        for (h, p) in all {
            let Ok(now) = self.schedule_rows(&p) else { continue };
            let Some(EntityKind::Table(t)) = self.entity(h).map(|e| &e.kind) else { continue };
            let Some(new) = refilled(t, &now.rows) else { continue };
            if self.modify_entity(h, |e| e.kind = EntityKind::Table(new)).is_ok() {
                changed += 1;
            }
        }
        changed
    }
}

/// What the title block of a sheet says; the scale of its views and the name of its tab when it says none.
fn sheet_fields(s: &super::Sheet) -> Vec<(&'static str, Value)> {
    let or = |text: &str, other: &str| Value::from(if text.is_empty() { other } else { text });
    vec![
        ("number", s.number.as_str().into()),
        ("title", or(&s.title, &s.layout)),
        ("index", s.index.as_str().into()),
        ("date", s.date.as_str().into()),
        ("scale", or(&s.scale, &s.view_scale)),
        ("paper", s.paper.as_str().into()),
        ("layout", s.layout.as_str().into()),
    ]
}

fn piece_fields(p: &super::DuctPiece) -> Vec<(&'static str, Value)> {
    vec![
        ("mark", p.mark.as_str().into()),
        ("type", p.cut.name().into()),
        ("size", p.size.as_str().into()),
        ("detail", p.detail.as_str().into()),
        ("length", p.length_mm.into()),
        ("air", p.air.name().into()),
        ("insulation", p.insulation_mm.into()),
        ("weight", p.weight_kg.into()),
        ("accessories", p.accessories_text().into()),
        ("level", p.level.as_str().into()),
        ("count", 1.0.into()),
    ]
}

/// `t` with `rows` for its data; `None` when it already says that. The title, the headings, the widths and the looks of each row stay.
fn refilled(t: &Table, rows: &[Vec<String>]) -> Option<Table> {
    let top = usize::from(t.title) + usize::from(t.header);
    let now = t.cells.get(top..).unwrap_or_default();
    let written = |text: &str| crate::mtext_literal(text);
    let same = now.len() == rows.len() && now.iter().zip(rows).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.text == written(y)));
    if same {
        return None;
    }
    let mut new = t.clone();
    let model_row: Vec<TableCell> = now.last().cloned().unwrap_or_default();
    let height = t.row_heights.get(top..).and_then(<[f64]>::last).or(t.row_heights.last()).copied().unwrap_or(t.text_height * 2.0);
    let last_style = t.row_styles.get(top..).and_then(<[String]>::last).cloned();
    new.cells.truncate(top);
    for (i, row) in rows.iter().enumerate() {
        let like = now.get(i).unwrap_or(&model_row);
        let cells = row.iter().enumerate().map(|(c, text)| {
            // A formula or a merge typed over a data row does not outlive the row it was typed on.
            TableCell { text: written(text), formula: None, merged: None, ..like.get(c).cloned().unwrap_or_default() }
        });
        new.cells.push(cells.collect());
    }
    new.row_heights.resize(top + rows.len(), height);
    if let Some(style) = last_style {
        new.row_styles.resize(top + rows.len(), style);
    }
    Some(new)
}

/// `sum` with the amounts of `row` added; the other columns stay empty.
fn add(columns: &[ScheduleField], sum: Vec<Value>, row: &[Value]) -> Vec<Value> {
    columns
        .iter()
        .zip(sum.into_iter().zip(row))
        .map(|(c, (a, b))| match (a, b) {
            _ if !c.sum => Value::None,
            (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
            (Value::None, b) => b.clone(),
            (a, _) => a,
        })
        .collect()
}

/// The rows that say the same, as one with their amounts added.
fn grouped(p: &ScheduleParams, columns: &[ScheduleField], rows: Vec<(Value, Vec<Value>)>) -> Vec<(Value, Vec<Value>)> {
    let mut by: BTreeMap<Vec<String>, (Value, Vec<Value>)> = BTreeMap::new();
    for (sort, row) in rows {
        let key = columns.iter().zip(&row).filter(|(c, _)| !c.sum).map(|(c, v)| p.written(c, v)).collect();
        match by.entry(key) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert((sort, row));
            }
            std::collections::btree_map::Entry::Occupied(mut e) => {
                let (_, kept) = e.get_mut();
                let sums = add(columns, kept.clone(), &row);
                for ((c, k), s) in columns.iter().zip(kept.iter_mut()).zip(sums) {
                    if c.sum {
                        *k = s;
                    }
                }
            }
        }
    }
    // Sorted by an amount, a group is placed by its sum when that column is shown.
    let shown = p.kind.field(&p.sort).filter(|f| f.sum).and_then(|f| columns.iter().position(|c| c.id == f.id));
    by.into_values().map(|(sort, row)| (shown.and_then(|i| row.get(i).cloned()).unwrap_or(sort), row)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_as_a_person_counts() {
        let mut v = vec!["F10", "f2", "F1", "TD1-C12", "TD1-C3"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["F1", "f2", "F10", "TD1-C3", "TD1-C12"]);
    }

    #[test]
    fn every_kind_starts_with_columns_it_has() {
        for k in ScheduleKind::ALL {
            let p = ScheduleParams::new(k);
            assert_eq!(ScheduleParams::from_xdata(&p.to_xdata().unwrap()), Some(p), "{k:?}");
        }
    }
}
