//! The networks: ducts, pipes, terminals and equipment, at the altitude the file gives them.

use std::collections::HashMap;

use cadcraft_doc::{Handle, IFC_SCALE_PROPERTY};
use cadcraft_geom::Vec2;

use super::shape::Frame;
use super::{Reader, arg, is_building};

impl Reader<'_> {
    pub(super) fn read_networks(&mut self) {
        // In the order of the file, whatever their class: an object CADCraft wrote says itself what it is.
        let mut all: Vec<u64> = self.step().kinds().filter(|(k, _)| !is_building(k)).flat_map(|(_, ids)| ids).copied().collect();
        all.retain(|id| self.is_product(*id));
        all.sort_unstable();
        all.truncate(super::MAX_OBJECTS);
        let mut now: HashMap<u64, Handle> = HashMap::new();
        for id in all {
            let Some(h) = self.own_object(id) else { continue };
            self.read_others.insert(id);
            let was = self.links.property(self.step(), id, "Handle");
            if let Some(was) = was.and_then(|v| u64::from_str_radix(v.text()?, 16).ok()) {
                now.insert(was, h);
            }
        }
        self.d.renumber_covers(|h| now.get(&h).copied());
    }

    /// The object CADCraft wrote, where the file places it now.
    fn own_object(&mut self, id: u64) -> Option<Handle> {
        let tags = self.links.own_data(self.step(), id);
        if tags.is_empty() {
            return None;
        }
        let frame: Frame = self.shapes.placed(arg(&self.step().args(id), 5));
        let origin = frame.point([0.0; 3]);
        let common = self.common("0", self.on.get(&id).copied());
        let h = self.d.add_placed(common, &tags, Vec2::new(origin[0], origin[1]) * self.mm, frame.x().angle())?;
        let scale = self.links.property(self.step(), id, IFC_SCALE_PROPERTY);
        let sides: Vec<f64> = scale.as_ref().and_then(|v| v.text()).unwrap_or("").split(' ').filter_map(|v| v.parse().ok()).collect();
        if let [x, y] = sides.as_slice()
            && [x, y].iter().all(|v| (1e-3..=1e3).contains(&v.abs()))
        {
            let mirrored = self.d.modify_entity(h, |e| {
                if let cadcraft_doc::EntityKind::Insert(i) = &mut e.kind {
                    (i.scale.x, i.scale.y) = (*x, *y);
                }
            });
            mirrored.ok()?;
        }
        Some(h)
    }
}
