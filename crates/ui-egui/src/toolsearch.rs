//! The tool search (Find a Tool): type a few letters, in the interface's language, in English or with an everyday word ("cumulus"), and the
//! commands and library elements that match are listed. Enter or a click puts the element, or starts the command.

use cadcraft_doc::{DeviceKind, SanitaryKind, TerminalKind};
use egui::{Key, Modifiers, vec2};

use crate::CadApp;

/// What a line of the list starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Command(&'static str),
    Fixture(SanitaryKind),
    Device(DeviceKind),
    Terminal(TerminalKind),
    Equipment(cadcraft_doc::EquipmentKind, String),
    Part(String),
    Furniture(&'static str),
}

pub struct Entry {
    /// As it is listed, in the interface's language.
    pub label: String,
    /// Everything it is found by, folded ([`fold`]).
    words: String,
    pub pick: Pick,
}

#[derive(Default)]
pub struct SearchState {
    query: String,
    at: usize,
    /// The field takes the keyboard at the next frame.
    focus: bool,
    entries: Vec<Entry>,
}

/// Everyday words for what the lists call otherwise: the English words an entry holds, and the words it is also found by.
const SYNONYMS: &[(&str, &str)] = &[
    ("water heater", "cumulus ballon eau chaude chauffe-eau"),
    ("heat-pump water heater", "cumulus ballon thermodynamique"),
    ("wc", "toilettes cabinet"),
    ("washbasin", "lavabo vasque"),
    ("sink", "évier"),
    ("cassette", "clim climatiseur"),
    ("wall unit", "split clim climatiseur mural"),
    ("air handling unit", "cta centrale double flux vmc"),
    ("heat pump", "pac pompe à chaleur"),
    ("condensing unit", "groupe froid compresseur"),
    ("vrv", "drv groupe extérieur climatisation"),
    ("radiator", "chauffage"),
    ("socket", "pc prise de courant"),
    ("recessed light", "dalle led plafonnier luminaire"),
    ("ceiling light", "plafonnier lampe luminaire"),
    ("distribution board", "tableau armoire électrique"),
    ("terminal", "bouche"),
    ("diffuser", "bouche de soufflage diffuseur"),
    ("refnet", "piquage culotte nourrice"),
];

/// Lower case without the accents, so that "evier" finds « Évier ».
fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn entry(label: String, english: &str, pick: Pick) -> Entry {
    let lower = english.to_lowercase();
    let mut words = format!("{label} {english}");
    for (of, more) in SYNONYMS {
        if lower.contains(of) {
            words.push(' ');
            words.push_str(more);
        }
    }
    Entry { words: fold(&words), label, pick }
}

/// Everything that can be searched for, the library elements first: they are what is asked for by name.
pub fn entries() -> Vec<Entry> {
    let t = |s: &str| crate::i18n::t(s).to_string();
    let mut v = Vec::new();
    for k in SanitaryKind::ALL {
        let en = crate::palettes::plumbing::sanitary_kind_label(k);
        v.push(entry(t(en), en, Pick::Fixture(k)));
    }
    for k in DeviceKind::ALL {
        v.push(entry(t(k.name()), k.name(), Pick::Device(k)));
    }
    for (k, en) in [
        (TerminalKind::SquareCeiling, "Square diffuser"),
        (TerminalKind::Round, "Round diffuser"),
        (TerminalKind::Rectangular, "Grille"),
        (TerminalKind::Linear, "Linear diffuser"),
        (TerminalKind::Extract, "Extract terminal"),
        (TerminalKind::Swirl, "Swirl diffuser"),
    ] {
        v.push(entry(t(en), en, Pick::Terminal(k)));
    }
    for m in cadcraft_doc::standard_equipment_models() {
        v.push(entry(crate::palettes::objects::model_label(&m.name), &m.name, Pick::Equipment(m.kind, m.name.clone())));
    }
    let french = crate::i18n::current_language() == "fr";
    for m in cadcraft_doc::standard_part_models() {
        let label = if french { m.name_fr } else { m.name };
        v.push(entry(label.to_string(), m.name, Pick::Part(m.name.to_string())));
    }
    for m in cadcraft_doc::furniture_models() {
        v.push(entry(t(m.label), m.label, Pick::Furniture(m.id)));
    }
    let commands = cadcraft_engine::command_specs().iter().map(|c| (c.id, c.label, c.menu));
    let ui = crate::menus::UI_COMMANDS.iter().map(|(id, label, menu, _)| (*id, *label, *menu));
    for (id, label, menu) in commands.chain(ui) {
        if !menu.is_empty() && id != "ui.toolsearch" {
            v.push(entry(t(label), &format!("{label} {id}"), Pick::Command(id)));
        }
    }
    v
}

/// The entries every word of `query` is found in: those whose name starts with it first, else in the order of the list.
pub fn matches<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<&Entry> = entries.iter().filter(|e| words.iter().all(|w| e.words.contains(w))).collect();
    found.sort_by_key(|e| !fold(&e.label).starts_with(query.trim()));
    found.truncate(MAX_SHOWN);
    found
}

const MAX_SHOWN: usize = 40;

/// Starts what `pick` is, as clicking its row in a tab does.
pub fn run(app: &mut CadApp, pick: &Pick) {
    let last = &mut app.session.last_used;
    let command = match pick {
        Pick::Command(id) => id,
        Pick::Fixture(k) => {
            last.sanitary.kind = *k;
            "fixtureadd"
        }
        Pick::Device(k) => {
            last.device.kind = *k;
            "elecdeviceadd"
        }
        Pick::Terminal(k) => {
            (last.air_terminal.kind, last.air_terminal.kind_chosen) = (*k, true);
            last.air_terminal.model.clear();
            "airterminaladd"
        }
        Pick::Equipment(kind, model) => {
            last.equipment = cadcraft_engine::cmd::EquipmentLastUsed { kind: *kind, model: model.clone() };
            "equipmentadd"
        }
        Pick::Part(name) => {
            last.part.model.clone_from(name);
            "pipepartadd"
        }
        Pick::Furniture(id) => {
            last.furniture.model = (*id).to_string();
            "furnitureadd"
        }
    };
    app.cmd.buffer.clear();
    app.start(command);
}

pub fn open(app: &mut CadApp) {
    app.tool_search = Some(SearchState { focus: true, entries: entries(), ..Default::default() });
    app.ui.dialog = Some("toolsearch".into());
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    let Some(mut st) = app.tool_search.take() else {
        *open_flag = false;
        return;
    };
    let found = matches(&st.entries, &st.query);
    // The arrows move along the list and Enter takes the line, while the keyboard stays in the field.
    let (down, up, enter, escape) = ctx.input_mut(|i| {
        let mut key = |k| i.consume_key(Modifiers::NONE, k);
        (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape))
    });
    let mut at = st.at.min(found.len().saturating_sub(1));
    at = if down {
        (at + 1).min(found.len().saturating_sub(1))
    } else if up {
        at.saturating_sub(1)
    } else {
        at
    };
    let mut chosen = found.get(at).filter(|_| enter).map(|e| e.pick.clone());
    let mut keep = !escape;
    let mut query = st.query.clone();
    egui::Window::new(crate::tl!("Find a Tool"))
        .open(&mut keep)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 90.0))
        .default_size(vec2(420.0, 360.0))
        .show(ctx, |ui| {
            let label = ui.label(crate::tl!("Name of the tool or element"));
            let field = ui.add(egui::TextEdit::singleline(&mut query).desired_width(f32::INFINITY)).labelled_by(label.id);
            if std::mem::take(&mut st.focus) {
                field.request_focus();
            }
            if found.is_empty() && !query.trim().is_empty() {
                ui.label(crate::tl!("Nothing is called that."));
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, e) in found.iter().enumerate() {
                    let line = ui.selectable_label(i == at, &e.label);
                    if i == at && (down || up) {
                        line.scroll_to_me(None);
                    }
                    if line.clicked() {
                        chosen = Some(e.pick.clone());
                    }
                }
            });
        });
    st.at = if query == st.query { at } else { 0 };
    st.query = query;
    if let Some(pick) = chosen {
        *open_flag = false;
        app.ui.dialog = None;
        run(app, &pick);
    } else if keep {
        app.tool_search = Some(st);
    } else {
        *open_flag = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_words_find_the_element_whatever_the_accents() {
        let all = entries();
        let water = |q: &str| matches(&all, q).iter().any(|e| e.pick == Pick::Fixture(SanitaryKind::WaterHeater));
        assert!(water("cumulus") && water("Chauffe-Eau") && water("water heat"));
        assert!(!matches(&all, "evier").is_empty());
        assert!(matches(&all, "zzzz").is_empty() && matches(&all, "  ").is_empty());
    }

    #[test]
    fn taking_a_line_starts_the_placement_of_that_element() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        run(&mut app, &Pick::Device(DeviceKind::Recessed));
        assert_eq!(app.session.last_used.device.kind, DeviceKind::Recessed);
        assert!(app.session.active_command_id().is_some_and(|c| c.eq_ignore_ascii_case("elecdeviceadd")));
    }
}
