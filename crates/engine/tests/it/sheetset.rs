//! SHEETSET: the sheets of a drawing listed, given one title block, numbered, revised, put in order and written in a table.

use cadcraft_doc::{Drawing, EntityKind};
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// Three A3 sheets, the first with a title block.
fn set() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let first = s.doc().unwrap().layouts[0].name.clone();
    let extra: Vec<String> = s.doc().unwrap().layouts.iter().skip(1).map(|l| l.name.clone()).collect();
    for l in extra {
        s.execute("layout.delete", &json!({"name": l})).unwrap();
    }
    s.execute("layout.rename", &json!({"from": first, "to": "RDC"})).unwrap();
    s.execute("pagesetup", &json!({"layout": "RDC", "paper": "A3", "landscape": true})).unwrap();
    for to in ["Etage", "Coupes"] {
        s.execute("layout.copy", &json!({"from": "RDC", "to": to})).unwrap();
    }
    s.execute("layout.set", &json!({"name": "RDC"})).unwrap();
    s.execute(
        "titleblockadd",
        &json!({"paper": "A3", "project": "Maison", "title": "Plan du RDC", "parties": [{"role": "Entreprise", "name": "Atelier", "afterImage": true}],
                "codeValues": ["Atelier", "CVC", "Plan", "", "RDC", "EXE", "01", "A", "25/12/2026", ""]}),
    )
    .unwrap();
    s.execute("layout.set", &json!({"name": "Model"})).unwrap();
    s
}

fn sheet(r: &Value, layout: &str) -> Value {
    r["sheets"].as_array().unwrap().iter().find(|x| x["layout"] == layout).unwrap_or_else(|| panic!("{layout}: {r}")).clone()
}

#[test]
fn the_title_block_of_one_sheet_is_given_to_the_others_and_what_is_theirs_stays() {
    let mut s = set();
    let r = s.execute("sheetset", &json!({})).unwrap();
    assert_eq!((sheet(&r, "RDC")["title"].as_str(), sheet(&r, "RDC")["paper"].as_str()), (Some("Plan du RDC"), Some("A3")), "{r}");
    assert_eq!((sheet(&r, "Etage")["titleBlock"].clone(), r["changed"].clone()), (Value::Null, json!(0)));
    // Without `add` they are left, and it says why.
    let r = s.execute("sheetset", &json!({"from": "RDC"})).unwrap();
    assert_eq!((r["changed"].clone(), r["left"].as_array().unwrap().len()), (json!(0), 2));
    let r = s.execute("sheetset", &json!({"from": "RDC", "add": true, "sheets": [{"layout": "Etage", "title": "Plan de l'étage"}]})).unwrap();
    let etage = sheet(&r, "Etage");
    assert_eq!((etage["title"].as_str(), etage["number"].as_str(), etage["date"].as_str()), (Some("Plan de l'étage"), Some(""), Some("")), "{r}");

    // The project changed on the first sheet and given again: the title of the second stays, one step back undoes it on all.
    let first = sheet(&r, "RDC")["titleBlock"].clone();
    s.execute("titleblockedit", &json!({"handle": first, "project": "Maison B"})).unwrap();
    s.execute("sheetset", &json!({"from": "RDC"})).unwrap();
    let projects = |s: &Session| {
        let d = s.doc().unwrap();
        let blocks = d.layouts.iter().flat_map(|l| l.entities.iter()).filter_map(|e| cadcraft_doc::titleblock_of(e));
        blocks.map(|t| (t.project, t.title, t.parties.len())).collect::<Vec<_>>()
    };
    assert!(projects(&s).iter().all(|p| p.0 == "Maison B" && p.2 == 1), "{:?}", projects(&s));
    assert!(projects(&s).iter().any(|p| p.1 == "Plan de l'étage"));
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(projects(&s).iter().filter(|p| p.0 == "Maison B").count(), 1);
}

#[test]
fn sheets_are_numbered_in_their_order_and_a_revision_goes_to_the_ones_named() {
    let mut s = set();
    let r = s.execute("sheetset", &json!({"order": ["Etage", "RDC", "Coupes"], "numbering": {}})).unwrap();
    assert_eq!(sheet(&r, "RDC")["number"], "01", "a sheet without a title block takes no number: {r}");
    s.execute("sheetset", &json!({"from": "RDC", "add": true, "order": ["Coupes", "RDC", "Etage"], "numbering": {"prefix": "CVC-", "start": 9}}))
        .unwrap();
    let r = s.execute("sheetset", &json!({"layouts": ["etage"], "revision": {"index": "B", "date": "26/12/2026", "nature": "Gaines"}})).unwrap();
    let said: Vec<(&str, &str, &str)> = r["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["layout"].as_str().unwrap(), x["number"].as_str().unwrap(), x["index"].as_str().unwrap()))
        .collect();
    assert_eq!(said, [("Coupes", "CVC-09", ""), ("RDC", "CVC-10", "A"), ("Etage", "CVC-11", "B")]);
    for wrong in [
        json!({"order": ["RDC"]}),
        json!({"layouts": ["Toiture"]}),
        json!({"from": "Toiture"}),
        json!({"revision": {"nature": "x"}}),
        json!({"numbering": {"digits": 40}}),
        json!({"sheets": [{"layout": "RDC", "title": "x".repeat(500)}]}),
    ] {
        assert!(s.execute("sheetset", &wrong).is_err(), "{wrong}");
    }
    assert_eq!(s.execute("sheetset", &json!({})).unwrap()["sheets"], r["sheets"], "a refused call changes nothing");
}

#[test]
fn the_scale_is_that_of_the_views_and_the_table_of_sheets_follows_the_title_blocks() {
    let mut s = set();
    s.execute("layout.set", &json!({"name": "RDC"})).unwrap();
    s.execute("mview", &json!({"p1": [10, 10], "p2": [200, 150]})).unwrap();
    let views: Vec<_> = s.doc().unwrap().layouts[0].entities.iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).map(|e| e.handle).collect();
    for h in views {
        s.doc_mut()
            .unwrap()
            .modify_entity(h, |e| {
                if let EntityKind::Viewport(v) = &mut e.kind {
                    v.view_height = v.height * 50.0;
                }
            })
            .unwrap();
    }
    let r = s.execute("sheetset", &json!({"viewScales": true})).unwrap();
    assert_eq!((sheet(&r, "RDC")["viewScale"].as_str(), sheet(&r, "RDC")["scale"].as_str()), (Some("1:50"), Some("1:50")), "{r}");

    let t = s.execute("schedule", &json!({"kind": "sheets", "columns": ["number", "title"], "at": [20, 200]})).unwrap();
    assert_eq!(t["rows"].as_array().unwrap().len(), 3, "{t}");
    s.execute("sheetset", &json!({"sheets": [{"layout": "RDC", "number": "77"}]})).unwrap();
    let h = cadcraft_doc::Handle::parse_hex(t["handle"].as_str().unwrap()).unwrap();
    let EntityKind::Table(table) = &s.doc().unwrap().entity(h).unwrap().kind else { panic!("a table") };
    assert!(table.cells.iter().flatten().any(|c| c.text == "77"), "the list follows");
}
