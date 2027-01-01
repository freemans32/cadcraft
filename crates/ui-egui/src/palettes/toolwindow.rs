//! The window a tool has behind its "i": every setting of what it draws next, on the left; on the right its ready models, the object in the round, from above
//! and in the takeoff, as it is set; and a button to draw it. The settings are those of the session (RAILSETUP, FENCESETUP, PERGOLASETUP…), asked with the rows of the
//! Properties palette: the window keeps none of its own.

use cadcraft_doc::{
    AccessKind, CURTAIN_BAR_MM, CURTAIN_GLASS_MM, CURTAIN_SOLID_MM, CeilingBuild, CeilingDrop, CeilingHatch, CeilingInsulation, CeilingKind,
    CeilingLayer, CeilingParams, CurtainFill, CurtainGlazing, CurtainParams, EntityKind, FenceBase, FenceMasonry, FenceParams, FencePart,
    FencePostKind, FrameModel, FrameParams, HvacPiece, HvacUnits, PergolaParams, RackMount, RackParams, RailFill, RailParams, RoofKind, RoofParams,
    SoffitFinish, SoffitKind, WalkAccess, WalkKind, WalkParams, WalkSupport, WorkFinish, WorkQuantity, gutter_profile,
};
use cadcraft_geom::{Vec2, Vec3};
use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use serde_json::json;

use super::objects::Action;
use super::scene::{self, DOWN, GRASS, Scene, Skin, finish_colour};
use super::{ceilprops, curtainprops, rackprops};
use super::{fenceprops, frameprops, hvachelp, objects, railprops, walkprops};
use crate::CadApp;
use crate::theme::Tokens;

const SETTINGS: f32 = 330.0;
/// A ready model: its picture and its name.
pub(super) const CARD: egui::Vec2 = vec2(122.0, 106.0);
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

const ROOF: Tool = Tool {
    label: "Roof",
    setup: "roofsetup",
    draw: "roofadd",
    button: "Draw this roof",
    hint: "Click the corners of the walls, then press Enter; or Walls, then a click in the room.",
};
const FRAME: Tool = Tool {
    label: "Roof Frame",
    setup: "roofframesetup",
    draw: "roofframeadd",
    button: "Draw this roof frame",
    hint: "One click under a roof, or in a rectangular room; or Points, for three points.",
};

const WALKWAY: Tool = Tool {
    label: "Walkway",
    setup: "walkwaysetup",
    draw: "walkwayadd",
    button: "Draw this walkway",
    hint: "Click the corners of its floor, then press Enter; or Middle line, to click the points of its middle.",
};
const CROSSOVER: Tool = Tool {
    label: "Crossover",
    setup: "crossoversetup",
    draw: "crossoveradd",
    button: "Draw this crossover",
    hint: "One click on the duct, the pipe or the cable tray to go over: its height comes from it.",
};
const PLATFORM: Tool = Tool {
    label: "Platform",
    setup: "platformsetup",
    draw: "platformadd",
    button: "Draw this platform",
    hint: "Click its corners, then press Enter; or Unit, then a click on a unit.",
};
const ACCESS: Tool = Tool {
    label: "Walkway Access",
    setup: "walkwayaccesssetup",
    draw: "walkwayaccess",
    button: "Put this way up",
    hint: "One click on the edge of a walkway, a crossover or a platform.",
};

const CEILING: Tool = Tool {
    label: "Ceiling",
    setup: "ceilingsetup",
    draw: "ceilingadd",
    button: "Draw this ceiling",
    hint: "Click the corners of the room, then press Enter; or Walls, then a click in the room.",
};
const SOFFIT: Tool = Tool {
    label: "Soffit",
    setup: "soffitsetup",
    draw: "soffitadd",
    button: "Draw this soffit",
    hint: "Click the corners of the part to line, then press Enter.",
};
const CASING: Tool = Tool {
    label: "Ceiling Casing",
    setup: "ceilingcasingsetup",
    draw: "ceilingcasing",
    button: "Put this casing",
    hint: "One click on the duct to box in, its height comes from it; or Points, to trace the casing.",
};
const HATCH: Tool = Tool {
    label: "Ceiling Hatch",
    setup: "ceilinghatchsetup",
    draw: "ceilinghatch",
    button: "Put this hatch",
    hint: "One click on a ceiling for each hatch, then press Enter.",
};
const CURTAIN: Tool = Tool {
    label: "Curtain Wall",
    setup: "curtainsetup",
    draw: "curtainadd",
    button: "Draw this curtain wall",
    hint: "Click the points of the façade, then press Enter; Tab changes the side its frame is on.",
};
const RACK: Tool = Tool {
    label: "Rail Support",
    setup: "railsupportsetup",
    draw: "railsupportadd",
    button: "Draw these supports",
    hint: "Click the first support on the runs, then the last one; or press Enter for one alone.",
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
    } else if hvachelp::asked(ctx, ROOF.label) {
        let r = cadcraft_engine::cmd::roof_sample(&app.session.last_used.design);
        show(app, ctx, &ROOF, |ui, bad| objects::roof_section(ui, &[], &r, bad), |ui| roof_pictures(ui, &r));
    } else if hvachelp::asked(ctx, FRAME.label) {
        let f = cadcraft_engine::cmd::frame_sample(&app.session);
        show(app, ctx, &FRAME, |ui, bad| frameprops::section(ui, &[], &f, bad), |ui| frame_pictures(ui, &f));
    } else if let Some(tool) = [&WALKWAY, &CROSSOVER, &PLATFORM].into_iter().find(|t| hvachelp::asked(ctx, t.label)) {
        let d = &app.session.last_used.design;
        let w = match tool.draw {
            "crossoveradd" => &d.crossover,
            "platformadd" => &d.platform,
            _ => &d.walkway,
        }
        .clone();
        let models: Vec<String> = app.session.last_used.walk_models.iter().map(|m| m.0.clone()).collect();
        let settings = |ui: &mut egui::Ui, bad: &mut Option<String>| {
            walkprops::follow(ui, models.clone());
            walkprops::section(ui, &[], &w, bad)
        };
        show(app, ctx, tool, settings, |ui| walk_pictures(ui, tool, &w));
    } else if hvachelp::asked(ctx, ACCESS.label) {
        let x = app.session.last_used.design.access.clone();
        show(app, ctx, &ACCESS, |ui, bad| walkprops::access_section(ui, &x, bad), |ui| access_pictures(ui, &x));
    } else {
        return show_lining(app, ctx);
    }
    true
}

/// The same for the ceilings, the curtain wall and the rail supports.
fn show_lining(app: &mut CadApp, ctx: &egui::Context) -> bool {
    use cadcraft_engine::cmd::{ceiling_sample, rack_sample, soffit_sample};
    let d = &app.session.last_used.design;
    if hvachelp::asked(ctx, CEILING.label) {
        let c = ceiling_sample(d, false);
        show(app, ctx, &CEILING, |ui, bad| objects::ceiling_section(ui, &[], &c, bad), |ui| ceiling_pictures(ui, &c));
    } else if hvachelp::asked(ctx, SOFFIT.label) {
        let c = soffit_sample(d);
        show(app, ctx, &SOFFIT, |ui, bad| objects::ceiling_section(ui, &[], &c, bad), |ui| soffit_pictures(ui, &c));
    } else if hvachelp::asked(ctx, CASING.label) {
        let (c, gap, drop) = (ceiling_sample(d, true), d.casing_gap_mm, d.casing_drop_mm);
        show(app, ctx, &CASING, |ui, bad| ceilprops::casing_rows(ui, (gap, drop), bad), |ui| casing_pictures(ui, &c, (gap, drop)));
    } else if hvachelp::asked(ctx, HATCH.label) {
        let (c, mm) = (ceiling_sample(d, true), d.hatch_mm);
        show(app, ctx, &HATCH, |ui, bad| ceilprops::hatch_rows(ui, mm, bad), |ui| hatch_pictures(ui, &c, mm));
    } else if hvachelp::asked(ctx, CURTAIN.label) {
        let c = d.curtain.clone();
        show(app, ctx, &CURTAIN, |ui, bad| curtainprops::section(ui, &[], &c, bad), |ui| curtain_pictures(ui, &c));
    } else if hvachelp::asked(ctx, RACK.label) {
        let r = rack_sample(&app.session);
        show(app, ctx, &RACK, |ui, bad| rackprops::section(ui, &[], &r, bad), |ui| rack_pictures(ui, &r));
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
fn round(ui: &mut egui::Ui, tool: &Tool, of: &impl std::fmt::Debug, front: f64, scene: impl FnOnce() -> Scene) {
    let id = egui::Id::unique(("tool_turn", tool.label));
    // What is seen from the room is shown from below.
    let first = if matches!(tool.draw, "soffitadd" | "ceilingcasing" | "ceilinghatch") { -25.0 } else { DOWN };
    let (mut turn, mut down) = ui.data(|d| d.get_temp::<(f64, f64)>(id)).unwrap_or((TURN, first));
    let width = ui.available_width() - 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width * 0.46).clamp(170.0, 330.0)), Sense::drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("The object as it is set; drag it to turn it")));
    turn = (turn + f64::from(resp.drag_delta().x) * 0.5 + 180.0).rem_euclid(360.0) - 180.0;
    down = (down + f64::from(resp.drag_delta().y) * 0.3).clamp(-40.0, 80.0);
    resp.on_hover_cursor(egui::CursorIcon::Grab);
    scene::show(ui, r, id, of, (turn + front, down), scene);
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 130.0;
        for (name, v, range) in
            [(crate::tl!("Turn the view (°)"), &mut turn, -180.0..=180.0), (crate::tl!("Seen from above (°)"), &mut down, -40.0..=80.0)]
        {
            let label = ui.label(name);
            ui.add(egui::Slider::new(v, range).fixed_decimals(0)).labelled_by(label.id);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (turn, down)));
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
                l.mass_kg = sum(l.mass_kg, q.mass_kg);
            }
            None => lines.push(q),
        }
    }
    ui.strong(title);
    egui::Grid::new("tool_takeoff").num_columns(5).striped(true).spacing(vec2(24.0, 4.0)).show(ui, |ui| {
        for q in lines {
            ui.label(crate::i18n::t(&q.item));
            ui.label(q.count.map_or(String::new(), |n| n.to_string()));
            ui.label(q.length_m.map_or(String::new(), |v| format!("{v:.2} m")));
            ui.label(q.area_m2.map_or(String::new(), |v| format!("{v:.2} m²")));
            ui.label(q.mass_kg.map_or(String::new(), |v| format!("{v:.0} kg")));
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

/// A line of the takeoff of `tool`.
fn line(tool: &Tool, item: &str, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>) -> WorkQuantity {
    WorkQuantity { object: tool.label.into(), item: item.into(), detail: String::new(), count, length_m, area_m2, mass_kg: None }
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
    round(ui, tool, of, front, scene);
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
            scene::show(ui, r, egui::Id::unique(("fence_card", id)), &m, (0.0, DOWN), || fence_scene(&m, false));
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
            scene::show(ui, place, egui::Id::unique(("rail_card", id)), &m, (0.0, DOWN), || rail_scene(&m, false));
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
            scene::show(ui, r, egui::Id::unique(("pergola_card", id)), &m, (TURN + 180.0, DOWN), || pergola_scene(&m, false));
        },
    );
    let n = g.count();
    let list = vec![
        line(&PERGOLA, "Posts", Some(n.posts), None, None),
        line(&PERGOLA, "Beams", None, Some(n.beam_m), None),
        line(&PERGOLA, "Blades", Some(n.blades), Some(n.blade_m), None),
        line(&PERGOLA, "Area covered", None, None, Some(n.area_m2)),
    ];
    let shown = PergolaParams { show_label: false, ..g.clone() };
    views(ui, &PERGOLA, (g, 180.0), || pergola_scene(g, true), &shown.generate().unwrap_or_default(), list);
    chosen.map(|id| (PERGOLA.setup, json!({ "attached": id == "attached" })))
}

fn roof_scene(r: &RoofParams, whole: bool) -> Scene {
    const TILES: Color32 = Color32::from_rgb(0x9c, 0x5f, 0x4a);
    const IRON: Color32 = Color32::from_rgb(0x2e, 0x30, 0x33);
    let mut s = Scene::default();
    let (eaves, terms, k) = (r.elevation_mm, r.height_terms(), r.units.mm_per_unit);
    let height = |p: Vec2| terms.iter().map(|t| t.0.dot(p) + t.1).fold(f64::MAX, f64::min);
    for (i, a) in r.outline.iter().enumerate() {
        let b = r.outline[(i + 1) % r.outline.len()];
        // A gable goes up to the middle of its wall.
        let foot = if whole { 0.0 } else { eaves - 1500.0 };
        let top = [b, a.mid(b), *a].map(|p| (p * k).to3(height(p).max(eaves)));
        let ring = [(*a * k).to3(foot), (b * k).to3(foot), top[0], top[1], top[2]];
        s.prism(&ring, ((b - *a).normalized().perp() * 200.0).to3(0.0), RENDER, Skin::Solid);
    }
    for slope in r.slopes() {
        s.flat(&slope.iter().map(|p| *p + Vec3::new(0.0, 0.0, 80.0)).collect::<Vec<_>>(), &[], 70.0, TILES, Skin::Solid);
    }
    let (w, none) = (r.works(), cadcraft_doc::RoofTrim::default());
    let t = r.trim.as_ref().unwrap_or(&none);
    if let Some(g) = &t.gutters {
        let fill = hex(&g.colour);
        for q in &w.gutters {
            let line: Vec<Vec3> = gutter_profile(g.shape, q.girth_mm).iter().map(|(x, z)| q.a + (q.out * *x).to3(*z)).collect();
            s.sheet(&line, q.b - q.a, fill);
        }
        for p in &w.pipes {
            p.points.windows(2).for_each(|v| s.tube(v[0], v[1], p.size_mm, !g.square_pipes, fill));
            if let Some(foot) = p.points.last().filter(|_| p.shoe_mm > 0.0) {
                s.tube(*foot, *foot + Vec3::new(0.0, 0.0, p.shoe_mm), p.size_mm + 16.0, !g.square_pipes, IRON);
            }
        }
    }
    if let Some(b) = &t.boards {
        w.boards.iter().for_each(|q| s.prism(&q.outline, (q.out * q.thick_mm).to3(0.0), hex(&b.colour), Skin::Solid));
    }
    if let Some(f) = &t.soffit {
        w.soffits.iter().for_each(|q| s.prism(&q.outline, Vec3::new(0.0, 0.0, 8.0), hex(&f.finish.colour), Skin::Solid));
    }
    if whole {
        let (low, high) = r.outline.iter().fold((r.outline[0], r.outline[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let (low, high) = (low * k - Vec2::new(1500.0, 1500.0), high * k + Vec2::new(1500.0, 1500.0));
        s.ground(&[low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)].map(|p| p.to3(-5.0)), GRASS);
        s.person(Vec3::new(2500.0, -900.0, 0.0));
    }
    s
}

fn roof_pictures(ui: &mut egui::Ui, r: &RoofParams) -> Action {
    const KINDS: [(&str, &str); 3] = [("gable", "Gable"), ("hip", "Hip"), ("shed", "Shed")];
    let chosen = cards(
        ui,
        &KINDS,
        |id| RoofKind::parse(id) == Some(r.kind),
        |ui, place, id| {
            let m = RoofParams { kind: RoofKind::parse(id).unwrap_or(r.kind), trim: None, ..r.clone() };
            scene::show(ui, place, egui::Id::unique(("roof_card", id)), &m, (TURN + 20.0, DOWN), || roof_scene(&m, false));
        },
    );
    let mut list = vec![line(&ROOF, "Roof", None, None, Some(r.count().area_m2))];
    list.extend(r.trim_quantities());
    let shown = RoofParams { show_label: false, ..r.clone() };
    views(ui, &ROOF, (r, 0.0), || roof_scene(r, true), &shown.generate().unwrap_or_default(), list);
    chosen.map(|id| (ROOF.setup, json!({ "kind": id })))
}

fn frame_scene(f: &FrameParams, whole: bool) -> Scene {
    let mut s = Scene::default();
    let steel = f.model.steel();
    // One truss is enough to know a model by.
    for p in f.pieces().iter().filter(|p| whole || p.truss == Some(0)) {
        s.framing(p, finish_colour(if p.size.is_steel() { WorkFinish::Galvanised } else { WorkFinish::Wood }));
    }
    let first = f.built_trusses().first().copied().unwrap_or_default();
    for h in f.haunches().iter().filter(|h| whole || (h[0].x - first).abs() < 1.0) {
        s.flat(h, &[], f.haunch_mm(), finish_colour(WorkFinish::Galvanised), Skin::Solid);
    }
    let (long, span) = (f.length_mm, f.span_mm);
    let foot = if steel { 0.0 } else { f.elevation_mm - 2600.0 };
    if !whole {
        return s;
    }
    if !steel {
        for y in [0.0, span] {
            s.block(Vec3::new(long / 2.0, y, foot), Vec2::new(1.0, 0.0), (long + 200.0, 200.0, 2600.0), RENDER);
        }
    }
    let room = 1500.0;
    let ground = [(-room, -room), (long + room, -room), (long + room, span + room), (-room, span + room)];
    s.ground(&ground.map(|(x, y)| Vec3::new(x, y, foot - 5.0)), GRASS);
    s.person(Vec3::new(long * 0.3, -900.0, foot));
    s
}

fn frame_pictures(ui: &mut egui::Ui, f: &FrameParams) -> Action {
    let chosen = cards(
        ui,
        FrameModel::ALL,
        |id| FrameModel::parse(id) == Some(f.model),
        |ui, r, id| {
            let mut m = f.clone();
            if let Some(model) = FrameModel::parse(id) {
                m.take_model(model);
            }
            scene::show(ui, r, egui::Id::unique(("frame_card", id)), &m, (90.0, 0.0), || {
                let mut m = m.clone();
                // The smallest sections show as well what it is.
                let _ = m.choose_sections();
                frame_scene(&m, false)
            });
        },
    );
    let study = frameprops::study(ui, f, true);
    if let Some(st) = &study {
        let text = crate::tf!("The most used section is at {used} % of its strength.", used = format!("{:.0}", st.worst() * 100.0));
        frameprops::note(ui, if st.holds() { text } else { format!("⚠ {text}") }, !st.holds());
    }
    let parts = f.quantities(study.as_ref());
    let wood: f64 = parts.iter().map(|q| q.volume_m3).sum();
    let list = parts
        .into_iter()
        .map(|q| WorkQuantity {
            mass_kg: (q.mass_kg > 0.0).then_some(q.mass_kg),
            ..line(&FRAME, &format!("{} {}", crate::i18n::t(&q.part), q.section), Some(q.count), (q.length_m > 0.0).then_some(q.length_m), None)
        })
        .collect();
    let shown = FrameParams { show_label: false, ..f.clone() };
    views(ui, &FRAME, (f, 0.0), || frame_scene(f, true), &shown.generate().unwrap_or_default(), list);
    if wood > 0.0 {
        ui.label(crate::tf!("Timber of this example: {volume} m³", volume = format!("{wood:.2}")));
    }
    chosen.map(|id| (FRAME.setup, json!({ "model": id })))
}

fn walk_scene(w: &WalkParams, whole: bool) -> Scene {
    const DUCT: Color32 = Color32::from_rgb(0x8f, 0xa9, 0xc0);
    let mut s = Scene::default();
    let m = w.metalwork();
    s.metalwork(&m);
    let foot = w.elevation_mm;
    if let Some(top) = w.over_mm {
        // The duct it goes over, square to it.
        let (a, b) = (w.path.first().copied().unwrap_or_default(), w.path.last().copied().unwrap_or_default());
        s.block(
            a.mid(b).to3(foot + 100.0),
            Vec2::new(0.0, 1.0),
            (w.width_mm + 1600.0, (a.dist(b) - 300.0).max(200.0), (top - 100.0).max(50.0)),
            DUCT,
        );
    }
    if !whole {
        return s;
    }
    let all = m.bars.iter().flat_map(|b| [b.a, b.b]).chain(m.plates.iter().flat_map(|p| p.outline.iter().copied())).map(|p| p.xy());
    let (low, high) = all.fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| (a.min(p), b.max(p)));
    if low.x < high.x {
        let (low, high) = (low - Vec2::new(900.0, 900.0), high + Vec2::new(900.0, 900.0));
        s.ground(&[low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)].map(|p| p.to3(foot - 5.0)), GRASS);
        s.person(Vec3::new(low.x + 1900.0, low.y + 400.0, foot));
    }
    s
}

fn walk_pictures(ui: &mut egui::Ui, tool: &Tool, w: &WalkParams) -> Action {
    let chosen = cards(
        ui,
        WalkSupport::ALL,
        |id| WalkSupport::parse(id) == Some(w.support),
        |ui, r, id| {
            // A short length of it, without its ways up, shows what holds it.
            let m = WalkParams {
                kind: WalkKind::Walkway,
                path: vec![Vec2::ZERO, Vec2::new(2400.0, 0.0)],
                support: WalkSupport::parse(id).unwrap_or(w.support),
                accesses: Vec::new(),
                over_mm: None,
                ..w.clone()
            };
            scene::show(ui, r, egui::Id::unique(("walk_card", id)), &m, (TURN, DOWN), || walk_scene(&m, false));
        },
    );
    let shown = WalkParams { show_label: false, ..w.clone() };
    views(ui, tool, (w, 0.0), || walk_scene(w, true), &shown.generate().unwrap_or_default(), w.quantities());
    chosen.map(|id| (tool.setup, json!({ "support": id })))
}

fn access_pictures(ui: &mut egui::Ui, x: &WalkAccess) -> Action {
    let corners = [(0.0, 0.0), (1800.0, 0.0), (1800.0, 1400.0), (0.0, 1400.0)];
    let on = |x: &WalkAccess| {
        let path = corners.map(|(x, y)| Vec2::new(x, y)).to_vec();
        WalkParams {
            accesses: vec![WalkAccess { edge: "side1".into(), at: 0.5, ..x.clone() }],
            ..WalkParams::new("PA", WalkKind::Platform, path, HvacUnits::default())
        }
    };
    let chosen = cards(
        ui,
        AccessKind::ALL,
        |id| AccessKind::parse(id) == Some(x.kind),
        |ui, r, id| {
            let m = AccessKind::parse(id).filter(|k| *k != x.kind).map_or_else(|| on(x), |k| on(&WalkAccess::new(k, "side1")));
            scene::show(ui, r, egui::Id::unique(("access_card", id)), &m, (TURN, DOWN), || walk_scene(&m, false));
        },
    );
    let w = on(x);
    let shown = WalkParams { show_label: false, ..w.clone() };
    views(ui, &ACCESS, (&w, 0.0), || walk_scene(&w, true), &shown.generate().unwrap_or_default(), w.quantities());
    chosen.map(|id| (ACCESS.setup, json!({ "kind": id })))
}

/// A ceiling, seen from above as from the room; its insulation covers a part only, and shows what it lies on.
fn ceiling_scene(c: &CeilingParams) -> Scene {
    const STEEL: Color32 = Color32::from_rgb(0xa9, 0xb0, 0xb6);
    let mut s = Scene::default();
    let low = c.elevation_mm;
    let at = |ring: &[Vec2], z: f64| ring.iter().map(|p| p.to3(z)).collect::<Vec<_>>();
    let bar = |s: &mut Scene, (a, b): (Vec2, Vec2), z: f64, (wide, high): (f64, f64), fill: Color32| {
        if a.dist(b) > 1.0 {
            s.block(a.mid(b).to3(z), (b - a).normalized(), (a.dist(b), wide, high), fill);
        }
    };
    let Some(b) = &c.build else {
        let (thick, fill, line) = match &c.lining {
            Some(f) => (10.0, hex(&f.colour), (5.0, 13.0, hex(&f.colour).lerp_to_gamma(Color32::BLACK, 0.45))),
            None => (15.0, Color32::from_rgb(0xea, 0xe8, 0xe2), (24.0, 38.0, STEEL)),
        };
        s.flat(&at(&c.outline, low + thick), &[], thick, fill, Skin::Solid);
        for p in c.generate().unwrap_or_default() {
            if let EntityKind::Line(l) = &p.kind {
                bar(&mut s, (l.a.xy(), l.b.xy()), low - 2.0, (line.0, line.1), line.2);
            }
        }
        return s;
    };
    let w = c.works();
    let face = match b.kind {
        CeilingKind::Panelling => hex(&b.panelling.colour),
        CeilingKind::Plaster => RENDER,
        _ => hex(b.board.colour()),
    };
    let holes: Vec<Vec<Vec3>> = w.hatches.iter().map(|h| at(h, low + b.lining_mm())).collect();
    s.flat(&at(&c.outline, low + b.lining_mm()), &holes, b.lining_mm(), face, Skin::Solid);
    if b.kind == CeilingKind::Panelling {
        for j in &w.joints {
            bar(&mut s, *j, low - 2.0, (5.0, 4.0), face.lerp_to_gamma(Color32::BLACK, 0.45));
        }
    }
    let wood = b.kind == CeilingKind::Panelling;
    for (p, q) in &w.members {
        let fill = if wood { finish_colour(WorkFinish::Wood) } else { STEEL };
        bar(&mut s, (p.xy(), q.xy()), p.z - w.member_mm.1 / 2.0, w.member_mm, fill);
    }
    for (p, q) in &w.hangers {
        s.tube(*p, *q, 8.0, true, STEEL);
    }
    let (from, to) = c.outline.iter().fold((c.outline[0], c.outline[0]), |(a, b), p| (a.min(*p), b.max(*p)));
    for (layer, z0, z1) in &w.layers {
        let (part, fill) = match layer {
            CeilingLayer::Vapour => (0.45, Color32::from_rgb(0x8f, 0xb8, 0xd6)),
            CeilingLayer::Insulation => (0.55, wool(b.insulation)),
            CeilingLayer::Boards | CeilingLayer::Framework => continue,
        };
        let x = from.x + (to.x - from.x) * part;
        s.prism(
            &[Vec2::new(x, from.y), Vec2::new(to.x, from.y), to, Vec2::new(x, to.y)].map(|p| p.to3(*z0)),
            Vec3::new(0.0, 0.0, z1 - z0),
            fill,
            Skin::Solid,
        );
    }
    for (ring, under, top) in &w.drops {
        s.prism(&at(ring, *under), Vec3::new(0.0, 0.0, top - under), face, Skin::Solid);
    }
    for h in &w.hatches {
        let mid = h[0].mid(h[2]);
        let inner = h.map(|p| mid + (p - mid) * 0.9);
        s.flat(&at(h, low + b.lining_mm()), &[at(&inner, low + b.lining_mm())], b.lining_mm() + 6.0, STEEL, Skin::Solid);
        s.flat(&at(&inner, low + b.lining_mm()), &[], b.lining_mm() + 2.0, Color32::from_rgb(0xf6, 0xf6, 0xf4), Skin::Solid);
    }
    s
}

fn wool(i: CeilingInsulation) -> Color32 {
    match i {
        CeilingInsulation::GlassWool | CeilingInsulation::BlownGlassWool => Color32::from_rgb(0xe2, 0xc4, 0x5c),
        CeilingInsulation::RockWool | CeilingInsulation::BlownRockWool => Color32::from_rgb(0xa8, 0x9f, 0x72),
        _ => Color32::from_rgb(0xb0, 0x8f, 0x68),
    }
}

/// The plan of a ceiling without its name, and what it takes.
fn ceiling_views(ui: &mut egui::Ui, tool: &Tool, c: &CeilingParams, scene: impl FnOnce() -> Scene, list: Vec<WorkQuantity>) {
    let shown = CeilingParams { show_label: false, ..c.clone() };
    views(ui, tool, (c, 0.0), scene, &shown.generate().unwrap_or_default(), list);
}

fn ceiling_pictures(ui: &mut egui::Ui, c: &CeilingParams) -> Action {
    let now = c.build.as_ref().map_or(CeilingKind::Tiles, |b| b.kind);
    let chosen = cards(
        ui,
        CeilingKind::ALL,
        |id| CeilingKind::parse(id) == Some(now),
        |ui, r, id| {
            let mut m = CeilingParams::new("FP", c.outline.clone(), c.units);
            m.build =
                CeilingKind::parse(id).filter(|k| *k != CeilingKind::Tiles).map(|kind| CeilingBuild { kind, ..c.build.clone().unwrap_or_default() });
            m.settle();
            scene::show(ui, r, egui::Id::unique(("ceiling_card", id)), &m, (TURN, 30.0), || ceiling_scene(&m));
        },
    );
    let mut list = Vec::new();
    if c.tiled() {
        let n = c.tiles();
        list.push(line(&CEILING, "Tiles", Some(n.whole + n.cut), None, Some(n.area_m2)));
    }
    list.extend(c.build_quantities());
    ceiling_views(ui, &CEILING, c, || ceiling_scene(c), list);
    chosen.map(|id| (CEILING.setup, json!({ "ceilingKind": id })))
}

fn soffit_pictures(ui: &mut egui::Ui, c: &CeilingParams) -> Action {
    let now = c.lining.clone().unwrap_or_default();
    let chosen = cards(
        ui,
        SoffitKind::ALL,
        |id| SoffitKind::parse(id) == Some(now.kind),
        |ui, r, id| {
            let mut m = c.clone();
            let kind = SoffitKind::parse(id).unwrap_or(now.kind);
            let colour = if kind == now.kind { now.colour.clone() } else { kind.usual_colour().into() };
            m.line_with(SoffitFinish { kind, colour, ..now.clone() });
            scene::show(ui, r, egui::Id::unique(("soffit_card", id)), &m, (TURN, -35.0), || ceiling_scene(&m));
        },
    );
    ceiling_views(ui, &SOFFIT, c, || ceiling_scene(c), now.quantities(SOFFIT.label, c.tiles().area_m2, 0.0));
    chosen.map(|id| (SOFFIT.setup, json!({ "soffitKind": id })))
}

/// A casing round the end of a duct that goes on under the ceiling.
fn casing_pictures(ui: &mut egui::Ui, c: &CeilingParams, (gap, drop): (f64, f64)) -> Action {
    const DUCT_MM: f64 = 250.0;
    let mut c = c.clone();
    let (half, mid) = (DUCT_MM / 2.0 + gap, 1500.0);
    if let Some(b) = &mut c.build {
        let outline = [(0.0, mid - half), (2600.0, mid - half), (2600.0, mid + half), (0.0, mid + half)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        b.drops = vec![CeilingDrop { outline, drop_mm: drop }];
    }
    let scene = || {
        let mut s = ceiling_scene(&c);
        let z = c.elevation_mm - drop + gap + DUCT_MM / 2.0;
        s.tube(Vec3::new(2000.0, mid, z), Vec3::new(4400.0, mid, z), DUCT_MM, true, finish_colour(WorkFinish::Galvanised));
        s
    };
    ceiling_views(ui, &CASING, &c, scene, c.build_quantities());
    None
}

fn hatch_pictures(ui: &mut egui::Ui, c: &CeilingParams, mm: f64) -> Action {
    const SIDES: [(&str, &str); 4] = [("400", "400 x 400 mm"), ("500", "500 x 500 mm"), ("600", "600 x 600 mm"), ("800", "800 x 800 mm")];
    let with = |size_mm: f64| {
        let mut c = c.clone();
        if let Some(b) = &mut c.build {
            b.hatches = vec![CeilingHatch { at: Vec2::new(1400.0, 1400.0), size_mm }];
        }
        c
    };
    let size = |id: &str| id.parse::<f64>().unwrap_or(mm);
    let chosen = cards(
        ui,
        &SIDES,
        |id| (size(id) - mm).abs() < 0.5,
        |ui, r, id| {
            let m = with(size(id));
            scene::show(ui, r, egui::Id::unique(("hatch_card", id)), &m, (TURN, -40.0), || ceiling_scene(&m));
        },
    );
    let c = with(mm);
    ceiling_views(ui, &HATCH, &c, || ceiling_scene(&c), c.build_quantities());
    chosen.map(|id| (HATCH.setup, json!({ "size": size(id) })))
}

fn curtain_scene(c: &CurtainParams, whole: bool) -> Scene {
    let mut s = Scene::default();
    let (w, frame, foot) = (c.build(), hex(&c.colour), c.elevation_mm);
    let (bar, half) = (CURTAIN_BAR_MM, CURTAIN_BAR_MM / 2.0);
    for m in &w.mullions {
        s.prism(&c.mullion_ring(m).map(|p| p.to3(foot)), Vec3::new(0.0, 0.0, c.height_mm), frame, Skin::Solid);
    }
    for r in &w.rails {
        s.block(r.a.mid(r.b).to3(foot + r.z_mm - half), (r.b - r.a).normalized(), (r.a.dist(r.b), c.depth_mm, bar), frame);
    }
    let glass = match c.glazing {
        CurtainGlazing::Clear => (Color32::from_rgb(0xa9, 0xd0, 0xe2), Skin::Glass),
        CurtainGlazing::Tinted => (Color32::from_rgb(0x3d, 0x55, 0x60), Skin::Glass),
        CurtainGlazing::Opal => (Color32::from_rgb(0xee, 0xf2, 0xf3), Skin::Solid),
        CurtainGlazing::Mirror => (Color32::from_rgb(0x8c, 0xa6, 0xb5), Skin::Solid),
    };
    let sash = frame.lerp_to_gamma(Color32::WHITE, 0.25);
    for p in &w.panels {
        let (z0, z1) = (foot + p.z0_mm, foot + p.z1_mm);
        let (thick, skin) = if p.fill == CurtainFill::Solid { (CURTAIN_SOLID_MM, (frame, Skin::Solid)) } else { (CURTAIN_GLASS_MM, glass) };
        s.upright((p.a, p.b), [z0; 2], [z1; 2], thick, skin);
        if matches!(p.fill, CurtainFill::Window | CurtainFill::Door) {
            // The frame of what opens, inside the one of the façade.
            let way = (p.b - p.a).normalized();
            let (a, b, t) = (p.a + way * half, p.b - way * half, 60.0);
            let deep = c.depth_mm * 0.7;
            for (a, b, z0, z1) in
                [(a, a + way * t, z0, z1), (b - way * t, b, z0, z1), (a, b, z0 + half, z0 + half + t), (a, b, z1 - half - t, z1 - half)]
            {
                s.upright((a, b), [z0; 2], [z1; 2], deep, (sash, Skin::Solid));
            }
        }
    }
    if whole {
        let all = c.path.iter().fold((c.path[0], c.path[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let (low, high) = (all.0 - Vec2::new(900.0, 900.0), all.1 + Vec2::new(900.0, 900.0));
        s.ground(&[low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)].map(|p| p.to3(foot - 5.0)), GRASS);
        let out = c.outward(Vec2::new(1.0, 0.0)) * 600.0;
        s.person((Vec2::new(4600.0, 0.0) + out).to3(foot));
    }
    s
}

/// The façade `c` filled as the ready model `id` is.
fn filled(c: &CurtainParams, id: &str) -> CurtainParams {
    let mut m = CurtainParams { cells: Vec::new(), ..c.clone() };
    let (bays, rows) = (m.modules().len(), m.levels().len() + 1);
    let row = |m: &mut CurtainParams, row: usize, fill| (0..bays).for_each(|b| m.set_cell(b, row, fill));
    if matches!(id, "foot" | "shop") {
        row(&mut m, 0, CurtainFill::Solid);
    }
    if id == "lights" {
        row(&mut m, rows - 1, CurtainFill::Window);
    }
    if matches!(id, "door" | "shop") {
        m.set_cell(1.min(bays.saturating_sub(1)), 0, CurtainFill::Door);
    }
    m
}

fn curtain_pictures(ui: &mut egui::Ui, c: &CurtainParams) -> Action {
    const MODELS: [(&str, &str); 5] = [
        ("glazed", "All glazed"),
        ("foot", "Solid foot row"),
        ("door", "With a door"),
        ("shop", "Solid foot row and a door"),
        ("lights", "Opening lights at the top"),
    ];
    let sorted = |c: &CurtainParams| {
        let mut all: Vec<_> = c.cells.iter().map(|x| (x.bay, x.row, x.fill.id())).collect();
        all.sort_unstable();
        all
    };
    let front = if c.outside_right { 0.0 } else { 180.0 };
    let now = sorted(c);
    let chosen = cards(
        ui,
        &MODELS,
        |id| sorted(&filled(c, id)) == now,
        |ui, r, id| {
            let straight = CurtainParams { path: vec![Vec2::ZERO, Vec2::new(4500.0, 0.0)], ..c.clone() };
            let m = filled(&straight, id);
            scene::show(ui, r, egui::Id::unique(("curtain_card", id)), &m, (TURN + front, DOWN), || curtain_scene(&m, false));
        },
    );
    let shown = CurtainParams { show_label: false, ..c.clone() };
    views(ui, &CURTAIN, (c, front), || curtain_scene(c, true), &shown.generate().unwrap_or_default(), c.quantities());
    chosen.map(|id| {
        let all = std::iter::once(json!({ "fill": "glazed" }));
        let one = filled(c, id).cells.into_iter().map(|x| json!({ "bay": x.bay + 1, "row": x.row + 1, "fill": x.fill.id() }));
        (CURTAIN.setup, json!({ "panels": all.chain(one).collect::<Vec<_>>() }))
    })
}

fn rack_scene(r: &RackParams, whole: bool) -> Scene {
    let mut s = Scene::default();
    s.metalwork(&r.metalwork());
    let (half, tops, long) = (r.span_mm / 2.0, r.tops_mm(), r.length_mm());
    let (a, b) = (-500.0, long + 500.0);
    let (low, high) = (tops.first().copied().unwrap_or(0.0), tops.last().copied().unwrap_or(0.0));
    if whole {
        // What lies on it: a duct and a pipe on each level.
        let step = if tops.len() > 1 { tops[1] - tops[0] } else { r.height_mm.max(400.0) };
        let duct = (r.span_mm * 0.45).min(step * 0.6).min(400.0);
        for z in &tops {
            s.tube(
                Vec3::new(a, -half * 0.4, z + duct / 2.0),
                Vec3::new(b, -half * 0.4, z + duct / 2.0),
                duct,
                true,
                finish_colour(WorkFinish::Galvanised),
            );
            let pipe = duct * 0.3;
            s.tube(
                Vec3::new(a, half * 0.55, z + pipe / 2.0),
                Vec3::new(b, half * 0.55, z + pipe / 2.0),
                pipe,
                true,
                Color32::from_rgb(0x3b, 0x3e, 0x42),
            );
        }
    }
    let plate = |y0: f64, y1: f64, z: f64| [(a, y0), (b, y0), (b, y1), (a, y1)].map(|(x, y)| Vec3::new(x, y, z));
    match r.mount {
        RackMount::Rods | RackMount::Rails => {
            s.flat(&plate(-half - 300.0, half + 300.0, r.elevation_mm + r.height_mm + 120.0), &[], 120.0, CONCRETE, Skin::Glass);
        }
        RackMount::Wall => {
            let y = if r.flip { half + 100.0 } else { -half - 100.0 };
            s.block(
                Vec3::new((a + b) / 2.0, y, low - r.span_mm.max(400.0)),
                Vec2::new(1.0, 0.0),
                (b - a, 200.0, high - low + r.span_mm.max(400.0) + 500.0),
                RENDER,
            );
        }
        RackMount::Floor => {
            s.ground(&plate(-half - 900.0, half + 900.0, r.elevation_mm - 5.0), GRASS);
            if whole {
                s.person(Vec3::new(long * 0.25, -half - 600.0, r.elevation_mm));
            }
        }
    }
    s
}

fn rack_pictures(ui: &mut egui::Ui, r: &RackParams) -> Action {
    // An arm is seen from the side away from its wall.
    let front = |r: &RackParams| if r.mount == RackMount::Wall && !r.flip { 180.0 } else { 0.0 };
    let chosen = cards(
        ui,
        RackMount::ALL,
        |id| RackMount::parse(id) == Some(r.mount),
        |ui, place, id| {
            let m = RackParams { mount: RackMount::parse(id).unwrap_or(r.mount), count: 1, ..r.clone() };
            scene::show(ui, place, egui::Id::unique(("rack_card", id)), &m, (TURN + 25.0 + front(&m), DOWN), || rack_scene(&m, false));
        },
    );
    let shown = RackParams { show_label: false, ..r.clone() };
    views(ui, &RACK, (r, front(r)), || rack_scene(r, true), &shown.generate().unwrap_or_default(), r.quantities());
    chosen.map(|id| (RACK.setup, json!({ "mount": id })))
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
        for (tool, card) in [
            (&FENCE, "Aluminium slats"),
            (&RAILING, "Glass"),
            (&PERGOLA, "Fixed to the building"),
            (&ROOF, "Hip"),
            (&FRAME, "Truss with a raised tie, for a loft"),
            (&WALKWAY, "Adjustable feet"),
            (&CROSSOVER, "Resting on its two ends"),
            (&PLATFORM, "Weighted feet"),
            (&ACCESS, "Ramp"),
            (&CEILING, "Plasterboard on furring"),
            (&SOFFIT, "Wood boards"),
            (&CASING, ""),
            (&HATCH, "800 x 800 mm"),
            (&CURTAIN, "Solid foot row and a door"),
            (&RACK, "On wall brackets"),
        ] {
            hvachelp::request(&h.ctx, tool.label);
            h.run_steps(4);
            if !card.is_empty() {
                h.get_by_role_and_label(egui::accesskit::Role::RadioButton, card).click();
            }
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
            while h.state().session.prompting() {
                h.state_mut().session.input(cadcraft_engine::Input::Cancel).unwrap();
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
