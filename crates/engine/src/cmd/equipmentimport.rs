//! EQUIPMENTIMPORT: the rows of a table the user supplies (a supplier's CSV or Excel sheet) kept as equipment models of the drawing
//! (`docs/fork/import-catalogue.md`). An .xlsx workbook is read by the host's [`SheetReader`]; text is read here.

use std::sync::OnceLock;

use cadcraft_doc::{
    CatalogueField, CatalogueOptions, CatalogueRead, EquipmentKind, MAX_CATALOGUE_CELL, MAX_CATALOGUE_COLUMNS, MAX_CATALOGUE_ROWS, SheetCell,
    read_equipment_catalogue,
};
use serde_json::{Map, Value, json};

use super::{CommandSpec, bad, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "equipmentimport";
/// The largest file read.
pub const MAX_CATALOGUE_FILE: usize = 16 << 20;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Import Equipment Catalogue...", run).menu(&["Draw", "HVAC", "Import Equipment Catalogue..."]).params(
            "{file: path of a .csv, .txt, .tsv or .xlsx table | text: its contents | rows: [[cell]], sheet? (the name of a sheet; the first that is not empty), \
             kind? (the type of the rows when the table has no column of types, as EQUIPMENTADD names them), columns? ({field: number of the column from 1, its heading, or null for none}; \
             fields: name, kind, maker, reference, capacityKw, heatingKw, electricKw, airFlow, noise, length, width, height, weight, fans, connections; those left out are read from the headings), \
             preview? (true: nothing is kept)} → {headings, columns, models (how many), added, replaced, refused: [{line, why, value}], refusedCount, powerLeftOut, sheets, preview? (the models)}: \
             each row becomes a model of the drawing, which EQUIPMENTADD and EQUIPMENTEDIT take by its name; units are read in the headings (mm, kW, m³/h, kg without one)",
        ),
    ]
}

/// The names of the sheets of a workbook, and the cells of one.
pub type SheetTable = (Vec<String>, Vec<Vec<SheetCell>>);
/// Reads the sheet named (else the first that is not empty) of an .xlsx workbook.
pub type SheetReader = fn(&[u8], Option<&str>) -> std::result::Result<SheetTable, String>;

static SHEETS: OnceLock<SheetReader> = OnceLock::new();

/// Install the host's workbook reader (first call wins).
pub fn set_sheet_reader(r: SheetReader) {
    let _ = SHEETS.set(r);
}

/// The table in the bytes of a file: an .xlsx workbook, or text whose separator is found.
pub fn table_of_bytes(bytes: &[u8], sheet: Option<&str>) -> std::result::Result<SheetTable, String> {
    if bytes.len() > MAX_CATALOGUE_FILE {
        return Err(format!("the file is larger than {} MB", MAX_CATALOGUE_FILE >> 20));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return SHEETS.get().ok_or("Excel workbooks can't be read in this build")?(bytes, sheet);
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err("an older .xls workbook: save it again as .xlsx or .csv".into());
    }
    let text = craft_csv::decode_text(bytes);
    let mark = char::from(craft_csv::sniff_delimiter(&text, '"'));
    // One more of each than a table has, so that a longer one is refused and not cut.
    let rows = craft_csv::records(&text, mark, '"', MAX_CATALOGUE_ROWS + 1, MAX_CATALOGUE_COLUMNS + 1);
    let cell = |t: String| SheetCell::Text(t.chars().take(MAX_CATALOGUE_CELL).collect());
    Ok((Vec::new(), rows.into_iter().map(|r| r.into_iter().map(cell).collect()).collect()))
}

/// The bytes of the file at `path`, held to the automation roots.
#[cfg(not(target_arch = "wasm32"))]
pub fn file_bytes(path: &str) -> std::result::Result<Vec<u8>, String> {
    crate::file_access::check_read(path)?;
    crate::capped_read::read_capped(std::path::Path::new(path), MAX_CATALOGUE_FILE).map_err(|e| format!("{path}: {e}"))
}

#[cfg(target_arch = "wasm32")]
pub fn file_bytes(_path: &str) -> std::result::Result<Vec<u8>, String> {
    Err("paths are not available on the web; pass the file's contents as `text`".into())
}

/// `rows` as a call gives them, and as a call is given them.
pub fn rows_json(rows: &[Vec<SheetCell>]) -> Value {
    let cell = |c: &SheetCell| match c {
        SheetCell::Empty => Value::Null,
        SheetCell::Num(v) => json!(v),
        SheetCell::Text(t) | SheetCell::Word(t) | SheetCell::Head(t) => json!(t),
    };
    rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>()).collect()
}

fn rows_param(v: &Value) -> Result<Vec<Vec<SheetCell>>> {
    let wrong = || bad(CMD, "`rows` is a list of rows, each a list of texts, numbers and nulls");
    let rows = v.as_array().ok_or_else(wrong)?;
    if rows.len() > MAX_CATALOGUE_ROWS {
        return Err(bad(CMD, format!("at most {MAX_CATALOGUE_ROWS} rows")));
    }
    let cell = |c: &Value| match c {
        Value::Null => Ok(SheetCell::Empty),
        Value::String(t) => Ok(SheetCell::Text(t.chars().take(MAX_CATALOGUE_CELL).collect())),
        Value::Number(n) => Ok(SheetCell::opt(n.as_f64())),
        _ => Err(wrong()),
    };
    rows.iter().map(|r| r.as_array().ok_or_else(wrong)?.iter().map(cell).collect()).collect()
}

/// `columns`: a number is a column from 1, a text a heading of the table.
fn options(p: &Value, rows: &[Vec<SheetCell>], kind: EquipmentKind) -> Result<CatalogueOptions> {
    let mut o = CatalogueOptions { kind, ..Default::default() };
    let given = match p.get("columns") {
        None | Some(Value::Null) => return Ok(o),
        Some(Value::Object(m)) => m,
        Some(_) => return Err(bad(CMD, "`columns` is an object: {field: column}")),
    };
    let headings = read_equipment_catalogue(rows, &o).map(|r| r.headings).unwrap_or_default();
    for (key, v) in given {
        let f = CatalogueField::ALL.into_iter().find(|f| f.key() == key).ok_or_else(|| bad(CMD, format!("`columns` has no field `{key}`")))?;
        let at = match v {
            Value::Null => None,
            Value::Number(n) => {
                Some(n.as_u64().and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).ok_or_else(|| bad(CMD, "a column is a whole number from 1"))?)
            }
            Value::String(t) => Some(
                headings
                    .iter()
                    .position(|h| h.eq_ignore_ascii_case(t.trim()))
                    .ok_or_else(|| bad(CMD, format!("the table has no heading \"{t}\"")))?,
            ),
            _ => return Err(bad(CMD, "a column is its number, its heading or null")),
        };
        o.columns.insert(f, at);
    }
    Ok(o)
}

fn answer(r: &CatalogueRead, sheets: &[String]) -> Value {
    let columns: Map<String, Value> = r.columns.iter().map(|(f, i)| (f.key().to_string(), json!(i + 1))).collect();
    let refused: Vec<Value> = r.refused.iter().map(|x| json!({ "line": x.line, "why": x.why, "value": x.value })).collect();
    json!({ "headings": r.headings, "columns": columns, "models": r.models.len(), "added": 0, "replaced": 0, "refused": refused,
        "refusedCount": r.refused_count, "powerLeftOut": r.power_left_out, "sheets": sheets })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let failed = |e: String| bad(CMD, e);
    let sheet = str_param(p, "sheet");
    let (sheets, rows) = match (p.get("rows"), str_param(p, "text"), str_param(p, "file")) {
        (Some(v), ..) => (Vec::new(), rows_param(v)?),
        (None, Some(t), _) => table_of_bytes(t.as_bytes(), sheet).map_err(failed)?,
        (None, None, Some(path)) => file_bytes(path).and_then(|b| table_of_bytes(&b, sheet)).map_err(failed)?,
        _ => return Err(bad(CMD, "`file`, `text` or `rows` is required")),
    };
    let kind = match str_param(p, "kind") {
        None => s.last_used.equipment.kind,
        Some(t) => EquipmentKind::parse(t).ok_or_else(|| bad(CMD, "unknown `kind`"))?,
    };
    let read = read_equipment_catalogue(&rows, &options(p, &rows, kind)?).map_err(|e| EngineError::Other(e.to_string()))?;
    let mut out = answer(&read, &sheets);
    if p.get("preview").and_then(Value::as_bool) == Some(true) {
        out["preview"] = serde_json::to_value(read.models.iter().take(cadcraft_doc::MAX_EQUIPMENT_MODELS).collect::<Vec<_>>()).unwrap_or(Value::Null);
        return Ok(out);
    }
    if !read.models.is_empty() {
        let (added, replaced) = s.doc_mut()?.add_equipment_models(read.models).map_err(|e| EngineError::Other(e.to_string()))?;
        out["added"] = json!(added);
        out["replaced"] = json!(replaced);
    }
    Ok(out)
}
