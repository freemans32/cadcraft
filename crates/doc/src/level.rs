//! Levels (storeys): a drawing keeps a list of levels (a name, the height of the floor, the height of the storey), and every object can stand on one.
//!
//! The level of an object is its name, kept in an extended-data block of its own (application [`LEVEL_APP`]) beside the object's other data: a
//! wall, a door, a slab, a column, a duct, a sofa... all carry it the same way, it survives their regeneration and their copy, and any file
//! version keeps it. An object with no level stands at height 0.

use serde::{Deserialize, Serialize};

use cadcraft_geom::Vec2;

use crate::{DocError, Drawing, Entity, Handle, RawTag, Result};

/// Application name of the extended data that holds the level of an object.
pub const LEVEL_APP: &str = "CADCRAFT_LEVEL";
/// Most levels a drawing keeps.
pub const MAX_LEVELS: usize = 200;
/// Longest name of a level.
pub const MAX_LEVEL_NAME: usize = 64;
/// Largest floor height, storey height (mm).
pub const MAX_LEVEL_MM: f64 = 1.0e6;

/// One level of the building.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    pub name: String,
    /// Height of the floor above the datum, mm (negative for a basement).
    pub elevation_mm: f64,
    /// Height of the storey, floor to floor, mm.
    pub height_mm: f64,
}

impl Level {
    pub fn new(name: &str, elevation_mm: f64, height_mm: f64) -> Level {
        Level { name: name.trim().to_string(), elevation_mm, height_mm }
    }

    pub fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(DocError::Invalid(m));
        if self.name.is_empty() || self.name.chars().count() > MAX_LEVEL_NAME || self.name.chars().any(char::is_control) {
            return bad(format!("A level needs a name of 1 to {MAX_LEVEL_NAME} characters."));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= MAX_LEVEL_MM) {
            return bad(format!("The floor of a level is within {MAX_LEVEL_MM} mm of the datum."));
        }
        if !(self.height_mm.is_finite() && self.height_mm > 0.0 && self.height_mm <= MAX_LEVEL_MM) {
            return bad(format!("The height of a storey is more than 0 and at most {MAX_LEVEL_MM} mm."));
        }
        Ok(())
    }
}

/// What the plan does with the levels other than the current one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OtherLevels {
    /// Drawn faded.
    #[default]
    Dim,
    /// Not drawn.
    Hide,
    /// Drawn as the current one.
    Show,
}

impl OtherLevels {
    pub fn parse(text: &str) -> Option<OtherLevels> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dim" | "grey" | "gray" => Some(OtherLevels::Dim),
            "hide" | "hidden" => Some(OtherLevels::Hide),
            "show" | "all" => Some(OtherLevels::Show),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            OtherLevels::Dim => "dim",
            OtherLevels::Hide => "hide",
            OtherLevels::Show => "show",
        }
    }
}

/// Which level the plan shows, and how it shows the others. Not saved in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelView {
    /// The current level's name; empty: no level is current, the plan shows everything.
    pub current: String,
    pub others: OtherLevels,
}

/// The level an object's extended data names (`None`: it stands on no level).
pub fn level_of(e: &Entity) -> Option<String> {
    level_in(&e.common.xdata)
}

/// Whether two objects' levels are the same: the same name, case ignored; no level is a level of its own (objects with none see each other).
pub fn same_level(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// What two objects of one storey have in common: a number made from their level's name, case ignored; 0 for those on no level. The ducts and
/// pipes of two storeys drawn one above the other never meet, unless a riser holds both.
pub fn storey_key(xdata: &[RawTag]) -> u64 {
    use std::hash::{Hash, Hasher};
    level_in(xdata).map_or(0, |name| {
        let mut h = std::hash::DefaultHasher::new();
        name.to_lowercase().hash(&mut h);
        h.finish().max(1)
    })
}

/// Whether two objects ([`storey_key`] of each) stand on two different storeys: one on no level is on none in particular, and is apart from nothing.
pub fn storeys_apart(a: u64, b: u64) -> bool {
    a != b && a != 0 && b != 0
}

/// Whether what is done on `level` takes `e`: it stands on it, or on none. With no level, everything is.
pub fn taken_on(level: Option<&str>, e: &Entity) -> bool {
    level.is_none_or(|l| level_of(e).is_none_or(|n| n.eq_ignore_ascii_case(l)))
}

/// The level named in extended data.
pub fn level_in(xdata: &[RawTag]) -> Option<String> {
    let start = xdata.iter().position(|t| t.code == 1001 && t.value.trim().eq_ignore_ascii_case(LEVEL_APP))?;
    let name = xdata[start + 1..].iter().take_while(|t| t.code != 1001).find(|t| t.code == 1000)?;
    Some(name.value.clone()).filter(|n| !n.is_empty())
}

/// `xdata` with the level set to `name` (an empty name takes the level away); the data of other applications is kept.
pub fn with_level(xdata: &[RawTag], name: &str) -> Vec<RawTag> {
    let mut out = Vec::with_capacity(xdata.len() + 2);
    let mut mine = false;
    for t in xdata {
        if t.code == 1001 {
            mine = t.value.trim().eq_ignore_ascii_case(LEVEL_APP);
        }
        if !mine {
            out.push(t.clone());
        }
    }
    if !name.is_empty() {
        out.push(RawTag { code: 1001, value: LEVEL_APP.into() });
        out.push(RawTag { code: 1000, value: name.into() });
    }
    out
}

impl Drawing {
    /// The levels, in the order they were given.
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The level called `name` (case ignored).
    pub fn level(&self, name: &str) -> Option<&Level> {
        let name = name.trim();
        self.levels.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// The height of the floor an object stands on, mm: its level's, 0 when it has none (or its level is no longer in the list).
    pub fn level_elevation_mm(&self, e: &Entity) -> f64 {
        level_of(e).and_then(|n| self.level(&n).map(|l| l.elevation_mm)).unwrap_or(0.0)
    }

    /// The drawing with only what `keep` takes in model space, to count it alone.
    pub fn only(&self, keep: impl Fn(&Entity) -> bool) -> Drawing {
        let mut d = self.clone();
        let out: Vec<Handle> = self.model.iter().filter(|e| !keep(e)).map(|e| e.handle).collect();
        for h in out {
            d.remove_entity(h);
        }
        d
    }

    /// The name of the level of `h`; empty when it is on none.
    pub fn level_name(&self, h: Handle) -> String {
        self.entity(h).and_then(|e| level_of(e)).unwrap_or_default()
    }

    /// The level the plan shows (`None`: all of them).
    pub fn current_level(&self) -> Option<&Level> {
        self.level(&self.level_view.current)
    }

    /// Adds a level.
    pub fn add_level(&mut self, l: Level) -> Result<()> {
        l.validate()?;
        if self.level(&l.name).is_some() {
            return Err(DocError::Invalid(format!("There is already a level called {}.", l.name)));
        }
        if self.levels.len() >= MAX_LEVELS {
            return Err(DocError::Invalid(format!("A drawing has at most {MAX_LEVELS} levels.")));
        }
        self.levels.push(l);
        Ok(())
    }

    /// Changes the level called `name`: its new name, floor and storey height. Objects on it follow when it is renamed.
    pub fn edit_level(&mut self, name: &str, new: Level) -> Result<()> {
        new.validate()?;
        let at = self.levels.iter().position(|l| l.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| DocError::Invalid(format!("No level called {name}.")))?;
        if self.levels.iter().enumerate().any(|(i, l)| i != at && l.name.eq_ignore_ascii_case(&new.name)) {
            return Err(DocError::Invalid(format!("There is already a level called {}.", new.name)));
        }
        let old = std::mem::replace(&mut self.levels[at], new.clone());
        if old.name != new.name {
            for h in self.on_level(&old.name) {
                self.modify_entity(h, |e| e.common.xdata = with_level(&e.common.xdata, &new.name))?;
            }
            if self.level_view.current.eq_ignore_ascii_case(&old.name) {
                self.level_view.current = new.name;
            }
        }
        Ok(())
    }

    /// Every object, in model space and the layouts, that stands on the level called `name`.
    pub fn on_level(&self, name: &str) -> Vec<Handle> {
        let spaces = std::iter::once(&self.model).chain(self.layouts.iter().map(|l| &l.entities));
        spaces.flat_map(|s| s.iter()).filter(|e| level_of(e).is_some_and(|n| n.eq_ignore_ascii_case(name.trim()))).map(|e| e.handle).collect()
    }

    /// Removes the level called `name`. With objects on it, `force` is needed: they then stand on no level.
    pub fn delete_level(&mut self, name: &str, force: bool) -> Result<usize> {
        let at = self.levels.iter().position(|l| l.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| DocError::Invalid(format!("No level called {name}.")))?;
        let on = self.on_level(name);
        if !on.is_empty() && !force {
            return Err(DocError::Invalid(format!("{} objects stand on the level {name}: move them to another level, or delete it with force.", on.len())));
        }
        for h in &on {
            self.modify_entity(*h, |e| e.common.xdata = with_level(&e.common.xdata, ""))?;
        }
        let gone = self.levels.remove(at);
        if self.level_view.current.eq_ignore_ascii_case(&gone.name) {
            self.level_view.current.clear();
        }
        Ok(on.len())
    }

    /// Puts objects on the level called `name` (empty: on none).
    pub fn set_level(&mut self, handles: &[Handle], name: &str) -> Result<()> {
        let name = if name.trim().is_empty() {
            String::new()
        } else {
            self.level(name).ok_or_else(|| DocError::Invalid(format!("No level called {name}.")))?.name.clone()
        };
        for h in handles {
            self.modify_entity(*h, |e| e.common.xdata = with_level(&e.common.xdata, &name))?;
        }
        Ok(())
    }

    /// Whether the plan leaves an object out: another level than the current one, the others being hidden.
    pub fn hidden_by_level(&self, e: &Entity) -> bool {
        self.level_view.others == OtherLevels::Hide && self.off_current_level(e)
    }

    /// Whether the plan draws an object faded: another level than the current one, the others being dimmed.
    pub fn dimmed_by_level(&self, e: &Entity) -> bool {
        self.level_view.others == OtherLevels::Dim && self.off_current_level(e)
    }

    /// Whether an object stands on another level than the current one, however the plan shows the others.
    pub fn off_current_level(&self, e: &Entity) -> bool {
        let current = &self.level_view.current;
        !current.is_empty() && level_of(e).is_some_and(|n| !n.eq_ignore_ascii_case(current))
    }

    /// The level of the ducts, pipes and equipment at `points`, when they are all on one: what is joined to them stands on it too.
    pub fn network_level_at(&self, points: &[Vec2]) -> Option<String> {
        if self.levels.is_empty() {
            return None;
        }
        let on_run = |p: &Vec2, a: Vec2, b: Vec2, reach: f64| {
            let along = b - a;
            let t = ((*p - a).dot(along) / along.dot(along).max(1e-18)).clamp(0.0, 1.0);
            (a + along * t).dist(*p) <= reach
        };
        let touched = |e: &Entity| {
            if let Some((p, a, b)) = self.duct_ends(e.handle) {
                return points.iter().any(|q| on_run(q, a, b, p.units.to_units(p.plan_width_mm() / 2.0 + 5.0)));
            }
            if let Some((p, a, b)) = self.pipe_ends(e.handle) {
                return points.iter().any(|q| on_run(q, a, b, p.units.to_units(p.plan_width_mm() / 2.0 + 5.0)));
            }
            let equipment = crate::ahu_of(e).is_some() || crate::equipment_of(e).is_some() || crate::ducted_terminal_of(e).is_some();
            equipment && {
                let bounds = crate::entity_bounds(self, e, 0);
                points.iter().any(|q| bounds.contains(*q))
            }
        };
        let mut found: Option<String> = None;
        for e in self.model.iter().filter(|e| touched(e)) {
            let level = level_of(e)?;
            if found.as_ref().is_some_and(|f| !f.eq_ignore_ascii_case(&level)) {
                return None;
            }
            found = Some(level);
        }
        found
    }

    /// The storeys the objects of `space` stand on ([`storey_key`]), each once, in the order they come.
    pub(crate) fn storey_keys(&self, space: &crate::Space) -> Vec<u64> {
        let mut out: Vec<u64> = Vec::new();
        for e in self.space(space).into_iter().flat_map(|s| s.iter()) {
            let k = storey_key(&e.common.xdata);
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    }

    /// The extended data a new object takes: the current level's.
    pub fn new_object_xdata(&self) -> Vec<RawTag> {
        match self.current_level() {
            Some(l) => with_level(&[], &l.name),
            None => Vec::new(),
        }
    }
}
