//! ETRANSMIT: the drawing and what it refers to in one zip that opens elsewhere; the drawing stays as it was, and a file that is not what the drawing says
//! is not sent.

use std::path::Path;

use cadcraft_doc::{Drawing, EntityKind, Raster};
use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_image_decoder, set_io};
use serde_json::{Value, json};

fn hooks() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    set_image_decoder(|b| cadcraft_io::raster::decode(b).map_err(|e| e.to_string()));
}

/// The files of a zip whose parts are stored.
fn unzip(z: &[u8]) -> Vec<(String, Vec<u8>)> {
    let n = |at: usize, len: usize| z[at..at + len].iter().rev().fold(0usize, |a, b| a << 8 | usize::from(*b));
    let (mut at, mut out) = (0, Vec::new());
    while z[at..].starts_with(b"PK\x03\x04") {
        let (size, name) = (n(at + 18, 4), n(at + 26, 2));
        let start = at + 30 + name + n(at + 28, 2);
        out.push((String::from_utf8(z[at + 30..at + 30 + name].to_vec()).unwrap(), z[start..start + size].to_vec()));
        at = start + size;
    }
    out
}

fn save(path: &Path, build: impl FnOnce(&mut Session)) {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    build(&mut s);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, cadcraft_io::write(s.doc().unwrap(), "x.dxf").unwrap()).unwrap();
}

fn png(side: u32) -> Vec<u8> {
    cadcraft_io::raster::encode_png(&Raster::new(side, side, vec![200; (side * side * 4) as usize]).unwrap()).unwrap()
}

#[test]
fn the_zip_opens_elsewhere_with_its_references_and_keeps_out_what_is_not_a_picture() {
    hooks();
    let dir = std::env::temp_dir().join(format!("cadcraft-etransmit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
    // Two pictures of the same name in two folders, a reference that has a reference of its own.
    for (folder, side) in [("a", 4), ("b", 8)] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join("logo.png"), png(side)).unwrap();
    }
    save(&dir.join("fonds/trame.dxf"), |s| drop(s.execute("line", &json!({"points": [[0, 0], [5000, 0]]})).unwrap()));
    save(&dir.join("fonds/étage.dxf"), |s| {
        s.execute("line", &json!({"points": [[0, 0], [0, 5000]]})).unwrap();
        s.execute("xattach", &json!({"path": at("fonds/trame.dxf")})).unwrap();
    });
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("xattach", &json!({"path": at("fonds/étage.dxf")})).unwrap();
    for f in ["a", "b"] {
        s.execute("imageattach", &json!({"path": at(&format!("{f}/logo.png")), "at": [0, 0]})).unwrap();
    }
    s.execute("saveas", &json!({"path": at("plan.dxf")})).unwrap();
    // A drawing received from elsewhere can call any file its picture.
    std::fs::write(dir.join("secret.png"), "mot de passe").unwrap();
    let (first, before) = {
        let e = s.doc().unwrap().model.iter().find(|e| matches!(e.kind, EntityKind::Image(_))).unwrap();
        (e.handle, e.clone())
    };
    let mut copy = cadcraft_doc::Entity::clone(&before);
    if let EntityKind::Image(i) = &mut copy.kind {
        i.path = at("secret.png");
    }
    s.add_entity(copy.kind).unwrap();
    let undo = s.state().unwrap().revision;

    let r = s.execute("etransmit", &json!({"path": at("envoi"), "lang": "fr"})).unwrap();
    assert_eq!(r["missing"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect::<Vec<_>>(), ["secret.png"], "{r}");
    assert_eq!((s.state().unwrap().revision, s.doc().unwrap().entity(first).unwrap()), (undo, &before), "the drawing is not changed");
    let files = unzip(&std::fs::read(at("envoi.zip")).unwrap());
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["plan.dxf", "étage.dxf", "logo.png", "logo-2.png", "trame.dxf", "contenu.txt"]);
    let text = String::from_utf8(files.last().unwrap().1.clone()).unwrap();
    assert!(text.contains("secret.png") && !text.contains("mot de passe") && !text.contains(&*dir.to_string_lossy()), "{text}");

    // Opened in a folder of its own, once the first files are gone.
    for f in ["a", "b", "fonds"] {
        std::fs::remove_dir_all(dir.join(f)).unwrap();
    }
    std::fs::create_dir_all(dir.join("recu")).unwrap();
    for (name, bytes) in &files {
        std::fs::write(dir.join("recu").join(name), bytes).unwrap();
    }
    let mut other = Session::new();
    other.execute("open", &json!({"path": at("recu/plan.dxf")})).unwrap();
    let x = other.execute("xref", &Value::Null).unwrap();
    assert_eq!(x["xrefs"][0]["status"], "Loaded", "{x}");
    let d = other.doc().unwrap();
    assert!(d.blocks.values().any(|b| b.name.contains('|') && !b.entities.is_empty()), "the reference of the reference is there too");
    let widths: Vec<u32> =
        d.model.iter().filter_map(|e| if let EntityKind::Image(i) = &e.kind { d.rasters.get(&i.path).map(|r| r.width()) } else { None }).collect();
    assert_eq!(widths, [4, 8], "each picture is its own");
    std::fs::remove_dir_all(&dir).unwrap();
}
