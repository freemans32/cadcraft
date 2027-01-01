//! IFC (BIM) files read as a plan: the storeys as levels, the walls, the openings, the rooms and the slabs as CADCraft objects. Written from the public
//! schema (ISO 16739). What is not turned into an object is counted in the drawing's reading notes, never left out without a word.
//! What is read and what is not: `docs/fork/import-ifc.md`.

mod bent;
mod form;
mod layers;
mod links;
mod network;
mod room;
mod run;
mod shape;
mod step;
mod structure;

use std::collections::{BTreeMap, HashMap, HashSet};

use cadcraft_doc::{
    Common, Drawing, EntityKind, Frame, Handle, HvacUnits, Level, LwPolyline, OpeningKind, OpeningParams, OpeningThermal, OtherLevels, SlabKind, SlabParams, Space,
    WallComponent, WallParams, WallStyle, WallUnits,
};
use cadcraft_geom::{PolyVertex, Vec2};

use self::links::Links;
use self::shape::{Piece, Shapes, area, hull};
use self::step::{Step, Val};
use crate::{IoError, Result};

/// Most objects made from one file.
const MAX_OBJECTS: usize = 50_000;
/// How much of the box round it a straight wall fills: less, and it is not one (a bend, an arc, several walls in one).
const STRAIGHT_FILL: f64 = 0.8;
/// The smallest side of an empty hole read as a bay: less is a way for a duct or a pipe.
const MIN_BAY_MM: f64 = 400.0;
/// The walls that could not be read as walls: their outline as it is in the file.
const LEFT_LAYER: &str = "IFC-OUTLINES";

/// The products read; the others are counted.
const WALLS: [&str; 3] = ["IFCWALL", "IFCWALLSTANDARDCASE", "IFCWALLELEMENTEDCASE"];
const SLABS: [&str; 3] = ["IFCSLAB", "IFCSLABSTANDARDCASE", "IFCSLABELEMENTEDCASE"];
const OPENINGS: [&str; 4] = ["IFCDOOR", "IFCDOORSTANDARDCASE", "IFCWINDOW", "IFCWINDOWSTANDARDCASE"];

/// Whether `bytes` are an IFC file's: a STEP file.
pub(crate) fn is_ifc(bytes: &[u8]) -> bool {
    Step::is_step(bytes)
}

/// Whether the products of this type are parts of the building, read by their own type.
fn is_building(k: &str) -> bool {
    [WALLS.as_slice(), &SLABS, &OPENINGS, &["IFCCOLUMN", "IFCBEAM", "IFCSPACE", "IFCOPENINGELEMENT", "IFCSITE"]].iter().any(|l| l.contains(&k))
}

struct Storey {
    /// Its name among the drawing's levels.
    name: String,
    /// Its floor, in the units of the file.
    floor: f64,
}

/// A straight wall of the drawing, or an arc of one, with what its openings need.
#[derive(Clone)]
struct Wall {
    handle: Handle,
    start: Vec2,
    along: Vec2,
    length: f64,
    half_mm: f64,
    /// The height of its foot, in the units of the file.
    foot: f64,
    storey: Option<usize>,
    /// For an arc: its centre and its radius; `along` is then its chord, counter-clockwise or not.
    arc: Option<(Vec2, f64)>,
    /// 1 when an arc turns counter-clockwise from its start, -1 the other way.
    turns: f64,
}

impl Wall {
    /// The straight wall this one is at `at`, in line with it there, and how far `at` is from its middle line; `None` past its ends.
    fn beside(&self, at: Vec2) -> Option<(f64, Wall)> {
        let Some((centre, radius)) = self.arc else {
            let d = at - self.start;
            let along = d.dot(self.along);
            return (along > 0.0 && along < self.length).then(|| (d.dot(self.along.perp()).abs(), self.clone()));
        };
        let out = (at - centre).normalized();
        let on = centre + out * radius;
        // On its side of the chord: an arc is a half turn at most.
        let end = self.start + self.along * self.length;
        let middle = self.start.mid(end) - centre;
        let bulging = if middle.len() > 1e-6 * radius { middle } else { self.along.perp() * -self.turns };
        if (on - self.start).dot(bulging) < 0.0 {
            return None;
        }
        let tangent = out.perp() * self.turns;
        let straight = Wall { start: on - tangent * (radius / 2.0), along: tangent, length: radius, arc: None, ..self.clone() };
        Some((at.dist(on), straight))
    }
}

#[derive(Default)]
struct Left {
    walls: usize,
    openings: usize,
    /// Doors that do not say how they open.
    unhinged: usize,
    /// Walls of one layer because the file says nothing of theirs, or a thickness that is not the wall's; and those whose layers have no side.
    plain: usize,
    sideless: usize,
    /// Rooms whose use the file does not say in words we know, and those with a temperature, a flow or a number of people out of range.
    no_use: usize,
    /// Ducts and pipes left as outlines, risers among them; those whose air is not said; terminals whose flow is not.
    runs: usize,
    risers: usize,
    /// Units and fixtures left as outlines.
    units: usize,
    airless: usize,
    /// Pipes of heating water of no size of steel.
    sizeless: usize,
    flowless: usize,
    odd_needs: usize,
    /// Columns and beams that slope or whose section is not known, drawn as what they cover.
    members: usize,
    rooms: usize,
    slabs: usize,
    /// Holes with nothing in them that are no bay: too small, a niche, or in no wall that was read.
    holes: usize,
    /// Storeys past the most a drawing has.
    storeys: usize,
    /// Walls whose foot is not at the floor of their storey, drawn from the floor.
    lifted: usize,
}

struct Reader<'a> {
    shapes: Shapes<'a>,
    d: Drawing,
    mm: f64,
    storeys: Vec<Storey>,
    /// The storey each product stands on.
    on: HashMap<u64, usize>,
    left: Left,
    links: Links,
    /// The columns and beams made.
    made_members: usize,
    /// The objects of the networks made, by their entity.
    read_others: HashSet<u64>,
    /// The ducts and pipes left as outlines.
    outlined: HashSet<u64>,
    /// Degrees and flows in the file's units.
    measures: room::Measures,
    /// The products placed with their true shape.
    forms: form::Forms,
}

fn arg(a: &[Val], k: usize) -> &Val {
    a.get(k).unwrap_or(&Val::None)
}

/// A name that fits in `max` characters, on one line.
fn short(name: &str, max: usize) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).take(max).collect();
    clean.trim().to_string()
}

/// How far `pts` go along `dir`.
fn extent(pts: &[Vec2], dir: Vec2) -> (f64, f64) {
    pts.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.dot(dir)), r.1.max(p.dot(dir))))
}

/// The name of a type written "Family:Type:number": its type.
fn type_name(name: &str) -> Option<String> {
    let known = name.split(':').rfind(|t| !t.trim().is_empty() && !t.trim().bytes().all(|c| c.is_ascii_digit())).unwrap_or(name);
    Some(short(known, 60)).filter(|t| !t.is_empty())
}

/// The centre line and the thickness of what a straight wall covers.
fn straight(outline: &[Vec2]) -> Option<(Vec2, Vec2, f64)> {
    let around = hull(outline.to_vec());
    let edges = around.iter().zip(around.iter().cycle().skip(1)).map(|(a, b)| *b - *a);
    let way = edges.max_by(|a, b| a.len().total_cmp(&b.len()))?.normalized();
    let side = way.perp();
    let ((x0, x1), (y0, y1)) = (extent(&around, way), extent(&around, side));
    let (long, thick) = (x1 - x0, y1 - y0);
    if !(long > 0.0 && thick > 0.0 && area(outline) >= STRAIGHT_FILL * long * thick) {
        return None;
    }
    let middle = side * ((y0 + y1) / 2.0);
    Some((way * x0 + middle, way * x1 + middle, thick))
}

/// The path of a wall and its thickness.
struct Traced {
    path: Vec<Vec2>,
    /// The bulge of each segment; none when all are straight.
    bulges: Vec<f64>,
    closed: bool,
    thick: f64,
}

impl Traced {
    /// Its segments: their ends and their bulge.
    fn sides(&self) -> impl Iterator<Item = (Vec2, Vec2, f64)> {
        let next = self.path.iter().cycle().skip(1);
        let bulges = self.bulges.iter().copied().chain(std::iter::repeat(0.0));
        self.path.iter().zip(next).zip(bulges).take(self.path.len() - usize::from(!self.closed)).map(|((a, b), k)| (*a, *b, k))
    }

    /// The same wall drawn the other way; a closed one keeps its first corner.
    fn turn_round(&mut self) {
        let n = self.path.len();
        self.path.reverse();
        self.bulges.reverse();
        self.bulges.iter_mut().for_each(|b| *b = -*b);
        if self.closed && n > 0 {
            self.path.rotate_right(1);
        }
    }
}

/// The path of a wall made of these pieces: straight, going round a building, or straight from one corner to the next.
fn traced(pieces: &[Piece]) -> Option<Traced> {
    let covered: f64 = pieces.iter().map(|p| area(&p.outline) - p.holes.iter().map(|h| area(h)).sum::<f64>()).sum();
    let whole = match pieces {
        [one] => one.outline.clone(),
        all => hull(all.iter().flat_map(|p| p.outline.iter().copied()).collect()),
    };
    if let [one] = pieces
        && one.holes.is_empty()
        && let Some(b) = bent::bent(&one.outline)
    {
        let (path, bulges) = b.path();
        return Some(Traced { path, bulges, closed: false, thick: b.thick });
    }
    // The pieces of several walls that go round are not a straight one as wide as the building.
    if let Some((a, b, thick)) = straight(&whole).filter(|(a, b, t)| covered >= STRAIGHT_FILL * a.dist(*b) * t) {
        return Some(Traced { path: vec![a, b], bulges: Vec::new(), closed: false, thick });
    }
    if let [Piece { outline, holes, .. }] = pieces
        && let [hole] = holes.as_slice()
    {
        return ring(outline, hole);
    }
    chain(pieces)
}

/// A wall that goes round: the path half way between its outside and its inside.
fn ring(outside: &[Vec2], inside: &[Vec2]) -> Option<Traced> {
    let open = |p: &[Vec2]| -> Vec<Vec2> {
        p.iter().take(p.len() - usize::from(p.first().zip(p.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9))).copied().collect()
    };
    let (outside, inside) = (open(outside), open(inside));
    if outside.len() != inside.len() {
        return None;
    }
    let near = |p: &Vec2| inside.iter().copied().min_by(|a, b| a.dist(*p).total_cmp(&b.dist(*p)));
    let path: Vec<Vec2> = outside.iter().filter_map(|p| Some((*p + near(p)?) / 2.0)).collect();
    let round: f64 = path.iter().zip(path.iter().cycle().skip(1)).map(|(a, b)| a.dist(*b)).sum();
    let thick = (area(&outside) - area(&inside)) / round;
    // The same thickness all round: the outside of each side is half of it away from the path.
    let sides = path.iter().zip(path.iter().cycle().skip(1)).zip(&outside);
    let even = sides.into_iter().all(|((a, b), o)| ((*o - *a).cross((*b - *a).normalized()).abs() - thick / 2.0).abs() <= 0.05 * thick);
    (thick > 0.0 && even).then_some(Traced { path, bulges: Vec::new(), closed: true, thick })
}

/// Pieces, straight or curved, each starting where the one before ends: the path turns where their middles cross.
fn chain(pieces: &[Piece]) -> Option<Traced> {
    let mut sides: Vec<Side> = Vec::with_capacity(pieces.len());
    let mut thick = 0.0;
    for p in pieces {
        let (side, t) = if let Some(b) = bent::bent(&p.outline) {
            let (path, bulges) = b.path();
            // An arc of more than a half turn is two segments: it is not read among others.
            let ([from, to], [bulge]) = (path.as_slice(), bulges.as_slice()) else { return None };
            (Side { a: *from, b: *to, bulge: *bulge }, b.thick)
        } else {
            let (a, b, t) = straight(&p.outline)?;
            (Side { a, b, bulge: 0.0 }, t)
        };
        if !sides.is_empty() && (t - thick).abs() > 0.01 * t {
            return None;
        }
        thick = t;
        sides.push(side);
    }
    // Pieces laid by a face of the wall miss each other by half of its thickness or so.
    let near = |a: Vec2, b: Vec2| a.dist(b) <= thick;
    let (first, second) = (*sides.first()?, *sides.get(1)?);
    if !(near(first.b, second.a) || near(first.b, second.b)) {
        *sides.first_mut()? = first.reversed();
    }
    let mut path = vec![sides.first()?.a];
    for k in 1..sides.len() {
        let before = *sides.get(k - 1)?;
        let side = sides.get_mut(k)?;
        if !near(before.b, side.a) {
            *side = side.reversed();
        }
        if !near(before.b, side.a) {
            return None;
        }
        path.push(before.corner(*side)?);
    }
    let (first, last) = (*sides.first()?, *sides.last()?);
    let closed = sides.len() > 2 && near(last.b, first.a);
    if closed {
        *path.first_mut()? = last.corner(first)?;
    } else {
        path.push(last.b);
    }
    let bulges = if sides.iter().any(|s| s.bulge != 0.0) { sides.iter().map(|s| s.bulge).collect() } else { Vec::new() };
    Some(Traced { path, bulges, closed, thick })
}

/// The middle line of one piece of a wall.
#[derive(Clone, Copy)]
struct Side {
    a: Vec2,
    b: Vec2,
    bulge: f64,
}

impl Side {
    fn reversed(self) -> Side {
        Side { a: self.b, b: self.a, bulge: -self.bulge }
    }

    /// Where the path turns from this side to the `next`: where two straight ones cross, else where one ends and the other starts.
    fn corner(self, next: Side) -> Option<Vec2> {
        let straight = self.bulge == 0.0 && next.bulge == 0.0;
        if straight { crossing((self.a, self.b), (next.a, next.b)) } else { Some(self.b.mid(next.a)) }
    }
}

/// Where two lines cross.
fn crossing((a, b): (Vec2, Vec2), (c, d): (Vec2, Vec2)) -> Option<Vec2> {
    let (u, v) = ((b - a).normalized(), (d - c).normalized());
    let sine = u.cross(v);
    (sine.abs() > 0.05).then(|| a + u * ((c - a).cross(v) / sine))
}

/// The minutes of a fire rating written the European way: "EI 60", "EI2 30-C".
fn fire_minutes(text: &str) -> Option<u32> {
    let after = text.trim().strip_prefix("EI")?;
    let after = after.strip_prefix(['1', '2']).filter(|t| t.starts_with(' ')).unwrap_or(after).trim_start();
    let digits = after.split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok().filter(|m| cadcraft_doc::FIRE_RATINGS.contains(m))
}

/// Millimetres in the file's unit of length, and radians in its unit of angle.
fn units(step: &Step) -> (f64, f64) {
    let (mut mm, mut angle) = (1000.0, 1.0);
    let assigned = step.all("IFCUNITASSIGNMENT").first().map(|u| arg(&step.args(*u), 0).ids()).unwrap_or_default();
    let si = |a: &[Val]| match arg(a, 2) {
        Val::Enum(p) if p == "MILLI" => 1.0,
        Val::Enum(p) if p == "CENTI" => 10.0,
        Val::Enum(p) if p == "DECI" => 100.0,
        Val::Enum(p) if p == "KILO" => 1.0e6,
        _ => 1000.0,
    };
    for u in assigned {
        let a = step.args(u);
        // `IfcConversionBasedUnit`: a factor of another unit.
        let factor = (step.kind(u) == "IFCCONVERSIONBASEDUNIT").then(|| arg(&a, 3).id().map(|m| step.args(m))).flatten();
        let times = factor.as_ref().and_then(|f| arg(f, 0).num()).filter(|v| *v > 0.0);
        match arg(&a, 1) {
            Val::Enum(k) if k == "LENGTHUNIT" => {
                let base = factor.as_ref().and_then(|f| arg(f, 1).id()).map(|b| step.args(b));
                mm = times.map_or_else(|| si(&a), |t| t * base.map_or(1000.0, |b| si(&b)));
            }
            Val::Enum(k) if k == "PLANEANGLEUNIT" => angle = times.unwrap_or(1.0),
            _ => {}
        }
    }
    (mm, angle)
}

/// Read an IFC file as a drawing in millimetres.
pub(crate) fn read(bytes: &[u8]) -> Result<Drawing> {
    let step = Step::new(bytes);
    if step.all("IFCPROJECT").is_empty() {
        return Err(IoError::Format("This file holds no IFC project.".into()));
    }
    let (mm, angle) = units(&step);
    let mut r = Reader {
        shapes: Shapes { step: &step, angle },
        d: Drawing::new_metric(),
        mm,
        storeys: Vec::new(),
        on: HashMap::new(),
        left: Left::default(),
        links: Links::of(&step),
        made_members: 0,
        read_others: HashSet::new(),
        outlined: HashSet::new(),
        measures: room::Measures::of(&step),
        forms: form::Forms::default(),
    };
    r.read_storeys();
    // First, so that they are drawn under the rest.
    r.read_slabs();
    let walls = r.read_walls();
    r.read_openings(&walls);
    r.read_structure();
    r.read_rooms();
    r.read_networks();
    r.read_forms();
    if step.exhausted() {
        return Err(IoError::Format("This IFC file refers to itself in circles.".into()));
    }
    if r.d.model.iter().next().is_none() {
        return Err(IoError::Format("No object with a shape could be read from this IFC file.".into()));
    }
    r.d.cleanup_walls(&Space::Model).map_err(|e| IoError::Format(e.to_string()))?;
    r.show_lowest();
    r.write_notes();
    Ok(r.d)
}

impl Reader<'_> {
    fn step(&self) -> &Step<'_> {
        self.shapes.step
    }

    /// The products of these types, in the order of the file.
    fn products(&self, kinds: &[&str]) -> Vec<u64> {
        kinds.iter().flat_map(|k| self.step().all(k)).copied().take(MAX_OBJECTS).collect()
    }

    /// Whether `id` is an object that stands somewhere: its sixth and seventh arguments are a placement and a shape.
    fn is_product(&self, id: u64) -> bool {
        let a = self.step().args(id);
        a.len() >= 7 && arg(&a, 5).id().is_some_and(|p| self.step().kind(p) == "IFCLOCALPLACEMENT") && arg(&a, 6).id().is_some()
    }

    /// The body of a product, its points in the units of the file.
    fn body(&self, a: &[Val]) -> Vec<Piece> {
        let frame = self.shapes.placed(arg(a, 5));
        self.shapes.body(arg(a, 6), &frame)
    }

    fn read_storeys(&mut self) {
        let step = self.shapes.step;
        let mut found: Vec<(u64, String, f64)> = step
            .all("IFCBUILDINGSTOREY")
            .iter()
            .map(|id| {
                let a = step.args(*id);
                let named = arg(&a, 2).text().or_else(|| arg(&a, 7).text()).unwrap_or("Level");
                (*id, short(named, cadcraft_doc::MAX_LEVEL_NAME - 4), self.shapes.placed(arg(&a, 5)).point([0.0; 3])[2])
            })
            .collect();
        found.sort_by(|a, b| a.2.total_cmp(&b.2));
        self.left.storeys = found.len().saturating_sub(cadcraft_doc::MAX_LEVELS);
        found.truncate(cadcraft_doc::MAX_LEVELS);
        let mut of = HashMap::new();
        for (k, (id, name, floor)) in found.iter().enumerate() {
            let height = found.get(k + 1).map(|n| (n.2 - floor) * self.mm).filter(|h| *h >= 1.0).unwrap_or(3000.0);
            let free = (1..=found.len())
                .map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") })
                .find(|n| !n.is_empty() && self.d.level(n).is_none());
            if let Some(name) = free
                && self.d.add_level(Level::new(&name, floor * self.mm, height)).is_ok()
            {
                of.insert(*id, self.storeys.len());
                self.storeys.push(Storey { name, floor: *floor });
            }
        }
        // What is in a storey, then what is part of something in a storey.
        for r in step.all("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
            let a = step.args(*r);
            if let Some(at) = arg(&a, 5).id().and_then(|s| of.get(&s)) {
                self.on.extend(arg(&a, 4).ids().into_iter().map(|e| (e, *at)));
            }
        }
        for r in step.all("IFCRELAGGREGATES") {
            let a = step.args(*r);
            if let Some(at) = arg(&a, 4).id().and_then(|s| of.get(&s).or_else(|| self.on.get(&s)).copied()) {
                self.on.extend(arg(&a, 5).ids().into_iter().map(|e| (e, at)));
            }
        }
    }

    fn common(&self, layer: &str, storey: Option<usize>) -> Common {
        let level = storey.and_then(|s| self.storeys.get(s)).map_or("", |s| s.name.as_str());
        Common { layer: layer.into(), xdata: cadcraft_doc::with_level(&[], level), ..Default::default() }
    }

    fn scaled(&self, pts: &[Vec2]) -> Vec<Vec2> {
        let mut out: Vec<Vec2> = pts.iter().map(|p| *p * self.mm).collect();
        out.dedup_by(|a, b| a.dist(*b) < 0.5);
        while out.len() > 1 && out.first().zip(out.last()).is_some_and(|(a, b)| a.dist(*b) < 0.5) {
            out.pop();
        }
        out
    }

    fn read_walls(&mut self) -> HashMap<u64, Vec<Wall>> {
        let mut out = HashMap::new();
        for id in self.products(&WALLS) {
            let a = self.step().args(id);
            let pieces = self.body(&a);
            let storey = self.on.get(&id).copied();
            let (low, high) = pieces.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.low), r.1.max(p.high)));
            let made = traced(&pieces).and_then(|mut t| {
                let height = (high - low) * self.mm;
                let style = self.wall_style(id, &a, &mut t, height);
                Some((self.add_wall(style, &t, height, storey)?, t))
            });
            if let Some((handle, t)) = made {
                let floor = storey.and_then(|s| self.storeys.get(s)).map_or(0.0, |s| s.floor);
                self.left.lifted += usize::from(((low - floor) * self.mm).abs() > 50.0);
                let side = |(from, to, bulge): (Vec2, Vec2, f64)| Wall {
                    handle,
                    start: from,
                    along: (to - from).normalized(),
                    length: from.dist(to),
                    arc: cadcraft_doc::arc_centre(from, to, bulge).map(|c| (c, c.dist(from))),
                    turns: bulge.signum(),
                    half_mm: t.thick * self.mm / 2.0,
                    foot: low,
                    storey,
                };
                out.insert(id, t.sides().map(side).collect());
                continue;
            }
            self.left.walls += 1;
            for p in &pieces {
                self.add_outline(&p.outline, storey);
            }
        }
        out
    }

    /// What wall `id` is made of, its path turned so that its first layer is on the left, as in every wall of a drawing.
    fn wall_style(&mut self, id: u64, a: &[Val], t: &mut Traced, height: f64) -> WallStyle {
        let thickness = t.thick * self.mm;
        let same = |total: f64| (total - thickness).abs() <= (0.02 * thickness).max(1.0);
        let found = layers::of(self.step(), &self.links, id, self.mm).filter(|l| same(l.components.iter().map(|c| c.thickness).sum()));
        let mut style = self.one_layer(a, thickness, height);
        let Some(found) = found else {
            self.left.plain += 1;
            return style;
        };
        match found.from_y.and_then(|from_y| self.on_the_left(a, t).map(|left| left == from_y)) {
            Some(true) => {}
            // The other way round: a closed one keeps its first corner.
            Some(false) => {
                t.turn_round();
            }
            // The same seen from both sides needs none.
            None => self.left.sideless += usize::from(!found.components.iter().eq(found.components.iter().rev())),
        }
        style.components = found.components;
        // The whole style, hatches and studs included, when it is still the one we wrote.
        let own = WallParams::from_xdata(&self.links.own_data(self.step(), id)).map(|w| w.style);
        let layers = |s: &WallStyle| s.components.iter().map(|c| (c.name.clone(), (c.thickness * 10.0).round() as i64)).collect::<Vec<_>>();
        own.filter(|o| layers(o) == layers(&style)).unwrap_or(style)
    }

    /// What slab `id`, `thickness` mm thick, is made of, from the top down; `None` when the file does not say it or says another thickness.
    fn slab_layers(&self, id: u64, name: &str, thickness: f64) -> Option<WallStyle> {
        let found = layers::of(self.step(), &self.links, id, self.mm)?;
        let total: f64 = found.components.iter().map(|c| c.thickness).sum();
        if total <= 0.0 || (total - thickness).abs() > (0.02 * thickness).max(1.0) {
            return None;
        }
        let mut components = found.components;
        if found.from_below == Some(true) {
            components.reverse();
        }
        let name = found.name.map_or_else(|| short(name, 60), |n| short(&n, 60));
        let style = WallStyle { name, description: String::new(), components, default_height: 2500.0, glazed_above_mm: None };
        style.validate().is_ok().then_some(style)
    }

    /// Whether the y axis of a wall's placement is on the left of its path, looked at on the side the placement starts from.
    fn on_the_left(&self, a: &[Val], t: &Traced) -> Option<bool> {
        let frame = self.shapes.placed(arg(a, 5));
        let (o, y) = (frame.point([0.0; 3]), frame.y());
        let from = Vec2::new(o[0], o[1]);
        // The way a segment goes at its end nearest to the placement, and how far that is.
        let way = |(a, b, bulge): (Vec2, Vec2, f64)| {
            let end = if from.dist(a) <= from.dist(b) { a } else { b };
            let along = cadcraft_doc::arc_centre(a, b, bulge).map_or(b - a, |c| (end - c).perp() * bulge.signum());
            (from.dist(end), along.normalized())
        };
        let level = t.sides().map(way).filter(|(_, along)| along.dot(y).abs() < 0.1);
        level.min_by(|p, q| p.0.total_cmp(&q.0)).map(|(_, along)| along.perp().dot(y) > 0.0)
    }

    /// A style of one layer, named after the type of the wall.
    fn one_layer(&self, a: &[Val], thickness: f64, height: f64) -> WallStyle {
        // The type a wall is drawn from, else its thickness.
        let name = arg(a, 4).text().and_then(type_name).unwrap_or_else(|| format!("{thickness:.0} mm"));
        let layer = WallComponent {
            name: name.clone(),
            thickness,
            pattern: String::new(),
            pattern_scale: 1.0,
            pattern_angle: 0.0,
            color: Default::default(),
            priority: 1,
            function: Default::default(),
            returns_at_openings: false,
            studs: None,
            pieces: None,
            insulant: None,
            lambda: None,
            board: None,
        };
        WallStyle { name, description: String::new(), components: vec![layer], default_height: height, glazed_above_mm: None }
    }

    fn add_wall(&mut self, style: WallStyle, t: &Traced, height: f64, storey: Option<usize>) -> Option<Handle> {
        let p = WallParams {
            style,
            path: t.path.iter().map(|p| *p * self.mm).collect(),
            closed: t.closed,
            bulges: t.bulges.clone(),
            justification: cadcraft_doc::WallJustification::Center,
            height,
            units: WallUnits { mm_per_unit: 1.0, metric_patterns: true },
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        let common = self.common("0", storey);
        self.d.add_wall(&Space::Model, common, p).ok()
    }

    fn add_outline(&mut self, outline: &[Vec2], storey: Option<usize>) {
        let vertices: Vec<PolyVertex> = self.scaled(outline).into_iter().map(PolyVertex::new).collect();
        if vertices.len() >= 3 {
            self.d.ensure_layer(LEFT_LAYER);
            let common = self.common(LEFT_LAYER, storey);
            // The outline is a help to redraw the wall, already counted as left: one that can't be added changes nothing.
            let _ = self.d.add(
                &Space::Model,
                common,
                EntityKind::LwPolyline(LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false }),
            );
        }
    }

    /// The doors and windows, each in the hole it fills, and the large holes left empty.
    fn read_openings(&mut self, walls: &HashMap<u64, Vec<Wall>>) {
        let step = self.shapes.step;
        let related = |kind: &str| -> HashMap<u64, u64> {
            let pair = |r: &u64| {
                let a = step.args(*r);
                Some((arg(&a, 5).id()?, arg(&a, 4).id()?))
            };
            step.all(kind).iter().filter_map(pair).collect()
        };
        let (host, fills) = (related("IFCRELVOIDSELEMENT"), related("IFCRELFILLSELEMENT"));
        for id in self.products(&OPENINGS) {
            let placed = match fills.get(&id) {
                Some(hole) => {
                    host.get(hole).and_then(|w| self.side_round(*hole, walls.get(w)?.iter())).is_some_and(|w| self.add_opening(id, *hole, &w))
                }
                None => self
                    .side_round(id, walls.values().flatten().filter(|w| w.storey == self.on.get(&id).copied()))
                    .is_some_and(|w| self.add_opening(id, id, &w)),
            };
            self.left.openings += usize::from(!placed);
        }
        let filled: std::collections::HashSet<u64> = fills.values().copied().collect();
        let mut free: Vec<(&u64, &u64)> = host.iter().filter(|(h, _)| !filled.contains(h)).collect();
        free.sort();
        for (hole, wall) in free {
            let wall = walls.get(wall).and_then(|w| self.side_round(*hole, w.iter()));
            let placed = wall.is_some_and(|w| self.add_opening(*hole, *hole, &w));
            self.left.holes += usize::from(!placed);
        }
    }

    /// The straight wall, among these, that hole, door or window `id` stands in.
    fn side_round<'w>(&self, id: u64, sides: impl Iterator<Item = &'w Wall>) -> Option<Wall> {
        let pts: Vec<Vec2> = self.body(&self.step().args(id)).into_iter().flat_map(|p| p.outline).collect();
        let ((x0, x1), (y0, y1)) = (extent(&pts, Vec2::X), extent(&pts, Vec2::Y));
        let centre = Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        // Its middle is in the wall, wherever in its thickness.
        sides.filter_map(|w| w.beside(centre)).filter(|(off, w)| off * self.mm < w.half_mm + 1.0).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.handle.cmp(&b.1.handle))).map(|f| f.1)
    }

    /// Puts door or window `id` (or the hole itself) where `hole` cuts `wall`.
    fn add_opening(&mut self, id: u64, hole: u64, wall: &Wall) -> bool {
        let pieces = self.body(&self.step().args(hole));
        let pts: Vec<Vec2> = pieces.iter().flat_map(|p| p.outline.iter().copied()).collect();
        if pts.is_empty() {
            return false;
        }
        let from = wall.start.dot(wall.along);
        let (a, b) = extent(&pts, wall.along);
        // What goes past the end of the wall cuts nothing there.
        let (a, b) = ((a - from).max(0.0), (b - from).min(wall.length));
        let (low, high) = pieces.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.low), r.1.max(p.high)));
        let (width, height, sill) = ((b - a) * self.mm, (high - low) * self.mm, ((low - wall.foot) * self.mm).max(0.0));
        // A niche stops in the thickness of the wall.
        let (back, front) = extent(&pts, wall.along.perp());
        let through = (front - back) * self.mm >= 1.8 * wall.half_mm;
        let operation = self.links.door_operation(self.step(), id).and_then(|o| cadcraft_doc::door_of_ifc_operation(&o));
        let kind = match self.step().kind(id) {
            k if k.starts_with("IFCWINDOW") => OpeningKind::Window,
            k if k.starts_with("IFCDOOR") => operation.map_or(OpeningKind::Door, |o| o.0),
            _ if id == hole && width >= MIN_BAY_MM && height >= MIN_BAY_MM && through => OpeningKind::Bay,
            _ => return false,
        };
        let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
        // What a file says and a plan does not draw (fire rating, sill…) is only kept for the same object.
        let own = OpeningParams::from_xdata(&self.links.own_data(self.step(), id)).filter(|p| p.kind == kind);
        let unhinged = operation.is_none() && own.is_none();
        let (side, hand) = self.swing(id, wall, own.as_ref(), operation.and_then(|o| o.2));
        let base = own.unwrap_or_else(|| {
            let fire = self.links.property(self.step(), id, "FireRating");
            let thermal = self.opening_thermal(id, kind);
            OpeningParams {
                style: operation.map_or_else(Default::default, |o| o.1),
                fire_ei: fire.and_then(|v| fire_minutes(v.text()?)).filter(|_| kind != OpeningKind::Window && kind != OpeningKind::Bay),
                thermal,
                ..OpeningParams::new(kind, units)
            }
        });
        let p = OpeningParams {
            flip_side: side.unwrap_or(base.flip_side),
            flip_hand: hand.unwrap_or(base.flip_hand),
            units,
            width_mm: width,
            height_mm: height,
            sill_mm: sill,
            left_mm: wall.half_mm,
            right_mm: -wall.half_mm,
            ..base
        };
        if width < 50.0 || p.validate().is_err() || self.d.entity(wall.handle).is_none() {
            return false;
        }
        let at = (wall.start + wall.along * ((a + b) / 2.0)) * self.mm;
        let common = self.common("0", wall.storey);
        let made = self.d.add_opening(&Space::Model, common, &p, at, wall.along.y.atan2(wall.along.x)).is_ok();
        self.left.unhinged += usize::from(made && unhinged && kind == OpeningKind::Door);
        made
    }

    /// What the file says of the losses of a door or a window: its thermal transmittance, and the frame of a window when its material names one.
    fn opening_thermal(&self, id: u64, kind: OpeningKind) -> OpeningThermal {
        if kind == OpeningKind::Bay {
            return OpeningThermal::default();
        }
        let u = self.links.property(self.step(), id, "ThermalTransmittance").and_then(|v| v.num()).filter(|u| cadcraft_doc::OPENING_U.contains(u));
        let frame = (kind == OpeningKind::Window).then(|| self.links.material_names(self.step(), id).iter().find_map(|n| Frame::of_material(n)));
        OpeningThermal { u, frame: frame.flatten(), ..OpeningThermal::default() }
    }

    /// The side of `wall` the leaves of `id` open to and the end their hinges are at, when the file says it.
    fn swing(&self, id: u64, wall: &Wall, own: Option<&OpeningParams>, left: Option<bool>) -> (Option<bool>, Option<bool>) {
        let left = left.or(own.map(OpeningParams::hinged_left));
        let y = self.shapes.placed(arg(&self.step().args(id), 5)).y();
        let across = y.dot(wall.along.perp());
        let side = (across.abs() > 0.9 && self.step().kind(id) != "IFCOPENINGELEMENT").then_some(across < 0.0);
        (side, side.zip(left).map(|(side, left)| side == left))
    }

    fn read_slabs(&mut self) {
        for id in self.products(&SLABS) {
            let a = self.step().args(id);
            let storey = self.on.get(&id).copied();
            let floor = storey.and_then(|s| self.storeys.get(s)).map_or(0.0, |s| s.floor);
            let kind = match arg(&a, 8) {
                Val::Enum(k) if k == "ROOF" => SlabKind::Roof,
                Val::Enum(k) if k == "BASESLAB" => SlabKind::Foundation,
                _ => SlabKind::Floor,
            };
            let name = arg(&a, 2).text().and_then(type_name).unwrap_or_else(|| format!("#{id}"));
            let mut made = 0;
            // A piece that slopes without being a plate would be drawn thicker than it is.
            for p in self.body(&a).iter().filter(|p| p.upright || p.slope.is_some()) {
                let (outline, holes) = p.slope.as_ref().map_or((p.foot.as_ref().unwrap_or(&p.outline), &p.holes), |s| (&s.outline, &s.holes));
                let mut slab = SlabParams::new(&name, kind, self.scaled(outline), HvacUnits::of(&self.d));
                slab.holes = holes.iter().map(|h| self.scaled(h)).filter(|h| h.len() >= 3).collect();
                // Drawn as an outline: what stands on it stays readable.
                slab.pattern = String::new();
                slab.thickness_mm = (p.high - p.low) * self.mm;
                slab.elevation_mm = (p.high - floor) * self.mm;
                if let Some(s) = &p.slope {
                    slab.thickness_mm = s.thick * self.mm;
                    slab.elevation_mm = (s.top - floor) * self.mm;
                    slab.slope_pct = ((s.fall * 1000.0).round() / 10.0).min(cadcraft_doc::MAX_SLAB_SLOPE_PCT);
                    slab.slope_direction_deg = s.toward.angle().to_degrees();
                }
                slab.style = self.slab_layers(id, &name, slab.thickness_mm);
                let common = self.common("0", storey);
                made += usize::from(self.d.add_slab(&Space::Model, common, slab).is_ok());
            }
            self.left.slabs += usize::from(made == 0);
        }
    }

    /// Shows the lowest level that has walls (anything, in a file without walls) at the datum or above, so that the storeys are not read one over the other.
    fn show_lowest(&mut self) {
        let mut walls: BTreeMap<usize, usize> = BTreeMap::new();
        let walled = self.d.model.iter().any(|e| cadcraft_doc::wall_of(e).is_some());
        for e in self.d.model.iter().filter(|e| !walled || cadcraft_doc::wall_of(e).is_some()) {
            let level = cadcraft_doc::level_of(e);
            if let Some(k) = self.storeys.iter().position(|s| Some(&s.name) == level.as_ref()) {
                *walls.entry(k).or_default() += 1;
            }
        }
        let above = walls.keys().find(|k| self.storeys.get(**k).is_some_and(|s| s.floor * self.mm > -500.0));
        if let Some(s) = above.or(walls.keys().next_back()).and_then(|k| self.storeys.get(*k)) {
            self.d.level_view.current.clone_from(&s.name);
            self.d.level_view.others = OtherLevels::Hide;
        }
    }

    fn write_notes(&mut self) {
        let count = |f: &dyn Fn(&cadcraft_doc::Entity) -> bool| self.d.model.iter().filter(|e| f(e)).count();
        let made = (
            count(&|e| cadcraft_doc::wall_of(e).is_some()),
            count(&|e| cadcraft_doc::opening_of(e).is_some()),
            count(&|e| cadcraft_doc::space_of(e).is_some()),
            count(&|e| cadcraft_doc::slab_of(e).is_some()),
        );
        let mut notes = vec![format!(
            "IFC: {} levels, {} walls, {} doors and windows, {} rooms and {} slabs.",
            self.storeys.len(),
            made.0,
            made.1,
            made.2,
            made.3
        )];
        let l = &self.left;
        if l.walls + l.openings + l.rooms + l.slabs > 0 {
            notes.push(format!(
                "IFC: not read as objects: {} walls, {} doors and windows, {} rooms and {} slabs.",
                l.walls, l.openings, l.rooms, l.slabs
            ));
        }
        if self.made_members > 0 {
            notes.push(format!("IFC: {} columns and beams.", self.made_members));
        }
        if l.members > 0 {
            notes.push(format!("IFC: {} columns and beams are only outlines: they slope, or their section is not in the library.", l.members));
        }
        if l.unhinged > 0 {
            notes.push(format!("IFC: {} doors do not say how they open: check their hinges.", l.unhinged));
        }
        if l.lifted > 0 {
            notes.push(format!("IFC: {} walls do not start at the floor of their level: they are drawn from it.", l.lifted));
        }
        if l.holes > 0 {
            notes.push(format!("IFC: {} empty holes of the walls are not read (niches, holes for ducts and pipes).", l.holes));
        }
        if l.storeys > 0 {
            notes.push(format!("IFC: {} levels are left out, a drawing has at most {}.", l.storeys, cadcraft_doc::MAX_LEVELS));
        }
        if self.storeys.len() > 1 && !self.d.level_view.current.is_empty() {
            notes.push(format!("IFC: only the level {} is shown; choose another in the Architecture palette, Levels.", self.d.level_view.current));
        }
        let step = self.shapes.step;
        let others = step.kinds().filter(|(k, _)| !is_building(k)).flat_map(|(_, ids)| ids);
        let others = others.filter(|id| !self.read_others.contains(id) && !self.outlined.contains(id) && self.is_product(**id)).count();
        let networks = self.read_others.len().saturating_sub(self.forms.placed);
        if networks > 0 {
            notes.push(format!("IFC: {networks} objects of the networks and equipment."));
        }
        if self.forms.placed > 0 {
            notes.push(format!("IFC: {} objects (furniture, fixtures, equipment, stairs…) are blocks with their true shape.", self.forms.placed));
        }
        if self.forms.boxed > 0 {
            notes.push(format!("IFC: {} of these shapes are simplified: curved surfaces, or too many faces.", self.forms.boxed));
        }
        if others > 0 {
            notes.push(format!("IFC: {others} other objects have no shape that can be read."));
        }
        if l.plain > 0 {
            notes.push(format!("IFC: {} walls have one layer, the file saying none that fit them: give their layers for their U to be worked out.", l.plain));
        }
        if l.runs > 0 {
            notes.push(format!("IFC: {} ducts and pipes are only outlines: they bend, or what they are or carry is not known.", l.runs));
        }
        if l.risers > 0 {
            notes.push(format!("IFC: {} vertical ducts and pipes are only outlines: they go through no floor.", l.risers));
        }
        if l.units > 0 {
            notes.push(format!("IFC: {} units and fixtures are only outlines: place them again from the catalogue.", l.units));
        }
        if l.airless > 0 {
            notes.push(format!("IFC: {} ducts and terminals do not say their air: they are taken as supply air.", l.airless));
        }
        if l.sizeless > 0 {
            notes.push(format!("IFC: {} pipes are of no size of steel: they are taken as copper, check them.", l.sizeless));
        }
        if l.flowless > 0 {
            notes.push(format!("IFC: {} terminals do not say their flow: it is supposed at 2.5 m/s in their neck, check it.", l.flowless));
        }
        if l.no_use > 0 {
            notes.push(format!("IFC: the use of {} rooms is not known: they are taken as offices with nobody in them, check them.", l.no_use));
        }
        if l.odd_needs > 0 {
            notes.push(format!("IFC: {} rooms have a temperature, a flow or a number of people that cannot be used: it is left out.", l.odd_needs));
        }
        if l.sideless > 0 {
            notes.push(format!("IFC: {} walls do not say which side their layers start from: check their outer side.", l.sideless));
        }
        self.d.read_notes = notes;
    }
}
