//! WALLADD draws walls of a wall style (a block reference to the generated lines and hatches,
//! carrying the wall's data); WALLSTYLEEDIT lists, creates, changes, renames and deletes wall
//! styles, regenerating the walls whose block is still their own.

use std::sync::Arc;

use cadcraft_doc::{Drawing, Entity, EntityKind, Handle, Line, WALL_LAYER, WallJustification, WallParams, wall_of};
use cadcraft_engine::Session;
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

const BRICK: &str = "Brick 200 + mineral wool 120 + plasterboard";
const PARTITION: &str = "Partition 72/48";

fn metric() -> Session {
    let mut s = Session::new();
    *s.doc_mut().unwrap() = Drawing::new_metric();
    s
}

fn h(v: &Value) -> Handle {
    Handle::parse_hex(v["handle"].as_str().unwrap()).unwrap()
}

fn wall(s: &Session, hd: Handle) -> WallParams {
    wall_of(s.doc().unwrap().entity(hd).expect("wall object")).expect("wall data")
}

fn walls(s: &Session) -> Vec<(Handle, WallParams)> {
    s.doc().unwrap().model.iter().filter_map(|e| wall_of(e).map(|w| (e.handle, w))).collect()
}

fn path(w: &WallParams) -> Vec<(f64, f64)> {
    w.path.iter().map(|p| (p.x, p.y)).collect()
}

#[test]
fn walladd_draws_a_wall_of_a_standard_style_and_copies_the_style_into_the_drawing() {
    let mut s = metric();
    let r = s.execute("walladd", &json!({"points": [[0, 0], [5000, 0], [5000, -4000]], "style": BRICK})).unwrap();
    let hd = h(&r);
    let d = s.doc().unwrap();
    let e = d.entity(hd).unwrap();
    assert_eq!(e.common.layer, WALL_LAYER);
    let EntityKind::Insert(i) = &e.kind else { panic!("not a block reference") };
    assert_eq!(i.insert, Vec3::ZERO);
    let w = wall(&s, hd);
    assert_eq!((w.style.name.as_str(), w.justification, w.height), (BRICK, WallJustification::Left, 2500.0));
    assert_eq!(path(&w), [(0.0, 0.0), (5000.0, 0.0), (5000.0, -4000.0)]);
    assert!(d.wall_style(BRICK).is_some(), "the standard style is now the drawing's");
    assert!(d.wall_is_intact(hd));
    // 5 boundary lines, 2 end lines, 3 hatches.
    assert_eq!(d.block(&i.block).unwrap().entities.len(), 10);
}

#[test]
fn walladd_refuses_what_it_cannot_draw() {
    let mut s = metric();
    let bad = |s: &mut Session, p: Value| s.execute("walladd", &p).is_err();
    assert!(bad(&mut s, json!({})));
    assert!(bad(&mut s, json!({"points": [[0, 0]]})));
    assert!(bad(&mut s, json!({"points": "0,0 1,1"})));
    assert!(bad(&mut s, json!({"points": [[0, 0], [1000, 0], [0, 100]]})), "corner too sharp");
    assert!(bad(&mut s, json!({"points": [[0, 0], [1000, 0], [1000, 10], [2000, 10]]})), "segment too short");
    assert!(bad(&mut s, json!({"points": [[0, 0], [1000, 0]], "style": "nope"})));
    assert!(bad(&mut s, json!({"points": [[0, 0], [1000, 0]], "justification": "up"})));
    assert!(bad(&mut s, json!({"points": [[0, 0], [1000, 0]], "height": -1})));
    let many: Vec<Value> = (0..=64).map(|i| json!([i * 1000, (i % 2) * 1000])).collect();
    assert!(bad(&mut s, json!({ "points": many })));
    assert!(walls(&s).is_empty());
    assert!(s.doc().unwrap().wall_styles.is_empty(), "no style copied for a wall that wasn't drawn");
}

#[test]
fn walladd_at_the_command_line_takes_style_justification_and_points() {
    let mut s = metric();
    for t in ["walladd", "st", PARTITION, "j", "c", "0,0", "3000,0", "3000,2000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    // One wall per segment, as in AutoCAD Architecture; Enter after three points closes.
    let all = walls(&s);
    assert_eq!(all.len(), 3);
    let w = &all[0].1;
    assert_eq!((w.style.name.as_str(), w.justification), (PARTITION, WallJustification::Center));
    // The next wall takes the same settings.
    for t in ["walladd", "0,5000", "2000,5000", ""] {
        s.cmdline(t).unwrap();
    }
    let all = walls(&s);
    assert_eq!(all.len(), 4);
    assert_eq!((all[3].1.style.name.as_str(), all[3].1.justification), (PARTITION, WallJustification::Center));
}

#[test]
fn walladd_skips_a_point_that_would_make_the_wall_impossible() {
    let mut s = metric();
    for t in ["walladd", "0,0", "1000,0", "0,100", "1000,1000"] {
        s.cmdline(t).unwrap();
    }
    s.cancel();
    assert!(s.log.iter().any(|l| l.contains("turn this sharply")), "{:?}", s.log);
    assert_eq!(outline(&s), [vec![(0.0, 0.0), (1000.0, 0.0)], vec![(1000.0, 0.0), (1000.0, 1000.0)]]);
}

/// Each wall's path in drawing coordinates (the path is kept relative to the block reference).
fn outline(s: &Session) -> Vec<Vec<(f64, f64)>> {
    let d = s.doc().unwrap();
    walls(s)
        .iter()
        .map(|(hd, w)| {
            let EntityKind::Insert(i) = &d.entity(*hd).unwrap().kind else { panic!("a wall is a block reference") };
            let (c, sn) = (i.rotation.cos(), i.rotation.sin());
            w.path.iter().map(|p| ((i.insert.x + p.x * c - p.y * sn).round(), (i.insert.y + p.x * sn + p.y * c).round())).collect()
        })
        .collect()
}

const SQUARE: [[(f64, f64); 2]; 4] =
    [[(0.0, 0.0), (4000.0, 0.0)], [(4000.0, 0.0), (4000.0, -3000.0)], [(4000.0, -3000.0), (0.0, -3000.0)], [(0.0, -3000.0), (0.0, 0.0)]];

#[test]
fn walladd_close_enter_or_a_click_on_the_start_point_closes_the_outline() {
    for last in ["c", "", "0,0"] {
        let mut s = metric();
        for t in ["walladd", "0,0", "4000,0", "4000,-3000", "0,-3000", last] {
            s.cmdline(t).unwrap();
        }
        assert!(s.running.is_none(), "{last:?} ends the command");
        assert_eq!(outline(&s), SQUARE.map(|w| w.to_vec()).to_vec(), "{last:?}");
        // Every corner is joined, the last one included.
        assert!(walls(&s).iter().all(|(_, w)| w.joints.start.is_some() && w.joints.end.is_some()), "{last:?}");
    }
}

#[test]
fn walladd_adds_each_wall_at_once_so_the_next_point_snaps_to_it() {
    use cadcraft_doc::Space;
    use cadcraft_engine::snap::{mode, osnap};
    let mut s = metric();
    for t in ["walladd", "0,0", "4000,0", "4000,-3000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_some());
    assert_eq!(walls(&s).len(), 2, "the walls drawn so far are in the drawing");
    let d = s.doc().unwrap();
    let near = |m: u32, x: f64, y: f64| osnap(d, &Space::Model, cadcraft_geom::Vec2::new(x, y), 50.0, m, None, false).map(|h| (h.point.x, h.point.y));
    // The start point and the middle of the first wall, from beside them.
    assert_eq!(near(mode::END, 20.0, 15.0), Some((0.0, 0.0)));
    assert_eq!(near(mode::MID, 2010.0, 10.0), Some((2000.0, 0.0)));
}

#[test]
fn walladd_enter_or_escape_ends_an_open_run_and_undo_takes_back_the_last_wall() {
    let mut s = metric();
    for t in ["walladd", "0,0", "4000,0", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    assert_eq!(walls(&s).len(), 1, "Enter after two points draws one straight wall");
    let mut s = metric();
    for t in ["walladd", "0,0", "4000,0", "4000,-3000", "0,-3000", "u"] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(outline(&s), SQUARE[..2].iter().map(|w| w.to_vec()).collect::<Vec<_>>());
    s.cancel();
    assert!(s.running.is_none());
    assert_eq!(walls(&s).len(), 2, "Escape keeps the walls already drawn");
}

#[test]
fn walladd_is_undone_in_one_step() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [3000, 0]]})).unwrap();
    assert_eq!(walls(&s).len(), 1);
    s.undo().unwrap();
    assert!(walls(&s).is_empty());
}

#[test]
fn wallstyleedit_lists_the_drawing_s_styles_then_the_standard_ones() {
    let mut s = metric();
    let r = s.execute("wallstyleedit", &json!({})).unwrap();
    let styles = r["styles"].as_array().unwrap();
    assert_eq!(styles.len(), 36);
    assert!(styles.iter().all(|st| st["standard"] == json!(true)));
    assert_eq!(styles[1]["thickness"], json!(347.5));
    s.execute("wallstyleedit", &json!({"name": "Mine", "copyFrom": "Concrete 200", "description": "A copy"})).unwrap();
    let r = s.execute("wallstyleedit", &json!({})).unwrap();
    let names: Vec<&str> = r["styles"].as_array().unwrap().iter().map(|st| st["name"].as_str().unwrap()).collect();
    assert_eq!(names.first(), Some(&"Mine"));
    assert_eq!(names.len(), 37);
}

#[test]
fn changing_a_style_regenerates_its_walls_but_not_one_edited_elsewhere() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 5000], [3000, 5000]], "style": BRICK})).unwrap());
    // Wall b's block is edited, as another program might.
    let d = s.doc_mut().unwrap();
    let EntityKind::Insert(i) = &d.entity(b).unwrap().kind else { panic!() };
    let name = i.block.clone();
    let mut blk = d.block(&name).unwrap().as_ref().clone();
    blk.entities.push(Entity::new(Handle(0x9999), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(10.0, 0.0, 0.0) })));
    d.blocks.insert(name, Arc::new(blk));
    let r = s
        .execute(
            "wallstyleedit",
            &json!({"name": BRICK, "components": [
                {"name": "Render", "thickness": 15, "pattern": "AR-SAND", "patternScale": 1, "function": "finish"},
                {"name": "Clay brick", "thickness": 200, "pattern": "ANSI31", "patternScale": 6},
                {"name": "Mineral wool", "thickness": 140, "pattern": "ZIGZAG", "patternScale": 8, "function": "insulation"},
                {"name": "Plasterboard", "thickness": 12.5, "function": "finish", "returnsAtOpenings": true}
            ]}),
        )
        .unwrap();
    assert_eq!((r["regenerated"].as_u64(), r["kept"].as_u64()), (Some(1), Some(1)));
    assert_eq!(wall(&s, a).style.thickness(), 367.5);
    assert_eq!(wall(&s, b).style.thickness(), 347.5, "the edited wall keeps its old style copy");
    assert!(s.doc().unwrap().wall_is_intact(a));
    s.undo().unwrap();
    assert_eq!(wall(&s, a).style.thickness(), 347.5, "one undo restores the style and its walls");
}

#[test]
fn renaming_a_style_renames_it_on_its_walls_and_deleting_it_keeps_the_walls() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 0]], "style": PARTITION})).unwrap());
    s.execute("wallstyleedit", &json!({"name": PARTITION, "rename": "Cloison 72/48"})).unwrap();
    assert_eq!(wall(&s, a).style.name, "Cloison 72/48");
    assert!(s.doc().unwrap().wall_style("Cloison 72/48").is_some());
    assert!(s.execute("wallstyleedit", &json!({"name": "Cloison 72/48", "rename": " "})).is_err());
    s.execute("wallstyleedit", &json!({"delete": "Cloison 72/48"})).unwrap();
    assert!(s.doc().unwrap().wall_style("Cloison 72/48").is_none());
    assert_eq!(wall(&s, a).style.name, "Cloison 72/48", "the wall keeps its own copy");
    assert!(s.execute("wallstyleedit", &json!({"delete": "Concrete 200"})).is_err(), "standard styles can't be deleted");
}

#[test]
fn wallstyleedit_refuses_unusable_styles() {
    let mut s = metric();
    let bad = |s: &mut Session, p: Value| s.execute("wallstyleedit", &p).is_err();
    let c = |t: f64| json!({"name": "X", "thickness": t});
    assert!(bad(&mut s, json!({"name": "Nope"})), "neither components nor copyFrom");
    assert!(bad(&mut s, json!({"name": "New", "components": []})));
    assert!(bad(&mut s, json!({"name": "New", "components": vec![c(10.0); 17]})));
    assert!(bad(&mut s, json!({"name": "New", "components": [c(-5.0)]})));
    assert!(bad(&mut s, json!({"name": "New", "components": [{"name": "X", "thickness": 10, "function": "magic"}]})));
    assert!(bad(&mut s, json!({"name": "New", "components": "brick"})));
    assert!(bad(&mut s, json!({"name": "New", "copyFrom": "Concrete 200", "defaultHeight": 0})));
    assert!(bad(&mut s, json!({"name": "x".repeat(65), "copyFrom": "Concrete 200"})));
    assert!(s.doc().unwrap().wall_styles.is_empty());
    s.execute("wallstyleedit", &json!({"name": "New", "components": [c(150.0)]})).unwrap();
    assert_eq!(s.doc().unwrap().wall_style("new").map(|st| st.thickness()), Some(150.0));
}

#[test]
fn a_moved_or_copied_wall_stays_a_wall() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 0]]})).unwrap());
    s.execute("move", &json!({"handles": [a.hex()], "from": [0, 0], "to": [1000, 1000]})).unwrap();
    assert!(s.doc().unwrap().wall_is_intact(a));
    s.execute("copy", &json!({"handles": [a.hex()], "from": [0, 0], "to": [0, 2000]})).unwrap();
    let all = walls(&s);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|(hd, _)| s.doc().unwrap().wall_is_intact(*hd)));
}

#[test]
fn extreme_wall_values_are_refused_without_drawing_anything() {
    let mut s = metric();
    let long = "x".repeat(100_000);
    for p in [
        json!({"points": [[0, 0], [1e300, 0]]}),
        json!({"points": [[0, 0], [1e-300, 0]]}),
        json!({"points": [[0, 0], [1e6, 0]], "height": 1e308}),
        json!({"points": [[0, 0], [1000, 0]], "style": long}),
    ] {
        assert!(s.execute("walladd", &p).is_err(), "{p}");
    }
    for c in [
        json!({"name": "X", "thickness": 1e308}),
        json!({"name": "X", "thickness": 10, "patternScale": 1e308}),
        json!({"name": "X", "thickness": 10, "priority": 70000}),
        json!({"name": long, "thickness": 10}),
    ] {
        assert!(s.execute("wallstyleedit", &json!({"name": "N", "components": [c]})).is_err(), "{c}");
    }
    assert!(walls(&s).is_empty());
    assert!(s.doc().unwrap().wall_styles.is_empty());
}

#[test]
fn walladd_options_undo_and_style_list() {
    let mut s = metric();
    for t in ["walladd", "st", "?"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.log.iter().any(|l| l.contains("Wall styles:") && l.contains(PARTITION)), "{:?}", s.log);
    // `?` lists and asks again; then the style, a height in millimetres, points, an undo.
    for t in [BRICK, "h", "2700", "0,0", "3000,0", "3000,3000", "u", "3000,-3000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    // Enter after three points closes the outline.
    let all = walls(&s);
    let w = &all[0].1;
    assert_eq!((w.style.name.as_str(), w.height), (BRICK, 2700.0));
    assert_eq!(outline(&s), [vec![(0.0, 0.0), (3000.0, 0.0)], vec![(3000.0, 0.0), (3000.0, -3000.0)], vec![(3000.0, -3000.0), (0.0, 0.0)]]);
    // A height is a plain number of millimetres.
    for t in ["walladd", "h"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.cmdline("10'").is_err() || s.log.iter().any(|l| l.contains("millimetres")));
}

#[test]
fn walladd_json_closed_may_repeat_the_first_point() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0], [4000, -3000], [0, -3000], [0, 0]], "closed": true})).unwrap());
    let w = wall(&s, a);
    assert!(w.closed);
    assert_eq!(w.path.len(), 4);
}

#[test]
fn wallstyleedit_with_only_a_name_changes_nothing() {
    let mut s = metric();
    let r = s.execute("wallstyleedit", &json!({"name": BRICK})).unwrap();
    assert_eq!(r["style"]["name"], json!(BRICK));
    assert_eq!(r["style"]["standard"], json!(true));
    assert!(s.doc().unwrap().wall_styles.is_empty(), "nothing copied into the drawing");
    assert!(s.execute("wallstyleedit", &json!({"name": "Nope"})).is_err());
    assert!(s.execute("wallstyleedit", &json!({"name": BRICK, "copyFrom": "Concrete 200"})).is_err(), "copyFrom never overwrites");
}

#[test]
fn walledit_gives_walls_another_style_justification_and_height() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 3000], [4000, 3000]], "style": BRICK})).unwrap());
    let r = s.execute("walledit", &json!({"handles": [a.hex(), b.hex()], "style": PARTITION, "justification": "center", "height": 2700})).unwrap();
    assert_eq!(r["regenerated"], 2);
    for hd in [a, b] {
        let w = wall(&s, hd);
        assert_eq!((w.style.name.as_str(), w.justification, w.height), (PARTITION, WallJustification::Center, 2700.0));
    }
    // The wall keeps its handle and path; undo brings the old one back.
    assert_eq!(path(&wall(&s, a)), [(0.0, 0.0), (4000.0, 0.0)]);
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(wall(&s, a).style.name, BRICK);
}

#[test]
fn walledit_refuses_what_is_not_an_intact_wall() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap());
    s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
    let l = s.doc().unwrap().model.iter().last().unwrap().handle;
    assert!(s.execute("walledit", &json!({"handles": [a.hex(), l.hex()], "style": PARTITION})).is_err());
    assert!(s.execute("walledit", &json!({"handle": a.hex(), "style": "nope"})).is_err());
    assert!(s.execute("walledit", &json!({"handle": a.hex(), "height": -1})).is_err());
    assert!(s.execute("walledit", &json!({"style": PARTITION})).is_err());
    assert_ne!(wall(&s, a).style.name, PARTITION, "nothing changed");
}

#[test]
fn walledit_at_the_command_line() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    s.set_selection(vec![a]);
    for t in ["walledit", "s", PARTITION, "j", "r", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    let w = wall(&s, a);
    assert_eq!((w.style.name.as_str(), w.justification), (PARTITION, WallJustification::Right));
}

fn joined(s: &Session, hd: Handle) -> bool {
    !wall(s, hd).joints.is_empty()
}

#[test]
fn walls_drawn_into_an_l_are_joined_at_once_and_undo_takes_both_back() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    assert!(!joined(&s, a), "alone, a wall has no junction");
    let b = h(&s.execute("walladd", &json!({"points": [[0, 0], [0, 3000]], "style": BRICK, "justification": "right"})).unwrap());
    assert!(joined(&s, a) && joined(&s, b));
    s.execute("undo", &json!({})).unwrap();
    assert!(!joined(&s, a), "undoing the second wall undoes the junction");
}

#[test]
fn wallcleanup_joins_walls_moved_together_and_parts_walls_moved_apart() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 2000], [0, 5000]], "style": PARTITION})).unwrap());
    assert!(!joined(&s, b));
    // The partition is moved down onto the wall: they are joined at once, WALLCLEANUP has nothing left to do.
    s.execute("move", &json!({"handles": [b.hex()], "delta": [2000, -2000]})).unwrap();
    assert!(joined(&s, a) && joined(&s, b), "a wall moved against another joins it without WALLCLEANUP");
    assert_eq!(s.execute("wallcleanup", &json!({})).unwrap()["regenerated"], 0);
    // Moved away again, both are drawn on their own, again with no command to ask for it.
    s.execute("move", &json!({"handles": [b.hex()], "delta": [0, 10000]})).unwrap();
    assert!(!joined(&s, a) && !joined(&s, b), "a wall moved away parts from the one it met");
    // A command that touches no wall leaves them as they are.
    s.execute("line", &json!({"points": [[0, 0], [10, 10]]})).unwrap();
    assert_eq!(s.execute("wallcleanup", &json!({})).unwrap()["regenerated"], 0);
}

#[test]
fn walledit_rejoins_the_walls_with_the_new_style() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 0], [0, 3000]], "style": BRICK, "justification": "right"})).unwrap());
    s.execute("walledit", &json!({"handle": b.hex(), "style": PARTITION})).unwrap();
    assert!(joined(&s, a) && joined(&s, b));
    assert_eq!(wall(&s, b).style.name, PARTITION);
    assert_eq!(s.execute("wallcleanup", &json!({})).unwrap()["regenerated"], 0, "already joined with the new style");
}

fn thicknesses(w: &WallParams) -> Vec<f64> {
    w.style.components.iter().map(|c| c.thickness).collect()
}

#[test]
fn walledit_changes_a_layers_thickness_for_the_walls_given_and_no_other() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 3000], [5000, 3000]], "style": BRICK})).unwrap());
    assert_eq!(thicknesses(&wall(&s, a)), [15.0, 200.0, 120.0, 12.5]);
    s.execute("walledit", &json!({"handle": a.hex(), "layers": {"Mineral wool": 80}})).unwrap();
    assert_eq!(thicknesses(&wall(&s, a)), [15.0, 200.0, 80.0, 12.5], "this wall: the wool is thinner");
    assert_eq!(wall(&s, a).style.thickness(), 307.5);
    assert_eq!(thicknesses(&wall(&s, b)), [15.0, 200.0, 120.0, 12.5], "the other wall of the style is untouched");
    assert_eq!(
        thicknesses(&s.doc().unwrap().wall_style(BRICK).map(|st| WallParams { style: st.clone(), ..wall(&s, a) }).unwrap()),
        [15.0, 200.0, 120.0, 12.5],
        "and so is the style"
    );
    // By place from the exterior face, as the palette does, and the wall is drawn again to the new size.
    s.execute("walledit", &json!({"handle": a.hex(), "layers": [{"index": 1, "thickness": 150}]})).unwrap();
    assert_eq!(thicknesses(&wall(&s, a)), [15.0, 150.0, 80.0, 12.5]);
    assert!(s.doc().unwrap().wall_is_intact(a), "the block is the wall's own again");
    // The justification keeps its face: the wall grows on the other side, and its length does not change.
    assert_eq!(path(&wall(&s, a)), [(0.0, 0.0), (5000.0, 0.0)]);
}

#[test]
fn walledit_applytostyle_gives_the_style_and_every_wall_that_uses_it_the_thicknesses() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 3000], [5000, 3000]], "style": BRICK})).unwrap());
    let other_style = h(&s.execute("walladd", &json!({"points": [[0, 6000], [5000, 6000]], "style": PARTITION})).unwrap());
    s.execute("walledit", &json!({"handle": a.hex(), "layers": {"Clay brick": 150}, "applyToStyle": true})).unwrap();
    assert_eq!(wall(&s, b).style.components[1].thickness, 150.0, "the other wall of the style follows");
    assert_eq!(s.doc().unwrap().wall_style(BRICK).unwrap().components[1].thickness, 150.0, "the style itself too");
    assert_eq!(thicknesses(&wall(&s, other_style)), [12.5, 48.0, 12.5], "another style is not touched");
    // A style that was a standard one and is not yet in the drawing is copied into it.
    let c = h(&s.execute("walladd", &json!({"points": [[0, 9000], [5000, 9000]], "style": "Concrete 200"})).unwrap());
    s.execute("walledit", &json!({"handle": c.hex(), "layers": {"Concrete": 250}, "applyToStyle": true})).unwrap();
    assert_eq!(s.doc().unwrap().wall_style("Concrete 200").unwrap().components[0].thickness, 250.0);
    // A name given to a style whose two layers share it changes both (the two plasterboards of a partition).
    s.execute("walledit", &json!({"handle": other_style.hex(), "layers": {"Plasterboard": 15}})).unwrap();
    assert_eq!(thicknesses(&wall(&s, other_style)), [15.0, 48.0, 15.0]);
    // But by place, only the one.
    s.execute("walledit", &json!({"handle": other_style.hex(), "layers": [{"index": 2, "thickness": 18}]})).unwrap();
    assert_eq!(thicknesses(&wall(&s, other_style)), [15.0, 48.0, 18.0]);
}

#[test]
fn walledit_layers_refuses_what_is_not_a_thickness_or_a_layer() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap());
    let timber = h(&s.execute("walladd", &json!({"points": [[0, 3000], [5000, 3000]], "style": "Timber frame 145"})).unwrap());
    for p in [
        json!({"handle": a.hex(), "layers": {"Glass": 10}}),
        json!({"handle": a.hex(), "layers": {"Clay brick": -5}}),
        json!({"handle": a.hex(), "layers": {"Clay brick": "thick"}}),
        json!({"handle": a.hex(), "layers": {"Clay brick": 1e9}}),
        json!({"handle": a.hex(), "layers": [{"index": 9, "thickness": 10}]}),
        json!({"handle": a.hex(), "layers": [{"thickness": 10}]}),
        json!({"handle": a.hex(), "layers": [3]}),
        json!({"handle": a.hex(), "applyToStyle": true}),
        json!({"handle": timber.hex(), "layers": {"Breather membrane": 5}}),
        json!({"handle": a.hex(), "layers": {"Clay brick": 0, "Mineral wool": 0, "Plasterboard": 0}}),
    ] {
        assert!(s.execute("walledit", &p).is_err(), "{p}");
    }
    assert_eq!(thicknesses(&wall(&s, a)), [15.0, 200.0, 120.0, 12.5], "nothing changed");
}

use cadcraft_doc::{OpeningKind, opening_of};
use cadcraft_geom::Vec2;

fn openings(s: &Session) -> Vec<(Handle, cadcraft_doc::OpeningParams, Vec2)> {
    s.doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match (&e.kind, opening_of(e)) {
            (EntityKind::Insert(i), Some(o)) => Some((e.handle, o, Vec2::new(i.insert.x, i.insert.y))),
            _ => None,
        })
        .collect()
}

/// The cuts the wall keeps, as (from, to) along its first segment.
fn cuts(s: &Session, w: Handle) -> Vec<(f64, f64)> {
    wall(s, w).joints.openings.iter().map(|c| (c.from, c.to)).collect()
}

fn wall_5m(s: &mut Session) -> Handle {
    h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap())
}

#[test]
fn openingadd_puts_an_opening_on_the_nearest_wall_and_cuts_the_wall() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    let r = s.execute("openingadd", &json!({"at": [2500, 120], "type": "door"})).unwrap();
    assert_eq!(r["type"], "door");
    let o = openings(&s);
    assert_eq!(o.len(), 1);
    assert!((o[0].2.x - 2500.0).abs() < 1e-9 && o[0].2.y.abs() < 1e-9, "on the wall's path, not where it was clicked: {:?}", o[0].2);
    assert_eq!((o[0].1.width_mm, o[0].1.height_mm, o[0].1.sill_mm), (900.0, 2100.0, 0.0));
    assert_eq!(cuts(&s, w), [(2050.0, 2950.0)], "the wall is cut under it");
    // Another kind at another size, near the end: it is kept inside the wall.
    s.execute("openingadd", &json!({"at": [4950, 0], "type": "window", "width": 1000, "sill": 1000})).unwrap();
    assert_eq!(cuts(&s, w), [(2050.0, 2950.0), (4000.0, 5000.0)], "clicked near the end, the window is kept inside the wall: it ends at its end");
}

#[test]
fn openingadd_by_a_distance_from_the_start_or_the_end_of_the_wall() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    // 300 mm from the start to the opening's edge: its centre is 300 + 450.
    s.execute("openingadd", &json!({"wall": w.hex(), "distance": 300})).unwrap();
    assert_eq!(cuts(&s, w), [(300.0, 1200.0)]);
    // 200 mm from the end.
    s.execute("openingadd", &json!({"wall": w.hex(), "distance": 200, "from": "end", "type": "window"})).unwrap();
    assert_eq!(cuts(&s, w), [(300.0, 1200.0), (3600.0, 4800.0)]);
    for bad in [
        json!({"wall": w.hex(), "distance": -5}),
        json!({"wall": w.hex(), "distance": 4500}),
        json!({"wall": w.hex(), "distance": 100, "from": "middle"}),
        json!({"wall": w.hex(), "distance": 100, "segment": 7}),
        json!({"wall": "ZZ", "distance": 100}),
        json!({"at": [2500, 5000]}),
        json!({}),
        json!({"at": [2500, 0], "type": "gate"}),
        json!({"at": [2500, 0], "width": 9000}),
        json!({"at": [2500, 0], "width": -1}),
        json!({"at": [2500, 0], "flipSide": "yes"}),
    ] {
        assert!(s.execute("openingadd", &bad).is_err(), "{bad}");
    }
    assert_eq!(openings(&s).len(), 2, "what was refused added nothing");
}

#[test]
fn openingedit_changes_an_opening_and_moves_it_along_its_wall_by_a_distance() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    let o = s.execute("openingadd", &json!({"at": [2500, 0]})).unwrap()["handle"].clone();
    s.execute("openingedit", &json!({"handle": o, "width": 1200, "type": "window", "sill": 900, "height": 1500})).unwrap();
    let p = &openings(&s)[0].1;
    assert_eq!((p.kind, p.width_mm, p.height_mm, p.sill_mm), (OpeningKind::Window, 1200.0, 1500.0, 900.0));
    assert_eq!(cuts(&s, w), [(1900.0, 3100.0)], "the same centre, wider");
    // Moved: 1000 mm from the start to its edge, then 500 from the end.
    s.execute("openingedit", &json!({"handle": o, "distance": 1000})).unwrap();
    assert_eq!(cuts(&s, w), [(1000.0, 2200.0)]);
    s.execute("openingedit", &json!({"handle": o, "distance": 500, "from": "end"})).unwrap();
    assert_eq!(cuts(&s, w), [(3300.0, 4500.0)]);
    // The swing.
    s.execute("openingedit", &json!({"handle": o, "type": "door", "flipSide": true, "flipHand": true})).unwrap();
    let p = &openings(&s)[0].1;
    assert!(p.flip_side && p.flip_hand);
    for bad in [
        json!({"handle": o, "distance": 4500}),
        json!({"handle": o, "width": 99999}),
        json!({"handle": o, "distance": -1}),
        json!({"handle": o, "from": "middle", "distance": 100}),
        json!({"handle": w.hex(), "width": 1000}),
        json!({"handle": o, "type": "gate"}),
        json!({}),
    ] {
        assert!(s.execute("openingedit", &bad).is_err(), "{bad}");
    }
    assert_eq!(cuts(&s, w), [(3300.0, 4500.0)], "nothing changed by what was refused");
    // An opening taken off its wall: it keeps its own parameters but can't be placed by a distance.
    s.execute("move", &json!({"handles": [o], "from": [0, 0], "to": [0, 4000]})).unwrap();
    assert!(s.execute("openingedit", &json!({"handle": o, "distance": 100})).is_err());
    s.execute("openingedit", &json!({"handle": o, "width": 800})).unwrap();
    s.execute("wallcleanup", &json!({})).unwrap();
    assert!(cuts(&s, w).is_empty(), "the wall is whole where the opening no longer is");
}

#[test]
fn openingadd_at_the_command_line_places_by_a_click_and_by_a_typed_distance() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    // Window of 1000 mm, then a click; then by distance: the keyword, a point near the end, the number.
    for t in ["openingadd", "t", "window", "w", "1000", "2500,50", "d", "4800,0", "250", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    let o = openings(&s);
    assert_eq!(o.len(), 2);
    assert!(o.iter().all(|x| x.1.kind == OpeningKind::Window && x.1.width_mm == 1000.0));
    // The second was measured from the nearer end (4800 is near the end): its edge 250 from it.
    assert_eq!(cuts(&s, w), [(2000.0, 3000.0), (3750.0, 4750.0)]);
    // Flip and Hinge toggle, and the next use remembers them.
    for t in ["openingadd", "t", "door", "flip", "hinge", "1000,0", ""] {
        s.cmdline(t).unwrap();
    }
    let door = openings(&s).into_iter().find(|x| x.1.kind == OpeningKind::Door).unwrap();
    assert!(door.1.flip_side && door.1.flip_hand);
    // A click off every wall places nothing and the command goes on.
    s.cmdline("openingadd").unwrap();
    s.cmdline("2500,4000").unwrap();
    assert!(s.running.is_some());
    s.cmdline("").unwrap();
    assert_eq!(openings(&s).len(), 3);
}

#[test]
fn an_opening_is_seen_on_the_wall_under_the_cursor_before_it_is_placed() {
    let mut s = metric();
    wall_5m(&mut s);
    s.cmdline("openingadd").unwrap();
    let over = s.preview(Vec2::new(2500.0, 80.0));
    assert!(!over.is_empty(), "the door's symbol over the wall");
    assert!(s.preview(Vec2::new(2500.0, 4000.0)).is_empty(), "nothing away from a wall");
    s.cmdline("").unwrap();
}

#[test]
fn walls_with_openings_keep_them_through_edits_and_joins() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    let across = h(&s.execute("walladd", &json!({"points": [[2500, 0], [2500, 3000]], "style": PARTITION})).unwrap());
    s.execute("openingadd", &json!({"at": [1000, 0]})).unwrap();
    s.execute("openingadd", &json!({"at": [2500, 1500]})).unwrap();
    assert_eq!(cuts(&s, w), [(550.0, 1450.0)]);
    assert_eq!(cuts(&s, across), [(1050.0, 1950.0)]);
    // A wall edit (another style) keeps its opening and the joint with the partition.
    s.execute("walledit", &json!({"handle": w.hex(), "layers": {"Clay brick": 150}})).unwrap();
    assert_eq!(cuts(&s, w), [(550.0, 1450.0)]);
    assert!(s.doc().unwrap().wall_is_intact(w));
}

#[test]
fn moving_copying_or_erasing_an_opening_recuts_the_wall_by_itself() {
    let mut s = metric();
    let w = wall_5m(&mut s);
    let o = openings_after_add(&mut s, [1000, 0]);
    assert_eq!(cuts(&s, w), [(550.0, 1450.0)]);
    s.execute("move", &json!({"handles": [o.hex()], "from": [1000, 0], "to": [3000, 0]})).unwrap();
    assert_eq!(cuts(&s, w), [(2550.0, 3450.0)], "moved: the old hole is filled, a new one cut");
    s.execute("copy", &json!({"handles": [o.hex()], "from": [3000, 0], "to": [4000, 0]})).unwrap();
    assert_eq!(cuts(&s, w).len(), 2, "copied: a second hole");
    s.execute("erase", &json!({"handles": [o.hex()]})).unwrap();
    assert_eq!(cuts(&s, w), [(3550.0, 4450.0)], "erased: its hole is filled");
}

fn openings_after_add(s: &mut Session, at: [i32; 2]) -> Handle {
    s.execute("openingadd", &json!({"at": at, "type": "door"})).unwrap();
    openings(s)[0].0
}

#[test]
fn openingadd_takes_a_style_and_openingedit_changes_it() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": "Concrete 200"})).unwrap();
    let r = s.execute("openingadd", &json!({"at": [3000, 0], "type": "window", "style": "sliding"})).unwrap();
    let h = r["handle"].as_str().unwrap().to_string();
    assert!(openings(&s).iter().any(|x| x.1.style == cadcraft_doc::OpeningStyle::Sliding));
    s.execute("openingedit", &json!({"handle": h, "style": "fixed"})).unwrap();
    assert!(openings(&s).iter().any(|x| x.1.style == cadcraft_doc::OpeningStyle::Fixed));
    assert!(s.execute("openingadd", &json!({"at": [3000, 0], "style": "nope"})).is_err());
}

#[test]
fn a_wall_end_left_free_is_not_joined_and_can_be_joined_again() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[2000, 3000], [2000, 0]], "style": PARTITION})).unwrap());
    assert!(joined(&s, b), "the partition stops on the wall it meets");
    // Its end that meets the wall is left as drawn.
    s.execute("walledit", &json!({"handle": b.hex(), "freeEnd": true})).unwrap();
    let w = wall(&s, b);
    assert!(w.end_free && !w.start_free);
    assert!(w.joints.end.is_none(), "no cut at the free end");
    // It survives a move and the walls being joined again.
    s.execute("wallcleanup", &json!({})).unwrap();
    assert!(wall(&s, b).end_free && wall(&s, b).joints.end.is_none());
    // Joined again.
    s.execute("walledit", &json!({"handle": b.hex(), "freeEnd": false})).unwrap();
    assert!(!wall(&s, b).end_free && wall(&s, b).joints.end.is_some());
    assert!(joined(&s, a));
    // A closed wall has no ends.
    let c = h(&s.execute("walladd", &json!({"points": [[0, 8000], [3000, 8000], [3000, 10000]], "closed": true, "style": BRICK})).unwrap());
    assert!(s.execute("walledit", &json!({"handle": c.hex(), "freeStart": true})).is_err());
    assert!(s.execute("walledit", &json!({"handle": b.hex(), "freeStart": "yes"})).is_err());
}

#[test]
fn walladd_draws_an_arc_wall_from_bulges_and_at_the_command_line() {
    let mut s = metric();
    let r = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "bulges": [0.4], "style": BRICK})).unwrap();
    let a = h(&r);
    assert_eq!(wall(&s, a).bulges, [0.4]);
    assert!(s.doc().unwrap().wall_is_intact(a));
    assert!(s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "bulges": ["x"]})).is_err());
    assert!(s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "bulges": [2.0]})).is_err());
    // At the command line: a point on the arc, then its end, then a straight wall on from there.
    let before = walls(&s).len();
    for t in ["walladd", "0,3000", "ar", "1500,4500", "3000,3000", "3000,5000", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    let all = walls(&s);
    // The arc, the straight wall from its end, and the one Enter closes the outline with.
    assert_eq!(all.len() - before, 3);
    assert_eq!(all.iter().filter(|(hd, w)| *hd != a && !w.bulges.is_empty()).count(), 1, "one new arc wall");
    let arc = all.iter().find(|(hd, w)| *hd != a && !w.bulges.is_empty()).expect("the arc wall").1.clone();
    // From (0, 3000) through (1500, 4500) to (3000, 3000): a half circle turning right (clockwise).
    assert!((arc.bulges[0] + 1.0).abs() < 1e-6, "got {:?}", arc.bulges);
    // An arc through three points on a line is refused and nothing is drawn.
    let n = walls(&s).len();
    for t in ["walladd", "0,9000", "ar", "1000,9000", "2000,9000", ""] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(walls(&s).len(), n);
}

#[test]
fn an_arc_wall_joins_the_straight_wall_that_leaves_it_and_can_be_edited() {
    let mut s = metric();
    // A quarter arc from (0, 0) to (3000, 3000) turning left, then a straight wall from its end.
    let bulge = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 3000]], "bulges": [-bulge], "style": PARTITION})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[3000, 3000], [3000, 6000]], "style": PARTITION})).unwrap());
    assert!(joined(&s, a) && joined(&s, b), "the two walls meet at the arc's end");
    // Editing keeps the arc.
    s.execute("walledit", &json!({"handle": a.hex(), "height": 3000})).unwrap();
    assert_eq!(wall(&s, a).bulges, [-bulge]);
    assert!(s.doc().unwrap().wall_is_intact(a));
    // Moving the arc away parts the walls again by itself.
    s.execute("move", &json!({"handles": [a.hex()], "delta": [-20000, 0]})).unwrap();
    assert!(!joined(&s, a) && !joined(&s, b));
}

#[test]
fn an_opening_distance_is_taken_from_the_face_of_the_wall_the_end_meets() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [8000, 0]], "style": BRICK})).unwrap();
    // The partition's start is inside the brick wall, 200 mm below its path; the brick wall's face
    // on this side is at y = 0, so the partition's body starts 200 mm from its start.
    let p = h(&s.execute("walladd", &json!({"points": [[3000, -200], [3000, 4000]], "style": PARTITION})).unwrap());
    let d = s.doc().unwrap();
    let hit = d.wall_segment(p, 0).expect("the partition's segment");
    assert!((hit.start_face - 200.0).abs() < 1e-6, "the face is 200 from the start: {}", hit.start_face);
    assert!((hit.end_face - hit.length).abs() < 1e-6, "its free end meets nothing");
    // 100 mm from that face, a door of 900: its centre is 200 + 100 + 450 from the start.
    let r = s.execute("openingadd", &json!({"wall": p.hex(), "distance": 100, "from": "start", "type": "door"})).unwrap();
    let o = h(&r);
    let centre_y = match &s.doc().unwrap().entity(o).unwrap().kind {
        EntityKind::Insert(i) => i.insert.y,
        _ => panic!("an opening is a block reference"),
    };
    assert!((centre_y - (-200.0 + 750.0)).abs() < 1e-6, "centre at {centre_y}");
    // Edited by distance from the face: 400 from it moves the door 300 further.
    s.execute("openingedit", &json!({"handle": o.hex(), "distance": 400, "from": "start"})).unwrap();
    let moved = match &s.doc().unwrap().entity(o).unwrap().kind {
        EntityKind::Insert(i) => i.insert.y,
        _ => panic!("an opening is a block reference"),
    };
    assert!((moved - (-200.0 + 1050.0)).abs() < 1e-6, "centre at {moved}");
    // The distance the palette shows is the same one.
    let (op, host) = s.doc().unwrap().opening_host(o).expect("in its wall");
    let from_face = host.along - op.width() / 2.0 - host.start_face;
    assert!((from_face - 400.0).abs() < 1e-6, "{from_face}");
    // The same distance from the other end, which meets nothing, is from the end of the wall.
    let r2 = s.execute("openingadd", &json!({"wall": p.hex(), "distance": 100, "from": "end", "type": "window", "width": 1000})).unwrap();
    let y2 = match &s.doc().unwrap().entity(h(&r2)).unwrap().kind {
        EntityKind::Insert(i) => i.insert.y,
        _ => panic!("an opening is a block reference"),
    };
    assert!((y2 - (4000.0 - 100.0 - 500.0)).abs() < 1e-6, "centre at {y2}");
}

#[test]
fn wallelevation_draws_the_face_of_a_wall_with_its_openings_beside_the_plan() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": BRICK})).unwrap());
    s.execute("openingadd", &json!({"wall": a.hex(), "distance": 800, "from": "start", "type": "door"})).unwrap();
    s.execute("openingadd", &json!({"wall": a.hex(), "distance": 1200, "from": "end", "type": "window"})).unwrap();
    let r = s.execute("wallelevation", &json!({"handle": a.hex()})).unwrap();
    assert_eq!(r["width"], json!(6000.0));
    let e = h(&json!({"handle": r["created"][0]}));
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(e).unwrap().kind else { panic!("one block reference") };
    assert!(i.insert.y < -4000.0, "below the plan by default: {}", i.insert.y);
    let layers: Vec<&str> = d.block(&i.block).unwrap().entities.iter().map(|x| x.common.layer.as_str()).collect();
    for l in
        [cadcraft_doc::ELEVATION_LAYER, cadcraft_doc::ELEVATION_DOOR_LAYER, cadcraft_doc::ELEVATION_WINDOW_LAYER, cadcraft_doc::ELEVATION_DIM_LAYER]
    {
        assert!(layers.contains(&l), "{l} in {layers:?}");
    }
    // At a place of its own, seen from the left; several walls side by side.
    let b = h(&s.execute("walladd", &json!({"points": [[0, 3000], [3000, 3000]], "style": PARTITION})).unwrap());
    let r2 = s.execute("wallelevation", &json!({"handles": [a.hex(), b.hex()], "at": [0, -20000], "side": "left"})).unwrap();
    assert_eq!(r2["created"].as_array().unwrap().len(), 2);
    let second = h(&json!({"handle": r2["created"][1]}));
    let EntityKind::Insert(i2) = &s.doc().unwrap().entity(second).unwrap().kind else { panic!("a block reference") };
    assert_eq!((i2.insert.x, i2.insert.y), (6000.0 + 2000.0, -20000.0), "the next one starts after the first and a gap");
    // What it refuses draws nothing.
    let n = s.doc().unwrap().model.len();
    let not_a_wall = h(&json!({"handle": r["created"][0]}));
    for bad in
        [json!({"handle": not_a_wall.hex()}), json!({"handles": [a.hex(), not_a_wall.hex()]}), json!({"handle": a.hex(), "side": "up"}), json!({})]
    {
        assert!(s.execute("wallelevation", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.doc().unwrap().model.len(), n);
}

#[test]
fn a_wall_elevation_follows_the_plan_when_an_opening_is_added_to_its_wall() {
    let mut s = metric();
    let w = h(&s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": BRICK})).unwrap());
    let r = s.execute("wallelevation", &json!({"handle": w.hex(), "at": [0, -9000]})).unwrap();
    let e = h(&json!({"handle": r["created"][0]}));
    let parts = |s: &Session| {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(e).unwrap().kind else { panic!("the elevation is a block reference") };
        d.block(&i.block).map_or(0, |b| b.entities.len())
    };
    let before = parts(&s);
    s.execute("openingadd", &json!({"wall": w.hex(), "distance": 800, "from": "start", "type": "door"})).unwrap();
    assert!(parts(&s) > before, "the door is in the elevation without drawing it again: {before} -> {}", parts(&s));
}

#[test]
fn wallelevation_at_the_command_line_takes_the_selected_wall_and_a_point() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    s.set_selection(vec![a]);
    let n = s.doc().unwrap().model.len();
    for t in ["wallelevation", "0,-9000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().model.len(), n + 1);
}

fn door_block(name: &str, width: f64) -> cadcraft_doc::Block {
    door_block_open(name, width, 90.0)
}

fn door_block_open(name: &str, width: f64, degrees: f64) -> cadcraft_doc::Block {
    use cadcraft_doc::{Arc as DocArc, Entity, EntityKind, Line};
    let mut b = cadcraft_doc::Block::new(name);
    // A leaf from the hinge at the origin, and the arc of its swing from the x axis.
    let end = Vec2::from_angle(degrees.to_radians()) * width;
    let leaf = EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(end.x, end.y, 0.0) });
    let swing = EntityKind::Arc(DocArc { center: Vec3::ZERO, radius: width, start: 0.0, end: degrees.to_radians() });
    for (n, kind) in [(1, leaf), (2, swing)] {
        b.entities.push(Entity::new(Handle(n), kind));
    }
    b
}

#[test]
fn openingconvert_reads_the_side_and_the_hinge_of_a_door_from_the_arc_of_its_block() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [8000, 0]], "style": BRICK})).unwrap();
    s.doc_mut().unwrap().blocks.insert("PORTE_90".into(), Arc::new(door_block("PORTE_90", 900.0)));
    // The block swings to the left of x with its hinge at the left end; turned half a turn it swings to the right with its hinge at the right.
    s.execute("insert", &json!({"name": "PORTE_90", "at": [1000, 0]})).unwrap();
    s.execute("insert", &json!({"name": "PORTE_90", "at": [5000, 0], "rotation": 180})).unwrap();
    let r = s.execute("openingconvert", &json!({})).unwrap();
    let found = r["found"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    let flips = |x: f64| {
        let c = found.iter().find(|c| (c["at"][0].as_f64().unwrap() - x).abs() < 1000.0).unwrap();
        (c["flipSide"].as_bool().unwrap(), c["flipHand"].as_bool().unwrap())
    };
    assert_eq!(flips(1450.0), (false, false), "{found:?}");
    assert_eq!(flips(4550.0), (true, true), "{found:?}");
    // The openings made have them.
    s.execute("openingconvert", &json!({"apply": true})).unwrap();
    let o = openings(&s);
    assert!(o.iter().any(|x| x.1.flip_side && x.1.flip_hand) && o.iter().any(|x| !x.1.flip_side && !x.1.flip_hand));
}

/// A door block drawn ajar is as open as its arc, mirrored or not; one drawn square to its wall says no angle.
#[test]
fn openingconvert_reads_how_far_open_a_door_block_is_drawn() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [12000, 0]], "style": BRICK})).unwrap();
    let ajar = door_block_open("PORTE_30", 900.0, 30.0);
    s.doc_mut().unwrap().blocks.insert("PORTE_30".into(), Arc::new(ajar));
    s.doc_mut().unwrap().blocks.insert("PORTE_90".into(), Arc::new(door_block("PORTE_90", 900.0)));
    s.execute("insert", &json!({"name": "PORTE_90", "at": [1000, 0]})).unwrap();
    s.execute("insert", &json!({"name": "PORTE_30", "at": [4000, 0]})).unwrap();
    s.execute("insert", &json!({"name": "PORTE_30", "at": [8000, 0], "scale": [-1, 1]})).unwrap();
    s.execute("openingconvert", &json!({"apply": true})).unwrap();
    let mut open: Vec<_> = openings(&s).iter().map(|x| x.1.open_deg.map(|v| v.round())).collect();
    open.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(open, [None, Some(30.0), Some(30.0)]);
}

#[test]
fn openingconvert_makes_openings_of_the_door_and_window_blocks_on_walls_and_keeps_the_old_blocks() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [8000, 0]], "style": BRICK})).unwrap());
    {
        let d = s.doc_mut().unwrap();
        for (name, w) in [("PORTE_90", 900.0), ("Fenêtre 1200", 1200.0), ("TABLE", 1500.0), ("Porte-Hangar", 7000.0)] {
            d.blocks.insert(name.into(), Arc::new(door_block(name, w)));
        }
    }
    // A door at 1000, a window at 4000 (both with their origin on the wall), a table on the wall that is
    // not a door, a door far from any wall, and a door too wide to be one.
    let mut refs = Vec::new();
    for (name, x, y) in
        [("PORTE_90", 1000.0, 0.0), ("Fenêtre 1200", 4000.0, -50.0), ("TABLE", 6000.0, 0.0), ("PORTE_90", 1000.0, 5000.0), ("Porte-Hangar", 0.0, 0.0)]
    {
        refs.push(h(&s.execute("insert", &json!({"name": name, "at": [x, y]})).unwrap()));
    }
    let n_before = s.doc().unwrap().model.len();
    // Looking only: nothing changes.
    let r = s.execute("openingconvert", &json!({})).unwrap();
    let found = r["found"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0]["type"], json!("door"));
    assert_eq!(found[0]["width"], json!(900.0));
    assert_eq!(found[1]["type"], json!("window"));
    assert_eq!(found[1]["width"], json!(1200.0));
    assert_eq!(s.doc().unwrap().model.len(), n_before);
    // Converting: two openings on the wall, the old blocks on a frozen layer.
    let r = s.execute("openingconvert", &json!({"apply": true})).unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 2);
    assert!(r["skipped"].as_array().unwrap().is_empty());
    let o = openings(&s);
    assert_eq!(o.len(), 2);
    assert!(o.iter().any(|x| x.1.kind == OpeningKind::Door && x.1.width_mm == 900.0));
    assert!(o.iter().any(|x| x.1.kind == OpeningKind::Window && x.1.width_mm == 1200.0));
    let d = s.doc().unwrap();
    assert_eq!(d.entity(refs[0]).unwrap().common.layer, "A-OPENING-OLD");
    assert!(d.layer("A-OPENING-OLD").unwrap().frozen);
    assert_eq!(d.entity(refs[2]).unwrap().common.layer, "0", "the table is left alone");
    assert!(joined(&s, a), "the wall is cut by its openings");
    // Again: the old blocks on the frozen layer are not proposed a second time.
    assert!(s.execute("openingconvert", &json!({})).unwrap()["found"].as_array().unwrap().is_empty());
    assert!(s.execute("openingconvert", &json!({"handles": [refs[0].hex()]})).unwrap()["found"].as_array().unwrap().is_empty());
    // Own words: a block named "TABLE" is a door when told so.
    let r = s.execute("openingconvert", &json!({"doors": ["table"]})).unwrap();
    assert!(r["found"].as_array().unwrap().iter().any(|c| c["width"] == json!(1500.0)));
    assert!(s.execute("openingconvert", &json!({"doors": "porte"})).is_err());
}

#[test]
fn openingconvert_at_the_command_line_asks_before_converting() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap();
    s.doc_mut().unwrap().blocks.insert("DOOR".into(), Arc::new(door_block("DOOR", 900.0)));
    s.execute("insert", &json!({"name": "DOOR", "at": [1000, 0]})).unwrap();
    // No: nothing is made.
    for t in ["openingconvert", "n"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none() && openings(&s).is_empty());
    // Enter answers Yes.
    for t in ["openingconvert", ""] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none());
    assert_eq!(openings(&s).len(), 1);
    // Nothing to find: it says so and ends.
    s.cmdline("openingconvert").unwrap();
    assert!(s.running.is_none());
}

#[test]
fn cornerwindow_puts_a_window_on_each_of_the_two_walls_that_meet_at_the_corner() {
    let mut s = metric();
    // Two walls drawn in one go meet at (5000, 0): an L.
    s.execute("walladd", &json!({"points": [[0, 0], [5000, 0], [5000, 4000]], "style": BRICK})).unwrap();
    let r = s.execute("cornerwindow", &json!({"at": [4900, 100], "width": 1200, "sill": 900})).unwrap();
    assert_eq!(r["handles"].as_array().unwrap().len(), 2);
    let o = openings(&s);
    assert_eq!(o.len(), 2);
    assert!(o.iter().all(|c| c.1.kind == cadcraft_doc::OpeningKind::Window && c.1.width_mm == 1200.0));
    // One centred 600 from the corner along each wall: (4400, 0) and (5000, 600).
    let near = |x: f64, y: f64| o.iter().any(|c| (c.2.x - x).abs() < 1e-6 && (c.2.y - y).abs() < 1e-6);
    assert!(near(4400.0, 0.0) && near(5000.0, 600.0), "{:?}", o.iter().map(|c| c.2).collect::<Vec<_>>());
    // Away from any corner, or with a window longer than the wall: refused, nothing added.
    assert!(s.execute("cornerwindow", &json!({"at": [2500, 0]})).is_err());
    assert!(s.execute("cornerwindow", &json!({"at": [5000, 0], "width": 9000})).is_err());
    assert!(s.execute("cornerwindow", &json!({})).is_err());
    assert_eq!(openings(&s).len(), 2);
}

#[test]
fn stretching_the_end_of_a_wall_onto_another_lengthens_it_and_joins_them() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[2000, 2000], [2000, 5000]], "style": PARTITION})).unwrap());
    assert!(!joined(&s, b));
    // The lower end of the partition is stretched down onto the long wall.
    s.execute("stretch", &json!({"window": [[1500, 1500], [2500, 2500]], "delta": [0, -2000]})).unwrap();
    let w = wall(&s, b);
    let ys: Vec<f64> = w.path.iter().map(|p| p.y).collect();
    assert!(ys.contains(&0.0) && ys.contains(&5000.0), "the partition is longer, not moved: {ys:?}");
    assert!(joined(&s, a) && joined(&s, b), "the stretched wall meets the other at once");
}

#[test]
fn stretching_a_whole_wall_moves_it_and_stretching_into_a_point_is_refused_without_panic() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": BRICK})).unwrap());
    // Both ends in the window: the wall moves, same length.
    s.execute("stretch", &json!({"window": [[-500, -500], [4500, 500]], "delta": [0, 1000]})).unwrap();
    let w = wall(&s, a);
    assert_eq!((w.path.len(), (w.path[1] - w.path[0]).len()), (2, 4000.0));
    // One end dragged onto the other would leave a wall of no length: refused, the wall stays.
    assert!(s.execute("stretch", &json!({"window": [[3500, 500], [4500, 1500]], "delta": [-4000, 0]})).is_err());
    assert_eq!((wall(&s, a).path[1] - wall(&s, a).path[0]).len(), 4000.0);
}

/// The opening's own rotation, radians.
fn rotation_of(s: &Session, hd: Handle) -> f64 {
    match &s.doc().unwrap().entity(hd).unwrap().kind {
        EntityKind::Insert(i) => i.rotation,
        k => panic!("{k:?}"),
    }
}

#[test]
fn a_door_and_a_window_go_on_an_arc_wall_along_the_arc_whatever_the_length_of_the_pieces_it_is_drawn_with() {
    let mut s = metric();
    // A quarter circle of 3000 mm radius, 4712 mm long: drawn in facets of a few degrees, 150 mm long, much shorter than a door.
    let bulge = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
    let w = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 3000]], "bulges": [-bulge], "style": BRICK})).unwrap());
    let on_circle = |p: Vec2| [Vec2::new(3000.0, 0.0), Vec2::new(0.0, 3000.0)].into_iter().find(|c| (p.dist(*c) - 3000.0).abs() < 1e-6);
    // A click near the middle of the arc: the door is 900 mm wide, six times the facet, and is accepted.
    let q = 3000.0 * std::f64::consts::FRAC_1_SQRT_2;
    let r = s.execute("openingadd", &json!({"at": [3000.0 - q, q + 40.0], "type": "door"}));
    let (mid_centre, found) = match (&r, openings(&s).first()) {
        (Ok(_), Some((_, _, at))) => (*at, on_circle(*at)),
        other => panic!("the door is refused or missing: {other:?}"),
    };
    let circle = found.expect("the door's centre is on the arc, not on the chord or on the click");
    // It lies along the tangent there: turned a quarter turn from the radius.
    let door = openings(&s)[0].0;
    let radius = mid_centre - circle;
    let tangent = radius.perp().angle();
    let turn = (rotation_of(&s, door) - tangent).rem_euclid(std::f64::consts::PI);
    assert!(turn < 1e-6 || (std::f64::consts::PI - turn) < 1e-6, "turned along the tangent: {turn}");
    // The wall keeps the cut and is still a wall of its own.
    assert_eq!(wall(&s, w).joints.openings.len(), 1);
    assert!(s.doc().unwrap().wall_is_intact(w));
    // Too wide for the arc, and off the wall, are refused with nothing added.
    assert!(s.execute("openingadd", &json!({"at": [2100.0, 2100.0], "type": "window", "width": 6000})).is_err());
    assert!(s.execute("openingadd", &json!({"at": [-3000.0, -3000.0], "type": "door"})).is_err());
    assert_eq!(openings(&s).len(), 1);
    // A distance from the start of the arc is taken along the arc: the edge 300 mm from it, the centre 750 mm along it.
    s.execute("openingadd", &json!({"wall": w.hex(), "distance": 300, "type": "window", "width": 900})).unwrap();
    let window = openings(&s).into_iter().find(|(_, o, _)| o.kind == cadcraft_doc::OpeningKind::Window).expect("the window");
    let c = on_circle(window.2).expect("on the arc");
    let a = Vec2::new(0.0, 0.0);
    let swept = ((a - c).angle() - (window.2 - c).angle()).abs();
    assert!((swept * 3000.0 - 750.0).abs() < 1.0, "{} mm along the arc", swept * 3000.0);
    // And from the end of the arc.
    s.execute("openingadd", &json!({"wall": w.hex(), "distance": 300, "from": "end", "type": "window", "width": 900})).unwrap();
    assert_eq!(wall(&s, w).joints.openings.len(), 3);
}

#[test]
fn an_arc_wall_is_drawn_about_its_centre_closed_by_an_arc_and_its_bulge_is_edited_afterwards() {
    let mut s = metric();
    // From (0, 0) to (3000, 3000) about (3000, 0): a quarter circle of 3000 mm radius, turning the short way (counter-clockwise: positive).
    let quarter = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [3000, 3000]], "centres": [[3000, 0]], "style": BRICK})).unwrap());
    assert!((wall(&s, a).bulges[0] - quarter).abs() < 1e-9 || (wall(&s, a).bulges[0] + quarter).abs() < 1e-9, "{:?}", wall(&s, a).bulges);
    // The same centre the other way round turns the other way.
    let b = h(&s.execute("walladd", &json!({"points": [[3000, 3000], [0, 0]], "centres": [[3000, 0]], "style": BRICK})).unwrap());
    assert!((wall(&s, a).bulges[0] + wall(&s, b).bulges[0]).abs() < 1e-9, "opposite ways: {:?} {:?}", wall(&s, a).bulges, wall(&s, b).bulges);
    // A centre that is not as far from both ends, on an end, and a mix with `bulges` are refused.
    for bad in [
        json!({"points": [[0, 0], [3000, 3000]], "centres": [[1000, 0]]}),
        json!({"points": [[0, 0], [3000, 3000]], "centres": [[0, 0]]}),
        json!({"points": [[0, 0], [3000, 3000]], "centres": [[3000, 0]], "bulges": [0.1]}),
        json!({"points": [[0, 0], [3000, 3000]], "centres": ["x"]}),
        json!({"points": [[0, 0], [3000, 3000]], "centres": [null, [0, 0]]}),
    ] {
        assert!(s.execute("walladd", &bad).is_err(), "{bad}");
    }
    // The bulge is changed afterwards, one segment at a time or as a list; the wall stays one wall and is joined again.
    s.execute("walledit", &json!({"handle": a.hex(), "segment": 0, "bulge": 0.2})).unwrap();
    assert_eq!(wall(&s, a).bulges, [0.2]);
    s.execute("walledit", &json!({"handle": a.hex(), "bulges": [0.0]})).unwrap();
    assert!(wall(&s, a).bulges.iter().all(|b| *b == 0.0), "straight again: {:?}", wall(&s, a).bulges);
    assert!(s.doc().unwrap().wall_is_intact(a));
    for bad in [
        json!({"handle": a.hex(), "bulge": 3.0, "segment": 0}),
        json!({"handle": a.hex(), "bulge": 0.2}),
        json!({"handle": a.hex(), "bulges": [0.2, 0.3, 0.4]}),
    ] {
        assert!(s.execute("walledit", &bad).is_err(), "{bad}");
    }
    assert!(wall(&s, a).bulges.iter().all(|b| *b == 0.0), "a refused edit changes nothing");
    // At the command line: a wall, then an arc about a centre, then an arc back to the first point that closes the outline by itself.
    let before = walls(&s).len();
    for t in ["walladd", "0,10000", "5000,10000", "ar", "2500,12500", "0,10000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.running.is_none(), "the arc that comes back to the start ends the command");
    assert_eq!(walls(&s).len() - before, 2);
    // About a centre: from (0, 20000), centre (0, 22000), towards (2000, 22000): a quarter circle.
    let before = walls(&s).len();
    for t in ["walladd", "0,20000", "ce", "0,22000", "5000,22000", ""] {
        s.cmdline(t).unwrap();
    }
    let all = walls(&s);
    assert_eq!(all.len() - before, 1, "{:?}", s.log);
    let arc = all.last().expect("the arc").1.clone();
    assert!((arc.bulges[0].abs() - quarter).abs() < 1e-6, "a quarter circle: {:?}", arc.bulges);
    // The centre on the start is refused and the command goes on.
    for t in ["walladd", "0,30000", "ce", "0,30000", "1000,30000"] {
        s.cmdline(t).unwrap();
    }
    assert!(s.log.iter().any(|l| l.contains("The centre is on the start")), "{:?}", s.log);
}

#[test]
fn a_slab_and_a_ceiling_take_the_outline_of_a_room_closed_by_walls() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]], "thickness": 200})).unwrap();
    let slab = s.execute("slabadd", &json!({"inside": [3000, 2000], "thickness": 150})).unwrap();
    // The room inside a 200 mm wall on a 6 × 4 m centreline is about 5.8 × 3.8 m, 6 × 4 m or 6.2 × 4.2 m, whatever the side of the wall:
    // never the whole drawing and never nothing.
    let area = slab["area"].as_f64().unwrap();
    assert!((20.0..27.0).contains(&area), "{area}");
    let c = s.execute("ceilingadd", &json!({"inside": [3000, 2000], "tile": "600x600"})).unwrap();
    assert!((c["areaM2"].as_f64().unwrap() - area).abs() < 0.5, "{c}");
    // A point outside every closed loop has no room.
    assert!(s.execute("slabadd", &json!({"inside": [9000, 9000]})).is_err());
}

#[test]
fn a_section_draws_what_the_cut_line_goes_through() {
    let mut s = metric();
    // A room of 6 × 4 m: walls 3 m high, a window in the east wall, a floor slab with an opening, a column and a beam, a false ceiling.
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]], "thickness": 200})).unwrap();
    s.execute("openingadd", &json!({"kind": "window", "at": [6000, 2000]})).ok();
    let slab = s.execute("slabadd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "thickness": 200, "elevation": 0.0})).unwrap();
    s.execute("slabhole", &json!({"handle": slab["handle"], "points": [[2000, 1500], [3000, 1500], [3000, 2500], [2000, 2500]]})).unwrap();
    s.execute("columnadd", &json!({"at": [4500, 2000], "section": "HEA 200", "height": 3000})).unwrap();
    s.execute("beamadd", &json!({"points": [[0, 2000], [6000, 2000]], "section": "IPE 240", "elevation": 2.7})).unwrap();
    s.execute("ceilingadd", &json!({"points": [[300, 300], [5700, 300], [5700, 3700], [300, 3700]], "elevation": 2.6})).unwrap();
    let r = s.execute("sectionadd", &json!({"a": [-1000, 2000], "b": [7000, 2000]})).unwrap();
    // The line y = 2000 crosses the west and east walls, the slab in two stretches round its opening, the column and the ceiling.
    assert_eq!(r["walls"].as_u64(), Some(2), "{r}");
    assert_eq!(r["slabs"].as_u64(), Some(1), "{r}");
    assert_eq!(r["columns"].as_u64(), Some(1), "{r}");
    assert_eq!(r["ceilings"].as_u64(), Some(1), "{r}");
    assert!(r["beams"].as_u64().unwrap() >= 1, "{r}");
    assert!((r["width"].as_f64().unwrap() - 8000.0).abs() < 1e-6);
    // The cut line and its two letters are in plan, and the picture is one block reference on its own layer.
    let on = |s: &Session, layer: &str| s.doc().unwrap().model.iter().filter(|e| e.common.layer == layer).count();
    assert_eq!(on(&s, cadcraft_doc::SECTION_LINE_LAYER), 3);
    assert_eq!(on(&s, cadcraft_doc::SECTION_LAYER), 1);
    // A second section is named B; a cut line with no length or a bad place is refused.
    let b = s.execute("sectionadd", &json!({"a": [-1000, 1000], "b": [7000, 1000], "at": [0, -10000]})).unwrap();
    assert!(b["handle"].is_string());
    for bad in [
        json!({"a": [0, 0], "b": [0, 0]}),
        json!({"a": [0, 0]}),
        json!({"a": [0, 0], "b": [1000, 0], "at": "here"}),
        json!({"a": [f64::NAN, 0], "b": [1, 0]}),
    ] {
        assert!(s.execute("sectionadd", &bad).is_err(), "{bad}");
    }
    // The interactive form.
    for t in ["sectionadd", "-1000,3000", "7000,3000", ""] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(on(&s, cadcraft_doc::SECTION_LAYER), 3);
}

#[test]
fn a_wall_has_a_grip_at_each_vertex_and_one_in_the_middle_of_each_segment_and_the_walls_it_meets_follow() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "style": PARTITION})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[4000, 0], [4000, 3000]], "style": PARTITION})).unwrap());
    let grips = |s: &Session, hd: Handle| s.grips_of(hd).unwrap().iter().map(|p| (p.x.round(), p.y.round())).collect::<Vec<_>>();
    assert_eq!(grips(&s, a), [(0.0, 0.0), (4000.0, 0.0), (2000.0, 0.0)]);
    let both = json!([a.hex(), b.hex()]);
    // The end of a wall is dragged: it is longer, and the wall that starts there follows.
    s.execute("grip.move", &json!({"handle": a.hex(), "handles": both, "index": 1, "to": [5000, 0]})).unwrap();
    assert_eq!(grips(&s, a), [(0.0, 0.0), (5000.0, 0.0), (2500.0, 0.0)]);
    assert_eq!(grips(&s, b), [(5000.0, 0.0), (4000.0, 3000.0), (4500.0, 1500.0)]);
    assert!(s.doc().unwrap().wall_is_intact(a) && s.doc().unwrap().wall_is_intact(b));
    // The grip in the middle moves the segment, the walls at its ends follow.
    s.execute("grip.move", &json!({"handle": b.hex(), "handles": both, "index": 2, "to": [5000, 1500]})).unwrap();
    assert_eq!(grips(&s, b), [(5500.0, 0.0), (4500.0, 3000.0), (5000.0, 1500.0)]);
    assert_eq!(grips(&s, a)[1], (5500.0, 0.0));
    // A wall alone, a grip that does not exist: nothing happens.
    let before = grips(&s, a);
    assert!(s.execute("grip.move", &json!({"handle": a.hex(), "index": 99, "to": [0, 0]})).is_ok() || grips(&s, a) == before);
    assert_eq!(grips(&s, a), before);
    // It cannot be made to collapse on a point.
    s.execute("grip.move", &json!({"handle": a.hex(), "index": 1, "to": [0, 0]})).ok();
    assert_eq!(grips(&s, a), before);
}

#[test]
fn tab_changes_the_justification_of_the_walls_being_drawn_and_the_point_of_a_piece_being_put() {
    let mut s = metric();
    // The walls drawn after Tab take the next justification; the first keeps its own.
    s.cmdline("walladd").unwrap();
    s.cmdline("0,0").unwrap();
    s.cmdline("3000,0").unwrap();
    assert!(s.cycle_alignment());
    s.cmdline("3000,3000").unwrap();
    assert!(s.cycle_alignment());
    s.cmdline("0,3000").unwrap();
    s.cmdline("").unwrap();
    let js: Vec<_> = walls(&s).iter().map(|(_, w)| w.justification).take(3).collect();
    assert_eq!(js, [WallJustification::Left, WallJustification::Center, WallJustification::Right]);
    // A command with nothing to change does not take it.
    s.cmdline("line").unwrap();
    assert!(!s.cycle_alignment());
    s.cmdline("").unwrap();
    assert!(!s.cycle_alignment(), "nothing runs");
    // A piece of furniture: the point clicked is its back middle, and Tab moves it to the next place; at no turn the piece goes toward -y.
    s.cmdline("furnitureadd").unwrap();
    assert!(s.cycle_alignment());
    s.cmdline("10000,0").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("").unwrap();
    let d = s.doc().unwrap();
    let at = d
        .model
        .iter()
        .find_map(|e| if let EntityKind::Insert(i) = &e.kind { cadcraft_doc::furniture_of(e).map(|_| (i.insert.x, i.insert.y)) } else { None })
        .unwrap();
    let f = d.model.iter().find_map(|e| cadcraft_doc::furniture_of(e)).unwrap();
    // The first Tab from the back middle is the back right: the cursor holds the right end of the back, so the origin is half a width to the left.
    assert!((at.0 - (10000.0 - f.width_mm / 2.0)).abs() < 1e-6 && at.1.abs() < 1e-6, "{at:?}");
}

/// The extent in y of the lines of a wall's block, and the y of the first line (the face of its first component).
fn y_extent(s: &Session, hd: Handle) -> (f64, f64, f64) {
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(hd).unwrap().kind else { panic!("not a block reference") };
    let ys: Vec<f64> = d
        .block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| if let EntityKind::Line(l) = &e.kind { Some([l.a.y, l.b.y]) } else { None })
        .flatten()
        .collect();
    let (lo, hi) = ys.iter().fold((f64::MAX, f64::MIN), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
    (lo, hi, ys[0])
}

#[test]
fn a_wall_is_turned_round_on_the_same_footprint_with_its_layers_in_the_opposite_order() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0], [5000, 4000]], "style": BRICK})).unwrap());
    let before = wall(&s, a);
    let ext = y_extent(&s, a);
    s.execute("walledit", &json!({"handle": a.hex(), "flip": true})).unwrap();
    let after = wall(&s, a);
    // The path is walked the other way, the justification mirrored.
    assert_eq!(path(&after), [(5000.0, 4000.0), (5000.0, 0.0), (0.0, 0.0)]);
    assert_eq!((before.justification, after.justification), (WallJustification::Left, WallJustification::Right));
    // The same footprint: the walls cover the same extent, so nothing moved.
    let ext2 = y_extent(&s, a);
    assert!((ext.0 - ext2.0).abs() < 1e-6 && (ext.1 - ext2.1).abs() < 1e-6, "{ext:?} {ext2:?}");
    // And turned round twice it is the wall it was.
    s.execute("walledit", &json!({"handle": a.hex(), "flip": true})).unwrap();
    assert_eq!(wall(&s, a).path, before.path);
    assert_eq!(wall(&s, a).justification, before.justification);
    // An arc keeps its curve: the bulge follows the segment with its sign changed.
    let b = h(&s.execute("walladd", &json!({"points": [[0, 8000], [4000, 8000]], "bulges": [0.3], "style": PARTITION})).unwrap());
    s.execute("walledit", &json!({"handle": b.hex(), "flip": true})).unwrap();
    assert_eq!(wall(&s, b).bulges, [-0.3]);
    // Drawing turned round: the option Flip of WALLADD.
    for t in ["walladd", "flip", "0,20000", "4000,20000", ""] {
        s.cmdline(t).unwrap();
    }
    // Its path starts at the point it ends at (relative to its own insertion point).
    let last = walls(&s).into_iter().map(|(_, w)| w).find(|w| path(w) == [(0.0, 0.0), (-4000.0, 0.0)]).expect("the wall drawn turned round");
    assert_eq!(last.justification, WallJustification::Right);
}

#[test]
fn walls_of_every_standard_style_are_still_as_drawn_after_a_dxf_or_dwg_round_trip() {
    cadcraft_io::dwg_worker::allow_in_process();
    let mut s = metric();
    let styles: Vec<String> = cadcraft_doc::standard_wall_styles().into_iter().map(|st| st.name).collect();
    for (k, name) in styles.iter().enumerate() {
        let y = k as f64 * 3000.0;
        for (j, just) in ["left", "center", "right"].into_iter().enumerate() {
            let x = j as f64 * 6000.0;
            s.execute("walladd", &json!({"points": [[x, y], [x + 4000.0, y], [x + 4000.0, y + 2000.0]], "style": name, "justification": just}))
                .unwrap();
        }
    }
    for ext in ["w.dxf", "w.dwg"] {
        let bytes = cadcraft_io::write(s.doc().unwrap(), ext).unwrap();
        let back = cadcraft_io::read(&bytes, ext).unwrap();
        let broken: Vec<_> =
            back.model.iter().filter(|e| wall_of(e).is_some() && !back.wall_is_intact(e.handle)).map(|e| wall_of(e).unwrap().style.name).collect();
        assert!(broken.is_empty(), "{ext}: walls no longer as drawn: {broken:?}");
    }
}

#[test]
fn walls_edited_by_hand_are_left_alone_and_counted_unless_regeneration_is_asked_for() {
    let mut s = metric();
    let a = h(&s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]], "style": BRICK})).unwrap());
    let b = h(&s.execute("walladd", &json!({"points": [[0, 3000], [5000, 3000]], "style": BRICK})).unwrap());
    // A wall scaled by hand can't be redrawn without losing that.
    s.doc_mut()
        .unwrap()
        .modify_entity(b, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.scale.x = 2.0;
            }
        })
        .unwrap();
    assert!(!s.doc().unwrap().wall_is_intact(b));
    // Together: the one that can be changed is, the other is counted.
    let r = s.execute("walledit", &json!({"handles": [a.hex(), b.hex()], "flip": true})).unwrap();
    assert_eq!((r["regenerated"].as_u64(), r["kept"].as_u64()), (Some(1), Some(1)));
    assert_eq!(wall(&s, a).justification, WallJustification::Right);
    assert_eq!(wall(&s, b).justification, WallJustification::Left, "the scaled wall is as it was");
    // Alone: an error that says what to do, nothing changes.
    let e = s.execute("walledit", &json!({"handle": b.hex(), "flip": true})).unwrap_err().to_string();
    assert!(e.contains("force"), "{e}");
    // Asked for, it is redrawn from its data.
    let r = s.execute("walledit", &json!({"handle": b.hex(), "force": true})).unwrap();
    assert_eq!(r["regenerated"], 1);
    assert!(s.doc().unwrap().wall_is_intact(b), "at its own size again");
}

#[test]
fn a_roof_is_cut_by_a_section_with_its_overhang_its_ridge_and_its_slope() {
    let mut s = metric();
    // A gable roof of 30 degrees over 10 x 6 m, the ridge along x, the eaves at 3 m, an overhang of 0.5 m.
    s.execute("roofadd", &json!({"points": [[0, 0], [10000, 0], [10000, 6000], [0, 6000]], "pitch": 30, "elevation": 3, "overhang": 500})).unwrap();
    let r = s.execute("sectionadd", &json!({"a": [5000, -2000], "b": [5000, 8000]})).unwrap();
    assert_eq!(r["roofs"].as_u64(), Some(1), "{r}");
    // Across the roof: the edge is 0.5 m past each wall, so the picture spans 7 m of it, between the points where the line meets the edge.
    let d = s.doc().unwrap();
    let sec = d.model.iter().find(|e| e.common.layer == cadcraft_doc::SECTION_LAYER).unwrap();
    let EntityKind::Insert(i) = &sec.kind else { panic!("a block reference") };
    let ys: Vec<f64> = d
        .block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| if let EntityKind::Line(l) = &e.kind { Some([l.a.y, l.b.y]) } else { None })
        .flatten()
        .collect();
    let top = ys.iter().cloned().fold(f64::MIN, f64::max);
    // The ridge: 3 m + 3 m * tan 30 degrees = 4.732 m; the edge of the overhang is lower than the walls' 3 m by 0.5 m * tan 30 degrees = 0.289 m.
    assert!((top - (3000.0 + 3000.0 * 30f64.to_radians().tan())).abs() < 1.0, "{top}");
    assert!(ys.iter().any(|y| (y - (3000.0 - 500.0 * 30f64.to_radians().tan())).abs() < 1.0), "the edge of the roof");
}

#[test]
fn the_elevation_of_a_wall_shows_the_equipment_terminals_and_devices_that_stand_against_its_face() {
    let mut s = metric();
    let w = s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": PARTITION})).unwrap();
    // On the right of the path (below it in plan): a wall unit 600 mm from the face, a socket against it; on the left, another unit that is not seen.
    s.execute("equipmentadd", &json!({"at": [3000, -600], "model": "Wall unit 2.5 kW", "name": "UI1"})).unwrap();
    s.execute("elecdeviceadd", &json!({"at": [1000, -40], "kind": "socket"})).unwrap();
    s.execute("equipmentadd", &json!({"at": [4500, 600], "model": "Wall unit 2.5 kW", "name": "UI2"})).unwrap();
    s.execute("equipmentadd", &json!({"at": [3000, -3000], "model": "Wall unit 2.5 kW", "name": "FAR"})).unwrap();
    let r = s.execute("wallelevation", &json!({"handle": w["handle"], "at": [0, -20000]})).unwrap();
    let h = Handle::parse_hex(r["created"][0].as_str().unwrap()).unwrap();
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a block reference") };
    let names: Vec<String> = d
        .block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter(|e| e.common.layer == cadcraft_doc::ELEVATION_OBJECT_LAYER)
        .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None })
        .collect();
    assert!(names.contains(&"UI1".to_string()) && !names.contains(&"UI2".to_string()) && !names.contains(&"FAR".to_string()), "{names:?}");
    assert_eq!(names.len(), 2, "the unit in front and the socket (named by its tag): {names:?}");
    let rects = d
        .block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter(|e| e.common.layer == cadcraft_doc::ELEVATION_OBJECT_LAYER && matches!(e.kind, EntityKind::LwPolyline(_)))
        .count();
    assert_eq!(rects, 2, "the unit and the socket");
    // From the other side, the unit behind is the one seen.
    let r = s.execute("wallelevation", &json!({"handle": w["handle"], "at": [0, -30000], "side": "left"})).unwrap();
    let h = Handle::parse_hex(r["created"][0].as_str().unwrap()).unwrap();
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a block reference") };
    let names: Vec<String> = d
        .block(&i.block)
        .unwrap()
        .entities
        .iter()
        .filter(|e| e.common.layer == cadcraft_doc::ELEVATION_OBJECT_LAYER)
        .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None })
        .collect();
    // (The socket is in the thickness of the wall: it is seen from both faces.)
    assert!(names.contains(&"UI2".to_string()) && !names.contains(&"UI1".to_string()), "{names:?}");
}

#[test]
fn a_door_dragged_by_its_point_shows_as_it_goes_and_stays_in_a_wall() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0], [6000, 4000]], "style": PARTITION})).unwrap();
    let door = h(&s.execute("openingadd", &json!({"type": "door", "at": [2000, 0]})).unwrap());
    let at = |s: &Session| match &s.doc().unwrap().entity(door).unwrap().kind {
        EntityKind::Insert(i) => (i.insert, i.rotation),
        k => panic!("{k:?}"),
    };
    let grip = s.grips_of(door).unwrap()[0];
    assert!((grip.x - at(&s).0.x).abs() < 1e-6, "its first grip is its point");
    // While its grip is dragged the door is drawn where it goes, still in its wall.
    s.start_grip_edit(&[(door, 0)]).unwrap();
    let shown = s.preview(cadcraft_geom::Vec2::new(3000.0, 700.0));
    let moved = shown.iter().find_map(|e| match &e.kind {
        EntityKind::Insert(i) => Some(i.insert),
        _ => None,
    });
    assert!(moved.is_some_and(|p| (p.x - 3000.0).abs() < 1e-6 && p.y.abs() < 1e-6), "slid along its wall: {moved:?}");
    s.cmdline("3000,700").unwrap();
    let (p, _) = at(&s);
    assert!((p.x - 3000.0).abs() < 1e-6 && p.y.abs() < 1e-6, "it stays in its wall: {p:?}");
    // Dragged onto the other wall it goes into it and turns with it; past the end of its wall it stops whole within it.
    s.execute("grip.stretch", &json!({"handle": door.hex(), "index": 0, "to": [6050, 2000]})).unwrap();
    let (p, r) = at(&s);
    assert!((p.x - 6000.0).abs() < 1e-6 && (p.y - 2000.0).abs() < 1e-6, "{p:?}");
    assert!((r - std::f64::consts::FRAC_PI_2).abs() < 1e-6, "{r}");
    s.execute("grip.stretch", &json!({"handle": door.hex(), "index": 0, "to": [6000, 9000]})).unwrap();
    let (p, _) = at(&s);
    assert!(p.y < 4000.0 && p.y > 2000.0, "within its wall: {p:?}");
}

#[test]
fn the_settings_of_the_opening_and_device_commands_are_kept_as_soon_as_they_change() {
    let mut s = metric();
    s.cmdline("openingadd").unwrap();
    for t in ["Type", "Window", "Width", "1500", "Height", "1100", "Sill", "850"] {
        s.cmdline(t).unwrap();
    }
    let o = s.last_used.opening.clone();
    assert_eq!((o.kind, o.size_mm()), (cadcraft_doc::OpeningKind::Window, (1500.0, 1100.0, 850.0)), "nothing placed yet");
    s.cmdline("").unwrap();
    s.cmdline("elecdeviceadd").unwrap();
    for t in ["Type", "switch"] {
        s.cmdline(t).unwrap();
    }
    assert_eq!(s.last_used.device.kind, cadcraft_doc::DeviceKind::Switch, "nothing placed yet");
    s.cmdline("").unwrap();
}

#[test]
fn tab_turns_the_door_being_placed_round_the_ways_it_can_open() {
    let mut s = metric();
    s.cmdline("openingadd").unwrap();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..4 {
        assert!(s.cycle_alignment());
        let o = s.last_used.opening.clone();
        seen.insert((o.flip_side, o.flip_hand));
    }
    assert_eq!(seen.len(), 4, "the four quarters a single door can open to");
    s.cmdline("").unwrap();
    // A casement window turns the same way; a fixed one has nothing to turn.
    s.execute("walladd", &json!({"points": [[0, 0], [6000, 0]], "style": PARTITION})).unwrap();
    let w = h(&s.execute("openingadd", &json!({"type": "window", "style": "casement", "at": [3000, 0]})).unwrap());
    let o = |s: &Session| cadcraft_doc::opening_of(s.doc().unwrap().entity(w).unwrap()).unwrap();
    assert_eq!(o(&s).turns(), (true, true));
    let before = s.doc().unwrap().entity(w).unwrap().kind.clone();
    s.execute("openingedit", &json!({"handle": w.hex(), "flipSide": true})).unwrap();
    assert!(o(&s).flip_side);
    assert_ne!(s.doc().unwrap().entity(w).unwrap().kind, before, "the window is drawn opening to the other side");
    let mut fixed = o(&s);
    fixed.style = cadcraft_doc::OpeningStyle::Fixed;
    assert_eq!(fixed.turns(), (false, false));
}

#[test]
fn a_fire_door_is_counted_apart_said_on_the_plan_when_asked_and_exported() {
    let mut s = metric();
    s.execute("walladd", &json!({"points": [[0, 0], [8000, 0]]})).unwrap();
    let door = |s: &mut Session, x: f64, p: Value| {
        let mut q = json!({"at": [x, 0], "type": "door", "width": 930});
        q.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
        s.execute("openingadd", &q).unwrap()["handle"].clone()
    };
    door(&mut s, 2000.0, json!({}));
    let fire = door(&mut s, 5000.0, json!({"fireRating": 60, "showFire": true}));
    let texts = |s: &Session| {
        let d = s.doc().unwrap();
        d.blocks
            .values()
            .flat_map(|b| b.entities.iter())
            .filter(|e| matches!(&e.kind, cadcraft_doc::EntityKind::Text(t) if t.value == "EI 60"))
            .count()
    };
    assert_eq!(texts(&s), 1);
    let t = s.execute("archtakeoff", &json!({})).unwrap();
    let ratings: Vec<_> = t["openings"].as_array().unwrap().iter().map(|o| o["fire"].as_str().unwrap().to_string()).collect();
    assert_eq!(ratings, ["", "EI 60"], "{t}");
    let ifc = s.doc().unwrap().to_ifc("t").unwrap();
    assert_eq!(ifc.matches("Pset_DoorCommon").count(), 1);
    assert!(ifc.contains("IFCLABEL('EI 60')"));
    assert!(s.execute("openingedit", &json!({"handle": fire, "fireRating": 45})).is_err());
    // A window has no rating: it leaves with the kind.
    s.execute("openingedit", &json!({"handle": fire, "type": "window"})).unwrap();
    assert_eq!(texts(&s), 0);
}

#[test]
fn the_named_thickness_of_a_partition_is_the_one_it_has() {
    let of = |name: &str| cadcraft_doc::standard_wall_styles().into_iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}"));
    for (name, mm) in
        [("Partition 84/48", 84.0), ("Partition 120/70", 120.0), ("Partition 140/90", 140.0), ("Partition 160, two rows of studs", 160.0)]
    {
        let thick: f64 = of(name).components.iter().map(|c| c.thickness).sum();
        assert!((thick - mm).abs() < 1e-9, "{name}: {thick}");
    }
}

/// A height typed is kept when another style is chosen after it, as when it is typed last.
#[test]
fn walladd_keeps_the_height_typed_when_the_style_changes() {
    for options in [["h", "3210", "st", PARTITION], ["st", PARTITION, "h", "3210"]] {
        let mut s = metric();
        for t in [&["walladd"], &options[..], &["0,0", "3000,0", ""]].concat() {
            s.cmdline(t).unwrap();
        }
        let all = walls(&s);
        assert!(!all.is_empty() && all.iter().all(|(_, w)| w.height == 3210.0 && w.style.name == PARTITION), "{options:?}");
    }
}

#[test]
fn an_outer_wall_keeps_its_windows_whatever_meets_it() {
    // Two wings at 120°, partitions along both, and one that starts in the inner corner.
    let (h, k) = (8300.0, 3f64.sqrt() / 2.0);
    let wing = |u: f64, v: f64| [10700.0 + 0.5 * u - k * (v - h), h + k * u + 0.5 * (v - h)];
    let elbow = |y: f64| [10700.0 + (h - y) / 3f64.sqrt(), y];
    let e = 348.0;
    let mut s = Session::new();
    *s.doc_mut().unwrap() = cadcraft_doc::Drawing::new_metric();
    let outer = json!([[-e, h + e], elbow(h + e), wing(6250.0 + e, h + e), wing(6250.0 + e, -e), elbow(-e), [-e, -e]]);
    let wall = s
        .execute("walladd", &json!({"points": outer, "closed": true, "style": "Brick 200 + mineral wool 120 + plasterboard", "justification": "left", "height": 2600}))
        .unwrap()["handle"]
        .as_str()
        .map(|t| cadcraft_doc::Handle::parse_hex(t).unwrap())
        .unwrap();
    let windows: Vec<[f64; 2]> = [1900.0, 5300.0, 8300.0, 12200.0]
        .map(|x| [x, -e])
        .into_iter()
        .chain([1000.0, 2600.0, 4600.0, 8250.0].map(|x| [x, h + e]))
        .chain([1150.0, 2650.0, 4150.0, 5550.0].map(|u| wing(u, h + e)))
        .chain([-2400.0, 2050.0, 4950.0].map(|u| wing(u, -e)))
        .collect();
    for at in &windows {
        s.execute("openingadd", &json!({"at": at, "type": "window", "width": 700})).unwrap();
    }
    let kept = |s: &Session| cadcraft_doc::wall_of(s.doc().unwrap().entity(wall).unwrap()).unwrap().joints;
    assert_eq!(kept(&s).openings.len(), windows.len());
    let mut partition = |a: [f64; 2], b: [f64; 2]| {
        s.execute("walladd", &json!({"points": [a, b], "style": "Partition 98/48", "justification": "center", "height": 2500})).unwrap();
        assert_eq!(kept(&s).openings.len(), windows.len(), "the windows after the partition {a:?} {b:?}");
        assert!(!kept(&s).foreign.is_empty(), "the junctions after the partition {a:?} {b:?}");
    };
    for (a, b) in [
        ([0.0, 3850.0], [6850.0, 3850.0]),
        ([3550.0, 0.0], [3550.0, 3850.0]),
        ([6850.0, 0.0], [6850.0, 3850.0]),
        ([0.0, 4600.0], [2550.0, 4600.0]),
        ([3550.0, 5000.0], [3550.0, h]),
        ([5650.0, 5000.0], [5650.0, h]),
        ([6180.0, 7000.0], [6180.0, h]),
        ([6850.0, 5000.0], [6850.0, h]),
        ([9150.0, 5000.0], [9150.0, h]),
    ] {
        partition(a, b);
    }
    for (a, b) in [
        ((0.0, 3850.0), (6250.0, 3850.0)),
        ((0.0, 0.0), (0.0, 3850.0)),
        ((0.0, 5000.0), (0.0, h)),
        ((3600.0, 3850.0), (3600.0, h)),
        ((4200.0, 0.0), (4200.0, 3850.0)),
        ((4700.0, 6850.0), (4700.0, h)),
    ] {
        partition(wing(a.0, a.1), wing(b.0, b.1));
    }
}
