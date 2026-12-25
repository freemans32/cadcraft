//! SCHEDULE: a table that lists the objects asked for and follows the drawing.

use cadcraft_doc::{EntityKind, Handle, Table};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    s
}

fn cells(s: &Session, h: &Value) -> Vec<Vec<String>> {
    table(s, h).cells.iter().map(|r| r.iter().map(|c| c.text.clone()).collect()).collect()
}

fn table(s: &Session, h: &Value) -> Table {
    match &s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap().kind {
        EntityKind::Table(t) => t.clone(),
        k => panic!("not a table: {k:?}"),
    }
}

/// Two units in one room and one in another.
fn with_units() -> (Session, Vec<Value>) {
    let mut s = metric();
    for (name, x) in [("Office", 0.0), ("Hall", 6000.0)] {
        s.execute("spaceadd", &json!({"name": name, "points": [[x, 0], [x + 5000.0, 0], [x + 5000.0, 4000], [x, 4000]]})).unwrap();
    }
    let mut unit =
        |x: f64, kw: f64| s.execute("equipmentadd", &json!({"at": [x, 2000], "kind": "cassette", "capacityKw": kw})).unwrap()["handle"].clone();
    let units = vec![unit(1500.0, 2.5), unit(3500.0, 3.5), unit(8000.0, 5.0)];
    (s, units)
}

#[test]
fn a_schedule_lists_filters_groups_and_adds_up() {
    let (mut s, _) = with_units();
    let all = s.execute("schedule", &json!({"kind": "equipment", "columns": ["name", "cooling", "room"], "totals": true})).unwrap();
    let rows = all["rows"].as_array().unwrap();
    assert_eq!((all["objects"].clone(), rows.len()), (json!(3), 4), "{all}");
    assert_eq!(rows[0][2], json!("Office"));
    assert_eq!(rows[3], json!(["Total", "11.00", ""]));
    // Grouped by room: the two units of the office are one row, with their power added.
    let by_room = json!({"kind": "equipment", "columns": ["room", "count", "cooling"], "group": true, "lang": "fr"});
    let r = s.execute("schedule", &by_room).unwrap();
    assert_eq!(r["rows"], json!([["Hall", "1", "5,00"], ["Office", "2", "6,00"]]));
    let strong = json!({"kind": "equipment", "columns": ["name"], "filters": [{"field": "cooling", "test": "atLeast", "value": "3,5"}, {"field": "room", "test": "is", "value": "office"}]});
    assert_eq!(s.execute("schedule", &strong).unwrap()["objects"], json!(1));
    // A type is written, and filtered, with the words given.
    let words = json!({"kind": "equipment", "columns": ["type"], "group": true, "words": {"cassette": "Cassette 4 voies"}, "filters": [{"field": "type", "test": "contains", "value": "4 voies"}]});
    assert_eq!(s.execute("schedule", &words).unwrap()["rows"], json!([["Cassette 4 voies"]]));
    for wrong in [json!({"kind": "planets"}), json!({"kind": "rooms", "columns": ["cooling"]}), json!({"kind": "rooms", "columns": []})] {
        assert!(s.execute("schedule", &wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_schedule_follows_the_drawing_and_undo_and_keeps_what_was_typed_in_its_headings() {
    let (mut s, units) = with_units();
    let laid = s.execute("schedule", &json!({"kind": "equipment", "columns": ["name", "cooling"], "at": [0, -2000], "title": "Units"})).unwrap();
    let h = laid["handle"].clone();
    assert_eq!(cells(&s, &h).len(), 2 + 3, "a title, the headings and three units");
    s.execute("table.set", &json!({"handle": h, "row": 1, "col": 0, "text": "Tag"})).unwrap();
    // Changing a unit changes its row, in the same undo step.
    s.execute("equipmentedit", &json!({"handles": [units[0]], "capacityKw": 2.8})).unwrap();
    assert_eq!(cells(&s, &h)[2][1], "2.80");
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(cells(&s, &h)[2][1], "2.50");
    s.execute("erase", &json!({"handles": [units[1]]})).unwrap();
    let now = cells(&s, &h);
    assert_eq!((now.len(), now[1][0].as_str()), (2 + 2, "Tag"));
    assert_eq!(table(&s, &h).row_heights.len(), now.len());
    // Its settings change; the title stays.
    s.execute("schedule", &json!({"handle": h, "columns": ["room", "count"], "group": true})).unwrap();
    let now = cells(&s, &h);
    assert_eq!((now[0][0].as_str(), now[2].clone()), ("Units", vec!["Hall".to_string(), "1".into()]));
}

#[test]
fn a_schedule_saved_in_a_drawing_still_follows_it() {
    cadcraft_io::dwg_worker::allow_in_process();
    for ext in ["dwg", "dxf"] {
        let (mut s, units) = with_units();
        s.execute("schedule", &json!({"kind": "equipment", "columns": ["name", "cooling"], "at": [0, -2000], "totals": true})).unwrap();
        let bytes = cadcraft_io::write(s.doc().unwrap(), format!("s.{ext}")).unwrap();
        let mut back = Session::new();
        *back.doc_mut().unwrap() = cadcraft_io::read(&bytes, format!("s.{ext}")).unwrap();
        let find = |s: &Session| s.doc().unwrap().model.iter().find(|e| cadcraft_doc::schedule_of(e).is_some()).map(|e| json!(e.handle.hex()));
        let h = find(&back).unwrap_or_else(|| panic!("{ext}: the table is no schedule any more"));
        back.execute("equipmentedit", &json!({"handles": [units[2]], "capacityKw": 7.0})).unwrap();
        assert_eq!(cells(&back, &h).last().unwrap()[1], "13.00", "{ext}");
    }
}
