//! perso-3d (FORK-3D.md): the 3D tutorials that come with the app. Their pages are written beside the settings and opened in
//! the browser: no connection is needed.

use std::path::{Path, PathBuf};

use egui::RichText;

use crate::CadApp;
use crate::theme::Tokens;

const PAGES: [(&str, &[u8]); 5] = [
    ("index.html", include_bytes!("../../../docs/tutoriels-3d/index.html")),
    ("tuto-convertir-un-plan.html", include_bytes!("../../../docs/tutoriels-3d/tuto-convertir-un-plan.html")),
    ("tuto-projet-de-zero.html", include_bytes!("../../../docs/tutoriels-3d/tuto-projet-de-zero.html")),
    ("tuto-autres-ouvrages.html", include_bytes!("../../../docs/tutoriels-3d/tuto-autres-ouvrages.html")),
    ("plan-a-convertir.dwg", include_bytes!("../../../docs/tutoriels-3d/plan-a-convertir.dwg")),
];

/// Writes the pages into `dir` and gives the address of the first one.
fn write(dir: &Path) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in PAGES {
        std::fs::write(dir.join(name), bytes)?;
    }
    Ok(address(&dir.join(PAGES[0].0)))
}

/// `path` as a `file://` address: what an address cannot hold is written by its number.
fn address(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The button of the setup assistant's last step.
pub(crate) fn offer(app: &mut CadApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    ui.add_space(4.0);
    // A framed card in the accent colour, so that the offer is not read as one more line of the summary. The button stands beside
    // the words: under them it would fall below the assistant's window.
    let card = egui::Frame::new().fill(t.accent.gamma_multiply(0.16)).stroke(egui::Stroke::new(1.5, t.accent)).corner_radius(10).inner_margin(10);
    let start = card.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let label = RichText::new(format!("▶  {}", crate::tl!("Start the Tutorials"))).size(15.0).strong().color(egui::Color32::WHITE);
            let clicked = ui.add(egui::Button::new(label).fill(t.accent).corner_radius(8).min_size(egui::vec2(220.0, 44.0))).clicked();
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(crate::tl!("Get familiar with the tools")).size(17.0).strong().color(t.text));
                ui.add(egui::Label::new(RichText::new(crate::tl!("The tutorials come with CADCraft and open in your browser, without a connection.")).small().color(t.text)).wrap());
            });
            clicked
        })
        .inner
    });
    if start.inner {
        let dir: PathBuf = cadcraft_engine::settings_dir::current().unwrap_or_else(std::env::temp_dir).join("tutorials-3d");
        match write(&dir) {
            Ok(url) => ui.ctx().open_url(egui::OpenUrl::new_tab(url)),
            Err(e) => app.session.echo(crate::tf!("The tutorials could not be written: {e}", e = e)),
        }
    }
}
