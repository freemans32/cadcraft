//! perso-3d (FORK-3D.md): CADCraft 3D looks for its own releases, not CADCraft's, which have no 3D: a newer one is announced
//! with a button that opens its page. Nothing is installed by itself. The update library would offer to install, so the check
//! and its window are here; when to check, and the opt-outs, stay those of `updates_ui.rs`.

use std::sync::mpsc::{Receiver, channel};

/// This build: the version of CADCraft it carries, then the number of the 3D release. Raise the number with each release
/// (the tag `3d-v0.22.1-3` is number 3 of 0.22.1; a tag with no number is number 1).
pub(crate) const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "-2");

/// The fork's newest published release, and the page a user downloads it from.
const LATEST: &str = "https://api.github.com/repos/freemans32/cadcraft/releases/latest";
const PAGE: &str = "https://github.com/freemans32/cadcraft/releases/latest";

/// What a check found.
enum Found {
    Newer(String),
    Current,
    Failed,
}

/// The check asked for, and its answer while its window shows.
#[derive(Default)]
pub(crate) struct Check {
    started: bool,
    asked: bool,
    /// Asked for in the Help menu: it answers even with nothing newer.
    manual: bool,
    waiting: Option<Receiver<Found>>,
    found: Option<Found>,
}

/// `0.22.1-3`, or the tag `3d-v0.22.1-3`, as numbers that compare.
fn numbers(text: &str) -> Option<([u64; 3], u64)> {
    let text = text.strip_prefix("3d-v").unwrap_or(text);
    let (version, number) = text.split_once('-').unwrap_or((text, "1"));
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    Some((version, number.parse().ok()?))
}

/// The release tagged `tag`, when it is a 3D one newer than the build `running`, as it is named to the user.
fn newer(tag: &str, running: &str) -> Option<String> {
    let (found, this) = (numbers(tag.strip_prefix("3d-v")?)?, numbers(running)?);
    let ([a, b, c], n) = found;
    (found > this).then(|| format!("{a}.{b}.{c} ({n})"))
}

fn ask() -> Found {
    let text = craft_update::Http::new("CADCraft-3D/Update").and_then(|http| http.get_text(LATEST));
    match text {
        // No page: nothing is published yet.
        Ok(None) => Found::Current,
        Ok(Some(text)) => match craft_update::parse_github_release(&text, "freemans32/cadcraft") {
            Ok(release) => newer(&release.tag, VERSION).map_or(Found::Current, Found::Newer),
            Err(_) => Found::Failed,
        },
        Err(_) => Found::Failed,
    }
}

impl Check {
    /// Asked for in the menu: the next [`Check::tick`] looks.
    pub(crate) fn ask(&mut self) {
        self.manual = true;
        self.asked = true;
    }

    /// Starts the check asked for in the menu, or the one at startup, and takes its answer.
    pub(crate) fn tick(&mut self, ctx: &egui::Context, at_start: bool) {
        let manual = std::mem::take(&mut self.asked);
        let first = at_start && !std::mem::replace(&mut self.started, true);
        if (manual || first) && self.waiting.is_none() {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(ask());
                ctx.request_repaint();
            });
            (self.waiting, self.found) = (Some(rx), None);
        }
        let Some(found) = self.waiting.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.waiting = None;
        // At startup only a newer release is worth a window.
        if std::mem::take(&mut self.manual) || matches!(found, Found::Newer(_)) {
            self.found = Some(found);
        }
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) {
        let Some(found) = &self.found else { return };
        let mut open = true;
        let mut close = false;
        egui::Window::new(crate::tl!("Check for Updates"))
            .id(egui::Id::unique("perso3d.updates"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                match found {
                    Found::Newer(version) => {
                        ui.label(crate::tf!("CADCraft 3D {version} is available.", version = version));
                        ui.label(crate::tl!("Nothing is installed by itself: download it from its page."));
                    }
                    Found::Current => {
                        ui.label(crate::tl!("CADCraft 3D is up to date."));
                    }
                    Found::Failed => {
                        ui.label(crate::tl!("Could not check for updates."));
                    }
                }
                ui.horizontal(|ui| {
                    if matches!(found, Found::Newer(_)) && ui.button(crate::tl!("Download")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(PAGE));
                        close = true;
                    }
                    let label = if matches!(found, Found::Newer(_)) { crate::tl!("Later") } else { crate::tl!("Close") };
                    close |= ui.button(label).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                });
            });
        if close || !open {
            self.found = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_3d_release_is_announced() {
        assert_eq!(newer("3d-v0.22.1-3", "0.22.1-2").as_deref(), Some("0.22.1 (3)"));
        assert!(newer("3d-v0.22.1-10", "0.22.1-9").is_some());
        assert!(newer("3d-v0.23.0", "0.22.1-9").is_some());
        for tag in ["3d-v0.22.1-2", "3d-v0.22.1", "3d-v0.21.9-5", "v0.99.0", "3d-vnext"] {
            assert_eq!(newer(tag, "0.22.1-2"), None, "{tag}");
        }
        assert!(numbers(VERSION).is_some());
    }
}
