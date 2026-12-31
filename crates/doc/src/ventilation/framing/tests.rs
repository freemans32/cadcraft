use super::*;

fn frame(model: FrameModel) -> FrameParams {
    let mut p = FrameParams::new("CH1", 9000.0, 12_000.0, HvacUnits::default());
    p.take_model(model);
    p
}

fn all() -> impl Iterator<Item = FrameModel> {
    FrameModel::ALL.iter().filter_map(|(id, _)| FrameModel::parse(id))
}

#[test]
fn each_model_finds_sections_that_hold_and_heavier_loads_take_more_timber() {
    for m in all() {
        let mut p = frame(m);
        let st = p.choose_sections().unwrap();
        assert!(st.worst() <= p.target + 1e-9 && st.holds(), "{m:?} {:?}", st.checks);
        let volume = |p: &FrameParams| p.pieces().iter().map(|q| q.size.b * q.size.h * q.length_mm()).sum::<f64>();
        let mut hard =
            FrameParams { cover: FrameCover::LargePlain, snow_zone: SnowZone::E, altitude_m: 900.0, wind_region: WindRegion::Four, ..p.clone() };
        hard.choose_sections().unwrap();
        assert!(volume(&hard) > volume(&p), "{m:?}");
        assert_eq!(FrameParams::from_xdata(&p.to_xdata().unwrap()).as_ref(), Some(&p));
    }
}

#[test]
fn the_wind_matches_the_published_pressures() {
    // Peak pressure 0 to 100 m, region 2: orders the table of the guide gives for these surroundings.
    let at = |terrain, region| FrameParams { terrain, wind_region: region, ..frame(FrameModel::Traditional) }.wind(4.5, 3.15, 4.0).peak;
    assert!(at(Terrain::Sea, WindRegion::Two) > at(Terrain::Open, WindRegion::Two));
    assert!(at(Terrain::Open, WindRegion::Two) > at(Terrain::Town, WindRegion::Two));
    let (one, four) = (at(Terrain::Hedges, WindRegion::One), at(Terrain::Hedges, WindRegion::Four));
    assert!((four / one - (28.0_f64 / 22.0).powi(2)).abs() < 1e-9, "a pressure goes with the square of the speed");
}

#[test]
fn a_truss_gives_the_walls_what_it_carries() {
    let mut p = frame(FrameModel::Traditional);
    let st = p.choose_sections().unwrap();
    // Snow and weight on the plan a truss carries, half on each wall.
    let plan = p.span_mm / 2e3 * 4.0;
    let slope = st.dead / p.pitch_deg.to_radians().cos() + st.snow.roof + p.inside_kn();
    let direct = plan * slope;
    assert!((st.bearing.down / direct - 1.0).abs() < 0.25, "{} against {direct}", st.bearing.down);
    assert!(st.bearing.down_safe > st.bearing.down);
}

#[test]
fn a_section_chosen_by_hand_stays_and_says_when_it_is_too_weak() {
    let mut p = frame(FrameModel::Traditional);
    p.sections.insert("purlin".into(), "65x150".into());
    p.by_hand.push(FramePart::Purlin);
    let st = p.choose_sections().unwrap();
    assert_eq!(p.section(FramePart::Purlin).name(), "65x150");
    assert!(st.check(FramePart::Purlin).unwrap().rate > 1.0 && !st.holds() && !st.warnings.is_empty());
}

#[test]
fn the_pieces_meet_and_stay_over_the_building() {
    for hipped in [false, true] {
        for m in all().filter(|m| !hipped || *m == FrameModel::Traditional) {
            let mut p = FrameParams { hipped, ..frame(m) };
            p.choose_sections().unwrap();
            let (over, ridge) = (p.overhang_mm + 1.0, p.ridge_mm());
            let list = p.pieces();
            assert!(!list.is_empty());
            for q in &list {
                for e in [q.a, q.b] {
                    let inside = |v: f64, long: f64| v > -over && v < long + over;
                    assert!(inside(e.x, p.length_mm) && inside(e.y, p.span_mm), "{m:?} {q:?}");
                    assert!(e.z > p.elevation_mm - over && e.z < ridge + over, "{m:?} {q:?}");
                }
                assert!(q.up.dot((q.b - q.a).normalized()).abs() < 1e-6 && (q.up.len() - 1.0).abs() < 1e-6, "{q:?}");
            }
            // The rafters reach the covering: their upper face is on the plane that starts at `cover_mm`.
            if let Some(r) = list.iter().find(|q| q.part == FramePart::Rafter) {
                let top = r.a + r.up * (r.size.h / 2.0);
                let plane = p.cover_mm() + top.y * p.pitch_deg.to_radians().tan();
                assert!((top.z - plane).abs() < 1.0, "{m:?}: {} against {plane}", top.z);
            }
            assert!(!p.generate().unwrap().is_empty());
        }
    }
}

#[test]
fn trusses_placed_one_by_one_are_where_they_were_asked() {
    let p = FrameParams { trusses_at_mm: vec![3000.0, 7000.0], ..frame(FrameModel::Traditional) };
    assert_eq!(p.built_trusses(), vec![3000.0, 7000.0]);
    assert!(FrameParams { trusses_at_mm: vec![500.0], ..p }.validate().is_err(), "a gap no purlin crosses");
}

#[test]
fn every_department_has_its_snow_and_its_wind() {
    for d in crate::ventilation::departments() {
        assert!(frame_climate(d.code).is_some(), "{}", d.code);
    }
}

#[test]
fn hostile_and_extreme_frames_never_break() {
    let good = frame(FrameModel::Traditional);
    for bad in [f64::NAN, f64::INFINITY, -5.0, 0.0, 1e12] {
        for p in [
            FrameParams { span_mm: bad, ..good.clone() },
            FrameParams { length_mm: bad, ..good.clone() },
            FrameParams { pitch_deg: bad, ..good.clone() },
            FrameParams { spacing_mm: bad, ..good.clone() },
            FrameParams { rafter_mm: bad, ..good.clone() },
            FrameParams { target: bad, ..good.clone() },
        ] {
            assert!(p.study().is_err() && p.generate().is_err());
        }
    }
    for m in all() {
        for span in [2000.0, 25_000.0] {
            for pitch in [m.least_slope(), 60.0] {
                for purlins in [0, 15] {
                    let mut p = FrameParams { span_mm: span, pitch_deg: pitch, purlins, length_mm: 9000.0, fire_min: 30.0, ..frame(m) };
                    let st = p.choose_sections().unwrap_or_else(|e| panic!("{m:?} {span} {pitch} {purlins}: {e}"));
                    assert!(st.checks.iter().all(|c| c.rate.is_finite()) && st.bend_mm.is_finite() && st.bearing.down.is_finite(), "{m:?}");
                    assert!(p.pieces().iter().all(|q| q.a.is_finite() && q.b.is_finite() && q.up.is_finite()));
                }
            }
        }
    }
}

#[test]
fn the_edge_of_the_roof_is_carried_past_the_wall_and_a_wider_one_takes_more() {
    for m in all() {
        let mut p = frame(m);
        p.choose_sections().unwrap();
        let part = if m.trussed() { FramePart::Principal } else { FramePart::Rafter };
        let low = p.pieces().iter().filter(|q| q.part == part).map(|q| q.a.y.min(q.b.y)).fold(f64::MAX, f64::min);
        assert!(low < 0.0, "{m:?}: nothing goes past the wall: {low}");
        let rate = |over: f64| FrameParams { overhang_mm: over, ..p.clone() }.study().unwrap().check(part).unwrap().rate;
        assert!(rate(1500.0) > rate(300.0), "{m:?}: {} {}", rate(1500.0), rate(300.0));
    }
}
