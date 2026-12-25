//! DUCTPIECES: the pieces of the ducts for the workshop, their numbers on the plan and in the list.

use cadcraft_doc::{DuctPiece, EntityKind, Handle, PIECE_LAYER, PieceKind};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    s
}

fn duct(s: &mut Session, p: Value) -> Handle {
    let r = s.execute("ductadd", &p).unwrap();
    Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap()
}

fn of(s: &Session, h: Handle) -> Vec<DuctPiece> {
    s.doc().unwrap().duct_pieces().into_iter().filter(|p| p.run == h).collect()
}

fn marks(s: &Session) -> Vec<String> {
    s.doc().unwrap().duct_pieces().into_iter().map(|p| p.mark).collect()
}

fn mark(s: &Session, h: Handle) -> String {
    s.doc().unwrap().duct_ends(h).unwrap().0.piece_mark
}

/// The texts of the run's block on the layer of the marks.
fn written(s: &Session, h: Handle) -> Vec<String> {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a run is a block") };
    let on_layer = d.block(&i.block).unwrap().entities.iter().filter(|e| e.common.layer == PIECE_LAYER);
    on_layer.filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None }).collect()
}

#[test]
fn the_pieces_of_a_run_cover_it_and_are_written_as_they_are_listed() {
    let mut s = session();
    let round = duct(&mut s, json!({ "points": [[0, 0], [7000, 0]], "diameter": 250 }));
    let rect = duct(&mut s, json!({ "points": [[0, 3000], [4000, 3000]], "width": 400, "height": 200 }));
    assert!(s.doc().unwrap().duct_pieces().is_empty(), "nothing is marked before it is asked");
    s.execute("ductpieces", &json!({})).unwrap();
    for (h, length) in [(round, 7000.0), (rect, 4000.0)] {
        let pieces = of(&s, h);
        assert!(pieces.len() > 1 && pieces.iter().all(|p| p.cut == PieceKind::Straight && p.weight_kg.is_some_and(|w| w > 0.0)));
        let sum: f64 = pieces.iter().map(|p| p.length_mm).sum();
        assert!((sum - length).abs() < 1.0, "{sum}");
        assert_eq!(written(&s, h), pieces.iter().map(|p| p.mark.clone()).collect::<Vec<_>>());
    }
    // The length of a piece is that of the run's setting, but for the last.
    s.execute("ductedit", &json!({ "handles": [rect.hex()], "pieceLength": 1000 })).unwrap();
    assert!(of(&s, rect).iter().all(|p| p.length_mm <= 1001.0));
    // A run that ends just past a joint has a short piece there, not one longer than the sheet it is cut from.
    let near = duct(&mut s, json!({ "points": [[0, 6000], [3100, 6000]], "diameter": 250 }));
    s.execute("ductpieces", &json!({})).unwrap();
    assert!(of(&s, near).len() == 2 && of(&s, near).iter().all(|p| p.length_mm <= 3000.0));
    s.execute("ductpieces", &json!({ "remove": true })).unwrap();
    assert!(marks(&s).is_empty() && written(&s, round).is_empty());
}

#[test]
fn a_mark_given_stays_and_no_two_runs_share_one() {
    let mut s = session();
    let a = duct(&mut s, json!({ "points": [[0, 0], [7000, 0]], "diameter": 250 }));
    s.execute("ductpieces", &json!({ "prefix": "G" })).unwrap();
    let first = mark(&s, a);
    // A copy has the mark of its model; asked again, it gets its own and the model keeps its own.
    s.execute("copy", &json!({ "handles": [a.hex()], "from": [0, 0], "to": [0, 5000] })).unwrap();
    let b = duct(&mut s, json!({ "points": [[0, 9000], [2000, 9000]], "diameter": 160 }));
    s.execute("ductpieces", &json!({ "prefix": "G" })).unwrap();
    assert_eq!(mark(&s, a), first);
    let all = marks(&s);
    assert_eq!(all.iter().collect::<std::collections::BTreeSet<_>>().len(), all.len(), "{all:?}");
    // One asked for by hand, but not one that is taken; an empty one takes it away.
    s.execute("ductpieces", &json!({ "handles": [b.hex()], "mark": "VMC" })).unwrap();
    assert_eq!(of(&s, b)[0].mark, "VMC-1");
    assert!(s.execute("ductpieces", &json!({ "handles": [b.hex()], "mark": first })).is_err());
    assert!(s.execute("ductpieces", &json!({ "handles": [b.hex()], "mark": "x".repeat(200) })).is_err());
    s.execute("ductpieces", &json!({ "handles": [b.hex()], "mark": "" })).unwrap();
    assert!(of(&s, b).is_empty());
}

#[test]
fn a_run_cut_in_two_does_not_give_its_mark_twice() {
    let mut s = session();
    let a = duct(&mut s, json!({ "points": [[0, 0], [7000, 0]], "diameter": 250 }));
    s.execute("ductpieces", &json!({})).unwrap();
    let tol = 1.0;
    let at = cadcraft_engine::geom::Vec2::new(4000.0, 0.0);
    let other = s.doc_mut().unwrap().split_duct_at(&cadcraft_doc::Space::Model, a, at, tol).unwrap().unwrap();
    assert!(!mark(&s, a).is_empty() && mark(&s, other).is_empty());
}

#[test]
fn elbows_offsets_and_accessories_are_pieces_or_on_one() {
    let mut s = session();
    s.execute("ahuadd", &json!({ "at": [-3000, 1000] })).unwrap();
    s.execute("ductadd", &json!({ "points": [[-1500, 1250], [5000, 1250], [5000, 6000]], "diameter": 250, "air": "supply", "altitude": 2.5 })).unwrap();
    s.execute("airterminaladd", &json!({ "at": [5000, 6000], "flow": 300, "air": "supply" })).unwrap();
    s.execute("ductsize", &json!({})).unwrap();
    s.execute("ductaccessoryadd", &json!({ "kind": "fireDamper", "at": [3500, 1250], "diameter": 250 })).unwrap();
    let flexible = duct(&mut s, json!({ "points": [[0, 9000], [1000, 9000]], "diameter": 160, "flexible": true }));
    s.execute("ductpieces", &json!({})).unwrap();
    let pieces = s.doc().unwrap().duct_pieces();
    let elbows: Vec<_> = pieces.iter().filter(|p| p.cut == PieceKind::Elbow).collect();
    assert_eq!(elbows.len(), 1, "{pieces:?}");
    assert_eq!(elbows[0].detail, "90°");
    let held: Vec<_> = pieces.iter().filter(|p| !p.accessories.is_empty()).collect();
    assert!(held.len() == 1 && held[0].accessories[0].1 < held[0].length_mm, "{held:?}");
    let soft = of(&s, flexible);
    assert!(soft.len() == 1 && soft[0].cut == PieceKind::Flexible && soft[0].weight_kg.is_none());
    // The list, one row a piece, and the sheet of the quantities.
    let d = s.doc().unwrap();
    let kind = cadcraft_doc::ScheduleKind::parse("pieces").unwrap();
    let rows = d.schedule_rows(&cadcraft_doc::ScheduleParams::new(kind)).unwrap();
    assert_eq!(rows.rows.len(), pieces.len());
    assert_eq!(d.takeoff("RDC").unwrap().pieces.len(), pieces.len());
}
