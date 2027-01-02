//! How a railing is made: what fills it, how it is fixed, its openings and gates. The railings, the walkways and the stairs share it.

use cadcraft_geom::{PolyVertex, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::metalwork::{Metalwork, Track, WorkFill, WorkFinish, WorkQuantity, WorkRole, choices};
use super::part::{circle, line, poly};
use super::{HvacPiece, HvacUnits, invalid, v3};
use crate::{Arc, EntityKind, LwPolyline, Result};

choices! {
    /// What is between the handrail and the floor.
    RailFill {
        Rails = "rails", "Horizontal rails";
        Bars = "bars", "Upright bars";
        Mesh = "mesh", "Wire mesh";
        Cables = "cables", "Cables";
        Perforated = "perforated", "Perforated sheet";
        Sheet = "sheet", "Solid sheet";
        Glass = "glass", "Glass";
        Open = "open", "Nothing";
    }
}

choices! {
    /// The shape of the tubes.
    RailProfile {
        Square = "square", "Square tube";
        Round = "round", "Round tube";
        Flat = "flat", "Flat bar";
    }
}

choices! {
    /// How the posts are held.
    RailMount {
        Embedded = "embedded", "Set in the floor";
        Plates = "plates", "On base plates";
        Side = "side", "On the edge of the floor";
        Ballast = "ballast", "Free-standing, with counterweights";
    }
}

choices! {
    /// Whether it comes off.
    RailFixing {
        Fixed = "fixed", "Not made to come off";
        Removable = "removable", "Removable";
        Folding = "folding", "Folding down";
    }
}

choices! {
    /// The two ends of the handrail.
    RailEnds {
        Straight = "straight", "Cut straight";
        Returned = "returned", "Turned back to the post";
    }
}

choices! {
    /// What an opening has.
    GateKind {
        Gate = "gate", "Hinged gate";
        Sliding = "sliding", "Sliding gate";
        Chain = "chain", "Chain";
        Open = "open", "Left open";
    }
}

/// Most openings of a railing, and most pieces that fill it.
pub const MAX_RAIL_OPENINGS: usize = 100;
const MAX_FILL: usize = 20_000;
/// How far posts fixed on the edge of a floor go down along it, mm.
const SIDE_DROP_MM: f64 = 200.0;
/// A counterweight arm, mm.
const ARM_MM: f64 = 1200.0;

/// An opening in a railing: from where it starts along the path, and what closes it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RailOpening {
    pub at_mm: f64,
    pub width_mm: f64,
    #[serde(default)]
    pub kind: GateKind,
    /// The gate opens to the other side.
    #[serde(default)]
    pub flip: bool,
}

/// The make of a railing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RailStyle {
    pub fill: RailFill,
    /// The rails between the handrail and the floor, when it is made of rails.
    pub mid_rails: u32,
    /// The room between two bars or two cables, or the side of the openings of a mesh, mm.
    pub gap_mm: f64,
    pub profile: RailProfile,
    /// The height of the toe board, mm; 0 for none.
    pub toe_mm: f64,
    pub mount: RailMount,
    pub fixing: RailFixing,
    pub ends: RailEnds,
    /// How far it leans inwards, degrees.
    pub lean_deg: f64,
    /// The height of a second handrail, mm; 0 for none.
    pub low_rail_mm: f64,
    /// A post at each corner of the path.
    pub corner_posts: bool,
    /// The outer side is on the left of the path.
    pub flip: bool,
    pub finish: WorkFinish,
}

impl Default for RailStyle {
    /// The railing the first drawings have: a handrail and two rails, its posts spread along the whole path.
    fn default() -> Self {
        RailStyle {
            fill: RailFill::Rails,
            mid_rails: 2,
            gap_mm: 110.0,
            profile: RailProfile::Square,
            toe_mm: 0.0,
            mount: RailMount::Embedded,
            fixing: RailFixing::Fixed,
            ends: RailEnds::Straight,
            lean_deg: 0.0,
            low_rail_mm: 0.0,
            corner_posts: false,
            flip: false,
            finish: WorkFinish::Steel,
        }
    }
}

impl RailFill {
    /// The room between its pieces it usually has, mm.
    pub fn usual_gap_mm(self) -> f64 {
        if self == RailFill::Mesh { 50.0 } else { 110.0 }
    }
}

impl RailStyle {
    /// A railing around a place people work at: a post at each corner and a toe board.
    pub fn work_place() -> RailStyle {
        RailStyle { mid_rails: 1, toe_mm: 100.0, corner_posts: true, finish: WorkFinish::Galvanised, ..RailStyle::default() }
    }

    pub fn validate(&self, height_mm: f64) -> Result<()> {
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if self.mid_rails > 12 || !ok(self.gap_mm, 10.0, 1000.0) {
            return Err(invalid("A railing has at most 12 rails, and 10 to 1000 mm between two bars."));
        }
        if !(ok(self.toe_mm, 0.0, 400.0) && self.toe_mm < height_mm / 2.0) {
            return Err(invalid("The toe board of a railing is at most 400 mm high, and less than half the railing."));
        }
        if !ok(self.lean_deg, 0.0, 45.0) {
            return Err(invalid("A railing leans 0 to 45 degrees."));
        }
        if self.low_rail_mm != 0.0 && !ok(self.low_rail_mm, 100.0, height_mm - 50.0) {
            return Err(invalid("The second handrail is at least 100 mm high, and under the first."));
        }
        Ok(())
    }
}

/// The sizes of a railing, mm.
#[derive(Clone, Copy, Debug)]
pub struct RailSizes {
    pub height_mm: f64,
    pub post_spacing_mm: f64,
    pub post_mm: f64,
    pub rail_mm: f64,
}

/// A railing built along a path.
#[derive(Clone, Debug, Default)]
pub struct RailWork {
    pub work: Metalwork,
    /// The feet of the posts, mm.
    pub posts: Vec<Vec3>,
    /// The handrail seen in plan, one line for each length between two openings.
    pub lines: Vec<Vec<Vec2>>,
    /// The gates and chains, drawn in plan.
    pub gates: Vec<GatePlan>,
    pub handrail_m: f64,
    pub fill_m2: f64,
    pub toe_m: f64,
}

/// A gate in plan: its hinge, the post it closes on, what it is, and which way it opens (1 to the left of the path, -1 to its right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GatePlan {
    pub hinge: Vec2,
    pub shut: Vec2,
    pub kind: GateKind,
    pub side: f64,
}

/// Where a railing `total` mm long stands, and its openings: each cut to what is on the path, those that overlap taken in turn.
fn cut(total: f64, openings: &[RailOpening]) -> (Vec<(f64, f64)>, Vec<(f64, f64, RailOpening)>) {
    let mut sorted: Vec<RailOpening> = openings.to_vec();
    sorted.sort_by(|a, b| a.at_mm.total_cmp(&b.at_mm));
    let (mut spans, mut gaps, mut from) = (Vec::new(), Vec::new(), 0.0_f64);
    for o in sorted {
        let (a, b) = (o.at_mm.max(from), (o.at_mm + o.width_mm).min(total));
        if b - a < 1.0 {
            continue;
        }
        if a - from > 1.0 {
            spans.push((from, a));
        }
        gaps.push((a, b, o));
        from = b;
    }
    if total - from > 1.0 {
        spans.push((from, total));
    }
    (spans, gaps)
}

/// The places of the posts of a length from `a` to `b`, `corners` being on it.
fn post_places(a: f64, b: f64, corners: &[f64], spacing: f64, at_corners: bool) -> Vec<f64> {
    let mut ends = vec![a];
    if at_corners {
        ends.extend(corners);
    }
    ends.push(b);
    let mut out = vec![a];
    for w in ends.windows(2) {
        let n = (((w[1] - w[0]) / spacing - 1e-9).ceil() as usize).max(1);
        out.extend((1..=n).map(|k| w[0] + (w[1] - w[0]) * k as f64 / n as f64));
    }
    out
}

/// A tube of a gate: its two ends, each its place along the railing and its height, and its width, mm.
type GateTube = ((f64, f64), (f64, f64), f64);

/// What closes the opening from `a` to `b`: the frame of a gate and its middle rail, or two chains.
fn gate_tubes(kind: GateKind, (a, b): (f64, f64), z: RailSizes, toe: f64) -> Vec<GateTube> {
    let (h, rail) = (z.height_mm, z.rail_mm);
    match kind {
        GateKind::Open => Vec::new(),
        GateKind::Chain => [h - rail, h / 2.0].map(|up| ((a, up), (b, up), 10.0)).to_vec(),
        GateKind::Gate | GateKind::Sliding => {
            let (l, r) = (a + z.post_mm / 2.0 + 15.0, b - z.post_mm / 2.0 - 15.0);
            let (foot, top) = (toe.max(100.0), h - rail / 2.0);
            let across = [foot, (foot + h) / 2.0, top].map(|up| ((l, up), (r, up), rail));
            across.into_iter().chain([l, r].map(|s| ((s, foot), (s, top), rail))).collect()
        }
    }
}

/// Builds a railing along `feet` (mm: the floor under it). `None` when the path has no length.
pub fn rail_work(feet: &[Vec3], sizes: RailSizes, st: &RailStyle, openings: &[RailOpening]) -> Option<RailWork> {
    use WorkRole as R;
    let t = Track::new(feet)?;
    let RailSizes { height_mm: h, post_spacing_mm, post_mm: post, rail_mm: rail } = sizes;
    let mut out = RailWork::default();
    let (side, f) = (if st.flip { -1.0 } else { 1.0 }, st.finish);
    let base = if st.mount == RailMount::Side { post / 2.0 + 10.0 } else { 0.0 };
    // How far out of the path the railing is, `up` above the floor.
    let off = |up: f64| side * (base - up.max(0.0) * st.lean_deg.to_radians().tan());
    let round = st.profile == RailProfile::Round;
    let thin = (rail * 0.6).max(8.0);
    let tube = |w: f64| match st.profile {
        RailProfile::Flat => (w * 0.25, w, false),
        _ => (w, w, round),
    };
    let toe = st.toe_mm;
    let (spans, gaps) = cut(t.total(), openings);
    let low = if st.mount == RailMount::Side { -SIDE_DROP_MM } else { 0.0 };
    let post_at = |out: &mut RailWork, i: usize, s: f64, top: f64| {
        let foot = t.on(i, s, off(0.0), 0.0);
        if out.posts.iter().any(|p| (*p - foot).len() < 1.0) {
            return;
        }
        out.posts.push(foot);
        let turn = t.angle(s);
        let size = if st.profile == RailProfile::Flat { (post, post * 0.25, false) } else { (post, post, round) };
        out.work.bar(t.on(i, s, off(0.0), low), t.on(i, s, off(top), top), size, R::Post, f);
        if let Some(b) = out.work.bars.last_mut() {
            b.turn = turn;
        }
        let along = Vec2::from_angle(turn);
        let inward = along.perp() * side;
        let flat = |c: Vec2, l: f64, w: f64, z: f64| -> Vec<Vec3> {
            [(-l, -w), (l, -w), (l, w), (-l, w)].iter().map(|(x, y)| (c + along * *x + inward * *y).to3(z)).collect()
        };
        match st.mount {
            RailMount::Embedded => {}
            RailMount::Plates => out.work.plate(flat(foot.xy(), post * 1.3, post * 1.3, foot.z + 8.0), 8.0, WorkFill::Solid, R::Foot, f),
            RailMount::Side => {
                let p = |x: f64, z: f64| (foot.xy() + inward * (post / 2.0 + 10.0) + along * x).to3(foot.z + z);
                out.work.plate(vec![p(-post, low), p(post, low), p(post, -20.0), p(-post, -20.0)], 8.0, WorkFill::Solid, R::Foot, f);
            }
            RailMount::Ballast => {
                let (a, b) = (foot.xy(), foot.xy() + inward * ARM_MM);
                let z = foot.z + post / 2.0;
                out.work.bar(a.to3(z), b.to3(z), (post, post, round), R::Foot, f);
                out.work.plate(flat(b, 150.0, 250.0, foot.z + 120.0), 120.0, WorkFill::Solid, R::Foot, WorkFinish::Concrete);
            }
        }
    };
    for (a, b) in spans.iter().copied() {
        let corners: Vec<f64> = t.s.iter().copied().filter(|s| *s > a + 1.0 && *s < b - 1.0).collect();
        let places = post_places(a, b, &corners, post_spacing_mm, st.corner_posts);
        for s in &places {
            // The last post of a length stands on the piece that ends there.
            let i = if (*s - b).abs() < 1e-6 { t.pieces(a, b).last().map_or(0, |p| p.0) } else { t.piece_at(*s) };
            post_at(&mut out, i, *s, h - rail / 2.0);
        }
        let mut line: Vec<Vec2> = Vec::new();
        let pieces = t.pieces(a, b);
        for (i, a, b) in pieces.iter().copied() {
            let at = |s: f64, up: f64| t.on(i, s, off(up), up);
            let level = |w: &mut Metalwork, up: f64, size: (f64, f64, bool), role: R| w.bar(at(a, up), at(b, up), size, role, f);
            level(&mut out.work, h - rail / 2.0, (rail, if st.profile == RailProfile::Flat { rail * 0.25 } else { rail }, round), R::Handrail);
            out.handrail_m += (at(b, h) - at(a, h)).len() / 1000.0;
            if st.low_rail_mm > 0.0 {
                level(&mut out.work, st.low_rail_mm, tube(rail), R::Handrail);
            }
            if line.is_empty() {
                line.push(at(a, 0.0).xy());
            }
            line.push(at(b, 0.0).xy());
            if toe > 0.0 {
                level(&mut out.work, toe / 2.0, (5.0, toe, false), R::ToeBoard);
                out.toe_m += (at(b, toe) - at(a, toe)).len() / 1000.0;
            }
            let foot = toe + 50.0;
            let area = (at(b, 0.0) - at(a, 0.0)).len() * (h - rail - foot).max(0.0) / 1.0e6;
            match st.fill {
                RailFill::Open => continue,
                RailFill::Rails => {
                    for k in 1..=st.mid_rails {
                        level(&mut out.work, toe + (h - toe) * f64::from(k) / f64::from(st.mid_rails + 1), tube(thin), R::Rail);
                    }
                    continue;
                }
                RailFill::Cables => {
                    let n = ((h - rail - toe) / st.gap_mm).ceil().clamp(1.0, 200.0) as usize;
                    for k in 1..n {
                        level(&mut out.work, toe + (h - rail - toe) * k as f64 / n as f64, (6.0, 6.0, true), R::Infill);
                    }
                    out.fill_m2 += area;
                    continue;
                }
                _ => level(&mut out.work, foot, tube(thin), R::Rail),
            }
            out.fill_m2 += area;
            let mut stops: Vec<f64> = places.iter().copied().filter(|s| *s > a + 1.0 && *s < b - 1.0).collect();
            stops.insert(0, a);
            stops.push(b);
            for w in stops.windows(2) {
                let (from, to) = (w[0] + post / 2.0, w[1] - post / 2.0);
                if to - from < 20.0 {
                    continue;
                }
                if st.fill == RailFill::Bars {
                    const BAR_MM: f64 = 14.0;
                    let n = ((to - from + BAR_MM) / (st.gap_mm + BAR_MM)).ceil().max(1.0) as usize;
                    for k in 1..n {
                        if out.work.bars.len() >= MAX_FILL {
                            break;
                        }
                        let s = from + (to - from) * k as f64 / n as f64;
                        out.work.bar(at(s, foot), at(s, h - rail), (BAR_MM, BAR_MM, round), R::Infill, f);
                        if let Some(bar) = out.work.bars.last_mut() {
                            bar.turn = t.angle(a);
                        }
                    }
                } else {
                    let (fill, thick, finish) = match st.fill {
                        RailFill::Mesh => (WorkFill::Mesh { pitch_mm: st.gap_mm }, 5.0, f),
                        RailFill::Perforated => (WorkFill::Perforated, 2.0, f),
                        RailFill::Glass => (WorkFill::Glass, 12.0, WorkFinish::Glass),
                        _ => (WorkFill::Solid, 2.0, f),
                    };
                    out.work.plate(vec![at(from, foot), at(to, foot), at(to, h - rail), at(from, h - rail)], thick, fill, R::Infill, finish);
                }
            }
        }
        if st.ends == RailEnds::Returned && !(t.closed && gaps.is_empty()) {
            let half = h - rail / 2.0;
            for (s, i, way) in [(a, pieces.first().map(|p| p.0), -1.0), (b, pieces.last().map(|p| p.0), 1.0)] {
                let Some(i) = i else { continue };
                let along = (Vec2::from_angle((t.p[i + 1].xy() - t.p[i].xy()).angle()) * (way * 200.0)).to3(0.0);
                let (top, mid) = (t.on(i, s, off(half), half), t.on(i, s, off(half / 2.0), half / 2.0));
                for (p, q) in [(top, top + along), (top + along, mid + along), (mid + along, mid)] {
                    out.work.bar(p, q, tube(rail), R::Handrail, f);
                }
            }
        }
        out.lines.push(line);
    }
    for (a, b, o) in gaps {
        if o.kind == GateKind::Open {
            continue;
        }
        // Straight from one side of the opening to the other, across a corner if there is one.
        let (i, j) = (t.piece_at(a + 0.01), t.piece_at(b - 0.01));
        let at = |s: f64, up: f64| {
            let (p, q) = (t.on(i, a, off(up), up), t.on(j, b, off(up), up));
            p + (q - p) * ((s - a) / (b - a))
        };
        for (p, q, w) in gate_tubes(o.kind, (a, b), sizes, toe) {
            out.work.bar(at(p.0, p.1), at(q.0, q.1), tube(w), R::Gate, f);
        }
        let (hinge, shut) = (at(a, 0.0).xy(), at(b, 0.0).xy());
        out.gates.push(GatePlan { hinge, shut, kind: o.kind, side: if o.flip { -side } else { side } });
    }
    Some(out)
}

impl RailWork {
    /// The length of the path the railing stands on, without its openings, mm.
    pub fn standing_mm(&self) -> f64 {
        self.lines.iter().flat_map(|l| l.windows(2)).map(|w| w[0].dist(w[1])).sum()
    }

    /// The railing in plan: the rail, its posts, and its gates with the way they open.
    pub(super) fn plan(&self, rail_mm: f64, units: HvacUnits, layer: &'static str) -> Vec<HvacPiece> {
        let u = |p: Vec2| Vec2::new(units.to_units(p.x), units.to_units(p.y));
        let mut kinds: Vec<EntityKind> = Vec::new();
        for l in &self.lines {
            let vertices = l.iter().map(|p| PolyVertex { p: u(*p), bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
            let const_width = units.to_units(rail_mm);
            kinds.push(EntityKind::LwPolyline(LwPolyline { vertices, closed: false, const_width, elevation: 0.0, plinegen: false }));
        }
        for b in self.work.bars.iter().filter(|b| b.role == WorkRole::Post) {
            let c = u(b.a.xy());
            if b.round {
                kinds.push(circle((c.x, c.y), units.to_units(b.wide_mm / 2.0)));
                continue;
            }
            let (along, across) =
                (Vec2::from_angle(b.turn) * units.to_units(b.wide_mm / 2.0), Vec2::from_angle(b.turn).perp() * units.to_units(b.high_mm / 2.0));
            kinds.push(poly(&[c - along - across, c + along - across, c + along + across, c - along + across].map(|p| (p.x, p.y)), true));
        }
        for g in &self.gates {
            let (h, s) = (u(g.hinge), u(g.shut));
            let across = (s - h).perp() * g.side;
            let seg = |a: Vec2, b: Vec2| line((a.x, a.y), (b.x, b.y));
            match g.kind {
                GateKind::Open => {}
                GateKind::Chain => kinds.push(seg(h, s)),
                GateKind::Sliding => {
                    // The leaf pushed back beside the railing, over the opening's own length.
                    let set = across * 0.08;
                    kinds.push(seg(h, s));
                    kinds.push(seg(h + set, s + set));
                    let tip = h + set;
                    kinds.push(seg(tip, tip + (s - h) * 0.12 + across * 0.05));
                }
                GateKind::Gate => {
                    let open = h + across;
                    kinds.push(seg(h, open));
                    let (from, to) = if g.side > 0.0 { (s - h, across) } else { (across, s - h) };
                    kinds.push(EntityKind::Arc(Arc { center: v3(h), radius: (s - h).len(), start: from.angle(), end: to.angle() }));
                }
            }
        }
        kinds.into_iter().map(|kind| HvacPiece { layer, kind }).collect()
    }

    /// What it takes, as lines of the takeoff of `object`.
    pub fn quantities(&self, object: &str, sizes: RailSizes, st: &RailStyle) -> Vec<WorkQuantity> {
        let mut make = format!("{}, h={:.0} mm, {}", st.fill.label(), sizes.height_mm, st.finish.label());
        if st.fixing != RailFixing::Fixed {
            make = format!("{make}, {}", st.fixing.label());
        }
        let mut list = vec![WorkQuantity {
            length_m: Some(self.handrail_m),
            area_m2: (self.fill_m2 > 0.0).then_some(self.fill_m2),
            ..WorkQuantity::new(object, "Railing", make)
        }];
        let posts = format!("{:.0} mm, {}", sizes.post_mm, st.mount.label());
        list.push(WorkQuantity { count: Some(self.posts.len()), ..WorkQuantity::new(object, "Railing post", posts) });
        if self.toe_m > 0.0 {
            list.push(WorkQuantity { length_m: Some(self.toe_m), ..WorkQuantity::new(object, "Toe board", format!("{:.0} mm", st.toe_mm)) });
        }
        for g in &self.gates {
            let width = format!("{}, {:.0} mm", g.kind.label(), g.hinge.dist(g.shut));
            super::metalwork::add_quantities(&mut list, vec![WorkQuantity { count: Some(1), ..WorkQuantity::new(object, "Gate", width) }]);
        }
        list
    }
}
