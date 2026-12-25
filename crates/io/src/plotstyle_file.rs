//! Reading the binary plot style tables (`.ctb`, `.stb`) other CAD programs write.
//!
//! No specification is published. What is read here comes from the ezdxf project's documentation of the fields and of their values
//! (<https://ezdxf.readthedocs.io/en/stable/addons/acadctb.html>: end, join and fill styles, linetype numbers, default lineweights) and from looking at
//! six files that people published (two of ezdxf's tests, MIT; four tables of offices on GitHub), not from any program's code:
//!
//! - a first line `PIAFILEVERSION_2.0,CTBVER1,compress` (`STBVER1` for the named tables), then `pmzlibcodec`, three 32-bit numbers (a checksum, the
//!   length of the text, the length of the packed text) and the text, packed with zlib;
//! - the text has one `key=value` a line, a string opening with a quote that nothing closes, and blocks `name{` … `}`, in any order;
//! - `color` and `mode_color` hold red, green and blue in their three low bytes. All ones is the object's colour: every style that has it has the bit 4 of
//!   `color_policy` off, and every style of the tables that print black has black and the bit on. When a true colour is chosen `mode_color` holds it
//!   (high byte C2) and `color` the closest index colour;
//! - of the two options the documentation names for `color_policy`, dithering is on in every file (bit 1), so bit 2 is the grey scale;
//! - `lineweight` is 0 for the object's, else a place in `custom_lineweight_table` counted from one: read so, the eight pens of a published table of the
//!   American national standard are 0.18, 0.25, 0.35, 0.50, 0.70, 1.00, 1.40 and 2.00 mm, the widths of that standard.
//!
//! What we have no equal for (most of the numbered linetypes, the scale of the linetypes, the pens of a pen plotter) is left to the object and said.

use std::collections::BTreeMap;

use cadcraft_color::Rgb;
use cadcraft_doc::{CTB_STYLES, EndStyle, FillStyle, JoinStyle, MAX_NAMED_STYLES, MAX_TABLE_FILE, PlotStyle, PlotStyleKind, PlotStyleTable};
use craft_pdf::filters::{self, Filter, Params};

const MARKER: &[u8] = b"PIAFILEVERSION";
const CODEC: &[u8] = b"pmzlibcodec";
/// The three numbers after the codec's name.
const NUMBERS: usize = 12;
/// The deepest blocks go two levels down: the table, then the style.
const MAX_DEPTH: usize = 4;

/// Whether `bytes` are a binary plot style table (or a plotter's file, which has the same start).
pub fn is_binary_plot_style_table(bytes: &[u8]) -> bool {
    bytes.starts_with(MARKER)
}

/// Read a binary table, and what of it was left out, each a sentence. The table has no name of its own: the file's is the caller's to give.
pub fn read_plot_style_table(bytes: &[u8]) -> Result<(PlotStyleTable, Vec<String>), String> {
    if bytes.len() > MAX_TABLE_FILE {
        return Err("the plot style table file is too large".into());
    }
    let head_end = bytes.iter().take(200).position(|b| *b == b'\n').ok_or("not a plot style table")?;
    let head = String::from_utf8_lossy(bytes.get(..head_end).unwrap_or_default()).to_ascii_uppercase();
    let kind = if head.contains("CTBVER") {
        PlotStyleKind::ColorDependent
    } else if head.contains("STBVER") {
        PlotStyleKind::Named
    } else {
        return Err("not a plot style table (a plotter's file?)".into());
    };
    let body =
        bytes.get(head_end + 1..).and_then(|b| b.strip_prefix(CODEC)).ok_or("this plot style table is packed in a way that is not known here")?;
    let (Some(length), Some(packed)) = (body.get(4..8).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes), body.get(NUMBERS..)) else {
        return Err("the plot style table is damaged or too large".into());
    };
    // A file cut short can still unpack to the start of its text: the length it gives tells.
    let text = filters::decode(&[(Filter::Flate, Params::default())], packed, MAX_TABLE_FILE)
        .ok()
        .filter(|t| t.len() == length as usize)
        .ok_or("the plot style table is damaged or too large")?;
    let text = String::from_utf8(text).unwrap_or_else(|e| e.into_bytes().iter().map(|b| char::from(*b)).collect());
    table_of(&text, kind)
}

/// The values of the text, each under its path (`plot_style/3/screen`).
fn values(text: &str) -> BTreeMap<String, &str> {
    let mut out = BTreeMap::new();
    let mut path: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_suffix('{').filter(|n| !n.contains('=')) {
            if path.len() == MAX_DEPTH {
                break;
            }
            path.push(name.trim());
        } else if line == "}" {
            path.pop();
        } else if let Some((key, value)) = line.split_once('=') {
            let at = path.iter().copied().chain([key.trim()]).collect::<Vec<_>>().join("/");
            out.insert(at, value.strip_prefix('"').unwrap_or(value));
        }
    }
    out
}

fn table_of(text: &str, kind: PlotStyleKind) -> Result<(PlotStyleTable, Vec<String>), String> {
    let v = values(text);
    let most = if kind == PlotStyleKind::ColorDependent { CTB_STYLES } else { MAX_NAMED_STYLES };
    let styles: Vec<(PlotStyle, bool)> = (0..most).map_while(|i| style_of(&v, i)).collect();
    if styles.is_empty() || (kind == PlotStyleKind::ColorDependent && styles.len() != CTB_STYLES) {
        return Err("the plot style table has no complete list of styles".into());
    }
    let mut notes = Vec::new();
    let linetypes = styles.iter().filter(|(_, unknown)| *unknown).count();
    if linetypes > 0 {
        notes.push(format!("{linetypes} style(s) ask for a linetype that has no equal here: the object's is kept."));
    }
    let scale = v.get("scale_factor").and_then(|s| number(s)).unwrap_or(1.0);
    if v.get("apply_factor") == Some(&"TRUE") && (scale - 1.0).abs() > 1e-9 {
        notes.push(format!("The table scales the linetypes by {scale}: this is not applied."));
    }
    if kind == PlotStyleKind::Named && v.contains_key(&format!("plot_style/{most}/name")) {
        notes.push(format!("Only the first {most} styles are read."));
    }
    let table = PlotStyleTable {
        name: String::new(),
        description: v.get("description").copied().unwrap_or_default().to_string(),
        kind,
        styles: styles.into_iter().map(|(s, _)| s).collect(),
    };
    Ok((table.sanitized(), notes))
}

/// The number a value starts with (some are followed by the same number in another writing).
fn number(s: &str) -> Option<f64> {
    s.split_whitespace().next()?.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// The style in the place `i`, and whether its linetype is one we do not have.
fn style_of(v: &BTreeMap<String, &str>, i: usize) -> Option<(PlotStyle, bool)> {
    let get = |key: &str| v.get(&format!("plot_style/{i}/{key}")).copied();
    let whole = |key: &str| get(key).and_then(|s| s.trim().parse::<i64>().ok());
    let mut s = PlotStyle::object(get("name")?);
    s.description = get("description").unwrap_or_default().to_string();
    let policy = whole("color_policy").unwrap_or(1);
    s.grayscale = policy & 2 != 0;
    s.color = color_of(whole("color"), whole("mode_color"), policy & 4 != 0);
    s.screening = whole("screen").and_then(|x| u8::try_from(x.clamp(0, 100)).ok()).unwrap_or(100);
    s.lineweight = whole("lineweight")
        .filter(|n| *n > 0)
        .and_then(|n| number(v.get(&format!("custom_lineweight_table/{}", n - 1))?))
        .map(|mm| (mm * 100.0).round().clamp(0.0, 211.0) as u16);
    let linetype = whole("linetype").unwrap_or(OBJECT_LINETYPE);
    s.linetype = linetype_of(linetype).map(str::to_string);
    s.end = match whole("end_style") {
        Some(0) => EndStyle::Butt,
        Some(1) => EndStyle::Square,
        Some(2) => EndStyle::Round,
        Some(3) => EndStyle::Diamond,
        _ => EndStyle::Object,
    };
    s.join = match whole("join_style") {
        Some(0) => JoinStyle::Miter,
        Some(1) => JoinStyle::Bevel,
        Some(2) => JoinStyle::Round,
        Some(3) => JoinStyle::Diamond,
        _ => JoinStyle::Object,
    };
    s.fill = match whole("fill_style") {
        Some(64) => FillStyle::Solid,
        Some(65) => FillStyle::Checkerboard,
        Some(66) => FillStyle::Crosshatch,
        Some(67) => FillStyle::Diamonds,
        Some(68) => FillStyle::HorizontalBars,
        Some(69) => FillStyle::SlantLeft,
        Some(70) => FillStyle::SlantRight,
        Some(71) => FillStyle::SquareDots,
        Some(72) => FillStyle::VerticalBars,
        _ => FillStyle::Object,
    };
    let unknown = linetype != OBJECT_LINETYPE && s.linetype.is_none();
    Some((s, unknown))
}

const OBJECT_LINETYPE: i64 = 31;

/// The numbered linetypes we have under the same name; the others have other dashes than ours.
fn linetype_of(n: i64) -> Option<&'static str> {
    match n {
        0 => Some("Continuous"),
        1 => Some("DASHED"),
        2 => Some("DOT"),
        3 => Some("DASHDOT"),
        _ => None,
    }
}

/// The colour of a style, `None` for the object's: white is only a colour when the style says it has one.
fn color_of(color: Option<i64>, mode_color: Option<i64>, chosen: bool) -> Option<Rgb> {
    const TRUE_COLOR: i64 = 0xC2;
    let c = mode_color.filter(|c| (c >> 24) & 0xFF == TRUE_COLOR).or(color)?;
    let byte = |shift: u32| ((c >> shift) & 0xFF) as u8;
    let rgb = Rgb(byte(16), byte(8), byte(0));
    (chosen || rgb != Rgb(255, 255, 255)).then_some(rgb)
}
