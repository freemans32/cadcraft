//! Every object drawn takes the colour given to it, not only its layer's.

use cadcraft_color::Color;
use cadcraft_doc::{Drawing, EntityKind};
use cadcraft_engine::Session;
use serde_json::json;

/// The objects whose pieces on their own layer do not take the colour given to the object (ByBlock), by layer.
fn not_following(d: &Drawing) -> Vec<String> {
    let mut out = Vec::new();
    for e in d.model.iter() {
        let EntityKind::Insert(i) = &e.kind else { continue };
        let Some(b) = d.block(&i.block).filter(|b| b.anonymous) else { continue };
        if b.entities.iter().any(|x| x.common.layer.eq_ignore_ascii_case(&e.common.layer) && x.common.color == Color::ByLayer) {
            out.push(e.common.layer.clone());
        }
    }
    out
}

fn drawn() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let calls = [
        ("walladd", json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]], "style": "Partition 72/48"})),
        ("openingadd", json!({"at": [2500, 0], "type": "door"})),
        ("curtainadd", json!({"points": [[20000, 0], [26000, 0]], "height": 3600, "panel": 1500})),
        ("fenceadd", json!({"points": [[20000, 5000], [26000, 5000]]})),
        ("gateadd", json!({"points": [[40000, 5000], [44000, 5000]]})),
        ("pergolaadd", json!({"at": [30000, 0], "width": 4000, "depth": 3000})),
        ("roofframeadd", json!({"points": [[300000, 0], [312000, 0], [300000, 9000]]})),
        ("ahuadd", json!({"at": [40000, 0]})),
        ("ductadd", json!({"points": [[-1500, 30000], [4000, 30000]], "diameter": 200, "air": "supply", "altitude": 2.5})),
        ("controladd", json!({"points": [[1000, 50000], [3000, 50000]], "kind": "roomTemperature", "controller": "AU1"})),
        ("ceilingadd", json!({"points": [[60000, 0], [63000, 0], [63000, 2400], [60000, 2400]], "tile": "600x600", "elevation": 2.7})),
        ("stairadd", json!({"at": [70000, 0], "angle": 90, "rise": 3000, "name": "A"})),
        ("elevatoradd", json!({"at": [74000, 0]})),
        ("railadd", json!({"points": [[80000, 0], [83000, 0]], "height": 1100})),
        ("equipmentadd", json!({"at": [90000, 0], "kind": "cassette", "name": "UI1"})),
        ("elecdeviceadd", json!({"at": [100000, 0], "kind": "downlight", "address": "A3"})),
        ("cableadd", json!({"points": [[0, 60000], [9000, 60000]], "circuit": "BUS1", "usage": "bus"})),
        ("spaceadd", json!({"points": [[0, 70000], [5000, 70000], [5000, 75000], [0, 75000]], "name": "B1", "flow": 100})),
        ("airterminaladd", json!({"at": [9000, 80000], "flow": 300})),
        ("pipeadd", json!({"points": [[0, 90000], [4000, 90000]], "service": "chilledWater", "dn": 50})),
        ("columnadd", json!({"at": [110000, 2000], "section": "HEA 200", "height": 3000})),
        ("beamadd", json!({"points": [[120000, 2000], [126000, 2000]], "section": "IPE 240", "elevation": 2.7})),
        ("riseradd", json!({"at": [130000, 3400], "width": 800, "depth": 600, "air": "supply", "incomingFlow": 7000})),
        ("slabadd", json!({"points": [[140000, 0], [146000, 0], [146000, 4000], [140000, 4000]], "thickness": 200, "elevation": 0.0})),
        ("trunkingadd", json!({"points": [[150000, 0], [155000, 0], [155000, 3000]], "size": "80x60"})),
        ("zoneadd", json!({"points": [[160000, 0], [165000, 0], [165000, 3000], [160000, 3000]], "voidHeight": 500})),
        ("pipepartadd", json!({"at": [170000, 0], "model": "Balancing valve (TA)"})),
        ("roofadd", json!({"points": [[180000, 0], [190000, 0], [190000, 6000], [180000, 6000]], "pitch": 30})),
        ("fixtureadd", json!({"at": [200000, 0], "kind": "washbasin"})),
        ("furnitureadd", json!({"at": [210000, 0]})),
        ("sectionadd", json!({"a": [-4000, 500], "b": [7000, 500], "name": "H"})),
        (
            "piperiseradd",
            json!({"points": [[220000, 0], [221000, 0], [221000, 1000], [220000, 1000]], "lines": ["CHW-S", "CHW-R"], "height": 3200, "name": "CT7"}),
        ),
    ];
    for (c, p) in &calls {
        s.execute(c, p).unwrap_or_else(|e| panic!("{c}: {e}"));
    }
    s
}

#[test]
fn every_object_drawn_takes_the_colour_given_to_it() {
    let s = drawn();
    let d = s.doc().unwrap();
    assert!(d.model.iter().filter(|e| matches!(e.kind, EntityKind::Insert(_))).count() >= 25, "the objects are drawn");
    assert_eq!(not_following(d), Vec::<String>::new(), "objects shown in their layer's colour whatever colour they are given");
}

#[test]
fn objects_of_an_older_drawing_take_their_colour_once_opened() {
    let s = drawn();
    let mut d = s.doc().unwrap().clone();
    // As an older version drew them: the pieces in the layer's colour.
    for b in d.blocks.values_mut() {
        let b = std::sync::Arc::make_mut(b);
        let hs: Vec<_> = b.entities.iter().filter(|x| x.common.color == Color::ByBlock).map(|x| x.handle).collect();
        for h in hs {
            b.entities.modify(h, |x| x.common.color = Color::ByLayer);
        }
    }
    let stale = not_following(&d).len();
    assert!(stale > 0);
    assert!(d.let_objects_take_their_colour() > 0);
    assert_eq!(not_following(&d), Vec::<String>::new(), "every object follows its colour after the pass");
}
