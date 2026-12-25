//! The networks of natural gas, propane and compressed air: sized so that no end loses more than what is allowed from the source, pipes, fittings and
//! valves together.

use cadcraft_hvac::{GasLimits, GasLine};

use super::{Equip, Handle, Node, PipeNetworkReport, PipeParams, PipeService, PipeSizingParams, RiserShaft, Run, size_tree};
use crate::Result;

/// How much the loss allowed a metre is lowered while the fittings bring the total over the limit, and how many times at most.
const TIGHTER: f64 = 0.85;
const TRIES: usize = 24;

/// The gas of a service, when it is one.
pub(super) fn line(service: PipeService, limits: &GasLimits) -> Option<GasLine> {
    match service {
        PipeService::NaturalGas => Some(limits.natural()),
        PipeService::Propane => Some(limits.propane()),
        PipeService::CompressedAir => Some(limits.compressed_air()),
        _ => None,
    }
}

/// The length from the source to the end of the farthest run, m.
fn longest_m(runs: &[Run], nodes: &[Node]) -> f64 {
    let mut to_end: Vec<f64> = Vec::with_capacity(nodes.len());
    for n in nodes {
        let before = n.parent.and_then(|p| to_end.get(p)).copied().unwrap_or(0.0);
        to_end.push(before + runs.get(n.run).map_or(0.0, |r| r.params.length_m()));
    }
    to_end.into_iter().fold(0.0, f64::max)
}

pub(super) fn size(
    runs: &[Run],
    nodes: &[Node],
    equipment: &[Equip],
    bridges: &[Equip],
    risers: &[RiserShaft],
    sizing: &PipeSizingParams,
) -> Result<(PipeNetworkReport, Vec<(Handle, PipeParams)>)> {
    let service = nodes.first().and_then(|n| runs.get(n.run)).map_or(PipeService::NaturalGas, |r| r.params.service);
    let limit_kpa = line(service, &sizing.gas).map_or(f64::INFINITY, |g| g.max_loss_pa / 1000.0);
    // The loss allowed, spread evenly along the longest way; then less while the fittings take their share.
    let mut tried = *sizing;
    tried.criteria.max_gradient_pa_m = limit_kpa * 1000.0 / longest_m(runs, nodes).max(0.1);
    let mut found = size_tree(runs, nodes, equipment, bridges, risers, &tried)?;
    for _ in 0..TRIES {
        if found.0.total_loss_kpa <= limit_kpa {
            break;
        }
        tried.criteria.max_gradient_pa_m *= TIGHTER;
        found = size_tree(runs, nodes, equipment, bridges, risers, &tried)?;
    }
    let report = &mut found.0;
    if report.total_loss_kpa > limit_kpa {
        report.warnings.push(format!(
            "the {} network loses {:.2} mbar up to its last end, more than the {:.2} mbar allowed",
            service.tag_code(),
            report.total_loss_kpa * 10.0,
            limit_kpa * 10.0
        ));
    }
    Ok(found)
}
