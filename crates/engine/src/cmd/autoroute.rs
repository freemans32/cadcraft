//! AUTOROUTE: a duct or a pipe between two points, round what is in the way (`cadcraft_doc::Drawing::find_route`), laid as DUCTADD and PIPEADD lay theirs.

use cadcraft_doc::{DuctParams, InsulationSide, PipeParams, Route, RouteAsk, USUAL_ALTITUDE_MM, duct_section, usual_duct_low};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::duct::{Imposed, Runs};
use super::pipe::number;
use super::{CommandSpec, bad, bool_or, duct, pipe, point_req, str_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "autoroute";
const CLEARANCE_MM: f64 = 50.0;
const ELBOW_M: f64 = 1.5;
const WALL_M: f64 = 2.0;
/// How far up and down another altitude is looked for when there is no way, and by how much at a time, mm.
const OTHER_MM: i32 = 600;
const OTHER_STEP_MM: usize = 100;

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Automatic Route", run)
        .menu(&["Draw", "HVAC", "Automatic Route"])
        .params(
            "{from: [x, y], to: [x, y], run?: duct (default) | pipe, altitude? (m, of the underside; by default a pipe is at 2.5, a duct 0.1 over the highest false ceiling it goes over, else at 2.7), clearance? (mm kept free round the run, default 50), \
             elbowCost? / wallCost? (m: the length an elbow, a wall gone through count for; defaults 1.5 and 2), preview? (true: nothing is drawn), and the settings of DUCTADD (diameter, \
             width, height, air...) or PIPEADD (service, leg, dn, material...)} → {points, lengthMm, walls (gone through), noAltitude (runs and units in the area with no altitude, \
             not avoided), altitudeMm, handles}. The way is square to the walls and goes round the beams, columns, units and runs at its height",
        )
        .interactive(|s| {
            let pipe = s.last_used.route_pipe;
            Ok(Box::new(RouteM { pipe, size: None, altitude_mm: None, from: None, ask: Ask::Point }))
        })
}

/// What is laid.
enum Laid {
    Duct(Box<DuctParams>),
    Pipe(Box<PipeParams>),
}

impl Laid {
    /// Its width in plan and its height, insulation in, mm.
    fn section(&self) -> (f64, f64) {
        match self {
            Laid::Duct(p) => {
                let round = p.insulation.as_ref().filter(|i| i.side == InsulationSide::Outside).map_or(0.0, |i| 2.0 * i.thickness_mm);
                let (wide, tall) = duct_section(p);
                (wide + round, tall + round)
            }
            Laid::Pipe(p) => (p.plan_width_mm(), p.outer_diameter_mm().max(p.gas_dn_mm).max(p.gas2_dn_mm) + 2.0 * p.insulation_mm),
        }
    }

    fn at(&mut self, altitude_mm: f64) {
        match self {
            Laid::Duct(p) => p.level_mm = Some(altitude_mm),
            Laid::Pipe(p) => p.level_mm = Some(altitude_mm),
        }
    }

    fn lay(&self, s: &mut Session, pts: &[Vec2]) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let mut runs = Runs::of(s.doc()?);
        for w in pts.windows(2) {
            let [a, b] = w else { continue };
            let h = match self {
                Laid::Duct(p) => duct::add_run(s, p, *a, *b, &mut runs)?,
                Laid::Pipe(p) => pipe::add_run(s, p, *a, *b)?,
            };
            out.push(h.hex());
        }
        super::network::propagate(s);
        Ok(out)
    }
}

/// How the way is chosen, mm.
struct Taste {
    clearance: f64,
    elbow: f64,
    wall: f64,
}

impl Default for Taste {
    fn default() -> Self {
        Taste { clearance: CLEARANCE_MM, elbow: ELBOW_M * 1000.0, wall: WALL_M * 1000.0 }
    }
}

/// The way of `laid`; without one, an error that gives the nearest altitudes that have one.
fn find(s: &Session, laid: &Laid, (from, to): (Vec2, Vec2), low_mm: f64, taste: &Taste) -> Result<Route> {
    let d = s.doc()?;
    let (wide_mm, tall_mm) = laid.section();
    let level = Some(d.level_view.current.clone()).filter(|l| !l.is_empty());
    let mut ask = RouteAsk { from, to, wide_mm, tall_mm, low_mm, clearance_mm: taste.clearance, elbow_mm: taste.elbow, wall_mm: taste.wall, level };
    if let Some(r) = d.find_route(&ask) {
        return Ok(r);
    }
    let mut others = Vec::new();
    for up in [false, true] {
        for by in (OTHER_STEP_MM as i32..=OTHER_MM).step_by(OTHER_STEP_MM) {
            ask.low_mm = low_mm + f64::from(if up { by } else { -by });
            if ask.low_mm >= 0.0 && d.find_route(&ask).is_some() {
                others.push(format!("{:.2} m", ask.low_mm / 1000.0));
                break;
            }
        }
    }
    let at = low_mm / 1000.0;
    Err(EngineError::Other(if others.is_empty() {
        format!("No way at {at:.2} m between these points: something at that height closes every path.")
    } else {
        format!("No way at {at:.2} m between these points. There is one at {}.", others.join(", "))
    }))
}

/// The way of `laid` and its altitude, mm: the one `given`, else the usual one of a pipe, or of a duct where it goes.
fn way(s: &Session, laid: &mut Laid, ends: (Vec2, Vec2), given: Option<f64>, taste: &Taste) -> Result<(Route, f64)> {
    let usual = |laid: &Laid, path: &[Vec2]| {
        Ok::<f64, EngineError>(if matches!(laid, Laid::Duct(_)) { usual_duct_low(s.doc()?, path) } else { USUAL_ALTITUDE_MM })
    };
    let mut low = given.map_or_else(|| usual(laid, &[ends.0, ends.1]), Ok)?;
    let mut route = find(s, laid, ends, low, taste)?;
    // The way found may go over a higher ceiling than the straight line does.
    let over = usual(laid, &route.points)?;
    if given.is_none() && over > low {
        low = over;
        route = find(s, laid, ends, low, taste)?;
    }
    laid.at(low);
    Ok((route, low))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let ends = (point_req(CMD, p, "from")?, point_req(CMD, p, "to")?);
    if ends.0.near(ends.1, 1e-9) {
        return Err(bad(CMD, "`from` and `to` are the same point"));
    }
    let mut laid = match str_param(p, "run").unwrap_or("duct") {
        "duct" => Laid::Duct(Box::new(duct::ductadd_params(s, p)?)),
        "pipe" => Laid::Pipe(Box::new(pipe::pipeadd_params(s, p)?)),
        _ => return Err(bad(CMD, "`run` is duct or pipe")),
    };
    let given = super::altitude_param(CMD, p)?.flatten();
    let usual = Taste::default();
    let taste = Taste {
        clearance: number(CMD, p, "clearance", 0.0)?.unwrap_or(usual.clearance),
        elbow: number(CMD, p, "elbowCost", 0.0)?.map_or(usual.elbow, |m| m * 1000.0),
        wall: number(CMD, p, "wallCost", 0.0)?.map_or(usual.wall, |m| m * 1000.0),
    };
    let (route, low) = way(s, &mut laid, ends, given, &taste)?;
    let handles = if bool_or(p, "preview", false) { Vec::new() } else { laid.lay(s, &route.points)? };
    let mut out = serde_json::to_value(&route).map_err(|e| EngineError::Other(e.to_string()))?;
    out["altitudeMm"] = json!(low);
    out["handles"] = json!(handles);
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Point,
    Size,
    Altitude,
}

struct RouteM {
    pipe: bool,
    size: Option<Imposed>,
    /// The altitude typed, mm.
    altitude_mm: Option<f64>,
    from: Option<Vec2>,
    ask: Ask,
}

impl RouteM {
    /// The run with the settings DUCTADD or PIPEADD last used.
    fn laid(&self, s: &Session) -> Result<Laid> {
        Ok(if self.pipe {
            let mut p = pipe::pipe_params(s, &s.last_used.pipe, 100.0)?;
            if let Some(Imposed::Round(dn)) = self.size {
                (p.dn_mm, p.imposed) = (dn, true);
            }
            Laid::Pipe(Box::new(p))
        } else {
            let mut p = duct::duct_params(s, &s.last_used.duct, 100.0)?;
            if let Some(size) = self.size {
                size.apply(&mut p);
            }
            Laid::Duct(Box::new(p))
        })
    }

    /// The altitude the settings show, mm: the one typed, else the usual one from the start of the route.
    fn shown_mm(&self, s: &Session) -> f64 {
        let usual = || match (self.pipe, s.doc()) {
            (false, Ok(d)) => usual_duct_low(d, &self.from.map_or(Vec::new(), |f| vec![f, f])),
            _ => USUAL_ALTITUDE_MM,
        };
        self.altitude_mm.unwrap_or_else(usual)
    }

    fn settings(&self, s: &mut Session) -> Result<()> {
        let (wide, tall) = self.laid(s)?.section();
        let altitude = self.shown_mm(s) / 1000.0;
        s.echo(if self.pipe {
            format!("Current settings: Pipe ({}), {wide:.0} x {tall:.0} mm, altitude {altitude:.2} m", s.last_used.pipe.service.name())
        } else {
            format!("Current settings: Duct, {wide:.0} x {tall:.0} mm, altitude {altitude:.2} m")
        });
        Ok(())
    }

    fn typed(&mut self, s: &mut Session, text: &str) -> Result<Step> {
        let wrong = |t: &str| EngineError::Other(t.to_string());
        match std::mem::replace(&mut self.ask, Ask::Point) {
            Ask::Size => {
                self.size = Some(if self.pipe {
                    let dn = text.trim().replace(',', ".").parse::<f64>().ok().filter(|d| (1.0..=2000.0).contains(d));
                    Imposed::Round(dn.ok_or_else(|| wrong("Requires a diameter in millimetres."))?)
                } else {
                    Imposed::parse(text).ok_or_else(|| wrong("Requires a diameter in millimetres, or a size such as 400x250."))?
                });
            }
            Ask::Altitude => {
                let m = text.trim().replace(',', ".").parse::<f64>().ok().filter(|m| (-100.0..=1000.0).contains(m));
                self.altitude_mm = Some(m.ok_or_else(|| wrong("Requires an altitude in metres."))? * 1000.0);
            }
            Ask::Point => {}
        }
        self.settings(s)?;
        Ok(Step::Continue)
    }

    fn point(&mut self, s: &mut Session, p: Vec2) -> Result<Step> {
        s.last_point = p;
        let Some(from) = self.from.filter(|f| !f.near(p, 1e-9)) else {
            self.from = Some(p);
            return Ok(Step::Continue);
        };
        let mut laid = self.laid(s)?;
        // No way: said, and another point or another altitude may be given.
        let (route, low) = match way(s, &mut laid, (from, p), self.altitude_mm, &Taste::default()) {
            Ok(r) => r,
            Err(e) => {
                s.echo(e.to_string());
                return Ok(Step::Continue);
            }
        };
        laid.lay(s, &route.points)?;
        s.echo(format!(
            "Route laid: {:.2} m, {} elbow(s), {} wall(s) gone through, underside at {:.2} m.",
            route.length_mm / 1000.0,
            route.points.len().saturating_sub(2),
            route.walls,
            low / 1000.0
        ));
        if route.no_altitude > 0 {
            s.echo(format!("{} run(s) or unit(s) nearby have no altitude: they were not avoided.", route.no_altitude));
        }
        Ok(Step::Done)
    }
}

impl Interactive for RouteM {
    fn name(&self) -> &'static str {
        "AUTOROUTE"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s)?;
        Ok(Step::Continue)
    }
    fn prompt(&self, s: &Session) -> Prompt {
        match self.ask {
            Ask::Size => Prompt::new("Enter the diameter (mm) or width x height (mm)", Accept::TEXT),
            Ask::Altitude => {
                Prompt::new("Enter the altitude of the underside (m)", Accept::TEXT).default(format!("{:.2}", self.shown_mm(s) / 1000.0))
            }
            Ask::Point => {
                let text = if self.from.is_some() { "Specify the end of the route" } else { "Specify the start of the route" };
                Prompt::new(text, Accept::POINT).kw(&[if self.pipe { "Duct" } else { "Pipe" }, "Size", "Altitude"]).base_opt(self.from)
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Cancel => Ok(Step::Done),
            Input::Enter if self.ask == Ask::Point => Ok(Step::Done),
            Input::Text(t) | Input::Keyword(t) if self.ask != Ask::Point => self.typed(s, &t),
            Input::Point(p) if self.ask == Ask::Point => self.point(s, p),
            Input::Keyword(k) => {
                match k.as_str() {
                    "Size" => self.ask = Ask::Size,
                    "Altitude" => self.ask = Ask::Altitude,
                    _ => {
                        (self.pipe, self.size) = (k == "Pipe", None);
                        s.last_used.route_pipe = self.pipe;
                        self.settings(s)?;
                    }
                }
                Ok(Step::Continue)
            }
            _ => {
                self.ask = Ask::Point;
                Ok(Step::Continue)
            }
        }
    }
}
