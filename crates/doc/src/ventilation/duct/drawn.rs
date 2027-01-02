//! How a duct is drawn: its sides, its joints, its reducers, its elbows, its steps, its insulation and its label.

use super::super::AirDirection;
use super::super::HeldRun;
use super::super::HvacPiece;
use super::super::HvacUnits;
use super::super::label;
use super::super::v3;
use super::{
    DUCT_EXHAUST_LAYER, DUCT_EXTRACT_LAYER, DUCT_FRESH_LAYER, DUCT_INSULATION_LAYER, DUCT_LAYER, DuctElbow, DuctParams, DuctShape, DuctStep,
    FLANGE_SPACING_MM, InsulationSide, REDUCER_HALF_ANGLE_DEG, SLEEVE_SPACING_MM,
};
use crate::EntityKind;
use crate::Line;
use crate::LwPolyline;
use crate::Result;
use cadcraft_geom::PolyVertex;
use cadcraft_geom::Vec2;

/// The bulge of the arc that draws a 45° elbow across a run: its rise over half its chord.
pub(super) const ELBOW_BULGE: f64 = 0.25;

/// A round elbow turning at least this much (degrees) is drawn in gores, a line across it every `GORE_DEG`.
pub(super) const GORE_MIN_DEG: f64 = 30.0;

pub(super) const GORE_DEG: f64 = 22.5;

/// Most flanges or sleeves along one run.
pub(super) const MAX_JOINTS: usize = 400;
/// The most pieces a run is counted in: the longest run in the shortest pieces has fewer.
const MAX_PIECES: usize = 200_000;

/// The rings drawn across each elbow of a step on a round duct, by how far the tube leans there (degrees): a 45° elbow of two gores and two half gores.
/// The joint itself (0°) is a straight line.
pub(super) const STEP_RINGS_DEG: [f64; 3] = [11.25, 33.75, 45.0];

/// The folds drawn across each elbow of a step on a rectangular duct (degrees): the joint, the middle and the end of the elbow.
pub(super) const STEP_FOLDS_DEG: [f64; 3] = [0.0, 22.5, 45.0];

pub(super) const FLANGE_MM: (f64, f64) = (40.0, 25.0);

pub(super) const SLEEVE_MM: (f64, f64) = (100.0, 15.0);

/// Most vertices of a flexible duct's side.
pub(super) const MAX_BELLOWS_VERTICES: usize = 2_000;

impl DuctParams {
    /// The cone where the run joins a larger or smaller one: the radius it starts from, its length and whether it is at the run's far end. It
    /// starts where the straight run does, after what an elbow at that end takes. `r` is the run's own radius, drawing units.
    pub(in crate::ventilation) fn cone(&self) -> Option<(f64, f64, bool)> {
        let (trim0, trim1) = (self.units.to_units(self.trim_start_mm), self.units.to_units(self.trim_end_mm));
        self.reducer.map(|red| {
            let r0 = self.units.to_units(red.from_mm) / 2.0;
            let room = (self.length - trim0 - trim1).max(0.0);
            let len = match (self.reducer_shape, self.reducer_len_mm) {
                (Some(sh), _) => self.units.to_units(sh.far_mm[0].max(sh.far_mm[1])).clamp(0.0, room),
                (None, Some(mm)) => self.units.to_units(mm).min(room),
                (None, None) => self.units.to_units(self.cone_full_mm()).min(0.4 * room),
            };
            (r0, len, red.at_end)
        })
    }

    /// How long the reducer's cone is where nothing shortens it, mm: as it was set by hand, else what its 15 degrees take; 0 without one.
    pub(in crate::ventilation) fn cone_full_mm(&self) -> f64 {
        let Some(red) = self.reducer else { return 0.0 };
        match (self.reducer_shape, self.reducer_len_mm) {
            (Some(sh), _) => sh.far_mm[0].max(sh.far_mm[1]),
            (None, Some(mm)) => mm,
            (None, None) => {
                // Its underside is level: all of a difference in height is on its top.
                let tall = red.from_size.map_or(0.0, |s| (s.height_mm() - super::super::run_heights::section(self).1).abs());
                let wide = (red.from_mm - self.plan_width_mm()).abs() / 2.0 + red.across_mm.abs();
                wide.max(tall) / REDUCER_HALF_ANGLE_DEG.to_radians().tan()
            }
        }
    }

    /// Where the cone's corners on the side across the run at `sign` (+1 above the axis, -1 below) are, drawing units: the near one as (from the junction, moved
    /// across), and the far one when the shape was set by hand (the cone is otherwise as long as `cone` says, at both sides, and square to the run).
    pub(super) fn cone_corners(&self, sign: f64) -> ((f64, f64), Option<(f64, f64)>) {
        let k = usize::from(sign < 0.0);
        let u = |mm: f64| self.units.to_units(mm);
        match self.reducer_shape {
            Some(sh) => ((u(sh.near_mm[k]), u(sh.near_across_mm[k])), Some((u(sh.far_mm[k]).max(0.0), u(sh.far_across_mm[k])))),
            // An eccentric reducer: the near corners where the sides of the run it joins are.
            None => ((0.0, self.reducer.map_or(0.0, |r| u(r.across_mm))), None),
        }
    }

    /// The four corners of the reducer's cone in the run's block coordinates, drawing units: the near ones on the junction (above, below the axis), then the
    /// far ones; `None` when the run has no reducer.
    pub fn reducer_corners(&self) -> Option<[Vec2; 4]> {
        let r = self.units.to_units(self.plan_width_mm()) / 2.0;
        let (r0, len, at_end) = self.cone()?;
        let (trim0, trim1) = (self.units.to_units(self.trim_start_mm), self.units.to_units(self.trim_end_mm));
        let corner = |sign: f64, far: bool| {
            let (near, f) = self.cone_corners(sign);
            let (u, across) = if far { f.unwrap_or((len, 0.0)) } else { near };
            Vec2::new(if at_end { self.length - trim1 - u } else { trim0 + u }, sign * if far { r } else { r0 } + across)
        };
        Some([corner(1.0, false), corner(-1.0, false), corner(1.0, true), corner(-1.0, true)])
    }

    /// The stretch of the run, drawing units from its start, whose sides are drawn straight: between what an elbow takes at each
    /// end and the cone of a reducer.
    pub fn straight_range(&self) -> (f64, f64) {
        let (trim0, trim1) = (self.units.to_units(self.trim_start_mm), self.units.to_units(self.trim_end_mm));
        let (x0, x1) = match self.cone() {
            Some((_, len, false)) => (trim0 + len, self.length - trim1),
            Some((_, len, true)) => (trim0, self.length - trim1 - len),
            None => (trim0, self.length - trim1),
        };
        (x0.min(self.length), x1.max(x0).min(self.length))
    }

    /// Under another duct: a mask over each crossing and the hidden sides dashed, on the other duct's layer.
    pub(super) fn cover_pieces(&self, r: f64, (x0, x1): (f64, f64), pieces: &mut Vec<HvacPiece>) {
        for c in &self.covers {
            let (g0, g1) = (self.units.to_units(c.gap_mm[0]), self.units.to_units(c.gap_mm[1]));
            let rr = r * 1.02;
            pieces.push(HvacPiece {
                layer: self.cover_layer(c.over_air, false),
                kind: EntityKind::Wipeout(crate::Wipeout {
                    boundary: vec![Vec2::new(g0, -rr), Vec2::new(g1, -rr), Vec2::new(g1, rr), Vec2::new(g0, rr)],
                }),
            });
            // The hidden sides are dashed where the run's sides are drawn (not in a cone), and only where they are
            // inside the duct over: when that one is no wider the sides coincide with its own, and nothing is hidden.
            let (d0, d1) = (self.units.to_units(c.dash_mm[0]).max(x0), self.units.to_units(c.dash_mm[1]).min(x1));
            // Where the duct over is as wide as this one its straight sides are this one's own: nothing is hidden there
            // (but under its elbows, where its sides leave this one's).
            let as_wide = c.along && c.over_width_mm > 0.0 && self.units.to_units(c.over_width_mm) / 2.0 <= r + self.units.to_units(0.5);
            let straight = (self.units.to_units(c.over_straight_mm[0]), self.units.to_units(c.over_straight_mm[1]));
            let ranges: Vec<(f64, f64)> = if as_wide && straight.1 > straight.0 {
                vec![(d0, d1.min(straight.0)), (d0.max(straight.1), d1)]
            } else if as_wide {
                Vec::new()
            } else {
                vec![(d0, d1)]
            };
            for (s0, s1) in ranges.into_iter().filter(|(a, b)| b > a) {
                for y in [-r, r] {
                    pieces.push(HvacPiece {
                        layer: self.dash_layer(c.over_air),
                        kind: EntityKind::LwPolyline(LwPolyline {
                            vertices: vec![
                                PolyVertex { p: Vec2::new(s0, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 },
                                PolyVertex { p: Vec2::new(s1, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 },
                            ],
                            closed: false,
                            const_width: 0.0,
                            elevation: 0.0,
                            plinegen: false,
                        }),
                    });
                }
            }
        }
    }

    /// The layer of the mask of a crossing under a duct of direction `air`.
    pub(super) fn cover_layer(&self, air: AirDirection, _dashed: bool) -> &'static str {
        match air {
            AirDirection::Supply => DUCT_LAYER,
            AirDirection::Extract => DUCT_EXTRACT_LAYER,
            AirDirection::Fresh => DUCT_FRESH_LAYER,
            AirDirection::Exhaust => DUCT_EXHAUST_LAYER,
        }
    }

    /// The layer of the dashes of a crossing under a duct of direction `over`: on its layer, so hiding that
    /// layer hides them with the mask, but in the colour of this duct, the one underneath. Coded
    /// `layer|HVAC_HIDDEN|colour layer`: the block's pieces take the linetype and the colour after the bars.
    pub(super) fn dash_layer(&self, over: AirDirection) -> &'static str {
        use AirDirection::{Exhaust, Extract, Fresh, Supply};
        match (over, self.air) {
            (Supply, Supply) => "M-HVAC-DUCT-SUP|HVAC_HIDDEN|M-HVAC-DUCT-SUP",
            (Supply, Extract) => "M-HVAC-DUCT-SUP|HVAC_HIDDEN|M-HVAC-DUCT-EXTR",
            (Supply, Fresh) => "M-HVAC-DUCT-SUP|HVAC_HIDDEN|M-HVAC-DUCT-FRESH",
            (Supply, Exhaust) => "M-HVAC-DUCT-SUP|HVAC_HIDDEN|M-HVAC-DUCT-EXH",
            (Extract, Supply) => "M-HVAC-DUCT-EXTR|HVAC_HIDDEN|M-HVAC-DUCT-SUP",
            (Extract, Extract) => "M-HVAC-DUCT-EXTR|HVAC_HIDDEN|M-HVAC-DUCT-EXTR",
            (Extract, Fresh) => "M-HVAC-DUCT-EXTR|HVAC_HIDDEN|M-HVAC-DUCT-FRESH",
            (Extract, Exhaust) => "M-HVAC-DUCT-EXTR|HVAC_HIDDEN|M-HVAC-DUCT-EXH",
            (Fresh, Supply) => "M-HVAC-DUCT-FRESH|HVAC_HIDDEN|M-HVAC-DUCT-SUP",
            (Fresh, Extract) => "M-HVAC-DUCT-FRESH|HVAC_HIDDEN|M-HVAC-DUCT-EXTR",
            (Fresh, Fresh) => "M-HVAC-DUCT-FRESH|HVAC_HIDDEN|M-HVAC-DUCT-FRESH",
            (Fresh, Exhaust) => "M-HVAC-DUCT-FRESH|HVAC_HIDDEN|M-HVAC-DUCT-EXH",
            (Exhaust, Supply) => "M-HVAC-DUCT-EXH|HVAC_HIDDEN|M-HVAC-DUCT-SUP",
            (Exhaust, Extract) => "M-HVAC-DUCT-EXH|HVAC_HIDDEN|M-HVAC-DUCT-EXTR",
            (Exhaust, Fresh) => "M-HVAC-DUCT-EXH|HVAC_HIDDEN|M-HVAC-DUCT-FRESH",
            (Exhaust, Exhaust) => "M-HVAC-DUCT-EXH|HVAC_HIDDEN|M-HVAC-DUCT-EXH",
        }
    }

    /// Length in plan, metres.
    pub fn plan_length_m(&self) -> f64 {
        self.length * self.units.mm_per_unit / 1000.0
    }

    /// The rise of a sloping run from its start to its end, mm (negative when it falls); 0 for a level one.
    pub fn rise_mm(&self) -> f64 {
        super::rise_between(self.level_mm, self.end_level_mm)
    }

    /// Whether the run goes straight up or down: it has hardly any length in plan, which then shows its section.
    pub fn is_vertical(&self) -> bool {
        super::goes_upright(self.length * self.units.mm_per_unit, self.rise_mm())
    }

    /// The size of the section along the run's direction in plan, mm, for a vertical run (its width is across).
    pub fn plan_depth_mm(&self) -> f64 {
        match self.shape {
            DuctShape::Round => self.diameter_mm,
            DuctShape::Rectangular => self.height_mm,
        }
    }

    /// The section of a vertical run as seen from above: its outline with a diagonal when it goes up from its start, two when it goes down, and its
    /// insulation round it.
    fn vertical_pieces(&self, r: f64, flip_label: bool, layer: &'static str) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (c, d) = (Vec2::new(self.length / 2.0, 0.0), u(self.plan_depth_mm()) / 2.0);
        let round = self.shape == DuctShape::Round;
        let outline = |by: f64| {
            let kind = if round {
                EntityKind::Circle(crate::Circle { center: v3(c), radius: r + by })
            } else {
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| c + Vec2::new(x * (d + by), y * (r + by)));
                let vertices = corners.into_iter().map(|p| PolyVertex { p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
                EntityKind::LwPolyline(LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false })
            };
            HvacPiece { layer, kind }
        };
        let k = if round { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let slash = |way: f64| {
            let half = Vec2::new(d, way * r) * k;
            HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(c - half), b: v3(c + half) }) }
        };
        let mut pieces = vec![outline(0.0), slash(1.0)];
        if self.rise_mm() < 0.0 {
            pieces.push(slash(-1.0));
        }
        if let Some(i) = self.insulation {
            pieces.push(outline(if i.side == InsulationSide::Outside { u(i.thickness_mm) } else { -u(i.thickness_mm) }));
        }
        pieces.extend(self.mark_pieces(r, flip_label));
        if !self.hide_label {
            let mut t = label(self.label_centre(r, flip_label), u(self.label_height_mm), self.label_text());
            if let EntityKind::Text(x) = &mut t {
                x.rotation = if flip_label { std::f64::consts::PI } else { 0.0 };
            }
            pieces.push(HvacPiece { layer, kind: t });
        }
        pieces
    }

    /// The altitude of the underside at one end, mm: that of a sloping run is not the same at both.
    pub fn altitude_at_mm(&self, at_end: bool) -> Option<f64> {
        self.end_level_mm.filter(|_| at_end).or(self.altitude_mm())
    }

    /// The altitude of the underside at `x`, drawing units along the run, mm: a run slopes on its straight part, its elbows are level.
    pub fn altitude_along_mm(&self, x: f64) -> Option<f64> {
        let (x0, x1) = self.straight_range();
        Some(self.altitude_mm()? + self.rise_mm() * ((x - x0) / (x1 - x0).max(1e-9)).clamp(0.0, 1.0))
    }

    /// The true length of the run, metres: its length in plan, and its rise if it slopes. It is what loses pressure and what is bought.
    pub fn length_m(&self) -> f64 {
        let straight_m = self.straight_mm() / 1000.0;
        self.plan_length_m() + (straight_m.hypot(self.rise_mm() / 1000.0) - straight_m) + self.extra_m
    }

    /// How many times longer than in plan the straight part is, for its slope.
    pub(in crate::ventilation) fn slope_factor(&self) -> f64 {
        let straight = self.straight_mm();
        if straight > 0.0 { straight.hypot(self.rise_mm()) / straight } else { 1.0 }
    }

    /// The length of a piece of this run, mm: 3 m for a round duct, the run's own (1.5 m unless set) for a rectangular one.
    pub fn piece_spacing_mm(&self) -> f64 {
        match self.shape {
            DuctShape::Round => SLEEVE_SPACING_MM,
            DuctShape::Rectangular => self.piece_mm.unwrap_or(FLANGE_SPACING_MM),
        }
    }

    /// Where the joints between pieces of a run are, drawing units along it: every piece length from the end it is entered by, the first one nearer by
    /// what the run before it left of its length (the offcut goes on), and none within `margin_mm` of an end of the straight part.
    fn sleeve_xs(&self, (x0, x1): (f64, f64), extra: f64, margin_mm: f64) -> Vec<f64> {
        let u = |mm: f64| self.units.to_units(mm);
        let (spacing, used, margin) = (u(self.piece_spacing_mm()), u(self.piece_used_mm % self.piece_spacing_mm()), u(margin_mm));
        // Measured along the duct, then brought back to the plan.
        let slope = self.slope_factor();
        (1..=MAX_PIECES)
            .map(|k| spacing * k as f64 - used)
            .take_while(|d| *d <= (x1 - x0) * slope + extra - margin)
            .filter(|d| *d >= margin)
            .map(|d| d / slope)
            .map(|d| if self.piece_from_end { x1 - d } else { x0 + d })
            .collect()
    }

    /// Where two pieces of the straight part of a rigid run meet, drawing units along it, none within `margin_mm` of its ends.
    pub(in crate::ventilation) fn joint_xs(&self, (x0, x1): (f64, f64), margin_mm: f64) -> Vec<f64> {
        if self.shape == DuctShape::Round {
            return self.sleeve_xs((x0, x1), 0.0, margin_mm);
        }
        // Every piece length from the run's start.
        let u = |mm: f64| self.units.to_units(mm);
        let margin = u(margin_mm);
        let slope = self.slope_factor();
        let plan = |d: f64| if d <= x0 { d } else { x0 + (d - x0) / slope };
        (1..=MAX_PIECES)
            .map(|k| plan(u(self.piece_spacing_mm() * k as f64)))
            .take_while(|x| *x <= x1 - margin)
            .filter(|x| *x >= x0 + margin)
            .collect()
    }

    /// Whether this run can go on with the length of duct `up` left (the offcut of a length cut at the joint): both rigid and round, of one diameter.
    /// A rectangular run counts its pieces from its own start.
    pub fn goes_on_with(&self, up: &DuctParams) -> bool {
        self.shape == DuctShape::Round
            && up.shape == DuctShape::Round
            && !self.flexible
            && !up.flexible
            && (self.diameter_mm - up.diameter_mm).abs() < 1.0
    }

    /// The sleeves that join the 3 m lengths of a rigid round run (none for a rectangular or flexible one).
    pub fn sleeve_count(&self) -> usize {
        if self.shape != DuctShape::Round || self.flexible {
            return 0;
        }
        let extra = self.units.to_units(self.extra_m * 1000.0);
        self.sleeve_xs(self.straight_range(), extra, 2.0 * SLEEVE_MM.0).len()
    }

    /// What is left of the piece in use where the run's straight part ends (the offcut the next run goes on with), mm.
    pub fn piece_used_at_exit_mm(&self) -> f64 {
        (self.piece_used_mm + self.straight_mm().hypot(self.rise_mm())) % self.piece_spacing_mm()
    }

    /// A step: two 45° elbows, with the inclined run between them, and the change of altitude and the angle written above it. Each elbow is drawn as the
    /// duct seen from above: on a round duct the line of its joint, where the duct is level, then the rings of the duct as it leans (half ellipses, deeper as
    /// it leans more: the radius times the sine of the lean), at the bend's radius times the sine of the lean from the joint; all bulge toward the lower
    /// side, the top of the duct being what is seen. A rectangular duct is folded: straight lines across it. The bend's radius is the duct's width, less
    /// where the step is too short for two (the elbows then meet).
    pub(super) fn step_pieces(&self, t: &DuctStep, r: f64, layer: &'static str) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let run = t.shift_mm.abs();
        // The step is written for the joint at one end of the run: the far one when it sits in the run's second half. The duct goes down along the run where
        // the run is lower than the one it joins at its start, or higher than the one it joins at its end.
        let at_end = t.at_mm + run / 2.0 > self.plan_length_m() * 500.0;
        let falls = if at_end { t.shift_mm > 0.0 } else { t.shift_mm < 0.0 };
        let bend = u(self.plan_width_mm().min(run / std::f64::consts::SQRT_2));
        let (x1, x2) = (u(t.at_mm), u(t.at_mm + run));
        let across = |x: f64| HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(Vec2::new(x, -r)), b: v3(Vec2::new(x, r)) }) };
        let mut out = Vec::new();
        if self.shape == DuctShape::Rectangular {
            for deg in STEP_FOLDS_DEG {
                let o = bend * deg.to_radians().sin();
                out.extend([across(x1 + o), across(x2 - o)]);
            }
        } else {
            out.extend([across(x1), across(x2)]);
            // The half toward +x is the one at angles π to 2π (the minor axis points to -x from a major axis along +y).
            let (start, end) = if falls { (std::f64::consts::PI, std::f64::consts::TAU) } else { (0.0, std::f64::consts::PI) };
            for deg in STEP_RINGS_DEG {
                let lean = deg.to_radians().sin();
                for x in [x1 + bend * lean, x2 - bend * lean] {
                    out.push(HvacPiece {
                        layer,
                        kind: EntityKind::Ellipse(crate::Ellipse {
                            center: v3(Vec2::new(x, 0.0)),
                            major: v3(Vec2::new(0.0, r)),
                            ratio: lean,
                            start,
                            end,
                        }),
                    });
                }
            }
        }
        let at = Vec2::new(u(t.at_mm + run / 2.0), r + 0.9 * u(self.label_height_mm));
        let value = format!("{}{:.0} \u{b7} 45\u{b0}", if t.shift_mm < 0.0 { "-" } else { "+" }, run);
        out.push(HvacPiece { layer, kind: label(at, 0.8 * u(self.label_height_mm), value) });
        out
    }

    /// The flanges of a rectangular duct (at the ends of an elbow and every 1.2 m of straight run) or the sleeves of a round one (every 3 m): thin
    /// rectangles across the run, a little wider than it for a flange, a little narrower for a sleeve (male, inside the duct). A flexible duct has none.
    pub(super) fn joint_pieces(&self, r: f64, solid: &[(f64, f64)], (x0, x1): (f64, f64)) -> Vec<HvacPiece> {
        let u = |mm: f64| self.units.to_units(mm);
        let (len, over) = match self.shape {
            _ if self.flexible => return Vec::new(),
            DuctShape::Rectangular => FLANGE_MM,
            DuctShape::Round => SLEEVE_MM,
        };
        let half = match self.shape {
            DuctShape::Round => (r - u(over)).max(r / 2.0),
            DuctShape::Rectangular => r + u(over),
        };
        let band = |x: f64| HvacPiece {
            layer: self.layer(),
            kind: EntityKind::LwPolyline(LwPolyline {
                vertices: [(x - u(len) / 2.0, -1.0), (x + u(len) / 2.0, -1.0), (x + u(len) / 2.0, 1.0), (x - u(len) / 2.0, 1.0)]
                    .into_iter()
                    .map(|(x, side)| PolyVertex { p: Vec2::new(x, side * half), bulge: 0.0, start_width: 0.0, end_width: 0.0 })
                    .collect(),
                closed: true,
                const_width: 0.0,
                elevation: 0.0,
                plinegen: false,
            }),
        };
        let mut out = Vec::new();
        // Where an elbow of a rectangular duct meets the straight run, at each end that an elbow takes some of (each run of the bend has its own).
        if self.shape == DuctShape::Rectangular {
            for (trimmed, x) in [(self.trim_start_mm, u(self.trim_start_mm)), (self.trim_end_mm, self.length - u(self.trim_end_mm))] {
                if trimmed > 0.0 && x > 0.0 && x < self.length {
                    out.push(band(x));
                }
            }
        }
        // Along the straight run, kept clear of its ends (two joint widths) and of the stretches that pass under another duct.
        for x in self.joint_xs((x0, x1), 2.0 * len).into_iter().take(MAX_JOINTS) {
            if solid.iter().any(|(s, e)| x >= *s && x <= *e) {
                out.push(band(x));
            }
        }
        out
    }

    /// The cut on the slant at an end as seen from above, degrees: what was asked, but 0 where an elbow or a cone is, and for an end cut downwards.
    pub(super) fn cut_at(&self, at_end: bool) -> f64 {
        if self.cut_down[usize::from(at_end)] { 0.0 } else { self.cut_drawn_deg(at_end) }
    }

    /// How much shorter the side at `sign` (+1 or -1 across) is than the square end, drawing units, for a cut of `cut` degrees on a run of half-width `r`.
    pub(super) fn cut_back(cut: f64, sign: f64, r: f64) -> f64 {
        r * cut.abs().to_radians().tan() * (1.0 + sign * cut.signum())
    }

    /// An end cut downwards, seen from above: its end, the line where the underside stops and, between them, the mesh of the opening under it.
    fn mesh_pieces(&self, r: f64, layer: &'static str) -> Vec<HvacPiece> {
        const CELLS: u32 = 6;
        let mut out = Vec::new();
        for at_end in [false, true] {
            let Some(slant) = self.mesh_end_mm(at_end) else { continue };
            let slant = self.units.to_units(slant);
            let (end, way) = if at_end { (self.length, -1.0) } else { (0.0, 1.0) };
            let mut line = |a: Vec2, b: Vec2| out.push(HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) });
            let rows = ((slant * f64::from(CELLS) / (2.0 * r)).round() as u32).clamp(1, 4 * CELLS);
            for k in 0..=rows {
                let x = end + way * slant * f64::from(k) / f64::from(rows);
                line(Vec2::new(x, -r), Vec2::new(x, r));
            }
            for k in 1..CELLS {
                let y = r * (2.0 * f64::from(k) / f64::from(CELLS) - 1.0);
                line(Vec2::new(end, y), Vec2::new(end + way * slant, y));
            }
        }
        out
    }

    /// The lines that close the free ends of the run (across it, as wide as it is at that end).
    pub(super) fn cap_pieces(&self, r: f64) -> Vec<HvacPiece> {
        let cone = self.cone();
        let mut pieces = Vec::new();
        for (on, x, at_end) in [(self.cap_start, 0.0, false), (self.cap_end, self.length, true)] {
            if !on || self.cut_at(at_end) != 0.0 || self.mesh_end_mm(at_end).is_some() {
                continue;
            }
            let half = match cone {
                Some((r0, _, e)) if e == at_end => r0,
                _ => r,
            };
            pieces.push(HvacPiece {
                layer: self.layer(),
                kind: EntityKind::LwPolyline(LwPolyline {
                    vertices: [-half, half]
                        .into_iter()
                        .map(|y| PolyVertex { p: Vec2::new(x, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 })
                        .collect(),
                    closed: false,
                    const_width: 0.0,
                    elevation: 0.0,
                    plinegen: false,
                }),
            });
        }
        pieces
    }

    /// The insulation: a line each side of the run, outside its sides or inside them (a thickness each way), along its straight stretch `(x0, x1)`.
    pub(super) fn insulation_pieces(&self, r: f64, (x0, x1): (f64, f64)) -> Vec<HvacPiece> {
        let mut pieces = Vec::new();
        if let Some(ins) = self.insulation {
            let t = self.units.to_units(ins.thickness_mm);
            let off = match ins.side {
                InsulationSide::Outside => r + t,
                InsulationSide::Inside => r - t,
            };
            if off > 0.0 && x1 > x0 {
                for sign in [1.0, -1.0] {
                    pieces.push(HvacPiece {
                        layer: DUCT_INSULATION_LAYER,
                        kind: EntityKind::LwPolyline(LwPolyline {
                            vertices: [x0, x1]
                                .into_iter()
                                .map(|x| PolyVertex { p: Vec2::new(x, sign * off), bulge: 0.0, start_width: 0.0, end_width: 0.0 })
                                .collect(),
                            closed: false,
                            const_width: 0.0,
                            elevation: 0.0,
                            plinegen: false,
                        }),
                    });
                }
            }
        }
        pieces
    }

    /// The run drawn to scale: its two sides and a label (diameter, flow) on it. `flip_label`
    /// turns the label half a turn, so it reads upright on a run drawn leftwards.
    pub fn generate(&self, flip_label: bool) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let r = self.units.to_units(self.plan_width_mm()) / 2.0;
        let layer = super::super::subnetwork_layer(self.layer(), self.subnetwork_colour.as_deref());
        if self.is_vertical() {
            return Ok(self.vertical_pieces(r, flip_label, layer));
        }
        let mut pieces = Vec::new();
        // What an elbow takes at each end; a cone is drawn only where no elbow is.
        let cone = self.cone();
        let (x0, x1) = self.straight_range();
        let (trim0, trim1) = (self.units.to_units(self.trim_start_mm), self.units.to_units(self.trim_end_mm));
        // The stretches drawn: the run less where it passes under another duct.
        let mut solid = self.solid_stretches(x0, x1);
        if solid.is_empty() && cone.is_some() && x1 <= x0 {
            // The cone takes all the run: its sides are drawn all the same.
            solid.push((x0, x1));
        }
        for sign in [1.0, -1.0] {
            for (k, (s, e)) in solid.iter().copied().enumerate() {
                let mut pts = Vec::new();
                if let (Some((r0, _, false)), 0) = (cone, k) {
                    let (near, far) = self.cone_corners(sign);
                    pts.push(Vec2::new(trim0 + near.0, sign * r0 + near.1));
                    if let Some(far) = far {
                        pts.push(Vec2::new(trim0 + far.0, sign * r + far.1));
                    }
                }
                let (mut s, mut e) = (s, e);
                if k == 0 {
                    s += Self::cut_back(self.cut_at(false), sign, r);
                }
                if k + 1 == solid.len() {
                    e -= Self::cut_back(self.cut_at(true), sign, r);
                }
                pts.extend(self.side_points(s, e.max(s), sign * r));
                if let (Some((r0, _, true)), true) = (cone, k + 1 == solid.len()) {
                    let (near, far) = self.cone_corners(sign);
                    if let Some(far) = far {
                        pts.push(Vec2::new(self.length - trim1 - far.0, sign * r + far.1));
                    }
                    pts.push(Vec2::new(self.length - trim1 - near.0, sign * r0 + near.1));
                }
                pieces.push(HvacPiece {
                    layer,
                    kind: EntityKind::LwPolyline(LwPolyline {
                        vertices: pts.into_iter().map(|p| PolyVertex { p, bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect(),
                        closed: false,
                        const_width: 0.0,
                        elevation: 0.0,
                        plinegen: false,
                    }),
                });
            }
        }
        pieces.extend(self.insulation_pieces(r, (x0, x1)));
        pieces.extend(self.cap_pieces(r));
        pieces.extend(self.mesh_pieces(r, layer));
        if let Some(s) = self.supports {
            let around = self.insulation.filter(|i| i.side == InsulationSide::Outside).map_or(0.0, |i| 2.0 * i.thickness_mm);
            pieces.extend(s.pieces(HeldRun::Duct, (x0, x1), self.plan_width_mm() + around, self.units));
        }
        // The end line of a cut on the slant, from the one side's end to the other's.
        for at_end in [false, true] {
            let cut = self.cut_at(at_end);
            if cut != 0.0 {
                let x = |sign: f64| if at_end { self.length - Self::cut_back(cut, sign, r) } else { Self::cut_back(cut, sign, r) };
                pieces.push(HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(Vec2::new(x(1.0), r)), b: v3(Vec2::new(x(-1.0), -r)) }) });
            }
        }
        // Each jog: four elbows across the run, each a shallow arc bulging toward the middle of the jog (as plans draw an elbow's
        // gores), the same for every size: a semicircle would read as rings on a wide duct.
        for j in &self.jogs {
            for (k, x) in j.elbows_mm().into_iter().enumerate() {
                // A rectangular duct is folded: a straight line across, not an arc.
                let bulge = if self.shape == DuctShape::Rectangular {
                    0.0
                } else if k < 2 {
                    ELBOW_BULGE
                } else {
                    -ELBOW_BULGE
                };
                let x = self.units.to_units(x);
                pieces.push(HvacPiece {
                    layer,
                    kind: EntityKind::LwPolyline(LwPolyline {
                        vertices: vec![
                            PolyVertex { p: Vec2::new(x, -r), bulge, start_width: 0.0, end_width: 0.0 },
                            PolyVertex { p: Vec2::new(x, r), bulge: 0.0, start_width: 0.0, end_width: 0.0 },
                        ],
                        closed: false,
                        const_width: 0.0,
                        elevation: 0.0,
                        plinegen: false,
                    }),
                });
            }
        }
        for t in &self.steps {
            pieces.extend(self.step_pieces(t, r, layer));
        }
        pieces.extend(self.joint_pieces(r, &solid, (x0, x1)));
        // The arrow and the label sit on the longest stretch that is drawn.
        let (sx, ex) = solid.iter().copied().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).unwrap_or((x0, x1));
        // The bend is under the other duct when the stretches it passes under cover half of what it takes
        // of the run (the arcs are drawn whole or not at all).
        if let Some(e) = self.elbow {
            let total = self.plan_length_m() * 1000.0;
            let zone = if e.at_end { (total - self.trim_end_mm, total) } else { (0.0, self.trim_start_mm) };
            let covered: f64 = self.gaps_mm.iter().map(|g| (g[1].min(zone.1) - g[0].max(zone.0)).max(0.0)).sum();
            // A run under another one that goes the same way has its bend drawn: the two bends coincide, and hiding the one over
            // shows this one.
            if covered < 0.5 * (zone.1 - zone.0) - 1e-6 || self.covers.iter().any(|c| c.along) {
                pieces.extend(self.elbow_pieces(e, r, layer));
            }
        }
        self.cover_pieces(r, (x0, x1), &mut pieces);
        // An arrow a quarter of the way along, the way the air runs.
        if let Some(forward) = self.flow_forward {
            let len = (1.6 * r).min(0.15 * (ex - sx));
            if len > 0.0 {
                let at = sx + 0.25 * (ex - sx);
                let dir = Vec2::new(if forward { 1.0 } else { -1.0 }, 0.0);
                let (tail, tip) = (Vec2::new(at, 0.0) - dir * (len / 2.0), Vec2::new(at, 0.0) + dir * (len / 2.0));
                let head = len * 0.35;
                let side = dir.perp() * (head * 0.6);
                let l = |a: Vec2, b: Vec2| HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(a), b: v3(b) }) };
                pieces.extend([l(tail, tip), l(tip, tip - dir * head + side), l(tip, tip - dir * head - side)]);
            }
        }
        // A line across where the cone meets the straight run.
        // It joins the cone's two far corners, wherever the grips put them.
        if let Some([_, _, top, bottom]) = self.reducer_corners() {
            pieces.push(HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(bottom), b: v3(top) }) });
        }
        let text = self.label_text();
        let h = self.units.to_units(self.label_height_mm);
        for j in &self.jogs {
            let at = Vec2::new(self.units.to_units(j.centre_mm), -(r + 0.9 * h));
            pieces.push(HvacPiece { layer, kind: label(at, 0.8 * h, format!("{}{:.0}", if j.down { "-" } else { "+" }, j.shift_mm)) });
        }
        let mut t = label(self.label_centre(r, flip_label), h, text);
        if let EntityKind::Text(x) = &mut t {
            x.rotation = if flip_label { std::f64::consts::PI } else { 0.0 };
        }
        if !self.hide_label {
            pieces.push(HvacPiece { layer, kind: t });
        }
        pieces.extend(self.mark_pieces(r, flip_label));
        Ok(pieces)
    }

    /// What the label says: the size, the flow, the level and, for a sloping run, where it ends.
    pub(in crate::ventilation) fn label_text(&self) -> String {
        let mut text = self.size_label();
        if let Some(f) = self.flow_m3h {
            text.push_str(&format!(" {f:.0} m³/h"));
        }
        if let Some(b) = self.altitude_mm() {
            text.push_str(&format!(" Ai:{:.2}", b / 1000.0));
        }
        // A sloping run says where it ends and how steep it is.
        if let (Some(e), true) = (self.end_level_mm, self.rise_mm().abs() > 0.5) {
            text.push_str(&format!("→{:.2}", e / 1000.0));
            if !self.is_vertical() {
                text.push_str(&format!(" {:+.1}%", 100.0 * self.rise_mm() / self.straight_mm().max(1e-6)));
            }
        }
        text
    }

    /// Where the label is centred in the run's block coordinates, shift included (the spot it has before the shift: [`Self::label_base`]).
    pub(in crate::ventilation) fn label_centre(&self, r: f64, flip_label: bool) -> Vec2 {
        let base = self.label_base(r, flip_label);
        let [along, across] = self.label_shift_mm.unwrap_or([0.0, 0.0]);
        base + Vec2::new(self.units.to_units(along), self.units.to_units(across))
    }

    /// The label's spot before any shift: in the middle of the longest stretch drawn, on the run or beside it.
    pub(in crate::ventilation) fn label_base(&self, r: f64, flip_label: bool) -> Vec2 {
        let (x0, x1) = self.straight_range();
        let solid = self.solid_stretches(x0, x1);
        let (sx, ex) = solid.iter().copied().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).unwrap_or((x0, x1));
        let mid = if self.gaps_mm.is_empty() { self.length / 2.0 } else { (sx + ex) / 2.0 };
        Vec2::new(mid, self.label_offset(mid, r, flip_label))
    }

    /// How far the label sits across the run (positive: above it as it reads), `mid` along it. On the run, but a
    /// flexible duct is narrow and its bellows busy, so its label sits above it; and where the label would be under
    /// the duct that goes over this one it is moved beside the run, so two superposed runs do not write over each other.
    pub(super) fn label_offset(&self, mid: f64, r: f64, flip_label: bool) -> f64 {
        let h = self.units.to_units(self.label_height_mm);
        let up = if flip_label { -1.0 } else { 1.0 };
        if self.is_vertical() {
            // Beside the section, clear of its insulation.
            return up * (r + self.insulation.map_or(0.0, |i| self.units.to_units(i.thickness_mm)) + h);
        }
        let mid_mm = mid / self.units.to_units(1.0);
        if self.covers.iter().any(|c| c.dash_mm[0] <= mid_mm && mid_mm <= c.dash_mm[1]) {
            (r + 1.4 * h) * up
        } else if self.flexible {
            (r * 1.5 + 1.2 * h) * up
        } else {
            0.0
        }
    }

    /// The two arcs of an elbow, in the run's block coordinates: the entry end is the origin (or, if
    /// the run is entered by its far end, the end turned half a turn about the middle).
    pub(super) fn elbow_pieces(&self, e: DuctElbow, half_width: f64, layer: &'static str) -> Vec<HvacPiece> {
        let mut pieces = elbow_arcs(e, half_width, 0.0, self.length, self.units, layer);
        // A round elbow is drawn in gores: lines across it, a gore every 22.5 degrees of the bend.
        if self.shape != DuctShape::Rectangular && e.angle_deg.abs() >= GORE_MIN_DEG {
            let arcs: Vec<crate::Arc> = pieces.iter().filter_map(|p| if let EntityKind::Arc(a) = &p.kind { Some(a.clone()) } else { None }).collect();
            if let [a, b] = &arcs[..] {
                let gores = ((e.angle_deg.abs() / GORE_DEG).round() as usize).max(2);
                for k in 1..gores {
                    let t = a.start + (a.end - a.start) * k as f64 / gores as f64;
                    let dir = Vec2::new(t.cos(), t.sin());
                    let c = Vec2::new(a.center.x, a.center.y);
                    pieces.push(HvacPiece { layer, kind: EntityKind::Line(Line { a: v3(c + dir * a.radius), b: v3(c + dir * b.radius) }) });
                }
            }
        }
        pieces
    }
}

/// The two arcs of an elbow of a run `length` drawing units long, in the run's block coordinates (see [`DuctParams::elbow_pieces`]). `offset` is where the
/// centre of the tube drawn is across the run (block y, drawing units; 0 for the axis): the tubes of a link turn about one centre, each at its own radius.
pub(in crate::ventilation) fn elbow_arcs(
    e: DuctElbow,
    half_width: f64,
    offset: f64,
    length: f64,
    units: HvacUnits,
    layer: &'static str,
) -> Vec<HvacPiece> {
    {
        let phi = e.angle_deg.to_radians();
        let radius = units.to_units(e.radius_mm);
        let tangent = radius * (phi.abs() / 2.0).tan();
        let side = phi.signum();
        // The centre is on the inside of the turn; the arc runs from the parent's tangent point to the run's.
        let (centre, start, end) = if side > 0.0 {
            (Vec2::new(tangent, radius), -std::f64::consts::FRAC_PI_2 - phi, -std::f64::consts::FRAC_PI_2)
        } else {
            (Vec2::new(tangent, -radius), std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2 - phi)
        };
        let (centre, start, end) = if e.at_end {
            (Vec2::new(length - centre.x, -centre.y), start + std::f64::consts::PI, end + std::f64::consts::PI)
        } else {
            (centre, start, end)
        };
        // A run entered by its far end is the one entered by the start turned half a turn: its sides change places.
        let across = if e.at_end { -offset } else { offset };
        let axis = (radius - side * across).max(0.0);
        [axis + half_width, (axis - half_width).max(0.0)]
            .into_iter()
            .map(|r| HvacPiece { layer, kind: EntityKind::Arc(crate::Arc { center: v3(centre), radius: r, start, end }) })
            .collect()
    }
}
