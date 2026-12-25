//! The phase of an object of a renovation plan, read from its layer: `-EXIST` (kept as it is), `-DEMOL` (to demolish), else new. The
//! takeoffs can be made for one phase: the new work is what is bought, the demolition what is taken out.

use crate::Drawing;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Every object, whatever its phase.
    #[default]
    All,
    New,
    Existing,
    Demolish,
}

impl Phase {
    pub fn parse(text: &str) -> Option<Phase> {
        match text.trim().to_ascii_lowercase().as_str() {
            "all" | "" => Some(Phase::All),
            "new" | "neuf" => Some(Phase::New),
            "existing" | "existant" => Some(Phase::Existing),
            "demolish" | "demolition" | "démolition" => Some(Phase::Demolish),
            _ => None,
        }
    }

    /// The name commands take.
    pub fn name(self) -> &'static str {
        match self {
            Phase::All => "all",
            Phase::New => "new",
            Phase::Existing => "existing",
            Phase::Demolish => "demolish",
        }
    }

    /// The phase a layer is in: new when its name has no phase suffix.
    pub fn of_layer(layer: &str) -> Phase {
        let up = layer.to_ascii_uppercase();
        if up.ends_with("-EXIST") {
            Phase::Existing
        } else if up.ends_with("-DEMOL") {
            Phase::Demolish
        } else {
            Phase::New
        }
    }
}

impl Drawing {
    /// A copy of the drawing with only the objects of model space that are in `phase`. `All` is the drawing as it is.
    pub fn in_phase(&self, phase: Phase) -> Drawing {
        let mut d = self.clone();
        if phase == Phase::All {
            return d;
        }
        let out: Vec<crate::Handle> = self.model.iter().filter(|e| Phase::of_layer(&e.common.layer) != phase).map(|e| e.handle).collect();
        for h in out {
            d.remove_entity(h);
        }
        d
    }
}
