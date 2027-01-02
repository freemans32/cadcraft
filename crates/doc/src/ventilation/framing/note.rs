//! The calculation note of a frame as a workbook: what was supposed, the sections and how much of their strength they use, the joints, and the timber to order.

use super::{FrameParams, FrameStudy};
use crate::Result;
use crate::ventilation::{SheetCell as C, Workbook};

type Rows = Vec<Vec<C>>;

struct Note<'a> {
    p: &'a FrameParams,
    st: &'a FrameStudy,
    french: bool,
}

/// The note of frame `p` and its study `st`, in `lang` ("fr", else English).
pub fn frame_note(p: &FrameParams, st: &FrameStudy, lang: &str) -> Result<Vec<u8>> {
    let n = Note { p, st, french: lang.to_ascii_lowercase().starts_with("fr") };
    let mut wb = Workbook::new();
    wb.sheet(n.t("Results"), n.results())?;
    wb.sheet(n.t("Assumptions"), n.assumptions())?;
    wb.sheet(n.t("Joints"), n.joints())?;
    wb.sheet(n.t(if p.model.steel() { "Steel" } else { "Timber" }), n.timber())?;
    wb.to_bytes()
}

fn round(v: f64, digits: i32) -> C {
    let k = 10_f64.powi(digits);
    C::opt(Some((v * k).round() / k + 0.0))
}

impl Note<'_> {
    fn t<'k>(&self, key: &'k str) -> &'k str {
        if self.french { FRENCH.iter().find(|(en, _)| *en == key).map_or(key, |(_, fr)| fr) } else { key }
    }

    fn head(&self, cols: &[&str]) -> Vec<C> {
        cols.iter().map(|c| C::head(self.t(c))).collect()
    }

    fn line(&self, name: &str, v: C, unit: &str) -> Vec<C> {
        vec![C::text(self.t(name)), v, C::text(unit)]
    }

    fn results(&self) -> Rows {
        let (p, st) = (self.p, self.st);
        let mut rows = vec![
            vec![C::head(self.t("Roof frame")), C::text(p.name.clone())],
            vec![C::text(self.t("Sized in advance, for a drawing and a price. An engineer checks it before anything is ordered or built."))],
            vec![],
            self.head(&["Part", "Section (mm)", "Class", "Strength used (%)", "Stopped by", "Under"]),
        ];
        for c in &st.checks {
            rows.push(vec![
                C::text(self.t(p.part_label(c.part))),
                C::text(p.section(c.part).name()),
                C::text(p.class_of(c.part)),
                round(c.rate * 100.0, 0),
                C::text(self.t(c.by)),
                C::text(self.t(c.when)),
            ]);
        }
        rows.push(vec![]);
        rows.push(self.line("Bending of a truss in the end", round(st.bend_mm, 0), "mm"));
        rows.push(self.line("Share of the bending allowed", round(st.bend_rate * 100.0, 0), "%"));
        if st.lean_mm > 0.0 {
            rows.push(self.line("Heads of the posts moved by the wind", round(st.lean_mm, 0), "mm"));
        }
        rows.push(vec![]);
        rows.push(self.head(&["At each bearing of a truss"]));
        let b = &st.bearing;
        for (name, v) in [
            ("Down, without safety factor", b.down),
            ("Sideways, without safety factor", b.side),
            ("Down, with the safety factors", b.down_safe),
            ("Pulled up by the wind, with the safety factors", b.up_safe),
            ("Sideways, with the safety factors", b.side_safe),
        ] {
            rows.push(self.line(name, round(v, 1), "kN"));
        }
        rows.push(vec![]);
        rows.push(self.head(&["Along the ridge, to be held by the bracing"]));
        rows.push(self.line("Wind on the gable", round(st.along_wind, 1), "kN"));
        rows.push(self.line("Earthquake", round(st.along_quake, 1), "kN"));
        if !st.warnings.is_empty() {
            rows.push(vec![]);
            rows.push(self.head(&["To know"]));
            rows.extend(st.warnings.iter().map(|w| vec![C::text(self.t(w))]));
        }
        rows
    }

    fn assumptions(&self) -> Rows {
        let (p, st) = (self.p, self.st);
        let yes = |v: bool| C::text(self.t(if v { "Yes" } else { "No" }));
        let word = |v: &str| C::text(self.t(v));
        let mut rows = vec![self.head(&["Assumption", "Value", "Unit"])];
        let mut put = |name: &str, v: C, unit: &str| rows.push(self.line(name, v, unit));
        put("Shape", word(p.model.label()), "");
        put("Span between the axes of the walls", round(p.span_mm / 1000.0, 2), "m");
        put("Length along the ridge", round(p.length_mm / 1000.0, 2), "m");
        put("Slope", round(p.pitch_unit.of(p.pitch_deg), 1), p.pitch_unit.symbol());
        put("Four slopes", yes(p.hipped), "");
        if p.valley != super::FrameValley::None {
            put("Runs onto the next roof", word(p.valley.label()), "");
        }
        if let Some(w) = &p.wing {
            put("Span of the wing it carries", round(w.span_mm / 1000.0, 2), "m");
            put("Slope of that wing", round(p.pitch_unit.of(w.pitch_deg), 1), p.pitch_unit.symbol());
        }
        if p.model.steel() {
            put("Height of the posts", round(p.elevation_mm / 1000.0, 2), "m");
        }
        if p.model == super::FrameModel::SteelTruss {
            put("Height of the truss over the posts", round(p.truss_height_mm / 1000.0, 2), "m");
        }
        put("Trusses", C::Num(p.built_trusses().len() as f64), "");
        put("Widest gap between two trusses", round(p.gaps_m().into_iter().fold(0.0, f64::max), 2), "m");
        if !p.model.trussed() {
            put("Purlins on each slope, between the wall and the ridge", C::Num(f64::from(p.purlins)), "");
        }
        if p.model.raftered() {
            put("Purlins standing upright", yes(p.upright_purlins), "");
            put("Between two rafters", round(p.rafter_mm / 1000.0, 2), "m");
        }
        put("Overhang", round(p.overhang_mm / 1000.0, 2), "m");
        put("Overhang past the gables", round(p.gable_mm / 1000.0, 2), "m");
        put("Top of the walls above the ground", round(p.eaves_mm / 1000.0, 2), "m");
        put("Covering", word(p.cover.label()), "");
        if let Some(kg) = p.drawn_ceiling_kg_m2 {
            put("Ceiling drawn under it", round(kg, 1), "kg/m²");
        }
        // The one drawn counts in their place, but for the insulation beside the room of a loft.
        if p.drawn_ceiling_kg_m2.is_none() || p.model == super::FrameModel::TrussedLoft {
            put("Insulation", round(p.insulation_mm, 0), "mm");
        }
        if p.drawn_ceiling_kg_m2.is_none() {
            put("Plasterboard ceiling", yes(p.ceiling), "");
        }
        put("Solar panels", yes(p.solar), "");
        put("Ducts and units hung", round(p.hung_kg_m2, 0), "kg/m²");
        put("Weight of the slope", round(st.dead, 2), "kN/m²");
        if let Some(d) = &p.department {
            put("Department", C::text(d.clone()), "");
        }
        put("Snow region", word(p.snow_zone.label()), "");
        put("Altitude", round(p.altitude_m, 0), "m");
        put("Snow guards", yes(p.snow_guards), "");
        put("Snow on the ground", round(st.snow.ground, 2), "kN/m²");
        put("Snow on the roof", round(st.snow.roof, 2), "kN/m²");
        put("Exceptional snow on the roof", round(st.snow.exceptional, 2), "kN/m²");
        if st.snow.valley > 0.0 {
            put("Snow at the bottom of the valleys", round(st.snow.valley, 2), "kN/m²");
            put("Exceptional snow at the bottom of the valleys", round(st.snow.valley_exceptional, 2), "kN/m²");
        }
        put("Wind region", word(p.wind_region.label()), "");
        put("Surroundings", word(p.terrain.label()), "");
        put("Relief factor", round(p.relief, 2), "");
        put("A large door can stay open", yes(p.open_door), "");
        put("Peak wind pressure at the ridge", round(st.wind.peak, 2), "kN/m²");
        put("Fire resistance", round(p.fire_min, 0), "min");
        put("Seismic zone", C::Num(f64::from(p.seismic_zone)), "");
        put("Ground", word(p.soil.label()), "");
        put("Building", word(p.building.label()), "");
        if p.model.steel() {
            put("Steel", C::text("S235"), "");
        } else {
            put("Timber", word(p.timber.label()), "");
        }
        put("Most strength used by a section chosen by the tool", round(p.target * 100.0, 0), "%");
        rows
    }

    fn joints(&self) -> Rows {
        let mut rows = vec![self.head(&["Joint", "Count", "Force", "Unit", "Made with", "Size", "Strength used (%)"])];
        for j in &self.st.joints {
            rows.push(vec![
                C::text(self.t(j.name)),
                C::opt(j.count.map(|n| n as f64)),
                round(j.force_kn, 1),
                C::text(j.unit),
                C::text(self.t(j.fix)),
                C::text(j.size.clone()),
                C::opt(j.rate.map(|r| (r * 100.0).round())),
            ]);
        }
        rows
    }

    fn timber(&self) -> Rows {
        let mut rows = vec![self.head(&["Part", "Section (mm)", "Class", "Count", "Length (m)", "Volume (m³)", "Mass (kg)"])];
        let list = self.p.quantities(Some(self.st));
        for q in &list {
            let some = |v: f64, d| if v > 0.0 { round(v, d) } else { C::Empty };
            rows.push(vec![
                C::text(self.t(&q.part)),
                C::text(q.section.clone()),
                C::text(q.class.clone()),
                C::Num(q.count as f64),
                some(q.length_m, 1),
                some(q.volume_m3, 3),
                some(q.mass_kg, 0),
            ]);
        }
        let sum = |f: fn(&super::FrameQuantity) -> f64| list.iter().map(f).sum::<f64>();
        rows.push(vec![
            C::head(self.t("Total")),
            C::Empty,
            C::Empty,
            C::Empty,
            C::Empty,
            round(sum(|q| q.volume_m3), 3),
            round(sum(|q| q.mass_kg), 0),
        ]);
        rows
    }
}

/// The words of the note in French.
const FRENCH: &[(&str, &str)] = &[
    ("Results", "Résultats"),
    ("Assumptions", "Hypothèses"),
    ("Joints", "Assemblages"),
    ("Timber", "Bois"),
    ("Steel", "Acier"),
    ("Class", "Classe"),
    ("Roof frame", "Charpente"),
    (
        "Sized in advance, for a drawing and a price. An engineer checks it before anything is ordered or built.",
        "Prédimensionnement, pour un plan et un chiffrage. Un bureau d'études vérifie avant toute commande et toute construction.",
    ),
    ("Part", "Pièce"),
    ("Section (mm)", "Section (mm)"),
    ("Strength used (%)", "Taux de travail (%)"),
    ("Stopped by", "Limité par"),
    ("Under", "Sous"),
    ("Bending of a truss in the end", "Flèche finale d'une ferme"),
    ("Share of the bending allowed", "Part de la flèche admise"),
    ("At each bearing of a truss", "À chaque appui d'une ferme"),
    ("Down, without safety factor", "Vers le bas, sans pondération"),
    ("Sideways, without safety factor", "Horizontal, sans pondération"),
    ("Down, with the safety factors", "Vers le bas, pondéré"),
    ("Pulled up by the wind, with the safety factors", "Soulèvement par le vent, pondéré"),
    ("Sideways, with the safety factors", "Horizontal, pondéré"),
    ("Along the ridge, to be held by the bracing", "Dans le sens du faîtage, à reprendre par le contreventement"),
    ("Wind on the gable", "Vent sur le pignon"),
    ("Earthquake", "Séisme"),
    ("To know", "À savoir"),
    ("Assumption", "Hypothèse"),
    ("Value", "Valeur"),
    ("Unit", "Unité"),
    ("Yes", "Oui"),
    ("No", "Non"),
    ("Shape", "Modèle"),
    ("Span between the axes of the walls", "Portée entre axes des murs"),
    ("Length along the ridge", "Longueur dans le sens du faîtage"),
    ("Slope", "Pente"),
    ("Four slopes", "Quatre pans"),
    ("Runs onto the next roof", "Se prolonge sur le toit voisin"),
    ("First end", "Premier bout"),
    ("Second end", "Second bout"),
    ("Height of the posts", "Hauteur des poteaux"),
    ("Height of the truss over the posts", "Hauteur du treillis sur les poteaux"),
    ("Overhang past the gables", "Débord en pignon"),
    ("Heads of the posts moved by the wind", "Déplacement des têtes de poteaux sous le vent"),
    ("Steel portal", "Portique en acier"),
    ("Steel truss on posts", "Ferme treillis en acier, sur poteaux"),
    ("Rafter of the portal", "Traverse"),
    ("Top chord", "Membrure haute"),
    ("Bottom chord", "Membrure basse"),
    ("Post", "Poteau"),
    ("Valley board", "Planche de noue"),
    ("Haunch", "Jarret"),
    ("earthquake", "séisme"),
    ("Haunch, end plate and 8.8 bolts, estimated", "Jarret, platine et boulons 8.8, estimation"),
    ("Knee of the portal, the post and the rafter", "Angle du portique, poteau et traverse"),
    ("Lower flange of the rafter", "Semelle basse de la traverse"),
    ("Stay to every second purlin: the side buckling is worked out with them", "Bracon une panne sur deux : le déversement est calculé avec eux"),
    ("Weld at the ends of the top chords", "Soudure au bout des membrures hautes"),
    ("Weld at the ends of the bottom chords", "Soudure au bout des membrures basses"),
    ("Weld at the ends of the webs", "Soudure au bout des fiches et diagonales"),
    ("Weld all round, its throat", "Cordon tout autour, gorge"),
    ("Posts, at half their height", "Poteaux, à mi-hauteur"),
    ("Rail of the cladding that keeps them from going sideways", "Lisse de bardage qui les empêche de partir de côté"),
    ("Foot of a post, downwards", "Pied de poteau, vers le bas"),
    ("Base plate on its footing", "Platine sur son massif"),
    ("Foot of a post, upwards", "Pied de poteau, vers le haut"),
    ("Foot of a post, sideways", "Pied de poteau, horizontal"),
    ("Anchor bolts and footing", "Tiges d'ancrage et massif"),
    ("Foot of a post, bending", "Pied de poteau, encastrement"),
    ("Base plate, anchor bolts and footing, to be studied", "Platine, tiges d'ancrage et massif, à étudier"),
    ("Bolted cleat given for this force", "Échantignole boulonnée donnée pour cet effort"),
    ("Cross braces of the walls and of the slopes", "Croix de stabilité des murs et des versants"),
    ("Rod pulled alone, tightened", "Tirant rond, tendu, un seul travaille"),
    (
        "Bare steel does not stand a fire: a ceiling, a paint or boards have to protect it.",
        "L'acier nu ne tient pas au feu : un plafond, une peinture ou des plaques doivent le protéger.",
    ),
    (
        "Only steel sheet goes from purlin to purlin: another covering needs its own support.",
        "Seul le bac acier va de panne en panne : une autre couverture demande son propre support.",
    ),
    (
        "The posts of a portal push outwards at their feet: the footings or a tie in the ground have to hold them.",
        "Les poteaux d'un portique poussent vers l'extérieur au pied : les massifs ou un tirant au sol doivent les retenir.",
    ),
    (
        "These posts are held at their feet: the footings take their bending.",
        "Ces poteaux sont encastrés au pied : les massifs reprennent leur flexion.",
    ),
    (
        "The next roof carries the end of this one: its own frame counts it when it says which wing it carries. A roof without a frame here has to be checked apart.",
        "Le toit voisin porte le bout de celui-ci : sa charpente en tient compte quand elle indique l'aile qu'elle porte. Un toit sans charpente à cet endroit est à vérifier à part.",
    ),
    (
        "Sized under the wing it carries, where the snow gathers: away from the wing, smaller sections may do.",
        "Dimensionnée sous l'aile qu'elle porte, là où la neige s'accumule : loin de l'aile, des sections plus petites peuvent suffire.",
    ),
    ("Span of the wing it carries", "Portée de l'aile portée"),
    ("Slope of that wing", "Pente de cette aile"),
    ("Snow at the bottom of the valleys", "Neige au fond des noues"),
    ("Exceptional snow at the bottom of the valleys", "Neige exceptionnelle au fond des noues"),
    ("Trusses", "Fermes"),
    ("Widest gap between two trusses", "Plus grand entraxe des fermes"),
    ("Purlins on each slope, between the wall and the ridge", "Pannes par versant, entre le mur et le faîtage"),
    ("Purlins standing upright", "Pannes posées d'aplomb"),
    ("Between two rafters", "Entraxe des chevrons"),
    ("Overhang", "Débord"),
    ("Top of the walls above the ground", "Haut des murs au-dessus du terrain"),
    ("Covering", "Couverture"),
    ("Insulation", "Isolation"),
    ("Plasterboard ceiling", "Plafond en plaques de plâtre"),
    ("Ceiling drawn under it", "Plafond dessiné dessous"),
    ("Solar panels", "Panneaux solaires"),
    ("Ducts and units hung", "Gaines et appareils suspendus"),
    ("Weight of the slope", "Poids du versant"),
    ("Department", "Département"),
    ("Snow region", "Région de neige"),
    ("Altitude", "Altitude"),
    ("Snow guards", "Arrêts de neige"),
    ("Snow on the ground", "Neige au sol"),
    ("Snow on the roof", "Neige sur le toit"),
    ("Exceptional snow on the roof", "Neige exceptionnelle sur le toit"),
    ("Wind region", "Région de vent"),
    ("Surroundings", "Environnement"),
    ("Relief factor", "Coefficient de relief"),
    ("A large door can stay open", "Une grande porte peut rester ouverte"),
    ("Peak wind pressure at the ridge", "Pression de pointe du vent au faîtage"),
    ("Fire resistance", "Résistance au feu"),
    ("Seismic zone", "Zone sismique"),
    ("Ground", "Sol"),
    ("Building", "Bâtiment"),
    ("Most strength used by a section chosen by the tool", "Taux de travail visé par le choix automatique"),
    ("Joint", "Assemblage"),
    ("Count", "Nombre"),
    ("Force", "Effort"),
    ("Made with", "Réalisation"),
    ("Size", "Dimension"),
    ("Length (m)", "Longueur (m)"),
    ("Volume (m³)", "Volume (m³)"),
    ("Mass (kg)", "Masse (kg)"),
    ("Total", "Total"),
    ("Traditional truss", "Ferme traditionnelle"),
    ("Truss with a raised tie, for a loft", "Ferme à entrait retroussé, pour comble habitable"),
    ("Trussed rafters in a W", "Fermettes en W"),
    ("Trussed rafters for a loft", "Fermettes pour comble habitable"),
    ("Single slope, glued laminated beams", "Une pente, poutres en lamellé-collé"),
    ("Main beam", "Poutre principale"),
    ("Principal rafter", "Arbalétrier"),
    ("Tie beam", "Entrait"),
    ("King post", "Poinçon"),
    ("Strut", "Contrefiche"),
    ("Low stud", "Jambette"),
    ("Web", "Fiche ou diagonale"),
    ("Raised tie", "Entrait retroussé"),
    ("Purlin", "Panne"),
    ("Rafter", "Chevron"),
    ("Hip rafter", "Arêtier"),
    ("Brace", "Lien et contreventement"),
    ("Bolts", "Boulons"),
    ("Interlocking tiles, 45 kg/m²", "Tuiles mécaniques, 45 kg/m²"),
    ("Small plain tiles, 55 kg/m²", "Tuiles plates petit moule, 55 kg/m²"),
    ("Large plain tiles, 75 kg/m²", "Tuiles plates grand moule, 75 kg/m²"),
    ("Barrel tiles, 55 kg/m²", "Tuiles canal, 55 kg/m²"),
    ("Slates, 28 kg/m²", "Ardoises, 28 kg/m²"),
    ("Zinc on boards, 25 kg/m²", "Zinc sur voliges, 25 kg/m²"),
    ("Steel sheet, 8 kg/m²", "Bac acier, 8 kg/m²"),
    ("Region 1, 79 km/h", "Région 1, 79 km/h"),
    ("Region 2, 86 km/h", "Région 2, 86 km/h"),
    ("Region 3, 94 km/h", "Région 3, 94 km/h"),
    ("Region 4, 101 km/h", "Région 4, 101 km/h"),
    ("Countryside with hedges", "Campagne avec des haies"),
    ("Open country", "Rase campagne"),
    ("Sea or large lake", "Mer ou grand lac"),
    ("Small town, industrial estate", "Bourg, zone industrielle"),
    ("Dense town", "Ville dense"),
    ("A, rock", "A, rocher"),
    ("B, very firm", "B, très ferme"),
    ("C, average", "C, moyen"),
    ("D, soft", "D, mou"),
    ("E, soft over rock", "E, mou sur rocher"),
    ("Homes, usual offices", "Habitation, bureaux courants"),
    ("No long stay", "Sans séjour prolongé"),
    ("School, many people", "École, public nombreux"),
    ("Rescue, hospital", "Secours, hôpital"),
    ("strength", "résistance"),
    ("buckling", "flambement"),
    ("side buckling", "déversement"),
    ("shear", "cisaillement"),
    ("deflection", "flèche"),
    ("section burnt away", "section brûlée"),
    ("notch at the foot", "embrèvement du pied"),
    ("notch", "embrèvement"),
    ("contact at its head", "contact en tête"),
    ("weight", "poids"),
    ("snow", "neige"),
    ("exceptional snow", "neige exceptionnelle"),
    ("snow and wind", "neige et vent"),
    ("wind", "vent"),
    ("wind on the face", "vent de face"),
    ("wind from behind", "vent arrière"),
    ("wind on the gable", "vent de pignon"),
    ("roof lifted by the wind", "toit soulevé par le vent"),
    ("someone on the roof", "une personne sur le toit"),
    ("floor of the loft", "plancher du comble"),
    ("floor of the loft and snow", "plancher du comble et neige"),
    ("fire", "incendie"),
    ("the most loaded", "le cas le plus chargé"),
    ("Bolts, with a steel plate in the middle of the timber", "Boulons, avec une plaque d'acier au centre du bois"),
    ("Steel fitting, to be sized for this force", "Ferrure en acier, à faire dimensionner pour cet effort"),
    ("Foot of the principal rafter in the tie beam", "Pied d'arbalétrier dans l'entrait"),
    ("Notch, and timber left behind it", "Embrèvement, puis talon"),
    ("King post on the tie beam and on the rafters", "Poinçon sur l'entrait et sur les arbalétriers"),
    ("Struts, each end", "Contrefiches, chaque bout"),
    ("Notch and a holding bolt", "Embrèvement et un boulon de maintien"),
    ("Splice of the tie beam, longer than 6 m", "Enture de l'entrait, au-delà de 6 m"),
    ("Foot of the principal rafter when the roof is lifted", "Pied d'arbalétrier quand le toit est soulevé"),
    ("Raised tie on the principal rafters", "Entrait retroussé sur les arbalétriers"),
    ("Low studs, each end", "Jambettes, chaque bout"),
    ("Cut to lean, and a holding bolt", "Coupe d'appui et un boulon de maintien"),
    ("Ends of the principal rafters", "Bouts des arbalétriers"),
    ("Ends of the tie beams", "Bouts des entraits"),
    ("Ends of the webs", "Bouts des fiches et diagonales"),
    ("Ends of the raised ties", "Bouts des entraits retroussés"),
    ("Toothed plates, chosen by their maker for this force", "Plaques à dents, choisies par leur fabricant pour cet effort"),
    ("Bearing on the wall, downwards", "Appui sur le mur, vers le bas"),
    ("Timber laid on the wall, at least", "Bois posé sur le mur, au moins"),
    ("Truss to the wall, upwards", "Ancrage de la ferme au mur, vers le haut"),
    ("Anchor held by at least this much concrete", "Ancrage tenu par au moins ce volume de béton"),
    ("Not lifted: a usual anchor against sliding", "Pas de soulèvement : ancrage courant contre le glissement"),
    ("Push sideways on the wall", "Poussée horizontale sur le mur"),
    ("Ring beam, slab or tie rod", "Chaînage, dalle ou tirant"),
    ("Rafter on a purlin at the edge of the roof, upwards", "Chevron sur panne en rive de toit, vers le haut"),
    ("Screw or bracket given for this force", "Vis ou équerre donnée pour cet effort"),
    ("Purlin on a truss at the edge of the roof, upwards", "Panne sur ferme en rive de toit, vers le haut"),
    ("Cleat and bracket given for this force", "Échantignole et équerre données pour cet effort"),
    ("Hip rafter, bottom and top", "Arêtier, bas et haut"),
    ("Shoe or cut joint given for this force", "Sabot ou assemblage taillé donné pour cet effort"),
    ("Ridge braces, each end", "Liens de faîtage, chaque bout"),
    (
        "A section is too weak: take a larger one, bring the trusses closer or add purlins.",
        "Une section est trop faible : prenez-en une plus forte, rapprochez les fermes ou ajoutez des pannes.",
    ),
    ("A joint does not hold: take larger sections.", "Un assemblage ne tient pas : prenez des sections plus fortes."),
    (
        "Above 1000 m, snow drifts, the ice at the eaves and the snow guards have to be studied apart.",
        "Au-dessus de 1000 m, les accumulations de neige, la glace en rive et les arrêts de neige sont à étudier à part.",
    ),
    (
        "Trussed rafters are too thin to stand a fire bare: a ceiling has to protect them.",
        "Les fermettes sont trop minces pour tenir au feu sans protection : un plafond doit les protéger.",
    ),
    (
        "A raised tie pushes on the walls: a floor or a ring beam has to hold them.",
        "Un entrait retroussé pousse sur les murs : un plancher ou un chaînage doit les retenir.",
    ),
    (
        "In this seismic zone, the bracing and the anchoring have to be studied by an engineer.",
        "Dans cette zone sismique, le contreventement et les ancrages sont à étudier par un bureau d'études.",
    ),
    (
        "Without purlins, the rafters go from the wall to the ridge and the struts are left out.",
        "Sans panne, les chevrons vont du mur au faîtage et les contrefiches sont supprimées.",
    ),
    ("Under 40°, a loft has little headroom.", "Sous 40°, un comble a peu de hauteur utile."),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ventilation::{FrameModel, HvacUnits};

    #[test]
    fn every_word_a_study_can_say_has_its_french() {
        let known = |t: &str| FRENCH.iter().any(|(en, _)| *en == t);
        for (id, label) in FrameModel::ALL {
            let mut p = FrameParams::new("CH1", 9000.0, 12_000.0, HvacUnits::default());
            p.take_model(FrameModel::parse(id).unwrap());
            (p.fire_min, p.seismic_zone, p.altitude_m) = (30.0, 4, 1200.0);
            let st = p.choose_sections().unwrap();
            let words = st.checks.iter().flat_map(|c| [p.part_label(c.part), c.by, c.when]);
            let joints = st.joints.iter().flat_map(|j| [j.name, j.fix]);
            for w in words.chain(joints).chain(st.warnings.iter().copied()).chain([*label]) {
                assert!(known(w), "{w}");
            }
            assert!(frame_note(&p, &st, "fr").unwrap().len() > 1000);
        }
    }
}
