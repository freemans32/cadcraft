//! Properties of a gate, alone or in a fence: how it opens, what fills it, its top, its posts and its motor. The window of the tool has the same rows.

use cadcraft_doc::{FenceGate, FenceMaterial, GATE_MODELS, GateInfill, GateOpening, GateParams, GatePier, GateSpec, GateTop, Handle};
use serde_json::{Value, json};

use super::objects::{Action, elec_number, elec_text, group, handles};
use super::prop_row;
use super::railprops::{pick_row, tick_row};
use super::trimprops::colour_row;

const CMD: &str = "gateedit";

/// The rows of how a gate opens; `cmd` is what a change runs.
pub(super) fn opening_rows(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], g: &GateSpec, bad: &mut Option<String>, a: &mut Action) {
    pick_row(ui, (cmd, "Opens", "kind"), ids, g.kind.label(), GateOpening::ALL, a);
    elec_number(ui, (cmd, "Way through (mm)", "width", false), ids, vec![Some(g.width_mm)], bad, a);
    tick_row(ui, (cmd, "Opens to the other side", "flip"), ids, g.flip, a);
    tick_row(ui, (cmd, if g.slides() { "Slides to the other end" } else { "Hinges at the other end" }, "hingeEnd"), ids, g.hinge_end, a);
    pick_row(ui, (cmd, "Motor of the gate", "motor"), ids, g.motor.label(), g.motors(), a);
    elec_number(ui, (cmd, "Drawn open (%)", "open", false), ids, vec![Some(g.open_pct)], bad, a);
}

/// The rows of what a gate looks like.
pub(super) fn look_rows(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], g: &GateSpec, bad: &mut Option<String>, a: &mut Action) {
    let mut number = |ui: &mut egui::Ui, label: &str, key: &str, usual: bool, v: f64, a: &mut Action| {
        elec_number(ui, (cmd, label, key, usual), ids, vec![Some(v)], bad, a);
    };
    group(ui, "Leaves of the gate");
    number(ui, "Height (mm)", "height", false, g.height_mm, a);
    number(ui, "Gap under the leaves (mm)", "clear", false, g.clear_mm, a);
    pick_row(ui, (cmd, "Filled with", "infill"), ids, g.infill.label(), GateInfill::ALL, a);
    let (slat, gap, thick) = g.slat();
    match g.infill {
        GateInfill::Mesh => number(ui, "Mesh opening (mm)", "gap", true, gap, a),
        GateInfill::Solid | GateInfill::Sheet => number(ui, "Thickness (mm)", "thickness", true, thick, a),
        _ => {
            let bars = matches!(g.infill, GateInfill::Bars | GateInfill::Half);
            number(ui, if bars { "Width of a bar (mm)" } else { "Width of a slat (mm)" }, "slat", true, slat, a);
            number(ui, "Gap between two (mm)", "gap", true, gap, a);
        }
    }
    pick_row(ui, (cmd, "Shape of the top", "top"), ids, g.top.label(), GateTop::ALL, a);
    tick_row(ui, (cmd, "Points on the top", "tips"), ids, g.points, a);
    pick_row(ui, (cmd, "Material", "material"), ids, g.material.label(), FenceMaterial::ALL, a);
    colour_row(ui, (cmd, "Colour", "colour"), ids, &g.colour, a);

    group(ui, "Posts");
    pick_row(ui, (cmd, "Kind of posts", "posts"), ids, g.pier.label(), GatePier::ALL, a);
    if g.pier != GatePier::None {
        number(ui, "Post (mm)", "post", true, g.pier_side(), a);
        colour_row(ui, (cmd, "Colour of the posts", "postColour"), ids, &g.pier_colour, a);
        tick_row(ui, (cmd, "Cap on the posts", "cap"), ids, g.cap, a);
    }
}

/// What a sliding gate needs beside its way.
pub(super) fn room_note(ui: &mut egui::Ui, g: &GateSpec) {
    if let Some(room) = g.room_mm(g.pier_side()) {
        let text = crate::tf!("Room to keep free on the side it slides to: {a} m", a = format!("{:.2}", room / 1000.0));
        ui.add(egui::Label::new(egui::RichText::new(text).color(ui.visuals().warn_fg_color)).wrap());
    }
}

/// A gate that stands alone.
pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], g: &GateParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    group(ui, "Entrance Gate");
    elec_text(ui, CMD, "Tag", "name", ids, vec![g.name.clone()], a);
    pick_row(ui, (CMD, "Ready model", "model"), ids, "Choose a model", &GATE_MODELS, a);
    elec_number(ui, (CMD, "Elevation (m)", "elevation", false), ids, vec![Some(g.elevation_mm / 1000.0)], bad, a);
    opening_rows(ui, CMD, ids, &g.spec, bad, a);
    look_rows(ui, CMD, ids, &g.spec, bad, a);
    tick_row(ui, (CMD, "Show label", "showLabel"), ids, g.show_label, a);
    room_note(ui, &g.spec);
    action
}

/// The gates of a fence, each with a button to take it away.
pub(super) fn in_fence(ui: &mut egui::Ui, ids: &[String], list: &[FenceGate], bad: &mut Option<String>) -> Action {
    let mut out: Action = None;
    for (k, g) in list.iter().enumerate() {
        ui.push_id(("fence_gate", k), |ui| {
            let mut changed: Action = None;
            let c = &mut changed;
            group(ui, "Entrance Gate");
            pick_row(ui, (CMD, "Ready model", "model"), ids, "Choose a model", &GATE_MODELS, c);
            elec_number(ui, (CMD, "From the start (mm)", "at", false), ids, vec![Some(g.at_mm)], bad, c);
            opening_rows(ui, CMD, ids, &g.spec, bad, c);
            tick_row(ui, (CMD, "Its own look", "ownLook"), ids, g.own_look, c);
            if g.own_look {
                look_rows(ui, CMD, ids, &g.spec, bad, c);
            } else {
                tick_row(ui, (CMD, "Solid panel", "solid"), ids, g.solid, c);
            }
            prop_row(ui, "", |ui| {
                if ui.button(crate::tl!("Take this gate away")).clicked() {
                    *c = Some((CMD, json!({ "handles": ids, "remove": true })));
                }
            });
            if let Some((cmd, Value::Object(mut said))) = changed {
                said.insert("gate".into(), json!(k));
                out = Some((cmd, Value::Object(said)));
            }
        });
    }
    out
}
