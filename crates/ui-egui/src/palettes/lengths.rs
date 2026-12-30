//! The lengths of the palettes: all shown and typed in the plan's unit, whatever the unit their command takes.
//!
//! A row is named by its English label, whose "(mm)" or "(m)" is the unit of the command; the label shown says the plan's.

use cadcraft_doc::{Drawing, HvacUnits};
use serde_json::{Value, json};

use super::objects::Action;
use super::{edit_field, number, read_only};

/// Sizes that name a product: they stay in millimetres on every plan.
const DESIGNATIONS: [&str; 9] = [
    "Condensate connection (mm)",
    "Drain diameter (mm)",
    "Duct connection (mm)",
    "Insulation (mm)",
    "Insulation thickness (mm)",
    "Leaf thickness (mm)",
    "Nominal diameter (mm)",
    "Tube diameter (mm)",
    "Tube wall (mm)",
];

fn id() -> egui::Id {
    egui::Id::unique("palette_plan_units")
}

/// Gives the rows drawn after it the unit of the plan `d`.
pub(super) fn follow(ui: &egui::Ui, d: &Drawing) {
    ui.data_mut(|m| m.insert_temp(id(), HvacUnits::of(d)));
}

fn units(ui: &egui::Ui) -> HvacUnits {
    ui.data(|m| m.get_temp(id())).unwrap_or_default()
}

/// The unit in the label of a length of the plan, and its millimetres; `None` for another number.
fn stored(label: &str) -> Option<(&'static str, f64)> {
    if DESIGNATIONS.contains(&label) {
        return None;
    }
    [("(mm)", 1.0), ("(m)", 1000.0)].into_iter().find(|(u, _)| label.contains(u))
}

/// The translated label, with the plan's unit.
pub(super) fn label(ui: &egui::Ui, english: &str) -> String {
    let said = crate::i18n::t(english);
    let Some((unit, _)) = stored(english) else { return said.to_string() };
    // A translation that writes the unit in its own way cannot be changed: the English one can.
    let said = if said.contains(unit) { said } else { english };
    said.replace(unit, &format!("({})", units(ui).short_name()))
}

/// The value of a row, as its field shows it.
pub(super) fn text(ui: &egui::Ui, english: &str, v: f64) -> String {
    stored(english).map_or_else(|| ((v * 1e6).round() / 1e6).to_string(), |(_, mm)| units(ui).length_text(v * mm))
}

/// The value typed in a row's field, in the unit of its command.
pub(super) fn read(ui: &egui::Ui, english: &str, typed: Option<String>, bad: &mut Option<String>) -> Option<f64> {
    let Some((_, mm)) = stored(english) else { return number(typed, bad) };
    let typed = typed?;
    let units = units(ui);
    let v = units.read_length(&typed).or_else(|| number(Some(typed), bad).map(|v| v * units.mm_per_unit));
    v.map(|v| v / mm)
}

/// A length of `mm` millimetres with the plan's unit, to the millimetre.
pub(super) fn with_unit(ui: &egui::Ui, mm: f64) -> String {
    let u = units(ui);
    format!("{} {}", u.length_text(mm.round()), u.short_name())
}

/// Two lengths with the plan's unit once, `between` them.
pub(super) fn pair(ui: &egui::Ui, between: &str, a: f64, b: f64) -> String {
    format!("{}{between}{}", units(ui).length_text(a.round()), with_unit(ui, b))
}

/// A row that only shows a length worked out, to the millimetre.
pub(super) fn shown(ui: &mut egui::Ui, english: &str, mm: f64) {
    let (label, text) = (label(ui, english), units(ui).length_text(mm.round()));
    super::data_row(ui, &label, |ui| read_only(ui, &text));
}

/// A row for two sides typed together, "1100x1400".
pub(super) fn sides_row(
    ui: &mut egui::Ui,
    (cmd, english, key): (&'static str, &str, &str),
    ids: &[String],
    (a, b): (f64, f64),
    bad: &mut Option<String>,
    action: &mut Action,
) {
    let u = units(ui);
    let now = format!("{}x{}", u.length_text(a), u.length_text(b));
    super::data_row(ui, &label(ui, english), |ui| {
        let Some(t) = edit_field(ui, ui.scope_id().with((key, ids)), now) else { return };
        match t.to_lowercase().replace('×', "x").split_once('x').and_then(|(a, b)| Some((u.read_length(a)?, u.read_length(b)?))) {
            Some((a, b)) => *action = Some((cmd, json!({ "handles": ids, key: format!("{a}x{b}") }))),
            None => *bad = Some(t),
        }
    });
}

/// A 0 typed in row `key` clears it, as an empty field does.
pub(super) fn zero_clears(action: &mut Action, key: &str) {
    if let Some(v) = action.as_mut().and_then(|(_, p)| p.get_mut(key))
        && v.as_f64() == Some(0.0)
    {
        *v = Value::Null;
    }
}
