//! IFC export: the drawing's building objects written as an IFC4 file (ISO 16739-1, STEP physical file, the schema `IFC4`), for the programs of the BIM
//! family to open and check. What is written: the walls (one extruded footprint per straight piece of their centre line, arcs as short pieces), the
//! slabs (with their holes), the columns and beams, the doors and windows, the spaces, the ducts, the pipes, the cables, the air handling units, the
//! equipment, the air terminals, the furniture, the sanitary fixtures, the electrical devices and the photovoltaic fields (a solar device of one tilted plate per module; the
//! inverters as transformers of the inverter type), the pipework parts, the control devices, the heated floors, the stairs, railings, curtain walls,
//! ceilings and roofs, each a swept solid (an extruded outline, or a profile
//! along a run) in millimetres, with a property set that says its layer and its handle. They sit on one building storey of one building on one site.
//!
//! What is not: the junctions of walls (each piece is written as it is, overlapping at the corners), the slopes of ducts and pipes, the fittings
//! between runs. The file is written from the public description of the schema; it was not checked by a viewer, and says so in its header.
//!
//! The entity numbers, the coordinates and the identifiers are made from the drawing alone: the same drawing gives the same file.

mod others;

use std::fmt::Write as _;

use cadcraft_geom::{Vec2, Vec3};

use crate::ventilation::{
    AccessoryKind, DeviceKind, HvacUnits, ahu_of, air_terminal_of, device_of, equipment_of, furniture_of, pv_array_of, sanitary_of, slab_of,
    space_of, struct_of,
};
use crate::{Drawing, EntityKind, Handle, OpeningKind, OpeningParams, Result, level_of, opening_of, wall_of};

/// The property that keeps the whole of a CADCraft object, for CADCraft to read it back as it was.
pub const IFC_DATA_PROPERTY: &str = "CADCraftData";
/// The property that keeps the scale of a mirrored or stretched object: "x y".
pub const IFC_SCALE_PROPERTY: &str = "CADCraftScale";
/// The property of an element that is a part of an object written beside it: what it is a part of. It is not read back by itself.
pub const IFC_PART_PROPERTY: &str = "CADCraftPart";
/// Most building elements one file holds.
const MAX_ELEMENTS: usize = 200_000;
/// The altitude a terminal or a run is given when nothing says where it is, mm (as a section puts it), and the height of a space, mm.
const DEFAULT_ALTITUDE_MM: f64 = 2500.0;
/// The height of a riser that does not say it, mm.
const DEFAULT_STOREY_MM: f64 = 3000.0;
const DEFAULT_SPACE_HEIGHT_MM: f64 = 2500.0;

/// The IFC alphabet of the 22-character identifiers.
const GUID_CHARS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// The 22-character IFC identifier made from 128 bits.
fn guid_of(bits: u128) -> String {
    let mut out = String::with_capacity(22);
    // The first character holds the two highest bits, the 21 others six bits each.
    out.push(char::from(GUID_CHARS.get(((bits >> 126) & 0x3) as usize).copied().unwrap_or(b'0')));
    for k in (0..21).rev() {
        out.push(char::from(GUID_CHARS.get(((bits >> (6 * k)) & 0x3f) as usize).copied().unwrap_or(b'0')));
    }
    out
}

/// A repeatable 128-bit number from a few words (two rounds of FNV-1a with different seeds).
fn bits_of(parts: &[&str], n: u64) -> u128 {
    let round = |seed: u64| {
        let mut h = seed;
        for p in parts.iter().map(|s| s.as_bytes()).chain(std::iter::once(&n.to_le_bytes()[..])) {
            for b in p {
                h ^= u64::from(*b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            h ^= 0xff;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    };
    (u128::from(round(0xcbf2_9ce4_8422_2325)) << 64) | u128::from(round(0x8422_2325_cbf2_9ce4))
}

/// `text` as a STEP string: in quotes, a quote doubled, what is not ASCII as `\X2\…\X0\` (UTF-16, four hex digits each).
fn step_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    let mut wide = false;
    let mut units = [0u16; 2];
    for c in text.chars().filter(|c| !c.is_control()) {
        if c.is_ascii() {
            if wide {
                out.push_str("\\X0\\");
                wide = false;
            }
            if c == '\'' {
                out.push('\'');
            }
            if c == '\\' {
                out.push('\\');
            }
            out.push(c);
        } else {
            if !wide {
                out.push_str("\\X2\\");
                wide = true;
            }
            for u in c.encode_utf16(&mut units) {
                let _ = write!(out, "{u:04X}");
            }
        }
    }
    if wide {
        out.push_str("\\X0\\");
    }
    out.push('\'');
    out
}

/// A real number as STEP writes it: always with a decimal point, never an exponent.
fn real(v: f64) -> String {
    if !v.is_finite() {
        return "0.".into();
    }
    let t = format!("{v:.4}");
    let t = t.trim_end_matches('0');
    let t = if t == "-0." { "0." } else { t };
    t.to_string()
}

/// The numbering of the entities and the text of the file.
struct Step {
    data: String,
    n: usize,
}

impl Step {
    fn add(&mut self, entity: String) -> usize {
        self.n += 1;
        let _ = writeln!(self.data, "#{}={entity};", self.n);
        self.n
    }

    fn list(ids: &[usize]) -> String {
        ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
    }

    fn point3(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(x), real(y), real(z)))
    }

    fn point2(&mut self, x: f64, y: f64) -> usize {
        self.add(format!("IFCCARTESIANPOINT(({},{}))", real(x), real(y)))
    }

    fn direction(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.add(format!("IFCDIRECTION(({},{},{}))", real(x), real(y), real(z)))
    }

    /// A placement at a point; with an axis (the local Z) and a reference direction (the local X) when they are given.
    fn axis3(&mut self, at: (f64, f64, f64), axis: Option<(f64, f64, f64)>, reference: Option<(f64, f64, f64)>) -> usize {
        let p = self.point3(at.0, at.1, at.2);
        let a = axis.map_or("$".to_string(), |d| format!("#{}", self.direction(d.0, d.1, d.2)));
        let r = reference.map_or("$".to_string(), |d| format!("#{}", self.direction(d.0, d.1, d.2)));
        self.add(format!("IFCAXIS2PLACEMENT3D(#{p},{a},{r})"))
    }

    /// An extruded outline: the polygon (millimetres, closed by this) from `z0` up by `height`, with holes when it has some.
    fn flow_unit(&mut self) -> usize {
        let metre = self.add("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)".into());
        let second = self.add("IFCSIUNIT(*,.TIMEUNIT.,$,.SECOND.)".into());
        let cube = self.add(format!("IFCDERIVEDUNITELEMENT(#{metre},3)"));
        let per = self.add(format!("IFCDERIVEDUNITELEMENT(#{second},-1)"));
        self.add(format!("IFCDERIVEDUNIT((#{cube},#{per}),.VOLUMETRICFLOWRATEUNIT.,$)"))
    }

    fn extruded_outline(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], z0: f64, height: f64) -> Option<usize> {
        let place = self.axis3((0.0, 0.0, z0), None, None);
        self.extruded(outline, holes, place, (0.0, 0.0, 1.0), height)
    }

    /// An outline of the plane of `place`, drawn out by `height` along `way`.
    fn extruded(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], place: usize, way: (f64, f64, f64), height: f64) -> Option<usize> {
        if outline.len() < 3 || !(height.is_finite() && height > 0.0) {
            return None;
        }
        let ring = |s: &mut Step, pts: &[Vec2]| {
            let mut ids: Vec<usize> = pts.iter().map(|p| s.point2(p.x, p.y)).collect();
            if let Some(first) = ids.first().copied() {
                ids.push(first);
            }
            s.add(format!("IFCPOLYLINE(({}))", Step::list(&ids)))
        };
        let outer = ring(self, outline);
        let profile = if holes.iter().any(|h| h.len() >= 3) {
            let inner: Vec<usize> = holes.iter().filter(|h| h.len() >= 3).map(|h| ring(self, h)).collect();
            self.add(format!("IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{outer},({}))", Step::list(&inner)))
        } else {
            self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{outer})"))
        };
        let up = self.direction(way.0, way.1, way.2);
        Some(self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{place},#{up},{})", real(height))))
    }

    /// A plate anywhere in space: its outer face, going round anticlockwise as it is seen, and `thick` behind it.
    fn plate_in_space(&mut self, outline: &[Vec3], holes: &[Vec<Vec3>], thick: f64) -> Option<usize> {
        let start = *outline.first()?;
        let turns = outline.iter().zip(outline.iter().cycle().skip(1)).fold(Vec3::ZERO, |n, (a, b)| n + (*a - start).cross(*b - start));
        let x = outline.iter().map(|p| *p - start).find(|d| d.len() > 1.0)?.normalized();
        if turns.len() < 1.0 {
            return None;
        }
        let normal = turns.normalized();
        let y = normal.cross(x);
        let flat = |ring: &[Vec3]| -> Vec<Vec2> { ring.iter().map(|p| Vec2::new((*p - start).dot(x), (*p - start).dot(y))).collect() };
        let holes: Vec<Vec<Vec2>> = holes.iter().map(|h| flat(h)).collect();
        let place = self.axis3((start.x, start.y, start.z), Some((normal.x, normal.y, normal.z)), Some((x.x, x.y, x.z)));
        self.extruded(&flat(outline), &holes, place, (0.0, 0.0, -1.0), thick)
    }

    /// A plate of the outline seen from above (millimetres), its highest point at `top`, falling by `fall` for a length of 1 toward the angle
    /// `way`; its sides are upright and it is `thick` along the vertical.
    fn sloping_outline(&mut self, outline: &[Vec2], holes: &[Vec<Vec2>], top: f64, thick: f64, (fall, way): (f64, f64)) -> Option<usize> {
        let toward = Vec2::from_angle(way);
        let start = outline.iter().map(|p| p.dot(toward)).fold(f64::MAX, f64::min);
        // Its lower face is drawn in its own plane, from the point of its highest edge on the line through the datum along the fall.
        let origin = toward * start;
        let stretch = fall.hypot(1.0);
        let side = Vec2::new(-toward.y, toward.x);
        let flat = |l: &[Vec2]| l.iter().map(|p| Vec2::new((*p - origin).dot(toward) * stretch, (*p - origin).dot(side))).collect::<Vec<_>>();
        let normal = (toward.x * fall / stretch, toward.y * fall / stretch, 1.0 / stretch);
        let along = (toward.x / stretch, toward.y / stretch, -fall / stretch);
        let position = self.axis3((origin.x, origin.y, top - thick), Some(normal), Some(along));
        // Straight up, in the axes of the plane.
        self.extruded(&flat(outline), &holes.iter().map(|h| flat(h)).collect::<Vec<_>>(), position, (-fall / stretch, 0.0, 1.0 / stretch), thick)
    }

    /// A flat plate: the parallelogram from corner `o` along `u` and `v` (millimetres, in space), `thick` thick on the side its normal points up to.
    fn plate(&mut self, o: [f64; 3], u: [f64; 3], v: [f64; 3], thick: f64) -> Option<usize> {
        let len = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        // The normal up: a mirrored field has its sides the other way round.
        let (u, v) = if cross(u, v)[2] < 0.0 { (v, u) } else { (u, v) };
        let n = cross(u, v);
        let (lu, lv, ln) = (len(u), len(v), len(n));
        if !(lu > 1.0 && lv > 1.0 && ln > 1e-9 && thick > 0.0 && ln.is_finite()) {
            return None;
        }
        let centre = self.point2(lu / 2.0, lv / 2.0);
        let at2 = self.add(format!("IFCAXIS2PLACEMENT2D(#{centre},$)"));
        let profile = self.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{at2},{},{})", real(lu), real(lv)));
        let place = self.axis3((o[0], o[1], o[2]), Some((n[0] / ln, n[1] / ln, n[2] / ln)), Some((u[0] / lu, u[1] / lu, u[2] / lu)));
        let up = self.direction(0.0, 0.0, 1.0);
        Some(self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{place},#{up},{})", real(thick))))
    }

    /// A profile along a run from `a` to `b` (millimetres, the centre of the section at height `z`): round, or `across` wide and `tall` high.
    /// An upright round shape, `wide` across, from `z` up by `tall`.
    fn post(&mut self, at: Vec2, wide: f64, z: f64, tall: f64) -> Vec<usize> {
        let ring: Vec<Vec2> = (0..24u8).map(|k| at + Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 24.0) * (wide / 2.0)).collect();
        self.extruded_outline(&ring, &[], z, tall).into_iter().collect()
    }

    /// A straight piece of steel or of timber from `a` to `b`, the height of its section along `up`.
    fn bar(&mut self, a: Vec3, b: Vec3, size: crate::FrameSection, up: Vec3) -> Option<usize> {
        if size.is_steel() {
            let (d, long) = ((b - a).normalized(), (b - a).len());
            let place = self.axis3((a.x, a.y, a.z), Some((d.x, d.y, d.z)), Some((up.x, up.y, up.z)));
            // The height of a section goes along the X of its place.
            let mut rings: Vec<Vec<Vec2>> = size.outline().iter().map(|r| r.iter().map(|q| Vec2::new(q.y, -q.x)).collect()).collect();
            let outline = rings.remove(0);
            return self.extruded(&outline, &rings, place, (0.0, 0.0, 1.0), long);
        }
        self.timber(a, b, (size.b, size.h), up)
    }

    /// A straight piece of timber from `a` to `b`, `wide` by `high`, its height along `up`.
    fn timber(&mut self, a: Vec3, b: Vec3, (wide, high): (f64, f64), up: Vec3) -> Option<usize> {
        let (d, long) = ((b - a).normalized(), (b - a).len());
        if !(long.is_finite() && long > 1.0 && wide > 0.0 && high > 0.0) {
            return None;
        }
        let origin = self.point2(0.0, 0.0);
        let at2 = self.add(format!("IFCAXIS2PLACEMENT2D(#{origin},$)"));
        let profile = self.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{at2},{},{})", real(high), real(wide)));
        let place = self.axis3((a.x, a.y, a.z), Some((d.x, d.y, d.z)), Some((up.x, up.y, up.z)));
        let along = self.direction(0.0, 0.0, 1.0);
        Some(self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{place},#{along},{})", real(long))))
    }

    fn run_solid(&mut self, a: Vec2, b: Vec2, z: f64, round: Option<f64>, rect: (f64, f64)) -> Option<usize> {
        self.sloped_solid((a, z), (b, z), round, rect)
    }

    /// A run laid along x in the axes of its block, standing when it goes straight up or down.
    fn laid_solid(&mut self, run: &LaidRun, round: Option<f64>, (wide, tall): (f64, f64)) -> Vec<usize> {
        let to = Vec2::X * run.long;
        if !run.upright {
            return self.sloped_solid((Vec2::ZERO, run.z), (to, run.z + run.rise), round, (wide, tall)).into_iter().collect();
        }
        let (c, low) = (to / 2.0, run.z - tall / 2.0 + run.rise.min(0.0));
        let ring = match round {
            Some(d) => (0..32).map(|k| c + Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 32.0) * (d / 2.0)).collect(),
            None => rectangle(c, 0.0, tall, wide),
        };
        self.extruded_outline(&ring, &[], low, run.rise.abs()).into_iter().collect()
    }

    /// A run whose ends are not at the same height.
    fn sloped_solid(&mut self, (a, za): (Vec2, f64), (b, zb): (Vec2, f64), round: Option<f64>, rect: (f64, f64)) -> Option<usize> {
        let plan = a.dist(b);
        let length = plan.hypot(zb - za);
        if !(length.is_finite() && plan > 1.0) {
            return None;
        }
        let d = (b - a) / length;
        let origin = self.point2(0.0, 0.0);
        let at2 = self.add(format!("IFCAXIS2PLACEMENT2D(#{origin},$)"));
        let profile = match round {
            Some(diameter) if diameter > 0.0 => self.add(format!("IFCCIRCLEPROFILEDEF(.AREA.,$,#{at2},{})", real(diameter / 2.0))),
            _ if rect.0 > 0.0 && rect.1 > 0.0 => {
                // The section's X is vertical, so its X dimension is the height and its Y the width.
                self.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{at2},{},{})", real(rect.1), real(rect.0)))
            }
            _ => return None,
        };
        let place = self.axis3((a.x, a.y, za), Some((d.x, d.y, (zb - za) / length)), Some((0.0, 0.0, 1.0)));
        let along = self.direction(0.0, 0.0, 1.0);
        Some(self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{place},#{along},{})", real(length))))
    }
}

/// A run of ducts, pipes or trunking, mm: its length in plan, the height of its middle at its start, how much it rises, and whether it stands.
struct LaidRun {
    long: f64,
    z: f64,
    rise: f64,
    upright: bool,
}

/// A rectangle `across` long (along `angle`) and `deep` wide, centred at `c`, as four corners.
fn rectangle(c: Vec2, angle: f64, across: f64, deep: f64) -> Vec<Vec2> {
    let (s, k) = angle.sin_cos();
    let at = |x: f64, y: f64| c + Vec2::new(x * k - y * s, x * s + y * k);
    let (hx, hy) = (across / 2.0, deep / 2.0);
    vec![at(-hx, -hy), at(hx, -hy), at(hx, hy), at(-hx, hy)]
}

/// The footprints of a wall in the drawing, one quadrilateral for each straight piece of its centre line, between the faces it has (drawing units).
pub(crate) fn wall_footprints(wall: &crate::WallParams, at: crate::Placement) -> Vec<Vec<Vec2>> {
    let path: Vec<Vec2> = wall.centreline().iter().map(|p| at.to_world(*p)).collect();
    let bounds = wall.boundaries();
    let (Some(&o0), Some(&o1)) = (bounds.first(), bounds.last()) else { return Vec::new() };
    // A mirrored wall has its left and its right turned round.
    let side = if at.scale.x * at.scale.y < 0.0 { -1.0 } else { 1.0 };
    let n = path.len();
    let pieces = if wall.closed { n } else { n.saturating_sub(1) };
    (0..pieces)
        .filter_map(|k| {
            let (a, b) = (*path.get(k)?, *path.get((k + 1) % n)?);
            let len = a.dist(b);
            if len <= 1e-9 {
                return None;
            }
            let d = (b - a) / len;
            let left = Vec2::new(-d.y, d.x) * side;
            Some(vec![a + left * o0, b + left * o0, b + left * o1, a + left * o1])
        })
        .collect()
}

/// The footprints of the wall an object is, in the drawing; none for anything else.
pub(crate) fn wall_quads(e: &crate::Entity) -> Vec<Vec<Vec2>> {
    wall_placed(e).map_or_else(Vec::new, |(w, at)| wall_footprints(&w, at))
}

/// The wall an object is, and where it stands.
fn wall_placed(e: &crate::Entity) -> Option<(crate::WallParams, crate::Placement)> {
    let EntityKind::Insert(i) = &e.kind else { return None };
    let place = crate::Placement {
        insert: Vec2::new(i.insert.x, i.insert.y),
        rotation: i.rotation,
        scale: Vec2::new(i.scale.x.signum(), i.scale.y.signum()),
    };
    Some((wall_of(e)?, place))
}

/// A straight piece of a wall an opening can be cut in (drawing units).
struct Host {
    wall: usize,
    storey: usize,
    quad: Vec<Vec2>,
}

impl Host {
    /// The middle of the wall's thickness across `at`, and that thickness; `None` when `at` is not in the piece.
    fn across(&self, at: Vec2, slack: f64) -> Option<(Vec2, f64)> {
        let [a, b, _, d] = self.quad.as_slice() else { return None };
        let (along, over) = (*b - *a, *d - *a);
        let (length, thick) = (along.len(), over.len());
        if !(length > 0.0 && thick > 0.0) {
            return None;
        }
        let (x, y) = ((at - *a).dot(along / length), (at - *a).dot(over / thick));
        let inside = x >= 0.0 && x <= length && y >= -slack && y <= thick + slack;
        inside.then(|| (*a + along * (x / length) + over / 2.0, thick))
    }
}

/// What the entities of one file are written with: the numbering, the shared placements and the body context.
struct Ctx {
    s: Step,
    mm: f64,
    world: usize,
    body: usize,
    storey_place: usize,
    /// The layer sets written, by their style.
    layers: Vec<(crate::WallStyle, usize)>,
    /// The undersides of the ducts that give no altitude.
    laid: std::collections::HashMap<Handle, f64>,
}

impl Ctx {
    /// A building element made of `solids`: the entity, its placement and its shape, and its property set (layer and handle). `tail` is what comes after the
    /// tag, `after` what some classes (doors, windows) have beyond it.
    fn element(&mut self, (class, tail, after): (&str, &str, &str), name: &str, h: Handle, layer: &str, solids: &[usize]) -> Option<usize> {
        if solids.is_empty() {
            return None;
        }
        let rep = self.s.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',({}))", self.body, Step::list(solids)));
        let shape = self.s.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
        let place = self.s.add(format!("IFCLOCALPLACEMENT(#{},#{})", self.storey_place, self.world));
        let id = guid_of(bits_of(&[class, name, layer], h.0));
        let e = self.s.add(format!("{class}('{id}',$,{},$,$,#{place},#{shape},$,{tail}{after})", step_text(name)));
        let layer_p = self.s.add(format!("IFCPROPERTYSINGLEVALUE('Layer',$,IFCLABEL({}),$)", step_text(layer)));
        let handle_p = self.s.add(format!("IFCPROPERTYSINGLEVALUE('Handle',$,IFCLABEL({}),$)", step_text(&h.hex())));
        self.property_set(e, "Pset_CADCRAFT", &[layer_p, handle_p], class, h);
        Some(e)
    }

    /// Puts `parts` (their class, name and solids) under element `whole` of object `h`.
    fn parts_of(&mut self, whole: usize, h: Handle, layer: &str, parts: &[((&str, &str), String, Vec<usize>)]) {
        let mut written = Vec::new();
        for ((class, tail), name, solids) in parts.iter().filter(|p| !p.2.is_empty()) {
            let rep = self.s.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',({}))", self.body, Step::list(solids)));
            let shape = self.s.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
            let place = self.s.add(format!("IFCLOCALPLACEMENT(#{},#{})", self.storey_place, self.world));
            let id = guid_of(bits_of(&[class, name, layer], h.0));
            let e = self.s.add(format!("{class}('{id}',$,{},$,$,#{place},#{shape},$,{tail})", step_text(name)));
            let part = self.s.add(format!("IFCPROPERTYSINGLEVALUE('{IFC_PART_PROPERTY}',$,IFCLABEL({}),$)", step_text(&h.hex())));
            self.property_set(e, "Pset_CADCRAFT", &[part], name, h);
            written.push(e);
        }
        if !written.is_empty() {
            let id = guid_of(bits_of(&["parts"], h.0));
            self.s.add(format!("IFCRELAGGREGATES('{id}',$,$,$,#{whole},({}))", Step::list(&written)));
        }
    }

    /// The property set `name` of element `e`; `key` tells it from the other sets of the object `h`.
    fn property_set(&mut self, e: usize, name: &str, values: &[usize], key: &str, h: Handle) {
        let pset = self.s.add(format!("IFCPROPERTYSET('{}',$,'{name}',$,({}))", guid_of(bits_of(&["pset", key], h.0)), Step::list(values)));
        self.s.add(format!("IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#{e}),#{pset})", guid_of(bits_of(&["rel", key], h.0))));
    }

    /// The whole of object `e`, beside its element.
    fn keep_data(&mut self, element: usize, e: &crate::Entity) {
        if let Ok(json) = serde_json::to_string(&e.common.xdata) {
            let data = self.s.add(format!("IFCPROPERTYSINGLEVALUE('{IFC_DATA_PROPERTY}',$,IFCTEXT({}),$)", step_text(&json)));
            let mut kept = vec![data];
            if let EntityKind::Insert(i) = &e.kind
                && (i.scale.x, i.scale.y) != (1.0, 1.0)
            {
                kept.push(self.s.add(format!("IFCPROPERTYSINGLEVALUE('{IFC_SCALE_PROPERTY}',$,IFCTEXT('{} {}'),$)", i.scale.x, i.scale.y)));
            }
            self.property_set(element, "CADCRAFT_Data", &kept, "data", e.handle);
        }
    }

    /// What `write` adds, in axes at `at` turned by `angle`: the place of the element is then that of its block.
    fn placed(&mut self, at: Vec2, angle: f64, write: impl FnOnce(&mut Ctx) -> Option<usize>) -> Option<usize> {
        let x = Vec2::from_angle(angle);
        let axis = self.s.axis3((at.x, at.y, 0.0), Some((0.0, 0.0, 1.0)), Some((x.x, x.y, 0.0)));
        let world = std::mem::replace(&mut self.world, axis);
        let element = write(self);
        self.world = world;
        element
    }

    /// What a room is for and what it needs, in the sets of properties made for it: its use and its occupants, its temperatures, its flow.
    fn room_needs(&mut self, room: usize, sp: &crate::SpaceParams, h: Handle) {
        let mut set = |name: &str, key: &str, values: Vec<(&str, String)>| {
            let values: Vec<usize> = values.into_iter().map(|(n, v)| self.s.add(format!("IFCPROPERTYSINGLEVALUE('{n}',$,{v},$)"))).collect();
            if !values.is_empty() {
                self.property_set(room, name, &values, key, h);
            }
        };
        let mut use_of = vec![("OccupancyType", format!("IFCLABEL({})", step_text(crate::name_of_room(sp.room))))];
        if sp.occupants > 0 {
            use_of.push(("OccupancyNumber", format!("IFCCOUNTMEASURE({})", sp.occupants)));
        }
        set("Pset_SpaceOccupancyRequirements", "use", use_of);
        let degrees = |t: f64| format!("IFCTHERMODYNAMICTEMPERATUREMEASURE({})", real(t));
        let o = &sp.options;
        let given = [("SpaceTemperatureWinterMin", o.winter_c), ("SpaceTemperatureSummerMax", o.summer_c)];
        set("Pset_SpaceThermalRequirements", "temperatures", given.into_iter().filter_map(|(n, t)| Some((n, degrees(t?)))).collect());
        // Fresh air for the people of a workplace, else what the room extracts.
        let name = if sp.room.per_occupant().is_some() { "VentilationAirFlowrate" } else { "ExhaustAirFlowrate" };
        let flow = sp.flow().ok().filter(|f| *f > 0.0).map(|f| (name, format!("IFCVOLUMETRICFLOWRATEMEASURE({:?})", f / 3600.0)));
        set("Pset_SpaceThermalDesign", "flow", flow.into_iter().collect());
    }

    /// An element standing on `feet` (millimetres, in the drawing), from `z` up by its height: its placement is at `a`, its x axis toward `b`.
    fn standing(
        &mut self,
        (class, name): (&str, &str),
        h: Handle,
        layer: &str,
        (a, b): (Vec2, Vec2),
        feet: &[Vec<Vec2>],
        (z, tall): (f64, f64),
    ) -> Option<usize> {
        let x = (b - a).normalized();
        let local = |p: &Vec2| Vec2::new((*p - a).dot(x), (*p - a).dot(x.perp()));
        let axis = self.s.axis3((a.x, a.y, 0.0), Some((0.0, 0.0, 1.0)), Some((x.x, x.y, 0.0)));
        let solids: Vec<usize> =
            feet.iter().filter_map(|f| self.s.extruded_outline(&f.iter().map(local).collect::<Vec<_>>(), &[], z, tall)).collect();
        let world = std::mem::replace(&mut self.world, axis);
        let element = self.element((class, "$", ""), name, h, layer, &solids);
        self.world = world;
        element
    }

    /// A column or a beam, the box round its section; the section itself is said in the common property set of its class.
    fn member(&mut self, i: &crate::Insert, st: &crate::ventilation::StructParams, h: Handle, layer: &str) -> Option<usize> {
        let sec = st.profile()?;
        let (mm, u) = (self.mm, |v: f64| st.units.to_units(v));
        let column = st.kind == crate::ventilation::StructKind::Column;
        let round = sec.concrete.is_some_and(|c| c.round);
        let foot: Vec<Vec2> = if column && round {
            (0..32u8).map(|k| Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 32.0) * u(sec.b_mm / 2.0)).collect()
        } else if column {
            let (hx, hy) = (u(sec.b_mm / 2.0), u(sec.h_mm / 2.0));
            vec![Vec2::new(-hx, -hy), Vec2::new(hx, -hy), Vec2::new(hx, hy), Vec2::new(-hx, hy)]
        } else {
            let (x0, x1, half) = (u(st.trim_start_mm), st.length - u(st.trim_end_mm), u(sec.b_mm / 2.0));
            vec![Vec2::new(x0, -half), Vec2::new(x1, -half), Vec2::new(x1, half), Vec2::new(x0, half)]
        };
        let foot: Vec<Vec2> = foot.iter().map(|p| world_point(i, *p) * mm).collect();
        let (class, set, tall) = if column { ("IFCCOLUMN", "Pset_ColumnCommon", st.height_mm) } else { ("IFCBEAM", "Pset_BeamCommon", sec.h_mm) };
        let ends = (world_point(i, Vec2::ZERO) * mm, world_point(i, Vec2::X) * mm);
        let e = if !column && st.rise_mm != 0.0 {
            // It slopes: the section is swept along its own axis, half its height over its underside.
            let mid = |x_mm: f64| st.low_at_mm(x_mm / st.length_mm()) + st.upright_mm() / 2.0;
            let (x0, x1) = (st.trim_start_mm, st.length_mm() - st.trim_end_mm);
            let at = |x: f64| world_point(i, Vec2::new(u(x), 0.0)) * mm;
            let solid = self.s.sloped_solid((at(x0), mid(x0)), (at(x1), mid(x1)), None, (sec.b_mm, sec.h_mm));
            self.element((class, "$", ""), &st.name, h, layer, solid.as_slice())?
        } else {
            self.standing((class, &st.name), h, layer, ends, &[foot], (st.elevation_mm, tall))?
        };
        let reference = self.s.add(format!("IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER({}),$)", step_text(&st.designation())));
        self.property_set(e, set, &[reference], "section", h);
        Some(e)
    }

    /// A wall: its placement starts with its path and goes along it, its y axis on its left, where its outer face is.
    fn wall(&mut self, w: &crate::WallParams, place: crate::Placement, h: Handle, layer: &str) -> Option<usize> {
        let feet = w.segment_outlines();
        let feet: Vec<Vec<Vec2>> = feet.iter().map(|f| f.iter().map(|p| place.to_world(*p) * self.mm).collect()).collect();
        let (a, b) = (feet.first()?.first()?, feet.first()?.get(1)?);
        let element = self.standing(("IFCWALL", &w.style.name), h, layer, (*a, *b), &feet, (0.0, w.height));
        if let Some(e) = element {
            let set = self.layer_set(&w.style);
            // From the outer face, which is on the x axis, inward; the other way in a mirror.
            let sense = if place.scale.x * place.scale.y < 0.0 { "POSITIVE" } else { "NEGATIVE" };
            let usage = self.s.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS2.,.{sense}.,0.,$)"));
            self.s.add(format!("IFCRELASSOCIATESMATERIAL('{}',$,$,$,(#{e}),#{usage})", guid_of(bits_of(&["material"], h.0))));
        }
        element
    }

    /// The layers of a style, from the outside in, written once.
    fn layer_set(&mut self, style: &crate::WallStyle) -> usize {
        if let Some((_, id)) = self.layers.iter().find(|(s, _)| s == style) {
            return *id;
        }
        let layers: Vec<usize> = style
            .components
            .iter()
            .map(|c| {
                let material = self.s.add(format!("IFCMATERIAL({},$,$)", step_text(&c.name)));
                let (air, category) = match c.function {
                    crate::ComponentFunction::Structure => (".F.", "'LoadBearing'"),
                    crate::ComponentFunction::Insulation => (".F.", "'Insulation'"),
                    crate::ComponentFunction::Finish => (".F.", "'Finish'"),
                    crate::ComponentFunction::Membrane => (".F.", "$"),
                    crate::ComponentFunction::AirGap => (".T.", "$"),
                };
                self.s.add(format!("IFCMATERIALLAYER(#{material},{},{air},$,$,{category},$)", real(c.thickness)))
            })
            .collect();
        let set = self.s.add(format!("IFCMATERIALLAYERSET(({}),{},$)", Step::list(&layers), step_text(&style.name)));
        self.layers.push((style.clone(), set));
        set
    }

    /// A door or a window: its placement starts at its left, its y axis the way its leaves open.
    fn door_or_window(&mut self, i: &crate::Insert, op: &OpeningParams, h: Handle, layer: &str) -> Option<usize> {
        // In a mirror, its side or its hinges change ends.
        let op = OpeningParams { flip_side: op.flip_side != (i.scale.y < 0.0), flip_hand: op.flip_hand != (i.scale.x < 0.0), ..op.clone() };
        let y = Vec2::from_angle(i.rotation).perp() * if op.flip_side { -1.0 } else { 1.0 };
        let x = -y.perp();
        let from = Vec2::new(i.insert.x, i.insert.y) * self.mm - x * (op.width_mm / 2.0);
        let axis = self.s.axis3((from.x, from.y, 0.0), Some((0.0, 0.0, 1.0)), Some((x.x, x.y, 0.0)));
        let solids = self.boxed(Vec2::new(op.width_mm / 2.0, 0.0), 0.0, op.width_mm, 150.0, op.sill_mm, op.height_mm);
        // Each takes its own optional attributes after the tag.
        let tail = format!("{},{}", real(op.height_mm), real(op.width_mm));
        let (class, name, after) = match op.kind {
            OpeningKind::Window => ("IFCWINDOW", "Window", ",$,$,$".to_string()),
            _ => ("IFCDOOR", "Door", format!(",$,.{}.,$", op.ifc_operation())),
        };
        let world = std::mem::replace(&mut self.world, axis);
        let element = self.element((class, &tail, &after), name, h, layer, &solids);
        self.world = world;
        element
    }

    /// The hole of the opening `e` in the wall it stands in, and what fills it: other programs cut the wall from it.
    fn cut(&mut self, e: &crate::Entity, element: Option<usize>, hosts: &[Host]) {
        let (EntityKind::Insert(i), Some(op)) = (&e.kind, opening_of(e)) else { return };
        let at = Vec2::new(i.insert.x, i.insert.y);
        let mm = self.mm;
        let found = hosts.iter().filter(|h| h.storey == self.storey_place).find_map(|h| Some((h.wall, h.across(at, 1.0 / mm)?)));
        let Some((wall, (middle, thick))) = found else { return };
        // A little deeper than the wall, so that nothing is left of its faces.
        let solids = self.boxed(middle * mm, i.rotation, op.width_mm, thick * mm + 20.0, op.sill_mm, op.height_mm);
        let filled = element.is_some();
        let Some(hole) = self.element(("IFCOPENINGELEMENT", ".OPENING.", ""), "Opening", e.handle, &e.common.layer, &solids) else { return };
        self.s.add(format!("IFCRELVOIDSELEMENT('{}',$,$,$,#{wall},#{hole})", guid_of(bits_of(&["voids"], e.handle.0))));
        if !filled {
            self.keep_data(hole, e);
        }
        if let Some(filling) = element {
            self.s.add(format!("IFCRELFILLSELEMENT('{}',$,$,$,#{hole},#{filling})", guid_of(bits_of(&["fills"], e.handle.0))));
        }
    }

    /// A box on the plan: `across` long along `angle` and `deep` wide, centred at `at` (millimetres), from `z0` up by `tall`.
    fn boxed(&mut self, at: Vec2, angle: f64, across: f64, deep: f64, z0: f64, tall: f64) -> Vec<usize> {
        self.s.extruded_outline(&rectangle(at, angle, across, deep), &[], z0, tall).into_iter().collect()
    }
}

impl Drawing {
    /// The drawing's building objects as an IFC4 file (see the module), `name` being the file's name as the header says it.
    pub fn to_ifc(&self, name: &str) -> Result<String> {
        let mut s = Step { data: String::new(), n: 0 };
        // The context and the units: millimetres, square metres, cubic metres, radians.
        let world = s.axis3((0.0, 0.0, 0.0), None, None);
        let context = s.add(format!("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{world},$)"));
        let body = s.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"));
        let units: Vec<usize> = [
            "IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)",
            "IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)",
            "IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)",
            "IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)",
            "IFCSIUNIT(*,.THERMODYNAMICTEMPERATUREUNIT.,$,.DEGREE_CELSIUS.)",
        ]
        .iter()
        .map(|u| s.add((*u).to_string()))
        .collect();
        // Flows in cubic metres per second.
        let units = [units, vec![s.flow_unit()]].concat();
        let assignment = s.add(format!("IFCUNITASSIGNMENT(({}))", Step::list(&units)));
        let stem = name.rsplit(['/', '\\']).next().unwrap_or(name).trim_end_matches(".ifc").to_string();
        let project =
            s.add(format!("IFCPROJECT('{}',$,{},$,$,$,$,(#{context}),#{assignment})", guid_of(bits_of(&["project", &stem], 0)), step_text(&stem)));
        let site_place = s.add(format!("IFCLOCALPLACEMENT($,#{world})"));
        let site = s.add(format!("IFCSITE('{}',$,'Site',$,$,#{site_place},$,$,.ELEMENT.,$,$,$,$,$)", guid_of(bits_of(&["site"], 0))));
        let building_place = s.add(format!("IFCLOCALPLACEMENT(#{site_place},#{world})"));
        let building = s.add(format!("IFCBUILDING('{}',$,'Building',$,$,#{building_place},$,$,.ELEMENT.,$,$,$)", guid_of(bits_of(&["building"], 0))));
        // One storey for each level, at the height of its floor; what stands on no level goes to a storey at 0.
        let on_no_level = |e: &crate::Entity| level_of(e).and_then(|n| self.level(&n)).is_none();
        let mut storeys: Vec<(usize, usize, Vec<usize>)> = Vec::new();
        let mut index_of: Vec<Option<usize>> = Vec::new();
        let new_storey = |s: &mut Step, name: &str, z: f64, key: u64| -> (usize, usize, Vec<usize>) {
            let axis = s.axis3((0.0, 0.0, z), None, None);
            let place = s.add(format!("IFCLOCALPLACEMENT(#{building_place},#{axis})"));
            let id = s.add(format!(
                "IFCBUILDINGSTOREY('{}',$,{},$,$,#{place},$,$,.ELEMENT.,{})",
                guid_of(bits_of(&["storey", name], key)),
                step_text(name),
                real(z)
            ));
            (id, place, Vec::new())
        };
        let default_storey = (self.levels.is_empty() || self.model.iter().any(|e| on_no_level(e))).then(|| {
            storeys.push(new_storey(&mut s, "Level 0", 0.0, 0));
            storeys.len() - 1
        });
        for (k, l) in self.levels.iter().enumerate() {
            storeys.push(new_storey(&mut s, &l.name, l.elevation_mm, k as u64 + 1));
            index_of.push(Some(storeys.len() - 1));
        }
        let ids: Vec<usize> = storeys.iter().map(|t| t.0).collect();
        for (k, (from, to)) in [(project, vec![site]), (site, vec![building]), (building, ids)].into_iter().enumerate() {
            s.add(format!("IFCRELAGGREGATES('{}',$,$,$,#{from},({}))", guid_of(bits_of(&["aggregates"], k as u64)), Step::list(&to)));
        }
        let mut cx = Ctx {
            s,
            mm: HvacUnits::of(self).mm_per_unit,
            world,
            body,
            storey_place: 0,
            layers: Vec::new(),
            laid: crate::ventilation::laid_ducts(self),
        };
        let mut count = 0usize;
        // The straight pieces of the walls, and the openings to cut in them: their object, its element and its place.
        let mut hosts: Vec<Host> = Vec::new();
        let mut cuts: Vec<(&crate::Entity, Option<usize>, usize)> = Vec::new();
        for e in self.model.iter() {
            if count >= MAX_ELEMENTS {
                break;
            }
            let at = match level_of(e).and_then(|n| self.levels.iter().position(|l| l.name.eq_ignore_ascii_case(&n))) {
                Some(i) => index_of.get(i).copied().flatten(),
                None => default_storey,
            };
            let Some(at) = at.or(default_storey) else { continue };
            cx.storey_place = storeys[at].1;
            let element = self.ifc_element(&mut cx, e);
            if opening_of(e).is_some() {
                cuts.push((e, element, cx.storey_place));
            }
            if let Some(id) = element {
                cx.keep_data(id, e);
                if let Some((w, place)) = wall_placed(e) {
                    hosts.extend(wall_footprints(&w, place).into_iter().map(|quad| Host { wall: id, storey: cx.storey_place, quad }));
                }
                storeys[at].2.push(id);
                count += 1;
            }
        }
        for (e, element, storey) in cuts {
            cx.storey_place = storey;
            cx.cut(e, element, &hosts);
        }
        for (k, (storey, _, elements)) in storeys.iter().enumerate() {
            if !elements.is_empty() {
                cx.s.add(format!(
                    "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#{storey})",
                    guid_of(bits_of(&["contained"], k as u64)),
                    Step::list(elements)
                ));
            }
        }
        let mut out = String::with_capacity(cx.s.data.len() + 512);
        out.push_str("ISO-10303-21;\nHEADER;\n");
        out.push_str(
            "FILE_DESCRIPTION(('ViewDefinition [CoordinationView]','Written from a description of the schema, not checked by a viewer'),'2;1');\n",
        );
        let _ = writeln!(out, "FILE_NAME({},'2000-01-01T00:00:00',('CADCraft'),(''),'CADCraft','CADCraft','');", step_text(name));
        out.push_str("FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n");
        out.push_str(&cx.s.data);
        out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        Ok(out)
    }

    /// The IFC element an object of the drawing is, written to `cx`: its entity, when it is one the export knows.
    fn ifc_element(&self, cx: &mut Ctx, e: &crate::Entity) -> Option<usize> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let (h, layer, mm) = (e.handle, e.common.layer.as_str(), cx.mm);
        let (at, rot) = (Vec2::new(i.insert.x, i.insert.y) * mm, i.rotation);
        if let Some((w, place)) = wall_placed(e) {
            cx.wall(&w, place, h, layer)
        } else if let Some(sl) = slab_of(e) {
            let world_pts = |pts: &[Vec2]| -> Vec<Vec2> { pts.iter().map(|p| world_point(i, *p) * mm).collect() };
            let holes: Vec<Vec<Vec2>> = sl.holes.iter().map(|hole| world_pts(hole)).collect();
            let (outline, top) = (world_pts(&sl.edge_outline()), sl.edge_elevation_mm());
            let solid = if sl.slope_pct > 0.0 {
                cx.s.sloping_outline(&outline, &holes, top, sl.thickness_mm, (sl.slope_pct / 100.0, sl.slope_direction_deg.to_radians()))
            } else {
                cx.s.extruded_outline(&outline, &holes, sl.elevation_mm - sl.thickness_mm, sl.thickness_mm)
            };
            let solids: Vec<usize> = solid.into_iter().collect();
            let kind = match sl.kind {
                crate::SlabKind::Floor => ".FLOOR.",
                crate::SlabKind::Roof => ".ROOF.",
                crate::SlabKind::Foundation => ".BASESLAB.",
            };
            let element = cx.element(("IFCSLAB", kind, ""), &sl.name, h, layer, &solids);
            if let (Some(e), Some(style)) = (element, &sl.style) {
                // From the top of the slab down.
                let set = cx.layer_set(style);
                let usage = cx.s.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS3.,.NEGATIVE.,{},$)", real(sl.elevation_mm)));
                cx.s.add(format!("IFCRELASSOCIATESMATERIAL('{}',$,$,$,(#{e}),#{usage})", guid_of(bits_of(&["material"], h.0))));
            }
            element
        } else if let Some(st) = struct_of(e) {
            cx.member(i, &st, h, layer)
        } else if let Some(f) = pv_array_of(e) {
            // One solar device for the field, a plate for each module where it stands, at its slope.
            let solids: Vec<usize> = f
                .modules()
                .iter()
                .filter_map(|m| {
                    let c: Vec<[f64; 3]> = (0..4)
                        .map(|k| {
                            let p = world_point(i, m.corners[k]) * mm;
                            [p.x, p.y, m.heights_mm[k]]
                        })
                        .collect();
                    let d = |a: [f64; 3], b: [f64; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    cx.s.plate(c[0], d(c[0], c[1]), d(c[0], c[3]), f.module.thickness_mm)
                })
                .collect();
            cx.element(("IFCSOLARDEVICE", ".SOLARPANEL.", ""), &f.name, h, layer, &solids)
        } else if let Some(op) = opening_of(e) {
            if op.kind == OpeningKind::Bay {
                // A hole in the wall and nothing in it.
                return None;
            }
            let e = cx.door_or_window(i, &op, h, layer);
            if let Some(e) = e {
                let mut said = Vec::new();
                if op.fire_ei.is_some() {
                    said.push(cx.s.add(format!("IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL({}),$)", step_text(&op.fire_text()))));
                }
                let heat = self.heat_load.opening_heat(&self.heat_load.coefficients(), &op);
                if heat.own.is_some() {
                    said.push(
                        cx.s.add(format!("IFCPROPERTYSINGLEVALUE('ThermalTransmittance',$,IFCTHERMALTRANSMITTANCEMEASURE({}),$)", real(heat.u))),
                    );
                }
                if !said.is_empty() {
                    cx.property_set(e, if op.is_door() { "Pset_DoorCommon" } else { "Pset_WindowCommon" }, &said, "fire", h);
                }
                // The frame of what is glazed; a solid door says its kind.
                let solid = op.thermal.door.filter(|_| !heat.glazed).map(crate::DoorKind::describe);
                if let Some(name) = solid.or(op.thermal.frame.filter(|_| heat.glazed).map(crate::Frame::material)) {
                    let material = cx.s.add(format!("IFCMATERIAL({},$,$)", step_text(name)));
                    cx.s.add(format!("IFCRELASSOCIATESMATERIAL('{}',$,$,$,(#{e}),#{material})", guid_of(bits_of(&["material"], h.0))));
                }
            }
            e
        } else if let Some((p, a, b)) = self.duct_ends(h) {
            let (w, hgt) = match p.shape {
                crate::ventilation::DuctShape::Round => (p.diameter_mm, p.diameter_mm),
                crate::ventilation::DuctShape::Rectangular => (p.width_mm, p.height_mm),
            };
            let z = p.altitude_mm().or_else(|| cx.laid.get(&h).copied())? + hgt / 2.0;
            let round = (p.shape == crate::ventilation::DuctShape::Round).then_some(p.diameter_mm);
            let laid = LaidRun { long: a.dist(b) * mm, z, rise: p.rise_mm(), upright: p.is_vertical() };
            cx.placed(a * mm, rot, |cx| {
                let solids = cx.s.laid_solid(&laid, round, (w, hgt));
                cx.element(("IFCDUCTSEGMENT", "$", ""), &format!("Duct {}", p.size_label()), h, layer, &solids)
            })
        } else if let Some((p, a, b)) = self.pipe_ends(h) {
            let diameter = p.outer_diameter_mm() + 2.0 * p.insulation_mm;
            let z = p.level_mm.unwrap_or(DEFAULT_ALTITUDE_MM) + diameter / 2.0;
            let laid = LaidRun { long: a.dist(b) * mm, z, rise: p.rise_mm(), upright: p.is_vertical() };
            cx.placed(a * mm, rot, |cx| {
                let solids = cx.s.laid_solid(&laid, Some(diameter), (diameter, diameter));
                cx.element(("IFCPIPESEGMENT", "$", ""), p.service.name(), h, layer, &solids)
            })
        } else if let Some((p, a, b)) = self.cable_ends(h) {
            cx.placed(a * mm, rot, |cx| {
                let along = Vec2::X * (a.dist(b) * mm);
                let solids: Vec<usize> = cx.s.run_solid(Vec2::ZERO, along, DEFAULT_ALTITUDE_MM + 100.0, Some(20.0), (0.0, 0.0)).into_iter().collect();
                cx.element(("IFCCABLESEGMENT", "$", ""), &p.circuit, h, layer, &solids)
            })
        } else if space_of(e).is_some() {
            self.ifc_equipment(cx, e, h, layer, (at, rot))
        } else {
            cx.placed(at, rot, |cx| {
                self.ifc_networks(cx, e, h, layer)
                    .or_else(|| self.ifc_equipment(cx, e, h, layer, (Vec2::ZERO, 0.0)))
                    .or_else(|| self.ifc_others(cx, e, h, layer))
            })
        }
    }

    /// The risers, accessories and trunkings among the objects, in the axes of their block.
    fn ifc_networks(&self, cx: &mut Ctx, e: &crate::Entity, h: Handle, layer: &str) -> Option<usize> {
        let mm = cx.mm;
        let middle = |outline: &[Vec2]| cadcraft_geom::polygon_centroid(outline).or(outline.first().copied()).unwrap_or(Vec2::ZERO) * mm;
        if let Some(p) = crate::riser_of(e) {
            // A riser not sized yet is as wide as its shaft shows.
            let tall = p.height_mm.unwrap_or(DEFAULT_STOREY_MM);
            let solid = match p.section() {
                Some(crate::RiserSize::Rectangular { width_mm, height_mm }) => cx.boxed(middle(&p.outline), 0.0, width_mm, height_mm, 0.0, tall),
                Some(crate::RiserSize::Round { diameter_mm }) => cx.s.post(middle(&p.outline), diameter_mm, 0.0, tall),
                None => cx.s.extruded_outline(&p.outline.iter().map(|v| *v * mm).collect::<Vec<_>>(), &[], 0.0, tall).into_iter().collect(),
            };
            cx.element(("IFCDUCTSEGMENT", "$", ""), &p.name, h, layer, &solid)
        } else if let Some(p) = crate::pipe_riser_of(e) {
            let tall = p.height_mm.unwrap_or(DEFAULT_STOREY_MM);
            let mut at = middle(&p.outline);
            let mut solids = Vec::new();
            for l in &p.lines {
                let wide = l.dn_mm + 2.0 * l.insulation_mm;
                solids.extend(cx.s.post(at, wide, 0.0, tall));
                at.x += wide + 50.0;
            }
            cx.element(("IFCPIPESEGMENT", "$", ""), &p.name, h, layer, &solids)
        } else if let Some(p) = crate::accessory_of(e) {
            let class = match p.kind {
                AccessoryKind::Damper => ("IFCDAMPER", ".BALANCINGDAMPER."),
                AccessoryKind::FireDamper => ("IFCDAMPER", ".FIREDAMPER."),
                AccessoryKind::MotorDamper => ("IFCDAMPER", ".CONTROLDAMPER."),
                AccessoryKind::Silencer => ("IFCDUCTSILENCER", "$"),
                AccessoryKind::FlexConnector => ("IFCDUCTFITTING", ".CONNECTOR."),
                AccessoryKind::Hood => ("IFCAIRTERMINAL", "$"),
                AccessoryKind::VavBox => ("IFCAIRTERMINALBOX", ".VARIABLEFLOWPRESSUREDEPENDANT."),
                AccessoryKind::ConstantFlow => ("IFCAIRTERMINALBOX", ".CONSTANTFLOW."),
            };
            let z = p.bottom_mm.unwrap_or(DEFAULT_ALTITUDE_MM);
            // A hood is drawn from its origin outwards, the others about it.
            let at = if p.kind == AccessoryKind::Hood { Vec2::X * (p.length_mm / 2.0) } else { Vec2::ZERO };
            let solids = cx.boxed(at, 0.0, p.length_mm, p.diameter_mm, z, p.height_mm.unwrap_or(p.diameter_mm));
            cx.element((class.0, class.1, ""), &format!("{} {}", p.kind.name(), p.size_text()), h, layer, &solids)
        } else if let Some(p) = crate::trunking_of(e) {
            let z = p.level_mm.unwrap_or(0.0);
            let solids = match p.rise_mm {
                // Its back is on its point, as its symbol shows it.
                Some(rise) => cx.boxed(Vec2::Y * (p.height_mm / 2.0), 0.0, p.width_mm, p.height_mm, z + rise.min(0.0), rise.abs()),
                None if p.end_level_mm.is_some() => {
                    let laid = LaidRun { long: p.length * mm, z: z + p.height_mm / 2.0, rise: p.slope_rise_mm(), upright: false };
                    cx.s.laid_solid(&laid, None, (p.width_mm, p.height_mm))
                }
                None => cx.boxed(Vec2::X * (p.length * mm / 2.0), 0.0, p.length * mm, p.width_mm, z, p.height_mm),
            };
            cx.element(("IFCCABLECARRIERSEGMENT", ".CABLETRUNKINGSEGMENT.", ""), "Trunking", h, layer, &solids)
        } else {
            None
        }
    }

    /// The equipment, units, terminals, furniture, fixtures, devices and spaces among the objects.
    fn ifc_equipment(&self, cx: &mut Ctx, e: &crate::Entity, h: Handle, layer: &str, (at, rot): (Vec2, f64)) -> Option<usize> {
        if let Some(q) = equipment_of(e) {
            let solids = cx.boxed(at, rot, q.length_mm, q.width_mm, q.bottom_mm.unwrap_or(0.0), q.height_mm);
            cx.element((if q.kind.is_rack() { "IFCBUILDINGELEMENTPROXY" } else { "IFCUNITARYEQUIPMENT" }, "$", ""), &q.name, h, layer, &solids)
        } else if let Some(a) = ahu_of(e) {
            let solids = cx.boxed(at, rot, a.width_mm, a.depth_mm, a.bottom_mm.unwrap_or(0.0), a.height_mm.unwrap_or(1000.0));
            cx.element(("IFCUNITARYEQUIPMENT", "$", ""), &a.name, h, layer, &solids)
        } else if let Some(t) = air_terminal_of(e) {
            let (w, deep, tall) = t.box_mm();
            let solids = cx.boxed(at, rot, w, deep, t.bottom_mm.unwrap_or(DEFAULT_ALTITUDE_MM), tall);
            cx.element(("IFCAIRTERMINAL", "$", ""), &t.model.name, h, layer, &solids)
        } else if let Some(f) = furniture_of(e) {
            let solids = cx.boxed(at, rot, f.width_mm, f.depth_mm, f.bottom_mm.unwrap_or(0.0), f.height_mm);
            cx.element(("IFCFURNITURE", "$", ""), &f.name, h, layer, &solids)
        } else if let Some(f) = sanitary_of(e) {
            let solids = cx.boxed(at, rot, f.width_mm, f.depth_mm, f.bottom_mm.unwrap_or(0.0), 800.0);
            cx.element(("IFCSANITARYTERMINAL", "$", ""), &f.name, h, layer, &solids)
        } else if let Some(dv) = device_of(e) {
            let (class, w, deep, tall) = if dv.kind.is_light() {
                ("IFCLIGHTFIXTURE", 200.0, 200.0, 50.0)
            } else if matches!(dv.kind, crate::ventilation::DeviceKind::Panel) {
                (
                    "IFCELECTRICDISTRIBUTIONBOARD",
                    dv.board_width_mm.unwrap_or(400.0),
                    dv.board_depth_mm.unwrap_or(150.0),
                    dv.board_height_mm.unwrap_or(600.0),
                )
            } else if dv.kind.default_box_mm().is_some() {
                // An inverter is a transformer from direct to alternating current (IfcTransformerTypeEnum INVERTER); a box of protections is a
                // distribution board; the other devices drawn as a box (batteries, meters, gateways) stay proxies with their true box.
                let (tall, w, deep) = dv.board_mm();
                let class = match dv.kind {
                    DeviceKind::StringInverter | DeviceKind::HybridInverter | DeviceKind::MicroInverter => ("IFCTRANSFORMER", ".INVERTER."),
                    DeviceKind::DcBox | DeviceKind::AcBox | DeviceKind::JunctionBox | DeviceKind::SurgeBox => ("IFCELECTRICDISTRIBUTIONBOARD", "$"),
                    DeviceKind::HoseReel => ("IFCFIRESUPPRESSIONTERMINAL", ".HOSEREEL."),
                    DeviceKind::FirePanel => ("IFCUNITARYCONTROLELEMENT", ".ALARMPANEL."),
                    _ => ("IFCBUILDINGELEMENTPROXY", "$"),
                };
                let solids = cx.boxed(at, rot, w, deep, dv.height_mm, tall);
                return cx.element((class.0, class.1, ""), &dv.name, h, layer, &solids);
            } else if dv.kind.is_fire()
                || matches!(
                    dv.kind,
                    DeviceKind::WifiAccessPoint
                        | DeviceKind::Camera
                        | DeviceKind::BadgeReader
                        | DeviceKind::Intercom
                        | DeviceKind::Extinguisher
                        | DeviceKind::Sprinkler
                )
            {
                let class = match dv.kind {
                    DeviceKind::SmokeDetector => ("IFCSENSOR", ".SMOKESENSOR."),
                    DeviceKind::HeatDetector => ("IFCSENSOR", ".HEATSENSOR."),
                    DeviceKind::ManualCallPoint => ("IFCALARM", ".MANUALPULLBOX."),
                    DeviceKind::Siren => ("IFCALARM", ".SIREN."),
                    DeviceKind::Camera => ("IFCAUDIOVISUALAPPLIANCE", ".CAMERA."),
                    DeviceKind::BadgeReader => ("IFCSENSOR", ".IDENTIFIERSENSOR."),
                    DeviceKind::WifiAccessPoint | DeviceKind::Intercom => ("IFCCOMMUNICATIONSAPPLIANCE", "$"),
                    DeviceKind::Extinguisher => ("IFCFIRESUPPRESSIONTERMINAL", "$"),
                    DeviceKind::Sprinkler => ("IFCFIRESUPPRESSIONTERMINAL", ".SPRINKLER."),
                    _ => ("IFCALARM", ".LIGHT."),
                };
                let solids = cx.boxed(at, rot, 100.0, 100.0, dv.height_mm, 100.0);
                return cx.element((class.0, class.1, ""), &dv.name, h, layer, &solids);
            } else {
                ("IFCOUTLET", 80.0, 80.0, 80.0)
            };
            let solids = cx.boxed(at, rot, w, deep, dv.height_mm, tall);
            cx.element((class, "$", ""), &dv.name, h, layer, &solids)
        } else if space_of(e).is_some() {
            let (sp, outline) = self.space_outline(h)?;
            let pts: Vec<Vec2> = outline.iter().map(|p| *p * cx.mm).collect();
            let solids: Vec<usize> =
                cx.s.extruded_outline(&pts, &[], 0.0, sp.options.ceiling_height_m.map_or(DEFAULT_SPACE_HEIGHT_MM, |m| m * 1000.0))
                    .into_iter()
                    .collect();
            if solids.is_empty() {
                return None;
            }
            // A space has no tag: its long name, its composition and its predefined type come where the others have theirs.
            let rep = cx.s.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',({}))", cx.body, Step::list(&solids)));
            let shape = cx.s.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
            let place = cx.s.add(format!("IFCLOCALPLACEMENT(#{},#{})", cx.storey_place, cx.world));
            let id = guid_of(bits_of(&["IFCSPACE", &sp.name], h.0));
            let room = cx.s.add(format!("IFCSPACE('{id}',$,{},$,$,#{place},#{shape},$,.ELEMENT.,$,0.)", step_text(&sp.name)));
            cx.room_needs(room, &sp, h);
            Some(room)
        } else {
            None
        }
    }
}

/// A point of a block reference's block in the drawing (the reference's position, turn and scale applied).
fn world_point(i: &crate::Insert, p: Vec2) -> Vec2 {
    let (s, c) = i.rotation.sin_cos();
    let (x, y) = (p.x * i.scale.x, p.y * i.scale.y);
    Vec2::new(i.insert.x + x * c - y * s, i.insert.y + x * s + y * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_has_22_characters_of_the_ifc_alphabet_and_is_repeatable() {
        let g = guid_of(bits_of(&["wall", "x"], 7));
        assert_eq!(g.len(), 22);
        assert!(g.bytes().all(|b| GUID_CHARS.contains(&b)), "{g}");
        assert_eq!(g, guid_of(bits_of(&["wall", "x"], 7)));
        assert_ne!(g, guid_of(bits_of(&["wall", "x"], 8)));
        // The first character holds two bits only: it is one of the first four.
        assert!(b"0123".contains(&g.as_bytes()[0]), "{g}");
        assert_eq!(guid_of(0).len(), 22);
        assert_eq!(guid_of(u128::MAX).len(), 22);
    }

    #[test]
    fn text_and_numbers_are_written_as_step_wants_them() {
        assert_eq!(step_text("Mur 'A'"), "'Mur ''A'''");
        assert_eq!(step_text("é"), "'\\X2\\00E9\\X0\\'");
        assert_eq!(step_text("a\\b"), "'a\\\\b'");
        assert_eq!(real(1000.0), "1000.");
        assert_eq!(real(-0.00001), "0.");
        assert_eq!(real(2.5), "2.5");
        assert_eq!(real(f64::NAN), "0.");
        assert!(!real(1.0e-9).contains('e'));
    }

    #[test]
    fn a_wall_is_written_between_its_faces_on_the_side_the_drawing_has_them() {
        let mut d = Drawing::new_metric();
        let style = crate::standard_wall_styles().into_iter().next().unwrap();
        let thick = style.thickness();
        let p = crate::WallParams {
            style,
            path: vec![Vec2::ZERO, Vec2::new(5000.0, 0.0)],
            closed: false,
            bulges: Vec::new(),
            justification: crate::WallJustification::Left,
            height: 2500.0,
            units: crate::WallUnits::default(),
            joints: Default::default(),
            start_free: false,
            end_free: false,
        };
        let h = d.add_wall(&crate::Space::Model, crate::Common::default(), p.clone()).unwrap();
        let wall = wall_of(d.entity(h).unwrap()).unwrap();
        let at = crate::Placement { insert: Vec2::ZERO, rotation: 0.0, scale: Vec2::new(1.0, 1.0) };
        let feet = wall_footprints(&wall, at);
        assert_eq!(feet.len(), 1);
        let ys: Vec<f64> = feet[0].iter().map(|q| q.y).collect();
        let (lo, hi) = (ys.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MIN, f64::max));
        // The drawing's lines of the wall span the same band across it.
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("a block reference") };
        let lines: Vec<f64> = d
            .block(&i.block)
            .unwrap()
            .entities
            .iter()
            .filter_map(|e| if let EntityKind::Line(l) = &e.kind { Some([l.a.y, l.b.y]) } else { None })
            .flatten()
            .collect();
        let (blo, bhi) = (lines.iter().cloned().fold(f64::MAX, f64::min), lines.iter().cloned().fold(f64::MIN, f64::max));
        assert!((lo - blo).abs() < 1e-6 && (hi - bhi).abs() < 1e-6, "{lo} {hi} against {blo} {bhi}");
        assert!((hi - lo - thick).abs() < 1e-6);
    }

    /// A field is one solar device with a tilted plate for each module, its nine attributes ending with the panel type; an inverter is a transformer
    /// of the inverter type.
    #[test]
    fn a_photovoltaic_field_is_a_solar_device_of_tilted_plates_and_its_inverter_a_transformer() {
        use crate::ventilation::{DeviceParams, PvArrayParams};
        let mut d = Drawing::new_metric();
        let field = PvArrayParams { rows: 2, columns: 3, tilt_deg: 30.0, ..PvArrayParams::default() };
        d.add_pv_array(&crate::Space::Model, crate::Common::default(), Vec2::ZERO, field).unwrap();
        let inv = DeviceParams::new(DeviceKind::StringInverter, "OND1", HvacUnits { mm_per_unit: 1.0 });
        d.add_device(&crate::Space::Model, crate::Common::default(), &inv, Vec2::new(-3000.0, 0.0), 0.0).unwrap();
        let f = d.to_ifc("pv.ifc").unwrap();
        let line = f.lines().find(|l| l.contains("IFCSOLARDEVICE(")).expect("a solar device");
        assert!(line.ends_with(",$,.SOLARPANEL.);"), "{line}");
        assert_eq!(line.matches(',').count(), 8, "nine attributes: {line}");
        assert_eq!(f.matches("IFCRECTANGLEPROFILEDEF(").count(), 6, "a plate for each module");
        // The plates are tilted: their normal is not straight up.
        assert!(f.lines().filter(|l| l.contains("IFCDIRECTION(")).any(|l| l.contains("0.5")), "a normal at 30 degrees");
        assert!(f.lines().any(|l| l.contains("IFCTRANSFORMER(") && l.ends_with(",$,.INVERTER.);")), "the inverter");
    }
}
