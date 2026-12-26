use cadcraft_geom::Vec2;
use cadcraft_hvac::RoomUse;

use super::*;
use crate::{Common, Drawing, EntityKind, RawTag, Space};

fn office(outline: &[(f64, f64)], occupants: u32) -> SpaceParams {
    SpaceParams {
        name: "Bureau 1".into(),
        room: RoomUse::Office,
        occupants,
        collective: true,
        flow_m3h: None,
        void_height_mm: None,
        outline: outline.iter().map(|&(x, y)| Vec2::new(x, y)).collect(),
        label_height_mm: 200.0,
        label_at: None,
        options: Default::default(),
        units: HvacUnits::default(),
    }
}

const SIX_BY_FIVE: &[(f64, f64)] = &[(0.0, 0.0), (6000.0, 0.0), (6000.0, 5000.0), (0.0, 5000.0)];

fn texts(pieces: &[HvacPiece]) -> Vec<String> {
    pieces
        .iter()
        .filter_map(|p| match &p.kind {
            EntityKind::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_space_knows_its_area_and_the_fresh_air_it_needs() {
    let s = office(SIX_BY_FIVE, 4);
    assert!((s.area_m2() - 30.0).abs() < 1e-9);
    assert_eq!(s.flow().ok(), Some(100.0));
    let set = SpaceParams { flow_m3h: Some(180.0), ..s.clone() };
    assert_eq!(set.flow().ok(), Some(180.0));
    assert_eq!(texts(&s.generate().unwrap()), ["Bureau 1", "30.0 m²", "100 m³/h"]);
    // In metres, the same room is 6 × 5 units.
    let m = SpaceParams {
        units: HvacUnits { mm_per_unit: 1000.0 },
        outline: SIX_BY_FIVE.iter().map(|&(x, y)| Vec2::new(x / 1000.0, y / 1000.0)).collect(),
        ..s
    };
    assert!((m.area_m2() - 30.0).abs() < 1e-9);
}

#[test]
fn a_space_label_stays_inside_an_l_shaped_room() {
    let l = office(&[(0.0, 0.0), (10.0, 0.0), (10.0, 1.0), (1.0, 1.0), (1.0, 10.0), (0.0, 10.0)], 1);
    assert!(cadcraft_geom::point_in_polygon(&l.outline, l.label_point()));
}

#[test]
fn bad_spaces_are_refused() {
    let ok = office(SIX_BY_FIVE, 4);
    assert!(ok.validate().is_ok());
    let bad = |s: SpaceParams| s.validate().is_err();
    assert!(bad(SpaceParams { name: " ".into(), ..ok.clone() }));
    assert!(bad(SpaceParams { occupants: MAX_OCCUPANTS + 1, ..ok.clone() }));
    assert!(bad(SpaceParams { flow_m3h: Some(f64::NAN), ..ok.clone() }));
    assert!(bad(SpaceParams { flow_m3h: Some(0.0), ..ok.clone() }));
    assert!(bad(office(&[(0.0, 0.0), (1.0, 0.0)], 1)));
    assert!(bad(office(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)], 1)), "no area");
    assert!(bad(office(&[(0.0, 0.0), (f64::INFINITY, 0.0), (1.0, 1.0)], 1)));
    assert!(bad(SpaceParams { label_height_mm: 0.0, ..ok.clone() }));
    assert!(bad(SpaceParams { units: HvacUnits { mm_per_unit: -1.0 }, ..ok }));
}

#[test]
fn a_space_is_a_block_reference_carrying_its_data() {
    let mut d = Drawing::new_metric();
    let mut s = office(SIX_BY_FIVE, 4);
    for v in &mut s.outline {
        *v += Vec2::new(1000.0, 2000.0);
    }
    let h = d.add_space(&Space::Model, Common::default(), s).unwrap();
    let e = d.entity(h).unwrap();
    assert_eq!(e.common.layer, SPACE_LAYER);
    let back = space_of(e).unwrap();
    assert_eq!(back.outline.first().copied(), Some(Vec2::ZERO), "outline kept in the block's coordinates");
    let (_, world) = d.space_outline(h).unwrap();
    assert_eq!(world.get(2).copied(), Some(Vec2::new(7000.0, 7000.0)));
    let EntityKind::Insert(i) = &e.kind else { panic!("not a block reference") };
    assert_eq!(d.block(&i.block).unwrap().entities.len(), 4, "outline and three labels");
}

#[test]
fn xdata_survives_backslashes_and_long_names_and_keeps_other_apps() {
    let mut s = office(SIX_BY_FIVE, 4);
    s.name = "Salle \\U+0041 é".into();
    let tags = s.to_xdata().unwrap();
    assert!(tags.iter().all(|t| t.value.len() < 255));
    assert!(!tags.iter().any(|t| t.value.contains("\\U+")));
    assert_eq!(SpaceParams::from_xdata(&tags), Some(s.clone()));
    let other = vec![RawTag { code: 1001, value: "OTHER".into() }, RawTag { code: 1000, value: "keep".into() }];
    let merged = xdata::replace(SPACE_APP, &other, tags);
    assert_eq!(merged.get(1).map(|t| t.value.as_str()), Some("keep"));
    assert_eq!(SpaceParams::from_xdata(&merged), Some(s));
    // Wrong format, junk JSON, or too much data: no space.
    assert_eq!(SpaceParams::from_xdata(&[RawTag { code: 1001, value: SPACE_APP.into() }, RawTag { code: 1000, value: "SPACE9".into() }]), None);
    let junk =
        [RawTag { code: 1001, value: SPACE_APP.into() }, RawTag { code: 1000, value: "SPACE1".into() }, RawTag { code: 1000, value: "{".into() }];
    assert_eq!(SpaceParams::from_xdata(&junk), None);
    let huge: Vec<RawTag> = [RawTag { code: 1001, value: SPACE_APP.into() }, RawTag { code: 1000, value: "SPACE1".into() }]
        .into_iter()
        .chain(std::iter::repeat_n(RawTag { code: 1000, value: "x".repeat(240) }, 100))
        .collect();
    assert_eq!(SpaceParams::from_xdata(&huge), None);
}

#[test]
fn standard_models_are_valid_and_the_smallest_fitting_one_is_chosen() {
    let models = standard_air_terminal_models();
    assert!(models.iter().all(|m| m.validate().is_ok()));
    let pick = |k, f| smallest_model_for(&models, k, f).map(|m| m.name);
    let neck = |f| smallest_model_for(&models, TerminalKind::SquareCeiling, f).filter(|m| m.max_flow_m3h >= f).map(|m| m.neck_mm).unwrap();
    assert!(neck(150.0) < neck(151.0), "a small flow takes the smaller connection");
    assert_eq!(pick(TerminalKind::SquareCeiling, 250.0).as_deref(), Some("SQ600-160"));
    assert_eq!(pick(TerminalKind::SquareCeiling, 251.0).as_deref(), Some("SQ600-200"));
    assert_eq!(pick(TerminalKind::Round, 120.0).as_deref(), Some("RD160"));
    assert_eq!(pick(TerminalKind::Extract, 75.0).as_deref(), Some("EX125"));
    assert_eq!(pick(TerminalKind::SquareCeiling, 951.0), None);
}

fn terminal(name: &str, flow: f64) -> TerminalParams {
    let model = standard_air_terminal_models().into_iter().find(|m| m.name == name).unwrap();
    TerminalParams { model, flow_m3h: flow, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: None, units: HvacUnits::default() }
}

#[test]
fn every_kind_of_terminal_is_drawn_to_scale_with_its_label() {
    for name in ["SQ600-160", "RD200", "RG300x150", "LN1000-2", "EX125"] {
        let t = terminal(name, 50.0);
        let pieces = t.generate().unwrap();
        assert_eq!(texts(&pieces), [format!("{name} 50 m³/h")]);
        assert!(
            pieces.iter().all(|p| p.layer == by_block(AIR_TERMINAL_LAYER) || p.layer == AIR_SUPPLY_LAYER),
            "{name}: the face, and supply arrows on their own layer"
        );
    }
    // The square diffuser: 600 mm face, Ø160 neck, four lines to the corners.
    let pieces = terminal("SQ600-160", 200.0).generate().unwrap();
    let EntityKind::LwPolyline(face) = &pieces[0].kind else { panic!("face") };
    assert_eq!(face.vertices.get(2).map(|v| v.p), Some(Vec2::new(300.0, 300.0)));
    let EntityKind::Circle(neck) = &pieces[1].kind else { panic!("neck") };
    assert_eq!(neck.radius, 80.0);
    let corners = pieces.iter().filter(|p| matches!(&p.kind, EntityKind::Line(l) if l.b.x.abs() == 300.0 && l.b.y.abs() == 300.0));
    assert_eq!(corners.count(), 4);
}

#[test]
fn bad_terminals_are_refused() {
    let ok = terminal("RD160", 100.0);
    let bad = |t: TerminalParams| t.validate().is_err();
    assert!(bad(TerminalParams { flow_m3h: 0.0, ..ok.clone() }));
    assert!(bad(TerminalParams { flow_m3h: f64::NAN, ..ok.clone() }));
    let mut m = ok.clone();
    m.model.neck_mm = -1.0;
    assert!(bad(m));
    let mut m = ok.clone();
    m.model.max_flow_m3h = f64::INFINITY;
    assert!(bad(m));
    let mut lin = terminal("LN1000-2", 100.0);
    lin.model.slots = 0;
    assert!(bad(lin));
    let mut d = Drawing::new_metric();
    assert!(d.add_air_terminal(&Space::Model, Common::default(), &ok, Vec2::new(f64::NAN, 0.0), 0.0).is_err());
    assert!(d.model.iter().next().is_none());
}

#[test]
fn a_terminal_is_placed_turned_and_read_back() {
    let mut d = Drawing::new_metric();
    let t = terminal("RG300x150", 150.0);
    let h = d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(10.0, 20.0), 1.0).unwrap();
    let e = d.entity(h).unwrap();
    assert_eq!(e.common.layer, AIR_TERMINAL_LAYER);
    assert_eq!(air_terminal_of(e), Some(t));
    let EntityKind::Insert(i) = &e.kind else { panic!("not a block reference") };
    assert_eq!((i.insert.x, i.insert.y, i.rotation), (10.0, 20.0, 1.0));
}

#[test]
fn a_drawing_model_replaces_the_standard_one_of_its_name() {
    let mut d = Drawing::new_metric();
    let mut m = standard_air_terminal_models().into_iter().next().unwrap();
    m.max_flow_m3h = 300.0;
    let name = m.name.clone();
    d.air_terminal_models.push(m);
    let all = d.available_air_terminal_models();
    for pair in all.windows(2).filter(|p| p[0].kind == p[1].kind) {
        assert!(pair[0].neck_mm <= pair[1].neck_mm, "{} before {}", pair[0].name, pair[1].name);
    }
    assert_eq!(all.iter().filter(|x| x.name == name).count(), 1);
    assert_eq!(all.iter().find(|x| x.name == name).map(|x| x.max_flow_m3h), Some(300.0));
}

#[test]
fn terminals_spread_evenly_inside_a_room() {
    let rect: Vec<Vec2> = SIX_BY_FIVE.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    let g = distribute_in_polygon(&rect, Distribution::Grid { rows: 2, cols: 3 }).unwrap();
    assert_eq!(g.first().copied(), Some(Vec2::new(1000.0, 1250.0)));
    assert_eq!(g.len(), 6);
    for n in [1, 2, 4, 5, 6, 9] {
        let pts = distribute_in_polygon(&rect, Distribution::Count(n)).unwrap();
        assert_eq!(pts.len(), n);
        assert!(pts.iter().all(|p| cadcraft_geom::point_in_polygon(&rect, *p)));
    }
    let l: Vec<Vec2> = [(0.0, 0.0), (10.0, 0.0), (10.0, 1.0), (1.0, 1.0), (1.0, 10.0), (0.0, 10.0)].iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    let pts = distribute_in_polygon(&l, Distribution::Count(4)).unwrap();
    assert_eq!(pts.len(), 4);
    assert!(pts.iter().all(|p| cadcraft_geom::point_in_polygon(&l, *p)));
    assert!(distribute_in_polygon(&rect, Distribution::Count(0)).is_err());
    assert!(distribute_in_polygon(&rect, Distribution::Count(MAX_DISTRIBUTED + 1)).is_err());
    assert!(distribute_in_polygon(&rect, Distribution::Grid { rows: 1000, cols: 1000 }).is_err());
    assert!(distribute_in_polygon(&[], Distribution::Count(1)).is_err());
}

#[test]
fn spaces_and_terminals_are_redrawn_in_place() {
    let mut d = Drawing::new_metric();
    let h = d.add_space(&Space::Model, Common::default(), office(SIX_BY_FIVE, 4)).unwrap();
    let old_block = match &d.entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.block.clone(),
        _ => panic!("not a block reference"),
    };
    let mut p = space_of(d.entity(h).unwrap()).unwrap();
    p.name = "Salle de sport".into();
    p.flow_m3h = Some(1200.0);
    d.regenerate_space(h, &p).unwrap();
    let e = d.entity(h).unwrap();
    assert_eq!(space_of(e).map(|s| s.flow().ok()), Some(Some(1200.0)));
    let EntityKind::Insert(i) = &e.kind else { panic!("not a block reference") };
    let labels = d.block(&i.block).unwrap().entities.iter().filter_map(|e| match &e.kind {
        EntityKind::Text(t) => Some(t.value.clone()),
        _ => None,
    });
    assert_eq!(labels.collect::<Vec<_>>(), ["Salle de sport", "30.0 m²", "1200 m³/h"]);
    assert!(d.block(&old_block).is_none(), "the old block is gone");

    let t = terminal("RD160", 100.0);
    let th = d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::new(1.0, 1.0), 0.0).unwrap();
    let mut t2 = t.clone();
    t2.flow_m3h = 180.0;
    d.regenerate_air_terminal(th, &t2).unwrap();
    assert_eq!(air_terminal_of(d.entity(th).unwrap()), Some(t2));
    // A scaled reference is refused.
    d.modify_entity(th, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.scale.x = 2.0;
        }
    })
    .unwrap();
    assert!(d.regenerate_air_terminal(th, &t).is_err());
}

fn arrow_lines(t: &TerminalParams, layer: &str) -> Vec<(cadcraft_geom::Vec2, cadcraft_geom::Vec2)> {
    t.generate()
        .unwrap()
        .into_iter()
        .filter(|p| p.layer == layer)
        .filter_map(|p| if let EntityKind::Line(l) = p.kind { Some((l.a.xy(), l.b.xy())) } else { None })
        .collect()
}

#[test]
fn supply_arrows_leave_the_face_and_extract_arrows_come_back_to_it() {
    // Four sides, three lines each (the shaft and the two sides of the head).
    let supply = terminal("SQ600-160", 200.0);
    let out = arrow_lines(&supply, AIR_SUPPLY_LAYER);
    assert_eq!(out.len(), 12);
    // The shaft on the right side runs from outside the face (x = 300) to farther out.
    let (a, b) = out.iter().find(|(a, b)| a.y == 0.0 && b.y == 0.0 && a.x > 300.0).copied().expect("the right arrow");
    assert!(b.x > a.x && a.x > 300.0, "{a:?} {b:?}");
    // The head of a supply arrow is at the far end: its two lines meet at the tip.
    assert!(out.iter().any(|(tip, _)| (tip.x - b.x).abs() < 1e-9 && tip.y == 0.0 && tip != &a));

    let mut extract = terminal("SQ600-160", 200.0);
    extract.air = AirDirection::Extract;
    assert!(arrow_lines(&extract, AIR_SUPPLY_LAYER).is_empty(), "extract arrows are not on the supply layer");
    let inn = arrow_lines(&extract, AIR_EXTRACT_LAYER);
    assert_eq!(inn.len(), 12);
    // Its head is at the end nearest the face (the shaft's start): the head lines start there.
    let (a, _) = inn.iter().find(|(a, b)| a.y == 0.0 && b.y == 0.0 && a.x > 300.0).copied().expect("the right arrow");
    assert!(inn.iter().filter(|(p, _)| (p.x - a.x).abs() < 1e-9 && p.y == 0.0).count() >= 3, "the head is at the face end");

    // A grille has one arrow, on its own side.
    assert_eq!(arrow_lines(&terminal("RG300x150", 100.0), AIR_SUPPLY_LAYER).len(), 3);
}

#[test]
fn the_arrow_and_duct_layers_get_their_colours() {
    let mut d = Drawing::new_metric();
    let t = terminal("RD200", 80.0);
    d.add_air_terminal(&Space::Model, Common::default(), &t, Vec2::ZERO, 0.0).unwrap();
    let mut e = terminal("RD200", 80.0);
    e.air = AirDirection::Extract;
    d.add_air_terminal(&Space::Model, Common::default(), &e, Vec2::new(1000.0, 0.0), 0.0).unwrap();
    let color = |n: &str| d.layer(n).map(|l| l.color);
    use cadcraft_color::{Color, Rgb};
    assert_eq!(color(AIR_SUPPLY_LAYER), Some(Color::True(Rgb(0x1e, 0x90, 0xff))));
    assert_eq!(color(AIR_EXTRACT_LAYER), Some(Color::True(Rgb(0xff, 0x4d, 0xb8))));
}

/// The larger models carry what none did; a flow that had a model keeps it.
#[test]
fn the_larger_models_change_no_choice_already_made() {
    let all = standard_air_terminal_models();
    let added = ["SQ600-250", "SQ600-315", "RD315", "RG600x300", "LN1500-2", "LN1500-3"];
    // Those only chosen by hand came later still.
    let before: Vec<_> = all.iter().filter(|m| !added.contains(&m.name.as_str()) && !super::library::by_hand(&m.name)).cloned().collect();
    assert_eq!(all.len(), before.len() + added.len() + all.iter().filter(|m| super::library::by_hand(&m.name)).count());
    let mut gained = 0;
    for kind in TerminalKind::ALL {
        for flow in (10..1500).step_by(10).map(f64::from) {
            let (old, new) = (smallest_model_for(&before, kind, flow), smallest_model_for(&all, kind, flow));
            assert!(old.is_none() || old == new, "{kind:?} {flow}");
            gained += usize::from(old.is_none() && new.is_some());
        }
    }
    assert!(gained > 0);
    // At the speed of the others of their kind in the connection.
    for m in &all {
        let speed = |m: &TerminalModel| m.max_flow_m3h / m.neck_mm.powi(2);
        let near = before.iter().filter(|o| o.kind == m.kind).map(speed).fold(0.0, f64::max);
        assert!(speed(m) <= 1.05 * near, "{}", m.name);
    }
}
