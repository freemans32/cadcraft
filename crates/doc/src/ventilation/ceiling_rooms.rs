//! Which false ceiling is over which room: the height of the one is the height under the ceiling of the other.

use cadcraft_geom::{Vec2, point_in_polygon};

use super::{CeilingParams, SpaceParams, ceiling_of, space_of};
use crate::{Drawing, EntityKind, Handle, taken_on};

impl Drawing {
    /// The false ceiling over a room of `level` (`None`: on none) whose outline, in drawing coordinates, is `outline`: the one over its middle.
    pub fn ceiling_over(&self, outline: &[Vec2], level: Option<&str>) -> Option<(Handle, CeilingParams)> {
        let middle = super::space::middle_of(outline)?;
        self.model.iter().filter(|e| taken_on(level, e)).find_map(|e| {
            let (EntityKind::Insert(i), Some(c)) = (&e.kind, ceiling_of(e)) else { return None };
            let world: Vec<Vec2> = c.outline.iter().map(|v| super::slab::block_to_world(i, *v)).collect();
            point_in_polygon(&world, middle).then_some((e.handle, c))
        })
    }

    /// The false ceiling over room `space`.
    pub fn ceiling_of_room(&self, space: Handle) -> Option<(Handle, CeilingParams)> {
        let level = self.level_name(space);
        self.ceiling_over(&self.space_outline_world(space)?, Some(level.as_str()).filter(|l| !l.is_empty()))
    }

    /// The rooms under false ceiling `ceiling`.
    pub fn rooms_under(&self, ceiling: Handle) -> Vec<(Handle, SpaceParams)> {
        let spaces = self.model.iter().filter_map(|e| Some((e.handle, space_of(e)?)));
        spaces.filter(|(h, _)| self.ceiling_of_room(*h).is_some_and(|c| c.0 == ceiling)).collect()
    }
}
