//! The window of the gate tool, opened by its "i": the gate seen from the front and from above as it is set, the ready models, every setting, what there is to
//! buy, and a button to draw it. The settings are those of the next gate drawn (GATESETUP): the window keeps none of its own.

use cadcraft_doc::{GATE_MODELS, GateBox, GateParams, GatePart, GatePiece, GatePier, GateSpec, HvacUnits};
use egui::{Color32, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use serde_json::json;

use super::gateprops;
use super::objects::{Action, group};
use super::railprops::tick_row;
use super::toolwindow::{self, Tool, hex};
use crate::CadApp;
use crate::theme::Tokens;

/// The tool whose "i" it is.
pub(super) const TOOL: Tool = Tool {
    label: "Entrance Gate",
    setup: CMD,
    draw: "gateadd",
    button: "Draw this gate",
    hint: "Two clicks, one on each side of the way, then one on the side it opens to; or one click on a fence.",
};
const CMD: &str = "gatesetup";
const SKY: [Color32; 2] = [Color32::from_rgb(0xbf, 0xd3, 0xe0), Color32::from_rgb(0xee, 0xf2, 0xf3)];
const GROUND: Color32 = Color32::from_rgb(0x8c, 0x94, 0x80);
const PERSON: Color32 = Color32::from_rgb(0x6f, 0x7d, 0x88);

/// Shows the window.
pub(super) fn show(app: &mut CadApp, ctx: &egui::Context) {
    let (spec, own) = (app.session.last_used.design.gate.clone(), app.session.last_used.design.gate_own_look);
    toolwindow::show(app, ctx, &TOOL, |ui, bad| settings(ui, &spec, own, bad), |ui| pictures(ui, &spec));
}

fn settings(ui: &mut egui::Ui, g: &GateSpec, own: bool, bad: &mut Option<String>) -> Action {
    let mut action: Action = None;
    let a = &mut action;
    group(ui, "How it opens");
    gateprops::opening_rows(ui, CMD, &[], g, bad, a);
    gateprops::look_rows(ui, CMD, &[], g, bad, a);
    group(ui, "In a fence");
    tick_row(ui, (CMD, "Its own look", "ownLook"), &[], own, a);
    action
}

fn pictures(ui: &mut egui::Ui, g: &GateSpec) -> Action {
    let mut action = models(ui, g);
    let width = ui.available_width() - 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width * 0.42).clamp(150.0, 300.0)), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("The gate seen from the front")));
    front(&ui.painter().with_clip_rect(r), r, g, true);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let label = ui.label(crate::tl!("Drawn open (%)"));
        let mut open = g.open_pct;
        ui.spacing_mut().slider_width = 220.0;
        if ui.add(egui::Slider::new(&mut open, 0.0..=100.0).fixed_decimals(0)).labelled_by(label.id).changed() {
            action = Some((CMD, json!({ "open": open })));
        }
    });
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width * 0.3).clamp(120.0, 210.0)), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("The gate seen from above")));
    ui.painter().rect_filled(r, 4.0, Tokens::get().canvas);
    let mut one = GateParams::new("P", g.clone(), HvacUnits::default());
    one.show_label = false;
    toolwindow::above(&ui.painter().with_clip_rect(r), r.shrink(12.0), &one.generate().unwrap_or_default());
    gateprops::room_note(ui, g);
    ui.add_space(8.0);
    toolwindow::takeoff(ui, crate::tl!("In the takeoff"), one.quantities());
    toolwindow::steps(ui, &TOOL);
    action
}

/// The ready models, each with its picture.
fn models(ui: &mut egui::Ui, g: &GateSpec) -> Action {
    let same = |id: &str| GateSpec::model(id).is_some_and(|m| GateSpec { flip: g.flip, hinge_end: g.hinge_end, open_pct: g.open_pct, ..m } == *g);
    let chosen = toolwindow::cards(ui, &GATE_MODELS, same, |ui, r, id| {
        if let Some(model) = GateSpec::model(id) {
            front(&ui.painter().with_clip_rect(r), r, &model, false);
        }
    });
    chosen.map(|id| (CMD, json!({ "model": id })))
}

/// `c` nearer white (`by` above 0) or black.
fn shade(c: Color32, by: f32) -> Color32 {
    c.lerp_to_gamma(if by > 0.0 { Color32::WHITE } else { Color32::BLACK }, by.abs())
}

/// Where the millimetres of a gate seen from the front are on the screen.
#[derive(Clone, Copy)]
struct Front {
    origin: Pos2,
    k: f32,
}

impl Front {
    fn at(&self, x: f64, z: f64) -> Pos2 {
        self.origin + vec2(x as f32, -(z as f32)) * self.k
    }
    fn block(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> Rect {
        Rect::from_two_pos(self.at(x0, z0), self.at(x1, z1))
    }
}

/// The gate shut, seen from the front; `whole` adds what is around it and its sizes.
fn front(p: &Painter, r: Rect, g: &GateSpec, whole: bool) {
    let side = g.pier_side();
    let (w, h) = (g.width_mm, g.height_mm);
    let around = if whole { 1300.0 } else { 500.0 } + side;
    let foot = if whole { 34.0 } else { 7.0 };
    let built = g.build_open(0.0);
    // The tail of a cantilever gate goes past its way.
    let (left, right) = built.pieces.iter().map(ends).fold((0.0_f64, w), |(l, r), e| (l.min(e.0), r.max(e.1)));
    let k = (f64::from(r.width()) / (right - left + 2.0 * around)).min(f64::from(r.height() - foot - 8.0) / (h.max(1750.0) * 1.3)) as f32;
    let f = Front { origin: pos2(r.center().x - (left + right) as f32 * k / 2.0, r.bottom() - foot), k };
    let mut sky = Mesh::default();
    for (y, c) in [(r.top(), SKY[0]), (f.origin.y, SKY[1])] {
        sky.colored_vertex(pos2(r.left(), y), c);
        sky.colored_vertex(pos2(r.right(), y), c);
    }
    sky.add_triangle(0, 1, 2);
    sky.add_triangle(1, 2, 3);
    p.add(sky);
    p.rect_filled(Rect::from_min_max(pos2(r.left(), f.origin.y), r.max), 0.0, GROUND);
    fence_beside(p, r, &f, g, side);
    for b in built.boxes.iter().filter(|b| matches!(b.part, GatePart::Rail | GatePart::Roller | GatePart::Carriage)) {
        block(p, &f, g, b);
    }
    // What fills the leaves, then their frames over it.
    for frames in [false, true] {
        for (i, q) in built.pieces.iter().enumerate().filter(|(_, q)| (q.part == GatePart::Frame) == frames) {
            piece(p, &f, g, q, i);
        }
    }
    for b in built.boxes.iter().filter(|b| !matches!(b.part, GatePart::Rail | GatePart::Roller | GatePart::Carriage)) {
        block(p, &f, g, b);
    }
    if whole {
        person(p, &f, if g.hinge_end { -side - 750.0 } else { w + side + 750.0 });
        sizes(p, &f, g);
    }
}

/// A little of a fence on each side, faint.
fn fence_beside(p: &Painter, r: Rect, f: &Front, g: &GateSpec, side: f64) {
    let c = hex(&g.colour).gamma_multiply(0.35);
    let (left, right) = (f.at(-side, 0.0).x, f.at(g.width_mm + side, 0.0).x);
    let mut z = 60.0;
    while z + 100.0 < g.height_mm * 0.8 {
        for (a, b) in [(r.left(), left), (right, r.right())] {
            p.rect_filled(Rect::from_x_y_ranges(a..=b, f.at(0.0, z + 105.0).y..=f.at(0.0, z).y), 0.0, c);
        }
        z += 130.0;
    }
}

/// A flat piece of a leaf: strip by strip, each one convex.
fn piece(p: &Painter, f: &Front, g: &GateSpec, q: &GatePiece, i: usize) {
    let base = hex(g.colour_of(q.part));
    let fill = match q.part {
        GatePart::Board => shade(base, if i.is_multiple_of(2) { 0.05 } else { -0.06 }),
        GatePart::Mesh => Color32::TRANSPARENT,
        GatePart::Frame => shade(base, 0.05),
        _ => base,
    };
    let n = q.outline.len();
    let at = |i: usize| f.at(q.outline[i].x, q.outline[i].z);
    let mut m = Mesh::default();
    for i in 1..n / 2 {
        let first = m.vertices.len() as u32;
        for v in [at(i - 1), at(i), at(n - 1 - i), at(n - i)] {
            m.colored_vertex(v, fill);
        }
        m.add_triangle(first, first + 1, first + 2);
        m.add_triangle(first, first + 2, first + 3);
    }
    p.add(m);
    let (_, gap, _) = g.slat();
    match q.part {
        GatePart::Mesh => grid(q, gap, |a, b| {
            p.line_segment([f.at(a.0, a.1), f.at(b.0, b.1)], Stroke::new(1.0, base));
        }),
        GatePart::Sheet => holes(q, |x, z| {
            p.circle_filled(f.at(x, z), (34.0 * f.k).max(0.8), SKY[1]);
        }),
        _ => {}
    }
    let edge = shade(base, if base.intensity() > 0.35 { -0.45 } else { 0.3 }).gamma_multiply(0.8);
    p.add(Shape::closed_line((0..n).map(at).collect(), Stroke::new((8.0 * f.k).clamp(0.3, 1.0), edge)));
}

/// The foot and the top of a piece `x` mm across.
fn over(q: &GatePiece, x: f64) -> Option<(f64, f64)> {
    let n = q.outline.len();
    (1..n / 2).find_map(|i| {
        let (a, b) = (q.outline[i - 1], q.outline[i]);
        let t = (x - a.x) / (b.x - a.x);
        let (c, d) = (q.outline[n - i], q.outline[n - 1 - i]);
        (0.0..=1.0).contains(&t).then_some((a.z + (b.z - a.z) * t, c.z + (d.z - c.z) * t))
    })
}

/// The ends of a piece across, and its top.
fn ends(q: &GatePiece) -> (f64, f64, f64, f64) {
    q.outline.iter().fold((f64::MAX, f64::MIN, f64::MAX, f64::MIN), |(l, r, b, t), v| (l.min(v.x), r.max(v.x), b.min(v.z), t.max(v.z)))
}

/// The wires of a mesh `pitch` mm wide.
fn grid(q: &GatePiece, pitch: f64, line: impl Fn((f64, f64), (f64, f64))) {
    let (left, right, low, top) = ends(q);
    let steps = |room: f64| (room / pitch.max(10.0)).ceil() as usize;
    for x in (0..=steps(right - left)).map(|k| (left + pitch * k as f64).min(right)) {
        if let Some((a, b)) = over(q, x) {
            line((x, a), (x, b));
        }
    }
    let bits = 32;
    for z in (0..=steps(top - low)).map(|k| low + pitch * k as f64) {
        for i in 0..bits {
            let [a, b] = [i, i + 1].map(|i| left + (right - left) * f64::from(i) / f64::from(bits));
            if over(q, (a + b) / 2.0).is_some_and(|(_, t)| z <= t) {
                line((a, z), (b, z));
            }
        }
    }
}

fn holes(q: &GatePiece, hole: impl Fn(f64, f64)) {
    const PITCH: f64 = 130.0;
    let (left, right, low, _) = ends(q);
    let n = ((right - left) / PITCH).floor();
    let from = (left + right - (n - 1.0) * PITCH) / 2.0;
    for x in (0..n as usize).map(|k| from + PITCH * k as f64) {
        let mut z = low + 90.0;
        while over(q, x).is_some_and(|(_, t)| z + 60.0 < t) {
            hole(x, z);
            z += PITCH;
        }
    }
}

fn block(p: &Painter, f: &Front, g: &GateSpec, b: &GateBox) {
    let (across, x) = (if b.dir.x.abs() > 0.5 { b.long_mm } else { b.deep_mm } / 2.0, b.at.x);
    let r = f.block(x - across, x + across, b.low_mm.max(0.0), b.high_mm);
    if b.high_mm <= 0.0 {
        return;
    }
    let c = hex(g.colour_of(b.part));
    if b.part == GatePart::Pier {
        // Lit from the left.
        let mut m = Mesh::default();
        for (x, by) in [(r.left(), 0.08), (r.right(), -0.16)] {
            m.colored_vertex(pos2(x, r.top()), shade(c, by));
            m.colored_vertex(pos2(x, r.bottom()), shade(c, by));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        p.add(m);
        if g.pier == GatePier::Stone {
            stones(p, r, 160.0 * f.k, shade(c, -0.35));
        }
    } else {
        p.rect_filled(r, if b.part == GatePart::Light { 2.0 } else { 0.0 }, c);
    }
    p.rect_stroke(r, 0.0, Stroke::new((10.0 * f.k).clamp(0.3, 1.0), shade(c, -0.4)), StrokeKind::Inside);
}

/// The joints of a stone pier.
fn stones(p: &Painter, r: Rect, course: f32, c: Color32) {
    let s = Stroke::new(if course > 12.0 { 1.0 } else { 0.5 }, c);
    let (mut y, mut odd) = (r.bottom(), false);
    while y > r.top() && course > 1.0 {
        let up = (y - course).max(r.top());
        p.hline(r.x_range(), up, s);
        p.vline(r.left() + r.width() * if odd { 0.35 } else { 0.62 }, up..=y, s);
        (y, odd) = (up, !odd);
    }
}

/// Somebody 1.75 m tall, to judge the sizes by.
fn person(p: &Painter, f: &Front, x: f64) {
    p.circle_filled(f.at(x, 1630.0), 115.0 * f.k, PERSON);
    p.rect_filled(f.block(x - 210.0, x + 210.0, 800.0, 1480.0), 110.0 * f.k, PERSON);
    for leg in [-95.0, 95.0] {
        p.rect_filled(f.block(x + leg - 80.0, x + leg + 80.0, 0.0, 1000.0), 50.0 * f.k, PERSON);
    }
}

/// The width of the way, under it, and the height.
fn sizes(p: &Painter, f: &Front, g: &GateSpec) {
    let ink = Color32::from_gray(25);
    let (a, b) = (f.at(0.0, 0.0), f.at(g.width_mm, 0.0));
    let y = a.y + 9.0;
    let s = Stroke::new(1.0, ink);
    p.line_segment([pos2(a.x, y), pos2(b.x, y)], s);
    for x in [a.x, b.x] {
        p.line_segment([pos2(x - 3.0, y + 3.0), pos2(x + 3.0, y - 3.0)], s);
    }
    let text = format!("{:.2} × {:.2} m", g.width_mm / 1000.0, g.height_mm / 1000.0);
    p.text(pos2((a.x + b.x) / 2.0, y + 2.0), egui::Align2::CENTER_TOP, text, egui::FontId::proportional(13.0), ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::Session;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The window shows the gate that is set, a click on a model sets it, and the button draws it and closes the window.
    #[test]
    fn the_window_sets_the_next_gate_and_draws_it() {
        let app = CadApp::new(Session::new(), Services::default());
        let mut h = Harness::builder().with_size(vec2(1200.0, 900.0)).build_ui_state(
            |ui, app: &mut CadApp| {
                toolwindow::show_asked(app, ui.ctx());
            },
            app,
        );
        h.state_mut().run("new", json!({})).unwrap();
        super::super::hvachelp::request(&h.ctx, TOOL.label);
        h.run_steps(4);
        for (id, name) in GATE_MODELS {
            h.get_by_role_and_label(egui::accesskit::Role::RadioButton, name).click();
            h.run_steps(3);
            let g = &h.state().session.last_used.design.gate;
            assert_eq!(*g, GateSpec { open_pct: g.open_pct, ..GateSpec::model(id).unwrap() }, "{id}");
        }
        assert!(h.state().session.last_used.design.gate_own_look, "a look that was chosen is kept in a fence");
        if let Some(dir) = std::env::var_os("CADCRAFT_HELP_SHOTS") {
            h.render().unwrap().save(std::path::Path::new(&dir).join("gate_window.png")).unwrap();
        }
        h.get_by_label("Draw this gate").click();
        h.run_steps(3);
        assert!(h.state().session.prompting() && h.query_by_label("Draw this gate").is_none());
    }
}
