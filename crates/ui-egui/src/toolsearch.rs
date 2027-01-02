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

/// Everything that can be searched for, the library elements first: they are what is asked for by name. Those that would read the same say where they are.
pub fn entries() -> Vec<Entry> {
    let t = |s: &str| crate::i18n::t(s).to_string();
    let mut v = Vec::new();
    // Where the entries from one place to the next are found in the interface.
    let mut places: Vec<(usize, String)> = Vec::new();
    for k in SanitaryKind::ALL {
        let en = crate::palettes::plumbing::sanitary_kind_label(k);
        v.push(entry(t(en), en, Pick::Fixture(k)));
    }
    places.push((v.len(), t("Plumbing")));
    for k in DeviceKind::ALL {
        v.push(entry(t(k.name()), k.name(), Pick::Device(k)));
    }
    places.push((v.len(), t("Electricity")));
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
    places.push((v.len(), t("HVAC")));
    for m in cadcraft_doc::furniture_models() {
        v.push(entry(t(m.label), m.label, Pick::Furniture(m.id)));
    }
    places.push((v.len(), t("Furniture")));
    let commands = cadcraft_engine::command_specs().iter().map(|c| (c.id, c.label, c.menu));
    let ui = crate::menus::UI_COMMANDS.iter().map(|(id, label, menu, _)| (*id, *label, *menu));
    for (id, label, menu) in commands.chain(ui) {
        if !menu.is_empty() && id != "ui.toolsearch" {
            v.push(entry(t(label), &format!("{label} {id}"), Pick::Command(id)));
            let path: Vec<&str> = menu[..menu.len() - 1].iter().map(|m| crate::i18n::menu(m)).collect();
            places.push((v.len(), path.join(" › ")));
        }
    }
    let mut times = std::collections::HashMap::new();
    for e in &v {
        *times.entry(fold(&e.label)).or_insert(0) += 1;
    }
    for (i, e) in v.iter_mut().enumerate() {
        if times.get(&fold(&e.label)).is_some_and(|n| *n > 1)
            && let Some((_, place)) = places.get(places.partition_point(|(end, _)| *end <= i))
        {
            e.label = format!("{} ({place})", e.label);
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

/// The field over the Tool Sets, in `r`: what is typed in it lists the tools found in the place of those of the tab ([`filtered`]).
pub fn field(app: &mut CadApp, ui: &mut egui::Ui, r: egui::Rect) {
    let st = &mut app.tool_filter;
    let name = crate::tl!("Find a Tool");
    let close = egui::Rect::from_min_max(egui::pos2(r.right() - r.height(), r.top()), r.max);
    let typed = !st.query.is_empty();
    let edit = egui::TextEdit::singleline(&mut st.query).hint_text(name).id(ui.scope_id().with("tool_filter"));
    let field = ui.put(if typed { r.with_max_x(close.left()) } else { r }, edit);
    let field = field.on_hover_text(crate::tl!("Type a name (\"water heater\", \"socket\") and press Enter: the element is ready to be put."));
    let enabled = ui.is_enabled();
    field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, enabled, name));
    if field.gained_focus() {
        // The language or the library may have changed since.
        st.entries = entries();
    }
    if field.changed() {
        st.at = 0;
    }
    st.focus = field.has_focus() || field.lost_focus();
    if typed {
        let clear = ui.interact(close, ui.scope_id().with("tool_filter_clear"), egui::Sense::click());
        crate::icons::paint(ui.painter(), egui::Rect::from_center_size(close.center(), vec2(11.0, 11.0)), crate::icons::Icon::Close, false);
        crate::icons::describe_control(ui, &clear, "Clear", None, false);
        if clear.on_hover_text(crate::tl!("Clear")).clicked() || st.focus && ui.input(|i| i.key_pressed(Key::Escape)) {
            st.query.clear();
        }
    }
}

/// The tools the field over the Tool Sets finds, in the place of those of the tab; false when nothing is typed in it.
pub fn filtered(app: &mut CadApp, ui: &mut egui::Ui) -> bool {
    if app.tool_filter.query.trim().is_empty() {
        return false;
    }
    let mut st = std::mem::take(&mut app.tool_filter);
    let keys = if st.focus { move_keys(ui.ctx()) } else { Keys::default() };
    let chosen = results(ui, &mut st, keys);
    app.tool_filter = st;
    if let Some(pick) = chosen {
        app.tool_filter.query.clear();
        run(app, &pick);
    }
    true
}

#[derive(Clone, Copy, Default)]
struct Keys {
    down: bool,
    up: bool,
    enter: bool,
}

/// The arrows move along the list and Enter takes the line, while the keyboard stays in the field.
fn move_keys(ctx: &egui::Context) -> Keys {
    ctx.input_mut(|i| {
        let mut key = |k| i.consume_key(Modifiers::NONE, k);
        Keys { down: key(Key::ArrowDown), up: key(Key::ArrowUp), enter: key(Key::Enter) }
    })
}

/// The list of what is found, and what is taken in it.
fn results(ui: &mut egui::Ui, st: &mut SearchState, keys: Keys) -> Option<Pick> {
    let found = matches(&st.entries, &st.query);
    let last = found.len().saturating_sub(1);
    let at = (st.at.min(last) + usize::from(keys.down)).min(last).saturating_sub(usize::from(keys.up));
    let mut chosen = found.get(at).filter(|_| keys.enter).map(|e| e.pick.clone());
    if found.is_empty() && !st.query.trim().is_empty() {
        ui.label(crate::tl!("Nothing is called that."));
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (i, e) in found.iter().enumerate() {
            let line = ui.selectable_label(i == at, &e.label);
            if i == at && (keys.down || keys.up) {
                line.scroll_to_me(None);
            }
            if line.clicked() {
                chosen = Some(e.pick.clone());
            }
        }
    });
    st.at = at;
    chosen
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open_flag: &mut bool) {
    let Some(mut st) = app.tool_search.take() else {
        *open_flag = false;
        return;
    };
    let keys = move_keys(ctx);
    let mut keep = !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let mut chosen = None;
    egui::Window::new(crate::tl!("Find a Tool"))
        .open(&mut keep)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 90.0))
        .default_size(vec2(420.0, 360.0))
        .show(ctx, |ui| {
            let label = ui.label(crate::tl!("Name of the tool or element"));
            let field = ui.add(egui::TextEdit::singleline(&mut st.query).desired_width(f32::INFINITY)).labelled_by(label.id);
            if std::mem::take(&mut st.focus) {
                field.request_focus();
            }
            if field.changed() {
                st.at = 0;
            }
            chosen = results(ui, &mut st, keys);
        });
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

    /// Two lines of the list never read the same, or there is no telling which is which.
    #[test]
    fn no_two_tools_have_the_same_name() {
        for language in ["en", "fr"] {
            let all = crate::i18n::with_language(language, entries);
            let mut seen = std::collections::HashMap::new();
            let twice: Vec<String> = all
                .iter()
                .filter_map(|e| seen.insert(fold(&e.label), &e.pick).map(|first| format!("{}: {first:?}, {:?}", e.label, e.pick)))
                .collect();
            assert!(twice.is_empty(), "{language}: {twice:#?}");
        }
    }

    #[test]
    fn taking_a_line_starts_the_placement_of_that_element() {
        let mut app = CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        run(&mut app, &Pick::Device(DeviceKind::Recessed));
        assert_eq!(app.session.last_used.device.kind, DeviceKind::Recessed);
        assert!(app.session.active_command_id().is_some_and(|c| c.eq_ignore_ascii_case("elecdeviceadd")));
    }
}
