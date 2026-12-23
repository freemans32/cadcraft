//! perso-3d (FORK-3D.md): editing what is drawn in a façade. While a command that turns, mirrors,
//! trims or hatches runs in a tilted work plane, the drawing it sees holds only the objects of that
//! plane, laid flat in the plane's own coordinates ([`enter`]); what it did is then put back in the
//! plane and in the whole drawing ([`leave`]). So every such command works there unchanged, and
//! never meets the plan's own objects. What no file keeps in a tilted plane (texts, hatches,
//! leaders, blocks, tables) becomes a block of 3D strokes ([`in_block`]), the same in any program.

use std::sync::Arc;

use cadcraft_color::Color;
use cadcraft_doc::{Block, Common, Drawing, Entity, EntityKind, EntityStore, Face3d, Insert, Line, LwPolyline, Point, Polyline3d, Space};
use cadcraft_geom::{Mat4, PolyVertex, Vec3};

use super::workplane::{plane, put_on};
use crate::Session;
use crate::ucs::UcsFrame;

/// Commands that change or fill what is drawn in the plane (by the id before any `.`).
pub const EDITORS: &[&str] = &[
    "rotate", "mirror", "scale", "offset", "trim", "extend", "fillet", "chamfer", "break", "lengthen", "join", "divide", "measure", "hatch", "bhatch",
];

/// The most strokes a block takes; more is a pattern too fine for its wall.
const MAX_STROKES: usize = 50_000;

/// The whole drawing, and its plane's objects as [`enter`] laid them flat.
pub(crate) struct Flat {
    whole: Arc<Drawing>,
    flat: EntityStore,
    u: UcsFrame,
}

/// How far the plane's X is turned from the X its normal alone gives (DXF's arbitrary axis).
pub(super) fn turn_of(u: &UcsFrame) -> f64 {
    let m = Mat4::ocs(u.z());
    u.x.dot(m.apply(Vec3::new(0.0, 1.0, 0.0))).atan2(u.x.dot(m.apply(Vec3::new(1.0, 0.0, 0.0))))
}

/// `e` in the plane's coordinates, if it lies in it (as [`put_on`] put it there).
fn laid_flat(e: &Entity, u: &UcsFrame) -> Option<Entity> {
    if (e.common.extrusion.normalized() - u.z()).len() > 1e-6 {
        return None;
    }
    let at = |p: Vec3| {
        let q = u.to_ucs3(p);
        (q.z.abs() <= 1e-6 * (1.0 + q.x.abs().max(q.y.abs()))).then(|| q.xy().to3(0.0))
    };
    let kind = match &e.kind {
        EntityKind::Line(l) => EntityKind::Line(Line { a: at(l.a)?, b: at(l.b)? }),
        EntityKind::Point(p) => EntityKind::Point(Point { p: at(p.p)?, ..p.clone() }),
        EntityKind::Polyline3d(p) => {
            let vertices = p.points.iter().map(|q| Some(PolyVertex { p: at(*q)?.xy(), ..PolyVertex::default() })).collect::<Option<Vec<_>>>()?;
            EntityKind::LwPolyline(LwPolyline { vertices, closed: p.closed, const_width: 0.0, elevation: 0.0, plinegen: false })
        }
        EntityKind::Dimension(d) => {
            let kind = match d.kind {
                cadcraft_doc::DimKind::Linear { rotation } => cadcraft_doc::DimKind::Linear { rotation: rotation - turn_of(u) },
                cadcraft_doc::DimKind::Aligned => cadcraft_doc::DimKind::Aligned,
                _ => return None,
            };
            EntityKind::Dimension(cadcraft_doc::Dimension {
                kind,
                defpt: at(d.defpt)?,
                text_mid: u.to_ucs3(d.text_mid).xy().to3(0.0),
                p13: at(d.p13)?,
                p14: at(d.p14)?,
                block: None,
                ..d.clone()
            })
        }
        _ => return None,
    };
    Some(Entity { handle: e.handle, common: Common { extrusion: Vec3::Z, ..e.common.clone() }, kind })
}

/// Before a step of command `id`: the drawing reduced to the work plane's objects, laid flat.
/// `None` when the command is not one of [`EDITORS`] or draws on the ground.
pub(crate) fn enter(s: &mut Session, id: &str) -> Option<Flat> {
    let u = plane(s).filter(|u| !u.is_planar())?;
    if !EDITORS.contains(&id.split('.').next().unwrap_or(id)) || s.space() != Space::Model {
        return None;
    }
    let st = s.state_mut().ok()?;
    let whole = Arc::clone(&st.doc);
    let mut flat = EntityStore::new();
    whole.model.iter().filter_map(|e| laid_flat(e, &u)).for_each(|e| flat.push(e));
    Arc::make_mut(&mut st.doc).model = flat.clone();
    Some(Flat { whole, flat, u })
}

/// After that step: what it did, put back in the plane and in the whole drawing.
pub(crate) fn leave(s: &mut Session, f: Flat) {
    let Flat { whole, flat, u } = f;
    let Ok(st) = s.state_mut() else { return };
    if st.doc.model.same_as(&flat) {
        // Nothing changed: the very same drawing, so nothing to undo.
        st.doc = whole;
        return;
    }
    let mut left = 0;
    let d = Arc::make_mut(&mut st.doc);
    let done = std::mem::replace(&mut d.model, whole.model.clone());
    for e in flat.iter().filter(|e| !done.contains(e.handle)) {
        d.model.remove(e.handle);
    }
    for e in done.iter() {
        let old = flat.get(e.handle);
        if old.is_some_and(|o| Arc::ptr_eq(o, e) || **o == **e) {
            continue;
        }
        let mut e = e.as_ref().clone();
        if !put_on(&mut e, &u) && !in_block(d, &mut e, &u) {
            left += 1;
            continue;
        }
        if old.is_some() {
            d.model.replace(e);
        } else {
            d.model.push(e);
        }
    }
    if left > 0 {
        s.echo(format!("{left} object(s) can't be drawn on this plane and were left out."));
    }
}

/// `e`, drawn flat in `u`'s coordinates, turned into a reference to a block of its strokes in that
/// plane; false when it draws nothing, or far too much.
pub(super) fn in_block(d: &mut Drawing, e: &mut Entity, u: &UcsFrame) -> bool {
    e.common.extrusion = Vec3::Z;
    let (drawn, ink) = cadcraft_3d_render::strokes(d, e);
    if drawn.truncated || drawn.tris.is_empty() && drawn.segs.is_empty() || drawn.tris.len() + drawn.segs.len() > MAX_STROKES {
        return false;
    }
    let world = |p: Vec3| u.to_wcs3(p.xy().to3(0.0));
    // The object's own colour follows the reference; others (the parts of a block) are kept.
    let common = |rgb, aci7: bool| {
        let color = if (rgb, aci7) == ink {
            Color::ByBlock
        } else if aci7 {
            Color::Index(7)
        } else {
            Color::True(rgb)
        };
        Common { layer: "0".into(), color, ..Common::default() }
    };
    let mut parts: Vec<(Common, EntityKind)> = Vec::new();
    let mut run: Vec<Vec3> = Vec::new();
    let mut of = None;
    let mut end = |run: &mut Vec<Vec3>, of: Option<(cadcraft_color::Rgb, bool)>| {
        let pts = std::mem::take(run);
        let Some((rgb, aci7)) = of else { return };
        let kind = match pts[..] {
            [a, b] => EntityKind::Line(Line { a, b }),
            [_, _, _, ..] => EntityKind::Polyline3d(Polyline3d { points: pts, closed: false }),
            _ => return,
        };
        parts.push((common(rgb, aci7), kind));
    };
    // Strokes that follow one another are one polyline.
    for g in &drawn.segs {
        let (a, b, ink) = (world(g.a), world(g.b), Some((g.rgb, g.aci7)));
        if of != ink || run.last() != Some(&a) {
            end(&mut run, of);
            run.push(a);
            of = ink;
        }
        run.push(b);
    }
    end(&mut run, of);
    for t in &drawn.tris {
        let [a, b, c] = t.p.map(world);
        parts.push((common(t.rgb, t.rgb == ink.0 && ink.1), EntityKind::Face3d(Face3d { corners: [a, b, c, c], hidden_edges: 15 })));
    }
    let name = (1..).map(|k| format!("FACADE-{k}")).find(|n| d.block(n).is_none()).unwrap_or_default();
    let mut b = Block::new(&name);
    for (common, kind) in parts {
        b.entities.push(Entity { handle: d.new_handle(), common, kind });
    }
    d.blocks.insert(name.clone(), Arc::new(b));
    // Its strokes are where they are in the world, whatever the floor of its level.
    let level = cadcraft_doc::level_of(e).unwrap_or_default();
    e.common.xdata = cadcraft_doc::with_level(&[], &level);
    let floor = cadcraft_3d_render::floor_of(d, e);
    e.kind = EntityKind::Insert(Insert {
        block: name,
        insert: Vec3::new(0.0, 0.0, -floor),
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
        clip: None,
    });
    true
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// A session drawing on the wall y = 50, X to the east and Y up.
    fn facade() -> Session {
        let mut s = Session::new();
        s.execute("ucs", &json!({"option": "face", "origin": [100, 50, 0], "xPoint": [101, 50, 0], "xyPoint": [100, 50, 1]})).unwrap();
        s
    }

    fn on(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute("workplane", &json!({"on": true})).unwrap();
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    fn bounds(s: &Session) -> (Vec3, Vec3) {
        cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().unwrap()
    }

    fn near(a: Vec3, b: [f64; 3]) -> bool {
        (a - Vec3::new(b[0], b[1], b[2])).len() < 1e-6
    }

    /// Editing commands work in the façade: a rectangle mirrored about a line up the wall and one
    /// offset stay on the wall; what the plan holds is not touched, and one undo takes a command back.
    #[test]
    fn editing_commands_work_in_the_plane() {
        let mut s = facade();
        s.execute("line", &json!({"points": [[0, 0], [500, 9]]})).unwrap();
        let plan = s.doc().unwrap().model.iter().next().unwrap().clone();
        let h = on(&mut s, "rectang", json!({"p1": [10, 10], "p2": [30, 25]}))["handle"].clone();
        on(&mut s, "mirror", json!({"handles": [h], "p1": [40, 0], "p2": [40, 10]}));
        on(&mut s, "offset", json!({"handle": h, "distance": 2, "side": [20, 100]}));
        let d = s.doc().unwrap();
        assert_eq!(d.model.len(), 4);
        assert!(Arc::ptr_eq(d.entity(plan.handle).unwrap(), &plan), "the plan's line is the very same");
        let mut t = s;
        t.execute("erase", &json!({"handles": [plan.handle.hex()]})).unwrap();
        let (lo, hi) = bounds(&t);
        assert!(near(lo, [108.0, 50.0, 8.0]) && near(hi, [170.0, 50.0, 27.0]), "{lo:?} {hi:?}");
        t.execute("undo", &json!({})).unwrap();
        t.execute("undo", &json!({})).unwrap();
        assert_eq!(t.doc().unwrap().model.len(), 3, "the offset undone in one step");
    }

    /// A hatch fills what is drawn on the wall, a text, a leader, a radius and a block stand on it,
    /// and all are still there, on the wall, after DXF took them.
    #[test]
    fn notes_and_hatches_stand_on_the_wall() {
        let mut s = facade();
        s.execute("circle", &json!({"center": [0, 0], "radius": 3})).unwrap();
        let c = s.doc().unwrap().model.iter().next().unwrap().handle.hex();
        s.execute("block", &json!({"name": "LAMP", "base": [0, 0], "handles": [c], "keep": "delete"})).unwrap();
        let h = on(&mut s, "rectang", json!({"p1": [10, 10], "p2": [30, 25]}))["handle"].clone();
        on(&mut s, "hatch", json!({"handles": [h], "pattern": "ANSI31", "scale": 1}));
        on(&mut s, "text", json!({"at": [10, 30], "text": "ABC", "height": 5}));
        on(&mut s, "leader", json!({"points": [[30, 25], [40, 40]], "text": "x"}));
        on(&mut s, "insert", json!({"name": "LAMP", "at": [50, 20]}));
        let (lo, hi) = bounds(&s);
        assert!((lo.y - 50.0).abs() < 1e-6 && (hi.y - 50.0).abs() < 1e-6, "all on the wall: {lo:?} {hi:?}");
        assert!((hi.x - 153.0).abs() < 0.1 && hi.z >= 40.0, "{hi:?}");
        assert!(!s.log.iter().any(|l| l.contains("ground plane")), "{:?}", s.log);
        // Only kinds every file keeps in space, in blocks at the origin.
        for e in s.doc().unwrap().model.iter() {
            assert!(matches!(e.kind, EntityKind::Polyline3d(_) | EntityKind::Insert(_)), "{:?}", e.kind);
        }
    }

    /// In the plan nothing changes: the same commands see the whole drawing.
    #[test]
    fn the_ground_is_edited_as_before() {
        let mut s = Session::new();
        s.execute("workplane", &json!({"on": true})).unwrap();
        assert!(enter(&mut s, "mirror").is_none());
    }

    /// A click on a line at TRIM's prompt cuts it where it was clicked, at the circle it crosses.
    #[test]
    fn a_click_trims_in_the_plane() {
        let mut s = facade();
        on(&mut s, "circle", json!({"center": [600, 100], "radius": 50}));
        on(&mut s, "line", json!({"points": [[500, 100], [700, 100]]}));
        let line = |s: &Session| {
            let l = s.doc().unwrap().model.iter().find_map(|e| if let EntityKind::Line(l) = &e.kind { Some((e.handle, l.clone())) } else { None });
            l.unwrap()
        };
        let (h, before) = line(&s);
        s.start("trim").unwrap();
        s.input_object(h, Some(cadcraft_geom::Vec2::new(690.0, 100.0))).unwrap();
        let _ = s.input(crate::Input::Enter);
        let (_, after) = line(&s);
        assert!(((before.a - before.b).len() - 200.0).abs() < 1e-6);
        assert!(((after.a - after.b).len() - 150.0).abs() < 0.5, "{after:?}");
        assert!((after.a.y - 50.0).abs() < 1e-6 && (after.a.z - 100.0).abs() < 1e-6, "still on the wall: {after:?}");
    }
}
