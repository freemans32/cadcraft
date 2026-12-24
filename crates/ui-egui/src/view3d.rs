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
/// The navigation cube: half its side on screen (points).
const CUBE_HALF: f32 = 22.0;
/// How far from the cube's centre the pointer is on the cube or its compass (points).
pub(crate) const CUBE_REACH: f32 = 68.0;
/// The views from above and from below, X to the right (yaw, pitch).
const TOP: (f64, f64) = (-90.0, 90.0);
const BOTTOM: (f64, f64) = (-90.0, -90.0);
/// The pitch of an isometric view (degrees).
const ISO: f64 = 35.264;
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
    crate::main3d::zoom(app, id, _params);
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
    // An attached drawing reloaded, a layer turned off.
    d.blocks.values().filter(|b| b.xref_path.is_some()).for_each(|b| b.entities.content_token().hash(&mut h));
    d.layers.iter().for_each(|l| (l.visible(), l.color).hash(&mut h));
    objects ^ h.finish()
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let id = egui::Id::unique("perso3d.view3d");
    let state = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<State>>>(id).clone());
    let Ok(mut st) = state.lock() else { return };
    let mut select: Option<cadcraft_doc::Handle> = None;
    let tool = crate::detach::Tool { key: "view3d", title: crate::tl!("3D View").to_string(), size: egui::vec2(800.0, 560.0), raise: false, scroll: false };
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open, |ui| {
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
        let cube = cube(ui, rect, &cam, north_of(doc), resp.hover_pos());
        if let Some((yaw, pitch)) = cube.clicked.or(cube.face.filter(|_| resp.clicked())) {
            let mut c = cam;
            (c.yaw, c.pitch) = (yaw, pitch);
            st.cam = Some(c);
        } else if resp.clicked()
            && let (Some(p), Some(f)) = (resp.interact_pointer_pos().filter(|p| p.distance(cube_center(rect)) >= CUBE_REACH), &st.frame)
        {
            // The frame may be a moving one, at half the size: pick in its pixels.
            let at = (p - rect.min) * (f.width as f32 / rect.width().max(1.0));
            select = f.picked(at.x.max(0.0) as u32, at.y.max(0.0) as u32);
        }
    });
    app.detached = detached;
    drop(st);
    if let Some(h) = select {
        let _ = app.run("select", json!({ "handles": [h.hex()] }));
    }
}

/// The direction of north on the plan: degrees counter-clockwise from the Y axis, 0 where the
/// drawing does not say (north up). `NORTHDIRECTION` is held in radians, as ANGBASE is.
pub(crate) fn north_of(d: &cadcraft_doc::Drawing) -> f64 {
    d.header.f64("NORTHDIRECTION", 0.0).to_degrees()
}

/// The views around the one from `yaw` and `pitch`, each with where its button is (screen
/// directions, y down): the four arrows, then the four corners. A plan leads to its sides and
/// isometric views, a side to its neighbours, the plan and the isometric views beside it, an
/// isometric view to the next ones and the four sides.
fn around(yaw: f64, pitch: f64) -> [((f32, f32), (f64, f64)); 8] {
    let above = pitch >= 0.0;
    let (sides, corners) = if pitch.abs() > 60.0 {
        let y = (yaw / 90.0).round() * 90.0;
        let iso = if above { ISO } else { -ISO };
        // Up, down, right, left; then the near right, near left, far right and far left corners.
        let (up, down) = if above { (y + 180.0, y) } else { (y, y + 180.0) };
        ([(up, 0.0), (down, 0.0), (y + 90.0, 0.0), (y - 90.0, 0.0)], [(y + 45.0, iso), (y - 45.0, iso), (y + 135.0, iso), (y - 135.0, iso)])
    } else if pitch.abs() < 17.0 {
        let y = (yaw / 90.0).round() * 90.0;
        ([TOP, BOTTOM, (y + 90.0, 0.0), (y - 90.0, 0.0)], [(y + 45.0, -ISO), (y - 45.0, -ISO), (y + 45.0, ISO), (y - 45.0, ISO)])
    } else {
        let y = ((yaw - 45.0) / 90.0).round() * 90.0 + 45.0;
        let (up, down, p) = if above { (TOP, (y, -ISO), ISO) } else { ((y, ISO), BOTTOM, -ISO) };
        ([up, down, (y + 90.0, p), (y - 90.0, p)], [(y + 45.0, 0.0), (y - 45.0, 0.0), (y + 135.0, 0.0), (y - 135.0, 0.0)])
    };
    // The near side of the ground is at the bottom of the screen from above, at the top from below.
    let near = if above || pitch.abs() < 17.0 { 1.0 } else { -1.0 };
    let at = [(0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0), (1.0, near), (-1.0, near), (1.0, -near), (-1.0, -near)];
    let views = [sides, corners].concat();
    std::array::from_fn(|i| (at[i], (180.0 - (180.0 - views[i].0).rem_euclid(360.0), views[i].1)))
}

/// The letters of the compass around a view: where each is, as a screen direction (y down), and
/// the view it leads to. A cardinal point is where the ground's directions are seen, and leads to
/// the side that faces it. From the side, those straight ahead or behind are left out, and the
/// top and the bottom have theirs.
fn letters(cam: &Camera, north: f64) -> Vec<(&'static str, egui::Vec2, (f64, f64))> {
    let (back, right, up) = cam.axes();
    let level = back.z.abs() < 0.3;
    let ends = [("T", egui::vec2(0.0, -1.0), TOP), ("B", egui::vec2(0.0, 1.0), BOTTOM)];
    [("N", 90.0), ("E", 0.0), ("S", -90.0), ("W", 180.0)]
        .into_iter()
        .filter_map(|(l, a): (_, f64)| {
            let (s, c) = (a + north).to_radians().sin_cos();
            let v = Vec3::new(c, s, 0.0);
            let on = egui::vec2(v.dot(right) as f32, -v.dot(up) as f32);
            let hidden = level && (on.length() < 0.5 || (on.length() < 0.9 && v.dot(back) < 0.0));
            let yaw = 180.0 - (180.0 - ((a + north) / 90.0).round() * 90.0).rem_euclid(360.0);
            (!hidden).then(|| (l, on.normalized(), (yaw, 0.0)))
        })
        .chain(ends.into_iter().filter(|_| level))
        .collect()
}

/// The point of the compass the direction at `deg` (counter-clockwise from X) is nearest to.
fn bearing(deg: f64, north: f64) -> &'static str {
    let i = ((90.0 + north - deg) / 45.0).round().rem_euclid(8.0) as usize;
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"].get(i).copied().unwrap_or("N")
}

/// What the pointer does on the cube: the view of the face under it, and the view chosen by a
/// click on the compass around it.
#[derive(Default)]
pub(crate) struct CubeHit {
    pub face: Option<(f64, f64)>,
    pub clicked: Option<(f64, f64)>,
}

/// Draws the navigation cube in the view's top right corner, turned as the camera looks, in the
/// compass the plan view has: a ring with the cardinal points (`north`: see [`north_of`]), an
/// arrow on each side and a chip at each corner ([`around`]), and the home button.
pub(crate) fn cube(ui: &egui::Ui, rect: egui::Rect, cam: &Camera, north: f64, pointer: Option<egui::Pos2>) -> CubeHit {
    let tk = Tokens::get();
    let (back, right, up) = cam.axes();
    let place = crate::viewcube::Layout::new(rect);
    let center = place.center;
    let screen = |p: Vec3| center + egui::vec2(p.dot(right) as f32, -p.dot(up) as f32) * CUBE_HALF;
    let painter = ui.painter_at(rect);
    let mut hit = CubeHit::default();
    // The canvas colour under it, for its letters to read over a light sky or model.
    painter.circle_filled(center, place.ring + 13.0, tk.canvas.gamma_multiply(0.7));
    painter.circle_stroke(center, place.ring, egui::Stroke::new(9.0, tk.control));
    painter.circle_stroke(center, place.ring + 4.5, egui::Stroke::new(1.0, tk.border));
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
            hit.face = Some((yaw, pitch));
        }
        let fill = if inside { tk.control_hover } else { tk.control };
        painter.add(egui::Shape::convex_polygon(pts.clone(), fill, egui::Stroke::new(1.0, tk.border)));
        if facing > 0.35 {
            let at = screen(n);
            // A face seen at an angle is narrower.
            let size = if facing > 0.9 { 10.0 } else { 8.5 };
            let (label, font) = (crate::i18n::t(label), egui::FontId::proportional(size));
            if n.z.abs() > 0.5 {
                painter.text(at, egui::Align2::CENTER_CENTER, label, font, tk.text);
            } else {
                // A side also says which way it faces.
                painter.text(at, egui::Align2::CENTER_BOTTOM, label, font.clone(), tk.text);
                painter.text(at, egui::Align2::CENTER_TOP, crate::i18n::t(bearing(yaw, north)), font, tk.text);
            }
        }
    }
    let button = |r: egui::Rect, id: &str, name: &str| {
        let resp = ui.interact(r, ui.scope_id().with(("perso3d.cube", id)), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(name)));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::t(name))
    };
    for (i, ((dx, dy), view)) in around(cam.yaw, cam.pitch).into_iter().enumerate() {
        let d = egui::vec2(dx, dy);
        let pts = if i < 4 {
            let side = egui::vec2(-dy, dx) * 8.0;
            vec![center + d * 51.0, center + d * 41.0 + side, center + d * 41.0 - side]
        } else {
            let (at, r) = (center + d * 31.0, 4.5);
            vec![at + egui::vec2(-r, -r), at + egui::vec2(r, -r), at + egui::vec2(r, r), at + egui::vec2(-r, r)]
        };
        let resp = button(egui::Rect::from_points(&pts).expand(3.0), &i.to_string(), crate::main3d::view_name(view.0, view.1));
        let fill = if resp.hovered() || resp.has_focus() { tk.accent } else { tk.control };
        painter.add(egui::Shape::convex_polygon(pts, fill, egui::Stroke::new(1.0, tk.border)));
        if resp.clicked() {
            hit.clicked = Some(view);
        }
    }
    for (l, d, view) in letters(cam, north) {
        let at = center + d * (place.ring + 1.0);
        let resp = button(egui::Rect::from_center_size(at, egui::vec2(18.0, 18.0)), l, crate::main3d::view_name(view.0, view.1));
        let ink = if resp.hovered() || resp.has_focus() { tk.accent } else { tk.canvas_ink };
        painter.text(at, egui::Align2::CENTER_CENTER, crate::i18n::t(l), egui::FontId::proportional(17.0), ink);
        if resp.clicked() {
            hit.clicked = Some(view);
        }
    }
    let home = button(place.home, "home", "Home");
    crate::viewcube::paint_home(&painter, place.home, home.hovered() || home.has_focus());
    if home.clicked() {
        hit.clicked = Some((-45.0, ISO));
    }
    hit
}

/// Where the navigation cube's centre is in `rect`.
pub(crate) fn cube_center(rect: egui::Rect) -> egui::Pos2 {
    crate::viewcube::Layout::new(rect).center
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each button leads to the view seen from the side it is drawn on: turning there brings the
    /// ground (or the top) on that side of the screen towards the eye.
    #[test]
    fn a_button_around_the_cube_turns_towards_its_side() {
        for (yaw, pitch) in
            [(-90.0, 90.0), (-90.0, -90.0), (-90.0, 0.0), (180.0, 0.0), (0.0, 0.0), (-45.0, ISO), (135.0, ISO), (-45.0, -ISO), (20.0, 30.0)]
        {
            let (_, right, up) = Camera { yaw, pitch, ..Camera::default() }.axes();
            for ((dx, dy), (y, p)) in around(yaw, pitch) {
                assert!(y > -180.0 && y <= 180.0);
                let (eye, ..) = Camera { yaw: y, pitch: p, ..Camera::default() }.axes();
                let on = (eye.dot(right), -eye.dot(up));
                assert!(on.0 * f64::from(dx) + on.1 * f64::from(dy) > 0.3, "from {yaw} {pitch}, button {dx} {dy}: {y} {p}");
                if dx != 0.0 {
                    assert!(on.0 * f64::from(dx) > 0.0, "from {yaw} {pitch}, button {dx} {dy}: {y} {p}");
                }
            }
        }
    }

    /// The letters turn with the view and with the drawing's north.
    #[test]
    fn the_compass_follows_the_view_and_the_north() {
        let at = |yaw, pitch, north, l: &str| letters(&Camera { yaw, pitch, ..Camera::default() }, north).into_iter().find(|x| x.0 == l).map(|x| x.1);
        assert!(at(-90.0, 90.0, 0.0, "N").unwrap().y < -0.9, "north up in plan");
        assert!(at(-90.0, 90.0, 180.0, "S").unwrap().y < -0.9, "a plan with south up");
        // From the south: west on the left, east on the right, nothing ahead or behind.
        assert!(at(-90.0, 0.0, 0.0, "W").unwrap().x < -0.9 && at(-90.0, 0.0, 0.0, "E").unwrap().x > 0.9);
        assert!(at(-90.0, 0.0, 0.0, "N").is_none() && at(-90.0, 0.0, 0.0, "S").is_none());
        assert!(at(-90.0, 0.0, 180.0, "W").unwrap().x > 0.9);
        // The top and the bottom have their letters from the side only.
        assert!(at(0.0, 0.0, 0.0, "T").unwrap().y < -0.9 && at(0.0, 0.0, 0.0, "B").unwrap().y > 0.9);
        assert!(at(-45.0, ISO, 0.0, "T").is_none() && at(-90.0, 90.0, 0.0, "B").is_none());
        assert_eq!((bearing(-90.0, 0.0), bearing(-90.0, 180.0), bearing(0.0, 45.0)), ("S", "N", "SE"));
    }
}
