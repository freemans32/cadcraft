use cadcraft_geom::Vec2;
use cadcraft_hvac::{DesignCriteria, Fitting, SegmentKind, size_network};

use super::*;
use crate::{Common, Drawing, EntityKind, Handle, Space};

fn ahu() -> AhuParams {
    AhuParams {
        name: "CTA1".into(),
        kind: AhuKind::DoubleFlow,
        ports: vec![],
        width_mm: 1000.0,
        depth_mm: 600.0,
        flow_m3h: None,
        pressure_pa: None,
        extract_flow_m3h: None,
        extract_pressure_pa: None,
        hood: None,
        hood_air: None,
        fresh_flow_m3h: None,
        fresh_pressure_pa: None,
        exhaust_flow_m3h: None,
        exhaust_pressure_pa: None,
        recovery: None,
        typed_flows: Vec::new(),
        port_sizes: Vec::new(),
        port_levels_mm: Vec::new(),
        height_mm: None,
        model: String::new(),
        weight_kg: None,
        coils: AhuCoils::default(),
        electric_kw: None,
        circuit: String::new(),
        address: String::new(),
        show_address: true,
        hide_label: false,
        label_height_mm: 100.0,
        bottom_mm: None,
        stand: None,
        units: HvacUnits::default(),
    }
}

fn duct(diameter_mm: f64) -> DuctParams {
    DuctParams {
        length: 1.0,
        diameter_mm,
        imposed: false,
        kind: DuctKind::Auto,
        kind_found: None,
        air: AirDirection::Supply,
        air_set: false,
        flow_m3h: None,
        velocity: None,
        shape: DuctShape::Round,
        width_mm: 0.0,
        height_mm: 0.0,
        flexible: false,
        reducer: None,
        reducer_len_mm: None,
        supports: None,
        reducer_shape: None,
        label_shift_mm: None,
        kept_edge: None,
        hide_label: false,
        extra_m: 0.0,
        subnetwork: String::new(),
        subnetwork_colour: None,
        cut_deg: [0.0, 0.0],
        cut_down: [false, false],
        piece_mm: None,
        piece_mark: String::new(),
        piece_used_mm: 0.0,
        piece_from_end: false,
        elbow: None,
        trim_start_mm: 0.0,
        trim_end_mm: 0.0,
        flow_set: false,
        insulation: None,
        cap_start: false,
        cap_end: false,
        flow_forward: None,
        open_flow_m3h: None,
        gaps_mm: Vec::new(),
        covers: Vec::new(),
        jogs: Vec::new(),
        level_mm: None,
        end_level_mm: None,
        steps: Vec::new(),
        bottom_mm: None,
        label_height_mm: 100.0,
        units: HvacUnits::default(),
    }
}

fn add_duct(d: &mut Drawing, a: (f64, f64), b: (f64, f64)) -> Handle {
    d.add_duct(&Space::Model, Common::default(), duct(200.0), Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
}

fn add_terminal(d: &mut Drawing, at: (f64, f64), flow: f64) -> Handle {
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == "SQ600-160").unwrap();
    let t = TerminalParams { model, flow_m3h: flow, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() };
    d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(at.0, at.1), 0.0).unwrap()
}

/// The unit at the origin, a trunk along x to a tee at (6000, 0) with an elbow up to a terminal
/// at (6000, 3000) and a straight branch to a terminal at (9000, 0).
fn tee_and_elbow() -> (Drawing, [Handle; 3], Handle) {
    let mut d = Drawing::new_metric();
    let unit = d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let trunk = add_duct(&mut d, (500.0, 0.0), (6000.0, 0.0));
    let up = add_duct(&mut d, (6000.0, 0.0), (6000.0, 3000.0));
    let straight = add_duct(&mut d, (6000.0, 0.0), (9000.0, 0.0));
    add_terminal(&mut d, (6000.0, 3000.0), 300.0);
    add_terminal(&mut d, (9000.0, 0.0), 450.0);
    (d, [trunk, up, straight], unit)
}

#[test]
fn a_duct_and_a_unit_survive_their_extended_data() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (3000.0, 4000.0));
    let (p, a, b) = d.duct_ends(h).unwrap();
    assert!((p.length - 5000.0).abs() < 1e-9 && (p.length_m() - 5.0).abs() < 1e-9);
    assert!(a.near(Vec2::ZERO, 1e-9) && b.near(Vec2::new(3000.0, 4000.0), 1e-9));
    assert_eq!(DuctParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
    assert_eq!(AhuParams::from_xdata(&ahu().to_xdata().unwrap()), Some(ahu()));
    // One kind of data is not read as the other.
    assert_eq!(DuctParams::from_xdata(&ahu().to_xdata().unwrap()), None);
}

#[test]
fn bad_ducts_and_units_are_refused() {
    let mut d = Drawing::new_metric();
    assert!(d.add_duct(&Space::Model, Common::default(), duct(200.0), Vec2::ZERO, Vec2::ZERO).is_err(), "no length");
    assert!(d.add_duct(&Space::Model, Common::default(), duct(200.0), Vec2::new(f64::NAN, 0.0), Vec2::ZERO).is_err());
    assert!(d.add_duct(&Space::Model, Common::default(), duct(5.0), Vec2::ZERO, Vec2::new(1000.0, 0.0)).is_err(), "diameter");
    assert!(d.add_duct(&Space::Model, Common::default(), duct(200.0), Vec2::ZERO, Vec2::new(1e12, 0.0)).is_err(), "longer than 10 km");
    assert!(AhuParams { width_mm: 0.0, ..ahu() }.validate().is_err());
    assert!(AhuParams { name: " ".into(), ..ahu() }.validate().is_err());
    assert!(d.model.is_empty(), "nothing was added");
}

fn text_of(pieces: &[HvacPiece]) -> crate::Text {
    pieces.iter().find_map(|p| if let EntityKind::Text(t) = &p.kind { Some(t.clone()) } else { None }).expect("a label")
}

/// The open polylines of `pieces` (the sides of a run, the arcs of its elbows), not the flanges and sleeves that are closed.
fn open_polylines(pieces: &[HvacPiece]) -> usize {
    pieces.iter().filter(|p| matches!(&p.kind, EntityKind::LwPolyline(l) if !l.closed)).count()
}

/// The vertices of each polyline of `pieces`.
fn polylines(pieces: &[HvacPiece]) -> Vec<Vec<Vec2>> {
    pieces
        .iter()
        .filter_map(|p| if let EntityKind::LwPolyline(l) = &p.kind { Some(l.vertices.iter().map(|v| v.p).collect()) } else { None })
        .collect()
}

#[test]
fn a_duct_label_reads_upright_whichever_way_it_runs() {
    let p = DuctParams { length: 1000.0, ..duct(200.0) };
    assert_eq!(text_of(&p.generate(false).unwrap()).rotation, 0.0);
    assert!((text_of(&p.generate(true).unwrap()).rotation - std::f64::consts::PI).abs() < 1e-12);
    // The two sides are a diameter apart.
    let sides = polylines(&p.generate(false).unwrap());
    assert_eq!(sides.len(), 2);
    assert_eq!((sides[0][0].y, sides[1][0].y), (100.0, -100.0));
    assert_eq!(sides[0].len(), 2, "a rigid side is a straight line");
}

#[test]
fn a_flexible_duct_is_drawn_as_bellows_above_which_its_label_sits() {
    let p = DuctParams { length: 1000.0, flexible: true, ..duct(125.0) };
    let pieces = p.generate(false).unwrap();
    let sides = polylines(&pieces);
    // Many teeth along each side, bulging outwards, within the run.
    assert!(sides[0].len() > 8 && sides[0].len() == sides[1].len());
    assert!(sides[0].iter().all(|v| v.y >= 62.5 - 1e-9 && v.y <= 62.5 * 1.3 + 1e-9), "bulges outwards only");
    assert!(sides[0].iter().any(|v| v.y > 62.5) && sides[0].iter().any(|v| (v.y - 62.5).abs() < 1e-9));
    assert!((sides[0][0].x).abs() < 1e-9 && (sides[0].last().unwrap().x - 1000.0).abs() < 1e-9);
    assert!(text_of(&pieces).insert.y > 62.5, "the label is above the duct");
    // A very long flexible duct keeps a bounded number of vertices.
    let long = DuctParams { length: 9000.0, flexible: true, units: HvacUnits { mm_per_unit: 1000.0 }, ..duct(125.0) };
    assert!(polylines(&long.generate(false).unwrap())[0].len() <= 2_001);
}

#[test]
fn a_reducer_is_drawn_as_a_cone_where_the_run_joins_one_of_another_diameter() {
    let at_start =
        DuctParams { length: 1000.0, reducer: Some(DuctReducer { from_mm: 250.0, at_end: false, across_mm: 0.0, from_size: None }), ..duct(160.0) };
    let sides = polylines(&at_start.generate(false).unwrap());
    // From the larger radius at the start to the run's own, 15° cone: (125 - 80) / tan 15° = 168 mm long.
    assert_eq!(sides[0][0], Vec2::new(0.0, 125.0));
    assert!((sides[0][1].x - 45.0 / 15f64.to_radians().tan()).abs() < 1e-6 && (sides[0][1].y - 80.0).abs() < 1e-9);
    assert_eq!(sides[0].last().copied(), Some(Vec2::new(1000.0, 80.0)));
    // At the far end it is the other way round.
    let at_end = DuctParams { reducer: Some(DuctReducer { from_mm: 250.0, at_end: true, across_mm: 0.0, from_size: None }), ..at_start.clone() };
    let sides = polylines(&at_end.generate(false).unwrap());
    assert_eq!(sides[0].first().copied(), Some(Vec2::new(0.0, 80.0)));
    assert_eq!(sides[0].last().copied(), Some(Vec2::new(1000.0, 125.0)));
    // A short run keeps room for itself: the cone is at most 40 % of it.
    let short =
        DuctParams { length: 100.0, reducer: Some(DuctReducer { from_mm: 630.0, at_end: false, across_mm: 0.0, from_size: None }), ..duct(160.0) };
    assert!(polylines(&short.generate(false).unwrap())[0][1].x <= 40.0 + 1e-9);
}

#[test]
fn sizing_draws_a_reducer_where_the_diameter_changes() {
    let (mut d, [trunk, up, straight], _) = tee_and_elbow();
    let net = d.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d.apply_duct_report(&net, &report).unwrap();
    let diam = |h| d.duct_ends(h).unwrap().0.diameter_mm;
    let red = |h| d.duct_ends(h).unwrap().0.reducer;
    assert_eq!(red(trunk), None, "the run leaving the unit joins nothing");
    for h in [up, straight] {
        match (diam(h) != diam(trunk), red(h)) {
            (true, Some(r)) => assert_eq!((r.from_mm, r.at_end), (diam(trunk), false), "the child starts at the trunk's end"),
            (false, None) => {}
            other => panic!("{other:?}"),
        }
    }
    assert!([up, straight].iter().any(|h| red(*h).is_some()), "the trunk and a child differ in this network");
    // Sizing again after the diameters are equal removes the reducer.
    let (mut p, ..) = d.duct_ends(trunk).unwrap();
    p.imposed = true;
    p.diameter_mm = diam(up);
    d.regenerate_duct(trunk, &p).unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d.apply_duct_report(&net, &report).unwrap();
    assert_eq!(d.duct_ends(up).unwrap().0.reducer, None);
}

#[test]
fn a_flexible_run_is_rougher_in_the_network() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (3000.0, 0.0));
    let flex = DuctParams { flexible: true, ..duct(160.0) };
    d.add_duct(&Space::Model, Common::default(), flex, Vec2::new(3000.0, 0.0), Vec2::new(3000.0, -1000.0)).unwrap();
    add_terminal(&mut d, (3000.0, -1000.0), 150.0);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments.iter().map(|s| s.roughness_mm).collect::<Vec<_>>(), [None, Some(FLEX_ROUGHNESS_MM)]);
}

#[test]
fn the_network_is_read_from_where_the_ends_meet() {
    let (d, [trunk, up, straight], unit) = tee_and_elbow();
    let nets = d.duct_networks().unwrap();
    assert_eq!(nets.len(), 1);
    let n = &nets[0];
    assert_eq!(n.ahu, unit);
    assert_eq!(n.ducts, [trunk, straight, up], "the straightest run first at a tee");
    assert!(n.dangling.is_empty() && n.unconnected.is_empty());
    let s = &n.network.segments;
    assert_eq!(s.iter().map(|x| x.parent).collect::<Vec<_>>(), [None, Some(0), Some(0)]);
    assert!((s[0].length_m - 5.5).abs() < 1e-9);
    assert_eq!(s[1].fittings, [Fitting::TeeStraight]);
    assert_eq!(s[2].fittings, [Fitting::TeeBranch, Fitting::Elbow90]);
    assert_eq!(s[0].kind, SegmentKind::Main, "the trunk carries two terminals");
    assert_eq!((s[1].kind, s[2].kind), (SegmentKind::Connection, SegmentKind::Connection));
    assert_eq!(s[1].terminal.map(|t| t.flow_m3h), Some(450.0));
    assert_eq!(s[2].terminal.map(|t| t.flow_m3h), Some(300.0));
    // The terminal's own pressure drop travels with it.
    assert_eq!(s[1].terminal.map(|t| t.pressure_drop_pa), Some(15.0));
}

#[test]
fn a_network_is_sized_and_the_diameters_written_back() {
    let (mut d, [trunk, ..], unit) = tee_and_elbow();
    let net = d.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    assert!((report.total_flow_m3h - 750.0).abs() < 1e-9);
    d.apply_duct_report(&net, &report).unwrap();
    let (p, ..) = d.duct_ends(trunk).unwrap();
    assert_eq!(p.diameter_mm, report.segments[0].diameter_mm);
    assert_eq!(p.flow_m3h, Some(750.0));
    assert!(p.velocity.is_some_and(|v| v > 0.0));
    let u = ahu_of(d.entity(unit).unwrap()).unwrap();
    assert_eq!(u.flow_m3h, Some(750.0));
    assert!(u.pressure_pa.is_some_and(|p| p > 0.0));
    // Reading again gives the same network: sizing changed no connection.
    assert_eq!(d.duct_networks().unwrap()[0].network.segments.len(), 3);
}

#[test]
fn an_imposed_diameter_is_kept_by_sizing() {
    let (mut d, [trunk, ..], _) = tee_and_elbow();
    let (mut p, ..) = d.duct_ends(trunk).unwrap();
    p.diameter_mm = 630.0;
    p.imposed = true;
    d.regenerate_duct(trunk, &p).unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments[0].diameter_mm, Some(630.0));
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d.apply_duct_report(&net, &report).unwrap();
    assert_eq!(d.duct_ends(trunk).unwrap().0.diameter_mm, 630.0);
}

#[test]
fn a_duct_to_no_terminal_is_left_out_and_a_lost_terminal_is_reported() {
    let (mut d, _, _) = tee_and_elbow();
    let stub = add_duct(&mut d, (9000.0, 0.0), (9000.0, -2000.0));
    let lost = add_terminal(&mut d, (20000.0, 20000.0), 100.0);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.dangling, [stub]);
    assert_eq!(net.unconnected, [lost]);
    assert_eq!(net.ducts.len(), 3, "the stub is not sized");
    assert!(size_network(&net.network, &DesignCriteria::default()).is_ok());
}

#[test]
fn a_duct_starts_a_branch_in_the_middle_of_another() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0));
    assert_eq!(d.split_duct_at(&Space::Model, h, Vec2::new(1000.0, 500.0), 5.0).unwrap(), None, "off the duct");
    assert_eq!(d.split_duct_at(&Space::Model, h, Vec2::new(2.0, 0.0), 5.0).unwrap(), None, "at its end");
    let second = d.split_duct_at(&Space::Model, h, Vec2::new(1500.0, 2.0), 5.0).unwrap().unwrap();
    let (p1, a1, b1) = d.duct_ends(h).unwrap();
    let (p2, a2, b2) = d.duct_ends(second).unwrap();
    assert!((p1.length - 1500.0).abs() < 1e-6 && (p2.length - 2500.0).abs() < 1e-6);
    assert!(a1.near(Vec2::ZERO, 1e-9) && b1.near(a2, 1e-6) && b2.near(Vec2::new(4000.0, 0.0), 1e-6));
    assert_eq!(p2.diameter_mm, p1.diameter_mm);
}

#[test]
fn hostile_drawings_do_not_panic_the_network_reading() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // A closed loop of ducts through the unit, and a duct that starts and ends in it.
    add_duct(&mut d, (0.0, 0.0), (1000.0, 0.0));
    add_duct(&mut d, (1000.0, 0.0), (1000.0, 1000.0));
    add_duct(&mut d, (1000.0, 1000.0), (0.0, 0.0));
    let nets = d.duct_networks().unwrap();
    assert!(nets[0].network.segments.is_empty(), "no terminal: nothing to size");
}

#[test]
fn a_duct_started_near_the_face_of_a_unit_is_connected_to_it() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // The unit is 1000 mm wide: its face is at x = 500. 60 mm off is a click near it, 300 mm is not.
    add_duct(&mut d, (560.0, 0.0), (3000.0, 0.0));
    add_terminal(&mut d, (3000.0, 0.0), 100.0);
    assert_eq!(d.duct_networks().unwrap()[0].network.segments.len(), 1);
    let mut far = Drawing::new_metric();
    far.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut far, (800.0, 0.0), (3000.0, 0.0));
    add_terminal(&mut far, (3000.0, 0.0), 100.0);
    assert!(far.duct_networks().unwrap()[0].network.segments.is_empty());
}

/// The unit turned a quarter turn at the origin, a duct up from its face that ends in the middle of
/// a run laid between two terminals (the run has no end there).
fn stub_into_a_run(offset_mm: f64) -> Drawing {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, std::f64::consts::FRAC_PI_2).unwrap();
    add_duct(&mut d, (-2000.0, 2500.0), (2000.0, 2500.0));
    add_duct(&mut d, (0.0, 500.0), (offset_mm, 2500.0));
    add_terminal(&mut d, (-2000.0, 2500.0), 150.0);
    add_terminal(&mut d, (2000.0, 2500.0), 150.0);
    d
}

#[test]
fn a_duct_ending_in_the_middle_of_a_run_is_not_a_tee_until_the_run_is_cut() {
    let mut d = stub_into_a_run(0.0);
    assert!(d.duct_networks().unwrap()[0].network.segments.is_empty(), "read as it is, the stub leads nowhere");
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 1);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments.len(), 3, "the stub and the two halves of the run");
    assert!(net.unconnected.is_empty() && net.dangling.is_empty());
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    assert!((report.total_flow_m3h - 300.0).abs() < 1e-9);
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 0, "cutting twice changes nothing");
}

#[test]
fn a_duct_snapped_to_the_side_of_a_run_still_meets_it() {
    // Snapping to the lines of a duct lands a radius (100 mm) off its axis.
    let mut d = stub_into_a_run(100.0);
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 1);
    assert_eq!(d.duct_networks().unwrap()[0].network.segments.len(), 3);
}

#[test]
fn a_terminal_in_the_middle_of_a_run_cuts_it() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (6000.0, 0.0));
    add_terminal(&mut d, (3000.0, 0.0), 100.0);
    add_terminal(&mut d, (6000.0, 0.0), 100.0);
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 1);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments.len(), 2);
    assert!(net.unconnected.is_empty());
}

fn extract_duct(d: &mut Drawing, a: (f64, f64), b: (f64, f64)) -> Handle {
    let p = DuctParams { air: AirDirection::Extract, air_set: true, ..duct(200.0) };
    d.add_duct(&Space::Model, Common::default(), p, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
}

fn extract_terminal(d: &mut Drawing, at: (f64, f64), flow: f64) -> Handle {
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == "EX125").unwrap();
    let t =
        TerminalParams { model, flow_m3h: flow, air: AirDirection::Extract, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() };
    d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(at.0, at.1), 0.0).unwrap()
}

/// A double-flux unit: supply ducts and terminals above it, extract ones below.
fn double_flux() -> Drawing {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 100.0), (4000.0, 100.0));
    add_terminal(&mut d, (4000.0, 100.0), 300.0);
    extract_duct(&mut d, (500.0, -100.0), (4000.0, -100.0));
    extract_terminal(&mut d, (4000.0, -100.0), 250.0);
    d
}

#[test]
fn a_double_flux_unit_has_a_supply_and_an_extract_network_each_with_its_own_terminals() {
    let d = double_flux();
    let nets = d.duct_networks().unwrap();
    assert_eq!(nets.iter().map(|n| n.air).collect::<Vec<_>>(), [AirDirection::Supply, AirDirection::Extract]);
    for n in &nets {
        assert_eq!(n.network.segments.len(), 1, "{:?}", n.air);
        assert!(n.unconnected.is_empty());
    }
    assert_eq!(nets[0].network.segments[0].terminal.map(|t| t.flow_m3h), Some(300.0));
    assert_eq!(nets[1].network.segments[0].terminal.map(|t| t.flow_m3h), Some(250.0));
}

#[test]
fn each_network_gives_its_flow_to_the_unit_and_the_label_shows_both() {
    let mut d = double_flux();
    for net in d.duct_networks().unwrap() {
        let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
        d.apply_duct_report(&net, &report).unwrap();
    }
    let unit = d.model.iter().find_map(|e| ahu_of(e)).unwrap();
    assert_eq!((unit.flow_m3h, unit.extract_flow_m3h), (Some(300.0), Some(250.0)));
    assert!(unit.pressure_pa.is_some() && unit.extract_pressure_pa.is_some());
    // The label with the figures is the second text (the unit's code comes first, the collars' tags last).
    let text =
        unit.generate().unwrap().into_iter().filter_map(|p| if let EntityKind::Text(t) = p.kind { Some(t.value) } else { None }).nth(1).unwrap();
    assert!(text.contains("S 300 / E 250 m³/h"), "{text}");
}

#[test]
fn a_terminal_on_a_duct_of_the_other_air_direction_is_not_connected() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // A supply duct the user fixed by hand: a terminal of the other direction at its end is not reached.
    let fixed = DuctParams { air_set: true, ..duct(200.0) };
    d.add_duct(&Space::Model, Common::default(), fixed, Vec2::new(500.0, 0.0), Vec2::new(4000.0, 0.0)).unwrap();
    let wrong = extract_terminal(&mut d, (4000.0, 0.0), 250.0);
    let net = d.duct_networks().unwrap().remove(0);
    assert!(net.network.segments.is_empty(), "no supply terminal at the end");
    assert_eq!(net.unconnected, [wrong]);
}

/// A unit, a trunk along x and a short duct that drops from it to the top edge of a terminal's
/// face: where a user clicks (a snap to the face), not the terminal's centre.
fn drop_to_the_face(end_y: f64) -> Drawing {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (3000.0, 0.0));
    add_duct(&mut d, (3000.0, 0.0), (3000.0, end_y));
    // The face is 600 mm: its top edge is 300 mm above the centre.
    add_terminal(&mut d, (3000.0, -1000.0), 150.0);
    d
}

#[test]
fn a_duct_ending_on_the_face_of_a_terminal_reaches_it() {
    for end_y in [-700.0, -800.0, -1000.0] {
        let d = drop_to_the_face(end_y);
        let net = d.duct_networks().unwrap().remove(0);
        assert!(net.unconnected.is_empty(), "end at {end_y}");
        assert_eq!(net.network.segments.len(), 2, "end at {end_y}");
    }
    // Past the face by a few hundred millimetres it does not.
    let net = drop_to_the_face(-400.0).duct_networks().unwrap().remove(0);
    assert_eq!(net.unconnected.len(), 1);
}

#[test]
fn a_duct_ending_on_the_face_of_a_turned_terminal_reaches_it() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (3000.0, 0.0));
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == "RG300x150").unwrap();
    let t =
        TerminalParams { model, flow_m3h: 100.0, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() };
    // A 300 x 150 grille turned a quarter turn: 150 mm wide along x, 300 along y. Its near end is 150 mm off.
    d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(3140.0, 0.0), std::f64::consts::FRAC_PI_2).unwrap();
    assert!(d.duct_networks().unwrap()[0].unconnected.is_empty());
}

/// The sports hall's trap: extract terminals at the ends of ducts nobody gave a direction to.
#[test]
fn ducts_left_on_auto_take_the_direction_of_the_terminals_they_serve() {
    let mut d = Drawing::new_metric();
    // A collar names its direction; a unit whose collars say nothing useful leaves it to the terminals.
    let unit = AhuParams { ports: vec![AirDirection::Extract; 4], ..ahu() };
    d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (4000.0, 0.0));
    let t = extract_terminal(&mut d, (4000.0, 0.0), 250.0);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.air, AirDirection::Extract);
    assert!(net.unconnected.is_empty(), "{:?}", net.unconnected);
    assert_eq!(net.network.segments[0].terminal.map(|x| x.flow_m3h), Some(250.0));
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d.apply_duct_report(&net, &report).unwrap();
    let duct = d.model.iter().find_map(|e| duct_of(e).map(|p| (e.handle, p))).unwrap();
    assert_eq!(duct.1.air, AirDirection::Extract, "the duct is now drawn as an extract duct");
    assert!(!duct.1.air_set, "but it stays on auto");
    assert_eq!(d.entity(duct.0).unwrap().common.layer, DUCT_EXTRACT_LAYER);
    assert_eq!(ahu_of(d.model.iter().find(|e| ahu_of(e).is_some()).unwrap()).unwrap().extract_flow_m3h, Some(250.0));
    let _ = t;
    // The collar is tried first, but a terminal that says otherwise still turns the network round.
    let (mut tp, ..) = (air_terminal_of(d.model.iter().find(|e| air_terminal_of(e).is_some()).unwrap()).unwrap(), 0);
    tp.air = AirDirection::Supply;
    let h = d.model.iter().find(|e| air_terminal_of(e).is_some()).unwrap().handle;
    d.regenerate_air_terminal(h, &tp).unwrap();
    assert_eq!(d.duct_networks().unwrap()[0].air, AirDirection::Supply);
}

#[test]
fn a_double_flux_unit_with_both_trees_on_auto_keeps_them_apart() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 100.0), (4000.0, 100.0));
    add_terminal(&mut d, (4000.0, 100.0), 300.0);
    add_duct(&mut d, (500.0, -100.0), (4000.0, -100.0));
    extract_terminal(&mut d, (4000.0, -100.0), 250.0);
    let nets = d.duct_networks().unwrap();
    assert_eq!(nets.iter().map(|n| n.air).collect::<Vec<_>>(), [AirDirection::Supply, AirDirection::Extract]);
    assert!(nets.iter().all(|n| n.network.segments.len() == 1 && n.unconnected.is_empty()));
    assert_eq!(nets[0].network.segments[0].terminal.map(|x| x.flow_m3h), Some(300.0));
    assert_eq!(nets[1].network.segments[0].terminal.map(|x| x.flow_m3h), Some(250.0));
}

fn rect_duct(w: f64, h: f64) -> DuctParams {
    DuctParams { shape: DuctShape::Rectangular, width_mm: w, height_mm: h, diameter_mm: 343.0, ..duct(200.0) }
}

#[test]
fn a_rectangular_duct_is_drawn_as_wide_as_its_width_and_labelled_with_its_sides() {
    let p = DuctParams { length: 1000.0, ..rect_duct(400.0, 250.0) };
    assert_eq!((p.plan_width_mm(), p.size_label().as_str()), (400.0, "400×250"));
    let pieces = p.generate(false).unwrap();
    let sides = polylines(&pieces);
    assert_eq!((sides[0][0].y, sides[1][0].y), (200.0, -200.0), "400 mm wide in plan");
    assert!(text_of(&pieces).value.starts_with("400×250"));
    assert!(DuctParams { width_mm: 5.0, ..p.clone() }.validate().is_err());
    assert!(DuctParams { height_mm: f64::NAN, ..p.clone() }.validate().is_err());
    // A round duct is unchanged.
    assert_eq!(DuctParams { length: 1000.0, ..duct(200.0) }.size_label(), "Ø200");
    // And the shape survives its data.
    assert_eq!(DuctParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
}

fn zone(name: &str, void: f64, bottom: Option<f64>, outline: &[(f64, f64)]) -> ZoneParams {
    ZoneParams {
        name: name.into(),
        void_height_mm: void,
        bottom_mm: bottom,
        note: String::new(),
        outline: outline.iter().map(|&(x, y)| Vec2::new(x, y)).collect(),
        label_height_mm: 100.0,
        units: HvacUnits::default(),
    }
}

/// A unit and a trunk reaching four 300 m³/h diffusers by connections, all under a zone of `void`
/// mm available (none when `void` is `None`).
fn hall(void: Option<f64>) -> Drawing {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let mut from = 500.0;
    for x in [2000.0, 4000.0, 6000.0, 8000.0] {
        add_duct(&mut d, (from, 0.0), (x, 0.0));
        add_duct(&mut d, (x, 0.0), (x, -1500.0));
        add_terminal(&mut d, (x, -1500.0), 300.0);
        from = x;
    }
    if let Some(v) = void {
        let all = zone("Plenum", v, None, &[(-1000.0, -2500.0), (9500.0, -2500.0), (9500.0, 1000.0), (-1000.0, 1000.0)]);
        d.add_zone(&Space::Model, Common::default(), all).unwrap();
    }
    d
}

fn size_all(d: &mut Drawing) -> cadcraft_hvac::NetworkReport {
    let net = d.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d.apply_duct_report(&net, &report).unwrap();
    report
}

#[test]
fn the_height_available_less_the_margin_goes_to_every_run_of_the_network() {
    let d = hall(Some(350.0));
    let net = d.duct_networks().unwrap().remove(0);
    assert!(net.network.segments.iter().all(|s| s.max_height_mm == Some(250.0)), "350 less the 100 mm margin");
    assert!(hall(None).duct_networks().unwrap()[0].network.segments.iter().all(|s| s.max_height_mm.is_none()));
    let net = d.duct_networks_with_margin(50.0).unwrap().remove(0);
    assert!(net.network.segments.iter().all(|s| s.max_height_mm == Some(300.0)), "a margin of 50 mm");
}

#[test]
fn a_zone_wins_over_a_space_where_the_duct_runs_in_it() {
    let mut d = hall(None);
    // A room over everything with 350 mm available, and a beam over the trunk's left part with 200.
    let room = SpaceParams {
        name: "Salle".into(),
        room: cadcraft_hvac::RoomUse::Office,
        occupants: 1,
        collective: true,
        flow_m3h: None,
        void_height_mm: Some(350.0),
        outline: vec![Vec2::new(0.0, 0.0), Vec2::new(10500.0, 0.0), Vec2::new(10500.0, 3500.0), Vec2::new(0.0, 3500.0)],
        label_height_mm: 100.0,
        label_at: None,
        options: Default::default(),
        units: HvacUnits::default(),
    };
    d.add_space(&Space::Model, Common::default(), SpaceParams { void_height_mm: Some(350.0), ..room }).unwrap();
    // The room's first point is its origin: it sits at (0, 0); move it so it holds the whole hall.
    let space = d.model.iter().find(|e| space_of(e).is_some()).unwrap().handle;
    d.modify_entity(space, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.insert.x = -1000.0;
            i.insert.y = -2500.0;
        }
    })
    .unwrap();
    d.add_zone(&Space::Model, Common::default(), zone("Poutre", 200.0, None, &[(0.0, -500.0), (3000.0, -500.0), (3000.0, 500.0), (0.0, 500.0)]))
        .unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    let heights: Vec<_> = net.network.segments.iter().map(|s| s.max_height_mm).collect();
    // The first trunk piece (midpoint x = 1250) is under the beam; its neighbours are not.
    assert_eq!(heights[0], Some(100.0), "200 less the margin, under the beam");
    assert!(heights[1..].contains(&Some(250.0)), "the room's 350 elsewhere: {heights:?}");
}

#[test]
fn a_zone_is_drawn_hatched_with_its_height_and_altitude_written_in_it() {
    let z = zone("Poutre P3", 280.0, Some(2450.0), &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 600.0), (0.0, 600.0)]);
    let pieces = z.generate().unwrap();
    assert!(pieces.iter().any(|p| matches!(p.kind, EntityKind::Hatch(_))));
    assert!(pieces.iter().any(|p| matches!(p.kind, EntityKind::LwPolyline(_))));
    assert_eq!(text_of(&pieces).value, "Poutre P3 - Hauteur disponible 280 mm Ai:2.45", "readable by another program");
    // A note is written on a line of its own under it.
    let noted = ZoneParams { note: "Sous poutre".into(), ..z.clone() };
    let texts: Vec<String> =
        noted.generate().unwrap().iter().filter_map(|p| if let EntityKind::Text(t) = &p.kind { Some(t.value.clone()) } else { None }).collect();
    assert_eq!(texts, ["Poutre P3 - Hauteur disponible 280 mm Ai:2.45", "Sous poutre"]);
    assert!(ZoneParams { note: "x".repeat(201), ..z.clone() }.validate().is_err());
    assert!(pieces.iter().all(|p| p.layer == ZONE_LAYER));
    assert_eq!(ZoneParams::from_xdata(&z.to_xdata().unwrap()), Some(z.clone()));
    for bad in [
        ZoneParams { void_height_mm: 10.0, ..z.clone() },
        ZoneParams { void_height_mm: f64::NAN, ..z.clone() },
        ZoneParams { outline: z.outline[..2].to_vec(), ..z.clone() },
        ZoneParams { name: " ".into(), ..z.clone() },
        ZoneParams { bottom_mm: Some(f64::INFINITY), ..z.clone() },
    ] {
        assert!(bad.validate().is_err(), "{bad:?}");
    }
    // In the drawing: a block on its own layer, its outline read back in drawing coordinates.
    let mut d = Drawing::new_metric();
    let h = d
        .add_zone(&Space::Model, Common::default(), ZoneParams { outline: z.outline.iter().map(|p| *p + Vec2::new(100.0, 200.0)).collect(), ..z })
        .unwrap();
    let (_, outline) = d.zone_outline(h).unwrap();
    assert!(outline[0].near(Vec2::new(100.0, 200.0), 1e-9) && outline[2].near(Vec2::new(4100.0, 800.0), 1e-9));
    assert_eq!(d.entity(h).unwrap().common.layer, ZONE_LAYER);
}

#[test]
fn a_duct_crossing_a_zone_is_cut_at_its_edges_and_the_piece_inside_takes_its_height_and_altitude() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let trunk = add_duct(&mut d, (500.0, 0.0), (9000.0, 0.0));
    add_terminal(&mut d, (9000.0, 0.0), 300.0);
    d.add_zone(
        &Space::Model,
        Common::default(),
        zone("Poutre", 250.0, Some(2450.0), &[(3000.0, -800.0), (5000.0, -800.0), (5000.0, 800.0), (3000.0, 800.0)]),
    )
    .unwrap();
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 2, "in at x = 3000, out at x = 5000");
    assert_eq!(d.split_duct_taps(&Space::Model).unwrap(), 0, "cutting twice changes nothing");
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments.len(), 3);
    let (first, mid, last) = (&net.network.segments[0], &net.network.segments[1], &net.network.segments[2]);
    assert_eq!((first.max_height_mm, mid.max_height_mm, last.max_height_mm), (None, Some(150.0), None));
    assert_eq!(net.bottoms_mm, [None, Some(2450.0), None]);
    // Sized at 400 m³/h (about Ø160): round before and after, flat under the beam (150 mm tall), with
    // the altitude on its label, and a reducer where the section changes.
    let mut d2 = d.clone();
    let big = d2.model.iter().find(|e| air_terminal_of(e).is_some()).unwrap().handle;
    let (mut t, ..) = (air_terminal_of(d2.entity(big).unwrap()).unwrap(), 0);
    t.flow_m3h = 400.0;
    d2.regenerate_air_terminal(big, &t).unwrap();
    let net = d2.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    d2.apply_duct_report(&net, &report).unwrap();
    let pieces: Vec<_> = net.ducts.iter().map(|h| d2.duct_ends(*h).unwrap().0).collect();
    assert_eq!((pieces[0].shape, pieces[2].shape), (DuctShape::Round, DuctShape::Round));
    assert_eq!((pieces[1].shape, pieces[1].height_mm), (DuctShape::Rectangular, 150.0), "{:?}", pieces[1]);
    assert_eq!(pieces[1].bottom_mm, Some(2450.0));
    assert!(pieces[1].size_label().contains('×') && pieces[0].bottom_mm.is_none());
    let label = text_of(&pieces[1].generate(false).unwrap()).value;
    assert!(label.contains("Ai:2.45"), "{label}");
    assert!(pieces[1].reducer.is_some() || pieces[2].reducer.is_some(), "a reducer where the section changes");
    let _ = trunk;
}

#[test]
fn a_network_is_sized_round_where_it_fits_and_rectangular_where_it_does_not() {
    let mut d = hall(Some(350.0));
    let report = size_all(&mut d);
    let sizes: Vec<_> = d
        .duct_networks()
        .unwrap()
        .remove(0)
        .ducts
        .iter()
        .map(|h| {
            let (p, ..) = d.duct_ends(*h).unwrap();
            (p.shape, p.width_mm, p.height_mm, p.size_label())
        })
        .collect();
    // The trunk starts with 1200 m³/h: too big to be round in 250 mm; the connections are round.
    let trunk = &sizes[0];
    assert_eq!(trunk.0, DuctShape::Rectangular, "{sizes:?}");
    assert_eq!(trunk.2, 250.0);
    assert!(trunk.1 % 50.0 == 0.0 && trunk.1 >= 250.0);
    assert!(sizes.iter().filter(|s| s.0 == DuctShape::Round).count() >= 3, "{sizes:?}");
    assert!(sizes.iter().filter(|s| s.0 == DuctShape::Round).all(|s| s.1 == 0.0 && s.3.starts_with('Ø')));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    // A drawing with no height available is all round, as before.
    let mut d = hall(None);
    size_all(&mut d);
    assert!(d.model.iter().filter_map(|e| duct_of(e)).all(|p| p.shape == DuctShape::Round));
}

#[test]
fn a_reducer_is_drawn_where_a_round_run_meets_a_rectangular_one() {
    let mut d = hall(Some(350.0));
    size_all(&mut d);
    let net = d.duct_networks().unwrap().remove(0);
    let reducers: Vec<_> = net.ducts.iter().filter_map(|h| d.duct_ends(*h)).filter_map(|(p, ..)| p.reducer.map(|r| (p.shape, r.from_mm))).collect();
    // A round connection leaves the rectangular trunk: it starts from the trunk's width.
    assert!(reducers.iter().any(|(shape, from)| *shape == DuctShape::Round && *from >= 250.0), "{reducers:?}");
}

#[test]
fn a_section_the_user_imposed_is_kept_and_a_round_one_too() {
    let mut d = hall(Some(350.0));
    let trunk = d.duct_networks().unwrap()[0].ducts[0];
    let (mut p, ..) = d.duct_ends(trunk).unwrap();
    (p.shape, p.width_mm, p.height_mm, p.imposed) = (DuctShape::Rectangular, 500.0, 200.0, true);
    d.regenerate_duct(trunk, &p).unwrap();
    assert_eq!(d.duct_networks().unwrap()[0].network.segments[0].rect_mm, Some((500.0, 200.0)));
    size_all(&mut d);
    let (after, ..) = d.duct_ends(trunk).unwrap();
    assert_eq!((after.shape, after.width_mm, after.height_mm), (DuctShape::Rectangular, 500.0, 200.0));
    // Imposed round: no rectangle for the segment.
    let (mut q, ..) = d.duct_ends(trunk).unwrap();
    (q.shape, q.width_mm, q.height_mm, q.diameter_mm) = (DuctShape::Round, 0.0, 0.0, 315.0);
    d.regenerate_duct(trunk, &q).unwrap();
    let seg = d.duct_networks().unwrap()[0].network.segments[0].clone();
    assert_eq!((seg.diameter_mm, seg.rect_mm), (Some(315.0), None));
}

#[test]
fn a_height_too_small_for_any_duct_is_an_error_not_a_panic() {
    let d = hall(Some(150.0));
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.network.segments[0].max_height_mm, Some(50.0));
    // 50 mm is below the smallest side, but only when a round duct would not fit it: sizing says so.
    assert!(size_network(&net.network, &DesignCriteria::default()).is_err());
}

fn arcs(pieces: &[HvacPiece]) -> Vec<(Vec2, f64, f64, f64)> {
    pieces.iter().filter_map(|p| if let EntityKind::Arc(a) = &p.kind { Some((a.center.xy(), a.radius, a.start, a.end)) } else { None }).collect()
}

fn point_on(arc: &(Vec2, f64, f64, f64), angle: f64) -> Vec2 {
    arc.0 + Vec2::from_angle(angle) * arc.1
}

#[test]
fn an_elbow_is_two_arcs_that_meet_the_sides_of_the_run_without_a_gap() {
    // A 200 mm run of 3000 mm, turning 90° to the left or the right, entered at its start or its end.
    for (angle, at_end) in [(90.0, false), (-90.0, false), (90.0, true), (-90.0, true), (45.0, false), (-60.0, true)] {
        let mut p = DuctParams { length: 3000.0, ..duct(200.0) };
        let e = DuctElbow { angle_deg: angle, radius_mm: 200.0, at_end };
        p.elbow = Some(e);
        let t = e.tangent_mm();
        if at_end {
            p.trim_end_mm = t;
        } else {
            p.trim_start_mm = t;
        }
        let pieces = p.generate(false).unwrap();
        let a = arcs(&pieces);
        assert_eq!(a.len(), 2, "{angle} {at_end}");
        let radii = {
            let mut r: Vec<f64> = a.iter().map(|x| x.1).collect();
            r.sort_by(f64::total_cmp);
            r
        };
        assert_eq!(radii, [100.0, 300.0], "the inner and the outer arc of a 200 mm run bent on a 200 mm radius");
        // The run's own end of each arc is where its side now starts (or ends): no gap, no overlap.
        let sides = polylines(&pieces);
        let side_end = |side: &Vec<Vec2>| if at_end { *side.last().unwrap() } else { side[0] };
        let arc_ends: Vec<Vec2> = a.iter().flat_map(|x| [point_on(x, x.2), point_on(x, x.3)]).collect();
        for side in &sides {
            let e = side_end(side);
            assert!(arc_ends.iter().any(|p| p.near(e, 1e-6)), "{angle} {at_end}: the side ends at {e:?}, the arcs at {arc_ends:?}");
            assert!((e.x - if at_end { 3000.0 - t } else { t }).abs() < 1e-6, "the side is trimmed by the bend's tangent length");
        }
        // The arc's two ends are a quarter turn... the bend's own angle apart.
        let span = (a[0].3 - a[0].2).abs();
        assert!((span - angle.abs().to_radians()).abs() < 1e-9, "{span}");
    }
    // No elbow, no arc; and a bad one is refused.
    assert!(arcs(&DuctParams { length: 3000.0, ..duct(200.0) }.generate(false).unwrap()).is_empty());
    let mut bad = duct(200.0);
    bad.elbow = Some(DuctElbow { angle_deg: 0.0, radius_mm: 200.0, at_end: false });
    assert!(bad.validate().is_err());
    bad.elbow = Some(DuctElbow { angle_deg: 200.0, radius_mm: 200.0, at_end: false });
    assert!(bad.validate().is_err());
}

#[test]
fn sizing_draws_the_elbow_where_a_run_turns_and_trims_both_runs() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let east = add_duct(&mut d, (500.0, 0.0), (4000.0, 0.0));
    let north = add_duct(&mut d, (4000.0, 0.0), (4000.0, 3000.0));
    add_terminal(&mut d, (4000.0, 3000.0), 200.0);
    size_all(&mut d);
    let (up, ..) = d.duct_ends(east).unwrap();
    let (turn, ..) = d.duct_ends(north).unwrap();
    let e = turn.elbow.expect("the second run starts with an elbow");
    assert!((e.angle_deg - 90.0).abs() < 1e-9 && !e.at_end, "a left turn from east to north: {e:?}");
    let t = e.tangent_mm();
    assert!((t - e.radius_mm).abs() < 1e-6, "a 90° bend's tangent is its radius");
    assert_eq!((turn.trim_start_mm, turn.trim_end_mm), (t, 0.0));
    assert_eq!((up.trim_start_mm, up.trim_end_mm), (0.0, t), "the run before it is drawn short of the corner");
    assert_eq!(up.elbow, None);
    // A run of the other orientation: the north run drawn from its far end, turning right.
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (4000.0, 0.0));
    let south = add_duct(&mut d, (4000.0, -3000.0), (4000.0, 0.0));
    add_terminal(&mut d, (4000.0, -3000.0), 200.0);
    size_all(&mut d);
    let (p, ..) = d.duct_ends(south).unwrap();
    let e = p.elbow.expect("an elbow");
    assert!((e.angle_deg + 90.0).abs() < 1e-9 && e.at_end, "a right turn, entered by its end: {e:?}");
    assert_eq!((p.trim_start_mm, p.trim_end_mm), (0.0, e.tangent_mm()));
}

#[test]
fn a_tee_and_a_short_run_get_no_bend_and_a_tight_one_is_drawn_tighter() {
    // A tee has no bare elbow: nothing is drawn at the branch.
    let (mut d, [trunk, up, straight], _) = tee_and_elbow();
    size_all(&mut d);
    for h in [trunk, up, straight] {
        assert_eq!(d.duct_ends(h).unwrap().0.elbow, None);
    }
    // Two runs of 300 mm leave no room for a 250 mm radius bend: it is tightened to fit, and a run
    // too short for even a tight one is left as a corner.
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 0.0), (2500.0, 0.0));
    let short = add_duct(&mut d, (2500.0, 0.0), (2500.0, 300.0));
    add_terminal(&mut d, (2500.0, 300.0), 100.0);
    size_all(&mut d);
    let (p, ..) = d.duct_ends(short).unwrap();
    if let Some(e) = p.elbow {
        assert!(e.tangent_mm() <= 0.4 * 300.0 + 1e-9, "{e:?}");
    }
}

fn unit_of(kind: AhuKind) -> AhuParams {
    let (w, d) = kind.default_size_mm();
    AhuParams { kind, width_mm: w, depth_mm: d, ..ahu() }
}

fn polys(p: &[HvacPiece]) -> usize {
    p.iter().filter(|x| matches!(x.kind, EntityKind::LwPolyline(_))).count()
}

fn circles(p: &[HvacPiece]) -> usize {
    p.iter().filter(|x| matches!(x.kind, EntityKind::Circle(_))).count()
}

#[test]
fn each_kind_of_unit_is_drawn_with_its_own_parts_and_collars() {
    // Casing and inner panel, then the collars: two on each short side of a double-flux unit, one
    // at each end of a single-flux one and of a ventilation box.
    let expect = [(AhuKind::DoubleFlow, 2 + 4, 2), (AhuKind::SupplyUnit, 2 + 2, 1), (AhuKind::ExtractUnit, 2 + 2, 1), (AhuKind::VmcBox, 2 + 2, 1)];
    for (kind, polylines, fans) in expect {
        let pieces = unit_of(kind).generate().unwrap();
        assert_eq!((polys(&pieces), circles(&pieces)), (polylines, fans), "{kind:?}");
        assert!(pieces.iter().filter(|p| p.layer == by_block(AHU_LAYER)).count() > 0);
        assert!(text_of(&pieces).value.starts_with(kind.code()), "the code is written on the unit: {kind:?}");
    }
    // Each kind starts at its own size, and the parse takes the names a command gives and the French ones.
    let sizes: Vec<_> = AhuKind::ALL.iter().map(|k| k.default_size_mm()).collect();
    assert_eq!(sizes[3], (700.0, 550.0));
    assert!(sizes[3].0 < sizes[1].0, "a ventilation box is smaller than a unit");
    for (text, kind) in [
        ("doubleFlow", AhuKind::DoubleFlow),
        ("DF", AhuKind::DoubleFlow),
        ("supply", AhuKind::SupplyUnit),
        ("extraction", AhuKind::ExtractUnit),
        ("VMC", AhuKind::VmcBox),
    ] {
        assert_eq!(AhuKind::parse(text), Some(kind), "{text}");
        assert_eq!(AhuKind::parse(kind.name()), Some(kind));
    }
    assert_eq!(AhuKind::parse("boiler"), None);
}

#[test]
fn a_unit_saved_before_there_were_kinds_is_a_double_flux_one() {
    let old = r#"{"name":"CTA1","widthMm":1500.0,"depthMm":800.0}"#;
    let p: AhuParams = serde_json::from_str(old).unwrap();
    assert_eq!(p.kind, AhuKind::DoubleFlow);
    assert_eq!(AhuParams::from_xdata(&unit_of(AhuKind::VmcBox).to_xdata().unwrap()).map(|p| p.kind), Some(AhuKind::VmcBox));
}

#[test]
fn every_kind_of_unit_feeds_a_network_the_same_way() {
    for kind in AhuKind::ALL {
        let mut d = Drawing::new_metric();
        let (w, _) = kind.default_size_mm();
        // Every collar supplies, so the duct and its supply terminal agree whichever side the kind puts it on.
        let unit = AhuParams { ports: vec![AirDirection::Supply; kind.default_ports().len()], ..unit_of(kind) };
        d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
        add_duct(&mut d, (w / 2.0 + 150.0, 0.0), (w / 2.0 + 3000.0, 0.0));
        add_terminal(&mut d, (w / 2.0 + 3000.0, 0.0), 150.0);
        let net = d.duct_networks().unwrap().remove(0);
        assert_eq!(net.network.segments.len(), 1, "{kind:?}: a duct starting 150 mm off its face is connected");
    }
}

fn louvre(d: &mut Drawing, at: (f64, f64), flow: f64, air: AirDirection) -> Handle {
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == "LV600x400").unwrap();
    let t = TerminalParams { model, flow_m3h: flow, air, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() };
    d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(at.0, at.1), 0.0).unwrap()
}

/// A double-flux unit with its four connections, each a duct to the terminal of its own direction:
/// supply and extract above and below its right side, fresh air and exhaust on its left.
fn four_connections() -> Drawing {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &unit_of(AhuKind::DoubleFlow), Vec2::ZERO, 0.0).unwrap();
    // The unit is 2000 x 1000: its right face is at x = 1000, its left at x = -1000.
    add_duct(&mut d, (1100.0, 250.0), (5000.0, 250.0));
    add_terminal(&mut d, (5000.0, 250.0), 300.0);
    add_duct(&mut d, (5000.0, -250.0), (1100.0, -250.0));
    extract_terminal(&mut d, (5000.0, -250.0), 280.0);
    add_duct(&mut d, (-5000.0, 250.0), (-1100.0, 250.0));
    louvre(&mut d, (-5000.0, 250.0), 300.0, AirDirection::Fresh);
    add_duct(&mut d, (-1100.0, -250.0), (-5000.0, -250.0));
    louvre(&mut d, (-5000.0, -250.0), 280.0, AirDirection::Exhaust);
    d
}

#[test]
fn a_double_flux_unit_has_four_networks_supply_extract_fresh_air_and_exhaust() {
    let d = four_connections();
    let nets = d.duct_networks().unwrap();
    assert_eq!(
        nets.iter().map(|n| n.air).collect::<Vec<_>>(),
        [AirDirection::Supply, AirDirection::Extract, AirDirection::Fresh, AirDirection::Exhaust]
    );
    assert!(nets.iter().all(|n| n.network.segments.len() == 1 && n.unconnected.is_empty() && n.dangling.is_empty()), "{nets:?}");
    let flows: Vec<_> = nets.iter().map(|n| n.network.segments[0].terminal.map(|t| t.flow_m3h)).collect();
    assert_eq!(flows, [Some(300.0), Some(280.0), Some(300.0), Some(280.0)]);
}

#[test]
fn each_direction_gives_its_flow_to_the_unit_and_the_label_names_the_four() {
    let mut d = four_connections();
    for net in d.duct_networks().unwrap() {
        let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
        d.apply_duct_report(&net, &report).unwrap();
    }
    let unit = d.model.iter().find_map(|e| ahu_of(e)).unwrap();
    assert_eq!(
        (unit.flow_m3h, unit.extract_flow_m3h, unit.fresh_flow_m3h, unit.exhaust_flow_m3h),
        (Some(300.0), Some(280.0), Some(300.0), Some(280.0))
    );
    let text = text_of(&unit.generate().unwrap()).value;
    let all: String = unit
        .generate()
        .unwrap()
        .into_iter()
        .filter_map(|p| if let EntityKind::Text(t) = p.kind { Some(t.value) } else { None })
        .collect::<Vec<_>>()
        .join("|");
    assert!(all.contains("S 300 / E 280 / AN 300 / R 280 m³/h"), "{all} ({text})");
    // The ducts took the layer and colour of their direction.
    let layers: Vec<String> = d.model.iter().filter(|e| duct_of(e).is_some()).map(|e| e.common.layer.clone()).collect();
    for want in [DUCT_LAYER, DUCT_EXTRACT_LAYER, DUCT_FRESH_LAYER, DUCT_EXHAUST_LAYER] {
        assert!(layers.iter().any(|l| l == want), "{want}: {layers:?}");
    }
    use cadcraft_color::{Color, Rgb};
    assert_eq!(d.layer(DUCT_FRESH_LAYER).map(|l| l.color), Some(Color::True(Rgb(0x3c, 0xc8, 0x64))));
    assert_eq!(d.layer(DUCT_EXHAUST_LAYER).map(|l| l.color), Some(Color::True(Rgb(0xff, 0x9a, 0x1e))));
}

#[test]
fn an_arrow_on_each_duct_shows_the_way_the_air_runs() {
    let mut d = four_connections();
    for net in d.duct_networks().unwrap() {
        let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
        d.apply_duct_report(&net, &report).unwrap();
    }
    // The ducts were drawn: supply from the unit out; extract from its terminal in; fresh from its
    // louvre in; exhaust from the unit out. The air runs along each one's block x axis in all four.
    let ducts: Vec<_> = d.model.iter().filter_map(|e| duct_of(e).map(|p| (p.air, p.flow_forward))).collect();
    assert_eq!(ducts.len(), 4);
    for (air, forward) in &ducts {
        assert_eq!(*forward, Some(true), "{air:?}: drawn the way the air runs");
    }
    // A duct drawn the other way round has its arrow the other way: against its x axis.
    let mut e = Drawing::new_metric();
    e.add_ahu(&Space::Model, Common::default(), &unit_of(AhuKind::DoubleFlow), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut e, (5000.0, 250.0), (1100.0, 250.0));
    add_terminal(&mut e, (5000.0, 250.0), 300.0);
    let net = e.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    e.apply_duct_report(&net, &report).unwrap();
    let p = e.model.iter().find_map(|x| duct_of(x)).unwrap();
    assert_eq!(p.flow_forward, Some(false), "supply air leaves the unit, here toward -x");
    // And the arrow is drawn: three lines, the head at the way's end.
    let lines = p.generate(false).unwrap().iter().filter(|x| matches!(x.kind, EntityKind::Line(_))).count();
    assert!(lines >= 3, "the shaft and the two sides of the head");
    assert!(
        DuctParams { length: 3000.0, ..duct(200.0) }.generate(false).unwrap().iter().all(|x| !matches!(x.kind, EntityKind::Line(_))),
        "none before sizing"
    );
}

#[test]
fn a_louvre_is_drawn_with_arrows_of_its_direction_and_comes_in_standard_sizes() {
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == "LV600x400").unwrap();
    assert_eq!((model.kind, model.neck_mm, model.max_flow_m3h), (TerminalKind::Louvre, 400.0, 3000.0));
    let t = |air| TerminalParams { model: model.clone(), flow_m3h: 500.0, air, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() };
    for (air, layer) in [(AirDirection::Fresh, AIR_FRESH_LAYER), (AirDirection::Exhaust, AIR_EXHAUST_LAYER)] {
        let pieces = t(air).generate().unwrap();
        assert_eq!(pieces.iter().filter(|p| p.layer == layer).count(), 3, "one arrow: its shaft and two sides of the head");
        assert!(pieces.iter().all(|p| p.layer == by_block(AIR_TERMINAL_LAYER) || p.layer == layer));
    }
    // Fresh air comes toward the face, exhaust goes away from it: the head is at the face for the first.
    let heads = |air: AirDirection| -> f64 {
        let lines: Vec<_> = t(air)
            .generate()
            .unwrap()
            .into_iter()
            .filter(|p| p.layer == AIR_FRESH_LAYER || p.layer == AIR_EXHAUST_LAYER)
            .filter_map(|p| if let EntityKind::Line(l) = p.kind { Some((l.a.y, l.b.y)) } else { None })
            .collect();
        // The side lines of the head start at the tip.
        lines[1].0
    };
    assert!(heads(AirDirection::Fresh) < heads(AirDirection::Exhaust), "fresh air's tip is at the face, exhaust's farther out");
    for (text, want) in [
        ("fresh", AirDirection::Fresh),
        ("air neuf", AirDirection::Fresh),
        ("rejet", AirDirection::Exhaust),
        ("exhaust", AirDirection::Exhaust),
        ("reprise", AirDirection::Extract),
    ] {
        assert_eq!(AirDirection::parse(text), Some(want), "{text}");
    }
    assert!(AirDirection::Supply.leaves_the_unit() && AirDirection::Exhaust.leaves_the_unit());
    assert!(!AirDirection::Extract.leaves_the_unit() && !AirDirection::Fresh.leaves_the_unit());
}

#[test]
fn a_unit_saved_without_fresh_air_and_exhaust_reads_back_and_a_duct_to_a_louvre_is_its_own_network() {
    let old = r#"{"name":"CTA1","widthMm":1500.0,"depthMm":800.0,"flowM3h":300.0}"#;
    let p: AhuParams = serde_json::from_str(old).unwrap();
    assert_eq!((p.fresh_flow_m3h, p.exhaust_pressure_pa), (None, None));
    // A duct from the unit to a louvre alone: fresh air, though the duct was left on auto.
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (-3000.0, 0.0), (-500.0, 0.0));
    louvre(&mut d, (-3000.0, 0.0), 400.0, AirDirection::Fresh);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.air, AirDirection::Fresh);
    assert!(net.unconnected.is_empty(), "the louvre is reached");
}

#[test]
fn a_duct_on_a_collar_takes_the_direction_of_that_collar_and_the_roles_can_be_changed() {
    // The 1000 x 600 unit's collars: fresh air top left, exhaust bottom left, supply top right, extract bottom right.
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 300.0), (4000.0, 300.0));
    add_terminal(&mut d, (4000.0, 300.0), 300.0);
    add_duct(&mut d, (500.0, -300.0), (4000.0, -300.0));
    extract_terminal(&mut d, (4000.0, -300.0), 250.0);
    add_duct(&mut d, (-500.0, 300.0), (-4000.0, 300.0));
    louvre(&mut d, (-4000.0, 300.0), 300.0, AirDirection::Fresh);
    let airs = |d: &Drawing| d.duct_networks().unwrap().iter().map(|n| n.air).collect::<Vec<_>>();
    assert_eq!(airs(&d), [AirDirection::Supply, AirDirection::Extract, AirDirection::Fresh]);
    // Each collar is marked with an arrow and a tag of its direction.
    let marks = ahu().generate().unwrap();
    for layer in [AIR_SUPPLY_LAYER, AIR_EXTRACT_LAYER, AIR_FRESH_LAYER, AIR_EXHAUST_LAYER] {
        assert!(marks.iter().any(|p| p.layer == layer && matches!(p.kind, EntityKind::Text(_))), "{layer}");
    }
    // Turning the top right collar into an extract one: its supply terminal still wins, so nothing is left unread.
    let mut p = d.model.iter().find_map(|e| ahu_of(e)).unwrap();
    p.ports = vec![AirDirection::Fresh, AirDirection::Exhaust, AirDirection::Extract, AirDirection::Extract];
    let h = d.model.iter().find(|e| ahu_of(e).is_some()).unwrap().handle;
    d.regenerate_ahu(h, &p).unwrap();
    assert_eq!(airs(&d), [AirDirection::Supply, AirDirection::Extract, AirDirection::Fresh]);
    // A unit takes as many roles as it has collars.
    assert!(AhuParams { ports: vec![AirDirection::Supply], ..ahu() }.validate().is_err());
}

#[test]
fn a_duct_on_a_collar_with_no_terminal_is_an_open_end_of_that_collars_direction() {
    let flow = |n: &DuctNetwork| n.network.segments.first().and_then(|s| s.terminal).map(|t| t.flow_m3h);
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d, (500.0, 300.0), (4000.0, 300.0));
    add_terminal(&mut d, (4000.0, 300.0), 300.0);
    add_duct(&mut d, (500.0, -300.0), (4000.0, -300.0));
    extract_terminal(&mut d, (4000.0, -300.0), 250.0);
    // Fresh air and exhaust end in the open (a wall passage drawn by someone else): no terminal there.
    add_duct(&mut d, (-500.0, 300.0), (-4000.0, 300.0));
    let exhaust = add_duct(&mut d, (-500.0, -300.0), (-4000.0, -300.0));
    let nets = d.duct_networks().unwrap();
    let got: Vec<_> = nets.iter().map(|n| (n.air, flow(n))).collect();
    // Fresh air brings what the supply blows, exhaust takes what the extract draws.
    assert_eq!(
        got,
        [
            (AirDirection::Supply, Some(300.0)),
            (AirDirection::Extract, Some(250.0)),
            (AirDirection::Fresh, Some(300.0)),
            (AirDirection::Exhaust, Some(250.0))
        ]
    );
    assert!(nets.iter().all(|n| n.dangling.is_empty()));
    // A flow set on the open duct wins over the balance.
    let (mut p, ..) = d.duct_ends(exhaust).unwrap();
    p.open_flow_m3h = Some(120.0);
    d.regenerate_duct(exhaust, &p).unwrap();
    assert_eq!(d.duct_networks().unwrap().iter().find(|n| n.air == AirDirection::Exhaust).and_then(flow), Some(120.0));
}

#[test]
fn open_ducts_with_nothing_to_balance_against_need_a_flow_and_are_left_out_until_they_have_one() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let supply = add_duct(&mut d, (500.0, 300.0), (4000.0, 300.0));
    let net = d.duct_networks().unwrap().remove(0);
    assert!(net.network.segments.is_empty(), "no terminal and no flow to give it");
    assert_eq!(net.dangling, [supply]);
    let (mut p, ..) = d.duct_ends(supply).unwrap();
    p.open_flow_m3h = Some(500.0);
    d.regenerate_duct(supply, &p).unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!((net.air, net.network.segments.len(), net.dangling.len()), (AirDirection::Supply, 1, 0));
}

#[test]
fn a_unit_writes_its_make_dimensions_and_weight_beside_it_and_keeps_them_in_its_data() {
    let mut p = ahu();
    assert!(p.spec_lines().is_empty(), "nothing is written for what is not known");
    p.model = "CIAT FLOWAY RHE 5000".into();
    p.width_mm = 1600.0;
    p.depth_mm = 1510.0;
    p.height_mm = Some(1659.0);
    p.weight_kg = Some(600.0);
    assert_eq!(p.spec_lines(), ["CIAT FLOWAY RHE 5000", "Dim. 1600x1510x1659H", "Poids 600kg"]);
    let texts = |p: &AhuParams| p.generate().unwrap().iter().filter(|x| matches!(x.kind, EntityKind::Text(_))).count();
    assert_eq!(texts(&p), texts(&ahu()) + 3);
    let mut d = Drawing::new_metric();
    let h = d.add_ahu(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
    let back = ahu_of(d.entity(h).unwrap()).unwrap();
    assert_eq!((back.height_mm, back.weight_kg, back.model.as_str()), (Some(1659.0), Some(600.0), "CIAT FLOWAY RHE 5000"));
    assert!(AhuParams { height_mm: Some(0.0), ..ahu() }.validate().is_err());
    assert!(AhuParams { weight_kg: Some(-1.0), ..ahu() }.validate().is_err());
}

#[test]
fn a_compact_unit_has_its_collars_stacked_at_one_point_and_the_terminals_say_which_duct_is_which() {
    let compact = AhuParams { kind: AhuKind::StackedDoubleFlow, width_mm: 1600.0, depth_mm: 1510.0, ..ahu() };
    assert_eq!(AhuKind::parse("verticale"), Some(AhuKind::StackedDoubleFlow));
    // Exhaust over fresh air on the left, extract over supply on the right.
    assert_eq!(compact.roles(), [AirDirection::Exhaust, AirDirection::Fresh, AirDirection::Extract, AirDirection::Supply]);
    let tips = compact.port_tips();
    assert_eq!(tips[0].0, tips[1].0, "the two collars of the left end are at one point");
    assert_eq!(tips[2].0, tips[3].0, "and those of the right end");
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &compact, Vec2::ZERO, 0.0).unwrap();
    // Two ducts leave the same point, the first to an extract terminal, the second to a supply one.
    add_duct(&mut d, (800.0, 0.0), (4000.0, 300.0));
    extract_terminal(&mut d, (4000.0, 300.0), 250.0);
    add_duct(&mut d, (800.0, 0.0), (4000.0, -300.0));
    add_terminal(&mut d, (4000.0, -300.0), 300.0);
    let nets = d.duct_networks().unwrap();
    let mut airs: Vec<_> = nets.iter().map(|n| n.air).collect();
    airs.sort_by_key(|a| a.name());
    assert_eq!(airs, [AirDirection::Extract, AirDirection::Supply]);
    assert!(nets.iter().all(|n| n.network.segments.len() == 1 && n.dangling.is_empty()));
}

#[test]
fn two_open_ducts_on_stacked_collars_take_the_upper_and_the_lower_direction_in_turn() {
    let compact = AhuParams { kind: AhuKind::StackedDoubleFlow, width_mm: 1600.0, depth_mm: 1510.0, ..ahu() };
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &compact, Vec2::ZERO, 0.0).unwrap();
    // Extract and supply, each with a flow set on its open end: the first duct takes the upper collar's direction.
    let a = add_duct(&mut d, (800.0, 0.0), (4000.0, 300.0));
    let b = add_duct(&mut d, (800.0, 0.0), (4000.0, -300.0));
    for h in [a, b] {
        let (mut p, ..) = d.duct_ends(h).unwrap();
        p.open_flow_m3h = Some(400.0);
        d.regenerate_duct(h, &p).unwrap();
    }
    let nets = d.duct_networks().unwrap();
    let got: Vec<_> = nets.iter().map(|n| (n.air, n.ducts.clone())).collect();
    assert_eq!(got, [(AirDirection::Supply, vec![b]), (AirDirection::Extract, vec![a])]);
}

fn riser_at(d: &mut Drawing, at: (f64, f64), air: AirDirection, incoming: Option<f64>) -> Handle {
    let mut p = RiserParams {
        name: "VMC 3".into(),
        air,
        up: true,
        outline: vec![Vec2::new(0.0, 0.0), Vec2::new(600.0, 0.0), Vec2::new(600.0, 400.0), Vec2::new(0.0, 400.0)],
        incoming_flow_m3h: incoming,
        flow_m3h: None,
        flow_set: false,
        size: None,
        incoming_size: None,
        sided: false,
        floors: None,
        size_set: false,
        height_mm: None,
        label_height_mm: 100.0,
        units: HvacUnits::default(),
        cable: Default::default(),
    };
    for v in &mut p.outline {
        *v += Vec2::new(at.0, at.1);
    }
    d.add_riser(&Space::Model, Common::default(), p).unwrap()
}

#[test]
fn a_riser_is_where_the_ducts_of_a_floor_start_and_it_carries_the_floor_plus_the_other_floors() {
    let mut d = Drawing::new_metric();
    let r = riser_at(&mut d, (0.0, 0.0), AirDirection::Extract, Some(660.0));
    // Two extract terminals on a duct that starts in the shaft: 250 + 150 m³/h on this floor.
    add_duct(&mut d, (600.0, 200.0), (5000.0, 200.0));
    extract_terminal(&mut d, (5000.0, 200.0), 250.0);
    add_duct(&mut d, (3000.0, 200.0), (3000.0, 2000.0));
    extract_terminal(&mut d, (3000.0, 2000.0), 150.0);
    d.split_duct_taps(&Space::Model).unwrap();
    let nets = d.duct_networks().unwrap();
    assert_eq!(nets.len(), 1, "the riser is the only origin, and it has no empty twin");
    assert_eq!((nets[0].ahu, nets[0].air, nets[0].dangling.len()), (r, AirDirection::Extract, 0));
    // Sizing: the report's flow is the floor's, the riser adds the one typed from the other floors.
    let report = cadcraft_hvac::size_network(&nets[0].network, &DesignCriteria::default()).unwrap();
    assert_eq!(report.total_flow_m3h, 400.0);
    d.apply_duct_report(&nets[0], &report).unwrap();
    let p = riser_of(d.entity(r).unwrap()).unwrap();
    assert_eq!(p.flow_m3h, Some(1060.0));
    // 1060 m³/h in a 600 x 400 shaft less the margin: a round duct of the short side's room or a flat one.
    assert!(p.size.is_some_and(|s| s.width_mm() <= 500.0 || matches!(s, RiserSize::Rectangular { .. })), "{:?}", p.size);
    // A size typed is kept.
    let mut typed = p.clone();
    (typed.size, typed.size_set) = (Some(RiserSize::Round { diameter_mm: 250.0 }), true);
    d.regenerate_riser(r, &typed).unwrap();
    d.apply_duct_report(&nets[0], &report).unwrap();
    assert_eq!(riser_of(d.entity(r).unwrap()).unwrap().size, Some(RiserSize::Round { diameter_mm: 250.0 }));
}

#[test]
fn on_the_roof_the_ducts_of_a_unit_end_on_the_riser_with_the_flow_typed_on_it() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // The unit's extract collar (right, bottom of the default double-flux) to a riser that takes 900 m³/h.
    let r = riser_at(&mut d, (4000.0, -500.0), AirDirection::Extract, Some(900.0));
    add_duct(&mut d, (500.0, -300.0), (4100.0, -300.0));
    let nets = d.duct_networks().unwrap();
    assert_eq!(nets.len(), 1, "the unit reads the duct, the riser has none left: {nets:?}");
    assert_eq!((nets[0].air, nets[0].network.segments.len(), nets[0].dangling.len()), (AirDirection::Extract, 1, 0));
    assert_eq!(nets[0].network.segments[0].terminal.map(|t| t.flow_m3h), Some(900.0));
    assert_ne!(nets[0].ahu, r);
}

#[test]
fn a_stub_past_a_tee_leads_nowhere_but_takes_the_direction_of_the_network_it_hangs_on() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // An extract run from the lower right collar to a terminal, with a dead stub of 100 mm drawn
    // past a tee (left on the default, supply direction).
    add_duct(&mut d, (500.0, -300.0), (4000.0, -300.0));
    extract_terminal(&mut d, (4000.0, -300.0), 250.0);
    let stub = add_duct(&mut d, (2000.0, -300.0), (2000.0, -200.0));
    d.split_duct_taps(&Space::Model).unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!((net.air, net.dangling.as_slice()), (AirDirection::Extract, [stub].as_slice()));
    let report = cadcraft_hvac::size_network(&net.network, &DesignCriteria::default()).unwrap();
    assert_eq!(duct_of(d.entity(stub).unwrap()).unwrap().air, AirDirection::Supply, "it is not read yet");
    d.apply_duct_report(&net, &report).unwrap();
    assert_eq!(duct_of(d.entity(stub).unwrap()).unwrap().air, AirDirection::Extract, "it takes the colour of its network");
}

#[test]
fn a_vmc_box_only_extracts_and_exhausts() {
    let roles = AhuParams { kind: AhuKind::VmcBox, ..ahu() }.roles();
    assert!(roles.iter().all(|r| matches!(r, AirDirection::Extract | AirDirection::Exhaust)), "{roles:?}");
    assert_eq!(roles, vec![AirDirection::Extract, AirDirection::Exhaust], "one extraction and one exhaust, not two of each");
    assert_eq!(AhuParams { kind: AhuKind::VmcBox, ..ahu() }.port_tips().len(), 2);
}

#[test]
fn ducts_that_cross_are_found_a_tee_or_a_corner_is_not_one_and_the_one_that_passes_under_is_drawn_broken() {
    let mut d = Drawing::new_metric();
    let over = add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0));
    let under = add_duct(&mut d, (2000.0, -1500.0), (2000.0, 1500.0));
    // A tee (ends on the first one) and a corner (ends at its end) are junctions, not crossings.
    add_duct(&mut d, (1000.0, 0.0), (1000.0, 1500.0));
    add_duct(&mut d, (4000.0, 0.0), (4000.0, 1500.0));
    let all = d.duct_crossings();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((all[0].at, all[0].resolved), (Vec2::new(2000.0, 0.0), false));
    assert!([all[0].a, all[0].b].contains(&over) && [all[0].a, all[0].b].contains(&under));
    // Under: the width of the other (200) plus 30 mm on each side, across the crossing at 1500 mm from its start.
    let polylines = |d: &Drawing, h: Handle| {
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { return 0 };
        d.block(&i.block).unwrap().entities.iter().filter(|x| matches!(&x.kind, EntityKind::LwPolyline(l) if !l.closed)).count()
    };
    assert_eq!(polylines(&d, under), 2, "two sides, whole");
    let gap = d.pass_duct_under(under, over, 30.0).unwrap();
    assert_eq!(gap, [1500.0 - 130.0, 1500.0 + 130.0]);
    assert_eq!(polylines(&d, under), 4, "each side is in two pieces");
    assert!(d.duct_crossings()[0].resolved);
    // Ducts that do not cross are refused; a gap is kept when the duct is cut, each part keeping its own.
    let tee = d.model.iter().map(|e| e.handle).nth(2).unwrap();
    assert!(d.pass_duct_under(under, tee, 30.0).is_err());
    let second = d.split_duct_at(&Space::Model, under, Vec2::new(2000.0, 500.0), 10.0).unwrap().unwrap();
    let (first, rest) = (duct_of(d.entity(under).unwrap()).unwrap(), duct_of(d.entity(second).unwrap()).unwrap());
    assert_eq!((first.gaps_mm.clone(), rest.gaps_mm.len()), (vec![[1370.0, 1630.0]], 0), "the cut at 2000 is past the gap");
    assert!(DuctParams { gaps_mm: vec![[5.0, 1.0]], ..duct(200.0) }.validate().is_err());
}

#[test]
fn a_duct_that_goes_over_another_makes_four_45_degree_elbows_that_are_drawn_counted_and_kept_when_it_is_cut() {
    let mut d = Drawing::new_metric();
    let other = add_duct(&mut d, (0.0, 0.0), (6000.0, 0.0));
    let duct = add_duct(&mut d, (3000.0, -3000.0), (3000.0, 3000.0));
    let polylines = |d: &Drawing, h: Handle| {
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { return 0 };
        d.block(&i.block).unwrap().entities.iter().filter(|x| matches!(&x.kind, EntityKind::LwPolyline(l) if !l.closed)).count()
    };
    assert_eq!(polylines(&d, duct), 2);
    // Both 200 mm: it rises 200 + 50 = 250 mm, which takes 250 mm of length on each side of the flat
    // part, as wide as the other duct (200) and 30 mm of clearance each side.
    let jog = d.jog_duct_around(duct, other, false, None, 30.0).unwrap();
    assert_eq!((jog.centre_mm, jog.half_mm, jog.shift_mm, jog.down), (3000.0, 130.0, 250.0, false));
    assert_eq!(jog.elbows_mm(), [2620.0, 2870.0, 3130.0, 3380.0]);
    assert_eq!(polylines(&d, duct), 2 + 4, "the sides and the four elbows");
    // A dip is the same elbows the other way, labelled with the minus sign.
    let dip = d.jog_duct_around(duct, other, true, Some(300.0), 30.0).unwrap();
    assert!(dip.down && dip.shift_mm == 300.0);
    assert_eq!(duct_of(d.entity(duct).unwrap()).unwrap().jogs.len(), 1, "a new jog replaces the one it overlaps");
    // Too near an end for four elbows: refused. Ducts that do not cross: refused.
    let short = add_duct(&mut d, (500.0, -300.0), (500.0, 300.0));
    assert!(d.jog_duct_around(short, other, false, None, 30.0).is_err(), "the crossing is at 300 mm from the end, the four elbows need 380");
    let apart = add_duct(&mut d, (0.0, 2000.0), (5000.0, 2000.0));
    let apart2 = add_duct(&mut d, (0.0, 2500.0), (5000.0, 2500.0));
    assert!(d.jog_duct_around(apart, apart2, false, None, 30.0).is_err());
    // Cut on the side of the flat part: the jog stays on the part that holds it.
    let second = d.split_duct_at(&Space::Model, duct, Vec2::new(3000.0, 1500.0), 10.0).unwrap().unwrap();
    assert_eq!((duct_of(d.entity(duct).unwrap()).unwrap().jogs.len(), duct_of(d.entity(second).unwrap()).unwrap().jogs.len()), (1, 0));
    assert!(
        DuctParams { jogs: vec![DuctJog { centre_mm: 100.0, half_mm: 10.0, shift_mm: 250.0, down: false }], ..duct_with_length(1000.0) }
            .validate()
            .is_err()
    );
}

fn duct_with_length(mm: f64) -> DuctParams {
    DuctParams { length: mm, ..duct(200.0) }
}

#[test]
fn the_four_elbows_of_a_jog_are_in_the_losses_of_the_run() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let run = add_duct(&mut d, (500.0, -300.0), (6000.0, -300.0));
    extract_terminal(&mut d, (6000.0, -300.0), 250.0);
    let elbows = |d: &Drawing| {
        let net = d.duct_networks().unwrap().remove(0);
        net.network.segments[0].fittings.iter().filter(|f| **f == Fitting::Elbow45).count()
    };
    assert_eq!(elbows(&d), 0);
    let (mut p, ..) = d.duct_ends(run).unwrap();
    p.jogs = vec![DuctJog { centre_mm: 3000.0, half_mm: 130.0, shift_mm: 250.0, down: false }];
    d.regenerate_duct(run, &p).unwrap();
    assert_eq!(elbows(&d), 4);
}

#[test]
fn a_compact_unit_shows_one_collar_at_each_end_as_wide_as_its_orifices() {
    let polys = |p: &AhuParams| -> Vec<Vec<Vec2>> {
        p.generate()
            .unwrap()
            .into_iter()
            .filter_map(|x| match x.kind {
                EntityKind::LwPolyline(l) => Some(l.vertices.iter().map(|v| v.p).collect()),
                _ => None,
            })
            .collect()
    };
    let double = AhuParams { kind: AhuKind::DoubleFlow, width_mm: 1600.0, depth_mm: 1510.0, ..ahu() };
    let compact = AhuParams { kind: AhuKind::StackedDoubleFlow, ..double.clone() };
    // The casing twice, then the collars: four on a double-flux unit, two (one per end) on a compact one.
    assert_eq!((polys(&double).len(), polys(&compact).len()), (6, 4));
    // The orifices (right end: 1000 x 400 over a round 250) make the right collar 1000 mm wide, as plans draw it.
    let sized = AhuParams {
        port_sizes: vec![
            None,
            None,
            Some(RiserSize::Rectangular { width_mm: 1000.0, height_mm: 400.0 }),
            Some(RiserSize::Round { diameter_mm: 250.0 }),
        ],
        ..compact.clone()
    };
    let right = polys(&sized).into_iter().find(|p| p.iter().all(|v| v.x >= 799.9)).unwrap();
    let (lo, hi) = right.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v.y), hi.max(v.y)));
    assert_eq!(hi - lo, 1000.0);
    assert!(AhuParams { port_sizes: vec![None; 5], ..compact }.validate().is_err(), "one size per collar");
}

fn add_wide(d: &mut Drawing, a: (f64, f64), b: (f64, f64), diameter: f64) -> Handle {
    d.add_duct(&Space::Model, Common::default(), duct(diameter), Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
}

#[test]
fn a_duct_running_inside_the_width_of_another_passes_under_it_along_the_stretch_they_share() {
    let polylines = |d: &Drawing, h: Handle| {
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { return 0 };
        d.block(&i.block).unwrap().entities.iter().filter(|x| matches!(&x.kind, EntityKind::LwPolyline(l) if !l.closed)).count()
    };
    // Stacked collars: the supply (200) leaves in the width of the extract (650), 2000 of its 3000 mm, then turns away.
    let mut d = Drawing::new_metric();
    let big = add_wide(&mut d, (0.0, 0.0), (0.0, -3000.0), 650.0);
    let small = add_wide(&mut d, (0.0, 0.0), (0.0, -2000.0), 200.0);
    let turn = add_wide(&mut d, (0.0, -2000.0), (-3000.0, -2000.0), 200.0);
    let found = d.duct_crossings();
    assert_eq!(found.len(), 1, "the horizontal one starts on the axis: a corner, not a crossing; {found:?}");
    assert!(found[0].overlap && !found[0].resolved);
    assert_eq!((found[0].a, found[0].b), (small, big), "the narrower is the one that can lie under");
    assert!(found[0].at.near(Vec2::new(0.0, -1000.0), 1e-6), "the middle of the stretch: {:?}", found[0].at);
    // It lies under along the whole stretch: no side is drawn.
    assert_eq!(polylines(&d, small), 2);
    let gap = d.pass_duct_under(small, big, 30.0).unwrap();
    assert_eq!(gap, [0.0, 2000.0]);
    // Drawn whole (2 sides) with its hidden sides dashed (2): the mask over the other duct hides them while its layer is shown.
    assert_eq!(polylines(&d, small), 4, "wholly under the other");
    assert!(d.duct_crossings()[0].resolved);
    // The one that turns away comes out from under the other's edge: from its axis to its side, with the clearance.
    let gap = d.pass_duct_under(turn, big, 30.0).unwrap();
    assert!(gap[0] == 0.0 && (gap[1] - 355.0).abs() < 1e-6, "{gap:?}");
    // Named the wrong way round (the wide one first), the narrower is the one drawn under.
    let again = add_wide(&mut d, (0.0, -2500.0), (0.0, -2900.0), 200.0);
    let g = d.pass_duct_under(big, again, 30.0).unwrap();
    assert_eq!(g, [2500.0, 2900.0].map(|v| v - 2500.0).map(|v| v), "along the narrower duct");
    assert_eq!(duct_of(d.entity(again).unwrap()).unwrap().gaps_mm.len(), 1);
    assert!(duct_of(d.entity(big).unwrap()).unwrap().gaps_mm.is_empty(), "the wide one is never drawn under the narrow one");
    // A duct whose axis is inside the width lies under it, though a side sticks out a little (snapped to an edge) ...
    let sticking = add_wide(&mut d, (250.0, 0.0), (250.0, -2000.0), 200.0);
    assert!(d.pass_duct_under(sticking, big, 30.0).is_ok());
    // ... one whose axis is outside does not.
    let aside = add_wide(&mut d, (400.0, 0.0), (400.0, -2000.0), 200.0);
    assert!(d.pass_duct_under(aside, big, 30.0).is_err());
    // Two ducts that cross can be swapped: the one drawn broken is whole again.
    let mut x = Drawing::new_metric();
    let h = add_wide(&mut x, (-2000.0, 0.0), (2000.0, 0.0), 200.0);
    let v = add_wide(&mut x, (0.0, -2000.0), (0.0, 2000.0), 200.0);
    x.pass_duct_under(v, h, 30.0).unwrap();
    assert_eq!((duct_of(x.entity(v).unwrap()).unwrap().gaps_mm.len(), duct_of(x.entity(h).unwrap()).unwrap().gaps_mm.len()), (1, 0));
    x.pass_duct_under(h, v, 30.0).unwrap();
    assert_eq!((duct_of(x.entity(v).unwrap()).unwrap().gaps_mm.len(), duct_of(x.entity(h).unwrap()).unwrap().gaps_mm.len()), (0, 1), "swapped");
}

#[test]
fn a_change_of_level_between_runs_counts_two_elbows_in_the_losses_and_a_run_too_short_for_it_is_named() {
    let level = |d: &mut Drawing, h: Handle, mm: f64| {
        let (mut p, ..) = d.duct_ends(h).unwrap();
        p.level_mm = Some(mm);
        d.regenerate_duct(h, &p).unwrap();
    };
    let build = |second_end: f64, second_level: f64| {
        let mut d = Drawing::new_metric();
        d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
        let a = add_duct(&mut d, (500.0, -300.0), (2000.0, -300.0));
        let b = add_duct(&mut d, (2000.0, -300.0), (second_end, -300.0));
        extract_terminal(&mut d, (second_end, -300.0), 250.0);
        level(&mut d, a, 2500.0);
        level(&mut d, b, second_level);
        (d, b)
    };
    let elbows = |d: &Drawing| -> Vec<usize> {
        let net = d.duct_networks().unwrap().remove(0);
        net.network.segments.iter().map(|s| s.fittings.iter().filter(|f| **f == Fitting::Elbow45).count()).collect()
    };
    // The second run leaves the first 300 mm higher: two 45° elbows on it, none on the first.
    let (mut d, b) = build(5000.0, 2800.0);
    assert_eq!(elbows(&d), vec![0, 2]);
    let net = d.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    assert!(d.apply_duct_report(&net, &report).unwrap().is_empty());
    let step = duct_of(d.entity(b).unwrap()).unwrap().steps;
    assert_eq!(step.len(), 1);
    assert!((step[0].shift_mm - 300.0).abs() < 1e-9 && step[0].at_mm == 0.0);
    // The same level, or no level on one of them, makes no step.
    let (mut same, b2) = build(5000.0, 2800.0);
    level(&mut same, b2, 2500.0);
    assert_eq!(elbows(&same), vec![0, 0]);
    // A run of 600 mm cannot take a change of 600 mm and its margin: it is named, and nothing is drawn.
    let (mut short, b3) = build(2600.0, 3100.0);
    let net = short.duct_networks().unwrap().remove(0);
    let report = size_network(&net.network, &DesignCriteria::default()).unwrap();
    let warnings = short.apply_duct_report(&net, &report).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("too short") && warnings[0].contains("600"), "{warnings:?}");
    assert!(duct_of(short.entity(b3).unwrap()).unwrap().steps.is_empty());
    // A step is drawn: two elbows across the run and the change written.
    let drawn = d.entity(b).and_then(|e| if let EntityKind::Insert(i) = &e.kind { d.block(&i.block) } else { None }).unwrap();
    assert!(drawn.entities.iter().any(|e| matches!(&e.kind, EntityKind::Text(t) if t.value == "+300 \u{b7} 45\u{b0}")));
    assert!(
        DuctParams { steps: vec![DuctStep { at_mm: 0.0, shift_mm: 5.0 }], ..duct_with_length(1000.0) }.validate().is_err(),
        "a step is 20 mm or more"
    );
}

#[test]
fn the_lower_of_two_ducts_passes_under_by_their_altitudes_a_duct_inside_another_only_when_it_is_the_lower() {
    let at = |d: &mut Drawing, h: Handle, mm: Option<f64>| {
        let (mut p, ..) = d.duct_ends(h).unwrap();
        p.level_mm = mm;
        d.regenerate_duct(h, &p).unwrap();
    };
    let mut d = Drawing::new_metric();
    let over = add_duct(&mut d, (-2000.0, 0.0), (2000.0, 0.0));
    let under = add_duct(&mut d, (0.0, -2000.0), (0.0, 2000.0));
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 0, "no altitude, no choice");
    at(&mut d, over, Some(2800.0));
    at(&mut d, under, Some(2500.0));
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 1);
    assert_eq!((duct_of(d.entity(under).unwrap()).unwrap().gaps_mm.len(), duct_of(d.entity(over).unwrap()).unwrap().gaps_mm.len()), (1, 0));
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 0, "done once");
    // Inside the width of a wider duct: hidden only if it is the lower one.
    let mut o = Drawing::new_metric();
    let wide = add_wide(&mut o, (0.0, 0.0), (0.0, -3000.0), 650.0);
    let thin = add_wide(&mut o, (0.0, 0.0), (0.0, -2000.0), 200.0);
    at(&mut o, wide, Some(2500.0));
    at(&mut o, thin, Some(2800.0));
    assert_eq!(o.cross_ducts_by_altitude(30.0).unwrap(), 0, "the narrow one is above: it is not hidden");
    at(&mut o, thin, Some(2000.0));
    assert_eq!(o.cross_ducts_by_altitude(30.0).unwrap(), 1);
}

#[test]
fn a_rigid_run_carried_on_straight_by_another_takes_a_sleeve_or_a_male_male_reducer_and_two_flexibles_nothing() {
    let fittings = |rigid: bool, flex_mm: f64| {
        let mut d = Drawing::new_metric();
        d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
        let first = DuctParams { flexible: !rigid, ..duct(200.0) };
        d.add_duct(&Space::Model, Common::default(), first, Vec2::new(500.0, -300.0), Vec2::new(2500.0, -300.0)).unwrap();
        let flex = DuctParams { flexible: true, ..duct(flex_mm) };
        d.add_duct(&Space::Model, Common::default(), flex, Vec2::new(2500.0, -300.0), Vec2::new(4000.0, -300.0)).unwrap();
        add_terminal(&mut d, (4000.0, -300.0), 200.0);
        d.takeoff("").unwrap().fittings.into_iter().map(|c| (c.name, c.size, c.count)).collect::<Vec<_>>()
    };
    let same = fittings(true, 200.0);
    assert!(same.contains(&("Sleeve".into(), "Ø200".into(), 1)), "{same:?}");
    let narrower = fittings(true, 160.0);
    assert!(narrower.iter().any(|c| c.0 == "Reducer, male/male" && c.2 == 1) && !narrower.iter().any(|c| c.0 == "Sleeve"), "{narrower:?}");
    let soft = fittings(false, 200.0);
    assert!(!soft.iter().any(|c| c.0 == "Sleeve" || c.0.starts_with("Reducer")), "{soft:?}");
}

#[test]
fn the_takeoff_counts_the_sanitary_fixtures_by_kind() {
    let mut d = Drawing::new_metric();
    for (kind, at) in [(SanitaryKind::Washbasin, 0.0), (SanitaryKind::Washbasin, 1500.0), (SanitaryKind::WcFloor, 3000.0)] {
        let p = SanitaryParams::new(kind, HvacUnits::default());
        d.add_sanitary(&Space::Model, Common::default(), &p, Vec2::new(at, 0.0), 0.0).unwrap();
    }
    let q = d.takeoff("RDC").unwrap();
    let count = |n: &str| q.equipment.iter().filter(|c| c.name == n).map(|c| c.count).sum::<usize>();
    assert_eq!((count("Washbasin"), count("WC, floor-standing")), (2, 1), "{:?}", q.equipment);
}

#[test]
fn a_smaller_branch_is_counted_as_a_take_off_and_an_equal_one_as_a_tee() {
    let junction = |branch: f64| {
        let mut d = Drawing::new_metric();
        d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
        add_duct(&mut d, (500.0, -300.0), (4000.0, -300.0));
        add_terminal(&mut d, (4000.0, -300.0), 200.0);
        d.add_duct(&Space::Model, Common::default(), duct(branch), Vec2::new(2250.0, -300.0), Vec2::new(2250.0, 2500.0)).unwrap();
        add_terminal(&mut d, (2250.0, 2500.0), 150.0);
        d.split_duct_taps(&Space::Model).unwrap();
        d.takeoff("R+2").unwrap().fittings
    };
    let name_count = |f: &[CountQuantity], n: &str| f.iter().filter(|c| c.name == n).map(|c| c.count).sum::<usize>();
    let equal = junction(200.0);
    assert_eq!((name_count(&equal, "Tee"), name_count(&equal, "Branch take-off")), (1, 0), "{equal:?}");
    let smaller = junction(125.0);
    assert_eq!((name_count(&smaller, "Tee"), name_count(&smaller, "Branch take-off")), (0, 1), "{smaller:?}");
}

#[test]
fn the_takeoff_counts_fittings_accessories_risers_and_units_of_the_level() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    // A trunk with a tee: the run to the right, a branch going up from its middle, a terminal at the end of each.
    add_duct(&mut d, (500.0, -300.0), (4000.0, -300.0));
    add_terminal(&mut d, (4000.0, -300.0), 200.0);
    add_duct(&mut d, (2250.0, -300.0), (2250.0, 2500.0));
    add_terminal(&mut d, (2250.0, 2500.0), 150.0);
    d.split_duct_taps(&Space::Model).unwrap();
    let q = d.takeoff("R+2").unwrap();
    assert_eq!(q.level, "R+2");
    let count = |list: &[CountQuantity], name: &str| list.iter().filter(|c| c.name == name).map(|c| c.count).sum::<usize>();
    // One line for the junction, a tee as the branch is of the trunk's size.
    assert_eq!((count(&q.fittings, "Tee"), count(&q.fittings, "Branch take-off")), (1, 0), "{:?}", q.fittings);
    assert!(
        q.fittings.iter().any(|c| c.name == "Elbow 90°" || c.name == "Elbow 45°") || q.fittings.iter().all(|c| c.name.starts_with("Tee")),
        "{:?}",
        q.fittings
    );
    assert_eq!((q.totals.duct_count, q.totals.terminals), (3, 2), "the trunk was cut where the branch starts");
    // One model but two flows: a line for each, with the flow of each terminal (not the sum of the two).
    let mut lines: Vec<(usize, f64)> = q.terminals.iter().map(|t| (t.count, t.flow_m3h)).collect();
    lines.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(lines, vec![(1, 150.0), (1, 200.0)]);
    assert_eq!(q.units.len(), 1);
    assert_eq!(q.units[0].name, "CTA1");
    // A reducer is counted with the sizes it joins; an accessory by kind and diameter.
    let (mut p, ..) = d.duct_ends(d.model.iter().filter_map(|e| d.duct_ends(e.handle).map(|_| e.handle)).nth(1).unwrap()).unwrap();
    p.reducer = Some(DuctReducer { from_mm: 315.0, at_end: false, across_mm: 0.0, from_size: None });
    let h = d.model.iter().filter_map(|e| d.duct_ends(e.handle).map(|_| e.handle)).nth(1).unwrap();
    d.regenerate_duct(h, &p).unwrap();
    let q = d.takeoff("").unwrap();
    assert!(q.fittings.iter().any(|c| c.name == "Reducer" && c.size.starts_with("315 / ")), "{:?}", q.fittings);
    // CSV: cells separated by `;`, a cell with a `;` or a quote is quoted.
    let csv = q.to_csv(false);
    assert!(csv.starts_with("Level;\n") && csv.contains("Ducts\n"), "{csv}");
    let mut odd = q.clone();
    odd.level = "a;\"b\"".into();
    assert!(odd.to_csv(true).starts_with("Level;\"a;\"\"b\"\"\"\n"));
}

#[test]
fn a_supply_duct_lying_on_the_extract_duct_at_stacked_collars_is_not_read_as_part_of_it() {
    // The roof: a compact unit, an extract run (wide) and a supply run (narrow) both leave its collar,
    // one over the other, as far as M; there the extract goes straight on to its riser, the supply turns to its own.
    let compact = AhuParams { kind: AhuKind::StackedDoubleFlow, width_mm: 1600.0, depth_mm: 1510.0, ..ahu() };
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &compact, Vec2::ZERO, 0.0).unwrap();
    let run = |d: &mut Drawing, air: AirDirection, w: f64, a: (f64, f64), b: (f64, f64)| {
        let p = DuctParams { air, ..duct(w) };
        d.add_duct(&Space::Model, Common::default(), p, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
    };
    let (e1, s1) = (
        run(&mut d, AirDirection::Extract, 650.0, (800.0, 0.0), (3000.0, 0.0)),
        run(&mut d, AirDirection::Supply, 200.0, (800.0, 0.0), (3000.0, 0.0)),
    );
    let e2 = run(&mut d, AirDirection::Extract, 650.0, (3000.0, 0.0), (7000.0, 0.0));
    let s2 = run(&mut d, AirDirection::Supply, 200.0, (3000.0, 0.0), (3000.0, -4000.0));
    riser_at(&mut d, (6900.0, -300.0), AirDirection::Extract, Some(7000.0));
    riser_at(&mut d, (2900.0, -4100.0), AirDirection::Supply, Some(7000.0));
    let nets = d.duct_networks().unwrap();
    let mut got: Vec<_> = nets
        .iter()
        .map(|n| {
            (
                n.air,
                {
                    let mut v = n.ducts.clone();
                    v.sort();
                    v
                },
                n.dangling.len(),
            )
        })
        .collect();
    got.sort_by_key(|g| g.0 as u8);
    let mut sup = vec![s1, s2];
    let mut ext = vec![e1, e2];
    sup.sort();
    ext.sort();
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.contains(&(AirDirection::Supply, sup, 0)) && got.contains(&(AirDirection::Extract, ext, 0)), "{got:?}");
}

#[test]
fn a_stretch_under_another_duct_inside_an_elbows_trim_does_not_hide_the_run() {
    // Under the other duct only where the run bends (the last 355 mm, of which the elbow trims 710): the sides stay.
    let e = DuctElbow { angle_deg: -90.0, radius_mm: 710.0, at_end: true };
    let mut p = DuctParams { length: 12000.0, elbow: Some(e), trim_end_mm: 710.0, gaps_mm: vec![[11645.0, 12000.0]], ..duct(710.0) };
    assert_eq!(open_polylines(&p.generate(false).unwrap()), 2, "both sides drawn");
    // A stretch that does cut the straight part still cuts it.
    p.gaps_mm = vec![[5000.0, 6000.0]];
    assert_eq!(open_polylines(&p.generate(false).unwrap()), 4, "two stretches, two sides each");
}

#[test]
fn a_bend_mostly_under_another_duct_is_not_drawn() {
    let e = DuctElbow { angle_deg: -90.0, radius_mm: 710.0, at_end: true };
    let run = |gap: [f64; 2]| DuctParams { length: 12000.0, elbow: Some(e), trim_end_mm: 710.0, gaps_mm: vec![gap], ..duct(710.0) };
    assert_eq!(arcs(&run([11000.0, 11100.0]).generate(false).unwrap()).len(), 2, "the bend is clear of it");
    assert!(arcs(&run([11645.0, 12000.0]).generate(false).unwrap()).is_empty(), "half of the bend or more is under it");
}

#[test]
fn the_orifice_of_a_collar_is_found_in_a_drawing_in_metres_with_the_unit_turned() {
    // The unit's collars sit 0.1 m from the duct ends: in metres that is far less than a millimetre-sized threshold.
    let metres = HvacUnits { mm_per_unit: 1000.0 };
    let sized = Some(RiserSize::Rectangular { width_mm: 1580.0, height_mm: 776.0 });
    let compact =
        AhuParams { kind: AhuKind::StackedDoubleFlow, width_mm: 1600.0, depth_mm: 1810.0, port_sizes: vec![sized; 4], units: metres, ..ahu() };
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", 6);
    d.add_ahu(&Space::Model, Common::default(), &compact, Vec2::new(0.0, 5.0), 3.0 * std::f64::consts::FRAC_PI_2).unwrap();
    let run = |d: &mut Drawing, air: AirDirection, w: f64, a: (f64, f64), b: (f64, f64)| {
        let p = DuctParams { air, units: metres, ..duct(w) };
        d.add_duct(&Space::Model, Common::default(), p, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
    };
    // Both leave the lower face (collars at y = 5 - 0.9 - 0.1), the ducts ending 0.1 m from them.
    let ext = run(&mut d, AirDirection::Extract, 650.0, (0.0, 1.0), (0.0, 4.1));
    let sup = run(&mut d, AirDirection::Supply, 200.0, (0.0, 1.0), (0.0, 4.1));
    riser_at(&mut d, (-0.3, 0.8), AirDirection::Extract, Some(7000.0));
    let nets = d.duct_networks().unwrap();
    let widths: Vec<_> =
        nets.iter().flat_map(|n| n.ducts.iter().zip(&n.collar_widths_mm)).filter(|(h, _)| **h == ext || **h == sup).map(|(_, w)| *w).collect();
    assert!(!widths.is_empty() && widths.iter().all(|w| *w == Some(1580.0)), "{widths:?}");
}

#[test]
fn a_duct_passing_under_is_drawn_whole_with_a_mask_and_dashes_on_the_layer_of_the_duct_over_it() {
    let mut d = Drawing::new_metric();
    let under = add_wide(&mut d, (-2000.0, 0.0), (2000.0, 0.0), 200.0);
    let over = {
        let p = DuctParams { air: AirDirection::Extract, air_set: true, ..duct(400.0) };
        d.add_duct(&Space::Model, Common::default(), p, Vec2::new(0.0, -2000.0), Vec2::new(0.0, 2000.0)).unwrap()
    };
    // Something else drawn after both: the duct over must still end up above the one under.
    add_wide(&mut d, (5000.0, 5000.0), (6000.0, 5000.0), 200.0);
    d.pass_duct_under(under, over, 30.0).unwrap();
    let EntityKind::Insert(i) = &d.entity(under).unwrap().kind else { panic!("not a block reference") };
    let block = d.block(&i.block).unwrap();
    let on = |layer: &str, f: &dyn Fn(&EntityKind) -> bool| block.entities.iter().filter(|e| e.common.layer == layer && f(&e.kind)).count();
    let sides = block.entities.iter().filter(|e| matches!(&e.kind, EntityKind::LwPolyline(l) if !l.closed) && e.common.linetype == "ByLayer").count();
    assert_eq!(sides, 2, "the duct is whole");
    assert_eq!(on("M-HVAC-DUCT-EXTR", &|k| matches!(k, EntityKind::Wipeout(_))), 1, "one mask, on the layer of the duct over it");
    let dashed: Vec<_> = block.entities.iter().filter(|e| e.common.linetype == "HVAC_HIDDEN").collect();
    assert_eq!(dashed.len(), 2, "the two hidden sides");
    assert!(dashed.iter().all(|e| e.common.layer == "M-HVAC-DUCT-EXTR"));
    assert!(d.linetypes.iter().any(|l| l.name == "HVAC_HIDDEN"));
    assert_eq!(d.header.i64("WIPEOUTFRAME", 1), 0, "no frame round the masks");
    // The duct over comes after the one under in the draw order.
    let order: Vec<_> = d.model.iter().map(|e| e.handle).collect();
    assert!(order.iter().position(|h| *h == over) > order.iter().position(|h| *h == under));
    // The dashes cover the width of the duct over it (400 mm), the mask that and the clearance.
    let (p, ..) = d.duct_ends(under).unwrap();
    assert_eq!(p.covers.len(), 1);
    assert!((p.covers[0].dash_mm[1] - p.covers[0].dash_mm[0] - 400.0).abs() < 1e-6, "{:?}", p.covers[0]);
    assert!(p.covers[0].gap_mm[1] - p.covers[0].gap_mm[0] > 400.0);
    // When the duct over changes its air direction, the mask follows its layer.
    let (mut po, ..) = d.duct_ends(over).unwrap();
    po.air = AirDirection::Supply;
    d.regenerate_duct(over, &po).unwrap();
    let EntityKind::Insert(i) = &d.entity(under).unwrap().kind else { panic!("not a block reference") };
    let block = d.block(&i.block).unwrap();
    assert!(block.entities.iter().any(|e| matches!(e.kind, EntityKind::Wipeout(_)) && e.common.layer == "M-HVAC-DUCT-SUP"));
    assert!(!block.entities.iter().any(|e| matches!(e.kind, EntityKind::Wipeout(_)) && e.common.layer == "M-HVAC-DUCT-EXTR"));
    // Clearing the crossing draws the duct plain again.
    let (mut p, ..) = d.duct_ends(under).unwrap();
    (p.gaps_mm, p.covers) = (Vec::new(), Vec::new());
    d.regenerate_duct(under, &p).unwrap();
    let EntityKind::Insert(i) = &d.entity(under).unwrap().kind else { panic!("not a block reference") };
    assert!(!d.block(&i.block).unwrap().entities.iter().any(|e| matches!(e.kind, EntityKind::Wipeout(_))));
}

#[test]
fn the_label_of_a_run_under_another_duct_sits_beside_it_and_not_under_the_other_duct_s_label() {
    let text_y = |p: &DuctParams, flip: bool| -> f64 {
        let pieces = p.generate(flip).unwrap();
        let t = pieces.iter().find_map(|x| match &x.kind {
            EntityKind::Text(t) if t.value.contains("Ø") || t.value.contains('m') => Some(t.insert.y),
            _ => None,
        });
        t.expect("a label")
    };
    let mut p = duct(400.0);
    p.units = HvacUnits { mm_per_unit: 1.0 };
    p.length = 4000.0;
    p.label_height_mm = 100.0;
    assert!(text_y(&p, false).abs() < 1e-9, "alone, the label is on the run");
    // Under another duct along its middle: the label is beside the run, past its side (200) by a bit more than a text's height.
    p.covers = vec![CoverMark {
        gap_mm: [1000.0, 3000.0],
        dash_mm: [1200.0, 2800.0],
        over_air: AirDirection::Extract,
        over: 1,
        over_width_mm: 0.0,
        along: false,
        over_straight_mm: [0.0, 0.0],
    }];
    p.gaps_mm = vec![[1000.0, 3000.0]];
    assert!(text_y(&p, false) > 200.0 + 100.0, "beside the run: {}", text_y(&p, false));
    // A run drawn leftwards has its text turned over: the label stays on the same side as it reads.
    assert!(text_y(&p, true) < -(200.0 + 100.0));
    // Under the other duct elsewhere than at the label: it stays on the run.
    p.covers = vec![CoverMark {
        gap_mm: [100.0, 600.0],
        dash_mm: [200.0, 500.0],
        over_air: AirDirection::Extract,
        over: 1,
        over_width_mm: 0.0,
        along: false,
        over_straight_mm: [0.0, 0.0],
    }];
    p.gaps_mm = vec![[100.0, 600.0]];
    assert!(text_y(&p, false).abs() < 1e-9, "not under the other duct there: {}", text_y(&p, false));
}

fn dashed_layers(p: &DuctParams) -> Vec<&'static str> {
    p.generate(false).unwrap().iter().filter(|x| x.layer.contains("HVAC_HIDDEN")).map(|x| x.layer).collect()
}

#[test]
fn the_hidden_sides_are_dashed_in_the_colour_of_the_duct_underneath_and_not_where_they_coincide_with_the_duct_over() {
    let mut p = duct(400.0);
    p.units = HvacUnits { mm_per_unit: 1.0 };
    p.length = 4000.0;
    p.air = AirDirection::Supply;
    p.gaps_mm = vec![[0.0, 4000.0]];
    let mark = |over_width_mm: f64, along: bool| CoverMark {
        gap_mm: [0.0, 4000.0],
        dash_mm: [0.0, 4000.0],
        over_air: AirDirection::Extract,
        over: 1,
        over_width_mm,
        along,
        over_straight_mm: [0.0, 0.0],
    };
    // One over the other on the same route and the same width: its sides are the other's own, nothing is dashed.
    p.covers = vec![mark(400.0, true)];
    assert!(dashed_layers(&p).is_empty(), "{:?}", dashed_layers(&p));
    // Under a wider one on the same route: the two sides are hidden, dashed on the layer of the one over it (so that hiding
    // that layer hides them) in the colour of this one, the supply duct underneath.
    p.covers = vec![mark(600.0, true)];
    assert_eq!(dashed_layers(&p), ["M-HVAC-DUCT-EXTR|HVAC_HIDDEN|M-HVAC-DUCT-SUP"; 2]);
    // Across another duct the sides are hidden under it, whatever its width.
    p.covers = vec![mark(400.0, false)];
    assert_eq!(dashed_layers(&p).len(), 2);
    // The duct underneath is an extract one: the dashes are pink, whatever the duct over it.
    p.air = AirDirection::Extract;
    p.covers = vec![CoverMark { over_air: AirDirection::Supply, ..mark(600.0, true) }];
    assert_eq!(dashed_layers(&p), ["M-HVAC-DUCT-SUP|HVAC_HIDDEN|M-HVAC-DUCT-EXTR"; 2]);
}

#[test]
fn the_dashes_stop_where_a_cone_begins_and_a_run_under_another_keeps_its_bend() {
    let mut p = duct(400.0);
    p.units = HvacUnits { mm_per_unit: 1.0 };
    p.length = 4000.0;
    p.gaps_mm = vec![[0.0, 4000.0]];
    p.covers = vec![CoverMark {
        gap_mm: [0.0, 4000.0],
        dash_mm: [0.0, 4000.0],
        over_air: AirDirection::Extract,
        over: 1,
        over_width_mm: 900.0,
        along: true,
        over_straight_mm: [0.0, 0.0],
    }];
    // A cone of 1000 mm at the start: the dashes start where the straight sides do.
    p.reducer = Some(DuctReducer { from_mm: 900.0, at_end: false, across_mm: 0.0, from_size: None });
    let pieces = p.generate(false).unwrap();
    let xs: Vec<f64> = pieces
        .iter()
        .filter(|x| x.layer.contains("HVAC_HIDDEN"))
        .filter_map(|x| match &x.kind {
            EntityKind::LwPolyline(l) => l.vertices.first().map(|v| v.p.x),
            _ => None,
        })
        .collect();
    assert_eq!(xs.len(), 2);
    assert!(xs.iter().all(|x| *x > 100.0), "the dashes begin after the cone: {xs:?}");
    // The bend at the end of a run under another that goes the same way is drawn (hiding the duct over shows it).
    p.reducer = None;
    p.trim_end_mm = 650.0;
    p.elbow = Some(DuctElbow { angle_deg: -90.0, radius_mm: 650.0, at_end: true });
    let arcs = |p: &DuctParams| {
        p.generate(false)
            .unwrap()
            .iter()
            .filter(|x| {
                matches!(&x.kind, EntityKind::LwPolyline(l) if l.vertices.iter().any(|v| v.bulge != 0.0)) || matches!(x.kind, EntityKind::Arc(_))
            })
            .count()
    };
    let with_elbow = arcs(&p);
    p.covers = vec![CoverMark { along: false, ..p.covers[0] }];
    let crossing = arcs(&p);
    assert!(with_elbow > crossing, "across another duct a covered bend is left out ({with_elbow} against {crossing})");
}

#[test]
fn a_crossing_drawn_before_marks_knew_the_width_and_the_route_is_given_them_at_the_next_sizing() {
    let mut d = Drawing::new_metric();
    let under = add_wide(&mut d, (0.0, 0.0), (4000.0, 0.0), 650.0);
    let over = add_wide(&mut d, (0.0, 0.0), (4000.0, 0.0), 650.0);
    for (h, mm) in [(over, 2800.0), (under, 2500.0)] {
        let (mut p, ..) = d.duct_ends(h).unwrap();
        p.level_mm = Some(mm);
        d.regenerate_duct(h, &p).unwrap();
    }
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 1);
    let marks = |d: &Drawing| duct_of(d.entity(under).unwrap()).unwrap().covers;
    assert_eq!((marks(&d)[0].along, marks(&d)[0].over_width_mm), (true, 650.0));
    // The mark as an older version wrote it.
    let (mut p, ..) = d.duct_ends(under).unwrap();
    for c in &mut p.covers {
        (c.along, c.over_width_mm) = (false, 0.0);
    }
    d.regenerate_duct(under, &p).unwrap();
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 0, "nothing new to draw");
    assert_eq!((marks(&d)[0].along, marks(&d)[0].over_width_mm), (true, 650.0), "but the mark is brought up to date");
}

#[test]
fn under_a_duct_as_wide_the_dashes_are_where_its_sides_are_not_straight_that_is_under_its_elbows() {
    let mut p = duct(400.0);
    p.units = HvacUnits { mm_per_unit: 1.0 };
    p.length = 4000.0;
    p.gaps_mm = vec![[0.0, 4000.0]];
    // The duct over is as wide and goes the same way; its sides are straight from 650 to 3350 only (an elbow at each end).
    p.covers = vec![CoverMark {
        gap_mm: [0.0, 4000.0],
        dash_mm: [0.0, 4000.0],
        over_air: AirDirection::Extract,
        over: 1,
        over_width_mm: 400.0,
        along: true,
        over_straight_mm: [650.0, 3350.0],
    }];
    let pieces = p.generate(false).unwrap();
    let mut spans: Vec<(f64, f64)> = pieces
        .iter()
        .filter(|x| x.layer.contains("HVAC_HIDDEN"))
        .filter_map(|x| match &x.kind {
            EntityKind::LwPolyline(l) if l.vertices.first().is_some_and(|v| v.p.y > 0.0) => Some((l.vertices[0].p.x, l.vertices[1].p.x)),
            _ => None,
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(spans, [(0.0, 650.0), (3350.0, 4000.0)], "one side: dashed under the two elbows, none where the sides coincide");
    // Where the duct over is wider, the sides are hidden all along.
    p.covers[0].over_width_mm = 600.0;
    assert_eq!(dashed_layers(&p).len(), 2);
}

#[test]
fn the_stretch_where_the_duct_over_has_straight_sides_is_read_from_its_trims_after_a_sizing() {
    let mut d = Drawing::new_metric();
    let under = add_wide(&mut d, (0.0, 0.0), (4000.0, 0.0), 650.0);
    let over = add_wide(&mut d, (0.0, 0.0), (4000.0, 0.0), 650.0);
    for (h, mm) in [(over, 2800.0), (under, 2500.0)] {
        let (mut p, ..) = d.duct_ends(h).unwrap();
        p.level_mm = Some(mm);
        d.regenerate_duct(h, &p).unwrap();
    }
    assert_eq!(d.cross_ducts_by_altitude(30.0).unwrap(), 1);
    let straight = |d: &Drawing| duct_of(d.entity(under).unwrap()).unwrap().covers[0].over_straight_mm;
    d.refresh_cover_straights().unwrap();
    assert_eq!(straight(&d), [0.0, 4000.0], "no elbow: straight all along");
    // The duct over takes 650 mm at each end for its elbows.
    let (mut po, ..) = d.duct_ends(over).unwrap();
    (po.trim_start_mm, po.trim_end_mm) = (650.0, 650.0);
    d.regenerate_duct(over, &po).unwrap();
    d.refresh_cover_straights().unwrap();
    assert_eq!(straight(&d), [650.0, 3350.0]);
}

fn elbows_of(d: &Drawing, hs: &[Handle]) -> Vec<Option<(f64, f64, f64)>> {
    hs.iter().map(|h| duct_of(d.entity(*h).unwrap()).map(|p| (p.elbow.map_or(0.0, |e| e.angle_deg), p.trim_start_mm, p.trim_end_mm))).collect()
}

#[test]
fn two_runs_that_turn_get_an_elbow_as_soon_as_they_are_laid_without_sizing() {
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    let b = add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0));
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 2, "the run that holds the elbow and the one that gives up its length");
    let (pa, pb) = (duct_of(d.entity(a).unwrap()).unwrap(), duct_of(d.entity(b).unwrap()).unwrap());
    let holder = [&pa, &pb].into_iter().find(|p| p.elbow.is_some()).expect("one of them has the elbow");
    let e = holder.elbow.unwrap();
    assert!((e.angle_deg.abs() - 90.0).abs() < 1e-6 && e.radius_mm > 0.0, "{e:?}");
    // The joint is at the end of the first run and the start of the second: each gives up the bend's tangent there.
    assert!((pa.trim_end_mm - e.tangent_mm()).abs() < 1e-6 && (pb.trim_start_mm - e.tangent_mm()).abs() < 1e-6, "{pa:?} {pb:?}");
    assert_eq!((pa.trim_start_mm, pb.trim_end_mm), (0.0, 0.0));
    // Done once: nothing more to draw.
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0);
    // A run that moves away from the joint loses its elbow and gives its length back.
    d.modify_entity(b, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.insert.x += 1000.0;
        }
    })
    .unwrap();
    assert!(d.draw_duct_elbows(&Space::Model).unwrap() >= 1);
    assert_eq!(elbows_of(&d, &[a, b]), vec![Some((0.0, 0.0, 0.0)), Some((0.0, 0.0, 0.0))]);
}

#[test]
fn a_straight_continuation_a_tee_and_a_flexible_run_get_no_elbow() {
    // Straight on.
    let mut d = Drawing::new_metric();
    let hs = [add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (6000.0, 0.0))];
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbows_of(&d, &hs), vec![Some((0.0, 0.0, 0.0)); 2]);
    // A tee: a third run ends where the two meet.
    let mut d = Drawing::new_metric();
    let hs = [
        add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)),
        add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0)),
        add_duct(&mut d, (3000.0, 0.0), (6000.0, 0.0)),
    ];
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbows_of(&d, &hs), vec![Some((0.0, 0.0, 0.0)); 3]);
    // A run that goes through the joint: a tee as well.
    let mut d = Drawing::new_metric();
    let hs = [
        add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)),
        add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0)),
        add_duct(&mut d, (3000.0, -2000.0), (3000.0, 1000.0)),
    ];
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbows_of(&d, &hs[..2]), vec![Some((0.0, 0.0, 0.0)); 2]);
    // A flexible run has no elbow.
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    let b = add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0));
    let mut p = duct_of(d.entity(b).unwrap()).unwrap();
    p.flexible = true;
    d.regenerate_duct(b, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbows_of(&d, &[a, b]), vec![Some((0.0, 0.0, 0.0)); 2]);
}

#[test]
fn a_zigzag_gives_each_bend_its_own_elbow_on_a_different_run() {
    let mut d = Drawing::new_metric();
    let hs = [
        add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)),
        add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0)),
        add_duct(&mut d, (3000.0, 3000.0), (6000.0, 3000.0)),
        add_duct(&mut d, (6000.0, 3000.0), (6000.0, 0.0)),
    ];
    d.draw_duct_elbows(&Space::Model).unwrap();
    let with_elbow = hs.iter().filter(|h| duct_of(d.entity(**h).unwrap()).unwrap().elbow.is_some()).count();
    assert_eq!(with_elbow, 3, "three bends, three elbows, each on its own run");
}

#[test]
fn a_duct_insulation_is_drawn_on_its_own_layer_checked_and_counted_by_side_and_thickness() {
    let mut p = DuctParams { length: 3000.0, ..duct(200.0) };
    // None: nothing on the insulation layer. Outside: a line each side, 30 mm beyond the sides. Inside: 30 mm within them.
    let on_layer = |p: &DuctParams| p.generate(false).unwrap().into_iter().filter(|x| x.layer == DUCT_INSULATION_LAYER).collect::<Vec<_>>();
    assert!(on_layer(&p).is_empty());
    p.insulation = Some(DuctInsulation { side: InsulationSide::Outside, thickness_mm: 30.0 });
    let ys = |pieces: Vec<HvacPiece>| -> Vec<f64> {
        pieces
            .into_iter()
            .filter_map(|x| match x.kind {
                EntityKind::LwPolyline(l) => l.vertices.first().map(|v| v.p.y),
                _ => None,
            })
            .collect()
    };
    let mut outside = ys(on_layer(&p));
    outside.sort_by(f64::total_cmp);
    assert_eq!(outside, vec![-130.0, 130.0]);
    p.insulation = Some(DuctInsulation { side: InsulationSide::Inside, thickness_mm: 30.0 });
    let mut inside = ys(on_layer(&p));
    inside.sort_by(f64::total_cmp);
    assert_eq!(inside, vec![-70.0, 70.0]);
    // Refused: too thin, too thick, a lining that closes the duct, a number that is not one.
    for bad in [1.0, 500.0, f64::NAN, 0.0] {
        p.insulation = Some(DuctInsulation { side: InsulationSide::Outside, thickness_mm: bad });
        assert!(p.validate().is_err(), "{bad}");
    }
    p.insulation = Some(DuctInsulation { side: InsulationSide::Inside, thickness_mm: 100.0 });
    assert!(p.validate().is_err(), "a 100 mm lining closes a 200 mm duct");
    // Counted by side and thickness: 3 m of Ø200 with 30 mm outside is π × 0.26 m × 3 m = 2.45 m² and π/4 × (0.26² - 0.2²) × 3 m = 0.0325 m³.
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    let mut q = duct_of(d.entity(h).unwrap()).unwrap();
    q.insulation = Some(DuctInsulation { side: InsulationSide::Outside, thickness_mm: 30.0 });
    d.regenerate_duct(h, &q).unwrap();
    add_duct(&mut d, (0.0, 1000.0), (3000.0, 1000.0));
    let t = d.takeoff("R+1").unwrap();
    assert_eq!(t.duct_insulation.len(), 1, "{:?}", t.duct_insulation);
    let i = &t.duct_insulation[0];
    assert_eq!((i.side.as_str(), i.thickness_mm), ("Outside", 30.0));
    assert!(
        (i.area_m2 - std::f64::consts::PI * 0.26 * 3.0).abs() < 1e-6
            && (i.volume_m3 - std::f64::consts::PI / 4.0 * (0.26f64.powi(2) - 0.04) * 3.0).abs() < 1e-6,
        "{i:?}"
    );
}

fn caps_of(d: &Drawing, hs: &[Handle]) -> Vec<(bool, bool)> {
    hs.iter().map(|h| duct_of(d.entity(*h).unwrap()).map(|p| (p.cap_start, p.cap_end)).unwrap()).collect()
}

#[test]
fn the_free_ends_of_the_runs_are_closed_by_a_line_so_a_midpoint_snap_gives_the_centre() {
    // One run: both ends are free, and the drawing has a line across each, as wide as the run.
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(caps_of(&d, &[a]), vec![(true, true)]);
    let p = duct_of(d.entity(a).unwrap()).unwrap();
    let across = |p: &DuctParams| {
        p.generate(false)
            .unwrap()
            .into_iter()
            .filter_map(|x| match x.kind {
                EntityKind::LwPolyline(l) if l.vertices.len() == 2 && (l.vertices[0].p.x - l.vertices[1].p.x).abs() < 1e-9 => {
                    Some((l.vertices[0].p.x, l.vertices[0].p.y, l.vertices[1].p.y))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let lines = across(&p);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|(_, y0, y1)| (y0 + 100.0).abs() < 1e-9 && (y1 - 100.0).abs() < 1e-9), "as wide as the Ø200 run: {lines:?}");
    // Two runs end to end: only the far ends are closed (the joint is not).
    let mut d = Drawing::new_metric();
    let hs = [add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0))];
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(caps_of(&d, &hs), vec![(true, false), (false, true)]);
    // A tee: the three free ends are closed, the tee itself is not.
    let mut d = Drawing::new_metric();
    let hs = [
        add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)),
        add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0)),
        add_duct(&mut d, (3000.0, 0.0), (6000.0, 0.0)),
    ];
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(caps_of(&d, &hs), vec![(true, false), (false, true), (false, true)]);
    // A terminal on the end: that end is not closed. A run moved off a joint is closed there.
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    add_terminal(&mut d, (3000.0, 0.0), 200.0);
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(caps_of(&d, &[a]), vec![(true, false)]);
    // Done once: nothing more to draw.
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0);
}

#[test]
fn the_size_written_at_a_collar_has_no_leading_zero_while_a_riser_label_keeps_its_four_digits() {
    let mut u = ahu();
    let n = u.kind.default_ports().len();
    u.port_sizes = vec![Some(super::RiserSize::Rectangular { width_mm: 900.0, height_mm: 600.0 }); n];
    let texts: Vec<String> = u
        .generate()
        .unwrap()
        .into_iter()
        .filter_map(|p| match p.kind {
            EntityKind::Text(t) => Some(t.value),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t.contains("900×600")), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("0900")), "no leading zero on a collar: {texts:?}");
    // A riser's label has no leading zero either.
    assert_eq!(super::RiserSize::Round { diameter_mm: 400.0 }.label(), "Ø400");
    assert_eq!(super::RiserSize::Rectangular { width_mm: 900.0, height_mm: 600.0 }.label(), "900×600");
}

#[test]
fn an_elbow_is_drawn_again_when_its_run_changes_size_or_becomes_rectangular() {
    let mut d = Drawing::new_metric();
    let hs = [add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0))];
    d.draw_duct_elbows(&Space::Model).unwrap();
    let elbow = |d: &Drawing| hs.iter().find_map(|h| duct_of(d.entity(*h).unwrap()).and_then(|p| p.elbow.map(|e| (*h, e))));
    let (holder, first) = elbow(&d).expect("an elbow");
    assert_eq!(first.radius_mm, 200.0, "the width of the Ø200 run");
    // The run is made Ø300, as a command that changes it does (the elbow it carried is the old one).
    let mut p = duct_of(d.entity(holder).unwrap()).unwrap();
    p.diameter_mm = 300.0;
    d.regenerate_duct(holder, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbow(&d).unwrap().1.radius_mm, 300.0);
    let trim = |d: &Drawing| {
        hs.map(|h| {
            let p = duct_of(d.entity(h).unwrap()).unwrap();
            (p.trim_start_mm, p.trim_end_mm)
        })
    };
    // The two runs give up the tangent of the new bend: 300 mm at 90°.
    assert!(trim(&d).iter().flat_map(|t| [t.0, t.1]).any(|t| (t - 300.0).abs() < 1e-6), "{:?}", trim(&d));
    // Rectangular, 600 wide: the elbow follows the width again.
    let mut p = duct_of(d.entity(holder).unwrap()).unwrap();
    (p.shape, p.width_mm, p.height_mm) = (DuctShape::Rectangular, 600.0, 400.0);
    d.regenerate_duct(holder, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(elbow(&d).unwrap().1.radius_mm, 600.0);
    assert!(trim(&d).iter().flat_map(|t| [t.0, t.1]).any(|t| (t - 600.0).abs() < 1e-6), "{:?}", trim(&d));
    // Done once: nothing more to draw.
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0);
}

#[test]
fn a_reducer_is_drawn_where_two_runs_of_another_width_meet_and_follows_their_sizes() {
    let mut d = Drawing::new_metric();
    let (first, second) = (add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (6000.0, 0.0)));
    d.draw_duct_elbows(&Space::Model).unwrap();
    let reducer = |d: &Drawing, h| duct_of(d.entity(h).unwrap()).unwrap().reducer;
    assert_eq!((reducer(&d, first), reducer(&d, second)), (None, None), "same size: no cone");
    let resize = |d: &mut Drawing, h, diameter: f64| {
        let mut p = duct_of(d.entity(h).unwrap()).unwrap();
        p.diameter_mm = diameter;
        d.regenerate_duct(h, &p).unwrap();
        d.draw_duct_elbows(&Space::Model).unwrap();
    };
    // The later run is made Ø315: it joins the first by a cone from Ø200, at its start.
    resize(&mut d, second, 315.0);
    assert_eq!(reducer(&d, second), Some(DuctReducer { from_mm: 200.0, at_end: false, across_mm: 0.0, from_size: None }));
    assert_eq!(reducer(&d, first), None);
    // The first one is made Ø400: the cone is from 400 now.
    resize(&mut d, first, 400.0);
    assert_eq!(reducer(&d, second), Some(DuctReducer { from_mm: 400.0, at_end: false, across_mm: 0.0, from_size: None }));
    // Rectangular, 600 wide (width in plan 600): from 600.
    let mut p = duct_of(d.entity(first).unwrap()).unwrap();
    (p.shape, p.width_mm, p.height_mm) = (DuctShape::Rectangular, 600.0, 300.0);
    d.regenerate_duct(first, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(reducer(&d, second), Some(DuctReducer { from_mm: 600.0, at_end: false, across_mm: 0.0, from_size: None }));
    // The same widths again: the cone goes.
    resize(&mut d, second, 600.0);
    let mut p = duct_of(d.entity(second).unwrap()).unwrap();
    (p.shape, p.width_mm, p.height_mm) = (DuctShape::Rectangular, 600.0, 300.0);
    d.regenerate_duct(second, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(reducer(&d, second), None);
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0, "done once");
}

#[test]
fn a_run_ending_on_the_side_of_another_of_another_width_gets_a_reducer_and_an_elbow_takes_the_place_of_one() {
    let mut d = Drawing::new_metric();
    let trunk = add_duct(&mut d, (0.0, 0.0), (6000.0, 0.0));
    let branch = add_duct(&mut d, (3000.0, 2000.0), (3000.0, 0.0));
    let mut p = duct_of(d.entity(trunk).unwrap()).unwrap();
    p.diameter_mm = 400.0;
    d.regenerate_duct(trunk, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    let got = duct_of(d.entity(branch).unwrap()).unwrap().reducer;
    assert_eq!(got, Some(DuctReducer { from_mm: 400.0, at_end: true, across_mm: 0.0, from_size: None }), "the branch ends on the trunk");
    assert_eq!(duct_of(d.entity(trunk).unwrap()).unwrap().reducer, None);
    // Two runs turning where they meet have an elbow, not a cone.
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0));
    let b = add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0));
    let mut p = duct_of(d.entity(b).unwrap()).unwrap();
    p.diameter_mm = 315.0;
    d.regenerate_duct(b, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert!(duct_of(d.entity(b).unwrap()).unwrap().elbow.is_some(), "the later run has the elbow, drawn at its own width");
    assert_eq!(duct_of(d.entity(b).unwrap()).unwrap().reducer, None);
    // The other run takes the cone, from the elbow's width, just before the bend.
    let first = duct_of(d.entity(a).unwrap()).unwrap();
    assert_eq!(first.reducer, Some(DuctReducer { from_mm: 315.0, at_end: true, across_mm: 0.0, from_size: None }));
    assert!(first.straight_range().1 < first.length - first.trim_end_mm, "the cone takes a stretch before the bend");
    // The sides end at the bend with the width of the elbow, and the straight stretch stops short of the bend by the cone.
    let sides: Vec<Vec2> = polylines(&first.generate(false).unwrap()).into_iter().flatten().collect();
    let tangent = first.units.to_units(first.trim_end_mm);
    assert!(
        sides.iter().any(|v| (v.x - (first.length - tangent)).abs() < 1e-6 && (v.y.abs() - first.units.to_units(315.0) / 2.0).abs() < 1e-6),
        "{sides:?}"
    );
}

#[test]
fn a_run_that_starts_on_a_collar_that_was_given_a_size_gets_the_cone_from_it_without_sizing() {
    let mut d = Drawing::new_metric();
    let mut unit = ahu();
    unit.kind = AhuKind::DoubleFlow;
    unit.port_sizes = vec![None, None, Some(super::RiserSize::Rectangular { width_mm: 1500.0, height_mm: 300.0 }), None];
    let u = d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
    let tip = unit.port_tips()[2].0;
    let run = d.add_duct(&Space::Model, Common::default(), duct(315.0), tip, tip + Vec2::new(3000.0, 0.0)).unwrap();
    let reducer = |d: &Drawing| duct_of(d.entity(run).unwrap()).unwrap().reducer;
    assert_eq!(reducer(&d), None);
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(
        reducer(&d),
        Some(DuctReducer { from_mm: 1500.0, at_end: false, across_mm: 0.0, from_size: unit.port_sizes[2] }),
        "from the width of the collar"
    );
    // A duct of the collar's size needs none; one as wide but less high does, from the whole size of the collar.
    let mut p = duct_of(d.entity(run).unwrap()).unwrap();
    (p.shape, p.width_mm, p.height_mm) = (DuctShape::Rectangular, 1500.0, 300.0);
    d.regenerate_duct(run, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(reducer(&d), None);
    p.height_mm = 200.0;
    d.regenerate_duct(run, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(reducer(&d).and_then(|r| r.from_size), unit.port_sizes[2]);
    let drawn = duct_of(d.entity(run).unwrap()).unwrap();
    let [near, _, far, _] = drawn.reducer_corners().unwrap();
    assert!(near.dist(far) > 100.0, "it has the length its height takes");
    p.height_mm = 300.0;
    d.regenerate_duct(run, &p).unwrap();
    // The size of the collar changed: the cone is drawn again.
    unit.port_sizes[2] = Some(super::RiserSize::Rectangular { width_mm: 1000.0, height_mm: 300.0 });
    d.regenerate_ahu(u, &unit).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(reducer(&d), Some(DuctReducer { from_mm: 1000.0, at_end: false, across_mm: 0.0, from_size: None }));
}

#[test]
fn a_run_on_a_connection_with_an_altitude_takes_it_whatever_its_own_was_and_the_next_one_keeps_its_own() {
    let mut d = Drawing::new_metric();
    let mut u = ahu();
    u.kind = AhuKind::StackedDoubleFlow;
    u.port_levels_mm = u.roles().iter().enumerate().map(|(k, _)| Some(1000.0 + 500.0 * k as f64)).collect();
    d.add_ahu(&Space::Model, Common::default(), &u, Vec2::ZERO, 0.0).unwrap();
    let k = u.roles().iter().position(|a| *a == AirDirection::Supply).unwrap();
    let (tip, out) = u.port_tips()[k];
    let p = DuctParams { air: AirDirection::Supply, air_set: true, level_mm: Some(3000.0), ..duct(315.0) };
    let add = |d: &mut Drawing, a: Vec2, b: Vec2| d.add_duct(&Space::Model, Common::default(), p.clone(), a, b).unwrap();
    let (turn, away) = (tip + out * 4000.0, tip + out * 9000.0);
    let (on, next) = (add(&mut d, tip, turn), add(&mut d, turn, away));
    d.draw_duct_elbows(&Space::Model).unwrap();
    let level = |d: &Drawing, h: Handle| duct_of(d.entity(h).unwrap()).unwrap().level_mm;
    // Two connections one over the other: the one of its own air.
    assert_eq!((level(&d, on), level(&d, next)), (u.port_levels_mm[k], Some(3000.0)));
    assert!([on, next].iter().any(|h| !duct_of(d.entity(*h).unwrap()).unwrap().steps.is_empty()), "the change of level is drawn between them");
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0, "and that is all");
}

#[test]
fn two_runs_at_other_altitudes_get_the_step_between_them_as_soon_as_they_are_laid_and_lose_it_at_one_level() {
    let mut d = Drawing::new_metric();
    let (a, b) = (add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0)), add_duct(&mut d, (4000.0, 0.0), (8000.0, 0.0)));
    let set_level = |d: &mut Drawing, h, level: Option<f64>| {
        let mut p = duct_of(d.entity(h).unwrap()).unwrap();
        p.level_mm = level;
        d.regenerate_duct(h, &p).unwrap();
        d.draw_duct_elbows(&Space::Model).unwrap();
    };
    let steps = |d: &Drawing, h| duct_of(d.entity(h).unwrap()).unwrap().steps;
    assert!(steps(&d, b).is_empty());
    // Only one altitude is known: no step. Both known and different: the later run is 400 mm higher, the step at its start.
    set_level(&mut d, a, Some(2500.0));
    assert!(steps(&d, b).is_empty());
    set_level(&mut d, b, Some(2900.0));
    assert_eq!(steps(&d, b), vec![DuctStep { at_mm: 0.0, shift_mm: 400.0 }]);
    assert!(steps(&d, a).is_empty());
    // The other way, and the new shift replaces the old one.
    set_level(&mut d, b, Some(2100.0));
    assert_eq!(steps(&d, b), vec![DuctStep { at_mm: 0.0, shift_mm: -400.0 }]);
    // Level again (a difference under the least a step has): nothing, and nothing more to draw.
    set_level(&mut d, b, Some(2510.0));
    assert!(steps(&d, b).is_empty());
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0);
    // A run too short for it gets none.
    let c = add_duct(&mut d, (8000.0, 0.0), (8200.0, 0.0));
    set_level(&mut d, c, Some(3500.0));
    assert!(steps(&d, c).is_empty(), "200 mm of run for a 990 mm step");
    assert!(steps(&d, b).iter().any(|t| t.at_mm > 2000.0 && t.shift_mm < 0.0), "the run before it has the length: it goes up at its end");
}

#[test]
fn an_electric_coil_is_a_load_of_the_circuit_of_the_unit_with_its_phases_checked() {
    let mut d = Drawing::new_metric();
    let mut unit = ahu();
    unit.circuit = "TD1-V1".into();
    unit.electric_kw = Some(2.0);
    unit.coils = AhuCoils { electric_kw: Some(18.0), electric_single_phase: false, ..AhuCoils::default() };
    assert_eq!(unit.electric_total_kw(), Some(20.0), "the fans and the coil");
    assert!(AhuParams { coils: AhuCoils { electric_kw: Some(-1.0), ..unit.coils }, ..unit.clone() }.validate().is_err());
    d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
    // A single-phase cable on its circuit: the load adds up, and the three-phase coil is told.
    let cable = CableParams::new("TD1-V1", CableUsage::Power, HvacUnits { mm_per_unit: 1.0 });
    d.add_cable(&Space::Model, Common::default(), cable, Vec2::ZERO, Vec2::new(5000.0, 0.0)).unwrap();
    let c = &d.circuit_reports(&CircuitOptions::default())[0];
    assert_eq!(c.power_w, 20_000.0);
    assert!(c.warnings.iter().any(|w| w.contains("three-phase electric coil") && w.contains("single-phase circuit")), "{:?}", c.warnings);
    assert!(unit.spec_lines().iter().any(|l| l.contains("électrique tri 18.0kW")), "{:?}", unit.spec_lines());
}

#[test]
fn a_duct_that_ends_on_the_side_of_a_ducted_unit_gives_it_a_connection_and_a_cone_from_its_size() {
    let mut d = Drawing::new_metric();
    let model = standard_equipment_models().into_iter().find(|m| m.kind == EquipmentKind::Ducted).unwrap();
    let p = EquipmentParams::from_model(&model, "UI1", HvacUnits { mm_per_unit: 1.0 });
    let h = d.add_equipment(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
    let front = p.width_mm / 2.0;
    let ports = |d: &Drawing| equipment_of(d.entity(h).unwrap()).unwrap().air_ports;
    // A flexible Ø200 ends on the front side (the supply), a rigid Ø315 on the back side (the return): a connection each, on its own long side.
    let mut flex = DuctParams { flexible: true, ..duct(200.0) };
    flex.air = AirDirection::Supply;
    d.add_duct(&Space::Model, Common::default(), flex, Vec2::new(100.0, -front - 2000.0), Vec2::new(100.0, -front - 60.0)).unwrap();
    d.add_duct(&Space::Model, Common::default(), duct(315.0), Vec2::new(-150.0, front + 2000.0), Vec2::new(-150.0, front + 60.0)).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    let got = ports(&d);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().any(|g| !g.inlet && g.size == RiserSize::Round { diameter_mm: 200.0 } && (g.along_mm - 100.0).abs() < 1.0));
    assert!(got.iter().any(|g| g.inlet && g.size == RiserSize::Round { diameter_mm: 315.0 } && (g.along_mm + 150.0).abs() < 1.0));
    // Once is enough: nothing more to draw.
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0);
}

#[test]
fn a_rectangular_duct_has_flanges_every_1500_mm_by_default_and_on_its_elbow_and_a_round_one_a_sleeve_every_3_m() {
    let closed = |p: &DuctParams| -> Vec<f64> {
        let mut xs: Vec<f64> = p
            .generate(false)
            .unwrap()
            .iter()
            .filter_map(|h| match &h.kind {
                EntityKind::LwPolyline(l) if l.closed => Some(l.vertices.iter().map(|v| v.p.x).sum::<f64>() / l.vertices.len() as f64),
                _ => None,
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        xs
    };
    let rect = DuctParams { length: 5000.0, shape: DuctShape::Rectangular, width_mm: 400.0, height_mm: 200.0, ..duct(300.0) };
    assert_eq!(closed(&rect), [1500.0, 3000.0, 4500.0]);
    // The length of a piece is the run's own.
    let short = DuctParams { piece_mm: Some(1000.0), ..rect.clone() };
    assert_eq!(closed(&short), [1000.0, 2000.0, 3000.0, 4000.0]);
    assert!(DuctParams { piece_mm: Some(50.0), ..rect.clone() }.validate().is_err());
    // At the joint of an elbow too.
    let bent = DuctParams { elbow: Some(DuctElbow { angle_deg: 90.0, radius_mm: 400.0, at_end: false }), trim_start_mm: 400.0, ..rect.clone() };
    assert!(closed(&bent).iter().any(|x| (x - 400.0).abs() < 1e-6), "{:?}", closed(&bent));
    // A round duct: one sleeve per 3 m; none on a short one or a flexible one.
    let round = DuctParams { length: 7000.0, ..duct(250.0) };
    assert_eq!(closed(&round), [3000.0, 6000.0]);
    assert_eq!(round.sleeve_count(), closed(&round).len(), "the takeoff counts the sleeves drawn");
    // A flange is wider than its duct; a sleeve, male, is inside its duct.
    let widest = |p: &DuctParams| -> f64 {
        p.generate(false)
            .unwrap()
            .iter()
            .filter_map(|h| match &h.kind {
                EntityKind::LwPolyline(l) if l.closed => l.vertices.iter().map(|v| v.p.y.abs()).reduce(f64::max),
                _ => None,
            })
            .fold(0.0, f64::max)
    };
    assert!(widest(&rect) > 100.0 && widest(&round) > 0.0 && widest(&round) < 125.0, "{} {}", widest(&rect), widest(&round));
    assert!(closed(&DuctParams { length: 2500.0, ..duct(250.0) }).is_empty());
    assert!(closed(&DuctParams { flexible: true, ..round }).is_empty());
}

#[test]
fn a_step_written_for_an_older_bend_is_replaced_not_kept_beside_the_new_one() {
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (8000.0, 0.0));
    let b = add_duct(&mut d, (8000.0, 0.0), (8000.0, 8000.0));
    for (h, level) in [(a, 1000.0), (b, 1500.0)] {
        let p = DuctParams { level_mm: Some(level), ..duct_of(d.entity(h).unwrap()).unwrap() };
        d.regenerate_duct(h, &p).unwrap();
    }
    d.draw_duct_elbows(&Space::Model).unwrap();
    let steps = |d: &Drawing| duct_of(d.entity(b).unwrap()).unwrap().steps;
    assert_eq!(steps(&d).len(), 1, "the change of level, after the bend");
    // The step of a bend that was shorter (as a file written by an older version holds it): the bend is now where it is, and the step goes with it.
    let mut p = duct_of(d.entity(b).unwrap()).unwrap();
    p.steps = vec![DuctStep { at_mm: p.steps[0].at_mm - 82.0, shift_mm: 500.0 }];
    d.regenerate_duct(b, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    let now = steps(&d);
    assert_eq!(now.len(), 1, "{now:?}");
    assert!((now[0].at_mm - p.trim_start_mm).abs() < 1.5, "{now:?} after a bend of {}", p.trim_start_mm);
}

#[test]
fn a_step_is_drawn_as_the_duct_seen_from_above_rings_on_a_round_duct_and_folds_on_a_rectangular_one() {
    let ellipses = |p: &DuctParams| -> Vec<crate::Ellipse> {
        p.generate(false).unwrap().into_iter().filter_map(|h| if let EntityKind::Ellipse(e) = h.kind { Some(e) } else { None }).collect()
    };
    let lines = |p: &DuctParams| p.generate(false).unwrap().iter().filter(|h| matches!(h.kind, EntityKind::Line(_))).count();
    let texts = |p: &DuctParams| -> Vec<String> {
        p.generate(false).unwrap().into_iter().filter_map(|h| if let EntityKind::Text(t) = h.kind { Some(t.value) } else { None }).collect()
    };
    // A round Ø250 duct that goes 700 mm down at its start: a line at each joint and three rings per elbow (11.25°, 33.75°, 45°), each a half ellipse
    // as deep as the radius times the sine of the lean, at the bend's radius (the duct's width) times that sine from the joint.
    let down = DuctParams { length: 4000.0, steps: vec![DuctStep { at_mm: 1500.0, shift_mm: -700.0 }], ..duct(250.0) };
    let rings = ellipses(&down);
    assert_eq!(rings.len(), 6);
    assert_eq!(lines(&down), 2, "the joints");
    let mut xs: Vec<f64> = rings.iter().map(|e| e.center.x).collect();
    xs.sort_by(f64::total_cmp);
    let lean = |deg: f64| deg.to_radians().sin();
    let want = [
        1500.0 + 250.0 * lean(11.25),
        1500.0 + 250.0 * lean(33.75),
        1500.0 + 250.0 * lean(45.0),
        2200.0 - 250.0 * lean(45.0),
        2200.0 - 250.0 * lean(33.75),
        2200.0 - 250.0 * lean(11.25),
    ];
    assert!(xs.iter().zip(want).all(|(x, w)| (x - w).abs() < 1e-6), "{xs:?}");
    assert!(rings.iter().all(|e| (e.major.y - 125.0).abs() < 1e-9 && [11.25, 33.75, 45.0].iter().any(|d| (e.ratio - lean(*d)).abs() < 1e-9)));
    // Going down along the duct, the rings bulge forward (the half at π..2π is on +x); going up, backward.
    assert!(rings.iter().all(|e| (e.start, e.end) == (std::f64::consts::PI, std::f64::consts::TAU)));
    let up = DuctParams { steps: vec![DuctStep { at_mm: 1500.0, shift_mm: 700.0 }], ..down.clone() };
    assert!(ellipses(&up).iter().all(|e| (e.start, e.end) == (0.0, std::f64::consts::PI)));
    // The same step written for the far end of the run goes the other way along it.
    let far = DuctParams { steps: vec![DuctStep { at_mm: 3000.0, shift_mm: 700.0 }], ..down.clone() };
    assert!(ellipses(&far).iter().all(|e| e.start == std::f64::consts::PI));
    assert_eq!(texts(&down).iter().filter(|t| t.as_str() == "-700 \u{b7} 45\u{b0}").count(), 1, "{:?}", texts(&down));
    // A short step: the elbows meet, their radius shrinks so that both fit.
    let short = DuctParams { steps: vec![DuctStep { at_mm: 1500.0, shift_mm: -200.0 }], ..down.clone() };
    let far_ring = ellipses(&short).iter().map(|e| e.center.x).fold(f64::MIN, f64::max);
    assert!(far_ring <= 1700.0 + 1e-6, "{far_ring}");
    // A rectangular duct is folded: three straight lines per elbow, no ring.
    let rect = DuctParams { shape: DuctShape::Rectangular, width_mm: 400.0, height_mm: 200.0, ..down.clone() };
    assert!(ellipses(&rect).is_empty());
    assert_eq!(lines(&rect), 6);
    let arcs = rect
        .generate(false)
        .unwrap()
        .iter()
        .filter(|h| matches!(&h.kind, EntityKind::LwPolyline(l) if l.vertices.iter().any(|v| v.bulge != 0.0)))
        .count();
    assert_eq!(arcs, 0);
    // A jog of a rectangular duct is folded too.
    let jogged = DuctParams { steps: Vec::new(), jogs: vec![DuctJog { centre_mm: 2000.0, half_mm: 200.0, shift_mm: 600.0, down: false }], ..rect };
    assert!(
        jogged.generate(false).unwrap().iter().all(|h| !matches!(&h.kind, EntityKind::LwPolyline(l) if l.vertices.iter().any(|v| v.bulge != 0.0)))
    );
}

#[test]
fn the_takeoff_weighs_the_equipment_and_the_units_and_measures_the_volume_of_the_pipe_insulation() {
    use super::*;
    let mut d = Drawing::new_metric();
    let units = HvacUnits::default();
    let model = standard_equipment_models().into_iter().find(|m| m.kind == EquipmentKind::Chiller).unwrap();
    let mut q = EquipmentParams::from_model(&model, "GE1", units);
    q.weight_kg = Some(1500.0);
    d.add_equipment(&crate::Space::Model, crate::Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
    d.add_equipment(&crate::Space::Model, crate::Common::default(), &q, Vec2::new(5000.0, 0.0), 0.0).unwrap();
    let p = PipeParams { length: 10_000.0, insulation_mm: 30.0, ..PipeParams::new(PipeService::ChilledWater, 50.0, units) };
    d.add_pipe(&crate::Space::Model, crate::Common::default(), p.clone(), Vec2::new(0.0, 5000.0), Vec2::new(10_000.0, 5000.0)).unwrap();
    let t = d.takeoff("RDC").unwrap();
    assert_eq!(t.equipment[0].weight_kg, Some(3000.0));
    assert_eq!((t.totals.equipment_weight_kg, t.totals.total_weight_kg), (3000.0, 3000.0));
    // 10 m of DN50 with 30 mm of insulation: a ring of t (S - pi t L) = 0.03 * (S - pi * 0.03 * 10).
    let s = t.pipes[0].insulation_m2;
    let expected = 0.03 * (s - std::f64::consts::PI * 0.03 * 10.0);
    assert!((t.pipes[0].insulation_m3 - expected).abs() < 0.002 && t.pipes[0].insulation_m3 > 0.0, "{:?}", t.pipes[0]);
    assert_eq!(t.totals.pipe_insulation_m3, t.pipes[0].insulation_m3);
}

#[test]
fn the_run_that_starts_on_a_collar_with_an_altitude_is_at_that_altitude_unless_it_was_given_its_own() {
    let mut d = Drawing::new_metric();
    let mut u = ahu();
    let n = u.kind.default_ports().len();
    u.port_levels_mm = vec![Some(2700.0); n];
    d.add_ahu(&Space::Model, Common::default(), &u, Vec2::ZERO, 0.0).unwrap();
    let trunk = add_duct(&mut d, (500.0, 0.0), (9000.0, 0.0));
    add_terminal(&mut d, (9000.0, 0.0), 300.0);
    let net = d.duct_networks().unwrap().remove(0);
    assert_eq!(net.bottoms_mm, [Some(2700.0)], "the run takes the altitude of the collar it starts on");
    // A duct with its own altitude keeps it; a collar with none gives none.
    let mut p = duct_of(d.entity(trunk).unwrap()).unwrap();
    p.level_mm = Some(2500.0);
    d.regenerate_duct(trunk, &p).unwrap();
    assert_eq!(d.duct_networks().unwrap().remove(0).bottoms_mm, [Some(2500.0)]);
    u.port_levels_mm = Vec::new();
    let mut d2 = Drawing::new_metric();
    d2.add_ahu(&Space::Model, Common::default(), &u, Vec2::ZERO, 0.0).unwrap();
    add_duct(&mut d2, (500.0, 0.0), (9000.0, 0.0));
    add_terminal(&mut d2, (9000.0, 0.0), 300.0);
    assert_eq!(d2.duct_networks().unwrap().remove(0).bottoms_mm, [None]);
    // Too many, or not a number: refused.
    assert!(AhuParams { port_levels_mm: vec![Some(1.0); n + 1], ..u.clone() }.validate().is_err());
    assert!(AhuParams { port_levels_mm: vec![Some(f64::NAN)], ..u }.validate().is_err());
}

#[test]
fn a_sloping_duct_loses_pressure_over_its_true_length_and_says_where_it_ends() {
    let mut d = Drawing::new_metric();
    d.add_ahu(&Space::Model, Common::default(), &ahu(), Vec2::ZERO, 0.0).unwrap();
    let trunk = add_duct(&mut d, (500.0, 0.0), (4500.0, 0.0));
    add_terminal(&mut d, (4500.0, 0.0), 300.0);
    let mut p = duct_of(d.entity(trunk).unwrap()).unwrap();
    assert!((p.length_m() - 4.0).abs() < 1e-9 && p.rise_mm() == 0.0);
    // From 2.5 m to 5.5 m over 4 m: 3 m up, so a run of 5 m.
    (p.level_mm, p.end_level_mm) = (Some(2500.0), Some(5500.0));
    assert!((p.rise_mm() - 3000.0).abs() < 1e-9 && (p.length_m() - 5.0).abs() < 1e-9 && (p.plan_length_m() - 4.0).abs() < 1e-9);
    d.regenerate_duct(trunk, &p).unwrap();
    let net = d.duct_networks().unwrap().remove(0);
    assert!((net.network.segments[0].length_m - 5.0).abs() < 1e-9, "the pressure is lost over the true length");
    let label: Vec<String> =
        p.generate(false).unwrap().iter().filter_map(|x| if let EntityKind::Text(t) = &x.kind { Some(t.value.clone()) } else { None }).collect();
    assert!(label.iter().any(|t| t.contains("→5.50") && t.contains("+75.0%")), "{label:?}");
    // An end altitude with no start is refused; level again gives the plan length back.
    assert!(DuctParams { level_mm: None, ..p.clone() }.validate().is_err());
    assert!(DuctParams { end_level_mm: Some(f64::NAN), ..p.clone() }.validate().is_err());
    p.end_level_mm = None;
    assert!((p.length_m() - 4.0).abs() < 1e-9);
}

#[test]
fn the_grip_at_the_end_of_a_reducers_cone_sets_its_length() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (2000.0, 0.0));
    let mut p = duct_of(d.entity(h).unwrap()).unwrap();
    assert_eq!(d.entity_grips(d.entity(h).unwrap()).len(), 4, "no cone, no grip for it (the run's three, then its label's)");
    p.reducer = Some(DuctReducer { from_mm: 400.0, at_end: false, across_mm: 0.0, from_size: None });
    d.regenerate_duct(h, &p).unwrap();
    let grips = |d: &Drawing| d.entity_grips(d.entity(h).unwrap());
    let before = grips(&d);
    assert_eq!(before.len(), 9, "the run's three, the cone's length and its four corners, then the label's");
    assert!(d.stretch_duct_grip(h, 3, Vec2::new(900.0, 50.0)).unwrap());
    let after = grips(&d);
    assert!(
        after[3].x > before[3].x && (after[3].x - 900.0).abs() < 1e-6 && after[3].y.abs() < 1e-9,
        "the cone ends where it was dragged, on the run's axis"
    );
    assert_eq!((after[0], after[2]), (before[0], before[2]), "the run itself stays");
    // The cone never outgrows the run, and a duct without a cone has no such grip.
    assert!(d.stretch_duct_grip(h, 3, Vec2::new(99999.0, 0.0)).unwrap());
    assert!(grips(&d)[3].x <= 2000.0 + 1e-6);
    let other = add_duct(&mut d, (0.0, 500.0), (2000.0, 500.0));
    assert!(!d.stretch_duct_grip(other, 3, Vec2::new(900.0, 500.0)).unwrap());
}

#[test]
fn the_line_closing_a_cone_joins_its_far_corners_wherever_they_were_dragged() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (2000.0, 0.0));
    let mut p = duct_of(d.entity(h).unwrap()).unwrap();
    p.reducer = Some(DuctReducer { from_mm: 400.0, at_end: false, across_mm: 0.0, from_size: None });
    d.regenerate_duct(h, &p).unwrap();
    // The far corner above the axis, pulled up and along.
    assert!(d.stretch_duct_grip(h, 6, Vec2::new(900.0, 400.0)).unwrap());
    let p = duct_of(d.entity(h).unwrap()).unwrap();
    let [_, _, top, bottom] = p.reducer_corners().unwrap();
    assert!(top.y > bottom.y.abs(), "the corner did move across");
    let closes = p.generate(false).unwrap().iter().any(|x| match &x.kind {
        EntityKind::Line(l) => {
            let (a, b) = (Vec2::new(l.a.x, l.a.y), Vec2::new(l.b.x, l.b.y));
            (a.near(top, 1e-6) && b.near(bottom, 1e-6)) || (a.near(bottom, 1e-6) && b.near(top, 1e-6))
        }
        _ => false,
    });
    assert!(closes, "a line runs from one far corner to the other");
}

#[test]
fn the_labels_of_two_runs_laid_over_each_other_do_not_cover_each_other() {
    let mut d = Drawing::new_metric();
    let a = add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0));
    let b = add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0));
    let shift = |d: &Drawing, h: Handle| duct_of(d.entity(h).unwrap()).unwrap().label_shift_mm;
    assert_eq!((shift(&d, a), shift(&d, b)), (None, None));
    d.draw_duct_elbows(&Space::Model).unwrap();
    let (sa, sb) = (shift(&d, a), shift(&d, b));
    assert!(sa.is_some() != sb.is_some(), "the first keeps its place, the second moves: {sa:?} {sb:?}");
    // Taking the second away gives the first nothing to avoid, and a run alone is where it always was.
    d.remove_entity(b);
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!(shift(&d, a), None);
}

#[test]
fn a_whistle_cuts_the_end_on_the_slant_and_only_where_the_end_is_free() {
    let sides = |p: &DuctParams| polylines(&p.generate(false).unwrap());
    let square = DuctParams { length: 1000.0, ..duct(200.0) };
    let cut = DuctParams { cut_deg: [0.0, 45.0], ..square.clone() };
    let (a, b) = (sides(&square), sides(&cut));
    // At 45° on a 200 mm duct one side stops 200 mm short of the other, which still reaches the end.
    let reach = |s: &[Vec<Vec2>]| s.iter().map(|l| l.last().unwrap().x).fold(f64::MIN, f64::max);
    let least = |s: &[Vec<Vec2>]| s.iter().map(|l| l.last().unwrap().x).fold(f64::MAX, f64::min);
    assert_eq!((reach(&a), least(&a)), (1000.0, 1000.0));
    assert_eq!(reach(&b), 1000.0);
    assert!((least(&b) - 800.0).abs() < 1e-6, "{}", least(&b));
    let line = cut.generate(false).unwrap().into_iter().any(|x| matches!(x.kind, EntityKind::Line(l) if (l.a.x - l.b.x).abs() > 100.0));
    assert!(line, "the end line is drawn across the slant");
    // A cone at that end keeps the end square, and a cut too steep is refused.
    let coned = DuctParams { reducer: Some(DuctReducer { from_mm: 300.0, at_end: true, across_mm: 0.0, from_size: None }), ..cut.clone() };
    assert!((least(&sides(&coned)) - reach(&sides(&coned))).abs() < 1e-6);
    assert!(DuctParams { cut_deg: [0.0, 80.0], ..square }.validate().is_err());
}

#[test]
fn an_end_cut_downwards_keeps_its_sides_and_stays_at_its_end_when_the_duct_is_split() {
    let mut d = Drawing::new_metric();
    let flat = DuctParams { shape: DuctShape::Rectangular, width_mm: 500.0, height_mm: 300.0, cut_deg: [0.0, 45.0], ..duct(400.0) };
    let down = DuctParams { length: 4000.0, cut_down: [false, true], ..flat };
    // Seen from above both sides reach the end; the underside stops short by the height of the duct, not by its width.
    let ends: Vec<f64> = polylines(&down.generate(false).unwrap()).iter().filter(|l| l.len() == 2 && l[0].y == l[1].y).map(|l| l[1].x).collect();
    assert!(ends.iter().all(|x| (x - 4000.0).abs() < 1e-6), "{ends:?}");
    let short = down.mesh_end_mm(true).unwrap();
    assert!((short - 300.0).abs() < 1e-6, "{short}");
    assert_eq!(down.mesh_end_mm(false), None);
    let other = add_duct(&mut d, (0.0, 9000.0), (4000.0, 9000.0));
    let common = d.entity(other).unwrap().common.clone();
    let h = d.add_duct(&Space::Model, common, down, Vec2::new(0.0, 0.0), Vec2::new(4000.0, 0.0)).unwrap();
    let far = d.split_duct_at(&Space::Model, h, Vec2::new(2000.0, 0.0), 10.0).unwrap().unwrap();
    let meshes = |d: &Drawing, h: Handle| [false, true].map(|e| duct_of(d.entity(h).unwrap()).unwrap().mesh_end_mm(e).is_some());
    assert_eq!((meshes(&d, h), meshes(&d, far)), ([false, false], [false, true]));
    let t = d.takeoff("RDC").unwrap();
    assert_eq!(t.accessories.iter().map(|a| a.count).sum::<usize>(), 1, "one mesh, once: {:?}", t.accessories);
}

#[test]
fn a_narrower_run_laid_along_one_side_of_a_wider_one_joins_it_with_a_cone_flat_on_that_side() {
    let mut d = Drawing::new_metric();
    // Ø400 from 0 to 3000 on y = 0, then Ø200 on y = 100: the sides above are both at y = 200.
    let (first, second) = (add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 100.0), (6000.0, 100.0)));
    let mut p = duct_of(d.entity(first).unwrap()).unwrap();
    p.diameter_mm = 400.0;
    d.regenerate_duct(first, &p).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    let (a, b) = (duct_of(d.entity(first).unwrap()).unwrap(), duct_of(d.entity(second).unwrap()).unwrap());
    let red = a.reducer.or(b.reducer).expect("the two runs are joined by a reducer");
    assert!(red.across_mm.abs() > 50.0, "{red:?}: its narrow end is off the axis");
    // The cone's corners are on the sides of the two runs (Ø400: ±200, Ø200: 0 and 200), and one side of the cone is straight: on the line both runs' sides share.
    let (h, run) = if a.reducer.is_some() { (first, &a) } else { (second, &b) };
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!() };
    let world = |c: Vec2| super::slab::block_to_world(i, c);
    let [near_up, near_down, far_up, far_down] = run.reducer_corners().unwrap().map(world);
    let ys = [near_up.y, near_down.y, far_up.y, far_down.y];
    for side in [-200.0, 0.0, 200.0] {
        assert!(ys.iter().any(|y| (y - side).abs() < 1.0), "a corner on the side at {side}: {ys:?}");
    }
    let straight = [(near_up, far_up), (near_down, far_down)].iter().any(|(n, f)| (n.y - f.y).abs() < 1.0);
    assert!(straight, "one side of the cone is straight");
    // No cap is drawn where the narrow run ends inside the wide one.
    assert!(!(b.cap_start || a.cap_end), "the joint is not a free end");
}

#[test]
fn runs_redrawn_together_leave_no_block_behind_and_a_block_a_copy_still_shows_is_kept() {
    let (mut d, [trunk, up, _], _) = tee_and_elbow();
    let block_of = |d: &Drawing, h| match &d.entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.block.clone(),
        _ => panic!("a duct is a reference"),
    };
    // A copy of a run shares its block.
    let shared = block_of(&d, up);
    let copy = d.entity(up).unwrap().kind.clone();
    d.add(&Space::Model, Common::default(), copy).unwrap();
    let before = d.blocks.len();
    let (trunk_was, p, q) = (block_of(&d, trunk), d.duct_ends(trunk).unwrap().0, d.duct_ends(up).unwrap().0);
    d.redrawing(|d| {
        for _ in 0..3 {
            d.regenerate_duct(trunk, &p).unwrap();
            d.regenerate_duct(up, &q).unwrap();
        }
    });
    assert!(d.block(&shared).is_some(), "the copy still shows it");
    assert!(d.block(&trunk_was).is_none());
    assert_eq!(d.blocks.len(), before + 1, "one more: the run and its copy no longer share theirs");
}

/// A false ceiling over `min` to `max`, at `height` mm, on `level` when it is named.
fn false_ceiling(d: &mut Drawing, min: (f64, f64), max: (f64, f64), height: f64, level: &str) -> Handle {
    let outline = vec![Vec2::new(min.0, min.1), Vec2::new(max.0, min.1), Vec2::new(max.0, max.1), Vec2::new(min.0, max.1)];
    let p = crate::CeilingParams { elevation_mm: height, ..crate::CeilingParams::new("FP", outline, HvacUnits::default()) };
    let common = Common { xdata: crate::with_level(&[], level), ..Common::default() };
    d.add_ceiling(&Space::Model, common, p).unwrap()
}

#[test]
fn a_duct_with_no_altitude_is_over_its_false_ceiling_and_its_network_is_level() {
    let mut d = Drawing::new_metric();
    let (a, b) = (add_duct(&mut d, (0.0, 0.0), (5000.0, 0.0)), add_duct(&mut d, (5000.0, 0.0), (10000.0, 0.0)));
    let apart = add_duct(&mut d, (0.0, 9000.0), (5000.0, 9000.0));
    let low = |d: &Drawing, h: Handle| laid_ducts(d)[&h];
    let unit = AhuKind::DoubleFlow.default_bottom_mm().unwrap();
    assert_eq!((low(&d, a), low(&d, b)), (unit, unit), "with no false ceiling, level with a new hung unit");

    let first = false_ceiling(&mut d, (1000.0, -1000.0), (4000.0, 1000.0), 2400.0, "");
    assert!(low(&d, a) > 2400.0 && low(&d, a) < unit && low(&d, a) == low(&d, b), "the network follows");
    assert_eq!(low(&d, apart), unit, "not the one that goes elsewhere");
    false_ceiling(&mut d, (6000.0, -1000.0), (9000.0, 1000.0), 2600.0, "");
    assert!(low(&d, a) > 2600.0 && low(&d, a) == low(&d, b), "over the higher of the two");

    let mut c = crate::ceiling_of(d.entity(first).unwrap()).unwrap();
    c.elevation_mm = 3000.0;
    d.regenerate_ceiling(first, &c).unwrap();
    assert!(low(&d, b) > 3000.0, "it rises with the ceiling");

    let mut p = duct_of(d.entity(a).unwrap()).unwrap();
    p.level_mm = Some(2000.0);
    d.regenerate_duct(a, &p).unwrap();
    assert!(!laid_ducts(&d).contains_key(&a), "an altitude given is not worked out");
}

#[test]
fn the_false_ceiling_of_another_storey_does_not_move_a_duct() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (5000.0, 0.0));
    d.modify_entity(h, |e| e.common.xdata = crate::with_level(&e.common.xdata, "Ground")).unwrap();
    let alone = laid_ducts(&d)[&h];
    false_ceiling(&mut d, (0.0, -1000.0), (5000.0, 1000.0), 2300.0, "First");
    assert_eq!(laid_ducts(&d)[&h], alone);
    false_ceiling(&mut d, (0.0, -1000.0), (5000.0, 1000.0), 2300.0, "Ground");
    assert!(laid_ducts(&d)[&h] < alone);
}

#[test]
fn a_duct_that_would_miss_its_air_unit_goes_on_its_connection() {
    let mut d = Drawing::new_metric();
    let mut u = ahu();
    (u.kind, u.ports, u.bottom_mm) = (AhuKind::DoubleFlow, Vec::new(), Some(2700.0));
    d.add_ahu(&Space::Model, Common::default(), &u, Vec2::ZERO, 0.0).unwrap();
    let tip = u.port_tips()[u.roles().iter().position(|a| *a == AirDirection::Supply).unwrap()].0;
    let (a, b) = (add_duct(&mut d, (tip.x, tip.y), (6000.0, tip.y)), add_duct(&mut d, (6000.0, tip.y), (9000.0, tip.y)));
    false_ceiling(&mut d, (7000.0, -2000.0), (9000.0, 2000.0), 2200.0, "");
    let laid = laid_ducts(&d);
    let axis = laid[&a] + duct_section(&duct_of(d.entity(a).unwrap()).unwrap()).1 / 2.0;
    assert!((2700.0..=2700.0 + u.casing_height_mm()).contains(&axis), "{axis}");
    assert_eq!(laid[&a], laid[&b], "the ducts joined to it follow");
}

#[test]
fn a_hung_unit_is_lowered_to_fit_under_the_slab_but_not_through_the_ceiling() {
    let mut d = Drawing::new_metric();
    d.add_level(crate::Level::new("Ground", 0.0, 3000.0)).unwrap();
    d.level_view.current = "Ground".into();
    false_ceiling(&mut d, (0.0, 0.0), (5000.0, 5000.0), 2500.0, "Ground");
    let at = Vec2::new(2000.0, 2000.0);
    let small = hung_at(&d, at, 200.0);
    assert!(small.low_mm > 2500.0 && small.too_high_for_mm.is_none());
    let tall = hung_at(&d, at, 450.0);
    assert!(tall.low_mm >= 2500.0 && tall.low_mm < small.low_mm && tall.low_mm + 450.0 <= 3000.0 && tall.too_high_for_mm.is_none(), "{tall:?}");
    let huge = hung_at(&d, at, 900.0);
    assert!(huge.low_mm == 2500.0 && huge.too_high_for_mm.is_some(), "{huge:?}");
}

#[test]
fn a_hidden_label_leaves_the_unit_drawn_without_its_name() {
    let named =
        |a: &AhuParams| a.generate().unwrap().iter().filter(|x| matches!(&x.kind, crate::EntityKind::Text(t) if t.value.contains(&a.name))).count();
    let shown = ahu();
    assert!(named(&shown) > 0);
    let hidden = AhuParams { hide_label: true, ..ahu() };
    assert_eq!(named(&hidden), 0);
    assert!(hidden.generate().unwrap().len() > 1, "the unit itself stays");
}

#[test]
fn an_insulated_flexible_duct_is_an_acoustic_one_of_25_or_50_mm() {
    let mut p = duct(200.0);
    p.flexible = true;
    p.insulation = Some(crate::DuctInsulation { side: crate::InsulationSide::Inside, thickness_mm: 40.0 });
    p.snap_flex_insulation();
    assert_eq!(p.insulation, Some(crate::DuctInsulation { side: crate::InsulationSide::Outside, thickness_mm: 50.0 }));
    assert_eq!(p.acoustic_mm(), Some(50.0));
    p.flexible = false;
    assert_eq!(p.acoustic_mm(), None, "a rigid duct keeps its lagging");
}

#[test]
fn a_run_that_slopes_down_to_the_next_one_makes_no_step_as_well_and_a_short_run_before_it_still_turns_in_an_elbow() {
    let mut d = Drawing::new_metric();
    let p = |level: f64| DuctParams { shape: DuctShape::Rectangular, width_mm: 900.0, height_mm: 720.0, level_mm: Some(level), ..duct(315.0) };
    let add = |d: &mut Drawing, p: DuctParams, a: (f64, f64), b: (f64, f64)| {
        d.add_duct(&Space::Model, Common::default(), p, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)).unwrap()
    };
    // The low run first: the one that slopes is the later one of their joint. It leaves the high one by its start.
    let low = add(&mut d, p(400.0), (2000.0, 2200.0), (2000.0, 9000.0));
    let high = add(&mut d, p(2400.0), (1250.0, 0.0), (2000.0, 0.0));
    let slope = add(&mut d, DuctParams { end_level_mm: Some(400.0), ..p(2400.0) }, (2000.0, 0.0), (2000.0, 2200.0));
    d.draw_duct_elbows(&Space::Model).unwrap();
    let of = |d: &Drawing, h| duct_of(d.entity(h).unwrap()).unwrap();
    for h in [low, high, slope] {
        assert!(of(&d, h).steps.is_empty(), "the slope is the change of level");
    }
    // Too short for a usual elbow: a tight one, that both runs have the length for.
    let bend = [high, slope].iter().filter_map(|h| of(&d, *h).elbow).next().expect("the corner is an elbow");
    assert!(bend.radius_mm < 900.0 && bend.radius_mm > 450.0 && of(&d, high).trim_end_mm < 750.0);
    // It comes down on its straight part: at the high level all through the elbow.
    let s = of(&d, slope);
    assert_eq!(s.altitude_along_mm(s.trim_start_mm / 2.0), Some(2400.0));
    assert_eq!(d.draw_duct_elbows(&Space::Model).unwrap(), 0, "and that is all");
}

fn read(d: &Drawing, h: Handle) -> DuctParams {
    duct_of(d.entity(h).unwrap()).unwrap()
}

#[test]
fn a_duct_cut_in_two_shares_out_its_fittings_and_its_extra_length() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (6000.0, 0.0));
    let mut p = read(&d, h);
    p.extra_m = 5.0;
    p.reducer = Some(DuctReducer { from_mm: 400.0, at_end: false, across_mm: 0.0, from_size: None });
    p.elbow = Some(DuctElbow { angle_deg: 90.0, radius_mm: 200.0, at_end: true });
    p.trim_end_mm = 200.0;
    d.regenerate_duct(h, &p).unwrap();
    let whole = p.length_m();
    let second = d.split_duct_at(&Space::Model, h, Vec2::new(3000.0, 0.0), 10.0).unwrap().unwrap();
    let (a, b) = (read(&d, h), read(&d, second));
    assert!((a.length_m() + b.length_m() - whole).abs() < 1e-6, "{} + {} for {whole}", a.length_m(), b.length_m());
    assert_eq!((a.reducer, b.reducer), (p.reducer, None));
    assert_eq!((a.elbow, b.elbow), (None, p.elbow));
    assert_eq!((a.trim_end_mm, b.trim_start_mm, b.trim_end_mm), (0.0, 0.0, 200.0));
}

#[test]
fn a_grip_drag_that_is_refused_changes_nothing_and_a_step_that_no_longer_fits_does_not_refuse_it() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (1000.0, 0.0));
    let before = d.duct_ends(h).unwrap();
    assert!(d.stretch_duct_grip(h, 2, Vec2::new(0.0, 1.0e9)).is_err(), "too long");
    assert_eq!(d.duct_ends(h).unwrap(), before);
    // A scaled duct can't be drawn again: it stays where it was too.
    d.modify_entity(h, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.scale.x = 2.0;
        }
    })
    .unwrap();
    let before = d.duct_ends(h).unwrap();
    assert!(d.stretch_duct_grip(h, 1, Vec2::new(1000.0, 500.0)).is_err());
    assert_eq!(d.duct_ends(h).unwrap(), before);
    // A step that no longer fits goes, and the shortening is accepted.
    let other = add_duct(&mut d, (0.0, 3000.0), (1000.0, 3000.0));
    let mut p = read(&d, other);
    p.steps = vec![DuctStep { at_mm: 800.0, shift_mm: 200.0 }];
    d.regenerate_duct(other, &p).unwrap();
    assert!(d.stretch_duct_grip(other, 2, Vec2::new(900.0, 3000.0)).unwrap());
    assert!(read(&d, other).steps.is_empty());
}

#[test]
fn the_pieces_of_a_sloping_duct_are_measured_along_it_and_its_ends_are_level() {
    let p = DuctParams { length: 4000.0, level_mm: Some(0.0), end_level_mm: Some(3000.0), ..duct(200.0) };
    let cuts = p.piece_cuts();
    assert!(cuts.iter().all(|c| c.length_mm <= p.piece_spacing_mm() + 1e-6), "no piece is longer than the stock: {cuts:?}");
    assert!((cuts.iter().map(|c| c.length_mm).sum::<f64>() - 5000.0).abs() < 1e-6);
    assert!((p.piece_used_at_exit_mm() - 2000.0).abs() < 1e-6);
    // 10 m in plan, a metre level at each end: 8 m in plan rise by 6 m, which makes 10 m.
    let bent = DuctParams { length: 10_000.0, trim_start_mm: 1000.0, trim_end_mm: 1000.0, end_level_mm: Some(6000.0), ..p.clone() };
    assert!((bent.length_m() - 12.0).abs() < 1e-9, "{}", bent.length_m());
    // A vertical one has its pieces too.
    let up = DuctParams { length: 1.0, end_level_mm: Some(4000.0), ..p };
    assert!(up.is_vertical());
    assert!((up.piece_cuts().iter().map(|c| c.length_mm).sum::<f64>() - 4000.0).abs() < 2.0, "{:?}", up.piece_cuts());
}

#[test]
fn a_very_long_duct_has_no_piece_longer_than_its_stock() {
    let p = DuctParams { length: 150_000.0, shape: DuctShape::Rectangular, width_mm: 400.0, height_mm: 200.0, piece_mm: Some(300.0), ..duct(400.0) };
    assert!(p.piece_cuts().iter().all(|c| c.length_mm <= 300.0 + 1e-6));
}

#[test]
fn an_accessory_is_placed_along_the_sloping_piece_it_is_on_and_one_at_the_very_end_is_kept() {
    let mut d = Drawing::new_metric();
    let h = add_duct(&mut d, (0.0, 0.0), (4000.0, 0.0));
    let p = DuctParams { level_mm: Some(0.0), end_level_mm: Some(3000.0), piece_mark: "A".into(), ..read(&d, h) };
    d.regenerate_duct(h, &p).unwrap();
    for x in [1000.0, 4000.0] {
        let a = AccessoryParams::on_duct(AccessoryKind::Damper, 200.0, HvacUnits::default());
        d.add_accessory(&Space::Model, Common::default(), &a, Vec2::new(x, 0.0), 0.0).unwrap();
    }
    let pieces = d.duct_pieces();
    let on: Vec<f64> = pieces.iter().flat_map(|q| q.accessories.iter().map(|a| a.1)).collect();
    assert_eq!(on.len(), 2, "{on:?}");
    assert!((on[0] - 1250.0).abs() < 1e-6, "{on:?}");
}

#[test]
fn a_cone_goes_when_its_run_is_taken_away_and_an_elbow_turns_over_with_its_run() {
    let mut d = Drawing::new_metric();
    let (first, second) = (add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (6000.0, 0.0)));
    let wide = DuctParams { diameter_mm: 315.0, ..read(&d, second) };
    d.regenerate_duct(second, &wide).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert!(read(&d, second).reducer.is_some());
    d.stretch_duct_grip(second, 1, Vec2::new(4500.0, 5000.0)).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert_eq!((read(&d, first).reducer, read(&d, second).reducer), (None, None));

    let mut d = Drawing::new_metric();
    let hs = [add_duct(&mut d, (0.0, 0.0), (3000.0, 0.0)), add_duct(&mut d, (3000.0, 0.0), (3000.0, 3000.0))];
    d.draw_duct_elbows(&Space::Model).unwrap();
    let angle = |d: &Drawing| hs.iter().find_map(|h| read(d, *h).elbow).unwrap().angle_deg;
    let before = angle(&d);
    d.stretch_duct_grip(hs[1], 2, Vec2::new(3000.0, -3000.0)).unwrap();
    d.draw_duct_elbows(&Space::Model).unwrap();
    assert!(angle(&d) * before < 0.0, "{before} then {}", angle(&d));
}

#[test]
fn a_cone_as_long_as_its_run_still_has_its_two_sides() {
    let p =
        DuctParams { length: 1000.0, reducer: Some(DuctReducer { from_mm: 400.0, at_end: false, across_mm: 0.0, from_size: None }), ..duct(200.0) };
    let sides = |p: &DuctParams| polylines(&p.generate(false).unwrap()).iter().filter(|l| l.iter().any(|q| (q.y.abs() - 200.0).abs() < 1e-6)).count();
    assert_eq!(sides(&DuctParams { reducer_len_mm: Some(1000.0), ..p.clone() }), sides(&p));
}

#[test]
fn the_flow_typed_on_a_unit_goes_to_the_open_end_of_its_duct() {
    let mut d = Drawing::new_metric();
    let mut unit = ahu();
    unit.set_typed_flow(AirDirection::Supply, Some(800.0));
    d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
    let h = add_duct(&mut d, (500.0, 150.0), (4500.0, 150.0));
    d.regenerate_duct(h, &DuctParams { air: AirDirection::Supply, air_set: true, ..read(&d, h) }).unwrap();
    let nets = d.duct_networks().unwrap();
    let net = nets.iter().find(|n| n.ducts.contains(&h)).expect("the duct is sized");
    assert!(net.network.segments.iter().any(|s| s.imposed_flow_m3h == Some(800.0)));
}
