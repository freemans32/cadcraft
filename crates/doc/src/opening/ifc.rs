//! The way a door opens, as IFC files say it (ISO 16739, IfcDoorTypeOperationEnum): a leaf opens toward the y axis of the door's own placement, and
//! its hinges are on the left or on the right for who looks that way.

use super::{OpeningKind, OpeningParams, OpeningStyle};

/// Each operation without its side, and what it is in a drawing. The first of a kind and style is the one written.
const OPERATIONS: [(&str, OpeningKind, OpeningStyle); 13] = [
    ("SINGLE_SWING", OpeningKind::Door, OpeningStyle::Standard),
    ("DOUBLE_SWING", OpeningKind::Door, OpeningStyle::Standard),
    ("SWING_FIXED", OpeningKind::Door, OpeningStyle::Standard),
    ("SLIDING_TO", OpeningKind::Door, OpeningStyle::Sliding),
    ("SLIDING_TO", OpeningKind::Door, OpeningStyle::Pocket),
    ("FOLDING_TO", OpeningKind::Door, OpeningStyle::Folding),
    ("ROLLINGUP", OpeningKind::Door, OpeningStyle::Roller),
    ("ROLLINGUP", OpeningKind::Door, OpeningStyle::Tilting),
    ("REVOLVING", OpeningKind::Door, OpeningStyle::Revolving),
    ("DOUBLE_DOOR_SLIDING", OpeningKind::DoubleDoor, OpeningStyle::Sliding),
    ("DOUBLE_DOOR_SLIDING", OpeningKind::Door, OpeningStyle::CentreParting),
    ("DOUBLE_DOOR_FOLDING", OpeningKind::DoubleDoor, OpeningStyle::Folding),
    ("DOUBLE_DOOR_SINGLE_SWING", OpeningKind::DoubleDoor, OpeningStyle::Standard),
];

impl OpeningParams {
    /// Whether the hinges are on the left for who looks the way the leaf opens.
    pub fn hinged_left(&self) -> bool {
        self.flip_side == self.flip_hand
    }

    /// The operation of the door; `NOTDEFINED` when IFC has none for it.
    pub fn ifc_operation(&self) -> String {
        match OPERATIONS.iter().find(|(_, k, s)| (*k, *s) == (self.kind, self.style)) {
            Some((name @ ("SINGLE_SWING" | "SLIDING_TO" | "FOLDING_TO"), ..)) => {
                format!("{name}_{}", if self.hinged_left() { "LEFT" } else { "RIGHT" })
            }
            Some((name, ..)) => (*name).to_string(),
            None => "NOTDEFINED".to_string(),
        }
    }
}

/// What an operation says of a door: its kind, its style, and whether its hinges are on the left when it has a side.
pub fn door_of_ifc_operation(name: &str) -> Option<(OpeningKind, OpeningStyle, Option<bool>)> {
    let (stem, left) = match name.strip_suffix("_LEFT") {
        Some(stem) => (stem, Some(true)),
        None => name.strip_suffix("_RIGHT").map_or((name, None), |stem| (stem, Some(false))),
    };
    if let Some((_, kind, style)) = OPERATIONS.iter().find(|o| o.0 == stem) {
        return Some((*kind, *style, left));
    }
    // The leaves of the others (opposite ways, both ways) are drawn as those of a plain double door.
    name.starts_with("DOUBLE_DOOR").then_some((OpeningKind::DoubleDoor, OpeningStyle::Standard, None))
}
