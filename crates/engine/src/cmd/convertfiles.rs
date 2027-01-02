//! CONVERTFILES: the other storeys of a building converted as the first one was. Each drawing is opened apart, converted with the same choices for
//! the layers and the blocks it has, and saved beside itself under another name: the drawings given are only read.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{CommandSpec, bad, bool_or, str_param};
use crate::{EngineError, Result, Session};

const CMD: &str = "convertfiles";
/// The most drawings converted at once.
const MAX_FILES: usize = 60;
/// How many are converted at the same time at the most: each one holds its whole drawing in memory.
const MAX_TOGETHER: usize = 8;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Convert Several Drawings", run)
            .params(
                "{files: [paths], plan?: the parameters of PLANCONVERT with `layers`, `blocks` and `roles`, ducts?: the parameters of DUCTCONVERT with `layers` and `blocks`, \
                 suffix? (default \" - converted\"), overwrite?: bool} → {files: [{path, saved, objects, layersUnknown, blocksUnknown, problems} | {path, error, exists? (the copy is already there: nothing was done)}]}: each drawing is converted with \
                 the choices made for another one: a layer is found by its name, whatever its storey (RDC, R+1, SS1…) and the drawing it came from; a layer nothing was chosen for is left \
                 as it is and counted, a block nothing was chosen for is read by its name and counted; the result is saved beside the drawing, which is not changed",
            )
            .noundo(),
    ]
}

/// Whether `word` names a storey: RDC, SS1, R+2, etage3…
fn is_storey(word: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    matches!(word, "rdc" | "rdj") || ["r+", "ss", "etage", "étage", "niveau", "niv"].iter().any(|p| word.strip_prefix(p).is_some_and(digits))
}

/// The name a layer goes by from one plan of a building to the next: in lower case, without the drawing it came from (`Plan|WALLS`,
/// `Plan$0$WALLS`), its storey as `#`.
pub fn layer_key(name: &str) -> String {
    let own = name.rsplit(['|', '$']).next().unwrap_or(name).to_lowercase();
    own.split_inclusive(['-', '_', ' ', '.'])
        .map(|w| {
            let word = w.trim_end_matches(['-', '_', ' ', '.']);
            if is_storey(word) { format!("#{}", &w[word.len()..]) } else { w.to_string() }
        })
        .collect()
}

/// What was chosen for `name` in a map by layer name: under this very name, else under one that differs by the storey.
fn chosen<'a>(map: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    let key = layer_key(name);
    map.get(name).or_else(|| map.iter().find(|(k, _)| layer_key(k) == key).map(|(_, v)| v))
}

/// The parameters of PLANCONVERT for a drawing with these layers, and how many of them nothing was chosen for.
fn plan_for(plan: &Value, layers: &[String], unit: &Value) -> (Value, usize) {
    let mut p = plan.clone();
    let empty = Map::new();
    let asked = plan["layers"].as_object().unwrap_or(&empty);
    let mut unknown = 0;
    let own: Map<String, Value> = layers
        .iter()
        .map(|n| {
            let role = chosen(asked, n).cloned().unwrap_or_else(|| {
                unknown += 1;
                json!("none")
            });
            (n.clone(), role)
        })
        .collect();
    (p["layers"], p["unit"], p["apply"]) = (Value::Object(own), unit.clone(), json!(true));
    (p, unknown)
}

/// The parameters of DUCTCONVERT for a drawing with these layers and blocks; `None` when it has nothing of what was chosen.
fn ducts_for(ducts: &Value, layers: &[String], blocks: &BTreeSet<String>, unit: &Value) -> Option<Value> {
    let entries = |key: &str| ducts[key].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut own_layers = Vec::new();
    for n in layers {
        let named = |l: &&Value| l["name"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(n));
        let like = |l: &&Value| l["name"].as_str().is_some_and(|k| layer_key(k) == layer_key(n));
        if let Some(l) = entries("layers").iter().find(named).or_else(|| entries("layers").iter().find(like)) {
            let mut l = l.clone();
            l["name"] = json!(n);
            own_layers.push(l);
        }
    }
    let own_blocks: Vec<Value> = entries("blocks")
        .iter()
        .filter(|b| b["name"].as_str().is_some_and(|n| blocks.contains(n)))
        .cloned()
        .map(|mut b| {
            // Those picked one by one were those of the first drawing.
            if let Some(o) = b.as_object_mut() {
                o.remove("only");
            }
            b
        })
        .collect();
    if own_layers.is_empty() && own_blocks.is_empty() {
        return None;
    }
    let mut p = ducts.clone();
    (p["layers"], p["blocks"], p["edits"], p["unit"], p["preview"]) = (json!(own_layers), json!(own_blocks), json!([]), unit.clone(), json!(false));
    Some(p)
}

fn beside(path: &str, suffix: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    let (stem, ext) = (p.file_stem()?.to_str()?, p.extension()?.to_str()?);
    Some(p.with_file_name(format!("{stem}{suffix}.{ext}")))
}

/// One drawing, from its file to its converted copy.
fn convert(path: &str, saved: &Path, p: &Value) -> Result<Value> {
    let mut s = Session::new();
    s.execute("open", &json!({ "path": path }))?;
    let read = s.execute("planconvert", &json!({}))?;
    let layers: Vec<String> = read["layers"].as_array().into_iter().flatten().filter_map(|l| l["name"].as_str().map(str::to_string)).collect();
    // The blocks nothing was chosen for, read by their names as in a drawing converted alone: they are counted.
    let named = |b: &Value| {
        let n = b["name"].as_str().unwrap_or_default();
        let plan = p["plan"]["blocks"].as_object().is_some_and(|m| m.keys().any(|k| k.eq_ignore_ascii_case(n)));
        plan || p["ducts"]["blocks"].as_array().into_iter().flatten().any(|d| d["name"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(n)))
    };
    let read_as = |b: &&Value| !matches!(b["role"].as_str(), None | Some("none" | "ignore" | "hvac"));
    let blocks_unknown = read["blocks"].as_array().into_iter().flatten().filter(read_as).filter(|b| p["plan"].is_object() && !named(b)).count();
    let before = s.doc()?.model.len();
    let mut problems: Vec<Value> = Vec::new();
    let mut unknown = 0;
    if p["plan"].is_object() {
        let (own, n) = plan_for(&p["plan"], &layers, &read["unit"]);
        unknown = n;
        s.execute("planconvert", &own)?;
    }
    if p["ducts"].is_object() {
        let mut blocks = BTreeSet::new();
        for e in s.doc()?.model.iter() {
            if let cadcraft_doc::EntityKind::Insert(i) = &e.kind {
                blocks.insert(crate::converted_block_name(&i.block));
            }
        }
        if let Some(own) = ducts_for(&p["ducts"], &layers, &blocks, &read["unit"]) {
            let r = s.execute("ductconvert", &own)?;
            problems.extend(r["problems"].as_array().into_iter().flatten().cloned());
        }
    }
    let made = s.doc()?.model.len().saturating_sub(before);
    s.execute("saveas", &json!({ "path": saved.to_string_lossy(), "overwrite": true }))?;
    Ok(
        json!({ "path": path, "saved": saved.to_string_lossy(), "objects": made, "layersUnknown": unknown, "blocksUnknown": blocks_unknown, "problems": problems }),
    )
}

fn run(_: &mut Session, p: &Value) -> Result<Value> {
    if cfg!(target_arch = "wasm32") {
        return Err(bad(CMD, "several files can't be converted in the web version"));
    }
    let files: Vec<&str> = p["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(bad(CMD, format!("`files` lists 1 to {MAX_FILES} drawings")));
    }
    if !p["plan"].is_object() && !p["ducts"].is_object() {
        return Err(bad(CMD, "nothing was chosen to convert: `plan` or `ducts` is required"));
    }
    let suffix = str_param(p, "suffix").unwrap_or(" - converted");
    if suffix.trim().is_empty() || suffix.contains(['/', '\\', '\0']) {
        return Err(bad(CMD, "`suffix` is what is added to the names, so that no drawing is written over"));
    }
    let overwrite = bool_or(p, "overwrite", false);
    let roots = crate::file_access::current();
    let one = |path: &str| {
        let work = || match beside(path, suffix) {
            // A copy made before may have been worked on since.
            Some(saved) if !overwrite && saved.exists() => {
                Ok(json!({ "path": path, "saved": saved.to_string_lossy(), "error": "the copy is already there", "exists": true }))
            }
            Some(saved) => convert(path, &saved, p),
            None => Err(EngineError::Other("the file has no usable name".into())),
        };
        // The folders automation is held to are those of the thread that asked.
        let done = crate::file_access::confine(roots.as_ref(), work);
        done.unwrap_or_else(|e| json!({ "path": path, "error": e.to_string() }))
    };
    // A drawing whose conversion failed badly still has its line.
    let done = super::together::together(&files, MAX_TOGETHER, |f| one(f)).into_iter().zip(&files);
    let done: Vec<Value> = done.map(|(d, f)| d.unwrap_or_else(|| json!({ "path": f, "error": "the conversion stopped" }))).collect();
    Ok(json!({ "files": done }))
}
