//! What a cold room needs, and the condensing unit and unit coolers that give it.
//!
//! The balance is the one Énergie+ (UCLouvain) publishes for cold rooms: what comes in over a day by the panels, the goods, their breathing, the door, the
//! people, the lighting and the fans, brought by a machine that runs 16 hours a day above 0 °C and 20 in a freezer, the rest being for defrosting. Its air
//! changes are those of its table: its two short formulas are the wrong way round there, a freezer's door being opened less.

use serde::{Deserialize, Serialize};

use super::cold_units::{CONDENSING_UNITS, UNIT_COOLERS};
use super::ground_floor::{FloorOver, floor_ue};
use super::heat_load::layers_u;
use super::{humidity_ratio, invalid};
use crate::{ColdPanel, PANEL_CORES, PANEL_SHEETS, Result};

/// The goods kept, for the heat they give up as they cool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColdGoods {
    #[default]
    Meat,
    Fish,
    FruitAndVegetables,
}

impl ColdGoods {
    pub const ALL: [ColdGoods; 3] = [ColdGoods::Meat, ColdGoods::Fish, ColdGoods::FruitAndVegetables];

    pub fn name(self) -> &'static str {
        match self {
            ColdGoods::Meat => "Meat",
            ColdGoods::Fish => "Fish",
            ColdGoods::FruitAndVegetables => "Fruit and vegetables",
        }
    }

    pub fn parse(t: &str) -> Option<ColdGoods> {
        match t.trim().to_ascii_lowercase().as_str() {
            "meat" => Some(ColdGoods::Meat),
            "fish" => Some(ColdGoods::Fish),
            "fruitandvegetables" | "fruit" | "vegetables" => Some(ColdGoods::FruitAndVegetables),
            _ => None,
        }
    }

    /// The heat a kilogram gives up, kJ: for a kelvin above 0 °C, for a kelvin below, and as it freezes.
    fn heat(self) -> (f64, f64, f64) {
        match self {
            ColdGoods::Meat => (3.2, 1.7, 250.0),
            ColdGoods::Fish => (3.4, 1.8, 270.0),
            ColdGoods::FruitAndVegetables => (3.8, 1.9, 300.0),
        }
    }

    /// What a kilogram gives up from `from_c` to `to_c`, kJ.
    fn cooled_kj(self, from_c: f64, to_c: f64) -> f64 {
        let (above, below, freezing) = self.heat();
        let through = from_c > 0.0 && to_c < 0.0;
        above * (from_c.max(0.0) - to_c.max(0.0)) + below * (from_c.min(0.0) - to_c.min(0.0)) + if through { freezing } else { 0.0 }
    }
}

/// A cold room and how it is used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColdRoom {
    /// Its floor inside, m², the length of its walls, m, and its height, m.
    pub area_m2: f64,
    pub perimeter_m: f64,
    pub height_m: f64,
    pub inside_c: f64,
    /// The air around the room and at its door, °C, and its relative humidity, 0 to 1.
    pub around_c: f64,
    pub around_rh: f64,
    /// The warmest air at the condensing unit, °C.
    pub outdoor_c: f64,
    /// Its walls and its ceiling: the foam, as a place in [`PANEL_CORES`], and the whole thickness, mm.
    pub panel_core: usize,
    pub panel_mm: f64,
    /// The panel under the floor, mm; `None` for a bare concrete slab on the ground.
    pub floor_mm: Option<f64>,
    pub goods: ColdGoods,
    /// What comes in each day, kg, and how warm, °C; and all that is kept, kg (fruit and vegetables breathe).
    pub goods_kg_day: f64,
    pub goods_c: f64,
    pub stored_kg: f64,
    pub people: f64,
    /// The hours a day somebody is in it, the light on.
    pub presence_h: f64,
    /// Between the room and the refrigerant in the cooler, K; `None` for what suits the goods.
    pub difference_k: Option<f64>,
    /// How many unit coolers; `None` for the fewest that do.
    pub coolers: Option<usize>,
}

impl Default for ColdRoom {
    fn default() -> Self {
        ColdRoom {
            area_m2: 12.0,
            perimeter_m: 14.0,
            height_m: 2.5,
            inside_c: 2.0,
            around_c: 25.0,
            around_rh: 0.6,
            outdoor_c: 35.0,
            panel_core: 0,
            panel_mm: 100.0,
            floor_mm: None,
            goods: ColdGoods::Meat,
            goods_kg_day: 0.0,
            goods_c: 10.0,
            stored_kg: 0.0,
            people: 1.0,
            // Fifteen visits of a minute and a half.
            presence_h: 0.375,
            difference_k: None,
            coolers: None,
        }
    }
}

/// Colder than this the room is a freezer: its machine runs 20 hours, on the low temperature range, with coolers whose fins are far apart.
const FREEZER_BELOW_C: f64 = -5.0;
/// The most unit coolers one room is given.
pub const MAX_COLD_COOLERS: usize = 4;
/// What the lighting and the fans of the coolers (their defrosting with them) bring, W/m².
const LIGHT_W_M2: f64 = 10.0;
const FANS_W_M2: f64 = 30.0;
/// What a kilogram of fruit and vegetables breathes out in a day, Wh.
const BREATHING_WH_KG: f64 = 1.4;
/// What somebody at work gives, W, by the room's temperature.
const PERSON_W: [(f64, f64); 9] =
    [(-23.0, 407.0), (-18.0, 372.0), (-12.0, 337.0), (-7.0, 314.0), (0.0, 273.0), (2.0, 267.0), (4.0, 256.0), (7.0, 250.0), (10.0, 244.0)];

/// What to look at again in a cold room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColdRoomNote {
    NoGoods,
    FreezesGoods,
    BareFloor,
    ThinPanel,
    NoUnit,
    NoCooler,
}

impl ColdRoomNote {
    pub fn text(self) -> &'static str {
        match self {
            ColdRoomNote::NoGoods => "No goods come in: the power only keeps the room cold.",
            ColdRoomNote::FreezesGoods => "The goods freeze in the room: freeze them first in a blast freezer, then store them.",
            ColdRoomNote::BareFloor => "A freezer needs an insulated floor, or the ground under it freezes and lifts.",
            ColdRoomNote::ThinPanel => "Panels of 100 mm or more are usual for a freezer.",
            ColdRoomNote::NoUnit => "No condensing unit of the library gives this power at these temperatures: share it between several.",
            ColdRoomNote::NoCooler => "No unit cooler of the library gives this power: add coolers or a larger difference.",
        }
    }
}

/// What is chosen: the name of a library model, how many, and what they give together here, kW.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdChoice {
    pub model: String,
    pub count: usize,
    pub gives_kw: f64,
}

/// What a cold room needs, each part over a day, kWh, and what gives it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdRoomLoad {
    pub freezer: bool,
    pub volume_m3: f64,
    /// The walls and the ceiling, then the floor, W/(m²·K).
    pub panel_u: f64,
    pub floor_u: f64,
    pub air_changes: f64,
    pub panels_kwh: f64,
    pub goods_kwh: f64,
    pub breathing_kwh: f64,
    pub air_kwh: f64,
    pub people_kwh: f64,
    pub light_kwh: f64,
    pub fans_kwh: f64,
    /// The hours a day the machine runs, and the power it must then give, kW.
    pub run_h: f64,
    pub power_kw: f64,
    pub evaporating_c: f64,
    pub refrigerant: String,
    pub condensing_unit: Option<ColdChoice>,
    pub unit_cooler: Option<ColdChoice>,
    pub notes: Vec<ColdRoomNote>,
}

impl ColdRoomLoad {
    pub fn day_kwh(&self) -> f64 {
        self.panels_kwh + self.goods_kwh + self.breathing_kwh + self.air_kwh + self.people_kwh + self.light_kwh + self.fans_kwh
    }
}

/// The value of a rising table at `x`, held at its two ends.
fn read(table: &[(f64, f64)], x: f64) -> f64 {
    let after = table.iter().position(|(a, _)| x <= *a).unwrap_or(table.len());
    match (after.checked_sub(1).and_then(|k| table.get(k)), table.get(after)) {
        (Some((x0, y0)), Some((x1, y1))) => y0 + (y1 - y0) * (x - x0) / (x1 - x0),
        (Some((_, y)), None) | (None, Some((_, y))) => *y,
        (None, None) => 0.0,
    }
}

/// The heat in a kilogram of dry air at `t_c` with its water, kJ.
fn enthalpy(t_c: f64, rh: f64) -> f64 {
    1.006 * t_c + humidity_ratio(t_c, rh) / 1000.0 * (2501.0 + 1.86 * t_c)
}

/// What a cubic metre of the air of a room at `inside_c` (90 % humid) brings when air at `around_c` takes its place, Wh.
fn air_wh_m3(inside_c: f64, around_c: f64, around_rh: f64) -> f64 {
    let density = 353.0 / (273.15 + inside_c);
    ((enthalpy(around_c, around_rh) - enthalpy(inside_c, 0.9)) * density / 3.6).max(0.0)
}

/// The U of a panel with a steel sheet on each side, still air along both, W/(m²·K).
fn panel_u(core: usize, thickness_mm: f64) -> f64 {
    let layers = ColdPanel { faces: [0, 0], core, thickness_mm }.layers();
    layers_u(layers.iter(), 0.13, 0.13).unwrap_or(0.0)
}

impl ColdRoom {
    pub fn is_freezer(&self) -> bool {
        self.inside_c < FREEZER_BELOW_C
    }

    /// Takes the floor, the walls and, when it is given, the height of space `h`, and the panels of the ceiling and of the floor drawn there; `None` when it is no space.
    pub fn set_space(&mut self, d: &crate::Drawing, h: crate::Handle) -> Option<()> {
        let (p, outline) = d.space_outline(h)?;
        let around: f64 = outline.iter().zip(outline.iter().cycle().skip(1)).map(|(a, b)| a.dist(*b)).sum();
        (self.area_m2, self.perimeter_m) = (p.area_m2(), around * p.units.mm_per_unit / 1000.0);
        if let Some(height) = p.options.ceiling_height_m {
            self.height_m = height;
        }
        let on = d.entity(h).map_or(0, |e| crate::storey_key(&e.common.xdata));
        let drawn = |ceiling: bool| d.panel_slab_at(super::middle_of(&outline)?, on, ceiling).map(|(_, p)| p);
        if let Some(c) = drawn(true).and_then(|p| ColdPanel::of(p.style.as_ref()?)) {
            (self.panel_core, self.panel_mm) = (c.core, c.thickness_mm);
        }
        if let Some(floor) = drawn(false) {
            self.floor_mm = Some(floor.thickness_mm);
        }
        Some(())
    }

    /// How warm goods come in when it is not said, °C: chilled ones at 10, frozen ones 3 K over the room's (the most their transport may let them warm).
    pub fn usual_goods_c(&self) -> f64 {
        if self.is_freezer() { self.inside_c + 3.0 } else { 10.0 }
    }

    /// Between the room and the refrigerant, K: the smaller, the less the goods dry.
    pub fn difference(&self) -> f64 {
        self.difference_k.unwrap_or(match self.goods {
            _ if self.is_freezer() => 7.0,
            ColdGoods::FruitAndVegetables => 6.0,
            _ => 8.0,
        })
    }

    pub fn validate(&self) -> Result<()> {
        let within = |x: f64, low: f64, high: f64| x.is_finite() && x >= low && x <= high;
        let checks = [
            (within(self.area_m2, 0.5, 2000.0), "The floor of a cold room is 0.5 to 2000 m²."),
            (within(self.perimeter_m, 2.0, 1000.0), "The walls of a cold room are 2 to 1000 m long."),
            (within(self.height_m, 1.0, 15.0), "The height of a cold room is 1 to 15 m."),
            (within(self.inside_c, -30.0, 15.0), "A cold room is kept between -30 and 15 °C."),
            (within(self.around_c, self.inside_c, 50.0), "The air around the room is no colder than the room, and 50 °C at the most."),
            (within(self.around_rh, 0.0, 1.0), "A relative humidity is 0 to 100 %."),
            (within(self.outdoor_c, -20.0, 60.0), "The air at the condensing unit is -20 to 60 °C."),
            (self.panel_core < PANEL_CORES.len(), "The foam of the panel is not known."),
            (within(self.panel_mm, 20.0, 400.0) && self.floor_mm.is_none_or(|x| within(x, 20.0, 400.0)), "A panel is 20 to 400 mm thick."),
            (within(self.goods_kg_day, 0.0, 1.0e6) && within(self.stored_kg, 0.0, 1.0e7), "The weight of the goods is out of range."),
            (within(self.goods_c, -40.0, 90.0), "The goods come in at -40 to 90 °C."),
            (within(self.people, 0.0, 100.0) && within(self.presence_h, 0.0, 24.0), "The people or their hours are out of range."),
            (within(self.difference(), 3.0, 15.0), "The room is 3 to 15 K warmer than the refrigerant."),
            (self.coolers.is_none_or(|n| (1..=MAX_COLD_COOLERS).contains(&n)), "A cold room has 1 to 4 unit coolers."),
        ];
        checks.into_iter().find(|(ok, _)| !ok).map_or(Ok(()), |(_, why)| Err(invalid(why)))
    }

    /// The balance of the room over a day, and the equipment that holds it.
    pub fn load(&self) -> Result<ColdRoomLoad> {
        self.validate()?;
        let freezer = self.is_freezer();
        let volume_m3 = self.area_m2 * self.height_m;
        let panel = panel_u(self.panel_core, self.panel_mm);
        // The ground keeps the floor from the outdoor temperature, as it does under a house; a bare slab is 3.4 W/(m²·K) by itself.
        let own = self.floor_mm.map_or(3.4, |mm| {
            let layers = ColdPanel { faces: [PANEL_SHEETS, 1], core: self.panel_core, thickness_mm: mm }.layers();
            layers_u(layers.iter(), 0.17, 0.0).unwrap_or(3.4)
        });
        let floor = floor_ue(FloorOver::Ground, own, 2.0 * self.area_m2 / self.perimeter_m, true);
        let warmer = self.around_c - self.inside_c;
        let air_changes = if freezer { 70.0 } else { 85.0 } / volume_m3.sqrt();
        let mut l = ColdRoomLoad {
            freezer,
            volume_m3,
            panel_u: panel,
            floor_u: floor,
            air_changes,
            panels_kwh: ((self.perimeter_m * self.height_m + self.area_m2) * panel + self.area_m2 * floor) * warmer * 24.0 / 1000.0,
            goods_kwh: (self.goods_kg_day * self.goods.cooled_kj(self.goods_c, self.inside_c) / 3600.0).max(0.0),
            breathing_kwh: if self.goods == ColdGoods::FruitAndVegetables && !freezer { self.stored_kg * BREATHING_WH_KG / 1000.0 } else { 0.0 },
            air_kwh: volume_m3 * air_changes * air_wh_m3(self.inside_c, self.around_c, self.around_rh) / 1000.0,
            people_kwh: read(&PERSON_W, self.inside_c) * self.people * self.presence_h / 1000.0,
            light_kwh: LIGHT_W_M2 * self.area_m2 * self.presence_h / 1000.0,
            fans_kwh: FANS_W_M2 * self.area_m2 * 24.0 / 1000.0,
            run_h: if freezer { 20.0 } else { 16.0 },
            evaporating_c: self.inside_c - self.difference(),
            ..Default::default()
        };
        l.power_kw = l.day_kwh() / l.run_h;
        self.choose(&mut l);
        l.notes = self.notes(&l);
        Ok(l)
    }

    /// The smallest condensing unit that gives the power, and the fewest unit coolers, the smallest that do.
    fn choose(&self, l: &mut ColdRoomLoad) {
        let units = CONDENSING_UNITS.iter().filter(|u| u.freezer == l.freezer);
        let able = units.filter_map(|u| Some((u, u.capacity_kw(l.evaporating_c, self.outdoor_c)?))).filter(|(_, kw)| *kw >= l.power_kw);
        if let Some((u, gives_kw)) = able.min_by(|a, b| a.1.total_cmp(&b.1)) {
            l.condensing_unit = Some(ColdChoice { model: u.name(), count: 1, gives_kw });
            l.refrigerant = u.refrigerant().into();
        }
        let counts = self.coolers.map_or(1..=MAX_COLD_COOLERS, |n| n..=n);
        l.unit_cooler = counts.into_iter().find_map(|count| {
            UNIT_COOLERS
                .iter()
                .filter(|c| c.wide_fins == l.freezer)
                .filter_map(|c| Some((c, c.capacity_kw(self.inside_c, self.difference())? * count as f64)))
                .filter(|(_, kw)| *kw >= l.power_kw)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(c, gives_kw)| ColdChoice { model: c.name(), count, gives_kw })
        });
    }

    fn notes(&self, l: &ColdRoomLoad) -> Vec<ColdRoomNote> {
        [
            (self.goods_kg_day <= 0.0, ColdRoomNote::NoGoods),
            (self.goods_kg_day > 0.0 && self.goods_c > 0.0 && self.inside_c < 0.0, ColdRoomNote::FreezesGoods),
            (l.freezer && self.floor_mm.is_none(), ColdRoomNote::BareFloor),
            (l.freezer && self.panel_mm < 100.0, ColdRoomNote::ThinPanel),
            (l.condensing_unit.is_none(), ColdRoomNote::NoUnit),
            (l.unit_cooler.is_none(), ColdRoomNote::NoCooler),
        ]
        .into_iter()
        .filter_map(|(on, note)| on.then_some(note))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{equipment_model_named, standard_equipment_models};

    fn freezer() -> ColdRoom {
        ColdRoom { inside_c: -20.0, panel_mm: 120.0, floor_mm: Some(120.0), goods_kg_day: 200.0, goods_c: -17.0, ..Default::default() }
    }

    #[test]
    fn the_air_of_the_door_brings_what_the_published_table_says() {
        for (inside, around, rh, wh) in [(2.0, 25.0, 0.6, 16.0), (0.0, 30.0, 0.6, 23.3), (-20.0, 25.0, 0.6, 29.2), (-20.0, 10.0, 0.7, 16.2)] {
            let got = air_wh_m3(inside, around, rh);
            assert!((got - wh).abs() < 0.1 * wh, "{inside} °C, {around} °C: {got} for {wh}");
        }
    }

    #[test]
    fn what_is_chosen_gives_the_power_and_is_in_the_library() {
        let models = standard_equipment_models();
        for room in [ColdRoom { goods_kg_day: 300.0, ..Default::default() }, freezer()] {
            let l = room.load().unwrap();
            for c in [l.condensing_unit.clone().unwrap(), l.unit_cooler.clone().unwrap()] {
                assert!(c.gives_kw >= l.power_kw, "{c:?} for {}", l.power_kw);
                assert!(equipment_model_named(&models, &c.model).is_some(), "{c:?}");
            }
            assert!(l.notes.is_empty(), "{:?}", l.notes);
        }
    }

    #[test]
    fn each_thing_that_brings_heat_asks_for_more() {
        let base = ColdRoom { goods_kg_day: 100.0, ..Default::default() };
        let power = |r: ColdRoom| r.load().unwrap().power_kw;
        let before = power(base.clone());
        for (what, more) in [
            ("a thinner panel", ColdRoom { panel_mm: 60.0, ..base.clone() }),
            ("polystyrene", ColdRoom { panel_core: 1, ..base.clone() }),
            ("warmer air", ColdRoom { around_c: 32.0, ..base.clone() }),
            ("more goods", ColdRoom { goods_kg_day: 400.0, ..base.clone() }),
            ("warmer goods", ColdRoom { goods_c: 25.0, ..base.clone() }),
            ("longer work", ColdRoom { presence_h: 4.0, ..base.clone() }),
            ("a higher room", ColdRoom { height_m: 4.0, ..base.clone() }),
        ] {
            assert!(power(more) > before, "{what}");
        }
        assert!(power(ColdRoom { floor_mm: Some(100.0), ..base }) < before, "an insulated floor");
    }

    #[test]
    fn freezing_the_goods_takes_far_more_than_cooling_them_and_is_told() {
        let cold = ColdRoom { goods_c: 10.0, ..freezer() }.load().unwrap();
        assert!(cold.goods_kwh > 5.0 * freezer().load().unwrap().goods_kwh);
        assert!(cold.notes.contains(&ColdRoomNote::FreezesGoods));
        // From +2 to -2 °C: the freezing counts, though the kelvins are few.
        assert!(ColdGoods::Meat.cooled_kj(2.0, -2.0) > 20.0 * ColdGoods::Meat.cooled_kj(6.0, 2.0));
    }

    #[test]
    fn a_freezer_on_bare_concrete_or_too_large_is_told_and_nonsense_refused() {
        let bare = ColdRoom { floor_mm: None, panel_mm: 60.0, ..freezer() }.load().unwrap();
        assert!(bare.notes.contains(&ColdRoomNote::BareFloor) && bare.notes.contains(&ColdRoomNote::ThinPanel));
        let huge = ColdRoom { area_m2: 900.0, perimeter_m: 120.0, height_m: 6.0, ..freezer() }.load().unwrap();
        assert!(huge.condensing_unit.is_none() && huge.notes.contains(&ColdRoomNote::NoUnit) && huge.notes.contains(&ColdRoomNote::NoCooler));
        for wrong in [
            ColdRoom { area_m2: f64::NAN, ..Default::default() },
            ColdRoom { around_c: 0.0, ..Default::default() },
            ColdRoom { panel_core: 9, ..Default::default() },
            ColdRoom { coolers: Some(0), ..Default::default() },
        ] {
            assert!(wrong.load().is_err(), "{wrong:?}");
        }
    }
}
