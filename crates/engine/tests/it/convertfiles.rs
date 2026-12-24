//! CONVERTFILES: the storeys of a building, each in its own file, converted with one set of choices.

use cadcraft_doc::{Drawing, duct_of, wall_of};
use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use serde_json::json;

/// A storey: the two faces of a wall and of a duct, on layers named after it, `long` mm of each.
fn storey(dir: &std::path::Path, name: &str, long: f64) -> String {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for (layer, y, wide) in [("MUR", 0.0, 200.0), ("GAINE_SOUF", 3000.0, 400.0)] {
        let layer = format!("{name}_{layer}");
        s.execute("layer.new", &json!({"name": layer})).unwrap();
        s.execute("setvar", &json!({"name": "CLAYER", "value": layer})).unwrap();
        for side in [0.0, wide] {
            s.execute("line", &json!({"points": [[0, y + side], [long, y + side]]})).unwrap();
        }
    }
    // A door in the wall, whose name the other storeys do not have.
    let swing = s.execute("line", &json!({"points": [[2000, 0], [2900, 0]]})).unwrap()["handles"].clone();
    s.execute("block", &json!({"name": format!("PORTE_{name}"), "handles": swing, "base": [2000, 0]})).unwrap();
    let path = dir.join(format!("{name}.dxf")).to_string_lossy().into_owned();
    s.execute("saveas", &json!({"path": path})).unwrap();
    path
}

#[test]
fn each_file_is_converted_into_a_copy_with_the_choices_of_another_storey() {
    set_io(IoHooks {
        read: |b, n| cadcraft_io::read(b, n).map_err(|e| e.to_string()),
        write: |d, n| cadcraft_io::write(d, n).map_err(|e| e.to_string()),
        plot: None,
    });
    let dir = std::env::temp_dir().join(format!("cadcraft-convertfiles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = [storey(&dir, "R+1", 6000.0), storey(&dir, "R+2", 9000.0), dir.join("none.dxf").to_string_lossy().into_owned()];
    let before = std::fs::read(&files[0]).unwrap();
    // The choices were made for the ground floor.
    let asked = json!({
        "files": files,
        "plan": {"layers": {"RDC_MUR": "wall", "RDC_GAINE_SOUF": "none"}, "roles": ["wall", "door"], "blocks": {}},
        "ducts": {"layers": [{"name": "RDC_GAINE_SOUF", "as": "auto", "air": "supply", "height": 300}], "blocks": []},
    });
    let r = Session::new().execute("convertfiles", &asked).unwrap();
    let rows = r["files"].as_array().unwrap();
    assert!(rows.len() == 3 && rows[2]["error"].is_string(), "a file that cannot be read does not stop the others: {r}");
    for (row, long) in rows.iter().zip([6000.0, 9000.0]) {
        assert_eq!(row["blocksUnknown"], 1, "its door was read by its name: {row}");
        let mut s = Session::new();
        s.execute("open", &json!({"path": row["saved"]})).unwrap();
        let d = s.doc().unwrap();
        assert_eq!(d.model.iter().filter(|e| wall_of(e).is_some()).count(), 1, "{r}");
        let ducts: Vec<f64> = d.model.iter().filter(|e| duct_of(e).is_some()).filter_map(|e| d.duct_ends(e.handle)).map(|(_, a, b)| a.dist(b)).collect();
        assert!(ducts.len() == 1 && (ducts[0] - long).abs() < 1.0, "each its own length: {ducts:?}");
    }
    assert_eq!(std::fs::read(&files[0]).unwrap(), before, "the drawing itself is left alone");
    // Again: the copies are there, and are not written over unless asked.
    let again = Session::new().execute("convertfiles", &asked).unwrap();
    assert_eq!(again["files"][0]["exists"], true, "{again}");
    std::fs::remove_dir_all(&dir).unwrap();
}
