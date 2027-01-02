//! The quantities of one level: each drawing of a building is a floor, so the quantities of a drawing
//! are those of its level. Ducts by direction, section and altitude (lengths and surfaces), fittings
//! (elbows, tees, reducers), accessories, terminals, units, risers, equipment, and by space the
//! terminals it holds and the duct length inside it.
//!
//! Counted from what is drawn; the sizes are the ones sizing wrote, so size the ducts first.

use cadcraft_geom::Vec2;
use cadcraft_hvac::Fitting;
use serde::{Deserialize, Serialize};

use super::xlsx::{SheetCell, Workbook};
use super::{AirDirection, DuctShape, InsulationSide, accessory_of, ahu_of, air_terminal_of, equipment_of, part_of, riser_of, sanitary_of};
use crate::{EntityKind, Result};

/// Weight of one square metre of steel sheet per millimetre of thickness, kg (7.85 kg/dm³).
pub(super) const STEEL_KG_PER_M2_MM: f64 = 7.85;

/// The thickness of the sheet steel of a rigid duct, mm: indicative values by the largest dimension of the section (up to 500 mm: 0.6; to 1000:
/// 0.8; to 1500: 1.0; above: 1.2), which a design office's own table replaces.
pub fn sheet_thickness_mm(p: &super::DuctParams) -> f64 {
    let largest = match p.shape {
        DuctShape::Round => p.diameter_mm,
        DuctShape::Rectangular => p.width_mm.max(p.height_mm),
    };
    match largest {
        l if l <= 500.0 => 0.6,
        l if l <= 1000.0 => 0.8,
        l if l <= 1500.0 => 1.0,
        _ => 1.2,
    }
}

/// Most points sampled along one duct to find the length of it inside a space.
const SAMPLES: usize = 400;

/// The ducts of one direction, one section and one altitude.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctQuantity {
    pub air: AirDirection,
    pub flexible: bool,
    /// The blanket of an acoustic duct (an insulated flexible one), mm: 25 or 50. Its insulation is not counted apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acoustic_mm: Option<f64>,
    /// "Ø200" or "400×250".
    pub section: String,
    /// The altitude of the underside, metres, to the centimetre, when known.
    pub altitude_m: Option<f64>,
    pub count: usize,
    pub length_m: f64,
    /// The outer surface, m²: the perimeter times the length.
    pub area_m2: f64,
    /// The weight of the sheet steel, kg (0 for a flexible duct): the surface times the thickness of the section ([`sheet_thickness_mm`]).
    #[serde(default)]
    pub weight_kg: f64,
}

impl DuctQuantity {
    /// What the duct is made as: rigid, flexible, or acoustic with its blanket (a key of the translated labels).
    pub fn material(&self) -> &'static str {
        match self.acoustic_mm {
            Some(t) if t > 37.5 => "acoustic 50 mm",
            Some(_) => "acoustic 25 mm",
            None if self.flexible => "flexible",
            None => "rigid",
        }
    }
}

/// The insulation of the duct runs that carry their own, by side and thickness.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuctInsulationQuantity {
    /// "Outside" or "Inside".
    pub side: String,
    pub thickness_mm: f64,
    pub length_m: f64,
    /// The surface of the insulation, m²: round the duct for an outside one (its outer perimeter), over the duct's inner surface for an inside one.
    pub area_m2: f64,
    /// The volume of the insulation, m³.
    pub volume_m3: f64,
}

impl PipeQuantity {
    /// The size as it is listed, with `coil` after it when the tube comes pre-insulated.
    pub fn size_listed(&self, coil: &str) -> String {
        if self.pre_insulated { format!("{} ({coil})", self.size) } else { self.size.clone() }
    }
}

/// The pipes of one service and leg, one size and one insulation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeQuantity {
    pub service: super::PipeService,
    pub leg: super::PipeLeg,
    /// "DN50", or "Ø12.7" for a refrigerant tube.
    pub size: String,
    pub insulation_mm: f64,
    /// Coils of copper tube that comes insulated: no surface of insulation is added.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pre_insulated: bool,
    /// The network the pipes are in, or empty.
    #[serde(default)]
    pub network: String,
    pub count: usize,
    pub length_m: f64,
    /// The outer surface of the insulation, m² (0 for a bare pipe).
    #[serde(default)]
    pub insulation_m2: f64,
    /// The volume of the insulation, m³: `t (S - pi t L)` for a thickness `t`, an outer surface `S` and a length `L`.
    #[serde(default)]
    pub insulation_m3: f64,
}

/// A sub-network of pipes the user named (a refrigerant link, a branch): its runs' sizes and their length, counted again apart from the network's sizes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubnetworkQuantity {
    /// What its runs are: "pipe", "duct" or "cable".
    #[serde(default)]
    pub kind: String,
    /// The network it is part of (a duct's air, a cable's circuit), or empty.
    pub network: String,
    pub name: String,
    /// The sizes of its runs, "DN50" or the tubes of a link, in the order met.
    pub sizes: Vec<String>,
    pub count: usize,
    pub length_m: f64,
}

/// Something counted: a fitting, an accessory, equipment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountQuantity {
    pub name: String,
    pub size: String,
    pub count: usize,
    /// The sum of the powers (kW, CV for a VRV unit) of equipment; none for the rest.
    pub power: Option<f64>,
    /// The sum of the weights, kg, of the equipment that has one typed.
    #[serde(default)]
    pub weight_kg: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalQuantity {
    pub model: String,
    pub air: AirDirection,
    pub count: usize,
    /// The flow of each of these terminals, m³/h: a model with several flows has a line for each.
    pub flow_m3h: f64,
}

/// Whether two terminal flows are the same line of a table (the nearest 0.5 m³/h).
fn same_flow(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.5
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitQuantity {
    pub name: String,
    pub kind: String,
    pub supply_m3h: Option<f64>,
    pub extract_m3h: Option<f64>,
    pub fresh_m3h: Option<f64>,
    pub exhaust_m3h: Option<f64>,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub height_mm: Option<f64>,
    /// The weight of the unit, kg, when it is typed.
    #[serde(default)]
    pub weight_kg: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiserQuantity {
    pub name: String,
    pub air: AirDirection,
    pub up: bool,
    pub size: String,
    pub flow_m3h: Option<f64>,
    pub incoming_m3h: Option<f64>,
    /// The vertical run, m, when the riser has a height.
    pub length_m: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceQuantity {
    pub name: String,
    pub area_m2: f64,
    /// The fresh air the space asks, m³/h.
    pub needed_m3h: Option<f64>,
    pub supply_terminals: usize,
    pub supply_m3h: f64,
    pub extract_terminals: usize,
    pub extract_m3h: f64,
    /// The length of duct inside the space, metres, to a few centimetres.
    pub duct_m: f64,
    /// The terminals the space holds, by model.
    #[serde(default)]
    pub terminal_models: Vec<TerminalQuantity>,
    /// The duct inside the space, by direction and section.
    #[serde(default)]
    pub ducts: Vec<SpaceDuct>,
}

/// The length of duct of one direction and one section inside a space.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceDuct {
    pub air: AirDirection,
    pub flexible: bool,
    pub section: String,
    pub length_m: f64,
}

/// The calculation of one network, as sizing computes it now: each run's section, flow, velocity
/// and losses, and the pressure the unit must supply.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteNetwork {
    /// The unit or riser the network starts from.
    pub origin: String,
    pub air: AirDirection,
    pub total_flow_m3h: f64,
    pub required_pa: f64,
    pub segments: Vec<NoteSegment>,
    pub warnings: Vec<String>,
}

/// One run of a [`NoteNetwork`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSegment {
    /// The duct's handle, as it is shown in the drawing's properties.
    pub duct: String,
    pub section: String,
    pub length_m: f64,
    pub flow_m3h: f64,
    pub velocity_ms: f64,
    pub gradient_pa_m: f64,
    pub friction_pa: f64,
    pub fittings_pa: f64,
    pub terminal_pa: f64,
    pub total_pa: f64,
    /// What set the section: velocity, friction, minimum, imposed or largest.
    pub governing: String,
    /// Whether the run is on the critical path (the one that sets the unit's pressure).
    pub critical: bool,
}

/// The calculation note: the networks of the drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcNote {
    pub networks: Vec<NoteNetwork>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub pipe_count: usize,
    pub pipe_length_m: f64,
    pub duct_count: usize,
    pub duct_length_m: f64,
    pub duct_area_m2: f64,
    /// The weight of the sheet steel of the rigid ducts, kg.
    #[serde(default)]
    pub duct_weight_kg: f64,
    /// The outer surface of the pipe insulation, m².
    #[serde(default)]
    pub pipe_insulation_m2: f64,
    /// The volume of the pipe insulation, m³.
    #[serde(default)]
    pub pipe_insulation_m3: f64,
    /// The weight of the equipment and the air handling units that have one typed, kg, and the weight of all that is weighed (those and the sheet steel of
    /// the ducts; the pipes, their fluid and their insulation are not).
    #[serde(default)]
    pub equipment_weight_kg: f64,
    #[serde(default)]
    pub total_weight_kg: f64,
    pub terminals: usize,
    pub equipment: usize,
    /// Vertical length of the risers, m.
    pub riser_length_m: f64,
}

/// The quantities of one level.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Takeoff {
    pub level: String,
    pub ducts: Vec<DuctQuantity>,
    #[serde(default)]
    pub duct_insulation: Vec<DuctInsulationQuantity>,
    pub pipes: Vec<PipeQuantity>,
    /// The sub-networks of pipes, each with its length (its runs are also in `pipes`).
    #[serde(default)]
    pub subnetworks: Vec<SubnetworkQuantity>,
    /// The trunking laid for the air conditioning, by size.
    #[serde(default)]
    pub trunking: Vec<super::TrunkingQuantity>,
    /// The loops of the heated floors, each with its tube and how its manifold is set.
    #[serde(default)]
    pub floor_loops: Vec<super::LoopSetting>,
    pub fittings: Vec<CountQuantity>,
    pub accessories: Vec<CountQuantity>,
    /// The supports of the ducts, the pipes and the cable trays.
    #[serde(default)]
    pub supports: Vec<super::SupportQuantity>,
    /// What the supports made of slotted rail need: rail, rods, brackets, plates, bolts, caps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rails: Vec<super::WorkQuantity>,
    /// The pieces of the ducts marked for the workshop.
    #[serde(default)]
    pub pieces: Vec<super::PieceLine>,
    /// The parts of the pipework (valves, pumps, vessels, refrigerant branches and boxes), by model and size.
    pub parts: Vec<CountQuantity>,
    pub terminals: Vec<TerminalQuantity>,
    pub units: Vec<UnitQuantity>,
    pub risers: Vec<RiserQuantity>,
    pub equipment: Vec<CountQuantity>,
    pub spaces: Vec<SpaceQuantity>,
    pub totals: Totals,
    /// The levels a building total is made of, with each one's totals (empty for one level).
    #[serde(default)]
    pub levels: Vec<LevelTotals>,
    /// What the quantities cost, when prices were given.
    #[serde(default)]
    pub costing: Option<super::Costing>,
}

/// The totals of one level of a building.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelTotals {
    pub level: String,
    pub totals: Totals,
}

/// Counts a pipework part by its model and size.
fn add_part(list: &mut Vec<CountQuantity>, pt: &super::PartParams) {
    let name = if pt.model.is_empty() { pt.kind.name().to_string() } else { pt.model.clone() };
    let size = match (pt.dn_mm, pt.volume_l, pt.outlets) {
        (Some(d), _, _) => format!("DN{d:.0}"),
        (None, Some(v), _) => format!("{v:.0} l"),
        (None, None, n) if n > 0 => format!("{n} outlets"),
        _ => String::new(),
    };
    add_count(list, &name, &size, pt.power_kw);
    // A shell for each piece that is lagged.
    if pt.insulation_mm > 0.0 {
        let shell = match pt.kind {
            super::PartKind::RefnetJoint => "Insulation shell, Y joint",
            super::PartKind::RefnetHeader => "Insulation shell, header",
            _ => "Insulation shell, manifold",
        };
        add_count(list, shell, &format!("{} mm", pt.insulation_mm), None);
    }
}

/// The name and the size a unit is counted under: a manifold by its loops.
fn equipment_line(q: &super::EquipmentParams) -> (String, String) {
    if q.kind == super::EquipmentKind::Manifold {
        return ("Heated floor manifold".into(), format!("{} loops", q.outlets));
    }
    let name = if q.model.is_empty() { q.name.clone() } else { q.model.clone() };
    (name, format!("{:.0}x{:.0}x{:.0}", q.length_mm, q.width_mm, q.height_mm))
}

fn add_count(list: &mut Vec<CountQuantity>, name: &str, size: &str, power: Option<f64>) {
    match list.iter_mut().find(|c| c.name == name && c.size == size) {
        Some(c) => {
            c.count += 1;
            c.power = match (c.power, power) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
        }
        None => list.push(CountQuantity { name: name.into(), size: size.into(), count: 1, power, weight_kg: None }),
    }
}

/// Adds `weight` (kg) to the line of `name` and `size`, which `add_count` has just made or found.
fn add_weight(list: &mut [CountQuantity], name: &str, size: &str, weight: Option<f64>) {
    if let (Some(w), Some(c)) = (weight, list.iter_mut().find(|c| c.name == name && c.size == size)) {
        c.weight_kg = Some(c.weight_kg.unwrap_or(0.0) + w);
    }
}

/// The volume of an insulation `t_mm` thick over `length_m` of pipe whose outer surface is `surface_m2`: `t (S - pi t L)`.
fn insulation_volume_m3(t_mm: f64, surface_m2: f64, length_m: f64) -> f64 {
    let t = t_mm / 1000.0;
    if t <= 0.0 { 0.0 } else { (t * (surface_m2 - std::f64::consts::PI * t * length_m)).max(0.0) }
}

fn air_rank(a: AirDirection) -> usize {
    AirDirection::ALL.iter().position(|x| *x == a).unwrap_or(0)
}

/// What joins a round run to the one it carries straight on from: a sleeve when they are of one diameter and one is flexible (two rigid ones share
/// their 3 m lengths: the sleeves are counted along the runs), a male/male reducer when the diameters differ.
fn join_fitting(fittings: &mut Vec<CountQuantity>, up: &super::DuctParams, p: &super::DuctParams) {
    if (p.diameter_mm - up.diameter_mm).abs() >= 1.0 {
        add_count(fittings, "Reducer, male/male", &format!("{} / {}", up.size_label(), p.size_label()), None);
    } else if !p.goes_on_with(up) {
        add_count(fittings, "Sleeve", &p.size_label(), None);
    }
}

impl crate::Drawing {
    /// The sanitary fixtures, counted with the equipment by kind and size.
    fn count_fixtures(&self, list: &mut Vec<CountQuantity>) {
        for f in self.model.iter().filter_map(|e| sanitary_of(e)) {
            add_count(
                list,
                f.kind.label(),
                &f.volume_l.map_or_else(|| format!("{:.0}x{:.0}", f.width_mm, f.depth_mm), |l| format!("{l:.0} l")),
                None,
            );
        }
    }

    /// A rigid duct on a terminal of another diameter is joined to it by a reducer.
    fn count_neck_reducers(&self, list: &mut Vec<CountQuantity>) {
        for n in self.neck_mismatches().iter().filter(|n| !n.flexible) {
            add_count(list, "Reducer, male/male", &format!("Ø{:.0} / Ø{:.0}", n.duct_mm, n.neck_mm), None);
        }
    }

    /// Press tube comes in bars: a coupling every bar's length along a run.
    fn count_bar_sleeves(&self, list: &mut Vec<CountQuantity>) {
        for e in self.model.iter() {
            let Some((p, ..)) = self.pipe_ends(e.handle) else { continue };
            if p.material.comes_in_bars() && p.service.takes_material(p.material) {
                for _ in 0..((p.length_m() - 0.001) / cadcraft_hvac::PRESS_BAR_M) as usize {
                    add_count(list, "Sleeve", &p.size_text(), None);
                }
            }
        }
    }

    /// The duct ends cut downwards: each has a mesh to make and fix.
    fn count_mesh_ends(&self, list: &mut Vec<CountQuantity>) {
        for p in self.model.iter().filter_map(|e| super::duct_of(e)) {
            for _ in [false, true].into_iter().filter(|end| p.mesh_end_mm(*end).is_some()) {
                add_count(list, "Slanted end with mesh", &format!("{} {}", p.size_label(), p.air.tag()), None);
            }
        }
    }

    /// The quantities of the HVAC objects in model space, for the level named `level`.
    pub fn takeoff(&self, level: &str) -> Result<Takeoff> {
        let mut t = Takeoff { level: level.to_string(), ..Takeoff::default() };
        t.ducts = self.duct_quantities(&mut t.fittings);
        t.duct_insulation = self.duct_insulation_quantities();
        // Elbows and tees: those of each network as it is read, with the section of the run that carries them.
        for net in self.duct_networks()? {
            for (i, seg) in net.network.segments.iter().enumerate() {
                let Some(h) = net.ducts.get(i) else { continue };
                let Some((p, ..)) = self.duct_ends(*h) else { continue };
                for f in &seg.fittings {
                    let name = match f {
                        Fitting::Elbow90 => "Elbow 90°",
                        Fitting::Elbow45 => "Elbow 45°",
                        // One line for a junction, counted on its branch: a tee when the branch is the main run's size, a take-off when it
                        // is smaller (its size given as main / branch).
                        Fitting::TeeBranch => {
                            let main = seg.parent.and_then(|k| net.ducts.get(k)).and_then(|h| self.duct_ends(*h)).map(|(up, ..)| up.size_label());
                            match main.filter(|m| *m != p.size_label()) {
                                Some(m) => {
                                    add_count(&mut t.fittings, "Branch take-off", &format!("{m} / {}", p.size_label()), None);
                                    continue;
                                }
                                None => "Tee",
                            }
                        }
                        _ => continue,
                    };
                    add_count(&mut t.fittings, name, &p.size_label(), None);
                }
                // A round run that carries straight on from the one before it (no tee, no elbow), one of the two rigid: a sleeve when they are of one
                // diameter, a male/male reducer when not (unless the run draws its own reducer, counted with the ducts).
                let turns = seg.fittings.iter().any(|f| matches!(f, Fitting::Elbow90 | Fitting::Elbow45 | Fitting::TeeStraight | Fitting::TeeBranch));
                if let Some((up, ..)) = seg.parent.and_then(|k| net.ducts.get(k)).and_then(|h| self.duct_ends(*h))
                    && !turns
                    && p.reducer.is_none()
                    && !(p.flexible && up.flexible)
                    && p.shape == DuctShape::Round
                    && up.shape == DuctShape::Round
                {
                    join_fitting(&mut t.fittings, &up, &p);
                }
            }
        }
        self.count_neck_reducers(&mut t.fittings);
        for f in self.pipe_fittings() {
            add_count(&mut t.fittings, f.kind.name(), &f.size, None);
        }
        self.count_bar_sleeves(&mut t.fittings);
        self.count_mesh_ends(&mut t.accessories);
        t.fittings.sort_by(|a, b| a.name.cmp(&b.name).then(a.size.cmp(&b.size)));
        // The rest, object by object.
        let mut terminals: Vec<(Vec2, AirDirection, f64, String, u64)> = Vec::new();
        for e in self.model.iter() {
            let EntityKind::Insert(i) = &e.kind else { continue };
            if let Some(a) = accessory_of(e) {
                // A hood is told apart by its size, its length and its air.
                let size = if a.kind == super::AccessoryKind::Hood {
                    format!("{} L{:.0}{}", a.size_text(), a.length_mm, a.air.map_or(String::new(), |x| format!(" {}", x.tag())))
                } else {
                    format!("Ø{:.0} {}", a.diameter_mm, a.flow_text()).trim_end().to_string()
                };
                add_count(&mut t.accessories, &hood_name(&a), &size, None);
            } else if let Some(x) = air_terminal_of(e) {
                let name = self.terminal_label(&x);
                match t.terminals.iter_mut().find(|q| q.model == name && q.air == x.air && same_flow(q.flow_m3h, x.flow_m3h)) {
                    Some(q) => q.count += 1,
                    None => t.terminals.push(TerminalQuantity { model: name.clone(), air: x.air, count: 1, flow_m3h: x.flow_m3h }),
                }
                if x.model.kind.is_ducted() {
                    terminals.push((Vec2::new(i.insert.x, i.insert.y), x.air, x.flow_m3h, name, crate::storey_key(&e.common.xdata)));
                }
            } else if let Some(u) = ahu_of(e) {
                // The hoods drawn on its collars are accessories like the others.
                for (_, _, a) in u.hoods() {
                    let size = format!("{} L{:.0}{}", a.size_text(), a.length_mm, a.air.map_or(String::new(), |x| format!(" {}", x.tag())));
                    add_count(&mut t.accessories, &hood_name(&a), &size, None);
                }
                t.units.push(UnitQuantity {
                    name: u.name.clone(),
                    kind: u.kind.code().into(),
                    supply_m3h: u.flow_m3h,
                    extract_m3h: u.extract_flow_m3h,
                    fresh_m3h: u.fresh_flow_m3h,
                    exhaust_m3h: u.exhaust_flow_m3h,
                    width_mm: u.width_mm,
                    depth_mm: u.depth_mm,
                    height_mm: u.height_mm,
                    weight_kg: u.weight_kg,
                });
            } else if let Some(r) = riser_of(e) {
                t.risers.push(RiserQuantity {
                    name: r.name.clone(),
                    air: r.air,
                    up: r.up,
                    size: r.section().map_or(String::new(), |s| s.label()),
                    flow_m3h: r.flow_m3h,
                    incoming_m3h: r.incoming_flow_m3h,
                    length_m: r.height_mm.map(|h| h / 1000.0),
                });
            } else if let Some(pt) = part_of(e) {
                add_part(&mut t.parts, &pt);
            } else if let Some(q) = equipment_of(e) {
                let (name, size) = equipment_line(&q);
                add_count(&mut t.equipment, &name, &size, q.capacity_kw);
                add_weight(&mut t.equipment, &name, &size, q.weight_kg);
            }
        }
        t.accessories.sort_by(|a, b| a.name.cmp(&b.name).then(a.size.cmp(&b.size)));
        t.parts.sort_by(|a, b| a.name.cmp(&b.name).then(a.size.cmp(&b.size)));
        self.count_fixtures(&mut t.equipment);
        t.equipment.sort_by(|a, b| a.name.cmp(&b.name));
        t.terminals.sort_by(|a, b| air_rank(a.air).cmp(&air_rank(b.air)).then(a.model.cmp(&b.model)));
        // Spaces: the terminals each holds, and the length of duct inside it (sampled along each duct).
        let axes: Vec<(Vec2, Vec2, f64, AirDirection, bool, String, u64)> = self
            .model
            .iter()
            .filter_map(|e| self.duct_ends(e.handle).map(|d| (d, crate::storey_key(&e.common.xdata))))
            .map(|((p, a, b), storey)| (a, b, p.units.mm_per_unit, p.air, p.flexible, p.size_label(), storey))
            .collect();
        for e in self.model.iter() {
            let Some((sp, outline)) = self.space_outline(e.handle) else { continue };
            let mut q = SpaceQuantity { name: sp.name.clone(), area_m2: sp.area_m2(), needed_m3h: sp.flow().ok(), ..SpaceQuantity::default() };
            let storey = crate::storey_key(&e.common.xdata);
            for (at, air, flow, model, _) in terminals.iter().filter(|t| t.4 == storey) {
                if cadcraft_geom::point_in_polygon(&outline, *at) {
                    match q.terminal_models.iter_mut().find(|m| m.model == *model && m.air == *air && same_flow(m.flow_m3h, *flow)) {
                        Some(m) => m.count += 1,
                        None => q.terminal_models.push(TerminalQuantity { model: model.clone(), air: *air, count: 1, flow_m3h: *flow }),
                    }
                    match air {
                        AirDirection::Supply => (q.supply_terminals, q.supply_m3h) = (q.supply_terminals + 1, q.supply_m3h + flow),
                        AirDirection::Extract => (q.extract_terminals, q.extract_m3h) = (q.extract_terminals + 1, q.extract_m3h + flow),
                        _ => {}
                    }
                }
            }
            for (a, b, mm, air, flexible, section, _) in axes.iter().filter(|x| x.6 == storey) {
                let length = a.dist(*b);
                let n = SAMPLES;
                let inside = (0..n).filter(|k| cadcraft_geom::point_in_polygon(&outline, *a + (*b - *a) * ((*k as f64 + 0.5) / n as f64))).count();
                let here = length * mm / 1000.0 * inside as f64 / n as f64;
                q.duct_m += here;
                if inside > 0 {
                    match q.ducts.iter_mut().find(|d| d.air == *air && d.flexible == *flexible && d.section == *section) {
                        Some(d) => d.length_m += here,
                        None => q.ducts.push(SpaceDuct { air: *air, flexible: *flexible, section: section.clone(), length_m: here }),
                    }
                }
            }
            q.duct_m = (q.duct_m * 100.0).round() / 100.0;
            for d in &mut q.ducts {
                d.length_m = (d.length_m * 100.0).round() / 100.0;
            }
            q.ducts.sort_by(|a, b| air_rank(a.air).cmp(&air_rank(b.air)).then(a.section.cmp(&b.section)));
            q.terminal_models.sort_by(|a, b| air_rank(a.air).cmp(&air_rank(b.air)).then(a.model.cmp(&b.model)));
            t.spaces.push(q);
        }
        t.spaces.sort_by(|a, b| a.name.cmp(&b.name));
        t.units.sort_by(|a, b| a.name.cmp(&b.name));
        t.risers.sort_by(|a, b| a.name.cmp(&b.name));
        t.pipes = self.pipe_quantities();
        t.subnetworks = self.subnetwork_quantities();
        t.trunking = self.trunking_quantities(super::TrunkingUsage::Clim);
        t.supports = self.support_quantities();
        t.rails = self.rail_quantities();
        t.pieces = self.duct_pieces().iter().map(super::PieceLine::of).collect();
        t.floor_loops = self.loop_settings();
        // Totals, and lengths to the centimetre.
        for d in &mut t.ducts {
            d.length_m = (d.length_m * 100.0).round() / 100.0;
            d.area_m2 = (d.area_m2 * 100.0).round() / 100.0;
            d.weight_kg = (d.weight_kg * 10.0).round() / 10.0;
        }
        for q in &mut t.pipes {
            q.insulation_m2 = (q.insulation_m2 * 100.0).round() / 100.0;
            q.insulation_m3 = (q.insulation_m3 * 1000.0).round() / 1000.0;
        }
        let equipment_weight_kg =
            t.equipment.iter().filter_map(|c| c.weight_kg).sum::<f64>() + t.units.iter().filter_map(|u| u.weight_kg).sum::<f64>();
        let duct_weight_kg = t.ducts.iter().map(|d| d.weight_kg).sum::<f64>();
        t.totals = Totals {
            pipe_count: t.pipes.iter().map(|q| q.count).sum(),
            pipe_length_m: (t.pipes.iter().map(|q| q.length_m).sum::<f64>() * 100.0).round() / 100.0,
            duct_count: t.ducts.iter().map(|d| d.count).sum(),
            duct_length_m: (t.ducts.iter().map(|d| d.length_m).sum::<f64>() * 100.0).round() / 100.0,
            duct_area_m2: (t.ducts.iter().map(|d| d.area_m2).sum::<f64>() * 100.0).round() / 100.0,
            duct_weight_kg: (t.ducts.iter().map(|d| d.weight_kg).sum::<f64>() * 10.0).round() / 10.0,
            pipe_insulation_m2: (t.pipes.iter().map(|q| q.insulation_m2).sum::<f64>() * 100.0).round() / 100.0,
            pipe_insulation_m3: (t.pipes.iter().map(|q| q.insulation_m3).sum::<f64>() * 1000.0).round() / 1000.0,
            equipment_weight_kg: (equipment_weight_kg * 10.0).round() / 10.0,
            total_weight_kg: ((equipment_weight_kg + duct_weight_kg) * 10.0).round() / 10.0,
            terminals: t.terminals.iter().map(|q| q.count).sum(),
            equipment: t.equipment.iter().map(|c| c.count).sum(),
            riser_length_m: (t.risers.iter().filter_map(|r| r.length_m).sum::<f64>() * 100.0).round() / 100.0,
        };
        Ok(t)
    }
}

impl crate::Drawing {
    /// The ducts of model space by direction, material, section and altitude; the reducers they carry go to `fittings`.
    /// The insulation of the runs that have one: by side and thickness, its length, surface and volume.
    fn duct_insulation_quantities(&self) -> Vec<DuctInsulationQuantity> {
        let mut out: Vec<DuctInsulationQuantity> = Vec::new();
        for e in self.model.iter() {
            let Some((p, ..)) = self.duct_ends(e.handle) else { continue };
            // An acoustic duct is bought insulated: nothing is added round it.
            let Some(ins) = p.insulation.filter(|_| !p.flexible) else { continue };
            let (length_m, t) = (p.length_m(), ins.thickness_mm);
            // Sections in mm: the metal's, and the outer one for an insulation round the duct, the clear one for a lining.
            let (metal_perimeter, metal_area, other_perimeter, other_area) = match p.shape {
                DuctShape::Round => {
                    let d = p.diameter_mm;
                    let o = if ins.side == InsulationSide::Outside { d + 2.0 * t } else { d - 2.0 * t };
                    (std::f64::consts::PI * d, std::f64::consts::PI * d * d / 4.0, std::f64::consts::PI * o, std::f64::consts::PI * o * o / 4.0)
                }
                DuctShape::Rectangular => {
                    let (w, h) = (p.width_mm, p.height_mm);
                    let k = if ins.side == InsulationSide::Outside { 2.0 * t } else { -2.0 * t };
                    (2.0 * (w + h), w * h, 2.0 * (w + h + 2.0 * k), (w + k) * (h + k))
                }
            };
            let (perimeter, volume_mm2) = match ins.side {
                InsulationSide::Outside => (other_perimeter, other_area - metal_area),
                InsulationSide::Inside => (metal_perimeter, metal_area - other_area),
            };
            let (area, volume) = (perimeter / 1000.0 * length_m, volume_mm2 / 1.0e6 * length_m);
            let side = ins.side.name().to_string();
            match out.iter_mut().find(|q| q.side == side && (q.thickness_mm - t).abs() < 0.5) {
                Some(q) => {
                    q.length_m += length_m;
                    q.area_m2 += area;
                    q.volume_m3 += volume;
                }
                None => out.push(DuctInsulationQuantity { side, thickness_mm: t, length_m, area_m2: area, volume_m3: volume }),
            }
        }
        out.sort_by(|a, b| a.side.cmp(&b.side).then(a.thickness_mm.total_cmp(&b.thickness_mm)));
        out
    }

    fn duct_quantities(&self, fittings: &mut Vec<CountQuantity>) -> Vec<DuctQuantity> {
        // Ducts, by direction, material, section and altitude.
        let laid = super::laid_ducts(self);
        let mut ducts = Vec::new();
        let mut out: Vec<DuctQuantity> = Vec::new();
        for e in self.model.iter() {
            let Some((p, ..)) = self.duct_ends(e.handle) else { continue };
            let length_m = p.length_m();
            let perimeter_m = match p.shape {
                DuctShape::Round => std::f64::consts::PI * p.diameter_mm / 1000.0,
                DuctShape::Rectangular => 2.0 * (p.width_mm + p.height_mm) / 1000.0,
            };
            let weight = if p.flexible { 0.0 } else { perimeter_m * length_m * sheet_thickness_mm(&p) * STEEL_KG_PER_M2_MM };
            ducts.push((
                p.air,
                p.flexible,
                p.acoustic_mm(),
                p.size_label(),
                p.altitude_mm().or_else(|| laid.get(&e.handle).copied()).map(|mm| (mm / 10.0).round() / 100.0),
                length_m,
                perimeter_m * length_m,
                weight,
            ));
            for _ in 0..p.sleeve_count() {
                add_count(fittings, "Sleeve", &p.size_label(), None);
            }
            if let Some(r) = &p.reducer {
                add_count(fittings, "Reducer", &format!("{} / {}", r.from_label(), p.size_label()), None);
            }
        }
        for (air, flexible, acoustic_mm, section, altitude_m, length_m, area_m2, weight_kg) in ducts {
            match out
                .iter_mut()
                .find(|d| (d.air, d.flexible, d.acoustic_mm, &d.section, d.altitude_m) == (air, flexible, acoustic_mm, &section, altitude_m))
            {
                Some(d) => {
                    d.count += 1;
                    d.length_m += length_m;
                    d.area_m2 += area_m2;
                    d.weight_kg += weight_kg;
                }
                None => out.push(DuctQuantity { air, flexible, acoustic_mm, section, altitude_m, count: 1, length_m, area_m2, weight_kg }),
            }
        }
        out.sort_by(|a, b| {
            air_rank(a.air)
                .cmp(&air_rank(b.air))
                .then(a.flexible.cmp(&b.flexible))
                .then(a.section.cmp(&b.section))
                .then(a.altitude_m.partial_cmp(&b.altitude_m).unwrap_or(std::cmp::Ordering::Equal))
        });
        out
    }
}

/// A label in `lang` ("fr" for French, any other language is English).
pub(super) fn tr(lang: &str, key: &str) -> String {
    if !lang.to_ascii_lowercase().starts_with("fr") {
        return key.to_string();
    }
    if let Some(n) = key.strip_suffix(" loops") {
        return format!("{n} boucles");
    }
    if let Some(name) = super::model_names::french(key) {
        return name;
    }
    let fr = match key {
        "Heated floor manifold" => "Collecteur de plancher chauffant",
        "Summary" => "Récapitulatif",
        "Weight (kg)" => "Poids (kg)",
        "Duct weight (kg)" => "Poids des gaines (kg)",
        "Pipe insulation (m²)" => "Isolant de tuyauterie (m²)",
        "Pipe insulation (m³)" => "Isolant de tuyauterie (m³)",
        "Equipment weight (kg)" => "Poids des équipements (kg)",
        "Total weight (kg)" => "Poids total (kg)",
        "Insulation (m²)" => "Isolant (m²)",
        "Levels" => "Niveaux",
        "Cost" => "Prix",
        "Group" => "Groupe",
        "Label" => "Désignation",
        "Unit" => "Unité",
        "Quantity" => "Quantité",
        "Unit price" => "Prix unitaire",
        "Unpriced lines" => "Lignes sans prix",
        "each" => "pièce",
        "Duct insulation" => "Isolant de gaine",
        "Pipe insulation" => "Isolant de tuyauterie",
        "Fitting" => "Raccord",
        "Accessory" => "Accessoire",
        "Pipework part" => "Pièce de tuyauterie",
        "Ducts" => "Gaines",
        "Pipes" => "Tuyauteries",
        "Cables" => "Câbles",
        "Sub-networks" => "Sous-réseaux",
        "Trunking" => "Goulottes",
        "Heated floors" => "Planchers chauffants",
        "Loops" => "Boucles",
        "Loop" => "Boucle",
        "Manifold" => "Collecteur",
        "Room" => "Pièce",
        "Tube (mm)" => "Tube (mm)",
        "Tube spacing (mm)" => "Pas (mm)",
        "Power (W)" => "Puissance (W)",
        "Flow (l/min)" => "Débit (l/min)",
        "Speed (m/s)" => "Vitesse (m/s)",
        "Pressure loss (kPa)" => "Perte de charge (kPa)",
        "To set at the valve (kPa)" => "À régler à la vanne (kPa)",
        "2 m lengths" => "Barres de 2 m",
        "Couplers" => "Manchons",
        "Supports" => "Supports",
        "Rails and brackets" => "Rails et équerres",
        "Rail support" => "Support en rail",
        "Rail" => "Rail",
        "Hung on threaded rods" => "Suspendu par tiges filetées",
        "Hung on rails" => "Suspendu par rails",
        "On wall brackets" => "Consoles murales",
        "Frame on the floor" => "Cadre au sol",
        "Large, 2 + 2 holes" => "Grande, 2 + 2 trous",
        "Small, 1 + 1 hole" => "Petite, 1 + 1 trou",
        "Threaded rod" => "Tige filetée",
        "length to measure" => "longueur à mesurer",
        "Nut" => "Écrou",
        "Square washer" => "Rondelle carrée",
        "Rail bracket" => "Équerre de rail",
        "Bolt with its slot nut" => "Boulon avec son écrou de rail",
        "Plate for an upright rail" => "Platine de montant",
        "Wall plate of an arm" => "Platine murale de console",
        "Strut under an arm" => "Jambe de force",
        "Plug or anchor" => "Cheville ou ancrage",
        "Rail end cap" => "Capuchon de rail",
        "Support leg" => "Pied",
        "Weighted feet" => "Pieds lestés",
        "Object" => "Objet",
        "Part" => "Pièce",
        "Mass (kg)" => "Masse (kg)",
        "Support" => "Support",
        "Run held" => "Tronçon porté",
        "Greatest spacing (m)" => "Espacement maximal (m)",
        "Spacing" => "Espacement",
        "to be confirmed" => "à confirmer",
        "given" => "donné",
        "Trapeze hanger" => "Suspente trapèze",
        "Pipe clamp on a rod" => "Collier sur tige",
        "Wall bracket" => "Console murale",
        "H frame on two feet" => "Support en H sur pieds",
        "Pipe" => "Tuyau",
        "Cable tray" => "Chemin de câbles",
        "Flat elbows" => "Coudes plats",
        "Elbows up or down" => "Coudes de montée ou descente",
        "Tees" => "Tés",
        "End caps" => "Embouts",
        "Vertical lengths" => "Montées et descentes",
        "Sub-network" => "Sous-réseau",
        "Sizes" => "Tailles",
        "Network" => "Réseau",
        "Pipe count" => "Nombre de tuyaux",
        "Pipe length (m)" => "Longueur de tuyauterie (m)",
        "Service" => "Service",
        "Leg" => "Branche",
        "Insulation (mm)" => "Isolant (mm)",
        "Fabrication pieces" => "Pièces à fabriquer",
        "Mark" => "Repère",
        "Detail" => "Détail",
        "Length (mm)" => "Longueur (mm)",
        "Straight duct" => "Gaine droite",
        "Flexible duct" => "Gaine souple",
        "Elbow" => "Coude",
        "Duct offset" => "Dévoiement",
        "chilledWater" => "Eau glacée",
        "hotWater" => "Eau chaude",
        "changeOver" => "Change-over",
        "condensate" => "Condensats",
        "refrigerantLiquid" => "Frigorifique liquide",
        "refrigerantGas" => "Frigorifique gaz",
        "pipe-supply" => "Départ",
        "pipe-return" => "Retour",
        "Fittings and accessories" => "Raccords et accessoires",
        "Terminals" => "Bouches",
        "Units and equipment" => "Appareils",
        "Spaces" => "Locaux",
        "Space detail" => "Détail des locaux",
        "Calculation note" => "Note de calcul",
        "Level" => "Niveau",
        "Air" => "Air",
        "Material" => "Matière",
        "rigid" => "rigide",
        "flexible" => "souple",
        "pre-insulated coil" => "couronne pré-isolée",
        "acoustic 25 mm" => "isophonique 25 mm",
        "acoustic 50 mm" => "isophonique 50 mm",
        "Section" => "Section",
        "Altitude (m)" => "Altitude (m)",
        "Count" => "Nombre",
        "Length (m)" => "Longueur (m)",
        "Area (m²)" => "Surface (m²)",
        "Total" => "Total",
        "Fittings" => "Raccords",
        "Pipework parts" => "Accessoires de tuyauterie",
        "Accessories" => "Accessoires",
        "Name" => "Désignation",
        "Size" => "Dimensions",
        "Power" => "Puissance",
        "Model" => "Modèle",
        "Flow (m³/h)" => "Débit (m³/h)",
        "Units" => "Centrales",
        "Type" => "Type",
        "Supply (m³/h)" => "Soufflage (m³/h)",
        "Extract (m³/h)" => "Reprise (m³/h)",
        "Fresh air (m³/h)" => "Air neuf (m³/h)",
        "Exhaust (m³/h)" => "Rejet (m³/h)",
        "Width (mm)" => "Largeur (mm)",
        "Depth (mm)" => "Profondeur (mm)",
        "Height (mm)" => "Hauteur (mm)",
        "Risers" => "Colonnes",
        "Way" => "Sens",
        "up" => "monte",
        "down" => "descend",
        "From other floors (m³/h)" => "Venant des autres étages (m³/h)",
        "Height (m)" => "Hauteur (m)",
        "Equipment" => "Équipements",
        "Terminals in the space" => "Bouches du local",
        "Space" => "Local",
        "Area" => "Surface",
        "Needed (m³/h)" => "Besoin (m³/h)",
        "Supply terminals" => "Bouches de soufflage",
        "Extract terminals" => "Bouches de reprise",
        "Duct inside (m)" => "Gaine dans le local (m)",
        "Kind" => "Nature",
        "Terminal" => "Bouche",
        "Duct" => "Gaine",
        "Duct count" => "Nombre de gaines",
        "Duct length (m)" => "Longueur de gaine (m)",
        "Duct area (m²)" => "Surface de gaine (m²)",
        "Riser height (m)" => "Hauteur de colonnes (m)",
        "Origin" => "Origine",
        "Total flow (m³/h)" => "Débit total (m³/h)",
        "Pressure to supply (Pa)" => "Pression à fournir (Pa)",
        "Velocity (m/s)" => "Vitesse (m/s)",
        "Gradient (Pa/m)" => "Perte linéique (Pa/m)",
        "Friction (Pa)" => "Frottement (Pa)",
        "Fittings (Pa)" => "Raccords (Pa)",
        "Terminal (Pa)" => "Bouche (Pa)",
        "Total (Pa)" => "Total (Pa)",
        "Set by" => "Imposé par",
        "Critical path" => "Chemin critique",
        "yes" => "oui",
        "velocity" => "vitesse",
        "friction" => "perte de charge",
        "minimum" => "diamètre minimal",
        "imposed" => "imposé",
        "largest" => "plus grande taille",
        "Warnings" => "Avertissements",
        "Elbow 90°" => "Coude 90°",
        "Insulation shell, Y joint" => "Coque isolante, piquage Y",
        "Insulation shell, header" => "Coque isolante, nourrice",
        "Insulation shell, manifold" => "Coque isolante, collecteur",
        "Elbow 45°" => "Coude 45°",
        "WC, wall-hung" => "WC suspendu",
        "WC, floor-standing" => "WC au sol",
        "WC, accessible" => "WC PMR",
        "Urinal" => "Urinoir",
        "Washbasin" => "Lavabo",
        "Hand basin" => "Lave-mains",
        "Double basin" => "Double vasque",
        "Sink, one bowl" => "Évier 1 bac",
        "Sink, two bowls" => "Évier 2 bacs",
        "Shower tray" => "Receveur de douche",
        "Bath" => "Baignoire",
        "Bidet" => "Bidet",
        "Slop sink" => "Vidoir",
        "Floor drain" => "Siphon de sol",
        "Washing machine" => "Lave-linge",
        "Dishwasher" => "Lave-vaisselle",
        "Water heater" => "Chauffe-eau",
        "Draw-off tap" => "Robinet de puisage",
        "Tee" => "Té",
        "Branch take-off" => "Piquage",
        "Reducer" => "Réducteur",
        "Sleeve" => "Manchon",
        "Reducer, male/male" => "Réduction mâle/mâle",
        "damper" => "Registre",
        "fireDamper" => "Clapet coupe-feu",
        "silencer" => "Silencieux",
        "flexConnector" => "Manchette souple",
        "hood" => "Sortie couverte",
        "motorDamper" => "Registre motorisé",
        "vavBox" => "Boîte à débit variable",
        "constantFlow" => "Manchon de régulation",
        "Hood with bird mesh" => "Capot avec grillage anti-volatiles",
        "Gooseneck" => "Col de cygne",
        "Slanted end with mesh" => "Sifflet avec grillage",
        "Roof cap" => "Chapeau de toiture",
        "supply" => "Soufflage",
        "extract" => "Reprise",
        "fresh" => "Air neuf",
        "exhaust" => "Rejet",
        "Run the sizing first: the sections are the ones it wrote." => "Dimensionner les gaines d'abord : les sections sont celles qu'il a écrites.",
        other => other,
    };
    fr.to_string()
}

impl Takeoff {
    /// The sheet of the trunking, when there is some.
    fn trunking_sheet(&self, wb: &mut Workbook, lang: &str) -> Result<()> {
        if self.trunking.is_empty() {
            return Ok(());
        }
        wb.sheet(&tr(lang, "Trunking"), super::trunking::trunking_sheet_rows(&super::TRUNKING_COLUMNS, &self.trunking, |k| tr(lang, k)))
    }

    /// The sheet of the supports, when there are some.
    fn support_sheet(&self, wb: &mut Workbook, lang: &str) -> Result<()> {
        use SheetCell as C;
        if self.supports.is_empty() {
            return Ok(());
        }
        let t = |k: &str| tr(lang, k);
        let mut rows = vec![super::SUPPORT_COLUMNS.iter().map(|c| C::head(t(c))).collect::<Vec<_>>()];
        rows.extend(self.supports.iter().map(|q| {
            vec![
                C::text(t(&q.name)),
                C::text(t(&q.run)),
                C::text(q.size.clone()),
                q.spacing_m().map_or_else(|| C::text("—".to_string()), C::Num),
                C::text(t(q.spacing_state())),
                C::Num(q.count as f64),
            ]
        }));
        wb.sheet(&t("Supports"), rows)
    }

    /// The sheet of the rails and of what goes with them, when there are some.
    fn rail_sheet(&self, wb: &mut Workbook, lang: &str) -> Result<()> {
        use SheetCell as C;
        if self.rails.is_empty() {
            return Ok(());
        }
        let t = |k: &str| tr(lang, k);
        let num = |v: Option<f64>| v.map_or_else(|| C::text(""), |v| C::Num((v * 100.0).round() / 100.0));
        let mut rows = vec![super::RAIL_COLUMNS.iter().map(|c| C::head(t(c))).collect::<Vec<_>>()];
        rows.extend(self.rails.iter().map(|q| {
            let count = num(q.count.map(|n| n as f64));
            vec![C::text(t(&q.object)), C::text(t(&q.item)), C::text(t(&q.detail)), count, num(q.length_m), num(q.mass_kg)]
        }));
        wb.sheet(&t("Rails and brackets"), rows)
    }

    /// The sheet of the heated floors: the metres of tube, then how each manifold is set.
    fn floor_sheet(&self, wb: &mut Workbook, lang: &str) -> Result<()> {
        use SheetCell as C;
        if self.floor_loops.is_empty() {
            return Ok(());
        }
        let head = |names: &[&str]| names.iter().map(|c| C::head(tr(lang, c))).collect::<Vec<_>>();
        let mut rows = vec![head(&["Tube (mm)", "Loops", "Length (m)"])];
        rows.extend(super::floor_tubes(&self.floor_loops).into_iter().map(|(size, n, m)| vec![C::text(size), C::Num(n as f64), C::Num(m)]));
        rows.push(vec![]);
        rows.push(head(&super::LOOP_COLUMNS));
        for q in &self.floor_loops {
            let (texts, numbers) = q.row();
            rows.push(texts.into_iter().map(C::text).chain(numbers.into_iter().map(C::Num)).collect());
        }
        wb.sheet(&tr(lang, "Heated floors"), rows)
    }

    /// The sheet of the sub-networks of pipes, when there are some.
    fn subnetwork_sheet(&self, wb: &mut Workbook, lang: &str) -> Result<()> {
        use SheetCell as C;
        if self.subnetworks.is_empty() {
            return Ok(());
        }
        let t = |k: &str| tr(lang, k);
        let mut rows = vec![["Kind", "Network", "Sub-network", "Sizes", "Count", "Length (m)"].iter().map(|c| C::head(t(c))).collect::<Vec<_>>()];
        for q in &self.subnetworks {
            rows.push(vec![
                C::text(t(subnetwork_kind(&q.kind))),
                C::text(q.network.clone()),
                C::text(q.name.clone()),
                C::text(q.sizes.join(" + ")),
                C::Num(q.count as f64),
                C::Num((q.length_m * 100.0).round() / 100.0),
            ]);
        }
        wb.sheet(&t("Sub-networks"), rows)
    }

    /// The quantities as an Excel workbook (.xlsx): a summary, one sheet each for the ducts, the
    /// fittings and accessories, the terminals, the units and equipment, the spaces (summary and
    /// detail) and, when `note` is given, the calculation note. Labels in `lang` ("fr", else English).
    pub fn to_xlsx(&self, note: Option<&CalcNote>, lang: &str) -> Result<Vec<u8>> {
        use SheetCell as C;
        let t = |k: &str| tr(lang, k);
        let air = |a: AirDirection| t(a.name());
        let head = |cols: &[&str]| cols.iter().map(|c| C::head(t(c))).collect::<Vec<_>>();
        let mut wb = Workbook::new();
        // Summary.
        let num = |v: f64| C::Num((v * 100.0).round() / 100.0);
        let rows = vec![
            vec![C::head(t("Level")), C::text(self.level.clone())],
            vec![],
            vec![C::head(t("Duct count")), C::Num(self.totals.duct_count as f64)],
            vec![C::head(t("Duct length (m)")), num(self.totals.duct_length_m)],
            vec![C::head(t("Duct area (m²)")), num(self.totals.duct_area_m2)],
            vec![C::head(t("Duct weight (kg)")), num(self.totals.duct_weight_kg)],
            vec![C::head(t("Terminals")), C::Num(self.totals.terminals as f64)],
            vec![C::head(t("Equipment")), C::Num(self.totals.equipment as f64)],
            vec![C::head(t("Riser height (m)")), num(self.totals.riser_length_m)],
            vec![C::head(t("Pipe count")), C::Num(self.totals.pipe_count as f64)],
            vec![C::head(t("Pipe length (m)")), num(self.totals.pipe_length_m)],
            vec![C::head(t("Pipe insulation (m²)")), num(self.totals.pipe_insulation_m2)],
            vec![C::head(t("Pipe insulation (m³)")), num(self.totals.pipe_insulation_m3)],
            vec![C::head(t("Equipment weight (kg)")), num(self.totals.equipment_weight_kg)],
            vec![C::head(t("Total weight (kg)")), num(self.totals.total_weight_kg)],
            vec![],
            vec![C::text(t("Run the sizing first: the sections are the ones it wrote."))],
        ];
        let mut rows = rows;
        if !self.levels.is_empty() {
            rows.push(vec![]);
            rows.push(head(&["Levels", "Duct length (m)", "Duct weight (kg)", "Pipe length (m)", "Pipe insulation (m²)", "Terminals"]));
            for l in &self.levels {
                let x = &l.totals;
                rows.push(vec![
                    C::text(l.level.clone()),
                    num(x.duct_length_m),
                    num(x.duct_weight_kg),
                    num(x.pipe_length_m),
                    num(x.pipe_insulation_m2),
                    C::Num(x.terminals as f64),
                ]);
            }
        }
        wb.sheet(&t("Summary"), rows)?;
        // Ducts.
        let mut rows = vec![head(&["Air", "Material", "Section", "Altitude (m)", "Count", "Length (m)", "Area (m²)", "Weight (kg)"])];
        for d in &self.ducts {
            rows.push(vec![
                C::text(air(d.air)),
                C::text(t(d.material())),
                C::text(d.section.clone()),
                C::opt(d.altitude_m),
                C::Num(d.count as f64),
                num(d.length_m),
                num(d.area_m2),
                num(d.weight_kg),
            ]);
        }
        rows.push(vec![
            C::head(t("Total")),
            C::Empty,
            C::Empty,
            C::Empty,
            C::Num(self.totals.duct_count as f64),
            num(self.totals.duct_length_m),
            num(self.totals.duct_area_m2),
            num(self.totals.duct_weight_kg),
        ]);
        wb.sheet(&t("Ducts"), rows)?;
        if !self.duct_insulation.is_empty() {
            let mut rows = vec![head(&["Side", "Thickness (mm)", "Length (m)", "Area (m²)", "Volume (m³)"])];
            for q in &self.duct_insulation {
                rows.push(vec![C::text(t(&q.side)), num(q.thickness_mm), num(q.length_m), num(q.area_m2), num(q.volume_m3)]);
            }
            wb.sheet(&t("Duct insulation"), rows)?;
        }
        // Pipes.
        let mut rows = vec![head(&["Network", "Service", "Leg", "Size", "Insulation (mm)", "Count", "Length (m)", "Insulation (m²)"])];
        for q in &self.pipes {
            rows.push(vec![
                C::text(q.network.clone()),
                C::text(t(q.service.name())),
                C::text(if q.service.has_legs() { t(&format!("pipe-{}", q.leg.name())) } else { String::new() }),
                C::text(q.size_listed(&t("pre-insulated coil"))),
                num(q.insulation_mm),
                C::Num(q.count as f64),
                num(q.length_m),
                num(q.insulation_m2),
            ]);
        }
        rows.push(vec![
            C::head(t("Total")),
            C::Empty,
            C::Empty,
            C::Empty,
            C::Empty,
            C::Num(self.totals.pipe_count as f64),
            num(self.totals.pipe_length_m),
            num(self.totals.pipe_insulation_m2),
        ]);
        wb.sheet(&t("Pipes"), rows)?;
        self.subnetwork_sheet(&mut wb, lang)?;
        self.trunking_sheet(&mut wb, lang)?;
        self.support_sheet(&mut wb, lang)?;
        self.rail_sheet(&mut wb, lang)?;
        super::duct_pieces::piece_sheet(&self.pieces, &mut wb, lang)?;
        self.floor_sheet(&mut wb, lang)?;
        // Fittings and accessories.
        let mut rows = Vec::new();
        for (title, list) in [("Fittings", &self.fittings), ("Accessories", &self.accessories), ("Pipework parts", &self.parts)] {
            if !rows.is_empty() {
                rows.push(vec![]);
            }
            rows.push(vec![C::head(t(title))]);
            rows.push(head(&["Name", "Size", "Count"]));
            for c in list {
                rows.push(vec![C::text(t(&c.name)), C::text(c.size.clone()), C::Num(c.count as f64)]);
            }
        }
        wb.sheet(&t("Fittings and accessories"), rows)?;
        // Terminals.
        let mut rows = vec![head(&["Model", "Air", "Count", "Flow (m³/h)"])];
        for q in &self.terminals {
            rows.push(vec![C::text(q.model.clone()), C::text(air(q.air)), C::Num(q.count as f64), num(q.flow_m3h)]);
        }
        wb.sheet(&t("Terminals"), rows)?;
        // Units, risers, equipment.
        let mut rows = vec![vec![C::head(t("Units"))]];
        rows.push(head(&[
            "Name",
            "Type",
            "Supply (m³/h)",
            "Extract (m³/h)",
            "Fresh air (m³/h)",
            "Exhaust (m³/h)",
            "Width (mm)",
            "Depth (mm)",
            "Height (mm)",
        ]));
        for u in &self.units {
            rows.push(vec![
                C::text(u.name.clone()),
                C::text(u.kind.clone()),
                C::opt(u.supply_m3h),
                C::opt(u.extract_m3h),
                C::opt(u.fresh_m3h),
                C::opt(u.exhaust_m3h),
                num(u.width_mm),
                num(u.depth_mm),
                C::opt(u.height_mm),
            ]);
        }
        rows.push(vec![]);
        rows.push(vec![C::head(t("Risers"))]);
        rows.push(head(&["Name", "Air", "Way", "Section", "Flow (m³/h)", "From other floors (m³/h)", "Height (m)"]));
        for r in &self.risers {
            rows.push(vec![
                C::text(r.name.clone()),
                C::text(air(r.air)),
                C::text(t(if r.up { "up" } else { "down" })),
                C::text(r.size.clone()),
                C::opt(r.flow_m3h),
                C::opt(r.incoming_m3h),
                C::opt(r.length_m),
            ]);
        }
        rows.push(vec![]);
        rows.push(vec![C::head(t("Equipment"))]);
        rows.push(head(&["Name", "Size", "Count", "Power", "Weight (kg)"]));
        for c in &self.equipment {
            rows.push(vec![C::text(t(&c.name)), C::text(t(&c.size)), C::Num(c.count as f64), C::opt(c.power), C::opt(c.weight_kg)]);
        }
        wb.sheet(&t("Units and equipment"), rows)?;
        // Spaces: the summary, then the detail of what each holds.
        let mut rows = vec![head(&[
            "Space",
            "Area",
            "Needed (m³/h)",
            "Supply terminals",
            "Supply (m³/h)",
            "Extract terminals",
            "Extract (m³/h)",
            "Duct inside (m)",
        ])];
        for q in &self.spaces {
            rows.push(vec![
                C::text(q.name.clone()),
                num(q.area_m2),
                C::opt(q.needed_m3h),
                C::Num(q.supply_terminals as f64),
                num(q.supply_m3h),
                C::Num(q.extract_terminals as f64),
                num(q.extract_m3h),
                num(q.duct_m),
            ]);
        }
        wb.sheet(&t("Spaces"), rows)?;
        let mut rows = vec![head(&["Space", "Kind", "Air", "Name", "Count", "Length (m)", "Flow (m³/h)"])];
        for q in &self.spaces {
            for m in &q.terminal_models {
                rows.push(vec![
                    C::text(q.name.clone()),
                    C::text(t("Terminal")),
                    C::text(air(m.air)),
                    C::text(m.model.clone()),
                    C::Num(m.count as f64),
                    C::Empty,
                    num(m.flow_m3h),
                ]);
            }
            for d in &q.ducts {
                let name = if d.flexible { format!("{} ({})", d.section, t("flexible")) } else { d.section.clone() };
                rows.push(vec![C::text(q.name.clone()), C::text(t("Duct")), C::text(air(d.air)), C::text(name), C::Empty, num(d.length_m), C::Empty]);
            }
        }
        wb.sheet(&t("Space detail"), rows)?;
        // The cost, when prices were given.
        if let Some(c) = &self.costing {
            let mut rows = vec![head(&["Group", "Label", "Unit", "Quantity", "Unit price", "Total"])];
            for l in &c.lines {
                rows.push(vec![
                    C::text(t(&l.group)),
                    C::text(l.label_in(t)),
                    C::text(t(&l.unit)),
                    num(l.quantity),
                    C::opt(l.unit_price),
                    C::opt(l.total),
                ]);
            }
            rows.push(vec![C::head(t("Total")), C::Empty, C::Empty, C::Empty, C::Empty, num(c.total)]);
            rows.push(vec![C::head(t("Unpriced lines")), C::Empty, C::Empty, C::Empty, C::Empty, C::Num(c.unpriced as f64)]);
            wb.sheet(&t("Cost"), rows)?;
        }
        // The calculation note.
        if let Some(note) = note {
            let mut rows = Vec::new();
            for n in &note.networks {
                if !rows.is_empty() {
                    rows.push(vec![]);
                }
                rows.push(vec![
                    C::head(t("Origin")),
                    C::text(n.origin.clone()),
                    C::head(t("Air")),
                    C::text(air(n.air)),
                    C::head(t("Total flow (m³/h)")),
                    num(n.total_flow_m3h),
                    C::head(t("Pressure to supply (Pa)")),
                    num(n.required_pa),
                ]);
                rows.push(head(&[
                    "Duct",
                    "Section",
                    "Length (m)",
                    "Flow (m³/h)",
                    "Velocity (m/s)",
                    "Gradient (Pa/m)",
                    "Friction (Pa)",
                    "Fittings (Pa)",
                    "Terminal (Pa)",
                    "Total (Pa)",
                    "Set by",
                    "Critical path",
                ]));
                for g in &n.segments {
                    rows.push(vec![
                        C::text(g.duct.clone()),
                        C::text(g.section.clone()),
                        num(g.length_m),
                        num(g.flow_m3h),
                        num(g.velocity_ms),
                        num(g.gradient_pa_m),
                        num(g.friction_pa),
                        num(g.fittings_pa),
                        num(g.terminal_pa),
                        num(g.total_pa),
                        C::text(t(&g.governing)),
                        if g.critical { C::text(t("yes")) } else { C::Empty },
                    ]);
                }
                for w in &n.warnings {
                    rows.push(vec![C::head(t("Warnings")), C::text(w.clone())]);
                }
            }
            wb.sheet(&t("Calculation note"), rows)?;
        }
        wb.to_bytes()
    }

    /// The quantities as a spreadsheet, `;` between cells (and a comma for the decimal point when
    /// `decimal_comma` is set, as a French spreadsheet reads it), one block per kind of object.
    pub fn to_csv(&self, decimal_comma: bool) -> String {
        let num = |v: f64| {
            let t = format!("{v}");
            if decimal_comma { t.replace('.', ",") } else { t }
        };
        let opt = |v: Option<f64>| v.map_or(String::new(), num);
        let air = |a: AirDirection| a.name().to_string();
        let cell = |t: &str| {
            if t.contains([';', '"', '\n']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() }
        };
        let mut out = String::new();
        let mut row = |cols: &[String]| {
            out.push_str(&cols.iter().map(|c| cell(c)).collect::<Vec<_>>().join(";"));
            out.push('\n');
        };
        row(&["Level".into(), self.level.clone()]);
        row(&[]);
        row(&["Ducts".into()]);
        row(&[
            "Air".into(),
            "Material".into(),
            "Section".into(),
            "Altitude (m)".into(),
            "Count".into(),
            "Length (m)".into(),
            "Area (m2)".into(),
            "Weight (kg)".into(),
        ]);
        for d in &self.ducts {
            row(&[
                air(d.air),
                d.material().into(),
                d.section.clone(),
                opt(d.altitude_m),
                d.count.to_string(),
                num(d.length_m),
                num(d.area_m2),
                num(d.weight_kg),
            ]);
        }
        row(&[
            "Total".into(),
            String::new(),
            String::new(),
            String::new(),
            self.totals.duct_count.to_string(),
            num(self.totals.duct_length_m),
            num(self.totals.duct_area_m2),
            num(self.totals.duct_weight_kg),
        ]);
        if !self.duct_insulation.is_empty() {
            row(&[]);
            row(&["Duct insulation".into()]);
            row(&["Side".into(), "Thickness (mm)".into(), "Length (m)".into(), "Area (m2)".into(), "Volume (m3)".into()]);
            for q in &self.duct_insulation {
                row(&[q.side.clone(), num(q.thickness_mm), num(q.length_m), num(q.area_m2), num(q.volume_m3)]);
            }
        }
        row(&[]);
        row(&["Pipes".into()]);
        row(&["Network".into(), "Service".into(), "Leg".into(), "Size".into(), "Insulation (mm)".into(), "Count".into(), "Length (m)".into()]);
        for q in &self.pipes {
            row(&[
                q.network.clone(),
                q.service.name().into(),
                (if q.service.has_legs() { q.leg.name() } else { "" }).into(),
                q.size.clone(),
                num(q.insulation_mm),
                q.count.to_string(),
                num(q.length_m),
            ]);
        }
        row(&[
            "Total".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            self.totals.pipe_count.to_string(),
            num(self.totals.pipe_length_m),
        ]);
        if !self.subnetworks.is_empty() {
            row(&[]);
            row(&["Sub-networks".into()]);
            row(&["Kind".into(), "Network".into(), "Sub-network".into(), "Sizes".into(), "Count".into(), "Length (m)".into()]);
            for q in &self.subnetworks {
                row(&[subnetwork_kind(&q.kind).into(), q.network.clone(), q.name.clone(), q.sizes.join(" + "), q.count.to_string(), num(q.length_m)]);
            }
        }
        if !self.trunking.is_empty() {
            row(&[]);
            row(&["Trunking".into()]);
            row(&super::TRUNKING_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
            for q in &self.trunking {
                let mut r = vec![q.size.clone()];
                r.extend(q.numbers().into_iter().map(num));
                row(&r);
            }
        }
        if !self.supports.is_empty() {
            row(&[]);
            row(&["Supports".into()]);
            row(&super::SUPPORT_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
            for q in &self.supports {
                row(&[
                    q.name.clone(),
                    q.run.clone(),
                    q.size.clone(),
                    q.spacing_m().map_or_else(|| "—".into(), num),
                    q.spacing_state().into(),
                    q.count.to_string(),
                ]);
            }
        }
        if !self.rails.is_empty() {
            row(&[]);
            row(&["Rails and brackets".into()]);
            row(&super::RAIL_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
            for q in &self.rails {
                let cell = |v: Option<f64>| v.map_or_else(String::new, num);
                let count = q.count.map_or_else(String::new, |n| n.to_string());
                row(&[q.object.clone(), q.item.clone(), q.detail.clone(), count, cell(q.length_m), cell(q.mass_kg)]);
            }
        }
        if !self.floor_loops.is_empty() {
            row(&[]);
            row(&["Heated floors".into()]);
            row(&["Tube (mm)".into(), "Loops".into(), "Length (m)".into()]);
            for (size, n, m) in super::floor_tubes(&self.floor_loops) {
                row(&[size, n.to_string(), num(m)]);
            }
            row(&super::LOOP_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
            for q in &self.floor_loops {
                let (texts, numbers) = q.row();
                row(&texts.into_iter().chain(numbers.into_iter().map(num)).collect::<Vec<_>>());
            }
        }
        for (title, list) in
            [("Fittings", &self.fittings), ("Accessories", &self.accessories), ("Pipework parts", &self.parts), ("Equipment", &self.equipment)]
        {
            row(&[]);
            row(&[title.into()]);
            row(&["Name".into(), "Size".into(), "Count".into(), "Power".into()]);
            for c in list {
                row(&[c.name.clone(), c.size.clone(), c.count.to_string(), opt(c.power)]);
            }
        }
        row(&[]);
        row(&["Terminals".into()]);
        row(&["Model".into(), "Air".into(), "Count".into(), "Flow (m3/h)".into()]);
        for q in &self.terminals {
            row(&[q.model.clone(), air(q.air), q.count.to_string(), num(q.flow_m3h)]);
        }
        row(&[]);
        row(&["Units".into()]);
        row(&[
            "Name".into(),
            "Kind".into(),
            "Supply".into(),
            "Extract".into(),
            "Fresh air".into(),
            "Exhaust".into(),
            "Width (mm)".into(),
            "Depth (mm)".into(),
            "Height (mm)".into(),
        ]);
        for u in &self.units {
            row(&[
                u.name.clone(),
                u.kind.clone(),
                opt(u.supply_m3h),
                opt(u.extract_m3h),
                opt(u.fresh_m3h),
                opt(u.exhaust_m3h),
                num(u.width_mm),
                num(u.depth_mm),
                opt(u.height_mm),
            ]);
        }
        row(&[]);
        row(&["Risers".into()]);
        row(&[
            "Name".into(),
            "Air".into(),
            "Way".into(),
            "Size".into(),
            "Flow (m3/h)".into(),
            "From other floors (m3/h)".into(),
            "Height (m)".into(),
        ]);
        for r in &self.risers {
            row(&[
                r.name.clone(),
                air(r.air),
                (if r.up { "up" } else { "down" }).into(),
                r.size.clone(),
                opt(r.flow_m3h),
                opt(r.incoming_m3h),
                opt(r.length_m),
            ]);
        }
        if self.totals.riser_length_m > 0.0 {
            row(&["Total height".into(), String::new(), String::new(), String::new(), String::new(), String::new(), num(self.totals.riser_length_m)]);
        }
        row(&[]);
        row(&["Spaces".into()]);
        row(&[
            "Name".into(),
            "Area (m2)".into(),
            "Needed (m3/h)".into(),
            "Supply terminals".into(),
            "Supply (m3/h)".into(),
            "Extract terminals".into(),
            "Extract (m3/h)".into(),
            "Duct inside (m)".into(),
        ]);
        for s in &self.spaces {
            row(&[
                s.name.clone(),
                num(s.area_m2),
                opt(s.needed_m3h),
                s.supply_terminals.to_string(),
                num(s.supply_m3h),
                s.extract_terminals.to_string(),
                num(s.extract_m3h),
                num(s.duct_m),
            ]);
        }
        out
    }
}

/// The name an accessory is counted under: its kind's, or for a hood of another model than the standard one, the model's.
fn hood_name(a: &super::AccessoryParams) -> String {
    if a.kind == super::AccessoryKind::Hood && a.hood_model != super::HoodModel::Standard {
        a.hood_model.label().to_string()
    } else {
        a.kind.name().to_string()
    }
}

/// The English name of a kind of sub-network, as tables write it.
pub fn subnetwork_kind(kind: &str) -> &'static str {
    match kind {
        "duct" => "Ducts",
        "cable" => "Cables",
        "trunking" => "Trunking",
        _ => "Pipes",
    }
}

/// Counts a run of `kind` of `network`, of `size` and `length_m`, in its sub-network `name` (nothing for a run in none).
pub(super) fn add_subnetwork(out: &mut Vec<SubnetworkQuantity>, kind: &str, network: &str, name: &str, size: String, length_m: f64) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let i = match out.iter().position(|q| q.kind == kind && super::same_network(&q.network, network) && q.name.eq_ignore_ascii_case(name)) {
        Some(i) => i,
        None => {
            out.push(SubnetworkQuantity { kind: kind.into(), network: network.trim().to_string(), name: name.to_string(), ..Default::default() });
            out.len() - 1
        }
    };
    let q = &mut out[i];
    q.count += 1;
    q.length_m += length_m;
    if !q.sizes.contains(&size) {
        q.sizes.push(size);
    }
}

/// The sub-networks by kind, network and name, lengths to the centimetre.
pub(super) fn sorted_subnetworks(mut out: Vec<SubnetworkQuantity>) -> Vec<SubnetworkQuantity> {
    for q in &mut out {
        q.length_m = (q.length_m * 100.0).round() / 100.0;
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.network.cmp(&b.network)).then(a.name.cmp(&b.name)));
    out
}

impl crate::Drawing {
    /// The named sub-networks of the pipes of model space, by network and name, lengths to the centimetre.
    fn subnetwork_quantities(&self) -> Vec<SubnetworkQuantity> {
        let mut out: Vec<SubnetworkQuantity> = Vec::new();
        for e in self.model.iter() {
            if let Some((p, ..)) = self.pipe_ends(e.handle) {
                add_subnetwork(&mut out, "pipe", &p.network, &p.subnetwork, p.size_text(), p.length_m());
            } else if let Some(p) = super::duct_of(e) {
                add_subnetwork(&mut out, "duct", p.air.name(), &p.subnetwork, p.size_label(), p.length_m());
            } else if let Some(p) = super::trunking_of(e).filter(|p| p.usage == super::TrunkingUsage::Clim) {
                add_subnetwork(&mut out, "trunking", "", &p.subnetwork, p.size_label(), p.length_m());
            }
        }
        sorted_subnetworks(out)
    }

    /// The pipes of model space, by network, service and leg, size and insulation, lengths to the centimetre. The lines of the pipe risers
    /// count with them, a length of the riser's height each.
    fn pipe_quantities(&self) -> Vec<PipeQuantity> {
        let mut pipes: Vec<PipeQuantity> = Vec::new();
        let mut add = |service: super::PipeService,
                       leg: super::PipeLeg,
                       size: String,
                       (insulation_mm, pre_insulated): (f64, bool),
                       network: &str,
                       length_m: f64,
                       per_m: f64| {
            // What comes insulated is not lagged again.
            let (per_m, lagged_mm) = if pre_insulated { (0.0, 0.0) } else { (per_m, insulation_mm) };
            let network = network.trim().to_string();
            match pipes.iter_mut().find(|q| {
                q.service == service
                    && q.leg == leg
                    && q.size == size
                    && q.insulation_mm == insulation_mm
                    && q.pre_insulated == pre_insulated
                    && super::same_network(&q.network, &network)
            }) {
                Some(q) => {
                    q.count += 1;
                    q.length_m += length_m;
                    q.insulation_m2 += length_m * per_m;
                    q.insulation_m3 += insulation_volume_m3(lagged_mm, length_m * per_m, length_m);
                }
                None => pipes.push(PipeQuantity {
                    service,
                    leg,
                    size,
                    insulation_mm,
                    pre_insulated,
                    network,
                    count: 1,
                    length_m,
                    insulation_m2: length_m * per_m,
                    insulation_m3: insulation_volume_m3(lagged_mm, length_m * per_m, length_m),
                }),
            }
        };
        for e in self.model.iter() {
            let Some((p, ..)) = self.pipe_ends(e.handle) else { continue };
            let leg = if p.service.has_legs() { p.leg } else { super::PipeLeg::Supply };
            add(p.service, leg, p.size_text(), (p.insulation_mm, p.in_coils()), &p.network, p.length_m(), p.insulation_m2_per_m());
        }
        for (_, riser, _) in self.pipe_risers() {
            let metres = riser.height_mm.map_or(0.0, |h| h / 1000.0);
            for line in &riser.lines {
                let p = line.pipe(riser.units);
                add(line.service, p.leg, p.size_text(), (line.insulation_mm, false), &line.network, metres, p.insulation_m2_per_m());
            }
        }
        let rank = |s: super::PipeService| super::PipeService::ALL.iter().position(|x| *x == s).unwrap_or(0);
        pipes.sort_by(|a, b| {
            a.network
                .to_lowercase()
                .cmp(&b.network.to_lowercase())
                .then(rank(a.service).cmp(&rank(b.service)))
                .then((a.leg as u8).cmp(&(b.leg as u8)))
                .then(a.size.cmp(&b.size))
        });
        for q in &mut pipes {
            q.length_m = (q.length_m * 100.0).round() / 100.0;
        }
        pipes
    }
}
