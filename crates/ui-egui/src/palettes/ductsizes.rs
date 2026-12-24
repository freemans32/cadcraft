//! What the ducts are sized with, under the button that sizes them: the smallest diameter of the building, the largest velocities, the loss per metre.

use cadcraft_doc::{DWELLING_MIN_DUCT_MM, DuctSizing, TERTIARY_MIN_DUCT_MM};
use serde_json::{Value, json};

use super::{edit_field, number};

/// How far the rows are from the edge of the palette, px.
const INDENT: f32 = 12.0;

const TERTIARY: &str = "Workplace (Ø125 at the least)";
const DWELLING: &str = "Dwelling (Ø80 at the least)";

/// What the closed list shows: it is narrow.
fn label(min_mm: f64) -> &'static str {
    match min_mm {
        v if v == TERTIARY_MIN_DUCT_MM => "Workplace (Ø125)",
        v if v == DWELLING_MIN_DUCT_MM => "Dwelling (Ø80)",
        _ => "Another diameter",
    }
}

/// The rows; the limit changed, as DUCTSIZE takes it.
pub(super) fn choices(ui: &mut egui::Ui, now: &DuctSizing) -> Option<Value> {
    let mut out = None;
    let l = ui.horizontal(|ui| {
        ui.add_space(INDENT);
        ui.label(crate::i18n::t("Ducts of"))
    });
    ui.horizontal(|ui| {
        ui.add_space(INDENT);
        let shown = crate::i18n::t(label(now.min_diameter_mm));
        let width = (ui.available_width() - INDENT).clamp(80.0, 230.0);
        let menu = egui::ComboBox::from_id_salt("duct_building").width(width).truncate().selected_text(shown).show_ui(ui, |ui| {
            for (mm, name) in [(TERTIARY_MIN_DUCT_MM, TERTIARY), (DWELLING_MIN_DUCT_MM, DWELLING)] {
                if ui.selectable_label(now.min_diameter_mm == mm, crate::i18n::t(name)).clicked() {
                    out = Some(json!({ "minDiameter": mm }));
                }
            }
        });
        menu.response.labelled_by(l.inner.id);
    });
    egui::CollapsingHeader::new(crate::i18n::t("Limits")).id_salt("duct_limits").show(ui, |ui| {
        for (key, name, v) in [
            ("minDiameter", "Smallest diameter (mm)", now.min_diameter_mm),
            ("maxVelocityMain", "Main duct (m/s at the most)", now.max_velocity_main),
            ("maxVelocityBranch", "Branch (m/s at the most)", now.max_velocity_branch),
            ("maxVelocityConnection", "Last run to a terminal (m/s at the most)", now.max_velocity_connection),
            ("maxGradient", "Pressure loss (Pa/m at the most)", now.max_gradient_pa_m),
        ] {
            ui.add(egui::Label::new(crate::i18n::t(name)).wrap());
            ui.allocate_ui(egui::vec2(90.0, 22.0), |ui| {
                let id = ui.scope_id().with(("duct_limit", key));
                if let Some(v) = number(edit_field(ui, id, format!("{v}")), &mut None).filter(|v| *v > 0.0) {
                    out = Some(json!({ key: v }));
                }
            });
        }
    });
    out
}
