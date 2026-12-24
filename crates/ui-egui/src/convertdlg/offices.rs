//! What the window remembers of the plans converted before, design office by design office: an office names its layers and its blocks the same way
//! from one plan to the next, and not as another office does. The office of a plan is found by the names it has in common with what is known.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BlockChoice, ConvertDlgState, LayerChoice};
use crate::theme::Tokens;

/// The most layer names, and block names, remembered for one office, and the most offices.
const MAX_REMEMBERED: usize = 2000;
const MAX_OFFICES: usize = 200;
/// The fewest layer names a plan shares with an office to be taken for one of its plans, and the share of its layers they are at the least.
const FEWEST: usize = 3;
const SHARE: f64 = 0.4;

/// What each block name, and each layer name (see [`layer_key`]), was converted as before.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Memory {
    #[serde(default)]
    blocks: BTreeMap<String, BlockChoice>,
    #[serde(default)]
    layers: BTreeMap<String, LayerChoice>,
}

/// The memory of the window, kept in the preferences.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Store {
    /// What was learnt with no office chosen.
    #[serde(flatten)]
    common: Memory,
    #[serde(default)]
    offices: BTreeMap<String, Memory>,
    /// The office of the plan being converted; empty: none.
    #[serde(skip)]
    office: String,
}

/// Whether `word` names a storey: RDC, SS1, R+2, etage3…
fn is_storey(word: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    matches!(word, "rdc" | "rdj") || ["r+", "ss", "etage", "étage", "niveau", "niv"].iter().any(|p| word.strip_prefix(p).is_some_and(digits))
}

/// The name a layer is remembered by: in lower case, without the drawing it came from (`Plan|WALLS`, `Plan$0$WALLS`), its storey as `#`: the
/// seven plans of a building name their layers after their storey.
fn layer_key(name: &str) -> String {
    let own = name.rsplit(['|', '$']).next().unwrap_or(name).to_lowercase();
    own.split_inclusive(['-', '_', ' ', '.'])
        .map(|w| {
            let word = w.trim_end_matches(['-', '_', ' ', '.']);
            if is_storey(word) { format!("#{}", &w[word.len()..]) } else { w.to_string() }
        })
        .collect()
}

impl Memory {
    fn layer(&self, name: &str) -> Option<&LayerChoice> {
        // What was kept before the storeys were set aside is under the whole name.
        self.layers.get(&name.to_lowercase()).or_else(|| self.layers.get(&layer_key(name)))
    }
}

/// Keeps `v` under `key`, while there is room for a new one.
fn keep<V>(map: &mut BTreeMap<String, V>, key: String, v: V) {
    if map.len() < MAX_REMEMBERED || map.contains_key(&key) {
        map.insert(key, v);
    }
}

impl Store {
    fn memory(&self) -> &Memory {
        self.offices.get(&self.office).unwrap_or(&self.common)
    }

    fn memory_mut(&mut self) -> &mut Memory {
        self.offices.get_mut(&self.office).unwrap_or(&mut self.common)
    }

    /// How layer `name` was converted before.
    pub(super) fn layer(&self, name: &str) -> Option<&LayerChoice> {
        self.memory().layer(name)
    }

    pub(super) fn block(&self, name: &str) -> Option<&BlockChoice> {
        self.memory().blocks.get(name)
    }

    pub(super) fn keep_layer(&mut self, name: &str, c: LayerChoice) {
        let m = self.memory_mut();
        // The whole name would hide what is learnt now.
        m.layers.remove(&name.to_lowercase());
        keep(&mut m.layers, layer_key(name), c);
    }

    pub(super) fn keep_block(&mut self, name: &str, c: BlockChoice) {
        keep(&mut self.memory_mut().blocks, name.to_string(), c);
    }

    /// Takes the office whose names the most of `layers` are, when they are enough to say so; else none.
    pub(super) fn recognise<'a>(&mut self, layers: impl Iterator<Item = &'a str>) {
        let layers: Vec<&str> = layers.filter(|n| *n != "0").collect();
        let known = |m: &Memory| layers.iter().filter(|n| m.layer(n).is_some()).count();
        let best = self.offices.iter().map(|(name, m)| (known(m), name)).max_by_key(|(n, _)| *n);
        self.office = best.filter(|(n, _)| *n >= FEWEST && *n as f64 >= SHARE * layers.len() as f64).map_or_else(String::new, |(_, name)| name.clone());
    }

    fn choose(&mut self, name: &str) -> bool {
        let name = name.trim();
        if !name.is_empty() && !self.offices.contains_key(name) {
            if self.offices.len() >= MAX_OFFICES || name.chars().count() > 80 {
                return false;
            }
            self.offices.insert(name.to_string(), Memory::default());
        }
        self.office = name.to_string();
        true
    }
}

/// The line that says whose plan it is, and lets it be changed. Whether it was.
pub(super) fn line(ui: &mut egui::Ui, store: &mut Store, st: &mut ConvertDlgState) -> bool {
    let none = crate::tl!("None");
    let mut chosen: Option<String> = None;
    ui.horizontal(|ui| {
        let why = crate::tl!("What you choose for the layers and the blocks is kept for this office, and proposed again on its next plans. A plan that names its layers the same way is recognised by itself.");
        let label = ui.label(crate::tl!("Design office")).on_hover_text(why);
        let shown = if store.office.is_empty() { none } else { store.office.as_str() };
        egui::ComboBox::from_id_salt("convert_office").selected_text(shown).show_ui(ui, |ui| {
            for name in std::iter::once("").chain(store.offices.keys().map(String::as_str)) {
                if ui.selectable_label(store.office == name, if name.is_empty() { none } else { name }).clicked() {
                    chosen = Some(name.to_string());
                }
            }
        });
        ui.add(egui::TextEdit::singleline(&mut st.new_office).hint_text(crate::tl!("New office")).desired_width(140.0)).labelled_by(label.id);
        if ui.add_enabled(!st.new_office.trim().is_empty(), egui::Button::new(crate::tl!("Add"))).clicked() {
            chosen = Some(std::mem::take(&mut st.new_office));
        }
        let known = store.memory().layers.len();
        if !store.office.is_empty() {
            ui.label(egui::RichText::new(crate::tf!("{n} layers known", n = known)).color(Tokens::get().text_dim));
            if ui.small_button(crate::tl!("Forget")).on_hover_text(crate::tl!("Forgets this office and what was kept for it.")).clicked() {
                let gone = std::mem::take(&mut store.office);
                store.offices.remove(&gone);
                chosen = Some(String::new());
            }
        }
    });
    chosen.is_some_and(|name| store.choose(&name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walls() -> LayerChoice {
        LayerChoice { kind: "wall".into(), ..Default::default() }
    }

    #[test]
    fn an_office_is_recognised_by_its_names_whatever_the_storey_and_the_drawing_they_come_from() {
        let mut s = Store::default();
        assert!(s.choose("North"));
        for n in ["R+1_GO_MUR", "R+1_CVC-SOUF", "R+1_MENUIS"] {
            s.keep_layer(n, walls());
        }
        assert!(s.choose("South"));
        s.keep_layer("GO_MUR", LayerChoice { kind: "ignore".into(), ..Default::default() });
        s.recognise(["0", "RDC_GO_MUR", "Plan$0$RDC_CVC-SOUF", "Plan|RDC_MENUIS"].into_iter());
        assert_eq!(s.office, "North");
        assert_eq!(s.layer("SS1_GO_MUR").map(|c| c.kind.as_str()), Some("wall"));
        assert!(s.layer("GO_MUR").is_none(), "what another office means by a name is not mixed in");
        // Two names in common are not enough, and the last office is not kept for a plan of nobody.
        s.recognise(["RDC_GO_MUR", "RDC_MENUIS", "Calque1"].into_iter());
        assert!(s.office.is_empty() && s.layer("GO_MUR").is_none());
    }

    #[test]
    fn what_was_kept_before_there_were_offices_is_still_read() {
        let s: Store = serde_json::from_str(r#"{"blocks": {}, "layers": {"r+1_go_mur": {"as": "wall"}}}"#).unwrap();
        assert!(s.layer("R+1_GO_MUR").is_some());
        let again: Store = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert!(again.layer("R+1_GO_MUR").is_some());
    }
}
