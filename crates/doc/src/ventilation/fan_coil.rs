//! Fan coils: an indoor unit fed with water instead of refrigerant. A cassette, a ducted, a ceiling, a floor or a wall unit keeps its kind and its symbol; what
//! makes it a fan coil is the [`WaterCoil`] it has: two pipes (chilled water in summer, hot water in winter in the same coil) or four (a coil for each).

use serde::{Deserialize, Serialize};

use super::pipe_network::{Equip, MEET_MM, PipeSizingParams};
use super::{EquipmentKind, EquipmentModel, EquipmentParams, PipeLeg, PipeService, invalid};
use crate::Result;

/// The water side of a fan coil. Its powers are the equipment's own; the temperatures are those these powers are given at.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterCoil {
    /// Four pipes: a coil for the cold and one for the heat, on two networks. Two pipes: one coil for both.
    #[serde(default)]
    pub four_pipes: bool,
    /// The flow and the return, °C, in summer and in winter.
    pub cold_c: [f64; 2],
    pub hot_c: [f64; 2],
    /// What the water loses in the coil, kPa, when the maker's sheet was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_kpa: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hot_loss_kpa: Option<f64>,
    /// The nominal diameter of the connections, mm: of the coil (or of the cold one), and of the hot one of a four-pipe unit.
    pub dn_mm: f64,
    pub hot_dn_mm: f64,
    /// The outside diameter of the condensate connection, mm.
    pub drain_mm: f64,
}

impl WaterCoil {
    /// The coil of a new unit: 7/12 °C and 45/40 °C, connections for `cooling_kw`.
    pub fn new(four_pipes: bool, cooling_kw: f64) -> WaterCoil {
        let dn_mm = match cooling_kw {
            k if k <= 2.5 => 15.0,
            k if k <= 6.5 => 20.0,
            _ => 25.0,
        };
        WaterCoil { four_pipes, cold_c: [7.0, 12.0], hot_c: [45.0, 40.0], loss_kpa: None, hot_loss_kpa: None, dn_mm, hot_dn_mm: 15.0, drain_mm: 20.0 }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let temp = |t: f64| t.is_finite() && (-20.0..=120.0).contains(&t);
        if ![self.cold_c, self.hot_c].iter().flatten().all(|t| temp(*t))
            || self.cold_c[1] - self.cold_c[0] < 0.5
            || self.hot_c[0] - self.hot_c[1] < 0.5
        {
            return Err(invalid("The water of a fan coil comes back warmer in summer and cooler in winter, by half a degree at least."));
        }
        if [self.loss_kpa, self.hot_loss_kpa].into_iter().flatten().any(|l| !(l.is_finite() && (0.0..=1000.0).contains(&l))) {
            return Err(invalid("A fan coil loses 0 to 1000 kPa."));
        }
        if [self.dn_mm, self.hot_dn_mm, self.drain_mm].iter().any(|d| !(d.is_finite() && (6.0..=200.0).contains(d))) {
            return Err(invalid("The connections of a fan coil are 6 to 200 mm."));
        }
        Ok(())
    }

    /// How much the water changes in the coil, K, on a network of `service`.
    pub fn delta_t(&self, service: PipeService) -> Option<f64> {
        match service {
            PipeService::ChilledWater => Some(self.cold_c[1] - self.cold_c[0]),
            PipeService::ChangeOver if !self.four_pipes => Some(self.cold_c[1] - self.cold_c[0]),
            PipeService::HotWater => Some(self.hot_c[0] - self.hot_c[1]),
            _ => None,
        }
    }

    /// What the unit loses on a network of `service`, kPa.
    pub(super) fn loss(&self, service: PipeService) -> Option<f64> {
        match service {
            PipeService::ChilledWater => self.loss_kpa,
            PipeService::ChangeOver if !self.four_pipes => match (self.loss_kpa, self.hot_loss_kpa) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            PipeService::HotWater => self.hot_loss_kpa,
            _ => None,
        }
    }

    /// The line written beside the unit: its pipes and their diameters.
    pub(super) fn label(&self) -> String {
        if self.four_pipes { format!("4 tubes DN{:.0} + DN{:.0}", self.dn_mm, self.hot_dn_mm) } else { format!("2 tubes DN{:.0}", self.dn_mm) }
    }
}

impl EquipmentKind {
    /// Whether the unit can be a fan coil: an indoor unit that blows in the room or in ducts.
    pub fn takes_water(self) -> bool {
        matches!(
            self,
            EquipmentKind::Cassette | EquipmentKind::Ducted | EquipmentKind::WallUnit | EquipmentKind::CeilingUnit | EquipmentKind::FloorUnit
        )
    }
}

impl EquipmentParams {
    /// The powers the unit asks of the water networks, kW. On a change-over network it is the larger of the two, the heating one taken at the
    /// difference of temperature of the summer: the pipes carry the larger flow.
    pub(super) fn water_loads(&self) -> Vec<(PipeService, f64)> {
        let two = |c: &WaterCoil| {
            let heat = self.heating_kw.map(|h| h * (c.cold_c[1] - c.cold_c[0]) / (c.hot_c[0] - c.hot_c[1]).max(0.5));
            [self.capacity_kw, heat].into_iter().flatten().reduce(f64::max)
        };
        let over = match &self.water {
            Some(c) if c.four_pipes => None,
            Some(c) => two(c),
            None => self.capacity_kw,
        };
        [(PipeService::ChilledWater, self.capacity_kw), (PipeService::ChangeOver, over), (PipeService::HotWater, self.heating_kw)]
            .into_iter()
            .filter_map(|(s, kw)| Some((s, kw?)))
            .collect()
    }

    /// The water a fan coil takes, l/h: in summer, then in winter; `None` for a power that is not known, or a unit without water.
    pub fn water_flows_lph(&self) -> (Option<f64>, Option<f64>) {
        let Some(c) = &self.water else { return (None, None) };
        let flow = |kw: Option<f64>, dt: f64| kw.and_then(|kw| cadcraft_hvac::water_flow_m3h(kw, dt).ok()).map(|q| q * 1000.0);
        (flow(self.capacity_kw, c.cold_c[1] - c.cold_c[0]), flow(self.heating_kw, c.hot_c[0] - c.hot_c[1]))
    }
}

/// The fan coils of the library: rounded sizes and powers of the market, at 7/12 °C and 45/40 °C, to be changed to those of the unit chosen. Four pipes: the hot
/// coil is a small one.
pub(super) fn models() -> Vec<EquipmentModel> {
    use EquipmentKind::{Cassette, CeilingUnit, Ducted, FloorUnit};
    let mut v = Vec::new();
    let families: [(&str, EquipmentKind, &[(f64, [f64; 3])]); 5] = [
        ("Fan coil cassette 600", Cassette, &[(2.0, [600.0, 600.0, 290.0]), (3.0, [600.0, 600.0, 290.0]), (4.5, [600.0, 600.0, 290.0])]),
        ("Fan coil cassette 950", Cassette, &[(6.0, [950.0, 950.0, 300.0]), (8.0, [950.0, 950.0, 300.0]), (10.0, [950.0, 950.0, 300.0])]),
        (
            "Fan coil ducted",
            Ducted,
            &[
                (1.5, [700.0, 500.0, 250.0]),
                (2.5, [900.0, 500.0, 250.0]),
                (3.5, [1100.0, 500.0, 250.0]),
                (5.0, [1300.0, 500.0, 250.0]),
                (7.0, [1500.0, 600.0, 250.0]),
                (10.0, [1700.0, 700.0, 300.0]),
                (14.0, [1900.0, 800.0, 350.0]),
            ],
        ),
        (
            "Fan coil floor",
            FloorUnit,
            &[
                (1.0, [700.0, 230.0, 550.0]),
                (2.0, [900.0, 230.0, 550.0]),
                (3.0, [1100.0, 230.0, 550.0]),
                (4.0, [1300.0, 230.0, 550.0]),
                (6.0, [1500.0, 230.0, 550.0]),
            ],
        ),
        ("Fan coil ceiling", CeilingUnit, &[(2.5, [1000.0, 650.0, 230.0]), (4.0, [1300.0, 650.0, 230.0]), (6.0, [1600.0, 650.0, 230.0])]),
    ];
    for (family, kind, sizes) in families {
        for four in [false, true] {
            for (kw, [l, w, h]) in sizes {
                let pipes = if four { 4 } else { 2 };
                let heating = (kw * if four { 6.0 } else { 11.0 }).round() / 10.0;
                let mut m = super::equipment::model(format!("{family} {pipes} pipes {kw} kW"), kind, *kw, Some(heating), (*l, *w, *h), 0);
                m.water = Some(WaterCoil::new(four, *kw));
                v.push(m);
            }
        }
    }
    v
}

impl crate::Drawing {
    /// What is left open on the fan coils, one line for each unit: the water services no pipe of which ends on it, its drain, and a coil given at
    /// another difference of temperature than its network is sized for.
    pub(super) fn fan_coil_warnings(&self, equipment: &[Equip], sizing: &PipeSizingParams) -> Vec<String> {
        let units: Vec<_> = equipment.iter().filter_map(|e| e.unit.as_ref().filter(|q| q.water.is_some()).map(|q| (q, e))).collect();
        if units.is_empty() {
            return Vec::new();
        }
        let ends: Vec<_> = self.model.iter().filter_map(|e| self.pipe_ends(e.handle).map(|r| (r, crate::storey_key(&e.common.xdata)))).collect();
        let mut out = Vec::new();
        for (q, foot) in &units {
            let Some(c) = &q.water else { continue };
            let on = |s: PipeService, leg: Option<PipeLeg>| {
                ends.iter().any(|((p, a, b), storey)| {
                    let margin = p.units.to_units(MEET_MM);
                    *storey == foot.storey && p.service == s && leg.is_none_or(|l| p.leg == l) && (foot.holds(*a, margin) || foot.holds(*b, margin))
                })
            };
            let both = |s| on(s, Some(PipeLeg::Supply)) && on(s, Some(PipeLeg::Return));
            // Two pipes: any one water network feeds the coil; the change-over one is what is asked for when there is none.
            let fed: Vec<PipeService> =
                [PipeService::ChangeOver, PipeService::ChilledWater, PipeService::HotWater].into_iter().filter(|s| on(*s, None)).collect();
            let water = match c.four_pipes {
                true => both(PipeService::ChilledWater) && both(PipeService::HotWater),
                false => fed.iter().any(|s| both(*s)),
            };
            if !water {
                let pipes = if c.four_pipes { 4 } else { 2 };
                out.push(format!("{}: a {pipes}-pipe fan coil that lacks a water pipe, flow or return", q.name));
            }
            if q.capacity_kw.is_some() && !on(PipeService::Condensate, None) {
                out.push(format!("{}: no condensate drain ends on this fan coil", q.name));
            }
            for s in fed {
                let (Some(own), network) = (c.delta_t(s), sizing.delta_t(s)) else { continue };
                if (own - network).abs() > 0.5 {
                    out.push(format!("{}: its water changes by {own:.0} K, the {} network is sized for {network:.0} K", q.name, s.tag_code()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use cadcraft_geom::Vec2;

    use super::*;
    use crate::{
        Common, Drawing, HvacUnits, PipeParams, Space, UnitFluid, equipment_model_for, equipment_model_named, equipment_models_of,
        standard_equipment_models, unit_for,
    };

    const MM: HvacUnits = HvacUnits { mm_per_unit: 1.0 };

    fn pipe(d: &mut Drawing, service: PipeService, leg: PipeLeg, y: f64) {
        let p = PipeParams { leg, source: true, ..PipeParams::new(service, 50.0, MM) };
        d.add_pipe(&Space::Model, Common::default(), p, Vec2::new(-5000.0, y), Vec2::new(0.0, y)).unwrap();
    }

    fn with_unit(model: &str) -> (Drawing, EquipmentParams) {
        let mut d = Drawing::new_metric();
        let q = EquipmentParams::from_model(&equipment_model_named(&standard_equipment_models(), model).unwrap(), "VC1", MM);
        d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
        (d, q)
    }

    #[test]
    fn a_fan_coil_is_proposed_only_when_water_is_asked_for() {
        let models = standard_equipment_models();
        for kind in [EquipmentKind::Cassette, EquipmentKind::Ducted, EquipmentKind::CeilingUnit, EquipmentKind::FloorUnit, EquipmentKind::WallUnit] {
            assert!(equipment_models_of(&models, kind)[0].water.is_none(), "{kind:?}");
            for kw in [0.5, 2.0, 4.0, 9.0, 99.0] {
                assert!(equipment_model_for(&models, kind, None, kw).unwrap().water.is_none(), "{kind:?} {kw}");
                assert!(unit_for(&models, (kind, UnitFluid::Refrigerant), kw * 1000.0, 0.0).is_none_or(|m| m.water.is_none()), "{kind:?} {kw}");
            }
        }
        let four = unit_for(&models, (EquipmentKind::Ducted, UnitFluid::FourPipes), 3000.0, 0.0).unwrap();
        assert!(four.water.unwrap().four_pipes && four.capacity_kw.unwrap() >= 3.0);
    }

    #[test]
    fn four_pipes_are_two_networks_and_two_pipes_one_that_carries_the_larger_flow() {
        let (mut d, q) = with_unit("Fan coil ducted 4 pipes 5 kW");
        pipe(&mut d, PipeService::ChilledWater, PipeLeg::Supply, 100.0);
        pipe(&mut d, PipeService::HotWater, PipeLeg::Supply, -100.0);
        let (reports, _) = d.size_pipes(&PipeSizingParams::default()).unwrap();
        let load = |s| reports.iter().find(|r| r.service == s).map(|r| r.total_load);
        assert_eq!((load(PipeService::ChilledWater), load(PipeService::HotWater)), (q.capacity_kw, q.heating_kw));

        let (mut d, q) = with_unit("Fan coil ducted 2 pipes 5 kW");
        pipe(&mut d, PipeService::ChangeOver, PipeLeg::Supply, 0.0);
        let (reports, _) = d.size_pipes(&PipeSizingParams::default()).unwrap();
        assert!(q.heating_kw > q.capacity_kw && Some(reports[0].total_load) == q.heating_kw);
    }

    #[test]
    fn what_a_fan_coil_lacks_is_said_until_it_is_drawn() {
        let (mut d, _) = with_unit("Fan coil cassette 600 2 pipes 3 kW");
        let sizing = PipeSizingParams::default();
        let said = |d: &mut Drawing, what: &str| d.size_pipes(&sizing).unwrap().1.iter().any(|w| w.starts_with("VC1") && w.contains(what));
        pipe(&mut d, PipeService::ChangeOver, PipeLeg::Supply, 0.0);
        assert!(said(&mut d, "lacks a water pipe") && said(&mut d, "condensate"));
        pipe(&mut d, PipeService::ChangeOver, PipeLeg::Return, 100.0);
        pipe(&mut d, PipeService::Condensate, PipeLeg::Supply, -100.0);
        assert!(!said(&mut d, "lacks") && !said(&mut d, "condensate") && !said(&mut d, "sized for"));
        // A network of hot water sized for 20 K feeds a coil given at 5 K: four times less water than it needs.
        pipe(&mut d, PipeService::HotWater, PipeLeg::Supply, 200.0);
        assert!(said(&mut d, "sized for"));
    }

    #[test]
    fn water_that_does_not_warm_up_in_summer_is_refused() {
        let (_, mut q) = with_unit("Fan coil floor 2 pipes 3 kW");
        let (cold, hot) = q.water_flows_lph();
        assert!(cold.unwrap() > 400.0 && hot.unwrap() > cold.unwrap());
        if let Some(c) = &mut q.water {
            c.cold_c = [12.0, 7.0];
        }
        assert!(q.validate().is_err());
    }
}
