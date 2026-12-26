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
    /// `openingOverlap`, `openingOutside`, `openingTooTall`, `wallEmpty`, `roomUnnamed`, `roomNoArea`, `roomNameTwice`, `ceilingNotRoom` (a false ceiling is not at the
    /// height under the ceiling of the room below) or `flexNotNeck` (a flexible duct is not of the diameter of the terminal it ends on).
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
        let mut names: BTreeMap<(String, u64), Vec<Handle>> = BTreeMap::new();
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
                    names.entry((name, crate::storey_key(&e.common.xdata))).or_default().push(e.handle);
                }
                let ceiling = s.options.ceiling_height_m.zip(self.ceiling_of_room(e.handle));
                if ceiling.is_some_and(|(h, (_, c))| (h * 1000.0 - c.elevation_mm).abs() > 1.0) {
                    push(&mut found, "ceilingNotRoom", e.handle);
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
        if *space == crate::Space::Model {
            for n in self.neck_mismatches().into_iter().filter(|n| n.flexible) {
                push(&mut found, "flexNotNeck", n.duct);
            }
        }
        found
            .into_iter()
            .map(|(kind, hs)| PlanIssue { kind: kind.into(), count: hs.len(), handles: hs.iter().take(MAX_LISTED).map(|h| format!("{:X}", h.0)).collect() })
            .collect()
    }
}

/// The limits to check the rooms against. They are the user's own values: nothing is assumed about a regulation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomRules {
    /// Smallest floor area (m²) of the rooms whose name contains the text (case ignored).
    pub minimums: Vec<(String, f64)>,
    /// Smallest ratio of the area of the windows of a room to its floor area.
    pub daylight_ratio: Option<f64>,
}

/// One room of the report.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomReport {
    pub name: String,
    /// The level the room is on; empty when it is on none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    pub area_m2: f64,
    pub window_m2: f64,
    pub daylight_ratio: f64,
    /// `tooSmall` or `daylightLow`.
    pub issues: Vec<String>,
    pub handle: String,
}

/// The distance from `p` to the closed outline.
fn distance_to_outline(outline: &[cadcraft_geom::Vec2], p: cadcraft_geom::Vec2) -> f64 {
    (0..outline.len())
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let ab = b - a;
            let t = if ab.dot(ab) > 0.0 { ((p - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
            (p - (a + ab * t)).len()
        })
        .fold(f64::INFINITY, f64::min)
}

impl crate::Drawing {
    /// Each room of `space` with its area and the area of its windows (those in a wall within 300 mm of its outline), checked against `rules`.
    pub fn room_report(&self, space: &crate::Space, rules: &RoomRules) -> Vec<RoomReport> {
        let Some(store) = self.space(space) else { return Vec::new() };
        let to_units = crate::WallUnits::of(self).to_units(1.0);
        let mut rooms: Vec<(RoomReport, Vec<cadcraft_geom::Vec2>, u64)> = store
            .iter()
            .filter_map(|e| {
                let (p, outline) = self.space_outline(e.handle)?;
                let r = RoomReport {
                    name: p.name.clone(),
                    level: crate::level_of(e).unwrap_or_default(),
                    area_m2: (p.area_m2() * 100.0).round() / 100.0,
                    handle: format!("{:X}", e.handle.0),
                    ..RoomReport::default()
                };
                Some((r, outline, crate::storey_key(&e.common.xdata)))
            })
            .collect();
        for e in store.iter() {
            let Some((p, hit)) = self.opening_host(e.handle) else { continue };
            if !matches!(p.kind, crate::OpeningKind::Window | crate::OpeningKind::Bay) {
                continue;
            }
            let own = crate::storey_key(&e.common.xdata);
            let near = rooms
                .iter()
                .enumerate()
                .filter(|(_, r)| !crate::storeys_apart(r.2, own))
                .map(|(i, (_, o, _))| (i, distance_to_outline(o, hit.foot)))
                .filter(|(_, d)| *d <= 300.0 * to_units)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = near {
                rooms[i].0.window_m2 += p.width_mm * p.height_mm / 1.0e6;
            }
        }
        let mut out: Vec<RoomReport> = rooms.into_iter().map(|(r, ..)| r).collect();
        for r in &mut out {
            r.window_m2 = (r.window_m2 * 100.0).round() / 100.0;
            r.daylight_ratio = if r.area_m2 > 0.0 { (r.window_m2 / r.area_m2 * 1000.0).round() / 1000.0 } else { 0.0 };
            let lower = r.name.to_lowercase();
            if rules.minimums.iter().any(|(m, a)| !m.is_empty() && lower.contains(&m.to_lowercase()) && r.area_m2 < *a) {
                r.issues.push("tooSmall".into());
            }
            if rules.daylight_ratio.is_some_and(|min| r.daylight_ratio < min) {
                r.issues.push("daylightLow".into());
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out.truncate(5000);
        out
    }
}
