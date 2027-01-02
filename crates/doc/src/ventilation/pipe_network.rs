//! The pipe networks of a drawing, read from where the runs' ends meet (never stored), and their sizing: each
//! network of a service (and, for water, of a leg) starts at a run marked as its source; the loads typed at the free
//! ends are added up towards it; the flow follows from the load, and the size from the flow.

use cadcraft_geom::{Vec2, Vec3};
use cadcraft_hvac::{
    Air, DrainUse, FittingCoefficients, GasLimits, GasLine, Glycol, PipeCriteria, PipeGoverning, SupplyTube, Water, WaterTemperature,
    check_condensate_drain, check_water_pipe, size_condensate_drain, size_water_pipe,
};

mod gas;
mod plumbing;

pub use plumbing::PlumbingLoad;

use super::pipe_fittings::{PipeFittingKind, STRAIGHT_DEG, bend_deg, elbow_kind, way3};
use super::pipe_riser::in_shaft;
use super::{PipeLeg, PipeParams, PipeRiserParams, PipeService, ahu_of, equipment_of, invalid, part_of, same_network};
use crate::{EntityKind, Handle, Result, storey_key};

/// How close two ends are to be one point, mm; and, as a share of the wider pipe, how close to its axis.
pub(super) const MEET_MM: f64 = 15.0;
/// Most runs one network reads.
pub const MAX_PIPES: usize = 20_000;

/// The temperature differences the water networks are sized for, K, and the slope of the drains, %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipeSizingParams {
    pub delta_t_chilled: f64,
    pub delta_t_hot: f64,
    pub delta_t_change_over: f64,
    /// The slope of a condensate drain, %.
    pub drain_slope_percent: f64,
    pub criteria: PipeCriteria,
    /// ζ of the elbows, tees and reducers of the water networks.
    pub fittings: FittingCoefficients,
    /// How often the fixtures are used, for the waste and soil water, and what the domestic water runs in.
    pub usage: DrainUse,
    pub tube: SupplyTube,
    /// What the gas and the compressed air are sized with.
    pub gas: GasLimits,
}

impl PipeSizingParams {
    /// How much the water of a network of `service` changes from the flow to the return, K.
    pub(super) fn delta_t(&self, service: PipeService) -> f64 {
        match service {
            PipeService::HotWater => self.delta_t_hot,
            PipeService::ChangeOver => self.delta_t_change_over,
            _ => self.delta_t_chilled,
        }
    }
}

impl Default for PipeSizingParams {
    /// 7/12 °C for chilled water, 70/50 °C for hot water, and the chilled-water difference for the change-over network
    /// (its cooling duty is the larger flow).
    fn default() -> Self {
        PipeSizingParams {
            delta_t_chilled: 5.0,
            delta_t_hot: 20.0,
            delta_t_change_over: 5.0,
            drain_slope_percent: 1.0,
            criteria: PipeCriteria::default(),
            fittings: FittingCoefficients::water(),
            usage: DrainUse::default(),
            tube: SupplyTube::default(),
            gas: GasLimits::default(),
        }
    }
}

/// One run of a sized network.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeResult {
    pub handle: Handle,
    pub dn_mm: f64,
    /// The load the run carries, kW (l/h for a drain), and the flow, m³/h.
    pub load: f64,
    pub flow_m3h: f64,
    pub velocity_ms: f64,
    pub gradient_pa_m: f64,
    pub imposed: bool,
    pub governing: PipeGoverning,
    /// The pressure lost in the run itself, kPa, and in the parts in the line of the pipe that the run is reached through
    /// (the ones before it, towards the source), each with its loss.
    pub run_loss_kpa: f64,
    pub part_loss_kpa: f64,
    pub parts: Vec<(Handle, f64)>,
    /// The fitting the run is entered through, seen from it (a tee is passed straight on, or turned in), and what it loses, kPa.
    pub fitting: Option<PathFitting>,
    pub fitting_loss_kpa: f64,
    /// What is lost from the source to its far end, kPa, the length it counts for, m, and its bore, mm.
    pub path_loss_kpa: f64,
    pub length_m: f64,
    pub inner_mm: f64,
    /// Where it ends, when nothing goes on from there: at a device.
    pub end: Option<Vec2>,
    /// The fixtures it serves, for a plumbing pipe.
    pub plumbing: Option<PlumbingLoad>,
}

/// A fitting as a path of water meets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathFitting {
    Bend(PipeFittingKind),
    TeeStraight,
    TeeBranch,
    Reducer,
}

impl PathFitting {
    /// The word commands give it.
    pub fn name(self) -> &'static str {
        match self {
            PathFitting::Bend(PipeFittingKind::Elbow90) => "elbow90",
            PathFitting::Bend(PipeFittingKind::Elbow45) => "elbow45",
            PathFitting::Bend(_) => "elbow",
            PathFitting::TeeStraight => "teeStraight",
            PathFitting::TeeBranch => "teeBranch",
            PathFitting::Reducer => "reducer",
        }
    }
}

/// A sized network: its service and leg, its source run, its total load and its runs.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeNetworkReport {
    pub service: PipeService,
    pub leg: PipeLeg,
    pub source: Handle,
    pub total_load: f64,
    /// The pressure lost from the source to the far end of the most unfavourable run (pipes, parts and fittings), kPa, and that run.
    pub total_loss_kpa: f64,
    /// What of it the elbows, tees and reducers on that way lose.
    pub total_fitting_loss_kpa: f64,
    pub critical: Handle,
    /// The glycol the network was sized with.
    pub glycol: Option<Glycol>,
    pub runs: Vec<PipeResult>,
    pub warnings: Vec<String>,
}

/// What a pipe can end in: an equipment or an air handling unit, a rectangle turned about its centre (drawing units),
/// with the power it asks of each water service, kW.
pub(super) struct Equip {
    /// The storey it is on ([`crate::storey_key`]).
    pub(super) storey: u64,
    pub(super) centre: Vec2,
    pub(super) rotation: f64,
    pub(super) half_length: f64,
    pub(super) half_width: f64,
    /// A chiller: the water networks start from it.
    pub(super) chiller: bool,
    pub(super) loads: Vec<(PipeService, f64)>,
    /// The part, for the ones in the line of a pipe.
    pub(super) part: Option<(crate::Handle, super::PartParams)>,
    /// The equipment, for the ones that are.
    pub(super) unit: Option<super::EquipmentParams>,
}

impl Equip {
    /// Whether `p` is within the footprint, `margin` drawing units out.
    pub(super) fn holds(&self, p: Vec2, margin: f64) -> bool {
        let (s, c) = self.rotation.sin_cos();
        let (dx, dy) = (p.x - self.centre.x, p.y - self.centre.y);
        let (x, y) = (dx * c + dy * s, -dx * s + dy * c);
        x.abs() <= self.half_length + margin && y.abs() <= self.half_width + margin
    }

    /// The power it asks of a network of `service`, kW.
    fn power(&self, service: PipeService) -> Option<f64> {
        let total: f64 = self.loads.iter().filter(|(s, _)| *s == service).map(|(_, kw)| kw).sum();
        (total > 0.0).then_some(total)
    }
}

struct Run {
    handle: Handle,
    storey: u64,
    params: PipeParams,
    a: Vec2,
    b: Vec2,
}

struct Node {
    run: usize,
    parent: Option<usize>,
    /// Whether the run is entered by its start (the block's origin).
    at_start: bool,
    /// The parts in the line of the pipe that the run is reached through (indices in the bridges).
    via: Vec<usize>,
    /// Whether it leaves the run before it on its way, not at its end (plumbing: a branch on a collector).
    mid: bool,
}

/// A pipe riser of the drawing with its shaft and the storey it is on.
pub(super) type RiserShaft = (Handle, PipeRiserParams, Vec<Vec2>, u64);

/// The networks, the runs to write with what they were sized to, and the warnings.
type SizedNetworks = (Vec<PipeNetworkReport>, Vec<(Handle, PipeParams)>, Vec<String>);

/// Whether the shaft `riser` stands for what is at `at` on `storey`: it holds it, and is on that storey or no shaft of that storey does.
fn serves(risers: &[RiserShaft], riser: &RiserShaft, storey: u64, at: Vec2, margin: f64) -> bool {
    in_shaft(&riser.2, at, margin) && (riser.3 == storey || !risers.iter().any(|o| o.3 == storey && in_shaft(&o.2, at, margin)))
}

/// What pipe `run` finds at `at` in a shaft: the line of a riser that is its network.
fn riser_line_at<'a>(risers: &'a [RiserShaft], run: &Run, at: Vec2) -> Option<&'a super::RiserLine> {
    let margin = run.params.units.to_units(MEET_MM);
    let (service, leg) = group(&run.params);
    risers.iter().filter(|r| serves(risers, r, run.storey, at, margin)).find_map(|(_, r, ..)| r.line_for(service, leg))
}

/// Whether a riser takes the end `p` of `run` to the end `q` of `other`, on another storey: its shaft holds both and it has a line of their network.
/// A line what the other floors take was typed on is where the network ends.
fn riser_links(risers: &[RiserShaft], run: &Run, p: Vec2, other: &Run, q: Vec2) -> bool {
    let margin = run.params.units.to_units(MEET_MM);
    let (service, leg) = group(&run.params);
    let line = |r: &PipeRiserParams| r.line_for(service, leg).is_some_and(|l| l.incoming.is_none_or(|v| v <= 0.0));
    // (Typed on the shaft of either storey.)
    let ends_there = || riser_incoming(risers, run, p).is_some() || riser_incoming(risers, other, q).is_some();
    run.storey != other.storey
        && risers.iter().any(|(_, r, outline, _)| line(r) && in_shaft(outline, p, margin) && in_shaft(outline, q, margin))
        && !ends_there()
}

/// What the line a pipe ends on carries to the other floors, when it was typed.
fn riser_incoming(risers: &[RiserShaft], run: &Run, at: Vec2) -> Option<f64> {
    riser_line_at(risers, run, at).and_then(|l| l.incoming).filter(|v| *v > 0.0)
}

fn group(p: &PipeParams) -> (PipeService, PipeLeg) {
    (p.service, if p.service.has_legs() { p.leg } else { PipeLeg::Supply })
}

impl crate::Drawing {
    /// Reads every pipe network of model space and sizes it (the runs whose size was given are checked, not changed),
    /// writing the flow, velocity and pressure loss on the runs and the size on the others. Refrigerant lines are
    /// not sized: their size is the user's. Returns a report per network, and warnings for runs that belong to none.
    pub fn size_pipes(&mut self, sizing: &PipeSizingParams) -> Result<(Vec<PipeNetworkReport>, Vec<String>)> {
        self.size_pipes_on(sizing, None)
    }

    /// [`Self::size_pipes`], for the networks that have a run on `level`: one that a riser takes to other storeys is sized whole.
    pub fn size_pipes_on(&mut self, sizing: &PipeSizingParams, level: Option<&str>) -> Result<(Vec<PipeNetworkReport>, Vec<String>)> {
        let runs = self.water_runs();
        let risers = self.pipe_shafts();
        let (reports, writes, mut warnings) = self.sized(&runs, &risers, sizing, level)?;
        // The shafts of the other levels keep what they carry, but for those a network of this one goes through.
        let here = |h: Handle| self.entity(h).is_some_and(|e| crate::taken_on(level, e));
        let sized: std::collections::HashSet<Handle> = reports.iter().flat_map(|n| n.runs.iter().map(|r| r.handle)).collect();
        let touched = |r: &RiserShaft| {
            let margin = r.1.units.to_units(MEET_MM);
            let mut on_it = runs.iter().filter(|x| x.storey == r.3 && sized.contains(&x.handle));
            on_it.any(|x| [x.a, x.b].iter().any(|p| in_shaft(&r.2, *p, margin)))
        };
        let kept: Vec<Handle> = risers.iter().filter(|r| level.is_none() || here(r.0) || touched(r)).map(|r| r.0).collect();
        for (h, p) in writes {
            self.regenerate_pipe(h, &p)?;
        }
        warnings.extend(self.size_riser_lines(&runs, &reports, &risers, sizing, &kept)?);
        Ok((reports, warnings))
    }

    /// What [`Self::size_pipes`] reports, the drawing left as it is.
    pub(super) fn pipe_networks(&self, sizing: &PipeSizingParams) -> Result<(Vec<PipeNetworkReport>, Vec<String>)> {
        self.sized(&self.water_runs(), &self.pipe_shafts(), sizing, None).map(|(reports, _, warnings)| (reports, warnings))
    }

    pub(super) fn pipe_shafts(&self) -> Vec<RiserShaft> {
        let storey = |h: Handle| self.entity(h).map_or(0, |e| storey_key(&e.common.xdata));
        self.pipe_risers().into_iter().map(|(h, r, outline)| (h, r, outline, storey(h))).collect()
    }

    fn water_runs(&self) -> Vec<Run> {
        self.model
            .iter()
            .filter_map(|e| {
                self.pipe_ends(e.handle).map(|(params, a, b)| Run { handle: e.handle, storey: storey_key(&e.common.xdata), params, a, b })
            })
            .filter(|r| !r.params.service.is_refrigerant())
            .collect()
    }

    fn sized(&self, runs: &[Run], risers: &[RiserShaft], sizing: &PipeSizingParams, level: Option<&str>) -> Result<SizedNetworks> {
        let here = |h: Handle| self.entity(h).is_some_and(|e| crate::taken_on(level, e));
        if runs.len() > MAX_PIPES {
            return Err(invalid(format!("Pipes are sized {MAX_PIPES} at a time at most.")));
        }
        let equipment = self.equipment_footprints();
        let bridges = self.part_bridges();
        let fixtures = self.fixtures_on_pipes(runs);
        let mut unsized_loops = 0;
        let mut taken = vec![false; runs.len()];
        let mut reports = Vec::new();
        let mut writes: Vec<(Handle, PipeParams)> = Vec::new();
        // A run a riser may bring its water from another storey starts a network of its own only when no network has come that far.
        let brought = |r: &Run| {
            runs.iter().any(|o| {
                o.storey != r.storey && group(&o.params) == group(&r.params) && [o.a, o.b].iter().any(|p| riser_links(risers, r, r.a, o, *p))
            })
        };
        let (last, first): (Vec<usize>, Vec<usize>) = (0..runs.len()).partition(|&i| runs.get(i).is_some_and(|r| !r.params.source && brought(r)));
        for i in first.into_iter().chain(last) {
            let Some(root) = runs.get(i) else { continue };
            let from_chiller = root.params.service.has_legs()
                && equipment.iter().any(|q| q.chiller && q.storey == root.storey && q.holds(root.a, root.params.units.to_units(MEET_MM)));
            // A run that starts in a shaft whose riser has a line of its network takes the riser as its source.
            let from_riser = !root.params.service.is_refrigerant() && riser_line_at(risers, root, root.a).is_some();
            if !(root.params.source || from_chiller || from_riser) || taken.get(i).copied().unwrap_or(true) {
                continue;
            }
            let nodes = read_tree(runs, &mut taken, i, &bridges, risers);
            if !nodes.iter().filter_map(|n| runs.get(n.run)).any(|r| here(r.handle)) {
                continue;
            }
            let (report, changed) = match group(&root.params).0 {
                PipeService::HotWaterLoop => {
                    unsized_loops += 1;
                    continue;
                }
                s if s.is_plumbing() && s != PipeService::RainWater => plumbing::size(runs, &nodes, &fixtures, &bridges, risers, sizing)?,
                s if s.is_gas() => gas::size(runs, &nodes, &equipment, &bridges, risers, sizing)?,
                _ => size_tree(runs, &nodes, &equipment, &bridges, risers, sizing)?,
            };
            writes.extend(changed);
            reports.push(report);
        }
        let mut warnings = Vec::new();
        if unsized_loops > 0 {
            warnings
                .push("the return loop of the hot water is not sized: its flow follows from the heat its pipes lose, not from the fixtures".into());
        }
        for (r, t) in runs.iter().zip(&taken) {
            if !t && here(r.handle) {
                warnings.push(format!(
                    "the {} run at ({:.0}, {:.0}) belongs to no network: mark the run that starts at the source (\"Starts at the source\")",
                    r.params.tag(),
                    r.a.x,
                    r.a.y
                ));
            }
        }
        let storey = level.map(|l| storey_key(&crate::with_level(&[], l)));
        let equipment: Vec<Equip> = equipment.into_iter().filter(|q| q.storey == 0 || storey.is_none_or(|s| s == q.storey)).collect();
        warnings.extend(self.fan_coil_warnings(&equipment, sizing));
        Ok((reports, writes, warnings))
    }
}

/// The tree of runs from source run `root`, entered at its start: a run is the child of the run whose far end it
/// starts on, of the same service and leg.
fn read_tree(runs: &[Run], taken: &mut [bool], root: usize, bridges: &[Equip], risers: &[RiserShaft]) -> Vec<Node> {
    let mut nodes = vec![Node { run: root, parent: None, at_start: true, via: Vec::new(), mid: false }];
    if let Some(t) = taken.get_mut(root) {
        *t = true;
    }
    let Some(r0) = runs.get(root) else { return nodes };
    let wanted = group(&r0.params);
    let mut next = 0;
    while let Some(n) = nodes.get(next) {
        let Some(cur) = runs.get(n.run) else { break };
        let to = if n.at_start { cur.b } else { cur.a };
        // The foot and the head of a vertical pipe are at one place in plan: a pipe joins the end whose altitude is nearest to its own.
        let here = cur.params.altitude_at_mm(n.at_start);
        let off = |z: Option<f64>| here.zip(z).map(|(h, z)| (h - z).abs());
        let mut found = Vec::new();
        for (j, other) in runs.iter().enumerate() {
            if taken.get(j).copied().unwrap_or(true) || group(&other.params) != wanted {
                continue;
            }
            let tol = other
                .params
                .units
                .to_units(MEET_MM)
                .max(0.75 * other.params.units.to_units(other.params.plan_width_mm().max(cur.params.plan_width_mm())));
            // An end meets the point directly, or through a part in the line of the pipe (a valve, a pump) that holds both.
            // On another storey, only through a riser.
            let meets = |end: Vec2| -> Option<Vec<usize>> {
                if other.storey != cur.storey {
                    return riser_links(risers, cur, to, other, end).then(Vec::new);
                }
                if end.near(to, tol) {
                    return Some(Vec::new());
                }
                let through: Vec<usize> = (0..bridges.len())
                    .filter(|&k| bridges.get(k).is_some_and(|b| b.storey == cur.storey && b.holds(to, tol) && b.holds(end, tol)))
                    .collect();
                (!through.is_empty()).then_some(through)
            };
            let on_the_way =
                |end: Vec2| wanted.0.is_plumbing() && other.storey == cur.storey && off_axis(end, cur.a, cur.b).is_some_and(|d| d <= tol);
            if !other.params.is_vertical() && nearer_to_a_vertical(runs, cur, (to, here), other, tol) {
                continue;
            }
            let head_first = other.params.is_vertical() && off(other.params.altitude_at_mm(true)) < off(other.params.altitude_at_mm(false));
            if let (true, Some(via)) = (head_first, meets(other.b)) {
                found.push((j, false, via, false));
            } else if let Some(via) = meets(other.a) {
                found.push((j, true, via, false));
            } else if let Some(via) = meets(other.b) {
                found.push((j, false, via, false));
            } else if on_the_way(other.a) {
                found.push((j, true, Vec::new(), true));
            } else if on_the_way(other.b) {
                found.push((j, false, Vec::new(), true));
            }
        }
        for (j, at_start, via, mid) in found {
            if let Some(t) = taken.get_mut(j) {
                *t = true;
            }
            nodes.push(Node { run: j, parent: Some(next), at_start, via, mid });
        }
        next += 1;
        if nodes.len() > MAX_PIPES {
            break;
        }
    }
    nodes
}

/// Whether the end of `other` at `to`, where the run `cur` leaves at altitude `here`, is the business of a vertical pipe of its network that stands there:
/// one of whose ends is at an altitude nearer to its own.
fn nearer_to_a_vertical(runs: &[Run], cur: &Run, (to, here): (Vec2, Option<f64>), other: &Run, tol: f64) -> bool {
    let (Some(mine), Some(z)) = (here, other.params.altitude_at_mm(other.b.dist(to) < other.a.dist(to))) else { return false };
    let at_hand = |r: &&Run| r.params.is_vertical() && r.storey == cur.storey && r.a.near(to, tol) && group(&r.params) == group(&other.params);
    let nearer = |l: f64| (l - z).abs() + 1.0 < (mine - z).abs();
    runs.iter().filter(at_hand).any(|r| [false, true].into_iter().filter_map(|e| r.params.altitude_at_mm(e)).any(nearer))
}

/// How far `p` is from the axis of the run from `a` to `b`, when it is beside it.
fn off_axis(p: Vec2, a: Vec2, b: Vec2) -> Option<f64> {
    let along = (b - a).normalized();
    let t = (p - a).dot(along);
    (along != Vec2::ZERO && (0.0..=a.dist(b)).contains(&t)).then(|| (a + along * t).dist(p))
}

/// The unit vector along which node `n` is run through, away from the source.
fn way(runs: &[Run], n: &Node) -> Option<Vec3> {
    let r = runs.get(n.run)?;
    let d = way3(&r.params, r.a, r.b);
    (d != Vec3::ZERO).then_some(if n.at_start { d } else { -d })
}

/// The fitting node `n` is entered through and its ζ: a tee when the pipe before it feeds several, once for each way through it; else an
/// elbow where they turn, or a reducer where they are in line and their sizes (mm) differ.
fn entered_through(runs: &[Run], parent: &Node, n: &Node, siblings: usize, sizes: (f64, f64), c: &FittingCoefficients) -> Option<(PathFitting, f64)> {
    let bend = bend_deg(way(runs, parent)?, way(runs, n)?);
    let straight = bend <= STRAIGHT_DEG;
    match (siblings > 1, straight) {
        // Through a tee, what turns less than half a right angle is still the straight way.
        (true, _) if bend < 45.0 => Some((PathFitting::TeeStraight, c.tee_straight)),
        (true, _) => Some((PathFitting::TeeBranch, c.tee_branch)),
        (false, false) => Some((PathFitting::Bend(elbow_kind(bend)), c.elbow(bend))),
        (false, true) if (sizes.0 - sizes.1).abs() > 1e-6 => Some((PathFitting::Reducer, c.reducer)),
        (false, true) => None,
    }
}

/// What runs in a network that [`size_tree`] sizes.
enum Carried {
    /// Water and how much its temperature changes, K.
    Water(Water, f64),
    Gas(GasLine),
    /// Condensate, by gravity.
    Drain,
}

impl Carried {
    /// The fluid whose friction loses pressure; none by gravity.
    fn fluid(&self) -> Option<Air> {
        match self {
            Carried::Water(w, _) => Some(w.fluid()),
            Carried::Gas(g) => Some(g.fluid),
            Carried::Drain => None,
        }
    }

    /// The flow of `load`, m³/h, and the pipe for it: the one of size `imposed`, else the smallest within the criteria; a drain falls by `slope` %.
    fn size(&self, load: f64, imposed: Option<f64>, criteria: &PipeCriteria, slope: f64) -> cadcraft_hvac::Result<(f64, cadcraft_hvac::PipeSizing)> {
        match self {
            Carried::Water(water, dt) => {
                let flow = water.flow_m3h(load, *dt)?;
                Ok((flow, imposed.map_or_else(|| size_water_pipe(flow, *water, criteria), |dn| check_water_pipe(flow, dn, *water, criteria))?))
            }
            Carried::Gas(gas) => {
                let flow = gas.flow_m3h(load);
                Ok((flow, imposed.map_or_else(|| gas.size(flow, criteria), |dn| gas.check(flow, dn, criteria.material))?))
            }
            Carried::Drain => {
                let size = imposed.map_or_else(|| size_condensate_drain(load, slope), |dn| Ok(check_condensate_drain(dn, slope)?.0))?;
                Ok((load / 1000.0, size))
            }
        }
    }

    /// Whether the largest pipe there is, `size`, is still beyond the limits.
    fn beyond(&self, size: &cadcraft_hvac::PipeSizing, criteria: &PipeCriteria) -> bool {
        let fastest = match self {
            Carried::Water(..) => cadcraft_hvac::max_velocity_ms(size.dn_mm),
            Carried::Gas(gas) => gas.max_velocity_ms.unwrap_or(f64::INFINITY),
            Carried::Drain => return false,
        };
        size.velocity_ms > criteria.max_velocity_ms.unwrap_or(fastest) || size.gradient_pa_m > criteria.max_gradient_pa_m
    }

    /// What a part in the line loses with `flow` m³/h.
    fn part_loss_kpa(&self, part: &super::PartParams, fluid: &Air, flow: f64, size: &cadcraft_hvac::PipeSizing) -> f64 {
        match self {
            Carried::Gas(g) => part.pressure_loss_in(fluid.density, g.in_pipe_m3h(flow), size.velocity_ms, size.gradient_pa_m),
            _ => part.pressure_loss_kpa(flow, size.velocity_ms, size.gradient_pa_m),
        }
    }
}

fn size_tree(
    runs: &[Run],
    nodes: &[Node],
    equipment: &[Equip],
    bridges: &[Equip],
    risers: &[RiserShaft],
    sizing: &PipeSizingParams,
) -> Result<(PipeNetworkReport, Vec<(Handle, PipeParams)>)> {
    let mut warnings: Vec<String> = Vec::new();
    let Some(root_run) = nodes.first().and_then(|n| runs.get(n.run)) else { return Err(invalid("A network has a source.")) };
    let (service, leg) = group(&root_run.params);
    // The loads added up from the leaves to the source.
    let mut total: Vec<f64> = nodes
        .iter()
        .map(|n| {
            let Some(r) = runs.get(n.run) else { return 0.0 };
            let far = if n.at_start { r.b } else { r.a };
            let leaf = !nodes.iter().any(|m| m.parent.and_then(|p| nodes.get(p)).is_some_and(|q| q.run == n.run));
            r.params
                .load_kw
                .or_else(|| {
                    let margin = r.params.units.to_units(MEET_MM);
                    leaf.then(|| {
                        equipment
                            .iter()
                            .filter(|q| q.storey == r.storey && q.holds(far, margin))
                            .find_map(|q| q.power(r.params.service))
                            .or_else(|| riser_incoming(risers, r, far))
                    })
                    .flatten()
                })
                .unwrap_or(0.0)
        })
        .collect();
    let own = total.clone();
    for i in (0..nodes.len()).rev() {
        let (t, parent) = (total.get(i).copied().unwrap_or(0.0), nodes.get(i).and_then(|n| n.parent));
        if let Some(p) = parent.and_then(|p| total.get_mut(p)) {
            *p += t;
        }
    }
    let mut children = vec![0_usize; nodes.len()];
    for p in nodes.iter().filter_map(|n| n.parent) {
        if let Some(c) = children.get_mut(p) {
            *c += 1;
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let leaf_without_load = children.get(i) == Some(&0) && own.get(i).copied().unwrap_or(0.0) <= 0.0;
        if let (true, Some(r)) = (leaf_without_load, runs.get(n.run)) {
            warnings.push(format!(
                "the {} run ending at ({:.0}, {:.0}) serves no load: type the load of the unit it feeds",
                r.params.tag(),
                r.b.x,
                r.b.y
            ));
        }
    }
    // One fluid runs through the whole network: that of the run nearest its source that says it, else of the other leg (a return drawn after
    // the glycol was given), which has the same name.
    let same_name =
        |r: &&Run| !r.params.network.is_empty() && r.params.service == service && same_network(&r.params.network, &root_run.params.network);
    let glycol = nodes
        .iter()
        .filter_map(|n| runs.get(n.run))
        .find_map(|r| r.params.glycol)
        .or_else(|| runs.iter().filter(same_name).find_map(|r| r.params.glycol));
    let water_of = |temperature| Water { temperature, glycol };
    let carried = match service {
        PipeService::ChilledWater => Carried::Water(water_of(WaterTemperature::Cold), sizing.delta_t_chilled),
        PipeService::HotWater => Carried::Water(water_of(WaterTemperature::Hot), sizing.delta_t_hot),
        PipeService::ChangeOver => Carried::Water(water_of(WaterTemperature::Mixed), sizing.delta_t_change_over),
        _ => gas::line(service, &sizing.gas).map_or(Carried::Drain, Carried::Gas),
    };
    let fluid = carried.fluid();
    let mut results: Vec<PipeResult> = Vec::with_capacity(nodes.len());
    let mut changed = Vec::new();
    // The pressure lost from the source to the far end of each run, and what of it is lost in fittings.
    let mut path: Vec<(f64, f64)> = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        let Some(r) = runs.get(n.run) else { continue };
        let load = total.get(i).copied().unwrap_or(0.0);
        let mut p = r.params.clone();
        let criteria = sizing.criteria.of(p.material);
        // The slope the run has, when it is one a drain is worked out for.
        let slope = p.slope_pct.filter(|s| *s >= 0.1).map_or(sizing.drain_slope_percent, |s| s.min(50.0));
        let hvac = |e: cadcraft_hvac::HvacError| invalid(e.to_string());
        let (flow, size) = carried.size(load, p.imposed.then_some(p.dn_mm), &criteria, slope).map_err(hvac)?;
        if !p.imposed {
            p.dn_mm = size.dn_mm;
            if carried.beyond(&size, &criteria) {
                let (x, y, q) = (r.a.x, r.a.y, flow / 3.6);
                warnings.push(format!("the {} run at ({x:.0}, {y:.0}) is too small for its {q:.2} l/s, and no larger tube is known", p.tag()));
            }
        } else if matches!(carried, Carried::Water(..)) && size.velocity_ms > cadcraft_hvac::max_velocity_ms(p.dn_mm) {
            warnings.push(format!("the {} run at ({:.0}, {:.0}) is too small for its flow: {:.2} m/s", p.tag(), r.a.x, r.a.y, size.velocity_ms));
        } else if matches!(carried, Carried::Drain) && check_condensate_drain(p.dn_mm, slope).map_err(hvac)?.1 < load {
            let wanted = size_condensate_drain(load, slope).map_err(hvac)?.dn_mm;
            let needed = if wanted > p.dn_mm { format!(": \u{d8}{wanted:.0} is needed") } else { ", and no larger tube is known".into() };
            warnings.push(format!("the {} run at ({:.0}, {:.0}) is too small for its {:.2} l/s{needed}", p.tag(), r.a.x, r.a.y, load / 3600.0));
        }
        (p.flow_m3h, p.velocity, p.loss_pa_m) = (Some(flow), Some(size.velocity_ms), fluid.map(|_| size.gradient_pa_m));
        // Which way the fluid runs along the block's x axis: away from the source for a supply, towards it for a return and a drain.
        let away = service.is_gas() || (service.has_legs() && leg == PipeLeg::Supply);
        p.flow_forward = Some(away == n.at_start);
        // What the run and the parts before it lose (a drain runs by gravity: nothing).
        let run_loss = if fluid.is_some() { size.gradient_pa_m * r.params.length_m() / 1000.0 } else { 0.0 };
        let mut parts: Vec<(Handle, f64)> = Vec::new();
        if let Some(f) = &fluid {
            for k in &n.via {
                if let Some((h, part)) = bridges.get(*k).and_then(|b| b.part.as_ref()) {
                    parts.push((*h, carried.part_loss_kpa(part, f, flow, &size)));
                }
            }
        }
        let part_loss: f64 = parts.iter().map(|x| x.1).sum();
        let before = n.parent.and_then(|pi| Some((nodes.get(pi)?, results.get(pi)?, *children.get(pi)?)));
        let through = fluid.zip(before).and_then(|(fluid, (parent, sized, siblings))| {
            entered_through(runs, parent, n, siblings, (sized.dn_mm, p.dn_mm), &sizing.fittings).map(|(f, zeta)| {
                // On the dynamic pressure of the run entered; of the faster of the two for a reducer.
                let v = if f == PathFitting::Reducer { size.velocity_ms.max(sized.velocity_ms) } else { size.velocity_ms };
                (f, zeta * fluid.dynamic_pressure(v) / 1000.0)
            })
        });
        let fitting_loss = through.map_or(0.0, |x| x.1);
        let (loss, fittings) = n.parent.and_then(|pi| path.get(pi)).copied().unwrap_or((0.0, 0.0));
        path.push((loss + run_loss + part_loss + fitting_loss, fittings + fitting_loss));
        results.push(PipeResult {
            handle: r.handle,
            dn_mm: p.dn_mm,
            load,
            flow_m3h: flow,
            velocity_ms: size.velocity_ms,
            gradient_pa_m: size.gradient_pa_m,
            imposed: p.imposed,
            governing: size.governing,
            run_loss_kpa: run_loss,
            part_loss_kpa: part_loss,
            parts,
            fitting: through.map(|x| x.0),
            fitting_loss_kpa: fitting_loss,
            path_loss_kpa: loss + run_loss + part_loss + fitting_loss,
            length_m: r.params.length_m(),
            inner_mm: size.inner_mm,
            end: (children.get(i) == Some(&0)).then_some(if n.at_start { r.b } else { r.a }),
            plumbing: None,
        });
        changed.push((r.handle, p));
    }
    let total_load = total.first().copied().unwrap_or(0.0);
    let (worst, (total_loss_kpa, total_fitting_loss_kpa)) =
        path.iter().enumerate().fold((0, (0.0, 0.0)), |m, (i, v)| if v.0 > m.1.0 { (i, *v) } else { m });
    let critical = results.get(worst).map_or(root_run.handle, |x| x.handle);
    Ok((
        PipeNetworkReport {
            service,
            leg,
            source: root_run.handle,
            total_load,
            total_loss_kpa,
            total_fitting_loss_kpa,
            critical,
            glycol,
            runs: results,
            warnings,
        },
        changed,
    ))
}

/// How far the end of a tube may be from the body of a refrigerant branch part and still be on it, mm.
const BRANCH_REACH_MM: f64 = 250.0;

impl crate::Drawing {
    /// The parts in the line of a pipe, as footprints the network is read through.
    pub(super) fn part_bridges(&self) -> Vec<Equip> {
        self.model
            .iter()
            .filter_map(|e| {
                let p = part_of(e).filter(|p| p.kind.is_inline())?;
                let EntityKind::Insert(i) = &e.kind else { return None };
                Some(Equip {
                    storey: storey_key(&e.common.xdata),
                    centre: Vec2::new(i.insert.x, i.insert.y),
                    rotation: i.rotation,
                    half_length: p.units.to_units(p.length_mm) * i.scale.x.abs() / 2.0,
                    half_width: p.units.to_units(p.width_mm) * i.scale.y.abs() / 2.0,
                    chiller: false,
                    loads: Vec::new(),
                    part: Some((e.handle, p)),
                    unit: None,
                })
            })
            .collect()
    }

    /// The refrigerant branch parts (Y joints, headers, branch boxes) as footprints: the tubes that end in one are one circuit, though the part is not in the line of a
    /// pipe.
    pub(super) fn branch_outlines(&self) -> Vec<Equip> {
        self.model
            .iter()
            .filter_map(|e| {
                let p = part_of(e).filter(|p| p.kind.is_refrigerant() && !p.kind.is_inline())?;
                let EntityKind::Insert(i) = &e.kind else { return None };
                // The tubes end at the outlets, which stand out of the body of the part: the outline is taken wider by the reach of an outlet.
                let reach = p.units.to_units(BRANCH_REACH_MM);
                Some(Equip {
                    storey: storey_key(&e.common.xdata),
                    centre: Vec2::new(i.insert.x, i.insert.y),
                    rotation: i.rotation,
                    half_length: p.units.to_units(p.length_mm) * i.scale.x.abs() / 2.0 + reach,
                    half_width: p.units.to_units(p.width_mm) * i.scale.y.abs() / 2.0 + reach,
                    chiller: false,
                    loads: Vec::new(),
                    part: Some((e.handle, p)),
                    unit: None,
                })
            })
            .collect()
    }

    /// The equipment and air handling units of model space with their footprints and powers.
    pub(super) fn equipment_footprints(&self) -> Vec<Equip> {
        let mut out = Vec::new();
        for e in self.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            let centre = Vec2::new(i.insert.x, i.insert.y);
            if let Some(p) = equipment_of(e) {
                out.push(Equip {
                    storey: storey_key(&e.common.xdata),
                    centre,
                    rotation: i.rotation,
                    half_length: p.units.to_units(p.length_mm) * i.scale.x.abs() / 2.0,
                    half_width: p.units.to_units(p.width_mm) * i.scale.y.abs() / 2.0,
                    chiller: p.kind.is_water_outdoor(),
                    loads: p.water_loads(),
                    part: None,
                    unit: Some(p),
                });
            } else if let Some(a) = ahu_of(e) {
                let loads = [PipeService::ChilledWater, PipeService::HotWater, PipeService::ChangeOver]
                    .into_iter()
                    .filter_map(|s| a.coils.power(s).map(|kw| (s, kw)))
                    .collect();
                out.push(Equip {
                    storey: storey_key(&e.common.xdata),
                    centre,
                    rotation: i.rotation,
                    half_length: a.units.to_units(a.width_mm) * i.scale.x.abs() / 2.0,
                    half_width: a.units.to_units(a.depth_mm) * i.scale.y.abs() / 2.0,
                    chiller: false,
                    loads,
                    part: None,
                    unit: None,
                });
            }
        }
        out
    }
}

impl crate::Drawing {
    /// Sizes the lines of the pipe risers for what they carry at this level: what the line carries to the other floors, as typed, and
    /// the load of the networks of this floor that start in its shaft. A size typed is checked, not changed.
    fn size_riser_lines(
        &mut self,
        runs: &[Run],
        reports: &[PipeNetworkReport],
        risers: &[RiserShaft],
        sizing: &PipeSizingParams,
        kept: &[Handle],
    ) -> Result<Vec<String>> {
        let mut warnings = Vec::new();
        for shaft in risers.iter().filter(|r| kept.contains(&r.0)) {
            let (h, riser, outline, _) = shaft;
            let mut next = riser.clone();
            let margin = riser.units.to_units(MEET_MM);
            for line in &mut next.lines {
                let here: Vec<&PipeNetworkReport> =
                    reports.iter().filter(|r| r.service == line.service && (!line.service.has_legs() || r.leg == line.leg)).collect();
                // The networks that start in the shaft, and what goes on to other storeys of those that go through it.
                let typed = |x: &PipeResult| x.plumbing.map_or(0.0, |p| p.typed_lph);
                // Each with what of it runs at any time (typed on the runs), l/h.
                let load_here = |r: &&PipeNetworkReport| -> Option<(f64, f64)> {
                    let source = runs.iter().find(|x| x.handle == r.source)?;
                    if serves(risers, shaft, source.storey, source.a, margin) {
                        return Some((r.total_load, r.runs.first().map_or(0.0, typed)));
                    }
                    let in_it: Vec<(u64, f64, f64)> = r
                        .runs
                        .iter()
                        .filter_map(|x| Some((runs.iter().find(|y| y.handle == x.handle)?, x.load, typed(x))))
                        .filter(|(y, ..)| in_shaft(outline, y.a, margin) || in_shaft(outline, y.b, margin))
                        .map(|(y, load, typed)| (y.storey, load, typed))
                        .collect();
                    // The run that comes to the shaft carries the most.
                    let from = in_it.iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
                    let on = in_it.iter().filter(|x| x.0 != from).fold((0.0, 0.0), |t, x| (t.0 + x.1, t.1 + x.2));
                    Some(on).filter(|v| v.0 > 0.0)
                };
                let loads: Vec<(f64, f64)> = here.iter().filter_map(load_here).collect();
                let from_floor: f64 = loads.iter().map(|l| l.0).sum();
                let glycol = here.iter().filter(|r| load_here(r).is_some()).find_map(|r| r.glycol);
                let mut carried = line.incoming.unwrap_or(0.0) + from_floor;
                if matches!(line.service, PipeService::WasteWater | PipeService::SoilWater) {
                    // Probable flows add up as the fixtures behind them do: by their squares; what runs at any time adds up whole.
                    let always: f64 = loads.iter().map(|l| l.1).sum();
                    let probable = loads.iter().map(|l| (l.0 - l.1).max(0.0)).chain(line.incoming);
                    carried = always + probable.map(|q| q * q).sum::<f64>().sqrt();
                }
                if let Some(stack) = plumbing::Stack::of(line, carried, sizing)? {
                    warnings.extend(stack.warning(&riser.name, line.dn_mm));
                    (line.dn_mm, line.load, line.flow_m3h, line.velocity) = (stack.dn_mm, Some(carried), Some(carried / 1000.0), None);
                    continue;
                }
                match size_line(line, carried, glycol, sizing)? {
                    Some((flow, size)) => {
                        if !line.imposed {
                            line.dn_mm = size.dn_mm;
                        }
                        (line.load, line.flow_m3h, line.velocity) = (Some(carried), Some(flow), Some(size.velocity_ms));
                    }
                    None => (line.load, line.flow_m3h, line.velocity) = (None, None, None),
                }
            }
            if next != *riser {
                self.regenerate_pipe_riser(*h, &next)?;
            }
        }
        Ok(warnings)
    }
}

/// The flow and the size of a riser line that carries `load` (kW; l/h for a drain); none for refrigerant and for a line that carries nothing.
fn size_line(
    line: &super::RiserLine,
    load: f64,
    glycol: Option<Glycol>,
    sizing: &PipeSizingParams,
) -> Result<Option<(f64, cadcraft_hvac::PipeSizing)>> {
    // A gas is sized for what it loses up to its last end, which one floor does not know.
    if load <= 0.0 || line.service.is_refrigerant() || line.service.is_gas() {
        return Ok(None);
    }
    if line.service.is_plumbing() && line.service != PipeService::RainWater {
        return plumbing::size_supply_line(line, load, sizing);
    }
    let water_of = |temperature| Water { temperature, glycol };
    let water = match line.service {
        PipeService::ChilledWater => Some((water_of(WaterTemperature::Cold), sizing.delta_t_chilled)),
        PipeService::HotWater => Some((water_of(WaterTemperature::Hot), sizing.delta_t_hot)),
        PipeService::ChangeOver => Some((water_of(WaterTemperature::Mixed), sizing.delta_t_change_over)),
        _ => None,
    };
    match water {
        Some((temp, dt)) => {
            let flow = temp.flow_m3h(load, dt).map_err(|e| invalid(e.to_string()))?;
            let size =
                if line.imposed { check_water_pipe(flow, line.dn_mm, temp, &sizing.criteria) } else { size_water_pipe(flow, temp, &sizing.criteria) }
                    .map_err(|e| invalid(e.to_string()))?;
            Ok(Some((flow, size)))
        }
        None => {
            let slope = sizing.drain_slope_percent;
            let size = if line.imposed { check_condensate_drain(line.dn_mm, slope).map(|x| x.0) } else { size_condensate_drain(load, slope) };
            Ok(Some((load / 1000.0, size.map_err(|e| invalid(e.to_string()))?)))
        }
    }
}
