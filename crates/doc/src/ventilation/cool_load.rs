//! The cooling load of each cooled room, hour by hour on a clear day of the month chosen: the sun through its windows by the way they face,
//! the heat through its walls and roof (sol-air temperature), its occupants, lighting and equipment, and its fresh air, sensible and latent;
//! the peak of each room (to choose its indoor unit) and that of the building (the largest hourly sum, to choose the outdoor unit).
//!
//! The sun is worked out from the position of the sun (Cooper's declination, solar time) and a clear sky after Hottel (1976) for the beam
//! and Liu and Jordan (1960) for the diffuse part. Hours are solar hours (French summer time is about two hours ahead). The U values are
//! those of the heating load ([`super::HeatLoadSettings::coefficients`]).

use std::f64::consts::PI;

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::heat_load::{Hole, Walls};
use super::{AIR_HEAT, Glazing, HeatLoadSettings, OpeningHeat, invalid};
use crate::{Handle, Result};

/// The latent heat of the water of 1 m³/h of air, W per g/kg: 1.2 kg/m³ × 2500 kJ/kg / 3600.
pub const AIR_LATENT: f64 = 0.83;

/// The first and the last hour worked out (solar time).
pub const FIRST_HOUR: u32 = 7;
pub const LAST_HOUR: u32 = 20;

/// The sun protection of the windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shading {
    #[default]
    None,
    /// A blind inside.
    Inner,
    /// A blind or shutter outside, or a sun shade.
    Outer,
}

impl Shading {
    pub const ALL: [Shading; 3] = [Shading::None, Shading::Inner, Shading::Outer];

    /// The share of the sun it lets through: an estimate, to check against the product.
    pub fn factor(self) -> f64 {
        match self {
            Shading::None => 1.0,
            Shading::Inner => 0.65,
            Shading::Outer => 0.25,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Shading::None => "none",
            Shading::Inner => "inner",
            Shading::Outer => "outer",
        }
    }

    pub fn parse(t: &str) -> Option<Shading> {
        Shading::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(t.trim()))
    }
}

/// The solar factor g of a glazing alone: an estimate of its usual order, to check against the product.
pub fn glazing_g(g: Glazing) -> f64 {
    match g {
        Glazing::Single => 0.85,
        Glazing::DoubleOld => 0.75,
        Glazing::DoubleLowE => 0.63,
        Glazing::DoubleArgon => 0.6,
        Glazing::TripleArgon => 0.5,
    }
}

/// The outdoor temperature at the hottest hour until the user gives that of the site, °C.
const SUPPOSED_OUTDOOR_C: f64 = 32.0;

/// What the indoor units proposed for the rooms are fed with: refrigerant, or water (fan coils) in two or four pipes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnitFluid {
    #[default]
    Refrigerant,
    TwoPipes,
    FourPipes,
}

impl UnitFluid {
    pub const ALL: [UnitFluid; 3] = [UnitFluid::Refrigerant, UnitFluid::TwoPipes, UnitFluid::FourPipes];

    pub fn name(self) -> &'static str {
        match self {
            UnitFluid::Refrigerant => "refrigerant",
            UnitFluid::TwoPipes => "twoPipes",
            UnitFluid::FourPipes => "fourPipes",
        }
    }

    pub fn parse(text: &str) -> Option<UnitFluid> {
        UnitFluid::ALL.into_iter().find(|f| f.name().eq_ignore_ascii_case(text.trim()))
    }

    /// The kind of the group outdoors that feeds them.
    pub fn outdoor_kind(self) -> super::EquipmentKind {
        if self == UnitFluid::Refrigerant { super::EquipmentKind::SplitOutdoor } else { super::EquipmentKind::Chiller }
    }
}

/// What the cooling load is worked out with, past the walls the heating load has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CoolingSettings {
    /// The site's latitude, degrees north.
    pub latitude_deg: f64,
    /// The direction of north on the plan, degrees counter-clockwise from the x axis (90: up).
    pub north_deg: f64,
    /// Whether `north_deg` was given: when not, the north is the drawing's (`$NORTHDIRECTION`).
    pub north_typed: bool,
    /// The month worked out, 1 to 12 (its 21st day).
    pub month: u32,
    /// The outdoor temperature at the hottest hour, °C, and how much cooler it is at night, K.
    pub outdoor_max_c: f64,
    /// Whether the user gave that temperature.
    pub outdoor_chosen: bool,
    pub daily_range_k: f64,
    /// The outdoor relative humidity at the hottest hour, and that kept inside, 0 to 1.
    pub outdoor_rh: f64,
    pub inside_rh: f64,
    /// The solar factor of the windows with their protection; `None`: that of the glazing times that of the protection.
    pub solar_factor: Option<f64>,
    pub shading: Shading,
    /// The share of the sun the outer walls and roof absorb (0.4 light, 0.6 medium, 0.8 dark).
    pub absorptance: f64,
    /// What each occupant gives off, W, sensible and latent (office work).
    pub person_sensible_w: f64,
    pub person_latent_w: f64,
    /// The lighting and the equipment, W/m².
    pub lighting_w_m2: f64,
    pub equipment_w_m2: f64,
    /// The hours the rooms are occupied (solar time), from and to.
    pub occupied_from: u32,
    pub occupied_to: u32,
    /// The share of the sun through the windows that becomes load at once (1: none stored by the structure, the prudent value).
    pub storage: f64,
    /// The kind of indoor unit proposed for each room.
    pub unit_kind: super::EquipmentKind,
    /// What the units proposed are fed with.
    pub unit_fluid: UnitFluid,
}

impl Default for CoolingSettings {
    fn default() -> Self {
        CoolingSettings {
            latitude_deg: 45.0,
            north_deg: 90.0,
            north_typed: false,
            month: 7,
            outdoor_max_c: SUPPOSED_OUTDOOR_C,
            outdoor_chosen: false,
            daily_range_k: 10.0,
            outdoor_rh: 0.4,
            inside_rh: 0.5,
            solar_factor: None,
            shading: Shading::None,
            absorptance: 0.6,
            person_sensible_w: 75.0,
            person_latent_w: 55.0,
            lighting_w_m2: 8.0,
            equipment_w_m2: 10.0,
            occupied_from: 8,
            occupied_to: 18,
            storage: 1.0,
            unit_kind: super::EquipmentKind::Cassette,
            unit_fluid: UnitFluid::Refrigerant,
        }
    }
}

impl CoolingSettings {
    /// Whether the outdoor temperature is still the one supposed at the start.
    pub fn outdoor_supposed(&self) -> bool {
        !self.outdoor_chosen && self.outdoor_max_c == SUPPOSED_OUTDOOR_C
    }

    pub fn validate(&self) -> Result<()> {
        let within = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        let ok = within(self.latitude_deg, -66.0, 66.0)
            && within(self.north_deg, -360.0, 360.0)
            && (1..=12).contains(&self.month)
            && within(self.outdoor_max_c, 0.0, 55.0)
            && within(self.daily_range_k, 0.0, 30.0)
            && within(self.outdoor_rh, 0.0, 1.0)
            && within(self.inside_rh, 0.0, 1.0)
            && self.solar_factor.is_none_or(|g| within(g, 0.0, 1.0))
            && within(self.absorptance, 0.0, 1.0)
            && within(self.person_sensible_w, 0.0, 1000.0)
            && within(self.person_latent_w, 0.0, 1000.0)
            && within(self.lighting_w_m2, 0.0, 500.0)
            && within(self.equipment_w_m2, 0.0, 5000.0)
            && self.occupied_from <= self.occupied_to
            && self.occupied_to <= 24
            && within(self.storage, 0.0, 1.0);
        if ok { Ok(()) } else { Err(invalid("A cooling setting is out of its range.")) }
    }

    /// The solar factor used: the one given, else the glazing's times the protection's.
    pub fn g(&self, heat: &HeatLoadSettings) -> f64 {
        self.solar_factor.unwrap_or_else(|| glazing_g(heat.glazing()) * self.shading.factor())
    }

    /// The solar factor of one opening: that of its own glass, else the general one.
    pub fn g_of(&self, heat: &HeatLoadSettings, opening: &OpeningHeat) -> f64 {
        opening.glazing.map_or_else(|| self.g(heat), |g| glazing_g(g) * self.shading.factor())
    }

    /// The outdoor temperature at solar hour `h`, °C: a sine over the day, the hottest at 15 h.
    pub fn outdoor_c(&self, h: f64) -> f64 {
        self.outdoor_max_c - self.daily_range_k / 2.0 * (1.0 - (2.0 * PI * (h - 15.0) / 24.0).cos())
    }

    fn occupied(&self, h: u32) -> bool {
        (self.occupied_from..self.occupied_to).contains(&h)
    }
}

/// The water in air at `t_c` °C and relative humidity `rh`, g per kg of dry air (Magnus' saturation pressure, sea level).
pub fn humidity_ratio(t_c: f64, rh: f64) -> f64 {
    let ps = 611.2 * (17.62 * t_c / (243.12 + t_c)).exp();
    let pv = rh.clamp(0.0, 1.0) * ps;
    622.0 * pv / (101_325.0 - pv)
}

/// The sun at solar hour `h` of the 21st of `month` at latitude `lat` (degrees): its height (radians), its azimuth (radians clockwise from
/// north), the beam on a surface facing it (W/m²) and the diffuse light on a horizontal surface (W/m²); `None` when it is down.
pub fn sun(lat: f64, month: u32, h: f64) -> Option<(f64, f64, f64, f64)> {
    const DAYS: [f64; 12] = [21.0, 52.0, 80.0, 111.0, 141.0, 172.0, 202.0, 233.0, 264.0, 294.0, 325.0, 355.0];
    let n = DAYS.get(month.clamp(1, 12) as usize - 1).copied().unwrap_or(202.0);
    let decl = (23.45 * (2.0 * PI * (284.0 + n) / 365.0).sin()).to_radians();
    let phi = lat.to_radians();
    let omega = (15.0 * (h - 12.0)).to_radians();
    let sin_alt = phi.sin() * decl.sin() + phi.cos() * decl.cos() * omega.cos();
    if sin_alt <= 0.02 {
        return None;
    }
    let alt = sin_alt.asin();
    let cos_az = ((decl.sin() - sin_alt * phi.sin()) / (alt.cos() * phi.cos())).clamp(-1.0, 1.0);
    let az = if omega < 0.0 { cos_az.acos() } else { 2.0 * PI - cos_az.acos() };
    // Hottel's clear sky, a mid-latitude summer, a site at sea level.
    let a = 0.0_f64;
    let a0 = 0.97 * (0.4237 - 0.00821 * (6.0 - a).powi(2));
    let a1 = 0.99 * (0.5055 + 0.00595 * (6.5 - a).powi(2));
    let k = 1.02 * (0.2711 + 0.01858 * (2.5 - a).powi(2));
    let tau_b = a0 + a1 * (-k / sin_alt).exp();
    let g0 = 1367.0 * (1.0 + 0.033 * (2.0 * PI * n / 365.0).cos());
    let beam = g0 * tau_b;
    let diffuse = g0 * sin_alt * (0.271 - 0.294 * tau_b).max(0.0);
    Some((alt, az, beam, diffuse))
}

/// The sun on a wall facing azimuth `facing` (radians clockwise from north) at solar hour `h`, W/m²: the beam it gets, half the diffuse sky,
/// and the ground's reflection (20 %).
pub fn on_wall(c: &CoolingSettings, facing: f64, h: f64) -> f64 {
    let Some((alt, az, beam, diffuse)) = sun(c.latitude_deg, c.month, h) else { return 0.0 };
    let direct = beam * (alt.cos() * (az - facing).cos()).max(0.0);
    let horizontal = beam * alt.sin() + diffuse;
    direct + diffuse * 0.5 + horizontal * 0.2 * 0.5
}

/// The sun on a roof (horizontal), W/m².
pub fn on_roof(c: &CoolingSettings, h: f64) -> f64 {
    sun(c.latitude_deg, c.month, h).map_or(0.0, |(alt, _, beam, diffuse)| beam * alt.sin() + diffuse)
}

/// The azimuth a direction of the drawing faces, radians clockwise from north.
pub fn facing(c: &CoolingSettings, out: Vec2) -> f64 {
    (c.north_deg.to_radians() - out.y.atan2(out.x)).rem_euclid(2.0 * PI)
}

/// A room's cooling load at one hour, W.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourLoad {
    pub hour: u32,
    pub outdoor_c: f64,
    /// The sun through the windows.
    pub solar_w: f64,
    /// Through the windows, walls, doors, roof and thermal bridges by temperature (sol-air on the opaque ones).
    pub envelope_w: f64,
    pub people_w: f64,
    pub lighting_w: f64,
    pub equipment_w: f64,
    pub air_w: f64,
    /// Latent: the occupants and the air.
    pub latent_w: f64,
}

impl HourLoad {
    pub fn sensible_w(&self) -> f64 {
        (self.solar_w + self.envelope_w + self.people_w + self.lighting_w + self.equipment_w + self.air_w).max(0.0)
    }

    pub fn total_w(&self) -> f64 {
        self.sensible_w() + self.latent_w.max(0.0)
    }
}

/// The cooling load of one room.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomCooling {
    pub handle: Handle,
    pub name: String,
    /// The dwelling the room is in, empty when none is given.
    #[serde(default)]
    pub dwelling: String,
    pub area_m2: f64,
    pub inside_c: f64,
    pub hours: Vec<HourLoad>,
    /// The hour of its peak and its load then.
    pub peak: HourLoad,
}

impl RoomCooling {
    pub fn w_per_m2(&self) -> f64 {
        if self.area_m2 > 0.0 { self.peak.total_w() / self.area_m2 } else { 0.0 }
    }
}

/// The cooling load of the cooled rooms of a drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoolLoad {
    pub rooms: Vec<RoomCooling>,
    /// The building's load at each hour (the rooms' added up), W, and its peak.
    pub hours: Vec<(u32, f64)>,
    pub peak_hour: u32,
    pub peak_w: f64,
    /// The rooms' peaks added up, W: more than the building's peak, as they do not all come at the same hour.
    pub sum_of_peaks_w: f64,
    pub area_m2: f64,
    pub solar_factor: f64,
    /// Rooms left out: not cooled.
    pub uncooled: usize,
    /// The dwellings the rooms are in: the peak of their rooms added up hour by hour.
    #[serde(default)]
    pub dwellings: Vec<DwellingCool>,
}

impl CoolLoad {
    /// The building's peak, W, if `share` of the sun were load at once instead of the `was` it was worked out with; none when that was 0.
    pub fn peak_storing(&self, was: f64, share: f64) -> Option<f64> {
        let at = |hour: u32| -> f64 {
            let loads = self.rooms.iter().flat_map(|r| r.hours.iter()).filter(|l| l.hour == hour);
            loads.map(|l| HourLoad { solar_w: l.solar_w * share / was, ..*l }.total_w()).sum()
        };
        (was > 0.0).then(|| (FIRST_HOUR..=LAST_HOUR).map(at).fold(0.0, f64::max))
    }
}

/// The cooling load of a dwelling: its rooms added up hour by hour, at its own peak.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DwellingCool {
    pub name: String,
    pub rooms: usize,
    pub peak_hour: u32,
    pub peak_w: f64,
}

impl crate::Drawing {
    /// The cooling load of every cooled room of model space, with the walls of `heat` and the settings of `heat.cooling`.
    pub fn cool_load(&self, heat: &HeatLoadSettings) -> Result<CoolLoad> {
        heat.validate()?;
        heat.cooling.validate()?;
        // The north of the drawing, unless a value was typed for it.
        let mut own = heat.cooling.clone();
        if !own.north_typed {
            own.north_deg = 90.0 + self.header.f64("NORTHDIRECTION", 0.0).to_degrees();
        }
        let c = &own;
        let heat = &HeatLoadSettings { recovery: self.recovery_used(heat).0, ..heat.clone() };
        let u = heat.coefficients();
        let g = c.g(heat);
        let rooms = self.rooms_in_plan();
        let openings = self.openings_in_plan(rooms.first().map(|r| r.1.units).unwrap_or_default(), heat.drawn_window_height_mm);
        let heats: Vec<OpeningHeat> = openings.iter().map(|(_, o, _)| heat.opening_heat(&u, o)).collect();
        let x_out = humidity_ratio(c.outdoor_max_c, c.outdoor_rh);
        let mut out = CoolLoad {
            rooms: Vec::new(),
            hours: (FIRST_HOUR..=LAST_HOUR).map(|h| (h, 0.0)).collect(),
            peak_hour: 0,
            peak_w: 0.0,
            sum_of_peaks_w: 0.0,
            area_m2: 0.0,
            solar_factor: g,
            uncooled: rooms.iter().filter(|r| !r.1.options.cooled).count(),
            dwellings: Vec::new(),
        };
        let slabs = super::Slabs::of(self, &rooms, heat);
        let walls = Walls::of(self);
        for (k, room) in rooms.iter().enumerate().filter(|(_, r)| r.1.options.cooled) {
            let (h, p, ..) = room;
            let height = p.options.ceiling_height_m.unwrap_or_else(|| p.usual_ceiling_height_m());
            let area = p.area_m2();
            let volume = area * height;
            let inside = p.summer_c();
            let x_in = humidity_ratio(inside, c.inside_rh);
            let env = Self::envelope(room, (&rooms, &walls), (&openings, &heats), height);
            // Glazed doors take the sun as windows do.
            let (glazed, solid): (Vec<Hole>, Vec<Hole>) = env.windows.iter().chain(&env.doors).copied().partition(|o| o.heat.glazed);
            let roof = slabs.roof(&rooms, k, area, heat, u.roof);
            let unheated_ua: f64 = env.unheated.iter().map(|w| w.0 * heat.unheated_wall_u(w.1, u.wall.value)).sum();
            let envelope_m2 = env.walls_m2() + env.windows_m2() + env.doors_m2() + roof.m2;
            let fresh = p.flow().unwrap_or(0.0);
            let leak = heat.infiltration_ach * volume;
            let mut r = RoomCooling {
                handle: *h,
                name: p.name.clone(),
                dwelling: p.options.dwelling.trim().to_string(),
                area_m2: area,
                inside_c: inside,
                ..Default::default()
            };
            for hour in FIRST_HOUR..=LAST_HOUR {
                let hf = hour as f64;
                let te = c.outdoor_c(hf);
                let dt = te - inside;
                let sol_air = |i: f64| te + c.absorptance * i / 25.0 - inside;
                let occupied = c.occupied(hour);
                let mut l = HourLoad { hour, outdoor_c: te, ..Default::default() };
                for o in &glazed {
                    l.solar_w += o.m2 * c.g_of(heat, &o.heat) * on_wall(c, facing(c, o.out), hf) * c.storage;
                    l.envelope_w += o.m2 * o.heat.u * dt;
                }
                for (a, dir, style_u, _) in &env.walls {
                    l.envelope_w += a * heat.outer_wall_u(*style_u, u.wall.value) * sol_air(on_wall(c, facing(c, *dir), hf));
                }
                for o in &solid {
                    l.envelope_w += o.m2 * o.heat.u * sol_air(on_wall(c, facing(c, o.out), hf));
                }
                l.envelope_w += unheated_ua * heat.unheated_b * dt;
                l.envelope_w += roof.ua * sol_air(on_roof(c, hf));
                l.envelope_w += envelope_m2 * u.bridges.value * dt;
                if occupied {
                    l.people_w = p.occupants as f64 * c.person_sensible_w;
                    l.lighting_w = c.lighting_w_m2 * area;
                    l.equipment_w = c.equipment_w_m2 * area;
                }
                // The fresh air while occupied (less what is recovered, on the sensible part), the air that leaks in at any hour.
                let (sens_q, lat_q) =
                    if occupied { (heat.air_counted(fresh * (1.0 - heat.recovery), leak), heat.air_counted(fresh, leak)) } else { (leak, leak) };
                l.air_w = AIR_HEAT * sens_q * dt;
                l.latent_w = AIR_LATENT * lat_q * (x_out - x_in) + if occupied { p.occupants as f64 * c.person_latent_w } else { 0.0 };
                if l.total_w() > r.peak.total_w() || r.hours.is_empty() {
                    r.peak = l;
                }
                if let Some(slot) = out.hours.iter_mut().find(|s| s.0 == hour) {
                    slot.1 += l.total_w();
                }
                r.hours.push(l);
            }
            out.sum_of_peaks_w += r.peak.total_w();
            out.area_m2 += area;
            out.rooms.push(r);
        }
        if let Some(&(hour, w)) = out.hours.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            (out.peak_hour, out.peak_w) = (hour, w);
        }
        out.rooms.sort_by(|a, b| a.name.cmp(&b.name).then(a.handle.cmp(&b.handle)));
        // Each dwelling: its rooms added up hour by hour, at its own peak.
        let mut names: Vec<&str> = out.rooms.iter().map(|r| r.dwelling.as_str()).filter(|n| !n.is_empty()).collect();
        names.sort_unstable();
        names.dedup();
        let dwellings: Vec<DwellingCool> = names
            .iter()
            .map(|name| {
                let of: Vec<&RoomCooling> = out.rooms.iter().filter(|r| r.dwelling == *name).collect();
                let (peak_hour, peak_w) = (FIRST_HOUR..=LAST_HOUR)
                    .map(|h| (h, of.iter().flat_map(|r| r.hours.iter()).filter(|l| l.hour == h).map(HourLoad::total_w).sum::<f64>()))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap_or((0, 0.0));
                DwellingCool { name: (*name).to_string(), rooms: of.len(), peak_hour, peak_w }
            })
            .collect();
        out.dwellings = dwellings;
        Ok(out)
    }
}

/// The smallest model of `kind` fed with `fluid`, among `models`, that gives `cool_w` W of cold and, for a model whose heating is known, `heat_w` W of heat;
/// `None` when none is strong enough. The caller says so when the heating of the model is not known: the winter was not checked.
pub fn unit_for(
    models: &[super::EquipmentModel],
    (kind, fluid): (super::EquipmentKind, UnitFluid),
    cool_w: f64,
    heat_w: f64,
) -> Option<super::EquipmentModel> {
    let four = match fluid {
        UnitFluid::Refrigerant => None,
        UnitFluid::TwoPipes => Some(false),
        UnitFluid::FourPipes => Some(true),
    };
    super::equipment_models_of(models, kind)
        .into_iter()
        .filter(|m| kind.is_outdoor() || m.water.map(|c| c.four_pipes) == four)
        .find(|m| m.capacity_kw.is_some_and(|c| c * 1000.0 >= cool_w) && m.heating_kw.is_none_or(|h| h * 1000.0 >= heat_w))
}
