use cadcraft_color::Rgb;
use cadcraft_doc::{Common, Drawing, EntityKind, Face3d, Line, LwPolyline, Space};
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
