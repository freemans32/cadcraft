//! The contents of a dimension's anonymous `*D` block: the dimension's graphics as plain objects.

use cadcraft_doc::{Common, Dimension, Line, Lineweight, LwPolyline, MText, Solid};
use cadcraft_geom::{Mat4, PolyVertex, Vec3};

use super::{Color, Drawing, Entity, EntityKind, Handle, LineRole, Vec2, dim_draw::styled_dimension};

/// Anonymous dimension blocks (`*D1`…) with the rendered geometry, as consumers expect.
///
/// The entities of the block of dimension `dm` on layer `layer`, with handle 0, measured as in
/// paper space (`paper`) or model space. The DXF/DWG writer makes the blocks of a saved file
/// with it.
pub fn dim_block_entities(d: &Drawing, dm: &Dimension, layer: &str, paper: bool) -> Vec<Entity> {
    // The dimension as drawn: its overrides, DIMSCALE (0 = the drawing's) and text font.
    let style = d.dim_style(&dm.style).cloned().unwrap_or_default().with_overrides(&dm.overrides);
    // DXF and DWG reopen with filled glyphs even when this view has TEXTFILL off.
    let g = styled_dimension(d, dm, style.clone(), paper, true);
    let mut out = Vec::new();
    // Each part in its style colour (DIMCLRD, DIMCLRE, DIMCLRT), ByBlock when the style says so,
    // as AutoCAD writes them: readers that draw the block drew every part ByBlock, i.e. in the
    // dimension's own colour (#1052).
    let in_color = |color: Color| Common { layer: layer.into(), color, ..Common::default() };
    let (dim_c, ext_c, text_c) = (in_color(style.dim_line_color), in_color(style.ext_line_color), in_color(style.text_color));
    let line_entities = |i: usize, l: &[Vec2]| -> Vec<Entity> {
        let mut c = match g.line_roles.get(i) {
            Some(LineRole::Ext) => ext_c.clone(),
            _ => dim_c.clone(),
        };
        // Lineweight and linetype ByBlock stay ByBlock, as the colours do.
        (c.lineweight, c.linetype) = g.line_pen(d, &style, i, (Lineweight::ByBlock, "ByBlock"));
        let entity = |kind: EntityKind| Entity { handle: Handle(0), common: c.clone(), kind };
        match l {
            // A run of several pieces (an arc, an open arrowhead) is one polyline whose linetype
            // runs along the whole of it, as it is drawn: a LINE for each piece would start the
            // pattern anew. Drawing the block finds where the text's background goes by the
            // text's marks among them (`starts_text_marks`).
            [_, _, _, ..] => vec![entity(EntityKind::LwPolyline(LwPolyline {
                vertices: l.iter().map(|p| PolyVertex::new(*p)).collect(),
                closed: false,
                const_width: 0.0,
                elevation: 0.0,
                plinegen: true,
            }))],
            _ => l
                .windows(2)
                .filter_map(|seg| match seg {
                    [a, b] => Some(entity(EntityKind::Line(Line { a: a.to3(0.0), b: b.to3(0.0) }))),
                    _ => None,
                })
                .collect(),
        }
    };
    // The text's marks (arc length symbol, DIMINSPECT frame) go after the text background.
    for (i, l) in g.lines.iter().enumerate().filter(|(i, _)| !g.text_marks.contains(i)) {
        out.extend(line_entities(i, l));
    }
    for t in &g.fills {
        if let [a, b, cc] = t.as_slice() {
            out.push(Entity {
                handle: Handle(0),
                common: dim_c.clone(),
                kind: EntityKind::Solid(Solid { corners: [a.to3(0.0), b.to3(0.0), cc.to3(0.0), cc.to3(0.0)] }),
            });
        }
    }
    // DIMTFILL 2: the text background in DIMTFILLCLR, under the text and its marks (SOLID
    // corners go 1, 2, 4, 3).
    if style.text_fill == 2
        && let [p0, p1, p2, p3] = g.text_fill.as_slice()
    {
        out.push(Entity {
            handle: Handle(0),
            common: in_color(style.text_fill_color),
            kind: EntityKind::Solid(Solid { corners: [p0.to3(0.0), p1.to3(0.0), p3.to3(0.0), p2.to3(0.0)] }),
        });
    }
    for (i, l) in g.lines.iter().enumerate().filter(|(i, _)| g.text_marks.contains(i)) {
        out.extend(line_entities(i, l));
    }
    // The text, and the part after `\X` below the dimension line as a second MTEXT, as AutoCAD
    // writes it (#1055).
    // Both keep their formatting codes (#2854), so each looks as the dimension draws it.
    let above = (!g.value.is_empty()).then(|| (g.mtext_contents(), g.text_pos));
    for (contents, at) in above.into_iter().chain(g.below_contents()) {
        out.push(Entity {
            handle: Handle(0),
            common: text_c.clone(),
            kind: EntityKind::MText(MText {
                insert: at.to3(0.0),
                height: g.text_height,
                width: 0.0,
                attach: 5,
                rotation: g.text_angle,
                style: style.text_style.clone(),
                contents,
                line_spacing: 1.0,
                line_spacing_exact: false,
                columns: None,
                background: None,
            }),
        });
    }
    out
}

/// Whether a dimension's normal leans off the vertical: its points, in world coordinates, lie in a plane that is not the plan.
pub fn leaning(n: Vec3) -> bool {
    n.is_finite() && n.len() > 1e-12 && n.x.hypot(n.y) > 1e-3 * n.len()
}

/// The world point `p` as the plane of normal `n` holds it (x and y along the plane, z along the normal): the other way round of [`Mat4::ocs`].
fn in_plane(m: &Mat4, p: Vec3) -> Vec3 {
    let col = |c: usize| Vec3::new(m.m[0][c], m.m[1][c], m.m[2][c]);
    Vec3::new(col(0).dot(p), col(1).dot(p), col(2).dot(p))
}

/// `dm`, whose points are world coordinates, with its points taken into the plane of normal `n`: what the geometry, the measurement and the text
/// position of a dimension standing in that plane are worked out from.
pub fn dimension_in_plane(dm: &Dimension, n: Vec3) -> Dimension {
    let m = Mat4::ocs(n);
    let mut out = dm.clone();
    for p in [&mut out.defpt, &mut out.text_mid, &mut out.p13, &mut out.p14, &mut out.p15, &mut out.p16] {
        if p.is_finite() {
            *p = in_plane(&m, *p);
        }
    }
    out
}

/// [`dim_block_entities`] for a dimension standing in the plane of normal `n` (world points): the block is worked out in the plane and its
/// objects put back in the world. The text is placed by its centre; its turn is the one it has in the plane.
pub fn dim_block_entities_in(d: &Drawing, dm: &Dimension, layer: &str, paper: bool, n: Vec3) -> Vec<Entity> {
    if !leaning(n) {
        return dim_block_entities(d, dm, layer, paper);
    }
    let m = Mat4::ocs(n);
    let mut out = dim_block_entities(d, &dimension_in_plane(dm, n), layer, paper);
    for e in &mut out {
        match &mut e.kind {
            EntityKind::Line(l) => (l.a, l.b) = (m.apply(l.a), m.apply(l.b)),
            EntityKind::Solid(s) => s.corners = s.corners.map(|c| m.apply(c)),
            EntityKind::MText(t) => t.insert = m.apply(t.insert),
            _ => {}
        }
    }
    out
}
