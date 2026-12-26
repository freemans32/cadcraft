//! The Tools tab: the tools that work on the whole drawing (converting a plan made elsewhere, the quantities of every
//! trade, the design charts, the legends), gathered in one place so they are reachable without opening each trade's tab.

use egui::RichText;

use super::building::row_tip;
use super::thumbs;
use crate::CadApp;
use crate::theme::Tokens;

/// A row of the tab: its label, what it does, the command it starts.
type Item = (&'static str, &'static str, &'static str);

const EXISTING: &[Item] = &[(
    "Convert Existing Drawing",
    "Turns the ducts, pipes, units and accessories of a drawing made elsewhere into HVAC objects, with their sizes and lengths.",
    "ductconvert",
)];

const QUANTITIES: &[Item] = &[
    (
        "Schedule...",
        "A table of the objects you choose (rooms, doors, equipment...), with your columns, filters and totals. It follows the drawing.",
        "schedule",
    ),
    (
        "Sheet Set...",
        "The sheets of this drawing: their numbers, titles and revisions, one title block for all, and one PDF.",
        "sheetset",
    ),
    (
        "HVAC Quantities",
        "Counts the ducts, fittings, terminals, units, risers and equipment of this drawing (one drawing per level), and saves a spreadsheet.",
        "hvactakeoff",
    ),
    (
        "Heating Load",
        "Works out what each heated room loses on the coldest day, from its walls, windows, height and fresh air, and writes it on the room.",
        "heatload",
    ),
    (
        "Cooling Load",
        "Works out each cooled room's load hour by hour on a clear summer day (sun on each facade, occupants, lighting, equipment, fresh air) and writes its peak on the room.",
        "coolload",
    ),
    (
        "Cold Room",
        "Works out the power a cold room or a freezer needs (panels, goods, door, people, fans), and chooses its condensing unit and its unit coolers.",
        "coldroom",
    ),
    ("Electrical Quantities", "The cables, devices, boards and loads of the level, for Excel.", "electakeoff"),
    ("Control Points", "The points, controllers and buses of the controls, for Excel.", "controltakeoff"),
    ("Structure Takeoff", "Adds up the steel and the slabs of the drawing.", "structtakeoff"),
];

const CHARTS: &[Item] = &[
    ("Design Charts", "The tables and rules the sizing tools apply: refrigerant links, water pipes, drains, ducts.", "ui.charts"),
    (
        "Network Legend",
        "Puts a legend on the plan: a row for each network, in its colour and line type, with its name, its pipes and their length.",
        "networklegend",
    ),
    ("Circuit Legend", "A row for each circuit: its colour, name, cable, length, power and breaker.", "circuitlegend"),
    ("Single-Line Diagram", "The boards with their breakers and, for each circuit, its breaker, cable and load.", "singleline"),
];

/// The body of the Tools tab.
pub(super) fn body(app: &mut CadApp, ui: &mut egui::Ui) {
    let mut start: Option<&'static str> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        for (title, items) in [("Existing drawing", EXISTING), ("Quantities", QUANTITIES), ("Charts and legends", CHARTS)] {
            ui.add_space(6.0);
            ui.label(RichText::new(crate::i18n::t(title)).strong().color(Tokens::get().text));
            for (label, tip, command) in items {
                if row_tip(ui, crate::i18n::t(label), crate::i18n::t(tip), None, false, thumbs::paint_quantities) {
                    start = Some(command);
                }
            }
        }
    });
    if let Some(id) = start {
        app.cmd.buffer.clear();
        app.start(id);
    }
}
