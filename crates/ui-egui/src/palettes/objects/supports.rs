//! The supports of the selected ducts, pipes or cable trays: their kind and their spacing, for the Properties of each.

use cadcraft_doc::{HeldRun, RunSupports, SupportKind};
use serde_json::{Value, json};

use super::{Action, VARIES, choice, elec_number, lengths, prop_row, read_only, shared};

const CMD: &str = "supports";
const KINDS: [(&str, &str); 5] =
    [("none", "None"), ("trapeze", "Trapeze hanger"), ("clamp", "Pipe clamp on a rod"), ("bracket", "Wall bracket"), ("feet", "H frame on two feet")];

/// The rows, for runs of one sort (`run`) with the supports they have.
pub(super) fn support_rows(
    ui: &mut egui::Ui,
    run: HeldRun,
    ids: &[String],
    runs: Vec<Option<RunSupports>>,
    bad: &mut Option<String>,
    action: &mut Action,
) {
    let edit = |key: &str, value: Value| Some((CMD, json!({ "handles": ids, key: value })));
    let kind = shared(&runs.iter().map(|s| s.map(|s| s.kind)).collect::<Vec<_>>());
    prop_row(ui, "Supports", |ui| {
        if let Some(k) = choice(ui, kind.map_or(VARIES, |k| k.map_or("None", SupportKind::name)), &KINDS) {
            *action = if k == "none" { edit("remove", json!(true)) } else { edit("kind", json!(k)) };
        }
    });
    // The spacing of the supports there are.
    let Some(all) = runs.into_iter().collect::<Option<Vec<_>>>().filter(|a| !a.is_empty()) else { return };
    elec_number(
        ui,
        (CMD, "Greatest spacing of supports (m)", "spacing", true),
        ids,
        all.iter().map(|s| s.spacing_mm.map(|mm| mm / 1000.0)).collect(),
        bad,
        action,
    );
    if all.iter().any(|s| s.spacing_mm.is_none()) {
        let length = lengths::with_unit(ui, run.starting_spacing_mm());
        prop_row(ui, "Spacing used", |ui| read_only(ui, &crate::tf!("{length}, to be confirmed", length = length)));
    }
    if all.iter().any(|s| s.kind != SupportKind::Clamp) {
        let rail = shared(&all.iter().map(|s| s.rail).collect::<Vec<_>>());
        let shown = rail.map_or(VARIES, |r| r.map_or("Not said", |r| r.size.map_or("Automatic", cadcraft_doc::RailSize::label)));
        prop_row(ui, "Rail", |ui| {
            const NONE: (&str, &str) = ("none", "Not said");
            let [a, b, c, d, e, f] = super::super::rackprops::RAILS;
            if let Some(k) = choice(ui, shown, &[NONE, a, b, c, d, e, f]) {
                *action = edit("rail", json!(k));
            }
        });
        if all.iter().any(|s| s.rail.is_some()) {
            prop_row(ui, "Two rails back to back", |ui| {
                let mut on = all.iter().all(|s| s.rail.is_some_and(|r| r.double));
                if ui.checkbox(&mut on, "").changed() {
                    *action = edit("double", json!(on));
                }
            });
        }
    }
    if all.iter().any(|s| s.kind == SupportKind::Bracket) {
        prop_row(ui, "Bracket on the other side", |ui| {
            let mut on = all.iter().all(|s| s.flip);
            if ui.checkbox(&mut on, "").changed() {
                *action = edit("otherSide", json!(on));
            }
        });
    }
}
