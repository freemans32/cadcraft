//! Properties of a fence: its model, its sizes, what fills it, its posts, its base, the ground and its gates.

use cadcraft_doc::{
    FENCE_MODELS, FenceBase, FenceGate, FenceGateKind, FenceInfill, FenceMasonry, FenceMaterial, FenceParams, FencePostKind, FenceSlope, Handle,
};
use serde_json::{Value, json};

use super::objects::{Action, elec_number, elec_text, group, handles};
use super::railprops::{pick_row, tick_row};
use super::trimprops::colour_row;
use super::{lengths, prop_row, read_only};

const CMD: &str = "fenceedit";

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], f: &FenceParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);
    group(ui, "Fence");
    elec_text(ui, CMD, "Tag", "name", ids, vec![f.name.clone()], a);
    pick_row(ui, (CMD, "Ready model", "model"), ids, "Choose a model", &FENCE_MODELS, a);
    number(ui, ("Height (mm)", "height"), f.height_mm, a);
    number(ui, ("Elevation (m)", "elevation"), f.elevation_mm / 1000.0, a);

    group(ui, "Infill");
    pick_row(ui, (CMD, "Filled with", "infill"), ids, f.infill.label(), FenceInfill::ALL, a);
    pick_row(ui, (CMD, "Material", "material"), ids, f.material.label(), FenceMaterial::ALL, a);
    colour_row(ui, (CMD, "Colour", "colour"), ids, &f.colour, a);
    match f.infill {
        FenceInfill::Panel | FenceInfill::PanelSlats => {}
        FenceInfill::Mesh => {
            number(ui, ("Mesh opening (mm)", "mesh"), f.mesh_mm, a);
            number(ui, ("Wire (mm)", "wire"), f.wire_mm, a);
        }
        FenceInfill::Solid => number(ui, ("Thickness (mm)", "thickness"), f.thick_mm, a),
        FenceInfill::Slats | FenceInfill::Boards | FenceInfill::Trellis => {
            number(ui, ("Width of a slat (mm)", "slat"), f.slat_mm, a);
            number(ui, ("Gap between two (mm)", "gap"), f.gap_mm, a);
            number(ui, ("Thickness (mm)", "thickness"), f.thick_mm, a);
        }
    }
    if f.infill == FenceInfill::Boards {
        number(ui, ("Heights vary by (mm)", "vary"), f.vary_mm, a);
    }

    group(ui, "Posts");
    pick_row(ui, (CMD, "Kind of posts", "posts"), ids, f.post.label(), FencePostKind::ALL, a);
    if f.post != FencePostKind::Masonry {
        colour_row(ui, (CMD, "Colour of the posts", "postColour"), ids, &f.post_colour, a);
    }
    number(ui, ("Post (mm)", "post"), f.post_mm, a);
    number(ui, ("Widest spacing (mm)", "spacing"), f.spacing_mm, a);
    tick_row(ui, (CMD, "Cap on the posts", "cap"), ids, f.cap, a);

    group(ui, "Foot of the fence");
    pick_row(ui, (CMD, "Stands on", "base"), ids, f.base.label(), FenceBase::ALL, a);
    if f.base != FenceBase::None {
        number(ui, ("Height of the base (mm)", "baseHeight"), f.base_height_mm, a);
        number(ui, ("Thickness of the base (mm)", "baseThickness"), f.base_thick_mm, a);
    }
    if f.base == FenceBase::Wall || f.post == FencePostKind::Masonry {
        pick_row(ui, (CMD, "Face of the masonry", "masonry"), ids, f.masonry.label(), FenceMasonry::ALL, a);
    }

    group(ui, "Ground under the fence");
    number(ui, ("Rise of the ground (mm)", "rise"), f.rise_mm(), a);
    pick_row(ui, (CMD, "On a slope", "slope"), ids, f.slope.label(), FenceSlope::ALL, a);

    let w = f.build();
    lengths::shown(ui, "Length (m)", f.length_mm());
    prop_row(ui, "Posts", |ui| read_only(ui, &w.posts.len().to_string()));
    prop_row(ui, "Fence bays", |ui| read_only(ui, &w.bays.to_string()));
    for t in f.warnings() {
        ui.label(egui::RichText::new(format!("⚠ {}", crate::i18n::t(t))).color(ui.visuals().warn_fg_color));
    }
    gates(ui, ids, &f.gates, bad).or(action)
}

/// The gates, each with a button to take it away.
fn gates(ui: &mut egui::Ui, ids: &[String], list: &[FenceGate], bad: &mut Option<String>) -> Action {
    let mut next = None;
    for (k, g) in list.iter().enumerate() {
        ui.push_id(("fence_gate", k), |ui| {
            let mut changed: Action = None;
            let c = &mut changed;
            group(ui, "Fence Gate");
            pick_row(ui, (CMD, "Opens", "kind"), ids, g.kind.label(), FenceGateKind::ALL, c);
            elec_number(ui, (CMD, "From the start (mm)", "at", false), ids, vec![Some(g.at_mm)], bad, c);
            elec_number(ui, (CMD, "Width (mm)", "width", false), ids, vec![Some(g.width_mm)], bad, c);
            tick_row(ui, (CMD, "Solid panel", "solid"), ids, g.solid, c);
            tick_row(ui, (CMD, "Opens to the other side", "flip"), ids, g.flip, c);
            tick_row(ui, (CMD, "Hinges at the other end", "hingeEnd"), ids, g.hinge_end, c);
            let mut all: Vec<Value> = list.iter().map(short).collect();
            if ui.button(crate::tl!("Take this gate away")).clicked() {
                all.remove(k);
                next = Some(all);
            } else if let (Some((_, Value::Object(said))), Some(Value::Object(mine))) = (changed, all.get_mut(k)) {
                mine.extend(said.into_iter().filter(|(key, _)| key != "handles"));
                next = Some(all);
            }
        });
    }
    next.map(|all| (CMD, json!({ "handles": ids, "gates": all })))
}

/// A gate as the command takes it.
fn short(g: &FenceGate) -> Value {
    json!({ "at": g.at_mm, "width": g.width_mm, "kind": g.kind.id(), "solid": g.solid, "flip": g.flip, "hingeEnd": g.hinge_end })
}
