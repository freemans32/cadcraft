use cadcraft_geom::Vec2;

use super::*;
use crate::ventilation::{CableParams, DeviceKind, HvacUnits, PvString};
use crate::{Common, Drawing, Space};

/// A drawing with an inverter OND1 and one field of `columns` modules in a row, its strings given by `strings` (module counts) on input 1.
fn drawing(columns: u32, strings: &[u32]) -> Drawing {
    let mut d = Drawing::new_metric();
    let units = HvacUnits::of(&d);
    let mut inv = DeviceParams::new(DeviceKind::StringInverter, "OND1", units);
    inv.power_w = 5000.0;
    d.add_device(&Space::Model, Common::default(), &inv, Vec2::new(-3000.0, 0.0), 0.0).unwrap();
    let mut f = PvArrayParams { name: "PV1".into(), rows: 1, columns, units, ..PvArrayParams::default() };
    let mut next = 0;
    for (i, n) in strings.iter().enumerate() {
        let modules = (next..next + n).map(|c| (0, c)).collect();
        next += n;
        f.strings.push(PvString { name: format!("1.{}", i + 1), modules, inverter: "OND1".into(), mppt: 1 });
    }
    d.add_pv_array(&Space::Model, Common::default(), Vec2::ZERO, f).unwrap();
    d
}

#[test]
fn a_string_too_long_for_the_inverter_at_the_coldest_is_signalled_and_a_shorter_one_is_not() {
    let o = PvCheckOptions::default();
    let long = drawing(20, &[20]).pv_check(&o);
    let short = drawing(20, &[12]).pv_check(&o);
    let cold = "Its voltage at the coldest is above the inverter's highest.";
    assert!(long.strings[0].voc_cold_v > short.strings[0].voc_cold_v);
    assert!(long.strings[0].problems.contains(&cold));
    assert!(!short.strings[0].problems.contains(&cold));
    // Colder still, the voltage rises.
    let colder = drawing(20, &[12]).pv_check(&PvCheckOptions { t_min_c: -30.0, ..o });
    assert!(colder.strings[0].voc_cold_v > short.strings[0].voc_cold_v);
}

#[test]
fn strings_of_one_input_add_their_current_and_must_be_alike() {
    let o = PvCheckOptions::default();
    let c = drawing(30, &[10, 8]).pv_check(&o);
    assert_eq!(c.strings.len(), 2);
    for s in &c.strings {
        assert!(s.problems.contains(&"The strings of its input have different numbers of modules."));
        // Two strings of a 14 A module are more than a 20 A input.
        assert!(s.problems.contains(&"The strings of its input give more current than the input takes."));
    }
    let one = drawing(30, &[10]).pv_check(&o);
    assert!(one.strings[0].problems.is_empty(), "{:?}", one.strings[0].problems);
    assert_eq!(one.inverters.len(), 1);
    assert!(one.inverters[0].ratio.is_some_and(|r| r > 0.0));
}

#[test]
fn a_longer_solar_cable_drops_more_and_past_the_limit_it_is_signalled() {
    let drop = |len: f64| {
        let mut d = drawing(20, &[10]);
        let mut c = CableParams::new("OND1-1.1", CableUsage::Solar, HvacUnits::of(&d));
        c.section_mm2 = Some(4.0);
        d.add_cable(&Space::Model, Common::default(), c, Vec2::ZERO, Vec2::new(len, 0.0)).unwrap();
        d.pv_check(&PvCheckOptions::default()).strings.remove(0)
    };
    let (near, far) = (drop(5_000.0), drop(80_000.0));
    assert!(far.drop_pct > near.drop_pct && far.cable_m > near.cable_m);
    let limit = "Its cable's voltage drop is above the limit.";
    assert!(!near.problems.contains(&limit) && far.problems.contains(&limit));
}

#[test]
fn a_string_without_inverter_or_with_a_wrong_input_is_signalled() {
    let mut d = drawing(10, &[]);
    let h = d.model.iter().find(|e| pv_array_of(e).is_some()).unwrap().handle;
    let mut f = pv_array_of(d.entity(h).unwrap()).unwrap();
    f.strings = vec![
        PvString { name: "A".into(), modules: vec![(0, 0), (0, 1)], inverter: String::new(), mppt: 1 },
        PvString { name: "B".into(), modules: vec![(0, 2)], inverter: "OND1".into(), mppt: 9 },
    ];
    d.regenerate_pv_array(h, &f).unwrap();
    let c = d.pv_check(&PvCheckOptions::default());
    assert!(c.strings[0].problems.contains(&"It goes to no inverter."));
    assert!(c.strings[1].problems.contains(&"Its input is not one of the inverter's."));
}
