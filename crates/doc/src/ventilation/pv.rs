//! A field of photovoltaic modules in plan: one object holds all its rows and columns. Like the other plan objects it is a block reference to an anonymous
//! block, its data travelling as extended data of its own application.
//!
//! [`PvArrayParams::modules`] is the one place that says where each module stands (its four corners in plan, the height of each corner, its row and
//! column): the drawing, the quantities, the exchange files and the 3D view all read it, so they cannot disagree.
//!
//! The module sizes in [`PV_MODULES`] are generic sizes to start from. Check them on the data sheet of the product that is chosen.

use cadcraft_geom::{Vec2, point_in_polygon};
use serde::{Deserialize, Serialize};

use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, check_label_height, check_name, cool_load::sun, invalid, label, v3, xdata};
use crate::{EntityKind, RawTag, Result};

pub const PV_APP: &str = "CADCRAFT_PV";
const PV_FORMAT: &str = "PV1";
pub const PV_LAYER: &str = "A-PV";

/// The most rows and columns of one field, and the most modules taken out of it one by one (they are kept in the object's data).
pub const MAX_PV_ROWS: u32 = 200;
pub const MAX_PV_COLUMNS: u32 = 500;
pub const MAX_PV_REMOVED: usize = 1000;

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

fn default_north() -> f64 {
    90.0
}

fn default_latitude() -> f64 {
    46.0
}

fn default_gap() -> f64 {
    20.0
}

fn default_rails() -> u32 {
    2
}

/// What a module is: its size and its electrical data, from its data sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PvModule {
    /// The catalogue entry it comes from, `"custom"` for one typed in.
    pub id: String,
    pub name: String,
    /// The long and the short side, mm, and the thickness with its frame.
    pub length_mm: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    /// The power at standard test conditions, W.
    pub power_wc: f64,
    pub voc_v: f64,
    pub vmp_v: f64,
    pub isc_a: f64,
    pub imp_a: f64,
    /// The change with temperature, % per kelvin (negative for the power and the voltage).
    pub pmax_pct_k: f64,
    pub voc_pct_k: f64,
    pub isc_pct_k: f64,
    pub weight_kg: f64,
}

impl Default for PvModule {
    fn default() -> Self {
        PV_MODULES[0].to_module()
    }
}

/// A generic module of the catalogue.
pub struct PvModel {
    pub id: &'static str,
    pub name: &'static str,
    pub length_mm: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    pub power_wc: f64,
    pub voc_v: f64,
    pub vmp_v: f64,
    pub isc_a: f64,
    pub imp_a: f64,
    pub weight_kg: f64,
}

impl PvModel {
    pub fn to_module(&self) -> PvModule {
        PvModule {
            id: self.id.into(),
            name: self.name.into(),
            length_mm: self.length_mm,
            width_mm: self.width_mm,
            thickness_mm: self.thickness_mm,
            power_wc: self.power_wc,
            voc_v: self.voc_v,
            vmp_v: self.vmp_v,
            isc_a: self.isc_a,
            imp_a: self.imp_a,
            pmax_pct_k: -0.34,
            voc_pct_k: -0.27,
            isc_pct_k: 0.05,
            weight_kg: self.weight_kg,
        }
    }
}

/// Common sizes, without a make. These are typical values, to check on the data sheet of the product chosen.
pub const PV_MODULES: &[PvModel] = &[
    PvModel {
        id: "g430",
        name: "Generic 430 Wc",
        length_mm: 1722.0,
        width_mm: 1134.0,
        thickness_mm: 30.0,
        power_wc: 430.0,
        voc_v: 38.2,
        vmp_v: 32.1,
        isc_a: 14.0,
        imp_a: 13.4,
        weight_kg: 21.5,
    },
    PvModel {
        id: "g500",
        name: "Generic 500 Wc",
        length_mm: 2094.0,
        width_mm: 1134.0,
        thickness_mm: 35.0,
        power_wc: 500.0,
        voc_v: 45.9,
        vmp_v: 38.4,
        isc_a: 13.8,
        imp_a: 13.0,
        weight_kg: 26.0,
    },
    PvModel {
        id: "g580",
        name: "Generic 580 Wc",
        length_mm: 2278.0,
        width_mm: 1134.0,
        thickness_mm: 35.0,
        power_wc: 580.0,
        voc_v: 51.8,
        vmp_v: 43.4,
        isc_a: 14.1,
        imp_a: 13.4,
        weight_kg: 28.5,
    },
    PvModel {
        id: "g380",
        name: "Generic 380 Wc, 72 cells",
        length_mm: 1956.0,
        width_mm: 992.0,
        thickness_mm: 40.0,
        power_wc: 380.0,
        voc_v: 46.0,
        vmp_v: 38.0,
        isc_a: 10.2,
        imp_a: 10.0,
        weight_kg: 22.5,
    },
];

/// The model of the catalogue called `id`.
pub fn pv_model(id: &str) -> Option<&'static PvModel> {
    PV_MODULES.iter().find(|m| m.id == id)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PvFrame {
    #[default]
    Black,
    Aluminium,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PvCells {
    #[default]
    Black,
    Blue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PvGlass {
    /// A white sheet behind.
    #[default]
    Backsheet,
    /// Glass on both faces.
    GlassGlass,
}

/// How the field is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PvSupport {
    /// On rails above a pitched roof, parallel to it.
    #[default]
    OnRoof,
    /// Ballasted trays on a flat roof, in rows.
    Ballast,
    /// Part of the roof covering.
    Integrated,
    /// On a structure on the ground, in rows.
    Ground,
    /// Over a car park.
    Canopy,
    /// Against a wall.
    Facade,
}

impl PvSupport {
    pub const ALL: [PvSupport; 6] =
        [PvSupport::OnRoof, PvSupport::Ballast, PvSupport::Integrated, PvSupport::Ground, PvSupport::Canopy, PvSupport::Facade];

    pub fn name(self) -> &'static str {
        match self {
            PvSupport::OnRoof => "On a pitched roof",
            PvSupport::Ballast => "Ballasted on a flat roof",
            PvSupport::Integrated => "Integrated in the roof",
            PvSupport::Ground => "On the ground",
            PvSupport::Canopy => "Car park canopy",
            PvSupport::Facade => "On a facade",
        }
    }

    pub fn parse(text: &str) -> Option<PvSupport> {
        match text.trim().to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
            "onroof" | "surimposition" | "pitched" => Some(PvSupport::OnRoof),
            "ballast" | "ballasted" | "flat" => Some(PvSupport::Ballast),
            "integrated" | "integre" => Some(PvSupport::Integrated),
            "ground" | "sol" => Some(PvSupport::Ground),
            "canopy" | "carport" | "ombriere" => Some(PvSupport::Canopy),
            "facade" => Some(PvSupport::Facade),
            _ => None,
        }
    }

    /// Whether the rows are separate racks side by side (their distance is set by the shade) and not one slope going on.
    pub fn in_racks(self) -> bool {
        matches!(self, PvSupport::Ballast | PvSupport::Ground)
    }

    /// The height of the lower edge above the surface it stands on, mm.
    pub fn default_clearance_mm(self) -> f64 {
        match self {
            PvSupport::OnRoof => 100.0,
            PvSupport::Ballast => 200.0,
            PvSupport::Integrated | PvSupport::Facade => 0.0,
            PvSupport::Ground => 800.0,
            PvSupport::Canopy => 2500.0,
        }
    }

    /// The tilt from the horizontal a new field of this kind starts with, degrees (a pitched roof's own is read from the roof).
    pub fn default_tilt_deg(self) -> f64 {
        match self {
            PvSupport::OnRoof | PvSupport::Integrated => 30.0,
            PvSupport::Ballast => 10.0,
            PvSupport::Ground => 25.0,
            PvSupport::Canopy => 5.0,
            PvSupport::Facade => 90.0,
        }
    }
}

/// The most strings of one field and the most modules of one string.
pub const MAX_PV_STRINGS: usize = 500;
pub const MAX_PV_STRING_MODULES: usize = 200;
/// The most modules one micro-inverter takes.
pub const MAX_MICRO_MODULES: u32 = 4;

/// Modules wired in series, in the order they were given, to one input (MPPT) of an inverter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PvString {
    /// Its mark on the plan ("1.2": the second string of input 1).
    pub name: String,
    /// The modules, as (row, column).
    pub modules: Vec<(u32, u32)>,
    /// The tag of the inverter it goes to ("OND1"), empty for none yet.
    pub inverter: String,
    /// The input of that inverter, from 1.
    pub mppt: u32,
}

impl PvString {
    /// The name its cables carry as their circuit: the inverter's tag, then the string's mark ("OND1-1.2"), as a board's circuits are.
    pub fn circuit(&self) -> String {
        if self.inverter.trim().is_empty() { self.name.trim().to_string() } else { format!("{}-{}", self.inverter.trim(), self.name.trim()) }
    }
}

/// The colours the strings are drawn in, one after the other.
const STRING_LAYERS: [&str; 8] = [
    "A-PV-STRING|ByLayer|#e04040",
    "A-PV-STRING|ByLayer|#20a050",
    "A-PV-STRING|ByLayer|#e08020",
    "A-PV-STRING|ByLayer|#9040c0",
    "A-PV-STRING|ByLayer|#00a0b0",
    "A-PV-STRING|ByLayer|#c0a000",
    "A-PV-STRING|ByLayer|#d040a0",
    "A-PV-STRING|ByLayer|#6080ff",
];
pub const PV_STRING_LAYER: &str = "A-PV-STRING";

/// A field of modules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PvArrayParams {
    pub name: String,
    pub module: PvModule,
    pub frame: PvFrame,
    pub cells: PvCells,
    pub glass: PvGlass,
    pub support: PvSupport,
    /// Modules stand with their long side up and down (portrait) or across.
    pub portrait: bool,
    pub rows: u32,
    pub columns: u32,
    /// The gap between neighbouring modules, mm.
    pub gap_mm: f64,
    /// For rows in racks: the distance in plan between the high edge of a row and the low edge of the next, mm. `None`: the least that keeps a row out of the
    /// shade of the one before at noon on 21 December, at `latitude_deg`.
    pub row_gap_mm: Option<f64>,
    /// Rows in racks stand back to back in pairs (east-west): the high edges meet and the pairs are `row_gap_mm` apart.
    pub back_to_back: bool,
    /// The site's latitude, degrees north, for the shade.
    #[serde(default = "default_latitude")]
    pub latitude_deg: f64,
    /// The slope of the modules, degrees from the horizontal.
    pub tilt_deg: f64,
    /// The direction in plan the modules face (down the slope), degrees from the x axis.
    pub facing_deg: f64,
    /// The direction of north in plan, degrees from the x axis (90: up), for the label.
    #[serde(default = "default_north")]
    pub north_deg: f64,
    /// The height of the surface at the first module's lower edge, mm.
    pub elevation_mm: f64,
    /// The height of the lower edge above that surface, mm.
    pub clearance_mm: f64,
    /// The rails under each row.
    #[serde(default = "default_rails")]
    pub rails: u32,
    /// The ballast or the weight of the tray under each module, kg (a ballasted roof's load).
    pub ballast_kg: f64,
    /// The modules left out, as (row, column), counted from 0.
    pub removed: Vec<(u32, u32)>,
    /// The strings the modules are wired in.
    #[serde(default)]
    pub strings: Vec<PvString>,
    /// The modules on each micro-inverter under the field (1 to 4), 0 when the field is wired in strings to an inverter.
    pub micro_modules: u32,
    /// The power of one micro-inverter, W (0: not given).
    pub micro_power_w: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

impl Default for PvArrayParams {
    fn default() -> Self {
        let support = PvSupport::OnRoof;
        PvArrayParams {
            name: "PV1".into(),
            module: PvModule::default(),
            frame: PvFrame::default(),
            cells: PvCells::default(),
            glass: PvGlass::default(),
            support,
            portrait: true,
            rows: 2,
            columns: 4,
            gap_mm: default_gap(),
            row_gap_mm: None,
            back_to_back: false,
            latitude_deg: default_latitude(),
            tilt_deg: support.default_tilt_deg(),
            facing_deg: 270.0,
            north_deg: default_north(),
            elevation_mm: 0.0,
            clearance_mm: support.default_clearance_mm(),
            rails: default_rails(),
            ballast_kg: 0.0,
            removed: Vec::new(),
            strings: Vec::new(),
            micro_modules: 0,
            micro_power_w: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units: HvacUnits::default(),
        }
    }
}

/// One module as it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct PvPlaced {
    pub row: u32,
    pub column: u32,
    /// The corners in plan, in the block's coordinates: lower left, lower right, upper right, upper left (the lower edge is the one down the slope).
    pub corners: [Vec2; 4],
    /// The height of each corner, mm.
    pub heights_mm: [f64; 4],
    /// The string it belongs to (set by the strings; `None` until then).
    pub string: Option<u32>,
}

/// A rail.
#[derive(Clone, Debug, PartialEq)]
pub struct PvRail {
    pub a: Vec2,
    pub b: Vec2,
    pub height_mm: f64,
}

/// The totals of a field.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PvCount {
    pub modules: u32,
    pub kwc: f64,
    /// The area of the modules, m².
    pub module_m2: f64,
    /// The area in plan of the rectangle the field takes up, m².
    pub plan_m2: f64,
    pub weight_kg: f64,
    /// The weight on the roof over the area the field takes up, kg/m².
    pub kg_per_m2: f64,
}

/// The distance in plan between a row's upper edge and the next row's lower edge that keeps the second row out of the shade of the first at noon on 21
/// December: `depth_mm` along the slope, tilted by `tilt_deg`, at latitude `lat`.
pub fn row_shade_gap_mm(lat: f64, tilt_deg: f64, depth_mm: f64) -> f64 {
    // At noon on 21 December the sun is at its lowest of the year; further than 66 degrees it never rises: take one degree.
    let alt = sun(lat.abs().min(66.0), 12, 12.0).map_or(1.0_f64.to_radians(), |s| s.0).max(1.0_f64.to_radians());
    let tilt = tilt_deg.to_radians();
    depth_mm * tilt.sin() / alt.tan()
}

impl PvArrayParams {
    pub fn new(name: &str, units: HvacUnits) -> Self {
        PvArrayParams { name: name.into(), units, ..Default::default() }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("photovoltaic field", &self.name)?;
        check_label_height(self.label_height_mm)?;
        let m = &self.module;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(m.length_mm, 200.0, 4000.0) && ok(m.width_mm, 200.0, 3000.0) && ok(m.thickness_mm, 1.0, 200.0)) {
            return Err(invalid("A module's sides are 200 to 4000 mm."));
        }
        if !(ok(m.power_wc, 1.0, 2000.0) && ok(m.weight_kg, 0.1, 200.0)) {
            return Err(invalid("A module's power is 1 to 2000 Wc and its weight 0.1 to 200 kg."));
        }
        for v in [m.voc_v, m.vmp_v, m.isc_a, m.imp_a] {
            if !ok(v, 0.0, 5000.0) {
                return Err(invalid("A module's voltages and currents are positive numbers."));
            }
        }
        for v in [m.pmax_pct_k, m.voc_pct_k, m.isc_pct_k] {
            if !ok(v, -5.0, 5.0) {
                return Err(invalid("A module's temperature coefficients are within 5 % per kelvin."));
            }
        }
        if !(1..=MAX_PV_ROWS).contains(&self.rows) || !(1..=MAX_PV_COLUMNS).contains(&self.columns) {
            return Err(invalid(format!("A field has 1 to {MAX_PV_ROWS} rows and 1 to {MAX_PV_COLUMNS} columns.")));
        }
        if !ok(self.gap_mm, 0.0, 500.0) || self.row_gap_mm.is_some_and(|g| !ok(g, 0.0, 20_000.0)) {
            return Err(invalid("The gap between modules is 0 to 500 mm and the gap between rows 0 to 20000 mm."));
        }
        if !ok(self.tilt_deg, 0.0, 90.0) {
            return Err(invalid("The tilt is 0 to 90 degrees."));
        }
        if !ok(self.latitude_deg, -90.0, 90.0) || !ok(self.facing_deg, -3600.0, 3600.0) || !ok(self.north_deg, -3600.0, 3600.0) {
            return Err(invalid("The latitude and the directions are usable numbers."));
        }
        if !ok(self.elevation_mm, -100_000.0, 1_000_000.0) || !ok(self.clearance_mm, 0.0, 20_000.0) || !ok(self.ballast_kg, 0.0, 2000.0) {
            return Err(invalid("The heights are within 1000 m and the ballast within 2000 kg."));
        }
        if self.rails > 8 {
            return Err(invalid("A row has 0 to 8 rails."));
        }
        if self.removed.len() > MAX_PV_REMOVED {
            return Err(invalid(format!("At most {MAX_PV_REMOVED} modules can be taken out one by one.")));
        }
        if self.strings.len() > MAX_PV_STRINGS || self.strings.iter().any(|s| s.modules.len() > MAX_PV_STRING_MODULES || s.mppt > 64) {
            return Err(invalid(format!("A field has at most {MAX_PV_STRINGS} strings of {MAX_PV_STRING_MODULES} modules, on inputs 1 to 64.")));
        }
        if self.micro_modules > MAX_MICRO_MODULES || !ok(self.micro_power_w, 0.0, 10_000.0) {
            return Err(invalid(format!("A micro-inverter takes 0 to {MAX_MICRO_MODULES} modules and gives 0 to 10000 W.")));
        }
        for st in &self.strings {
            check_name("string", &st.name)?;
            if !st.inverter.is_empty() {
                check_name("inverter", &st.inverter)?;
            }
        }
        if !(self.units.mm_per_unit.is_finite() && self.units.mm_per_unit > 0.0) {
            return Err(invalid("The drawing's units are not usable."));
        }
        Ok(())
    }

    /// The side of a module across the rows, and the side along the slope, mm.
    pub fn module_sides_mm(&self) -> (f64, f64) {
        if self.portrait { (self.module.width_mm, self.module.length_mm) } else { (self.module.length_mm, self.module.width_mm) }
    }

    /// The unit vector the modules face, and the one along the rows (to the right when looking in the facing direction's opposite, up the slope).
    fn axes(&self) -> (Vec2, Vec2) {
        let a = self.facing_deg.to_radians();
        let f = Vec2::new(a.cos(), a.sin());
        (f, Vec2::new(-f.y, f.x))
    }

    /// The distance in plan from one row's lower edge to the next row's lower edge in racks, mm.
    fn rack_pitch_mm(&self) -> f64 {
        let (_, depth) = self.module_sides_mm();
        let plan = depth * self.tilt_deg.to_radians().cos();
        plan + self.row_gap_mm.unwrap_or_else(|| row_shade_gap_mm(self.latitude_deg, self.tilt_deg, depth))
    }

    /// The offset up the slope, in plan (mm), and the rise (mm) of the lower edge of row `r`, and whether the row faces the other way.
    fn row_place(&self, r: u32) -> (f64, f64, bool) {
        let (_, depth) = self.module_sides_mm();
        let (cos, sin) = (self.tilt_deg.to_radians().cos(), self.tilt_deg.to_radians().sin());
        if self.support.in_racks() {
            if self.back_to_back {
                // A pair: the first row faces the way of the field, its high edge on the ridge; the second faces the other way from the ridge.
                let (pair, second) = (r / 2, r % 2 == 1);
                let ridge = f64::from(pair) * (2.0 * depth * cos + self.row_gap_mm.unwrap_or(500.0)) + depth * cos;
                return if second { (ridge + depth * cos, 0.0, true) } else { (ridge - depth * cos, 0.0, false) };
            }
            (f64::from(r) * self.rack_pitch_mm(), 0.0, false)
        } else {
            // The rows go on along the same slope.
            let s = f64::from(r) * (depth + self.gap_mm);
            (s * cos, s * sin, false)
        }
    }

    /// Whether row `r` faces the other way than the field: the second of each pair of racks set back to back.
    pub(super) fn faces_back(&self, r: u32) -> bool {
        self.support.in_racks() && self.back_to_back && r % 2 == 1
    }

    /// Every module standing, in the block's coordinates (the first module's lower left corner at the origin), without the ones taken out.
    pub fn modules(&self) -> Vec<PvPlaced> {
        if self.validate().is_err() {
            return Vec::new();
        }
        let k = self.units.mm_per_unit;
        let (across, depth) = self.module_sides_mm();
        let (cos, sin) = (self.tilt_deg.to_radians().cos(), self.tilt_deg.to_radians().sin());
        let (f, u) = self.axes();
        let base = self.elevation_mm + self.clearance_mm;
        // A field may have thousands of modules: each is looked up once. The first string that names one has it.
        let gone: std::collections::HashSet<(u32, u32)> = self.removed.iter().copied().collect();
        let mut strung: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
        for (i, st) in self.strings.iter().enumerate() {
            for m in &st.modules {
                strung.entry(*m).or_insert(i as u32);
            }
        }
        let mut out = Vec::new();
        for r in 0..self.rows {
            let (up, rise, flipped) = self.row_place(r);
            // The lower edge of the row is `up` mm up the slope from the origin (against the facing direction); a flipped row faces the other way.
            let (start, towards_high) = (-f * (up / k), if flipped { f } else { -f });
            for c in 0..self.columns {
                if gone.contains(&(r, c)) {
                    continue;
                }
                let x0 = f64::from(c) * (across + self.gap_mm) / k;
                let (x1, plan_depth) = (x0 + across / k, depth * cos / k);
                let low_l = start + u * x0;
                let low_r = start + u * x1;
                let high_l = low_l + towards_high * plan_depth;
                let high_r = low_r + towards_high * plan_depth;
                let (lo, hi) = (base + rise, base + rise + depth * sin);
                let string = strung.get(&(r, c)).copied();
                out.push(PvPlaced { row: r, column: c, corners: [low_l, low_r, high_r, high_l], heights_mm: [lo, lo, hi, hi], string });
            }
        }
        out
    }

    /// The rails: a line along each row under the modules, at equal distances along the slope, from the first module of the row to its last.
    pub fn rail_lines(&self) -> Vec<PvRail> {
        let n = f64::from(self.rails);
        let mut rows: std::collections::BTreeMap<u32, (PvPlaced, PvPlaced)> = std::collections::BTreeMap::new();
        for m in self.modules() {
            let e = rows.entry(m.row).or_insert_with(|| (m.clone(), m.clone()));
            if m.column < e.0.column {
                e.0 = m.clone();
            }
            if m.column > e.1.column {
                e.1 = m;
            }
        }
        let mut out = Vec::new();
        for (first, last) in rows.values() {
            for i in 0..self.rails {
                let t = (f64::from(i) + 0.5) / n;
                let along = |m: &PvPlaced, from: usize, to: usize| m.corners[from] + (m.corners[to] - m.corners[from]) * t;
                let (a, b) = (along(first, 0, 3), along(last, 1, 2));
                let h = first.heights_mm[0] + (first.heights_mm[3] - first.heights_mm[0]) * t;
                out.push(PvRail { a, b, height_mm: h });
            }
        }
        out
    }

    /// The micro-inverters under the field: one for every `micro_modules` modules standing.
    pub fn micro_count(&self) -> usize {
        if self.micro_modules == 0 { 0 } else { self.modules().len().div_ceil(self.micro_modules as usize) }
    }

    pub fn count(&self) -> PvCount {
        let k = self.units.mm_per_unit;
        let placed = self.modules();
        let n = placed.len() as u32;
        let (across, depth) = self.module_sides_mm();
        let module_m2 = f64::from(n) * across * depth / 1.0e6;
        let weight = f64::from(n) * (self.module.weight_kg + self.ballast_kg);
        // The rectangle in plan that holds every corner.
        let pts: Vec<Vec2> = placed.iter().flat_map(|m| m.corners).collect();
        let plan_m2 = if pts.is_empty() {
            0.0
        } else {
            // The frame of the rows is turned: measure in the field's own axes.
            let (f, u) = self.axes();
            let (mut umin, mut umax, mut fmin, mut fmax) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
            for p in &pts {
                let (pu, pf) = (p.dot(u), p.dot(f));
                (umin, umax, fmin, fmax) = (umin.min(pu), umax.max(pu), fmin.min(pf), fmax.max(pf));
            }
            (umax - umin) * (fmax - fmin) * k * k / 1.0e6
        };
        PvCount {
            modules: n,
            kwc: f64::from(n) * self.module.power_wc / 1000.0,
            module_m2,
            plan_m2,
            weight_kg: weight,
            kg_per_m2: if plan_m2 > 0.0 { weight / plan_m2 } else { 0.0 },
        }
    }

    /// The direction the modules face as a compass bearing, degrees clockwise from north (180: south).
    pub fn azimuth_deg(&self) -> f64 {
        (self.north_deg - self.facing_deg).rem_euclid(360.0)
    }

    pub fn label_text(&self) -> String {
        let c = self.count();
        format!(
            "{} {} x {:.0} Wc = {:.2} kWc, {:.0}\u{b0} / {:.0}\u{b0}",
            self.name,
            c.modules,
            self.module.power_wc,
            c.kwc,
            self.tilt_deg,
            self.azimuth_deg()
        )
    }

    /// The outline of each module, a line across its middle for the cells, an arrow down the slope and the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let placed = self.modules();
        let mut pieces = Vec::new();
        for m in &placed {
            let pts: Vec<(f64, f64)> = m.corners.iter().map(|p| (p.x, p.y)).collect();
            pieces.push(HvacPiece { layer: PV_LAYER, kind: poly(&pts, true) });
            let (a, b) = ((m.corners[0] + m.corners[3]) * 0.5, (m.corners[1] + m.corners[2]) * 0.5);
            pieces.push(HvacPiece { layer: PV_LAYER, kind: line((a.x, a.y), (b.x, b.y)) });
        }
        let pts: Vec<Vec2> = placed.iter().flat_map(|m| m.corners).collect();
        if pts.is_empty() {
            return Ok(pieces);
        }
        let centre = pts.iter().fold(Vec2::ZERO, |s, p| s + *p) * (1.0 / pts.len() as f64);
        let (f, _) = self.axes();
        let size = self.units.to_units(self.module_sides_mm().0.min(self.module_sides_mm().1)) * 0.8;
        let tip = centre + f * size;
        let side = Vec2::new(-f.y, f.x);
        for (a, b) in [(centre, tip), (tip, tip - f * (size * 0.3) + side * (size * 0.18)), (tip, tip - f * (size * 0.3) - side * (size * 0.18))] {
            pieces.push(HvacPiece { layer: PV_LAYER, kind: line((a.x, a.y), (b.x, b.y)) });
        }
        self.string_pieces(&placed, &mut pieces);
        if self.show_label {
            let h = self.units.to_units(self.label_height_mm);
            let low = pts.iter().fold(pts[0], |l, p| if p.y < l.y { *p } else { l });
            pieces.push(HvacPiece { layer: PV_LAYER, kind: label(Vec2::new(centre.x, low.y - 1.5 * h), h, self.label_text()) });
        }
        Ok(pieces)
    }

    /// Each string in its colour: a line from module to module through their centres, in the string's order, and its mark on its first module.
    fn string_pieces(&self, placed: &[PvPlaced], pieces: &mut Vec<HvacPiece>) {
        let centre = |m: &PvPlaced| m.corners.iter().fold(Vec2::ZERO, |s, p| s + *p) * 0.25;
        let at: std::collections::HashMap<(u32, u32), Vec2> = placed.iter().map(|m| ((m.row, m.column), centre(m))).collect();
        let h = self.units.to_units(self.label_height_mm);
        for (i, st) in self.strings.iter().enumerate() {
            let layer = STRING_LAYERS[i % STRING_LAYERS.len()];
            let pts: Vec<(f64, f64)> = st.modules.iter().filter_map(|m| at.get(m)).map(|p| (p.x, p.y)).collect();
            if pts.len() > 1 {
                pieces.push(HvacPiece { layer, kind: poly(&pts, false) });
            }
            if let Some(&(x, y)) = pts.first() {
                pieces.push(HvacPiece { layer, kind: label(Vec2::new(x, y + 0.6 * h), h, st.name.clone()) });
            }
        }
    }

    /// The modules of the field that are in no string, in the order a string is wired along the rows: the first row left to right, the next right to
    /// left, and so on.
    pub fn unstrung_modules(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = self.modules().into_iter().filter(|m| m.string.is_none()).map(|m| (m.row, m.column)).collect();
        out.sort_by_key(|&(r, c)| (r, if r % 2 == 0 { c } else { u32::MAX - c }));
        out
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(PV_APP, PV_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<PvArrayParams> {
        let p: PvArrayParams = xdata::from_xdata(PV_APP, PV_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The photovoltaic field an object is, when it is a block reference carrying usable data.
pub fn pv_array_of(e: &crate::Entity) -> Option<PvArrayParams> {
    match &e.kind {
        EntityKind::Insert(_) => PvArrayParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

pub(super) fn pv_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        PV_LAYER => Some(Color::True(Rgb(0x30, 0x60, 0xa8))),
        PV_STRING_LAYER => Some(Color::True(Rgb(0xe0, 0x40, 0x40))),
        _ => None,
    }
}

/// Which plane of the roof is under point `p` (the roof's block coordinates), and its terms: the lowest of them, as the roof's surface is.
fn lowest_plane(roof: &super::RoofParams, p: Vec2) -> Option<(usize, (Vec2, f64))> {
    roof.height_terms().into_iter().enumerate().min_by(|a, b| (a.1.0.dot(p) + a.1.1).total_cmp(&(b.1.0.dot(p) + b.1.1)))
}

/// The slope of the roof plane under point `p` (the roof's block coordinates): the tilt and the direction the plane falls in (plan degrees from the x axis),
/// and the height of the plane there, mm. The plane is the lowest of the roof's, as the roof's surface is.
pub fn roof_plane_at(roof: &super::RoofParams, p: Vec2) -> Option<(f64, f64, f64)> {
    let k = roof.units.mm_per_unit;
    let (_, (g, c)) = lowest_plane(roof, p)?;
    let slope = g.len() / k;
    if slope <= 1e-9 {
        return Some((0.0, 0.0, g.dot(p) + c));
    }
    let down = -g / g.len();
    Some((slope.atan().to_degrees(), down.y.atan2(down.x).to_degrees().rem_euclid(360.0), g.dot(p) + c))
}

/// What a roof pan is under a point of the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoofPan {
    /// The number of its plane: two points are on the same pan when it is the same.
    pub plane: usize,
    /// Its slope, and the way it falls in the drawing, degrees from the x axis.
    pub tilt_deg: f64,
    pub facing_deg: f64,
    /// Its height there, mm.
    pub height_mm: f64,
}

/// The pan of roof `e` under `at` (drawing coordinates), or its plane number `plane` carried on to there. The roof may be turned, scaled or mirrored.
pub fn roof_pan_at(e: &crate::Entity, at: Vec2, plane: Option<usize>) -> Option<RoofPan> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let roof = super::roof_of(e)?;
    let local = |p: Vec2| super::slab::world_to_block(i, p);
    let p = local(at)?;
    let (n, (g, c)) = match plane {
        Some(n) => (n, *roof.height_terms().get(n)?),
        None => lowest_plane(&roof, p)?,
    };
    // How much it rises for one unit each way in the drawing.
    let rise = Vec2::new(g.dot(local(at + Vec2::new(1.0, 0.0))? - p), g.dot(local(at + Vec2::new(0.0, 1.0))? - p)) / roof.units.mm_per_unit;
    let flat = rise.len() <= 1e-9;
    let facing = if flat { 0.0 } else { (-rise).angle().to_degrees().rem_euclid(360.0) };
    Some(RoofPan { plane: n, tilt_deg: if flat { 0.0 } else { rise.len().atan().to_degrees() }, facing_deg: facing, height_mm: g.dot(p) + c })
}

/// The distance from `p` to segment `a`-`b`.
fn dist_seg(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let t = if ab.dot(ab) > 0.0 { ((p - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(a + ab * t)
}

fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Whether polygon `a` is closer than `margin` to polygon `b`, or touches or holds it.
fn closer_than(a: &[Vec2], b: &[Vec2], margin: f64) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if point_in_polygon(b, a[0]) || point_in_polygon(a, b[0]) {
        return true;
    }
    for i in 0..a.len() {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            let (r, s) = (b[j], b[(j + 1) % b.len()]);
            if crossing(p, q, r, s) || dist_seg(p, r, s) < margin || dist_seg(r, p, q) < margin {
                return true;
            }
        }
    }
    false
}

impl PvArrayParams {
    /// The origin and the parameters of a field of this kind that fills `outline` (drawing coordinates) as well as it can: every module that fits inside
    /// the outline at `setback_mm` from its edges and keeps `margin_mm` from each of the `obstacles`. `self` gives the module, the support, the tilt and the
    /// direction; its rows, columns and removed modules are worked out. `None` when no module fits.
    pub fn fill(&self, outline: &[Vec2], obstacles: &[Vec<Vec2>], setback_mm: f64, margin_mm: f64) -> Option<(Vec2, PvArrayParams)> {
        if outline.len() < 3 || self.validate().is_err() || !(setback_mm.is_finite() && margin_mm.is_finite()) {
            return None;
        }
        let k = self.units.mm_per_unit;
        let (setback, margin) = (setback_mm.max(0.0) / k, margin_mm.max(0.0) / k);
        let (f, u) = self.axes();
        // The outline in the field's axes: u across, up the slope along -f.
        let (mut umin, mut fmax) = (f64::MAX, f64::MIN);
        let (mut umax, mut fmin) = (f64::MIN, f64::MAX);
        for p in outline {
            let (pu, pf) = (p.dot(u), p.dot(f));
            (umin, umax, fmin, fmax) = (umin.min(pu), umax.max(pu), fmin.min(pf), fmax.max(pf));
        }
        // No module is nearer than the setback to the sides of the box.
        (umin, umax, fmin, fmax) = (umin + setback, umax - setback, fmin + setback, fmax - setback);
        // A try with one module's origin at the corner of the box: the lower edge of the first row is the largest f coordinate (facing side).
        let origin = u * umin + f * fmax;
        let (across, depth) = self.module_sides_mm();
        let plan_depth = depth * self.tilt_deg.to_radians().cos();
        let columns = (((umax - umin) * k + self.gap_mm) / (across + self.gap_mm) + 1e-6).floor().clamp(0.0, f64::from(MAX_PV_COLUMNS)) as u32;
        // The rows whose upper edge is in the box; on a wall they are all in the same place in plan, and their number stays.
        let rows = if self.row_place(1).0 < 1.0 {
            self.rows
        } else {
            let upper = |r: u32| self.row_place(r).0 + if self.faces_back(r) { 0.0 } else { plan_depth };
            (0..MAX_PV_ROWS).take_while(|r| upper(*r) <= (fmax - fmin) * k + 1e-3).count() as u32
        };
        if rows == 0 || columns == 0 {
            return None;
        }
        let mut trial = PvArrayParams { rows, columns, removed: Vec::new(), ..self.clone() };
        let mut removed = Vec::new();
        for m in trial.modules() {
            let corners: Vec<Vec2> = m.corners.iter().map(|p| *p + origin).collect();
            if !inside_by(&corners, outline, setback, 0.1 / k) || obstacles.iter().any(|o| closer_than(&corners, o, margin)) {
                removed.push((m.row, m.column));
            }
        }
        let all = trial.rows * trial.columns;
        if removed.len() as u32 >= all || removed.len() > MAX_PV_REMOVED {
            return None;
        }
        trial.removed = removed;
        Some((origin, trial))
    }
}

/// Whether polygon `a` is all in `outline`, no nearer than `margin` to its edges; `slack` is how far over that it may be.
fn inside_by(a: &[Vec2], outline: &[Vec2], margin: f64, slack: f64) -> bool {
    let middle = a.iter().fold(Vec2::ZERO, |s, p| s + *p) / a.len().max(1) as f64;
    // Drawn in by the slack, so that a module may touch the edge.
    let a: Vec<Vec2> = a.iter().map(|p| *p + (middle - *p).normalized() * slack).collect();
    let pairs = |v: &[Vec2]| -> Vec<(Vec2, Vec2)> { v.iter().copied().zip(v.iter().copied().cycle().skip(1)).collect() };
    let edges = pairs(outline);
    a.iter().all(|p| point_in_polygon(outline, *p))
        && pairs(&a)
            .into_iter()
            .all(|(p, q)| edges.iter().all(|(r, s)| !crossing(p, q, *r, *s) && dist_seg(p, *r, *s).min(dist_seg(*r, p, q)) >= margin - slack))
}

impl crate::Drawing {
    /// Adds a field at `at` (drawing coordinates): the first module's lower left corner.
    pub fn add_pv_array(&mut self, space: &crate::Space, mut common: crate::Common, at: Vec2, p: PvArrayParams) -> Result<crate::Handle> {
        let pieces = p.generate()?;
        common.xdata = xdata::replace(PV_APP, &common.xdata, p.to_xdata()?);
        common.layer = PV_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(PV_LAYER);
        let insert = crate::Insert { block, insert: v3(at), ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives field `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_pv_array(&mut self, h: crate::Handle, p: &PvArrayParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(PV_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(PV_LAYER);
        Ok(())
    }
}

#[cfg(test)]
#[path = "pv_tests.rs"]
mod tests;
