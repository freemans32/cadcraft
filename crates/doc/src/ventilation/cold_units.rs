//! The condensing units and the unit coolers of cold rooms: what each gives by its temperatures, its size, and its symbol.
//!
//! The powers and the sizes are those two makers publish for a range of each (condensing units for R449A above 0 °C and R452A below, at 50 Hz; ceiling
//! unit coolers with fins 4.5 mm apart, or 7 mm for a room that frosts them); the names say what a unit gives and no more, and the drawing is ours.

use cadcraft_geom::Vec2;

use super::equipment::{EQUIPMENT_PIECE, EquipmentKind, EquipmentModel, model};
use super::{HvacPiece, v3};
use crate::{Circle, EntityKind, Line};

/// The outdoor temperatures the powers of a condensing unit are given at, °C.
const AMBIENTS: [f64; 4] = [27.0, 32.0, 38.0, 43.0];
/// The first evaporating temperature of its table, °C, below 0 °C and above; then every 5 K.
const FIRST_EVAPORATING: [f64; 2] = [-40.0, -20.0];
/// The column its name gives the power of: -30 °C in a freezer, -10 °C above 0 °C, at 32 °C outdoors.
const NAMED: usize = 2;

/// A casing: its length, width and height, mm.
type Casing = (f64, f64, f64);
const SMALL: Casing = (910.0, 364.0, 530.0);
const MEDIUM: Casing = (1079.0, 464.0, 690.0);
const LARGE: Casing = (1105.0, 464.0, 825.0);

/// A condensing unit: compressor, condenser and fan in one casing, outdoors.
pub struct CondensingUnit {
    /// Whether it is made for freezers (evaporating at -40 to -15 °C) or for rooms above 0 °C (-20 to 5 °C).
    pub freezer: bool,
    casing: Casing,
    /// kW, by outdoor temperature then evaporating temperature; 0 where it must not run.
    kw: [[f64; 7]; 4],
}

const fn unit(freezer: bool, casing: Casing, kw: [[f64; 7]; 4]) -> CondensingUnit {
    CondensingUnit { freezer, casing, kw }
}

/// The library's, the smallest first in each family.
pub const CONDENSING_UNITS: [CondensingUnit; 26] = [
    unit(
        true,
        SMALL,
        [
            [0.34, 0.44, 0.56, 0.68, 0.81, 0.94, 1.08],
            [0.3, 0.4, 0.5, 0.61, 0.73, 0.85, 0.98],
            [0.0, 0.34, 0.43, 0.53, 0.63, 0.74, 0.86],
            [0.0, 0.29, 0.37, 0.46, 0.55, 0.66, 0.76],
        ],
    ),
    unit(
        true,
        SMALL,
        [
            [0.35, 0.48, 0.63, 0.79, 0.96, 1.15, 1.34],
            [0.31, 0.43, 0.56, 0.71, 0.87, 1.04, 1.22],
            [0.0, 0.37, 0.48, 0.61, 0.75, 0.91, 1.07],
            [0.0, 0.31, 0.42, 0.53, 0.66, 0.8, 0.95],
        ],
    ),
    unit(
        true,
        MEDIUM,
        [
            [0.49, 0.7, 0.95, 1.23, 1.55, 1.9, 2.28],
            [0.44, 0.63, 0.86, 1.13, 1.42, 1.75, 2.11],
            [0.0, 0.56, 0.76, 1.0, 1.27, 1.58, 1.92],
            [0.0, 0.49, 0.68, 0.9, 1.15, 1.44, 1.76],
        ],
    ),
    unit(
        true,
        MEDIUM,
        [
            [0.67, 0.95, 1.27, 1.63, 2.04, 2.48, 2.95],
            [0.6, 0.86, 1.16, 1.49, 1.87, 2.28, 2.74],
            [0.0, 0.75, 1.02, 1.33, 1.67, 2.05, 2.48],
            [0.0, 0.67, 0.91, 1.19, 1.5, 1.86, 2.26],
        ],
    ),
    unit(
        true,
        MEDIUM,
        [
            [0.8, 1.13, 1.52, 1.94, 2.42, 2.94, 0.0],
            [0.69, 0.99, 1.35, 1.74, 2.17, 2.63, 0.0],
            [0.54, 0.82, 1.14, 1.49, 1.86, 2.27, 0.0],
            [0.41, 0.68, 0.97, 1.28, 1.62, 1.97, 0.0],
        ],
    ),
    unit(
        true,
        MEDIUM,
        [
            [1.29, 1.73, 2.23, 2.77, 3.33, 3.91, 0.0],
            [1.12, 1.52, 1.97, 2.46, 2.96, 3.49, 0.0],
            [0.92, 1.27, 1.66, 2.08, 2.54, 3.0, 0.0],
            [0.75, 1.07, 1.42, 1.79, 2.19, 2.57, 0.0],
        ],
    ),
    unit(
        true,
        LARGE,
        [
            [2.05, 2.64, 3.36, 4.21, 5.2, 6.34, 0.0],
            [1.9, 2.44, 3.1, 3.88, 4.8, 5.86, 0.0],
            [1.73, 2.2, 2.79, 3.49, 4.31, 5.27, 0.0],
            [1.59, 2.01, 2.53, 3.15, 3.9, 4.77, 0.0],
        ],
    ),
    unit(
        true,
        LARGE,
        [
            [2.55, 3.23, 4.03, 4.96, 6.03, 7.25, 0.0],
            [2.35, 2.97, 3.71, 4.57, 5.56, 6.69, 0.0],
            [2.1, 2.66, 3.32, 4.09, 4.98, 6.0, 0.0],
            [1.88, 2.38, 2.98, 3.67, 4.48, 5.41, 0.0],
        ],
    ),
    unit(
        true,
        LARGE,
        [
            [2.98, 3.76, 4.68, 5.74, 6.95, 8.31, 0.0],
            [2.74, 3.46, 4.3, 5.28, 6.4, 7.66, 0.0],
            [2.43, 3.08, 3.84, 4.71, 5.71, 6.85, 0.0],
            [2.18, 2.76, 3.43, 4.22, 5.12, 6.15, 0.0],
        ],
    ),
    unit(
        false,
        SMALL,
        [
            [0.6, 0.77, 0.96, 1.17, 1.38, 1.62, 1.86],
            [0.53, 0.69, 0.86, 1.05, 1.25, 1.46, 1.69],
            [0.45, 0.58, 0.74, 0.9, 1.09, 1.28, 1.49],
            [0.0, 0.5, 0.63, 0.78, 0.95, 1.13, 1.33],
        ],
    ),
    unit(
        false,
        SMALL,
        [
            [0.69, 0.87, 1.08, 1.29, 1.52, 1.75, 2.0],
            [0.61, 0.78, 0.97, 1.16, 1.37, 1.59, 1.82],
            [0.53, 0.67, 0.83, 1.01, 1.19, 1.39, 1.6],
            [0.0, 0.58, 0.72, 0.88, 1.05, 1.23, 1.42],
        ],
    ),
    unit(
        false,
        SMALL,
        [
            [0.88, 1.12, 1.37, 1.64, 1.92, 2.21, 2.5],
            [0.78, 1.0, 1.23, 1.47, 1.73, 1.99, 2.27],
            [0.67, 0.85, 1.05, 1.27, 1.5, 1.74, 1.99],
            [0.0, 0.73, 0.91, 1.1, 1.31, 1.53, 1.76],
        ],
    ),
    unit(
        false,
        SMALL,
        [
            [0.96, 1.19, 1.43, 1.7, 1.98, 2.28, 2.59],
            [0.87, 1.08, 1.3, 1.55, 1.81, 2.1, 2.39],
            [0.76, 0.95, 1.15, 1.37, 1.62, 1.88, 2.16],
            [0.0, 0.84, 1.02, 1.23, 1.45, 1.7, 1.96],
        ],
    ),
    unit(
        false,
        SMALL,
        [
            [1.02, 1.25, 1.49, 1.75, 2.03, 2.32, 2.63],
            [0.93, 1.14, 1.36, 1.61, 1.87, 2.14, 2.44],
            [0.82, 1.01, 1.21, 1.43, 1.67, 1.93, 2.2],
            [0.0, 0.9, 1.08, 1.28, 1.51, 1.75, 2.01],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [1.25, 1.54, 1.86, 2.22, 2.59, 3.0, 3.42],
            [1.14, 1.41, 1.71, 2.04, 2.39, 2.77, 3.18],
            [1.02, 1.26, 1.53, 1.83, 2.15, 2.51, 2.89],
            [0.0, 1.13, 1.37, 1.65, 1.95, 2.29, 2.65],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [1.46, 1.81, 2.21, 2.66, 3.15, 3.7, 4.28],
            [1.31, 1.64, 2.01, 2.42, 2.87, 3.37, 3.9],
            [1.14, 1.43, 1.76, 2.13, 2.53, 2.98, 3.45],
            [0.0, 1.26, 1.56, 1.89, 2.25, 2.65, 3.08],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [1.75, 2.21, 2.71, 3.23, 3.77, 4.33, 4.91],
            [1.53, 1.95, 2.4, 2.88, 3.38, 3.9, 4.45],
            [1.28, 1.64, 2.04, 2.46, 2.91, 3.39, 3.89],
            [0.0, 1.39, 1.74, 2.12, 2.53, 2.96, 3.42],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [1.67, 2.25, 2.91, 3.67, 4.5, 5.43, 6.43],
            [1.47, 2.02, 2.64, 3.34, 4.13, 5.0, 5.95],
            [1.23, 1.73, 2.3, 2.95, 3.68, 4.49, 5.37],
            [0.0, 1.48, 2.01, 2.61, 3.29, 4.05, 4.88],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [2.59, 3.2, 3.89, 4.67, 5.55, 6.52, 0.0],
            [2.39, 2.96, 3.61, 4.35, 5.18, 6.1, 0.0],
            [2.14, 2.66, 3.26, 3.95, 4.72, 5.58, 0.0],
            [0.0, 2.41, 2.96, 3.6, 4.32, 5.12, 0.0],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [3.17, 3.92, 4.77, 5.72, 6.78, 7.95, 0.0],
            [2.94, 3.65, 4.45, 5.35, 6.35, 7.46, 0.0],
            [2.67, 3.31, 4.05, 4.88, 5.81, 6.84, 0.0],
            [0.0, 3.03, 3.71, 4.48, 5.35, 6.31, 0.0],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [3.45, 4.23, 5.13, 6.13, 7.24, 8.46, 0.0],
            [3.17, 3.91, 4.74, 5.68, 6.73, 7.88, 0.0],
            [2.83, 3.5, 4.27, 5.13, 6.09, 7.15, 0.0],
            [0.0, 3.16, 3.86, 4.65, 5.54, 6.52, 0.0],
        ],
    ),
    unit(
        false,
        MEDIUM,
        [
            [4.15, 5.1, 6.16, 7.33, 8.62, 10.0, 0.0],
            [3.78, 4.67, 5.66, 6.76, 7.96, 9.26, 0.0],
            [3.32, 4.13, 5.04, 6.04, 7.14, 8.33, 0.0],
            [0.0, 3.67, 4.5, 5.42, 6.43, 7.53, 0.0],
        ],
    ),
    unit(
        false,
        LARGE,
        [
            [5.25, 6.46, 7.83, 9.39, 11.12, 13.05, 0.0],
            [4.84, 5.98, 7.27, 8.73, 10.37, 12.2, 0.0],
            [4.34, 5.38, 6.57, 7.92, 9.44, 11.14, 0.0],
            [0.0, 4.88, 5.97, 7.22, 8.63, 10.23, 0.0],
        ],
    ),
    unit(
        false,
        LARGE,
        [
            [6.04, 7.4, 8.94, 10.65, 12.54, 14.61, 0.0],
            [5.61, 6.88, 8.32, 9.92, 11.69, 13.64, 0.0],
            [5.07, 6.23, 7.55, 9.01, 10.64, 12.43, 0.0],
            [0.0, 5.68, 6.88, 8.23, 9.73, 11.4, 0.0],
        ],
    ),
    unit(
        false,
        LARGE,
        [
            [7.46, 9.18, 11.11, 13.26, 15.62, 18.19, 0.0],
            [6.87, 8.47, 10.27, 12.28, 14.48, 16.9, 0.0],
            [6.13, 7.59, 9.23, 11.05, 13.07, 15.28, 0.0],
            [0.0, 6.83, 8.33, 9.99, 11.85, 13.89, 0.0],
        ],
    ),
    unit(
        false,
        LARGE,
        [
            [7.98, 9.77, 11.79, 14.03, 16.51, 19.23, 0.0],
            [7.32, 8.99, 10.88, 12.98, 15.3, 17.86, 0.0],
            [6.52, 8.03, 9.75, 11.66, 13.79, 16.14, 0.0],
            [0.0, 7.21, 8.77, 10.53, 12.49, 14.65, 0.0],
        ],
    ),
];

impl CondensingUnit {
    pub fn refrigerant(&self) -> &'static str {
        if self.freezer { "R452A" } else { "R449A" }
    }

    /// The power it is named after, kW.
    pub fn named_kw(&self) -> f64 {
        self.kw[1][NAMED]
    }

    pub fn name(&self) -> String {
        format!("{} {} kW", if self.freezer { "Freezer condensing unit" } else { "Cold room condensing unit" }, self.named_kw())
    }

    /// What it gives evaporating at `evaporating_c` with air at `ambient_c`, kW; `None` out of what it may run at. Cooler air than the table's is
    /// taken as its coolest.
    pub fn capacity_kw(&self, evaporating_c: f64, ambient_c: f64) -> Option<f64> {
        let (row, down) = place(ambient_c.max(AMBIENTS[0]), &AMBIENTS)?;
        let first = FIRST_EVAPORATING[usize::from(!self.freezer)];
        let (column, along) = place(evaporating_c, &std::array::from_fn::<f64, 7, _>(|k| first + 5.0 * k as f64))?;
        let mut kw = 0.0;
        for (r, wr) in [(row, 1.0 - down), (row + 1, down)] {
            for (c, wc) in [(column, 1.0 - along), (column + 1, along)] {
                if wr * wc > 1e-9 {
                    kw += wr * wc * self.kw.get(r)?.get(c).copied().filter(|x| *x > 0.0)?;
                }
            }
        }
        Some(kw)
    }
}

/// Where `x` falls in a rising `list`: the place before it, and how far to the next, 0 to 1.
fn place(x: f64, list: &[f64]) -> Option<(usize, f64)> {
    list.windows(2).enumerate().find_map(|(i, w)| match w {
        [a, b] if x >= *a - 1e-9 && x <= *b + 1e-9 => Some((i, ((x - a) / (b - a)).clamp(0.0, 1.0))),
        _ => None,
    })
}

/// A unit cooler: the coil and the fans hung under the ceiling of the room.
pub struct UnitCooler {
    /// Whether its fins are far apart (7 mm), for a room that frosts them.
    pub wide_fins: bool,
    /// kW in a room at 0 °C, 8 K warmer than the refrigerant: the power it is named after.
    named_kw: f64,
    /// kW in a room at 2.5 °C, 10 K warmer than the refrigerant.
    rated_kw: f64,
    air_m3h: f64,
    length_mm: f64,
    fans: u32,
}

const fn cooler(wide_fins: bool, (named_kw, rated_kw): (f64, f64), air_m3h: f64, (length_mm, fans): (f64, u32)) -> UnitCooler {
    UnitCooler { wide_fins, named_kw, rated_kw, air_m3h, length_mm, fans }
}

/// The library's: fins 4.5 mm then 7 mm apart, the smallest first.
pub const UNIT_COOLERS: [UnitCooler; 26] = [
    cooler(false, (1.35, 1.85), 900.0, (678.0, 1)),
    cooler(false, (1.75, 2.35), 900.0, (678.0, 1)),
    cooler(false, (2.45, 3.3), 1450.0, (760.0, 1)),
    cooler(false, (2.85, 3.85), 1800.0, (1048.0, 2)),
    cooler(false, (2.99, 4.05), 1300.0, (760.0, 1)),
    cooler(false, (3.5, 4.75), 1800.0, (1048.0, 2)),
    cooler(false, (4.95, 6.7), 2900.0, (1210.0, 2)),
    cooler(false, (5.3, 7.2), 2700.0, (1418.0, 3)),
    cooler(false, (5.9, 8.05), 2600.0, (1210.0, 2)),
    cooler(false, (6.9, 9.4), 3600.0, (1788.0, 4)),
    cooler(false, (7.3, 9.9), 4350.0, (1660.0, 3)),
    cooler(false, (9.1, 12.35), 3900.0, (1660.0, 3)),
    cooler(false, (12.0, 16.3), 5200.0, (2110.0, 4)),
    cooler(true, (1.05, 1.45), 1000.0, (678.0, 1)),
    cooler(true, (1.35, 1.85), 1000.0, (678.0, 1)),
    cooler(true, (1.9, 2.55), 1550.0, (760.0, 1)),
    cooler(true, (2.2, 3.0), 2000.0, (1048.0, 2)),
    cooler(true, (2.45, 3.35), 1450.0, (760.0, 1)),
    cooler(true, (2.7, 3.7), 2000.0, (1048.0, 2)),
    cooler(true, (3.8, 5.15), 3100.0, (1210.0, 2)),
    cooler(true, (4.2, 5.7), 3000.0, (1418.0, 3)),
    cooler(true, (4.95, 6.7), 2900.0, (1210.0, 2)),
    cooler(true, (5.6, 7.6), 4000.0, (1788.0, 4)),
    cooler(true, (5.65, 7.7), 4650.0, (1660.0, 3)),
    cooler(true, (7.45, 10.1), 4350.0, (1660.0, 3)),
    cooler(true, (9.95, 13.5), 5800.0, (2110.0, 4)),
];

/// The part of its rated power a cooler gives for each kelvin between the room and the refrigerant, by the room's temperature (the maker's chart for
/// R404A): the colder, the less, as the coil frosts and the refrigerant carries less.
const PER_KELVIN: [(f64, f64); 5] = [(-30.0, 0.070), (0.0, 0.092), (2.5, 0.100), (5.0, 0.108), (15.0, 0.108)];

impl UnitCooler {
    pub fn name(&self) -> String {
        format!("{} {} kW", if self.wide_fins { "Freezer unit cooler" } else { "Cold room unit cooler" }, self.named_kw)
    }

    /// What it gives in a room at `room_c`, `difference_k` warmer than the refrigerant, kW; `None` for a room colder than the chart's.
    pub fn capacity_kw(&self, room_c: f64, difference_k: f64) -> Option<f64> {
        let (at, t) = place(room_c.min(15.0), &PER_KELVIN.map(|(c, _)| c))?;
        let part = PER_KELVIN.get(at)?.1 * (1.0 - t) + PER_KELVIN.get(at + 1)?.1 * t;
        Some(self.rated_kw * part * difference_k)
    }

    /// The larger fans are in the deeper casings.
    fn width_mm(&self) -> f64 {
        if [760.0, 1210.0, 1660.0, 2110.0].contains(&self.length_mm) { 479.0 } else { 363.0 }
    }
}

/// The models of the library.
pub(super) fn models() -> Vec<EquipmentModel> {
    let outdoor = CONDENSING_UNITS.iter().map(|u| model(u.name(), EquipmentKind::CondensingUnit, u.named_kw(), None, u.casing, 1));
    let indoor = UNIT_COOLERS.iter().map(|c| EquipmentModel {
        air_m3h: Some(c.air_m3h),
        ..model(c.name(), EquipmentKind::UnitCooler, c.named_kw, None, (c.length_mm, c.width_mm(), 415.0), c.fans)
    });
    outdoor.chain(indoor).collect()
}

/// What is drawn inside the outline, `hl` by `hw` half sizes, seen from above: the coil along the back (+y), and by the front the fans blowing out.
pub(super) fn symbol(kind: EquipmentKind, hl: f64, hw: f64, fans: u32) -> Vec<HvacPiece> {
    let piece = |kind| HvacPiece { layer: EQUIPMENT_PIECE, kind };
    let line = |a: (f64, f64), b: (f64, f64)| piece(EntityKind::Line(Line { a: v3(Vec2::new(a.0, a.1)), b: v3(Vec2::new(b.0, b.1)) }));
    let circle = |x: f64, y: f64, radius: f64| piece(EntityKind::Circle(Circle { center: v3(Vec2::new(x, y)), radius }));
    let outdoor = kind == EquipmentKind::CondensingUnit;
    // The fans take the length, but for the compressor's end of a condensing unit.
    let (left, right) = if outdoor { (-0.95 * hl, 0.35 * hl) } else { (-0.85 * hl, 0.85 * hl) };
    let (back, coil) = (0.85 * hw, if outdoor { 0.5 * hw } else { 0.0 });
    // The coil: its two faces, and its fins.
    let mut v = vec![line((left, back), (right, back)), line((left, coil), (right, coil))];
    let fins = ((right - left) / (0.25 * hw)).round().clamp(4.0, 60.0) as usize;
    v.extend((0..=fins).map(|k| left + (right - left) * k as f64 / fins as f64).map(|x| line((x, coil), (x, back))));
    let n = fans.clamp(1, 16);
    let half = (right - left) / f64::from(n) / 2.0;
    for k in 0..n {
        let x = left + half * f64::from(2 * k + 1);
        // The fan seen edge on, its motor behind it, and the air it blows out.
        let (r, y) = (0.8 * half, -0.8 * hw);
        v.extend([line((x - r, y), (x + r, y)), line((x - r, y), (x, y + 0.12 * hw)), line((x, y + 0.12 * hw), (x + r, y))]);
        v.push(circle(x, y + 0.3 * hw, 0.16 * hw.min(half)));
        let (tip, wing) = (-1.6 * hw, 0.2 * hw);
        v.extend([line((x, -hw), (x, tip)), line((x, tip), (x - 0.6 * wing, tip + wing)), line((x, tip), (x + 0.6 * wing, tip + wing))]);
    }
    if outdoor {
        // The partition, the compressor and the liquid receiver behind it.
        v.push(line((0.42 * hl, -hw), (0.42 * hl, hw)));
        v.push(circle(0.7 * hl, -0.25 * hw, 0.4 * hw.min(0.6 * hl)));
        v.push(circle(0.7 * hl, 0.6 * hw, 0.2 * hw.min(0.6 * hl)));
    } else {
        // The pipes come in by one end.
        v.push(line((0.92 * hl, -0.6 * hw), (0.92 * hl, back)));
    }
    v
}
