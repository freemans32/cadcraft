//! The grips of the selected objects in the 3D views: the plan's own, at the height each object is drawn at, dragged over the level plane
//! through them.

use std::collections::HashMap;

use cadcraft_3d_render::Scene;
use cadcraft_doc::{Drawing, Handle, HvacUnits};
use cadcraft_engine::ucs::UcsFrame;
use cadcraft_geom::{Vec2, Vec3};
use egui::{self, Rect, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::main3d::Shown;
use crate::snap3d::APERTURE;
use crate::theme::Tokens;

/// How steeply the view must look down for a point of a level plane to follow the pointer: flatter, it would run away.
const MIN_PITCH: f64 = 0.1;
/// How far from the end of a run its section is looked for, past the nearest point of it, mm.
const SECTION_MM: f64 = 200.0;

#[derive(Clone, Copy)]
pub(crate) struct Grip {
    pub h: Handle,
    /// Its place among [`Drawing::entity_grips`].
    pub index: usize,
    pub at: Vec3,
}

#[derive(Default)]
pub(crate) struct Grips {
    /// The drawing and the selection `all` was taken from.
    key: Option<(u64, u64)>,
    all: Vec<Grip>,
    /// The grip being dragged.
    hot: Option<Grip>,
}

/// The grips of the objects `sel` as `scene` shows them: the plan's but the label's, a run's on its axis, another object's at its underside.
pub(crate) fn of(d: &Drawing, scene: &Scene, sel: &[Handle]) -> Vec<Grip> {
    let mm = HvacUnits::of(d).mm_per_unit.max(1e-12);
    let mut points: HashMap<Handle, Vec<Vec3>> = sel.iter().map(|h| (*h, Vec::new())).collect();
    for t in &scene.tris {
        if let Some(p) = points.get_mut(&t.handle) {
            p.extend(t.p);
        }
    }
    let mut out = Vec::new();
    for h in sel {
        let Some(e) = d.entity(*h) else { continue };
        let drawn = points.get(h).map_or(&[][..], Vec::as_slice);
        let floor = cadcraft_3d_render::floor_of(d, e);
        let low = drawn.iter().map(|p| p.z).reduce(f64::min).unwrap_or(floor);
        // The height of the axis at the end `at` of a run.
        let axis = |at: Vec2| {
            let near = drawn.iter().map(|p| p.xy().dist(at)).fold(f64::INFINITY, f64::min) + SECTION_MM / mm;
            let z = drawn.iter().filter(|p| p.xy().dist(at) <= near).fold((f64::MAX, f64::MIN), |z, p| (z.0.min(p.z), z.1.max(p.z)));
            if z.0 <= z.1 { (z.0 + z.1) / 2.0 } else { floor }
        };
        let ends = d.duct_ends(*h).map(|r| (r.1, r.2)).or_else(|| d.pipe_ends(*h).map(|r| (r.1, r.2))).or_else(|| d.trunking_ends(*h).map(|r| (r.1, r.2)));
        let run = ends.map(|(a, b)| (a, b - a, axis(a), axis(b)));
        let label = d.label_grip_index(e);
        // A fence follows its ground: each of its grips stands at the foot of what is drawn there, its gates' grips too.
        let sloped = cadcraft_engine::doc::fence_of(e).is_some();
        let foot = |at: Vec2| {
            let near = drawn.iter().map(|p| p.xy().dist(at)).fold(f64::INFINITY, f64::min) + SECTION_MM / mm;
            drawn.iter().filter(|p| p.xy().dist(at) <= near).map(|p| p.z).reduce(f64::min).unwrap_or(low)
        };
        for (index, p) in d.entity_grips(e).into_iter().enumerate().filter(|g| Some(g.0) != label) {
            let flat = if sloped { foot(p) } else { low };
            let z = run.map_or(flat, |(a, along, za, zb)| za + (zb - za) * ((p - a).dot(along) / along.dot(along).max(1e-12)).clamp(0.0, 1.0));
            out.push(Grip { h: *h, index, at: p.to3(z) });
        }
    }
    out
}

impl Grips {
    /// Brought up to the selection `sel`; `key` tells the drawing and the selection.
    pub fn update(&mut self, app: &CadApp, scene: &Scene, sel: &[Handle], key: (u64, u64)) {
        let shown = !app.session.prompting() && app.session.shows_grips(sel.len());
        if !shown {
            (self.key, self.hot) = (None, None);
            self.all.clear();
        } else if self.key != Some(key) {
            self.key = Some(key);
            self.all = app.session.doc().map_or_else(|_| Vec::new(), |d| of(d, scene, sel));
        }
    }

    /// Whether a grip is being dragged.
    pub fn held(&self) -> bool {
        self.hot.is_some()
    }

    fn under(&self, v: &Shown, at: egui::Pos2) -> Option<Grip> {
        let near = self.all.iter().filter_map(|g| Some((*g, v.screen(g.at)?.distance(at))));
        near.filter(|g| g.1 <= APERTURE).min_by(|a, b| a.1.total_cmp(&b.1)).map(|g| g.0)
    }

    /// Whether a click at `at` is on a grip: it then picks nothing.
    pub fn covers(&self, v: &Shown, at: egui::Pos2) -> bool {
        self.under(v, at).is_some()
    }

    /// The grips drawn over the picture, and dragged: `aim` gives the point of a level plane under a pixel, snapped. The command the drop asks for.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        v: &Shown,
        aim: impl Fn(f64, f64, &UcsFrame) -> Option<Vec3>,
    ) -> Option<(&'static str, Value)> {
        let tk = Tokens::get();
        if resp.drag_started_by(egui::PointerButton::Primary) && v.cam.pitch.abs() >= MIN_PITCH {
            self.hot = ui.input(|i| i.pointer.press_origin()).and_then(|at| self.under(v, at));
        }
        if self.hot.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.hot = None;
        }
        let painter = ui.painter_at(v.rect);
        let square = |at, colour| painter.rect_filled(Rect::from_center_size(at, vec2(9.0, 9.0)), 0.0, colour);
        for g in &self.all {
            if let Some(c) = v.screen(g.at) {
                square(c, tk.grip);
            }
        }
        let hot = self.hot?;
        let p = resp.interact_pointer_pos().or_else(|| resp.hover_pos())?;
        let (x, y) = (f64::from(p.x - v.rect.min.x) * v.ppp, f64::from(p.y - v.rect.min.y) * v.ppp);
        let to = aim(x, y, &UcsFrame::WORLD.with_origin(Vec3::new(0.0, 0.0, hot.at.z)));
        if resp.dragged() {
            if let (Some(from), Some(to)) = (v.screen(hot.at), to.and_then(|w| v.screen(w.xy().to3(hot.at.z)))) {
                painter.line_segment([from, to], egui::Stroke::new(1.0, tk.grip_hot));
                square(to, tk.grip_hot);
            }
            return None;
        }
        self.hot = None;
        to.map(|w| ("grip.move", json!({"handle": hot.h.hex(), "index": hot.index, "to": [w.x, w.y]})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;
    use cadcraft_engine::doc::HVal;

    #[test]
    fn a_gate_up_a_slope_is_held_higher_than_one_at_the_bottom() {
        let mut s = Session::new();
        let mut run = |id: &str, p: Value| s.execute(id, &p).map_err(|e| e.to_string());
        run("new", json!({"units": "metric"})).ok();
        s.doc_mut().map(|d| d.header.set("INSUNITS", HVal::Int(4))).ok();
        let mut run = |id: &str, p: Value| s.execute(id, &p).map_err(|e| e.to_string());
        run("fenceadd", json!({"points": [[0, 0], [20000, 0]], "rise": 2000})).ok();
        run("gateadd", json!({"at": [2000, 0], "model": "wicket"})).ok();
        run("gateadd", json!({"at": [17000, 0], "model": "wicket"})).ok();
        let Ok(d) = s.doc() else { return };
        let all: Vec<Handle> = d.model.iter().map(|e| e.handle).collect();
        let grips = of(d, &Scene::of_model(d), &all);
        let z = |x: f64| grips.iter().filter(|g| (g.at.x - x).abs() < 1500.0).map(|g| g.at.z).fold(f64::NAN, f64::max);
        assert!(z(17000.0) > z(2000.0) + 1000.0, "{} then {}", z(2000.0), z(17000.0));
    }

    #[test]
    fn a_run_is_held_on_its_axis_and_a_wall_at_its_foot() {
        let mut s = Session::new();
        let mut run = |id: &str, p: Value| s.execute(id, &p).map(|r| r["handles"][0].clone()).map_err(|e| e.to_string());
        run("new", json!({"units": "metric"})).ok();
        s.doc_mut().map(|d| d.header.set("INSUNITS", HVal::Int(4))).ok();
        s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "width": 400, "height": 200, "altitude": 2.0})).ok();
        s.execute("walladd", &json!({"points": [[0, 2000], [4000, 2000]]})).ok();
        let Ok(d) = s.doc() else { return };
        let all: Vec<Handle> = d.model.iter().map(|e| e.handle).collect();
        let scene = Scene::of_model(d);
        let grips = of(d, &scene, &all);
        for e in d.model.iter() {
            let mine: Vec<&Grip> = grips.iter().filter(|g| g.h == e.handle).collect();
            let plan = d.entity_grips(e);
            assert!(!mine.is_empty() && mine.iter().all(|g| plan.get(g.index) == Some(&g.at.xy())), "the plan's grips");
            assert!(d.label_grip_index(e).is_none_or(|k| mine.iter().all(|g| g.index != k)), "not the label's");
            if d.duct_ends(e.handle).is_some() {
                assert!(mine.iter().all(|g| (g.at.z - 2100.0).abs() < 25.0), "on the axis: {:?}", mine.iter().map(|g| g.at.z).collect::<Vec<_>>());
            } else {
                assert!(mine.iter().all(|g| g.at.z.abs() < 1.0), "at the foot");
            }
        }
        assert_eq!(all.len(), 2);
    }
}
