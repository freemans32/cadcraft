//! A pergola with tilting blades in plan: a frame on posts, its roof made of parallel blades that turn. Like the other plan objects it is a block reference
//! to an anonymous block, its data travelling as extended data of its own registered application.

use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::part::line;
use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, LwPolyline, RawTag, Result};

/// The registered application name and format of a pergola's data.
pub const PERGOLA_APP: &str = "CADCRAFT_PERGOLA";
const PERGOLA_FORMAT: &str = "PERGOLA1";
/// The layer of a pergola.
pub const PERGOLA_LAYER: &str = "A-PERG";
/// The longest blade between two beams, mm: a wider pergola is cut in equal bays.
const MAX_BLADE_MM: f64 = 4500.0;
/// The thickness of a blade, mm: what is seen of it when it stands upright.
const BLADE_THICK_MM: f64 = 30.0;

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

/// The pergola. Its origin is a corner on the side of the building: its width runs along +x, its depth along +y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PergolaParams {
    pub name: String,
    /// Along the building, and away from it, mm.
    pub width_mm: f64,
    pub depth_mm: f64,
    /// The top of the frame above the floor, and the height of the frame itself, mm.
    pub height_mm: f64,
    pub beam_mm: f64,
    /// The side of its square posts, mm; the beams are as wide.
    pub post_mm: f64,
    /// The width of a blade, mm, and how far it is turned: 0 closed, 90 upright.
    pub blade_mm: f64,
    pub blade_deg: f64,
    /// Fixed to the building: no posts on that side.
    #[serde(default)]
    pub attached: bool,
    /// The floor it stands on, mm.
    #[serde(default)]
    pub elevation_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

/// What a pergola is made of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PergolaQuantity {
    pub name: String,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub area_m2: f64,
    pub posts: usize,
    /// The length of the beams (m), the blades and their total length (m).
    pub beam_m: f64,
    pub blades: usize,
    pub blade_m: f64,
}

impl PergolaParams {
    /// A free-standing pergola 2.5 m high, its blades of 200 mm half open.
    pub fn new(name: &str, width_mm: f64, depth_mm: f64, units: HvacUnits) -> PergolaParams {
        PergolaParams {
            name: name.trim().to_string(),
            width_mm,
            depth_mm,
            height_mm: 2500.0,
            beam_mm: 220.0,
            post_mm: 120.0,
            blade_mm: 200.0,
            blade_deg: 45.0,
            attached: false,
            elevation_mm: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("pergola", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(self.width_mm, 1000.0, 30_000.0) && ok(self.depth_mm, 1000.0, 10_000.0)) {
            return Err(invalid("A pergola is 1000 to 30000 mm wide and 1000 to 10000 mm deep."));
        }
        if !(ok(self.height_mm, 1800.0, 6000.0) && ok(self.beam_mm, 80.0, 600.0) && ok(self.post_mm, 50.0, 400.0)) {
            return Err(invalid("A pergola is 1800 to 6000 mm high, with a frame 80 to 600 mm high and posts of 50 to 400 mm."));
        }
        if !(ok(self.blade_mm, 60.0, 400.0) && ok(self.blade_deg, 0.0, 135.0)) {
            return Err(invalid("The blades of a pergola are 60 to 400 mm wide and turn from 0 to 135 degrees."));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("A pergola's elevation is not a usable number."));
        }
        Ok(())
    }

    /// The bays the width is cut in, so that no blade is too long.
    pub fn bays(&self) -> usize {
        ((self.width_mm / MAX_BLADE_MM).ceil() as usize).clamp(1, 10)
    }

    /// The middles of the posts, mm: at each end of a bay, on the far side, and on the building's side when it stands free.
    pub fn posts(&self) -> Vec<Vec2> {
        let (n, half) = (self.bays(), self.post_mm / 2.0);
        let far = self.depth_mm - half;
        let rows = if self.attached { vec![far] } else { vec![half, far] };
        let xs = (0..=n).map(|k| half + (self.width_mm - self.post_mm) * k as f64 / n as f64);
        xs.flat_map(|x| rows.iter().map(move |y| Vec2::new(x, *y))).collect()
    }

    /// Where the blades of each bay start and stop along x, mm: between the inner faces of its beams.
    pub fn blade_spans(&self) -> Vec<(f64, f64)> {
        let (n, step) = (self.bays(), (self.width_mm - self.post_mm) / self.bays() as f64);
        (0..n).map(|k| (step * k as f64 + self.post_mm, step * (k + 1) as f64)).collect()
    }

    /// The axes the blades turn about, along y, mm: as many as fill the frame.
    pub fn blade_axes(&self) -> Vec<f64> {
        let room = self.depth_mm - 2.0 * self.post_mm;
        let n = ((room / self.blade_mm).round() as usize).max(1);
        (0..n).map(|k| self.post_mm + room * (k as f64 + 0.5) / n as f64).collect()
    }

    /// How far apart the axes of two blades are, mm.
    pub fn blade_step_mm(&self) -> f64 {
        (self.depth_mm - 2.0 * self.post_mm) / self.blade_axes().len() as f64
    }

    /// The width the blades are made, mm: the one asked, or a little more so that each reaches the next when they are closed.
    pub fn blade_width_mm(&self) -> f64 {
        self.blade_mm.max(self.blade_step_mm())
    }

    pub fn count(&self) -> PergolaQuantity {
        let (spans, axes, bays) = (self.blade_spans(), self.blade_axes().len(), self.bays() as f64);
        let across: f64 = spans.iter().map(|(a, b)| b - a).sum();
        PergolaQuantity {
            name: self.name.clone(),
            width_mm: self.width_mm,
            depth_mm: self.depth_mm,
            area_m2: self.width_mm * self.depth_mm / 1.0e6,
            posts: self.posts().len(),
            // Those across stand between the two long ones.
            beam_m: (2.0 * self.width_mm + (bays + 1.0) * (self.depth_mm - 2.0 * self.post_mm)) / 1000.0,
            blades: spans.len() * axes,
            blade_m: across * axes as f64 / 1000.0,
        }
    }

    pub fn label_text(&self) -> String {
        format!("{} {:.2} x {:.2} m  h={:.2} m", self.name, self.width_mm / 1000.0, self.depth_mm / 1000.0, self.height_mm / 1000.0)
    }

    /// The frame, the beams between the bays, the posts, each blade as wide as it looks from above, and the label on the far side.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |mm: f64| self.units.to_units(mm);
        let rect = |a: (f64, f64), b: (f64, f64)| {
            let vertices = [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)]
                .map(|(x, y)| PolyVertex { p: Vec2::new(u(x), u(y)), bulge: 0.0, start_width: 0.0, end_width: 0.0 })
                .to_vec();
            let kind = EntityKind::LwPolyline(LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false });
            HvacPiece { layer: PERGOLA_LAYER, kind }
        };
        let (w, d, post) = (self.width_mm, self.depth_mm, self.post_mm);
        let mut pieces = vec![rect((0.0, 0.0), (w, d))];
        let seen = (self.blade_width_mm() * self.blade_deg.to_radians().cos().abs()).max(BLADE_THICK_MM);
        let half = seen.min(self.blade_step_mm()) / 2.0;
        for (a, b) in self.blade_spans() {
            pieces.push(rect((a, post), (b, d - post)));
            for y in self.blade_axes() {
                for edge in [y - half, y + half] {
                    pieces.push(HvacPiece { layer: PERGOLA_LAYER, kind: line((u(a), u(edge)), (u(b), u(edge))) });
                }
            }
        }
        pieces.extend(self.posts().iter().map(|p| rect((p.x - post / 2.0, p.y - post / 2.0), (p.x + post / 2.0, p.y + post / 2.0))));
        if self.show_label {
            let h = u(self.label_height_mm);
            pieces.push(HvacPiece { layer: PERGOLA_LAYER, kind: label(Vec2::new(u(w) / 2.0, u(d) + h), h, self.label_text()) });
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(PERGOLA_APP, PERGOLA_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<PergolaParams> {
        let p: PergolaParams = xdata::from_xdata(PERGOLA_APP, PERGOLA_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The pergola an object is, when it is a block reference carrying usable data.
pub fn pergola_of(e: &crate::Entity) -> Option<PergolaParams> {
    match &e.kind {
        EntityKind::Insert(_) => PergolaParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of a pergola's layer.
pub(super) fn pergola_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    (name == PERGOLA_LAYER).then_some(Color::True(Rgb(0xb0, 0x8a, 0x5a)))
}

impl crate::Drawing {
    /// Adds a pergola whose corner on the building's side is `at`, its width turned by `rotation` radians.
    pub fn add_pergola(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: &PergolaParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A pergola needs a usable place."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(PERGOLA_APP, &common.xdata, p.to_xdata()?);
        common.layer = PERGOLA_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(PERGOLA_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives pergola `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_pergola(&mut self, h: crate::Handle, p: &PergolaParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(PERGOLA_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(PERGOLA_LAYER);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_blades_leave_no_gap_whatever_the_depth() {
        for depth_mm in [3000.0, 3100.0, 3500.0, 3540.0] {
            let p = PergolaParams { blade_deg: 0.0, ..PergolaParams::new("PG1", 4000.0, depth_mm, HvacUnits::default()) };
            let axes = p.blade_axes();
            assert!(axes.windows(2).all(|w| w[1] - w[0] <= p.blade_width_mm() + 1e-6), "{depth_mm}");
            assert!(p.blade_width_mm() >= p.blade_mm);
        }
    }

    #[test]
    fn a_wide_pergola_gets_more_posts_and_one_on_the_building_fewer() {
        let small = PergolaParams::new("PG1", 4000.0, 3500.0, HvacUnits::default());
        let wide = PergolaParams { width_mm: 2.5 * MAX_BLADE_MM, ..small.clone() };
        let attached = PergolaParams { attached: true, ..small.clone() };
        assert!(wide.posts().len() > small.posts().len() && attached.posts().len() < small.posts().len());
        for p in [&small, &wide, &attached] {
            assert!(p.blade_spans().iter().all(|(a, b)| a < b && b - a <= MAX_BLADE_MM), "no blade is too long");
            assert!(p.posts().iter().all(|v| v.x > 0.0 && v.x < p.width_mm && v.y > 0.0 && v.y < p.depth_mm), "the posts are under the frame");
            assert_eq!(PergolaParams::from_xdata(&p.to_xdata().unwrap()).as_ref(), Some(p));
        }
    }

    #[test]
    fn hostile_pergolas_are_refused() {
        let good = PergolaParams::new("PG1", 4000.0, 3500.0, HvacUnits::default());
        for bad in [f64::NAN, f64::INFINITY, -5.0, 0.0, 1.0e12] {
            assert!(PergolaParams { width_mm: bad, ..good.clone() }.generate().is_err());
            assert!(PergolaParams { depth_mm: bad, ..good.clone() }.generate().is_err());
            assert!(PergolaParams { post_mm: bad, ..good.clone() }.generate().is_err());
            assert!(PergolaParams { blade_mm: bad, ..good.clone() }.generate().is_err());
        }
    }
}
