//! PIPESIZE from the palettes: what the plumbing is sized with, and what was found, said in the command line's history.

use cadcraft_hvac::{DrainUse, PipeMaterial, SupplyTube};
use serde_json::{Value, json};

use crate::CadApp;

fn usage_label(u: DrainUse) -> &'static str {
    match u {
        DrainUse::House => "House, offices",
        DrainUse::Collective => "Flats, hotel, school",
        DrainUse::Public => "Public toilets, showers",
        DrainUse::Laboratory => "Laboratory",
    }
}

fn tube_label(t: SupplyTube) -> &'static str {
    match t {
        SupplyTube::Multilayer => "Multilayer tube",
        SupplyTube::Copper => "Copper tube",
        SupplyTube::Pex => "PEX tube",
        SupplyTube::Pe => "PE pipe (outdoors)",
    }
}

pub(super) fn material_label(m: PipeMaterial) -> &'static str {
    match m {
        PipeMaterial::Steel => "Steel pipe",
        PipeMaterial::Copper => "Copper tube",
        PipeMaterial::Multilayer => "Multilayer tube",
    }
}

/// What the heating and chilled water pipes drawn next are made of.
pub(super) fn material_choice(ui: &mut egui::Ui, material: &mut PipeMaterial) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let l = ui.label(crate::i18n::t("Water pipes"));
        ui.add_space(6.0);
        egui::ComboBox::from_id_salt("pipe_material")
            .width(150.0)
            .selected_text(crate::i18n::t(material_label(*material)))
            .show_ui(ui, |ui| {
                for m in PipeMaterial::ALL {
                    ui.selectable_value(material, m, crate::i18n::t(material_label(m)));
                }
            })
            .response
            .labelled_by(l.id);
    });
}

/// The two choices the plumbing is sized with.
pub(super) fn choices(ui: &mut egui::Ui, usage: &mut DrainUse, tube: &mut SupplyTube) {
    let mut row = |label: &str, id: &str, shown: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0);
            let l = ui.label(crate::i18n::t(label));
            ui.add_space(6.0);
            egui::ComboBox::from_id_salt(id).width(150.0).selected_text(crate::i18n::t(shown)).show_ui(ui, |ui| add(ui)).response.labelled_by(l.id);
        });
    };
    row("Building", "plumbing_usage", usage_label(*usage), &mut |ui| {
        for u in [DrainUse::House, DrainUse::Collective, DrainUse::Public, DrainUse::Laboratory] {
            ui.selectable_value(usage, u, crate::i18n::t(usage_label(u)));
        }
    });
    row("Domestic water", "plumbing_tube", tube_label(*tube), &mut |ui| {
        for t in SupplyTube::ALL {
            ui.selectable_value(tube, t, crate::i18n::t(tube_label(t)));
        }
    });
}

/// Runs PIPESIZE, which asks nothing, and says what it did.
pub(super) fn run(app: &mut CadApp) {
    let last = &app.session.last_used.pipe;
    match app.run("pipesize", json!({ "usage": last.usage, "tube": last.tube })) {
        Ok(r) => {
            for net in r["networks"].as_array().into_iter().flatten() {
                app.session.echo(network(net));
                warnings(app, net);
            }
            warnings(app, &r);
        }
        Err(e) => app.session.echo(e),
    }
}

fn warnings(app: &mut CadApp, of: &Value) {
    for w in of["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        app.session.echo(w.to_string());
    }
}

fn network(net: &Value) -> String {
    let load = net["totalLoad"].as_f64().unwrap_or(0.0);
    let runs = net["runs"].as_array().map_or(0, Vec::len);
    let loss = format!("{:.1}", net["totalLoss"].as_f64().unwrap_or(0.0));
    match net["fixtures"].as_u64() {
        Some(fixtures) => {
            let service = cadcraft_doc::PipeService::parse(net["service"].as_str().unwrap_or("")).map_or("", |s| s.tag_code());
            let flow = format!("{:.2}", load / 3600.0);
            crate::tf!(
                "Plumbing sized, {service}: {n} pipe(s) for {fixtures} fixture(s), {flow} l/s together, {loss} kPa lost",
                service = service,
                n = runs,
                fixtures = fixtures,
                flow = flow,
                loss = loss
            )
            .to_string()
        }
        None => crate::tf!(
            "Pipes sized: {n} run(s), load {load}, pressure loss {loss} kPa, {fittings} of it in elbows and tees",
            n = runs,
            load = format!("{load:.1}"),
            loss = loss,
            fittings = format!("{:.1}", net["fittingLoss"].as_f64().unwrap_or(0.0))
        )
        .to_string(),
    }
}
