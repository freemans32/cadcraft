//! The Properties rows of the water side of an indoor unit: how it is fed, and for a fan coil its water, its connections and its flows.

use cadcraft_doc::EquipmentParams;
use egui::Ui;
use serde_json::{Value, json};

use super::objects::{Action, VARIES, choice, elec_number, elec_text, shared};
use super::{prop_row, read_only};

pub(super) fn section(ui: &mut Ui, ids: &[String], items: &[EquipmentParams], bad: &mut Option<String>, action: &mut Action) {
    if !items.iter().all(|e| e.kind.takes_water()) {
        return;
    }
    let edit = |key: &str, v: Value| Some(("equipmentedit", json!({ "handles": ids, key: v })));
    let fed = |e: &EquipmentParams| match e.water {
        None => "Refrigerant",
        Some(c) if c.four_pipes => "Water, 4 pipes",
        Some(_) => "Water, 2 pipes",
    };
    prop_row(ui, "Fed with", |ui| {
        let shown = shared(&items.iter().map(fed).collect::<Vec<_>>()).unwrap_or(VARIES);
        if let Some(k) = choice(ui, shown, &[("0", "Refrigerant"), ("2", "Water, 2 pipes"), ("4", "Water, 4 pipes")]) {
            *action = edit("pipes", json!(k.parse::<u32>().unwrap_or(0)));
        }
    });
    let coils: Vec<_> = items.iter().filter_map(|e| e.water).collect();
    if coils.len() != items.len() {
        return;
    }
    let four = coils.iter().all(|c| c.four_pipes);
    let regime = |t: [f64; 2]| format!("{}/{}", t[0], t[1]);
    for (label, key, texts) in [
        ("Chilled water, flow/return (°C)", "coldWater", coils.iter().map(|c| regime(c.cold_c)).collect::<Vec<_>>()),
        ("Hot water, flow/return (°C)", "hotWater", coils.iter().map(|c| regime(c.hot_c)).collect()),
    ] {
        elec_text(ui, "equipmentedit", label, key, ids, texts, action);
    }
    let cmd = "equipmentedit";
    elec_number(ui, (cmd, "Water connections (DN)", "waterDn", false), ids, coils.iter().map(|c| Some(c.dn_mm)).collect(), bad, action);
    if four {
        elec_number(ui, (cmd, "Hot water connections (DN)", "hotDn", false), ids, coils.iter().map(|c| Some(c.hot_dn_mm)).collect(), bad, action);
    }
    elec_number(ui, (cmd, "Condensate connection (mm)", "drainDn", false), ids, coils.iter().map(|c| Some(c.drain_mm)).collect(), bad, action);
    elec_number(ui, (cmd, "Loss in the coil, cooling (kPa)", "waterLoss", true), ids, coils.iter().map(|c| c.loss_kpa).collect(), bad, action);
    elec_number(ui, (cmd, "Loss in the coil, heating (kPa)", "hotLoss", true), ids, coils.iter().map(|c| c.hot_loss_kpa).collect(), bad, action);
    if let [one] = items {
        let (cold, hot) = one.water_flows_lph();
        for (label, flow) in [("Chilled water flow", cold), ("Hot water flow", hot)] {
            if let Some(q) = flow {
                prop_row(ui, label, |ui| read_only(ui, &format!("{q:.0} l/h")));
            }
        }
    }
}
