//! A loop of a heated floor: one tube laid on the insulation from the manifold and back, under the screed. A block reference that keeps what its tube is
//! worked out from; [`FloorLoopParams::tube`] is the one place that lays it, for the drawing, the takeoff and the 3D.

use cadcraft_geom::{PolyVertex, Vec2, shoelace};
use cadcraft_hvac::{FloorBuild, LoopFlow};
use serde::{Deserialize, Serialize};

use super::floor_path::{Region, bent, lay};
use super::slab::block_to_world;
use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, Handle, LwPolyline, RawTag, Result};

pub const FLOOR_LOOP_APP: &str = "CADCRAFT_FLOORLOOP";
const FORMAT: &str = "FLOORLOOP1";
/// The layer of the tubes of the heated floors, and that of the edge of what they heat.
pub const FLOOR_LOOP_LAYER: &str = "M-HEAT-FLOR";
/// Most vertices of a loop's outline, most things it goes round, and most corners of its way from the manifold.
const MAX_POINTS: usize = 256;
const MAX_AVOID: usize = 64;

/// How the tube goes over the floor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FloorShape {
    /// Winding inwards, going and coming side by side (escargot): the floor is as warm everywhere.
    #[default]
    Spiral,
    /// To and fro (serpentin), going and coming side by side.
    Serpentine,
}

impl FloorShape {
    pub fn name(self) -> &'static str {
        match self {
            FloorShape::Spiral => "spiral",
            FloorShape::Serpentine => "serpentine",
        }
    }

    pub fn parse(t: &str) -> Option<FloorShape> {
        match t.trim().to_ascii_lowercase().as_str() {
            "spiral" | "escargot" => Some(FloorShape::Spiral),
            "serpentine" | "serpentin" => Some(FloorShape::Serpentine),
            _ => None,
        }
    }
}

/// A loop: what its block reference keeps. Its points are in the block's coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FloorLoopParams {
    /// Its mark: "C1.3", the third loop of the manifold C1.
    pub tag: String,
    /// The name of its manifold and of the room it heats; empty when it has none.
    #[serde(default)]
    pub manifold: String,
    #[serde(default)]
    pub room: String,
    /// The floor it heats, and what it goes round.
    pub outline: Vec<Vec2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid: Vec<Vec<Vec2>>,
    /// From the manifold to the centre of its first cell; empty for a loop that is not led to a manifold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lead: Vec<Vec2>,
    /// The direction of its tubes, degrees from the block's x axis.
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default)]
    pub shape: FloorShape,
    pub pitch_mm: f64,
    /// Between the tubes and the edge of the floor, mm.
    pub edge_mm: f64,
    /// The tube, the covering and the screed.
    #[serde(default)]
    pub build: FloorBuild,
    /// The axis of the tube under the finished floor, mm.
    pub depth_mm: f64,
    /// What it must bring, W, and what its water loses, K.
    #[serde(default)]
    pub power_w: f64,
    #[serde(default = "usual_delta")]
    pub delta_k: f64,
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

fn usual_delta() -> f64 {
    5.0
}

/// The tube of a loop, in the block's coordinates: from the manifold's supply to its return.
#[derive(Clone, Debug, PartialEq)]
pub struct FloorTube {
    pub path: Vec<PolyVertex>,
    pub length_m: f64,
    /// The floor its cells cover, m².
    pub heated_m2: f64,
    /// Its outer diameter, and its axis under the finished floor, mm.
    pub tube_mm: f64,
    pub depth_mm: f64,
}

impl FloorLoopParams {
    /// A loop over `outline` with the usual values.
    pub fn new(tag: &str, outline: Vec<Vec2>, units: HvacUnits) -> FloorLoopParams {
        FloorLoopParams {
            tag: tag.to_string(),
            manifold: String::new(),
            room: String::new(),
            outline,
            avoid: Vec::new(),
            lead: Vec::new(),
            angle_deg: 0.0,
            shape: FloorShape::Spiral,
            pitch_mm: 150.0,
            edge_mm: 100.0,
            build: FloorBuild::default(),
            depth_mm: 65.0,
            power_w: 0.0,
            delta_k: usual_delta(),
            label_height_mm: 100.0,
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("floor loop", &self.tag)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        self.build.check().map_err(|e| invalid(e.to_string()))?;
        let texts = [&self.manifold, &self.room];
        if texts.iter().any(|t| t.chars().count() > 128 || t.chars().any(char::is_control)) {
            return Err(invalid("The manifold and the room of a floor loop are short names."));
        }
        let number = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !number(self.pitch_mm, 50.0, 375.0) || !number(self.edge_mm, 0.0, 2000.0) {
            return Err(invalid("The tubes of a heated floor are 50 to 375 mm apart and at most 2000 mm from the edge."));
        }
        if !number(self.depth_mm, 0.0, 1000.0) || !number(self.power_w, 0.0, 1.0e6) || !number(self.delta_k, 0.5, 50.0) || !self.angle_deg.is_finite()
        {
            return Err(invalid("A floor loop has a depth, a power, a temperature drop or an angle that is not usable."));
        }
        let polygon = |v: &Vec<Vec2>| (3..=MAX_POINTS).contains(&v.len()) && shoelace(v).abs() > 1e-12;
        let points = self.outline.iter().chain(self.avoid.iter().flatten()).chain(&self.lead);
        if !polygon(&self.outline)
            || self.avoid.len() > MAX_AVOID
            || !self.avoid.iter().all(polygon)
            || self.lead.len() > MAX_POINTS
            || !points.into_iter().all(|p| p.is_finite() && p.x.abs() <= 1e12 && p.y.abs() <= 1e12)
        {
            return Err(invalid("The outline of a floor loop is not usable."));
        }
        Ok(())
    }

    /// The tube: one line from the manifold's supply to its return. The only place it is worked out.
    pub fn tube(&self) -> Result<FloorTube> {
        self.validate()?;
        let (mm, turn) = (self.units.mm_per_unit, self.angle_deg.to_radians());
        // Worked out from the first point of the outline: far from the origin nothing is lost.
        let base = self.outline.first().copied().unwrap_or(Vec2::ZERO);
        let grid = |v: &[Vec2]| v.iter().map(|p| (*p - base).rotate(-turn) * mm).collect::<Vec<_>>();
        let region = Region { outline: grid(&self.outline), avoid: self.avoid.iter().map(|a| grid(a)).collect(), edge: self.edge_mm };
        let laid = lay(&region, self.pitch_mm, &grid(&self.lead), self.shape)
            .ok_or_else(|| invalid("There is no room for the tubes of a heated floor here: a smaller spacing or edge, or another outline."))?;
        let (mut path, length) = bent(&laid.corners, self.pitch_mm / 2.0);
        for v in &mut path {
            v.p = base + (v.p / mm).rotate(turn);
        }
        let heated_m2 = laid.cells as f64 * (2.0 * self.pitch_mm / 1000.0).powi(2);
        Ok(FloorTube { path, length_m: length / 1000.0, heated_m2, tube_mm: self.build.tube_mm, depth_mm: self.depth_mm })
    }

    /// The water of the loop, for what it must bring.
    pub fn water(&self, tube: &FloorTube) -> Result<LoopFlow> {
        self.build.hydraulics(self.power_w, self.delta_k, tube.length_m).map_err(|e| invalid(e.to_string()))
    }

    /// The tube, and its mark, length and spacing at the middle of the floor.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        let tube = self.tube()?;
        let text = format!("{} {:.0} m p{:.0}", self.tag, tube.length_m, self.pitch_mm);
        let line = LwPolyline { vertices: tube.path, closed: false, const_width: 0.0, elevation: 0.0, plinegen: false };
        let at = cadcraft_geom::polygon_centroid(&self.outline).unwrap_or(Vec2::ZERO);
        Ok(vec![
            HvacPiece { layer: FLOOR_LOOP_LAYER, kind: EntityKind::LwPolyline(line) },
            HvacPiece { layer: FLOOR_LOOP_LAYER, kind: label(at, self.units.to_units(self.label_height_mm), text) },
        ])
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<FloorLoopParams> {
        let p: FloorLoopParams = xdata::from_xdata(FLOOR_LOOP_APP, FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The floor loop an object is, when it is a block reference that carries usable data of one.
pub fn floor_loop_of(e: &crate::Entity) -> Option<FloorLoopParams> {
    match &e.kind {
        EntityKind::Insert(_) => FloorLoopParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

pub(super) fn floor_loop_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    (name == FLOOR_LOOP_LAYER).then_some(Color::True(Rgb(0xe8, 0x5a, 0x3c)))
}

/// A loop as its manifold is set by: what its water does, and what its valve must take off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopSetting {
    pub handle: String,
    pub tag: String,
    pub manifold: String,
    pub room: String,
    pub pitch_mm: f64,
    pub tube_mm: f64,
    pub wall_mm: f64,
    pub length_m: f64,
    pub power_w: f64,
    pub flow_l_min: f64,
    pub velocity_ms: f64,
    pub loss_kpa: f64,
    /// What its valve must take off so that it loses as much as the worst loop of its manifold, kPa.
    pub to_set_kpa: f64,
}

/// The column headings of the setting table of the manifolds, in English.
pub const LOOP_COLUMNS: [&str; 11] = [
    "Manifold",
    "Loop",
    "Room",
    "Tube (mm)",
    "Tube spacing (mm)",
    "Length (m)",
    "Power (W)",
    "Flow (l/min)",
    "Speed (m/s)",
    "Pressure loss (kPa)",
    "To set at the valve (kPa)",
];

impl LoopSetting {
    /// The outer diameter and the wall of its tube: "16x1.5".
    pub fn tube(&self) -> String {
        format!("{}x{}", self.tube_mm, self.wall_mm)
    }

    /// Its row in the setting table: its texts, then its numbers, in the order of [`LOOP_COLUMNS`].
    pub fn row(&self) -> ([String; 4], [f64; 7]) {
        let to = |v: f64, n: f64| (v * n).round() / n;
        let texts = [self.manifold.clone(), self.tag.clone(), self.room.clone(), self.tube()];
        let loss = [to(self.loss_kpa, 10.0), to(self.to_set_kpa, 10.0)];
        (texts, [self.pitch_mm, to(self.length_m, 10.0), self.power_w, to(self.flow_l_min, 100.0), to(self.velocity_ms, 100.0), loss[0], loss[1]])
    }
}

/// The metres of tube of `loops`, by size, with how many loops.
pub fn floor_tubes(loops: &[LoopSetting]) -> Vec<(String, usize, f64)> {
    let mut out: Vec<(String, usize, f64)> = Vec::new();
    for q in loops {
        let size = q.tube();
        match out.iter_mut().find(|x| x.0 == size) {
            Some(x) => {
                x.1 += 1;
                x.2 += q.length_m;
            }
            None => out.push((size, 1, q.length_m)),
        }
    }
    for x in &mut out {
        x.2 = (x.2 * 10.0).round() / 10.0;
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

impl crate::Drawing {
    /// Adds loop `p`, its points given in the drawing's coordinates.
    pub fn add_floor_loop(&mut self, space: &crate::Space, mut common: crate::Common, mut p: FloorLoopParams) -> Result<Handle> {
        let origin = p.outline.first().copied().ok_or_else(|| invalid("A floor loop needs an outline."))?;
        // To a tenth of a millimetre: short enough to be kept with the object.
        let fine = 10f64.powf(p.units.mm_per_unit.log10().ceil() + 1.0);
        for v in p.outline.iter_mut().chain(p.avoid.iter_mut().flatten()).chain(&mut p.lead) {
            let q = (*v - origin) * fine;
            *v = Vec2::new(q.x.round() / fine, q.y.round() / fine);
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(FLOOR_LOOP_APP, &common.xdata, xdata::to_xdata(FLOOR_LOOP_APP, FORMAT, &p)?);
        common.layer = FLOOR_LOOP_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(FLOOR_LOOP_LAYER);
        self.add(space, common, EntityKind::Insert(crate::Insert { block, insert: v3(origin), ..Default::default() }))
    }

    /// Gives loop `h` the parameters `p` (in the block's coordinates), its tube laid again.
    pub fn regenerate_floor_loop(&mut self, h: Handle, p: &FloorLoopParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(FLOOR_LOOP_APP, &e.common.xdata, xdata::to_xdata(FLOOR_LOOP_APP, FORMAT, p)?);
        self.regenerate_hvac(h, pieces, tags)
    }

    /// The tube of loop `h` in the drawing's coordinates, with the loop.
    pub fn floor_tube(&self, h: Handle) -> Option<(FloorLoopParams, FloorTube)> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(p)) = (&e.kind, floor_loop_of(e)) else { return None };
        let mut tube = p.tube().ok()?;
        for v in &mut tube.path {
            v.p = block_to_world(i, v.p);
            // Seen in a mirror, a bend turns the other way.
            v.bulge *= (i.scale.x * i.scale.y).signum();
        }
        Some((p, tube))
    }

    /// The middle of the floor of loop `h`, in the drawing's coordinates.
    pub fn floor_loop_middle(&self, h: Handle) -> Option<Vec2> {
        let e = self.entity(h)?;
        let (EntityKind::Insert(i), Some(p)) = (&e.kind, floor_loop_of(e)) else { return None };
        cadcraft_geom::polygon_centroid(&p.outline).map(|c| block_to_world(i, c))
    }

    /// The loops of model space with their water, by manifold and mark, and what each valve must take off.
    pub fn loop_settings(&self) -> Vec<LoopSetting> {
        let mut out: Vec<LoopSetting> = self
            .model
            .iter()
            .filter_map(|e| {
                let p = floor_loop_of(e)?;
                let EntityKind::Insert(i) = &e.kind else { return None };
                let mut tube = p.tube().ok()?;
                // As long as it is drawn.
                tube.length_m *= (i.scale.x.abs() + i.scale.y.abs()) / 2.0;
                let w = p.water(&tube).unwrap_or_default();
                Some(LoopSetting {
                    handle: e.handle.hex(),
                    tag: p.tag,
                    manifold: p.manifold,
                    room: p.room,
                    pitch_mm: p.pitch_mm,
                    tube_mm: p.build.tube_mm,
                    wall_mm: p.build.wall_mm,
                    length_m: tube.length_m,
                    power_w: p.power_w,
                    flow_l_min: w.flow_l_min,
                    velocity_ms: w.velocity_ms,
                    loss_kpa: w.loss_kpa,
                    to_set_kpa: 0.0,
                })
            })
            .collect();
        let mut worst: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
        for q in &out {
            let w = worst.entry(q.manifold.clone()).or_default();
            *w = w.max(q.loss_kpa);
        }
        for q in &mut out {
            q.to_set_kpa = worst.get(&q.manifold).copied().unwrap_or(q.loss_kpa) - q.loss_kpa;
        }
        // "C1.10" after "C1.9".
        let number = |t: &str| t.rsplit('.').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        out.sort_by(|a, b| a.manifold.cmp(&b.manifold).then(number(&a.tag).cmp(&number(&b.tag))).then(a.tag.cmp(&b.tag)));
        out
    }
}
