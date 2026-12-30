//! The stand of the selected units laid on a roof: its kind, its height and its feet, for the Properties of each.

use cadcraft_doc::{Downhill, Drawing, Handle, STAND_SPACING_MM, StandKind};
use serde_json::{Value, json};

use super::{Action, VARIES, choice, elec_number, handles, lengths, prop_row, read_only, shared};

const CMD: &str = "stand";
const KINDS: [(&str, &str); 3] = [("none", "None"), ("feet", "Frame on feet"), ("pitched", "Frame for a pitched roof")];
const SIDES: [(&str, &str); 4] = [("front", "Front"), ("right", "Right"), ("back", "Back"), ("left", "Left")];

/// The rows, apart from those of the unit: both have a height.
pub(super) fn stand_rows(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], bad: &mut Option<String>) -> Action {
    ui.push_id("stand", |ui| rows(ui, d, sel, bad)).inner
}

/// The rows; nothing when one of the objects takes no stand.
fn rows(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], bad: &mut Option<String>) -> Action {
    let stands = sel.iter().map(|h| d.unit_stand(*h)).collect::<Option<Vec<_>>>()?;
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some((CMD, json!({ "handles": ids, key: value })));
    let kind = shared(&stands.iter().map(|s| s.map(|s| s.kind)).collect::<Vec<_>>());
    prop_row(ui, "Stand", |ui| {
        if let Some(k) = choice(ui, kind.map_or(VARIES, |k| k.map_or("None", StandKind::name)), &KINDS) {
            action = if k == "none" { edit("remove", json!(true)) } else { edit("kind", json!(k)) };
        }
    });
    let Some(all) = stands.into_iter().collect::<Option<Vec<_>>>() else { return action };
    let decks = d.decks();
    let places: Vec<_> = sel.iter().filter_map(|h| d.stand_of(*h, &decks)).collect();
    elec_number(
        ui,
        (CMD, "Height of the stand (mm)", "height", false),
        &ids,
        places.iter().map(|p| Some(p.height_mm.round())).collect(),
        bad,
        &mut action,
    );
    if all.iter().all(|s| s.kind == StandKind::Feet) {
        let spacings = all.iter().map(|s| s.spacing_mm.map(|mm| mm / 1000.0)).collect();
        elec_number(ui, (CMD, "Greatest spacing of feet (m)", "spacing", true), &ids, spacings, bad, &mut action);
        if all.iter().any(|s| s.spacing_mm.is_none()) {
            let length = lengths::with_unit(ui, STAND_SPACING_MM);
            prop_row(ui, "Spacing used", |ui| read_only(ui, &crate::tf!("{length}, to be confirmed", length = length)));
        }
    }
    if all.iter().all(|s| s.kind == StandKind::Pitched) {
        let slopes = all.iter().map(|s| Some((s.slope_deg * 10.0).round() / 10.0)).collect();
        elec_number(ui, (CMD, "Slope of the roof (°)", "slope", false), &ids, slopes, bad, &mut action);
        let side = shared(&all.iter().map(|s| s.downhill).collect::<Vec<_>>());
        prop_row(ui, "Downhill side of the unit", |ui| {
            if let Some(k) = choice(ui, side.map_or(VARIES, Downhill::name), &SIDES) {
                action = edit("downhill", json!(k));
            }
        });
    }
    if let [p] = places.as_slice() {
        prop_row(ui, "Feet", |ui| read_only(ui, &p.feet.len().to_string()));
        if let Some(kg) = p.load_kg {
            prop_row(ui, "Weight on each foot, evenly shared", |ui| read_only(ui, &format!("{kg:.0} kg")));
        }
    }
    action
}
