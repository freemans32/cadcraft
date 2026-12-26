//! DUCTNOISE: the noise of the units heard in the rooms through the ducts.

use cadcraft_doc::NoiseAsk;
use cadcraft_hvac::{FanKind, Spectrum, dba};
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad};
use crate::{EngineError, Result, Session};

const CMD: &str = "ductnoise";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Duct Noise", run).menu(&["Draw", "HVAC", "Duct Noise"]).params(
        "{fan? (backward|forward|axial: the unit's fan, default backward), fanSpectrum? (8 numbers: the maker's sound power, dB from 63 to 8000 Hz, instead of the estimate), \
         internalPressure? (Pa: what the filters and the coils of the unit lose, on top of the ducts; default 0), \
         silencer? (8 numbers: what a silencer takes off when its own `attenuation` is not typed, dB), reverberation? (s, default 0.5), distance? (m from the nearest terminal, default 1.5), limit? (dB(A)), allLevels? (true: the whole building; default: the current level when there is one)} → \
         {rooms: [{room, name, storey, dba, nr, level (dB by octave), over, terminals: [{duct, unit, power (dB(A), through the duct), own (dB(A), or null), velocity, tooFast}]}], outside, noFan, ductsOnly, silencers, silentSilencers, silentTerminals, silentAccessories, takenBare (the flexible ducts, and those insulated inside that no value is known for, counted as bare steel)}: \
         an estimate. The noise the terminals, the dampers and the boxes make themselves is counted once it is typed in them (`noise` of AIRTERMINALEDIT and DUCTACCESSORYEDIT); \
         silentTerminals and silentAccessories are those without it. ductsOnly: neither the spectrum nor the unit's own loss is given, so the fan is taken to supply the ducts alone and the real noise is higher; \
         noFan: networks that start on a riser, left out without fanSpectrum. The drawing is not changed",
    )]
}

fn number(p: &Value, key: &str, (low, high): (f64, f64)) -> Result<Option<f64>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|x| (low..=high).contains(x)).map(Some).ok_or_else(|| bad(CMD, format!("`{key}` is {low} to {high}"))),
    }
}

fn spectrum(cmd: &str, p: &Value, key: &str) -> Result<Option<Spectrum>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let list: Option<Vec<f64>> =
        v.as_array().map(|a| a.iter().filter_map(Value::as_f64).filter(|x| (0.0..=cadcraft_doc::MAX_NOISE_DB).contains(x)).collect());
    list.and_then(|l| Spectrum::try_from(l).ok()).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is 8 numbers, 0 to 200 dB, from 63 to 8000 Hz")))
}

/// `key`, what an object makes itself or takes off: absent keeps, null clears.
pub(super) fn noise_param(cmd: &str, p: &Value, key: &str) -> Result<Option<Option<Spectrum>>> {
    if p.get(key).is_none() { Ok(None) } else { spectrum(cmd, p, key).map(Some) }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let fan = match p.get("fan").filter(|v| !v.is_null()) {
        None => FanKind::default(),
        Some(v) => v.as_str().and_then(FanKind::parse).ok_or_else(|| bad(CMD, "`fan` is backward, forward or axial"))?,
    };
    let ask = NoiseAsk {
        fan,
        fan_spectrum: spectrum(CMD, p, "fanSpectrum")?,
        internal_pa: number(p, "internalPressure", (0.0, 5000.0))?.unwrap_or(0.0),
        silencer: spectrum(CMD, p, "silencer")?,
        reverberation_s: number(p, "reverberation", (0.1, 20.0))?.unwrap_or(0.5),
        distance_m: number(p, "distance", (0.1, 100.0))?.unwrap_or(1.5),
    };
    let limit = number(p, "limit", (0.0, 120.0))?;
    let scope = Scope::of(CMD, s, p)?;
    let d = s.doc()?;
    let mut n = d.duct_noise(&ask).map_err(|e| EngineError::Other(e.to_string()))?;
    // A network is heard whole, on every level it serves: only what is told is chosen.
    n.rooms.retain(|r| scope.has(d, r.room));
    for list in [&mut n.outside, &mut n.silent_silencers, &mut n.silent_terminals, &mut n.silent_accessories, &mut n.taken_bare] {
        list.retain(|h| scope.has(d, *h));
    }
    let hex = |l: &[cadcraft_doc::Handle]| l.iter().map(|h| h.hex()).collect::<Vec<_>>();
    let rooms: Vec<Value> = n
        .rooms
        .iter()
        .map(|r| {
            let terminals: Vec<Value> = r
                .terminals
                .iter()
                .map(|t| {
                    let power = dba(&t.power);
                    // Air as loud as what comes from the fan: the network is not what to look at, the speed is.
                    json!({ "duct": t.duct.hex(), "unit": t.unit.hex(), "power": power, "own": t.own.as_ref().map(dba), "velocity": t.velocity, "tooFast": t.air_db >= power })
                })
                .collect();
            let over = limit.is_some_and(|l| r.dba > l);
            json!({ "room": r.room.hex(), "name": r.name, "storey": d.level_name(r.room), "dba": r.dba, "nr": r.nr, "level": r.level, "over": over, "terminals": terminals })
        })
        .collect();
    let heard = rooms.len();
    let r = json!({
        "rooms": rooms, "outside": hex(&n.outside), "noFan": n.no_fan, "ductsOnly": ask.fan_spectrum.is_none() && ask.internal_pa == 0.0,
        "silencers": n.silencers, "silentSilencers": hex(&n.silent_silencers),
        "silentTerminals": hex(&n.silent_terminals), "silentAccessories": hex(&n.silent_accessories), "takenBare": hex(&n.taken_bare),
    });
    Ok(scope.told(s, heard, r))
}
