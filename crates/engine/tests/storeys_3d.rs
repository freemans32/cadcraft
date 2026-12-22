//! perso-3d (FORK-3D.md): STOREYATTACH puts a building together from one drawing file per storey.
#![cfg(feature = "3d")]

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::{HVal, HvacUnits};
use serde_json::json;

#[path = "support/temp_dir.rs"]
mod temp_dir;

fn io() {
    set_io(IoHooks {
        read: |b, n| cadcraft_io::read(b, n).map_err(|e| e.to_string()),
        write: |d, n| cadcraft_io::write(d, n).map_err(|e| e.to_string()),
        plot: None,
    });
    cadcraft_io::dwg_worker::allow_in_process();
}

/// A storey drawn in metres with a wall 5 m long, saved as `name`.
fn storey(dir: &std::path::Path, name: &str) -> String {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(6));
    s.execute("walladd", &json!({ "points": [[0, 0], [5, 0]], "height": 2500 })).unwrap();
    let path = dir.join(name).to_string_lossy().into_owned();
    s.execute("saveas", &json!({ "path": path })).unwrap();
    path
}

/// Two files attached one after the other stand one on the other, as volumes, at the drawing's
/// scale; saved and reopened, they still do. A file that isn't there adds no level.
#[test]
fn storeys_in_files_of_their_own_stand_one_on_the_other() {
    io();
    let dir = temp_dir::TempDir::new("storeys-3d");
    let (ground, first) = (storey(&dir, "Ground.dwg"), storey(&dir, "First.dxf"));
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    assert_eq!(HvacUnits::of(s.doc().unwrap()).mm_per_unit, 1.0);
    s.execute("storeyattach", &json!({ "path": ground, "height": 3000 })).unwrap();
    let r = s.execute("storeyattach", &json!({ "path": first, "level": "R+1" })).unwrap();
    assert_eq!((r["elevation"].as_f64(), r["scale"].as_f64()), (Some(3000.0), Some(1000.0)), "{r}");
    assert!(s.execute("storeyattach", &json!({ "path": dir.join("none.dwg").to_string_lossy() })).is_err());
    assert!(s.execute("storeyattach", &json!({ "path": ground, "level": "R+1", "elevation": 9000 })).is_err(), "a level there keeps its heights");
    // A file of the same name in another folder is a storey of its own.
    std::fs::create_dir_all(dir.join("b")).unwrap();
    let other = storey(&dir.join("b"), "Ground.dwg");
    let r = s.execute("storeyattach", &json!({ "path": other, "level": "R+2" })).unwrap();
    assert_eq!((r["elevation"].as_f64(), r["name"].as_str()), (Some(5800.0), Some("Ground-R+2")), "{r}");
    s.execute("u", &json!({})).unwrap();
    let names = |s: &Session| s.doc().unwrap().levels().iter().map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s), ["Ground", "R+1"]);

    let stands = |s: &Session| {
        let (lo, hi) = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().unwrap();
        assert!(lo.z.abs() < 1.0 && (hi.z - 5500.0).abs() < 1.0, "from the ground to the head of the upper walls: {lo:?} {hi:?}");
        assert!(hi.x - lo.x > 4900.0 && hi.x - lo.x < 5300.0, "{lo:?} {hi:?}");
    };
    stands(&s);
    let whole = dir.join("Building.dwg").to_string_lossy().into_owned();
    s.execute("saveas", &json!({ "path": whole })).unwrap();
    let mut again = Session::new();
    again.execute("open", &json!({ "path": whole })).unwrap();
    stands(&again);
}

/// The quantities of the storeys attached are counted, one line a storey, each façade by the way it faces once turned as its drawing is.
#[test]
fn the_building_adds_up_the_storeys_attached() {
    io();
    let dir = temp_dir::TempDir::new("storeys-3d-takeoff");
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(6));
    s.execute("walladd", &json!({ "points": [[0, 0], [10, 0], [10, 6], [0, 6]], "closed": true, "height": 2500 })).unwrap();
    s.execute("openingadd", &json!({ "at": [5, 0], "type": "window", "width": 2000, "height": 1000 })).unwrap();
    let path = dir.path_str("Plan.dwg");
    s.execute("saveas", &json!({ "path": path })).unwrap();
    let mut b = Session::new();
    b.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    b.execute("storeyattach", &json!({ "path": path, "level": "A" })).unwrap();
    b.execute("storeyattach", &json!({ "path": path, "level": "B", "rotation": 90 })).unwrap();
    let book = dir.path_str("Building.xlsx");
    let r = b.execute("buildingtakeoff", &json!({ "path": book, "lang": "fr" })).unwrap();
    assert!(std::fs::read(&book).unwrap().starts_with(b"PK"));
    assert_eq!(r["storeys"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!((r["totals"]["windows"].as_u64(), r["warnings"].as_array().unwrap().len()), (Some(2), 0), "{r}");
    let side = |k: usize, n: &str| r["storeys"][k]["facades"].as_array().unwrap().iter().find(|f| f["side"] == n).cloned().unwrap_or_default();
    // The window looks south on A; on B, turned a quarter to the left, east.
    assert_eq!((side(0, "S")["openingsM2"].as_f64(), side(0, "E")["openingsM2"].as_f64()), (Some(2.0), Some(0.0)), "{r}");
    assert_eq!((side(1, "E")["openingsM2"].as_f64(), side(1, "S")["openingsM2"].as_f64()), (Some(2.0), Some(0.0)), "{r}");
    let long = side(0, "S")["grossM2"].as_f64().unwrap();
    assert!(long > side(0, "E")["grossM2"].as_f64().unwrap() && (24.0..27.0).contains(&long), "{r}");
    // North at the left of the plan: the bottom of the plan looks west.
    b.doc_mut().unwrap().header.set("NORTHDIRECTION", HVal::Real(std::f64::consts::FRAC_PI_2));
    let r = b.execute("buildingtakeoff", &json!({})).unwrap();
    let at = |n: &str| r["storeys"][0]["facades"].as_array().unwrap().iter().find(|f| f["side"] == n).and_then(|f| f["openingsM2"].as_f64());
    assert_eq!(at("W"), Some(2.0), "{r}");
}
