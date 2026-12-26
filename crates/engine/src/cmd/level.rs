//! Levels (storeys): LEVELADD, LEVELEDIT and LEVELDELETE keep the list of levels of the drawing, LEVELSET puts objects on one, LEVELCURRENT chooses the level
//! the plan shows and the new objects stand on, LEVELVIEW what the plan does with the others, LEVELLIST reads them.

use cadcraft_doc::{Level, OtherLevels};
use serde_json::{Value, json};

use super::design::{doc_err, flag, number, other};
use super::{CommandSpec, bad, str_param};
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("leveladd", "Level", run_add)
            .params("{name, elevation? (mm: the floor above the datum, default the top of the highest level), height? (mm: the storey, default 2800)} → {name, elevation, height}"),
        CommandSpec::new("leveledit", "Edit Level", run_edit)
            .params("{name, rename?, elevation? (mm), height? (mm)} → {name, elevation, height}: objects on a renamed level follow it"),
        CommandSpec::new("leveldelete", "Delete Level", run_delete).params(
            "{name, force? (needed when objects stand on the level: they then stand on none)} → {deleted, objectsFreed}. Destructive: the level is gone from the drawing",
        ),
        CommandSpec::new("levelset", "Set Level", run_set).params("{handles | handle, level (a name; empty puts them on none)} → {changed}"),
        CommandSpec::new("levelcurrent", "Current Level", run_current)
            .noundo()
            .params("{name (empty: no level is current, the plan shows everything)} → {current}: the plan shows that level, and objects drawn next stand on it"),
        CommandSpec::new("levelview", "Other Levels", run_view)
            .noundo()
            .params("{others: dim|hide|show} → {others}: what the plan does with the levels other than the current one"),
        CommandSpec::new("levellist", "List Levels", run_list)
            .noundo()
            .params("{} → {levels: [{name, elevation, height, objects}], current, others}"),
    ]
}

/// The floor of the next level: the top of the highest one, 0 with none.
fn next_floor(s: &Session) -> Result<f64> {
    Ok(s.doc()?.levels().iter().map(|l| l.elevation_mm + l.height_mm).fold(0.0, f64::max))
}

fn level_json(l: &Level) -> Value {
    json!({ "name": l.name, "elevation": l.elevation_mm, "height": l.height_mm })
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "leveladd";
    let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` is required"))?;
    let elevation = match number(CMD, p, "elevation")? {
        Some(v) => v,
        None => next_floor(s)?,
    };
    let height = number(CMD, p, "height")?.unwrap_or(2800.0);
    let l = Level::new(name, elevation, height);
    s.doc_mut()?.add_level(l.clone()).map_err(doc_err)?;
    Ok(level_json(&l))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "leveledit";
    let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` is required"))?;
    let old = s.doc()?.level(name).cloned().ok_or_else(|| other(format!("No level called {name}.")))?;
    let new = Level::new(
        str_param(p, "rename").unwrap_or(&old.name),
        number(CMD, p, "elevation")?.unwrap_or(old.elevation_mm),
        number(CMD, p, "height")?.unwrap_or(old.height_mm),
    );
    s.doc_mut()?.edit_level(name, new.clone()).map_err(doc_err)?;
    Ok(level_json(&new))
}

fn run_delete(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "leveldelete";
    let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` is required"))?;
    let force = flag(CMD, p, "force")?.unwrap_or(false);
    let freed = s.doc_mut()?.delete_level(name, force).map_err(doc_err)?;
    Ok(json!({ "deleted": name, "objectsFreed": freed }))
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "levelset";
    let hs = super::arch::handles_param(CMD, p)?;
    let level = str_param(p, "level").ok_or_else(|| bad(CMD, "`level` is required (a name, or empty for none)"))?;
    s.doc_mut()?.set_level(&hs, level).map_err(doc_err)?;
    Ok(json!({ "changed": hs.len() }))
}

fn run_current(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "levelcurrent";
    let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` is required (empty: no level)"))?.trim().to_string();
    let d = s.doc_mut()?;
    d.level_view.current = if name.is_empty() {
        String::new()
    } else {
        d.level(&name).ok_or_else(|| other(format!("No level called {name}.")))?.name.clone()
    };
    let current = d.level_view.current.clone();
    keep_selectable(s)?;
    Ok(json!({ "current": current }))
}

/// What the plan no longer shows, or fades, does not stay selected.
fn keep_selectable(s: &mut Session) -> Result<()> {
    let kept = crate::select::unlocked(s.doc()?, s.stored_selection());
    s.set_selection(kept);
    Ok(())
}

fn run_view(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "levelview";
    let mode = str_param(p, "others").and_then(OtherLevels::parse).ok_or_else(|| bad(CMD, "`others` is dim, hide or show"))?;
    s.doc_mut()?.level_view.others = mode;
    keep_selectable(s)?;
    Ok(json!({ "others": mode.name() }))
}

fn run_list(s: &mut Session, _: &Value) -> Result<Value> {
    let d = s.doc()?;
    let levels: Vec<Value> = d
        .levels()
        .iter()
        .map(|l| {
            let mut v = level_json(l);
            v["objects"] = json!(d.on_level(&l.name).len());
            v
        })
        .collect();
    Ok(json!({ "levels": levels, "current": d.level_view.current, "others": d.level_view.others.name() }))
}
