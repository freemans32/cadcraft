//! Pipework parts: PIPEPARTADD puts a valve, a pump, a vessel, a refrigerant branch or a branch-selector box on the
//! drawing (turned along the pipe it is put on), PIPEPARTEDIT changes parts already drawn, PIPEPARTMODELS lists the library.

use cadcraft_doc::{Drawing, EntityKind, Handle, HvacUnits, PartCategory, PartEntry, PartParams, part_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad, str_param};

use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Most parts one PIPEPARTEDIT changes.
const MAX_EDITED: usize = 10_000;
/// How far from a pipe's axis a click still means that pipe, mm.
const REACH_MM: f64 = 150.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("pipepartadd", "Pipework Part", run_add)
            .menu(&["Draw", "HVAC", "Pipework Part"])
            .params(
                "{at ([x, y]), model (a name of the library, in English or French; see pipepartmodels) | kind?, name? (the tag; default V1, P2…), rotation? (degrees; default along the pipe it is put on), \
                 dn? (mm), outlets? (a header or a box: its length follows), volume? (l), power? (kW), height? | length? | width? (mm: the part's H, and L along the pipe and P across), connections?, labelHeight? (mm), insulation? (mm, for a Y joint, a header or a manifold; default that of the pipe it is put on)} → {handle, name, model}",
            )
            .interactive(|s| Ok(Box::new(PartAddM::new(s)))),
        CommandSpec::new("pipepartedit", "Edit Pipework Part", run_edit).params(
            "{handle | handles, name?, model?, brand?, dn? (mm or null), outlets?, volume? (l or null), power? (kW or null), flow? (m³/h or null), head? (kPa or null), \
             weight? (kg or null), loss? (kPa at the design flow, or null) | kvs? (m³/h for 1 bar) | equivalentLength? (m of pipe) | zeta? (loss coefficient): the pressure the part \
             loses in a network, the first given in that order, else the kind's indicative one; connections?, insulation? (mm round a Y joint, a header or a manifold, 0 for none), height? (mm or null), length? | width? (mm: L along the pipe, P across); model? a model of the library: the part takes its size, outlets and connections (its tag and its pipe size stay)} → {changed}",
        ),
        CommandSpec::new("refrigerantcheck", "Check Refrigerant", run_check).report_only().menu(&["Draw", "HVAC", "Check Refrigerant"]).params(
            "{} → {networks: [{outdoor (an outdoor unit, or the pipe riser the network starts at when its outdoor unit is on another floor), sourceRiser?, risers (the pipe risers it reaches: what the other floors serve is typed on their lines and added to the index), units, index, parts: [{handle, kind, model, units, index, outlets: [{outlet, units, index}], recommended?}], warnings}], unconnected, warnings}: \
             from each outdoor unit the refrigerant pipes, joints, headers and branch boxes are followed to the indoor units (and the air handling units with a \
             direct-expansion coil); the units and the capacity index (cooling kW × 10) are counted at each outlet and below each joint or header, and what is over the \
             limits is told (5 units and index 140 per outlet of a box, 250 joining two; the joint or header suited to the index below it)",
        ),
        CommandSpec::new("refrigerantcharge", "Check Refrigerant Charge", run_charge).params(
            "{height? (m, default 2.5: the height of the rooms, a space has none)} → {systems: [{outdoor, name, refrigerant, chargeKg, limitKgM3?, rooms: [{space, volumeM3, limitKg, ok}], warnings}], problems}: \
             the charge typed on each outdoor unit (`charge` in kg and `refrigerant` in EQUIPMENTEDIT, from the manufacturer's data) against the practical limit of the refrigerant (NF EN 378-1, annex C: kg per m³ of the \
             smallest room served); only R410A (0.44 kg/m³) is checked, the other fluids are reported as not checked",
        ),
        CommandSpec::new("pipepartmodels", "Pipework Part Library", run_models).params(
            "{category? (valves|fittings|airAndDirt|instruments|pumps|vesselsAndTanks|heatSources|refrigerantBranches|branchBoxes), q? (words found in the name)} → \
             {categories: [{name, title}], models: [{name, nameFr, category, kind, user, outlets, connections, dn, volume, power, height, length, width}]} | \
             {save: handle (a part kept as a model of the drawing), name, category?} → {saved} | {delete: name (a model of the drawing's own)} → {deleted}",
        ),
    ]
}

/// What PIPEPARTADD remembers between uses: the model chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct PartLastUsed {
    pub model: String,
}

impl Default for PartLastUsed {
    fn default() -> Self {
        PartLastUsed { model: "Isolation valve (ball)".into() }
    }
}

fn other(m: impl Into<String>) -> EngineError {
    EngineError::Other(m.into())
}

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    other(e.to_string())
}

fn number(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite() && *x > 0.0).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a number above 0"))),
    }
}

/// A value that a number sets and null clears: absent keeps.
fn clearable(cmd: &str, p: &Value, key: &str) -> Result<Option<Option<f64>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(_) => Ok(Some(number(cmd, p, key)?)),
    }
}

/// The insulation of a joint, mm: 0 takes it off.
fn insulation_param(cmd: &str, p: &Value) -> Result<Option<f64>> {
    if p.get("insulation").and_then(Value::as_f64) == Some(0.0) { Ok(Some(0.0)) } else { number(cmd, p, "insulation") }
}

/// A whole number from a command: `6` or `6.0` (a palette field sends the second).
fn whole(cmd: &str, p: &Value, key: &str) -> Result<Option<u32>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(f)).map(|f| f as u64))
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number"))),
    }
}

/// How many outlets a part of `kind` is given: a header, a manifold or a box has one at least.
fn outlets_param(cmd: &str, p: &Value, kind: cadcraft_doc::PartKind) -> Result<Option<u32>> {
    let n = whole(cmd, p, "outlets")?;
    if n == Some(0) && kind.length_for_outlets_mm(1).is_some() {
        return Err(bad(cmd, "`outlets` is 1 or more"));
    }
    Ok(n)
}

/// The tag a new part of `model` takes: its prefix and a number past those of that prefix already drawn.
fn next_tag(d: &Drawing, model: &PartEntry) -> String {
    let prefix = model.tag_prefix();
    let like = d.model.iter().filter_map(|e| part_of(e)).filter(|p| p.name.starts_with(prefix)).count();
    let used = d.model.iter().filter_map(|e| part_of(e)).filter_map(|p| p.name.strip_prefix(prefix)?.parse::<u32>().ok());
    let n = used.max().unwrap_or(0).max(like as u32).saturating_add(1);
    format!("{prefix}{n}")
}

/// The pipe of `storey` nearest `at` within reach: its handle, the point on its axis, its direction (radians) and how far along it the point is.
fn pipe_under(d: &Drawing, at: Vec2, storey: u64) -> Option<(Handle, Vec2, f64, f64)> {
    let mut best: Option<(f64, Handle, Vec2, f64, f64)> = None;
    for e in d.model.iter().filter(|e| cadcraft_doc::storey_key(&e.common.xdata) == storey) {
        let Some((p, a, b)) = d.pipe_ends(e.handle) else { continue };
        let reach = p.units.to_units(REACH_MM.max(p.plan_width_mm() / 2.0));
        let len = a.dist(b);
        if len <= 1e-9 {
            continue;
        }
        let dir = (b - a) / len;
        let t = (at - a).dot(dir).clamp(0.0, len);
        let foot = a + dir * t;
        let off = foot.dist(at);
        if off <= reach && best.as_ref().is_none_or(|x| off < x.0) {
            best = Some((off, e.handle, foot, dir.angle(), t));
        }
    }
    best.map(|(_, h, foot, angle, t)| (h, foot, angle, t))
}

/// Puts a part made from `model` at `at` (on the pipe under it, turned along it, unless `rotation` is given).
fn place(
    s: &mut Session,
    model: &PartEntry,
    name: Option<String>,
    at: Vec2,
    rotation: Option<f64>,
    tweak: impl FnOnce(&mut PartParams),
) -> Result<Handle> {
    let d = s.doc()?;
    let name = name.unwrap_or_else(|| next_tag(d, model));
    let mut p = model.params(&name, HvacUnits::of(d));
    let common = s.common_at(&[at]);
    let under = pipe_under(d, at, cadcraft_doc::storey_key(&common.xdata));
    let (at, angle, on) = match (rotation, under) {
        (Some(r), _) => (at, r, None),
        (None, Some((pipe, foot, a, t))) => (foot, a, Some((pipe, t))),
        (None, None) => (at, 0.0, None),
    };
    // A joint put on a lagged pipe is lagged as it is, whichever way it is turned.
    if let Some(pipe) = under.and_then(|u| d.pipe_ends(u.0)).filter(|_| p.kind.takes_insulation()) {
        p.insulation_mm = pipe.0.insulation_mm;
    }
    tweak(&mut p);
    p.validate().map_err(doc_err)?;
    let (inline, gap) = (p.kind.is_inline(), p.units.to_units(p.length_mm));
    let space = s.space();
    let h = s.doc_mut()?.add_part(&space, common, &p, at, angle).map_err(doc_err)?;
    // A part in the line of a pipe cuts it: the pipe goes up to the part and on from it (when the part fits inside the pipe).
    if let (true, Some((pipe, t))) = (inline, on) {
        s.doc_mut()?.split_pipe(pipe, t, gap).map_err(doc_err)?;
    }
    // A part put on a named network is on it.
    super::network::propagate(s);
    Ok(h)
}

fn model_param(d: &Drawing, cmd: &str, p: &Value) -> Result<PartEntry> {
    if let Some(n) = str_param(p, "model") {
        return d.part_entry_named(n).ok_or_else(|| bad(cmd, format!("no model `{n}` in the library (see pipepartmodels)")));
    }
    if let Some(k) = str_param(p, "kind") {
        let kind = cadcraft_doc::PartKind::parse(k).ok_or_else(|| bad(cmd, "unknown `kind`"))?;
        return d.part_library().into_iter().find(|m| m.kind() == kind).ok_or_else(|| bad(cmd, "no model of that kind"));
    }
    Err(bad(cmd, "`model` (a name of the library) or `kind` is required"))
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipepartadd";
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let model = model_param(s.doc()?, CMD, p)?;
    let rotation = p
        .get("rotation")
        .filter(|v| !v.is_null())
        .map(|v| v.as_f64().filter(|r| r.is_finite()).map(f64::to_radians))
        .map(|r| r.ok_or_else(|| bad(CMD, "`rotation` must be a number of degrees")))
        .transpose()?;
    let (dn, volume, power) = (number(CMD, p, "dn")?, number(CMD, p, "volume")?, number(CMD, p, "power")?);
    let (length, width, label) = (number(CMD, p, "length")?, number(CMD, p, "width")?, number(CMD, p, "labelHeight")?);
    let outlets = outlets_param(CMD, p, model.kind())?;
    let height = number(CMD, p, "height")?;
    let connections = str_param(p, "connections").map(str::to_string);
    let insulation = insulation_param(CMD, p)?;
    let (loss, kvs) = (number(CMD, p, "loss")?, number(CMD, p, "kvs")?);
    let h = place(s, &model, str_param(p, "name").map(str::to_string), at, rotation, |part| {
        part.dn_mm = dn.or(part.dn_mm);
        part.volume_l = volume.or(part.volume_l);
        part.power_kw = power.or(part.power_kw);
        part.length_mm = length.unwrap_or(part.length_mm);
        part.width_mm = width.unwrap_or(part.width_mm);
        part.label_height_mm = label.unwrap_or(part.label_height_mm);
        part.height_mm = height.or(part.height_mm);
        part.insulation_mm = insulation.unwrap_or(part.insulation_mm);
        (part.loss_kpa, part.kvs) = (loss.or(part.loss_kpa), kvs.or(part.kvs));
        if let Some(n) = outlets {
            part.outlets = n;
            // A header or a box as long as its outlets need, unless a length was given.
            if length.is_none()
                && let Some(l) = part.kind.length_for_outlets_mm(n)
            {
                part.length_mm = l;
            }
        }
        if let Some(c) = connections {
            part.connections = c;
        }
    })?;
    let placed = part_of(s.doc()?.entity(h).ok_or_else(|| other("Cannot find that part."))?).ok_or_else(|| other("The part was not drawn."))?;
    Ok(json!({ "handle": h.hex(), "name": placed.name, "model": placed.model }))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipepartedit";
    let hs = super::arch::handles_param(CMD, p)?;
    if hs.is_empty() || hs.len() > MAX_EDITED {
        return Err(bad(CMD, format!("select 1 to {MAX_EDITED} parts")));
    }
    let (dn, volume, power) = (clearable(CMD, p, "dn")?, clearable(CMD, p, "volume")?, clearable(CMD, p, "power")?);
    let (flow, head, weight) = (clearable(CMD, p, "flow")?, clearable(CMD, p, "head")?, clearable(CMD, p, "weight")?);
    let (loss, kvs) = (clearable(CMD, p, "loss")?, clearable(CMD, p, "kvs")?);
    let (eq_length, zeta) = (clearable(CMD, p, "equivalentLength")?, clearable(CMD, p, "zeta")?);
    let (length, width) = (number(CMD, p, "length")?, number(CMD, p, "width")?);
    let (height, insulation) = (clearable(CMD, p, "height")?, insulation_param(CMD, p)?);
    let d = s.doc()?;
    let mut next = Vec::with_capacity(hs.len());
    for h in &hs {
        let mut pp = d.entity(*h).and_then(|e| part_of(e)).ok_or_else(|| other("Select pipework parts only."))?;
        if let Some(n) = str_param(p, "name") {
            pp.name = n.to_string();
        }
        if let Some(m) = str_param(p, "model") {
            // A model of the library gives its values (the tag and the pipe's size stay); another text is only a name.
            match d.part_entry_named(m) {
                Some(lib) => take_model(&mut pp, &lib),
                None => pp.model = m.to_string(),
            }
        }
        if let Some(b) = str_param(p, "brand") {
            pp.brand = b.to_string();
        }
        if let Some(c) = str_param(p, "connections") {
            pp.connections = c.to_string();
        }
        pp.dn_mm = dn.unwrap_or(pp.dn_mm);
        pp.volume_l = volume.unwrap_or(pp.volume_l);
        pp.power_kw = power.unwrap_or(pp.power_kw);
        pp.flow_m3h = flow.unwrap_or(pp.flow_m3h);
        pp.head_kpa = head.unwrap_or(pp.head_kpa);
        pp.weight_kg = weight.unwrap_or(pp.weight_kg);
        pp.loss_kpa = loss.unwrap_or(pp.loss_kpa);
        pp.kvs = kvs.unwrap_or(pp.kvs);
        pp.equivalent_length_m = eq_length.unwrap_or(pp.equivalent_length_m);
        pp.zeta = zeta.unwrap_or(pp.zeta);
        pp.length_mm = length.unwrap_or(pp.length_mm);
        pp.width_mm = width.unwrap_or(pp.width_mm);
        pp.insulation_mm = insulation.unwrap_or(pp.insulation_mm);
        pp.height_mm = height.unwrap_or(pp.height_mm);
        if let Some(v) = super::altitude_param(CMD, p)? {
            pp.bottom_mm = v;
        }
        if let Some(n) = outlets_param(CMD, p, pp.kind)? {
            pp.outlets = n;
            // The part is as long as its outlets need, unless a length was given: it changes on the drawing as a unit does.
            if length.is_none()
                && let Some(l) = pp.kind.length_for_outlets_mm(n)
            {
                pp.length_mm = l;
            }
        }
        pp.validate().map_err(doc_err)?;
        next.push((*h, pp));
    }
    s.doc()?.check_redrawable(next.iter().map(|n| n.0)).map_err(doc_err)?;
    let d = s.doc_mut()?;
    for (h, pp) in &next {
        d.regenerate_part(*h, pp).map_err(doc_err)?;
    }
    Ok(json!({ "changed": next.len() }))
}

/// Gives `pp` the values of library model `m`: its kind, sizes, outlets and connections (its tag and its pipe's size stay).
fn take_model(pp: &mut PartParams, m: &PartEntry) {
    let dn = pp.dn_mm;
    let fresh = m.params(&pp.name, pp.units);
    let insulation_mm = if fresh.kind.takes_insulation() { pp.insulation_mm } else { 0.0 };
    *pp = PartParams {
        dn_mm: dn.or(fresh.dn_mm),
        label_height_mm: pp.label_height_mm,
        insulation_mm,
        bottom_mm: pp.bottom_mm,
        stand: pp.stand,
        network: pp.network.clone(),
        ..fresh
    };
}

fn category_name(c: PartCategory) -> &'static str {
    match c {
        PartCategory::Valves => "valves",
        PartCategory::Fittings => "fittings",
        PartCategory::AirAndDirt => "airAndDirt",
        PartCategory::Instruments => "instruments",
        PartCategory::Pumps => "pumps",
        PartCategory::VesselsAndTanks => "vesselsAndTanks",
        PartCategory::HeatSources => "heatSources",
        PartCategory::RefrigerantBranches => "refrigerantBranches",
        PartCategory::BranchBoxes => "branchBoxes",
    }
}

fn run_models(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "pipepartmodels";
    // A part kept as a model of the drawing, or a model of the drawing's own removed.
    if let Some(h) = super::curves::handle_param(p, "save") {
        let name = str_param(p, "name").ok_or_else(|| bad(CMD, "`name` is required to save a model"))?;
        let part = s.doc()?.entity(h).and_then(|e| part_of(e)).ok_or_else(|| other("Select a pipework part to keep as a model."))?;
        let category = match str_param(p, "category") {
            Some(c) => category_named(c).ok_or_else(|| bad(CMD, "unknown `category`"))?,
            None => part.kind.category(),
        };
        s.doc_mut()?.save_part_model(name, category, &part).map_err(doc_err)?;
        return Ok(json!({ "saved": name.trim() }));
    }
    if let Some(name) = str_param(p, "delete") {
        return if s.doc_mut()?.delete_part_model(name) {
            Ok(json!({ "deleted": name.trim() }))
        } else {
            Err(other("The drawing has no model of that name of its own."))
        };
    }
    let wanted = match str_param(p, "category") {
        Some(c) => Some(category_named(c).ok_or_else(|| bad(CMD, "unknown `category`"))?),
        None => None,
    };
    let words: Vec<String> = str_param(p, "q").map(|q| q.to_lowercase().split_whitespace().map(str::to_string).collect()).unwrap_or_default();
    let models: Vec<Value> = s
        .doc()?
        .part_library()
        .into_iter()
        .filter(|m| wanted.is_none_or(|c| m.category == c))
        .filter(|m| {
            let hay = format!("{} {} {}", m.name, m.name_fr, m.connections()).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .map(|m| {
            json!({
                "name": m.name, "nameFr": m.name_fr, "category": category_name(m.category), "kind": m.kind().name(), "user": m.user,
                "outlets": m.outlets(), "connections": m.connections(), "dn": m.template.dn_mm, "volume": m.template.volume_l, "power": m.template.power_kw,
                "height": m.template.height_mm, "length": m.template.length_mm, "width": m.template.width_mm,
            })
        })
        .collect();
    let categories: Vec<Value> = PartCategory::ALL.into_iter().map(|c| json!({ "name": category_name(c), "title": c.title() })).collect();
    Ok(json!({ "categories": categories, "models": models }))
}

fn run_check(s: &mut Session, _p: &Value) -> Result<Value> {
    let r = s.doc()?.check_refrigerant().map_err(doc_err)?;
    let networks: Vec<Value> = r
        .networks
        .iter()
        .map(|n| {
            json!({
                "outdoor": n.outdoor.hex(), "sourceRiser": n.source_riser, "risers": n.risers, "units": n.units, "index": n.index, "warnings": n.warnings,
                "parts": n.parts.iter().map(|x| json!({
                    "handle": x.handle.hex(), "kind": x.kind.name(), "model": x.model, "units": x.units, "index": x.index, "recommended": x.recommended,
                    "outlets": x.outlets.iter().map(|o| json!({ "outlet": o.outlet + 1, "units": o.units, "index": o.index })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "networks": networks, "unconnected": r.unconnected.iter().map(|h| h.hex()).collect::<Vec<_>>(), "warnings": r.warnings }))
}

fn run_charge(s: &mut Session, p: &Value) -> Result<Value> {
    let height = super::f64_or(p, "height", 2.5);
    let systems = s.doc()?.check_refrigerant_charge(height).map_err(doc_err)?;
    let problems = systems.iter().filter(|x| !x.warnings.is_empty()).count();
    let rows: Vec<Value> = systems
        .iter()
        .map(|x| {
            json!({
                "outdoor": x.outdoor.hex(), "name": x.name, "refrigerant": x.refrigerant, "chargeKg": x.charge_kg, "limitKgM3": x.limit_kg_m3, "warnings": x.warnings,
                "rooms": x.rooms.iter().map(|r| json!({ "space": r.space, "volumeM3": r.volume_m3, "limitKg": r.limit_kg, "ok": r.ok })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "systems": rows, "problems": problems }))
}

fn category_named(name: &str) -> Option<PartCategory> {
    PartCategory::ALL.into_iter().find(|x| category_name(*x).eq_ignore_ascii_case(name))
}

/// PIPEPARTADD at the command line: pick the model (or use the last), click where the part goes, then its orientation (a second click, an
/// angle typed, or Enter): a part in the line of a pipe, clicked on the pipe, turns along it and cuts it at once.
struct PartAddM {
    model: String,
    ask_model: bool,
    /// The place clicked while the orientation is asked, and the angle along the pipe under it (radians), if there is one.
    rotation_at: Option<(Vec2, Option<f64>)>,
    /// The point of the part the cursor holds: Tab goes round them.
    anchor: super::Anchor,
}

impl PartAddM {
    fn new(s: &Session) -> Self {
        // The last model used may be one of another drawing's own.
        let last = Some(&s.last_used.part.model).filter(|m| s.doc().is_ok_and(|d| d.part_entry_named(m).is_some())).cloned();
        PartAddM { model: last.unwrap_or_else(|| PartLastUsed::default().model), ask_model: false, rotation_at: None, anchor: super::Anchor::CENTRE }
    }

    /// Where the part's centre is when the cursor holds its anchor at `at`, the part turned by `rotation`.
    fn origin(&self, s: &Session, model: &PartEntry, at: Vec2, rotation: f64) -> Vec2 {
        let Ok(d) = s.doc() else { return at };
        let units = HvacUnits::of(d);
        let p = model.params(&next_tag(d, model), units);
        self.anchor.origin_for(at, units, p.length_mm, p.width_mm, false, rotation)
    }

    /// Puts the part clicked at `at`, `rotation` radians (none: along the pipe under it, or not turned), and remembers the model.
    fn put(&mut self, s: &mut Session, model: &PartEntry, at: Vec2, rotation: Option<f64>) {
        match place(s, model, None, at, rotation, |_| {}) {
            Ok(_) => s.last_used.part.model = self.model.clone(),
            Err(e) => s.echo(e.to_string()),
        }
    }
}

impl Interactive for PartAddM {
    fn name(&self) -> &'static str {
        "PIPEPARTADD"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        s.echo(format!("Current settings: Model = {}", self.model));
        Ok(Step::Continue)
    }
    fn cycle_alignment(&mut self, _s: &mut Session) -> Option<String> {
        (!self.ask_model).then(|| {
            self.anchor = self.anchor.next();
            format!("Insertion point = {}", self.anchor.name())
        })
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.ask_model {
            // A branch box is chosen by its number of outlets, not by typing the name of a model.
            if cadcraft_doc::standard_part_model_named(&self.model).is_some_and(|m| m.kind == cadcraft_doc::PartKind::BranchBox) {
                let counts = cadcraft_doc::branch_box_outlet_counts(&self.model);
                let now = cadcraft_doc::standard_part_model_named(&self.model).map_or(0, |m| m.outlets);
                return Prompt::new(
                    format!("Enter the number of outlets ({})", counts.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")),
                    Accept::TEXT,
                )
                .default(now.to_string());
            }
            return Prompt::new("Enter the name of a model of the library", Accept::TEXT).default(self.model.clone());
        }
        if let Some((at, along)) = self.rotation_at {
            let default = along.map_or("0".to_string(), |a| format!("{:.0}", a.to_degrees()));
            return Prompt::new("Specify rotation angle", Accept::POINT_OR_NUMBER).base(at).default(default);
        }
        Prompt::new("Specify the place of the part", Accept::POINT).kw(&["Model"])
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if self.ask_model {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                let outlets = t.trim().parse::<u32>().ok();
                let is_box = cadcraft_doc::standard_part_model_named(&self.model).is_some_and(|m| m.kind == cadcraft_doc::PartKind::BranchBox);
                if let (true, Some(n)) = (is_box, outlets) {
                    match cadcraft_doc::branch_box_with_outlets(n, &self.model) {
                        Some(m) => {
                            self.model = m.name.to_string();
                            s.echo(format!("Current settings: Model = {}", m.short_name(false)));
                        }
                        None => s.echo(format!(
                            "No branch box with that number of outlets: {}.",
                            cadcraft_doc::branch_box_outlet_counts(&self.model).iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                        )),
                    }
                    self.ask_model = false;
                    return Ok(Step::Continue);
                }
                match s.doc().ok().and_then(|d| d.part_entry_named(t)) {
                    Some(m) => {
                        self.model = m.name.clone();
                        s.echo(format!("Current settings: Model = {}", self.model));
                    }
                    None => s.echo("Not a model of the library: see PIPEPARTMODELS."),
                }
            }
            self.ask_model = false;
            return Ok(Step::Continue);
        }
        let Some(model) = s.doc().ok().and_then(|d| d.part_entry_named(&self.model)) else { return Ok(Step::Done) };
        if let Some((at, _)) = self.rotation_at {
            // The orientation: a click gives the direction from the first one, a number is degrees, Enter takes the default (along the pipe, or 0).
            let (at, along) = self.rotation_at.unwrap_or((at, None));
            let rotation = match &i {
                Input::Point(p) if !p.near(at, 1e-9) => Some((*p - at).angle()),
                Input::Text(t) | Input::Keyword(t) => match t.trim().parse::<f64>().ok().filter(|a| a.is_finite()) {
                    Some(deg) => Some(deg.to_radians()),
                    None => {
                        s.echo("Requires an angle in degrees.");
                        return Ok(Step::Continue);
                    }
                },
                Input::Cancel => {
                    self.rotation_at = None;
                    return Ok(Step::Continue);
                }
                _ => None,
            };
            self.rotation_at = None;
            let angle = rotation.or(along).unwrap_or(0.0);
            let centre = self.origin(s, &model, at, angle);
            self.put(s, &model, centre, Some(angle));
            return Ok(Step::Continue);
        }
        match i {
            Input::Keyword(k) if k == "Model" => {
                self.ask_model = true;
                Ok(Step::Continue)
            }
            Input::Point(at) => {
                let on_pipe = s.doc().ok().and_then(|d| pipe_under(d, at, cadcraft_doc::storey_key(&s.common_at(&[at]).xdata)));
                if model.kind().is_inline() && on_pipe.is_some() {
                    // In the line of the pipe it was clicked on: along it, and the pipe is cut.
                    self.put(s, &model, at, None);
                } else {
                    self.rotation_at = Some((at, on_pipe.map(|(_, _, angle, _)| angle)));
                }
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
    fn preview(&self, _s: &Session, _c: Vec2) -> Vec<EntityKind> {
        Vec::new()
    }
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<cadcraft_doc::Entity> {
        let Ok(d) = s.doc() else { return Vec::new() };
        let Some(model) = d.part_entry_named(&self.model) else { return Vec::new() };
        let p = model.params(&next_tag(d, &model), HvacUnits::of(d));
        // While the orientation is asked: at the place clicked, turned towards the cursor (along the pipe until it moves).
        let (at, angle) = match self.rotation_at {
            Some((at, _)) if !c.near(at, 1e-9) => {
                let a = (c - at).angle();
                (self.origin(s, &model, at, a), a)
            }
            Some((at, along)) => {
                let a = along.unwrap_or(0.0);
                (self.origin(s, &model, at, a), a)
            }
            None => match pipe_under(d, c, cadcraft_doc::storey_key(&s.common_at(&[c]).xdata)) {
                Some((_, foot, a, _)) if model.kind().is_inline() => (foot, a),
                _ => (self.origin(s, &model, c, 0.0), 0.0),
            },
        };
        p.generate().map(|pieces| cadcraft_doc::preview_entities(pieces, at, angle)).unwrap_or_default()
    }
}
