//! The map of France a site is picked on, coloured by climatic zone, snow region or wind region; and the site of the heating load: its department, from
//! that map or a list, and its altitude. The department gives the zone and the latitude; with the user's own table of base temperatures, it gives the
//! outdoor temperature of reference too.

use std::sync::OnceLock;

use cadcraft_doc::{Department, HeatLoadSettings, SnowZone, WindRegion, base_temperature, department, departments, frame_climate};
use cadcraft_geom::{Vec2, point_in_polygon};
use egui::{Color32, Pos2, RichText, Sense, Shape, Stroke, vec2};

use crate::theme::Tokens;

/// The sub-zones in the order of the legend.
const ZONES: [&str; 8] = ["H1a", "H1b", "H1c", "H2a", "H2b", "H2c", "H2d", "H3"];

/// A department on the map: its rings and its filling triangles, in map units (longitude shrunk by the cosine of the latitude, north up).
struct Shapes {
    rings: Vec<Vec<Vec2>>,
    triangles: Vec<Vec2>,
}

fn project(p: [i32; 2]) -> Vec2 {
    // Thousandths of a degree; the cosine of 46.5°, the middle of France: the map keeps its proportions.
    Vec2::new(f64::from(p[0]) * 0.688e-3, -f64::from(p[1]) * 1e-3)
}

/// Each department's shapes, worked out once.
fn shapes() -> &'static [Shapes] {
    static S: OnceLock<Vec<Shapes>> = OnceLock::new();
    S.get_or_init(|| {
        departments()
            .iter()
            .map(|d| {
                let rings: Vec<Vec<Vec2>> = d.outline.iter().map(|r| r.iter().map(|p| project(*p)).collect()).collect();
                let triangles = cadcraft_render::triangulate_evenodd(&rings);
                Shapes { rings, triangles }
            })
            .collect()
    })
}

/// What the colours of the map say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tint {
    Climate,
    Snow,
    Wind,
}

/// The snow regions, the lightest snow first.
const SNOW: [SnowZone; 8] = [SnowZone::A1, SnowZone::A2, SnowZone::B1, SnowZone::B2, SnowZone::C1, SnowZone::C2, SnowZone::D, SnowZone::E];
const WIND: [WindRegion; 4] = [WindRegion::One, WindRegion::Two, WindRegion::Three, WindRegion::Four];

impl Tint {
    /// The colours and what each one is.
    fn legend(self) -> Vec<(Color32, &'static str)> {
        match self {
            Tint::Climate => ZONES.iter().map(|z| (colour(z), *z)).collect(),
            Tint::Snow => SNOW.iter().enumerate().map(|(i, z)| (step(i, SNOW.len()), z.label())).collect(),
            Tint::Wind => WIND.iter().enumerate().map(|(i, r)| (step(i, WIND.len()), crate::i18n::t(r.label()))).collect(),
        }
    }

    fn of(self, d: &Department) -> Color32 {
        let climate = frame_climate(d.code);
        match self {
            Tint::Climate => colour(d.zone),
            Tint::Snow => step(climate.and_then(|c| SNOW.iter().position(|z| *z == c.0)).unwrap_or(0), SNOW.len()),
            Tint::Wind => step(climate.and_then(|c| WIND.iter().position(|r| *r == c.1)).unwrap_or(0), WIND.len()),
        }
    }

    fn label(self, d: &Department) -> String {
        match (self, frame_climate(d.code)) {
            (Tint::Climate, _) | (_, None) => label(d),
            (_, Some((snow, wind))) => format!("{} {}: {} {}, {}", d.code, d.name, crate::tl!("snow"), snow.label(), crate::i18n::t(wind.label())),
        }
    }
}

/// The colour of step `i` of `n`, from the mildest to the hardest: pale blue, blue, then the warning colour for the last ones.
fn step(i: usize, n: usize) -> Color32 {
    let t = Tokens::get();
    let k = i as f32 / (n - 1).max(1) as f32;
    let pale = Color32::WHITE.lerp_to_gamma(t.accent, 0.15);
    match k {
        ..0.8 => pale.lerp_to_gamma(t.accent, k / 0.72),
        ..1.0 => t.warn.lerp_to_gamma(Color32::WHITE, 0.45),
        _ => t.warn.lerp_to_gamma(Color32::RED, 0.35),
    }
}

/// The departments in a list: the map's keyboard way.
pub(crate) fn list(ui: &mut egui::Ui, id: &str, picked: &mut Option<String>, tint: Tint) -> egui::Response {
    egui::ComboBox::from_id_salt(id)
        .selected_text(picked.as_deref().and_then(department).map_or_else(
            || crate::tl!("None").to_string(),
            |d| match tint {
                Tint::Climate => label(d),
                _ => format!("{} {}", d.code, d.name),
            },
        ))
        .height(400.0)
        .truncate()
        .show_ui(ui, |ui| {
            ui.selectable_value(picked, None, crate::tl!("None"));
            for d in departments() {
                ui.selectable_value(picked, Some(d.code.to_string()), tint.label(d));
            }
        })
        .response
}

/// How wide the part of `ui` that is seen is: a long value may have pushed its palette wider than its window.
pub(crate) fn seen(ui: &egui::Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().right() - ui.cursor().left() - 14.0)
}

/// The map with its legend under it, as wide as a palette: true when a department was picked.
pub(crate) fn palette_map(ui: &mut egui::Ui, picked: &mut Option<String>, tint: Tint) -> bool {
    let before = picked.clone();
    map(ui, picked, tint, (seen(ui) - 6.0).clamp(160.0, 360.0));
    let columns = if tint == Tint::Wind { 1 } else { 4 };
    egui::Grid::new("map_legend").spacing(vec2(14.0, 3.0)).show(ui, |ui| {
        for (i, (c, name)) in tint.legend().into_iter().enumerate() {
            ui.horizontal(|ui| swatch(ui, c, name));
            if (i + 1) % columns == 0 {
                ui.end_row();
            }
        }
    });
    *picked != before
}

fn swatch(ui: &mut egui::Ui, c: Color32, name: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, c);
    ui.label(name);
}

/// The colour of a sub-zone: blue for H1, green for H2, orange for H3.
fn colour(zone: &str) -> Color32 {
    let t = Tokens::get();
    let i = ZONES.iter().position(|z| *z == zone).unwrap_or(0);
    // Each sub-zone a step nearer the text colour than the one before: lighter on a dark theme, darker on a light one.
    let (base, k) = match i {
        0..=2 => (t.accent, i as f32 * 0.25),
        3..=6 => (t.axis_y, 0.1 + (i - 3) as f32 * 0.2),
        _ => (t.warn, 0.0),
    };
    base.lerp_to_gamma(t.text, k)
}

fn label(d: &Department) -> String {
    format!("{} {} ({})", d.code, d.name, d.zone)
}

/// The site's settings; true when one changed.
pub fn site_ui(ui: &mut egui::Ui, s: &mut HeatLoadSettings, table: &mut String) -> bool {
    let before = (s.department.clone(), s.altitude_m, table.clone());
    ui.horizontal(|ui| {
        let l = ui.label(crate::tl!("Department"));
        list(ui, "hl_department", &mut s.department, Tint::Climate).labelled_by(l.id);
        let l = ui.label(crate::tl!("Altitude of the site"));
        ui.add(egui::DragValue::new(&mut s.altitude_m).range(-500.0..=5000.0).speed(10.0).suffix(" m")).labelled_by(l.id);
    });
    ui.horizontal_top(|ui| {
        map(ui, &mut s.department, Tint::Climate, 360.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(crate::tl!("Climatic zones")).strong());
            for (c, name) in Tint::Climate.legend() {
                ui.horizontal(|ui| swatch(ui, c, name));
            }
        });
    });
    let mut changed = (s.department.clone(), s.altitude_m) != (before.0.clone(), before.1);
    egui::CollapsingHeader::new(crate::tl!("Your table of base temperatures")).id_salt("hl_base_temps").show(ui, |ui| {
        ui.label(crate::tl!(
            "From your course or your standard: one line `department;zone letter` (33;C) for each department, and for each letter \
             `letter;altitude up to (m);temperature` (C;200;-5). Kept on this computer only."
        ));
        let r = ui.add(egui::TextEdit::multiline(table).desired_rows(6).desired_width(f32::INFINITY).code_editor());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, crate::tl!("Your table of base temperatures")));
    });
    changed |= *table != before.2;
    if let Some(d) = s.department.as_deref().and_then(department) {
        if changed {
            s.zone = d.climate_zone();
        }
        // The sun of the cooling load; a latitude typed after that stays.
        if s.department != before.0 {
            s.cooling.latitude_deg = d.latitude();
        }
        let text = if table.trim().is_empty() {
            crate::tf!("{d}: zone {z}. Type the outdoor temperature, or fill your table of base temperatures.", d = d.name, z = d.zone)
        } else {
            match base_temperature(table, d.code, s.altitude_m) {
                Ok(t) => {
                    if changed {
                        (s.outdoor_c, s.outdoor_chosen) = (t, true);
                    }
                    crate::tf!("{d}: zone {z}, base temperature {t} °C from your table.", d = d.name, z = d.zone, t = t)
                }
                Err(e) => crate::tf!("{d}: zone {z}. {e}", d = d.name, z = d.zone, e = crate::i18n::t(e)),
            }
        };
        ui.label(text);
    }
    changed
}

/// The map; a click picks a department.
fn map(ui: &mut egui::Ui, picked: &mut Option<String>, tint: Tint, width: f32) {
    let all = shapes();
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for p in all.iter().flat_map(|s| s.rings.iter().flatten()) {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p.x), lo.y.min(p.y), hi.x.max(p.x), hi.y.max(p.y));
    }
    let size = vec2(width, width * ((hi.y - lo.y) / (hi.x - lo.x)) as f32);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("Map of France: a click picks a department")));
    let scale = f64::from(rect.width()) / (hi.x - lo.x);
    let to_screen = |p: Vec2| Pos2::new(rect.left() + ((p.x - lo.x) * scale) as f32, rect.top() + ((p.y - lo.y) * scale) as f32);
    let to_map = |p: Pos2| Vec2::new(lo.x + f64::from(p.x - rect.left()) / scale, lo.y + f64::from(p.y - rect.top()) / scale);
    let under = resp.hover_pos().and_then(|p| {
        let m = to_map(p);
        all.iter().position(|s| s.rings.iter().any(|r| point_in_polygon(r, m)))
    });
    let t = Tokens::get();
    let painter = ui.painter_at(rect);
    let mut mesh = egui::Mesh::default();
    for (d, s) in departments().iter().zip(all) {
        let c = tint.of(d);
        for p in &s.triangles {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(to_screen(*p), c);
            mesh.indices.push(i);
        }
    }
    painter.add(Shape::mesh(mesh));
    // The edges: the hovered and picked departments last, over their neighbours'.
    let on = |i: usize| picked.as_deref() == Some(departments()[i].code);
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| (on(i), under == Some(i)));
    for i in order {
        let stroke = if on(i) {
            Stroke::new(2.5, t.text)
        } else if under == Some(i) {
            Stroke::new(1.5, t.text_dim)
        } else {
            Stroke::new(0.5, t.border)
        };
        for r in &all[i].rings {
            painter.add(Shape::closed_line(r.iter().map(|p| to_screen(*p)).collect(), stroke));
        }
    }
    if let Some(d) = under.map(|i| &departments()[i]) {
        resp.clone().on_hover_text(tint.label(d));
        if resp.clicked() {
            *picked = Some(d.code.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every region has its place in the legend, so no department is painted as another region's.
    #[test]
    fn every_snow_and_wind_region_has_its_colour() {
        for (id, _) in SnowZone::ALL {
            assert!(SNOW.iter().any(|z| Some(*z) == SnowZone::parse(id)), "{id}");
        }
        for (id, _) in WindRegion::ALL {
            assert!(WIND.iter().any(|r| Some(*r) == WindRegion::parse(id)), "{id}");
        }
    }
}
