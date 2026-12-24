//! What the Quantities and Checks windows say when the drawing has nothing for a tab to read: a sentence that says what is missing, and a
//! button to convert the plan when the conversion can make it. Without it, a plan drawn elsewhere opens on empty tables.

use cadcraft_doc as doc;
use egui::RichText;

use crate::CadApp;
use crate::theme::Tokens;

/// What a tab reads.
pub struct Reads {
    /// The marks of the objects it reads: one of them is enough.
    apps: &'static [&'static str],
    missing: &'static str,
    /// Whether Convert Existing Drawing can make them.
    converted: bool,
}

pub const ARCHITECTURE: Reads = Reads {
    apps: &[doc::WALL_APP, doc::OPENING_APP, doc::SPACE_APP, doc::CURTAIN_APP, doc::FURNITURE_APP],
    missing: "This tab reads CADCraft walls, doors, windows and rooms: the drawing has none yet.",
    converted: true,
};
pub const STRUCTURE: Reads = Reads {
    apps: &[doc::STRUCT_APP, doc::SLAB_APP, doc::ROOF_APP, doc::STAIR_APP, doc::RAIL_APP, doc::CEILING_APP],
    missing: "This tab reads CADCraft columns, beams, slabs, roofs and stairs: the drawing has none yet.",
    converted: true,
};
pub const HVAC: Reads = Reads {
    apps: &[
        doc::DUCT_APP,
        doc::PIPE_APP,
        doc::AIR_TERMINAL_APP,
        doc::AHU_APP,
        doc::EQUIPMENT_APP,
        doc::FLOOR_LOOP_APP,
        doc::ACCESSORY_APP,
        doc::PART_APP,
        doc::RISER_APP,
        doc::PIPE_RISER_APP,
        doc::SANITARY_APP,
    ],
    missing: "This tab reads CADCraft ducts, pipes, terminals and units: the drawing has none yet.",
    converted: true,
};
pub const DUCTS: Reads = Reads { apps: &[doc::DUCT_APP], missing: "This tab reads CADCraft ducts: the drawing has none yet.", converted: true };
pub const PIPES: Reads = Reads { apps: &[doc::PIPE_APP], missing: "This tab reads CADCraft pipes: the drawing has none yet.", converted: true };
pub const NETWORKS: Reads = Reads {
    apps: &[doc::DUCT_APP, doc::PIPE_APP, doc::TRUNKING_APP, doc::EQUIPMENT_APP],
    missing: "This tab reads CADCraft ducts, pipes, trunking and units: the drawing has none yet.",
    converted: true,
};
pub const FRAME: Reads = Reads {
    apps: &[doc::STRUCT_APP],
    missing: "This tab compares the ducts with CADCraft columns and beams: the drawing has none yet.",
    converted: true,
};
pub const ROOMS: Reads = Reads { apps: &[doc::SPACE_APP], missing: "This tab reads CADCraft rooms: the drawing has none yet.", converted: true };
pub const CONTROLS: Reads =
    Reads { apps: &[doc::CONTROL_APP], missing: "This tab reads CADCraft control devices: the drawing has none yet.", converted: true };
pub const ELECTRICITY: Reads = Reads {
    apps: &[doc::DEVICE_APP, doc::CABLE_APP, doc::TRUNKING_APP],
    missing: "This tab reads CADCraft electrical devices, cables and trunking: draw them from the Electricity menu.",
    converted: false,
};
pub const PHOTOVOLTAIC: Reads = Reads {
    apps: &[doc::PV_APP],
    missing: "This tab reads CADCraft photovoltaic panels and inverters: draw them from the Photovoltaic menu.",
    converted: false,
};

/// Whether the drawing has something for `r`; else says what is missing, with the button that converts the plan.
pub fn or_say(app: &mut CadApp, ui: &mut egui::Ui, r: &Reads) -> bool {
    // Stops at the first one found: only a drawing without any is read to its end.
    if app.session.doc().is_ok_and(|d| d.holds_any(r.apps)) {
        return true;
    }
    if app.session.doc().is_ok_and(|d| d.only_attached_holds(r.apps)) {
        ui.label(RichText::new(crate::tl!("What this reads is in the attached storeys: open the drawing of each storey.")).color(Tokens::get().warn));
        ui.separator();
        return false;
    }
    ui.label(RichText::new(crate::i18n::t(r.missing)).color(Tokens::get().warn));
    if r.converted && ui.button(crate::tl!("Convert Existing Drawing")).clicked() {
        crate::convertdlg::open(app);
    }
    ui.separator();
    false
}
