//! The frame, the glass and the U a window or a door has of its own: in the heating and cooling loads, the styles, the schedule and the files.

use cadcraft_doc::{Drawing, Frame, Glazing, OpeningParams, opening_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

/// A room with two windows of one size in its south wall and a door in its north one; the handles, the door last.
fn room() -> (Session, Vec<Value>) {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let wall = |s: &mut Session, a: [i32; 2], b: [i32; 2]| s.execute("walladd", &json!({"points": [a, b]})).unwrap();
    for (a, b) in [([0, 0], [8000, 0]), ([8000, 0], [8000, 4000]), ([8000, 4000], [0, 4000]), ([0, 4000], [0, 0])] {
        wall(&mut s, a, b);
    }
    s.execute("spaceadd", &json!({"points": [[100, 100], [7900, 100], [7900, 3900], [100, 3900]], "name": "R", "use": "office"})).unwrap();
    let mut add = |x: i32, y: i32, kind: &str| s.execute("openingadd", &json!({"at": [x, y], "type": kind})).unwrap()["handle"].clone();
    let h = vec![add(2000, 0, "window"), add(6000, 0, "window"), add(4000, 4000, "door")];
    (s, h)
}

fn openings(d: &Drawing) -> Vec<OpeningParams> {
    d.model.iter().filter_map(|e| opening_of(e)).collect()
}

fn load(s: &mut Session, key: &str) -> f64 {
    s.execute("heatload", &json!({})).unwrap()["rooms"][0][key].as_f64().unwrap()
}

fn edit(s: &mut Session, h: &Value, key: &str, v: Value) {
    s.execute("openingedit", &json!({"handle": h, key: v})).unwrap();
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b.abs().max(1.0)
}

#[test]
fn each_window_loses_by_its_own_frame_and_glass_and_the_u_of_its_maker_is_before_both() {
    let (mut s, h) = room();
    let loss_of_all = |s: &mut Session, frame: &str| {
        s.execute("heatload", &json!({"frame": frame, "glazing": "doubleArgon"})).unwrap()["rooms"][0]["windowsW"].as_f64().unwrap()
    };
    let (pvc, wood) = (loss_of_all(&mut s, "pvc"), loss_of_all(&mut s, "wood"));
    let metal = loss_of_all(&mut s, "metal");
    assert!(pvc < wood && wood < metal);
    // Left to the general choice, metal, then one of each: half the loss of each.
    edit(&mut s, &h[0], "frame", json!("pvc"));
    assert!(close(load(&mut s, "windowsW"), (pvc + metal) / 2.0));
    edit(&mut s, &h[1], "frame", json!("wood"));
    assert!(close(load(&mut s, "windowsW"), (pvc + wood) / 2.0));
    // A U typed on the second one is before its frame, and the result says so.
    edit(&mut s, &h[1], "u", json!(0.8));
    let r = s.execute("heatload", &json!({})).unwrap();
    assert!(r["rooms"][0]["windowsW"].as_f64().unwrap() < pvc);
    let sources: Vec<&str> = r["openings"].as_array().unwrap().iter().map(|x| x["source"].as_str().unwrap()).collect();
    assert_eq!(sources, ["table", "typed"]);
    // Given back to the general choice, nothing is left of it.
    s.execute("openingedit", &json!({"handles": [h[0], h[1]], "frame": null, "u": null})).unwrap();
    assert!(close(load(&mut s, "windowsW"), metal));
    let data = serde_json::to_string(&openings(s.doc().unwrap())).unwrap();
    assert!(!data.contains("thermal"), "an opening without choices is written as before: {data}");
}

#[test]
fn the_sun_follows_the_glass_of_the_window_and_a_solid_door_lets_none_in() {
    let (mut s, h) = room();
    s.execute("heatload", &json!({"glazing": "doubleArgon"})).unwrap();
    let sun = |s: &mut Session| {
        let r = s.execute("coolload", &json!({})).unwrap();
        r["rooms"][0]["solar"].as_f64().unwrap()
    };
    let before = sun(&mut s);
    edit(&mut s, &h[0], "glazing", json!("tripleArgon"));
    let triple = sun(&mut s);
    assert!(triple < before);
    edit(&mut s, &h[2], "doorKind", json!("insulated"));
    assert!(sun(&mut s) < triple);
    let doors = load(&mut s, "doorsW");
    edit(&mut s, &h[2], "doorKind", json!("metal"));
    assert!(load(&mut s, "doorsW") > doors);
}

#[test]
fn a_window_style_keeps_the_choices_and_what_an_opening_cannot_have_is_refused() {
    let (mut s, h) = room();
    s.execute("openingedit", &json!({"handle": h[0], "frame": "woodMetal", "u": 1.3, "saveStyle": "Rue"})).unwrap();
    edit(&mut s, &h[1], "windowStyle", json!("Rue"));
    let all = openings(s.doc().unwrap());
    assert_eq!(all[0].thermal, all[1].thermal);
    assert_eq!((all[1].thermal.frame, all[1].thermal.u), (Some(Frame::WoodMetal), Some(1.3)));
    for wrong in [json!({"handle": h[0], "doorKind": "wood"}), json!({"handle": h[0], "u": 0}), json!({"handle": h[0], "frame": "paper"})] {
        assert!(s.execute("openingedit", &wrong).is_err(), "{wrong}");
    }
    // The detailed method has no Uf for wood: it keeps the table's, and says so.
    s.execute("openingedit", &json!({"handles": [h[0], h[1]], "u": null})).unwrap();
    let r = s.execute("heatload", &json!({"method": "detailed"})).unwrap();
    assert_eq!(r["openings"][0]["source"], "table");
    // Turned into a door it is a new one.
    edit(&mut s, &h[1], "type", json!("door"));
    assert!(openings(s.doc().unwrap())[1].thermal.is_empty());
}

#[test]
fn the_schedule_and_the_files_say_the_frame_and_the_u_and_ifc_reads_them_back() {
    cadcraft_io::dwg_worker::allow_in_process();
    let (mut s, h) = room();
    s.execute("openingedit", &json!({"handle": h[0], "frame": "wood", "glazing": "doubleArgon"})).unwrap();
    edit(&mut s, &h[2], "u", json!(1.1));
    let r = s.execute("schedule", &json!({"kind": "windows", "columns": ["frame", "glazing", "u"]})).unwrap();
    let rows = r["rows"].as_array().unwrap();
    assert!(rows.iter().any(|x| x[0] == Frame::Wood.material() && x[1] == Glazing::DoubleArgon.describe() && x[2] != ""), "{r}");
    assert!(rows.iter().any(|x| x[0] == "" && x[2] == ""), "the other window says nothing: {r}");

    let d = s.doc().unwrap();
    let xml = d.to_gbxml("plan").unwrap().xml;
    assert_eq!((xml.matches("windowTypeIdRef=\"window\"").count(), xml.matches("windowTypeIdRef=\"window-1\"").count()), (1, 1));
    assert!(xml.contains("<WindowType id=\"window-1\"><Name>Wood"));

    let drawn = openings(d);
    for name in ["o.dxf", "o.dwg", "o.ifc"] {
        let back = cadcraft_io::read(&cadcraft_io::write(d, name).unwrap(), name).unwrap();
        let mut thermal: Vec<_> = openings(&back).iter().map(|o| format!("{:?}{:?}", o.kind, o.thermal)).collect();
        let mut wanted: Vec<_> = drawn.iter().map(|o| format!("{:?}{:?}", o.kind, o.thermal)).collect();
        thermal.sort();
        wanted.sort();
        assert_eq!(thermal, wanted, "{name}");
    }
    // As another program writes it, without what CADCraft keeps for itself.
    let text = String::from_utf8(cadcraft_io::write(d, "o.ifc").unwrap()).unwrap();
    let back = cadcraft_io::read(text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other").as_bytes(), "o.ifc").unwrap();
    let all = openings(&back);
    let wood = all.iter().find(|o| o.thermal.frame == Some(Frame::Wood)).expect("the frame is read from the material");
    assert!(wood.thermal.u.is_some_and(|u| close(u, cadcraft_doc::window_u(Glazing::DoubleArgon, Frame::Wood))));
    assert!(all.iter().any(|o| o.is_door() && o.thermal.u == Some(1.1)));
}

#[test]
fn a_material_name_that_does_not_settle_the_frame_gives_none() {
    for f in Frame::ALL {
        assert_eq!(Frame::of_material(f.material()), Some(f));
    }
    assert_eq!(Frame::of_material("Aluminium RPT"), Some(Frame::MetalBreak));
    assert_eq!(Frame::of_material("Aluminium"), None, "with or without a thermal break is not said");
}
