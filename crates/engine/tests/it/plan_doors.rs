//! The doors of a plan drawn as lines go where they are drawn, on the side and with the hinge drawn; the short walls that hold them are found.

use cadcraft_doc::{Drawing, EntityKind, OpeningKind, OpeningParams, OpeningStyle, opening_of, wall_of};
use cadcraft_engine::Session;
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

struct Plan(Session);

impl Plan {
    fn new() -> Plan {
        let mut s = Session::new();
        *s.doc_mut().unwrap() = Drawing::new_metric();
        Plan(s)
    }

    fn on(&mut self, layer: &str, command: &str, params: Value) {
        self.0.execute("layer", &json!({ "name": layer })).ok();
        self.0.execute("setvar", &json!({ "name": "CLAYER", "value": layer })).unwrap();
        self.0.execute(command, &params).unwrap();
    }

    fn rect(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        self.on(layer, "rectang", json!({ "p1": [a.0, a.1], "p2": [b.0, b.1] }));
    }

    fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        self.on(layer, "line", json!({ "points": [[a.0, a.1], [b.0, b.1]] }));
    }

    /// A drawing in metres: what is drawn next is a thousandth as large.
    fn in_metres() -> Plan {
        let mut p = Plan::new();
        p.0.execute("setvar", &json!({ "name": "INSUNITS", "value": 6 })).unwrap();
        p
    }

    fn arc(&mut self, hinge: (f64, f64), radius: f64, start: f64) {
        self.on("PORTES", "arc", json!({ "center": [hinge.0, hinge.1], "radius": radius, "start": start, "end": start + 90.0 }));
    }

    /// Converts as the window does by default.
    fn convert(&mut self) -> Value {
        self.0.execute("planconvert", &json!({ "apply": true, "rooms": false, "wallStack": true })).unwrap()
    }

    /// The openings with where they are, and the point 300 mm into the side their leaves swing to.
    fn openings(&self) -> Vec<(OpeningParams, Vec2, Vec2)> {
        let of = |e: &cadcraft_doc::Entity| {
            let EntityKind::Insert(i) = &e.kind else { return None };
            let o = opening_of(e)?;
            let left = Vec2::from_angle(i.rotation + std::f64::consts::FRAC_PI_2);
            let at = i.insert.xy();
            Some((o.clone(), at, at + left * if o.flip_side { -300.0 } else { 300.0 }))
        };
        self.0.doc().unwrap().model.iter().filter_map(|e| of(e)).collect()
    }

    /// The walls: their middle line and thickness.
    fn walls(&self) -> Vec<(Vec2, Vec2, f64)> {
        let of = |e: &cadcraft_doc::Entity| {
            let EntityKind::Insert(i) = &e.kind else { return None };
            let w = wall_of(e)?;
            let line = w.centreline();
            Some((*line.first()? + i.insert.xy(), *line.last()? + i.insert.xy(), w.style.thickness()))
        };
        self.0.doc().unwrap().model.iter().filter_map(|e| of(e)).collect()
    }
}

/// An open door lies against the partition beside it, nearer to it than to its own gap: it is in the gap all the same.
#[test]
fn a_door_drawn_open_against_a_partition_is_in_its_own_gap_hung_as_drawn() {
    let mut p = Plan::new();
    // A partition along y = 0 with a gap from 3000 to 3900, and one going up at each side of the gap.
    p.rect("MURS", (0.0, 0.0), (3000.0, 100.0));
    p.rect("MURS", (3900.0, 0.0), (8000.0, 100.0));
    p.rect("MURS", (2850.0, 100.0), (2950.0, 3000.0));
    p.rect("MURS", (3950.0, 100.0), (4050.0, 3000.0));
    // Hinged on the right, open upwards.
    p.arc((3870.0, 100.0), 830.0, 90.0);
    let r = p.convert();
    let doors = p.openings();
    assert_eq!(doors.len(), 1, "{}", r["done"]);
    let (o, at, side) = &doors[0];
    assert!(at.x > 3300.0 && at.x < 3600.0 && at.y.abs() < 110.0, "in the gap: {at:?}");
    assert!(side.y > 100.0, "it opens upwards, as drawn");
    assert!(o.width_mm > 700.0 && o.width_mm <= 900.0, "as wide as drawn: {}", o.width_mm);
    let hinge_after = (*side - *at).cross(Vec2::new(1.0, 0.0)) * if o.flip_side { -1.0 } else { 1.0 } < 0.0;
    assert_eq!(o.flip_hand, hinge_after, "hinged on the right");
}

#[test]
fn two_leaves_face_to_face_on_a_door_layer_are_one_double_door_opening_inwards() {
    let mut p = Plan::new();
    p.rect("MURS", (0.0, 0.0), (3000.0, 200.0));
    p.rect("MURS", (4400.0, 0.0), (8000.0, 200.0));
    p.rect("MURS", (0.0, 200.0), (200.0, 4000.0));
    p.arc((3050.0, 200.0), 650.0, 0.0);
    p.arc((4350.0, 200.0), 650.0, 90.0);
    let r = p.convert();
    let doors = p.openings();
    assert_eq!(doors.iter().map(|d| d.0.kind).collect::<Vec<_>>(), [OpeningKind::DoubleDoor], "{}", r["done"]);
    assert!(doors[0].2.y > 200.0, "it opens to the side its arcs are drawn on");
}

#[test]
fn two_leaves_sliding_past_each_other_in_a_gap_are_a_sliding_door_as_wide_as_the_gap() {
    let mut p = Plan::new();
    p.rect("MURS", (0.0, 0.0), (3000.0, 300.0));
    p.rect("MURS", (5400.0, 0.0), (9000.0, 300.0));
    p.rect("PORTES", (3000.0, 90.0), (3050.0, 210.0));
    p.rect("PORTES", (5350.0, 90.0), (5400.0, 210.0));
    p.rect("PORTES", (3050.0, 110.0), (4200.0, 150.0));
    p.rect("PORTES", (3625.0, 150.0), (4775.0, 190.0));
    let r = p.convert();
    let doors = p.openings();
    assert_eq!(doors.len(), 1, "{}", r["done"]);
    let o = &doors[0].0;
    assert_eq!((o.kind, o.style), (OpeningKind::Door, OpeningStyle::Sliding));
    assert!(o.width_mm > 2300.0 && o.sill_mm == 0.0, "{o:?}");
}

/// A façade of 350 in five lines (render, block, wool, board), then a short partition flush with its inner face: a partition, not a piece of façade.
#[test]
fn a_short_partition_flush_with_a_facade_stays_a_partition() {
    for (from, long) in [(4050.0, 1150.0), (4000.0, 560.0)] {
        let mut p = Plan::new();
        for y in [0.0, 20.0, 220.0, 335.0, 350.0] {
            p.line("MURS", (0.0, y), (4000.0, y));
        }
        for y in [270.0, 350.0] {
            p.line("MURS", (from, y), (from + long, y));
        }
        // A door at the free end of the partition.
        p.arc((from + long, 350.0), 830.0, 0.0);
        let walls = {
            p.convert();
            p.walls()
        };
        let thin: Vec<_> = walls.iter().filter(|w| w.2 < 150.0).collect();
        assert!(thin.iter().any(|(a, b, _)| a.dist(*b) >= long - 60.0 && (a.y - 310.0).abs() < 20.0), "{long}: {walls:?}");
    }
}

#[test]
fn a_partition_drawn_layer_by_layer_twice_over_is_one_wall() {
    let mut p = Plan::new();
    // Each board and the studs are an outline of their own: the lines between them are there twice.
    for (lo, hi) in [(0.0, 15.0), (15.0, 55.0), (55.0, 70.0)] {
        p.rect("MURS", (0.0, lo), (3000.0, hi));
    }
    p.0.execute("wallconvert", &json!({ "layers": ["MURS"], "stack": true, "apply": true })).unwrap();
    let walls = p.walls();
    assert_eq!(walls.len(), 1, "{walls:?}");
}

/// A window near the corner of a building, framed by two ends of wall shorter than the wall is thick.
#[test]
fn a_window_between_two_short_ends_of_wall_near_a_corner_is_made() {
    let mut p = Plan::new();
    // The corner at 0,0: the wall going up, then the façade with a window from 340 to 980, and a partition that parts its inner face at 1160.
    p.line("MURS", (0.0, 0.0), (0.0, 5000.0));
    p.line("MURS", (200.0, 200.0), (200.0, 5000.0));
    p.line("MURS", (0.0, 0.0), (340.0, 0.0));
    p.line("MURS", (200.0, 200.0), (340.0, 200.0));
    p.line("MURS", (980.0, 0.0), (6000.0, 0.0));
    p.line("MURS", (980.0, 200.0), (1160.0, 200.0));
    p.line("MURS", (1230.0, 200.0), (6000.0, 200.0));
    p.rect("MURS", (1160.0, 200.0), (1230.0, 2000.0));
    for y in [60.0, 100.0, 140.0] {
        p.line("FENETRES", (340.0, y), (980.0, y));
    }
    let r = p.convert();
    let windows = p.openings();
    assert_eq!(windows.len(), 1, "{}", r["done"]);
    let (o, at, _) = &windows[0];
    assert_eq!(o.kind, OpeningKind::Window);
    assert!((at.x - 660.0).abs() < 60.0 && (at.y - 100.0).abs() < 20.0, "in the façade, where it is drawn: {at:?}");
}

/// The sill drawn outside says where the outside is, the leaf drawn askew how the window opens.
#[test]
fn a_window_is_hung_as_its_sill_and_its_open_leaf_are_drawn() {
    for up in [false, true] {
        let mut p = Plan::new();
        p.rect("MURS", (0.0, 0.0), (3000.0, 200.0));
        p.rect("MURS", (3600.0, 0.0), (8000.0, 200.0));
        // Seen with the inside above the wall, or below it.
        let y = |v: f64| if up { v } else { 200.0 - v };
        for (x0, x1) in [(3000.0, 3050.0), (3550.0, 3600.0)] {
            p.rect("FENETRES", (x0, y(50.0)), (x1, y(150.0)));
        }
        p.line("FENETRES", (3000.0, y(200.0)), (3600.0, y(200.0)));
        p.on("FENETRES", "pline", json!({ "points": [[2950, y(0.0)], [2950, y(-60.0)], [3650, y(-60.0)], [3650, y(0.0)]] }));
        p.rect("FENETRES", (3500.0, y(125.0)), (3550.0, y(625.0)));
        let r = p.convert();
        let windows = p.openings();
        assert_eq!(windows.len(), 1, "{}", r["done"]);
        let (o, at, side) = &windows[0];
        assert_eq!(side.y > at.y, up, "it opens to the side of its leaf, away from its sill");
        assert!(o.open_deg.is_some_and(|d| (80.0..=100.0).contains(&d)) && (o.sill_out_mm - 60.0).abs() < 5.0, "{o:?}");
    }
}

/// A sliding door drawn half open in a façade does not let the outside in: every wall keeps its render outside.
#[test]
fn a_sliding_door_drawn_half_open_does_not_turn_the_walls_inside_out() {
    let mut p = Plan::new();
    // Lines at the faces and at 20 and 220 from the outside; the bottom wall has a gap from 3000 to 5400.
    for inset in [0.0, 20.0, 220.0, 340.0] {
        let (lo, x, y) = (inset, 9000.0 - inset, 7000.0 - inset);
        for (a, b) in [((lo, lo), (3000.0, lo)), ((5400.0, lo), (x, lo)), ((x, y), (x, lo)), ((x, y), (lo, y)), ((lo, lo), (lo, y))] {
            p.line("MURS", a, b);
        }
    }
    p.rect("PORTES", (3050.0, 130.0), (4200.0, 170.0));
    p.rect("PORTES", (3500.0, 170.0), (4650.0, 210.0));
    p.convert();
    let d = p.0.doc().unwrap();
    let centre = Vec2::new(4500.0, 3500.0);
    let mut seen = 0;
    for e in d.model.iter() {
        let (EntityKind::Insert(i), Some(w)) = (&e.kind, wall_of(e)) else { continue };
        let (a, b) = (i.insert.xy() + w.path[0], i.insert.xy() + w.path[w.path.len() - 1]);
        let left = Vec2::new(-(b - a).y, (b - a).x);
        assert!(left.dot((a + b) * 0.5 - centre) > 0.0, "the exterior face of {a:?} {b:?} is outside");
        seen += 1;
    }
    assert!(seen >= 5, "{seen}");
}

/// A door drawn ajar keeps its angle, by its arc, by its leaf when its arc is a whole quarter, or by its leaf alone. One drawn square to the wall says
/// no angle: in 3D it is shut, as every door of a plan.
#[test]
fn a_door_drawn_ajar_is_as_open_as_drawn_and_a_square_one_says_nothing() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum By {
        Arc,
        LeafUnderAQuarter,
        LeafAlone,
    }
    for by in [By::Arc, By::LeafUnderAQuarter, By::LeafAlone] {
        for deg in [30.0_f64, 60.0, 90.0, 120.0] {
            if by == By::LeafUnderAQuarter && deg > 90.0 {
                continue;
            }
            // Opening up or down, hinged at the left or the right jamb, in millimetres or in metres.
            for (up, left, metres) in [(true, true, false), (true, false, false), (false, true, true), (false, false, false), (true, false, true)] {
                let mut p = if metres { Plan::in_metres() } else { Plan::new() };
                let k = if metres { 0.001 } else { 1.0 };
                let at = |x: f64, y: f64| (x * k, y * k);
                p.rect("MURS", at(0.0, 0.0), at(3000.0, 100.0));
                p.rect("MURS", at(3900.0, 0.0), at(8000.0, 100.0));
                let hinge = Vec2::new(if left { 3020.0 } else { 3880.0 }, if up { 100.0 } else { 0.0 });
                // The angle of the leaf from the closed position, counted from the x axis.
                let real = |d: f64| match (up, left) {
                    (true, true) => d,
                    (true, false) => 180.0 - d,
                    (false, true) => -d,
                    (false, false) => 180.0 + d,
                };
                let on = |d: f64| hinge + Vec2::from_angle(real(d).to_radians()) * 860.0;
                if by != By::LeafAlone {
                    let (a, b) = (real(0.0), real(if by == By::Arc { deg } else { 90.0 }));
                    let c = at(hinge.x, hinge.y);
                    p.on("PORTES", "arc", json!({ "center": [c.0, c.1], "radius": 860.0 * k, "start": a.min(b), "end": a.max(b) }));
                }
                let end = on(deg);
                if by == By::LeafAlone {
                    let side = Vec2::from_angle(real(deg).to_radians()).rotate(std::f64::consts::FRAC_PI_2) * 40.0;
                    let corners = [hinge, end, end + side, hinge + side].map(|q| [q.x * k, q.y * k]);
                    p.on("PORTES", "pline", json!({ "points": corners, "closed": true }));
                } else {
                    p.line("PORTES", at(hinge.x, hinge.y), at(end.x, end.y));
                }
                let r = p.convert();
                let doors = p.openings();
                let case = format!("{by:?} {deg} up {up} left {left} metres {metres}: {}", r["done"]);
                assert_eq!(doors.len(), 1, "{case}");
                let (o, place, side) = &doors[0];
                assert!((place.x / k - 3450.0).abs() < 60.0, "in its gap: {place:?} {case}");
                assert_eq!(side.y > place.y, up, "{case}");
                assert_eq!(o.open_deg.is_none(), deg == 90.0, "{:?} {case}", o.open_deg);
                assert!((o.open() - deg).abs() < 4.0, "{} {case}", o.open());
            }
        }
    }
}

/// The line of a wall that goes on past the hinge, as long as the leaf, is no leaf: the quarter of a circle says the door is square to its wall.
#[test]
fn a_line_along_the_wall_behind_the_hinge_is_not_the_leaf() {
    let mut p = Plan::new();
    p.rect("MURS", (0.0, 0.0), (3000.0, 100.0));
    p.rect("MURS", (3900.0, 0.0), (8000.0, 100.0));
    p.arc((3020.0, 100.0), 860.0, 0.0);
    p.line("PORTES", (3020.0, 100.0), (2160.0, 100.0));
    let r = p.convert();
    let doors = p.openings();
    assert_eq!(doors.len(), 1, "{}", r["done"]);
    assert_eq!(doors[0].0.open_deg, None);
}
