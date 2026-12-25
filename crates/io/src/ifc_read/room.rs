//! The rooms: their outline, their use, and the temperatures, people and air the file gives them.

use cadcraft_doc::{HvacUnits, RoomUse, Space, SpaceOptions, SpaceParams, room_of_name};
use cadcraft_geom::Vec2;

use super::shape::area;
use super::step::{Step, Val};
use super::{Reader, arg, short};

/// 0 °C in kelvins.
const FREEZING_K: f64 = 273.15;
/// How far a corner may be from where it was for the outline to be the same, mm.
const SAME_MM: f64 = 2.0;

/// How the file writes degrees and flows.
pub struct Measures {
    kelvin: bool,
    /// Its unit of flow, m³/h.
    pub flow_m3h: f64,
}

/// A unit in that of the international system it goes with (metre, cubic metre, second).
fn factor(step: &Step, id: u64, depth: usize) -> Option<f64> {
    let a = step.args(id);
    match step.kind(id) {
        "IFCSIUNIT" => {
            let Val::Enum(name) = arg(&a, 3) else { return None };
            let prefix = match arg(&a, 2) {
                Val::Enum(p) => match p.as_str() {
                    "MILLI" => 1e-3,
                    "CENTI" => 1e-2,
                    "DECI" => 0.1,
                    "KILO" => 1e3,
                    _ => return None,
                },
                _ => 1.0,
            };
            match name.as_str() {
                "METRE" | "SECOND" => Some(prefix),
                // The prefix is that of the metre.
                "CUBIC_METRE" => Some(prefix.powi(3)),
                _ => None,
            }
        }
        "IFCCONVERSIONBASEDUNIT" if depth < 4 => {
            let m = step.args(arg(&a, 3).id()?);
            Some(arg(&m, 0).num()? * factor(step, arg(&m, 1).id()?, depth + 1)?)
        }
        _ => None,
    }
}

impl Measures {
    pub fn of(step: &Step) -> Measures {
        let mut out = Measures { kelvin: false, flow_m3h: 3600.0 };
        let units = step.all("IFCUNITASSIGNMENT").first().map(|u| arg(&step.args(*u), 0).ids()).unwrap_or_default();
        for u in units {
            let a = step.args(u);
            match (arg(&a, 1), arg(&a, 3)) {
                (Val::Enum(k), Val::Enum(name)) if k == "THERMODYNAMICTEMPERATUREUNIT" => out.kelvin = name == "KELVIN",
                (Val::Enum(k), _) if k == "VOLUMETRICFLOWRATEUNIT" => {
                    let parts = arg(&a, 0).ids().into_iter().take(8).map(|p| {
                        let e = step.args(p);
                        let power = arg(&e, 1).num().filter(|n| n.abs() <= 9.0)?;
                        Some(factor(step, arg(&e, 0).id()?, 0)?.powf(power))
                    });
                    // A unit that is not understood: no flow is read, rather than a wrong one.
                    out.flow_m3h = parts.product::<Option<f64>>().map_or(f64::NAN, |f| f * 3600.0);
                }
                _ => {}
            }
        }
        out
    }
}

/// What the file says a room needs; `odd` when some of it cannot be used.
struct Needs {
    winter_c: Option<f64>,
    summer_c: Option<f64>,
    occupants: Option<u32>,
    flow_m3h: Option<f64>,
    odd: bool,
}

impl Reader<'_> {
    pub(super) fn read_rooms(&mut self) {
        for id in self.products(&["IFCSPACE"]) {
            let a = self.step().args(id);
            let pieces = self.body(&a);
            let known = pieces.iter().filter_map(|p| Some((p, p.foot.as_ref().or(p.upright.then_some(&p.outline))?)));
            let Some((p, outline)) = known.max_by(|a, b| area(a.1).total_cmp(&area(b.1))) else {
                self.left.rooms += 1;
                continue;
            };
            let outline = self.scaled(outline);
            let room = match self.own_room(id, &outline) {
                Some(own) => own,
                None => self.room(id, &a, outline, (p.high - p.low) * self.mm / 1000.0),
            };
            let common = self.common("0", self.on.get(&id).copied());
            self.left.rooms += usize::from(room.validate().is_err() || self.d.add_space(&Space::Model, common, room).is_err());
        }
    }

    /// The room CADCraft wrote, when its outline is still the one in the file.
    fn own_room(&self, id: u64, outline: &[Vec2]) -> Option<SpaceParams> {
        let own = SpaceParams::from_xdata(&self.links.own_data(self.step(), id))?;
        let units = HvacUnits::of(&self.d);
        let k = units.to_units(1.0) / own.units.to_units(1.0);
        let start = outline.first()?;
        let same = own.outline.len() == outline.len() && own.outline.iter().zip(outline).all(|(a, b)| (*a * k).dist(*b - *start) <= SAME_MM);
        same.then(|| SpaceParams { outline: outline.to_vec(), label_at: own.label_at.map(|p| p * k), units, ..own })
    }

    fn room(&mut self, id: u64, a: &[Val], outline: Vec<Vec2>, height_m: f64) -> SpaceParams {
        let (number, long) = (arg(a, 2).text().unwrap_or(""), arg(a, 7).text().unwrap_or(""));
        let name = short(&if number == long { number.to_string() } else { format!("{number} {long}") }, cadcraft_doc::MAX_HVAC_NAME_CHARS);
        let (low, high) = cadcraft_doc::CEILING_HEIGHT_RANGE_M;
        let occupancy = self.links.property(self.step(), id, "OccupancyType");
        let said = [occupancy.as_ref().and_then(|v| v.text()), Some(long), Some(number), arg(a, 4).text()];
        let found = said.into_iter().flatten().find_map(room_of_name);
        self.left.no_use += usize::from(found.is_none());
        let (room, heated, _) = found.unwrap_or((RoomUse::Office, true, None));
        let units = HvacUnits::of(&self.d);
        let area_m2 = units.area_m2(area(&outline));
        let needs = self.needs(id, room, area_m2 * height_m);
        self.left.odd_needs += usize::from(needs.odd);
        let options = SpaceOptions {
            ceiling_height_m: Some(height_m).filter(|h| (low..=high).contains(h)),
            winter_c: needs.winter_c,
            summer_c: needs.summer_c,
            heated,
            ..Default::default()
        };
        SpaceParams {
            name: if name.is_empty() { format!("#{id}") } else { name },
            room,
            occupants: needs.occupants.unwrap_or(0),
            collective: true,
            flow_m3h: needs.flow_m3h,
            void_height_mm: None,
            outline,
            label_height_mm: 200.0,
            label_at: None,
            options,
            units,
        }
    }

    fn needs(&self, id: u64, room: RoomUse, volume_m3: f64) -> Needs {
        let step = self.step();
        let number = |names: &[&str]| names.iter().find_map(|n| self.links.property(step, id, n)?.num());
        let mut odd = false;
        let mut within = |v: Option<f64>, (low, high): (f64, f64)| {
            let kept = v.filter(|v| (low..=high).contains(v));
            odd |= v.is_some() && kept.is_none();
            kept
        };
        let celsius = |t: f64| if self.measures.kelvin { t - FREEZING_K } else { t };
        // The names of IFC4, those before it, then those that hold all year.
        let winter = number(&["SpaceTemperatureWinterMin", "SpaceTemperatureWinter", "SpaceTemperatureMin", "SpaceTemperature"]);
        let summer = number(&["SpaceTemperatureSummerMax", "SpaceTemperatureSummer", "SpaceTemperatureMax", "SpaceTemperature"]);
        let tenth = |t: f64| (t * 100.0).round() / 100.0;
        let winter_c = within(winter.map(celsius).map(tenth), cadcraft_doc::WINTER_RANGE_C);
        let summer_c = within(summer.map(celsius).map(tenth), cadcraft_doc::SUMMER_RANGE_C);
        let people = within(number(&["OccupancyNumber"]), (0.0, f64::from(cadcraft_doc::MAX_OCCUPANTS)));
        // Zero is how many programs write a flow nobody has set.
        let set = |v: Option<f64>| v.filter(|f| *f != 0.0);
        let (fresh, out) = ("VentilationAirFlowrate", "ExhaustAirFlowrate");
        let order = if room.per_occupant().is_some() { [fresh, out] } else { [out, fresh] };
        let flow = order.iter().find_map(|n| set(number(&[*n]))).map(|f| f * self.measures.flow_m3h);
        let changes = || set(number(&["MechanicalVentilationRate"])).map(|n| n * volume_m3);
        let flow_m3h = within(flow.or_else(changes).map(|f| (f * 10.0).round() / 10.0), (0.1, cadcraft_doc::MAX_SPACE_FLOW_M3H));
        // At most as many people as the room holds: the range is checked above.
        Needs { winter_c, summer_c, occupants: people.map(|p| p.round() as u32), flow_m3h, odd }
    }
}
