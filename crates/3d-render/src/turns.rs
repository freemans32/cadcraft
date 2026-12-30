//! A riser and the level run it takes: a quarter bend at the end of the run, then up or down into the shaft. One rule for ducts,
//! pipes and cable trays, so that they meet with no gap and no block standing out.

use std::collections::HashMap;

use cadcraft_doc::{Drawing, EntityKind, Handle, RiserSize, any_riser_of, pipe_riser_of, wall_of};
use cadcraft_geom::Vec2;

use crate::scene::{Carried, RunEnd, floor_of, near_ring, pipe_sides, riser_sides, riser_span, storey};

/// The bend at one end of a run.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn {
    /// Where the upright part stands, in plan.
    pub to: Vec2,
    pub up: bool,
    /// Where the upright part ends, mm above the floor of the run.
    pub far_mm: f64,
    pub riser: Handle,
    /// The section of the riser's duct when it says one.
    pub size: Option<RiserSize>,
}

/// What the runs take over from a riser.
#[derive(Clone, Debug, Default)]
pub(crate) struct Turned {
    /// The diameters over lagging of the pipes drawn by their runs, mm.
    pub pipes: Vec<f64>,
    /// The side the runs stand on in the shaft, and how far along it they reach from its middle, mm.
    pub beside: (Vec2, f64),
    /// Where a cable ladder starts or stops, at the end of the tray's bend, mm.
    pub ladder_mm: Option<f64>,
}

/// The radius of the bend of a tray or a trunking `height` mm high, about its axis.
pub(crate) fn tray_radius(height: f64) -> f64 {
    (2.0 * height).max(150.0)
}

/// Between two runs side by side in one shaft, mm.
const BESIDE_MM: f64 = 30.0;

pub(crate) fn turns(d: &Drawing, ends: &[RunEnd], reach: f64) -> (HashMap<Handle, [Option<Turn>; 2]>, HashMap<Handle, Turned>) {
    let mut turns: HashMap<Handle, [Option<Turn>; 2]> = HashMap::new();
    let mut turned: HashMap<Handle, Turned> = HashMap::new();
    let mm = ends.first().map_or(1.0, |_| cadcraft_doc::HvacUnits::of(d).mm_per_unit);
    for e in d.model.iter() {
        let EntityKind::Insert(i) = &e.kind else { continue };
        if wall_of(e).is_some() {
            continue;
        }
        let (what, outline, (above, below), height, up_size, down_size) = if let Some(r) = any_riser_of(e) {
            let what = if r.is_cable() { Carried::Cables } else { Carried::Air };
            let sizes = if r.is_cable() { (None, None) } else { (r.ends().0.and_then(|e| e.size), r.ends().1.and_then(|e| e.size)) };
            (what, r.outline.clone(), riser_sides(&r), r.height_mm, sizes.0, sizes.1)
        } else if let Some(r) = pipe_riser_of(e) {
            (Carried::Pipes, r.outline.clone(), pipe_sides(&r), r.height_mm, None, None)
        } else {
            continue;
        };
        // Through the floor, the runs tap into it as they are.
        if above == below {
            continue;
        }
        let place = cadcraft_doc::Placement { insert: i.insert.xy(), rotation: i.rotation, scale: Vec2::new(i.scale.x, i.scale.y) };
        let ring: Vec<Vec2> = outline.iter().map(|p| place.to_world(*p)).collect();
        let floor = storey(floor_of(d, e));
        let taken: Vec<&RunEnd> = ends.iter().filter(|r| r.floor == floor && r.what == what && near_ring(&ring, r.at, reach)).collect();
        let Some(first) = taken.first() else { continue };
        // Runs from both sides make a tee, as do two ducts.
        if taken.iter().any(|r| r.dir.dot(first.dir) < 0.9) || (what == Carried::Air && taken.len() > 1) {
            continue;
        }
        let middle = ring.iter().fold(Vec2::ZERO, |s, p| s + *p) / ring.len().max(1) as f64;
        let z = taken.iter().fold((f64::MAX, f64::MIN), |z, r| (z.0.min(r.z.0), z.1.max(r.z.1)));
        let span = riser_span(above, false, height, Some(z));
        // Side by side, in the order they arrive.
        let across = first.dir.perp();
        let mut order = taken.clone();
        order.sort_by(|a, b| (a.at - middle).dot(across).total_cmp(&(b.at - middle).dot(across)));
        let whole: f64 = order.iter().map(|r| r.wide_mm).sum::<f64>() + BESIDE_MM * (order.len() - 1) as f64;
        let mut x = -whole / 2.0;
        for r in order {
            let beside = if what == Carried::Pipes { (x + r.wide_mm / 2.0) / mm } else { 0.0 };
            x += r.wide_mm + BESIDE_MM;
            let turn = Turn {
                to: middle + across * beside,
                up: above,
                far_mm: if above { span.1 } else { span.0 },
                riser: e.handle,
                size: if above { up_size } else { down_size },
            };
            turns.entry(r.handle).or_default()[r.end] = Some(turn);
            let t = turned.entry(e.handle).or_default();
            t.pipes.extend(r.tubes.iter().copied());
            t.beside = (across, whole / 2.0);
            if what == Carried::Cables {
                let axis = (r.z.0 + r.z.1) / 2.0;
                let radius = tray_radius(r.z.1 - r.z.0);
                t.ladder_mm = Some(if above { axis + radius } else { axis - radius });
            }
        }
    }
    (turns, turned)
}
