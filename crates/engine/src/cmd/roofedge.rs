//! What finishes the edges of a roof, as the commands take it: the gutters, the fascia boards and the soffit of ROOFADD and ROOFEDIT, and the make of a
//! soffit drawn by itself (SOFFITADD). The sides another roof covers are worked out again when one of the two changes.

use cadcraft_doc::{
    BoardMaterial, GutterMaterial, GutterShape, Gutters, Handle, PipePlaces, RoofParams, RoofTrim, SoffitFinish, SoffitKind, SoffitVent, hex_colour,
    roof_of,
};
use cadcraft_geom::Vec2;
use serde_json::Value;

use super::bad;
use super::design::{doc_err, flag, number, other};
use super::railing::{names_any, word};
use crate::{Result, Session};

/// What a soffit is made of, as the commands take it.
macro_rules! soffit_doc {
    () => {
        "soffitKind? (pvc|wood|aluminium|panels|render), soffitColour? (\"#rrggbb\"), soffitBoard? (mm: the width of a board, 50 to 600), soffitVent? (none|perforated|grille)"
    };
}
pub(super) use soffit_doc;

/// What finishes the edges of a roof, as the commands take it.
macro_rules! trim_doc {
    () => {
        concat!(
            "gutters? (true: along every low edge, with their downpipes), gutterShape? (halfRound|square|moulded|onSlope), gutterMaterial? (zinc|weathered|aluminium|steel|copper|pvc), \
             gutterColour? (\"#rrggbb\"), gutterGirth? (mm: the width of sheet it is bent from; 0: the least that takes the water), pipePlaces? (ends|right|left|three, seen from outside), \
             pipeSize? (mm; 0: the least that takes the water), squarePipes?, castFoot?, pipeFoot? (m above the floor of the storey), \
             boards? (true: fascia and verge boards), boardMaterial? (painted|stained|aluminium|pvc|zinc), boardColour?, boardHeight? (mm), \
             soffit? (true: under the overhang), ",
            super::roofedge::soffit_doc!(),
            ", soffitAcross? (the boards go from the edge to the wall), soffitSloping? (along the slope, not level), soffitVerges? (under the verges too), \
             sides? ([{edge (the side of the outline, from 0), gutter?, board?, soffit? (true, false, or null: as its place on the roof gives it), pipes? ([m from the left end seen from outside], or null: by themselves), pitch? (degrees, on a side a slope starts from; null: that of the roof), overhang? (mm; null: that of the roof)}])"
        )
    };
}
pub(super) use trim_doc;

pub(super) fn colour(cmd: &str, p: &Value, key: &str) -> Result<Option<String>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().and_then(hex_colour).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a colour such as \"#a9b2b6\""))),
    }
}

/// A size where 0 lets the tool choose.
fn size(cmd: &str, p: &Value, key: &str, now: Option<f64>) -> Result<Option<f64>> {
    Ok(number(cmd, p, key)?.map_or(now, |v| (v != 0.0).then_some(v)))
}

/// `now` switched on or off by `key`; a setting among `keys` needs it on.
fn switch<T: Default>(cmd: &str, p: &Value, key: &str, keys: &[&str], now: &mut Option<T>) -> Result<()> {
    match flag(cmd, p, key)? {
        Some(true) => {
            now.get_or_insert_with(T::default);
        }
        Some(false) => *now = None,
        None if now.is_none() && names_any(p, keys) => return Err(bad(cmd, format!("there is nothing to set: add it with `{key}` first"))),
        None => {}
    }
    Ok(())
}

/// What `p` says of the make of a soffit; a new material comes with its colour.
pub(super) fn change_finish(cmd: &str, p: &Value, f: &mut SoffitFinish) -> Result<()> {
    if let Some(k) = word(cmd, p, "soffitKind", SoffitKind::ALL, SoffitKind::parse)?.filter(|k| *k != f.kind) {
        (f.kind, f.colour) = (k, k.usual_colour().into());
        if !k.boards() && f.vent == SoffitVent::Perforated {
            f.vent = SoffitVent::None;
        }
    }
    f.colour = colour(cmd, p, "soffitColour")?.unwrap_or_else(|| f.colour.clone());
    f.board_mm = number(cmd, p, "soffitBoard")?.unwrap_or(f.board_mm);
    f.vent = word(cmd, p, "soffitVent", SoffitVent::ALL, SoffitVent::parse)?.unwrap_or(f.vent);
    Ok(())
}

/// What `p` says of what finishes the edges of roof `r`.
pub(super) fn change_trim(cmd: &str, p: &Value, r: &mut RoofParams) -> Result<()> {
    let edges = r.outline.len();
    let mut t = r.trim.take().unwrap_or_default();
    let gutter_keys =
        ["gutterShape", "gutterMaterial", "gutterColour", "gutterGirth", "pipePlaces", "pipeSize", "squarePipes", "castFoot", "pipeFoot"];
    switch(cmd, p, "gutters", &gutter_keys, &mut t.gutters)?;
    if let Some(g) = &mut t.gutters {
        change_gutters(cmd, p, g)?;
    }
    switch(cmd, p, "boards", &["boardMaterial", "boardColour", "boardHeight"], &mut t.boards)?;
    if let Some(b) = &mut t.boards {
        if let Some(m) = word(cmd, p, "boardMaterial", BoardMaterial::ALL, BoardMaterial::parse)?.filter(|m| *m != b.material) {
            (b.material, b.colour) = (m, m.usual_colour().into());
        }
        b.colour = colour(cmd, p, "boardColour")?.unwrap_or_else(|| b.colour.clone());
        b.height_mm = number(cmd, p, "boardHeight")?.unwrap_or(b.height_mm);
    }
    let soffit_keys = ["soffitKind", "soffitColour", "soffitBoard", "soffitVent", "soffitAcross", "soffitSloping", "soffitVerges"];
    switch(cmd, p, "soffit", &soffit_keys, &mut t.soffit)?;
    if let Some(f) = &mut t.soffit {
        change_finish(cmd, p, &mut f.finish)?;
        f.finish.across = flag(cmd, p, "soffitAcross")?.unwrap_or(f.finish.across);
        f.sloping = flag(cmd, p, "soffitSloping")?.unwrap_or(f.sloping);
        f.verges = flag(cmd, p, "soffitVerges")?.unwrap_or(f.verges);
    }
    change_sides(cmd, p, edges, &mut t)?;
    r.trim = (!t.is_empty()).then_some(t);
    change_slopes(cmd, p, r)
}

/// The slope and the overhang the sides of `r` have of their own; its sides are checked by then.
fn change_slopes(cmd: &str, p: &Value, r: &mut RoofParams) -> Result<()> {
    for q in p.get("sides").and_then(Value::as_array).into_iter().flatten() {
        let Some(edge) = q.get("edge").and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok()) else { continue };
        if q.get("pitch").is_some() {
            let pitch = super::design::pitch(cmd, q, "pitch", &mut r.pitch_unit)?;
            if r.pitch_of(edge).is_none() {
                return Err(other("No slope of the roof starts from that side: it has no pitch of its own."));
            }
            r.set_side(edge, |s| s.pitch_deg = pitch);
        }
        if q.get("overhang").is_some() {
            let overhang = number(cmd, q, "overhang")?;
            r.set_side(edge, |s| s.overhang_mm = overhang);
        }
    }
    Ok(())
}

fn change_gutters(cmd: &str, p: &Value, g: &mut Gutters) -> Result<()> {
    g.shape = word(cmd, p, "gutterShape", GutterShape::ALL, GutterShape::parse)?.unwrap_or(g.shape);
    if let Some(m) = word(cmd, p, "gutterMaterial", GutterMaterial::ALL, GutterMaterial::parse)?.filter(|m| *m != g.material) {
        (g.material, g.colour) = (m, m.usual_colour().into());
    }
    g.colour = colour(cmd, p, "gutterColour")?.unwrap_or_else(|| g.colour.clone());
    g.girth_mm = size(cmd, p, "gutterGirth", g.girth_mm)?;
    g.places = word(cmd, p, "pipePlaces", PipePlaces::ALL, PipePlaces::parse)?.unwrap_or(g.places);
    g.pipe_mm = size(cmd, p, "pipeSize", g.pipe_mm)?;
    g.square_pipes = flag(cmd, p, "squarePipes")?.unwrap_or(g.square_pipes);
    g.shoe = flag(cmd, p, "castFoot")?.unwrap_or(g.shoe);
    g.foot_mm = number(cmd, p, "pipeFoot")?.map_or(g.foot_mm, |m| m * 1000.0);
    Ok(())
}

fn change_sides(cmd: &str, p: &Value, edges: usize, t: &mut RoofTrim) -> Result<()> {
    let list = match p.get("sides") {
        None | Some(Value::Null) => return Ok(()),
        Some(v) => v.as_array().ok_or_else(|| bad(cmd, "`sides` must be a list"))?,
    };
    for q in list {
        let edge = q.get("edge").and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok()).filter(|v| *v < edges);
        let edge = edge.ok_or_else(|| bad(cmd, format!("`edge` is a side of the outline, 0 to {}", edges.saturating_sub(1))))?;
        let side = t.side_mut(edge);
        for (key, now) in [("gutter", &mut side.gutter), ("board", &mut side.board), ("soffit", &mut side.soffit)] {
            if q.get(key).is_some() {
                *now = flag(cmd, q, key)?;
            }
        }
        match q.get("pipes") {
            None => {}
            Some(Value::Null) => side.pipes_mm = None,
            Some(v) => {
                let at = v.as_array().and_then(|a| a.iter().map(|x| x.as_f64().map(|m| m * 1000.0)).collect::<Option<Vec<_>>>());
                side.pipes_mm = Some(at.ok_or_else(|| bad(cmd, "`pipes` is a list of distances in metres"))?);
            }
        }
    }
    Ok(())
}

/// What a new roof takes of the last one: all but what belongs to its own sides, its downpipes down to the ground.
pub(super) fn new_trim(s: &Session, last: &Option<RoofTrim>) -> Option<RoofTrim> {
    let mut t = last.clone()?;
    (t.sides, t.covered) = (Vec::new(), Vec::new());
    if let Some(g) = &mut t.gutters {
        g.foot_mm = s.doc().ok().and_then(|d| d.current_level()).map_or(0.0, |l| -l.elevation_mm.max(0.0));
    }
    Some(t)
}

/// Works out again which sides are under another roof, for the roofs near `touched` and for those that had some: nothing is hung there.
pub(crate) fn fit_neighbours(s: &mut Session, touched: &[Handle]) -> Result<()> {
    struct Near {
        h: Handle,
        r: RoofParams,
        level: Option<String>,
        lo: Vec2,
        hi: Vec2,
    }
    let d = s.doc()?;
    let Some(store) = d.space(&s.space()) else { return Ok(()) };
    let roofs: Vec<Near> = store
        .iter()
        .filter_map(|e| {
            let r = roof_of(e)?;
            let ring = r.eaves_outline().iter().map(|p| d.world_point(e.handle, *p)).collect::<Option<Vec<_>>>()?;
            let (lo, hi) = ring.iter().fold((*ring.first()?, *ring.first()?), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            Some(Near { h: e.handle, r, level: cadcraft_doc::level_of(e), lo, hi })
        })
        .collect();
    let meet = |a: &Near, b: &Near| a.level == b.level && a.lo.x <= b.hi.x && b.lo.x <= a.hi.x && a.lo.y <= b.hi.y && b.lo.y <= a.hi.y;
    let moved: Vec<&Near> = roofs.iter().filter(|r| touched.contains(&r.h)).collect();
    let mut next = Vec::new();
    for a in &roofs {
        let Some(trim) = &a.r.trim else { continue };
        if trim.covered.is_empty() && !moved.iter().any(|m| meet(a, m)) {
            continue;
        }
        let covered: Vec<_> = roofs
            .iter()
            .filter(|b| b.h != a.h && meet(a, b))
            .flat_map(|b| {
                let (from, to) = (a.r.units.mm_per_unit, b.r.units.mm_per_unit);
                a.r.covered_by(&b.r, |p| Some(d.block_point(b.h, d.world_point(a.h, p / from)?)? * to))
            })
            .collect();
        if covered != trim.covered {
            next.push((a.h, RoofParams { trim: Some(RoofTrim { covered, ..trim.clone() }), ..a.r.clone() }));
        }
    }
    for (h, r) in &next {
        s.doc_mut()?.regenerate_roof(*h, r).map_err(doc_err)?;
    }
    Ok(())
}

/// The trim of the first of `hs`, for the next roof.
pub(super) fn remember(s: &mut Session, h: Handle) -> Result<()> {
    let r = s.doc()?.entity(h).and_then(|e| roof_of(e)).ok_or_else(|| other("Select roofs only."))?;
    s.last_used.design.roof_trim = r.trim;
    Ok(())
}
