//! perso-3d (FORK-3D.md): the drawing area in 3D. The cube in the top right corner turns the view:
//! in the plan view, its side arrows and corners look at the drawing from that side, and dragging
//! it orbits; in 3D, a click on one of its faces looks from that side, the Top face goes back to
//! the plan view where drawing works as before. In 3D: middle drag pans, Shift + middle drag or a
//! drag on the cube orbits, the wheel zooms about the pointer. A click selects the object under
//! the pointer; at a prompt it gives that object, or the point where the pointer meets the work
//! plane: the current UCS's XY plane, the ground until "Draw on a Face" puts it on the face clicked
//! next (and looks at it). Drawing commands draw in that plane ([`cadcraft_engine::cmd::workplane`]);
//! "Ground" puts it back. The command line works as in the plan view.

use std::sync::{Arc, LazyLock, Mutex};

use cadcraft_3d_render::{Camera, Frame, PERSPECTIVE_FOV, Scene, Style, render_styled};
use cadcraft_color::Rgb;
use cadcraft_engine::cmd::workplane::draws_on_plane;
use cadcraft_engine::prompt::Input;
use cadcraft_geom::{Vec2, Vec3};
use egui::{Pos2, Rect, Sense, pos2, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;
use crate::view3d::{ORBIT_DEG_PER_POINT, cube, cube_center, fingerprint};

/// The south-east isometric view.
const HOME: (f64, f64) = (-45.0, 35.264);
/// How far from the cube's centre a press belongs to the cube (points).
const CUBE_REACH: f32 = 50.0;

#[derive(Default)]
struct Main {
    /// Whether the drawing area shows the 3D view.
    on: bool,
    cam: Option<Camera>,
    /// A view to fit once the drawing area's size is known (yaw, pitch).
    refit: Option<(f64, f64)>,
    stamp: Option<u64>,
    scene: Arc<Scene>,
    style: Style,
    perspective: bool,
    /// What the texture was drawn from: camera, size, drawing, style, selection.
    drawn: Option<(Camera, [u32; 2], u64, Style, u64)>,
    tex: Option<egui::TextureHandle>,
    frame: Option<Frame>,
    /// The current drag began on the cube: it orbits.
    cube_drag: bool,
    /// The next click picks the face the work plane goes to.
    face_mode: bool,
}

// ponytail: one 3D view for the whole program (it has one drawing area); per-window state if
// several windows ever share a process.
static MAIN: LazyLock<Mutex<Main>> = LazyLock::new(Mutex::default);

/// `ui.view3d.look`: `{"plan": true}` back to the plan view, `{"home": true}` the south-east
/// isometric view, or `{"yaw", "pitch"}` (degrees) a view from that side.
pub fn look(app: &mut CadApp, params: &Value) -> Result<Value, String> {
    let Ok(mut m) = MAIN.lock() else { return Err("The 3D view is not available.".into()) };
    if params.get("plan").and_then(Value::as_bool) == Some(true) {
        m.on = false;
        drop(m);
        // The plan view draws on the ground.
        app.session.plane_draw = false;
        let u = app.session.ucs();
        if !(u.is_planar() && u.origin.z.abs() <= 1e-9) {
            app.run("ucs.world", json!({}))?;
        }
        return app.run("zoom.extents", json!({})).map(|_| json!({"view": "plan"}));
    }
    let (yaw, pitch) = if params.get("home").and_then(Value::as_bool) == Some(true) {
        HOME
    } else {
        let num = |k: &str| params.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        match (num("yaw"), num("pitch")) {
            (Some(y), Some(p)) if (-90.0..=90.0).contains(&p) => (y, p),
            _ => return Err("ui.view3d.look needs plan, home, or yaw and pitch (pitch from -90 to 90 degrees).".into()),
        }
    };
    m.on = true;
    m.refit = Some((yaw, pitch));
    app.session.plane_draw = true;
    Ok(json!({"view": "3d", "yaw": yaw, "pitch": pitch}))
}

/// Over CADCraft's own cube in the plan view, centred at `c`: an arrow on each side and a chip at
/// each corner, each looking at the drawing from there in 3D.
pub fn plan_arrows(app: &mut CadApp, ui: &mut egui::Ui, c: Pos2) {
    let tk = Tokens::get();
    let arrow = |dir: egui::Vec2| {
        let (tip, side) = (c + dir * 40.0, vec2(-dir.y, dir.x) * 8.0);
        vec![tip, c + dir * 30.0 + side, c + dir * 30.0 - side]
    };
    let chip = |dx: f32, dy: f32| {
        let at = c + vec2(dx, dy) * 29.0;
        vec![at + vec2(-4.5, -4.5), at + vec2(4.5, -4.5), at + vec2(4.5, 4.5), at + vec2(-4.5, 4.5)]
    };
    let targets: [(Vec<Pos2>, &str, (f64, f64)); 8] = [
        (arrow(vec2(0.0, 1.0)), "Front", (-90.0, 0.0)),
        (arrow(vec2(0.0, -1.0)), "Back", (90.0, 0.0)),
        (arrow(vec2(1.0, 0.0)), "Right", (0.0, 0.0)),
        (arrow(vec2(-1.0, 0.0)), "Left", (180.0, 0.0)),
        (chip(1.0, 1.0), "SE Isometric", HOME),
        (chip(-1.0, 1.0), "SW Isometric", (-135.0, 35.264)),
        (chip(1.0, -1.0), "NE Isometric", (45.0, 35.264)),
        (chip(-1.0, -1.0), "NW Isometric", (135.0, 35.264)),
    ];
    let p = ui.painter();
    let mut look = None;
    for (pts, label, (yaw, pitch)) in &targets {
        let r = Rect::from_points(pts).expand(3.0);
        let resp = ui.interact(r, ui.scope_id().with(("perso3d.plan", *label)), Sense::click_and_drag());
        let fill = if resp.hovered() { tk.accent } else { tk.control };
        p.add(egui::Shape::convex_polygon(pts.clone(), fill, egui::Stroke::new(1.0, tk.border)));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::t(label));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(label)));
        if resp.clicked() {
            look = Some(json!({"yaw": yaw, "pitch": pitch}));
        }
    }
    if let Some(params) = look
        && let Err(e) = app.run("ui.view3d.look", params)
    {
        app.session.echo(e);
    }
}

/// Paints the drawing area in 3D and handles its pointer, when the 3D view is on; `false` lets
/// the plan view draw.
pub fn show(app: &mut CadApp, ui: &mut egui::Ui, rect: Rect, full: Rect, resp: &egui::Response) -> bool {
    let Ok(mut m) = MAIN.lock() else { return false };
    // A layout shows its sheet: the 3D view is the model's.
    if !m.on || app.session.space() != cadcraft_doc::Space::Model {
        return false;
    }
    let Ok(doc) = app.session.doc() else {
        m.on = false;
        return false;
    };
    let stamp = fingerprint(doc);
    if m.stamp != Some(stamp) {
        m.scene = Arc::new(Scene::of_model(doc));
        m.stamp = Some(stamp);
    }
    let ctx = ui.ctx().clone();
    let ppp = f64::from(ctx.pixels_per_point());
    let size = [(f64::from(rect.width()) * ppp).round().max(1.0) as u32, (f64::from(rect.height()) * ppp).round().max(1.0) as u32];
    if let Some((yaw, pitch)) = m.refit.take().or_else(|| m.cam.is_none().then_some(HOME)) {
        m.cam = Some(Camera::fit(&m.scene, yaw, pitch, size[0], size[1]));
    }
    let Some(mut cam) = m.cam else { return false };
    cam.fov = if m.perspective { PERSPECTIVE_FOV } else { 0.0 };

    let (hover, scroll, shift) = navigate(&mut m, &mut cam, ui, rect, resp, ppp);
    m.cam = Some(cam);

    // ---------- picture ----------
    let moving = resp.dragged() || (hover.is_some() && scroll != 0.0);
    let shown_size = if moving { [size[0].div_ceil(2), size[1].div_ceil(2)] } else { size };
    let shown = if moving { Camera { scale: cam.scale / 2.0, ..cam } } else { cam };
    let sel = app.session.selection();
    let sel_key = sel.iter().fold(sel.len() as u64, |h, s| h.rotate_left(7) ^ s.0);
    let key = (cam, shown_size, stamp, m.style, sel_key);
    if m.drawn != Some(key) {
        let tk = Tokens::get();
        let bg = tk.canvas;
        let mut f = render_styled(&m.scene, &shown, shown_size[0], shown_size[1], Rgb(bg.r(), bg.g(), bg.b()), m.style);
        // The selection shows in the selection colour, half and half with the shading.
        highlight(&mut f, &sel, tk.selection);
        let img = egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba);
        match &mut m.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => m.tex = Some(ctx.load_texture("perso3d.main", img, egui::TextureOptions::LINEAR)),
        }
        m.frame = Some(f);
        m.drawn = Some(key);
    }
    let painter = ui.painter_at(rect);
    if let Some(t) = &m.tex {
        painter.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
    let u = app.session.ucs();
    let ground = u.is_planar() && u.origin.z.abs() <= 1e-9;
    if !ground {
        plane_axes(ui, &Shown { rect, cam, size, ppp }, &u);
    }
    let face = cube(ui, rect, &cam, hover);

    let to_ground = style_bar(&mut m, ui, rect, ground);
    let running = app.session.running.as_ref().map(|r| r.id.clone()).unwrap_or_default();
    // A point of the work plane, as the running command takes it.
    let local = !u.is_planar() && draws_on_plane(&app.session, &running);
    let cmd_point = |p: Vec3| {
        if local {
            let l = u.to_ucs3(p);
            Vec2::new(l.x, l.y)
        } else {
            p.xy()
        }
    };
    let osmode = app.session.drafting_settings().osmode;
    let shown = Shown { rect, cam, size, ppp };
    // At a point prompt: the snapped point near the pointer (brought onto the work plane), else
    // where the pointer meets the plane; and the snapped point itself.
    let plane_point = |x: f64, y: f64| -> Option<(Vec2, Option<Vec3>)> {
        if let Some(w) = snap3(&m.scene, &shown, rect.min + vec2((x / ppp) as f32, (y / ppp) as f32), osmode) {
            return Some((cmd_point(w), Some(w)));
        }
        Some((cmd_point(cam.on_plane_through(x, y, size[0], size[1], u.origin, u.z())?), None))
    };
    // Direct distance entry aims at the pointer.
    if let Some(at) = hover
        && let Some(p) = plane_point(f64::from(at.x - rect.min.x) * ppp, f64::from(at.y - rect.min.y) * ppp)
    {
        let (p, snapped) = p;
        app.session.cursor = p;
        if app.session.prompting() {
            pointer_aids(app, ui, &shown, &u, local, (p, snapped));
        }
    }

    // ---------- clicks ----------
    let mut look: Option<Value> = None;
    let mut input: Option<Input> = None;
    let mut pick: Option<cadcraft_doc::Handle> = None;
    let mut plane: Option<Value> = to_ground.then(|| json!({"option": "world"}));
    if resp.clicked()
        && let Some(at) = resp.interact_pointer_pos().filter(|p| rect.contains(*p))
    {
        if let Some((yaw, pitch)) = face {
            // The Top face is the plan view, where drawing works.
            look = Some(if pitch > 89.0 { json!({"plan": true}) } else { json!({"yaw": yaw, "pitch": pitch}) });
        } else if at.distance(cube_center(rect)) >= CUBE_REACH && m.face_mode {
            let (x, y) = (f64::from(at.x - rect.min.x) * ppp, f64::from(at.y - rect.min.y) * ppp);
            m.face_mode = false;
            match face_plane(&m.scene, &cam, x, y, size) {
                Some((params, view)) => (plane, look) = (Some(params), Some(view)),
                None => app.session.echo(crate::tl!("No face under the pointer.").to_string()),
            }
        } else if at.distance(cube_center(rect)) >= CUBE_REACH {
            let (x, y) = (f64::from(at.x - rect.min.x) * ppp, f64::from(at.y - rect.min.y) * ppp);
            let under = m.frame.as_ref().and_then(|f| {
                let k = f64::from(f.width) / f64::from(size[0]);
                f.picked((x * k) as u32, (y * k) as u32)
            });
            if app.session.prompting() {
                input = match under {
                    Some(h) if app.session.picking_objects() => Some(Input::Pick(vec![h])),
                    _ => plane_point(x, y).map(|(p, _)| Input::Point(p)),
                };
            } else {
                pick = under;
            }
        }
    } else if resp.secondary_clicked() && app.session.prompting() {
        input = Some(Input::Enter);
    }
    drop(m);
    if let Some(params) = plane
        && let Err(e) = app.run("ucs", params)
    {
        app.session.echo(e);
    }
    if let Some(params) = look
        && let Err(e) = app.run("ui.view3d.look", params)
    {
        app.session.echo(e);
    }
    if let Some(i) = input
        && let Err(e) = app.session.input(i)
    {
        app.session.echo(e.to_string());
    }
    if let Some(h) = pick {
        // As in the plan view with PICKADD on: a click adds, Shift + click takes away.
        let mut sel = app.session.selection();
        if shift {
            sel.retain(|s| *s != h);
        } else if !sel.contains(&h) {
            sel.push(h);
        }
        app.session.set_selection(sel);
    }
    if hover.is_some() {
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if !crate::parametric::take_keyboard(app) {
        crate::cmdline::keyboard(app, &ctx);
    }
    if app.ui.show_command_line {
        crate::cmdline::show(app, ui, full);
    }
    true
}

/// Orbit, pan and zoom from this frame's pointer; returns the pointer over the view, the wheel
/// and whether Shift is held.
fn navigate(m: &mut Main, cam: &mut Camera, ui: &egui::Ui, rect: Rect, resp: &egui::Response, ppp: f64) -> (Option<Pos2>, f32, bool) {
    let hover = resp.hover_pos().filter(|p| rect.contains(*p));
    let d = resp.drag_delta();
    if resp.drag_started_by(egui::PointerButton::Primary) {
        m.cube_drag = resp.interact_pointer_pos().is_some_and(|p| p.distance(cube_center(rect)) < CUBE_REACH);
    }
    let shift = ui.input(|i| i.modifiers.shift);
    if (resp.dragged_by(egui::PointerButton::Primary) && m.cube_drag) || (resp.dragged_by(egui::PointerButton::Middle) && shift) {
        cam.orbit(-f64::from(d.x) * ORBIT_DEG_PER_POINT, f64::from(d.y) * ORBIT_DEG_PER_POINT);
    } else if resp.dragged_by(egui::PointerButton::Middle) {
        cam.pan(f64::from(d.x) * ppp, f64::from(d.y) * ppp);
    }
    if !resp.dragged() {
        m.cube_drag = false;
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if let Some(at) = hover
        && scroll != 0.0
    {
        // The point under the pointer stays there.
        let f = (f64::from(scroll) / 200.0).exp();
        let (_, right, up) = cam.axes();
        let (dx, dy) = (f64::from(at.x - rect.center().x) * ppp, f64::from(rect.center().y - at.y) * ppp);
        let k = 1.0 / cam.scale - 1.0 / (cam.scale * f);
        cam.target = cam.target + right * (dx * k) + up * (dy * k);
        cam.zoom(f);
    }
    (hover, scroll, shift)
}

/// The selected objects in the selection colour, half and half with their shading.
fn highlight(f: &mut Frame, sel: &[cadcraft_doc::Handle], hi: egui::Color32) {
    if sel.is_empty() {
        return;
    }
    for (px, h) in f.rgba.as_chunks_mut::<4>().0.iter_mut().zip(&f.pick) {
        if h.is_some_and(|h| sel.contains(&h)) {
            for (c, t) in px.iter_mut().zip([hi.r(), hi.g(), hi.b()]) {
                *c = ((u16::from(*c) + u16::from(t)) / 2) as u8;
            }
        }
    }
}

/// The visual style, the perspective switch and the work plane's buttons, top left; true when
/// "Ground" was clicked.
fn style_bar(m: &mut Main, ui: &mut egui::Ui, rect: Rect, ground: bool) -> bool {
    let bar = Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2(560.0, 22.0));
    let (mut style, mut perspective, mut face_mode) = (m.style, m.perspective, m.face_mode);
    let mut to_ground = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        egui::ComboBox::from_id_salt("perso3d.main.style")
            .selected_text(crate::i18n::t(style.name()))
            .show_ui(ui, |ui| {
                for s in Style::ALL {
                    ui.selectable_value(&mut style, s, crate::i18n::t(s.name()));
                }
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::tl!("Visual style")));
        ui.checkbox(&mut perspective, crate::tl!("Perspective"));
        ui.toggle_value(&mut face_mode, crate::tl!("Draw on a Face"))
            .on_hover_text(crate::tl!("Click a face: the work plane goes onto it and the view looks at it."));
        let back = ui.add_enabled(!ground, egui::Button::new(crate::tl!("Ground")));
        to_ground = back.on_hover_text(crate::tl!("Draw on the ground again (World UCS).")).clicked();
    });
    (m.style, m.perspective, m.face_mode) = (style, perspective, face_mode);
    to_ground
}

/// The face under pixel (`x`, `y`): the UCS Face parameters that put the work plane on it (origin
/// at its nearest corner, X level, Y up the face; on a level face X along +X) and the view that
/// looks straight at it.
fn face_plane(scene: &Scene, cam: &Camera, x: f64, y: f64, size: [u32; 2]) -> Option<(Value, Value)> {
    let (o, d) = cam.ray(x, y, size[0], size[1]);
    let (k, t) = scene.hit(o, d, cam.fov <= 0.0)?;
    let [a, b, c] = t.p;
    let mut n = (b - a).cross(c - a).normalized();
    if n.dot(d) > 0.0 {
        n = n * -1.0;
    }
    let hit = o + d * k;
    let origin = t.p.into_iter().min_by(|p, q| (*p - hit).len().total_cmp(&(*q - hit).len()))?;
    let level = n.z.abs() > 0.999;
    let xd = if level { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::Z.cross(n).normalized() };
    let yd = n.cross(xd);
    let pt = |v: Vec3| json!([v.x, v.y, v.z]);
    let params = json!({"option": "face", "origin": pt(origin), "xPoint": pt(origin + xd), "xyPoint": pt(origin + yd)});
    let yaw = if level { -90.0 } else { n.y.atan2(n.x).to_degrees() };
    Some((params, json!({"yaw": yaw, "pitch": n.z.clamp(-1.0, 1.0).asin().to_degrees()})))
}

/// The work plane's X and Y axes from its origin, so one sees where drawing goes.
fn plane_axes(ui: &egui::Ui, v: &Shown, u: &cadcraft_engine::ucs::UcsFrame) {
    let tk = Tokens::get();
    // 60 points long at the origin's depth (in perspective, near enough).
    let len = 60.0 * v.ppp / v.cam.scale;
    let Some(o) = v.screen(u.origin) else { return };
    let p = ui.painter_at(v.rect);
    for (axis, col, name) in [(u.x, tk.axis_x, "X"), (u.y, tk.axis_y, "Y")] {
        if let Some(e) = v.screen(u.origin + axis * len) {
            p.line_segment([o, e], egui::Stroke::new(2.0, col));
            p.text(e, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(12.0), col);
        }
    }
}

/// The drawing area as last shown: where, from which camera, at which size in pixels.
#[derive(Clone, Copy)]
struct Shown {
    rect: Rect,
    cam: Camera,
    size: [u32; 2],
    ppp: f64,
}

impl Shown {
    /// Where world point `p` shows (`None`: behind the eye).
    fn screen(&self, p: Vec3) -> Option<Pos2> {
        let (x, y) = self.cam.project(p, self.size[0], self.size[1])?;
        Some(self.rect.min + vec2((x / self.ppp) as f32, (y / self.ppp) as f32))
    }
}

/// At a prompt, with the pointer at `p` (the command's coordinates: of the work plane when
/// `local`): what the command would draw with it, a cross where the point is, and a square on
/// the snapped point.
fn pointer_aids(app: &CadApp, ui: &egui::Ui, v: &Shown, u: &cadcraft_engine::ucs::UcsFrame, local: bool, (p, snapped): (Vec2, Option<Vec3>)) {
    use cadcraft_doc::Prim;
    let z = if u.is_planar() { u.origin.z } else { 0.0 };
    let at3 = |q: Vec2| if local { u.origin + u.x * q.x + u.y * q.y } else { q.to3(z) };
    let tol = 0.5 * v.ppp / v.cam.scale;
    let mut runs = Vec::new();
    for e in app.session.preview(p) {
        for prim in e.kind.prims() {
            let mut run = Vec::new();
            match &prim {
                Prim::Seg(s) => s.tessellate(tol, &mut run),
                Prim::Circle(c) => c.tessellate(tol, &mut run),
                Prim::Ellipse(el) => el.tessellate(tol, &mut run),
                Prim::Spline(sp) => run = sp.tessellate(tol),
                Prim::Fill(pts) => run = pts.iter().chain(pts.first()).copied().collect(),
                Prim::Point(_) | Prim::Infinite { .. } => {}
            }
            runs.push(run);
        }
    }
    let r = 6.0 * v.ppp / v.cam.scale;
    let (ax, ay) = if local { (Vec2::new(r, 0.0), Vec2::new(0.0, r)) } else { (u.x.xy() * r, u.y.xy() * r) };
    runs.extend([vec![p - ax, p + ax], vec![p - ay, p + ay]]);
    // The accent shows on the shading and on the background alike.
    let ink = Tokens::get().accent;
    let painter = ui.painter_at(v.rect);
    if let Some(at) = snapped.and_then(|w| v.screen(w)) {
        let square = Rect::from_center_size(at, vec2(10.0, 10.0));
        painter.rect_stroke(square, 0.0, egui::Stroke::new(2.0, Tokens::get().snap), egui::StrokeKind::Middle);
    }
    for run in runs {
        if let Some(pts) = run.iter().map(|q| v.screen(at3(*q))).collect::<Option<Vec<Pos2>>>().filter(|pts| pts.len() >= 2) {
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, ink)));
        }
    }
}

/// How near the pointer a snap point must show, points.
const APERTURE: f32 = 10.0;

/// The endpoint (corners of faces, ends of segments) or midpoint (of segments) nearest `at`
/// within [`APERTURE`], as OSMODE asks.
// ponytail: every vertex projected at each pointer move, hidden ones too; a spatial index and
// the depth buffer if big models make it slow or snap through faces.
fn snap3(scene: &Scene, v: &Shown, at: Pos2, osmode: u32) -> Option<Vec3> {
    use cadcraft_engine::snap::mode;
    if osmode & mode::OFF != 0 {
        return None;
    }
    let mut best: Option<(f32, Vec3)> = None;
    let mut consider = |p: Vec3| {
        if let Some(d) = v.screen(p).map(|q| q.distance(at)).filter(|d| *d <= APERTURE && best.is_none_or(|(b, _)| *d < b)) {
            best = Some((d, p));
        }
    };
    if osmode & mode::END != 0 {
        scene.tris.iter().flat_map(|t| t.p).for_each(&mut consider);
        scene.segs.iter().flat_map(|s| [s.a, s.b]).for_each(&mut consider);
    }
    if osmode & mode::MID != 0 {
        scene.segs.iter().map(|s| (s.a + s.b) * 0.5).for_each(&mut consider);
    }
    best.map(|(_, p)| p)
}
