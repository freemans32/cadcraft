//! perso-3d (FORK-3D.md): HEIGHTSET, the height of one object, in the drawing or in a storey attached to a building; there the storey's own
//! file is changed, as REFEDIT and REFCLOSE change it (its previous state is kept beside it).

use cadcraft_doc::{Drawing, Entity, EntityKind, EntityStore, Handle, Insert};
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

use super::curves::handle_param;
use super::design::doc_err;
use super::{CommandSpec, bad, reject_unknown_params};
use crate::{Result, Session};

const CMD: &str = "heightset";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Set Height", run).params(
        "{handle, height (mm: the underside of a duct, a pipe, a trunking, a terminal, a unit, a fixture, a piece of furniture, a fitting or a beam, the foot \
         of a column, the middle of a device), storey? (the reference of an attached storey `handle` is in: its file is written, the previous one kept \
         beside it as SAVE names it), alike? (true: also the other objects of its kind there that give no height)} → {handle, height, count, file?}",
    )]
}

/// The height each kind of object keeps, read (`None`: it gives none) or written.
macro_rules! kinds {
    ($d:ident, $h:ident, $e:ident, $to:ident; $($of:path => $set:ident, |$p:ident| $read:expr, |$q:ident, $v:ident| $write:expr;)*) => {
        $(if let Some(mut $q) = $of($e) {
            let now: Option<f64> = { let $p = &$q; $read };
            if let Some($v) = $to {
                $write;
                $q.validate().map_err(doc_err)?;
                $d.$set($h, &$q).map_err(doc_err)?;
            }
            return Ok(Some((stringify!($of), now)));
        })*
    };
}

/// Sets the height of an object, mm, when `to` gives one: its kind and the height it had (`None`: none was given); `None` when it is of a kind that has none.
fn height(d: &mut Drawing, h: Handle, to: Option<f64>) -> Result<Option<(&'static str, Option<f64>)>> {
    let Some(e) = d.entity(h).cloned() else { return Ok(None) };
    let e: &Entity = &e;
    kinds! { d, h, e, to;
        cadcraft_doc::duct_of => regenerate_duct, |p| p.altitude_mm(), |q, v| {
            // A slope keeps its fall.
            q.end_level_mm = q.end_level_mm.map(|end| end + v - q.altitude_mm().unwrap_or(v));
            q.level_mm = Some(v);
        };
        cadcraft_doc::pipe_of => regenerate_pipe, |p| p.level_mm, |q, v| {
            q.end_level_mm = q.end_level_mm.map(|end| end + v - q.level_mm.unwrap_or(v));
            q.level_mm = Some(v);
        };
        cadcraft_doc::trunking_of => regenerate_trunking, |p| p.level_mm, |q, v| {
            q.end_level_mm = q.end_level_mm.map(|end| end + v - q.level_mm.unwrap_or(v));
            q.level_mm = Some(v);
        };
        cadcraft_doc::air_terminal_of => regenerate_air_terminal, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::equipment_of => regenerate_equipment, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::ahu_of => regenerate_ahu, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::sanitary_of => regenerate_sanitary, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::furniture_of => regenerate_furniture, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::accessory_of => regenerate_accessory, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::part_of => regenerate_part, |p| p.bottom_mm, |q, v| q.bottom_mm = Some(v);
        cadcraft_doc::device_of => regenerate_device, |p| Some(p.height_mm), |q, v| q.height_mm = v;
        cadcraft_doc::control_of => regenerate_control, |p| Some(p.height_mm).filter(|v| *v > 0.0), |q, v| q.height_mm = v;
        cadcraft_doc::struct_of => regenerate_struct, |p| Some(p.elevation_mm), |q, v| q.elevation_mm = v;
    }
    Ok(None)
}

/// The height object `h` of `d` gives, mm: `Some(None)` when none was given, `None` when it is of a kind HEIGHTSET doesn't change.
pub fn height_of(d: &Drawing, h: Handle) -> Option<Option<f64>> {
    read(d.entity(h)?).map(|(_, v)| v)
}

/// The kind of an object that has a height, and the height it gives.
fn read(e: &Entity) -> Option<(&'static str, Option<f64>)> {
    let mut one = Drawing::default();
    one.model.push(e.clone());
    height(&mut one, e.handle, None).ok().flatten()
}

/// `h`, and with `alike` the other objects of its kind among `all` that give no height.
fn wanted(all: &EntityStore, h: Handle, alike: bool) -> Result<Vec<Handle>> {
    let e = all.get(h).ok_or_else(|| bad(CMD, "there is no such object"))?;
    let (kind, _) = read(e).ok_or_else(|| bad(CMD, "this object has no height to set"))?;
    let others = all.iter().filter(|x| alike && x.handle != h && read(x) == Some((kind, None))).map(|x| x.handle);
    Ok(std::iter::once(h).chain(others).collect())
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["handle", "height", "storey", "alike"])?;
    let h = handle_param(p, "handle").ok_or_else(|| bad(CMD, "`handle` is required"))?;
    let to = p
        .get("height")
        .and_then(Value::as_f64)
        .filter(|v| (-100_000.0..=1_000_000.0).contains(v))
        .ok_or_else(|| bad(CMD, "`height` is a number of mm from -100000 to 1000000"))?;
    let alike = match p.get("alike") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(CMD, "`alike` is true or false"))?,
    };
    if p.get("storey").is_none_or(Value::is_null) {
        let all = wanted(&s.doc()?.model, h, alike)?;
        let d = s.doc_mut()?;
        for h in &all {
            height(d, *h, Some(to))?;
        }
        return Ok(json!({"handle": h.hex(), "height": to, "count": all.len()}));
    }
    if s.doc()?.refedit.is_some() {
        return Err(bad(CMD, "a block is being edited in place: finish with REFCLOSE first"));
    }
    let reference = handle_param(p, "storey").ok_or_else(|| bad(CMD, "`storey` is the handle of an attached storey's reference"))?;
    let placed = match s.doc()?.entity(reference).map(|e| &e.kind) {
        Some(EntityKind::Insert(i)) => i.clone(),
        _ => return Err(bad(CMD, "`storey` is the handle of an attached storey's reference")),
    };
    let block = s.doc()?.block(&placed.block).ok_or_else(|| bad(CMD, "the storey is not loaded"))?;
    let all = wanted(&block.entities, h, alike)?;
    // Laid as it is in its own drawing while it is changed: an object of a storey in metres could not be drawn again at the building's scale.
    let own = Insert { insert: Vec3::ZERO, scale: Vec3::new(1.0, 1.0, 1.0), rotation: 0.0, ..placed.clone() };
    let place =
        |s: &mut Session, i: Insert| -> Result<()> { s.doc_mut()?.modify_entity(reference, |e| e.kind = EntityKind::Insert(i)).map_err(doc_err) };
    place(s, own)?;
    let done = in_storey(s, &all, reference, to);
    if done.is_err() && s.doc()?.refedit.is_some() {
        s.execute("refclose", &json!({"option": "discard"}))?;
    }
    place(s, placed)?;
    Ok(json!({"handle": h.hex(), "height": to, "count": all.len(), "file": done?}))
}

/// Changes the objects and writes the storey's file: its name.
fn in_storey(s: &mut Session, all: &[Handle], reference: Handle, to: f64) -> Result<Value> {
    let objects: Vec<String> = all.iter().map(|h| h.hex()).collect();
    let r = s.execute("refedit", &json!({"handle": reference.hex(), "objects": objects}))?;
    let copies: Vec<Handle> = r["working"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(Handle::parse_hex).collect();
    let d = s.doc_mut()?;
    for h in &copies {
        height(d, *h, Some(to))?;
    }
    free_names(d, &copies);
    Ok(s.execute("refclose", &json!({"option": "save"}))?["file"].take())
}

/// Gives the generated blocks of `copies` numbers that neither the building nor its storeys use: the storey's file may hold other blocks of the
/// names they got here.
fn free_names(d: &mut Drawing, copies: &[Handle]) {
    let number = |name: &String| name.rsplit('|').next()?.strip_prefix("*U")?.parse::<u64>().ok();
    let mut last = d.blocks.keys().filter_map(number).max().unwrap_or(0);
    for h in copies {
        let Some(EntityKind::Insert(i)) = d.entity(*h).map(|e| &e.kind) else { continue };
        let Some(mut b) = d.blocks.get(&i.block).filter(|_| i.block.starts_with("*U")).map(|b| (**b).clone()) else { continue };
        last = last.saturating_add(1);
        let name = format!("*U{last}");
        b.name.clone_from(&name);
        d.blocks.insert(name.clone(), std::sync::Arc::new(b));
        let named = d.modify_entity(*h, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.block = name;
            }
        });
        debug_assert!(named.is_ok(), "the object was just read");
    }
}
