//! The sizing of the plumbing networks: the fixtures each run serves, the flow they ask for together, and the tube for it.

use cadcraft_geom::Vec2;
use cadcraft_hvac::{
    DrainPart, MAX_BRANCH_M, PipeSizing, SMALL_GROUP, SUPPLY_VELOCITY_MS, Water, WaterTemperature, check_drain, check_supply, simultaneity,
    size_drain, size_supply, waste_flow_ls,
};

use super::{
    MEET_MM, Node, PathFitting, PipeNetworkReport, PipeResult, PipeSizingParams, RiserShaft, Run, entered_through, group, off_axis, riser_incoming,
};
use crate::ventilation::{PipeParams, PipeService, RiserLine, SanitaryKind, SanitaryParams, invalid, sanitary_of};
use crate::{Drawing, EntityKind, Handle, Result};

/// How far from a fixture a supply may end and still feed it, mm: at the wall behind it.
const SUPPLY_REACH_MM: f64 = 50.0;
/// Beyond this many fixtures a stack is DN 100 at the least; and the mean unit of a fixture, to count the ones of the other floors.
const STACK_FIXTURES: f64 = 11.0;
const MEAN_UNIT_LS: f64 = 0.5;

/// The fixtures a run serves and what they ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlumbingLoad {
    pub fixtures: usize,
    /// The sum of their base flows (supply) or of their discharge units (drain), l/s, and the largest of them.
    pub base_ls: f64,
    pub largest_ls: f64,
    /// Flows typed at the ends of the runs, which run at any time, l/h.
    pub typed_lph: f64,
}

/// A fixture and where it is on the pipes of each service it has.
pub(super) struct Fixture {
    params: SanitaryParams,
    /// By run: how far the fixture is from it, and whether it hangs on the end entered last (`Some(true)` for `b`) or anywhere along it.
    on: Vec<(usize, f64, Option<bool>)>,
}

/// The discharge unit of a fixture, l/s (NF DTU 60.11 P2, table 1).
fn discharge_ls(kind: SanitaryKind) -> f64 {
    match kind {
        SanitaryKind::WcWallHung | SanitaryKind::WcFloor | SanitaryKind::WcAccessible => 2.0,
        SanitaryKind::SlopSink => 0.8,
        SanitaryKind::DoubleBasin | SanitaryKind::BasinCollective | SanitaryKind::FloorDrain => 0.6,
        SanitaryKind::Washbasin | SanitaryKind::HandBasin | SanitaryKind::Bidet | SanitaryKind::BasinAccessible | SanitaryKind::WaterFountain => 0.3,
        SanitaryKind::Shower | SanitaryKind::ShowerAccessible => 0.4,
        SanitaryKind::Tap | SanitaryKind::WaterHeater => 0.0,
        SanitaryKind::Urinal
        | SanitaryKind::SinkSingle
        | SanitaryKind::SinkDouble
        | SanitaryKind::Bath
        | SanitaryKind::WashingMachine
        | SanitaryKind::Dishwasher => 0.5,
    }
}

fn unit_of(f: &SanitaryParams, service: PipeService) -> Option<f64> {
    match service {
        PipeService::ColdWater => f.cold_ls.filter(|q| *q > 0.0),
        PipeService::DomesticHotWater => f.hot_ls.filter(|q| *q > 0.0),
        s => (f.drain == Some(s)).then(|| discharge_ls(f.kind)),
    }
}

impl Drawing {
    /// The fixtures of model space with the plumbing runs each is on.
    pub(super) fn fixtures_on_pipes(&self, runs: &[Run]) -> Vec<Fixture> {
        if !runs.iter().any(|r| r.params.service.is_plumbing()) {
            return Vec::new();
        }
        self.model
            .iter()
            .filter_map(|e| {
                let params = sanitary_of(e)?;
                let EntityKind::Insert(i) = &e.kind else { return None };
                let storey = crate::storey_key(&e.common.xdata);
                let outlet = self.sanitary_outlet(e.handle).map(|(_, at)| at);
                let (sin, cos) = i.rotation.sin_cos();
                let (hw, depth) = (params.units.to_units(params.width_mm) / 2.0, params.units.to_units(params.depth_mm));
                let reach = params.units.to_units(SUPPLY_REACH_MM);
                // How far a point is from the middle of the fixture, when it is on it.
                let on_it = |p: Vec2| {
                    let (dx, dy) = (p.x - i.insert.x, p.y - i.insert.y);
                    let (x, y) = ((dx * cos + dy * sin) / i.scale.x, (dy * cos - dx * sin) / i.scale.y);
                    (x.abs() <= hw + reach && (-depth - reach..=reach).contains(&y)).then(|| x.hypot(y + depth / 2.0))
                };
                let on = runs
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.storey == storey && unit_of(&params, r.params.service).is_some())
                    .flat_map(|(k, r)| {
                        let tol = r.params.units.to_units(MEET_MM.max(0.75 * r.params.plan_width_mm()));
                        let along =
                            r.params.service.is_gravity_drain().then(|| outlet.and_then(|o| off_axis(o, r.a, r.b)).filter(|d| *d <= tol)).flatten();
                        let supply = !r.params.service.is_gravity_drain();
                        let end = |p: Vec2| if supply { on_it(p) } else { outlet.map(|o| o.dist(p)).filter(|d| *d <= tol) };
                        [along.map(|d| (k, d, None)), end(r.a).map(|d| (k, d, Some(false))), end(r.b).map(|d| (k, d, Some(true)))]
                    })
                    .flatten()
                    .collect();
                Some(Fixture { params, on })
            })
            .collect()
    }
}

/// What each run of the tree serves by itself, before the runs beyond it are added.
fn own_loads(runs: &[Run], nodes: &[Node], fixtures: &[Fixture], risers: &[RiserShaft], service: PipeService) -> Vec<(PlumbingLoad, f64)> {
    let mut out = vec![(PlumbingLoad::default(), 0.0_f64); nodes.len()];
    let of_run: std::collections::HashMap<usize, usize> = nodes.iter().enumerate().map(|(i, n)| (n.run, i)).collect();
    for f in fixtures {
        let Some(unit) = unit_of(&f.params, service) else { continue };
        let nearest =
            f.on.iter()
                .filter_map(|(run, d, end)| {
                    let i = *of_run.get(run)?;
                    end.is_none_or(|b| nodes.get(i).is_some_and(|n| n.at_start == b)).then_some((i, *d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((load, bore)) = nearest.and_then(|(i, _)| out.get_mut(i)) {
            load.fixtures += 1;
            load.base_ls += unit;
            load.largest_ls = load.largest_ls.max(unit);
            *bore = bore.max(f.params.drain_dn_mm);
        }
    }
    for (n, (load, _)) in nodes.iter().zip(&mut out) {
        let Some(r) = runs.get(n.run) else { continue };
        let far = if n.at_start { r.b } else { r.a };
        load.typed_lph = r.params.load_kw.or_else(|| riser_incoming(risers, r, far)).unwrap_or(0.0);
    }
    out
}

/// A run with everything beyond it.
#[derive(Clone, Copy, Default)]
struct Carried {
    load: PlumbingLoad,
    /// The largest pipe beyond it, or outlet on it, mm, and the longest way to a fixture, its own length in, m.
    at_least_mm: f64,
    reach_m: f64,
    /// The largest flow beyond it, l/s.
    beyond_ls: f64,
}

impl Carried {
    fn flow_ls(&self, drain: bool, sizing: &PipeSizingParams) -> f64 {
        let l = &self.load;
        let together =
            if drain { waste_flow_ls(l.base_ls, l.largest_ls, sizing.usage) } else { (l.base_ls * simultaneity(l.fixtures)).max(l.largest_ls) };
        (together + l.typed_lph / 3600.0).max(self.beyond_ls)
    }
}

/// What a run comes to: the size it has and, when its size was given, the one it should have.
fn size_run(p: &PipeParams, c: &Carried, flow_ls: f64, sizing: &PipeSizingParams) -> Result<(PipeSizing, Option<PipeSizing>)> {
    let hvac = |e: cadcraft_hvac::HvacError| invalid(e.to_string());
    let slope = p.slope_pct.filter(|s| *s >= 0.1).unwrap_or(sizing.drain_slope_percent);
    if flow_ls <= 0.0 && c.load.fixtures == 0 {
        // It serves nothing known: its size is left as it is.
        let drain = p.service.is_gravity_drain();
        let has = if drain { check_drain(p.dn_mm, slope) } else { check_supply(0.0, p.dn_mm, temperature(p.service), sizing.tube) };
        return Ok((has.map_err(hvac)?, None));
    }
    if !p.service.is_gravity_drain() {
        let water = temperature(p.service);
        let most = sizing.criteria.max_velocity_ms.unwrap_or(SUPPLY_VELOCITY_MS);
        let right = size_supply(flow_ls, water, sizing.tube, most).map_err(hvac)?;
        let has = if p.imposed { check_supply(flow_ls, p.dn_mm, water, sizing.tube).map_err(hvac)? } else { right };
        return Ok((has, (has.velocity_ms > most + 1e-9).then_some(right)));
    }
    let part = if c.reach_m <= MAX_BRANCH_M { DrainPart::Branch } else { DrainPart::Collector };
    // One fixture alone: its own drain is enough.
    let flow = if c.load.fixtures == 1 && c.load.typed_lph <= 0.0 { 0.0 } else { flow_ls };
    let right = size_drain(flow, part, slope, c.at_least_mm).map_err(hvac)?;
    let has = match right {
        Some(r) if !p.imposed => r,
        _ => check_drain(p.dn_mm, slope).map_err(hvac)?,
    };
    // `None` when even the largest drain is too small: the run keeps its size, and is said to be too small.
    let wanted = right.unwrap_or(PipeSizing { dn_mm: f64::INFINITY, ..has });
    Ok((has, (has.dn_mm < wanted.dn_mm - 1e-6).then_some(wanted)))
}

fn temperature(service: PipeService) -> WaterTemperature {
    if service == PipeService::DomesticHotWater { WaterTemperature::Hot } else { WaterTemperature::Cold }
}

/// Sizes the network of `nodes`, cold or hot domestic water, waste or soil water, for the fixtures its runs end at.
pub(super) fn size(
    runs: &[Run],
    nodes: &[Node],
    fixtures: &[Fixture],
    bridges: &[super::Equip],
    risers: &[RiserShaft],
    sizing: &PipeSizingParams,
) -> Result<(PipeNetworkReport, Vec<(Handle, PipeParams)>)> {
    let Some(root) = nodes.first().and_then(|n| runs.get(n.run)) else { return Err(invalid("A network has a source.")) };
    let (service, leg) = group(&root.params);
    let drain = service.is_gravity_drain();
    let mut warnings = Vec::new();
    let mut carried: Vec<Carried> = own_loads(runs, nodes, fixtures, risers, service)
        .into_iter()
        .map(|(load, bore)| Carried { load, at_least_mm: if drain { bore } else { 0.0 }, ..Carried::default() })
        .collect();
    let mut children = vec![0_usize; nodes.len()];
    let mut sized: Vec<Option<(f64, PipeSizing)>> = vec![None; nodes.len()];
    // From the fixtures to the source: every run is sized once what is beyond it is.
    for i in (0..nodes.len()).rev() {
        let (Some(n), Some(c)) = (nodes.get(i), carried.get_mut(i)) else { continue };
        let Some(r) = runs.get(n.run) else { continue };
        c.reach_m += r.params.length_m();
        let flow = c.flow_ls(drain, sizing);
        let (has, wanted) = size_run(&r.params, c, flow, sizing)?;
        let at = |what: String| format!("the {} run at ({:.0}, {:.0}) {what}", r.params.tag(), r.a.x, r.a.y);
        if flow <= 0.0 && children.get(i) == Some(&0) && c.load.fixtures == 0 {
            warnings.push(at("serves no fixture: end it at one, or type its flow".into()));
        }
        match wanted {
            Some(w) if w.dn_mm.is_finite() && w.dn_mm > has.dn_mm => {
                warnings.push(at(format!("is too small for its {flow:.2} l/s: \u{d8}{:.0} is needed", w.dn_mm)))
            }
            Some(_) => warnings.push(at(format!("is too small for its {flow:.2} l/s, and no larger tube is known"))),
            None => {}
        }
        let done = *c;
        if let Some(s) = sized.get_mut(i) {
            *s = Some((flow, has));
        }
        if let Some((p, up)) = n.parent.and_then(|p| Some((p, carried.get_mut(p)?))) {
            up.load.fixtures += done.load.fixtures;
            up.load.base_ls += done.load.base_ls;
            up.load.largest_ls = up.load.largest_ls.max(done.load.largest_ls);
            up.load.typed_lph += done.load.typed_lph;
            up.reach_m = up.reach_m.max(done.reach_m);
            up.beyond_ls = up.beyond_ls.max(flow);
            if drain {
                up.at_least_mm = up.at_least_mm.max(has.dn_mm);
            }
            if let Some(k) = children.get_mut(p) {
                *k += 1;
            }
        }
    }
    let served = carried.first().map_or(0, |c| c.load.fixtures);
    if !drain && (2..=SMALL_GROUP).contains(&served) {
        warnings.push(format!(
            "{served} fixtures only: the simultaneity formula is published for more than {SMALL_GROUP}, check the sizes near the fixtures"
        ));
    }
    let tree = Tree { runs, nodes, bridges, children: &children, sizing };
    let (results, changed) = tree.losses(&carried, &sized, service);
    let worst = results.iter().max_by(|a, b| a.0.path_loss_kpa.total_cmp(&b.0.path_loss_kpa));
    let (critical, total_loss_kpa, total_fitting_loss_kpa) = worst.map_or((root.handle, 0.0, 0.0), |(r, f)| (r.handle, r.path_loss_kpa, *f));
    let total_load = results.first().map_or(0.0, |(r, _)| r.load);
    let runs = results.into_iter().map(|(r, _)| r).collect();
    Ok((
        PipeNetworkReport {
            service,
            leg,
            source: root.handle,
            total_load,
            total_loss_kpa,
            total_fitting_loss_kpa,
            critical,
            glycol: None,
            runs,
            warnings,
        },
        changed,
    ))
}

struct Tree<'a> {
    runs: &'a [Run],
    nodes: &'a [Node],
    bridges: &'a [super::Equip],
    children: &'a [usize],
    sizing: &'a PipeSizingParams,
}

type Written = Vec<(Handle, PipeParams)>;

impl Tree<'_> {
    /// The runs with what is lost up to each, and what of it the fittings lose; and the runs to write.
    fn losses(&self, carried: &[Carried], sized: &[Option<(f64, PipeSizing)>], service: PipeService) -> (Vec<(PipeResult, f64)>, Written) {
        let drain = service.is_gravity_drain();
        let fluid = Water { temperature: temperature(service), glycol: None }.fluid();
        let mut results: Vec<(PipeResult, f64)> = Vec::with_capacity(self.nodes.len());
        let mut changed = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let (Some(r), Some((flow_ls, size)), Some(c)) = (self.runs.get(n.run), sized.get(i).copied().flatten(), carried.get(i)) else { continue };
            let flow = flow_ls * 3.6;
            let mut p = r.params.clone();
            p.dn_mm = size.dn_mm;
            (p.flow_m3h, p.velocity, p.loss_pa_m) = (Some(flow), Some(size.velocity_ms), (!drain).then_some(size.gradient_pa_m));
            // The water of a supply leaves the source, that of a drain goes to it.
            p.flow_forward = Some(drain != n.at_start);
            let run_loss = size.gradient_pa_m * r.params.length_m() / 1000.0;
            let parts: Vec<(Handle, f64)> = n
                .via
                .iter()
                .filter(|_| !drain)
                .filter_map(|k| self.bridges.get(*k)?.part.as_ref())
                .map(|(h, part)| (*h, part.pressure_loss_kpa(flow, size.velocity_ms, size.gradient_pa_m)))
                .collect();
            let part_loss: f64 = parts.iter().map(|x| x.1).sum();
            let before = n.parent.and_then(|q| Some((self.nodes.get(q)?, &results.get(q)?.0, *self.children.get(q)?)));
            let through = before.filter(|_| !drain).and_then(|(parent, up, siblings)| {
                let siblings = if n.mid { siblings.max(2) } else { siblings };
                let (f, zeta) = entered_through(self.runs, parent, n, siblings, (up.dn_mm, size.dn_mm), &self.sizing.fittings)?;
                let v = if f == PathFitting::Reducer { size.velocity_ms.max(up.velocity_ms) } else { size.velocity_ms };
                Some((f, zeta * fluid.dynamic_pressure(v) / 1000.0))
            });
            let fitting_loss = through.map_or(0.0, |x| x.1);
            // A branch that leaves a run on its way does not go through the rest of it.
            let beyond = |up: &PipeResult| {
                let q = self.nodes.get(n.parent.filter(|_| n.mid)?)?;
                let u = self.runs.get(q.run)?;
                let (from, to) = if q.at_start { (u.a, u.b) } else { (u.b, u.a) };
                let d = to - from;
                let at = if n.at_start { r.a } else { r.b };
                Some(up.run_loss_kpa * (1.0 - ((at - from).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0)))
            };
            let before = n.parent.and_then(|q| results.get(q));
            let (loss, fittings) = before.map_or((0.0, 0.0), |(up, f)| (up.path_loss_kpa - beyond(up).unwrap_or(0.0), *f));
            let result = PipeResult {
                handle: r.handle,
                dn_mm: size.dn_mm,
                load: flow_ls * 3600.0,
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
                end: (self.children.get(i) == Some(&0)).then_some(if n.at_start { r.b } else { r.a }),
                plumbing: Some(c.load),
            };
            results.push((result, fittings + fitting_loss));
            changed.push((r.handle, p));
        }
        (results, changed)
    }
}

/// The flow, m³/h, and the size of a riser line of domestic water that carries `load_lph`; none for the return loop.
pub(super) fn size_supply_line(line: &RiserLine, load_lph: f64, sizing: &PipeSizingParams) -> Result<Option<(f64, PipeSizing)>> {
    if line.service == PipeService::HotWaterLoop {
        return Ok(None);
    }
    let (flow_ls, water) = (load_lph / 3600.0, temperature(line.service));
    let size = if line.imposed {
        check_supply(flow_ls, line.dn_mm, water, sizing.tube)
    } else {
        size_supply(flow_ls, water, sizing.tube, sizing.criteria.max_velocity_ms.unwrap_or(SUPPLY_VELOCITY_MS))
    }
    .map_err(|e| invalid(e.to_string()))?;
    Ok(Some((flow_ls * 3.6, size)))
}

/// A waste or soil water stack; it goes on up to the open air in its own diameter, which airs it.
pub(super) struct Stack {
    pub(super) dn_mm: f64,
    flow_ls: f64,
    /// The size it should have; `None` when no stack takes its flow.
    right_mm: Option<f64>,
}

impl Stack {
    /// The stack of a riser line that carries `load_lph`; none for a line of another kind, or that carries nothing.
    pub(super) fn of(line: &RiserLine, load_lph: f64, sizing: &PipeSizingParams) -> Result<Option<Stack>> {
        if load_lph <= 0.0 || !matches!(line.service, PipeService::WasteWater | PipeService::SoilWater) {
            return Ok(None);
        }
        let flow_ls = load_lph / 3600.0;
        // The other floors are known by their flow alone: the fixtures that make such a flow.
        let fixtures = (flow_ls / sizing.usage.k()).powi(2) / MEAN_UNIT_LS;
        let at_least = if line.service == PipeService::SoilWater { 100.0 } else { 0.0 };
        let right = size_drain(flow_ls, DrainPart::Stack { many: fixtures > STACK_FIXTURES }, 100.0, at_least).map_err(|e| invalid(e.to_string()))?;
        let right_mm = right.map(|s| s.dn_mm);
        Ok(Some(Stack { dn_mm: right_mm.filter(|_| !line.imposed).unwrap_or(line.dn_mm), flow_ls, right_mm }))
    }

    pub(super) fn warning(&self, riser: &str, dn_mm: f64) -> Option<String> {
        let what = format!("the stack \u{d8}{dn_mm:.0} of the riser {riser} is too small for its {:.2} l/s", self.flow_ls);
        match self.right_mm {
            None => Some(format!("{what}, and no larger one is known")),
            Some(mm) if mm > self.dn_mm + 1e-6 => Some(format!("{what}: \u{d8}{mm:.0} is needed")),
            Some(_) => None,
        }
    }
}
