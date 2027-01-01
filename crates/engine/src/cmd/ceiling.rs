//! What a ceiling is made of, as the commands take it (CEILINGADD, DESIGNEDIT), its lower parts and its hatches, and what follows when something above it
//! changes: its framework is turned to what carries it, and the roof frame takes its weight.

use std::sync::Arc;

use cadcraft_doc::{
    BoardType, CeilingBuild, CeilingDrop, CeilingHatch, CeilingInsulation, CeilingKind, CeilingParams, CeilingShown, CeilingSlope, CeilingSupport,
    Drawing, EntityKind, Handle, ceiling_of,
};
use cadcraft_geom::{Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::design::{doc_err, flag, number, other, parse_number};
use super::railing::{names_any, word};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

/// What a ceiling is made of, as the commands take it.
macro_rules! build_doc {
    () => {
        concat!(
            "ceilingKind? (tiles|furring|studs|panelling|plaster), board? (standard|moisture|fire|acoustic), boardLayers? (1 or 2), insulation? (none|glassWool|rockWool|blownGlassWool|blownRockWool|cellulose|woodFibre), \
             insulationThickness? (mm), vapour? (a vapour barrier under the insulation), furringSpacing? (mm; 0: by the weight of the insulation), shown? (framework|boards|outline: on the plan), \
             ceilingSlope? (degrees; 0: level. It hangs then from the rafters, its elevation that of its lowest edge), slopeToward? (degrees: the way it goes up), panelling: ",
            super::roofedge::soffit_doc!()
        )
    };
}
pub(super) use build_doc;

const KEYS: [&str; 10] =
    ["ceilingKind", "board", "boardLayers", "insulation", "insulationThickness", "vapour", "furringSpacing", "shown", "ceilingSlope", "slopeToward"];
const FINISH_KEYS: [&str; 4] = ["soffitKind", "soffitColour", "soffitBoard", "soffitVent"];
/// The insulation put over a ceiling under a roof space when none is asked for, mm.
const ATTIC_MM: f64 = 300.0;

/// Whether `p` says what a ceiling is made of.
pub(super) fn names_build(p: &Value) -> bool {
    names_any(p, &KEYS)
}

/// What `p` says of the make of ceiling `c`, the rest as it is.
pub(super) fn change_build(cmd: &str, p: &Value, c: &mut CeilingParams) -> Result<()> {
    if !names_build(p) && !(c.build.is_some() && names_any(p, &FINISH_KEYS)) {
        return Ok(());
    }
    if c.lining.is_some() {
        return Err(bad(cmd, "a soffit is lined, it is not built as a ceiling"));
    }
    let was = c.build.as_ref().map(|b| b.kind);
    let kind = word(cmd, p, "ceilingKind", CeilingKind::ALL, CeilingKind::parse)?;
    let mut b = c.build.take().unwrap_or_else(|| CeilingBuild { kind: CeilingKind::Tiles, ..CeilingBuild::default() });
    b.kind = kind.unwrap_or(b.kind);
    b.board = word(cmd, p, "board", BoardType::ALL, BoardType::parse)?.unwrap_or(b.board);
    if let Some(n) = number(cmd, p, "boardLayers")? {
        b.layers = n.round().clamp(0.0, 10.0) as usize;
    }
    b.insulation = word(cmd, p, "insulation", CeilingInsulation::ALL, CeilingInsulation::parse)?.unwrap_or(b.insulation);
    b.insulation_mm = number(cmd, p, "insulationThickness")?.unwrap_or(b.insulation_mm);
    b.vapour = flag(cmd, p, "vapour")?.unwrap_or(b.vapour);
    if let Some(v) = number(cmd, p, "furringSpacing")? {
        b.pitch_mm = (v != 0.0).then_some(v);
    }
    b.shown = word(cmd, p, "shown", CeilingShown::ALL, CeilingShown::parse)?.unwrap_or(b.shown);
    super::roofedge::change_finish(cmd, p, &mut b.panelling)?;
    let (deg, toward) = (number(cmd, p, "ceilingSlope")?, number(cmd, p, "slopeToward")?);
    if deg.is_some() || toward.is_some() {
        let now = b.slope.unwrap_or(CeilingSlope { deg: 0.0, toward_deg: 90.0 });
        let s = CeilingSlope { deg: deg.unwrap_or(now.deg), toward_deg: toward.unwrap_or(now.toward_deg) };
        b.slope = (s.deg != 0.0).then_some(s);
    }
    let kind = b.kind;
    c.build = Some(b);
    match (kind, was) {
        // From a framework back to a grid.
        (CeilingKind::Tiles, Some(k)) if k != CeilingKind::Tiles => {
            (c.tile_x_mm, c.tile_y_mm) = (600.0, 600.0);
            c.angle_deg = 0.0;
        }
        (CeilingKind::Tiles, _) => {}
        // `None`: not settled yet when it is drawn, its supports are read once it is there.
        _ => c.settle(),
    }
    c.validate().map_err(doc_err)
}

/// Finishes ceiling `h` just drawn: what is above it is read, and one under a roof space takes its insulation unless `asked` says what it wants.
pub(super) fn settle_new(s: &mut Session, h: Handle, asked: bool) -> Result<()> {
    let d = s.doc()?;
    let Some(mut c) = d.refitted_ceiling(h).or_else(|| d.entity(h).and_then(|e| ceiling_of(e)).filter(|c| c.build.is_some())) else { return Ok(()) };
    let mut said = Vec::new();
    if let Some(b) = &mut c.build
        && !asked
        && matches!(b.above.support, CeilingSupport::Trusses | CeilingSupport::Rafters)
        && b.kind != CeilingKind::Plaster
        && b.insulation == CeilingInsulation::None
    {
        (b.insulation, b.insulation_mm, b.vapour) = (CeilingInsulation::GlassWool, ATTIC_MM, true);
        said.push(format!("Ceiling {}: under a roof space, {:.0} mm of glass wool and a vapour barrier are laid on it", c.name, ATTIC_MM));
    }
    s.doc_mut()?.regenerate_ceiling(h, &c).map_err(doc_err)?;
    let st = c.study();
    if let Some(b) = &c.build {
        said.push(format!("Ceiling {}: {}, {:.1} kg/m²", c.name, b.above.support.label(), st.kg_m2));
    }
    said.extend(st.warnings.iter().map(|w| format!("Ceiling {}: {w}", c.name)));
    said.into_iter().for_each(|m| s.echo(m));
    Ok(())
}

/// After a command that changed the drawing: the ceilings read again what carries them, and the roof frames take the weight of those they carry.
pub(crate) fn after_command(s: &mut Session, before: Option<&Arc<Drawing>>) {
    let Ok(d) = s.doc() else { return };
    let changed = before.is_some_and(|b| !std::ptr::eq(b.as_ref(), d));
    if !changed || !d.model.iter().any(|e| ceiling_of(e).is_some_and(|c| c.build.is_some()) || weighed(e)) {
        return;
    }
    if refit(s).and_then(|()| super::frame::take_ceilings(s)).and_then(|()| refit(s)).is_err() {
        s.echo("A ceiling could not follow what carries it.");
    }
}

/// Whether an object is a roof frame that counts a drawn ceiling.
fn weighed(e: &cadcraft_doc::Entity) -> bool {
    cadcraft_doc::frame_of(e).is_some_and(|f| f.drawn_ceiling_kg_m2.is_some())
}

fn refit(s: &mut Session) -> Result<()> {
    let d = s.doc()?;
    let locked = |e: &cadcraft_doc::Entity| d.layer(&e.common.layer).is_some_and(|l| l.locked);
    let next: Vec<(Handle, CeilingParams)> =
        d.model.iter().filter(|e| !locked(e)).filter_map(|e| Some((e.handle, d.refitted_ceiling(e.handle)?))).collect();
    for (h, c) in next {
        s.doc_mut()?.regenerate_ceiling(h, &c).map_err(doc_err)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// The lower parts and the hatches
// ---------------------------------------------------------------------------------------------------------------

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("ceilingcasing", "Ceiling Casing", run_casing)
            .menu(&["Draw", "Architecture", "Ceiling Casing"])
            .params(
                "{duct (its handle: the casing takes its width and goes under it), gap? (mm round it, default 50) | points (3 or more), drop (mm under the ceiling) | \
                 handle (a ceiling), clear: true (takes its lower parts away)} → {handle (the ceiling), drop (mm), casings}: lowers a part of a ceiling of plasterboard, as round a duct",
            )
            .interactive(|s| {
                let d = &s.last_used.design;
                Ok(Box::new(CasingM { pts: Vec::new(), ask: CasingAsk::Duct, drop_mm: d.casing_drop_mm, gap_mm: d.casing_gap_mm }))
            }),
        CommandSpec::new("ceilinghatch", "Ceiling Hatch", run_hatch)
            .menu(&["Draw", "Architecture", "Ceiling Hatch"])
            .params(
                "{at ([x, y]: its centre, on a ceiling), size? (mm, default 600) | handle (a ceiling), clear: true (takes its hatches away)} → {handle (the ceiling), hatches}: \
                 a hatch to get above a ceiling",
            )
            .interactive(|s| Ok(Box::new(HatchM { size: false, mm: s.last_used.design.hatch_mm }))),
        CommandSpec::new("ceilingcasingsetup", "Ceiling Casing Settings", run_casing_setup).params(
            "{gap? (mm left round a duct, 0 to 1000), drop? (mm a casing traced goes under the ceiling, 20 to 2000)}: what the next casing put by hand is → {}",
        ),
        CommandSpec::new("ceilinghatchsetup", "Ceiling Hatch Settings", run_hatch_setup)
            .params("{size? (mm, 200 to 1500)}: the side of the next hatch put by hand → {}"),
    ]
}

/// The built ceiling over `p` on the storey shown.
fn ceiling_at(d: &Drawing, p: Vec2) -> Result<(Handle, CeilingParams)> {
    let level = d.current_level().map(|l| l.name.as_str());
    d.model
        .iter()
        .filter(|e| cadcraft_doc::taken_on(level, e))
        .find_map(|e| {
            let c = ceiling_of(e).filter(|c| c.build.is_some())?;
            point_in_polygon(&c.outline, d.block_point(e.handle, p)?).then_some((e.handle, c))
        })
        .ok_or_else(|| other("There is no plasterboard, panelled or plastered ceiling there."))
}

fn cleared(s: &mut Session, cmd: &str, p: &Value, clear: impl Fn(&mut CeilingBuild)) -> Result<Handle> {
    let h = super::curves::handle_param(p, "handle").ok_or_else(|| bad(cmd, "`handle` (a ceiling) is required"))?;
    let mut c = s.doc()?.entity(h).and_then(|e| ceiling_of(e)).ok_or_else(|| other("Select a ceiling."))?;
    if let Some(b) = &mut c.build {
        clear(b);
    }
    s.doc_mut()?.regenerate_ceiling(h, &c).map_err(doc_err)?;
    Ok(h)
}

fn put_drop(s: &mut Session, h: Handle, mut c: CeilingParams, drop: CeilingDrop) -> Result<usize> {
    let Some(b) = &mut c.build else { return Err(other("Select a ceiling.")) };
    b.drops.push(drop);
    let n = b.drops.len();
    s.doc_mut()?.regenerate_ceiling(h, &c).map_err(doc_err)?;
    Ok(n)
}

fn run_casing(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilingcasing";
    if flag(CMD, p, "clear")? == Some(true) {
        let h = cleared(s, CMD, p, |b| b.drops.clear())?;
        return Ok(json!({ "handle": h.hex(), "casings": 0 }));
    }
    let d = s.doc()?;
    let (h, c, drop) = if let Some(duct) = super::curves::handle_param(p, "duct") {
        let (_, a, b) = d.duct_ends(duct).ok_or_else(|| other("Select a straight duct."))?;
        let (h, c) = ceiling_at(d, a.lerp(b, 0.5)).or_else(|_| ceiling_at(d, a)).or_else(|_| ceiling_at(d, b))?;
        let gap = number(CMD, p, "gap")?.unwrap_or(50.0).clamp(0.0, 1_000.0);
        let drop = d.casing_of_duct(h, duct, gap).ok_or_else(|| other("That duct does not go under the ceiling: there is nothing to box in."))?;
        (h, c, drop)
    } else if let Some(Value::Array(raw)) = p.get("points") {
        let pts =
            raw.iter().take(300).map(super::point_value).collect::<Option<Vec<_>>>().ok_or_else(|| bad(CMD, "`points` must be [x, y] points"))?;
        let drop_mm = number(CMD, p, "drop")?.ok_or_else(|| bad(CMD, "`drop` (mm) is required with `points`"))?;
        let middle = cadcraft_doc::middle_of(&pts).ok_or_else(|| bad(CMD, "`points` is 3 or more [x, y] points round an area"))?;
        let (h, c) = ceiling_at(d, middle)?;
        let outline = pts.iter().map(|q| d.block_point(h, *q)).collect::<Option<Vec<_>>>().unwrap_or_default();
        (h, c, CeilingDrop { outline, drop_mm })
    } else {
        return Err(bad(CMD, "`duct` (a duct) or `points` (3 or more) is required"));
    };
    let mm = drop.drop_mm;
    let n = put_drop(s, h, c, drop)?;
    Ok(json!({ "handle": h.hex(), "drop": mm, "casings": n }))
}

fn run_casing_setup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilingcasingsetup";
    let within = |key: &str, lo: f64, hi: f64, now: f64| match number(CMD, p, key)? {
        Some(v) if !(lo..=hi).contains(&v) => Err(bad(CMD, format!("`{key}` is {lo:.0} to {hi:.0} mm"))),
        v => Ok(v.unwrap_or(now)),
    };
    let d = &mut s.last_used.design;
    let (gap, drop) = (within("gap", 0.0, 1_000.0, d.casing_gap_mm)?, within("drop", 20.0, 2_000.0, d.casing_drop_mm)?);
    (d.casing_gap_mm, d.casing_drop_mm) = (gap, drop);
    Ok(json!({}))
}

fn run_hatch_setup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilinghatchsetup";
    let mm = number(CMD, p, "size")?.unwrap_or(s.last_used.design.hatch_mm);
    if !(200.0..=1_500.0).contains(&mm) {
        return Err(other("A ceiling hatch is 200 to 1500 mm wide."));
    }
    s.last_used.design.hatch_mm = mm;
    Ok(json!({}))
}

fn run_hatch(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ceilinghatch";
    if flag(CMD, p, "clear")? == Some(true) {
        let h = cleared(s, CMD, p, |b| b.hatches.clear())?;
        return Ok(json!({ "handle": h.hex(), "hatches": 0 }));
    }
    let at = super::point_param(p, "at").ok_or_else(|| bad(CMD, "`at` ([x, y]) is required"))?;
    let size_mm = number(CMD, p, "size")?.unwrap_or(600.0);
    let d = s.doc()?;
    let (h, mut c) = ceiling_at(d, at)?;
    let local = d.block_point(h, at).ok_or_else(|| other("Select a ceiling."))?;
    let Some(b) = &mut c.build else { return Err(other("Select a ceiling.")) };
    b.hatches.push(CeilingHatch { at: local, size_mm });
    let n = b.hatches.len();
    s.doc_mut()?.regenerate_ceiling(h, &c).map_err(doc_err)?;
    Ok(json!({ "handle": h.hex(), "hatches": n }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CasingAsk {
    Duct,
    Points,
    Drop,
}

/// CEILINGCASING: a duct is selected, or the casing is traced and its height given.
struct CasingM {
    pts: Vec<Vec2>,
    ask: CasingAsk,
    drop_mm: f64,
    gap_mm: f64,
}

impl CasingM {
    fn done(s: &mut Session, r: Result<Value>) -> Result<Step> {
        match r {
            Ok(v) => {
                s.echo(format!("Ceiling casing: {:.0} mm under the ceiling", v.get("drop").and_then(Value::as_f64).unwrap_or(0.0)));
                Ok(Step::Done)
            }
            Err(e) => {
                s.echo(e.to_string());
                Ok(Step::Continue)
            }
        }
    }
}

impl Interactive for CasingM {
    fn drawn(&self) -> &[Vec2] {
        &self.pts
    }
    fn name(&self) -> &'static str {
        "CEILINGCASING"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.ask, self.pts.len()) {
            (CasingAsk::Duct, _) => Prompt::new("Select the duct to box in", Accept::SELECT).kw(&["Points"]),
            (CasingAsk::Drop, _) => {
                Prompt::new("Enter how far it goes under the ceiling (mm)", Accept::NUMBER).default(format!("{:.0}", self.drop_mm))
            }
            (_, 0) => Prompt::new("Specify first corner of the casing", Accept::POINT),
            (_, n) => {
                let words: &[&str] = if n > 2 { &["Close", "Undo"] } else { &["Undo"] };
                Prompt::new("Specify next corner", Accept::POINT).kw(words).base_opt(self.pts.last().copied())
            }
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (self.ask, i) {
            (CasingAsk::Duct, Input::Pick(hs)) => {
                let Some(h) = hs.first() else { return Ok(Step::Continue) };
                let r = run_casing(s, &json!({ "duct": h.hex(), "gap": self.gap_mm }));
                return Self::done(s, r);
            }
            (CasingAsk::Duct, Input::Keyword(_)) => self.ask = CasingAsk::Points,
            (CasingAsk::Duct, Input::Enter) | (_, Input::Cancel) => return Ok(Step::Cancel),
            (CasingAsk::Points, Input::Point(p)) => {
                if self.pts.len() < 200 && !self.pts.last().is_some_and(|l| l.near(p, 1e-9)) {
                    self.pts.push(p);
                }
            }
            (CasingAsk::Points, Input::Keyword(k)) if k == "Undo" => {
                self.pts.pop();
            }
            (CasingAsk::Points, Input::Keyword(_) | Input::Enter) if self.pts.len() > 2 => self.ask = CasingAsk::Drop,
            (CasingAsk::Points, Input::Enter) => return Ok(Step::Cancel),
            (CasingAsk::Drop, i) => {
                let mm = match &i {
                    Input::Enter => Some(self.drop_mm),
                    Input::Text(t) | Input::Keyword(t) => parse_number(t),
                    _ => None,
                };
                let Some(mm) = mm else {
                    s.echo("Requires a height in millimetres.");
                    return Ok(Step::Continue);
                };
                let pts: Vec<[f64; 2]> = self.pts.iter().map(|p| [p.x, p.y]).collect();
                let r = run_casing(s, &json!({ "points": pts, "drop": mm }));
                if r.is_ok() {
                    s.last_used.design.casing_drop_mm = mm;
                }
                return Self::done(s, r);
            }
            _ => {}
        }
        Ok(Step::Continue)
    }
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<EntityKind> {
        if self.pts.is_empty() || self.ask != CasingAsk::Points {
            return Vec::new();
        }
        let ring: Vec<Vec2> = self.pts.iter().copied().chain([c, self.pts[0]]).collect();
        ring.windows(2).map(|w| EntityKind::Line(cadcraft_doc::Line { a: w[0].to3(0.0), b: w[1].to3(0.0) })).collect()
    }
}

/// CEILINGHATCH: clicks put hatches until Enter.
struct HatchM {
    size: bool,
    mm: f64,
}

impl Interactive for HatchM {
    fn name(&self) -> &'static str {
        "CEILINGHATCH"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        if self.size {
            return Prompt::new("Enter the size of the hatch (mm)", Accept::NUMBER).default(format!("{:.0}", self.mm));
        }
        Prompt::new("Click where the hatch goes", Accept::POINT).kw(&["Size"])
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Cancel => return Ok(Step::Cancel),
            Input::Enter if self.size => self.size = false,
            Input::Enter => return Ok(Step::Done),
            Input::Text(t) if self.size => match parse_number(&t).filter(|v| (200.0..=1_500.0).contains(v)) {
                Some(v) => {
                    (self.mm, self.size) = (v, false);
                    s.last_used.design.hatch_mm = v;
                }
                None => s.echo("A ceiling hatch is 200 to 1500 mm wide."),
            },
            Input::Keyword(_) => self.size = true,
            Input::Point(q) if !self.size => {
                if let Err(e) = run_hatch(s, &json!({ "at": [q.x, q.y], "size": self.mm })) {
                    s.echo(e.to_string());
                }
            }
            _ => {}
        }
        Ok(Step::Continue)
    }
}

/// The kinds of ceiling as they are typed.
pub(super) const KINDS: [(&str, CeilingKind); 5] = [
    ("Tiles", CeilingKind::Tiles),
    ("Furring", CeilingKind::Furring),
    ("Studs", CeilingKind::Studs),
    ("PAnelling", CeilingKind::Panelling),
    ("PLaster", CeilingKind::Plaster),
];

/// The build a ceiling drawn by hand starts with: that of the last one without what belonged to it.
pub(super) fn fresh(last: &CeilingBuild) -> CeilingBuild {
    CeilingBuild { above: cadcraft_doc::CeilingAbove::default(), drops: Vec::new(), hatches: Vec::new(), slope: None, ..last.clone() }
}

/// Whether `p` says what insulation it wants.
pub(super) fn says_insulation(p: &Value) -> bool {
    str_param(p, "insulation").is_some()
}
