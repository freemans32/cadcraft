//! The Noise tab of the Checks window (DUCTNOISE): the noise of the units in each room, with what it was worked out from.

use egui::RichText;
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// What is typed in the tab.
#[derive(Clone, Debug)]
pub struct State {
    pub fan: &'static str,
    /// The maker's spectrum and what a silencer takes off: eight numbers, from 63 to 8000 Hz; empty for none.
    pub spectrum: String,
    pub silencer: String,
    pub internal: f64,
    pub reverberation: f64,
    pub distance: f64,
    pub limit: f64,
    pub result: Option<Value>,
}

impl Default for State {
    fn default() -> Self {
        State {
            fan: "backward",
            spectrum: String::new(),
            silencer: String::new(),
            internal: 0.0,
            reverberation: 0.5,
            distance: 1.5,
            limit: 35.0,
            result: None,
        }
    }
}

fn fan_label(name: &str) -> &'static str {
    match name {
        "forward" => "Centrifugal, forward-curved blades",
        "axial" => "Axial",
        _ => "Centrifugal, backward-curved blades",
    }
}

/// Eight numbers separated by spaces or semicolons, or nothing.
pub(crate) fn eight(text: &str) -> Result<Option<Vec<f64>>, String> {
    let words: Vec<&str> = text.split([' ', ';']).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Ok(None);
    }
    let list: Option<Vec<f64>> = words.iter().map(|w| w.replace(',', ".").parse().ok()).collect();
    list.filter(|l| l.len() == 8)
        .map(Some)
        .ok_or_else(|| crate::tl!("Eight numbers are needed, from 63 to 8000 Hz, separated by spaces.").to_string())
}

pub fn run(app: &mut CadApp) -> Result<(), String> {
    let st = &app.checks.noise;
    let p = json!({
        "fan": st.fan, "fanSpectrum": eight(&st.spectrum)?, "silencer": eight(&st.silencer)?,
        "internalPressure": st.internal, "reverberation": st.reverberation, "distance": st.distance, "limit": st.limit, "allLevels": app.quantities.all_levels,
    });
    app.checks.noise.result = None;
    app.run("ductnoise", p).map(|v| app.checks.noise.result = Some(v))
}

/// The fields; whether to work out again.
fn fields(st: &mut State, ui: &mut egui::Ui) -> bool {
    let mut again = false;
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(crate::tl!("Fan"));
        let list = egui::ComboBox::from_id_salt("noise_fan").width(230.0).selected_text(crate::i18n::t(fan_label(st.fan))).show_ui(ui, |ui| {
            for k in ["backward", "forward", "axial"] {
                again |= ui.selectable_value(&mut st.fan, k, crate::i18n::t(fan_label(k))).changed();
            }
        });
        list.response.labelled_by(l.id);
        for (label, v, range, speed, unit) in [
            ("Loss of the unit itself", &mut st.internal, 0.0..=5000.0, 10.0, " Pa"),
            ("Reverberation time", &mut st.reverberation, 0.1..=20.0, 0.05, " s"),
            ("Distance to the ear", &mut st.distance, 0.1..=100.0, 0.1, " m"),
            ("Limit", &mut st.limit, 0.0..=120.0, 1.0, " dB(A)"),
        ] {
            let l = ui.label(crate::i18n::t(label));
            again |= ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(unit)).labelled_by(l.id).changed();
        }
    });
    let bands = crate::tl!("63 125 250 500 1000 2000 4000 8000 Hz");
    for (label, text) in [("Maker's spectrum of the unit (dB)", &mut st.spectrum), ("What a silencer takes off (dB)", &mut st.silencer)] {
        ui.horizontal(|ui| {
            let l = ui.label(crate::i18n::t(label));
            again |= ui.add(egui::TextEdit::singleline(text).hint_text(bands).desired_width(300.0)).labelled_by(l.id).lost_focus();
        });
    }
    again | ui.button(crate::tl!("Check again")).clicked()
}

/// What the result rests on, in the colour of a warning.
fn notes(ui: &mut egui::Ui, r: &Value) {
    let warn = |ui: &mut egui::Ui, t: String| ui.label(RichText::new(t).color(Tokens::get().warn));
    let count = |k: &str| r[k].as_array().map_or(0, Vec::len);
    if r["ductsOnly"] == true {
        warn(ui, crate::tl!("Only the loss of the ducts is counted for the fan: the real noise is higher. Type the loss of the unit itself (filters, coils), or the maker's spectrum.").to_string());
    }
    let left = r["noFan"].as_u64().unwrap_or(0);
    if left > 0 {
        warn(ui, crate::tf!("{n} network(s) start on a riser: give the maker's spectrum to count them.", n = left));
    }
    if count("silentSilencers") > 0 {
        warn(
            ui,
            crate::tf!("{n} silencer(s) drawn count for nothing: type what they take off, above or in Properties.", n = count("silentSilencers")),
        );
    }
    if count("silentTerminals") > 0 {
        warn(
            ui,
            crate::tf!(
                "Noise of the terminals not counted: {n} of them have none. Type it in Properties, from the maker's sheet.",
                n = count("silentTerminals")
            ),
        );
    }
    if count("silentAccessories") > 0 {
        warn(
            ui,
            crate::tf!(
                "Noise of the dampers and boxes not counted: {n} of them have none. Type it in Properties, from the maker's sheet.",
                n = count("silentAccessories")
            ),
        );
    }
    if count("takenBare") > 0 {
        warn(
            ui,
            crate::tf!(
                "{n} flexible or lined duct(s) counted as bare steel, no value is known for them: the real noise is lower.",
                n = count("takenBare")
            ),
        );
    }
    if count("outside") > 0 {
        warn(ui, crate::tf!("{n} terminal(s) are in no room.", n = count("outside")));
    }
}

/// The contents of the tab; the objects to go to, and whether to work out again.
pub fn body(app: &mut CadApp, ui: &mut egui::Ui) -> (Option<Vec<Value>>, bool) {
    let again = fields(&mut app.checks.noise, ui);
    let mut go = None;
    let Some(r) = app.checks.noise.result.clone() else { return (go, again) };
    ui.label(crate::tl!(
        "An estimate of the noise of the units through the ducts, with that of the terminals, the dampers and the boxes whose maker's sheet was typed in Properties."
    ));
    notes(ui, &r);
    egui::Grid::new("checks_noise").striped(true).num_columns(7).show(ui, |ui| {
        for h in ["Room", "Level", "dB(A)", "NR", "Terminals", "Air speed", ""] {
            ui.strong(crate::i18n::t(h));
        }
        ui.end_row();
        for room in r["rooms"].as_array().into_iter().flatten() {
            let list: Vec<&Value> = room["terminals"].as_array().into_iter().flatten().collect();
            ui.label(room["name"].as_str().unwrap_or_default());
            ui.label(room["storey"].as_str().unwrap_or_default());
            let level = format!("{:.0}", room["dba"].as_f64().unwrap_or(0.0));
            // Not by the colour alone.
            ui.label(if room["over"] == true {
                RichText::new(crate::tf!("{l}, over the limit", l = level)).color(Tokens::get().warn)
            } else {
                RichText::new(level)
            });
            ui.label(format!("{:.0}", room["nr"].as_f64().unwrap_or(0.0)));
            let silent = list.iter().filter(|t| t["own"].is_null()).count();
            ui.label(if silent == 0 { list.len().to_string() } else { crate::tf!("{n}, {s} without their noise", n = list.len(), s = silent) });
            let speed = list.iter().filter_map(|t| t["velocity"].as_f64()).fold(0.0, f64::max);
            let speed = format!("{speed:.1} m/s");
            let fast = list.iter().any(|t| t["tooFast"] == true);
            ui.label(if fast {
                RichText::new(crate::tf!("{v}, louder than the unit", v = speed)).color(Tokens::get().warn)
            } else {
                RichText::new(speed)
            });
            if ui.button(crate::tl!("Show")).clicked() {
                go = Some(std::iter::once(room["room"].clone()).chain(list.iter().map(|t| t["duct"].clone())).collect());
            }
            ui.end_row();
        }
    });
    (go, again)
}
