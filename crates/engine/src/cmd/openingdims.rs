//! OPENINGDIMS: the stacked dimensions of the doors and windows, and their tags. For each straight piece of wall that has openings, one row of
//! dimensions chains the wall piece's parts (the solid parts between the openings, and the openings themselves) and a second row, further out,
//! gives the whole piece; under the width of each opening its height is written, then its sill; each opening also gets its tag (the one of the Architecture quantities: P1, F1…) written beside it.

use cadcraft_doc::{EntityKind, Handle};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::scope::Scope;
use super::{CommandSpec, bad, str_param};
use crate::{Result, Session};

/// Most dimensions one command adds.
const MAX_DIMS: usize = 2000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("openingdims", "Opening Dimensions", run_openingdims).menu(&["Dimension", "Opening Dimensions"]).params(
            "{side?: left|right (the side of the wall the rows are drawn on, default left of the wall's direction), offset? (mm from the wall's face to the first row, default 5.4 times the text), \
             spacing? (mm between the two rows, default 5.4 times the text), tags?: bool (write the tag, the height and the sill of each opening, default true), \
             textHeight? (mm, default 150: of the dimensions, the heights, the sills and the tags), unit?: cm|mm, lang?: fr|en (P/F or D/W), allLevels? (true: the whole building; default: the current level when there is one)} \
             → {dimensions, tags, heights, sills}",
        ),
    ]
}

fn pt(v: Vec2) -> Value {
    json!([v.x, v.y])
}

/// The turn of a text along a line at `angle`, read from the bottom or from the right of the sheet.
fn readable(angle: f64) -> f64 {
    let (sin, cos) = angle.sin_cos();
    if cos < -1e-6 || (cos < 1e-6 && sin < 0.0) { angle + std::f64::consts::PI } else { angle }
}

/// Gives the dimensions a text `height` high (drawing units) above their line and along it, the rest of their style in proportion, whatever that style is.
fn size_dimensions(s: &mut Session, handles: &[Value], height: f64) -> Result<()> {
    let d = s.doc()?;
    let style = handles.first().and_then(|h| Handle::parse_hex(h.as_str()?)).and_then(|h| match &d.entity(h)?.kind {
        EntityKind::Dimension(m) => d.dim_style(&m.style),
        _ => None,
    });
    let Some(own) = style.map(|t| t.text_height).filter(|h| *h > 0.0 && height > 0.0) else { return Ok(()) };
    exec(s, "dimoverride", &json!({"handles": handles, "DIMSCALE": height / own, "DIMTAD": 1, "DIMTIH": 0, "DIMTOH": 0}))?;
    Ok(())
}

fn exec(s: &mut Session, id: &str, params: &Value) -> Result<Value> {
    let kept = s.record_undo;
    s.record_undo = false;
    let r = s.execute(id, params);
    s.record_undo = kept;
    r
}

/// [`exec`] for a command that draws one object, put on the level of `beside`.
fn draw(s: &mut Session, id: &str, params: &Value, beside: Handle) -> Result<Value> {
    let h = exec(s, id, params)?["handle"].take();
    let level = s.doc()?.entity(beside).and_then(|e| cadcraft_doc::level_of(e));
    if let (Some(made), true) = (h.as_str().and_then(Handle::parse_hex), level != s.doc()?.current_level().map(|l| l.name.clone())) {
        s.doc_mut()?.set_level(&[made], &level.unwrap_or_default())?;
    }
    Ok(h)
}

fn number(p: &Value, key: &str, default: f64) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite() && *x >= 0.0 && *x <= 1.0e6)
            .ok_or_else(|| bad("openingdims", format!("`{key}` is a number of mm, 0 or more"))),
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
    let text_h = number(p, "textHeight", 150.0)?;
    // Room for the height and the sill between the rows, and for the tag against the wall.
    let (offset, spacing) = (number(p, "offset", text_h * 5.4)?, number(p, "spacing", text_h * 5.4)?);
    let cm = match str_param(p, "unit").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("cm") => true,
        Some("mm") => false,
        Some(_) => return Err(bad("openingdims", "`unit` is cm or mm")),
    };
    let tags = p.get("tags").and_then(Value::as_bool).unwrap_or(true);
    let scope = Scope::of("openingdims", s, p)?;
    let space = s.space();
    let (chains, tag_at, unit) = {
        let d = s.doc()?;
        let unit = 1.0 / cadcraft_doc::WallUnits::of(d).to_units(1.0);
        let table = d.arch_takeoff(&space, french);
        let tag_at: Vec<(Handle, String)> =
            table.openings.iter().flat_map(|o| o.handles.iter().filter(|h| scope.has(d, **h)).map(|h| (*h, o.tag.clone()))).collect();
        (d.opening_chains(&space).into_iter().filter(|c| scope.has(d, c.wall)).collect::<Vec<_>>(), tag_at, unit)
    };
    // Millimetres to drawing units.
    let u = |mm: f64| mm / unit;
    // The written value of a length given in drawing units: centimetres by default, millimetres on request.
    let show = |len: f64| {
        let v = if cm { len * unit / 10.0 } else { len * unit };
        let t = format!("{:.1}", (v * 10.0).round() / 10.0);
        t.strip_suffix(".0").map_or(t.clone(), str::to_string)
    };
    let (mut dims, mut heights, mut sills) = (Vec::new(), 0usize, 0usize);
    for c in &chains {
        let dir = Vec2::from_angle(c.angle);
        let normal = Vec2::new(-dir.y, dir.x) * side;
        let face = if side > 0.0 { c.left } else { c.right };
        let at = |along: f64, out: f64| c.origin + dir * along + normal * (face + out);
        // The row of the parts, then the whole piece.
        let mut cuts = vec![c.start];
        for o in &c.openings {
            cuts.extend([o.start, o.end]);
        }
        cuts.push(c.end);
        let (row1, row2) = (u(offset), u(offset + spacing));
        for w in cuts.windows(2) {
            if w[1] - w[0] > 1e-6 && dims.len() < MAX_DIMS {
                let r = draw(
                    s,
                    "dimaligned",
                    &json!({"p1": pt(at(w[0], 0.0)), "p2": pt(at(w[1], 0.0)), "at": pt(at((w[0] + w[1]) / 2.0, row1)), "text": show(w[1] - w[0])}),
                    c.wall,
                )?;
                dims.push(r);
            }
        }
        // Under the line, as the text is read: the height of each opening, then its sill (the width is the dimension's own text, over the line).
        if tags {
            let turn = readable(c.angle);
            let under = Vec2::new(turn.sin(), -turn.cos());
            for o in &c.openings {
                let mut write = |text: String, lines: f64| {
                    let at = at((o.start + o.end) / 2.0, row1) + under * (u(text_h) * lines);
                    draw(s, "text", &json!({"at": pt(at), "text": text, "height": u(text_h), "justify": "MC", "rotation": turn.to_degrees()}), c.wall)
                };
                write(show(o.height_mm / unit), 1.0)?;
                heights += 1;
                if o.sill_mm > 0.0 {
                    write(format!("{} {}", if french { "Al." } else { "Sill" }, show(o.sill_mm / unit)), 2.4)?;
                    sills += 1;
                }
            }
        }
        if c.end - c.start > 1e-6 && !c.openings.is_empty() && dims.len() < MAX_DIMS {
            let r = draw(
                s,
                "dimaligned",
                &json!({"p1": pt(at(c.start, 0.0)), "p2": pt(at(c.end, 0.0)), "at": pt(at((c.start + c.end) / 2.0, row2)), "text": show(c.end - c.start)}),
                c.wall,
            )?;
            dims.push(r);
        }
    }
    size_dimensions(s, &dims, u(text_h))?;
    let mut written = 0usize;
    if tags {
        // The tag sits against the wall's face, at the middle of the opening, on the side of the rows.
        let positions: Vec<(Handle, Vec2)> = {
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
                draw(s, "text", &json!({"at": pt(at), "text": tag, "height": u(text_h), "justify": "MC"}), h)?;
                written += 1;
            }
        }
    }
    let n = chains.iter().map(|c| c.openings.len()).sum();
    Ok(scope.told(s, n, json!({"dimensions": dims.len(), "tags": written, "heights": heights, "sills": sills})))
}
