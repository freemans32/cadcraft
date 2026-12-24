//! The doors of a plan drawn as lines: a swing in the gap of a wall, two leaves sliding past each other in a gap, then an arc or a leaf on a wall
//! that has no gap.

use cadcraft_doc::{Drawing, DrawnSwing, EntityKind, Handle, opening_of, straight_sides};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::planconvert::{
    ANY_FIT, Assign, Gap, MAX_MADE, NO_ROOM, NO_WALL, add_opening, bridge_gap, exec, same, set_aside, units_mm, wall_distance, wall_gaps,
    wall_line_point, wall_path,
};
use super::planleft::Left;
use super::planswings::{Says, Swing, WallEnd, doorway, swings};
use crate::{Result, Session};

/// The least of a door's width that must fit where it is drawn: a narrower place is not its own.
const LEAST_FIT: &[f64] = &[1.0, 0.95, 0.9];

/// What the swings gave.
#[derive(Default)]
pub(super) struct Swung {
    /// The doors made, and how many of them are on a layer whose name does not say it.
    pub(super) made: usize,
    pub(super) silent: usize,
    /// The objects of model space whose door is made.
    used: Vec<Handle>,
}

/// Doors from the swings that stand in a gap of a wall, on the layers of the doors and on those, or in the blocks, whose name says nothing. The
/// gap is closed with a piece of the wall that ends at it, and the door hinged as drawn.
pub(super) fn swing_doors(s: &mut Session, a: &Assign, aside: bool) -> Result<Swung> {
    let mm = units_mm(s.doc()?);
    let door_layers = a.layers_of("door").to_vec();
    let found =
        swings(s.doc()?, mm, &|l| if same(l, &door_layers) { Some(Says::Doors) } else { same(l, &a.silent).then_some(Says::Nothing) }, &|b| {
            !a.names_block(b)
        });
    let mut out = Swung::default();
    let (mut ends, mut segs) = (Vec::new(), Vec::new());
    if !found.is_empty() {
        for e in s.doc()?.model.iter() {
            let (Some(path), Some(w)) = (wall_path(e), cadcraft_doc::wall_of(e)) else { continue };
            let thick = w.style.thickness();
            segs.extend(path.windows(2).map(|p| (p[0], p[1], thick)));
            if let ([a, b, ..], [.., y, z]) = (path.as_slice(), path.as_slice()) {
                for (at, from) in [(*a, *b), (*z, *y)] {
                    ends.push(WallEnd { at, out: (at - from).normalized(), thick, style: w.style.name.clone(), height: w.height });
                }
            }
        }
    }
    // Every gap is looked for before one is closed: the piece that closes one is no wall of the plan.
    let doors: Vec<_> = found.iter().take(MAX_MADE).filter_map(|swing| Some((swing, doorway(swing, &found, &ends, &segs, mm)?))).collect();
    for (swing, door) in doors {
        let end = &ends[door.wall];
        // The other leaf of a double door already closed this gap.
        if segs.iter().any(|(a, b, t)| super::roof::dist_to_segment(door.at, *a, *b) * mm < t / 2.0) {
            out.used.push(swing.source);
            continue;
        }
        let piece =
            json!({ "points": [[end.at.x, end.at.y], [door.to.x, door.to.y]], "style": end.style, "height": end.height, "justification": "center" });
        if exec(s, "walladd", &piece).is_err() {
            continue;
        }
        segs.push((end.at, door.to, end.thick));
        let kind = if door.double { "doubleDoor" } else { "door" };
        let hung = hung_as(s.doc()?, swing, door.at);
        if add_opening(s, door.at, kind, door.width * mm, &hung, ANY_FIT).is_ok() {
            out.made += 1;
            out.silent += usize::from(s.doc()?.entity(swing.source).is_none_or(|e| !same(&e.common.layer, &door_layers)));
            out.used.push(swing.source);
        }
    }
    if aside {
        // Only what is a door and nothing else goes: the arc itself, not a block that holds more. The layers of the doors go whole.
        let d = s.doc()?;
        let arcs: Vec<Handle> = out
            .used
            .iter()
            .copied()
            .filter(|h| d.entity(*h).is_some_and(|e| matches!(e.kind, EntityKind::Arc(_)) && !same(&e.common.layer, &door_layers)))
            .collect();
        set_aside(s, &arcs)?;
    }
    Ok(out)
}

/// The side of the wall at `at` that `swing` opens to, the end it is hinged at, and how far it is open when it is not square to the wall, as
/// OPENINGADD takes them. A door square to its wall says no angle: in 3D it is shut, and makes no hole in its façade.
fn hung_as(d: &Drawing, swing: &Swing, at: Vec2) -> Value {
    let Some(hit) = d.wall_under(at, 1e-6) else { return json!({}) };
    let dir = Vec2::from_angle(hit.angle);
    let mut hung = json!({ "flipSide": dir.cross(swing.tip - swing.hinge) < 0.0, "flipHand": (swing.hinge - at).dot(dir) > 0.0 });
    if let Some(open) = swing.open_deg(dir, at, &swing.sides) {
        hung["openDeg"] = json!(open);
    }
    hung
}

/// A thin closed rectangle: a leaf seen from above.
pub(super) struct Leaf {
    pub(super) centre: Vec2,
    pub(super) dir: Vec2,
    pub(super) long: f64,
    pub(super) short: f64,
}

impl Leaf {
    pub(super) fn of(k: &EntityKind) -> Option<Leaf> {
        let EntityKind::LwPolyline(p) = k else { return None };
        let v = &p.vertices;
        if !p.closed || v.len() < 3 {
            return None;
        }
        let side = (0..v.len()).map(|i| v[(i + 1) % v.len()].p - v[i].p).max_by(|a, b| a.len().total_cmp(&b.len()))?;
        let dir = side.normalized();
        let range = |f: &dyn Fn(Vec2) -> f64| v.iter().map(|x| f(x.p)).fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        let ((s0, s1), (u0, u1)) = (range(&|p| p.dot(dir)), range(&|p| dir.cross(p)));
        let normal = Vec2::new(-dir.y, dir.x);
        Some(Leaf { centre: dir * ((s0 + s1) / 2.0) + normal * ((u0 + u1) / 2.0), dir, long: s1 - s0, short: u1 - u0 })
    }

    /// Whether `o` slides past this one: parallel, beside it across, one overlapping the other along.
    fn slides_past(&self, o: &Leaf) -> bool {
        let d = o.centre - self.centre;
        let across = self.dir.cross(d).abs();
        self.dir.cross(o.dir).abs() < 0.03
            && across >= 0.5 * self.short.min(o.short)
            && across <= 3.0 * self.short.max(o.short)
            && d.dot(self.dir).abs() < (self.long + o.long) / 2.0
    }

    /// The door it is in `gap` when it stands open there, with no arc: as wide as the gap, one end at a jamb, the other out of the wall.
    fn open_in(&self, gap: &Gap, mm: f64) -> Option<DrawnSwing> {
        if !(0.75 * gap.len..=1.05 * gap.len).contains(&self.long) {
            return None;
        }
        let ends = [self.centre - self.dir * (self.long / 2.0), self.centre + self.dir * (self.long / 2.0)];
        let jambs = [(gap.a, gap.dir), (gap.a + gap.dir * gap.len, gap.dir * -1.0)];
        let (hinge, free, closed) = jambs.iter().find_map(|(jamb, to)| {
            let at = |p: Vec2| (p - *jamb).dot(*to).abs() * mm <= 150.0 && (p - *jamb).cross(*to).abs() * mm <= gap.thick / 2.0 + 100.0;
            [(ends[0], ends[1]), (ends[1], ends[0])].into_iter().find(|(h, _)| at(*h)).map(|(h, f)| (h, f, *to))
        })?;
        let (leaf, r) = (free - hinge, self.long);
        let open = closed.dot(leaf).clamp(-r, r) / r;
        (open < 10f64.to_radians().cos()).then(|| DrawnSwing {
            hinge,
            ends: [hinge + closed * r, free],
            tip: hinge + closed.rotate(closed.cross(leaf).atan2(closed.dot(leaf)) / 2.0) * r,
        })
    }

    /// The stretch of `gap` it covers, when it stands in it along the wall.
    fn in_gap(&self, gap: &Gap, mm: f64) -> Option<(f64, f64)> {
        let c = self.centre - gap.a;
        let along = c.dot(gap.dir);
        (self.dir.cross(gap.dir).abs() < 0.03 && gap.dir.cross(c).abs() <= gap.thick / 2.0 / mm && along > 0.0 && along < gap.len)
            .then_some(((along - self.long / 2.0).max(0.0), (along + self.long / 2.0).min(gap.len)))
    }
}

/// Doors from what is left on the door layers: leaves sliding past each other in a gap, an arc on a wall, a leaf alone.
pub(super) fn drawn_doors(s: &mut Session, a: &Assign, swung: &Swung) -> Result<(usize, Left)> {
    let layers = a.layers_of("door").to_vec();
    let (mut made, mut left) = (0, Left::default());
    let d = s.doc()?;
    let mm = units_mm(d);
    let near = 1.3 * 450.0 / mm;
    let walls: Vec<Vec<Vec2>> = d.model.iter().filter_map(|e| wall_path(e)).collect();
    if layers.is_empty() || walls.is_empty() {
        return Ok((0, left));
    }
    let on_layer = || d.model.iter().filter(|e| same(&e.common.layer, &layers));
    let arcs: Vec<(Handle, &cadcraft_doc::Arc)> =
        on_layer().filter_map(|e| if let EntityKind::Arc(c) = &e.kind { Some((e.handle, c)) } else { None }).collect();
    let sides: Vec<(Vec2, Vec2)> = on_layer().flat_map(|e| straight_sides(&e.kind)).collect();
    let mut leaves: Vec<Leaf> = on_layer()
        .filter_map(|e| Leaf::of(&e.kind))
        .filter(|l| (500.0..=2500.0).contains(&(l.long * mm)) && l.short * mm <= 200.0)
        // (the leaf an arc is drawn for is that arc's)
        .filter(|l| !arcs.iter().any(|(_, c)| l.centre.dist(c.center.xy()) <= 0.75 * c.radius))
        .collect();
    let mut sliding: Vec<(Vec2, f64)> = Vec::new();
    let mut askew: Vec<(Vec2, f64, Option<Swing>)> = Vec::new();
    for gap in wall_gaps(d, mm) {
        let here: Vec<(usize, (f64, f64))> = leaves.iter().enumerate().filter_map(|(i, l)| Some((i, l.in_gap(&gap, mm)?))).collect();
        let (lo, hi) = here.iter().fold((f64::MAX, f64::MIN), |(lo, hi), (_, r)| (lo.min(r.0), hi.max(r.1)));
        if here.iter().any(|(i, _)| here.iter().any(|(j, _)| i != j && leaves[*i].slides_past(&leaves[*j]))) && hi - lo >= 0.6 * gap.len {
            sliding.push((gap.a + gap.dir * (gap.len / 2.0), gap.len * mm));
            let gone: Vec<usize> = here.iter().map(|h| h.0).collect();
            leaves = leaves.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, l)| l).collect();
        } else if let Some((i, drawn)) = leaves.iter().enumerate().find_map(|(i, l)| Some((i, l.open_in(&gap, mm)?))) {
            leaves.remove(i);
            let swing = Swing { drawn, source: Handle::default(), sides: Vec::new() };
            askew.push((gap.a + gap.dir * (gap.len / 2.0), gap.len * mm, Some(swing)));
        }
    }
    // The door each of the others is: where it is, how wide, and its swing when it has one. A negative width: no wall is near.
    let mut todo = askew;
    for (handle, c) in arcs.iter().filter(|(h, _)| !swung.used.contains(h)) {
        let hinge = c.center.xy();
        // The leaf is on the wall in one of its two positions: the end of the arc on the wall's side is where it closes.
        let ends = [c.start, c.end].map(|t| hinge + Vec2::from_angle(t) * c.radius);
        let mids = ends.map(|p| (hinge + p) / 2.0);
        let (best, dist) =
            mids.into_iter().map(|m| (m, wall_distance(&walls, m))).min_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((hinge, f64::INFINITY));
        let half = (c.end - c.start).rem_euclid(std::f64::consts::TAU) / 2.0;
        let drawn = DrawnSwing { hinge, ends, tip: hinge + Vec2::from_angle(c.start + half) * c.radius };
        let swing = Swing {
            drawn,
            source: *handle,
            sides: sides.iter().filter(|(a, b)| a.dist(hinge).min(b.dist(hinge)) <= 0.2 * c.radius).copied().collect(),
        };
        todo.push(if dist <= near { (wall_line_point(&walls, best), c.radius * mm, Some(swing)) } else { (best, -1.0, None) });
    }
    for (i, l) in leaves.iter().enumerate() {
        // Leaves that slide past each other outside a gap are no swinging doors.
        let slides = leaves.iter().enumerate().any(|(j, o)| i != j && l.slides_past(o));
        let on = !slides && l.long * mm <= 1500.0 && wall_distance(&walls, l.centre) <= near;
        todo.push(if on { (wall_line_point(&walls, l.centre), l.long * mm, None) } else { (l.centre, -1.0, None) });
    }
    for (at, width) in sliding {
        bridge_gap(s, at, width, None);
        if add_opening(s, at, "door", width, &json!({ "style": "sliding" }), LEAST_FIT).is_ok() {
            made += 1;
        } else {
            left.add(NO_ROOM, Some(at));
        }
    }
    for (at, width, swing) in todo.into_iter().take(MAX_MADE) {
        if width < 0.0 {
            left.add(NO_WALL, Some(at));
            continue;
        }
        // A plan's wall lines stop at a doorway: the wall has a gap there, closed with a piece of wall before the opening is put in it.
        // The gap is closed first, so the opening sits in a whole wall and the wall runs through it.
        bridge_gap(s, at, width, None);
        let hung = swing.map_or(json!({}), |w| s.doc().map_or(json!({}), |d| hung_as(d, &w, at)));
        if !taken(s.doc()?, at, width) && add_opening(s, at, "door", width, &hung, LEAST_FIT).is_ok() {
            made += 1;
        } else {
            left.add(NO_ROOM, Some(at));
        }
    }
    Ok((made, left))
}

/// Whether an opening of the wall at `at` already takes the place of one `width` mm wide.
fn taken(d: &Drawing, at: Vec2, width: f64) -> bool {
    let mm = units_mm(d);
    let Some(hit) = d.wall_under(at, 1000.0 / mm) else { return false };
    let dir = Vec2::from_angle(hit.angle);
    d.model.iter().any(|e| {
        let (Some(o), EntityKind::Insert(i)) = (opening_of(e), &e.kind) else { return false };
        let c = i.insert.xy() - at;
        dir.cross(Vec2::from_angle(i.rotation)).abs() < 0.03 && dir.cross(c).abs() * mm < 50.0 && c.dot(dir).abs() * mm < 0.45 * (o.width_mm + width)
    })
}
