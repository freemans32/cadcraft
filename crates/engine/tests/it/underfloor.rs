//! UNDERFLOOR: the loops a heating load asks for: one tube each from the manifold and back, that crosses none and stays on the floor it heats.

use cadcraft_doc::{Drawing, FloorTube, Handle, equipment_of, floor_loop_of};
use cadcraft_engine::Session;
use cadcraft_geom::{Vec2, point_in_polygon};
use serde_json::{Value, json};

fn session(k: f64) -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = if k == 1.0 { Drawing::new_metric() } else { Drawing::new_imperial() };
    // Water for a heated floor.
    s.execute("heatload", &json!({ "emitter": "underfloor", "period": "from2013", "outdoorTemp": 5, "flowTemp": 40, "returnTemp": 35 })).unwrap();
    s
}

fn handle(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

/// A tube as short straight pieces, in millimetres.
fn pieces(t: &FloorTube, k: f64) -> Vec<(Vec2, Vec2)> {
    let mut points: Vec<Vec2> = Vec::new();
    for w in t.path.windows(2) {
        let (a, b) = (w[0].p / k, w[1].p / k);
        points.push(a);
        if w[0].bulge != 0.0 {
            let turn = 4.0 * w[0].bulge.atan();
            let middle = a.mid(b) - (b - a).perp() * (0.5 / turn.signum() / (turn.abs() / 2.0).tan().max(1e-9)) * -1.0;
            points.extend((1..6).map(|n| a.rotate_about(middle, turn * f64::from(n) / 6.0)));
        }
    }
    points.push(t.path.last().unwrap().p / k);
    points.windows(2).map(|w| (w[0], w[1])).collect()
}

fn cross(p: &(Vec2, Vec2), q: &(Vec2, Vec2)) -> bool {
    let side = |a: Vec2, b: Vec2, c: Vec2| (b - a).cross(c - a);
    side(p.0, p.1, q.0) * side(p.0, p.1, q.1) < 0.0 && side(q.0, q.1, p.0) * side(q.0, q.1, p.1) < 0.0
}

/// No tube of the drawing crosses a tube, and each is one line that starts and ends at the same manifold.
fn check_tubes(s: &Session, k: f64) -> Vec<(FloorTube, Vec<(Vec2, Vec2)>)> {
    let d = s.doc().unwrap();
    let mut all = Vec::new();
    for e in d.model.iter() {
        let Some((p, t)) = d.floor_tube(e.handle) else { continue };
        let line = pieces(&t, k);
        let sum: f64 = line.iter().map(|(a, b)| a.dist(*b)).sum::<f64>() / 1000.0;
        assert!((sum - t.length_m).abs() < 0.01 * t.length_m, "{}: {sum} m drawn, {} m said", p.tag, t.length_m);
        assert!(line[0].0.dist(line[line.len() - 1].1) < 60.0, "{} comes back to its manifold", p.tag);
        all.push((t, line));
    }
    let every: Vec<(usize, (Vec2, Vec2))> = all.iter().enumerate().flat_map(|(k, (_, l))| l.iter().map(move |x| (k, *x))).collect();
    for (n, (i, a)) in every.iter().enumerate() {
        for (j, b) in &every[n + 1..] {
            assert!(!cross(a, b), "loops {i} and {j} cross near {:?}", a.0);
        }
    }
    all
}

/// Rooms with walls of 200 mm and doors, on a corridor: 12 m by 9 m.
fn storey(k: f64) -> (Session, Vec<Value>) {
    let mut s = session(k);
    let at = |v: &[[f64; 2]]| v.iter().map(|p| [p[0] * k, p[1] * k]).collect::<Vec<_>>();
    let mut wall =
        |v: &[[f64; 2]], closed: bool| s.execute("walladd", &json!({ "points": at(v), "closed": closed, "height": 2500 })).unwrap()["handle"].clone();
    wall(&[[0.0, 0.0], [12000.0, 0.0], [12000.0, 9000.0], [0.0, 9000.0]], true);
    let low = wall(&[[0.0, 4000.0], [12000.0, 4000.0]], false);
    let high = wall(&[[0.0, 5200.0], [12000.0, 5200.0]], false);
    for x in [4000.0, 8000.0] {
        wall(&[[x, 0.0], [x, 4000.0]], false);
    }
    wall(&[[7000.0, 5200.0], [7000.0, 9000.0]], false);
    for (w, x) in [(&low, 2000.0), (&low, 6000.0), (&low, 10000.0), (&high, 3500.0), (&high, 9500.0)] {
        s.execute("openingadd", &json!({ "wall": w, "distance": x, "from": "start", "type": "door", "width": 830 })).unwrap();
    }
    let mut rooms = Vec::new();
    for (name, [x0, y0, x1, y1]) in [
        ("Séjour", [100.0, 5300.0, 6900.0, 8900.0]),
        ("Bureau", [7100.0, 5300.0, 11900.0, 8900.0]),
        ("Chambre 1", [100.0, 100.0, 3900.0, 3900.0]),
        ("Chambre 2", [4100.0, 100.0, 7900.0, 3900.0]),
        ("Chambre 3", [8100.0, 100.0, 11900.0, 3900.0]),
        ("Couloir", [100.0, 4100.0, 11900.0, 5100.0]),
    ] {
        let r = s.execute("spaceadd", &json!({ "points": at(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]), "name": name, "use": "office" })).unwrap();
        rooms.push(r["handle"].clone());
    }
    (s, rooms)
}

#[test]
fn each_room_gets_its_loops_led_to_one_manifold_and_nothing_is_put_twice() {
    for k in [1.0, 1.0 / 25.4] {
        let (mut s, _) = storey(k);
        let r = s.execute("underfloor", &json!({ "maxLength": 80 })).unwrap();
        let all = check_tubes(&s, k);
        for room in r["rooms"].as_array().unwrap().iter().filter(|x| x["name"] != "Couloir") {
            assert_eq!(room["state"], "placed", "{room}");
            assert!(room["gives"].as_f64() >= room["needs"].as_f64() && !room["troubles"].to_string().contains("tooLong"), "{room}");
        }
        assert!(all.iter().all(|(t, _)| t.length_m <= 80.0));
        assert_eq!(r["manifolds"].as_array().unwrap().len(), 1);
        let m = equipment_of(s.doc().unwrap().entity(handle(&r["manifolds"][0]["handle"])).unwrap()).unwrap();
        assert_eq!(m.outlets as usize, all.len(), "an outlet a loop");
        let again = s.execute("underfloor", &json!({})).unwrap();
        assert!(again["created"].as_array().unwrap().is_empty(), "{again}");
        // Laid again when it is asked, one command to undo.
        s.execute("underfloor", &json!({ "replace": true, "shape": "serpentine" })).unwrap();
        check_tubes(&s, k);
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(check_tubes(&s, k).len(), all.len());
    }
}

/// Room outline `points` (mm), a loop laid over it by the command.
fn one_room(points: &[[f64; 2]], more: impl Fn(&mut Session), params: Value) -> (Session, Value) {
    let mut s = session(1.0);
    s.execute("spaceadd", &json!({ "points": points, "name": "Atelier", "use": "office" })).unwrap();
    more(&mut s);
    let r = s.execute("underfloor", &params).unwrap();
    (s, r)
}

#[test]
fn an_l_shaped_room_is_covered_inside_its_edge_and_round_what_is_fixed() {
    let l = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 2500.0], [2800.0, 2500.0], [2800.0, 6000.0], [0.0, 6000.0]];
    let island = |s: &mut Session| {
        s.execute("furnitureadd", &json!({ "at": [4300.0, 1700.0], "model": "island" })).unwrap();
    };
    for shape in ["spiral", "serpentine"] {
        let (s, r) = one_room(&l, island, json!({ "shape": shape, "maxPitch": 150, "minPitch": 150, "edge": 120 }));
        assert_eq!(r["rooms"][0]["state"], "placed", "{r}");
        let outline: Vec<Vec2> = l.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        let island = cadcraft_doc::furniture_model("island").unwrap();
        for (t, line) in check_tubes(&s, 1.0) {
            // The area over the spacing, but for the way from the manifold.
            let floor = t.heated_m2 / 0.15;
            assert!(t.length_m > 0.9 * floor && t.length_m < floor + 30.0, "{} m for {} m²", t.length_m, t.heated_m2);
            for p in line.iter().map(|x| x.0) {
                assert!(point_in_polygon(&outline, p), "outside at {p:?}");
                let (dx, dy) = ((p.x - 4300.0).abs() - island.width_mm / 2.0, (p.y - 1700.0 + island.depth_mm / 2.0).abs() - island.depth_mm / 2.0);
                assert!(dx.max(dy) > 45.0, "on the island at {p:?}");
            }
        }
        let covered: f64 = check_tubes(&s, 1.0).iter().map(|x| x.0.heated_m2).sum();
        assert!(covered > 0.6 * (6.0 * 2.5 + 2.8 * 3.5), "{covered} m² heated");
    }
}

#[test]
fn what_cannot_be_done_is_said() {
    // Too narrow for two tubes.
    let (_, r) = one_room(
        &[[0.0, 0.0], [4000.0, 0.0], [4000.0, 300.0], [0.0, 300.0]],
        |s| {
            s.execute("spaceadd", &json!({ "points": [[0, 500], [4000, 500], [4000, 4500], [0, 4500]], "name": "Salle", "use": "office" })).unwrap();
        },
        json!({}),
    );
    assert_eq!(r["rooms"][0]["state"], "tooSmall", "{r}");
    assert_eq!(r["rooms"][1]["state"], "placed", "{r}");
    // Water barely warmer than the room.
    let square = [[0.0, 0.0], [4000.0, 0.0], [4000.0, 4000.0], [0.0, 4000.0]];
    let tepid = |s: &mut Session| {
        s.execute("heatload", &json!({ "emitter": "underfloor", "flowTemp": 23, "returnTemp": 21 })).unwrap();
    };
    let (_, r) = one_room(&square, tepid, json!({}));
    let room = &r["rooms"][0];
    assert!(room["troubles"].to_string().contains("short") && room["gives"].as_f64() < room["needs"].as_f64(), "{room}");
    let (s, _) = one_room(&square, |_| {}, json!({}));
    let h = s.doc().unwrap().model.iter().find(|e| floor_loop_of(e).is_some()).unwrap().handle.hex();
    let mut s = s;
    assert!(s.execute("floorloopedit", &json!({ "handle": h, "edge": 1990 })).is_err(), "no room left");
    let before = s.execute("floorloops", &json!({})).unwrap()["loops"][0]["lengthM"].as_f64().unwrap();
    s.execute("floorloopedit", &json!({ "handle": h, "pitch": 100 })).unwrap();
    assert!(s.execute("floorloops", &json!({})).unwrap()["loops"][0]["lengthM"].as_f64().unwrap() > before);
}

#[test]
fn the_valves_of_a_manifold_make_its_loops_lose_as_much() {
    let (mut s, _) = storey(1.0);
    s.execute("underfloor", &json!({})).unwrap();
    let r = s.execute("floorloops", &json!({})).unwrap();
    let loops = r["loops"].as_array().unwrap();
    let total: Vec<f64> = loops.iter().map(|q| q["lossKpa"].as_f64().unwrap() + q["toSetKpa"].as_f64().unwrap()).collect();
    assert!(loops.len() > 3 && total.iter().all(|t| (t - total[0]).abs() < 1e-6) && loops.iter().any(|q| q["toSetKpa"] == 0.0), "{r}");
}

#[test]
fn the_take_off_counts_the_tubes_and_the_manifold() {
    let (mut s, _) = storey(1.0);
    s.execute("underfloor", &json!({})).unwrap();
    let tubes: f64 = check_tubes(&s, 1.0).iter().map(|x| x.0.length_m).sum();
    let t = s.doc().unwrap().takeoff("").unwrap();
    let sizes = cadcraft_doc::floor_tubes(&t.floor_loops);
    assert!(sizes.len() == 1 && (sizes[0].2 - tubes).abs() < 0.2, "{sizes:?} for {tubes} m");
    assert!(t.equipment.iter().any(|q| q.size == format!("{} loops", t.floor_loops.len()) && q.count == 1), "{:?}", t.equipment);
}

#[test]
fn a_room_takes_the_covering_of_its_slab_unless_one_is_given() {
    let square = [[0.0, 0.0], [5000.0, 0.0], [5000.0, 5000.0], [0.0, 5000.0]];
    // What the floor gives a square metre, at one spacing; and what came of the room.
    let lay = |layers: Option<Value>, more: Value| {
        let slab = |s: &mut Session| {
            if let Some(l) = &layers {
                s.execute("slabstyleedit", &json!({ "name": "Essai", "components": l })).unwrap();
                s.execute("slabadd", &json!({ "points": square, "style": "Essai" })).unwrap();
            }
        };
        let mut ask = json!({ "minPitch": 200, "maxPitch": 200 });
        ask.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let (s, r) = one_room(&square, slab, ask);
        let loops: Vec<_> = s.doc().unwrap().model.iter().filter_map(|e| floor_loop_of(e)).collect();
        (loops[0].build.covering_r, r["rooms"][0]["gives"].as_f64().unwrap(), r["rooms"][0]["troubles"].to_string())
    };
    let on = |top: &str, mm: f64| json!([{ "name": top, "thickness": mm, "function": "finish" }, { "name": "Fluid screed", "thickness": 65, "function": "finish" }, { "name": "Concrete", "thickness": 200 }]);
    let none = lay(None, json!({}));
    let tiles = lay(Some(on("Carrelage", 10.0)), json!({}));
    let carpet = lay(Some(on("Moquette", 8.0)), json!({}));
    assert!(carpet.0 > tiles.0 && carpet.1 < tiles.1, "{carpet:?} {tiles:?}");
    // A bare slab says nothing of a covering; one given by hand is before that of the slab.
    assert_eq!(lay(Some(json!([{ "name": "Concrete", "thickness": 200 }])), json!({})), none);
    assert_eq!(lay(Some(on("Moquette", 8.0)), json!({ "covering": none.0 })), none);
    // Too thick a carpet is said, and the floor is laid all the same.
    let thick = lay(Some(on("Moquette", 20.0)), json!({}));
    assert!(thick.2.contains("insulating") && !carpet.2.contains("insulating") && thick.1 < carpet.1, "{thick:?}");
}

#[test]
fn a_manifold_counts_its_loops_and_a_depth_out_of_reach_keeps_the_old_ones() {
    let (mut s, rooms) = storey(1.0);
    s.execute("underfloor", &json!({})).unwrap();
    let loops = |s: &Session| s.doc().unwrap().loop_settings();
    let before = loops(&s);
    assert!(before.len() > 2);
    assert!(s.execute("underfloor", &json!({ "replace": true, "depth": -10 })).is_err());
    assert_eq!(loops(&s).len(), before.len());
    // Only the last loop is left, then those of one room are laid: the marks go on, the outlets are the loops.
    let (last, rest) = before.split_last().unwrap();
    s.execute("erase", &json!({ "handles": rest.iter().map(|q| q.handle.clone()).collect::<Vec<_>>() })).unwrap();
    let room = rooms.iter().find(|r| {
        let name = cadcraft_doc::space_of(s.doc().unwrap().entity(handle(r)).unwrap()).unwrap().name;
        name != last.room && rest.iter().any(|q| q.room == name)
    });
    let r = s.execute("underfloor", &json!({ "rooms": [room.unwrap()] })).unwrap();
    let now = loops(&s);
    assert_eq!(r["manifolds"][0]["outlets"].as_u64(), Some(now.len() as u64), "{r}");
    assert_eq!(now.iter().filter(|q| q.tag == last.tag).count(), 1);
    // A loop drawn twice as large has twice the tube.
    let long = now[0].length_m;
    s.doc_mut()
        .unwrap()
        .modify_entity(handle(&json!(now[0].handle)), |e| {
            if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                (i.scale.x, i.scale.y) = (2.0, 2.0);
            }
        })
        .unwrap();
    assert!((loops(&s)[0].length_m - 2.0 * long).abs() < 1e-6);
}
