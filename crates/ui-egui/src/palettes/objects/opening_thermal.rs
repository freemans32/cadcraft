//! What a window or a door says of itself to the heating and cooling loads, for its Properties: the frame, the glass, the kind of door and the U of
//! its maker.

use cadcraft_doc::{DoorKind, Drawing, Frame, Glazing, OpeningKind, OpeningParams};
use serde_json::{Value, json};

use super::{Action, VARIES, choice, prop_row, read_only, shared};
use crate::palettes::{edit_field, number};

/// What a window that says nothing of itself follows.
const GENERAL: &str = "As the heating load has it";

pub(crate) fn glazing_label(g: Glazing) -> &'static str {
    match g {
        Glazing::Single => "Single",
        Glazing::DoubleOld => "Double 4/6/4",
        Glazing::DoubleLowE => "Double 4/16/4 low-e",
        Glazing::DoubleArgon => "Double 4/16/4 argon low-e",
        Glazing::TripleArgon => "Triple argon low-e",
    }
}

/// One choice among `all`, or the general one.
fn row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    now: Vec<Option<T>>,
    all: &[T],
    words: fn(T) -> (&'static str, &'static str),
) -> Option<Value> {
    let items: Vec<(&str, &str)> = std::iter::once(("none", GENERAL)).chain(all.iter().map(|x| words(*x))).collect();
    let shown = shared(&now).map_or(VARIES, |x| x.map_or(GENERAL, |x| words(x).1));
    let mut picked = None;
    prop_row(ui, label, |ui| picked = choice(ui, shown, &items));
    picked.map(|k| if k == "none" { Value::Null } else { json!(k) })
}

pub(super) fn thermal_rows(ui: &mut egui::Ui, d: &Drawing, ids: &[String], openings: &[OpeningParams], bad: &mut Option<String>) -> Action {
    let windows = openings.iter().all(|o| o.kind == OpeningKind::Window);
    let doors = openings.iter().all(OpeningParams::is_door);
    if !windows && !doors {
        return None;
    }
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("openingedit", json!({ "handles": ids, key: value })));
    if doors && let Some(v) = row(ui, "Kind of door", openings.iter().map(|o| o.thermal.door).collect(), &DoorKind::ALL, |k| (k.key(), k.describe()))
    {
        action = edit("doorKind", v);
    }
    let s = &d.heat_load;
    let c = s.coefficients();
    let heat: Vec<_> = openings.iter().map(|o| s.opening_heat(&c, o)).collect();
    if heat.iter().all(|h| h.glazed) {
        if let Some(v) = row(ui, "Frame", openings.iter().map(|o| o.thermal.frame).collect(), &Frame::ALL, |f| (f.key(), f.material())) {
            action = edit("frame", v);
        }
        if let Some(v) = row(ui, "Glazing", openings.iter().map(|o| o.thermal.glazing).collect(), &Glazing::ALL, |g| (g.key(), glazing_label(g))) {
            action = edit("glazing", v);
        }
    }
    let typed = shared(&openings.iter().map(|o| o.thermal.u.map_or(String::new(), |u| u.to_string())).collect::<Vec<_>>());
    prop_row(ui, if doors { "Ud of the maker (W/(m².K))" } else { "Uw of the maker (W/(m².K))" }, |ui| {
        let id = ui.scope_id().with(("opening_u", ids));
        match edit_field(ui, id, typed.unwrap_or_else(|| VARIES.into())) {
            Some(t) if t.trim().is_empty() => action = edit("u", Value::Null),
            t => {
                if let Some(v) = number(t, bad) {
                    action = edit("u", json!(v));
                }
            }
        }
    });
    let used = shared(&heat.iter().map(|h| format!("{:.2}", h.u)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "U counted (W/(m².K))", |ui| read_only(ui, &used));
    action
}
