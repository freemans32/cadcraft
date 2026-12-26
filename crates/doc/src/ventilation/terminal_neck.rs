//! The duct connection of the air terminals placed: what may be asked of it, and the duct that ends on it when their diameters differ.

use cadcraft_geom::Vec2;

use super::{TerminalKind, TerminalModel, TerminalParams, invalid};
use crate::{EntityKind, Handle, Result};

/// The usual round connections, mm.
pub const USUAL_NECKS_MM: [f64; 8] = [100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 355.0, 400.0];
/// How far from the face of a terminal a duct that ends on it may stop, mm.
const REACH_MM: f64 = 10.0;
/// Diameters nearer than this are the same, mm.
const SAME_MM: f64 = 1.0;

/// A round duct whose end is on a terminal of another diameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeckMismatch {
    pub duct: Handle,
    pub terminal: Handle,
    pub duct_mm: f64,
    pub neck_mm: f64,
    pub flexible: bool,
}

impl TerminalModel {
    /// The model with a connection of `neck_mm`: no wider than its face, but for the grilles and slot diffusers, whose plenum box may be higher.
    pub fn with_neck(self, neck_mm: f64) -> Result<TerminalModel> {
        let face = self.width_mm.min(self.depth_mm);
        if !matches!(self.kind, TerminalKind::Rectangular | TerminalKind::Linear) && neck_mm > face {
            return Err(invalid(format!("A connection of {neck_mm} mm is wider than the face of this terminal, {face} mm.")));
        }
        let m = TerminalModel { neck_mm, ..self };
        m.validate()?;
        Ok(m)
    }
}

impl crate::Drawing {
    /// The name `t` is counted under: its model's, with its connection when that is not the model's.
    pub fn terminal_label(&self, t: &TerminalParams) -> String {
        let name = &t.model.name;
        let neck = self
            .air_terminal_model(name)
            .map(|m| m.neck_mm)
            .or_else(|| super::standard_air_terminal_models().iter().find(|m| m.name.eq_ignore_ascii_case(name)).map(|m| m.neck_mm));
        if neck.is_some_and(|n| (n - t.model.neck_mm).abs() >= SAME_MM) { format!("{name} Ø{:.0}", t.model.neck_mm) } else { name.clone() }
    }

    /// The round ducts that end on an air terminal of another diameter, the nearest end to each terminal.
    pub fn neck_mismatches(&self) -> Vec<NeckMismatch> {
        let mut ends: Vec<(Vec2, Handle, f64, bool, u64)> = Vec::new();
        for e in self.model.iter() {
            if let Some((p, a, b)) = self.duct_ends(e.handle) {
                let mm = if p.shape == super::DuctShape::Round { p.diameter_mm } else { f64::NAN };
                ends.extend([a, b].map(|q| (q, e.handle, mm, p.flexible, crate::storey_key(&e.common.xdata))));
            }
        }
        ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        let mut out = Vec::new();
        for e in self.model.iter() {
            let (EntityKind::Insert(i), Some(t)) = (&e.kind, super::ducted_terminal_of(e)) else { continue };
            let (at, storey) = (i.insert.xy(), crate::storey_key(&e.common.xdata));
            let (half, reach) = (t.half(), t.units.to_units(REACH_MM));
            let far = half.len() + reach;
            let first = ends.partition_point(|q| q.0.x < at.x - far);
            let nearest = ends[first..]
                .iter()
                .take_while(|q| q.0.x <= at.x + far)
                .filter(|q| q.4 == storey)
                .filter(|q| {
                    let local = (q.0 - at).rotate(-i.rotation);
                    local.x.abs() <= half.x + reach && local.y.abs() <= half.y + reach
                })
                .min_by(|a, b| a.0.dist(at).total_cmp(&b.0.dist(at)));
            if let Some((_, duct, mm, flexible, _)) = nearest.filter(|n| (n.2 - t.model.neck_mm).abs() >= SAME_MM) {
                out.push(NeckMismatch { duct: *duct, terminal: e.handle, duct_mm: *mm, neck_mm: t.model.neck_mm, flexible: *flexible });
            }
        }
        out
    }
}
