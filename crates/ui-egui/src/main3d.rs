//! perso-3d (FORK-3D.md): the drawing area in 3D. At its top left, as in CAD programs, the view
//! ("Top", "Front"…) and the visual style ("2D Wireframe", "Shaded"…) are chosen
//! ([`viewport_controls`]); the cube in the top right corner turns the view too. Top in 2D
//! Wireframe is the plan view, where drawing works as before. A side view (Front, Back, Left,
//! Right) in 2D Wireframe is the drawing of that façade: points are in the plane of the wall
//! clicked first (along it, and height), and drawing commands draw there
//! ([`cadcraft_engine::cmd::workplane`]). Any other view or style is the model seen in 3D, to look
//! at; a click there gives points on the ground. Middle drag pans, Shift + middle drag or a drag
//! on the cube orbits, the wheel zooms about the pointer. A click selects the object under the
//! pointer, or gives it at a prompt. The command line works as in the plan view.

use std::sync::{Arc, LazyLock, Mutex};

use cadcraft_3d_render::{Camera, Frame, PERSPECTIVE_FOV, Scene, Style, render_styled};
use cadcraft_color::Rgb;
use cadcraft_engine::cmd::workplane::draws_on_plane;
use cadcraft_engine::prompt::Input;
use cadcraft_geom::{Vec2, Vec3};
use egui::{Pos2, Rect, Sense, pos2, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::element3d::Element;
use crate::glide::Way;
use crate::snap3d::{APERTURE, Near, Snap3, along};
use crate::theme::Tokens;
use crate::view3d::{CUBE_REACH, ORBIT_DEG_PER_POINT, cube, cube_center, fingerprint, north_of};

/// The south-east isometric view.
const HOME: (f64, f64) = (-45.0, 35.264);
/// The plan view, seen from above with X to the right.
const TOP: (f64, f64) = (-90.0, 90.0);
/// The views of the view menu: name, yaw, pitch (degrees).
const VIEWS: [(&str, f64, f64); 10] = [
    ("Top", TOP.0, TOP.1),
    ("Bottom", -90.0, -90.0),
    ("Left", 180.0, 0.0),
    ("Right", 0.0, 0.0),
    ("Front", -90.0, 0.0),
    ("Back", 90.0, 0.0),
    ("SW Isometric", -135.0, 35.264),
    ("SE Isometric", HOME.0, HOME.1),
    ("NE Isometric", 45.0, 35.264),
    ("NW Isometric", 135.0, 35.264),
];

/// The views the bevels of the navigation cube add to those of the menu: down or up on a side at 45°, and between two sides.
const BEVELS: [(&str, f64, f64); 12] = [
    ("Front from Above", -90.0, 45.0),
    ("Back from Above", 90.0, 45.0),
    ("Left from Above", 180.0, 45.0),
    ("Right from Above", 0.0, 45.0),
    ("Front from Below", -90.0, -45.0),
    ("Back from Below", 90.0, -45.0),
    ("Left from Below", 180.0, -45.0),
    ("Right from Below", 0.0, -45.0),
    ("Front Left", -135.0, 0.0),
    ("Front Right", -45.0, 0.0),
    ("Back Left", 135.0, 0.0),
    ("Back Right", 45.0, 0.0),
];

/// The name of the view from `yaw` and `pitch` (degrees).
pub(crate) fn view_name(yaw: f64, pitch: f64) -> &'static str {
    let near = |y: f64| ((yaw - y).rem_euclid(360.0) + 0.5).rem_euclid(360.0) < 1.0;
    match VIEWS.iter().chain(&BEVELS).find(|(_, y, p)| (pitch - p).abs() < 0.5 && (p.abs() > 89.0 || near(*y))) {
        Some(v) => v.0,
        None if pitch < -1.0 => "View from Below",
        None => "Custom View",
    }
}

/// The plan's view on its way to one chosen on the cube, kept with the window.
#[derive(Clone, Copy, Default)]
struct PlanWay {
    /// The view as the last frame had it, and as it showed it.
    seen: Option<(cadcraft_engine::View, cadcraft_engine::View)>,
    /// Where the way began.
    from: Option<(cadcraft_engine::View, Way)>,
}

fn plan_way_id() -> egui::Id {
    egui::Id::unique("perso3d.plan_way")
}

#[derive(Default)]
struct Main {
    /// Whether the drawing area shows the 3D view.
    on: bool,
    cam: Option<Camera>,
    /// What the last frame showed, and the way from there to `cam`; to the plan when the 3D view is off.
    shown: Option<Camera>,
    glide: Option<(Camera, Way)>,
    /// The next 3D view is reached from the plan as it shows.
    from_plan: bool,
    /// A view to fit once the drawing area's size is known (yaw, pitch).
    refit: Option<(f64, f64)>,
    /// Entering from the plan: the view keeps its middle and its scale.
    from_zoom: bool,
    stamp: Option<u64>,
    scene: Arc<Scene>,
    style: Style,
    perspective: bool,
    /// What `frame` was drawn from.
    drawn: Option<Drawn>,
    /// Its pixels before the selection was painted on them, and the selection painted: a click repaints that alone.
    plain: Vec<u8>,
    lit: Option<u64>,
    tex: Option<egui::TextureHandle>,
    frame: Option<Frame>,
    /// The graphics card's side of the view; the texture it last drew, when the picture is its.
    card: crate::gpu3d::Painter,
    card_tex: Option<egui::TextureId>,
    /// Why the graphics card was given up.
    card_error: Option<String>,
    /// The current drag began on the cube: it orbits.
    cube_drag: bool,
    /// A 3D visual style is chosen (`style`); false: 2D Wireframe, where the plan and the
    /// façades are drawings.
    styled: bool,
    /// The command whose first point put the façade's plane on the wall under it
    /// ([`cadcraft_engine::Session::commands_started`]).
    plane_cmd: Option<u64>,
    /// The façade grip being dragged.
    hot: Option<FacadeGrip>,
    /// The grips of the selection.
    grips: crate::grips3d::Grips,
    /// What the pointer can snap to, as the camera shows it.
    near: Near,
    /// A section: the plane's point and the side (towards the eye) cut away.
    section: Option<(Vec3, Vec3)>,
    /// The object of an attached storey last clicked.
    element: Option<Element>,
    /// Two objects shown through what hides them, and where the view goes to see them.
    marked: Option<[Key; 2]>,
    aim: Option<Vec3>,
    /// A zoom of the plan to follow, once the size of the drawing area is known.
    zoom: Option<Zoom>,
    /// The sun while its slider is dragged: the drawing takes it when the slider is let go.
    sun: Option<(u32, f64)>,
}

/// An object as a face names it: in an attached storey, its reference and the object of its block; else the object and 0.
type Key = (cadcraft_doc::Handle, cadcraft_doc::Handle);

/// How much of the building shows around a place the view goes to, mm.
const AROUND_MM: f64 = 5000.0;

/// Takes the 3D view to a point and shows the two objects that meet there through everything; `None`: no longer.
pub(crate) fn mark(app: &mut CadApp, what: Option<(Vec3, [Key; 2])>) {
    let flat = MAIN.lock().is_ok_and(|m| !m.on || !m.styled);
    if what.is_some()
        && flat
        && let Err(e) = app.run("ui.view3d.look", json!({"home": true, "style": "shadedEdges"}))
    {
        app.session.echo(e);
        return;
    }
    if let Ok(mut m) = MAIN.lock() {
        (m.aim, m.marked) = what.unzip();
    }
}

/// A zoom command, as the 3D view follows it.
#[derive(Clone, Debug, PartialEq)]
enum Zoom {
    All,
    By(f64),
    Objects(Vec<cadcraft_doc::Handle>),
}

impl Zoom {
    /// What command `id` asks; `selected`: what it goes to when it names no object.
    fn of(id: &str, params: &Value, selected: impl FnOnce() -> Vec<cadcraft_doc::Handle>) -> Option<Zoom> {
        let mode = match id.strip_prefix("zoom")? {
            // Typed or from a menu, ZOOM asks what to do: it says nothing yet.
            "" => params.get("mode")?.as_str()?,
            rest => rest.strip_prefix('.')?,
        };
        match mode {
            "extents" | "all" => Some(Zoom::All),
            "in" => Some(Zoom::By(2.0)),
            "out" => Some(Zoom::By(0.5)),
            "object" => Some(Zoom::Objects(match params.get("handles").and_then(Value::as_array) {
                Some(hs) => hs.iter().filter_map(|h| cadcraft_doc::Handle::parse_hex(h.as_str()?)).collect(),
                None => selected(),
            })),
            _ => None,
        }
    }

    /// The camera once it has followed; as it was when none of the objects shows.
    fn follow(&self, scene: &Scene, c: Camera, size: [u32; 2]) -> Camera {
        match self {
            Zoom::All => Camera { fov: c.fov, ..Camera::fit(scene, c.yaw, c.pitch, size[0], size[1]) },
            Zoom::By(k) => Camera { scale: c.scale * k, ..c },
            Zoom::Objects(hs) => {
                let those = scene.of_objects(hs);
                if those.bounds().is_none() {
                    return c;
                }
                let near = Camera::fit(&those, c.yaw, c.pitch, size[0], size[1]);
                // A valve alone on the screen would not say where it is.
                let around = f64::from(size[0].min(size[1])) * scene.mm_per_unit / AROUND_MM;
                Camera { target: near.target, scale: near.scale.min(around), ..c }
            }
        }
    }
}

/// Makes the 3D view, when it shows, follow a zoom command given to the plan.
pub(crate) fn zoom(app: &CadApp, id: &str, params: &Value) {
    let Some(z) = Zoom::of(id, params, || app.session.selection()) else { return };
    if let Ok(mut m) = MAIN.lock()
        && m.on
    {
        m.zoom = Some(z);
    }
}

/// What dragging a grip of a door, window or device changes in a façade.
#[derive(Clone, Copy, Debug, PartialEq)]
enum GripKind {
    /// A door or window slides along its wall.
    Slide,
    /// Its width, about its middle.
    Width,
    /// A window's sill (its height kept).
    Sill,
    /// Its height (the sill kept).
    Height,
    /// A device: where it is along the wall and its height.
    Fit,
}

#[derive(Clone, Copy, Debug)]
struct FacadeGrip {
    h: cadcraft_doc::Handle,
    kind: GripKind,
    /// Where the grip is, drawing units.
    at: Vec3,
    /// The object's middle on its wall, at the floor, and its direction along the wall.
    base: Vec3,
    along: Vec3,
    /// Drawing units per mm, and the sill (drawing units) for a height.
    upm: f64,
    sill: f64,
}

// ponytail: one 3D view for the whole program (it has one drawing area); per-window state if
// several windows ever share a process.
static MAIN: LazyLock<Mutex<Main>> = LazyLock::new(Mutex::default);

/// `ui.view3d.look`: the view and the visual style of the drawing area. `{"plan": true}` the plan
/// view, `{"home": true}` the south-east isometric view, `{"yaw", "pitch"}` (degrees) a view from
/// that side, `{"sun": {"month", "hour"}}` the sun of the 21st of that month at that solar hour, at the
/// latitude of the cooling load's settings (`{"sun": null}`: the usual one), `{"section": {"from", "to"}}` the building cut along that plan line and seen from
/// its right (drawn as a façade); `style`: 2dWireframe, realistic, shadedEdges, shaded, hidden or wireframe; `perspective`: bool.
/// `engine`: gpu or cpu, what draws the realistic style (`drawnBy` in the answer tells what drew the last picture shown).
/// `glide`: true, the drawing area shows the way to the view (what a click on the cube asks for), else it shows the view at once.
/// Top in 2D Wireframe is the plan view; a side view in 2D Wireframe, the façade's drawing.
pub fn look(app: &mut CadApp, params: &Value) -> Result<Value, String> {
    if let Some(v) = params.get("sun") {
        sun_is_up(app, v)?;
        app.run("finish", json!({ "sun": v }))?;
    }
    let Ok(mut m) = MAIN.lock() else { return Err("The 3D view is not available.".into()) };
    match params.get("style").map(|v| v.as_str()) {
        None => {}
        Some(Some("2dWireframe")) => m.styled = false,
        Some(k) => {
            m.style = Style::ALL
                .into_iter()
                .find(|s| Some(style_key(*s)) == k)
                .ok_or("`style` must be 2dWireframe, realistic, shadedEdges, shaded, hidden or wireframe.")?;
            m.styled = true;
        }
    }
    match params.get("engine").map(|v| v.as_str()) {
        None => {}
        Some(Some(k)) if crate::gpu3d::set_engine(k) => m.card_error = None,
        Some(_) => return Err("`engine` must be auto, gpu or cpu.".into()),
    }
    match params.get("quality").map(|v| v.as_str()) {
        None => {}
        Some(Some(k)) if crate::gpu3d::set_quality(k) => {}
        Some(_) => return Err("`quality` must be auto, low, balanced or best.".into()),
    }
    if let Some(v) = params.get("perspective") {
        m.perspective = v.as_bool().ok_or("`perspective` must be true or false.")?;
    }
    let flag = |k: &str| params.get(k).and_then(Value::as_bool) == Some(true);
    let num = |k: &str| params.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let section = section_of(params)?;
    let view = match (flag("plan"), flag("home"), num("yaw"), num("pitch")) {
        _ if section.is_some() => {
            m.styled = false;
            section.map(|(_, yaw)| (yaw, 0.0))
        }
        (true, ..) => {
            m.styled = false;
            Some(TOP)
        }
        (_, true, ..) => Some(HOME),
        (_, _, Some(y), Some(p)) if (-90.0..=90.0).contains(&p) => Some((y, p)),
        (_, _, None, None) if ["style", "perspective", "sun", "engine", "quality"].iter().any(|k| params.get(k).is_some()) => None,
        _ => return Err("ui.view3d.look needs plan, home, yaw and pitch (pitch from -90 to 90 degrees), section, style, perspective, sun, engine or quality.".into()),
    };
    // A section lasts until the view changes.
    if view.is_some() {
        m.section = section.map(|(cut, _)| cut);
    }
    let (yaw, pitch) = view.or_else(|| m.cam.filter(|_| m.on).map(|c| (c.yaw, c.pitch))).unwrap_or(TOP);
    app.session.facade.restart();
    let glide = flag("glide") && view.is_some();
    if view.is_some() {
        m.from_plan = glide && !m.on;
        m.glide = m.shown.filter(|_| glide && m.on).map(|c| (c, Way::default()));
    }
    if !m.styled && pitch > 89.0 {
        m.on = false;
        m.from_plan = false;
        drop(m);
        // The plan view draws on the ground.
        app.session.plane_draw = false;
        to_ground(app)?;
        return app.run("zoom.extents", json!({})).map(|_| json!({"view": "plan"}));
    }
    if view.is_some() || !m.on {
        m.refit = Some((yaw, pitch));
        m.from_zoom = !m.on;
    }
    m.on = true;
    m.plane_cmd = None;
    let facade = !m.styled && pitch.abs() < 1e-6;
    let front = match m.section {
        Some((o, n)) => o.dot(n),
        None if facade => facade_depth(&mut m, app, yaw),
        None => 0.0,
    };
    let drawn_by = if m.card_tex.is_some() { "gpu" } else { "cpu" };
    drop(m);
    app.session.plane_draw = true;
    if facade {
        // The façade's plane, square to the view, in front of everything until a click finds the wall.
        let (s, c) = yaw.to_radians().sin_cos();
        let (n, right) = (Vec3::new(c, s, 0.0) * front, Vec3::new(-s, c, 0.0));
        let pt = |v: Vec3| json!([v.x, v.y, v.z]);
        app.run("ucs", json!({"option": "face", "origin": pt(n), "xPoint": pt(n + right), "xyPoint": pt(n + Vec3::Z)}))?;
    } else {
        to_ground(app)?;
    }
    Ok(json!({"view": if facade { "facade" } else { "3d" }, "yaw": yaw, "pitch": pitch, "drawnBy": drawn_by}))
}

/// Brings the scene up to the drawing and the section; returns its stamp.
fn refresh(m: &mut Main, doc: &cadcraft_doc::Drawing) -> u64 {
    let cut = m.section.map_or(0, |(o, n)| [o.x, o.y, o.z, n.x, n.y].iter().fold(0u64, |h, v| h.rotate_left(13) ^ v.to_bits()));
    let stamp = fingerprint(doc) ^ cut ^ (u64::from(crate::gpu3d::apply_quality()) << 56);
    if m.stamp != Some(stamp) {
        let whole = Scene::of_model(doc);
        m.scene = Arc::new(match m.section {
            Some((o, n)) => whole.cut(o, n),
            None => whole,
        });
        m.stamp = Some(stamp);
    }
    let sun = m.sun.or_else(|| cadcraft_3d_render::finish::sun(doc));
    let at = sun.and_then(|(month, hour)| sun_at(doc, month, hour));
    Arc::make_mut(&mut m.scene).set_sun(at);
    stamp ^ sun.map_or(0, |(month, hour)| (hour * 60.0) as u64 + 10_000 * u64::from(month)).rotate_left(40)
}

/// Where the sun is on the 21st of a month at a solar hour, at the site of the drawing's cooling load: azimuth and height, degrees.
fn sun_at(doc: &cadcraft_doc::Drawing, month: u32, hour: f64) -> Option<(f64, f64)> {
    cadcraft_doc::sun(doc.heat_load.cooling.latitude_deg, month, hour).map(|(height, azimuth, ..)| (azimuth.to_degrees(), height.to_degrees()))
}

/// Refuses a `sun` of `ui.view3d.look` that is below the horizon (its form is `finish`'s to check).
fn sun_is_up(app: &CadApp, v: &Value) -> Result<(), String> {
    let (month, hour) = (v.get("month").and_then(Value::as_u64), v.get("hour").and_then(Value::as_f64));
    let (Some(month @ 1..=12), Some(hour)) = (month, hour) else { return Ok(()) };
    let doc = app.session.doc().map_err(|e| e.to_string())?;
    sun_at(doc, month as u32, hour).map(|_| ()).ok_or(crate::tl!("The sun is down at that hour.").into())
}

/// A change of the sun in the visual style's menu: shown while a slider is dragged, or kept.
enum SunChange {
    Shown(u32, f64),
    Kept(Value),
}

/// An hour as typed: "14:30", "14.5" or "14".
fn clock_hour(t: &str) -> Option<f64> {
    match t.trim().split_once([':', 'h']) {
        Some((h, m)) => Some(h.trim().parse::<f64>().ok()? + if m.trim().is_empty() { 0.0 } else { m.trim().parse::<f64>().ok()? / 60.0 }),
        None => t.trim().replace(',', ".").parse().ok(),
    }
}

/// The sun's month and hour in the visual style's menu.
fn sun_menu(ui: &mut egui::Ui, doc: &cadcraft_doc::Drawing, sun: Option<(u32, f64)>) -> Option<SunChange> {
    let (mut dated, (mut month, mut hour)) = (sun.is_some(), sun.unwrap_or((6, 15.0)));
    ui.separator();
    let mut changed = ui.checkbox(&mut dated, crate::tl!("Sun by Month and Hour")).changed();
    if !dated {
        return changed.then_some(SunChange::Kept(Value::Null));
    }
    let mut held = false;
    let mut slide = |label: &str, s: egui::Slider<'_>| {
        ui.horizontal(|ui| {
            let l = ui.label(label);
            let r = ui.add(s).labelled_by(l.id);
            changed |= r.changed() || r.drag_stopped();
            held |= r.dragged();
        });
    };
    slide(crate::tl!("Month"), egui::Slider::new(&mut month, 1..=12));
    // From sunrise to sunset, by quarters of an hour.
    let up: Vec<f64> = (0..=96).map(|q| f64::from(q) / 4.0).filter(|h| sun_at(doc, month, *h).is_some()).collect();
    let (Some(first), Some(last)) = (up.first(), up.last()) else {
        ui.label(crate::tl!("The sun does not rise that month at this latitude."));
        return None;
    };
    let clock = |h: f64, _: std::ops::RangeInclusive<usize>| format!("{}:{:02}", h as u32, (h.fract() * 60.0).round() as u32);
    hour = hour.clamp(*first, *last);
    slide(crate::tl!("Solar hour"), egui::Slider::new(&mut hour, *first..=*last).step_by(0.25).custom_formatter(clock).custom_parser(clock_hour));
    changed.then(|| if held { SunChange::Shown(month, hour) } else { SunChange::Kept(json!({"month": month, "hour": hour})) })
}

/// The section along `from` → `to` (plan points): the plane through them, looking at what is on
/// their left; the view's yaw.
fn section_of(params: &Value) -> Result<Option<((Vec3, Vec3), f64)>, String> {
    let Some(v) = params.get("section") else { return Ok(None) };
    let pt = |k: &str| {
        v.get(k).and_then(Value::as_array).and_then(|a| Some(Vec2::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))).filter(|p| p.is_finite())
    };
    let (Some(a), Some(b)) = (pt("from"), pt("to")) else { return Err("`section` is {from: [x, y], to: [x, y]}.".into()) };
    let d = b - a;
    if d.len() <= 1e-9 {
        return Err("A section needs two different points.".into());
    }
    let back = Vec3::new(d.y, -d.x, 0.0).normalized();
    Ok(Some(((Vec3::new(a.x, a.y, 0.0), back), back.y.atan2(back.x).to_degrees())))
}

/// Back to the World UCS when the current one is off the ground.
fn to_ground(app: &mut CadApp) -> Result<(), String> {
    let u = app.session.ucs();
    if u.is_planar() && u.origin.z.abs() <= 1e-9 { Ok(()) } else { app.run("ucs.world", json!({})).map(|_| ()) }
}

/// How far the model reaches towards the eye looking from `yaw` (its front), after bringing the
/// scene up to date.
fn facade_depth(m: &mut Main, app: &CadApp, yaw: f64) -> f64 {
    if let Ok(doc) = app.session.doc() {
        refresh(m, doc);
    }
    let n = Vec3::new(yaw.to_radians().cos(), yaw.to_radians().sin(), 0.0);
    let Some((lo, hi)) = m.scene.bounds() else { return 0.0 };
    [lo.x, hi.x].into_iter().flat_map(|x| [lo.y, hi.y].map(|y| Vec3::new(x, y, 0.0).dot(n))).fold(f64::MIN, f64::max)
}

/// Whether the drawing area shows the drawing in the realistic style.
pub fn is_realistic() -> bool {
    MAIN.lock().is_ok_and(|m| m.styled && m.style == Style::Realistic)
}

fn style_key(s: Style) -> &'static str {
    match s {
        Style::ShadedEdges => "shadedEdges",
        Style::Shaded => "shaded",
        Style::Hidden => "hidden",
        Style::Realistic => "realistic",
        Style::Wireframe => "wireframe",
    }
}

/// The menu of the level shown, of what is done with the others and of the level the selected objects go to, for a drawing that has levels.
/// Returns the command chosen.
fn level_menu(ui: &mut egui::Ui, doc: &cadcraft_doc::Drawing, selected: &[cadcraft_doc::Handle]) -> Option<(&'static str, Value)> {
    use cadcraft_doc::OtherLevels;
    let (mut levels, now) = (doc.levels().to_vec(), &doc.level_view);
    if levels.is_empty() {
        return None;
    }
    // As they stand in the building: the highest first.
    levels.sort_by(|a, b| b.elevation_mm.total_cmp(&a.elevation_mm));
    let small = |t: &str| egui::RichText::new(t).font(crate::theme::small()).color(Tokens::get().canvas_ink);
    let mut chosen = None;
    ui.label(small("|"));
    let all = crate::tl!("All levels");
    ui.menu_button(small(if now.current.is_empty() { all } else { &now.current }), |ui| {
        for name in std::iter::once("").chain(levels.iter().map(|l| l.name.as_str())) {
            let shown = if name.is_empty() { all } else { name };
            if ui.selectable_label(name.eq_ignore_ascii_case(&now.current), shown).clicked() {
                chosen = Some(("levelcurrent", json!({ "name": name })));
            }
        }
        ui.separator();
        ui.label(crate::tl!("Other levels"));
        for (o, name) in [(OtherLevels::Dim, "Faded"), (OtherLevels::Hide, "Hidden"), (OtherLevels::Show, "Shown")] {
            if ui.selectable_label(o == now.others, crate::i18n::t(name)).clicked() {
                chosen = Some(("levelview", json!({ "others": o.name() })));
            }
        }
        ui.separator();
        ui.add_enabled_ui(!selected.is_empty(), |ui| {
            ui.menu_button(crate::tl!("Put the selection on a level"), |ui| {
                for name in levels.iter().map(|l| l.name.as_str()).chain([""]) {
                    if ui.button(if name.is_empty() { crate::tl!("No level") } else { name }).clicked() {
                        let handles: Vec<String> = selected.iter().map(|h| h.hex()).collect();
                        chosen = Some(("levelset", json!({ "handles": handles, "level": name })));
                    }
                }
            })
            .response
            .on_disabled_hover_text(crate::tl!("Select the objects of the storey in the plan first."));
        });
    })
    .response
    .on_hover_text(crate::tl!("Level shown"));
    chosen
}

/// The view, visual style and level menus at the drawing area's top left (with "+": perspective), in
/// the plan view and in 3D.
pub fn viewport_controls(app: &mut CadApp, ui: &mut egui::Ui, rect: Rect) {
    let Ok(m) = MAIN.lock() else { return };
    let on = m.on && app.session.space() == cadcraft_doc::Space::Model;
    let view = match m.cam.filter(|_| on) {
        None => "Top",
        Some(_) if m.section.is_some() => "Section View",
        Some(c) => view_name(c.yaw, c.pitch),
    };
    let style = if m.styled && on { m.style.name() } else { "2D Wireframe" };
    let perspective = m.perspective;
    let (engine, card_error) = (crate::gpu3d::engine(), m.card_error.clone());
    let sun = m.sun.or_else(|| app.session.doc().ok().and_then(cadcraft_3d_render::finish::sun));
    // What a 2D drawing of this view takes: its side, or its section.
    let flat = m.cam.filter(|c| on && c.pitch.abs() < 89.9).map(|c| match m.section {
        Some((o, n)) => json!({"section": {"from": [o.x, o.y], "to": [o.x - n.y, o.y + n.x]}}),
        None => json!({"yaw": c.yaw, "pitch": c.pitch}),
    });
    drop(m);
    let line = selected_line(app);
    let mut flatten: Option<Value> = None;
    let mut act: Option<Value> = None;
    let mut sun_change = None;
    let (mut lists, mut update, mut level) = (None, false, None);
    let bar = Rect::from_min_size(rect.min + vec2(6.0, 2.0), vec2(420.0, 22.0));
    // A button takes clicks only, so the drawing area under it would still take the press. Laid before the buttons,
    // over the room they took in the last frame, this takes it instead.
    let room = egui::Id::unique("perso3d.chips");
    if let Some(taken) = ui.data(|d| d.get_temp::<Rect>(room)) {
        ui.interact(taken, room, egui::Sense::click_and_drag());
    }
    let chips = ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let small = |t: &str| egui::RichText::new(t).font(crate::theme::small()).color(Tokens::get().canvas_ink);
        ui.menu_button(small("+"), |ui| {
            let mut p = perspective;
            if ui.checkbox(&mut p, crate::tl!("Perspective")).changed() {
                act = Some(json!({"perspective": p}));
            }
        })
        .response
        .on_hover_text(crate::tl!("Viewport options"));
        ui.label(small("|"));
        ui.menu_button(small(crate::i18n::t(view)), |ui| {
            for (name, yaw, pitch) in VIEWS {
                if ui.selectable_label(name == view, crate::i18n::t(name)).clicked() {
                    act = Some(json!({"yaw": yaw, "pitch": pitch, "glide": true}));
                }
            }
            ui.separator();
            for (name, id) in [(crate::tl!("Conflicts in 3D..."), "conflicts3d"), (crate::tl!("Holes for Services in 3D..."), "holes3d")] {
                if ui.button(name).clicked() {
                    lists = Some(id);
                }
            }
            let r = ui
                .add_enabled(line.is_some(), egui::Button::new(crate::tl!("Section View on the Selected Line")))
                .on_disabled_hover_text(crate::tl!("Select one line in the plan: the building is cut along it and seen from its right."));
            if r.clicked()
                && let Some((a, b)) = line
            {
                act = Some(json!({"section": {"from": [a.x, a.y], "to": [b.x, b.y]}}));
            }
            let r = ui.add_enabled(flat.is_some(), egui::Button::new(crate::tl!("2D Drawing of This View"))).on_hover_text(crate::tl!(
                "Draws this view as lines, its hidden lines left out, in a block beside the model: to dimension and lay out."
            ));
            if r.clicked() {
                flatten = flat.clone();
            }
            update = ui
                .button(crate::tl!("Update 2D Views"))
                .on_hover_text(crate::tl!("Draws again the 2D drawings of views from the building as it is now; what you drew over them stays."))
                .clicked();
        })
        .response
        .on_hover_text(crate::tl!("View"));
        ui.label(small("|"));
        let keep_open = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let menu = egui::containers::menu::MenuButton::new(small(crate::i18n::t(style))).config(keep_open);
        menu.ui(ui, |ui| {
            if ui.selectable_label(style == "2D Wireframe", crate::tl!("2D Wireframe")).clicked() {
                act = Some(json!({"style": "2dWireframe"}));
                ui.close();
            }
            for st in Style::ALL {
                if ui.selectable_label(style == st.name(), crate::i18n::t(st.name())).clicked() {
                    act = Some(json!({"style": style_key(st)}));
                    ui.close();
                }
            }
            ui.separator();
            ui.label(crate::tl!("Realistic Style Drawn By"));
            let usable = card_error.is_none() && crate::gpu3d::available();
            for (key, name) in crate::gpu3d::ENGINES {
                let name = if key == "gpu" && !usable { crate::tl!("Graphics Card (not available here)") } else { crate::i18n::t(name) };
                let r = ui.selectable_label(engine == key, name);
                let r = match &card_error {
                    Some(why) if key == "gpu" => r.on_hover_text(why),
                    _ => r,
                };
                if r.clicked() {
                    act = Some(json!({"engine": key}));
                }
            }
            if style == Style::Realistic.name()
                && let Ok(doc) = app.session.doc()
            {
                sun_change = sun_menu(ui, doc, sun);
            }
        })
        .0
        .on_hover_text(crate::tl!("Visual style"));
        level = app.session.doc().ok().and_then(|d| level_menu(ui, d, &app.session.selection()));
    });
    ui.data_mut(|d| d.insert_temp(room, chips.response.rect));
    if let Some((id, p)) = level {
        let name = p["level"].as_str().filter(|n| !n.is_empty()).map_or_else(|| crate::tl!("No level").to_string(), str::to_string);
        match app.run(id, p) {
            Ok(r) if id == "levelset" => app.session.echo(crate::tf!("{n} objects put on: {level}.", n = r["changed"].as_u64().unwrap_or(0), level = name)),
            Ok(_) => {}
            Err(e) => app.session.echo(e),
        }
    }
    if let Some(change) = sun_change {
        let (shown, kept) = match change {
            SunChange::Shown(month, hour) => (Some((month, hour)), None),
            SunChange::Kept(v) => (None, Some(v)),
        };
        if let Ok(mut m) = MAIN.lock() {
            m.sun = shown;
        }
        if let Some(Err(e)) = kept.map(|v| app.run("finish", json!({ "sun": v }))) {
            app.session.echo(e);
        }
    }
    if update {
        match app.run("flatupdate", json!({})) {
            Ok(r) => app.session.echo(crate::tf!("{n} 2D views updated.", n = r["views"].as_array().map_or(0, Vec::len))),
            Err(e) => app.session.echo(e),
        }
    }
    if let Some(Err(e)) = lists.map(|id| app.run(id, Value::Null)) {
        app.session.echo(e);
    }
    if let Some(params) = act
        && let Err(e) = app.run("ui.view3d.look", params)
    {
        app.session.echo(e);
    }
    if let Some(params) = flatten {
        match app.run("flatview", params) {
            Ok(r) => app.session.echo(crate::tf!("Drawn beside the model, in block {name}: it shows in the Top view of the plan.", name = r["block"].as_str().unwrap_or_default())),
            Err(e) => app.session.echo(e),
        }
    }
}

/// Over CADCraft's own cube in the plan view, centred at `c`: the cube of the 3D view seen from above. A bevel, a corner or an arrow looks
/// at the drawing from there in 3D; a curved arrow turns the plan, held turned by `twist` radians, and the top face puts it straight.
pub fn plan_cube(app: &mut CadApp, ui: &mut egui::Ui, c: Pos2, twist: f64) {
    let seen = |twist: f64| Camera { yaw: TOP.0 - twist.to_degrees(), pitch: TOP.1, ..Camera::default() };
    // Turned as the plan shows; the arrows lead on from where it goes.
    let (shown, cam) = (seen(twist), seen(app.session.state().map_or(twist, |s| s.view().twist)));
    let north = app.session.doc().map_or(0.0, north_of);
    let clicked = crate::view3d::solid(ui, c, (&shown, &cam), north, Sense::click_and_drag());
    if let Some(view) = clicked {
        plan_click(app, &cam, view);
    }
    // What this frame's clicks here changed in the plan's view is shown on its way.
    let Ok(now) = app.session.state().map(|s| s.view()) else { return };
    let seen = ui.data(|d| d.get_temp::<PlanWay>(plan_way_id())).and_then(|w| w.seen);
    if let Some((goal, shown)) = seen
        && goal != now
    {
        let way = PlanWay { seen: Some((now, shown)), from: Some((shown, Way::default())) };
        ui.data_mut(|d| d.insert_temp(plan_way_id(), way));
        ui.ctx().request_repaint();
    }
}

/// The plan's view to draw this frame, on its way to `view` after a click on the cube. Any other change of the view shows at once.
pub fn plan_view(app: &CadApp, ui: &egui::Ui, view: cadcraft_engine::View) -> cadcraft_engine::View {
    let mut w = ui.data(|d| d.get_temp::<PlanWay>(plan_way_id())).unwrap_or_default();
    let same = w.seen.is_some_and(|p| p.0 == view) && app.session.space() == cadcraft_doc::Space::Model;
    let on = w.from.as_mut().filter(|_| same && ui.style().animation_time > 0.0);
    let shown = on.and_then(|(from, way)| way.at(ui.input(|i| i.time)).map(|k| crate::glide::plan(from, &view, k)));
    match shown {
        Some(_) => ui.ctx().request_repaint(),
        None => w.from = None,
    }
    let shown = shown.unwrap_or(view);
    w.seen = Some((view, shown));
    ui.data_mut(|d| d.insert_temp(plan_way_id(), w));
    shown
}

/// The camera that shows what the plan does, in an image `height` pixels high, its target at height `z`.
fn plan_camera(app: &CadApp, height: u32, z: f64) -> Option<Camera> {
    let v = app.session.state().ok()?.view();
    let scale = f64::from(height) / v.height;
    (scale.is_finite() && scale > 0.0).then(|| Camera { target: v.center.to3(z), yaw: TOP.0 - v.twist.to_degrees(), pitch: TOP.1, scale, fov: 0.0 })
}

/// A click on the cube of the plan, seen as `cam` looks, that chose this yaw and pitch.
fn plan_click(app: &mut CadApp, cam: &Camera, (yaw, pitch): (f64, f64)) {
    // The top face of a plan already straight shows it whole, as CADCraft's own does.
    let (id, params) = if pitch < 89.0 {
        ("ui.view3d.look", json!({"yaw": yaw, "pitch": pitch, "glide": true}))
    } else if (yaw - cam.yaw).rem_euclid(360.0) > 1e-6 {
        ("dview", json!({"twist": TOP.0 - yaw}))
    } else {
        ("zoom.extents", json!({}))
    };
    if let Err(e) = app.run(id, params) {
        app.session.echo(e);
    }
}

/// The camera the view goes to and the one this frame shows, in an image `height` pixels high; `None`: the plan is reached (`leaving`).
fn travel(m: &mut Main, app: &CadApp, ui: &egui::Ui, height: u32, leaving: bool) -> Option<(Camera, Camera)> {
    if leaving {
        m.cam = plan_camera(app, height, m.shown.map_or(0.0, |c| c.target.z));
    }
    let mut goal = m.cam?;
    // 2D Wireframe draws in parallel projection.
    goal.fov = if m.perspective && m.styled { PERSPECTIVE_FOV } else { 0.0 };
    if std::mem::take(&mut m.from_plan) {
        m.glide = plan_camera(app, height, goal.target.z).map(|c| (c, Way::default()));
    }
    let on_way = crate::view3d::glide_to(&mut m.glide, &goal, ui);
    (!leaving || on_way.is_some()).then(|| (goal, on_way.unwrap_or(goal)))
}

/// Paints the drawing area in 3D and handles its pointer, when the 3D view is on; `false` lets
/// the plan view draw.
pub fn show(app: &mut CadApp, ui: &mut egui::Ui, rect: Rect, full: Rect, resp: &egui::Response) -> bool {
    let Ok(mut held_view) = MAIN.lock() else { return false };
    let m = &mut *held_view;
    // A layout shows its sheet: the 3D view is the model's.
    if app.session.space() != cadcraft_doc::Space::Model {
        m.glide = None;
        return false;
    }
    // Back to the plan: the 3D view shows until it is seen from straight above.
    let leaving = !m.on && m.glide.is_some();
    if !m.on && !leaving {
        return false;
    }
    let Ok(doc) = app.session.doc() else {
        (m.on, m.glide) = (false, None);
        return false;
    };
    let stamp = refresh(m, doc);
    let ctx = ui.ctx().clone();
    let ppp = f64::from(ctx.pixels_per_point());
    let size = [(f64::from(rect.width()) * ppp).round().max(1.0) as u32, (f64::from(rect.height()) * ppp).round().max(1.0) as u32];
    if let Some((yaw, pitch)) = m.refit.take().or_else(|| m.cam.is_none().then_some(HOME)) {
        let mut c = Camera::fit(&m.scene, yaw, pitch, size[0], size[1]);
        if std::mem::take(&mut m.from_zoom)
            && let Some(plan) = plan_camera(app, size[1], c.target.z)
        {
            (c.target, c.scale) = (plan.target, plan.scale);
        }
        m.cam = Some(c);
    }
    if let (Some(at), Some(c)) = (m.aim.take(), &mut m.cam) {
        c.target = at;
        c.scale = f64::from(size[0].min(size[1])) * m.scene.mm_per_unit / AROUND_MM;
    }
    if let (Some(z), Some(c)) = (m.zoom.take(), &mut m.cam) {
        *c = z.follow(&m.scene, *c, size);
    }
    let Some((goal, mut cam)) = travel(m, app, ui, size[1], leaving) else { return false };
    let before = cam;

    let with_cube = app.ui.show_viewcube;
    let on_cube = |p: Pos2| with_cube && p.distance(cube_center(rect)) < CUBE_REACH;
    let zoom = wheel_zoom(ui, app.shows_animations());
    let (hover, shift) = navigate(m, &mut cam, ui, rect, resp, (ppp, zoom), on_cube);
    // Moved by hand on its way: it stays with the hand.
    if cam != before {
        m.glide = None;
    }
    m.cam = Some(if m.glide.is_some() { goal } else { cam });
    m.shown = Some(cam);

    // ---------- picture ----------
    // A grip dragged moves no camera: the picture stays whole and its points can be snapped to.
    let moving = m.glide.is_some() || (resp.dragged() && !m.grips.held()) || (hover.is_some() && zoom != 1.0);
    let sel = app.session.selection();
    let sel_key = selection_key(m, &sel);
    // 2D Wireframe: a drawing, its hidden lines left out.
    let style = if m.styled { m.style } else { Style::Hidden };
    let card = on_card(m, style);
    // The processor draws a quarter of the pixels while the view moves; the card has no need to.
    let half = moving && !card;
    let shown_size = if half { [size[0].div_ceil(2), size[1].div_ceil(2)] } else { size };
    let shown = if half { Camera { scale: cam.scale / 2.0, ..cam } } else { cam };
    let busy = app.session.prompting() || m.grips.held() || resp.clicked();
    if let Some(why) = paint(m, &ctx, (cam, shown_size, stamp, style), &shown, (&sel, sel_key), card) {
        app.session.echo(why);
        ctx.request_repaint();
    }
    // The card's picture tells no object: the processor draws the view once for what picks or snaps in it.
    pick_picture(m, &shown, shown_size, style, busy && !moving);
    let mut u = app.session.ucs();
    // On the ground, points are on the floor of the level the plan shows.
    let floor = app
        .session
        .doc()
        .ok()
        .map_or(0.0, |d| d.current_level().map_or(0.0, |l| l.elevation_mm) / cadcraft_doc::HvacUnits::of(d).mm_per_unit.max(1e-12));
    if u.is_planar() && u.origin.z.abs() <= 1e-9 {
        u.origin.z = floor;
    }
    picture(app, &ui.painter_at(rect), &Shown { rect, cam, size, ppp }, &u, m.card_tex.or(m.tex.as_ref().map(egui::TextureHandle::id)));
    let north = app.session.doc().map_or(0.0, north_of);
    let on = with_cube.then(|| cube(ui, rect, (&cam, &goal), north)).flatten();
    let facade = !m.styled && cam.pitch.abs() < 1e-6;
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
    let settings = app.session.drafting_settings();
    // `END`, `MID`… typed at a prompt holds for the next point.
    // Where an object is picked, its own snaps would only move the pick.
    let picks = app.session.prompting() && app.session.picking_objects();
    let osmode = if picks { 0 } else { app.session.snap_override().unwrap_or(settings.osmode) };
    let shown = Shown { rect, cam, size, ppp };
    let scene = Arc::clone(&m.scene);
    m.grips.update(app, &scene, &sel, (stamp, sel_key));
    if (app.session.prompting() || m.grips.held()) && !moving {
        m.near.update(&scene, &shown, stamp);
    }
    // The prompt's base point. Outside a drawing command a façade point has no height of its own:
    // the one its click gave.
    let prompt = app.session.current_prompt();
    let held = prompt.as_ref().is_some_and(|p| !p.corner);
    let base = prompt.and_then(|p| p.base).map(|b| {
        if local {
            u.to_wcs3(b.to3(0.0))
        } else {
            b.to3(app.session.facade.pts.last().copied().filter(|_| facade).unwrap_or(app.session.last_point3().z + floor))
        }
    });
    // At a point prompt: the snapped point near the pointer (brought onto the work plane), else where
    // the pointer meets the plane, held to ortho or to a polar direction.
    let hides = m.styled && m.style == Style::Wireframe;
    let (near, frame) = (&m.near, m.frame.as_ref().filter(|_| !hides));
    let aim = |x: f64, y: f64, on: &cadcraft_engine::ucs::UcsFrame| -> Option<Aim> {
        let at = rect.min + vec2((x / ppp) as f32, (y / ppp) as f32);
        if let Some(s) = near.snap(&shown, at, osmode, base, frame) {
            // Brought onto a tilted plane, so a point snapped deeper in (a window's frame) moves
            // nothing off the wall.
            let w = if on.is_planar() { s.at } else { s.at - on.z() * (s.at - on.origin).dot(on.z()) };
            return Some(Aim { world: w, snap: Some(s), polar: None });
        }
        let w = cam.on_plane_through(x, y, size[0], size[1], on.origin, on.z())?;
        let (world, polar) = match base.filter(|_| held) {
            Some(b) => along(&shown, on, &settings, shift, b, w),
            None => (w, None),
        };
        Some(Aim { world, snap: None, polar })
    };
    // Direct distance entry aims at the pointer.
    if let Some(at) = hover
        && let Some(aim) = aim(f64::from(at.x - rect.min.x) * ppp, f64::from(at.y - rect.min.y) * ppp, &u)
    {
        app.session.cursor = cmd_point(aim.world);
        if app.session.prompting() {
            pointer_aids(app, ui, &shown, (&u, local), &aim, base, &scene);
            if facade {
                placer_outline(app, ui, &shown, &scene, at, &running, &u);
            }
        }
    }

    let moved = m.grips.show(ui, resp, &shown, |x, y, on| aim(x, y, on).map(|a| a.world));
    // ---------- clicks ----------
    let look: Option<Value> = on.map(|(yaw, pitch)| json!({"yaw": yaw, "pitch": pitch, "glide": true}));
    let mut input: Option<Input> = None;
    // The object clicked at a prompt that picks, and the point it was clicked at.
    let mut named: Option<(cadcraft_doc::Handle, Option<Vec2>)> = None;
    let mut pick: Option<cadcraft_doc::Handle> = None;
    let mut opens: Opens = None;
    let mut plane: Option<cadcraft_engine::ucs::UcsFrame> = None;
    if resp.clicked()
        && let Some(at) = resp.interact_pointer_pos().filter(|p| rect.contains(*p))
    {
        if !on_cube(at) && !m.grips.covers(&shown, at) {
            let (x, y) = (f64::from(at.x - rect.min.x) * ppp, f64::from(at.y - rect.min.y) * ppp);
            let under = m.frame.as_ref().and_then(|f| {
                let k = f64::from(f.width) / f64::from(size[0]);
                let reach = (app.session.settings.pickbox.max(1.0) * 1.5 * ppp * k).clamp(1.0, 60.0);
                picked_near(f, &m.scene, (x * k, y * k), reach)
            });
            if app.session.prompting() {
                // A façade's first point of a command puts its plane on the wall clicked.
                if facade && m.plane_cmd != Some(app.session.commands_started) {
                    m.plane_cmd = Some(app.session.commands_started);
                    plane = on_wall(&m.scene, &cam, x, y, size, &u);
                    app.session.facade.restart();
                }
                let on = plane.unwrap_or(u);
                match under {
                    Some(h) if app.session.picking_objects() => named = Some((h, aim(x, y, &on).map(|a| cmd_point(a.world)))),
                    _ => input = aim(x, y, &on).map(|a| Input::Point(cmd_point(a.world))),
                }
                let id = running.split('.').next().unwrap_or_default();
                // MOVE and COPY: each point's height, for what they move to go up or down too.
                if facade
                    && cadcraft_engine::cmd::workplane::SHIFTERS.contains(&id)
                    && let Some(Input::Point(_)) = input
                    && let Some(a) = aim(x, y, &on)
                {
                    app.session.facade.pts.push(a.world.z);
                }
                // A device or an opening goes where the wall was clicked, at the click's height.
                if facade
                    && cadcraft_engine::cmd::workplane::PLACERS.contains(&id)
                    && let Some(Input::Point(_)) = input
                    && let Some(w) = cam.on_plane_through(x, y, size[0], size[1], on.origin, on.z())
                {
                    input = Some(Input::Point(w.xy()));
                    app.session.facade_z = Some(w.z);
                    let (o, d) = cam.ray(x, y, size[0], size[1]);
                    app.session.facade.host = m.scene.hit(o, d, true).map(|(_, t)| t.handle);
                }
            } else {
                let whole = shift || ui.input(|i| i.modifiers.command);
                (pick, opens) = click(m, app, cam.ray(x, y, size[0], size[1]), under, whole, resp.double_clicked());
            }
        }
    } else if resp.secondary_clicked() && app.session.prompting() {
        input = Some(Input::Enter);
    }
    let mut edits = if facade && !app.session.prompting() { facade_grips(m, app, ui, resp, &shown, &u) } else { Vec::new() };
    edits.extend(moved);
    drop(held_view);
    element_card(app, &ctx, rect, opens);
    apply(app, Acts { edits, plane, look, input, named, pick, shift });
    if hover.is_some() {
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if !crate::parametric::take_keyboard(app) {
        crate::cmdline::keyboard(app, &ctx);
    }
    viewport_controls(app, ui, rect);
    if app.ui.show_command_line {
        crate::cmdline::show(app, ui, full);
    }
    true
}

/// Whether the graphics card draws the picture: the realistic style, unless the processor is chosen. One object shown apart, or two
/// through what hides them, is painted by the processor.
fn on_card(m: &Main, style: Style) -> bool {
    style == Style::Realistic
        && !crate::gpu3d::by_processor()
        && m.card_error.is_none()
        && m.element.is_none()
        && m.marked.is_none()
        && crate::gpu3d::available()
}

/// The processor's picture of a view the card draws, when there is none yet: it tells the object at each pixel.
fn pick_picture(m: &mut Main, shown: &Camera, size: [u32; 2], style: Style, wanted: bool) {
    if wanted && m.card_tex.is_some() && m.frame.is_none() {
        let bg = Tokens::get().canvas;
        m.frame = Some(render_styled(&m.scene, shown, size[0], size[1], Rgb(bg.r(), bg.g(), bg.b()), style));
    }
}

/// What the picture is drawn from: camera, size, drawing, style.
type Drawn = (Camera, [u32; 2], u64, Style);

/// Brings the picture up to `key`, seen by the camera `shown`, and the selection painted on it to `sel`, told by its key; drawn by
/// the graphics card when `card`. What is to be said when the card gives up: the processor draws from the next frame on.
fn paint(m: &mut Main, ctx: &egui::Context, key: Drawn, shown: &Camera, (sel, sel_key): (&[cadcraft_doc::Handle], u64), card: bool) -> Option<String> {
    let (_, shown_size, stamp, style) = key;
    let tk = Tokens::get();
    if card {
        if m.drawn != Some(key) || m.card_tex.is_none() {
            m.frame = None;
        } else if m.lit == Some(sel_key) {
            return None;
        }
        return match m.card.draw(&m.scene, stamp, shown, shown_size, sel, tk.selection) {
            Ok(id) => {
                (m.card_tex, m.drawn, m.lit) = (Some(id), Some(key), Some(sel_key));
                None
            }
            Err(e) => {
                m.card_error = Some(e.clone());
                Some(e)
            }
        };
    }
    if m.card_tex.take().is_some() {
        m.drawn = None;
    }
    if m.drawn != Some(key) {
        let bg = tk.canvas;
        let mut f = render_styled(&m.scene, shown, shown_size[0], shown_size[1], Rgb(bg.r(), bg.g(), bg.b()), style);
        // The realistic style has its own sky and ground, with the shadows on it.
        if style != Style::Realistic {
            clear_background(&mut f, (!m.styled).then_some(bg));
        }
        m.plain.clone_from(&f.rgba);
        (m.frame, m.drawn, m.lit) = (Some(f), Some(key), None);
    }
    if m.lit != Some(sel_key)
        && let Some(f) = &mut m.frame
    {
        f.rgba.copy_from_slice(&m.plain);
        // The selection shows in the selection colour, half and half with the shading.
        highlight(f, sel, tk.selection);
        m.element.iter().for_each(|e| e.highlight(f, &m.scene, shown, tk.selection));
        if let Some([a, b]) = m.marked {
            show_through(f, &m.scene, shown, [(a, tk.selection), (b, ORANGE)]);
        }
        let img = egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba);
        match &mut m.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => m.tex = Some(ctx.load_texture("perso3d.main", img, egui::TextureOptions::LINEAR)),
        }
        m.lit = Some(sel_key);
    }
    None
}

/// A drawing to open and the object to select in it ([`crate::element3d::open_storey`]).
type Opens = Option<(String, Option<(usize, &'static str)>)>;

/// A click outside any prompt, along `ray`, on `under`: in an attached storey the object clicked is shown, and not the whole of the storey unless
/// `whole`; a double-click opens the storey's drawing with that object selected. The object to select, and the drawing to open.
fn click(
    m: &mut Main,
    app: &mut CadApp,
    (o, d): (Vec3, Vec3),
    under: Option<cadcraft_doc::Handle>,
    whole: bool,
    double: bool,
) -> (Option<cadcraft_doc::Handle>, Opens) {
    let both = m.cam.is_none_or(|c| c.fov <= 0.0);
    let face = m.scene.hit(o, d, both).map(|(_, t)| t).filter(|t| !whole && Some(t.handle) == under);
    m.element = face.zip(m.stamp).and_then(|(t, stamp)| Element::new(app.session.doc().ok()?, t, stamp));
    if double {
        let opens = m.element.take().map(|e| e.place()).or_else(|| {
            let d = app.session.doc().ok()?;
            let cadcraft_doc::EntityKind::Insert(i) = &d.entity(under?)?.kind else { return None };
            d.block(&i.block)?.xref_path.is_some().then(|| (i.block.clone(), None))
        });
        return (under, opens);
    }
    if m.element.is_some() {
        app.session.set_selection(Vec::new());
        return (None, None);
    }
    (under, None)
}

/// What tells the selection last drawn: the objects selected, or the storey's object, forgotten once something is selected or the drawing changes.
fn selection_key(m: &mut Main, sel: &[cadcraft_doc::Handle]) -> u64 {
    let stamp = m.stamp;
    m.element.take_if(|e| !sel.is_empty() || Some(e.stamp) != stamp);
    let marks = m.marked.iter().flatten().flat_map(|k| [&k.0, &k.1]);
    sel.iter().chain(m.element.iter().map(|e| &e.part)).chain(marks).fold(sel.len() as u64, |h, s| h.rotate_left(7) ^ s.0)
}

/// Opens the drawing double-clicked, else shows the card of the storey's object last clicked, kept until it is closed.
fn element_card(app: &mut CadApp, ctx: &egui::Context, rect: Rect, opens: Opens) {
    if let Some((name, object)) = opens {
        crate::element3d::open_storey(app, &name, object);
        return;
    }
    let Some(e) = MAIN.lock().ok().and_then(|mut m| m.element.take()) else { return };
    let e = crate::element3d::card(app, ctx, rect, e);
    if let Ok(mut m) = MAIN.lock() {
        m.element = e;
    }
}

/// Orbit, pan and zoom from this frame's pointer; returns the pointer over the view, the wheel
/// and whether Shift is held.
fn navigate(
    m: &mut Main,
    cam: &mut Camera,
    ui: &egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    (ppp, zoom): (f64, f64),
    on_cube: impl Fn(Pos2) -> bool,
) -> (Option<Pos2>, bool) {
    let hover = resp.hover_pos().filter(|p| rect.contains(*p));
    let d = resp.drag_delta();
    if resp.drag_started_by(egui::PointerButton::Primary) {
        m.cube_drag = resp.interact_pointer_pos().is_some_and(on_cube);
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
    if let Some(at) = hover
        && zoom != 1.0
    {
        // The point under the pointer stays there.
        let f = zoom;
        let (_, right, up) = cam.axes();
        let (dx, dy) = (f64::from(at.x - rect.center().x) * ppp, f64::from(rect.center().y - at.y) * ppp);
        let k = 1.0 / cam.scale - 1.0 / (cam.scale * f);
        cam.target = cam.target + right * (dx * k) + up * (dy * k);
        cam.zoom(f);
    }
    (hover, shift)
}

/// How much this frame's wheel, two-finger scroll or pinch zooms: above 1 closer. A pinch, and in a
/// browser that of a trackpad too, comes as a zoom and not as a scroll.
pub(crate) fn wheel_zoom(ui: &egui::Ui, animate: bool) -> f64 {
    let opts = ui.ctx().options(|o| o.input_options);
    ui.input(|i| (f64::from(i.smooth_scroll_delta.y) / 200.0).exp() * f64::from(crate::animation::zoom_delta(i, &opts, animate)))
}

/// The object at pixel (`x`, `y`): a line or a text within `reach` pixels before the face it is
/// drawn on, which is all around it.
fn picked_near(f: &Frame, scene: &Scene, (x, y): (f64, f64), reach: f64) -> Option<cadcraft_doc::Handle> {
    let r = reach.ceil() as i64;
    let mut near: Vec<(i64, cadcraft_doc::Handle)> = Vec::new();
    for (dx, dy) in (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))) {
        let (px, py) = (x as i64 + dx, y as i64 + dy);
        let Some(h) = u32::try_from(px).ok().zip(u32::try_from(py).ok()).and_then(|(px, py)| f.picked(px, py)) else { continue };
        let d = dx * dx + dy * dy;
        match near.iter_mut().find(|n| n.1 == h) {
            Some(n) => n.0 = n.0.min(d),
            None => near.push((d, h)),
        }
    }
    near.sort_unstable();
    let faced: std::collections::HashSet<_> = scene.tris.iter().map(|t| t.handle).collect();
    near.iter().find(|n| !faced.contains(&n.1)).or(near.first()).map(|n| n.1)
}

/// The selected objects in the selection colour, half and half with their shading.
fn highlight(f: &mut Frame, sel: &[cadcraft_doc::Handle], hi: egui::Color32) {
    if sel.is_empty() {
        return;
    }
    for (px, h) in f.rgba.as_chunks_mut::<4>().0.iter_mut().zip(&f.pick) {
        if h.is_some_and(|h| sel.contains(&h)) {
            px[3] = 255;
            for (c, t) in px.iter_mut().zip([hi.r(), hi.g(), hi.b()]) {
                *c = ((u16::from(*c) + u16::from(t)) / 2) as u8;
            }
        }
    }
}

/// The second of two objects that go through one another; the first takes the selection colour.
const ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 140, 40);

/// Two objects over the picture, whatever hides them, each shaded in its colour.
fn show_through(f: &mut Frame, scene: &Scene, cam: &Camera, two: [(Key, egui::Color32); 2]) {
    let [mut one, other] = two.map(|((storey, part), ink)| {
        let mut s = scene.only(storey, part);
        for t in &mut s.tris {
            (t.rgb, t.finish) = (Rgb(ink.r(), ink.g(), ink.b()), 0);
        }
        s
    });
    one.tris.extend(other.tris);
    let own = render_styled(&one, cam, f.width, f.height, Rgb(0, 0, 0), Style::ShadedEdges);
    for ((px, mine), is) in f.rgba.as_chunks_mut::<4>().0.iter_mut().zip(own.rgba.as_chunks::<4>().0).zip(&own.pick) {
        if is.is_some() {
            *px = [mine[0], mine[1], mine[2], 255];
        }
    }
}

/// The drawing area as last shown: where, from which camera, at which size in pixels.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub rect: Rect,
    pub cam: Camera,
    pub size: [u32; 2],
    pub ppp: f64,
}

impl Shown {
    /// Where world point `p` shows (`None`: behind the eye).
    pub fn screen(&self, p: Vec3) -> Option<Pos2> {
        let (x, y) = self.cam.project(p, self.size[0], self.size[1])?;
        Some(self.rect.min + vec2((x / self.ppp) as f32, (y / self.ppp) as f32))
    }
}

/// The part of the world segment from `a` to `b` in front of the eye, on screen.
fn segment(v: &Shown, a: Vec3, b: Vec3) -> Option<[Pos2; 2]> {
    let (mut a, mut b) = (a, b);
    if v.cam.fov > 0.0 {
        let (eye, _) = v.cam.ray(0.0, 0.0, v.size[0], v.size[1]);
        let (back, ..) = v.cam.axes();
        let depth = |p: Vec3| (eye - p).dot(back);
        let near = depth(v.cam.target) * 0.02;
        let (da, db) = (depth(a), depth(b));
        if da < near && db < near {
            return None;
        }
        if da < near {
            a = a + (b - a) * ((near - da) / (db - da));
        } else if db < near {
            b = b + (a - b) * ((near - db) / (da - db));
        }
    }
    Some([v.screen(a)?, v.screen(b)?]).filter(|s| s.iter().all(|p| p.x.is_finite() && p.y.is_finite()))
}

/// The lines of a grid `minor` apart that cross the view on the plane of `u`: each with whether
/// it is one of every `every`. None on a plane seen edge on.
fn grid_lines(v: &Shown, u: &cadcraft_engine::ucs::UcsFrame, unit: f64, every: i64) -> Vec<(Vec3, Vec3, bool)> {
    let (back, ..) = v.cam.axes();
    let tilt = u.z().dot(back).abs();
    let (w, h) = (f64::from(v.size[0]), f64::from(v.size[1]));
    if tilt < 0.03 || !v.cam.scale.is_finite() || v.cam.scale <= 0.0 {
        return Vec::new();
    }
    let local = |p: Vec3| Vec2::new((p - u.origin).dot(u.x), (p - u.origin).dot(u.y));
    // What of the plane shows: the corners of the view; in perspective, which may see its
    // horizon, the ground about what is looked at.
    let persp = v.cam.fov > 0.0;
    let corners = if persp {
        let c = local(v.cam.target);
        let r = 2.0 * w.hypot(h) / v.cam.scale;
        vec![c - Vec2::new(r, r), c + Vec2::new(r, r)]
    } else {
        let at = |x, y| v.cam.on_plane_through(x, y, v.size[0], v.size[1], u.origin, u.z());
        [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].iter().filter_map(|&(x, y)| at(x, y)).map(local).collect()
    };
    let b = cadcraft_geom::Bounds2::from_points(corners);
    // As in the plan view: coarser while lines would crowd.
    let mut minor = unit.max(1e-12);
    for _ in 0..40 {
        if minor * v.cam.scale * tilt >= (if persp { 16.0 } else { 8.0 }) * v.ppp {
            break;
        }
        minor *= 5.0;
    }
    let span = |lo: f64, hi: f64| {
        let (a, b) = ((lo / minor).floor() as i64, (hi / minor).ceil() as i64);
        b.checked_sub(a).filter(|n| (0..2000).contains(n)).map(|_| a..=b)
    };
    let (Some(xs), Some(ys)) = (span(b.min.x, b.max.x), span(b.min.y, b.max.y)) else { return Vec::new() };
    let world = |x: f64, y: f64| u.origin + u.x * x + u.y * y;
    let every = every.max(1);
    let across = xs.map(|i| (world(i as f64 * minor, b.min.y), world(i as f64 * minor, b.max.y), i % every == 0));
    let along = ys.map(|j| (world(b.min.x, j as f64 * minor), world(b.max.x, j as f64 * minor), j % every == 0));
    across.chain(along).collect()
}

/// The colour of the height axis: the theme has none, the plan view needs only X and Y.
fn axis_z(tk: &Tokens) -> egui::Color32 {
    tk.accent.gamma_multiply(0.6)
}

/// Where nothing is drawn the ground shows through; with `faces`, through what has that colour
/// too (the faces of a drawing).
fn clear_background(f: &mut Frame, faces: Option<egui::Color32>) {
    for (px, h) in f.rgba.as_chunks_mut::<4>().0.iter_mut().zip(&f.pick) {
        if h.is_none() || faces.is_some_and(|c| px[..3] == [c.r(), c.g(), c.b()]) {
            px[3] = 0;
        }
    }
}

/// The ground, the model's picture over it, and the axis icon.
fn picture(app: &CadApp, painter: &egui::Painter, v: &Shown, u: &cadcraft_engine::ucs::UcsFrame, tex: Option<egui::TextureId>) {
    painter.rect_filled(v.rect, 0.0, Tokens::get().canvas);
    ground(app, painter, v, u);
    if let Some(t) = tex {
        painter.image(t, v.rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
    if app.session.ucsicon_bits() & 1 != 0 {
        axes_icon(painter, v.rect, &v.cam);
    }
}

/// Under the model: the grid on the work plane (the ground, or the façade; GRIDMODE) and the
/// world's X, Y and Z axes.
fn ground(app: &CadApp, painter: &egui::Painter, v: &Shown, u: &cadcraft_engine::ucs::UcsFrame) {
    let tk = Tokens::get();
    let s = app.session.drafting_settings();
    if s.gridmode {
        let unit = if s.gridunit.x == 0.0 { s.snapunit.x } else { s.gridunit.x };
        let mut lines = grid_lines(v, u, unit, i64::from(s.gridmajor));
        // The main lines over the others.
        lines.sort_by_key(|l| l.2);
        painter.extend(lines.into_iter().filter_map(|(a, b, major)| {
            let ink = if major { tk.grid_major } else { tk.grid_minor };
            Some(egui::Shape::line_segment(segment(v, a, b)?, egui::Stroke::new(1.0, ink)))
        }));
    }
    let far = v.cam.target.len() + 2.0 * f64::from(v.size[0]).hypot(f64::from(v.size[1])) / v.cam.scale;
    for (d, ink) in [(Vec3::new(1.0, 0.0, 0.0), tk.axis_x), (Vec3::new(0.0, 1.0, 0.0), tk.axis_y), (Vec3::Z, axis_z(&tk))] {
        // The height axis goes up from the ground.
        let from = if d.z > 0.0 { Vec3::new(0.0, 0.0, 0.0) } else { d * -far };
        if let Some(seg) = segment(v, from, d * far) {
            painter.line_segment(seg, egui::Stroke::new(1.0, ink));
        }
    }
}

/// The world's axes as the camera sees them, in the view's lower left corner.
fn axes_icon(painter: &egui::Painter, rect: Rect, cam: &Camera) {
    const ARM: f32 = 44.0;
    let tk = Tokens::get();
    let (_, right, up) = cam.axes();
    let o = pos2(rect.left() + 66.0, rect.bottom() - 66.0);
    // The canvas colour under it, for it to read over the realistic style's light ground.
    painter.circle_filled(o, ARM + 18.0, tk.canvas.gamma_multiply(0.7));
    for (d, name) in [(Vec3::new(1.0, 0.0, 0.0), "X"), (Vec3::new(0.0, 1.0, 0.0), "Y"), (Vec3::Z, "Z")] {
        let on = vec2(d.dot(right) as f32, -d.dot(up) as f32);
        // An axis along the view is a point.
        if on.length() < 0.15 {
            continue;
        }
        painter.line_segment([o, o + on * ARM], egui::Stroke::new(1.5, tk.canvas_ink));
        painter.text(o + on * ARM + on.normalized() * 9.0, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(13.0), tk.canvas_ink);
    }
}

/// Where the pointer aims at a point prompt.
struct Aim {
    world: Vec3,
    /// The point it snapped to.
    snap: Option<Snap3>,
    /// The polar direction it follows, radians from the plane's X.
    polar: Option<f64>,
}

/// Most edges drawn for objects being moved.
const MAX_GHOST: usize = 20_000;

/// Where MOVE, COPY, ROTATE or MIRROR would put a point with `at` as its second point, from `base`; `None` for other commands, and for
/// ROTATE and MIRROR on the ground, whose own preview is right there.
fn moves(id: &str, u: &cadcraft_engine::ucs::UcsFrame, local: bool, base: Vec3, at: Vec3) -> Option<Box<dyn Fn(Vec3) -> Vec3>> {
    let (o, n, d) = (*u, u.z(), at - base);
    let (dx, dy) = (d.dot(u.x), d.dot(u.y));
    let len = dx.hypot(dy);
    // A point in the plane's axes about `base`, turned as `f` says, and back.
    let about = move |p: Vec3, f: &dyn Fn(f64, f64) -> (f64, f64)| {
        let q = p - base;
        let (x, y) = f(q.dot(o.x), q.dot(o.y));
        base + o.x * x + o.y * y + n * q.dot(n)
    };
    match id {
        "move" | "copy" => Some(Box::new(move |p| p + d)),
        "rotate" if local && len > 0.0 => {
            let (c, s) = (dx / len, dy / len);
            Some(Box::new(move |p| about(p, &|x, y| (x * c - y * s, x * s + y * c))))
        }
        "mirror" if local && len > 0.0 => {
            let (c, s) = ((dx * dx - dy * dy) / (len * len), 2.0 * dx * dy / (len * len));
            Some(Box::new(move |p| about(p, &|x, y| (x * c + y * s, x * s - y * c))))
        }
        _ => None,
    }
}

/// At a prompt, with the pointer aiming at `aim` (in the coordinates of the work plane when
/// `local`): what the command would draw with it, a cross where the point is, the mark of the snap
/// and how far it is from the base point.
fn pointer_aids(
    app: &CadApp,
    ui: &egui::Ui,
    v: &Shown,
    (u, local): (&cadcraft_engine::ucs::UcsFrame, bool),
    aim: &Aim,
    base: Option<Vec3>,
    scene: &Scene,
) {
    let p = app.session.cursor;
    use cadcraft_doc::Prim;
    let z = if u.is_planar() { u.origin.z } else { 0.0 };
    let at3 = |q: Vec2| if local { u.origin + u.x * q.x + u.y * q.y } else { q.to3(z) };
    let tol = 0.5 * v.ppp / v.cam.scale;
    let mut runs = Vec::new();
    let id = app.session.running.as_ref().map(|r| r.id.split('.').next().unwrap_or_default().to_string()).unwrap_or_default();
    let ghost = base.and_then(|b| moves(&id, u, local, b, aim.world));
    if let Some(put) = &ghost {
        // What is moved, as it stands in space and not as the plan has it.
        let ink = egui::Stroke::new(1.0, Tokens::get().accent);
        let sel: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
        let segs = scene.segs.iter().filter(|s| sel.contains(&s.handle)).take(MAX_GHOST);
        ui.painter_at(v.rect).extend(segs.filter_map(|s| Some(egui::Shape::line_segment(segment(v, put(s.a), put(s.b))?, ink))));
        if let Some(line) = base.and_then(|b| segment(v, b, aim.world)) {
            ui.painter_at(v.rect).line_segment(line, ink);
        }
    }
    for e in if ghost.is_some() { Vec::new() } else { app.session.preview(p) } {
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
    // The accent shows on the shading and on the background alike.
    let ink = Tokens::get().accent;
    let painter = ui.painter_at(v.rect);
    // The cross stands where the point is in space, whatever the command takes of it.
    let r = 6.0 * v.ppp / v.cam.scale;
    for arm in [u.x * r, u.y * r] {
        if let Some(seg) = segment(v, aim.world - arm, aim.world + arm) {
            painter.line_segment(seg, egui::Stroke::new(1.0, ink));
        }
    }
    if let Some(b) = base {
        let l = u.to_ucs3(aim.world) - u.to_ucs3(b);
        if let (Some(from), Some(to)) = (v.screen(b), v.screen(aim.world))
            && from.distance(to) > 2.0
        {
            if aim.polar.is_some() {
                painter.extend(egui::Shape::dotted_line(&[from, to + (to - from).normalized() * v.rect.width()], Tokens::get().snap, 6.0, 1.0));
            }
            let far = cadcraft_engine::units::format_distance(l.xy().len(), 2, 4);
            let angle = (l.y.atan2(l.x).to_degrees().round() as i64).rem_euclid(360);
            // Beside the pointer, clear of the snap's own name.
            crate::canvas::canvas_tooltip(&painter, to + vec2(16.0, -26.0), &format!("{far} < {angle}°"));
        }
    }
    if let Some(s) = aim.snap
        && let Some(at) = v.screen(s.at)
    {
        let hit = cadcraft_engine::snap::SnapHit {
            point: s.at.xy(),
            mode: s.mode,
            name: cadcraft_engine::pointmod::snap_name(s.mode),
            viewport: None,
            deferred: None,
            source: None,
        };
        crate::canvas::snap_marker(&painter, at, &hit);
    }
    for run in runs {
        if let Some(pts) = run.iter().map(|q| v.screen(at3(*q))).collect::<Option<Vec<Pos2>>>().filter(|pts| pts.len() >= 2) {
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, ink)));
        }
    }
}

/// In a façade, the outline of the door, window or device the running command would place on the
/// wall under the pointer, with its settings as they are now.
fn placer_outline(app: &CadApp, ui: &egui::Ui, v: &Shown, scene: &Scene, at: Pos2, running: &str, u: &cadcraft_engine::ucs::UcsFrame) {
    let id = running.split('.').next().unwrap_or_default();
    if !cadcraft_engine::cmd::workplane::PLACERS.contains(&id) {
        return;
    }
    let (x, y) = (f64::from(at.x - v.rect.min.x) * v.ppp, f64::from(at.y - v.rect.min.y) * v.ppp);
    let (o, d) = v.cam.ray(x, y, v.size[0], v.size[1]);
    let (Ok(doc), Some((k, t))) = (app.session.doc(), scene.hit(o, d, true)) else { return };
    let mm = cadcraft_doc::HvacUnits::of(doc).mm_per_unit.max(1e-12);
    let floor = doc.entity(t.handle).map_or(0.0, |e| cadcraft_3d_render::floor_of(doc, e));
    let w = o + d * k;
    let (wide, z0, z1) = if id == "openingadd" {
        let last = &app.session.last_used.opening;
        let (width, height, _) = last.size_mm();
        // As it will be placed: a window centred on the click, a door on the floor.
        let z0 = if last.kind == cadcraft_doc::OpeningKind::Window { (w.z - height / mm / 2.0).max(floor) } else { floor };
        (width / mm, z0, z0 + height / mm)
    } else {
        let half = DEVICE_MM / mm / 2.0;
        (2.0 * half, w.z.max(floor) - half, w.z.max(floor) + half)
    };
    let corner = |side: f64, z: f64| {
        let p = w + u.x * (side * wide / 2.0);
        v.screen(Vec3::new(p.x, p.y, z))
    };
    if let Some(pts) =
        [corner(-1.0, z0), corner(1.0, z0), corner(1.0, z1), corner(-1.0, z1), corner(-1.0, z0)].into_iter().collect::<Option<Vec<Pos2>>>()
    {
        ui.painter_at(v.rect).add(egui::Shape::line(pts, egui::Stroke::new(2.0, Tokens::get().accent)));
    }
}

/// The side of the square shown for a device about to be placed, mm: a socket's plate.
const DEVICE_MM: f64 = 80.0;

/// The façade's plane `u` moved onto the wall under pixel (`x`, `y`), when a face square to the
/// view is there.
fn on_wall(
    scene: &Scene,
    cam: &Camera,
    x: f64,
    y: f64,
    size: [u32; 2],
    u: &cadcraft_engine::ucs::UcsFrame,
) -> Option<cadcraft_engine::ucs::UcsFrame> {
    let (o, d) = cam.ray(x, y, size[0], size[1]);
    let (k, t) = scene.hit(o, d, true)?;
    let [a, b, c] = t.p;
    let n = (b - a).cross(c - a).normalized();
    let z = u.z();
    if n.dot(z).abs() < 0.9 {
        return None;
    }
    let hit = o + d * k;
    Some(u.with_origin(u.origin + z * (hit - u.origin).dot(z)))
}

/// The grips of the selected doors, windows and devices.
fn grips_of(app: &CadApp) -> Vec<FacadeGrip> {
    let Ok(d) = app.session.doc() else { return Vec::new() };
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit.max(1e-12);
    let mut out = Vec::new();
    for h in app.session.selection().into_iter().take(50) {
        let Some(e) = d.entity(h) else { continue };
        let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { continue };
        let floor = cadcraft_3d_render::floor_of(d, e);
        let base = Vec3::new(i.insert.x, i.insert.y, floor);
        let along = Vec3::new(i.rotation.cos(), i.rotation.sin(), 0.0);
        let g = |kind, at, upm, sill| FacadeGrip { h, kind, at, base, along, upm, sill };
        if let Some(op) = cadcraft_doc::opening_of(e) {
            let upm = op.units.to_units(1.0);
            let (hw, z0, z1) = (op.width_mm * upm / 2.0, op.sill_mm * upm, (op.sill_mm + op.height_mm) * upm);
            let mid = base + Vec3::Z * ((z0 + z1) / 2.0);
            out.extend([
                g(GripKind::Slide, mid, upm, z0),
                g(GripKind::Width, mid + along * hw, upm, z0),
                g(GripKind::Width, mid - along * hw, upm, z0),
                g(GripKind::Height, base + Vec3::Z * z1, upm, z0),
            ]);
            if op.kind == cadcraft_doc::OpeningKind::Window {
                out.push(g(GripKind::Sill, base + Vec3::Z * z0, upm, z0));
            }
        } else if let Some(dv) = cadcraft_doc::device_of(e) {
            out.push(g(GripKind::Fit, base + Vec3::Z * (dv.height_mm / mm), 1.0 / mm, 0.0));
        }
    }
    out
}

/// In a façade, the selected doors, windows and devices' grips: drawn, and dragged to change
/// them. Returns the commands the drop asks for.
fn facade_grips(
    m: &mut Main,
    app: &CadApp,
    ui: &egui::Ui,
    resp: &egui::Response,
    v: &Shown,
    u: &cadcraft_engine::ucs::UcsFrame,
) -> Vec<(&'static str, Value)> {
    let tk = Tokens::get();
    let grips = grips_of(app);
    let pointer = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(p) = pointer
    {
        m.hot = grips
            .iter()
            .filter_map(|g| Some((g, v.screen(g.at)?.distance(p))))
            .filter(|(_, d)| *d <= APERTURE)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(g, _)| *g);
    }
    let painter = ui.painter_at(v.rect);
    for g in &grips {
        if let Some(c) = v.screen(g.at) {
            painter.rect_filled(Rect::from_center_size(c, vec2(9.0, 9.0)), 0.0, tk.grip);
        }
    }
    let Some(hot) = m.hot else { return Vec::new() };
    let Some(p) = pointer else { return Vec::new() };
    if resp.dragged() {
        painter.rect_filled(Rect::from_center_size(p, vec2(9.0, 9.0)), 0.0, tk.grip_hot);
        if let Some(c) = v.screen(hot.at) {
            painter.line_segment([c, p], egui::Stroke::new(1.0, tk.grip_hot));
        }
        return Vec::new();
    }
    m.hot = None;
    let (x, y) = (f64::from(p.x - v.rect.min.x) * v.ppp, f64::from(p.y - v.rect.min.y) * v.ppp);
    let Some(w) = v.cam.on_plane_through(x, y, v.size[0], v.size[1], hot.at, u.z()) else { return Vec::new() };
    let h = json!(hot.h.hex());
    let mm = |units: f64| units / hot.upm.max(1e-12);
    // The height above the floor of its level.
    let z = w.z - hot.base.z;
    match hot.kind {
        GripKind::Slide => vec![("grip.move", json!({"handle": h, "index": 0, "to": [w.x, w.y]}))],
        GripKind::Width => vec![("openingedit", json!({"handle": h, "width": mm(2.0 * (w - hot.base).dot(hot.along).abs())}))],
        GripKind::Sill => vec![("openingedit", json!({"handle": h, "sill": mm(z.max(0.0))}))],
        GripKind::Height => vec![("openingedit", json!({"handle": h, "height": mm(z - hot.sill)}))],
        GripKind::Fit => vec![("devicefit", json!({"handle": h, "to": [w.x, w.y], "height": mm(z.max(0.0))}))],
    }
}

/// What a frame of the 3D view asks for, done once the view's lock is let go.
struct Acts {
    edits: Vec<(&'static str, Value)>,
    plane: Option<cadcraft_engine::ucs::UcsFrame>,
    look: Option<Value>,
    input: Option<Input>,
    named: Option<(cadcraft_doc::Handle, Option<Vec2>)>,
    pick: Option<cadcraft_doc::Handle>,
    shift: bool,
}

fn apply(app: &mut CadApp, Acts { edits, plane, look, input, named, pick, shift }: Acts) {
    for (id, params) in edits {
        if let Err(e) = app.run(id, params) {
            app.session.echo(e);
            break;
        }
    }
    if let Some(f) = plane
        && let Err(e) = app.session.set_ucs(f, "")
    {
        app.session.echo(e.to_string());
    }
    if let Some(params) = look
        && let Err(e) = app.run("ui.view3d.look", params)
    {
        app.session.echo(e);
    }
    if let Some((h, at)) = named
        && let Err(e) = app.session.input_object(h, at)
    {
        app.session.echo(e.to_string());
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
}

/// The one line selected, its two ends in plan.
fn selected_line(app: &CadApp) -> Option<(Vec2, Vec2)> {
    let sel = app.session.selection();
    let [h] = sel[..] else { return None };
    match &app.session.doc().ok()?.entity(h)?.kind {
        cadcraft_doc::EntityKind::Line(l) => Some((l.a.xy(), l.b.xy())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_hour_is_read_as_people_write_it() {
        assert_eq!(
            ["14:30", "14h30", "14,5", "14.5", "14h", "x"].map(clock_hour),
            [Some(14.5), Some(14.5), Some(14.5), Some(14.5), Some(14.0), None]
        );
    }

    /// The grid covers the view on the ground and in a façade, never with crowded or endless
    /// lines, and is left out on a plane seen edge on.
    #[test]
    fn the_grid_covers_the_view_on_its_plane() {
        use cadcraft_engine::ucs::UcsFrame;
        let ground = UcsFrame::WORLD;
        let facade = UcsFrame { origin: Vec3::new(0.0, 0.0, 0.0), x: Vec3::new(1.0, 0.0, 0.0), y: Vec3::Z };
        let size = [800, 600];
        for (u, yaw, pitch, fov) in
            [(ground, -45.0, 35.264, 0.0), (ground, -90.0, 90.0, 0.0), (facade, -90.0, 0.0, 0.0), (ground, -45.0, 10.0, PERSPECTIVE_FOV)]
        {
            for scale in [1e-3, 0.1, 50.0] {
                let cam = Camera { yaw, pitch, scale, fov, target: Vec3::new(5.0, 3.0, 0.0) };
                let v = Shown { rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)), cam, size, ppp: 1.0 };
                let lines = grid_lines(&v, &u, 10.0, 5);
                assert!(lines.len() < 2000 && lines.iter().any(|l| l.2) && lines.iter().any(|l| !l.2), "{yaw} {pitch} {scale}: {}", lines.len());
                assert!(lines.iter().all(|(a, b, _)| (*a - u.origin).dot(u.z()).abs() < 1e-3 && (*a - *b).len() > 0.0));
                assert!(lines.iter().any(|(a, b, _)| segment(&v, *a, *b).is_some()));
            }
        }
        let edge = Shown {
            rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
            cam: Camera { yaw: -90.0, pitch: 0.0, ..Camera::default() },
            size,
            ppp: 1.0,
        };
        assert!(grid_lines(&edge, &ground, 10.0, 5).is_empty());
    }

    /// The 3D view goes to what a zoom of the plan names, with some of the building around it, and does not move for an object it does not show.
    #[test]
    fn a_zoom_of_the_plan_is_followed() {
        let mut d = cadcraft_doc::Drawing::new_metric();
        let mut line = |x: f64| {
            let l = cadcraft_doc::Line { a: Vec3::new(x, 0.0, 0.0), b: Vec3::new(x + 100.0, 0.0, 0.0) };
            d.add(&cadcraft_doc::Space::Model, cadcraft_doc::Common::default(), cadcraft_doc::EntityKind::Line(l)).unwrap()
        };
        let (_, far) = (line(0.0), line(90_000.0));
        let (scene, size) = (Scene::of_model(&d), [800, 600]);
        let whole = Camera::fit(&scene, -45.0, 35.264, size[0], size[1]);
        let asked = |p: Value| Zoom::of("zoom", &p, Vec::new);
        let near = asked(json!({"mode": "object", "handles": [far.hex()]})).unwrap().follow(&scene, whole, size);
        assert!((near.target - Vec3::new(90_050.0, 0.0, 0.0)).len() < 1.0 && near.scale > whole.scale);
        assert!(near.scale * 100.0 < 400.0, "not the object alone");
        assert_eq!((near.yaw, near.pitch), (whole.yaw, whole.pitch));
        assert_eq!(Zoom::Objects(vec![cadcraft_doc::Handle(0xFFFF)]).follow(&scene, near, size), near);
        assert_eq!(Zoom::of("zoom.extents", &Value::Null, Vec::new).unwrap().follow(&scene, near, size).scale, whole.scale);
        assert!(asked(Value::Null).is_none() && asked(json!({"mode": "window"})).is_none());
    }

    /// On a wall, ROTATE and MIRROR show the objects turned in the wall's own plane, and MOVE
    /// goes where the pointer is, whatever the height.
    #[test]
    fn what_is_moved_is_shown_in_its_plane() {
        let u = cadcraft_engine::ucs::UcsFrame { origin: Vec3::new(0.0, 5.0, 0.0), x: Vec3::new(1.0, 0.0, 0.0), y: Vec3::Z };
        let (b, p) = (Vec3::new(10.0, 5.0, 10.0), Vec3::new(14.0, 5.0, 10.0));
        let put = |id: &str, at: Vec3| moves(id, &u, true, b, at).unwrap()(p);
        assert!((put("rotate", b + Vec3::Z) - (b + Vec3::Z * 4.0)).len() < 1e-9);
        assert!((put("mirror", b + Vec3::Z) - (b - Vec3::new(4.0, 0.0, 0.0))).len() < 1e-9);
        assert!((put("move", b + Vec3::Z) - (p + Vec3::Z)).len() < 1e-9);
        assert!(moves("line", &u, true, b, p).is_none() && moves("rotate", &u, false, b, p).is_none());
    }
}
