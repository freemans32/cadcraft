//! An IFC object brought in the open drawing by IMPORT and INSERT: its size in the units of the drawing, and its copy in the library of models.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::{BlockBoundsCache, extent_bounds_cached};
use serde_json::json;

#[path = "support/temp_dir.rs"]
mod temp_dir;

/// A box 1.2 m × 0.6 m × 0.5 m, in metres, far from the origin.
const BOX: &str = "ISO-10303-21;DATA;#1=IFCPROJECT('p',$,'P',$,$,$,$,$,#2);#2=IFCUNITASSIGNMENT((#3));#3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\
    #4=IFCCARTESIANPOINT((50.,20.,3.));#5=IFCAXIS2PLACEMENT3D(#4,$,$);#6=IFCLOCALPLACEMENT($,#5);#7=IFCDIRECTION((0.,0.,1.));\
    #8=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,1.2,0.6);#9=IFCEXTRUDEDAREASOLID(#8,$,#7,0.5);#10=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#9));\
    #11=IFCPRODUCTDEFINITIONSHAPE($,$,(#10));#12=IFCBUILDINGELEMENTPROXY('x',$,'Box',$,$,#6,#11,$,$);ENDSEC;END-ISO-10303-21;";

#[test]
fn an_ifc_object_comes_in_at_its_size_and_is_kept_in_the_library() {
    set_io(IoHooks { read: |b, n| cadcraft_io::read(b, n).map_err(|e| e.to_string()), write: |_, _| Err("no writer".into()), plot: None });
    let dir = temp_dir::TempDir::new("insert-ifc");
    let (file, kept) = (dir.join("box.ifc"), dir.join("models"));
    std::fs::write(&file, BOX).unwrap();
    let (file, kept) = (file.to_string_lossy().into_owned(), kept.to_string_lossy().into_owned());
    for (unit, per_mm) in [(4, 1.0), (5, 0.1), (6, 0.001)] {
        for insert in [false, true] {
            let mut s = Session::new();
            s.doc_mut().unwrap().header.set_i64("INSUNITS", unit);
            if insert {
                s.execute("insert", &json!({ "file": file, "at": [10, 20] })).unwrap();
            } else {
                let r = s.execute("import", &json!({ "path": file, "at": [10, 20] })).unwrap();
                assert_eq!(r["library"]["needsFolder"], true, "no folder yet: said, and nothing is written");
            }
            let d = s.doc().unwrap();
            let e = d.model.iter().last().unwrap();
            let b = extent_bounds_cached(d, e, &mut BlockBoundsCache::default());
            let (size, c) = (b.max - b.min, b.center());
            assert!((size.x - 1200.0 * per_mm).abs() < 1e-3 && (size.y - 600.0 * per_mm).abs() < 1e-3, "{unit} {insert}: {size:?}");
            assert!((c.x - 10.0).abs() < 1e-3 && (c.y - 20.0).abs() < 1e-3, "{unit} {insert}: {c:?}");
        }
    }
    let mut s = Session::new();
    s.execute("modellibrary", &json!({ "folder": kept })).unwrap();
    let r = s.execute("import", &json!({ "path": file })).unwrap();
    assert!(std::path::Path::new(r["library"]["filed"].as_str().unwrap()).starts_with(&kept));
    // The Blocks palette lists it, and it is placed from there.
    let listed = s.execute("blocklibrary", &json!({ "path": kept })).unwrap();
    assert_eq!(listed["files"].as_array().unwrap().len(), 1, "{listed}");
    s.execute("blocklibimport", &json!({ "path": listed["files"][0]["file"], "name": "Again" })).unwrap();
    s.execute("insert", &json!({ "name": "Again", "at": [0, 0] })).unwrap();
    // Switched off, nothing is copied.
    std::fs::remove_file(listed["files"][0]["file"].as_str().unwrap()).unwrap();
    s.execute("modellibrary", &json!({ "copy": false })).unwrap();
    assert!(s.execute("import", &json!({ "path": file })).unwrap().get("library").is_none());
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 0);
}
