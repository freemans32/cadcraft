use cadcraft_geom::Vec2;

use super::*;
use crate::{Common, Drawing, EntityKind, Space};

fn square(side: f64) -> Vec<Vec2> {
    vec![Vec2::new(1000.0, 2000.0), Vec2::new(1000.0 + side, 2000.0), Vec2::new(1000.0 + side, 2000.0 + side), Vec2::new(1000.0, 2000.0 + side)]
}

#[test]
fn a_slab_is_drawn_hatched_with_its_thickness_and_top_elevation_and_keeps_its_data() {
    let mut d = Drawing::new_metric();
    let mut p = SlabParams::new("Dalle RDC", SlabKind::Floor, square(5000.0), HvacUnits { mm_per_unit: 1.0 });
    p.elevation_mm = 3000.0;
    assert_eq!((p.area_m2(), p.volume_m3()), (25.0, 5.0));
    assert_eq!(p.label_text(), "Dalle RDC 200 mm +3.00 m");
    let h = d.add_slab(&Space::Model, Common::default(), p.clone()).unwrap();
    assert_eq!(d.entity(h).unwrap().common.layer, SLAB_FLOOR_LAYER);
    let back = slab_of(d.entity(h).unwrap()).unwrap();
    assert_eq!((back.thickness_mm, back.elevation_mm, back.outline.len()), (200.0, 3000.0, 4));
    // Turned into a roof: the layer follows the kind.
    d.regenerate_slab(h, &SlabParams { kind: SlabKind::Roof, thickness_mm: 250.0, ..back }).unwrap();
    assert_eq!(d.entity(h).unwrap().common.layer, SLAB_ROOF_LAYER);
    assert_eq!(slab_of(d.entity(h).unwrap()).unwrap().thickness_mm, 250.0);
}

#[test]
fn a_slab_that_cannot_be_drawn_is_refused() {
    let u = HvacUnits { mm_per_unit: 1.0 };
    let ok = SlabParams::new("S", SlabKind::Floor, square(1000.0), u);
    for bad in [
        SlabParams { thickness_mm: 0.0, ..ok.clone() },
        SlabParams { thickness_mm: f64::NAN, ..ok.clone() },
        SlabParams { outline: vec![Vec2::ZERO, Vec2::new(1.0, 0.0)], ..ok.clone() },
        SlabParams { outline: vec![Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)], ..ok.clone() },
        SlabParams { name: String::new(), ..ok.clone() },
    ] {
        assert!(bad.validate().is_err(), "{bad:?}");
    }
    assert_eq!((SlabKind::parse("plancher"), SlabKind::parse("Toiture"), SlabKind::parse("x")), (Some(SlabKind::Floor), Some(SlabKind::Roof), None));
}

fn hole(x: f64, y: f64, w: f64) -> Vec<Vec2> {
    vec![Vec2::new(x, y), Vec2::new(x + w, y), Vec2::new(x + w, y + w), Vec2::new(x, y + w)]
}

#[test]
fn a_slab_with_openings_has_its_net_area_and_volume_and_the_hatch_goes_round_them() {
    let u = HvacUnits { mm_per_unit: 1.0 };
    let mut p = SlabParams::new("S", SlabKind::Floor, square(5000.0), u);
    p.holes = vec![hole(2000.0, 3000.0, 1000.0), hole(4000.0, 3000.0, 500.0)];
    // 25 m² less 1 m² and 0.25 m²; 200 mm thick.
    assert!((p.area_m2() - 23.75).abs() < 1e-9 && (p.holes_area_m2() - 1.25).abs() < 1e-9 && (p.volume_m3() - 4.75).abs() < 1e-9);
    p.validate().unwrap();
    let pieces = p.generate().unwrap();
    let hatch = pieces.iter().find_map(|x| match &x.kind {
        EntityKind::Hatch(h) => Some(h.clone()),
        _ => None,
    });
    assert_eq!(
        hatch.map(|h| h.loops.iter().map(|l| l.outer).collect::<Vec<_>>()),
        Some(vec![true, false, false]),
        "the openings are islands of the hatch"
    );
    // Each opening is outlined and crossed: the slab's own outline, plus a polyline and two lines for each.
    assert_eq!(pieces.iter().filter(|x| matches!(x.kind, EntityKind::LwPolyline(_))).count(), 3);
    assert_eq!(pieces.iter().filter(|x| matches!(x.kind, EntityKind::Line(_))).count(), 4);
    // They are kept with the object and move with it when the slab is added with them in drawing coordinates.
    let mut d = Drawing::new_metric();
    let mut q = SlabParams::new("S", SlabKind::Floor, square(5000.0), u);
    q.holes = vec![hole(2000.0, 3000.0, 1000.0)];
    let h = d.add_slab(&Space::Model, Common::default(), q).unwrap();
    let back = slab_of(d.entity(h).unwrap()).unwrap();
    assert_eq!(back.holes, vec![hole(1000.0, 1000.0, 1000.0)], "in the block's coordinates, from the slab's first corner");
    assert_eq!(d.slab_holes_world(h), vec![hole(2000.0, 3000.0, 1000.0)]);
    // A third opening is added in the drawing's coordinates, and refused outside the slab.
    d.add_slab_hole(h, &hole(4000.0, 2500.0, 500.0)).unwrap();
    assert_eq!(slab_of(d.entity(h).unwrap()).unwrap().holes.len(), 2);
    assert!(d.add_slab_hole(h, &hole(5800.0, 2500.0, 500.0)).is_err());
    assert!(d.slab_contains(h, &hole(2000.0, 3000.0, 500.0)) && !d.slab_contains(h, &hole(0.0, 0.0, 500.0)));
}

#[test]
fn bad_openings_and_slopes_are_refused() {
    let u = HvacUnits { mm_per_unit: 1.0 };
    let ok = SlabParams::new("S", SlabKind::Floor, square(5000.0), u);
    let inside = hole(2000.0, 3000.0, 1000.0);
    for bad in [
        SlabParams { holes: vec![vec![Vec2::new(2000.0, 3000.0), Vec2::new(3000.0, 3000.0)]], ..ok.clone() },
        SlabParams { holes: vec![hole(9000.0, 3000.0, 1000.0)], ..ok.clone() },
        SlabParams { holes: vec![vec![Vec2::new(2000.0, 3000.0), Vec2::new(3000.0, 3000.0), Vec2::new(4000.0, 3000.0)]], ..ok.clone() },
        SlabParams { holes: vec![vec![Vec2::new(f64::NAN, 3000.0), Vec2::new(3000.0, 3000.0), Vec2::new(4000.0, 4000.0)]], ..ok.clone() },
        SlabParams { holes: vec![inside.clone(); MAX_SLAB_HOLES + 1], ..ok.clone() },
        SlabParams { slope_pct: -1.0, ..ok.clone() },
        SlabParams { slope_pct: f64::NAN, ..ok.clone() },
        SlabParams { slope_pct: 500.0, ..ok.clone() },
        SlabParams { slope_pct: 2.0, slope_direction_deg: f64::INFINITY, ..ok.clone() },
    ] {
        assert!(bad.validate().is_err() && bad.generate().is_err(), "{bad:?}");
    }
    // A slope is told in the label and drawn as an arrow; without one, neither.
    let flat = ok.generate().unwrap();
    let sloped = SlabParams { slope_pct: 2.0, slope_direction_deg: 90.0, ..ok.clone() };
    assert_eq!(sloped.label_text(), "S 200 mm +0.00 m 2.0 %");
    let drawn = sloped.generate().unwrap();
    assert_eq!(
        drawn.iter().filter(|x| matches!(x.kind, EntityKind::Line(_))).count(),
        flat.iter().filter(|x| matches!(x.kind, EntityKind::Line(_))).count() + 3
    );
}

#[test]
fn a_big_slab_has_a_coarser_pattern_so_the_hatch_stays_light() {
    let square = |side_mm: f64| SlabParams::new("S", SlabKind::Floor, square_outline(side_mm), HvacUnits::default());
    // A room: the pattern keeps its scale. A hall of 60 × 60 m: coarser, so no more than 400 repeats (the old default was AR-CONC, which hung the web build).
    assert_eq!(square(5000.0).pattern_scale(), 1.0);
    let big = square(60_000.0).pattern_scale();
    assert!(big > 3.0 && big.is_finite(), "{big}");
    // So does the face of a slab: a room's at its real size, a hall's larger.
    let scale = |side_mm: f64| hatch_of(&square(side_mm)).scale;
    assert!(scale(5000.0) == scale(8000.0) && scale(60_000.0) > scale(5000.0));
}

fn square_outline(side: f64) -> Vec<Vec2> {
    vec![Vec2::new(0.0, 0.0), Vec2::new(side, 0.0), Vec2::new(side, side), Vec2::new(0.0, side)]
}

fn hatch_of(p: &SlabParams) -> crate::Hatch {
    p.generate().unwrap().into_iter().find_map(|x| if let EntityKind::Hatch(h) = x.kind { Some(h) } else { None }).unwrap()
}

#[test]
fn a_slab_shows_the_face_of_its_top_layer_at_the_size_of_the_drawing() {
    let mut p = SlabParams::new("S", SlabKind::Floor, square_outline(5000.0), HvacUnits::default());
    let bare = hatch_of(&p);
    assert_eq!(p.top_face(), None);
    let styles = crate::standard_slab_styles();
    let heated = styles.iter().find(|s| s.name.starts_with("Heated")).unwrap();
    p.set_style(Some(heated.clone()));
    let tiled = hatch_of(&p);
    assert_ne!(tiled.pattern_lines, bare.pattern_lines);
    // The French name of the layer gives the same face.
    let mut french = p.clone();
    french.style.as_mut().unwrap().components[0].name = "Carrelage".into();
    assert_eq!(hatch_of(&french).pattern_lines, tiled.pattern_lines);
    assert!(p.top_face().is_some() && french.top_face() == p.top_face());
    // Every covering on offer takes the place of the one there, has its own U, and shows a face.
    let layers = heated.components.len();
    for covering in crate::floor_coverings() {
        let mut st = heated.clone();
        crate::set_floor_covering(&mut st, covering.clone());
        // Put there twice, it is still one layer.
        crate::set_floor_covering(&mut st, covering.clone());
        assert_eq!((st.components.len(), &st.components[0].name), (layers, &covering.name));
        assert!(crate::slab_style_u(&st, SlabKind::Floor, false).is_some());
        let mut q = p.clone();
        q.set_style(Some(st));
        assert!(q.top_face().is_some(), "{}", covering.name);
    }
    // On bare concrete it is a layer more.
    let mut bare_style = styles[0].clone();
    let before = bare_style.components.len();
    crate::set_floor_covering(&mut bare_style, crate::floor_coverings().remove(0));
    assert_eq!(bare_style.components.len(), before + 1);
    // A drawing in metres has the same tiles, a thousand times smaller.
    let mut metres = p.clone();
    metres.units = HvacUnits { mm_per_unit: 1000.0 };
    metres.outline = square_outline(5.0);
    assert!((hatch_of(&metres).scale * 1000.0 - tiled.scale).abs() < 1e-9);
    // The tiles follow a turned slab.
    let mut turned = p.clone();
    turned.outline = square_outline(5000.0).iter().map(|v| v.rotate(0.3)).collect();
    turned.outline[1] = turned.outline[1] * 1.5;
    turned.outline[2] = turned.outline[2] + turned.outline[1] / 3.0;
    assert!((hatch_of(&turned).angle - 0.3).abs() < 1e-9);
    // A pattern of the library stays what it is, and a slab drawn before keeps its lines until it has a style.
    p.pattern = "ANSI31".into();
    assert!(hatch_of(&p).pattern_lines.is_empty());
    p.style = None;
    p.set_style(Some(heated.clone()));
    assert_eq!(hatch_of(&p).pattern_lines, tiled.pattern_lines);
}

#[test]
fn every_panel_that_covers_some_of_the_ceiling_is_counted_and_none_in_an_opening() {
    let units = HvacUnits { mm_per_unit: 1.0 };
    let at = |p: &[(f64, f64)]| p.iter().map(|p| Vec2::new(p.0, p.1)).collect::<Vec<_>>();
    let layout = PanelLayout { width_mm: 1150.0, ..PanelLayout::default() };
    let count = |outline: &[(f64, f64)], holes: &[Vec<Vec2>]| layout.lay(&at(outline), holes, units).map(|l| l.count);
    // A triangle whose tip is on the far edge of the second row.
    assert_eq!(count(&[(0.0, 0.0), (6000.0, 0.0), (1000.0, 2300.0)], &[]), Some(2));
    let room = [(0.0, 0.0), (6000.0, 0.0), (6000.0, 4600.0), (0.0, 4600.0)];
    let whole = count(&room, &[]).unwrap();
    let hole = at(&[(0.0, 1150.0), (6000.0, 1150.0), (6000.0, 2300.0), (0.0, 2300.0)]);
    assert_eq!(count(&room, &[hole]), Some(whole - 1));
    // Very long and a hair wide: refused, not laid.
    assert_eq!(count(&[(0.0, 0.0), (6.0e11, 0.0), (6.0e11, 0.001), (0.0, 0.001)], &[]), None);
}
