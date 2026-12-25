//! The sprinklers of the Electricity tab: the hazard and the distances they keep, then the rows that place and check them.

use cadcraft_doc::{FireHazard, SprinklerRule};
use serde_json::json;

use super::building::{open_id, row_tip};
use crate::CadApp;

/// Under the pictures of the rows.
const INDENT: f32 = 12.0;

fn hazard_label(h: FireHazard) -> &'static str {
    match h {
        FireHazard::Light => "Light hazard",
        FireHazard::Ordinary => "Ordinary hazard",
        FireHazard::High => "High hazard",
    }
}

fn distance(ui: &mut egui::Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, unit: &str) {
    ui.horizontal(|ui| {
        ui.add_space(INDENT);
        let label = ui.label(crate::i18n::t(label));
        ui.add(egui::DragValue::new(value).range(range).speed(0.1).max_decimals(2).suffix(format!(" {unit}"))).labelled_by(label.id);
    });
}

fn settings(ui: &mut egui::Ui, rule: &mut SprinklerRule) {
    let tip = crate::i18n::t("The usual distances of each hazard, to confirm with NF EN 12845. Change them below if yours differ.");
    let shown = crate::i18n::t(hazard_label(rule.hazard)).to_string();
    let combo = ui.horizontal(|ui| {
        ui.add_space(INDENT);
        let name = ui.label(crate::i18n::t("Hazard"));
        let combo = egui::ComboBox::from_id_salt("sprinkler-hazard").selected_text(shown).show_ui(ui, |ui| {
            for h in FireHazard::ALL {
                if ui.selectable_label(h == rule.hazard, crate::i18n::t(hazard_label(h))).clicked() {
                    *rule = SprinklerRule::of(h);
                }
            }
        });
        combo.response.labelled_by(name.id)
    });
    combo.inner.on_hover_text(tip);
    distance(ui, "Area, at most", &mut rule.area_m2, 1.0..=50.0, "m²");
    distance(ui, "Spacing, at most", &mut rule.spacing_m, 1.0..=10.0, "m");
    let most = rule.spacing_m;
    distance(ui, "Spacing, at least", &mut rule.least_m, 0.0..=most, "m");
}

/// The settings and the rows; the command clicked.
pub(super) fn rows(ui: &mut egui::Ui, rule: &mut SprinklerRule) -> Option<&'static str> {
    if ui.data(|d| d.get_temp(open_id())).unwrap_or(true) {
        settings(ui, rule);
    }
    let help = Some("Sprinklers");
    if row_tip(
        ui,
        crate::i18n::t("Place Sprinklers"),
        crate::i18n::t(
            "Puts sprinklers in the rooms selected, or in all of them, the fewest that keep the distances. A room that has some is left as it is.",
        ),
        help,
        false,
        |p, r| super::electricity::paint_device(p, r, cadcraft_doc::DeviceKind::Sprinkler),
    ) {
        return Some("sprinklers");
    }
    let check = crate::i18n::t("Says which rooms have no sprinkler, too few, or sprinklers too far apart or too close.");
    row_tip(ui, crate::i18n::t("Check Sprinklers"), check, help, false, super::electricity::paint_check).then_some("sprinklercheck")
}

/// Runs `command` on the rooms selected, or on all of them.
pub(super) fn run(app: &mut CadApp, command: &str) {
    let selected = app.session.selection();
    let rooms: Vec<String> = match app.session.doc() {
        Ok(d) => selected.into_iter().filter(|h| d.space_outline(*h).is_some()).map(|h| h.hex()).collect(),
        Err(_) => Vec::new(),
    };
    // It says by itself what it did.
    if let Err(e) = app.run(command, if rooms.is_empty() { json!({}) } else { json!({ "rooms": rooms }) }) {
        app.session.echo(e);
    }
}
