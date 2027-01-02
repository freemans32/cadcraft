//! How full the cable trays are: the cables drawn along a tray, the room they take in its section, the size that keeps the reserve wanted, and the
//! laying letter the tray gives them. The outside diameter of a cable is estimated from its conductors: no maker's table is read.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{CableParams, ElecLaying, HvacUnits, TrunkingParams, cable_of, trunking_of};
use crate::{Drawing, Handle, Result};

/// A cable within this angle of the tray runs along it, degrees; more, it crosses it.
const ALONG_DEG: f64 = 15.0;

/// The outside diameter of a cable, mm, estimated: conductors a little wider than their section, their insulation growing with it, laid up in a round
/// and in a sheath. `None` for a cable whose section is not known yet.
pub fn cable_diameter_mm(c: &CableParams) -> Option<f64> {
    let s = c.section_mm2.filter(|s| *s > 0.0)?;
    let core = 1.1 * (4.0 * s / std::f64::consts::PI).sqrt() + 2.0 * (0.6 + 0.07 * s.sqrt());
    // How many conductors wide the round they make is.
    let across = match c.cores() {
        0 | 1 => 1.0,
        2 => 2.0,
        3 => 2.155,
        4 => 2.414,
        5 => 2.7,
        n => 1.16 * f64::from(n).sqrt(),
    };
    Some(core * across + 2.0 * 1.8)
}

/// What a tray carries at its fullest place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayFill {
    pub handle: String,
    /// "CDC 300×60".
    pub size: String,
    /// The cables that run along it, and those of them whose section is not known: they are not counted in the fill.
    pub cables: usize,
    pub unknown: usize,
    /// The room its cables take at its fullest place, each as the square it sits in, percent of the section.
    pub fill_percent: f64,
    /// The reserve wanted, percent, when one was given.
    pub reserve_percent: Option<f64>,
    /// Whether the cables leave that reserve.
    pub ok: bool,
    /// The narrowest tray of its height that does, mm; `None` when none of the list is wide enough.
    pub enough_mm: Option<f64>,
}

/// The part of the cable from `p` to `q` that lies in the band of the tray from `a` along `dir`, `half` to each side: from and to, along the tray.
fn within(a: Vec2, dir: Vec2, length: f64, half: f64, p: Vec2, q: Vec2) -> Option<(f64, f64)> {
    let along = (q - p).normalized().dot(dir).abs();
    if along < ALONG_DEG.to_radians().cos() {
        return None;
    }
    let at = |v: Vec2| ((v - a).dot(dir), (v - a).dot(dir.perp()));
    let ((x0, y0), (x1, y1)) = (at(p), at(q));
    // Kept to the band: the shares of the cable where it enters and leaves it.
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (from, to, min, max) in [(y0, y1, -half, half), (x0, x1, 0.0, length)] {
        let d = to - from;
        if d.abs() < 1e-12 {
            if from < min || from > max {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((min - from) / d, (max - from) / d);
        (lo, hi) = (lo.max(t0.min(t1)), hi.min(t0.max(t1)));
    }
    let (s, e) = (x0 + (x1 - x0) * lo, x0 + (x1 - x0) * hi);
    // (Or the whole of a short one.)
    let whole = lo <= 0.0 && hi >= 1.0;
    (hi > lo && (whole || (e - s).abs() > half)).then(|| (s.min(e), s.max(e)))
}

impl Drawing {
    /// The cables along each tray of model space (those of `only`, when some are given): how full it is, and the letter each cable should have where
    /// it does not have it.
    pub fn tray_fill(&self, only: &[Handle]) -> (Vec<TrayFill>, Vec<(Handle, ElecLaying)>) {
        let mm = HvacUnits::of(self).mm_per_unit;
        let cables: Vec<(Handle, CableParams, Vec2, Vec2, u64)> = self
            .model
            .iter()
            .filter(|e| cable_of(e).is_some())
            .filter_map(|e| self.cable_ends(e.handle).map(|(c, a, b)| (e.handle, c, a, b, crate::storey_key(&e.common.xdata))))
            .collect();
        let (mut fills, mut letters) = (Vec::new(), Vec::new());
        for e in self.model.iter() {
            let tray = |p: &TrunkingParams| p.usage.is_tray() && p.rise_mm.is_none() && (only.is_empty() || only.contains(&e.handle));
            if !trunking_of(e).as_ref().is_some_and(tray) {
                continue;
            }
            let Some((p, a, b)) = self.trunking_ends(e.handle) else { continue };
            let (dir, half) = ((b - a).normalized(), p.width_mm / 2.0 / mm);
            let mut runs: Vec<(f64, f64, f64)> = Vec::new();
            let (mut count, mut unknown) = (0, 0);
            let storey = crate::storey_key(&e.common.xdata);
            for (h, c, from, to, _) in cables.iter().filter(|c| c.4 == storey) {
                let Some((s, t)) = within(a, dir, a.dist(b), half, *from, *to) else { continue };
                count += 1;
                match cable_diameter_mm(c) {
                    Some(d) => runs.push((s, t, d * d)),
                    None => unknown += 1,
                }
                // Multi-core cables on a tray are read under E, single-core ones under F.
                let letter = if c.cores() <= 1 { ElecLaying::F } else { ElecLaying::E };
                if c.laying != letter && !letters.iter().any(|(x, _)| x == h) {
                    letters.push((*h, letter));
                }
            }
            // The fullest place is where one of them starts.
            let used = runs.iter().map(|(at, ..)| runs.iter().filter(|(s, t, _)| s <= at && at < t).map(|r| r.2).sum::<f64>()).fold(0.0, f64::max);
            let most = 1.0 - p.reserve_percent.unwrap_or(0.0) / 100.0;
            let fits = |width: f64| used <= width * p.height_mm * most + 1e-9;
            fills.push(TrayFill {
                handle: e.handle.hex(),
                size: p.size_label(),
                cables: count,
                unknown,
                fill_percent: (used / (p.width_mm * p.height_mm) * 1000.0).round() / 10.0,
                reserve_percent: p.reserve_percent,
                ok: fits(p.width_mm),
                enough_mm: super::TRAY_WIDTHS_MM.into_iter().find(|w| fits(*w)),
            });
        }
        (fills, letters)
    }

    /// Writes on the cables the letters [`Drawing::tray_fill`] found; how many changed.
    pub fn give_tray_letters(&mut self, letters: &[(Handle, ElecLaying)]) -> Result<usize> {
        for (h, letter) in letters {
            let Some(mut c) = self.entity(*h).and_then(|e| cable_of(e)) else { continue };
            c.laying = *letter;
            self.regenerate_cable(*h, &c)?;
        }
        Ok(letters.len())
    }
}
