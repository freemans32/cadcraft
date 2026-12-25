use cadcraft_geom::Vec2;
use cadcraft_hvac::RoomUse;

use super::*;
use crate::{Common, Drawing, OpeningKind, OpeningParams, Space, WallJustification, WallParams, WallUnits, standard_wall_styles};

fn room(d: &mut Drawing, name: &str, x0: f64, heated: bool) {
    let p = SpaceParams {
        name: name.into(),
        room: RoomUse::Office,
        occupants: 2,
        collective: true,
        flow_m3h: None,
        outline: vec![Vec2::new(x0, 0.0), Vec2::new(x0 + 4000.0, 0.0), Vec2::new(x0 + 4000.0, 4000.0), Vec2::new(x0, 4000.0)],
        void_height_mm: None,
        label_height_mm: 100.0,
        label_at: None,
        units: HvacUnits::default(),
        options: SpaceOptions { ceiling_height_m: Some(2.5), heated, ..Default::default() },
    };
    d.add_space(&Space::Model, Common::default(), p).unwrap();
}

/// Three offices of 4 × 4 m in a row, the last not heated, a window in the outer wall of the first.
fn row() -> Drawing {
    let mut d = Drawing::new_metric();
    room(&mut d, "A", 0.0, true);
    room(&mut d, "B", 4000.0, true);
    room(&mut d, "C", 8000.0, false);
    let wall = WallParams {
        style: standard_wall_styles().into_iter().find(|s| s.name.starts_with("Brick 200")).unwrap(),
        path: vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 4000.0)],
        closed: false,
        justification: WallJustification::Center,
        height: 2500.0,
        units: WallUnits::default(),
        joints: Default::default(),
        bulges: Vec::new(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let window = OpeningParams::new(OpeningKind::Window, WallUnits::default());
    d.add_opening(&Space::Model, Common::default(), &window, Vec2::new(0.0, 2000.0), std::f64::consts::FRAC_PI_2).unwrap();
    d
}

fn named<'a>(h: &'a HeatLoad, name: &str) -> &'a RoomLoad {
    h.rooms.iter().find(|r| r.name == name).unwrap()
}

#[test]
fn a_room_loses_through_its_outer_walls_and_windows_and_less_to_an_unheated_neighbour() {
    let d = row();
    let h = d.heat_load(&HeatLoadSettings::default()).unwrap();
    assert_eq!(h.rooms.len(), 2, "the unheated room has no load");
    assert_eq!(h.unheated, 1);
    let (a, b) = (named(&h, "A"), named(&h, "B"));
    // A is out on three sides with its window; B on two, between a heated room and an unheated one.
    assert!(a.windows_m2 > 0.0 && b.windows_m2 == 0.0, "{} {}", a.windows_m2, b.windows_m2);
    assert!(a.walls_m2 + a.windows_m2 > b.walls_m2 + b.windows_m2);
    assert!(b.unheated_m2 > 0.0 && a.unheated_m2 == 0.0);
    // The window loses more than the wall it replaces.
    assert!(a.windows_w / a.windows_m2 > a.walls_w / a.walls_m2);
    // A wall to the unheated room loses less than the same wall to the outside.
    assert!(b.unheated_w / b.unheated_m2 < b.walls_w / b.walls_m2);
    assert!(h.total_w > a.total_w && h.total_w > b.total_w);
}

#[test]
fn a_newer_building_a_milder_climate_and_heat_recovery_each_lower_the_load() {
    let d = row();
    let base = HeatLoadSettings { recovery: 0.0, infiltration_ach: 0.0, ..Default::default() };
    let total = |s: &HeatLoadSettings| d.heat_load(s).unwrap().total_w;
    let t0 = total(&base);
    assert!(total(&HeatLoadSettings { period: BuildPeriod::From2013, ..base.clone() }) < t0);
    assert!(total(&HeatLoadSettings { outdoor_c: -2.0, ..base.clone() }) < t0);
    assert!(total(&HeatLoadSettings { recovery: 0.7, ..base.clone() }) < t0);
    // A roof and a floor that lose add to it.
    assert!(total(&HeatLoadSettings { roof: HeatRoof::Flat, ground_floor: true, ..base.clone() }) > t0);
    // Values given by hand replace those of the tables.
    assert!(total(&HeatLoadSettings { wall_u: Some(0.1), window_u: Some(0.5), ..base.clone() }) < t0);
}

#[test]
fn the_express_method_follows_the_volume() {
    let mut d = Drawing::new_metric();
    room(&mut d, "A", 0.0, true);
    let s = HeatLoadSettings { method: HeatMethod::Express, ..Default::default() };
    let low = d.heat_load(&s).unwrap().total_w;
    let h = d.model.iter().find(|e| space_of(e).is_some()).unwrap().handle;
    let mut p = d.space_outline(h).unwrap().0;
    p.options.ceiling_height_m = Some(5.0);
    d.regenerate_space(h, &p).unwrap();
    let high = d.heat_load(&s).unwrap().total_w;
    assert!((high / low - 2.0).abs() < 1e-9, "{low} {high}");
}

#[test]
fn a_cadcraft_wall_takes_the_u_of_its_layers_and_insulation_lowers_it() {
    let styles = standard_wall_styles();
    let u = |name: &str| wall_style_u(styles.iter().find(|s| s.name == name).unwrap());
    let lined = u("Brick 200 + mineral wool 120 + plasterboard").unwrap();
    // A brick wall lined with 120 mm of mineral wool: about 0.25 W/(m².K), far below an uninsulated one.
    assert!(lined > 0.2 && lined < 0.3, "{lined}");
    // Room A's outer wall at x = 0 is a CADCraft wall: its U is its style's, not the table's (2.5 before 1975) when its layers are known.
    let d = row();
    let h = d.heat_load(&HeatLoadSettings::default()).unwrap();
    let a = named(&h, "A");
    let style = crate::wall_of(d.model.iter().find(|e| crate::wall_of(e).is_some()).unwrap()).unwrap().style;
    match wall_style_u(&style) {
        Some(_) => assert!(a.walls_from_styles_m2 > 0.0 && a.walls_w / a.walls_m2 < 2.5 * a.delta_t),
        None => assert_eq!(a.walls_from_styles_m2, 0.0),
    }
}

#[test]
fn the_detailed_method_works_out_uw_and_its_bridges_follow_where_the_insulation_is() {
    // The Uw worked out from glass and frame lands near the table's for the same window.
    let worked = uw_worked_out(Glazing::DoubleArgon, Frame::Pvc).unwrap();
    assert!((worked - 1.4).abs() < 0.3, "{worked}");
    assert!(uw_worked_out(Glazing::Single, Frame::Metal) > uw_worked_out(Glazing::TripleArgon, Frame::Pvc));
    // B, between two rooms, has partitions meeting its outer walls: lining inside, its floors and partitions cut the insulation;
    // outside, they no longer do.
    let d = row();
    let detailed = |insulation| HeatLoadSettings { method: HeatMethod::Detailed, insulation, ..Default::default() };
    let inside = d.heat_load(&detailed(Insulation::Inside)).unwrap();
    let outside = d.heat_load(&detailed(Insulation::Outside)).unwrap();
    let (bi, bo) = (named(&inside, "B"), named(&outside, "B"));
    assert!(bi.bridges_w > bo.bridges_w && bo.bridges_w > 0.0, "{} {}", bi.bridges_w, bo.bridges_w);
    assert!(inside.coefficients.window.source == ValueSource::Estimate);
}

#[test]
fn emitters_on_cooler_water_must_be_larger_and_a_floor_has_a_ceiling() {
    let warm = Emitters { kind: EmitterKind::Radiators, flow_c: 70.0, return_c: 60.0 };
    let cool = Emitters { flow_c: 45.0, return_c: 40.0, ..warm };
    let (w, c) = (emitter_need(&warm, 1000.0, 20.0, 20.0), emitter_need(&cool, 1000.0, 20.0, 20.0));
    assert!(c.radiators_dt50_w.unwrap() > w.radiators_dt50_w.unwrap() && w.radiators_dt50_w.unwrap() > 1000.0);
    assert!(!emitter_need(&Emitters { flow_c: 18.0, return_c: 16.0, ..warm }, 1000.0, 20.0, 20.0).enough);
    let floor = Emitters { kind: EmitterKind::Underfloor, ..cool };
    let easy = emitter_need(&floor, 800.0, 20.0, 20.0);
    assert!(easy.enough && easy.floor_surface_c.unwrap() < FLOOR_SURFACE_MAX_C);
    assert!(!emitter_need(&floor, 4000.0, 20.0, 20.0).enough, "200 W/m² is more than a floor gives");
}

#[test]
fn a_dwelling_adds_its_rooms_up() {
    let mut d = row();
    for e in d.model.iter().map(|e| e.handle).collect::<Vec<_>>() {
        if let Some((mut p, _)) = d.space_outline(e) {
            p.options.dwelling = "A12".into();
            p.options.cooled = true;
            d.regenerate_space(e, &p).unwrap();
        }
    }
    let h = d.heat_load(&HeatLoadSettings::default()).unwrap();
    let a12 = h.dwellings.iter().find(|x| x.name == "A12").unwrap();
    assert!((a12.total_w - h.total_w).abs() < 1e-6 && a12.rooms == h.rooms.len());
    let c = d.cool_load(&HeatLoadSettings::default()).unwrap();
    let cool = c.dwellings.iter().find(|x| x.name == "A12").unwrap();
    assert!(cool.peak_w > 0.0 && cool.peak_w <= c.sum_of_peaks_w + 1e-6);
}

/// The ground keeps a slab from the cold: the same floor loses less on it than over an open space, and a large one less for each m².
#[test]
fn a_slab_on_the_ground_loses_less_than_one_over_the_outside() {
    let d = row();
    let load = |over| d.heat_load(&HeatLoadSettings { ground_floor: true, floor_over: over, ..Default::default() }).unwrap();
    let (out, crawl, ground) = (load(FloorOver::Outside), load(FloorOver::CrawlSpace), load(FloorOver::Ground));
    assert!(named(&ground, "A").floor_w < named(&out, "A").floor_w && named(&crawl, "A").floor_w < named(&out, "A").floor_w);
    assert_eq!(named(&ground, "A").floor_m2, named(&out, "A").floor_m2);
    assert!(out.floor_ue.is_none() && ground.floor_ue.is_some());
}

/// A bathroom warmer than the room beside it loses through the wall between them; the other gains nothing for it.
#[test]
fn a_warmer_room_loses_to_the_cooler_one_beside_it() {
    let mut d = row();
    let s = HeatLoadSettings::default();
    let before = d.heat_load(&s).unwrap();
    assert!(before.rooms.iter().all(|r| r.cooler_w == 0.0), "the same temperature on both sides");
    let (h, mut p, _) = d.rooms_in_plan().into_iter().find(|r| r.1.name == "A").unwrap();
    p.options.winter_c = Some(p.winter_c() + 4.0);
    d.regenerate_space(h, &p).unwrap();
    let after = d.heat_load(&s).unwrap();
    assert!(named(&after, "A").cooler_w > 0.0);
    assert_eq!(named(&after, "B"), named(&before, "B"));
    // What it gives its neighbour stays in the building.
    assert!(after.building_w() < after.total_w && before.building_w() == before.total_w);
}

/// A partition whose layers are known, or the U given for the inner walls, counts towards the unheated room, not the U of the outer walls.
#[test]
fn a_wall_to_an_unheated_room_loses_as_it_is_made() {
    let mut d = row();
    let s = HeatLoadSettings::default();
    let lost = |d: &Drawing, s: &HeatLoadSettings| named(&d.heat_load(s).unwrap(), "B").unheated_w;
    let unknown = lost(&d, &s);
    let insulated = lost(&d, &HeatLoadSettings { inner_u: Some(0.3), ..s.clone() });
    assert!(insulated < unknown);
    let mut wall = crate::wall_of(d.model.iter().find(|e| crate::wall_of(e).is_some()).unwrap()).unwrap();
    wall.path = vec![Vec2::new(8000.0, 0.0), Vec2::new(8000.0, 4000.0)];
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
    let known = lost(&d, &s);
    assert!(known < unknown, "an insulated wall is drawn there");
    assert_eq!(known, lost(&d, &HeatLoadSettings { inner_u: Some(5.0), ..s }), "its layers come first");
}

/// A U typed for the walls leaves those whose layers are known, unless it is said to be for all.
#[test]
fn a_wall_u_by_hand_is_for_the_known_walls_too_only_when_asked() {
    let d = row();
    let load = |u, all| named(&d.heat_load(&HeatLoadSettings { wall_u: u, wall_u_for_all: all, ..Default::default() }).unwrap(), "A").clone();
    let (some, every) = (load(Some(5.0), false), load(Some(5.0), true));
    assert!(some.walls_from_styles_m2 > 0.0 && every.walls_from_styles_m2 == 0.0);
    assert!(every.walls_w > some.walls_w);
    assert_eq!(load(None, true), load(None, false), "nothing typed: nothing to impose");
}
