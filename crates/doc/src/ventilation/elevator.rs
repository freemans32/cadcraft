//! A lift: its shaft, its car with the counterweight beside or behind it, and its doors, in plan. The object says how high it goes, how many floors it stops
//! at, and how deep the pit and how high the headroom are, which a section and the 3D view read. The walls of the shaft are the plan's own.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, check_label_height, check_name, invalid, label, v3, xdata};
use crate::{EntityKind, RawTag, Result};

/// The registered application name of the data of a lift.
pub const ELEVATOR_APP: &str = "CADCRAFT_ELEVATOR";
const ELEVATOR_FORMAT: &str = "ELEVATOR1";
pub const ELEVATOR_LAYER: &str = "A-FLOR-EVTR";
/// Most floors a lift stops at.
pub const MAX_STOPS: usize = 200;
/// What one person weighs in the rated load, kg.
const PERSON_KG: f64 = 75.0;
/// The smallest car and door a wheelchair gets in alone, mm (to be confirmed with the accessibility rules of the building).
const WHEELCHAIR_MM: (f64, f64, f64) = (1000.0, 1250.0, 800.0);
/// What the shaft adds to the car: beside it, the counterweight's side in; and behind the doors, mm. A usual figure, the maker's drawing gives the right one.
const SHAFT_MORE_MM: (f64, f64) = (500.0, 350.0);
/// Between the car and the wall on the side without the counterweight, and in front of the car for the two doors, mm.
const SIDE_MM: f64 = 100.0;
const DOORS_MM: f64 = 200.0;
/// The least room a counterweight is drawn in, mm.
const WEIGHT_ROOM_MM: f64 = 200.0;

/// Usual cars: the rated load (kg), the width and the depth of the car, the clear width of its door, mm.
pub const ELEVATOR_CARS: [(f64, f64, f64, f64); 4] =
    [(450.0, 1000.0, 1250.0, 800.0), (630.0, 1100.0, 1400.0, 900.0), (1000.0, 1100.0, 2100.0, 900.0), (1275.0, 2000.0, 1400.0, 1100.0)];

fn label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

/// How the doors open: sliding to one side, or from the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LiftDoor {
    #[default]
    Side,
    Centre,
}

impl LiftDoor {
    pub fn name(self) -> &'static str {
        match self {
            LiftDoor::Side => "side",
            LiftDoor::Centre => "centre",
        }
    }
    pub fn parse(t: &str) -> Option<LiftDoor> {
        match t.trim().to_ascii_lowercase().as_str() {
            "side" => Some(LiftDoor::Side),
            "centre" | "center" => Some(LiftDoor::Centre),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevatorParams {
    pub name: String,
    pub load_kg: f64,
    /// The inside of the car, mm.
    pub car_width_mm: f64,
    pub car_depth_mm: f64,
    #[serde(default = "car_height")]
    pub car_height_mm: f64,
    /// The clear width and height of the doors, mm.
    pub door_mm: f64,
    #[serde(default = "door_height")]
    pub door_height_mm: f64,
    #[serde(default)]
    pub door: LiftDoor,
    /// Doors at both ends of the car.
    #[serde(default)]
    pub through: bool,
    /// The counterweight on the right as one goes in, instead of the left.
    #[serde(default)]
    pub weight_right: bool,
    /// The inside of the shaft, mm.
    pub shaft_width_mm: f64,
    pub shaft_depth_mm: f64,
    /// Under the lowest floor, and from the highest floor to the slab over the shaft, mm.
    pub pit_mm: f64,
    pub headroom_mm: f64,
    /// The lowest floor served, on its level, and the way up to the highest, mm.
    #[serde(default)]
    pub elevation_mm: f64,
    pub travel_mm: f64,
    /// The floors it stops at.
    pub stops: usize,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

fn car_height() -> f64 {
    2100.0
}

fn door_height() -> f64 {
    2000.0
}

impl ElevatorParams {
    /// A lift for `load_kg` with the usual car nearest to that load, between two floors 3 m apart.
    pub fn new(name: &str, load_kg: f64, units: HvacUnits) -> ElevatorParams {
        let near = ELEVATOR_CARS.iter().min_by(|a, b| (a.0 - load_kg).abs().total_cmp(&(b.0 - load_kg).abs()));
        let (_, car_width_mm, car_depth_mm, door_mm) = near.copied().unwrap_or((load_kg, 1100.0, 1400.0, 900.0));
        ElevatorParams {
            name: name.trim().to_string(),
            load_kg,
            car_width_mm,
            car_depth_mm,
            car_height_mm: car_height(),
            door_mm,
            door_height_mm: door_height(),
            door: LiftDoor::Side,
            through: false,
            weight_right: false,
            shaft_width_mm: car_width_mm + SHAFT_MORE_MM.0,
            shaft_depth_mm: car_depth_mm + SHAFT_MORE_MM.1,
            pit_mm: 1400.0,
            headroom_mm: 3600.0,
            elevation_mm: 0.0,
            travel_mm: 3000.0,
            stops: 2,
            show_label: true,
            label_height_mm: label_mm(),
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("lift", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        let within = |all: &[(f64, f64, f64)]| all.iter().all(|(v, lo, hi)| v.is_finite() && (*lo..=*hi).contains(v));
        if !within(&[
            (self.load_kg, 50.0, 20_000.0),
            (self.car_width_mm, 500.0, 6000.0),
            (self.car_depth_mm, 500.0, 8000.0),
            (self.car_height_mm, 1800.0, 6000.0),
            (self.door_height_mm, 1800.0, 6000.0),
        ]) {
            return Err(invalid("A lift carries 50 to 20000 kg in a car of 500 to 6000 by 500 to 8000 mm, 1800 to 6000 mm high."));
        }
        if !(self.door_mm.is_finite() && self.door_mm >= 400.0 && self.door_mm <= self.car_width_mm) {
            return Err(invalid("The door of a lift is 400 mm wide or more, and no wider than the car."));
        }
        if !within(&[(self.shaft_width_mm, self.car_width_mm + 100.0, 10_000.0), (self.shaft_depth_mm, self.car_depth_mm + 100.0, 12_000.0)]) {
            return Err(invalid("The shaft of a lift is 100 mm or more wider and deeper than the car."));
        }
        if !within(&[
            (self.pit_mm, 0.0, 10_000.0),
            (self.headroom_mm, self.car_height_mm, 20_000.0),
            (self.elevation_mm, -1.0e5, 1.0e5),
            (self.travel_mm, 100.0, 500_000.0),
        ]) {
            return Err(invalid("A lift's pit, headroom (at least the height of the car), elevation or travel is not a usable number."));
        }
        if !(2..=MAX_STOPS).contains(&self.stops) {
            return Err(invalid(format!("A lift stops at 2 to {MAX_STOPS} floors.")));
        }
        Ok(())
    }

    /// The persons its load stands for.
    pub fn persons(&self) -> usize {
        (self.load_kg / PERSON_KG + 1e-9).floor().max(0.0) as usize
    }

    /// Whether a wheelchair gets in by the door and fits in the car.
    pub fn wheelchair(&self) -> bool {
        let (w, d, door) = WHEELCHAIR_MM;
        self.car_width_mm >= w && self.car_depth_mm >= d && self.door_mm >= door
    }

    /// The whole height of the shaft, from the bottom of the pit to the slab over it: (lowest, highest), mm on its level.
    pub fn shaft_span_mm(&self) -> (f64, f64) {
        (self.elevation_mm - self.pit_mm, self.elevation_mm + self.travel_mm + self.headroom_mm)
    }

    /// Two opposite corners of the shaft, then of the car, mm: the origin is the middle of the landing door on the inner face of the shaft, x going in.
    pub fn plan_mm(&self) -> [(Vec2, Vec2); 2] {
        let (car, deep) = (self.car_width_mm, self.car_depth_mm);
        let side = SIDE_MM.min((self.shaft_width_mm - car) / 2.0);
        let low = if self.weight_right { car / 2.0 + side - self.shaft_width_mm } else { -car / 2.0 - side };
        let spare = self.shaft_depth_mm - deep;
        let front = if self.through { spare / 2.0 } else { DOORS_MM.min(spare / 2.0) };
        [
            (Vec2::new(0.0, low), Vec2::new(self.shaft_depth_mm, low + self.shaft_width_mm)),
            (Vec2::new(front, -car / 2.0), Vec2::new(front + deep, car / 2.0)),
        ]
    }

    pub fn label_text(&self) -> String {
        format!("{} {:.0} kg {}p", self.name, self.load_kg, self.persons())
    }

    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |mm: f64| self.units.to_units(mm);
        let [shaft, car] = self.plan_mm();
        let mut pieces = Vec::new();
        let mut draw = |kind| pieces.push(HvacPiece { layer: ELEVATOR_LAYER, kind });
        let boxed = |(a, b): (Vec2, Vec2)| poly(&[(u(a.x), u(a.y)), (u(b.x), u(a.y)), (u(b.x), u(b.y)), (u(a.x), u(b.y))], true);
        draw(boxed(shaft));
        draw(boxed(car));
        // The sign of a car in plan: its two diagonals.
        draw(line((u(car.0.x), u(car.0.y)), (u(car.1.x), u(car.1.y))));
        draw(line((u(car.0.x), u(car.1.y)), (u(car.1.x), u(car.0.y))));
        let (beside, mid) =
            if self.weight_right { (car.0.y - shaft.0.y, (car.0.y + shaft.0.y) / 2.0) } else { (shaft.1.y - car.1.y, (shaft.1.y + car.1.y) / 2.0) };
        if beside >= WEIGHT_ROOM_MM {
            let thick = (beside - 100.0).min(250.0) / 2.0;
            let (x, long) = ((car.0.x + car.1.x) / 2.0, (self.car_depth_mm * 0.3).min(600.0));
            draw(boxed((Vec2::new(x - long, mid - thick), Vec2::new(x + long, mid + thick))));
        }
        // The landing door and that of the car, shut: a leaf each, or two that meet in the middle.
        let half = self.door_mm / 2.0;
        let mut doors = vec![0.0, car.0.x - 40.0];
        if self.through {
            doors.extend([shaft.1.x - 40.0, car.1.x]);
        }
        for x in doors {
            draw(boxed((Vec2::new(x, -half), Vec2::new(x + 40.0, half))));
            if self.door == LiftDoor::Centre {
                draw(line((u(x), 0.0), (u(x + 40.0), 0.0)));
            }
        }
        if self.show_label {
            let h = u(self.label_height_mm);
            // Past the wall of the shaft.
            draw(label(Vec2::new(u(shaft.1.x / 2.0), u(shaft.1.y + 300.0) + 0.6 * h), h, self.label_text()));
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(ELEVATOR_APP, ELEVATOR_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<ElevatorParams> {
        let p: ElevatorParams = xdata::from_xdata(ELEVATOR_APP, ELEVATOR_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The lift an object is, when it is a block reference carrying usable data.
pub fn elevator_of(e: &crate::Entity) -> Option<ElevatorParams> {
    match &e.kind {
        EntityKind::Insert(_) => ElevatorParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a lift whose landing door has its middle at `at`, the shaft going `rotation` radians from it.
    pub fn add_elevator(
        &mut self,
        space: &crate::Space,
        mut common: crate::Common,
        p: &ElevatorParams,
        at: Vec2,
        rotation: f64,
    ) -> Result<crate::Handle> {
        if !at.is_finite() || !rotation.is_finite() {
            return Err(invalid("A lift needs a usable place."));
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(ELEVATOR_APP, &common.xdata, p.to_xdata()?);
        common.layer = ELEVATOR_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(ELEVATOR_LAYER);
        let insert = crate::Insert { block, insert: v3(at), rotation, ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives lift `h` the parameters `p`, redrawing it in place.
    pub fn regenerate_elevator(&mut self, h: crate::Handle, p: &ElevatorParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(ELEVATOR_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(ELEVATOR_LAYER);
        Ok(())
    }

    /// How high the storeys go from the current level (the lowest one without any) and how many floors that is; none under two storeys.
    pub fn storeys_above(&self) -> Option<(f64, usize)> {
        let lowest = self.levels.iter().map(|l| l.elevation_mm).fold(f64::INFINITY, f64::min);
        let from = self.current_level().map_or(lowest, |l| l.elevation_mm);
        let above: Vec<f64> = self.levels.iter().map(|l| l.elevation_mm - from).filter(|z| *z >= 0.0).collect();
        let top = above.iter().copied().fold(0.0, f64::max);
        (top > 0.0).then_some((top, above.len()))
    }
}
