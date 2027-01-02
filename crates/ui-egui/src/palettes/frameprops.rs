//! Properties of a roof frame: its shape, what it carries, its site, its sections with how much of their strength they use, its joints and what it does to
//! the walls; and the choice of the file of its calculation note.

use cadcraft_doc::{
    BuildingUse, FrameCover, FrameModel, FrameParams, FramePart, FrameStudy, FrameValley, Handle, PitchUnit, SnowZone, SoilClass, Terrain,
    TimberClass, WindRegion, frame_of,
};
use serde_json::{Value, json};

use super::objects::{Action, choice, elec_number, elec_text, group, handles};
use super::railprops::{pick_row, pitch_row, tick_row};
use super::{edit_field, lengths, prop_row, read_only};
use crate::CadApp;
use crate::climatemap::{Tint, list, palette_map, seen};

const CMD: &str = "roofframeedit";
const FIRE: [(&str, &str); 3] = [("0", "None"), ("15", "15 min"), ("30", "30 min")];

/// The study of the frame shown, worked out again only when the frame changes.
pub(super) fn study(ui: &egui::Ui, f: &FrameParams, example: bool) -> Option<FrameStudy> {
    let id = egui::Id::unique(("palette_frame_study", example));
    type Kept = std::sync::Arc<(FrameParams, Option<FrameStudy>)>;
    if let Some(k) = ui.data(|m| m.get_temp::<Kept>(id)).filter(|k| k.0 == *f) {
        return k.1.clone();
    }
    let st = f.study().ok();
    ui.data_mut(|m| m.insert_temp::<Kept>(id, std::sync::Arc::new((f.clone(), st.clone()))));
    st
}

pub(super) fn note(ui: &mut egui::Ui, text: String, warn: bool) {
    let color = if warn { ui.visuals().warn_fg_color } else { crate::theme::Tokens::get().text_dim };
    // Clear of the scroll bar.
    let wide = ui.available_width() - 14.0;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.set_max_width(wide - 4.0);
            ui.label(egui::RichText::new(text).color(color));
        });
    });
}

/// The section of a part, with how much of it is used under it. Emptied, the tool chooses it again.
fn section_row(ui: &mut egui::Ui, ids: &[String], f: &FrameParams, st: Option<&FrameStudy>, part: FramePart, action: &mut Action) {
    let now = f.section(part).name();
    let set = |v: Value| Some((CMD, json!({ "handles": ids, "sections": { part.id(): v } })));
    prop_row(ui, f.part_label(part), |ui| {
        // Those of the next frame are chosen for its own size.
        if ids.is_empty() {
            return read_only(ui, &now);
        }
        if let Some(t) = edit_field(ui, ui.scope_id().with(("frame_section", part.id(), ids)), now.clone()) {
            let t = t.trim();
            if t.is_empty() {
                *action = set(Value::Null);
            } else if t != now {
                *action = set(json!(t));
            }
        }
    });
    let Some(c) = st.and_then(|s| s.check(part)) else { return };
    let hand = f.by_hand.contains(&part);
    if c.rate > 0.0 {
        let text = crate::tf!(
            "{used} % used: {by}, {when}",
            used = format!("{:.0}", c.rate * 100.0),
            by = crate::i18n::t(c.by),
            when = crate::i18n::t(c.when)
        );
        note(ui, if c.rate > 1.0 { format!("⚠ {text}") } else { text }, c.rate > 1.0);
    }
    if hand && ui.small_button(crate::tl!("Let the tool choose")).clicked() {
        *action = set(Value::Null);
    }
}

/// France by snow or by wind region: a click gives the frame its department, and the two regions that go with it.
fn site_map(ui: &mut egui::Ui, ids: &[String], f: &FrameParams, a: &mut Action) {
    egui::CollapsingHeader::new(crate::tl!("Choose on the map")).id_salt("frame_site_map").default_open(true).show(ui, |ui| {
        ui.set_max_width(seen(ui));
        let id = egui::Id::unique("frame_map_tint");
        let mut wind = ui.data(|m| m.get_temp::<bool>(id)).unwrap_or(false);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut wind, false, crate::tl!("Snow"));
            ui.selectable_value(&mut wind, true, crate::tl!("Wind"));
        });
        ui.data_mut(|m| m.insert_temp(id, wind));
        let mut now = f.department.clone();
        if palette_map(ui, &mut now, if wind { Tint::Wind } else { Tint::Snow }) {
            *a = Some((CMD, json!({ "handles": ids, "department": now })));
        }
        note(ui, crate::tl!("A department with several regions takes the hardest: choose that of the town below if it is milder.").into(), false);
    });
}

pub(super) fn section(ui: &mut egui::Ui, sel: &[Handle], f: &FrameParams, bad: &mut Option<String>) -> Action {
    let ids = handles(sel);
    let ids = ids.as_slice();
    let mut action: Action = None;
    let a = &mut action;
    let st = study(ui, f, sel.is_empty());
    let steel = f.model.steel();
    let mut number =
        |ui: &mut egui::Ui, (label, key): (&str, &str), v: f64, a: &mut Action| elec_number(ui, (CMD, label, key, false), ids, vec![Some(v)], bad, a);

    group(ui, "Roof Frame");
    if sel.is_empty() {
        note(ui, crate::tl!("The span and the length are an example: the frame takes those of what you click.").into(), false);
    } else {
        elec_text(ui, CMD, "Tag", "name", ids, vec![f.name.clone()], a);
    }
    pick_row(ui, (CMD, "Shape", "model"), ids, f.model.label(), FrameModel::ALL, a);
    number(ui, ("Span between the walls (mm)", "span"), f.span_mm, a);
    number(ui, ("Length along the ridge (mm)", "length"), f.length_mm, a);
    pitch_row(ui, (CMD, "Pitch", "pitch"), ids, (f.pitch_deg, f.pitch_unit), a);
    pick_row(ui, (CMD, "Pitch given in", "pitchUnit"), ids, f.pitch_unit.label(), PitchUnit::ALL, a);
    number(ui, ("Overhang (mm)", "overhang"), f.overhang_mm, a);
    if !f.hipped {
        number(ui, ("Overhang past the gables (mm)", "gableOverhang"), f.gable_mm, a);
    }
    number(ui, (if steel { "Height of the posts (m)" } else { "Top of the walls (m)" }, "elevation"), f.elevation_mm / 1000.0, a);
    if f.model == FrameModel::SteelTruss {
        number(ui, ("Height of the truss (mm)", "trussHeight"), f.truss_height_mm, a);
    }
    if f.model == FrameModel::Traditional {
        tick_row(ui, (CMD, "Four slopes", "hipped"), ids, f.hipped, a);
    }
    if !sel.is_empty() && f.model.takes_valley() && !f.hipped {
        pick_row(ui, (CMD, "Runs onto the next roof", "valley"), ids, f.valley.label(), FrameValley::ALL, a);
        if f.valley != FrameValley::None {
            pitch_row(ui, (CMD, "Slope of that roof", "valleyPitch"), ids, (f.valley_pitch_deg.unwrap_or(f.pitch_deg), f.pitch_unit), a);
        }
    }
    if !sel.is_empty() && f.model.takes_valley() {
        number(ui, ("Span of the wing it carries (mm, 0: none)", "wingSpan"), f.wing.map_or(0.0, |w| w.span_mm), a);
        if let Some(w) = f.wing {
            pitch_row(ui, (CMD, "Slope of that wing", "wingPitch"), ids, (w.pitch_deg, f.pitch_unit), a);
            number(ui, ("Purlins on each slope of that wing", "wingPurlins"), f64::from(w.purlins), a);
        }
    }
    number(ui, ("Largest truss spacing (mm)", "spacing"), f.spacing_mm, a);
    if !sel.is_empty() {
        places_row(ui, ids, f, a);
    }
    if !f.model.trussed() {
        number(ui, ("Purlins on each slope", "purlins"), f64::from(f.purlins), a);
    }
    if !f.model.trussed() && !steel {
        tick_row(ui, (CMD, "Upright purlins", "uprightPurlins"), ids, f.upright_purlins, a);
        number(ui, ("Rafter spacing (mm)", "rafterSpacing"), f.rafter_mm, a);
    }
    if matches!(f.model, FrameModel::Collar | FrameModel::TrussedLoft) {
        number(ui, ("Height of the loft (mm)", "loftHeight"), f.loft_height_mm, a);
    }
    if f.model == FrameModel::TrussedLoft {
        number(ui, ("Width of the loft (mm)", "loftWidth"), f.loft_width_mm, a);
    }
    prop_row(ui, "Trusses", |ui| read_only(ui, &f.built_trusses().len().to_string()));
    lengths::shown(ui, "Top of the ridge (m)", f.ridge_mm());

    group(ui, "Sections of the Frame");
    if steel {
        prop_row(ui, "Steel", |ui| read_only(ui, "S235"));
    } else {
        pick_row(ui, (CMD, "Timber", "timber"), ids, f.timber.label(), TimberClass::ALL, a);
    }
    number(ui, ("Strength used at most (0 to 1)", "target"), f.target, a);
    for part in f.model.parts(f.hipped) {
        section_row(ui, ids, f, st.as_ref(), *part, a);
    }
    if let Some(st) = &st {
        prop_row(ui, "Bending of a truss (mm)", |ui| read_only(ui, &format!("{:.0} ({:.0} %)", st.bend_mm, st.bend_rate * 100.0)));
        if steel {
            prop_row(ui, "Heads of the posts moved by the wind (mm)", |ui| read_only(ui, &format!("{:.0}", st.lean_mm)));
        }
        for w in &st.warnings {
            note(ui, format!("⚠ {}", crate::i18n::t(w)), true);
        }
    }
    note(ui, crate::tl!("Sized in advance: an engineer checks it before anything is ordered.").to_string(), false);

    group(ui, "Loads of the Frame");
    pick_row(ui, (CMD, "Covering", "cover"), ids, f.cover.label(), FrameCover::ALL, a);
    match f.drawn_ceiling_kg_m2 {
        // The one drawn under it says it all.
        Some(kg) => prop_row(ui, "Ceiling drawn under it (kg/m²)", |ui| read_only(ui, &format!("{kg:.1}"))),
        None => {
            number(ui, ("Insulation (mm)", "insulation"), f.insulation_mm, a);
            tick_row(ui, (CMD, "Plasterboard ceiling", "ceiling"), ids, f.ceiling, a);
        }
    }
    tick_row(ui, (CMD, "Solar panels", "solar"), ids, f.solar, a);
    number(ui, ("Ducts and units hung (kg/m²)", "hung"), f.hung_kg_m2, a);
    let fire = format!("{:.0}", f.fire_min);
    prop_row(ui, "Fire resistance", |ui| {
        let shown = FIRE.iter().find(|x| x.0 == fire).map_or("None", |x| x.1);
        if let Some(k) = choice(ui, shown, &FIRE) {
            *a = Some((CMD, json!({ "handles": ids, "fire": k.parse::<f64>().unwrap_or(0.0) })));
        }
    });

    group(ui, "Site of the Frame");
    prop_row(ui, "Department", |ui| {
        let mut now = f.department.clone();
        list(ui, "frame_department", &mut now, Tint::Snow);
        if now != f.department {
            *a = Some((CMD, json!({ "handles": ids, "department": now })));
        }
    });
    site_map(ui, ids, f, a);
    pick_row(ui, (CMD, "Snow region", "snowZone"), ids, f.snow_zone.label(), SnowZone::ALL, a);
    number(ui, ("Altitude of the site", "altitude"), f.altitude_m, a);
    tick_row(ui, (CMD, "Snow guards", "snowGuards"), ids, f.snow_guards, a);
    pick_row(ui, (CMD, "Wind region", "windRegion"), ids, f.wind_region.label(), WindRegion::ALL, a);
    pick_row(ui, (CMD, "Surroundings", "terrain"), ids, f.terrain.label(), Terrain::ALL, a);
    number(ui, ("Relief factor (1 on flat land)", "relief"), f.relief, a);
    number(ui, ("Walls above the ground (mm)", "wallHeight"), f.eaves_mm, a);
    tick_row(ui, (CMD, "Large door left open", "openDoor"), ids, f.open_door, a);
    number(ui, ("Seismic zone (1 to 5)", "seismicZone"), f64::from(f.seismic_zone), a);
    pick_row(ui, (CMD, "Ground", "soil"), ids, f.soil.label(), SoilClass::ALL, a);
    pick_row(ui, (CMD, "Building", "building"), ids, f.building.label(), BuildingUse::ALL, a);

    if let Some(st) = &st {
        let kn = |ui: &mut egui::Ui, label: &str, v: f64, unit: &str| prop_row(ui, label, |ui| read_only(ui, &format!("{v:.1} {unit}")));
        prop_row(ui, "Snow on the roof", |ui| read_only(ui, &format!("{:.2} kN/m²", st.snow.roof)));
        prop_row(ui, "Wind pressure", |ui| read_only(ui, &format!("{:.2} kN/m²", st.wind.peak)));
        group(ui, if steel { "On the Ground and Joints" } else { "On the Walls and Joints" });
        kn(ui, "Down on each bearing", st.bearing.down, "kN");
        kn(ui, "Pulled up by the wind", st.bearing.up_safe, "kN");
        kn(ui, "Push sideways", st.bearing.side_safe, "kN");
        for j in &st.joints {
            let count = j.count.map_or_else(String::new, |n| format!("{n} × "));
            let used = j.rate.map_or_else(String::new, |r| format!(", {:.0} %", r * 100.0));
            let (what, fix, force) = (crate::i18n::t(j.name), crate::i18n::t(j.fix), format!("{:.1}", j.force_kn));
            let text = crate::tf!(
                "{count}{what}: {force} {unit}. {fix} {size}{used}",
                count = count,
                what = what,
                force = force,
                unit = j.unit,
                fix = fix,
                size = j.size,
                used = used
            );
            note(ui, if j.ok { text } else { format!("⚠ {text}") }, !j.ok);
        }
    }
    if sel.is_empty() {
        return action;
    }
    ui.add_space(4.0);
    if ui.button(crate::tl!("Calculation note...")).clicked() {
        *a = Some(("roofframenote", Value::Null));
    }
    if ui.button(crate::tl!("Draw a truss seen straight on")).clicked() {
        *a = Some(("roofframeelevation", Value::Null));
    }
    if ui.button(crate::tl!("Lay the roof on the rafters")).clicked() {
        *a = Some(("roofframecover", json!({ "handle": ids.first() })));
    }
    action
}

/// Where the trusses are, one by one, when they are not evenly spaced.
fn places_row(ui: &mut egui::Ui, ids: &[String], f: &FrameParams, action: &mut Action) {
    let now = f.trusses_at_mm.iter().map(|v| ((v * 100.0).round() / 100.0).to_string()).collect::<Vec<_>>().join(" ");
    prop_row(ui, "Trusses placed at (mm)", |ui| {
        let Some(t) = edit_field(ui, ui.scope_id().with(("frame_places", ids)), now.clone()).filter(|t| t.trim() != now) else { return };
        let list: Option<Vec<f64>> = t.split([' ', ';']).filter(|v| !v.is_empty()).map(|v| v.replace(',', ".").parse().ok()).collect();
        // What is not a list of numbers leaves the trusses where they are.
        if let Some(list) = list {
            *action = Some((CMD, json!({ "handles": ids, "trussesAt": list })));
        }
    });
}

/// Choose where the calculation note of the selected frame goes, then write it (ROOFFRAMENOTE).
pub(crate) fn write_note(app: &mut CadApp) {
    let found = app.session.selection().into_iter().find_map(|h| Some((h, frame_of(app.session.doc().ok()?.entity(h)?)?)));
    let Some((h, f)) = found else {
        app.session.echo(crate::tl!("Select a roof frame first."));
        return;
    };
    let start = crate::takeoffdlg::beside_drawing(app, format!("{}.xlsx", f.name));
    let asked = app.pick_then(crate::Pick::Save(start), move |app, path| {
        let path = std::path::Path::new(&path).with_extension("xlsx").display().to_string();
        let r = app.run("roofframenote", json!({ "handle": h.hex(), "path": path, "lang": crate::i18n::current_language() }));
        if r.is_ok() {
            app.session.echo(crate::tf!("Written: {path}", path = path));
        }
        Ok(Value::Null)
    });
    if asked.is_none() {
        app.session.echo(crate::tl!("There is no file dialog here: use the ROOFFRAMENOTE command with a file name."));
    }
}
