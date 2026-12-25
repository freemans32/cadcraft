use cadcraft_geom::Vec2;

use super::*;
use crate::{Common, Drawing, EntityKind, Space};

fn cable(d: &mut Drawing, circuit: &str, a: (f64, f64), b: (f64, f64)) -> crate::Handle {
    let p = CableParams::new(circuit, CableUsage::Power, HvacUnits { mm_per_unit: 1.0 });
    d.add_cable(&Space::Model, Common::default(), p, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
}

fn device(d: &mut Drawing, kind: DeviceKind, circuit: &str, at: (f64, f64)) -> crate::Handle {
    let mut p = DeviceParams::new(kind, "", HvacUnits { mm_per_unit: 1.0 });
    p.circuit = circuit.into();
    d.add_device(&Space::Model, Common::default(), &p, Vec2::new(at.0, at.1), 0.0).unwrap()
}

#[test]
fn a_circuit_is_read_from_its_name_and_sized_by_its_current_and_its_voltage_drop() {
    let mut d = Drawing::new_metric();
    for i in 0..10 {
        device(&mut d, DeviceKind::Socket, "TD1-C1", (i as f64 * 1000.0, 0.0));
    }
    let panel = DeviceParams { name: "TD1".into(), ..DeviceParams::new(DeviceKind::Panel, "TD1", HvacUnits::default()) };
    d.add_device(&Space::Model, Common::default(), &panel, Vec2::new(-1000.0, 0.0), 0.0).unwrap();
    let c1 = cable(&mut d, "TD1-C1", (0.0, 0.0), (15000.0, 0.0));
    cable(&mut d, "TD1-C1", (15000.0, 0.0), (30000.0, 0.0));
    let r = d.circuit_reports(&CircuitOptions::default());
    assert_eq!(r.len(), 1);
    let c = &r[0];
    // 10 sockets of 500 W: 5000 W / (230 V x 0.9) = 24.2 A, a 25 A breaker; 4 mm² in conduit (24 A is not enough at 2.5 mm²), 30 m long.
    assert_eq!((c.devices, c.power_w, c.cable_length_m, c.panel.as_str(), c.panel_drawn), (10, 5000.0, 30.0, "TD1", true));
    assert_eq!((c.rating_a, c.thermal_section_mm2, c.required_section_mm2), (Some(25.0), Some(4.0), Some(4.0)));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // A section of 1.5 mm² drawn is too small, in both ways.
    d.edit_circuit("TD1-C1", &CircuitChange { section_mm2: Some(Some(1.5)), ..CircuitChange::default() }).unwrap();
    let c = &d.circuit_reports(&CircuitOptions::default())[0];
    assert!(c.warnings.iter().any(|w| w.contains("below the one the current needs")), "{:?}", c.warnings);
    assert!(c.warnings.iter().any(|w| w.contains("voltage drop")), "{:?}", c.warnings);
    // Sizing writes the section and the rating on the cables, and the circuit is then right.
    let after = d.size_circuits(&CircuitOptions::default(), None, true).unwrap();
    assert_eq!((after[0].section_mm2, after[0].protection_a), (Some(4.0), Some(25.0)));
    assert!(after[0].ok(), "{:?}", after[0].warnings);
    assert_eq!(cable_of(d.entity(c1).unwrap()).unwrap().size_text(), "3G4");
}

#[test]
fn a_long_lighting_circuit_needs_a_section_for_its_voltage_drop_and_the_style_follows_a_rename() {
    let mut d = Drawing::new_metric();
    for i in 0..8 {
        device(&mut d, DeviceKind::Light, "TD2-E1", (i as f64 * 10_000.0, 0.0));
    }
    cable(&mut d, "TD2-E1", (0.0, 0.0), (80_000.0, 0.0));
    let c = &d.circuit_reports(&CircuitOptions::default())[0];
    // 8 x 40 W = 320 W is 1.5 A: the current needs 1.5 mm², but 80 m at 3 % asks more.
    assert_eq!(c.usage, "power", "the cable says what the circuit is for");
    assert!(c.drop_section_mm2.is_some() && c.thermal_section_mm2 == Some(1.5), "{c:?}");
    // Renaming moves the cables and the devices, with the style.
    let colour = d.network_style("TD2-E1").unwrap().color;
    assert_eq!(d.rename_circuit("td2-e1", "TD2-E9").unwrap(), 9);
    assert_eq!(d.circuit_reports(&CircuitOptions::default()).len(), 1);
    assert_eq!(d.network_style("TD2-E9").unwrap().color, colour);
    assert!(d.rename_circuit("TD2-E9", "\u{7}").is_err());
}

#[test]
fn equipment_on_a_circuit_adds_its_power_and_hostile_values_are_refused() {
    let mut d = Drawing::new_metric();
    let m = standard_equipment_models().into_iter().next().unwrap();
    let mut q = EquipmentParams::from_model(&m, "GE1", HvacUnits::default());
    q.electric_kw = Some(11.0);
    q.circuit = "TD1-V1".into();
    d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
    cable(&mut d, "TD1-V1", (0.0, 0.0), (20_000.0, 0.0));
    d.edit_circuit("TD1-V1", &CircuitChange { phases: Some(ElecPhases::Three), cos_phi: Some(0.85), ..CircuitChange::default() }).unwrap();
    let c = &d.circuit_reports(&CircuitOptions::default())[0];
    assert_eq!((c.hvac, c.power_w, c.phases.as_str()), (1, 11_000.0, "three"));
    assert!(c.current_a > 18.0 && c.current_a < 19.5, "{}", c.current_a);
    assert!(DeviceParams { power_w: f64::NAN, ..DeviceParams::new(DeviceKind::Socket, "P1", HvacUnits::default()) }.validate().is_err());
    assert!(CableParams { cos_phi: 0.0, ..CableParams::new("C", CableUsage::Power, HvacUnits::default()) }.validate().is_err());
    assert!(CableParams { section_mm2: Some(f64::INFINITY), ..CableParams::new("C", CableUsage::Power, HvacUnits::default()) }.validate().is_err());
}

/// The width and the height of the first outline (a closed polyline) a device's symbol draws, in millimetres.
fn outline_mm(p: &DeviceParams) -> (f64, f64) {
    let pieces = p.generate().unwrap();
    let EntityKind::LwPolyline(l) = &pieces[0].kind else { panic!("the first piece is the outline") };
    let xs = l.vertices.iter().map(|v| v.p.x);
    let ys = l.vertices.iter().map(|v| v.p.y);
    let span = |it: &mut dyn Iterator<Item = f64>| {
        let v: Vec<f64> = it.collect();
        v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
    };
    (span(&mut xs.clone()), span(&mut ys.clone()))
}

#[test]
fn a_recessed_light_is_a_luminaire_of_600_by_600_for_a_false_ceiling() {
    let units = HvacUnits { mm_per_unit: 1.0 };
    let (ceiling, recessed) = (DeviceParams::new(DeviceKind::Light, "", units), DeviceParams::new(DeviceKind::Recessed, "", units));
    // The same properties as the ceiling light: lighting, the same power, flux, height, tag and layer.
    assert!(recessed.kind.is_light() && !recessed.kind.is_emergency());
    assert_eq!((recessed.power_w, recessed.flux_lm, recessed.height_mm), (ceiling.power_w, ceiling.flux_lm, ceiling.height_mm));
    assert_eq!((recessed.kind.tag_prefix(), recessed.layer()), (ceiling.kind.tag_prefix(), ceiling.layer()));
    assert_eq!(outline_mm(&recessed), (600.0, 600.0));
    assert_eq!(DeviceKind::parse("recessedLight600x600"), Some(DeviceKind::Recessed));
    assert_eq!(DeviceKind::parse("Recessed light 600x600"), Some(DeviceKind::Recessed));
    assert_eq!(DeviceKind::ALL.iter().filter(|k| **k == DeviceKind::Recessed).count(), 1);
    // It survives the block reference's data.
    let back = DeviceParams::from_xdata(&recessed.to_xdata().unwrap()).unwrap();
    assert_eq!(back, recessed);
}

#[test]
fn a_distribution_board_has_the_size_and_the_underside_that_are_given() {
    let units = HvacUnits { mm_per_unit: 1.0 };
    let mut board = DeviceParams::new(DeviceKind::Panel, "TD1", units);
    // Without a size, the board is the usual 1000 x 600 x 400 and its plan is 600 x 400 as it was before the sizes could be given.
    assert_eq!((board.board_mm(), outline_mm(&board)), ((1000.0, 600.0, 400.0), (600.0, 400.0)));
    (board.board_height_mm, board.board_width_mm, board.board_depth_mm, board.height_mm) = (Some(2000.0), Some(800.0), Some(250.0), 0.0);
    assert_eq!((board.board_mm(), outline_mm(&board), board.height_mm), ((2000.0, 800.0, 250.0), (800.0, 250.0), 0.0));
    // The size and the underside are kept with the object.
    assert_eq!(DeviceParams::from_xdata(&board.to_xdata().unwrap()).unwrap(), board);
    // A size out of what a board can be is refused.
    for bad in [0.0, 10.0, 6000.0, f64::NAN, f64::INFINITY] {
        let sets: [fn(&mut DeviceParams, f64); 3] =
            [|b, v| b.board_height_mm = Some(v), |b, v| b.board_width_mm = Some(v), |b, v| b.board_depth_mm = Some(v)];
        for set in sets {
            let mut b = board.clone();
            set(&mut b, bad);
            assert!(b.validate().is_err() && b.generate().is_err(), "{bad} mm");
        }
    }
}

#[test]
fn every_photovoltaic_device_is_drawn_as_its_box_on_its_own_layer_and_keeps_its_size() {
    let units = HvacUnits { mm_per_unit: 1.0 };
    for kind in DeviceKind::ALL.into_iter().filter(|k| k.is_pv()) {
        let mut p = DeviceParams::new(kind, "X1", units);
        let (_, w, d) = p.board_mm();
        assert_eq!(outline_mm(&p), (w, d), "{kind:?}: the plan shows its width by its depth");
        assert_eq!(p.layer(), PV_DEVICE_LAYER, "{kind:?}");
        assert_eq!(DeviceKind::parse(kind.name()), Some(kind));
        // A size typed over: the plan follows it and the object keeps it.
        p.board_width_mm = Some(w + 100.0);
        assert!(outline_mm(&p).0 > w, "{kind:?}");
        assert_eq!(DeviceParams::from_xdata(&p.to_xdata().unwrap()).unwrap(), p);
    }
}

#[test]
fn a_socket_block_counts_each_of_its_outlets_and_a_fire_device_is_on_its_red_layer() {
    let units = HvacUnits { mm_per_unit: 1.0 };
    let mut block = DeviceParams::new(DeviceKind::SocketBlock, "P1", units);
    let one = block.power_w;
    block.outlets = Some(3);
    block.data_outlets = Some(1);
    assert_eq!((block.total_power_w(), block.outlets()), (3.0 * one, (3, 1)));
    assert!(block.label_text().contains("3PC+1RJ"));
    assert_eq!(DeviceParams::from_xdata(&block.to_xdata().unwrap()).unwrap(), block);
    // A plain socket is drawn and kept as before.
    let socket = DeviceParams::new(DeviceKind::Socket, "P2", units);
    assert_eq!(socket.total_power_w(), socket.power_w);
    assert!(!serde_json::to_string(&socket).unwrap().contains("utlets"));
    for kind in DeviceKind::ALL.into_iter().filter(|k| k.is_fire() || k.is_fire_fighting()) {
        let p = DeviceParams::new(kind, "X", units);
        assert_eq!(p.layer(), FIRE_ALARM_LAYER);
        assert!(p.generate().unwrap().len() > 2, "{kind:?}");
    }
}
