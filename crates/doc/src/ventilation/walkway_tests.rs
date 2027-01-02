use super::*;
use crate::ventilation::stairwork::StairShape;
use crate::{Common, Drawing, Space};
use cadcraft_geom::{Vec2, Vec3};

fn units() -> HvacUnits {
    HvacUnits::default()
}

fn walk(kind: WalkKind, pts: &[(f64, f64)]) -> WalkParams {
    WalkParams::new("PA1", kind, pts.iter().map(|(x, y)| Vec2::new(*x, *y)).collect(), units())
}

/// Straight, with corners of any angle, closed on itself nearly, and platforms.
fn some() -> Vec<WalkParams> {
    vec![
        walk(WalkKind::Crossover, &[(0.0, 0.0), (1200.0, 0.0)]),
        walk(WalkKind::Walkway, &[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (9000.0, 7000.0)]),
        walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0), (8000.0, 0.0), (8000.0, -3000.0)]),
        walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 2000.0), (2000.0, 2000.0), (2000.0, 3500.0), (0.0, 3500.0)]),
    ]
}

#[test]
fn every_support_floor_and_way_up_builds_with_its_pieces_between_the_ground_and_the_railing() {
    for base in some() {
        let edges = base.edges().1;
        for (support, _) in WalkSupport::ALL {
            for (access, _) in AccessKind::ALL {
                let mut p = WalkParams { support: WalkSupport::parse(support).unwrap(), brace: true, ..base.clone() };
                p.accesses = [&edges[0], &edges[edges.len() - 1]].map(|e| WalkAccess::new(AccessKind::parse(access).unwrap(), e)).to_vec();
                let what = format!("{:?} {support} {access}", p.kind);
                assert!(p.generate().is_ok(), "{what}");
                let m = p.metalwork();
                let points = m.bars.iter().flat_map(|b| [b.a, b.b]).chain(m.plates.iter().flat_map(|q| q.outline.iter().copied()));
                let high = p.height_mm + p.hang_mm.max(p.rail_height_mm) + 10.0;
                for q in points {
                    assert!(q.is_finite() && q.z > -1.0 && q.z < high, "{what}: {q:?}");
                }
                assert_eq!(WalkParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
            }
        }
    }
}

#[test]
fn a_stair_arrives_square_on_its_edge_and_the_railing_opens_for_it() {
    for p in some() {
        let (ring, names) = p.edges();
        assert!(cadcraft_geom::shoelace(&ring.iter().map(|q| q.xy()).collect::<Vec<_>>()) > 0.0, "anticlockwise");
        for (e, name) in names.iter().enumerate() {
            let q = WalkParams { accesses: vec![WalkAccess::new(AccessKind::Stair, name)], ..p.clone() };
            let b = q.build();
            let (from, to) = (ring[e].xy(), ring[(e + 1) % ring.len()].xy());
            let s = &b.stairs[0];
            let top = s.built.exit.rotate(s.angle) + s.at.xy();
            assert!(top.dist((from + to) * 0.5) < 1.0, "{name}: it arrives in the middle of its edge");
            // Its steps are all outside: on the right of the edge.
            let steps = s.built.steps.iter().flat_map(|r| &r.0).map(|v| v.rotate(s.angle) + s.at.xy());
            for v in steps {
                assert!((to - from).normalized().cross(v - from) < s.style.nosing_mm + 1.0, "{name}: {v:?}");
            }
            let climbed = s.at.z + s.sizes.riser_mm * s.sizes.risers as f64;
            assert!((climbed - ring[e].z).abs() < 1.0);
            let open = |w: &WalkParams| w.build().rails.iter().map(|r| r.handrail_m).sum::<f64>();
            assert!(open(&q) < open(&WalkParams { accesses: Vec::new(), ..p.clone() }), "{name}");
        }
    }
}

#[test]
fn a_walkway_climbs_or_steps_narrows_and_leaves_a_side_open() {
    let p = walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0), (6000.0, 0.0)]);
    let slope = WalkParams { rises_mm: vec![0.0, 200.0, 200.0], ..p.clone() }.build();
    let steps = WalkParams { rises_mm: vec![0.0, 0.0, 900.0], ..p.clone() }.build();
    let treads = |b: &WalkBuilt| b.frame.count(WorkRole::Tread);
    assert!(treads(&slope) == 0 && treads(&steps) > 2, "a gentle slope has no steps");
    assert!(slope.floor_m2 > p.build().floor_m2);
    let narrow = WalkParams { widths_mm: vec![1200.0, 600.0], ..p.clone() };
    assert!(narrow.warnings().len() > WalkParams { width_mm: 1200.0, ..p.clone() }.warnings().len());
    let side = WalkSide { edge: "left1".into(), on: false, fill: None, height_mm: None };
    let open = WalkParams { sides: vec![side.clone()], ..p.clone() };
    let long = |w: &WalkParams| w.build().rails.iter().map(|r| r.handrail_m).sum::<f64>();
    assert!((long(&p) - long(&open) - 4.0).abs() < 0.2, "{} {}", long(&p), long(&open));
    // Another fill on one side: the same length of railing, in two makes.
    let other = WalkParams { sides: vec![WalkSide { on: true, fill: Some(RailFill::Mesh), ..side }], ..p.clone() };
    assert!((long(&other) - long(&p)).abs() < 0.2);
    assert!(other.build().rails.len() > p.build().rails.len());
}

#[test]
fn the_panels_of_a_floor_that_turns_are_square_and_cover_it_all() {
    let p = some().remove(1);
    let b = p.build();
    let area = |o: &[Vec3]| cadcraft_geom::shoelace(&o.iter().map(|q| q.xy()).collect::<Vec<_>>());
    let laid: f64 = b.frame.plates.iter().filter(|q| q.role == WorkRole::Floor).map(|q| area(&q.outline)).sum();
    assert!((laid - area(&b.outline)).abs() < 1.0, "{laid} {}", area(&b.outline));
    // Along the first length, every joint but the corner's goes straight across.
    let first = b.joints.iter().filter(|(a, c)| a.x.max(c.x) < 5000.0);
    assert!(first.clone().count() > 2 && first.clone().all(|(a, c)| (a.x - c.x).abs() < 0.01));
}

#[test]
fn a_crossover_goes_clear_over_what_it_crosses() {
    let p = walk(WalkKind::Crossover, &[(0.0, 0.0), (1200.0, 0.0)]);
    let over = WalkParams { height_mm: p.height_over(700.0, 50.0), over_mm: Some(700.0), ..p.clone() };
    let touches = |w: &WalkParams| w.warnings().iter().any(|t| t.contains("touches"));
    assert!(over.under_mm() >= 750.0 && !touches(&over));
    assert!(touches(&WalkParams { over_mm: Some(over.height_mm), ..over.clone() }));
}

#[test]
fn a_hole_takes_its_area_off_a_platform() {
    let p = walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)]);
    let hole = [(1000.0, 1000.0), (2000.0, 1000.0), (2000.0, 2000.0), (1000.0, 2000.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
    let cut = WalkParams { holes: vec![hole], ..p.clone() };
    assert!((p.build().floor_m2 - cut.build().floor_m2 - 1.0).abs() < 1e-6);
    // No beam crosses it.
    for b in cut.build().frame.bars.iter().filter(|b| b.role == WorkRole::Beam) {
        let m = (b.a + b.b) * 0.5;
        assert!(!(m.x > 1001.0 && m.x < 1999.0 && m.y > 1001.0 && m.y < 1999.0), "{m:?}");
    }
}

#[test]
fn hostile_walkways_are_refused() {
    let good = walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0)]);
    let access = |f: &dyn Fn(&mut WalkAccess)| {
        let mut a = WalkAccess::new(AccessKind::Stair, "start");
        f(&mut a);
        WalkParams { accesses: vec![a], ..good.clone() }
    };
    let mut bad = vec![
        walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 3000.0), (4000.0, 0.0), (0.0, 3000.0)]),
        walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0)]),
        walk(WalkKind::Walkway, &[(0.0, 0.0), (0.0, 0.0)]),
        walk(WalkKind::Walkway, &[(0.0, 0.0), (1.0e9, 0.0)]),
        WalkParams { path: Vec::new(), ..good.clone() },
        WalkParams { beam: "gold".into(), ..good.clone() },
        WalkParams { leg: "60x60x90".into(), ..good.clone() },
        WalkParams { rises_mm: vec![-5000.0], ..good.clone() },
        WalkParams { supports_at_mm: vec![f64::NAN], ..good.clone() },
        access(&|a| a.at = 3.0),
        access(&|a| a.slope_deg = f64::NAN),
        access(&|a| a.stair.winders = 900),
    ];
    for v in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1.0e12] {
        bad.push(WalkParams { width_mm: v, ..good.clone() });
        bad.push(WalkParams { height_mm: v, ..good.clone() });
        bad.push(WalkParams { panel_mm: v, ..good.clone() });
        bad.push(WalkParams { joist_mm: v, ..good.clone() });
        bad.push(WalkParams { support_mm: v, ..good.clone() });
        bad.push(WalkParams { mesh_mm: (v, 30.0), ..good.clone() });
    }
    for p in bad {
        assert!(p.generate().is_err(), "{p:?}");
    }
    // An edge that is not there, or a foot over the floor, changes nothing.
    assert!(access(&|a| a.edge = "side99".into()).build().stairs.is_empty());
    assert!(access(&|a| a.foot_mm = 5000.0).build().stairs.is_empty());
}

#[test]
fn a_walkway_in_a_drawing_keeps_its_place_and_says_its_nearest_edge() {
    let mut d = Drawing::new_metric();
    let mut p = walk(WalkKind::Walkway, &[(5000.0, 1000.0), (9000.0, 1000.0)]);
    p.accesses.clear();
    let h = d.add_walkway(&Space::Model, Common::default(), p).unwrap();
    let (edge, at, _) = d.walkway_edge(h, Vec2::new(6000.0, 3000.0)).unwrap();
    assert_eq!(edge, "left1");
    assert!((at - 0.75).abs() < 0.01, "from its other end: {at}");
    assert_eq!(d.walkway_edge(h, Vec2::new(4000.0, 1000.0)).unwrap().0, "start");
}

#[test]
fn a_length_shorter_than_its_beam_is_wide_is_still_built() {
    for long in [10.0, 30.0, 49.0, 60.0] {
        assert!(walk(WalkKind::Walkway, &[(0.0, 0.0), (long, 0.0)]).generate().is_ok(), "{long}");
    }
}

#[test]
fn a_walkway_drawn_by_its_outline_has_that_floor_and_its_stair_at_an_end() {
    let ring = [(0.0, 0.0), (6000.0, 0.0), (6000.0, 900.0), (0.0, 900.0)];
    let p = walk(WalkKind::Walkway, &ring).outlined();
    let b = p.build();
    assert!((b.floor_m2 - 5.4).abs() < 1e-6, "{}", b.floor_m2);
    let s = &b.stairs[0];
    let top = s.built.exit.rotate(s.angle) + s.at.xy();
    assert!(top.dist(Vec2::new(6000.0, 450.0)) < 1.0 || top.dist(Vec2::new(0.0, 450.0)) < 1.0, "{top:?}");
    assert!(p.quantities().iter().all(|q| q.object == WalkKind::Walkway.label()));
    assert_eq!(WalkParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
}

#[test]
fn the_beams_and_the_legs_of_a_platform_that_slopes_follow_its_floor() {
    let ring = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 2000.0), (0.0, 2000.0)];
    let flat = walk(WalkKind::Platform, &ring);
    let p = WalkParams { rises_mm: vec![0.0, 500.0, 500.0, 0.0], accesses: Vec::new(), ..flat.clone() };
    let b = p.build();
    let gap = p.height_mm - p.under_mm();
    let floor = |at: Vec2| p.height_mm + at.x / 8.0;
    for x in b.frame.bars.iter().filter(|x| x.role == WorkRole::Beam).flat_map(|x| [x.a, x.b]) {
        assert!(x.z < floor(x.xy()) && x.z > floor(x.xy()) - gap, "{x:?}");
    }
    for x in b.frame.bars.iter().filter(|x| x.role == WorkRole::Leg) {
        let top = if x.a.z > x.b.z { x.a } else { x.b };
        assert!((floor(top.xy()) - gap - top.z).abs() < 1e-6, "{top:?}");
    }
    assert!(b.floor_m2 > flat.build().floor_m2);
    // One that is twisted keeps its beams between its lowest corner and its highest one.
    let twisted = WalkParams { rises_mm: vec![0.0, 500.0, 0.0, 0.0], ..p }.build();
    assert!(twisted.frame.bars.iter().all(|x| x.a.z < flat.height_mm + 500.0 + 2000.0 && x.a.z.is_finite()));
}

#[test]
fn a_platform_hangs_as_high_over_its_floor_as_a_walkway() {
    let top = |p: WalkParams| {
        let p = WalkParams { support: WalkSupport::Hangers, ..p };
        (p.build().feet.iter().map(|f| f.z).fold(0.0, f64::max), p.height_mm + p.hang_mm)
    };
    for p in [
        walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0)]),
        walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 2000.0), (0.0, 2000.0)]),
    ] {
        let (hung, asked) = top(p);
        assert!((hung - asked).abs() < 1e-6, "{hung} {asked}");
    }
}

#[test]
fn supports_that_cannot_hold_the_floor_are_refused() {
    let line = walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0)]);
    let ring = walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 2000.0), (0.0, 2000.0)]);
    let on = |p: &WalkParams, support| WalkParams { support, ..p.clone() };
    assert!(on(&line, WalkSupport::Brackets).check_held().is_ok());
    assert!(on(&ring, WalkSupport::Brackets).check_held().is_err());
    let low = WalkParams { height_mm: 60.0, ..line };
    assert!(on(&low, WalkSupport::Legs).check_held().is_err());
    assert!(on(&low, WalkSupport::Ends).check_held().is_ok());
    // An old drawing that has one still opens, without feet under the ground.
    assert!(on(&low, WalkSupport::Pads).build().frame.plates.iter().all(|p| p.thick_mm > 0.0));
}

#[test]
fn the_takeoff_of_a_walkway_says_the_railing_the_ladder_and_the_ramp_it_has() {
    let mut p = walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0)]);
    p.floor = WalkFloorKind::Wood;
    p.rises_mm = vec![0.0, 200.0];
    p.accesses =
        vec![WalkAccess::new(AccessKind::Ladder, "end"), WalkAccess::new(AccessKind::Ladder, "side99"), WalkAccess::new(AccessKind::Ramp, "start")];
    p.sides = vec![WalkSide { edge: "left1".into(), on: true, fill: Some(RailFill::Glass), height_mm: Some(1500.0) }];
    let q = p.quantities();
    let of = |item: &str| q.iter().filter(|l| l.item == item).collect::<Vec<_>>();
    assert!(of("Railing").iter().any(|l| l.detail.contains("1500") && l.detail.contains(RailFill::Glass.label())), "{q:?}");
    assert!(of("Railing").len() > 1);
    let ladders = of("Ladder");
    assert_eq!(ladders.iter().filter_map(|l| l.count).sum::<usize>(), 1);
    assert!(ladders[0].detail.contains(&format!("{:.2} m", (p.height_mm + 200.0) / 1000.0)), "{ladders:?}");
    let b = p.build();
    assert!(b.frame.plates.iter().filter(|x| x.role == WorkRole::Floor).all(|x| x.finish == WorkFinish::Wood));
    assert!(b.frame.bars.iter().filter(|x| x.role == WorkRole::Beam).all(|x| x.section == b.frame.bars[0].section));
}

#[test]
fn a_spiral_up_one_step_arrives_on_the_floor() {
    let mut p = walk(WalkKind::Platform, &[(0.0, 0.0), (4000.0, 0.0), (4000.0, 2000.0), (0.0, 2000.0)]);
    p.accesses[0].stair.shape = StairShape::Spiral;
    p.accesses[0].foot_mm = p.height_mm - 100.0;
    let b = p.build();
    let s = &b.stairs[0].built;
    let top = s.left.iter().chain(&s.right).map(|q| q.z).fold(0.0, f64::max);
    assert!((top - 100.0).abs() < 1e-6, "{top}");
}

#[test]
fn a_gate_across_a_corner_closes_the_whole_opening() {
    let path = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0)].map(|(x, y)| Vec2::new(x, y).to3(0.0));
    let open = |at_mm: f64| RailOpening { at_mm, width_mm: 400.0, kind: GateKind::Gate, flip: false };
    let p = walk(WalkKind::Walkway, &[(0.0, 0.0), (4000.0, 0.0)]);
    let gate = |at| {
        let sizes = RailSizes { height_mm: 1100.0, post_spacing_mm: 1000.0, post_mm: 40.0, rail_mm: 40.0 };
        let w = rail_work(&path, sizes, &p.rail, &[open(at)]).unwrap();
        (w.gates[0].hinge, w.gates[0].shut)
    };
    let (a, b) = gate(800.0);
    assert!(a.dist(Vec2::new(800.0, 0.0)) < 1.0 && b.dist(Vec2::new(1000.0, 200.0)) < 1.0, "{a:?} {b:?}");
    let (a, b) = gate(300.0);
    assert!((a.dist(b) - 400.0).abs() < 1e-6);
}
