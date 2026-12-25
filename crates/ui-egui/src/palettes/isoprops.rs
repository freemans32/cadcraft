//! Properties of an isometric view: the corner it is seen from, what it shows and the height of its texts.

use cadcraft_doc::{Handle, IsoViewParams};
use serde_json::json;

use super::objects::{Action, choice, elec_number, group, handles};
use super::prop_row;

const CMD: &str = "isoviewedit";
const CORNERS: [(&str, &str); 4] = [("0", "First corner"), ("1", "Second corner"), ("2", "Third corner"), ("3", "Fourth corner")];

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], v: &IsoViewParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Isometric View");
    prop_row(ui, "Seen from", |ui| {
        let shown = CORNERS.get(usize::from(v.turn)).map_or("First corner", |c| c.1);
        if let Some(turn) = choice(ui, shown, &CORNERS).and_then(|k| k.parse::<u8>().ok()) {
            action = Some((CMD, json!({ "handles": ids, "turn": turn })));
        }
    });
    prop_row(ui, "Shows", |ui| {
        if let Some(k) =
            choice(ui, if v.whole { "The whole network" } else { "The runs chosen" }, &[("whole", "The whole network"), ("runs", "The runs chosen")])
        {
            action = Some((CMD, json!({ "handles": ids, "whole": k == "whole" })));
        }
    });
    elec_number(ui, (CMD, "Text height (mm)", "labelHeight", false), &ids, vec![Some(v.label_height_mm)], bad, &mut action);
    action
}
