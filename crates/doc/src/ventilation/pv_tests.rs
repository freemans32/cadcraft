use super::*;
use crate::ventilation::{RoofKind, RoofParams};

fn pitched() -> RoofParams {
    let o = vec![Vec2::new(0.0, 0.0), Vec2::new(10000.0, 0.0), Vec2::new(10000.0, 8000.0), Vec2::new(0.0, 8000.0)];
    RoofParams { kind: RoofKind::Shed, pitch_deg: 20.0, angle_deg: 0.0, ..RoofParams::new("R", o, HvacUnits::default()) }
}

/// A field laid on a plane of a roof lies on it: same slope, at the roof's height to the clearance.
#[test]
fn a_field_on_a_roof_pan_takes_its_slope_and_stays_at_its_height_to_the_clearance() {
    let roof = pitched();
    let at = Vec2::new(3000.0, 2000.0);
    let (tilt, facing, height) = roof_plane_at(&roof, at).unwrap();
    assert!((tilt - 20.0).abs() < 1e-6, "{tilt}");
    let p = PvArrayParams { tilt_deg: tilt, facing_deg: facing, elevation_mm: height, rows: 2, columns: 3, ..PvArrayParams::default() };
    let heights = |p: &PvArrayParams| {
        p.modules().iter().flat_map(|m| m.corners.iter().zip(m.heights_mm).map(|(c, h)| (*c, h)).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    for (c, h) in heights(&p) {
        let (_, _, roof_h) = roof_plane_at(&roof, at + c).unwrap();
        // Each corner is above the roof by the clearance, whatever its place on the pan.
        assert!((h - roof_h - p.clearance_mm).abs() < 1e-6, "{c:?} {h} {roof_h}");
    }
}

/// The plan of a tilted module is shorter than the module by the cosine of the tilt.
#[test]
fn a_tilted_module_is_drawn_shortened_in_plan() {
    let p = PvArrayParams { rows: 1, columns: 1, tilt_deg: 30.0, facing_deg: 270.0, ..PvArrayParams::default() };
    let m = &p.modules()[0];
    let depth_plan = m.corners[0].dist(m.corners[3]);
    assert!((depth_plan - p.module.length_mm * 30f64.to_radians().cos()).abs() < 1e-6, "{depth_plan}");
    assert!((m.heights_mm[3] - m.heights_mm[0] - p.module.length_mm * 0.5).abs() < 1e-6);
}

/// A module taken out leaves one fewer, and the others keep their place.
#[test]
fn a_module_taken_out_is_not_placed_and_the_others_do_not_move() {
    let full = PvArrayParams { rows: 2, columns: 3, ..PvArrayParams::default() };
    let cut = PvArrayParams { removed: vec![(0, 1)], ..full.clone() };
    assert_eq!(full.modules().len(), 6);
    assert_eq!(cut.modules().len(), 5);
    let kept = |p: &PvArrayParams, r, c| p.modules().into_iter().find(|m| m.row == r && m.column == c).map(|m| m.corners);
    assert_eq!(kept(&full, 1, 2), kept(&cut, 1, 2));
    assert_eq!(kept(&cut, 0, 1), None);
}

/// The distance between rows grows with the latitude and with the tilt.
#[test]
fn the_gap_between_rows_grows_with_the_latitude_and_with_the_tilt() {
    let gap = |lat, tilt| row_shade_gap_mm(lat, tilt, 1722.0);
    assert!(gap(48.0, 15.0) > gap(43.0, 15.0));
    assert!(gap(46.0, 25.0) > gap(46.0, 10.0));
    assert!(gap(46.0, 10.0) > 0.0);
}

/// Rows in racks stand further apart as the latitude goes up (their pitch uses the shade gap).
#[test]
fn rows_in_racks_stand_apart_by_the_shade_gap_unless_one_is_given() {
    let racks = |lat, gap| PvArrayParams {
        support: PvSupport::Ballast,
        tilt_deg: 15.0,
        latitude_deg: lat,
        row_gap_mm: gap,
        rows: 2,
        columns: 1,
        ..PvArrayParams::default()
    };
    let pitch = |p: &PvArrayParams| {
        let m = p.modules();
        m[0].corners[0].dist(m[1].corners[0])
    };
    assert!(pitch(&racks(50.0, None)) > pitch(&racks(42.0, None)));
    let fixed = pitch(&racks(50.0, Some(300.0)));
    assert!((fixed - (1722.0 * 15f64.to_radians().cos() + 300.0)).abs() < 1e-6);
}

/// Filling puts no module outside the setback or on an obstacle, and gives the same result every time.
#[test]
fn a_fill_keeps_to_the_setback_and_off_the_obstacles_and_is_the_same_every_time() {
    let outline = vec![Vec2::new(0.0, 0.0), Vec2::new(12000.0, 0.0), Vec2::new(12000.0, 8000.0), Vec2::new(0.0, 8000.0)];
    let chimney = vec![Vec2::new(5000.0, 3000.0), Vec2::new(5600.0, 3000.0), Vec2::new(5600.0, 3600.0), Vec2::new(5000.0, 3600.0)];
    let base = PvArrayParams { facing_deg: 270.0, tilt_deg: 0.0, ..PvArrayParams::default() };
    let fill = || base.fill(&outline, std::slice::from_ref(&chimney), 500.0, 300.0).unwrap();
    let (origin, p) = fill();
    assert_eq!(fill().1, p);
    let placed = p.modules();
    assert!(!placed.is_empty() && placed.len() < (p.rows * p.columns) as usize);
    for m in &placed {
        for c in m.corners {
            let c = c + origin;
            assert!(c.x >= 500.0 - 1e-6 && c.x <= 11500.0 + 1e-6 && c.y >= 500.0 - 1e-6 && c.y <= 7500.0 + 1e-6, "{c:?}");
        }
        let (lo, hi) = (m.corners[0] + origin, m.corners[2] + origin);
        let (x0, x1, y0, y1) = (lo.x.min(hi.x), lo.x.max(hi.x), lo.y.min(hi.y), lo.y.max(hi.y));
        assert!(x1 < 5000.0 - 300.0 || x0 > 5600.0 + 300.0 || y1 < 3000.0 - 300.0 || y0 > 3600.0 + 300.0, "on the chimney: {m:?}");
    }
    // Without the obstacle more modules fit.
    assert!(base.fill(&outline, &[], 500.0, 300.0).unwrap().1.modules().len() > placed.len());
}

/// The data of a field survive the drawing's file and a file written before a field was added reads with defaults.
#[test]
fn a_field_keeps_its_data_and_an_older_object_reads_with_defaults() {
    let p = PvArrayParams {
        name: "PV1".into(),
        support: PvSupport::Ballast,
        back_to_back: true,
        rows: 4,
        removed: vec![(1, 1)],
        strings: vec![PvString { name: "1.1".into(), modules: vec![(0, 0), (0, 1)], inverter: "OND1".into(), mppt: 2 }],
        ..PvArrayParams::default()
    };
    assert_eq!(PvArrayParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
    let old: PvArrayParams = serde_json::from_str(r#"{"name":"A"}"#).unwrap();
    assert!(old.validate().is_ok() && old.rows >= 1);
}

#[test]
fn hostile_fields_are_refused() {
    let ok = PvArrayParams { name: "A".into(), ..PvArrayParams::default() };
    assert!(ok.validate().is_ok());
    for bad in [
        PvArrayParams { rows: 0, ..ok.clone() },
        PvArrayParams { columns: MAX_PV_COLUMNS + 1, ..ok.clone() },
        PvArrayParams { tilt_deg: f64::NAN, ..ok.clone() },
        PvArrayParams { tilt_deg: 120.0, ..ok.clone() },
        PvArrayParams { removed: vec![(0, 0); MAX_PV_REMOVED + 1], ..ok.clone() },
        PvArrayParams { module: PvModule { power_wc: -1.0, ..PvModule::default() }, ..ok.clone() },
    ] {
        assert!(bad.validate().is_err());
        assert!(bad.modules().is_empty());
    }
}

/// Back to back: the two rows of a pair meet at their high edges.
#[test]
fn back_to_back_rows_meet_at_their_high_edges() {
    let p = PvArrayParams { support: PvSupport::Ballast, back_to_back: true, tilt_deg: 10.0, rows: 2, columns: 1, ..PvArrayParams::default() };
    let m = p.modules();
    assert!(m[0].corners[3].dist(m[1].corners[3]) < 1e-6 && m[0].corners[2].dist(m[1].corners[2]) < 1e-6);
    // Their lower edges are on each side: they face opposite ways.
    assert!(m[0].corners[0].dist(m[1].corners[0]) > 1000.0);
}

#[test]
fn drawing_a_field_gives_an_outline_per_module_and_the_object_is_found_again() {
    let mut d = crate::Drawing::new_metric();
    let p = PvArrayParams { name: "PV1".into(), rows: 2, columns: 2, ..PvArrayParams::default() };
    let h = d.add_pv_array(&crate::Space::Model, crate::Common::default(), Vec2::new(100.0, 100.0), p.clone()).unwrap();
    let e = d.entity(h).unwrap();
    assert_eq!(pv_array_of(e), Some(p));
}

fn ring(pts: &[(f64, f64)]) -> Vec<Vec2> {
    pts.iter().map(|(x, y)| Vec2::new(*x, *y)).collect()
}

/// The setback is not where the grid starts from: what fits exactly is laid, and nothing where the setbacks meet.
#[test]
fn a_fill_starts_at_the_setback_and_stops_when_nothing_is_left() {
    let p = PvArrayParams { tilt_deg: 0.0, ..PvArrayParams::default() };
    let (w, l) = p.module_sides_mm();
    let roof = ring(&[(0.0, 0.0), (w + 1000.0, 0.0), (w + 1000.0, l + 1000.0), (0.0, l + 1000.0)]);
    assert_eq!(p.fill(&roof, &[], 500.0, 0.0).unwrap().1.modules().len(), 1);
    assert!(p.fill(&roof, &[], 510.0, 0.0).is_none());
    assert!(p.fill(&ring(&[(0.0, 0.0), (5000.0, 0.0), (5000.0, 5000.0), (0.0, 5000.0)]), &[], 6000.0, 0.0).is_none());
}

/// A notch narrower than a module, between its corners, keeps it off.
#[test]
fn no_module_goes_over_a_notch_of_the_outline() {
    let p = PvArrayParams { tilt_deg: 0.0, ..PvArrayParams::default() };
    let notched = ring(&[(0.0, 0.0), (500.0, 0.0), (500.0, 400.0), (600.0, 400.0), (600.0, 0.0), (6000.0, 0.0), (6000.0, 2000.0), (0.0, 2000.0)]);
    let (origin, f) = p.fill(&notched, &[], 0.0, 0.0).unwrap();
    for m in f.modules() {
        let (a, b) = (m.corners[0] + origin, m.corners[2] + origin);
        assert!(a.x.min(b.x) > 599.0 || a.x.max(b.x) < 501.0 || a.y.min(b.y) > 399.0, "{m:?}");
    }
}

/// Racks back to back: every row that fits is laid.
#[test]
fn a_fill_lays_every_pair_of_rows_that_fits() {
    let p = PvArrayParams { support: PvSupport::Ballast, back_to_back: true, tilt_deg: 10.0, row_gap_mm: Some(500.0), ..PvArrayParams::default() };
    let deep = 4.0 * p.module_sides_mm().1 * 10f64.to_radians().cos() + 500.0;
    for (more, rows) in [(1.0, 4), (-1.0, 3)] {
        let roof = ring(&[(0.0, 0.0), (5000.0, 0.0), (5000.0, deep + more), (0.0, deep + more)]);
        assert_eq!(p.fill(&roof, &[], 0.0, 0.0).unwrap().1.rows, rows);
    }
}
