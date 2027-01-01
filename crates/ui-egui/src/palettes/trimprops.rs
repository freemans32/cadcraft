//! Properties of what finishes the edges of a roof: its gutters and downpipes, its fascia boards and its soffit, side by side when they differ; and the make
//! of a soffit drawn by itself.

use cadcraft_doc::{BoardMaterial, GutterMaterial, GutterShape, PipePlaces, RoofEdge, RoofParams, SoffitFinish, SoffitKind, SoffitVent, hex_colour};
use serde_json::{Value, json};

use super::objects::{Action, elec_number, group};
use super::railprops::{pick_row, tick_row};
use super::{edit_field, prop_row, read_only};

const CMD: &str = "roofedit";

/// A row with a colour: its picker and its code. The object changes once, when the pointer is let go.
pub(super) fn colour_row(ui: &mut egui::Ui, (cmd, label, key): (&'static str, &str, &str), ids: &[String], now: &str, action: &mut Action) {
    let mut set = |c: String| *action = Some((cmd, json!({ "handles": ids, key: c })));
    prop_row(ui, label, |ui| {
        let id = ui.scope_id().with(("trim_colour", key, ids));
        let byte = |i: usize| now.get(i..i + 2).and_then(|t| u8::from_str_radix(t, 16).ok()).unwrap_or(0);
        let mut rgb = ui.data(|d| d.get_temp::<[u8; 3]>(id)).unwrap_or([byte(1), byte(3), byte(5)]);
        if ui.color_edit_button_srgb(&mut rgb).on_hover_text(crate::i18n::t(label)).changed() {
            ui.data_mut(|d| d.insert_temp(id, rgb));
        }
        if !ui.input(|i| i.pointer.any_down()) && ui.data_mut(|d| d.remove_temp::<[u8; 3]>(id)).is_some() {
            set(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
        }
        if let Some(c) = edit_field(ui, id.with("code"), now.to_string()).and_then(|t| hex_colour(&t)).filter(|c| c != now) {
            set(c);
        }
    });
}

/// The rows of what a soffit is made of.
pub(super) fn finish_rows(ui: &mut egui::Ui, cmd: &'static str, ids: &[String], f: &SoffitFinish, bad: &mut Option<String>, a: &mut Action) {
    pick_row(ui, (cmd, "Soffit material", "soffitKind"), ids, f.kind.label(), SoffitKind::ALL, a);
    colour_row(ui, (cmd, "Soffit colour", "soffitColour"), ids, &f.colour, a);
    if f.kind.boards() {
        elec_number(ui, (cmd, "Width of the boards (mm)", "soffitBoard", false), ids, vec![Some(f.board_mm)], bad, a);
    }
    pick_row(ui, (cmd, "Air through the soffit", "soffitVent"), ids, f.vent.label(), SoffitVent::ALL, a);
}

/// What finishes the edges of roof `r`.
pub(super) fn section(ui: &mut egui::Ui, ids: &[String], r: &RoofParams, bad: &mut Option<String>, a: &mut Action) {
    let none = cadcraft_doc::RoofTrim::default();
    let t = r.trim.as_ref().unwrap_or(&none);
    let works = r.works();
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);

    group(ui, "Gutters and Downpipes");
    tick_row(ui, (CMD, "Gutters", "gutters"), ids, t.gutters.is_some(), a);
    if let Some(g) = &t.gutters {
        pick_row(ui, (CMD, "Shape of the gutter", "gutterShape"), ids, g.shape.label(), GutterShape::ALL, a);
        pick_row(ui, (CMD, "Gutter material", "gutterMaterial"), ids, g.material.label(), GutterMaterial::ALL, a);
        colour_row(ui, (CMD, "Gutter colour", "gutterColour"), ids, &g.colour, a);
        number(ui, ("Girth of the gutter (mm, 0: automatic)", "gutterGirth"), g.girth_mm.unwrap_or(0.0), a);
        pick_row(ui, (CMD, "Downpipes", "pipePlaces"), ids, g.places.label(), PipePlaces::ALL, a);
        number(ui, ("Size of the downpipes (mm, 0: automatic)", "pipeSize"), g.pipe_mm.unwrap_or(0.0), a);
        tick_row(ui, (CMD, "Square downpipes", "squarePipes"), ids, g.square_pipes, a);
        tick_row(ui, (CMD, "Cast iron foot", "castFoot"), ids, g.shoe, a);
        // That of the next roof is the ground under its level.
        if !ids.is_empty() {
            number(ui, ("Foot of the downpipes (m)", "pipeFoot"), g.foot_mm / 1000.0, a);
        }
        let sizes = |all: Vec<f64>| {
            let mut all: Vec<String> = all.iter().map(|v| format!("{v:.0}")).collect();
            all.dedup();
            all.join(", ")
        };
        prop_row(ui, "Girths placed (mm)", |ui| read_only(ui, &sizes(works.gutters.iter().map(|g| g.girth_mm).collect())));
        prop_row(ui, "Downpipes placed", |ui| {
            read_only(ui, &format!("{} × {} mm", works.pipes.len(), sizes(works.pipes.iter().map(|p| p.size_mm).collect())))
        });
        let most = works.gutters.iter().map(|g| g.m2_per_pipe).fold(0.0, f64::max);
        prop_row(ui, "Roof per downpipe (m²)", |ui| read_only(ui, &format!("{most:.0}")));
        if works.gutters.iter().any(|g| !g.enough) {
            let warn = crate::theme::Tokens::get().warn;
            ui.colored_label(warn, format!("⚠ {}", crate::tl!("Too small for the water it takes: a larger size, or more downpipes.")));
        }
    }

    group(ui, "Fascia Boards");
    tick_row(ui, (CMD, "Fascia and verge boards", "boards"), ids, t.boards.is_some(), a);
    if let Some(b) = &t.boards {
        pick_row(ui, (CMD, "Board material", "boardMaterial"), ids, b.material.label(), BoardMaterial::ALL, a);
        colour_row(ui, (CMD, "Board colour", "boardColour"), ids, &b.colour, a);
        number(ui, ("Height of the boards (mm)", "boardHeight"), b.height_mm, a);
    }

    group(ui, "Soffit under the Overhang");
    tick_row(ui, (CMD, "Soffit", "soffit"), ids, t.soffit.is_some(), a);
    if let Some(f) = &t.soffit {
        finish_rows(ui, CMD, ids, &f.finish, bad, a);
        if f.finish.kind.boards() {
            tick_row(ui, (CMD, "Boards from the edge to the wall", "soffitAcross"), ids, f.finish.across, a);
        }
        tick_row(ui, (CMD, "Along the slope", "soffitSloping"), ids, f.sloping, a);
        tick_row(ui, (CMD, "Under the verges too", "soffitVerges"), ids, f.verges, a);
        if r.overhang_mm <= 1.0 {
            ui.label(crate::tl!("The roof has no overhang: there is nothing to close."));
        }
    }
    if ids.len() == 1 {
        sides(ui, ids, r, a);
    }
}

/// Side by side: what each edge has, and where its downpipes are.
fn sides(ui: &mut egui::Ui, ids: &[String], r: &RoofParams, a: &mut Action) {
    let t = &r.trim.clone().unwrap_or_default();
    egui::CollapsingHeader::new(crate::tl!("Side by side")).id_salt(("roof_sides", ids)).show(ui, |ui| {
        let works = r.works();
        for (edge, mm) in r.uneven_edges() {
            let text = crate::tf!(
                "Side {n} is not level with the next one at the corner: an overhang of {mm} mm would level them.",
                n = edge + 1,
                mm = format!("{mm:.0}")
            );
            ui.colored_label(crate::theme::Tokens::get().warn, format!("⚠ {text}"));
        }
        for (edge, kind, len) in r.sides() {
            let what = match kind {
                RoofEdge::Low => "low edge",
                RoofEdge::High => "high edge",
                RoofEdge::Verge => "verge",
                RoofEdge::Other => "at an angle",
            };
            ui.label(crate::tf!("Side {n}: {what}, {len} m", n = edge + 1, what = crate::i18n::t(what), len = format!("{:.2}", len / 1000.0)));
            let mut set = |key: &str, v: Value| *a = Some((CMD, json!({ "handles": ids, "sides": [{ "edge": edge, key: v }] })));
            if let Some(deg) = r.pitch_of(edge)
                && let Some(v) = super::railprops::pitch_field(ui, ("roof_side", "pitch", edge, ids), "Pitch", (deg, r.pitch_unit))
            {
                set("pitch", v);
            }
            let now = format!("{}", r.overhang_of(edge));
            prop_row(ui, "Overhang (mm)", |ui| {
                let typed = edit_field(ui, ui.scope_id().with(("roof_side", "overhang", edge, ids)), now.clone()).filter(|t| t.trim() != now);
                let Some(typed) = typed else { return };
                if typed.trim().is_empty() {
                    set("overhang", Value::Null);
                } else if let Ok(v) = typed.trim().replace(',', ".").parse::<f64>() {
                    set("overhang", json!(v));
                }
            });
            let gutter = works.gutters.iter().any(|g| g.edge == edge);
            ui.horizontal(|ui| {
                for (key, label, there, on) in [
                    ("gutter", "Gutter", t.gutters.is_some(), gutter),
                    ("board", "Board", t.boards.is_some(), works.boards.iter().any(|b| b.edge == edge)),
                    ("soffit", "Soffit", t.soffit.is_some(), works.soffits.iter().any(|s| s.edge == edge)),
                ] {
                    let mut now = on;
                    if there && ui.checkbox(&mut now, crate::i18n::t(label)).changed() {
                        set(key, json!(now));
                    }
                }
            });
            if gutter {
                // The distances read are those the tool chose, until others are typed.
                let left = works.gutters.iter().find(|g| g.edge == edge).map(|g| (g.a.xy(), (g.b - g.a).xy().normalized()));
                let chosen = t.side(edge).and_then(|s| s.pipes_mm.clone()).unwrap_or_else(|| {
                    let from = |p: &cadcraft_doc::DownPipe| Some((p.points.first()?.xy() - left?.0).dot(left?.1));
                    works.pipes.iter().filter(|p| p.edge == edge).filter_map(from).collect()
                });
                let now = chosen.iter().map(|v| format!("{:.2}", v / 1000.0)).collect::<Vec<_>>().join(" ");
                prop_row(ui, "Downpipes at (m from the left)", |ui| {
                    let typed = edit_field(ui, ui.scope_id().with(("roof_pipes", edge, ids)), now.clone()).filter(|t| t.trim() != now);
                    let Some(typed) = typed else { return };
                    if typed.trim().is_empty() {
                        return set("pipes", Value::Null);
                    }
                    let list: Option<Vec<f64>> =
                        typed.split([' ', ';']).filter(|v| !v.is_empty()).map(|v| v.replace(',', ".").parse().ok()).collect();
                    // What is not a list of numbers leaves the downpipes where they are.
                    if let Some(list) = list {
                        set("pipes", json!(list));
                    }
                });
            }
        }
        ui.label(crate::tl!("Seen from outside. Emptied, a box takes back what the whole roof has."));
    });
}
