//! The accessories that hold the flow of a branch: the variable air volume box, which moves between two flows, and the constant flow module, which keeps
//! one. The branch they are on is sized for the flow they let through; what they are not told is said.

use super::network::DuctNetwork;
use super::{AccessoryKind, AccessoryParams, accessory_of};
use crate::Handle;

/// How far the terminals may be from the flow of the module before them, as a share of it.
const FLOW_TOLERANCE: f64 = 0.05;

impl AccessoryKind {
    /// Whether it holds the flow of its branch.
    pub fn sets_flow(self) -> bool {
        matches!(self, AccessoryKind::VavBox | AccessoryKind::ConstantFlow)
    }

    /// Whether it can throttle a branch to balance it.
    pub fn balances(self) -> bool {
        matches!(self, AccessoryKind::Damper | AccessoryKind::MotorDamper)
    }
}

impl AccessoryParams {
    /// The flow its branch is sized for, m³/h: the set flow of a module, the largest of a box.
    pub fn branch_flow(&self) -> Option<f64> {
        self.max_flow_m3h.filter(|_| self.kind.sets_flow())
    }

    /// The flows as they are written: "100-800 m³/h", "90 m³/h"; empty when none was given.
    pub fn flow_text(&self) -> String {
        match (self.kind, self.min_flow_m3h, self.max_flow_m3h) {
            (AccessoryKind::VavBox, Some(a), Some(b)) => format!("{a:.0}-{b:.0} m³/h"),
            (AccessoryKind::VavBox | AccessoryKind::ConstantFlow, _, Some(b)) => format!("{b:.0} m³/h"),
            _ => String::new(),
        }
    }
}

impl DuctNetwork {
    /// The flow the terminals below run `at` add up to, m³/h, its own included.
    fn terminals_below(&self, at: usize) -> f64 {
        let segments = &self.network.segments;
        let below = |mut i: usize| {
            // Each step goes up one run: as many steps as there are runs at most.
            for _ in 0..segments.len() {
                if i == at {
                    return true;
                }
                match segments.get(i).and_then(|s| s.parent) {
                    Some(p) => i = p,
                    None => return false,
                }
            }
            false
        };
        segments.iter().enumerate().filter(|(i, _)| below(*i)).filter_map(|(_, s)| s.terminal).map(|t| t.flow_m3h).sum()
    }

    /// What the flow modules and boxes of the network lack, or do not agree with.
    pub fn regulator_warnings(&self, d: &crate::Drawing) -> Vec<String> {
        let mut out = Vec::new();
        let read = |h: Handle| d.entity(h).and_then(|e| accessory_of(e));
        for (h, at) in &self.regulators {
            let Some(a) = read(*h) else { continue };
            let what = format!("{} {}", a.kind.code(), a.size_text());
            match (a.branch_flow(), self.terminals_below(*at)) {
                (None, _) => out.push(format!("{what}: no flow is set on it, its branch keeps that of its terminals")),
                (Some(q), t) if a.kind == AccessoryKind::VavBox && t > q * (1.0 + FLOW_TOLERANCE) => {
                    out.push(format!("{what}: its largest flow is {q:.0} m³/h, the terminals after it ask for {t:.0}"));
                }
                (Some(q), t) if a.kind == AccessoryKind::ConstantFlow && (t - q).abs() > q * FLOW_TOLERANCE => {
                    out.push(format!("{what}: it keeps {q:.0} m³/h, the terminals after it add up to {t:.0}"));
                }
                _ => {}
            }
            if let (None, None, super::Loss::Pascals(pa)) = (a.pressure_drop_pa, a.zeta, a.loss()) {
                out.push(format!("{what}: {pa:.0} Pa are counted for it, a supposed value: type the one of its data sheet"));
            }
        }
        out
    }
}
