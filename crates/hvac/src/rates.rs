//! Minimum flow rates of rooms in workplaces, from the French labour code: fresh air per
//! occupant in rooms where people are the only pollution (article R4222-6, mechanical
//! ventilation), and air per room in sanitary rooms (article R4212-6). In dwellings, the air
//! extracted from the service rooms at peak, from the order of 24 March 1982 on the ventilation of
//! dwellings (article 3), by the number of main rooms of the dwelling.

use serde::{Deserialize, Serialize};

use crate::{HvacError, Result};

/// Most occupants or fixtures one room is given.
const MAX_COUNT: u32 = 100_000;

/// What a room is used for, as the labour code groups rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "use")]
pub enum RoomUse {
    /// Offices and rooms without physical work: 25 m³/h per occupant.
    Office,
    /// Restaurants, shops and meeting rooms: 30 m³/h per occupant.
    DiningSalesMeeting,
    /// Workshops and rooms with light physical work: 45 m³/h per occupant.
    LightWorkshop,
    /// Other workshops and rooms: 60 m³/h per occupant.
    OtherWorkshop,
    /// A separate toilet: 30 m³/h, or 15 m³/h when it is not for collective use.
    Toilet,
    /// A separate bathroom or shower room: 45 m³/h, or 15 m³/h when not for collective use.
    Shower,
    /// A bathroom or shower room with a toilet: 60 m³/h, or 15 m³/h when not for collective use.
    ShowerWithToilet,
    /// Grouped baths, showers and toilets: 30 + 15 m³/h per fixture.
    GroupedSanitary { fixtures: u32 },
    /// Grouped washbasins: 10 + 5 m³/h per washbasin.
    GroupedWashbasins { fixtures: u32 },
    /// In a dwelling, a kitchen: 75 to 135 m³/h by the dwelling's main rooms.
    Kitchen,
    /// In a dwelling, a bathroom or shower room, with a toilet or not: 15 m³/h, 30 from 3 main rooms.
    Bathroom,
    /// In a dwelling, another wet room (a laundry…): 15 m³/h.
    OtherWetRoom,
    /// In a dwelling, a toilet: 15 m³/h, 30 when it is the only one of a dwelling of 4 main rooms or more.
    Wc,
    /// In a dwelling, a main room (living room, bedroom): the air comes in there, none is extracted.
    MainRoom,
}

impl RoomUse {
    /// Whether the room is in a dwelling (its flow by the order of 1982) rather than a workplace (by the labour code).
    pub fn is_dwelling(self) -> bool {
        matches!(self, RoomUse::Kitchen | RoomUse::Bathroom | RoomUse::OtherWetRoom | RoomUse::Wc | RoomUse::MainRoom)
    }

    /// Fresh air per occupant, m³/h, for a room whose rate depends on its occupants.
    pub fn per_occupant(self) -> Option<f64> {
        match self {
            RoomUse::Office => Some(25.0),
            RoomUse::DiningSalesMeeting => Some(30.0),
            RoomUse::LightWorkshop => Some(45.0),
            RoomUse::OtherWorkshop => Some(60.0),
            _ => None,
        }
    }
}

/// The minimum flow rate of a room, m³/h. `occupants` counts for the rooms whose rate is per
/// occupant; `collective` says whether a toilet or a bathroom is for collective use.
pub fn fresh_air_rate(room: RoomUse, occupants: u32, collective: bool) -> Result<f64> {
    let count = |n: u32, what: &str| {
        if n <= MAX_COUNT { Ok(f64::from(n)) } else { Err(HvacError::BadValue(format!("{what} = {n} (at most {MAX_COUNT})"))) }
    };
    if let Some(per) = room.per_occupant() {
        return Ok(per * count(occupants, "occupants")?);
    }
    let individual = if collective { None } else { Some(15.0) };
    Ok(match room {
        RoomUse::Toilet => individual.unwrap_or(30.0),
        RoomUse::Shower => individual.unwrap_or(45.0),
        RoomUse::ShowerWithToilet => individual.unwrap_or(60.0),
        RoomUse::GroupedSanitary { fixtures } => 30.0 + 15.0 * count(fixtures, "fixtures")?,
        RoomUse::GroupedWashbasins { fixtures } => 10.0 + 5.0 * count(fixtures, "washbasins")?,
        _ => 0.0,
    })
}

/// The air extracted at peak from a room of a dwelling, m³/h (order of 24 March 1982, article 3): `main_rooms` counts the dwelling's
/// main rooms (5 and more give the same), `multiple_wc` says it has two toilets or more (one in a wet room counts). `None` for a
/// room of a workplace (see [`fresh_air_rate`]).
pub fn dwelling_extract_rate(room: RoomUse, main_rooms: u32, multiple_wc: bool) -> Option<f64> {
    let n = main_rooms.clamp(1, 5);
    Some(match room {
        RoomUse::Kitchen => [75.0, 90.0, 105.0, 120.0, 135.0].get((n - 1) as usize).copied().unwrap_or(135.0),
        RoomUse::Bathroom => {
            if n >= 3 {
                30.0
            } else {
                15.0
            }
        }
        RoomUse::OtherWetRoom => 15.0,
        RoomUse::Wc => {
            if n >= 4 && !multiple_wc {
                30.0
            } else {
                15.0
            }
        }
        RoomUse::MainRoom => 0.0,
        _ => return None,
    })
}

/// What a dwelling of `main_rooms` main rooms must extract at the least, m³/h (order of 24 March 1982, article 4 as amended on 28
/// October 1983): the total of its rooms and, for the kitchen, its reduced flow. With a ventilation that adjusts itself to the air's
/// humidity or pollution (humidity-controlled), only the total's floor holds, the rest being the product's technical approval's: the
/// kitchen's is then `None`. Seven main rooms and more give the same.
pub fn dwelling_minimum(main_rooms: u32, self_adjusting: bool) -> (f64, Option<f64>) {
    let k = (main_rooms.clamp(1, 7) - 1) as usize;
    if self_adjusting {
        return ([10.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0].get(k).copied().unwrap_or(35.0), None);
    }
    let total = [35.0, 60.0, 75.0, 90.0, 105.0, 120.0, 135.0].get(k).copied().unwrap_or(135.0);
    let kitchen = [20.0, 30.0, 45.0, 45.0, 45.0, 45.0, 45.0].get(k).copied().unwrap_or(45.0);
    (total, Some(kitchen))
}
