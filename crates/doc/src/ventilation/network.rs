//! The network of ducts drawn from an air handling unit, read back from where their ends meet:
//! nothing about it is stored, so moving or erasing a duct changes it at the next reading.

use cadcraft_geom::Vec2;
use cadcraft_hvac::{DesignCriteria, Fitting, Network, NetworkReport, Section, Segment, SegmentKind, Terminal, size_network};

use super::duct::{AXIS_REACH, interior_cut};
use super::{
    AccessoryParams, AhuParams, AirDirection, DuctElbow, DuctKind, DuctParams, DuctReducer, DuctShape, HvacUnits, Loss, RiserParams, RiserSize,
    TerminalParams, accessory_of, ahu_of, ducted_terminal_of, invalid, riser_of,
};
use crate::{EntityKind, Handle, Result, storey_key};

/// Most ducts one drawing's networks are read from.
pub const MAX_DUCTS: usize = 5_000;
/// What is kept back from the height available, mm, unless a sizing says otherwise.
pub const DEFAULT_MARGIN_MM: f64 = 100.0;
/// Distance, in millimetres, within which two ends are one point.
const MEET_MM: f64 = 10.0;
/// Distance, in millimetres, within which a duct end is on an air handling unit: a click near its face.
const UNIT_MEET_MM: f64 = 100.0;
/// Turn, in degrees, from which a duct run needs a 45° elbow, and a 90° elbow.
const ELBOW_45_DEG: f64 = 10.0;
const ELBOW_90_DEG: f64 = 67.5;
/// Wall roughness of a flexible duct, mm: far above spiral steel's 0.15. An indicative value.
pub const FLEX_ROUGHNESS_MM: f64 = 3.0;

/// One air handling unit's ducts of one air direction as a network ready to size. A double-flux
/// unit has two: its supply ducts with the supply terminals, its extract ducts with the extract ones.
/// A duct leaving a junction at more than this many degrees from the way the air comes lies on the one it leaves.
const STACKED_BACK_DEG: f64 = 170.0;
/// A step needs at least this much straight run beyond its own length, mm, to be moved off a bend.
pub(super) const STEP_CLEARANCE_MM: f64 = 100.0;
/// Two runs' altitudes differ when they are this far apart, mm.
const LEVEL_TOLERANCE_MM: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct DuctNetwork {
    pub ahu: Handle,
    pub air: AirDirection,
    pub network: Network,
    /// The duct of each segment of `network`, in the same order.
    pub ducts: Vec<Handle>,
    /// How far each duct turns from the one it continues, degrees (positive to the left of the air's
    /// way), when that is a bare elbow: no tee, no more than a bend.
    pub elbow_turns_deg: Vec<Option<f64>>,
    /// The altitude of each duct's underside, mm, where a height zone it runs in gives one.
    pub bottoms_mm: Vec<Option<f64>>,
    /// Whether each duct is entered by its far end (the air runs from its end to its origin).
    pub entered_at_end: Vec<bool>,
    /// For a duct that starts on a unit's collar whose orifice has a size, that size's width, mm: sizing joins them by a reducer.
    pub collar_widths_mm: Vec<Option<f64>>,
    /// Ducts connected to the unit that lead to no terminal, so are left out of the sizing.
    pub dangling: Vec<Handle>,
    /// The risers the runs of this network end on (on the roof plan): they are sized for the flow typed on them.
    pub riser_ends: Vec<Handle>,
    /// Terminals that no duct of their air direction reaches (set on the first network only).
    pub unconnected: Vec<Handle>,
    /// The accessories whose loss is in this network.
    pub accessories: Vec<Handle>,
    /// The balancing dampers among them, each with the segment it is on.
    pub dampers: Vec<(Handle, usize)>,
    /// The silencers among them, each with the segment it is on.
    pub silencers: Vec<(Handle, usize)>,
    /// All of them, each with the segment it is on, and the terminal at the end of each segment.
    pub on_segments: Vec<(Handle, usize)>,
    pub terminals: Vec<Option<Handle>>,
    /// The constant flow modules and the variable volume boxes among them, each with the segment it is on.
    pub regulators: Vec<(Handle, usize)>,
    /// Accessories on no duct (set on the first network only).
    pub unplaced: Vec<Handle>,
    /// Ducts no unit reaches (set on the first network only), and how many ducts the drawing has.
    pub isolated: Vec<Handle>,
    pub duct_count: usize,
}

struct Duct {
    handle: Handle,
    /// The storey it is on ([`crate::storey_key`]), as for what follows.
    storey: u64,
    params: DuctParams,
    a: Vec2,
    b: Vec2,
}

/// A terminal found in the drawing: where it is and how it is turned.
struct TerminalAt {
    handle: Handle,
    storey: u64,
    params: TerminalParams,
    at: Vec2,
    rotation: f64,
}

impl TerminalAt {
    /// Whether a duct ending at `end` reaches this terminal: it is on its face, or within `reach`
    /// of it (a click snapped to the face's edge is not at the centre).
    fn is_reached(&self, end: Vec2, reach: f64) -> bool {
        let half = self.params.half();
        let local = (end - self.at).rotate(-self.rotation);
        let neck = self.params.units.to_units(self.params.model.neck_mm) / 2.0;
        local.x.abs() <= half.x.max(neck) + reach && local.y.abs() <= half.y.max(neck) + reach
    }
}

/// A riser found in the drawing: its shaft outline in drawing coordinates. On a floor plan it is where
/// the ducts start; on the roof plan the ducts of a unit end on it, with the flow typed on it.
struct RiserAt {
    handle: Handle,
    storey: u64,
    params: RiserParams,
    outline: Vec<Vec2>,
}

impl RiserAt {
    /// Whether `q` is in the shaft or within `reach` of its edge (a click lands on a line's edge).
    fn reaches(&self, q: Vec2, reach: f64) -> bool {
        cadcraft_geom::point_in_polygon(&self.outline, q)
            || self.outline.iter().zip(self.outline.iter().cycle().skip(1)).any(|(a, b)| {
                let e = *b - *a;
                let t = if e.len() > 0.0 { ((q - *a).dot(e) / e.dot(e)).clamp(0.0, 1.0) } else { 0.0 };
                (*a + e * t - q).len() <= reach
            })
    }
}

/// Whether riser `r` stands for the ends at `p` on `storey`: it is on that storey, or no riser of that storey is there.
fn riser_serves(risers: &[RiserAt], r: &RiserAt, storey: u64, p: Vec2) -> bool {
    r.storey == storey || !risers.iter().any(|o| o.storey == storey && o.reaches(p, 0.0))
}

struct Node {
    duct: usize,
    parent: Option<usize>,
    /// The end the run is entered by, and the end it leaves by.
    from: Vec2,
    to: Vec2,
    terminal: Option<(Handle, f64, f64)>,
    /// The orifice of the unit's collar the run starts on: a reducer joins it to the run when their widths differ.
    collar_size: Option<RiserSize>,
    /// The run ends in the open: no terminal, but the air leaves or comes in freely there.
    open: bool,
    fittings: Vec<Fitting>,
    terminals_below: usize,
}

impl crate::Drawing {
    /// The networks of every air handling unit in model space. Several units may not share a duct:
    /// a duct is read once, for the first unit that reaches it.
    pub fn duct_networks(&self) -> Result<Vec<DuctNetwork>> {
        self.duct_networks_with_margin(DEFAULT_MARGIN_MM)
    }

    /// [`Self::duct_networks`] keeping `margin_mm` back from the height available (for hangers,
    /// insulation and tolerances).
    pub fn duct_networks_with_margin(&self, margin_mm: f64) -> Result<Vec<DuctNetwork>> {
        let units = HvacUnits::of(self);
        let tol = units.to_units(MEET_MM);
        let mut ducts = Vec::new();
        let mut ahus: Vec<(Handle, AhuParams, Vec2, f64, u64)> = Vec::new();
        let mut terminals: Vec<TerminalAt> = Vec::new();
        let mut accessories: Vec<(Handle, AccessoryParams, Vec2, u64)> = Vec::new();
        let mut risers: Vec<RiserAt> = Vec::new();
        for e in self.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            let storey = storey_key(&e.common.xdata);
            if let Some((params, a, b)) = self.duct_ends(e.handle) {
                if ducts.len() >= MAX_DUCTS {
                    return Err(invalid(format!("The drawing has more than {MAX_DUCTS} ducts.")));
                }
                ducts.push(Duct { handle: e.handle, storey, params, a, b });
            } else if let Some(p) = ahu_of(e) {
                ahus.push((e.handle, p, Vec2::new(i.insert.x, i.insert.y), i.rotation, storey));
            } else if let Some(p) = ducted_terminal_of(e) {
                terminals.push(TerminalAt { handle: e.handle, storey, params: p, at: Vec2::new(i.insert.x, i.insert.y), rotation: i.rotation });
            } else if let Some(p) = accessory_of(e) {
                accessories.push((e.handle, p, Vec2::new(i.insert.x, i.insert.y), storey));
            } else if let Some(p) = riser_of(e) {
                let (s, c) = i.rotation.sin_cos();
                let outline = p.outline.iter().map(|v| Vec2::new(i.insert.x + v.x * c - v.y * s, i.insert.y + v.x * s + v.y * c)).collect();
                risers.push(RiserAt { handle: e.handle, storey, params: p, outline });
            }
        }
        // Where the height available is given: height zones first (a beam is more particular than a
        // room), then spaces. Each carries its outline, its height, the altitude of the underside and its storey.
        let mut voids: Vec<(Vec<Vec2>, f64, Option<f64>, u64)> = Vec::new();
        for e in self.model.iter() {
            if let Some((z, outline)) = self.zone_outline(e.handle) {
                voids.push((outline, z.void_height_mm, z.bottom_mm, storey_key(&e.common.xdata)));
            }
        }
        for e in self.model.iter() {
            if let Some((sp, outline)) = self.space_outline(e.handle)
                && let Some(h) = sp.void_height_mm
            {
                voids.push((outline, h, None, storey_key(&e.common.xdata)));
            }
        }
        // The altitude given to a collar of a unit, with where its tip is and the direction of its air.
        let mut collar_levels: std::collections::HashMap<Handle, Vec<(Vec2, AirDirection, f64)>> = std::collections::HashMap::new();
        for (handle, p, at, rotation, _) in &ahus {
            let (roles, tips) = (p.roles(), p.port_tips());
            let given: Vec<(Vec2, AirDirection, f64)> = tips
                .iter()
                .enumerate()
                .filter_map(|(k, (t, _))| Some((*at + t.rotate(*rotation), roles.get(k).copied()?, p.port_levels_mm.get(k).copied().flatten()?)))
                .collect();
            if !given.is_empty() {
                collar_levels.insert(*handle, given);
            }
        }
        let typed_flows =
            ahus.iter().map(|(h, p, ..)| (*h, AirDirection::ALL.iter().filter_map(|a| p.typed_flow(*a).map(|f| (*a, f))).collect())).collect();
        let mut scan = Scan {
            typed_flows,
            collar_levels,
            ducts: &ducts,
            terminals: &terminals,
            units,
            tol,
            taken: vec![false; ducts.len()],
            touched: vec![false; terminals.len()],
            risers: &risers,
            touched_risers: vec![false; risers.len()],
            voids,
            margin_mm,
        };
        let mut out = Vec::new();
        let unit_tol = units.to_units(UNIT_MEET_MM);
        for (handle, p, at, rotation, storey) in &ahus {
            let half = p.half();
            let tips: Vec<Vec2> = p.port_tips().into_iter().map(|(t, _)| *at + t.rotate(*rotation)).collect();
            // A duct end within a radius of the unit's face is on it (snapping lands on a line's edge), or on a collar: those of a large unit stand out farther.
            let inside = |q: Vec2, diameter_mm: f64| {
                let l = (q - *at).rotate(-rotation);
                let reach = unit_tol.max(units.to_units(AXIS_REACH * diameter_mm));
                (l.x.abs() <= half.x + reach && l.y.abs() <= half.y + reach) || tips.iter().any(|t| t.dist(q) <= reach)
            };
            // The direction of the collar a duct end is nearest to, if it is on the unit's face.
            let roles = p.roles();
            // The collar a duct end is on, and every collar sharing its point (stacked ones): their directions.
            let port = |q: Vec2| {
                let (k, d) = tips.iter().enumerate().map(|(k, t)| (k, (*t - q).len())).min_by(|a, b| a.1.total_cmp(&b.1))?;
                let here = *tips.get(k)?;
                let same: Vec<(AirDirection, Option<RiserSize>)> = tips
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| (**t - here).len() <= 1e-6)
                    .filter_map(|(i, _)| roles.get(i).copied().map(|role| (role, p.port_sizes.get(i).copied().flatten())))
                    .collect();
                // `half` is already in drawing units.
                (d <= 0.8 * half.y.min(half.x) && !same.is_empty()).then_some((k, same))
            };
            let found = scan.read_unit(*handle, &|d| d.storey == *storey, &inside, &port, true);
            out.extend(found);
        }
        // Then the risers: where a floor's ducts start when no unit is on that floor. A duct a unit
        // already reads stays that unit's.
        for r in &risers {
            let inside = |q: Vec2, diameter_mm: f64| r.reaches(q, unit_tol.max(units.to_units(AXIS_REACH * diameter_mm)));
            let air = r.params.air;
            let port = |_: Vec2| Some((0, vec![(air, None)]));
            // The ducts of another storey too, when that storey has no riser of its own there.
            let own = |d: &Duct| riser_serves(&risers, r, d.storey, d.a) || riser_serves(&risers, r, d.storey, d.b);
            out.extend(scan.read_unit(r.handle, &own, &inside, &port, false));
        }
        // A terminal left unreached by every unit is reported on each network: say so once, on the first.
        let lost: Vec<Handle> = terminals.iter().zip(&scan.touched).filter(|(_, t)| !**t).map(|(t, _)| t.handle).collect();
        let unplaced = place_accessories(&ducts, &accessories, units, &mut out);
        if let Some(first) = out.first_mut() {
            first.unconnected = lost;
            first.unplaced = unplaced;
            first.isolated = ducts.iter().zip(&scan.taken).filter(|(_, t)| !**t).map(|(d, _)| d.handle).collect();
            first.duct_count = ducts.len();
        }
        // The flow typed on a unit or on a riser is the one the run that leaves it carries, when one run does (with several the flow is not shared out).
        for net in &mut out {
            let typed = ahus
                .iter()
                .find(|(h, ..)| *h == net.ahu)
                .and_then(|(_, p, ..)| p.typed_flow(net.air))
                .or_else(|| risers.iter().find(|r| r.handle == net.ahu).and_then(|r| r.params.typed_floor_flow_m3h()))
                .filter(|f| f.is_finite() && *f > 0.0);
            let roots: Vec<usize> = net.network.segments.iter().enumerate().filter(|(_, s)| s.parent.is_none()).map(|(i, _)| i).collect();
            if let (Some(f), [root]) = (typed, &roots[..])
                && let Some(seg) = net.network.segments.get_mut(*root)
                && seg.imposed_flow_m3h.is_none()
            {
                seg.imposed_flow_m3h = Some(f);
            }
        }
        Ok(out)
    }

    /// Cuts every duct in model space where another duct ends on it, or a terminal sits on it, so
    /// the pieces meet at their ends and the network can be read. Returns how many cuts it made.
    /// Run it before reading the networks of a drawing whose ducts were not all drawn with DUCTADD.
    pub fn split_duct_taps(&mut self, space: &crate::Space) -> Result<usize> {
        self.split_duct_taps_on(space, None)
    }

    /// [`Self::split_duct_taps`], for the ducts of `level`.
    pub fn split_duct_taps_on(&mut self, space: &crate::Space, level: Option<&str>) -> Result<usize> {
        let units = HvacUnits::of(self);
        let tol = units.to_units(MEET_MM);
        let mut ducts: Vec<(Handle, Vec2, Vec2, f64, u64)> = Vec::new();
        let mut points: Vec<(Vec2, u64)> = Vec::new();
        for e in self.model.iter().filter(|e| crate::taken_on(level, e)) {
            let storey = storey_key(&e.common.xdata);
            if let Some((p, a, b)) = self.duct_ends(e.handle) {
                if ducts.len() >= MAX_DUCTS {
                    return Err(invalid(format!("The drawing has more than {MAX_DUCTS} ducts.")));
                }
                ducts.push((e.handle, a, b, p.units.to_units(p.plan_width_mm()), storey));
                points.extend([(a, storey), (b, storey)]);
            } else if let (Some(_), EntityKind::Insert(i)) = (ducted_terminal_of(e), &e.kind) {
                points.push((Vec2::new(i.insert.x, i.insert.y), storey));
            }
        }
        let mut cuts = 0;
        for (p, storey) in points {
            // Ducts cut on the way are appended: the point is tried against them too.
            let mut i = 0;
            while let Some(&(h, a, b, d, on)) = ducts.get(i) {
                i += 1;
                if on != storey {
                    continue;
                }
                let Some(cut) = interior_cut(a, b, d, p, tol) else { continue };
                if ducts.len() >= MAX_DUCTS {
                    return Err(invalid(format!("The drawing would have more than {MAX_DUCTS} ducts.")));
                }
                if let Some(new) = self.split_duct_at(space, h, p, tol)? {
                    if let Some(first) = ducts.get_mut(i - 1) {
                        first.2 = cut;
                    }
                    ducts.push((new, cut, b, d, on));
                    cuts += 1;
                    break;
                }
            }
        }
        cuts += self.split_ducts_at_zones(space, tol, level)?;
        Ok(cuts)
    }

    /// Gives the ducts that cross a height zone what the zone says, as soon as they are laid (sizing does the same, from the flows, later): each is cut where it enters
    /// and leaves the zone, the pieces inside take the altitude of the zone's underside (unless they were given theirs) and, where a piece is taller than the zone
    /// allows (the height available less the margin), it becomes a flat rectangular duct of the same air section: as high as allowed, as wide as it takes (to 50 mm).
    /// A duct a section was typed for is changed the same way: it could not go under the beam as it was. Returns how many ducts were cut or changed.
    pub fn draw_height_zones(&mut self, space: &crate::Space) -> Result<usize> {
        let units = HvacUnits::of(self);
        let zones: Vec<(Vec<Vec2>, f64, Option<f64>, u64)> = self
            .model
            .iter()
            .filter_map(|e| self.zone_outline(e.handle).map(|(z, outline)| (outline, z.void_height_mm, z.bottom_mm, storey_key(&e.common.xdata))))
            .collect();
        if zones.is_empty() {
            return Ok(0);
        }
        let mut changed = self.split_ducts_at_zones(space, units.to_units(MEET_MM), None)?;
        let ducts: Vec<(Handle, u64)> =
            self.model.iter().filter(|e| self.duct_ends(e.handle).is_some()).map(|e| (e.handle, storey_key(&e.common.xdata))).collect();
        for (h, storey) in ducts {
            let Some((p, a, b)) = self.duct_ends(h) else { continue };
            let Some((_, void, bottom, _)) = zones.iter().find(|z| z.3 == storey && cadcraft_geom::point_in_polygon(&z.0, a.mid(b))) else {
                continue;
            };
            if p.flexible {
                continue;
            }
            let mut next = p.clone();
            if next.level_mm.is_none() {
                next.bottom_mm = *bottom;
            }
            // The tallest the duct may be here, to 10 mm below; a zone too low for the smallest duct is left to the sizing's message.
            let allowed = ((void - DEFAULT_MARGIN_MM) / 10.0).floor() * 10.0;
            let (width, height) = match p.shape {
                super::DuctShape::Round => (p.diameter_mm, p.diameter_mm),
                super::DuctShape::Rectangular => (p.width_mm, p.height_mm),
            };
            if allowed >= 50.0 && height > allowed + 0.5 {
                let area = match p.shape {
                    super::DuctShape::Round => std::f64::consts::PI * p.diameter_mm * p.diameter_mm / 4.0,
                    super::DuctShape::Rectangular => width * height,
                };
                let wide = (area / allowed / 50.0).ceil() * 50.0;
                (next.shape, next.width_mm, next.height_mm) = (super::DuctShape::Rectangular, wide, allowed);
                next.diameter_mm = cadcraft_hvac::equivalent_diameter_mm(wide, allowed);
            }
            if next != p {
                self.regenerate_duct(h, &next)?;
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Cuts every duct where it enters or leaves a height zone, so each piece lies wholly in or out
    /// of it and is sized for the height there.
    fn split_ducts_at_zones(&mut self, space: &crate::Space, tol: f64, level: Option<&str>) -> Result<usize> {
        let zones: Vec<(Vec<Vec2>, u64)> =
            self.model.iter().filter_map(|e| self.zone_outline(e.handle).map(|(_, outline)| (outline, storey_key(&e.common.xdata)))).collect();
        if zones.is_empty() {
            return Ok(0);
        }
        let ducts: Vec<(Handle, u64)> = self
            .model
            .iter()
            .filter(|e| crate::taken_on(level, e) && self.duct_ends(e.handle).is_some())
            .map(|e| (e.handle, storey_key(&e.common.xdata)))
            .collect();
        let (mut cuts, mut total) = (0, ducts.len());
        for (h, storey) in ducts {
            let mut at = h;
            // The nearest crossing along what is left of the duct, until none is.
            while let Some((params, a, b)) = self.duct_ends(at) {
                let wide = params.units.to_units(params.plan_width_mm());
                let hit = zones
                    .iter()
                    .filter(|z| z.1 == storey)
                    .flat_map(|(poly, _)| poly.iter().zip(poly.iter().cycle().skip(1)))
                    .filter_map(|(c, d)| segments_cross(a, b, *c, *d))
                    .filter(|p| p.dist(a) > tol && p.dist(b) > tol)
                    // (too near an end to be cut: the next one is)
                    .filter(|p| super::duct::interior_cut(a, b, wide, *p, tol).is_some())
                    .min_by(|x, y| x.dist(a).total_cmp(&y.dist(a)));
                let Some(p) = hit else { break };
                if total >= MAX_DUCTS {
                    return Err(invalid(format!("The drawing would have more than {MAX_DUCTS} ducts.")));
                }
                let Some(next) = self.split_duct_at(space, at, p, tol)? else { break };
                (at, cuts, total) = (next, cuts + 1, total + 1);
            }
        }
        Ok(cuts)
    }

    /// The risers `net` goes through from one storey to another, each with the flow of the runs that leave it on the other storeys.
    fn flows_through_risers(&self, net: &DuctNetwork, report: &NetworkReport) -> Vec<(Handle, f64)> {
        let on = |h: Handle| self.entity(h).map(|e| storey_key(&e.common.xdata));
        // Where the runs that are on another storey than the one before them start, with their flow.
        let crossing: Vec<(Vec2, f64)> = net
            .network
            .segments
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let (h, up) = (*net.ducts.get(i)?, *net.ducts.get(s.parent?)?);
                let (_, a, b) = self.duct_ends(h).filter(|_| on(h) != on(up))?;
                Some((if net.entered_at_end.get(i).copied().unwrap_or(false) { b } else { a }, report.segments.get(i)?.flow_m3h))
            })
            .collect();
        if crossing.is_empty() {
            return Vec::new();
        }
        let tol = HvacUnits::of(self).to_units(MEET_MM);
        let mut out = Vec::new();
        for e in self.model.iter() {
            let (EntityKind::Insert(i), Some(params)) = (&e.kind, riser_of(e)) else { continue };
            let outline = params.outline.iter().map(|q| super::slab::block_to_world(i, *q)).collect();
            let r = RiserAt { handle: e.handle, storey: 0, params, outline };
            let total: f64 = crossing.iter().filter(|(p, _)| r.params.air == net.air && r.reaches(*p, tol)).map(|(_, f)| f).sum();
            if total > 0.0 {
                out.push((r.handle, total));
            }
        }
        out
    }

    /// The altitude, mm, the run `k` of `net` has where the run `i` is entered (`k` itself, or the one before it); a run that slopes is not level.
    fn level_met(&self, net: &DuctNetwork, k: usize, i: usize) -> Option<f64> {
        let low = net.bottoms_mm.get(k).copied().flatten()?;
        let (Some((p, a, b)), Some((_, start, end))) = (self.duct_ends(*net.ducts.get(k)?), self.duct_ends(*net.ducts.get(i)?)) else {
            return Some(low);
        };
        let at = if net.entered_at_end.get(i).copied().unwrap_or(false) { end } else { start };
        let there = p.altitude_along_mm((at - a).dot((b - a).normalized()));
        Some(there.filter(|_| p.rise_mm() != 0.0).unwrap_or(low))
    }

    /// Gives every duct of `net` its diameter, flow and velocity from `report`, and the unit the
    /// flow and pressure it must supply.
    ///
    /// Where a run is at another level than the one before it, it takes the step between them (two 45° elbows
    /// at its end); the messages name the runs too short for theirs.
    pub fn apply_duct_report(&mut self, net: &DuctNetwork, report: &NetworkReport) -> Result<Vec<String>> {
        let mut warnings = Vec::new();
        if report.segments.len() != net.ducts.len() {
            return Err(invalid("The report is not the network's."));
        }
        // The new parameters of every duct of the network, then its bends, then the drawing.
        let mut next: Vec<Option<DuctParams>> = Vec::with_capacity(net.ducts.len());
        for (i, (h, r)) in net.ducts.iter().zip(&report.segments).enumerate() {
            let Some((mut p, ..)) = self.duct_ends(*h) else {
                next.push(None);
                continue;
            };
            if !p.imposed {
                (p.shape, p.diameter_mm) = (if r.section == Section::Rectangular { DuctShape::Rectangular } else { DuctShape::Round }, r.diameter_mm);
                (p.width_mm, p.height_mm) = if r.section == Section::Rectangular { (r.width_mm, r.height_mm) } else { (0.0, 0.0) };
            }
            p.flow_m3h = Some(r.flow_m3h);
            p.velocity = Some(r.velocity);
            p.kind_found = net.network.segments.get(i).map(|s| match s.kind {
                SegmentKind::Main => DuctKind::Main,
                SegmentKind::Branch => DuctKind::Branch,
                SegmentKind::Connection => DuctKind::Connection,
            });
            // A duct whose direction was not fixed takes that of the network it serves.
            if !p.air_set {
                p.air = net.air;
            }
            // A reducer where the run joins one of another diameter.
            // (the width a plan shows: the diameter of a round duct, the width of a rectangular one)
            let parent = net.network.segments.get(i).and_then(|s| s.parent).and_then(|k| report.segments.get(k));
            // The first run of a unit's collar with a size joins it the same way.
            let from_mm = parent.map(|q| q.width_mm).or_else(|| net.collar_widths_mm.get(i).copied().flatten());
            p.reducer = from_mm.filter(|_| !p.is_vertical()).filter(|w| (w - r.width_mm).abs() > 0.5).map(|w| DuctReducer {
                from_mm: w,
                at_end: net.entered_at_end.get(i).copied().unwrap_or(false),
                across_mm: 0.0,
                from_size: None,
            });
            (p.elbow, p.trim_start_mm, p.trim_end_mm) = (None, 0.0, 0.0);
            p.bottom_mm = net.bottoms_mm.get(i).copied().flatten();
            // Supply and exhaust air leave the unit, extract and fresh air come to it: with the way the
            // run is entered, that is the way along its block's x axis.
            p.flow_forward = Some(net.air.leaves_the_unit() != net.entered_at_end.get(i).copied().unwrap_or(false));
            // The step to this level, where the run leaves the one before it, drawn at that end.
            p.steps.clear();
            let parent = net.network.segments.get(i).and_then(|s| s.parent);
            if let Some(shift) = parent.and_then(|k| step_between(self.level_met(net, k, i), self.level_met(net, i, i))) {
                let length_mm = p.length * p.units.mm_per_unit;
                if shift.abs() + 100.0 <= length_mm {
                    let at_mm = if net.entered_at_end.get(i).copied().unwrap_or(false) { length_mm - shift.abs() } else { 0.0 };
                    p.steps.push(super::duct::DuctStep { at_mm, shift_mm: shift });
                } else if let Some((_, a, _)) = self.duct_ends(*h) {
                    warnings.push(format!("the run at ({:.0}, {:.0}) is too short for a change of level of {:.0} mm", a.x, a.y, shift.abs()));
                }
            }
            next.push(Some(p));
        }
        draw_elbows(net, &mut next);
        // A step (two 45° elbows) is drawn on the straight part of its run, not over the bend that end is already
        // taking: the two would draw their arcs on one another.
        for (i, p) in next.iter_mut().enumerate() {
            let Some(p) = p else { continue };
            let at_end = net.entered_at_end.get(i).copied().unwrap_or(false);
            let (lo, hi) = (p.trim_start_mm, p.length * p.units.mm_per_unit - p.trim_end_mm);
            for st in &mut p.steps {
                let run = st.shift_mm.abs();
                if hi - lo >= run + STEP_CLEARANCE_MM {
                    st.at_mm = if at_end { hi - run } else { lo };
                }
            }
        }
        for (h, p) in net.ducts.iter().zip(&next) {
            if let Some(p) = p {
                self.regenerate_duct(*h, p)?;
            }
        }
        // A stub hanging on the network that leads to no terminal is left out of the sizing but takes its
        // direction, so it is not left in the default colour.
        for h in &net.dangling {
            if let Some((mut p, ..)) = self.duct_ends(*h)
                && !p.air_set
                && p.air != net.air
            {
                p.air = net.air;
                self.regenerate_duct(*h, &p)?;
            }
        }
        let e = self.entity(net.ahu).ok_or(crate::DocError::NoEntity(net.ahu))?;
        if let Some(mut a) = ahu_of(e) {
            a.set_figures(net.air, report.total_flow_m3h, report.required_pressure_pa);
            self.regenerate_ahu(net.ahu, &a)?;
        } else if let Some(mut r) = riser_of(e)
            && !net.riser_ends.contains(&net.ahu)
        {
            // A riser carries what its floor draws and what comes from the other floors; unless its size
            // was typed, it is sized for that flow in the shaft.
            let mut total = report.total_flow_m3h + r.incoming_flow_m3h.unwrap_or(0.0);
            // A flow typed on the riser stays, and is the one the riser is sized for.
            if r.flow_set {
                total = r.flow_m3h.unwrap_or(total);
            }
            r.flow_m3h = Some(total);
            if !r.size_set {
                r.size = size_riser(&r, total);
            }
            self.regenerate_riser(net.ahu, &r)?;
        }
        for (h, total) in self.flows_through_risers(net, report) {
            let Some(mut r) = self.entity(h).and_then(|e| riser_of(e)).filter(|r| !r.flow_set) else { continue };
            r.flow_m3h = Some(total);
            if !r.size_set {
                r.size = size_riser(&r, total);
            }
            self.regenerate_riser(h, &r)?;
        }
        // The risers the runs end on carry the flow typed on them: sized for it in their shaft.
        for h in &net.riser_ends {
            let Some(mut r) = self.entity(*h).and_then(|e| riser_of(e)) else { continue };
            let Some(total) = r.far_flow_m3h() else { continue };
            // Typed side by side, its flows are the ones it has.
            if !r.sided {
                r.flow_m3h = Some(total);
            } else if r.flow_m3h.is_none() {
                continue;
            }
            if !r.size_set {
                r.size = size_riser(&r, total);
            }
            self.regenerate_riser(*h, &r)?;
        }
        Ok(warnings)
    }
}

/// The section a riser takes for `flow_m3h` in its shaft: round if it fits the shaft's short side
/// less the margin, else rectangular as tall as the short side lets it be. None when nothing fits.
pub(super) fn size_riser(r: &RiserParams, flow_m3h: f64) -> Option<RiserSize> {
    let (w, d) = r.shaft_mm();
    let (lo, hi) = (w.min(d) - DEFAULT_MARGIN_MM, w.max(d) - DEFAULT_MARGIN_MM);
    let criteria = DesignCriteria { max_side_mm: hi.min(10_000.0), ..DesignCriteria::default() };
    let segment = Segment {
        parent: None,
        length_m: 3.0,
        kind: SegmentKind::Main,
        fittings: Vec::new(),
        terminal: Some(Terminal { flow_m3h, pressure_drop_pa: 0.0 }),
        diameter_mm: None,
        rect_mm: None,
        max_height_mm: Some(lo),
        fixed_pa: 0.0,
        roughness_mm: None,
        imposed_flow_m3h: None,
    };
    let report = size_network(&Network { segments: vec![segment] }, &criteria).ok()?;
    let s = report.segments.first()?;
    Some(match s.section {
        Section::Round => RiserSize::Round { diameter_mm: s.diameter_mm },
        Section::Rectangular => RiserSize::Rectangular { width_mm: s.width_mm, height_mm: s.height_mm },
    })
}

/// Gives each run that turns away from the one it continues (and only that: no tee) its elbow, and
/// both runs the length it takes off their drawn ends. A bend whose radius would not fit the shorter
/// of the two runs is drawn tighter; one too tight for the width is left as a corner.
fn draw_elbows(net: &DuctNetwork, params: &mut [Option<DuctParams>]) {
    for (i, turn) in net.elbow_turns_deg.iter().enumerate() {
        let (Some(turn), Some(parent)) = (*turn, net.network.segments.get(i).and_then(|s| s.parent)) else { continue };
        let (Some(Some(child)), Some(Some(up))) = (params.get(i), params.get(parent)) else { continue };
        if child.flexible || up.flexible {
            continue;
        }
        let width = child.plan_width_mm();
        let tan_half = (turn.abs().to_radians() / 2.0).tan();
        let room = 0.4 * (child.length * child.units.mm_per_unit).min(up.length * up.units.mm_per_unit);
        // An elbow whose centre radius is the width; tighter if the runs are short.
        let radius = width.min(room / tan_half);
        if !(radius > 0.55 * width && tan_half.is_finite()) {
            continue;
        }
        let at_end = net.entered_at_end.get(i).copied().unwrap_or(false);
        let up_exit_at_start = net.entered_at_end.get(parent).copied().unwrap_or(false);
        let elbow = DuctElbow { angle_deg: turn, radius_mm: radius, at_end };
        let t = elbow.tangent_mm();
        if let Some(Some(c)) = params.get_mut(i) {
            c.elbow = Some(elbow);
            if at_end {
                c.trim_end_mm = t
            } else {
                c.trim_start_mm = t
            };
        }
        if let Some(Some(u)) = params.get_mut(parent) {
            if up_exit_at_start {
                u.trim_start_mm = t
            } else {
                u.trim_end_mm = t
            };
        }
    }
}

/// Adds each accessory's loss to the segment of the duct it sits on, and returns the accessories
/// that sit on no duct. One on a duct left out of every network is dropped without a word.
fn place_accessories(
    ducts: &[Duct],
    accessories: &[(Handle, AccessoryParams, Vec2, u64)],
    units: HvacUnits,
    nets: &mut [DuctNetwork],
) -> Vec<Handle> {
    let mut unplaced = Vec::new();
    for (h, a, at, storey) in accessories {
        let mut best: Option<(f64, Handle)> = None;
        for d in ducts.iter().filter(|d| d.storey == *storey) {
            let along = (d.b - d.a).normalized();
            let t = (*at - d.a).dot(along);
            let across = (*at - d.a).cross(along).abs();
            let reach = units.to_units(MEET_MM).max(AXIS_REACH * d.params.units.to_units(d.params.plan_width_mm()));
            if across <= reach && t >= 0.0 && t <= d.a.dist(d.b) && best.is_none_or(|x| across < x.0) {
                best = Some((across, d.handle));
            }
        }
        let Some((_, duct)) = best else {
            // A hood on a unit's collar or against a wall sits on no duct, and that is where it belongs.
            if a.kind != super::AccessoryKind::Hood {
                unplaced.push(*h);
            }
            continue;
        };
        for net in nets.iter_mut() {
            let Some(i) = net.ducts.iter().position(|x| *x == duct) else { continue };
            if let Some(seg) = net.network.segments.get_mut(i) {
                match a.loss() {
                    Loss::Zeta(zeta) => seg.fittings.push(Fitting::Custom { zeta }),
                    Loss::Pascals(pa) => seg.fixed_pa += pa,
                }
                net.accessories.push(*h);
                net.on_segments.push((*h, i));
                if a.kind.sets_flow() {
                    // The branch carries what the module lets through, unless a flow was typed on the duct.
                    seg.imposed_flow_m3h = seg.imposed_flow_m3h.or(a.branch_flow());
                    net.regulators.push((*h, i));
                }
                if a.kind.balances() {
                    net.dampers.push((*h, i));
                }
                if a.kind == super::AccessoryKind::Silencer {
                    net.silencers.push((*h, i));
                }
            }
        }
    }
    unplaced
}

/// How far run `n` turns from its parent, degrees, when its only fitting is one elbow.
fn bare_elbow_turn(nodes: &[Node], n: &Node) -> Option<f64> {
    let bare = n.fittings.iter().any(|f| matches!(f, Fitting::Elbow45 | Fitting::Elbow90))
        && !n.fittings.iter().any(|f| matches!(f, Fitting::TeeStraight | Fitting::TeeBranch));
    let up = nodes.get(n.parent?)?;
    // A run that only goes up or down from the one before it does not turn in plan.
    bare.then(|| ((n.to - n.from).angle().to_degrees() - (up.to - up.from).angle().to_degrees() + 540.0).rem_euclid(360.0) - 180.0)
        .filter(|turn| turn.abs() >= ELBOW_45_DEG)
}

/// What reading the networks of a drawing shares: the objects found, and which ducts and
/// terminals the units read so far have used.
struct Scan<'a> {
    /// The flows typed on each unit, by direction.
    typed_flows: std::collections::HashMap<Handle, Vec<(AirDirection, f64)>>,
    /// The altitude given to the collars of each unit: where the tip of the collar is, the direction of its air and the altitude, mm.
    collar_levels: std::collections::HashMap<Handle, Vec<(Vec2, AirDirection, f64)>>,
    ducts: &'a [Duct],
    terminals: &'a [TerminalAt],
    units: HvacUnits,
    tol: f64,
    taken: Vec<bool>,
    touched: Vec<bool>,
    risers: &'a [RiserAt],
    touched_risers: Vec<bool>,
    /// Where a height available is given: outline, height, the altitude of the underside, mm, and the storey.
    voids: Vec<(Vec<Vec2>, f64, Option<f64>, u64)>,
    /// What is kept back from that height, mm.
    margin_mm: f64,
}

impl Scan<'_> {
    /// The first zone or space of its storey that holds the middle of `d` and gives a height, with the altitude of the underside.
    fn void_over(&self, d: &Duct) -> Option<(f64, Option<f64>)> {
        self.voids
            .iter()
            .find(|(outline, _, _, storey)| *storey == d.storey && cadcraft_geom::point_in_polygon(outline, d.a.mid(d.b)))
            .map(|v| (v.1, v.2))
    }

    /// The tallest duct `d` may be, mm: the height available there less the margin.
    fn height_available(&self, d: &Duct) -> Option<f64> {
        self.void_over(d).map(|(h, _)| h - self.margin_mm)
    }

    /// Whether a riser takes the air from the end `p` of a duct on `from` to the end `q` of one on `to`: its shaft holds both. A riser the flow of
    /// the other floors was typed on is where the network ends.
    fn riser_links(&self, air: AirDirection, (from, p): (u64, Vec2), (to, q): (u64, Vec2)) -> bool {
        from != to
            && self.risers.iter().any(|r| {
                r.params.air == air && r.params.incoming_flow_m3h.is_none_or(|f| f <= 0.0) && r.reaches(p, self.tol) && r.reaches(q, self.tol)
            })
    }

    fn is_free(&self, i: usize, air: AirDirection) -> bool {
        !self.taken.get(i).copied().unwrap_or(true) && self.ducts.get(i).is_some_and(|d| d.params.air == air || !d.params.air_set)
    }

    /// The altitude of the underside of duct `i`, mm: the one it was given, else the one its height zone gives.
    fn altitude_of(&self, i: usize) -> Option<f64> {
        let d = self.ducts.get(i)?;
        d.params.level_mm.or_else(|| self.void_over(d).and_then(|(_, b)| b))
    }

    /// The altitude of duct `i` at the end that is at `p`: a run that slopes has two.
    fn altitude_at(&self, i: usize, p: Vec2) -> Option<f64> {
        let d = self.ducts.get(i)?;
        if d.params.rise_mm() == 0.0 { self.altitude_of(i) } else { d.params.altitude_at_mm(p.dist(d.b) < p.dist(d.a)) }
    }

    /// The way duct `i` goes from `f` to `t`, up or down included (x, y, z; of length 1).
    fn way(&self, i: usize, f: Vec2, t: Vec2) -> [f64; 3] {
        let rise = self.ducts.get(i).map_or(0.0, |d| self.units.to_units(d.params.rise_mm()) * if t.dist(d.b) <= t.dist(d.a) { 1.0 } else { -1.0 });
        let v = [t.x - f.x, t.y - f.y, rise];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        v.map(|x| x / len)
    }

    fn take(&mut self, i: usize) {
        if let Some(t) = self.taken.get_mut(i) {
            *t = true;
        }
    }

    /// The networks leaving unit `ahu`, among the ducts `own` says it may take, whose face `inside` tells (a point and a duct diameter): one
    /// for each air direction that has a duct leading to a terminal. Each duct leaving the unit is
    /// read with its own tree of runs: its direction is the one it was given, else the one of the
    /// terminals the tree reaches, so a double-flux unit's supply and extract trees stay apart.
    fn read_unit(
        &mut self,
        ahu: Handle,
        own: &impl Fn(&Duct) -> bool,
        inside: &impl Fn(Vec2, f64) -> bool,
        port: &impl Fn(Vec2) -> Option<(usize, Vec<(AirDirection, Option<RiserSize>)>)>,
        is_unit: bool,
    ) -> Vec<DuctNetwork> {
        let airs = AirDirection::ALL;
        let mut by_air: [Vec<Node>; 4] = Default::default();
        // The (collar, direction) pairs ducts on a collar have taken: stacked collars share a point.
        let mut claimed: Vec<(usize, usize)> = Vec::new();
        // Two passes: a duct freed by a later tree is read as a root of its own.
        for i in (0..self.ducts.len()).chain(0..self.ducts.len()) {
            let Some(d) = self.ducts.get(i).filter(|d| own(d) && !self.taken.get(i).copied().unwrap_or(true)) else { continue };
            let (from, to) = if inside(d.a, d.params.plan_width_mm()) {
                (d.a, d.b)
            } else if inside(d.b, d.params.plan_width_mm()) {
                (d.b, d.a)
            } else {
                continue;
            };
            // A direction fixed by hand is the only one tried; else each in turn, the terminals deciding.
            // A direction fixed by hand is the only one tried. A duct on a collar tries the collar's
            // direction first, then the others: a collar set the other way round from the terminals
            // does not leave the duct unread.
            let on = port(from);
            let gid = on.as_ref().map(|(g, _)| *g);
            // The directions of the collars at this point, in order (more than one when they are stacked).
            let mut roles: Vec<usize> = Vec::new();
            for (r, _) in on.iter().flat_map(|(_, roles)| roles) {
                if let Some(k) = airs.iter().position(|a| a == r)
                    && !roles.contains(&k)
                {
                    roles.push(k);
                }
            }
            let candidates: Vec<usize> = if d.params.air_set {
                airs.iter().position(|a| *a == d.params.air).into_iter().collect()
            } else if roles.is_empty() {
                (0..airs.len()).collect()
            } else {
                roles.iter().copied().chain((0..airs.len()).filter(|k| !roles.contains(k))).collect()
            };
            // A duct sized before keeps the direction it was given then (when it was not fixed by hand): two ducts
            // one over the other at stacked collars cannot always be told apart from their drawing, and the
            // reading that was made is not changed by a later edit that leaves both readings possible.
            let kept = (!d.params.air_set && d.params.flow_m3h.is_some()).then(|| airs.iter().position(|a| *a == d.params.air)).flatten();
            let candidates: Vec<usize> = match kept {
                Some(k) if candidates.contains(&k) => std::iter::once(k).chain(candidates.iter().copied().filter(|c| *c != k)).collect(),
                _ => candidates,
            };
            // The first direction whose tree reaches a terminal without taking in stubs that lead
            // nowhere; else the one whose tree explains the most runs (two ducts one over the other
            // at stacked collars: the supply one read as the extract's branch is the wrong reading).
            let start = (self.taken.clone(), self.touched.clone(), self.touched_risers.clone());
            let mut chosen = None;
            let mut best: Option<(usize, usize)> = None;
            for &k in &candidates {
                let before = (self.taken.clone(), self.touched.clone(), self.touched_risers.clone());
                let tree = self.tree(i, from, to, airs[k]);
                if tree.first().is_some_and(|n| n.terminals_below > 0) {
                    let live = tree.iter().filter(|n| n.terminals_below > 0).count();
                    if live == tree.len() || kept == Some(k) {
                        chosen = Some((k, tree));
                        break;
                    }
                    if best.is_none_or(|(_, l)| live > l) {
                        best = Some((k, live));
                    }
                }
                (self.taken, self.touched, self.touched_risers) = before;
            }
            if chosen.is_none()
                && let Some((k, _)) = best
            {
                (self.taken, self.touched, self.touched_risers) = start;
                chosen = Some((k, self.tree(i, from, to, airs[k])));
            }
            // The stubs of a tree that does reach a terminal are free again for the other ducts of the
            // unit (they stay listed here as leading nowhere unless another tree takes them).
            if let Some((_, tree)) = &chosen {
                for n in tree.iter().filter(|n| n.parent.is_some() && n.terminals_below == 0) {
                    if let Some(t) = self.taken.get_mut(n.duct) {
                        *t = false;
                    }
                }
            }
            // A tree that reaches no terminal is read once more, to name what leads nowhere.
            let (k, tree) = chosen.unwrap_or_else(|| {
                // On stacked collars, the first direction no other open duct has taken at this point.
                let k = candidates
                    .iter()
                    .copied()
                    .find(|k| !roles.contains(k) || !gid.is_some_and(|g| claimed.contains(&(g, *k))))
                    .or(candidates.first().copied())
                    .unwrap_or(0);
                let mut tree = self.tree(i, from, to, airs[k]);
                // A duct on a collar, or one given its direction, that reaches no terminal is open at
                // its ends: air is blown or taken freely there. Any other is left out, as before.
                if d.params.air_set || gid.is_some() {
                    open_the_ends(&mut tree);
                }
                (k, tree)
            });
            if let Some(g) = gid {
                claimed.push((g, k));
            }
            // The orifice of the collar the duct starts on: the run is sized for its flow, with a reducer from the orifice.
            let mut tree = tree;
            if let Some(size) = on.iter().flat_map(|(_, roles)| roles).find(|(a, _)| *a == airs[k]).and_then(|(_, s)| *s)
                && let Some(first) = tree.first_mut()
            {
                first.collar_size = Some(size);
            }
            if let Some(slot) = by_air.get_mut(k) {
                append_tree(slot, tree);
            }
        }
        self.flow_open_ends(ahu, &mut by_air);
        let mut nets: Vec<DuctNetwork> =
            airs.iter().zip(&by_air).filter(|(_, nodes)| !nodes.is_empty()).map(|(air, nodes)| self.build(ahu, *air, nodes)).collect();
        // A stub one tree left out that another tree sizes is not left out.
        let kept: Vec<Handle> = nets.iter().flat_map(|n| n.ducts.iter().copied()).collect();
        for n in &mut nets {
            n.dangling.retain(|h| !kept.contains(h));
        }
        // A unit with no duct leaving it still gets its (empty) supply network, to say so; a riser none.
        if nets.is_empty() && is_unit {
            nets.push(self.build(ahu, AirDirection::Supply, &[]));
        }
        nets
    }

    /// Gives each open end its flow: the one set on its duct, else its share of the flow typed on the unit, else of what the opposite
    /// direction of the unit carries (fresh air of the supply, exhaust of the extract, and each of
    /// supply and extract of the other). An open end with no flow is left out, as a duct to nowhere.
    fn flow_open_ends(&self, ahu: Handle, by_air: &mut [Vec<Node>; 4]) {
        let airs = AirDirection::ALL;
        let carried = |nodes: &[Node]| nodes.iter().filter(|n| !n.open).filter_map(|n| n.terminal).map(|t| t.1).sum::<f64>();
        for (k, air) in airs.iter().enumerate() {
            let opposite = match air {
                AirDirection::Fresh => AirDirection::Supply,
                AirDirection::Exhaust => AirDirection::Extract,
                AirDirection::Supply => AirDirection::Extract,
                AirDirection::Extract => AirDirection::Supply,
            };
            let balance = airs.iter().position(|a| *a == opposite).and_then(|o| by_air.get(o)).map_or(0.0, |n| carried(n));
            let Some(nodes) = by_air.get_mut(k) else { continue };
            let typed = self.typed_flows.get(&ahu).and_then(|t| t.iter().find(|(a, _)| a == air)).map(|(_, f)| f - carried(nodes));
            let balance = typed.filter(|f| *f > 0.0).unwrap_or(balance);
            let set = |n: &Node| self.ducts.get(n.duct).and_then(|d| d.params.open_flow_m3h).filter(|f| *f > 0.0);
            let fixed: f64 = nodes.iter().filter(|n| n.open).filter_map(set).sum();
            let unset = nodes.iter().filter(|n| n.open && set(n).is_none()).count();
            let share = if unset == 0 { 0.0 } else { ((balance - fixed).max(0.0)) / unset as f64 };
            let flows: Vec<Option<f64>> = nodes.iter().map(|n| n.open.then(|| set(n).unwrap_or(share)).filter(|f| *f > 0.0)).collect();
            for (n, f) in nodes.iter_mut().zip(flows) {
                if n.open {
                    n.terminal = f.zip(self.ducts.get(n.duct)).map(|(f, d)| (d.handle, f, 0.0));
                    n.open = false;
                }
            }
            // The runs that lead to no flow are counted again.
            let mut first = 0;
            while first < nodes.len() {
                let end = nodes.iter().skip(first + 1).position(|n| n.parent.is_none()).map_or(nodes.len(), |e| first + 1 + e);
                if let Some(tree) = nodes.get_mut(first..end) {
                    recount(tree, first);
                }
                first = end;
            }
        }
    }

    /// The tree of runs starting with duct `root`, entered at `from`, as direction `air`, its
    /// terminals attached and counted.
    fn tree(&mut self, root: usize, from: Vec2, to: Vec2, air: AirDirection) -> Vec<Node> {
        self.take(root);
        let mut nodes = vec![Node {
            duct: root,
            parent: None,
            from,
            to,
            terminal: None,
            collar_size: None,
            open: false,
            fittings: Vec::new(),
            terminals_below: 0,
        }];
        self.grow(&mut nodes, air);
        self.attach_terminals(&mut nodes, air);
        count_terminals(&mut nodes);
        nodes
    }

    /// Each run's far end leads on to the runs that start there.
    fn grow(&mut self, nodes: &mut Vec<Node>, air: AirDirection) {
        let mut next = 0;
        let vertical: Vec<usize> = (0..self.ducts.len()).filter(|i| self.ducts.get(*i).is_some_and(|d| d.params.is_vertical())).collect();
        while let Some(n) = nodes.get(next) {
            let (to, from) = (n.to, n.from);
            // The foot and the head of a vertical run are at one place in plan: a run joins the one whose altitude is nearest to its own.
            let here = self.altitude_at(n.duct, to);
            let off = |z: Option<f64>| here.zip(z).map(|(h, z)| (h - z).abs());
            let (parent_diameter, storey) = self.ducts.get(n.duct).map_or((0.0, 0), |d| (d.params.plan_width_mm(), d.storey));
            let mut children: Vec<(usize, Vec2, Vec2)> = Vec::new();
            for i in 0..self.ducts.len() {
                let Some(d) = self.ducts.get(i).filter(|_| self.is_free(i, air)) else { continue };
                // Ends meet within a radius of the wider duct: snapping lands on a line's edge.
                let meet = self.tol.max(self.units.to_units(AXIS_REACH * d.params.plan_width_mm().max(parent_diameter)));
                // On one storey the ends meet; from one to another only a riser joins them.
                let meets = |end: Vec2| if d.storey == storey { end.near(to, meet) } else { self.riser_links(air, (storey, to), (d.storey, end)) };
                let upright = vertical.contains(&i);
                if !upright
                    && let (Some(z), Some(mine)) = (self.altitude_at(i, if meets(d.a) { d.a } else { d.b }), here)
                    && vertical.iter().filter_map(|v| self.ducts.get(*v)).filter(|v| v.storey == storey && v.a.near(to, meet)).any(|v| {
                        [false, true]
                            .iter()
                            .filter_map(|e| v.params.altitude_at_mm(*e))
                            .any(|l| (l - z).abs() + LEVEL_TOLERANCE_MM < (mine - z).abs())
                    })
                {
                    continue;
                }
                let head_first = upright && off(self.altitude_at(i, d.b)) < off(self.altitude_at(i, d.a));
                let (f, t) = if meets(d.a) && !(head_first && meets(d.b)) {
                    (d.a, d.b)
                } else if meets(d.b) {
                    (d.b, d.a)
                } else {
                    continue;
                };
                self.take(i);
                children.push((i, f, t));
            }
            // The straightest child goes through the tee, the others turn into it.
            let heading = self.way(n.duct, from, to);
            let ways: Vec<(usize, [f64; 3])> = children.iter().map(|c| (c.0, self.way(c.0, c.1, c.2))).collect();
            let turn = |i: usize| {
                let w = ways.iter().find(|w| w.0 == i).map_or([0.0; 3], |w| w.1);
                (heading[0] * w[0] + heading[1] * w[1] + heading[2] * w[2]).clamp(-1.0, 1.0).acos().to_degrees()
            };
            // A duct that leaves the junction straight back along the one the air came by lies on it
            // (two ducts one over the other at a unit's stacked collars): it does not continue it.
            let stacked: Vec<usize> = children.iter().filter(|c| turn(c.0) > STACKED_BACK_DEG).map(|c| c.0).collect();
            for i in &stacked {
                if let Some(t) = self.taken.get_mut(*i) {
                    *t = false;
                }
            }
            children.retain(|c| !stacked.contains(&c.0));
            // Where the run has a twin one over the other at another altitude (a supply and an extract on the
            // same route), what leaves the junction at the twin's altitude is the twin's continuation, not this run's.
            let mine = self.altitude_of(n.duct);
            let twin_differs =
                stacked.iter().any(|t| matches!((mine, self.altitude_of(*t)), (Some(a), Some(b)) if (a - b).abs() >= LEVEL_TOLERANCE_MM));
            if twin_differs {
                let own = |this: &Self, c: &(usize, Vec2, Vec2)| {
                    this.altitude_of(c.0).is_none_or(|l| mine.is_some_and(|m| (l - m).abs() < LEVEL_TOLERANCE_MM))
                };
                if children.iter().any(|c| own(self, c)) {
                    let others: Vec<usize> = children.iter().filter(|c| !own(self, c)).map(|c| c.0).collect();
                    for i in &others {
                        if let Some(t) = self.taken.get_mut(*i) {
                            *t = false;
                        }
                    }
                    children.retain(|c| !others.contains(&c.0));
                }
            }
            children.sort_by(|x, y| turn(x.0).total_cmp(&turn(y.0)));
            let many = children.len() > 1;
            for (k, (i, f, t)) in children.into_iter().enumerate() {
                let fittings = junction_fittings(many, k, turn(i));
                nodes.push(Node {
                    duct: i,
                    parent: Some(next),
                    from: f,
                    to: t,
                    terminal: None,
                    collar_size: None,
                    open: false,
                    fittings,
                    terminals_below: 0,
                });
            }
            next += 1;
        }
    }

    /// The terminals of `air` at the runs' far ends.
    fn attach_terminals(&mut self, nodes: &mut [Node], air: AirDirection) {
        let reach_of = |n: &Node| self.tol.max(self.units.to_units(AXIS_REACH * self.ducts.get(n.duct).map_or(0.0, |d| d.params.plan_width_mm())));
        let reaches: Vec<f64> = nodes.iter().map(reach_of).collect();
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (ni, (n, reach)) in nodes.iter().zip(&reaches).enumerate() {
            let storey = self.ducts.get(n.duct).map_or(0, |d| d.storey);
            for (ti, t) in self.terminals.iter().enumerate() {
                if t.storey == storey && t.params.air == air && !self.touched.get(ti).copied().unwrap_or(true) && t.is_reached(n.to, *reach) {
                    pairs.push((n.to.dist(t.at), ni, ti));
                }
            }
        }
        // Each terminal to the run that ends nearest its centre: a branch that stops beside it leaves it to its flexible duct.
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, ni, ti) in pairs {
            if let (Some(n), Some(t), Some(x)) =
                (nodes.get_mut(ni).filter(|n| n.terminal.is_none()), self.terminals.get(ti), self.touched.get_mut(ti))
                && !*x
            {
                n.terminal = Some((t.handle, t.params.flow_m3h, t.params.model.pressure_drop_pa));
                *x = true;
            }
        }
        for (n, reach) in nodes.iter_mut().zip(reaches) {
            // On the roof plan the ducts of a unit end on a riser, with the flow typed on it.
            if n.terminal.is_none() {
                let storey = self.ducts.get(n.duct).map_or(0, |d| d.storey);
                for (ri, r) in self.risers.iter().enumerate() {
                    let flow = r.params.far_flow_m3h().filter(|f| *f > 0.0);
                    if let Some(flow) = flow
                        && r.params.air == air
                        && !self.touched_risers.get(ri).copied().unwrap_or(true)
                        && r.reaches(n.to, reach)
                        && riser_serves(self.risers, r, storey, n.to)
                    {
                        n.terminal = Some((r.handle, flow, 0.0));
                        if let Some(x) = self.touched_risers.get_mut(ri) {
                            *x = true;
                        }
                        break;
                    }
                }
            }
        }
    }

    /// The runs that lead to a terminal as a network; the others are left out and named.
    fn build(&self, ahu: Handle, air: AirDirection, nodes: &[Node]) -> DuctNetwork {
        let kept: Vec<usize> = (0..nodes.len()).filter(|i| nodes.get(*i).is_some_and(|n| n.terminals_below > 0)).collect();
        let dangling = (0..nodes.len())
            .filter(|i| nodes.get(*i).is_some_and(|n| n.terminals_below == 0))
            .filter_map(|i| nodes.get(i).and_then(|n| self.ducts.get(n.duct)).map(|d| d.handle))
            .collect();
        let index_of = |old: usize| kept.iter().position(|k| *k == old);
        // The altitude of each run's underside: the one it was given, else the one its height zone gives.
        let altitude = |old: usize| -> Option<f64> {
            let n = nodes.get(old)?;
            let d = self.ducts.get(n.duct)?;
            // A run that starts on a collar with an altitude is at that one, unless it was given its own.
            let collar = || {
                let reach = self.units.to_units(500.0);
                n.parent.is_none().then_some(())?;
                let tips = self.collar_levels.get(&ahu)?;
                tips.iter()
                    .filter(|(t, a, _)| *a == air && (*t - n.from).len() <= reach)
                    .min_by(|x, y| (x.0 - n.from).len().total_cmp(&(y.0 - n.from).len()))
                    .map(|(.., l)| *l)
            };
            d.params.level_mm.or_else(collar).or_else(|| self.void_over(d).and_then(|(_, b)| b))
        };
        // The same where a run is entered, or left: one that slopes has another at each end.
        let altitude_met = |old: usize, leaving: bool| -> Option<f64> {
            let n = nodes.get(old)?;
            let d = self.ducts.get(n.duct)?;
            if d.params.rise_mm() == 0.0 { altitude(old) } else { d.params.altitude_at_mm((n.from == d.b) != leaving) }
        };
        let mut segments = Vec::with_capacity(kept.len());
        let mut handles = Vec::with_capacity(kept.len());
        let mut entered_at_end = Vec::with_capacity(kept.len());
        let mut collar_widths_mm = Vec::with_capacity(kept.len());
        let mut elbow_turns_deg = Vec::with_capacity(kept.len());
        let mut bottoms_mm = Vec::with_capacity(kept.len());
        let mut main_chain = vec![false; nodes.len()];
        // The runs that lead to a riser: they carry the flow of a whole network (the floors it serves), not a terminal's.
        let mut to_riser = vec![false; nodes.len()];
        for i in (0..nodes.len()).rev() {
            let own = nodes.get(i).and_then(|n| n.terminal).is_some_and(|t| self.risers.iter().any(|r| r.handle == t.0));
            if let Some(flag) = to_riser.get_mut(i) {
                *flag |= own;
            }
            if to_riser.get(i).copied().unwrap_or(false)
                && let Some(p) = nodes.get(i).and_then(|n| n.parent)
                && let Some(flag) = to_riser.get_mut(p)
            {
                *flag = true;
            }
        }
        for &old in &kept {
            let Some(n) = nodes.get(old) else { continue };
            let Some(d) = self.ducts.get(n.duct) else { continue };
            let parent_chain = n.parent.is_none_or(|p| main_chain.get(p).copied().unwrap_or(false));
            let on_trunk = parent_chain && !n.fittings.contains(&Fitting::TeeBranch);
            if let Some(c) = main_chain.get_mut(old) {
                *c = on_trunk;
            }
            // The run that ends on a riser (roof plan) takes the riser's section when it was not set by hand,
            // so the runs before it reduce to the shaft's duct.
            let riser_size = n
                .terminal
                .and_then(|t| self.risers.iter().find(|r| r.handle == t.0))
                .and_then(|r| {
                    if r.params.size_set { r.params.size } else { r.params.incoming_size.or_else(|| size_riser(&r.params, r.params.far_flow_m3h()?)) }
                })
                .filter(|_| !d.params.imposed);
            segments.push(Segment {
                parent: n.parent.and_then(index_of),
                length_m: d.params.length_m(),
                kind: segment_kind(d.params.kind, n.terminals_below, on_trunk, d.params.length_m(), to_riser.get(old).copied().unwrap_or(false)),
                // The jogs' four elbows, and the two of a step where the run leaves the one before it at another level.
                fittings: n
                    .fittings
                    .iter()
                    .copied()
                    // The reducer from the unit's orifice to the run (its loss counts in the sizing), unless the run is imposed at the orifice's width.
                    .chain(std::iter::repeat_n(
                        Fitting::Reducer,
                        usize::from(
                            n.parent.is_none()
                                && n.collar_size.is_some_and(|c| !(d.params.imposed && (c.width_mm() - d.params.plan_width_mm()).abs() < 1.0)),
                        ),
                    ))
                    .chain(std::iter::repeat_n(Fitting::Elbow45, 4 * d.params.jogs.len()))
                    .chain(std::iter::repeat_n(
                        Fitting::Elbow45,
                        2 * usize::from(step_between(n.parent.and_then(|p| altitude_met(p, true)), altitude_met(old, false)).is_some()),
                    ))
                    .collect(),
                terminal: n.terminal.map(|(_, flow, pa)| Terminal { flow_m3h: flow, pressure_drop_pa: pa }),
                diameter_mm: (d.params.imposed && d.params.shape == DuctShape::Round).then_some(d.params.diameter_mm).or(match riser_size {
                    Some(RiserSize::Round { diameter_mm }) => Some(diameter_mm),
                    _ => None,
                }),
                rect_mm: (d.params.imposed && d.params.shape == DuctShape::Rectangular).then_some((d.params.width_mm, d.params.height_mm)).or(
                    match riser_size {
                        Some(RiserSize::Rectangular { width_mm, height_mm }) => Some((width_mm, height_mm)),
                        _ => None,
                    },
                ),
                max_height_mm: self.height_available(d),
                fixed_pa: 0.0,
                roughness_mm: d.params.flexible.then_some(FLEX_ROUGHNESS_MM),
                // A flow typed on the run: sizing sizes it for that, whatever the terminals below add up to.
                imposed_flow_m3h: d.params.flow_set.then_some(d.params.flow_m3h).flatten().filter(|f| f.is_finite() && *f > 0.0),
            });
            entered_at_end.push(n.from == d.b && d.a != d.b);
            collar_widths_mm.push(n.parent.is_none().then(|| n.collar_size.map(RiserSize::width_mm)).flatten());
            elbow_turns_deg.push(bare_elbow_turn(nodes, n));
            bottoms_mm.push(altitude(old));
            handles.push(d.handle);
        }
        DuctNetwork {
            ahu,
            air,
            network: Network { segments },
            ducts: handles,
            elbow_turns_deg,
            bottoms_mm,
            entered_at_end,
            collar_widths_mm,
            dangling,
            riser_ends: kept
                .iter()
                .filter_map(|&old| nodes.get(old).and_then(|n| n.terminal).map(|t| t.0))
                .filter(|h| self.risers.iter().any(|r| r.handle == *h))
                .collect(),
            unconnected: Vec::new(),
            accessories: Vec::new(),
            on_segments: Vec::new(),
            terminals: kept.iter().map(|&old| nodes.get(old).and_then(|n| n.terminal).map(|t| t.0)).collect(),
            dampers: Vec::new(),
            regulators: Vec::new(),
            silencers: Vec::new(),
            unplaced: Vec::new(),
            isolated: Vec::new(),
            duct_count: 0,
        }
    }
}

/// Adds `tree` to `nodes`, its parent indices moved past the nodes already there.
fn append_tree(nodes: &mut Vec<Node>, tree: Vec<Node>) {
    let offset = nodes.len();
    nodes.extend(tree.into_iter().map(|mut n| {
        n.parent = n.parent.map(|p| p + offset);
        n
    }));
}

/// The fittings at the start of child `k` of a node, `many` when the node has several children and
/// `angle` degrees the child turns away from the way the air was going.
fn junction_fittings(many: bool, k: usize, angle: f64) -> Vec<Fitting> {
    let mut fittings = Vec::new();
    if many {
        fittings.push(if k == 0 { Fitting::TeeStraight } else { Fitting::TeeBranch });
    }
    if !many || k > 0 {
        if angle >= ELBOW_90_DEG {
            fittings.push(Fitting::Elbow90);
        } else if angle >= ELBOW_45_DEG {
            fittings.push(Fitting::Elbow45);
        }
    }
    fittings
}

/// The longest run, metres, that is a connection (a drop to a terminal, with the low velocity of the
/// air near it) when it serves a single terminal: a longer one is a branch that happens to end at one.
pub const CONNECTION_MAX_M: f64 = 3.0;

/// The velocity class of a run: the one given, else a short run to one terminal is a connection, a
/// longer one a main along the trunk or a branch. A run that leads to a riser is never a connection:
/// a riser is not a diffuser, it takes the flow of the floors below, at the velocity of a main.
fn segment_kind(kind: DuctKind, terminals_below: usize, on_trunk: bool, length_m: f64, to_riser: bool) -> SegmentKind {
    match kind {
        DuctKind::Main => SegmentKind::Main,
        DuctKind::Branch => SegmentKind::Branch,
        DuctKind::Connection => SegmentKind::Connection,
        DuctKind::Auto if terminals_below <= 1 && length_m <= CONNECTION_MAX_M && !to_riser => SegmentKind::Connection,
        DuctKind::Auto if on_trunk => SegmentKind::Main,
        DuctKind::Auto => SegmentKind::Branch,
    }
}

/// Where segment `a`–`b` crosses segment `c`–`d`, if it does.
fn segments_cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let (r, s) = (b - a, d - c);
    let denom = r.cross(s);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t = (c - a).cross(s) / denom;
    let u = (c - a).cross(r) / denom;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| a + r * t)
}

/// The change of altitude, mm, between a run and the one before it, when both are known and differ by a step or more.
fn step_between(parent: Option<f64>, own: Option<f64>) -> Option<f64> {
    let (p, o) = (parent?, own?);
    ((o - p).abs() >= super::duct::LEVEL_STEP_MIN_MM).then_some(o - p)
}

/// Marks every run no other run leaves from as open at its far end, and counts again.
fn open_the_ends(tree: &mut [Node]) {
    let has_child: Vec<bool> = (0..tree.len()).map(|i| tree.iter().any(|n| n.parent == Some(i))).collect();
    for (n, child) in tree.iter_mut().zip(has_child) {
        n.open = !child && n.terminal.is_none();
    }
    recount(tree, 0);
}

/// [`count_terminals`] on a tree whose parent indices start at `offset` (a tree appended after others).
fn recount(tree: &mut [Node], offset: usize) {
    for n in tree.iter_mut() {
        n.terminals_below = 0;
        n.parent = n.parent.map(|p| p.saturating_sub(offset));
    }
    count_terminals(tree);
    for n in tree.iter_mut() {
        n.parent = n.parent.map(|p| p + offset);
    }
}

/// How many terminals each run serves, itself and all the runs below it.
fn count_terminals(nodes: &mut [Node]) {
    for i in (0..nodes.len()).rev() {
        let own = usize::from(nodes.get(i).is_some_and(|n| n.terminal.is_some() || n.open));
        let below = nodes.get(i).map_or(0, |n| n.terminals_below) + own;
        if let Some(n) = nodes.get_mut(i) {
            n.terminals_below = below;
        }
        if let Some(p) = nodes.get(i).and_then(|n| n.parent)
            && let Some(parent) = nodes.get_mut(p)
        {
            parent.terminals_below += below;
        }
    }
}
