//! The site of the heating load: its department, picked on a map of France coloured by climatic zone or in a list, and its altitude. The
//! department gives the zone; with the user's own table of base temperatures, it gives the outdoor temperature of reference too.

use std::sync::OnceLock;

use cadcraft_doc::{Department, HeatLoadSettings, base_temperature, department, departments};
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
    let picked = s.department.as_deref().and_then(department);
    ui.horizontal(|ui| {
        // The list: the map's keyboard way.
        let l = ui.label(crate::tl!("Department"));
        egui::ComboBox::from_id_salt("hl_department")
            .selected_text(picked.map_or_else(|| crate::tl!("None").to_string(), label))
            .height(400.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.department, None, crate::tl!("None"));
                for d in departments() {
                    ui.selectable_value(&mut s.department, Some(d.code.to_string()), label(d));
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label(crate::tl!("Altitude of the site"));
        ui.add(egui::DragValue::new(&mut s.altitude_m).range(-500.0..=5000.0).speed(10.0).suffix(" m")).labelled_by(l.id);
    });
    ui.horizontal_top(|ui| {
        map(ui, &mut s.department);
        ui.vertical(|ui| {
            ui.label(RichText::new(crate::tl!("Climatic zones")).strong());
            for z in ZONES {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, colour(z));
                    ui.label(z);
                });
            }
        });
    });
    let mut changed = (s.department.clone(), s.altitude_m) != (before.0, before.1);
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
fn map(ui: &mut egui::Ui, picked: &mut Option<String>) {
    let all = shapes();
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for p in all.iter().flat_map(|s| s.rings.iter().flatten()) {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p.x), lo.y.min(p.y), hi.x.max(p.x), hi.y.max(p.y));
    }
    let size = vec2(360.0, 360.0 * ((hi.y - lo.y) / (hi.x - lo.x)) as f32);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("Map of the climatic zones: a click picks a department")));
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
        let c = colour(d.zone);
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
        resp.clone().on_hover_text(label(d));
        if resp.clicked() {
            *picked = Some(d.code.to_string());
        }
    }
}
