//! What the name of a room says of its use, and the word that says a use.

use cadcraft_hvac::RoomUse;

/// Whether `name` (lower case) says one of `words`: a word of four letters or less starts a word of the name (« CTA », « VMC », a model
/// code such as « fxdq20 »: not the « cta » of « rectangulaire »), a longer one is anywhere in it, and one written `=case` is a whole word of it
/// (not « casement »).
pub fn says(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| {
        if let Some(whole) = w.strip_prefix('=') {
            name.split(|c: char| !c.is_alphanumeric()).any(|t| t == whole)
        } else if w.chars().count() <= 4 && w.chars().all(char::is_alphanumeric) {
            name.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w))
        } else {
            name.contains(w)
        }
    })
}

/// The use a room's name says, whether it is heated, and the area per occupant supposed for it (m²; `None`: nobody is counted).
pub fn room_of_name(name: &str) -> Option<(RoomUse, bool, Option<f64>)> {
    // « S.D.B. », « Séj. »: the dots of an abbreviation do not count.
    let n = name.to_lowercase().replace('.', "");
    let n = n.as_str();
    // A dwelling's rooms first: "salle de bain" is not a meeting "salle", nor "cuisine" a workplace.
    let found = if says(n, &["cuisine", "cuis", "kitchen"]) {
        (RoomUse::Kitchen, true, None)
    } else if says(n, &["sdb", "sde", "salle de bain", "salle d'eau", "salle d’eau", "bathroom", "=bath"]) {
        (RoomUse::Bathroom, true, None)
    } else if says(n, &["buanderie", "lingerie", "laverie", "laundry"]) {
        (RoomUse::OtherWetRoom, true, None)
    } else if says(
        n,
        &[
            "chambre",
            "séjour",
            "sejour",
            "séj",
            "salon",
            "living",
            "salle à manger",
            "salle a manger",
            "sam",
            "bedroom",
            "studio",
            "suite",
            "mezzanine",
            "véranda",
            "veranda",
            "pièce de vie",
            "piece de vie",
            "salle de jeux",
            "bibliothèque",
            "bibliotheque",
        ],
    ) || n
        .split(|c: char| !c.is_alphanumeric())
        .any(|t| t.strip_prefix("chb").or_else(|| t.strip_prefix("ch")).is_some_and(|r| r.chars().all(|c| c.is_ascii_digit())))
    {
        (RoomUse::MainRoom, true, None)
    } else if says(n, &["wc", "toilet", "restroom", "sanitaire", "lavabo"]) {
        (RoomUse::Toilet, true, None)
    } else if says(n, &["douche", "vestiaire", "shower"]) {
        (RoomUse::Shower, true, None)
    } else if says(
        n,
        &[
            "reunion",
            "réunion",
            "conference",
            "conférence",
            "meeting",
            "refectoire",
            "réfectoire",
            "restaurant",
            "cafeteria",
            "cafétéria",
            "pause",
            "detente",
            "détente",
            "boutique",
            "vente",
        ],
    ) {
        (RoomUse::DiningSalesMeeting, true, Some(2.0))
    } else if says(n, &["atelier", "workshop", "labo"]) {
        (RoomUse::LightWorkshop, true, Some(10.0))
    } else if says(
        n,
        &[
            "garage",
            "parking",
            "chaufferie",
            "local technique",
            "ltech",
            "tgbt",
            "gaine",
            "local ordures",
            "local poubelle",
            "vide sanitaire",
            "balcon",
            "terrasse",
            "loggia",
            "cave",
            "grenier",
            "combles",
            "=cour",
            "jardin",
            "=roof",
        ],
    ) {
        (RoomUse::Office, false, None)
    } else if says(
        n,
        &[
            "circulation",
            "couloir",
            "degagement",
            "dégagement",
            "dgt",
            "hall",
            "sas",
            "escalier",
            "palier",
            "entree",
            "entrée",
            "accueil",
            "attente",
            "stockage",
            "archive",
            "rangement",
            "reserve",
            "réserve",
            "local",
            "menage",
            "ménage",
            "cellier",
            "placard",
            "dressing",
            "vestibule",
            "rangt",
            "corridor",
            "entry",
            "utility",
            "lobby",
            "foyer",
            "stair",
            "storage",
            "waiting",
            "reception",
            "=closet",
        ],
    ) {
        (RoomUse::Office, true, None)
    } else if says(
        n,
        &["bureau", "office", "open space", "openspace", "direction", "secretariat", "secrétariat", "salle", "classe", "infirmerie", "sport", "dojo"],
    ) {
        (RoomUse::Office, true, Some(10.0))
    } else {
        return None;
    };
    // « Local non chauffé », « garage (non chauffé) »: whatever the use, its name says it is not heated.
    let unheated = says(n, &["non chauff", "non-chauff", "unheated"]);
    Some((found.0, found.1 && !unheated, found.2))
}

/// A word that says `room`, as [`room_of_name`] reads it.
pub fn name_of_room(room: RoomUse) -> &'static str {
    match room {
        RoomUse::Office => "office",
        RoomUse::DiningSalesMeeting => "meeting",
        RoomUse::LightWorkshop | RoomUse::OtherWorkshop => "workshop",
        RoomUse::Toilet | RoomUse::Wc | RoomUse::GroupedSanitary { .. } | RoomUse::GroupedWashbasins { .. } => "toilet",
        RoomUse::Shower | RoomUse::ShowerWithToilet => "shower",
        RoomUse::Kitchen => "kitchen",
        RoomUse::Bathroom => "bathroom",
        RoomUse::OtherWetRoom => "laundry",
        RoomUse::MainRoom => "living",
    }
}
