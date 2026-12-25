//! The noise of the units heard in the rooms, through the ducts as they are drawn (`cadcraft_hvac::terminal_powers`).

use cadcraft_geom::{Vec2, point_in_polygon};
use cadcraft_hvac::{
    DesignCriteria, DuctSize, DuctWall, FanKind, LINING_MM, Room, SILENCE, Spectrum, air_noise, dba, fan_power, lining_loss_per_m, noise_rating,
    room_level, size_network, terminal_powers, together,
};

use super::run_heights::section;
use super::{DuctShape, InsulationSide, accessory_of, ahu_of, air_terminal_of, invalid};
use crate::{Drawing, Handle, Result};

/// The most a band of a noise may be, dB.
pub const MAX_NOISE_DB: f64 = 200.0;

/// What the noise is worked out with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseAsk {
    pub fan: FanKind,
    /// The maker's spectrum of the unit, dB by octave band from 63 Hz, instead of the estimate.
    pub fan_spectrum: Option<Spectrum>,
    /// What the filters, the coils and the casing of the unit lose, Pa: the fan gives it on top of what the ducts lose.
    pub internal_pa: f64,
    /// What a silencer takes off when its own is not typed; with neither, it counts for nothing.
    pub silencer: Option<Spectrum>,
    pub reverberation_s: f64,
    pub distance_m: f64,
}

/// The noise a terminal or an accessory makes itself, or takes off, as its maker's sheet gives it.
pub(super) fn check_noise(noise: Option<Spectrum>) -> Result<()> {
    if noise.is_some_and(|n| !n.iter().all(|x| (0.0..=MAX_NOISE_DB).contains(x))) {
        return Err(invalid(format!("The noise of an object is 8 numbers, 0 to {MAX_NOISE_DB} dB, from 63 to 8000 Hz.")));
    }
    Ok(())
}

/// A terminal and the noise that comes out of it.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalNoise {
    pub duct: Handle,
    pub unit: Handle,
    /// What comes through the duct, and what the terminal makes itself when its sheet was typed.
    pub power: Spectrum,
    pub own: Option<Spectrum>,
    /// The noise the air makes in the last run, dB: near the power or above it, the run is too fast.
    pub air_db: f64,
    pub velocity: f64,
}

/// A room and the noise in it.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomNoise {
    pub room: Handle,
    pub name: String,
    pub level: Spectrum,
    pub dba: f64,
    pub nr: f64,
    pub terminals: Vec<TerminalNoise>,
}

/// The noise of a drawing, and what it could not count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DuctNoise {
    pub rooms: Vec<RoomNoise>,
    /// The terminals in no room.
    pub outside: Vec<Handle>,
    /// The networks without a unit (they start on a riser): left out unless the maker's spectrum is given.
    pub no_fan: usize,
    pub silencers: usize,
    /// Those that count for nothing.
    pub silent_silencers: Vec<Handle>,
    /// The terminals, and the dampers and boxes on the ducts, whose own noise is not typed: it is not counted.
    pub silent_terminals: Vec<Handle>,
    pub silent_accessories: Vec<Handle>,
    /// The flexible and the insulated ducts counted as bare ones, for want of values: they take off more.
    pub taken_bare: Vec<Handle>,
}

/// What a duct has against noise.
fn wall(p: &super::DuctParams) -> DuctWall {
    match p.insulation {
        Some(i) if i.side == InsulationSide::Outside => DuctWall::Wrapped,
        Some(i) if i.thickness_mm >= LINING_MM => DuctWall::Lined,
        _ => DuctWall::Bare,
    }
}

impl Drawing {
    pub fn duct_noise(&self, ask: &NoiseAsk) -> Result<DuctNoise> {
        let bad = |e: cadcraft_hvac::HvacError| invalid(e.to_string());
        let mut out = DuctNoise::default();
        let rooms = self.rooms_in_plan();
        let mut heard: Vec<Vec<TerminalNoise>> = vec![Vec::new(); rooms.len()];
        for net in self.duct_networks()? {
            if net.network.segments.is_empty() {
                continue;
            }
            let report = size_network(&net.network, &DesignCriteria::default()).map_err(bad)?;
            let unit = self.entity(net.ahu).and_then(|e| ahu_of(e));
            let fan = match (ask.fan_spectrum, &unit) {
                (Some(s), _) => s,
                (None, None) => {
                    out.no_fan += 1;
                    continue;
                }
                (None, Some(_)) => {
                    fan_power(ask.fan, report.total_flow_m3h, (report.required_pressure_pa + ask.internal_pa).max(1.0)).map_err(bad)?
                }
            };
            // As they are drawn, not as they would be sized.
            let ducts: Vec<_> = net.ducts.iter().map(|h| self.duct_ends(*h)).collect();
            let sizes: Vec<(DuctSize, DuctWall)> = ducts
                .iter()
                .zip(&report.segments)
                .map(|(d, r)| {
                    let Some((p, ..)) = d else { return (DuctSize::Round(r.diameter_mm), DuctWall::Bare) };
                    let (w, h) = section(p);
                    (if p.shape == DuctShape::Round { DuctSize::Round(w) } else { DuctSize::Rect(w, h) }, wall(p))
                })
                .collect();
            for ((h, d), (size, wall)) in net.ducts.iter().zip(&ducts).zip(&sizes) {
                let Some((p, ..)) = d else { continue };
                let known = *wall == DuctWall::Lined && matches!(*size, DuctSize::Rect(w, h) if lining_loss_per_m(w, h).is_some());
                // Wool round a round duct changes next to nothing of what it carries.
                let lined = p.insulation.is_some_and(|i| i.side == InsulationSide::Inside);
                if p.flexible || (lined && !known) {
                    out.taken_bare.push(*h);
                }
            }
            let mut extra = vec![[0.0; 8]; sizes.len()];
            for (h, k) in &net.silencers {
                let takes = self.entity(*h).and_then(|e| accessory_of(e)).and_then(|a| a.attenuation_db).or(ask.silencer);
                if takes.is_none() {
                    out.silent_silencers.push(*h);
                }
                out.silencers += 1;
                if let (Some(x), Some(s)) = (extra.get_mut(*k), takes) {
                    for (a, b) in x.iter_mut().zip(s) {
                        *a += b;
                    }
                }
            }
            let mut made = vec![SILENCE; sizes.len()];
            for (h, k) in &net.on_segments {
                let Some(a) = self.entity(*h).and_then(|e| accessory_of(e)) else { continue };
                match (a.noise_db, made.get_mut(*k)) {
                    (Some(n), Some(m)) => *m = together(m, &n),
                    _ if a.kind.is_noisy() => out.silent_accessories.push(*h),
                    _ => {}
                }
            }
            for (k, power) in terminal_powers(&net.network, &report, &sizes, &extra, &made, &fan).map_err(bad)? {
                let (Some(duct), Some(size), Some(r)) = (net.ducts.get(k).copied(), sizes.get(k).map(|s| s.0), report.segments.get(k)) else {
                    continue;
                };
                let velocity = r.flow_m3h / 3600.0 / size.area_m2().max(1e-9);
                let terminal = net.terminals.get(k).copied().flatten();
                let own = terminal.and_then(|h| self.entity(h)).and_then(|e| air_terminal_of(e)).map(|t| t.model.noise_db);
                if let (Some(None), Some(h)) = (own, terminal) {
                    out.silent_terminals.push(h);
                }
                let noise = TerminalNoise { duct, unit: net.ahu, power, own: own.flatten(), air_db: air_noise(velocity, size.area_m2()), velocity };
                let end = ducts.get(k).and_then(Option::as_ref).map(|d| if net.entered_at_end.get(k).copied().unwrap_or(false) { d.1 } else { d.2 });
                match end.and_then(|p| self.room_of(&rooms, duct, p)).and_then(|i| heard.get_mut(i)) {
                    Some(list) => list.push(noise),
                    None => out.outside.push(duct),
                }
            }
        }
        for ((h, p, _), terminals) in rooms.iter().zip(heard).filter(|x| !x.1.is_empty()) {
            let height = p.options.ceiling_height_m.unwrap_or_else(|| p.usual_ceiling_height_m());
            let room = Room { volume_m3: p.area_m2() * height, reverberation_s: ask.reverberation_s, distance_m: ask.distance_m };
            let powers: Vec<Spectrum> = terminals.iter().map(|t| t.own.map_or(t.power, |o| together(&t.power, &o))).collect();
            let level = room_level(&powers, &room).map_err(bad)?;
            out.rooms.push(RoomNoise { room: *h, name: p.name.clone(), level, dba: dba(&level), nr: noise_rating(&level), terminals });
        }
        // The loudest first.
        out.rooms.sort_by(|a, b| b.dba.total_cmp(&a.dba));
        Ok(out)
    }

    /// The room `p` is in, on the storey of `of`.
    fn room_of(&self, rooms: &[(Handle, super::SpaceParams, Vec<Vec2>)], of: Handle, p: Vec2) -> Option<usize> {
        let level = |h: Handle| self.entity(h).and_then(|e| crate::level_of(e));
        let own = level(of);
        rooms.iter().position(|r| point_in_polygon(&r.2, p) && crate::same_level(own.as_deref(), level(r.0).as_deref()))
    }
}
