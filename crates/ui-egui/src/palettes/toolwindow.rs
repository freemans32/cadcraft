//! The window a tool has behind its "i": every setting of what it draws next, on the left; on the right its ready models, the object in the round, from above
//! and in the takeoff, as it is set; and a button to draw it. The settings are those of the session (RAILSETUP, FENCESETUP, PERGOLASETUP…), asked with the rows of the
//! Properties palette: the window keeps none of its own.

use cadcraft_doc::{
    EntityKind, FenceBase, FenceMasonry, FenceParams, FencePart, FencePostKind, HvacPiece, PergolaParams, RailFill, RailParams, WorkQuantity,
};
use cadcraft_geom::{Vec2, Vec3};
use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use serde_json::json;

use super::objects::Action;
use super::scene::{self, GRASS, Scene, Skin};
use super::{fenceprops, hvachelp, objects, railprops};
use crate::CadApp;
use crate::theme::Tokens;

const SETTINGS: f32 = 330.0;
/// A ready model: its picture and its name.
pub(super) const CARD: egui::Vec2 = vec2(122.0, 96.0);
const PLAN: Color32 = Color32::from_rgb(0x6f, 0xb1, 0xff);
const CONCRETE: Color32 = Color32::from_rgb(0xb4, 0xb2, 0xab);
const RENDER: Color32 = Color32::from_rgb(0xe4, 0xdd, 0xcd);
const STONE: Color32 = Color32::from_rgb(0xb8, 0xa4, 0x86);
/// How a picture is turned until it is turned by hand, degrees.
const TURN: f64 = 28.0;

/// A tool with such a window.
pub(super) struct Tool {
    /// Its name, which is the title and the page of help.
    pub label: &'static str,
    /// The command that sets it, and the one that draws.
    pub setup: &'static str,
    pub draw: &'static str,
    pub button: &'static str,
    pub hint: &'static str,
}

const FENCE: Tool = Tool {
    label: "Fence",
    setup: "fencesetup",
    draw: "fenceadd",
    button: "Draw this fence",
    hint: "Click its corners, then press Enter; a click on the first one closes it.",
};
const RAILING: Tool = Tool {
    label: "Railing",
    setup: "railsetup",
    draw: "railadd",
    button: "Draw this railing",
    hint: "Click the points of its path, then press Enter; or Slab, to go around one.",
};
const PERGOLA: Tool = Tool {
    label: "Pergola",
    setup: "pergolasetup",
    draw: "pergolaadd",
    button: "Draw this pergola",
    hint: "Click the two ends of its side along the building, then a point on its far side.",
};

/// Shows the window of the tool whose "i" was clicked; `false` when it has none, only a page of help.
pub(super) fn show_asked(app: &mut CadApp, ctx: &egui::Context) -> bool {
    if hvachelp::asked(ctx, super::gatewindow::TOOL.label) {
        super::gatewindow::show(app, ctx);
    } else if hvachelp::asked(ctx, FENCE.label) {
        let f = app.session.last_used.design.fence.clone();
        show(app, ctx, &FENCE, |ui, bad| fenceprops::section(ui, &[], &f, bad), |ui| fence_pictures(ui, &f));
    } else if hvachelp::asked(ctx, RAILING.label) {
        let r = app.session.last_used.design.rail.clone();
        show(app, ctx, &RAILING, |ui, bad| railprops::section(ui, &[], &r, bad), |ui| rail_pictures(ui, &r));
    } else if hvachelp::asked(ctx, PERGOLA.label) {
        let g = app.session.last_used.design.pergola.clone();
        show(app, ctx, &PERGOLA, |ui, bad| objects::pergola_section(ui, &[], &g, bad), |ui| pergola_pictures(ui, &g));
    } else {
        return false;
    }
    true
}

/// The window itself. What `settings` and `pictures` ask goes to the command that sets the tool, whatever command their rows name.
pub(super) fn show(
    app: &mut CadApp,
    ctx: &egui::Context,
    tool: &Tool,
    mut settings: impl FnMut(&mut egui::Ui, &mut Option<String>) -> Action,
    mut pictures: impl FnMut(&mut egui::Ui) -> Action,
) {
    let (mut open, mut draw) = (true, false);
    let (mut action, mut bad): (Action, Option<String>) = (None, None);
    let screen = ctx.content_rect().size();
    let size = vec2((screen.x - 40.0).clamp(360.0, 1080.0), (screen.y - 90.0).clamp(300.0, 860.0));
    egui::Window::new(crate::i18n::t(tool.label))
        .id(egui::Id::unique(("tool_window", tool.label)))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_height(size.y)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.set_width(size.x);
            let high = size.y - 46.0;
            // Side by side, or one under the other in a narrow window.
            if size.x > 2.0 * SETTINGS {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(SETTINGS);
                        scroll(ui, "tool_settings", high, |ui| action = settings(ui, &mut bad));
                    });
                    ui.vertical(|ui| scroll(ui, "tool_pictures", high, |ui| action = pictures(ui).or(action.take())));
                });
            } else {
                scroll(ui, "tool_all", high, |ui| {
                    action = pictures(ui);
                    action = settings(ui, &mut bad).or(action.take());
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                let text = egui::RichText::new(crate::i18n::t(tool.button)).strong().size(15.0);
                draw = ui.add(egui::Button::new(text).min_size(vec2(180.0, 30.0))).clicked();
                ui.label(crate::i18n::t(tool.hint));
            });
        });
    if let Some(e) = bad {
        app.session.echo(e);
    }
    if let Some((_, params)) = action
        && let Err(e) = app.run(tool.setup, params)
    {
        app.session.echo(e);
    }
    if draw {
        app.start(tool.draw);
    }
    if draw || !open {
        hvachelp::close(ctx);
        scene::forget(ctx);
    }
}

fn scroll(ui: &mut egui::Ui, id: &str, high: f32, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical().id_salt(id).max_height(high).auto_shrink([false, false]).show(ui, |ui| {
        ui.vertical(add);
    });
}

/// The steps of the help of `tool`.
pub(super) fn steps(ui: &mut egui::Ui, tool: &Tool) {
    ui.add_space(8.0);
    for (i, step) in hvachelp::steps(tool.label).iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{}.", i + 1));
            ui.label(crate::i18n::t(step));
        });
    }
}

/// Cards to choose from, each with its picture; the one clicked.
pub(super) fn cards(
    ui: &mut egui::Ui,
    items: &[(&'static str, &'static str)],
    on: impl Fn(&str) -> bool,
    picture: impl Fn(&egui::Ui, Rect, &'static str),
) -> Option<&'static str> {
    let t = Tokens::get();
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for &(id, name) in items {
            let (on, name) = (on(id), crate::i18n::t(name));
            let (r, resp) = ui.allocate_exact_size(CARD, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
            let p = ui.painter();
            let edge = if on || resp.has_focus() { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
            p.rect(r, 6.0, if resp.hovered() { t.control_hover } else { t.control }, edge, StrokeKind::Inside);
            let place = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(CARD.x - 10.0, 56.0));
            picture(ui, place, id);
            let text = p.layout(name.to_string(), egui::FontId::proportional(11.5), t.text, CARD.x - 10.0);
            p.galley(pos2(r.left() + 6.0, place.bottom() + 3.0), text, t.text);
            if on {
                // The colour of its edge is not the only sign.
                p.circle(pos2(r.right() - 11.0, r.top() + 11.0), 5.0, t.accent, Stroke::new(1.5, Color32::WHITE));
            }
            if resp.clicked() {
                chosen = Some(id);
            }
        }
    });
    ui.add_space(8.0);
    chosen
}

/// The object in the round, turned by dragging it or by the slider under it; `front` is how far its front is turned, degrees.
fn round(ui: &mut egui::Ui, of: &impl std::fmt::Debug, front: f64, scene: impl FnOnce() -> Scene) {
    let id = egui::Id::unique("tool_turn");
    let mut turn = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(TURN);
    let width = ui.available_width() - 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width * 0.46).clamp(170.0, 330.0)), Sense::drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("The object as it is set; drag it to turn it")));
    turn = (turn + f64::from(resp.drag_delta().x) * 0.5 + 180.0).rem_euclid(360.0) - 180.0;
    resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    scene::show(ui, r, id, of, turn + front, scene);
    ui.horizontal(|ui| {
        let label = ui.label(crate::tl!("Turn the view (°)"));
        ui.spacing_mut().slider_width = 220.0;
        ui.add(egui::Slider::new(&mut turn, -180.0..=180.0).fixed_decimals(0)).labelled_by(label.id);
    });
    ui.data_mut(|d| d.insert_temp(id, turn));
    ui.add_space(6.0);
}

/// The object as it will be on the plan.
fn plan(ui: &mut egui::Ui, pieces: &[HvacPiece]) {
    let width = ui.available_width() - 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width * 0.3).clamp(120.0, 210.0)), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("The object on the plan")));
    ui.painter().rect_filled(r, 4.0, Tokens::get().canvas);
    above(&ui.painter().with_clip_rect(r), r.shrink(12.0), pieces);
    ui.add_space(8.0);
}

/// What there is to buy: each part, how many and how much.
pub(super) fn takeoff(ui: &mut egui::Ui, title: &str, list: Vec<WorkQuantity>) {
    let mut lines: Vec<WorkQuantity> = Vec::new();
    let sum = |a: Option<f64>, b: Option<f64>| a.zip(b).map(|(a, b)| a + b).or(a).or(b);
    for q in list {
        match lines.iter_mut().find(|l| l.item == q.item) {
            Some(l) => {
                l.count = l.count.zip(q.count).map(|(a, b)| a + b);
                (l.length_m, l.area_m2) = (sum(l.length_m, q.length_m), sum(l.area_m2, q.area_m2));
            }
            None => lines.push(q),
        }
    }
    ui.strong(title);
    egui::Grid::new("tool_takeoff").num_columns(4).striped(true).spacing(vec2(24.0, 4.0)).show(ui, |ui| {
        for q in lines {
            ui.label(crate::i18n::t(&q.item));
            ui.label(q.count.map_or(String::new(), |n| n.to_string()));
            ui.label(q.length_m.map_or(String::new(), |v| format!("{v:.2} m")));
            ui.label(q.area_m2.map_or(String::new(), |v| format!("{v:.2} m²")));
            ui.end_row();
        }
    });
}

/// Pieces of a plan, as large as `r` lets them.
pub(super) fn above(p: &Painter, r: Rect, pieces: &[HvacPiece]) {
    let mut lines: Vec<(Vec<Vec2>, bool, bool)> = Vec::new();
    for q in pieces {
        match &q.kind {
            EntityKind::Line(l) => lines.push((vec![l.a.xy(), l.b.xy()], false, false)),
            EntityKind::LwPolyline(l) => {
                let mut pts = Vec::new();
                for (i, v) in l.vertices.iter().enumerate() {
                    pts.push(v.p);
                    if let Some((arc, forward)) = l.vertices.get(i + 1).and_then(|n| cadcraft_geom::bulge_to_arc(v.p, n.p, v.bulge)) {
                        let (from, sweep) = (arc.start, arc.sweep());
                        let mut bend: Vec<_> = (1..16).map(|k| Vec2::polar(arc.center, arc.radius, from + sweep * f64::from(k) / 16.0)).collect();
                        if !forward {
                            bend.reverse();
                        }
                        pts.extend(bend);
                    }
                }
                lines.push((pts, l.closed, false));
            }
            EntityKind::Hatch(h) => lines.extend(h.loops.iter().map(|l| (l.vertices.iter().map(|v| v.p).collect(), true, true))),
            _ => {}
        }
    }
    let all = || lines.iter().flat_map(|l| &l.0);
    let (low, high) = all().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), v| (a.min(*v), b.max(*v)));
    let k = (f64::from(r.width()) / (high.x - low.x).max(1.0)).min(f64::from(r.height()) / (high.y - low.y).max(1.0));
    let mid = low.mid(high);
    let at = |v: &Vec2| r.center() + vec2(((v.x - mid.x) * k) as f32, (-(v.y - mid.y) * k) as f32);
    for (pts, closed, filled) in &lines {
        let pts: Vec<Pos2> = pts.iter().map(at).collect();
        p.add(match (filled, closed) {
            (true, _) => Shape::convex_polygon(pts, PLAN.gamma_multiply(0.6), Stroke::NONE),
            (_, true) => Shape::closed_line(pts, Stroke::new(1.5, PLAN)),
            _ => Shape::line(pts, Stroke::new(1.0, PLAN.gamma_multiply(0.7))),
        });
    }
}

pub(super) fn hex(c: &str) -> Color32 {
    Color32::from_hex(c).unwrap_or(Color32::GRAY)
}

/// The round view, the plan, the takeoff and the steps, one under the other.
fn views(
    ui: &mut egui::Ui,
    tool: &Tool,
    (of, front): (&impl std::fmt::Debug, f64),
    scene: impl FnOnce() -> Scene,
    pieces: &[HvacPiece],
    list: Vec<WorkQuantity>,
) {
    round(ui, of, front, scene);
    plan(ui, pieces);
    takeoff(ui, crate::tl!("In the takeoff, for this example"), list);
    steps(ui, tool);
}

// ---------------------------------------------------------------------------------------------------------------
// The tools
// ---------------------------------------------------------------------------------------------------------------

/// A strip of ground along a path, `room` mm on each side.
fn strip(s: &mut Scene, path: &[Vec2], height: impl Fn(f64) -> f64, room: f64) {
    let mut from = 0.0;
    for w in path.windows(2) {
        let [a, b] = w else { continue };
        let long = a.dist(*b);
        let way = (*b - *a).normalized();
        let (out, ends) = (way.perp() * room, way * room);
        // A little under what stands on it.
        let (low, high) = (height(from) - 5.0, height(from + long) - 5.0);
        s.ground(&[(*a - ends - out).to3(low), (*b + ends - out).to3(high), (*b + ends + out).to3(high), (*a - ends + out).to3(low)], GRASS);
        from += long;
    }
}

fn fence_scene(f: &FenceParams, whole: bool) -> Scene {
    let mut s = Scene::default();
    let (fill, post) = (hex(&f.colour), hex(&f.post_colour));
    let masonry = if f.masonry == FenceMasonry::Stone { STONE } else { RENDER };
    strip(&mut s, &f.path, |at| f.ground_at(at), 700.0);
    let w = f.build();
    for p in &w.plates {
        let c = match p.part {
            FencePart::Plank => CONCRETE,
            FencePart::Wall => masonry,
            FencePart::Rail => fill.lerp_to_gamma(Color32::BLACK, 0.15),
            _ => fill,
        };
        s.upright((p.a, p.b), p.low_mm, p.high_mm, p.thick_mm, (c, Skin::Solid));
    }
    for m in &w.meshes {
        s.mesh((m.a, m.b), m.low_mm, m.high_mm, m.mesh_mm, fill);
    }
    for p in &w.posts {
        let c = if f.post == FencePostKind::Masonry { masonry } else { post };
        s.block(p.at.to3(p.foot_mm), p.dir, (p.side_mm, p.side_mm, p.top_mm - p.foot_mm), c);
        if f.cap {
            let side = p.side_mm + if f.post == FencePostKind::Masonry { 60.0 } else { 6.0 };
            s.block(
                p.at.to3(p.top_mm),
                p.dir,
                (side, side, if f.post == FencePostKind::Masonry { 50.0 } else { 12.0 }),
                c.lerp_to_gamma(Color32::BLACK, 0.2),
            );
        }
    }
    if whole {
        s.person(Vec3::new(1200.0, -600.0, f.ground_at(1200.0)));
    }
    s
}

fn fence_pictures(ui: &mut egui::Ui, f: &FenceParams) -> Action {
    let model = |id: &str| {
        let mut m = f.clone();
        m.set_model(id);
        m
    };
    let chosen = cards(
        ui,
        &cadcraft_doc::FENCE_MODELS,
        |id| model(id) == *f,
        |ui, r, id| {
            let mut m = FenceParams::new("C", vec![Vec2::ZERO, Vec2::new(2600.0, 0.0)], f.units);
            m.set_model(id);
            scene::show(ui, r, egui::Id::unique(("fence_card", id)), &m, 0.0, || fence_scene(&m, false));
        },
    );
    let shown = FenceParams { show_label: false, ..f.clone() };
    views(ui, &FENCE, (f, 0.0), || fence_scene(f, true), &shown.generate().unwrap_or_default(), f.quantities());
    if f.base == FenceBase::Wall {
        ui.label(crate::tl!("The foundation of the low wall is not in the takeoff."));
    }
    chosen.map(|id| (FENCE.setup, json!({ "model": id })))
}

fn rail_scene(r: &RailParams, whole: bool) -> Scene {
    let mut s = Scene::default();
    let foot = r.path_feet();
    if let [(a, low), .., (_, high)] = foot[..] {
        let (first, rise) = (low, high - low);
        let total = r.length_mm().max(1.0);
        strip(&mut s, &r.path, |at| first + rise * at / total, 400.0);
        if whole {
            s.person((a + Vec2::new(900.0, 260.0)).to3(first + rise * 900.0 / total));
        }
    }
    if let Some(w) = r.build() {
        s.metalwork(&w.work);
    }
    s
}

fn rail_pictures(ui: &mut egui::Ui, r: &RailParams) -> Action {
    let chosen = cards(
        ui,
        RailFill::ALL,
        |id| r.style.fill.id() == id,
        |ui, place, id| {
            let mut m = RailParams { path: vec![Vec2::ZERO, Vec2::new(1800.0, 0.0)], rise_mm: 0.0, elevation_mm: 0.0, ..r.clone() };
            if let Some(f) = RailFill::parse(id).filter(|f| *f != m.style.fill) {
                (m.style.fill, m.style.gap_mm) = (f, f.usual_gap_mm());
            }
            scene::show(ui, place, egui::Id::unique(("rail_card", id)), &m, 0.0, || rail_scene(&m, false));
        },
    );
    let shown = RailParams { show_label: false, ..r.clone() };
    views(ui, &RAILING, (r, 0.0), || rail_scene(r, true), &shown.generate().unwrap_or_default(), r.quantities());
    chosen.map(|id| (RAILING.setup, json!({ "fill": id })))
}

fn pergola_scene(g: &PergolaParams, whole: bool) -> Scene {
    const METAL: Color32 = Color32::from_rgb(0x4a, 0x50, 0x55);
    const BLADE: Color32 = Color32::from_rgb(0xd5, 0xd8, 0xd9);
    const X: Vec2 = Vec2 { x: 1.0, y: 0.0 };
    let mut s = Scene::default();
    let (w, d, post) = (g.width_mm, g.depth_mm, g.post_mm);
    let (foot, under, top) = (g.elevation_mm, g.elevation_mm + g.height_mm - g.beam_mm, g.elevation_mm + g.height_mm);
    let room = 500.0;
    let corners = [(-room, if g.attached { 0.0 } else { -room }), (w + room, 0.0), (w + room, d + room), (-room, d + room)];
    let near = corners[0].1;
    s.ground(&corners.map(|(x, y)| Vec3::new(x, if y == 0.0 { near } else { y }, foot - 5.0)), GRASS);
    if g.attached {
        s.block(Vec3::new(w / 2.0, -100.0, foot), X, (w + 2.0 * room, 200.0, g.height_mm + 400.0), RENDER);
    }
    for p in g.posts() {
        s.block(p.to3(foot), X, (post, post, under - foot), METAL);
    }
    for y in [post / 2.0, d - post / 2.0] {
        s.block(Vec3::new(w / 2.0, y, under), X, (w, post, g.beam_mm), METAL);
    }
    let spans = g.blade_spans();
    let across: Vec<f64> = spans.iter().map(|(a, _)| a - post / 2.0).chain(spans.last().map(|(_, b)| b + post / 2.0)).collect();
    for x in across {
        s.block(Vec3::new(x, d / 2.0, under), X, (post, d - 2.0 * post, g.beam_mm), METAL);
    }
    // A blade turns about its middle, in the middle of the frame.
    let (sin, cos) = g.blade_deg.to_radians().sin_cos();
    let (half, thick) = (g.blade_mm / 2.0, 12.0);
    let (flat, up) = (Vec3::new(0.0, cos * half, sin * half), Vec3::new(0.0, -sin * thick, cos * thick));
    for y in g.blade_axes() {
        for (a, b) in &spans {
            let [a, b] = [a, b].map(|x| Vec3::new(*x, y, (under + top) / 2.0));
            s.prism(&[a - flat, b - flat, b + flat, a + flat], up, BLADE, Skin::Solid);
        }
    }
    if whole {
        s.person(Vec3::new(w * 0.4, d * 0.6, foot));
    }
    s
}

fn pergola_pictures(ui: &mut egui::Ui, g: &PergolaParams) -> Action {
    const WAYS: [(&str, &str); 2] = [("free", "Free-standing"), ("attached", "Fixed to the building")];
    let chosen = cards(
        ui,
        &WAYS,
        |id| g.attached == (id == "attached"),
        |ui, r, id| {
            let m = PergolaParams { attached: id == "attached", ..g.clone() };
            scene::show(ui, r, egui::Id::unique(("pergola_card", id)), &m, TURN + 180.0, || pergola_scene(&m, false));
        },
    );
    let n = g.count();
    let line = |item: &str, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>| WorkQuantity {
        object: PERGOLA.label.into(),
        item: item.into(),
        detail: String::new(),
        count,
        length_m,
        area_m2,
        mass_kg: None,
    };
    let list = vec![
        line("Posts", Some(n.posts), None, None),
        line("Beams", None, Some(n.beam_m), None),
        line("Blades", Some(n.blades), Some(n.blade_m), None),
        line("Area covered", None, None, Some(n.area_m2)),
    ];
    let shown = PergolaParams { show_label: false, ..g.clone() };
    views(ui, &PERGOLA, (g, 180.0), || pergola_scene(g, true), &shown.generate().unwrap_or_default(), list);
    chosen.map(|id| (PERGOLA.setup, json!({ "attached": id == "attached" })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::Session;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Each window shows what is set, a click on a card sets it, and the button draws with those settings and closes the window.
    #[test]
    fn a_window_sets_the_next_object_and_draws_it() {
        let app = CadApp::new(Session::new(), Services::default());
        let mut h = Harness::builder().with_size(vec2(1200.0, 1500.0)).build_ui_state(
            |ui, app: &mut CadApp| {
                show_asked(app, ui.ctx());
            },
            app,
        );
        h.state_mut().run("new", json!({ "units": "metric" })).unwrap();
        h.state_mut().session.cmdline("INSUNITS").unwrap();
        h.state_mut().session.cmdline("4").unwrap();
        for (tool, card) in [(&FENCE, "Aluminium slats"), (&RAILING, "Glass"), (&PERGOLA, "Fixed to the building")] {
            hvachelp::request(&h.ctx, tool.label);
            h.run_steps(4);
            h.get_by_role_and_label(egui::accesskit::Role::RadioButton, card).click();
            h.run_steps(3);
            if let Some(dir) = std::env::var_os("CADCRAFT_HELP_SHOTS") {
                h.render().unwrap().save(std::path::Path::new(&dir).join(format!("window_{}.png", tool.draw))).unwrap();
            }
            h.get_by_label(tool.button).click();
            h.run_steps(3);
            assert!(h.state().session.prompting() && h.query_by_label(tool.button).is_none(), "{}", tool.label);
            for p in ["0,0", "6000,0", "6000,4000", ""] {
                if h.state().session.prompting() {
                    h.state_mut().session.cmdline(p).unwrap();
                }
            }
        }
        let d = h.state().session.doc().unwrap();
        let fence = d.model.iter().find_map(|e| cadcraft_doc::fence_of(e)).expect("a fence");
        let rail = d.model.iter().find_map(|e| cadcraft_doc::rail_of(e)).expect("a railing");
        let pergola = d.model.iter().find_map(|e| cadcraft_doc::pergola_of(e)).unwrap_or_else(|| panic!("{:?}", h.state().session.log));
        assert!(fence.infill == cadcraft_doc::FenceInfill::Slats && rail.style.fill == RailFill::Glass && pergola.attached);
        assert!(fence.path.len() == 3 && (pergola.width_mm - 6000.0).abs() < 1e-6);
    }
}
