//! The pipework parts, the control devices, the heated floors and what finishes a building (stairs, railings, curtain walls, ceilings, roofs), written in the
//! axes of their block.

use cadcraft_geom::{Vec2, Vec3};

use super::{Ctx, DEFAULT_ALTITUDE_MM};
use crate::ventilation::{ControlKind, PartKind, RoofKind};
use crate::{Drawing, EntityKind, Handle};

/// The thickness a ceiling and a roof are drawn with: neither says its own, mm.
const CEILING_MM: f64 = 20.0;
const ROOF_MM: f64 = 200.0;
/// The thickness of a soffit and of the sheet of a gutter, mm.
const SOFFIT_MM: f64 = 10.0;
const GUTTER_SHEET_MM: f64 = 2.0;
/// The side of the box a control device is drawn as, mm.
const CONTROL_MM: f64 = 100.0;

/// The class of a part and its predefined type.
fn part_class(k: PartKind) -> (&'static str, &'static str) {
    match k {
        PartKind::IsolationValve | PartKind::ButterflyValve => ("IFCVALVE", ".ISOLATING."),
        PartKind::CheckValve => ("IFCVALVE", ".CHECK."),
        PartKind::BalancingValve => ("IFCVALVE", ".COMMISSIONING."),
        PartKind::ControlValve | PartKind::PicValve => ("IFCVALVE", ".REGULATING."),
        PartKind::SafetyValve => ("IFCVALVE", ".PRESSURERELIEF."),
        PartKind::PressureReducingValve => ("IFCVALVE", ".PRESSUREREDUCING."),
        PartKind::DrainValve => ("IFCVALVE", ".DRAWOFFCOCK."),
        PartKind::AirVent => ("IFCVALVE", ".AIRRELEASE."),
        PartKind::ThreeWayValve | PartKind::Disconnector => ("IFCVALVE", "$"),
        PartKind::Strainer => ("IFCFILTER", ".STRAINER."),
        PartKind::FlexConnector => ("IFCPIPEFITTING", ".CONNECTOR."),
        PartKind::Reducer => ("IFCPIPEFITTING", ".TRANSITION."),
        PartKind::Manifold | PartKind::RefnetJoint | PartKind::RefnetHeader => ("IFCPIPEFITTING", ".JUNCTION."),
        PartKind::Thermometer => ("IFCFLOWINSTRUMENT", ".THERMOMETER."),
        PartKind::PressureGauge => ("IFCFLOWINSTRUMENT", ".PRESSUREGAUGE."),
        PartKind::FlowMeter => ("IFCFLOWMETER", "$"),
        PartKind::EnergyMeter => ("IFCFLOWMETER", ".ENERGYMETER."),
        PartKind::Sensor => ("IFCSENSOR", "$"),
        PartKind::Pump | PartKind::DoublePump => ("IFCPUMP", "$"),
        PartKind::ExpansionVessel => ("IFCTANK", ".EXPANSION."),
        PartKind::Tank => ("IFCTANK", ".STORAGE."),
        PartKind::DecouplingBottle => ("IFCTANK", ".VESSEL."),
        PartKind::Boiler => ("IFCBOILER", "$"),
        PartKind::HeatExchanger => ("IFCHEATEXCHANGER", "$"),
        PartKind::BranchBox => ("IFCUNITARYEQUIPMENT", "$"),
        PartKind::Deaerator | PartKind::DirtSeparator | PartKind::FillingGroup => ("IFCBUILDINGELEMENTPROXY", "$"),
    }
}

/// Whether a part stands on the floor when its altitude is not said; the others are at that of a pipe.
fn stands(k: PartKind) -> bool {
    matches!(k, PartKind::ExpansionVessel | PartKind::Tank | PartKind::DecouplingBottle | PartKind::Boiler | PartKind::HeatExchanger)
}

fn control_class(k: ControlKind) -> (&'static str, &'static str) {
    match k {
        ControlKind::RoomTemperature | ControlKind::DuctTemperature | ControlKind::WaterTemperature | ControlKind::OutdoorTemperature => {
            ("IFCSENSOR", ".TEMPERATURESENSOR.")
        }
        ControlKind::Humidity => ("IFCSENSOR", ".HUMIDITYSENSOR."),
        ControlKind::Co2 => ("IFCSENSOR", ".CO2SENSOR."),
        ControlKind::Voc => ("IFCSENSOR", ".GASSENSOR."),
        ControlKind::DifferentialPressure => ("IFCSENSOR", ".PRESSURESENSOR."),
        ControlKind::Flow => ("IFCSENSOR", ".FLOWSENSOR."),
        ControlKind::Occupancy => ("IFCSENSOR", ".MOVEMENTSENSOR."),
        ControlKind::Thermostat => ("IFCUNITARYCONTROLELEMENT", ".THERMOSTAT."),
        ControlKind::VrfRemote => ("IFCUNITARYCONTROLELEMENT", "$"),
        ControlKind::ControlCabinet => ("IFCUNITARYCONTROLELEMENT", ".CONTROLPANEL."),
        ControlKind::ValveActuator | ControlKind::DamperActuator => ("IFCACTUATOR", "$"),
        ControlKind::EnergyMeter => ("IFCFLOWMETER", ".ENERGYMETER."),
        ControlKind::Controller => ("IFCCONTROLLER", ".PROGRAMMABLE."),
        ControlKind::IoModule => ("IFCCONTROLLER", "$"),
        ControlKind::FrequencyDrive | ControlKind::Gateway | ControlKind::Supervisor => ("IFCBUILDINGELEMENTPROXY", "$"),
    }
}

impl Drawing {
    pub(super) fn ifc_others(&self, cx: &mut Ctx, e: &crate::Entity, h: Handle, layer: &str) -> Option<usize> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        if let Some(p) = crate::part_of(e) {
            let z = p.bottom_mm.unwrap_or(if stands(p.kind) { 0.0 } else { DEFAULT_ALTITUDE_MM });
            let solids = cx.boxed(Vec2::ZERO, 0.0, p.length_mm, p.width_mm, z, p.height_mm.unwrap_or(p.kind.default_height_mm()));
            let (class, kind) = part_class(p.kind);
            cx.element((class, kind, ""), &p.name, h, layer, &solids)
        } else if let Some(p) = crate::control_of(e) {
            let solids = cx.boxed(Vec2::ZERO, 0.0, CONTROL_MM, CONTROL_MM, p.height_mm, CONTROL_MM);
            let (class, kind) = control_class(p.kind);
            cx.element((class, kind, ""), &p.name, h, layer, &solids)
        } else {
            finishing(cx, e, i, h, layer)
        }
    }
}

/// The bars and the plates of `work`, an object placed by `i`.
fn work_solids(cx: &mut Ctx, work: &crate::Metalwork, i: &crate::Insert) -> Vec<usize> {
    let (sx, sy) = (i.scale.x.signum(), i.scale.y.signum());
    let flip = |v: Vec3| Vec2::new(v.x * sx, v.y * sy);
    let mut solids = Vec::new();
    for b in &work.bars {
        let (p, q) = (flip(b.a), flip(b.b));
        if p.dist(q) > 1.0 {
            solids.extend(cx.s.sloped_solid((p, b.a.z), (q, b.b.z), b.round.then_some(b.wide_mm), (b.wide_mm, b.high_mm)));
        } else if b.round {
            solids.extend(cx.s.post(p, b.wide_mm, b.a.z.min(b.b.z), (b.b.z - b.a.z).abs()));
        } else {
            let way = Vec2::from_angle(b.turn);
            let turn = Vec2::new(way.x * sx, way.y * sy).angle();
            solids.extend(cx.boxed(p, turn, b.wide_mm, b.high_mm, b.a.z.min(b.b.z), (b.b.z - b.a.z).abs()));
        }
    }
    for p in &work.plates {
        let turn = |v: &[Vec3]| -> Vec<Vec3> {
            let mut ring: Vec<Vec3> = v.iter().map(|q| flip(*q).to3(q.z)).collect();
            // A mirrored outline goes round the other way: its thickness stays on its own side.
            if sx * sy < 0.0 {
                ring.reverse();
            }
            ring
        };
        let holes: Vec<Vec<Vec3>> = p.holes.iter().map(|h| turn(h)).collect();
        solids.extend(cx.s.plate_in_space(&turn(&p.outline), &holes, p.thick_mm));
    }
    solids
}

/// The objects drawn along a path or in an outline. Theirs are the coordinates of the block `i`: a mirrored one has its points on the other side.
fn finishing(cx: &mut Ctx, e: &crate::Entity, i: &crate::Insert, h: Handle, layer: &str) -> Option<usize> {
    let scale = Vec2::new(i.scale.x, i.scale.y) * cx.mm;
    let mm = |p: Vec2| Vec2::new(p.x * scale.x, p.y * scale.y);
    let along = |path: &[Vec2]| -> Vec<(Vec2, Vec2)> { path.iter().zip(path.iter().skip(1)).map(|(a, b)| (mm(*a), mm(*b))).collect() };
    if let Some(p) = crate::floor_loop_of(e) {
        let tube = p.tube().ok()?;
        let vertices = tube.path.iter().map(|v| cadcraft_geom::PolyVertex::with_bulge(v.p, v.bulge)).collect();
        let path = cadcraft_geom::Polyline { vertices, closed: false }.tessellate(p.units.to_units(5.0));
        let solids: Vec<usize> =
            along(&path).into_iter().filter_map(|(a, b)| cx.s.run_solid(a, b, -tube.depth_mm, Some(tube.tube_mm), (0.0, 0.0))).collect();
        cx.element(("IFCPIPESEGMENT", "$", ""), &p.tag, h, layer, &solids)
    } else if let Some(p) = crate::stair_of(e) {
        let solids = work_solids(cx, &p.metalwork(), i);
        let shape = match p.style.shape {
            crate::StairShape::Straight if p.style.landing_mm > 0.0 => ".TWO_STRAIGHT_RUN_STAIR.",
            crate::StairShape::Straight => ".STRAIGHT_RUN_STAIR.",
            crate::StairShape::Quarter => ".QUARTER_TURN_STAIR.",
            crate::StairShape::Half => ".HALF_TURN_STAIR.",
            crate::StairShape::TwoQuarters => ".TWO_QUARTER_TURN_STAIR.",
            crate::StairShape::Spiral => ".SPIRAL_STAIR.",
        };
        cx.element(("IFCSTAIR", shape, ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::elevator_of(e) {
        // The car, at the lowest floor: the shaft is the space its walls leave.
        let [_, (a, b)] = p.plan_mm();
        let middle = (a + b) * 0.5;
        let middle = Vec2::new(middle.x * i.scale.x.signum(), middle.y * i.scale.y.signum());
        let solids = cx.boxed(middle, 0.0, p.car_depth_mm, p.car_width_mm, p.elevation_mm, p.car_height_mm);
        cx.element(("IFCTRANSPORTELEMENT", ".ELEVATOR.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::rail_of(e) {
        let solids = p.build().map_or_else(Vec::new, |w| work_solids(cx, &w.work, i));
        cx.element(("IFCRAILING", "$", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::walk_of(e) {
        let solids = work_solids(cx, &p.metalwork(), i);
        cx.element(("IFCELEMENTASSEMBLY", ".SITE.,.USERDEFINED.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::rack_of(e) {
        let solids = work_solids(cx, &p.metalwork(), i);
        cx.element(("IFCELEMENTASSEMBLY", ".SITE.,.USERDEFINED.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::frame_of(e) {
        let (sx, sy) = (i.scale.x.signum(), i.scale.y.signum());
        let flip = |v: Vec3| Vec3::new(v.x * sx, v.y * sy, v.z);
        let mut solids: Vec<usize> = p.pieces().iter().filter_map(|q| cx.s.bar(flip(q.a), flip(q.b), q.size, flip(q.up))).collect();
        for h in p.haunches() {
            solids.extend(cx.s.plate_in_space(&h.map(flip), &[], p.haunch_mm()));
        }
        cx.element(("IFCELEMENTASSEMBLY", ".SITE.,.TRUSS.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::curtain_of(e) {
        curtain(cx, &p, h, layer, &|v| mm(v / p.units.mm_per_unit))
    } else if let Some(p) = crate::fence_of(e) {
        let solids = fence(cx, &p, i);
        cx.element(("IFCELEMENTASSEMBLY", ".SITE.,.USERDEFINED.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::gate_of(e) {
        let solids = gate(cx, &p.build(), i);
        cx.element(("IFCELEMENTASSEMBLY", ".SITE.,.USERDEFINED.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::pergola_of(e) {
        // Its own coordinates are millimetres, those of the building's file; a mirrored one has its depth on the other side.
        let flip = |v: Vec2| Vec2::new(v.x * i.scale.x.signum(), v.y * i.scale.y.signum());
        let (top, half) = (p.elevation_mm + p.height_mm, p.post_mm / 2.0);
        let mut solids = Vec::new();
        for at in p.posts() {
            solids.extend(cx.boxed(flip(at), 0.0, p.post_mm, p.post_mm, p.elevation_mm, p.height_mm - p.beam_mm));
        }
        let mut beam = |a: Vec2, b: Vec2| solids.extend(cx.s.run_solid(flip(a), flip(b), top - p.beam_mm / 2.0, None, (p.post_mm, p.beam_mm)));
        for y in [half, p.depth_mm - half] {
            beam(Vec2::new(0.0, y), Vec2::new(p.width_mm, y));
        }
        for k in 0..=p.bays() {
            let x = half + (p.width_mm - p.post_mm) * k as f64 / p.bays() as f64;
            beam(Vec2::new(x, p.post_mm), Vec2::new(x, p.depth_mm - p.post_mm));
        }
        cx.element(("IFCSHADINGDEVICE", ".LOUVER.", ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::ceiling_of(e) {
        let outline: Vec<Vec2> = p.outline.iter().map(|v| mm(*v)).collect();
        let solids: Vec<usize> =
            cx.s.extruded_outline(&outline, &[], p.elevation_mm, p.build.as_ref().map_or(CEILING_MM, |b| b.lining_mm())).into_iter().collect();
        let kind = if p.lining.is_some() { ".CLADDING." } else { ".CEILING." };
        cx.element(("IFCCOVERING", kind, ""), &p.name, h, layer, &solids)
    } else if let Some(p) = crate::roof_of(e) {
        let kind = match p.kind {
            RoofKind::Shed => ".SHED_ROOF.",
            RoofKind::Gable => ".GABLE_ROOF.",
            RoofKind::Hip => ".HIP_ROOF.",
        };
        let solids = slopes(cx, &p, scale);
        let roof = cx.element(("IFCROOF", kind, ""), &p.name, h, layer, &solids)?;
        roof_edges(cx, &p, roof, i, (h, layer));
        Some(roof)
    } else {
        None
    }
}

/// The gutters, the downpipes, the boards and the soffit of a roof, as its parts.
fn roof_edges(cx: &mut Ctx, p: &crate::RoofParams, roof: usize, i: &crate::Insert, (h, layer): (Handle, &str)) {
    let (sx, sy) = (i.scale.x.signum(), i.scale.y.signum());
    let flip = |v: Vec3| Vec3::new(v.x * sx, v.y * sy, v.z);
    // An outline seen from the side `out`, going round anticlockwise.
    let facing = |ring: &[Vec3], out: Vec3| -> Vec<Vec3> {
        let mut ring: Vec<Vec3> = ring.iter().map(|v| flip(*v)).collect();
        let turns = ring.iter().zip(ring.iter().cycle().skip(1)).fold(Vec3::ZERO, |n, (a, b)| n + (*a - ring[0]).cross(*b - ring[0]));
        if turns.dot(out) < 0.0 {
            ring.reverse();
        }
        ring
    };
    let w = p.works();
    let shape = p.trim.as_ref().and_then(|t| t.gutters.as_ref()).map(|g| g.shape).unwrap_or_default();
    let mut gutters = Vec::new();
    for g in &w.gutters {
        let out = flip(g.out.to3(0.0));
        let (mut a, mut b) = (flip(g.a), flip(g.b));
        // Its section stands upright: seen along the way it is drawn out, the way out is on the right.
        if (b - a).cross(out).z < 0.0 {
            std::mem::swap(&mut a, &mut b);
        }
        let way = (b - a).normalized();
        let place = cx.s.axis3((a.x, a.y, a.z), Some((way.x, way.y, way.z)), Some((out.x, out.y, out.z)));
        let line: Vec<Vec2> = crate::ventilation::gutter_profile(shape, g.girth_mm).into_iter().map(|(x, y)| Vec2::new(x, y)).collect();
        gutters.extend(cx.s.extruded(&sheet(&line, GUTTER_SHEET_MM), &[], place, (0.0, 0.0, 1.0), (b - a).len()));
    }
    let mut pipes = Vec::new();
    for d in &w.pipes {
        for s in d.points.windows(2) {
            let (a, b) = (flip(s[0]), flip(s[1]));
            if a.xy().dist(b.xy()) > 1.0 {
                pipes.extend(cx.s.sloped_solid((a.xy(), a.z), (b.xy(), b.z), Some(d.size_mm), (0.0, 0.0)));
            } else {
                pipes.extend(cx.s.post(a.xy(), d.size_mm, a.z.min(b.z), (a.z - b.z).abs()));
            }
        }
    }
    let mut boards = Vec::new();
    for b in &w.boards {
        let out = b.out.to3(0.0);
        boards.extend(cx.s.plate_in_space(&facing(&b.outline.map(|v| v + out * b.thick_mm), flip(out)), &[], b.thick_mm));
    }
    let down = Vec3::new(0.0, 0.0, -1.0);
    let soffits: Vec<usize> = w.soffits.iter().filter_map(|s| cx.s.plate_in_space(&facing(&s.outline, down), &[], SOFFIT_MM)).collect();
    let named = |what: &str| format!("{} {what}", p.name);
    cx.parts_of(
        roof,
        h,
        layer,
        &[
            (("IFCPIPESEGMENT", ".GUTTER."), named("gutters"), gutters),
            (("IFCPIPESEGMENT", ".RIGIDSEGMENT."), named("downpipes"), pipes),
            (("IFCCOVERING", ".MOLDING."), named("fascia boards"), boards),
            (("IFCCOVERING", ".CLADDING."), named("soffit"), soffits),
        ],
    );
}

/// A curtain wall: its frame, and each panel, door and opening light as a part of it. `at` places its millimetres.
fn curtain(cx: &mut Ctx, p: &crate::CurtainParams, h: Handle, layer: &str, at: &dyn Fn(Vec2) -> Vec2) -> Option<usize> {
    use crate::ventilation::{CURTAIN_BAR_MM, CURTAIN_GLASS_MM, CURTAIN_SOLID_MM, CurtainFill};
    let (w, foot) = (p.build(), p.elevation_mm);
    let mut frame: Vec<usize> = w.mullions.iter().filter_map(|m| cx.s.extruded_outline(&p.mullion_ring(m).map(at), &[], foot, p.height_mm)).collect();
    frame.extend(w.rails.iter().filter_map(|r| cx.s.run_solid(at(r.a), at(r.b), foot + r.z_mm, None, (p.depth_mm, CURTAIN_BAR_MM))));
    let whole = cx.element(("IFCCURTAINWALL", "$", ""), &p.name, h, layer, &frame)?;
    let parts: Vec<_> = w
        .panels
        .iter()
        .map(|q| {
            let (class, thick) = match q.fill {
                CurtainFill::Glazed => (("IFCPLATE", ".CURTAIN_PANEL."), CURTAIN_GLASS_MM),
                CurtainFill::Solid => (("IFCPLATE", ".CURTAIN_PANEL."), CURTAIN_SOLID_MM),
                CurtainFill::Window => (("IFCWINDOW", "$,$,.WINDOW.,.SINGLE_PANEL.,$"), CURTAIN_GLASS_MM),
                CurtainFill::Door => (("IFCDOOR", "$,$,.DOOR.,.SINGLE_SWING_LEFT.,$"), CURTAIN_GLASS_MM),
            };
            let what = if q.fill == CurtainFill::Glazed { p.glazing.label() } else { q.fill.label() };
            let solid = cx.s.run_solid(at(q.a), at(q.b), foot + (q.z0_mm + q.z1_mm) / 2.0, None, (thick, q.z1_mm - q.z0_mm));
            (class, format!("{} {}.{} {what}", p.name, q.bay + 1, q.row + 1), solid.into_iter().collect())
        })
        .collect();
    cx.parts_of(whole, h, layer, &parts);
    Some(whole)
}

/// The posts and the pieces of a fence; a mesh is a plate as thick as its wire, without its privacy slats one by one.
fn fence(cx: &mut Ctx, p: &crate::FenceParams, i: &crate::Insert) -> Vec<usize> {
    use crate::ventilation::FencePart;
    let (sx, sy) = (i.scale.x.signum(), i.scale.y.signum());
    let flip = |v: Vec2| Vec2::new(v.x * sx, v.y * sy);
    let w = p.build();
    let mut solids = Vec::new();
    for q in &w.posts {
        solids.extend(cx.boxed(flip(q.at), flip(q.dir).angle(), q.side_mm, q.side_mm, q.foot_mm, q.top_mm - q.foot_mm));
    }
    let plates = w.plates.iter().filter(|q| q.part != FencePart::PrivacySlat).map(|q| (q.a, q.b, q.low_mm, q.high_mm, q.thick_mm));
    for (a, b, low, high, thick) in plates.chain(w.meshes.iter().map(|m| (m.a, m.b, m.low_mm, m.high_mm, m.wire_mm))) {
        let (a, b) = (flip(a), flip(b));
        // The face on the right of the way from `a` to `b`, the thickness behind it.
        let out = (b - a).normalized().perp() * (-thick / 2.0);
        let (a, b) = (a + out, b + out);
        solids.extend(cx.s.plate_in_space(&[a.to3(low[0]), b.to3(low[1]), b.to3(high[1]), a.to3(high[0])], &[], thick));
    }
    for g in &w.gates {
        solids.extend(gate(cx, g, i));
    }
    solids
}

/// The pieces of a gate; a mesh is a plate as thick as its wire.
fn gate(cx: &mut Ctx, w: &crate::GateBuilt, i: &crate::Insert) -> Vec<usize> {
    let (sx, sy) = (i.scale.x.signum(), i.scale.y.signum());
    let flip = |v: Vec2| Vec2::new(v.x * sx, v.y * sy);
    let mut solids = Vec::new();
    for b in &w.boxes {
        solids.extend(cx.boxed(flip(b.at), flip(b.dir).angle(), b.long_mm, b.deep_mm, b.low_mm, b.high_mm - b.low_mm));
    }
    for p in &w.pieces {
        let n = p.outline.len() / 2;
        let (Some(a), Some(b)) = (p.outline.first(), p.outline.get(n.wrapping_sub(1))) else { continue };
        // The face on the right of the leaf, the thickness behind it.
        let out = (flip(b.xy()) - flip(a.xy())).normalized().perp() * (-p.thick_mm / 2.0);
        let face: Vec<Vec3> = p.outline.iter().map(|v| (flip(v.xy()) + out).to3(v.z)).collect();
        solids.extend(cx.s.plate_in_space(&face, &[], p.thick_mm));
    }
    solids
}

/// The section of a sheet `thick` mm thick bent along `line`.
fn sheet(line: &[Vec2], thick: f64) -> Vec<Vec2> {
    let side = |k: usize| {
        let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
        (b - a).normalized().perp() * thick
    };
    line.iter().copied().chain((0..line.len()).rev().map(|k| line[k] + side(k))).collect()
}

/// A plate for each slope of a roof: where its plane is the lowest of all, it is the roof.
fn slopes(cx: &mut Ctx, p: &crate::RoofParams, scale: Vec2) -> Vec<usize> {
    let (terms, eaves) = (p.height_terms(), p.eaves_outline());
    let height = |t: &(Vec2, f64), v: Vec2| t.0.dot(v) + t.1;
    let mut solids = Vec::new();
    for (k, t) in terms.iter().enumerate() {
        let others = terms.iter().enumerate().filter(|(j, _)| *j != k);
        let slope = others.fold(eaves.clone(), |left, (_, o)| crate::ventilation::cut_by(&left, |v| height(t, v) - height(o, v)));
        let top = slope.iter().map(|v| height(t, *v)).fold(f64::MIN, f64::max);
        let outline: Vec<Vec2> = slope.iter().map(|v| Vec2::new(v.x * scale.x, v.y * scale.y)).collect();
        let fall = Vec2::new(-t.0.x / scale.x, -t.0.y / scale.y);
        solids.extend(cx.s.sloping_outline(&outline, &[], top, ROOF_MM, (fall.len(), fall.angle())));
    }
    solids
}

#[cfg(test)]
mod tests {
    use crate::ventilation::cut_by;
    use cadcraft_geom::{Vec2, shoelace};

    #[test]
    fn the_slopes_of_a_roof_share_its_outline_out() {
        // An L, cut by the ridge of two planes: nothing is lost and nothing counted twice.
        let l: Vec<Vec2> = [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 8.0), (0.0, 8.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        let (low, high) = (cut_by(&l, |p| p.y - 3.0), cut_by(&l, |p| 3.0 - p.y));
        assert!(low.iter().all(|p| p.y <= 3.0) && high.iter().all(|p| p.y >= 3.0));
        assert!((shoelace(&low).abs() + shoelace(&high).abs() - shoelace(&l).abs()).abs() < 1e-9);
    }
}
