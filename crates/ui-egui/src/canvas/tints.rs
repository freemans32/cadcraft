//! Objects drawn over in a colour while the rest of the plan is dimmed: what a tool is about to change, shown before it does it.

use std::hash::{Hash, Hasher};

use cadcraft_doc::Handle;
use cadcraft_geom::{Mat3, Vec2};
use egui::Color32;

use super::{CanvasState, Look, Xf, draw_highlight};

/// How much of the plan under the coloured objects is covered by the background, of 255.
const VEIL: u8 = 150;

#[derive(Default)]
pub struct Tints {
    groups: Vec<(Color32, Vec<Handle>)>,
    /// Runs of a duct or a pipe to colour, whatever draws them (an object, or lines inside a block): the axis and the width, drawing units.
    pub runs: Vec<(Vec2, Vec2, f64)>,
    /// The drawing they are of (its place in the session).
    doc: usize,
    /// Changes with the groups.
    revision: u64,
    key: Option<u64>,
    slot: crate::gpu::MeshSlot,
    origin: Vec2,
}

impl Tints {
    pub fn set(&mut self, doc: usize, groups: Vec<(Color32, Vec<Handle>)>) {
        if self.doc != doc || self.groups != groups {
            (self.doc, self.groups, self.revision) = (doc, groups, self.revision + 1);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.groups.iter().all(|(_, h)| h.is_empty())
    }

    /// The colour `h` is drawn over with.
    pub fn color_of(&self, h: Handle) -> Option<Color32> {
        self.groups.iter().find(|(_, list)| list.contains(&h)).map(|(c, _)| *c)
    }
}

/// Colours the runs chosen one by one, over the plan.
pub(super) fn paint_runs(c: &CanvasState, p: &egui::Painter, xf: &Xf) {
    let accent = crate::theme::Tokens::get().accent;
    for (a, b, width) in &c.tints.runs {
        let along = (*b - *a).normalized();
        // At least a few points wide: a pipe is one line.
        let side = Vec2::new(-along.y, along.x) * (width / 2.0).max(3.0 / xf.scale);
        let corners = [*a + side, *b + side, *b - side, *a - side].map(|q| xf.to_screen(q)).to_vec();
        p.add(egui::Shape::convex_polygon(corners, accent.gamma_multiply(0.35), egui::Stroke::new(2.0, accent)));
    }
}

/// Dims the plan and draws the coloured objects over it. Their vertex data is rebuilt only when they or the drawing's list change.
pub(super) fn paint(c: &mut CanvasState, p: &egui::Painter, xf: &Xf, doc: usize, bg: Color32) {
    let CanvasState { list: Some(list), list_gen, prim_index, gpu, tints, .. } = c else { return };
    if tints.doc != doc || tints.is_empty() {
        return;
    }
    let look = Look { width: 2.0, dashed: false };
    p.rect_filled(xf.rect, 0.0, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), VEIL));
    if gpu.is_none() {
        for (color, handles) in &tints.groups {
            draw_highlight(p, xf, list, &prim_index.prims(*list_gen, list, handles), *color, look);
        }
        return;
    }
    let height = f64::from(xf.rect.height()) / xf.scale.max(1e-300);
    let hash = |o: Vec2| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (*list_gen, tints.revision, o.x.to_bits(), o.y.to_bits()).hash(&mut h);
        h.finish()
    };
    let reuse = tints.key == Some(hash(tints.origin)) && crate::gpu::origin_usable(tints.origin, &list.bounds, xf.center, height);
    let origin = if reuse { tints.origin } else { crate::gpu::choose_origin(&list.bounds, xf.center, height) };
    let key = hash(origin);
    if tints.key != Some(key) {
        let mut mesh = crate::gpu::MeshData::default();
        for (color, handles) in &tints.groups {
            let prims = prim_index.prims(*list_gen, list, handles);
            mesh.append(crate::gpu::build_highlight_mesh(list, &prims, origin, color.to_array(), look.width, false));
        }
        if let Ok(mut slot) = tints.slot.lock() {
            *slot = Some(mesh);
        }
        (tints.key, tints.origin) = (Some(key), origin);
    }
    let center = xf.rect.center();
    p.add(egui_wgpu::Callback::new_paint_callback(
        xf.rect,
        crate::gpu::CanvasCallback {
            key,
            slot: tints.slot.clone(),
            offset: [(origin.x - xf.center.x) as f32, (origin.y - xf.center.y) as f32],
            scale: xf.scale as f32,
            center: [center.x, center.y],
            layer: crate::gpu::LAYER_TINT,
            xform: xf.gpu_xform(origin, Mat3::IDENTITY),
            dash: 0.0,
            points_per_mm: 0.0,
            stencil: crate::gpu::Stencil::Off,
            groups: crate::gpu::ALL_GROUPS,
        },
    ));
}
