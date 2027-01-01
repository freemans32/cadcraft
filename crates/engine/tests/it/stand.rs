//! STAND: the stands of the units laid on a roof follow the unit and the roof, and are counted.

use cadcraft_doc::{Drawing, Handle, StandKind, StandPlace, ahu_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn add(s: &mut Session, cmd: &str, p: Value) -> Handle {
    let r = s.execute(cmd, &p).unwrap();
    Handle::parse_hex(r["handle"].as_str().or(r["handles"][0].as_str()).unwrap()).unwrap()
}

fn place(d: &Drawing, h: Handle) -> StandPlace {
    d.stand_of(h, &d.decks()).unwrap()
}

#[test]
fn a_frame_on_feet_stands_on_the_slab_and_has_more_feet_under_a_longer_unit() {
    let mut s = session();
    let slab = json!({ "points": [[-9000, -9000], [9000, -9000], [9000, 9000], [-9000, 9000]], "kind": "roof", "elevation": 0.3 });
    let slab = add(&mut s, "slabadd", slab);
    s.execute("slabedit", &json!({ "handles": [slab.hex()], "slope": 2, "slopeDirection": 30 })).unwrap();
    let unit = add(&mut s, "ahuadd", json!({ "at": [0, 0], "type": "supplyUnit", "width": 2500, "depth": 900, "weight": 600 }));
    let line = add(&mut s, "line", json!({ "points": [[0, 9000], [6000, 9000]] }));
    let r = s.execute("stand", &json!({ "handles": [unit.hex(), line.hex()], "height": 500 })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["skipped"].as_u64()), (Some(1), Some(1)));
    let p = place(s.doc().unwrap(), unit);
    // Every foot is on the slab where it is, which falls, and the unit is over the highest one.
    let (least, most) = p.feet.iter().fold((f64::MAX, f64::MIN), |(a, b), f| (a.min(f.deck_mm), b.max(f.deck_mm)));
    assert!(least < most && most <= 300.0 && (p.low_mm - most - 500.0).abs() < 1e-6, "{p:?}");
    assert!((p.load_kg.unwrap() * p.feet.len() as f64 - 600.0).abs() < 1e-6);
    // Longer, the unit has more of them, never further apart than asked.
    s.execute("ahuedit", &json!({ "handles": [unit.hex()], "width": 6000 })).unwrap();
    s.execute("stand", &json!({ "handles": [unit.hex()], "spacing": 1.5 })).unwrap();
    let d = s.doc().unwrap();
    let long = place(d, unit);
    assert!(long.feet.len() > p.feet.len());
    let mut xs: Vec<f64> = long.feet.iter().map(|f| f.at.x).collect();
    xs.sort_by(f64::total_cmp);
    assert!(xs.windows(2).all(|w| w[1] - w[0] <= 1500.0 + 1e-6), "{xs:?}");
    let feet: usize = d.support_quantities().iter().filter(|q| q.name != StandKind::Feet.name()).map(|q| q.count).sum();
    assert_eq!(feet, long.feet.len());
    // Taken away, the unit is put down on the slab.
    let low = long.low_mm;
    s.execute("stand", &json!({ "handles": [unit.hex()], "remove": true })).unwrap();
    let d = s.doc().unwrap();
    assert!(d.unit_low_mm(unit).unwrap() < low && d.support_quantities().is_empty());
}

#[test]
fn a_pitched_frame_takes_the_slope_and_the_side_of_the_roof_however_the_unit_is_turned() {
    for rotation in [0.0, 90.0, 180.0] {
        let mut s = session();
        let outline = json!([[-6000, -4000], [6000, -4000], [6000, 4000], [-6000, 4000]]);
        s.execute("roofadd", &json!({ "points": outline, "kind": "gable", "pitch": 25, "elevation": 3 })).unwrap();
        let unit = add(&mut s, "equipmentadd", json!({ "at": [0, -2000], "kind": "splitOutdoor", "rotation": rotation }));
        let r = s.execute("stand", &json!({ "handles": [unit.hex()], "kind": "pitched" })).unwrap();
        assert_eq!(r["noRoof"].as_u64(), Some(0));
        let d = s.doc().unwrap();
        let stand = d.unit_stand(unit).unwrap().unwrap();
        assert!((stand.slope_deg - 25.0).abs() < 1e-6, "{rotation}: {stand:?}");
        // The roof rises towards +y there: each foot is on it.
        let rise = 25f64.to_radians().tan();
        for f in place(d, unit).feet {
            let roof = 3000.0 + (f.at.y + 4000.0) * rise;
            assert!((f.deck_mm - roof).abs() < 1.0, "{rotation}: {} on {roof}", f.deck_mm);
        }
    }
}

#[test]
fn a_unit_already_over_the_roof_keeps_its_altitude_and_its_connections_follow_a_new_height() {
    let mut s = session();
    let unit = add(&mut s, "ahuadd", json!({ "at": [0, 0], "type": "supplyUnit", "altitude": 0.6 }));
    s.execute("ahuedit", &json!({ "handles": [unit.hex()], "portLevels": [0.9, 0.9] })).unwrap();
    s.execute("stand", &json!({ "handles": [unit.hex()], "kind": "feet" })).unwrap();
    assert_eq!(s.doc().unwrap().unit_low_mm(unit), Some(600.0));
    s.execute("stand", &json!({ "handles": [unit.hex()], "height": 1000 })).unwrap();
    let a = ahu_of(s.doc().unwrap().entity(unit).unwrap()).unwrap();
    assert_eq!((a.bottom_mm, a.port_levels_mm), (Some(1000.0), vec![Some(1300.0); 2]));
    for wrong in [json!({ "height": 20 }), json!({ "height": 90000 }), json!({ "kind": "rope" }), json!({ "slope": 85 }), json!({ "spacing": 0.0 })] {
        let mut p = wrong.clone();
        p["handles"] = json!([unit.hex()]);
        assert!(s.execute("stand", &p).is_err(), "{wrong}");
    }
}

#[test]
fn a_roof_fan_and_an_indoor_unit_take_no_stand() {
    let mut s = session();
    let fan = add(&mut s, "ahuadd", json!({ "at": [0, 0], "type": "roofFan" }));
    let indoor = add(&mut s, "equipmentadd", json!({ "at": [5000, 0], "kind": "cassette" }));
    let r = s.execute("stand", &json!({ "handles": [fan.hex(), indoor.hex()] })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["skipped"].as_u64()), (Some(0), Some(2)));
}

#[test]
fn rubber_blocks_lie_under_the_unit_on_the_slab_and_are_counted_by_size() {
    let mut s = session();
    let slab = json!({ "points": [[-9000, -9000], [9000, -9000], [9000, 9000], [-9000, 9000]], "kind": "roof", "elevation": 0.3 });
    add(&mut s, "slabadd", slab);
    let unit = add(&mut s, "ahuadd", json!({ "at": [0, 0], "type": "supplyUnit", "width": 1200, "depth": 380, "weight": 200 }));
    let mut set = |p: Value| {
        let mut p = p;
        p["handles"] = json!([unit.hex()]);
        s.execute("stand", &p).map(|_| (place(s.doc().unwrap(), unit), s.doc().unwrap().support_quantities()))
    };
    // Left to itself: a block under each end, as long as the unit is deep, the unit on them and they on the slab.
    let (p, q) = set(json!({ "kind": "rubber" })).unwrap();
    let b = p.block.unwrap();
    assert!(p.feet.len() == 2 && b.length_mm >= 380.0 && p.feet.iter().all(|f| f.deck_mm == 300.0), "{p:?}");
    assert!((p.low_mm - 300.0 - b.height_mm()).abs() < 1e-6);
    assert_eq!(q.iter().map(|q| q.count).sum::<usize>(), 2, "{q:?}");
    // A higher one lifts the unit, and what raises it is counted too; a short one goes under both sides.
    let (high, q) = set(json!({ "block": "600 \u{d7} 215" })).unwrap();
    assert!(high.low_mm > p.low_mm && q.len() == 2 && q.iter().all(|q| q.count == 2), "{q:?}");
    let (short, _) = set(json!({ "block": "250x50" })).unwrap();
    assert!(short.feet.len() == 4 && short.low_mm < p.low_mm);
    assert!(set(json!({ "block": null })).unwrap().0 == p);
    for wrong in [json!({ "block": "300x95" }), json!({ "height": 500 })] {
        assert!(set(wrong.clone()).is_err(), "{wrong}");
    }
}
