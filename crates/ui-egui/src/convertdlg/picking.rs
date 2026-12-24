//! What is chosen in the drawing and in the window follows one another.

use super::auto::ShownRun;
use super::{Tab, colors, ticked_changed};
use crate::CadApp;
use cadcraft_doc::EntityKind;
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;

/// Show on the drawing what is ticked: in colours on the automatic tab, selected on the others, where the selection is what ticks.
pub(super) fn highlight(app: &mut CadApp) {
    let (auto, on) = app.convert_dlg.as_ref().map_or((false, false), |st| (st.tab == Tab::Auto, !st.plain));
    colors::show(app, auto && on);
    select_ticked(app, !auto);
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
    if now.is_empty() || now == st.shown {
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
        if st.tab == Tab::Runs {
            st.ticked.extend(layers);
        } else {
            st.ticked = layers.collect();
        }
    }
    let centres: Vec<(f64, f64)> = picked
        .iter()
        .map(|e| {
            let b = cadcraft_doc::entity_bounds(d, e, 0);
            ((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0)
        })
        .collect();
    st.shown = now;
    if let Some(st) = app.convert_dlg.as_mut() {
        (st.search, st.only_ducts, st.reveal) = (String::new(), false, true);
    }
    ticked_changed(app);
    // The run nearest the picked object, in the list of runs.
    let Some(st) = app.convert_dlg.as_mut() else { return };
    let per_unit = match st.preview.as_ref().and_then(|v| v["unit"].as_str()) {
        Some("cm") => 10.0,
        Some("m") => 1000.0,
        Some("in") => 25.4,
        Some("ft") => 304.8,
        _ => 1.0,
    };
    let reach = 1000.0 / per_unit;
    let mut best: Option<(f64, String)> = None;
    for r in st.preview.as_ref().and_then(|v| v["list"].as_array()).into_iter().flatten() {
        let pt = |k: &str| Some((r[k][0].as_f64()?, r[k][1].as_f64()?));
        let (Some(a), Some(b), Some(key)) = (pt("a"), pt("b"), r["key"].as_str()) else { continue };
        for c in &centres {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((c.0 - a.0) * dx + (c.1 - a.1) * dy) / (dx * dx + dy * dy).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let dist = (c.0 - a.0 - dx * t).hypot(c.1 - a.1 - dy * t);
            if dist <= reach && best.as_ref().is_none_or(|x| dist < x.0) {
                best = Some((dist, key.to_string()));
            }
        }
    }
    if let Some((_, key)) = best {
        (st.focus, st.reveal) = (Some(key), true);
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
        for r in st.rows.iter().filter(|r| r.guess != "auto" && r.guess != "ignore" && st.ticked.contains(&r.name)) {
            let c = st.choices.entry(r.name.clone()).or_default();
            if c.kind == "auto" {
                c.kind = r.guess.clone();
            }
        }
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

/// Select the lines a run was read from, so it stands out on the drawing: those of its layer within half a metre of it.
/// Selects the lines the wall pieces of a thickness were found from, and zooms to them.
pub(super) fn select_wall_pieces(app: &mut CadApp, pieces: &[Value]) {
    let Ok(d) = app.session.doc() else { return };
    let reach = 500.0 / cadcraft_doc::HvacUnits::of(d).mm_per_unit;
    let boxes: Vec<(f64, f64, f64, f64, String)> = pieces
        .iter()
        .filter_map(|p| {
            let (a, b) = (&p["a"], &p["b"]);
            let (ax, ay, bx, by) = (a[0].as_f64()?, a[1].as_f64()?, b[0].as_f64()?, b[1].as_f64()?);
            Some((ax.min(bx) - reach, ay.min(by) - reach, ax.max(bx) + reach, ay.max(by) + reach, p["layer"].as_str()?.to_string()))
        })
        .collect();
    let handles: Vec<String> = d
        .model
        .iter()
        .filter(|e| e.common.visible)
        .filter(|e| {
            let bb = cadcraft_doc::entity_bounds(d, e, 0);
            boxes.iter().any(|(x0, y0, x1, y1, l)| {
                e.common.layer.eq_ignore_ascii_case(l) && bb.min.x >= *x0 && bb.min.y >= *y0 && bb.max.x <= *x1 && bb.max.y <= *y1
            })
        })
        .map(|e| e.handle.hex())
        .collect();
    if handles.is_empty() {
        return;
    }
    let done = app.run("select", json!({ "handles": handles })).and_then(|_| app.run("zoom", json!({ "mode": "object" })));
    let now: std::collections::HashSet<_> = app.session.selection().into_iter().collect();
    if let Some(st) = app.convert_dlg.as_mut() {
        st.shown = now;
        if let Err(e) = done {
            st.fail(e);
        }
    }
}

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
