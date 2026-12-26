//! A false ceiling and the height under the ceiling of the rooms below stay the same: the last of the two that is changed wins, in the same Undo.

use cadcraft_doc::{CEILING_HEIGHT_RANGE_M, Handle, HeightSource, SpaceParams, ceiling_of};
use cadcraft_geom::Vec2;

use super::design::doc_err;
use crate::{Result, Session};

/// The height of a room someone chose: typed, or written on the plan. One supposed, or read on the walls or a ceiling, is not a choice.
fn chosen(p: &SpaceParams) -> Option<f64> {
    p.options.ceiling_height_m.filter(|_| matches!(p.options.height_source, HeightSource::Typed | HeightSource::Text))
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}

/// The height (m) chosen for the rooms a ceiling drawn on `outline` would cover, when they all have the same.
pub(super) fn chosen_under(s: &Session, outline: &[Vec2]) -> Result<Option<f64>> {
    let d = s.doc()?;
    let level = d.current_level().map(|l| l.name.as_str());
    let mut heights = d.model.iter().filter(|e| cadcraft_doc::taken_on(level, e)).filter_map(|e| {
        let (p, world) = d.space_outline(e.handle)?;
        cadcraft_geom::point_in_polygon(outline, cadcraft_doc::middle_of(&world)?).then(|| chosen(&p))
    });
    let Some(Some(first)) = heights.next() else { return Ok(None) };
    Ok(heights.all(|h| h.is_some_and(|h| same(h, first))).then_some(first))
}

/// The rooms under false ceiling `ceiling` take its height. Returns what to say of it.
pub(super) fn rooms_follow(s: &mut Session, ceiling: Handle) -> Result<Vec<String>> {
    let d = s.doc()?;
    let Some(c) = d.entity(ceiling).and_then(|e| ceiling_of(e)) else { return Ok(Vec::new()) };
    let h = c.elevation_mm / 1000.0;
    let mut rooms = d.rooms_under(ceiling);
    rooms.retain(|(_, p)| !p.options.ceiling_height_m.is_some_and(|x| same(x, h)));
    if rooms.is_empty() {
        return Ok(Vec::new());
    }
    if !(CEILING_HEIGHT_RANGE_M.0..=CEILING_HEIGHT_RANGE_M.1).contains(&h) {
        return Ok(vec![format!("False ceiling {}: {h:.2} m is not the height of a room, the rooms below keep theirs.", c.name)]);
    }
    let doc = s.doc_mut()?;
    for (r, p) in &mut rooms {
        (p.options.ceiling_height_m, p.options.height_source) = (Some(h), HeightSource::Ceiling);
        doc.regenerate_space(*r, p).map_err(doc_err)?;
    }
    Ok(vec![format!("{} room(s) under false ceiling {} take its height: {h:.2} m.", rooms.len(), c.name)])
}

/// The false ceilings over rooms `spaces`, whose height was just changed, take it; one that also covers a room of another height stays where it
/// is. Returns what to say of it.
pub(super) fn ceilings_follow(s: &mut Session, spaces: &[Handle]) -> Result<Vec<String>> {
    let (mut said, mut seen) = (Vec::new(), Vec::new());
    for room in spaces {
        let d = s.doc()?;
        let Some(h) = d.entity(*room).and_then(|e| cadcraft_doc::space_of(e)).and_then(|p| chosen(&p)) else { continue };
        let Some((ceiling, mut c)) = d.ceiling_of_room(*room).filter(|c| !seen.contains(&c.0)) else { continue };
        seen.push(ceiling);
        if same(c.elevation_mm / 1000.0, h) {
            continue;
        }
        let below = d.rooms_under(ceiling);
        if below.iter().all(|(_, p)| p.options.ceiling_height_m.is_some_and(|x| same(x, h))) {
            c.elevation_mm = h * 1000.0;
            s.doc_mut()?.regenerate_ceiling(ceiling, &c).map_err(doc_err)?;
            said.push(format!("False ceiling {} goes to {h:.2} m with its room.", c.name));
        } else {
            said.push(format!(
                "False ceiling {} stays at {:.2} m: it covers {} rooms, and they do not all have the height {h:.2} m.",
                c.name,
                c.elevation_mm / 1000.0,
                below.len()
            ));
        }
    }
    Ok(said)
}
