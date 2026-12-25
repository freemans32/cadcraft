//! Excel workbooks (.xlsx) read as plain tables: the text and the numbers of the cells of one sheet, for a catalogue the user supplies.
//!
//! An .xlsx file is a zip (PKWARE's published APPNOTE) of XML parts (ECMA-376): the workbook names the sheets, each sheet gives its cells and the texts
//! are kept once in a table of their own. Formulas, styles, dates and merged cells are not looked at: a cell gives the value it was saved with.
//! The file is not trusted: its size, what it unpacks to and the number of cells are bounded.

use std::collections::HashMap;

use cadcraft_doc::{MAX_CATALOGUE_CELL, MAX_CATALOGUE_COLUMNS, MAX_CATALOGUE_ROWS, SheetCell};
use craft_pdf::filters::{self, Filter, Params};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

/// The largest file, and the most one part of it unpacks to.
pub const MAX_SHEET_FILE: usize = 16 << 20;
const MAX_PART: usize = 64 << 20;
/// Most parts in the zip, and texts kept once.
const MAX_PARTS: usize = 10_000;
const MAX_TEXTS: usize = 1_000_000;
const MAX_CELLS: usize = 1_000_000;

/// The names of the sheets, and the cells of one.
pub type SheetTable = (Vec<String>, Vec<Vec<SheetCell>>);

type Outcome<T> = Result<T, String>;

const DAMAGED: &str = "the workbook is damaged, or too large";

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?)).ok()
}

/// A part of the zip: how it is packed, where its header is and its two sizes.
struct Part {
    method: usize,
    packed: usize,
    size: usize,
    at: usize,
}

struct Zip<'a> {
    bytes: &'a [u8],
    parts: HashMap<String, Part>,
}

impl<'a> Zip<'a> {
    fn open(bytes: &'a [u8]) -> Option<Zip<'a>> {
        // The end record: after it, a comment of 65535 bytes at most.
        let from = bytes.len().saturating_sub(22 + 65_535);
        let end = from + bytes.get(from..)?.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (count, mut at) = (u16_at(bytes, end + 10)?, u32_at(bytes, end + 16)?);
        let mut parts = HashMap::new();
        for _ in 0..count.min(MAX_PARTS) {
            if bytes.get(at..at.checked_add(4)?)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, comment) = (u16_at(bytes, at + 28)?, u16_at(bytes, at + 30)?, u16_at(bytes, at + 32)?);
            let called = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?).into_owned();
            let part =
                Part { method: u16_at(bytes, at + 10)?, packed: u32_at(bytes, at + 20)?, size: u32_at(bytes, at + 24)?, at: u32_at(bytes, at + 42)? };
            parts.insert(called, part);
            at += 46 + name + extra + comment;
        }
        Some(Zip { bytes, parts })
    }

    fn text(&self, name: &str) -> Option<String> {
        let p = self.parts.get(name).filter(|p| p.size <= MAX_PART)?;
        if self.bytes.get(p.at..p.at.checked_add(4)?)? != b"PK\x03\x04" {
            return None;
        }
        let start = p.at + 30 + u16_at(self.bytes, p.at + 26)? + u16_at(self.bytes, p.at + 28)?;
        let packed = self.bytes.get(start..start.checked_add(p.packed)?)?;
        let out = match p.method {
            0 => packed.to_vec(),
            // Deflate without the header and the sum a zlib stream has: the filter reads it raw.
            8 => filters::decode(&[(Filter::Flate, Params::default())], packed, p.size.max(1)).ok()?,
            _ => return None,
        };
        // A part cut short can still unpack to its start.
        if out.len() != p.size {
            return None;
        }
        String::from_utf8(out).ok()
    }
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let a = e.attributes().flatten().find(|a| a.key.local_name().as_ref() == name)?;
    a.normalized_value(XmlVersion::Implicit1_0).ok().map(std::borrow::Cow::into_owned)
}

/// What a part of the workbook is read for: each element as it opens and closes, and the text in between.
enum Piece<'a> {
    Open(&'a str, &'a BytesStart<'a>),
    Close(&'a str),
    Text(&'a str),
}

/// Go through `xml`; `each` says whether to go on.
fn walk(xml: &str, mut each: impl FnMut(Piece) -> bool) -> Outcome<()> {
    let mut r = quick_xml::Reader::from_str(xml);
    loop {
        let on = match r.read_event().map_err(|_| DAMAGED)? {
            Event::Start(e) => each(Piece::Open(e.local_name().as_ref(), &e)),
            Event::Empty(e) => each(Piece::Open(e.local_name().as_ref(), &e)) && each(Piece::Close(e.local_name().as_ref())),
            Event::End(e) => each(Piece::Close(e.local_name().as_ref())),
            Event::Text(t) => each(Piece::Text(&t.xml10_content())),
            Event::CData(t) => each(Piece::Text(&t.xml10_content())),
            Event::GeneralRef(g) => {
                let c = match g.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => quick_xml::escape::resolve_predefined_entity(&g.xml10_content()).unwrap_or_default().to_string(),
                };
                each(Piece::Text(&c))
            }
            Event::Eof => return Ok(()),
            _ => true,
        };
        if !on {
            return Ok(());
        }
    }
}

/// Add to a cell's text, up to the longest a cell is.
fn push(text: &mut String, more: &str) {
    let room = MAX_CATALOGUE_CELL.saturating_sub(text.chars().count());
    text.extend(more.chars().take(room));
}

/// The texts kept once: all the runs of each, but not the reading aids of Japanese (`rPh`).
fn shared_texts(xml: &str) -> Outcome<Vec<String>> {
    let (mut out, mut now, mut inside, mut aid) = (Vec::new(), String::new(), false, false);
    walk(xml, |p| {
        match p {
            Piece::Open("si", _) => now.clear(),
            Piece::Close("si") => out.push(std::mem::take(&mut now)),
            Piece::Open("rPh", _) => aid = true,
            Piece::Close("rPh") => aid = false,
            Piece::Open("t", _) => inside = !aid,
            Piece::Close("t") => inside = false,
            Piece::Text(t) if inside => push(&mut now, t),
            _ => {}
        }
        out.len() < MAX_TEXTS
    })?;
    Ok(out)
}

/// The sheets of the workbook: each name and its part.
fn sheets(zip: &Zip) -> Outcome<Vec<(String, String)>> {
    let mut targets = HashMap::new();
    walk(&zip.text("xl/_rels/workbook.xml.rels").ok_or(DAMAGED)?, |p| {
        if let Piece::Open("Relationship", e) = p
            && let (Some(id), Some(to)) = (attribute(e, "Id"), attribute(e, "Target"))
        {
            let to = to.strip_prefix('/').map_or_else(|| format!("xl/{to}"), str::to_string);
            targets.insert(id, to);
        }
        targets.len() < MAX_PARTS
    })?;
    let mut out = Vec::new();
    walk(&zip.text("xl/workbook.xml").ok_or(DAMAGED)?, |p| {
        if let Piece::Open("sheet", e) = p
            && let (Some(name), Some(id)) = (attribute(e, "name"), attribute(e, "id"))
            && let Some(part) = targets.get(&id).filter(|t| zip.parts.contains_key(*t))
        {
            out.push((name, part.clone()));
        }
        out.len() < MAX_PARTS
    })?;
    Ok(out)
}

/// The column of a cell's address ("AB12": 27), from 0.
fn column_of(address: &str) -> Option<usize> {
    let letters = address.bytes().take_while(u8::is_ascii_alphabetic);
    let n = letters.take(4).fold(0usize, |n, b| n * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1);
    n.checked_sub(1)
}

/// The cells of a sheet, row by row at their place.
fn cells(xml: &str, texts: &[String]) -> Outcome<Vec<Vec<SheetCell>>> {
    let mut rows: Vec<Vec<SheetCell>> = Vec::new();
    let (mut row, mut column, mut kind, mut text, mut inside, mut count) = (0usize, 0usize, String::new(), String::new(), false, 0usize);
    let mut too_many = false;
    walk(xml, |p| {
        match p {
            Piece::Open("row", e) => {
                row = attribute(e, "r").and_then(|r| r.parse().ok()).unwrap_or(row + 1);
                column = 0;
                too_many |= row > MAX_CATALOGUE_ROWS;
            }
            Piece::Open("c", e) => {
                column = attribute(e, "r").and_then(|r| column_of(&r)).unwrap_or(column);
                kind = attribute(e, "t").unwrap_or_default();
                text.clear();
            }
            Piece::Open("v" | "t", _) => inside = true,
            Piece::Close("v" | "t") => inside = false,
            Piece::Text(t) if inside => push(&mut text, t),
            Piece::Close("c") => {
                let cell = match kind.as_str() {
                    "s" => text.trim().parse::<usize>().ok().and_then(|i| texts.get(i)).map_or(SheetCell::Empty, SheetCell::text),
                    "" | "n" => text.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map_or(SheetCell::Empty, SheetCell::Num),
                    // An error (#N/A) is no value.
                    "e" => SheetCell::Empty,
                    _ => SheetCell::text(text.as_str()),
                };
                let given = !matches!(&cell, SheetCell::Empty) && !matches!(&cell, SheetCell::Text(t) if t.trim().is_empty());
                if given && row > 0 && !too_many {
                    count += 1;
                    too_many |= column >= MAX_CATALOGUE_COLUMNS || count > MAX_CELLS;
                    if !too_many {
                        rows.resize_with(rows.len().max(row), Vec::new);
                        if let Some(r) = rows.get_mut(row - 1) {
                            r.resize(r.len().max(column + 1), SheetCell::Empty);
                            r[column] = cell;
                        }
                    }
                }
                column += 1;
            }
            _ => {}
        }
        !too_many
    })?;
    if too_many {
        return Err(format!("the sheet has more than {MAX_CATALOGUE_ROWS} rows or {MAX_CATALOGUE_COLUMNS} columns"));
    }
    Ok(rows)
}

/// The sheet `wanted` of an .xlsx workbook (the first that has something in it when none is named).
pub fn read_xlsx(bytes: &[u8], wanted: Option<&str>) -> Outcome<SheetTable> {
    if bytes.len() > MAX_SHEET_FILE {
        return Err(format!("the workbook is larger than {} MB", MAX_SHEET_FILE >> 20));
    }
    let zip = Zip::open(bytes).ok_or("this is not an .xlsx workbook (an older .xls has to be saved again as .xlsx or .csv)")?;
    let all = sheets(&zip)?;
    let names: Vec<String> = all.iter().map(|s| s.0.clone()).collect();
    let texts =
        if zip.parts.contains_key("xl/sharedStrings.xml") { shared_texts(&zip.text("xl/sharedStrings.xml").ok_or(DAMAGED)?)? } else { Vec::new() };
    let read = |part: &str| cells(&zip.text(part).ok_or(DAMAGED)?, &texts);
    if let Some(w) = wanted {
        let (_, part) = all.iter().find(|s| s.0 == w).ok_or("the workbook has no sheet of this name")?;
        return Ok((names, read(part)?));
    }
    for (_, part) in &all {
        let rows = read(part)?;
        if !rows.is_empty() {
            return Ok((names, rows));
        }
    }
    Err("the workbook is empty".into())
}
