//! The IFC4 file of a drawing: a well-formed STEP file with the building objects in it.

use cadcraft_doc::Drawing;
use cadcraft_engine::Session;
use serde_json::json;

/// Checks the STEP syntax of what we write: numbered lines, balanced parentheses outside strings, every reference to an entity that exists.
fn check_step(text: &str) -> Vec<(usize, String)> {
    assert!(text.starts_with("ISO-10303-21;\nHEADER;\n") && text.trim_end().ends_with("END-ISO-10303-21;"));
    assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
    let data = text.split("DATA;\n").nth(1).expect("a data section").split("ENDSEC;").next().unwrap();
    let mut entities = Vec::new();
    for (k, line) in data.lines().enumerate() {
        let (num, rest) = line.strip_prefix('#').and_then(|l| l.split_once('=')).unwrap_or_else(|| panic!("line {k}: {line}"));
        let n: usize = num.parse().expect("a number");
        assert_eq!(n, k + 1, "entities are numbered in order");
        assert!(rest.ends_with(");"), "{line}");
        // Parentheses balanced outside the strings, and the references in what is before this entity.
        let (mut depth, mut in_text, mut chars) = (0i32, false, rest.chars().peekable());
        let mut refs = Vec::new();
        while let Some(c) = chars.next() {
            match c {
                '\'' if in_text && chars.peek() == Some(&'\'') => {
                    chars.next();
                }
                '\'' => in_text = !in_text,
                '(' if !in_text => depth += 1,
                ')' if !in_text => depth -= 1,
                '#' if !in_text => {
                    let digits: String = std::iter::from_fn(|| chars.next_if(|d| d.is_ascii_digit())).collect();
                    refs.push(digits.parse::<usize>().expect("a reference"));
                }
                _ => {}
            }
            assert!(depth >= 0, "{line}");
        }
        assert_eq!((depth, in_text), (0, false), "{line}");
        assert!(refs.iter().all(|r| *r >= 1 && *r <= entities.len()), "a reference to a later or missing entity: {line}");
        let name = rest.split('(').next().unwrap().to_string();
        entities.push((n, name));
    }
    entities
}

#[test]
fn a_drawing_is_written_as_a_well_formed_ifc4_file_with_its_building_objects() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]], "style": "Partition 72/48"})).unwrap();
    s.execute("slabadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "thickness": 200, "elevation": 0.0})).unwrap();
    s.execute("columnadd", &json!({"at": [3000, 2000], "section": "HEA 200", "height": 3000})).unwrap();
    s.execute("spaceadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "name": "Bureau é 'A'", "flow": 100})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 1000], [5000, 1000]], "diameter": 200, "altitude": 2.5})).unwrap();
    s.execute("ductadd", &json!({"points": [[500, 2000], [5000, 2000]], "width": 400, "height": 250})).unwrap();
    s.execute("pipeadd", &json!({"points": [[500, 3000], [5000, 3000]], "service": "chilledWater", "dn": 50})).unwrap();
    s.execute("equipmentadd", &json!({"at": [3000, 3500], "model": "Wall rack 9 U"})).unwrap();
    s.execute("equipmentadd", &json!({"at": [4500, 3500], "model": "Wall unit 2.5 kW"})).unwrap();
    s.execute("elecdeviceadd", &json!({"at": [1000, 100], "kind": "socket"})).unwrap();
    s.execute("furnitureadd", &json!({"at": [2000, 3000]})).unwrap();
    s.execute("openingadd", &json!({"type": "door", "at": [3000, 0]})).unwrap();
    s.execute("openingadd", &json!({"type": "window", "at": [6000, 2000]})).unwrap();
    // A bay above a sill, and one too small to be told from the way of a duct.
    s.execute("openingadd", &json!({"type": "bay", "at": [3000, 4000], "width": 900, "height": 1000, "sill": 1000})).unwrap();
    let small = s.execute("openingadd", &json!({"type": "bay", "at": [1000, 4000], "width": 200, "height": 200, "sill": 2000})).unwrap();
    s.execute("beamadd", &json!({"points": [[0, 2000], [6000, 2000]], "section": "IPE 240", "elevation": 2.7})).unwrap();
    s.execute("airterminaladd", &json!({"at": [2500, 1000], "flow": 100})).unwrap();
    s.execute("ahuadd", &json!({"at": [-3000, 0]})).unwrap();
    let bytes = cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let entities = check_step(&text);
    let count = |class: &str| entities.iter().filter(|(_, n)| n == class).count();
    // The wall (one object, four straight pieces) is one IFCWALL with four solids; a slab, a column, the rest, one each.
    assert_eq!(count("IFCWALL"), 1);
    assert!(count("IFCEXTRUDEDAREASOLID") >= 4 + 10, "{}", count("IFCEXTRUDEDAREASOLID"));
    for (class, at_least) in [
        ("IFCSLAB", 1),
        ("IFCCOLUMN", 1),
        ("IFCSPACE", 1),
        ("IFCDUCTSEGMENT", 2),
        ("IFCPIPESEGMENT", 1),
        ("IFCUNITARYEQUIPMENT", 1),
        ("IFCBUILDINGELEMENTPROXY", 1),
        ("IFCOUTLET", 1),
        ("IFCFURNITURE", 1),
    ] {
        assert!(count(class) >= at_least, "{class}: {}", count(class));
    }
    for (class, at_least) in [("IFCDOOR", 1), ("IFCWINDOW", 1), ("IFCBEAM", 1), ("IFCAIRTERMINAL", 1)] {
        assert!(count(class) >= at_least, "{class}: {}", count(class));
    }
    // The number of attributes of each entity is the schema's.
    let arity = |line: &str| {
        let body = line.split_once('=').unwrap().1;
        let inner = &body[body.find('(').unwrap() + 1..body.len() - 2];
        let (mut depth, mut in_text, mut n, mut chars) = (0i32, false, 1usize, inner.chars().peekable());
        while let Some(c) = chars.next() {
            match c {
                '\'' if in_text && chars.peek() == Some(&'\'') => {
                    chars.next();
                }
                '\'' => in_text = !in_text,
                '(' if !in_text => depth += 1,
                ')' if !in_text => depth -= 1,
                ',' if !in_text && depth == 0 => n += 1,
                _ => {}
            }
        }
        n
    };
    let schema = [
        ("IFCPROJECT", 9),
        ("IFCSITE", 14),
        ("IFCBUILDING", 12),
        ("IFCBUILDINGSTOREY", 10),
        ("IFCSPACE", 11),
        ("IFCWALL", 9),
        ("IFCSLAB", 9),
        ("IFCCOLUMN", 9),
        ("IFCBEAM", 9),
        ("IFCDOOR", 13),
        ("IFCWINDOW", 13),
        ("IFCOPENINGELEMENT", 9),
        ("IFCRELVOIDSELEMENT", 6),
        ("IFCRELFILLSELEMENT", 6),
        ("IFCDUCTSEGMENT", 9),
        ("IFCPIPESEGMENT", 9),
        ("IFCAIRTERMINAL", 9),
        ("IFCUNITARYEQUIPMENT", 9),
        ("IFCBUILDINGELEMENTPROXY", 9),
        ("IFCFURNITURE", 9),
        ("IFCOUTLET", 9),
        ("IFCEXTRUDEDAREASOLID", 4),
        ("IFCLOCALPLACEMENT", 2),
        ("IFCAXIS2PLACEMENT3D", 3),
        ("IFCRELAGGREGATES", 6),
        ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 6),
        ("IFCRELDEFINESBYPROPERTIES", 6),
        ("IFCPROPERTYSET", 5),
    ];
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let name = line.split_once('=').unwrap().1.split('(').next().unwrap();
        if let Some((_, n)) = schema.iter().find(|(c, _)| *c == name) {
            assert_eq!(arity(line), *n, "{line}");
        }
    }
    assert_eq!((count("IFCPROJECT"), count("IFCSITE"), count("IFCBUILDING"), count("IFCBUILDINGSTOREY")), (1, 1, 1, 1));
    // Every element is in the storey, the space's name is escaped, and the same drawing gives the same file.
    assert!(text.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE"));
    assert!(text.contains("'Bureau \\X2\\00E9\\X0\\ ''A'''"), "the name of the space escaped");
    assert_eq!(text, String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap());
    // Read back, the same building is there again, the room with its name.
    let back = cadcraft_io::read(text.as_bytes(), "plan.ifc").expect("our own file is read");
    let building = |d: &Drawing| {
        let count = |f: &dyn Fn(&cadcraft_doc::Entity) -> bool| d.model.iter().filter(|e| f(e)).count();
        let names: Vec<_> = d.model.iter().filter_map(|e| cadcraft_doc::space_of(e)).map(|p| p.name).collect();
        let slabs = count(&|e| cadcraft_doc::slab_of(e).is_some());
        (count(&|e| cadcraft_doc::wall_of(e).is_some()), count(&|e| cadcraft_doc::opening_of(e).is_some()), slabs, names)
    };
    assert!(back.read_notes.iter().any(|n| n.contains("1 empty holes")), "what is left out is said: {:?}", back.read_notes);
    s.execute("erase", &json!({"handles": [small["handle"]]})).unwrap();
    let drawn = building(s.doc().unwrap());
    assert!(drawn.0 > 0 && drawn.1 > 0 && !drawn.3.is_empty(), "{drawn:?}");
    assert_eq!(building(&back), drawn);
    // The wall that goes round is as long as it was, between the middles of its sides (72 mm thick, drawn by a face), and closed.
    let round = |d: &Drawing| d.model.iter().find_map(|e| cadcraft_doc::wall_of(e)).expect("a wall");
    let long = |w: &cadcraft_doc::WallParams| {
        let sides = w.path.iter().zip(w.path.iter().cycle().skip(1)).map(|(a, b)| a.dist(*b));
        sides.sum::<f64>()
    };
    let (w, r) = (round(s.doc().unwrap()), round(&back));
    assert!(r.closed && r.path.len() == 4 && (r.style.thickness() - w.style.thickness()).abs() < 0.5, "{r:?}");
    assert!((long(&r) - long(&w)).abs() <= 8.0 * w.style.thickness(), "{} {}", long(&r), long(&w));
    // An empty drawing is still a file, with nothing to read in it.
    let empty = cadcraft_io::write(&Drawing::new_metric(), "vide.ifc").unwrap();
    assert!(cadcraft_io::read(&empty, "vide.ifc").is_err());
    check_step(&String::from_utf8(empty).unwrap());
}

#[test]
fn each_level_is_a_building_storey_at_the_height_of_its_floor_holding_its_objects() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("leveladd", &json!({"name": "Ground", "elevation": 0, "height": 2800})).unwrap();
    s.execute("leveladd", &json!({"name": "First floor", "height": 2600})).unwrap();
    for (level, y) in [("Ground", 0), ("First floor", 5000)] {
        s.execute("levelcurrent", &json!({"name": level})).unwrap();
        s.execute("walladd", &json!({"points": [[0, y], [6000, y]]})).unwrap();
    }
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    let entities = check_step(&text);
    let storeys: Vec<&str> = text.lines().filter(|l| l.contains("IFCBUILDINGSTOREY(")).collect();
    assert_eq!(storeys.len(), 2, "one for each level, none for the default: {storeys:?}");
    assert!(storeys[0].contains("'Ground'") && storeys[1].contains("'First floor'") && storeys[1].contains("2800."), "{storeys:?}");
    assert_eq!(entities.iter().filter(|(_, n)| n == "IFCRELCONTAINEDINSPATIALSTRUCTURE").count(), 2, "each holds its own wall");
}

/// Where the leaves of an opening go and the end their hinges are at, in the drawing, whatever the way its wall runs.
fn swings(d: &Drawing) -> Vec<(String, [i64; 6])> {
    let mut out: Vec<(String, [i64; 6])> = Vec::new();
    for e in d.model.iter() {
        let Some(p) = cadcraft_doc::opening_of(e) else { continue };
        let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { continue };
        let turned = |x: f64, y: f64| {
            let (s, c) = i.rotation.sin_cos();
            let (x, y) = (x * i.scale.x, y * i.scale.y);
            [(x * c - y * s).round() as i64, (x * s + y * c).round() as i64]
        };
        let (side, hinge) = (turned(0.0, if p.flip_side { -1.0 } else { 1.0 }), turned(if p.flip_hand { 1.0 } else { -1.0 }, 0.0));
        let at = [i.insert.x.round() as i64, i.insert.y.round() as i64];
        out.push((format!("{:?} {:?} {:?} {:.0}", p.kind, p.style, p.fire_ei, p.width_mm), [at[0], at[1], side[0], side[1], hinge[0], hinge[1]]));
    }
    out.sort();
    out
}

#[test]
fn a_door_comes_back_from_an_ifc_file_as_it_opens() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    // Walls both ways, so that at least one is read from its other end.
    let mut all = Vec::new();
    for (k, (from, to)) in [([0, 0], [20000, 0]), ([20000, 9000], [0, 9000]), ([-5000, 20000], [-5000, 0])].into_iter().enumerate() {
        s.execute("walladd", &json!({"points": [from, to], "justification": "center"})).unwrap();
        for (n, (kind, style)) in [("door", "standard"), ("door", "sliding"), ("door", "pocket"), ("doubleDoor", "standard"), ("window", "casement")]
            .into_iter()
            .enumerate()
        {
            let along = 1000 + 3500 * n as i64 + 500 * k as i64;
            let at = if from[0] == to[0] { [from[0], along] } else { [along, from[1]] };
            let o = s.execute("openingadd", &json!({"type": kind, "style": style, "at": at})).unwrap();
            s.execute("openingedit", &json!({"handles": [o["handle"]], "flipSide": n % 2 == 0, "flipHand": (n + k) % 2 == 0})).unwrap();
            all.push(o["handle"].clone());
        }
    }
    s.execute("openingedit", &json!({"handles": [all[0]], "fireRating": 60})).unwrap();
    let drawn = swings(s.doc().unwrap());
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    assert_eq!(swings(&cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap()), drawn);
    // Another program's file has none of our own data: the way a door opens and its rating are in what the schema says, neither a window nor a
    // double door having a hinge side.
    let theirs = text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other");
    let doors = |all: Vec<(String, [i64; 6])>| {
        let plain = |(name, [x, y, a, b, c, d]): (String, [i64; 6])| {
            let two = name.starts_with("DoubleDoor");
            (name.replace("Pocket", "Sliding"), [x, y, a, b, if two { 0 } else { c }, if two { 0 } else { d }])
        };
        all.into_iter().filter(|o| !o.0.starts_with("Window")).map(plain).collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(doors(swings(&cadcraft_io::read(theirs.as_bytes(), "plan.ifc").unwrap())), doors(drawn));
}

#[test]
fn a_wall_comes_back_from_an_ifc_file_with_its_layers_on_their_side() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let style = "Brick 200 + mineral wool 120 + plasterboard";
    let paths = [json!([[0, 0], [8000, 0]]), json!([[8000, 5000], [0, 5000]]), json!([[0, 20000], [0, 9000], [9000, 9000]])];
    for (path, justification) in paths.iter().zip(["left", "right", "center"]) {
        s.execute("walladd", &json!({"points": path, "style": style, "justification": justification})).unwrap();
    }
    s.execute("walladd", &json!({"points": [[20000, 0], [20000, 6000], [29000, 6000], [29000, 0]], "closed": true, "style": style})).unwrap();
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    // The outer face of each side of a wall: where it is, and the style behind it.
    let outer = |d: &Drawing| {
        let mut all: Vec<([i64; 2], cadcraft_doc::WallStyle)> = Vec::new();
        for e in d.model.iter() {
            let (Some(w), cadcraft_doc::EntityKind::Insert(i)) = (cadcraft_doc::wall_of(e), &e.kind) else { continue };
            let left = match w.justification {
                cadcraft_doc::WallJustification::Left => 0.0,
                cadcraft_doc::WallJustification::Center => w.style.thickness() / 2.0,
                cadcraft_doc::WallJustification::Right => w.style.thickness(),
            };
            let next = w.path.iter().cycle().skip(1);
            for (a, b) in w.path.iter().zip(next).take(w.path.len() - usize::from(!w.closed)) {
                let n = (*b - *a).normalized().perp();
                let (n, on) = (n, *a + n * left + cadcraft_geom::Vec2::new(i.insert.x, i.insert.y));
                // The face's line, and the way it looks.
                all.push(([on.dot(n).round() as i64, (n.y.atan2(n.x).to_degrees().round() as i64).rem_euclid(360)], w.style.clone()));
            }
        }
        all.sort_by_key(|f| f.0);
        all
    };
    let drawn = outer(s.doc().unwrap());
    assert_eq!(drawn.len(), 8);
    assert_eq!(outer(&cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap()), drawn);
    // Another program's file: the same layers at the same place, without our hatches.
    let theirs = text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other");
    let plain = |all: Vec<([i64; 2], cadcraft_doc::WallStyle)>| -> Vec<_> {
        all.into_iter().map(|(at, s)| (at, s.components.into_iter().map(|c| (c.name, c.thickness, c.function)).collect::<Vec<_>>())).collect()
    };
    assert_eq!(plain(outer(&cadcraft_io::read(theirs.as_bytes(), "plan.ifc").unwrap())), plain(drawn));
}

#[test]
fn columns_and_beams_come_back_from_an_ifc_file_with_their_section() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("columnadd", &json!({"at": [0, 0], "section": "HEA 200", "height": 3000, "rotation": 90})).unwrap();
    s.execute("columnadd", &json!({"at": [6000, 0], "section": "BA 300x500", "height": 2800, "rotation": 30, "elevation": 0.2})).unwrap();
    s.execute("columnadd", &json!({"at": [0, 8000], "section": "BA Ø400"})).unwrap();
    s.execute("beamadd", &json!({"points": [[0, 0], [6000, 0]], "section": "IPE 240", "elevation": 2.7})).unwrap();
    s.execute("beamadd", &json!({"points": [[9000, 5000], [2000, 1000]], "section": "BA 200x400", "elevation": 2.5})).unwrap();
    let members = |d: &Drawing| {
        let mut all: Vec<String> = Vec::new();
        for e in d.model.iter() {
            let (Some(p), cadcraft_doc::EntityKind::Insert(i)) = (cadcraft_doc::struct_of(e), &e.kind) else { continue };
            let turn = i.rotation.to_degrees().round().rem_euclid(360.0);
            all.push(format!(
                "{} {} {},{} {turn} z{:.0} h{:.0} l{:.0} {:.0}/{:.0}",
                p.kind.name(),
                p.section,
                i.insert.x.round() as i64,
                i.insert.y.round() as i64,
                p.elevation_mm,
                p.height_mm,
                p.length,
                p.trim_start_mm,
                p.trim_end_mm
            ));
        }
        all.sort();
        all
    };
    let drawn = members(s.doc().unwrap());
    assert_eq!(drawn.len(), 5);
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    assert_eq!(members(&cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap()), drawn);
    // From another program: the same sections at the same place, a beam stopping where it shows it does.
    let theirs = cadcraft_io::read(text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other").as_bytes(), "plan.ifc").unwrap();
    let sections =
        |all: &[String]| all.iter().map(|m| m.split(" l").next().unwrap_or(m).to_string()).filter(|m| m.starts_with("column")).collect::<Vec<_>>();
    assert_eq!(sections(&members(&theirs)), sections(&drawn));
    assert_eq!(members(&theirs).len(), 5, "{:?}", theirs.read_notes);
}

#[test]
fn a_curved_wall_comes_back_from_an_ifc_file_as_the_same_arc_with_its_door() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let style = "Brick 200 + mineral wool 120 + plasterboard";
    // An arc alone, one turning the other way, and one between two straight sides.
    for (points, bulges) in [
        (json!([[0, 0], [8000, 0]]), json!([0.5])),
        (json!([[0, 9000], [6000, 9000]]), json!([-1.0])),
        (json!([[20000, 0], [26000, 0], [30000, 4000], [30000, 9000]]), json!([0.0, 0.414213562, 0.0])),
    ] {
        s.execute("walladd", &json!({"points": points, "bulges": bulges, "style": style, "justification": "center"})).unwrap();
    }
    s.execute("openingadd", &json!({"type": "door", "at": [4000, -2000], "flipHand": true})).unwrap();
    let arcs = |d: &Drawing| {
        let mut all: Vec<Vec<[i64; 3]>> = Vec::new();
        for e in d.model.iter() {
            let (Some(w), cadcraft_doc::EntityKind::Insert(i)) = (cadcraft_doc::wall_of(e), &e.kind) else { continue };
            assert!((w.style.thickness() - 347.5).abs() < 0.5 && w.style.components.len() == 4, "{:?}", w.style);
            let bulges = w.bulges.iter().copied().chain(std::iter::repeat(0.0));
            let at = |(p, b): (&cadcraft_geom::Vec2, f64)| {
                [(p.x + i.insert.x).round() as i64, (p.y + i.insert.y).round() as i64, (b * 1000.0).round() as i64]
            };
            all.push(w.path.iter().zip(bulges).map(at).collect());
        }
        all.sort();
        all
    };
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    let back = cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap();
    assert_eq!(arcs(&back), arcs(s.doc().unwrap()));
    assert_eq!(swings(&back), swings(s.doc().unwrap()));
}

#[test]
fn a_sloping_slab_comes_back_from_an_ifc_file_with_its_slope() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for (points, slope, way, kind) in [
        (json!([[1000, 2000], [9000, 2000], [9000, 7000], [5000, 7000], [5000, 9000], [1000, 9000]]), 57.7, 30.0, "roof"),
        (json!([[20000, 0], [26000, 0], [26000, 6000], [20000, 6000]]), 2.0, 270.0, "roof"),
        (json!([[20000, 9000], [26000, 9000], [26000, 15000], [20000, 15000]]), 0.0, 0.0, "foundation"),
    ] {
        let made = s.execute("slabadd", &json!({"points": points, "thickness": 200, "elevation": 5.0, "kind": kind})).unwrap();
        s.execute("slabedit", &json!({"handle": made["handle"], "slope": slope, "slopeDirection": way})).unwrap();
    }
    let slabs = |d: &Drawing| {
        let mut all: Vec<String> = Vec::new();
        for e in d.model.iter() {
            let (Some(p), cadcraft_doc::EntityKind::Insert(i)) = (cadcraft_doc::slab_of(e), &e.kind) else { continue };
            let mut at: Vec<[i64; 2]> = p.outline.iter().map(|v| [(v.x + i.insert.x).round() as i64, (v.y + i.insert.y).round() as i64]).collect();
            at.sort();
            let way = p.slope_direction_deg.round().rem_euclid(360.0);
            all.push(format!("{:?} {at:?} {:.0} {:.0} {:.1} {way}", p.kind, p.thickness_mm, p.elevation_mm, p.slope_pct));
        }
        all.sort();
        all
    };
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    let drawn = slabs(s.doc().unwrap());
    assert!(drawn.len() == 3 && drawn.iter().any(|d| d.contains(" 57.7 30")), "{drawn:?}");
    assert_eq!(slabs(&cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap()), drawn);
}

/// Every kind of object we read, in a file damaged in many ways: it is refused or read in part, never a crash nor an endless read.
#[test]
fn a_damaged_ifc_file_with_every_object_is_refused_or_read_in_part() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for (command, params) in [
        ("walladd", json!({"points": [[0, 0], [8000, 0]], "bulges": [0.5], "style": "Brick 200 + mineral wool 120 + plasterboard"})),
        ("walladd", json!({"points": [[0, 9000], [8000, 9000]]})),
        ("openingadd", json!({"type": "door", "at": [4000, 9000]})),
        ("columnadd", json!({"at": [2000, 5000], "section": "BA Ø400"})),
        ("beamadd", json!({"points": [[0, 5000], [6000, 5000]], "section": "IPE 240"})),
        ("slabadd", json!({"points": [[0, 0], [8000, 0], [8000, 9000], [0, 9000]], "kind": "roof"})),
        ("ductadd", json!({"points": [[0, 6000], [4000, 6000], [4000, 8000]], "diameter": 250})),
        ("pipeadd", json!({"points": [[0, 7000], [3000, 7000]], "service": "hotWater", "dn": 25})),
        ("airterminaladd", json!({"at": [4000, 8000], "flow": 120})),
    ] {
        let made = s.execute(command, &params).unwrap();
        if command == "slabadd" {
            s.execute("slabedit", &json!({"handle": made["handle"], "slope": 30.0})).unwrap();
        }
    }
    let good = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    damage(&good);
    // The same with nothing of ours to go by: every object is read in its shape.
    damage(&good.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other"));
}

fn damage(good: &str) {
    let lines: Vec<&str> = good.lines().collect();
    let try_with = |k: usize, line: &str| {
        let mut all = lines.clone();
        all[k] = line;
        let _ = cadcraft_io::read(all.join("\n").as_bytes(), "bad.ifc");
    };
    for (k, line) in lines.iter().enumerate().filter(|(_, l)| l.starts_with('#')) {
        try_with(k, "");
        let Some((head, args)) = line.split_once('(') else { continue };
        let own = head.split('=').next().unwrap_or("#1");
        // Its numbers out of any measure, then its references turned back on itself.
        for wrong in ["1.E308", "-1.", "0."] {
            let numbers = args.split(',').map(|a| {
                if a.contains('.') && !a.contains('\'') && a.trim_matches(['(', ')', ';']).parse::<f64>().is_ok() {
                    a.replace(a.trim_matches(['(', ')', ';']), wrong)
                } else {
                    a.to_string()
                }
            });
            let changed = format!("{head}({}", numbers.collect::<Vec<_>>().join(","));
            if changed != *line {
                try_with(k, &changed);
            }
        }
        let looped = args
            .split(',')
            .map(|a| if a.trim_start_matches('(').starts_with('#') { a.replace(a.trim_matches(['(', ')', ';']), own) } else { a.to_string() });
        try_with(k, &format!("{head}({}", looped.collect::<Vec<_>>().join(",")));
    }
}

#[test]
fn a_room_comes_back_from_an_ifc_file_with_its_use_its_temperatures_and_its_flow() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    let square = |x: f64| json!([[x, 0], [x + 5000.0, 0], [x + 5000.0, 4000], [x, 4000]]);
    for (x, params) in [
        (0.0, json!({"name": "A 01", "use": "office", "occupants": 4, "winterTemp": 21, "summerTemp": 25, "ceilingHeight": 2.6})),
        (10000.0, json!({"name": "A 02", "use": "kitchen", "flow": 90, "winterTemp": 18})),
        (20000.0, json!({"name": "A 03", "use": "meeting", "occupants": 12, "flow": 400})),
    ] {
        let mut all = params;
        all["points"] = square(x);
        s.execute("spaceadd", &all).unwrap();
    }
    let rooms = |d: &Drawing| {
        let mut all: Vec<_> = d.model.iter().filter_map(|e| cadcraft_doc::space_of(e)).collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    };
    let said = |d: &Drawing| {
        let line = |p: &cadcraft_doc::SpaceParams| {
            format!("{} {:?} {} {:?} {:?} {:.0}", p.name, p.room, p.occupants, p.options.winter_c, p.options.summer_c, p.flow().unwrap_or(0.0))
        };
        rooms(d).iter().map(line).collect::<Vec<_>>()
    };
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    let back = |text: &str| cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap();
    assert_eq!(rooms(&back(&text)), rooms(s.doc().unwrap()));
    // From another program: what the public properties say is the same.
    let theirs = text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other");
    assert_eq!(said(&back(&theirs)), said(s.doc().unwrap()));
    // Its degrees in kelvins and its flows in litres per second (a cubic decimetre): the same numbers mean something else.
    let other = theirs.replace(".DEGREE_CELSIUS.", ".KELVIN.").replace("TEMPERATUREMEASURE(21.", "TEMPERATUREMEASURE(294.15");
    let metre = "IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)";
    let d = back(&other.replace(metre, "IFCSIUNIT(*,.LENGTHUNIT.,.DECI.,.METRE.)"));
    let all = rooms(&d);
    assert!(all[0].options.winter_c == Some(21.0) && all[0].options.summer_c.is_none(), "{:?}", all[0].options);
    assert!((all[2].flow().unwrap() - 0.4).abs() < 0.05, "{:?}", all[2].flow());
    assert!(d.read_notes.iter().any(|n| n.contains("cannot be used")), "{:?}", d.read_notes);
}

#[test]
fn the_networks_come_back_from_an_ifc_file_as_they_were_drawn() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for (command, params) in [
        ("ahuadd", json!({"at": [0, 0], "name": "CTA 1", "rotation": 30})),
        ("ductadd", json!({"points": [[3000, 0], [9000, 0], [9000, 5000]], "diameter": 315, "altitude": 2.7})),
        ("ductadd", json!({"points": [[6000, -3000], [6000, 3000]], "diameter": 250, "air": "extract", "altitude": 3.2})),
        ("ductadd", json!({"points": [[0, 8000], [5000, 9000]], "width": 400, "height": 200})),
        ("pipeadd", json!({"points": [[0, -3000], [7000, -3000]], "service": "hotWater", "dn": 25, "altitude": 2.5})),
        ("pipeadd", json!({"points": [[0, -4000], [4000, -7000]], "service": "wasteWater", "dn": 100, "slope": 2})),
        ("airterminaladd", json!({"at": [9000, 5000], "flow": 120, "rotation": 45})),
        ("ductaccessoryadd", json!({"at": [4000, 0], "kind": "fireDamper", "diameter": 315})),
        ("equipmentadd", json!({"at": [12000, 0], "kind": "cassette", "rotation": 90})),
        ("riseradd", json!({"at": [15000, 0], "width": 600, "depth": 400, "name": "VMC 1"})),
        ("piperiseradd", json!({"points": [[15000, 3000], [15600, 3000], [15600, 3400], [15000, 3400]], "name": "CT 1"})),
        ("fixtureadd", json!({"at": [18000, 0], "kind": "wc"})),
        ("elecdeviceadd", json!({"at": [18000, 3000], "kind": "light"})),
        ("cableadd", json!({"points": [[18000, 3000], [21000, 3000]], "circuit": "TD1-C3"})),
        ("trunkingadd", json!({"points": [[0, 12000], [6000, 12000], [6000, 15000]], "usage": "electric"})),
        ("furnitureadd", json!({"at": [22000, 0], "rotation": 90})),
        ("pipepartadd", json!({"at": [30000, 0], "kind": "isolationValve", "rotation": 90})),
        ("pipepartadd", json!({"at": [30000, 3000], "kind": "boiler"})),
        ("controladd", json!({"at": [30000, 6000], "kind": "co2"})),
        ("stairadd", json!({"at": [35000, 0], "rotation": 30})),
        ("elevatoradd", json!({"at": [32000, 9000], "angle": 30})),
        ("railadd", json!({"points": [[35000, 5000], [38000, 5000], [38000, 7000]]})),
        ("curtainadd", json!({"points": [[40000, 0], [46000, 0], [46000, 3000]]})),
        ("fenceadd", json!({"points": [[40000, 20000], [46000, 20000], [46000, 23000]], "model": "boards", "rise": 500, "gates": [{"at": 1000}]})),
        ("gateadd", json!({"points": [[60000, 20000], [60000, 24000]], "model": "sheet", "top": "arched"})),
        ("pergolaadd", json!({"at": [80000, 0], "width": 6000, "depth": 3500, "angle": 30, "attached": true})),
        ("roofframeadd", json!({"points": [[90000, 0], [102000, 0], [90000, 9000]]})),
        ("roofframeadd", json!({"points": [[110000, 0], [122000, 0], [110000, 9000]], "model": "portal", "elevation": 4})),
        ("ceilingadd", json!({"points": [[40000, 5000], [46000, 5000], [46000, 9000], [40000, 9000]], "angle": 20})),
        ("roofadd", json!({"points": [[50000, 0], [60000, 0], [60000, 7000], [50000, 7000]], "kind": "gable"})),
    ] {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    let floor = [[70000.0, 0.0], [74000.0, 0.0], [74000.0, 3000.0], [70000.0, 3000.0]].map(|p| cadcraft_doc::geom::Vec2::new(p[0], p[1])).to_vec();
    let units = cadcraft_doc::HvacUnits::of(s.doc().unwrap());
    let floor_loop = cadcraft_doc::FloorLoopParams::new("C1.1", floor, units);
    s.doc_mut().unwrap().add_floor_loop(&cadcraft_doc::Space::Model, Default::default(), floor_loop).unwrap();
    let ducts: Vec<u64> = s.doc().unwrap().model.iter().filter(|e| cadcraft_doc::duct_of(e).is_some()).map(|e| e.handle.0).collect();
    s.execute("ductcross", &json!({"under": format!("{:X}", ducts[2]), "over": format!("{:X}", ducts[0])})).unwrap();
    let objects = |d: &Drawing| {
        let handle = |h: u64| d.model.iter().find(|e| e.handle.0 == h).and_then(|e| cadcraft_doc::duct_of(e)).map_or(0.0, |p| p.diameter_mm);
        let mut all: Vec<String> = Vec::new();
        for e in d.model.iter() {
            let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { continue };
            // A mark of a duct passing under another names it by its handle: what it names is the same duct.
            let marks: Vec<f64> = cadcraft_doc::duct_of(e).map_or(Vec::new(), |p| p.covers.iter().map(|c| handle(c.over)).collect());
            // What is on no level is read back on the one made for it.
            let level = r#"{"code":1001,"value":"CADCRAFT_LEVEL"},{"code":1000,"value":"Level 0"},"#;
            let mut data = serde_json::to_string(&e.common.xdata).unwrap().replace(level, "");
            if let Some(p) = cadcraft_doc::duct_of(e).filter(|p| !p.covers.is_empty()) {
                data = format!("{:?} {:?}", p.gaps_mm, p.diameter_mm);
            }
            all.push(format!(
                "{} {:.1} {:.1} {:.3} {} {marks:?} {data}",
                e.common.layer,
                i.insert.x + 0.01,
                i.insert.y + 0.01,
                i.rotation.sin() + 0.0001,
                i.scale.x
            ));
        }
        all.sort();
        all
    };
    let drawn = objects(s.doc().unwrap());
    assert!(drawn.len() == 33 && drawn.iter().any(|o| o.contains("[315.0]")), "{drawn:#?}");
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    check_step(&text);
    let back = objects(&cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap());
    for (a, b) in drawn.iter().zip(&back) {
        assert_eq!(a, b);
    }
    assert_eq!(back.len(), drawn.len());
}

#[test]
fn the_networks_of_another_program_are_read_in_their_shapes_at_their_altitude() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    for (command, params) in [
        ("ductadd", json!({"points": [[0, 0], [6000, 0], [6000, 5000]], "diameter": 315, "altitude": 2.7})),
        ("ductadd", json!({"points": [[0, 8000], [5000, 9000]], "width": 400, "height": 200, "altitude": 2.4})),
        ("pipeadd", json!({"points": [[0, -3000], [7000, -3000]], "service": "hotWater", "dn": 25, "altitude": 2.5})),
        ("airterminaladd", json!({"at": [6000, 5000], "flow": 120, "rotation": 30})),
        ("elecdeviceadd", json!({"at": [2000, 4000], "kind": "light", "height": 2600})),
        ("fixtureadd", json!({"at": [0, 12000], "kind": "wc"})),
    ] {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    let found = |d: &Drawing| {
        let mut all = Vec::new();
        for e in d.model.iter() {
            let run = d.duct_ends(e.handle).map(|(p, a, b)| (format!("duct {:?} {} {:?}", p.shape, p.size_label(), p.level_mm), a, b));
            let pipe = d.pipe_ends(e.handle).map(|(p, a, b)| (format!("pipe {:?} {} {:?}", p.service, p.dn_mm, p.level_mm), a, b));
            if let Some((what, a, b)) = run.or(pipe) {
                let mut ends = [a, b].map(|p| format!("{:.0} {:.0}", p.x + 0.01, p.y + 0.01));
                ends.sort();
                all.push(format!("{what} {ends:?}"));
            }
            if let Some(l) = cadcraft_doc::device_of(e) {
                all.push(format!("light {:?}", l.height_mm));
            }
            if let Some(t) = cadcraft_doc::air_terminal_of(e) {
                all.push(format!("terminal {} {} {:?}", t.model.width_mm, t.model.depth_mm, t.bottom_mm));
            }
        }
        all.sort();
        all
    };
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    let theirs = text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other").replace("'Duct ", "'Return Air ");
    let back = cadcraft_io::read(theirs.as_bytes(), "theirs.ifc").unwrap();
    let drawn = found(s.doc().unwrap());
    assert!(drawn.len() == 6, "{drawn:#?}");
    assert_eq!(found(&back), drawn);
    assert!(back.model.iter().filter_map(|e| cadcraft_doc::duct_of(e)).all(|p| p.air == cadcraft_doc::AirDirection::Extract));
    // What the file does not say is said, and a fixture nothing here is made from keeps its true shape.
    assert!(back.read_notes.iter().any(|n| n.contains("1 objects") && n.contains("true shape")), "{:?}", back.read_notes);
    assert!(back.blocks.values().any(|b| b.entities.iter().any(|e| matches!(e.kind, cadcraft_doc::EntityKind::PolyfaceMesh(_)))));
    assert!(back.read_notes.iter().any(|n| n.contains("1 terminals do not say their flow")), "{:?}", back.read_notes);
}

#[test]
fn a_valve_of_another_program_is_put_on_the_pipe_it_is_in() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("pipeadd", &json!({"points": [[0, 0], [4000, 3000]], "service": "hotWater", "dn": 25, "altitude": 2.5})).unwrap();
    s.execute("pipepartadd", &json!({"at": [2000, 1500], "kind": "checkValve"})).unwrap();
    // No pipe goes through this one: which way it is and what it is on are not known.
    s.execute("pipepartadd", &json!({"at": [2000, 9000], "kind": "checkValve"})).unwrap();
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    let back = cadcraft_io::read(text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other").as_bytes(), "theirs.ifc").unwrap();
    let valves: Vec<_> = back
        .model
        .iter()
        .filter_map(|e| match (&e.kind, cadcraft_doc::part_of(e)) {
            (cadcraft_doc::EntityKind::Insert(i), Some(p)) => Some((p, i.insert, i.rotation)),
            _ => None,
        })
        .collect();
    let [(p, at, turn)] = valves.as_slice() else { panic!("one valve is read: {valves:?}") };
    assert_eq!((p.kind, p.dn_mm), (cadcraft_doc::PartKind::CheckValve, Some(25.0)));
    assert!((at.x - 2000.0).abs() < 1.0 && (at.y - 1500.0).abs() < 1.0 && (turn.tan() - 0.75).abs() < 1e-3, "{at:?} {turn}");
}

#[test]
fn the_dampers_and_boxes_of_another_program_are_put_on_their_duct() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("ductadd", &json!({"points": [[0, 0], [9000, 0]], "width": 500, "height": 300, "altitude": 2.5})).unwrap();
    let kinds = ["damper", "fireDamper", "motorDamper", "silencer", "vavBox"];
    for (x, kind) in (1..).zip(kinds) {
        let made = s.execute("ductaccessoryadd", &json!({"at": [1500 * x, 0], "type": kind})).unwrap();
        s.execute("ductaccessoryedit", &json!({"handle": made["handle"], "altitude": 2.5})).unwrap();
    }
    let found = |d: &Drawing| {
        let mut all: Vec<String> = d
            .model
            .iter()
            .filter_map(|e| match (&e.kind, cadcraft_doc::accessory_of(e)) {
                (cadcraft_doc::EntityKind::Insert(i), Some(p)) => {
                    Some(format!("{:?} {} {} {:?} {:.0}", p.kind, p.length_mm, p.diameter_mm, p.bottom_mm, i.insert.x))
                }
                _ => None,
            })
            .collect();
        all.sort();
        all
    };
    let text = String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    let theirs = text.replace(cadcraft_doc::IFC_DATA_PROPERTY, "Other");
    let drawn = found(s.doc().unwrap());
    assert_eq!(drawn.len(), kinds.len());
    assert_eq!(found(&cadcraft_io::read(theirs.as_bytes(), "theirs.ifc").unwrap()), drawn);
    // A kind that is not ours is not taken for another.
    let back = cadcraft_io::read(theirs.replace(".BALANCINGDAMPER.", ".BACKDRAFTDAMPER.").as_bytes(), "theirs.ifc").unwrap();
    assert_eq!(found(&back).len(), kinds.len() - 1);
}

/// EXPORT writes the building model too, named after its file.
#[test]
fn export_writes_the_building_model() {
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": "Partition 72/48"})).unwrap();
    let dir = std::env::temp_dir().join(format!("cc-export-ifc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("maison.ifc");
    s.execute("export", &json!({"path": path.to_string_lossy()})).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(check_step(&text).iter().any(|e| e.1.starts_with("IFCWALL")) && text.contains("maison"));
}

#[test]
fn the_gutters_the_boards_and_the_soffit_go_with_their_roof() {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s.execute("roofadd", &json!({"points": [[0, 0], [10000, 0], [10000, 7000], [0, 7000]], "kind": "hip", "overhang": 500})).unwrap();
    let write = |s: &Session| String::from_utf8(cadcraft_io::write(s.doc().unwrap(), "plan.ifc").unwrap()).unwrap();
    let text = write(&s);
    check_step(&text);
    for part in [".GUTTER.", ".RIGIDSEGMENT.", ".MOLDING.", ".CLADDING."] {
        assert_eq!(text.matches(part).count(), 1, "{part}");
    }
    // Read back, a gutter is not a pipe: it comes with the roof.
    let back = cadcraft_io::read(text.as_bytes(), "plan.ifc").unwrap();
    assert_eq!(back.model.iter().count(), 1);
    let h = s.doc().unwrap().model.iter().next().unwrap().handle.hex();
    s.execute("roofedit", &json!({"handle": h, "gutters": false, "boards": false, "soffit": false})).unwrap();
    assert!(!write(&s).contains(".GUTTER."));
}
