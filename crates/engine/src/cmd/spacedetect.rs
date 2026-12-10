//! SPACEDETECT: the rooms of a plan drawn elsewhere, found by their names. Each text that names a room (« Bureau 12 », « Salle de
//! réunion », « WC », « Circulation »…) is looked around for the outline that closes about it, traced on the walls (the layers whose name
//! says « mur », « cloison », « wall »… with the windows and doors, else every layer), doorways joined; the outline becomes a space with
//! the use its name says, its height read on the plan, and, for an office or a meeting room, an occupancy supposed from its area. Nothing
//! of the plan is changed: the spaces are added on their own layer, for the heating and cooling loads.

use cadcraft_doc::{EntityKind, HvacUnits, SpaceOptions, SpaceParams, space_of};
use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use cadcraft_hvac::RoomUse;
use serde_json::{Value, json};

use super::ductconvert::{plain, says};
use super::{CommandSpec, bad, bool_or, f64_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "spacedetect";

/// Words of a layer that holds walls, partitions, windows or doors.
const WALL_WORDS: &[&str] = &[
    "mur",
    "murs",
    "wall",
    "cloison",
    "doublage",
    "maconnerie",
    "maçonnerie",
    "beton",
    "béton",
    "voile",
    "poteau",
    "facade",
    "façade",
    "menuiserie",
    "fenetre",
    "fenêtre",
    "window",
    "porte",
    "door",
    "baie",
    "vitrage",
    "chassis",
    "châssis",
    "structure",
    "gros oeuvre",
];

/// Most rooms one call looks for.
const MAX_ROOMS: usize = 2000;

/// The use a room's name says, whether it is heated, and the area per occupant supposed for it (m²; `None`: nobody is counted).
pub fn room_of_name(name: &str) -> Option<(RoomUse, bool, Option<f64>)> {
    let n = name.to_lowercase();
    let n = n.as_str();
    let found = if says(n, &["wc", "toilette", "sanitaire", "lavabo"]) {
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
        &["garage", "parking", "chaufferie", "local technique", "ltech", "tgbt", "gaine", "local ordures", "local poubelle", "vide sanitaire"],
    ) {
        (RoomUse::Office, false, None)
    } else if says(
        n,
        &[
            "circulation",
            "couloir",
            "degagement",
            "dégagement",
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
    Some(found)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Find Rooms", run).menu(&["Draw", "HVAC", "Find Rooms"]).params(
        "{layers? ([names] of the layers the walls are on; absent: those whose name says mur, cloison, wall, menuiserie, fenêtre, porte…, else \
         all), gap? (mm of a doorway joined, default 1200), reach? (mm around a name the walls are looked for, default 30000), apply? (false: only \
         listed)} → {rooms: [{name, use, heated, area (m²), occupants, height (m), heightSource, doubt?, handle? (when applied)}], skipped: [{name, \
         doubt}], layers}. A room already drawn as a space is left. Occupants are supposed: 1 per 10 m² in an office or workshop, 1 per 2 m² in a \
         meeting room or restaurant.",
    )]
}

/// A room found.
struct Found {
    name: String,
    room: RoomUse,
    heated: bool,
    occupants: u32,
    outline: Vec<Vec2>,
    doubt: Option<&'static str>,
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["layers", "gap", "reach", "apply"])?;
    let apply = bool_or(p, "apply", false);
    let d = s.doc()?;
    let units = HvacUnits::of(d);
    let gap = units.to_units(f64_or(p, "gap", 1200.0).clamp(0.0, 5000.0));
    let reach = units.to_units(f64_or(p, "reach", 30_000.0).clamp(1000.0, 500_000.0));
    // The layers traced on: those given, else those of walls and openings, else every one.
    let layers: Vec<String> = match p.get("layers") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(_) => return Err(bad(CMD, "`layers` is a list of names.")),
        None => d.layers.iter().filter(|l| says(&l.name.to_lowercase(), WALL_WORDS)).map(|l| l.name.clone()).collect(),
    };
    let drawn: Vec<Vec<Vec2>> = d.model.iter().filter(|e| space_of(e).is_some()).filter_map(|e| d.space_outline(e.handle).map(|x| x.1)).collect();
    let mut found: Vec<Found> = Vec::new();
    let mut skipped = Vec::new();
    for e in d.model.iter().filter(|e| d.is_visible(e) && space_of(e).is_none()) {
        let (at, text) = match &e.kind {
            EntityKind::Text(t) => (t.insert.xy(), plain(&t.value)),
            EntityKind::MText(t) => (t.insert.xy(), plain(&t.contents)),
            _ => continue,
        };
        // The first line names the room; a text over 60 characters is a note, not a name.
        let name: String = text.split(['\n', '\r']).next().unwrap_or_default().trim().to_string();
        if name.is_empty() || name.chars().count() > 60 {
            continue;
        }
        let Some((room, heated, per)) = room_of_name(&name) else { continue };
        if drawn.iter().chain(found.iter().map(|f| &f.outline)).any(|o| point_in_polygon(o, at)) {
            continue;
        }
        if found.len() >= MAX_ROOMS {
            break;
        }
        // The walls' layers first; then every layer (walls drawn in blocks on another layer).
        let traced = super::hatch::outline_around(d, at, &layers, reach, gap)
            .or_else(|| if layers.is_empty() { None } else { super::hatch::outline_around(d, at, &[], reach, gap) });
        let Some(outline) = traced else {
            skipped.push(json!({"name": name, "doubt": "No closed outline around it."}));
            continue;
        };
        let area = units.area_m2(shoelace(&outline).abs());
        if !(1.0..=5000.0).contains(&area) {
            skipped.push(json!({"name": name, "doubt": "Its outline is not a room's (a doorway may be open)."}));
            continue;
        }
        let occupants = per.map_or(0, |a| (area / a).round().max(1.0) as u32);
        let doubt = if area > 500.0 {
            Some("Large: check that its outline does not take in a neighbour through a doorway.")
        } else if per.is_some() {
            Some("Occupants supposed from the area.")
        } else {
            None
        };
        found.push(Found { name, room, heated, occupants, outline, doubt });
    }
    let mut rooms = Vec::new();
    for f in found {
        let mut sp = SpaceParams {
            name: f.name.clone(),
            room: f.room,
            occupants: f.occupants,
            collective: true,
            flow_m3h: None,
            outline: f.outline,
            void_height_mm: None,
            label_height_mm: 200.0,
            label_at: None,
            units,
            options: SpaceOptions { heated: f.heated, ..Default::default() },
        };
        let world = sp.outline.clone();
        let (h, from) = s.doc()?.detect_ceiling_height(&sp, &world);
        (sp.options.ceiling_height_m, sp.options.height_source) = (Some(h), from);
        let mut v = json!({
            "name": sp.name, "use": serde_json::to_value(sp.room).unwrap_or(Value::Null), "heated": f.heated, "area": sp.area_m2(),
            "occupants": sp.occupants, "height": h, "heightSource": from.name(), "doubt": f.doubt,
        });
        if apply {
            let space = s.space();
            let common = s.current_common();
            let handle = s.doc_mut()?.add_space(&space, common, sp).map_err(|e| EngineError::Other(e.to_string()))?;
            v["handle"] = json!(handle.hex());
        }
        rooms.push(v);
    }
    if apply && !rooms.is_empty() {
        // The spaces' layer is shown, so the rooms made are seen.
        let d = s.doc_mut()?;
        if let Some(l) = d.layers.iter_mut().find(|l| l.name.eq_ignore_ascii_case(cadcraft_doc::SPACE_LAYER)) {
            l.on = true;
            l.frozen = false;
        }
    }
    s.echo(format!("Rooms found: {} ({} names without an outline)", rooms.len(), skipped.len()));
    if layers.is_empty() {
        s.echo("Outlines traced on every layer: give the walls' layers if rooms come out wrong.");
    }
    Ok(json!({ "rooms": rooms, "skipped": skipped, "layers": layers }))
}
