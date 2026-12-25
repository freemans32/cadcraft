//! What the relations of a file add to its products: their type, and the properties written beside them.

use std::collections::HashMap;

use cadcraft_doc::RawTag;

use super::arg;
use super::step::{Step, Val};

/// The sets of properties of one product that are looked into.
const MAX_SETS: usize = 64;
/// How deep materials are grouped: a usage, its set, its layers or profiles, their materials.
const MATERIAL_DEPTH: usize = 4;

#[derive(Default)]
pub struct Links {
    /// The type of each product.
    types: HashMap<u64, u64>,
    /// Its sets of properties.
    sets: HashMap<u64, Vec<u64>>,
    /// What it is made of.
    materials: HashMap<u64, u64>,
    /// The systems it is in.
    groups: HashMap<u64, Vec<u64>>,
    /// The points a network joins it by.
    ports: HashMap<u64, Vec<u64>>,
}

impl Links {
    pub fn of(step: &Step) -> Links {
        let mut out = Links::default();
        for (relation, typed) in [("IFCRELDEFINESBYTYPE", true), ("IFCRELDEFINESBYPROPERTIES", false)] {
            for r in step.all(relation) {
                let a = step.args(*r);
                let Some(to) = arg(&a, 5).id() else { continue };
                for id in arg(&a, 4).ids() {
                    if typed {
                        out.types.insert(id, to);
                    } else {
                        out.sets.entry(id).or_default().push(to);
                    }
                }
            }
        }
        for r in step.all("IFCRELASSIGNSTOGROUP") {
            let a = step.args(*r);
            if let Some(g) = arg(&a, 6).id() {
                arg(&a, 4).ids().into_iter().for_each(|id| out.groups.entry(id).or_default().push(g));
            }
        }
        // The ports of an object: nested in it (IFC4), or tied to it (IFC2x3).
        for r in step.all("IFCRELNESTS") {
            let a = step.args(*r);
            if let Some(of) = arg(&a, 4).id() {
                let ports = arg(&a, 5).ids().into_iter().filter(|p| step.kind(*p) == "IFCDISTRIBUTIONPORT");
                out.ports.entry(of).or_default().extend(ports);
            }
        }
        for r in step.all("IFCRELCONNECTSPORTTOELEMENT") {
            let a = step.args(*r);
            if let Some((port, of)) = arg(&a, 4).id().zip(arg(&a, 5).id()) {
                out.ports.entry(of).or_default().push(port);
            }
        }
        for r in step.all("IFCRELASSOCIATESMATERIAL") {
            let a = step.args(*r);
            if let Some(m) = arg(&a, 5).id() {
                out.materials.extend(arg(&a, 4).ids().into_iter().map(|id| (id, m)));
            }
        }
        out
    }

    pub fn ports(&self, id: u64) -> &[u64] {
        self.ports.get(&id).map_or(&[], Vec::as_slice)
    }

    /// What says the network of a product, lower case: the names and kinds of its systems, those written beside it, then its own.
    pub fn network_names(&self, step: &Step, id: u64) -> Vec<String> {
        let mut out = Vec::new();
        for g in self.groups.get(&id).into_iter().flatten().take(MAX_SETS) {
            let a = step.args(*g);
            out.extend(a.iter().skip(2).filter_map(|v| match v {
                Val::Enum(e) => Some(e.clone()),
                v => v.text().map(str::to_string),
            }));
        }
        out.extend(["System Classification", "System Type", "System Name"].iter().filter_map(|n| Some(self.property(step, id, n)?.text()?.to_string())));
        let a = step.args(id);
        out.extend([4, 2].iter().filter_map(|k| Some(arg(&a, *k).text()?.to_string())));
        out.iter().map(|n| n.to_lowercase()).collect()
    }

    pub fn type_of(&self, id: u64) -> Option<u64> {
        self.types.get(&id).copied()
    }

    /// Whether one of its materials, whatever they are grouped in, has one of `words` (lower case) in its name.
    pub fn made_of(&self, step: &Step, id: u64, words: &[&str]) -> bool {
        self.material_names(step, id).iter().any(|name| words.iter().any(|w| name.contains(w)))
    }

    /// The names of its materials, lower case, whatever they are grouped in.
    pub fn material_names(&self, step: &Step, id: u64) -> Vec<String> {
        let mut names = Vec::new();
        let mut look = self.materials(id);
        for _ in 0..MATERIAL_DEPTH {
            let mut next = Vec::new();
            for m in look.into_iter().take(MAX_SETS) {
                let a = step.args(m);
                if step.kind(m) == "IFCMATERIAL" {
                    names.extend(arg(&a, 0).text().map(str::to_lowercase));
                }
                next.extend(a.iter().flat_map(|v| v.id().into_iter().chain(v.ids())).filter(|x| step.kind(*x).starts_with("IFCMATERIAL")));
            }
            look = next;
        }
        names
    }

    /// What the product `id` is made of: said of itself, then of its type.
    pub fn materials(&self, id: u64) -> Vec<u64> {
        [Some(&id), self.types.get(&id)].into_iter().flatten().filter_map(|k| self.materials.get(k)).copied().collect()
    }

    /// The value of property `name` of the product `id`, else of its type.
    pub fn property(&self, step: &Step, id: u64, name: &str) -> Option<Val> {
        let of_type = self.types.get(&id).map(|t| arg(&step.args(*t), 5).ids()).unwrap_or_default();
        let sets = self.sets.get(&id).into_iter().flatten().copied().chain(of_type).take(MAX_SETS);
        sets.filter(|s| step.kind(*s) == "IFCPROPERTYSET").flat_map(|s| arg(&step.args(s), 4).ids()).find_map(|p| {
            let a = step.args(p);
            (step.kind(p) == "IFCPROPERTYSINGLEVALUE" && arg(&a, 0).text() == Some(name)).then(|| match arg(&a, 2) {
                Val::List(l) => l.first().cloned().unwrap_or(Val::None),
                v => v.clone(),
            })
        })
    }

    /// The data CADCraft wrote with one of its own objects. Like any data of a file, only what the object accepts is used.
    pub fn own_data(&self, step: &Step, id: u64) -> Vec<RawTag> {
        self.property(step, id, cadcraft_doc::IFC_DATA_PROPERTY).and_then(|v| serde_json::from_str(v.text()?).ok()).unwrap_or_default()
    }

    /// The operation of a door: its own (IFC4), else that of its type (IfcDoorType, IfcDoorStyle).
    pub fn door_operation(&self, step: &Step, id: u64) -> Option<String> {
        let known = |id: u64| {
            step.args(id).into_iter().skip(8).find_map(|v| match v {
                Val::Enum(o) if cadcraft_doc::door_of_ifc_operation(&o).is_some() => Some(o),
                _ => None,
            })
        };
        known(id).or_else(|| known(*self.types.get(&id)?))
    }
}
