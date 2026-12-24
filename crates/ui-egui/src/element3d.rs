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
        let EntityKind::Insert(i) = &d.entity(t.handle)?.kind else { return None };
        let index = d.block(&i.block)?.entities.iter().position(|x| x.handle == t.part)?;
        Element::at(d, t.handle, index, stamp)
    }

    /// The object number `index` of the storey attached by `storey`.
    fn at(d: &Drawing, storey: Handle, index: usize, stamp: u64) -> Option<Element> {
        let e = d.entity(storey)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let b = d.block(&i.block).filter(|b| b.xref_path.is_some())?;
        let part = b.entities.iter().nth(index)?.handle;
        Some(Element { storey, part, stamp, block: i.block.clone(), index, inner: block_drawing(d, b, level_of(e).is_some()) })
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
                px[3] = 255;
                for (c, t) in px.iter_mut().zip([hi.r(), hi.g(), hi.b()]) {
                    *c = ((u16::from(*c) + u16::from(t)) / 2) as u8;
                }
            }
        }
    }
}

/// The height of `e`, to change: the new one once it is set, and whether the objects like it take it too.
fn height_row(ui: &mut egui::Ui, e: &Element) -> Option<(f64, bool)> {
    let given = cadcraft_engine::cmd::height3d::height_of(&e.inner, e.part)?;
    let id = ui.scope_id().with(("perso3d.height", e.storey, e.part, e.stamp));
    let mut h = ui.data(|d| d.get_temp::<f64>(id)).or(given).unwrap_or_else(|| {
        // The height it is shown at: a duct can have that of the unit it goes to.
        cadcraft_3d_render::laid_ducts(&e.inner).get(&e.part).copied().unwrap_or(cadcraft_3d_render::DEFAULT_ALTITUDE_MM)
    });
    let mut done = false;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(crate::tl!("Height above the floor"));
        let r = ui.add(egui::DragValue::new(&mut h).speed(10.0).range(-100_000.0..=1_000_000.0).max_decimals(0).suffix(" mm")).labelled_by(label.id);
        ui.data_mut(|d| d.insert_temp(id, h));
        done = ui.add_enabled(given != Some(h) && !r.has_focus(), egui::Button::new(crate::tl!("Set"))).clicked();
        done |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && given != Some(h);
    });
    if given.is_none() {
        ui.weak(crate::tl!("No height was given: this is the usual one."));
    }
    let id = egui::Id::unique("perso3d.height.alike");
    let mut alike = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
    ui.checkbox(&mut alike, crate::tl!("Also the others of its kind in this storey that have no height"));
    ui.data_mut(|d| d.insert_temp(id, alike));
    ui.weak(crate::tl!("Set writes the storey's own file; the previous one is kept beside it."));
    done.then_some((h, alike))
}

/// The card of `e` in the drawing area `rect`; `None` once it is done with, else the object it shows now.
pub(crate) fn card(app: &mut CadApp, ctx: &egui::Context, rect: Rect, e: Element) -> Option<Element> {
    let (mut open, mut edit, mut whole) = (true, false, false);
    let mut height = None;
    let o = e.inner.entity(e.part)?;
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
            height = height_row(ui, &e);
            ui.horizontal_wrapped(|ui| {
                edit = ui.button(crate::tl!("Edit in Its Drawing")).clicked();
                whole = ui.button(crate::tl!("Select the Whole Storey")).clicked();
            });
        });
    if whole {
        app.session.set_selection(vec![e.storey]);
        return None;
    }
    if edit {
        let (block, object) = e.place();
        open_storey(app, &block, object);
        return None;
    }
    if let Some((h, alike)) = height {
        let r = app.run("heightset", json!({ "handle": e.part.hex(), "storey": e.storey.hex(), "height": h, "alike": alike }));
        match r {
            // The storey was loaded again: the same object of it.
            Ok(r) => {
                app.session.echo(crate::tf!("Height set on {n} objects.", n = r["count"].as_u64().unwrap_or(1)));
                app.session.set_selection(Vec::new());
                let d = app.session.doc().ok()?;
                return Element::at(d, e.storey, e.index, crate::view3d::fingerprint(d));
            }
            Err(m) => app.session.echo(m),
        }
    }
    open.then_some(e)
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
