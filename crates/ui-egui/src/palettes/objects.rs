//! Properties of the parametric objects drawn as block references (walls, spaces, air
//! terminals): when the selection is only such objects of one kind, a group of their own parameters, each change running the object's edit
//! command so the object is regenerated, as the command line would.

pub(crate) mod opening_thermal;
mod stand;
mod supports;

use cadcraft_doc::{
    AccessoryKind, AccessoryParams, AhuKind, AhuParams, AirDirection, CableUsage, Drawing, DuctKind, DuctParams, DuctShape, Handle, HeightSource,
    OpeningKind, OpeningParams, PartParams, PipeParams, PipeRiserParams, PipeService, RiserParams, RiserWay, ShutterKind, SillKind, SlabParams,
    SpaceParams, TerminalKind, TerminalParams, WallJustification, ZoneParams, accessory_of, ahu_of, air_terminal_of, ceiling_of, duct_of, opening_of,
    part_of, pipe_of, pipe_riser_of, rail_of, slab_of, space_of, stair_of, struct_of, wall_of, zone_of,
};
use cadcraft_hvac::RoomUse;
use egui::{Sense, pos2, vec2};
use serde_json::{Value, json};

use super::{data_row, edit_field, edit_field_hinted, lengths, number, pick_menu, prop_row, read_only};
use crate::theme::Tokens;

/// The command a change runs, with its parameters.
pub(super) type Action = Option<(&'static str, Value)>;

pub(super) fn group(ui: &mut egui::Ui, title: &str) {
    let t = Tokens::get();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    ui.painter().rect_filled(r.shrink2(vec2(6.0, 1.0)), 2.0, t.chrome_dark);
    ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, crate::i18n::t(title), crate::theme::small(), t.text_dim);
}

/// `value` when every item gives the same, else "*VARIES*".
pub(super) fn shared<T: PartialEq + Clone>(items: &[T]) -> Option<T> {
    let first = items.first()?;
    items.iter().all(|x| x == first).then(|| first.clone())
}

pub(super) const VARIES: &str = "*VARIES*";

/// The parametric objects' group of the Properties palette, when every selected object is one
/// of a single kind; returns the command a change asks for.
pub(super) fn section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], len: &dyn Fn(f64) -> String, bad: &mut Option<String>) -> Action {
    lengths::follow(ui, d);
    let walls: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| wall_of(e))).collect();
    if !walls.is_empty() && walls.len() == sel.len() {
        return wall_section(ui, d, sel, &walls, len, bad);
    }
    let spaces: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| space_of(e))).collect();
    if !spaces.is_empty() && spaces.len() == sel.len() {
        return space_section(ui, d, sel, &spaces, bad);
    }
    let terminals: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| air_terminal_of(e))).collect();
    if !terminals.is_empty() && terminals.len() == sel.len() {
        return terminal_section(ui, d, sel, &terminals, bad);
    }
    let openings: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| opening_of(e))).collect();
    if !openings.is_empty() && openings.len() == sel.len() {
        return opening_section(ui, d, sel, &openings, bad);
    }
    let zones: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| zone_of(e))).collect();
    if !zones.is_empty() && zones.len() == sel.len() {
        return zone_section(ui, sel, &zones, bad);
    }
    let equipment: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::equipment_of(e))).collect();
    if !equipment.is_empty() && equipment.len() == sel.len() {
        let edited = equipment_section(ui, d, sel, &equipment, bad);
        return stand::stand_rows(ui, d, sel, bad).or(edited);
    }
    let risers: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::any_riser_of(e))).collect();
    if !risers.is_empty() && risers.len() == sel.len() {
        if risers.iter().all(RiserParams::is_cable) {
            return cable_riser_section(ui, d, sel, &risers, bad);
        }
        return riser_section(ui, d, sel, &risers, bad);
    }
    let units: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| ahu_of(e))).collect();
    if !units.is_empty() && units.len() == sel.len() {
        let edited = ahu_section(ui, sel, &units, bad);
        return stand::stand_rows(ui, d, sel, bad).or(edited);
    }
    let accessories: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| accessory_of(e))).collect();
    if !accessories.is_empty() && accessories.len() == sel.len() {
        return accessory_section(ui, sel, &accessories, bad);
    }
    let ducts: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| duct_of(e))).collect();
    if !ducts.is_empty() && ducts.len() == sel.len() {
        let laid = if ducts.iter().any(|p| p.altitude_mm().is_none()) { laid_lows(ui, d, sel) } else { Vec::new() };
        return duct_section(ui, sel, &ducts, &laid, len, bad);
    }
    let pipes: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| pipe_of(e))).collect();
    if !pipes.is_empty() && pipes.len() == sel.len() {
        return pipe_section(ui, sel, &pipes, &d.network_styles, len, bad);
    }
    let trunking: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::trunking_of(e))).collect();
    if !trunking.is_empty() && trunking.len() == sel.len() {
        return trunking_section(ui, sel, &trunking, len, bad);
    }
    let pipe_risers: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| pipe_riser_of(e))).collect();
    if !pipe_risers.is_empty() && pipe_risers.len() == sel.len() {
        return pipe_riser_section(ui, d, sel, &pipe_risers, bad);
    }
    let parts: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| part_of(e))).collect();
    if !parts.is_empty() && parts.len() == sel.len() {
        let edited = part_section(ui, sel, &parts, &d.part_library(), bad);
        return stand::stand_rows(ui, d, sel, bad).or(edited);
    }
    let controls: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::control_of(e))).collect();
    if !controls.is_empty() && controls.len() == sel.len() {
        return control_section(ui, sel, &controls, bad);
    }
    let furniture: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::furniture_of(e))).collect();
    if !furniture.is_empty() && furniture.len() == sel.len() {
        return furniture_section(ui, sel, &furniture, bad);
    }
    let fixtures: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::sanitary_of(e))).collect();
    if !fixtures.is_empty() && fixtures.len() == sel.len() {
        return sanitary_section(ui, sel, &fixtures, bad);
    }
    let devices: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::device_of(e))).collect();
    if !devices.is_empty() && devices.len() == sel.len() {
        return device_section(ui, sel, &devices, bad);
    }
    let cables: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::cable_of(e))).collect();
    if !cables.is_empty() && cables.len() == sel.len() {
        return cable_section(ui, d, sel, &cables, bad);
    }
    let loops: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| cadcraft_doc::floor_loop_of(e))).collect();
    if !loops.is_empty() && loops.len() == sel.len() {
        return super::floorloop::section(ui, sel, &loops, bad);
    }
    let slabs: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| slab_of(e))).collect();
    if !slabs.is_empty() && slabs.len() == sel.len() {
        return slab_section(ui, d, sel, &slabs, bad);
    }
    if let [h] = sel
        && let Some(e) = d.entity(*h)
    {
        if cadcraft_doc::schedule_of(e).is_some() {
            group(ui, "Schedule");
            // With no parameters, the command opens its window on the table selected.
            return ui.button(crate::tl!("Change what it lists...")).clicked().then_some(("schedule", Value::Null));
        }
        if let Some(c) = ceiling_of(e) {
            return ceiling_section(ui, sel, &c, bad);
        }
        if let Some(st) = stair_of(e) {
            return stair_section(ui, sel, &st, bad);
        }
        if let Some(v) = cadcraft_doc::iso_view_of(e) {
            return super::isoprops::section(ui, sel, &v, bad);
        }
        if let Some(l) = cadcraft_doc::elevator_of(e) {
            return super::liftprops::section(ui, sel, &l, bad);
        }
        if let Some(r) = rail_of(e) {
            return super::railprops::section(ui, sel, &r, bad);
        }
        if let Some(r) = cadcraft_doc::rack_of(e) {
            return super::rackprops::section(ui, sel, &r, bad);
        }
        if let Some(w) = cadcraft_doc::walk_of(e) {
            return super::walkprops::section(ui, sel, &w, bad);
        }
        if let Some(g) = cadcraft_doc::pergola_of(e) {
            return pergola_section(ui, sel, &g, bad);
        }
        if let Some(f) = cadcraft_doc::frame_of(e) {
            return super::frameprops::section(ui, sel, &f, bad);
        }
        if let Some(c) = cadcraft_doc::curtain_of(e) {
            return super::curtainprops::section(ui, sel, &c, bad);
        }
        if let Some(f) = cadcraft_doc::fence_of(e) {
            return super::fenceprops::section(ui, sel, &f, bad);
        }
        if let Some(g) = cadcraft_doc::gate_of(e) {
            return super::gateprops::section(ui, sel, &g, bad);
        }
        if let Some(r) = cadcraft_doc::roof_of(e) {
            return roof_section(ui, sel, &r, bad);
        }
        if let Some(f) = cadcraft_doc::pv_array_of(e) {
            return pv_section(ui, d, sel, &f, bad);
        }
    }
    let structs: Vec<_> = sel.iter().filter_map(|h| d.entity(*h).and_then(|e| struct_of(e))).collect();
    if !structs.is_empty() && structs.len() == sel.len() {
        return struct_section(ui, sel, &structs, bad);
    }
    None
}

/// The line tags a pipe riser can be given.
const RISER_TAGS: [(&str, &str); 11] = [
    ("CHW-S", "Chilled water supply"),
    ("CHW-R", "Chilled water return"),
    ("HW-S", "Hot water supply"),
    ("HW-R", "Hot water return"),
    ("CO-S", "Change-over supply"),
    ("CO-R", "Change-over return"),
    ("COND", "Condensate drain"),
    ("REF-L", "Refrigerant liquid line"),
    ("REF-G", "Refrigerant gas line"),
    ("REF", "Refrigerant link (liquid + gas)"),
    ("REF-HR", "Refrigerant link, heat recovery (3 tubes)"),
];

/// A line tag with what it stands for, as the menus of the riser show it ("CHW-S  Chilled water supply").
fn line_label(tag: &str) -> String {
    match RISER_TAGS.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag)) {
        Some((t, name)) => format!("{t}  {}", crate::i18n::t(name)),
        None => tag.to_string(),
    }
}

/// The sub-network the selected runs are named into (a link, a branch), listed with its length in the take-off (empty takes them out), and its colour,
/// chosen as a layer's (none: the network's); `cmd` edits them.
fn subnetwork_rows(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], runs: Vec<(String, Option<String>)>, action: &mut Action) {
    let edit = |key: &str, value: Value| Some((cmd, json!({ "handles": ids, key: value })));
    let sub = shared(&runs.iter().map(|r| r.0.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Sub-network", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("subnetwork", cmd, ids)), sub.clone()).filter(|n| n != VARIES && n.trim() != sub.trim()) {
            *action = edit("subnetwork", json!(n.trim()));
        }
    });
    if sub.is_empty() || sub == VARIES {
        return;
    }
    let own = shared(&runs.iter().map(|r| r.1.clone()).collect::<Vec<_>>()).flatten();
    prop_row(ui, "Sub-network colour", |ui| {
        let id = ui.scope_id().with(("subnetwork_colour", cmd, ids));
        let width = (ui.available_width() - 30.0).max(60.0);
        let rgb = own.as_deref().and_then(cadcraft_doc::parse_hex_colour).map(|(r, g, b)| cadcraft_color::Rgb(r, g, b));
        let picked = match rgb {
            Some(rgb) => crate::layers::color_button(ui, id, cadcraft_color::Color::True(rgb), false, width),
            None => crate::layers::color_button_resolved(
                ui,
                id,
                cadcraft_color::Color::ByLayer,
                cadcraft_color::Rgb(255, 255, 255),
                "Network colour",
                false,
                width,
            ),
        };
        if let Some(c) = picked {
            let cadcraft_color::Rgb(r, g, b) = c.resolve(cadcraft_color::Color::WHITE, cadcraft_color::Color::WHITE);
            *action = edit("subnetworkColour", json!(format!("#{r:02x}{g:02x}{b:02x}")));
        }
        if own.is_some() && ui.small_button("×").on_hover_text(crate::i18n::t("Back to the network colour")).clicked() {
            *action = edit("subnetworkColour", Value::Null);
        }
    });
}

/// The rows of the network a pipe is on: its name (typed, it is the name of the whole network), and the colour and the line type of the
/// network's style. The colour is chosen from the palette, and shown as a swatch.
fn network_rows(ui: &mut egui::Ui, ids: &[String], networks: Vec<String>, styles: &[cadcraft_doc::NetworkStyle], action: &mut Action) {
    let name = shared(&networks).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Network", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("network_name", ids)), name.clone()).filter(|n| n != VARIES && n.trim() != name.trim()) {
            *action = Some(("pipeedit", json!({ "handles": ids, "network": n })));
        }
    });
    let Some(style) = styles.iter().find(|st| cadcraft_doc::same_network(&st.name, &name)) else { return };
    let style_edit = |key: &str, value: Value| Some(("pipenetwork", json!({ "style": { "name": style.name, key: value } })));
    prop_row(ui, "Network colour", |ui| {
        // A swatch of the colour, then the menu of the palette.
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, egui::Color32::from_rgb(style.color[0], style.color[1], style.color[2]));
        let shown = cadcraft_doc::NETWORK_PALETTE.iter().find(|(_, c)| *c == style.color).map_or("Custom", |(n, _)| n);
        if let Some(chosen) = pick_menu(ui, crate::i18n::t(shown), cadcraft_doc::NETWORK_PALETTE.iter().map(|(n, _)| (*n).to_string())) {
            *action = style_edit("color", json!(chosen));
        }
    });
    prop_row(ui, "Network line type", |ui| {
        let shown = cadcraft_doc::NETWORK_LINETYPES.iter().find(|(n, _)| *n == style.linetype).map_or(style.linetype.as_str(), |(_, w)| w);
        let items: Vec<(&'static str, &'static str)> = cadcraft_doc::NETWORK_LINETYPES.iter().map(|(n, w)| (*n, *w)).collect();
        if let Some(lt) = choice(ui, shown, &items) {
            *action = style_edit("linetype", json!(lt));
        }
    });
}

/// How risers are turned about the centre of their shaft, degrees.
fn riser_turn_row(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], cmd: &'static str, bad: &mut Option<String>, action: &mut Action) {
    let turns = sel.iter().map(|h| d.riser_rotation(*h).map(f64::to_degrees)).collect();
    elec_number(ui, (cmd, "Rotation (degrees)", "rotation", false), &handles(sel), turns, bad, action);
}

/// The Properties group of pipe risers: their name, direction and height, and the lines each holds (its size, and what it carries to
/// the other floors), with what sizing found; lines are added and removed.
fn pipe_riser_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], rs: &[PipeRiserParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("piperiseredit", json!({ "handles": ids, key: value })));
    group(ui, "Pipe Riser");
    let name = shared(&rs.iter().map(|r| r.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("riser_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    let up = shared(&rs.iter().map(|r| r.up).collect::<Vec<_>>());
    prop_row(ui, "Direction", |ui| {
        let shown = up.map_or(VARIES, |u| if u { "Up" } else { "Down" });
        if let Some(k) = choice(ui, shown, &[("up", "Up"), ("down", "Down")]) {
            action = edit("up", json!(k == "up"));
        }
    });
    elec_number(ui, ("piperiseredit", "Height (mm)", "height", true), &ids, rs.iter().map(|r| r.height_mm).collect(), bad, &mut action);
    riser_turn_row(ui, d, sel, "piperiseredit", bad, &mut action);
    // The lines of one riser: their size, and what they carry to the other floors.
    let [r] = rs else { return action };
    for (i, line) in r.lines.iter().enumerate() {
        let n = i + 1;
        let pipe = line.pipe(r.units);
        let tag = pipe.tag();
        let line_edit = |key: &str, value: Value| Some(("piperiseredit", json!({ "handles": ids, "line": { "index": n, key: value } })));
        // Sizes: a steel pipe in millimetres, a refrigerant tube in inches (3/8, 1 1/8) or millimetres.
        let tubes: Vec<(&str, &str, f64)> = if line.service.is_refrigerant() {
            let mut v = vec![("dn", "liquid", line.dn_mm)];
            if line.service.has_gas_tube() {
                v.push(("gas", if line.service == cadcraft_doc::PipeService::RefrigerantTriple { "suction gas" } else { "gas" }, line.gas_dn_mm));
            }
            if line.service == cadcraft_doc::PipeService::RefrigerantTriple {
                v.push(("hpGas", "HP/LP gas", line.gas2_dn_mm));
            }
            v
        } else {
            vec![("dn", "size", line.dn_mm)]
        };
        for (key, what, value) in tubes {
            let label = crate::tf!("Line {n} {tag}: {what}", n = n, tag = tag, what = crate::i18n::t(what));
            let shown = if line.service.is_refrigerant() { cadcraft_doc::refrigerant_size_label(value).replace('"', "") } else { format!("{value}") };
            prop_row(ui, &label, |ui| {
                if let Some(t) = edit_field(ui, ui.scope_id().with(("riser_size", n, key, &ids)), shown).filter(|t| !t.trim().is_empty()) {
                    if line.service.is_refrigerant() {
                        if cadcraft_doc::parse_refrigerant_size(&t).is_some() {
                            action = line_edit(key, json!(t));
                        } else {
                            *bad = Some(t);
                        }
                    } else if let Some(mm) = number(Some(t), bad) {
                        action = line_edit(key, json!(mm));
                    }
                }
            });
        }
        // The way the line goes through this level: chosen for each line (a drain always goes down).
        let direction_label = crate::tf!("Line {n} {tag}: direction", n = n, tag = tag);
        prop_row(ui, &direction_label, |ui| {
            if line.service == cadcraft_doc::PipeService::Condensate {
                read_only(ui, crate::i18n::t("Goes down (a drain)"));
                return;
            }
            let shown = match line.goes_up {
                Some(true) => "Goes up",
                Some(false) => "Goes down",
                None if line.flows_up(r.up) => "Auto (goes up)",
                None => "Auto (goes down)",
            };
            let items = [("up", "Goes up"), ("down", "Goes down"), ("auto", "Auto")];
            if let Some(d) = choice(ui, shown, &items) {
                action = line_edit("direction", json!(d));
            }
        });
        let unit = match line.service {
            cadcraft_doc::PipeService::Condensate => "l/h",
            s if s.is_refrigerant() => "index",
            s => s.load_unit(),
        };
        let label = crate::tf!("Line {n} {tag}: carried to the other floors ({unit})", n = n, tag = tag, unit = unit);
        let incoming = line.incoming.map_or(String::new(), |v| format!("{v}"));
        prop_row(ui, &label, |ui| {
            if let Some(t) = edit_field(ui, ui.scope_id().with(("riser_incoming", n, &ids)), incoming) {
                if t.trim().is_empty() {
                    action = line_edit("incoming", Value::Null);
                } else if let Some(v) = number(Some(t), bad) {
                    action = line_edit("incoming", json!(v));
                }
            }
        });
        if let (Some(load), Some(flow)) = (line.load, line.flow_m3h) {
            let label = crate::tf!("Line {n} {tag}: carried here", n = n, tag = tag);
            let text = if line.service == cadcraft_doc::PipeService::Condensate {
                format!("{load:.0} l/h")
            } else {
                format!("{load:.0} kW, {flow:.2} m³/h")
            };
            prop_row(ui, &label, |ui| read_only(ui, &text));
        }
    }
    prop_row(ui, "Lines", |ui| {
        if let Some(tag) = pick_menu(ui, crate::i18n::t("Add a line"), RISER_TAGS.iter().map(|(t, _)| line_label(t))) {
            action = edit("addLines", json!([tag.split_whitespace().next().unwrap_or_default()]));
        }
        let names: Vec<String> = r.lines.iter().enumerate().map(|(i, l)| format!("{} {}", i + 1, line_label(l.pipe(r.units).tag()))).collect();
        let removed =
            pick_menu(ui, crate::i18n::t("Remove a line"), names).and_then(|c| c.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()));
        if let Some(n) = removed {
            action = edit("removeLine", json!(n));
        }
    });
    action
}

/// The "Altitude of the underside (m)" row of an element that has one (stored in mm): empty clears it.
fn altitude_row(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], values: Vec<Option<f64>>, bad: &mut Option<String>, action: &mut Action) {
    let metres = values.iter().map(|v| v.map(|b| b / 1000.0)).collect();
    elec_number(ui, (cmd, "Altitude of the underside (m)", "altitude", true), ids, metres, bad, action);
}

/// A text field of the electrical groups: what the objects share (or varies), and the command a change asks for.
pub(super) fn elec_text(ui: &mut egui::Ui, cmd: &'static str, label: &str, key: &str, ids: &[String], values: Vec<String>, action: &mut Action) {
    let v = shared(&values).unwrap_or_else(|| VARIES.into());
    prop_row(ui, label, |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("elec_text", key, ids)), v).filter(|t| t != VARIES) {
            *action = Some((cmd, json!({ "handles": ids, key: t.trim() })));
        }
    });
}

/// A number field; empty clears it when `clearable`. A length is shown and typed in the plan's unit.
pub(super) fn elec_number(
    ui: &mut egui::Ui,
    (cmd, label, key, clearable): (&'static str, &str, &str, bool),
    ids: &[String],
    values: Vec<Option<f64>>,
    bad: &mut Option<String>,
    action: &mut Action,
) {
    let texts: Vec<String> = values.iter().map(|v| v.map_or(String::new(), |f| lengths::text(ui, label, f))).collect();
    let v = shared(&texts).unwrap_or_else(|| VARIES.into());
    data_row(ui, &lengths::label(ui, label), |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("elec_number", key, ids)), v).filter(|t| t != VARIES) {
            if t.trim().is_empty() {
                if clearable {
                    *action = Some((cmd, json!({ "handles": ids, key: Value::Null })));
                }
            } else if let Some(n) = lengths::read(ui, label, Some(t), bad) {
                *action = Some((cmd, json!({ "handles": ids, key: n })));
            }
        }
    });
}

/// The noise objects make themselves (`noise`) or take off (`attenuation`), typed from the maker's sheet: eight numbers, or nothing.
fn noise_row(
    ui: &mut egui::Ui,
    (cmd, key): (&'static str, &str),
    ids: &[String],
    values: Vec<Option<[f64; 8]>>,
    bad: &mut Option<String>,
    action: &mut Action,
) {
    let label = if key == "noise" { "Own noise (dB, 63 to 8000 Hz)" } else { "Attenuation (dB, 63 to 8000 Hz)" };
    let texts: Vec<String> = values.iter().map(|v| v.map_or(String::new(), |n| n.map(|x| x.to_string()).join(" "))).collect();
    let v = shared(&texts).unwrap_or_else(|| VARIES.into());
    prop_row(ui, label, |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with((key, ids)), v).filter(|t| t != VARIES) {
            match crate::noisetab::eight(&t) {
                Ok(n) => *action = Some((cmd, json!({ "handles": ids, key: n }))),
                Err(e) => *bad = Some(e),
            }
        }
    });
}

/// The Properties group of furniture and appliances: their model, name, size, altitude and power.
fn furniture_section(ui: &mut egui::Ui, sel: &[Handle], fs: &[cadcraft_doc::FurnitureParams], bad: &mut Option<String>) -> Action {
    const CMD: &str = "furnitureedit";
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Furniture");
    let model = shared(&fs.iter().map(|f| f.model.clone()).collect::<Vec<_>>());
    prop_row(ui, "Type", |ui| {
        let shown = model.as_deref().and_then(cadcraft_doc::furniture_model).map_or(VARIES, |m| m.label);
        // The models by group, a submenu each.
        ui.menu_button(crate::i18n::t(shown), |ui| {
            for g in cadcraft_doc::furniture_groups() {
                ui.menu_button(crate::i18n::t(g), |ui| {
                    for m in cadcraft_doc::furniture_models().iter().filter(|m| m.group == *g) {
                        if ui.button(crate::i18n::t(m.label)).clicked() {
                            action = Some((CMD, json!({ "handles": ids, "model": m.id })));
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    elec_text(ui, CMD, "Name", "name", &ids, fs.iter().map(|f| f.name.clone()).collect(), &mut action);
    // Mirrored: a sofa's chaise longue on the other side (ticked only when all of them are).
    prop_row(ui, "Mirrored (other side)", |ui| {
        let mut on = fs.iter().all(|f| f.mirrored);
        if ui.checkbox(&mut on, "").changed() {
            action = Some((CMD, json!({ "handles": ids, "mirror": on })));
        }
    });
    elec_number(ui, (CMD, "Width (mm)", "width", false), &ids, fs.iter().map(|f| Some(f.width_mm)).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Depth (mm)", "depth", false), &ids, fs.iter().map(|f| Some(f.depth_mm)).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Height (mm)", "height", false), &ids, fs.iter().map(|f| Some(f.height_mm)).collect(), bad, &mut action);
    altitude_row(ui, CMD, &ids, fs.iter().map(|f| f.bottom_mm).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Power (W)", "power", true), &ids, fs.iter().map(|f| f.power_w).collect(), bad, &mut action);
    action
}

/// The Properties group of sanitary fixtures: their type, name, size, drain, flows and altitude.
fn sanitary_section(ui: &mut egui::Ui, sel: &[Handle], fs: &[cadcraft_doc::SanitaryParams], bad: &mut Option<String>) -> Action {
    use cadcraft_doc::{PipeService, SanitaryKind};
    const CMD: &str = "fixtureedit";
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Sanitary Fixture");
    let kind = shared(&fs.iter().map(|f| f.kind).collect::<Vec<_>>());
    prop_row(ui, "Type", |ui| {
        let all: Vec<(&'static str, &'static str)> = SanitaryKind::ALL.iter().map(|k| (k.name(), super::plumbing::sanitary_kind_label(*k))).collect();
        if let Some(k) = choice(ui, kind.map_or(VARIES, super::plumbing::sanitary_kind_label), &all) {
            action = Some((CMD, json!({ "handles": ids, "kind": k })));
        }
    });
    elec_text(ui, CMD, "Name", "name", &ids, fs.iter().map(|f| f.name.clone()).collect(), &mut action);
    elec_number(ui, (CMD, "Width (mm)", "width", false), &ids, fs.iter().map(|f| Some(f.width_mm)).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Depth (mm)", "depth", false), &ids, fs.iter().map(|f| Some(f.depth_mm)).collect(), bad, &mut action);
    if let Some(sizes) = kind.map(SanitaryKind::usual_sizes_mm).filter(|s| !s.is_empty()) {
        prop_row(ui, "Usual sizes", |ui| {
            ui.menu_button(crate::i18n::t("Choose..."), |ui| {
                for (w, d) in sizes {
                    if ui.button(lengths::pair(ui, " x ", *w, *d)).clicked() {
                        action = Some((CMD, json!({ "handles": ids, "width": w, "depth": d })));
                        ui.close();
                    }
                }
            });
        });
    }
    if fs.iter().all(|f| f.kind == SanitaryKind::WaterHeater) {
        let litres = |l: Option<f64>| l.map_or_else(|| "-".to_string(), |l| format!("{l:.0} l"));
        prop_row(ui, "Volume", |ui| {
            let shown = shared(&fs.iter().map(|f| f.volume_l).collect::<Vec<_>>()).map_or_else(|| VARIES.into(), litres);
            egui::ComboBox::from_id_salt("water_heater_volume").selected_text(shown).show_ui(ui, |ui| {
                for t in cadcraft_doc::HOT_WATER_TANKS {
                    let label = format!("{} - \u{d8}{:.0} x {:.0} mm - {} kW", litres(Some(t.litres)), t.diameter_mm, t.height_mm, t.power_kw);
                    if ui.selectable_label(fs.iter().all(|f| f.volume_l == Some(t.litres)), label).clicked() {
                        action = Some((CMD, json!({ "handles": ids, "volume": t.litres })));
                    }
                }
            });
        });
    }
    let drain = shared(&fs.iter().map(|f| f.drain).collect::<Vec<_>>());
    let drain_label = |d: Option<PipeService>| d.map_or("None", super::pipe_service_label);
    prop_row(ui, "Drain", |ui| {
        let items = [("wasteWater", "Waste water (EU)"), ("soilWater", "Soil water (EV)"), ("rainWater", "Rain water (EP)"), ("none", "None")];
        if let Some(v) = choice(ui, drain.map_or(VARIES, drain_label), &items) {
            action = Some((CMD, json!({ "handles": ids, "drain": if v == "none" { Value::Null } else { json!(v) } })));
        }
    });
    elec_number(ui, (CMD, "Drain diameter (mm)", "drainDn", false), &ids, fs.iter().map(|f| Some(f.drain_dn_mm)).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Cold water (l/s)", "cold", true), &ids, fs.iter().map(|f| f.cold_ls).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Hot water (l/s)", "hot", true), &ids, fs.iter().map(|f| f.hot_ls).collect(), bad, &mut action);
    altitude_row(ui, CMD, &ids, fs.iter().map(|f| f.bottom_mm).collect(), bad, &mut action);
    action
}

/// The Properties group of control devices: tag, the controller it is wired to, what it serves, its circuit, and what a controller offers.
fn control_section(ui: &mut egui::Ui, sel: &[Handle], cs: &[cadcraft_doc::ControlParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Control Device");
    if let Some(k) = shared(&cs.iter().map(|c| c.kind).collect::<Vec<_>>()) {
        prop_row(ui, "Type", |ui| read_only(ui, k.name()));
    }
    const CMD: &str = "controledit";
    elec_text(ui, CMD, "Tag", "name", &ids, cs.iter().map(|c| c.name.clone()).collect(), &mut action);
    elec_text(ui, CMD, "Wired to controller", "controller", &ids, cs.iter().map(|c| c.controller.clone()).collect(), &mut action);
    elec_text(ui, CMD, "Serves", "served", &ids, cs.iter().map(|c| c.served.clone()).collect(), &mut action);
    elec_text(ui, CMD, "Circuit", "circuit", &ids, cs.iter().map(|c| c.circuit.clone()).collect(), &mut action);
    elec_text(ui, CMD, "Address", "address", &ids, cs.iter().map(|c| c.address.clone()).collect(), &mut action);
    if cs.iter().all(|c| c.kind.is_automation()) {
        elec_text(ui, CMD, "Bus", "bus", &ids, cs.iter().map(|c| c.bus.clone()).collect(), &mut action);
        elec_text(ui, CMD, "Bus protocol", "protocol", &ids, cs.iter().map(|c| c.protocol.clone()).collect(), &mut action);
    }
    elec_number(ui, (CMD, "Setpoint", "setpoint", true), &ids, cs.iter().map(|c| c.setpoint).collect(), bad, &mut action);
    elec_number(ui, (CMD, "Height (mm)", "height", false), &ids, cs.iter().map(|c| Some(c.height_mm)).collect(), bad, &mut action);
    if cs.iter().all(|c| matches!(c.kind, cadcraft_doc::ControlKind::Controller | cadcraft_doc::ControlKind::IoModule)) {
        for (label, key, get) in [
            ("Analogue inputs offered", "ai", (|c: &cadcraft_doc::ControlParams| c.capacity.ai) as fn(&cadcraft_doc::ControlParams) -> u32),
            ("Analogue outputs offered", "ao", |c| c.capacity.ao),
            ("Digital inputs offered", "di", |c| c.capacity.di),
            ("Digital outputs offered", "do", |c| c.capacity.dout),
        ] {
            elec_number(ui, (CMD, label, key, false), &ids, cs.iter().map(|c| Some(f64::from(get(c)))).collect(), bad, &mut action);
        }
    }
    action
}

/// The Properties group of electrical devices: tag, circuit, power, flux, height and, for a board, its underside, its size and its main breaker.
fn device_section(ui: &mut egui::Ui, sel: &[Handle], ds: &[cadcraft_doc::DeviceParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Electrical Device");
    if let Some(k) = shared(&ds.iter().map(|d| d.kind).collect::<Vec<_>>()) {
        prop_row(ui, "Type", |ui| read_only(ui, k.name()));
    }
    elec_text(ui, "elecedit", "Tag", "name", &ids, ds.iter().map(|d| d.name.clone()).collect(), &mut action);
    elec_text(ui, "elecedit", "Circuit", "circuit", &ids, ds.iter().map(|d| d.circuit.clone()).collect(), &mut action);
    elec_text(ui, "elecedit", "Address", "address", &ids, ds.iter().map(|d| d.address.clone()).collect(), &mut action);
    let power = if ds.iter().any(|d| d.outlets().0 > 1) { "Power of each outlet (W)" } else { "Power (W)" };
    elec_number(ui, ("elecedit", power, "power", false), &ids, ds.iter().map(|d| Some(d.power_w)).collect(), bad, &mut action);
    if ds.iter().all(|d| d.kind.is_outlet_block()) {
        elec_number(
            ui,
            ("elecedit", "Power outlets", "outlets", true),
            &ids,
            ds.iter().map(|d| Some(d.outlets().0.into())).collect(),
            bad,
            &mut action,
        );
        elec_number(
            ui,
            ("elecedit", "Network outlets", "dataOutlets", true),
            &ids,
            ds.iter().map(|d| Some(d.outlets().1.into())).collect(),
            bad,
            &mut action,
        );
    }
    if ds.iter().all(|d| d.kind.is_light()) {
        elec_number(ui, ("elecedit", "Flux (lm)", "flux", true), &ids, ds.iter().map(|d| d.flux_lm).collect(), bad, &mut action);
    }
    let board = ds.iter().all(|d| d.kind == cadcraft_doc::DeviceKind::Panel);
    let boxed = ds.iter().all(|d| d.kind.default_box_mm().is_some());
    let height = if boxed { "Underside height (mm)" } else { "Height (mm)" };
    elec_number(ui, ("elecedit", height, "height", false), &ids, ds.iter().map(|d| Some(d.height_mm)).collect(), bad, &mut action);
    if boxed {
        let names = if board {
            ["Board height (mm)", "Board width (mm)", "Board depth (mm)"]
        } else {
            ["Box height (mm)", "Box width (mm)", "Box depth (mm)"]
        };
        for (label, key, get) in [
            (names[0], "boardHeight", (|d: &cadcraft_doc::DeviceParams| d.board_mm().0) as fn(&cadcraft_doc::DeviceParams) -> f64),
            (names[1], "boardWidth", |d| d.board_mm().1),
            (names[2], "boardDepth", |d| d.board_mm().2),
        ] {
            elec_number(ui, ("elecedit", label, key, false), &ids, ds.iter().map(|d| Some(get(d))).collect(), bad, &mut action);
        }
    }
    if board {
        elec_number(ui, ("elecedit", "Main breaker (A)", "supply", true), &ids, ds.iter().map(|d| d.supply_a).collect(), bad, &mut action);
    }
    // An inverter's inputs, from its data sheet: the strings are checked against them.
    let inputs: Vec<cadcraft_doc::PvInput> = ds.iter().filter_map(cadcraft_doc::DeviceParams::pv_input).collect();
    if inputs.len() == ds.len() {
        for (label, key, get) in [
            ("Highest input voltage (V)", "pvMaxV", (|i: &cadcraft_doc::PvInput| i.max_v) as fn(&cadcraft_doc::PvInput) -> f64),
            ("Tracking from (V)", "pvMpptMin", |i| i.mppt_min_v),
            ("Tracking up to (V)", "pvMpptMax", |i| i.mppt_max_v),
            ("Highest input current (A)", "pvIscMax", |i| i.isc_max_a),
            ("Inputs (MPPT)", "pvInputs", |i| f64::from(i.mppts)),
        ] {
            elec_number(ui, ("elecedit", label, key, false), &ids, inputs.iter().map(|i| Some(get(i))).collect(), bad, &mut action);
        }
    }
    action
}

/// From how many cables of a use their menu is split by their conductors.
const LONG_CABLE_LIST: usize = 12;

/// The name of a cable type as it is shown: the word before its cable translated.
fn cable_type_label(name: &str) -> String {
    match name.split_once(' ') {
        Some((word @ ("Power" | "Aluminium"), rest)) => format!("{} {rest}", crate::i18n::t(word)),
        _ => name.to_string(),
    }
}

/// The label of a use of cables, in the cable type menu.
fn usage_label(u: cadcraft_doc::CableUsage) -> &'static str {
    use cadcraft_doc::CableUsage::{Bus, Data, Earth, Lighting, Power, Remote, Safety, Solar};
    match u {
        Power => "Power",
        Lighting => "Lighting",
        Data => "Data",
        Safety => "Safety",
        Bus => "Control bus",
        Remote => "Remote control",
        Earth => "Earth",
        Solar => "Solar",
    }
}

/// The Properties group of cables: circuit, use, section, protection and the conditions of the laying.
fn cable_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], cs: &[cadcraft_doc::CableParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Cable");
    elec_text(ui, "elecedit", "Circuit", "circuit", &ids, cs.iter().map(|c| c.circuit.clone()).collect(), &mut action);
    // Unticked: the cables are drawn without their label (ticked only when all of them show it).
    let shown = cs.iter().all(|c| !c.hide_label);
    prop_row(ui, "Show the label", |ui| {
        let mut on = shown;
        if ui.checkbox(&mut on, "").changed() {
            action = Some(("elecedit", json!({ "handles": ids, "label": on })));
        }
    });
    let below = shared(&cs.iter().map(|c| c.label_below).collect::<Vec<_>>());
    prop_row(ui, "Label position", |ui| {
        let shown = below.map_or(VARIES, |b| if b { "Below the cable" } else { "Above the cable" });
        if let Some(k) = choice(ui, shown, &[("above", "Above the cable"), ("below", "Below the cable")]) {
            action = Some(("elecedit", json!({ "handles": ids, "labelSide": k })));
        }
    });
    let arc = shared(&cs.iter().map(|c| c.arc).collect::<Vec<_>>());
    prop_row(ui, "Drawn as an arc", |ui| {
        let mut on = arc.unwrap_or(false);
        if ui.checkbox(&mut on, "").changed() {
            action = Some(("elecedit", json!({ "handles": ids, "arc": on })));
        }
    });
    let usage = shared(&cs.iter().map(|c| c.usage.name().to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Use", |ui| {
        if let Some(u) = pick_menu(ui, crate::i18n::t(&usage), cadcraft_doc::CableUsage::ALL.iter().map(|u| u.name().to_string())) {
            action = Some(("elecedit", json!({ "handles": ids, "usage": u })));
        }
    });
    let phases = shared(&cs.iter().map(|c| c.phases.name().to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Phases", |ui| {
        if let Some(u) = pick_menu(ui, crate::i18n::t(&phases), cadcraft_doc::ElecPhases::ALL.iter().map(|u| u.name().to_string())) {
            action = Some(("elecedit", json!({ "handles": ids, "phases": u })));
        }
    });
    let laying = shared(&cs.iter().map(|c| c.laying.name().to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Laying (B, C, E, F)", |ui| {
        if let Some(u) = pick_menu(ui, &laying, cadcraft_doc::ElecLaying::ALL.iter().map(|u| u.name().to_string())) {
            action = Some(("elecedit", json!({ "handles": ids, "laying": u })));
        }
    });
    // The section is the cable as it is written: "3G1.5", "5G2.5", "2x0.75 blindé", or a section alone; empty is to be sized.
    let written = shared(&cs.iter().map(|c| c.spec_text()).collect::<Vec<_>>());
    prop_row(ui, "Section or cable (3G1.5, 2x0.75…)", |ui| {
        let shown = written.clone().unwrap_or_else(|| VARIES.into());
        if let Some(t) = edit_field(ui, ui.scope_id().with(("cable_spec", &ids)), shown).filter(|t| t != VARIES) {
            action = Some(("elecedit", json!({ "handles": ids, "section": if t.trim().is_empty() { Value::Null } else { json!(t.trim()) } })));
        }
    });
    // The library: a cable type gives its cable (and its use); the cable of this one can be kept under a name for other cables.
    // Typed in: the name of a cable type of the library gives that type, anything else is the cable as written (as in the section's box).
    prop_row(ui, "Cable type", |ui| {
        let shown = written.clone().unwrap_or_else(|| VARIES.into());
        let field = ui.scope_id().with(("cable_type_typed", &ids));
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - 30.0).max(60.0));
            if let Some(t) = edit_field(ui, field, shown).map(|t| t.trim().to_string()).filter(|t| t != VARIES) {
                let known = d.available_cable_types().into_iter().find(|c| c.name.eq_ignore_ascii_case(&t)).map(|c| c.name);
                action = Some(match known {
                    Some(name) => ("elecedit", json!({ "handles": ids, "cableType": name })),
                    None => ("elecedit", json!({ "handles": ids, "section": if t.is_empty() { Value::Null } else { json!(t) } })),
                });
            }
        });
        ui.menu_button("▾", |ui| {
            let types = d.available_cable_types();
            for usage in cadcraft_doc::CableUsage::ALL {
                let of_use: Vec<_> = types.iter().filter(|t| t.usage == Some(usage)).collect();
                if of_use.is_empty() {
                    continue;
                }
                ui.menu_button(crate::i18n::t(usage_label(usage)), |ui| {
                    let mut row = |ui: &mut egui::Ui, t: &cadcraft_doc::CableType| {
                        if ui.button(cable_type_label(&t.name)).on_hover_text(t.spec.text()).clicked() {
                            action = Some(("elecedit", json!({ "handles": ids, "cableType": t.name })));
                            ui.close();
                        }
                    };
                    // A long list by its conductors: 3G, 4G, 5G, aluminium.
                    let head =
                        |t: &cadcraft_doc::CableType| t.name.split_inclusive('G').next().filter(|h| h.len() < t.name.len()).map(str::to_string);
                    let mut heads: Vec<String> = Vec::new();
                    for h in of_use.iter().filter_map(|t| head(t)) {
                        if of_use.len() > LONG_CABLE_LIST && !heads.contains(&h) {
                            heads.push(h);
                        }
                    }
                    for h in &heads {
                        ui.menu_button(cable_type_label(h), |ui| of_use.iter().filter(|t| head(t).as_ref() == Some(h)).for_each(|t| row(ui, t)));
                    }
                    of_use.iter().filter(|t| head(t).is_none_or(|h| !heads.contains(&h))).for_each(|t| row(ui, t));
                });
            }
        });
    });
    if let (Some(spec), Some(first)) = (written.as_deref().and_then(cadcraft_doc::parse_cable_spec), cs.first()) {
        prop_row(ui, "Save as cable type", |ui| {
            if let Some(name) = edit_field(ui, ui.scope_id().with(("cable_type_save", &ids)), String::new()).filter(|n| !n.trim().is_empty()) {
                action = Some((
                    "cabletypeadd",
                    json!({ "name": name.trim(), "spec": spec.text(), "usage": first.usage.name(), "conductor": first.conductor.name() }),
                ));
            }
        });
    }
    elec_number(ui, ("elecedit", "Breaker (A)", "protection", true), &ids, cs.iter().map(|c| c.protection_a).collect(), bad, &mut action);
    elec_number(ui, ("elecedit", "Power factor", "cosPhi", false), &ids, cs.iter().map(|c| Some(c.cos_phi)).collect(), bad, &mut action);
    elec_number(ui, ("elecedit", "Ambient (°C)", "ambient", false), &ids, cs.iter().map(|c| Some(c.ambient_c)).collect(), bad, &mut action);
    elec_number(
        ui,
        ("elecedit", "Circuits laid together", "grouped", false),
        &ids,
        cs.iter().map(|c| Some(f64::from(c.grouped))).collect(),
        bad,
        &mut action,
    );
    elec_number(ui, ("elecedit", "Extra length (m)", "extra", false), &ids, cs.iter().map(|c| Some(c.extra_m)).collect(), bad, &mut action);
    subnetwork_rows(ui, "elecedit", &ids, cs.iter().map(|c| (c.subnetwork.clone(), c.subnetwork_colour.clone())).collect(), &mut action);
    let len: f64 = cs.iter().map(|c| c.length_m()).sum();
    lengths::shown(ui, "Length (m)", len * 1000.0);
    action
}

/// The Properties group of pipework parts: their tag, size, volume, power, flow and head, their outlets and their connections.
fn part_section(ui: &mut egui::Ui, sel: &[Handle], ps: &[PartParams], library: &[cadcraft_doc::PartEntry], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("pipepartedit", json!({ "handles": ids, key: value })));
    group(ui, "Pipework Part");
    let name = shared(&ps.iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Tag", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("part_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    // The model: the others of the same kind are one click away, as the type of an air handling unit is.
    let kind = shared(&ps.iter().map(|p| p.kind).collect::<Vec<_>>());
    let model = shared(&ps.iter().map(|p| p.model.to_string()).collect::<Vec<String>>());
    let on = shared(&ps.iter().map(|p| p.network.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Network", |ui| read_only(ui, if on.is_empty() { "—" } else { &on }));
    prop_row(ui, "Model", |ui| {
        let fr = crate::i18n::current_language().starts_with("fr");
        let name_of = |m: &cadcraft_doc::PartEntry| if fr { m.name_fr.clone() } else { m.name.clone() };
        let same: Vec<_> = kind.map(|k| library.iter().filter(|m| m.kind() == k).cloned().collect()).unwrap_or_else(Vec::new);
        let shown = match &model {
            Some(m) if !m.is_empty() => same.iter().find(|x| x.name == *m).map_or_else(|| m.clone(), name_of),
            Some(_) => "—".to_string(),
            None => VARIES.to_string(),
        };
        // The model is told by its name: either language is understood.
        if let Some(chosen) = pick_menu(ui, &shown, same.iter().map(name_of)) {
            action = edit("model", json!(chosen));
        }
    });
    if ps.iter().all(|p| p.kind.takes_insulation()) {
        let lagging = ps.iter().map(|p| Some(p.insulation_mm)).collect();
        elec_number(ui, ("pipepartedit", "Insulation (mm)", "insulation", false), &ids, lagging, bad, &mut action);
    }
    // Numbers that may be left empty (not known): a number sets, empty clears.
    for (label, key, get) in [
        ("Nominal diameter (mm)", "dn", (|p: &PartParams| p.dn_mm) as fn(&PartParams) -> Option<f64>),
        ("Volume (l)", "volume", |p| p.volume_l),
        ("Power (kW)", "power", |p| p.power_kw),
        ("Flow (m³/h)", "flow", |p| p.flow_m3h),
        ("Head (kPa)", "head", |p| p.head_kpa),
        ("Weight (kg)", "weight", |p| p.weight_kg),
        ("Pressure loss (kPa)", "loss", |p| p.loss_kpa),
        ("Kvs (m³/h)", "kvs", |p| p.kvs),
        ("Equivalent length (m)", "equivalentLength", |p| p.equivalent_length_m),
        ("Loss coefficient ζ", "zeta", |p| p.zeta),
    ] {
        elec_number(ui, ("pipepartedit", label, key, true), &ids, ps.iter().map(get).collect(), bad, &mut action);
    }
    // The dimensions, in the order the data sheets give them: height, width (along the pipe), depth.
    group(ui, "Dimensions (H × W × D)");
    for (label, key, get) in [
        ("Height H (mm)", "height", (|p: &PartParams| p.height_mm) as fn(&PartParams) -> Option<f64>),
        ("Width W (mm)", "length", |p| Some(p.length_mm)),
        ("Depth D (mm)", "width", |p| Some(p.width_mm)),
    ] {
        elec_number(ui, ("pipepartedit", label, key, key == "height"), &ids, ps.iter().map(get).collect(), bad, &mut action);
    }
    if ps.iter().any(|p| p.outlets > 0) {
        let outlets = shared(&ps.iter().map(|p| p.outlets.to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Outlets", |ui| {
            if let Some(n) = number(edit_field(ui, ui.scope_id().with(("part_outlets", &ids)), outlets).filter(|t| t != VARIES), bad) {
                action = edit("outlets", json!(n.round()));
            }
        });
    }
    let connections = shared(&ps.iter().map(|p| p.connections.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Connections", |ui| {
        if let Some(c) = edit_field(ui, ui.scope_id().with(("part_connections", &ids)), connections).filter(|c| c != VARIES) {
            action = edit("connections", json!(c));
        }
    });
    altitude_row(ui, "pipepartedit", &ids, ps.iter().map(|p| p.bottom_mm).collect(), bad, &mut action);
    action
}

/// The Properties group of a ceiling grid: name, tile, turn, height of the underside, and what it counts.
pub(super) fn ceiling_section(ui: &mut egui::Ui, sel: &[Handle], c: &cadcraft_doc::CeilingParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, if c.lining.is_some() { "Soffit" } else { "Ceiling" });
    if !sel.is_empty() {
        elec_text(ui, "designedit", "Tag", "name", &ids, vec![c.name.clone()], &mut action);
    }
    if let Some(f) = &c.lining {
        super::trimprops::finish_rows(ui, "designedit", &ids, f, bad, &mut action);
        if !sel.is_empty() {
            elec_number(ui, ("designedit", "Way of the boards (°)", "angle", false), &ids, vec![Some(c.angle_deg)], bad, &mut action);
        }
    } else {
        super::ceilprops::kind_row(ui, &ids, c, &mut action);
    }
    if c.tiled() {
        elec_text(ui, "designedit", "Tile (mm)", "tile", &ids, vec![format!("{:.0}x{:.0}", c.tile_x_mm, c.tile_y_mm)], &mut action);
        if !sel.is_empty() {
            elec_number(ui, ("designedit", "Grid angle (degrees)", "angle", false), &ids, vec![Some(c.angle_deg)], bad, &mut action);
        }
    }
    elec_number(
        ui,
        ("designedit", "Elevation of the underside (m)", "elevation", false),
        &ids,
        vec![Some(c.elevation_mm / 1000.0)],
        bad,
        &mut action,
    );
    if let Some(b) = &c.build {
        super::ceilprops::rows(ui, &ids, (c, b), bad, &mut action);
    }
    if sel.is_empty() {
        return action;
    }
    let t = c.tiles();
    if c.tiled() {
        prop_row(ui, "Tiles", |ui| read_only(ui, &format!("{} + {}", t.whole, t.cut)));
    }
    prop_row(ui, "Area", |ui| read_only(ui, &format!("{:.2} m²", t.area_m2)));
    action
}

/// The Properties group of a stair: name, rise, riser, tread and width, with the risers it needs and whether it is comfortable.
fn stair_section(ui: &mut egui::Ui, sel: &[Handle], st: &cadcraft_doc::StairParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Stair");
    elec_text(ui, "designedit", "Tag", "name", &ids, vec![st.name.clone()], &mut action);
    for (label, key, v) in [
        ("Rise (mm)", "rise", st.rise_mm),
        ("Highest riser (mm)", "riserMax", st.riser_max_mm),
        ("Tread (mm)", "going", st.going_mm),
        ("Width (mm)", "width", st.width_mm),
    ] {
        elec_number(ui, ("designedit", label, key, false), &ids, vec![Some(v)], bad, &mut action);
    }
    elec_number(ui, ("designedit", "Elevation of the foot (m)", "elevation", false), &ids, vec![Some(st.elevation_mm / 1000.0)], bad, &mut action);
    prop_row(ui, "Number of risers", |ui| read_only(ui, &format!("{} x {}", st.risers(), lengths::with_unit(ui, st.riser_mm()))));
    lengths::shown(ui, "Run (mm)", st.run_mm());
    prop_row(ui, "Comfort (2 riser + tread)", |ui| {
        read_only(ui, &format!("{} {}", lengths::with_unit(ui, 2.0 * st.riser_mm() + st.going_mm), if st.comfortable() { "OK" } else { "!" }))
    });
    super::walkprops::stair_rows(ui, &ids, st, bad, &mut action);
    action
}

/// The Properties group of a roof: kind, pitch, direction of the ridge, eaves height, with its areas, rise and ridge.
pub(super) fn roof_section(ui: &mut egui::Ui, sel: &[Handle], r: &cadcraft_doc::RoofParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Roof");
    const CMD: &str = "roofedit";
    if !sel.is_empty() {
        elec_text(ui, CMD, "Tag", "name", &ids, vec![r.name.clone()], &mut action);
    }
    prop_row(ui, "Kind", |ui| {
        let items = [("shed", "Shed"), ("gable", "Gable"), ("hip", "Hip")];
        if let Some(k) = choice(ui, r.kind.name(), &items) {
            action = Some((CMD, json!({ "handles": ids, "kind": k })));
        }
    });
    super::railprops::pitch_row(ui, (CMD, "Pitch", "pitch"), &ids, (r.pitch_deg, r.pitch_unit), &mut action);
    super::railprops::pick_row(ui, (CMD, "Pitch given in", "pitchUnit"), &ids, r.pitch_unit.label(), cadcraft_doc::PitchUnit::ALL, &mut action);
    // Before it is drawn, its first side and its walls are not known yet.
    if !sel.is_empty() {
        elec_number(ui, (CMD, "Ridge direction (°)", "angle", true), &ids, vec![Some(r.angle_deg)], bad, &mut action);
        elec_number(ui, (CMD, "Eaves height (m)", "elevation", true), &ids, vec![Some(r.elevation_mm / 1000.0)], bad, &mut action);
    }
    elec_number(ui, (CMD, "Overhang (mm)", "overhang", false), &ids, vec![Some(r.overhang_mm)], bad, &mut action);
    if !sel.is_empty() {
        let n = r.count();
        prop_row(ui, "Plan area (m²)", |ui| read_only(ui, &format!("{:.2}", n.plan_m2)));
        prop_row(ui, "Slope area (m²)", |ui| read_only(ui, &format!("{:.2}", n.area_m2)));
        lengths::shown(ui, "Rise (m)", n.rise_m * 1000.0);
        lengths::shown(ui, "Ridge length (m)", n.ridge_m * 1000.0);
    }
    if let [h] = sel
        && ui.button(crate::tl!("Add a roof frame under it")).clicked()
    {
        action = Some(("roofframeadd", json!({ "roof": h.hex() })));
    }
    super::trimprops::section(ui, &ids, r, bad, &mut action);
    action
}

/// The Properties group of a photovoltaic field: its module and support, the layout, the slope and the way it faces, with its power and weight.
fn pv_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], f: &cadcraft_doc::PvArrayParams, bad: &mut Option<String>) -> Action {
    use cadcraft_doc::{PV_MODULES, PvSupport};
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Photovoltaic Field");
    const CMD: &str = "pvedit";
    elec_text(ui, CMD, "Tag", "name", &ids, vec![f.name.clone()], &mut action);
    prop_row(ui, "Module", |ui| {
        let items: Vec<(&'static str, &'static str)> = PV_MODULES.iter().map(|m| (m.id, m.name)).collect();
        if let Some(k) = choice_text(ui, f.module.name.clone(), &items) {
            action = Some((CMD, json!({ "handles": ids, "module": k })));
        }
    });
    prop_row(ui, "Support", |ui| {
        let items = [
            ("onroof", PvSupport::OnRoof.name()),
            ("ballast", PvSupport::Ballast.name()),
            ("integrated", PvSupport::Integrated.name()),
            ("ground", PvSupport::Ground.name()),
            ("canopy", PvSupport::Canopy.name()),
            ("facade", PvSupport::Facade.name()),
        ];
        if let Some(k) = choice(ui, f.support.name(), &items) {
            action = Some((CMD, json!({ "handles": ids, "support": k })));
        }
    });
    prop_row(ui, "Layout", |ui| {
        let items = [("portrait", "Portrait"), ("landscape", "Landscape")];
        if let Some(k) = choice(ui, if f.portrait { "Portrait" } else { "Landscape" }, &items) {
            action = Some((CMD, json!({ "handles": ids, "portrait": k == "portrait" })));
        }
    });
    elec_number(ui, (CMD, "Rows", "rows", false), &ids, vec![Some(f64::from(f.rows))], bad, &mut action);
    elec_number(ui, (CMD, "Modules per row", "columns", false), &ids, vec![Some(f64::from(f.columns))], bad, &mut action);
    elec_number(ui, (CMD, "Gap between modules (mm)", "gap", false), &ids, vec![Some(f.gap_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Tilt (°)", "tilt", false), &ids, vec![Some(f.tilt_deg)], bad, &mut action);
    elec_number(ui, (CMD, "Azimuth (°, 180 south)", "azimuth", false), &ids, vec![Some(f.azimuth_deg().round())], bad, &mut action);
    if f.support.in_racks() {
        // The rows stand as far apart as the winter sun of the site asks.
        elec_number(ui, (CMD, "Latitude (degrees north)", "latitude", false), &ids, vec![Some(f.latitude_deg)], bad, &mut action);
        egui::CollapsingHeader::new(crate::tl!("Choose on the map")).id_salt("pv_site_map").show(ui, |ui| {
            let mut picked = None;
            if crate::climatemap::palette_map(ui, &mut picked, crate::climatemap::Tint::Climate)
                && let Some(d) = picked.as_deref().and_then(cadcraft_doc::department)
            {
                action = Some((CMD, json!({ "handles": ids, "latitude": d.latitude() })));
            }
        });
    }
    elec_number(ui, (CMD, "Elevation (m)", "elevation", false), &ids, vec![Some(f.elevation_mm / 1000.0)], bad, &mut action);
    elec_number(ui, (CMD, "Clearance under the modules (mm)", "clearance", false), &ids, vec![Some(f.clearance_mm)], bad, &mut action);
    elec_number(ui, (CMD, "Ballast per module (kg)", "ballast", false), &ids, vec![Some(f.ballast_kg)], bad, &mut action);
    elec_number(
        ui,
        (CMD, "Modules per micro-inverter (0: strings)", "microModules", false),
        &ids,
        vec![Some(f64::from(f.micro_modules))],
        bad,
        &mut action,
    );
    if f.micro_modules > 0 {
        elec_number(ui, (CMD, "Micro-inverter power (W)", "microPower", false), &ids, vec![Some(f.micro_power_w)], bad, &mut action);
        prop_row(ui, "Micro-inverters", |ui| read_only(ui, &f.micro_count().to_string()));
        // What the check says of the field's micro-inverters (a module alone on an input, the power of one).
        let tag = format!("{} ×{}", f.name.trim(), f.micro_count());
        let check = d.pv_check(&cadcraft_doc::PvCheckOptions::default());
        let warn = Tokens::get().warn;
        for p in check.inverters.iter().filter(|i| i.tag == tag).flat_map(|i| i.problems.iter()) {
            ui.colored_label(warn, format!("⚠ {}", crate::i18n::t(p)));
        }
    }
    let n = f.count();
    prop_row(ui, "Modules", |ui| read_only(ui, &n.modules.to_string()));
    prop_row(ui, "Power (kWc)", |ui| read_only(ui, &format!("{:.2}", n.kwc)));
    prop_row(ui, "Module area (m²)", |ui| read_only(ui, &format!("{:.1}", n.module_m2)));
    prop_row(ui, "Weight (kg)", |ui| read_only(ui, &format!("{:.0}", n.weight_kg)));
    prop_row(ui, "Load on the roof (kg/m²)", |ui| read_only(ui, &format!("{:.1}", n.kg_per_m2)));
    if let Some(h) = ids.first() {
        pv_strings(ui, d, h, f, bad, &mut action);
    }
    action
}

/// The strings of a field: the modules left to wire and a split of them, each string with where it goes and what is wrong with it, and a change of
/// one string's inverter or input.
fn pv_strings(ui: &mut egui::Ui, d: &Drawing, h: &str, f: &cadcraft_doc::PvArrayParams, bad: &mut Option<String>, action: &mut Action) {
    const CMD: &str = "pvstring";
    group(ui, "Strings");
    let free = f.unstrung_modules().len();
    prop_row(ui, "Modules in no string", |ui| read_only(ui, &free.to_string()));
    if free > 0 {
        // The most modules a string can have under the input voltage of the drawing's only inverter at the coldest, as a start.
        let inverters: Vec<cadcraft_doc::PvInput> = d.model.iter().filter_map(|e| cadcraft_doc::device_of(e)).filter_map(|x| x.pv_input()).collect();
        let m = &f.module;
        let cold = m.voc_v * (1.0 + m.voc_pct_k / 100.0 * (cadcraft_doc::PvCheckOptions::default().t_min_c - 25.0));
        let most = match inverters.as_slice() {
            [i] if cold > 0.0 => (i.max_v / cold).floor().max(1.0) as usize,
            _ => 10,
        };
        let id = ui.scope_id().with(("pv_split", h));
        let size = ui.data(|x| x.get_temp::<usize>(id)).unwrap_or(most.min(free));
        prop_row(ui, "Modules per string", |ui| {
            if let Some(n) = number(edit_field(ui, id.with("field"), size.to_string()), bad) {
                ui.data_mut(|x| x.insert_temp(id, n.max(1.0) as usize));
            }
        });
        prop_row(ui, "", |ui| {
            if ui.button(crate::i18n::t("Split into strings")).clicked() {
                *action = Some((CMD, json!({ "handle": h, "size": size })));
            }
        });
    }
    if f.strings.is_empty() {
        return;
    }
    let check = d.pv_check(&cadcraft_doc::PvCheckOptions::default());
    let warn = Tokens::get().warn;
    for st in &f.strings {
        let report = check.strings.iter().find(|x| x.field == f.name && x.name == st.name);
        let to = if st.inverter.is_empty() { String::new() } else { format!(" → {} / {}", st.inverter, st.mppt) };
        let modules = crate::i18n::t("modules");
        super::data_row(ui, &st.name, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{} {modules}{to}", st.modules.len()));
                if ui.small_button("×").on_hover_text(crate::i18n::t("Take the string out")).clicked() {
                    *action = Some((CMD, json!({ "handle": h, "remove": st.name })));
                }
            });
        });
        for p in report.map_or(&[][..], |r| r.problems.as_slice()) {
            ui.colored_label(warn, format!("⚠ {}", crate::i18n::t(p)));
        }
    }
    // One string to change, then its inverter and its input.
    let id = ui.scope_id().with(("pv_string_pick", h));
    let picked =
        ui.data(|x| x.get_temp::<String>(id)).filter(|n| f.strings.iter().any(|s| &s.name == n)).unwrap_or_else(|| f.strings[0].name.clone());
    prop_row(ui, "String to change", |ui| {
        egui::ComboBox::from_id_salt(id.with("combo")).selected_text(picked.clone()).show_ui(ui, |ui| {
            for st in &f.strings {
                if ui.selectable_label(st.name == picked, &st.name).clicked() {
                    ui.data_mut(|x| x.insert_temp(id, st.name.clone()));
                }
            }
        });
    });
    if let Some(st) = f.strings.iter().find(|s| s.name == picked) {
        prop_row(ui, "Inverter", |ui| {
            if let Some(t) = edit_field(ui, id.with(("inv", &st.name)), st.inverter.clone()) {
                *action = Some((CMD, json!({ "handle": h, "string": st.name, "inverter": t.trim() })));
            }
        });
        prop_row(ui, "Input (MPPT)", |ui| {
            if let Some(n) = number(edit_field(ui, id.with(("mppt", &st.name)), st.mppt.to_string()), bad) {
                *action = Some((CMD, json!({ "handle": h, "string": st.name, "mppt": n })));
            }
        });
    }
    prop_row(ui, "", |ui| {
        if ui.button(crate::i18n::t("Take every string out")).clicked() {
            *action = Some((CMD, json!({ "handle": h, "clear": true })));
        }
    });
}

/// The Properties group of a pergola: name, sizes, posts, blades and how far they are open, with its area.
pub(super) fn pergola_section(ui: &mut egui::Ui, sel: &[Handle], g: &cadcraft_doc::PergolaParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Pergola");
    const CMD: &str = "pergolaedit";
    if !sel.is_empty() {
        elec_text(ui, CMD, "Tag", "name", &ids, vec![g.name.clone()], &mut action);
    }
    for (label, key, value) in [
        ("Width (mm)", "width", g.width_mm),
        ("Depth (mm)", "depth", g.depth_mm),
        ("Height (mm)", "height", g.height_mm),
        ("Frame height (mm)", "beam", g.beam_mm),
        ("Post (mm)", "post", g.post_mm),
        ("Blade width (mm)", "blade", g.blade_mm),
        ("Blade tilt (°)", "open", g.blade_deg),
        ("Elevation (m)", "elevation", g.elevation_mm / 1000.0),
    ] {
        elec_number(ui, (CMD, label, key, false), &ids, vec![Some(value)], bad, &mut action);
    }
    prop_row(ui, "Fixed to the building", |ui| {
        let mut on = g.attached;
        if ui.checkbox(&mut on, "").changed() {
            action = Some((CMD, json!({ "handles": ids, "attached": on })));
        }
    });
    // The window of the tool counts them itself.
    if sel.is_empty() {
        return action;
    }
    let n = g.count();
    prop_row(ui, "Posts", |ui| read_only(ui, &n.posts.to_string()));
    prop_row(ui, "Blades", |ui| read_only(ui, &n.blades.to_string()));
    prop_row(ui, "Area (m²)", |ui| read_only(ui, &format!("{:.2}", n.area_m2)));
    action
}

/// The lists of the rolled sections, under the field where any section is typed.
pub(super) fn section_row(ui: &mut egui::Ui, (cmd, key): (&'static str, &str), ids: &[String], now: &str, action: &mut Action) {
    prop_row(ui, "Rolled section", |ui| {
        if let Some(s) = ui.push_id(("section_lists", key), |ui| super::building::section_lists(ui, now)).inner {
            *action = Some((cmd, json!({ "handles": ids, key: s })));
        }
    });
}

/// The Properties group of columns and beams: tag, section, height (a column), elevation, with the mass and the top.
fn struct_section(ui: &mut egui::Ui, sel: &[Handle], ss: &[cadcraft_doc::StructParams], bad: &mut Option<String>) -> Action {
    use cadcraft_doc::StructKind;
    let ids = handles(sel);
    let mut action: Action = None;
    let kind = shared(&ss.iter().map(|p| p.kind).collect::<Vec<_>>());
    group(
        ui,
        match kind {
            Some(StructKind::Column) => "Column",
            Some(StructKind::Beam) => "Beam",
            None => "Structure",
        },
    );
    elec_text(ui, "structedit", "Tag", "name", &ids, ss.iter().map(|p| p.name.clone()).collect(), &mut action);
    elec_text(ui, "structedit", "Section", "section", &ids, ss.iter().map(|p| p.section.clone()).collect(), &mut action);
    section_row(
        ui,
        ("structedit", "section"),
        &ids,
        &shared(&ss.iter().map(|p| p.section.clone()).collect::<Vec<_>>()).unwrap_or_default(),
        &mut action,
    );
    if kind == Some(StructKind::Column) {
        elec_number(ui, ("structedit", "Height (mm)", "height", false), &ids, ss.iter().map(|p| Some(p.height_mm)).collect(), bad, &mut action);
    }
    let (label, key) = match kind {
        Some(StructKind::Column) => ("Elevation of the foot (m)", "elevation"),
        Some(StructKind::Beam) => ("Elevation of the underside (m)", "elevation"),
        None => ("Elevation (m)", "elevation"),
    };
    elec_number(ui, ("structedit", label, key, false), &ids, ss.iter().map(|p| Some(p.elevation_mm / 1000.0)).collect(), bad, &mut action);
    let mut mm = |ui: &mut egui::Ui, label: &str, key: &str, value: fn(&cadcraft_doc::StructParams) -> f64, action: &mut Action| {
        elec_number(ui, ("structedit", label, key, false), &ids, ss.iter().map(|p| Some(value(p))).collect(), bad, action);
    };
    if kind == Some(StructKind::Beam) {
        mm(ui, "Rise to the far end (mm)", "rise", |p| p.rise_mm, &mut action);
    }
    if ss.iter().all(|p| p.concrete().is_none()) {
        mm(ui, "Plate at each end (mm, 0 for none)", "plate", |p| p.plate_mm, &mut action);
        mm(ui, "Gussets (mm, 0 for none)", "gusset", |p| p.gusset_mm, &mut action);
    }
    if let [p] = ss {
        lengths::shown(ui, "Top (m)", p.top_mm());
        if p.kind == StructKind::Beam {
            lengths::shown(ui, "Length (m)", p.true_length_mm());
        }
        prop_row(ui, "Mass (kg)", |ui| read_only(ui, &format!("{:.1}", p.mass_kg())));
    } else {
        let total: f64 = ss.iter().map(cadcraft_doc::StructParams::mass_kg).sum();
        prop_row(ui, "Mass (kg)", |ui| read_only(ui, &format!("{total:.1}")));
    }
    action
}

/// The Properties group of slabs: their kind, name, thickness and the elevation of their top, with the area and volume.
fn slab_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], ss: &[SlabParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("slabedit", json!({ "handles": ids, key: value })));
    group(ui, "Slab");
    let kind = shared(&ss.iter().map(|p| p.kind).collect::<Vec<_>>());
    prop_row(ui, "Kind", |ui| {
        let label = |k: cadcraft_doc::SlabKind| match k {
            cadcraft_doc::SlabKind::Floor => "Floor slab",
            cadcraft_doc::SlabKind::Roof => "Roof slab",
            cadcraft_doc::SlabKind::Foundation => "Foundation slab",
        };
        let items = [("floor", "Floor slab"), ("roof", "Roof slab"), ("foundation", "Foundation slab")];
        if let Some(k) = choice(ui, kind.map_or(VARIES, label), &items) {
            action = edit("kind", json!(k));
        }
    });
    let thickness = shared(&ss.iter().map(|p| format!("{}", p.thickness_mm)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    let named = |p: &SlabParams| p.style.as_ref().map_or_else(|| "None".to_string(), |s| s.name.clone());
    let style = shared(&ss.iter().map(named).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Style", |ui| {
        let styles = std::iter::once(None).chain(d.available_slab_styles().into_iter().map(|s| Some(s.name))).collect();
        if let Some(n) = pick_style(ui, &style, styles) {
            action = edit("style", json!(n));
        }
    });
    let shows = shared(&ss.iter().map(|p| p.pattern.to_ascii_uppercase()).collect::<Vec<_>>());
    prop_row(ui, "Top face", |ui| {
        let items = [
            (cadcraft_doc::SLAB_TOP, "By its top layer"),
            ("TILES", "Floor tiles"),
            ("BOARDS", "Boards"),
            ("CONCRETE", "Concrete"),
            ("CARPET", "Carpet"),
            ("SHEET", "Linoleum or PVC sheet"),
            ("GRAVEL", "Gravel"),
            ("STRIPS", "Waterproofing strips"),
            ("ANSI31", "Diagonal lines"),
            ("", "None"),
        ];
        let label = shows.as_deref().map_or(VARIES, |s| items.iter().find(|(k, _)| *k == s).map_or(s, |(_, l)| l));
        if let Some(k) = choice(ui, label, &items) {
            action = edit("pattern", json!(k));
        }
    });
    if let [p] = ss
        && p.kind != cadcraft_doc::SlabKind::Foundation
    {
        super::ceilprops::joist_rows(ui, &ids, p, bad, &mut action);
    }
    // The layers make the thickness.
    let styled = ss.iter().any(|p| p.style.is_some());
    prop_row(ui, "Thickness (mm)", |ui| {
        if styled {
            read_only(ui, &thickness);
        } else if let Some(mm) = number(edit_field(ui, ui.scope_id().with(("slab_thickness", &ids)), thickness).filter(|t| t != VARIES), bad) {
            action = edit("thickness", json!(mm));
        }
    });
    if let [SlabParams { style: Some(st), .. }] = ss {
        for c in &st.components {
            prop_row(ui, &c.name, |ui| read_only(ui, &format!("{} mm", (c.thickness * 10.0).round() / 10.0)));
        }
    }
    if let [p] = ss
        && p.style.is_some()
    {
        prop_row(ui, "U (W/(m².K))", |ui| read_only(ui, &p.u().map_or_else(|| "?".to_string(), |u| format!("{u:.2}"))));
    }
    if ss.iter().all(|p| p.kind == cadcraft_doc::SlabKind::Roof) {
        let over = ss.iter().map(|p| Some(p.overhang_mm)).collect();
        elec_number(ui, ("slabedit", "Overhang (mm)", "overhang", false), &ids, over, bad, &mut action);
    }
    // A ceiling or a floor of sandwich panels: how they are laid.
    let ceilings = ss.iter().all(cadcraft_doc::SlabParams::is_panel_ceiling);
    if ceilings || ss.iter().all(cadcraft_doc::SlabParams::is_panel_floor) {
        type Get = fn(cadcraft_doc::PanelLayout) -> f64;
        let numbers: [(&str, &str, Get); 5] = [
            ("Panel width (mm)", "panelWidth", |q| q.width_mm),
            ("Longest panel (mm)", "panelLength", |q| q.length_mm),
            ("Direction of the panels (degrees)", "panelAngle", |q| q.angle_deg),
            ("Shift of the first panel (mm)", "panelShift", |q| q.shift_mm),
            ("Between the hangers (mm)", "hangerSpacing", |q| q.hanger_mm),
        ];
        // A floor has no hangers.
        for (label, key, get) in numbers.into_iter().take(if ceilings { 5 } else { 4 }) {
            let now = ss.iter().map(|p| Some(get(p.panels.unwrap_or_else(|| cadcraft_doc::PanelLayout::over(&p.outline)))));
            elec_number(ui, ("slabedit", label, key, false), &ids, now.collect(), bad, &mut action);
        }
        if let [p] = ss
            && let Some(laid) = p.laid_panels()
        {
            prop_row(ui, "Panels", |ui| read_only(ui, &format!("{} x {}", laid.count, lengths::with_unit(ui, laid.length_mm))));
        }
    }
    let tops = ss.iter().map(|p| Some(p.elevation_mm / 1000.0)).collect();
    elec_number(ui, ("slabedit", "Elevation of the top (m)", "elevation", false), &ids, tops, bad, &mut action);
    // A free text on the label (a balcony, a terrace…), and whether the name, thickness and elevation are written too.
    let text = shared(&ss.iter().map(|p| p.text.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Text", |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("slab_text", &ids)), text).filter(|t| t != VARIES) {
            action = edit("text", json!(t));
        }
    });
    let details = ss.iter().all(|p| p.details);
    prop_row(ui, "Name, thickness and elevation", |ui| {
        let mut on = details;
        if ui.checkbox(&mut on, "").changed() {
            action = edit("details", json!(on));
        }
    });
    let slope = shared(&ss.iter().map(|p| format!("{}", p.slope_pct)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Slope (%)", |ui| {
        if let Some(v) = number(edit_field(ui, ui.scope_id().with(("slab_slope", &ids)), slope).filter(|t| t != VARIES), bad) {
            action = edit("slope", json!(v));
        }
    });
    if ss.iter().any(|p| p.slope_pct > 0.0) {
        let dir = shared(&ss.iter().map(|p| format!("{}", p.slope_direction_deg)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Slope direction (degrees)", |ui| {
            if let Some(v) = number(edit_field(ui, ui.scope_id().with(("slab_slope_dir", &ids)), dir).filter(|t| t != VARIES), bad) {
                action = edit("slopeDirection", json!(v));
            }
        });
    }
    if let [p] = ss {
        prop_row(ui, "Area", |ui| read_only(ui, &format!("{:.2} m²", p.area_m2())));
        prop_row(ui, "Volume", |ui| read_only(ui, &format!("{:.2} m³", p.volume_m3())));
        if !p.holes.is_empty() {
            prop_row(ui, "Openings", |ui| read_only(ui, &format!("{} ({:.2} m²)", p.holes.len(), p.holes_area_m2())));
        }
    }
    action
}

/// A drop-down of the wall or slab styles (`None`: no style), the supplied names shown in the user's language as the styles window has them.
fn pick_style(ui: &mut egui::Ui, current: &str, styles: Vec<Option<String>>) -> Option<Option<String>> {
    let shown: Vec<String> = styles.iter().map(|s| crate::i18n::style(s.as_deref().unwrap_or("None"))).collect();
    let picked = pick_menu(ui, &crate::i18n::style(current), shown.clone())?;
    styles.into_iter().nth(shown.iter().position(|s| *s == picked)?)
}

/// Whether object `h` is a parametric object with a Properties group of its own.
pub(crate) fn is_parametric(d: &Drawing, h: Handle) -> bool {
    d.entity(h).is_some_and(|e| {
        wall_of(e).is_some()
            || space_of(e).is_some()
            || air_terminal_of(e).is_some()
            || duct_of(e).is_some()
            || pipe_of(e).is_some()
            || slab_of(e).is_some()
            || struct_of(e).is_some()
            || ceiling_of(e).is_some()
            || stair_of(e).is_some()
            || cadcraft_doc::elevator_of(e).is_some()
            || cadcraft_doc::iso_view_of(e).is_some()
            || rail_of(e).is_some()
            || cadcraft_doc::walk_of(e).is_some()
            || cadcraft_doc::rack_of(e).is_some()
            || cadcraft_doc::curtain_of(e).is_some()
            || cadcraft_doc::fence_of(e).is_some()
            || cadcraft_doc::gate_of(e).is_some()
            || cadcraft_doc::pergola_of(e).is_some()
            || cadcraft_doc::frame_of(e).is_some()
            || cadcraft_doc::roof_of(e).is_some()
            || cadcraft_doc::pv_array_of(e).is_some()
            || part_of(e).is_some()
            || pipe_riser_of(e).is_some()
            || accessory_of(e).is_some()
            || cadcraft_doc::any_riser_of(e).is_some()
            || cadcraft_doc::equipment_of(e).is_some()
            || cadcraft_doc::floor_loop_of(e).is_some()
    })
}

/// The label of a pipe service in Properties.
pub(crate) fn pipe_service_label(s: PipeService) -> &'static str {
    match s {
        PipeService::ChilledWater => "Chilled water",
        PipeService::HotWater => "Hot water",
        PipeService::ChangeOver => "Change-over",
        PipeService::Condensate => "Condensate drain",
        PipeService::RefrigerantLiquid => "Refrigerant liquid line",
        PipeService::RefrigerantGas => "Refrigerant gas line",
        PipeService::RefrigerantPair => "Refrigerant link (liquid + gas)",
        PipeService::RefrigerantTriple => "Refrigerant link, heat recovery (3 tubes)",
        PipeService::WasteWater => "Waste water (EU)",
        PipeService::SoilWater => "Soil water (EV)",
        PipeService::RainWater => "Rain water (EP)",
        PipeService::ColdWater => "Cold water (EF)",
        PipeService::DomesticHotWater => "Domestic hot water (ECS)",
        PipeService::HotWaterLoop => "Hot water return loop",
        PipeService::NaturalGas => "Natural gas (GN)",
        PipeService::Propane => "Propane (GP)",
        PipeService::CompressedAir => "Compressed air (AC)",
    }
}

/// The Properties group of pipes: their service, size, insulation, altitude and load, and what sizing found.
/// The Properties group of trunking: its use, its size (typed, or chosen among the sizes sold), how high it is laid, how far a vertical length goes,
/// its couplers, label, extra length and sub-network.
fn trunking_section(
    ui: &mut egui::Ui,
    sel: &[Handle],
    ts: &[cadcraft_doc::TrunkingParams],
    len: &dyn Fn(f64) -> String,
    bad: &mut Option<String>,
) -> Action {
    const CMD: &str = "trunkingedit";
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some((CMD, json!({ "handles": ids, key: value })));
    let trays = ts.iter().all(|t| t.usage.is_tray());
    group(ui, if trays { "Cable tray" } else { "Trunking" });
    let shown = ts.iter().all(|t| !t.hide_label);
    prop_row(ui, "Show the label", |ui| {
        let mut on = shown;
        if ui.checkbox(&mut on, "").changed() {
            action = edit("label", json!(on));
        }
    });
    let usage = shared(&ts.iter().map(|t| t.usage).collect::<Vec<_>>());
    prop_row(ui, "Use", |ui| {
        let shown = usage.map_or(VARIES, cadcraft_doc::TrunkingUsage::label);
        if let Some(k) = choice(ui, shown, &cadcraft_doc::TrunkingUsage::ALL.map(|u| (u.name(), u.label()))) {
            action = edit("usage", json!(k));
        }
    });
    // The size as it is written ("80x60"), typed, or chosen among the sizes the trade sells for this use.
    let size = shared(&ts.iter().map(|t| format!("{}x{}", t.width_mm, t.height_mm)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Size (width x height, mm)", |ui| {
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - 30.0).max(60.0));
            if let Some(t) = edit_field(ui, ui.scope_id().with(("trunking_size", &ids)), size.clone()).filter(|t| t != VARIES && t.trim() != size) {
                if cadcraft_engine::cmd::parse_trunking_size(&t).is_some() {
                    action = edit("size", json!(t.trim()));
                } else {
                    *bad = Some(crate::i18n::t("Enter the size as width x height, mm: 80x60.").to_string());
                }
            }
        });
        ui.menu_button("▾", |ui| {
            let sizes = usage.unwrap_or_default().catalogue();
            let mut row = |ui: &mut egui::Ui, (w, h): (f64, f64)| {
                if ui.button(format!("{w}×{h}")).clicked() {
                    action = edit("size", json!(format!("{w}x{h}")));
                    ui.close();
                }
            };
            if trays {
                // Many sizes: by height.
                for high in cadcraft_doc::TRAY_HEIGHTS_MM {
                    ui.menu_button(format!("{high} mm"), |ui| sizes.iter().filter(|s| s.1 == high).for_each(|s| row(ui, *s)));
                }
            } else {
                sizes.into_iter().for_each(|s| row(ui, s));
            }
        });
    });
    let vertical = ts.iter().all(|t| t.rise_mm.is_some());
    if vertical {
        elec_number(
            ui,
            (CMD, "Rise (m, negative: down)", "rise", false),
            &ids,
            ts.iter().map(|t| t.rise_mm.map(|r| r / 1000.0)).collect(),
            bad,
            &mut action,
        );
    } else if ts.iter().all(|t| t.rise_mm.is_none()) {
        elec_number(
            ui,
            (CMD, "Laying height (m)", "level", true),
            &ids,
            ts.iter().map(|t| t.level_mm.map(|l| l / 1000.0)).collect(),
            bad,
            &mut action,
        );
        if ts.iter().all(|t| t.level_mm.is_some()) {
            let ends = ts.iter().map(|t| t.end_level_mm.map(|l| l / 1000.0)).collect();
            elec_number(ui, (CMD, "Altitude of the far end (m)", "endLevel", true), &ids, ends, bad, &mut action);
        }
        let couplers = ts.iter().all(|t| !t.hide_couplers);
        prop_row(ui, "Show the couplers", |ui| {
            let mut on = couplers;
            if ui.checkbox(&mut on, "").changed() {
                action = edit("couplers", json!(on));
            }
        });
    }
    if trays {
        elec_number(ui, (CMD, "Reserve wanted (%)", "reserve", true), &ids, ts.iter().map(|t| t.reserve_percent).collect(), bad, &mut action);
    }
    elec_number(ui, (CMD, "Extra length (m)", "extra", false), &ids, ts.iter().map(|t| Some(t.extra_m)).collect(), bad, &mut action);
    if ts.iter().all(cadcraft_doc::TrunkingParams::can_be_held) {
        supports::support_rows(ui, cadcraft_doc::HeldRun::Tray, &ids, ts.iter().map(|t| t.supports).collect(), bad, &mut action);
    }
    subnetwork_rows(ui, CMD, &ids, ts.iter().map(|t| (t.subnetwork.clone(), t.subnetwork_colour.clone())).collect(), &mut action);
    if let [t] = ts {
        if t.rise_mm.is_none() {
            prop_row(ui, "Length", |ui| read_only(ui, &len(t.length)));
            prop_row(ui, "Couplers", |ui| read_only(ui, &t.couplers().to_string()));
        }
        lengths::shown(ui, "Length counted (m)", t.length_m() * 1000.0);
    }
    action
}

fn pipe_section(
    ui: &mut egui::Ui,
    sel: &[Handle],
    ps: &[PipeParams],
    styles: &[cadcraft_doc::NetworkStyle],
    len: &dyn Fn(f64) -> String,
    bad: &mut Option<String>,
) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("pipeedit", json!({ "handles": ids, key: value })));
    group(ui, "Pipe");
    // Unticked: the runs are drawn without their label (ticked only when all of them show it).
    let shown = ps.iter().all(|p| !p.hide_label);
    prop_row(ui, "Show the label", |ui| {
        let mut on = shown;
        if ui.checkbox(&mut on, "").changed() {
            action = edit("label", json!(on));
        }
    });
    let service = shared(&ps.iter().map(|p| p.service).collect::<Vec<_>>());
    prop_row(ui, "Service", |ui| {
        let items = [
            ("chilledWater", "Chilled water"),
            ("hotWater", "Hot water"),
            ("changeOver", "Change-over"),
            ("condensate", "Condensate drain"),
            ("refrigerantLiquid", "Refrigerant liquid line"),
            ("refrigerantGas", "Refrigerant gas line"),
            ("refrigerantPair", "Refrigerant link (liquid + gas)"),
            ("refrigerantTriple", "Refrigerant link, heat recovery (3 tubes)"),
            ("naturalGas", "Natural gas (GN)"),
            ("propane", "Propane (GP)"),
            ("compressedAir", "Compressed air (AC)"),
        ];
        if let Some(k) = choice(ui, service.map_or(VARIES, pipe_service_label), &items) {
            action = edit("service", json!(k));
        }
    });
    if ps.iter().all(|p| p.service.has_legs()) {
        let leg = shared(&ps.iter().map(|p| p.leg).collect::<Vec<_>>());
        prop_row(ui, "Leg", |ui| {
            let shown = leg.map_or(VARIES, |l| if l == cadcraft_doc::PipeLeg::Supply { "Supply pipe" } else { "Return pipe" });
            if let Some(k) = choice(ui, shown, &[("supply", "Supply pipe"), ("return", "Return pipe")]) {
                action = edit("leg", json!(k));
            }
        });
    }
    if ps.iter().all(|p| p.service.takes_material(cadcraft_hvac::PipeMaterial::Copper)) {
        let material = shared(&ps.iter().map(|p| p.material).collect::<Vec<_>>());
        prop_row(ui, "Material", |ui| {
            let items = cadcraft_hvac::PipeMaterial::ALL.map(super::pipesizes::material_label);
            if let Some(k) = choice(ui, material.map_or(VARIES, super::pipesizes::material_label), &items.map(|l| (l, l))) {
                action = cadcraft_hvac::PipeMaterial::ALL
                    .into_iter()
                    .find(|m| super::pipesizes::material_label(*m) == k)
                    .and_then(|m| edit("material", json!(m)));
            }
        });
        if ps.iter().all(|p| p.service.has_legs()) {
            glycol_rows(ui, &ids, ps, bad, &mut action);
        }
    }
    let imposed = shared(&ps.iter().map(|p| p.imposed).collect::<Vec<_>>());
    prop_row(ui, "Size set by", |ui| {
        let shown = imposed.map_or(VARIES, |i| if i { "User" } else { "Sizing" });
        if let Some(c) = choice(ui, shown, &[("auto", "Sizing"), ("keep", "User")]) {
            if c == "auto" {
                action = edit("dn", json!("auto"));
            } else if let [p] = ps {
                action = edit("dn", json!(p.dn_mm));
            }
        }
    });
    let refrigerant = ps.iter().all(|p| p.service.is_refrigerant());
    if refrigerant {
        // A refrigerant tube is sized in inches ("3/8"); a size typed in mm is understood too.
        let pair = ps.iter().all(|p| p.service.has_gas_tube());
        let triple = ps.iter().all(|p| p.service == PipeService::RefrigerantTriple);
        let mut tube = |ui: &mut egui::Ui, label: &str, key: &'static str, get: fn(&PipeParams) -> f64, action: &mut Action| {
            let shown = shared(&ps.iter().map(|p| cadcraft_doc::refrigerant_size_label(get(p)).replace('"', "")).collect::<Vec<_>>())
                .unwrap_or_else(|| VARIES.into());
            prop_row(ui, label, |ui| {
                if let Some(t) = edit_field(ui, ui.scope_id().with(("pipe_tube", key, &ids)), shown).filter(|t| t != VARIES) {
                    if cadcraft_doc::parse_refrigerant_size(&t).is_some() {
                        *action = edit(key, json!(t));
                    } else {
                        *bad = Some(crate::i18n::t("Requires a size in inches (3/8, 1 1/8) or millimetres.").to_string());
                    }
                }
            });
        };
        tube(ui, if pair { "Liquid tube (inches)" } else { "Tube diameter (inches)" }, "dn", |p| p.dn_mm, &mut action);
        if pair {
            tube(ui, if triple { "Suction gas tube (inches)" } else { "Gas tube (inches)" }, "gas", |p| p.gas_dn_mm, &mut action);
        }
        if triple {
            tube(ui, "High/low-pressure gas tube (inches)", "hpGas", |p| p.gas2_dn_mm, &mut action);
        }
    } else {
        let dn = shared(&ps.iter().map(|p| format!("{}", p.dn_mm)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        let label = if ps.iter().all(|p| p.material.is_steel()) { "Nominal diameter (mm)" } else { "Outer diameter (mm)" };
        prop_row(ui, label, |ui| {
            if let Some(mm) = number(edit_field(ui, ui.scope_id().with(("pipe_dn", &ids)), dn).filter(|t| t != VARIES), bad) {
                action = edit("dn", json!(mm));
            }
        });
    }
    if ps.iter().all(|p| p.service.is_refrigerant()) {
        // Pre-insulated coils stop at 7/8": above, the choice is greyed and the tube is bare, lagged on site.
        let fits = ps.iter().all(|p| p.fits_coil());
        let coils = shared(&ps.iter().map(|p| p.in_coils()).collect::<Vec<_>>());
        prop_row(ui, "Copper tube", |ui| {
            ui.add_enabled_ui(fits, |ui| {
                let shown = coils.map_or(VARIES, |c| if c { "Pre-insulated coil" } else { "Bare, to be lagged" });
                if let Some(k) = choice(ui, shown, &[("bare", "Bare, to be lagged"), ("coil", "Pre-insulated coil")]) {
                    action = edit("preInsulated", json!(k == "coil"));
                }
            });
        });
    }
    let insulation = shared(&ps.iter().map(|p| format!("{}", p.insulation_mm)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Insulation (mm)", |ui| {
        if let Some(mm) = number(edit_field(ui, ui.scope_id().with(("pipe_insulation", &ids)), insulation).filter(|t| t != VARIES), bad) {
            action = edit("insulation", json!(mm));
        }
    });
    altitude_row(ui, "pipeedit", &ids, ps.iter().map(|p| p.level_mm).collect(), bad, &mut action);
    // The other end of a pipe that goes up or down; a drain with a slope in % has none.
    if ps.iter().all(|p| p.level_mm.is_some()) {
        let ends = ps.iter().map(|p| p.end_level_mm.map(|b| b / 1000.0)).collect();
        elec_number(ui, ("pipeedit", "Altitude of the far end (m)", "endAltitude", true), &ids, ends, bad, &mut action);
    }
    let load_label = if ps.iter().all(|p| p.service == PipeService::Condensate) {
        "Load at the free end (l/h)"
    } else if ps.iter().all(|p| p.service == PipeService::CompressedAir) {
        "Free air drawn at the free end (m³/h)"
    } else if ps.iter().all(|p| p.service.is_gas()) {
        "Heat input at the free end (kW)"
    } else {
        "Load at the free end (kW)"
    };
    let load = shared(&ps.iter().map(|p| p.load_kw.map(|l| format!("{l}")).unwrap_or_default()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, load_label, |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("pipe_load", &ids)), load).filter(|t| t != VARIES) {
            if t.trim().is_empty() {
                action = edit("load", Value::Null);
            } else if let Some(v) = number(Some(t), bad) {
                action = edit("load", json!(v));
            }
        }
    });
    if ps.iter().all(|p| p.service.has_legs()) {
        // On the run that starts at the source it is the generator's; else that of what the run feeds.
        let label = if ps.iter().all(|p| p.source) { "Loss of the generator (kPa)" } else { "Loss of the device at its end (kPa)" };
        elec_number(ui, ("pipeedit", label, "deviceLoss", true), &ids, ps.iter().map(|p| p.device_loss_kpa).collect(), bad, &mut action);
    }
    network_rows(ui, &ids, ps.iter().map(|p| p.network.clone()).collect(), styles, &mut action);
    supports::support_rows(ui, cadcraft_doc::HeldRun::Pipe, &ids, ps.iter().map(|p| p.supports).collect(), bad, &mut action);
    subnetwork_rows(ui, "pipeedit", &ids, ps.iter().map(|p| (p.subnetwork.clone(), p.subnetwork_colour.clone())).collect(), &mut action);
    let source = shared(&ps.iter().map(|p| p.source).collect::<Vec<_>>());
    prop_row(ui, "Starts at the source", |ui| {
        let mut on = source == Some(true);
        if ui.checkbox(&mut on, "").changed() {
            action = edit("source", json!(on));
        }
    });
    // The length the run has beyond its drawing (rises, drops), counted in its losses and its take-off.
    elec_number(ui, ("pipeedit", "Extra length (m)", "extra", false), &ids, ps.iter().map(|p| Some(p.extra_m)).collect(), bad, &mut action);
    if let [p] = ps {
        prop_row(ui, "Length", |ui| read_only(ui, &len(p.length)));
        if p.extra_m > 0.0 || p.end_level_mm.is_some() {
            lengths::shown(ui, "Length counted (m)", p.length_m() * 1000.0);
        }
        if let Some(f) = p.flow_m3h {
            let text = if p.service == PipeService::Condensate { format!("{:.1} l/h", f * 1000.0) } else { format!("{f:.2} m³/h") };
            prop_row(ui, "Flow", |ui| read_only(ui, &text));
        }
        if let Some(v) = p.velocity {
            prop_row(ui, "Velocity", |ui| read_only(ui, &format!("{v:.2} m/s")));
        }
        if let Some(l) = p.loss_pa_m {
            prop_row(ui, "Pressure loss", |ui| read_only(ui, &format!("{l:.0} Pa/m")));
        }
    }
    action
}

/// The fluid of the water networks of the pipes `ps`: water, or water with a glycol, its share and the temperature it freezes at.
fn glycol_rows(ui: &mut egui::Ui, ids: &[String], ps: &[PipeParams], bad: &mut Option<String>, action: &mut Action) {
    use cadcraft_doc::GlycolKind;
    /// The share a glycol starts with when it is chosen, to correct beside it, % by mass.
    const START_PERCENT: f64 = 30.0;
    let word = |k: GlycolKind| if k == GlycolKind::Propylene { "propylene" } else { "ethylene" };
    let edit = |kind: &str, percent: f64| Some(("pipeedit", json!({ "handles": ids, "glycol": { "kind": kind, "percent": percent } })));
    let now = shared(&ps.iter().map(|p| p.glycol).collect::<Vec<_>>());
    prop_row(ui, "Fluid", |ui| {
        let shown = match now {
            None => VARIES,
            Some(None) => "Water",
            Some(Some(g)) if g.kind == GlycolKind::Propylene => "Water and propylene glycol",
            Some(Some(_)) => "Water and ethylene glycol",
        };
        let items = [("water", "Water"), ("propylene", "Water and propylene glycol"), ("ethylene", "Water and ethylene glycol")];
        if let Some(k) = choice(ui, shown, &items) {
            *action = if k == "water" {
                Some(("pipeedit", json!({ "handles": ids, "glycol": null })))
            } else {
                edit(k, now.flatten().map_or(START_PERCENT, |g| g.percent))
            };
        }
    });
    let Some(Some(g)) = now else { return };
    prop_row(ui, "Glycol (% by mass)", |ui| {
        if let Some(v) = number(edit_field(ui, ui.scope_id().with(("pipe_glycol", ids)), format!("{}", g.percent)), bad) {
            *action = edit(word(g.kind), v);
        }
    });
    prop_row(ui, "Freezes at", |ui| read_only(ui, &format!("{:.0} °C", g.freezes_c())));
}

pub(super) fn handles(sel: &[Handle]) -> Vec<String> {
    sel.iter().map(|h| h.hex()).collect()
}

/// Whether two walls have the same layers (names and which are membranes), so their thicknesses can be listed together.
fn same_layers(a: &cadcraft_doc::WallParams, b: &cadcraft_doc::WallParams) -> bool {
    a.style.components.len() == b.style.components.len()
        && a.style.components.iter().zip(&b.style.components).all(|(x, y)| x.name == y.name && (x.thickness > 0.0) == (y.thickness > 0.0))
}

fn wall_section(
    ui: &mut egui::Ui,
    d: &Drawing,
    sel: &[Handle],
    walls: &[cadcraft_doc::WallParams],
    len: &dyn Fn(f64) -> String,
    bad: &mut Option<String>,
) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Wall");
    let style = shared(&walls.iter().map(|w| w.style.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    let styles = d.available_wall_styles().into_iter().map(|s| Some(s.name)).collect();
    prop_row(ui, "Style", |ui| {
        if let Some(Some(n)) = pick_style(ui, &style, styles) {
            action = Some(("walledit", json!({ "handles": ids, "style": n })));
        }
    });
    let just = shared(&walls.iter().map(|w| w.justification).collect::<Vec<_>>());
    let shown = just.map_or(VARIES, WallJustification::name);
    prop_row(ui, "Justification", |ui| {
        let items = [WallJustification::Left, WallJustification::Center, WallJustification::Right];
        let mut out = None;
        ui.menu_button(crate::i18n::t(shown), |ui| {
            for j in items {
                if ui.button(crate::i18n::t(j.name())).clicked() {
                    out = Some(j);
                    ui.close();
                }
            }
        });
        if let Some(j) = out {
            action = Some(("walledit", json!({ "handles": ids, "justification": j.name() })));
        }
    });
    // Walls edited by hand, scaled or drawn by an older version are left alone by the edits below: they can be redrawn from their data.
    let by_hand = sel.iter().filter(|h| d.entity(**h).is_some() && !d.wall_is_intact(**h)).count();
    if by_hand > 0 {
        prop_row(ui, "Edited by hand", |ui| {
            if ui
                .button(crate::i18n::t("Regenerate"))
                .on_hover_text(crate::i18n::t("Redraws these walls from their data: what was done to them by hand is lost."))
                .clicked()
            {
                action = Some(("walledit", json!({ "handles": ids, "force": true })));
            }
        });
    }
    // Turns the wall round: the same footprint, its layers in the opposite order (the plasterboard on the other face).
    prop_row(ui, "Layers order", |ui| {
        if ui
            .button(crate::i18n::t("Flip wall"))
            .on_hover_text(crate::i18n::t("Puts the layers of the wall in the opposite order, on the same footprint."))
            .clicked()
        {
            action = Some(("walledit", json!({ "handles": ids, "flip": true })));
        }
    });
    elec_number(ui, ("walledit", "Height (mm)", "height", false), &ids, walls.iter().map(|w| Some(w.height)).collect(), bad, &mut action);
    // Whether each end of an open wall is joined to the walls it meets, or left as drawn.
    if walls.iter().all(|w| !w.closed) {
        for (label, key, joined) in
            [("Join at start", "freeStart", walls.iter().all(|w| !w.start_free)), ("Join at end", "freeEnd", walls.iter().all(|w| !w.end_free))]
        {
            prop_row(ui, label, |ui| {
                let mut on = joined;
                if ui.checkbox(&mut on, "").changed() {
                    action = Some(("walledit", json!({ "handles": ids, key: !on })));
                }
            });
        }
    }
    let thickness = shared(&walls.iter().map(|w| lengths::with_unit(ui, w.style.thickness())).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Thickness", |ui| read_only(ui, &thickness));
    // The layers, each with its own thickness: a change is for these walls only, the button gives
    // the whole style the thicknesses shown. Walls of different layers are not listed together.
    if let Some(first) = walls.first().filter(|f| walls.iter().all(|w| same_layers(w, f))) {
        let mut current: Vec<Value> = Vec::new();
        for (i, c) in first.style.components.iter().enumerate().filter(|(_, c)| c.thickness > 0.0) {
            let value = shared(&walls.iter().map(|w| format!("{:.0}", w.style.components.get(i).map_or(0.0, |x| x.thickness))).collect::<Vec<_>>())
                .unwrap_or_else(|| VARIES.into());
            if let Ok(t) = value.parse::<f64>() {
                current.push(json!({ "index": i, "thickness": t }));
            }
            prop_row(ui, &c.name, |ui| {
                if let Some(t) = number(edit_field(ui, ui.scope_id().with(("wall_layer", &ids, i)), value), bad) {
                    action = Some(("walledit", json!({ "handles": ids, "layers": [{ "index": i, "thickness": t }] })));
                }
            });
        }
        // The studs of the framed layers: doubled, or doubled above a wall height (0: never).
        for (i, c) in first.style.components.iter().enumerate() {
            if c.studs.is_none() {
                continue;
            }
            let of = |w: &cadcraft_doc::WallParams| w.style.components.get(i).and_then(|x| x.studs);
            let doubled = walls.iter().all(|w| of(w).is_some_and(|s| s.doubled));
            prop_row(ui, &format!("{}: {}", crate::i18n::t("Doubled studs"), c.name), |ui| {
                let mut on = doubled;
                if ui.checkbox(&mut on, "").changed() {
                    action = Some(("walledit", json!({ "handles": ids, "studs": [{ "index": i, "doubled": on }] })));
                }
            });
            const ABOVE: &str = "Double above (mm)";
            let above =
                shared(&walls.iter().map(|w| lengths::text(ui, ABOVE, of(w).and_then(|s| s.double_above_mm).unwrap_or(0.0))).collect::<Vec<_>>())
                    .unwrap_or_else(|| VARIES.into());
            data_row(ui, &format!("{}: {}", lengths::label(ui, ABOVE), c.name), |ui| {
                let typed = edit_field(ui, ui.scope_id().with(("wall_stud_above", &ids, i)), above);
                if let Some(h) = lengths::read(ui, ABOVE, typed, bad) {
                    action = Some(("walledit", json!({ "handles": ids, "studs": [{ "index": i, "doubleAboveMm": h }] })));
                }
            });
        }
        if !current.is_empty() {
            prop_row(ui, "Style", |ui| {
                if ui.button(crate::i18n::t("Apply to the whole style")).clicked() {
                    let studs: Vec<Value> = first
                        .style
                        .components
                        .iter()
                        .enumerate()
                        .filter_map(|(i, c)| {
                            c.studs.as_ref().map(|s| json!({ "index": i, "doubled": s.doubled, "doubleAboveMm": s.double_above_mm }))
                        })
                        .collect();
                    action = Some(("walledit", json!({ "handles": ids, "layers": current, "studs": studs, "applyToStyle": true })));
                }
            });
        }
    }
    if let [w] = walls {
        let mut length = 0.0;
        let path = w.centreline();
        let n = path.len();
        for i in 0..n {
            let next = if i + 1 < n {
                i + 1
            } else if w.closed {
                0
            } else {
                break;
            };
            if let (Some(a), Some(b)) = (path.get(i), path.get(next)) {
                length += (*b - *a).len();
            }
        }
        prop_row(ui, "Length", |ui| read_only(ui, &len(length)));
    }
    action
}

// =====================================================================================
// Spaces
// =====================================================================================

/// The uses a space menu offers: the SPACEEDIT name, and the label shown.
const USES: &[(&str, &str)] = &[
    ("office", "Office (25 m³/h per occupant)"),
    ("meeting", "Meeting, sales, dining (30 m³/h per occupant)"),
    ("lightWorkshop", "Light workshop (45 m³/h per occupant)"),
    ("workshop", "Other rooms (60 m³/h per occupant)"),
    ("toilet", "Toilet"),
    ("shower", "Shower room"),
    ("showerToilet", "Shower room with toilet"),
    ("sanitary", "Grouped sanitary room"),
    ("washbasins", "Grouped washbasins"),
];

/// The uses of a room in a dwelling, with the air extracted from it (order of 24 March 1982).
const DWELLING_USES: &[(&str, &str)] = &[
    ("mainRoom", "Main room (living room, bedroom)"),
    ("kitchen", "Kitchen"),
    ("bathroom", "Bathroom or shower room"),
    ("wetRoom", "Other wet room"),
    ("wc", "WC"),
];

fn use_key(r: RoomUse) -> &'static str {
    match r {
        RoomUse::Office => "office",
        RoomUse::DiningSalesMeeting => "meeting",
        RoomUse::LightWorkshop => "lightWorkshop",
        RoomUse::OtherWorkshop => "workshop",
        RoomUse::Toilet => "toilet",
        RoomUse::Shower => "shower",
        RoomUse::ShowerWithToilet => "showerToilet",
        RoomUse::GroupedSanitary { .. } => "sanitary",
        RoomUse::GroupedWashbasins { .. } => "washbasins",
        RoomUse::Kitchen => "kitchen",
        RoomUse::Bathroom => "bathroom",
        RoomUse::OtherWetRoom => "wetRoom",
        RoomUse::Wc => "wc",
        RoomUse::MainRoom => "mainRoom",
    }
}

fn use_label(key: &str) -> &'static str {
    USES.iter().chain(DWELLING_USES).find(|(k, _)| *k == key).map_or(VARIES, |(_, l)| l)
}

/// A menu of `items` (value, label) showing `current`; returns the value clicked.
pub(super) fn choice(ui: &mut egui::Ui, current: &str, items: &[(&'static str, &'static str)]) -> Option<&'static str> {
    choice_text(ui, crate::i18n::t(current), items)
}

/// [`choice`] with the shown text already in the interface language.
fn choice_text(ui: &mut egui::Ui, shown: impl Into<egui::WidgetText>, items: &[(&'static str, &'static str)]) -> Option<&'static str> {
    let mut out = None;
    ui.menu_button(shown, |ui| {
        for (value, label) in items {
            if ui.button(crate::i18n::t(label)).clicked() {
                out = Some(*value);
                ui.close();
            }
        }
    });
    out
}

/// The supply flow of the terminals inside space `h`, on its storey, and how many there are.
fn terminals_in(d: &Drawing, h: Handle) -> Option<(usize, f64)> {
    let (_, outline) = d.space_outline(h)?;
    let storey = cadcraft_doc::storey_key(&d.entity(h)?.common.xdata);
    let mut n = 0;
    let mut flow = 0.0;
    for e in d.model.iter() {
        let (Some(t), cadcraft_doc::EntityKind::Insert(i)) = (cadcraft_doc::ducted_terminal_of(e), &e.kind) else { continue };
        if t.air == AirDirection::Supply
            && !cadcraft_doc::storeys_apart(cadcraft_doc::storey_key(&e.common.xdata), storey)
            && cadcraft_geom::point_in_polygon(&outline, cadcraft_geom::Vec2::new(i.insert.x, i.insert.y))
        {
            n += 1;
            flow += t.flow_m3h;
        }
    }
    Some((n, flow))
}

fn space_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], spaces: &[SpaceParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("spaceedit", json!({ "handles": ids, key: value })));
    group(ui, "Space");
    let name = shared(&spaces.iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("space_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    // A workplace (flows of the labour code) or a dwelling (flows of the order of 1982): the uses offered follow.
    let dwelling = shared(&spaces.iter().map(|p| p.room.is_dwelling()).collect::<Vec<_>>());
    prop_row(ui, "Building", |ui| {
        let shown = dwelling.map_or(VARIES, |d| if d { "Dwelling" } else { "Tertiary" });
        if let Some(v) = choice(ui, shown, &[("tertiary", "Tertiary"), ("dwelling", "Dwelling")]) {
            action = edit("building", json!(v));
        }
    });
    let key = shared(&spaces.iter().map(|p| use_key(p.room)).collect::<Vec<_>>());
    prop_row(ui, "Use", |ui| {
        let uses = if dwelling == Some(true) { DWELLING_USES } else { USES };
        if let Some(k) = choice(ui, key.map_or(VARIES, use_label), uses) {
            action = edit("use", json!(k));
        }
    });
    // A room of a dwelling: its flow follows the dwelling's main rooms, and a toilet whether there are others.
    if spaces.iter().any(|p| matches!(p.room, RoomUse::Kitchen | RoomUse::Bathroom | RoomUse::Wc)) {
        let n = shared(&spaces.iter().map(|p| p.options.main_rooms.to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Main rooms of the dwelling", |ui| {
            if let Some(v) = number(edit_field(ui, ui.scope_id().with(("space_main_rooms", &ids)), n).filter(|t| t != VARIES), bad) {
                action = edit("mainRooms", json!(v.round().max(1.0)));
            }
        });
    }
    if dwelling == Some(true) {
        // The dwelling the rooms are in: its rooms are added up and checked against the order (article 4).
        let name = shared(&spaces.iter().map(|p| p.options.dwelling.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Dwelling", |ui| {
            if let Some(t) = edit_field(ui, ui.scope_id().with(("space_dwelling", &ids)), name).filter(|t| t != VARIES) {
                action = edit("dwelling", json!(t.trim()));
            }
        });
        let mut on = spaces.iter().all(|p| p.options.self_adjusting);
        prop_row(ui, "Humidity-controlled ventilation", |ui| {
            if ui.checkbox(&mut on, "").changed() {
                action = edit("selfAdjusting", json!(on));
            }
        });
        if let ([p], [_]) = (spaces, sel)
            && let Some(c) = d
                .dwelling_checks()
                .into_iter()
                .find(|c| !p.options.dwelling.trim().is_empty() && c.name.eq_ignore_ascii_case(p.options.dwelling.trim()))
        {
            let verdict = if c.ok() { crate::i18n::t("enough") } else { crate::i18n::t("NOT ENOUGH") };
            prop_row(ui, "Dwelling extracts (m³/h)", |ui| read_only(ui, &format!("{:.0} / {:.0} — {verdict}", c.extract_m3h, c.total_min_m3h)));
            if let Some(k) = c.kitchen_min_m3h {
                prop_row(ui, "Kitchen at the least (m³/h)", |ui| read_only(ui, &format!("{:.0} / {k:.0}", c.kitchen_m3h)));
            }
        }
    }
    if spaces.iter().any(|p| p.room == RoomUse::Kitchen) {
        let mut on = spaces.iter().all(|p| p.options.hood);
        prop_row(ui, "Hood connected", |ui| {
            if ui.checkbox(&mut on, "").changed() {
                action = edit("hood", json!(on));
            }
        });
    }
    // With a humidity-controlled ventilation or a hood, the order gives no figure: the flow is the product's, typed below.
    if spaces
        .iter()
        .any(|p| p.room.is_dwelling() && p.flow_m3h.is_none() && (p.options.self_adjusting || (p.options.hood && p.room == RoomUse::Kitchen)))
    {
        prop_row(ui, "Note", |ui| read_only(ui, crate::i18n::t("Type the flow of the product's technical approval")));
    }
    if spaces.iter().all(|p| p.options.heated) {
        let own = shared(&spaces.iter().map(|p| format!("{:?}", p.options.emitter)).collect::<Vec<_>>())
            .map(|_| spaces.first().and_then(|p| p.options.emitter));
        let label = |k: Option<cadcraft_doc::EmitterKind>| crate::i18n::t(k.map_or("Of the heating balance", cadcraft_doc::EmitterKind::label));
        prop_row(ui, "Emitters", |ui| {
            egui::ComboBox::from_id_salt(("space_emitter", &ids)).selected_text(own.map_or(VARIES, label)).show_ui(ui, |ui| {
                for k in std::iter::once(None).chain(cadcraft_doc::EmitterKind::ALL.map(Some)) {
                    if ui.selectable_label(own == Some(k), label(k)).clicked() {
                        action = edit("emitter", json!(k));
                    }
                }
            });
        });
    }
    if spaces.iter().any(|p| p.room == RoomUse::Wc) {
        let mut on = spaces.iter().all(|p| p.options.multiple_wc);
        prop_row(ui, "Two toilets or more", |ui| {
            if ui.checkbox(&mut on, "").changed() {
                action = edit("multipleWc", json!(on));
            }
        });
    }
    let per_occupant = spaces.iter().all(|p| p.room.per_occupant().is_some());
    if per_occupant {
        let occ = shared(&spaces.iter().map(|p| p.occupants.to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Occupants", |ui| {
            if let Some(n) = number(edit_field(ui, ui.scope_id().with(("space_occ", &ids)), occ), bad) {
                action = edit("occupants", json!(n.round().max(0.0)));
            }
        });
    }
    let fixtures = |p: &SpaceParams| match p.room {
        RoomUse::GroupedSanitary { fixtures } | RoomUse::GroupedWashbasins { fixtures } => Some(fixtures),
        _ => None,
    };
    if spaces.iter().all(|p| fixtures(p).is_some()) {
        let f = shared(&spaces.iter().map(|p| fixtures(p).unwrap_or(0).to_string()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Fixtures", |ui| {
            if let Some(n) = number(edit_field(ui, ui.scope_id().with(("space_fix", &ids)), f), bad) {
                action = edit("fixtures", json!(n.round().max(1.0)));
            }
        });
    }
    if spaces.iter().all(|p| matches!(p.room, RoomUse::Toilet | RoomUse::Shower | RoomUse::ShowerWithToilet)) {
        let col = shared(&spaces.iter().map(|p| p.collective).collect::<Vec<_>>());
        prop_row(ui, "Collective use", |ui| {
            let shown = col.map_or(VARIES, |c| if c { "Yes" } else { "No" });
            if let Some(v) = choice(ui, shown, &[("yes", "Yes"), ("no", "No")]) {
                action = edit("collective", json!(v == "yes"));
            }
        });
    }
    group(ui, "Flow");
    // The flow the space gets: typing one sets it by hand, 0 or nothing goes back to the
    // labour code's.
    let flow =
        shared(&spaces.iter().map(|p| p.flow().map(|f| format!("{f:.0}")).unwrap_or_default()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Flow (m³/h)", |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("space_flow", &ids)), flow) {
            if t.trim().is_empty() || t.trim() == "0" {
                action = edit("flow", Value::Null);
            } else if let Some(f) = number(Some(t), bad) {
                action = edit("flow", json!(f));
            }
        }
    });
    // The height available above the false ceiling for ducts: empty or 0 leaves it to the unit's.
    elec_number(
        ui,
        ("spaceedit", "Height available (mm)", "voidHeight", true),
        &ids,
        spaces.iter().map(|p| p.void_height_mm).collect(),
        bad,
        &mut action,
    );
    lengths::zero_clears(&mut action, "voidHeight");
    let origin = shared(
        &spaces
            .iter()
            .map(|p| {
                if p.flow_m3h.is_some() {
                    0
                } else if p.room.is_dwelling() {
                    1
                } else {
                    2
                }
            })
            .collect::<Vec<_>>(),
    );
    let origin = origin.map_or(VARIES, |k| ["Set by hand", "Dwelling order of 1982", "Labour code"][k.min(2)]);
    prop_row(ui, "Flow from", |ui| read_only(ui, origin));
    let mut shown = spaces.iter().all(|p| p.options.show_flow);
    prop_row(ui, "Show the flow", |ui| {
        if ui.checkbox(&mut shown, "").changed() {
            action = edit("showFlow", json!(shown));
        }
    });
    // The area written on the space: typing one sets it by hand (a habitable area, say); empty or 0 goes back to the outline's.
    let area = shared(&spaces.iter().map(|p| format!("{:.2}", p.area_m2())).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Area (m²)", |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("space_area", &ids)), area).filter(|t| t != VARIES) {
            if t.trim().is_empty() || t.trim() == "0" {
                action = edit("area", Value::Null);
            } else if let Some(a) = number(Some(t), bad) {
                action = edit("area", json!(a));
            }
        }
    });
    if spaces.iter().any(|p| p.options.area_m2.is_some()) {
        let drawn = shared(&spaces.iter().map(|p| format!("{:.2} m²", p.drawn_area_m2())).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Area of the outline", |ui| read_only(ui, &drawn));
    }
    let ceiling = if let [h] = sel { d.ceiling_of_room(*h) } else { None };
    if let Some(a) = thermal_rows(ui, spaces, &ids, ceiling.map(|c| c.1), bad) {
        action = Some(a);
    }
    if let ([p], [h]) = (spaces, sel)
        && let Some((n, supplied)) = terminals_in(d, *h)
    {
        group(ui, "Air terminals in the space");
        prop_row(ui, "Supply terminals", |ui| read_only(ui, &n.to_string()));
        let need = p.flow().unwrap_or(0.0);
        prop_row(ui, "Supplied / needed", |ui| read_only(ui, &format!("{supplied:.0} / {need:.0} m³/h")));
    }
    action
}

/// The heating and cooling rows of spaces: the height under the ceiling (typed, or read on the plan) with where it comes from, the false
/// `ceiling` over a room, the
/// temperatures, and whether the rooms are heated and cooled.
fn thermal_rows(
    ui: &mut egui::Ui,
    spaces: &[SpaceParams],
    ids: &[String],
    ceiling: Option<cadcraft_doc::CeilingParams>,
    bad: &mut Option<String>,
) -> Action {
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("spaceedit", json!({ "handles": ids, key: value })));
    group(ui, "Heating and cooling");
    let hsp = spaces.iter().map(|p| p.options.ceiling_height_m).collect();
    elec_number(ui, ("spaceedit", "Height under the ceiling (m)", "ceilingHeight", true), ids, hsp, bad, &mut action);
    lengths::zero_clears(&mut action, "ceilingHeight");
    const SUPPOSED: &str = "Supposed: to check";
    let from = shared(&spaces.iter().map(|p| p.options.ceiling_height_m.map(|_| p.options.height_source)).collect::<Vec<_>>());
    let from = match from {
        None => VARIES,
        Some(None) => "Not given",
        Some(Some(HeightSource::Typed)) => "Typed",
        Some(Some(HeightSource::Text)) => "From a text of the plan",
        Some(Some(HeightSource::Ceiling)) => "False ceiling drawn",
        Some(Some(HeightSource::Walls)) => "Height of the walls",
        Some(Some(HeightSource::Supposed)) => SUPPOSED,
    };
    prop_row(ui, "Height from", |ui| {
        ui.horizontal(|ui| {
            if from == SUPPOSED {
                ui.label(egui::RichText::new(crate::i18n::t(from)).color(crate::theme::Tokens::get().warn));
            } else {
                read_only(ui, from);
            }
            if ui
                .button(crate::tl!("Read on the plan"))
                .on_hover_text(crate::tl!("Looks for a text HSP…, the false ceiling, the walls; else the usual height of the use, marked to check"))
                .clicked()
            {
                action = edit("ceilingHeight", json!("auto"));
            }
        });
    });
    if let (Some(c), [p]) = (ceiling, spaces) {
        let text = format!("{}: {}", c.name, lengths::with_unit(ui, c.elevation_mm));
        prop_row(ui, "False ceiling", |ui| {
            if p.options.ceiling_height_m.is_some_and(|h| (h * 1000.0 - c.elevation_mm).abs() > 1.0) {
                ui.label(egui::RichText::new(format!("⚠ {text}")).color(crate::theme::Tokens::get().warn)).on_hover_text(crate::tl!(
                    "Not at the height of this room. A false ceiling over several rooms only moves when they all have the same height."
                ));
            } else {
                read_only(ui, &text);
            }
        });
    }
    if let Some(v) = shared(&spaces.iter().map(|p| p.volume_m3().map(|v| format!("{v:.1} m³")).unwrap_or_default()).collect::<Vec<_>>())
        && !v.is_empty()
    {
        prop_row(ui, "Volume", |ui| read_only(ui, &v));
    }
    for (label, key, id, value, by_default) in [
        (
            "Heated to (°C)",
            "winterTemp",
            "space_winter",
            spaces.iter().map(SpaceParams::winter_c).collect::<Vec<_>>(),
            spaces.iter().all(|p| p.options.winter_c.is_none()),
        ),
        (
            "Cooled to (°C)",
            "summerTemp",
            "space_summer",
            spaces.iter().map(SpaceParams::summer_c).collect::<Vec<_>>(),
            spaces.iter().all(|p| p.options.summer_c.is_none()),
        ),
    ] {
        let shown = shared(&value.iter().map(|t| format!("{t:.1}")).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, label, |ui| {
            let typed = edit_field(ui, ui.scope_id().with((id, ids)), shown);
            if by_default {
                ui.label(egui::RichText::new(crate::tl!("default")).color(Tokens::get().text_dim)).on_hover_text(crate::tl!(
                    "Code de l'énergie: heating limited to 19 °C on average (art. R241-26), cooling only above 26 °C (art. R241-30). Type a value to change it; empty goes back to it."
                ));
            }
            if let Some(t) = typed.filter(|t| t != VARIES) {
                // Empty: back to the default of the Code de l'énergie.
                if t.trim().is_empty() {
                    action = edit(key, Value::Null);
                } else if let Some(v) = number(Some(t.replace(',', ".")), bad) {
                    action = edit(key, json!(v));
                }
            }
        });
    }
    for (label, key, on) in
        [("Heated", "heated", spaces.iter().all(|p| p.options.heated)), ("Cooled", "cooled", spaces.iter().all(|p| p.options.cooled))]
    {
        let mut on = on;
        prop_row(ui, label, |ui| {
            if ui.checkbox(&mut on, "").changed() {
                action = edit(key, json!(on));
            }
        });
    }
    action
}

// =====================================================================================
// Air terminals
// =====================================================================================

pub(crate) const TERMINAL_KINDS: &[(&str, &str)] = &[
    ("louvre", "Louvre"),
    ("swirl", "Swirl diffuser"),
    ("transfer", "Transfer grille"),
    ("squareCeiling", "Square ceiling diffuser"),
    ("round", "Round diffuser"),
    ("rectangular", "Rectangular grille"),
    ("linear", "Slot diffuser"),
    ("extract", "Extract valve"),
];

fn kind_label(k: TerminalKind) -> &'static str {
    TERMINAL_KINDS.iter().find(|(n, _)| *n == k.name()).map_or(VARIES, |(_, l)| l)
}

fn terminal_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], ts: &[TerminalParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("airterminaledit", json!({ "handles": ids, key: value })));
    group(ui, "Air Terminal");
    let kind = shared(&ts.iter().map(|t| t.model.kind).collect::<Vec<_>>());
    prop_row(ui, "Type", |ui| {
        if let Some(k) = choice(ui, kind.map_or(VARIES, kind_label), TERMINAL_KINDS) {
            action = edit("type", json!(k));
        }
    });
    let model = shared(&ts.iter().map(|t| t.model.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    let models: Vec<String> = std::iter::once("auto".to_string())
        .chain(d.available_air_terminal_models().into_iter().filter(|m| kind.is_none_or(|k| m.kind == k)).map(|m| m.name))
        .collect();
    prop_row(ui, "Model", |ui| {
        if let Some(m) = pick_menu(ui, &model, models) {
            action = edit("model", json!(m));
        }
    });
    let flow = shared(&ts.iter().map(|t| format!("{:.0}", t.flow_m3h)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Flow (m³/h)", |ui| {
        if let Some(f) = number(edit_field(ui, ui.scope_id().with(("term_flow", &ids)), flow), bad) {
            action = edit("flow", json!(f));
        }
    });
    // Nothing is connected to a transfer grille.
    if ts.iter().any(|t| t.model.kind.is_ducted()) {
        let neck = shared(&ts.iter().map(|t| format!("{:.0}", t.model.neck_mm)).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Duct connection (mm)", |ui| {
            if let Some(d) = number(edit_field(ui, ui.scope_id().with(("term_neck", &ids)), neck).filter(|t| t != VARIES), bad) {
                action = edit("neck", json!(d));
            }
        });
        prop_row(ui, "Usual diameters", |ui| {
            let usual = cadcraft_doc::USUAL_NECKS_MM.map(|d| format!("Ø {d:.0}"));
            if let Some(d) = pick_menu(ui, "Ø", usual).and_then(|t| t.trim_start_matches(['Ø', ' ']).parse::<f64>().ok()) {
                action = edit("neck", json!(d));
            }
        });
    }
    let air = shared(&ts.iter().map(|t| t.air).collect::<Vec<_>>());
    prop_row(ui, "Air", |ui| {
        let shown = air.map_or(VARIES, |a| match a {
            AirDirection::Supply => "Supply",
            AirDirection::Extract => "Extract",
            AirDirection::Fresh => "Fresh air",
            AirDirection::Exhaust => "Exhaust air",
        });
        let items = [("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust air")];
        if let Some(a) = choice(ui, shown, &items) {
            action = edit("air", json!(a));
        }
    });
    if let Some(m) = shared(&ts.iter().map(|t| t.model.clone()).collect::<Vec<_>>()) {
        group(ui, "Model");
        let face = if m.kind == TerminalKind::Round || m.kind == TerminalKind::Extract {
            format!("Ø {:.0} mm", m.width_mm)
        } else {
            format!("{:.0} × {:.0} mm", m.width_mm, m.depth_mm)
        };
        prop_row(ui, "Face", |ui| read_only(ui, &face));
        prop_row(ui, "Largest flow", |ui| read_only(ui, &format!("{:.0} m³/h", m.max_flow_m3h)));
        prop_row(ui, "Pressure drop", |ui| read_only(ui, &format!("{:.0} Pa", m.pressure_drop_pa)));
        if ts.iter().any(|t| t.flow_m3h > m.max_flow_m3h) {
            prop_row(ui, "Check", |ui| read_only(ui, "Flow above the model's largest"));
        }
    }
    noise_row(ui, ("airterminaledit", "noise"), &ids, ts.iter().map(|t| t.model.noise_db).collect(), bad, &mut action);
    altitude_row(ui, "airterminaledit", &ids, ts.iter().map(|t| t.bottom_mm).collect(), bad, &mut action);
    action
}

// =====================================================================================
// Openings
// =====================================================================================

fn opening_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], openings: &[OpeningParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("openingedit", json!({ "handles": ids, key: value })));
    group(ui, "Opening");
    let kind = shared(&openings.iter().map(|o| o.kind).collect::<Vec<_>>());
    let windows = kind == Some(OpeningKind::Window);
    prop_row(ui, "Type", |ui| {
        let label = |k: OpeningKind| match k {
            OpeningKind::Door => "Door",
            OpeningKind::DoubleDoor => "Double door",
            OpeningKind::Window => "Window",
            OpeningKind::Bay => "Bay",
        };
        let items = [("door", "Door"), ("doubleDoor", "Double door"), ("window", "Window"), ("bay", "Bay")];
        if let Some(k) = choice(ui, kind.map_or(VARIES, label), &items) {
            action = edit("type", json!(k));
        }
    });
    for (key, label, get) in [
        ("width", "Width (mm)", (|o: &OpeningParams| o.width_mm) as fn(&OpeningParams) -> f64),
        ("height", "Height (mm)", |o| o.height_mm),
        ("sill", "Sill (mm)", |o| o.sill_mm),
    ] {
        elec_number(ui, ("openingedit", label, key, false), &ids, openings.iter().map(|o| Some(get(o))).collect(), bad, &mut action);
        // The usual widths of doors, beside the free one.
        let usual: &[f64] = match kind {
            Some(OpeningKind::Door) => &cadcraft_doc::DOOR_WIDTHS_MM,
            Some(OpeningKind::DoubleDoor) => &cadcraft_doc::DOUBLE_DOOR_WIDTHS_MM,
            _ => &[],
        };
        if key == "width" && !usual.is_empty() {
            prop_row(ui, "Usual widths", |ui| {
                ui.menu_button(crate::i18n::t("Choose..."), |ui| {
                    for w in usual {
                        if ui.button(lengths::with_unit(ui, *w)).clicked() {
                            action = edit("width", json!(w));
                            ui.close();
                        }
                    }
                });
            });
        }
    }
    if windows {
        prop_row(ui, "Usual sizes", |ui| {
            ui.menu_button(crate::i18n::t("Choose..."), |ui| {
                for (w, h, sill) in cadcraft_doc::WINDOW_SIZES_MM {
                    if ui.button(lengths::pair(ui, " x ", w, h)).clicked() {
                        action = Some(("openingedit", json!({ "handles": ids, "width": w, "height": h, "sill": sill })));
                        ui.close();
                    }
                }
            });
        });
    }
    if openings.iter().all(OpeningParams::is_door) {
        const RATINGS: [(&str, &str); 5] = [("0", "None"), ("30", "EI 30"), ("60", "EI 60"), ("90", "EI 90"), ("120", "EI 120")];
        let rating = shared(&openings.iter().map(|o| o.fire_ei.unwrap_or(0)).collect::<Vec<_>>());
        prop_row(ui, "Fire rating", |ui| {
            let shown = rating.and_then(|r| RATINGS.iter().find(|x| x.0 == r.to_string())).map_or(VARIES, |x| x.1);
            if let Some(v) = choice(ui, shown, &RATINGS) {
                action = edit("fireRating", v.parse::<u32>().ok().filter(|m| *m > 0).map_or(Value::Null, |m| json!(m)));
            }
        });
        if rating != Some(0) {
            prop_row(ui, "Written on the plan", |ui| {
                let mut on = openings.iter().all(|o| o.show_fire);
                if ui.checkbox(&mut on, "").changed() {
                    action = edit("showFire", json!(on));
                }
            });
        }
    }
    action = opening_thermal::thermal_rows(ui, d, &ids, openings, bad).or(action);
    // How far its leaves are open, and the outer sill of a window.
    let sliding = openings.iter().all(|o| o.style.percent());
    // Without the shutter, which turns the side of an opening whose leaves do not move.
    let swings = openings.iter().all(|o| OpeningParams { shutter: None, ..o.clone() }.turns().0 && !o.style.percent());
    let open_label = if sliding { "Leaves open (%)" } else { "Leaves open (°)" };
    for (key, label, shown, get) in [
        ("openDeg", open_label, sliding || swings, (|o: &OpeningParams| o.open()) as fn(&OpeningParams) -> f64),
        ("sillOut", "Outer sill, standing out (mm)", windows, |o| o.sill_out_mm),
        ("sillOver", "Outer sill, past each side (mm)", windows, |o| o.sill_over_mm),
        ("flashing", "Flashing over the sill, standing out (mm)", windows, |o| o.flashing_mm),
    ] {
        if !shown {
            continue;
        }
        elec_number(ui, ("openingedit", label, key, false), &ids, openings.iter().map(|o| Some(get(o))).collect(), bad, &mut action);
    }
    if openings.iter().all(OpeningParams::is_door) {
        let value = shared(&openings.iter().map(|o| format!("{:.0}", o.leaf_thickness_mm())).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Leaf thickness (mm)", |ui| {
            if let Some(v) = number(edit_field(ui, ui.scope_id().with(("opening", "leaf", &ids)), value), bad) {
                action = edit("leaf", json!(v));
            }
        });
    }
    action = shutter_rows(ui, &ids, openings, bad).or(action);
    if windows {
        action = window_finish(ui, d, &ids, openings).or(action);
    }
    // Distances to the edge of the opening, from the face at each end of the wall segment it is in (the
    // face of the wall it meets, or its end): typing one moves it.
    if let ([o], [h]) = (openings, sel)
        && let Some((_, hit)) = d.opening_host(*h)
    {
        let mm = o.units.mm_per_unit;
        let (from_start, from_end) = ((hit.along - o.width() / 2.0 - hit.start_face) * mm, (hit.end_face - hit.along - o.width() / 2.0) * mm);
        for (from, label, value) in [("start", "From the start (mm)", from_start), ("end", "From the end (mm)", from_end)] {
            let now = lengths::text(ui, label, value.round());
            data_row(ui, &lengths::label(ui, label), |ui| {
                let typed = edit_field(ui, ui.scope_id().with(("opening_distance", from, &ids)), now);
                if let Some(v) = lengths::read(ui, label, typed, bad) {
                    action = Some(("openingedit", json!({ "handles": ids, "distance": v, "from": from })));
                }
            });
        }
    }
    // Every door and window whose leaves swing (its model says so) takes the side; one with a single leaf, the hinge too.
    if openings.iter().any(|o| o.turns().0) {
        let side = shared(&openings.iter().map(|o| o.flip_side).collect::<Vec<_>>());
        prop_row(ui, "Swing", |ui| {
            let shown = side.map_or(VARIES, |f| if f { "Right" } else { "Left" });
            if let Some(v) = choice(ui, shown, &[("left", "Left"), ("right", "Right")]) {
                action = edit("flipSide", json!(v == "right"));
            }
        });
    }
    if openings.iter().any(|o| o.turns().1) {
        let hand = shared(&openings.iter().map(|o| o.flip_hand).collect::<Vec<_>>());
        prop_row(ui, "Hinge", |ui| {
            let shown = hand.map_or(VARIES, |f| if f { "End" } else { "Start" });
            if let Some(v) = choice(ui, shown, &[("start", "Start"), ("end", "End")]) {
                action = edit("flipHand", json!(v == "end"));
            }
        });
    }
    action
}

/// The shutter of the openings, how far it is open and the height of its box.
fn shutter_rows(ui: &mut egui::Ui, ids: &[String], openings: &[OpeningParams], bad: &mut Option<String>) -> Action {
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("openingedit", json!({ "handles": ids, key: value })));
    let shutter = shared(&openings.iter().map(|o| o.shutter).collect::<Vec<_>>());
    prop_row(ui, "Shutter", |ui| {
        let items: Vec<(&str, &str)> = std::iter::once(("none", "No shutter")).chain(ShutterKind::ALL.map(|k| (k.name(), k.label()))).collect();
        let shown = shutter.map_or(VARIES, |s| s.map_or("No shutter", ShutterKind::label));
        if let Some(k) = choice(ui, shown, &items) {
            action = edit("shutter", json!(k));
        }
    });
    if openings.iter().all(|o| o.shutter.is_some()) {
        let open = shared(&openings.iter().map(|o| format!("{:.0}", o.shutter_open_pct())).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Shutter open (%)", |ui| {
            if let Some(v) = number(edit_field(ui, ui.scope_id().with(("opening", "shutterOpen", ids)), open), bad) {
                action = edit("shutterOpen", json!(v));
            }
        });
    }
    if openings.iter().all(|o| o.shutter_box_height_mm().is_some()) {
        let high = openings.iter().map(OpeningParams::shutter_box_height_mm).collect();
        elec_number(ui, ("openingedit", "Shutter box height (mm)", "shutterBox", false), ids, high, bad, &mut action);
    }
    action
}

/// What the outer sill of the windows is made of, their drip, and the style that keeps these choices.
fn window_finish(ui: &mut egui::Ui, d: &Drawing, ids: &[String], openings: &[OpeningParams]) -> Action {
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("openingedit", json!({ "handles": ids, key: value })));
    let sill = shared(&openings.iter().map(OpeningParams::sill).collect::<Vec<_>>());
    prop_row(ui, "Outer sill, type", |ui| {
        let items = SillKind::ALL.map(|k| (k.name(), k.label()));
        if let Some(k) = choice(ui, sill.map_or(VARIES, SillKind::label), &items) {
            action = edit("sillKind", json!(k));
        }
    });
    if openings.iter().any(|o| OpeningParams { drip: true, ..o.clone() }.has_drip()) {
        let drip = shared(&openings.iter().map(|o| o.drip).collect::<Vec<_>>());
        prop_row(ui, "Drip on the leaves", |ui| {
            if let Some(v) = choice(ui, drip.map_or(VARIES, |x| if x { "Yes" } else { "No" }), &[("yes", "Yes"), ("no", "No")]) {
                action = edit("drip", json!(v == "yes"));
            }
        });
    }
    let style = shared(&openings.iter().map(|o| o.window_style.clone()).collect::<Vec<_>>());
    prop_row(ui, "Window style", |ui| {
        let none = crate::tl!("None");
        let shown = style.as_deref().map_or(crate::i18n::t(VARIES), |s| if s.is_empty() { none } else { s });
        ui.menu_button(shown, |ui| {
            for name in std::iter::once(String::new()).chain(d.window_styles().into_keys()) {
                if ui.button(if name.is_empty() { none } else { name.as_str() }).clicked() {
                    action = edit("windowStyle", json!(name));
                    ui.close();
                }
            }
        });
    });
    prop_row(ui, "Save as window style", |ui| {
        if let Some(name) = edit_field(ui, ui.scope_id().with(("window_style", ids)), String::new()) {
            action = edit("saveStyle", json!(name));
        }
    });
    action
}

// =====================================================================================
// Height zones
// =====================================================================================

fn zone_section(ui: &mut egui::Ui, sel: &[Handle], zones: &[ZoneParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("zoneedit", json!({ "handles": ids, key: value })));
    group(ui, "Height Zone");
    let name = shared(&zones.iter().map(|z| z.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("zone_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    elec_number(
        ui,
        ("zoneedit", "Height available (mm)", "voidHeight", false),
        &ids,
        zones.iter().map(|z| Some(z.void_height_mm)).collect(),
        bad,
        &mut action,
    );
    // The altitude of the underside of the ducts: empty or 0 for none.
    altitude_row(ui, "zoneedit", &ids, zones.iter().map(|z| z.bottom_mm).collect(), bad, &mut action);
    lengths::zero_clears(&mut action, "altitude");
    // A free line written under the height: "Under the beam", for instance.
    let note = shared(&zones.iter().map(|z| z.note.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Note", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("zone_note", &ids)), note).filter(|n| n != VARIES) {
            action = edit("note", json!(n));
        }
    });
    action
}

// =====================================================================================
// Equipment (chillers, outdoor and indoor units)
// =====================================================================================

/// The name of an equipment model as it is read: a library name in the language of the interface, another as it is.
pub(crate) fn model_label(name: &str) -> String {
    cadcraft_doc::model_name_with(name, |w| crate::i18n::t(w).to_string()).unwrap_or_else(|| crate::i18n::t(name).to_string())
}

fn equipment_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], items: &[cadcraft_doc::EquipmentParams], bad: &mut Option<String>) -> Action {
    use cadcraft_doc::EquipmentKind;
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("equipmentedit", json!({ "handles": ids, key: value })));
    group(ui, "Equipment");
    let name = shared(&items.iter().map(|e| e.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("equip_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    let kind = shared(&items.iter().map(|e| e.kind).collect::<Vec<_>>());
    prop_row(ui, "Type", |ui| {
        let all: Vec<(&'static str, &'static str)> =
            EquipmentKind::ALL.iter().map(|k| (k.name(), super::building::equipment_kind_label(*k))).collect();
        if let Some(k) = choice(ui, kind.map_or(VARIES, super::building::equipment_kind_label), &all) {
            action = edit("kind", json!(k));
        }
    });
    // The model: choosing one gives its values, which stay the user's to change afterwards.
    let model = shared(&items.iter().map(|e| e.model.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Model", |ui| {
        // The panel radiators are many: a list for each type.
        if kind == Some(EquipmentKind::Radiator) {
            let shown = if model.is_empty() { "—".to_string() } else { model_label(&model) };
            egui::containers::menu::MenuButton::from_button(egui::Button::new(shown).truncate()).ui(ui, |ui| {
                let models = cadcraft_doc::equipment_models_of(&d.available_equipment_models(), EquipmentKind::Radiator);
                let mut groups: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
                for m in models {
                    let family = m.name.rsplitn(3, ' ').last().and_then(|f| f.rsplit_once(' ')).map_or(m.name.as_str(), |(f, _)| f).to_string();
                    groups.entry(family).or_default().push(m.name);
                }
                for (family, names) in groups {
                    ui.menu_button(model_label(&family), |ui| {
                        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                            for n in names {
                                if ui.button(model_label(&n)).clicked() {
                                    action = edit("model", json!(n));
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            });
            return;
        }
        let names: Vec<String> = kind
            .map(|k| cadcraft_doc::equipment_models_of(&d.available_equipment_models(), k).into_iter().map(|m| m.name).collect())
            .unwrap_or_default();
        let shown = if model.is_empty() { "—".to_string() } else { model_label(&model) };
        let labels: Vec<String> = names.iter().map(|n| model_label(n)).collect();
        if let Some(n) = pick_menu(ui, &shown, labels.clone()).and_then(|c| names.get(labels.iter().position(|l| *l == c)?).cloned()) {
            action = edit("model", json!(n));
        }
    });
    // The values of this equipment kept as a model of the drawing, to give them to other equipment by name.
    if let [only] = sel {
        prop_row(ui, "Save as model of the drawing", |ui| {
            if let Some(name) = edit_field(ui, ui.scope_id().with(("equip_model_save", only)), String::new()).filter(|n| !n.trim().is_empty()) {
                action = Some(("equipmentmodelsave", json!({ "handle": only.hex(), "name": name.trim() })));
            }
        });
    }
    prop_row(ui, "Reference", |ui| {
        let reference = shared(&items.iter().map(|e| e.reference.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        if let Some(r) = edit_field(ui, ui.scope_id().with(("equip_ref", &ids)), reference).filter(|r| r != VARIES) {
            action = edit("reference", json!(r));
        }
    });
    // The electrical power it draws and the circuit that feeds it.
    let electric =
        shared(&items.iter().map(|e| e.electric_kw.map_or(String::new(), |f| format!("{f}"))).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Electrical power (kW)", |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("equip_elec", &ids)), electric).filter(|t| t != VARIES) {
            if t.trim().is_empty() {
                action = edit("electricKw", Value::Null);
            } else if let Some(n) = number(Some(t), bad) {
                action = edit("electricKw", json!(n));
            }
        }
    });
    let on = shared(&items.iter().map(|e| e.circuit.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Circuit", |ui| {
        if let Some(c) = edit_field(ui, ui.scope_id().with(("equip_circuit", &ids)), on).filter(|c| c != VARIES) {
            action = edit("circuit", json!(c.trim()));
        }
    });
    let addr = shared(&items.iter().map(|e| e.address.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Address", |ui| {
        if let Some(c) = edit_field(ui, ui.scope_id().with(("equip_address", &ids)), addr).filter(|c| c != VARIES) {
            action = edit("address", json!(c.trim()));
        }
    });
    if items.iter().all(|e| e.kind == EquipmentKind::Manifold) {
        elec_number(
            ui,
            ("equipmentedit", "Loops", "loops", false),
            &ids,
            items.iter().map(|e| Some(f64::from(e.outlets))).collect(),
            bad,
            &mut action,
        );
        if let [one] = items {
            super::floorloop::settings(ui, d, &one.name);
        }
    }
    // Numbers: empty clears a power or the weight. A VRV outdoor unit's power is in CV.
    let all_vrv = items.iter().all(|e| e.kind == EquipmentKind::VrfOutdoor);
    type Get = fn(&cadcraft_doc::EquipmentParams) -> Option<f64>;
    let numbers: [(&str, &str, Get, bool); 12] = [
        (if all_vrv { "Power (CV)" } else { "Power (kW)" }, "capacityKw", |e| e.capacity_kw, true),
        ("Heating power (kW)", "heatingKw", |e| e.heating_kw, true),
        ("Length (mm)", "length", |e| Some(e.length_mm), false),
        ("Width (mm)", "width", |e| Some(e.width_mm), false),
        ("Height (mm)", "height", |e| Some(e.height_mm), false),
        ("Weight (kg)", "weight", |e| e.weight_kg, true),
        ("Air flow (m³/h)", "airFlow", |e| e.air_m3h, true),
        ("Noise on the sheet (dB(A))", "noise", |e| e.noise_dba, true),
        ("Fans", "fans", |e| Some(f64::from(e.fans)), false),
        ("Service clearance (mm)", "clearance", |e| Some(e.clearance_mm), false),
        ("Plenum depth (mm)", "plenum", |e| Some(e.plenum_mm), false),
        ("Refrigerant charge (kg)", "charge", |e| e.charge_kg, true),
    ];
    // The refrigerant and its charge are those of the system an outdoor unit of a refrigerant link is the head of.
    let refrigerant_system = items.iter().all(|e| e.kind.is_refrigerant_outdoor());
    // The fans are drawn on the units that stand outdoors and on unit coolers: no row for the others.
    let any_outdoor = items.iter().any(|e| e.kind.is_outdoor() || e.kind == EquipmentKind::UnitCooler);
    // A plenum is drawn on the units that take ducts only.
    let all_ducted = items.iter().all(|e| e.kind.takes_ducts());
    for (label, key, get, clearable) in
        numbers.into_iter().filter(|n| (n.1 != "fans" || any_outdoor) && (n.1 != "charge" || refrigerant_system) && (n.1 != "plenum" || all_ducted))
    {
        elec_number(ui, ("equipmentedit", label, key, clearable), &ids, items.iter().map(get).collect(), bad, &mut action);
    }
    super::fancoil::section(ui, &ids, items, bad, &mut action);
    if refrigerant_system {
        prop_row(ui, "Refrigerant", |ui| {
            let r = shared(&items.iter().map(|e| e.refrigerant.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
            if let Some(t) = edit_field(ui, ui.scope_id().with(("equip_refrigerant", &ids)), r).filter(|t| t != VARIES) {
                action = edit("refrigerant", json!(t));
            }
        });
    }
    // A ducted unit: the duct connections, each with its size, on the side the air comes in by (left) or goes out by (right). Typed as a list of sizes: one
    // for each connection ("315, 400x250" is two). A duct laid on a side gives the unit its connection by itself.
    if items.iter().all(|e| e.kind.takes_ducts()) {
        let size_text = |sizes: Vec<cadcraft_doc::RiserSize>| -> String {
            sizes.iter().map(|z| z.label().replace('Ø', "").replace('×', "x")).collect::<Vec<_>>().join(", ")
        };
        for (count_label, label, key, inlet) in [
            ("Number of air inlets", "Air inlets (sizes, mm)", "inlets", true),
            ("Number of air outlets", "Air outlets (sizes, mm)", "outlets", false),
        ] {
            // How many: a unit that was given none has one of each, as it is drawn.
            let n = shared(&items.iter().map(|e| if e.air_ports.is_empty() { 1 } else { e.air_sizes(inlet).len() }).collect::<Vec<_>>());
            let shown = n.map_or_else(|| VARIES.to_string(), |n| n.to_string());
            prop_row(ui, count_label, |ui| {
                if let Some(c) = edit_field(ui, ui.scope_id().with(("equip_air_count", key, &ids)), shown)
                    .filter(|t| t != VARIES)
                    .and_then(|t| number(Some(t), bad))
                {
                    // A whole number: the engine reads it as one (a float such as 3.0 is accepted too).
                    action = edit(if inlet { "inletCount" } else { "outletCount" }, json!(c.round().max(0.0) as u64));
                }
            });
            let v = shared(&items.iter().map(|e| size_text(e.air_sizes(inlet))).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
            prop_row(ui, label, |ui| {
                if let Some(t) = edit_field(ui, ui.scope_id().with(("equip_air", key, &ids)), v).filter(|t| t != VARIES) {
                    action = edit(key, json!(t.trim()));
                }
            });
        }
    }
    // The connections of the other equipment: a text written beside it on the plan (a pipe size, say).
    if items.iter().all(|e| !e.kind.takes_ducts()) {
        prop_row(ui, "Connections (text on the plan)", |ui| {
            let c = shared(&items.iter().map(|e| e.connections.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
            if let Some(t) = edit_field(ui, ui.scope_id().with(("equip_conn", &ids)), c).filter(|t| t != VARIES) {
                action = edit("connections", json!(t));
            }
        });
    }
    // Whether the size is written beside the equipment.
    let size_shown = shared(&items.iter().map(|e| e.show_size).collect::<Vec<_>>());
    prop_row(ui, "Show size", |ui| {
        let mut on = size_shown == Some(true);
        if ui.checkbox(&mut on, "").changed() {
            action = edit("showSize", json!(on));
        }
    });
    altitude_row(ui, "equipmentedit", &ids, items.iter().map(|e| e.bottom_mm).collect(), bad, &mut action);
    action
}

// =====================================================================================
// Risers
// =====================================================================================

/// The Properties group of risers of cables or of a bus: name, direction, shaft and height, and the lines each holds (its use, its circuit or bus, its
/// section and its loads); lines are added and removed.
fn cable_riser_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], risers: &[RiserParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("riseredit", json!({ "handles": ids, key: value })));
    group(ui, "Cable riser");
    let name = shared(&risers.iter().map(|r| r.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("criser_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    let up = shared(&risers.iter().map(|r| r.up).collect::<Vec<_>>());
    prop_row(ui, "Direction", |ui| {
        let shown = up.map_or(VARIES, |u| if u { "Goes up" } else { "Goes down" });
        if let Some(d) = choice(ui, shown, &[("up", "Goes up"), ("down", "Goes down")]) {
            action = edit("direction", json!(d));
        }
    });
    for (label, key, pick) in [("Shaft width (mm)", "width", 0), ("Shaft depth (mm)", "depth", 1)] {
        let sides = risers.iter().map(|r| Some(if pick == 0 { r.shaft_mm().0 } else { r.shaft_mm().1 })).collect();
        elec_number(ui, ("riseredit", label, key, false), &ids, sides, bad, &mut action);
    }
    elec_number(
        ui,
        ("riseredit", "Height, floor to floor (mm)", "height", true),
        &ids,
        risers.iter().map(|r| r.height_mm).collect(),
        bad,
        &mut action,
    );
    riser_turn_row(ui, d, sel, "riseredit", bad, &mut action);
    // The lines of one riser: each is a cable (or a bus) that goes through the shaft.
    let [r] = risers else { return action };
    for (i, line) in r.cable.lines.iter().enumerate() {
        let n = i + 1;
        let line_edit = |key: &str, value: Value| Some(("riseredit", json!({ "handles": ids, "line": { "index": n, key: value } })));
        let use_label = crate::tf!("Line {n}: use", n = n);
        prop_row(ui, &use_label, |ui| {
            let shown = match line.usage {
                CableUsage::Power => "Power",
                CableUsage::Lighting => "Lighting",
                CableUsage::Data => "Data",
                CableUsage::Safety => "Safety",
                CableUsage::Bus => "Control bus",
                CableUsage::Remote => "Remote control",
                CableUsage::Earth => "Earth",
                CableUsage::Solar => "Solar",
            };
            let items = [
                ("power", "Power"),
                ("lighting", "Lighting"),
                ("data", "Data"),
                ("safety", "Safety"),
                ("bus", "Control bus"),
                ("remote", "Remote control"),
            ];
            if let Some(u) = choice(ui, shown, &items) {
                action = line_edit("usage", json!(u));
            }
        });
        let circuit_label = crate::tf!("Line {n}: circuit or bus", n = n);
        prop_row(ui, &circuit_label, |ui| {
            if let Some(c) = edit_field(ui, ui.scope_id().with(("criser_circuit", n, &ids)), line.circuit.clone()) {
                action = line_edit("circuit", json!(c.trim()));
            }
        });
        // The cable as it is written: "3G1.5", "2x0.75 blindé", or a section alone.
        let cable_label = crate::tf!("Line {n}: section or cable (3G1.5, 2x0.75…)", n = n);
        prop_row(ui, &cable_label, |ui| {
            let shown = line.cable_text().map(|t| t.replace(" mm²", "")).unwrap_or_default();
            if let Some(t) = edit_field(ui, ui.scope_id().with(("criser_cable", n, &ids)), shown) {
                action = line_edit("section", if t.trim().is_empty() { Value::Null } else { json!(t.trim()) });
            }
        });
        // The way of the line at this level: the riser's, or its own (up, down, or passing through going up or down).
        let way_label = crate::tf!("Line {n}: direction", n = n);
        prop_row(ui, &way_label, |ui| {
            let items = [
                ("auto", "As the riser"),
                ("up", "Goes up"),
                ("down", "Goes down"),
                ("throughUp", "Passes through, going up"),
                ("throughDown", "Passes through, going down"),
            ];
            let key = line.way.map_or("auto", cadcraft_doc::LineWay::name);
            let shown = items.iter().find(|(k, _)| *k == key).map_or("As the riser", |(_, w)| w);
            if let Some(k) = choice(ui, shown, &items) {
                action = line_edit("way", json!(k));
            }
        });
        // A colour of its own for the line, chosen as a layer's is (kept as "#rrggbb"); none: the colour of its circuit's wire.
        let colour_label = crate::tf!("Line {n}: colour", n = n);
        prop_row(ui, &colour_label, |ui| {
            let own = line.own_colour().and_then(cadcraft_doc::parse_hex_colour).map(|(r, g, b)| cadcraft_color::Rgb(r, g, b));
            let id = ui.scope_id().with(("criser_colour", n, &ids));
            let width = (ui.available_width() - 30.0).max(60.0);
            let picked = match own {
                Some(rgb) => crate::layers::color_button(ui, id, cadcraft_color::Color::True(rgb), false, width),
                None => crate::layers::color_button_resolved(
                    ui,
                    id,
                    cadcraft_color::Color::ByLayer,
                    // The colour of the layer of its circuit's cables, as the line is drawn.
                    d.layers
                        .iter()
                        .find(|l| l.name.eq_ignore_ascii_case(line.piece_layer()))
                        .map_or(cadcraft_color::Rgb(255, 255, 255), |l| l.color.resolve(cadcraft_color::Color::WHITE, cadcraft_color::Color::WHITE)),
                    "Circuit colour",
                    false,
                    width,
                ),
            };
            if let Some(c) = picked {
                let cadcraft_color::Rgb(r, g, b) = c.resolve(cadcraft_color::Color::WHITE, cadcraft_color::Color::WHITE);
                action = line_edit("colour", json!(format!("#{r:02x}{g:02x}{b:02x}")));
            }
            if own.is_some() && ui.small_button("×").on_hover_text(crate::i18n::t("Back to the circuit colour")).clicked() {
                action = line_edit("colour", Value::Null);
            }
        });
        let mut numbers: Vec<(String, &str, Option<f64>)> = Vec::new();
        if !line.usage.is_signal() {
            numbers.push((crate::tf!("Line {n}: load (kW)", n = n), "load", line.load_kw));
            numbers.push((crate::tf!("Line {n}: load from other floors (kW)", n = n), "incomingLoad", line.incoming_load_kw));
        }
        for (label, key, value) in numbers {
            let shown = value.map_or(String::new(), |f| format!("{f}"));
            prop_row(ui, &label, |ui| {
                if let Some(t) = edit_field(ui, ui.scope_id().with(("criser_num", n, key, &ids)), shown) {
                    if t.trim().is_empty() {
                        action = line_edit(key, Value::Null);
                    } else if let Some(f) = number(Some(t), bad) {
                        action = line_edit(key, json!(f));
                    }
                }
            });
        }
    }
    prop_row(ui, "Lines", |ui| {
        if let Some(usage) = pick_menu(ui, crate::i18n::t("Add a line"), CableUsage::ALL.iter().map(|u| u.name().to_string())) {
            action = edit("addLines", json!([{ "usage": usage }]));
        }
        let names: Vec<String> = r.cable.lines.iter().enumerate().map(|(i, l)| format!("{} {}", i + 1, l.text())).collect();
        let removed =
            pick_menu(ui, crate::i18n::t("Remove a line"), names).and_then(|c| c.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()));
        if let Some(n) = removed {
            action = edit("removeLine", json!(n));
        }
    });
    action
}

fn riser_section(ui: &mut egui::Ui, d: &Drawing, sel: &[Handle], risers: &[RiserParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("riseredit", json!({ "handles": ids, key: value })));
    group(ui, "Riser");
    let name = shared(&risers.iter().map(|r| r.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("riser_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    let air = shared(&risers.iter().map(|r| r.air).collect::<Vec<_>>());
    prop_row(ui, "Air", |ui| {
        let shown = air.map_or(VARIES, |a| match a {
            AirDirection::Supply => "Supply",
            AirDirection::Extract => "Extract",
            AirDirection::Fresh => "Fresh air",
            AirDirection::Exhaust => "Exhaust air",
        });
        let items = [("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust air")];
        if let Some(a) = choice(ui, shown, &items) {
            action = edit("air", json!(a));
        }
    });
    // Where it goes: the plan's arrows and the 3D follow.
    let way = shared(&risers.iter().map(|r| r.way()).collect::<Vec<_>>());
    prop_row(ui, "Direction", |ui| {
        let words = |w: RiserWay| match w {
            RiserWay::Up => "Goes up",
            RiserWay::Down => "Goes down",
            RiserWay::FromAbove => "Comes from above",
            RiserWay::FromBelow => "Comes from below",
            RiserWay::ThroughUp => "Passes through, going up",
            RiserWay::ThroughDown => "Passes through, going down",
        };
        let items = RiserWay::ALL.map(|w| (w.name(), words(w)));
        if let Some(w) = choice(ui, way.map_or(VARIES, words), &items) {
            action = edit("way", json!(w));
        }
    });
    // The shaft (trémie): a rectangle around the same centre.
    for (label, key, pick) in [("Shaft width (mm)", "width", 0), ("Shaft depth (mm)", "depth", 1)] {
        let sides = risers.iter().map(|r| Some(if pick == 0 { r.shaft_mm().0 } else { r.shaft_mm().1 })).collect();
        elec_number(ui, ("riseredit", label, key, false), &ids, sides, bad, &mut action);
    }
    let heights = risers.iter().map(|r| r.height_mm).collect();
    elec_number(ui, ("riseredit", "Height, floor to floor (mm)", "height", true), &ids, heights, bad, &mut action);
    riser_turn_row(ui, d, sel, "riseredit", bad, &mut action);
    // What goes to each of the two other floors: the riser passes through when both are filled.
    for (above, side, key) in [(true, "To the floor above", "above"), (false, "To the floor below", "below")] {
        group(ui, side);
        let sizes: Vec<String> =
            risers.iter().map(|r| r.side(above).0.map_or(String::new(), |s| s.label().replace('Ø', "").replace('×', "x"))).collect();
        prop_row(ui, "Section (mm)", |ui| {
            let now = shared(&sizes).unwrap_or_else(|| VARIES.into());
            if let Some(t) = edit_field(ui, ui.scope_id().with(("riser_size", key, &ids)), now).filter(|t| t != VARIES) {
                action = edit(key, json!({ "size": t.trim() }));
            }
        });
        let flows: Vec<String> = risers.iter().map(|r| r.side(above).1.map_or(String::new(), |f| format!("{f}"))).collect();
        prop_row(ui, "Flow (m³/h)", |ui| {
            let now = shared(&flows).unwrap_or_else(|| VARIES.into());
            if let Some(t) = edit_field(ui, ui.scope_id().with(("riser_flow", key, &ids)), now).filter(|t| t != VARIES) {
                if t.trim().is_empty() {
                    action = edit(key, json!({ "flow": null }));
                } else if let Some(f) = number(Some(t), bad) {
                    action = edit(key, json!({ "flow": f }));
                }
            }
        });
    }
    action
}

// =====================================================================================
// Air handling units
// =====================================================================================

/// How high the underside of connection `k` is over the base of the unit, as its maker's sheet says it, with its altitude from the floor beside it.
fn port_level_row(ui: &mut egui::Ui, u: &AhuParams, (k, name): (usize, &str), ids: &[String], bad: &mut Option<String>, action: &mut Action) {
    const LABEL: &str = "underside over the unit's base (mm)";
    let level = u.port_levels_mm.get(k).copied().flatten();
    let from_floor = level.map(|l| crate::i18n::t("= {a} from the floor").replace("{a}", &lengths::with_unit(ui, l)));
    let label = format!("{} ({})", crate::i18n::t(name), lengths::label(ui, LABEL).replace(" (", ", ").replace(')', ""));
    data_row(ui, &label, |ui| {
        let Some(base) = u.bottom_mm else {
            read_only(ui, from_floor.as_deref().unwrap_or("Unit's altitude first"));
            return;
        };
        let text = level.map_or(String::new(), |l| lengths::text(ui, LABEL, l - base));
        let typed = ui.scope(|ui| {
            ui.set_max_width(if level.is_some() { 70.0 } else { ui.available_width() });
            edit_field(ui, ui.scope_id().with(("ahu_port_level", k, ids)), text)
        });
        if let Some(t) = from_floor {
            ui.label(t);
        }
        let Some(t) = typed.inner else { return };
        let new = if t.trim().is_empty() { None } else { lengths::read(ui, LABEL, Some(t), bad).map(|v| v + base) };
        if new.is_none() && bad.is_some() {
            return;
        }
        let mut levels = u.port_levels_mm.clone();
        levels.resize(u.kind.port_names().len(), None);
        if let Some(slot) = levels.get_mut(k) {
            *slot = new;
        }
        let metres: Vec<Option<f64>> = levels.iter().map(|l| l.map(|mm| mm / 1000.0)).collect();
        *action = Some(("ahuedit", json!({ "handles": ids, "portLevels": metres })));
    });
}

fn ahu_section(ui: &mut egui::Ui, sel: &[Handle], units: &[AhuParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("ahuedit", json!({ "handles": ids, key: value })));
    group(ui, "Air Handling Unit");
    let label_shown = shared(&units.iter().map(|u| !u.hide_label).collect::<Vec<_>>());
    prop_row(ui, "Show label", |ui| {
        let mut on = label_shown == Some(true);
        if ui.checkbox(&mut on, "").changed() {
            action = edit("showLabel", json!(on));
        }
    });
    // A hood drawn on the collar of one air (a unit outdoors), of the model chosen, and the air that takes it: fresh or exhaust, never both.
    let hood = shared(&units.iter().map(|u| u.hood).collect::<Vec<_>>());
    prop_row(ui, "Hood", |ui| {
        let shown = match hood {
            None => VARIES,
            Some(None) => "None",
            Some(Some(m)) => m.label(),
        };
        let items =
            [("none", "None"), ("standard", "Hood"), ("birdMesh", "Hood with bird mesh"), ("gooseneck", "Gooseneck"), ("roofCap", "Roof cap")];
        if let Some(k) = choice(ui, shown, &items) {
            action = edit("hoods", json!(k));
        }
    });
    if hood != Some(None) {
        let on = shared(&units.iter().map(|u| u.hood_on()).collect::<Vec<_>>());
        prop_row(ui, "Hood location", |ui| {
            let shown = match on {
                None => VARIES,
                Some(AirDirection::Exhaust) => "Exhaust air",
                Some(_) => "Fresh air",
            };
            if let Some(k) = choice(ui, shown, &[("fresh", "Fresh air"), ("exhaust", "Exhaust air")]) {
                action = edit("hoodAir", json!(k));
            }
        });
    }
    let kind = shared(&units.iter().map(|p| p.kind).collect::<Vec<_>>());
    prop_row(ui, "Type", |ui| {
        let label = |k: AhuKind| match k {
            AhuKind::DoubleFlow => "Double-flow unit, horizontal",
            AhuKind::SupplyUnit => "Supply unit",
            AhuKind::ExtractUnit => "Extract unit",
            AhuKind::VmcBox => "Ventilation box",
            AhuKind::StackedDoubleFlow => "Double-flow unit, vertical",
            AhuKind::RoofFan => "Roof extract fan",
            AhuKind::DuctFan => "Duct fan",
        };
        let items = [
            ("doubleFlow", "Double-flow unit, horizontal"),
            ("stackedDoubleFlow", "Double-flow unit, vertical"),
            ("supplyUnit", "Supply unit"),
            ("extractUnit", "Extract unit"),
            ("vmcBox", "Ventilation box"),
            ("roofFan", "Roof extract fan"),
            ("ductFan", "Duct fan"),
        ];
        if let Some(k) = choice(ui, kind.map_or(VARIES, label), &items) {
            action = edit("type", json!(k));
        }
    });
    if let Some(k) = kind {
        prop_row(ui, "Model by flow", |ui| {
            ui.menu_button(crate::i18n::t("Choose..."), |ui| {
                if ui.button(crate::i18n::t("From the flow of the network")).clicked() {
                    action = edit("forFlow", json!("network"));
                    ui.close();
                }
                ui.separator();
                for m in cadcraft_doc::ahu_models(k) {
                    let text =
                        format!("{:.0} m³/h - {:.0} x {:.0} x {:.0} mm - {:.0} kg", m.flow_m3h, m.length_mm, m.width_mm, m.height_mm, m.weight_kg);
                    if ui.button(text).clicked() {
                        action = edit("forFlow", json!(m.flow_m3h));
                        ui.close();
                    }
                }
            });
        });
    }
    // A double-flux unit lies flat (its collars side by side at each end) or stands (the two collars of an end one over the other).
    if units.iter().all(|p| matches!(p.kind, AhuKind::DoubleFlow | AhuKind::StackedDoubleFlow)) {
        let vertical = shared(&units.iter().map(|p| p.kind == AhuKind::StackedDoubleFlow).collect::<Vec<_>>());
        prop_row(ui, "Orientation", |ui| {
            let shown = vertical.map_or(VARIES, |v| if v { "Vertical" } else { "Horizontal" });
            if let Some(o) = choice(ui, shown, &[("doubleFlow", "Horizontal"), ("stackedDoubleFlow", "Vertical")]) {
                action = edit("type", json!(o));
            }
        });
    }
    if units.iter().all(|p| p.kind.recovers()) {
        let given = units.iter().map(|u| u.recovery.map_or(String::new(), |r| format!("{}", (1000.0 * r).round() / 10.0))).collect::<Vec<_>>();
        let given = shared(&given).unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Heat recovery (%, maker's sheet)", |ui| {
            if let Some(t) = edit_field(ui, ui.scope_id().with(("ahu_recovery", &ids)), given).filter(|t| t != VARIES) {
                if t.trim().is_empty() {
                    action = edit("recovery", Value::Null);
                } else if let Some(n) = number(Some(t), bad) {
                    action = edit("recovery", json!(n / 100.0));
                }
            }
        });
    }
    let electric =
        shared(&units.iter().map(|e| e.electric_kw.map_or(String::new(), |f| format!("{f}"))).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Electrical power (kW)", |ui| {
        if let Some(t) = edit_field(ui, ui.scope_id().with(("ahu_elec", &ids)), electric).filter(|t| t != VARIES) {
            if t.trim().is_empty() {
                action = edit("electricKw", Value::Null);
            } else if let Some(n) = number(Some(t), bad) {
                action = edit("electricKw", json!(n));
            }
        }
    });
    let on = shared(&units.iter().map(|e| e.circuit.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Circuit", |ui| {
        if let Some(c) = edit_field(ui, ui.scope_id().with(("ahu_circuit", &ids)), on).filter(|c| c != VARIES) {
            action = edit("circuit", json!(c.trim()));
        }
    });
    let addr = shared(&units.iter().map(|e| e.address.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Address", |ui| {
        if let Some(c) = edit_field(ui, ui.scope_id().with(("ahu_address", &ids)), addr).filter(|c| c != VARIES) {
            action = edit("address", json!(c.trim()));
        }
    });
    let name = shared(&units.iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Name", |ui| {
        if let Some(n) = edit_field(ui, ui.scope_id().with(("ahu_name", &ids)), name).filter(|n| !n.trim().is_empty() && n != VARIES) {
            action = edit("name", json!(n));
        }
    });
    // The casing: width x depth on the plan and the height; the make and model and the weight go on its spec block.
    for (label, key, get) in [
        ("Width (mm)", "width", (|u: &AhuParams| Some(u.width_mm)) as fn(&AhuParams) -> Option<f64>),
        ("Depth (mm)", "depth", |u| Some(u.depth_mm)),
        ("Height (mm)", "height", |u| u.height_mm),
        ("Weight (kg)", "weight", |u| u.weight_kg),
    ] {
        elec_number(ui, ("ahuedit", label, key, key == "height" || key == "weight"), &ids, units.iter().map(get).collect(), bad, &mut action);
    }
    let model = shared(&units.iter().map(|p| p.model.clone()).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Make and model", |ui| {
        if let Some(m) = edit_field(ui, ui.scope_id().with(("ahu_model", &ids)), model).filter(|m| m != VARIES) {
            action = edit("model", json!(m));
        }
    });
    // The coils are optional: folded away unless the unit has one. Each power (kW) is the load of the water pipes that end at the unit (an electric coil:
    // a load of its circuit); empty: no such coil.
    let has_a_coil = units.iter().any(|u| {
        let c = &u.coils;
        c.chilled_kw.is_some() || c.hot_kw.is_some() || c.change_over_kw.is_some() || c.direct_expansion_kw.is_some() || c.electric_kw.is_some()
    });
    egui::CollapsingHeader::new(crate::i18n::t("Coils (optional)")).id_salt(ui.scope_id().with(("ahu_coils", &ids))).default_open(has_a_coil).show(
        ui,
        |ui| {
            for (label, key, get) in [
                ("Chilled water coil (kW)", "chilledWater", (|u: &AhuParams| u.coils.chilled_kw) as fn(&AhuParams) -> Option<f64>),
                ("Hot water coil (kW)", "hotWater", |u| u.coils.hot_kw),
                ("Change-over coil (kW)", "changeOver", |u| u.coils.change_over_kw),
                ("Direct expansion coil (kW)", "directExpansion", |u| u.coils.direct_expansion_kw),
                ("Electric coil (kW)", "electric", |u| u.coils.electric_kw),
            ] {
                let v = shared(&units.iter().map(|u| get(u).map_or(String::new(), |f| format!("{f}"))).collect::<Vec<_>>())
                    .unwrap_or_else(|| VARIES.into());
                prop_row(ui, label, |ui| {
                    if let Some(t) = edit_field(ui, ui.scope_id().with(("ahu_coil", key, &ids)), v).filter(|t| t != VARIES) {
                        let value = if t.trim().is_empty() { Some(Value::Null) } else { number(Some(t), bad).map(|n| json!(n)) };
                        if let Some(value) = value {
                            action = Some(("ahuedit", json!({ "handles": ids, "coils": { key: value } })));
                        }
                    }
                });
            }
            // An electric coil is single-phase or three-phase: the circuit that feeds it is checked against it.
            let phases = shared(&units.iter().map(|u| u.coils.electric_single_phase).collect::<Vec<_>>());
            prop_row(ui, "Electric coil phases", |ui| {
                let shown = phases.map_or(VARIES, |single| if single { "Single phase" } else { "Three phase" });
                if let Some(p) = choice(ui, shown, &[("single", "Single phase"), ("three", "Three phase")]) {
                    action = Some(("ahuedit", json!({ "handles": ids, "coils": { "electricPhases": p } })));
                }
            });
        },
    );
    if let [u] = units {
        // The flow of each direction the unit has: typed here it is kept by sizing (empty gives it back); the pressure is read-only.
        let roles = u.roles();
        let ids_u = ids.clone();
        for (label, key, air, f, pa) in [
            ("Supply flow (m³/h)", "flow", AirDirection::Supply, u.flow_m3h, u.pressure_pa),
            ("Extract flow (m³/h)", "extractFlow", AirDirection::Extract, u.extract_flow_m3h, u.extract_pressure_pa),
            ("Fresh air flow (m³/h)", "freshFlow", AirDirection::Fresh, u.fresh_flow_m3h, u.fresh_pressure_pa),
            ("Exhaust air flow (m³/h)", "exhaustFlow", AirDirection::Exhaust, u.exhaust_flow_m3h, u.exhaust_pressure_pa),
        ] {
            if !roles.contains(&air) && f.is_none() {
                continue;
            }
            let typed = u.typed_flows.contains(&air);
            let shown = f.map_or(String::new(), |f| format!("{f:.0}"));
            prop_row(ui, label, |ui| {
                if let Some(t) = edit_field(ui, ui.scope_id().with(("ahu_flow", key, &ids_u)), shown).filter(|t| t != VARIES) {
                    if t.trim().is_empty() {
                        action = Some(("ahuedit", json!({ "handles": ids_u, key: "auto" })));
                    } else if let Some(v) = number(Some(t), bad) {
                        action = Some(("ahuedit", json!({ "handles": ids_u, key: v })));
                    }
                }
            });
            if typed {
                prop_row(ui, "Flow set by", |ui| read_only(ui, crate::i18n::t("User")));
            }
            if let Some(p) = pa {
                prop_row(ui, "Pressure (Pa)", |ui| read_only(ui, &format!("{p:.0} Pa")));
            }
        }
        // The direction of the air at each collar: the ducts that start there take it.
        let roles = u.roles();
        let items = [("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust air")];
        for (k, name) in u.kind.port_names().iter().enumerate() {
            let Some(role) = roles.get(k).copied() else { continue };
            // The orifice of the collar: its shape (none, round, rectangular) and its size; the duct that
            // starts here takes it.
            let size = u.port_sizes.get(k).copied().flatten();
            let text = size.map_or(String::new(), |s| s.label().replace('Ø', "").replace('×', "x"));
            let with = |value: Value| -> Value {
                let mut sizes: Vec<Value> = (0..u.kind.port_names().len())
                    .map(|j| u.port_sizes.get(j).copied().flatten().map_or(Value::Null, |s| json!(s.label().replace('Ø', "").replace('×', "x"))))
                    .collect();
                if let Some(slot) = sizes.get_mut(k) {
                    *slot = value;
                }
                json!(sizes)
            };
            prop_row(ui, &format!("{} ({})", crate::i18n::t(name), crate::i18n::t("section")), |ui| {
                let shown = match size {
                    None => crate::i18n::t("None"),
                    Some(cadcraft_doc::RiserSize::Round { .. }) => crate::i18n::t("Round"),
                    Some(cadcraft_doc::RiserSize::Rectangular { .. }) => crate::i18n::t("Rectangular"),
                };
                let (w, round) = size.map_or((250.0, true), |s| (s.width_mm(), matches!(s, cadcraft_doc::RiserSize::Round { .. })));
                match choice_text(ui, shown, &[("none", "None"), ("round", "Round"), ("rectangular", "Rectangular")]) {
                    Some("none") => action = edit("portSizes", with(Value::Null)),
                    Some("round") if !(size.is_some() && round) => action = edit("portSizes", with(json!(w))),
                    Some("rectangular") if !matches!(size, Some(cadcraft_doc::RiserSize::Rectangular { .. })) => {
                        let h = ((w * 0.75 / 50.0).round() * 50.0).max(100.0);
                        action = edit("portSizes", with(json!(format!("{w:.0}x{h:.0}"))));
                    }
                    _ => {}
                }
            });
            if size.is_some() {
                prop_row(ui, &format!("{} ({})", crate::i18n::t(name), crate::i18n::t("size W×H")), |ui| {
                    if let Some(t) = edit_field(ui, ui.scope_id().with(("ahu_port_size", k, &ids)), text).filter(|t| t != VARIES) {
                        action = edit("portSizes", with(if t.trim().is_empty() { Value::Null } else { json!(t.trim()) }));
                    }
                });
            }
            port_level_row(ui, u, (k, name), &ids, bad, &mut action);
            prop_row(ui, name, |ui| {
                if let Some(c) = choice(ui, items.iter().find(|i| AirDirection::parse(i.0) == Some(role)).map_or("", |i| i.1), &items)
                    && let Some(new) = AirDirection::parse(c)
                {
                    let mut next = roles.clone();
                    if let Some(slot) = next.get_mut(k) {
                        *slot = new;
                    }
                    action = edit("ports", json!(next.iter().map(|r| r.name()).collect::<Vec<_>>()));
                }
            });
        }
    }
    altitude_row(ui, "ahuedit", &ids, units.iter().map(|u| u.bottom_mm).collect(), bad, &mut action);
    action
}

// =====================================================================================
// Ducts
// =====================================================================================

fn duct_kind_label(k: DuctKind) -> &'static str {
    match k {
        DuctKind::Auto => "Auto",
        DuctKind::Main => "Main",
        DuctKind::Branch => "Branch",
        DuctKind::Connection => "Connection",
    }
}

/// The undersides, mm, worked out for the ducts of `sel` that give no altitude; found once for each state of the drawing.
fn laid_lows(ui: &egui::Ui, d: &Drawing, sel: &[Handle]) -> Vec<f64> {
    type Kept = (u64, std::sync::Arc<std::collections::HashMap<Handle, f64>>);
    let (id, token) = (egui::Id::unique("laid_ducts"), d.model.content_token());
    let kept = ui.data(|m| m.get_temp::<Kept>(id)).filter(|k| k.0 == token);
    let (_, laid) = kept.unwrap_or_else(|| {
        let new: Kept = (token, std::sync::Arc::new(cadcraft_doc::laid_ducts(d)));
        ui.data_mut(|m| m.insert_temp(id, new.clone()));
        new
    });
    sel.iter().filter_map(|h| laid.get(h).copied()).collect()
}

/// `laid`: the undersides worked out for those that give none, mm.
fn duct_section(ui: &mut egui::Ui, sel: &[Handle], ds: &[DuctParams], laid: &[f64], len: &dyn Fn(f64) -> String, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    let edit = |key: &str, value: Value| Some(("ductedit", json!({ "handles": ids, key: value })));
    group(ui, "Duct");
    // Unticked: the runs are drawn without their label (ticked only when all of them show it).
    let shown = ds.iter().all(|p| !p.hide_label);
    prop_row(ui, "Show the label", |ui| {
        let mut on = shown;
        if ui.checkbox(&mut on, "").changed() {
            action = edit("label", json!(on));
        }
    });
    let imposed = shared(&ds.iter().map(|p| p.imposed).collect::<Vec<_>>());
    prop_row(ui, "Size set by", |ui| {
        let shown = imposed.map_or(VARIES, |i| if i { "User" } else { "Sizing" });
        // Giving the size back to sizing keeps it until the next DUCTSIZE.
        if let Some(c) = choice(ui, shown, &[("auto", "Sizing"), ("keep", "User")]) {
            if c == "auto" {
                action = edit("diameter", json!("auto"));
            } else if let [p] = ds {
                action = match p.shape {
                    DuctShape::Round => edit("diameter", json!(p.diameter_mm)),
                    DuctShape::Rectangular => Some(("ductedit", json!({ "handles": ids, "width": p.width_mm, "height": p.height_mm }))),
                };
            }
        }
    });
    // The section is chosen here for every duct selected: round, or rectangular (its sides start from the diameter), as sizing would size it.
    let shape = shared(&ds.iter().map(|p| p.shape).collect::<Vec<_>>());
    prop_row(ui, "Section", |ui| {
        let items = [("round", "Round"), ("rectangular", "Rectangular")];
        let shown = match (shape, ds) {
            (Some(s), [p]) => format!("{} ({})", crate::i18n::t(if s == DuctShape::Round { "Round" } else { "Rectangular" }), p.size_label()),
            (Some(s), _) => crate::i18n::t(if s == DuctShape::Round { "Round" } else { "Rectangular" }).to_string(),
            (None, _) => crate::i18n::t(VARIES).to_string(),
        };
        if let Some(c) = choice_text(ui, shown, &items) {
            action = edit("shape", json!(c));
        }
    });
    // A diameter typed makes the duct round, a width or a height rectangular (the missing side is
    // the other one, else the diameter).
    let diameter =
        shared(&ds.iter().map(|p| if p.shape == DuctShape::Round { format!("{:.0}", p.diameter_mm) } else { String::new() }).collect::<Vec<_>>())
            .unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Diameter (mm)", |ui| {
        if let Some(mm) = number(edit_field(ui, ui.scope_id().with(("duct_diameter", &ids)), diameter), bad) {
            action = edit("diameter", json!(mm));
        }
    });
    // A side typed changes that side of every duct selected (the other is the duct's own, or its diameter when it is round); an empty field left as
    // it was changes nothing.
    for (label, key, get) in
        [("Width (mm)", "width", (|p: &DuctParams| p.width_mm) as fn(&DuctParams) -> f64), ("Height (mm)", "height", |p| p.height_mm)]
    {
        let sides = ds.iter().map(|p| (p.shape == DuctShape::Rectangular).then(|| get(p))).collect();
        elec_number(ui, ("ductedit", label, key, false), &ids, sides, bad, &mut action);
    }
    let kind = shared(&ds.iter().map(|p| p.kind).collect::<Vec<_>>());
    prop_row(ui, "Kind", |ui| {
        let items = [("auto", "Auto"), ("main", "Main"), ("branch", "Branch"), ("connection", "Connection")];
        // On Auto, the type sizing gave the run is shown beside it, once it has been sized.
        let found = match (kind, ds) {
            (Some(DuctKind::Auto), [p]) => p.kind_found,
            _ => None,
        };
        let shown = match (kind, found) {
            (Some(DuctKind::Auto), Some(f)) => format!("{} ({})", crate::i18n::t("Auto"), crate::i18n::t(duct_kind_label(f))),
            (k, _) => crate::i18n::t(k.map_or(VARIES, duct_kind_label)).to_string(),
        };
        if let Some(k) = choice_text(ui, shown, &items) {
            action = edit("kind", json!(k));
        }
    });
    let flexible = shared(&ds.iter().map(|p| p.flexible).collect::<Vec<_>>());
    prop_row(ui, "Material", |ui| {
        let shown = flexible.map_or(VARIES, |f| if f { "Flexible" } else { "Rigid" });
        if let Some(m) = choice(ui, shown, &[("rigid", "Rigid"), ("flexible", "Flexible")]) {
            action = edit("flexible", json!(m == "flexible"));
        }
    });
    // The direction of a duct is its own when the user fixed it, else the one sizing found.
    let air = shared(&ds.iter().map(|p| (p.air_set, p.air)).collect::<Vec<_>>());
    prop_row(ui, "Air", |ui| {
        let name = |a: AirDirection| match a {
            AirDirection::Supply => "Supply",
            AirDirection::Extract => "Extract",
            AirDirection::Fresh => "Fresh air",
            AirDirection::Exhaust => "Exhaust air",
        };
        // On Auto, the direction sizing found is shown beside it.
        let shown = match air {
            None => crate::i18n::t(VARIES).to_string(),
            Some((false, a)) if ds.iter().all(|p| p.flow_m3h.is_some()) => format!("{} ({})", crate::i18n::t("Auto"), crate::i18n::t(name(a))),
            Some((false, _)) => crate::i18n::t("Auto").to_string(),
            Some((true, a)) => crate::i18n::t(name(a)).to_string(),
        };
        let items = [("auto", "Auto"), ("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust air")];
        if let Some(a) = choice_text(ui, shown, &items) {
            action = edit("air", json!(a));
        }
    });
    // The insulation: none, round the duct (outside) or lining it (inside), and how thick.
    let insulation = shared(&ds.iter().map(|p| p.insulation.map(|i| i.side)).collect::<Vec<_>>());
    let acoustic = shared(&ds.iter().map(|p| p.acoustic_mm()).collect::<Vec<_>>());
    if flexible == Some(true) {
        // A flexible duct insulated is an acoustic duct: a blanket of 25 or 50 mm, or none.
        prop_row(ui, "Acoustic duct", |ui| {
            let shown = match acoustic {
                None => VARIES,
                Some(None) => "None",
                Some(Some(t)) if t > 37.5 => "50 mm",
                Some(Some(_)) => "25 mm",
            };
            match choice(ui, shown, &[("none", "None"), ("25", "25 mm"), ("50", "50 mm")]) {
                Some("none") => action = edit("insulation", json!("none")),
                Some(t) => {
                    action = Some((
                        "ductedit",
                        json!({ "handles": ids, "insulation": "outside", "insulationThickness": if t == "50" { 50.0 } else { 25.0 } }),
                    ))
                }
                None => {}
            }
        });
    } else {
        prop_row(ui, "Insulation", |ui| {
            let shown = match insulation {
                None => VARIES,
                Some(None) => "None",
                Some(Some(cadcraft_doc::InsulationSide::Outside)) => "Outside",
                Some(Some(cadcraft_doc::InsulationSide::Inside)) => "Inside",
            };
            if let Some(c) = choice(ui, shown, &[("none", "None"), ("outside", "Outside"), ("inside", "Inside")]) {
                action = edit("insulation", json!(c));
            }
        });
    }
    if flexible != Some(true) && ds.iter().all(|p| p.insulation.is_some()) {
        let thickness = shared(&ds.iter().map(|p| p.insulation.map(|i| format!("{}", i.thickness_mm)).unwrap_or_default()).collect::<Vec<_>>())
            .unwrap_or_else(|| VARIES.into());
        prop_row(ui, "Insulation thickness (mm)", |ui| {
            if let Some(mm) = number(edit_field(ui, ui.scope_id().with(("duct_insulation", &ids)), thickness), bad) {
                action = edit("insulationThickness", json!(mm));
            }
        });
    }
    // The length of a piece of a rectangular run, mm: empty is the usual 1500.
    if ds.iter().any(|p| p.shape == cadcraft_doc::DuctShape::Rectangular) {
        let piece = ds.iter().map(|p| Some(p.piece_mm.unwrap_or(cadcraft_doc::FLANGE_SPACING_MM))).collect();
        elec_number(ui, ("ductedit", "Piece length (mm)", "pieceLength", true), &ids, piece, bad, &mut action);
    }
    // The ends cut on the slant (whistles), degrees: 0 or empty is square.
    for (label, key, id, at_end) in
        [("Start cut (degrees)", "cutStart", "duct_cut_start", false), ("End cut (degrees)", "cutEnd", "duct_cut_end", true)]
    {
        let cut = shared(&ds.iter().map(|p| format!("{}", p.cut_deg[usize::from(at_end)])).collect::<Vec<_>>()).unwrap_or_else(|| VARIES.into());
        prop_row(ui, label, |ui| {
            if let Some(t) = edit_field(ui, ui.scope_id().with((id, &ids)), cut).filter(|t| t != VARIES) {
                if t.trim().is_empty() {
                    action = edit(key, Value::Null);
                } else if let Some(deg) = number(Some(t), bad) {
                    action = edit(key, json!(deg));
                }
            }
        });
        // Which way the slant opens, once there is one.
        if ds.iter().any(|p| p.cut_deg[usize::from(at_end)] != 0.0) {
            let down = shared(&ds.iter().map(|p| p.cut_down[usize::from(at_end)]).collect::<Vec<_>>());
            let (label, key) = if at_end { ("End cut opens", "cutEndWay") } else { ("Start cut opens", "cutStartWay") };
            prop_row(ui, label, |ui| {
                let shown = down.map_or(VARIES, |d| if d { "Downwards, with a mesh" } else { "Sideways" });
                if let Some(k) = choice(ui, shown, &[("side", "Sideways"), ("down", "Downwards, with a mesh")]) {
                    action = edit(key, json!(k));
                }
            });
        }
    }
    // A reducer whose cone was shaped by its grips: this gives back the symmetric 15 degree one.
    if ds.iter().any(|p| p.reducer.is_some() && (p.reducer_shape.is_some() || p.reducer_len_mm.is_some())) {
        prop_row(ui, "Reducer cone", |ui| {
            if ui.button(crate::i18n::t("Back to automatic")).clicked() {
                action = edit("coneAuto", json!(true));
            }
        });
    }
    // The altitude of the underside, metres: empty gives it back to the height zone, else to the one worked out, shown greyed. Where two joined runs
    // differ, sizing makes the step between them and, where two cross, the lower passes under.
    const UNDER: &str = "Altitude of the underside (m)";
    let altitude = shared(&ds.iter().map(|p| p.level_mm.map(|b| lengths::text(ui, UNDER, b / 1000.0)).unwrap_or_default()).collect::<Vec<_>>())
        .unwrap_or_else(|| VARIES.into());
    data_row(ui, &lengths::label(ui, UNDER), |ui| {
        let hint = shared(&laid.iter().map(|l| lengths::text(ui, UNDER, l.round() / 1000.0)).collect::<Vec<_>>()).unwrap_or_default();
        if let Some(t) = edit_field_hinted(ui, ui.scope_id().with(("duct_altitude", &ids)), altitude, hint).filter(|t| t != VARIES) {
            if t.trim().is_empty() {
                action = edit("altitude", Value::Null);
            } else if let Some(m) = lengths::read(ui, UNDER, Some(t), bad) {
                action = edit("altitude", json!(m));
            }
        }
    });
    // A sloping run: the altitude of its far end, metres (empty: level). Its true length, which loses the pressure, is longer than its length in plan.
    let ends = ds.iter().map(|p| p.end_level_mm.map(|b| b / 1000.0)).collect();
    elec_number(ui, ("ductedit", "Altitude of the far end (m)", "endAltitude", true), &ids, ends, bad, &mut action);
    // The length the run has beyond its drawing (rises, drops), counted in its losses and its take-off.
    elec_number(ui, ("ductedit", "Extra length (m)", "extra", false), &ids, ds.iter().map(|p| Some(p.extra_m)).collect(), bad, &mut action);
    elec_text(ui, "ductpieces", "Mark in the workshop", "mark", &ids, ds.iter().map(|p| p.piece_mark.clone()).collect(), &mut action);
    supports::support_rows(ui, cadcraft_doc::HeldRun::Duct, &ids, ds.iter().map(|p| p.supports).collect(), bad, &mut action);
    subnetwork_rows(ui, "ductedit", &ids, ds.iter().map(|p| (p.subnetwork.clone(), p.subnetwork_colour.clone())).collect(), &mut action);
    if let [p] = ds {
        prop_row(ui, "Length", |ui| read_only(ui, &len(p.length)));
        if p.rise_mm().abs() > 0.5 || p.extra_m > 0.0 {
            lengths::shown(ui, "True length (m)", p.length_m() * 1000.0);
        }
        // The flow the run carries: typed here, sizing keeps it and sizes the run for it; empty gives it back to the terminals.
        let flow = p.flow_m3h.map_or(String::new(), |f| format!("{f:.0}"));
        prop_row(ui, "Flow (m³/h)", |ui| {
            if let Some(t) = edit_field(ui, ui.scope_id().with(("duct_flow", &ids)), flow).filter(|t| t != VARIES) {
                if t.trim().is_empty() {
                    action = edit("flow", json!("auto"));
                } else if let Some(v) = number(Some(t), bad) {
                    action = edit("flow", json!(v));
                }
            }
        });
        if p.flow_set {
            prop_row(ui, "Flow set by", |ui| read_only(ui, crate::i18n::t("User")));
        }
        let velocity = p.velocity.map_or("—".to_string(), |v| format!("{v:.1} m/s"));
        prop_row(ui, "Velocity", |ui| read_only(ui, &velocity));
        if !p.gaps_mm.is_empty() {
            prop_row(ui, "Passes under", |ui| read_only(ui, &format!("{}", p.gaps_mm.len())));
        }
        // For a duct that ends in the open; empty = the balance with the opposite direction (DUCTEDIT openFlow null gives it back).
        let open = p.open_flow_m3h.map_or(String::new(), |f| format!("{f}"));
        prop_row(ui, "Open-end flow (m³/h)", |ui| {
            if let Some(f) = number(edit_field(ui, ui.scope_id().with(("open_flow", &ids)), open), bad) {
                action = edit("openFlow", json!(f));
            }
        });
    }
    action
}

// =====================================================================================
// Duct accessories
// =====================================================================================

fn accessory_section(ui: &mut egui::Ui, sel: &[Handle], accs: &[AccessoryParams], bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let mut action: Action = None;
    group(ui, "Duct Accessory");
    let kind = shared(&accs.iter().map(|a| a.kind).collect::<Vec<_>>());
    if kind == Some(AccessoryKind::Hood) {
        let model = shared(&accs.iter().map(|a| a.hood_model).collect::<Vec<_>>());
        prop_row(ui, "Hood model", |ui| {
            let items = [("standard", "Hood"), ("birdMesh", "Hood with bird mesh"), ("gooseneck", "Gooseneck"), ("roofCap", "Roof cap")];
            if let Some(k) = choice(ui, model.map_or(VARIES, |m| m.label()), &items) {
                action = Some(("ductaccessoryedit", json!({ "handles": ids, "model": k })));
            }
        });
    }
    prop_row(ui, "Type", |ui| {
        let label = |k: AccessoryKind| match k {
            AccessoryKind::Damper => "Damper",
            AccessoryKind::FireDamper => "Fire damper",
            AccessoryKind::Silencer => "Silencer",
            AccessoryKind::FlexConnector => "Flexible connector",
            AccessoryKind::Hood => "Covered outlet",
            AccessoryKind::MotorDamper => "Motorised damper",
            AccessoryKind::VavBox => "Variable air volume box",
            AccessoryKind::ConstantFlow => "Constant flow module",
        };
        let items = [
            ("damper", "Damper"),
            ("fireDamper", "Fire damper"),
            ("silencer", "Silencer"),
            ("flexConnector", "Flexible connector"),
            ("hood", "Covered outlet"),
            ("motorDamper", "Motorised damper"),
            ("vavBox", "Variable air volume box"),
            ("constantFlow", "Constant flow module"),
        ];
        if let Some(k) = choice(ui, kind.map_or(VARIES, label), &items) {
            action = Some(("ductaccessoryedit", json!({ "handles": ids, "type": k })));
        }
    });
    elec_number(ui, ("ductaccessoryedit", "Length (mm)", "length", false), &ids, accs.iter().map(|a| Some(a.length_mm)).collect(), bad, &mut action);
    let cmd = "ductaccessoryedit";
    if accs.iter().all(|a| a.kind == AccessoryKind::VavBox) {
        elec_number(ui, (cmd, "Smallest flow (m³/h)", "minFlow", true), &ids, accs.iter().map(|a| a.min_flow_m3h).collect(), bad, &mut action);
        elec_number(ui, (cmd, "Largest flow (m³/h)", "maxFlow", true), &ids, accs.iter().map(|a| a.max_flow_m3h).collect(), bad, &mut action);
    } else if accs.iter().all(|a| a.kind == AccessoryKind::ConstantFlow) {
        elec_number(ui, (cmd, "Flow kept (m³/h)", "maxFlow", true), &ids, accs.iter().map(|a| a.max_flow_m3h).collect(), bad, &mut action);
    }
    // The coefficient and the pressure drop: the one in use shows its value, the other is empty.
    let zeta =
        shared(&accs.iter().map(|a| if let cadcraft_doc::Loss::Zeta(z) = a.loss() { format!("{z}") } else { String::new() }).collect::<Vec<_>>())
            .unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Loss coefficient", |ui| {
        if let Some(z) = number(edit_field(ui, ui.scope_id().with(("acc_zeta", &ids)), zeta), bad) {
            action = Some(("ductaccessoryedit", json!({ "handles": ids, "zeta": z, "pressureDrop": Value::Null })));
        }
    });
    let pa =
        shared(&accs.iter().map(|a| if let cadcraft_doc::Loss::Pascals(p) = a.loss() { format!("{p}") } else { String::new() }).collect::<Vec<_>>())
            .unwrap_or_else(|| VARIES.into());
    prop_row(ui, "Pressure drop (Pa)", |ui| {
        if let Some(p) = number(edit_field(ui, ui.scope_id().with(("acc_pa", &ids)), pa), bad) {
            action = Some(("ductaccessoryedit", json!({ "handles": ids, "pressureDrop": p })));
        }
    });
    if accs.iter().all(|a| a.kind.is_noisy()) {
        noise_row(ui, (cmd, "noise"), &ids, accs.iter().map(|a| a.noise_db).collect(), bad, &mut action);
    }
    if accs.iter().all(|a| a.kind == AccessoryKind::Silencer) {
        noise_row(ui, (cmd, "attenuation"), &ids, accs.iter().map(|a| a.attenuation_db).collect(), bad, &mut action);
    }
    if accs.iter().all(|a| a.kind == AccessoryKind::Hood) {
        // A hood's opening and its air (which sets its colour).
        elec_number(ui, (cmd, "Width (mm)", "width", false), &ids, accs.iter().map(|a| Some(a.diameter_mm)).collect(), bad, &mut action);
        elec_number(ui, (cmd, "Height (mm), empty if round", "height", false), &ids, accs.iter().map(|a| a.height_mm).collect(), bad, &mut action);
        elec_number(
            ui,
            (cmd, "Hood overhang (mm)", "overhang", false),
            &ids,
            accs.iter().map(|a| Some(a.overhang_mm.unwrap_or(0.0))).collect(),
            bad,
            &mut action,
        );
        let follows = shared(&accs.iter().map(|a| !a.fixed).collect::<Vec<_>>());
        prop_row(ui, "Follows its opening", |ui| {
            let shown = follows.map_or(VARIES, |f| if f { "Yes" } else { "No" });
            if let Some(k) = choice(ui, shown, &[("yes", "Yes"), ("no", "No")]) {
                action = Some(("ductaccessoryedit", json!({ "handles": ids, "follow": k == "yes" })));
            }
        });
        let air = shared(&accs.iter().map(|a| a.air).collect::<Vec<_>>());
        prop_row(ui, "Air", |ui| {
            let shown = air.map_or(VARIES, |a| match a {
                None => "Not set",
                Some(AirDirection::Supply) => "Supply",
                Some(AirDirection::Extract) => "Extract",
                Some(AirDirection::Fresh) => "Fresh air",
                Some(AirDirection::Exhaust) => "Exhaust air",
            });
            let items = [("none", "Not set"), ("supply", "Supply"), ("extract", "Extract"), ("fresh", "Fresh air"), ("exhaust", "Exhaust air")];
            if let Some(k) = choice(ui, shown, &items) {
                let v = if k == "none" { Value::Null } else { json!(k) };
                action = Some(("ductaccessoryedit", json!({ "handles": ids, "air": v })));
            }
        });
    } else if let [a] = accs {
        prop_row(ui, "Duct", |ui| read_only(ui, &format!("Ø {:.0} mm", a.diameter_mm)));
    }
    altitude_row(ui, "ductaccessoryedit", &ids, accs.iter().map(|a| a.bottom_mm).collect(), bad, &mut action);
    action
}

#[cfg(test)]
mod tests {
    use cadcraft_engine::Session;
    use egui::vec2;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use crate::{CadApp, Services};

    fn palette(app: CadApp) -> egui_kittest::Harness<'static, CadApp> {
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(400.0, 1400.0))
            .build_ui_state(|ui, app: &mut CadApp| super::super::properties_section(app, ui), app);
        h.run_steps(3);
        h
    }

    #[test]
    fn a_selected_wall_shows_its_style_and_a_new_height_regenerates_it() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("walladd", json!({ "points": [[0, 0], [4000, 0]], "height": 2500 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        let style = cadcraft_doc::wall_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap().style.name;
        assert!(hn.query_by_label(&style).is_some(), "the style menu shows the wall's style");
        // The wall's group comes before the block reference's Geometry group.
        let field = hn.get_all_by_value("2500").next().unwrap();
        field.focus();
        hn.run_steps(2);
        hn.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        hn.run_steps(2);
        hn.get_all_by_value("2500").next().unwrap().type_text("2700");
        hn.run_steps(2);
        hn.key_press(egui::Key::Enter);
        hn.run_steps(3);
        let w = cadcraft_doc::wall_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(w.height, 2700.0);
    }

    #[test]
    fn a_wall_layer_typed_in_the_palette_changes_this_wall_and_the_button_gives_it_to_the_style() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let style = "Brick 200 + mineral wool 120 + plasterboard";
        let r = app.run("walladd", json!({ "points": [[0, 0], [4000, 0]], "style": style })).unwrap();
        let other = app.run("walladd", json!({ "points": [[0, 3000], [4000, 3000]], "style": style })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        let o = cadcraft_doc::Handle::parse_hex(other["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        let thick = |hn: &egui_kittest::Harness<'static, CadApp>, w| {
            cadcraft_doc::wall_of(hn.state().session.doc().unwrap().entity(w).unwrap())
                .unwrap()
                .style
                .components
                .iter()
                .find(|c| c.name == "Mineral wool")
                .unwrap()
                .thickness
        };
        // The mineral wool, 120 mm.
        let field = hn.get_all_by_value("120").next().unwrap();
        field.focus();
        hn.run_steps(2);
        hn.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        hn.run_steps(2);
        hn.get_all_by_value("120").next().unwrap().type_text("80");
        hn.run_steps(2);
        hn.key_press(egui::Key::Enter);
        hn.run_steps(3);
        assert_eq!((thick(&hn, h), thick(&hn, o)), (80.0, 120.0), "this wall only");
        // The button: the style and the other wall take 80 too.
        hn.get_by_label("Apply to the whole style").click();
        hn.run_steps(3);
        assert_eq!(thick(&hn, o), 80.0);
        assert_eq!(
            hn.state().session.doc().unwrap().wall_style(style).unwrap().components.iter().find(|c| c.name == "Mineral wool").unwrap().thickness,
            80.0
        );
    }
}

#[cfg(test)]
mod hvac_tests {
    use cadcraft_engine::Session;
    use egui::vec2;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use crate::{CadApp, Services};

    fn palette(app: CadApp) -> egui_kittest::Harness<'static, CadApp> {
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(400.0, 1600.0))
            .build_ui_state(|ui, app: &mut CadApp| super::super::properties_section(app, ui), app);
        h.run_steps(3);
        h
    }

    /// The field that shows `value`, not a list that does.
    fn field<'a>(h: &'a egui_kittest::Harness<'static, CadApp>, value: &'a str) -> egui_kittest::Node<'a> {
        h.get_all_by_value(value).find(|n| egui_kittest::kittest::NodeT::accesskit_node(n).role() == egui::accesskit::Role::TextInput).unwrap()
    }

    fn type_into(h: &mut egui_kittest::Harness<'static, CadApp>, value: &str, text: &str) {
        field(h, value).focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        field(h, value).type_text(text);
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
    }

    #[test]
    fn a_space_set_to_1200_m3h_in_the_palette_is_redrawn_with_its_terminals_counted() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("spaceadd", json!({ "points": [[0, 0], [10100, 0], [10100, 7000], [0, 7000]], "name": "Gym" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.run("airterminaladd", json!({ "space": r["handle"], "count": 4, "flow": 300 })).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.get_all_by_value("Gym").next().is_some());
        // The read-only rows are painted; what they show comes from here.
        assert_eq!(super::terminals_in(hn.state().session.doc().unwrap(), h), Some((4, 1200.0)));
        type_into(&mut hn, "25", "1200");
        let p = cadcraft_doc::space_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.flow_m3h, Some(1200.0));
        assert!(hn.get_all_by_value("1200").next().is_some(), "the Flow field shows the new flow");
    }

    #[test]
    fn a_connection_of_an_air_unit_takes_its_height_over_the_base_of_the_unit() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("ahuadd", json!({ "at": [0, 0], "type": "supplyUnit" })).unwrap();
        app.run("ahuedit", json!({ "handle": r["handle"], "altitude": 0.9, "portLevels": [null, 1.023] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "123", "456");
        let u = cadcraft_doc::ahu_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(u.port_levels_mm, [None, Some(1356.0)], "900 of the unit and 456 over it, the other one still not given");
    }

    #[test]
    fn a_space_takes_the_number_of_occupants_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("spaceadd", json!({ "points": [[0, 0], [6000, 0], [6000, 5000], [0, 5000]], "occupants": 6 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "6", "20");
        let p = cadcraft_doc::space_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.occupants, 20);
    }

    #[test]
    fn selected_terminals_take_a_new_flow_together() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let a = app.run("airterminaladd", json!({ "at": [0, 0], "flow": 200 })).unwrap();
        let b = app.run("airterminaladd", json!({ "at": [2000, 0], "flow": 200 })).unwrap();
        let hs: Vec<cadcraft_doc::Handle> =
            [a, b].iter().map(|r| cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap()).collect();
        app.session.set_selection(hs.clone());
        let mut hn = palette(app);
        assert!(hn.get_all_by_label("SQ600-160").next().is_some());
        type_into(&mut hn, "200", "320");
        let d = hn.state().session.doc().unwrap();
        for h in hs {
            let t = cadcraft_doc::air_terminal_of(d.entity(h).unwrap()).unwrap();
            assert_eq!(t.flow_m3h, 320.0);
        }
    }

    #[test]
    fn a_selected_duct_shows_its_diameter_and_a_typed_one_is_imposed() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("ductadd", json!({ "points": [[0, 0], [3000, 0]] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "200", "315");
        let p = cadcraft_doc::duct_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.diameter_mm, 315.0);
        assert!(p.imposed, "a typed diameter is the user's: sizing leaves it");
        assert!(super::is_parametric(hn.state().session.doc().unwrap(), h), "a double-click opens Properties");
    }

    #[test]
    fn a_selected_pipe_shows_its_size_and_a_typed_one_is_imposed() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("pipeadd", json!({ "points": [[0, 0], [3000, 0]], "service": "hotWater" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Hot water").is_some(), "the service is shown");
        type_into(&mut hn, "40", "65");
        let p = cadcraft_doc::pipe_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.dn_mm, 65.0);
        assert!(p.imposed, "a typed size is the user's: sizing leaves it");
        assert!(super::is_parametric(hn.state().session.doc().unwrap(), h), "a double-click opens Properties");
    }

    #[test]
    fn a_selected_refrigerant_link_shows_its_tubes_in_inches_and_takes_inches_typed() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("pipeadd", json!({ "points": [[0, 0], [3000, 0]], "service": "refrigerantPair" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Refrigerant link (liquid + gas)").is_some(), "the service is shown");
        type_into(&mut hn, "5/8", "3/4");
        let p = cadcraft_doc::pipe_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((p.dn_mm, p.gas_dn_mm), (9.52, 19.05));
    }

    #[test]
    fn a_selected_pipework_part_takes_its_values_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("pipepartadd", json!({ "at": [0, 0], "model": "Expansion vessel 24 l" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        assert!(super::is_parametric(app.session.doc().unwrap(), h), "a double-click opens Properties");
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "24", "35");
        let p = cadcraft_doc::part_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.volume_l, Some(35.0));
    }

    #[test]
    fn a_selected_box_takes_its_outlets_and_dimensions_and_another_model_from_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("pipepartadd", json!({ "at": [0, 0], "model": "Branch box, 4 outlets (R32 heat recovery)" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let before = cadcraft_doc::part_of(app.session.doc().unwrap().entity(h).unwrap()).unwrap();
        let mut hn = palette(app);
        // The outlets typed: the box is redrawn with them, and as long as they need.
        type_into(&mut hn, "4", "6");
        let p = cadcraft_doc::part_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.outlets, 6);
        assert!(p.length_mm > before.length_mm);
        // The height, the width and the depth are fields to type in, in that order.
        assert!(
            hn.query_by_label("Height H (mm)").is_some()
                && hn.query_by_label("Width W (mm)").is_some()
                && hn.query_by_label("Depth D (mm)").is_some()
        );
        let height = before.height_mm.map(|v| format!("{v}")).unwrap_or_default();
        type_into(&mut hn, &height, "420");
        let p = cadcraft_doc::part_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.height_mm, Some(420.0));
    }

    #[test]
    fn a_selected_pipe_riser_shows_its_lines_and_takes_their_sizes_and_loads_typed() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("piperiseradd", json!({ "points": [[0, 0], [800, 0], [800, 500], [0, 500]], "lines": ["CHW-S", "REF"] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        assert!(super::is_parametric(app.session.doc().unwrap(), h), "a double-click opens Properties");
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        // The size of the chilled-water line is typed (the user's: sizing leaves it), and what it carries.
        type_into(&mut hn, "50", "80");
        let p = cadcraft_doc::pipe_riser_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((p.lines[0].dn_mm, p.lines[0].imposed), (80.0, true));
        // The liquid tube of the link is typed in inches.
        type_into(&mut hn, "3/8", "1/2");
        let p = cadcraft_doc::pipe_riser_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.lines[1].dn_mm, 12.7);
    }

    #[test]
    fn a_name_typed_on_a_pipe_in_the_palette_is_the_name_of_its_whole_network_and_its_colour_is_chosen_there() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        app.run("equipmentadd", json!({ "at": [0, 0], "kind": "chiller", "capacityKw": 50 })).unwrap();
        app.run("equipmentadd", json!({ "at": [6000, 0], "kind": "cassette", "capacityKw": 5, "length": 800, "width": 600, "height": 300 })).unwrap();
        let a = app.run("pipeadd", json!({ "points": [[0, 0], [5800, 0]], "service": "chilledWater" })).unwrap();
        let b = app.run("pipeadd", json!({ "points": [[5800, 200], [0, 200]], "service": "chilledWater", "leg": "return" })).unwrap();
        let (ha, hb) = (a["handles"][0].as_str().unwrap().to_string(), b["handles"][0].as_str().unwrap().to_string());
        let handle = |t: &str| cadcraft_doc::Handle::parse_hex(t).unwrap();
        app.run("pipenetwork", json!({})).unwrap();
        app.session.set_selection(vec![handle(&ha)]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Network colour").is_some() && hn.query_by_label("Network line type").is_some(), "a named network shows its style");
        type_into(&mut hn, "CHW1", "Toiture");
        let d = hn.state().session.doc().unwrap();
        let net = |h: &str| cadcraft_doc::pipe_of(d.entity(handle(h)).unwrap()).unwrap().network;
        assert_eq!((net(&ha), net(&hb)), ("Toiture".to_string(), "Toiture".to_string()), "the return is on the network too");
        assert!(d.network_style("toiture").is_some());
    }

    #[test]
    fn a_selected_column_shows_its_section_and_takes_a_typed_height_and_section() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("columnadd", json!({ "at": [0, 0], "section": "HEA 200", "height": 3000, "elevation": 0.5 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        for label in ["Section", "Height (mm)", "Elevation of the foot (mm)", "Top (mm)", "Mass (kg)"] {
            assert!(hn.query_by_label(label).is_some(), "{label} is shown");
        }
        type_into(&mut hn, "3000", "3600");
        type_into(&mut hn, "HEA 200", "IPN 300");
        let p = cadcraft_doc::struct_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((p.height_mm, p.section.as_str(), p.elevation_mm), (3600.0, "IPN 300", 500.0));
        assert!(super::is_parametric(hn.state().session.doc().unwrap(), h));
        // A section that is not in the table is refused and leaves the column as it is.
        type_into(&mut hn, "IPN 300", "XYZ 1");
        let p = cadcraft_doc::struct_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.section, "IPN 300");
    }

    #[test]
    fn a_length_is_shown_in_the_unit_of_the_plan_and_typed_back_leaves_the_object_as_it_is() {
        for (insunits, unit, height, elevation, size) in [(4, "mm", "2345", "1250", "1100x1400"), (6, "m", "2.345", "1.25", "1.1x1.4")] {
            let mut app = CadApp::new(Session::new(), Services::default());
            let mut d = cadcraft_doc::Drawing::new_metric();
            d.header.set_i64("INSUNITS", insunits);
            *app.session.doc_mut().unwrap() = d;
            let r = app.run("columnadd", json!({ "at": [0, 0], "section": "HEA 200", "height": 2345, "elevation": 1.25 })).unwrap();
            let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
            app.session.set_selection(vec![h]);
            let mut hn = palette(app);
            // One stored in millimetres and one in metres: the same unit for both, said by the labels.
            for label in ["Height", "Elevation of the foot", "Top"] {
                assert!(hn.query_by_label(&format!("{label} ({unit})")).is_some(), "{label} in {unit}");
            }
            let column = |hn: &egui_kittest::Harness<'static, CadApp>| {
                let p = cadcraft_doc::struct_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
                (p.height_mm, p.elevation_mm)
            };
            // Another value, then the one that was shown: the column is as it was.
            for shown in [height, elevation] {
                let other = if unit == "m" { "3" } else { "3000" };
                type_into(&mut hn, shown, other);
                assert_ne!(column(&hn), (2345.0, 1250.0), "{shown} {unit} was changed");
                type_into(&mut hn, other, shown);
                assert_eq!(column(&hn), (2345.0, 1250.0), "{shown} {unit}");
            }
            // The two sides of a lift car, typed together.
            let mut app = std::mem::replace(hn.state_mut(), CadApp::new(Session::new(), Services::default()));
            let r = app.run("elevatoradd", json!({ "at": [0, 0], "car": "1100x1400" })).unwrap();
            let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
            app.session.set_selection(vec![h]);
            let mut hn = palette(app);
            type_into(&mut hn, size, if unit == "m" { "1.2x1.5" } else { "1200x1500" });
            let l = cadcraft_doc::elevator_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
            assert_eq!((l.car_width_mm, l.car_depth_mm), (1200.0, 1500.0));
        }
    }

    #[test]
    fn a_selected_stair_and_ceiling_show_what_they_count_and_take_a_typed_value() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("stairadd", json!({ "at": [0, 0], "rise": 3000 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        for label in ["Rise (mm)", "Tread (mm)", "Number of risers", "Comfort (2 riser + tread)"] {
            assert!(hn.query_by_label(label).is_some(), "{label} is shown");
        }
        type_into(&mut hn, "3000", "3400");
        let st = cadcraft_doc::stair_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((st.rise_mm, st.risers()), (3400.0, 19));
        // A ceiling grid: its tile typed, and what it counts.
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let c = app.run("ceilingadd", json!({ "points": [[0, 0], [3000, 0], [3000, 2400], [0, 2400]] })).unwrap();
        let hc = cadcraft_doc::Handle::parse_hex(c["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![hc]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Tiles").is_some() && hn.query_by_label("Tile (mm)").is_some());
        type_into(&mut hn, "600x600", "600x1200");
        let cp = cadcraft_doc::ceiling_of(hn.state().session.doc().unwrap().entity(hc).unwrap()).unwrap();
        assert_eq!((cp.tile_x_mm, cp.tile_y_mm), (600.0, 1200.0));
    }

    #[test]
    fn a_selected_walkway_shows_its_settings_and_changes_one_railing_or_way_up_alone() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("walkwayadd", json!({ "points": [[0, 0], [5000, 0]], "width": 500 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        for label in ["Height of the floor (mm)", "Grating mesh (bars x cross bars)", "Held by", "Toe board (mm)", "Keep these settings as"] {
            assert!(hn.query_by_label(label).is_some(), "{label} is shown");
        }
        assert!(hn.query_all_by_label_contains("600 mm wide").next().is_some(), "it warns that it is narrow");
        // A size of the railing goes to the railing, the others stay.
        type_into(&mut hn, "100", "120");
        type_into(&mut hn, "30 x 30", "19x19");
        let w = cadcraft_doc::walk_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((w.rail.toe_mm, w.mesh_mm, w.width_mm, w.accesses.len()), (120.0, (19.0, 19.0), 500.0, 1));
    }

    #[test]
    fn a_selected_roof_frame_shows_its_sections_and_takes_one_typed() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("roofframeadd", json!({ "points": [[0, 0], [12000, 0], [0, 9000]] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        let purlin = |app: &CadApp| {
            cadcraft_doc::frame_of(app.session.doc().unwrap().entity(h).unwrap()).unwrap().section(cadcraft_doc::FramePart::Purlin).name()
        };
        let chosen = purlin(&app);
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        for label in ["Span between the walls (mm)", "Purlin", "Snow region", "Wind region", "Calculation note..."] {
            assert!(hn.query_by_label(label).is_some(), "{label} is shown");
        }
        type_into(&mut hn, &chosen, "65x150");
        assert_eq!(purlin(hn.state()), "65x150");
        assert!(hn.query_all_by_label_contains("too weak").next().is_some(), "it says that it does not hold");
    }

    #[test]
    fn a_selected_roof_shows_its_edges_and_takes_a_typed_girth() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r =
            app.run("roofadd", json!({ "points": [[0, 0], [20000, 0], [20000, 12000], [0, 12000]], "overhang": 400, "gutterGirth": 330 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        for label in
            ["Gutter material", "Downpipes placed", "Fascia and verge boards", "Soffit material", "Side by side", "Add a roof frame under it"]
        {
            assert!(hn.query_by_label(label).is_some(), "{label} is shown");
        }
        assert!(hn.query_all_by_label_contains("Too small for the water").next().is_none());
        // Too small a girth is kept, and the panel says so.
        type_into(&mut hn, "330", "200");
        let t = cadcraft_doc::roof_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap().trim.unwrap();
        assert_eq!(t.gutters.unwrap().girth_mm, Some(200.0));
        assert!(hn.query_all_by_label_contains("Too small for the water").next().is_some());
        // A soffit drawn by itself has the same rows, and no tiles.
        let r = hn.state_mut().run("soffitadd", json!({ "points": [[0, 20000], [4000, 20000], [4000, 22000], [0, 22000]] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        hn.state_mut().session.set_selection(vec![h]);
        hn.run();
        assert!(hn.query_by_label("Soffit material").is_some() && hn.query_by_label("Tiles").is_none());
    }

    #[test]
    fn a_selected_slab_takes_a_typed_thickness() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("slabadd", json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Floor slab").is_some(), "the kind is shown");
        type_into(&mut hn, "200", "300");
        let p = cadcraft_doc::slab_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.thickness_mm, 300.0);
        assert!(super::is_parametric(hn.state().session.doc().unwrap(), h));
    }

    #[test]
    fn a_selected_accessory_takes_a_typed_pressure_drop_and_length() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        app.run("ductadd", json!({ "points": [[0, 0], [4000, 0]] })).unwrap();
        let r = app.run("ductaccessoryadd", json!({ "at": [2000, 0], "type": "silencer" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        // The silencer's length is 1000 mm and its pressure drop 30 Pa.
        type_into(&mut hn, "1000", "1200");
        type_into(&mut hn, "30", "45");
        let a = cadcraft_doc::accessory_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(a.length_mm, 1200.0);
        assert_eq!(a.loss(), cadcraft_doc::Loss::Pascals(45.0));
    }

    #[test]
    fn an_opening_selected_shows_its_distances_from_both_ends_and_a_typed_one_moves_it() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let w = app.run("walladd", json!({ "points": [[0, 0], [5000, 0]] })).unwrap();
        let w = cadcraft_doc::Handle::parse_hex(w["handle"].as_str().unwrap()).unwrap();
        let r = app.run("openingadd", json!({ "at": [1000, 0] })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        // 1000 centre, 900 wide: 550 from the start, 3550 from the end.
        assert!(hn.get_all_by_value("550").next().is_some() && hn.get_all_by_value("3550").next().is_some());
        type_into(&mut hn, "550", "300");
        let cut = |hn: &egui_kittest::Harness<'static, CadApp>| {
            cadcraft_doc::wall_of(hn.state().session.doc().unwrap().entity(w).unwrap()).unwrap().joints.openings[0]
        };
        assert_eq!((cut(&hn).from, cut(&hn).to), (300.0, 1200.0));
        // The width typed (900 → 1000) widens it about its centre.
        type_into(&mut hn, "900", "1000");
        let o = cadcraft_doc::opening_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(o.width_mm, 1000.0);
    }

    #[test]
    fn a_selected_zone_takes_the_height_and_altitude_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app
            .run("zoneadd", json!({ "points": [[0, 0], [3000, 0], [3000, 600], [0, 600]], "voidHeight": 250, "altitude": 2.45, "name": "Poutre" }))
            .unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.get_all_by_value("Poutre").next().is_some());
        type_into(&mut hn, "250", "300");
        let z = cadcraft_doc::zone_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((z.void_height_mm, z.bottom_mm), (300.0, Some(2450.0)));
        // The altitude is shown in metres.
        type_into(&mut hn, "2450", "2700");
        let z = cadcraft_doc::zone_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(z.bottom_mm, Some(2700.0));
    }

    #[test]
    fn a_selected_riser_takes_the_flow_and_the_shaft_typed_in_the_palette_and_opens_on_double_click() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("riseradd", json!({ "at": [0, 0], "width": 600, "depth": 400, "name": "VMC 3", "incomingFlow": 660 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        assert!(super::is_parametric(app.session.doc().unwrap(), h), "a double-click opens Properties");
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.get_all_by_value("VMC 3").next().is_some());
        type_into(&mut hn, "660", "900");
        let p = cadcraft_doc::riser_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.incoming_flow_m3h, Some(900.0));
        type_into(&mut hn, "600", "800");
        let p = cadcraft_doc::riser_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.shaft_mm(), (800.0, 400.0));
    }

    #[test]
    fn a_selected_riser_of_cables_shows_its_circuit_and_takes_the_load_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app
            .run("elecriser", json!({ "at": [0, 0], "width": 400, "depth": 400, "name": "CP 7", "circuit": "TD1-C4", "incomingLoad": 4 }))
            .unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        assert!(super::is_parametric(app.session.doc().unwrap(), h), "a double-click opens Properties");
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.get_all_by_value("CP 7").next().is_some() && hn.get_all_by_value("TD1-C4").next().is_some());
        assert!(hn.query_all_by_label_contains("section or cable").count() >= 1, "the rows of a cable");
        assert_eq!(hn.query_all_by_label_contains("Air").count(), 0, "not the rows of air");
        type_into(&mut hn, "4", "9");
        let p = cadcraft_doc::any_riser_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.cable.lines.first().and_then(|l| l.incoming_load_kw), Some(9.0));
    }

    #[test]
    fn a_duct_on_auto_shows_the_type_and_the_air_direction_sizing_gave_it() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        app.run("ahuadd", json!({ "at": [-3000, 0], "type": "supplyUnit" })).unwrap();
        let r = app.run("ductadd", json!({ "points": [[-1700, 0], [-1700, 8000]] })).unwrap();
        app.run("airterminaladd", json!({ "at": [-1700, 8000], "flow": 350, "air": "supply" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let hn = palette(app);
        assert!(hn.query_all_by_label("Auto").count() >= 1 && hn.query_all_by_label_contains("Auto (").count() == 0, "not sized yet: Auto only");
        let mut app = hn.into_state();
        app.run("ductsize", json!({})).unwrap();
        let hn = palette(app);
        assert!(hn.query_by_label("Auto (Main)").is_some(), "the type sizing gave");
        assert!(hn.query_by_label("Auto (Supply)").is_some(), "the direction sizing found");
    }

    #[test]
    fn a_selected_air_handling_unit_takes_the_power_of_its_coils_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("ahuadd", json!({ "at": [0, 0], "coils": { "chilledWater": 45 } })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "45", "60");
        let u = cadcraft_doc::ahu_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((u.coils.chilled_kw, u.coils.hot_kw), (Some(60.0), None));
    }

    #[test]
    fn a_selected_equipment_shows_its_model_and_takes_the_sizes_and_power_typed_in_the_palette() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("equipmentadd", json!({ "at": [0, 0], "model": "Chiller 93.4 kW", "name": "GE1" })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handle"].as_str().unwrap()).unwrap();
        assert!(super::is_parametric(app.session.doc().unwrap(), h), "a double-click opens Properties");
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        assert!(hn.query_by_label("Chiller 93.4 kW").is_some(), "the model is shown");
        type_into(&mut hn, "2275", "3000");
        type_into(&mut hn, "93.4", "100");
        let e = cadcraft_doc::equipment_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!((e.length_mm, e.capacity_kw, e.width_mm), (3000.0, Some(100.0), 2125.0));
    }

    #[test]
    fn a_duct_takes_the_altitude_of_its_underside_typed_in_the_palette_and_gives_it_back_to_its_zone() {
        let mut app = CadApp::new(Session::new(), Services::default());
        *app.session.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
        let r = app.run("ductadd", json!({ "points": [[0, 0], [3000, 0]], "diameter": 200, "altitude": 2.5 })).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        app.session.set_selection(vec![h]);
        let mut hn = palette(app);
        type_into(&mut hn, "2500", "2800");
        let p = cadcraft_doc::duct_of(hn.state().session.doc().unwrap().entity(h).unwrap()).unwrap();
        assert_eq!(p.level_mm, Some(2800.0));
    }
}
