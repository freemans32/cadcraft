//! perso-3d (FORK-3D.md): drawing on a work plane, the current UCS when the 3D view draws in it.
//!
//! UCS X, Y, ZAxis and Face tilt the UCS ([`tilt`]). While the work plane is on
//! ([`Session::plane_draw`], set by the 3D view or the `workplane` command), a drawing command's
//! points are coordinates in the UCS's XY plane, and what it drew is put on that plane when it
//! ends ([`place_new`]), in the command's own undo step:
//! - on a plane parallel to the ground (the top of a wall or a box), objects keep their kind and
//!   take the plane's height;
//! - on a tilted plane, lines stay lines and every other curve becomes a 3D polyline through
//!   points along it, which plan views and DXF files show as they are. EXTRUDE takes a closed
//!   one in a plane as a profile.

use std::sync::Arc;

use cadcraft_doc::{Drawing, Entity, EntityKind, Line, Point, Polyline3d, Prim};
use cadcraft_geom::{Vec2, Vec3};
use serde_json::{Value, json};

use super::ucs::point3_param;
use super::{CommandSpec, bad};
use crate::ucs::UcsFrame;
use crate::{EngineError, Result, Session};

/// Commands whose new objects go onto the work plane (by the id before any `.`).
const DRAWING: &[&str] = &["line", "pline", "circle", "arc", "rectang", "polygon", "ellipse", "point", "donut", "spline", "3dpoly", "revcloud"];

/// Notes that go onto the work plane too: they keep their kind, in the plane's own frame.
const NOTES: &[&str] = &["dimlinear", "dimaligned", "dim", "text", "dtext", "mtext"];

/// Below this, a height or a tilt is none.
const TOL: f64 = 1e-9;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("workplane", "Work Plane", run_workplane)
            .params(
                "{on: bool} → {on, plane: {origin, xAxis, yAxis}}. On: the points of drawing commands (LINE, PLINE, CIRCLE, ARC, RECTANG, \
                 POLYGON, ELLIPSE, POINT, DONUT, SPLINE, 3DPOLY, REVCLOUD) are coordinates in the current UCS's XY plane, and what they \
                 draw is put on that plane (a tilted one turns curves into 3D polylines). Set the plane with UCS (face, x, y, zaxis or \
                 3 points).",
            )
            .noundo(),
        CommandSpec::new("devicefit", "Fit Device", run_devicefit).params(
            "{handle (an electrical device), to? ([x, y]: where it goes in plan), height? (mm above the floor)} → {handle}: moves it and sets its \
             height in one step (a device dragged on a façade).",
        ),
    ]
}

fn run_devicefit(s: &mut Session, p: &Value) -> Result<Value> {
    let h = super::curves::handle_param(p, "handle").ok_or_else(|| bad("devicefit", "`handle` (an electrical device) is required"))?;
    let to = match p.get("to") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .and_then(|a| Some(Vec2::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?)))
                .filter(|v| v.is_finite())
                .ok_or_else(|| bad("devicefit", "`to` is [x, y]"))?,
        ),
    };
    let height = match p.get("height") {
        None => None,
        Some(v) => Some(v.as_f64().filter(|v| v.is_finite() && (0.0..=100_000.0).contains(v)).ok_or_else(|| bad("devicefit", "`height` is mm from 0 to 100000"))?),
    };
    let d = s.doc_mut()?;
    let mut dp = d.entity(h).and_then(|e| cadcraft_doc::device_of(e)).ok_or_else(|| bad("devicefit", "`handle` is not an electrical device"))?;
    if let Some(z) = height {
        dp.height_mm = z;
        dp.validate()?;
        d.regenerate_device(h, &dp)?;
    }
    if let Some(at) = to {
        d.move_insert_to(h, at)?;
    }
    Ok(json!({"handle": h.hex()}))
}

fn run_workplane(s: &mut Session, p: &Value) -> Result<Value> {
    let on = p.get("on").and_then(Value::as_bool).ok_or_else(|| bad("workplane", "`on` (true or false) is required"))?;
    s.plane_draw = on;
    let u = s.ucs();
    let v = |v: Vec3| json!([v.x, v.y, v.z]);
    Ok(json!({ "on": on, "plane": { "origin": v(u.origin), "xAxis": v(u.x), "yAxis": v(u.y) } }))
}

/// UCS X and Y (a turn about that axis, `angle` degrees, default 90), ZAxis (`origin` and
/// `zPoint` on the new positive Z axis) and Face (`origin`, `xPoint`, `xyPoint`: three points of
/// the face).
pub(super) fn tilt(s: &mut Session, option: &str, p: &Value) -> Result<()> {
    let u = s.ucs();
    let f = match option {
        "x" | "y" => {
            let deg = match p.get("angle") {
                None | Some(Value::Null) => 90.0,
                Some(v) => v.as_f64().filter(|a| a.is_finite()).ok_or_else(|| bad("ucs", "`angle` must be a finite number of degrees"))?,
            };
            let (sn, c) = deg.to_radians().sin_cos();
            let z = u.z();
            if option == "x" { UcsFrame::new(u.origin, u.x, u.y * c + z * sn) } else { UcsFrame::new(u.origin, u.x * c - z * sn, u.y) }
        }
        "zaxis" | "za" => {
            let o = point3_param("ucs", p, "origin")?.unwrap_or(u.origin);
            let zp = point3_param("ucs", p, "zPoint")?.ok_or_else(|| bad("ucs", "`zPoint` (a point on the new positive Z axis) is required"))?;
            let n = zp - o;
            // X keeps as much of the current X as the new plane holds (else of the current Y).
            let x = [u.x, u.y].into_iter().map(|a| a - n * (a.dot(n) / n.dot(n).max(TOL))).find(|a| a.len() > 1e-6 * n.len());
            x.and_then(|x| UcsFrame::new(o, x, n.cross(x)))
        }
        _ => {
            let get = |k: &str| point3_param("ucs", p, k)?.ok_or_else(|| bad("ucs", format!("`{k}` is required (face: three points of the face)")));
            let (o, x, xy) = (get("origin")?, get("xPoint")?, get("xyPoint")?);
            UcsFrame::new(o, x - o, xy - o)
        }
    };
    let f = f.ok_or_else(|| EngineError::Other("Those points don't define a plane: they lie on one line.".into()))?;
    s.set_ucs(f, "")
}

/// Whether the work plane is on and is not the ground (where drawing needs no help).
fn plane(s: &Session) -> Option<UcsFrame> {
    let u = s.ucs();
    (s.plane_draw && !(u.is_planar() && u.origin.z.abs() <= TOL)).then_some(u)
}

/// Whether a point given to command `id` now is a work plane coordinate: the 3D view asks.
pub fn draws_on_plane(s: &Session, id: &str) -> bool {
    let name = id.split('.').next().unwrap_or(id);
    plane(s).is_some() && (DRAWING.contains(&name) || NOTES.contains(&name))
}

/// After command `id`, which started from `before`: its new objects onto the work plane.
pub(crate) fn place_new(s: &mut Session, before: &Arc<Drawing>, id: &str) {
    lift_new(s, before);
    shift_moved(s, before, id);
    flat_notes(s, before, id);
    let Some(u) = plane(s).filter(|_| draws_on_plane(s, id)) else { return };
    let space = s.space();
    let Ok(d) = s.doc_mut() else { return };
    let new: Vec<_> =
        d.space(&space).map(|st| st.iter().filter(|e| before.entity(e.handle).is_none()).map(|e| e.handle).collect()).unwrap_or_default();
    let mut left = 0;
    for h in new {
        // Heights are counted from the floor of the object's level.
        let floor = d.entity(h).map_or(0.0, |e| cadcraft_3d_render::floor_of(d, e));
        let _ = d.modify_entity(h, |e| {
            if (e.common.extrusion - u.z()).len() <= 1e-9 && !u.is_planar() {
                // Already put there (a command run inside this one).
            } else if u.is_planar() {
                // Turned about Z or not, the points were world ones: only the height moves.
                e.kind.scale_heights(u.origin.z - floor, 0.0);
            } else if !put_on(e, &u) {
                left += 1;
            }
        });
    }
    if left > 0 {
        s.echo(format!("{left} object(s) can't lie in a tilted plane yet and stay in the ground plane."));
    }
}

/// `e`, drawn in `u`'s XY plane coordinates, put on that plane (false: a kind that can't be).
fn put_on(e: &mut Entity, u: &UcsFrame) -> bool {
    let at = |p: Vec2, z: f64| u.origin + u.x * p.x + u.y * p.y + u.z() * z;
    // How far the plane's X is turned from the X its normal alone gives (DXF's arbitrary axis).
    let m = cadcraft_geom::Mat4::ocs(u.z());
    let turn = u.x.dot(m.apply(Vec3::new(0.0, 1.0, 0.0))).atan2(u.x.dot(m.apply(Vec3::new(1.0, 0.0, 0.0))));
    let kind = match &e.kind {
        EntityKind::Text(t) => EntityKind::Text(cadcraft_doc::Text {
            insert: at(t.insert.xy(), t.insert.z),
            align_pt: t.align_pt.map(|p| at(p.xy(), p.z)),
            rotation: t.rotation + turn,
            ..t.clone()
        }),
        EntityKind::MText(t) => EntityKind::MText(cadcraft_doc::MText { insert: at(t.insert.xy(), t.insert.z), rotation: t.rotation + turn, ..t.clone() }),
        EntityKind::Dimension(d) => {
            use cadcraft_doc::DimKind;
            let kind = match d.kind {
                DimKind::Linear { rotation } => DimKind::Linear { rotation: rotation + turn },
                DimKind::Aligned => DimKind::Aligned,
                _ => return false,
            };
            let p = |q: Vec3| at(q.xy(), q.z);
            // Its points matched the plan by chance only: it follows no object.
            EntityKind::Dimension(cadcraft_doc::Dimension {
                kind,
                defpt: p(d.defpt),
                text_mid: p(d.text_mid),
                p13: p(d.p13),
                p14: p(d.p14),
                assoc: Vec::new(),
                block: None,
                ..d.clone()
            })
        }
        EntityKind::Line(l) => EntityKind::Line(Line { a: at(l.a.xy(), l.a.z), b: at(l.b.xy(), l.b.z) }),
        EntityKind::Point(p) => EntityKind::Point(Point { p: at(p.p.xy(), p.p.z), ..p.clone() }),
        EntityKind::Polyline3d(p) => {
            EntityKind::Polyline3d(Polyline3d { points: p.points.iter().map(|q| at(q.xy(), q.z)).collect(), closed: p.closed })
        }
        k => {
            let Some((pts, closed)) = run_of(k) else { return false };
            EntityKind::Polyline3d(Polyline3d { points: pts.into_iter().map(|q| at(q, 0.0)).collect(), closed })
        }
    };
    e.kind = kind;
    e.common.extrusion = u.z();
    true
}

/// A flat curve as one run of points along it, and whether it closes (`None`: not one curve).
fn run_of(k: &EntityKind) -> Option<(Vec<Vec2>, bool)> {
    let prims = k.prims();
    let mut pts: Vec<Vec2> = Vec::new();
    let size = prims.iter().filter_map(|p| match p {
        Prim::Circle(c) => Some(c.radius),
        Prim::Ellipse(e) => Some(e.major.len()),
        Prim::Seg(s) => Some(s.start().dist(s.end())),
        _ => None,
    });
    // ponytail: a chord of 1/500 of the size; keep the exact arcs (xdata) if faceted extrusions show.
    let tol = (size.fold(0.0, f64::max) / 500.0).max(1e-6);
    for p in &prims {
        let mut run = Vec::new();
        match p {
            Prim::Seg(s) => s.tessellate(tol, &mut run),
            Prim::Circle(c) => c.tessellate(tol, &mut run),
            Prim::Ellipse(e) => e.tessellate(tol, &mut run),
            Prim::Spline(sp) => run = sp.tessellate(tol),
            _ => return None,
        }
        for q in run {
            if pts.last().is_none_or(|l| l.dist(q) > TOL) {
                pts.push(q);
            }
        }
    }
    let closed = pts.len() > 2 && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.dist(*b) <= tol * 1e-3 + TOL);
    if closed {
        pts.pop();
    }
    (pts.len() >= 2).then_some((pts, closed))
}

/// A closed 3D polyline lying in one plane, as that plane (origin at its first point) and its
/// points in it, for EXTRUDE.
pub(super) fn plane_of(p: &Polyline3d) -> Option<(UcsFrame, Vec<[f64; 2]>)> {
    let first = *p.points.first()?;
    // Newell's normal: right for any simple polygon, convex or not.
    let n = p
        .points
        .iter()
        .zip(p.points.iter().cycle().skip(1))
        .fold(Vec3::ZERO, |n, (a, b)| n + Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)));
    let far = p.points.iter().map(|q| (*q - first).len()).fold(0.0, f64::max);
    let x = p.points.iter().map(|q| *q - first).find(|v| v.len() > 1e-6 * far)?;
    let f = UcsFrame::new(first, x, n.cross(x))?;
    let local: Vec<Vec3> = p.points.iter().map(|q| f.to_ucs3(*q)).collect();
    // Out of the plane by more than a thousandth of its size: not a profile.
    if !(p.closed && p.points.len() >= 3 && local.iter().all(|q| q.z.abs() <= 1e-3 * far.max(TOL))) {
        return None;
    }
    Some((f, local.iter().map(|q| [q.x, q.y]).collect()))
}

/// Commands that move or copy objects by two points: in a façade, the height between the points
/// moves them up or down too ([`FacadeTrack`]).
pub const SHIFTERS: [&str; 2] = ["move", "copy"];

/// The heights of the façade points the running command was given, and what of them it has
/// applied.
#[derive(Clone, Debug, Default)]
pub struct FacadeTrack {
    pub pts: Vec<f64>,
    /// The object clicked to place a device or an opening: what is placed goes on its level.
    pub host: Option<cadcraft_doc::Handle>,
    applied: usize,
    lifted: std::collections::HashSet<cadcraft_doc::Handle>,
}

impl FacadeTrack {
    /// A new command: its points start again.
    pub fn restart(&mut self) {
        *self = FacadeTrack::default();
    }
}

/// What MOVE moved or COPY copied goes up or down by the height between its base point and its
/// last point (a device or a window takes it as its height or sill).
fn shift_moved(s: &mut Session, before: &Arc<Drawing>, id: &str) {
    let name = id.split('.').next().unwrap_or_default();
    let t = &s.facade;
    if !SHIFTERS.contains(&name) || t.pts.len() < 2 || t.pts.len() == t.applied {
        return;
    }
    let (Some(z0), Some(z1)) = (t.pts.first().copied(), t.pts.last().copied()) else { return };
    s.facade.applied = s.facade.pts.len();
    let dz = z1 - z0;
    if dz.abs() <= 1e-9 {
        return;
    }
    let space = s.space();
    let copy = name == "copy";
    let lifted = s.facade.lifted.clone();
    let Ok(d) = s.doc_mut() else { return };
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let moved: Vec<Arc<Entity>> = d
        .space(&space)
        .map(|st| {
            st.iter()
                .filter(|e| match before.entity(e.handle) {
                    None => copy && !lifted.contains(&e.handle),
                    Some(old) => !copy && !Arc::ptr_eq(old, e),
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let mut left = 0;
    for e in &moved {
        let done = if let Some(mut p) = cadcraft_doc::device_of(e) {
            p.height_mm = (p.height_mm + dz * mm).max(0.0);
            d.regenerate_device(e.handle, &p).is_ok()
        } else if let Some(mut p) = cadcraft_doc::opening_of(e).filter(|p| p.kind == cadcraft_doc::OpeningKind::Window) {
            p.sill_mm = (p.sill_mm + dz * mm).max(0.0);
            d.regenerate_opening(e.handle, &p).is_ok()
        } else {
            let mut ok = false;
            let _ = d.modify_entity(e.handle, |e| ok = shift_z(&mut e.kind, dz));
            ok
        };
        left += usize::from(!done);
    }
    s.facade.lifted.extend(moved.iter().map(|e| e.handle));
    if left > 0 {
        s.echo(format!("{left} object(s) can't move up or down yet and stay at their height."));
    }
}

/// The other annotations and blocks, which can't stand in a tilted plane yet: drawn in a façade, they lie in
/// the ground plane, and the user is told where to put them instead.
fn flat_notes(s: &mut Session, before: &Arc<Drawing>, id: &str) {
    let name = id.split('.').next().unwrap_or_default();
    let note = !NOTES.contains(&name) && (name.starts_with("dim") || ["leader", "qleader", "mleader", "hatch", "bhatch", "insert", "table"].contains(&name));
    if !note || !plane(s).is_some_and(|u| !u.is_planar()) {
        return;
    }
    let space = s.space();
    let made = s.doc().ok().and_then(|d| d.space(&space)).is_some_and(|st| st.iter().any(|e| before.entity(e.handle).is_none()));
    if made {
        s.echo("In a facade, this kind of dimension, leaders, hatches and blocks lie in the ground plane: put them on the 2D drawing of the view (view menu).".to_string());
    }
}

/// Moves `k` up by `dz`; false for a kind that can't be moved up yet.
fn shift_z(k: &mut EntityKind, dz: f64) -> bool {
    let up = |p: &mut Vec3| p.z += dz;
    match k {
        EntityKind::Line(l) => {
            up(&mut l.a);
            up(&mut l.b);
        }
        EntityKind::Point(p) => up(&mut p.p),
        EntityKind::Circle(c) => up(&mut c.center),
        EntityKind::Arc(a) => up(&mut a.center),
        EntityKind::Ellipse(e) => up(&mut e.center),
        EntityKind::Polyline3d(p) => p.points.iter_mut().for_each(up),
        EntityKind::LwPolyline(p) => p.elevation += dz,
        EntityKind::Text(t) => {
            up(&mut t.insert);
            if let Some(a) = &mut t.align_pt {
                up(a);
            }
        }
        EntityKind::Insert(i) => up(&mut i.insert),
        EntityKind::Face3d(f) => f.corners.iter_mut().for_each(up),
        _ => return false,
    }
    true
}

/// Commands that place a device or an opening on a wall: in a façade, the height of the click
/// is their height ([`Session::facade_z`]).
pub const PLACERS: [&str; 2] = ["elecdeviceadd", "openingadd"];

/// What a façade click just placed takes the click's height: a device is fitted there, a window
/// centred there (a door stays on the floor).
fn lift_new(s: &mut Session, before: &Arc<Drawing>) {
    let Some(z) = s.facade_z.take() else { return };
    let host = s.facade.host.take();
    let space = s.space();
    let Ok(d) = s.doc_mut() else { return };
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let new: Vec<_> = d.space(&space).map(|st| st.iter().filter(|e| before.entity(e.handle).is_none()).cloned().collect()).unwrap_or_default();
    // On the storey of the wall clicked, whichever one the plan shows.
    if let Some(level) = host.and_then(|h| d.entity(h)).map(|w| cadcraft_doc::level_of(w).unwrap_or_default()) {
        let hs: Vec<_> = new.iter().map(|e| e.handle).collect();
        let _ = d.set_level(&hs, &level);
    }
    for e in new {
        let at_mm = (z * mm - d.entity(e.handle).map_or(0.0, |e| d.level_elevation_mm(e))).max(0.0);
        let done = if let Some(mut p) = cadcraft_doc::device_of(&e) {
            p.height_mm = at_mm;
            d.regenerate_device(e.handle, &p)
        } else if let Some(mut p) = cadcraft_doc::opening_of(&e).filter(|p| p.kind == cadcraft_doc::OpeningKind::Window) {
            p.sill_mm = (at_mm - p.height_mm / 2.0).max(0.0);
            d.regenerate_opening(e.handle, &p)
        } else {
            Ok(())
        };
        if let Err(err) = done {
            s.echo(err.to_string());
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;
    use cadcraft_doc::EntityKind;

    /// A rectangle drawn on the face of a wall (the plane x = 50) stands in it, and its extrusion
    /// grows out of the face: the solid's box runs from the face along +X.
    #[test]
    fn a_profile_drawn_on_a_face_extrudes_out_of_it() {
        let mut s = Session::new();
        s.execute("ucs", &json!({"option": "face", "origin": [50, 0, 0], "xPoint": [50, 1, 0], "xyPoint": [50, 0, 1]})).unwrap();
        s.execute("workplane", &json!({"on": true})).unwrap();
        let h = s.execute("rectang", &json!({"p1": [10, 0], "p2": [30, 20]})).unwrap()["handle"].clone();
        let r = s.execute("extrude", &json!({"handles": [h], "height": 5})).unwrap();
        let m = s.execute("massprop", &json!({"handles": [r["solids"][0]["handle"]]})).unwrap();
        let sol = &m["solids"][0];
        assert!((sol["volume"].as_f64().unwrap() - 20.0 * 20.0 * 5.0).abs() < 1e-3, "{m}");
        let b: Vec<Vec<f64>> = serde_json::from_value(sol["boundingBox"].clone()).unwrap();
        let (lo, hi) = (&b[0], &b[1]);
        assert!((lo[0] - 50.0).abs() < 1e-6 && (hi[0] - 55.0).abs() < 1e-6, "{b:?}");
        assert!(lo[1] >= 10.0 - 1e-6 && hi[1] <= 30.0 + 1e-6 && lo[2] >= -1e-6 && hi[2] <= 20.0 + 1e-6, "{b:?}");
    }

    /// Off, or on the ground, the work plane changes nothing; on the top of a box, a circle keeps
    /// its kind and takes the top's height.
    #[test]
    fn on_a_level_plane_objects_take_its_height() {
        let mut s = Session::new();
        s.execute("workplane", &json!({"on": true})).unwrap();
        s.execute("ucs", &json!({"option": "origin", "origin": [0, 0, 300]})).unwrap();
        let h = s.execute("circle", &json!({"center": [10, 10], "radius": 5})).unwrap()["handle"].clone();
        let e = s.execute("list", &json!({"handles": [h]})).unwrap().to_string();
        assert!(e.to_lowercase().contains("circle") && e.contains("300"), "{e}");
    }

    /// A façade click's height fits a device there and centres a window on it.
    #[test]
    fn a_facade_click_gives_its_height() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
        s.facade_z = Some(1800.0);
        let dv = s.execute("elecdeviceadd", &json!({"at": [1000, 0], "kind": "wallLight"})).unwrap();
        s.facade_z = Some(1500.0);
        let win = s.execute("openingadd", &json!({"at": [3000, 0], "type": "window", "height": 1000})).unwrap();
        let d = s.doc().unwrap();
        let h = |v: &serde_json::Value, k: &str| cadcraft_doc::Handle::parse_hex(v[k].as_str().or(v[k][0].as_str()).unwrap()).unwrap();
        let p = cadcraft_doc::device_of(d.entity(h(&dv, "handles")).unwrap()).unwrap();
        assert!((p.height_mm - 1800.0).abs() < 1e-6, "{}", p.height_mm);
        let o = cadcraft_doc::opening_of(d.entity(h(&win, "handle")).unwrap()).unwrap();
        assert!((o.sill_mm + o.height_mm / 2.0 - 1500.0).abs() < 1e-6, "centred: sill {}", o.sill_mm);
        assert_eq!(s.facade_z, None, "used once");
    }

    /// A device dragged on a façade moves and takes its height in one undo step.
    #[test]
    fn devicefit_moves_and_lifts_in_one_step() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        let r = s.execute("elecdeviceadd", &json!({"at": [1000, 0], "kind": "socket"})).unwrap();
        let h = r["handles"][0].as_str().unwrap().to_string();
        s.execute("devicefit", &json!({"handle": h, "to": [2000, 0], "height": 1200})).unwrap();
        let read = |s: &Session| {
            let d = s.doc().unwrap();
            let e = d.entity(cadcraft_doc::Handle::parse_hex(&h).unwrap()).unwrap();
            let EntityKind::Insert(i) = &e.kind else { panic!("a block reference") };
            (i.insert.x, cadcraft_doc::device_of(e).unwrap().height_mm)
        };
        let (x, z) = read(&s);
        assert!((x - 2000.0).abs() < 1e-6 && (z - 1200.0).abs() < 1e-6, "{x} {z}");
        s.execute("undo", &json!({})).unwrap();
        let (x, z) = read(&s);
        assert!((x - 1000.0).abs() < 1e-6 && (z - 1200.0).abs() > 1.0, "both undone: {x} {z}");
        assert!(s.execute("devicefit", &json!({"handle": h, "height": -5})).is_err());
    }

    /// In a façade, MOVE and COPY take the height between their points too.
    #[test]
    fn facade_moves_and_copies_go_up() {
        let mut s = Session::new();
        let r = s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
        let h = r["handles"][0].as_str().unwrap().to_string();
        let z_of = |s: &Session, h: &str| {
            let d = s.doc().unwrap();
            let EntityKind::Line(l) = &d.entity(cadcraft_doc::Handle::parse_hex(h).unwrap()).unwrap().kind else { panic!("a line") };
            l.a.z
        };
        s.facade.pts = vec![100.0, 600.0];
        s.execute("move", &json!({"handles": [h], "from": [0, 0], "to": [5, 0]})).unwrap();
        assert!((z_of(&s, &h) - 500.0).abs() < 1e-9, "moved up: {}", z_of(&s, &h));
        s.facade.restart();
        s.facade.pts = vec![0.0, -200.0];
        let before = s.doc().unwrap().model.len();
        s.execute("copy", &json!({"handles": [h], "from": [0, 0], "to": [20, 0]})).unwrap();
        let d = s.doc().unwrap();
        assert_eq!(d.model.len(), before + 1);
        let copy = d.model.iter().last().unwrap().handle.hex();
        assert!((z_of(&s, &copy) - 300.0).abs() < 1e-9 && (z_of(&s, &h) - 500.0).abs() < 1e-9, "the copy down, the original kept");
    }

    /// A dimension and a text drawn in a façade stand in it, on a plane whose X is not the one
    /// its normal gives; the dimension keeps what it measures. A leader can't, and the user is
    /// told so.
    #[test]
    fn notes_drawn_in_a_facade_stand_in_it() {
        let mut s = Session::new();
        // X up the wall: turned a quarter from the plane's own X.
        s.execute("ucs", &json!({"option": "face", "origin": [100, 50, 0], "xPoint": [100, 50, 1], "xyPoint": [99, 50, 0]})).unwrap();
        s.execute("workplane", &json!({"on": true})).unwrap();
        let h = s.execute("dimlinear", &json!({"p1": [0, 0], "p2": [30, 0], "at": [15, 8]})).unwrap()["handle"].clone();
        s.execute("text", &json!({"at": [5, 5], "text": "A", "height": 2})).unwrap();
        assert!(!s.log.iter().any(|l| l.contains("In a facade")), "{:?}", s.log);
        let d = s.doc().unwrap();
        let e = d.entity(cadcraft_doc::Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap();
        let EntityKind::Dimension(dm) = &e.kind else { panic!("a dimension") };
        assert!((dm.measurement - 30.0).abs() < 1e-9 && ((dm.p14 - dm.p13).z.abs() - 30.0).abs() < 1e-9, "{dm:?}");
        let (lo, hi) = cadcraft_3d_render::Scene::of_model(d).bounds().unwrap();
        assert!((lo.y - 50.0).abs() < 1e-6 && (hi.y - 50.0).abs() < 1e-6, "both in the wall's plane: {lo:?} {hi:?}");
        assert!(hi.z - lo.z >= 30.0 && hi.x - lo.x >= 8.0, "drawn up the wall: {lo:?} {hi:?}");
        s.execute("leader", &json!({"points": [[0, 0], [10, 10]], "text": "x"})).unwrap();
        assert!(s.log.iter().any(|l| l.contains("In a facade")), "{:?}", s.log);
    }

    /// On an upper storey: a wall stands on its floor, a window clicked in it goes on that storey
    /// at the click's height, and it does not cut the wall below.
    #[test]
    fn an_upper_storey_stands_on_its_floor() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        for (n, z) in [("Ground", 0), ("First", 2800)] {
            s.execute("leveladd", &json!({"name": n, "elevation": z, "height": 2800})).unwrap();
        }
        let mut walls = Vec::new();
        for n in ["First", "Ground"] {
            s.execute("levelcurrent", &json!({"name": n})).unwrap();
            let r = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
            walls.push(cadcraft_doc::Handle::parse_hex(r["handle"].as_str().or(r["handles"][0].as_str()).unwrap()).unwrap());
        }
        let span = |s: &Session, h| {
            let sc = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
            let z: Vec<f64> = sc.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p.map(|p| p.z)).collect();
            (z.iter().copied().fold(f64::MAX, f64::min), z.iter().copied().fold(f64::MIN, f64::max), z.len())
        };
        let (up, low) = (span(&s, walls[0]), span(&s, walls[1]));
        assert!((up.0 - 2800.0).abs() < 1e-6 && (low.1 - 2800.0).abs() < 1e-6, "{up:?} {low:?}");
        // The ground floor is current; the first floor's wall is clicked.
        s.facade_z = Some(2800.0 + 1500.0);
        s.facade.host = Some(walls[0]);
        let w = s.execute("openingadd", &json!({"at": [2000, 0], "type": "window", "height": 1000})).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(w["handle"].as_str().unwrap()).unwrap();
        let op = cadcraft_doc::opening_of(s.doc().unwrap().entity(h).unwrap()).unwrap();
        assert!((op.sill_mm - 1000.0).abs() < 1e-6, "{}", op.sill_mm);
        assert!(span(&s, h).0 >= 3800.0 - 1e-6, "{:?}", span(&s, h));
        assert_eq!(span(&s, walls[1]).2, low.2, "the wall below keeps its one piece");
        assert!(span(&s, walls[0]).2 > up.2, "the wall above is cut");
        // A solid drawn on the first floor stands on it, and keeps to it when changed.
        s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
        s.execute("box", &json!({"corner": [0, 1000, 0], "length": 100, "width": 100, "height": 100})).unwrap();
        let b = s.doc().unwrap().model.iter().last().unwrap().handle;
        assert!((span(&s, b).0 - 2800.0).abs() < 1e-6, "{:?}", span(&s, b));
        // Hidden with its level.
        s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
        s.execute("levelview", &json!({"others": "hide"})).unwrap();
        assert_eq!(span(&s, walls[0]).2 + span(&s, b).2, 0);
    }
}
