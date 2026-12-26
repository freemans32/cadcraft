//! Levels (storeys): the list of the drawing, the level of each object, the current level, and what follows from it.

use cadcraft_doc::{Drawing, Handle, OtherLevels, level_of, wall_of};
use cadcraft_engine::Session;
use serde_json::{Value, json};

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn handle(v: &Value) -> Handle {
    let one = v["handle"].as_str().or_else(|| v["handles"][0].as_str());
    Handle::parse_hex(one.unwrap_or_else(|| panic!("no handle in {v}"))).unwrap()
}

fn level(s: &Session, h: Handle) -> Option<String> {
    level_of(s.doc().unwrap().entity(h).unwrap())
}

fn two_levels(s: &mut Session) {
    s.execute("leveladd", &json!({"name": "Ground", "elevation": 0, "height": 2800})).unwrap();
    s.execute("leveladd", &json!({"name": "First", "height": 2600})).unwrap();
}

#[test]
fn levels_are_added_edited_and_refused_when_they_do_not_make_sense() {
    let mut s = metric();
    two_levels(&mut s);
    let l = s.execute("levellist", &json!({})).unwrap();
    assert_eq!(l["levels"][1]["elevation"], json!(2800.0), "the next level starts where the one below ends: {l}");
    assert!(s.execute("leveladd", &json!({"name": "ground"})).is_err(), "a name is used once, case ignored");
    assert!(s.execute("leveladd", &json!({"name": "", "height": 2500})).is_err());
    assert!(s.execute("leveladd", &json!({"name": "Roof", "height": 0})).is_err());
    s.execute("leveledit", &json!({"name": "first", "elevation": 3000, "height": 2500})).unwrap();
    assert_eq!(s.doc().unwrap().level("First").map(|l| (l.elevation_mm, l.height_mm)), Some((3000.0, 2500.0)));
    let bare = handle(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
    assert_eq!(s.doc().unwrap().level_elevation_mm(s.doc().unwrap().entity(bare).unwrap()), 0.0, "no level: 0");
}

#[test]
fn objects_of_every_kind_take_the_current_level_keep_it_through_edits_and_follow_a_rename() {
    let mut s = metric();
    two_levels(&mut s);
    // Before any level is current, nothing is put on one.
    let bare = handle(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
    assert_eq!(level(&s, bare), None);
    s.execute("levelcurrent", &json!({"name": "first"})).unwrap();
    let wall = handle(&s.execute("walladd", &json!({"points": [[0, 3000], [4000, 3000]]})).unwrap());
    let door = handle(&s.execute("openingadd", &json!({"type": "window", "at": [2000, 3000]})).unwrap());
    let slab = handle(&s.execute("slabadd", &json!({"points": [[0, 0], [3000, 0], [3000, 3000], [0, 3000]]})).unwrap());
    let sofa = handle(&s.execute("furnitureadd", &json!({"at": [1000, 1000], "model": "sofa3"})).unwrap());
    let socket = handle(&s.execute("elecdeviceadd", &json!({"at": [500, 500], "kind": "socket"})).unwrap());
    for (what, h) in [("wall", wall), ("window", door), ("slab", slab), ("sofa", sofa), ("socket", socket)] {
        assert_eq!(level(&s, h).as_deref(), Some("First"), "{what}");
    }
    // The wall is 2.60 m high, the storey height, not its style's 2.50 m.
    assert_eq!(wall_of(s.doc().unwrap().entity(wall).unwrap()).unwrap().height, 2600.0);
    assert_eq!(s.doc().unwrap().level_elevation_mm(s.doc().unwrap().entity(wall).unwrap()), 2800.0);
    // An edit regenerates the wall: it stays on its level.
    s.execute("walledit", &json!({"handle": wall.hex(), "height": 2700})).unwrap();
    assert_eq!(level(&s, wall).as_deref(), Some("First"));
    // Renamed, the level takes its objects with it.
    s.execute("leveledit", &json!({"name": "First", "rename": "Floor 1"})).unwrap();
    assert_eq!(level(&s, wall).as_deref(), Some("Floor 1"));
    assert_eq!(s.doc().unwrap().level_view.current, "Floor 1");
    // Moved to the ground, then to none.
    s.execute("levelset", &json!({"handles": [wall.hex(), sofa.hex()], "level": "ground"})).unwrap();
    assert_eq!((level(&s, wall).as_deref(), level(&s, sofa).as_deref()), (Some("Ground"), Some("Ground")));
    s.execute("levelset", &json!({"handle": wall.hex(), "level": ""})).unwrap();
    assert_eq!(level(&s, wall), None);
    assert!(s.execute("levelset", &json!({"handle": wall.hex(), "level": "nowhere"})).is_err());
}

#[test]
fn a_level_with_objects_on_it_is_deleted_only_with_force() {
    let mut s = metric();
    two_levels(&mut s);
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    let wall = handle(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
    assert!(s.execute("leveldelete", &json!({"name": "Ground"})).is_err(), "an object stands on it");
    assert_eq!(s.doc().unwrap().levels().len(), 2);
    let r = s.execute("leveldelete", &json!({"name": "Ground", "force": true})).unwrap();
    assert_eq!(r["objectsFreed"], json!(1));
    assert_eq!((level(&s, wall), s.doc().unwrap().level_view.current.as_str()), (None, ""), "the wall stands on none, and no level is current");
    s.execute("leveldelete", &json!({"name": "First"})).unwrap();
}

#[test]
fn the_plan_leaves_out_or_fades_the_other_levels() {
    let mut s = metric();
    two_levels(&mut s);
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    let low = handle(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
    s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
    let high = handle(&s.execute("walladd", &json!({"points": [[0, 3000], [4000, 3000]]})).unwrap());
    // (hidden, dimmed) of the wall on the ground and the one above.
    let seen = |s: &Session| {
        let d = s.doc().unwrap();
        let of = |h: Handle| (d.hidden_by_level(d.entity(h).unwrap()), d.dimmed_by_level(d.entity(h).unwrap()));
        (of(low), of(high))
    };
    assert_eq!(s.doc().unwrap().level_view.others, OtherLevels::Dim);
    assert_eq!(seen(&s), ((false, true), (false, false)), "the other level is faded");
    s.execute("levelview", &json!({"others": "hide"})).unwrap();
    assert_eq!(seen(&s), ((true, false), (false, false)), "the other level is left out");
    s.execute("levelview", &json!({"others": "show"})).unwrap();
    assert_eq!(seen(&s), ((false, false), (false, false)));
    s.execute("levelview", &json!({"others": "hide"})).unwrap();
    s.execute("levelcurrent", &json!({"name": ""})).unwrap();
    assert_eq!(seen(&s), ((false, false), (false, false)), "no current level: everything shows");
    assert!(s.execute("levelview", &json!({"others": "sideways"})).is_err());
}

#[test]
fn a_roof_over_no_wall_starts_at_the_storey_height_of_the_current_level() {
    let mut s = metric();
    s.execute("leveladd", &json!({"name": "Ground", "elevation": 0, "height": 2700})).unwrap();
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    let r = s.execute("roofadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]})).unwrap();
    let roof = cadcraft_doc::roof_of(s.doc().unwrap().entity(handle(&r)).unwrap()).unwrap();
    assert_eq!(roof.elevation_mm, 2700.0);
}

#[test]
fn walls_and_openings_of_two_levels_one_above_the_other_do_not_see_each_other() {
    let mut s = metric();
    two_levels(&mut s);
    // The same path on both levels, and a wall of the upper one that ends on the line of the lower one.
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    let low = handle(&s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]]})).unwrap());
    let win_low = handle(&s.execute("openingadd", &json!({"type": "window", "at": [1500, 0]})).unwrap());
    s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
    let up = handle(&s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]]})).unwrap());
    let part = handle(&s.execute("walladd", &json!({"points": [[3000, 0], [3000, 4000]]})).unwrap());
    let win_up = handle(&s.execute("openingadd", &json!({"type": "window", "at": [4500, 0]})).unwrap());
    let d = s.doc().unwrap();
    let joints = |h: Handle| wall_of(d.entity(h).unwrap()).unwrap().joints;
    assert_eq!(level(&s, win_low).as_deref(), Some("Ground"));
    assert_eq!(level(&s, win_up).as_deref(), Some("First"));
    assert_eq!(joints(low).openings.len(), 1, "one window in the wall below");
    assert_eq!(joints(up).openings.len(), 1, "one window in the wall above");
    // The partition of the upper storey stands on the wall above it; the wall below has no T where the partition ends.
    let below = joints(low);
    assert!(below.start.is_none() && below.end.is_none(), "{below:?}");
    assert!(wall_of(d.entity(part).unwrap()).is_some());
    // A wall asked for under the point at the junction takes the current level's wall when two are as near.
    let hit = s.doc().unwrap().wall_under(cadcraft_geom::Vec2::new(4500.0, 0.0), 10.0).unwrap();
    assert_eq!(hit.wall, up);
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    assert_eq!(s.doc().unwrap().wall_under(cadcraft_geom::Vec2::new(4500.0, 0.0), 10.0).unwrap().wall, low);
}

#[test]
fn a_roof_over_the_walls_of_the_current_level_ignores_the_storey_below() {
    let mut s = metric();
    two_levels(&mut s);
    s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
    s.execute("walladd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000], [0, 0]]})).unwrap();
    s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
    let up = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000], [0, 0]]})).unwrap();
    assert_eq!(wall_of(s.doc().unwrap().entity(handle(&up)).unwrap()).unwrap().height, 2600.0);
    let roof = handle(&s.execute("roofadd", &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]})).unwrap());
    let eaves = cadcraft_doc::roof_of(s.doc().unwrap().entity(roof).unwrap()).unwrap().elevation_mm;
    assert_eq!(eaves, 2600.0, "the walls of the storey the roof stands on, not the 2.80 m below");
}

#[test]
fn the_north_is_set_by_an_angle_or_by_two_points_and_one_undo_takes_it_back() {
    let mut s = metric();
    assert_eq!(s.execute("north", &json!({})).unwrap()["angle"], json!(0.0));
    assert!((s.execute("north", &json!({ "angle": 180 })).unwrap()["angle"].as_f64().unwrap().abs() - 180.0).abs() < 1e-6);
    // From the south to the north, the north on the left of the plan: 90 degrees.
    let r = s.execute("north", &json!({ "from": [10, 0], "to": [0, 0] })).unwrap();
    assert!((r["angle"].as_f64().unwrap() - 90.0).abs() < 1e-6, "{r}");
    assert!(s.execute("north", &json!({ "from": [1, 1], "to": [1, 1] })).is_err());
    assert!(s.execute("north", &json!({ "angle": 10, "from": [0, 0], "to": [1, 1] })).is_err());
    s.undo().unwrap();
    assert!((s.execute("north", &json!({})).unwrap()["angle"].as_f64().unwrap().abs() - 180.0).abs() < 1e-6);
}

#[test]
fn a_north_with_a_bad_point_or_an_unknown_parameter_is_refused_and_null_goes_back_to_the_drawing() {
    let mut s = Session::new();
    assert!(s.execute("north", &json!({ "from": [1] , "to": [0, 5]})).is_err());
    assert!(s.execute("north", &json!({ "colour": 1 })).is_err());
    s.execute("heatload", &json!({ "north": 10.0 })).unwrap();
    assert!(s.doc().unwrap().heat_load.cooling.north_typed);
    s.execute("heatload", &json!({ "north": null })).unwrap();
    assert!(!s.doc().unwrap().heat_load.cooling.north_typed);
}

/// Two lines side by side, one on each level: whichever way it is asked, only the one of the current level is taken, whether the other level is
/// left out or faded; a level left out is not snapped to either, a faded one is.
#[test]
fn what_stands_on_another_level_is_neither_selected_nor_erased() {
    use cadcraft_doc::Space;
    use cadcraft_engine::snap::{self, mode};
    use cadcraft_geom::Vec2;
    for others in ["hide", "dim"] {
        let mut s = metric();
        two_levels(&mut s);
        s.execute("levelcurrent", &json!({"name": "First"})).unwrap();
        let high = handle(&s.execute("walladd", &json!({"points": [[0, 3000], [4000, 3000]]})).unwrap());
        s.execute("select", &json!({"handles": [high.hex()]})).unwrap();
        s.execute("levelview", &json!({ "others": others })).unwrap();
        s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
        assert!(s.selection().is_empty(), "{others}: it does not stay selected");
        let low = handle(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
        for ask in [json!({"window": [[-9000, -9000], [9000, 9000]]}), json!({"window": [[9000, 9000], [-9000, -9000]], "crossing": true})] {
            s.execute("select", &json!({"clear": true})).unwrap();
            s.execute("select", &ask).unwrap();
            assert_eq!(s.selection(), [low], "{others} {ask}");
        }
        s.execute("select", &json!({"clear": true})).unwrap();
        s.execute("select", &json!({"at": [2000, 3000]})).unwrap();
        assert!(s.selection().is_empty(), "{others}: a click");
        let d = s.doc().unwrap();
        let end = snap::osnap(d, &Space::Model, Vec2::new(5.0, 3002.0), 20.0, mode::END, None, false);
        assert_eq!(end.is_some(), others == "dim", "{others}: the snap");
        for t in ["erase", "all", ""] {
            s.cmdline(t).unwrap();
        }
        let d = s.doc().unwrap();
        assert!(d.entity(high).is_some() && d.entity(low).is_none(), "{others}: ERASE All");
    }
}
