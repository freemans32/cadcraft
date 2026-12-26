//! The guide of the Convert Existing Drawing window: what it does, tab by tab, with pictures made from a drawing of our own.

use egui::{RichText, TextureOptions, vec2};

use crate::CadApp;

/// The pictures, in the order the sections name them.
const IMAGES: [(&str, &[u8]); 5] = [
    ("plan", include_bytes!("../assets/convert-guide/plan.png")),
    ("layers", include_bytes!("../assets/convert-guide/layers.png")),
    ("runs", include_bytes!("../assets/convert-guide/runs.png")),
    ("blocks", include_bytes!("../assets/convert-guide/blocks.png")),
    ("result", include_bytes!("../assets/convert-guide/result.png")),
];

/// A section: its title, its paragraphs (a line starting with "- " is a list item) and the picture under it.
type Section = (&'static str, &'static [&'static str], Option<usize>);

const SECTIONS: &[Section] = &[
    (
        "What this tool does",
        &[
            "It turns a plan drawn in other software (lines, polylines, blocks, texts) into CADCraft HVAC objects: ducts, pipes, refrigerant links, terminals, units and accessories.",
            "It works the way a person reads a plan: two parallel lines are one duct, a green dotted line with a size beside it is a refrigerant link, a block called « Bouche de soufflage » is a supply terminal. Names help, but what is drawn comes first.",
            "Nothing is lost: your original drawing stays where it is, the new objects are added, and one Undo removes the whole conversion.",
        ],
        Some(0),
    ),
    (
        "Before you start",
        &[
            "- Open your plan in CADCraft, preferably a copy of it. DWG, DXF and the other formats CADCraft opens all work.",
            "- Only the layers that are on are read. Turn off (or freeze) the layers you do not want converted, for example the ones that already hold CADCraft objects.",
            "- Only model space is read. Walls are not converted by this tool.",
            "- The unit is found by itself (millimetres, centimetres or metres). If it looks wrong, choose it in the « Drawn in » list.",
        ],
        None,
    ),
    (
        "Open the window",
        &[
            "Menu Draw > HVAC > Convert Existing Drawing, or type DUCTCONVERT.",
            "If objects are selected when you open it, their layers are already ticked. Later, clicking an object on the drawing ticks its layer (or its block, or finds its run) by itself.",
        ],
        None,
    ),
    (
        "Layers: ducts and pipes",
        &[
            "The window opens on the automatic conversion: what it is sure of is already ticked, what is doubtful waits for your tick. The tabs below are under « Set in detail ».",
            "Every layer of the plan is a row. Tick the layers to convert; « Tick all shown » ticks what the search shows, « Only layers with ducts » hides the others.",
            "« Convert as » tells what the layer holds: ducts (round or rectangular, found by their width), a pipe service, or a refrigerant link. « Auto » reads the drawing: a width that is a standard diameter is a round duct, a larger one a rectangular duct.",
            "« Air » is the way the air goes (supply, extract, fresh air, exhaust) and « Size if unlabelled » is the height given to a rectangular duct that has no label. A label such as 500x300 beside a duct always wins.",
            "The table under the list counts what the ticked layers would give, before anything is drawn: it is a preview. To change one run only, use the Runs tab.",
        ],
        Some(1),
    ),
    (
        "Runs: one by one",
        &[
            "The Layers tab changes a whole layer at once. The Runs tab lists every run found on the ticked layers, so you can change just one.",
            "- Keep: untick a run to leave it out.",
            "- Convert as: change its type, for example a run found round that is really rectangular.",
            "- Size: type the size (Ø250, 500x300). The grey text is the size that was detected.",
            "- Air: the way the air goes in this run only.",
            "- Show: zooms on the run on the drawing.",
            "Click a run on the drawing to convert it alone: it is coloured, and the list scrolls to it. Click others to add them, Shift+click to take one back; « Keep all » goes back to the whole list.",
        ],
        Some(2),
    ),
    (
        "Blocks: units and accessories",
        &[
            "Terminals, units and accessories are usually blocks. Each block name is a row with the number of times it is inserted, and what CADCraft thinks it is.",
            "Choose what it becomes: supply or extract terminal, indoor or outdoor unit, damper, fire damper, silencer and so on. « Elbow or fitting » is for elbows, tees and reducers drawn as blocks: they are not created, they only give their air direction to the ducts they sit on.",
            "« Save as new model » keeps the block in your library, so the next plan uses it as it is.",
            "Convert the ducts first or at the same time: an accessory is placed on a duct, and « Connect the new terminals with flexible ducts » joins each new terminal to the nearest duct.",
        ],
        Some(3),
    ),
    (
        "Convert, then check",
        &[
            "Press « Convert ». The new objects are drawn over the plan, on CADCraft's own HVAC layers. Turn the original layers off to see only the result: if the layers CADCraft uses are off, turn them on.",
            "- Elbows are drawn where two runs turn, tees where a branch stops on a run, and a reducer where the size changes, past the tee when there is one.",
            "- A label that disagrees with the size measured on the drawing is listed under the table with its position: look at these first.",
            "- What could not be placed (for example an accessory that is not on a duct) is reported in a message under the table.",
        ],
        Some(4),
    ),
    (
        "Good to know",
        &[
            "- Lines that are not parallel to a partner (a single line) are read as pipes, only on a layer you set as a pipe.",
            "- A duct drawn with its axis line (two edges and a line between them) is one duct, not three.",
            "- A drawing in which a duct is made of broken or very short lines can give runs cut in pieces: use the Runs tab to leave the pieces out or change them.",
            "- Run the conversion a second time on the same plan and you get the objects twice: Undo first.",
        ],
        None,
    ),
];

/// The picture `i`, loaded once into a texture.
fn picture(ui: &mut egui::Ui, i: usize) {
    let (name, bytes) = IMAGES[i];
    let id = egui::Id::unique(("convert_guide_image", name));
    let texture = ui.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let texture = ui.ctx().load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(t) = texture {
        let wide = ui.available_width().min(t.size()[0] as f32);
        let scale = wide / t.size()[0] as f32;
        ui.add(egui::Image::new(&t).fit_to_exact_size(vec2(wide, t.size()[1] as f32 * scale)));
    }
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut to_convert = false;
    egui::Window::new(crate::tl!("Convert Existing Drawing: Guide"))
        .id(egui::Id::unique("convert_guide"))
        .open(open)
        .default_size(vec2(900.0, 640.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (title, paragraphs, image) in SECTIONS {
                    ui.add_space(6.0);
                    ui.heading(crate::i18n::t(title));
                    for p in *paragraphs {
                        ui.label(RichText::new(crate::i18n::t(p)));
                    }
                    if let Some(i) = image {
                        ui.add_space(4.0);
                        picture(ui, *i);
                    }
                }
                ui.add_space(10.0);
                to_convert = ui.button(crate::tl!("Open the Convert window")).clicked();
            });
        });
    if to_convert {
        crate::convertdlg::open(app);
    }
}
