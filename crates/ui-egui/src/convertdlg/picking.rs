//! What is chosen in the drawing and in the window follows one another.

use super::auto::ShownRun;
use super::{ConvertDlgState, Row, Tab, colors, refresh, ticked_changed};
use crate::CadApp;
use crate::theme::Tokens;
use cadcraft_doc::EntityKind;
use cadcraft_geom::Vec2;
use serde_json::Value;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Show on the drawing what is ticked: in colours on the automatic tab, selected on the layers and blocks tabs, where the selection is what
/// ticks. (On the runs tab only the runs kept one by one show: [`kept_runs`].)
pub(super) fn highlight(app: &mut CadApp) {
    let (tab, on) = app.convert_dlg.as_ref().map_or((Tab::Auto, false), |st| (st.tab, !st.plain));
    if let Some(st) = app.convert_dlg.as_mut() {
        st.shown_walls.clear();
    }
    colors::show(app, tab == Tab::Auto && on);
    select_ticked(app, matches!(tab, Tab::Layers | Tab::Blocks));
}

/// Select the objects of the ticked layers and blocks on the drawing, or nothing.
pub(super) fn select_ticked(app: &mut CadApp, on: bool) {
    let Some(st) = app.convert_dlg.as_ref() else { return };
    let Ok(d) = app.session.doc() else { return };
    // Each tab shows what it is about: the ticked blocks alone on the blocks tab, the ticked layers elsewhere.
    let blocks = st.tab == Tab::Blocks;
    let ticked = |e: &cadcraft_doc::Entity| {
        if blocks {
            matches!(&e.kind, EntityKind::Insert(i) if {
                let name = cadcraft_engine::converted_block_name(&i.block);
                st.ticked_blocks.contains(&name) && st.picked_blocks.get(&name).is_none_or(|h| h.contains(&e.handle.hex()))
            })
        } else {
            st.ticked.contains(&e.common.layer)
        }
    };
    let handles: Vec<String> = d.model.iter().filter(|e| on && ticked(e)).map(|e| e.handle.hex()).collect();
    let p = if handles.is_empty() { json!({ "clear": true }) } else { json!({ "handles": handles }) };
    let done = app.run("select", p);
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

/// What the user selects on the drawing while the window is open is what gets ticked: the layers of
/// the objects, or on the blocks tab their block names.
pub(super) fn follow_selection(app: &mut CadApp) {
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    let Some(st) = app.convert_dlg.as_mut() else { return };
    if now.is_empty() || now == st.shown || st.tab == Tab::Runs {
        return;
    }
    let Ok(d) = app.session.doc() else { return };
    let picked: Vec<_> = d.model.iter().filter(|e| now.contains(&e.handle)).collect();
    if st.tab == Tab::Blocks {
        let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for e in &picked {
            if let EntityKind::Insert(i) = &e.kind {
                let n = cadcraft_engine::converted_block_name(&i.block);
                if st.blocks.iter().any(|b| b.name == n) {
                    by_name.entry(n).or_default().push(e.handle.hex());
                }
            }
        }
        if by_name.is_empty() {
            st.shown = now;
            return;
        }
        st.ticked_blocks = by_name.keys().cloned().collect();
        st.picked_blocks = by_name;
    } else {
        let layers = picked.iter().map(|e| e.common.layer.clone()).filter(|n| st.rows.iter().any(|r| &r.name == n));
        st.ticked = layers.collect();
    }
    st.shown = now;
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.search, st.only_ducts, st.reveal) = (String::new(), false, true);
    }
    ticked_changed(app);
}

/// A run of the preview on the plan: its axis, its width, drawing units.
struct Listed<'a> {
    key: &'a str,
    layer: &'a str,
    a: Vec2,
    b: Vec2,
    width: f64,
}

fn listed(st: &ConvertDlgState) -> impl Iterator<Item = Listed<'_>> {
    let mm = match st.preview.as_ref().and_then(|v| v["unit"].as_str()) {
        Some("cm") => 10.0,
        Some("m") => 1000.0,
        Some("in") => 25.4,
        Some("ft") => 304.8,
        _ => 1.0,
    };
    let pt = |v: &Value| Some(Vec2::new(v[0].as_f64()?, v[1].as_f64()?));
    st.preview.as_ref().and_then(|v| v["list"].as_array()).into_iter().flatten().filter_map(move |r| {
        Some(Listed { key: r["key"].as_str()?, layer: r["layer"].as_str()?, a: pt(&r["a"])?, b: pt(&r["b"])?, width: r["width"].as_f64()? / mm })
    })
}

/// The runs kept one by one, as the plan colours them: the axis and the width of each.
pub(super) fn kept_runs(st: &ConvertDlgState) -> Vec<(Vec2, Vec2, f64)> {
    let Some(only) = st.only().filter(|k| !k.is_empty()) else { return Vec::new() };
    listed(st).filter(|r| only.contains(r.key)).map(|r| (r.a, r.b, r.width)).collect()
}

/// The box around the runs kept one by one, else around those listed, with a metre or so of what is around them.
pub(super) fn runs_box(st: &ConvertDlgState) -> Option<(Vec2, Vec2)> {
    let mut b = cadcraft_geom::Bounds2::EMPTY;
    let all = st.only().is_none_or(BTreeSet::is_empty);
    for r in listed(st).filter(|r| all || st.only().is_some_and(|k| k.contains(r.key))) {
        b.add(r.a);
        b.add(r.b);
    }
    let around = (b.max.x - b.min.x).max(b.max.y - b.min.y) * 0.2;
    let m = Vec2::new(around, around);
    (!b.is_empty()).then(|| (b.min - m, b.max + m))
}

/// The run under `at`, or within `reach` of its edges: its key and its layer.
fn run_at(st: &ConvertDlgState, at: Vec2, reach: f64) -> Option<(String, String)> {
    listed(st)
        .filter_map(|r| {
            let (along, length) = ((r.b - r.a).normalized(), r.a.dist(r.b));
            let (x, y) = ((at - r.a).dot(along), (at - r.a).dot(Vec2::new(-along.y, along.x)).abs());
            let out = (x - length).max(-x).max(0.0).hypot((y - r.width / 2.0).max(0.0));
            // Of two that cross, the one whose axis is nearer.
            (out <= reach).then_some((out, y, r))
        })
        .min_by(|p, q| p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)))
        .map(|(_, _, r)| (r.key.to_string(), r.layer.to_string()))
}

/// The run under a point on a layer that is not ticked yet.
fn run_on_other_layers(app: &mut CadApp, at: Vec2, reach: f64) -> Option<(String, String)> {
    let mut all = app.convert_dlg.clone()?;
    let gives_runs = |r: &&Row| match r.guess.as_str() {
        "ignore" => false,
        "auto" => r.ducts.is_some_and(|n| n > 0),
        g => r.objects > 0 && !g.contains(':') && r.plan.building().is_none(),
    };
    let others: Vec<Row> =
        all.rows.iter().filter(|r| r.seen() && !is_annotation(&r.name) && !all.ticked.contains(&r.name)).filter(gives_runs).cloned().collect();
    all.ticked = others.iter().map(|r| r.name.clone()).collect();
    (all.kept, all.tab) = (None, Tab::Runs);
    choose_guessed(&mut all);
    if others.is_empty() {
        return None;
    }
    all.preview = app.run("ductconvert", all.params(true)).ok();
    run_at(&all, at, reach)
}

/// Whether the drawing shows a layout, where no run can be clicked.
pub(super) fn on_a_layout(app: &CadApp) -> bool {
    app.session.state().is_ok_and(|s| s.space != cadcraft_doc::Space::Model)
}

/// Says that the runs are on the Model tab; whether its button was clicked.
pub(super) fn to_the_model_tab(ui: &mut egui::Ui) -> bool {
    let warn = Tokens::get().warn;
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(crate::tl!("Runs are clicked on the Model tab of the drawing, not on a layout.")).color(warn));
        ui.button(crate::tl!("Go to the Model tab")).clicked()
    })
    .inner
}

/// A click on the plan at `at` while the runs are chosen one by one: the run under it is kept, alone with those clicked before it; with Shift it
/// is taken back. Whether the click was for the window.
pub(crate) fn plan_click(app: &mut CadApp, at: Vec2, reach: f64, shift: bool) -> bool {
    if app.session.prompting() || app.ui.dialog.as_deref() != Some("ductconvert") {
        return false;
    }
    // On a layout, the window shows the way to the Model tab.
    if on_a_layout(app) {
        return false;
    }
    let Some(st) = app.convert_dlg.as_ref().filter(|st| st.tab == Tab::Runs) else { return false };
    // The drawing was changed since: the runs are read again.
    if app.session.state().is_ok_and(|s| s.revision != st.read) {
        refresh(app);
    }
    let Some(st) = app.convert_dlg.as_ref() else { return false };
    let found = run_at(st, at, reach).or_else(|| run_on_other_layers(app, at, reach));
    let Some(st) = app.convert_dlg.as_mut() else { return false };
    let Some((key, layer)) = found else {
        st.message = Some(crate::tl!("No duct or pipe here: click between the two lines of a duct, or on the line of a pipe.").to_string());
        st.error = true;
        return true;
    };
    st.message = None;
    let new_layer = st.ticked.insert(layer);
    if new_layer {
        choose_guessed(st);
        // The other runs of that layer were not asked for.
        st.kept.get_or_insert_default();
    }
    match (&mut st.kept, shift) {
        (Some(k), true) => {
            k.remove(&key);
        }
        (None, true) => st.edits.entry(key.clone()).or_default().skip = true,
        (_, false) => {
            st.kept.get_or_insert_default().insert(key.clone());
            if let Some(e) = st.edits.get_mut(&key) {
                e.skip = false;
            }
        }
    }
    (st.search, st.focus, st.reveal) = (String::new(), Some(key), true);
    if new_layer || !st.recount() {
        refresh(app);
    }
    true
}

/// A ticked layer whose name says what it holds is converted as that, unless something else was chosen.
fn choose_guessed(st: &mut ConvertDlgState) {
    for r in st.rows.iter().filter(|r| r.guess != "auto" && r.guess != "ignore" && st.ticked.contains(&r.name)) {
        let c = st.choices.entry(r.name.clone()).or_default();
        if c.kind == "auto" {
            c.kind = r.guess.clone();
        }
    }
}

/// Layers that hold annotations, not networks: their parallel lines are not ducts.
pub(super) fn is_annotation(name: &str) -> bool {
    let n = name.to_lowercase();
    ["ifc", "annot", "etiquet", "étiquet", "cote", "texte", "text", "txt", "cartouche", "axe", "hachure", "hatch"].iter().any(|w| n.contains(w))
}

/// Tick every layer that holds ducts and every block the window knows how to convert.
pub(super) fn auto_tick(app: &mut CadApp) {
    if let Some(st) = app.convert_dlg.as_mut() {
        let (unsure, unsure_blocks) = (st.doubtful_layers(&app.convert_store), st.doubtful_blocks(&app.convert_store));
        // Ducts where two-line runs were found; pipes and devices where the layer's name says so (and it holds lines or circles).
        let kept = &app.convert_store;
        st.ticked = st
            .rows
            .iter()
            .filter(|r| {
                // What was chosen for the layer in another drawing comes first.
                if let Some(k) = kept.layer(&r.name) {
                    return k.kind != "ignore" && r.seen();
                }
                !is_annotation(&r.name)
                    && r.seen()
                    && !unsure.contains(&r.name)
                    && match r.guess.as_str() {
                        "ignore" => false,
                        "auto" => r.ducts.is_some_and(|n| n > 0),
                        g if g.starts_with("control:") || g.starts_with("elec:") => r.circles > 0,
                        _ => r.objects > 0,
                    }
            })
            .map(|r| r.name.clone())
            .collect();
        choose_guessed(st);
        st.ticked_blocks = st
            .blocks
            .iter()
            .filter(|r| st.block_choices.get(&r.name).is_some_and(|c| c.kind != "ignore") && !unsure_blocks.contains(&r.name))
            .map(|r| r.name.clone())
            .collect();
        st.picked_blocks.clear();
    }
    ticked_changed(app);
}

/// Shows the walls of one thickness alone: coloured where they are, whatever draws them, with the rest of the plan dimmed, their lines
/// selected, and the plan zoomed to them. The same thickness asked again shows the whole plan as before.
pub(super) fn select_wall_pieces(app: &mut CadApp, group: &Value) {
    let Ok(d) = app.session.doc() else { return };
    let mm = cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let (reach, width) = (500.0 / mm, group["thickness"].as_f64().unwrap_or(0.0) / mm);
    let pt = |v: &Value| Some(Vec2::new(v[0].as_f64()?, v[1].as_f64()?));
    let pieces: Vec<(Vec2, Vec2, &str)> =
        group["pieces"].as_array().into_iter().flatten().filter_map(|p| Some((pt(&p["a"])?, pt(&p["b"])?, p["layer"].as_str()?))).collect();
    let walls: Vec<(Vec2, Vec2, f64)> = pieces.iter().map(|(a, b, _)| (*a, *b, width)).collect();
    if app.convert_dlg.as_ref().is_some_and(|st| st.shown_walls == walls) {
        highlight(app);
        return;
    }
    let mut whole = cadcraft_geom::Bounds2::EMPTY;
    let mut boxes = Vec::new();
    for (a, b, layer) in &pieces {
        let m = Vec2::new(reach, reach);
        let (lo, hi) = (Vec2::new(a.x.min(b.x), a.y.min(b.y)) - m, Vec2::new(a.x.max(b.x), a.y.max(b.y)) + m);
        whole.add(lo);
        whole.add(hi);
        boxes.push((lo, hi, *layer));
    }
    let found: Vec<cadcraft_doc::Handle> = d
        .model
        .iter()
        .filter(|e| e.common.visible)
        .filter(|e| {
            let bb = cadcraft_doc::entity_bounds(d, e, 0);
            boxes.iter().any(|(lo, hi, l)| {
                e.common.layer.eq_ignore_ascii_case(l) && bb.min.x >= lo.x && bb.min.y >= lo.y && bb.max.x <= hi.x && bb.max.y <= hi.y
            })
        })
        .map(|e| e.handle)
        .collect();
    if whole.is_empty() {
        if let Some(st) = app.convert_dlg.as_mut() {
            st.fail(crate::tl!("No wall of this thickness was found on the plan.").to_string());
        }
        return;
    }
    let selection = if found.is_empty() { json!({ "clear": true }) } else { json!({ "handles": found.iter().map(|h| h.hex()).collect::<Vec<_>>() }) };
    let window = json!({ "mode": "window", "p1": [whole.min.x, whole.min.y], "p2": [whole.max.x, whole.max.y] });
    let done = app.run("select", selection).and_then(|_| app.run("zoom", window));
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    app.canvas.tints.set(app.session.active, vec![(Tokens::get().preview[0], found)]);
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.shown, st.shown_walls) = (now, walls);
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

/// Select the lines a run was read from, so it stands out on the drawing: those of its layer within half a metre of it.
pub(super) fn select_run(app: &mut CadApp, (a, b, layer): &ShownRun) {
    let Ok(d) = app.session.doc() else { return };
    let reach = 500.0 / cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let (lo, hi) = ((a[0].min(b[0]) - reach, a[1].min(b[1]) - reach), (a[0].max(b[0]) + reach, a[1].max(b[1]) + reach));
    let handles: Vec<String> = d
        .model
        .iter()
        .filter(|e| e.common.visible && e.common.layer.eq_ignore_ascii_case(layer))
        .filter(|e| {
            let bb = cadcraft_doc::entity_bounds(d, e, 0);
            bb.min.x >= lo.0 && bb.min.y >= lo.1 && bb.max.x <= hi.0 && bb.max.y <= hi.1
        })
        .map(|e| e.handle.hex())
        .collect();
    if handles.is_empty() {
        return;
    }
    let done = app.run("select", json!({ "handles": handles }));
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        // The window's own selection: not a pick to follow.
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}
