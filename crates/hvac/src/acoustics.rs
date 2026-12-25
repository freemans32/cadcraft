//! The noise a fan sends through a duct network into the rooms, by octave band: the power of the fan, what the ducts, the bends, the branchings and
//! the mouths take off, then the pressure in the room.
//!
//! The values are published estimates (`docs/fork/acoustique.md` says where each comes from): the maker's spectrum of the fan, when there is one, is
//! worth more. The noise a diffuser or a damper makes itself is read on its data sheet: [`terminal_powers`] takes it in.

use crate::lining::{LINING_REACH_M, lining_loss_per_m};
use crate::{Fitting, HvacError, Network, NetworkReport, Result, checked};

/// The octave bands, Hz.
pub const OCTAVES_HZ: [f64; 8] = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// A level (dB) in each octave band.
pub type Spectrum = [f64; 8];

/// The A weighting of each band, dB.
const A_WEIGHTING: Spectrum = [-26.2, -16.1, -8.6, -3.2, 0.0, 1.2, 1.0, -1.1];
/// The noise rating curves: in each band, `a + b × NR` dB.
const NR_CURVES: [(f64, f64); 8] =
    [(35.5, 0.790), (22.0, 0.870), (12.0, 0.930), (4.8, 0.974), (0.0, 1.0), (-3.5, 1.015), (-6.1, 1.025), (-8.0, 1.030)];
/// Feet in a metre: the tables of the ducts are in dB per foot.
const FEET: f64 = 1.0 / 0.3048;
/// Bare round duct by the largest diameter of the row, mm: dB per foot from 63 to 4000 Hz.
const ROUND_DB_FT: [(f64, [f64; 7]); 4] = [
    (178.0, [0.03, 0.03, 0.05, 0.05, 0.10, 0.10, 0.10]),
    (381.0, [0.03, 0.03, 0.03, 0.05, 0.07, 0.07, 0.07]),
    (762.0, [0.02, 0.02, 0.02, 0.03, 0.05, 0.05, 0.05]),
    (f64::INFINITY, [0.01, 0.01, 0.01, 0.02, 0.02, 0.02, 0.02]),
];
/// Bare rectangular duct by its perimeter over its area, 1/ft: dB per foot at 63, 125, 250 Hz and above.
const RECT_DB_FT: [(f64, [f64; 4]); 5] = [
    (1.0, [0.15, 0.10, 0.07, 0.02]),
    (2.0, [0.25, 0.20, 0.10, 0.03]),
    (3.0, [0.40, 0.20, 0.10, 0.05]),
    (4.0, [0.35, 0.20, 0.10, 0.06]),
    (8.0, [0.30, 0.20, 0.10, 0.10]),
];
/// What a mouth flush with the wall sends back at 63 Hz, by its diameter, mm. Above, a diffuser at the end leaves next to nothing of it.
const END_DB_63: [(f64, f64); 5] = [(152.0, 18.0), (305.0, 12.0), (610.0, 7.0), (914.0, 4.0), (1219.0, 3.0)];

/// The kinds of fans whose spectrum is estimated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FanKind {
    /// Centrifugal, blades curved backwards.
    #[default]
    Backward,
    /// Centrifugal, blades curved forwards.
    Forward,
    Axial,
}

impl FanKind {
    pub const ALL: [FanKind; 3] = [FanKind::Backward, FanKind::Forward, FanKind::Axial];

    pub fn name(self) -> &'static str {
        match self {
            FanKind::Backward => "backward",
            FanKind::Forward => "forward",
            FanKind::Axial => "axial",
        }
    }

    pub fn parse(text: &str) -> Option<FanKind> {
        FanKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(text.trim()))
    }

    /// What is added to the whole power in each band, dB.
    fn bands(self) -> Spectrum {
        match self {
            FanKind::Backward => [-4.0, -6.0, -9.0, -11.0, -13.0, -16.0, -19.0, -22.0],
            FanKind::Forward => [-2.0, -6.0, -13.0, -18.0, -19.0, -22.0, -25.0, -30.0],
            FanKind::Axial => [-7.0, -9.0, -7.0, -7.0, -8.0, -11.0, -16.0, -18.0],
        }
    }
}

/// No noise at all, in every band.
pub const SILENCE: Spectrum = [f64::NEG_INFINITY; 8];

/// Two noises together, band by band, dB.
pub fn together(a: &Spectrum, b: &Spectrum) -> Spectrum {
    std::array::from_fn(|i| sum([a, b].into_iter().filter_map(|s| s.get(i)).copied()))
}

/// The levels added as powers, dB.
fn sum(levels: impl Iterator<Item = f64>) -> f64 {
    10.0 * levels.map(|l| 10f64.powf(l / 10.0)).sum::<f64>().log10()
}

/// The estimated power a fan sends into its duct, dB by band: 40 + 10 log Q + 20 log p (Q in m³/s, p its static pressure in Pa).
pub fn fan_power(kind: FanKind, flow_m3h: f64, pressure_pa: f64) -> Result<Spectrum> {
    checked("fan flow (m³/h)", flow_m3h, 1.0, 10_000_000.0)?;
    checked("fan pressure (Pa)", pressure_pa, 1.0, 20_000.0)?;
    let all = 40.0 + 10.0 * (flow_m3h / 3600.0).log10() + 20.0 * pressure_pa.log10();
    Ok(kind.bands().map(|b| all + b))
}

/// The level in dB(A).
pub fn dba(s: &Spectrum) -> f64 {
    sum(s.iter().zip(A_WEIGHTING).map(|(l, w)| l + w))
}

/// The noise rating: the lowest curve no band is above.
pub fn noise_rating(s: &Spectrum) -> f64 {
    s.iter().zip(NR_CURVES).map(|(l, (a, b))| (l - a) / b).fold(f64::NEG_INFINITY, f64::max)
}

/// `y` at `x` along the points of a table, its ends kept beyond them.
fn along(points: impl Iterator<Item = (f64, f64)>, x: f64) -> f64 {
    let mut last: Option<(f64, f64)> = None;
    for (px, py) in points {
        if x <= px {
            return last.map_or(py, |(lx, ly)| ly + (py - ly) * (x - lx) / (px - lx));
        }
        last = Some((px, py));
    }
    last.map_or(0.0, |l| l.1)
}

/// The inner size of a duct, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DuctSize {
    Round(f64),
    Rect(f64, f64),
}

impl DuctSize {
    fn width(self) -> f64 {
        match self {
            DuctSize::Round(d) => d,
            DuctSize::Rect(w, _) => w,
        }
    }

    pub fn area_m2(self) -> f64 {
        match self {
            DuctSize::Round(d) => std::f64::consts::PI * d * d / 4.0e6,
            DuctSize::Rect(w, h) => w * h / 1.0e6,
        }
    }
}

/// What the wall of a duct has against noise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DuctWall {
    #[default]
    Bare,
    /// Mineral wool round it: a rectangular one takes off twice what it does bare.
    Wrapped,
    /// Mineral wool in it, at least [`crate::LINING_MM`] thick.
    Lined,
}

/// What a straight duct takes off over `length_m`, dB, whose high notes find a lining over `reach_m` of it only.
fn walled_loss((size, wall): (DuctSize, DuctWall), length_m: f64, reach_m: f64) -> Spectrum {
    let bare = duct_loss(size, length_m);
    match (wall, size) {
        (DuctWall::Wrapped, DuctSize::Rect(..)) => bare.map(|x| 2.0 * x),
        (DuctWall::Lined, DuctSize::Rect(w, h)) => {
            let lining = lining_loss_per_m(w, h).unwrap_or([0.0; 8]);
            let mut out = bare;
            for (b, (o, l)) in out.iter_mut().zip(lining).enumerate() {
                *o += l * if b < 4 { length_m } else { length_m.min(reach_m) };
            }
            out
        }
        _ => bare,
    }
}

/// What a bare steel duct takes off over `length_m`, dB.
pub fn duct_loss(size: DuctSize, length_m: f64) -> Spectrum {
    let per_foot = |band: usize| match size {
        DuctSize::Round(d) => ROUND_DB_FT.iter().find(|r| d <= r.0).and_then(|r| r.1.get(band.min(6))).copied().unwrap_or(0.0),
        DuctSize::Rect(w, h) => {
            let ratio = 2.0 * (w + h) / (w * h) * 304.8;
            along(RECT_DB_FT.iter().map(|r| (r.0, r.1.get(band.min(3)).copied().unwrap_or(0.0))), ratio)
        }
    };
    std::array::from_fn(|b| per_foot(b) * FEET * length_m)
}

/// What a 90° bend with a radius takes off, dB: by the frequency (kHz) times the width (inches).
pub fn elbow_loss(width_mm: f64) -> Spectrum {
    OCTAVES_HZ.map(|f| match f / 1000.0 * width_mm / 25.4 {
        x if x < 1.9 => 0.0,
        x if x < 3.8 => 1.0,
        x if x < 7.5 => 2.0,
        _ => 3.0,
    })
}

/// What the mouth of a duct as wide as `size` sends back up it, dB.
pub fn end_loss(size: DuctSize) -> Spectrum {
    let d = (4.0 * size.area_m2() / std::f64::consts::PI).sqrt() * 1000.0;
    let mut out = [0.0; 8];
    out[0] = along(END_DB_63.iter().copied(), d);
    out
}

/// The noise the air makes in a straight duct, dB over all bands: 10 + 50 log v + 10 log S.
pub fn air_noise(velocity: f64, area_m2: f64) -> f64 {
    if velocity > 0.0 && area_m2 > 0.0 { 10.0 + 50.0 * velocity.log10() + 10.0 * area_m2.log10() } else { f64::NEG_INFINITY }
}

/// The room a listener is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub volume_m3: f64,
    /// How long a sound takes to fall by 60 dB, s: 0.5 in a furnished room, more in a bare one.
    pub reverberation_s: f64,
    /// From the nearest mouth to the ear, m.
    pub distance_m: f64,
}

/// The pressure in a room where mouths of `powers` open, dB: the sound that comes straight from the loudest (in a ceiling or a wall: it sends into half the
/// space), and that of all of them thrown back by the walls.
pub fn room_level(powers: &[Spectrum], room: &Room) -> Result<Spectrum> {
    checked("room volume (m³)", room.volume_m3, 1.0, 1_000_000.0)?;
    checked("reverberation (s)", room.reverberation_s, 0.1, 20.0)?;
    checked("distance (m)", room.distance_m, 0.1, 100.0)?;
    let absorption = 0.16 * room.volume_m3 / room.reverberation_s;
    let straight = 10.0 * (2.0 / (4.0 * std::f64::consts::PI * room.distance_m * room.distance_m)).log10();
    let thrown_back = 10.0 * (4.0 / absorption).log10();
    Ok(std::array::from_fn(|b| {
        let band = || powers.iter().filter_map(move |p| p.get(b)).copied();
        sum([band().fold(f64::NEG_INFINITY, f64::max) + straight, sum(band()) + thrown_back].into_iter())
    }))
}

/// The power that comes out of each terminal of a network, by segment: `fan` less what the way there takes off. `ducts`: the size and the wall of each
/// segment as it is drawn; `extra`: what else each takes off (a silencer), dB; `made`: the noise made in each by what sits in it (a damper), dB, taken at
/// its end.
pub fn terminal_powers(
    net: &Network,
    report: &NetworkReport,
    ducts: &[(DuctSize, DuctWall)],
    extra: &[Spectrum],
    made: &[Spectrum],
    fan: &Spectrum,
) -> Result<Vec<(usize, Spectrum)>> {
    let n = net.segments.len();
    if report.segments.len() != n || ducts.len() != n || extra.len() != n || made.len() != n {
        return Err(HvacError::BadNetwork("a size and a result are needed for each segment".into()));
    }
    let flow = |k: usize| report.segments.get(k).map_or(0.0, |r| r.flow_m3h);
    // What leaves each junction: the power is shared as the air is.
    let mut leaving = vec![0.0; n + 1];
    for (k, s) in net.segments.iter().enumerate() {
        if let Some(f) = leaving.get_mut(s.parent.unwrap_or(n)) {
            *f += flow(k);
        }
    }
    let depth = crate::network::depths(net)?;
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|k| depth.get(*k).copied().unwrap_or(0));
    let mut out_of: Vec<Spectrum> = vec![*fan; n];
    // How far the air has gone along a lining since the last bend.
    let mut lined: Vec<f64> = vec![0.0; n];
    let mut found = Vec::new();
    for k in order {
        let (Some(s), Some(duct), Some(more), Some(made)) = (net.segments.get(k), ducts.get(k).copied(), extra.get(k), made.get(k)) else { continue };
        let came = s.parent.and_then(|p| out_of.get(p)).copied().unwrap_or(*fan);
        let all = leaving.get(s.parent.unwrap_or(n)).copied().unwrap_or(0.0);
        let shared = if flow(k) > 0.0 && all > 0.0 { 10.0 * (all / flow(k)).log10() } else { 0.0 };
        let bends = s.fittings.iter().filter(|f| **f == Fitting::Elbow90).count() as f64;
        let size = duct.0;
        let before = s.parent.and_then(|p| lined.get(p)).copied().unwrap_or(0.0);
        let reach = (LINING_REACH_M - before).max(0.0) + bends * LINING_REACH_M;
        if let Some(l) = lined.get_mut(k) {
            let here = if duct.1 == DuctWall::Lined { s.length_m } else { 0.0 };
            *l = if bends > 0.0 { here } else { before + here };
        }
        let (straight, bend) = (walled_loss(duct, s.length_m, reach), elbow_loss(size.width()));
        let level: Spectrum = std::array::from_fn(|b| {
            let at = |x: &Spectrum| x.get(b).copied().unwrap_or(0.0);
            at(&came) - shared - at(&straight) - bends * at(&bend) - at(more)
        });
        let level = together(&level, made);
        if let Some(o) = out_of.get_mut(k) {
            *o = level;
        }
        if s.terminal.is_some() {
            let end = end_loss(size);
            found.push((k, std::array::from_fn(|b| level.get(b).copied().unwrap_or(0.0) - end.get(b).copied().unwrap_or(0.0))));
        }
    }
    found.sort_by_key(|f| f.0);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DesignCriteria, Segment, Terminal, size_network};

    fn run(parent: Option<usize>, length_m: f64, flow: Option<f64>) -> Segment {
        Segment { parent, length_m, terminal: flow.map(|flow_m3h| Terminal { flow_m3h, pressure_drop_pa: 0.0 }), ..Segment::default() }
    }

    fn powers(segments: Vec<Segment>, extra: f64) -> Vec<(usize, Spectrum)> {
        let net = Network { segments };
        let report = size_network(&net, &DesignCriteria::default()).unwrap();
        let sizes: Vec<_> = report.segments.iter().map(|r| (DuctSize::Round(r.diameter_mm), DuctWall::Bare)).collect();
        let fan = fan_power(FanKind::Backward, report.total_flow_m3h, 200.0).unwrap();
        let mut more = vec![[0.0; 8]; sizes.len()];
        more[0] = [extra; 8];
        terminal_powers(&net, &report, &sizes, &more, &vec![SILENCE; sizes.len()], &fan).unwrap()
    }

    #[test]
    fn a_longer_way_a_bend_a_silencer_and_a_branch_make_a_quieter_mouth() {
        let base = dba(&powers(vec![run(None, 10.0, Some(300.0))], 0.0)[0].1);
        assert!(dba(&powers(vec![run(None, 40.0, Some(300.0))], 0.0)[0].1) < base);
        let bent = Segment { fittings: vec![Fitting::Elbow90; 2], ..run(None, 10.0, Some(300.0)) };
        assert!(dba(&powers(vec![bent], 0.0)[0].1) < base);
        assert!((dba(&powers(vec![run(None, 10.0, Some(300.0))], 12.0)[0].1) - (base - 12.0)).abs() < 1e-6);
        // The power is shared, never made: two equal mouths take half each, the parent listed after its child or not.
        for segments in [
            vec![run(None, 1.0, None), run(Some(0), 1.0, Some(300.0)), run(Some(0), 1.0, Some(300.0))],
            vec![run(Some(2), 1.0, Some(300.0)), run(Some(2), 1.0, Some(300.0)), run(None, 1.0, None)],
        ] {
            let two = powers(segments, 0.0);
            assert_eq!(two.len(), 2);
            assert!((dba(&two[0].1) - dba(&two[1].1)).abs() < 1e-9);
            let fan = fan_power(FanKind::Backward, 600.0, 200.0).unwrap();
            assert!(sum(two.iter().map(|t| t.1[4])) < fan[4]);
        }
    }

    #[test]
    fn a_lining_takes_off_more_and_its_high_notes_only_so_far_between_bends() {
        let out = |segments: Vec<Segment>, wall: DuctWall| {
            let net = Network { segments };
            let report = size_network(&net, &DesignCriteria::default()).unwrap();
            let n = net.segments.len();
            let ducts = vec![(DuctSize::Rect(400.0, 300.0), wall); n];
            terminal_powers(&net, &report, &ducts, &vec![[0.0; 8]; n], &vec![SILENCE; n], &[80.0; 8]).unwrap()[0].1
        };
        let one = |length: f64, wall| out(vec![run(None, length, Some(1000.0))], wall);
        let (bare, wrapped, lined) = (one(10.0, DuctWall::Bare), one(10.0, DuctWall::Wrapped), one(10.0, DuctWall::Lined));
        // Wool round the duct is the better of the two in the low notes only.
        assert!((0..7).all(|b| lined[b] < bare[b] && wrapped[b] < bare[b]), "{lined:?} {wrapped:?} {bare:?}");
        assert!((2..7).all(|b| lined[b] < wrapped[b]), "{lined:?} {wrapped:?}");
        // Twice as long: the lining goes on taking the low notes, the high ones only as much as the bare steel.
        let more = |wall, b: usize| one(10.0, wall)[b] - one(20.0, wall)[b];
        assert!(more(DuctWall::Lined, 2) > more(DuctWall::Bare, 2) + 1.0);
        assert!((more(DuctWall::Lined, 5) - more(DuctWall::Bare, 5)).abs() < 1e-9);
        // Drawn in two pieces, it is the same duct; a bend lets the lining take them again.
        let two = |fittings: Vec<Fitting>| out(vec![run(None, 5.0, None), Segment { fittings, ..run(Some(0), 5.0, Some(1000.0)) }], DuctWall::Lined);
        assert!((0..8).all(|b| (two(vec![])[b] - lined[b]).abs() < 1e-9));
        assert!(two(vec![Fitting::Elbow90])[5] < lined[5] - 10.0);
    }

    #[test]
    fn a_room_is_quieter_when_larger_softer_or_farther_and_louder_with_more_mouths() {
        let mouth = [50.0; 8];
        let room = Room { volume_m3: 50.0, reverberation_s: 0.5, distance_m: 1.5 };
        let level = |p: &[Spectrum], r: Room| dba(&room_level(p, &r).unwrap());
        let base = level(&[mouth], room);
        assert!(base < dba(&mouth));
        assert!(level(&[mouth; 2], room) > base);
        assert!(level(&[mouth], Room { volume_m3: 200.0, ..room }) < base);
        assert!(level(&[mouth], Room { reverberation_s: 1.5, ..room }) > base);
        assert!(level(&[mouth], Room { distance_m: 4.0, ..room }) < base);
        assert!(room_level(&[mouth], &Room { volume_m3: 0.0, ..room }).is_err());
    }

    #[test]
    fn the_rating_of_a_curve_is_the_curve() {
        // The published NR 30 and NR 50 curves, 63 to 8000 Hz.
        for (nr, curve) in [(30.0, [59.0, 48.0, 40.0, 34.0, 30.0, 27.0, 25.0, 23.0]), (50.0, [75.0, 66.0, 59.0, 54.0, 50.0, 47.0, 45.0, 44.0])] {
            assert!((noise_rating(&curve) - nr).abs() < 1.0, "{}", noise_rating(&curve));
        }
    }
}
