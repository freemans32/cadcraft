//! The loads on a roof frame: its snow by region and altitude, the wind on its slopes, what covers it. The figures are those public guides repeat from
//! Eurocode 1 and its French annexes (see `docs/fork/charpentes.md`); a zone set by hand goes before the one of the department.

use super::{FrameModel, FrameParams};

/// A height, a slope or a ratio, and its value there; straight lines in between, level beyond the ends.
fn between(x: f64, table: &[(f64, f64)]) -> f64 {
    let Some(first) = table.first() else { return 0.0 };
    let mut last = *first;
    for p in table {
        if x <= p.0 {
            let u = if p.0 > last.0 { ((x - last.0) / (p.0 - last.0)).clamp(0.0, 1.0) } else { 1.0 };
            return last.1 + (p.1 - last.1) * u;
        }
        last = *p;
    }
    last.1
}

/// The snow, kN/m² seen from above.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snow {
    /// On the ground, then on the roof, and on the roof the exceptional snow of the regions that have one.
    pub ground: f64,
    pub roof: f64,
    pub exceptional: f64,
    /// The same two at the bottom of a valley, 0 without one.
    pub valley: f64,
    pub valley_exceptional: f64,
}

impl FrameParams {
    /// Snow by region and altitude, on this slope.
    pub(super) fn snow(&self) -> Snow {
        let (base, exceptional) = self.snow_zone.kn_m2();
        let km = self.altitude_m / 1000.0;
        let steep = self.snow_zone == super::SnowZone::E;
        let more = match (self.altitude_m > 200.0, steep, km) {
            (false, ..) => 0.0,
            (_, true, k) if k <= 0.5 => 1.5 * k - 0.3,
            (_, true, k) if k <= 1.0 => 3.5 * k - 1.3,
            (_, true, k) => 7.0 * k - 4.8,
            (_, _, k) if k <= 0.5 => k - 0.2,
            (_, _, k) if k <= 1.0 => 1.5 * k - 0.45,
            (_, _, k) => 3.5 * k - 2.45,
        };
        let a = self.pitch_deg;
        let shape = if self.snow_guards || a <= 30.0 { 0.8 } else { 0.8 * (60.0 - a).max(0.0) / 30.0 };
        // Water that does not run off a nearly flat roof.
        let flat = if a.to_radians().tan() <= 0.03 { 0.2 } else { 0.0 };
        let ground = base + more;
        // A valley between slopes of 12° or more always runs off.
        let valley = self.valley_shape().unwrap_or(0.0);
        Snow {
            ground,
            roof: shape * ground + flat,
            exceptional: if exceptional > 0.0 { shape * exceptional + flat } else { 0.0 },
            valley: valley * ground,
            valley_exceptional: valley * exceptional,
        }
    }
}

/// Pressure coefficients at 0, 5, 15, 30, 45 and 60° for 10 m², then for 1 m².
type Cpe = [(f64, f64); 6];
const SLOPES: [f64; 6] = [0.0, 5.0, 15.0, 30.0, 45.0, 60.0];

/// Two slopes, wind across the ridge, pulling: zones F, G, H, I and J.
const PULL: [Cpe; 5] = [
    [(-1.8, -2.5), (-1.7, -2.5), (-0.9, -2.0), (-0.5, -1.5), (0.0, 0.0), (0.0, 0.0)],
    [(-1.2, -2.0), (-1.2, -2.0), (-0.8, -1.5), (-0.5, -1.5), (0.0, 0.0), (0.0, 0.0)],
    [(-0.7, -1.2), (-0.6, -1.2), (-0.3, -0.3), (-0.2, -0.2), (0.0, 0.0), (0.0, 0.0)],
    [(-0.6, -0.6), (-0.6, -0.6), (-0.4, -0.4), (-0.4, -0.4), (-0.2, -0.2), (-0.2, -0.2)],
    [(-0.6, -0.6), (-0.6, -0.6), (-1.0, -1.5), (-0.5, -0.5), (-0.3, -0.3), (-0.3, -0.3)],
];
/// The same, pressing.
const PRESS: [Cpe; 5] = [
    [(0.0, 0.0), (0.0, 0.0), (0.2, 0.2), (0.7, 0.7), (0.7, 0.7), (0.7, 0.7)],
    [(0.0, 0.0), (0.0, 0.0), (0.2, 0.2), (0.7, 0.7), (0.7, 0.7), (0.7, 0.7)],
    [(0.0, 0.0), (0.0, 0.0), (0.2, 0.2), (0.4, 0.4), (0.6, 0.6), (0.7, 0.7)],
    [(0.2, 0.2), (0.2, 0.2), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
    [(0.2, 0.2), (0.2, 0.2), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
];
/// Two slopes, wind along the ridge: zones F, G and H.
const ALONG: [Cpe; 3] = [
    [(-1.8, -2.5), (-1.6, -2.2), (-1.3, -2.0), (-1.1, -1.5), (-1.1, -1.5), (-1.1, -1.5)],
    [(-1.3, -2.0), (-1.3, -2.0), (-1.3, -2.0), (-1.4, -2.0), (-1.4, -2.0), (-1.2, -2.0)],
    [(-0.7, -1.2), (-0.7, -1.2), (-0.6, -1.2), (-0.8, -1.2), (-0.9, -1.2), (-0.8, -1.0)],
];
/// One slope, wind on its high side, then along it.
const SHED_BACK: [Cpe; 3] = [
    [(-2.3, -2.5), (-2.3, -2.5), (-2.5, -2.8), (-1.1, -2.3), (-0.6, -1.3), (-0.5, -1.0)],
    [(-1.3, -2.0), (-1.3, -2.0), (-1.3, -2.0), (-0.8, -1.5), (-0.5, -0.5), (-0.5, -0.5)],
    [(-0.8, -1.2), (-0.8, -1.2), (-0.9, -1.2), (-0.8, -0.8), (-0.7, -0.7), (-0.5, -0.5)],
];
const SHED_ALONG: [Cpe; 3] = [
    [(-2.1, -2.6), (-2.1, -2.6), (-2.4, -2.9), (-2.1, -2.9), (-1.5, -2.4), (-1.2, -2.0)],
    [(-1.8, -2.0), (-1.8, -2.0), (-1.9, -2.5), (-1.5, -2.0), (-1.4, -2.0), (-1.2, -2.0)],
    [(-0.6, -1.2), (-0.6, -1.2), (-0.8, -1.2), (-1.0, -1.3), (-1.0, -1.3), (-1.0, -1.3)],
];

/// The coefficient of a zone at this slope, for a surface of `area` m²: between 1 and 10 m² it goes with the logarithm.
fn cpe(zone: &Cpe, slope: f64, area: f64) -> f64 {
    let line = |pick: fn(&(f64, f64)) -> f64| {
        let mut t = [(0.0, 0.0); 6];
        for (k, z) in zone.iter().enumerate() {
            t[k] = (SLOPES[k], pick(z));
        }
        between(slope, &t)
    };
    let (large, small) = (line(|z| z.0), line(|z| z.1));
    small + (large - small) * area.clamp(1.0, 10.0).log10()
}

/// The wind on the frame. Pressures are kN/m², positive when they press on the slope from outside.
#[derive(Clone, Debug, Default)]
pub struct Wind {
    /// The peak pressure and the height it is taken at, m.
    pub peak: f64,
    pub high_m: f64,
    /// Each way it can blow: its name, and what it does to each slope then to the wall under each.
    pub cases: Vec<(&'static str, [f64; 4])>,
    /// The push on the whole roof along the ridge, kN, before any safety factor.
    pub along_kn: f64,
    /// What it does under the overhang and over it, together.
    pub eaves: f64,
    zones: Zones,
}

#[derive(Clone, Copy, Debug, Default)]
struct Zones {
    slope: f64,
    shed: bool,
    edge0: f64,
    edge90: f64,
    inside: (f64, f64),
}

impl Wind {
    /// The hardest pull and push, kN/m², on a piece that carries `area` m², `wide` m up the slope and `long` m along the ridge, at the edge of the roof.
    pub(super) fn on_piece(&self, area: f64, wide: f64, long: f64) -> (f64, f64) {
        let z = &self.zones;
        let share = |a: &Cpe, b: &Cpe, part: f64| part * cpe(a, z.slope, area) + (1.0 - part) * cpe(b, z.slope, area);
        let (u, v) = ((z.edge0 / 10.0 / wide).min(1.0), (z.edge90 / 10.0 / long).min(1.0));
        let along = if z.shed { &SHED_ALONG } else { &ALONG };
        // Across the ridge, a quarter of the gust from the gable is the corner.
        let c = (z.edge0 / 4.0 / long).min(1.0);
        let corner = |t: &[Cpe]| u * share(&t[0], &t[1], c) + (1.0 - u) * cpe(&t[2], z.slope, area);
        let far = if z.shed { corner(&SHED_BACK) } else { share(&PULL[4], &PULL[3], u) };
        let pull = corner(&PULL).min(far).min(share(&along[0], &along[2], v)).min(share(&along[1], &along[2], v)) - z.inside.0;
        let push = share(&PRESS[1], &PRESS[2], u).max(0.0) - z.inside.1;
        (pull * self.peak, push * self.peak)
    }
}

impl FrameParams {
    /// The wind on this roof: `half` is the plan width of a slope and `gap` the widest gap between two trusses, m.
    pub(super) fn wind(&self, half: f64, rise: f64, gap: f64) -> Wind {
        let (span, long, wall) = (self.span_mm / 1000.0, self.length_mm / 1000.0, self.eaves_mm / 1000.0);
        let (z0, least) = self.terrain.roughness();
        // A steel truss lifts the slopes over the walls.
        let truss = self.truss_high_m();
        let high = wall + truss + rise;
        let turbulence = (high.max(least) / z0).ln();
        let kr = 0.19 * (z0 / 0.05_f64).powf(0.07);
        let kl = 1.0 - 2e-4 * (z0.log10() + 3.0).powi(6);
        let speed = self.wind_region.metres_per_second() * kr * turbulence * self.relief;
        let peak = (1.0 + 7.0 * kl / (self.relief * turbulence)) * 0.5 * 1.225 * speed * speed / 1000.0;
        let shed = self.model == FrameModel::Mono;
        let slope = self.pitch_deg;
        let inside = if self.open_door { (0.6, -0.6) } else { (0.2, -0.3) };
        let (edge0, edge90) = (long.min(2.0 * high), span.min(2.0 * high));
        let (f0, f90) = ((edge0 / 10.0 / half).min(1.0), ((edge90 / 10.0 - gap / 2.0) / gap).clamp(0.0, 1.0));
        let mean = |a: &Cpe, b: &Cpe, part: f64| part * cpe(a, slope, 10.0) + (1.0 - part) * cpe(b, slope, 10.0);
        // The share of the corner on the truss next to the gable, as for the wind along the ridge.
        let c0 = ((edge0 / 4.0 - gap / 2.0) / gap).clamp(0.0, 1.0);
        let corner = |t: &[Cpe]| f0 * mean(&t[0], &t[1], c0) + (1.0 - f0) * cpe(&t[2], slope, 10.0);
        let (near_pull, near_push) = (corner(&PULL), mean(&PRESS[1], &PRESS[2], f0));
        let (far_pull, far_push) = (mean(&PULL[4], &PULL[3], f0), mean(&PRESS[4], &PRESS[3], f0));
        let along = if shed { &SHED_ALONG } else { &ALONG };
        let gable = mean(&along[1], &along[2], f90);
        let mut cases = Vec::new();
        const FACE: &str = "wind on the face";
        const GABLE: &str = "wind on the gable";
        let (front, back) = ([(0.25, 0.7), (1.0, 0.8)], [(0.25, 0.3), (1.0, 0.5), (5.0, 0.7)]);
        let (near_wall, far_wall) = (between(high / span, &front), -between(high / span, &back));
        let mut put = |name: &'static str, a: f64, b: f64, inner: f64| {
            let p = |x: f64| (x - inner) * peak;
            let walls = if name == GABLE { [-0.8, -0.8] } else { [near_wall, far_wall] };
            cases.push((name, [p(a), p(b), p(walls[0]), p(walls[1])]));
            if !shed && name != GABLE {
                cases.push((name, [p(b), p(a), p(walls[1]), p(walls[0])]));
            }
        };
        if shed {
            put(FACE, near_pull, 0.0, inside.0);
            put(FACE, near_push, 0.0, inside.1);
            put("wind from behind", corner(&SHED_BACK), 0.0, inside.0);
        } else {
            put(FACE, near_pull, far_pull, inside.0);
            put(FACE, near_push, far_push, inside.1);
            put(FACE, near_pull, far_push, inside.0);
            put(FACE, near_push, far_pull, inside.1);
        }
        put(GABLE, gable, gable, inside.0);
        let push = between(high / long, &front) + between(high / long, &back);
        Wind {
            peak,
            high_m: high,
            cases,
            along_kn: peak * push * (span * wall / 2.0 + span * truss + span * rise / 2.0),
            eaves: (cpe(&PULL[1], slope, 10.0) - between(high / span, &front)) * peak,
            zones: Zones { slope, shed, edge0, edge90, inside },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_surface_takes_more_wind_than_a_large_one_and_a_steep_slope_is_pressed() {
        assert!(cpe(&PULL[1], 10.0, 1.0) < cpe(&PULL[1], 10.0, 10.0));
        assert!(cpe(&PRESS[1], 40.0, 10.0) > cpe(&PRESS[1], 8.0, 10.0));
        // Beyond the table, its end.
        assert_eq!(cpe(&PULL[0], 75.0, 10.0), cpe(&PULL[0], 60.0, 10.0));
    }
}
