//! Properties of a ceiling that is more than a grid of tiles: how it is made, its insulation, what carries it and what is wrong with it. The joists of a
//! floor are here too.

use cadcraft_doc::{BoardType, CeilingBuild, CeilingInsulation, CeilingKind, CeilingParams, CeilingShown, JoistKind, SlabJoists, SlabParams};
use serde_json::json;

use super::frameprops::note;
use super::objects::{Action, choice, elec_number};
use super::railprops::{pick_row, tick_row};
use super::trimprops::finish_rows;
use super::{prop_row, read_only};

const CMD: &str = "designedit";

/// The row that says how a ceiling is made.
pub(super) fn kind_row(ui: &mut egui::Ui, ids: &[String], c: &CeilingParams, a: &mut Action) {
    let kind = c.build.as_ref().map_or(CeilingKind::Tiles, |b| b.kind);
    pick_row(ui, (CMD, "Kind of ceiling", "ceilingKind"), ids, kind.label(), CeilingKind::ALL, a);
}

/// The rows of what the ceiling is made of, then what is worked out of it.
pub(super) fn rows(ui: &mut egui::Ui, ids: &[String], (c, b): (&CeilingParams, &CeilingBuild), bad: &mut Option<String>, a: &mut Action) {
    let boarded = matches!(b.kind, CeilingKind::Furring | CeilingKind::Studs);
    if boarded {
        pick_row(ui, (CMD, "Plasterboard", "board"), ids, b.board.label(), BoardType::ALL, a);
        prop_row(ui, "Layers of board", |ui| {
            if let Some(k) = choice(ui, if b.layers > 1 { "2" } else { "1" }, &[("1", "1"), ("2", "2")]) {
                *a = Some((CMD, json!({ "handles": ids, "boardLayers": if k == "2" { 2 } else { 1 } })));
            }
        });
    }
    if b.kind == CeilingKind::Panelling {
        finish_rows(ui, CMD, ids, &b.panelling, bad, a);
    }
    if b.kind != CeilingKind::Plaster {
        pick_row(ui, (CMD, "Insulation", "insulation"), ids, b.insulation.label(), CeilingInsulation::ALL, a);
        if b.insulation != CeilingInsulation::None {
            elec_number(ui, (CMD, "Insulation (mm)", "insulationThickness", false), ids, vec![Some(b.insulation_mm)], bad, a);
            tick_row(ui, (CMD, "Vapour barrier", "vapour"), ids, b.vapour, a);
        }
    }
    let framed = !matches!(b.kind, CeilingKind::Tiles | CeilingKind::Plaster);
    if framed {
        elec_number(ui, (CMD, "Spacing of the framework (mm)", "furringSpacing", false), ids, vec![Some(b.pitch())], bad, a);
        if b.pitch_mm.is_some() && ui.button(crate::i18n::t("Spacing by the weight of the insulation")).clicked() {
            *a = Some((CMD, json!({ "handles": ids, "furringSpacing": 0 })));
        }
    }
    // What belongs to the one drawn: a slope, what it hangs from.
    let there = !ids.is_empty();
    if framed && there {
        let slope = b.slope.unwrap_or(cadcraft_doc::CeilingSlope { deg: 0.0, toward_deg: 90.0 });
        elec_number(ui, (CMD, "Slope of the ceiling (°)", "ceilingSlope", false), ids, vec![Some(slope.deg)], bad, a);
        if slope.deg > 0.0 {
            elec_number(ui, (CMD, "Goes up towards (°)", "slopeToward", false), ids, vec![Some(slope.toward_deg)], bad, a);
        }
    }
    if framed {
        pick_row(ui, (CMD, "Shown on the plan", "shown"), ids, b.shown.label(), CeilingShown::ALL, a);
    }
    for (label, cmd, n) in [("Take the casings away", "ceilingcasing", b.drops.len()), ("Take the hatches away", "ceilinghatch", b.hatches.len())] {
        if n > 0 && ui.button(format!("{} ({n})", crate::i18n::t(label))).clicked() {
            *a = Some((cmd, json!({ "handle": ids.first(), "clear": true })));
        }
    }
    let st = c.study();
    if there {
        prop_row(ui, "Hangs from", |ui| read_only(ui, crate::i18n::t(b.above.support.label())));
    }
    if let Some(v) = st.void_mm.filter(|_| there) {
        super::lengths::shown(ui, "Room above (mm)", v);
    }
    prop_row(ui, "Weight (kg/m²)", |ui| read_only(ui, &format!("{:.1}", st.kg_m2)));
    if st.r > 0.0 {
        prop_row(ui, "R (m².K/W)", |ui| read_only(ui, &format!("{:.2}", st.r)));
    }
    if st.hangers_mm > 0.0 && there {
        prop_row(ui, "Load of a hanger (kg)", |ui| read_only(ui, &format!("{:.0} / {:.0}", st.hanger_kg, st.hanger_can_kg)));
        prop_row(ui, "Between two hangers (mm)", |ui| read_only(ui, &format!("{:.0}", st.hangers_mm)));
    }
    if !st.stud.is_empty() {
        prop_row(ui, "Studs", |ui| read_only(ui, &format!("{}, {:.2} m", st.stud, st.span_m)));
    }
    for w in &st.warnings {
        note(ui, format!("⚠ {}", crate::i18n::t(w)), true);
    }
}

/// The settings of the next casing and of the next hatch.
pub(super) fn casing_rows(ui: &mut egui::Ui, (gap, drop): (f64, f64), bad: &mut Option<String>) -> Action {
    let mut a = None;
    super::objects::group(ui, "Ceiling Casing");
    elec_number(ui, ("ceilingcasingsetup", "Left round the duct (mm)", "gap", false), &[], vec![Some(gap)], bad, &mut a);
    elec_number(ui, ("ceilingcasingsetup", "Under the ceiling, when traced (mm)", "drop", false), &[], vec![Some(drop)], bad, &mut a);
    a
}

pub(super) fn hatch_rows(ui: &mut egui::Ui, mm: f64, bad: &mut Option<String>) -> Action {
    let mut a = None;
    super::objects::group(ui, "Ceiling Hatch");
    elec_number(ui, ("ceilinghatchsetup", "Side of the hatch (mm)", "size", false), &[], vec![Some(mm)], bad, &mut a);
    a
}

/// The joists of a floor.
pub(super) fn joist_rows(ui: &mut egui::Ui, ids: &[String], p: &SlabParams, bad: &mut Option<String>, a: &mut Action) {
    const CMD: &str = "slabedit";
    const ITEMS: [(&str, &str); 5] = [
        ("none", "Solid slab"),
        ("concrete", "Joists and concrete blocks"),
        ("clay", "Joists and clay blocks"),
        ("polystyrene", "Joists and polystyrene blocks"),
        ("timber", "Wooden joists"),
    ];
    pick_row(ui, (CMD, "Carried by", "joists"), ids, p.joists.map_or(ITEMS[0].1, |j| j.kind.label()), &ITEMS, a);
    let Some(j) = &p.joists else { return };
    let timber = j.kind == JoistKind::Timber;
    type Get = fn(&SlabJoists) -> f64;
    let sizes: [(&str, &str, Get); 4] = [
        (if timber { "Height of the joists (mm)" } else { "Height of the blocks (mm)" }, "joistDepth", |j| j.depth_mm),
        ("Between two joists (mm)", "joistSpacing", |j| j.spacing_mm),
        ("Width of a joist (mm)", "joistWidth", |j| j.width_mm),
        (if timber { "Deck (mm)" } else { "Concrete topping (mm)" }, "joistTop", |j| j.top_mm),
    ];
    for (label, key, get) in sizes {
        elec_number(ui, (CMD, label, key, false), ids, vec![Some(get(j))], bad, a);
    }
    let way = p.joist_lines().first().map(|l| (l[1] - l[0]).angle().to_degrees().rem_euclid(180.0));
    elec_number(ui, (CMD, "Way of the joists (°)", "joistAngle", false), ids, vec![j.angle_deg.or(way)], bad, a);
}
