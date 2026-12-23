//! NORTH: the direction of the north on the plan, kept in the drawing's `$NORTHDIRECTION`: the angle, counter-clockwise, from the +y axis of
//! the world to the north (0: the north is up, 180°: down, 90°: to the left).

use std::f64::consts::TAU;

use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, point_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "north";
const KEY: &str = "NORTHDIRECTION";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("north", "North Direction", run)
            .params("{angle? (degrees, counter-clockwise from the +y axis: 0 north up, 180 north down), from? [x, y] and to? [x, y] (a point of the south and one to the north)} → {angle (degrees)}; no parameter gives the value")
            .interactive(|_| Ok(Box::new(NorthM { from: None }))),
    ]
}

/// The north of the drawing, radians counter-clockwise from the +y axis (0 when it says nothing).
pub fn north_of(d: &cadcraft_doc::Drawing) -> f64 {
    let v = d.header.f64(KEY, 0.0);
    if v.is_finite() { v } else { 0.0 }
}

fn degrees(a: f64) -> f64 {
    // -180 to 180 and clean of rounding noise.
    let d = (a.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
    (d * 1e6).round() / 1e6
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    super::reject_unknown_params(CMD, p, &["angle", "from", "to"])?;
    // A point given but not readable is an error, not "no point".
    for key in ["from", "to"] {
        if p.get(key).is_some_and(|v| !v.is_null()) && point_param(p, key).is_none() {
            return Err(bad(CMD, format!("`{key}` must be a point [x, y]")));
        }
    }
    let angle = match (p.get("angle").filter(|v| !v.is_null()), point_param(p, "from"), point_param(p, "to")) {
        (Some(a), None, None) => Some(a.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(CMD, "`angle` must be a finite number of degrees"))?.to_radians()),
        (None, Some(a), Some(b)) => {
            let v = b - a;
            if !(v.x.is_finite() && v.y.is_finite()) || v.len() < 1e-9 {
                return Err(bad(CMD, "`from` and `to` must be two different points"));
            }
            Some((-v.x).atan2(v.y))
        }
        (None, None, None) => None,
        _ => return Err(bad(CMD, "give `angle`, or `from` and `to`, not both")),
    };
    if let Some(a) = angle {
        s.doc_mut()?.header.set_f64(KEY, a.rem_euclid(TAU).min(TAU));
    }
    let d = degrees(north_of(s.doc()?));
    if angle.is_some() {
        s.echo(format!("North is {d:.1} degrees from the up direction of the plan."));
    }
    Ok(json!({ "angle": d }))
}

/// Two points, from the south to the north, or an angle.
struct NorthM {
    from: Option<Vec2>,
}

impl Interactive for NorthM {
    fn name(&self) -> &'static str {
        "NORTH"
    }
    fn begin(&mut self, _s: &mut Session) -> Result<Step> {
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        let accept = Accept { point: true, number: true, text: false, select: false, enter: true };
        if self.from.is_some() { Prompt::new("Specify a point to the north", Accept::POINT) } else { Prompt::new("Specify a point to the south, or an angle", accept) }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.from, i) {
            (None, Input::Point(p)) => {
                self.from = Some(p);
                Ok(Step::Continue)
            }
            (None, Input::Text(t)) => {
                let a: f64 = t.trim().replace(',', ".").parse().map_err(|_| bad(CMD, "type an angle in degrees, or pick a point"))?;
                run(s, &json!({ "angle": a }))?;
                Ok(Step::Done)
            }
            (Some(a), Input::Point(b)) => {
                run(s, &json!({ "from": [a.x, a.y], "to": [b.x, b.y] }))?;
                Ok(Step::Done)
            }
            (_, Input::Cancel) => Ok(Step::Cancel),
            _ => Ok(Step::Done),
        }
    }
}

