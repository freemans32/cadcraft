//! The supports of the ducts, the pipes and the cable trays: a setting of the run they hold, so they follow it when it is moved, stretched or
//! resized. One rule says where they are, for the plan, the take-off and the 3D view.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{HvacPiece, HvacUnits, RailPick, RailUsed, WorkQuantity, duct_of, invalid, pipe_of, trunking_of, v3};
use crate::{Circle, Drawing, EntityKind, Handle, Line, Result};

/// The layer the supports are drawn on.
pub const SUPPORT_LAYER: &str = "M-HVAC-SUPPORT";
/// The spacings that can be asked, mm.
pub const SUPPORT_SPACING_MM: (f64, f64) = (100.0, 20_000.0);
/// A straight part shorter than this has no support of its own: the runs beside it hold it, mm.
const SHORT_MM: f64 = 500.0;
/// How far the rail of a trapeze, or the arm of a bracket, goes beyond the side of the run, mm.
const BEYOND_MM: f64 = 40.0;
/// The radius a threaded rod is drawn with, mm: wider than it is, so it shows on a plan.
const ROD_MM: f64 = 15.0;
/// The side of the foot of a frame, mm.
pub const SUPPORT_FOOT_MM: f64 = 300.0;
/// Most supports one run is given.
const MOST: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SupportKind {
    /// A rail under the run, hung from two rods.
    #[default]
    Trapeze,
    /// A ring round the run, hung from one rod.
    Clamp,
    /// An arm fixed to the wall.
    Bracket,
    /// A rail between two posts, each on a foot laid on the floor or on a flat roof.
    Feet,
}

impl SupportKind {
    pub const ALL: [SupportKind; 4] = [SupportKind::Trapeze, SupportKind::Clamp, SupportKind::Bracket, SupportKind::Feet];

    pub fn key(self) -> &'static str {
        match self {
            SupportKind::Trapeze => "trapeze",
            SupportKind::Clamp => "clamp",
            SupportKind::Bracket => "bracket",
            SupportKind::Feet => "feet",
        }
    }

    /// Its name in a take-off and in the interface.
    pub fn name(self) -> &'static str {
        match self {
            SupportKind::Trapeze => "Trapeze hanger",
            SupportKind::Clamp => "Pipe clamp on a rod",
            SupportKind::Bracket => "Wall bracket",
            SupportKind::Feet => "H frame on two feet",
        }
    }

    pub fn parse(t: &str) -> Option<SupportKind> {
        SupportKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(t.trim()))
    }
}

/// The supports a run has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSupports {
    pub kind: SupportKind,
    /// The greatest distance between two supports, mm. `None` until the user gives theirs: a starting value, to confirm, is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing_mm: Option<f64>,
    /// The arm of a bracket comes from the other side of the run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// The slotted rail a trapeze, a bracket or a frame is made of; `None` while nobody asked for one: the take-off then counts the supports alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rail: Option<RailPick>,
}

/// What a support holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HeldRun {
    Duct,
    Pipe,
    Tray,
}

impl HeldRun {
    /// The spacing of a run whose supports have none given, mm. No source was read for it (see `docs/fork/supports.md`): it is shown as to confirm.
    pub fn starting_spacing_mm(self) -> f64 {
        if self == HeldRun::Duct { 2000.0 } else { 1500.0 }
    }

    pub fn name(self) -> &'static str {
        match self {
            HeldRun::Duct => "Duct",
            HeldRun::Pipe => "Pipe",
            HeldRun::Tray => "Cable tray",
        }
    }
}

impl RunSupports {
    pub fn validate(&self) -> Result<()> {
        if self.spacing_mm.is_some_and(|s| !(s.is_finite() && (SUPPORT_SPACING_MM.0..=SUPPORT_SPACING_MM.1).contains(&s))) {
            return Err(invalid(format!("The spacing of supports is {} to {} mm.", SUPPORT_SPACING_MM.0, SUPPORT_SPACING_MM.1)));
        }
        self.rail.map_or(Ok(()), |r| r.validate())
    }

    /// The supports on a straight part from `x0` to `x1`, drawing units along the run: evenly spread, half a step at each end, so that two runs one
    /// after the other are never further apart than the spacing.
    fn positions(&self, run: HeldRun, (x0, x1): (f64, f64), units: HvacUnits) -> Vec<f64> {
        let length = (x1 - x0) * units.mm_per_unit;
        if !length.is_finite() || length < SHORT_MM {
            return Vec::new();
        }
        let spacing = self.spacing_mm.unwrap_or(run.starting_spacing_mm());
        // A run a hair longer than whole steps does not take one more.
        let n = (length / spacing - 1e-6).ceil().clamp(1.0, MOST);
        (0..n as usize).map(|k| x0 + (x1 - x0) * (k as f64 + 0.5) / n).collect()
    }

    /// Where the rods of a support are (the posts of a frame), across the run from its axis, mm. A bracket has none.
    fn rods(&self, width_mm: f64) -> Vec<f64> {
        match self.kind {
            SupportKind::Trapeze => [-1.0, 1.0].map(|s| s * (width_mm / 2.0 + BEYOND_MM / 2.0)).to_vec(),
            SupportKind::Feet => [-1.0, 1.0].map(|s| s * (width_mm / 2.0 + BEYOND_MM)).to_vec(),
            SupportKind::Clamp => vec![0.0],
            SupportKind::Bracket => Vec::new(),
        }
    }

    /// The supports in plan, in the run's own axes.
    pub(super) fn pieces(&self, run: HeldRun, straight: (f64, f64), width_mm: f64, units: HvacUnits) -> Vec<HvacPiece> {
        let mm = |v: f64| units.to_units(v);
        let piece = |kind| HvacPiece { layer: SUPPORT_LAYER, kind };
        let line = |a: Vec2, b: Vec2| piece(EntityKind::Line(Line { a: v3(a), b: v3(b) }));
        let side = mm(width_mm / 2.0 + BEYOND_MM) * if self.flip { -1.0 } else { 1.0 };
        let mut out = Vec::new();
        for x in self.positions(run, straight, units) {
            let from = if self.kind == SupportKind::Bracket { -side.signum() * mm(width_mm / 2.0) } else { -side };
            out.push(line(Vec2::new(x, from), Vec2::new(x, side)));
            if self.kind == SupportKind::Bracket {
                // Its plate, on the wall.
                out.push(line(Vec2::new(x - mm(BEYOND_MM), side), Vec2::new(x + mm(BEYOND_MM), side)));
            }
            if self.kind == SupportKind::Feet {
                let half = mm(SUPPORT_FOOT_MM / 2.0);
                for y in self.rods(width_mm) {
                    let c = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(i, j)| Vec2::new(x + i * half, mm(y) + j * half));
                    out.extend([(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])].map(|(a, b)| line(a, b)));
                }
            }
            out.extend(
                self.rods(width_mm).into_iter().map(|y| piece(EntityKind::Circle(Circle { center: v3(Vec2::new(x, mm(y))), radius: mm(ROD_MM) }))),
            );
        }
        out
    }
}

/// One support of a run, in drawing coordinates.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportPlace {
    pub kind: SupportKind,
    /// On the axis of the run.
    pub at: Vec2,
    /// The way the run goes, one unit long.
    pub along: Vec2,
    /// What it holds, insulation included, mm.
    pub width_mm: f64,
    pub height_mm: f64,
    /// The underside of the run there, mm above the zero of its level, when the run gives one.
    pub low_mm: Option<f64>,
    /// Its rods in plan, the posts of a frame on feet (none for a bracket).
    pub rods: Vec<Vec2>,
    /// The plate of a bracket, on the wall.
    pub plate: Option<Vec2>,
}

/// A run that can be held, with what its supports need of it.
struct Held {
    run: HeldRun,
    supports: Option<RunSupports>,
    size: String,
    straight: (f64, f64),
    length: f64,
    width_mm: f64,
    height_mm: f64,
    /// The underside at the start and at the end, mm.
    low_mm: Option<(f64, f64)>,
    units: HvacUnits,
    ends: (Vec2, Vec2),
    kg_m: Option<f64>,
}

/// The density of the insulation of a duct, kg/m³, and the wall of a tube that is not of steel, mm: both on the heavy side, a load is never read too light.
const INSULATION_KG_M3: f64 = 50.0;
const TUBE_WALL_MM: f64 = 1.5;
const COPPER_KG_M3: f64 = 8900.0;
const STEEL_KG_M3: f64 = 7850.0;

/// What a metre of duct weighs, kg: its sheet, a tenth more for its joints, and its insulation.
fn duct_kg_m(p: &super::DuctParams) -> f64 {
    let (w, h) = super::run_heights::section(p);
    let round = p.shape == super::DuctShape::Round;
    let around = |grow: f64| if round { std::f64::consts::PI * (w + grow) / 1000.0 } else { 2.0 * (w + h + 2.0 * grow) / 1000.0 };
    let sheet = around(0.0) * super::takeoff::sheet_thickness_mm(p) * super::takeoff::STEEL_KG_PER_M2_MM * 1.1;
    sheet + p.insulation.map_or(0.0, |i| around(i.thickness_mm) * i.thickness_mm / 1000.0 * INSULATION_KG_M3)
}

/// What a metre of pipe weighs full of water, kg. The nominal diameter of a steel pipe is taken as its bore, a little less than it is: its wall counts for more.
fn pipe_kg_m(p: &super::PipeParams) -> f64 {
    let ring = |d: f64| std::f64::consts::FRAC_PI_4 * (d / 1000.0).powi(2);
    let tube = |out: f64, bore: f64, metal: f64| (ring(out) - ring(bore)).max(0.0) * metal + ring(bore) * 1000.0;
    let copper = |d: f64| if d > 0.0 { tube(d, (d - 2.0 * TUBE_WALL_MM).max(0.0), COPPER_KG_M3) } else { 0.0 };
    match p.service {
        super::PipeService::RefrigerantPair => copper(p.dn_mm) + copper(p.gas_dn_mm),
        super::PipeService::RefrigerantTriple => copper(p.dn_mm) + copper(p.gas_dn_mm) + copper(p.gas2_dn_mm),
        _ if p.outer_diameter_mm() > p.dn_mm => tube(p.outer_diameter_mm(), p.dn_mm, STEEL_KG_M3),
        _ => copper(p.dn_mm),
    }
}

/// A run as a rail under it meets it.
pub(super) struct HeldRunLine {
    pub ends: (Vec2, Vec2),
    /// Its underside at its two ends, mm, when it gives it.
    pub low_mm: Option<(f64, f64)>,
    /// What a metre of it weighs, kg; unknown for a cable tray, whose cables are not.
    pub kg_m: Option<f64>,
}

impl Held {
    /// The rail of its supports, what each carries, kg, and the length of one, mm.
    fn rail(&self) -> Option<(RailUsed, Option<f64>, f64)> {
        let s = self.supports.filter(|s| s.kind != SupportKind::Clamp)?;
        let spacing = s.spacing_mm.unwrap_or(self.run.starting_spacing_mm());
        let load = self.kg_m.map(|kg| kg * spacing / 1000.0);
        let arm = s.kind == SupportKind::Bracket;
        let span = self.width_mm + if arm { BEYOND_MM } else { 2.0 * BEYOND_MM };
        Some((s.rail?.used(load.unwrap_or(0.0), span, arm), load, span))
    }

    /// What its supports of rail are made of. The length of the rods is not known: nothing says how high the ceiling is.
    fn rail_quantities(&self) -> Vec<WorkQuantity> {
        let (Some((used, _, span)), Some(s)) = (self.rail(), self.supports) else { return Vec::new() };
        let n = s.positions(self.run, self.straight, self.units).len();
        if n == 0 {
            return Vec::new();
        }
        let object = s.kind.name();
        let line = |item: &str, detail: String, count: usize| WorkQuantity { count: Some(count), ..WorkQuantity::new(object, item, detail) };
        let metres = n as f64 * span / 1000.0;
        let mut out = vec![WorkQuantity { length_m: Some(metres), mass_kg: Some(metres * used.kg_m()), ..line("Rail", used.text(), n) }];
        let ends = match s.kind {
            SupportKind::Trapeze => {
                out.push(line("Threaded rod", "length to measure".into(), 2 * n));
                out.push(line("Nut", String::new(), 4 * n));
                out.push(line("Square washer", String::new(), 4 * n));
                out.push(line("Plug or anchor", String::new(), 2 * n));
                2
            }
            SupportKind::Bracket => {
                out.push(line("Wall plate of an arm", String::new(), n));
                out.push(line("Plug or anchor", String::new(), 2 * n));
                1
            }
            SupportKind::Feet => {
                out.push(line("Support leg", "length to measure".into(), 2 * n));
                out.push(line("Support", "Weighted feet".into(), 2 * n));
                2
            }
            SupportKind::Clamp => 0,
        };
        out.push(line("Rail end cap", used.size.label().into(), ends * n * if used.double { 2 } else { 1 }));
        out
    }
}

/// A run to walk over: its nearest point, the way it goes, and how wide and how high it is, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossedRun {
    pub at: Vec2,
    pub along: Vec2,
    pub width_mm: f64,
    pub high_mm: f64,
    /// Its top above the zero of its level, when it gives its altitude.
    pub top_mm: Option<f64>,
    /// How far `at` is from the point asked for, mm.
    pub away_mm: f64,
}

impl Drawing {
    /// The duct, pipe or cable tray `h` where it passes nearest `at`, its insulation included.
    pub fn crossed_run(&self, h: Handle, at: Vec2) -> Option<CrossedRun> {
        let r = self.held(h)?;
        let (a, b) = r.ends;
        let d = b - a;
        let t = if d.dot(d) > 1e-12 { ((at - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { return None };
        let on = a + d * t;
        Some(CrossedRun {
            at: on,
            along: d.normalized(),
            width_mm: r.width_mm,
            high_mm: r.height_mm,
            top_mm: r.low_mm.map(|(l0, l1)| l0 + (l1 - l0) * t + r.height_mm),
            away_mm: on.dist(at) * r.units.mm_per_unit,
        })
    }

    pub(super) fn held_run(&self, h: Handle) -> Option<HeldRunLine> {
        self.held(h).map(|r| HeldRunLine { ends: r.ends, low_mm: r.low_mm, kg_m: r.kg_m })
    }

    /// The rail of the supports of run `h`, when they are made of rail, with what each of them carries, kg.
    pub fn run_rail(&self, h: Handle) -> Option<(RailUsed, Option<f64>)> {
        let r = self.held(h)?;
        let (used, load, _) = r.rail()?;
        Some((used, load))
    }

    /// The rail, the rods, the plates and the caps of the supports of the runs, and those of the rows of rail supports.
    pub fn rail_quantities(&self) -> Vec<WorkQuantity> {
        let mut out = Vec::new();
        for e in self.model.iter() {
            if let Some(r) = super::rack_of(e) {
                super::metalwork::add_quantities(&mut out, r.quantities());
            } else if let Some(r) = self.held(e.handle) {
                super::metalwork::add_quantities(&mut out, r.rail_quantities());
            }
        }
        out.sort_by(|a, b| (&a.object, &a.item, &a.detail).cmp(&(&b.object, &b.item, &b.detail)));
        out
    }

    fn held(&self, h: Handle) -> Option<Held> {
        if let Some((p, a, b)) = self.duct_ends(h) {
            let (w, high) = super::run_heights::section(&p);
            let around = p.insulation.filter(|i| i.side == super::InsulationSide::Outside).map_or(0.0, |i| 2.0 * i.thickness_mm);
            let low = p.altitude_mm().map(|l| (l, p.end_level_mm.unwrap_or(l)));
            return Some(Held {
                run: HeldRun::Duct,
                supports: p.supports,
                size: p.size_label(),
                straight: p.straight_range(),
                length: p.length,
                width_mm: w + around,
                height_mm: high + around,
                low_mm: low,
                units: p.units,
                ends: (a, b),
                kg_m: Some(duct_kg_m(&p)),
            });
        }
        if let Some((p, a, b)) = self.pipe_ends(h) {
            return Some(Held {
                run: HeldRun::Pipe,
                supports: p.supports,
                size: p.size_text(),
                straight: p.straight_range(),
                length: p.length,
                width_mm: p.plan_width_mm(),
                height_mm: p.section_height_mm(),
                low_mm: p.level_mm.map(|l| (l, p.end_level_mm.unwrap_or(l))),
                units: p.units,
                ends: (a, b),
                kg_m: Some(pipe_kg_m(&p)),
            });
        }
        let (p, a, b) = self.trunking_ends(h).filter(|t| t.0.can_be_held())?;
        Some(Held {
            run: HeldRun::Tray,
            supports: p.supports,
            size: p.size_label(),
            straight: p.straight_range(),
            length: p.length,
            width_mm: p.width_mm,
            height_mm: p.height_mm,
            low_mm: p.level_mm.map(|l| (l, p.end_level_mm.unwrap_or(l))),
            units: p.units,
            ends: (a, b),
            kg_m: None,
        })
    }

    /// What run `h` is and the supports it has; `None` for what takes none (a riser, a trunking screwed to the wall, any other object).
    pub fn run_supports(&self, h: Handle) -> Option<(HeldRun, Option<RunSupports>)> {
        self.held(h).map(|r| (r.run, r.supports))
    }

    /// Gives run `h` those supports, or takes them away. `Ok(false)` when it takes none.
    pub fn set_run_supports(&mut self, h: Handle, supports: Option<RunSupports>) -> Result<bool> {
        if let Some(s) = &supports {
            s.validate()?;
        }
        if let (Some(s), Some(r)) = (&supports, self.held(h)) {
            let (x0, x1) = r.straight;
            if (x1 - x0) * r.units.mm_per_unit / s.spacing_mm.unwrap_or(r.run.starting_spacing_mm()) > MOST {
                return Err(invalid(format!("A run has at most {MOST} supports: space them out more.")));
            }
        }
        let Some(e) = self.entity(h) else { return Ok(false) };
        if let Some(mut p) = duct_of(e) {
            p.supports = supports;
            self.regenerate_duct(h, &p)?;
        } else if let Some(mut p) = pipe_of(e) {
            p.supports = supports;
            self.regenerate_pipe(h, &p)?;
        } else if let Some(mut p) = trunking_of(e).filter(|p| p.can_be_held()) {
            p.supports = supports;
            self.regenerate_trunking(h, &p)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// Every support of run `h`: what the 3D view draws, and what the plan and the take-off count.
    pub fn supports_of(&self, h: Handle) -> Vec<SupportPlace> {
        let Some(r) = self.held(h) else { return Vec::new() };
        let Some(s) = r.supports else { return Vec::new() };
        let (a, b) = r.ends;
        let along = (b - a).normalized();
        // A block scaled by hand keeps its supports at the same shares of its length.
        let per_unit = a.dist(b) / r.length.max(1e-12);
        // (Across, by the width the block is drawn with.)
        let Some(EntityKind::Insert(i)) = self.entity(h).map(|e| &e.kind) else { return Vec::new() };
        let side = Vec2::from_angle(i.rotation).perp() * i.scale.y;
        let across = |y: f64| side * r.units.to_units(y);
        let sign = if s.flip { -1.0 } else { 1.0 };
        s.positions(r.run, r.straight, r.units)
            .into_iter()
            .map(|x| {
                let at = a + along * (x * per_unit);
                SupportPlace {
                    kind: s.kind,
                    at,
                    along,
                    width_mm: r.width_mm,
                    height_mm: r.height_mm,
                    low_mm: r.low_mm.map(|(l0, l1)| l0 + (l1 - l0) * x / r.length.max(1e-12)),
                    rods: s.rods(r.width_mm).into_iter().map(|y| at + across(y)).collect(),
                    plate: (s.kind == SupportKind::Bracket).then(|| at + across(sign * (r.width_mm / 2.0 + BEYOND_MM))),
                }
            })
            .collect()
    }

    /// The supports of model space, by kind, run, size and spacing, with the stands of the units.
    pub fn support_quantities(&self) -> Vec<SupportQuantity> {
        let mut out: Vec<SupportQuantity> = Vec::new();
        for e in self.model.iter() {
            let Some(r) = self.held(e.handle) else { continue };
            let Some(s) = r.supports else { continue };
            let count = s.positions(r.run, r.straight, r.units).len();
            if count == 0 {
                continue;
            }
            merge_supports(
                &mut out,
                &SupportQuantity {
                    name: s.kind.name().into(),
                    run: r.run.name().into(),
                    size: r.size,
                    spacing_mm: s.spacing_mm.unwrap_or(r.run.starting_spacing_mm()),
                    to_confirm: s.spacing_mm.is_none(),
                    count,
                },
            );
        }
        for q in self.stand_quantities() {
            merge_supports(&mut out, &q);
        }
        out.sort_by(|a, b| (&a.run, &a.name, &a.size).cmp(&(&b.run, &b.name, &b.size)).then(a.spacing_mm.total_cmp(&b.spacing_mm)));
        out
    }
}

/// The supports of one kind, for runs of one size and one spacing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportQuantity {
    pub name: String,
    pub run: String,
    pub size: String,
    pub spacing_mm: f64,
    /// Whether that spacing is a starting value nobody confirmed.
    pub to_confirm: bool,
    pub count: usize,
}

/// The column headings of a table of supports, in English (the interface and the workbook translate them).
pub const SUPPORT_COLUMNS: [&str; 6] = ["Support", "Run held", "Size", "Greatest spacing (m)", "Spacing", "Count"];

impl SupportQuantity {
    /// What is said of its spacing.
    pub fn spacing_state(&self) -> &'static str {
        match self.to_confirm {
            true => "to be confirmed",
            false if self.spacing_mm > 0.0 => "given",
            false => "—",
        }
    }

    /// Its spacing, m; none for what stands under a unit in one piece.
    pub fn spacing_m(&self) -> Option<f64> {
        (self.spacing_mm > 0.0).then_some(self.spacing_mm / 1000.0)
    }
}

/// Adds `q` to the line of `list` it belongs to.
pub(super) fn merge_supports(list: &mut Vec<SupportQuantity>, q: &SupportQuantity) {
    let same = |x: &&mut SupportQuantity| {
        x.name == q.name && x.run == q.run && x.size == q.size && x.to_confirm == q.to_confirm && (x.spacing_mm - q.spacing_mm).abs() < 0.5
    };
    match list.iter_mut().find(same) {
        Some(x) => x.count += q.count,
        None => list.push(q.clone()),
    }
}
