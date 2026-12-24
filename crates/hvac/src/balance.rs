//! The balancing of a sized network: what each branch that has pressure to spare must absorb, so that every terminal gets its flow and not
//! more. Branch by branch, the largest share as near the unit as it can be: on each way to a terminal the losses and what is absorbed add
//! up to what the unit supplies.

use crate::network::depths;
use crate::{Network, NetworkReport, Result, SegmentResult};

/// The balancing of a network.
#[derive(Clone, Debug, PartialEq)]
pub struct Balancing {
    /// The pressure lost from the unit to each segment's terminal, that included; none for a segment without one. The terminals passed on
    /// the way do not count: their air leaves before.
    pub to_terminal_pa: Vec<Option<f64>>,
    /// What is to be absorbed at the start of each segment, Pa: 0 on the least favoured way.
    pub at_start_pa: Vec<f64>,
    /// What is to be absorbed at each segment's own terminal, when the segment runs on past it.
    pub at_terminal_pa: Vec<f64>,
}

/// The pressure lost from the unit to the terminal of each segment that has one, Pa.
pub(crate) fn to_terminals(net: &Network, results: &[SegmentResult], order: &[usize]) -> Vec<Option<f64>> {
    let mut passed = vec![0.0; net.segments.len()];
    let mut out = vec![None; net.segments.len()];
    for &i in order {
        let (Some(s), Some(r)) = (net.segments.get(i), results.get(i)) else { continue };
        let before = s.parent.and_then(|p| passed.get(p)).copied().unwrap_or(0.0);
        if let Some(p) = passed.get_mut(i) {
            *p = before + r.total_pa - r.terminal_pa;
        }
        if let (Some(o), true) = (out.get_mut(i), s.terminal.is_some()) {
            *o = Some(before + r.total_pa);
        }
    }
    out
}

/// The segments of `net`, those nearer the unit first.
pub(crate) fn from_the_unit(net: &Network) -> Result<Vec<usize>> {
    let depth = depths(net)?;
    let mut order: Vec<usize> = (0..net.segments.len()).collect();
    order.sort_by_key(|i| depth.get(*i).copied().unwrap_or(0));
    Ok(order)
}

/// What the branches of `net`, sized as `report` says, must absorb.
pub fn balance(net: &Network, report: &NetworkReport) -> Result<Balancing> {
    let order = from_the_unit(net)?;
    let to_terminal_pa = to_terminals(net, &report.segments, &order);
    // The worst terminal from each segment on.
    let mut worst: Vec<Option<f64>> = to_terminal_pa.clone();
    for &i in order.iter().rev() {
        let (Some(w), Some(p)) = (worst.get(i).copied().flatten(), net.segments.get(i).and_then(|s| s.parent)) else { continue };
        if let Some(at) = worst.get_mut(p) {
            *at = Some(at.map_or(w, |v| v.max(w)));
        }
    }
    let spare = |have: Option<f64>, need: Option<f64>| need.zip(have).map_or(0.0, |(n, h)| (n - h).max(0.0));
    let at_start_pa = net
        .segments
        .iter()
        .zip(&worst)
        .map(|(s, w)| spare(*w, s.parent.map_or(Some(report.required_pressure_pa), |p| worst.get(p).copied().flatten())))
        .collect();
    let at_terminal_pa = to_terminal_pa.iter().zip(&worst).map(|(t, w)| spare(*t, *w)).collect();
    Ok(Balancing { to_terminal_pa, at_start_pa, at_terminal_pa })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DesignCriteria, Fitting, Segment, Terminal, size_network};

    fn seg(parent: Option<usize>, length_m: f64, flow_m3h: Option<f64>) -> Segment {
        Segment { parent, length_m, fittings: vec![Fitting::Elbow90], terminal: flow_m3h.map(|flow_m3h| Terminal { flow_m3h, pressure_drop_pa: 20.0 }), ..Default::default() }
    }

    /// A main run with a terminal part-way, a short branch and a long one with two terminals.
    #[test]
    fn once_balanced_every_way_takes_what_the_unit_supplies() {
        let net = Network {
            segments: vec![
                seg(None, 5.0, None),
                seg(Some(0), 8.0, Some(100.0)),
                seg(Some(0), 2.0, Some(300.0)),
                seg(Some(1), 12.0, None),
                seg(Some(3), 1.0, Some(200.0)),
                seg(Some(3), 9.0, Some(200.0)),
                // A second run on the unit, short.
                seg(None, 1.0, Some(150.0)),
            ],
        };
        let report = size_network(&net, &DesignCriteria::default()).unwrap();
        let b = balance(&net, &report).unwrap();
        for (i, s) in net.segments.iter().enumerate() {
            let Some(lost) = b.to_terminal_pa[i] else {
                assert!(s.terminal.is_none());
                continue;
            };
            let (mut absorbed, mut at) = (b.at_terminal_pa[i], Some(i));
            while let Some(k) = at {
                absorbed += b.at_start_pa[k];
                at = net.segments[k].parent;
            }
            assert!((lost + absorbed - report.required_pressure_pa).abs() < 1e-6, "terminal of segment {i}: {lost} + {absorbed}");
        }
        assert!(report.critical_path.iter().all(|i| b.at_start_pa[*i] < 1e-9));
        assert!(b.at_start_pa[2] > 0.0 && b.at_start_pa[4] > 0.0 && b.at_start_pa[6] > 0.0 && b.at_terminal_pa[1] > 0.0);
    }
}
