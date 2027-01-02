//! The networks: ducts, pipes, terminals and equipment, at the altitude the file gives them.

use std::collections::HashMap;

use cadcraft_doc::{
    AccessoryKind, AccessoryParams, AirDirection, DeviceKind, DeviceParams, DuctParams, DuctShape, EquipmentKind, EquipmentParams, Handle, HvacUnits,
    IFC_SCALE_PROPERTY, PartKind, PartParams, PipeLeg, PipeMaterial, PipeParams, PipeRiserParams, PipeService, RiserLine, RiserParams, RiserSize,
    Space, TerminalKind, TerminalModel, TerminalParams, says,
};
use cadcraft_geom::Vec2;

use super::run::{Run, join, plan};
use super::shape::{Frame, P3, area, hull};
use super::step::Val;
use super::{Reader, arg, extent, is_building, short};

/// A fitting looks for the runs it joins among all of them: past this many looks, the runs stay as they are in the file.
const MAX_LOOKS: usize = 100_000_000;
/// The most ports of a run that are looked at.
const MAX_PORTS: usize = 64;
/// The speed in the neck of a terminal whose flow the file does not say, m/s.
const SUPPOSED_NECK_M_S: f64 = 2.5;
/// A vertical run this far on a level or less only goes through its floor, mm.
const SLAB_MM: f64 = 400.0;
/// The least slope of a drain that is written, per cent.
const LEAST_SLOPE_PCT: f64 = 0.1;

/// The families of network objects, whatever the version of the file names them by.
#[derive(Clone, Copy, PartialEq)]
enum Family {
    Duct,
    Pipe,
    /// A fitting or what is mounted in line: the runs go through it.
    Between,
    Terminal,
    Heater,
    Light,
    /// A unit or a fixture whose kind, front or connections the file does not say well enough to draw it.
    Unit,
}

fn family(kind: &str) -> Option<Family> {
    Some(match kind.strip_suffix("TYPE").unwrap_or(kind) {
        "IFCDUCTSEGMENT" => Family::Duct,
        "IFCPIPESEGMENT" => Family::Pipe,
        "IFCDUCTFITTING" | "IFCPIPEFITTING" | "IFCVALVE" | "IFCDAMPER" | "IFCDUCTSILENCER" | "IFCFLOWMETER" | "IFCFILTER" | "IFCFLOWFITTING" => {
            Family::Between
        }
        "IFCAIRTERMINAL" => Family::Terminal,
        "IFCSPACEHEATER" => Family::Heater,
        "IFCLIGHTFIXTURE" => Family::Light,
        "IFCUNITARYEQUIPMENT"
        | "IFCBOILER"
        | "IFCCHILLER"
        | "IFCCOOLINGTOWER"
        | "IFCPUMP"
        | "IFCFAN"
        | "IFCTANK"
        | "IFCCOIL"
        | "IFCHEATEXCHANGER"
        | "IFCAIRTOAIRHEATRECOVERY"
        | "IFCCOMPRESSOR"
        | "IFCCONDENSER"
        | "IFCEVAPORATOR"
        | "IFCHUMIDIFIER"
        | "IFCAIRTERMINALBOX"
        | "IFCSANITARYTERMINAL"
        | "IFCELECTRICDISTRIBUTIONBOARD" => Family::Unit,
        _ => return None,
    })
}

/// Whether a name has one of these words, however its own are put together: "Hot Water", "HOTWATER", "hot-water".
fn named(name: &str, words: &[&str]) -> bool {
    says(name, words) || says(&name.chars().filter(|c| c.is_alphanumeric()).collect::<String>(), words)
}

/// The air the names of a system say, `None` when they do not.
fn air_of(names: &[String]) -> Option<AirDirection> {
    names.iter().find_map(|n| {
        Some(match () {
            () if named(n, &["rejet"]) => AirDirection::Exhaust,
            () if named(n, &["airneuf", "freshair", "outsideair", "outdoorair"]) => AirDirection::Fresh,
            // The exhaust of a room is what our plans call its extract.
            () if named(n, &["return", "reprise", "extract", "extrait", "exhaust"]) => AirDirection::Extract,
            () if named(n, &["supply", "soufflage", "soufflé"]) => AirDirection::Supply,
            () => return None,
        })
    })
}

/// The fluid the names of a system say, and whether it comes back.
fn fluid_of(names: &[String]) -> Option<(PipeService, PipeLeg)> {
    let back = names.iter().any(|n| named(n, &["return", "retour"]));
    let service = names.iter().find_map(|n| {
        Some(match () {
            () if named(n, &["condensat"]) => PipeService::Condensate,
            () if named(n, &["storm", "rainwater", "pluvial"]) => PipeService::RainWater,
            () if named(n, &["eauxvannes", "eauvanne", "soil"]) => PipeService::SoilWater,
            () if named(n, &["sanitary", "waste", "eauxusées", "eauxusees"]) => PipeService::WasteWater,
            () if named(n, &["chilled", "eauglacée", "eauglacee"]) => PipeService::ChilledWater,
            () if named(n, &["domestichot", "=ecs", "eauchaudesanitaire"]) => PipeService::DomesticHotWater,
            () if named(n, &["domesticcold", "coldwater", "eaufroide"]) => PipeService::ColdWater,
            () if named(n, &["compressedair", "aircomprim"]) => PipeService::CompressedAir,
            () if named(n, &["propane"]) => PipeService::Propane,
            () if named(n, &["naturalgas", "fuelgas", "gaznaturel"]) => PipeService::NaturalGas,
            () if named(n, &["hydronic", "heating", "hotwater", "chauffage", "eauchaude"]) => PipeService::HotWater,
            () => return None,
        })
    })?;
    let leg = if back && matches!(service, PipeService::HotWater | PipeService::ChilledWater) { PipeLeg::Return } else { PipeLeg::Supply };
    Some((service, leg))
}

/// The number written before `word` in a name ("600x600 - 250 Neck").
fn number_before(name: &str, word: &str) -> Option<f64> {
    name.match_indices(word).find_map(|(at, _)| name.get(..at)?.trim_end().rsplit(|c: char| !(c.is_ascii_digit() || c == '.')).next()?.parse().ok())
}

/// A pipe or a duct drawn: its size (its width in plan for a duct), the storey it is on and the height of its floor, that of its axis (mm above the zero of the file), and its two ends.
struct Laid {
    size: f64,
    storey: usize,
    floor: f64,
    axis: f64,
    a: Vec2,
    b: Vec2,
}

/// Where a run goes through a product: the point of its axis and its direction, the bottom of the product above the floor, its height and its length
/// along the run, mm.
struct Through<'l> {
    run: &'l Laid,
    foot: Vec2,
    along: Vec2,
    bottom: f64,
    tall: f64,
    long: f64,
}

impl Reader<'_> {
    pub(super) fn read_networks(&mut self) {
        // In the order of the file, whatever their class: an object CADCraft wrote says itself what it is.
        let mut all: Vec<u64> = self.step().kinds().filter(|(k, _)| !is_building(k)).flat_map(|(_, ids)| ids).copied().collect();
        all.retain(|id| self.is_product(*id));
        all.sort_unstable();
        all.truncate(super::MAX_OBJECTS);
        let mut now: HashMap<u64, Handle> = HashMap::new();
        for id in all {
            let Some(h) = self.own_object(id) else { continue };
            self.read_others.insert(id);
            let was = self.links.property(self.step(), id, "Handle");
            if let Some(was) = was.and_then(|v| u64::from_str_radix(v.text()?, 16).ok()) {
                now.insert(was, h);
            }
        }
        self.d.renumber_covers(|h| now.get(&h).copied());
        self.read_runs();
        self.read_in_line();
        for id in self.of_family(Family::Terminal) {
            self.keep(id, Self::add_terminal);
        }
        for id in self.of_family(Family::Heater) {
            self.keep(id, Self::add_heater);
        }
        for id in self.of_family(Family::Light) {
            self.keep(id, Self::add_light);
        }
        for id in self.of_family(Family::Unit) {
            if self.add_form(id) {
                self.read_others.insert(id);
            } else {
                self.left.units += 1;
                self.leave(id);
            }
        }
    }

    fn keep(&mut self, id: u64, add: impl Fn(&mut Self, u64) -> Option<Handle>) {
        if add(self, id).is_some() {
            self.read_others.insert(id);
        }
    }

    /// The products of a family another program wrote: by their own class, else (before IFC4) by that of their type.
    fn of_family(&self, wanted: Family) -> Vec<u64> {
        let step = self.step();
        let own = |k: &str, id: u64| family(k).or_else(|| family(step.kind(self.links.type_of(id)?)));
        let known = step.kinds().filter(|(k, _)| k.starts_with("IFC") && !k.ends_with("TYPE") && !is_building(k));
        let mut out: Vec<u64> = known
            .flat_map(|(k, ids)| ids.iter().map(move |id| (k, *id)))
            .filter(|(k, id)| own(k, *id) == Some(wanted) && !self.read_others.contains(id) && self.is_product(*id))
            // A gutter comes back with its roof.
            .filter(|(_, id)| self.links.property(step, *id, cadcraft_doc::IFC_PART_PROPERTY).is_none())
            .map(|(_, id)| id)
            .collect();
        out.sort_unstable();
        out.truncate(super::MAX_OBJECTS);
        out
    }

    /// The straight ducts and pipes, brought together where a fitting joins them.
    fn read_runs(&mut self) {
        let mut found: Vec<(u64, Family, bool)> = Vec::new();
        let mut runs: Vec<Run> = Vec::new();
        for kind in [Family::Duct, Family::Pipe] {
            for id in self.of_family(kind) {
                let pieces = self.body(&self.step().args(id));
                let straight = if let [one] = pieces.as_slice() { Run::of(one, &self.port_points(id)) } else { None };
                let flexible = straight.is_none();
                let run = straight.or_else(|| {
                    if kind == Family::Duct {
                        self.between_ports(id, &pieces.iter().flat_map(|p| p.cloud.iter().copied()).collect::<Vec<_>>())
                    } else {
                        None
                    }
                });
                if let Some(run) = run {
                    found.push((id, kind, flexible));
                    runs.push(run);
                    continue;
                }
                self.leave_run(id, false);
            }
        }
        let fittings = self.of_family(Family::Between);
        if fittings.len().saturating_mul(runs.len()) <= MAX_LOOKS {
            for id in fittings {
                let cloud: Vec<P3> = self.body(&self.step().args(id)).into_iter().flat_map(|p| p.cloud).collect();
                let side = |pick: fn(f64, f64) -> f64, from: f64| -> P3 { std::array::from_fn(|i| cloud.iter().map(|p| p[i]).fold(from, pick)) };
                if !cloud.is_empty() {
                    join(&mut runs, (side(f64::min, f64::MAX), side(f64::max, f64::MIN)));
                }
            }
        }
        for ((id, kind, flexible), run) in found.into_iter().zip(runs) {
            let added = match kind {
                _ if run.is_riser() => self.add_riser(id, kind, &run),
                Family::Duct => self.add_run_of_duct(id, &run, flexible),
                _ => self.add_run_of_pipe(id, &run),
            };
            if added.is_some() {
                self.read_others.insert(id);
            } else {
                self.leave_run(id, run.is_riser());
            }
        }
    }

    /// What is mounted in line and says what it is, on the pipe or the duct drawn through it.
    fn read_in_line(&mut self) {
        let mounted: Vec<u64> = [Family::Between, Family::Unit].into_iter().flat_map(|f| self.of_family(f)).collect();
        let valves: Vec<(u64, PartKind)> = mounted.iter().filter_map(|id| Some((*id, self.valve_kind(*id)?))).collect();
        let dampers: Vec<(u64, AccessoryKind)> = mounted.iter().filter_map(|id| Some((*id, self.accessory_kind(*id)?))).collect();
        let floors: Vec<(String, f64)> = self.storeys.iter().map(|s| (s.name.clone(), s.floor * self.mm)).collect();
        let laid = |e: &cadcraft_doc::Entity, size: f64, bottom: Option<f64>, half: f64, a: Vec2, b: Vec2| {
            let level = cadcraft_doc::level_of(e)?;
            let (storey, (_, floor)) = floors.iter().enumerate().find(|(_, f)| f.0.eq_ignore_ascii_case(&level))?;
            Some(Laid { size, storey, floor: *floor, axis: floor + bottom? + half, a, b })
        };
        let model = &self.d.model;
        let pipes = model.iter().filter_map(|e| {
            let (p, a, b) = self.d.pipe_ends(e.handle)?;
            laid(e, p.dn_mm, p.level_mm, p.outer_diameter_mm() / 2.0, a, b)
        });
        let pipes: Vec<Laid> = pipes.collect();
        let ducts = model.iter().filter_map(|e| {
            let (p, a, b) = self.d.duct_ends(e.handle)?;
            let tall = if p.shape == DuctShape::Round { p.diameter_mm } else { p.height_mm };
            laid(e, p.plan_width_mm(), p.level_mm, tall / 2.0, a, b)
        });
        let ducts: Vec<Laid> = ducts.collect();
        if valves.len().saturating_mul(pipes.len()).saturating_add(dampers.len().saturating_mul(ducts.len())) > MAX_LOOKS {
            return;
        }
        let mut next = 1;
        for (id, kind) in valves {
            self.keep(id, |r, id| r.add_valve(id, (kind, &format!("V{next}")), &pipes));
            next += usize::from(self.read_others.contains(&id));
        }
        for (id, kind) in dampers {
            self.keep(id, |r, id| r.add_damper(id, kind, &ducts));
        }
    }

    /// The predefined type of a product of `class`, or that of its type.
    fn predefined(&self, id: u64, class: &str) -> Option<String> {
        let step = self.step();
        let of = |id: u64| step.kind(id).starts_with(class).then(|| step.args(id)).and_then(|a| a.last().cloned());
        [Some(id), self.links.type_of(id)].into_iter().flatten().filter_map(of).find_map(|v| if let Val::Enum(e) = v { Some(e) } else { None })
    }

    /// What is in the line of a duct. A smoke damper or a non-return one has no kind of its own here: it is left.
    fn accessory_kind(&self, id: u64) -> Option<AccessoryKind> {
        let class = self.step().kind(id);
        let of_type = self.links.type_of(id).map_or("", |t| self.step().kind(t));
        if [class, of_type].iter().any(|k| k.starts_with("IFCDUCTSILENCER")) {
            return Some(AccessoryKind::Silencer);
        }
        if let Some(e) = self.predefined(id, "IFCDAMPER") {
            return Some(match e.as_str() {
                "BALANCINGDAMPER" => AccessoryKind::Damper,
                "CONTROLDAMPER" => AccessoryKind::MotorDamper,
                "FIREDAMPER" | "FIRESMOKEDAMPER" => AccessoryKind::FireDamper,
                _ => return None,
            });
        }
        let e = self.predefined(id, "IFCAIRTERMINALBOX")?;
        if e.starts_with("VARIABLEFLOW") { Some(AccessoryKind::VavBox) } else { (e == "CONSTANTFLOW").then_some(AccessoryKind::ConstantFlow) }
    }

    /// What a valve is by its predefined type, or that of its type.
    fn valve_kind(&self, id: u64) -> Option<PartKind> {
        Some(match self.predefined(id, "IFCVALVE")?.as_str() {
            "ISOLATING" | "STOPCOCK" => PartKind::IsolationValve,
            "CHECK" => PartKind::CheckValve,
            "COMMISSIONING" | "DOUBLEREGULATING" => PartKind::BalancingValve,
            "REGULATING" => PartKind::ControlValve,
            "PRESSUREREDUCING" => PartKind::PressureReducingValve,
            _ => return None,
        })
    }

    /// The run drawn through a product: where on it and which way. A product the file puts on no storey is on that of its run.
    fn run_through<'l>(&self, id: u64, runs: &'l [Laid]) -> Option<Through<'l>> {
        let ([w, d, low, tall], at, turn, _) = self.standing(id)?;
        let (storey, low) = (self.on.get(&id).copied(), low + self.floor_of(id) * self.mm);
        let on = runs.iter().filter_map(|run| {
            let along = (run.b - run.a).normalized();
            let foot = run.a + along * (at - run.a).dot(along).clamp(0.0, run.a.dist(run.b));
            let near = foot.dist(at);
            let here = storey.is_none_or(|s| s == run.storey) && (low..=low + tall).contains(&run.axis) && near <= w.min(d) / 2.0;
            here.then_some((near, Through { run, foot, along, bottom: (low - run.floor).round(), tall, long: 0.0 }))
        });
        let (_, mut found) = on.min_by(|x, y| x.0.total_cmp(&y.0))?;
        found.long = if Vec2::from_angle(turn).dot(found.along).abs() > 0.7 { w } else { d };
        Some(found)
    }

    fn add_valve(&mut self, id: u64, (kind, name): (PartKind, &str), pipes: &[Laid]) -> Option<Handle> {
        let t = self.run_through(id, pipes)?;
        let mut p = PartParams::new(kind, name, HvacUnits::of(&self.d));
        (p.dn_mm, p.bottom_mm, p.height_mm) = (Some(t.run.size), Some(t.bottom), Some(t.tall.round()));
        let common = self.common("0", Some(t.run.storey));
        self.d.add_part(&Space::Model, common, &p, t.foot, t.along.angle()).ok()
    }

    fn add_damper(&mut self, id: u64, kind: AccessoryKind, ducts: &[Laid]) -> Option<Handle> {
        let t = self.run_through(id, ducts)?;
        let mut p = AccessoryParams::on_duct(kind, t.run.size, HvacUnits::of(&self.d));
        (p.length_mm, p.bottom_mm) = (t.long.round(), Some(t.bottom));
        let common = self.common("0", Some(t.run.storey));
        self.d.add_accessory(&Space::Model, common, &p, t.foot, t.along.angle()).ok()
    }

    /// A duct or a pipe that is not read: its outline.
    fn leave_run(&mut self, id: u64, riser: bool) {
        *(if riser { &mut self.left.risers } else { &mut self.left.runs }) += 1;
        self.leave(id);
    }

    /// Only the outline of a product, where it stands.
    fn leave(&mut self, id: u64) {
        self.outlined.insert(id);
        let storey = self.on.get(&id).copied();
        self.body(&self.step().args(id)).iter().for_each(|p| self.add_outline(&p.outline, storey));
    }

    /// Where the points a network joins `id` by are.
    fn port_points(&self, id: u64) -> Vec<P3> {
        let ports = self.links.ports(id).iter().take(MAX_PORTS);
        ports.map(|p| self.shapes.placed(arg(&self.step().args(*p), 5)).point([0.0; 3])).collect()
    }

    /// A flexible duct: straight from one of its two ports to the other, as wide as the ring round them.
    fn between_ports(&self, id: u64, cloud: &[P3]) -> Option<Run> {
        let ends: [P3; 2] = self.port_points(id).try_into().ok()?;
        let far = |p: &P3, q: &P3| p.iter().zip(q).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
        let length = far(&ends[0], &ends[1]);
        let ring = |c: &P3| cloud.iter().map(|p| far(p, c)).filter(|r| *r > 1e-3 * length).fold(f64::MAX, f64::min);
        let (r, s) = (ring(&ends[0]), ring(&ends[1]));
        // Both ends have the same ring, or the ports are not where the shape is.
        ((r - s).abs() <= 0.05 * r && 2.0 * r < length).then_some(Run { ends, wide: 2.0 * r, tall: 2.0 * r, round: true })
    }

    /// The floor under `id`, in the units of the file.
    fn floor_of(&self, id: u64) -> f64 {
        self.on.get(&id).and_then(|s| self.storeys.get(*s)).map_or(0.0, |s| s.floor)
    }

    /// Names a run by what the file calls its network: `air` is what a duct carries.
    fn air_named(&mut self, id: u64) -> AirDirection {
        let said = air_of(&self.links.network_names(self.step(), id));
        self.left.airless += usize::from(said.is_none());
        said.unwrap_or_default()
    }

    fn add_run_of_duct(&mut self, id: u64, run: &Run, flexible: bool) -> Option<Handle> {
        let (mm, floor) = (self.mm, self.floor_of(id));
        let tenth = |v: f64| (v * mm * 10.0).round() / 10.0;
        let mut p = DuctParams::of_size(tenth(run.wide), (!run.round).then(|| tenth(run.tall)), HvacUnits::of(&self.d))?;
        let [low, end] = run.ends.map(|e| tenth(e[2] - floor - run.tall / 2.0));
        p.level_mm = Some(low);
        // A millimetre is how a level duct is modelled, not a slope.
        p.end_level_mm = Some(end).filter(|e| (e - low).abs() > 1.0);
        p.flexible = flexible;
        p.validate().ok()?;
        p.air = self.air_named(id);
        p.air_set = true;
        let common = self.common("0", self.on.get(&id).copied());
        self.d.add_duct(&Space::Model, common, p, plan(run.ends[0]) * mm, plan(run.ends[1]) * mm).ok()
    }

    /// A vertical run that goes through a floor: a riser on each level it is on, all of one name.
    fn add_riser(&mut self, id: u64, kind: Family, run: &Run) -> Option<Handle> {
        let mm = self.mm;
        let (low, high) = (run.ends[0][2].min(run.ends[1][2]), run.ends[0][2].max(run.ends[1][2]));
        let mut floors: Vec<(usize, f64)> = self.storeys.iter().enumerate().map(|(i, s)| (i, s.floor)).collect();
        floors.sort_by(|a, b| a.1.total_cmp(&b.1));
        // The slab of a floor is not a level of its own.
        let through = SLAB_MM / mm;
        let tops = floors.iter().skip(1).map(|f| f.1).chain([f64::INFINITY]);
        let on: Vec<(usize, f64, f64)> =
            floors.iter().zip(tops).map(|(f, top)| (f.0, low.max(f.1), high.min(top))).filter(|(_, a, b)| b - a > through).collect();
        if on.len() < 2 {
            return None;
        }
        let names = self.links.network_names(self.step(), id);
        let fluid = fluid_of(&names).filter(|_| run.round);
        if kind == Family::Pipe && fluid.is_none() {
            return None;
        }
        let air = if kind == Family::Duct { self.air_named(id) } else { AirDirection::default() };
        let half = Vec2::new(run.wide, run.tall) / 2.0;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let outline: Vec<Vec2> = corners.iter().map(|(x, y)| (plan(run.ends[0]) + Vec2::new(half.x * x, half.y * y)) * mm).collect();
        let (name, units) = (format!("IFC {id}"), HvacUnits::of(&self.d));
        let tenth = |v: f64| (v * mm * 10.0).round() / 10.0;
        let (wide, tall) = (tenth(run.wide), tenth(run.tall));
        let size = if run.round { RiserSize::Round { diameter_mm: wide } } else { RiserSize::Rectangular { width_mm: wide, height_mm: tall } };
        let mut first = None;
        for (k, (storey, from, to)) in on.iter().enumerate() {
            let common = self.common("0", Some(*storey));
            let (up, height_mm) = (k + 1 < on.len(), Some(tenth(to - from)));
            let (name, outline) = (name.clone(), outline.clone());
            let added = if let Some((service, leg)) = fluid {
                let (dn, _) = self.pipe_size(service, wide);
                let lines = vec![RiserLine { imposed: true, ..RiserLine::new(service, leg, dn) }];
                self.d.add_pipe_riser(&Space::Model, common, PipeRiserParams { name, up, outline, lines, height_mm, label_height_mm: 100.0, units })
            } else {
                let p = RiserParams {
                    name,
                    air,
                    up,
                    outline,
                    incoming_flow_m3h: None,
                    flow_m3h: None,
                    flow_set: false,
                    size: Some(size),
                    incoming_size: None,
                    sided: false,
                    floors: None,
                    size_set: true,
                    height_mm,
                    label_height_mm: 100.0,
                    units,
                    cable: Default::default(),
                };
                self.d.add_riser(&Space::Model, common, p)
            };
            first = first.or(added.ok());
        }
        first
    }

    /// The size a pipe `across` mm outside goes by, and what it is made of. Plumbing goes by its outer diameter; the water of a heating network is in
    /// steel when its size is one of steel.
    fn pipe_size(&mut self, service: PipeService, across: f64) -> (f64, PipeMaterial) {
        let steel = PipeMaterial::Steel.sizes().into_iter().find(|s| (s.1 - across).abs() <= 0.015 * s.1);
        match steel {
            _ if service.is_plumbing() => (across, PipeMaterial::Steel),
            Some(s) => (s.0, PipeMaterial::Steel),
            None => {
                self.left.sizeless += 1;
                (across, PipeMaterial::Copper)
            }
        }
    }

    fn add_run_of_pipe(&mut self, id: u64, run: &Run) -> Option<Handle> {
        let (service, leg) = fluid_of(&self.links.network_names(self.step(), id)).filter(|_| run.round)?;
        let (mm, floor) = (self.mm, self.floor_of(id));
        let (dn, material) = self.pipe_size(service, (run.wide * mm * 10.0).round() / 10.0);
        let mut p = PipeParams::new(service, dn, HvacUnits::of(&self.d));
        let [a, b] = run.ends;
        let height = |z: f64| ((z - floor - run.tall / 2.0) * mm * 10.0).round() / 10.0;
        (p.leg, p.material, p.imposed) = (leg, material, true);
        p.level_mm = Some(height(a[2].min(b[2])));
        let slope = 100.0 * (a[2] - b[2]).abs() / plan(a).dist(plan(b));
        if service.is_gravity_drain() && slope >= LEAST_SLOPE_PCT {
            p.slope_pct = Some((slope * 100.0).round() / 100.0);
            p.flow_forward = Some(b[2] < a[2]);
        } else if (a[2] - b[2]).abs() * mm > 1.0 {
            // A millimetre is how a level pipe is modelled, not a slope.
            (p.level_mm, p.end_level_mm) = (Some(height(a[2])), Some(height(b[2])));
        }
        let common = self.common("0", self.on.get(&id).copied());
        self.d.add_pipe(&Space::Model, common, p, plan(a) * mm, plan(b) * mm).ok()
    }

    /// What a product covers in its own axes, mm: its middle, the turn of its x axis, its width, its depth, its foot above the floor and its height;
    /// and whether it is round.
    fn standing(&self, id: u64) -> Option<([f64; 4], Vec2, f64, bool)> {
        let a = self.step().args(id);
        let around = hull(self.body(&a).iter().flat_map(|p| p.outline.iter().copied()).collect());
        let x = self.shapes.placed(arg(&a, 5)).x();
        let x = if x.len() > 0.5 { x.normalized() } else { Vec2::X };
        let ((x0, x1), (y0, y1)) = (extent(&around, x), extent(&around, x.perp()));
        let (low, high) = self.body(&a).iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.low), r.1.max(p.high)));
        let (w, d) = ((x1 - x0) * self.mm, (y1 - y0) * self.mm);
        let round = around.len() >= 8 && (w - d).abs() <= 0.02 * w && area(&around) * self.mm * self.mm < 0.81 * w * d;
        let middle = (x * ((x0 + x1) / 2.0) + x.perp() * ((y0 + y1) / 2.0)) * self.mm;
        let sizes = [w, d, (low - self.floor_of(id)) * self.mm, (high - low) * self.mm];
        (sizes.iter().all(|v| v.is_finite()) && middle.is_finite()).then_some((sizes, middle, x.angle(), round))
    }

    /// The name of a product without its number, and that of its type.
    fn called(&self, id: u64) -> String {
        let a = self.step().args(id);
        let named = arg(&a, 4).text().or_else(|| arg(&a, 2).text()).unwrap_or("");
        short(named, cadcraft_doc::MAX_HVAC_NAME_CHARS)
    }

    fn add_terminal(&mut self, id: u64) -> Option<Handle> {
        let ([w, d, low, tall], at, turn, round) = self.standing(id)?;
        // One in a wall is seen from the side: its face goes up.
        let face = if tall > w.min(d) { (w.max(d), tall) } else { (w, d) };
        let name = self.called(id);
        let said = name.to_lowercase();
        let written = |k: usize| arg(&self.step().args(id), k).text().unwrap_or("").to_lowercase();
        let names = format!("{} {}", written(2), written(4));
        let kind = match () {
            () if says(&said, &["swirl", "hélico", "helico"]) => TerminalKind::Swirl,
            () if says(&said, &["linear", "slot", "linéaire", "lineaire"]) => TerminalKind::Linear,
            () if says(&said, &["louvre", "louver"]) => TerminalKind::Louvre,
            () if round => TerminalKind::Round,
            () if (w - d).abs() <= 0.02 * w => TerminalKind::SquareCeiling,
            () => TerminalKind::Rectangular,
        };
        let round_to = |v: f64| (v * 10.0).round() / 10.0;
        let neck = number_before(&names, "neck").filter(|n| *n >= 50.0 && *n <= w.max(d)).unwrap_or(face.0.min(face.1));
        let given = self.links.property(self.step(), id, "AirFlowRate").and_then(|v| v.num()).map(|f| f * self.measures.flow_m3h);
        let given = given.filter(|f| *f > 0.0);
        let flow = given.unwrap_or(std::f64::consts::FRAC_PI_4 * (neck / 1000.0).powi(2) * SUPPOSED_NECK_M_S * 3600.0).round().max(1.0);
        // "Family of diffusers:600x600": the plan has room for the size only.
        let name = name.rsplit(':').next().unwrap_or("").trim().to_string();
        let model = TerminalModel {
            name: if name.is_empty() { format!("#{id}") } else { name },
            kind,
            width_mm: round_to(w),
            depth_mm: round_to(d),
            slots: u8::from(kind == TerminalKind::Linear),
            neck_mm: round_to(neck),
            max_flow_m3h: flow,
            pressure_drop_pa: 0.0,
            noise_db: None,
        };
        let units = HvacUnits::of(&self.d);
        let mut p =
            TerminalParams { model, flow_m3h: flow, air: AirDirection::Supply, label_height_mm: 100.0, bottom_mm: Some(round_to(low)), units };
        p.validate().ok()?;
        p.air = self.air_named(id);
        self.left.flowless += usize::from(given.is_none());
        let common = self.common("0", self.on.get(&id).copied());
        self.d.add_air_terminal(&Space::Model, common, &p, at, turn).ok()
    }

    fn add_light(&mut self, id: u64) -> Option<Handle> {
        let ([_, _, low, _], at, turn, _) = self.standing(id)?;
        let mut p = DeviceParams::new(DeviceKind::Light, "", HvacUnits::of(&self.d));
        // Neither its power nor its flux is read.
        (p.power_w, p.flux_lm, p.height_mm) = (0.0, None, low.round());
        let common = self.common("0", self.on.get(&id).copied());
        self.d.add_device(&Space::Model, common, &p, at, turn).ok()
    }

    fn add_heater(&mut self, id: u64) -> Option<Handle> {
        let ([w, d, low, tall], at, turn, _) = self.standing(id)?;
        let units = HvacUnits::of(&self.d);
        let model = cadcraft_doc::standard_equipment_models().into_iter().find(|m| m.kind == EquipmentKind::Radiator)?;
        let name = self.called(id);
        let mut p = EquipmentParams::from_model(&model, if name.is_empty() { "Radiator" } else { &name }, units);
        // Its size and its height are the file's; its power is not said.
        (p.model, p.reference, p.capacity_kw, p.heating_kw, p.weight_kg) = (String::new(), String::new(), None, None, None);
        (p.length_mm, p.width_mm, p.height_mm, p.bottom_mm) = (w.max(d).round(), w.min(d).round(), tall.round(), Some(low.round()));
        let turn = if d > w { turn + std::f64::consts::FRAC_PI_2 } else { turn };
        let common = self.common("0", self.on.get(&id).copied());
        self.d.add_equipment(&Space::Model, common, &p, at, turn).ok()
    }

    /// The object CADCraft wrote, where the file places it now.
    fn own_object(&mut self, id: u64) -> Option<Handle> {
        let tags = self.links.own_data(self.step(), id);
        if tags.is_empty() {
            return None;
        }
        let frame: Frame = self.shapes.placed(arg(&self.step().args(id), 5));
        let origin = frame.point([0.0; 3]);
        let common = self.common("0", self.on.get(&id).copied());
        let h = self.d.add_placed(common, &tags, Vec2::new(origin[0], origin[1]) * self.mm, frame.x().angle())?;
        let scale = self.links.property(self.step(), id, IFC_SCALE_PROPERTY);
        let sides: Vec<f64> = scale.as_ref().and_then(|v| v.text()).unwrap_or("").split(' ').filter_map(|v| v.parse().ok()).collect();
        if let [x, y] = sides.as_slice()
            && [x, y].iter().all(|v| (1e-3..=1e3).contains(&v.abs()))
        {
            let mirrored = self.d.modify_entity(h, |e| {
                if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                    (i.scale.x, i.scale.y) = (*x, *y);
                }
            });
            mirrored.ok()?;
        }
        Some(h)
    }
}
