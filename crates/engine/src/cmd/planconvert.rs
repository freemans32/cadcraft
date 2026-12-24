//! PLANCONVERT: a whole plan drawn elsewhere, made CADCraft objects. Every layer and every block of the plan is given a role from its
//! name (wall, door, window, roof, slab, column, beam, curtain wall, furniture, sanitary fixture, HVAC, or left as it is); what the name
//! does not settle is flagged with a doubt, and the caller may give another role to any of them before converting. The conversion then
//! runs one step per role, in the order a building is made (walls, openings, structure, furniture, rooms, HVAC), by the commands that
//! make those objects, so the objects are the same as drawn by hand.
//!
//! A tool that makes objects from a plan joins the conversion by one entry in [`ROLES`] (its words and the commands it makes objects
//! with) and one step in [`STEPS`]; the test at the end fails for an object-making command that is in neither this table nor
//! [`NOT_CONVERTED`], so a new tool is not forgotten.

use super::planleft::Left;
use std::collections::BTreeMap;

use cadcraft_doc::{BlockBox, DOOR_WORDS, Drawing, Entity, EntityKind, Handle, WINDOW_WORDS};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::ductconvert::{block_name, guess as hvac_block_guess, guess_layer, says};
use super::planelements::ELEMENTS;
use super::spacedetect::WALL_WORDS;
use super::{CommandSpec, bad, bool_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "planconvert";

/// Most objects one step makes.
const MAX_MADE: usize = 3000;
/// The layer the old blocks of a conversion are set aside on (frozen).
const ASIDE_LAYER: &str = "A-CONVERT-OLD";

/// What a layer or a block of a plan can be converted as.
pub struct Role {
    pub id: &'static str,
    /// The name in English, translated where it is shown.
    pub label: &'static str,
    pub group: &'static str,
    /// Words of a layer or block name that say it (lower case).
    pub words: &'static [&'static str],
    /// The commands the conversion makes objects with.
    pub makes: &'static [&'static str],
    /// Whether a block can be this (a door, a column, a piece of furniture…), not only a layer.
    pub blocks: bool,
}

/// The roles, in the order their words are looked for in a name: the first that matches is the guess, the others make it doubtful.
pub const ROLES: &[Role] = &[
    Role {
        id: "ignore",
        label: "Leave as it is",
        group: "Other",
        words: &[
            "cote", "cotation", "dim", "texte", "text", "annot", "hach", "hatch", "defpoints", "axe", "axis", "grille", "grid", "cartouche", "titre",
            "legende", "légende", "nomenclature", "viewport", "cadre", "repere", "repère", "vue", "marque", "marker", "title", "cota", "anno", "centerline", "phone", "employee",
        ],
        makes: &[], blocks: false
    },
    Role {
        id: "curtain",
        label: "Curtain wall",
        group: "Architecture",
        words: &["mur rideau", "mur-rideau", "murrideau", "mur_rideau", "curtain", "facade vitr", "façade vitr"],
        makes: &["curtainadd"], blocks: false
    },
    Role { id: "door", label: "Doors", group: "Architecture", words: &["porte", "door", "ouverture", "idoor", "puerta", "tür"], makes: &["openingconvert", "openingadd"], blocks: true },
    Role {
        id: "window",
        label: "Windows",
        group: "Architecture",
        words: &["fenetre", "fenêtre", "window", "vitr", "glaz", "baie", "wdw", "mull", "ventana", "fenster"],
        makes: &["openingconvert"], blocks: true
    },
    Role { id: "roof", label: "Roof", group: "Architecture", words: &["toit", "toiture", "roof", "couverture"], makes: &["roofadd"], blocks: false },
    Role {
        id: "slab",
        label: "Slabs and floors",
        group: "Architecture",
        words: &["dalle", "slab", "plancher", "floor", "radier", "fondation", "foundation"],
        makes: &["slabadd"], blocks: false
    },
    Role { id: "column", label: "Columns", group: "Structure", words: &["poteau", "pilier", "colonne", "column", "colm", "cols", "pilar"], makes: &["columnadd"], blocks: true },
    Role { id: "beam", label: "Beams", group: "Structure", words: &["poutre", "beam", "solive", "linteau"], makes: &["beamadd"], blocks: false },
    Role {
        id: "ceiling",
        label: "Ceilings",
        group: "Architecture",
        words: &["plafond", "ceiling", "faux plafond"],
        makes: &["ceilingadd"], blocks: false
    },
    Role {
        id: "rail",
        label: "Railings",
        group: "Architecture",
        words: &["garde-corps", "garde corps", "gardecorps", "rambarde", "balustrade", "railing"],
        makes: &["railadd"], blocks: false
    },
    Role {
        id: "sanitary",
        label: "Sanitary fixtures",
        group: "Plumbing",
        words: &["sanit", "wc", "toilet", "lavabo", "douche", "baignoire", "vasque", "bidet", "urinoir", "evier", "évier", "plmb", "plumb", "=bath"],
        makes: &["fixtureadd"], blocks: true
    },
    Role {
        id: "furniture",
        label: "Furniture",
        group: "Furniture",
        words: &["meuble", "mobilier", "furniture", "ameublement", "furn", "chair", "desk", "cabinet", "=case"],
        makes: &["furnitureadd"], blocks: true
    },
    Role {
        id: "hvac",
        label: "HVAC, controls and electrical devices",
        group: "HVAC",
        words: &[
            "gaine", "duct", "cvc", "hvac", "ventil", "vmc", "clim", "soufflage", "reprise", "extraction", "air neuf", "frigo", "condensat", "vrv",
            "vrf",
        ],
        makes: &["ductconvert"], blocks: false
    },
    Role { id: "wall", label: "Walls", group: "Architecture", words: WALL_WORDS, makes: &["wallconvert"], blocks: false },
    // After the walls and the railings, so the wall or the railing of a stair stays what it is.
    Role { id: "stair", label: "Stairs", group: "Architecture", words: &["stair", "strs", "escal", "treppe"], makes: &[], blocks: false },
];

/// The object-making commands the conversion has no step for, and why: a test checks every other one is in [`ROLES`].
#[cfg(test)]
const NOT_CONVERTED: &[(&str, &str)] = &[
    ("slabhole", "an opening in a slab is made from the slab"),
    ("spaceadd", "rooms are found from the walls by the rooms step"),
    ("stairadd", "a stair's flight cannot be read from lines yet: draw it with the stair tool"),
    ("sectionadd", "a section view is not an element of a plan"),
    ("pvadd", "a photovoltaic field is laid on a roof once the plan is converted, with PVADD or PVFILL"),
];

/// Whether `id` is a role, or `hvac:<kind>`.
fn valid_role(id: &str) -> bool {
    id == "none" || ROLES.iter().any(|r| r.id == id) || id.starts_with("hvac:")
}

fn role(id: &str) -> Option<&'static Role> {
    ROLES.iter().find(|r| r.id == id)
}

/// A role as the window lists it.
pub struct PlanRole {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub blocks: bool,
}

/// The roles a layer or block can be converted as, apart from « leave it » and the HVAC ones, which the window already has, and the stairs, which
/// are drawn with their tool.
pub fn plan_roles() -> Vec<PlanRole> {
    ROLES.iter().filter(|r| !matches!(r.id, "ignore" | "hvac" | "stair")).map(|r| PlanRole { id: r.id, label: r.label, group: r.group, blocks: r.blocks }).collect()
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Convert Plan", run).params(
        "{apply? (false: only the roles found), unit? (auto|mm|cm|m|in|ft: the unit the plan is really drawn in, given to the drawing when it declares another; auto finds it from the doors, the walls and the ducts), layers? ({layer: role}: the role to give a layer instead of the one its name says), blocks? ({block: role}), \
         roles? ([ids]: convert only these), rooms? (find the rooms after the walls, default true), wallLayerTypes? ({\"340\": [\"Exterior render\", \"Clay brick\", \"Glass wool\"]}: the type of each layer of the walls of a thickness), wallStack? (true: every wall side by side is added up), wallCombine? ([[\"120\", \"220\"]]: the walls of these thicknesses that touch are added up), wallHeight? (mm, default 2500: the height of the walls), wallSingle? (mm: the lines of the wall layers with no face across from them are walls of this thickness, default 0 = left), wallStyles? ({\"72\": \"Partition 72/48\"}: the library \
         style of the walls of a thickness, the nearest by default), aside? (set the converted blocks aside on a frozen layer and turn off the layers \
         that were converted entirely, default true)} → {roles: [{id, label, group}], layers: [{name, objects, role, how (name|content|none), doubt?}], blocks: [{name, count, \
         role, how, doubt?}], warnings, unit, unitDeclared, done? ([{role, label, made, skipped, left: [{why, count, at: [[x, y]]}], notes}], when applied)}. A role is one of the ids in `roles`, `hvac:<kind>` for a \
         block or `none`.",
    )]
}

/// What a layer holds, counted by sort.
#[derive(Clone, Copy, Default)]
struct Content {
    lines: usize,
    open: usize,
    closed: usize,
    circles: usize,
    arcs: usize,
    blocks: usize,
    texts: usize,
    other: usize,
}

impl Content {
    fn total(&self) -> usize {
        self.lines + self.open + self.closed + self.circles + self.arcs + self.blocks + self.texts + self.other
    }
    fn json(&self) -> Value {
        json!({ "lines": self.lines, "open": self.open, "closed": self.closed, "circles": self.circles, "arcs": self.arcs, "blocks": self.blocks,
                "texts": self.texts, "other": self.other })
    }
}

struct LayerRow {
    name: String,
    content: Content,
    role: String,
    how: &'static str,
    doubt: Option<String>,
    hidden: bool,
    /// Its name says nothing of what it holds, whatever role it was given: a door's swing may be drawn on it.
    silent: bool,
}

struct BlockRow {
    name: String,
    count: usize,
    layer: String,
    role: String,
    how: &'static str,
    doubt: Option<String>,
}

/// The layers and blocks of model space with the role each seems to have.
struct Analysis {
    layers: Vec<LayerRow>,
    blocks: Vec<BlockRow>,
    /// The unit the plan is drawn in, and the one the drawing declares.
    unit: Unit,
    declared: Unit,
}

#[derive(Default)]
struct Scan {
    layers: BTreeMap<String, Content>,
    /// Each block with how many times it is placed and the layer of the first.
    blocks: BTreeMap<String, (usize, String)>,
}

impl Scan {
    fn count(&mut self, e: &Entity, layer: &str) {
        let c = self.layers.entry(layer.to_string()).or_default();
        match &e.kind {
            EntityKind::Line(_) => c.lines += 1,
            EntityKind::LwPolyline(p) if p.closed => c.closed += 1,
            EntityKind::LwPolyline(_) => c.open += 1,
            EntityKind::Circle(_) => c.circles += 1,
            EntityKind::Arc(_) => c.arcs += 1,
            EntityKind::Text(_) | EntityKind::MText(_) => c.texts += 1,
            EntityKind::Insert(i) => {
                c.blocks += 1;
                self.blocks.entry(block_name(&i.block)).or_insert_with(|| (0, layer.to_string())).0 += 1;
            }
            _ => c.other += 1,
        }
    }
}

/// The layers and blocks of model space, and of what is inside the blocks that are each one element (a wall, a slab) by the layer they are on:
/// the doors of a plan exported from a model are in the blocks of its walls. `layers` and `blocks` are the roles the caller gave.
fn scan(d: &Drawing, layers: &BTreeMap<String, String>, blocks: &BTreeMap<String, String>) -> Scan {
    let mut out = Scan::default();
    let by_layer = |layer: &str| match layers.get(&layer.to_lowercase()) {
        Some(chosen) => ELEMENTS.contains(&chosen.as_str()),
        None => named_roles(layer).first().is_some_and(|r| ELEMENTS.contains(r)),
    };
    // What CADCraft made is no part of the plan to convert.
    for e in d.model.iter().filter(|e| !super::planelements::made_here(e)) {
        out.count(e, &e.common.layer);
        let EntityKind::Insert(i) = &e.kind else { continue };
        let name = block_name(&i.block);
        let element = match blocks.get(&name.to_lowercase()) {
            Some(chosen) => ELEMENTS.contains(&chosen.as_str()),
            None => by_layer(&e.common.layer) && detect_block(&name, "none").0 == "none",
        };
        if element
            && let Some(b) = d.block(&i.block)
        {
            for x in b.entities.iter() {
                out.count(x, if x.common.layer == "0" { &e.common.layer } else { &x.common.layer });
            }
        }
    }
    out
}

/// `name` as its words are looked for: a bearing wall (« mur porteur ») is no « porte ».
fn spoken(name: &str) -> String {
    name.to_lowercase().replace("porteur", "")
}

/// The roles whose words `name` says, in the order of [`ROLES`].
fn named_roles(name: &str) -> Vec<&'static str> {
    let n = spoken(name);
    let mut out: Vec<&'static str> = ROLES.iter().filter(|r| says(&n, r.words)).map(|r| r.id).collect();
    // The words of the walls hold those of the doors, the windows and the columns, for the rooms: such a word says no wall.
    let said_by = |w: &str| ROLES.iter().any(|r| r.id != "wall" && out.contains(&r.id) && says(w, r.words));
    if !WALL_WORDS.iter().any(|w| says(&n, &[w]) && !said_by(w)) {
        out.retain(|r| *r != "wall");
    }
    out
}

/// What is wrong with giving `role` to a layer with this content, as a code the window words.
fn content_doubt(role: &str, c: &Content) -> Option<&'static str> {
    let curves = c.lines + c.open + c.closed + c.arcs;
    match role {
        "wall" | "beam" | "curtain" if curves == 0 => Some("noLines"),
        "roof" | "slab" if c.closed == 0 => Some("noClosed"),
        "column" if c.circles + c.blocks + c.closed == 0 => Some("noSymbols"),
        // Doors and windows can also be drawn as lines (a swing arc, rectangles); furniture can be blocks or closed outlines, fixtures are blocks.
        "door" if c.blocks + c.arcs == 0 => Some("noBlocks"),
        "window" if c.blocks + c.closed + c.lines + c.open + c.arcs == 0 => Some("noBlocks"),
        "furniture" if c.blocks + c.closed == 0 => Some("noBlocks"),
        "sanitary" if c.blocks == 0 => Some("noBlocks"),
        _ => None,
    }
}

/// Whether the name of a layer or of a block's guess says the plan carries air: a shaft (« gaine technique ») is a hole in the building, and a
/// socket or a thermostat is on every plan.
fn says_air(name: &str) -> bool {
    let n = name.to_lowercase();
    !n.contains("techn") && role("hvac").is_some_and(|r| says(&n, r.words)) || guess_layer(name).starts_with("refrigerant")
}

/// (name, millimetres, INSUNITS).
type Unit = (&'static str, f64, i64);

/// What HVAC conversion finds in the plan: the duct shapes of each layer, and whether something else than shapes says they are ducts (a name, a
/// size or an air flow written on one).
#[derive(Default)]
struct Ducts {
    shapes: BTreeMap<String, u64>,
    said: bool,
    /// The blocks whose name says nothing that are a terminal by their layer, their size and their outline, or a unit by the terminals they hold.
    read: std::collections::BTreeSet<String>,
}

fn detect_layer(name: &str, c: &Content, ducts: &Ducts) -> (String, &'static str, Option<String>) {
    let named = named_roles(name);
    if let Some(first) = named.first() {
        let doubt = match (named.get(1), content_doubt(first, c)) {
            (_, Some(code)) => Some(code.to_string()),
            (Some(other), None) => Some(format!("alsoSays:{other}")),
            _ => None,
        };
        return ((*first).to_string(), "name", doubt);
    }
    match guess_layer(name) {
        "ignore" => ("ignore".into(), "name", None),
        // The layer every drawing has holds anything: two parallel lines on it are not a duct.
        "auto" if name == "0" => ("none".into(), "none", None),
        // Windows, stairs and axes are parallel lines too: the shape alone makes no duct, the plan has to be one of ventilation.
        "auto" if ducts.shapes.get(&name.to_lowercase()).is_some_and(|n| *n > 0) => {
            let role = if ducts.said { "hvac" } else { "none" };
            (role.into(), "content", Some("looksLikeDucts".into()))
        }
        "auto" => ("none".into(), "none", None),
        _ => ("hvac".into(), "name", None),
    }
}

fn detect_block(name: &str, layer_role: &str) -> (String, &'static str, Option<String>) {
    let n = spoken(name);
    // A mark (a number, a bubble) names a door or a window but is none.
    if says(&n, &["marque", "marker"]) {
        return ("ignore".into(), "name", None);
    }
    let by_words = if says(&n, WINDOW_WORDS) || says(&n, &["fen", "fenêtre", "chassis", "châssis"]) {
        Some("window")
    } else if says(&n, DOOR_WORDS) {
        Some("door")
    } else if sanitary_kind(&n).is_some() {
        Some("sanitary")
    } else if furniture_ids(&n).is_some() {
        Some("furniture")
    } else if layer_role != "hvac" && says(&n, role("column").map_or(&[], |r| r.words)) {
        // (A riser on a ventilation layer is called a column too.)
        Some("column")
    } else if hvac_block_guess(name) != "ignore" {
        Some("hvac")
    } else {
        None
    };
    if let Some(r) = by_words {
        return (r.into(), "name", None);
    }
    // On the layer of the walls, the slabs…, it is one of them: a plan exported from a model has a block for each.
    if ELEMENTS.contains(&layer_role) {
        return (layer_role.into(), "content", None);
    }
    // A block that says nothing of itself is what its layer holds, when that is a sort of block.
    if ["door", "window", "sanitary", "furniture", "column"].contains(&layer_role) {
        return (layer_role.into(), "content", Some("fromLayer".into()));
    }
    ("none".into(), "none", None)
}

/// The ducts the existing tool finds on each layer (it reads shapes, not names), and what says so.
fn ducts_found(s: &mut Session, layers: &BTreeMap<String, Content>, unit: &str) -> (Ducts, Option<Unit>) {
    let r = s.execute("ductconvert", &json!({ "preview": true, "unit": unit })).unwrap_or(Value::Null);
    let shapes = r["found"].as_object().map(|o| o.iter().filter_map(|(k, v)| v.as_u64().map(|n| (k.to_lowercase(), n))).collect()).unwrap_or_default();
    let block = |b: &Value| {
        let kind = b["guess"].as_str().unwrap_or("ignore");
        kind != "ignore" && !kind.contains(':') && b["name"].as_str().is_some_and(|n| detect_block(n, "none").0 == "hvac")
    };
    let said = r["labelled"].as_u64() > Some(0) || layers.keys().any(|n| says_air(n)) || r["blocks"].as_array().into_iter().flatten().any(block);
    // The widths of the ducts give the unit too, on a plan that has some.
    let unit = r["unit"].as_str().filter(|_| said).and_then(|u| super::planunit::ALL.into_iter().find(|x| x.0 == u));
    let read = r["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["fromLayer"] == json!(true) || b["guess"] == "ducted")
        .filter_map(|b| b["name"].as_str().map(str::to_string))
        .collect();
    (Ducts { shapes, said, read }, unit)
}

/// The roles the caller gave under `key`, by name in lower case.
fn over(p: &Value, key: &str) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    match p.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::Object(o)) => {
            for (name, v) in o {
                let id = v.as_str().filter(|id| valid_role(id)).ok_or_else(|| bad(CMD, format!("`{key}.{name}` is not a role")))?;
                out.insert(name.to_lowercase(), id.to_string());
            }
        }
        Some(_) => return Err(bad(CMD, format!("`{key}` is an object {{name: role}}"))),
    }
    Ok(out)
}

fn analyse(s: &mut Session, p: &Value) -> Result<Analysis> {
    let (layer_over, block_over) = (over(p, "layers")?, over(p, "blocks")?);
    let Scan { layers, blocks } = scan(s.doc()?, &layer_over, &block_over);
    // The unit is settled first: every step measures with it.
    let declared = super::planunit::declared(s.doc()?);
    let known = super::planunit::asked(CMD, p)?.or_else(|| super::planunit::real(s.doc().ok()?));
    let (mut ducts, by_ducts) = ducts_found(s, &layers, known.map_or("auto", |u| u.0));
    let unit = known.or(by_ducts).unwrap_or(declared);
    if known.is_none() && by_ducts.is_none() {
        // The widths tried another unit for shapes that are no ducts.
        ducts = ducts_found(s, &layers, unit.0).0;
    }
    let d = s.doc()?;
    let mut rows = Vec::new();
    for (name, c) in layers.iter().filter(|(_, c)| c.total() > 0) {
        let (mut role, mut how, mut doubt) = detect_layer(name, c, &ducts);
        let silent = how != "name" || role == "wall";
        if let Some(chosen) = layer_over.get(&name.to_lowercase()) {
            role = chosen.clone();
            how = "chosen";
            doubt = content_doubt(&role, c).map(str::to_string);
        }
        let hidden = d.layer(name).is_some_and(|l| !l.on || l.frozen);
        rows.push(LayerRow { name: name.clone(), content: *c, role, how, doubt, hidden, silent });
    }
    let role_of_layer: BTreeMap<&str, &str> = rows.iter().map(|r| (r.name.as_str(), r.role.as_str())).collect();
    let mut brows = Vec::new();
    for (name, (count, layer)) in &blocks {
        let on = role_of_layer.get(layer.as_str()).copied().unwrap_or("none");
        let (mut role, mut how, mut doubt) = detect_block(name, on);
        if role == "none" && ducts.read.contains(name) {
            (role, how, doubt) = ("hvac".into(), "content", Some("fromLayer".into()));
        }
        if let Some(chosen) = block_over.get(&name.to_lowercase()) {
            role = chosen.clone();
            how = "chosen";
            doubt = None;
        }
        brows.push(BlockRow { name: name.clone(), count: *count, layer: layer.clone(), role, how, doubt });
    }
    Ok(Analysis { layers: rows, blocks: brows, unit, declared })
}

fn analysis_json(a: &Analysis) -> Value {
    let layers: Vec<Value> = a
        .layers
        .iter()
        .map(|r| {
            json!({ "name": r.name, "objects": r.content.total(), "content": r.content.json(), "role": r.role, "how": r.how, "doubt": r.doubt,
                    "hidden": r.hidden })
        })
        .collect();
    let blocks: Vec<Value> = a
        .blocks
        .iter()
        .map(|b| json!({ "name": b.name, "count": b.count, "layer": b.layer, "role": b.role, "how": b.how, "doubt": b.doubt }))
        .collect();
    let roles: Vec<Value> = ROLES.iter().map(|r| json!({ "id": r.id, "label": r.label, "group": r.group, "makes": r.makes })).collect();
    json!({ "roles": roles, "layers": layers, "blocks": blocks, "warnings": warnings(a), "unit": a.unit.0, "unitDeclared": a.declared.0 })
}

/// What the caller should look at before converting, as codes with their counts.
fn warnings(a: &Analysis) -> Vec<Value> {
    let mut out = Vec::new();
    if a.unit != a.declared {
        out.push(json!({ "code": "otherUnit", "count": 0 }));
    }
    let unknown = a.layers.iter().filter(|r| r.role == "none").count();
    if unknown > 0 {
        out.push(json!({ "code": "unknownLayers", "count": unknown }));
    }
    let doubtful = a.layers.iter().filter(|r| r.doubt.is_some()).count() + a.blocks.iter().filter(|b| b.doubt.is_some()).count();
    if doubtful > 0 {
        out.push(json!({ "code": "doubtful", "count": doubtful }));
    }
    let hidden = a.layers.iter().filter(|r| r.hidden && r.role != "none" && r.role != "ignore").count();
    if hidden > 0 {
        out.push(json!({ "code": "hidden", "count": hidden }));
    }
    let walls = a.layers.iter().filter(|r| r.role == "wall").count();
    if walls == 0 && a.layers.iter().any(|r| r.role == "door" || r.role == "window") {
        out.push(json!({ "code": "openingsWithoutWalls", "count": 0 }));
    }
    out
}

// ---------------------------------------------------------------- the words of furniture and sanitary fixtures

/// A furniture block's name → the models of the catalogue it may be; the nearest in size is taken.
const FURNITURE: &[(&[&str], &[&str])] = &[
    (&["table basse", "coffee table"], &["coffeeTable"]),
    (&["canape", "canapé", "sofa", "divan", "banquette"], &["sofa2", "sofa3", "sofaCorner"]),
    (&["fauteuil", "armchair"], &["armchair"]),
    (&["pouf"], &["pouf"]),
    (&["lit", "bed", "couchage"], &["bed90", "bed140", "bed160", "bed180", "cot"]),
    (&["chevet", "bedside"], &["bedside"]),
    (&["commode", "dresser"], &["dresser"]),
    (&["armoire", "penderie", "wardrobe"], &["wardrobe"]),
    (&["bibliotheque", "bibliothèque", "bookcase", "etagere", "étagère", "rayonnage"], &["bookcase", "shelving"]),
    (&["buffet", "sideboard", "enfilade"], &["sideboard"]),
    (&["table", "tbl"], &["table4", "table6", "table8", "tableRound4", "tableRound6", "cafeTable", "meet6", "meet10", "meet14", "meetOval"]),
    (&["chaise", "chair", "siege", "siège", "tabouret"], &["chair", "officeChair", "visitorChair", "barStool"]),
    (&["bureau", "desk"], &["desk140", "desk160", "deskPedestal", "deskL", "deskExec"]),
    (&["frigo", "refrig", "réfrig", "fridge"], &["fridge", "fridgeFreezer", "fridgeAmerican"]),
    (&["congelateur", "congélateur", "freezer"], &["chestFreezer"]),
    (&["four", "oven"], &["oven"]),
    (&["plaque", "hob", "cuisiniere", "cuisinière"], &["hob"]),
    (&["hotte", "hood"], &["hood"]),
    (&["micro-onde", "microwave"], &["microwave"]),
    (&["seche-linge", "sèche-linge", "dryer"], &["dryer"]),
    (&["meuble tv", "television", "télévision"], &["tvUnit"]),
    (&["piano"], &["piano"]),
    (&["cheminee", "cheminée", "fireplace"], &["fireplace"]),
    (&["poele", "poêle", "stove"], &["woodStove"]),
    (&["tapis", "rug"], &["rug"]),
    (&["plante", "plant"], &["plant"]),
    (&["ilot", "îlot", "island"], &["island"]),
    (&["plan de travail", "worktop", "paillasse"], &["worktop"]),
    (&["casier", "locker", "vestiaire"], &["locker", "lockers4"]),
    (&["classeur", "filing"], &["filingHigh", "filingLow"]),
    (&["comptoir", "accueil", "reception"], &["reception", "barCounter"]),
    (&["imprimante", "printer"], &["printer"]),
    (&["photocopieur", "copieur", "copier"], &["copier"]),
    (&["ordinateur", "computer"], &["computer"]),
    (&["meuble", "mobilier", "furniture"], &[]),
];

/// Words of what the furniture catalogue has no model for: such a block stays a symbol, it is not the nearest piece in size.
const NOT_FURNITURE: &[&str] = &["projecteur", "projector", "videoprojecteur", "vidéoprojecteur", "luminaire", "lampe", "lampadaire", "spot", "ecran de projection", "écran de projection"];

/// The models a furniture block's name allows (all of the catalogue for a generic « meuble »), `None` when it says nothing of furniture.
fn furniture_ids(name: &str) -> Option<Vec<&'static str>> {
    let n = name.to_lowercase();
    let (_, ids) = FURNITURE.iter().find(|(words, _)| says(&n, words))?;
    Some(if ids.is_empty() { cadcraft_doc::furniture_models().iter().map(|m| m.id).collect() } else { ids.to_vec() })
}

/// A sanitary block's name → the kind of fixture it is.
const SANITARY: &[(&[&str], &str)] = &[
    (&["urinoir", "urinal"], "urinal"),
    (&["lave-main", "lave main", "lave-mains", "handbasin"], "handBasin"),
    (&["double vasque", "doublebasin"], "doubleBasin"),
    (&["lavabo", "vasque", "washbasin", "basin"], "washbasin"),
    (&["douche", "shower", "receveur"], "shower"),
    (&["baignoire", "bath"], "bath"),
    (&["bidet"], "bidet"),
    (&["vidoir", "slop"], "slopSink"),
    (&["siphon", "floor drain", "avaloir"], "floorDrain"),
    (&["evier", "évier", "sink"], "sinkSingle"),
    (&["lave-linge", "lave linge", "machine a laver", "machine à laver", "washing"], "washingMachine"),
    (&["lave-vaisselle", "lave vaisselle", "dishwasher"], "dishwasher"),
    (&["chauffe-eau", "chauffe eau", "cumulus", "ballon", "water heater"], "waterHeater"),
    (&["robinet", "puisage", "tap"], "tap"),
    (&["wc pmr", "wc handicap", "toilet accessible"], "wcAccessible"),
    (&["wc au sol", "wc sol", "cuvette", "toilet"], "wcFloor"),
    (&["wc"], "wcWallHung"),
];

fn sanitary_kind(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    SANITARY.iter().find(|(words, _)| says(&n, words)).map(|(_, kind)| *kind)
}

// ---------------------------------------------------------------- the conversion

/// The names given each role, from the analysis.
#[derive(Default)]
struct Assign {
    layers: BTreeMap<String, Vec<String>>,
    blocks: BTreeMap<String, Vec<String>>,
    /// The layers and blocks whose name does not say what they hold: the swings on them that stand in a gap of a wall are doors.
    silent: Vec<String>,
    named_blocks: Vec<String>,
}

impl Assign {
    fn of(a: &Analysis, only: &[String], include_hidden: bool) -> Assign {
        let mut out = Assign::default();
        let wanted = |r: &str| only.is_empty() || only.iter().any(|o| o == r || r.starts_with("hvac:") && o == "hvac");
        for r in a.layers.iter().filter(|r| r.role != "none" && r.role != "ignore" && wanted(&r.role) && (include_hidden || !r.hidden || r.how == "chosen"))
        {
            out.layers.entry(r.role.clone()).or_default().push(r.name.clone());
        }
        out.silent = a.layers.iter().filter(|r| r.silent && (include_hidden || !r.hidden)).map(|r| r.name.clone()).collect();
        out.named_blocks = a.blocks.iter().filter(|b| b.role != "none" && b.role != "wall").map(|b| b.name.clone()).collect();
        for b in a.blocks.iter().filter(|b| b.role != "none" && b.role != "ignore" && wanted(&b.role)) {
            out.blocks.entry(b.role.clone()).or_default().push(b.name.clone());
        }
        out
    }
    fn layers_of(&self, role: &str) -> &[String] {
        self.layers.get(role).map_or(&[], Vec::as_slice)
    }
    fn blocks_of(&self, role: &str) -> &[String] {
        self.blocks.get(role).map_or(&[], Vec::as_slice)
    }
}

/// What one step made.
#[derive(Default)]
struct Done {
    made: usize,
    left: Left,
    notes: Vec<String>,
}

// Why something was left: the window translates these.
const NO_WALL: &str = "Doors or windows with no wall under them";
const NO_ROOM: &str = "Doors or windows that do not fit in their wall";
const NOTHING_MADE: &str = "Shapes nothing could be made of";
const SMALL_ROOF: &str = "Outlines too small to be the roof";
const NO_MODEL: &str = "Blocks or outlines that are no model of the catalogue";
const NOT_CLOSED: &str = "Rooms not closed by walls";
const LOOSE_LINES: &str = "Lines that are part of no duct or pipe";
const NOT_UNITS: &str = "Blocks on ventilation layers not converted";

/// Runs a command inside the conversion: its undo step is the conversion's, not its own.
fn exec(s: &mut Session, id: &str, params: &Value) -> Result<Value> {
    let kept = s.record_undo;
    s.record_undo = false;
    // The objects are made ByLayer whatever the drawing's current colour, so each shows in the colour its layer has when drawn in CADCraft.
    let colour = s.doc_mut().ok().map(|d| (d.header.vars.remove("CECOLOR"), d.header.vars.remove("CECOLOR_RGB")));
    let r = s.execute(id, params);
    if let (Some((a, b)), Ok(d)) = (colour, s.doc_mut()) {
        for (name, v) in [("CECOLOR", a), ("CECOLOR_RGB", b)] {
            if let Some(v) = v {
                d.header.set(name, v);
            }
        }
    }
    s.record_undo = kept;
    r
}

fn same(a: &str, names: &[String]) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(a))
}

fn units_mm(d: &Drawing) -> f64 {
    cadcraft_doc::WallUnits::of(d).mm_per_unit
}

/// The straight corners of a polyline, `None` when it has arcs.
fn straight_points(e: &Entity) -> Option<Vec<[f64; 2]>> {
    let EntityKind::LwPolyline(p) = &e.kind else { return None };
    p.vertices.iter().all(|v| v.bulge == 0.0).then(|| p.vertices.iter().map(|v| [v.p.x, v.p.y]).collect())
}

/// The objects of `layers` that are lines, or open or closed polylines: the points of each.
fn runs(d: &Drawing, layers: &[String]) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for e in d.model.iter().filter(|e| same(&e.common.layer, layers)) {
        match &e.kind {
            EntityKind::Line(l) => out.push(vec![[l.a.x, l.a.y], [l.b.x, l.b.y]]),
            EntityKind::LwPolyline(_) => out.extend(straight_points(e)),
            _ => {}
        }
    }
    out
}

/// `walls` holds the options of the wall step (and `furnitureModels`, the furniture step's): `styles`, `layerTypes`, `stack` (WALLCONVERT's).
fn step_walls(s: &mut Session, a: &Assign, walls: &Value, single: f64) -> Result<Done> {
    let mut params = json!({ "layers": a.layers_of("wall"), "single": single, "apply": true });
    for k in ["styles", "layerTypes", "stack", "combine", "height"] {
        if let Some(v) = walls.get(k).filter(|v| !v.is_null()) {
            params[k] = v.clone();
        }
    }
    let r = exec(s, "wallconvert", &params)?;
    let made = r["handles"].as_array().map_or(0, Vec::len);
    let mut done = Done { made, ..Done::default() };
    if made == 0 {
        done.notes.push("No pair of parallel lines faces another: nothing looks like a wall.".into());
    }
    Ok(done)
}

fn step_openings(s: &mut Session, a: &Assign, aside: bool) -> Result<Done> {
    // Doors and windows go on walls: with none in the drawing there is nothing to put them in.
    if !s.doc()?.model.iter().any(|e| cadcraft_doc::wall_of(e).is_some()) {
        let mut done = Done::default();
        done.notes.push("There is no wall in the drawing: convert the walls first, doors and windows are put on them.".into());
        return Ok(done);
    }
    let words = |defaults: &[&str], role: &str| -> Vec<String> {
        defaults.iter().map(|w| (*w).to_string()).chain(a.blocks_of(role).iter().cloned()).chain(a.layers_of(role).iter().cloned()).collect()
    };
    let r = exec(s, "openingconvert", &json!({ "doors": words(DOOR_WORDS, "door"), "windows": words(WINDOW_WORDS, "window"), "apply": true }))?;
    let created = r["created"].as_array().map_or(0, Vec::len);
    let mut done = Done { made: created, ..Done::default() };
    let mm = units_mm(s.doc()?);
    // A block the wall was too short for (the plan's walls stop at the doorway): the gap is closed and the opening put in again.
    let left: Vec<String> = r["skipped"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)).collect();
    for c in r["found"].as_array().into_iter().flatten().filter(|c| c["handle"].as_str().is_some_and(|h| left.iter().any(|l| l == h))) {
        let place = c["at"][0].as_f64().zip(c["at"][1].as_f64()).map(|(x, y)| Vec2::new(x, y));
        let (Some(x), Some(y), Some(w), Some(kind), Some(block)) = (c["at"][0].as_f64(), c["at"][1].as_f64(), c["width"].as_f64(), c["type"].as_str(), c["handle"].as_str())
        else {
            done.left.add(NO_WALL, place);
            continue;
        };
        // A door's box has its swing in it: its centre is beside the wall, the opening is on the wall's line.
        let wall = c["wall"].as_str().and_then(Handle::parse_hex);
        let path = s.doc()?.model.iter().find(|e| Some(e.handle) == wall).and_then(|e| wall_path(e));
        let at = path.map_or(Vec2::new(x, y), |p| wall_line_point(&[p], Vec2::new(x, y)));
        if !bridge_gap(s, at, w, wall) && c["inGap"] == json!(true) && s.doc()?.wall_under(at, 1e-6).is_none_or(|h| h.foot.dist(at) * mm > 1.0) {
            done.left.add(NO_WALL, place);
            continue;
        }
        let flips = json!({ "flipSide": c["flipSide"], "flipHand": c["flipHand"] });
        if add_opening(s, at, kind, w, &flips).is_ok() {
            done.made += 1;
            if let Some(h) = Handle::parse_hex(block) {
                set_aside(s, &[h])?;
            }
        } else {
            done.left.add(NO_ROOM, place);
        }
    }
    // Doors and windows drawn as lines (a swing arc, a few rectangles) are made from their shapes.
    // The walls are joined once, after every opening is in: joining them after each would take the whole drawing each time.
    s.defer_wall_joins = true;
    let lines = linework_openings(s, a);
    let swung = swing_doors(s, a, aside);
    s.defer_wall_joins = false;
    let space = s.space();
    s.doc_mut()?.cleanup_walls(&space).map_err(|e| EngineError::Other(e.to_string()))?;
    let (made, left, stroked) = lines?;
    let swung = swung?;
    done.made += made + swung;
    done.left.append(left);
    if swung > 0 {
        done.notes.push("Some doors were known by their swing alone, on a layer whose name does not say it.".into());
    }
    if made > 0 {
        done.notes.push("Doors and windows drawn as lines were made from their shapes: check the side each opens to.".into());
    }
    if stroked > 0 {
        done.notes.push("Windows drawn as lines were made in the gaps of the walls with the usual sill and height, which a plan does not give: check them.".into());
    }
    let windows = s.doc()?.model.iter().filter(|e| cadcraft_doc::opening_of(e).is_some_and(|o| o.kind == cadcraft_doc::OpeningKind::Window)).count();
    if windows == 0 && !a.layers_of("window").is_empty() {
        done.notes.push("The window layers hold no window that could be made: no gap of the walls has window lines across it.".into());
    }
    Ok(done)
}

/// The centre line of a wall, which keeps its path from the point it was inserted at; `None` for any other object.
fn wall_path(e: &cadcraft_doc::Entity) -> Option<Vec<Vec2>> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    Some(cadcraft_doc::wall_of(e)?.centreline().into_iter().map(|p| p + Vec2::new(i.insert.x, i.insert.y)).collect())
}

/// The nearest point of the centre line of a wall to `p`, and how far it is.
fn wall_nearest(walls: &[Vec<Vec2>], p: Vec2) -> (f64, Vec2) {
    walls
        .iter()
        .flat_map(|w| w.windows(2))
        .map(|seg| {
            let ab = seg[1] - seg[0];
            let t = if ab.dot(ab) > 0.0 { ((p - seg[0]).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
            let foot = seg[0] + ab * t;
            ((p - foot).len(), foot)
        })
        .fold((f64::INFINITY, p), |a, b| if b.0 < a.0 { b } else { a })
}

/// `p` set on the line of the nearest wall, even past its end: a window in a gap of the wall is on the line the gap is in.
fn wall_line_point(walls: &[Vec<Vec2>], p: Vec2) -> Vec2 {
    let (_, foot) = wall_nearest(walls, p);
    let seg = walls.iter().flat_map(|w| w.windows(2)).min_by(|x, y| {
        let d = |s: &[Vec2]| {
            let ab = s[1] - s[0];
            let t = if ab.dot(ab) > 0.0 { ((p - s[0]).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
            (p - (s[0] + ab * t)).len()
        };
        d(x).total_cmp(&d(y))
    });
    match seg {
        Some(s) if s[0].dist(s[1]) > 0.0 => {
            let dir = (s[1] - s[0]) / s[0].dist(s[1]);
            s[0] + dir * (p - s[0]).dot(dir)
        }
        _ => foot,
    }
}

fn wall_distance(walls: &[Vec<Vec2>], p: Vec2) -> f64 {
    wall_nearest(walls, p).0
}

/// The closed outlines of the window layers, grouped when they overlap (a frame and its glass): the corners of each group.
/// Sorted by their left side, so each is only compared with those it may reach.
fn grouped_outlines(d: &Drawing, layers: &[String]) -> Vec<Vec<Vec2>> {
    let shapes: Vec<(Vec2, Vec2, Vec<Vec2>)> = d
        .model
        .iter()
        .filter(|e| same(&e.common.layer, layers))
        .filter_map(|e| match &e.kind {
            EntityKind::LwPolyline(p) if p.closed && !p.vertices.is_empty() => {
                let pts: Vec<Vec2> = p.vertices.iter().map(|v| v.p).collect();
                let (lo, hi) = pts.iter().fold((pts[0], pts[0]), |(lo, hi), v| (Vec2::new(lo.x.min(v.x), lo.y.min(v.y)), Vec2::new(hi.x.max(v.x), hi.y.max(v.y))));
                Some((lo, hi, pts))
            }
            _ => None,
        })
        .take(MAX_MADE)
        .collect();
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    order.sort_by(|&a, &b| shapes[a].0.x.total_cmp(&shapes[b].0.x));
    let mut root: Vec<usize> = (0..shapes.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if shapes[j].0.x > shapes[i].1.x {
                break;
            }
            if shapes[i].0.y <= shapes[j].1.y && shapes[j].0.y <= shapes[i].1.y {
                let (a, b) = (find(&mut root, i), find(&mut root, j));
                root[a] = b;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<Vec2>> = BTreeMap::new();
    for (i, shape) in shapes.iter().enumerate() {
        let r = find(&mut root, i);
        groups.entry(r).or_default().extend(shape.2.iter().copied());
    }
    groups.into_values().collect()
}

/// A gap in a wall: two pieces of the same thickness that stop face to face on one line. `a` is the end of the first piece, `dir` the way
/// across the gap, `len` its width (drawing units), `thick` the walls' thickness (mm).
struct Gap {
    a: Vec2,
    dir: Vec2,
    len: f64,
    thick: f64,
}

/// The gaps of the walls: each end of a wall with the nearest end of another of the same thickness that faces it on its line, 0.3 to 4 m
/// away, with no wall across.
fn wall_gaps(d: &Drawing, mm: f64) -> Vec<Gap> {
    let mut ends: Vec<(Vec2, Vec2, f64)> = Vec::new();
    let mut segs: Vec<(Vec2, Vec2)> = Vec::new();
    for e in d.model.iter() {
        let (Some(path), Some(w)) = (wall_path(e), cadcraft_doc::wall_of(e)) else { continue };
        let n = path.len();
        if n < 2 {
            continue;
        }
        segs.extend(path.windows(2).map(|p| (p[0], p[1])));
        let t = w.style.thickness();
        ends.push((path[0], (path[0] - path[1]).normalized(), t));
        ends.push((path[n - 1], (path[n - 1] - path[n - 2]).normalized(), t));
    }
    let mut pairs = std::collections::BTreeSet::new();
    let mut gaps = Vec::new();
    for (i, &(p, u, t)) in ends.iter().enumerate() {
        let tol = (t * 0.3).max(20.0) / mm;
        let best = ends
            .iter()
            .enumerate()
            .filter(|(j, (_, v, tq))| *j != i && (tq - t).abs() <= 0.1 * t.max(*tq) + 1.0 && v.dot(u) < -0.99)
            .filter_map(|(j, (q, ..))| {
                let along = (*q - p).dot(u);
                ((300.0..=4000.0).contains(&(along * mm)) && (*q - p).cross(u).abs() <= tol).then_some((j, along))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1));
        let Some((j, len)) = best else { continue };
        let mid = p + u * (len / 2.0);
        if !pairs.insert((i.min(j), i.max(j))) || segs.iter().any(|(a, b)| super::roof::dist_to_segment(mid, *a, *b) * mm < t / 2.0) {
            continue;
        }
        gaps.push(Gap { a: p, dir: u, len, thick: t });
    }
    gaps
}

/// The strokes of `layers`: lines, polyline sides and arcs (as chords, with the arc they come from).
fn strokes(d: &Drawing, layers: &[String]) -> Vec<(Vec2, Vec2, Option<usize>)> {
    let mut out = Vec::new();
    for (n, e) in d.model.iter().enumerate().filter(|(_, e)| same(&e.common.layer, layers)) {
        match &e.kind {
            EntityKind::Line(l) => out.push((Vec2::new(l.a.x, l.a.y), Vec2::new(l.b.x, l.b.y), None)),
            EntityKind::LwPolyline(p) => {
                let pts: Vec<Vec2> = p.vertices.iter().map(|v| v.p).collect();
                out.extend(pts.windows(2).map(|w| (w[0], w[1], None)));
                if p.closed && pts.len() > 2 {
                    out.push((pts[pts.len() - 1], pts[0], None));
                }
            }
            EntityKind::Arc(c) => {
                let c0 = Vec2::new(c.center.x, c.center.y);
                let sweep = (c.end - c.start).rem_euclid(std::f64::consts::TAU);
                let at = |k: f64| c0 + Vec2::from_angle(c.start + sweep * k / 8.0) * c.radius;
                out.extend((0..8).map(|k| (at(k as f64), at(k as f64 + 1.0), Some(n))));
            }
            _ => {}
        }
    }
    out
}

/// For each gap, the gap of its bay that takes the window: gaps side by side across a wall drawn as several layers (parallel, overlapping along
/// the wall, at most an air gap of 150 mm between their faces, or one on the other where a wall is drawn twice) are one bay, whose window goes
/// in the thickest layer (then the widest gap). Each bay starts from one of its gaps, the thickest first, and takes the gaps of the other
/// layers it overlaps: two gaps of one layer that do not overlap stay two bays, even when a wider gap of another layer faces both.
fn layered_bays(gaps: &[Gap], with_windows: &[usize], mm: f64) -> Vec<usize> {
    let mut ids: Vec<usize> = with_windows.to_vec();
    ids.sort_unstable();
    ids.dedup();
    ids.sort_by(|&i, &j| (gaps[j].thick, gaps[j].len).partial_cmp(&(gaps[i].thick, gaps[i].len)).unwrap_or(std::cmp::Ordering::Equal).then(i.cmp(&j)));
    let same_bay = |a: &Gap, b: &Gap| {
        if a.dir.dot(b.dir).abs() < 0.99 {
            return false;
        }
        let normal = Vec2::new(-a.dir.y, a.dir.x);
        let apart = (b.a + b.dir * (b.len / 2.0) - a.a).dot(normal).abs() * mm;
        let (u0, u1) = ((b.a - a.a).dot(a.dir), (b.a + b.dir * b.len - a.a).dot(a.dir));
        let overlap = (u0.max(u1).min(a.len) - u0.min(u1).max(0.0)).max(0.0);
        apart <= (a.thick + b.thick) / 2.0 + 150.0 && overlap >= 0.5 * a.len.min(b.len)
    };
    let mut main: Vec<usize> = (0..gaps.len()).collect();
    let mut taken = vec![false; gaps.len()];
    for (k, &i) in ids.iter().enumerate() {
        if taken[i] {
            continue;
        }
        taken[i] = true;
        for &j in &ids[k + 1..] {
            if !taken[j] && same_bay(&gaps[i], &gaps[j]) {
                taken[j] = true;
                main[j] = i;
            }
        }
    }
    main
}

/// Windows drawn as lines in the gaps of the walls: for each gap the window strokes that cross it, as (centre, width mm, style). Strokes
/// covering under half the gap leave it a passage; strokes in two runs apart (a pier the walls do not show) make two windows.
fn gap_windows(gaps: &[Gap], strokes: &[(Vec2, Vec2, Option<usize>)], mm: f64) -> Vec<(usize, Vec2, f64, &'static str)> {
    // A grid of 1 m cells, so a gap looks only at the strokes near it.
    let cell = 1000.0 / mm;
    let key = |p: Vec2| ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, (a, b, _)) in strokes.iter().enumerate() {
        // A stroke longer than 20 m is no part of a window.
        if a.dist(*b) * mm > 20_000.0 {
            continue;
        }
        let (k0, k1) = (key(Vec2::new(a.x.min(b.x), a.y.min(b.y))), key(Vec2::new(a.x.max(b.x), a.y.max(b.y))));
        for x in k0.0..=k1.0 {
            for y in k0.1..=k1.1 {
                grid.entry((x, y)).or_default().push(i);
            }
        }
    }
    let mut out = Vec::new();
    for (g, gap) in gaps.iter().enumerate() {
        let half = (gap.thick / 2.0 + 50.0) / mm;
        let b = gap.a + gap.dir * gap.len;
        let normal = Vec2::new(-gap.dir.y, gap.dir.x);
        let (k0, k1) = (key(Vec2::new(gap.a.x.min(b.x) - half, gap.a.y.min(b.y) - half)), key(Vec2::new(gap.a.x.max(b.x) + half, gap.a.y.max(b.y) + half)));
        let mut near: Vec<usize> = (k0.0..=k1.0).flat_map(|x| (k0.1..=k1.1).map(move |y| (x, y))).filter_map(|k| grid.get(&k)).flatten().copied().collect();
        near.sort_unstable();
        near.dedup();
        let mut spans: Vec<(f64, f64)> = Vec::new();
        let mut arcs = std::collections::BTreeSet::new();
        for i in near {
            let (p, q, arc) = strokes[i];
            let (ua, va, ub, vb) = ((p - gap.a).dot(gap.dir), (p - gap.a).dot(normal), (q - gap.a).dot(gap.dir), (q - gap.a).dot(normal));
            // The part of the stroke within the wall's thickness.
            let (t0, t1) = if (vb - va).abs() < 1e-12 {
                if va.abs() > half { continue } else { (0.0, 1.0) }
            } else {
                let (x, y) = ((-half - va) / (vb - va), (half - va) / (vb - va));
                (x.min(y).max(0.0), x.max(y).min(1.0))
            };
            if t0 > t1 {
                continue;
            }
            let (s0, s1) = (ua + (ub - ua) * t0, ua + (ub - ua) * t1);
            let (lo, hi) = (s0.min(s1).max(0.0), s0.max(s1).min(gap.len));
            if hi > lo {
                spans.push((lo, hi));
                if let Some(a) = arc {
                    arcs.insert(a);
                }
            }
        }
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut runs: Vec<(f64, f64)> = Vec::new();
        for (lo, hi) in spans {
            match runs.last_mut() {
                Some(r) if lo <= r.1 + 60.0 / mm => r.1 = r.1.max(hi),
                _ => runs.push((lo, hi)),
            }
        }
        runs.retain(|r| (r.1 - r.0) * mm >= 300.0);
        if runs.iter().map(|r| r.1 - r.0).sum::<f64>() < gap.len * 0.5 {
            continue;
        }
        let style = match arcs.len() {
            0 => "standard",
            1 => "casement",
            _ => "doubleCasement",
        };
        if runs.len() == 1 {
            out.push((g, gap.a + gap.dir * (gap.len / 2.0), gap.len * mm, style));
        } else {
            out.extend(runs.iter().map(|r| (g, gap.a + gap.dir * ((r.0 + r.1) / 2.0), (r.1 - r.0) * mm, style)));
        }
    }
    out
}

/// Doors from the swing arcs of the door layers, windows from the grouped rectangles of the window layers, each put on the wall it touches.
/// Returns how many were made, how many were left (no wall near) and how many of the made are windows found in a gap of the walls.
fn linework_openings(s: &mut Session, a: &Assign) -> Result<(usize, Left, usize)> {
    let (door_layers, window_layers) = (a.layers_of("door").to_vec(), a.layers_of("window").to_vec());
    if door_layers.is_empty() && window_layers.is_empty() {
        return Ok((0, Left::default(), 0));
    }
    let d = s.doc()?;
    let mm = units_mm(d);
    let near = 450.0 / mm;
    let walls: Vec<Vec<Vec2>> = d.model.iter().filter_map(|e| wall_path(e)).collect();
    if walls.is_empty() {
        return Ok((0, Left::default(), 0));
    }
    let mut todo: Vec<(&str, Vec2, f64)> = Vec::new();
    for e in d.model.iter() {
        if let (EntityKind::Arc(c), true) = (&e.kind, same(&e.common.layer, &door_layers)) {
            let c0 = Vec2::new(c.center.x, c.center.y);
            // The leaf is on the wall in one of its two positions: the end of the arc on the wall's side is where it closes.
            let ends = [c.start, c.end].map(|t| c0 + Vec2::from_angle(t) * c.radius);
            let mids = ends.map(|p| (c0 + p) / 2.0);
            let (best, dist) = mids.into_iter().map(|m| (m, wall_distance(&walls, m))).min_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((c0, f64::INFINITY));
            todo.push(if dist <= 1.3 * near { ("door", wall_line_point(&walls, best), c.radius * mm) } else { ("door", best, -1.0) });
        }
    }
    // A door drawn as its leaf alone, a thin rectangle: as wide as the leaf is long, unless a swing arc already gave that door.
    for e in d.model.iter().filter(|e| same(&e.common.layer, &door_layers)) {
        let EntityKind::LwPolyline(pl) = &e.kind else { continue };
        if !pl.closed || pl.vertices.len() < 3 {
            continue;
        }
        let (lo, hi) = pl.vertices.iter().fold((pl.vertices[0].p, pl.vertices[0].p), |(lo, hi), v| {
            (Vec2::new(lo.x.min(v.p.x), lo.y.min(v.p.y)), Vec2::new(hi.x.max(v.p.x), hi.y.max(v.p.y)))
        });
        let (long, short) = ((hi.x - lo.x).max(hi.y - lo.y) * mm, (hi.x - lo.x).min(hi.y - lo.y) * mm);
        let centre = (lo + hi) / 2.0;
        if !(500.0..=1500.0).contains(&long) || short > 200.0 || todo.iter().any(|(k, at, _)| *k == "door" && at.dist(centre) * mm < 600.0) {
            continue;
        }
        let on = wall_distance(&walls, centre) <= 1.3 * near;
        todo.push(if on { ("door", wall_line_point(&walls, centre), long) } else { ("door", centre, -1.0) });
    }
    // Windows drawn as closed outlines on a wall that runs through them; those in a gap are made from the gap below.
    let gaps = wall_gaps(d, mm);
    let in_gap = |p: Vec2| gaps.iter().any(|g| {
        let along = (p - g.a).dot(g.dir);
        along >= 0.0 && along <= g.len && (p - g.a).cross(g.dir).abs() * mm <= g.thick / 2.0 + 100.0
    });
    for pts in grouped_outlines(d, &window_layers) {
        let centre = pts.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + *p) / pts.len() as f64;
        if in_gap(centre) {
            continue;
        }
        // Measured along the wall, so a wall askew on the page is measured right.
        let (_, foot) = wall_nearest(&walls, centre);
        let dir = walls.iter().flat_map(|w| w.windows(2)).find(|s| super::roof::dist_to_segment(foot, s[0], s[1]) < 1e-9).map_or(Vec2::new(1.0, 0.0), |s| (s[1] - s[0]).normalized());
        let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(dir)), hi.max(p.dot(dir))));
        let long = (hi - lo) * mm;
        if long < 300.0 {
            continue;
        }
        let on = (300.0..=4000.0).contains(&long) && wall_distance(&walls, centre) <= 2.0 * near;
        todo.push(if on { ("window", wall_line_point(&walls, centre), long) } else { ("window", centre, -1.0) });
    }
    let (mut made, mut left) = (0, Left::default());
    for (kind, at, width) in todo.into_iter().take(MAX_MADE) {
        if width < 0.0 {
            left.add(NO_WALL, Some(at));
            continue;
        }
        let place = |s: &mut Session| add_opening(s, at, kind, width, &json!({}));
        // A plan's wall lines stop at a doorway: the wall has a gap there, closed with a piece of wall before the opening is put in it.
        // The gap is closed first, so the opening sits in a whole wall and the wall runs through it.
        bridge_gap(s, at, width, None);
        let placed = place(s);
        if placed.is_ok() {
            made += 1;
        } else {
            left.add(NO_ROOM, Some(at));
        }
    }
    // Windows drawn as lines in the gaps the wall lines leave (the doors are in theirs by now).
    let d = s.doc()?;
    let gaps = wall_gaps(d, mm);
    let mut found = gap_windows(&gaps, &strokes(d, &window_layers), mm);
    // A wall drawn as several layers side by side has a gap in each: one window in the thickest, an opening without frame in the others.
    let main = layered_bays(&gaps, &found.iter().map(|w| w.0).collect::<Vec<_>>(), mm);
    // Every gap is closed first, in the order found: closing one after the window of the layer beside it would take that window's new piece of
    // wall for the nearest wall and leave the gap open.
    let mut bridged = std::collections::BTreeSet::new();
    for &(g, ..) in found.iter().take(MAX_MADE) {
        if bridged.insert(g) {
            bridge_gap(s, gaps[g].a + gaps[g].dir * (gaps[g].len / 2.0), gaps[g].len * mm, None);
        }
    }
    found.sort_by_key(|w| main[w.0] != w.0);
    // The sill and the height of each bay's window, once one is placed: the other gaps of the bay get an opening without frame of the same.
    let mut sizes: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    let mut stroked = 0;
    for (g, at, width, style) in found.into_iter().take(MAX_MADE) {
        let placed = match sizes.get(&main[g]) {
            Some((sill, height)) if main[g] != g => add_opening(s, at, "bay", width, &json!({ "sill": sill, "height": height })),
            _ => add_opening(s, at, "window", width, &json!({ "style": style })),
        };
        if let Ok(v) = &placed
            && !sizes.contains_key(&main[g])
            && let Some(o) = v["handle"].as_str().and_then(Handle::parse_hex).and_then(|h| s.doc().ok()?.entity(h).and_then(|e| cadcraft_doc::opening_of(e)))
        {
            sizes.insert(main[g], (o.sill_mm, o.height_mm));
        }
        if placed.is_ok() {
            made += 1;
            stroked += 1;
        } else {
            left.add(NO_ROOM, Some(at));
        }
    }
    Ok((made, left, stroked))
}

/// Doors from the swings that stand in a gap of a wall, on the layers and in the blocks whose name does not say that they are doors. The gap is
/// closed with a piece of the wall that ends at it, and the door hinged as drawn. Returns how many were made.
fn swing_doors(s: &mut Session, a: &Assign, aside: bool) -> Result<usize> {
    use super::planswings::{WallEnd, doorway, swings};
    let mm = units_mm(s.doc()?);
    let found = swings(s.doc()?, mm, &|l| same(l, &a.silent), &|b| !same(&block_name(b), &a.named_blocks));
    let (mut made, mut used) = (0, Vec::new());
    let (mut ends, mut segs) = (Vec::new(), Vec::new());
    if !found.is_empty() {
        for e in s.doc()?.model.iter() {
            let (Some(path), Some(w)) = (wall_path(e), cadcraft_doc::wall_of(e)) else { continue };
            let thick = w.style.thickness();
            segs.extend(path.windows(2).map(|p| (p[0], p[1], thick)));
            if let ([a, b, ..], [.., y, z]) = (path.as_slice(), path.as_slice()) {
                for (at, from) in [(*a, *b), (*z, *y)] {
                    ends.push(WallEnd { at, out: (at - from).normalized(), thick, style: w.style.name.clone(), height: w.height });
                }
            }
        }
    }
    for swing in found.iter().take(MAX_MADE) {
        let Some(door) = doorway(swing, &found, &ends, &segs, mm) else { continue };
        let end = &ends[door.wall];
        // The other leaf of a double door already closed this gap.
        if segs.iter().any(|(a, b, t)| super::roof::dist_to_segment(door.at, *a, *b) * mm < t / 2.0) {
            continue;
        }
        let piece = json!({ "points": [[end.at.x, end.at.y], [door.to.x, door.to.y]], "style": end.style, "height": end.height, "justification": "center" });
        if exec(s, "walladd", &piece).is_err() {
            continue;
        }
        segs.push((end.at, door.to, end.thick));
        let kind = if door.double { "doubleDoor" } else { "door" };
        let hung = hung_as(s.doc()?, swing, door.at);
        if add_opening(s, door.at, kind, door.width * mm, &hung).is_ok() {
            made += 1;
            used.push(swing.source);
        }
    }
    if aside {
        // Only what is a door and nothing else goes: the arc itself, not a block that holds more.
        let d = s.doc()?;
        used.retain(|h| d.entity(*h).is_some_and(|e| matches!(e.kind, EntityKind::Arc(_))));
        set_aside(s, &used)?;
    }
    Ok(made)
}

/// The side of the wall at `at` that `swing` opens to and the end it is hinged at, as OPENINGADD takes them.
fn hung_as(d: &Drawing, swing: &super::planswings::Swing, at: Vec2) -> Value {
    let Some(hit) = d.wall_under(at, 1e-6) else { return json!({}) };
    let dir = Vec2::from_angle(hit.angle);
    json!({ "flipSide": dir.cross(swing.tip - swing.hinge) < 0.0, "flipHand": (swing.hinge - at).dot(dir) > 0.0 })
}

/// An opening made further than this from where it is drawn, mm, would be wrong: it is left.
const MOVED_MM: f64 = 100.0;

/// How far along its wall an opening of `width` mm asked at `at` would be put, mm: the wall must hold the whole of it.
fn moved_by(d: &Drawing, at: Vec2, width: f64) -> f64 {
    let mm = units_mm(d);
    let Some(hit) = d.wall_under(at, 1000.0 / mm) else { return 0.0 };
    let (half, (lo, hi)) = (width / mm / 2.0, hit.room());
    let put = hit.along.clamp(half + lo, (hi - half).max(half + lo));
    // (measured from the point asked: past the end of the wall, its foot is the end itself)
    let (centre, angle) = hit.at(put);
    (centre - at).dot(Vec2::from_angle(angle)).abs() * mm
}

/// An opening of `kind` at `at`, as wide as `width` mm when the wall is long enough, else as wide as fits (a plan's door is often drawn wider
/// than the gap its walls leave).
fn add_opening(s: &mut Session, at: Vec2, kind: &str, width: f64, extra: &Value) -> Result<Value> {
    let mut last = None;
    for factor in [1.0, 0.9, 0.8, 0.7, 0.6] {
        // On a wall too short on that side it would be moved along it: a narrower one may stay in place.
        if matches!(kind, "window" | "bay") && s.doc().is_ok_and(|d| moved_by(d, at, width * factor) > MOVED_MM) {
            last = Some(EngineError::Other("The opening does not fit where it is drawn.".into()));
            if width * factor * 0.9 < 500.0 {
                break;
            }
            continue;
        }
        let mut p = json!({ "at": [at.x, at.y], "type": kind, "width": (width * factor).round() });
        if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        match exec(s, "openingadd", &p) {
            Ok(v) => return Ok(v),
            Err(e) if e.to_string().contains("wider than") && width * factor * 0.9 >= 500.0 => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| EngineError::Other("The opening does not fit.".into())))
}

/// Closes the gap of `wall` (the nearest one when it is not known) at `at`: a piece of wall of the style of that wall between the ends that face each other across it, when
/// they are not further apart than 4 m and the gap is at least 0.8 × `width` mm wide. Returns whether a piece was made.
fn bridge_gap(s: &mut Session, at: Vec2, width_mm: f64, wall: Option<Handle>) -> bool {
    let Ok(d) = s.doc() else { return false };
    let mm = units_mm(d);
    // The pieces of wall with the way they run, their style and height, from the point each was inserted at.
    let mut segs: Vec<(Vec2, Vec2, String, f64, f64)> = Vec::new();
    // Those of `wall`.
    let mut known = 0..0;
    for e in d.model.iter() {
        if let (EntityKind::Insert(i), Some(w)) = (&e.kind, cadcraft_doc::wall_of(e)) {
            let o = Vec2::new(i.insert.x, i.insert.y);
            let line: Vec<Vec2> = w.centreline().into_iter().map(|p| p + o).collect();
            let from = segs.len();
            for pair in line.windows(2) {
                segs.push((pair[0], pair[1], w.style.name.clone(), w.height, w.style.thickness()));
            }
            if Some(e.handle) == wall {
                known = from..segs.len();
            }
        }
    }
    let Some((a, b, _, _, thick)) = segs
        .get(known)
        .filter(|k| !k.is_empty())
        .unwrap_or(&segs)
        .iter()
        .min_by(|x, y| wall_distance(&[vec![x.0, x.1]], at).total_cmp(&wall_distance(&[vec![y.0, y.1]], at)))
        .cloned()
    else {
        return false;
    };
    let dir = (b - a) / a.dist(b).max(1e-12);
    let normal = Vec2::new(-dir.y, dir.x);
    let (reach, tol) = (3000.0 / mm, (thick * 0.6).max(30.0) / mm);
    // The ends of the walls on the line of this one, before and after `at`.
    let mut before: Option<f64> = None;
    let mut after: Option<f64> = None;
    // The walls that end at the gap: the bridge is of the thickest, the likeliest to be the wall of the line.
    let mut ending: Vec<(f64, usize)> = Vec::new();
    for (i, (p, q, ..)) in segs.iter().enumerate() {
        for end in [*p, *q] {
            let (along, off) = ((end - at).dot(dir), (end - at).dot(normal));
            if off.abs() > tol || along.abs() > reach {
                continue;
            }
            // A partition that ends against the window itself does not bound its gap.
            if (*q - *p).cross(dir).abs() > 0.03 * p.dist(*q) && along.abs() * mm < width_mm * 0.4 {
                continue;
            }
            ending.push((along, i));
            if along <= 0.0 && before.is_none_or(|x| along > x) {
                before = Some(along);
            }
            if along >= 0.0 && after.is_none_or(|x| along < x) {
                after = Some(along);
            }
        }
    }
    // A wall already runs through `at`: no gap.
    let covered = segs.iter().any(|(p, q, ..)| {
        let (u, v) = ((*p - at).dot(dir), (*q - at).dot(dir));
        (p.dist(*q) > 0.0) && (*p - at).dot(normal).abs() <= tol && (*q - at).dot(normal).abs() <= tol && u.min(v) < -1e-9 && u.max(v) > 1e-9
    });
    if covered {
        return false;
    }
    let (Some(lo), Some(hi)) = (before, after) else { return false };
    if (hi - lo) * mm < width_mm * 0.8 || (hi - lo) * mm > 4000.0 {
        return false;
    }
    // The walls that end at the gap give the line, the style and the height of the piece: the thickest.
    let Some(base) = ending
        .iter()
        .filter(|(along, _)| (*along - lo).abs() < 1e-9 || (*along - hi).abs() < 1e-9)
        .map(|(_, i)| &segs[*i])
        .max_by(|x, y| x.4.total_cmp(&y.4))
    else {
        return false;
    };
    let (style, height) = (base.2.clone(), base.3);
    // The foot of `at` on that line.
    let on = at - normal * (at - base.0).dot(normal);
    let (p1, p2) = (on + dir * lo, on + dir * hi);
    exec(s, "walladd", &json!({ "points": [[p1.x, p1.y], [p2.x, p2.y]], "style": style, "height": height, "justification": "center" })).is_ok()
}

fn step_runs(s: &mut Session, a: &Assign, role: &str, command: &str, note: &str) -> Result<Done> {
    let mut done = Done::default();
    for points in runs(s.doc()?, a.layers_of(role)).into_iter().take(MAX_MADE) {
        let first = points.first().map(|p| Vec2::new(p[0], p[1]));
        match exec(s, command, &json!({ "points": points })) {
            Ok(_) => done.made += 1,
            Err(_) => done.left.add(NOTHING_MADE, first),
        }
    }
    if done.made > 0 {
        done.notes.push(note.into());
    }
    Ok(done)
}

/// The area of a closed polygon.
fn polygon_area(v: &[Vec2]) -> f64 {
    (0..v.len()).map(|i| v[i].x * v[(i + 1) % v.len()].y - v[(i + 1) % v.len()].x * v[i].y).sum::<f64>().abs() / 2.0
}

/// An outline to make a slab, a ceiling or a roof from: a closed polyline of the drawing, or points traced from what the layer holds.
enum Outline {
    Handle(Handle),
    Points(Vec<Vec2>),
}

/// The convex hull of `pts` (counter-clockwise).
fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).cross(b - o);
    let mut out: Vec<Vec2> = Vec::new();
    for pass in 0..2 {
        let start = out.len();
        for &p in &pts {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0.0 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        if pass == 0 {
            pts.reverse();
        }
    }
    out
}

/// The outlines of `layers`: their closed polylines; else the loops of their hatches (a slab drawn as a hatched area); else, for what is drawn
/// with lines and open polylines (a roof: its outline and its ridge), the convex hull of all of it. A roof drawn with faces (its pitches) is one
/// outline around all of them (`one_piece`); hatches win over faces when a layer has both.
fn outlines(d: &Drawing, layers: &[String], one_piece: bool) -> Vec<Outline> {
    let on: Vec<&Entity> = d.model.iter().filter(|e| same(&e.common.layer, layers)).map(AsRef::as_ref).collect();
    let closed: Vec<Outline> =
        on.iter().filter(|e| matches!(&e.kind, EntityKind::LwPolyline(p) if p.closed)).map(|e| Outline::Handle(e.handle)).collect();
    if !closed.is_empty() {
        return closed;
    }
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let tol = super::hatch::outline_tol(ext);
    let one_m2 = (1000.0 / units_mm(d)).powi(2);
    let mut out: Vec<Outline> = Vec::new();
    let mut seen: Vec<(i64, i64, i64)> = Vec::new();
    // Hatched areas, and areas drawn as 3D faces or solids (a roof pitch, a filled slab).
    let faces = |e: &Entity| -> Vec<Vec<Vec2>> {
        match &e.kind {
            EntityKind::Face3d(f) => vec![f.corners.iter().map(|c| c.xy()).collect()],
            EntityKind::Solid(f) => vec![[f.corners[0], f.corners[1], f.corners[3], f.corners[2]].iter().map(|c| c.xy()).collect()],
            _ => Vec::new(),
        }
    };
    let hatched = on.iter().any(|e| matches!(e.kind, EntityKind::Hatch(_)));
    let mut face_points: Vec<Vec2> = Vec::new();
    for e in on.iter().filter(|e| matches!(e.kind, EntityKind::Hatch(_) | EntityKind::Face3d(_) | EntityKind::Solid(_))) {
        if hatched != matches!(e.kind, EntityKind::Hatch(_)) {
            continue;
        }
        let polys: Vec<Vec<Vec2>> = match &e.kind {
            // The outer loops of a hatch (all of them when none says it is the outer one).
            EntityKind::Hatch(h) => {
                let any_outer = h.loops.iter().any(|l| l.outer);
                h.loops.iter().filter(|l| l.outer || !any_outer).map(|l| l.vertices.iter().map(|v| v.p).collect()).collect()
            }
            _ => faces(e),
        };
        for mut pl in polys {
            pl.dedup_by(|a, b| a.dist(*b) < 1e-9);
            if pl.len() > 3 && pl.first().zip(pl.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9) {
                pl.pop();
            }
            if pl.len() < 3 {
                continue;
            }
            let area = pl.iter().zip(pl.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0;
            let key = ((area * 100.0).round() as i64, (pl[0].x * 100.0).round() as i64, (pl[0].y * 100.0).round() as i64);
            if area >= one_m2 && !seen.contains(&key) {
                seen.push(key);
                if one_piece && !hatched {
                    face_points.extend(pl);
                } else {
                    out.push(Outline::Points(pl));
                }
            }
        }
    }
    if face_points.len() >= 3 {
        let h = hull(face_points);
        if h.len() >= 3 {
            out.push(Outline::Points(h));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let pts: Vec<Vec2> = on
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Line(_) | EntityKind::LwPolyline(_)))
        .flat_map(|e| super::hatch::object_polys(d, e, tol, ext))
        .flatten()
        .collect();
    let h = hull(pts);
    if h.len() >= 3 { vec![Outline::Points(h)] } else { Vec::new() }
}

fn step_outlines(s: &mut Session, a: &Assign, role: &str, command: &str, extra: &Value, note: &str) -> Result<Done> {
    let mut done = Done::default();
    let ext = s.doc()?.extents(&cadcraft_doc::Space::Model);
    let drawing_area = (ext.max.x - ext.min.x) * (ext.max.y - ext.min.y);
    for o in outlines(s.doc()?, a.layers_of(role), role == "roof").into_iter().take(MAX_MADE) {
        // A roof much smaller than the drawing is a canopy or a detail drawn on the roof layer, not the roof of the building.
        let corners = match &o {
            Outline::Points(v) => v.clone(),
            Outline::Handle(h) => match s.doc()?.entity(*h).map(|e| &e.kind) {
                Some(EntityKind::LwPolyline(p)) => p.vertices.iter().map(|v| v.p).collect(),
                _ => Vec::new(),
            },
        };
        let first = corners.first().copied();
        if role == "roof" && !corners.is_empty() && polygon_area(&corners) < drawing_area * 0.02 {
            done.left.add(SMALL_ROOF, first);
            let note = "A very small outline on the roof layer was not made a roof: draw a canopy in Edit Roof if it is one.";
            if !done.notes.iter().any(|n| n == note) {
                done.notes.push(note.into());
            }
            continue;
        }
        let mut p = match o {
            Outline::Handle(h) => json!({ "handle": h.hex() }),
            Outline::Points(v) => json!({ "points": v.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>() }),
        };
        if let (Some(o), Some(x)) = (p.as_object_mut(), extra.as_object()) {
            o.extend(x.clone());
        }
        match exec(s, command, &p) {
            Ok(_) => done.made += 1,
            Err(_) => done.left.add(NOTHING_MADE, first),
        }
    }
    if done.made > 0 {
        done.notes.push(note.into());
    }
    Ok(done)
}

/// Where the columns are: the centre of each circle, of each block of a column, of each small closed outline.
fn column_centres(d: &Drawing, layers: &[String], blocks: &[String]) -> Vec<[f64; 2]> {
    let small = 1500.0 / units_mm(d);
    let mut out = Vec::new();
    for e in d.model.iter() {
        let on_layer = same(&e.common.layer, layers);
        match &e.kind {
            EntityKind::Circle(c) if on_layer => out.push([c.center.x, c.center.y]),
            EntityKind::Insert(i) if same(&block_name(&i.block), blocks) => out.extend(d.block_box(e).map(|b| [b.centre.x, b.centre.y])),
            EntityKind::LwPolyline(p) if on_layer && p.closed => {
                let (lo, hi) = p.vertices.iter().fold((p.vertices[0].p, p.vertices[0].p), |(lo, hi), v| {
                    (Vec2::new(lo.x.min(v.p.x), lo.y.min(v.p.y)), Vec2::new(hi.x.max(v.p.x), hi.y.max(v.p.y)))
                });
                if hi.x - lo.x <= small && hi.y - lo.y <= small {
                    out.push([(lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0]);
                }
            }
            EntityKind::Hatch(_) | EntityKind::Solid(_) | EntityKind::Face3d(_) if on_layer => {
                let ext = d.extents(&cadcraft_doc::Space::Model);
                let pts: Vec<Vec2> = super::hatch::object_polys(d, e, super::hatch::outline_tol(ext), ext).into_iter().flatten().collect();
                if let Some(c) = small_centre(&pts, small) {
                    out.push(c);
                }
            }
            _ => {}
        }
    }
    // Lines and open polylines that join into a small shape (a square drawn with four lines).
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let tol = super::hatch::outline_tol(ext);
    let segs: Vec<(Vec2, Vec2)> = d
        .model
        .iter()
        .filter(|e| same(&e.common.layer, layers) && matches!(e.kind, EntityKind::Line(_) | EntityKind::LwPolyline(_)))
        .flat_map(|e| super::hatch::object_polys(d, e, tol, ext))
        .flat_map(|pl| pl.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
        .collect();
    let mut group: Vec<usize> = (0..segs.len()).collect();
    fn find(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i];
        }
        i
    }
    let near = small / 1500.0 * 5.0;
    for (i, si) in segs.iter().enumerate() {
        for (j, sj) in segs.iter().enumerate().skip(i + 1) {
            let touch = [si.0, si.1].iter().any(|p| [sj.0, sj.1].iter().any(|q| p.dist(*q) <= near));
            if touch {
                let (a, b) = (find(&mut group, i), find(&mut group, j));
                group[a] = b;
            }
        }
    }
    let mut clusters: BTreeMap<usize, Vec<Vec2>> = BTreeMap::new();
    for (i, si) in segs.iter().enumerate() {
        let r = find(&mut group, i);
        clusters.entry(r).or_default().extend([si.0, si.1]);
    }
    for pts in clusters.values() {
        // A closed polyline was counted above; a cluster is a shape of at least three sides.
        if pts.len() >= 6
            && let Some(c) = small_centre(pts, small)
        {
            out.push(c);
        }
    }
    out
}

/// The centre of the box around `pts` when it is no bigger than `small` on a side.
fn small_centre(pts: &[Vec2], small: f64) -> Option<[f64; 2]> {
    let first = *pts.first()?;
    let (lo, hi) = pts.iter().fold((first, first), |(lo, hi), p| (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y))));
    (hi.x - lo.x <= small && hi.y - lo.y <= small && hi.x - lo.x > 0.0 && hi.y - lo.y > 0.0).then(|| [(lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0])
}

fn step_columns(s: &mut Session, a: &Assign) -> Result<Done> {
    let at = column_centres(s.doc()?, a.layers_of("column"), a.blocks_of("column"));
    let mut done = Done::default();
    if at.is_empty() {
        done.notes.push("No circle, small outline or block to make a column from.".into());
        return Ok(done);
    }
    let n = at.len().min(MAX_MADE);
    let r = exec(s, "columnadd", &json!({ "points": at[..n] }))?;
    done.made = r["handles"].as_array().map_or(n, Vec::len);
    done.notes.push("The columns have the default section: give each its own in Edit Structure.".into());
    Ok(done)
}

/// The nearest model in size among `ids`, and whether the block is turned a quarter to fit it.
fn nearest_model(ids: &[&'static str], w: f64, d: f64) -> Option<(&'static str, bool)> {
    let cost = |m: &cadcraft_doc::FurnitureModel, w: f64, d: f64| (m.width_mm - w).abs() + (m.depth_mm - d).abs();
    ids.iter()
        .filter_map(|id| cadcraft_doc::furniture_model(id))
        .flat_map(|m| [(m, false, cost(m, w, d)), (m, true, cost(m, d, w))])
        .min_by(|x, y| x.2.total_cmp(&y.2))
        .map(|(m, turned, _)| (m.id, turned))
}

/// The block references named in `names`, with their boxes.
fn refs_named(d: &Drawing, names: &[String]) -> Vec<(Handle, String, BlockBox)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) if same(&block_name(&i.block), names) => d.block_box(e).map(|b| (e.handle, block_name(&i.block), b)),
            _ => None,
        })
        .take(MAX_MADE)
        .collect()
}

/// The point of the middle of the side against the wall (the back), for a box of `depth` turned by `rotation`.
fn back_of(b: &BlockBox, depth: f64, rotation: f64) -> [f64; 2] {
    let p = b.centre + Vec2::new(0.0, depth / 2.0).rotate(rotation);
    [p.x, p.y]
}

/// The frozen layer of what was converted, made when the drawing has none.
fn aside_layer(d: &mut Drawing) {
    if d.ensure_layer(ASIDE_LAYER)
        && let Some(l) = d.layer_mut(ASIDE_LAYER)
    {
        l.frozen = true;
    }
}

/// Puts the converted blocks on a frozen layer of their own.
fn set_aside(s: &mut Session, handles: &[Handle]) -> Result<()> {
    if handles.is_empty() {
        return Ok(());
    }
    let d = s.doc_mut()?;
    aside_layer(d);
    for h in handles {
        let _ = d.modify_entity(*h, |e| e.common.layer = ASIDE_LAYER.into());
    }
    Ok(())
}

/// `models` says which catalogue model a block is: block name → model id (what the user chose; a block not in it takes the nearest in size).
fn step_furniture(s: &mut Session, a: &Assign, aside: bool, models: &Value) -> Result<Done> {
    let (list, mm) = (refs_named(s.doc()?, a.blocks_of("furniture")), units_mm(s.doc()?));
    let (mut done, mut converted) = (Done::default(), Vec::new());
    // The words written beside a block say what it is too: a projector's symbol is a box with a label, not a lamp on a stand.
    let texts: Vec<(Vec2, String)> = s
        .doc()?
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some((t.insert.xy(), t.value.to_lowercase())),
            EntityKind::MText(t) => Some((t.insert.xy(), t.contents.to_lowercase())),
            _ => None,
        })
        .collect();
    for (h, name, b) in list {
        let (w, d) = (b.width * mm, b.depth * mm);
        let near = |at: Vec2| texts.iter().any(|(p, t)| p.dist(at) * mm < 1500.0 && says(t, NOT_FURNITURE));
        if models.get(&name).is_none() && (says(&name.to_lowercase(), NOT_FURNITURE) || near(b.centre)) {
            done.left.add(NO_MODEL, Some(b.centre));
            let note = "A projector or a light is left as its symbol: the catalogue has no model for it.";
            if !done.notes.iter().any(|n| n == note) {
                done.notes.push(note.into());
            }
            continue;
        }
        // A block whose name says nothing of what it is (it is furniture by its layer) takes the nearest of the whole catalogue.
        let chosen = models.get(&name).and_then(Value::as_str).and_then(cadcraft_doc::furniture_model).map(|m| m.id);
        let ids = match chosen {
            Some(id) => vec![id],
            None => furniture_ids(&name).unwrap_or_else(|| cadcraft_doc::furniture_models().iter().map(|m| m.id).collect()),
        };
        let Some((model, turned)) = nearest_model(&ids, w, d) else {
            done.left.add(NO_MODEL, Some(b.centre));
            continue;
        };
        let (rotation, depth) = if turned { (b.rotation + std::f64::consts::FRAC_PI_2, b.width) } else { (b.rotation, b.depth) };
        let (width_mm, depth_mm) = if turned { (d, w) } else { (w, d) };
        let at = back_of(&b, depth, rotation);
        let sized = json!({ "at": at, "model": model, "rotation": rotation.to_degrees(), "width": width_mm.round(), "depth": depth_mm.round() });
        let plain = json!({ "at": at, "model": model, "rotation": rotation.to_degrees() });
        if exec(s, "furnitureadd", &sized).or_else(|_| exec(s, "furnitureadd", &plain)).is_ok() {
            done.made += 1;
            converted.push(h);
        } else {
            done.left.add(NO_MODEL, Some(b.centre));
        }
    }
    // Furniture drawn as closed outlines (a rectangle for a unit, a table…): each is the model nearest in size, turned as its first side.
    let outlines: Vec<(Handle, Vec2, f64, f64, f64)> = s
        .doc()?
        .model
        .iter()
        .filter(|e| same(&e.common.layer, a.layers_of("furniture")))
        .filter_map(|e| match &e.kind {
            EntityKind::LwPolyline(p) if p.closed && p.vertices.len() >= 3 => {
                let v: Vec<Vec2> = p.vertices.iter().map(|v| v.p).collect();
                let rect = v.len() == 4 && (v[1] - v[0]).dot(v[2] - v[1]).abs() < 1e-6 * (v[1] - v[0]).len().max(1e-9) * (v[2] - v[1]).len().max(1e-9) + 1e-9;
                let (lo, hi) = v.iter().fold((v[0], v[0]), |(lo, hi), q| (Vec2::new(lo.x.min(q.x), lo.y.min(q.y)), Vec2::new(hi.x.max(q.x), hi.y.max(q.y))));
                let (w, d, rot) = if rect { ((v[1] - v[0]).len(), (v[2] - v[1]).len(), (v[1] - v[0]).y.atan2((v[1] - v[0]).x)) } else { (hi.x - lo.x, hi.y - lo.y, 0.0) };
                Some((e.handle, (lo + hi) / 2.0, w, d, rot))
            }
            _ => None,
        })
        .take(MAX_MADE)
        .collect();
    for (h, centre, w0, d0, rot) in outlines {
        let (w, d) = (w0 * mm, d0 * mm);
        if !(150.0..=4000.0).contains(&w) || !(150.0..=4000.0).contains(&d) {
            done.left.add(NO_MODEL, Some(centre));
            continue;
        }
        let ids: Vec<&'static str> = cadcraft_doc::furniture_models().iter().map(|m| m.id).collect();
        let Some((model, turned)) = nearest_model(&ids, w, d) else {
            done.left.add(NO_MODEL, Some(centre));
            continue;
        };
        let (rotation, depth, width_mm, depth_mm) =
            if turned { (rot + std::f64::consts::FRAC_PI_2, w0, d, w) } else { (rot, d0, w, d) };
        let p = centre + Vec2::new(0.0, depth / 2.0).rotate(rotation);
        let sized = json!({ "at": [p.x, p.y], "model": model, "rotation": rotation.to_degrees(), "width": width_mm.round(), "depth": depth_mm.round() });
        let plain = json!({ "at": [p.x, p.y], "model": model, "rotation": rotation.to_degrees() });
        if exec(s, "furnitureadd", &sized).or_else(|_| exec(s, "furnitureadd", &plain)).is_ok() {
            done.made += 1;
            converted.push(h);
        } else {
            done.left.add(NO_MODEL, Some(centre));
        }
    }
    if aside {
        set_aside(s, &converted)?;
    }
    if done.made > 0 {
        done.notes.push("Each piece is the model of the catalogue nearest in size to its block or outline: change it in Edit Furniture.".into());
    }
    Ok(done)
}

/// `kinds` says which fixture a block is: block name → kind (what the user chose; a block not in it is read from its name).
fn step_sanitary(s: &mut Session, a: &Assign, aside: bool, kinds: &Value) -> Result<Done> {
    let (list, mm) = (refs_named(s.doc()?, a.blocks_of("sanitary")), units_mm(s.doc()?));
    let (mut done, mut converted) = (Done::default(), Vec::new());
    for (h, name, b) in list {
        let chosen = kinds.get(&name).and_then(Value::as_str).and_then(cadcraft_doc::SanitaryKind::parse).map(cadcraft_doc::SanitaryKind::name);
        let Some(kind) = chosen.or_else(|| sanitary_kind(&name)) else {
            done.left.add(NO_MODEL, Some(b.centre));
            continue;
        };
        let at = back_of(&b, b.depth, b.rotation);
        let sized = json!({ "at": at, "kind": kind, "rotation": b.rotation.to_degrees(), "width": (b.width * mm).round(), "depth": (b.depth * mm).round() });
        let plain = json!({ "at": at, "kind": kind, "rotation": b.rotation.to_degrees() });
        if exec(s, "fixtureadd", &sized).or_else(|_| exec(s, "fixtureadd", &plain)).is_ok() {
            done.made += 1;
            converted.push(h);
        } else {
            done.left.add(NO_MODEL, Some(b.centre));
        }
    }
    if aside {
        set_aside(s, &converted)?;
    }
    Ok(done)
}

fn step_rooms(s: &mut Session, a: &Assign) -> Result<Done> {
    // Not the layers that are only inside blocks: in the blocks of walls they are what fills them (their insulation, drawn stroke by stroke), and
    // the room would be traced on it.
    let drawn: std::collections::HashSet<String> = s.doc()?.model.iter().map(|e| e.common.layer.to_lowercase()).collect();
    let mut layers: Vec<String> = a.layers_of("wall").iter().filter(|l| drawn.contains(&l.to_lowercase())).cloned().collect();
    layers.push(cadcraft_doc::WALL_LAYER.to_string());
    let r = exec(s, "spacedetect", &json!({ "layers": layers, "apply": true }))?;
    let made = r["rooms"].as_array().map_or(0, |a| a.iter().filter(|x| x["handle"].is_string()).count());
    let mut done = Done { made, ..Done::default() };
    for room in r["skipped"].as_array().into_iter().flatten() {
        done.left.add(NOT_CLOSED, room["at"][0].as_f64().zip(room["at"][1].as_f64()).map(|(x, y)| Vec2::new(x, y)));
    }
    Ok(done)
}

fn step_hvac(s: &mut Session, a: &Assign) -> Result<Done> {
    let layers: Vec<Value> = a
        .layers_of("hvac")
        .iter()
        .map(|n| match guess_layer(n) {
            "auto" | "ignore" => json!({ "name": n }),
            kind => json!({ "name": n, "as": kind }),
        })
        .collect();
    let mut blocks = Vec::new();
    for (role, names) in &a.blocks {
        if !role.starts_with("hvac") {
            continue;
        }
        for n in names {
            let kind = role.strip_prefix("hvac:").unwrap_or_else(|| hvac_block_guess(n));
            if kind != "ignore" {
                blocks.push(json!({ "name": block_name(n), "as": kind }));
            }
        }
    }
    // The blocks drawn inside an assembly (a unit with its terminals, pasted as one block) are known by what HVAC conversion reads in it.
    let unit = super::planunit::declared(s.doc()?).0;
    let seen = s.execute("ductconvert", &json!({ "preview": true, "unit": unit })).unwrap_or(Value::Null);
    for b in seen["blocks"].as_array().into_iter().flatten() {
        let (Some(name), Some(kind)) = (b["name"].as_str(), b["guess"].as_str()) else { continue };
        let assembly = b["nested"] == json!(true) || kind == "ducted" || (b["fromLayer"] == json!(true) && a.blocks.get("hvac").is_some_and(|l| l.iter().any(|n| block_name(n) == name)));
        if assembly && kind != "ignore" && !blocks.iter().any(|x| x["name"] == json!(name)) {
            blocks.push(json!({ "name": name, "as": kind }));
        }
    }
    let r = exec(s, "ductconvert", &json!({ "layers": layers, "blocks": blocks, "unit": unit, "apply": true }))?;
    let mut done = Done {
        made: r["handles"].as_array().map_or(0, Vec::len),
        left: Left::default(),
        notes: r["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).take(10).collect(),
    };
    let count = |k: &str| r[k].as_u64().unwrap_or(0) as usize;
    done.left.lines(LOOSE_LINES, count("unrecognized"), &r["unrecognizedAt"]);
    done.left.lines(NOT_UNITS, count("blocksLeft"), &r["blocksLeftAt"]);
    Ok(done)
}

/// The steps, in the order a building is made: what the next needs (walls for openings, rooms) comes first.
fn run_step(s: &mut Session, id: &str, a: &Assign, aside: bool, rooms: bool, walls: &Value, single: f64) -> Result<Option<Done>> {
    let any = |roles: &[&str]| roles.iter().any(|r| !a.layers_of(r).is_empty() || !a.blocks_of(r).is_empty());
    Ok(match id {
        "wall" if any(&["wall"]) => Some(step_walls(s, a, walls, single)?),
        "door" if any(&["door", "window"]) => Some(step_openings(s, a, aside)?),
        // No layer of doors: the plan can still have some, drawn on another.
        "door" if any(&["wall"]) && !a.silent.is_empty() => Some(step_openings(s, a, aside)?).filter(|d| d.made > 0),
        "curtain" if any(&["curtain"]) => Some(step_runs(s, a, "curtain", "curtainadd", "Each line is a curtain wall of the default height.")?),
        "slab" if any(&["slab"]) => Some(step_outlines(s, a, "slab", "slabadd", &json!({ "kind": "floor" }), "Each outline is a floor slab: set its thickness in Edit Slab.")?),
        "ceiling" if any(&["ceiling"]) => Some(step_outlines(s, a, "ceiling", "ceilingadd", &json!({}), "The ceilings have the default tile: set each in its properties.")?),
        "rail" if any(&["rail"]) => Some(step_runs(s, a, "rail", "railadd", "The railings have the default height.")?),
        "roof" if any(&["roof"]) => Some(step_outlines(s, a, "roof", "roofadd", &json!({}), "The roofs are gable roofs of 30 degrees: set each in Edit Roof.")?),
        "column" if any(&["column"]) => Some(step_columns(s, a)?),
        "beam" if any(&["beam"]) => Some(step_runs(s, a, "beam", "beamadd", "The beams have the default section: give each its own in Edit Structure.")?),
        "furniture" if any(&["furniture"]) => Some(step_furniture(s, a, aside, walls.get("furnitureModels").unwrap_or(&Value::Null))?),
        "sanitary" if any(&["sanitary"]) => Some(step_sanitary(s, a, aside, walls.get("sanitaryKinds").unwrap_or(&Value::Null))?),
        "rooms" if rooms && any(&["wall"]) => Some(step_rooms(s, a)?),
        "hvac" if a.layers.keys().chain(a.blocks.keys()).any(|r| r.starts_with("hvac")) => Some(step_hvac(s, a)?),
        _ => None,
    })
}

/// The steps whose layers are turned off once everything on them is made into objects (the furniture and the fixtures set their blocks aside instead).
const ASIDE_BY_TURNING_OFF: &[&str] = &["wall", "door", "curtain", "slab", "roof", "ceiling", "rail", "column", "beam"];

/// The first step that reads no element of the building in its block: those before it do.
const AFTER_ELEMENTS: &str = "furniture";

/// The steps in order: (id, the role whose label names it).
const STEPS: &[(&str, &str)] = &[
    ("wall", "wall"),
    ("door", "door"),
    ("curtain", "curtain"),
    ("slab", "slab"),
    ("roof", "roof"),
    ("ceiling", "ceiling"),
    ("rail", "rail"),
    ("column", "column"),
    ("beam", "beam"),
    ("furniture", "furniture"),
    ("sanitary", "sanitary"),
    ("rooms", "wall"),
    ("hvac", "hvac"),
];

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["apply", "unit", "layers", "blocks", "roles", "rooms", "aside", "wallStyles", "wallSingle", "wallLayerTypes", "wallStack", "wallCombine", "wallHeight", "furnitureModels", "sanitaryKinds"])?;
    let analysis = analyse(s, p)?;
    let mut out = analysis_json(&analysis);
    if !bool_or(p, "apply", false) {
        return Ok(out);
    }
    let only: Vec<String> = match p.get("roles") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(_) => return Err(bad(CMD, "`roles` is a list of role ids")),
    };
    let (aside, rooms) = (bool_or(p, "aside", true), bool_or(p, "rooms", true));
    let wall_styles = p.get("wallStyles").cloned().unwrap_or(Value::Null);
    let assign = Assign::of(&analysis, &only, false);
    if analysis.unit != analysis.declared {
        s.doc_mut()?.header.set_i64("INSUNITS", analysis.unit.2);
    }
    let mut done = Vec::new();
    let mut turned_off: Vec<String> = Vec::new();
    // The blocks that are each one element of the building give the steps what they hold.
    let mm = units_mm(s.doc()?);
    let mut opened = Some(super::planelements::open(s, &assign.blocks, mm)?);
    let mut elements = Vec::new();
    for (id, label_of) in STEPS {
        // They are whole again before the furniture, the rooms and the ventilation, which do not read them.
        if *id == AFTER_ELEMENTS
            && let Some(o) = opened.take()
        {
            elements = super::planelements::close(s.doc_mut()?, o);
        }
        let name = if *id == "rooms" { "Rooms" } else { role(label_of).map_or(*id, |r| r.label) };
        let walls = json!({ "styles": wall_styles, "layerTypes": p.get("wallLayerTypes"), "stack": p.get("wallStack"), "combine": p.get("wallCombine"), "furnitureModels": p.get("furnitureModels"), "height": p.get("wallHeight"), "sanitaryKinds": p.get("sanitaryKinds") });
        match run_step(s, id, &assign, aside, rooms, &walls, p.get("wallSingle").and_then(Value::as_f64).unwrap_or(0.0)) {
            Ok(Some(mut d)) => {
                let skipped = d.left.count();
                // A layer made entirely into objects is turned off, so the drawing shows them and not the lines they came from.
                // Doors and windows drawn as lines leave a few that fit no wall: when most were made, the layer is turned off all the same.
                let mostly = *id == "door" && d.made >= skipped;
                if aside && d.made > 0 && (skipped == 0 || mostly) && ASIDE_BY_TURNING_OFF.contains(id) {
                    if skipped > 0 {
                        d.notes.push("Some were not converted and are hidden with their layer: turn it on to see them.".into());
                    }
                    let roles: &[&str] = if *id == "door" { &["door", "window"] } else { &[id] };
                    let d_mut = s.doc_mut()?;
                    for layer in roles.iter().flat_map(|r| assign.layers_of(r).iter()).filter(|l| l.as_str() != "0") {
                        if let Some(l) = d_mut.layer_mut(layer) {
                            l.on = false;
                            turned_off.push(layer.clone());
                        }
                    }
                } else if d.made > 0 && skipped > 0 && ASIDE_BY_TURNING_OFF.contains(id) {
                    d.notes.push("Some objects were not converted: their layer was left on.".into());
                }
                done.push(json!({ "role": id, "label": name, "made": d.made, "skipped": skipped, "left": d.left.json(), "notes": d.notes }))
            }
            Ok(None) => {}
            Err(e) => done.push(json!({ "role": id, "label": name, "made": 0, "skipped": 0, "left": [], "notes": [], "error": e.to_string() })),
        }
    }
    // Those made into objects are set aside whole, last: the rooms are traced on what they show too.
    if aside {
        let d = s.doc()?;
        elements.retain(|h| d.entity(*h).is_some_and(|e| same(&e.common.layer, &turned_off)));
        set_aside(s, &elements)?;
    }
    out["done"] = json!(done);
    out["turnedOff"] = json!(turned_off);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_furniture_and_sanitary_word_leads_to_something_that_exists() {
        for (_, ids) in FURNITURE {
            for id in *ids {
                assert!(cadcraft_doc::furniture_model(id).is_some(), "{id}");
            }
        }
        for (_, kind) in SANITARY {
            assert!(cadcraft_doc::SanitaryKind::parse(kind).is_some(), "{kind}");
        }
    }

    /// The elements in blocks are read by the steps before the one that closes them, and by none after: the ventilation step reads the drawing
    /// again and again, and would do so with all they hold.
    #[test]
    fn the_blocks_of_the_elements_are_closed_once_the_steps_that_read_them_are_done() {
        let at = |id: &str| STEPS.iter().position(|s| s.0 == id).unwrap();
        for role in ELEMENTS.iter().chain(&["door"]) {
            assert!(at(role) < at(AFTER_ELEMENTS), "{role}");
        }
        assert!(at("hvac") > at(AFTER_ELEMENTS) && at("rooms") > at(AFTER_ELEMENTS));
    }

    /// A tool that makes objects from a drawing is in the conversion, or says why it is not.
    #[test]
    fn every_object_making_command_is_converted_or_said_not_to_be() {
        let made: Vec<&str> = ROLES.iter().flat_map(|r| r.makes.iter().copied()).collect();
        let missing: Vec<&str> = crate::command_specs()
            .iter()
            .filter(|c| matches!(c.menu, ["Draw", "Architecture" | "Furniture" | "Plumbing" | "Electrical", ..]) && c.id.ends_with("add"))
            .map(|c| c.id)
            .filter(|id| !made.contains(id) && !NOT_CONVERTED.iter().any(|(n, _)| n == id))
            .collect();
        assert!(missing.is_empty(), "these make objects but the plan conversion neither converts them nor says why not (add each to ROLES or NOT_CONVERTED): {missing:?}");
    }
}
