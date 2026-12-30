//! STAND: puts the units laid on a roof (outdoor units, air handling units, tanks, pumps) on a stand, changes it or takes it away. It is a setting of the unit
//! (`cadcraft_doc::UnitStand`), so it follows it. The altitude of the unit is set from the roof drawn under it.

use cadcraft_doc::{Downhill, Handle, STAND_HEIGHT_MM, StandKind, UnitStand};
use serde_json::{Value, json};

use super::equipment::{clearable, number};
use super::{CommandSpec, bad, str_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "stand";
/// A unit already this high over the roof, mm, keeps its altitude when it is given a frame on feet.
const KEPT_MM: std::ops::RangeInclusive<f64> = 150.0..=1500.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Equipment Stands", run)
            .menu(&["Draw", "HVAC", "Equipment Stands"])
            .params(
                "{handles (outdoor units, air handling units, dehumidifiers, pumps, tanks, boilers), kind? (feet: rails on posts and feet, for a flat roof | pitched: arms on two bars that make up \
                 for the slope; default: the one the unit has, else feet), height? (mm from the roof to the underside of the unit, at the high side of a pitched roof, 100 to 5000: the altitude \
                 of the unit follows), spacing? (m, the greatest distance between two feet, 0.1 to 20; null: the starting value, to be confirmed), slope? (degrees) and downhill? \
                 (front|right|back|left, the side of the unit the roof falls towards), both read from the roof drawn under the unit unless given, remove? (true: the stand is taken away and \
                 the unit put down)} → {changed, feet, toConfirm (units whose spacing nobody gave), heaviestFoot (kg, the weight evenly shared; null when no weight is known), noRoof (pitched \
                 stands with no pitched roof drawn under them), skipped (objects that take none)}",
            )
            .interactive(|s| Ok(Box::new(StandM { ask: Ask::Select, picked: Vec::new(), last: s.last_used.stand }))),
    ]
}

/// What STAND remembers between uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StandLastUsed {
    pub kind: StandKind,
    /// `None`: the starting height of the kind.
    pub height_mm: Option<f64>,
}

/// What a call changes; what it leaves out stays as the unit has it.
#[derive(Clone, Copy, Debug, Default)]
struct Change {
    kind: Option<StandKind>,
    height_mm: Option<f64>,
    spacing_mm: Option<Option<f64>>,
    slope_deg: Option<f64>,
    downhill: Option<Downhill>,
    remove: bool,
}

fn failed(e: cadcraft_doc::DocError) -> EngineError {
    EngineError::Other(e.to_string())
}

fn check_height(mm: f64) -> Result<f64> {
    let (least, most) = STAND_HEIGHT_MM;
    let ok = mm.is_finite() && (least..=most).contains(&mm);
    ok.then_some(mm).ok_or_else(|| EngineError::Other(format!("The height of a stand is {least} to {most} mm.")))
}

fn apply(s: &mut Session, handles: &[Handle], c: Change) -> Result<Value> {
    c.height_mm.map(check_height).transpose()?;
    let d = s.doc()?;
    let decks = d.decks();
    let (mut next, mut skipped, mut no_roof) = (Vec::new(), 0, 0);
    for h in handles {
        let Some(had) = d.unit_stand(*h) else {
            skipped += 1;
            continue;
        };
        let place = d.stand_of(*h, &decks);
        if c.remove {
            if had.is_some() {
                next.push((*h, None, place.map(|p| p.low_mm - p.height_mm)));
            }
            continue;
        }
        let mut stand = had.unwrap_or_default();
        stand.kind = c.kind.unwrap_or(stand.kind);
        stand.spacing_mm = c.spacing_mm.unwrap_or(stand.spacing_mm);
        let new = had.is_none_or(|o| o.kind != stand.kind);
        let mut low = None;
        if new || c.height_mm.is_some() {
            // A unit already over the roof keeps its altitude: the ducts and the pipes on it are at theirs.
            let bare = UnitStand { kind: StandKind::Feet, ..stand };
            let over = d.stand_on_deck(*h, bare, 0.0, &decks).and_then(|r| r.1).zip(d.unit_low_mm(*h)).map(|(deck, low)| low - deck);
            let kept = over.filter(|o| had.is_none() && stand.kind == StandKind::Feet && KEPT_MM.contains(o));
            let height = c.height_mm.or(kept).unwrap_or(stand.kind.starting_height_mm());
            if let Some((fitted, at)) = d.stand_on_deck(*h, stand, height, &decks) {
                no_roof += usize::from(at.is_none());
                // With no roof to stand on, the unit goes up by as much as its stand.
                let before = place.as_ref().map_or(0.0, |p| p.height_mm);
                low = at.or_else(|| d.unit_low_mm(*h).map(|z| z - before + height));
                stand = fitted;
            }
        }
        stand.slope_deg = c.slope_deg.unwrap_or(stand.slope_deg);
        stand.downhill = c.downhill.unwrap_or(stand.downhill);
        stand.validate().map_err(failed)?;
        if had != Some(stand) || low.is_some_and(|z| d.unit_low_mm(*h).is_none_or(|now| (now - z).abs() > 1e-6)) {
            next.push((*h, Some(stand), low));
        }
    }
    if !next.is_empty() {
        let d = s.doc_mut()?;
        for (h, stand, low) in &next {
            d.set_unit_stand(*h, *stand, *low).map_err(failed)?;
        }
    }
    let d = s.doc()?;
    let places: Vec<_> = handles.iter().filter_map(|h| d.stand_of(*h, &decks)).collect();
    let to_confirm =
        handles.iter().filter_map(|h| d.unit_stand(*h).flatten()).filter(|s| s.kind == StandKind::Feet && s.spacing_mm.is_none()).count();
    Ok(json!({
        "changed": next.len(),
        "feet": places.iter().map(|p| p.feet.len()).sum::<usize>(),
        "toConfirm": to_confirm,
        "heaviestFoot": places.iter().filter_map(|p| p.load_kg).reduce(f64::max),
        "noRoof": no_roof,
        "skipped": skipped,
    }))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let handles = super::arch::handles_param(CMD, p)?;
    let kind = str_param(p, "kind").map(|t| StandKind::parse(t).ok_or_else(|| bad(CMD, "`kind` is feet or pitched"))).transpose()?;
    let downhill =
        str_param(p, "downhill").map(|t| Downhill::parse(t).ok_or_else(|| bad(CMD, "`downhill` is front, right, back or left"))).transpose()?;
    let remove = match p.get("remove") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(CMD, "`remove` is true or false"))?,
    };
    let change = Change {
        kind,
        height_mm: number(CMD, p, "height")?,
        spacing_mm: clearable(CMD, p, "spacing")?.map(|v| v.map(|m| m * 1000.0)),
        slope_deg: number(CMD, p, "slope")?,
        downhill,
        remove,
    };
    apply(s, &handles, change)
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Select,
    Kind,
    Height,
}

struct StandM {
    ask: Ask,
    picked: Vec<Handle>,
    last: StandLastUsed,
}

impl StandM {
    fn kind_name(&self) -> &'static str {
        match self.last.kind {
            StandKind::Feet => "Feet",
            StandKind::Pitched => "Pitched",
        }
    }

    fn height(&self) -> f64 {
        self.last.height_mm.unwrap_or(self.last.kind.starting_height_mm())
    }

    fn settings(&self, s: &mut Session) {
        s.echo(format!("Current settings: Kind = {}, Height = {:.0} mm", self.kind_name(), self.height()));
    }

    fn finish(&self, s: &mut Session, remove: bool) -> Result<Step> {
        s.last_used.stand = self.last;
        let change = if remove {
            Change { remove, ..Default::default() }
        } else {
            Change { kind: Some(self.last.kind), height_mm: Some(self.height()), ..Default::default() }
        };
        let r = apply(s, &self.picked, change)?;
        let n = |key: &str| r.get(key).and_then(Value::as_u64).unwrap_or(0);
        s.echo(format!("{} stand(s) changed.", n("changed")));
        if let Some(kg) = r.get("heaviestFoot").and_then(Value::as_f64) {
            s.echo(format!("Heaviest foot: {kg:.0} kg, the weight evenly shared."));
        }
        if n("noRoof") > 0 {
            s.echo("No pitched roof is drawn under the unit: type its slope in Properties.");
        }
        if n("skipped") > 0 {
            s.echo(format!("{} object(s) take no stand.", n("skipped")));
        }
        Ok(Step::Done)
    }
}

impl Interactive for StandM {
    fn name(&self) -> &'static str {
        "STAND"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.settings(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.ask {
            Ask::Select => Prompt::new("Select the units to put on a stand", Accept::SELECT).kw(&["Kind", "Height", "Delete"]),
            Ask::Kind => Prompt::new("Enter the kind of stand", super::curves::KW).kw(&["Feet", "Pitched"]).default(self.kind_name()),
            Ask::Height => Prompt::new("Enter the height of the stand (mm)", Accept::TEXT).default(format!("{:.0}", self.height())),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (std::mem::replace(&mut self.ask, Ask::Select), i) {
            (Ask::Kind, Input::Keyword(k) | Input::Text(k)) => {
                if let Some(kind) = StandKind::parse(&k).filter(|kind| *kind != self.last.kind) {
                    self.last = StandLastUsed { kind, height_mm: None };
                }
                self.settings(s);
            }
            (Ask::Height, Input::Text(t) | Input::Keyword(t)) => {
                match check_height(t.trim().replace(',', ".").parse::<f64>().unwrap_or(f64::NAN)) {
                    Ok(mm) => self.last.height_mm = Some(mm),
                    Err(e) => s.echo(e.to_string()),
                }
                self.settings(s);
            }
            (Ask::Select, Input::Keyword(k)) => match k.as_str() {
                "Kind" => self.ask = Ask::Kind,
                "Height" => self.ask = Ask::Height,
                "Delete" if !self.picked.is_empty() => return self.finish(s, true),
                "Delete" => s.echo("Select the units first."),
                _ => {}
            },
            (Ask::Select, Input::Pick(hs)) => {
                for h in hs {
                    if !self.picked.contains(&h) {
                        self.picked.push(h);
                    }
                }
            }
            (Ask::Select, Input::Enter) if !self.picked.is_empty() => return self.finish(s, false),
            (Ask::Select, Input::Enter | Input::Cancel) | (_, Input::Cancel) => return Ok(Step::Done),
            _ => {}
        }
        Ok(Step::Continue)
    }
}
