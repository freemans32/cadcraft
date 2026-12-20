//! Phases of a renovation plan: objects are marked as existing, to demolish or new. A phase is a layer made from the object's own layer
//! (`WALLS` gives `WALLS-EXIST` in light grey and `WALLS-DEMOL` in red and dashed), so each trade keeps its layers, and the phases can be shown,
//! hidden or plotted with the layer tools. New is the object's own layer again. The suffixes read the same in French and in English.

use serde_json::{Value, json};

use super::{CommandSpec, targets};
use crate::{Result, Session};
use cadcraft_color::Color;

const EXIST: &str = "-EXIST";
const DEMOL: &str = "-DEMOL";

pub fn specs() -> Vec<CommandSpec> {
    let doc = "{handles?} → {changed, layers}: moves the objects to the layer of the phase, made from their own layer when missing";
    vec![
        CommandSpec::new("phaseexisting", "Mark as Existing", |s, p| run(s, p, Some(EXIST))).menu(&["Modify", "Phase", "Mark as Existing"]).params(doc),
        CommandSpec::new("phasedemolish", "Mark to Demolish", |s, p| run(s, p, Some(DEMOL))).menu(&["Modify", "Phase", "Mark to Demolish"]).params(doc),
        CommandSpec::new("phasenew", "Mark as New", |s, p| run(s, p, None)).menu(&["Modify", "Phase", "Mark as New"]).params(doc),
    ]
}

/// The layer without the suffix of a phase.
fn base(layer: &str) -> &str {
    let up = layer.to_ascii_uppercase();
    for suffix in [EXIST, DEMOL] {
        if up.ends_with(suffix) {
            return &layer[..layer.len() - suffix.len()];
        }
    }
    layer
}

fn run(s: &mut Session, p: &Value, suffix: Option<&str>) -> Result<Value> {
    let hs = targets(s, p)?;
    let d = s.doc_mut()?;
    let mut layers: Vec<String> = Vec::new();
    for h in &hs {
        let Some(from) = d.entity(*h).map(|e| e.common.layer.clone()) else { continue };
        let root = base(&from).to_string();
        let to = format!("{root}{}", suffix.unwrap_or(""));
        if d.ensure_layer(&to)
            && let Some(src) = d.layer(&root).cloned()
        {
            let mut l = cadcraft_doc::Layer { name: to.clone(), ..src };
            match suffix {
                Some(EXIST) => l.color = Color::Index(9),
                Some(_) => {
                    l.color = Color::Index(1);
                    l.linetype = "DASHED".into();
                }
                None => {}
            }
            if d.linetype(&l.linetype).is_none() {
                let lib = cadcraft_doc::library::standard_linetypes_for(d);
                if let Some(lt) = lib.into_iter().find(|t| t.name.eq_ignore_ascii_case(&l.linetype)) {
                    d.linetypes.push(lt);
                }
            }
            if let Some(slot) = d.layer_mut(&to) {
                *slot = l;
            }
        }
        if from != to {
            d.modify_entity(*h, |e| e.common.layer = to.clone())?;
        }
        if !layers.contains(&to) {
            layers.push(to);
        }
    }
    Ok(json!({"changed": hs.len(), "layers": layers.len()}))
}
