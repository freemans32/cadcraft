//! What a command that takes the whole drawing takes: when a level is current, its objects and those on no level; else, or with `allLevels`, all of them.

use cadcraft_doc::{Drawing, Entity, Handle, taken_on};
use serde_json::{Value, json};

use super::bad;
use crate::{Result, Session};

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
        if s.doc().is_ok_and(|d| !d.levels.is_empty()) {
            r["level"] = json!(self.level());
            s.echo(match self.level() {
                Some(l) => format!("Level {l}: {objects} object(s)."),
                None => format!("All the levels: {objects} object(s)."),
            });
        }
        r
    }
}
