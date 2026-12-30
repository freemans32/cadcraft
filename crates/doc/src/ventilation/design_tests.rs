use cadcraft_geom::Vec2;

use super::*;
use crate::{Common, Drawing, EntityKind, Space};

fn units() -> HvacUnits {
    HvacUnits { mm_per_unit: 1.0 }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<Vec2> {
    vec![Vec2::new(x, y), Vec2::new(x + w, y), Vec2::new(x + w, y + h), Vec2::new(x, y + h)]
}

fn lines(pieces: &[HvacPiece]) -> usize {
    pieces.iter().filter(|p| matches!(p.kind, EntityKind::Line(_))).count()
}

#[test]
fn a_ceiling_grid_has_its_lines_inside_the_room_and_counts_its_tiles() {
    // A room of 3000 x 2400 mm: 5 x 4 tiles of 600 x 600, whole; 4 lines one way and 3 the other inside it.
    let p = CeilingParams::new("FP1", rect(1000.0, 500.0, 3000.0, 2400.0), units());
    let pieces = p.generate().unwrap();
    assert_eq!(lines(&pieces), 4 + 3);
    assert_eq!(p.tiles(), TileCount { whole: 20, cut: 0, area_m2: 7.2 });
    assert!(pieces.iter().any(|x| matches!(&x.kind, EntityKind::Text(t) if t.value == "FP1 600x600 +2.60 m")));
    // A room that is not a multiple of the tile: the tiles at the edge are cut.
    let q = CeilingParams::new("FP2", rect(0.0, 0.0, 3100.0, 2500.0), units());
    let t = q.tiles();
    assert_eq!((t.whole, t.cut), (5 * 4, 6 * 5 - 5 * 4), "{t:?}");
    // A long tile and a turned grid.
    let long = CeilingParams { tile_x_mm: 1200.0, tile_y_mm: 600.0, ..p.clone() };
    assert_eq!((long.tiles().whole, long.tiles().cut), (8, 4), "2.5 tiles of 1200 across: two whole, a half one cut");
    let turned = CeilingParams { angle_deg: 45.0, ..p.clone() };
    assert!(lines(&turned.generate().unwrap()) > 0);
    // The grid of an L-shaped room does not cross the notch.
    let l = CeilingParams::new(
        "FP3",
        vec![
            Vec2::ZERO,
            Vec2::new(3000.0, 0.0),
            Vec2::new(3000.0, 1200.0),
            Vec2::new(1200.0, 1200.0),
            Vec2::new(1200.0, 2400.0),
            Vec2::new(0.0, 2400.0),
        ],
        units(),
    );
    assert_eq!(l.tiles().whole, 10 + 4, "{:?}", l.tiles());
}

#[test]
fn a_ceiling_finds_the_centre_of_the_tile_under_a_point_and_refuses_what_it_cannot_draw() {
    let mut d = Drawing::new_metric();
    let p = CeilingParams::new("FP1", rect(1000.0, 500.0, 3000.0, 2400.0), units());
    let h = d.add_ceiling(&Space::Model, Common::default(), p).unwrap();
    assert_eq!(ceiling_of(d.entity(h).unwrap()).map(|c| c.tile_x_mm), Some(600.0));
    // Tiles start at the room's lower left corner (1000, 500): the one under (1100, 600) is centred on (1300, 800).
    assert_eq!(d.ceiling_tile_centre(&Space::Model, Vec2::new(1100.0, 600.0)), Some(Vec2::new(1300.0, 800.0)));
    assert_eq!(d.ceiling_tile_centre(&Space::Model, Vec2::new(3900.0, 2800.0)), Some(Vec2::new(3700.0, 2600.0)));
    assert_eq!(d.ceiling_tile_centre(&Space::Model, Vec2::new(500.0, 600.0)), None, "outside the room");
    assert_eq!(d.ceiling_tile_centre(&Space::Model, Vec2::new(f64::NAN, 0.0)), None);
    let ok = CeilingParams::new("S", rect(0.0, 0.0, 3000.0, 2400.0), units());
    for bad in [
        CeilingParams { tile_x_mm: 10.0, ..ok.clone() },
        CeilingParams { tile_y_mm: f64::NAN, ..ok.clone() },
        CeilingParams { angle_deg: f64::INFINITY, ..ok.clone() },
        CeilingParams { outline: vec![Vec2::ZERO, Vec2::new(1.0, 0.0)], ..ok.clone() },
        CeilingParams { outline: vec![Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)], ..ok.clone() },
        CeilingParams { outline: rect(0.0, 0.0, 1.0e9, 1.0e9), ..ok.clone() },
        CeilingParams { name: String::new(), ..ok.clone() },
    ] {
        assert!(bad.validate().is_err() && bad.generate().is_err(), "{bad:?}");
    }
    assert_eq!(CeilingParams::from_xdata(&ok.to_xdata().unwrap()), Some(ok));
}

#[test]
fn a_stair_has_the_risers_a_storey_needs_and_says_whether_it_is_comfortable() {
    // 3 m at 180 mm at most: 17 risers of 176.5 mm, 16 treads of 280 mm in plan; 2 x 176.5 + 280 = 633 mm, within Blondel's 600 to 650.
    let p = StairParams::new("E1", units());
    assert_eq!((p.risers(), p.run_mm()), (17, 16.0 * 280.0));
    assert!((p.riser_mm() - 3000.0 / 17.0).abs() < 1e-9 && p.comfortable());
    assert_eq!(p.label_text(), "E1 17 x 176 / 280 mm");
    let pieces = p.generate().unwrap();
    // 15 lines between the treads, the walking line and the two strokes of the arrow.
    assert_eq!(lines(&pieces), 15 + 1 + 2);
    let EntityKind::LwPolyline(o) = &pieces[0].kind else { panic!("the outline") };
    let (w, h) = (o.vertices.iter().map(|v| v.p.x).fold(0.0, f64::max), o.vertices.iter().map(|v| v.p.y).fold(f64::MIN, f64::max) * 2.0);
    assert_eq!((w, h), (4480.0, 1000.0));
    assert!(pieces.iter().any(|x| matches!(&x.kind, EntityKind::Text(t) if t.value == "UP")));
    assert!(StairParams { up: false, ..p.clone() }.generate().unwrap().iter().any(|x| matches!(&x.kind, EntityKind::Text(t) if t.value == "DN")));
    // Shallow treads of 200 mm are not comfortable; a single riser has no tread at all.
    assert!(!StairParams { going_mm: 200.0, ..p.clone() }.comfortable());
    let one = StairParams { rise_mm: 150.0, ..p.clone() };
    assert_eq!((one.risers(), one.run_mm()), (1, 0.0));
    for bad in [
        StairParams { width_mm: 10.0, ..p.clone() },
        StairParams { going_mm: f64::NAN, ..p.clone() },
        StairParams { rise_mm: 1.0e9, ..p.clone() },
        StairParams { riser_max_mm: 0.0, ..p.clone() },
        StairParams { elevation_mm: f64::INFINITY, ..p.clone() },
    ] {
        assert!(bad.validate().is_err(), "{bad:?}");
    }
    // The highest a stair can be is 200 risers.
    assert!(StairParams { rise_mm: 20_000.0, riser_max_mm: 100.0, ..p.clone() }.validate().is_ok());
    assert_eq!(StairParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
}

#[test]
fn a_railing_up_a_stair_rises_evenly_from_its_first_point_to_its_last() {
    let path = vec![Vec2::ZERO, Vec2::new(3000.0, 0.0), Vec2::new(3000.0, 1000.0)];
    let level = RailParams { elevation_mm: 200.0, ..RailParams::new("G1", path, units()) };
    assert!(level.path_feet().iter().chain(&level.post_feet()).all(|(_, z)| *z == level.elevation_mm));
    assert_eq!(level.handrail_mm(), level.length_mm());
    let p = RailParams { rise_mm: 2000.0, ..level.clone() };
    let (path, posts) = (p.path_feet(), p.post_feet());
    // Three quarters of the way at the corner; the posts go up with the path, end to end.
    assert!((path[1].1 - (p.elevation_mm + p.rise_mm * 0.75)).abs() < 1e-6, "{path:?}");
    for feet in [&path, &posts] {
        assert_eq!((feet[0].1, feet[feet.len() - 1].1), (p.elevation_mm, p.elevation_mm + p.rise_mm));
        assert!(feet.windows(2).all(|w| w[1].1 > w[0].1), "{feet:?}");
    }
    assert!(p.handrail_mm() > level.handrail_mm());
}

#[test]
fn a_railing_has_a_post_at_each_end_and_evenly_between() {
    let path = vec![Vec2::ZERO, Vec2::new(3000.0, 0.0), Vec2::new(3000.0, 1200.0)];
    // As the drawings made before there was a choice have them.
    let p = RailParams { style: crate::RailStyle::default(), ..RailParams::new("G1", path, units()) };
    // 4200 mm with posts at most 1200 mm apart: 4 gaps of 1050 mm, 5 posts, the first and the last at the ends.
    let posts = p.posts();
    assert_eq!(posts.len(), 5);
    assert_eq!((posts[0], posts[4]), (Vec2::ZERO, Vec2::new(3000.0, 1200.0)));
    assert!((posts[1].x - 1050.0).abs() < 1e-9 && (posts[3] - Vec2::new(3000.0, 150.0)).len() < 1e-9, "{posts:?}");
    let pieces = p.generate().unwrap();
    assert_eq!(pieces.iter().filter(|x| matches!(x.kind, EntityKind::LwPolyline(_))).count(), 1 + 5, "the rail and a square for each post");
    assert_eq!(p.label_text(), "G1 h=1.00 m");
    assert_eq!(p.length_mm(), 4200.0);
    let ok = p.clone();
    for bad in [
        RailParams { path: vec![Vec2::ZERO], ..ok.clone() },
        RailParams { path: vec![Vec2::ZERO, Vec2::ZERO], ..ok.clone() },
        RailParams { path: vec![Vec2::ZERO, Vec2::new(f64::NAN, 0.0)], ..ok.clone() },
        RailParams { height_mm: 10.0, ..ok.clone() },
        RailParams { post_spacing_mm: 1.0, ..ok.clone() },
        RailParams { rail_mm: f64::NAN, ..ok.clone() },
        RailParams { rise_mm: f64::NAN, ..ok.clone() },
        RailParams { path: vec![Vec2::ZERO, Vec2::new(1.0e8, 0.0)], post_spacing_mm: 200.0, ..ok.clone() },
    ] {
        assert!(bad.validate().is_err() && bad.generate().is_err(), "{bad:?}");
    }
    let mut d = Drawing::new_metric();
    let h = d
        .add_rail(&Space::Model, Common::default(), RailParams::new("G2", vec![Vec2::new(500.0, 500.0), Vec2::new(2500.0, 500.0)], units()))
        .unwrap();
    assert_eq!(rail_of(d.entity(h).unwrap()).map(|r| r.path), Some(vec![Vec2::ZERO, Vec2::new(2000.0, 0.0)]), "from the first point");
    assert_eq!(d.entity(h).unwrap().common.layer, RAIL_LAYER);
}

#[test]
fn a_railing_has_what_its_style_says_and_stops_at_its_openings() {
    use crate::{GateKind, RailFill, RailMount, RailOpening, RailStyle, WorkRole};
    let square = vec![Vec2::ZERO, Vec2::new(4000.0, 0.0), Vec2::new(4000.0, 3000.0), Vec2::new(0.0, 3000.0), Vec2::ZERO];
    let plain = RailParams::new("G1", square, units());
    let built = |p: &RailParams| p.build().unwrap();
    let posts = built(&plain).posts;
    for corner in &plain.path[..4] {
        assert_eq!(posts.iter().filter(|p| p.xy().dist(*corner) < 1.0).count(), 1, "one post at the corner {corner:?}");
    }
    // What fills it: bars, or a panel between two posts.
    for (id, _) in RailFill::ALL {
        let fill = RailFill::parse(id).unwrap();
        let p = RailParams { style: RailStyle { fill, ..plain.style.clone() }, ..plain.clone() };
        let filled = built(&p).work.count(WorkRole::Infill);
        assert_eq!(filled == 0, matches!(fill, RailFill::Rails | RailFill::Open), "{id}: {filled}");
        assert_eq!(RailParams::from_xdata(&p.to_xdata().unwrap()).as_ref(), Some(&p));
    }
    // An opening takes its width off the railing and has a post on each side; one past the end changes nothing.
    let opening = |at_mm: f64| RailOpening { at_mm, width_mm: 900.0, kind: GateKind::Gate, flip: false };
    let gate = RailParams { openings: vec![opening(1000.0)], ..plain.clone() };
    assert!((plain.handrail_mm() - gate.handrail_mm() - 900.0).abs() < 1.0);
    let w = built(&gate);
    assert!(w.gates.len() == 1 && w.work.count(WorkRole::Gate) > 0);
    for x in [1000.0, 1900.0] {
        assert!(w.posts.iter().any(|p| p.xy().dist(Vec2::new(x, 0.0)) < 1.0), "a post at {x}");
    }
    assert!(!w.posts.iter().any(|p| p.y < 1.0 && p.x > 1001.0 && p.x < 1899.0), "nothing in the way");
    assert_eq!(built(&RailParams { openings: vec![opening(1.0e6)], ..plain.clone() }).gates.len(), 0);
    // On the edge of the floor it goes down along it, outside its path; leaning, its top is further in than its feet.
    let side = built(&RailParams { style: RailStyle { mount: RailMount::Side, ..plain.style.clone() }, ..plain.clone() });
    assert!(side.work.bars.iter().filter(|b| b.role == WorkRole::Post).all(|b| b.a.z < 0.0));
    assert!(side.posts.iter().all(|p| p.x < 0.0 || p.x > 4000.0 || p.y < 0.0 || p.y > 3000.0));
    let lean = built(&RailParams { style: RailStyle { lean_deg: 15.0, ..plain.style.clone() }, ..plain.clone() });
    let middle = Vec2::new(2000.0, 1500.0);
    assert!(lean.work.bars.iter().filter(|b| b.role == WorkRole::Post).all(|b| b.b.xy().dist(middle) < b.a.xy().dist(middle)));
    // What cannot be.
    for style in [
        RailStyle { mid_rails: 99, ..plain.style.clone() },
        RailStyle { gap_mm: f64::NAN, ..plain.style.clone() },
        RailStyle { gap_mm: 0.0, ..plain.style.clone() },
        RailStyle { toe_mm: 900.0, ..plain.style.clone() },
        RailStyle { lean_deg: 90.0, ..plain.style.clone() },
        RailStyle { low_rail_mm: 5000.0, ..plain.style.clone() },
    ] {
        assert!(RailParams { style, ..plain.clone() }.generate().is_err());
    }
    assert!(RailParams { openings: vec![RailOpening { width_mm: f64::INFINITY, ..opening(0.0) }], ..plain }.generate().is_err());
}

#[test]
fn a_stair_of_any_shape_climbs_one_riser_at_a_time_up_to_the_floor_above() {
    use crate::{StairBuild, StairShape, StairStyle};
    for (id, _) in StairShape::ALL {
        for (winders, right, landing_mm) in [(0, false, 0.0), (3, true, 0.0), (4, false, 1500.0), (2, true, 0.0)] {
            for build in [StairBuild::Slab, StairBuild::Sides, StairBuild::Centre] {
                let shape = StairShape::parse(id).unwrap();
                let style = StairStyle { shape, winders, right, landing_mm, build, rail_left: true, rail_right: true, ..StairStyle::default() };
                let p = StairParams { style, ..StairParams::new("E1", units()) };
                let w = p.build();
                let what = format!("{id} {winders} {right} {build:?}");
                assert_eq!(w.treads + w.landings, w.steps.len());
                let mut z = 0.0;
                for (ring, at) in &w.steps {
                    assert!((at - z - p.riser_mm()).abs() < 0.01 || ((at - z).abs() < 0.01 && w.landings > 0), "{what}: from {z} to {at}");
                    assert!(cadcraft_geom::shoelace(ring) > 1000.0, "{what}: a step has room for a foot");
                    z = *at;
                }
                assert!((z + p.riser_mm() - p.rise_mm).abs() < 0.01, "{what}: the last riser is the floor above");
                let ends = |l: &[cadcraft_geom::Vec3]| (l[l.len() - 1].z - p.rise_mm).abs() < 0.01;
                assert!(w.left.is_empty() || ends(&w.left), "{what}");
                assert!(w.right.is_empty() || ends(&w.right), "{what}");
                assert!(!w.rails.is_empty() && p.generate().is_ok(), "{what}");
                assert_eq!(StairParams::from_xdata(&p.to_xdata().unwrap()), Some(p));
            }
        }
    }
    // It turns the way it is told, and a turn takes it out of its first line.
    let turn =
        |shape, right| StairParams { style: StairStyle { shape, right, ..StairStyle::default() }, ..StairParams::new("E1", units()) }.build().exit;
    assert!(turn(StairShape::Quarter, false).y > 0.0 && turn(StairShape::Quarter, true).y < 0.0 && turn(StairShape::Straight, true).y == 0.0);
    assert!(turn(StairShape::Half, false).x < turn(StairShape::Quarter, false).x, "it comes back");
    // Too low for its corners, or sizes that are none.
    let low = StairParams {
        rise_mm: 300.0,
        style: StairStyle { shape: StairShape::TwoQuarters, winders: 4, ..StairStyle::default() },
        ..StairParams::new("E1", units())
    };
    assert!(low.generate().is_err());
    for style in [
        StairStyle { winders: 1000, ..StairStyle::default() },
        StairStyle { well_mm: f64::NAN, ..StairStyle::default() },
        StairStyle { spiral_deg: 1.0e9, ..StairStyle::default() },
        StairStyle { landing_mm: -1.0, ..StairStyle::default() },
        StairStyle { flights: vec![u32::MAX; 40], ..StairStyle::default() },
    ] {
        assert!(StairParams { style, ..StairParams::new("E1", units()) }.generate().is_err());
    }
    let odd = StairStyle { shape: StairShape::TwoQuarters, flights: vec![u32::MAX, 0], ..StairStyle::default() };
    assert_eq!(StairParams { style: odd, ..StairParams::new("E1", units()) }.build().steps.len() + 1, StairParams::new("E1", units()).risers());
}
