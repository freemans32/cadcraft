//! perso-3d (FORK-3D.md): STOREYATTACH puts a building together from one drawing file per storey.
#![cfg(feature = "3d")]

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::{EntityKind, HVal, HvacUnits};
use serde_json::{Value, json};

#[path = "support/temp_dir.rs"]
mod temp_dir;

fn io() {
    set_io(IoHooks {
        read: |b, n| cadcraft_io::read(b, n).map_err(|e| e.to_string()),
        write: |d, n| cadcraft_io::write(d, n).map_err(|e| e.to_string()),
        plot: None,
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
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
    // Each face of a storey says which of its objects it belongs to, and that object can be shown alone.
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    for t in &scene.tris {
        let Some(e) = s.doc().unwrap().entity(t.handle) else { panic!("a face of no object") };
        let EntityKind::Insert(i) = &e.kind else { panic!("a storey is a reference") };
        assert!(s.doc().unwrap().block(&i.block).unwrap().entities.iter().any(|x| x.handle == t.part));
    }
    let one = scene.only(scene.tris[0].handle, scene.tris[0].part);
    assert!(!one.tris.is_empty() && one.tris.iter().all(|t| t.part == scene.tris[0].part));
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

/// Two storeys side by side in one drawing, each shown by its layout: each gets a drawing of its own, and they stand on one another by
/// the walls they share, though the sheets do not show them at the same place.
#[test]
fn a_drawing_of_every_storey_side_by_side_becomes_a_building() {
    io();
    let dir = temp_dir::TempDir::new("storeys-3d-split");
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    s.execute("layer", &json!({ "name": "MURS" })).ok();
    s.execute("setvar", &json!({ "name": "CLAYER", "value": "MURS" })).ok();
    // A plan of walls of different lengths, 200 thick, drawn 50 m further for the first floor, which has one more wall.
    let wall = |s: &mut Session, dx: f64, a: [f64; 2], b: [f64; 2]| {
        s.execute("rectang", &json!({ "p1": [a[0] + dx, a[1]], "p2": [b[0] + dx, b[1]] })).unwrap()
    };
    for dx in [0.0, 50_000.0] {
        for (a, b) in [
            ([0.0, 0.0], [9000.0, 200.0]),
            ([0.0, 200.0], [200.0, 6000.0]),
            ([8800.0, 200.0], [9000.0, 5000.0]),
            ([200.0, 5800.0], [7300.0, 6000.0]),
            ([3000.0, 200.0], [3200.0, 4100.0]),
        ] {
            wall(&mut s, dx, a, b);
        }
    }
    wall(&mut s, 50_000.0, [5000.0, 200.0], [5200.0, 2900.0]);
    s.execute("layout.new", &json!({ "name": "A02 - R+1", "window": [[48_000, -2000], [62_000, 8000]] })).unwrap();
    s.execute("layout.new", &json!({ "name": "A01 - RDC 1-50", "window": [[-1000, -1500], [13_000, 8500]] })).unwrap();
    let plan = dir.path_str("Plan.dwg");
    s.execute("saveas", &json!({ "path": plan })).unwrap();
    let before = s.doc().unwrap().model.len();
    let r = s.execute("storeyfind", &json!({})).unwrap();
    let used: Vec<_> = r["storeys"].as_array().unwrap().iter().filter(|x| x["use"] == json!(true)).collect();
    assert_eq!(used.iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), ["RDC", "R+1"], "{r}");
    assert!(
        (used[1]["shift"][0].as_f64().unwrap() + 50_000.0).abs() < 1.0
            && used[1]["shift"][1].as_f64().unwrap().abs() < 1.0
            && used[1]["aligned"] == json!(true),
        "{r}"
    );
    let folder = dir.join("out").to_string_lossy().into_owned();
    let r = s.execute("storeysplit", &json!({ "folder": folder, "height": 3000 })).unwrap();
    assert_eq!(r["storeys"].as_array().unwrap().len(), 2, "{r}");
    // The building is open; both floors stand on the same walls, 3 m high each, and the first plan is as it was.
    let (lo, hi) = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().unwrap();
    assert!((hi.x - lo.x - 9000.0).abs() < 50.0 && (hi.z - lo.z - 6000.0).abs() < 50.0, "{lo:?} {hi:?}");
    assert!(s.docs.iter().any(|d| d.path.as_deref() == Some(plan.as_str()) && d.doc.model.len() == before));
    s.execute("document.switch", &json!({ "index": 0 })).unwrap();
    for (p, why) in [
        (json!({ "folder": folder }), "already there"),
        (json!({}), "folder"),
        (json!({ "folder": folder, "height": 5 }), "high"),
        (json!({ "folder": folder, "storeys": [{ "layout": "no" }] }), "no layout"),
    ] {
        let e = s.execute("storeysplit", &p).unwrap_err().to_string();
        assert!(e.contains(why), "{p}: {e}");
    }
}

/// A folder with a drawing per storey becomes a building: the storeys are told by the names of the files, the converted copy is taken before the
/// plan it was made from, and a storey drawn elsewhere is put on the walls it shares with the others.
#[test]
fn a_folder_of_storeys_becomes_a_building() {
    io();
    let dir = temp_dir::TempDir::new("storeys-3d-folder");
    let storey = |name: &str, dx: f64, walls: bool, high: f64| {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        for path in [
            json!([[dx, 0], [dx + 9000.0, 0], [dx + 9000.0, 5000], [dx, 5000], [dx, 0]]),
            json!([[dx + 3000.0, 0], [dx + 3000.0, 4100]]),
            json!([[dx + 3000.0, 4100], [dx + 7300.0, 4100]]),
        ] {
            let command = if walls { "walladd" } else { "line" };
            s.execute(command, &if walls { json!({"points": path, "height": high}) } else { json!({"points": path}) }).unwrap();
        }
        s.execute("saveas", &json!({"path": dir.path_str(name)})).unwrap();
    };
    storey("RDC.dwg", 0.0, false, 0.0);
    storey("RDC - converti.dwg", 0.0, true, 3000.0);
    // The roof has no wall, only its slab: the walls under it stop where it begins.
    let mut roof = Session::new();
    roof.execute("new", &json!({"units": "metric"})).unwrap();
    roof.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    roof.execute("slabadd", &json!({"points": [[0, 0], [9000, 0], [9000, 5000], [0, 5000]], "thickness": 250, "elevation": 0, "kind": "roof"})).unwrap();
    roof.execute("saveas", &json!({"path": dir.path_str("Toiture.dwg")})).unwrap();
    storey("SS1.dwg", 0.0, true, 2500.0);
    storey("R+1.dwg", 20_000.0, true, 3000.0);
    std::fs::write(dir.join("R+2.dxf"), b"not a drawing").unwrap();
    let folder = dir.join("").to_string_lossy().into_owned();
    let mut s = Session::new();
    let r = s.execute("buildingassemble", &json!({"folder": folder, "preview": true})).unwrap();
    let rows = r["storeys"].as_array().unwrap();
    let used: Vec<_> = rows.iter().filter(|x| x["use"] == json!(true)).collect();
    assert_eq!(used.iter().map(|x| (x["rank"].as_i64().unwrap(), x["elevation"].as_f64().unwrap())).collect::<Vec<_>>(), [(-1, -2500.0), (0, 0.0), (1, 3000.0), (1000, 6250.0)], "{r}");
    assert!(used[1]["path"].as_str().unwrap().ends_with("converti.dwg"), "{r}");
    assert!((used[2]["at"][0].as_f64().unwrap() + 20_000.0).abs() < 1.0 && used[..3].iter().all(|x| x["aligned"] == json!(true)), "{r}");
    assert!(rows.iter().any(|x| x["error"].is_string()), "a file that can't be read is said: {r}");
    assert!(!std::path::Path::new(r["building"].as_str().unwrap()).exists(), "a preview writes nothing");
    let r = s.execute("buildingassemble", &json!({"folder": folder})).unwrap();
    let (lo, hi) = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().unwrap();
    assert!((hi.x - lo.x - 9200.0).abs() < 250.0 && (hi.z - lo.z - 8750.0).abs() < 100.0, "{lo:?} {hi:?} {r}");
    // Two drawings of a level stand on it together, and what is asked is taken as it is.
    let again = json!({"building": dir.path_str("two.dwg"), "storeys": [
        {"path": dir.path_str("RDC.dwg"), "name": "RDC", "at": [0, 0]}, {"path": dir.path_str("RDC - converti.dwg"), "name": "RDC", "height": 3200}]});
    s.execute("buildingassemble", &again).unwrap();
    let levels = s.doc().unwrap().levels();
    assert!(levels.len() == 1 && (levels[0].height_mm - 3200.0).abs() < 1e-6 && levels[0].elevation_mm.abs() < 1e-6, "{levels:?}");
    for (p, why) in [
        (json!({"folder": folder}), "already there"),
        (json!({}), "required"),
        (json!({"storeys": [{"path": dir.path_str("R+2.dxf")}]}), "R+2"),
        (json!({"storeys": [{"path": dir.path_str("RDC.dwg"), "height": 5}]}), "high"),
        (json!({"storeys": [{"path": dir.path_str("RDC.dwg")}], "building": dir.path_str("RDC.dwg"), "overwrite": true}), "over one of its storeys"),
    ] {
        let e = s.execute("buildingassemble", &p).unwrap_err().to_string();
        assert!(e.contains(why), "{p}: {e}");
    }
}

/// Where a duct or a pipe turns, the elbow meets both lengths: nothing is left open between them.
#[test]
fn an_elbow_joins_its_two_lengths() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let runs = [
        ("ductadd", json!({"points": [[0, 0], [3000, 0], [3000, 3000]], "diameter": 315})),
        ("ductadd", json!({"points": [[0, 10000], [3000, 10000], [3000, 13000]], "width": 500, "height": 250})),
        ("pipeadd", json!({"points": [[0, 20000], [3000, 20000], [3000, 23000]], "service": "hotWater", "dn": 50})),
        ("pipeadd", json!({"points": [[0, 30000], [3000, 30000], [3000, 33000]], "service": "refrigerantPair"})),
    ];
    for (command, params) in runs {
        let r = s.execute(command, &params).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let corners = |k: usize| {
            let name = r["handles"][k].as_str().unwrap();
            scene.tris.iter().filter(|t| format!("{:X}", t.handle.0) == name).flat_map(|t| t.p).collect::<Vec<_>>()
        };
        let (one, two) = (corners(0), corners(1));
        // The ends overlap by a hair, so the corners that face each other are within 3 mm.
        let mut met: Vec<_> =
            one.iter().filter(|p| two.iter().any(|q| (**p - *q).len() < 3.0)).map(|p| (p.y.round() as i64, p.z.round() as i64)).collect();
        met.sort_unstable();
        met.dedup();
        assert!(met.len() >= 4, "{command} {params}: {met:?}");
    }
}

/// A drain falls towards its outlet from run to run, without a step; a run that joins it on the way starts from the height it has there.
#[test]
fn drains_fall_to_their_outlet() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let mut handles = Vec::new();
    for points in [json!([[0, 0], [5000, 0]]), json!([[5000, 0], [9000, 0]]), json!([[7000, 3000], [7000, 0]])] {
        let r = s.execute("pipeadd", &json!({"points": points, "service": "condensate", "dn": 32})).unwrap();
        handles.push(r["handles"][0].as_str().unwrap().to_string());
    }
    let d = s.doc_mut().unwrap();
    let pipes: Vec<_> = d.model.iter().filter_map(|e| Some((e.handle, cadcraft_engine::doc::pipe_of(e)?))).collect();
    for (h, mut p) in pipes {
        (p.slope_pct, p.flow_forward) = (Some(2.0), Some(true));
        d.regenerate_pipe(h, &p).unwrap();
    }
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    let low = |k: usize, x: f64, y: f64| {
        let near = scene.tris.iter().filter(|t| format!("{:X}", t.handle.0) == handles[k]).flat_map(|t| t.p);
        near.filter(|p| (p.x - x).hypot(p.y - y) < 40.0).map(|p| p.z).fold(f64::MAX, f64::min)
    };
    let outlet = low(1, 9000.0, 0.0);
    assert!((low(0, 0.0, 0.0) - outlet - 180.0).abs() < 2.0, "2 % over 9 m: {} {outlet}", low(0, 0.0, 0.0));
    assert!((low(0, 5000.0, 0.0) - low(1, 5000.0, 0.0)).abs() < 2.0, "no step between the runs");
    assert!((low(2, 7000.0, 0.0) - outlet - 40.0).abs() < 2.0, "the branch joins it where it is: {}", low(2, 7000.0, 0.0) - outlet);
}

/// A reducer between two rectangular ducts goes from the section of the one to that of the other, their undersides level.
#[test]
fn a_rectangular_reducer_takes_the_height_of_the_duct_it_meets() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "width": 600, "height": 400})).unwrap();
    let small = s.execute("ductadd", &json!({"points": [[4000, 0], [8000, 0]], "width": 300, "height": 200})).unwrap();
    let small = small["handles"][0].as_str().unwrap().to_string();
    let d = s.doc_mut().unwrap();
    let (h, mut p) =
        d.model.iter().find(|e| format!("{:X}", e.handle.0) == small).and_then(|e| Some((e.handle, cadcraft_engine::doc::duct_of(e)?))).unwrap();
    (p.reducer, p.trim_start_mm) = (Some(cadcraft_engine::doc::DuctReducer { from_mm: 600.0, at_end: false, across_mm: 0.0, from_size: None }), 0.0);
    d.regenerate_duct(h, &p).unwrap();
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    let span = |mine: bool| {
        let z = scene.tris.iter().filter(|t| (format!("{:X}", t.handle.0) == small) == mine).flat_map(|t| t.p).filter(|p| (p.x - 4000.0).abs() < 1.0);
        z.fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)))
    };
    let (a, b) = (span(true), span(false));
    assert!((a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0, "{a:?} {b:?}");
}

/// A photovoltaic field on a roof lies over the pan it was put on, all of it, at its slope; one on a flat roof has its feet on the ground.
#[test]
fn photovoltaic_modules_lie_over_their_roof() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    s.execute("roofadd", &json!({"points": [[0, 0], [10000, 0], [10000, 8000], [0, 8000]], "kind": "gable", "pitch": 30, "angle": 0})).unwrap();
    let of = |s: &mut Session, p: serde_json::Value| {
        let r = s.execute("pvadd", &p).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let mine = |t: &&cadcraft_3d_render::Tri| format!("{:X}", t.handle.0) == r["handle"].as_str().unwrap();
        (scene.tris.iter().filter(mine).flat_map(|t| t.p).collect::<Vec<_>>(), r)
    };
    let (points, r) = of(&mut s, json!({"at": [1500, 800], "rows": 2, "columns": 4}));
    let d = s.doc().unwrap();
    let roof = d.model.iter().find_map(|e| cadcraft_engine::doc::roof_of(e)).unwrap();
    let clearance = d.model.iter().find_map(|e| cadcraft_engine::doc::pv_array_of(e)).unwrap().clearance_mm;
    assert_eq!(r["modules"], json!(8));
    for p in points {
        let (_, _, z) = cadcraft_engine::doc::roof_plane_at(&roof, p.xy()).unwrap();
        assert!(p.z > z && p.z < z + 2.0 * clearance, "{p:?} over {z}");
    }
    let (points, _) = of(&mut s, json!({"at": [20000, 0], "support": "ballast", "rows": 2, "columns": 3}));
    let low = points.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    assert!(low.abs() < 1e-6, "{low}");
}

/// Each string of a field is a band on its modules, in a colour of its own, just over the glass; no string, no band.
#[test]
fn photovoltaic_strings_run_over_their_modules() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let h = s.execute("pvadd", &json!({"at": [0, 0], "support": "ballast", "rows": 2, "columns": 6})).unwrap()["handle"].clone();
    let colours = |s: &Session| cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).tris.iter().map(|t| (t.rgb, t.p)).collect::<Vec<_>>();
    let bare = colours(&s);
    s.execute("pvstring", &json!({"handle": h, "size": 6})).unwrap();
    let bands: Vec<_> = colours(&s).into_iter().filter(|x| !bare.iter().any(|b| b.0 == x.0)).collect();
    assert!(bands.iter().any(|x| x.0 != bands[0].0), "a colour each");
    let field = s.doc().unwrap().model.iter().find_map(|e| cadcraft_engine::doc::pv_array_of(e)).unwrap();
    let top = field.modules().iter().flat_map(|m| m.heights_mm).fold(0.0, f64::max) + field.module.thickness_mm;
    assert!(bands.iter().flat_map(|x| x.1).all(|p| p.z > field.elevation_mm && p.z < top));

    // On micro-inverters instead, a box hangs under one module of each group: twice as many for single modules as for pairs.
    let faces = |s: &mut Session, n: u32| {
        s.execute("pvedit", &json!({"handle": h, "microModules": n})).unwrap();
        colours(s).len()
    };
    // Micro-inverters take the place of the strings: counted once those are gone.
    faces(&mut s, 2);
    let (none, pairs, single) = (faces(&mut s, 0), faces(&mut s, 2), faces(&mut s, 1));
    assert!(pairs > none && single - none == 2 * (pairs - none), "{none} {pairs} {single}");
}

/// A probe with no height of its own sits on the duct beside its symbol, a water one on the pipe, and one with nothing beside it is not drawn.
#[test]
fn control_devices_sit_on_the_run_beside_them() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "width": 400, "height": 200, "altitude": 2.6})).unwrap();
    s.execute("pipeadd", &json!({"points": [[0, 350], [4000, 350]], "service": "chilledWater", "dn": 50, "insulation": 30, "altitude": 2.0}))
        .unwrap();
    let mut of = |kind: &str, x: f64, y: f64| {
        s.execute("controladd", &json!({"at": [x, y], "kind": kind, "height": 0})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let device = s.doc().unwrap().model.iter().last().unwrap().handle;
        let mine = |t: &&cadcraft_3d_render::Tri| t.handle == device;
        scene.tris.iter().filter(mine).flat_map(|t| t.p).collect::<Vec<_>>()
    };
    let span = |p: &[cadcraft_geom::Vec3]| p.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.z), m.1.max(p.z)));
    // Both symbols are nearer the pipe than the duct's axis.
    let (air, water) = (of("ductTemperature", 1000.0, 300.0), of("waterTemperature", 2000.0, 300.0));
    let ((a0, a1), (w0, w1)) = (span(&air), span(&water));
    assert!(a0 < 2800.0 && a1 > 2800.0 && a1 < 3000.0, "{a0} {a1}");
    assert!(w0 < 2130.0 && w1 > 2110.0 && w1 < 2300.0, "{w0} {w1}");
    assert!(air.iter().all(|p| p.y.abs() < 200.0) && water.iter().all(|p| (p.y - 350.0).abs() < 100.0));
    assert!(of("ductTemperature", 9000.0, 9000.0).is_empty());
    // A valve put on that pipe has its flanges about the pipe's axis.
    s.execute("pipepartadd", &json!({"at": [3000, 350], "kind": "checkValve"})).unwrap();
    let valve = s.doc().unwrap().model.iter().find(|e| cadcraft_engine::doc::part_of(e).is_some()).unwrap().handle;
    let axis = 2000.0 + 60.0 / 2.0 + 30.0;
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    let (low, high) = span(&scene.tris.iter().filter(|t| t.handle == valve).flat_map(|t| t.p).collect::<Vec<_>>());
    assert!(((low + high) / 2.0 - axis).abs() < 5.0, "{low} {high}");
}

/// The devices of a photovoltaic installation stand against the wall they were put beside, all on its face; a micro-inverter is in the space
/// between the roof and the module over it.
#[test]
fn photovoltaic_devices_are_on_the_wall_or_under_their_module() {
    use cadcraft_engine::doc::DeviceKind;
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let last = |s: &mut Session, p: serde_json::Value| {
        s.execute("elecdeviceadd", &p).unwrap();
        let h = s.doc().unwrap().model.iter().last().unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        scene.tris.iter().filter(|t| t.handle == h).flat_map(|t| t.p).collect::<Vec<_>>()
    };
    s.execute("walladd", &json!({"points": [[0, 0], [30000, 0]], "thickness": 200, "height": 2600})).unwrap();
    let face = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).tris.iter().flat_map(|t| t.p).map(|p| p.y).fold(f64::MAX, f64::min);
    let kinds = DeviceKind::ALL
        .into_iter()
        .filter(|k| (k.is_pv() || *k == DeviceKind::ChargingPoint) && k.default_height_mm() > 0.0 || *k == DeviceKind::FloorBattery);
    for (n, k) in kinds.enumerate() {
        let points = last(&mut s, json!({"at": [1000 + 1500 * n, -250], "kind": k.name()}));
        let back = points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!((back - face).abs() < 1.0, "{}: its back is at {back}, the wall at {face}", k.name());
        assert!(points.iter().all(|p| p.z >= 0.0 && p.z < 2600.0), "{}", k.name());
    }
    s.execute("roofadd", &json!({"points": [[0, 5000], [10000, 5000], [10000, 13000], [0, 13000]], "kind": "gable", "pitch": 30, "angle": 0}))
        .unwrap();
    s.execute("pvadd", &json!({"at": [1500, 5800], "rows": 1, "columns": 2})).unwrap();
    let points = last(&mut s, json!({"at": [2000, 6500], "kind": DeviceKind::MicroInverter.name()}));
    let d = s.doc().unwrap();
    let roof = d.model.iter().find_map(|e| cadcraft_engine::doc::roof_of(e)).unwrap();
    let field = d.model.iter().find_map(|e| cadcraft_engine::doc::pv_array_of(e)).unwrap();
    assert!(!points.is_empty());
    for p in points {
        // In the roof's own frame.
        let (_, _, z) = cadcraft_engine::doc::roof_plane_at(&roof, cadcraft_geom::Vec2::new(p.x, p.y - 5000.0)).unwrap();
        assert!(p.z > z && p.z < z + field.clearance_mm / 30_f64.to_radians().cos() + 1.0, "{p:?} over {z}");
    }
}

/// A run through a wall needs a hole there with its clearance, two side by side need one; none at an open door, none along the wall. A shaft that goes
/// up from a storey and down from the next is one hole in the slab.
#[test]
fn the_holes_the_runs_need_are_found() {
    io();
    let dir = temp_dir::TempDir::new("holes-3d");
    let floor = |name: &str, up: bool| {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s.execute("walladd", &json!({"points": [[0, 0], [10000, 0]], "height": 2800})).unwrap();
        s.execute("openingadd", &json!({"at": [8000, 0], "type": "door"})).unwrap();
        let run = |s: &mut Session, id: &str, x: f64, z: f64| {
            let size = if id == "ductadd" { json!({"points": [[x, -2000], [x, 2000]], "diameter": 200, "altitude": z}) } else { json!({"points": [[x, -2000], [x, 2000]], "dn": 50, "altitude": z}) };
            s.execute(id, &size).unwrap();
        };
        run(&mut s, "ductadd", 2000.0, 2.2);
        // Side by side, and through the door.
        run(&mut s, "ductadd", 5000.0, 2.2);
        run(&mut s, "pipeadd", 5180.0, 2.3);
        run(&mut s, "pipeadd", 8000.0, 1.0);
        // Along the wall.
        s.execute("pipeadd", &json!({"points": [[500, 20], [4000, -20]], "dn": 50, "altitude": 1.0})).unwrap();
        s.execute("riseradd", &json!({"points": [[0, 3000], [600, 3000], [600, 3400], [0, 3400]], "direction": if up { "up" } else { "down" }, "size": 250})).unwrap();
        let path = dir.join(name).to_string_lossy().into_owned();
        let r = s.execute("holes3d", &json!({"clearance": 50})).unwrap();
        s.execute("saveas", &json!({"path": path})).unwrap();
        (path, r)
    };
    let (ground, r) = floor("Ground.dwg", true);
    let (first, _) = floor("First.dwg", false);
    let list = |r: &serde_json::Value, place: &str| r["holes"].as_array().unwrap().iter().filter(|h| h["in"] == place).cloned().collect::<Vec<_>>();
    let mut walls = list(&r, "wall");
    walls.sort_by(|a, b| a["at"][0].as_f64().unwrap().total_cmp(&b["at"][0].as_f64().unwrap()));
    assert_eq!(walls.len(), 2, "{r}");
    let n = |h: &serde_json::Value, k: &str| h[k].as_f64().unwrap();
    assert!(walls[0]["round"] == true && n(&walls[0], "width") == 300.0 && n(&walls[0], "bottom") == 2150.0, "{}", walls[0]);
    assert!(walls[0]["wallThickness"] == 200.0 && (walls[0]["at"][0].as_f64().unwrap() - 2000.0).abs() < 1.0, "{}", walls[0]);
    assert!(walls[1]["round"] == false && walls[1]["runs"].as_array().unwrap().len() == 2 && n(&walls[1], "width") > n(&walls[0], "width"), "{}", walls[1]);
    assert_eq!(list(&r, "slab").len(), 1);

    let mut b = Session::new();
    b.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    for path in [ground, first] {
        b.execute("storeyattach", &json!({"path": path, "height": 3000})).unwrap();
    }
    let r = b.execute("holes3d", &json!({})).unwrap();
    assert_eq!((list(&r, "wall").len(), list(&r, "slab").len()), (4, 1), "{r}");
    let slab = &list(&r, "slab")[0];
    assert!((slab["at"][2].as_f64().unwrap() - 3000.0).abs() < 1.0, "between the two storeys: {slab}");
    assert!(list(&r, "wall").iter().any(|h| h["at"][2].as_f64().unwrap() > 5000.0 && h["object"]["storeyName"] == "First"), "{r}");
    assert!(b.execute("holes3d", &json!({"clearance": -1})).is_err());
}

/// A drain is higher in the wall it crosses far from its outlet, and a cable run that climbs past its storey needs a hole in the slab, one that stops
/// under it none.
#[test]
fn holes_follow_the_slope_and_the_climb() {
    io();
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    for x in [1000, 19000] {
        s.execute("walladd", &json!({"points": [[x, -2000], [x, 2000]], "height": 2800})).unwrap();
    }
    // It lets out at x = 0.
    s.execute("pipeadd", &json!({"points": [[20000, 0], [0, 0]], "service": "wasteWater", "dn": 100, "altitude": 0.2})).unwrap();
    let d = s.doc_mut().unwrap();
    let (h, mut p) = d.model.iter().find_map(|e| Some((e.handle, cadcraft_engine::doc::pipe_of(e)?))).unwrap();
    // As sizing the network leaves it.
    (p.slope_pct, p.flow_forward) = (Some(2.0), Some(true));
    d.regenerate_pipe(h, &p).unwrap();
    let r = s.execute("holes3d", &json!({})).unwrap();
    let mut holes: Vec<(f64, f64)> =
        r["holes"].as_array().unwrap().iter().map(|h| (h["at"][0].as_f64().unwrap(), h["bottom"].as_f64().unwrap())).collect();
    holes.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(holes.len(), 2, "{r}");
    assert!((holes[1].1 - holes[0].1 - 360.0).abs() < 5.0, "2 % over 18 m: {holes:?}");

    let dir = temp_dir::TempDir::new("holes-climb");
    let slabs = |rise: f64| {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s.execute("trunkingadd", &json!({"points": [[0, 0], [3000, 0]], "size": "100x60", "level": 2.5, "rise": rise})).unwrap();
        let path = dir.join(format!("Floor{rise}.dwg")).to_string_lossy().into_owned();
        s.execute("saveas", &json!({"path": path})).unwrap();
        let mut b = Session::new();
        b.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        b.execute("storeyattach", &json!({"path": path, "height": 3000})).unwrap();
        b.execute("holes3d", &json!({})).unwrap()["count"].as_u64().unwrap()
    };
    assert_eq!((slabs(1.0), slabs(0.3)), (1, 0));
}

/// A pipe through a duct and a duct through a beam are conflicts, by how much they overlap; one that passes over, two ducts that meet at a corner
/// and a duct at its own diffuser are not. In a building of attached storeys the same are found, and none between two storeys.
#[test]
fn what_goes_through_what_is_found_in_3d() {
    io();
    let new = || {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s
    };
    let find = |s: &mut Session| s.execute("conflicts3d", &json!({})).unwrap();
    let kinds = |r: &serde_json::Value| {
        let one = |c: &serde_json::Value| [c["a"]["kind"].as_str().unwrap().to_string(), c["b"]["kind"].as_str().unwrap().to_string()];
        let mut all: Vec<_> = r["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let mut k = one(c);
                k.sort();
                k
            })
            .collect();
        all.sort();
        all
    };
    let mut s = new();
    let duct =
        |s: &mut Session, pts: serde_json::Value, z: f64| s.execute("ductadd", &json!({"points": pts, "diameter": 200, "altitude": z})).unwrap();
    // A corner of one network, at 2.5 m.
    duct(&mut s, json!([[0, 0], [5000, 0], [5000, 4000]]), 2.5);
    let r = find(&mut s);
    assert_eq!(r["count"], 0, "ducts that meet at a corner are joined: {r}");
    // Two corners on one run, whose elbows share its sides: nothing in the middle of it.
    let mut two = new();
    duct(&mut two, json!([[9675, 7050], [8500, 7050], [8500, 4700], [2300, 4700]]), 2.5);
    let r = find(&mut two);
    assert_eq!(r["count"], 0, "a run and the elbow at its end are joined: {r}");
    // Pipes across the first: through it, and 400 mm over it.
    let pipe = |s: &mut Session, x: f64, z: f64| {
        s.execute("pipeadd", &json!({"points": [[x, -2000], [x, 2000]], "service": "chilledWater", "dn": 50, "altitude": z})).unwrap()
    };
    pipe(&mut s, 1500.0, 2.9);
    assert_eq!(find(&mut s)["count"], 0, "it passes over");
    pipe(&mut s, 2500.0, 2.55);
    let r = find(&mut s);
    assert_eq!(kinds(&r), [["duct", "pipe"]]);
    let c = &r["conflicts"][0];
    let at: Vec<f64> = c["at"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((at[0] - 2500.0).abs() < 60.0 && at[1].abs() < 60.0 && at[2] > 2500.0 && at[2] < 2700.0, "{at:?}");
    assert!(c["certain"] == true && c["depth"].as_f64().unwrap() > 20.0 && c["depth"].as_f64().unwrap() < 200.0, "{c}");
    // A beam across the second duct, its underside below the duct's top.
    s.execute("beamadd", &json!({"points": [[3000, 2500], [7000, 2500]], "section": "BA 200x400", "elevation": 2.6})).unwrap();
    assert_eq!(kinds(&find(&mut s)), [["beam", "duct"], ["duct", "pipe"]]);
    assert!(s.execute("conflicts3d", &json!({"least": -1})).is_err());

    // The same drawing as two storeys of a building.
    let dir = temp_dir::TempDir::new("conflicts-3d");
    let path = dir.join("Floor.dwg").to_string_lossy().into_owned();
    s.execute("saveas", &json!({ "path": path })).unwrap();
    let mut b = new();
    b.execute("storeyattach", &json!({ "path": path, "height": 4000 })).unwrap();
    b.execute("storeyattach", &json!({ "path": path, "level": "R+1" })).unwrap();
    let r = find(&mut b);
    assert_eq!(r["count"], 4, "{r}");
    assert!(r["conflicts"].as_array().unwrap().iter().all(|c| c["a"]["storey"].is_string() && c["a"]["storey"] == c["b"]["storey"]));
}

/// The height of an object of an attached storey is set from the building: its file is written, the object goes up and nothing else of it
/// changes, a storey in metres in a building in millimetres too. An object with no height leaves everything as it was.
#[test]
fn a_height_is_set_from_the_building_in_the_storeys_file() {
    io();
    let dir = temp_dir::TempDir::new("height-3d");
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(6));
    s.execute("ductadd", &json!({ "points": [[0, 0], [5, 0]], "diameter": 200 })).unwrap();
    for y in [6, 8] {
        s.execute("ductadd", &json!({ "points": [[0, y], [5, y]], "diameter": 160 })).unwrap();
    }
    s.execute("pipeadd", &json!({ "points": [[0, 2], [5, 2]], "dn": 50, "service": "hotWater", "altitude": 2.6 })).unwrap();
    s.execute("line", &json!({ "points": [[0, 3], [5, 3]] })).unwrap();
    let path = dir.join("Etage.dwg").to_string_lossy().into_owned();
    s.execute("saveas", &json!({ "path": path })).unwrap();
    let mut b = Session::new();
    b.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let storey = b.execute("storeyattach", &json!({ "path": path, "level": "A", "elevation": 3000 })).unwrap()["handle"].clone();
    // The box of the object number `i` of the storey, and the object.
    let part = |b: &Session, i: usize| {
        let d = b.doc().unwrap();
        let e = d.block("Etage").unwrap().entities.iter().nth(i).unwrap().handle;
        let reference = cadcraft_engine::doc::Handle::parse_hex(storey.as_str().unwrap()).unwrap();
        (e.hex(), cadcraft_3d_render::Scene::of_model(d).only(reference, e).bounds())
    };
    let kinds: Vec<bool> = b.doc().unwrap().block("Etage").unwrap().entities.iter().map(|e| cadcraft_engine::doc::duct_of(e).is_some()).collect();
    let duct = kinds.iter().position(|k| *k).unwrap();
    let (h, before) = part(&b, duct);
    let r = b.execute("heightset", &json!({ "handle": h, "storey": storey, "height": 2900 })).unwrap();
    assert!(r["file"].as_str().is_some_and(|f| f.ends_with("Etage.dwg")), "{r}");
    let (_, after) = part(&b, duct);
    let ((lo, hi), (lo2, hi2)) = (before.unwrap(), after.unwrap());
    assert!((lo2.z - lo.z - (2900.0 - cadcraft_engine::doc::USUAL_DUCT_MM)).abs() < 1.0, "from the usual height to 2900: {lo:?} {lo2:?}");
    assert!(
        (lo2 - lo).xy().len() < 1.0 && (hi2 - hi).xy().len() < 1.0 && ((hi2.z - lo2.z) - (hi.z - lo.z)).abs() < 1.0,
        "{lo:?} {hi:?} {lo2:?} {hi2:?}"
    );
    // The file itself has it.
    let mut again = Session::new();
    again.execute("open", &json!({ "path": path })).unwrap();
    let level = again.doc().unwrap().model.iter().find_map(duct_level);
    assert_eq!(level, Some(2900.0));
    // The ducts of the storey with no height take one together; the one that has its own keeps it.
    let ducts = |b: &Session| -> Vec<(String, Option<f64>)> {
        let all = &b.doc().unwrap().block("Etage").unwrap().entities;
        all.iter().filter_map(|e| Some((e.handle.hex(), cadcraft_engine::doc::duct_of(e)?.level_mm))).collect()
    };
    let low = ducts(&b).into_iter().find(|d| d.1.is_none()).unwrap().0;
    let r = b.execute("heightset", &json!({ "handle": low, "storey": storey, "height": 2300, "alike": true })).unwrap();
    assert_eq!(r["count"], 2, "{r}");
    let mut levels: Vec<f64> = ducts(&b).into_iter().filter_map(|d| d.1).collect();
    levels.sort_by(f64::total_cmp);
    assert_eq!(levels, [2300.0, 2300.0, 2900.0]);
    // A line has no height: refused, nothing left open.
    let line = b.doc().unwrap().block("Etage").unwrap().entities.iter().find(|e| matches!(e.kind, EntityKind::Line(_))).unwrap().handle.hex();
    assert!(b.execute("heightset", &json!({ "handle": line, "storey": storey, "height": 100 })).is_err());
    assert!(b.doc().unwrap().refedit.is_none());
}

fn duct_level(e: &std::sync::Arc<cadcraft_engine::doc::Entity>) -> Option<f64> {
    cadcraft_engine::doc::duct_of(e)?.level_mm
}

/// The outline of a room is not drawn on the floor beside its walls, but its label is; without walls the outline is all there is to see.
#[test]
fn a_room_between_walls_shows_its_label_without_its_outline() {
    let lines = |walls: bool| {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        let points = json!([[0, 0], [5000, 0], [5000, 4000], [0, 4000]]);
        if walls {
            s.execute("walladd", &json!({"points": points, "closed": true})).unwrap();
        }
        s.execute("spaceadd", &json!({"points": points, "name": "Bureau"})).unwrap();
        let d = s.doc().unwrap();
        let room = d.model.iter().find(|e| cadcraft_doc::space_of(e).is_some()).unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(d);
        let (long, short): (Vec<f64>, Vec<f64>) = scene.segs.iter().filter(|g| g.handle == room).map(|g| (g.b - g.a).len()).partition(|l| *l > 1000.0);
        (long.len(), short.len() + scene.tris.iter().filter(|t| t.handle == room).count())
    };
    let (with, without) = (lines(true), lines(false));
    assert!(with.0 == 0 && without.0 == 4 && with.1 > 0 && with.1 == without.1, "{with:?} {without:?}");
}

/// The same wall and the same duct on two storeys: the holes and the conflicts asked are those of the storeys the plan shows.
#[test]
fn a_level_the_plan_hides_has_no_part_in_the_3d_checks() {
    let mut s = Session::new();
    for (name, elevation) in [("Ground", 0), ("First", 3000)] {
        s.execute("leveladd", &json!({"name": name, "elevation": elevation, "height": 3000})).unwrap();
        s.execute("levelcurrent", &json!({"name": name})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]]})).unwrap();
        s.execute("ductadd", &json!({"points": [[2000, -1500], [2000, 1500]], "diameter": 200})).unwrap();
        s.execute("ductadd", &json!({"points": [[500, 1000], [4000, 1000]], "diameter": 160})).unwrap();
    }
    let mut count = |level: &str, id: &str| {
        s.execute("levelcurrent", &json!({"name": level})).unwrap();
        s.execute("levelview", &json!({"others": "hide"})).unwrap();
        s.execute(id, &json!({})).unwrap()["count"].as_u64().unwrap()
    };
    for id in ["holes3d", "conflicts3d"] {
        let (ground, first, both) = (count("Ground", id), count("First", id), count("", id));
        assert!(ground > 0 && ground == first && both == 2 * ground, "{id}: {ground} {first} {both}");
    }
}

/// Where a level run takes a riser, a bend joins them: the run stops short of the shaft, the riser's part begins where it
/// stops and goes up, for ducts, pipes and cable trays.
#[test]
fn a_run_turns_up_into_its_riser() {
    let ring = json!([[3800, -200], [4200, -200], [4200, 200], [3800, 200]]);
    let families = [
        ("riseradd", json!({"points": ring, "air": "extract", "direction": "up", "size": "300x200"}), "ductadd", json!({"points": [[0, 0], [4000, 0]], "width": 300, "height": 200})),
        ("piperiseradd", json!({"points": ring, "up": true, "lines": [{"service": "chilledWater", "dn": 50}]}), "pipeadd", json!({"points": [[0, 0], [4000, 0]], "service": "chilledWater", "diameter": 50})),
        ("elecriser", json!({"points": ring, "direction": "up"}), "trunkingadd", json!({"points": [[0, 0], [4000, 0]], "usage": "perforatedTray"})),
    ];
    for (riser, of_riser, run, of_run) in families {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s.execute(riser, &of_riser).unwrap();
        s.execute(run, &of_run).unwrap();
        let d = s.doc().unwrap();
        let shaft = d.model.iter().find(|e| cadcraft_engine::doc::any_riser_of(e).is_some() || cadcraft_engine::doc::pipe_riser_of(e).is_some()).unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(d);
        let points = |mine: bool| scene.tris.iter().filter(|t| (t.handle == shaft) == mine).flat_map(|t| t.p).collect::<Vec<_>>();
        let (up, level) = (points(true), points(false));
        let end = level.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        let start = up.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        let top = up.iter().map(|p| p.z).fold(f64::MIN, f64::max);
        assert!(end < 4000.0, "{run}: the run stops short of the shaft, {end}");
        assert!((start - end).abs() < 30.0, "{run}: no gap and no overlap, {end} {start}");
        assert!(top > level.iter().map(|p| p.z).fold(f64::MIN, f64::max), "{run}: it goes up, {top}");
    }
}

/// A line of a pipe shaft a hair off the link that takes it stays out of the links' way.
#[test]
fn two_links_in_one_shaft_stand_side_by_side() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let line = |dn: u32, gas: u32| json!({"service": "refrigerantPair", "dn": dn, "gas": gas, "insulation": 13});
    let shaft = json!([[3920, -180], [4080, -180], [4080, 180], [3920, 180]]);
    s.execute("piperiseradd", &json!({"points": shaft, "up": true, "height": 2600, "lines": [line(6, 12), line(10, 16)]})).unwrap();
    for (y, dn, gas) in [(-90, 6, 12), (90, 10, 16)] {
        s.execute("pipeadd", &json!({"points": [[0, y], [4000, y]], "service": "refrigerantPair", "dn": dn, "gas": gas, "insulation": 9})).unwrap();
    }
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    // At the top, four tubes: their widths, lagged, and the gaps between them.
    let top = scene.tris.iter().flat_map(|t| t.p).map(|p| p.z).fold(f64::MIN, f64::max);
    let mut ys: Vec<f64> = scene.tris.iter().flat_map(|t| t.p).filter(|p| p.z > top - 1.0).map(|p| p.y).collect();
    ys.sort_by(f64::total_cmp);
    let tubes = 1 + ys.windows(2).filter(|w| w[1] - w[0] > 15.0).count();
    assert_eq!(tubes, 4, "no tube of the shaft through those of the links: {ys:?}");
}

/// A duct end cut downwards: its top goes further than its underside, and a mesh in front of the dark closes it.
#[test]
fn a_duct_end_cut_downwards_opens_towards_the_ground_behind_a_mesh() {
    for size in [json!({"width": 500, "height": 300}), json!({"diameter": 315, "shape": "round"})] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        let mut run = size.clone();
        run["points"] = json!([[0, 0], [4000, 0]]);
        run["air"] = json!("exhaust");
        let h = s.execute("ductadd", &run).unwrap()["handles"][0].clone();
        s.execute("ductedit", &json!({"handles": [h], "cutEnd": 30, "cutEndWay": "down"})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let points = || scene.tris.iter().flat_map(|t| t.p);
        let (low, high) = points().fold((f64::MAX, f64::MIN), |z, p| (z.0.min(p.z), z.1.max(p.z)));
        let reach = |z: f64| points().filter(|p| (p.z - z).abs() < 20.0).map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(reach(high) > reach(low) + 100.0, "{size}: the top goes further, {} {}", reach(high), reach(low));
        let made = |name: &str| scene.tris.iter().any(|t| t.finish == cadcraft_3d_render::finish::of(name) && t.p.iter().all(|p| p.x > 3700.0));
        assert!(made("dark") && made("galvanised"), "{size}: a mesh in front of the dark");
    }
}

fn unit_with(s: &mut Session, kind: &str, edit: Value) -> (Value, cadcraft_engine::doc::AhuParams) {
    let h = s.execute("ahuadd", &json!({"at": [0, 0], "type": kind, "height": 1800})).unwrap()["handle"].clone();
    let mut edit = edit;
    edit["handle"] = h.clone();
    s.execute("ahuedit", &edit).unwrap();
    let unit = s.doc().unwrap().model.iter().find_map(|e| cadcraft_engine::doc::ahu_of(e)).unwrap();
    (h, unit)
}

/// The hood of a unit starts from the underside of the connection of its air and stays within it, whatever its model; a gooseneck turns down.
#[test]
fn a_hood_stands_on_the_connection_of_its_air() {
    for (air, model) in [("fresh", "standard"), ("exhaust", "birdMesh"), ("fresh", "gooseneck")] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        let levels = [0.2, 0.6, 1.0, 1.4];
        let (h, unit) = unit_with(&mut s, "stackedDoubleFlow", json!({"portSizes": ["400x300", "400x300", "400x300", "400x300"], "portLevels": levels}));
        let points = |s: &Session| cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).tris.iter().map(|t| t.p).collect::<Vec<_>>();
        let far = points(&s).iter().flatten().map(|p| p.x.abs()).fold(0.0, f64::max);
        let top = points(&s).iter().flatten().map(|p| p.z).fold(0.0, f64::max);
        assert!(top > 1700.0, "the casing of the unit is drawn, up to {top}");
        s.execute("ahuedit", &json!({"handle": h, "hoods": model, "hoodAir": air})).unwrap();
        // What reaches further than the unit did without it is the hood.
        let hood: Vec<_> = points(&s).into_iter().filter(|t| t.iter().any(|p| p.x.abs() > far + 1.0)).flatten().collect();
        let low = hood.iter().map(|p| p.z).fold(f64::MAX, f64::min);
        let k = unit.roles().iter().position(|r| format!("{r:?}").eq_ignore_ascii_case(air)).unwrap();
        let (tip, level) = (unit.port_tips()[k].0, levels[k] * 1000.0);
        assert!(hood.iter().all(|p| (p.y - tip.y).abs() < 201.0 && p.z < level + 301.0), "{model}: within its connection");
        if model == "gooseneck" {
            assert!(low < level - 20.0, "{model}: turned down under its connection, {low}");
        } else {
            assert!((low - level).abs() < 1.0, "{model}: on the connection at {level}, not {low}");
        }
    }
}

/// A duct that slopes comes down to the run it goes on with: their ends are at one height.
#[test]
fn the_low_end_of_a_sloping_duct_meets_the_next() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let add = |s: &mut Session, points: Value, altitude: f64| {
        s.execute("ductadd", &json!({"points": points, "width": 400, "height": 200, "altitude": altitude})).unwrap()["handles"][0].clone()
    };
    let high = add(&mut s, json!([[0, 0], [3000, 0]]), 2.37);
    let low = add(&mut s, json!([[3000, 0], [6000, 0]]), 0.4);
    s.execute("ductedit", &json!({"handles": [high], "endAltitude": 0.4})).unwrap();
    let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
    let points = |h: &Value| scene.tris.iter().filter(|t| Some(t.handle.hex().as_str()) == h.as_str()).flat_map(|t| t.p).collect::<Vec<_>>();
    // The elbow of the sloping duct takes a little of the next run: they meet where that one now starts.
    let joint = points(&low).iter().map(|p| p.x).fold(f64::MAX, f64::min);
    assert!(joint > 2999.0 && joint < 3300.0, "{joint}");
    let end = |h: &Value| points(h).into_iter().filter(|p| (p.x - joint).abs() < 2.0).fold((f64::MAX, f64::MIN), |z, p| (z.0.min(p.z), z.1.max(p.z)));
    let (a, b) = (end(&high), end(&low));
    assert!((a.0 - b.0).abs() < 5.0 && (a.1 - b.1).abs() < 5.0, "{a:?} {b:?}");
}

/// The cone of a duct on a connection starts with the whole section of that connection, at its height.
#[test]
fn a_reducer_starts_over_the_whole_of_its_connection() {
    for levels in [json!([0.3, 0.3]), json!([])] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        let (_, unit) = unit_with(&mut s, "supplyUnit", json!({"portSizes": ["900x600", "900x600"], "portLevels": levels}));
        let (tip, dir) = unit.port_tips()[0];
        let air = format!("{:?}", unit.roles()[0]).to_lowercase();
        let run = json!({"points": [[tip.x, tip.y], [tip.x + dir.x * 3000.0, tip.y]], "width": 700, "height": 300, "air": air, "altitude": 0.5});
        let h = s.execute("ductadd", &run).unwrap()["handles"][0].clone();
        let duct = s.doc().unwrap().model.iter().find(|e| e.handle.hex() == h.as_str().unwrap()).unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        // The height of what stands at the tip: the collar of the unit, and the duct that leaves it.
        let span = |mine: bool| {
            let at = scene.tris.iter().filter(|t| (t.handle == duct) == mine).flat_map(|t| t.p);
            let at = at.filter(|p| (p.x - tip.x).abs() < 1.0 && (p.y - tip.y).abs() < 460.0);
            at.fold((f64::MAX, f64::MIN), |z, p| (z.0.min(p.z), z.1.max(p.z)))
        };
        let (collar, cone) = (span(false), span(true));
        assert!((collar.0 - cone.0).abs() < 30.0 && (collar.1 - cone.1).abs() < 30.0, "{levels}: {collar:?} {cone:?}");
    }
}

/// A riser stays drawn when the duct that turns into it is shorter than its elbow, and a riser is in the colour of its air.
#[test]
fn a_riser_shows_after_a_short_duct_and_in_the_colour_of_its_air() {
    let ring = json!([[3800, -250], [4200, -250], [4200, 250], [3800, 250]]);
    for (from, direction) in [(3650, "up"), (3650, "down")] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s.execute("riseradd", &json!({"points": ring, "air": "supply", "direction": direction, "size": "500", "height": 3000})).unwrap();
        s.execute("ductadd", &json!({"points": [[from, 0], [4000, 0]], "diameter": 500, "shape": "round", "air": "supply", "altitude": 1.0})).unwrap();
        let d = s.doc().unwrap();
        let shaft = d.model.iter().find(|e| cadcraft_engine::doc::any_riser_of(e).is_some()).unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(d);
        // Its own part, up or down out of the duct's height; its symbol stays on the floor.
        let out = |z: f64| z > 100.0 && !(960.0..=1540.0).contains(&z);
        assert!(scene.tris.iter().filter(|t| t.handle == shaft).flat_map(|t| t.p).any(|p| out(p.z)), "{direction}: the riser is drawn");
    }
    // Through the floor, no run draws it.
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    s.execute("riseradd", &json!({"points": ring, "air": "supply", "direction": "up", "size": "500", "incomingSize": "500"})).unwrap();
    s.execute("ductadd", &json!({"points": [[0, 2000], [3000, 2000]], "diameter": 500, "shape": "round", "air": "supply"})).unwrap();
    let d = s.doc().unwrap();
    let shaft = d.model.iter().find(|e| cadcraft_engine::doc::any_riser_of(e).is_some()).unwrap().handle;
    let scene = cadcraft_3d_render::Scene::of_model(d);
    let colour = |mine: bool| scene.tris.iter().find(|t| (t.handle == shaft) == mine).map(|t| t.rgb).unwrap();
    assert_eq!(colour(true), colour(false), "in the colour of the supply ducts");
}

/// A riser's duct goes the way its Direction says: a supply one set to go up is over its run, set to go down under it.
#[test]
fn a_riser_goes_the_way_its_direction_says() {
    for way in ["up", "down"] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        let ring = json!([[3800, -250], [4200, -250], [4200, 250], [3800, 250]]);
        s.execute("riseradd", &json!({"points": ring, "air": "supply", "size": "300x200", "height": 3000, "way": way})).unwrap();
        s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]], "width": 300, "height": 200, "altitude": 1.0, "air": "supply"})).unwrap();
        let d = s.doc().unwrap();
        let shaft = d.model.iter().find(|e| cadcraft_engine::doc::any_riser_of(e).is_some()).unwrap().handle;
        let scene = cadcraft_3d_render::Scene::of_model(d);
        let points = || scene.tris.iter().filter(|t| t.handle == shaft).flat_map(|t| t.p);
        // Its symbol stays on the floor.
        let (over, under) = (points().any(|p| p.z > 1600.0), points().any(|p| p.z > 100.0 && p.z < 900.0));
        assert_eq!((over, under), (way == "up", way == "down"), "{way}");
    }
}

/// The feet of an H frame stand on the roof slab under them, not through it down to the zero of the level.
#[test]
fn an_h_frame_stands_on_the_roof_slab_under_it() {
    let lowest = |slab: bool| {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        if slab {
            s.execute("slabadd", &json!({"points": [[-500, -2000], [6500, -2000], [6500, 2000], [-500, 2000]], "kind": "roof", "thickness": 200, "elevation": 0.8})).unwrap();
        }
        s.execute("ductadd", &json!({"points": [[0, 0], [6000, 0]], "width": 600, "height": 400, "altitude": 1.5, "air": "supply"})).unwrap();
        let duct = s.doc().unwrap().model.iter().find(|e| s.doc().unwrap().duct_ends(e.handle).is_some()).unwrap().handle;
        s.execute("supports", &json!({"all": true, "kind": "feet"})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        scene.tris.iter().filter(|t| t.handle == duct).flat_map(|t| t.p).map(|p| p.z).fold(f64::MAX, f64::min)
    };
    let (ground, roof) = (lowest(false), lowest(true));
    assert!(ground.abs() < 1.0 && (roof - 800.0).abs() < 1.0, "{ground} {roof}");
}

/// Crossovers, platforms and stairs are drawn, and the openings of a grated floor are openings.
#[test]
fn walkways_and_stairs_are_drawn_and_a_grating_is_open() {
    for (cmd, args) in [
        ("platformadd", json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]})),
        ("walkwayadd", json!({"points": [[0, 0], [6000, 0], [6000, 4000]], "railing": {"fill": "mesh"}})),
        ("stairadd", json!({"at": [0, 0], "shape": "quarter", "winders": 3, "build": "sides", "tread": "wood", "railLeft": true})),
    ] {
        let mut s = Session::new();
        s.execute("new", &json!({"units": "metric"})).unwrap();
        s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
        s.execute(cmd, &args).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (lo, hi) = scene.bounds().unwrap();
        assert!(hi.x - lo.x > 500.0 && hi.z - lo.z > 500.0, "{cmd}: {lo:?} {hi:?}");
        if cmd == "platformadd" {
            assert!(scene.tris.iter().any(|t| t.open[0] != 0), "its floor is pierced");
        }
    }
}

/// A pipe or a tray that rises stands between its level runs, with elbows that reach out to them; a refrigerant pair and a sloping tray are drawn too.
#[test]
fn rising_pipes_and_trays_have_their_elbows() {
    let mut s = Session::new();
    s.execute("new", &json!({"units": "metric"})).unwrap();
    s.doc_mut().unwrap().header.set("INSUNITS", HVal::Int(4));
    let hot = json!({"points": [[0, 0], [1500, 0]], "service": "hotWater", "dn": 80, "insulation": 30, "altitude": 0.5, "rise": 2.5});
    let mut made = Vec::new();
    for (command, params) in [
        ("pipeadd", hot),
        ("pipeadd", json!({"points": [[1520, 0], [3500, 0]], "service": "hotWater", "dn": 80, "insulation": 30, "altitude": 3, "rise": -1, "steepness": 45})),
        ("pipeadd", json!({"points": [[0, -900], [1500, -900]], "service": "refrigerantPair", "insulation": 19, "altitude": 2.5, "rise": -2})),
        ("trunkingadd", json!({"points": [[0, -2900], [1500, -2900]], "usage": "perforatedTray", "level": 0.3, "rise": 2, "steepness": 45})),
    ] {
        let r = s.execute(command, &params).unwrap();
        made.extend(r["handles"].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_owned()));
    }
    let d = s.doc().unwrap();
    let scene = cadcraft_3d_render::Scene::of_model(d);
    let mut uprights = 0;
    for e in d.model.iter().filter(|e| made.contains(&e.handle.hex())) {
        let p: Vec<_> = scene.tris.iter().filter(|t| t.handle == e.handle).flat_map(|t| t.p).collect();
        assert!(!p.is_empty(), "every run is drawn");
        if let Some((q, ..)) = d.pipe_ends(e.handle).filter(|r| r.0.is_vertical()) {
            uprights += 1;
            let span = |f: fn(&cadcraft_geom::Vec3) -> f64| p.iter().map(f).fold(f64::MIN, f64::max) - p.iter().map(f).fold(f64::MAX, f64::min);
            assert!(span(|p| p.z) > q.rise_mm().abs() - 100.0 && span(|p| p.x) > 100.0, "upright with its elbow: {} {}", span(|p| p.z), span(|p| p.x));
        }
    }
    assert!(uprights >= 2, "{uprights}");
}
