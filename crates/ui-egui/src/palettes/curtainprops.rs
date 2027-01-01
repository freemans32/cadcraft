//! Properties of a curtain wall: its sizes, its grid, and what fills each panel, on a small picture of the façade.

use cadcraft_doc::{CurtainFill, CurtainGlazing, CurtainParams, Handle};
use serde_json::json;

use super::objects::{Action, elec_number, elec_text, group, handles};
use super::railprops::{pick_row, tick_row};
use super::trimprops::colour_row;
use super::{edit_field, lengths, prop_row, read_only};

const CMD: &str = "curtainedit";
/// The modules shown one by one.
const MAX_SHOWN: usize = 60;

/// The sizes typed one after the other, mm: "900 1200 1200" or "900; 1200".
fn sizes(text: &str) -> Option<Vec<f64>> {
    text.split([';', ' ', '/']).map(str::trim).filter(|t| !t.is_empty()).map(|t| t.replace(',', ".").parse().ok()).collect()
}

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], c: &CurtainParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);
    let list = |ui: &mut egui::Ui, label: &str, key: &str, now: &[f64], a: &mut Action| {
        prop_row(ui, label, |ui| {
            let now = now.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join("; ");
            let id = ui.scope_id().with(("curtain_list", key, ids));
            if let Some(v) = edit_field(ui, id, now.clone()).filter(|t| t.trim() != now).and_then(|t| sizes(&t)) {
                *a = Some((CMD, json!({ "handles": ids, key: v })));
            }
        });
    };
    group(ui, "Curtain Wall");
    if !ids.is_empty() {
        elec_text(ui, CMD, "Tag", "name", ids, vec![c.name.clone()], a);
    }
    number(ui, ("Height (mm)", "height"), c.height_mm, a);
    number(ui, ("Elevation (m)", "elevation"), c.elevation_mm / 1000.0, a);
    number(ui, ("Frame depth (mm)", "depth"), c.depth_mm, a);
    colour_row(ui, (CMD, "Colour of the frame", "colour"), ids, &c.colour, a);
    pick_row(ui, (CMD, "Glass", "glazing"), ids, c.glazing.label(), CurtainGlazing::ALL, a);
    tick_row(ui, (CMD, "Outside on the other side", "outsideRight"), ids, c.outside_right, a);

    group(ui, "Grid");
    number(ui, ("Widest module (mm)", "panel"), c.panel_mm, a);
    list(ui, "Width of the first modules (mm)", "bays", &c.bays_mm, a);
    let levels = c.levels();
    number(ui, ("Transoms", "transoms"), levels.len() as f64, a);
    list(ui, "Heights of the transoms (mm)", "transoms", &levels, a);
    panels(ui, ids, c, a);

    // Before it is drawn, there is nothing to measure.
    if !ids.is_empty() {
        let n = c.count();
        lengths::shown(ui, "Length (m)", c.length_mm());
        prop_row(ui, "Panels", |ui| read_only(ui, &n.panels.to_string()));
        prop_row(ui, "Area (m²)", |ui| read_only(ui, &format!("{:.2}", n.area_m2)));
        prop_row(ui, "Glazed area (m²)", |ui| read_only(ui, &format!("{:.2}", n.glazed_m2)));
        prop_row(ui, "Solid area (m²)", |ui| read_only(ui, &format!("{:.2}", n.solid_m2)));
    }
    for t in c.warnings() {
        ui.label(egui::RichText::new(format!("⚠ {}", crate::i18n::t(t))).color(ui.visuals().warn_fg_color));
    }
    action
}

/// The sign of a panel in the picture: the colour never says it alone.
fn sign(fill: CurtainFill) -> &'static str {
    match fill {
        CurtainFill::Glazed => "·",
        CurtainFill::Solid => "■",
        CurtainFill::Window => "∆",
        CurtainFill::Door => "Π",
    }
}

/// The façade seen from the front, a button for each panel, the head at the top.
fn panels(ui: &mut egui::Ui, ids: &[String], c: &CurtainParams, a: &mut Action) {
    egui::CollapsingHeader::new(crate::tl!("Panel by panel")).id_salt(("curtain_panels", ids)).default_open(true).show(ui, |ui| {
        let built = c.build();
        let rows = c.levels().len() + 1;
        let bays = c.modules().len();
        ui.label(crate::tl!("· glazed   ■ solid   ∆ opening light   Π door"));
        egui::ScrollArea::horizontal().id_salt(("curtain_scroll", ids)).show(ui, |ui| {
            egui::Grid::new(("curtain_grid", ids)).spacing([2.0, 2.0]).show(ui, |ui| {
                for row in (0..rows).rev() {
                    for bay in 0..bays.min(MAX_SHOWN) {
                        let Some(p) = built.panels.iter().find(|p| (p.bay, p.row) == (bay, row)) else {
                            // The door takes this row too.
                            ui.label("");
                            continue;
                        };
                        let named = crate::tf!("Module {b}, row {r}: {what}", b = bay + 1, r = row + 1, what = crate::i18n::t(p.fill.label()));
                        let shown = ui.menu_button(sign(p.fill), |ui| {
                            for (id, label) in CurtainFill::ALL {
                                if ui.button(crate::i18n::t(label)).clicked() {
                                    *a = Some((CMD, json!({ "handles": ids, "panels": [{ "bay": bay + 1, "row": row + 1, "fill": id }] })));
                                    ui.close();
                                }
                            }
                        });
                        let r = shown.response.on_hover_text(&named);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &named));
                    }
                    ui.end_row();
                }
            });
        });
        if bays > MAX_SHOWN {
            ui.label(crate::tf!("The first {n} modules are shown.", n = MAX_SHOWN));
        }
        ui.horizontal_wrapped(|ui| {
            for (label, row, fill) in [("Foot row solid", 1, "solid"), ("Foot row glazed", 1, "glazed")] {
                if ui.button(crate::i18n::t(label)).clicked() {
                    // The doors stay.
                    let some: Vec<_> = (0..bays).filter(|b| !c.has_door(*b)).map(|b| json!({ "bay": b + 1, "row": row, "fill": fill })).collect();
                    *a = Some((CMD, json!({ "handles": ids, "panels": some })));
                }
            }
        });
    });
}
