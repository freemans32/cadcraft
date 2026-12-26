//! gbXML export (Green Building XML, schema 6.01): the rooms, the walls between them and to the outside, their openings and the U-values of the heating
//! load, for the programs of thermal and regulatory calculation to read.
//!
//! A room is a space, its outline on the inside of its walls and as high as its ceiling. A wall between two rooms is written once, with both. What is
//! over and under the rooms is what the settings of the heating load say: with another heated storey there, the ceiling or the floor has its room only.
//! A roof or a floor made of one drawn slab has the layers of its style; a window with a frame, a glass or a U of its own has a type of its own. What is not written: the layers of the walls, the schedules, the shades of the surroundings, the slopes of the roofs, and how the rooms of a storey
//! meet those of the next.

use std::fmt::Write as _;

use cadcraft_geom::Vec2;

use super::slab_cover::Cover;
use super::{FloorOver, Frame, Glazing, HeatRoof, LayerResistance, OpeningHeat, OpeningThermal, Rooms, Slabs, Walls, component_resistance, shoelace};
use crate::ventilation::{SpaceParams, invalid};
use crate::{Drawing, OpeningKind, OpeningParams, Result, level_of};

/// Most rooms one file holds.
const MAX_ROOMS: usize = 20_000;
/// A room's side is looked at every so many mm for what is beyond it.
const STEP_MM: f64 = 250.0;
/// The least of a wall or an opening written, mm.
const LEAST_MM: f64 = 100.0;
/// What an opening leaves of its wall at the edges, m: a hole that touches the edge is refused by some programs.
const RIM: f64 = 0.01;

type Point = [f64; 3];

/// A wall of a room as it is written: along `a`–`b` (m, the room on the left), between two heights.
struct Wall {
    room: usize,
    beyond: Option<usize>,
    a: Vec2,
    b: Vec2,
    low: f64,
    high: f64,
    u: f64,
    openings: Vec<Hole>,
}

/// An opening of a wall: along it and above the floor, m.
struct Hole {
    kind: OpeningKind,
    along: (f64, f64),
    up: (f64, f64),
    thermal: OpeningThermal,
    heat: OpeningHeat,
}

/// Text as XML writes it, without what XML 1.0 forbids.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}')) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// A number without an exponent and without `-0`.
fn num(v: f64) -> String {
    let t = format!("{:.4}", if v.is_finite() { v } else { 0.0 });
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

fn planar(points: &[Point]) -> String {
    let mut out = String::from("<PlanarGeometry><PolyLoop>");
    for p in points {
        out.push_str("<CartesianPoint>");
        for c in p {
            let _ = write!(out, "<Coordinate>{}</Coordinate>", num(*c));
        }
        out.push_str("</CartesianPoint>");
    }
    out.push_str("</PolyLoop></PlanarGeometry>\n");
    out
}

/// The U-values written, each a construction named after its value and its use.
#[derive(Default)]
struct Constructions(Vec<(String, String)>, Vec<String>);

impl Constructions {
    fn id(&mut self, what: &str, u: f64) -> String {
        let id = format!("{what}-{}", (u * 1000.0).round().max(0.0));
        if !self.0.iter().any(|c| c.0 == id) {
            let body = format!(
                "<Construction id=\"{id}\"><Name>{what} U {}</Name><U-value unit=\"WPerSquareMeterK\">{}</U-value></Construction>\n",
                num(u),
                num(u)
            );
            self.0.push((id.clone(), body));
        }
        id
    }

    /// A roof or a floor: the layers of its slab from the outside in when one slab makes all of it, else its U alone.
    fn covered(&mut self, what: &str, c: &Cover, u: f64) -> String {
        let [(style, own, m2)] = c.styles.as_slice() else { return self.id(what, u) };
        if *m2 < 0.999 * c.m2 {
            return self.id(what, u);
        }
        let key = format!("{what}: {}", style.name);
        if let Some(k) = self.1.iter().position(|x| *x == key) {
            return format!("{what}-slab-{k}");
        }
        let k = self.1.len();
        self.1.push(key);
        let id = format!("{what}-slab-{k}");
        let (mut ids, mut parts) = (String::new(), String::new());
        let layers: Vec<&crate::WallComponent> =
            if what == "Roof" { style.components.iter().collect() } else { style.components.iter().rev().collect() };
        // A membrane has no thickness and resists nothing.
        for (n, l) in layers.into_iter().filter(|l| l.thickness > 0.0).enumerate() {
            let own = format!("{id}-{n}");
            let resists = match component_resistance(l) {
                Some(LayerResistance::Conductivity(v)) => format!("<Conductivity unit=\"WPerMeterK\">{}</Conductivity>", num(v)),
                Some(LayerResistance::Fixed(r)) => format!("<R-value unit=\"SquareMeterKPerW\">{}</R-value>", num(r)),
                Some(LayerResistance::PerMm(r)) => format!("<R-value unit=\"SquareMeterKPerW\">{}</R-value>", num(r * l.thickness)),
                Some(LayerResistance::Ventilated) | None => String::new(),
            };
            let _ = write!(ids, "<LayerId layerIdRef=\"layer-{own}\"/>");
            let _ = writeln!(
                parts,
                "<Layer id=\"layer-{own}\"><Name>{}</Name><MaterialId materialIdRef=\"material-{own}\"/></Layer>\n\
                 <Material id=\"material-{own}\"><Name>{}</Name><Thickness unit=\"Meters\">{}</Thickness>{resists}</Material>",
                text(&l.name),
                text(&l.name),
                num(l.thickness / 1000.0)
            );
        }
        let body = format!(
            "<Construction id=\"{id}\"><Name>{}</Name><U-value unit=\"WPerSquareMeterK\">{}</U-value>{ids}</Construction>\n{parts}",
            text(&style.name),
            num(*own)
        );
        self.0.push((id.clone(), body));
        id
    }
}

/// The window types written besides the general one: what each is made of, its U and its solar factor.
#[derive(Default)]
struct WindowTypes(Vec<(String, f64, f64)>);

impl WindowTypes {
    /// The type of `o`, whose solar factor is `g`: the general one, `window`, when the window says nothing of itself.
    fn id(&mut self, o: &Hole, g: f64) -> String {
        if o.heat.own.is_none() {
            return "window".into();
        }
        let made: Vec<&str> = o.thermal.frame.map(Frame::material).into_iter().chain(o.thermal.glazing.map(Glazing::describe)).collect();
        let new = (if made.is_empty() { "Window".into() } else { made.join(", ") }, o.heat.u, g);
        let k = self.0.iter().position(|t| *t == new).unwrap_or_else(|| {
            self.0.push(new);
            self.0.len() - 1
        });
        format!("window-{}", k + 1)
    }

    fn written(&self, (u, g): (f64, f64)) -> String {
        let one = |id: &str, name: &str, u: f64, g: f64| {
            format!(
                "<WindowType id=\"{id}\"><Name>{}</Name><U-value unit=\"WPerSquareMeterK\">{}</U-value><SolarHeatGainCoeff unit=\"Fraction\">{}</SolarHeatGainCoeff></WindowType>\n",
                text(name),
                num(u),
                num(g)
            )
        };
        let own = self.0.iter().enumerate().map(|(k, (name, u, g))| one(&format!("window-{}", k + 1), name, *u, *g));
        std::iter::once(one("window", "Window", u, g)).chain(own).collect()
    }
}

/// A point at `along` m of the wall and `up` m.
fn on(w: &Wall, along: f64, up: f64) -> Point {
    let p = w.a + (w.b - w.a).normalized() * along;
    [p.x, p.y, up]
}

/// The corners of a rectangle of the wall, counter-clockwise seen from outside the room (which is on the left of `a`–`b`).
fn rectangle(w: &Wall, (from, to): (f64, f64), (low, high): (f64, f64)) -> [Point; 4] {
    [on(w, from, low), on(w, to, low), on(w, to, high), on(w, from, high)]
}

/// The walls of room `k` of `rooms` (all of one storey), what is beyond each being looked at piece by piece.
fn walls_of(k: usize, rooms: &Rooms, walls: &Walls, (low, high): (f64, f64), u_of: &dyn Fn(Option<f64>, Option<usize>) -> f64) -> Vec<Wall> {
    let Some((own, p, outline, storey)) = rooms.get(k) else { return Vec::new() };
    let m = p.units.mm_per_unit / 1000.0;
    let turned = shoelace(outline) < 0.0;
    let n = outline.len();
    let mut out: Vec<Wall> = Vec::new();
    for i in 0..n {
        // Always with the room on the left.
        let (from, to) = if turned { (n - 1 - i, (2 * n - 2 - i) % n) } else { (i, (i + 1) % n) };
        let (Some(&a), Some(&b)) = (outline.get(from), outline.get(to)) else { continue };
        let len = a.dist(b);
        if len <= p.units.to_units(1.0) {
            continue;
        }
        let d = (b - a) / len;
        let pieces = (len / p.units.to_units(STEP_MM)).ceil().clamp(1.0, 10_000.0) as usize;
        let mut last: Option<(Option<usize>, Option<f64>)> = None;
        for j in 0..pieces {
            let at = |j: usize| a + d * (len * j as f64 / pieces as f64);
            let mid = (at(j) + at(j + 1)) * 0.5;
            let beyond = Drawing::room_beyond(p, walls, rooms, (*own, *storey), mid, Vec2::new(d.y, -d.x));
            let key = (beyond, walls.under((mid, *storey), Some(d), p.units.to_units(400.0)).and_then(|w| w.u));
            match out.last_mut().filter(|_| last == Some(key)) {
                Some(w) => w.b = at(j + 1) * m,
                None => out.push(Wall { room: k, beyond, a: at(j) * m, b: at(j + 1) * m, low, high, u: u_of(key.1, beyond), openings: Vec::new() }),
            }
            last = Some(key);
        }
    }
    out
}

/// Puts opening `o`, centred at `at` (m), in the wall it is in: the nearest, within the thickness of a wall. Whether there is one.
fn put(walls: &mut [Wall], at: Vec2, o: &OpeningParams, heat: OpeningHeat) -> bool {
    let near = |w: &Wall| {
        let d = (w.b - w.a).normalized();
        let (t, off) = ((at - w.a).dot(d), (at - w.a).cross(d).abs());
        ((0.0..=w.a.dist(w.b)).contains(&t) && off <= 0.6).then_some((t, off))
    };
    let best = walls.iter().enumerate().filter_map(|(k, w)| near(w).map(|(t, off)| (k, t, off))).min_by(|a, b| a.2.total_cmp(&b.2));
    let Some((w, t)) = best.and_then(|(k, t, _)| walls.get_mut(k).map(|w| (w, t))) else { return false };
    let (len, half) = (w.a.dist(w.b), o.width_mm / 2000.0);
    let along = ((t - half).max(RIM), (t + half).min(len - RIM));
    let up = ((w.low + o.sill_mm / 1000.0).max(w.low + RIM), (w.low + (o.sill_mm + o.height_mm) / 1000.0).min(w.high - RIM));
    let clear = |h: &Hole| along.1 <= h.along.0 || h.along.1 <= along.0 || up.1 <= h.up.0 || h.up.1 <= up.0;
    let least = LEAST_MM / 1000.0;
    if along.1 - along.0 < least || up.1 - up.0 < least || !w.openings.iter().all(clear) {
        return false;
    }
    w.openings.push(Hole { kind: o.kind, along, up, thermal: o.thermal, heat });
    true
}

/// What the file holds, and what of the plan it does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnergyModel {
    pub xml: String,
    pub rooms: usize,
    pub walls: usize,
    pub openings: usize,
    /// Openings of the plan that are in no wall of a room, or on another.
    pub openings_left: usize,
}

impl Drawing {
    /// The rooms of model space with their envelope, as a gbXML file, with the settings of the heating load.
    pub fn to_gbxml(&self, name: &str) -> Result<EnergyModel> {
        let all = self.rooms_in_plan();
        if all.is_empty() {
            return Err(invalid("The file for thermal calculation is made of the rooms: the drawing has none yet."));
        }
        if all.len() > MAX_ROOMS {
            return Err(invalid(format!("More than {MAX_ROOMS} rooms.")));
        }
        let s = &self.heat_load;
        s.validate()?;
        let c = s.coefficients();
        let units = all.first().map(|r| r.1.units).unwrap_or_default();
        let m = units.mm_per_unit / 1000.0;
        let (drawn_walls, openings) = (Walls::of(self), self.openings_in_plan(units, s.drawn_window_height_mm));
        // What the drawn slabs make of the roof and the floor of each room.
        let slabs = Slabs::of(self, &all, s);
        let covers: std::collections::HashMap<crate::Handle, (Cover, Cover)> = all
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let area = r.1.area_m2();
                (r.0, (slabs.roof(&all, k, area, s, c.roof), slabs.floor(&all, k, area, s, c.floor, &|u| u)))
            })
            .collect();
        let nothing = (Cover::default(), Cover::default());
        // The storeys, each with its rooms: those of one do not look at those of another.
        let mut storeys: Vec<(String, f64, Rooms)> = Vec::new();
        let mut cooling = s.cooling.clone();
        if !cooling.north_typed {
            cooling.north_deg = 90.0 + self.header.f64("NORTHDIRECTION", 0.0).to_degrees();
        }
        let mut types = WindowTypes::default();
        for r in all {
            let e = self.entity(r.0);
            let (level, up) = (e.and_then(|e| level_of(e)).unwrap_or_default(), e.map_or(0.0, |e| self.level_elevation_mm(e)) / 1000.0);
            match storeys.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&level)) {
                Some(x) => x.2.push(r),
                None => storeys.push((level, up, vec![r])),
            }
        }
        storeys.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (mut cons, mut out) = (Constructions::default(), EnergyModel::default());
        let (mut spaces, mut zones, mut surfaces, mut floors) = (String::new(), String::new(), String::new(), String::new());
        let (mut area_all, mut left) = (0.0, openings);
        for (f, (level, base, rooms)) in storeys.iter().enumerate() {
            let named = if level.is_empty() { "Plan" } else { level };
            let _ = writeln!(floors, "<BuildingStorey id=\"storey-{f}\"><Name>{}</Name><Level>{}</Level></BuildingStorey>", text(named), num(*base));
            let u_of = |layers: Option<f64>, beyond: Option<usize>| match beyond {
                None => s.outer_wall_u(layers, c.wall.value),
                // As the heating load has it: still air on both sides.
                Some(_) => layers.map_or(c.inner.value, |u| 1.0 / (1.0 / u + 0.09)),
            };
            let top = |p: &SpaceParams| base + p.options.ceiling_height_m.unwrap_or_else(|| p.usual_ceiling_height_m());
            let mut walls: Vec<Wall> = (0..rooms.len())
                .flat_map(|k| rooms.get(k).map(|r| walls_of(k, rooms, &drawn_walls, (*base, top(&r.1)), &u_of)).unwrap_or_default())
                .collect();
            walls.retain(|w| w.a.dist(w.b) * 1000.0 >= LEAST_MM);
            // A wall between two rooms is seen from both: kept from the one that sees more of it.
            let mut seen: std::collections::HashMap<(usize, usize), f64> = std::collections::HashMap::new();
            for w in &walls {
                if let Some(b) = w.beyond {
                    *seen.entry((w.room, b)).or_default() += w.a.dist(w.b);
                }
            }
            walls.retain(|w| {
                w.beyond.is_none_or(|b| {
                    let (mine, other) = (seen.get(&(w.room, b)).copied().unwrap_or(0.0), seen.get(&(b, w.room)).copied().unwrap_or(0.0));
                    mine > other || (mine == other && w.room < b)
                })
            });
            let storey = rooms.first().map_or(0, |r| r.3);
            left.retain(|(at, o, on)| crate::storeys_apart(*on, storey) || !put(&mut walls, *at * m, o, s.opening_heat(&c, o)));
            for (k, (h, p, outline, _)) in rooms.iter().enumerate() {
                let (area, high) = (p.area_m2(), top(p));
                area_all += area;
                let id = h.hex();
                let kind = if p.options.heated { "Heated" } else { "Unconditioned" };
                let _ = writeln!(
                    spaces,
                    "<Space id=\"space-{id}\" zoneIdRef=\"zone-{id}\" conditionType=\"{kind}\" buildingStoreyIdRef=\"storey-{f}\"><Name>{}</Name><Area>{}</Area><Volume>{}</Volume><CADObjectId>{id}</CADObjectId></Space>",
                    text(&p.name),
                    num(area),
                    num(area * (high - base))
                );
                let _ = write!(
                    zones,
                    "<Zone id=\"zone-{id}\"><Name>{}</Name><AirChangesPerHour>{}</AirChangesPerHour>",
                    text(&p.name),
                    num(s.infiltration_ach)
                );
                if let Ok(q) = p.flow() {
                    let _ = write!(zones, "<OAFlowPerZone unit=\"CubicMPerHr\">{}</OAFlowPerZone>", num(q));
                }
                if p.options.heated {
                    let _ = write!(zones, "<DesignHeatT unit=\"C\">{}</DesignHeatT>", num(p.winter_c()));
                }
                let _ = writeln!(zones, "<DesignCoolT unit=\"C\">{}</DesignCoolT></Zone>", num(p.summer_c()));
                let mut ring: Vec<Vec2> = outline.iter().map(|q| *q * m).collect();
                if shoelace(&ring) < 0.0 {
                    ring.reverse();
                }
                let (above, below) = covers.get(h).unwrap_or(&nothing);
                let mean = |c: &Cover, u: f64| if c.m2 > 0.0 { c.ua / c.m2 } else { u };
                let floor_u = mean(below, c.floor.value);
                let floor = match s.floor_over {
                    _ if !s.ground_floor || f > 0 => ("InteriorFloor", c.floor.value, false),
                    FloorOver::Outside => ("ExposedFloor", floor_u, true),
                    FloorOver::Ground => ("SlabOnGrade", floor_u, false),
                    _ => ("RaisedFloor", floor_u, false),
                };
                let drawn = !above.styles.is_empty();
                let roof = if !drawn && above.m2 <= 0.0 || above.rooms_m2 > area / 2.0 {
                    ("Ceiling", c.inner.value, false)
                } else {
                    ("Roof", mean(above, c.roof.value), s.roof != HeatRoof::Attic)
                };
                // Seen from outside the room: the top as it is drawn, the underside turned over.
                let up: Vec<Point> = ring.iter().map(|q| [q.x, q.y, high]).collect();
                let down: Vec<Point> = ring.iter().rev().map(|q| [q.x, q.y, *base]).collect();
                for (what, (kind, u, sun), points) in [("floor", floor, down), ("top", roof, up)] {
                    let _ = write!(
                        surfaces,
                        "<Surface id=\"{what}-{id}\" surfaceType=\"{kind}\" constructionIdRef=\"{}\" exposedToSun=\"{sun}\"><AdjacentSpaceId spaceIdRef=\"space-{id}\"/>\n{}</Surface>\n",
                        match (what, kind) {
                            ("top", "Roof") => cons.covered(kind, above, u),
                            ("floor", k) if k != "InteriorFloor" => cons.covered(kind, below, u),
                            _ => cons.id(kind, u),
                        },
                        planar(&points)
                    );
                }
                for w in walls.iter().filter(|w| w.room == k) {
                    out.walls += 1;
                    let (kind, other) = match w.beyond.and_then(|b| rooms.get(b)) {
                        Some(r) => ("InteriorWall", format!("<AdjacentSpaceId spaceIdRef=\"space-{}\"/>", r.0.hex())),
                        None => ("ExteriorWall", String::new()),
                    };
                    let _ = write!(
                        surfaces,
                        "<Surface id=\"wall-{}\" surfaceType=\"{kind}\" constructionIdRef=\"{}\" exposedToSun=\"{}\"><AdjacentSpaceId spaceIdRef=\"space-{id}\"/>{other}\n{}",
                        out.walls,
                        cons.id(kind, w.u),
                        w.beyond.is_none(),
                        planar(&rectangle(w, (0.0, w.a.dist(w.b)), (w.low, w.high)))
                    );
                    for o in &w.openings {
                        out.openings += 1;
                        let (kind, by) = match o.kind {
                            OpeningKind::Window | OpeningKind::Bay => {
                                ("OperableWindow", format!("windowTypeIdRef=\"{}\"", types.id(o, cooling.g_of(s, &o.heat))))
                            }
                            _ => ("NonSlidingDoor", format!("constructionIdRef=\"{}\"", cons.id("Door", o.heat.u))),
                        };
                        let _ = writeln!(
                            surfaces,
                            "<Opening id=\"opening-{}\" openingType=\"{kind}\" {by}>{}</Opening>",
                            out.openings,
                            planar(&rectangle(w, o.along, o.up))
                        );
                    }
                    surfaces.push_str("</Surface>\n");
                }
                out.rooms += 1;
            }
        }
        out.openings_left = left.len();
        let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
        // The turn of the model's y axis from the north, clockwise.
        let azimuth = (cooling.north_deg - 90.0).rem_euclid(360.0);
        let window = types.written((c.window.value, cooling.g(s)));
        out.xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gbXML xmlns=\"http://www.gbxml.org/schema\" temperatureUnit=\"C\" lengthUnit=\"Meters\" areaUnit=\"SquareMeters\" \
             volumeUnit=\"CubicMeters\" useSIUnitsForResults=\"true\" version=\"6.01\">\n<Campus id=\"campus\"><Name>{}</Name>\n<Location><ZipcodeOrPostalCode>{}</ZipcodeOrPostalCode>\
             <Latitude>{}</Latitude><Elevation>{}</Elevation><CADModelAzimuth>{}</CADModelAzimuth></Location>\n<Building id=\"building\" buildingType=\"Unknown\"><Area>{}</Area>\n\
             {floors}{spaces}</Building>\n{surfaces}</Campus>\n{}{window}{zones}</gbXML>\n",
            text(stem),
            text(s.department.as_deref().unwrap_or_default()),
            num(cooling.latitude_deg),
            num(s.altitude_m),
            num(azimuth),
            num(area_all),
            cons.0.iter().map(|x| x.1.as_str()).collect::<String>(),
        );
        Ok(out)
    }
}
