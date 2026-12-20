//! A consistency check of the architecture of a space: what a drawing of walls, openings and rooms often gets wrong without anyone seeing it
//! (two openings on top of each other, an opening that goes past the end of its wall piece or is taller than the wall, a room with no name or no area).

use std::collections::BTreeMap;

use serde::Serialize;

use super::space_of;
use crate::{Handle, wall_of};

/// Most objects listed for one kind of problem.
const MAX_LISTED: usize = 200;

/// One kind of problem, how many objects have it and the first of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PlanIssue {
    /// `openingOverlap`, `openingOutside`, `openingTooTall`, `wallEmpty`, `roomUnnamed`, `roomNoArea` or `roomNameTwice`.
    pub kind: String,
    pub count: usize,
    pub handles: Vec<String>,
}

fn push(map: &mut BTreeMap<&'static str, Vec<Handle>>, kind: &'static str, h: Handle) {
    map.entry(kind).or_default().push(h);
}

impl crate::Drawing {
    /// The problems of the architecture of `space`, one entry for each kind found.
    pub fn plan_check(&self, space: &crate::Space) -> Vec<PlanIssue> {
        let mut found: BTreeMap<&'static str, Vec<Handle>> = BTreeMap::new();
        let Some(store) = self.space(space) else { return Vec::new() };
        // The openings, gathered by the piece of wall each is in.
        let mut pieces: BTreeMap<(Handle, usize), Vec<(f64, f64, Handle)>> = BTreeMap::new();
        for e in store.iter() {
            let Some((p, hit)) = self.opening_host(e.handle) else { continue };
            let half = p.width() / 2.0;
            let (a, b) = (hit.along - half, hit.along + half);
            let eps = 1e-6 * (1.0 + hit.end_face.abs());
            if a < hit.start_face - eps || b > hit.end_face + eps {
                push(&mut found, "openingOutside", e.handle);
            }
            let wall_height = self.entity(hit.wall).and_then(|w| wall_of(w)).map(|w| w.height);
            if wall_height.is_some_and(|h| p.height_mm + p.sill_mm > h + 1.0) {
                push(&mut found, "openingTooTall", e.handle);
            }
            pieces.entry((hit.wall, hit.segment)).or_default().push((a, b, e.handle));
        }
        for list in pieces.values_mut() {
            list.sort_by(|x, y| x.0.total_cmp(&y.0));
            for w in list.windows(2) {
                if w[1].0 < w[0].1 - 1e-6 * (1.0 + w[0].1.abs()) {
                    push(&mut found, "openingOverlap", w[1].2);
                }
            }
        }
        let mut names: BTreeMap<String, Vec<Handle>> = BTreeMap::new();
        for e in store.iter() {
            if let Some(w) = wall_of(e) {
                if w.height <= 0.0 || w.centreline().len() < 2 {
                    push(&mut found, "wallEmpty", e.handle);
                }
            } else if let Some(s) = space_of(e) {
                let name = s.name.trim().to_lowercase();
                if name.is_empty() {
                    push(&mut found, "roomUnnamed", e.handle);
                } else {
                    names.entry(name).or_default().push(e.handle);
                }
                if s.area_m2() <= 0.0 {
                    push(&mut found, "roomNoArea", e.handle);
                }
            }
        }
        for hs in names.into_values().filter(|h| h.len() > 1) {
            for h in hs {
                push(&mut found, "roomNameTwice", h);
            }
        }
        found
            .into_iter()
            .map(|(kind, hs)| PlanIssue { kind: kind.into(), count: hs.len(), handles: hs.iter().take(MAX_LISTED).map(|h| format!("{:X}", h.0)).collect() })
            .collect()
    }
}
