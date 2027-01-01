//! Properties of a railing: its sizes, what fills it, how it is fixed and its openings. The rows of its make serve the walkways and the stairs too.

use cadcraft_doc::{GateKind, Handle, RailEnds, RailFill, RailFixing, RailMount, RailOpening, RailParams, RailProfile, RailStyle, WorkFinish};
use serde_json::{Value, json};

use super::objects::{Action, choice, elec_number, elec_text, group, handles};
use super::{edit_field, lengths, prop_row, read_only};

const CMD: &str = "designedit";

/// A row with a list to choose from: `items` are the words of the command and their labels.
pub(super) fn pick_row(
    ui: &mut egui::Ui,
    (cmd, label, key): (&'static str, &str, &str),
    ids: &[String],
    shown: &str,
    items: &'static [(&'static str, &'static str)],
    action: &mut Action,
) {
    prop_row(ui, label, |ui| {
        if let Some(k) = choice(ui, shown, items) {
            *action = Some((cmd, json!({ "handles": ids, key: k })));
        }
    });
}

/// A slope with its unit: a number typed alone is in that unit, and `35%` or `30°` chooses the other one. Emptied, it is given back.
pub(super) fn pitch_field(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    (deg, unit): (f64, cadcraft_doc::PitchUnit),
) -> Option<Value> {
    let now = format!("{} {}", unit.number(deg), unit.symbol());
    let mut typed = None;
    prop_row(ui, label, |ui| {
        typed = edit_field(ui, ui.scope_id().with(id), now.clone()).filter(|t| t.trim() != now);
    });
    let t = typed?;
    let t = t.trim();
    Some(match t {
        "" => Value::Null,
        _ if t.ends_with(['%', '°']) => json!(t),
        _ => json!(format!("{t}{}", unit.symbol())),
    })
}

/// A row for a slope of the object, sent as `key`.
pub(super) fn pitch_row(
    ui: &mut egui::Ui,
    (cmd, label, key): (&'static str, &str, &str),
    ids: &[String],
    slope: (f64, cadcraft_doc::PitchUnit),
    action: &mut Action,
) {
    if let Some(v) = pitch_field(ui, ("pitch_row", key, ids), label, slope).filter(|v| !v.is_null()) {
        *action = Some((cmd, json!({ "handles": ids, key: v })));
    }
}

/// A row with a box to tick.
pub(super) fn tick_row(ui: &mut egui::Ui, (cmd, label, key): (&'static str, &str, &str), ids: &[String], on: bool, action: &mut Action) {
    prop_row(ui, label, |ui| {
        let mut on = on;
        if ui.checkbox(&mut on, "").changed() {
            *action = Some((cmd, json!({ "handles": ids, key: on })));
        }
    });
}

/// The rows of what a railing is made of.
pub(super) fn make_rows(
    ui: &mut egui::Ui,
    cmd: &'static str,
    ids: &[String],
    st: &RailStyle,
    (post, rail): (f64, f64),
    bad: &mut Option<String>,
    action: &mut Action,
) {
    pick_row(ui, (cmd, "Filled with", "fill"), ids, st.fill.label(), RailFill::ALL, action);
    match st.fill {
        RailFill::Rails => {
            elec_number(ui, (cmd, "Rails under the handrail", "midRails", false), ids, vec![Some(f64::from(st.mid_rails))], bad, action)
        }
        RailFill::Bars | RailFill::Cables => elec_number(ui, (cmd, "Gap between two (mm)", "gap", false), ids, vec![Some(st.gap_mm)], bad, action),
        RailFill::Mesh => elec_number(ui, (cmd, "Mesh opening (mm)", "gap", false), ids, vec![Some(st.gap_mm)], bad, action),
        _ => {}
    }
    pick_row(ui, (cmd, "Tubes", "profile"), ids, st.profile.label(), RailProfile::ALL, action);
    for (label, key, v) in [
        ("Post (mm)", "post", post),
        ("Handrail (mm)", "rail", rail),
        ("Toe board (mm)", "toe", st.toe_mm),
        ("Second handrail, height (mm)", "lowRail", st.low_rail_mm),
        ("Leaning inwards (°)", "lean", st.lean_deg),
    ] {
        elec_number(ui, (cmd, label, key, false), ids, vec![Some(v)], bad, action);
    }
    pick_row(ui, (cmd, "Posts fixed", "mount"), ids, st.mount.label(), RailMount::ALL, action);
    pick_row(ui, (cmd, "Can be taken off", "fixing"), ids, st.fixing.label(), RailFixing::ALL, action);
    pick_row(ui, (cmd, "Ends of the handrail", "ends"), ids, st.ends.label(), RailEnds::ALL, action);
    pick_row(ui, (cmd, "Metal finish", "finish"), ids, st.finish.label(), WorkFinish::ALL, action);
}

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], r: &RailParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Railing");
    if !sel.is_empty() {
        elec_text(ui, CMD, "Tag", "name", &ids, vec![r.name.clone()], &mut action);
    }
    elec_number(ui, (CMD, "Height (mm)", "height", false), &ids, vec![Some(r.height_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Elevation of the foot (m)", "elevation", false), &ids, vec![Some(r.elevation_mm / 1000.0)], bad, &mut action);
    elec_number(ui, (CMD, "Post spacing (mm)", "postSpacing", false), &ids, vec![Some(r.post_spacing_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Rise (mm)", "rise", false), &ids, vec![Some(r.rise_mm)], bad, &mut action);
    make_rows(ui, CMD, &ids, &r.style, (r.post_mm, r.rail_mm), bad, &mut action);
    tick_row(ui, (CMD, "A post at each corner", "cornerPosts"), &ids, r.style.corner_posts, &mut action);
    tick_row(ui, (CMD, "Outer side on the left", "flip"), &ids, r.style.flip, &mut action);
    // The window of the tool counts them itself.
    if sel.is_empty() {
        return action;
    }
    lengths::shown(ui, "Length (m)", r.handrail_mm());
    prop_row(ui, "Posts", |ui| read_only(ui, &r.posts().len().to_string()));
    openings(ui, &ids, &r.openings, bad).or(action)
}

/// The openings, each with its kind, its place, its width and a button to take it away.
fn openings(ui: &mut egui::Ui, ids: &[String], list: &[RailOpening], bad: &mut Option<String>) -> Action {
    let mut next = None;
    for (k, o) in list.iter().enumerate() {
        ui.push_id(("rail_opening", k), |ui| {
            let mut changed: Action = None;
            group(ui, "Opening");
            pick_row(ui, (CMD, "Closed by", "kind"), ids, o.kind.label(), GateKind::ALL, &mut changed);
            elec_number(ui, (CMD, "From the start (mm)", "at", false), ids, vec![Some(o.at_mm)], bad, &mut changed);
            elec_number(ui, (CMD, "Width (mm)", "width", false), ids, vec![Some(o.width_mm)], bad, &mut changed);
            tick_row(ui, (CMD, "Opens to the other side", "flip"), ids, o.flip, &mut changed);
            let mut all: Vec<Value> = list.iter().filter_map(|o| serde_json::to_value(o).ok()).map(short).collect();
            if ui.button(crate::tl!("Take this opening away")).clicked() {
                all.remove(k);
                next = Some(all);
            } else if let (Some((_, Value::Object(said))), Some(Value::Object(mine))) = (changed, all.get_mut(k)) {
                mine.extend(said.into_iter().filter(|(key, _)| key != "handles"));
                next = Some(all);
            }
        });
    }
    next.map(|all| (CMD, json!({ "handles": ids, "openings": all })))
}

/// An opening as the command takes it: its lengths are named without their unit.
fn short(o: Value) -> Value {
    json!({ "at": o["atMm"], "width": o["widthMm"], "kind": o["kind"], "flip": o["flip"] })
}
