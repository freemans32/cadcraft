//! Hovering stays light: between two cursor moves over a drawing that does not change, no block is read again and few objects are measured. The work
//! is counted, not timed.

use cadcraft_doc::{Block, Common, Drawing, Entity, EntityKind, Handle, Insert, Line, MText, Space};
use cadcraft_geom::{Vec2, Vec3};

use super::{HIT_BUILDS, MEASURED, PICK_SORTED_MAX, PICK_TOP_SCAN, hit_context, pick_scanning};
use crate::spatial;

/// Lines in each of the large blocks.
const LINES: usize = 2000;

fn line(x: f64, y: f64) -> EntityKind {
    EntityKind::Line(Line { a: Vec3::new(x, y, 0.0), b: Vec3::new(x + 6.0, y + 3.0, 0.0) })
}

fn insert(block: &str, x: f64, y: f64, turned: f64) -> EntityKind {
    EntityKind::Insert(Insert { block: block.into(), insert: Vec3::new(x, y, 0.0), rotation: turned, ..Default::default() })
}

/// A floor of 1000 × 1000: loose lines and texts of several lines, small blocks, and four large blocks that hold other blocks, as plans attached to
/// one another do.
fn floor() -> Drawing {
    let mut d = Drawing::new_metric();
    let mut block = |name: &str, kinds: Vec<EntityKind>| {
        let mut b = Block::new(name);
        for (n, k) in kinds.into_iter().enumerate() {
            b.entities.push(Entity::new(Handle(n as u64 + 1), k));
        }
        d.blocks.insert(name.into(), std::sync::Arc::new(b));
    };
    let note = |x: f64, y: f64| {
        EntityKind::MText(MText {
            insert: Vec3::new(x, y, 0.0),
            height: 2.5,
            width: 40.0,
            attach: 1,
            rotation: 0.0,
            style: "Standard".into(),
            contents: "Bureau 12\\PS = 24 m²\\PH = 2,50 m".into(),
            line_spacing: 1.0,
            line_spacing_exact: false,
            columns: None,
            background: None,
        })
    };
    block("chair", vec![line(0.0, 0.0), line(0.0, 2.0), line(1.0, 4.0)]);
    block("desk", vec![line(0.0, 0.0), insert("chair", 2.0, 2.0, 0.3), note(1.0, 8.0)]);
    let mut large: Vec<EntityKind> = (0..LINES).map(|n| line((n % 50) as f64 * 9.0, (n / 50) as f64 * 11.0)).collect();
    large.extend((0..40).map(|n| insert("desk", f64::from(n % 8) * 55.0, f64::from(n / 8) * 85.0, 0.2)));
    block("storey", large);
    let mut add = |k: EntityKind| d.add(&Space::Model, Common::default(), k).map(|_| ()).unwrap();
    for (x, y) in [(0.0, 0.0), (500.0, 0.0), (0.0, 500.0), (500.0, 500.0)] {
        add(insert("storey", x, y, 0.0));
    }
    for n in 0..3000 {
        let (x, y) = (f64::from(n % 60) * 16.0, f64::from(n / 60) * 20.0);
        add(match n % 6 {
            0 => insert("desk", x, y, f64::from(n)),
            1 => note(x, y),
            _ => line(x, y),
        });
    }
    d
}

#[test]
fn moving_the_cursor_over_a_still_drawing_reads_no_block_again_and_measures_few_objects() {
    let d = floor();
    let objects = d.model.len();
    // The index and what the fonts say are held here: the other tests of the program share the caches.
    let ix = d.space(&Space::Model).map(|store| spatial::index_store(&d, store));
    let ctx = hit_context(&d);
    let hover = |p: Vec2| pick_scanning(&d, &Space::Model, &ix, ctx, &[], p, 1.0, PICK_SORTED_MAX, PICK_TOP_SCAN);
    // A path over the whole floor, a few units at a time.
    let path: Vec<Vec2> = (0..600).map(|n| Vec2::new(f64::from(n) * 1.6, 480.0 + 430.0 * (f64::from(n) / 40.0).sin())).collect();
    let found = path.iter().filter(|p| hover(**p).is_some()).count();
    assert!(found > path.len() / 10, "the path crosses the objects: {found}");
    let built = HIT_BUILDS.with(std::cell::Cell::get);
    for p in &path {
        let before = MEASURED.with(std::cell::Cell::get);
        hover(*p);
        let after = MEASURED.with(std::cell::Cell::get);
        assert!((after.0 - before.0) * 50 < objects, "{} of {objects} objects measured at {p:?}", after.0 - before.0);
        assert!((after.1 - before.1) * 4 < LINES, "{} lines of the blocks measured at {p:?}", after.1 - before.1);
    }
    assert_eq!(HIT_BUILDS.with(std::cell::Cell::get), built, "a block already hovered is not read again");
}
