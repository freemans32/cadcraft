//! SPRINKLERS puts sprinklers in the rooms; SPRINKLERCHECK says what is wrong with the ones drawn.

use cadcraft_doc::{DeviceKind, DeviceParams, FireHazard, Handle, HvacUnits, SprinklerRule};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{EngineError, Result, Session};

/// Said with every result: nobody should take the figures for the standard's.
const CONFIRM: &str = "The distances are the usual ones, to confirm with NF EN 12845; beams, ducts and storage in the way of the spray are not seen.";
/// The most rooms' faults written at the command line.
const MAX_LINES: usize = 40;

macro_rules! ask {
    ($then:literal) => {
        concat!(
            "{hazard? (light|ordinary|high: gives the usual limits, to confirm with NF EN 12845; default: the last one used), area? (m² a sprinkler covers at the most), \
             spacing? (m from one to the next at the most), least? (m from one to the next at the least), rooms? ([handle]: these rooms only), allLevels? (true: the whole building; default: the current level when there is one)} → ",
            $then
        )
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("sprinklers", "Place Sprinklers", run_place).menu(&["Draw", "HVAC", "Place Sprinklers"]).params(ask!(
            "{created: [handle], rule, rooms: [{handle, name, sprinklers, state: placed|has (sprinklers already, left)|tooLarge}], note}: sprinklers square to the longest wall of each room, the fewest that keep the limits; the network is not drawn"
        )),
        CommandSpec::new("sprinklercheck", "Check Sprinklers", run_check).menu(&["Draw", "HVAC", "Check Sprinklers"]).params(ask!(
            "{rooms: [{handle, space, areaM2, sprinklers, farthestM, ok, warnings}], rule, problems, note}: the area and the distances of the sprinklers drawn in each room"
        )),
    ]
}

/// The rule asked for, kept for the next time, and the rooms.
fn asked(s: &mut Session, cmd: &str, p: &Value) -> Result<(SprinklerRule, Vec<Handle>)> {
    reject_unknown_params(cmd, p, &["hazard", "area", "spacing", "least", "rooms", "allLevels"])?;
    let number = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    };
    let mut rule = match str_param(p, "hazard") {
        Some(h) => SprinklerRule::of(FireHazard::parse(h).ok_or_else(|| bad(cmd, "`hazard` is light, ordinary or high"))?),
        None => s.last_used.sprinkler,
    };
    rule.area_m2 = number("area")?.unwrap_or(rule.area_m2);
    rule.spacing_m = number("spacing")?.unwrap_or(rule.spacing_m);
    rule.least_m = number("least")?.unwrap_or(rule.least_m);
    if !rule.is_usable() {
        return Err(bad(cmd, "`area` is 1 to 50 m², `spacing` 1 to 10 m and `least` no more than `spacing`"));
    }
    let rooms = match p.get("rooms") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => {
            let list = v.as_array().filter(|l| !l.is_empty()).ok_or_else(|| bad(cmd, "`rooms` must be a list of handles"))?;
            list.iter().map(|h| h.as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(cmd, "`rooms` must be handles"))).collect::<Result<_>>()?
        }
    };
    s.last_used.sprinkler = rule;
    Ok((rule, rooms))
}

fn no_room(s: &mut Session) -> Result<()> {
    let away = s.doc()?.only_attached_holds(&[cadcraft_doc::SPACE_APP]);
    s.echo(if away { super::IN_THE_STOREYS } else { "No room: draw the rooms with Space (Draw > HVAC > Space)." });
    Ok(())
}

fn run_place(s: &mut Session, p: &Value) -> Result<Value> {
    let (rule, only) = asked(s, "sprinklers", p)?;
    let units = HvacUnits::of(s.doc()?);
    let scope = Scope::of("sprinklers", s, p)?;
    let d = s.doc()?;
    let mut rooms = d.sprinkler_spots(&rule, &only);
    rooms.retain(|r| !only.is_empty() || scope.has(d, r.room));
    let space = s.space();
    let (mut created, mut out) = (Vec::new(), Vec::new());
    for r in &rooms {
        // No tag: a room has dozens of them.
        let mut head = DeviceParams::new(DeviceKind::Sprinkler, "", units);
        head.height_mm = r.ceiling_mm.unwrap_or(head.height_mm);
        let common = s.common_beside(r.room);
        for at in &r.spots {
            created.push(s.doc_mut()?.add_device(&space, common.clone(), &head, *at, 0.0).map_err(|e| EngineError::Other(e.to_string()))?.hex());
        }
        let state = if r.has {
            s.echo(format!("{}: it has sprinklers already, left as they are", r.name));
            "has"
        } else if r.too_large {
            s.echo(format!("{}: too large to be filled in one go, split it", r.name));
            "tooLarge"
        } else {
            "placed"
        };
        out.push(json!({ "handle": r.room.hex(), "name": r.name, "sprinklers": r.spots.len(), "state": state }));
    }
    if rooms.is_empty() {
        no_room(s)?;
    } else {
        s.echo(format!("Sprinklers placed: {} in {} rooms", created.len(), rooms.iter().filter(|r| !r.spots.is_empty()).count()));
        s.echo(CONFIRM);
    }
    let n = created.len();
    Ok(scope.told(s, n, json!({ "created": created, "rule": rule, "rooms": out, "note": CONFIRM })))
}

fn run_check(s: &mut Session, p: &Value) -> Result<Value> {
    let (rule, only) = asked(s, "sprinklercheck", p)?;
    let scope = Scope::of("sprinklercheck", s, p)?;
    let d = s.doc()?;
    let mut rooms = d.sprinkler_reports(&rule, &only);
    rooms.retain(|r| !only.is_empty() || Handle::parse_hex(&r.handle).is_some_and(|h| scope.has(d, h)));
    let problems = rooms.iter().filter(|r| !r.ok).count();
    if rooms.is_empty() {
        no_room(s)?;
    } else {
        let lines: Vec<&String> = rooms.iter().flat_map(|r| &r.warnings).collect();
        for w in lines.iter().take(MAX_LINES) {
            s.echo((*w).clone());
        }
        if lines.len() > MAX_LINES {
            s.echo(format!("… and {} more", lines.len() - MAX_LINES));
        }
        s.echo(format!("Sprinklers: {problems} room(s) to correct of {}", rooms.len()));
        s.echo(CONFIRM);
    }
    Ok(scope.told(s, rooms.len(), json!({ "rooms": rooms, "rule": rule, "problems": problems, "note": CONFIRM })))
}
