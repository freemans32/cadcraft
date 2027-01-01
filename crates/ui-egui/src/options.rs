//! OPTIONS: the user's preferences, in one dialog and one JSON form.
//!
//! Typed (OPTIONS, OP), chosen from Tools ▸ Options… or, on macOS, CADCraft ▸ Settings… (⌘,),
//! OPTIONS opens the Options dialog ([`dialog`]). A JSON call never opens it: `options {}` reports
//! every preference and `options {"PICKBOX": 5, "modelBackground": "#ffffff"}` changes some (all
//! or nothing; `"reset": true` restores the defaults first). Upper-case names are the engine's
//! profile variables (`cadcraft_engine::cmd::options`); camel-case names are the interface's own:
//!
//! | name | value |
//! |---|---|
//! | `theme` | `"system"`, `"light"` or `"dark"` |
//! | `animations` | `"system"`, `"on"` or `"off"`: dialog and menu fades and smoothed scrolling |
//! | `interfaceLanguage` | `"auto"`, `"en"`, `"uk"`, `"pt-BR"`, `"de"`, `"es"`, `"cs"`, `"sk"`, `"ru"`, `"fr"`, `"zh"`, `"zh-TW"`, `"it"`, `"ko"`, `"sv"`, `"ar"`, `"he"`, `"hu"`, `"tr"`, `"bs"`, `"vi"`, `"el"`, `"ka"`, `"ta"`, `"nl"`, `"pt-PT"`, `"fi"`, `"bn"` or `"th"` |
//! | `saveFormat` | `"dxf"` or `"dwg"`: the format Save As suggests for new drawings |
//! | `saveVersion` | `"2000"` … `"2018"`: the version drawings with no file yet are saved in |
//! | `SAVETIME` | minutes between automatic saves, 0–600 (0: off) |
//! | `SAVEFILEPATH` | the folder automatic saves go to |
//! | `ISAVEBAK` | 1: saving over a drawing keeps the previous file as `<name>.bak` (default); 0: no backup |
//! | `hoverDetails` | when the cursor rests on an object with no command running, a card beside it shows the object's main measurements and layer (default); `false`: no card |
//! | `timeSensitiveRightClick` | a quick right-click is Enter (between commands it runs what was typed, or repeats the last command) and holding the button opens the shortcut menu (default); `false`: `rightClickCommand` decides while a command runs, `rightClickDefault` and `rightClickEdit` between commands |
//! | `rightClickDuration` | how long the right button is held to open the menu while a command runs, 100–2000 ms (250) |
//! | `rightClickDefault`, `rightClickEdit` | with the time-sensitive right-click off, a right-click with no command running and nothing (`Default`) or something (`Edit`) selected: `"menu"` (the shortcut menu, default) or `"repeat"` (enters what was typed, or repeats the last command) |
//! | `rightClickCommand` | a right-click while a command runs, with the time-sensitive right-click off: `"menu"` (default), `"enter"`, or `"menuWithOptions"` (the menu when the prompt has options, else Enter) |
//! | `modelLibrary`, `copyModels` | the folder the imported models are copied in (`""`: none), and whether they are |
//! | `commandOptions` | how the options of a command are shown where the interface language has words for them: `"letters"` (the word and the letters to type, default), `"word"`, `"both"` (the English word and the other) or `"english"` |
//! | `dockCommandLine` | the command line has a strip of its own below the drawing; `false`: it floats over the drawing (default) |
//! | `setupAtStart` | the setup assistant comes back at the next start (default); `false`: only from the Help menu |
//! | `systemCursor` | keep the system cursor visible over the drawing area |
//! | `systemTitleBar` | where the desktop leaves the window frame to the app (GNOME on Wayland), keep the desktop's frame instead of the framework's title bar with the window buttons |
//! | `historyLines` | command-line history lines, 0–12 |
//! | `commandLineWidth` | the floating command line's width in points, 360–8192; `null`: it follows the drawing area's (default) |
//! | `modelBackground`, `paperBackground` | `"#rrggbb"`, or `null` for the default |
//! | `selectionColor` | the colour selected objects are highlighted in: `"#rrggbb"`, or `null` for the theme's |
//! | `snapMarkerSize` | object snap marker size in points, 5–31 |
//! | `interfaceScale` | the interface's size, 0.5–3 (1: the system's own) |
//! | `lockedLayersUnselectable` | objects on locked layers can't be picked or selected, only snapped to (default `false`) |
//! | `dimStyle` | `{"DIMDEC": 2, "DIMDSEP": ","}`: dimension variables ([`DIM_OPTION_VARS`]) set on the current dimension style of the open drawing and kept for the drawings made from now on; reported as the current style's values |
//! | `dimDefaults` | the same kind of object, kept for new drawings only (`null` or `{}` forgets them) |
//! | `QNEWTEMPLATE` | the template file new drawings are made from (`""`: none) |
//! | `FONTALT` | the font that replaces a text style font that can't be found (`""`: the built-in one) |
//! | `FONTFALLBACK` | fonts searched for characters a text's font lacks, separated by commas |
//!
//! SAVETIME, SAVEFILEPATH and ISAVEBAK are the engine's save settings, kept with the autosave state
//! rather than in the profile.
//!
//! The profile variables, the user's ALIASEDIT aliases and the interface preferences survive
//! restarts: the host saves [`CadApp::profile_json`] under [`PROFILE_KEY`] next to the interface
//! prefs and restores it with [`CadApp::load_profile`].

mod advanced;
mod dialog;
mod dimensions;
mod locations;
pub mod setup;

pub use dialog::dialog;

use egui::Color32;
use serde_json::{Map, Value, json};

use cadcraft_engine::cmd::file::MAX_ALIAS_PROFILE_BYTES;

use crate::CadApp;
use crate::animation::AnimationPref;
use crate::theme::{self, ThemePref};

/// The host storage key for [`CadApp::profile_json`].
pub const PROFILE_KEY: &str = "cadcraft.profile";

/// The largest saved profile [`CadApp::load_profile`] reads: everything [`CadApp::profile_json`]
/// writes — a full ALIASEDIT alias set (up to [`MAX_ALIAS_PROFILE_BYTES`]) and the profile
/// variables, colours and interface preferences — plus the JSON around them. A valid profile is
/// never refused; anything larger is corrupt or hostile.
pub const MAX_PROFILE_BYTES: usize = MAX_ALIAS_PROFILE_BYTES + PROFILE_OVERHEAD_BYTES;

/// Room for the profile variables, the interface preferences and the JSON around them.
const PROFILE_OVERHEAD_BYTES: usize = 64 * 1024;

/// The longest SAVEFILEPATH the JSON form accepts.
const MAX_PATH_CHARS: usize = 1024;

/// Object snap marker sizes the Options dialog offers, in points.
pub const SNAP_MARKER_SIZES: std::ops::RangeInclusive<f32> = 5.0..=31.0;

/// Interface scales the JSON form accepts (1: the system's own size).
pub const INTERFACE_SCALES: std::ops::RangeInclusive<f32> = 0.5..=3.0;

/// The dimension variables the Options dialog and the `dimStyle` / `dimDefaults` JSON keys edit:
/// units and precision, the decimal separator, zero suppression, rounding, prefix and suffix,
/// angular units, text and arrow sizes.
pub const DIM_OPTION_VARS: &[&str] = &[
    "DIMLUNIT", "DIMDEC", "DIMDSEP", "DIMZIN", "DIMRND", "DIMLFAC", "DIMPOST", "DIMAUNIT", "DIMADEC", "DIMAZIN", "DIMFRAC", "DIMTXT", "DIMGAP",
    "DIMTAD", "DIMASZ", "DIMEXO", "DIMEXE", "DIMSCALE",
];

/// A `dimStyle` / `dimDefaults` object, checked: only [`DIM_OPTION_VARS`] (any case), and values a
/// dimension style takes. `null` is an empty object.
fn dim_map(key: &str, v: &Value) -> Result<Map<String, Value>, String> {
    let obj = match v {
        Value::Null => return Ok(Map::new()),
        Value::Object(o) => o,
        _ => return Err(format!("{key} must be an object of dimension variables")),
    };
    let mut out = Map::new();
    for (name, value) in obj {
        let n = name.trim().to_ascii_uppercase();
        if !DIM_OPTION_VARS.contains(&n.as_str()) {
            return Err(format!("{key}: {name} is not a dimension option ({})", DIM_OPTION_VARS.join(", ")));
        }
        out.insert(n, value.clone());
    }
    let rejected = cadcraft_engine::doc::DimStyle::default().apply_fields(&out);
    if !rejected.is_empty() {
        return Err(format!("{key}: invalid value for {}", rejected.join(", ")));
    }
    Ok(out)
}

/// How long a right-click may be held before it opens the menu, in milliseconds.
pub const RIGHT_CLICK_DURATIONS: std::ops::RangeInclusive<u32> = 100..=2000;

/// What a right-click does with no command running (Right-Click Customization's Default and Edit
/// modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IdleClick {
    /// Repeat the last command.
    Repeat,
    /// The shortcut menu.
    #[default]
    Menu,
}

impl IdleClick {
    pub const ALL: [IdleClick; 2] = [IdleClick::Repeat, IdleClick::Menu];

    /// The JSON name.
    pub fn as_str(self) -> &'static str {
        match self {
            IdleClick::Repeat => "repeat",
            IdleClick::Menu => "menu",
        }
    }

    pub fn parse(s: &str) -> Option<IdleClick> {
        IdleClick::ALL.into_iter().find(|c| c.as_str().eq_ignore_ascii_case(s.trim()))
    }
}

/// What a right-click does while a command runs with the time-sensitive right-click off
/// (Right-Click Customization's Command mode).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandClick {
    /// Enter.
    Enter,
    /// The shortcut menu, always.
    #[default]
    Menu,
    /// The shortcut menu when the prompt has options, else Enter.
    MenuWithOptions,
}

impl CommandClick {
    pub const ALL: [CommandClick; 3] = [CommandClick::Enter, CommandClick::Menu, CommandClick::MenuWithOptions];

    /// The JSON name.
    pub fn as_str(self) -> &'static str {
        match self {
            CommandClick::Enter => "enter",
            CommandClick::Menu => "menu",
            CommandClick::MenuWithOptions => "menuWithOptions",
        }
    }

    pub fn parse(s: &str) -> Option<CommandClick> {
        CommandClick::ALL.into_iter().find(|c| c.as_str().eq_ignore_ascii_case(s.trim()))
    }
}

/// How the options of a command are shown where the interface language has words for them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionWords {
    /// The word, then the letters to type: "Type (K)".
    #[default]
    Letters,
    /// The word alone.
    Word,
    /// The English word, then the other: "Kind = Type".
    Both,
    /// The English word alone.
    English,
}

impl OptionWords {
    pub const ALL: [OptionWords; 4] = [OptionWords::Letters, OptionWords::Word, OptionWords::Both, OptionWords::English];

    /// The JSON name.
    pub fn as_str(self) -> &'static str {
        match self {
            OptionWords::Letters => "letters",
            OptionWords::Word => "word",
            OptionWords::Both => "both",
            OptionWords::English => "english",
        }
    }

    pub fn parse(s: &str) -> Option<OptionWords> {
        OptionWords::ALL.into_iter().find(|c| c.as_str().eq_ignore_ascii_case(s.trim()))
    }
}

/// The interface's own preferences (the drafting ones are engine settings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiOptions {
    /// Model-space background; `None` keeps the theme's.
    pub model_background: Option<Color32>,
    /// The sheet colour on layout tabs; `None` is white.
    pub paper_background: Option<Color32>,
    /// Object snap marker size in points.
    pub snap_marker_size: f32,
    /// The selection highlight colour; `None` keeps the theme's.
    pub selection_color: Option<Color32>,
    /// A quick right-click is Enter and a held one opens the shortcut menu (AutoCAD's
    /// time-sensitive right-click). Between commands that Enter runs what was typed, or repeats
    /// the last command; with neither, the click opens the shortcut menu. Off:
    /// [`Self::right_click_command`] decides while a command runs, and [`Self::right_click_default`]
    /// and [`Self::right_click_edit`] between commands.
    pub time_sensitive_right_click: bool,
    /// How long the right button is held to open the menu while a command runs, in milliseconds.
    pub right_click_hold_ms: u32,
    /// A right-click with no command running and nothing selected (Default mode) or a selection
    /// (Edit mode), with the time-sensitive right-click off.
    pub right_click_default: IdleClick,
    pub right_click_edit: IdleClick,
    /// A right-click while a command runs, with the time-sensitive right-click off.
    pub right_click_command: CommandClick,
    /// The size of every menu, palette, dialog and the command line (1: the system's own).
    pub interface_scale: f32,
    /// Objects on locked layers can't be picked or selected; they are still snapped to.
    pub locked_unselectable: bool,
    /// Look for a newer release when the app starts and offer to install it (desktop). Off,
    /// only Help ▸ Check for Updates… looks.
    pub check_updates_at_start: bool,
    /// The setup assistant opens when the app starts.
    pub setup_at_start: bool,
    /// When the cursor rests on an object with no command running, show a card beside it with
    /// the object's main measurements and its layer.
    pub hover_details: bool,
    /// The command line has a strip of its own below the drawing instead of floating over it.
    pub dock_command_line: bool,
    /// How the options of a command are shown.
    pub option_words: OptionWords,
}

impl Default for UiOptions {
    fn default() -> Self {
        UiOptions {
            model_background: None,
            paper_background: None,
            snap_marker_size: theme::SNAP_MARKER,
            selection_color: None,
            time_sensitive_right_click: true,
            right_click_hold_ms: (crate::context_menu::HOLD_SECS * 1000.0) as u32,
            right_click_default: IdleClick::Menu,
            right_click_edit: IdleClick::Menu,
            right_click_command: CommandClick::Menu,
            interface_scale: 1.0,
            locked_unselectable: false,
            check_updates_at_start: true,
            setup_at_start: true,
            hover_details: true,
            dock_command_line: false,
            option_words: OptionWords::Letters,
        }
    }
}

impl UiOptions {
    /// What the drawing area paints with.
    pub fn canvas(&self) -> theme::Canvas {
        theme::Canvas {
            model: self.model_background,
            paper: self.paper_background,
            snap_marker: self.snap_marker_size,
            selection: self.selection_color,
        }
    }
}

/// `"#rrggbb"`.
pub fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Parse `"#rrggbb"` (the `#` is optional).
pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| h.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok());
    Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?))
}

fn color_json(c: Option<Color32>) -> Value {
    c.map_or(Value::Null, |c| json!(hex(c)))
}

/// Open the dialog for a typed or menu-invoked OPTIONS; run the JSON form for a call with
/// parameters. `None` if `id` isn't OPTIONS.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if !matches!(id, "options" | "op" | "preferences") {
        return None;
    }
    if params.is_null() {
        app.ui.dialog = Some("options".into());
        return Some(Ok(Value::Null));
    }
    Some(run_json(app, params))
}

/// The interface preferences a JSON call may set, parsed before anything changes.
#[derive(Default)]
struct UiChanges {
    theme: Option<ThemePref>,
    animations: Option<AnimationPref>,
    palette_sections: Option<crate::sections::SectionsMode>,
    language: Option<crate::i18n::Preference>,
    save_format: Option<crate::SaveFormat>,
    system_cursor: Option<bool>,
    system_title_bar: Option<bool>,
    history_lines: Option<usize>,
    cmdline_width: Option<Option<f32>>,
    model_background: Option<Option<Color32>>,
    paper_background: Option<Option<Color32>>,
    selection_color: Option<Option<Color32>>,
    snap_marker_size: Option<f32>,
    save_version: Option<crate::SaveVersion>,
    savetime: Option<u32>,
    savefilepath: Option<String>,
    isavebak: Option<bool>,
    time_sensitive_right_click: Option<bool>,
    hover_details: Option<bool>,
    dock_command_line: Option<bool>,
    option_words: Option<OptionWords>,
    model_library: Option<String>,
    copy_models: Option<bool>,
    setup_at_start: Option<bool>,
    right_click_hold_ms: Option<u32>,
    right_click_default: Option<IdleClick>,
    right_click_edit: Option<IdleClick>,
    right_click_command: Option<CommandClick>,
    interface_scale: Option<f32>,
    locked_unselectable: Option<bool>,
    /// The refrigerant tube sizes a new link starts with, mm (`Some(None)`: the built-in size): liquid, gas, high/low-pressure gas.
    refrigerant: [Option<Option<f64>>; 3],
    dim_style: Option<Map<String, Value>>,
    dim_defaults: Option<Map<String, Value>>,
    font_alt: Option<String>,
    font_fallback: Option<String>,
    check_updates_at_start: Option<bool>,
}

/// A colour setting of the JSON form: `"#rrggbb"`, or null for the theme's own.
fn color_param(key: &str, v: &Value) -> Result<Option<Color32>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => parse_hex(s).map(Some).ok_or_else(|| format!("{key} must be \"#rrggbb\" or null")),
        _ => Err(format!("{key} must be \"#rrggbb\" or null")),
    }
}

/// Read one interface key of the OPTIONS JSON form into `c`: `Ok(true)` when it is one, `Ok(false)`
/// for a key that belongs to the engine, an error for a bad value.
fn parse_ui(key: &str, v: &Value, c: &mut UiChanges) -> Result<bool, String> {
    let text = || v.as_str().ok_or_else(|| format!("{key} must be text"));
    match key {
        "theme" => c.theme = Some(ThemePref::parse(text()?).ok_or("theme must be system, light or dark")?),
        "animations" => c.animations = Some(AnimationPref::parse(text()?).ok_or("animations must be system, on or off")?),
        "paletteSections" => {
            c.palette_sections = Some(crate::sections::SectionsMode::parse(text()?).ok_or("paletteSections must be open, closed or remember")?)
        }
        "interfaceLanguage" => {
            c.language = Some(
                crate::i18n::Preference::parse(text()?).ok_or_else(|| format!("interfaceLanguage must be {}", crate::i18n::Preference::codes()))?,
            )
        }
        "refrigerantLiquid" | "refrigerantGas" | "refrigerantHpGas" => {
            let i = REFRIGERANT_KEYS.iter().position(|k| *k == key).unwrap_or(0);
            let bad = || format!("{key} must be a tube size in inches (3/8, 1 1/8), in millimetres, or null");
            c.refrigerant[i] = Some(match v {
                Value::Null => None,
                Value::String(t) if t.trim().is_empty() => None,
                Value::Number(n) => Some(n.as_f64().filter(|x| x.is_finite() && *x > 0.0).ok_or_else(bad)?),
                Value::String(t) => Some(cadcraft_doc::parse_refrigerant_size(t).ok_or_else(bad)?),
                _ => return Err(bad()),
            });
        }
        "saveFormat" => c.save_format = Some(crate::SaveFormat::parse(text()?).ok_or("saveFormat must be dxf or dwg")?),
        "systemCursor" => c.system_cursor = Some(v.as_bool().ok_or("systemCursor must be true or false")?),
        "systemTitleBar" => c.system_title_bar = Some(v.as_bool().ok_or("systemTitleBar must be true or false")?),
        "historyLines" => {
            let n = v.as_u64().filter(|n| *n <= crate::cmdline::MAX_LINES as u64).ok_or("historyLines must be a whole number from 0 to 12")?;
            c.history_lines = Some(n as usize);
        }
        "commandLineWidth" => {
            c.cmdline_width = Some(match v {
                Value::Null => None,
                _ => Some(
                    v.as_f64()
                        .map(|n| n as f32)
                        .filter(|n| crate::cmdline::BAR_WIDTHS.contains(n))
                        .ok_or("commandLineWidth must be from 360 to 8192, or null")?,
                ),
            });
        }
        "modelBackground" => c.model_background = Some(color_param(key, v)?),
        "paperBackground" => c.paper_background = Some(color_param(key, v)?),
        "selectionColor" => c.selection_color = Some(color_param(key, v)?),
        "snapMarkerSize" => {
            let n = v.as_f64().filter(|n| SNAP_MARKER_SIZES.contains(&(*n as f32)) && n.is_finite()).ok_or("snapMarkerSize must be from 5 to 31")?;
            c.snap_marker_size = Some(n as f32);
        }
        "interfaceScale" => {
            let n = v.as_f64().filter(|n| n.is_finite() && INTERFACE_SCALES.contains(&(*n as f32))).ok_or("interfaceScale must be from 0.5 to 3")?;
            c.interface_scale = Some(n as f32);
        }
        "saveVersion" => {
            let name = v.as_str().map_or_else(|| v.to_string(), str::to_string);
            c.save_version = Some(crate::SaveVersion::parse(name.trim()).ok_or("saveVersion must be 2000, 2004, 2007, 2010, 2013 or 2018")?);
        }
        "timeSensitiveRightClick" => c.time_sensitive_right_click = Some(v.as_bool().ok_or("timeSensitiveRightClick must be true or false")?),
        "dimStyle" => c.dim_style = Some(dim_map(key, v)?),
        "dimDefaults" => c.dim_defaults = Some(dim_map(key, v)?),
        "dockCommandLine" => c.dock_command_line = Some(v.as_bool().ok_or("dockCommandLine must be true or false")?),
        "commandOptions" => c.option_words = Some(OptionWords::parse(text()?).ok_or("commandOptions must be letters, word, both or english")?),
        "modelLibrary" => c.model_library = Some(setting_text(key, v)?),
        "copyModels" => c.copy_models = Some(v.as_bool().ok_or("copyModels must be true or false")?),
        "hoverDetails" => c.hover_details = Some(v.as_bool().ok_or("hoverDetails must be true or false")?),
        "rightClickDuration" => {
            let (lo, hi) = (f64::from(*RIGHT_CLICK_DURATIONS.start()), f64::from(*RIGHT_CLICK_DURATIONS.end()));
            let n =
                v.as_f64().filter(|n| n.is_finite() && (lo..=hi).contains(n)).ok_or("rightClickDuration must be from 100 to 2000 milliseconds")?;
            c.right_click_hold_ms = Some(n.round() as u32);
        }
        "rightClickDefault" => c.right_click_default = Some(IdleClick::parse(text()?).ok_or("rightClickDefault must be menu or repeat")?),
        "rightClickEdit" => c.right_click_edit = Some(IdleClick::parse(text()?).ok_or("rightClickEdit must be menu or repeat")?),
        "rightClickCommand" => {
            c.right_click_command = Some(CommandClick::parse(text()?).ok_or("rightClickCommand must be menu, enter or menuWithOptions")?)
        }
        "lockedLayersUnselectable" => c.locked_unselectable = Some(v.as_bool().ok_or("lockedLayersUnselectable must be true or false")?),
        "setupAtStart" => c.setup_at_start = Some(v.as_bool().ok_or("setupAtStart must be true or false")?),
        "checkUpdatesAtStart" => c.check_updates_at_start = Some(v.as_bool().ok_or("checkUpdatesAtStart must be true or false")?),
        k if k.eq_ignore_ascii_case("SAVETIME") => {
            let max = cadcraft_engine::autosave::MAX_SAVETIME;
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=f64::from(max)).contains(n))
                .ok_or_else(|| format!("SAVETIME must be from 0 to {max} minutes"))?;
            c.savetime = Some(n.round() as u32);
        }
        // The engine's own setting (OPTIONS keeps it in the profile); checked here as the other
        // file settings are, then passed on.
        k if k.eq_ignore_ascii_case("QNEWTEMPLATE") => {
            setting_text(key, v)?;
            return Ok(false);
        }
        k if k.eq_ignore_ascii_case("FONTALT") => c.font_alt = Some(setting_text(key, v)?),
        k if k.eq_ignore_ascii_case("FONTFALLBACK") => c.font_fallback = Some(setting_text(key, v)?),
        k if k.eq_ignore_ascii_case("SAVEFILEPATH") => {
            let p = v.as_str().map(str::trim).filter(|p| p.chars().count() <= MAX_PATH_CHARS && !p.chars().any(char::is_control));
            c.savefilepath = Some(p.ok_or("SAVEFILEPATH must be a folder path")?.to_string());
        }
        k if k.eq_ignore_ascii_case("ISAVEBAK") => {
            let on = v.as_bool().or_else(|| v.as_i64().filter(|n| matches!(n, 0 | 1)).map(|n| n == 1));
            c.isavebak = Some(on.ok_or("ISAVEBAK must be 0 or 1")?);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// A file path or font names: text of at most [`MAX_PATH_CHARS`] characters, no control characters.
fn setting_text(key: &str, v: &Value) -> Result<String, String> {
    v.as_str()
        .map(str::trim)
        .filter(|p| p.chars().count() <= MAX_PATH_CHARS && !p.chars().any(char::is_control))
        .map(str::to_string)
        .ok_or_else(|| format!("{} must be text of at most {MAX_PATH_CHARS} characters", key.to_ascii_uppercase()))
}

/// The interface preferences as the JSON form reports them.
fn ui_json(app: &CadApp) -> Map<String, Value> {
    let o = &app.options;
    let mut m = Map::new();
    m.insert("theme".into(), json!(app.ui.theme.as_str()));
    m.insert("animations".into(), json!(app.ui.animations.as_str()));
    m.insert("paletteSections".into(), json!(app.ui.sections.mode.as_str()));
    m.insert("interfaceLanguage".into(), json!(app.ui.interface_language.code()));
    m.insert("saveFormat".into(), json!(app.ui.save_format.as_str()));
    m.insert("systemCursor".into(), json!(app.ui.system_cursor));
    m.insert("systemTitleBar".into(), json!(app.ui.system_title_bar));
    m.insert("historyLines".into(), json!(app.ui.history_lines));
    m.insert("commandLineWidth".into(), json!(app.ui.cmdline_width));
    m.insert("modelBackground".into(), color_json(o.model_background));
    m.insert("paperBackground".into(), color_json(o.paper_background));
    m.insert("selectionColor".into(), color_json(o.selection_color));
    m.insert("snapMarkerSize".into(), json!(o.snap_marker_size));
    m.insert("interfaceScale".into(), json!(o.interface_scale));
    for (key, mm) in REFRIGERANT_KEYS.iter().zip(refrigerant_defaults(app)) {
        m.insert((*key).into(), json!(mm));
    }
    m.insert("saveVersion".into(), json!(app.ui.save_version));
    m.insert("SAVETIME".into(), json!(cadcraft_engine::autosave::savetime()));
    m.insert("SAVEFILEPATH".into(), json!(cadcraft_engine::autosave::savefilepath()));
    m.insert("ISAVEBAK".into(), json!(i32::from(cadcraft_engine::autosave::isavebak())));
    m.insert("timeSensitiveRightClick".into(), json!(o.time_sensitive_right_click));
    m.insert("dimStyle".into(), Value::Object(current_dim_style(app)));
    m.insert("dimDefaults".into(), Value::Object(app.session.dim_defaults.clone()));
    m.insert("FONTALT".into(), json!(cadcraft_fonts::ttf::font_alt()));
    m.insert("FONTFALLBACK".into(), json!(cadcraft_fonts::ttf::fallback_fonts()));
    m.insert("hoverDetails".into(), json!(o.hover_details));
    m.insert("dockCommandLine".into(), json!(o.dock_command_line));
    m.insert("commandOptions".into(), json!(o.option_words.as_str()));
    m.insert("modelLibrary".into(), json!(app.session.models.folder.as_deref().unwrap_or_default()));
    m.insert("copyModels".into(), json!(app.session.models.copy));
    m.insert("rightClickDuration".into(), json!(o.right_click_hold_ms));
    m.insert("rightClickDefault".into(), json!(o.right_click_default.as_str()));
    m.insert("rightClickEdit".into(), json!(o.right_click_edit.as_str()));
    m.insert("rightClickCommand".into(), json!(o.right_click_command.as_str()));
    m.insert("lockedLayersUnselectable".into(), json!(o.locked_unselectable));
    m.insert("setupAtStart".into(), json!(o.setup_at_start));
    m.insert("checkUpdatesAtStart".into(), json!(o.check_updates_at_start));
    m
}

/// The name of the open drawing's current dimension style.
pub fn current_dim_style_name(app: &CadApp) -> Option<String> {
    app.session.doc().ok().map(|d| d.header.str("DIMSTYLE", "Standard"))
}

/// [`DIM_OPTION_VARS`] as the open drawing's current dimension style has them (empty with no
/// drawing).
pub fn current_dim_style(app: &CadApp) -> Map<String, Value> {
    let Ok(d) = app.session.doc() else { return Map::new() };
    let Some(style) = d.dim_style(&d.header.str("DIMSTYLE", "Standard")) else { return Map::new() };
    let fields = serde_json::to_value(style).unwrap_or(Value::Null);
    cadcraft_engine::doc::DIMVARS
        .iter()
        .filter(|(var, _)| DIM_OPTION_VARS.contains(var))
        .filter_map(|(var, field)| fields.get(*field).map(|v| ((*var).to_string(), v.clone())))
        .collect()
}

/// Every preference: the interface's and the engine's profile variables.
pub fn report(app: &CadApp) -> Value {
    let mut m = ui_json(app);
    if let Value::Object(engine) = cadcraft_engine::cmd::options::profile(&app.session) {
        m.extend(engine);
    }
    Value::Object(m)
}

/// `dimDefaults` replaces the defaults for new drawings, then `dimStyle` is merged in.
fn keep_dim_defaults(app: &mut CadApp, defaults: Option<Map<String, Value>>, style: Option<Map<String, Value>>) {
    if let Some(defaults) = defaults {
        app.session.set_dim_defaults(defaults);
    }
    if let Some(style) = style {
        let mut defaults = app.session.dim_defaults.clone();
        defaults.extend(style);
        app.session.set_dim_defaults(defaults);
    }
}

/// The OPTIONS JSON form: validate everything, then change it.
fn run_json(app: &mut CadApp, params: &Value) -> Result<Value, String> {
    let Some(obj) = params.as_object() else { return Err("options: expected an object".into()) };
    let mut ui = UiChanges::default();
    let mut engine = Map::new();
    for (k, v) in obj {
        if !parse_ui(k, v, &mut ui)? {
            engine.insert(k.clone(), v.clone());
        }
    }
    let reset = engine.get("reset").and_then(Value::as_bool) == Some(true);
    // The drawing's style before everything else: the drawing can refuse it (a bad value, or a
    // dimension outside REFEDIT's working set), and then nothing at all was applied. The engine
    // checks its part (and refuses unknown names) next; if it refuses, the drawing is put back as
    // it was, with its undo and redo steps and those of a waiting command or routine (not by
    // Undo: with UNDO Control None no step was recorded, and an undone step would stay on the
    // redo stack).
    let kept = match &ui.dim_style {
        Some(style) if !style.is_empty() => app.session.checkpoint(),
        _ => None,
    };
    let put_back = |app: &mut CadApp| {
        if let Some(kept) = kept {
            app.session.restore_checkpoint(kept);
        }
    };
    if let Some(style) = &ui.dim_style
        && let Err(e) = set_current_dim_style(app, style)
    {
        put_back(app);
        return Err(e);
    }
    if let Err(e) = app.session.execute("options", &Value::Object(engine)) {
        put_back(app);
        return Err(e.to_string());
    }
    if reset {
        reset_ui(app);
    }
    app.apply_file_settings(&ui);
    if let Some(t) = ui.theme {
        app.ui.theme = t;
    }
    if let Some(a) = ui.animations {
        app.ui.animations = a;
    }
    if let Some(m) = ui.palette_sections {
        app.ui.sections.set_mode(m);
    }
    if let Some(l) = ui.language {
        app.ui.interface_language = l;
    }
    if let Some(f) = ui.save_format {
        app.ui.save_format = f;
    }
    if let Some(b) = ui.system_cursor {
        app.ui.system_cursor = b;
    }
    if let Some(b) = ui.system_title_bar {
        app.ui.system_title_bar = b;
    }
    if let Some(n) = ui.history_lines {
        app.ui.history_lines = n;
    }
    if let Some(w) = ui.cmdline_width {
        app.ui.cmdline_width = w;
    }
    if let Some(c) = ui.model_background {
        app.options.model_background = c;
    }
    if let Some(c) = ui.paper_background {
        app.options.paper_background = c;
    }
    if let Some(c) = ui.selection_color {
        app.options.selection_color = c;
    }
    if let Some(n) = ui.snap_marker_size {
        app.options.snap_marker_size = n;
    }
    if let Some(n) = ui.interface_scale {
        app.options.interface_scale = n;
    }
    let pipe = &mut app.session.last_used.pipe;
    for (i, c) in ui.refrigerant.iter().enumerate() {
        if let Some(mm) = *c {
            *[&mut pipe.liquid_mm, &mut pipe.gas_mm, &mut pipe.gas2_mm][i] = mm;
        }
    }
    if let Some(v) = ui.save_version {
        app.ui.save_version = v.year().to_string();
    }
    if let Some(m) = ui.savetime {
        cadcraft_engine::autosave::set_savetime(m);
    }
    if let Some(p) = &ui.savefilepath {
        cadcraft_engine::autosave::set_savefilepath(p);
    }
    if let Some(b) = ui.isavebak {
        cadcraft_engine::autosave::set_isavebak(b);
    }
    if let Some(b) = ui.time_sensitive_right_click {
        app.options.time_sensitive_right_click = b;
    }
    if let Some(b) = ui.locked_unselectable {
        app.options.locked_unselectable = b;
    }

    if let Some(b) = ui.hover_details {
        app.options.hover_details = b;
    }
    if let Some(b) = ui.dock_command_line {
        app.options.dock_command_line = b;
    }
    app.options.option_words = ui.option_words.unwrap_or(app.options.option_words);
    apply_right_click(&mut app.options, &ui);
    if let Some(b) = ui.check_updates_at_start {
        app.options.check_updates_at_start = b;
    }
    keep_dim_defaults(app, ui.dim_defaults, ui.dim_style);
    Ok(report(app))
}

/// The option keys of the refrigerant tube sizes a new link starts with: liquid, gas, high/low-pressure gas.
pub(crate) const REFRIGERANT_KEYS: [&str; 3] = ["refrigerantLiquid", "refrigerantGas", "refrigerantHpGas"];

/// The sizes a new refrigerant link starts with, mm (`None`: the built-in one).
pub(crate) fn refrigerant_defaults(app: &CadApp) -> [Option<f64>; 3] {
    let p = &app.session.last_used.pipe;
    [p.liquid_mm, p.gas_mm, p.gas2_mm]
}

/// Set `style` on the open drawing's current dimension style: a value the drawing refuses is an
/// error, with the drawing possibly changed ([`run_json`] puts it back).
fn set_current_dim_style(app: &mut CadApp, style: &Map<String, Value>) -> Result<(), String> {
    if style.is_empty() {
        return Ok(());
    }
    if let Some(name) = current_dim_style_name(app) {
        let mut params = style.clone();
        params.insert("name".into(), json!(name));
        params.insert("current".into(), json!(true));
        let r = app.session.execute("dimstyle", &Value::Object(params)).map_err(|e| e.to_string())?;
        if let Some(ignored) = r.get("ignored").and_then(Value::as_array).filter(|a| !a.is_empty()) {
            let names: Vec<String> = ignored.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).collect();
            return Err(format!("dimStyle: invalid value for {}", names.join(", ")));
        }
    }
    Ok(())
}

/// Right-Click Customization's settings (the time-sensitive switch aside) from `c`.
fn apply_right_click(o: &mut UiOptions, c: &UiChanges) {
    if let Some(ms) = c.right_click_hold_ms {
        o.right_click_hold_ms = ms;
    }
    if let Some(m) = c.right_click_default {
        o.right_click_default = m;
    }
    if let Some(m) = c.right_click_edit {
        o.right_click_edit = m;
    }
    if let Some(m) = c.right_click_command {
        o.right_click_command = m;
    }
}

/// The interface preferences back to their defaults (the interface language stays).
fn reset_ui(app: &mut CadApp) {
    // Everything interface, back to its defaults: a hidden menu bar, tool bar, palettes or
    // panels and a rearranged panel layout come back — once the menu bar is hidden there may be
    // no other way to reach the toggles (#1240). The interface language stays; the open dialog,
    // the start tab, the recent files and the remembered folders are state, not preferences, and
    // stay too. The user's keyboard shortcuts are their own customisation, which Window > Reset
    // Palettes keeps as well: a reset meant to bring a bar back must not lose them.
    let (language, dialog, start_tab) = (app.ui.interface_language, app.ui.dialog.take(), app.ui.start_tab);
    let recent_files = std::mem::take(&mut app.ui.recent_files);
    let shortcuts = std::mem::take(&mut app.ui.shortcuts);
    let (last_lisp_dir, last_pgp_dir) = (app.ui.last_lisp_dir.take(), app.ui.last_pgp_dir.take());
    app.ui = crate::UiState {
        interface_language: language,
        dialog,
        start_tab,
        recent_files,
        shortcuts,
        last_lisp_dir,
        last_pgp_dir,
        ..Default::default()
    };
    // Where the host has no native menu bar the in-window one is the only menu: the reset must
    // leave it in place (#1240).
    app.ui.in_window_menu = !app.native_menus;
    // The Dimensions and Files tabs' settings go back to theirs: no saved dimension defaults
    // for new drawings, no alternate or fallback font (the engine's reset clears the template).
    app.session.set_dim_defaults(Map::new());
    let none = || Some(String::new());
    app.apply_file_settings(&UiChanges { font_alt: none(), font_fallback: none(), ..UiChanges::default() });
    app.ui.system_cursor = app.system_cursor_default;
    app.options = UiOptions::default();
}

impl CadApp {
    /// The user profile kept across restarts, as JSON for the host's storage ([`PROFILE_KEY`]):
    /// the engine's profile variables, the user's aliases (ALIASEDIT, not drawing data) and the
    /// interface preferences the interface prefs ([`CadApp::prefs_json`]) and the desktop
    /// workspace file (panels, command line) do not already keep.
    pub fn profile_json(&self) -> String {
        #[cfg_attr(not(feature = "3d"), expect(unused_mut))]
        let mut profile = json!({
            "version": 1,
            "sysvars": cadcraft_engine::cmd::options::profile(&self.session),
            "aliases": cadcraft_engine::cmd::file::alias_profile(),
            "systemCursor": self.ui.system_cursor,
            "modelBackground": color_json(self.options.model_background),
            "paperBackground": color_json(self.options.paper_background),
            "selectionColor": color_json(self.options.selection_color),
            "snapMarkerSize": self.options.snap_marker_size,
            "timeSensitiveRightClick": self.options.time_sensitive_right_click,
            "hoverDetails": self.options.hover_details,
            "dockCommandLine": self.options.dock_command_line,
            "commandOptions": self.options.option_words.as_str(),
            "modelLibrary": self.session.models.folder.as_deref().unwrap_or_default(),
            "copyModels": self.session.models.copy,
            "rightClickDuration": self.options.right_click_hold_ms,
            "rightClickDefault": self.options.right_click_default.as_str(),
            "rightClickEdit": self.options.right_click_edit.as_str(),
            "rightClickCommand": self.options.right_click_command.as_str(),
            "interfaceScale": self.options.interface_scale,
            "lockedLayersUnselectable": self.options.locked_unselectable,
            "dimDefaults": self.session.dim_defaults,
            "FONTALT": cadcraft_fonts::ttf::font_alt(),
            "FONTFALLBACK": cadcraft_fonts::ttf::fallback_fonts(),
            "setupAtStart": self.options.setup_at_start,
            "checkUpdatesAtStart": self.options.check_updates_at_start,
        });
        // perso-3d (FORK-3D.md): what draws the realistic 3D style.
        #[cfg(feature = "3d")]
        {
            profile["render3dEngine"] = crate::gpu3d::engine().into();
            profile["render3dQuality"] = crate::gpu3d::quality_key().into();
        }
        profile.to_string()
    }

    /// Restore a profile saved by [`Self::profile_json`]. Unknown, malformed or out-of-range
    /// entries are skipped; a profile from a newer version still restores what it can.
    pub fn load_profile(&mut self, json: &str) {
        if json.len() > MAX_PROFILE_BYTES {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(json) else { return };
        #[cfg(feature = "3d")]
        {
            // perso-3d (FORK-3D.md): an unknown name leaves the choice as it is.
            v.get("render3dEngine").and_then(Value::as_str).map(crate::gpu3d::set_engine);
            v.get("render3dQuality").and_then(Value::as_str).map(crate::gpu3d::set_quality);
        }
        if let Some(vars) = v.get("sysvars") {
            cadcraft_engine::cmd::options::restore(&mut self.session, vars);
        }
        // A profile from before QNEWTEMPLATE was an engine setting kept it at the top level.
        let in_sysvars = v.get("sysvars").and_then(Value::as_object).is_some_and(|m| m.keys().any(|k| k.eq_ignore_ascii_case("QNEWTEMPLATE")));
        if !in_sysvars && let Some(t) = v.get("QNEWTEMPLATE").and_then(|t| setting_text("QNEWTEMPLATE", t).ok()) {
            cadcraft_engine::cmd::options::restore(&mut self.session, &json!({ "QNEWTEMPLATE": t }));
        }
        // The user's aliases (ALIASEDIT) are settings, not drawing data; a malformed section is
        // skipped by the engine without touching the aliases already in use.
        if let Some(aliases) = v.get("aliases") {
            cadcraft_engine::cmd::file::restore_aliases(aliases);
        }
        let mut c = UiChanges::default();
        for key in [
            "systemCursor",
            "modelBackground",
            "paperBackground",
            "selectionColor",
            "snapMarkerSize",
            "timeSensitiveRightClick",
            "hoverDetails",
            "dockCommandLine",
            "commandOptions",
            "modelLibrary",
            "copyModels",
            "rightClickDuration",
            "rightClickDefault",
            "rightClickEdit",
            "rightClickCommand",
            "interfaceScale",
            "lockedLayersUnselectable",
            "dimDefaults",
            "FONTALT",
            "FONTFALLBACK",
            "checkUpdatesAtStart",
            "setupAtStart",
        ] {
            if let Some(value) = v.get(key) {
                let _ = parse_ui(key, value, &mut c);
            }
        }
        // A saved `false` leaves the host's default (`set_system_cursor_default`) in place.
        if c.system_cursor == Some(true) {
            self.ui.system_cursor = true;
        }
        if let Some(bg) = c.model_background {
            self.options.model_background = bg;
        }
        if let Some(bg) = c.paper_background {
            self.options.paper_background = bg;
        }
        if let Some(sel) = c.selection_color {
            self.options.selection_color = sel;
        }
        if let Some(b) = c.locked_unselectable {
            self.options.locked_unselectable = b;
        }
        if let Some(n) = c.snap_marker_size {
            self.options.snap_marker_size = n;
        }
        if let Some(b) = c.time_sensitive_right_click {
            self.options.time_sensitive_right_click = b;
        }
        if let Some(b) = c.hover_details {
            self.options.hover_details = b;
        }
        if let Some(b) = c.dock_command_line {
            self.options.dock_command_line = b;
        }
        if let Some(w) = c.option_words {
            self.options.option_words = w;
        }
        apply_right_click(&mut self.options, &c);
        if let Some(n) = c.interface_scale {
            self.options.interface_scale = n;
        }
        if let Some(b) = c.check_updates_at_start {
            self.options.check_updates_at_start = b;
        }
        self.apply_file_settings(&c);
        if let Some(defaults) = c.dim_defaults {
            self.session.restore_dim_defaults(defaults);
        }
    }

    /// The Files tab's settings (process-wide): the default template and the font substitutes. A
    /// font change redraws the text.
    fn apply_file_settings(&mut self, c: &UiChanges) {
        if let Some(folder) = &c.model_library {
            self.session.models.folder = Some(folder.clone()).filter(|f| !f.is_empty());
        }
        self.session.models.copy = c.copy_models.unwrap_or(self.session.models.copy);
        self.options.setup_at_start = c.setup_at_start.unwrap_or(self.options.setup_at_start);
        if let Some(name) = &c.font_alt {
            cadcraft_fonts::ttf::set_font_alt(name);
        }
        if let Some(list) = &c.font_fallback {
            cadcraft_fonts::ttf::set_fallback_fonts(list);
        }
        if c.font_alt.is_some() || c.font_fallback.is_some() {
            self.session.touch();
        }
    }
}

/// Hand the drawing the preferences it needs as a view (not an edit: a drawing without changes
/// stays without changes): objects on locked layers selectable or not.
pub fn sync_view(app: &mut CadApp) {
    let want = app.options.locked_unselectable;
    let Ok(st) = app.session.state_mut() else { return };
    if st.doc.locked_unselectable == want {
        return;
    }
    // In the Block Editor `doc` is the editor's drawing: it follows too, and its own record of
    // unsaved changes stays as it was (the drawing itself follows once the editor closes).
    let clean = if st.block_edit.is_some() { !st.block_unsaved() } else { !st.is_dirty() };
    std::sync::Arc::make_mut(&mut st.doc).locked_unselectable = want;
    if clean {
        let doc = st.doc.clone();
        match st.block_edit.as_mut() {
            Some(b) => b.saved = doc,
            None => st.saved = doc,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colours_round_trip_and_bad_ones_are_refused() {
        let c = Color32::from_rgb(0x12, 0xab, 0xff);
        assert_eq!(parse_hex(&hex(c)), Some(c));
        assert_eq!(parse_hex("FFFFFF"), Some(Color32::WHITE));
        for bad in ["#+f+0+0", "", "#fff", "#gggggg", "#12345678", "#ééé", "#1234567"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn idle_and_command_clicks_parse_their_names() {
        for c in IdleClick::ALL {
            assert_eq!(IdleClick::parse(c.as_str()), Some(c));
        }
        for c in CommandClick::ALL {
            assert_eq!(CommandClick::parse(c.as_str()), Some(c));
        }
        assert_eq!(IdleClick::parse("enter"), None);
        assert_eq!(CommandClick::parse("repeat"), None);
    }
}
