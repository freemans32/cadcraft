//! Properties of the loops of a heated floor, and the setting table of their manifold.

use cadcraft_doc::{Drawing, FloorLoopParams, FloorShape, Handle};
use serde_json::json;

use super::objects::{Action, VARIES, choice, elec_number, elec_text, group, handles, shared};
use super::{lengths, prop_row, read_only};

/// The label of the way a loop goes over the floor.
pub(crate) fn shape_label(s: FloorShape) -> &'static str {
    match s {
        FloorShape::Spiral => "Spiral",
        FloorShape::Serpentine => "Serpentine",
    }
}

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], loops: &[FloorLoopParams], bad: &mut Option<String>) -> Action {
    const CMD: &str = "floorloopedit";
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Heated floor loop");
    elec_text(ui, CMD, "Tag", "tag", &ids, loops.iter().map(|q| q.tag.clone()).collect(), &mut action);
    let shape = shared(&loops.iter().map(|q| q.shape).collect::<Vec<_>>());
    prop_row(ui, "Laying pattern", |ui| {
        let all: Vec<_> = [FloorShape::Spiral, FloorShape::Serpentine].iter().map(|s| (s.name(), shape_label(*s))).collect();
        if let Some(k) = choice(ui, shape.map_or(VARIES, shape_label), &all) {
            action = Some((CMD, json!({ "handles": ids, "shape": k })));
        }
    });
    type Get = fn(&FloorLoopParams) -> f64;
    let numbers: [(&str, &str, Get); 8] = [
        ("Tube spacing (mm)", "pitch", |q| q.pitch_mm),
        ("Distance to the walls (mm)", "edge", |q| q.edge_mm),
        ("Tube diameter (mm)", "tube", |q| q.build.tube_mm),
        ("Tube wall (mm)", "wall", |q| q.build.wall_mm),
        ("Floor covering (m²·K/W)", "covering", |q| (q.build.covering_r * 1000.0).round() / 1000.0),
        ("Depth under the finished floor (mm)", "depth", |q| q.depth_mm),
        ("Power to bring (W)", "power", |q| q.power_w),
        ("Temperature drop (K)", "drop", |q| q.delta_k),
    ];
    for (label, key, get) in numbers {
        elec_number(ui, (CMD, label, key, false), &ids, loops.iter().map(|q| Some(get(q))).collect(), bad, &mut action);
    }
    if let [q] = loops
        && let Ok(tube) = q.tube()
    {
        prop_row(ui, "Room", |ui| read_only(ui, &q.room));
        prop_row(ui, "Manifold", |ui| read_only(ui, &q.manifold));
        prop_row(ui, "Tube length", |ui| read_only(ui, &lengths::with_unit(ui, tube.length_m * 1000.0)));
        prop_row(ui, "Area", |ui| read_only(ui, &format!("{:.2} m²", tube.heated_m2)));
        if let Ok(w) = q.water(&tube) {
            prop_row(ui, "Flow", |ui| read_only(ui, &format!("{:.2} l/min", w.flow_l_min)));
            prop_row(ui, "Pressure loss", |ui| read_only(ui, &format!("{:.1} kPa", w.loss_kpa)));
        }
    }
    action
}

/// What each loop of the manifold `name` is set to.
pub(super) fn settings(ui: &mut egui::Ui, d: &Drawing, name: &str) {
    for q in d.loop_settings().iter().filter(|q| q.manifold == name) {
        let text = crate::tf!("{flow} l/min, {kpa} kPa to set", flow = format!("{:.2}", q.flow_l_min), kpa = format!("{:.1}", q.to_set_kpa));
        prop_row(ui, &q.tag, |ui| read_only(ui, &text));
    }
}
