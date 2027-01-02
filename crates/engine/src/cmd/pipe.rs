//! Pipework in plan: PIPEADD draws pipe runs of a service (chilled water, hot water, change-over,
//! condensate drain, refrigerant liquid or gas) one segment at a time, PIPEEDIT changes runs already
//! drawn. The network the runs make is read from the drawing when it is sized, never stored.

use cadcraft_doc::{Drawing, EntityKind, Handle, HvacUnits, PipeLeg, PipeParams, PipeService, same_network};
use cadcraft_geom::Vec2;
use cadcraft_hvac::{DrainUse, GasLimits, Glycol, GlycolKind, PipeMaterial, SupplyTube};
use serde_json::{Value, json};

use super::scope::Scope;
use super::slant::{Laid, Slant, SlantAsk};
use super::{CommandSpec, bad, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Most points one PIPEADD takes.
const MAX_PIPE_POINTS: usize = 512;
/// Most pipes one PIPEEDIT changes.
const MAX_EDITED: usize = 10_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("colourconvention", "Pipe and Duct Colours", run_colour_convention)
            .params(
                "{convention?: plan|nfx08100} → {convention, layers, pipes}: draws the pipes and ducts in the plan's own colours or in those of NF X 08-100 (water yellow-green with a band for the state, air light blue, \
                 the polluted air brown, the refrigerants orange-yellow); without `convention` it only says which is in use. The standard layers change colour (a layer you made is left alone) and the pipes are drawn again",
            ),
        CommandSpec::new("pipeadd", "Pipe", run_pipeadd)
            .menu(&["Draw", "HVAC", "Pipe"])
            .params(
                "{points (2 or more; one pipe per segment), service?: chilledWater|hotWater|changeOver|condensate|refrigerantLiquid|refrigerantGas|refrigerantPair (the liquid and the gas lines drawn as one run)|refrigerantTriple (heat recovery: liquid, suction gas and high/low-pressure gas drawn as one run)|wasteWater (EU)|soilWater (EV)|rainWater (EP)|coldWater (EF)|domesticHotWater (ECS)|hotWaterLoop (its return loop; the plumbing sizes are the tube's outer diameter, mm)|naturalGas (GN)|propane (GP)|compressedAir (AC), slope? (% of a drain, written on it), \
                 leg?: supply|return (the water networks), material?: steel|copper|multilayer|stainlessPress|zincPress (heating, chilled and change-over water; gas and compressed air in steel or copper; default steel), dn? (mm: the nominal diameter of a steel pipe, the outer diameter of a copper or multilayer tube; a refrigerant tube takes its outer diameter in mm or in inches, \"3/8\", \"1 1/8\"; for a pair, the liquid tube), gas? (the gas tube of a link, as dn; for a heat-recovery link, the suction gas), hpGas? (the high/low-pressure gas tube of a heat-recovery link), \
                 insulation? (mm), preInsulated? (a refrigerant line in pre-insulated coils, tubes up to 7/8\": nothing lagged on top), altitude? (m, the underside), rise? (m, negative: down: a last length that goes up or down from the last point and `altitude`; one point is enough then), steepness? (its angle with the horizontal, 10 to 80 degrees, or 90: straight up or down, the default), angle? (degrees: the way it goes in plan; default: on from the run before), load? (kW at the free end: the heat input of the appliance for a gas; l/h for a condensate drain, m³/h of free air for compressed air), source? (true: the run starts at the source of its network), \
                 labelHeight? (mm), network? (a name: the pipes are on that network; one connected to a named network takes its name by itself)} → {handles}",
            )
            .interactive(|s| Ok(Box::new(PipeAddM::new(s)))),
        CommandSpec::new("pipesize", "Size Pipes", run_pipesize).menu(&["Draw", "HVAC", "Size Pipes"]).params(
            "{allLevels? (true: the whole building; default: the current level when there is one), deltaT? ({chilledWater?, hotWater?, changeOver?}: the temperature difference of each water network, K; default 5, 20 and 5), maxVelocity? (m/s; default: by size, 0.7 to 2, and 1.5 for domestic water), usage? (house|collective|public|laboratory: how often the fixtures are used, K of the waste water; default collective), tube? (multilayer|copper|pex|pe|stainless|pvcPressure|cpvc|ppr: what the domestic water runs in, pe for the connection laid outdoors; default multilayer), \
             maxGradient? (Pa/m, default 300), minDn? (mm, default 15 for steel, the smallest tube otherwise), slope? (% of a condensate drain, default 1), \
             gas? ({loss? (mbar allowed from the meter to the last appliance, default 1, to be confirmed), heatingValue? (net, kWh/m³ at 0 °C, natural gas, default 9.5), airPressure? (bar above the atmosphere, default 7), airLoss? (mbar, default 100)}), \
             fittings? ({elbow90?, elbow45?, teeStraight?, teeBranch?, reducer?}: the loss coefficients ζ of the water fittings, default 1, 0.5, 0.5, 1.5 and 0.5, indicative)} → {risers: [{handle, name, lines: [{tag, dn, imposed, load, flowM3h, velocity, incoming}]}] (the lines of the pipe risers, sized for what they carry here: the load of the networks that start in the shaft and `incoming`), networks: [{service, leg, source, totalLoad, totalLoss (kPa from the source to the far end of the most unfavourable run, pipes, parts and fittings), fittingLoss (what of it the fittings lose), critical, glycol ({kind, percent, freezes (°C)} or null), runs: [{handle, dn, load, flowM3h, velocity, gradient, imposed, governing, runLoss, partLoss, parts, fitting (elbow90|elbow45|elbow|teeStraight|teeBranch|reducer: the one the run is entered through, or null), fittingLoss}], warnings}], warnings}: \
             each network starts at the run marked as its source, the loads typed at the free ends (kW; l/h for a drain) are added up towards it. Domestic, waste and soil water are sized for the fixtures their runs end at: totalLoad and load are then the flow they ask for together, l/h, `fixtures` their number and `baseLs` the sum of their base flows (or discharge units), l/s",
        ),
        CommandSpec::new("pipefittings", "Pipe Fittings", run_pipefittings).menu(&["Draw", "HVAC", "Pipe Fittings"]).params(
            "{allLevels? (true: the whole building; default: the current level when there is one)} → {fittings: [{kind, name, at: [x, y], service, leg, size, pipes: [handle]}], counts: {name: n}}: the elbows, tees, crosses, reducers and crossovers read from where the pipes meet and cross",
        ),
        CommandSpec::new("pipeedit", "Edit Pipe", run_pipeedit).params(
            "{handle | handles, service?, leg?, material? (steel|copper|multilayer|stainlessPress|zincPress: the pipe takes the size of the same bore, unless dn is given), dn? (mm, inches for a refrigerant tube, or auto: sizing chooses the size), gas? (mm or inches: the gas tube of a link), hpGas? (the high/low-pressure gas tube of a heat-recovery link), insulation? (mm), altitude? (m or null), endAltitude? (m, the altitude of the far end of a pipe that goes up or down, or null: level), load? (kW, l/h for a condensate drain, or null), \
             source? (true or false), network? (a name: it is the name of the whole network of each pipe), slope? (% of a drain, or null), deviceLoss? (kPa: what the device at the free end loses, or the generator on the run that starts at the source; or null), glycol? ({kind: propylene|ethylene, percent: 0 to 60 by mass}, or null: plain water; for the whole network of each pipe), label? (false: the label is not drawn), extra? (m: the run is longer than drawn by this, rises and drops, 0 to 1000), subnetwork? (a name for the runs given, \"\" to take them out: listed with its length in the take-off), subnetworkColour? (#rrggbb for every run of the sub-network, or null: the network's colour)} → {changed}",
        ),
    ]
}

/// What PIPEADD remembers between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeLastUsed {
    pub service: PipeService,
    pub leg: PipeLeg,
    /// What a new pipe of heating or chilled water is made of.
    pub material: PipeMaterial,
    /// The size the user typed, mm; `None`: the service's own, and sizing may change it.
    pub dn_mm: Option<f64>,
    /// The gas tube of a refrigerant pair, mm; `None`: the default.
    pub gas_mm: Option<f64>,
    /// The high/low-pressure gas tube of a heat-recovery link, mm; `None`: the default.
    pub gas2_mm: Option<f64>,
    /// The liquid tube of a refrigerant link when none was typed, mm; `None`: the default. Set in the Options.
    pub liquid_mm: Option<f64>,
    pub insulation_mm: f64,
    /// What the window sizes the plumbing with: how often the fixtures are used, and what the domestic water runs in.
    pub usage: DrainUse,
    pub tube: SupplyTube,
    /// What it sizes the gas and the compressed air with.
    pub gas: GasLimits,
}

impl Default for PipeLastUsed {
    fn default() -> Self {
        PipeLastUsed {
            service: PipeService::ChilledWater,
            leg: PipeLeg::Supply,
            material: PipeMaterial::Steel,
            dn_mm: None,
            gas_mm: None,
            gas2_mm: None,
            liquid_mm: None,
            insulation_mm: 0.0,
            usage: DrainUse::default(),
            tube: SupplyTube::default(),
            gas: GasLimits::default(),
        }
    }
}

impl PipeLastUsed {
    /// The size a new pipe starts with, mm: the one typed, else the liquid tube chosen in the Options for a refrigerant link, else the service's own.
    pub fn start_dn_mm(&self) -> f64 {
        self.dn_mm
            .or(self.liquid_mm.filter(|_| self.service.is_refrigerant()))
            .unwrap_or_else(|| self.material().like(PipeMaterial::Steel, default_dn_mm(self.service)))
    }

    /// What the pipe is made of: steel where the service does not take what was chosen.
    fn material(&self) -> PipeMaterial {
        if self.service.takes_material(self.material) { self.material } else { PipeMaterial::Steel }
    }
}

/// The size a new pipe of `service` starts with, mm.
pub fn default_dn_mm(service: PipeService) -> f64 {
    match service {
        PipeService::ChilledWater | PipeService::ChangeOver => 50.0,
        PipeService::HotWater => 40.0,
        PipeService::Condensate => 25.0,
        PipeService::RefrigerantLiquid => 9.52,
        PipeService::RefrigerantGas => 15.88,
        // The liquid tube of a link.
        PipeService::RefrigerantPair | PipeService::RefrigerantTriple => 9.52,
        // A collector of waste water, soil water (a water closet's Ø100) and rain water; copper or multilayer tube for domestic water.
        PipeService::WasteWater => 50.0,
        PipeService::SoilWater | PipeService::RainWater => 100.0,
        PipeService::ColdWater | PipeService::DomesticHotWater => 20.0,
        PipeService::HotWaterLoop => 16.0,
        PipeService::NaturalGas | PipeService::Propane | PipeService::CompressedAir => 20.0,
    }
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

pub(super) fn number(cmd: &str, p: &Value, key: &str, min: f64) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            v.as_f64().filter(|x| x.is_finite() && *x >= min).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number of {min} or more")))
        }
    }
}

/// A size from a command: millimetres as a number, or text: millimetres, or inches for a refrigerant tube ("3/8", "1 1/8").
fn size_value(cmd: &str, key: &str, v: &Value, refrigerant: bool) -> Result<f64> {
    let mm = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(t) if refrigerant => cadcraft_doc::parse_refrigerant_size(t),
        Value::String(t) => t.trim().parse::<f64>().ok(),
        _ => None,
    };
    mm.filter(|x| x.is_finite() && *x > 0.0)
        .ok_or_else(|| bad(cmd, format!("`{key}` must be a size in millimetres{}", if refrigerant { " or inches (3/8, 1 1/8)" } else { "" })))
}

fn flag(cmd: &str, p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

fn service_param(cmd: &str, p: &Value) -> Result<Option<PipeService>> {
    match str_param(p, "service") {
        Some(t) => PipeService::parse(t)
            .map(Some)
            .ok_or_else(|| bad(cmd, "`service` must be chilledWater, hotWater, changeOver, condensate, refrigerantLiquid or refrigerantGas")),
        None => Ok(None),
    }
}

fn leg_param(cmd: &str, p: &Value) -> Result<Option<PipeLeg>> {
    match str_param(p, "leg") {
        Some(t) => PipeLeg::parse(t).map(Some).ok_or_else(|| bad(cmd, "`leg` must be supply or return")),
        None => Ok(None),
    }
}

/// The altitude of the underside in millimetres from a value in metres: absent keeps, null clears.
fn altitude_param(cmd: &str, p: &Value, key: &str) -> Result<Option<Option<f64>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => Ok(Some(Some(
            v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("`{key}` must be a number of metres or null")))? * 1000.0,
        ))),
    }
}

pub(super) fn pipe_params(s: &Session, last: &PipeLastUsed, label_mm: f64) -> Result<PipeParams> {
    let units = HvacUnits::of(s.doc()?);
    let mut p = PipeParams::new(last.service, last.start_dn_mm(), units);
    p.leg = if last.service.has_legs() { last.leg } else { PipeLeg::Supply };
    p.material = last.material();
    p.imposed = last.dn_mm.is_some();
    if last.service.has_gas_tube() {
        p.gas_dn_mm = last.gas_mm.unwrap_or(15.88);
    }
    if last.service == PipeService::RefrigerantTriple {
        p.gas2_dn_mm = last.gas2_mm.unwrap_or(19.05);
    }
    p.insulation_mm = last.insulation_mm;
    p.label_height_mm = label_mm;
    Ok(p)
}

pub(super) fn add_run(s: &mut Session, params: &PipeParams, a: Vec2, b: Vec2) -> Result<Handle> {
    if a.near(b, 1e-9) || !a.is_finite() || !b.is_finite() {
        return Err(other("A pipe needs two different points."));
    }
    PipeParams { length: a.dist(b), ..params.clone() }.validate().map_err(doc_err)?;
    let space = s.space();
    let common = s.common_at(&[a, b]);
    s.doc_mut()?.add_pipe(&space, common, params.clone(), a, b).map_err(doc_err)
}

fn run_colour_convention(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "colourconvention";
    if let Some(t) = str_param(p, "convention") {
        let c = cadcraft_doc::ColourConvention::parse(t).ok_or_else(|| bad(CMD, "`convention` is plan or nfx08100"))?;
        let (layers, pipes) = s.doc_mut()?.set_colour_convention(c).map_err(|e| EngineError::Other(e.to_string()))?;
        return Ok(json!({ "convention": c.name(), "layers": layers, "pipes": pipes }));
    }
    Ok(json!({ "convention": s.doc()?.colour_convention().name(), "layers": 0, "pipes": 0 }))
}

fn material_param(cmd: &str, p: &Value) -> Result<Option<PipeMaterial>> {
    match p.get("material") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            serde_json::from_value(v.clone()).map(Some).map_err(|_| bad(cmd, "`material` is steel, copper, multilayer, stainlessPress or zincPress"))
        }
    }
}

fn run_pipeadd(s: &mut Session, p: &Value) -> Result<Value> {
    let made = pipeadd_unnamed(s, p);
    // A pipe drawn on a named network takes its name.
    super::network::propagate(s);
    made
}

/// PIPEADD without the names of the networks: a conversion spreads them once, after its last pipe.
pub(super) fn pipeadd_unnamed(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipeadd";
    let least = if p.get("rise").is_some_and(|v| !v.is_null()) { 1 } else { 2 };
    let pts = super::points_param(p, "points")
        .filter(|v| v.len() >= least)
        .ok_or_else(|| bad(CMD, "`points` (two or more [x, y], or one with `rise`) is required"))?;
    if pts.len() > MAX_PIPE_POINTS {
        return Err(bad(CMD, format!("at most {MAX_PIPE_POINTS} points")));
    }
    let params = pipeadd_params(s, p)?;
    let mut handles = Vec::new();
    let slant = Slant::read(CMD, p, "steepness", params.level_mm.unwrap_or(0.0), &pts)?;
    let count = pts.len() - 1 + usize::from(slant.is_some());
    // The route starts at the source once, and serves its load at its end.
    let of = |k: usize| PipeParams { source: params.source && k == 0, load_kw: params.load_kw.filter(|_| k + 1 == count), ..params.clone() };
    for (k, w) in pts.windows(2).enumerate() {
        if let [a, b] = w {
            handles.push(add_run(s, &of(k), *a, *b)?.hex());
        }
    }
    if let (Some((slant, dir)), Some(at)) = (slant, pts.last().copied()) {
        handles.push(add_run(s, &slanted(&slant, &of(count - 1)), at, slant.end(params.units, at, dir))?.hex());
    }
    Ok(json!({ "handles": handles }))
}

/// The run `p`, going up or down so: the slope of a drain is for its level lengths.
fn slanted(slant: &Slant, p: &PipeParams) -> PipeParams {
    PipeParams { level_mm: Some(slant.low_mm), end_level_mm: Some(slant.high_mm()), slope_pct: None, ..p.clone() }
}

/// The pipe the parameters of PIPEADD describe.
pub(super) fn pipeadd_params(s: &Session, p: &Value) -> Result<PipeParams> {
    const CMD: &str = "pipeadd";
    let mut last = PipeLastUsed::default();
    last.service = service_param(CMD, p)?.unwrap_or(last.service);
    last.leg = leg_param(CMD, p)?.unwrap_or(last.leg);
    last.material = material_param(CMD, p)?.unwrap_or(last.material);
    let refrigerant = last.service.is_refrigerant();
    last.dn_mm = p.get("dn").filter(|v| !v.is_null()).map(|v| size_value(CMD, "dn", v, refrigerant)).transpose()?;
    last.gas_mm = p.get("gas").filter(|v| !v.is_null()).map(|v| size_value(CMD, "gas", v, true)).transpose()?;
    last.gas2_mm = p.get("hpGas").filter(|v| !v.is_null()).map(|v| size_value(CMD, "hpGas", v, true)).transpose()?;
    last.insulation_mm = number(CMD, p, "insulation", 0.0)?.unwrap_or(0.0);
    let mut params = pipe_params(s, &last, number(CMD, p, "labelHeight", 1.0)?.unwrap_or(100.0))?;
    if let Some(a) = altitude_param(CMD, p, "altitude")? {
        params.level_mm = a;
    }
    params.pre_insulated = flag(CMD, p, "preInsulated")?.unwrap_or(false);
    if params.pre_insulated && !params.fits_coil() {
        return Err(bad(CMD, "`preInsulated` is for refrigerant tubes up to 7/8\""));
    }
    params.load_kw = number(CMD, p, "load", 0.0)?;
    params.source = flag(CMD, p, "source")?.unwrap_or(false);
    params.slope_pct = number(CMD, p, "slope", 0.0)?;
    if let Some(n) = str_param(p, "network") {
        params.network = n.trim().to_string();
    }
    Ok(params)
}

fn run_pipeedit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipeedit";
    let hs = super::arch::handles_param(CMD, p)?;
    let label = super::elec::label_param(CMD, p)?;
    let extra = number(CMD, p, "extra", 0.0)?;
    let sub = super::subnet::SubnetEdit::read(CMD, p)?;
    let sub_colour = sub.colour.clone();
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(bad(CMD, format!("select 1 to {MAX_EDITED} pipes")));
    }
    let (service, leg) = (service_param(CMD, p)?, leg_param(CMD, p)?);
    let material = material_param(CMD, p)?;
    // A number imposes the size; "auto" gives it back to sizing.
    let dn: Option<Option<Value>> = match p.get("dn") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if t.trim().eq_ignore_ascii_case("auto") => Some(None),
        Some(v) => Some(Some(v.clone())),
    };
    let gas: Option<f64> = p.get("gas").filter(|v| !v.is_null()).map(|v| size_value(CMD, "gas", v, true)).transpose()?;
    let hp_gas: Option<f64> = p.get("hpGas").filter(|v| !v.is_null()).map(|v| size_value(CMD, "hpGas", v, true)).transpose()?;
    let insulation = number(CMD, p, "insulation", 0.0)?;
    let altitude = altitude_param(CMD, p, "altitude")?;
    let end_altitude = altitude_param(CMD, p, "endAltitude")?;
    // Null clears the slope.
    let slope: Option<Option<f64>> = match p.get("slope") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(_) => Some(number(CMD, p, "slope", 0.0)?),
    };
    let load: Option<Option<f64>> = match p.get("load") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(_) => Some(number(CMD, p, "load", 0.0)?),
    };
    let device_loss: Option<Option<f64>> = p.get("deviceLoss").map(|_| number(CMD, p, "deviceLoss", 0.0)).transpose()?;
    let source = flag(CMD, p, "source")?;
    let glycol = glycol_param(CMD, p)?;
    let d: &Drawing = s.doc()?;
    let mut next = Vec::with_capacity(hs.len());
    for h in &hs {
        let (mut pp, ..) = d.pipe_ends(*h).ok_or_else(|| other("Select pipes only."))?;
        if let Some(sv) = service {
            // A new service takes its own size, unless one was imposed or is given.
            if sv != pp.service && !pp.imposed && dn.is_none() {
                pp.dn_mm = default_dn_mm(sv);
            }
            pp.service = sv;
        }
        if let Some(l) = leg {
            pp.leg = l;
        }
        if !pp.service.has_legs() {
            pp.leg = PipeLeg::Supply;
            pp.glycol = None;
        }
        if let Some(m) = material.or_else(|| (!pp.service.takes_material(pp.material)).then_some(PipeMaterial::Steel)) {
            pp.dn_mm = m.like(pp.material, pp.dn_mm);
            pp.material = m;
        }
        match &dn {
            Some(Some(v)) => (pp.dn_mm, pp.imposed) = (size_value(CMD, "dn", v, pp.service.is_refrigerant())?, true),
            Some(None) => pp.imposed = false,
            None => {}
        }
        if pp.service.has_gas_tube() {
            if pp.gas_dn_mm <= 0.0 {
                pp.gas_dn_mm = 15.88;
            }
            pp.gas_dn_mm = gas.unwrap_or(pp.gas_dn_mm);
        }
        if pp.service == PipeService::RefrigerantTriple {
            if pp.gas2_dn_mm <= 0.0 {
                pp.gas2_dn_mm = 19.05;
            }
            pp.gas2_dn_mm = hp_gas.unwrap_or(pp.gas2_dn_mm);
        }
        pp.insulation_mm = insulation.unwrap_or(pp.insulation_mm);
        if let Some(v) = flag(CMD, p, "preInsulated")? {
            pp.pre_insulated = v;
            if v && !pp.fits_coil() {
                return Err(bad(CMD, "`preInsulated` is for refrigerant tubes up to 7/8\""));
            }
        }
        if let Some(i) = slope {
            pp.slope_pct = i;
        }
        if let Some(a) = altitude {
            pp.level_mm = a;
        }
        if let Some(e) = end_altitude {
            pp.end_level_mm = e;
        }
        if let Some(l) = load {
            pp.load_kw = l;
        }
        pp.device_loss_kpa = device_loss.unwrap_or(pp.device_loss_kpa);
        pp.source = source.unwrap_or(pp.source);
        if let Some(show) = label {
            pp.hide_label = !show;
        }
        pp.extra_m = extra.unwrap_or(pp.extra_m);
        let network = pp.network.clone();
        sub.name_run(&mut pp.subnetwork, &mut pp.subnetwork_colour, |n| subnetwork_colour(d, &network, n));
        pp.validate().map_err(doc_err)?;
        next.push((*h, pp));
    }
    // A colour given to a sub-network goes to all of its runs, selected or not.
    if let Some(c) = &sub_colour {
        let named: Vec<(String, String)> =
            next.iter().filter(|(_, pp)| !pp.subnetwork.is_empty()).map(|(_, pp)| (pp.network.clone(), pp.subnetwork.clone())).collect();
        if named.is_empty() {
            return Err(bad(CMD, "name a sub-network before giving it a colour"));
        }
        for (_, pp) in &mut next {
            if !pp.subnetwork.is_empty() {
                pp.subnetwork_colour.clone_from(c);
            }
        }
        let d = s.doc()?;
        let others: Vec<(Handle, PipeParams)> = d
            .model
            .iter()
            .filter(|e| !hs.contains(&e.handle))
            .filter_map(|e| d.pipe_ends(e.handle).map(|(pp, ..)| (e.handle, pp)))
            .filter(|(_, pp)| named.iter().any(|(n, sn)| same_network(n, &pp.network) && sn.eq_ignore_ascii_case(&pp.subnetwork)))
            .map(|(h, mut pp)| {
                pp.subnetwork_colour.clone_from(c);
                (h, pp)
            })
            .collect();
        next.extend(others);
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, pp) in &next {
        d.regenerate_pipe(*h, pp).map_err(doc_err)?;
    }
    // A name typed is the name of the whole network of each pipe.
    if let Some(n) = str_param(p, "network") {
        s.doc_mut()?.set_pipe_network_name(&hs, n).map_err(doc_err)?;
    }
    super::network::propagate(s);
    if let Some(g) = glycol {
        s.doc_mut()?.set_pipe_glycol(&hs, g).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

/// The glycol PIPEEDIT puts in the water: `None` when it says nothing of it, `Some(None)` for plain water.
fn glycol_param(cmd: &str, p: &Value) -> Result<Option<Option<Glycol>>> {
    let Some(v) = p.get("glycol") else { return Ok(None) };
    if v.is_null() {
        return Ok(Some(None));
    }
    super::reject_unknown_params(cmd, v, &["kind", "percent"])?;
    let kind = match str_param(v, "kind").unwrap_or("propylene").to_ascii_lowercase().as_str() {
        "propylene" => GlycolKind::Propylene,
        "ethylene" => GlycolKind::Ethylene,
        k => return Err(super::bad(cmd, format!("glycol: {k} is not propylene or ethylene"))),
    };
    let percent = number(cmd, v, "percent", 0.0)?.ok_or_else(|| super::bad(cmd, "glycol needs its percent by mass"))?;
    let g = Glycol { kind, percent }.checked().map_err(|e| super::bad(cmd, e.to_string()))?;
    Ok(Some(Some(g).filter(|g| g.percent > 0.0)))
}

pub(super) fn glycol_json(g: Option<Glycol>) -> Value {
    g.map_or(Value::Null, |g| json!({ "kind": g.kind, "percent": g.percent, "freezes": g.freezes_c() }))
}

/// The colour the runs of sub-network `name` of `network` already have, when one has its own.
fn subnetwork_colour(d: &Drawing, network: &str, name: &str) -> Option<String> {
    d.model
        .iter()
        .filter_map(|e| d.pipe_ends(e.handle).map(|(pp, ..)| pp))
        .find(|pp| same_network(network, &pp.network) && pp.subnetwork.eq_ignore_ascii_case(name) && pp.subnetwork_colour.is_some())
        .and_then(|pp| pp.subnetwork_colour)
}

/// What the pipes are sized with, read from the parameters of a command.
pub(super) fn sizing_param(cmd: &str, p: &Value) -> Result<cadcraft_doc::PipeSizingParams> {
    let mut sizing = cadcraft_doc::PipeSizingParams::default();
    if let Some(dt) = p.get("deltaT").filter(|v| !v.is_null()) {
        let get = |key: &str| number(cmd, dt, key, 0.5);
        sizing.delta_t_chilled = get("chilledWater")?.unwrap_or(sizing.delta_t_chilled);
        sizing.delta_t_hot = get("hotWater")?.unwrap_or(sizing.delta_t_hot);
        sizing.delta_t_change_over = get("changeOver")?.unwrap_or(sizing.delta_t_change_over);
    }
    sizing.criteria.max_velocity_ms = number(cmd, p, "maxVelocity", 0.1)?.or(sizing.criteria.max_velocity_ms);
    sizing.criteria.max_gradient_pa_m = number(cmd, p, "maxGradient", 1.0)?.unwrap_or(sizing.criteria.max_gradient_pa_m);
    sizing.criteria.min_dn_mm = number(cmd, p, "minDn", 1.0)?;
    sizing.drain_slope_percent = number(cmd, p, "slope", 0.1)?.unwrap_or(sizing.drain_slope_percent);
    let word = |key: &str| -> Result<Option<String>> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(w)) => Ok(Some(w.clone())),
            Some(_) => Err(super::bad(cmd, format!("`{key}` must be a word"))),
        }
    };
    if let Some(w) = word("usage")? {
        sizing.usage = match w.as_str() {
            "house" => DrainUse::House,
            "collective" => DrainUse::Collective,
            "public" => DrainUse::Public,
            "laboratory" => DrainUse::Laboratory,
            _ => return Err(super::bad(cmd, "`usage` is house, collective, public or laboratory")),
        };
    }
    if let Some(w) = word("tube")? {
        sizing.tube = match w.to_ascii_lowercase().as_str() {
            "multilayer" => SupplyTube::Multilayer,
            "copper" => SupplyTube::Copper,
            "pex" => SupplyTube::Pex,
            "pe" | "pehd" => SupplyTube::Pe,
            "stainless" | "inox" => SupplyTube::Stainless,
            "pvcpressure" => SupplyTube::PvcPressure,
            "cpvc" | "pvcc" | "hta" => SupplyTube::Cpvc,
            "ppr" | "pp" => SupplyTube::Ppr,
            _ => return Err(super::bad(cmd, "`tube` is multilayer, copper, pex or pe")),
        };
    }
    if let Some(g) = p.get("gas").filter(|v| !v.is_null()) {
        super::reject_unknown_params(cmd, g, &["loss", "heatingValue", "airPressure", "airLoss"])?;
        let l = &mut sizing.gas;
        for (key, into) in [
            ("loss", &mut l.gas_loss_mbar),
            ("heatingValue", &mut l.natural_kwh_m3),
            ("airPressure", &mut l.air_bar),
            ("airLoss", &mut l.air_loss_mbar),
        ] {
            *into = number(cmd, g, key, 0.0)?.unwrap_or(*into);
        }
        l.checked().map_err(|e| super::bad(cmd, e.to_string()))?;
    }
    if let Some(z) = p.get("fittings").filter(|v| !v.is_null()) {
        super::reject_unknown_params(cmd, z, &["elbow90", "elbow45", "teeStraight", "teeBranch", "reducer"])?;
        let c = &mut sizing.fittings;
        for (key, into) in [
            ("elbow90", &mut c.elbow90),
            ("elbow45", &mut c.elbow45),
            ("teeStraight", &mut c.tee_straight),
            ("teeBranch", &mut c.tee_branch),
            ("reducer", &mut c.reducer),
        ] {
            *into = number(cmd, z, key, 0.0)?.unwrap_or(*into);
        }
        c.checked().map_err(|e| super::bad(cmd, e.to_string()))?;
    }
    Ok(sizing)
}

fn run_pipesize(s: &mut Session, p: &Value) -> Result<Value> {
    let sizing = sizing_param("pipesize", p)?;
    let scope = Scope::of("pipesize", s, p)?;
    let (reports, warnings) = s.doc_mut()?.size_pipes_on(&sizing, scope.level()).map_err(doc_err)?;
    let governing = |g: cadcraft_hvac::PipeGoverning| match g {
        cadcraft_hvac::PipeGoverning::Minimum => "minimum",
        cadcraft_hvac::PipeGoverning::Velocity => "velocity",
        cadcraft_hvac::PipeGoverning::Gradient => "gradient",
        cadcraft_hvac::PipeGoverning::Imposed => "imposed",
    };
    let networks: Vec<Value> = reports
        .iter()
        .map(|r| {
            json!({
                "service": r.service.name(),
                "leg": r.leg.name(),
                "source": r.source.hex(),
                "totalLoad": r.total_load,
                "fixtures": r.runs.first().and_then(|x| x.plumbing).map(|l| l.fixtures),
                "totalLoss": r.total_loss_kpa,
                "fittingLoss": r.total_fitting_loss_kpa,
                "critical": r.critical.hex(),
                "glycol": glycol_json(r.glycol),
                "runs": r.runs.iter().map(|x| json!({
                    "handle": x.handle.hex(), "dn": x.dn_mm, "load": x.load, "flowM3h": x.flow_m3h, "velocity": x.velocity_ms,
                    "gradient": x.gradient_pa_m, "imposed": x.imposed, "governing": governing(x.governing),
                    "runLoss": x.run_loss_kpa, "partLoss": x.part_loss_kpa,
                    "fitting": x.fitting.map(cadcraft_doc::PathFitting::name), "fittingLoss": x.fitting_loss_kpa,
                    "fixtures": x.plumbing.map(|l| l.fixtures), "baseLs": x.plumbing.map(|l| l.base_ls),
                    "parts": x.parts.iter().map(|(h, k)| json!({ "handle": h.hex(), "loss": k })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "warnings": r.warnings,
            })
        })
        .collect();
    // The lines of the pipe risers, sized for what they carry at this level.
    let risers: Vec<Value> = s
        .doc()?
        .pipe_risers()
        .into_iter()
        .filter(|(h, ..)| s.doc().is_ok_and(|d| scope.has(d, *h)))
        .map(|(h, r, _)| {
            json!({
                "handle": h.hex(), "name": r.name,
                "lines": r.lines.iter().map(|l| json!({
                    "tag": l.pipe(r.units).tag(), "dn": l.dn_mm, "imposed": l.imposed, "load": l.load, "flowM3h": l.flow_m3h, "velocity": l.velocity, "incoming": l.incoming,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let n = reports.iter().map(|r| r.runs.len()).sum();
    Ok(scope.told(s, n, json!({ "networks": networks, "risers": risers, "warnings": warnings })))
}

#[derive(Clone, Copy, PartialEq)]
enum PipeAsk {
    Point,
    Service,
    Leg,
    Diameter,
    Gas,
    HpGas,
    Insulation,
    /// A length that goes up or down.
    Slant(SlantAsk),
}

struct PipeAddM {
    last: PipeLastUsed,
    pts: Vec<Vec2>,
    handles: Vec<Handle>,
    /// The altitude of the next pipe, when it has one, and what it was before each pipe laid (for Undo).
    low: Option<f64>,
    lows: Vec<Option<f64>>,
    slant: Slant,
    ask: PipeAsk,
}

impl PipeAddM {
    fn new(s: &Session) -> Self {
        PipeAddM {
            last: s.last_used.pipe.clone(),
            pts: Vec::new(),
            handles: Vec::new(),
            low: None,
            lows: Vec::new(),
            slant: Slant::default(),
            ask: PipeAsk::Point,
        }
    }
    /// The diameter as the prompt shows it: the one typed, the refrigerant default of the Options, or Auto.
    fn shown_dn(&self) -> String {
        match (self.last.dn_mm, self.last.liquid_mm) {
            (Some(d), _) => self.size_text(d),
            (None, Some(l)) if self.last.service.is_refrigerant() => self.size_text(l),
            _ => "Auto".to_string(),
        }
    }
    fn settings(&self, s: &mut Session) {
        let dn = self.shown_dn();
        s.echo(format!(
            "Current settings: Service = {}, Leg = {}, {} = {dn}, Insulation = {}",
            self.last.service.name(),
            if self.last.service.has_legs() { self.last.leg.name() } else { "-" },
            if self.last.service.has_gas_tube() { "Liquid" } else { "Diameter" },
            self.last.insulation_mm
        ));
        // The gas tubes on a line of their own, so the line above keeps text between its values (translated by pattern).
        if self.last.service.has_gas_tube() {
            s.echo(format!("Gas = {}", self.size_text(self.last.gas_mm.unwrap_or(15.88))));
        }
        if self.last.service == PipeService::RefrigerantTriple {
            s.echo(format!("HPgas = {}", self.size_text(self.last.gas2_mm.unwrap_or(19.05))));
        }
    }
    /// A size as it is spoken: inches for a refrigerant tube, else millimetres.
    fn size_text(&self, mm: f64) -> String {
        if self.last.service.is_refrigerant() { cadcraft_doc::refrigerant_size_label(mm) } else { format!("{mm}") }
    }
    fn params(&self, s: &Session) -> Result<PipeParams> {
        Ok(PipeParams { level_mm: self.low, ..pipe_params(s, &self.last, 100.0)? })
    }
    /// The end of a pipe of this service at `at` in the drawing.
    fn end_at(&self, s: &Session, at: Vec2) -> Option<super::slant::Found> {
        let (service, leg) = (self.last.service, self.last.leg);
        super::slant::end_at(s, at, |d, h| {
            d.pipe_ends(h).filter(|(p, ..)| p.service == service && (!service.has_legs() || p.leg == leg)).map(|(p, a, b)| Laid {
                upright: p.is_vertical(),
                levels: [p.altitude_at_mm(false), p.altitude_at_mm(true)],
                ends: [a, b],
            })
        })
    }
    /// Lays `params` from the last point to `b`; the next pipe starts there, at altitude `low`.
    fn lay(&mut self, s: &mut Session, params: &PipeParams, b: Vec2, low: Option<f64>) -> Result<()> {
        let Some(a) = self.pts.last().copied() else { return Ok(()) };
        let h = add_run(s, params, a, b)?;
        // A pipe drawn on a named network takes its name.
        super::network::propagate(s);
        self.handles.push(h);
        self.pts.push(b);
        self.lows.push(std::mem::replace(&mut self.low, low));
        s.last_used.pipe = self.last.clone();
        s.last_point = b;
        Ok(())
    }
    /// The way the last pipe goes, or the one the first point is on.
    fn way(&self, s: &Session) -> Option<Vec2> {
        match self.pts[..] {
            [.., a, b] => Some((b - a).normalized()),
            [a] => self.end_at(s, a).map(|e| e.out),
            [] => None,
        }
    }
    /// Lays the length that goes up or down, towards `dir` in plan.
    fn go_up(&mut self, s: &mut Session, dir: Vec2) -> Result<()> {
        let Some(at) = self.pts.last().copied() else { return Ok(()) };
        let (slant, params) = (self.slant, self.params(s)?);
        // The pipes before it with no altitude of their own are at the one it starts from.
        for h in &self.handles {
            if let Some((mut p, ..)) = s.doc()?.pipe_ends(*h).filter(|d| d.0.level_mm.is_none()) {
                p.level_mm = Some(slant.low_mm);
                s.doc_mut()?.regenerate_pipe(*h, &p).map_err(doc_err)?;
            }
        }
        self.low = self.low.or(Some(slant.low_mm));
        self.lows.iter_mut().for_each(|l| *l = l.or(self.low));
        self.lay(s, &slanted(&slant, &params), slant.end(params.units, at, dir), Some(slant.high_mm()))?;
        slant.tell(s);
        Ok(())
    }
    /// The answers about a length that goes up or down.
    fn slant_answer(&mut self, s: &mut Session, ask: SlantAsk, i: &Input) -> Result<()> {
        if ask != SlantAsk::Way {
            let text = if let Input::Text(t) | Input::Keyword(t) = i { Some(t.as_str()) } else { None };
            let next = self.slant.answer(s, ask, text);
            self.ask = PipeAsk::Slant(next);
            // Straight up from a pipe: there is no way to choose.
            if next != SlantAsk::Way || !self.slant.upright() {
                return Ok(());
            }
        }
        self.ask = PipeAsk::Point;
        let at = self.pts.last().copied();
        let clicked = if let (Input::Point(p), Some(at)) = (i, at) { Some((*p - at).normalized()).filter(|d| *d != Vec2::ZERO) } else { None };
        let way = clicked.or_else(|| self.way(s)).unwrap_or(Vec2::X);
        if let Err(e) = self.go_up(s, way) {
            s.echo(e.to_string());
        }
        Ok(())
    }
    fn point(&mut self, s: &mut Session, p: Vec2) -> Result<Step> {
        if let Some(last) = self.pts.last().copied() {
            if last.near(p, 1e-9) {
                return Ok(Step::Continue);
            }
            if let Err(e) = self.params(s).and_then(|params| self.lay(s, &params, p, self.low)) {
                s.echo(e.to_string());
            }
            return Ok(Step::Continue);
        }
        // On a vertical pipe: the run goes on from its free end, at the altitude it has there.
        let head = self.end_at(s, p).and_then(|e| e.head.map(|q| (q, e.level)));
        let (at, low) = head.unwrap_or((p, None));
        self.low = low;
        self.pts.push(at);
        s.last_point = at;
        Ok(Step::Continue)
    }
    fn keyword(&mut self, s: &mut Session, k: &str) -> Result<Step> {
        match k {
            "Service" => self.ask = PipeAsk::Service,
            "Leg" => self.ask = PipeAsk::Leg,
            "Diameter" | "Liquid" => self.ask = PipeAsk::Diameter,
            "Gas" if self.last.service.has_gas_tube() => self.ask = PipeAsk::Gas,
            "HPgas" if self.last.service == PipeService::RefrigerantTriple => self.ask = PipeAsk::HpGas,
            "Insulation" => self.ask = PipeAsk::Insulation,
            "Vertical" if !self.pts.is_empty() => {
                let there = self.pts.last().and_then(|at| self.end_at(s, *at)).and_then(|e| e.level);
                self.slant.low_mm = self.low.or(there).unwrap_or(0.0);
                self.ask = PipeAsk::Slant(if self.low.is_some() { SlantAsk::Height } else { SlantAsk::Low });
            }
            "Undo" => {
                if self.pts.len() >= 2
                    && let Some(h) = self.handles.pop()
                {
                    s.doc_mut()?.remove_entity(h);
                    self.low = self.lows.pop().flatten();
                }
                self.pts.pop();
            }
            _ => {}
        }
        Ok(Step::Continue)
    }
    fn option(&mut self, s: &mut Session, i: &Input) -> Result<Step> {
        if let PipeAsk::Slant(ask) = self.ask {
            self.slant_answer(s, ask, i)?;
            return Ok(Step::Continue);
        }
        let text = match i {
            Input::Text(t) | Input::Keyword(t) => Some(t.trim().to_string()),
            _ => None,
        };
        match (self.ask, text.as_deref()) {
            (PipeAsk::Service, Some(t)) => {
                self.last.service = PipeService::parse(t).ok_or_else(|| {
                    other("Enter ChilledWater, HotWater, ChangeOver, Condensate, RefrigerantLiquid, RefrigerantGas, RefrigerantPair, RefrigerantTriple, NaturalGas, Propane or CompressedAir.")
                })?;
            }
            (PipeAsk::Leg, Some(t)) => self.last.leg = PipeLeg::parse(t).ok_or_else(|| other("Enter Supply or Return."))?,
            (PipeAsk::Diameter, Some(t)) if t.eq_ignore_ascii_case("auto") => self.last.dn_mm = None,
            (PipeAsk::Diameter, Some(t)) => {
                self.last.dn_mm = Some(size_value("pipeadd", "diameter", &Value::String(t.to_string()), self.last.service.is_refrigerant())?)
            }
            (PipeAsk::Gas, Some(t)) => self.last.gas_mm = Some(size_value("pipeadd", "gas", &Value::String(t.to_string()), true)?),
            (PipeAsk::HpGas, Some(t)) => self.last.gas2_mm = Some(size_value("pipeadd", "hpGas", &Value::String(t.to_string()), true)?),
            (PipeAsk::Insulation, Some(t)) => {
                self.last.insulation_mm = t
                    .parse::<f64>()
                    .ok()
                    .filter(|d| d.is_finite() && *d >= 0.0)
                    .ok_or_else(|| other("Requires a thickness in millimetres, 0 or more."))?
            }
            _ => {}
        }
        self.ask = PipeAsk::Point;
        self.settings(s);
        Ok(Step::Continue)
    }
}

impl Interactive for PipeAddM {
    fn name(&self) -> &'static str {
        "PIPEADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            PipeAsk::Service => Prompt::new("Enter pipe service", super::curves::KW)
                .kw(&[
                    "ChilledWater",
                    "HotWater",
                    "ChangeOver",
                    "Condensate",
                    "RefrigerantLiquid",
                    "RefrigerantGas",
                    "RefrigerantPair",
                    "RefrigerantTriple",
                    "NaturalGas",
                    "Propane",
                    "CompressedAir",
                ])
                .default(self.last.service.name()),
            PipeAsk::Leg => Prompt::new("Enter pipe leg", super::curves::KW).kw(&["Supply", "Return"]).default(self.last.leg.name()),
            PipeAsk::Diameter => Prompt::new(
                if self.last.service.has_gas_tube() {
                    "Enter liquid tube diameter (inches, e.g. 3/8, or mm) or [Auto]"
                } else if self.last.service.is_refrigerant() {
                    "Enter tube diameter (inches, e.g. 3/8, or mm) or [Auto]"
                } else {
                    "Enter pipe diameter (mm) or [Auto]"
                },
                Accept::TEXT,
            )
            .default(self.shown_dn()),
            PipeAsk::Gas => Prompt::new("Enter gas tube diameter (inches, e.g. 5/8, or mm)", Accept::TEXT)
                .default(self.size_text(self.last.gas_mm.unwrap_or(15.88))),
            PipeAsk::HpGas => Prompt::new("Enter high/low-pressure gas tube diameter (inches, e.g. 3/4, or mm)", Accept::TEXT)
                .default(self.size_text(self.last.gas2_mm.unwrap_or(19.05))),
            PipeAsk::Insulation => Prompt::new("Enter insulation thickness (mm)", Accept::NUMBER).default(format!("{}", self.last.insulation_mm)),
            PipeAsk::Slant(ask) => self.slant.prompt(ask, self.pts.last().copied()),
            PipeAsk::Point => match self.pts.last().copied() {
                None => Prompt::new("Specify start point of pipe", Accept::POINT).kw(match self.last.service {
                    PipeService::RefrigerantPair => &["Service", "Leg", "Liquid", "Gas", "Insulation"][..],
                    PipeService::RefrigerantTriple => &["Service", "Leg", "Liquid", "Gas", "HPgas", "Insulation"][..],
                    _ => &["Service", "Leg", "Diameter", "Insulation"][..],
                }),
                last => Prompt::new("Specify next point", Accept::POINT).kw(&["Vertical", "Undo"]).base_opt(last),
            },
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask != PipeAsk::Point {
            return self.option(s, &i);
        }
        match i {
            Input::Keyword(k) => self.keyword(s, &k),
            Input::Point(p) => self.point(s, p),
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<EntityKind> {
        self.pts.last().map(|l| vec![EntityKind::Line(cadcraft_doc::Line { a: l.to3(0.0), b: c.to3(0.0) })]).unwrap_or_default()
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        // The run under way, as wide as it will be.
        let (Some(last), Ok(p)) = (self.pts.last().copied(), self.params(s)) else { return Vec::new() };
        if last.near(c, 1e-9) {
            return Vec::new();
        }
        let (p, c) = match self.ask {
            PipeAsk::Point => (p, c),
            // The length that goes up or down, towards the cursor.
            PipeAsk::Slant(SlantAsk::Way) => (slanted(&self.slant, &p), self.slant.end(p.units, last, (c - last).normalized())),
            _ => return Vec::new(),
        };
        let p = PipeParams { length: last.dist(c), ..p };
        let rotation = (c - last).angle();
        p.generate(false).map(|pieces| cadcraft_doc::preview_entities(pieces, last, rotation)).unwrap_or_default()
    }
}

/// PIPEFITTINGS: what the pipes of the drawing need where they meet and cross, as a list and as counts.
fn run_pipefittings(s: &mut Session, p: &Value) -> Result<Value> {
    let scope = Scope::of("pipefittings", s, p)?;
    let fittings = scope.drawing(s.doc()?).pipe_fittings();
    let mut counts = serde_json::Map::new();
    for f in &fittings {
        let n = counts.get(f.kind.name()).and_then(Value::as_u64).unwrap_or(0);
        counts.insert(f.kind.name().into(), json!(n + 1));
    }
    let list: Vec<Value> = fittings
        .iter()
        .map(|f| {
            json!({
                "kind": format!("{:?}", f.kind), "name": f.kind.name(), "at": [f.at.x, f.at.y], "service": f.service.name(),
                "leg": f.leg.name(), "size": f.size, "pipes": f.pipes.iter().map(|h| h.hex()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(scope.told(s, list.len(), json!({ "fittings": list, "counts": counts })))
}
