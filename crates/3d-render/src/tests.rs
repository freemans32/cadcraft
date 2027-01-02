use cadcraft_color::Rgb;
use cadcraft_doc::{Common, Drawing, Entity, EntityKind, Face3d, Line, LwPolyline, Space};
use cadcraft_geom::{PolyVertex, Vec2, Vec3};

use crate::{Camera, Scene, render};

const BLACK: Rgb = Rgb(0, 0, 0);

fn add(d: &mut Drawing, kind: EntityKind, common: Common) -> cadcraft_doc::Handle {
    d.add(&Space::Model, common, kind).unwrap()
}

/// A 3D line keeps its Z; a square with a thickness stands up as four walls with a top.
#[test]
fn lines_keep_their_z_and_a_thickness_stands_up() {
    let mut d = Drawing::default();
    add(&mut d, EntityKind::Line(Line { a: Vec3::new(0.0, 0.0, 0.0), b: Vec3::new(0.0, 0.0, 50.0) }), Common::default());
    let sq: Vec<PolyVertex> = [(10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0)]
        .iter()
        .map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), ..PolyVertex::default() })
        .collect();
    let thick = Common { thickness: 30.0, ..Common::default() };
    add(&mut d, EntityKind::LwPolyline(LwPolyline { vertices: sq, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false }), thick);
    let s = Scene::of_model(&d);
    let (lo, hi) = s.bounds().unwrap();
    assert!(lo.z <= 0.0 && hi.z >= 50.0, "{lo:?} {hi:?}");
    assert!(s.tris.len() >= 8, "four walls of two triangles each: {}", s.tris.len());
    assert!(s.tris.iter().all(|t| t.p.iter().all(|p| p.z >= -1e-9 && p.z <= 30.0 + 1e-9)));
}

/// The line through a pixel meets the nearer of two faces first, whichever way it is looked along.
#[test]
fn a_line_hits_the_nearer_face() {
    let mut d = Drawing::default();
    for z in [0.0, 10.0] {
        let c = [Vec3::new(0.0, 0.0, z), Vec3::new(10.0, 0.0, z), Vec3::new(10.0, 10.0, z), Vec3::new(0.0, 10.0, z)];
        add(&mut d, EntityKind::Face3d(Face3d { corners: c, hidden_edges: 0 }), Common::default());
    }
    let s = Scene::of_model(&d);
    let (k, t) = s.hit(Vec3::new(5.0, 4.0, 100.0), Vec3::new(0.0, 0.0, -1.0), false).unwrap();
    assert!((k - 90.0).abs() < 1e-9 && t.p.iter().all(|p| p.z == 10.0));
    let (_, t) = s.hit(Vec3::new(5.0, 4.0, -100.0), Vec3::new(0.0, 0.0, 1.0), false).unwrap();
    assert!(t.p.iter().all(|p| p.z == 0.0));
    assert!(s.hit(Vec3::new(50.0, 4.0, 100.0), Vec3::new(0.0, 0.0, -1.0), true).is_none());
}

/// What is in front hides what is behind, and the pick buffer names it.
#[test]
fn nearer_face_hides_the_farther_one_and_is_picked() {
    let mut d = Drawing::default();
    let face = |z: f64| {
        EntityKind::Face3d(Face3d {
            corners: [Vec3::new(0.0, 0.0, z), Vec3::new(10.0, 0.0, z), Vec3::new(10.0, 10.0, z), Vec3::new(0.0, 10.0, z)],
            hidden_edges: 0b1111,
        })
    };
    let low = add(&mut d, face(0.0), Common::default());
    let high = add(&mut d, face(5.0), Common::default());
    let s = Scene::of_model(&d);
    let mut cam = Camera::fit(&s, 0.0, 89.0, 100, 100);
    let f = render(&s, &cam, 100, 100, BLACK);
    assert_eq!(f.picked(50, 50), Some(high), "seen from above, the higher face");
    cam.orbit(0.0, -178.0);
    let f = render(&s, &cam, 100, 100, BLACK);
    assert_eq!(f.picked(50, 50), Some(low), "seen from below, the lower one");
}

/// Up is up on screen: a vertical line's top end is drawn above its bottom end.
#[test]
fn up_is_up() {
    let mut d = Drawing::default();
    add(&mut d, EntityKind::Line(Line { a: Vec3::new(0.0, 0.0, 0.0), b: Vec3::new(0.0, 0.0, 100.0) }), Common::default());
    add(&mut d, EntityKind::Line(Line { a: Vec3::new(0.0, 0.0, 100.0), b: Vec3::new(30.0, 0.0, 100.0) }), Common::default());
    let s = Scene::of_model(&d);
    let f = render(&s, &Camera::fit(&s, -90.0, 0.0, 100, 100), 100, 100, BLACK);
    let row = |y: u32| (0..100).filter(|&x| f.picked(x, y).is_some()).count();
    let top = (0..100).find(|&y| row(y) > 5).unwrap();
    let bottom = (0..100).rev().find(|&y| row(y) > 0).unwrap();
    assert!(top < bottom, "the horizontal line at the top of the vertical one is drawn above it");
}

/// The styles: hidden paints a face in the background but still hides what is behind it;
/// wireframe hides nothing; shaded leaves out the edges of a face but keeps a lone line's.
#[test]
fn styles_hide_and_show_what_they_say() {
    use crate::{Style, render_styled};
    let mut d = Drawing::default();
    // A face at z 5 with its edges, above a line crossing under its middle at z 0.
    let top = add(
        &mut d,
        EntityKind::Face3d(Face3d {
            corners: [Vec3::new(0.0, 0.0, 5.0), Vec3::new(10.0, 0.0, 5.0), Vec3::new(10.0, 10.0, 5.0), Vec3::new(0.0, 10.0, 5.0)],
            hidden_edges: 0,
        }),
        Common::default(),
    );
    let line = add(&mut d, EntityKind::Line(Line { a: Vec3::new(-5.0, 5.0, 0.0), b: Vec3::new(15.0, 5.0, 0.0) }), Common::default());
    let s = Scene::of_model(&d);
    let cam = Camera::fit(&s, -90.0, 89.9, 200, 200);
    let bg = Rgb(10, 20, 30);
    let px = |f: &crate::Frame, x: u32, y: u32| f.rgba[(y as usize * 200 + x as usize) * 4..][..3].to_vec();
    // The middle of the face, where the line passes under it.
    let wire = render_styled(&s, &cam, 200, 200, bg, Style::Wireframe);
    let (mx, my) = (100, (0..200).find(|&y| wire.picked(100, y) == Some(line)).unwrap());
    let hidden = render_styled(&s, &cam, 200, 200, bg, Style::Hidden);
    assert_eq!(hidden.picked(mx, my), Some(top), "hidden: the face hides the line");
    assert_eq!(px(&hidden, mx, my), vec![10, 20, 30], "hidden: the face is the background's colour");
    assert_eq!(wire.picked(mx, my), Some(line), "wireframe: nothing hidden");
    let shaded = render_styled(&s, &cam, 200, 200, bg, Style::Shaded);
    let edge_rows = (0..200).filter(|&y| shaded.picked(100, y).is_some()).count();
    let with_edges = render_styled(&s, &cam, 200, 200, bg, Style::ShadedEdges);
    assert_ne!(px(&shaded, 100, (0..200).find(|&y| with_edges.picked(100, y).is_some()).unwrap()), vec![255, 255, 255], "shaded: no white edge");
    assert!(edge_rows > 0);
    let far = render_styled(&s, &cam, 200, 200, bg, Style::Shaded);
    assert!((0..200).any(|x| far.picked(x, my) == Some(line)), "shaded: a lone line still shows beyond the face");
}

/// Perspective: of two equal faces, the nearer looks bigger; and a face reaching behind the eye
/// is cut at it, not lost or turned inside out.
#[test]
fn perspective_makes_nearer_things_bigger() {
    use crate::PERSPECTIVE_FOV;
    let mut d = Drawing::default();
    let face = |x: f64, y: f64| {
        EntityKind::Face3d(Face3d {
            corners: [Vec3::new(x, y, 0.0), Vec3::new(x + 10.0, y, 0.0), Vec3::new(x + 10.0, y, 10.0), Vec3::new(x, y, 10.0)],
            hidden_edges: 0b1111,
        })
    };
    // Seen from the front (from −Y): one face near, one far, side by side.
    let near = add(&mut d, face(-15.0, 0.0), Common::default());
    let far = add(&mut d, face(5.0, 40.0), Common::default());
    let s = Scene::of_model(&d);
    let mut cam = Camera::fit(&s, -90.0, 0.0, 200, 200);
    cam.fov = PERSPECTIVE_FOV;
    let f = render(&s, &cam, 200, 200, BLACK);
    let count = |h| (0..200).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|&(x, y)| f.picked(x, y) == Some(h)).count();
    assert!(count(near) > count(far) * 2, "near {} far {}", count(near), count(far));
    // The eye moved in between the two: the far face fills the view ahead, the near one is behind.
    cam.target = Vec3::new(0.0, 20.0, 5.0);
    cam.scale = 1e3;
    let f = render(&s, &cam, 200, 200, BLACK);
    assert!((0..200).all(|x| f.picked(x, 100) != Some(near)), "what is behind the eye is not drawn");
}

/// A click is put on the ground where the pointer looks: the image's centre on the target, a
/// pixel to its right further along the screen's right, parallel or in perspective.
#[test]
fn a_pixel_meets_the_ground_under_it() {
    use crate::PERSPECTIVE_FOV;
    for fov in [0.0, PERSPECTIVE_FOV] {
        let cam = Camera { target: Vec3::new(100.0, 50.0, 0.0), fov, ..Camera::default() };
        let mid = cam.on_plane(100.0, 100.0, 200, 200, 0.0).unwrap();
        assert!((mid - cam.target).len() < 1e-9, "fov {fov}: {mid:?}");
        let (_, right, _) = cam.axes();
        let side = cam.on_plane(150.0, 100.0, 200, 200, 0.0).unwrap();
        assert!((side - mid).dot(right) > 0.0 && side.z.abs() < 1e-9, "fov {fov}: {side:?}");
    }
    // A point shows at the pixel whose line meets it, in both projections.
    for fov in [0.0, PERSPECTIVE_FOV] {
        let cam = Camera { target: Vec3::new(100.0, 50.0, 0.0), fov, ..Camera::default() };
        let p = cam.on_plane(37.0, 141.0, 200, 200, 0.0).unwrap();
        let (x, y) = cam.project(p, 200, 200).unwrap();
        assert!((x - 37.0).abs() < 1e-6 && (y - 141.0).abs() < 1e-6, "fov {fov}: {x} {y}");
    }
    // Looking level, the sky never meets the ground in perspective.
    let level = Camera { pitch: 0.0, fov: PERSPECTIVE_FOV, ..Camera::default() };
    assert!(level.on_plane(100.0, 10.0, 200, 200, -1.0).is_none());
}

/// A window stands in its gap with glass between its sill and head; a socket sits at its height.
#[test]
fn windows_and_devices_stand_at_their_heights() {
    use cadcraft_doc::{DeviceKind, DeviceParams, HvacUnits, OpeningKind, OpeningParams, WallUnits};
    let mut d = Drawing::default();
    let w = OpeningParams::new(OpeningKind::Window, WallUnits::default());
    let win = d.add_opening(&Space::Model, Common::default(), &w, Vec2::new(0.0, 0.0), 0.0).unwrap();
    let p = DeviceParams::new(DeviceKind::Socket, "P1", HvacUnits::of(&d));
    let socket = d.add_device(&Space::Model, Common::default(), &p, Vec2::new(5000.0, 0.0), 0.0).unwrap();
    let s = Scene::of_model(&d);
    let zs = |h, glass: bool| {
        let z: Vec<f64> = s.tris.iter().filter(|t| t.handle == h && (t.rgb == super::scene::GLASS) == glass).flat_map(|t| t.p.map(|p| p.z)).collect();
        (z.iter().copied().fold(f64::MAX, f64::min), z.iter().copied().fold(f64::MIN, f64::max))
    };
    let (g0, g1) = zs(win, true);
    assert!(g0 > w.sill_mm && g1 < w.sill_mm + w.height_mm, "glass inside the frame: {g0}..{g1}");
    let (f0, f1) = zs(win, false);
    assert!(f0 <= g0 && f1 >= g1, "the frame around the glass");
    let (s0, s1) = zs(socket, false);
    let at = p.height_mm / HvacUnits::of(&d).mm_per_unit;
    assert!(s0 > 0.0 && s0 < at && s1 > at, "the socket around its height: {s0}..{s1}");
}

/// A cut keeps what is behind the plane and outlines where it cuts.
#[test]
fn a_cut_keeps_the_back_and_outlines_the_section() {
    let mut d = Drawing::default();
    let vertices = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
        .iter()
        .map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), ..PolyVertex::default() })
        .collect();
    let sq = LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false };
    add(&mut d, EntityKind::LwPolyline(sq), Common { thickness: 5.0, ..Common::default() });
    let s = Scene::of_model(&d);
    // Cut at x = 4, keeping x < 4.
    let c = s.cut(Vec3::new(4.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
    assert!(c.tris.iter().flat_map(|t| t.p).all(|p| p.x <= 4.0 + 1e-9), "nothing in front of the plane");
    assert!(!c.tris.is_empty() && c.tris.len() < s.tris.len() * 2, "the back stays");
    assert!(c.segs.iter().any(|g| g.cut && (g.a.x - 4.0).abs() < 1e-9 && (g.b.x - 4.0).abs() < 1e-9), "the section's outline on the plane");
}

/// A drawing of a view keeps the parts of edges that show and leaves out what a face hides.
#[test]
fn hidden_parts_of_edges_are_left_out() {
    use crate::visible_segments;
    let mut d = Drawing::default();
    let wall = EntityKind::Face3d(Face3d {
        corners: [Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 10.0), Vec3::new(0.0, 0.0, 10.0)],
        hidden_edges: 0b1111,
    });
    add(&mut d, wall, Common::default());
    // Behind the face (seen from −Y), longer than it.
    let line = add(&mut d, EntityKind::Line(Line { a: Vec3::new(-10.0, 5.0, 5.0), b: Vec3::new(20.0, 5.0, 5.0) }), Common::default());
    let s = Scene::of_model(&d);
    let cam = Camera::fit(&s, -90.0, 0.0, 600, 300);
    let pieces: Vec<(f64, f64)> =
        visible_segments(&s, &cam, 600, 300).iter().filter(|p| p.2.handle == line).map(|p| (p.0.x.min(p.1.x), p.0.x.max(p.1.x))).collect();
    assert!(pieces.iter().all(|&(a, b)| b <= 0.5 || a >= 9.5), "nothing seen through the face: {pieces:?}");
    assert!(pieces.iter().any(|&(a, b)| a <= -9.0 && b >= -0.5) && pieces.iter().any(|&(a, b)| a <= 10.5 && b >= 19.0), "both ends seen: {pieces:?}");
}

/// A storey attached as another drawing shows its walls in 3D, on the level its reference stands
/// on, at the scale of its own units; a block that only holds lines stays with the plan.
#[test]
fn an_attached_storey_stands_on_its_level() {
    use cadcraft_doc::{Block, HVal, Insert, Level, WallParams, WallUnits};
    let mut storey = Drawing::default();
    storey.header.set("INSUNITS", HVal::Int(6));
    let units = WallUnits { mm_per_unit: 1000.0, metric_patterns: true };
    let w = WallParams {
        style: cadcraft_doc::standard_wall_styles().remove(0),
        path: vec![Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0)],
        closed: false,
        bulges: Vec::new(),
        justification: cadcraft_doc::WallJustification::Center,
        height: 2500.0,
        units,
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    storey.add_wall(&Space::Model, Common::default(), w).unwrap();
    let mut d = Drawing::default();
    d.header.set("INSUNITS", HVal::Int(4));
    d.add_level(Level::new("First", 3000.0, 2800.0)).unwrap();
    for (n, b) in &storey.blocks {
        d.blocks.insert(n.clone(), b.clone());
    }
    let mut b = Block::new("storey");
    (b.entities, b.units) = (storey.model.clone(), 6);
    d.blocks.insert("storey".into(), std::sync::Arc::new(b));
    let ins = Insert { block: "storey".into(), insert: Vec3::new(100.0, 0.0, 0.0), scale: Vec3::new(1000.0, 1000.0, 1000.0), ..Insert::default() };
    let on = Common { xdata: cadcraft_doc::with_level(&[], "First"), ..Common::default() };
    let h = add(&mut d, EntityKind::Insert(ins), on);
    let s = Scene::of_model(&d);
    assert!(!s.tris.is_empty() && s.tris.iter().all(|t| t.handle == h), "a click on it picks the attached drawing");
    let (lo, hi) = s.bounds().unwrap();
    assert!((lo.z - 3000.0).abs() < 1.0 && (hi.z - 5500.0).abs() < 1.0, "{lo:?} {hi:?}");
    assert!(lo.x >= 99.0 && hi.x <= 5101.0 && hi.x - lo.x > 4900.0, "{lo:?} {hi:?}");
    // A block that holds itself ends.
    let mut again = (*d.blocks.get("storey").unwrap().clone()).clone();
    let own = cadcraft_doc::Entity {
        handle: d.new_handle(),
        common: Common::default(),
        kind: EntityKind::Insert(Insert { block: "storey".into(), ..Insert::default() }),
    };
    again.entities.push(own);
    d.blocks.insert("storey".into(), std::sync::Arc::new(again));
    assert!(!Scene::of_model(&d).tris.is_empty());
}

/// Two walls that meet at a corner fill it, as on the plan, though each path stops on the other's centre line.
#[test]
fn two_walls_fill_the_corner_they_meet_at() {
    use cadcraft_doc::{WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::default();
    let wall = |a: (f64, f64), b: (f64, f64)| WallParams {
        style: standard_wall_styles().remove(0),
        path: vec![Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)],
        closed: false,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2500.0,
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    let one = wall((0.0, 0.0), (5000.0, 0.0));
    let half = one.thickness() / 2.0;
    d.add_wall(&Space::Model, Common::default(), one).unwrap();
    d.add_wall(&Space::Model, Common::default(), wall((5000.0, 0.0), (5000.0, 4000.0))).unwrap();
    d.cleanup_walls(&Space::Model).unwrap();
    let s = Scene::of_model(&d);
    let corner = Vec2::new(5000.0 + half, -half);
    assert!(s.tris.iter().flat_map(|t| t.p).any(|p| Vec2::new(p.x, p.y).dist(corner) < 1.0), "nothing reaches the outer corner");
    let (lo, hi) = s.bounds().unwrap();
    assert!(hi.x < corner.x + 1.0 && lo.y > corner.y - 1.0, "and nothing goes past it: {lo:?} {hi:?}");
}

/// Four walls round a room and one across it: each side's outer face is counted once, from corner to corner, less its window; inner faces are not.
#[test]
fn only_the_outer_faces_of_the_walls_are_facades() {
    use cadcraft_doc::{OpeningKind, OpeningParams, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::new_metric();
    let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
    let wall = |a: (f64, f64), b: (f64, f64)| WallParams {
        style: standard_wall_styles().remove(0),
        path: vec![Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)],
        closed: false,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2500.0,
        units,
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    let (x, y) = (8000.0, 6000.0);
    for (a, b) in [((0.0, 0.0), (x, 0.0)), ((x, 0.0), (x, y)), ((x, y), (0.0, y)), ((0.0, y), (0.0, 0.0)), ((4000.0, 0.0), (4000.0, y))] {
        d.add_wall(&Space::Model, Common::default(), wall(a, b)).unwrap();
    }
    let window = OpeningParams::new(OpeningKind::Window, units);
    d.add_opening(&Space::Model, Common::default(), &window, Vec2::new(2000.0, 0.0), 0.0).unwrap();
    d.cleanup_walls(&Space::Model).unwrap();
    let f = crate::facades(&d);
    let t = wall((0.0, 0.0), (1.0, 0.0)).thickness();
    let m2 = |a: f64, b: f64| a * b / 1.0e6;
    assert!(f.closed && f.faces.len() == 4, "{f:?}");
    assert!((f.footprint_m2 - m2(x + t, y + t)).abs() < 0.3, "{f:?}");
    for (n, long) in [(Vec2::new(0.0, -1.0), x), (Vec2::new(0.0, 1.0), x), (Vec2::new(1.0, 0.0), y), (Vec2::new(-1.0, 0.0), y)] {
        let face = f.faces.iter().find(|q| q.normal.dot(n) > 0.99).unwrap();
        assert!((face.gross_m2 - m2(long + t, 2500.0)).abs() < 0.3, "{n:?} {face:?}");
        let cut = if n.y < -0.5 { m2(window.width_mm, window.height_mm) } else { 0.0 };
        assert!((face.openings_m2 - cut).abs() < 0.01, "{n:?} {face:?}");
    }
}

/// A curtain wall that closes a room is a façade all of glass, not a gap the outside comes in by.
#[test]
fn a_curtain_wall_closes_the_facade_it_is_in() {
    use cadcraft_doc::{CurtainParams, HvacUnits, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::new_metric();
    let w = WallParams {
        style: standard_wall_styles().remove(0),
        path: [(0.0, 0.0), (0.0, 5000.0), (8000.0, 5000.0), (8000.0, 0.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(),
        closed: false,
        bulges: Vec::new(),
        justification: cadcraft_doc::WallJustification::Center,
        height: 3000.0,
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), w).unwrap();
    assert!(!crate::facades(&d).closed);
    let mut c = CurtainParams::new("C", vec![Vec2::ZERO, Vec2::new(8000.0, 0.0)], HvacUnits::of(&d));
    c.height_mm = 3000.0;
    d.add_curtain(&Space::Model, Common::default(), c).unwrap();
    let f = crate::facades(&d);
    let south = f.faces.iter().filter(|q| q.normal.y < -0.99).map(|q| q.openings_m2).fold(0.0, f64::max);
    assert!(f.closed && (south - 24.0).abs() < 0.5, "{f:?}");
}

/// A block's own colours: what is ByBlock, or on layer 0 by layer, takes the reference's, each
/// reference its own; and a clipped reference shows only what is inside its boundary.
#[test]
fn a_reference_gives_its_colour_and_its_clip() {
    use cadcraft_color::Color;
    let mut d = Drawing::new_metric();
    let mut b = cadcraft_doc::Block::new("PART");
    for (k, color) in [Color::ByBlock, Color::ByLayer, Color::Index(5)].into_iter().enumerate() {
        let x = k as f64 * 10.0;
        let corners = [Vec3::new(x, 0.0, 0.0), Vec3::new(x + 10.0, 0.0, 0.0), Vec3::new(x + 10.0, 0.0, 10.0), Vec3::new(x, 0.0, 10.0)];
        let kind = EntityKind::Face3d(cadcraft_doc::Face3d { corners, hidden_edges: 0 });
        b.entities.push(Entity { handle: d.new_handle(), common: cadcraft_doc::Common { color, ..Default::default() }, kind });
    }
    d.blocks.insert("PART".into(), std::sync::Arc::new(b));
    let mut put = |color, clip: Option<Vec<Vec2>>, inverted: bool| {
        let mut e = Entity { handle: d.new_handle(), common: cadcraft_doc::Common { color, ..Default::default() }, kind: insert_of("PART") };
        if let EntityKind::Insert(i) = &mut e.kind {
            i.clip = clip.map(|c| cadcraft_doc::ClipBoundary { inverted, ..cadcraft_doc::ClipBoundary::new(c) });
        }
        let h = e.handle;
        d.model.push(e);
        h
    };
    let window = vec![Vec2::new(-1.0, -1.0), Vec2::new(15.0, 1.0)];
    let (red, green) = (put(Color::Index(1), None, false), put(Color::Index(3), Some(window.clone()), false));
    // The other way round, with a hole that is not convex: the first face goes, and half of the second.
    let notched = [(-1.0, -1.0), (15.0, -1.0), (15.0, 1.0), (7.0, 1.0), (7.0, 0.5), (6.0, 0.5), (6.0, 1.0), (-1.0, 1.0)];
    let holed = [window, notched.map(|(x, y)| Vec2::new(x, y)).to_vec()].map(|w| put(Color::Index(3), Some(w), true));
    let s = Scene::of_model(&d);
    let colours = |h| s.tris.iter().filter(|t| t.handle == h).map(|t| (t.rgb.0, t.rgb.1, t.rgb.2)).collect::<std::collections::BTreeSet<_>>();
    let layer0 = (200, 200, 200);
    assert_eq!(colours(red), [(255, 0, 0), layer0, (0, 0, 255)].into());
    assert_eq!(colours(green), [(0, 255, 0), layer0].into(), "the blue face is past the boundary");
    let reach = s.tris.iter().filter(|t| t.handle == green).flat_map(|t| t.p).map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((reach - 15.0).abs() < 1e-9, "{reach}");
    for h in holed {
        // Faces of no area, on the edge of two pieces, show nothing.
        let faces = s.tris.iter().filter(|t| t.handle == h).map(|t| (t, (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).len() / 2.0)).filter(|f| f.1 > 1e-9);
        let (area, from) = faces.fold((0.0, f64::MAX), |(area, from), (t, a)| (area + a, t.p.iter().map(|p| p.x).fold(from, f64::min)));
        assert!((area - 150.0).abs() < 1e-6 && (from - 15.0).abs() < 1e-6, "past the boundary only, and once: {area} from {from}");
    }
}

fn insert_of(block: &str) -> EntityKind {
    EntityKind::Insert(cadcraft_doc::Insert {
        block: block.into(),
        insert: Vec3::ZERO,
        scale: Vec3::new(1.0, 1.0, 1.0),
        rotation: 0.0,
        attribs: Vec::new(),
        cols: 1,
        rows: 1,
        col_spacing: 0.0,
        row_spacing: 0.0,
        clip: None,
    })
}

/// The realistic style: the face in the sun is lighter than the one away from it, the ground beside the
/// box is darker in its shadow, the north turns the sun, and glass lets what is behind it through.
#[test]
fn the_sun_lights_and_shades() {
    use crate::{Style, render_styled};
    let mut d = Drawing::new_metric();
    let sq: Vec<PolyVertex> = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0), (0.0, 1000.0)]
        .iter()
        .map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), ..PolyVertex::default() })
        .collect();
    let thick = Common { thickness: 1000.0, ..Common::default() };
    add(&mut d, EntityKind::LwPolyline(LwPolyline { vertices: sq, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false }), thick);
    let at = |d: &Drawing, p: Vec3, yaw: f64| {
        let s = Scene::of_model(d);
        let mut cam = Camera::fit(&s, yaw, 40.0, 400, 400);
        cam.scale *= 0.4;
        let f = render_styled(&s, &cam, 400, 400, BLACK, Style::Realistic);
        let (x, y) = cam.project(p, 400, 400).unwrap();
        let i = (y as usize * 400 + x as usize) * 4;
        f.rgba[i..i + 3].iter().map(|c| u32::from(*c)).sum::<u32>()
    };
    let (south, north) = (Vec3::new(500.0, 0.0, 500.0), Vec3::new(500.0, 1000.0, 500.0));
    assert!(at(&d, south, -90.0) > at(&d, north, 90.0) + 60, "the south side is in the sun");
    // The sun is in the south-west: the shadow lies to the north-east.
    assert!(at(&d, Vec3::new(1200.0, 1200.0, 0.0), 45.0) + 60 < at(&d, Vec3::new(1400.0, -300.0, 0.0), 45.0));
    d.header.set_f64("NORTHDIRECTION", std::f64::consts::PI);
    assert!(at(&d, south, -90.0) + 60 < at(&d, north, 90.0), "the north down, the sun is on the other side");
    // A sun put in the east, then in the west: the picture follows it, whatever was worked out before.
    d.header.set_f64("NORTHDIRECTION", 0.0);
    let mut s = Scene::of_model(&d);
    let mut east_side = |azimuth: f64| {
        s.set_sun(Some((azimuth, 30.0)));
        let cam = Camera::fit(&s, 0.0, 20.0, 400, 400);
        let f = render_styled(&s, &cam, 400, 400, BLACK, Style::Realistic);
        let (x, y) = cam.project(Vec3::new(1000.0, 500.0, 500.0), 400, 400).unwrap();
        f.rgba[(y as usize * 400 + x as usize) * 4..][..3].iter().map(|c| u32::from(*c)).sum::<u32>()
    };
    assert!(east_side(90.0) > east_side(270.0) + 60, "the east side is in the morning sun");
}

/// A storey with gaps where its windows were not recognised still has a floor, within its walls and
/// not in the corners outside; a wall alone has none.
#[test]
fn a_storey_with_gaps_has_its_floor() {
    use crate::facade::Grid;
    let bar = |x0: f64, y0: f64, x1: f64, y1: f64| [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)];
    // An L: 12 m by 12 m less its upper right quarter, with a gap of 3 m in the south wall.
    let walls = [
        bar(0.0, 0.0, 5000.0, 300.0),
        bar(8000.0, 0.0, 12000.0, 300.0),
        bar(11700.0, 0.0, 12000.0, 6000.0),
        bar(6000.0, 5700.0, 12000.0, 6000.0),
        bar(5700.0, 5700.0, 6000.0, 12000.0),
        bar(0.0, 11700.0, 6000.0, 12000.0),
        bar(0.0, 0.0, 300.0, 12000.0),
    ];
    let plain = Grid::of(&walls, 100.0).unwrap();
    assert!(!plain.closed());
    let g = Grid::shut(&walls, 100.0, 4000.0).unwrap();
    assert!(g.closed() && !g.outside(Vec2::new(3000.0, 9000.0)) && !g.outside(Vec2::new(6500.0, 1000.0)));
    assert!(g.outside(Vec2::new(9000.0, 9000.0)) && g.outside(Vec2::new(6300.0, 6300.0)) && g.outside(Vec2::new(6500.0, -500.0)));
    let area: f64 = g.inside().iter().map(|[a, b, c, _]| a.dist(*b) * b.dist(*c)).sum();
    assert!((area / 108e6 - 1.0).abs() < 0.08, "{area}");
    let past = |p: &Vec2| p.x < 0.0 || p.y < 0.0 || p.x > 12000.0 || p.y > 12000.0;
    assert!(!g.inside().iter().flatten().any(past), "the floor shows outside its walls");
    // Askew on its drawing, the same floor, as straight along its walls.
    let askew = walls.map(|q| q.map(|p| Vec2::new(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8)));
    let floor = Grid::shut(&askew, 100.0, 4000.0).unwrap().inside();
    assert!(floor.len() < 2 * g.inside().len() + 4, "in steps along its walls: {} pieces", floor.len());
    let turned: f64 = floor.iter().map(|[a, b, c, _]| a.dist(*b) * b.dist(*c)).sum();
    assert!((turned / area - 1.0).abs() < 0.05, "{turned} for {area}");
    let alone = Grid::shut(&walls[..1], 100.0, 4000.0).unwrap();
    assert!(!alone.closed());
}

/// A socket drawn on the axis of a wall is on its face, not lost inside it.
#[test]
fn a_socket_is_put_on_the_face_of_its_wall() {
    use cadcraft_doc::{DeviceKind, DeviceParams, HvacUnits, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::default();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let wall = WallParams {
        style: standard_wall_styles().remove(0),
        path: vec![Vec2::ZERO, Vec2::new(5000.0, 0.0)],
        closed: false,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2500.0,
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    let half = wall.thickness() / 2.0;
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let p = DeviceParams::new(DeviceKind::Socket, "P1", HvacUnits::of(&d));
    let socket = d.add_device(&Space::Model, Common::default(), &p, Vec2::new(2000.0, -1.0), 0.0).unwrap();
    let s = Scene::of_model(&d);
    let out = s.tris.iter().filter(|t| t.handle == socket).flat_map(|t| t.p).map(|p| p.y.abs()).fold(0.0, f64::max);
    assert!(out > half && out < half + 150.0, "{out} from the axis of a wall {half} each way");
}

/// The handle of a door is on the side away from its hinge, whichever end that is; a door of every style is drawn in its frame.
#[test]
fn a_door_has_its_style_and_its_handle_away_from_the_hinge() {
    use cadcraft_doc::{OpeningKind, OpeningParams, OpeningStyle, WallUnits};
    let drawn = |style: OpeningStyle, flip_hand: bool| {
        let mut d = Drawing::new_metric();
        let p = OpeningParams {
            style,
            flip_hand,
            open_deg: Some(0.0),
            ..OpeningParams::new(OpeningKind::Door, WallUnits { mm_per_unit: 1.0, metric_patterns: true })
        };
        d.add_opening(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
        (p, Scene::of_model(&d))
    };
    let handle = |flip: bool| {
        let (_, s) = drawn(OpeningStyle::Standard, flip);
        let x: Vec<f64> = s.tris.iter().filter(|t| t.finish == crate::finish::of("chrome")).flat_map(|t| t.p.map(|p| p.x)).collect();
        x.iter().sum::<f64>() / x.len() as f64
    };
    assert!(handle(false) > 100.0 && handle(true) < -100.0, "{} {}", handle(false), handle(true));
    for style in OpeningStyle::ALL {
        let (p, s) = drawn(style, false);
        let xs = || s.tris.iter().flat_map(|t| t.p);
        let wide = xs().map(|p| p.x.abs()).fold(0.0, f64::max);
        let high = xs().map(|p| p.z).fold(0.0, f64::max);
        use OpeningStyle as S;
        // Those on a face of the wall lap over the jambs and have their rail or their box over the hole.
        if matches!(style, S::SurfaceSliding | S::Roller | S::Sectional | S::SectionalSide | S::TiltingFlush) {
            assert!(wide * 2.0 > p.width_mm && high > p.height_mm - 1.0, "{style:?}: {wide} {high}");
        } else {
            assert!((wide * 2.0 - p.width_mm).abs() < 1.0 && (high - p.height_mm).abs() < 1.0, "{style:?}: {wide} {high}");
        }
    }
}

/// The leaves stand where the plan draws them: shut in the wall, open on the side they swing to and by the hinge. The outer sill is on the
/// other side, out of the face as far as it says and longer than the hole.
#[test]
fn leaves_open_and_the_sill_is_outside() {
    use cadcraft_doc::{OpeningKind, OpeningParams, SillKind, WallUnits};
    let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
    let reach = |p: &OpeningParams, finish: &str| {
        let mut d = Drawing::new_metric();
        d.add_opening(&Space::Model, Common::default(), p, Vec2::ZERO, 0.0).unwrap();
        let s = Scene::of_model(&d);
        let on: Vec<Vec3> = s.tris.iter().filter(|t| t.finish == crate::finish::of(finish)).flat_map(|t| t.p).collect();
        let span = |v: &dyn Fn(&Vec3) -> f64| (on.iter().map(v).fold(f64::MAX, f64::min), on.iter().map(v).fold(f64::MIN, f64::max));
        (span(&|p| p.x), span(&|p| p.y), on.len())
    };
    for flip_side in [false, true] {
        for flip_hand in [false, true] {
            let door = OpeningParams { flip_side, flip_hand, open_deg: Some(90.0), ..OpeningParams::new(OpeningKind::Door, units) };
            let (x, y, _) = reach(&door, "wood");
            let far = if flip_side { -y.0 } else { y.1 };
            assert!(far > door.left_mm + door.width_mm * 0.7, "{flip_side} {flip_hand}: {y:?}");
            assert!(if flip_hand { x.0 > 0.0 } else { x.1 < 0.0 }, "by its hinge: {x:?}");
            let (_, y, _) = reach(&OpeningParams { open_deg: Some(0.0), ..door }, "wood");
            assert!(y.0 >= -100.0 && y.1 <= 100.0, "shut, in the wall: {y:?}");
        }
        let window = OpeningParams { flip_side, sill_kind: Some(SillKind::Terracotta), ..OpeningParams::new(OpeningKind::Window, units) };
        let (x, y, n) = reach(&window, "terracotta");
        let (outer, inner) = if flip_side { (y.1, y.0) } else { (-y.0, -y.1) };
        assert!((outer - 100.0 - window.sill_out_mm).abs() < 1.0 && inner > 0.0, "{flip_side}: {y:?}");
        assert!((x.1 - x.0 - window.sill_length_mm()).abs() < 1.0 && n > 0, "{x:?}");
        assert_eq!(reach(&OpeningParams { sill_kind: Some(SillKind::None), ..window }, "terracotta").2, 0);
    }
}

/// A window shows the frame it says it has, and a glazed door is glass.
#[test]
fn joinery_looks_like_what_it_is_made_of() {
    use cadcraft_doc::{DoorKind, Frame, OpeningKind, OpeningParams, OpeningThermal, WallUnits};
    let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
    let wooden = |kind, thermal| {
        let mut d = Drawing::new_metric();
        d.add_opening(&Space::Model, Common::default(), &OpeningParams { thermal, ..OpeningParams::new(kind, units) }, Vec2::ZERO, 0.0).unwrap();
        Scene::of_model(&d).tris.iter().filter(|t| t.finish == crate::finish::of("wood")).count()
    };
    let window = |frame| wooden(OpeningKind::Window, OpeningThermal { frame, ..Default::default() });
    assert_eq!([window(None), window(Some(Frame::Pvc)), window(Some(Frame::Metal))], [0; 3]);
    assert!(window(Some(Frame::Wood)) > 0);
    let door = |door| wooden(OpeningKind::Door, OpeningThermal { door, ..Default::default() });
    assert!(door(None) > 0 && door(Some(DoorKind::Wood)) > 0);
    assert_eq!([door(Some(DoorKind::Glazed)), door(Some(DoorKind::Metal))], [0; 2]);
}

/// A radiator of every kind stands at its height, fills its size, reaches the wall behind it and has its valve on the side it is connected on.
#[test]
fn a_radiator_is_on_its_wall_and_its_valve_on_its_side() {
    use cadcraft_doc::{EquipmentParams, HvacUnits, RadiatorSide, standard_equipment_models};
    let models: Vec<_> = standard_equipment_models().into_iter().filter(|m| m.kind.is_radiator()).collect();
    assert!(!models.is_empty());
    for m in &models {
        for side in [RadiatorSide::Left, RadiatorSide::Right, RadiatorSide::Below] {
            let mut d = Drawing::new_metric();
            d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
            let mut q = EquipmentParams::from_model(m, "RAD1", HvacUnits::of(&d));
            q.bottom_mm = Some(150.0);
            if let Some(r) = &mut q.radiator {
                (r.side, r.centres_mm) = (side, if side == RadiatorSide::Below { 50.0 } else { r.centres_mm });
            }
            d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
            let s = Scene::of_model(&d);
            let (lo, hi) = s.bounds().unwrap();
            assert!((hi.z - 150.0 - m.height_mm).abs() < 60.0 && lo.z > 60.0, "{}: {lo:?} {hi:?}", m.name);
            assert!(hi.y > m.width_mm / 2.0 + 30.0 && hi.y < m.width_mm / 2.0 + 60.0, "{}: {hi:?}", m.name);
            let half = m.length_mm / 2.0;
            let out = (lo.x < -half - 10.0, hi.x > half + 10.0);
            assert_eq!(out, (side == RadiatorSide::Left, side == RadiatorSide::Right), "{} {side:?}: {lo:?} {hi:?}", m.name);
        }
    }
}

/// The tube of a heated floor lies on the floor of its storey, red where the water comes, blue where it goes back, with no piece of the room's name on it; the manifold has two tubes a loop down to that floor.
#[test]
fn a_heated_floor_lies_on_its_floor_and_its_manifold_reaches_it() {
    use crate::{Style, render_styled};
    use cadcraft_doc::{EquipmentKind, EquipmentParams, FloorLoopParams, HvacUnits, SpaceParams, equipment_models_of, standard_equipment_models};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let units = HvacUnits::of(&d);
    let room = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
    let space = SpaceParams {
        name: "Living room".into(),
        room: cadcraft_doc::RoomUse::Office,
        occupants: 2,
        collective: false,
        flow_m3h: None,
        outline: room.clone(),
        void_height_mm: None,
        label_height_mm: 250.0,
        label_at: None,
        units,
        options: Default::default(),
    };
    d.add_space(&Space::Model, Common::default(), space).unwrap();
    let mut p = FloorLoopParams::new("C1.1", room, units);
    p.pitch_mm = 100.0;
    let h = d.add_floor_loop(&Space::Model, Common::default(), p).unwrap();
    let (_, tube) = d.floor_tube(h).unwrap();
    let s = Scene::of_model(&d);
    let of = |h| s.tris.iter().filter(move |t| t.handle == h);
    assert!(of(h).flat_map(|t| t.p).all(|p| p.z > -1.0 && p.z < tube.tube_mm + 1.0 && p.x > 0.0 && p.x < 4000.0 && p.y > 0.0 && p.y < 3000.0));
    let by = |at: Vec2| of(h).min_by(|a, b| a.p[0].xy().dist(at).total_cmp(&b.p[0].xy().dist(at))).unwrap().rgb;
    let (comes, back) = (by(tube.path[0].p), by(tube.path.last().unwrap().p));
    assert!(comes.0 > comes.2 && back.2 > back.0, "{comes:?} {back:?}");
    let cam = Camera { target: Vec3::new(2000.0, 1500.0, 0.0), pitch: 90.0, yaw: -90.0, scale: 0.1, fov: 0.0 };
    let f = render_styled(&s, &cam, 300, 200, Rgb(200, 200, 200), Style::Realistic);
    assert!(f.rgba.as_chunks::<4>().0.iter().all(|c| c[..3] != [255; 3] && c[..3] != [0; 3]), "the room's name shows through");

    let count = |m: &cadcraft_doc::EquipmentModel| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        d.add_equipment(&Space::Model, Common::default(), &EquipmentParams::from_model(m, "C1", units), Vec2::ZERO, 0.0).unwrap();
        let s = Scene::of_model(&d);
        let (lo, hi) = s.bounds().unwrap();
        assert!(lo.z.abs() < 2.0 && hi.z > m.height_mm && hi.x - lo.x < m.length_mm + 1.0, "{}: {lo:?} {hi:?}", m.name);
        s.tris.iter().filter(|t| t.p.iter().all(|p| p.z < 20.0)).count()
    };
    let models = equipment_models_of(&standard_equipment_models(), EquipmentKind::Manifold);
    let (few, many) = (models.iter().min_by_key(|m| m.length_mm as i64).unwrap(), models.iter().max_by_key(|m| m.length_mm as i64).unwrap());
    let loops = |m: &cadcraft_doc::EquipmentModel| EquipmentParams::from_model(m, "C1", units).outlets as usize;
    assert_eq!(count(few) * loops(many), count(many) * loops(few), "as many tubes at the floor for each loop");
}

/// A fan coil has its water connections out of one end, more of them with four pipes; the same unit on refrigerant has none.
#[test]
fn a_fan_coil_has_its_pipes_at_its_end() {
    use cadcraft_doc::{EquipmentKind, EquipmentParams, HvacUnits, equipment_models_of, standard_equipment_models};
    for kind in [EquipmentKind::Cassette, EquipmentKind::Ducted, EquipmentKind::CeilingUnit] {
        let models = equipment_models_of(&standard_equipment_models(), kind);
        let out = |pipes: Option<bool>| {
            let m = models.iter().find(|m| m.water.map(|c| c.four_pipes) == pipes).unwrap();
            let mut d = Drawing::new_metric();
            d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
            let q = EquipmentParams { bottom_mm: Some(2500.0), ..EquipmentParams::from_model(m, "U1", HvacUnits::of(&d)) };
            d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
            let past = m.length_mm / 2.0 + 50.0;
            Scene::of_model(&d).tris.iter().filter(|t| t.p.iter().any(|p| p.x > past) && t.p.iter().all(|p| p.z > 2500.0)).count()
        };
        let (none, two, four) = (out(None), out(Some(false)), out(Some(true)));
        assert!(none < two && two < four, "{kind:?}: {none} {two} {four}");
    }
}

/// A swirl diffuser hangs under its duct as wide as it is; a transfer grille stands up, as high as its size says, with a face on each side of its door.
#[test]
fn a_transfer_grille_stands_and_a_swirl_diffuser_hangs() {
    use cadcraft_doc::{AirDirection, HvacUnits, TerminalKind, TerminalParams, standard_air_terminal_models};
    for m in standard_air_terminal_models().into_iter().filter(|m| matches!(m.kind, TerminalKind::Swirl | TerminalKind::Transfer)) {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let units = HvacUnits::of(&d);
        let p = TerminalParams { model: m.clone(), flow_m3h: 50.0, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: Some(100.0), units };
        d.add_air_terminal(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
        let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
        let (wide, deep, tall) = (hi.x - lo.x, hi.y - lo.y, hi.z - lo.z);
        assert!((wide - m.width_mm).abs() < 2.0 && (lo.z - 100.0).abs() < 2.0, "{}: {lo:?} {hi:?}", m.name);
        if m.kind == TerminalKind::Transfer {
            assert!((tall - m.depth_mm).abs() < 2.0 && lo.y < -20.0 && hi.y > 20.0 && deep < 100.0, "{}: {lo:?} {hi:?}", m.name);
        } else {
            assert!((deep - m.width_mm).abs() < 2.0 && tall < m.width_mm, "{}: {lo:?} {hi:?}", m.name);
        }
    }
}

/// Beside a wall, a call point goes to its face; a detector and a floor box stay where they are put, under the ceiling and on the floor.
#[test]
fn a_detector_and_a_floor_box_go_to_no_wall() {
    use cadcraft_doc::{DeviceKind, DeviceParams, HvacUnits, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let at = |kind: DeviceKind| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let wall = WallParams {
            style: standard_wall_styles().remove(0),
            path: vec![Vec2::ZERO, Vec2::new(4000.0, 0.0)],
            closed: false,
            bulges: Vec::new(),
            justification: WallJustification::Center,
            height: 2500.0,
            units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        d.add_wall(&Space::Model, Common::default(), wall).unwrap();
        let p = DeviceParams::new(kind, "X", HvacUnits::of(&d));
        let h = d.add_device(&Space::Model, Common::default(), &p, Vec2::new(2000.0, 300.0), 0.0).unwrap();
        let s = Scene::of_model(&d);
        let all: Vec<Vec3> = s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).collect();
        let mid = (all.iter().map(|p| p.y).fold(f64::MAX, f64::min) + all.iter().map(|p| p.y).fold(f64::MIN, f64::max)) / 2.0;
        (mid, all.iter().map(|p| p.z).fold(f64::MIN, f64::max), p.height_mm)
    };
    assert!(at(DeviceKind::ManualCallPoint).0 < 250.0);
    assert!((at(DeviceKind::WifiAccessPoint).0 - 300.0).abs() < 1.0 && at(DeviceKind::Camera).0 < 250.0);
    for kind in [DeviceKind::SmokeDetector, DeviceKind::HeatDetector, DeviceKind::Sprinkler, DeviceKind::FloorBox] {
        let (y, top, height) = at(kind);
        assert!((y - 300.0).abs() < 1.0 && (top - height).abs() < 10.0, "{kind:?}: {y} {top}");
    }
}

/// A cable lies in the tray it follows, at the height of that tray, and one beside it does not; a tray is open: nothing closes its top.
#[test]
fn a_cable_lies_in_the_tray_it_follows() {
    use cadcraft_doc::{CableParams, CableUsage, HvacUnits, TrunkingParams, TrunkingUsage};
    for usage in [TrunkingUsage::PerforatedTray, TrunkingUsage::WireTray] {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let u = HvacUnits::of(&d);
        let mut p = TrunkingParams::new(usage, u);
        p.level_mm = Some(3100.0);
        let top = 3100.0 + p.height_mm;
        let half = p.width_mm / 2.0;
        // Two lengths end to end, then nothing for the last metre of the cable.
        let trays = [(0.0, 2000.0), (2000.0, 4000.0)]
            .map(|(a, b)| d.add_trunking(&Space::Model, Common::default(), p.clone(), Vec2::new(a, 0.0), Vec2::new(b, 0.0)).unwrap());
        let mut cable = |y: f64| {
            let c = CableParams::new("C1", CableUsage::Power, u);
            d.add_cable(&Space::Model, Common::default(), c, Vec2::new(0.0, y), Vec2::new(5000.0, y)).unwrap()
        };
        let (inside, beside) = (cable(0.3 * half), cable(3.0 * half));
        let s = Scene::of_model(&d);
        let z = |h: cadcraft_doc::Handle, x: (f64, f64)| {
            let all: Vec<f64> = s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).filter(|p| p.x >= x.0 && p.x <= x.1).map(|p| p.z).collect();
            (all.iter().copied().fold(f64::MAX, f64::min), all.iter().copied().fold(f64::MIN, f64::max))
        };
        let (low, high) = z(inside, (0.0, 3900.0));
        assert!(low >= 3100.0 && high <= top, "{usage:?}: {low} {high}");
        assert!(z(inside, (4900.0, 5000.0)).1 < 3100.0 && z(beside, (0.0, 5000.0)).1 < 3100.0);
        let lid = s.tris.iter().filter(|t| trays.contains(&t.handle)).any(|t| {
            let mid = (t.p[0] + t.p[1] + t.p[2]) * (1.0 / 3.0);
            mid.z > 3100.0 + p.height_mm * 0.7 && mid.y.abs() < half * 0.8
        });
        assert!(!lid, "{usage:?} is closed");
    }
}

/// A vertical length of trunking stands on its symbol in plan: centred on its point, on one side of the wall line.
#[test]
fn a_vertical_length_of_trunking_stands_on_its_symbol() {
    use cadcraft_doc::{HvacUnits, TrunkingParams, TrunkingUsage};
    for usage in TrunkingUsage::ALL {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let p = TrunkingParams::new(usage, HvacUnits::of(&d));
        let (w, deep) = (p.width_mm, p.height_mm);
        let h = d.add_trunking_rise(&Space::Model, Common::default(), p, Vec2::new(1000.0, 500.0), 0.0, 900.0).unwrap();
        let s = Scene::of_model(&d);
        let all: Vec<Vec3> = s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).collect();
        assert!(!all.is_empty());
        let off = |p: &Vec3| (p.x - 1000.0).abs() > w / 2.0 + 1.0 || p.y < 499.0 || p.y > 501.0 + deep;
        assert!(!all.iter().any(off), "{usage:?} is off its symbol");
    }
}

/// A bigger water heater is higher, a manifold reaches every outlet the plan draws, and the heat pump that makes its water outdoors has its pipes behind it.
#[test]
fn hot_water_is_made_kept_and_shared_out_as_its_objects_say() {
    use cadcraft_doc::{
        EquipmentKind, EquipmentParams, HvacUnits, PartKind, PartParams, SanitaryKind, SanitaryParams, equipment_models_of,
        standard_equipment_models, standard_part_models,
    };
    let units = HvacUnits { mm_per_unit: 1.0 };
    let seen = |add: &dyn Fn(&mut Drawing)| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        add(&mut d);
        Scene::of_model(&d)
    };
    let heater = |litres: f64| {
        let mut f = SanitaryParams::new(SanitaryKind::WaterHeater, units);
        f.set_volume(Some(litres));
        seen(&|d| {
            d.add_sanitary(&Space::Model, Common::default(), &f, Vec2::ZERO, 0.0).unwrap();
        })
        .bounds()
        .unwrap()
        .1
        .z
    };
    assert!(heater(30.0) < heater(100.0) && heater(100.0) < heater(300.0));
    for m in standard_part_models().iter().filter(|m| m.kind == PartKind::Manifold) {
        let p = m.params("C1", units);
        let s = seen(&|d| {
            d.add_part(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
        });
        let end = p.width_mm * 1.9;
        for k in 0..p.outlets {
            let x = p.length_mm * ((f64::from(k) + 0.5) / f64::from(p.outlets) - 0.5);
            let near = |q: &Vec3| q.y > end && (q.x - x).abs() < p.length_mm / f64::from(p.outlets) / 2.0;
            assert!(s.tris.iter().flat_map(|t| t.p).any(|q| near(&q)), "{}: outlet {k}", m.name);
        }
    }
    let foot = |kind: PartKind| {
        let s = seen(&|d| {
            d.add_part(&Space::Model, Common::default(), &PartParams::new(kind, "P", units), Vec2::ZERO, 0.0).unwrap();
        });
        s.bounds().unwrap().0.z
    };
    assert!(foot(PartKind::Boiler).abs() < 1.0 && foot(PartKind::Tank).abs() < 1.0 && foot(PartKind::IsolationValve) > 1000.0);
    let behind = |kind: EquipmentKind| {
        let models = equipment_models_of(&standard_equipment_models(), kind);
        let s = seen(&|d| {
            d.add_equipment(&Space::Model, Common::default(), &EquipmentParams::from_model(&models[0], "PAC", units), Vec2::ZERO, 0.0).unwrap();
        });
        s.bounds().unwrap().1.y - models[0].width_mm / 2.0
    };
    assert!(behind(EquipmentKind::HeatPumpMonobloc) > behind(EquipmentKind::HeatPumpSplit) + 50.0);
}

/// Where a tray ends on the side of another, that side is open as wide as it, and the other side is whole.
#[test]
fn a_tray_is_open_where_a_branch_comes_in() {
    use cadcraft_doc::{HvacUnits, TrunkingParams, TrunkingUsage};
    for usage in [TrunkingUsage::PerforatedTray, TrunkingUsage::WireTray] {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let mut p = TrunkingParams::new(usage, HvacUnits::of(&d));
        p.level_mm = Some(1000.0);
        let (half, up) = (p.width_mm / 2.0, 1000.0 + p.height_mm * 0.9);
        let mut lay = |a: Vec2, b: Vec2| d.add_trunking(&Space::Model, Common::default(), p.clone(), a, b).unwrap();
        let main = lay(Vec2::ZERO, Vec2::new(4000.0, 0.0));
        lay(Vec2::new(2000.0, half), Vec2::new(2000.0, 1500.0));
        let s = Scene::of_model(&d);
        // Whether the top of a side passes at `x`.
        let shut = |x: f64, left: bool| {
            s.tris.iter().filter(|t| t.handle == main && t.p.iter().any(|q| q.z > up && (q.y > 0.0) == left)).any(|t| {
                let (lo, hi) = t.p.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.x), hi.max(q.x)));
                lo <= x && x <= hi
            })
        };
        assert!(!shut(2000.0, true) && shut(2000.0, false) && shut(1000.0, true) && shut(3000.0, true), "{usage:?}");
    }
}

/// Every model of a heater is drawn at its size, its back no further than the wall it is on; one on water has its pipes out of its end, an electric one has not.
#[test]
fn heaters_are_drawn_at_their_size() {
    use cadcraft_doc::{EquipmentParams, HvacUnits, standard_equipment_models};
    let units = HvacUnits { mm_per_unit: 1.0 };
    let heaters: Vec<_> = standard_equipment_models().into_iter().filter(|m| m.kind.is_heater()).collect();
    assert!(!heaters.is_empty());
    for m in heaters {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let q = EquipmentParams { bottom_mm: Some(500.0), ..EquipmentParams::from_model(&m, "R", units) };
        d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
        let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
        assert!((lo.x + m.length_mm / 2.0).abs() < 15.0 && lo.y > -m.width_mm / 2.0 - 15.0, "{}: {lo:?}", m.name);
        assert!(hi.z >= 499.0 + m.height_mm && hi.z < 700.0 + m.height_mm, "{}: {hi:?}", m.name);
        assert_eq!(hi.x > m.length_mm / 2.0 + 30.0, m.electric_kw.is_none(), "{}: {hi:?}", m.name);
    }
}

/// What is made for a wheelchair or for many is so in 3D: room for the knees under the basin, a shower without a step, a tap for each place, a fountain on the floor.
#[test]
fn shared_fixtures_are_drawn_for_their_use() {
    use cadcraft_doc::{HvacUnits, SanitaryKind, SanitaryParams};
    let points = |kind: SanitaryKind, width: Option<f64>| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let mut f = SanitaryParams::new(kind, HvacUnits { mm_per_unit: 1.0 });
        f.width_mm = width.unwrap_or(f.width_mm);
        let depth = f.depth_mm;
        d.add_sanitary(&Space::Model, Common::default(), &f, Vec2::ZERO, 0.0).unwrap();
        (depth, Scene::of_model(&d).tris.iter().flat_map(|t| t.p).collect::<Vec<Vec3>>())
    };
    let (depth, basin) = points(SanitaryKind::BasinAccessible, None);
    assert!(basin.iter().filter(|p| p.y < -depth / 2.0).all(|p| p.z > 650.0));
    let (depth, shower) = points(SanitaryKind::ShowerAccessible, None);
    assert!(shower.iter().filter(|p| p.y < -depth * 0.95).all(|p| p.z < 20.0));
    let low = |p: &[Vec3]| p.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    assert!(low(&points(SanitaryKind::WaterFountain, None).1).abs() < 1.0);
    let sizes = [1200.0, 2400.0].map(|w| points(SanitaryKind::BasinCollective, Some(w)).1.len());
    assert!(sizes[0] < sizes[1]);
}

/// Away from any wall, a camera looks the way its symbol does.
#[test]
fn a_camera_looks_as_on_the_plan() {
    use cadcraft_doc::{DeviceKind, DeviceParams, HvacUnits};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let p = DeviceParams::new(DeviceKind::Camera, "CAM", HvacUnits { mm_per_unit: 1.0 });
    d.add_device(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
    let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
    assert!(-lo.y > 100.0 && hi.y < 50.0, "{lo:?} {hi:?}");
}

/// A round concrete column is round: nothing of it in the corners of the square around it.
#[test]
fn a_round_column_has_no_corners() {
    use cadcraft_doc::{HvacUnits, StructParams};
    let far = |section: &str| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let p = StructParams::column_of("P1", section.to_string(), HvacUnits { mm_per_unit: 1.0 });
        d.add_column(&Space::Model, Common::default(), p, Vec2::ZERO, 0.0).unwrap();
        Scene::of_model(&d).tris.iter().flat_map(|t| t.p).map(|p| p.x.hypot(p.y)).fold(0.0, f64::max)
    };
    assert!(far("BA \u{d8}400") < 201.0 && far("BA 400x400") > 250.0);
}

/// A slab with a slope falls the way it says, from its elevation, as thick all along.
#[test]
fn a_sloping_slab_falls_from_its_highest_edge() {
    use cadcraft_doc::{HvacUnits, SlabKind, SlabParams};
    // Its edge goes on down the slope past the walls' outline.
    for (overhang, tops) in [(0.0, [(0.0, 3000.0), (4000.0, 2600.0)]), (500.0, [(-500.0, 3050.0), (4500.0, 2550.0)])] {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let outline = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        let mut p = SlabParams::new("T", SlabKind::Roof, outline, HvacUnits { mm_per_unit: 1.0 });
        (p.thickness_mm, p.elevation_mm, p.slope_pct, p.slope_direction_deg, p.overhang_mm) = (200.0, 3000.0, 10.0, 0.0, overhang);
        d.add_slab(&Space::Model, Common::default(), p).unwrap();
        let s = Scene::of_model(&d);
        let ends = |x: f64| {
            let z = || s.tris.iter().flat_map(|t| t.p).chain(s.segs.iter().flat_map(|g| [g.a, g.b])).filter(|p| (p.x - x).abs() < 1.0).map(|p| p.z);
            (z().fold(f64::MAX, f64::min), z().fold(f64::MIN, f64::max))
        };
        for (x, top) in tops {
            let (low, high) = ends(x);
            assert!((high - top).abs() < 1.0 && (high - low - 200.0).abs() < 1.0, "{x}: {low} {high}");
        }
    }
}

/// A floor drawn to the outer face of the walls stands just behind it, whichever way its outline turns: the wall of the storey below is in front.
#[test]
fn the_edge_of_a_floor_stands_behind_the_face_of_the_walls() {
    use cadcraft_doc::{HvacUnits, SlabKind, SlabParams};
    let ring = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 1500.0), (2000.0, 1500.0), (2000.0, 3000.0), (0.0, 3000.0)].map(|(x, y)| Vec2::new(x, y));
    for outline in [ring.to_vec(), ring.iter().rev().copied().collect()] {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        d.add_slab(&Space::Model, Common::default(), SlabParams::new("T", SlabKind::Floor, outline, HvacUnits { mm_per_unit: 1.0 })).unwrap();
        let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
        let back = [lo.x, lo.y, 4000.0 - hi.x, 3000.0 - hi.y];
        assert!(back.iter().all(|b| (0.5..50.0).contains(b)), "{back:?}");
    }
}

/// A glazed partition is glass over its sill and wall under it; the same wall with no glass has none.
#[test]
fn a_glazed_partition_is_glass_over_its_sill() {
    use cadcraft_doc::{WallJustification, WallParams, WallUnits, standard_wall_styles};
    let glass = |pick: &dyn Fn(Option<f64>) -> bool| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let style = standard_wall_styles().into_iter().find(|s| pick(s.glazed_above_mm)).unwrap();
        let sill = style.glazed_above_mm;
        let wall = WallParams {
            style,
            path: vec![Vec2::ZERO, Vec2::new(4000.0, 0.0)],
            closed: false,
            bulges: Vec::new(),
            justification: WallJustification::Center,
            height: 2500.0,
            units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        d.add_wall(&Space::Model, Common::default(), wall).unwrap();
        let s = Scene::of_model(&d);
        let low = s.tris.iter().filter(|t| t.finish == crate::finish::GLASS_FINISH).flat_map(|t| t.p).map(|p| p.z).reduce(f64::min);
        (sill, low, s.bounds().unwrap().1.z)
    };
    let (sill, low, top) = glass(&|g| g.is_some_and(|g| g > 0.0));
    assert!(low.unwrap() > sill.unwrap() && low.unwrap() < sill.unwrap() + 100.0 && (top - 2500.0).abs() < 1.0);
    assert!(glass(&|g| g == Some(0.0)).1.unwrap() < 100.0);
    assert!(glass(&|g| g.is_none()).1.is_none());
}

/// A duct cut on the slant is shorter on the side the plan has shorter, and a reducer whose corners were moved by hand has them where the plan has them.
#[test]
fn a_duct_has_its_slanted_ends_and_its_reducer_set_by_hand() {
    use cadcraft_doc::{DuctParams, DuctReducer, HvacUnits, ReducerShape};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let duct = DuctParams::of_size(400.0, Some(200.0), HvacUnits::of(&d)).unwrap();
    let seen = |p: DuctParams| {
        let mut d = d.clone();
        d.add_duct(&Space::Model, Common::default(), p, Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
        Scene::of_model(&d).tris.iter().flat_map(|t| t.p).collect::<Vec<_>>()
    };
    let cut = seen(DuctParams { cut_deg: [45.0, -30.0], ..duct.clone() });
    let side = |y: f64| {
        let x = || cut.iter().filter(|p| (p.y - y).abs() < 0.1).map(|p| p.x);
        (x().fold(f64::MAX, f64::min), x().fold(f64::MIN, f64::max))
    };
    let (left, right) = (side(200.0), side(-200.0));
    assert!((left.0 - right.0 - 400.0).abs() < 1.0 && right.0.abs() < 1.0, "{left:?} {right:?}");
    assert!((left.1 - right.1 - 400.0 * 30.0_f64.to_radians().tan()).abs() < 1.0 && (left.1 - 4000.0).abs() < 1.0, "{left:?} {right:?}");
    for at_end in [false, true] {
        let shape = ReducerShape { near_mm: [0.0, 100.0], far_mm: [500.0, 700.0], near_across_mm: [40.0, 0.0], far_across_mm: [0.0, 0.0] };
        let reducer = Some(DuctReducer { from_mm: 600.0, at_end, across_mm: 0.0, from_size: None });
        let p = DuctParams { reducer, reducer_shape: Some(shape), length: 4000.0, ..duct.clone() };
        let corners = p.reducer_corners().unwrap();
        let all = seen(p);
        for c in corners {
            assert!(all.iter().any(|q| (q.x - c.x).hypot(q.y - c.y) < 3.0), "{at_end} {c:?}");
        }
    }
}

/// The supports of a run are under it and beside it, up to the storey above; a run without any draws none.
#[test]
fn supports_hold_their_run_from_the_storey_above() {
    use cadcraft_doc::{HvacUnits, RunSupports, SupportKind, TrunkingParams, TrunkingUsage};
    let shown = |kind: Option<SupportKind>| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let mut p = TrunkingParams::new(TrunkingUsage::PerforatedTray, HvacUnits::of(&d));
        p.level_mm = Some(2000.0);
        let h = d.add_trunking(&Space::Model, Common::default(), p.clone(), Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
        d.set_run_supports(h, kind.map(|kind| RunSupports { kind, ..Default::default() })).unwrap();
        let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
        (lo, hi, p)
    };
    let (bare_lo, bare_hi, p) = shown(None);
    let (lo, hi, _) = shown(Some(SupportKind::Trapeze));
    assert!(lo.z < bare_lo.z && hi.z > bare_hi.z + 100.0 && hi.y > bare_hi.y && lo.y < bare_lo.y, "{lo:?} {hi:?}");
    let (lo, hi, _) = shown(Some(SupportKind::Clamp));
    assert!(hi.z > bare_hi.z + 100.0 && hi.y < p.width_mm / 2.0 + 20.0 && lo.x >= bare_lo.x, "{lo:?} {hi:?}");
    // A frame stands on the floor, its posts beside the run and lower than a hung support.
    let (lo, hi, _) = shown(Some(SupportKind::Feet));
    assert!(lo.z.abs() < 1.0 && hi.z < bare_hi.z + 200.0 && hi.y > bare_hi.y && lo.y < bare_lo.y, "{lo:?} {hi:?}");
    // A bracket has no rod, and reaches the wall on one side only.
    let (lo, hi, _) = shown(Some(SupportKind::Bracket));
    let beyond = [hi.y - bare_hi.y, bare_lo.y - lo.y];
    assert!(lo.z < bare_lo.z && hi.z <= bare_hi.z + 40.0 && beyond.iter().filter(|b| **b > 10.0).count() == 1, "{lo:?} {hi:?}");
}

/// A lift goes from its pit to the slab over it, stays in its shaft and has a door at each floor served, where the levels of the drawing are.
#[test]
fn a_lift_fills_its_shaft_and_opens_on_every_floor() {
    use cadcraft_doc::{ElevatorParams, HvacUnits, Level};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    for (name, z) in [("Ground", 0.0), ("First", 3500.0), ("Second", 6300.0)] {
        d.add_level(Level::new(name, z, 2800.0)).unwrap();
    }
    let p = ElevatorParams { travel_mm: 6300.0, stops: 3, ..ElevatorParams::new("L", 630.0, HvacUnits::of(&d)) };
    let (low, high) = p.shaft_span_mm();
    let [shaft, _] = p.plan_mm();
    let doors = |p: &ElevatorParams| {
        let mut d = d.clone();
        d.add_elevator(&Space::Model, Common::default(), p, Vec2::ZERO, 0.0).unwrap();
        let s = Scene::of_model(&d);
        let (lo, hi) = s.bounds().unwrap();
        assert!((lo.z - low).abs() < 1.0 && (hi.z - high).abs() < 1.0, "{lo:?} {hi:?}");
        assert!(lo.x >= shaft.0.x - 1.0 && hi.x <= shaft.1.x + 1.0 && lo.y >= shaft.0.y - 1.0 && hi.y <= shaft.1.y + 1.0, "{lo:?} {hi:?}");
        // The sills of the leaves on the inner face of the shaft.
        let leaf = |q: &&Vec3| q.x.abs() < 1.0 && q.y.abs() < p.door_mm / 2.0;
        let mut z: Vec<i64> = s
            .tris
            .iter()
            .filter(|t| t.finish == crate::finish::of("chrome"))
            .flat_map(|t| t.p.iter().filter(leaf).map(|q| q.z.round() as i64).collect::<Vec<_>>())
            .collect();
        z.sort_unstable();
        z.dedup();
        z
    };
    let tops = |floors: [i64; 3]| {
        let mut z: Vec<i64> = floors.iter().flat_map(|f| [*f, f + p.door_height_mm as i64]).collect();
        z.sort_unstable();
        z
    };
    assert_eq!(doors(&p), tops([0, 3500, 6300]));
    // Two floors only for three levels: at both ends of its way.
    assert_eq!(doors(&ElevatorParams { stops: 2, ..p.clone() }).len(), 4);
}

/// The isometric view of a network is a drawing on the plan: the 3D view stays as it was without it.
#[test]
fn an_isometric_view_stands_in_no_scene() {
    use cadcraft_doc::{DuctParams, HvacUnits, IsoViewParams};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let units = HvacUnits::of(&d);
    let duct = DuctParams { level_mm: Some(2500.0), ..DuctParams::of_size(400.0, Some(200.0), units).unwrap() };
    let h = d.add_duct(&Space::Model, Common::default(), duct, Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
    let seen = |d: &Drawing| {
        let s = Scene::of_model(d);
        (s.bounds(), s.tris.len(), s.segs.len())
    };
    let bare = seen(&d);
    d.add_iso_view(&Space::Model, Common::default(), &IsoViewParams::new(&[h], true, units), Vec2::new(20000.0, 20000.0)).unwrap();
    assert_eq!(seen(&d), bare);
}

/// The connections of an air unit are at the height of their ducts, and as wide: each duct starts on its own.
#[test]
fn the_connections_of_an_air_unit_meet_their_ducts() {
    use cadcraft_doc::{AhuParams, AirDirection, DuctParams, HvacUnits, RawTag};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let units = HvacUnits::of(&d);
    let text = r#"{"name":"A","kind":"doubleFlow","ports":[],"widthMm":2000,"depthMm":1000,"flowM3h":null,"pressurePa":null,"labelHeightMm":100,"bottomMm":2500,"units":{"mmPerUnit":1}}"#;
    let tags = [(1001, cadcraft_doc::AHU_APP), (1000, "AHU1"), (1000, text)].map(|(code, t)| RawTag { code, value: t.into() });
    let unit = AhuParams::from_xdata(&tags).unwrap();
    let tips: Vec<(AirDirection, Vec2)> = unit.roles().into_iter().zip(unit.port_tips().into_iter().map(|t| t.0)).collect();
    let h = d.add_ahu(&Space::Model, Common::default(), &unit, Vec2::ZERO, 0.0).unwrap();
    let wanted = [(AirDirection::Supply, 200.0, 2750.0), (AirDirection::Extract, 160.0, 2520.0)];
    for (air, wide, low) in wanted {
        let at = tips.iter().find(|t| t.0 == air).unwrap().1;
        let duct = DuctParams { level_mm: Some(low), air, ..DuctParams::of_size(wide, None, units).unwrap() };
        d.add_duct(&Space::Model, Common::default(), duct, at, at + Vec2::new(3000.0, 0.0)).unwrap();
    }
    let s = Scene::of_model(&d);
    for (air, wide, low) in wanted {
        let tip = tips.iter().find(|t| t.0 == air).unwrap().1;
        let zs = || s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).filter(|p| (p.x - tip.x).abs() < 1.0 && p.y * tip.y > 0.0).map(|p| p.z);
        let (lo, hi) = zs().fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
        assert!((lo - low).abs() < 2.0 && (hi - low - wide).abs() < 2.0, "{air:?}: {lo} to {hi}");
    }
}

/// The top of a slab is of the material of its top layer, in the drawing's own finish when that is one of it; a finish of its own comes first.
#[test]
fn the_top_of_a_slab_is_its_top_layer() {
    use crate::finish::{Place, of, with_finish};
    use cadcraft_doc::{HvacUnits, SlabKind, SlabParams};
    let outline = vec![Vec2::ZERO, Vec2::new(4000.0, 0.0), Vec2::new(4000.0, 3000.0), Vec2::new(0.0, 3000.0)];
    let top = |face: Option<&str>, usual: Option<&str>, own: Option<&str>| {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        d.finishes.extend(usual.map(|u| ("flatRoof".to_string(), u.to_string())));
        let mut p = SlabParams::new("T", SlabKind::Roof, outline.clone(), HvacUnits { mm_per_unit: 1.0 });
        p.pattern = face.unwrap_or(&p.pattern).to_string();
        let h = d.add_slab(&Space::Model, Common::default(), p).unwrap();
        if let Some(o) = own {
            d.modify_entity(h, |e| e.common.xdata = with_finish(&e.common.xdata, Place::FlatRoof, Some(o))).unwrap();
        }
        let s = Scene::of_model(&d);
        let high = s.tris.iter().flat_map(|t| t.p).map(|p| p.z).fold(f64::MIN, f64::max);
        s.tris.iter().find(|t| t.p.iter().all(|p| p.z == high)).unwrap().finish
    };
    assert_eq!(top(None, Some("greenRoof"), None), of("greenRoof"), "nothing says its layer: the drawing's");
    assert_eq!(top(Some("GRAVEL"), Some("greenRoof"), None), of("gravel"));
    assert_eq!(top(Some("STRIPS"), Some("epdm"), None), of("epdm"));
    assert_eq!(top(Some("GRAVEL"), None, Some("epdm")), of("epdm"));
}

/// A round duct that ends over a diffuser bends down onto its neck, from either of its ends, and leaves nothing beyond it.
#[test]
fn a_duct_bends_down_to_its_diffuser() {
    use cadcraft_doc::{AirDirection, DuctParams, HvacUnits, TerminalKind, TerminalParams, standard_air_terminal_models};
    let model = standard_air_terminal_models().into_iter().find(|m| m.kind == TerminalKind::SquareCeiling).unwrap();
    for (flexible, low, from_it) in [(true, 2600.0, false), (false, 2600.0, true), (true, 3000.0, true), (false, 3000.0, false)] {
        let mut d = Drawing::new_metric();
        d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
        let units = HvacUnits::of(&d);
        let wide = model.neck_mm;
        let duct = DuctParams { level_mm: Some(low), flexible, ..DuctParams::of_size(wide, None, units).unwrap() };
        let t = TerminalParams { model: model.clone(), flow_m3h: 50.0, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: Some(2500.0), units };
        d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::ZERO, 0.0).unwrap();
        let far = Vec2::new(-2000.0, 0.0);
        let (a, b) = if from_it { (Vec2::ZERO, far) } else { (far, Vec2::ZERO) };
        let h = d.add_duct(&Space::Model, Common::default(), duct, a, b).unwrap();
        let s = Scene::of_model(&d);
        let points = || s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p);
        let foot = points().map(|p| p.z).fold(f64::MAX, f64::min);
        assert!(foot > 2500.0 && foot < 2600.0, "on the neck: {foot}");
        assert!(points().filter(|p| p.z < foot + 5.0).all(|p| p.x.hypot(p.y) < wide * 0.6), "not over the neck");
        assert!(points().all(|p| p.x < wide * 0.6 && p.y.abs() < wide * 0.6), "beyond the diffuser");
        assert!(points().any(|p| p.x < -1990.0 && p.z > low + wide * 0.9), "its other end moved");
    }
}

/// The units of a cold room fill the size of their model, whatever their number of fans.
#[test]
fn cold_room_units_are_drawn_at_their_size() {
    use cadcraft_doc::{EquipmentKind, EquipmentParams, HvacUnits, equipment_models_of, standard_equipment_models};
    for kind in [EquipmentKind::CondensingUnit, EquipmentKind::UnitCooler] {
        for m in equipment_models_of(&standard_equipment_models(), kind) {
            let mut d = Drawing::new_metric();
            d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
            let q = EquipmentParams { bottom_mm: Some(1000.0), ..EquipmentParams::from_model(&m, "E1", HvacUnits::of(&d)) };
            d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
            let (lo, hi) = Scene::of_model(&d).bounds().unwrap();
            let off = [hi.x - lo.x - m.length_mm, hi.y - lo.y - m.width_mm, hi.z - lo.z - m.height_mm, lo.z - 1000.0];
            assert!(off.iter().all(|v| v.abs() < 5.0), "{}: {lo:?} {hi:?}", m.name);
        }
    }
}

/// Each door has its own shape, a garage door open goes up under the ceiling, and a shutter stands outside and covers more the more it is shut.
#[test]
fn doors_and_shutters_follow_what_the_plan_says() {
    use cadcraft_doc::{OpeningKind, OpeningParams, OpeningStyle as S, ShutterKind, WallUnits};
    let drawn = |kind: OpeningKind, change: &dyn Fn(&mut OpeningParams)| {
        let mut d = Drawing::new_metric();
        let mut p = OpeningParams::new(kind, WallUnits { mm_per_unit: 1.0, metric_patterns: true });
        change(&mut p);
        d.add_opening(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
        Scene::of_model(&d)
    };
    let low = |s: &Scene| s.tris.iter().filter(|t| t.p.iter().all(|p| p.z < 100.0)).count();
    for style in [S::Roller, S::Sectional, S::TiltingFlush] {
        let at = |open: f64| drawn(OpeningKind::Door, &|p| (p.style, p.open_deg) = (style, Some(open)));
        assert!(low(&at(0.0)) > low(&at(100.0)), "{style:?}");
    }
    // The door on a face of the wall stands out of it, not inside it.
    let deep = |style: S| drawn(OpeningKind::Door, &|p| p.style = style).bounds().map_or(0.0, |(lo, hi)| hi.y.max(-lo.y));
    let wall = OpeningParams::new(OpeningKind::Door, WallUnits { mm_per_unit: 1.0, metric_patterns: true });
    assert!(deep(S::SurfaceSliding) > (wall.left_mm - wall.right_mm) / 2.0 + 20.0);
    for style in [S::SurfaceSliding, S::SwingBoth, S::Strip, S::SectionalSide] {
        assert!(!drawn(OpeningKind::Door, &|p| p.style = style).tris.is_empty(), "{style:?}");
    }
    // The thick leaf of a cold room is not one of wood, and the strips of a curtain do not lie flat in one sheet.
    let wood = |s: &Scene| s.tris.iter().filter(|t| t.finish == crate::finish::of("wood")).count();
    assert!(wood(&drawn(OpeningKind::Door, &|_| ())) > 0);
    assert_eq!(wood(&drawn(OpeningKind::Door, &|p| p.leaf_mm = Some(80.0))), 0);
    let strips = drawn(OpeningKind::Door, &|p| p.style = S::Strip);
    let glass: Vec<f64> = strips.tris.iter().filter(|t| t.finish == crate::finish::GLASS_FINISH).map(|t| t.p[0].y).collect();
    assert!(glass.iter().any(|y| *y > 0.0) && glass.iter().any(|y| *y < 0.0));
    let plain = drawn(OpeningKind::Window, &|p| p.style = S::Fixed).tris.len();
    for kind in ShutterKind::ALL {
        let at = |open: f64| drawn(OpeningKind::Window, &|p| (p.style, p.shutter, p.shutter_open) = (S::Fixed, Some(kind), Some(open)));
        let (shut, open) = (at(0.0), at(100.0));
        assert!(open.tris.len() > plain, "{kind:?}");
        // Some of it stands out of the wall, on one side only: the outside.
        let deep = |shutter: Option<ShutterKind>| {
            let s = drawn(OpeningKind::Window, &|p| {
                (p.style, p.shutter, p.shutter_open, p.flashing_mm, p.sill_kind) = (S::Fixed, shutter, Some(0.0), 0.0, Some(cadcraft_doc::SillKind::None));
            });
            s.bounds().map_or(0.0, |(lo, hi)| hi.y.max(-lo.y))
        };
        assert!(deep(Some(kind)) > deep(None) + 1.0, "{kind:?}: {} {}", deep(Some(kind)), deep(None));
        // The middle of the opening is covered when shut, not when open.
        let covers = |s: &Scene| s.tris.iter().filter(|t| t.finish != crate::finish::GLASS_FINISH && t.p.iter().any(|p| p.x < -1.0) && t.p.iter().any(|p| p.x > 1.0)).count();
        assert!(covers(&shut) >= covers(&open), "{kind:?}: {} {}", covers(&shut), covers(&open));
    }
}

#[test]
fn special_plasterboard_shows_its_colour_on_its_own_side() {
    use cadcraft_doc::{Board, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut style = standard_wall_styles().into_iter().find(|s| s.components.first().is_some_and(|c| c.name == "Plasterboard")).unwrap();
    style.components.first_mut().unwrap().board = Some(Board::FireResistant);
    style.components.last_mut().unwrap().board = None;
    let mut d = Drawing::new_metric();
    let w = WallParams {
        // Anticlockwise: the first layer is on the left, inside the room.
        path: [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(),
        closed: true,
        bulges: Vec::new(),
        height: 2500.0,
        justification: WallJustification::Center,
        style,
        joints: Default::default(),
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), w).unwrap();
    let s = Scene::of_model(&d);
    let pink = crate::finish::of("boardPink");
    assert!(pink != 0);
    let inside = |p: cadcraft_geom::Vec3| p.x > 0.0 && p.x < 4000.0 && p.y > 0.0 && p.y < 3000.0;
    let faces: Vec<_> = s.tris.iter().filter(|t| t.finish == pink).collect();
    // Not one of them wholly outside the room (a mitre's hidden face may straddle the wall).
    assert!(!faces.is_empty() && faces.iter().all(|t| t.p.iter().any(|p| inside(*p))), "inside the room only: {}", faces.len());
}

#[test]
fn a_cable_comes_down_to_the_unit_it_stops_over() {
    use cadcraft_doc::{CableParams, CableUsage, EquipmentKind, EquipmentParams, HvacUnits, standard_equipment_models};
    let mut d = Drawing::new_metric();
    let u = HvacUnits::of(&d);
    let m = standard_equipment_models().into_iter().find(|m| m.kind == EquipmentKind::VrfOutdoor).unwrap();
    let mut q = EquipmentParams::from_model(&m, "GE1", u);
    q.height_mm = 1200.0;
    d.add_equipment(&Space::Model, Common::default(), &q, Vec2::new(5000.0, 0.0), 0.0).unwrap();
    let mut cable = |from: f64, to: f64| {
        let c = CableParams::new("C1", CableUsage::Power, u);
        d.add_cable(&Space::Model, Common::default(), c, Vec2::new(from, 0.0), Vec2::new(to, 0.0)).unwrap()
    };
    let (feeds, passes) = (cable(0.0, 5000.0), cable(0.0, 2000.0));
    let to_heater = cable(9000.0, 12000.0);
    let to_shutter = cable(20000.0, 22000.0);
    {
        use cadcraft_doc::{OpeningKind, OpeningParams, ShutterKind, WallJustification, WallParams, WallUnits, standard_wall_styles};
        let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
        let wall = WallParams {
            style: standard_wall_styles().remove(0),
            path: vec![Vec2::new(21000.0, 0.0), Vec2::new(24000.0, 0.0)],
            closed: false,
            bulges: Vec::new(),
            justification: WallJustification::Center,
            height: 2800.0,
            units,
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        d.add_wall(&Space::Model, Common::default(), wall).unwrap();
        let mut window = OpeningParams::new(OpeningKind::Window, units);
        window.shutter = Some(ShutterKind::RollerLintel);
        d.add_opening(&Space::Model, Common::default(), &window, Vec2::new(22000.0, 0.0), 0.0).unwrap();
    }
    let heater = cadcraft_doc::SanitaryParams::new(cadcraft_doc::SanitaryKind::WaterHeater, u);
    d.add_sanitary(&Space::Model, Common::default(), &heater, Vec2::new(12000.0, 0.0), 0.0).unwrap();
    let s = Scene::of_model(&d);
    let low = |h| s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).map(|p| p.z).fold(f64::MAX, f64::min);
    assert!(low(feeds) < low(passes) - 500.0, "{} {}", low(feeds), low(passes));
    assert!(low(to_shutter) < low(passes) - 50.0, "down to the shutter box: {}", low(to_shutter));
    assert!(low(to_heater) < low(passes) - 500.0, "down to the water heater: {}", low(to_heater));
}

#[test]
fn a_cable_that_stops_by_the_side_of_a_board_goes_to_it() {
    use cadcraft_doc::{CableParams, CableUsage, DeviceKind, DeviceParams, HvacUnits};
    let mut d = Drawing::new_metric();
    let u = HvacUnits::of(&d);
    let board = DeviceParams::new(DeviceKind::Panel, "TD1", u);
    d.add_device(&Space::Model, Common::default(), &board, Vec2::ZERO, 0.0).unwrap();
    let mut cable = |end: f64| {
        let c = CableParams::new("C1", CableUsage::Power, u);
        d.add_cable(&Space::Model, Common::default(), c, Vec2::new(end, -2000.0), Vec2::new(end, -200.0)).unwrap()
    };
    let (by, away) = (cable(250.0), cable(1500.0));
    let s = Scene::of_model(&d);
    let low = |h| s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).map(|p| p.z).fold(f64::MAX, f64::min);
    assert!(low(by) < low(away) - 500.0, "{} {}", low(by), low(away));
}

#[test]
fn a_raised_length_of_pipe_comes_down_to_the_next_ones() {
    use cadcraft_doc::{HvacUnits, PipeParams, PipeService};
    let mut d = Drawing::new_metric();
    let u = HvacUnits::of(&d);
    let mut pipe = |from: f64, to: f64, level: f64| {
        let p = PipeParams { level_mm: Some(level), ..PipeParams::new(PipeService::ColdWater, 25.0, u) };
        d.add_pipe(&Space::Model, Common::default(), p, Vec2::new(from, 0.0), Vec2::new(to, 0.0)).unwrap()
    };
    pipe(0.0, 2000.0, 2500.0);
    let raised = pipe(2000.0, 5000.0, 2700.0);
    // Further on, past a fitting.
    pipe(5300.0, 7000.0, 2500.0);
    let s = Scene::of_model(&d);
    let low = |from: f64, to: f64| {
        let at = s.tris.iter().filter(|t| t.handle == raised).flat_map(|t| t.p).filter(|p| p.x >= from && p.x <= to);
        at.map(|p| p.z).fold(f64::MAX, f64::min)
    };
    let middle = low(2400.0, 4600.0);
    assert!(low(1900.0, 2050.0) < middle - 150.0 && low(4950.0, 5100.0) < middle - 150.0, "both ends come down");
}

#[test]
fn a_floor_slab_switched_off_leaves_no_floor_to_hide_the_ceiling() {
    use cadcraft_doc::{HvacUnits, SlabKind, SlabParams, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::new_metric();
    let outline = vec![Vec2::ZERO, Vec2::new(4000.0, 0.0), Vec2::new(4000.0, 3000.0), Vec2::new(0.0, 3000.0)];
    let wall = WallParams {
        style: standard_wall_styles().remove(0),
        path: outline.clone(),
        closed: true,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2800.0,
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let slab = d.add_slab(&Space::Model, Common::default(), SlabParams::new("D1", SlabKind::Floor, outline, HvacUnits { mm_per_unit: 1.0 })).unwrap();
    assert!(!Scene::of_model(&d).floors.is_empty());
    d.model.modify(slab, |e| e.common.visible = false);
    assert!(Scene::of_model(&d).floors.is_empty());
}

#[test]
fn a_room_given_finishes_of_its_own_keeps_them_to_itself() {
    use crate::finish::{Place, of, with_finish};
    use cadcraft_doc::{HvacUnits, RoomUse, SlabKind, SlabParams, SpaceParams, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::new_metric();
    // One wall runs past two rooms, over one floor slab.
    let wall = WallParams {
        style: standard_wall_styles().remove(0),
        path: vec![Vec2::ZERO, Vec2::new(8000.0, 0.0)],
        closed: false,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2800.0,
        units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let rect = |x0: f64, x1: f64| vec![Vec2::new(x0, 150.0), Vec2::new(x1, 150.0), Vec2::new(x1, 3000.0), Vec2::new(x0, 3000.0)];
    d.add_slab(&Space::Model, Common::default(), SlabParams::new("D1", SlabKind::Floor, rect(0.0, 8000.0), HvacUnits { mm_per_unit: 1.0 })).unwrap();
    let room = SpaceParams {
        name: "A".into(),
        room: RoomUse::Office,
        occupants: 1,
        collective: true,
        flow_m3h: None,
        outline: rect(0.0, 4000.0),
        void_height_mm: None,
        label_height_mm: 250.0,
        label_at: None,
        units: HvacUnits { mm_per_unit: 1.0 },
        options: Default::default(),
    };
    let room = d.add_space(&Space::Model, Common::default(), room).unwrap();
    let red = of("brick");
    d.modify_entity(room, |e| {
        e.common.xdata = with_finish(&e.common.xdata, Place::InteriorWall, Some("brick"));
        e.common.xdata = with_finish(&e.common.xdata, Place::Floor, Some("oak"));
    })
    .unwrap();
    let s = Scene::of_model(&d);
    let bricked: Vec<_> = s.tris.iter().filter(|t| t.finish == red).collect();
    assert!(!bricked.is_empty());
    assert!(bricked.iter().all(|t| t.p.iter().all(|p| p.x < 4100.0 && p.y > 0.0)));
    assert!(s.floors.iter().any(|t| t.finish == of("oak") && t.p[0].z > 0.0));
}

/// A riser that goes down stops at the duct it takes and follows it up; one that goes up starts from it.
#[test]
fn a_riser_stops_at_the_duct_it_takes() {
    use cadcraft_doc::{AirDirection, CableData, DuctParams, HvacUnits, RiserMedium, RiserParams};
    let span = |up: bool, level: f64, other: Option<f64>| {
        let mut d = Drawing::default();
        let units = HvacUnits::of(&d);
        let outline = [(-200.0, -200.0), (200.0, -200.0), (200.0, 200.0), (-200.0, 200.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        let riser = RiserParams {
            name: "C1".into(),
            air: AirDirection::Extract,
            up,
            floors: None,
            outline,
            incoming_flow_m3h: None,
            flow_m3h: None,
            flow_set: false,
            size: None,
            incoming_size: other.map(|diameter_mm| cadcraft_doc::RiserSize::Round { diameter_mm }),
            size_set: false,
            sided: other.is_some(),
            height_mm: None,
            label_height_mm: 100.0,
            units,
            cable: CableData::of(RiserMedium::Air),
        };
        let h = d.add_riser(&Space::Model, Common::default(), riser).unwrap();
        let duct = DuctParams { level_mm: Some(level), ..DuctParams::of_size(200.0, Some(200.0), units).unwrap() };
        d.add_duct(&Space::Model, Common::default(), duct, Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
        let s = Scene::of_model(&d);
        s.tris.iter().filter(|t| t.handle == h && t.p.iter().any(|p| p.z > 1.0)).flat_map(|t| t.p).fold((f64::MAX, f64::MIN), |z, p| (z.0.min(p.z * units.mm_per_unit), z.1.max(p.z * units.mm_per_unit)))
    };
    let (low, high) = (span(false, 500.0, None), span(false, 2000.0, None));
    assert!(low.1 < 1000.0 && high.1 > 2000.0 && high.1 < 2500.0, "{low:?} {high:?}");
    assert!(span(true, 500.0, None).1 > 2000.0);
    // One that goes through the floor goes on past the duct, to the floor above.
    assert!(span(false, 500.0, Some(300.0)).1 > 2000.0);
}

/// A wall of cold room panels shows its sheets, white or metal as the style says, in the profile chosen for it.
#[test]
fn a_cold_room_wall_shows_its_sheets() {
    use cadcraft_doc::{PANEL_FACES, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let seen = |sheet: usize, chosen: Option<&str>| {
        let mut d = Drawing::default();
        let mut style = standard_wall_styles().into_iter().find(|s| s.name.starts_with("Cold room panel")).unwrap();
        for k in [0, 2] {
            style.components[k].name = PANEL_FACES[sheet].into();
        }
        let wall = WallParams {
            style,
            path: vec![Vec2::ZERO, Vec2::new(3000.0, 0.0)],
            closed: false,
            bulges: Vec::new(),
            justification: WallJustification::Center,
            height: 2500.0,
            units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        let common = Common { xdata: crate::finish::with_finish(&[], crate::finish::Place::InteriorWall, chosen), ..Common::default() };
        d.add_wall(&Space::Model, common, wall).unwrap();
        let s = Scene::of_model(&d);
        s.tris.iter().filter_map(|t| crate::finish::finish(t.finish)).map(|f| f.name).find(|n| n.starts_with("panel")).unwrap_or("")
    };
    assert_eq!(seen(0, None), "panelLined");
    assert_eq!(seen(1, Some("panelRibbed")), "panelRibbedGalva");
    assert_eq!(seen(2, Some("panelSmooth")), "panelSmoothInox");
    assert_eq!(seen(0, Some("brick")), "", "another finish, when chosen, is the one shown");
}

/// Inside parapets one walks on a flat roof, not on the floor of a room.
#[test]
fn the_floor_inside_parapets_is_a_flat_roof() {
    use cadcraft_doc::{WallJustification, WallParams, WallUnits, standard_wall_styles};
    let underfoot = |height: f64| {
        let mut d = Drawing::default();
        let wall = WallParams {
            style: standard_wall_styles().remove(0),
            path: [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(),
            closed: true,
            bulges: Vec::new(),
            justification: WallJustification::Center,
            height,
            units: WallUnits { mm_per_unit: 25.4, metric_patterns: true },
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        d.add_wall(&Space::Model, Common::default(), wall).unwrap();
        let s = Scene::of_model(&d);
        s.floors.first().and_then(|t| crate::finish::finish(t.finish)).map_or("", |f| f.name)
    };
    assert_eq!(underfoot(600.0), "bitumen");
    assert_eq!(underfoot(2500.0), "oak");
}

#[test]
fn a_pergola_stands_on_its_posts_and_its_blades_turn() {
    use cadcraft_doc::{HvacUnits, PergolaParams};
    // The lowest point of the pale blades, the lowest of all and the highest, mm.
    let built = |deg: f64| {
        let mut d = Drawing::default();
        let mut p = PergolaParams::new("P1", 4000.0, 3000.0, HvacUnits { mm_per_unit: 25.4 });
        p.blade_deg = deg;
        d.add_pergola(&Space::Model, Common::default(), &p, Vec2::ZERO, 0.0).unwrap();
        let s = Scene::of_model(&d);
        let z = |t: &crate::Tri| t.p.map(|q| q.z * s.mm_per_unit);
        let blades = s.tris.iter().filter(|t| t.rgb == crate::shapes::PALE_ALUMINIUM).flat_map(z).fold(f64::MAX, f64::min);
        let (low, high) = s.tris.iter().flat_map(z).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (blades, low, high, p.height_mm, p.height_mm - p.beam_mm)
    };
    let (shut, low, high, top, under) = built(0.0);
    assert!(low.abs() < 1.0 && (high - top).abs() < 1.0, "from the ground to the top of the frame: {low} to {high}");
    assert!(shut > under, "closed, the blades stay inside the frame");
    let (open, ..) = built(90.0);
    assert!(open < shut, "turned upright, they reach lower: {open} {shut}");
}

#[test]
fn a_cable_outside_the_walls_lies_on_the_ground() {
    use cadcraft_doc::{CableParams, CableUsage, HvacUnits, WallJustification, WallParams, WallUnits, standard_wall_styles};
    let mut d = Drawing::default();
    let units = WallUnits { mm_per_unit: 25.4, metric_patterns: true };
    let wall = WallParams {
        style: standard_wall_styles().remove(0),
        path: [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(),
        closed: true,
        bulges: Vec::new(),
        justification: WallJustification::Center,
        height: 2500.0,
        units,
        joints: Default::default(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let cable = |d: &mut Drawing, y: f64| {
        let p = CableParams::new("", CableUsage::default(), HvacUnits { mm_per_unit: 25.4 });
        d.add_cable(&Space::Model, Common::default(), p, Vec2::new(50.0, y), Vec2::new(150.0, y)).unwrap()
    };
    let (inside, outside) = (cable(&mut d, 100.0), cable(&mut d, -100.0));
    let s = Scene::of_model(&d);
    let high = |h| s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p.map(|q| q.z * 25.4)).fold(f64::MIN, f64::max);
    assert!(high(inside) > 2000.0, "indoors, above the ceiling: {}", high(inside));
    assert!(high(outside) < 100.0, "outdoors, on the ground: {}", high(outside));
    // One that goes out through the wall comes down inside it.
    let p = CableParams::new("", CableUsage::default(), HvacUnits { mm_per_unit: 25.4 });
    let across = d.add_cable(&Space::Model, Common::default(), p, Vec2::new(100.0, 100.0), Vec2::new(100.0, -100.0)).unwrap();
    let s = Scene::of_model(&d);
    let beyond = s.tris.iter().filter(|t| t.handle == across && t.p.iter().all(|q| q.y < -6.0)).flat_map(|t| t.p.map(|q| q.z * 25.4));
    assert!(beyond.fold(f64::MIN, f64::max) < 100.0, "nothing in the air before the wall");
}

#[test]
fn a_sloping_railing_climbs_with_its_path() {
    use cadcraft_doc::{HvacUnits, RailParams};
    let mut d = Drawing::default();
    let mut r = RailParams::new("R1", vec![Vec2::ZERO, Vec2::new(100.0, 0.0)], HvacUnits { mm_per_unit: 25.4 });
    r.rise_mm = 2000.0;
    let h = d.add_rail(&Space::Model, Common::default(), r).unwrap();
    let s = Scene::of_model(&d);
    let low = |x: f64| s.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).filter(|p| (p.x - x).abs() < 3.0).map(|p| p.z * 25.4).fold(f64::MAX, f64::min);
    assert!(low(100.0) > low(0.0) + 1500.0, "{} {}", low(0.0), low(100.0));
}

#[test]
fn a_unit_on_a_stand_has_steel_from_the_roof_to_its_underside() {
    use cadcraft_doc::{EquipmentKind, EquipmentParams, HvacUnits, StandKind, UnitStand, equipment_models_of, standard_equipment_models};
    for kind in StandKind::ALL {
        let mut d = Drawing::new_metric();
        let model = &equipment_models_of(&standard_equipment_models(), EquipmentKind::SplitOutdoor)[0];
        let q = EquipmentParams::from_model(model, "UE1", HvacUnits::of(&d));
        let h = d.add_equipment(&Space::Model, Common::default(), &q, Vec2::ZERO, 0.0).unwrap();
        let reach = |d: &Drawing| Scene::of_model(d).tris.iter().flat_map(|t| t.p).map(|p| (p.z, p.x.abs())).fold((f64::MAX, 0.0), |a: (f64, f64), p| (a.0.min(p.0), a.1.max(p.1)));
        let bare = reach(&d);
        let stand = UnitStand { kind, slope_deg: 20.0, ..Default::default() };
        d.set_unit_stand(h, Some(stand), Some(600.0)).unwrap();
        let stood = reach(&d);
        // The stand goes down from the unit; a steel one beyond its sides too, rubber blocks stay under it.
        assert!(stood.0 < 560.0 && (kind == StandKind::Rubber || stood.1 > bare.1), "{kind:?}: {stood:?} {bare:?}");
    }
}

/// The wireframe's outlines are those of the view asked for, not of one drawn before.
#[test]
fn the_outlines_of_a_round_thing_follow_the_view() {
    use crate::{Style, render_styled};
    let mut d = Drawing::default();
    let thick = Common { thickness: 30.0, ..Common::default() };
    add(&mut d, EntityKind::Circle(cadcraft_doc::Circle { center: Vec3::new(0.0, 0.0, 0.0), radius: 10.0 }), thick);
    let s = Scene::of_model(&d);
    let (first, then) = (Camera::fit(&s, -90.0, 20.0, 200, 200), Camera::fit(&s, -40.0, 20.0, 200, 200));
    let wire = |s: &Scene, c: &Camera| render_styled(s, c, 200, 200, BLACK, Style::Wireframe).rgba;
    let _ = wire(&s, &first);
    assert_eq!(wire(&s, &then), wire(&Scene::of_model(&d), &then));
    assert_ne!(wire(&s, &first), wire(&s, &then));
}

/// The graphics card's matrices put a point where the processor's camera does, nearer points deeper in the buffer.
#[test]
fn the_cards_view_is_the_cameras() {
    let mut d = Drawing::default();
    let sq: Vec<PolyVertex> = [(1000.0, 2000.0), (1020.0, 2000.0), (1020.0, 2010.0), (1000.0, 2010.0)]
        .iter()
        .map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), ..PolyVertex::default() })
        .collect();
    let thick = Common { thickness: 30.0, ..Common::default() };
    let h = add(&mut d, EntityKind::LwPolyline(LwPolyline { vertices: sq, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false }), thick);
    let s = Scene::of_model(&d);
    let card = crate::card::Card::of(&s);
    assert_eq!(card.total as usize, (s.tris.len() + s.floors.len()) * 3);
    assert_eq!(card.faces.len() as u64, u64::from(card.total) * crate::card::FACE_STRIDE);
    assert_eq!(card.lines.len() as u64, u64::from(card.ends) * crate::card::LINE_STRIDE);
    let (faces, lines) = card.chosen(&[h]);
    assert_eq!((faces.len() as u32, lines.len() as u32), (card.total, card.ends));
    assert!(card.chosen(&[]).0.is_empty());
    for fov in [0.0, crate::PERSPECTIVE_FOV] {
        let cam = Camera { fov, ..Camera::fit(&s, -40.0, 30.0, 800, 600) };
        let view = card.view(&s, &cam, 800, 600);
        for t in &s.tris {
            let p = crate::card::middle(t);
            let (x, y, depth) = card.seen(&view, p, 800, 600);
            let (at_x, at_y) = cam.project(p, 800, 600).unwrap();
            assert!((x - at_x).abs() < 0.5 && (y - at_y).abs() < 0.5, "{fov}: {x} {y} against {at_x} {at_y}");
            let (back, ..) = cam.axes();
            let nearer = card.seen(&view, p + back * 5.0, 800, 600).2;
            assert!(nearer > depth && (0.0..=1.0).contains(&depth), "{fov}: {depth} then {nearer}");
        }
    }
}

#[test]
fn a_roof_frame_is_built_of_its_pieces_under_its_roof() {
    let mut d = Drawing::new_metric();
    let p = cadcraft_doc::FrameParams::new("T", 8000.0, 12000.0, cadcraft_doc::HvacUnits::default());
    let common = Common { xdata: p.to_xdata().unwrap(), ..Common::default() };
    add(&mut d, EntityKind::Insert(cadcraft_doc::Insert::default()), common);
    let tris = Scene::of_model(&d).tris;
    assert!(tris.len() >= p.pieces().len() * 12);
    let top = tris.iter().flat_map(|t| t.p).map(|q| q.z).fold(f64::MIN, f64::max);
    // The rafters reach the underside of the roof laid on them, and nothing crosses it.
    assert!(top <= p.ridge_mm() + 1.0 && top > p.ridge_mm() - 200.0, "{top} {}", p.ridge_mm());
}

#[test]
fn a_roof_on_a_frame_is_thick_and_the_walls_go_up_to_it() {
    let p = cadcraft_doc::FrameParams::new("T", 8000.0, 12000.0, cadcraft_doc::HvacUnits::default());
    let ring = vec![Vec2::ZERO, Vec2::new(12000.0, 0.0), Vec2::new(12000.0, 8000.0), Vec2::new(0.0, 8000.0)];
    let roof = |d: &mut Drawing| {
        let mut r = cadcraft_doc::RoofParams::new("R", ring.clone(), cadcraft_doc::HvacUnits::default());
        (r.pitch_deg, r.elevation_mm) = (p.pitch_deg, p.cover_mm());
        add(d, EntityKind::Insert(cadcraft_doc::Insert::default()), Common { xdata: r.to_xdata().unwrap(), ..Common::default() });
    };
    let lowest = |d: &Drawing| Scene::of_model(d).tris.iter().flat_map(|t| t.p).map(|q| q.z).fold(f64::MAX, f64::min);
    let mut alone = Drawing::new_metric();
    roof(&mut alone);
    let mut held = Drawing::new_metric();
    roof(&mut held);
    add(&mut held, EntityKind::Insert(cadcraft_doc::Insert::default()), Common { xdata: p.to_xdata().unwrap(), ..Common::default() });
    assert!(lowest(&alone) >= p.cover_mm() - 1.0);
    assert!(lowest(&held) <= p.elevation_mm + 1.0);
}

/// A finished roof has its gutters outside the covering and its downpipes down the wall; its soffit closes the overhang.
#[test]
fn the_edges_of_a_finished_roof_are_drawn() {
    use cadcraft_doc::{HvacUnits, RoofKind, RoofParams, RoofTrim};
    let drawn = |trim: Option<RoofTrim>| {
        let mut d = Drawing::new_metric();
        let outline = vec![Vec2::ZERO, Vec2::new(8000.0, 0.0), Vec2::new(8000.0, 6000.0), Vec2::new(0.0, 6000.0)];
        let mut r = RoofParams::new("R1", outline, HvacUnits::of(&d));
        r.kind = RoofKind::Gable;
        (r.elevation_mm, r.overhang_mm, r.trim) = (2600.0, 400.0, trim);
        d.add_roof(&Space::Model, Common::default(), r).unwrap();
        Scene::of_model(&d)
    };
    let (bare, done) = (drawn(None), drawn(Some(RoofTrim::usual())));
    let box_of = |s: &Scene| s.bounds().unwrap();
    assert!(box_of(&done).0.y < box_of(&bare).0.y);
    assert!(box_of(&done).0.z < 500.0 && box_of(&bare).0.z > 2000.0);
}

/// A floor on timber joists shows its joists under its boards, not a solid slab.
#[test]
fn a_floor_on_joists_shows_them() {
    use cadcraft_doc::{HvacUnits, JoistKind, SlabJoists, SlabKind, SlabParams};
    let wood = |joists: Option<SlabJoists>| {
        let mut d = Drawing::new_metric();
        let outline = vec![Vec2::ZERO, Vec2::new(5000.0, 0.0), Vec2::new(5000.0, 4000.0), Vec2::new(0.0, 4000.0)];
        let mut s = SlabParams::new("S1", SlabKind::Floor, outline, HvacUnits::of(&d));
        (s.elevation_mm, s.thickness_mm, s.joists) = (2600.0, 300.0, joists);
        d.add_slab(&Space::Model, Common::default(), s).unwrap();
        Scene::of_model(&d).tris.iter().filter(|t| t.finish == crate::finish::of("wood")).count()
    };
    assert!(wood(Some(SlabJoists::usual(JoistKind::Timber))) > wood(None));
}

/// A beam that rises stands higher at its far end.
#[test]
fn a_beam_that_rises_is_drawn_rising() {
    use cadcraft_doc::{HvacUnits, StructParams};
    let top = |rise: f64| {
        let mut d = Drawing::new_metric();
        let mut p = StructParams::beam_of("B1", "IPE 240".into(), 4000.0, HvacUnits::of(&d));
        p.rise_mm = rise;
        d.add_beam(&Space::Model, Common::default(), p, Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
        Scene::of_model(&d).bounds().unwrap().1.z
    };
    assert!(top(1000.0) > top(0.0) + 800.0);
}

/// A fence stands as high as asked, on its posts.
#[test]
fn a_fence_stands_to_its_height() {
    use cadcraft_doc::{FenceParams, HvacUnits};
    let mut d = Drawing::new_metric();
    let mut f = FenceParams::new("C1", vec![Vec2::ZERO, Vec2::new(6000.0, 0.0)], HvacUnits::of(&d));
    f.height_mm = 1800.0;
    d.add_fence(&Space::Model, Common::default(), f).unwrap();
    let (low, high) = Scene::of_model(&d).bounds().unwrap();
    assert!(high.z - low.z >= 1800.0 && high.x - low.x >= 6000.0, "{low:?} {high:?}");
}

#[test]
fn a_gate_alone_stands_to_its_height() {
    use cadcraft_doc::{GateParams, GateSpec, HvacUnits};
    let mut d = Drawing::new_metric();
    let spec = GateSpec { width_mm: 3500.0, height_mm: 1600.0, ..GateSpec::default() };
    let g = GateParams::new("G1", spec, HvacUnits::of(&d));
    d.add_gate(&Space::Model, Common::default(), &g, Vec2::ZERO, 0.0).unwrap();
    let (low, high) = Scene::of_model(&d).bounds().unwrap();
    assert!(high.z - low.z >= 1600.0 && high.x - low.x >= 3500.0, "{low:?} {high:?}");
}

#[test]
fn a_raised_fence_is_raised_once() {
    use cadcraft_doc::{FenceParams, HvacUnits};
    let tall = |elevation: f64| {
        let mut d = Drawing::new_metric();
        let mut f = FenceParams::new("C1", vec![Vec2::ZERO, Vec2::new(6000.0, 0.0)], HvacUnits::of(&d));
        f.elevation_mm = elevation;
        d.add_fence(&Space::Model, Common::default(), f).unwrap();
        Scene::of_model(&d).bounds().unwrap().1.z
    };
    assert!((tall(1000.0) - tall(0.0) - 1000.0).abs() < 1.0);
}

/// A fence reference drawn twice as large has boards twice as thick, as its posts are twice as wide.
#[test]
fn a_scaled_fence_is_scaled_through_its_thickness() {
    use cadcraft_doc::{FenceInfill, FenceParams, HvacUnits};
    // The distances of the corners from the line of a fence along x.
    let off_line = |scale: f64| {
        let mut d = Drawing::new_metric();
        let mut f = FenceParams::new("C1", vec![Vec2::ZERO, Vec2::new(6000.0, 0.0)], HvacUnits::of(&d));
        f.infill = FenceInfill::Boards;
        let h = d.add_fence(&Space::Model, Common::default(), f).unwrap();
        d.modify_entity(h, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                (i.scale.x, i.scale.y) = (scale, scale);
            }
        })
        .unwrap();
        Scene::of_model(&d).tris.iter().flat_map(|t| t.p).map(|p| p.y.abs()).collect::<Vec<_>>()
    };
    let plain = off_line(1.0);
    assert!(off_line(2.0).iter().all(|y| plain.iter().any(|v| (y - 2.0 * v).abs() < 1e-6)));
}

/// A duct straight up stands between its levels, its section kept, and elbows into a run that reaches it.
#[test]
fn a_vertical_duct_stands_between_its_levels() {
    use cadcraft_doc::{DuctParams, HvacUnits};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let run = DuctParams::of_size(355.0, None, HvacUnits::of(&d)).unwrap();
    let up = DuctParams { level_mm: Some(0.0), end_level_mm: Some(3000.0), ..run.clone() };
    let h = d.add_duct(&Space::Model, Common::default(), up, Vec2::new(3000.0, 0.0), Vec2::new(3020.0, 0.0)).unwrap();
    // The extents of what the vertical run draws, along x, y and z.
    let size = |d: &Drawing| {
        let p: Vec<Vec3> = Scene::of_model(d).tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).collect();
        let span = |f: fn(&Vec3) -> f64| p.iter().map(f).fold(f64::MIN, f64::max) - p.iter().map(f).fold(f64::MAX, f64::min);
        (span(|p| p.x), span(|p| p.y), span(|p| p.z))
    };
    let alone = size(&d);
    assert!((alone.2 - 3000.0).abs() < 20.0 && alone.0 < 400.0 && alone.1 > 340.0 && alone.1 < 400.0, "{alone:?}");
    d.add_duct(&Space::Model, Common::default(), DuctParams { level_mm: Some(0.0), ..run }, Vec2::ZERO, Vec2::new(3000.0, 0.0)).unwrap();
    assert!(size(&d).0 > alone.0 + 100.0, "an elbow towards the run at its foot");
}

/// What is swept along a path has no edge of its own: in hidden lines it still shows from every side, with the corners of its section.
#[test]
fn a_duct_shows_in_hidden_lines_from_every_side() {
    use crate::{Style, render_styled};
    use cadcraft_doc::{DuctParams, HvacUnits};
    let mut d = Drawing::new_metric();
    d.header.set("INSUNITS", cadcraft_doc::HVal::Int(4));
    let drawn = |scene: &Scene, yaw: f64, pitch: f64| {
        let cam = crate::view::Camera::fit(scene, yaw, pitch, 300, 300);
        let f = render_styled(scene, &cam, 300, 300, Rgb(0, 0, 0), Style::Hidden);
        f.rgba.chunks(4).filter(|c| c.iter().take(3).any(|v| *v > 0)).count()
    };
    for (size, height) in [(355.0, None), (500.0, Some(250.0))] {
        let mut d = d.clone();
        let p = DuctParams::of_size(size, height, HvacUnits::of(&d)).unwrap();
        d.add_duct(&Space::Model, Common::default(), p, Vec2::ZERO, Vec2::new(4000.0, 0.0)).unwrap();
        let scene = Scene::of_model(&d);
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 0.0), (-45.0, 30.0)] {
            assert!(drawn(&scene, yaw, pitch) > 100, "{height:?} {yaw} {pitch}");
        }
    }
}
