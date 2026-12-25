//! SLABSTYLEEDIT: the slab styles of the drawing, layers from the top down, and the slabs that use one following its changes.

use cadcraft_doc::{Drawing, Handle, SlabParams, WallStyle, slab_of};
use serde_json::{Value, json};

use super::super::{CommandSpec, bad, str_param};
use super::other;
use crate::{Result, Session};

const CMD: &str = "slabstyleedit";

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Slab Styles", run).params(
        "{} → {styles} | {name, description?, components?: [{name, thickness (mm), pattern?, patternScale?, patternAngle?, color?, priority?, \
         function?: structure|insulation|finish|membrane|airGap}, the top of the slab first], copyFrom?} → {style, regenerated, kept} | {delete: name} | \
         {name, rename: newName}. `u`: W/(m².K) of a floor and of a roof, null when the material of a layer is not known",
    )
}

/// Slab style `name`, of the drawing or supplied.
pub(super) fn named(d: &Drawing, name: &str) -> Result<WallStyle> {
    let n = name.trim();
    let found = d.available_slab_styles().into_iter().find(|s| s.name.eq_ignore_ascii_case(n));
    found.ok_or_else(|| other(format!("Cannot find slab style \"{n}\".")))
}

/// Keeps a style that a slab took in the drawing, so that it can be changed.
pub(super) fn keep(d: &mut Drawing, style: Option<&WallStyle>) {
    if let Some(st) = style
        && d.slab_style(&st.name).is_none()
    {
        d.slab_styles.push(st.clone());
    }
}

fn value(st: &WallStyle, supplied: bool) -> Value {
    let mut v = serde_json::to_value(st).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        // Those of a wall.
        o.remove("defaultHeight");
        o.insert("standard".into(), json!(supplied));
        o.insert("thickness".into(), json!(st.thickness()));
        let u = |k| cadcraft_doc::slab_style_u(st, k, false);
        o.insert("u".into(), json!({ "floor": u(cadcraft_doc::SlabKind::Floor), "roof": u(cadcraft_doc::SlabKind::Roof) }));
    }
    v
}

fn list(s: &Session) -> Result<Value> {
    let d = s.doc()?;
    Ok(json!({ "styles": d.available_slab_styles().iter().map(|st| value(st, d.slab_style(&st.name).is_none())).collect::<Vec<_>>() }))
}

/// Gives the slabs of style `name` the style `new`: how many were redrawn, and how many kept theirs.
fn update(d: &mut Drawing, name: &str, new: &WallStyle) -> (usize, usize) {
    let spaces = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities));
    let used: Vec<(Handle, SlabParams)> = spaces
        .flat_map(|st| st.iter())
        .filter_map(|e| slab_of(e).filter(|p| p.style.as_ref().is_some_and(|s| s.name.eq_ignore_ascii_case(name))).map(|p| (e.handle, p)))
        .collect();
    let (mut done, mut kept) = (0, 0);
    for (h, mut p) in used {
        p.set_style(Some(new.clone()));
        match d.regenerate_slab(h, &p) {
            Ok(()) => done += 1,
            Err(_) => kept += 1,
        }
    }
    (done, kept)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(name) = str_param(p, "delete") {
        let d = s.doc_mut()?;
        if d.slab_style(name).is_none() {
            return Err(other(format!("The drawing has no slab style \"{}\" (standard styles can't be deleted).", name.trim())));
        }
        // The slabs keep their own copy.
        d.slab_styles.retain(|o| !o.name.eq_ignore_ascii_case(name.trim()));
        return list(s);
    }
    let Some(name) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) else { return list(s) };
    let d = s.doc()?;
    let known = named(d, name).ok();
    let mut st = match (known.clone(), str_param(p, "copyFrom")) {
        (Some(_), Some(_)) => return Err(bad(CMD, format!("a slab style named \"{name}\" already exists: `copyFrom` makes a new one"))),
        (Some(st), None) => st,
        (None, Some(from)) => WallStyle { name: name.to_string(), ..named(d, from)? },
        (None, None) if p.get("components").is_some() => {
            WallStyle { name: name.to_string(), description: String::new(), components: Vec::new(), default_height: 2500.0, glazed_above_mm: None }
        }
        (None, None) => return Err(other(format!("Cannot find slab style \"{name}\"; give `components` or `copyFrom` to create it."))),
    };
    if let Some(to) = str_param(p, "rename").map(str::trim) {
        if d.slab_style(name).is_none() {
            return Err(other(format!("The drawing has no slab style \"{name}\".")));
        }
        if !to.eq_ignore_ascii_case(name) && named(d, to).is_ok() {
            return Err(other(format!("A slab style named \"{to}\" already exists.")));
        }
        st.name = to.to_string();
    }
    if let Some(t) = str_param(p, "description") {
        st.description = t.to_string();
    }
    if let Some(c) = super::super::arch::components_param(CMD, p)? {
        st.components = c;
    }
    st.validate().map_err(|e| bad(CMD, e.to_string()))?;
    if !(10.0..=cadcraft_doc::MAX_SLAB_MM).contains(&st.thickness()) {
        return Err(bad(CMD, format!("the layers of a slab add up to 10 to {} mm", cadcraft_doc::MAX_SLAB_MM)));
    }
    if known.as_ref() == Some(&st) {
        // Only a name: the style as it is, nothing changed.
        return Ok(json!({ "style": value(&st, d.slab_style(name).is_none()), "regenerated": 0, "kept": 0 }));
    }
    let d = s.doc_mut()?;
    match d.slab_styles.iter_mut().find(|o| o.name.eq_ignore_ascii_case(name)) {
        Some(o) => *o = st.clone(),
        None => d.slab_styles.push(st.clone()),
    }
    let (regenerated, kept) = update(d, name, &st);
    Ok(json!({ "style": value(&st, false), "regenerated": regenerated, "kept": kept }))
}
