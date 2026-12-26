//! Three cases solved by hand, line by line, to check the calculations against: what a change of a formula would move shows here. The
//! working is written out beside each figure so that it can be done again on paper.

use cadcraft_geom::Vec2;
use cadcraft_hvac::RoomUse;

use super::*;
use crate::{Common, Drawing, Space};

fn close(what: &str, got: f64, by_hand: f64, percent: f64) {
    assert!((got - by_hand).abs() <= by_hand.abs() * percent / 100.0, "{what}: {got} for {by_hand} by hand");
}

/// A room of 5 × 4 m and 2.5 m high, alone: 20 m², 50 m³, 45 m² of outer walls. 60 m³/h of fresh air, 2 people, 20 °C in winter, 26 °C in summer.
fn room() -> Drawing {
    let mut d = Drawing::new_metric();
    let p = SpaceParams {
        name: "Room".into(),
        room: RoomUse::Office,
        occupants: 2,
        collective: true,
        flow_m3h: Some(60.0),
        outline: vec![Vec2::new(0.0, 0.0), Vec2::new(5000.0, 0.0), Vec2::new(5000.0, 4000.0), Vec2::new(0.0, 4000.0)],
        void_height_mm: None,
        label_height_mm: 100.0,
        label_at: None,
        units: HvacUnits::default(),
        options: SpaceOptions { ceiling_height_m: Some(2.5), winter_c: Some(20.0), summer_c: Some(26.0), ..Default::default() },
    };
    d.add_space(&Space::Model, Common::default(), p).unwrap();
    d
}

/// Walls 0.5, roof 0.25, floor 0.4 W/(m².K), 0.05 more for the thermal bridges; -7 °C outside.
fn made() -> HeatLoadSettings {
    HeatLoadSettings {
        outdoor_c: -7.0,
        roof: HeatRoof::Flat,
        ground_floor: true,
        wall_u: Some(0.5),
        roof_u: Some(0.25),
        floor_u: Some(0.4),
        bridges_u: Some(0.05),
        infiltration_by_period: false,
        ..Default::default()
    }
}

#[test]
fn the_heating_load_of_a_room_is_that_worked_out_by_hand() {
    let h = room().heat_load(&made()).unwrap();
    let r = &h.rooms[0];
    // 20 - (-7) = 27 K.
    close("walls", r.walls_w, 607.5, 0.1); // 45 × 0.5 × 27
    close("roof", r.roof_w, 135.0, 0.1); // 20 × 0.25 × 27
    close("floor", r.floor_w, 216.0, 0.1); // 20 × 0.4 × 27
    close("bridges", r.bridges_w, 114.75, 0.1); // (45 + 20 + 20) × 0.05 × 27
    close("air", r.air_w, 550.8, 0.1); // 0.34 × 60 × 27, the leaks being less: 0.5 × 50 = 25 m³/h
    close("room", r.total_w, 1624.05, 0.1);
}

#[test]
fn the_cooling_load_of_a_room_without_sun_is_that_worked_out_by_hand() {
    // 35 °C and 40 % all day, walls that take no sun: 35 - 26 = 9 K at every hour.
    let cooling = CoolingSettings { outdoor_max_c: 35.0, daily_range_k: 0.0, absorptance: 0.0, ..Default::default() };
    let c = room().cool_load(&HeatLoadSettings { cooling, ..made() }).unwrap();
    let p = c.rooms[0].peak;
    close("envelope", p.envelope_w, 276.75, 0.1); // (45 × 0.5 + 20 × 0.25 + (45 + 20) × 0.05) × 9, nothing by the floor
    close("inside", p.people_w + p.lighting_w + p.equipment_w, 510.0, 0.1); // 2 × 75 + (8 + 10) × 20
    close("air", p.air_w, 183.6, 0.1); // 0.34 × 60 × 9
    // Steam tables: 5628 Pa at 35 °C, 3363 Pa at 26 °C. 622 × 2251 / (101325 - 2251) = 14.13 g/kg outside and, at 50 %, 10.50 inside.
    close("latent", p.latent_w, 290.8, 1.0); // 2 × 55 + 0.83 × 60 × (14.13 - 10.50)
    close("room", p.total_w(), 1261.2, 0.5);
}

#[test]
fn the_loss_of_a_water_network_is_that_worked_out_by_hand() {
    let mut d = Drawing::new_metric();
    let mut run = |a: Vec2, b: Vec2, source: bool, load_kw: Option<f64>| {
        let p = PipeParams { source, load_kw, imposed: true, ..PipeParams::new(PipeService::ChilledWater, 40.0, HvacUnits::default()) };
        d.add_pipe(&Space::Model, Common::default(), p, a, b).unwrap();
    };
    run(Vec2::new(0.0, 0.0), Vec2::new(10_000.0, 0.0), true, None);
    run(Vec2::new(10_000.0, 0.0), Vec2::new(10_000.0, 10_000.0), false, Some(20.0));
    let r = d.size_pipes(&PipeSizingParams::default()).unwrap().0.remove(0);
    // 20 000 × 3600 / (4.18e6 × 5) = 3.445 m³/h.
    close("flow", r.runs[0].flow_m3h, 3.445, 0.1);
    // In 41.9 mm (DN 40, 48.3 × 3.2): 0.694 m/s; Re = 0.694 × 0.0419 / 1.31e-6 = 22 200; roughness 0.045 / 41.9 = 0.00107.
    close("velocity", r.runs[0].velocity_ms, 0.694, 0.2);
    // Haaland: 1/√f = -1.8 log((0.00107 / 3.7)^1.11 + 6.9 / 22 200) = 6.061, f = 0.0272; 0.0272 / 0.0419 × 999.7 × 0.694² / 2 = 156.4 Pa/m.
    close("gradient", r.runs[0].gradient_pa_m, 156.4, 2.0);
    // 2 × 10 m, and an elbow of ζ = 1 on 240.8 Pa: 3128 + 241 Pa.
    close("total", r.total_loss_kpa, 3.369, 2.0);
}

/// 80 % recovered: 12 m³/h of fresh air to warm and 25 of leaks (0.5 × 50): 25 counted, or 37.
#[test]
fn with_heat_recovery_the_leaks_are_counted_alone_or_added_as_asked() {
    let d = room();
    let one = d.heat_load(&HeatLoadSettings { recovery: 0.8, ..made() }).unwrap();
    let both = d.heat_load(&HeatLoadSettings { recovery: 0.8, air_added: true, ..made() }).unwrap();
    close("the larger", one.rooms[0].air_w, 229.5, 0.1); // 0.34 × 25 × 27
    close("both", both.rooms[0].air_w, 339.66, 0.1); // 0.34 × 37 × 27
    // Each says what the other would give; without recovery the leaks are never added.
    close("said", one.by_air().1, both.total_w, 0.001);
    close("said", both.by_air().0, one.total_w, 0.001);
    let none = d.heat_load(&HeatLoadSettings { air_added: true, ..made() }).unwrap();
    close("no recovery", none.rooms[0].air_w, 550.8, 0.1);
}
