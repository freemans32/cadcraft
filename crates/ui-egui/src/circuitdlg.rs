//! The "Water circuits" tab of the Quantities window: the loop the circulator works against, the water there is and the expansion vessel.

use egui::{RichText, TextEdit};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The settings: the key PIPECIRCUIT takes, the label, and why it matters.
const SETTINGS: [(&str, &str, &str); 5] = [
    (
        "staticHeight",
        "Height above the vessel (m)",
        "From the vessel to the highest point of the circuit: the expansion vessel cannot be worked out without it.",
    ),
    ("safetyValve", "Safety valve (bar)", "What the safety valve opens at; 3 bar when nothing is typed."),
    ("coldest", "Coldest water (°C)", "The water the circuit is filled with; 10 °C when nothing is typed."),
    (
        "hottest",
        "Hottest water (°C)",
        "The hottest the water gets; when nothing is typed, 80 °C, and 40 °C for chilled water, which warms up when it is stopped.",
    ),
    (
        "otherWater",
        "Water of the devices (l)",
        "What the generator, the units and the tanks hold, from their data sheets: only the water of the pipes is counted by itself.",
    ),
];

#[derive(Clone, Debug, Default)]
pub struct State {
    typed: [String; SETTINGS.len()],
    /// What was counted, and the drawing it was counted in.
    answer: Option<(u64, Value)>,
}

fn drawing(app: &CadApp) -> u64 {
    app.session.state().map_or(0, |s| s.uid)
}

pub fn refresh(app: &mut CadApp) {
    app.circuits.answer = None;
    let mut params = json!({});
    for ((key, label, _), text) in SETTINGS.iter().zip(&app.circuits.typed) {
        let text = text.trim().replace(',', ".");
        if text.is_empty() {
            continue;
        }
        let Some(n) = text.parse::<f64>().ok().filter(|n| n.is_finite()) else {
            (app.quantities.message, app.quantities.error) =
                (Some(crate::tf!("{what}: type a number", what = crate::i18n::t(label)).to_string()), true);
            return;
        };
        params[*key] = json!(n);
    }
    match app.run("pipecircuit", params) {
        Ok(v) => {
            app.circuits.answer = Some((drawing(app), v));
            app.quantities.message = None;
        }
        Err(e) => (app.quantities.message, app.quantities.error) = (Some(e), true),
    }
}

fn num(v: &Value, key: &str) -> String {
    v[key].as_f64().map_or_else(|| "?".into(), crate::ctrldlg::num)
}

pub fn body(app: &mut CadApp, ui: &mut egui::Ui) {
    let mut again = false;
    egui::Grid::new("circuit_settings").num_columns(4).show(ui, |ui| {
        for (i, ((_, label, why), text)) in SETTINGS.iter().zip(app.circuits.typed.iter_mut()).enumerate() {
            let l = ui.label(crate::i18n::t(label)).on_hover_text(crate::i18n::t(why));
            let r = ui.add(TextEdit::singleline(text).desired_width(70.0)).labelled_by(l.id).on_hover_text(crate::i18n::t(why));
            again |= r.lost_focus();
            if i % 2 == 1 {
                ui.end_row();
            }
        }
    });
    again |= ui.button(crate::tl!("Count again")).clicked();
    if again {
        refresh(app);
    }
    let here = drawing(app);
    if app.circuits.answer.as_ref().is_some_and(|a| a.0 != here) {
        refresh(app);
    }
    let Some((_, answer)) = app.circuits.answer.clone() else { return };
    let mut go = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let circuits = answer["circuits"].as_array().map(Vec::as_slice).unwrap_or_default();
        if circuits.is_empty() {
            ui.label(crate::tl!(
                "No water circuit was read: draw the pipes, and tick \"Starts at the source\" on the one that leaves the generator."
            ));
        }
        for (i, c) in circuits.iter().enumerate() {
            circuit(ui, i, c, &answer["supposed"], &mut go);
        }
    });
    if let Some(handles) = go
        && let Err(e) = crate::checksdlg::select_and_go(app, handles)
    {
        (app.quantities.message, app.quantities.error) = (Some(e), true);
    }
}

fn service_label(name: &str) -> &'static str {
    match name {
        "chilledWater" => "Chilled water",
        "hotWater" => "Heating water",
        _ => "Change-over water",
    }
}

fn circuit(ui: &mut egui::Ui, i: usize, c: &Value, supposed: &Value, go: &mut Option<Vec<Value>>) {
    let name = c["network"].as_str().unwrap_or("");
    let title = format!("{} {name}", crate::i18n::t(service_label(c["service"].as_str().unwrap_or(""))));
    egui::CollapsingHeader::new(RichText::new(title.trim()).strong()).id_salt(("circuit", i)).default_open(true).show(ui, |ui| {
        ui.label(crate::tf!("Carried: {kw} kW, {flow} m³/h", kw = num(c, "loadKw"), flow = num(c, "flowM3h")));
        ui.horizontal(|ui| {
            ui.strong(crate::tf!("Loss of the whole loop: {kpa} kPa ({m} m of water)", kpa = num(c, "lossKpa"), m = metres(&c["lossKpa"])));
            if ui.small_button(crate::tl!("Show")).on_hover_text(crate::tl!("Goes to the device whose loop loses the most.")).clicked() {
                *go = Some(vec![c["worst"].clone()]);
            }
        });
        let parts = crate::tf!(
            "Supply {s} kPa, return {r} kPa, generator and device {d} kPa",
            s = num(c, "supplyKpa"),
            r = num(c, "returnKpa"),
            d = num(c, "devicesKpa")
        );
        ui.label(parts);
        missing(ui, c, go);
        pumps(ui, c, go);
        vessel(ui, c, supposed, go);
    });
}

fn metres(kpa: &Value) -> String {
    crate::ctrldlg::num(kpa.as_f64().unwrap_or(0.0) / 9.81)
}

/// What the loop lacks, said so that its figure is not taken for the whole.
fn missing(ui: &mut egui::Ui, c: &Value, go: &mut Option<Vec<Value>>) {
    let warn = Tokens::get().warn;
    if c["returnSupposed"] == true {
        ui.label(RichText::new(crate::tl!("The return is not drawn: it is counted like the supply.")).color(warn));
    }
    if c["noSourceLoss"] == true {
        ui.label(
            RichText::new(crate::tl!("The loss of the generator is not given (properties of the pipe that starts at the source): counted 0."))
                .color(warn),
        );
    }
    let mut list = |key: &str, text: &dyn Fn(usize) -> String| {
        let Some(handles) = c[key].as_array().filter(|h| !h.is_empty()) else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new(text(handles.len())).color(warn));
            if ui.small_button(crate::tl!("Show")).clicked() {
                *go = Some(handles.clone());
            }
        });
    };
    list("noDeviceLoss", &|n| {
        crate::tf!("Devices whose loss is not given (properties of the pipe that ends there): {n}, counted 0", n = n).to_string()
    });
    if c["returnSupposed"] != true {
        list("unmatched", &|n| crate::tf!("Devices whose return was not found: {n}, the longest return is counted", n = n).to_string());
    }
}

/// How a circulator or a vessel does, in words and in colour.
fn verdict(ui: &mut egui::Ui, state: &Value, unknown: &str) {
    match state.as_str() {
        Some("enough") => ui.label(crate::tl!("Enough")),
        Some("short") => ui.label(RichText::new(crate::tl!("Not enough")).color(Tokens::get().warn).strong()),
        _ => ui.label(RichText::new(unknown).color(Tokens::get().warn)),
    };
}

fn pumps(ui: &mut egui::Ui, c: &Value, go: &mut Option<Vec<Value>>) {
    let list = c["pumps"].as_array().map(Vec::as_slice).unwrap_or_default();
    if list.is_empty() {
        ui.label(crate::tf!("No circulator drawn: it takes {flow} m³/h under {kpa} kPa", flow = num(c, "flowM3h"), kpa = num(c, "lossKpa")));
    }
    let unknown =
        if list.len() > 1 { crate::tl!("Several circulators: to check by hand") } else { crate::tl!("Its flow and its head are not both given") };
    for p in list {
        ui.horizontal(|ui| {
            ui.label(crate::tf!(
                "Circulator {name}: {flow} m³/h under {head} kPa, for {needs} m³/h under {loss} kPa",
                name = p["name"].as_str().unwrap_or(""),
                flow = num(p, "flowM3h"),
                head = num(p, "headKpa"),
                needs = num(p, "needsM3h"),
                loss = num(c, "lossKpa")
            ));
            verdict(ui, &p["state"], unknown);
            if ui.small_button(crate::tl!("Show")).clicked() {
                *go = Some(vec![p["handle"].clone()]);
            }
        });
    }
}

fn vessel(ui: &mut egui::Ui, c: &Value, supposed: &Value, go: &mut Option<Vec<Value>>) {
    let is_supposed = |key: &str| supposed.as_array().is_some_and(|a| a.iter().any(|k| k == key));
    ui.horizontal(|ui| {
        ui.label(crate::tf!("Water: {all} l, {pipes} l of it in the pipes", all = num(c, "waterL"), pipes = num(c, "pipeWaterL")));
        if is_supposed("otherWater") {
            ui.label(RichText::new(crate::tl!("The devices are not counted")).color(Tokens::get().warn));
        }
    });
    let v = &c["vessel"];
    if let Some(e) = v["error"].as_str() {
        let text = crate::tl!(
            "No expansion vessel does: the safety valve opens too soon for this height of water, or the hottest water is not hotter than the coldest."
        );
        ui.label(RichText::new(text).color(Tokens::get().warn)).on_hover_text(e);
    } else if v.is_null() {
        ui.label(RichText::new(crate::tl!("Expansion vessel: type the height above it.")).color(Tokens::get().warn));
    } else {
        ui.horizontal(|ui| {
            ui.strong(crate::tf!("Expansion vessel: {l} l at the least", l = v["volumeL"].as_f64().map_or(0.0, f64::ceil)));
            if ["safetyValve", "coldest", "hottest"].iter().any(|k| is_supposed(k)) {
                crate::supposed::mark(ui, crate::tl!("The valve or the temperatures were not typed: the usual ones are taken."));
            }
        });
        ui.label(crate::tf!(
            "The water swells by {l} l from {cold} to {hot} °C; gas inflated to {gas} bar, circuit filled to {fill} bar",
            l = num(v, "swellsL"),
            cold = num(c, "coldest"),
            hot = num(c, "hottest"),
            gas = num(v, "gasBar"),
            fill = num(v, "fillBar")
        ));
    }
    let drawn = &c["vesselDrawn"];
    if !drawn.is_null() {
        ui.horizontal(|ui| {
            ui.label(crate::tf!("Vessel drawn: {l} l", l = num(drawn, "volumeL")));
            let unknown = if drawn["volumeL"].is_null() { crate::tl!("Its volume is not given") } else { crate::tl!("Not compared") };
            verdict(ui, &drawn["state"], unknown);
            if ui.small_button(crate::tl!("Show")).clicked() {
                *go = Some(vec![drawn["handle"].clone()]);
            }
        });
    }
}
