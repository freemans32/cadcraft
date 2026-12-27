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
use crate::glide::Way;
use crate::theme::Tokens;

/// Degrees turned per point dragged.
pub(crate) const ORBIT_DEG_PER_POINT: f64 = 0.4;
/// The navigation cube: half its side on screen (points).
const CUBE_HALF: f32 = 29.0;
/// How much of a side, from its middle, the cube's edges and corners leave to its faces.
const BEVEL: f64 = 0.3;
/// Where the curved arrows are, from the cube's centre (points), and how far one turns the view (degrees).
const TURN_RADIUS: f32 = 77.0;
pub(crate) const TURN_DEG: f64 = 45.0;
/// How far from the cube's centre the pointer is on the cube or its compass (points).
pub(crate) const CUBE_REACH: f32 = 72.0;
/// The views from above and from below, X to the right (yaw, pitch).
const TOP: (f64, f64) = (-90.0, 90.0);
const BOTTOM: (f64, f64) = (-90.0, -90.0);
/// The pitch of an isometric view (degrees).
const ISO: f64 = 35.264;
#[derive(Default)]
struct State {
    /// What the scene was built from: see [`fingerprint`].
    stamp: Option<u64>,
    scene: Arc<Scene>,
    cam: Option<Camera>,
    /// The way to `cam` from the view shown before.
    glide: Option<(Camera, Way)>,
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

/// Changes whenever an object of the model is added, removed or changed. Not by the objects' addresses: a command of
/// several steps changes one in place the second time.
pub(crate) fn fingerprint(d: &cadcraft_doc::Drawing) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let objects = d.model.content_token();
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
        if let (Some(c), Some(_)) = (st.cam, view) {
            st.glide = Some((c, Way::default()));
        }
        if st.cam.is_none() || view.is_some() {
            let (yaw, pitch) = view.unwrap_or((-45.0, 35.264));
            st.cam = Some(Camera::fit(&st.scene, yaw, pitch, size[0], size[1]));
        }
        let Some(mut goal) = st.cam else { return };
        goal.fov = if st.perspective { PERSPECTIVE_FOV } else { 0.0 };
        let mut cam = glide_to(&mut st.glide, &goal, ui).unwrap_or(goal);
        let before = cam;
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
        // Moved by hand on its way: it stays with the hand.
        if cam != before {
            st.glide = None;
        }
        st.cam = Some(if st.glide.is_some() { goal } else { cam });
        // While the view moves, a quarter of the pixels: four times faster, sharp again when it stops.
        let moving = st.glide.is_some() || resp.dragged() || (resp.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0));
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
        if let Some((yaw, pitch)) = cube(ui, rect, (&cam, &goal), north_of(doc)) {
            st.cam = Some(Camera { yaw, pitch, ..goal });
            st.glide = Some((cam, Way::default()));
            ctx.request_repaint();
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

/// The camera shown on the way to `goal`, and the next frame asked for; `None` once there, or where animations are off.
pub(crate) fn glide_to(glide: &mut Option<(Camera, Way)>, goal: &Camera, ui: &egui::Ui) -> Option<Camera> {
    let (from, way) = glide.as_mut()?;
    let on = way.at(ui.input(|i| i.time)).filter(|_| ui.style().animation_time > 0.0);
    let shown = on.map(|k| crate::glide::camera(from, goal, k));
    match shown {
        Some(_) => ui.ctx().request_repaint(),
        None => *glide = None,
    }
    shown
}

/// The direction of north on the plan: degrees counter-clockwise from the Y axis, 0 where the
/// drawing does not say (north up). `NORTHDIRECTION` is held in radians, as ANGBASE is.
pub(crate) fn north_of(d: &cadcraft_doc::Drawing) -> f64 {
    d.header.f64("NORTHDIRECTION", 0.0).to_degrees()
}

/// The views the four arrows around the cube lead to from `yaw` and `pitch`, each with where its arrow is (screen directions, y down). A
/// plan leads to its sides, a side to its neighbours and the plan, a view between them to the next ones, the plan and below.
fn around(yaw: f64, pitch: f64) -> [((f32, f32), (f64, f64)); 4] {
    let above = pitch >= 0.0;
    // To the nearest of the cube's own directions.
    let near = |step: f64| (yaw / step).round() * step;
    let [up, down, right, left] = if pitch.abs() > 60.0 {
        let y = near(90.0);
        let (up, down) = if above { (y + 180.0, y) } else { (y, y + 180.0) };
        [(up, 0.0), (down, 0.0), (y + 90.0, 0.0), (y - 90.0, 0.0)]
    } else if pitch.abs() < 17.0 {
        let y = near(90.0);
        [TOP, BOTTOM, (y + 90.0, 0.0), (y - 90.0, 0.0)]
    } else {
        let y = near(45.0);
        [if above { TOP } else { (y, -pitch) }, if above { (y, -pitch) } else { BOTTOM }, (y + 90.0, pitch), (y - 90.0, pitch)]
    };
    [((0.0, -1.0), up), ((0.0, 1.0), down), ((1.0, 0.0), right), ((-1.0, 0.0), left)].map(|(at, (y, p))| (at, (turned(y), p)))
}

/// A yaw within ]-180, 180].
fn turned(yaw: f64) -> f64 {
    180.0 - (180.0 - yaw).rem_euclid(360.0)
}

/// A face of the navigation cube, or one of the bevels along its edges and at its corners: the way it looks out, and its corners.
struct Facet {
    out: Vec3,
    corners: Vec<Vec3>,
}

impl Facet {
    /// The view that looks at it (yaw, pitch): at 45° down on a side from the bevel above it, isometric from a corner.
    fn view(&self) -> (f64, f64) {
        let v = self.out;
        match (v.x == 0.0 && v.y == 0.0, v.z > 0.0) {
            (true, true) => TOP,
            (true, false) => BOTTOM,
            _ => (v.y.atan2(v.x).to_degrees(), v.z.atan2(v.x.hypot(v.y)).to_degrees()),
        }
    }

    /// The side of the cube it is, `None` for a bevel.
    fn label(&self) -> Option<&'static str> {
        (self.out.x.abs() + self.out.y.abs() + self.out.z.abs() == 1.0).then(|| crate::main3d::view_name(self.view().0, self.view().1))
    }
}

/// The 6 faces, 12 edges and 8 corners of the cube.
fn facets() -> Vec<Facet> {
    let (p, q) = (1.0 - BEVEL, 1.0 - 2.0 * BEVEL);
    let signs = || (0..8).map(|i| [0, 1, 2].map(|b| if i >> b & 1 == 0 { 1.0 } else { -1.0 }));
    let points: Vec<Vec3> = [[1.0, p, q], [1.0, q, p], [p, 1.0, q], [q, 1.0, p], [p, q, 1.0], [q, p, 1.0]]
        .into_iter()
        .flat_map(|v| signs().map(move |s| Vec3::new(v[0] * s[0], v[1] * s[1], v[2] * s[2])))
        .collect();
    let steps = || [-1.0, 0.0, 1.0].into_iter();
    steps()
        .flat_map(|x| steps().flat_map(move |y| steps().map(move |z| Vec3::new(x, y, z))))
        .filter(|v| v.dot(*v) > 0.0)
        .map(|out| {
            let far = points.iter().map(|v| v.dot(out)).fold(f64::MIN, f64::max);
            let mut corners: Vec<Vec3> = points.iter().copied().filter(|v| v.dot(out) > far - 1e-9).collect();
            // In order around the way it looks.
            let u = if out.x == 0.0 && out.y == 0.0 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(-out.y, out.x, 0.0) };
            let v = out.cross(u);
            let turn = |c: &Vec3| (c.dot(v) / v.dot(v).sqrt()).atan2(c.dot(u) / u.dot(u).sqrt());
            corners.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
            Facet { out, corners }
        })
        .collect()
}

/// A button of the cube: focusable, with its name. `sense` also takes the drags where the canvas under it must not get them.
fn button(ui: &egui::Ui, r: egui::Rect, id: &str, name: &str, sense: egui::Sense) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("perso3d.cube", id)), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(name)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Whether `p` is inside the convex outline `pts`.
fn within(pts: &[egui::Pos2], p: egui::Pos2) -> bool {
    let side = |(a, b): (&egui::Pos2, &egui::Pos2)| (*b - *a).x * (p - *a).y - (*b - *a).y * (p - *a).x;
    let s: Vec<f32> = pts.iter().zip(pts.iter().cycle().skip(1)).map(side).collect();
    s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0)
}

/// Draws the cube itself at `center`, turned as the camera looks (and on its way to `goal`: the arrows lead on from there), with the four arrows around it and the two curved ones above. Returns
/// the view chosen by a click.
pub(crate) fn solid(ui: &egui::Ui, center: egui::Pos2, (cam, goal): (&Camera, &Camera), north: f64, sense: egui::Sense) -> Option<(f64, f64)> {
    let tk = Tokens::get();
    let painter = ui.painter();
    let (back, right, up) = cam.axes();
    let screen = |p: Vec3| center + egui::vec2(p.dot(right) as f32, -p.dot(up) as f32) * CUBE_HALF;
    let mut clicked = None;
    let seen: Vec<(Facet, Vec<egui::Pos2>, egui::Response)> = facets()
        .into_iter()
        .filter(|f| f.out.dot(back) > 0.05)
        .map(|f| {
            let pts: Vec<egui::Pos2> = f.corners.iter().map(|c| screen(*c)).collect();
            let (yaw, pitch) = f.view();
            let id = format!("{:?}", (f.out.x as i8, f.out.y as i8, f.out.z as i8));
            let resp = button(ui, egui::Rect::from_points(&pts), &id, crate::main3d::view_name(yaw, pitch), sense);
            (f, pts, resp)
        })
        .collect();
    // The boxes around the bevels overlap: the pointer is on the one whose outline it is in.
    let pointer = seen.iter().find_map(|s| s.2.hover_pos());
    let under = pointer.and_then(|p| seen.iter().position(|s| within(&s.1, p)));
    for (i, (f, pts, resp)) in seen.iter().enumerate() {
        let hot = under == Some(i) || resp.has_focus();
        let fill = match (hot, f.label().is_some()) {
            (true, _) => tk.accent,
            (false, true) => tk.control,
            (false, false) => tk.control.lerp_to_gamma(tk.text, 0.3),
        };
        painter.add(egui::Shape::convex_polygon(pts.clone(), fill, egui::Stroke::new(1.0, tk.border)));
        if let Some(label) = f.label().filter(|_| f.out.dot(back) > 0.35) {
            let at = screen(f.out);
            // A face seen at an angle is narrower.
            let size = if f.out.dot(back) > 0.9 { 10.5 } else { 8.5 };
            let (label, font) = (crate::i18n::t(label), egui::FontId::proportional(size));
            if f.out.z != 0.0 {
                painter.text(at, egui::Align2::CENTER_CENTER, label, font, tk.text);
            } else {
                // A side also says which way it faces.
                painter.text(at, egui::Align2::CENTER_BOTTOM, label, font.clone(), tk.text);
                painter.text(at, egui::Align2::CENTER_TOP, crate::i18n::t(bearing(f.view().0, north)), font, tk.text);
            }
        }
        if resp.clicked() {
            // By the keyboard it is the one with the focus.
            let at = if resp.clicked_by(egui::PointerButton::Primary) && pointer.is_some() { under } else { Some(i) };
            clicked = at.and_then(|i| seen.get(i)).map(|s| s.0.view());
        }
    }
    if let Some(s) = under.and_then(|i| seen.get(i)) {
        let (yaw, pitch) = s.0.view();
        if let Some(r) = seen.iter().find(|s| s.2.hovered()) {
            r.2.clone().on_hover_text(crate::i18n::t(crate::main3d::view_name(yaw, pitch)));
        }
    }
    let ink = |r: &egui::Response| if r.hovered() || r.has_focus() { tk.accent } else { tk.control.lerp_to_gamma(tk.text, 0.5) };
    for (i, ((dx, dy), view)) in around(goal.yaw, goal.pitch).into_iter().enumerate() {
        let (d, side) = (egui::vec2(dx, dy), egui::vec2(-dy, dx) * 8.0);
        let pts = vec![center + d * 51.0, center + d * 41.0 + side, center + d * 41.0 - side];
        let name = crate::main3d::view_name(view.0, view.1);
        let resp = button(ui, egui::Rect::from_points(&pts).expand(3.0), &i.to_string(), name, sense).on_hover_text(crate::i18n::t(name));
        painter.add(egui::Shape::convex_polygon(pts, ink(&resp), egui::Stroke::new(1.0, tk.border)));
        if resp.clicked() {
            clicked = Some(view);
        }
    }
    for (way, name) in [(1.0_f32, "Turn the view counterclockwise"), (-1.0, "Turn the view clockwise")] {
        // From near the top of the ring down to its side, the head at the end.
        let at = |deg: f32, r: f32| center + egui::vec2(-way * deg.to_radians().sin(), -deg.to_radians().cos()) * r;
        let (tail, neck, tip) = (9.0, 25.0, 34.0);
        let body: Vec<egui::Pos2> = (0..=8).map(|i| at(tail + (neck - tail) * i as f32 / 8.0, TURN_RADIUS)).collect();
        let head = vec![at(tip, TURN_RADIUS), at(neck, TURN_RADIUS + 7.0), at(neck, TURN_RADIUS - 7.0)];
        let all: Vec<egui::Pos2> = body.iter().chain(&head).copied().collect();
        let resp = button(ui, egui::Rect::from_points(&all).expand(3.0), name, name, sense).on_hover_text(crate::i18n::t(name));
        painter.add(egui::Shape::line(body.clone(), egui::Stroke::new(7.0, tk.border)));
        painter.add(egui::Shape::line(body, egui::Stroke::new(5.0, ink(&resp))));
        painter.add(egui::Shape::convex_polygon(head, ink(&resp), egui::Stroke::new(1.0, tk.border)));
        if resp.clicked() {
            // What is drawn follows the arrow: the eye goes round the other way, from above.
            let way = if goal.pitch < 0.0 { way } else { -way };
            clicked = Some((turned(goal.yaw + f64::from(way) * TURN_DEG), goal.pitch));
        }
    }
    clicked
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

/// Draws the navigation cube ([`solid`]) in the view's top right corner, in the compass the plan view has: a ring with the cardinal points
/// (`north`: see [`north_of`]) and the home button. Returns the view chosen by a click.
pub(crate) fn cube(ui: &egui::Ui, rect: egui::Rect, (cam, goal): (&Camera, &Camera), north: f64) -> Option<(f64, f64)> {
    let tk = Tokens::get();
    let place = crate::viewcube::Layout::new(rect);
    let center = place.center;
    let painter = ui.painter_at(rect);
    // The canvas colour under it, for its letters to read over a light sky or model.
    painter.circle_filled(center, place.ring + 13.0, tk.canvas.gamma_multiply(0.7));
    painter.circle_stroke(center, place.ring, egui::Stroke::new(9.0, tk.control));
    painter.circle_stroke(center, place.ring + 4.5, egui::Stroke::new(1.0, tk.border));
    let mut clicked = solid(ui, center, (cam, goal), north, egui::Sense::click());
    for (l, d, view) in letters(cam, north) {
        let at = center + d * (place.ring + 1.0);
        let name = crate::main3d::view_name(view.0, view.1);
        let resp = button(ui, egui::Rect::from_center_size(at, egui::vec2(18.0, 18.0)), l, name, egui::Sense::click()).on_hover_text(crate::i18n::t(name));
        let ink = if resp.hovered() || resp.has_focus() { tk.accent } else { tk.canvas_ink };
        painter.text(at, egui::Align2::CENTER_CENTER, crate::i18n::t(l), egui::FontId::proportional(17.0), ink);
        if resp.clicked() {
            clicked = Some(view);
        }
    }
    let home = button(ui, place.home, "home", "Home", egui::Sense::click()).on_hover_text(crate::i18n::t("Home"));
    crate::viewcube::paint_home(&painter, place.home, home.hovered() || home.has_focus());
    if home.clicked() {
        clicked = Some((-45.0, ISO));
    }
    clicked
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

    /// Every facet looks out the way its view looks in, and a plan shows the bevels of its four sides, each leading to a view that looks
    /// down on that side squarely.
    #[test]
    fn each_facet_of_the_cube_leads_to_the_view_that_faces_it() {
        let all = facets();
        assert_eq!(all.len(), 26);
        for f in &all {
            let (yaw, pitch) = f.view();
            let (eye, ..) = Camera { yaw, pitch, ..Camera::default() }.axes();
            assert!(eye.dot(f.out) > 0.999 * f.out.dot(f.out).sqrt(), "{yaw} {pitch}");
            let size = f.corners.iter().fold(Vec3::new(0.0, 0.0, 0.0), |a, c| a + *c);
            assert!(f.corners.len() >= 4 && size.dot(f.out) > 0.0);
        }
        let (above, ..) = Camera { yaw: TOP.0, pitch: TOP.1, ..Camera::default() }.axes();
        let squarely = all.iter().filter(|f| f.out.dot(above) > 0.05).map(Facet::view).filter(|(y, p)| *p < 80.0 && (y / 90.0).fract() == 0.0);
        assert_eq!(squarely.count(), 4);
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

#[cfg(test)]
mod fingerprint_tests {
    use cadcraft_doc::{Common, Drawing, DuctParams, HvacUnits, Space};
    use cadcraft_geom::Vec2;

    /// DUCTCROSS asks in steps: the second changes a duct in place, at the same address.
    #[test]
    fn a_change_made_in_place_is_seen() {
        let mut d = Drawing::new_metric();
        let u = HvacUnits::of(&d);
        let mut duct = |a: Vec2, b: Vec2| d.add_duct(&Space::Model, Common::default(), DuctParams::of_size(200.0, None, u).unwrap(), a, b).unwrap();
        let (under, over) = (duct(Vec2::ZERO, Vec2::new(4000.0, 0.0)), duct(Vec2::new(2000.0, -2000.0), Vec2::new(2000.0, 2000.0)));
        d.pass_duct_under(under, over, 30.0).unwrap();
        let before = super::fingerprint(&d);
        d.jog_duct_around(over, under, false, None, 30.0).unwrap();
        assert_ne!(before, super::fingerprint(&d));
    }
}
