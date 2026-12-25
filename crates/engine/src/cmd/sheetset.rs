//! SHEETSET: the sheets of the drawing (its layouts) as a set: listed with what their title blocks say, given one common title block, numbered, revised
//! and put in order. They are plotted together by PLOT with `layouts`, and listed on a sheet by SCHEDULE with the kind `sheets`.

use cadcraft_doc::{CodeCell, Drawing, Handle, HvacUnits, PAPERS, Revision, SHEET_MARGIN_MM, Sheet, Space, TitleBlockParams, titleblock_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{Result, Session};

const CMD: &str = "sheetset";
const MAX_DIGITS: u64 = 6;

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Sheet Set...", run).menu(&["File", "Sheet Set..."]).params(
        "{layouts?: [name] (the sheets it is about, default all), from?: name (the sheet whose title block gives the others the project, the address, the parties, the \
         picture, the language and the common cells of the code), add?: bool (with `from`: a sheet without a title block gets one), numbering?: {prefix?, start? (default 1), \
         digits? (1 to 6, default 2)} (the numbers, in the order of the sheets), viewScales?: bool (each title block says the scale of its views), \
         revision?: {index, date, nature, by?, checked?} (one more line, and the index and date cells), sheets?: [{layout, number?, title?, index?, date?, scale?}], \
         order?: [name] (every layout, in its new order)} → {sheets: [{layout, titleBlock, number, title, index, date, scale, viewScale, paper, landscape}], changed, \
         left: [{layout, why}]}. Without parameters it only lists.",
    )
}

/// What a call changes, and the sheets it could not.
struct Work {
    blocks: Vec<(Handle, TitleBlockParams, TitleBlockParams)>,
    left: Vec<(String, String)>,
}

fn text(v: &Value, key: &str) -> Result<Option<String>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string())),
        Some(_) => Err(bad(CMD, format!("`{key}` must be text"))),
    }
}

/// The names `list` gives, as the drawing writes them, each once.
fn names(d: &Drawing, key: &str, list: &Value) -> Result<Vec<String>> {
    let items = list.as_array().ok_or_else(|| bad(CMD, format!("`{key}` is a list of layout names")))?;
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for v in items {
        let n = v.as_str().ok_or_else(|| bad(CMD, format!("`{key}` is a list of layout names")))?;
        let l = d.layout(n).ok_or_else(|| bad(CMD, format!("no layout `{n}`")))?;
        if !out.contains(&l.name) {
            out.push(l.name.clone());
        }
    }
    Ok(out)
}

fn block(d: &Drawing, sheet: &Sheet) -> Option<(Handle, TitleBlockParams)> {
    let h = sheet.title_block?;
    Some((h, titleblock_of(d.entity(h)?)?))
}

/// A title block for the sheet `name`, at the right edge of its paper.
fn new_block(d: &Drawing, name: &str, from: &TitleBlockParams) -> std::result::Result<(Vec2, TitleBlockParams), String> {
    let page = cadcraft_render::paper::sheet(d, name).ok_or("no such layout")?;
    let (w, h) = (page.size.x * page.unit_mm, page.size.y * page.unit_mm);
    let (short, long) = (w.min(h), w.max(h));
    let paper = PAPERS
        .iter()
        .find(|(_, a, b)| (a - short).abs() <= 2.0 && (b - long).abs() <= 2.0)
        .ok_or("its paper is not A4 to A0: give it a page setup first")?;
    let mut t = TitleBlockParams { paper: paper.0.into(), landscape: w > h, units: HvacUnits { mm_per_unit: page.unit_mm }, ..from.clone() };
    if t.paper != from.paper {
        t.width_mm = cadcraft_doc::default_width_mm(paper.0);
    }
    t.height_override_mm = None;
    (t.title, t.revisions) = (String::new(), Vec::new());
    for c in t.codes.iter_mut().filter(|c| !cadcraft_doc::is_common_cell(&c.label)) {
        c.value.clear();
    }
    t.validate().map_err(|e| e.to_string())?;
    let at = Vec2::new((w - SHEET_MARGIN_MM - t.width_mm).max(0.0), SHEET_MARGIN_MM) * (1.0 / page.unit_mm);
    Ok((at, t))
}

/// Puts the sheets in the order of `order`, which names each of them.
fn reorder(s: &mut Session, order: &Value) -> Result<()> {
    let order = names(s.doc()?, "order", order)?;
    if order.len() != s.doc()?.layouts.len() {
        return Err(bad(CMD, "`order` names every layout once"));
    }
    for l in &mut s.doc_mut()?.layouts {
        if let Some(k) = order.iter().position(|n| *n == l.name) {
            l.tab_order = k as u32 + 1;
        }
    }
    Ok(())
}

/// Gives the title block of `from` to the sheets `about`, and one to those that have none when `add` says so.
fn share(s: &mut Session, about: &[String], from: &str, add: bool, left: &mut Vec<(String, String)>) -> Result<usize> {
    let d = s.doc()?;
    let from = d.layout(from).map(|l| l.name.clone()).ok_or_else(|| bad(CMD, format!("no layout `{from}`")))?;
    let sheets = d.sheets();
    let model = sheets.iter().find(|x| x.layout == from).and_then(|x| block(d, x)).map(|b| b.1);
    let model = model.ok_or_else(|| bad(CMD, format!("the sheet {from} has no title block to give")))?;
    let mut changed = 0;
    for sheet in sheets.iter().filter(|x| x.layout != from && about.contains(&x.layout)) {
        match block(s.doc()?, sheet) {
            Some((h, was)) => {
                let mut t = was.clone();
                t.take_common(&model);
                if t == was {
                    continue;
                }
                match t.validate() {
                    Ok(()) => s.doc_mut()?.regenerate_titleblock(h, &t)?,
                    Err(e) => {
                        left.push((sheet.layout.clone(), e.to_string()));
                        continue;
                    }
                }
                changed += 1;
            }
            None if add => match new_block(s.doc()?, &sheet.layout, &model) {
                Ok((at, t)) => {
                    let common = s.current_common();
                    s.doc_mut()?.add_titleblock(&Space::Paper(sheet.layout.clone()), common, at, t)?;
                    changed += 1;
                }
                Err(why) => left.push((sheet.layout.clone(), why)),
            },
            None => left.push((sheet.layout.clone(), "it has no title block".into())),
        }
    }
    Ok(changed)
}

/// The number of the sheet `k` of the set.
fn numbering(v: &Value) -> Result<impl Fn(usize) -> String> {
    let whole = |key: &str, default: u64, most: u64| match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(n) => n.as_u64().filter(|n| *n <= most).ok_or_else(|| bad(CMD, format!("`{key}` is a whole number up to {most}"))),
    };
    let (prefix, start, digits) = (text(v, "prefix")?.unwrap_or_default(), whole("start", 1, 100_000)?, whole("digits", 2, MAX_DIGITS)?);
    Ok(move |k: usize| format!("{prefix}{:0width$}", start + k as u64, width = digits as usize))
}

impl Work {
    /// Changes the title block of `sheet` with `f`, which says what cell the block lacks.
    fn change(&mut self, d: &Drawing, sheet: &Sheet, f: impl FnOnce(&mut TitleBlockParams) -> Option<&'static str>) {
        let found = match self.blocks.iter_mut().find(|b| Some(b.0) == sheet.title_block) {
            Some(b) => Some(&mut b.2),
            None => block(d, sheet).and_then(|(h, t)| {
                self.blocks.push((h, t.clone(), t));
                self.blocks.last_mut().map(|b| &mut b.2)
            }),
        };
        let why = match found {
            Some(t) => f(t),
            None => Some("it has no title block"),
        };
        if let Some(why) = why
            && !self.left.iter().any(|(n, w)| *n == sheet.layout && w == why)
        {
            self.left.push((sheet.layout.clone(), why.into()));
        }
    }
}

fn cell(t: &mut TitleBlockParams, cell: CodeCell, value: &str) -> Option<&'static str> {
    (!t.set_cell(cell, value)).then_some(match cell {
        CodeCell::Number => "its title block has no cell for the number",
        CodeCell::Index => "its title block has no cell for the revision",
        CodeCell::Date => "its title block has no cell for the date",
        CodeCell::Scale => "its title block has no cell for the scale",
    })
}

/// The fields one sheet is given by hand.
fn one_sheet(d: &Drawing, sheets: &[Sheet], given: &Value, work: &mut Work) -> Result<()> {
    let name = str_param(given, "layout").ok_or_else(|| bad(CMD, "each of `sheets` has a `layout`"))?;
    let name = &d.layout(name).ok_or_else(|| bad(CMD, format!("no layout `{name}`")))?.name;
    let Some(sheet) = sheets.iter().find(|x| x.layout == *name) else { return Ok(()) };
    if let Some(title) = text(given, "title")? {
        work.change(d, sheet, |t| {
            t.title = title;
            None
        });
    }
    for (key, c) in [("number", CodeCell::Number), ("index", CodeCell::Index), ("date", CodeCell::Date), ("scale", CodeCell::Scale)] {
        if let Some(v) = text(given, key)? {
            work.change(d, sheet, |t| cell(t, c, &v));
        }
    }
    Ok(())
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["layouts", "from", "add", "numbering", "viewScales", "revision", "sheets", "order"])?;
    let given = |key: &str| p.get(key).filter(|v| !v.is_null());
    let about = match given("layouts") {
        Some(l) => names(s.doc()?, "layouts", l)?,
        None => s.doc()?.layouts.iter().map(|l| l.name.clone()).collect(),
    };
    if let Some(order) = given("order") {
        reorder(s, order)?;
    }
    let mut work = Work { blocks: Vec::new(), left: Vec::new() };
    let mut changed = 0;
    if let Some(from) = str_param(p, "from") {
        changed += share(s, &about, from, p.get("add").and_then(Value::as_bool).unwrap_or(false), &mut work.left)?;
    }
    let d = s.doc()?;
    let sheets = d.sheets();
    let chosen: Vec<&Sheet> = sheets.iter().filter(|x| about.contains(&x.layout)).collect();
    if let Some(v) = given("numbering") {
        let number = numbering(v)?;
        let mut k = 0;
        for sheet in &chosen {
            work.change(d, sheet, |t| cell(t, CodeCell::Number, &number(k)));
            // A sheet that cannot say its number takes none.
            k += usize::from(sheet.title_block.is_some());
        }
    }
    if p.get("viewScales").and_then(Value::as_bool) == Some(true) {
        for sheet in chosen.iter().filter(|x| !x.view_scale.is_empty()) {
            work.change(d, sheet, |t| cell(t, CodeCell::Scale, &sheet.view_scale));
        }
    }
    if let Some(v) = given("revision") {
        let field = |key: &str| text(v, key).map(Option::unwrap_or_default);
        let line = Revision { index: field("index")?, date: field("date")?, nature: field("nature")?, by: field("by")?, checked: field("checked")? };
        if line.index.is_empty() {
            return Err(bad(CMD, "a revision has an `index`"));
        }
        for sheet in &chosen {
            work.change(d, sheet, |t| {
                t.revisions.push(line.clone());
                t.revision_rows = t.revision_rows.max(t.revisions.len());
                let no_index = cell(t, CodeCell::Index, &line.index);
                if line.date.is_empty() { no_index } else { cell(t, CodeCell::Date, &line.date).or(no_index) }
            });
        }
    }
    if let Some(v) = given("sheets") {
        for one in v.as_array().ok_or_else(|| bad(CMD, "`sheets` is a list"))? {
            one_sheet(d, &sheets, one, &mut work)?;
        }
    }
    work.blocks.retain(|(_, was, now)| was != now);
    // All or none: a text too long is refused before anything is written.
    for (_, _, now) in &work.blocks {
        now.validate()?;
    }
    for (h, _, now) in &work.blocks {
        s.doc_mut()?.regenerate_titleblock(*h, now)?;
    }
    changed += work.blocks.len();
    let left: Vec<Value> = work.left.iter().map(|(layout, why)| json!({ "layout": layout, "why": why })).collect();
    let sheets: Vec<Value> = s
        .doc()?
        .sheets()
        .iter()
        .map(|x| {
            let mut v = serde_json::to_value(x).unwrap_or_default();
            v["titleBlock"] = json!(x.title_block.map(|h| h.hex()));
            v
        })
        .collect();
    Ok(json!({ "sheets": sheets, "changed": changed, "left": left }))
}
