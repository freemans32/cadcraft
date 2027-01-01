//! A frame in plan, and one of its trusses seen straight on.

use cadcraft_geom::{Vec2, Vec3};

use super::pieces::FramePiece;
use super::{
    FRAME_APP, FRAME_BRACE_LAYER, FRAME_ELEVATION_LAYER, FRAME_LAYER, FRAME_PURLIN_LAYER, FRAME_RAFTER_LAYER, FrameModel, FrameParams, FramePart,
    FrameSectionForm,
};
use crate::ventilation::part::{line, poly};
use crate::ventilation::{HvacPiece, invalid, label, v3, xdata};
use crate::{EntityKind, Result};

/// The outline of a piece as it is seen: `flat` gives the place on the paper of a point in space.
fn seen(p: &FramePiece, flat: impl Fn(Vec3) -> Vec2) -> Option<[Vec2; 4]> {
    let (a, b) = (flat(p.a), flat(p.b));
    if a.dist(b) < 1.0 {
        return None;
    }
    let across = (b - a).normalized().perp();
    let zero = flat(Vec3::new(0.0, 0.0, 0.0));
    let half = (p.size.b * (flat(p.side()) - zero).dot(across).abs() + p.size.h * (flat(p.up) - zero).dot(across).abs()) / 2.0;
    let d = across * half;
    Some([a - d, b - d, b + d, a + d])
}

/// The end of a piece seen straight on: its outline, and the inside of a tube.
fn cut(p: &FramePiece, flat: impl Fn(Vec3) -> Vec2) -> Vec<Vec<Vec2>> {
    let at = |q: &Vec2| flat(p.a + p.side() * q.x + p.up * q.y);
    p.size.outline().iter().map(|ring| ring.iter().map(at).collect()).collect()
}

impl FrameParams {
    pub fn label_text(&self) -> String {
        format!("{} {:.2} x {:.2} m  {}", self.name, self.span_mm / 1000.0, self.length_mm / 1000.0, self.pitch_unit.text(self.pitch_deg))
    }

    fn ring(&self, pts: &[Vec2]) -> EntityKind {
        let u = |mm: f64| self.units.to_units(mm);
        poly(&pts.iter().map(|p| (u(p.x), u(p.y))).collect::<Vec<_>>(), true)
    }

    /// The frame from above: the rafters, the purlins, and of each truss its two principal rafters.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let mut out = Vec::new();
        for p in self.pieces() {
            let layer = match p.part {
                FramePart::Principal | FramePart::Hip => FRAME_LAYER,
                FramePart::Post => {
                    out.extend(cut(&p, Vec3::xy).iter().map(|r| HvacPiece { layer: FRAME_LAYER, kind: self.ring(r) }));
                    continue;
                }
                FramePart::Purlin => FRAME_PURLIN_LAYER,
                FramePart::Rafter => FRAME_RAFTER_LAYER,
                FramePart::Brace | FramePart::Valley => FRAME_BRACE_LAYER,
                // Under the principal rafters.
                _ => continue,
            };
            out.extend(seen(&p, Vec3::xy).map(|r| HvacPiece { layer, kind: self.ring(&r) }));
        }
        if self.show_label {
            let h = self.units.to_units(self.label_height_mm);
            let y = -self.units.to_units(self.overhang_mm + 300.0) - h;
            out.push(HvacPiece { layer: FRAME_LAYER, kind: label(Vec2::new(self.units.to_units(self.length_mm) / 2.0, y), h, self.label_text()) });
        }
        Ok(out)
    }

    /// A truss seen straight on, with the purlins and the rafters on it, its sections and its sizes. The origin is the top of the first wall or post, on its axis.
    fn elevation(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let trusses = self.built_trusses();
        let Some(x) = trusses.first() else { return Err(invalid("This frame has no truss: its purlins go from gable to gable.")) };
        let flat = |p: Vec3| Vec2::new(p.y, p.z - self.elevation_mm);
        let mut out = Vec::new();
        let mut put = |kind: EntityKind| out.push(HvacPiece { layer: FRAME_ELEVATION_LAYER, kind });
        let u = |mm: f64| self.units.to_units(mm);
        let stroke = |a: Vec2, b: Vec2| line((u(a.x), u(a.y)), (u(b.x), u(b.y)));
        let text = self.label_height_mm;
        let small = text * 0.8;
        let mut named: Vec<FramePart> = Vec::new();
        let mut rafters: Vec<Vec2> = Vec::new();
        for p in self.pieces() {
            let own = p.truss == Some(0) && p.part != FramePart::Brace;
            let (mut at, mut way) = (None, Vec2::new(1.0, 0.0));
            if own {
                if let Some(r) = seen(&p, flat) {
                    put(self.ring(&r));
                    if let FrameSectionForm::Beam { flange, .. } = p.size.form {
                        // The two flanges, seen from the side.
                        let d = (r[3] - r[0]).normalized() * flange;
                        put(stroke(r[0] + d, r[1] + d));
                        put(stroke(r[3] - d, r[2] - d));
                    }
                    // Along the piece, away from its middle where others meet: in it when it is high enough, else beside it.
                    let aside = if p.size.h < 1.4 * small { p.size.h / 2.0 + small } else { 0.0 };
                    // The purlins are over the principal rafters.
                    let aside = if p.part == FramePart::Principal && !self.model.trussed() { -aside } else { aside };
                    let part = if p.part == FramePart::Tie { 0.2 } else { 0.35 };
                    at = Some((r[0].lerp(r[1], part) + r[3].lerp(r[2], part)) * 0.5 + (r[3] - r[0]).normalized() * aside);
                    way = r[1] - r[0];
                }
            } else if p.part == FramePart::Purlin && (p.b - p.a).y.abs() < 1.0 && p.a.x < x + 1.0 && p.b.x > x + 1.0 {
                let rings = cut(&p, flat);
                rings.iter().for_each(|r| put(self.ring(r)));
                let r = rings.concat();
                if let ([a, b, c, d], false) = (&r[..], p.size.is_steel()) {
                    put(stroke(*a, *c));
                    put(stroke(*b, *d));
                }
                // The first one is over the wall: outside, under the rafters.
                at = Some(Vec2::new(-150.0 - 3.0 * small, r.iter().map(|q| q.y).fold(f64::MAX, f64::min) - small));
            } else if p.part == FramePart::Rafter && (p.b - p.a).x.abs() < 1.0 && p.length_mm() > self.rafter_long_mm() - 1.0 {
                // One rafter on each slope: they all look alike.
                let start = flat(p.a);
                if !rafters.iter().any(|q| q.dist(start) < 1.0) {
                    rafters.push(start);
                    if let Some(r) = seen(&p, flat) {
                        put(self.ring(&r));
                        let (low, high) = (r[0].lerp(r[1], 0.6), r[3].lerp(r[2], 0.6));
                        let (low, high) = if low.y < high.y { (low, high) } else { (high, low) };
                        at = Some(high + (high - low).normalized() * small);
                        way = r[1] - r[0];
                    }
                }
            }
            if let Some(at) = at.filter(|_| !named.contains(&p.part)) {
                named.push(p.part);
                let mut kind = label(Vec2::new(u(at.x), u(at.y)), u(small), p.size.name());
                if let EntityKind::Text(t) = &mut kind {
                    // Read from the left or from the bottom.
                    let way = if way.x < -1e-6 || (way.x.abs() <= 1e-6 && way.y < 0.0) { -way } else { way };
                    t.rotation = way.angle();
                }
                put(kind);
            }
        }
        let steel = self.model.steel();
        for h in self.haunches().iter().filter(|h| (h[0].x - x).abs() < 1.0) {
            put(self.ring(&h.map(flat)));
        }
        // The two walls, the second one higher under a single slope; the floor under the posts of a steel frame.
        let far = if self.model == FrameModel::Mono { self.span_mm * self.pitch_deg.to_radians().tan() } else { 0.0 };
        let floor = if steel { -self.elevation_mm } else { -600.0 };
        if steel {
            put(stroke(Vec2::new(-500.0, floor), Vec2::new(self.span_mm + 500.0, floor)));
        }
        for (y, top) in [(0.0, 0.0), (self.span_mm, far)].into_iter().filter(|_| !steel) {
            put(self.ring(&[Vec2::new(y - 100.0, -600.0), Vec2::new(y + 100.0, -600.0), Vec2::new(y + 100.0, top), Vec2::new(y - 100.0, top)]));
        }
        // The span under it, the height beside it.
        let low = floor - 2.0 * text;
        put(stroke(Vec2::new(0.0, low), Vec2::new(self.span_mm, low)));
        for y in [0.0, self.span_mm] {
            put(stroke(Vec2::new(y - text / 2.0, low - text / 2.0), Vec2::new(y + text / 2.0, low + text / 2.0)));
        }
        let ridge = self.ridge_mm() - self.elevation_mm;
        let side = self.span_mm + self.overhang_mm + 4.0 * text;
        let base = if steel { floor } else { 0.0 };
        put(stroke(Vec2::new(side, base), Vec2::new(side, ridge)));
        for z in [base, ridge] {
            put(stroke(Vec2::new(side - text / 2.0, z - text / 2.0), Vec2::new(side + text / 2.0, z + text / 2.0)));
        }
        let mut say = |x: f64, y: f64, t: String| put(label(Vec2::new(u(x), u(y)), u(text), t));
        let metres = |mm: f64| format!("{:.2}", mm / 1000.0);
        say(self.span_mm / 2.0, low + text, metres(self.span_mm));
        say(side + 2.5 * text, (base + ridge) / 2.0, metres(ridge - base));
        say(self.span_mm / 2.0, low - 2.0 * text, self.label_text());
        Ok(out)
    }

    /// The length of a whole rafter, mm.
    fn rafter_long_mm(&self) -> f64 {
        let run = if self.model == FrameModel::Mono { self.span_mm } else { self.span_mm / 2.0 };
        (run + self.overhang_mm) / self.pitch_deg.to_radians().cos()
    }
}

impl crate::Drawing {
    fn frame_layers(&mut self) {
        for l in [FRAME_LAYER, FRAME_PURLIN_LAYER, FRAME_RAFTER_LAYER, FRAME_BRACE_LAYER] {
            self.ensure_layer(l);
        }
    }

    /// Adds a roof frame whose origin is `at`, its ridge turned by `rotation` radians.
    pub fn add_frame(&mut self, space: &crate::Space, mut common: crate::Common, p: &FrameParams, at: Vec2, rotation: f64) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A roof frame needs a usable place."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(FRAME_APP, &common.xdata, p.to_xdata()?);
        common.layer = FRAME_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.frame_layers();
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives frame `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_frame(&mut self, h: crate::Handle, p: &FrameParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(FRAME_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.frame_layers();
        Ok(())
    }

    /// Draws a truss of `p` seen straight on, the top of its first wall at `at`: a picture made now, it does not follow later changes.
    pub fn add_frame_elevation(&mut self, space: &crate::Space, mut common: crate::Common, p: &FrameParams, at: Vec2) -> Result<crate::Handle> {
        if !at.is_finite() {
            return Err(invalid("An elevation needs a usable place."));
        }
        let pieces = p.elevation()?;
        common.layer = FRAME_ELEVATION_LAYER.into();
        self.ensure_layer(FRAME_ELEVATION_LAYER);
        let block = self.hvac_block(pieces, &common.layer);
        self.add(space, common, EntityKind::Insert(crate::Insert { block, insert: v3(at), ..Default::default() }))
    }
}
