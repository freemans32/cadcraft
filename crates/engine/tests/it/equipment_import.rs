//! EQUIPMENTIMPORT: a supplier's table becomes models of the drawing, which are placed like the library's.

use cadcraft_doc::{Handle, SheetCell, Workbook, equipment_of};
use cadcraft_engine::Session;
use serde_json::json;

const CSV: &str = "Désignation;Type;Puissance froid (kW);Longueur;Largeur;Hauteur;Débit d'air\nEssai 25;Cassette;2,5;600;600;250;430\nEssai 50;Cassette;5,0;900;900;250;900\nEssai X;Cassette;5,0;;900;250;900\n";

#[test]
fn an_imported_model_is_placed_with_its_values_and_kept_in_the_file() {
    let mut s = Session::new();
    s.execute("setvar", &json!({ "name": "INSUNITS", "value": 4 })).unwrap();
    let seen = s.execute("equipmentimport", &json!({ "text": CSV, "preview": true })).unwrap();
    assert_eq!((seen["models"].as_u64(), seen["added"].as_u64(), seen["refused"][0]["line"].as_u64()), (Some(2), Some(0), Some(4)));
    assert!(s.doc().unwrap().equipment_models.is_empty());
    let r = s.execute("equipmentimport", &json!({ "text": CSV })).unwrap();
    assert_eq!((r["added"].as_u64(), r["refusedCount"].as_u64()), (Some(2), Some(1)));
    // Chosen by its name, as a model of the library.
    let e = s.execute("equipmentadd", &json!({ "at": [0, 0], "model": "essai 50" })).unwrap();
    let h = Handle::parse_hex(e["handle"].as_str().unwrap()).unwrap();
    let of = |s: &Session| s.doc().unwrap().entity(h).and_then(|e| equipment_of(e)).unwrap();
    assert_eq!((of(&s).length_mm, of(&s).capacity_kw, of(&s).air_m3h), (900.0, Some(5.0), Some(900.0)));
    // Another model given to it: its circuit and its address stay.
    s.execute("equipmentedit", &json!({ "handle": h.hex(), "circuit": "TD1-C3", "address": "12" })).unwrap();
    s.execute("equipmentedit", &json!({ "handle": h.hex(), "model": "Essai 25" })).unwrap();
    let now = of(&s);
    assert_eq!((now.length_mm, now.circuit.as_str(), now.address.as_str()), (600.0, "TD1-C3", "12"));
    cadcraft_io::dwg_worker::allow_in_process();
    let d = s.doc().unwrap();
    for name in ["m.dxf", "m.dwg"] {
        let back = cadcraft_io::read(&cadcraft_io::write(d, name).unwrap(), name).unwrap();
        assert_eq!(back.equipment_models, d.equipment_models, "{name}");
    }
    // One undo a step; the import goes as one.
    for _ in 0..4 {
        s.execute("undo", &json!({})).unwrap();
    }
    assert!(s.doc().unwrap().equipment_models.is_empty());
}

#[test]
fn a_workbook_reads_as_the_same_table_and_a_damaged_one_is_refused() {
    cadcraft_engine::cmd::equipmentimport::set_sheet_reader(cadcraft_io::sheet_file::read_xlsx);
    let mut w = Workbook::default();
    let t = |x: &str| SheetCell::text(x);
    w.sheet("Vide", vec![]).unwrap();
    w.sheet(
        "Tarif",
        vec![
            vec![SheetCell::head("Name"), t("Power (W)"), t("Length (cm)"), t("Width"), t("Height")],
            vec![t("A & B"), SheetCell::Num(2500.0), SheetCell::Num(60.5), SheetCell::Num(600.0), t("250")],
        ],
    )
    .unwrap();
    let bytes = w.to_bytes().unwrap();
    let (sheets, rows) = cadcraft_engine::cmd::equipmentimport::table_of_bytes(&bytes, None).unwrap();
    assert_eq!(sheets, ["Vide", "Tarif"]);
    let mut s = Session::new();
    let r = s.execute("equipmentimport", &json!({ "rows": cadcraft_engine::cmd::equipmentimport::rows_json(&rows), "kind": "ducted" })).unwrap();
    assert_eq!(r["added"].as_u64(), Some(1), "{r}");
    let m = &s.doc().unwrap().equipment_models[0];
    assert_eq!((m.name.as_str(), m.capacity_kw, m.length_mm), ("A & B", Some(2.5), 605.0));
    // Cut anywhere, or with a byte changed anywhere, it is refused or read, never a panic.
    let step = (bytes.len() / 400).max(1);
    for i in (0..bytes.len()).step_by(step) {
        let _ = cadcraft_io::sheet_file::read_xlsx(&bytes[..i], None);
        let mut b = bytes.clone();
        b[i] ^= 0xFF;
        let _ = cadcraft_io::sheet_file::read_xlsx(&b, None);
    }
    assert!(cadcraft_io::sheet_file::read_xlsx(b"PK\x03\x04", None).is_err());
}
