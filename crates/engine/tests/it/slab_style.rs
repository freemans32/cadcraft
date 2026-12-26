//! What a slab is made of: its style, its overhang, and what the loads, the take-off and the files take from them.

use cadcraft_doc::{Drawing, Handle, SlabParams, slab_of, standard_slab_styles};
use cadcraft_engine::Session;
use serde_json::{Value, json};

const DECK: &str = "Steel deck roof, insulation 200, bitumen";
const FLOOR: &str = "Concrete slab 200 on insulation 100";

/// One room of 4 × 4 m.
fn room() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("spaceadd", &json!({"points": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "name": "Bureau", "ceilingHeight": 2.5})).unwrap();
    s
}

/// A slab a little larger than the room.
fn slab(s: &mut Session, more: Value) -> Value {
    let mut p = json!({"points": [[-200, -200], [4200, -200], [4200, 4200], [-200, 4200]], "elevation": 3.0});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    s.execute("slabadd", &p).unwrap()["handle"].clone()
}

fn params(s: &Session, h: &Value) -> SlabParams {
    slab_of(s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap()).unwrap()
}

fn load(s: &mut Session, p: Value) -> Value {
    s.execute("heatload", &p).unwrap()
}

#[test]
fn the_drawn_roof_is_counted_by_its_layers_and_a_value_typed_goes_before() {
    let mut s = room();
    let bare = load(&mut s, json!({}));
    assert_eq!(bare["slabs"], json!([]));
    // A slab whose layers are not known changes nothing, as before there were any.
    slab(&mut s, json!({"kind": "roof"}));
    assert_eq!(load(&mut s, json!({}))["total"], bare["total"]);
    let mut s = room();
    let h = slab(&mut s, json!({"kind": "roof", "style": DECK}));
    let drawn = load(&mut s, json!({}));
    let w = |v: &Value| v["total"].as_f64().unwrap();
    assert!(w(&drawn) > w(&bare), "the roof drawn loses");
    assert_eq!((&drawn["slabs"][0]["style"], &drawn["slabs"][0]["roof"]), (&json!(DECK), &json!(true)));
    assert_eq!(drawn["notCounted"], json!(["floor"]), "the drawing says what is above");
    let cool = |s: &mut Session| s.execute("coolload", &json!({})).unwrap()["peak"].as_f64().unwrap();
    let hot = cool(&mut s);
    // Less insulation in the style: the slabs that use it follow, and lose more.
    let mut layers = serde_json::to_value(&params(&s, &h).style.unwrap().components).unwrap();
    layers[1]["thickness"] = json!(40.0);
    assert_eq!(s.execute("slabstyleedit", &json!({"name": DECK, "components": layers})).unwrap()["regenerated"], 1);
    let thin = load(&mut s, json!({}));
    assert!(w(&thin) > w(&drawn) && cool(&mut s) > hot);
    // Said by hand, whatever the slab is; and with another heated storey above, nothing.
    let typed = load(&mut s, json!({"roof": "flat", "roofU": 0.05}));
    assert!(w(&typed) < w(&drawn) && typed["slabs"] == json!([]));
    assert_eq!(load(&mut s, json!({"roof": "none", "roofU": null}))["total"], bare["total"]);
}

#[test]
fn the_floor_slab_is_counted_once_the_floor_is_said_to_lose() {
    let mut s = room();
    let silent = load(&mut s, json!({}));
    slab(&mut s, json!({"style": FLOOR, "elevation": 0}));
    assert_eq!(load(&mut s, json!({}))["total"], silent["total"], "a slab is drawn in every storey");
    let own = load(&mut s, json!({"groundFloor": true}));
    assert_eq!(own["slabs"][0]["style"], FLOOR);
    let h = s.doc().unwrap().model.iter().find(|e| slab_of(e).is_some()).unwrap().handle;
    s.execute("slabedit", &json!({"handle": h.hex(), "style": ""})).unwrap();
    let table = load(&mut s, json!({}));
    assert!(table["slabs"] == json!([]) && table["total"].as_f64() > own["total"].as_f64(), "the table of an old building loses more");
}

#[test]
fn an_overhang_enlarges_the_slab_and_not_the_load() {
    let mut s = room();
    let h = slab(&mut s, json!({"kind": "roof", "style": DECK, "overhang": 0}));
    s.execute("slabhole", &json!({"handle": h, "points": [[1000, 1000], [1500, 1000], [1500, 1500], [1000, 1500]]})).unwrap();
    let (before, was) = (load(&mut s, json!({}))["total"].clone(), params(&s, &h));
    s.execute("slabedit", &json!({"handle": h, "overhang": 300})).unwrap();
    let now = params(&s, &h);
    assert_eq!(load(&mut s, json!({}))["total"], before);
    assert!((now.area_m2() - (was.area_m2() + 5.0 * 5.0 - 4.4 * 4.4)).abs() < 1e-6, "{} {}", was.area_m2(), now.area_m2());
    assert_eq!((&now.holes, &now.outline, now.edge_elevation_mm()), (&was.holes, &was.outline, was.elevation_mm));
    // The next roof slab takes the last overhang, another kind takes none.
    let next = slab(&mut s, json!({"kind": "roof"}));
    assert_eq!(params(&s, &next).overhang_mm, 300.0);
    assert!(s.execute("slabedit", &json!({"handle": h, "overhang": 6000})).is_err());
    s.execute("slabedit", &json!({"handle": h, "kind": "floor"})).unwrap();
    assert_eq!(params(&s, &h).area_m2(), was.area_m2());
    assert!(s.execute("slabedit", &json!({"handle": h, "overhang": 300})).is_err());
}

#[test]
fn an_l_shaped_slab_stands_out_the_same_all_round_and_a_sloping_one_goes_on_rising() {
    let mut s = room();
    let l = json!([[0, 0], [6000, 0], [6000, 3000], [3000, 3000], [3000, 6000], [0, 6000]]);
    let h = s.execute("slabadd", &json!({"points": l, "kind": "roof", "overhang": 500})).unwrap()["handle"].clone();
    // 7 × 7 m less a corner that keeps its 3 × 3 m.
    assert!((params(&s, &h).area_m2() - 40.0).abs() < 1e-6, "{}", params(&s, &h).area_m2());
    s.execute("slabedit", &json!({"handle": h, "slope": 10, "slopeDirection": 0, "elevation": 3})).unwrap();
    assert!((params(&s, &h).edge_elevation_mm() - 3050.0).abs() < 1e-6);
}

#[test]
fn the_layers_are_the_thickness_and_a_slab_of_before_reads_the_same() {
    let mut s = room();
    let h = slab(&mut s, json!({"kind": "roof", "style": DECK}));
    let p = params(&s, &h);
    assert_eq!(p.thickness_mm, p.style.as_ref().unwrap().thickness());
    assert!(s.execute("slabedit", &json!({"handle": h, "thickness": 300})).is_err(), "it is that of the layers");
    s.execute("slabedit", &json!({"handle": h, "style": null, "thickness": 300, "overhang": 0})).unwrap();
    let plain = params(&s, &h);
    let data = serde_json::to_string(&plain).unwrap();
    assert!(!data.contains("style") && !data.contains("overhang"), "nothing new is written on a slab without either: {data}");
    assert_eq!(serde_json::from_str::<SlabParams>(&data).unwrap(), plain);
}

#[test]
fn every_supplied_style_has_a_u() {
    for st in standard_slab_styles() {
        st.validate().unwrap();
        assert!(cadcraft_doc::slab_style_u(&st, cadcraft_doc::SlabKind::Roof, false).is_some(), "{}", st.name);
    }
}

#[test]
fn a_heated_floor_has_its_insulation_under_the_screed_and_every_thickness_changes() {
    let mut s = room();
    let u = |v: &Value| v["u"]["floor"].as_f64().unwrap();
    let all = s.execute("slabstyleedit", &json!({})).unwrap();
    let find = |name: &str| all["styles"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap().clone();
    let (crawl, ground) = (find("Heated floor over a crawl space"), find("Heated floor on the ground"));
    assert!(u(&crawl) < u(&ground), "insulation between the joists too");
    for st in [crawl, ground] {
        let layers = st["components"].as_array().unwrap();
        let of = |f: &str| layers.iter().position(|c| c["function"] == f).unwrap();
        assert!(of("finish") < of("insulation") && of("insulation") < of("structure"), "{st}");
        for k in 0..layers.len() {
            let mut thicker = layers.clone();
            thicker[k]["thickness"] = json!(layers[k]["thickness"].as_f64().unwrap() + 15.0);
            s.execute("slabstyleedit", &json!({"name": st["name"], "components": thicker})).unwrap();
            let now = s.execute("slabstyleedit", &json!({})).unwrap();
            let now = now["styles"].as_array().unwrap().iter().find(|x| x["name"] == st["name"]).unwrap().clone();
            assert!(now["thickness"].as_f64() > st["thickness"].as_f64() && u(&now) < u(&st), "layer {k}: {now}");
        }
    }
}

#[test]
fn a_wooden_floor_insulates_a_little_more_than_tiles() {
    let mut s = room();
    let all = s.execute("slabstyleedit", &json!({})).unwrap();
    let st = all["styles"].as_array().unwrap().iter().find(|x| x["name"] == "Heated floor on the ground").unwrap().clone();
    let mut u = |covering: &str| {
        let mut layers = st["components"].as_array().unwrap().clone();
        layers[0]["name"] = json!(covering);
        let done = s.execute("slabstyleedit", &json!({"name": "Essai", "components": layers})).unwrap();
        done["style"]["u"]["floor"].as_f64().unwrap_or_else(|| panic!("{covering}: {done}"))
    };
    let tiles = u("Carrelage");
    for covering in ["Parquet", "Moquette", "Linoléum"] {
        assert!(u(covering) < tiles, "{covering}");
    }
}

#[test]
fn styles_are_kept_in_the_drawing_and_the_layers_come_back_from_an_ifc_file() {
    cadcraft_io::dwg_worker::allow_in_process();
    let mut s = room();
    let h = slab(&mut s, json!({"kind": "roof", "style": DECK, "overhang": 300}));
    let drawn = params(&s, &h);
    let d = s.doc().unwrap();
    for name in ["s.dxf", "s.dwg"] {
        let back = cadcraft_io::read(&cadcraft_io::write(d, name).unwrap(), name).unwrap();
        assert_eq!(back.slab_styles, d.slab_styles, "{name}");
        assert_eq!(back.model.iter().find_map(|e| slab_of(e)).as_ref(), Some(&drawn), "{name}");
    }
    let text = String::from_utf8(cadcraft_io::write(d, "s.ifc").unwrap()).unwrap();
    let layers = |p: &SlabParams| p.style.as_ref().unwrap().components.iter().map(|c| (c.name.clone(), c.thickness, c.function)).collect::<Vec<_>>();
    let read = |t: &str| cadcraft_io::read(t.as_bytes(), "s.ifc").unwrap().model.iter().find_map(|e| slab_of(e)).unwrap();
    let back = read(&text);
    assert_eq!((layers(&back), back.style.as_ref().unwrap().name.as_str()), (layers(&drawn), DECK));
    assert!((back.area_m2() - drawn.area_m2()).abs() < 1e-6, "the file has the real edge");
    // Counted from below, as other programs may write them.
    let below = read(&text.replace(".AXIS3.,.NEGATIVE.", ".AXIS3.,.POSITIVE."));
    assert!(layers(&below).into_iter().rev().eq(layers(&drawn)));
}

#[test]
fn the_take_off_and_the_thermal_file_have_the_layers() {
    let mut s = room();
    let h = slab(&mut s, json!({"kind": "roof", "style": DECK}));
    let t = s.execute("structtakeoff", &json!({})).unwrap();
    assert_eq!(t["slabs"][0]["style"], DECK);
    let wool = t["slabLayers"].as_array().unwrap().iter().find(|l| l["layer"] == "Mineral wool").unwrap().clone();
    assert!((wool["areaM2"].as_f64().unwrap() - params(&s, &h).area_m2()).abs() < 1e-6 && wool["volumeM3"].as_f64() > Some(0.0));
    let xml = s.doc().unwrap().to_gbxml("plan").unwrap().xml;
    assert!(xml.contains("surfaceType=\"Roof\" constructionIdRef=\"Roof-slab-0\"") && xml.contains("<Construction id=\"Roof-slab-0\">"));
    // Every layer named by the construction is in the file, with its material.
    let ids = |mark: &str| xml.split(mark).skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(ids("layerIdRef=\""), ids("<Layer id=\""));
    assert_eq!(ids("materialIdRef=\""), ids("<Material id=\""));
    assert!(!ids("<Layer id=\"").is_empty());
}
