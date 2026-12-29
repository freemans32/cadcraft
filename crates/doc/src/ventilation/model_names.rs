//! The names of the library's equipment models in French. A model is known by its English name (in the drawings, for the commands); what is read is translated:
//! the family it starts with, then the few words after it.

/// The families, the longer names before the ones they start with.
pub const MODEL_FAMILIES: [(&str, &str); 39] = [
    ("Heat-pump chiller", "Groupe d'eau glacée réversible"),
    ("Chiller", "Groupe d'eau glacée"),
    ("Multi-split outdoor", "Groupe multi-split"),
    ("Split outdoor compact", "Groupe split compact"),
    ("Split outdoor", "Groupe split"),
    ("High-pressure ducted", "Gainable haute pression"),
    ("Slim ducted", "Gainable extra-plat"),
    ("Ducted", "Gainable"),
    ("Wall unit", "Mural"),
    ("Ceiling unit", "Plafonnier"),
    ("Floor unit", "Console"),
    ("Fan coil cassette", "Ventilo cassette"),
    ("Fan coil ducted", "Ventilo gainable"),
    ("Fan coil floor", "Ventilo console"),
    ("Fan coil ceiling", "Ventilo plafonnier"),
    ("Hydraulic module wall", "Module hydraulique mural"),
    ("Hydraulic module floor", "Module hydraulique au sol"),
    ("In-row cooler", "Climatiseur entre baies"),
    ("Server room cooler", "Armoire de climatisation"),
    ("Pool dehumidifier unit", "Centrale de déshumidification"),
    ("Pool dehumidifier", "Déshumidificateur de piscine"),
    ("Wall rack", "Baie murale"),
    ("Floor rack", "Baie au sol"),
    ("Panel radiator", "Radiateur panneau"),
    ("Towel rail", "Sèche-serviettes"),
    ("Column radiator", "Radiateur à colonnes"),
    ("Radiant panel", "Panneau rayonnant"),
    ("Electric convector", "Convecteur électrique"),
    ("Electric towel rail", "Sèche-serviettes électrique"),
    ("Unit heater", "Aérotherme"),
    ("Air curtain", "Rideau d'air chaud"),
    ("Manifold", "Collecteur"),
    ("Cold room condensing unit", "Groupe froid positif"),
    ("Freezer condensing unit", "Groupe froid négatif"),
    ("Cold room unit cooler", "Évaporateur positif"),
    ("Freezer unit cooler", "Évaporateur négatif"),
    ("Cassette", "Cassette"),
    ("VRV", "VRV"),
    ("Air/water heat pump", "Pompe à chaleur air/eau"),
];

/// The words that come after the family.
pub const MODEL_WORDS: [(&str, &str); 11] = [
    ("compact", "compact"),
    ("narrow", "à 2 ventilateurs"),
    ("pipes", "tubes"),
    ("electric", "électrique"),
    ("water", "à eau"),
    ("loops", "départs"),
    ("tank", "ballon"),
    ("monobloc", "monobloc"),
    ("split", "bi-bloc"),
    ("(wall)", "(mural)"),
    ("(ducted)", "(gainable)"),
];

/// `name` with its family and its words said by `say`; `None` when it is of no family.
pub fn model_name_with(name: &str, say: impl Fn(&str) -> String) -> Option<String> {
    let (family, rest) = MODEL_FAMILIES.iter().find_map(|(f, _)| {
        let rest = name.strip_prefix(f)?;
        (rest.is_empty() || rest.starts_with(' ')).then_some((*f, rest))
    })?;
    let word = |w: &str| if MODEL_WORDS.iter().any(|(e, _)| *e == w) { say(w) } else { w.to_string() };
    Some(format!("{}{}", say(family), rest.split(' ').map(word).collect::<Vec<_>>().join(" ")))
}

pub(super) fn french(key: &str) -> Option<String> {
    let fr = |k: &str| MODEL_FAMILIES.iter().chain(&MODEL_WORDS).find(|(e, _)| *e == k).map_or(k, |(_, f)| *f).to_string();
    model_name_with(key, fr)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_model_of_the_library_has_a_french_name() {
        for m in crate::standard_equipment_models() {
            assert!(super::french(&m.name).is_some(), "{}", m.name);
        }
        assert_eq!(super::french("Fan coil ducted 4 pipes 5 kW").as_deref(), Some("Ventilo gainable 4 tubes 5 kW"));
        assert_eq!(super::french("My unit"), None);
    }
}
