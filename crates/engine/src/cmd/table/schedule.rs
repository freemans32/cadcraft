//! SCHEDULE: a table filled from the objects of the drawing (rooms, doors, equipment...) with the columns, filters, grouping and totals
//! asked for, and filled again after each command. The core is `cadcraft_doc::Drawing::schedule_rows`.

use std::sync::Arc;

use cadcraft_doc::{
    Drawing, EntityKind, Handle, HvacUnits, ScheduleColumn, ScheduleKind, ScheduleParams, ScheduleRows, Space, Table, TableCell, schedule_of,
};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::paste::{PasteTableM, build_table};
use super::{MAX_COLS, style_of};
use crate::cmd::{CommandSpec, bad, point_param, str_param};
use crate::{Result, Session};

const CMD: &str = "schedule";
/// The height of the texts of a schedule laid in model space, mm.
const TEXT_MM: f64 = 150.0;

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Schedule...", run).menu(&["Draw", "Schedule..."]).params(
        "{kind: rooms|walls|doors|windows|slabs|equipment|airTerminals|ducts|pipes|devices|sanitary|furniture|sheets|pieces, columns?: [field | {field, heading}] (default: the usual ones), \
         filters?: [{field, test: is|isNot|contains|atLeast|atMost|empty|filled, value}] (all must pass), sort? (a field), group?: bool (rows that say the same are one, their amounts added), \
         totals?: bool (a last row), title?, words?: {value: how it is written}, lang?: fr|en (tags and decimal comma), at?: [x, y] (lay the table there), textHeight? (drawing units), \
         handle? (a schedule laid before: it is changed with what is given here), fields?: bool (only list the fields of the kind)} \
         → {headings, rows, objects, leftOut, schedule (its settings), handle?} or {fields: [{id, label, decimals, sum}]}. Without `at` nothing is laid. A schedule follows the drawing after each command.",
    )
}

/// The settings `p` asks for, over those of `base`.
fn asked(p: &Value, base: Option<ScheduleParams>) -> Result<ScheduleParams> {
    let kind = match str_param(p, "kind") {
        Some(t) => Some(
            ScheduleKind::parse(t).ok_or_else(|| bad(CMD, format!("`kind` is one of {}", ScheduleKind::ALL.map(ScheduleKind::name).join(", "))))?,
        ),
        None => None,
    };
    let mut q = match (kind, base) {
        (Some(k), Some(b)) if b.kind == k => b,
        (Some(k), _) => ScheduleParams::new(k),
        (None, Some(b)) => b,
        (None, None) => return Err(bad(CMD, "`kind` is required")),
    };
    let given = |key: &str| p.get(key).filter(|v| !v.is_null()).cloned();
    if let Some(v) = given("columns") {
        let list = v.as_array().ok_or_else(|| bad(CMD, "`columns` is a list"))?;
        let one = |c: &Value| match c.as_str() {
            Some(f) => Ok(ScheduleColumn { field: f.to_string(), heading: String::new() }),
            None => serde_json::from_value(c.clone()).map_err(|_| bad(CMD, "a column is a field or {field, heading}")),
        };
        q.columns = list.iter().take(MAX_COLS).map(one).collect::<Result<_>>()?;
    }
    if let Some(v) = given("filters") {
        q.filters = serde_json::from_value(v).map_err(|e| bad(CMD, format!("`filters` is a list of {{field, test, value}}: {e}")))?;
    }
    if let Some(v) = given("words") {
        q.words = serde_json::from_value(v).map_err(|_| bad(CMD, "`words` is {value: text}"))?;
    }
    if let Some(v) = str_param(p, "sort") {
        q.sort = v.trim().to_string();
    }
    for (key, slot) in [("group", &mut q.group), ("totals", &mut q.totals)] {
        if let Some(v) = given(key) {
            *slot = v.as_bool().ok_or_else(|| bad(CMD, format!("`{key}` is true or false")))?;
        }
    }
    if let Some(l) = str_param(p, "lang") {
        q.french = l.eq_ignore_ascii_case("fr");
    }
    // The fields as the kind names them, whatever case they were typed in.
    let known = |f: &str| q.kind.field(f).map_or(f.to_string(), |k| k.id.to_string());
    let (columns, filters): (Vec<String>, Vec<String>) =
        (q.columns.iter().map(|c| known(&c.field)).collect(), q.filters.iter().map(|f| known(&f.field)).collect());
    let sort = known(&q.sort);
    q.columns.iter_mut().zip(columns).for_each(|(c, f)| c.field = f);
    q.filters.iter_mut().zip(filters).for_each(|(c, f)| c.field = f);
    q.sort = if q.sort.is_empty() { String::new() } else { sort };
    q.validate()?;
    Ok(q)
}

/// The table that says `now`, its corner at `at`.
fn table_of(s: &Session, now: &ScheduleRows, title: &str, at: Vec2, text_height: Option<f64>) -> Result<Table> {
    let d = s.doc()?;
    let height = text_height.or_else(|| (s.space() == Space::Model).then(|| HvacUnits::of(d).to_units(TEXT_MM)));
    let mut data = Vec::with_capacity(now.rows.len() + 1);
    data.push(now.headings.clone());
    data.extend(now.rows.iter().cloned());
    let mut t = build_table(d, &style_of(s), at, &data, height);
    t.header = true;
    if !title.is_empty() {
        let mut row = vec![TableCell::default(); t.col_widths.len()];
        if let Some(c) = row.first_mut() {
            c.text = cadcraft_doc::mtext_literal(title);
            c.merged = Some((1, t.col_widths.len() as u32));
        }
        t.cells.insert(0, row);
        t.row_heights.insert(0, t.row_heights.first().copied().unwrap_or(t.text_height * 2.0) * 1.4);
        t.title = true;
    }
    Ok(t)
}

fn text_height(p: &Value) -> Result<Option<f64>> {
    match p.get("textHeight").filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => {
            v.as_f64().filter(|h| h.is_finite() && *h > 0.0 && *h <= 1e9).map(Some).ok_or_else(|| bad(CMD, "`textHeight` is a positive number"))
        }
    }
}

/// The text of a table's title, "" without one.
fn title_of(t: &Table) -> String {
    t.cells.first().and_then(|r| r.first()).filter(|_| t.title).map_or_else(String::new, |c| cadcraft_doc::plain_mtext(&c.text))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let target = match p.get("handle").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let h = v.as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "`handle` is a hex string"))?;
            let e = s.doc()?.entity(h).ok_or_else(|| bad(CMD, "no such object"))?;
            let (Some(q), EntityKind::Table(t)) = (schedule_of(e), &e.kind) else { return Err(bad(CMD, "the object is not a schedule")) };
            Some((h, q, t.clone()))
        }
    };
    let q = asked(p, target.as_ref().map(|t| t.1.clone()))?;
    if p.get("fields").and_then(Value::as_bool) == Some(true) {
        return Ok(json!({ "fields": q.kind.fields().collect::<Vec<_>>() }));
    }
    let now = s.doc()?.schedule_rows(&q)?;
    let mut out = json!({ "headings": now.headings, "rows": now.rows, "objects": now.objects, "leftOut": now.left_out, "schedule": q });
    let height = text_height(p)?;
    let title = str_param(p, "title").map(|t| t.trim().chars().take(80).collect::<String>());
    if let Some((h, was, old)) = target {
        if q != was || title.is_some() || height.is_some() {
            let corner = Vec2::new(old.insert.x, old.insert.y);
            let mut t = table_of(s, &now, &title.unwrap_or_else(|| title_of(&old)), corner, height.or(Some(old.text_height)))?;
            // A column that stays keeps the width it was given.
            if height.is_none() {
                for (c, w) in q.columns.iter().zip(&mut t.col_widths) {
                    if let Some(kept) = was.columns.iter().position(|o| o.field == c.field).and_then(|i| old.col_widths.get(i)) {
                        *w = *kept;
                    }
                }
            }
            (t.style, t.breaks) = (old.style, old.breaks);
            s.doc_mut()?.modify_entity(h, |e| e.kind = EntityKind::Table(t))?;
            let tags = q.with_xdata(&s.doc()?.entity(h).map(|e| e.common.xdata.clone()).unwrap_or_default())?;
            s.doc_mut()?.modify_entity(h, |e| e.common.xdata = tags)?;
        }
        out["handle"] = json!(h.hex());
    } else if p.get("at").is_some_and(|v| !v.is_null()) {
        let at = point_param(p, "at").ok_or_else(|| bad(CMD, "`at` is a point [x, y]"))?;
        let t = table_of(s, &now, &title.unwrap_or_default(), at, height)?;
        let tags = q.with_xdata(&[])?;
        let h = s.add_entity(EntityKind::Table(t))?;
        s.doc_mut()?.modify_entity(h, |e| e.common.xdata = tags)?;
        s.set_selection(vec![h]);
        out["handle"] = json!(h.hex());
    }
    Ok(out)
}

impl Session {
    /// Lay schedule `q` with the mouse: the table follows the pointer until a point is given.
    pub fn start_schedule(&mut self, q: &ScheduleParams, title: &str) -> Result<()> {
        let now = self.doc()?.schedule_rows(q)?;
        let table = table_of(self, &now, title, Vec2::ZERO, None)?;
        let (rows, cols) = (table.cells.len(), table.col_widths.len());
        let machine = PasteTableM { table, xdata: q.with_xdata(&[])?, rows, cols };
        let enabled = crate::find_command(CMD).map_or((|_| Ok(())) as fn(&Session) -> std::result::Result<(), String>, |c| c.enabled);
        self.launch_interactive(CMD, enabled, Box::new(machine))
    }
}

/// After a command: the schedules say what the drawing has now.
pub(crate) fn after_command(s: &mut Session, before: Option<&Arc<Drawing>>) {
    let Ok(st) = s.state_mut() else { return };
    if before.is_none_or(|b| Arc::ptr_eq(b, &st.doc)) {
        return;
    }
    let d = &st.doc;
    let mut placed = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).flat_map(|e| e.iter());
    let any = placed.any(|e| schedule_of(e).is_some());
    drop(placed);
    if any {
        Arc::make_mut(&mut st.doc).refresh_schedules();
    }
}
