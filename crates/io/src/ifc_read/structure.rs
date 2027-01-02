//! The columns and the beams: those whose section a CADCraft drawing knows, a rolled steel one named by the file or a concrete one it shows.

use cadcraft_doc::{HvacUnits, Space, StructKind, StructParams};
use cadcraft_geom::Vec2;

use super::shape::{Piece, area};
use super::{Reader, arg, extent, short};

/// How far a side may be from that of the section it is taken for, mm.
const SIDE_MM: f64 = 3.0;
/// The most a beam may go up or down for its length.
const LEVEL_SLOPE: f64 = 0.01;

/// What a piece covers in its own axes: its middle, the way of its x axis, and its two sides.
struct Band {
    middle: Vec2,
    x: Vec2,
    along: f64,
    across: f64,
}

/// The box round `outline`, its sides along `x`.
fn band(outline: &[Vec2], x: Vec2) -> Band {
    let ((x0, x1), (y0, y1)) = (extent(outline, x), extent(outline, x.perp()));
    Band { middle: x * ((x0 + x1) / 2.0) + x.perp() * ((y0 + y1) / 2.0), x, along: x1 - x0, across: y1 - y0 }
}

impl Reader<'_> {
    pub(super) fn read_structure(&mut self) {
        let (mut columns, mut beams) = (0usize, 0usize);
        for (class, kind) in [("IFCCOLUMN", StructKind::Column), ("IFCBEAM", StructKind::Beam)] {
            for id in self.products(&[class]) {
                let count = if kind == StructKind::Column { &mut columns } else { &mut beams };
                *count += 1;
                let tag = format!("{}{count}", kind.tag_prefix());
                if self.add_member(id, kind, tag).is_none() {
                    self.left.members += 1;
                    let pieces = self.body(&self.step().args(id));
                    let storey = self.on.get(&id).copied();
                    pieces.iter().for_each(|p| self.add_outline(&p.outline, storey));
                }
            }
        }
    }

    fn add_member(&mut self, id: u64, kind: StructKind, tag: String) -> Option<()> {
        let a = self.step().args(id);
        let pieces = self.body(&a);
        let [piece] = pieces.as_slice() else { return None };
        let around = super::hull(piece.outline.clone());
        // Along its own axes when they are those of what it covers, else along its longest side.
        let own = self.shapes.placed(arg(&a, 5)).x();
        let edges = around.iter().zip(around.iter().cycle().skip(1)).map(|(a, b)| *b - *a);
        let longest = edges.max_by(|a, b| a.len().total_cmp(&b.len()))?.normalized();
        let round = around.len() > 8;
        let square = own.len() > 0.5 && (round || own.dot(longest).abs().min(own.cross(longest).abs()) < 1e-3);
        let mut at = band(&around, if square { own.normalized() } else { longest });
        if kind == StructKind::Beam && at.across > at.along {
            at = band(&around, at.x.perp());
        }
        let storey = self.on.get(&id).copied();
        let floor = storey.and_then(|s| self.storeys.get(s)).map_or(0.0, |s| s.floor);
        let mm = self.mm;
        let tall = (piece.high - piece.low) * mm;
        // The sides of its section: seen from above for a column, its width and its height for a beam.
        let sides = if kind == StructKind::Column { (at.along * mm, at.across * mm) } else { (at.across * mm, tall) };
        let level = piece.upright || piece.rise.is_some_and(|r| r.abs() < LEVEL_SLOPE);
        let data = StructParams::from_xdata(&self.links.own_data(self.step(), id)).filter(|p| p.kind == kind);
        let (section, turned) = self.section_of(id, sides, piece, data.as_ref(), (kind, level))?;
        let units = HvacUnits::of(&self.d);
        let base = data.unwrap_or_else(|| match kind {
            StructKind::Column => StructParams::column_of(&tag, section.clone(), units),
            StructKind::Beam => StructParams::beam_of(&tag, section.clone(), 1.0, units),
        });
        let mut p = StructParams { section, units, elevation_mm: (piece.low - floor) * mm, ..base };
        let common = self.common("0", storey);
        let middle = at.middle * mm;
        match kind {
            StructKind::Column => {
                if !piece.upright {
                    return None;
                }
                p.height_mm = tall;
                let x = if turned { -at.x.perp() } else { at.x };
                self.d.add_column(&Space::Model, common, p, middle, x.angle()).ok()?;
            }
            StructKind::Beam => {
                let half = at.x * (at.along * mm / 2.0);
                let (a, b) = (middle - half - at.x * p.trim_start_mm, middle + half + at.x * p.trim_end_mm);
                self.d.add_beam(&Space::Model, common, p, a, b).ok()?;
            }
        }
        self.made_members += 1;
        Some(())
    }

    /// The section `id` has, checked against the sides it shows, and whether they are the other way round (a column drawn on its side).
    fn section_of(
        &self,
        id: u64,
        (b, h): (f64, f64),
        piece: &Piece,
        data: Option<&StructParams>,
        (made, level): (StructKind, bool),
    ) -> Option<(String, bool)> {
        if made == StructKind::Beam && !level {
            return None;
        }
        let step = self.step();
        let a = step.args(id);
        let reference = self.links.property(step, id, "Reference");
        let kind = self.links.type_of(id).map(|t| step.args(t)).unwrap_or_default();
        let names =
            [data.map(|d| d.section.as_str()), reference.as_ref().and_then(|v| v.text()), arg(&a, 4).text(), arg(&a, 2).text(), arg(&kind, 2).text()];
        for name in names.into_iter().flatten().flat_map(|n| std::iter::once(n).chain(n.split(':'))) {
            let known = StructParams::column_of("C", short(name, 60), HvacUnits::of(&self.d));
            let Some(s) = known.profile() else { continue };
            let near = |x: f64, y: f64| (x - y).abs() <= SIDE_MM;
            if near(s.b_mm, b) && near(s.h_mm, h) {
                return Some((known.designation(), false));
            }
            if made == StructKind::Column && near(s.b_mm, h) && near(s.h_mm, b) {
                return Some((known.designation(), true));
            }
        }
        // No name we know: a full rectangle or a full circle of concrete is what it shows.
        if !self.links.made_of(step, id, &["concrete", "béton", "beton"]) {
            return None;
        }
        let full = area(&piece.outline) * self.mm * self.mm / (b * h);
        let (w, d) = (b.round(), h.round());
        let shown = if !piece.upright || (piece.holes.is_empty() && full > 0.99) {
            format!("BA {w}x{d}")
        } else if piece.holes.is_empty() && (b - h).abs() <= SIDE_MM && (0.76..=0.8).contains(&full) {
            format!("BA \u{d8}{w}")
        } else {
            return None;
        };
        // A width and a height both under 100 would be read as centimetres.
        (w.max(d) >= 100.0).then_some((shown, false))
    }
}
