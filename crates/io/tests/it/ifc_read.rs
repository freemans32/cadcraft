//! IFC files read as a plan: levels, walls, openings, rooms and slabs at their true place and size, whatever the units; what is not read is said.

use cadcraft_doc::{Drawing, OpeningKind, level_of, opening_of, space_of, wall_of};
use cadcraft_geom::Vec2;

/// Two storeys, a wall turned by 30° with a door in it, a wall made of a repeated shape, an L-shaped room and a bent wall, `unit` being the file's unit
/// of length and every size given in it.
fn model(unit: &str, k: f64) -> String {
    let v = |mm: f64| format!("{:?}", mm / k);
    let box_at = |n: usize, x: f64, w: f64, d: f64, z: f64, h: f64| {
        format!(
            "#{n}0=IFCCARTESIANPOINT(({x},0.,{z}));#{n}1=IFCAXIS2PLACEMENT3D(#{n}0,$,$);#{n}2=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{w},{d});\n\
             #{n}3=IFCEXTRUDEDAREASOLID(#{n}2,#{n}1,#5,{h});#{n}4=IFCSHAPEREPRESENTATION(#4,'Body','SweptSolid',(#{n}3));#{n}5=IFCPRODUCTDEFINITIONSHAPE($,$,(#{n}4));\n",
            x = v(x),
            z = v(z),
            w = v(w),
            d = v(d),
            h = v(h)
        )
    };
    let outline = |n: usize, pts: &[(f64, f64)]| {
        let list: Vec<String> = pts.iter().enumerate().map(|(i, _)| format!("#{n}2{i}")).collect();
        let points: String = pts.iter().enumerate().map(|(i, p)| format!("#{n}2{i}=IFCCARTESIANPOINT(({},{}));", v(p.0), v(p.1))).collect();
        format!(
            "{points}#{n}0=IFCPOLYLINE(({}));#{n}1=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{n}0);#{n}3=IFCEXTRUDEDAREASOLID(#{n}1,$,#5,{});\n\
             #{n}4=IFCSHAPEREPRESENTATION(#4,'Body','SweptSolid',(#{n}3));#{n}5=IFCPRODUCTDEFINITIONSHAPE($,$,(#{n}4));\n",
            list.join(","),
            v(2500.0)
        )
    };
    let l_room = [(0.0, 0.0), (6000.0, 0.0), (6000.0, 2000.0), (3000.0, 2000.0), (3000.0, 4000.0), (0.0, 4000.0), (0.0, 0.0)];
    let bent = [(0.0, 0.0), (3000.0, 0.0), (3000.0, 3000.0), (2800.0, 3000.0), (2800.0, 200.0), (0.0, 200.0), (0.0, 0.0)];
    [
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n".to_string(),
        format!("#1=IFCPROJECT('p',$,'P',$,$,$,$,(#4),#2);#2=IFCUNITASSIGNMENT((#3));{unit}\n#5=IFCDIRECTION((0.,0.,1.));#6=IFCDIRECTION((0.8660254,0.5,0.));"),
        format!("#7=IFCCARTESIANPOINT((0.,0.,{}));#8=IFCAXIS2PLACEMENT3D(#7,$,$);#9=IFCLOCALPLACEMENT($,#8);", v(3000.0)),
        "#10=IFCBUILDINGSTOREY('a',$,'Haut',$,$,#9,$,$,.ELEMENT.,$);#11=IFCBUILDINGSTOREY('b',$,'Bas',$,$,$,$,$,.ELEMENT.,$);\n".to_string(),
        format!("#12=IFCCARTESIANPOINT(({},{},0.));#13=IFCAXIS2PLACEMENT3D(#12,#5,#6);#14=IFCLOCALPLACEMENT($,#13);\n", v(1000.0), v(2000.0)),
        // A wall 4 m long, 200 mm thick and 2.7 m high, turned by 30°; a door 900 mm wide in it.
        box_at(20, 2000.0, 4000.0, 200.0, 0.0, 2700.0),
        box_at(21, 1500.0, 900.0, 400.0, 0.0, 2040.0),
        "#30=IFCWALLSTANDARDCASE('w',$,'Mur',$,'Brique',#14,#205,$);#31=IFCOPENINGELEMENT('o',$,$,$,$,#14,#215,$);#32=IFCDOOR('d',$,'Porte',$,$,#14,$,$,$,$);\n".to_string(),
        "#33=IFCRELVOIDSELEMENT('v',$,$,$,#30,#31);#34=IFCRELFILLSELEMENT('f',$,$,$,#31,#32);\n".to_string(),
        // The same shape repeated, seen in a mirror, on the storey above.
        "#40=IFCREPRESENTATIONMAP(#41,#204);#41=IFCAXIS2PLACEMENT3D(#42,$,$);#42=IFCCARTESIANPOINT((0.,0.,0.));#43=IFCDIRECTION((-1.,0.,0.));\n".to_string(),
        "#44=IFCCARTESIANTRANSFORMATIONOPERATOR3D(#43,$,#42,1.,$);#45=IFCMAPPEDITEM(#40,#44);#46=IFCSHAPEREPRESENTATION(#4,'Body','MappedRepresentation',(#45));\n"
            .to_string(),
        "#47=IFCPRODUCTDEFINITIONSHAPE($,$,(#46));#48=IFCWALL('m',$,$,$,$,#9,#47,$);\n".to_string(),
        outline(50, &l_room),
        "#60=IFCSPACE('s',$,'12',$,$,$,#505,'S\\X2\\00E9\\X0\\jour',.ELEMENT.,$,$);\n".to_string(),
        outline(51, &bent),
        "#61=IFCWALL('b',$,$,$,$,$,#515,$);#62=IFCCOLUMN('c',$,$,$,$,#14,#205,$);\n".to_string(),
        "#70=IFCRELCONTAINEDINSPATIALSTRUCTURE('r',$,$,$,(#30,#32,#61),#11);#71=IFCRELCONTAINEDINSPATIALSTRUCTURE('q',$,$,$,(#48),#10);\n".to_string(),
        "#72=IFCRELAGGREGATES('t',$,$,$,#11,(#60));\nENDSEC;\nEND-ISO-10303-21;\n".to_string(),
    ]
    .concat()
}

const MM: &str = "#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);";
const FEET: &str = "#3=IFCCONVERSIONBASEDUNIT($,.LENGTHUNIT.,'FOOT',#80);#80=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.3048),#81);#81=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);";
const METRE: &str = "#3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);";

fn read(text: &str) -> Drawing {
    cadcraft_io::read(text.as_bytes(), "model.ifc").expect("the file is read")
}

fn wall_ends(e: &cadcraft_doc::Entity) -> (Vec2, Vec2) {
    let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { panic!("a wall is a block reference") };
    let w = wall_of(e).expect("a wall");
    let at = |p: Vec2| Vec2::new(i.insert.x, i.insert.y) + p;
    (at(w.path[0]), at(w.path[1]))
}

#[test]
fn a_model_is_read_at_its_place_whatever_its_unit() {
    for (unit, k) in [(MM, 1.0), (METRE, 1000.0), (FEET, 304.8)] {
        let d = read(&model(unit, k));
        assert_eq!(
            d.levels.iter().map(|l| (l.name.as_str(), l.elevation_mm.round())).collect::<Vec<_>>(),
            [("Bas", 0.0), ("Haut", 3000.0)],
            "{unit}"
        );
        assert_eq!(d.level_view.current, "Bas", "the storeys are not shown one over the other");
        let mut walls: Vec<_> = d.model.iter().filter(|e| wall_of(e).is_some()).collect();
        walls.sort_by_key(|e| level_of(e));
        assert_eq!(walls.len(), 2);
        let (a, b) = wall_ends(walls[0]);
        let far = Vec2::new(1000.0, 2000.0) + Vec2::from_angle(30f64.to_radians()) * 4000.0;
        let near = Vec2::new(1000.0, 2000.0);
        assert!((a.dist(near) < 1.0 && b.dist(far) < 1.0) || (b.dist(near) < 1.0 && a.dist(far) < 1.0), "{a:?} {b:?}");
        let w = wall_of(walls[0]).expect("a wall");
        assert!((w.style.thickness() - 200.0).abs() < 0.1 && (w.height - 2700.0).abs() < 0.1);
        // The mirrored one goes the other way from the same point, on its own storey.
        let (a, b) = wall_ends(walls[1]);
        assert!(a.x.min(b.x) < -3999.0 && a.x.max(b.x).abs() < 1.0 && level_of(walls[1]).as_deref() == Some("Haut"), "{a:?} {b:?}");

        let doors: Vec<_> = d.model.iter().filter_map(|e| Some((e, opening_of(e)?))).collect();
        assert_eq!(doors.len(), 1);
        let (e, p) = &doors[0];
        let cadcraft_doc::EntityKind::Insert(i) = &e.kind else { panic!("an opening is a block reference") };
        let centre = Vec2::new(1000.0, 2000.0) + Vec2::from_angle(30f64.to_radians()) * 1500.0;
        assert!(Vec2::new(i.insert.x, i.insert.y).dist(centre) < 1.0 && (p.width_mm - 900.0).abs() < 0.1 && p.kind == OpeningKind::Door);
        assert_eq!(level_of(e).as_deref(), Some("Bas"));

        let rooms: Vec<_> = d.model.iter().filter_map(|e| Some((level_of(e), space_of(e)?))).collect();
        assert_eq!((rooms.len(), rooms[0].0.as_deref(), rooms[0].1.name.as_str(), rooms[0].1.outline.len()), (1, Some("Bas"), "12 Séjour", 6));
        // The bent wall is drawn as its outline, and said; so is the column.
        assert!(d.read_notes.iter().any(|n| n.contains("not read as objects: 1 walls")), "{:?}", d.read_notes);
        assert!(d.read_notes.iter().any(|n| n.contains("1 columns and beams are only outlines")), "{:?}", d.read_notes);
        assert!(d.model.iter().any(|e| e.common.layer == "IFC-OUTLINES"));
    }
}

/// Files cut anywhere, that refer to themselves, or that hold nothing: an answer, quickly, never a crash.
#[test]
fn a_broken_file_is_refused_or_read_in_part() {
    let good = model(MM, 1.0);
    for cut in (0..good.len()).step_by(97) {
        let _ = cadcraft_io::read(&good.as_bytes()[..cut], "cut.ifc");
    }
    let refused = |text: &str| cadcraft_io::read(text.as_bytes(), "bad.ifc").is_err();
    assert!(refused("ISO-10303-21;DATA;#1=IFCPROJECT('p',$,'P',$,$,$,$,$,$);ENDSEC;"));
    assert!(refused("ISO-10303-21;DATA;#1=IFCWALL((((((((((((((((((((((((((((((("));
    // Each shape holds the next one eight times over, in a circle: 8^40 ways to go through them.
    let turns: String = (1..=9)
        .map(|n| {
            let next = 100 + n % 9 + 1;
            format!("#{}=IFCCLOSEDSHELL(({}));", 100 + n, vec![format!("#{next}"); 8].join(","))
        })
        .collect();
    assert!(refused(&format!(
        "ISO-10303-21;DATA;#1=IFCPROJECT('p',$,'P',$,$,$,$,$,$);{turns}#2=IFCSHAPEREPRESENTATION($,'Body',$,(#101));#3=IFCPRODUCTDEFINITIONSHAPE($,$,(#2));#4=IFCWALL('w',$,$,$,$,$,#3,$);"
    )));
}

/// A wall that goes round a building, one shape with a hole in it, is a closed wall, not one as thick as the building.
#[test]
fn a_wall_that_goes_round_is_a_closed_wall() {
    let points = |n: usize, p: [(f64, f64); 4]| -> String {
        let all: String = p.iter().enumerate().map(|(k, p)| format!("#{}=IFCCARTESIANPOINT(({:?},{:?}));", n + k, p.0, p.1)).collect();
        format!("{all}#{}=IFCPOLYLINE((#{},#{},#{},#{},#{n}));", n + 5, n, n + 1, n + 2, n + 3)
    };
    let text = format!(
        "ISO-10303-21;DATA;#1=IFCPROJECT('p',$,'P',$,$,$,$,$,#2);#2=IFCUNITASSIGNMENT((#3));{MM}{}{}\
         #30=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#15,(#25));#31=IFCDIRECTION((0.,0.,1.));#32=IFCEXTRUDEDAREASOLID(#30,$,#31,3000.);\
         #33=IFCSHAPEREPRESENTATION($,'Body',$,(#32));#34=IFCPRODUCTDEFINITIONSHAPE($,$,(#33));#35=IFCWALL('w',$,$,$,$,$,#34,$);ENDSEC;",
        points(10, [(0.0, 0.0), (24000.0, 0.0), (24000.0, 12000.0), (0.0, 12000.0)]),
        // The inside starts at another corner and turns the other way.
        points(20, [(23600.0, 11600.0), (23600.0, 400.0), (400.0, 400.0), (400.0, 11600.0)]),
    );
    let d = read(&text);
    let w = d.model.iter().find_map(|e| wall_of(e)).expect("a wall");
    assert!(w.closed && w.path.len() == 4 && (w.style.thickness() - 400.0).abs() < 1.0, "{:?} {}", w.path, w.style.thickness());
}
