//! The Electricity tab: the devices and the cables to draw, the circuits to name, check and size, the lighting to check against the code, and the
//! quantities. Every row starts a command (the same the command line, the menus and the control channel reach); the checks run at once and say what
//! they found on the command line.

use cadcraft_doc::{CableUsage, DeviceKind};
use egui::{Rect, Stroke, pos2, vec2};

use super::building::{header, open_id, row_tip, sections_id, separator};
use super::hvachelp;
use crate::CadApp;
use crate::theme::Tokens;

/// A small picture of `kind` in `r`, as it is drawn in plan.
pub(super) fn paint_device(p: &egui::Painter, r: Rect, kind: DeviceKind) {
    let t = Tokens::get();
    let s = Stroke::new(1.2, t.icon_accent);
    let c = r.center();
    let h = r.height() / 2.0;
    let line = |a: egui::Pos2, b: egui::Pos2| {
        p.line_segment([a, b], s);
    };
    match kind {
        k if k.is_fire() || k.is_fire_fighting() => paint_fire(p, r, k),
        DeviceKind::SocketDouble => {
            p.circle_stroke(c, h * 0.7, s);
            line(c + vec2(-h * 0.7, 0.0), c + vec2(h * 0.7, 0.0));
            for x in [-0.35, 0.35] {
                line(c + vec2(x * h, -h * 0.6), c + vec2(x * h, -h * 1.2));
            }
        }
        DeviceKind::Socket32A => {
            p.circle_stroke(c, h * 0.9, s);
            p.text(c, egui::Align2::CENTER_CENTER, "32", egui::FontId::proportional(8.0), t.icon_accent);
        }
        DeviceKind::SocketBlock | DeviceKind::FloorBox => {
            let floor = kind == DeviceKind::FloorBox;
            let size = if floor { vec2(h * 2.0, h * 2.0) } else { vec2(h * 2.8, h * 1.1) };
            p.rect_stroke(Rect::from_center_size(c, size), 0.0, s, egui::StrokeKind::Inside);
            p.circle_stroke(c - vec2(h * 0.45, 0.0), h * 0.3, s);
            p.rect_stroke(Rect::from_center_size(c + vec2(h * 0.45, 0.0), vec2(h * 0.6, h * 0.6)), 0.0, s, egui::StrokeKind::Inside);
        }
        DeviceKind::Socket | DeviceKind::SocketSpecial => {
            p.circle_stroke(c, h * 0.7, s);
            line(c + vec2(0.0, -h * 0.7), c + vec2(0.0, -h * 1.2));
            line(c + vec2(-h * 0.7, 0.0), c + vec2(h * 0.7, 0.0));
            if kind == DeviceKind::SocketSpecial {
                p.circle_stroke(c, h * 0.95, s);
            }
        }
        DeviceKind::Switch | DeviceKind::SwitchDouble | DeviceKind::SwitchTwoWay | DeviceKind::PushButton | DeviceKind::Dimmer => {
            p.circle_stroke(c + vec2(-3.0, 3.0), h * 0.4, s);
            line(c + vec2(-1.0, 1.0), c + vec2(h, -h));
            match kind {
                DeviceKind::SwitchDouble => line(c + vec2(-1.0, 5.0), c + vec2(h, h)),
                DeviceKind::SwitchTwoWay => line(c + vec2(h * 0.5, -h), c + vec2(h, -h * 0.5)),
                DeviceKind::PushButton => {
                    p.circle_filled(c + vec2(-3.0, 3.0), h * 0.2, t.icon_accent);
                }
                DeviceKind::Dimmer => {
                    p.add(egui::Shape::convex_polygon(
                        vec![c + vec2(-7.0, 7.0), c + vec2(1.0, 7.0), c + vec2(-3.0, 1.0)],
                        egui::Color32::TRANSPARENT,
                        s,
                    ));
                }
                _ => {}
            }
        }
        DeviceKind::WifiAccessPoint => {
            let from = c + vec2(0.0, h * 0.7);
            p.circle_filled(from, h * 0.16, t.icon_accent);
            for k in [0.6, 1.05, 1.5] {
                let arc = (0..=8).map(|i| from + egui::Vec2::angled(-(50.0 + 10.0 * i as f32).to_radians()) * h * k).collect();
                p.add(egui::Shape::line(arc, s));
            }
        }
        DeviceKind::Camera => {
            p.rect_stroke(Rect::from_center_size(c - vec2(h * 0.3, 0.0), vec2(h * 1.5, h)), 0.0, s, egui::StrokeKind::Inside);
            p.add(egui::Shape::closed_line(vec![c + vec2(h * 0.45, 0.0), c + vec2(h * 1.05, -h * 0.5), c + vec2(h * 1.05, h * 0.5)], s));
        }
        DeviceKind::BadgeReader | DeviceKind::Intercom => {
            p.rect_stroke(Rect::from_center_size(c, vec2(h * 1.3, h * 2.0)), 1.0, s, egui::StrokeKind::Inside);
            if kind == DeviceKind::BadgeReader {
                p.rect_stroke(Rect::from_center_size(c, vec2(h * 0.7, h * 0.45)), 0.0, s, egui::StrokeKind::Inside);
            } else {
                for y in [-0.6, -0.35, -0.1] {
                    line(c + vec2(-h * 0.35, y * h), c + vec2(h * 0.35, y * h));
                }
                p.circle_filled(c + vec2(0.0, h * 0.5), h * 0.17, t.icon_accent);
            }
        }
        DeviceKind::Presence | DeviceKind::DataOutlet => {
            let q = Rect::from_center_size(c, vec2(h * 2.0, h * 1.5));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                if kind == DeviceKind::Presence { "D" } else { "RJ" },
                egui::FontId::proportional(8.0),
                t.icon_accent,
            );
        }
        DeviceKind::Light => {
            p.circle_stroke(c, h, s);
            let d = h * 0.7;
            line(c + vec2(-d, -d), c + vec2(d, d));
            line(c + vec2(-d, d), c + vec2(d, -d));
        }
        DeviceKind::Recessed => {
            let q = Rect::from_center_size(c, vec2(h * 1.8, h * 1.8));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            line(q.left_top(), q.right_bottom());
            line(q.left_bottom(), q.right_top());
        }
        DeviceKind::DownLight => {
            p.circle_stroke(c, h, s);
            p.circle_stroke(c, h * 0.4, s);
        }
        DeviceKind::WallLight => {
            p.circle_stroke(c, h * 0.7, s);
            line(c + vec2(-h, h * 0.7), c + vec2(h, h * 0.7));
        }
        DeviceKind::StripLight => {
            let q = Rect::from_center_size(c, vec2(r.width(), h * 0.8));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            line(pos2(q.left(), c.y), pos2(q.right(), c.y));
        }
        DeviceKind::Emergency | DeviceKind::ExitSign => {
            let q = Rect::from_center_size(c, vec2(h * 2.4, h * 1.4));
            p.rect_stroke(q, 0.0, Stroke::new(1.2, egui::Color32::from_rgb(0x20, 0xb0, 0x50)), egui::StrokeKind::Inside);
            if kind == DeviceKind::ExitSign {
                line(c + vec2(-h, 0.0), c + vec2(h, 0.0));
                line(c + vec2(h, 0.0), c + vec2(h * 0.5, -h * 0.4));
                line(c + vec2(h, 0.0), c + vec2(h * 0.5, h * 0.4));
            } else {
                p.text(c, egui::Align2::CENTER_CENTER, "B", egui::FontId::proportional(8.0), egui::Color32::from_rgb(0x20, 0xb0, 0x50));
            }
        }
        DeviceKind::Panel => {
            let q = Rect::from_center_size(c, vec2(h * 2.2, h * 1.6));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            line(q.left_top(), q.right_bottom());
        }
        // A box with a line along its front and its letters.
        k => {
            let q = Rect::from_center_size(c, vec2(h * 2.2, h * 1.6));
            p.rect_stroke(q, 0.0, s, egui::StrokeKind::Inside);
            line(pos2(q.left(), q.bottom() - h * 0.3), pos2(q.right(), q.bottom() - h * 0.3));
            let letters = match k {
                DeviceKind::HybridInverter => "HYB",
                DeviceKind::SurgeBox => "SPD",
                _ => k.tag_prefix(),
            };
            p.text(c - vec2(0.0, h * 0.15), egui::Align2::CENTER_CENTER, letters, egui::FontId::proportional(h * 0.6), t.icon_accent);
        }
    }
}

/// A device of a fire alarm, in red.
fn paint_fire(p: &egui::Painter, r: Rect, kind: DeviceKind) {
    let red = super::thumbs::SAFETY_RED;
    let s = Stroke::new(1.2, red);
    let (c, h) = (r.center(), r.height() / 2.0);
    let letters = |t: &str| {
        p.text(c, egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(9.0), red);
    };
    match kind {
        DeviceKind::SmokeDetector | DeviceKind::HeatDetector => {
            p.circle_stroke(c, h, s);
            letters(if kind == DeviceKind::SmokeDetector { "F" } else { "T" });
        }
        DeviceKind::ManualCallPoint => {
            p.rect_stroke(Rect::from_center_size(c, vec2(h * 1.8, h * 1.8)), 0.0, s, egui::StrokeKind::Inside);
            p.circle_filled(c, h * 0.35, red);
        }
        DeviceKind::Extinguisher => {
            p.circle_stroke(c, h, s);
            letters("E");
        }
        DeviceKind::HoseReel => {
            p.rect_stroke(Rect::from_center_size(c, vec2(h * 2.0, h * 2.0)), 0.0, s, egui::StrokeKind::Inside);
            p.circle_stroke(c, h * 0.7, s);
            p.circle_stroke(c, h * 0.3, s);
        }
        DeviceKind::Sprinkler => {
            p.circle_stroke(c, h * 0.55, s);
            p.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], s);
            p.line_segment([c - vec2(0.0, h), c + vec2(0.0, h)], s);
        }
        DeviceKind::Siren => {
            let at = |x: f32, y: f32| c + vec2(x * h, y * h);
            p.add(egui::Shape::closed_line(vec![at(-0.4, -0.9), at(0.4, -0.9), at(0.4, -0.1), at(1.0, 0.9), at(-1.0, 0.9), at(-0.4, -0.1)], s));
        }
        DeviceKind::WarningLight => {
            p.circle_stroke(c, h * 0.45, s);
            for k in 0..8u8 {
                let d = egui::Vec2::angled(f32::from(k) * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * h * 0.65, c + d * h], s);
            }
        }
        _ => {
            p.rect_stroke(Rect::from_center_size(c, vec2(h * 2.2, h * 1.7)), 0.0, s, egui::StrokeKind::Inside);
            letters("CI");
        }
    }
}

/// A cable as a line with a bend, in the colour of its use.
fn paint_cable(p: &egui::Painter, r: Rect, usage: CableUsage) {
    let colour = match usage {
        CableUsage::Power => egui::Color32::from_rgb(0xd0, 0x30, 0x30),
        CableUsage::Lighting => egui::Color32::from_rgb(0xe0, 0xb0, 0x20),
        CableUsage::Data => egui::Color32::from_rgb(0x30, 0x90, 0xd0),
        CableUsage::Safety => egui::Color32::from_rgb(0x20, 0xb0, 0x50),
        CableUsage::Bus => egui::Color32::from_rgb(0x90, 0x60, 0xd0),
        CableUsage::Remote => egui::Color32::from_rgb(0xff, 0x6f, 0xb5),
        CableUsage::Earth => egui::Color32::from_rgb(0x9a, 0xc8, 0x20),
        CableUsage::Solar => egui::Color32::from_rgb(0xe0, 0x70, 0x10),
    };
    let s = Stroke::new(1.8, colour);
    let (a, b, c) = (pos2(r.left() + 2.0, r.bottom() - 3.0), pos2(r.center().x, r.bottom() - 3.0), pos2(r.right() - 2.0, r.top() + 3.0));
    p.line_segment([a, b], s);
    p.line_segment([b, c], s);
}

pub(super) fn paint_check(p: &egui::Painter, r: Rect) {
    let t = Tokens::get();
    let s = Stroke::new(1.6, t.icon_accent);
    let c = r.center();
    p.line_segment([c + vec2(-6.0, 0.0), c + vec2(-2.0, 4.0)], s);
    p.line_segment([c + vec2(-2.0, 4.0), c + vec2(7.0, -5.0)], s);
}

fn paint_size(p: &egui::Painter, r: Rect) {
    let t = Tokens::get();
    let s = Stroke::new(1.4, t.icon_accent);
    let c = r.center();
    p.line_segment([c + vec2(-8.0, 0.0), c + vec2(8.0, 0.0)], s);
    p.line_segment([c + vec2(-8.0, -4.0), c + vec2(-8.0, 4.0)], s);
    p.line_segment([c + vec2(8.0, -4.0), c + vec2(8.0, 4.0)], s);
}

fn paint_lux(p: &egui::Painter, r: Rect) {
    let t = Tokens::get();
    let s = Stroke::new(1.2, t.icon_accent);
    let c = r.center();
    p.circle_stroke(c, 3.5, s);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        p.line_segment([c + vec2(a.cos(), a.sin()) * 5.5, c + vec2(a.cos(), a.sin()) * 8.0], s);
    }
}

/// The body of the Electricity tab.
pub(super) fn body(app: &mut CadApp, ui: &mut egui::Ui) {
    let current = app.session.last_used.device.kind;
    let usage = app.session.last_used.cable.usage;
    let (mut sprinklers, mut rule): (Option<&'static str>, _) = (None, app.session.last_used.sprinkler);
    let mut chosen_device: Option<DeviceKind> = None;
    let mut chosen_usage: Option<CableUsage> = None;
    let mut trunking: Option<cadcraft_doc::TrunkingUsage> = None;
    let mut tray_fill = false;
    let mut start: Option<&'static str> = None;
    let (mut check, mut size, mut lighting, mut emergency) = (false, false, false, false);
    let mut rack: Option<cadcraft_doc::EquipmentKind> = None;
    let sections = std::mem::take(&mut app.ui.sections);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.data_mut(|d| {
            d.insert_temp(sections_id(), sections);
            d.insert_temp(open_id(), true);
        });
        let groups: [(&str, &[DeviceKind]); 9] = [
            (
                "Sockets and controls",
                &[
                    DeviceKind::Socket,
                    DeviceKind::SocketSpecial,
                    DeviceKind::Switch,
                    DeviceKind::SwitchDouble,
                    DeviceKind::SwitchTwoWay,
                    DeviceKind::PushButton,
                    DeviceKind::Dimmer,
                    DeviceKind::Presence,
                    DeviceKind::DataOutlet,
                ],
            ),
            ("Workstations", &[DeviceKind::SocketDouble, DeviceKind::SocketBlock, DeviceKind::FloorBox, DeviceKind::Socket32A]),
            ("Luminaires", &[DeviceKind::Light, DeviceKind::Recessed, DeviceKind::DownLight, DeviceKind::WallLight, DeviceKind::StripLight]),
            ("Safety", &[DeviceKind::Emergency, DeviceKind::ExitSign]),
            (
                "Fire alarm",
                &[
                    DeviceKind::SmokeDetector,
                    DeviceKind::HeatDetector,
                    DeviceKind::ManualCallPoint,
                    DeviceKind::Siren,
                    DeviceKind::WarningLight,
                    DeviceKind::FirePanel,
                ],
            ),
            ("Fire fighting", &[DeviceKind::Extinguisher, DeviceKind::HoseReel, DeviceKind::Sprinkler]),
            ("Networks and security", &[DeviceKind::WifiAccessPoint, DeviceKind::Camera, DeviceKind::BadgeReader, DeviceKind::Intercom]),
            ("Distribution", &[DeviceKind::Panel, DeviceKind::ChargingPoint]),
            (
                "Photovoltaics",
                &[
                    DeviceKind::StringInverter,
                    DeviceKind::HybridInverter,
                    DeviceKind::MicroInverter,
                    DeviceKind::Optimiser,
                    DeviceKind::DcBox,
                    DeviceKind::AcBox,
                    DeviceKind::JunctionBox,
                    DeviceKind::SurgeBox,
                    DeviceKind::EmergencyCutOff,
                    DeviceKind::WallBattery,
                    DeviceKind::FloorBattery,
                    DeviceKind::ProductionMeter,
                    DeviceKind::Gateway,
                    DeviceKind::EarthBar,
                ],
            ),
        ];
        let mut chosen_rack: Option<cadcraft_doc::EquipmentKind> = None;
        for (title, kinds) in groups {
            header(ui, title);
            for kind in kinds {
                if row_tip(ui, crate::i18n::t(kind.name()), "", Some("Electrical Device"), *kind == current, |p, r| paint_device(p, r, *kind)) {
                    chosen_device = Some(*kind);
                }
            }
            if title == "Fire fighting" {
                sprinklers = super::sprinklers::rows(ui, &mut rule);
            }
            ui.add_space(6.0);
            separator(ui);
        }
        header(ui, "Computer racks");
        for kind in [cadcraft_doc::EquipmentKind::WallRack, cadcraft_doc::EquipmentKind::FloorRack] {
            if row_tip(ui, crate::i18n::t(super::building::equipment_kind_label(kind)), "", None, false, |p, r| super::thumbs::paint_equipment(p, r, kind)) {
                chosen_rack = Some(kind);
            }
        }
        ui.add_space(6.0);
        separator(ui);
        rack = chosen_rack;
        header(ui, "Cables");
        for (u, label) in [
            (CableUsage::Power, "Power cable"),
            (CableUsage::Lighting, "Lighting cable"),
            (CableUsage::Data, "Data cable"),
            (CableUsage::Safety, "Safety cable"),
            (CableUsage::Remote, "Remote control cable"),
            (CableUsage::Earth, "Earth conductor"),
            (CableUsage::Solar, "Solar cable"),
        ] {
            if row_tip(ui, crate::i18n::t(label), "", Some("Cable"), u == usage, |p, r| paint_cable(p, r, u)) {
                chosen_usage = Some(u);
            }
        }
        if row_tip(
            ui,
            crate::i18n::t("Cable trunking"),
            crate::i18n::t("Trunking along a wall for the cables (60×40…): its elbows, tees and end caps are drawn by themselves, a coupler every 2 m. Vertical: a length rising or dropping at the last point."),
            Some("Trunking"),
            false,
            super::thumbs::paint_trunking,
        ) {
            trunking = Some(cadcraft_doc::TrunkingUsage::Electric);
        }
        header(ui, "Cable trays");
        for u in [cadcraft_doc::TrunkingUsage::PerforatedTray, cadcraft_doc::TrunkingUsage::WireTray] {
            if row_tip(
                ui,
                crate::i18n::t(u.label()),
                crate::i18n::t("A cable tray to scale, 50 to 600 mm wide: its elbows and tees are drawn by themselves, a joint every 3 m."),
                None,
                false,
                |p, r| super::thumbs::paint_tray(p, r, u),
            ) {
                trunking = Some(u);
            }
        }
        if row_tip(
            ui,
            crate::i18n::t("Cable Tray Fill"),
            crate::i18n::t("Says how full each cable tray is with the cables drawn in it, and gives these cables the laying letter of a tray (E, or F with one conductor)."),
            None,
            false,
            paint_check,
        ) {
            tray_fill = true;
        }
        if row_tip(
            ui,
            crate::i18n::t("Supports"),
            crate::i18n::t("Select the ducts, the pipes or the cable trays, then Enter: they are given supports (a trapeze, a clamp on a rod, a wall bracket or an H frame on two feet) every so far. They follow the run and are counted in the quantities."),
            Some("Supports"),
            false,
            super::thumbs::paint_supports,
        ) {
            start = Some("supports");
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Circuits");
        if row_tip(ui, crate::i18n::t("Assign to Circuit"), crate::i18n::t("Puts the selected devices, cables and equipment on one circuit."), Some("Assign to Circuit"), false, paint_check) {
            start = Some("circuitassign");
        }
        if row_tip(ui, crate::i18n::t("Check Circuits"), crate::i18n::t("Checks the load, the sections, the voltage drop and the short-circuit current of every circuit."), Some("Check Circuits"), false, paint_check) {
            check = true;
        }
        if row_tip(ui, crate::i18n::t("Size Circuits"), crate::i18n::t("Writes on the cables of each circuit the section it needs."), Some("Size Circuits"), false, paint_size) {
            size = true;
        }
        if row_tip(ui, crate::i18n::t("Check Lighting"), crate::i18n::t("Compares the illuminance of each space with the regulation's minimum."), Some("Check Lighting"), false, paint_lux) {
            lighting = true;
        }
        if row_tip(ui, crate::i18n::t("Check Emergency Lighting"), crate::i18n::t("Says where emergency lighting or an exit sign is missing."), Some("Check Emergency Lighting"), false, paint_lux) {
            emergency = true;
        }
        if row_tip(ui, crate::i18n::t("Circuit Legend"), crate::i18n::t("A row for each circuit: its colour, name, cable, length, power and breaker."), Some("Circuit Legend"), false, super::thumbs::paint_quantities) {
            start = Some("circuitlegend");
        }
        if row_tip(ui, crate::i18n::t("Single-Line Diagram"), crate::i18n::t("The boards with their breakers and, for each circuit, its breaker, cable and load."), Some("Single-Line Diagram"), false, super::thumbs::paint_quantities) {
            start = Some("singleline");
        }
        if row_tip(
            ui,
            crate::i18n::t("Electrical Riser"),
            crate::i18n::t("Draw the shaft where the cables go up or down between the floors. Name the circuit it carries: its vertical run (the height from floor to floor) is counted in the circuit's cable length, and the load of the other floors in its load."),
            Some("Electrical Riser"),
            false,
            super::thumbs::paint_riser,
        ) {
            start = Some("elecriser");
        }
        ui.add_space(6.0);
        separator(ui);
        header(ui, "Quantities");
        if row_tip(ui, crate::i18n::t("Electrical Quantities"), crate::i18n::t("The cables, devices, boards and loads of the level, for Excel."), Some("Electrical Quantities"), false, super::thumbs::paint_quantities) {
            start = Some("electakeoff");
        }
    });
    app.ui.sections = ui
        .data_mut(|d| {
            d.insert_temp(open_id(), true);
            d.remove_temp::<crate::sections::Sections>(sections_id())
        })
        .unwrap_or_default();
    hvachelp::show(ui.ctx());
    app.session.last_used.sprinkler = rule;
    if let Some(command) = sprinklers {
        super::sprinklers::run(app, command);
    } else if let Some(kind) = chosen_device {
        app.session.last_used.device.kind = kind;
        app.cmd.buffer.clear();
        app.start("elecdeviceadd");
    } else if let Some(kind) = rack {
        // The rack clicked becomes EQUIPMENTADD's kind, at its first model.
        app.session.last_used.equipment = cadcraft_engine::cmd::EquipmentLastUsed { kind, model: String::new() };
        app.cmd.buffer.clear();
        app.start("equipmentadd");
    } else if tray_fill {
        run_and_say(app, "trayfill", serde_json::json!({}), say_trays);
    } else if let Some(u) = trunking {
        super::building::use_trunking(&mut app.session.last_used.trunking, u);
        app.cmd.buffer.clear();
        app.start("trunkingadd");
    } else if let Some(u) = chosen_usage {
        app.session.last_used.cable.usage = u;
        app.cmd.buffer.clear();
        app.start("cableadd");
    } else if check {
        run_and_say(app, "circuitcheck", serde_json::json!({}), say_circuits);
    } else if size {
        run_and_say(app, "circuitsize", serde_json::json!({}), say_circuits);
    } else if lighting {
        run_and_say(app, "lightingcheck", serde_json::json!({}), say_lighting);
    } else if emergency {
        run_and_say(app, "emergencycheck", serde_json::json!({}), say_emergency);
    } else if let Some(id) = start {
        app.cmd.buffer.clear();
        app.start(id);
    }
}

fn run_and_say(app: &mut CadApp, command: &str, params: serde_json::Value, say: fn(&mut CadApp, &serde_json::Value)) {
    match app.run(command, params) {
        Ok(r) => say(app, &r),
        Err(e) => app.session.echo(e),
    }
}

/// Says how full each cable tray is.
fn say_trays(app: &mut CadApp, r: &serde_json::Value) {
    let trays: Vec<cadcraft_doc::TrayFill> = serde_json::from_value(r["trays"].clone()).unwrap_or_default();
    if trays.is_empty() {
        app.session.echo(crate::tl!("No cable tray: draw one, then the cables in it.").to_string());
        return;
    }
    for t in &trays {
        let fill = format!("{:.0}", t.fill_percent);
        app.session.echo(crate::tf!("{size}: {n} cable(s), {fill} % full (diameters estimated)", size = t.size, n = t.cables, fill = fill));
        if t.unknown > 0 {
            app.session.echo(crate::tf!("{size}: {n} cable(s) with no section yet, not counted", size = t.size, n = t.unknown));
        }
        if !t.ok {
            app.session.echo(match (t.enough_mm, t.reserve_percent) {
                (Some(w), Some(r)) => crate::tf!("{size}: the reserve of {r} % is not kept, {w} mm wide would do", size = t.size, r = r, w = w),
                (Some(w), None) => crate::tf!("{size}: too full, {w} mm wide would do", size = t.size, w = w),
                (None, _) => crate::tf!("{size}: too full, even 600 mm wide at this height", size = t.size),
            });
        }
    }
    let n = r["lettered"].as_u64().unwrap_or(0);
    if n > 0 {
        app.session.echo(crate::tf!("Cables given the laying letter of their tray: {n}", n = n));
    }
}

/// Says how many circuits there are and what is wrong with each that is not right.
fn say_circuits(app: &mut CadApp, r: &serde_json::Value) {
    let circuits = r["circuits"].as_array().cloned().unwrap_or_default();
    if circuits.is_empty() {
        app.session.echo(crate::tl!("No circuit: draw cables and devices on a named circuit first.").to_string());
        return;
    }
    let problems = r["problems"].as_u64().unwrap_or(0);
    app.session.echo(crate::tf!("Circuits: {n}, to correct: {p}", n = circuits.len(), p = problems));
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
        app.session.echo(w.to_string());
    }
}

/// Says where emergency lighting is missing, and what is left to check.
fn say_emergency(app: &mut CadApp, r: &serde_json::Value) {
    let problems = r["problems"].as_u64().unwrap_or(0);
    if r["spaces"].as_array().is_none_or(Vec::is_empty) {
        app.session.echo(crate::tl!("No space: draw spaces to check their emergency lighting.").to_string());
        return;
    }
    app.session.echo(crate::tf!("Emergency lighting: {p} space(s) to correct", p = problems));
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
        app.session.echo(w.to_string());
    }
    app.session
        .echo(crate::tl!("Checked by the arrêté du 14 décembre 2011 (workplaces). To be checked by the designer: the autonomy (an hour at the least) and the levels of NF EN 1838.").to_string());
}

/// Says each space with its illuminance against its minimum.
fn say_lighting(app: &mut CadApp, r: &serde_json::Value) {
    let spaces = r["spaces"].as_array().cloned().unwrap_or_default();
    if spaces.is_empty() {
        app.session.echo(crate::tl!("No space: draw spaces to check their lighting.").to_string());
        return;
    }
    for s in &spaces {
        app.session.echo(crate::tf!(
            "{space}: {lux} lux (minimum {min})",
            space = s["space"].as_str().unwrap_or(""),
            lux = s["lux"].as_f64().unwrap_or(0.0),
            min = s["minimumLux"].as_f64().unwrap_or(0.0)
        ));
    }
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
        app.session.echo(w.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use cadcraft_engine::Session;
    use egui_kittest::kittest::Queryable;

    fn tab(app: CadApp) -> egui_kittest::Harness<'static, CadApp> {
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 2800.0)).build_ui_state(move |ui, app: &mut CadApp| body(app, ui), app);
        h.run_steps(3);
        h
    }

    #[test]
    fn the_tab_lists_every_device_and_a_click_starts_the_command_with_it() {
        let mut h = tab(CadApp::new(Session::new(), Services::default()));
        for kind in DeviceKind::ALL {
            assert!(h.query_by_label(kind.name()).is_some(), "{}", kind.name());
        }
        h.get_by_label("Downlight").click();
        h.run_steps(3);
        assert_eq!(h.state().session.last_used.device.kind, DeviceKind::DownLight);
        assert!(h.state().session.running.is_some(), "the command is running");
        assert!(h.state().session.prompt_text().contains("device"), "{}", h.state().session.prompt_text());
    }

    #[test]
    fn the_tab_offers_the_computer_racks_and_a_click_starts_the_equipment_command_with_that_kind() {
        let mut h = tab(CadApp::new(Session::new(), Services::default()));
        assert!(h.query_by_label("Wall rack").is_some());
        h.get_by_label("Floor rack").click();
        h.run_steps(3);
        assert_eq!(h.state().session.last_used.equipment.kind, cadcraft_doc::EquipmentKind::FloorRack);
        assert!(h.state().session.running.is_some());
    }

    #[test]
    fn a_check_with_nothing_drawn_says_so_and_the_quantities_window_opens_from_the_command() {
        let mut h = tab(CadApp::new(Session::new(), Services::default()));
        h.get_by_label("Check Circuits").click();
        h.run_steps(3);
        let said = h.state().session.log.iter().any(|l| l.contains("No circuit"));
        assert!(said, "{:?}", h.state().session.log);
        let mut app = CadApp::new(Session::new(), Services::default());
        app.run("electakeoff", serde_json::Value::Null).unwrap();
        assert_eq!(app.ui.dialog.as_deref(), Some("quantities"));
        assert!(app.elec_dlg.as_ref().is_some_and(|s| s.takeoff.is_some()));
        // The JSON form still counts.
        assert!(app.run("electakeoff", serde_json::json!({})).unwrap()["circuits"].is_array());
    }
}
