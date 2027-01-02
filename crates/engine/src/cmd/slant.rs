//! The length of a run that goes up or down (« Vertical » of DUCTADD, PIPEADD and TRUNKINGADD): from what altitude, by how much, how steep, and which way
//! in plan. The questions are the same for the three; each command lays its own run.

use cadcraft_doc::{Drawing, Handle, HvacUnits, storey_key};
use cadcraft_geom::Vec2;
use serde_json::Value;

use super::bad;
use crate::{Accept, Prompt, Result, Session};

/// The angle from the horizontal at which a run goes straight up or down, and the others it can have.
pub(super) const UPRIGHT_DEG: f64 = 90.0;
const SLOPES_DEG: (f64, f64) = (10.0, 80.0);
const SLOPE_ASKED: &str = "Requires an angle of 10 to 80 degrees, or 90 to go straight up or down.";
const HEIGHT_ASKED: &str = "Requires a height of at least 0.10 m.";

/// A length that goes up or down: the altitude where it starts, by how much, and how steep it is.
#[derive(Clone, Copy)]
pub(super) struct Slant {
    pub low_mm: f64,
    pub rise_mm: f64,
    pub slope_deg: f64,
}

/// What is asked about it, in this order.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum SlantAsk {
    Low,
    Height,
    Slope,
    Way,
}

impl Default for Slant {
    fn default() -> Self {
        Slant { low_mm: 0.0, rise_mm: 3000.0, slope_deg: UPRIGHT_DEG }
    }
}

impl Slant {
    fn slope_ok(deg: f64) -> bool {
        deg == UPRIGHT_DEG || (SLOPES_DEG.0..=SLOPES_DEG.1).contains(&deg)
    }

    fn height_ok(mm: f64) -> bool {
        (cadcraft_doc::VERTICAL_MIN_MM..=1.0e5).contains(&mm.abs())
    }

    pub fn upright(&self) -> bool {
        self.slope_deg == UPRIGHT_DEG
    }

    /// The altitude where it ends, mm.
    pub fn high_mm(&self) -> f64 {
        self.low_mm + self.rise_mm
    }

    /// Where it ends in plan, from `at` along `dir`.
    pub fn end(&self, units: HvacUnits, at: Vec2, dir: Vec2) -> Vec2 {
        let plan = if self.upright() { cadcraft_doc::VERTICAL_PLAN_MM } else { self.rise_mm.abs() / self.slope_deg.to_radians().tan() };
        at + dir * units.to_units(plan)
    }

    /// The one a call asks for after its points `pts`, with the way it goes in plan: `rise` (m), its steepness under `key` (degrees, straight up
    /// without it) and `angle` (degrees; without it, on from the run before).
    pub fn read(cmd: &str, p: &Value, key: &str, low_mm: f64, pts: &[Vec2]) -> Result<Option<(Slant, Vec2)>> {
        let number = |key: &str| match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
        };
        let Some(rise) = number("rise")? else { return Ok(None) };
        let slant = Slant { low_mm, rise_mm: rise * 1000.0, slope_deg: number(key)?.unwrap_or(UPRIGHT_DEG) };
        if !Slant::height_ok(slant.rise_mm) {
            return Err(bad(cmd, HEIGHT_ASKED));
        }
        if !Slant::slope_ok(slant.slope_deg) {
            return Err(bad(cmd, SLOPE_ASKED));
        }
        let before = match pts {
            [.., a, b] => (*b - *a).normalized(),
            _ => Vec2::X,
        };
        Ok(Some((slant, number("angle")?.map_or(before, |deg| Vec2::from_angle(deg.to_radians())))))
    }

    /// Takes the answer to `ask` (the value shown, with Enter) and says what to ask next: the same again for one that will not do.
    pub fn answer(&mut self, s: &mut Session, ask: SlantAsk, text: Option<&str>) -> SlantAsk {
        let typed = text.map(|t| t.replace(',', ".").trim().parse::<f64>().ok().filter(|v| v.is_finite()));
        let mm = typed.map(|t| t.map(|m| m * 1000.0));
        let ok = |v: Option<Option<f64>>, now: f64, good: fn(f64) -> bool| v.unwrap_or(Some(now)).filter(|v| good(*v));
        let (got, into, next, asked) = match ask {
            SlantAsk::Low => (ok(mm, self.low_mm, |v| v.abs() <= 1.0e5), &mut self.low_mm, SlantAsk::Height, "Requires an altitude in metres."),
            SlantAsk::Height => (ok(mm, self.rise_mm, Slant::height_ok), &mut self.rise_mm, SlantAsk::Slope, HEIGHT_ASKED),
            SlantAsk::Slope | SlantAsk::Way => (ok(typed, self.slope_deg, Slant::slope_ok), &mut self.slope_deg, SlantAsk::Way, SLOPE_ASKED),
        };
        match got {
            Some(v) => {
                *into = v;
                next
            }
            None => {
                s.echo(asked);
                ask
            }
        }
    }

    pub fn prompt(&self, ask: SlantAsk, from: Option<Vec2>) -> Prompt {
        match ask {
            SlantAsk::Low => {
                Prompt::new("Enter altitude of the underside where it starts (m)", Accept::TEXT).default(format!("{:.2}", self.low_mm / 1000.0))
            }
            SlantAsk::Height => {
                Prompt::new("Enter height of the vertical length (m, negative: down)", Accept::TEXT).default(format!("{:.2}", self.rise_mm / 1000.0))
            }
            SlantAsk::Slope => {
                Prompt::new("Enter angle with the horizontal (degrees, 90: straight up or down)", Accept::TEXT).default(format!("{}", self.slope_deg))
            }
            SlantAsk::Way => Prompt::new("Specify the way it goes in plan", Accept::POINT).base_opt(from),
        }
    }

    /// Says where the run is once it is laid.
    pub fn tell(&self, s: &mut Session) {
        s.echo(format!("Altitude of the underside: {:.2} m", self.high_mm() / 1000.0));
    }
}

/// A run of the drawing as [`end_at`] looks at it: whether it is a vertical one, the altitudes of its two ends and where they are.
pub(super) struct Laid {
    pub upright: bool,
    pub levels: [Option<f64>; 2],
    pub ends: [Vec2; 2],
}

/// What ends at a point: the run, its altitude there, the way out of it, and where the next one starts when it is a vertical run.
pub(super) struct Found {
    pub handle: Handle,
    pub level: Option<f64>,
    pub out: Vec2,
    pub head: Option<Vec2>,
}

/// The run `read` knows that ends at `at` in the drawing, a vertical one first. A vertical run goes on from the end no other run is on, its far one first.
pub(super) fn end_at(s: &Session, at: Vec2, read: impl Fn(&Drawing, Handle) -> Option<Laid>) -> Option<Found> {
    let d = s.doc().ok()?;
    let storey = storey_key(&s.common_at(&[at]).xdata);
    let tol = HvacUnits::of(d).to_units(1.5 * cadcraft_doc::VERTICAL_PLAN_MM);
    let runs: Vec<(Handle, Laid)> = d
        .space(&s.space())?
        .iter()
        .filter(|e| storey_key(&e.common.xdata) == storey)
        .filter_map(|e| read(d, e.handle).map(|r| (e.handle, r)))
        .collect();
    let away = |r: &Laid| r.ends[0].dist(at).min(r.ends[1].dist(at));
    let (h, r) = runs.iter().filter(|(_, r)| away(r) <= tol).min_by(|(_, x), (_, y)| y.upright.cmp(&x.upright).then(away(x).total_cmp(&away(y))))?;
    let taken = |q: Vec2| runs.iter().any(|(o, r)| o != h && r.ends.iter().any(|e| e.dist(q) <= 0.5 * tol));
    let [a, b] = r.ends;
    let at_end = if r.upright { !taken(b) || taken(a) } else { b.dist(at) <= a.dist(at) };
    let (here, far) = if at_end { (b, a) } else { (a, b) };
    Some(Found { handle: *h, level: r.levels[usize::from(at_end)], out: (here - far).normalized(), head: r.upright.then_some(here) })
}
