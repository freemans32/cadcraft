//! perso-3d (FORK-3D.md): View ▸ 3D View, a window showing the model space in 3D
//! (`cadcraft-3d-render`). Drag to orbit, drag with the right or middle button to pan, scroll to
//! zoom; a click selects the object under the cursor (through the `select` command). The scene
//! is rebuilt when the drawing changes. Scripts and agents get the same picture from VIEW3D.

use std::sync::{Arc, Mutex};

use cadcraft_3d_render::{Camera, Frame, Scene, render};
use cadcraft_color::Rgb;
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// Degrees turned per point dragged.
const ORBIT_DEG_PER_POINT: f64 = 0.4;

#[derive(Default)]
struct State {
    /// What the scene was built from: see [`fingerprint`].
    stamp: Option<u64>,
    scene: Arc<Scene>,
    cam: Option<Camera>,
    /// The camera, size and stamp the texture was drawn with.
    drawn: Option<(Camera, [u32; 2], u64)>,
    tex: Option<egui::TextureHandle>,
    frame: Option<Frame>,
}

pub fn route(app: &mut CadApp, id: &str, _params: &Value) -> Option<Result<Value, String>> {
    match id {
        "ui.view3d" => {
            app.ui.dialog = Some("view3d".into());
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}

/// Changes whenever an object of the model is added, removed or changed (objects are shared
/// and replaced on change, so their addresses say it).
fn fingerprint(d: &cadcraft_doc::Drawing) -> u64 {
    d.model.iter().fold(d.model.len() as u64, |h, e| h.rotate_left(5) ^ (Arc::as_ptr(e) as usize as u64))
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let id = egui::Id::unique("perso3d.view3d");
    let state = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<State>>>(id).clone());
    let Ok(mut st) = state.lock() else { return };
    let mut select: Option<cadcraft_doc::Handle> = None;
    egui::Window::new(crate::tl!("3D View")).id(id).open(open).default_size([800.0, 560.0]).resizable(true).show(ctx, |ui| {
        let Ok(doc) = app.session.doc() else {
            ui.label(crate::tl!("No drawing open"));
            return;
        };
        let stamp = fingerprint(doc);
        if st.stamp != Some(stamp) {
            st.scene = Arc::new(Scene::of_model(doc));
            st.stamp = Some(stamp);
        }
        let ppp = f64::from(ctx.pixels_per_point());
        let mut view: Option<(f64, f64)> = None;
        ui.horizontal(|ui| {
            for (label, yaw, pitch) in [("Top", -90.0, 89.9), ("Front", -90.0, 0.0), ("Right", 0.0, 0.0), ("SE Isometric", -45.0, 35.264)] {
                if ui.button(crate::i18n::t(label)).clicked() {
                    view = Some((yaw, pitch));
                }
            }
            if ui.button(crate::tl!("Zoom Extents")).clicked() {
                view = st.cam.map(|c| (c.yaw, c.pitch));
            }
            if st.scene.truncated {
                ui.label(crate::tl!("Some objects are left out"));
            }
        });
        let avail = ui.available_size().max(egui::vec2(16.0, 16.0));
        let (rect, resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, crate::tl!("3D View")));
        let size = [((rect.width() as f64) * ppp).round().max(1.0) as u32, ((rect.height() as f64) * ppp).round().max(1.0) as u32];
        if st.cam.is_none() || view.is_some() {
            let (yaw, pitch) = view.unwrap_or((-45.0, 35.264));
            st.cam = Some(Camera::fit(&st.scene, yaw, pitch, size[0], size[1]));
        }
        let Some(mut cam) = st.cam else { return };
        let d = resp.drag_delta();
        if resp.dragged_by(egui::PointerButton::Primary) {
            cam.orbit(-f64::from(d.x) * ORBIT_DEG_PER_POINT, f64::from(d.y) * ORBIT_DEG_PER_POINT);
        } else if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            cam.pan(f64::from(d.x) * ppp, f64::from(d.y) * ppp);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                cam.zoom((f64::from(scroll) / 200.0).exp());
            }
        }
        st.cam = Some(cam);
        // While the view moves, a quarter of the pixels: four times faster, sharp again when it stops.
        let moving = resp.dragged() || (resp.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0));
        let size = if moving { [size[0].div_ceil(2), size[1].div_ceil(2)] } else { size };
        let shown = if moving { Camera { scale: cam.scale / 2.0, ..cam } } else { cam };
        if st.drawn != Some((cam, size, stamp)) {
            let bg = Tokens::get().canvas;
            let f = render(&st.scene, &shown, size[0], size[1], Rgb(bg.r(), bg.g(), bg.b()));
            let img = egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba);
            match &mut st.tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => st.tex = Some(ctx.load_texture("perso3d.view3d", img, egui::TextureOptions::LINEAR)),
            }
            st.frame = Some(f);
            st.drawn = Some((cam, size, stamp));
        }
        if let Some(t) = &st.tex {
            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        if resp.clicked()
            && let (Some(p), Some(f)) = (resp.interact_pointer_pos(), &st.frame)
        {
            // The frame may be a moving one, at half the size: pick in its pixels.
            let at = (p - rect.min) * (f.width as f32 / rect.width().max(1.0));
            select = f.picked(at.x.max(0.0) as u32, at.y.max(0.0) as u32);
        }
    });
    drop(st);
    if let Some(h) = select {
        let _ = app.run("select", json!({ "handles": [h.hex()] }));
    }
}
