//! Properties of a walkway, a crossover or a platform, and the rows of the make of a stair, which serve the stairs of a building too.

use cadcraft_doc::{
    AccessKind, Handle, RailFill, StairBuild, StairParams, StairShape, StairStyle, TreadKind, WalkAccess, WalkFloorKind, WalkKind, WalkParams,
    WalkSupport, WorkFinish,
};
use serde_json::{Value, json};

use super::objects::{Action, choice, elec_number, elec_text, group, handles, section_row};
use super::railprops::{make_rows, pick_row, tick_row};
use super::{lengths, prop_row, read_only};

const CMD: &str = "walkwayedit";

fn names() -> egui::Id {
    egui::Id::unique("palette_walkway_models")
}

/// Gives the rows drawn after it the names of the models that are kept.
pub(super) fn follow(ui: &egui::Ui, models: Vec<String>) {
    ui.data_mut(|m| m.insert_temp(names(), models));
}

/// What `rows` changes, given under `key` with `with` beside it: what is inside another thing keeps its own names.
fn inside(key: &str, with: Value, rows: impl FnOnce(&mut Action)) -> Action {
    let mut changed: Action = None;
    rows(&mut changed);
    let (cmd, Value::Object(mut said)) = changed? else { return None };
    let ids = said.remove("handles")?;
    if let Value::Object(w) = with {
        said.extend(w);
    }
    Some((cmd, json!({ "handles": ids, key: said })))
}

/// The rows of what a stair is made of.
fn stair_make(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], st: &StairStyle, bad: &mut Option<String>, action: &mut Action) {
    pick_row(ui, (cmd, "Shape", "shape"), ids, st.shape.label(), StairShape::ALL, action);
    let turns = !matches!(st.shape, StairShape::Straight);
    if turns {
        tick_row(ui, (cmd, "Turns right on the way up", "right"), ids, st.right, action);
    }
    match st.shape {
        StairShape::Spiral => {
            elec_number(ui, (cmd, "Turn of the spiral (°)", "spiral", false), ids, vec![Some(st.spiral_deg)], bad, action);
            elec_number(ui, (cmd, "Post in the middle (mm)", "well", false), ids, vec![Some(st.well_mm)], bad, action);
        }
        StairShape::Straight => {
            elec_number(ui, (cmd, "Landing halfway (mm, 0 for none)", "landing", false), ids, vec![Some(st.landing_mm)], bad, action)
        }
        _ => {
            elec_number(ui, (cmd, "Turning steps (0 for a landing)", "winders", false), ids, vec![Some(f64::from(st.winders))], bad, action);
            if st.shape == StairShape::Half {
                elec_number(ui, (cmd, "Gap between the flights (mm)", "well", false), ids, vec![Some(st.well_mm)], bad, action);
            }
        }
    }
    if st.shape != StairShape::Spiral {
        flights_row(ui, cmd, ids, &st.flights, bad, action);
    }
    pick_row(ui, (cmd, "Steps carried by", "build"), ids, st.build.label(), StairBuild::ALL, action);
    pick_row(ui, (cmd, "Steps made of", "tread"), ids, st.tread.label(), TreadKind::ALL, action);
    elec_number(ui, (cmd, "Tread thickness (mm)", "treadThickness", false), ids, vec![Some(st.tread_mm)], bad, action);
    elec_number(ui, (cmd, "Nosing (mm)", "nosing", false), ids, vec![Some(st.nosing_mm)], bad, action);
    tick_row(ui, (cmd, "Open risers", "openRisers"), ids, st.open_risers, action);
    pick_row(ui, (cmd, "Material of the structure", "finish"), ids, st.finish.label(), WorkFinish::ALL, action);
    tick_row(ui, (cmd, "Railing on the left", "railLeft"), ids, st.rail_left, action);
    tick_row(ui, (cmd, "Railing on the right", "railRight"), ids, st.rail_right, action);
    if st.rail_left || st.rail_right {
        elec_number(ui, (cmd, "Railing height (mm)", "railHeight", false), ids, vec![Some(st.rail_height_mm)], bad, action);
        elec_number(ui, (cmd, "Post spacing (mm)", "railSpacing", false), ids, vec![Some(st.rail_spacing_mm)], bad, action);
        let made = inside("railing", Value::Null, |a| pick_row(ui, (cmd, "Filled with", "fill"), ids, st.rail.fill.label(), RailFill::ALL, a));
        *action = made.or(action.take());
    }
}

/// The risers of each flight, typed as "6 8 6"; nothing for flights as even as they can be.
fn flights_row(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], flights: &[u32], bad: &mut Option<String>, action: &mut Action) {
    let shown = flights.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
    let mut typed: Action = None;
    elec_text(ui, cmd, "Risers of each flight", "flights", ids, vec![shown], &mut typed);
    let Some((_, said)) = typed else { return };
    let text = said["flights"].as_str().unwrap_or_default().replace([',', ';', '+'], " ");
    match text.split_whitespace().map(str::parse::<u32>).collect::<Result<Vec<_>, _>>() {
        Ok(n) => *action = Some((cmd, json!({ "handles": ids, "flights": n }))),
        Err(_) => *bad = Some(crate::i18n::t("Type the risers of each flight, like 6 8 6").into()),
    }
}

/// The rows of a stair of a building under its sizes, with the button that opens the slab above.
pub(super) fn stair_rows(ui: &mut egui::Ui, ids: &[String], st: &StairParams, bad: &mut Option<String>, action: &mut Action) {
    stair_make(ui, "designedit", ids, &st.style, bad, action);
    if ui.button(crate::tl!("Open the slab above")).clicked() {
        *action = Some(("slabhole", json!({ "stair": ids.first() })));
    }
}

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], w: &WalkParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);
    group(ui, "Walkway");
    // Before it is drawn, it has no points of its own yet.
    let drawn = !sel.is_empty();
    if drawn {
        elec_text(ui, CMD, "Tag", "name", ids, vec![w.name.clone()], a);
        pick_row(ui, (CMD, "Kind", "kind"), ids, w.kind.label(), WalkKind::ALL, a);
    }
    number(ui, ("Height of the floor (mm)", "height"), w.height_mm, a);
    number(ui, ("Elevation of the foot (m)", "elevation"), w.elevation_mm / 1000.0, a);
    if !w.by_outline() {
        number(ui, ("Width (mm)", "width"), w.width_mm, a);
        if drawn && w.path.len() > 2 {
            list_row(ui, ("Width of each length (mm)", "widths"), ids, &w.widths_mm, a);
        }
    }
    if drawn {
        list_row(ui, ("Height added at each point (mm)", "rises"), ids, &w.rises_mm, a);
        lengths::shown(ui, "Length (m)", w.length_mm());
        let built = w.build();
        prop_row(ui, "Floor area (m²)", |ui| read_only(ui, &format!("{:.2}", built.floor_m2)));
    }
    lengths::shown(ui, "Free under it (mm)", w.under_mm());
    for t in w.warnings() {
        ui.label(egui::RichText::new(format!("⚠ {}", crate::i18n::t(t))).color(ui.visuals().warn_fg_color));
    }

    group(ui, "Walkway Floor");
    pick_row(ui, (CMD, "Walking surface", "floor"), ids, w.floor.label(), WalkFloorKind::ALL, a);
    if !matches!(w.floor, WalkFloorKind::Chequer | WalkFloorKind::Wood) {
        mesh_row(ui, ids, w.mesh_mm, a);
        tick_row(ui, (CMD, "Bars along the walkway", "turned"), ids, w.turned, a);
        tick_row(ui, (CMD, "Serrated bars", "serrated"), ids, w.serrated, a);
    }
    number(ui, ("Floor thickness (mm)", "floorThickness"), w.floor_mm, a);
    number(ui, ("Longest panel (mm)", "panel"), w.panel_mm, a);
    tick_row(ui, (CMD, "Plate around the floor", "edgePlate"), ids, w.edge_plate, a);

    group(ui, "Walkway Structure");
    elec_text(ui, CMD, "Beam section", "beam", ids, vec![w.beam.clone()], a);
    section_row(ui, (CMD, "beam"), ids, &w.beam, a);
    number(ui, ("Cross beam spacing (mm)", "joist"), w.joist_mm, a);
    pick_row(ui, (CMD, "Held by", "support"), ids, w.support.label(), WalkSupport::ALL, a);
    if w.support == WalkSupport::Hangers {
        number(ui, ("Rod over the floor (mm)", "hang"), w.hang_mm, a);
    } else if w.support != WalkSupport::Ends {
        elec_text(ui, CMD, "Leg section", "leg", ids, vec![w.leg.clone()], a);
        tick_row(ui, (CMD, "Cross bracing", "brace"), ids, w.brace, a);
    }
    if w.support != WalkSupport::Ends {
        number(ui, ("Support spacing (mm)", "supportSpacing"), w.support_mm, a);
        if drawn && !w.by_outline() {
            list_row(ui, ("Place of each support (mm)", "supportsAt"), ids, &w.supports_at_mm, a);
        }
    }
    pick_row(ui, (CMD, "Metal finish", "finish"), ids, w.finish.label(), WorkFinish::ALL, a);

    group(ui, "Walkway Railing");
    number(ui, ("Railing height (mm)", "railHeight"), w.rail_height_mm, a);
    number(ui, ("Post spacing (mm)", "postSpacing"), w.post_spacing_mm, a);
    let mut sizes: Action = None;
    let made = inside("railing", Value::Null, |a| {
        ui.push_id("walkway_railing", |ui| make_rows(ui, CMD, ids, &w.rail, (w.post_mm, w.rail_mm), bad, a));
        // The posts and the handrail are sizes of the walkway itself.
        if a.as_ref().is_some_and(|(_, v)| v.get("post").is_some() || v.get("rail").is_some()) {
            sizes = a.take();
        }
    });
    action = sizes.or(made).or(action);
    action = sides(ui, ids, w, bad).or(action);
    action = accesses(ui, ids, w, bad).or(action);
    action = models(ui, ids).or(action);
    action
}

/// A size as it is typed back: to the thousandth of a millimetre, without useless zeros.
fn plain(v: f64) -> String {
    format!("{}", (v * 1000.0).round() / 1000.0)
}

/// Numbers typed one after the other; nothing for none.
fn list_row(ui: &mut egui::Ui, (label, key): (&str, &str), ids: &[String], v: &[f64], action: &mut Action) {
    let shown = v.iter().map(|n| plain(*n)).collect::<Vec<_>>().join(" ");
    let mut typed: Action = None;
    elec_text(ui, CMD, label, key, ids, vec![shown], &mut typed);
    let Some((_, said)) = typed else { return };
    let text = said[key].as_str().unwrap_or_default().replace([',', ';'], " ");
    // What is not a number goes as it is: the command says so.
    let n: Vec<Value> = text.split_whitespace().map(|t| t.parse::<f64>().map_or_else(|_| json!(t), |n| json!(n))).collect();
    *action = Some((CMD, json!({ "handles": ids, key: n })));
}

/// The mesh of the grating: a usual one, or typed.
fn mesh_row(ui: &mut egui::Ui, ids: &[String], (a, b): (f64, f64), action: &mut Action) {
    const USUAL: &[(&str, &str)] = &[("30 30", "30 x 30"), ("30 19", "30 x 19"), ("19 19", "19 x 19"), ("40 40", "40 x 40"), ("30 100", "30 x 100")];
    let set = |t: &str| {
        let n: Vec<f64> = t.to_ascii_lowercase().replace(['x', '×', ',', ';'], " ").split_whitespace().filter_map(|v| v.parse().ok()).collect();
        Some((CMD, json!({ "handles": ids, "mesh": n })))
    };
    prop_row(ui, "Usual mesh", |ui| {
        if let Some(t) = choice(ui, "Choose", USUAL) {
            *action = set(t);
        }
    });
    let mut typed: Action = None;
    elec_text(ui, CMD, "Grating mesh (bars x cross bars)", "mesh", ids, vec![format!("{} x {}", plain(a), plain(b))], &mut typed);
    if let Some((_, said)) = typed {
        *action = set(said["mesh"].as_str().unwrap_or_default());
    }
}

/// The name of an edge as it is shown: "Left 2".
fn edge_name(edge: &str) -> String {
    let cut = edge.find(|c: char| c.is_ascii_digit()).unwrap_or(edge.len());
    let word = match &edge[..cut] {
        "start" => "Start of the walkway",
        "end" => "End of the walkway",
        "left" => "Left side",
        "right" => "Right side",
        _ => "Side",
    };
    format!("{} {}", crate::i18n::t(word), &edge[cut..]).trim().to_string()
}

/// The railing of each edge: with or without, its fill and its height when they are not those of the rest.
fn sides(ui: &mut egui::Ui, ids: &[String], w: &WalkParams, bad: &mut Option<String>) -> Action {
    let mut action: Action = None;
    let (_, edges) = w.edges();
    egui::CollapsingHeader::new(crate::i18n::t("Railing side by side")).id_salt("walkway_sides").show(ui, |ui| {
        for edge in edges {
            let own = w.sides.iter().find(|s| s.edge.eq_ignore_ascii_case(&edge));
            let on = own.is_none_or(|s| s.on);
            ui.push_id(("walkway_side", &edge), |ui| {
                let made = inside("side", json!({ "edge": edge }), |a| {
                    let mut now = on;
                    if ui.checkbox(&mut now, edge_name(&edge)).changed() {
                        *a = Some((CMD, json!({ "handles": ids, "on": now })));
                    }
                    if on {
                        pick_row(ui, (CMD, "Filled with", "fill"), ids, own.and_then(|s| s.fill).unwrap_or(w.rail.fill).label(), RailFill::ALL, a);
                        let h = own.and_then(|s| s.height_mm).unwrap_or(w.rail_height_mm);
                        elec_number(ui, (CMD, "Height (mm)", "height", false), ids, vec![Some(h)], bad, a);
                    }
                });
                action = made.or(action.take());
            });
        }
    });
    action
}

/// The sizes and the make of a way up.
fn way_rows(ui: &mut egui::Ui, ids: &[String], x: &WalkAccess, bad: &mut Option<String>, a: &mut Action) {
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);
    number(ui, ("Width (mm)", "width"), x.width_mm, a);
    if matches!(x.kind, AccessKind::Stair | AccessKind::Ramp) {
        number(ui, ("Slope (°)", "slope"), x.slope_deg, a);
    }
    if matches!(x.kind, AccessKind::Gate | AccessKind::Sliding) {
        tick_row(ui, (CMD, "Opens to the other side", "flip"), ids, x.flip, a);
    } else {
        number(ui, ("Floor it starts from (mm)", "foot"), x.foot_mm, a);
    }
    if x.kind == AccessKind::Stair {
        number(ui, ("Highest riser (mm)", "riserMax"), x.riser_max_mm, a);
        let made = inside("stair", Value::Null, |a| stair_make(ui, CMD, ids, &x.stair, bad, a));
        *a = made.or(a.take());
    }
}

/// The rows of the next way up, before it is on a walkway.
pub(super) fn access_section(ui: &mut egui::Ui, x: &WalkAccess, bad: &mut Option<String>) -> Action {
    let mut action: Action = None;
    group(ui, "Walkway Access");
    pick_row(ui, (CMD, "Way up", "kind"), &[], x.kind.label(), AccessKind::ALL, &mut action);
    way_rows(ui, &[], x, bad, &mut action);
    action
}

/// The ways onto it, each with its kind, its edge, its sizes and a button to take it away; then a button to add one.
fn accesses(ui: &mut egui::Ui, ids: &[String], w: &WalkParams, bad: &mut Option<String>) -> Action {
    let mut action: Action = None;
    let (_, edges) = w.edges();
    group(ui, "Ways onto it");
    for (k, x) in w.accesses.iter().enumerate() {
        ui.push_id(("walkway_access", k), |ui| {
            let title = format!("{}. {}, {}", k + 1, crate::i18n::t(x.kind.label()), edge_name(&x.edge));
            egui::CollapsingHeader::new(title).id_salt("way").show(ui, |ui| {
                let made = inside("access", json!({ "index": k }), |a| {
                    pick_row(ui, (CMD, "Way up", "kind"), ids, x.kind.label(), AccessKind::ALL, a);
                    prop_row(ui, "On the edge", |ui| {
                        ui.menu_button(edge_name(&x.edge), |ui| {
                            for e in &edges {
                                if ui.button(edge_name(e)).clicked() {
                                    *a = Some((CMD, json!({ "handles": ids, "edge": e })));
                                    ui.close();
                                }
                            }
                        });
                    });
                    elec_number(ui, (CMD, "Place along the edge (0 to 1)", "at", false), ids, vec![Some(x.at)], bad, a);
                    way_rows(ui, ids, x, bad, a);
                    if ui.button(crate::tl!("Take this way up away")).clicked() {
                        *a = Some((CMD, json!({ "handles": ids, "remove": true })));
                    }
                });
                action = made.or(action.take());
            });
        });
    }
    prop_row(ui, "Add a way up", |ui| {
        // On the first edge that has none.
        let free = edges.iter().find(|e| !w.accesses.iter().any(|x| x.edge.eq_ignore_ascii_case(e))).or(edges.first());
        if let Some(kind) = choice(ui, "Choose", AccessKind::ALL) {
            action = Some((CMD, json!({ "handles": ids, "access": { "kind": kind, "edge": free } })));
        }
    });
    action
}

/// The settings kept to use again.
fn models(ui: &mut egui::Ui, ids: &[String]) -> Action {
    let mut action: Action = None;
    group(ui, "Walkway Models");
    let kept: Vec<String> = ui.data(|m| m.get_temp(names())).unwrap_or_default();
    prop_row(ui, "Use the settings of", |ui| {
        ui.menu_button(crate::i18n::t("Choose"), |ui| {
            if kept.is_empty() {
                ui.label(crate::i18n::t("No model is kept yet"));
            }
            for name in &kept {
                ui.menu_button(name.as_str(), |ui| {
                    if ui.button(crate::tl!("Use this model")).clicked() {
                        action = Some((CMD, json!({ "handles": ids, "model": name })));
                        ui.close();
                    }
                    if ui.button(crate::tl!("Forget this model")).clicked() {
                        action = Some(("walkwaymodel", json!({ "name": name, "forget": true })));
                        ui.close();
                    }
                });
            }
        });
    });
    if ids.is_empty() {
        return action;
    }
    let mut typed: Action = None;
    ui.push_id("walkway_model", |ui| elec_text(ui, CMD, "Keep these settings as", "name", ids, vec![String::new()], &mut typed));
    if let Some((_, said)) = typed.filter(|t| t.1["name"].as_str().is_some_and(|n| !n.is_empty())) {
        action = Some(("walkwaymodel", json!({ "handle": ids.first(), "name": said["name"] })));
    }
    action
}
