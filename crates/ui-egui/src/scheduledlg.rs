//! The Schedule window (SCHEDULE typed, the Draw menu or the Tools tab): the user chooses what to list, the columns and their order, the
//! filters, the grouping and the totals, sees the rows, then lays the table in the drawing. With a schedule selected, it changes that one.

use cadcraft_doc::{
    DoorKind, EntityKind, EquipmentKind, Frame, Glazing, Handle, OpeningKind, OpeningStyle, ScheduleColumn, ScheduleField, ScheduleFilter,
    ScheduleKind, ScheduleParams, ScheduleRows, ScheduleTest, schedule_of,
};
use egui::RichText;
use serde_json::json;

use crate::CadApp;
use crate::i18n::t;

/// Rows shown in the window.
const SHOWN: usize = 200;
/// Values offered for a filter.
const OFFERED: usize = 60;

/// The window while open.
#[derive(Clone, Debug, Default)]
pub struct ScheduleState {
    pub params: ScheduleParams,
    pub title: String,
    /// The schedule of the drawing that is changed; `None`: a new one.
    pub target: Option<Handle>,
    rows: ScheduleRows,
    /// The settings and the state of the drawing the rows were read from.
    read: Option<(ScheduleParams, u64)>,
    message: Option<String>,
}

fn kind_label(k: ScheduleKind) -> &'static str {
    match k {
        ScheduleKind::Rooms => "Rooms",
        ScheduleKind::Walls => "Walls",
        ScheduleKind::Doors => "Doors",
        ScheduleKind::Windows => "Windows",
        ScheduleKind::Slabs => "Slabs",
        ScheduleKind::Equipment => "Equipment",
        ScheduleKind::AirTerminals => "Air terminals",
        ScheduleKind::Ducts => "Ducts",
        ScheduleKind::Pipes => "Pipes",
        ScheduleKind::Devices => "Electrical devices",
        ScheduleKind::Sanitary => "Sanitary fixtures",
        ScheduleKind::Furniture => "Furniture",
        ScheduleKind::Sheets => "Sheets",
        ScheduleKind::Pieces => "Fabrication pieces",
    }
}

fn test_label(x: ScheduleTest) -> &'static str {
    match x {
        ScheduleTest::Is => "is",
        ScheduleTest::IsNot => "is not",
        ScheduleTest::Contains => "contains",
        ScheduleTest::AtLeast => "at least",
        ScheduleTest::AtMost => "at most",
        ScheduleTest::Empty => "is empty",
        ScheduleTest::Filled => "is filled",
    }
}

fn style_label(s: OpeningStyle) -> &'static str {
    match s {
        OpeningStyle::Standard => "Standard",
        OpeningStyle::Sliding => "Sliding",
        OpeningStyle::Pocket => "Pocket",
        OpeningStyle::Folding => "Folding",
        OpeningStyle::Tilting => "Tilting",
        OpeningStyle::CentreParting => "Centre parting",
        OpeningStyle::Revolving => "Revolving",
        OpeningStyle::Casement => "Casement, one sash",
        OpeningStyle::DoubleCasement => "Casement, two sashes",
        OpeningStyle::Fixed => "Fixed",
        OpeningStyle::Skylight => "Skylight",
        OpeningStyle::SurfaceSliding => "Sliding on the wall",
        OpeningStyle::SwingBoth => "Swinging both ways",
        OpeningStyle::Strip => "Strip curtain",
        OpeningStyle::Roller => "Rolling",
        OpeningStyle::Sectional => "Sectional",
        OpeningStyle::SectionalSide => "Side sectional",
        OpeningStyle::TiltingFlush => "Tilting inside",
    }
}

const PHASES: [(&str, &str); 3] = [("new", "New"), ("existing", "Existing"), ("demolish", "To demolish")];
const AIRS: [(&str, &str); 4] = [("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust")];
const USES: [(&str, &str); 9] = [
    ("office", "Office"),
    ("meeting", "Meeting room"),
    ("workshop", "Workshop"),
    ("toilet", "Toilet"),
    ("shower", "Shower"),
    ("kitchen", "Kitchen"),
    ("bathroom", "Bathroom"),
    ("laundry", "Utility room"),
    ("living", "Main room"),
];

/// How the values of a schedule of `kind` are written in the user's language.
fn words(kind: ScheduleKind) -> Vec<(&'static str, &'static str)> {
    let mut w: Vec<(&'static str, &'static str)> = match kind {
        ScheduleKind::Rooms => USES.to_vec(),
        ScheduleKind::Doors | ScheduleKind::Windows => {
            let kinds = OpeningKind::ALL.iter().zip(["Door", "Double door", "Window", "Bay"]).map(|(k, l)| (k.name(), l));
            let made =
                Frame::ALL.map(Frame::material).into_iter().chain(Glazing::ALL.map(Glazing::describe)).chain(DoorKind::ALL.map(DoorKind::describe));
            kinds.chain(OpeningStyle::ALL.iter().map(|s| (s.name(), style_label(*s)))).chain(made.map(|m| (m, m))).collect()
        }
        ScheduleKind::Slabs => vec![("floor", "Floor slab"), ("roof", "Roof slab"), ("foundation", "Foundation slab")],
        ScheduleKind::Equipment => EquipmentKind::ALL.iter().map(|k| (k.name(), crate::palettes::building::equipment_kind_label(*k))).collect(),
        ScheduleKind::AirTerminals => crate::palettes::objects::TERMINAL_KINDS.iter().copied().chain(AIRS).collect(),
        ScheduleKind::Ducts => AIRS.to_vec(),
        ScheduleKind::Pieces => cadcraft_doc::PieceKind::ALL.iter().map(|k| (k.name(), k.name())).chain(AIRS).collect(),
        ScheduleKind::Pipes => cadcraft_doc::PipeService::ALL
            .iter()
            .map(|s| (s.name(), crate::palettes::objects::pipe_service_label(*s)))
            .chain([("supply", "Supply"), ("return", "Return")])
            .collect(),
        ScheduleKind::Devices => cadcraft_doc::DeviceKind::ALL.iter().map(|k| (k.name(), k.name())).collect(),
        ScheduleKind::Sanitary => {
            cadcraft_doc::SanitaryKind::ALL.iter().map(|k| (k.name(), crate::palettes::plumbing::sanitary_kind_label(*k))).collect()
        }
        ScheduleKind::Walls | ScheduleKind::Furniture | ScheduleKind::Sheets => Vec::new(),
    };
    w.extend(PHASES);
    w.push(("total", "Total"));
    w
}

/// `p` with its headings and its values in the user's language.
fn in_words(p: &ScheduleParams) -> ScheduleParams {
    let mut p = p.clone();
    for c in p.columns.iter_mut().filter(|c| c.heading.trim().is_empty()) {
        c.heading = p.kind.field(&c.field).map_or_else(String::new, |f| t(f.label).to_string());
    }
    p.words = words(p.kind).into_iter().map(|(k, l)| (k.to_string(), t(l).to_string())).filter(|(k, l)| k != l).collect();
    p.french = crate::quantitiesdlg::lang() == "fr";
    p
}

/// Open the window: on the schedule selected, else on a new one.
pub fn open(app: &mut CadApp) {
    let selected = app.session.selection().into_iter().find_map(|h| {
        let e = app.session.doc().ok()?.entity(h)?;
        let EntityKind::Table(table) = &e.kind else { return None };
        Some((h, schedule_of(e)?, table.clone()))
    });
    match selected {
        Some((h, mut params, table)) => {
            let text = |row: usize, col: usize| {
                table.cells.get(row).and_then(|r| r.get(col)).map(|c| cadcraft_doc::plain_mtext(&c.text)).unwrap_or_default()
            };
            // The headings as they are in the table, one left as the program writes it followed in every language.
            for (i, c) in params.columns.iter_mut().enumerate() {
                let now = text(usize::from(table.title), i);
                let usual = params.kind.field(&c.field).is_some_and(|f| now == t(f.label) || now == f.label);
                c.heading = if usual { String::new() } else { now };
            }
            let title = if table.title { text(0, 0) } else { String::new() };
            app.schedule = Some(ScheduleState { params, title, target: Some(h), ..ScheduleState::default() });
        }
        None => {
            let st = app.schedule.get_or_insert_with(|| fresh(ScheduleKind::default()));
            st.target = None;
        }
    }
    app.ui.dialog = Some("schedule".into());
}

/// Open the window on a new list of the sheets of the drawing.
pub fn open_sheets(app: &mut CadApp) {
    app.schedule = Some(ScheduleState { title: crate::tl!("List of sheets").to_string(), ..fresh(ScheduleKind::Sheets) });
    app.ui.dialog = Some("schedule".into());
}

fn fresh(kind: ScheduleKind) -> ScheduleState {
    let mut params = ScheduleParams::new(kind);
    params.group = params.columns.iter().any(|c| c.field == "count");
    params.totals = kind.fields().any(|f| f.sum);
    ScheduleState { params, title: t(kind_label(kind)).to_string(), ..ScheduleState::default() }
}

/// Read the rows again when the settings or the drawing changed.
fn refresh(app: &mut CadApp) {
    let revision = app.session.state().map_or(0, |s| s.revision);
    let Some(st) = app.schedule.as_mut() else { return };
    if st.read.as_ref().is_some_and(|(p, r)| *p == st.params && *r == revision) {
        return;
    }
    st.read = Some((st.params.clone(), revision));
    let Ok(d) = app.session.doc() else { return };
    // The schedule being changed was erased, or undone.
    if st.target.is_some_and(|h| d.entity(h).is_none_or(|e| schedule_of(e).is_none())) {
        st.target = None;
    }
    match d.schedule_rows(&in_words(&st.params)) {
        Ok(rows) => (st.rows, st.message) = (rows, None),
        Err(e) => st.message = Some(crate::i18n::echo(&e.to_string()).into_owned()),
    }
}

/// What a click in the window asks for, done once the window is drawn.
#[derive(Default)]
struct Asked {
    place: bool,
    apply: bool,
    kind: Option<ScheduleKind>,
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    if app.schedule.is_none() {
        open(app);
    }
    refresh(app);
    let start = app.canvas.rect.map_or(egui::pos2(240.0, 110.0), |r| r.min + egui::vec2(20.0, 20.0));
    let mut asked = Asked::default();
    let CadApp { session, schedule, .. } = app;
    let (Some(st), Ok(d)) = (schedule.as_mut(), session.doc()) else { return };
    egui::Window::new(crate::tl!("Schedule"))
        .id(egui::Id::unique("schedule_window"))
        .open(open_flag)
        .collapsible(false)
        .default_pos(start)
        .default_size(egui::vec2(980.0, 600.0))
        .show(ctx, |ui| {
            let height = (ui.available_height() - 44.0).max(200.0);
            ui.horizontal_top(|ui| {
                ui.set_max_height(height);
                ui.vertical(|ui| {
                    ui.set_width(400.0);
                    egui::ScrollArea::vertical().id_salt("schedule_settings").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                        what(ui, st, &mut asked);
                        columns(ui, &mut st.params);
                        filters(ui, &mut st.params, d);
                        order(ui, &mut st.params);
                    });
                });
                ui.separator();
                egui::ScrollArea::both()
                    .id_salt("schedule_rows")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| ui.vertical(|ui| shown(ui, st)));
            });
            ui.separator();
            ui.horizontal(|ui| {
                let ready = st.message.is_none();
                if st.target.is_some() && ui.add_enabled(ready, egui::Button::new(crate::tl!("Apply to the selected table"))).clicked() {
                    asked.apply = true;
                }
                if ui.add_enabled(ready, egui::Button::new(crate::tl!("Place the table"))).clicked() {
                    asked.place = true;
                }
                ui.label(crate::tf!("{n} object(s) listed. The table follows the drawing.", n = st.rows.objects));
            });
        });
    act(app, asked);
}

fn act(app: &mut CadApp, asked: Asked) {
    let Some(st) = app.schedule.as_mut() else { return };
    if let Some(k) = asked.kind.filter(|k| *k != st.params.kind) {
        *st = ScheduleState { target: st.target, ..fresh(k) };
        return;
    }
    let (params, title) = (in_words(&st.params), st.title.trim().to_string());
    if asked.apply {
        let Some(h) = st.target else { return };
        let Ok(mut p) = serde_json::to_value(&params) else { return };
        p["handle"] = json!(h.hex());
        p["title"] = json!(title);
        p["lang"] = json!(crate::quantitiesdlg::lang());
        // What is left out would keep its older value.
        for (key, empty) in [("filters", json!([])), ("sort", json!("")), ("words", json!({}))] {
            if p.get(key).is_none() {
                p[key] = empty;
            }
        }
        if let Err(e) = app.run("schedule", p)
            && let Some(st) = app.schedule.as_mut()
        {
            st.message = Some(e);
        }
    } else if asked.place {
        match app.session.start_schedule(&params, &title) {
            // The window makes way for the drawing: the table is placed there.
            Ok(()) => app.ui.dialog = None,
            Err(e) => st.message = Some(crate::i18n::echo(&e.to_string()).into_owned()),
        }
    }
}

fn what(ui: &mut egui::Ui, st: &mut ScheduleState, asked: &mut Asked) {
    egui::Grid::new("schedule_what").num_columns(2).show(ui, |ui| {
        let label = ui.label(crate::tl!("Objects"));
        egui::ComboBox::from_id_salt("schedule_kind")
            .selected_text(t(kind_label(st.params.kind)))
            .width(230.0)
            .height(400.0)
            .show_ui(ui, |ui| {
                for k in ScheduleKind::ALL {
                    if ui.selectable_label(k == st.params.kind, t(kind_label(k))).clicked() {
                        asked.kind = Some(k);
                    }
                }
            })
            .response
            .labelled_by(label.id);
        ui.end_row();
        let label = ui.label(crate::tl!("Title"));
        ui.add(egui::TextEdit::singleline(&mut st.title).desired_width(230.0).char_limit(80)).labelled_by(label.id);
        ui.end_row();
    });
}

/// The columns chosen, in their order, each with its heading.
fn columns(ui: &mut egui::Ui, p: &mut ScheduleParams) {
    ui.add_space(6.0);
    ui.label(RichText::new(crate::tl!("Columns of the table")).strong());
    let last = p.columns.len().saturating_sub(1);
    let kind = p.kind;
    let (mut moved, mut gone) = (None, None);
    for (i, c) in p.columns.iter_mut().enumerate() {
        ui.push_id(("schedule_column", i), |ui| {
            ui.horizontal(|ui| {
                let usual = kind.field(&c.field).map_or("", |f| t(f.label));
                if ui.add_enabled(i > 0, egui::Button::new("⏶")).on_hover_text(crate::tl!("Before")).clicked() {
                    moved = Some((i, i - 1));
                }
                if ui.add_enabled(i < last, egui::Button::new("⏷")).on_hover_text(crate::tl!("After")).clicked() {
                    moved = Some((i, i + 1));
                }
                ui.add(egui::TextEdit::singleline(&mut c.heading).hint_text(usual).desired_width(230.0).char_limit(80))
                    .on_hover_text(crate::tf!("Heading of the column {name}", name = usual));
                if ui.add_enabled(last > 0, egui::Button::new("✕")).on_hover_text(crate::tl!("Remove the column")).clicked() {
                    gone = Some(i);
                }
            });
        });
    }
    if let Some((a, b)) = moved {
        p.columns.swap(a, b);
    } else if let Some(i) = gone {
        p.columns.remove(i);
    }
    let free: Vec<ScheduleField> = p.kind.fields().filter(|f| !p.columns.iter().any(|c| c.field == f.id)).collect();
    if !free.is_empty() {
        egui::ComboBox::from_id_salt("schedule_add_column").selected_text(crate::tl!("Add a column")).width(230.0).height(400.0).show_ui(ui, |ui| {
            for f in free {
                if ui.selectable_label(false, t(f.label)).clicked() {
                    p.columns.push(ScheduleColumn { field: f.id.to_string(), heading: String::new() });
                }
            }
        });
    }
}

/// A combo of the fields of `kind`; "" is `none` when that is given.
fn field_combo(ui: &mut egui::Ui, salt: &str, kind: ScheduleKind, field: &mut String, none: Option<&str>) -> egui::Response {
    let now = kind.field(field).map(|f| t(f.label)).or(none).unwrap_or("");
    egui::ComboBox::from_id_salt(salt)
        .selected_text(now)
        .width(130.0)
        .height(400.0)
        .truncate()
        .show_ui(ui, |ui| {
            if let Some(n) = none {
                ui.selectable_value(field, String::new(), n);
            }
            for f in kind.fields() {
                ui.selectable_value(field, f.id.to_string(), t(f.label));
            }
        })
        .response
}

fn filters(ui: &mut egui::Ui, p: &mut ScheduleParams, d: &cadcraft_doc::Drawing) {
    ui.add_space(6.0);
    ui.label(RichText::new(crate::tl!("Filters")).strong());
    let mut gone = None;
    let kind = p.kind;
    for (i, f) in p.filters.iter_mut().enumerate() {
        ui.push_id(("schedule_filter", i), |ui| {
            ui.horizontal(|ui| {
                field_combo(ui, "field", kind, &mut f.field, None).on_hover_text(crate::tl!("The column the filter reads"));
                egui::ComboBox::from_id_salt("test").selected_text(t(test_label(f.test))).width(80.0).show_ui(ui, |ui| {
                    for x in ScheduleTest::ALL {
                        ui.selectable_value(&mut f.test, x, t(test_label(x)));
                    }
                });
                if f.test.takes_value() {
                    ui.add(egui::TextEdit::singleline(&mut f.value).desired_width(80.0).char_limit(80))
                        .on_hover_text(crate::tl!("The value compared"));
                    ui.menu_button("…", |ui| {
                        for v in values(d, kind, &f.field) {
                            if ui.button(&v).clicked() {
                                f.value = v;
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text(crate::tl!("The values the drawing has"));
                }
                if ui.button("✕").on_hover_text(crate::tl!("Remove the filter")).clicked() {
                    gone = Some(i);
                }
            });
        });
    }
    if let Some(i) = gone {
        p.filters.remove(i);
    }
    if ui.button(crate::tl!("Add a filter")).clicked() {
        let field = p.columns.first().map_or_else(|| "level".to_string(), |c| c.field.clone());
        p.filters.push(ScheduleFilter { field, test: ScheduleTest::Filled, value: String::new() });
    }
}

/// What the objects of `kind` have in `field`, once each.
fn values(d: &cadcraft_doc::Drawing, kind: ScheduleKind, field: &str) -> Vec<String> {
    let one =
        ScheduleParams { kind, columns: vec![ScheduleColumn { field: field.to_string(), heading: String::new() }], ..ScheduleParams::default() };
    let mut v: Vec<String> =
        d.schedule_rows(&in_words(&one)).map(|r| r.rows.into_iter().flatten().filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    v.dedup();
    v.truncate(OFFERED);
    v
}

fn order(ui: &mut egui::Ui, p: &mut ScheduleParams) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let label = ui.label(crate::tl!("Sorted by"));
        field_combo(ui, "schedule_sort", p.kind, &mut p.sort, Some(crate::tl!("The columns, from the first"))).labelled_by(label.id);
    });
    ui.checkbox(&mut p.group, crate::tl!("One row for those that say the same, their amounts added"));
    ui.checkbox(&mut p.totals, crate::tl!("A last row with the totals"));
}

fn shown(ui: &mut egui::Ui, st: &ScheduleState) {
    if let Some(m) = &st.message {
        ui.label(m);
        return;
    }
    if st.rows.objects == 0 {
        ui.label(crate::tl!("No object of the drawing passes. Draw some, or change the objects or the filters."));
        return;
    }
    egui::Grid::new("schedule_preview").striped(true).num_columns(st.rows.headings.len()).show(ui, |ui| {
        for h in &st.rows.headings {
            ui.strong(h);
        }
        ui.end_row();
        for row in st.rows.rows.iter().take(SHOWN) {
            for cell in row {
                ui.label(cell);
            }
            ui.end_row();
        }
    });
    if st.rows.rows.len() > SHOWN {
        ui.label(crate::tf!("The first {n} are shown.", n = SHOWN));
    }
    if st.rows.left_out > 0 {
        ui.label(crate::tf!("{n} row(s) do not fit in a table and are left out: add a filter or group the rows.", n = st.rows.left_out));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::{Input, Session};

    #[test]
    fn a_schedule_is_placed_by_a_click_then_changed_when_selected() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        for x in [0.0, 3000.0] {
            app.run("equipmentadd", json!({"at": [x, 0], "kind": "cassette", "capacityKw": 2.5})).unwrap();
        }
        open(&mut app);
        act(&mut app, Asked { kind: Some(ScheduleKind::Equipment), ..Asked::default() });
        act(&mut app, Asked { place: true, ..Asked::default() });
        app.session.input(Input::Point(cadcraft_geom::Vec2::new(0.0, -3000.0))).unwrap();
        let laid = |app: &CadApp| app.session.doc().unwrap().model.iter().find_map(|e| Some((e.handle, schedule_of(e)?))).unwrap();
        let (h, _) = laid(&app);
        // The table laid is selected: the window opens on it.
        open(&mut app);
        let st = app.schedule.as_mut().unwrap();
        assert_eq!((st.target, st.params.kind), (Some(h), ScheduleKind::Equipment));
        st.params.columns.truncate(1);
        act(&mut app, Asked { apply: true, ..Asked::default() });
        assert_eq!(laid(&app).1.columns.len(), 1);
    }
}
