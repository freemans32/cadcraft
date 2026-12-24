//! How a window drawn as lines is hung: the side its outer sill stands out on, the side and the end its leaf swings to, and how far it is open.

use cadcraft_doc::{Drawing, EntityKind};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::plandoors::Leaf;

/// How far out of its wall a drawn sill may stand, mm.
const SILL_MM: std::ops::RangeInclusive<f64> = 5.0..=300.0;

/// What the lines of `layers` show of the window `width` mm wide at `at`, as OPENINGADD takes it: nothing of what they do not show.
pub(super) fn hung(d: &Drawing, layers: &[String], at: Vec2, width: f64) -> Value {
    let mm = super::planconvert::units_mm(d);
    let Some(hit) = d.wall_under(at, 1000.0 / mm) else { return json!({}) };
    let dir = Vec2::from_angle(hit.angle);
    // Along the wall and across it (left positive), mm, from the middle of the window on the wall's line.
    let local = |p: Vec2| ((p - at).dot(dir) * mm, dir.cross(p - hit.foot) * mm);
    let half = width / 2.0;
    let (mut sill, mut swing): (Option<(bool, f64, f64)>, Option<(bool, bool, f64)>) = (None, None);
    for e in d.model.iter().filter(|e| super::planconvert::same(&e.common.layer, layers)) {
        let sides: Vec<(Vec2, Vec2)> = match &e.kind {
            EntityKind::Line(l) => vec![(l.a.xy(), l.b.xy())],
            EntityKind::LwPolyline(p) => {
                let ends = p.vertices.iter().zip(p.vertices.iter().skip(1).chain(p.vertices.first().filter(|_| p.closed)));
                ends.map(|(a, b)| (a.p, b.p)).collect()
            }
            _ => Vec::new(),
        };
        for (a, b) in sides {
            let ((s0, u0), (s1, u1)) = (local(a), local(b));
            let (lo, hi) = (s0.min(s1), s0.max(s1));
            // The outer edge of the sill: along the wall, out of it, as long as the window or a little longer, in front of it.
            let out = if u0 > 0.0 { u0 - hit.left_mm } else { hit.right_mm - u0 };
            let fits =
                (u0 - u1).abs() < 5.0 && SILL_MM.contains(&out) && hi - lo >= 0.9 * width && hi - lo <= width + 600.0 && (lo + hi).abs() < 200.0;
            if fits && sill.is_none_or(|s| out > s.1) {
                sill = Some((u0 > 0.0, out, ((hi - lo - width) / 2.0).max(0.0)));
            }
        }
        // A leaf askew of the wall, hinged near a jamb.
        let ends = match &e.kind {
            EntityKind::Arc(c) => {
                let (from, sweep) = (c.start, (c.end - c.start).rem_euclid(std::f64::consts::TAU));
                let tip = c.center.xy() + Vec2::from_angle(from + sweep / 2.0) * c.radius;
                (c.radius * mm >= 0.3 * width && c.radius * mm <= 1.1 * width).then(|| (local(c.center.xy()), local(tip), sweep.to_degrees()))
            }
            k => Leaf::of(k).filter(|l| (0.3 * width..=1.1 * width).contains(&(l.long * mm)) && l.short * mm <= 120.0).and_then(|l| {
                let along = l.dir * (l.long / 2.0);
                let (p, q) = (local(l.centre - along), local(l.centre + along));
                let (hinge, tip) = if p.1.abs() < q.1.abs() { (p, q) } else { (q, p) };
                // From the closed position, toward the other jamb.
                let closed = if hinge.0 > 0.0 { -1.0 } else { 1.0 };
                let open = (tip.1 - hinge.1).abs().atan2((tip.0 - hinge.0) * closed).to_degrees();
                (open >= 10.0).then_some((hinge, tip, open))
            }),
        };
        if let Some((hinge, tip, open)) = ends
            && (hinge.0.abs() - half).abs() <= 120.0
            && (hit.right_mm - 100.0..=hit.left_mm + 100.0).contains(&hinge.1)
        {
            swing = Some((tip.1 < hinge.1, hinge.0 > 0.0, open));
        }
    }
    let mut out = json!({});
    if let Some((left, stands, over)) = sill {
        out["flipSide"] = json!(left);
        (out["sillOut"], out["sillOver"]) = (json!(stands.round()), json!(over.round()));
    }
    if let Some((right, end, open)) = swing {
        (out["flipSide"], out["flipHand"], out["openDeg"]) = (json!(right), json!(end), json!(open.round().min(180.0)));
    }
    out
}
