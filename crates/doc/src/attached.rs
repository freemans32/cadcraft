//! What a drawing shows but does not hold: a building made of attached storeys has its walls, rooms and networks in their files.

use crate::{Drawing, Entity};

/// Whether `e` carries the data of one of the applications `apps`.
fn of_any(e: &Entity, apps: &[&str]) -> bool {
    e.common.xdata.iter().any(|t| t.code == 1001 && apps.iter().any(|a| t.value.starts_with(a)))
}

impl Drawing {
    /// Whether model space holds an object of one of the applications `apps`.
    pub fn holds_any(&self, apps: &[&str]) -> bool {
        self.model.iter().any(|e| of_any(e, apps))
    }

    /// Whether it holds none, while a drawing attached to it does.
    pub fn only_attached_holds(&self, apps: &[&str]) -> bool {
        let attached = || self.blocks.values().any(|b| b.xref_path.is_some() && b.entities.iter().any(|e| of_any(e, apps)));
        !self.holds_any(apps) && attached()
    }
}
