//! The timber or steel frame of a roof: trusses, purlins and rafters over a rectangle between two bearing walls or two rows of posts, with the sections worked
//! out from the snow, the wind and what covers it. It sizes in advance, for a drawing and a price: an engineer checks it before anything is ordered.

mod calc;
mod draw;
mod joints;
mod loads;
mod note;
mod pieces;
mod solver;
mod steel;
#[cfg(test)]
mod tests;
mod timber;
mod valley;

use std::collections::BTreeMap;

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::metalwork::choices;
use super::{HvacUnits, PitchUnit, check_label_height, check_name, invalid, xdata};
use crate::{EntityKind, RawTag, Result};

pub use calc::{FrameBearing, FrameCheck, FrameStudy};
pub use joints::FrameJoint;
pub use loads::{Snow as FrameSnow, Wind as FrameWind};
pub use note::frame_note;
pub(crate) use pieces::add_line as add_frame_line;
pub use pieces::{FramePiece, FrameQuantity};
use timber::Section;
pub use timber::{Section as FrameSection, SectionForm as FrameSectionForm};
pub use valley::FrameWing;

/// The registered application name and format of a roof frame's data.
pub const FRAME_APP: &str = "CADCRAFT_ROOFFRAME";
const FRAME_FORMAT: &str = "ROOFFRAME1";
/// The layers of the trusses, of the purlins, of the rafters and of what keeps them upright.
pub const FRAME_LAYER: &str = "A-ROOF-FRAM";
pub const FRAME_PURLIN_LAYER: &str = "A-ROOF-FRAM-PURL";
pub const FRAME_RAFTER_LAYER: &str = "A-ROOF-FRAM-RAFT";
pub const FRAME_BRACE_LAYER: &str = "A-ROOF-FRAM-BRAC";
/// The layer of the drawing of a truss seen straight on.
pub const FRAME_ELEVATION_LAYER: &str = "A-ROOF-FRAM-ELEV";
const MAX_TRUSSES: usize = 400;

choices! {
    /// The shape of the frame.
    FrameModel {
        Traditional = "traditional", "Traditional truss";
        Collar = "collar", "Truss with a raised tie, for a loft";
        TrussedW = "trussedW", "Trussed rafters in a W";
        TrussedLoft = "trussedLoft", "Trussed rafters for a loft";
        Mono = "mono", "Single slope, glued laminated beams";
        Portal = "portal", "Steel portal";
        SteelTruss = "steelTruss", "Steel truss on posts";
    }
}

choices! {
    /// What a piece of the frame is.
    FramePart {
        Principal = "principal", "Principal rafter";
        Tie = "tie", "Tie beam";
        KingPost = "kingPost", "King post";
        Strut = "strut", "Strut";
        Stud = "stud", "Low stud";
        Web = "web", "Web";
        Collar = "collar", "Raised tie";
        Purlin = "purlin", "Purlin";
        Rafter = "rafter", "Rafter";
        Hip = "hip", "Hip rafter";
        Brace = "brace", "Brace";
        Post = "post", "Post";
        Valley = "valley", "Valley board";
    }
}

choices! {
    /// The end of the frame that runs onto the slope of another roof: a wing of a building in an L or a T.
    FrameValley {
        None = "none", "No";
        Start = "start", "First end";
        End = "end", "Second end";
    }
}

choices! {
    TimberClass {
        C24 = "C24", "C24";
        C18 = "C18", "C18";
        C30 = "C30", "C30";
    }
}

choices! {
    /// What covers the roof, with its battens or its boards.
    FrameCover {
        Tiles = "tiles", "Interlocking tiles, 45 kg/m²";
        SmallPlain = "smallPlain", "Small plain tiles, 55 kg/m²";
        LargePlain = "largePlain", "Large plain tiles, 75 kg/m²";
        Barrel = "barrel", "Barrel tiles, 55 kg/m²";
        Slate = "slate", "Slates, 28 kg/m²";
        Zinc = "zinc", "Zinc on boards, 25 kg/m²";
        Steel = "steel", "Steel sheet, 8 kg/m²";
    }
}

choices! {
    SnowZone {
        A2 = "A2", "A2";
        A1 = "A1", "A1";
        B1 = "B1", "B1";
        B2 = "B2", "B2";
        C1 = "C1", "C1";
        C2 = "C2", "C2";
        D = "D", "D";
        E = "E", "E";
    }
}

choices! {
    WindRegion {
        Two = "2", "Region 2, 86 km/h";
        One = "1", "Region 1, 79 km/h";
        Three = "3", "Region 3, 94 km/h";
        Four = "4", "Region 4, 101 km/h";
    }
}

choices! {
    /// What is around the building.
    Terrain {
        Hedges = "IIIa", "Countryside with hedges";
        Open = "II", "Open country";
        Sea = "0", "Sea or large lake";
        Suburb = "IIIb", "Small town, industrial estate";
        Town = "IV", "Dense town";
    }
}

choices! {
    SoilClass {
        B = "B", "B, very firm";
        A = "A", "A, rock";
        C = "C", "C, average";
        D = "D", "D, soft";
        E = "E", "E, soft over rock";
    }
}

choices! {
    /// What the building is for, for the earthquakes.
    BuildingUse {
        Usual = "2", "Homes, usual offices";
        Rare = "1", "No long stay";
        Public = "3", "School, many people";
        Vital = "4", "Rescue, hospital";
    }
}

impl FrameModel {
    /// Thin trussed rafters that carry the covering themselves, without purlins.
    pub fn trussed(self) -> bool {
        matches!(self, FrameModel::TrussedW | FrameModel::TrussedLoft)
    }

    /// Steel frames on their own posts, from the floor up, whose purlins carry the covering without rafters.
    pub fn steel(self) -> bool {
        matches!(self, FrameModel::Portal | FrameModel::SteelTruss)
    }

    /// Whether rafters lie on its purlins.
    fn raftered(self) -> bool {
        !self.trussed() && !self.steel()
    }

    /// Whether it can run onto the slope of the next roof.
    pub fn takes_valley(self) -> bool {
        matches!(self, FrameModel::Traditional | FrameModel::Collar)
    }

    /// The least slope this shape makes sense with, degrees.
    pub fn least_slope(self) -> f64 {
        match self {
            FrameModel::Traditional | FrameModel::TrussedW => 12.0,
            FrameModel::Collar => 30.0,
            FrameModel::TrussedLoft => 35.0,
            FrameModel::Mono | FrameModel::Portal | FrameModel::SteelTruss => 2.0,
        }
    }

    /// The pieces whose section is chosen.
    pub fn parts(self, hipped: bool) -> &'static [FramePart] {
        use FramePart::*;
        match self {
            FrameModel::Traditional if hipped => &[Rafter, Purlin, Principal, Tie, KingPost, Strut, Hip],
            FrameModel::Traditional => &[Rafter, Purlin, Principal, Tie, KingPost, Strut],
            FrameModel::Collar => &[Rafter, Purlin, Principal, Collar, Stud],
            FrameModel::TrussedW => &[Principal, Tie, Web],
            FrameModel::TrussedLoft => &[Principal, Tie, Collar, Web],
            FrameModel::Mono => &[Rafter, Purlin, Principal],
            FrameModel::Portal => &[Purlin, Principal, Post, Brace],
            FrameModel::SteelTruss => &[Purlin, Principal, Tie, Web, Post, Brace],
        }
    }
}

impl FrameCover {
    /// kN/m² of slope.
    fn kn_m2(self) -> f64 {
        match self {
            FrameCover::Tiles => 0.45,
            FrameCover::SmallPlain | FrameCover::Barrel => 0.55,
            FrameCover::LargePlain => 0.75,
            FrameCover::Slate => 0.28,
            FrameCover::Zinc => 0.25,
            FrameCover::Steel => 0.08,
        }
    }
}

impl SnowZone {
    /// The snow on the ground under 200 m, and the exceptional one, kN/m².
    fn kn_m2(self) -> (f64, f64) {
        match self {
            SnowZone::A1 => (0.45, 0.0),
            SnowZone::A2 => (0.45, 1.0),
            SnowZone::B1 => (0.55, 1.0),
            SnowZone::B2 => (0.55, 1.35),
            SnowZone::C1 => (0.65, 0.0),
            SnowZone::C2 => (0.65, 1.35),
            SnowZone::D => (0.9, 1.8),
            SnowZone::E => (1.4, 0.0),
        }
    }
}

impl WindRegion {
    fn metres_per_second(self) -> f64 {
        match self {
            WindRegion::One => 22.0,
            WindRegion::Two => 24.0,
            WindRegion::Three => 26.0,
            WindRegion::Four => 28.0,
        }
    }
}

impl Terrain {
    /// Its roughness, and the height under which the wind no longer weakens, m.
    fn roughness(self) -> (f64, f64) {
        match self {
            Terrain::Sea => (0.005, 1.0),
            Terrain::Open => (0.05, 2.0),
            Terrain::Hedges => (0.2, 5.0),
            Terrain::Suburb => (0.5, 9.0),
            Terrain::Town => (1.0, 15.0),
        }
    }
}

/// The snow zones and the wind regions of the departments (CSTB booklets 3655 and 3656, 2009). A department with several takes the hardest.
const SNOW_DEPARTMENTS: [(SnowZone, &str); 8] = [
    (SnowZone::A1, "10 14 18 21 22 27 28 29 35 36 37 41 44 45 49 50 51 52 53 56 58 60 61 62 72 75 76 77 78 79 80 85 86 89 91 92 93 94 95"),
    (SnowZone::A2, "03 12 13 15 16 17 19 23 24 2A 2B 32 33 40 42 43 46 47 48 63 64 65 69 82 87"),
    (SnowZone::B1, "71"),
    (SnowZone::B2, "30"),
    (SnowZone::C1, "02 04 05 06 08 39 54 55 57 59 67 68 70 88"),
    (SnowZone::C2, "01 07 09 26 31 34 38 81 83 84 90"),
    (SnowZone::D, "11 66"),
    (SnowZone::E, "25 73 74"),
];
const WIND_DEPARTMENTS: [(WindRegion, &str); 3] = [
    (WindRegion::One, "16 19 23 24 32 39 46 47 65 73 74 82 86 87"),
    (WindRegion::Three, "11 13 17 22 29 30 34 44 56 59 62 66 76 80 85"),
    (WindRegion::Four, "2A 2B"),
];

/// The snow zone and the wind region of a department of metropolitan France, the hardest it has.
pub fn frame_climate(department: &str) -> Option<(SnowZone, WindRegion)> {
    let code = super::department(department)?.code;
    let has = |list: &str| list.split(' ').any(|c| c == code);
    let snow = SNOW_DEPARTMENTS.iter().find(|(_, l)| has(l))?.0;
    let wind = WIND_DEPARTMENTS.iter().find(|(_, l)| has(l)).map_or(WindRegion::Two, |w| w.0);
    Some((snow, wind))
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn no_valley() -> FrameValley {
    FrameValley::None
}

fn is_no_valley(v: &FrameValley) -> bool {
    *v == FrameValley::None
}

fn default_truss_height_mm() -> f64 {
    1000.0
}

/// The frame of a roof. Its origin is on the axis of a bearing wall: the ridge goes along +x, the trusses across, along +y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameParams {
    pub name: String,
    pub model: FrameModel,
    /// Between the axes of the two bearing walls, and along the ridge, mm.
    pub span_mm: f64,
    pub length_mm: f64,
    /// Its slope, degrees, and how the slopes are written.
    pub pitch_deg: f64,
    #[serde(default, skip_serializing_if = "PitchUnit::is_degrees")]
    pub pitch_unit: PitchUnit,
    /// How far the rafters go past the axis of the wall, seen from above, mm.
    pub overhang_mm: f64,
    /// How far the purlins go past the axis of a gable wall, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gable_mm: f64,
    /// The end that runs onto the slope of the next roof, and that slope when it is not the same, degrees.
    #[serde(default = "no_valley", skip_serializing_if = "is_no_valley")]
    pub valley: FrameValley,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valley_pitch_deg: Option<f64>,
    /// The wing that runs onto this frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<FrameWing>,
    /// The height of a steel truss over its posts, between the axes of its chords, mm.
    #[serde(default = "default_truss_height_mm")]
    pub truss_height_mm: f64,
    /// The top of the walls above the floor of its level (that of the posts of a steel frame), then above the ground outside, mm.
    pub elevation_mm: f64,
    pub eaves_mm: f64,
    /// Four slopes: traditional trusses only.
    #[serde(default)]
    pub hipped: bool,
    /// The most between two trusses, mm, and their places along the ridge when they are chosen one by one.
    pub spacing_mm: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusses_at_mm: Vec<f64>,
    /// Purlins on each slope, between the wall and the ridge.
    pub purlins: u32,
    pub rafter_mm: f64,
    /// The purlins stand upright, not square to the slope.
    #[serde(default)]
    pub upright_purlins: bool,
    /// The height under the raised tie, and the width of the room of a loft, mm.
    pub loft_height_mm: f64,
    pub loft_width_mm: f64,
    /// The department the zones come from, when one was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department: Option<String>,
    pub snow_zone: SnowZone,
    pub altitude_m: f64,
    #[serde(default)]
    pub snow_guards: bool,
    pub wind_region: WindRegion,
    pub terrain: Terrain,
    /// 1 on flat land, more on a crest.
    pub relief: f64,
    #[serde(default)]
    pub open_door: bool,
    pub cover: FrameCover,
    pub insulation_mm: f64,
    pub ceiling: bool,
    /// The weight of the ceiling drawn under it with its insulation, kg/m²: it takes the place of the two above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_ceiling_kg_m2: Option<f64>,
    #[serde(default)]
    pub solar: bool,
    /// Ducts and units hung from the frame, kg/m².
    #[serde(default)]
    pub hung_kg_m2: f64,
    /// Minutes the timber has to stand in a fire: 0, 15 or 30.
    #[serde(default)]
    pub fire_min: f64,
    pub seismic_zone: u8,
    pub soil: SoilClass,
    pub building: BuildingUse,
    pub timber: TimberClass,
    /// How much of its strength a section chosen by the tool uses at most.
    pub target: f64,
    /// The section of each part, and the parts whose section was chosen by hand.
    #[serde(default)]
    pub sections: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_hand: Vec<FramePart>,
    pub show_label: bool,
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

impl FrameParams {
    /// A traditional frame over `span` by `length` mm, its sections not yet chosen.
    pub fn new(name: &str, span_mm: f64, length_mm: f64, units: HvacUnits) -> FrameParams {
        FrameParams {
            name: name.trim().to_string(),
            model: FrameModel::Traditional,
            span_mm,
            length_mm,
            pitch_deg: 35.0,
            pitch_unit: PitchUnit::Degrees,
            overhang_mm: 400.0,
            gable_mm: 400.0,
            valley: FrameValley::None,
            valley_pitch_deg: None,
            wing: None,
            truss_height_mm: default_truss_height_mm(),
            elevation_mm: 2700.0,
            eaves_mm: 2700.0,
            hipped: false,
            spacing_mm: 4000.0,
            trusses_at_mm: Vec::new(),
            purlins: 2,
            rafter_mm: 600.0,
            upright_purlins: false,
            loft_height_mm: 2400.0,
            loft_width_mm: 4000.0,
            department: None,
            snow_zone: SnowZone::A2,
            altitude_m: 150.0,
            snow_guards: false,
            wind_region: WindRegion::Two,
            terrain: Terrain::Hedges,
            relief: 1.0,
            open_door: false,
            cover: FrameCover::Tiles,
            insulation_mm: 300.0,
            ceiling: true,
            solar: false,
            hung_kg_m2: 0.0,
            drawn_ceiling_kg_m2: None,
            fire_min: 0.0,
            seismic_zone: 2,
            soil: SoilClass::B,
            building: BuildingUse::Usual,
            timber: TimberClass::C24,
            target: 0.85,
            sections: BTreeMap::new(),
            by_hand: Vec::new(),
            show_label: true,
            label_height_mm: 150.0,
            units,
        }
    }

    /// Gives it `model` with the spacing, the slope and the covering that go with it.
    pub fn take_model(&mut self, model: FrameModel) {
        if model == self.model {
            return;
        }
        let was_steel = self.model.steel();
        self.model = model;
        (self.hipped, self.by_hand) = (self.hipped && model == FrameModel::Traditional, Vec::new());
        self.sections.clear();
        if !model.takes_valley() {
            (self.valley, self.wing) = (FrameValley::None, None);
        }
        if model.steel() != was_steel {
            // A shed has no ceiling under its roof, and little insulation.
            (self.ceiling, self.insulation_mm) = if model.steel() { (false, 100.0) } else { (true, 300.0) };
        }
        self.trusses_at_mm.clear();
        let slope = self.pitch_deg;
        (self.spacing_mm, self.purlins, self.pitch_deg) = match model {
            FrameModel::Traditional => (4000.0, 2, slope.max(20.0)),
            FrameModel::Collar => (3500.0, 2, slope.max(40.0)),
            FrameModel::TrussedW => (600.0, 0, slope.max(15.0)),
            FrameModel::TrussedLoft => (600.0, 0, slope.max(40.0)),
            FrameModel::Mono => (4000.0, 5, slope.min(15.0)),
            FrameModel::Portal => (5000.0, 5, slope.min(10.0)),
            FrameModel::SteelTruss => (5000.0, 5, slope.min(6.0)),
        };
        if (model == FrameModel::Mono || model.steel()) && self.cover != FrameCover::Zinc {
            self.cover = FrameCover::Steel;
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("roof frame", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !ok(self.span_mm, 2000.0, if self.model.steel() { 40_000.0 } else { 25_000.0 }) || !ok(self.length_mm, 1000.0, 200_000.0) {
            return Err(invalid("A roof frame spans 2 to 25 m, 40 m in steel, and is 1 to 200 m long."));
        }
        if !ok(self.pitch_deg, self.model.least_slope(), 60.0) {
            return Err(invalid(
                "This frame needs another slope: 12 to 60° (21.3 to 173 %) for a truss, 30° (58 %) at least for a raised tie, 35° (70.1 %) for a trussed loft, 2 to 60° (3.5 to 173 %) for a single slope and for steel.",
            ));
        }
        if !(ok(self.overhang_mm, 0.0, 1500.0) && ok(self.elevation_mm, -1.0e5, 1.0e5) && ok(self.eaves_mm, 500.0, 50_000.0)) {
            return Err(invalid("A roof frame goes 0 to 1500 mm past the walls, whose top is 0.5 to 50 m above the ground."));
        }
        if !ok(self.gable_mm, 0.0, 1500.0) {
            return Err(invalid("A roof goes 0 to 1500 mm past its gables."));
        }
        if self.model.steel() && !(ok(self.elevation_mm, 2000.0, 20_000.0) && ok(self.truss_height_mm, 300.0, 5000.0)) {
            return Err(invalid("The posts of a steel frame are 2 to 20 m high, and its trusses 0.3 to 5 m."));
        }
        if self.valley != FrameValley::None && (!self.model.takes_valley() || self.hipped || !self.valley_pitch_deg.is_none_or(|v| ok(v, 12.0, 60.0)))
        {
            return Err(invalid("Only a truss with purlins and two slopes runs onto another roof, whose slope is 12 to 60° (21.3 to 173 %)."));
        }
        let carried = |w: &FrameWing| self.model.takes_valley() && ok(w.span_mm, 1000.0, 25_000.0) && ok(w.pitch_deg, 12.0, 60.0) && w.purlins <= 15;
        if !self.wing.as_ref().is_none_or(carried) {
            return Err(invalid(
                "Only a truss with purlins and two or four slopes carries a wing, 1 to 25 m wide with a slope of 12 to 60° (21.3 to 173 %).",
            ));
        }
        if self.hipped && (self.model != FrameModel::Traditional || self.length_mm < self.span_mm + 1000.0) {
            return Err(invalid("Four slopes need traditional trusses and a length at least 1 m more than the span."));
        }
        if !(ok(self.spacing_mm, 300.0, 8000.0) && ok(self.rafter_mm, 200.0, 1200.0)) || self.purlins > 15 {
            return Err(invalid("Trusses are 300 to 8000 mm apart, rafters 200 to 1200 mm, with 15 purlins at most on a slope."));
        }
        if self.trusses_at_mm.len() > MAX_TRUSSES
            || !self.trusses_at_mm.iter().all(|v| ok(*v, 0.0, self.length_mm))
            || (self.trusses_at_mm.is_empty() && self.length_mm / self.spacing_mm > MAX_TRUSSES as f64)
        {
            return Err(invalid(format!("A frame has at most {MAX_TRUSSES} trusses, each placed along the ridge.")));
        }
        if !(ok(self.loft_height_mm, 1500.0, 6000.0) && ok(self.loft_width_mm, 1000.0, 20_000.0)) {
            return Err(invalid("The room of a loft is 1.5 to 6 m high and 1 to 20 m wide."));
        }
        if !(ok(self.altitude_m, 0.0, 2000.0) && ok(self.relief, 0.5, 2.0) && (1..=5).contains(&self.seismic_zone)) {
            return Err(invalid("The altitude is 0 to 2000 m, the relief 0.5 to 2 and the seismic zone 1 to 5."));
        }
        if !(ok(self.insulation_mm, 0.0, 1000.0)
            && ok(self.hung_kg_m2, 0.0, 500.0)
            && self.drawn_ceiling_kg_m2.is_none_or(|kg| ok(kg, 0.0, 500.0))
            && ok(self.target, 0.3, 1.0))
            || ![0.0, 15.0, 30.0].contains(&self.fire_min)
        {
            return Err(invalid(
                "The insulation is 1 m at most, what is hung 500 kg/m², the strength used 0.3 to 1, and the fire 0, 15 or 30 minutes.",
            ));
        }
        let fits =
            |(k, v): (&String, &String)| FramePart::parse(k).zip(Section::parse(v)).is_some_and(|(part, s)| part.id() == k && self.takes(part, &s));
        if self.sections.len() > FramePart::ALL.len() || !self.sections.iter().all(fits) {
            return Err(invalid(
                "A section of timber is written like 75x225, 20 to 2000 mm; one of steel like IPE 200, or 80x80x4 for a tube, and D20 for a brace.",
            ));
        }
        // Places given one by one still leave no gap the pieces between them cannot cross.
        if self.gaps_m().iter().any(|g| *g > 8.0) {
            return Err(invalid("Two trusses are more than 8 m apart."));
        }
        Ok(())
    }

    /// Where the trusses are along the ridge, mm, the gables among them; between the hips of a roof with four slopes.
    pub fn trusses(&self) -> Vec<f64> {
        let (from, to) = if self.hipped { (self.span_mm / 2.0, self.length_mm - self.span_mm / 2.0) } else { (0.0, self.length_mm) };
        if !self.trusses_at_mm.is_empty() {
            let mut at: Vec<f64> = self.trusses_at_mm.iter().map(|v| v.clamp(from, to)).chain([from, to]).collect();
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 50.0);
            return at;
        }
        let n = ((to - from) / self.spacing_mm - 1e-6).ceil().clamp(1.0, MAX_TRUSSES as f64) as usize;
        (0..=n).map(|k| from + (to - from) * k as f64 / n as f64).collect()
    }

    pub(crate) fn gaps_m(&self) -> Vec<f64> {
        self.trusses().windows(2).map(|w| (w[1] - w[0]) / 1000.0).collect()
    }

    /// Whether the gable walls carry the purlins in place of the first and last trusses.
    fn gables_carry(&self) -> bool {
        self.model.raftered() && !self.hipped
    }

    /// Whether `part` can be made of `s`.
    fn takes(&self, part: FramePart, s: &Section) -> bool {
        use timber::SectionForm::{Rod, Solid};
        match (self.model.steel(), part) {
            (true, FramePart::Brace) => s.form == Rod,
            (true, _) => s.form != Rod && s.form != Solid,
            _ => s.form == Solid,
        }
    }

    /// How far along the ridge a point `up` mm over the start of the covering goes before it meets the slope of the next roof.
    fn valley_reach_mm(&self, up: f64) -> f64 {
        up.max(0.0) / self.valley_pitch_deg.unwrap_or(self.pitch_deg).to_radians().tan()
    }

    /// The end of the ridge past the wall, where the roof meets the next one: from the axis of the wall, mm.
    pub fn valley_mm(&self) -> f64 {
        if self.valley == FrameValley::None { 0.0 } else { self.valley_reach_mm(self.ridge_mm() - self.cover_mm()) }
    }

    /// The trusses really built.
    pub fn built_trusses(&self) -> Vec<f64> {
        let all = self.trusses();
        if !self.gables_carry() {
            return all;
        }
        // No gable where the roof runs onto the next one: a truss is there.
        let from = usize::from(self.valley != FrameValley::Start);
        let to = all.len() - usize::from(self.valley != FrameValley::End);
        all[from..to].to_vec()
    }

    /// Whether these parts are made of glued laminated timber.
    fn laminated(&self, part: FramePart) -> bool {
        self.model == FrameModel::Mono && part == FramePart::Principal
    }

    /// What `part` is called in this model.
    pub fn part_label(&self, part: FramePart) -> &'static str {
        match (self.model, part) {
            (FrameModel::Mono, FramePart::Principal) => "Main beam",
            (FrameModel::Portal, FramePart::Principal) => "Rafter of the portal",
            (FrameModel::SteelTruss, FramePart::Principal) => "Top chord",
            (FrameModel::SteelTruss, FramePart::Tie) => "Bottom chord",
            _ => part.label(),
        }
    }

    /// The section of `part`: the one kept, else the smallest there is.
    pub fn section(&self, part: FramePart) -> Section {
        self.sections.get(part.id()).and_then(|t| Section::parse(t)).or_else(|| self.catalogue(part).first().copied()).unwrap_or(Section::BRACE)
    }

    /// The usual sections of `part`, from the smallest.
    pub fn catalogue(&self, part: FramePart) -> &'static [Section] {
        timber::catalogue(self.model, part)
    }

    /// The top of the rafters, or of the purlins of a steel frame, over the axis of the wall, mm above the floor: where a roof laid on them starts.
    pub fn cover_mm(&self) -> f64 {
        let cos = self.pitch_deg.to_radians().cos();
        let l = pieces::Layers::of(self);
        l.axis_mm(self) + l.top / cos
    }

    /// The top of the ridge, mm above the floor.
    pub fn ridge_mm(&self) -> f64 {
        let run = if self.model == FrameModel::Mono { self.span_mm } else { self.span_mm / 2.0 };
        self.cover_mm() + run * self.pitch_deg.to_radians().tan()
    }

    /// Its corners in the block, drawing units, anticlockwise from the origin.
    pub fn corners(&self) -> [Vec2; 4] {
        let (l, s) = (self.units.to_units(self.length_mm), self.units.to_units(self.span_mm));
        [Vec2::ZERO, Vec2::new(l, 0.0), Vec2::new(l, s), Vec2::new(0.0, s)]
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(FRAME_APP, FRAME_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<FrameParams> {
        let p: FrameParams = xdata::from_xdata(FRAME_APP, FRAME_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The roof frame an object is, when it is a block reference carrying usable data.
pub fn frame_of(e: &crate::Entity) -> Option<FrameParams> {
    match &e.kind {
        EntityKind::Insert(_) => FrameParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

pub(super) fn frame_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    let rgb = match name {
        FRAME_LAYER | FRAME_ELEVATION_LAYER => Rgb(0xc9, 0x87, 0x39),
        FRAME_PURLIN_LAYER => Rgb(0xd9, 0x9f, 0x55),
        FRAME_RAFTER_LAYER => Rgb(0xa9, 0x8a, 0x5c),
        FRAME_BRACE_LAYER => Rgb(0x8f, 0x9a, 0x7a),
        _ => return None,
    };
    Some(Color::True(rgb))
}
