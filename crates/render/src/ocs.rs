//! Objects drawn in a tilted plane: an entity whose extrusion direction leans away from the Z axis lies in a plane that is not the plan.
//! The plan view shows what that plane projects to, seen from above; a plane seen edge-on (a circle on a facade, a dimension along it)
//! shrinks to a line.
//!
//! What the file readers leave in the drawing decides what is done here. A point held in 3D (a circle's or an arc's centre, a text's or a
//! solid's corner) is a world point already, and only the shape in the plane is carried to the plan. A point held in 2D (a polyline's vertex, a
//! hatch's loop) is still in the plane's own frame, and is carried to the world as well. An extrusion of (0, 0, ±1) is left to the readers,
//! who mirror what it needs when they read it.

use cadcraft_doc::{Entity, EntityKind, Hatch, HatchLoop, LwPolyline, MText, Solid, Text};
use cadcraft_geom::{Mat4, PolyVertex, Polyline, Vec2, Vec3};

/// Below this, a direction or an area counts as nothing.
const EPS: f64 = 1e-9;
/// Fewest and most chords of a circle.
const CHORDS: std::ops::RangeInclusive<usize> = 16..=720;

/// The plane's frame: where an OCS point stands in the plan, and where a direction points.
struct Frame {
    m: Mat4,
}

impl Frame {
    fn point(&self, p: Vec2, z: f64) -> Vec2 {
        self.m.apply(Vec3::new(p.x, p.y, z)).xy()
    }
    fn dir(&self, v: Vec2) -> Vec2 {
        self.point(v, 0.0) - self.point(Vec2::ZERO, 0.0)
    }
    /// How the plane's area shows in the plan: 1 face on, 0 edge-on, negative seen from behind.
    fn det(&self) -> f64 {
        let (p, q) = (self.dir(Vec2::new(1.0, 0.0)), self.dir(Vec2::new(0.0, 1.0)));
        p.x * q.y - p.y * q.x
    }
    fn edge_on(&self) -> bool {
        self.det().abs() < 1e-6
    }
}

fn polyline(points: Vec<Vec2>, closed: bool) -> EntityKind {
    let vertices = points.into_iter().map(|p| PolyVertex { p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
    EntityKind::LwPolyline(LwPolyline { vertices, closed, const_width: 0.0, elevation: 0.0, plinegen: false })
}

/// The points of an arc of `radius` about `centre` from angle `from` sweeping `sweep` radians, chords no further than `tol` from it.
fn arc_points(centre: Vec2, radius: f64, from: f64, sweep: f64, tol: f64) -> Vec<Vec2> {
    let step = if radius > tol { 2.0 * (1.0 - tol / radius).clamp(-1.0, 1.0).acos() } else { std::f64::consts::FRAC_PI_2 };
    let n = if step > EPS { (sweep / step).ceil() as usize } else { *CHORDS.end() };
    let n = n.clamp(*CHORDS.start() / 4, *CHORDS.end());
    (0..=n).map(|i| Vec2::polar(centre, radius, from + sweep * i as f64 / n as f64)).collect()
}

/// Points `offsets` from `centre` in the plane's frame, as the plan shows them.
fn in_plane(f: &Frame, centre: Vec2, offsets: &[Vec2]) -> Vec<Vec2> {
    offsets.iter().map(|o| centre + f.dir(*o)).collect()
}

/// A hatch loop as the points of its sides, arcs cut into chords.
fn loop_points(l: &HatchLoop, tol: f64) -> Vec<Vec2> {
    Polyline { vertices: l.vertices.clone(), closed: true }.tessellate(tol)
}

/// What an entity with an extrusion other than +Z is in the plan. `None`: it is drawn as it is (extrusion +Z, or a kind that carries no OCS point).
/// `Some(kinds)`: draw these instead, with the extrusion back to +Z (nothing at all when it has no plan view).
pub(crate) fn flatten(e: &Entity, tol: f64) -> Option<Vec<EntityKind>> {
    let n = e.common.extrusion;
    let m = Mat4::ocs(n);
    if !(n.is_finite() && n.len() > 1e-12 && n.x.hypot(n.y) > 1e-3 * n.len()) || !matches!(
        e.kind,
        EntityKind::Circle(_)
            | EntityKind::Arc(_)
            | EntityKind::LwPolyline(_)
            | EntityKind::Text(_)
            | EntityKind::MText(_)
            | EntityKind::Hatch(_)
            | EntityKind::Solid(_)
            | EntityKind::Trace(_)
            | EntityKind::Dimension(_)
    ) {
        return None;
    }
    let f = Frame { m };
    let kinds = match &e.kind {
        EntityKind::Circle(c) => {
            let pts = in_plane(&f, c.center.xy(), &arc_points(Vec2::ZERO, c.radius, 0.0, std::f64::consts::TAU, tol));
            vec![polyline(pts[..pts.len() - 1].to_vec(), true)]
        }
        EntityKind::Arc(a) => {
            let sweep = cadcraft_geom::ccw_sweep(a.start, a.end);
            vec![polyline(in_plane(&f, a.center.xy(), &arc_points(Vec2::ZERO, a.radius, a.start, sweep, tol)), false)]
        }
        EntityKind::LwPolyline(p) => {
            let pts = Polyline { vertices: p.vertices.clone(), closed: p.closed }.tessellate(tol).into_iter().map(|q| f.point(q, p.elevation)).collect();
            vec![polyline(pts, p.closed)]
        }
        EntityKind::Solid(s) | EntityKind::Trace(s) => {
            let corners = s.corners.map(|c| c.xy().to3(0.0));
            let solid = Solid { corners };
            vec![if matches!(e.kind, EntityKind::Trace(_)) { EntityKind::Trace(solid) } else { EntityKind::Solid(solid) }]
        }
        EntityKind::Text(t) => text(&f, t).into_iter().collect(),
        EntityKind::MText(t) => mtext(&f, t).into_iter().collect(),
        EntityKind::Hatch(h) => hatch(&f, h, tol),
        // The measured points are world points already: the plan shows the stretch between them.
        EntityKind::Dimension(d) => {
            let (a, b) = if d.p13 == Vec3::ZERO && d.p14 == Vec3::ZERO { (d.defpt, d.text_mid) } else { (d.p13, d.p14) };
            if a.xy().near(b.xy(), EPS) { Vec::new() } else { vec![polyline(vec![a.xy(), b.xy()], false)] }
        }
        _ => return None,
    };
    Some(kinds)
}

/// The baseline and the up direction of a text as the plan shows them; `None` when either is edge-on.
fn text_dirs(f: &Frame, rotation: f64) -> Option<(Vec2, Vec2)> {
    let (c, s) = (rotation.cos(), rotation.sin());
    let (along, up) = (f.dir(Vec2::new(c, s)), f.dir(Vec2::new(-s, c)));
    (along.len() > EPS && up.len() > EPS).then_some((along, up))
}

fn text(f: &Frame, t: &Text) -> Option<EntityKind> {
    let (along, up) = text_dirs(f, t.rotation)?;
    let place = |p: Vec3| p.xy().to3(0.0);
    Some(EntityKind::Text(Text {
        insert: place(t.insert),
        align_pt: t.align_pt.map(place),
        height: t.height * up.len(),
        rotation: along.angle(),
        width_factor: t.width_factor * along.len() / up.len(),
        oblique: 0.0,
        ..t.clone()
    }))
}

fn mtext(f: &Frame, t: &MText) -> Option<EntityKind> {
    let (along, up) = text_dirs(f, t.rotation)?;
    Some(EntityKind::MText(MText {
        insert: t.insert.xy().to3(0.0),
        height: t.height * up.len(),
        width: t.width * along.len(),
        rotation: along.angle(),
        ..t.clone()
    }))
}

fn hatch(f: &Frame, h: &Hatch, tol: f64) -> Vec<EntityKind> {
    let loops: Vec<(Vec<Vec2>, &HatchLoop)> =
        h.loops.iter().map(|l| (loop_points(l, tol).into_iter().map(|p| f.point(p, h.elevation)).collect(), l)).collect();
    if f.edge_on() {
        return loops.into_iter().map(|(pts, _)| polyline(pts, true)).collect();
    }
    let along = f.dir(Vec2::new(h.angle.cos(), h.angle.sin()));
    let new_loops = loops
        .into_iter()
        .map(|(pts, l)| HatchLoop {
            vertices: pts.into_iter().map(|p| PolyVertex { p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect(),
            ..l.clone()
        })
        .collect();
    vec![EntityKind::Hatch(Hatch {
        loops: new_loops,
        angle: if along.len() > EPS { along.angle() } else { h.angle },
        scale: h.scale * f.det().abs().sqrt(),
        elevation: 0.0,
        origin: f.point(h.origin, h.elevation),
        ..h.clone()
    })]
}
