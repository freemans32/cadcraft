//! Properties of a row of rail supports: how it is held, its sizes, its rail and what it carries.

use cadcraft_doc::{Handle, RackBracket, RackMount, RackParams, RailSize};
use serde_json::{Value, json};

use super::objects::{Action, choice, elec_number, elec_text, group, handles};
use super::railprops::{pick_row, tick_row};
use super::{lengths, prop_row, read_only};

const CMD: &str = "railsupportedit";
/// The rails to choose from: the lightest that is enough, or one of them.
pub(super) const RAILS: [(&str, &str); 6] = [
    ("auto", "Automatic"),
    ("41x21x1.5", "41x21x1.5"),
    ("41x21x2", "41x21x2"),
    ("41x41x2", "41x41x2"),
    ("41x41x2.5", "41x41x2.5"),
    ("41x62x2.5", "41x62x2.5"),
];
const RODS: &[(&str, &str)] = &[("8", "M8"), ("10", "M10"), ("12", "M12")];

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], r: &RackParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);
    group(ui, "Rail Support");
    if !ids.is_empty() {
        elec_text(ui, CMD, "Tag", "name", ids, vec![r.name.clone()], a);
    }
    pick_row(ui, (CMD, "Held by", "mount"), ids, r.mount.label(), RackMount::ALL, a);
    number(ui, ("Span of the rail (mm)", "span"), r.span_mm, a);
    number(ui, ("Levels", "levels"), f64::from(r.levels), a);
    let height = match r.mount {
        RackMount::Floor => "Height of the highest rail (mm)",
        RackMount::Wall => "Height shared by the levels (mm)",
        RackMount::Rods | RackMount::Rails => "From the lowest rail to the ceiling (mm)",
    };
    number(ui, (height, "height"), r.height_mm, a);
    let foot = if r.mount == RackMount::Floor { "Elevation of the foot (m)" } else { "Top of the lowest rail (m)" };
    number(ui, (foot, "elevation"), r.elevation_mm / 1000.0, a);
    if !ids.is_empty() {
        number(ui, ("Supports in the row", "count"), f64::from(r.count), a);
    }
    number(ui, ("Distance between two (mm)", "spacing"), r.spacing_mm, a);

    group(ui, "Rail");
    prop_row(ui, "Rail", |ui| {
        if let Some(k) = choice(ui, r.rail.size.map_or("Automatic", RailSize::label), &RAILS) {
            *a = Some((CMD, json!({ "handles": ids, "rail": k })));
        }
    });
    tick_row(ui, (CMD, "Two rails back to back", "double"), ids, r.rail.double, a);
    if !r.rail.double {
        tick_row(ui, (CMD, "Slot on the underside", "slotDown"), ids, r.slot_down, a);
    }
    tick_row(ui, (CMD, "End caps", "caps"), ids, r.caps, a);
    match r.mount {
        RackMount::Rods => prop_row(ui, "Threaded rods", |ui| {
            if let Some(k) = choice(ui, &format!("M{}", r.rod_mm), RODS) {
                *a = Some((CMD, json!({ "handles": ids, "rod": k.parse::<f64>().unwrap_or(10.0) })));
            }
        }),
        RackMount::Rails | RackMount::Floor => {
            pick_row(ui, (CMD, "Corner brackets", "bracket"), ids, r.bracket.label(), RackBracket::ALL, a);
        }
        RackMount::Wall => {
            tick_row(ui, (CMD, "Strut under each arm", "strut"), ids, r.strut, a);
            tick_row(ui, (CMD, "Wall on the other side", "otherSide"), ids, r.flip, a);
        }
    }

    group(ui, "Load");
    let used = r.used();
    number(ui, ("Load of a level (kg)", "load"), r.load_kg.round(), a);
    let from = if r.load_read { "Read from the runs on it" } else { "Typed" };
    prop_row(ui, "Load given by", |ui| read_only(ui, crate::i18n::t(from)));
    if ui.button(crate::tl!("Read the load from the runs again")).clicked() {
        *a = Some((CMD, json!({ "handles": ids, "load": Value::Null })));
    }
    prop_row(ui, "Rail used", |ui| read_only(ui, &used.text()));
    prop_row(ui, "Carries at most, per level (kg)", |ui| read_only(ui, &format!("{:.0}", used.carries_kg)));
    if used.carries_kg > 0.0 {
        prop_row(ui, "Share of it used (%)", |ui| read_only(ui, &format!("{:.0}", 100.0 * r.load_kg / used.carries_kg)));
    }
    if r.count > 1 && !ids.is_empty() {
        lengths::shown(ui, "Length of the row (m)", r.length_mm());
    }
    for t in r.warnings() {
        ui.label(egui::RichText::new(format!("⚠ {}", crate::i18n::t(t))).color(ui.visuals().warn_fg_color));
    }
    action
}
