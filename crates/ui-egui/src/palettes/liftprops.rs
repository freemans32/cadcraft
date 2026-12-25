//! Properties of a lift: its load, car, doors and shaft, how high it goes, and whether a wheelchair gets in.

use cadcraft_doc::{ElevatorParams, Handle, LiftDoor};
use serde_json::json;

use super::objects::{Action, choice, elec_number, elec_text, group, handles};
use super::{prop_row, read_only};

const CMD: &str = "elevatoredit";

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], l: &ElevatorParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Lift");
    elec_text(ui, CMD, "Tag", "name", &ids, vec![l.name.clone()], &mut action);
    let size = |w: f64, d: f64| vec![format!("{w:.0}x{d:.0}")];
    elec_number(ui, (CMD, "Load (kg)", "load", false), &ids, vec![Some(l.load_kg)], bad, &mut action);
    prop_row(ui, "Persons", |ui| read_only(ui, &l.persons().to_string()));
    elec_text(ui, CMD, "Car, width x depth (mm)", "car", &ids, size(l.car_width_mm, l.car_depth_mm), &mut action);
    elec_number(ui, (CMD, "Car height (mm)", "carHeight", false), &ids, vec![Some(l.car_height_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Door width (mm)", "door", false), &ids, vec![Some(l.door_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Door height (mm)", "doorHeight", false), &ids, vec![Some(l.door_height_mm)], bad, &mut action);
    prop_row(ui, "Door opening", |ui| {
        let items = [(LiftDoor::Side.name(), "To one side"), (LiftDoor::Centre.name(), "From the middle")];
        let shown = if l.door == LiftDoor::Side { "To one side" } else { "From the middle" };
        if let Some(k) = choice(ui, shown, &items) {
            action = Some((CMD, json!({ "handles": ids, "doorType": k })));
        }
    });
    prop_row(ui, "Doors at both ends", |ui| {
        let mut on = l.through;
        if ui.checkbox(&mut on, "").changed() {
            action = Some((CMD, json!({ "handles": ids, "through": on })));
        }
    });
    prop_row(ui, "Counterweight, going in", |ui| {
        if let Some(k) =
            choice(ui, if l.weight_right { "On the right" } else { "On the left" }, &[("left", "On the left"), ("right", "On the right")])
        {
            action = Some((CMD, json!({ "handles": ids, "counterweight": k })));
        }
    });
    elec_text(ui, CMD, "Shaft, width x depth (mm)", "shaft", &ids, size(l.shaft_width_mm, l.shaft_depth_mm), &mut action);
    for (label, key, v) in [
        ("Pit (mm)", "pit", l.pit_mm),
        ("Headroom (mm)", "headroom", l.headroom_mm),
        ("Lowest floor (m)", "elevation", l.elevation_mm / 1000.0),
        ("Travel (m)", "travel", l.travel_mm / 1000.0),
        ("Floors served", "stops", l.stops as f64),
    ] {
        elec_number(ui, (CMD, label, key, true), &ids, vec![Some(v)], bad, &mut action);
    }
    let (low, high) = l.shaft_span_mm();
    prop_row(ui, "Shaft height (m)", |ui| read_only(ui, &format!("{:.2}", (high - low) / 1000.0)));
    prop_row(ui, "Wheelchair (to be confirmed)", |ui| read_only(ui, if l.wheelchair() { "OK" } else { "!" }));
    action
}
