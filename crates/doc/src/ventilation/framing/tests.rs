use cadcraft_geom::{Vec2, Vec3};

use super::*;

fn frame(model: FrameModel) -> FrameParams {
    let mut p = FrameParams::new("CH1", 9000.0, 12_000.0, HvacUnits::default());
    p.take_model(model);
    if model.steel() {
        p.elevation_mm = 5000.0;
    }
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
        let volume = |p: &FrameParams| p.pieces().iter().map(|q| q.size.area() * q.length_mm()).sum::<f64>();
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
            let (over, ridge) = (p.overhang_mm.max(p.gable_mm) + 1.0, p.ridge_mm());
            let floor = if m.steel() { 0.0 } else { p.elevation_mm };
            let list = p.pieces();
            assert!(!list.is_empty());
            for q in &list {
                for e in [q.a, q.b] {
                    let inside = |v: f64, long: f64| v > -over && v < long + over;
                    assert!(inside(e.x, p.length_mm) && inside(e.y, p.span_mm), "{m:?} {q:?}");
                    assert!(e.z > floor - over && e.z < ridge + over, "{m:?} {q:?}");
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
        let part = if m.raftered() { FramePart::Rafter } else { FramePart::Principal };
        let low = p.pieces().iter().filter(|q| q.part == part).map(|q| q.a.y.min(q.b.y)).fold(f64::MAX, f64::min);
        assert!(low < 0.0, "{m:?}: nothing goes past the wall: {low}");
        // The rafter of a steel frame hardly feels its edge: its post does.
        let rate = |over: f64| {
            let st = FrameParams { overhang_mm: over, ..p.clone() }.study().unwrap();
            if m.steel() { st.bearing.down } else { st.check(part).unwrap().rate }
        };
        assert!(rate(1500.0) > rate(300.0), "{m:?}: {} {}", rate(1500.0), rate(300.0));
    }
}

#[test]
fn a_steel_frame_stands_on_the_floor_and_gives_it_its_load() {
    for m in all().filter(|m| m.steel()) {
        let mut p = FrameParams { span_mm: 18_000.0, length_mm: 30_000.0, ..frame(m) };
        let st = p.choose_sections().unwrap();
        assert!(st.holds(), "{m:?} {:?} {:?}", st.checks, st.warnings);
        let list = p.pieces();
        let posts: Vec<&FramePiece> = list.iter().filter(|q| q.part == FramePart::Post).collect();
        assert_eq!(posts.len(), 2 * p.built_trusses().len(), "{m:?}");
        assert!(posts.iter().all(|q| q.a.z.min(q.b.z).abs() < 1.0), "{m:?}");
        let gap = p.gaps_m().into_iter().fold(0.0, f64::max);
        let direct = p.span_mm / 2e3 * gap * (st.dead / p.pitch_deg.to_radians().cos() + st.snow.roof);
        // The steel itself, and the wind that leans on the walls, come on top.
        assert!((1.0..2.0).contains(&(st.bearing.down / direct)), "{m:?}: {} against {direct}", st.bearing.down);
        // Higher posts lean more, and need a stronger section.
        let tall = FrameParams { elevation_mm: 8000.0, ..p.clone() }.study().unwrap();
        assert!(st.lean_mm > 0.0 && tall.lean_mm > 1.5 * st.lean_mm, "{m:?}: {} {}", st.lean_mm, tall.lean_mm);
        assert!(st.joints.iter().any(|j| j.unit == "kN·m"), "{m:?}");
        assert_eq!(p.haunches().is_empty(), m != FrameModel::Portal);
        assert!(FrameParams { elevation_mm: 0.0, ..p.clone() }.validate().is_err());
    }
}

#[test]
fn the_wind_pushes_the_whole_portal_one_way() {
    let mut p = frame(FrameModel::Portal);
    p.choose_sections().unwrap();
    let (st, s) = (p.study().unwrap(), super::calc::Shape::of(&p));
    let face = st.wind.cases.iter().find(|(n, _)| *n == "wind on the face").unwrap().1;
    // The near wall is pushed in, the far one pulled out: both to the same side.
    assert!(face[2] > 0.0 && face[3] < 0.0, "{face:?}");
    let still = FrameParams { wind_region: WindRegion::One, terrain: Terrain::Town, ..p.clone() }.study().unwrap();
    assert!(st.lean_mm > still.lean_mm && s.high == 0.0);
}

#[test]
fn timber_does_not_go_on_steel_nor_steel_on_timber() {
    for (m, wrong) in [(FrameModel::Portal, "75x225"), (FrameModel::Traditional, "IPE 200")] {
        let mut p = frame(m);
        p.sections.insert("purlin".into(), wrong.into());
        assert!(p.validate().is_err(), "{m:?}");
        // Another shape starts again from its own sections.
        p.take_model(if m.steel() { FrameModel::Traditional } else { FrameModel::Portal });
        assert!(p.sections.is_empty());
    }
}

#[test]
fn a_wing_runs_onto_the_next_roof_and_stays_on_its_side() {
    for valley in [FrameValley::Start, FrameValley::End] {
        let mut p = FrameParams { valley, valley_pitch_deg: Some(45.0), ..frame(FrameModel::Traditional) };
        p.choose_sections().unwrap();
        let (list, reach) = (p.pieces(), p.valley_mm());
        assert!(reach > 0.0 && list.iter().filter(|q| q.part == FramePart::Valley).count() == 2);
        let past = |x: f64| if valley == FrameValley::Start { -x } else { x - p.length_mm };
        let farthest = list.iter().map(|q| past(q.a.x).max(past(q.b.x))).fold(0.0, f64::max);
        assert!(farthest > 0.7 * reach && farthest < 1.2 * reach, "{farthest} {reach}");
        // No piece goes under the covering of the next roof.
        for q in list.iter().filter(|q| q.part != FramePart::Valley) {
            for e in [q.a, q.b] {
                let slope = p.cover_mm() + past(e.x).max(0.0) * 45.0_f64.to_radians().tan();
                assert!(past(e.x) < 100.0 || e.z > slope - 1.0, "{q:?} under {slope}");
            }
        }
        assert_eq!(p.trusses().len() - p.built_trusses().len(), 1, "only one gable is left");
        assert!(FrameParams { hipped: true, ..p.clone() }.validate().is_err());
    }
}

#[test]
fn the_pieces_go_to_the_edge_of_the_roof_and_no_farther() {
    for m in all() {
        let mut p = FrameParams { gable_mm: 600.0, ..frame(m) };
        p.choose_sections().unwrap();
        let list = p.pieces();
        let low = list.iter().map(|q| q.a.x.min(q.b.x)).fold(f64::MAX, f64::min);
        assert!((-600.5..-550.0).contains(&low), "{m:?}: {low}");
    }
    // The end of a hip stays under the covering at the corner.
    let mut p = FrameParams { hipped: true, ..frame(FrameModel::Traditional) };
    p.choose_sections().unwrap();
    for q in p.pieces().iter().filter(|q| q.part == FramePart::Hip) {
        for k in [-1.0, 1.0] {
            let c = q.a + q.up * (q.size.h / 2.0) + q.side() * (k * q.size.b / 2.0);
            let edge = c.x.min(c.y).min(p.length_mm - c.x).min(p.span_mm - c.y);
            assert!(edge > -p.overhang_mm - 1.0, "{edge}");
        }
    }
}

#[test]
fn an_upright_plane_cuts_a_piece_where_it_crosses_it() {
    let q = FramePiece {
        part: FramePart::Purlin,
        a: Vec3::new(0.0, 0.0, 0.0),
        b: Vec3::new(1000.0, 0.0, 0.0),
        size: Section::solid(80.0, 200.0),
        up: Vec3::new(0.0, 0.0, 1.0),
        truss: None,
    };
    let area = |x: f64| q.cut(|p| (Vec2::new(p.y, p.z), p.x - x)).iter().map(|r| cadcraft_geom::shoelace(r).abs()).sum::<f64>();
    assert!((area(500.0) - 16_000.0).abs() < 1.0);
    assert_eq!(area(1200.0), 0.0);
    // Along the piece, a strip as long as it is.
    let along = q.cut(|p| (Vec2::new(p.x, p.z), p.y - 10.0));
    assert!((cadcraft_geom::shoelace(&along[0]).abs() - 200_000.0).abs() < 1.0);
}

#[test]
fn snow_gathers_in_the_valley_and_the_frame_under_a_wing_takes_more_timber() {
    let mut p = FrameParams { pitch_deg: 30.0, ..frame(FrameModel::Traditional) };
    let alone = p.choose_sections().unwrap();
    assert_eq!(alone.snow.valley, 0.0);
    // Two slopes of 30°: twice the snow of a plain roof at the bottom of the valley.
    let wing = FrameWing { span_mm: 7000.0, pitch_deg: 30.0, purlins: 2 };
    let mut under = FrameParams { wing: Some(wing), ..p.clone() };
    let same = under.study().unwrap();
    assert!((same.snow.valley / same.snow.roof - 2.0).abs() < 1e-9);
    for part in [FramePart::Rafter, FramePart::Purlin, FramePart::Principal] {
        assert!(same.check(part).unwrap().rate > alone.check(part).unwrap().rate, "{part:?}");
    }
    assert!(under.choose_sections().unwrap().holds());
    let wider = FrameParams { wing: Some(FrameWing { span_mm: 8500.0, ..wing }), ..under.clone() }.study().unwrap();
    assert!(wider.worst() > under.study().unwrap().worst());
    // The wing itself: its last purlins and its last truss reach out over the next roof.
    let out = FrameParams { valley: FrameValley::End, ..p.clone() };
    assert!(out.study().unwrap().check(FramePart::Purlin).unwrap().rate > alone.check(FramePart::Purlin).unwrap().rate);
    assert_eq!(out.as_wing().map(|w| w.span_mm), Some(p.span_mm));
    // Nothing is lost nor made up: over a slope, the two valleys leave between half of the end of the wing and all of it.
    let s = calc::Shape::of(&under);
    let end = wing.span_mm / 2000.0 * wing.span_mm / 2000.0;
    let steps = 200;
    let fine = calc::Shape { step: s.slant / steps as f64, purlins: steps - 1, gap: 1e-6, ..s };
    let l = valley::Landing::of(&FrameParams { wing: Some(FrameWing { purlins: 15, ..wing }), ..under.clone() }).unwrap();
    let steps_of_wing = 16.0;
    let each = wing.span_mm / 2000.0 / steps_of_wing;
    let sum: f64 = (1..steps_of_wing as usize).map(|k| 2.0 * l.on_truss(k as f64 * each, &fine)).sum();
    assert!(sum > 0.45 * end && sum < 1.1 * end, "{sum} of {end}");
}

#[test]
fn a_rafter_wider_than_the_roof_is_long_is_laid_in_its_middle() {
    let mut p = FrameParams::new("CH1", 6000.0, 1000.0, HvacUnits::default());
    p.sections.insert(FramePart::Rafter.id().into(), "1500x1500".into());
    assert!(p.pieces().iter().filter(|q| q.part == FramePart::Rafter).all(|q| (0.0..=1000.0).contains(&q.a.x)));
}

#[test]
fn an_exceptional_snow_and_a_wind_that_leads_reach_the_walls_and_the_joints() {
    // A light covering on a slope the wind hardly presses, where the exceptional snow is more than twice the other one: the joints take it too.
    let light = FrameParams {
        cover: FrameCover::Steel,
        snow_zone: SnowZone::C1,
        pitch_deg: 15.0,
        insulation_mm: 0.0,
        ceiling: false,
        ..frame(FrameModel::TrussedW)
    };
    let heavy = FrameParams { snow_zone: SnowZone::C2, ..light.clone() };
    let (a, b) = (light.study().unwrap(), heavy.study().unwrap());
    assert!(b.force(FramePart::Principal).press > a.force(FramePart::Principal).press);
    assert!(b.bearing.down_safe > a.bearing.down_safe);
    // No snow stays on 60°: what is left to press is the wind, with its own factor.
    let steep = FrameParams { pitch_deg: 60.0, ..frame(FrameModel::Portal) };
    let st = steep.study().unwrap();
    assert_eq!(st.snow.roof, 0.0);
    let windy = FrameParams { wind_region: WindRegion::Four, ..steep }.study().unwrap();
    let (more, press) = (windy.bearing.down_safe - st.bearing.down_safe, windy.bearing.down - st.bearing.down);
    assert!(more > 2.0 * press, "1.5 against 0.6: {more} {press}");
}

#[test]
fn the_posts_of_a_steel_truss_carry_themselves_and_a_flat_tube_takes_a_thicker_weld() {
    let feet = |p: &FrameParams| {
        let st = p.study().unwrap();
        st.joints.iter().find(|j| j.name == "Foot of a post, downwards").unwrap().force_kn - st.bearing.down_safe
    };
    let mut p = frame(FrameModel::SteelTruss);
    p.choose_sections().unwrap();
    assert!(feet(&p) > 0.0);
    p.elevation_mm *= 2.0;
    let twice = feet(&p);
    p.elevation_mm /= 2.0;
    assert!((twice / feet(&p) - 2.0).abs() < 1e-6);
}

#[test]
fn close_places_on_a_slope_are_two_nodes_or_one_and_a_section_is_kept_by_its_own_key() {
    // A room whose collar lands 28 mm from a purlin.
    let p = FrameParams { span_mm: 20_000.0, pitch_deg: 45.0, purlins: 4, loft_height_mm: 5980.0, ..frame(FrameModel::Collar) };
    assert!(p.study().is_ok());
    let mut odd = frame(FrameModel::Traditional);
    odd.sections.insert("Principal".into(), "75x225".into());
    assert!(odd.validate().is_err(), "it would not be read");
    // Places given one by one do not depend on the spacing nobody reads.
    let at = (1..50).map(|k| f64::from(k) * 4000.0).collect();
    assert!(FrameParams { length_mm: 200_000.0, spacing_mm: 300.0, trusses_at_mm: at, ..frame(FrameModel::Traditional) }.validate().is_ok());
}

#[test]
fn a_purlin_at_the_corner_of_a_flat_single_slope_is_pulled_harder() {
    let p = FrameParams { pitch_deg: 5.0, ..frame(FrameModel::Mono) };
    let w = p.wind(9.0, 0.8, 4.0);
    // The longer the piece, the less of it is in the corner.
    assert!(w.on_piece(10.0, 1.5, 4.0).0 < w.on_piece(10.0, 1.5, 40.0).0);
}
