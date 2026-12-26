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
    let base = HeatLoadSettings { recovery: 0.0, infiltration_ach: 0.0, infiltration_by_period: false, ..Default::default() };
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

/// What the ground is said to spare compares one floor: the drawn slab with and without the ground under it.
#[test]
fn the_u_of_a_drawn_floor_before_the_ground_is_that_of_its_slab() {
    let mut d = row();
    let outline = vec![Vec2::new(-500.0, -500.0), Vec2::new(12_500.0, -500.0), Vec2::new(12_500.0, 4500.0), Vec2::new(-500.0, 4500.0)];
    let mut slab = crate::SlabParams::new("Dalle", crate::SlabKind::Floor, outline, HvacUnits::default());
    slab.style = crate::standard_slab_styles().into_iter().find(|s| crate::slab_style_u(s, crate::SlabKind::Floor, false).is_some_and(|u| u > 1.0));
    d.add_slab(&Space::Model, Common::default(), slab).unwrap();
    let h = d.heat_load(&HeatLoadSettings { ground_floor: true, floor_over: FloorOver::Ground, ..Default::default() }).unwrap();
    let (with_ground, _, without) = h.floor_ue.unwrap();
    assert!(without > with_ground, "{without} {with_ground}");
}

/// The insulant chosen, or the λ typed, is counted whatever the layer is called.
#[test]
fn the_u_of_a_partition_follows_the_insulant_chosen_not_the_name_of_its_layer() {
    let style = |core: &dyn Fn(&mut crate::WallComponent)| {
        let mut s = standard_wall_styles().into_iter().find(|s| s.name == "Partition 72/48").unwrap();
        for c in s.components.iter_mut().filter(|c| c.studs.is_some()) {
            c.name = "Studs 48".into();
            core(c);
        }
        crate::wall_style_u(&s).unwrap()
    };
    let named_only = style(&|_| {});
    let wool = style(&|c| c.insulant = Some(crate::Insulant::GlassWool));
    let empty = style(&|c| c.insulant = Some(crate::Insulant::AirGap));
    let typed = style(&|c| (c.insulant, c.lambda) = (Some(crate::Insulant::GlassWool), Some(0.02)));
    assert!(typed < wool && wool < empty && wool < named_only, "{typed} {wool} {empty} {named_only}");
}

/// The air leaking in follows the period of the building until a figure is typed; a drawing of before keeps its own.
#[test]
fn the_air_leaking_in_follows_the_period_until_it_is_typed() {
    let d = row();
    // With the fresh air added, so that the leaks show whatever the room's flow.
    let air = |s: HeatLoadSettings| named(&d.heat_load(&HeatLoadSettings { recovery: 0.8, air_added: true, ..s }).unwrap(), "A").air_w;
    let at = |period, by_period| air(HeatLoadSettings { period, infiltration_by_period: by_period, ..Default::default() });
    assert!(at(BuildPeriod::Before1975, true) > at(BuildPeriod::From2013, true));
    assert_eq!(at(BuildPeriod::Before1975, false), at(BuildPeriod::From2013, false));
    let before: HeatLoadSettings = serde_json::from_str("{\"infiltrationAch\":0.5}").unwrap();
    assert!(!before.infiltration_by_period);
}

/// A room heated by its own electric radiator is out of what the air units are asked for; the others are as before.
#[test]
fn a_room_with_its_own_electric_radiator_is_not_asked_of_the_air_units() {
    let mut d = row();
    let settings = HeatLoadSettings::default();
    let before = d.heat_load(&settings).unwrap();
    let mut p = crate::space_of(d.model.iter().find(|e| crate::space_of(e).is_some_and(|p| p.name == "A")).unwrap()).unwrap();
    let h = before.rooms.iter().find(|r| r.name == "A").unwrap().handle;
    p.options.emitter = Some(EmitterKind::Electric);
    d.regenerate_space(h, &p).unwrap();
    let after = d.heat_load(&settings).unwrap();
    let a = named(&after, "A");
    assert_eq!((a.total_w, a.emitter.electric_w), (named(&before, "A").total_w, Some(a.total_w)));
    assert!(after.units_w(None) < before.units_w(None));
    assert!((before.units_w(None) - after.units_w(None) - a.total_w).abs() < 1e-6);
    assert!(after.takes(a, EmitterKind::Electric) && !after.takes(a, EmitterKind::Radiators));
}

/// A bathroom warmer than the room beside it loses through the wall between them; the other gains nothing for it.
#[test]
fn a_warmer_room_loses_to_the_cooler_one_beside_it() {
    let mut d = row();
    let s = HeatLoadSettings::default();
    let before = d.heat_load(&s).unwrap();
    assert!(before.rooms.iter().all(|r| r.cooler_w == 0.0), "the same temperature on both sides");
    let (h, mut p, ..) = d.rooms_in_plan().into_iter().find(|r| r.1.name == "A").unwrap();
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

/// Walls drawn along `path`, of the style whose name starts with `style`.
fn walls(d: &mut Drawing, style: &str, path: &[(f64, f64)], closed: bool) {
    let wall = WallParams {
        style: standard_wall_styles().into_iter().find(|s| s.name.starts_with(style)).unwrap(),
        path: path.iter().map(|p| Vec2::new(p.0, p.1)).collect(),
        closed,
        justification: WallJustification::Center,
        height: 2500.0,
        units: WallUnits::default(),
        joints: Default::default(),
        bulges: Vec::new(),
        start_free: false,
        end_free: false,
    };
    d.add_wall(&Space::Model, Common::default(), wall).unwrap();
}

/// The table of what loses heat gives the losses of the rooms, neither more nor less, and says where each U comes from.
#[test]
fn the_parts_add_up_to_the_losses_and_say_where_their_u_comes_from() {
    let mut d = row();
    let roof = HeatLoadSettings { roof: HeatRoof::Flat, ground_floor: true, floor_over: FloorOver::Ground, ..Default::default() };
    let watts = |h: &HeatLoad| -> f64 { h.parts.iter().map(|p| p.watts).sum() };
    let lost = |h: &HeatLoad| -> f64 { h.rooms.iter().map(|r| r.walls_w + r.unheated_w + r.cooler_w + r.windows_w + r.doors_w + r.roof_w + r.floor_w).sum() };
    let source = |h: &HeatLoad, k: LossKind| h.parts.iter().filter(|p| p.kind == k).map(|p| p.source).collect::<Vec<_>>();
    let h = d.heat_load(&roof).unwrap();
    assert!((watts(&h) - lost(&h)).abs() < 1e-6 && watts(&h) > 0.0, "{} {}", watts(&h), lost(&h));
    let drawn = h.parts.iter().find(|p| p.kind == LossKind::OuterWall && p.source == LossSource::Layers).unwrap();
    assert!(drawn.style.as_ref().is_some_and(|s| s.name.starts_with("Brick 200")));
    assert!(source(&h, LossKind::OuterWall).contains(&LossSource::Period), "the sides without a wall drawn");
    // The roof has the value of the year until a slab is drawn over the rooms.
    assert_eq!(source(&h, LossKind::Roof), [LossSource::Period]);
    assert!(h.period_use().parts.contains(&LossKind::Roof) && h.roof_by_period_m2() > 0.0);
    let outline = vec![Vec2::new(-500.0, -500.0), Vec2::new(12_500.0, -500.0), Vec2::new(12_500.0, 4500.0), Vec2::new(-500.0, 4500.0)];
    let mut slab = crate::SlabParams::new("Toit", crate::SlabKind::Roof, outline, HvacUnits::default());
    slab.style = crate::standard_slab_styles().into_iter().find(|s| crate::slab_style_u(s, crate::SlabKind::Roof, false).is_some_and(|u| u < 1.0));
    d.add_slab(&Space::Model, Common::default(), slab).unwrap();
    let under = d.heat_load(&roof).unwrap();
    assert_eq!(source(&under, LossKind::Roof), [LossSource::Layers]);
    assert!(!under.period_use().parts.contains(&LossKind::Roof) && under.roof_by_period_m2() == 0.0);
    assert!((watts(&under) - lost(&under)).abs() < 1e-6 && under.total_w < h.total_w);
    // A U typed for every wall is said typed on all of them.
    let typed = d.heat_load(&HeatLoadSettings { wall_u: Some(1.0), wall_u_for_all: true, ..roof }).unwrap();
    assert!(source(&typed, LossKind::OuterWall).iter().all(|s| *s == LossSource::Typed));
    assert!(typed.rooms.iter().all(|r| !r.windows_w.is_sign_negative() && !r.doors_w.is_sign_negative()), "no -0");
}

/// A corridor nobody drew as a room is found; the open air around the building, or in the hollow of an L, is not one.
#[test]
fn a_closed_zone_without_a_room_is_found_and_goes_away_once_it_is_one() {
    let mut d = Drawing::new_metric();
    walls(&mut d, "Brick 200", &[(0.0, 0.0), (12_000.0, 0.0), (12_000.0, 4000.0), (0.0, 4000.0)], true);
    walls(&mut d, "Partition 72", &[(4000.0, 0.0), (4000.0, 4000.0)], false);
    walls(&mut d, "Partition 72", &[(8000.0, 0.0), (8000.0, 4000.0)], false);
    // The arm of an L: the outside is on two of its sides.
    walls(&mut d, "Brick 200", &[(12_000.0, 4000.0), (12_000.0, 9000.0), (9000.0, 9000.0), (9000.0, 4000.0)], false);
    room(&mut d, "A", 0.0, true);
    room(&mut d, "C", 8000.0, true);
    let s = HeatLoadSettings::default();
    let before = d.heat_load(&s).unwrap();
    let inside = |z: &BareZone, (x0, y0): (f64, f64), (x1, y1): (f64, f64)| z.at.x > x0 && z.at.x < x1 && z.at.y > y0 && z.at.y < y1;
    let corridor = |h: &HeatLoad| h.bare_zones.iter().copied().find(|z| inside(z, (4000.0, 0.0), (8000.0, 4000.0)));
    assert_eq!(before.bare_zones.len(), 2, "the corridor and the arm: {:?}", before.bare_zones);
    let zone = corridor(&before).unwrap();
    assert!(zone.area_m2 > 12.0 && zone.area_m2 < 16.5 && zone.walls_m2 > 0.0, "{zone:?}");
    room(&mut d, "B", 4000.0, true);
    let after = d.heat_load(&s).unwrap();
    assert!(corridor(&after).is_none());
    assert!(named(&after, "A").total_w < named(&before, "A").total_w, "its partition was taken for an outer wall");
    // Without a wall all round, nothing says that the zone is closed.
    assert!(row().heat_load(&s).unwrap().bare_zones.is_empty());
}

fn unit(d: &mut Drawing, name: &str, kind: &str, recovery: Option<f64>) {
    let p: crate::AhuParams =
        serde_json::from_value(serde_json::json!({ "name": name, "kind": kind, "widthMm": 1000.0, "depthMm": 600.0, "recovery": recovery })).unwrap();
    d.add_ahu(&Space::Model, Common::default(), &p, Vec2::new(0.0, 20_000.0), 0.0).unwrap();
}

/// The only double-flow unit gives its recovery; with two, one is chosen; a value typed, 0 too, comes before the unit that is there.
#[test]
fn the_recovery_is_that_of_the_unit_drawn_unless_it_is_typed() {
    let mut d = row();
    let s = HeatLoadSettings::default();
    unit(&mut d, "VMC", "vmcBox", None);
    unit(&mut d, "CTA1", "doubleFlow", None);
    assert_eq!(d.recovery_used(&s), (0.0, None), "never made up");
    let h = d.model.iter().find(|e| crate::ahu_of(e).is_some_and(|a| a.name == "CTA1")).unwrap().handle;
    let given = crate::AhuParams { recovery: Some(0.8), ..crate::ahu_of(d.entity(h).unwrap()).unwrap() };
    let without = d.heat_load(&s).unwrap();
    d.regenerate_ahu(h, &given).unwrap();
    let with = d.heat_load(&s).unwrap();
    assert_eq!((with.settings.recovery, with.recovery_from.as_deref()), (0.8, Some("CTA1")));
    assert!(with.total_w <= without.total_w);
    let typed = HeatLoadSettings { recovery_chosen: true, ..s.clone() };
    assert_eq!(d.recovery_used(&typed), (0.0, None), "0 typed is 0");
    assert_eq!(d.recovery_used(&HeatLoadSettings { recovery: 0.5, ..s.clone() }), (0.5, None), "as in the drawings made before");
    unit(&mut d, "CTA2", "stackedDoubleFlow", Some(0.7));
    assert_eq!(d.recovery_used(&s), (0.0, None), "which one is asked");
    assert_eq!(d.recovery_used(&HeatLoadSettings { recovery_unit: Some("CTA2".into()), ..s }), (0.7, Some("CTA2".into())));
    assert!(crate::AhuParams { recovery: Some(80.0), ..given }.validate().is_err(), "a share, not a percentage");
}

/// The same building loses the same whichever face of its walls was traced, and is cooled the same.
#[test]
fn the_side_a_wall_is_traced_on_changes_nothing() {
    let outer = standard_wall_styles().into_iter().find(|s| s.name.starts_with("Concrete block 200 + EPS")).unwrap();
    let t = outer.thickness();
    // The outer faces are always the rectangle from 0,0 to 8000,5000; the path goes clockwise at `inset` inside them.
    let loads = |justification: WallJustification, inset: f64| {
        let mut d = Drawing::new_metric();
        let (x, y) = (8000.0 - inset, 5000.0 - inset);
        let wall = WallParams {
            style: outer.clone(),
            path: vec![Vec2::new(inset, inset), Vec2::new(inset, y), Vec2::new(x, y), Vec2::new(x, inset)],
            closed: true,
            justification,
            height: 2500.0,
            units: WallUnits::default(),
            joints: Default::default(),
            bulges: Vec::new(),
            start_free: false,
            end_free: false,
        };
        d.add_wall(&Space::Model, Common::default(), wall).unwrap();
        walls(&mut d, "Partition 72", &[(4000.0, t), (4000.0, 5000.0 - t)], false);
        for (name, x0, x1) in [("A", t, 3964.0), ("B", 4036.0, 8000.0 - t)] {
            room(&mut d, name, 0.0, true);
            let (h, mut p, ..) = d.rooms_in_plan().into_iter().find(|r| r.1.name == name).unwrap();
            p.outline = vec![Vec2::new(x0, t), Vec2::new(x1, t), Vec2::new(x1, 5000.0 - t), Vec2::new(x0, 5000.0 - t)];
            d.regenerate_space(h, &p).unwrap();
        }
        let s = HeatLoadSettings::default();
        (d.heat_load(&s).unwrap().total_w, d.cool_load(&s).unwrap().peak_w)
    };
    let centre = loads(WallJustification::Center, t / 2.0);
    for (side, inset) in [(WallJustification::Left, 0.0), (WallJustification::Right, t)] {
        let other = loads(side, inset);
        assert!((other.0 - centre.0).abs() < 1e-6 && (other.1 - centre.1).abs() < 1e-6, "{side:?}: {other:?} against {centre:?}");
    }
}
