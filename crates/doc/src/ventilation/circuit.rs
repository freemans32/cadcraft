//! The water circuits: a supply network and its return read together, for what the circulator has to overcome and the water there is.
//!
//! Each device is followed both ways, so a circuit laid with a reversed return is judged on its real loop and not on its two worst ends.

use cadcraft_geom::Vec2;
use cadcraft_hvac::Glycol;

use super::pipe_network::MEET_MM;
use super::{PartKind, PartParams, PipeLeg, PipeNetworkReport, PipeResult, PipeService, PipeSizingParams, part_of, same_network};
use crate::{Handle, Result};

/// A circulator of a circuit: what it is given for, and the flow the circuit asks of it.
#[derive(Clone, Debug, PartialEq)]
pub struct CircuitPump {
    pub handle: Handle,
    pub name: String,
    pub needs_m3h: f64,
    pub flow_m3h: Option<f64>,
    pub head_kpa: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaterCircuit {
    pub service: PipeService,
    pub network: String,
    pub glycol: Option<Glycol>,
    pub load_kw: f64,
    pub flow_m3h: f64,
    /// The loop that loses the most, kPa: supply, devices and return; and the supply run that ends at its device.
    pub loss_kpa: f64,
    pub supply_kpa: f64,
    pub return_kpa: f64,
    pub device_kpa: f64,
    pub worst: Handle,
    /// The return was not drawn: it is counted as losing what the supply does and holding as much.
    pub return_supposed: bool,
    /// The devices whose return end was not found: the worst way back is counted for them.
    pub unmatched: Vec<Handle>,
    /// The supply runs at the end of which nobody gave the loss of the device, and whether that of the generator is missing.
    pub no_device_loss: Vec<Handle>,
    pub no_source_loss: bool,
    pub pumps: Vec<CircuitPump>,
    /// The water in the pipes, l.
    pub water_l: f64,
    /// The expansion vessel drawn on the circuit, and its volume.
    pub vessel: Option<(Handle, Option<f64>)>,
}

/// The two ways of the water to a device and back.
struct Loop {
    supply: f64,
    back: f64,
    device: f64,
    at: Handle,
}

fn water_in(runs: &[PipeResult]) -> f64 {
    runs.iter().map(|r| std::f64::consts::FRAC_PI_4 * (r.inner_mm / 1000.0).powi(2) * r.length_m * 1000.0).sum()
}

/// What a device loses, typed on its supply pipe, on its return one, or on both: counted once.
fn once(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

impl crate::Drawing {
    /// The water circuits of model space, sized as [`Self::size_pipes`] would, the drawing left as it is.
    pub fn water_circuits(&self, sizing: &PipeSizingParams) -> Result<Vec<WaterCircuit>> {
        let (reports, _) = self.pipe_networks(sizing)?;
        let of_leg = |leg: PipeLeg| reports.iter().filter(move |r| r.service.has_legs() && r.leg == leg);
        let mut returns: Vec<&PipeNetworkReport> = of_leg(PipeLeg::Return).collect();
        let parts: Vec<(Handle, PartParams)> = self.model.iter().filter_map(|e| part_of(e).map(|p| (e.handle, p))).collect();
        let start = |r: &PipeNetworkReport| self.pipe_ends(r.source).map(|(_, a, _)| a);
        let on = |r: &PipeNetworkReport| self.entity(r.source).map(|e| crate::storey_key(&e.common.xdata));
        let name_of = |r: &PipeNetworkReport| self.pipe_ends(r.source).map(|(p, ..)| p.network).unwrap_or_default();
        let mut out = Vec::new();
        for supply in of_leg(PipeLeg::Supply) {
            let name = name_of(supply);
            // Its return: same service and name, on its storey if it can be, the nearest one at the source.
            let nearest = returns
                .iter()
                .enumerate()
                .filter(|(_, r)| r.service == supply.service && (same_network(&name_of(r), &name) || (name.is_empty() && name_of(r).is_empty())))
                .filter_map(|(i, r)| Some((i, on(r) != on(supply), start(r)?.dist(start(supply)?))))
                .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
            let back = nearest.map(|(i, ..)| returns.remove(i));
            out.push(self.circuit(supply, back, name, &parts));
        }
        // The only circuit and the only vessel of a drawing go together without a name to say so.
        let vessels: Vec<_> = parts.iter().filter(|(_, p)| p.kind == PartKind::ExpansionVessel).collect();
        if let ([only], [(h, vessel)]) = (out.as_mut_slice(), vessels.as_slice())
            && (vessel.network.trim().is_empty() || same_network(&vessel.network, &only.network))
        {
            only.vessel = Some((*h, vessel.volume_l));
        }
        Ok(out)
    }

    fn circuit(&self, supply: &PipeNetworkReport, back: Option<&PipeNetworkReport>, network: String, parts: &[(Handle, PartParams)]) -> WaterCircuit {
        let equipment = self.equipment_footprints();
        let typed = |h: Handle| self.pipe_ends(h).and_then(|(p, ..)| p.device_loss_kpa);
        let storey = |h: Handle| self.entity(h).map_or(0, |e| crate::storey_key(&e.common.xdata));
        let at_device = |p: Vec2, run: Handle| {
            let margin = self.pipe_ends(supply.source).map_or(MEET_MM, |(q, ..)| q.units.to_units(MEET_MM));
            equipment.iter().position(|q| !crate::storeys_apart(q.storey, storey(run)) && q.holds(p, margin))
        };
        // A leg of one pipe has its generator and its device on it: what is typed there is the device's, and one loss typed is one loss.
        let one_pipe = |n: &PipeNetworkReport| n.runs.iter().any(|r| r.handle == n.source && r.end.is_some());
        let of_source = |n: &PipeNetworkReport| typed(n.source).filter(|_| !one_pipe(n));
        let source = once(of_source(supply), back.and_then(of_source));
        let single = one_pipe(supply) && back.is_none_or(one_pipe);
        let ends_back: Vec<&PipeResult> = back.map(|b| b.runs.iter().filter(|r| r.end.is_some()).collect()).unwrap_or_default();
        let (mut unmatched, mut no_device_loss) = (Vec::new(), Vec::new());
        let mut worst: Option<Loop> = None;
        for r in &supply.runs {
            let Some(end) = r.end else { continue };
            let there = r.path_loss_kpa;
            let same = at_device(end, r.handle).and_then(|q| ends_back.iter().find(|b| b.end.is_some_and(|e| at_device(e, b.handle) == Some(q))));
            let way_back = match (back, same) {
                (None, _) => there,
                (Some(_), Some(e)) => e.path_loss_kpa,
                (Some(b), None) => {
                    unmatched.push(r.handle);
                    b.total_loss_kpa
                }
            };
            // What was typed on the pipes, else what the fan coil at the end says it loses.
            let own = || at_device(end, r.handle).and_then(|q| equipment.get(q)?.unit.as_ref()?.water?.loss(supply.service));
            // (The only end of each leg is the same device, wherever it is.)
            let only = || ends_back.first().filter(|_| ends_back.len() == 1 && supply.runs.iter().filter(|r| r.end.is_some()).count() == 1);
            let device = once(typed(r.handle), same.or_else(only).and_then(|e| typed(e.handle))).or_else(own);
            if device.is_none() {
                no_device_loss.push(r.handle);
            }
            let one = Loop { supply: there, back: way_back, device: device.unwrap_or(0.0) + source.unwrap_or(0.0), at: r.handle };
            if worst.as_ref().is_none_or(|w| w.supply + w.back + w.device < one.supply + one.back + one.device) {
                worst = Some(one);
            }
        }
        let worst = worst.unwrap_or(Loop { supply: supply.total_loss_kpa, back: 0.0, device: 0.0, at: supply.critical });
        let flow_m3h = supply.runs.iter().find(|r| r.handle == supply.source).map_or(0.0, |r| r.flow_m3h);
        let on_way = |h: Handle| {
            let runs = supply.runs.iter().chain(back.into_iter().flat_map(|b| &b.runs));
            runs.filter(|r| r.parts.iter().any(|x| x.0 == h)).map(|r| r.flow_m3h).reduce(f64::max)
        };
        let named = |p: &PartParams| !network.is_empty() && same_network(&p.network, &network);
        let pumps = parts
            .iter()
            .filter(|(_, p)| matches!(p.kind, PartKind::Pump | PartKind::DoublePump))
            .filter_map(|(h, p)| {
                let needs_m3h = on_way(*h).or_else(|| named(p).then_some(flow_m3h))?;
                Some(CircuitPump { handle: *h, name: p.name.clone(), needs_m3h, flow_m3h: p.flow_m3h, head_kpa: p.head_kpa })
            })
            .collect();
        let there_l = water_in(&supply.runs);
        WaterCircuit {
            service: supply.service,
            glycol: supply.glycol,
            load_kw: supply.total_load,
            flow_m3h,
            loss_kpa: worst.supply + worst.back + worst.device,
            supply_kpa: worst.supply,
            return_kpa: worst.back,
            device_kpa: worst.device,
            worst: worst.at,
            return_supposed: back.is_none(),
            unmatched,
            no_device_loss,
            no_source_loss: source.is_none() && !(single && once(typed(supply.source), back.and_then(|b| typed(b.source))).is_some()),
            pumps,
            water_l: there_l + back.map_or(there_l, |b| water_in(&b.runs)),
            vessel: parts.iter().find(|(_, p)| p.kind == PartKind::ExpansionVessel && named(p)).map(|(h, p)| (*h, p.volume_l)),
            network,
        }
    }
}
