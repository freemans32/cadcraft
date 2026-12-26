//! What the heating load is made of, for its window: a line for each part of the building that loses heat, with its make-up, its U, where that U comes
//! from and its watts; what the period of construction still decides; and what the drawing lacks for the load to be right.

use cadcraft_doc::{BareZone, HeatLoad, HeatLoadSettings, HeatMethod, LossKind, LossPart, LossSource, WallStyle};
use egui::RichText;

use crate::palettes::objects::opening_thermal::glazing_label;
use crate::theme::Tokens;

/// The widest the make-up of a part gets before it goes on the next line.
const MAKE_UP_WIDTH: f32 = 330.0;
/// The most zones without a room said one by one.
const MOST_ZONES: usize = 4;

fn kind_label(k: LossKind) -> &'static str {
    match k {
        LossKind::OuterWall => crate::tl!("Outer wall"),
        LossKind::UnheatedWall => crate::tl!("Wall to an unheated room"),
        LossKind::CoolerWall => crate::tl!("Wall to a cooler room"),
        LossKind::Roof => crate::tl!("Roof"),
        LossKind::Floor => crate::tl!("Lowest floor"),
        LossKind::Window => crate::tl!("Windows"),
        LossKind::Door => crate::tl!("Doors"),
    }
}

/// The layers of a style with their thickness, mm: « Render 15, Concrete block 200, … ».
pub fn make_up(style: &WallStyle) -> String {
    let layers = style.components.iter().filter(|c| c.thickness > 0.0).map(|c| {
        let mm = format!("{}", c.thickness);
        // Some names say the thickness already.
        if c.name.split_whitespace().any(|w| w == mm) { crate::i18n::t(&c.name).to_string() } else { format!("{} {mm}", crate::i18n::t(&c.name)) }
    });
    layers.collect::<Vec<_>>().join(", ")
}

fn source_label(p: &LossPart, s: &HeatLoadSettings) -> String {
    match p.source {
        LossSource::Layers => crate::tl!("layers of the plan").to_string(),
        LossSource::Typed => crate::tl!("typed").to_string(),
        LossSource::Period => crate::tf!("year: {y}", y = crate::i18n::t(s.period.name())),
        LossSource::Chosen => crate::tl!("your choice").to_string(),
        LossSource::Estimate => crate::tl!("estimate").to_string(),
    }
}

fn made_of(p: &LossPart) -> String {
    match (&p.style, p.frame, p.glazing, p.door) {
        (Some(s), ..) => make_up(s),
        (_, Some(f), Some(g), _) => format!("{}, {}", crate::i18n::t(f.material()), crate::i18n::t(glazing_label(g))),
        (_, _, _, Some(d)) => crate::i18n::t(d.describe()).to_string(),
        _ if matches!(p.kind, LossKind::Window) => crate::tl!("not described").to_string(),
        _ => crate::tl!("not drawn").to_string(),
    }
}

/// The U typed for the parts such as `p`, and the value it starts with; `None` when nothing typed in this window changes the part.
fn typed_u<'a>(p: &LossPart, s: &'a mut HeatLoadSettings, l: &HeatLoad) -> Option<(&'a mut Option<f64>, f64)> {
    let known = p.source == LossSource::Layers;
    match p.kind {
        LossKind::OuterWall => Some((&mut s.wall_u, p.u)),
        LossKind::UnheatedWall | LossKind::CoolerWall => (!known).then_some((&mut s.inner_u, p.u)),
        LossKind::Roof => Some((&mut s.roof_u, p.u)),
        // The U of the floor itself: what the ground adds is worked out from it.
        LossKind::Floor => Some((&mut s.floor_u, l.coefficients.floor.value)),
        LossKind::Window => (!p.own).then_some((&mut s.window_u, p.u)),
        LossKind::Door => (!p.own).then_some((&mut s.door_u, p.u)),
    }
}

/// The table of the parts; whether a U was typed, and the style to open with whether it is a slab's.
pub fn table(ui: &mut egui::Ui, s: &mut HeatLoadSettings, l: &HeatLoad) -> (bool, Option<(WallStyle, bool)>) {
    let (mut changed, mut open) = (false, None);
    if l.rooms.is_empty() {
        return (false, None);
    }
    if s.method == HeatMethod::Express {
        ui.label(crate::tl!("The express method counts the volume and its G only, not the parts one by one."));
        return (false, None);
    }
    let warn = Tokens::get().warn;
    egui::ScrollArea::horizontal().id_salt("hl_parts_scroll").show(ui, |ui| {
        egui::Grid::new("heatload_parts").striped(true).num_columns(7).show(ui, |ui| {
            for h in ["Envelope part", "m²", "Make-up (mm)", "U", "Where the U comes from", "W", "Type a U"] {
                // « W » alone is the west elsewhere.
                ui.strong(if h == "W" { h } else { crate::i18n::t(h) });
            }
            ui.end_row();
            for (i, p) in l.parts.iter().enumerate() {
                ui.label(kind_label(p.kind));
                ui.label(format!("{:.1}", p.area_m2));
                ui.horizontal_top(|ui| {
                    if let Some(style) = &p.style {
                        let slab = matches!(p.kind, LossKind::Roof | LossKind::Floor);
                        let b = ui.small_button(crate::tl!("Style")).on_hover_text(crate::tf!("Opens {s}", s = crate::i18n::style(&style.name)));
                        if b.clicked() {
                            open = Some((style.clone(), slab));
                        }
                    }
                    ui.scope(|ui| {
                        ui.set_max_width(MAKE_UP_WIDTH);
                        ui.add(egui::Label::new(made_of(p)).wrap());
                    });
                });
                ui.label(format!("{:.2}", p.u));
                let from = RichText::new(source_label(p, s));
                match p.source {
                    LossSource::Period | LossSource::Estimate => {
                        let r = ui.label(from.color(warn));
                        if p.style.is_some() {
                            r.on_hover_text(crate::tl!(
                                "A style is drawn there, but the material of one of its layers is not known: open the style to see which."
                            ));
                        }
                    }
                    _ => {
                        ui.label(from);
                    }
                }
                ui.label(format!("{:.0}", p.watts));
                ui.horizontal(|ui| changed |= type_u(ui, i, p, s, l));
                ui.end_row();
            }
        });
    });
    (changed, open)
}

/// The box that gives a part a U by hand, on its line.
fn type_u(ui: &mut egui::Ui, i: usize, p: &LossPart, s: &mut HeatLoadSettings, l: &HeatLoad) -> bool {
    let known = p.source == LossSource::Layers;
    let (wall, for_all) = (p.kind == LossKind::OuterWall, s.wall_u_for_all);
    let Some((v, start)) = typed_u(p, s, l) else { return false };
    // A wall that keeps the U of its layers is not one the U typed for the others is on.
    let mut on = v.is_some() && !(wall && known && !for_all);
    let name = crate::tf!("Type a U: {p}", p = kind_label(p.kind));
    let tip = if wall && known {
        crate::tl!("For every outer wall, in place of their layers.")
    } else {
        crate::tl!("For all the parts of this kind whose layers are not known.")
    };
    let r = ui.push_id(("hl_u", i), |ui| ui.checkbox(&mut on, "")).inner.on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &name));
    let mut changed = r.changed();
    if changed {
        *v = on.then_some(start);
    }
    if on && let Some(x) = v {
        let d = ui.push_id(("hl_ux", i), |ui| ui.add(egui::DragValue::new(x).range(0.0..=10.0).speed(0.01).max_decimals(2))).inner;
        changed |= d.labelled_by(r.id).changed();
    }
    if r.changed() && wall {
        s.wall_u_for_all = on && known;
    }
    changed
}

/// What the year of construction decides in this drawing.
pub fn period_note(l: &HeatLoad) -> String {
    let u = l.period_use();
    if u.is_empty() {
        return crate::tl!("The year is of no use here: every part is described.").to_string();
    }
    let mut on: Vec<String> = u.parts.iter().map(|k| kind_label(*k).to_lowercase()).collect();
    on.extend(u.bridges.then(|| crate::tl!("thermal bridges").to_string()));
    on.extend(u.express.then(|| crate::tl!("the G of the express method").to_string()));
    crate::tf!("The year is used here for: {what}", what = on.join(", "))
}

/// What a click on a warning asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Go to this zone on the plan.
    Show(BareZone),
    /// Make a room of it.
    Room(BareZone),
}

/// What makes the load wrong or doubtful, above the results. `units`: the double-flow units drawn.
pub fn warnings(ui: &mut egui::Ui, l: &HeatLoad, units: &[(String, Option<f64>)]) -> Option<Ask> {
    let warn = Tokens::get().warn;
    let say = |ui: &mut egui::Ui, text: String| ui.label(RichText::new(format!("⚠ {text}")).color(warn));
    let s = &l.settings;
    let mut ask = None;
    if l.rooms.is_empty() {
        return None;
    }
    if s.method != HeatMethod::Express {
        let roof = l.roof_by_period_m2();
        if roof > 0.0 {
            let (a, y) = (format!("{roof:.0}"), crate::i18n::t(s.period.name()));
            say(
                ui,
                crate::tf!("No roof slab whose layers are known over {a} m² of rooms: the roof takes the value of the year ({y}).", a = a, y = y),
            );
        }
        let mut zones = l.bare_zones.clone();
        zones.sort_by(|a, b| b.walls_m2.total_cmp(&a.walls_m2));
        for z in zones.iter().take(MOST_ZONES) {
            ui.horizontal_wrapped(|ui| {
                let (w, a) = (format!("{:.0}", z.walls_m2), format!("{:.0}", z.area_m2));
                say(
                    ui,
                    crate::tf!("{w} m² of walls give onto a closed zone of {a} m² without a room: they are counted as outer walls.", w = w, a = a),
                );
                if ui.small_button(crate::tl!("See")).clicked() {
                    ask = Some(Ask::Show(*z));
                }
                if ui.small_button(crate::tl!("Create the room")).clicked() {
                    ask = Some(Ask::Room(*z));
                }
            });
        }
        if zones.len() > MOST_ZONES {
            let m2: f64 = zones.iter().skip(MOST_ZONES).map(|z| z.walls_m2).sum();
            say(ui, crate::tf!("Other zones without a room: {n} ({w} m² of walls).", n = zones.len() - MOST_ZONES, w = format!("{m2:.0}")));
        }
        if s.recovery <= 0.0 {
            match units {
                [] => {}
                [(name, _)] => {
                    say(
                        ui,
                        crate::tf!(
                            "The double-flow unit {n} is drawn, but no heat recovery is counted: give its efficiency in its Properties, or type it above.",
                            n = name
                        ),
                    );
                }
                _ => {
                    say(
                        ui,
                        crate::tl!(
                            "Several double-flow units are drawn, but no heat recovery is counted: choose the unit above, or type the efficiency."
                        )
                        .to_string(),
                    );
                }
            }
        }
    }
    ask
}

/// The heat recovered from the extracted air: that of a unit drawn, or typed.
pub fn recovery(ui: &mut egui::Ui, s: &mut HeatLoadSettings, l: Option<&HeatLoad>, units: &[(String, Option<f64>)]) -> bool {
    let (used, from) = l.map_or((s.recovery, None), |l| (l.settings.recovery, l.recovery_from.as_deref()));
    let label = ui.label(crate::tl!("Heat recovered (double flow)"));
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut pct = 100.0 * used;
        let d = ui.add(egui::DragValue::new(&mut pct).range(0.0..=95.0).speed(0.5).max_decimals(1).suffix(" %"));
        if d.labelled_by(label.id).changed() {
            (s.recovery, s.recovery_chosen, s.recovery_unit, changed) = (pct / 100.0, true, None, true);
        }
        if units.is_empty() {
            return;
        }
        let of = |(name, r): &(String, Option<f64>)| match r {
            Some(r) => crate::tf!("unit {n}: {p} %", n = name, p = format!("{:.0}", 100.0 * r)),
            None => crate::tf!("unit {n}: not given", n = name),
        };
        let shown = match units.iter().find(|u| Some(u.0.as_str()) == from) {
            Some(u) => of(u),
            None if s.recovery_typed() => crate::tl!("typed").to_string(),
            None if units.len() == 1 => units.first().map(of).unwrap_or_default(),
            None => crate::tl!("To choose").to_string(),
        };
        let combo = egui::ComboBox::from_id_salt("hl_recovery").selected_text(shown).show_ui(ui, |ui| {
            for u in units {
                if ui.add_enabled(u.1.is_some(), egui::Button::selectable(Some(u.0.as_str()) == from, of(u))).clicked() {
                    // The only unit is followed, whatever its name becomes.
                    let name = (units.len() > 1).then(|| u.0.clone());
                    (s.recovery, s.recovery_chosen, s.recovery_unit, changed) = (0.0, false, name, true);
                }
            }
            if ui.selectable_label(from.is_none() && s.recovery_typed(), crate::tl!("typed")).clicked() {
                (s.recovery, s.recovery_chosen, s.recovery_unit, changed) = (used, true, None, true);
            }
        });
        combo.response.labelled_by(label.id);
    });
    changed
}
