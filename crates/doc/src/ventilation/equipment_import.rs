//! Equipment models read from a table the user supplies (a supplier's CSV or Excel sheet): which column is which, the units its headings give, and one
//! model for each row. A row that cannot be read for sure is refused with the reason, never repaired. Nothing here knows a brand or a product.

use std::collections::{BTreeMap, HashSet};

use super::{EquipmentKind, EquipmentModel, EquipmentParams, HvacUnits, SheetCell, invalid};
use crate::Result;

/// Most rows and columns a table has, and characters in a cell.
pub const MAX_CATALOGUE_ROWS: usize = 20_000;
pub const MAX_CATALOGUE_COLUMNS: usize = 256;
pub const MAX_CATALOGUE_CELL: usize = 500;
/// Where the row of headings is looked for.
const HEADING_ROWS: usize = 30;
/// Refused rows described one by one.
const MAX_REFUSED: usize = 200;

/// What a column of the table can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CatalogueField {
    Name,
    Kind,
    Maker,
    Reference,
    Cooling,
    Heating,
    Electric,
    AirFlow,
    Noise,
    Length,
    Width,
    Height,
    Weight,
    Fans,
    Connections,
}

impl CatalogueField {
    pub const ALL: [CatalogueField; 15] = [
        CatalogueField::Name,
        CatalogueField::Kind,
        CatalogueField::Maker,
        CatalogueField::Reference,
        CatalogueField::Cooling,
        CatalogueField::Heating,
        CatalogueField::Electric,
        CatalogueField::AirFlow,
        CatalogueField::Noise,
        CatalogueField::Length,
        CatalogueField::Width,
        CatalogueField::Height,
        CatalogueField::Weight,
        CatalogueField::Fans,
        CatalogueField::Connections,
    ];

    /// The name of the field in the parameters of the command.
    pub fn key(self) -> &'static str {
        match self {
            CatalogueField::Name => "name",
            CatalogueField::Kind => "kind",
            CatalogueField::Maker => "maker",
            CatalogueField::Reference => "reference",
            CatalogueField::Cooling => "capacityKw",
            CatalogueField::Heating => "heatingKw",
            CatalogueField::Electric => "electricKw",
            CatalogueField::AirFlow => "airFlow",
            CatalogueField::Noise => "noise",
            CatalogueField::Length => "length",
            CatalogueField::Width => "width",
            CatalogueField::Height => "height",
            CatalogueField::Weight => "weight",
            CatalogueField::Fans => "fans",
            CatalogueField::Connections => "connections",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CatalogueField::Name => "Name",
            CatalogueField::Kind => "Type",
            CatalogueField::Maker => "Maker",
            CatalogueField::Reference => "Reference",
            CatalogueField::Cooling => "Cooling power (kW)",
            CatalogueField::Heating => "Heating power (kW)",
            CatalogueField::Electric => "Electrical power (kW)",
            CatalogueField::AirFlow => "Air flow (m³/h)",
            CatalogueField::Noise => "Noise on the sheet (dB(A))",
            CatalogueField::Length => "Length (mm)",
            CatalogueField::Width => "Width (mm)",
            CatalogueField::Height => "Height (mm)",
            CatalogueField::Weight => "Weight (kg)",
            CatalogueField::Fans => "Fans",
            CatalogueField::Connections => "Connections",
        }
    }

    /// What headings call it, without accents: the words of each phrase are all in the heading.
    fn phrases(self) -> &'static [&'static str] {
        match self {
            CatalogueField::Name => &["name", "nom", "model", "modele", "designation", "denomination", "product", "produit", "article", "libelle"],
            CatalogueField::Kind => &["type", "kind", "family", "famille", "category", "categorie"],
            CatalogueField::Maker => &["maker", "brand", "manufacturer", "marque", "fabricant", "constructeur"],
            CatalogueField::Reference => &["reference", "ref", "code", "sku", "part number"],
            CatalogueField::Cooling => &[
                "cooling",
                "cooling power",
                "cooling capacity",
                "capacity",
                "power",
                "froid",
                "frigorifique",
                "puissance",
                "puissance froid",
                "puissance frigorifique",
                "puissance refroidissement",
            ],
            CatalogueField::Heating => &[
                "heating",
                "heating power",
                "heating capacity",
                "heat output",
                "chaud",
                "calorifique",
                "puissance chaud",
                "puissance calorifique",
                "puissance chauffage",
                "puissance thermique",
            ],
            CatalogueField::Electric => &[
                "electrical power",
                "electric power",
                "power input",
                "input power",
                "puissance electrique",
                "puissance absorbee",
                "absorbee",
                "consommation",
            ],
            CatalogueField::AirFlow => &["air flow", "airflow", "debit", "debit air", "air"],
            CatalogueField::Noise => &[
                "noise",
                "sound",
                "noise level",
                "sound level",
                "sound pressure",
                "sound power",
                "bruit",
                "sonore",
                "acoustique",
                "niveau sonore",
                "pression sonore",
                "puissance sonore",
                "pression acoustique",
                "puissance acoustique",
            ],
            CatalogueField::Length => &["length", "longueur"],
            CatalogueField::Width => &["width", "largeur", "depth", "profondeur"],
            CatalogueField::Height => &["height", "hauteur"],
            CatalogueField::Weight => &["weight", "poids", "masse"],
            CatalogueField::Fans => &["fans", "fan", "ventilateurs", "ventilateur"],
            CatalogueField::Connections => &["connections", "connection", "raccords", "raccord", "raccordement", "raccordements"],
        }
    }

    /// What one of `unit` is in the unit the field is kept in; `None` when the field is not given in it.
    fn factor(self, unit: &str) -> Option<f64> {
        let table: &[(&str, f64)] = match self {
            CatalogueField::Length | CatalogueField::Width | CatalogueField::Height => &[("mm", 1.0), ("cm", 10.0), ("m", 1000.0)],
            CatalogueField::Cooling | CatalogueField::Heating | CatalogueField::Electric => &[("kw", 1.0), ("w", 0.001)],
            CatalogueField::AirFlow => &[("m3/h", 1.0), ("m3h", 1.0), ("l/s", 3.6), ("m3/s", 3600.0), ("m3/min", 60.0)],
            CatalogueField::Weight => &[("kg", 1.0)],
            CatalogueField::Noise => &[("db", 1.0), ("dba", 1.0), ("db(a)", 1.0)],
            _ => &[],
        };
        table.iter().find(|(u, _)| *u == unit).map(|(_, f)| *f)
    }

    fn is_number(self) -> bool {
        self == CatalogueField::Fans
            || self.factor("mm").or(self.factor("kw")).or(self.factor("m3/h")).or(self.factor("kg")).or(self.factor("db")).is_some()
    }
}

/// Units a heading can give that no field is kept in: a column in one of them is not taken by itself.
const OTHER_UNITS: [&str; 14] = ["btu", "btu/h", "kbtu/h", "hp", "cv", "ch", "lb", "lbs", "in", "inch", "ft", "cfm", "kcal/h", "fg/h"];
/// Words of a heading that say nothing of what the column is.
const PLAIN_WORDS: [&str; 24] = [
    "de",
    "du",
    "des",
    "d",
    "la",
    "le",
    "l",
    "en",
    "a",
    "au",
    "of",
    "the",
    "nominal",
    "nominale",
    "nominated",
    "total",
    "totale",
    "max",
    "maxi",
    "net",
    "nette",
    "mode",
    "nombre",
    "number",
];

/// Lower case, without accents, a superscript as a digit.
fn plain(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            '³' => '3',
            '²' => '2',
            '’' => '\'',
            '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
            c => c,
        })
        .collect()
}

/// The pieces of a heading a unit can be: what stands between spaces, brackets and commas (`m3/h` stays whole).
fn unit_pieces(plain: &str) -> impl Iterator<Item = &str> {
    plain.split(|c: char| c.is_whitespace() || "()[],;:".contains(c)).filter(|p| !p.is_empty())
}

/// The unit a heading ends with, or gives in brackets.
fn heading_unit(heading: &str, known: impl Fn(&str) -> bool) -> Option<String> {
    let bracketed = heading.contains(['(', '[']);
    unit_pieces(heading).skip(1).filter(|p| known(p)).last().filter(|p| bracketed || heading.ends_with(p)).map(str::to_string)
}

/// How well `heading` names `field`: the share of its words a phrase accounts for, then how many.
fn score(heading: &str, field: CatalogueField) -> Option<(f64, usize)> {
    let is_unit = |w: &str| CatalogueField::ALL.iter().any(|f| f.factor(w).is_some()) || OTHER_UNITS.contains(&w);
    let named = heading.split(['(', '[']).next().filter(|t| !t.trim().is_empty()).unwrap_or(heading);
    let words: Vec<&str> = named
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !PLAIN_WORDS.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .enumerate()
        .filter(|(i, w)| *i == 0 || !is_unit(w))
        .map(|(_, w)| w)
        .collect();
    // A flow, a loss or a connection of the water side is not the air's.
    if field == CatalogueField::AirFlow && words.iter().any(|w| ["eau", "water", "hydraulique"].contains(w)) {
        return None;
    }
    let best = field.phrases().iter().filter(|p| p.split(' ').all(|w| words.contains(&w))).map(|p| p.split(' ').count()).max()?;
    let share = best as f64 / words.len() as f64;
    (share >= 0.5).then_some((share, best))
}

/// The field a heading names; none when it names two as well.
fn field_of(heading: &str) -> Option<((f64, usize), CatalogueField)> {
    let mut found: Vec<_> = CatalogueField::ALL.iter().filter_map(|f| score(heading, *f).map(|s| (s, *f))).collect();
    found.sort_by(|a, b| b.0.0.total_cmp(&a.0.0).then(b.0.1.cmp(&a.0.1)));
    match found.as_slice() {
        [a, b, ..] if a.0 == b.0 => None,
        [a, ..] => Some(*a),
        [] => None,
    }
}

fn text_of(c: Option<&SheetCell>) -> String {
    match c {
        Some(SheetCell::Text(t) | SheetCell::Word(t) | SheetCell::Head(t)) => t.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(SheetCell::Num(v)) => format!("{v}"),
        Some(SheetCell::Empty) | None => String::new(),
    }
}

/// Which column each field is read from.
pub type CatalogueColumns = BTreeMap<CatalogueField, usize>;

/// The fields a row of headings names: the best column of each.
fn columns_of(headings: &[String]) -> CatalogueColumns {
    let mut best: BTreeMap<CatalogueField, ((f64, usize), usize)> = BTreeMap::new();
    let plain: Vec<String> = headings.iter().map(|h| plain(h)).collect();
    for (i, h) in plain.iter().enumerate() {
        let Some((s, f)) = field_of(h) else { continue };
        // In a unit that is none of the field's: what is in it would be read wrong.
        if f.is_number() && heading_unit(h, |p| OTHER_UNITS.contains(&p)).is_some() && !(f == CatalogueField::Cooling && in_horse_power(h)) {
            continue;
        }
        if best.get(&f).is_none_or(|(had, _)| s.0 > had.0 || (s.0 == had.0 && s.1 > had.1)) {
            best.insert(f, (s, i));
        }
    }
    let mut columns: CatalogueColumns = best.into_iter().map(|(f, (_, i))| (f, i)).collect();
    // "Largeur, profondeur, hauteur": the width is then the front, which is the length here.
    if !columns.contains_key(&CatalogueField::Length) {
        let find = |words: [&str; 2]| plain.iter().position(|h| words.iter().any(|w| h.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w)));
        if let (Some(front), Some(depth)) = (find(["largeur", "width"]), find(["profondeur", "depth"])) {
            columns.insert(CatalogueField::Length, front);
            columns.insert(CatalogueField::Width, depth);
        }
    }
    columns
}

fn in_horse_power(heading: &str) -> bool {
    heading_unit(heading, |p| p == "cv" || p == "hp").is_some()
}

/// The decimal mark of the numbers written as text, when the table shows it: a mark followed by anything but three digits is not one of thousands.
fn decimal_mark(rows: &[Vec<SheetCell>]) -> Option<char> {
    let (mut comma, mut point) = (false, false);
    for t in rows.iter().flatten() {
        let SheetCell::Text(t) = t else { continue };
        let digits = t.trim();
        if digits.len() > 24 || !digits.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') {
            continue;
        }
        if let Some((_, after)) = digits.split_once([',', '.'])
            && after.len() != 3
            && !after.is_empty()
            && after.chars().all(|c| c.is_ascii_digit())
        {
            if digits.contains(',') { comma = true } else { point = true }
        }
    }
    match (comma, point) {
        (true, false) => Some(','),
        (false, true) => Some('.'),
        _ => None,
    }
}

/// A number written as text; `None` when it can be read in two ways or is none.
fn number(text: &str, mark: Option<char>) -> Option<f64> {
    let t: String = text.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    let marks: Vec<char> = t.chars().filter(|c| *c == ',' || *c == '.').collect();
    let decimal = match (marks.first(), marks.last()) {
        (Some(a), Some(b)) if a != b => Some(*b),
        (Some(a), Some(_)) if marks.len() > 1 => {
            // Repeated: thousands.
            return t.replace(*a, "").parse().ok();
        }
        (Some(a), Some(_)) => {
            let (before, after) = t.split_once(*a)?;
            if after.len() != 3 || before.trim_start_matches('-') == "0" {
                Some(*a)
            } else if mark == Some(*a) {
                mark
            } else if mark.is_some() {
                None
            } else {
                return None;
            }
        }
        _ => None,
    };
    let plain: String =
        t.chars().filter(|c| Some(*c) == decimal || (*c != ',' && *c != '.')).map(|c| if Some(c) == decimal { '.' } else { c }).collect();
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Why a row was refused: a sentence of the interface, and the value it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedRow {
    /// Its number in the file, from 1.
    pub line: usize,
    pub why: &'static str,
    pub value: String,
}

/// What a table gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogueRead {
    /// The row of the headings, from 0, and the headings.
    pub heading_row: usize,
    pub headings: Vec<String>,
    pub columns: CatalogueColumns,
    pub models: Vec<EquipmentModel>,
    /// The first refused rows, and how many there are.
    pub refused: Vec<RefusedRow>,
    pub refused_count: usize,
    /// Rows whose power was left out: a VRV outdoor unit is given in CV, the others in kW.
    pub power_left_out: usize,
}

/// What the user says of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogueOptions {
    /// The kind of the rows whose table has no column of kinds.
    pub kind: EquipmentKind,
    /// The column of a field, or none: read from the headings for a field that is not named here.
    pub columns: BTreeMap<CatalogueField, Option<usize>>,
}

/// The kind a cell names: as a whole, or by its one word that is a kind ("Cassette 4 voies").
fn kind_named(text: &str) -> Option<EquipmentKind> {
    let t = plain(text);
    EquipmentKind::parse(&t).or_else(|| {
        let mut found: Vec<EquipmentKind> = t
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|w| EquipmentKind::parse(w).or_else(|| EquipmentKind::parse(w.strip_suffix('s')?)))
            .collect();
        found.dedup();
        match found.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    })
}

struct Reader<'a> {
    headings: Vec<String>,
    columns: &'a CatalogueColumns,
    mark: Option<char>,
}

impl Reader<'_> {
    fn text(&self, row: &[SheetCell], f: CatalogueField) -> String {
        self.columns.get(&f).map(|i| text_of(row.get(*i))).unwrap_or_default()
    }

    /// The number of a field, in the field's unit; `None` when the cell says none.
    fn number(&self, row: &[SheetCell], f: CatalogueField) -> std::result::Result<Option<f64>, (&'static str, String)> {
        let Some(at) = self.columns.get(&f) else { return Ok(None) };
        let of_heading =
            heading_unit(self.headings.get(*at).map_or("", String::as_str), |p| f.factor(p).is_some()).and_then(|u| f.factor(&u)).unwrap_or(1.0);
        if let Some(SheetCell::Num(v)) = row.get(*at) {
            return Ok(Some(v * of_heading));
        }
        let text = text_of(row.get(*at));
        let bare = plain(&text);
        if ["", "-", "–", "—", "/", "n/a", "na", "nc", "n.c.", "sans"].contains(&bare.as_str()) {
            return Ok(None);
        }
        // A unit after the number is that of the cell.
        let end = bare.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
        let (digits, unit) = bare.split_at(end);
        let factor = if unit.trim().is_empty() { Some(of_heading) } else { f.factor(unit.trim()) };
        match (number(digits, self.mark), factor) {
            (Some(v), Some(k)) => Ok(Some(v * k)),
            _ => Err(("Not a number that can be read for sure", format!("{} = {text}", self.headings.get(*at).map_or("", String::as_str)))),
        }
    }
}

/// The models of `rows`, read as `options` says. Nothing is kept: see [`crate::Drawing::add_equipment_models`].
pub fn read_equipment_catalogue(rows: &[Vec<SheetCell>], options: &CatalogueOptions) -> Result<CatalogueRead> {
    if rows.len() > MAX_CATALOGUE_ROWS || rows.iter().any(|r| r.len() > MAX_CATALOGUE_COLUMNS) {
        return Err(invalid(format!("A catalogue has at most {MAX_CATALOGUE_ROWS} rows and {MAX_CATALOGUE_COLUMNS} columns.")));
    }
    let heads = |r: &Vec<SheetCell>| r.iter().map(|c| text_of(Some(c))).collect::<Vec<_>>();
    // The first of the rows that name the most fields.
    let (heading_row, headings, mut columns) = rows
        .iter()
        .take(HEADING_ROWS)
        .enumerate()
        .map(|(i, r)| (i, heads(r), columns_of(&heads(r))))
        .reduce(|best, r| if r.2.len() > best.2.len() { r } else { best })
        .ok_or_else(|| invalid("The file has no rows."))?;
    let body = rows.get(heading_row + 1..).unwrap_or_default();
    // A "type" that names no kind of ours ("Type of fluid") is not one.
    if let Some(at) = columns.get(&CatalogueField::Kind).copied()
        && !body.iter().any(|r| kind_named(&text_of(r.get(at))).is_some())
    {
        columns.remove(&CatalogueField::Kind);
    }
    for (f, at) in &options.columns {
        match at {
            Some(i) if *i < headings.len() => columns.insert(*f, *i),
            Some(_) => return Err(invalid("A column of the catalogue is not in the file.")),
            None => columns.remove(f),
        };
    }
    let reader = Reader { headings: headings.iter().map(|h| plain(h)).collect(), columns: &columns, mark: decimal_mark(body) };
    let horse_power = columns.get(&CatalogueField::Cooling).and_then(|i| reader.headings.get(*i)).is_some_and(|h| in_horse_power(h));
    let mut out = CatalogueRead { heading_row, headings, columns: columns.clone(), ..Default::default() };
    let mut names: HashSet<String> = HashSet::new();
    for (i, row) in body.iter().enumerate() {
        if row.iter().all(|c| text_of(Some(c)).is_empty()) {
            continue;
        }
        match model_of(&reader, row, options.kind, horse_power, &names) {
            Ok((m, left_out)) => {
                names.insert(m.name.to_lowercase());
                out.power_left_out += usize::from(left_out);
                out.models.push(m);
            }
            Err((why, value)) => {
                out.refused_count += 1;
                if out.refused.len() < MAX_REFUSED {
                    out.refused.push(RefusedRow { line: heading_row + i + 2, why, value });
                }
            }
        }
    }
    Ok(out)
}

/// The model of a row, and whether its power was left out.
fn model_of(
    r: &Reader,
    row: &[SheetCell],
    kind: EquipmentKind,
    horse_power: bool,
    names: &HashSet<String>,
) -> std::result::Result<(EquipmentModel, bool), (&'static str, String)> {
    use CatalogueField as F;
    let (name, code) = (r.text(row, F::Name), r.text(row, F::Reference));
    // The name; with the reference when another row has it; the reference when the name is too long to be one.
    let candidates = [name.clone(), format!("{name} {code}").trim().to_string(), code.clone()];
    if candidates.iter().all(String::is_empty) {
        return Err(("No name", String::new()));
    }
    let fits: Vec<&String> = candidates.iter().filter(|n| !n.is_empty() && n.chars().count() <= 64).collect();
    let Some(first) = fits.first() else { return Err(("The name is longer than 64 characters", name)) };
    let Some(called) = fits.iter().find(|n| !names.contains(&n.to_lowercase())) else {
        return Err(("Another row has this name", (*first).clone()));
    };
    let written = r.text(row, F::Kind);
    let kind = if written.is_empty() { kind } else { kind_named(&written).ok_or(("Type not known", written))? };
    let size = |f: F| r.number(row, f)?.ok_or(("A size is missing (length, width and height are needed)", f.key().to_string()));
    let power = r.number(row, F::Cooling)?;
    // A VRV outdoor unit is known by its CV, the others by their kW.
    let fits_kind = horse_power == (kind == EquipmentKind::VrfOutdoor);
    let maker = r.text(row, F::Maker);
    let model = EquipmentModel {
        name: (*called).clone(),
        kind,
        reference: [maker, code].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" "),
        capacity_kw: power.filter(|v| fits_kind && *v > 0.0),
        heating_kw: r.number(row, F::Heating)?.filter(|v| *v > 0.0),
        electric_kw: r.number(row, F::Electric)?,
        length_mm: size(F::Length)?,
        width_mm: size(F::Width)?,
        height_mm: size(F::Height)?,
        weight_kg: r.number(row, F::Weight)?.filter(|v| *v > 0.0),
        fans: r.number(row, F::Fans)?.map_or(0, |v| v.round().clamp(0.0, 1.0e6) as u32),
        connections: r.text(row, F::Connections),
        water: None,
        air_m3h: r.number(row, F::AirFlow)?.filter(|v| *v > 0.0),
        noise_dba: r.number(row, F::Noise)?.filter(|v| *v > 0.0),
    };
    // What an equipment of the model would be refused for.
    EquipmentParams::from_model(&model, "1", HvacUnits::default()).validate().map_err(|e| ("Value not accepted", e.to_string()))?;
    if !model.validate() {
        return Err(("Value not accepted", model.name));
    }
    Ok((model, power.is_some() && !fits_kind))
}

impl crate::Drawing {
    /// Keeps `models` in the drawing, each replacing the one of its name; none when they would be more than a drawing keeps. How many are new and replaced.
    pub fn add_equipment_models(&mut self, models: Vec<EquipmentModel>) -> Result<(usize, usize)> {
        let had: HashSet<String> = self.equipment_models.iter().map(|m| m.name.to_lowercase()).collect();
        let new = models.iter().filter(|m| !had.contains(&m.name.trim().to_lowercase())).count();
        let replaced = models.len() - new;
        if had.len() + new > super::MAX_EQUIPMENT_MODELS {
            return Err(invalid(format!(
                "A drawing keeps {} models at most, and would have {}: import fewer rows.",
                super::MAX_EQUIPMENT_MODELS,
                had.len() + new
            )));
        }
        for m in models {
            self.save_equipment_model(m)?;
        }
        Ok((new, replaced))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Vec<Vec<SheetCell>> {
        text.lines().map(|l| l.split(';').map(SheetCell::text).collect()).collect()
    }

    fn read(text: &str) -> CatalogueRead {
        read_equipment_catalogue(&table(text), &CatalogueOptions { kind: EquipmentKind::Cassette, ..Default::default() }).unwrap()
    }

    #[test]
    fn a_french_sheet_is_read_with_its_units_under_its_title() {
        let r = read(
            "Tarif d'essai;;\n;;\nDésignation;Référence;Type;Puissance froid (W);Débit d'air (l/s);Débit d'eau (l/h);Largeur (cm);Profondeur (cm);Hauteur (mm);Puissance sonore (dB(A));Poids\n\
             Appareil A;R-1;Cassette 4 voies;2 500;100;430;60;55,5;250;47;18,2 kg\nAppareil B;R-2;Unité murale;3500;-;;80;20;300;;",
        );
        assert_eq!((r.heading_row, r.models.len(), r.refused_count), (2, 2, 0), "{:?}", r.refused);
        let a = &r.models[0];
        assert_eq!(
            (a.kind, a.capacity_kw, a.air_m3h, a.noise_dba, a.weight_kg),
            (EquipmentKind::Cassette, Some(2.5), Some(360.0), Some(47.0), Some(18.2))
        );
        // The width is the front: the length of the block.
        assert_eq!((a.length_mm, a.width_mm, a.height_mm), (600.0, 555.0, 250.0));
        assert_eq!((r.models[1].kind, r.models[1].air_m3h), (EquipmentKind::WallUnit, None));
    }

    #[test]
    fn a_doubtful_row_is_refused_with_its_line_and_the_others_are_read() {
        let r = read(
            "Name;Type;Length;Width;Height;Cooling (kW)\nA;cassette;600;600;250;2.5\n;cassette;600;600;250;2.5\nB;cassette;600;;250;2.5\nC;toaster;600;600;250;2.5\nD;cassette;600;600;250;2 to 5\nA;cassette;600;600;250;2.5\nE;cassette;6;600;250;2.5",
        );
        assert_eq!(r.models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["A"]);
        assert_eq!(r.refused.iter().map(|x| x.line).collect::<Vec<_>>(), [3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_number_that_reads_two_ways_is_settled_by_the_table_or_refused() {
        assert_eq!(number("1.200", None), None);
        assert_eq!((number("1.200", Some(',')), number("1.200", Some('.'))), (Some(1200.0), Some(1.2)));
        assert_eq!((number("1 234,5", None), number("1,234.5", None), number("1.234.567", None)), (Some(1234.5), Some(1234.5), Some(1_234_567.0)));
        assert_eq!((number("0,125", None), number("12-15", None), number("", None)), (Some(0.125), None, None));
    }

    #[test]
    fn a_power_in_another_unit_is_never_taken_for_kilowatts() {
        let r = read("Name;Length;Width;Height;Cooling power (BTU/h)\nA;600;600;250;9000");
        assert_eq!((r.models[0].capacity_kw, r.columns.contains_key(&CatalogueField::Cooling)), (None, false));
        // CV for a VRV outdoor unit, kW for the others.
        let r = read("Name;Type;Length;Width;Height;Power (CV)\nA;VRV;900;700;1600;8\nB;cassette;600;600;250;3");
        assert_eq!((r.models[0].capacity_kw, r.models[1].capacity_kw, r.power_left_out), (Some(8.0), None, 1));
    }

    #[test]
    fn the_user_s_columns_win_and_rows_with_one_name_take_their_reference() {
        let t = table("Gamme;Code;Longueur;Largeur;Hauteur;X\nG;10;600;600;250;7\nG;20;700;600;250;8");
        let mut o = CatalogueOptions { kind: EquipmentKind::Ducted, ..Default::default() };
        o.columns.insert(CatalogueField::Name, Some(0));
        o.columns.insert(CatalogueField::Cooling, Some(5));
        let r = read_equipment_catalogue(&t, &o).unwrap();
        assert_eq!(r.models.iter().map(|m| (m.name.as_str(), m.capacity_kw)).collect::<Vec<_>>(), [("G", Some(7.0)), ("G 20", Some(8.0))]);
        o.columns.insert(CatalogueField::Name, Some(99));
        assert!(read_equipment_catalogue(&t, &o).is_err());
        assert!(read_equipment_catalogue(&[], &o).is_err());
    }

    #[test]
    fn more_models_than_a_drawing_keeps_are_all_refused() {
        let rows = format!("Name;Length;Width;Height\n{}", (0..600).map(|i| format!("M{i};600;600;250\n")).collect::<String>());
        let mut d = crate::Drawing::new_metric();
        let all = read(&rows).models;
        assert!(d.add_equipment_models(all.clone()).is_err() && d.equipment_models.is_empty());
        assert_eq!(d.add_equipment_models(all[..5].to_vec()).unwrap(), (5, 0));
        assert_eq!(d.add_equipment_models(all[4..6].to_vec()).unwrap(), (1, 1));
    }
}
