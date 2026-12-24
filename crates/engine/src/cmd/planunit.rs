//! The unit a plan is really drawn in. Many exports declare a wrong one (metres on a drawing in millimetres): the walls and the doors are then
//! looked for at a thousand times their size. What a plan always holds gives it away: the swing of a door is a quarter circle of 600 to 1000 mm
//! with its leaf, and the two faces of a wall are 50 to 500 mm apart.

use cadcraft_doc::{Drawing, EntityKind, HvacUnits};
use cadcraft_geom::{Mat3, Vec2};
use serde_json::Value;

use super::spacedetect::WALL_WORDS;
use super::{bad, ductconvert::says, str_param};
use crate::Result;

/// (name, millimetres, INSUNITS).
pub(super) const ALL: [(&str, f64, i64); 6] = [("mm", 1.0, 4), ("cm", 10.0, 5), ("m", 1000.0, 6), ("in", 25.4, 1), ("ft", 304.8, 2), ("dm", 100.0, 14)];

/// The most objects read, inside the blocks included.
const MAX_READ: usize = 300_000;
/// The most lines of the wall layers compared with each other.
const MAX_FACES: usize = 1500;

/// The unit `unit` asks for: `None` for `auto` or nothing.
pub(super) fn asked(cmd: &'static str, p: &Value) -> Result<Option<(&'static str, f64, i64)>> {
    match str_param(p, "unit") {
        None | Some("auto") => Ok(None),
        Some(u) => ALL.into_iter().find(|x| x.0 == u).map(Some).ok_or_else(|| bad(cmd, "`unit` is auto, mm, cm, m, in or ft")),
    }
}

/// The unit the drawing says it is in.
pub(super) fn declared(d: &Drawing) -> (&'static str, f64, i64) {
    let mm = HvacUnits::of(d).mm_per_unit;
    ALL.into_iter().find(|u| u.1 == mm).unwrap_or(ALL[0])
}

/// What tells the size of a plan, in drawing units: the radius of each door swing, the distance between the faces of each wall.
#[derive(Default)]
struct Clues {
    swings: Vec<f64>,
    faces: Vec<(Vec2, Vec2)>,
    read: usize,
}

/// The straight lines and the arcs of a list of objects.
struct Shapes {
    lines: Vec<(Vec2, Vec2)>,
    quarters: Vec<(Vec2, f64)>,
}

fn walk(d: &Drawing, entities: &cadcraft_doc::EntityStore, m: Mat3, wall: bool, depth: usize, out: &mut Clues) {
    let mut here = Shapes { lines: Vec::new(), quarters: Vec::new() };
    for e in entities.iter() {
        out.read += 1;
        if out.read > MAX_READ {
            return;
        }
        // Objects on layer 0 in a block are on the layer of the reference.
        let on_wall = if e.common.layer == "0" { wall } else { says(&e.common.layer.to_lowercase().replace("porteur", ""), WALL_WORDS) };
        let from = here.lines.len();
        match &e.kind {
            EntityKind::Line(l) => here.lines.push((m.apply(l.a.xy()), m.apply(l.b.xy()))),
            EntityKind::LwPolyline(p) => {
                let close = p.vertices.first().filter(|_| p.closed);
                for (u, v) in p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)) {
                    if u.bulge == 0.0 {
                        here.lines.push((m.apply(u.p), m.apply(v.p)));
                    } else if (u.bulge.abs() - std::f64::consts::FRAC_PI_8.tan()).abs() < 0.03 {
                        // A quarter circle drawn in the polyline of the leaf: its centre is on the bulge's inner side, half a chord from it.
                        let half = (v.p - u.p) / 2.0;
                        let centre = u.p + half + Vec2::new(-half.y, half.x) * u.bulge.signum();
                        here.quarters.push((m.apply(centre), half.len() * std::f64::consts::SQRT_2 * m.scale_factor()));
                    }
                }
            }
            EntityKind::Arc(a) if (75.0..=105.0).contains(&(a.end - a.start).rem_euclid(std::f64::consts::TAU).to_degrees()) => {
                here.quarters.push((m.apply(a.center.xy()), a.radius * m.scale_factor()));
            }
            // Windows are not what is measured, and what CADCraft made already has its size.
            EntityKind::Insert(i) if depth < 5 => {
                if let Some(b) = d.block(&i.block) {
                    walk(d, &b.entities, m.then_before(i.transform(b.base.xy())), on_wall, depth + 1, out);
                }
            }
            _ => {}
        }
        if on_wall && out.faces.len() < MAX_FACES {
            out.faces.extend(here.lines.get(from..).unwrap_or_default());
        }
    }
    // The swing of a door has its leaf: a line as long as its radius from its centre. A bend of a pipe has none.
    for (c, r) in here.quarters {
        let leaf = |(a, b): &(Vec2, Vec2)| (a.dist(*b) - r).abs() <= 0.12 * r && a.dist(c).min(b.dist(c)) <= 0.15 * r;
        if r > 0.0 && here.lines.iter().any(leaf) {
            out.swings.push(r);
        }
    }
}

/// How far the nearest line facing each wall line is (over at least half of the shorter of the two, and longer than it is far).
fn thicknesses(faces: &[(Vec2, Vec2)]) -> Vec<f64> {
    let mut out = Vec::new();
    for (i, (a, b)) in faces.iter().enumerate() {
        let len = a.dist(*b);
        if len <= 0.0 {
            continue;
        }
        let u = (*b - *a) / len;
        let nearest = faces
            .iter()
            .enumerate()
            .filter(|(j, (p, q))| *j != i && p.dist(*q) > 0.0 && ((*q - *p) / p.dist(*q)).cross(u).abs() < 0.01)
            .filter_map(|(_, (p, q))| {
                let off = (*p - *a).cross(u).abs();
                let (s, t) = ((*p - *a).dot(u), (*q - *a).dot(u));
                let shared = s.max(t).min(len) - s.min(t).max(0.0);
                (off > 1e-9 && shared > off && shared >= 0.5 * len.min(p.dist(*q))).then_some(off)
            })
            .min_by(f64::total_cmp);
        out.extend(nearest);
    }
    out
}

/// The unit the doors and walls of the plan are drawn in: the one it declares, or another they say clearly; `None` when they do not say.
pub(super) fn real(d: &Drawing) -> Option<(&'static str, f64, i64)> {
    let said = declared(d);
    // What CADCraft drew keeps the unit it was drawn in, whatever the file declares since.
    let kept = d.model.iter().find_map(|e| cadcraft_doc::wall_of(e).map(|w| w.units.mm_per_unit).or_else(|| Some(cadcraft_doc::duct_of(e)?.units.mm_per_unit)));
    if let Some(unit) = kept.and_then(|mm| ALL.into_iter().find(|u| u.1 == mm)) {
        return Some(unit);
    }
    let mut clues = Clues::default();
    walk(d, &d.model, Mat3::IDENTITY, false, 0, &mut clues);
    let walls = thicknesses(&clues.faces);
    // The doors say it best: the lines of a wall can be its layers, a tenth as far apart as its faces. Faces longer than 100 m are no wall's.
    let longest = clues.faces.iter().map(|(a, b)| a.dist(*b)).fold(0.0, f64::max);
    let most = |votes: &dyn Fn(f64) -> usize| {
        let own = votes(said.1);
        let best = ALL.into_iter().take(3).map(|u| (votes(u.1), u)).fold((own, said), |a, b| if b.0 > a.0 { b } else { a });
        (own, best.0, best.1)
    };
    let (_, n, unit) = most(&|mm| clues.swings.iter().filter(|r| (550.0..=1300.0).contains(&(*r * mm))).count());
    if n > 0 {
        return Some(unit);
    }
    let (own, n, unit) = most(&|mm| if mm != said.1 && longest * mm > 100_000.0 { 0 } else { walls.iter().filter(|t| (50.0..=500.0).contains(&(*t * mm))).count() });
    (n >= 2 && (unit == said || n > 2 * own)).then_some(unit)
}
