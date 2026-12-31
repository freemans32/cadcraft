//! Clashes between the ducts and the structure (beams and columns): where a duct's plan outline meets the plan of a beam or a column
//! and their heights overlap. Outlines are approximated by a thick line (rounded ends), which is a little wider at the ends than a
//! rectangle: a report to look at, not a proof. A duct with no altitude is reported as uncertain.

use cadcraft_geom::Vec2;
use serde::Serialize;

use super::{DuctShape, StructKind, struct_of};
use crate::{EntityKind, Handle};

const MAX_CLASHES: usize = 5000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StructClash {
    pub duct: String,
    pub other: String,
    /// `beam` or `column`, and the tag written beside it.
    pub kind: String,
    pub tag: String,
    /// Where they meet, drawing units.
    pub at: [f64; 2],
    /// The duct's altitude is known, so the heights were compared; otherwise only the plan.
    pub certain: bool,
}

/// The smallest distance between segments `a0`–`a1` and `b0`–`b1`, and the points of the two that are nearest.
pub(super) fn nearest(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> (f64, Vec2, Vec2) {
    let on = |p: Vec2, s0: Vec2, s1: Vec2| {
        let d = s1 - s0;
        let t = if d.dot(d) > 0.0 { ((p - s0).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
        s0 + d * t
    };
    // The segments cross: distance zero.
    let (r, s) = (a1 - a0, b1 - b0);
    let den = r.x * s.y - r.y * s.x;
    if den.abs() > 1e-12 {
        let q = b0 - a0;
        let (t, u) = ((q.x * s.y - q.y * s.x) / den, (q.x * r.y - q.y * r.x) / den);
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            let p = a0 + r * t;
            return (0.0, p, p);
        }
    }
    [(a0, b0, b1, false), (a1, b0, b1, false), (b0, a0, a1, true), (b1, a0, a1, true)]
        .into_iter()
        .map(|(p, s0, s1, swap)| {
            let q = on(p, s0, s1);
            if swap { ((p - q).len(), q, p) } else { ((p - q).len(), p, q) }
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .unwrap_or((f64::INFINITY, a0, b0))
}

impl crate::Drawing {
    /// The clashes of the ducts of model space with the beams and columns of their storey, `clearance_mm` being the room to keep around the structure.
    pub fn duct_struct_clashes(&self, clearance_mm: f64) -> Vec<StructClash> {
        let hex = |h: Handle| format!("{:X}", h.0);
        let laid = super::laid_ducts(self);
        let mut ducts = Vec::new();
        let mut structs = Vec::new();
        for e in self.model.iter() {
            if let Some((p, a, b)) = self.duct_ends(e.handle) {
                ducts.push((e.handle, p, a, b, crate::storey_key(&e.common.xdata)));
            } else if let (EntityKind::Insert(i), Some(p)) = (&e.kind, struct_of(e)) {
                structs.push((e.handle, p, Vec2::new(i.insert.x, i.insert.y), i.rotation, i.scale.x, crate::storey_key(&e.common.xdata)));
            }
        }
        let mut out = Vec::new();
        for (hd, dp, a, b, storey) in &ducts {
            let mm = dp.units.mm_per_unit;
            let half_d = dp.plan_width_mm() / 2.0;
            let thick = match dp.shape {
                DuctShape::Round => dp.diameter_mm,
                DuctShape::Rectangular => dp.height_mm,
            };
            for (hs, sp, at, rot, scale, _) in structs.iter().filter(|s| !crate::storeys_apart(s.5, *storey)) {
                let Some(profile) = sp.profile() else { continue };
                let smm = sp.units.mm_per_unit;
                let (s0, s1, reach, top, bottom) = match sp.kind {
                    StructKind::Beam => (*at, *at + Vec2::from_angle(*rot) * (sp.length * scale), profile.b_mm / 2.0, sp.upright_mm(), 0.0),
                    StructKind::Column => (*at, *at, profile.b_mm.max(profile.h_mm) / 2.0, sp.elevation_mm + sp.height_mm, sp.elevation_mm),
                };
                let (dist, p1, p2) = nearest(*a * mm, *b * mm, s0 * smm, s1 * smm);
                if dist > half_d + reach + clearance_mm.max(0.0) {
                    continue;
                }
                // A sloping beam is at its own height where the duct is nearest.
                let (top, bottom) = match sp.kind {
                    StructKind::Beam => {
                        let low = sp.low_at_mm(p2.dist(s0 * smm) / sp.length_mm().max(1.0));
                        (low + top, low + bottom)
                    }
                    StructKind::Column => (top, bottom),
                };
                let certain = dp.altitude_mm().is_some();
                if let Some(low) = dp.altitude_mm().or_else(|| laid.get(hd).copied())
                    && (low >= top + clearance_mm.max(0.0) || low + thick <= bottom - clearance_mm.max(0.0))
                {
                    continue;
                }
                if out.len() < MAX_CLASHES {
                    let mid = (p1 + p2) / 2.0 / mm;
                    out.push(StructClash { duct: hex(*hd), other: hex(*hs), kind: sp.kind.name().into(), tag: sp.name.clone(), at: [mid.x, mid.y], certain });
                }
            }
        }
        out
    }
}
