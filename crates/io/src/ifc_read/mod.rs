//! IFC (BIM) files read as a plan: the storeys as levels, the walls, the openings, the rooms and the slabs as CADCraft objects. Written from the public
//! schema (ISO 16739). What is not turned into an object is counted in the drawing's reading notes, never left out without a word.
//! What is read and what is not: `docs/fork/import-ifc.md`.

mod shape;
mod step;

use std::collections::{BTreeMap, HashMap};

use cadcraft_doc::{
    Common, Drawing, EntityKind, Handle, HvacUnits, Level, LwPolyline, OpeningKind, OpeningParams, OtherLevels, RoomUse, SlabKind, SlabParams, Space,
    SpaceParams, WallComponent, WallParams, WallStyle, WallUnits,
};
use cadcraft_geom::{PolyVertex, Vec2};

use self::shape::{Piece, Shapes, area, hull};
use self::step::{Step, Val};
use crate::{IoError, Result};

/// Most objects made from one file.
const MAX_OBJECTS: usize = 50_000;
/// How much of the box round it a straight wall fills: less, and it is not one (a bend, an arc, several walls in one).
const STRAIGHT_FILL: f64 = 0.8;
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

struct Storey {
    /// Its name among the drawing's levels.
    name: String,
    /// Its floor, in the units of the file.
    floor: f64,
}

/// A straight wall of the drawing, with what its openings need.
struct Wall {
    handle: Handle,
    start: Vec2,
    along: Vec2,
    length: f64,
    half_mm: f64,
    /// The height of its foot, in the units of the file.
    foot: f64,
    storey: Option<usize>,
}

#[derive(Default)]
struct Left {
    walls: usize,
    openings: usize,
    rooms: usize,
    slabs: usize,
}

struct Reader<'a> {
    shapes: Shapes<'a>,
    d: Drawing,
    mm: f64,
    storeys: Vec<Storey>,
    /// The storey each product stands on.
    on: HashMap<u64, usize>,
    left: Left,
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
    };
    r.read_storeys();
    // First, so that they are drawn under the rest.
    r.read_slabs();
    let walls = r.read_walls();
    r.read_openings(&walls);
    r.read_rooms();
    if step.exhausted() {
        return Err(IoError::Format("This IFC file refers to itself in circles.".into()));
    }
    if r.d.model.iter().next().is_none() {
        return Err(IoError::Format("No wall, room or slab could be read from this IFC file.".into()));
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

    fn read_walls(&mut self) -> HashMap<u64, Wall> {
        let mut out = HashMap::new();
        for id in self.products(&WALLS) {
            let a = self.step().args(id);
            let pieces = self.body(&a);
            let storey = self.on.get(&id).copied();
            let (low, high) = pieces.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.low), r.1.max(p.high)));
            // Several pieces make one wall when their whole is a straight one.
            let whole = match pieces.as_slice() {
                [one] => one.outline.clone(),
                all => hull(all.iter().flat_map(|p| p.outline.iter().copied()).collect()),
            };
            let made = straight(&whole).and_then(|(from, to, thick)| {
                let handle = self.add_wall(&a, (from * self.mm, to * self.mm), thick * self.mm, (high - low) * self.mm, storey)?;
                Some(Wall {
                    handle,
                    start: from,
                    along: (to - from).normalized(),
                    length: from.dist(to),
                    half_mm: thick * self.mm / 2.0,
                    foot: low,
                    storey,
                })
            });
            if let Some(w) = made {
                out.insert(id, w);
                continue;
            }
            self.left.walls += 1;
            for p in &pieces {
                self.add_outline(&p.outline, storey);
            }
        }
        out
    }

    fn add_wall(&mut self, a: &[Val], (from, to): (Vec2, Vec2), thickness: f64, height: f64, storey: Option<usize>) -> Option<Handle> {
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
        };
        let style = WallStyle { name, description: String::new(), components: vec![layer], default_height: height, glazed_above_mm: None };
        let p = WallParams {
            style,
            path: vec![from, to],
            closed: false,
            bulges: Vec::new(),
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

    /// The doors and windows, each in the hole it fills, and the holes left open down to the floor.
    fn read_openings(&mut self, walls: &HashMap<u64, Wall>) {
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
            let hole = fills.get(&id).copied();
            let wall = hole.and_then(|h| host.get(&h)).and_then(|w| walls.get(w));
            let placed = hole.zip(wall).is_some_and(|(h, w)| self.add_opening(id, h, w));
            self.left.openings += usize::from(!placed);
        }
        let filled: std::collections::HashSet<u64> = fills.values().copied().collect();
        let mut free: Vec<(&u64, &u64)> = host.iter().filter(|(h, _)| !filled.contains(h)).collect();
        free.sort();
        for (hole, wall) in free {
            // A niche, a hole for a pipe or a hole up in the wall is no way through: not an opening of the plan.
            if let Some(w) = walls.get(wall) {
                self.add_opening(*hole, *hole, w);
            }
        }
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
        let kind = match self.step().kind(id) {
            k if k.starts_with("IFCWINDOW") => OpeningKind::Window,
            k if k.starts_with("IFCDOOR") => {
                let double = self.step().args(id).iter().any(|v| matches!(v, Val::Enum(o) if o.starts_with("DOUBLE_DOOR")));
                if double { OpeningKind::DoubleDoor } else { OpeningKind::Door }
            }
            _ if id == hole && sill < 100.0 && width >= 500.0 && height >= 1500.0 => OpeningKind::Bay,
            _ => return false,
        };
        let units = WallUnits { mm_per_unit: 1.0, metric_patterns: true };
        let p = OpeningParams {
            width_mm: width,
            height_mm: height,
            sill_mm: sill,
            left_mm: wall.half_mm,
            right_mm: -wall.half_mm,
            ..OpeningParams::new(kind, units)
        };
        if width < 50.0 || p.validate().is_err() || self.d.entity(wall.handle).is_none() {
            return false;
        }
        let at = (wall.start + wall.along * ((a + b) / 2.0)) * self.mm;
        let common = self.common("0", wall.storey);
        self.d.add_opening(&Space::Model, common, &p, at, wall.along.y.atan2(wall.along.x)).is_ok()
    }

    fn read_rooms(&mut self) {
        for id in self.products(&["IFCSPACE"]) {
            let a = self.step().args(id);
            let pieces = self.body(&a);
            let known = pieces.iter().filter_map(|p| Some((p, p.foot.as_ref().or(p.upright.then_some(&p.outline))?)));
            let Some((p, outline)) = known.max_by(|a, b| area(a.1).total_cmp(&area(b.1))) else {
                self.left.rooms += 1;
                continue;
            };
            let (number, long) = (arg(&a, 2).text().unwrap_or(""), arg(&a, 7).text().unwrap_or(""));
            let name = short(&if number == long { number.to_string() } else { format!("{number} {long}") }, cadcraft_doc::MAX_HVAC_NAME_CHARS);
            let height_m = (p.high - p.low) * self.mm / 1000.0;
            let (low, high) = cadcraft_doc::CEILING_HEIGHT_RANGE_M;
            let options = cadcraft_doc::SpaceOptions { ceiling_height_m: Some(height_m).filter(|h| (low..=high).contains(h)), ..Default::default() };
            let room = SpaceParams {
                name: if name.is_empty() { format!("#{id}") } else { name },
                room: RoomUse::Office,
                occupants: 0,
                collective: true,
                flow_m3h: None,
                void_height_mm: None,
                outline: self.scaled(outline),
                label_height_mm: 200.0,
                label_at: None,
                options,
                units: HvacUnits::of(&self.d),
            };
            let common = self.common("0", self.on.get(&id).copied());
            self.left.rooms += usize::from(room.validate().is_err() || self.d.add_space(&Space::Model, common, room).is_err());
        }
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
            // A slope is not read: the slab would be drawn thicker than it is.
            for p in self.body(&a).iter().filter(|p| p.upright) {
                let mut slab = SlabParams::new(&name, kind, self.scaled(p.foot.as_ref().unwrap_or(&p.outline)), HvacUnits::of(&self.d));
                slab.holes = p.holes.iter().map(|h| self.scaled(h)).filter(|h| h.len() >= 3).collect();
                // Drawn as an outline: what stands on it stays readable.
                slab.pattern = String::new();
                slab.thickness_mm = (p.high - p.low) * self.mm;
                slab.elevation_mm = (p.high - floor) * self.mm;
                let common = self.common("0", storey);
                made += usize::from(self.d.add_slab(&Space::Model, common, slab).is_ok());
            }
            self.left.slabs += usize::from(made == 0);
        }
    }

    /// Shows the lowest level that has walls at the datum or above, so that the storeys are not read one over the other.
    fn show_lowest(&mut self) {
        let mut walls: BTreeMap<usize, usize> = BTreeMap::new();
        for e in self.d.model.iter().filter(|e| cadcraft_doc::wall_of(e).is_some()) {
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
        if self.storeys.len() > 1 && !self.d.level_view.current.is_empty() {
            notes.push(format!("IFC: only the level {} is shown; choose another in the Architecture palette, Levels.", self.d.level_view.current));
        }
        let step = self.shapes.step;
        // A product is what has a placement and a shape: its sixth and seventh arguments.
        let read =
            |k: &str| WALLS.contains(&k) || SLABS.contains(&k) || OPENINGS.contains(&k) || matches!(k, "IFCSPACE" | "IFCOPENINGELEMENT" | "IFCSITE");
        let others = step
            .kinds()
            .filter(|(k, _)| !read(k))
            .flat_map(|(_, ids)| ids)
            .filter(|id| {
                let a = step.args(**id);
                a.len() >= 7 && arg(&a, 5).id().is_some_and(|p| step.kind(p) == "IFCLOCALPLACEMENT") && arg(&a, 6).id().is_some()
            })
            .count();
        if others > 0 {
            notes.push(format!("IFC: {others} other objects (columns, stairs, furniture, equipment…) are not read."));
        }
        notes.push("IFC: check the use of each room, the way each door opens and the layers of the walls: they are not read.".into());
        self.d.read_notes = notes;
    }
}
