use cadcraft_geom::Vec2;
use cadcraft_hvac::RoomUse;

use super::*;
use crate::{Common, Drawing, OpeningKind, OpeningParams, Space, WallJustification, WallParams, WallUnits, standard_wall_styles};

/// An office of 4 × 4 m at `x0` with a window in its wall at x = `wall_x` (outside on that side), occupied by 2.
fn office(d: &mut Drawing, name: &str, x0: f64, wall_x: f64) {
    let p = SpaceParams {
        name: name.into(),
        room: RoomUse::Office,
        occupants: 2,
        collective: true,
        flow_m3h: None,
        outline: vec![Vec2::new(x0, 0.0), Vec2::new(x0 + 4000.0, 0.0), Vec2::new(x0 + 4000.0, 4000.0), Vec2::new(x0, 4000.0)],
        void_height_mm: None,
        label_height_mm: 100.0,
        label_at: None,
        units: HvacUnits::default(),
        options: SpaceOptions { ceiling_height_m: Some(2.7), ..Default::default() },
    };
    d.add_space(&Space::Model, Common::default(), p).unwrap();
    let wall = WallParams {
        style: standard_wall_styles().into_iter().find(|s| s.name.starts_with("Brick 200")).unwrap(),
        path: vec![Vec2::new(wall_x, 0.0), Vec2::new(wall_x, 4000.0)],
        closed: false,
        justification: WallJustification::Center,
        height: 2700.0,
        units: WallUnits::default(),
        joints: Default::default(),
        bulges: Vec::new(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let mut w = OpeningParams::new(OpeningKind::Window, WallUnits::default());
    (w.width_mm, w.height_mm) = (3000.0, 1500.0);
    d.add_opening(&Space::Model, Common::default(), &w, Vec2::new(wall_x, 2000.0), std::f64::consts::FRAC_PI_2).unwrap();
}

/// Two offices back to back: the left one's window faces west (north up), the right one's east.
fn west_and_east() -> Drawing {
    let mut d = Drawing::new_metric();
    office(&mut d, "West", 0.0, 0.0);
    office(&mut d, "East", 4000.0, 8000.0);
    d
}

#[test]
fn a_west_window_peaks_in_the_afternoon_an_east_one_in_the_morning_and_the_building_less_than_the_sum() {
    let d = west_and_east();
    let c = d.cool_load(&HeatLoadSettings::default()).unwrap();
    let room = |n: &str| c.rooms.iter().find(|r| r.name == n).unwrap();
    assert!(room("West").peak.hour >= 14, "{}", room("West").peak.hour);
    assert!(room("East").peak.hour <= 11, "{}", room("East").peak.hour);
    assert!(c.peak_w < c.sum_of_peaks_w && c.peak_w > 0.0);
    // The occupants and the fresh air bring latent load.
    assert!(room("West").peak.latent_w > 0.0);
    // Turning the plan (north to the left) turns the windows: the west one now faces north and takes less sun.
    let turned = HeatLoadSettings { cooling: CoolingSettings { north_deg: 180.0, north_typed: true, ..Default::default() }, ..Default::default() };
    let t = d.cool_load(&turned).unwrap();
    let solar = |l: &CoolLoad, n: &str| l.rooms.iter().find(|r| r.name == n).unwrap().hours.iter().map(|h| h.solar_w).fold(0.0, f64::max);
    assert!(solar(&t, "West") < solar(&c, "West"));
}

#[test]
fn the_north_of_the_drawing_turns_the_sun_unless_a_north_was_typed() {
    let mut d = west_and_east();
    let solar = |d: &Drawing, c: CoolingSettings| {
        let l = d.cool_load(&HeatLoadSettings { cooling: c, ..Default::default() }).unwrap();
        l.rooms.iter().find(|r| r.name == "West").unwrap().hours.iter().map(|h| h.solar_w).fold(0.0, f64::max)
    };
    let up = solar(&d, CoolingSettings::default());
    // A plan drawn with the north to the left: the same walls face another way.
    d.header.set_f64("NORTHDIRECTION", std::f64::consts::FRAC_PI_2);
    let down = solar(&d, CoolingSettings::default());
    assert!(down < up, "{up} {down}");
    // A value typed in the settings has the last word.
    assert!((solar(&d, CoolingSettings { north_deg: 90.0, north_typed: true, ..Default::default() }) - up).abs() < 1e-6);
}

#[test]
fn shading_a_milder_summer_and_an_empty_room_each_lower_the_peak() {
    let d = west_and_east();
    let peak = |c: CoolingSettings| d.cool_load(&HeatLoadSettings { cooling: c, ..Default::default() }).unwrap().peak_w;
    let base = peak(CoolingSettings::default());
    assert!(peak(CoolingSettings { shading: Shading::Outer, ..Default::default() }) < base);
    assert!(peak(CoolingSettings { outdoor_max_c: 28.0, ..Default::default() }) < base);
    assert!(peak(CoolingSettings { occupied_from: 0, occupied_to: 0, ..Default::default() }) < base);
}

#[test]
fn the_sun_is_down_at_night_and_highest_on_a_roof_at_noon() {
    let c = CoolingSettings::default();
    assert!(sun(45.0, 7, 0.0).is_none());
    assert!(on_roof(&c, 12.0) > on_roof(&c, 9.0) && on_roof(&c, 12.0) > on_wall(&c, std::f64::consts::PI, 12.0));
    assert!(humidity_ratio(32.0, 0.4) > humidity_ratio(26.0, 0.5));
}

#[test]
fn the_unit_proposed_is_the_smallest_that_covers_the_room() {
    let models = crate::standard_equipment_models();
    let small = unit_for(&models, (EquipmentKind::Cassette, UnitFluid::Refrigerant), 1500.0, 0.0).unwrap();
    let big = unit_for(&models, (EquipmentKind::Cassette, UnitFluid::Refrigerant), 6000.0, 0.0).unwrap();
    assert!(small.capacity_kw.unwrap() < big.capacity_kw.unwrap() && big.capacity_kw.unwrap() >= 6.0);
    // A heating load larger than the cold asks for a larger unit when the heating is known.
    let warm = unit_for(&models, (EquipmentKind::Cassette, UnitFluid::Refrigerant), 1500.0, 6000.0).unwrap();
    assert!(warm.heating_kw.is_none_or(|h| h >= 6.0) && warm.capacity_kw >= small.capacity_kw);
    assert!(unit_for(&models, (EquipmentKind::Cassette, UnitFluid::Refrigerant), 1.0e7, 0.0).is_none());
}

/// The peak said for another inertia is the one a calculation with it gives.
#[test]
fn the_peak_said_for_a_heavier_building_is_the_one_worked_out_with_it() {
    let d = west_and_east();
    let with = |storage: f64| d.cool_load(&HeatLoadSettings { cooling: CoolingSettings { storage, ..Default::default() }, ..Default::default() }).unwrap();
    let (light, heavy) = (with(1.0), with(0.65));
    assert!((light.peak_storing(1.0, 0.65).unwrap() - heavy.peak_w).abs() < 1e-6);
    assert!(heavy.peak_w < light.peak_w);
    assert!(with(0.0).peak_storing(0.0, 1.0).is_none());
}
