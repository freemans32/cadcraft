//! ELEVATORADD and ELEVATOREDIT: a lift with its shaft (`cadcraft_doc::ElevatorParams`).

use cadcraft_doc::{ElevatorParams, Handle, HvacUnits, LiftDoor, elevator_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::design::{doc_err, flag, next_name, number};
use super::{CommandSpec, bad, point_req, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const MAX_EDITED: usize = 1000;
const LOAD_KG: f64 = 630.0;

/// What both commands take.
macro_rules! settings_doc {
    () => {
        "name?, car? (\"1100x1400\": width x depth inside, mm), carHeight? (mm), door? (clear width, mm), doorHeight? (mm), doorType?: side|centre, \
         through? (true: doors at both ends), counterweight?: left|right (as one goes in), shaft? (\"1600x1750\": inside, mm), pit? (mm), headroom? (mm, from the highest floor), elevation? (m, the lowest floor served, \
         on its level), travel? (m, up to the highest floor), stops?, showLabel?, labelHeight? (mm)"
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("elevatoradd", "Lift", run_add)
            .menu(&["Draw", "Architecture", "Lift"])
            .params(concat!(
                "{at ([x, y]: the middle of the landing door, on the inner face of the shaft), angle? (degrees: the way into the shaft), load? (kg, default 630: the usual car, \
                 door and shaft for that load, to be confirmed with the maker's drawing), ",
                settings_doc!(),
                "} → {handle, persons, wheelchair, shaft: [width, depth]}. Without travel and stops, the storeys of the drawing from the current one up"
            ))
            .interactive(|s| {
                let load_kg = if s.last_used.lift_kg > 0.0 { s.last_used.lift_kg } else { LOAD_KG };
                Ok(Box::new(LiftM { load_kg, at: None, asking: false }))
            }),
        CommandSpec::new("elevatoredit", "Edit Lift", run_edit)
            .params(concat!("{handle | handles, load? (kg: the car, the door and the shaft stay), ", settings_doc!(), "} → {changed}")),
    ]
}

/// Two sizes typed as "1100x1400", mm.
fn sides(p: &Value, cmd: &str, key: &str) -> Result<Option<(f64, f64)>> {
    let Some(t) = str_param(p, key) else {
        return if p.get(key).is_none_or(Value::is_null) { Ok(None) } else { Err(bad(cmd, format!("`{key}` is a size such as 1100x1400 (mm)"))) };
    };
    let (w, d) = t.split_once(['x', 'X', '×', '*']).ok_or_else(|| bad(cmd, format!("`{key}` is a size such as 1100x1400 (mm)")))?;
    let side = |v: &str| super::design::parse_number(v).ok_or_else(|| bad(cmd, format!("`{key}` is a size such as 1100x1400 (mm)")));
    Ok(Some((side(w)?, side(d)?)))
}

fn settings(cmd: &str, p: &Value, e: &mut ElevatorParams) -> Result<()> {
    if let Some(n) = str_param(p, "name") {
        e.name = n.trim().to_string();
    }
    let new_car = sides(p, cmd, "car")?;
    if let Some((w, d)) = new_car {
        (e.car_width_mm, e.car_depth_mm) = (w, d);
    }
    if let Some((w, d)) = sides(p, cmd, "shaft")? {
        (e.shaft_width_mm, e.shaft_depth_mm) = (w, d);
    }
    for (key, scale, v) in [
        ("carHeight", 1.0, &mut e.car_height_mm),
        ("door", 1.0, &mut e.door_mm),
        ("doorHeight", 1.0, &mut e.door_height_mm),
        ("pit", 1.0, &mut e.pit_mm),
        ("headroom", 1.0, &mut e.headroom_mm),
        ("elevation", 1000.0, &mut e.elevation_mm),
        ("travel", 1000.0, &mut e.travel_mm),
        ("labelHeight", 1.0, &mut e.label_height_mm),
    ] {
        if let Some(n) = number(cmd, p, key)? {
            *v = n * scale;
        }
    }
    if e.door_height_mm > e.car_height_mm {
        if p.get("doorHeight").is_some_and(|v| !v.is_null()) {
            return Err(bad(cmd, "the door is no higher than the car"));
        }
        // A lower car has a lower door.
        e.door_height_mm = e.car_height_mm;
    }
    if let Some(n) = number(cmd, p, "stops")? {
        if n.fract() != 0.0 || !(0.0..=1.0e6).contains(&n) {
            return Err(bad(cmd, "`stops` is a whole number"));
        }
        e.stops = n as usize;
    }
    if let Some(t) = str_param(p, "doorType") {
        e.door = LiftDoor::parse(t).ok_or_else(|| bad(cmd, "`doorType` is side or centre"))?;
    }
    e.weight_right = match str_param(p, "counterweight") {
        None => e.weight_right,
        Some("left") => false,
        Some("right") => true,
        Some(_) => return Err(bad(cmd, "`counterweight` is left or right")),
    };
    e.through = flag(cmd, p, "through")?.unwrap_or(e.through);
    e.show_label = flag(cmd, p, "showLabel")?.unwrap_or(e.show_label);
    Ok(())
}

/// A lift for this load that serves the storeys of the drawing.
fn usual(s: &Session, load_kg: f64) -> Result<ElevatorParams> {
    let name = next_name(s, "ASC", |e| elevator_of(e).map(|p| p.name))?;
    let d = s.doc()?;
    let mut e = ElevatorParams::new(&name, load_kg, HvacUnits::of(d));
    if let Some((travel, stops)) = d.storeys_above() {
        (e.travel_mm, e.stops) = (travel, stops);
        if d.current_level().is_none() {
            // It is on no level: its height is that of the lowest one it serves.
            e.elevation_mm = d.levels.iter().map(|l| l.elevation_mm).fold(f64::INFINITY, f64::min);
        }
    }
    Ok(e)
}

fn add(s: &mut Session, e: &ElevatorParams, at: Vec2, angle: f64) -> Result<Handle> {
    let (space, common) = (s.space(), s.current_common());
    s.doc_mut()?.add_elevator(&space, common, e, at, angle).map_err(doc_err)
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "elevatoradd";
    let at = point_req(CMD, p, "at")?;
    let mut e = usual(s, number(CMD, p, "load")?.unwrap_or(LOAD_KG))?;
    let own = (e.shaft_width_mm - e.car_width_mm, e.shaft_depth_mm - e.car_depth_mm);
    settings(CMD, p, &mut e)?;
    // Another car keeps the room round it, unless the shaft was given too.
    if p.get("shaft").is_none_or(Value::is_null) {
        (e.shaft_width_mm, e.shaft_depth_mm) = (e.car_width_mm + own.0, e.car_depth_mm + own.1);
    }
    let angle = number(CMD, p, "angle")?.unwrap_or(0.0).to_radians();
    let h = add(s, &e, at, angle)?;
    Ok(json!({ "handle": h.hex(), "persons": e.persons(), "wheelchair": e.wheelchair(), "shaft": [e.shaft_width_mm, e.shaft_depth_mm] }))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "elevatoredit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(bad(CMD, format!("select 1 to {MAX_EDITED} lifts")));
    }
    let mut next = Vec::with_capacity(hs.len());
    for h in hs {
        let mut e = s.doc()?.entity(h).and_then(|e| elevator_of(e)).ok_or_else(|| bad(CMD, "select lifts only"))?;
        e.load_kg = number(CMD, p, "load")?.unwrap_or(e.load_kg);
        settings(CMD, p, &mut e)?;
        e.validate().map_err(doc_err)?;
        next.push((h, e));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, e) in &next {
        d.regenerate_elevator(*h, e).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

struct LiftM {
    load_kg: f64,
    at: Option<Vec2>,
    asking: bool,
}

impl Interactive for LiftM {
    fn name(&self) -> &'static str {
        "ELEVATORADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        let e = usual(s, self.load_kg)?;
        s.echo(format!(
            "Lift of {:.0} kg: car {:.0} x {:.0} mm, shaft {:.0} x {:.0} mm (confirm it with the maker's drawing)",
            e.load_kg, e.car_width_mm, e.car_depth_mm, e.shaft_width_mm, e.shaft_depth_mm
        ));
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.at {
            _ if self.asking => Prompt::new("Enter the load (kg)", Accept::NUMBER).default(format!("{:.0}", self.load_kg)),
            None => Prompt::new("Specify the middle of the landing door, on the inner face of the shaft", Accept::POINT).kw(&["Load"]),
            at => Prompt::new("Specify a point on the side of the shaft", Accept::POINT).base_opt(at),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Text(t) | Input::Keyword(t) if self.asking => {
                self.asking = false;
                match super::design::parse_number(&t).filter(|v| (50.0..=20_000.0).contains(v)) {
                    Some(v) => {
                        self.load_kg = v;
                        s.last_used.lift_kg = v;
                        self.begin(s)
                    }
                    None => {
                        s.echo("Requires a load of 50 to 20000 kg.");
                        Ok(Step::Continue)
                    }
                }
            }
            Input::Keyword(_) => {
                self.asking = true;
                Ok(Step::Continue)
            }
            Input::Point(p) => {
                let Some(at) = self.at.filter(|a| !a.near(p, 1e-9)) else {
                    self.at = Some(p);
                    return Ok(Step::Continue);
                };
                let e = usual(s, self.load_kg)?;
                add(s, &e, at, (p - at).angle())?;
                s.echo(format!("Lift {}: {} persons, {} floors, {:.2} m", e.name, e.persons(), e.stops, e.travel_mm / 1000.0));
                Ok(Step::Done)
            }
            Input::Enter if self.asking => {
                self.asking = false;
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        let (at, angle) = match self.at {
            Some(at) if !at.near(c, 1e-9) => (at, (c - at).angle()),
            _ => (c, 0.0),
        };
        let Ok(mut e) = usual(s, self.load_kg) else { return Vec::new() };
        e.show_label = false;
        e.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, angle)).unwrap_or_default()
    }
}
