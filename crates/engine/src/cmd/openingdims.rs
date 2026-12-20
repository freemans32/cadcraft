//! OPENINGDIMS: the stacked dimensions of the doors and windows, and their tags. For each straight piece of wall that has openings, one row of
//! dimensions chains the wall piece's parts (the solid parts between the openings, and the openings themselves) and a second row, further out,
//! gives the whole piece, and under the width of each opening its height is written; each opening also gets its tag (the one of the Architecture quantities: P1, F1…) written beside it.

use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, str_param};
use crate::{Result, Session};

/// Most dimensions one command adds.
const MAX_DIMS: usize = 2000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("openingdims", "Opening Dimensions", run_openingdims).menu(&["Dimension", "Opening Dimensions"]).params(
            "{side?: left|right (the side of the wall the rows are drawn on, default left of the wall's direction), offset? (mm from the wall's face to the first row, default 700), \
             spacing? (mm between the two rows, default 650), tags?: bool (write the tag of each opening, default true), textHeight? (mm, default 150), lang?: fr|en (P/F or D/W)} \
             → {dimensions, tags, heights}",
        ),
    ]
}

fn pt(v: Vec2) -> Value {
    json!([v.x, v.y])
}

fn exec(s: &mut Session, id: &str, params: &Value) -> Result<Value> {
    let kept = s.record_undo;
    s.record_undo = false;
    let r = s.execute(id, params);
    s.record_undo = kept;
    r
}

fn number(p: &Value, key: &str, default: f64) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|x| x.is_finite() && *x >= 0.0 && *x <= 1.0e6).ok_or_else(|| bad("openingdims", format!("`{key}` is a number of mm, 0 or more"))),
    }
}

fn run_openingdims(s: &mut Session, p: &Value) -> Result<Value> {
    let side = match str_param(p, "side").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("left") => 1.0,
        Some("right") => -1.0,
        Some(_) => return Err(bad("openingdims", "`side` is left or right")),
    };
    let french = match str_param(p, "lang").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("en") => false,
        Some("fr") => true,
        Some(_) => return Err(bad("openingdims", "`lang` is fr or en")),
    };
    let (offset, spacing, text_h) = (number(p, "offset", 700.0)?, number(p, "spacing", 650.0)?, number(p, "textHeight", 150.0)?);
    let cm = match str_param(p, "unit").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("cm") => true,
        Some("mm") => false,
        Some(_) => return Err(bad("openingdims", "`unit` is cm or mm")),
    };
    let tags = p.get("tags").and_then(Value::as_bool).unwrap_or(true);
    let space = s.space();
    let (chains, tag_at, unit) = {
        let d = s.doc()?;
        let unit = 1.0 / cadcraft_doc::WallUnits::of(d).to_units(1.0);
        let table = d.arch_takeoff(&space, french);
        let tag_at: Vec<(cadcraft_doc::Handle, String)> = table.openings.iter().flat_map(|o| o.handles.iter().map(|h| (*h, o.tag.clone()))).collect();
        (d.opening_chains(&space), tag_at, unit)
    };
    // Millimetres to drawing units.
    let u = |mm: f64| mm / unit;
    // The written value of a length given in drawing units: centimetres by default, millimetres on request.
    let show = |len: f64| {
        let v = if cm { len * unit / 10.0 } else { len * unit };
        let t = format!("{:.1}", (v * 10.0).round() / 10.0);
        t.strip_suffix(".0").map_or(t.clone(), str::to_string)
    };
    let (mut dims, mut heights) = (0usize, 0usize);
    for c in &chains {
        let dir = Vec2::from_angle(c.angle);
        let normal = Vec2::new(-dir.y, dir.x) * side;
        let face = if side > 0.0 { c.left } else { c.right };
        let at = |along: f64, out: f64| c.origin + dir * along + normal * (face + out);
        // The row of the parts, then the whole piece.
        let mut cuts = vec![c.start];
        for (a, b, _) in &c.openings {
            cuts.extend([*a, *b]);
        }
        cuts.push(c.end);
        let (row1, row2) = (u(offset), u(offset + spacing));
        for w in cuts.windows(2) {
            if w[1] - w[0] > 1e-6 && dims < MAX_DIMS {
                exec(s, "dimaligned", &json!({"p1": pt(at(w[0], 0.0)), "p2": pt(at(w[1], 0.0)), "at": pt(at((w[0] + w[1]) / 2.0, row1)), "text": show(w[1] - w[0])}))?;
                dims += 1;
            }
        }
        // The height of each opening is written under its width, on the other side of the row's line (the width is the dimension's own text).
        if tags {
            for (a, b, h) in &c.openings {
                let text = show(h / unit);
                exec(s, "text", &json!({"at": pt(at((a + b) / 2.0, row1 + u(text_h) * 1.2)), "text": text, "height": u(text_h), "justify": "MC", "rotation": c.angle.to_degrees()}))?;
                heights += 1;
            }
        }
        if c.end - c.start > 1e-6 && !c.openings.is_empty() && dims < MAX_DIMS {
            exec(s, "dimaligned", &json!({"p1": pt(at(c.start, 0.0)), "p2": pt(at(c.end, 0.0)), "at": pt(at((c.start + c.end) / 2.0, row2)), "text": show(c.end - c.start)}))?;
            dims += 1;
        }
    }
    let mut written = 0usize;
    if tags {
        // The tag sits against the wall's face, at the middle of the opening, on the side of the rows.
        let positions: Vec<(cadcraft_doc::Handle, Vec2)> = {
            let d = s.doc()?;
            tag_at
                .iter()
                .filter_map(|(h, _)| {
                    let (_, hit) = d.opening_host(*h)?;
                    let dir = Vec2::from_angle(hit.angle);
                    let normal = Vec2::new(-dir.y, dir.x) * side;
                    let face = if side > 0.0 { hit.left_mm.abs() } else { hit.right_mm.abs() } / unit;
                    Some((*h, hit.foot + normal * (face + u(text_h))))
                })
                .collect()
        };
        for (h, at) in positions {
            if let Some((_, tag)) = tag_at.iter().find(|(x, _)| *x == h) {
                exec(s, "text", &json!({"at": pt(at), "text": tag, "height": u(text_h), "justify": "MC"}))?;
                written += 1;
            }
        }
    }
    Ok(json!({"dimensions": dims, "tags": written, "heights": heights}))
}
