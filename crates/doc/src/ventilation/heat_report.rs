//! The heating and cooling load as a workbook to hand over: the results, every assumption with where it comes from (given, supposed, a
//! table, an estimate), and the loads room by room.

use super::{
    CoolLoad, EmitterKind, FloorOver, HeatLoad, HeatLoadSettings, HeatMethod, HeatRoof, Insulation, Shading,
    SheetCell as C, ValueSource, Workbook,
};
use crate::Result;

/// Where an assumption comes from, as the report writes it.
const GIVEN: &str = "Given";
const SUPPOSED: &str = "Supposed, to check";
const ESTIMATE: &str = "Estimate, to check";
const TABLE: &str = "Table of the 3CL-DPE 2021 method";

type Rows = Vec<Vec<C>>;

struct Report<'a> {
    heat: &'a HeatLoad,
    cool: &'a CoolLoad,
    lang: &'a str,
}

/// The workbook of `heat` and `cool`, worked out with the same settings, in `lang` ("fr", else English). `title`: what it is about.
pub fn heat_report(heat: &HeatLoad, cool: &CoolLoad, title: &str, lang: &str) -> Result<Vec<u8>> {
    let r = Report { heat, cool, lang };
    let mut wb = Workbook::new();
    wb.sheet(r.t("Results"), r.results(title))?;
    wb.sheet(r.t("Assumptions"), r.assumptions())?;
    wb.sheet(r.t("Heating"), r.heating())?;
    wb.sheet(r.t("Cooling"), r.cooling())?;
    wb.to_bytes()
}

fn round(v: f64, digits: i32) -> C {
    let k = 10_f64.powi(digits);
    // `+ 0.0`: a small negative rounds to -0, which would show as such.
    C::opt(Some((v * k).round() / k + 0.0))
}

/// A rounding for watts.
fn w(v: f64) -> C {
    round(v, 0)
}

impl Report<'_> {
    fn t<'k>(&self, key: &'k str) -> &'k str {
        if self.lang.to_ascii_lowercase().starts_with("fr") { french(key) } else { key }
    }

    fn head(&self, cols: &[&str]) -> Vec<C> {
        cols.iter().map(|c| C::head(self.t(c))).collect()
    }

    fn settings(&self) -> &HeatLoadSettings {
        &self.heat.settings
    }

    fn results(&self, title: &str) -> Rows {
        let (h, c) = (self.heat, self.cool);
        let line = |label: &str, v: C, unit: &str| vec![C::text(self.t(label)), v, C::text(unit)];
        let mut rows = vec![vec![C::head(self.t("Heating and cooling load"))], vec![C::text(title)], vec![]];
        rows.push(self.head(&["Heating"]));
        rows.push(line("Rooms added up (to size the emitters)", w(h.total_w), "W"));
        rows.push(line("Building, without what the rooms give each other (boiler, heat pump)", w(h.building_w()), "W"));
        if self.settings().recovery > 0.0 && self.settings().method != HeatMethod::Express {
            let (larger, added) = h.by_air();
            rows.push(line("Rooms added up, with the larger of the fresh air and the leaks", w(larger), "W"));
            rows.push(line("Rooms added up, with the fresh air and the leaks added", w(added), "W"));
        }
        rows.push(line("Heated area", round(h.area_m2, 1), "m²"));
        rows.push(line("Heated volume", round(h.volume_m3, 1), "m³"));
        rows.push(line("Rooms not heated, left out", C::Num(h.unheated as f64), ""));
        rows.push(vec![]);
        rows.push(self.head(&["Cooling"]));
        rows.push(line("Building at its peak (outdoor unit)", w(c.peak_w), "W"));
        rows.push(line("Hour of that peak (solar time)", C::Num(f64::from(c.peak_hour)), "h"));
        rows.push(line("Peaks of the rooms added up", w(c.sum_of_peaks_w), "W"));
        let was = self.settings().cooling.storage;
        for (label, share) in [
            ("Peak of the building, light inertia (estimate)", 1.0),
            ("Peak of the building, medium inertia (estimate)", 0.8),
            ("Peak of the building, heavy inertia (estimate)", 0.65),
        ] {
            rows.push(line(label, c.peak_storing(was, share).map_or(C::Empty, w), "W"));
        }
        rows.push(vec![]);
        rows.push(self.head(&["To know"]));
        let (roof, floor) = self.heat.not_counted();
        let supposed_heights = h.rooms.iter().any(|r| r.height_supposed);
        for (said, note) in [
            (roof, "Roof not counted: nobody said what is above the rooms."),
            (floor, "Lowest floor not counted: nobody said what is below the rooms."),
            (self.settings().outdoor_supposed(), "The outdoor temperature in winter is supposed: to replace with that of the site."),
            (self.settings().cooling.outdoor_supposed(), "The outdoor temperature in summer is supposed: to replace with that of the site."),
            (supposed_heights, "Some heights under the ceiling are supposed: see the Heating sheet."),
            (
                true,
                "The sources differ on the power of the building and on the fresh air with heat recovery: both values are given, to check in the standard.",
            ),
            (true, "Powers to size the emitters and the units, not a regulatory thermal study."),
        ] {
            if said {
                rows.push(vec![C::text(self.t(note))]);
            }
        }
        rows
    }

    fn assumptions(&self) -> Rows {
        let s = self.settings();
        let start = HeatLoadSettings::default();
        let mut rows = vec![self.head(&["Assumption", "Value", "Unit", "Where it comes from"])];
        // A value still at its start may have been looked at or not: the report cannot tell, so it asks to check.
        let mut push = |label: &str, v: C, unit: &str, from: &str| rows.push(vec![C::text(self.t(label)), v, C::text(unit), C::text(self.t(from))]);
        let word = |k: &str| C::text(self.t(k));
        let or_start = |changed: bool| if changed { GIVEN } else { "Starting value, to check" };
        let supposed = |yes: bool| if yes { SUPPOSED } else { GIVEN };
        push("Method", word(method(s.method)), "", GIVEN);
        push("Outdoor temperature in winter", round(s.outdoor_c, 1), "°C", supposed(s.outdoor_supposed()));
        push("Climatic zone", C::text(s.zone.name()), "", or_start(s.zone != start.zone || s.department.is_some()));
        if let Some(d) = &s.department {
            push("Department", C::text(d.clone()), "", GIVEN);
            push("Altitude", round(s.altitude_m, 0), "m", GIVEN);
        }
        push("Built or insulated", word(s.period.name()), "", or_start(s.period != start.period));
        let (no_roof, no_floor) = (s.roof == HeatRoof::None && !s.roof_chosen, !s.ground_floor && !s.floor_chosen);
        push("Above the rooms", word(roof(s.roof)), "", if no_roof { SUPPOSED } else { GIVEN });
        push("Below the rooms", word(if s.ground_floor { floor(s.floor_over) } else { "Heated rooms" }), "", if no_floor { SUPPOSED } else { GIVEN });
        if let Some((u, ..)) = self.heat.floor_ue {
            push("U of the lowest floor, the ground counted", round(u, 2), "W/(m².K)", TABLE);
        }
        push("Glazing", word(s.glazing().describe()), "", if s.glazing.is_some() { GIVEN } else { "That of the period" });
        push("Window frames", word(s.frame.material()), "", or_start(s.frame != start.frame));
        push("Outer doors", word(s.door.describe()), "", or_start(s.door != start.door));
        if s.method == HeatMethod::Detailed {
            push("Insulation of the walls", word(insulation(s.insulation)), "", or_start(s.insulation != start.insulation));
        }
        let c = &self.heat.coefficients;
        for (label, k, unit) in [
            ("U of the outer walls whose layers are not known", c.wall, "W/(m².K)"),
            ("U of the inner walls", c.inner, "W/(m².K)"),
            ("U of the roof", c.roof, "W/(m².K)"),
            ("U of the lowest floor", c.floor, "W/(m².K)"),
            ("U of the windows", c.window, "W/(m².K)"),
            ("U of the doors", c.door, "W/(m².K)"),
            ("Thermal bridges (added to U)", c.bridges, "W/(m².K)"),
            ("G of the express method", c.express_g, "W/(m³.K)"),
        ] {
            let from = source(k.source);
            // The cooling load takes the U whatever the method of the heating load; G is for the express one alone.
            if s.method == HeatMethod::Express || label != "G of the express method" {
                push(label, round(k.value, 2), unit, from);
            }
        }
        for x in &self.heat.openings {
            push(if x.door.is_some() { "U of doors with their own values" } else { "U of windows with their own values" }, round(x.u, 2), "W/(m².K)", source(x.source));
            if let (Some(f), Some(g)) = (x.frame, x.glazing) {
                push("Their frame", word(f.material()), "", GIVEN);
                push("Their glazing", word(g.describe()), "", GIVEN);
            } else if let Some(d) = x.door {
                push("Their kind", word(d.describe()), "", GIVEN);
            }
        }
        for x in &self.heat.slabs {
            push(if x.roof { "U of the roof slab drawn" } else { "U of the floor slab drawn" }, round(x.u, 2), "W/(m².K)", &x.style);
        }
        if s.method == HeatMethod::Detailed {
            push("Thermal bridges in the heating load", word("Junction by junction, instead of the value added to U"), "", ESTIMATE);
        }
        let leaks = if s.infiltration_by_period { "By the period of the building, to check" } else { GIVEN };
        push("Air leaking in", round(s.infiltration(), 2), "vol/h", leaks);
        let unit = self.heat.recovery_from.as_deref();
        push("Heat recovered (double flow)", round(100.0 * s.recovery, 0), "%", unit.unwrap_or_else(|| or_start(s.recovery_typed())));
        if s.recovery > 0.0 {
            push("Fresh air and leaks", word(if s.air_added { "Added up" } else { "The larger of the two" }), "", or_start(s.air_added));
        }
        push("Warm-up after setback", round(s.reheat_w_m2, 1), "W/m²", or_start(s.reheat_w_m2 != start.reheat_w_m2));
        push("Share lost to an unheated room (b)", round(s.unheated_b, 2), "", or_start(s.unheated_b != start.unheated_b));
        let (e, e0) = (&s.emitters, &start.emitters);
        push("Emitters", word(e.kind.label()), "", or_start(e.kind != e0.kind));
        if matches!(e.kind, EmitterKind::Radiators | EmitterKind::Underfloor) {
            push("Water, flow", round(e.flow_c, 1), "°C", or_start(e.flow_c != e0.flow_c));
            push("Water, return", round(e.return_c, 1), "°C", or_start(e.return_c != e0.return_c));
        }
        let (c, c0) = (&s.cooling, &start.cooling);
        push("Outdoor temperature in summer", round(c.outdoor_max_c, 1), "°C", supposed(c.outdoor_supposed()));
        push("Month worked out", C::Num(f64::from(c.month)), "", or_start(c.month != c0.month));
        push("Sun protection of the windows", word(shading(c.shading)), "", or_start(c.shading != c0.shading));
        push("Solar factor of the windows", round(self.cool.solar_factor, 2), "", if c.solar_factor.is_some() { GIVEN } else { ESTIMATE });
        for (label, v, v0, unit) in [
            ("Latitude", c.latitude_deg, c0.latitude_deg, "°"),
            ("Day to night difference", c.daily_range_k, c0.daily_range_k, "K"),
            ("Outdoor humidity", 100.0 * c.outdoor_rh, 100.0 * c0.outdoor_rh, "%"),
            ("Indoor humidity", 100.0 * c.inside_rh, 100.0 * c0.inside_rh, "%"),
            ("Sun taken by the walls", 100.0 * c.absorptance, 100.0 * c0.absorptance, "%"),
            ("Occupant, sensible", c.person_sensible_w, c0.person_sensible_w, "W"),
            ("Occupant, latent", c.person_latent_w, c0.person_latent_w, "W"),
            ("Lighting", c.lighting_w_m2, c0.lighting_w_m2, "W/m²"),
            ("Equipment", c.equipment_w_m2, c0.equipment_w_m2, "W/m²"),
            ("Occupied from (solar hour)", f64::from(c.occupied_from), f64::from(c0.occupied_from), "h"),
            ("Occupied to (solar hour)", f64::from(c.occupied_to), f64::from(c0.occupied_to), "h"),
            ("Sun that is load at once (100 %: the walls store nothing)", 100.0 * c.storage, 100.0 * c0.storage, "%"),
        ] {
            push(label, round(v, 1), unit, or_start(v != v0));
        }
        rows
    }

    fn heating(&self) -> Rows {
        let mut rows = vec![self.head(&[
            "Room",
            "Dwelling",
            "Area (m²)",
            "Height (m)",
            "Where the height comes from",
            "Volume (m³)",
            "Indoor (°C)",
            "ΔT (K)",
            "Outer walls (m²)",
            "Outer walls (W)",
            "Windows (m²)",
            "Windows (W)",
            "Doors (m²)",
            "Doors (W)",
            "To unheated rooms (W)",
            "To rooms heated less (W)",
            "Roof (W)",
            "Lowest floor (W)",
            "Thermal bridges (W)",
            "Air (m³/h)",
            "Air (W)",
            "Warm-up (W)",
            "Total (W)",
            "W/m²",
            "Emitters",
            "Electric radiator (W)",
            "Radiators, catalogue power at ΔT 50 (W)",
            "Heated floor (W/m²)",
            "The emitters are enough",
        ])];
        for r in &self.heat.rooms {
            rows.push(vec![
                C::text(r.name.clone()),
                C::text(r.dwelling.clone()),
                round(r.area_m2, 1),
                round(r.height_m, 2),
                C::text(self.t(if r.height_supposed { SUPPOSED } else { "Given or read on the plan" })),
                round(r.volume_m3, 1),
                round(r.inside_c, 1),
                round(r.delta_t, 1),
                round(r.walls_m2, 1),
                w(r.walls_w),
                round(r.windows_m2, 1),
                w(r.windows_w),
                round(r.doors_m2, 1),
                w(r.doors_w),
                w(r.unheated_w),
                w(r.cooler_w),
                w(r.roof_w),
                w(r.floor_w),
                w(r.bridges_w),
                round(r.air_m3h, 0),
                w(r.air_w),
                w(r.reheat_w),
                w(r.total_w),
                w(r.w_per_m2()),
                C::text(self.t(r.own_emitter.unwrap_or(self.heat.settings.emitters.kind).label())),
                r.emitter.electric_w.map_or(C::Empty, w),
                r.emitter.radiators_dt50_w.map_or(C::Empty, w),
                r.emitter.floor_w_m2.map_or(C::Empty, w),
                C::text(self.t(if r.emitter.enough { "Yes" } else { "No" })),
            ]);
        }
        rows
    }

    fn cooling(&self) -> Rows {
        let mut rows = vec![self.head(&[
            "Room",
            "Dwelling",
            "Area (m²)",
            "Indoor (°C)",
            "Peak hour (solar time)",
            "Sun (W)",
            "Walls and windows (W)",
            "Occupants (W)",
            "Lighting (W)",
            "Equipment (W)",
            "Air (W)",
            "Latent (W)",
            "Total (W)",
            "W/m²",
        ])];
        for r in &self.cool.rooms {
            let p = &r.peak;
            rows.push(vec![
                C::text(r.name.clone()),
                C::text(r.dwelling.clone()),
                round(r.area_m2, 1),
                round(r.inside_c, 1),
                C::Num(f64::from(p.hour)),
                w(p.solar_w),
                w(p.envelope_w),
                w(p.people_w),
                w(p.lighting_w),
                w(p.equipment_w),
                w(p.air_w),
                w(p.latent_w),
                w(p.total_w()),
                w(r.w_per_m2()),
            ]);
        }
        rows
    }
}

fn method(m: HeatMethod) -> &'static str {
    match m {
        HeatMethod::Envelope => "Wall by wall",
        HeatMethod::Detailed => "Detailed (bridges by junction, Uw worked out)",
        HeatMethod::Express => "Express (G × volume)",
    }
}

fn roof(r: HeatRoof) -> &'static str {
    match r {
        HeatRoof::None => "Heated rooms",
        HeatRoof::Attic => "An unheated attic",
        HeatRoof::Flat => "A flat roof or an unheated room",
    }
}

fn floor(f: FloorOver) -> &'static str {
    match f {
        FloorOver::Outside => "The outside",
        FloorOver::CrawlSpace => "A crawl space",
        FloorOver::Ground => "The ground",
    }
}

fn source(s: ValueSource) -> &'static str {
    match s {
        ValueSource::Table => TABLE,
        ValueSource::Estimate => ESTIMATE,
        ValueSource::Typed => GIVEN,
    }
}

fn insulation(i: Insulation) -> &'static str {
    match i {
        Insulation::None => "None",
        Insulation::Inside => "Inside",
        Insulation::Outside => "Outside",
    }
}

fn shading(s: Shading) -> &'static str {
    match s {
        Shading::None => "None",
        Shading::Inner => "A blind inside",
        Shading::Outer => "A blind or shutter outside",
    }
}

/// The report's words in French; a word not here stays as it is.
fn french(key: &str) -> &str {
    WORDS.iter().find(|w| w.0 == key).map_or(key, |w| w.1)
}

#[rustfmt::skip]
const WORDS: &[(&str, &str)] = &[
    (GIVEN, "Donnée"),
    (SUPPOSED, "Supposée, à vérifier"),
    (ESTIMATE, "Estimation, à vérifier"),
    (TABLE, "Tableau de la méthode 3CL-DPE 2021"),
    ("Results", "Résultats"),
    ("Assumptions", "Hypothèses"),
    ("Heating", "Chauffage"),
    ("Cooling", "Climatisation"),
    ("Heating and cooling load", "Bilan chauffage et climatisation"),
    ("Rooms added up (to size the emitters)", "Somme des locaux (pour choisir les émetteurs)"),
    ("Building, without what the rooms give each other (boiler, heat pump)", "Bâtiment, sans ce que les locaux se donnent entre eux (chaudière, pompe à chaleur)"),
    ("Rooms added up, with the larger of the fresh air and the leaks", "Somme des locaux, avec le plus grand de l'air neuf et des infiltrations"),
    ("Rooms added up, with the fresh air and the leaks added", "Somme des locaux, avec l'air neuf et les infiltrations additionnés"),
    ("Heated area", "Surface chauffée"),
    ("Heated volume", "Volume chauffé"),
    ("Rooms not heated, left out", "Locaux non chauffés, écartés"),
    ("Building at its peak (outdoor unit)", "Bâtiment à sa pointe (groupe extérieur)"),
    ("Hour of that peak (solar time)", "Heure de cette pointe (heure solaire)"),
    ("Peaks of the rooms added up", "Somme des pointes des locaux"),
    ("Peak of the building, light inertia (estimate)", "Pointe du bâtiment, inertie légère (estimation)"),
    ("Peak of the building, medium inertia (estimate)", "Pointe du bâtiment, inertie moyenne (estimation)"),
    ("Peak of the building, heavy inertia (estimate)", "Pointe du bâtiment, inertie lourde (estimation)"),
    ("To know", "À savoir"),
    ("Roof not counted: nobody said what is above the rooms.", "Toiture non comptée : personne n'a dit ce qu'il y a au-dessus des locaux."),
    ("Lowest floor not counted: nobody said what is below the rooms.", "Plancher bas non compté : personne n'a dit ce qu'il y a en dessous des locaux."),
    ("The outdoor temperature in winter is supposed: to replace with that of the site.", "La température extérieure d'hiver est supposée : à remplacer par celle du site."),
    ("The outdoor temperature in summer is supposed: to replace with that of the site.", "La température extérieure d'été est supposée : à remplacer par celle du site."),
    ("Some heights under the ceiling are supposed: see the Heating sheet.", "Des hauteurs sous plafond sont supposées : voir la feuille Chauffage."),
    ("The sources differ on the power of the building and on the fresh air with heat recovery: both values are given, to check in the standard.", "Les sources se contredisent sur la puissance du bâtiment et sur l'air neuf avec récupération : les deux valeurs sont données, à vérifier dans la norme."),
    ("Powers to size the emitters and the units, not a regulatory thermal study.", "Puissances pour choisir les émetteurs et les machines, pas une étude thermique réglementaire."),
    ("Assumption", "Hypothèse"),
    ("Value", "Valeur"),
    ("Unit", "Unité"),
    ("Where it comes from", "D'où elle vient"),
    ("Starting value, to check", "Valeur de départ, à vérifier"),
    ("That of the period", "Celui de l'époque"),
    ("Method", "Méthode"),
    ("Outdoor temperature in winter", "Température extérieure de base"),
    ("Outdoor temperature in summer", "Température extérieure d'été, à l'heure la plus chaude"),
    ("Climatic zone", "Zone climatique"),
    ("Department", "Département"),
    ("Built or insulated", "Construit ou isolé"),
    ("1974 or before", "1974 ou avant"),
    ("2013 or after", "2013 ou après"),
    ("Above the rooms", "Au-dessus des locaux"),
    ("Below the rooms", "En dessous des locaux"),
    ("Heated rooms", "Des locaux chauffés"),
    ("An unheated attic", "Des combles non chauffés"),
    ("A flat roof or an unheated room", "Une toiture-terrasse ou un local non chauffé"),
    ("The outside", "L'extérieur"),
    ("A crawl space", "Un vide sanitaire"),
    ("The ground", "Le terre-plein"),
    ("U of the lowest floor, the ground counted", "U du plancher bas, terrain compté"),
    ("Glazing", "Vitrage"),
    ("Single", "Simple"),
    ("Double 4/6/4, air", "Double 4/6/4, air"),
    ("Double 4/16/4, air, low emissivity", "Double 4/16/4, air, peu émissif"),
    ("Double 4/16/4, argon, low emissivity", "Double 4/16/4, argon, peu émissif"),
    ("Triple, argon, low emissivity", "Triple, argon, peu émissif"),
    ("Window frames", "Menuiseries"),
    ("Metal with thermal break", "Métal à rupture de pont thermique"),
    ("Metal without thermal break", "Métal sans rupture de pont thermique"),
    ("Wood", "Bois"),
    ("Wood and metal", "Bois et métal"),
    ("U of windows with their own values", "U de fenêtres qui ont leurs propres valeurs"),
    ("U of doors with their own values", "U de portes qui ont leurs propres valeurs"),
    ("Their frame", "Leur menuiserie"),
    ("Their glazing", "Leur vitrage"),
    ("Their kind", "Leur type"),
    ("Outer doors", "Portes extérieures"),
    ("Glazed (as the windows)", "Vitrées (comme les fenêtres)"),
    ("Insulated", "Isolées"),
    ("Solid wood or PVC", "Pleines, bois ou PVC"),
    ("Solid metal", "Pleines, métal"),
    ("Insulation of the walls", "Isolation des murs"),
    ("None", "Aucune"),
    ("Inside", "Intérieure"),
    ("Outside", "Extérieure"),
    ("Wall by wall", "Paroi par paroi"),
    ("Detailed (bridges by junction, Uw worked out)", "Détaillée (ponts par liaison, Uw calculé)"),
    ("Express (G × volume)", "Express (G × volume)"),
    ("U of the outer walls whose layers are not known", "U des murs extérieurs dont les couches ne sont pas connues"),
    ("U of the inner walls", "U des murs intérieurs"),
    ("U of the roof", "U de la toiture"),
    ("U of the lowest floor", "U du plancher bas"),
    ("U of the roof slab drawn", "U de la dalle de toiture dessinée"),
    ("U of the floor slab drawn", "U de la dalle basse dessinée"),
    ("U of the windows", "U des fenêtres"),
    ("U of the doors", "U des portes"),
    ("Thermal bridges (added to U)", "Ponts thermiques (ajoutés au U)"),
    ("G of the express method", "G de la méthode express"),
    ("Thermal bridges in the heating load", "Ponts thermiques du chauffage"),
    ("Junction by junction, instead of the value added to U", "Liaison par liaison, à la place de la valeur ajoutée au U"),
    ("Air leaking in", "Infiltrations"),
    ("Heat recovered (double flow)", "Rendement de récupération (double flux)"),
    ("Fresh air and leaks", "Air neuf et infiltrations"),
    ("Added up", "Additionnés"),
    ("The larger of the two", "Le plus grand des deux"),
    ("Warm-up after setback", "Relance après réduit"),
    ("Share lost to an unheated room (b)", "Coefficient b vers un local non chauffé"),
    ("Emitters", "Émetteurs"),
    ("Electric radiator", "Radiateur électrique"),
    ("Electric radiator (W)", "Radiateur électrique (W)"),
    ("Radiators", "Radiateurs"),
    ("Underfloor heating", "Plancher chauffant"),
    ("Air units", "Unités à air"),
    ("Water, flow", "Eau, départ"),
    ("Water, return", "Eau, retour"),
    ("Month worked out", "Mois calculé"),
    ("Sun protection of the windows", "Protection solaire des fenêtres"),
    ("A blind inside", "Un store intérieur"),
    ("A blind or shutter outside", "Un store ou un volet extérieur"),
    ("Solar factor of the windows", "Facteur solaire des fenêtres"),
    ("Day to night difference", "Écart entre le jour et la nuit"),
    ("Outdoor humidity", "Humidité extérieure"),
    ("Indoor humidity", "Humidité intérieure"),
    ("Sun taken by the walls", "Soleil absorbé par les murs"),
    ("Occupant, sensible", "Occupant, chaleur sensible"),
    ("Occupant, latent", "Occupant, chaleur latente"),
    ("Lighting", "Éclairage"),
    ("Equipment", "Équipements"),
    ("Occupied from (solar hour)", "Occupé à partir de (heure solaire)"),
    ("Occupied to (solar hour)", "Occupé jusqu'à (heure solaire)"),
    ("Sun that is load at once (100 %: the walls store nothing)", "Soleil compté tout de suite (100 % : les murs ne stockent rien)"),
    ("Room", "Local"),
    ("Dwelling", "Logement"),
    ("Area (m²)", "Surface (m²)"),
    ("Height (m)", "Hauteur (m)"),
    ("Where the height comes from", "D'où vient la hauteur"),
    ("Given or read on the plan", "Donnée ou lue sur le plan"),
    ("Indoor (°C)", "Intérieur (°C)"),
    ("Outer walls (m²)", "Murs extérieurs (m²)"),
    ("Outer walls (W)", "Murs extérieurs (W)"),
    ("Windows (m²)", "Fenêtres (m²)"),
    ("Windows (W)", "Fenêtres (W)"),
    ("Doors (m²)", "Portes (m²)"),
    ("Doors (W)", "Portes (W)"),
    ("To unheated rooms (W)", "Vers des locaux non chauffés (W)"),
    ("To rooms heated less (W)", "Vers des locaux moins chauffés (W)"),
    ("Roof (W)", "Toiture (W)"),
    ("Lowest floor (W)", "Plancher bas (W)"),
    ("Thermal bridges (W)", "Ponts thermiques (W)"),
    ("Air (m³/h)", "Air (m³/h)"),
    ("Warm-up (W)", "Relance (W)"),
    ("Radiators, catalogue power at ΔT 50 (W)", "Radiateurs, puissance catalogue à ΔT 50 (W)"),
    ("Heated floor (W/m²)", "Plancher chauffant (W/m²)"),
    ("The emitters are enough", "Les émetteurs suffisent"),
    ("Yes", "Oui"),
    ("No", "Non"),
    ("Peak hour (solar time)", "Heure de pointe (heure solaire)"),
    ("Sun (W)", "Soleil (W)"),
    ("Walls and windows (W)", "Parois (W)"),
    ("Occupants (W)", "Occupants (W)"),
    ("Lighting (W)", "Éclairage (W)"),
    ("Equipment (W)", "Équipements (W)"),
    ("Latent (W)", "Latent (W)"),
];
