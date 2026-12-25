//! What the names of layers and blocks and the texts of a plan say: the air, the kind of object, the size, the altitude, the flow.

use super::lines::cross;
use super::lines::dir;
use super::lines::distance;
use super::{Block, Make, Seg};
use cadcraft_geom::Vec2;

/// Whether a layer's name says it holds ducts: an air (« Soufflage », « Reprise »…) or ducts, and nothing of pipes or wiring.
pub(super) fn duct_layer(name: &str) -> bool {
    let n = name.to_lowercase();
    guess_layer(&n) == "auto" && (guess_air(&n) != "auto" || says(&n, &["gaine", "duct", "ventil", "aéraulique", "aeraulique"]))
}

/// Whether a layer's name says it holds axes: they run far out of what they are the middle of.
pub(super) fn axis_layer(name: &str) -> bool {
    says(&name.to_lowercase(), &["axe", "axis"])
}

/// A block's name without the numbers an export gives each copy (`Grille-5936155-CVC` → `Grille`).
pub(super) fn base_name(name: &str) -> String {
    let numbered = |part: &str| {
        let digits = part.strip_prefix('V').unwrap_or(part);
        digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && (part.starts_with('V') || digits.len() >= 5)
    };
    let parts: Vec<&str> = name.split('-').collect();
    // `V2-CVC-…`: the copy number of an export, one digit or more, before the project's suffix.
    let copy = |i: usize| {
        let p = parts[i];
        p.strip_prefix('V').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
            && parts.get(i + 1).is_some_and(|n| n.starts_with("CVC"))
    };
    let keep = (1..parts.len()).find(|&i| numbered(parts[i]) || copy(i)).unwrap_or(parts.len());
    parts.get(..keep).map_or_else(|| name.to_string(), |p| p.join("-"))
}

/// The air a block's name says it carries: `auto` keeps the air of the ducts it sits on.
pub(in crate::cmd) fn guess_air(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["reprise", "extrait", "extraction", "extract"]) {
        "extract"
    } else if has(&["air neuf", "fresh"]) {
        "fresh"
    } else if has(&["rejet", "exhaust"]) {
        "exhaust"
    } else if has(&["soufflage", "supply"]) {
        "supply"
    } else {
        "auto"
    }
}

/// The air a size label says by its prefix: `A.R-600x400` (return), `A.S-` (supply), `A.N-` (fresh), `Rejet …`.
pub(super) fn label_air(text: &str) -> &'static str {
    let t = text.trim().to_lowercase();
    let b = t.as_bytes();
    if b.len() >= 4 && b[0] == b'a' && b[1] == b'.' && !b[3].is_ascii_alphanumeric() {
        return match b[2] {
            b'r' | b'e' | b'v' => "extract",
            b's' => "supply",
            b'n' => "fresh",
            _ => "auto",
        };
    }
    if t.starts_with("rejet") {
        return "exhaust";
    }
    // Mechanical ventilation (« VMC 3-ø125 », by a riser): extract.
    let word = |w: &str| t.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    if word("vmc") { "extract" } else { "auto" }
}

/// How label `label` relates to run `axis`, `reach` drawing units at most from it: 0 written along it (a label beside or in a duct runs
/// with it), 1 by one of its ends (a riser's or a terminal's, written any way); `None` otherwise: a label across a run, by its middle,
/// belongs to the duct it crosses.
pub(super) fn label_for(axis: Seg, label: Seg, reach: f64) -> Option<u8> {
    if label_distance(axis, label) > reach {
        return None;
    }
    let along = label.a.dist(label.b) > 0.0 && axis.a.dist(axis.b) > 0.0 && cross(dir(axis), dir(label)).abs() < 0.26;
    if along { Some(0) } else { [axis.a, axis.b].iter().any(|e| distance(label, *e) <= reach).then_some(1) }
}

/// The air a run seems to carry, from what is drawn: its layer's name, else the label right by it
/// (70 cm, written along it or by one of its ends), else the nearest block within 1.5 m that says one (a grille, a unit). `auto` when nothing says.
pub(super) fn air_guess(m: &Make, blocks: &[Block], labels: &[(Seg, String)], mm: f64) -> &'static str {
    let by_layer = guess_air(&m.layer);
    if by_layer != "auto" {
        return by_layer;
    }
    let reach = 700.0 / mm;
    let by_label = labels
        .iter()
        .filter_map(|(at, t)| Some((label_for(m.axis, *at, reach)?, label_distance(m.axis, *at), Some(label_air(t)).filter(|a| *a != "auto")?)))
        // A label written along the run first, the nearest.
        .min_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)))
        .map(|x| (x.1, x.2));
    if let Some((_, a)) = by_label {
        return a;
    }
    let reach = 1500.0 / mm;
    blocks
        .iter()
        .map(|b| (distance(m.axis, b.centre), guess_air(&b.name)))
        .filter(|(d, a)| *d <= reach && *a != "auto")
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map_or("auto", |x| x.1)
}

/// The air of each run: what [`air_guess`] reads, else, for a duct that says nothing, the air of the ducts it is joined to (an end on
/// another's axis or end), passed on from duct to duct; a duct joined to ducts of different airs stays unknown.
pub(super) fn air_guesses(makes: &[Make], blocks: &[Block], labels: &[(Seg, String)], mm: f64) -> Vec<&'static str> {
    let mut air: Vec<&'static str> = makes.iter().map(|m| air_guess(m, blocks, labels, mm)).collect();
    let duct = |m: &Make| matches!(m.kind.as_str(), "round" | "rect");
    let joined = |x: &Make, y: &Make| {
        let reach = ((x.d.max(y.d)) / 2.0 + 100.0) / mm;
        [x.axis.a, x.axis.b].iter().any(|p| distance(y.axis, *p) <= reach) || [y.axis.a, y.axis.b].iter().any(|p| distance(x.axis, *p) <= reach)
    };
    // ponytail: quadratic in the runs of one plan (a few hundred); a grid of cells if plans get far bigger.
    for _ in 0..makes.len().min(200) {
        let mut changed = false;
        for (i, m) in makes.iter().enumerate() {
            if air.get(i) != Some(&"auto") || !duct(m) {
                continue;
            }
            let mut found: Option<&'static str> = None;
            let mut mixed = false;
            for (j, o) in makes.iter().enumerate() {
                let Some(&a) = air.get(j) else { continue };
                if i == j || a == "auto" || !duct(o) || !joined(m, o) {
                    continue;
                }
                match found {
                    Some(f) if f != a => mixed = true,
                    _ => found = Some(a),
                }
            }
            if let (Some(a), false, Some(slot)) = (found, mixed, air.get_mut(i)) {
                *slot = a;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    air
}

/// Whether `name` (lower case) says one of `words`: a word of four letters or less starts a word of the name (« CTA », « VMC », a model
/// code such as « fxdq20 »: not the « cta » of « rectangulaire »), a longer one is anywhere in it, and one written `=case` is a whole word of it
/// (not « casement »).
pub(in crate::cmd) fn says(name: &str, words: &[&str]) -> bool {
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

/// What a block's name says it is.
pub(in crate::cmd) fn guess(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| says(&n, words);
    // A sounder is no air diffuser.
    if let Some(k) = guess_fire(&n) {
        return k;
    }
    if has(&["ventilo-convecteur", "ventiloconvecteur", "ventilo convecteur", "fan coil", "fancoil"]) {
        // The word alone does not say which unit it is: the shape must be named too.
        return match () {
            () if has(&["cassette"]) => "cassette:water",
            () if has(&["gainable", "ducted"]) => "ducted:water",
            () if has(&["plafonnier", "ceiling"]) => "ceilingUnit:water",
            () if has(&["console", "allège", "allege", "floor"]) => "floorUnit:water",
            () => "ignore",
        };
    }
    if let Some(k) = guess_heater(&n) {
        return k;
    }
    if has(&["pac monobloc", "pompe à chaleur monobloc", "pompe a chaleur monobloc", "monobloc heat pump"]) {
        return "heatPumpMonobloc";
    }
    if has(&["pac bi-bloc", "pac bibloc", "pompe à chaleur bi-bloc", "pompe a chaleur bi-bloc"]) {
        return "heatPumpSplit";
    }
    if has(&["coude", "piquage", "transformation", "bouchon", "manchon", "elbow", "reducer", "té"]) {
        "fitting"
    } else if has(&["grille de transfert", "transfer grille"]) {
        "transferTerminal"
    } else if has(&["débit variable", "debit variable", "=vav"]) {
        "vavBox"
    } else if has(&["débit constant", "debit constant"]) {
        "constantFlow"
    } else if has(&["registre motoris", "motorised damper", "motorized damper"]) {
        "motorDamper"
    } else if has(&["bouche", "grille", "diffuseur", "terminal", "diffuser"]) {
        // A mechanical ventilation terminal (« Bouche VMC ») extracts.
        if has(&["reprise", "extrait", "extraction", "extract", "return", "vmc"]) {
            "extractTerminal"
        } else if has(&["air neuf", "fresh"]) {
            "freshTerminal"
        } else if has(&["rejet", "exhaust"]) {
            "exhaustTerminal"
        } else {
            "supplyTerminal"
        }
    } else if has(&["caisson", "vmc"]) {
        "vmcBox"
    } else if has(&["cta", "floway", "centrale de traitement", "air handling"]) {
        "doubleFlow"
    } else if has(&["coupe-feu", "coupe feu", "ccf", "fire damper"]) {
        "fireDamper"
    } else if has(&["silencieux", "piege a son", "piège à son", "silencer"]) {
        "silencer"
    } else if has(&["manchette"]) {
        "flexConnector"
    } else if has(&["registre", "damper"]) || n.starts_with("mr ") || n.starts_with("mr-") {
        "damper"
    } else if has(&["cassette", "fxfq", "fxzq", "ffq"]) {
        "cassette"
    } else if has(&["gainable", "ducted", "fxsq", "fxmq", "fxdq"]) {
        "ducted"
    } else if has(&["mural", "wall unit", "fxaq"]) {
        "wallUnit"
    } else if has(&["groupe", "drv", "vrv", "vrf", "rxys", "rxyq"]) {
        "vrfOutdoor"
    } else {
        guess_device(&n)
    }
}

/// The heater or the fan a block's name (lower case) says, when it says one in full.
fn guess_heater(n: &str) -> Option<&'static str> {
    let has = |words: &[&str]| says(n, words);
    // A smoke extraction fan is another matter.
    let smoke = has(&["désenfumage", "desenfumage", "smoke"]);
    if has(&["panneau rayonnant", "radiant panel"]) {
        Some("radiantPanel")
    } else if has(&["convecteur électrique", "convecteur electrique", "electric convector"]) || n.trim() == "convecteur" {
        Some("convector")
    } else if has(&["sèche-serviettes électrique", "seche-serviettes electrique", "sèche-serviette électrique", "electric towel rail"]) {
        Some("electricTowelRail")
    } else if has(&["aérotherme", "aerotherme", "unit heater"]) {
        Some("unitHeater")
    } else if has(&["rideau d'air", "rideau air chaud", "air curtain"]) {
        Some("airCurtain")
    } else if !smoke && has(&["tourelle d'extraction", "tourelle de toiture", "tourelle extraction", "roof fan"]) {
        Some("roofFan")
    } else if !smoke && has(&["extracteur de gaine", "ventilateur de gaine", "duct fan"]) {
        Some("ductFan")
    } else {
        None
    }
}

/// The device of a fire alarm a block's name (lower case) says, when it says one in full.
pub(super) fn guess_fire(n: &str) -> Option<&'static str> {
    let has = |words: &[&str]| says(n, words);
    if has(&["détecteur de fumée", "detecteur de fumee", "détecteur fumée", "detecteur fumee", "smoke detector"]) {
        Some("elec:smokeDetector")
    } else if has(&["détecteur de chaleur", "detecteur de chaleur", "détecteur thermique", "detecteur thermique", "heat detector"]) {
        Some("elec:heatDetector")
    } else if has(&["déclencheur manuel", "declencheur manuel", "manual call point"]) {
        Some("elec:manualCallPoint")
    } else if has(&["diffuseur sonore", "sirène", "sirene", "siren"]) {
        Some("elec:siren")
    } else if has(&["diffuseur lumineux", "avertisseur lumineux", "flash incendie"]) {
        Some("elec:warningLight")
    } else if has(&["centrale incendie", "tableau incendie", "fire alarm panel"]) {
        Some("elec:fireAlarmPanel")
    } else if has(&["extincteur", "fire extinguisher"]) {
        Some("elec:fireExtinguisher")
    } else if has(&["robinet d'incendie", "robinet incendie", "=ria", "hose reel"]) {
        Some("elec:fireHoseReel")
    } else if has(&["borne wifi", "borne wi-fi", "wi-fi access point", "=wifi"]) {
        Some("elec:wiFiAccessPoint")
    } else if has(&["caméra", "camera"]) {
        Some("elec:camera")
    } else if has(&["lecteur de badge", "contrôle d'accès", "controle d'acces", "badge reader"]) {
        Some("elec:accessReader")
    } else if has(&["interphone", "visiophone", "intercom"]) {
        Some("elec:intercom")
    } else {
        None
    }
}

/// What a block's name (lower case) says of a control or electrical device, else `ignore`.
pub(super) fn guess_device(n: &str) -> &'static str {
    let has = |words: &[&str]| says(n, words);
    if let Some(k) = guess_fire(n) {
        k
    } else if has(&["thermostat"]) {
        "control:thermostat"
    } else if has(&["télécommande", "telecommande", "madoka", "commande murale", "remote"]) {
        "control:vrfRemote"
    } else if has(&["co2"]) {
        "control:co2"
    } else if has(&["hygrométrie", "hygrometrie", "humidité", "humidite"]) && has(&["sonde", "capteur", "sensor"]) {
        "control:humidity"
    } else if has(&["sonde", "capteur", "temperature sensor"]) {
        "control:roomTemperature"
    } else if has(&["servomoteur", "actionneur", "actuator"]) {
        if has(&["registre", "damper"]) { "control:damperActuator" } else { "control:valveActuator" }
    } else if has(&["automate", "régulateur", "regulateur", "controller"]) {
        "control:controller"
    } else if has(&["détecteur de présence", "detecteur de presence", "presence detector"]) {
        "elec:presenceDetector"
    } else if has(&["boîte de sol", "boite de sol", "boîtier de sol", "boitier de sol", "floor box"]) {
        "elec:floorBox"
    } else if has(&["bloc de prises", "bloc prises", "socket block"]) {
        "elec:socketBlock"
    } else if has(&["prise double", "double prise", "double socket"]) {
        "elec:doubleSocket"
    } else if has(&["prise 32", "32a socket", "32 a socket"]) {
        "elec:32ASocket"
    } else if has(&["prise", "socket"]) {
        "elec:socket"
    } else if has(&["interrupteur", "switch"]) {
        "elec:switch"
    } else if has(&["baes", "bloc autonome", "emergency"]) {
        "elec:emergencyLight"
    } else if has(&["dalle led", "600x600"]) {
        "elec:recessedLight600x600"
    } else if has(&["spot", "downlight"]) {
        "elec:downlight"
    } else if has(&["luminaire", "plafonnier", "hublot"]) {
        "elec:ceilingLight"
    } else if has(&["tableau électrique", "tableau electrique", "tgbt", "coffret"]) {
        "elec:distributionBoard"
    } else {
        "ignore"
    }
}

/// What a layer's name says its lines are: a network of pipes (« VRV … », « Liaisons frigo », « Condensats », « Eau glacée »…), symbols
/// of control devices drawn by hand (« Thermostat », « Madoka »: each circle a device), wiring to leave out (`ignore`), else `auto` (ducts,
/// found by their two edges).
pub(in crate::cmd) fn guess_layer(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| says(&n, words);
    // A wired remote control of a VRF (« Madoka ») is the room's thermostat.
    if has(&["thermostat", "madoka"]) {
        "control:thermostat"
    } else if has(&["aidoo", "telecommande", "télécommande"]) {
        "control:vrfRemote"
    } else if has(&["sonde"]) {
        "control:roomTemperature"
    } else if has(&["bus", "cable", "câble", "elec", "élec", "regul", "régul", "gtb", "courant"]) {
        "ignore"
    } else if has(&["condensat"]) {
        "condensate"
    } else if has(&["vrv", "vrf", "drv", "frigo", "cuivre", "r32", "r410", "split"]) {
        "refrigerantPair"
    } else if has(&["eau glacée", "eau glacee", "eau froide glacée"]) {
        "chilledWater"
    } else if has(&["chauffage", "eau chaude"]) {
        "hotWater"
    } else if has(&["eau froide"]) {
        "coldWater"
    } else if has(&["ecs"]) {
        "domesticHotWater"
    } else if has(&["eaux usées", "eaux usees", "evacuation", "évacuation"]) {
        "wasteWater"
    } else {
        "auto"
    }
}

/// The number that starts `t`.
pub(super) fn leading_number(t: &str) -> Option<f64> {
    let digits: String = t.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    digits.replace(',', ".").parse().ok()
}

/// The diameter a label gives (`Ø315`, `DN 250`, `%%c160`).
pub(super) fn diameter_in(text: &str) -> Option<f64> {
    ["Ø", "ø", "⌀", "%%c", "%%C", "DN"].iter().find_map(|mark| leading_number(text.split_once(mark)?.1).filter(|d| (6.0..=2000.0).contains(d)))
}

/// The sides a label gives a rectangular duct (`600x300`).
pub(super) fn sides_in(text: &str) -> Option<(f64, f64)> {
    text.match_indices(['x', 'X', '×']).find_map(|(i, mark)| {
        let before = text.get(..i)?.trim_end();
        let start =
            before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + before.get(j..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8));
        let w = leading_number(before.get(start..)?)?;
        let h = leading_number(text.get(i + mark.len()..)?)?;
        ((50.0..=3000.0).contains(&w) && (50.0..=3000.0).contains(&h)).then_some((w, h))
    })
}

/// The altitude of the underside a label gives, metres (`Ai:2.78`).
pub(super) fn altitude_in(text: &str) -> Option<f64> {
    leading_number(text.split_once("Ai:")?.1).filter(|a| (0.0..=100.0).contains(a))
}

/// The air flow a label gives, m³/h.
pub(super) fn flow_in(text: &str) -> Option<f64> {
    let before = ["m³/h", "m3/h", "m^3/h"].iter().find_map(|u| text.split_once(u))?.0;
    // The last number before the unit (`A.S-ø250-Ai:2.78-630 m³/h` → 630); the unit may be on the next line.
    let before = before.trim_end().trim_end_matches("\\P").trim_end();
    let start =
        before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + before.get(j..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8));
    leading_number(before.get(start..)?).filter(|q| *q > 0.0 && *q < 1.0e6)
}

/// The refrigerant tubes a label gives, in inches (`3/8" - 5/8"`): the liquid, then the gas.
pub(super) fn tubes_in(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split(|c: char| !(c.is_ascii_digit() || c == '/')).filter(|w| !w.is_empty()).collect();
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if matches!(*w, "1/4" | "3/8" | "1/2" | "5/8" | "3/4" | "7/8" | "1/8") {
            let whole = i.checked_sub(1).and_then(|j| words.get(j)).filter(|p| matches!(**p, "1" | "2" | "3"));
            out.push(whole.map_or_else(|| (*w).to_string(), |n| format!("{n} {w}")));
        }
    }
    out
}

/// The nearest label within 1.5 m of `run` from which `read` gets something.
pub(super) fn near<T>(labels: &[(Seg, String)], axis: Seg, mm: f64, read: impl Fn(&str) -> Option<T>) -> Option<T> {
    near_within(labels, axis, mm, 1500.0, read)
}

/// The nearest label within `reach` millimetres from which `read` gets something.
pub(super) fn near_within<T>(labels: &[(Seg, String)], axis: Seg, mm: f64, reach: f64, read: impl Fn(&str) -> Option<T>) -> Option<T> {
    labels
        .iter()
        .filter_map(|(p, text)| {
            let d = label_distance(axis, *p);
            if d > reach / mm {
                return None;
            }
            Some((d, read(text)?))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|x| x.1)
}

/// The line a text spans along its direction (`rotation`, radians) from `at`, `start` being where `at` falls on it (0 its start, 0.5
/// its middle, 1 its end): `width` long when it is given (a multiline text's), else about as long as its characters.
pub(super) fn text_span(at: Vec2, rotation: f64, height: f64, text: &str, width: f64, start: f64) -> Seg {
    let chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let len = if width > 0.0 { width.min(chars * height) } else { chars * height * 0.8 };
    let d = Vec2::new(rotation.cos(), rotation.sin());
    let a = at - d * (len * start);
    if !(a.is_finite() && len.is_finite()) {
        return Seg { a: at, b: at };
    }
    Seg { a, b: a + d * len }
}

/// How far a label's line comes from `axis`: 0 where they cross.
pub(super) fn label_distance(axis: Seg, label: Seg) -> f64 {
    let (r, q) = (axis.b - axis.a, label.b - label.a);
    let den = cross(r, q);
    if den.abs() > f64::MIN_POSITIVE {
        let t = cross(label.a - axis.a, q) / den;
        let u = cross(label.a - axis.a, r) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    distance(axis, label.a).min(distance(axis, label.b)).min(distance(label, axis.a)).min(distance(label, axis.b))
}

/// A multiline text without its formatting codes: `{\\fArial|b0;004}` is `004`, a new line (`\\P`) a space.
pub(in crate::cmd) fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                // These take a value up to `;`.
                Some('f' | 'F' | 'H' | 'C' | 'c' | 'T' | 'Q' | 'W' | 'A' | 'p') => {
                    chars.by_ref().find(|c| *c == ';');
                }
                Some('P' | 'X' | '~') => out.push(' '),
                Some('\\') => out.push('\\'),
                _ => {}
            },
            '{' | '}' => {}
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}
