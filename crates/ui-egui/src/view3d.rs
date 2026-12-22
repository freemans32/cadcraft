//! perso-3d (FORK-3D.md): View ▸ 3D View, a window showing the model space in 3D
//! (`cadcraft-3d-render`). Drag to orbit, drag with the right or middle button to pan, scroll to
//! zoom; a click selects the object under the cursor (through the `select` command). A cube in
//! the corner shows which way the view looks, and a click on one of its faces looks at that
//! side. The scene is rebuilt when the drawing changes. Scripts and agents get the same picture
//! from VIEW3D.

use std::sync::{Arc, Mutex};

use cadcraft_3d_render::{Camera, Frame, PERSPECTIVE_FOV, Scene, Style, render_styled};
use cadcraft_color::Rgb;
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// Degrees turned per point dragged.
pub(crate) const ORBIT_DEG_PER_POINT: f64 = 0.4;
/// The navigation cube: half its side on screen and its margin from the corner (points).
const CUBE_HALF: f32 = 26.0;
const CUBE_MARGIN: f32 = 16.0;
/// The cube's faces: outward normal, label, and the view looking at it (yaw, pitch).
const FACES: [([f64; 3], &str, f64, f64); 6] = [
    ([0.0, 0.0, 1.0], "Top", -90.0, 89.9),
    ([0.0, 0.0, -1.0], "Bottom", -90.0, -89.9),
    ([0.0, -1.0, 0.0], "Front", -90.0, 0.0),
    ([0.0, 1.0, 0.0], "Back", 90.0, 0.0),
    ([1.0, 0.0, 0.0], "Right", 0.0, 0.0),
    ([-1.0, 0.0, 0.0], "Left", 180.0, 0.0),
];

#[derive(Default)]
struct State {
    /// What the scene was built from: see [`fingerprint`].
    stamp: Option<u64>,
    scene: Arc<Scene>,
    cam: Option<Camera>,
    style: Style,
    perspective: bool,
    /// The camera, size, stamp and style the texture was drawn with.
    drawn: Option<(Camera, [u32; 2], u64, Style)>,
    tex: Option<egui::TextureHandle>,
    frame: Option<Frame>,
}

pub fn route(app: &mut CadApp, id: &str, _params: &Value) -> Option<Result<Value, String>> {
    match id {
        "ui.view3d" => {
            app.ui.dialog = Some("view3d".into());
            Some(Ok(Value::Null))
        }
        "ui.view3d.look" => Some(crate::main3d::look(app, _params)),
        _ => None,
    }
}

/// Changes whenever an object of the model is added, removed or changed (objects are shared
/// and replaced on change, so their addresses say it).
pub(crate) fn fingerprint(d: &cadcraft_doc::Drawing) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let objects = d.model.iter().fold(d.model.len() as u64, |h, e| h.rotate_left(5) ^ (Arc::as_ptr(e) as usize as u64));
    // The levels set the height of what stands on them, and the current one what shows.
    let mut h = DefaultHasher::new();
    for l in d.levels() {
        (&l.name, l.elevation_mm.to_bits()).hash(&mut h);
    }
    (&d.level_view.current, d.level_view.others.name()).hash(&mut h);
    objects ^ h.finish()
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
            let mut style = st.style;
            egui::ComboBox::from_id_salt("perso3d.view3d.style")
                .selected_text(crate::i18n::t(style.name()))
                .show_ui(ui, |ui| {
                    for s in Style::ALL {
                        ui.selectable_value(&mut style, s, crate::i18n::t(s.name()));
                    }
                })
                .response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::tl!("Visual style")));
            st.style = style;
            ui.checkbox(&mut st.perspective, crate::tl!("Perspective"));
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
        cam.fov = if st.perspective { PERSPECTIVE_FOV } else { 0.0 };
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
        let style = st.style;
        if st.drawn != Some((cam, size, stamp, style)) {
            let bg = Tokens::get().canvas;
            let f = render_styled(&st.scene, &shown, size[0], size[1], Rgb(bg.r(), bg.g(), bg.b()), style);
            let img = egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba);
            match &mut st.tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => st.tex = Some(ctx.load_texture("perso3d.view3d", img, egui::TextureOptions::LINEAR)),
            }
            st.frame = Some(f);
            st.drawn = Some((cam, size, stamp, style));
        }
        if let Some(t) = &st.tex {
            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        let cube = cube(ui, rect, &cam, resp.hover_pos());
        if resp.clicked()
            && let Some((yaw, pitch)) = cube
        {
            let mut c = cam;
            (c.yaw, c.pitch) = (yaw, pitch);
            st.cam = Some(c);
        } else if resp.clicked()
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

/// Draws the navigation cube in the view's top right corner, turned as the camera looks, and
/// returns the view of the face under the pointer, if any.
pub(crate) fn cube(ui: &egui::Ui, rect: egui::Rect, cam: &Camera, pointer: Option<egui::Pos2>) -> Option<(f64, f64)> {
    let tk = Tokens::get();
    let (back, right, up) = cam.axes();
    let center = cube_center(rect);
    let screen = |p: Vec3| center + egui::vec2(p.dot(right) as f32, -p.dot(up) as f32) * CUBE_HALF;
    let painter = ui.painter_at(rect);
    let mut hit = None;
    for (n, label, yaw, pitch) in FACES {
        let n = Vec3::new(n[0], n[1], n[2]);
        let facing = n.dot(back);
        if facing <= 1e-3 {
            continue;
        }
        // Two axes square to the normal span the face.
        let u = if n.z.abs() > 0.5 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
        let v = n.cross(u);
        let pts: Vec<egui::Pos2> = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].iter().map(|&(a, b)| screen(n + u * a + v * b)).collect();
        let inside = pointer.is_some_and(|p| {
            let side = |a: egui::Pos2, b: egui::Pos2| (b - a).x * (p - a).y - (b - a).y * (p - a).x;
            let s: Vec<f32> = (0..4).map(|i| side(pts[i], pts[(i + 1) % 4])).collect();
            s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0)
        });
        if inside {
            hit = Some((yaw, pitch));
        }
        let fill = if inside { tk.control_hover } else { tk.control };
        painter.add(egui::Shape::convex_polygon(pts.clone(), fill, egui::Stroke::new(1.0, tk.border)));
        if facing > 0.35 {
            let at = screen(n);
            painter.text(at, egui::Align2::CENTER_CENTER, crate::i18n::t(label), egui::FontId::proportional(10.0), tk.text);
        }
    }
    hit
}

/// Where the navigation cube's centre is in `rect`.
pub(crate) fn cube_center(rect: egui::Rect) -> egui::Pos2 {
    egui::pos2(rect.right() - CUBE_MARGIN - CUBE_HALF * 1.8, rect.top() + CUBE_MARGIN + CUBE_HALF * 1.8)
}
