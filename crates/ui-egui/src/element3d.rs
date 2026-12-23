//! perso-3d (FORK-3D.md): one object of a storey attached to a building, clicked in the 3D view: shown in the selection colour, with a card that
//! reads its properties. It is changed in the storey's own drawing, which the card opens with the object selected.

use cadcraft_3d_render::{Camera, Frame, Scene, Style, Tri, block_drawing, render_styled};
use cadcraft_color::Rgb;
use cadcraft_engine::doc::{Drawing, EntityKind, Handle, level_of};
use egui::{Rect, vec2};
use serde_json::json;

use crate::CadApp;

pub(crate) struct Element {
    /// The reference that attaches the storey.
    pub storey: Handle,
    /// The object, in the storey's block.
    pub part: Handle,
    /// The drawing it was read from ([`crate::view3d::fingerprint`]).
    pub stamp: u64,
    block: String,
    /// Where it is among the storey's objects: the same in the storey's file.
    index: usize,
    /// The storey as a drawing.
    inner: Drawing,
}

impl Element {
    /// The object the face `t` of the building `d` belongs to; `None` when it is not in an attached drawing.
    pub fn new(d: &Drawing, t: &Tri, stamp: u64) -> Option<Element> {
        let e = d.entity(t.handle)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let b = d.block(&i.block).filter(|b| b.xref_path.is_some())?;
        let index = b.entities.iter().position(|x| x.handle == t.part)?;
        Some(Element { storey: t.handle, part: t.part, stamp, block: i.block.clone(), index, inner: block_drawing(d, b, level_of(e).is_some()) })
    }

    /// The storey, and the object's place and type in it ([`open_storey`]).
    pub fn place(&self) -> (String, Option<(usize, &'static str)>) {
        (self.block.clone(), self.inner.entity(self.part).map(|o| (self.index, o.kind.type_name())))
    }

    /// Its visible faces in the colour `hi`, half and half with their shading.
    pub fn highlight(&self, f: &mut Frame, scene: &Scene, cam: &Camera, hi: egui::Color32) {
        let own = render_styled(&scene.only(self.storey, self.part), cam, f.width, f.height, Rgb(0, 0, 0), Style::Shaded);
        for (((px, near), mine), is) in f.rgba.as_chunks_mut::<4>().0.iter_mut().zip(&f.depth).zip(&own.depth).zip(&own.pick) {
            if is.is_some() && *mine >= near - near.abs() * 1e-6 {
                for (c, t) in px.iter_mut().zip([hi.r(), hi.g(), hi.b()]) {
                    *c = ((u16::from(*c) + u16::from(t)) / 2) as u8;
                }
            }
        }
    }
}

/// The card of `e` in the drawing area `rect`; false once it is done with.
pub(crate) fn card(app: &mut CadApp, ctx: &egui::Context, rect: Rect, e: &Element) -> bool {
    let (mut open, mut edit, mut whole) = (true, false, false);
    let Some(o) = e.inner.entity(e.part) else { return false };
    let title = crate::tf!("Object of {storey}", storey = e.block);
    egui::Window::new(title)
        .id(egui::Id::unique("perso3d.element"))
        .open(&mut open)
        .collapsible(true)
        .default_pos(rect.left_bottom() + vec2(12.0, -420.0))
        .default_size(vec2(300.0, 320.0))
        .constrain_to(rect)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                // Without the storey's name, which an attached drawing puts before its layers.
                let layer = o.common.layer.strip_prefix(&e.block).and_then(|l| l.strip_prefix('|')).unwrap_or(&o.common.layer);
                ui.label(format!("{} : {layer}", crate::tl!("Layer")));
                if crate::palettes::is_parametric(&e.inner, e.part) {
                    ui.scope(|ui| {
                        // To read: nearly as legible as the palette.
                        ui.visuals_mut().disabled_alpha = 0.8;
                        ui.disable();
                        crate::palettes::read_object(ui, &e.inner, e.part);
                    });
                } else {
                    ui.label(crate::i18n::t(o.kind.type_name()));
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                edit = ui.button(crate::tl!("Edit in Its Drawing")).clicked();
                whole = ui.button(crate::tl!("Select the Whole Storey")).clicked();
            });
        });
    if whole {
        app.session.set_selection(vec![e.storey]);
        return false;
    }
    if edit {
        let (block, object) = e.place();
        open_storey(app, &block, object);
        return false;
    }
    open
}

/// Opens the drawing attached as `block`, with its object number `index` selected when it is still of that type.
pub(crate) fn open_storey(app: &mut CadApp, block: &str, object: Option<(usize, &str)>) {
    if let Err(m) = app.run("xopen", json!({ "name": block })) {
        app.session.echo(m);
        return;
    }
    let found = object.and_then(|(i, kind)| app.session.doc().ok()?.model.iter().nth(i).filter(|x| x.kind.type_name() == kind).map(|x| x.handle));
    if let Some(h) = found {
        app.session.set_selection(vec![h]);
    }
}
