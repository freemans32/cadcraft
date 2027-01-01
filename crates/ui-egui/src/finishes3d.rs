//! perso-3d (FORK-3D.md): Format ▸ Finishes, the window that says what the walls, the roofs and the
//! floors are made of in the realistic 3D view: samples to click, for the selected objects or for the
//! whole drawing. It acts through FINISH.

use cadcraft_3d_render::finish::{FINISHES, Place, chosen, defaults, of, swatch};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// Side of a sample, points and pixels.
const SAMPLE: f32 = 58.0;
const SAMPLE_PX: usize = 116;

/// FINISH from the menu or typed with nothing opens the window.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "finish" || !params.is_null() {
        return None;
    }
    app.ui.dialog = Some("finishes3d".into());
    Some(Ok(Value::Null))
}

/// The picture of finish `k`, painted once.
fn sample(ctx: &egui::Context, k: u8) -> egui::TextureHandle {
    let id = egui::Id::unique(("perso3d.finish", k));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let rgb: Vec<u8> = swatch(k, SAMPLE_PX).into_iter().flatten().collect();
    let image = egui::ColorImage::from_rgb([SAMPLE_PX, SAMPLE_PX], &rgb);
    let t = ctx.load_texture(format!("finish{k}"), image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut act = None;
    let mut look = false;
    let realistic = crate::main3d::is_realistic();
    let tool = crate::detach::Tool { key: "finishes3d", title: crate::tl!("Finishes").to_string(), size: egui::vec2(460.0, 560.0), raise: false, scroll: false };
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open, |ui| {
        let Ok(doc) = app.session.doc() else {
            ui.label(crate::tl!("No drawing open"));
            return;
        };
        let selected = app.session.selection();
        ui.label(if selected.is_empty() {
            crate::tl!("Click a sample: the whole drawing takes it. To finish only some objects, select them first.").to_string()
        } else {
            crate::tf!("Click a sample: the {n} selected objects take it.", n = selected.len())
        });
        ui.weak(crate::tl!("A selected room takes a floor and wall finish of its own."));
        if !realistic {
            ui.horizontal_wrapped(|ui| {
                ui.weak(crate::tl!("The finishes show in the realistic style."));
                look |= ui.button(crate::tl!("Show it")).clicked();
            });
        }
        ui.separator();
        let usual = defaults(doc);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (place, usual) in Place::ALL.into_iter().zip(usual) {
                ui.strong(crate::i18n::t(place.label()));
                // The selection's own finish when it has one, else the drawing's.
                let own = selected.first().and_then(|h| doc.entity(*h)).and_then(|e| chosen(&e.common.xdata, place));
                let now = own.unwrap_or(usual);
                ui.horizontal_wrapped(|ui| {
                    // Its own samples first. The interior floors list every texture: a roof drawn as a floor is found there.
                    let own = FINISHES.iter().filter(|f| f.places.contains(&place));
                    let others = FINISHES.iter().filter(|f| matches!(place, Place::Floor | Place::Solid) && !f.places.contains(&place) && f.offered(place));
                    for f in own.chain(others) {
                        let k = of(f.name);
                        if tile(ui, k, crate::i18n::t(f.label), k == now) {
                            act = Some(json!({ "place": place.name(), "finish": f.name }));
                        }
                    }
                });
                ui.add_space(6.0);
            }
        });
        if let Some(p) = act.as_mut().filter(|_| !selected.is_empty()) {
            p["handles"] = selected.iter().map(|h| json!(h.hex())).collect();
        }
    });
    app.detached = detached;
    if look && let Err(e) = app.run("ui.view3d.look", json!({ "style": "realistic" })) {
        app.session.echo(e);
    }
    if let Some(p) = act
        && let Err(e) = app.run("finish", p)
    {
        app.session.echo(e);
    }
}

/// A sample with its name under it: true when it is clicked.
fn tile(ui: &mut egui::Ui, k: u8, name: &str, on: bool) -> bool {
    let tk = Tokens::get();
    let texture = sample(ui.ctx(), k);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(SAMPLE + 12.0, SAMPLE + 26.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    if ui.is_rect_visible(rect) {
        let image = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 2.0), egui::Vec2::splat(SAMPLE));
        let p = ui.painter();
        p.image(texture.id(), image, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        if on || r.hovered() || r.has_focus() {
            p.rect_stroke(image.expand(1.0), 2.0, egui::Stroke::new(if on { 3.0 } else { 1.5 }, tk.accent), egui::StrokeKind::Outside);
        }
        let mut job = egui::text::LayoutJob::simple(name.to_string(), egui::FontId::proportional(9.5), ui.visuals().text_color(), SAMPLE + 10.0);
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 2;
        let text = ui.fonts_mut(|f| f.layout_job(job));
        p.galley(egui::pos2(rect.center().x, image.bottom() + 2.0), text, ui.visuals().text_color());
    }
    r.on_hover_text(name).clicked()
}
