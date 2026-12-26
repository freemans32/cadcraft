//! What a command that takes the whole drawing takes: when a level is current, its objects and those on no level; else, or with `allLevels`, all of them.

use std::borrow::Cow;

use cadcraft_doc::{CircuitOptions, ControlTakeoff, Drawing, ElecTakeoff, Entity, Handle, LevelTotals, Takeoff, level_of, taken_on};
use serde_json::{Value, json};

use super::{bad, str_param};
use crate::{EngineError, Result, Session};

fn doc_err(e: cadcraft_doc::DocError) -> EngineError {
    EngineError::Other(e.to_string())
}

/// The level a command keeps to; none: the whole drawing.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scope(Option<String>);

impl Scope {
    pub fn of(cmd: &str, s: &Session, p: &Value) -> Result<Self> {
        let all = match p.get("allLevels") {
            None | Some(Value::Null) => false,
            Some(v) => v.as_bool().ok_or_else(|| bad(cmd, "`allLevels` is true or false"))?,
        };
        Ok(if all { Self(None) } else { Self(s.doc()?.current_level().map(|l| l.name.clone())) })
    }

    /// The same for a count: its `level` may name the level of the drawing to count.
    pub fn counted(cmd: &str, s: &Session, p: &Value) -> Result<Self> {
        let named = Self::named(s.doc()?, str_param(p, "level").unwrap_or(""));
        if named.0.is_some() { Ok(named) } else { Self::of(cmd, s, p) }
    }

    fn named(d: &Drawing, name: &str) -> Self {
        Self(d.levels.iter().find(|l| l.name.eq_ignore_ascii_case(name.trim())).map(|l| l.name.clone()))
    }

    /// What it takes, as a drawing of its own: what is on another level is not in it.
    pub fn drawing<'a>(&self, d: &'a Drawing) -> Cow<'a, Drawing> {
        if self.0.is_none() { Cow::Borrowed(d) } else { Cow::Owned(d.only(|e| self.takes(e))) }
    }

    pub fn level(&self) -> Option<&str> {
        self.0.as_deref()
    }

    pub fn takes(&self, e: &Entity) -> bool {
        taken_on(self.level(), e)
    }

    pub fn has(&self, d: &Drawing, h: Handle) -> bool {
        d.entity(h).is_some_and(|e| self.takes(e))
    }

    /// Writes in the answer `r` the level it is about, and says it with how many objects it is, when the drawing has levels.
    pub fn told(&self, s: &mut Session, objects: usize, mut r: Value) -> Value {
        if self.say(s, objects) {
            r["level"] = json!(self.level());
        }
        r
    }

    /// Says what it is about, when the drawing has levels.
    pub fn say(&self, s: &mut Session, objects: usize) -> bool {
        let levels = s.doc().is_ok_and(|d| !d.levels.is_empty());
        if levels {
            s.echo(match self.level() {
                Some(l) => format!("Level {l}: {objects} object(s)."),
                None => format!("All the levels: {objects} object(s)."),
            });
        }
        levels
    }
}

/// What the takeoffs count, for their commands and for the Quantities window: the level `named` when the drawing has it, else the current one, else, or with
/// `all`, the whole building. The result has the name typed, or the level's.
impl Session {
    fn scope_of(&self, all: bool, named: &str) -> Result<(Scope, String)> {
        let mut scope = Scope::named(self.doc()?, named);
        if scope.0.is_none() && !all {
            scope = Scope(self.doc()?.current_level().map(|l| l.name.clone()));
        }
        let name = if named.trim().is_empty() { scope.level().unwrap_or("") } else { named }.to_string();
        Ok((scope, name))
    }

    /// The drawing of what is counted.
    pub fn counted(&self, all: bool) -> Result<Cow<'_, Drawing>> {
        Ok(self.scope_of(all, "")?.0.drawing(self.doc()?))
    }

    /// The ducts, pipes and equipment; the whole building has the totals of each of its levels.
    pub fn hvac_takeoff(&self, all: bool, named: &str) -> Result<Takeoff> {
        let (scope, name) = self.scope_of(all, named)?;
        let d = self.doc()?;
        let mut t = scope.drawing(d).takeoff(&name).map_err(doc_err)?;
        if scope.level().is_none() {
            for l in &d.levels {
                let on = d.only(|e| level_of(e).is_some_and(|n| n.eq_ignore_ascii_case(&l.name)));
                t.levels.push(LevelTotals { level: l.name.clone(), totals: on.takeoff(&l.name).map_err(doc_err)?.totals });
            }
        }
        Ok(t)
    }

    /// The cables and devices; a circuit is worked out whole, with what it feeds on the other levels.
    pub fn elec_takeoff(&self, all: bool, named: &str, opts: &CircuitOptions) -> Result<ElecTakeoff> {
        let (scope, name) = self.scope_of(all, named)?;
        let d = self.doc()?;
        let mut t = scope.drawing(d).elec_takeoff(&name, opts).map_err(doc_err)?;
        if scope.level().is_some() {
            let mut whole = d.circuit_reports(opts);
            whole.retain(|c| t.circuits.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name)));
            t.circuits = whole;
        }
        Ok(t)
    }

    /// The controls; what is drawn on another level is not said to be missing.
    pub fn control_takeoff(&self, all: bool, named: &str) -> Result<ControlTakeoff> {
        let (scope, name) = self.scope_of(all, named)?;
        let d = self.doc()?;
        let mut t = scope.drawing(d).control_takeoff(&name);
        if scope.level().is_some() {
            let whole = d.control_takeoff(&name);
            t.warnings.retain(|w| whole.warnings.contains(w));
            for c in &mut t.controllers {
                if let Some(w) = whole.controllers.iter().find(|w| w.name == c.name) {
                    *c = w.clone();
                }
            }
        }
        Ok(t)
    }
}
