//! What the conversion will make of the plan, shown on the plan before it is done: each object in the colour of what it becomes, what is
//! doubtful in the colour of a warning, the rest dimmed.

use std::collections::BTreeSet;

use cadcraft_doc::EntityKind;
use egui::RichText;

use super::ConvertDlgState;
use crate::CadApp;
use crate::theme::Tokens;

/// What the objects become, in the order of [`Tokens::preview`]; the last is what is left to confirm.
const GROUPS: [&str; 9] = [
    "Walls and structure",
    "Doors",
    "Windows",
    "Floors, ceilings, roofs",
    "Furniture and fixtures",
    "Ducts, terminals, units",
    "Pipes and refrigerant lines",
    "Controls and electricity",
    "To confirm",
];
const TO_CONFIRM: usize = GROUPS.len() - 1;

/// The group of what a layer or a block is converted as.
fn group(kind: &str) -> usize {
    match kind {
        "wall" | "curtain" | "column" | "beam" | "rail" => 0,
        "door" => 1,
        "window" => 2,
        "slab" | "ceiling" | "roof" => 3,
        "furniture" | "sanitary" => 4,
        "condensate" | "chilledWater" | "hotWater" | "changeOver" | "coldWater" | "domesticHotWater" | "wasteWater" => 6,
        k if k.starts_with("refrigerant") => 6,
        k if ["control:", "elec:", "cable:"].iter().any(|p| k.starts_with(p)) => 7,
        _ => 5,
    }
}

/// Colours the plan as the window stands; plain when `on` is false.
pub(super) fn show(app: &mut CadApp, on: bool) {
    let Some(st) = app.convert_dlg.as_mut() else { return };
    st.legend.clear();
    let Ok(d) = app.session.doc() else { return };
    let mut groups: Vec<Vec<cadcraft_doc::Handle>> = vec![Vec::new(); GROUPS.len()];
    if on {
        let (unsure, unsure_blocks) = (st.doubtful_layers(&app.convert_store), st.doubtful_blocks(&app.convert_store));
        // A block that is one wall, one slab… goes with its layer; the others have a choice of their own.
        let elements: BTreeSet<&str> = st.blocks.iter().filter(|b| b.plan.element()).map(|b| b.name.as_str()).collect();
        let layer = |name: &str| match st.ticked.contains(name) {
            true => Some(group(st.choices.get(name).map_or("auto", |c| c.kind.as_str()))),
            false => unsure.iter().any(|n| n == name).then_some(TO_CONFIRM),
        };
        let block = |name: &str, h: cadcraft_doc::Handle| match st.ticked_blocks.contains(name) {
            true if st.picked_blocks.get(name).is_none_or(|only| only.contains(&h.hex())) => st.block_choices.get(name).map(|c| group(&c.kind)),
            true => None,
            false => unsure_blocks.iter().any(|n| n == name).then_some(TO_CONFIRM),
        };
        // Asked once for each layer: a plan has thousands of objects on a few of them.
        let mut known: std::collections::HashMap<&str, Option<usize>> = std::collections::HashMap::new();
        for e in d.model.iter().filter(|e| !cadcraft_engine::made_here(e)) {
            let to = match &e.kind {
                EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::Dimension(_) => None,
                EntityKind::Insert(i) => {
                    let name = cadcraft_engine::converted_block_name(&i.block);
                    if elements.contains(name.as_str()) { layer(&e.common.layer) } else { block(&name, e.handle) }
                }
                _ => *known.entry(e.common.layer.as_str()).or_insert_with_key(|n| layer(n)),
            };
            if let Some(list) = to.and_then(|g| groups.get_mut(g)) {
                list.push(e.handle);
            }
        }
    }
    let colors = Tokens::get().preview;
    st.legend = groups.iter().zip(GROUPS).zip(colors).filter(|((h, _), _)| !h.is_empty()).map(|((h, name), color)| (color, name, h.len())).collect();
    app.canvas.tints.set(app.session.active, colors.into_iter().zip(groups).filter(|(_, h)| !h.is_empty()).collect());
}

/// The colours and what they stand for, with the number of objects, and the box that turns them off. Whether it was clicked.
pub(super) fn legend(ui: &mut egui::Ui, st: &mut ConvertDlgState) -> bool {
    ui.horizontal_wrapped(|ui| {
        let mut on = !st.plain;
        let hint = crate::tl!("Each object in the colour of what it becomes; the rest of the plan is dimmed.");
        let clicked = ui.checkbox(&mut on, crate::tl!("Show in colours on the plan")).on_hover_text(hint).changed();
        st.plain = !on;
        for (color, name, count) in &st.legend {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(RichText::new("■").color(*color));
                ui.label(format!("{}: {count}", crate::i18n::t(name)));
            });
        }
        clicked
    })
    .inner
}
