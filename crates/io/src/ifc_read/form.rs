//! The true shape of the products no CADCraft object is made of (fixtures, furniture, equipment, stairs…): polyface meshes in a block, placed where the
//! product stands. Products that repeat one shape share its block.

use std::collections::HashMap;
use std::sync::Arc;

use cadcraft_doc::{Block, Common, Entity, EntityKind, Insert, PolyfaceMesh, Space};
use cadcraft_geom::{Vec2, Vec3};

use super::shape::{Frame, P3, Shapes, cross, dot, unit};
use super::step::Val;
use super::{Reader, arg, short, type_name};

/// The most faces made from one file, and the most corners of one face: past them a shape is the box round it, and it is said.
const MAX_FACES: usize = 500_000;
const MAX_CORNERS: usize = 2_000;
/// The most vertices and faces of one mesh: what a DXF or DWG file counts.
const MESH_MAX: usize = 32_000;
/// Nothing is further from its own origin, mm.
const FAR_MM: f64 = 1.0e8;
/// Two corners closer than this are one, mm.
const WELD_MM: f64 = 0.01;
/// An edge between two faces is drawn when they turn by more than this (30 degrees).
const CREASE: f64 = 0.866;

/// A flat face: its outline and its holes.
#[derive(Clone, Debug, Default)]
pub struct Face {
    outline: Vec<P3>,
    holes: Vec<Vec<P3>>,
}

/// The faces of a shape, and whether a part of it is only the box round it.
#[derive(Default)]
pub struct Faces {
    all: Vec<Face>,
    boxed: bool,
}

impl Faces {
    fn full(&self) -> bool {
        self.all.len() >= MAX_FACES
    }

    fn add(&mut self, outline: Vec<P3>, holes: Vec<Vec<P3>>) {
        if outline.len() >= 3 && !self.full() {
            self.all.push(Face { outline, holes });
        }
    }

    /// An outline drawn out along `way`.
    fn add_prism(&mut self, outline: &[P3], holes: &[Vec<P3>], way: P3) {
        let far = |l: &[P3]| -> Vec<P3> { l.iter().map(|p| std::array::from_fn(|i| p[i] + way[i])).collect() };
        for loops in std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)) {
            for (a, b) in loops.iter().zip(loops.iter().cycle().skip(1)) {
                let up = |p: &P3| std::array::from_fn(|i| p[i] + way[i]);
                self.add(vec![*a, *b, up(b), up(a)], Vec::new());
            }
        }
        self.add(outline.to_vec(), holes.to_vec());
        self.add(far(outline), holes.iter().map(|h| far(h)).collect());
    }
}

impl Shapes<'_> {
    /// The faces of a product's body, in `frame`.
    fn faces(&self, shape: &Val, frame: &Frame) -> Faces {
        let mut out = Faces::default();
        for r in self.bodies(shape) {
            self.faces_of_all(r, frame, 0, &mut out);
        }
        out
    }

    fn faces_of_all(&self, representation: u64, frame: &Frame, depth: usize, out: &mut Faces) {
        for id in arg(&self.step.args(representation), 3).ids() {
            self.faces_of(id, frame, depth, out);
        }
    }

    fn faces_of(&self, id: u64, frame: &Frame, depth: usize, out: &mut Faces) {
        if depth > super::shape::MAX_DEPTH || out.full() {
            return;
        }
        let a = self.step.args(id);
        match self.step.kind(id) {
            "IFCEXTRUDEDAREASOLID" | "IFCEXTRUDEDAREASOLIDTAPERED" => {
                if let Some((outline, holes, way)) = self.drawn_out(&a, frame, depth) {
                    out.add_prism(&outline, &holes, way);
                }
            }
            // What is cut off leaves the shape whole.
            "IFCBOOLEANCLIPPINGRESULT" | "IFCBOOLEANRESULT" => arg(&a, 1).id().into_iter().for_each(|x| self.faces_of(x, frame, depth + 1, out)),
            "IFCMAPPEDITEM" => {
                if let Some((own, map)) = self.mapped(&a, frame) {
                    self.faces_of_all(map, &own, depth + 1, out);
                }
            }
            "IFCFACETEDBREP"
            | "IFCFACETEDBREPWITHVOIDS"
            | "IFCSHELLBASEDSURFACEMODEL"
            | "IFCFACEBASEDSURFACEMODEL"
            | "IFCCLOSEDSHELL"
            | "IFCOPENSHELL"
            | "IFCCONNECTEDFACESET" => {
                for v in &a {
                    v.id().into_iter().chain(v.ids()).for_each(|x| self.faces_of(x, frame, depth + 1, out));
                }
            }
            "IFCFACE" => {
                let loops = arg(&a, 0).ids().into_iter().filter_map(|b| {
                    let ring = self.step.args(arg(&self.step.args(b), 0).id()?);
                    let pts: Vec<P3> = arg(&ring, 0).list().iter().filter_map(|p| self.triple(p)).map(|p| frame.point(p)).collect();
                    (pts.len() >= 3).then_some((self.step.kind(b) == "IFCFACEOUTERBOUND", pts))
                });
                let mut loops: Vec<(bool, Vec<P3>)> = loops.collect();
                if let Some(k) = loops.iter().position(|l| l.0).or((!loops.is_empty()).then_some(0)) {
                    let outline = loops.swap_remove(k).1;
                    out.add(outline, loops.into_iter().map(|l| l.1).collect());
                }
            }
            "IFCTRIANGULATEDFACESET" | "IFCPOLYGONALFACESET" => self.indexed(id, &a, frame, out),
            // Curved surfaces and sweeps: the box round each piece.
            _ => {
                let mut pieces = Vec::new();
                self.item(id, frame, depth + 1, &mut pieces);
                for p in pieces {
                    let foot = |l: &[Vec2]| -> Vec<P3> { l.iter().map(|q| [q.x, q.y, p.low]).collect() };
                    out.add_prism(&foot(&p.outline), &[], [0.0, 0.0, p.high - p.low]);
                    out.boxed = true;
                }
            }
        }
    }

    /// The faces of a set that names the corners by their number in a list.
    fn indexed(&self, id: u64, a: &[Val], frame: &Frame, out: &mut Faces) {
        let list = arg(a, 0).id().map(|p| self.step.args(p)).unwrap_or_default();
        let points: Vec<P3> = arg(&list, 0).list().iter().map(|p| frame.point(Self::numbers(p))).collect();
        let polygons = self.step.kind(id) == "IFCPOLYGONALFACESET";
        // A second list, when there is one, gives the number of each corner in the first.
        let through: Vec<Option<usize>> = arg(a, if polygons { 3 } else { 4 }).list().iter().map(whole).collect();
        let corner = |v: &Val| -> Option<P3> {
            let n = whole(v)?;
            let n = if through.is_empty() { n } else { (*through.get(n)?)? };
            points.get(n).copied()
        };
        let ring = |v: &Val| -> Option<Vec<P3>> { v.list().iter().map(corner).collect() };
        if !polygons {
            arg(a, 3).list().iter().filter_map(ring).for_each(|r| out.add(r, Vec::new()));
            return;
        }
        for f in arg(a, 2).ids() {
            let face = self.step.args(f);
            if let Some(outline) = ring(arg(&face, 0)) {
                out.add(outline, arg(&face, 1).list().iter().filter_map(ring).filter(|h| h.len() >= 3).collect());
            }
            if out.full() {
                return;
            }
        }
    }

    /// What tells the shape of a product from another: the shapes it repeats and where, or itself.
    fn same_as(&self, shape: &Val) -> String {
        let items: Vec<u64> = self.bodies(shape).into_iter().flat_map(|r| arg(&self.step.args(r), 3).ids()).collect();
        let all = items.iter().map(|i| {
            let (own, map) = (self.step.kind(*i) == "IFCMAPPEDITEM").then(|| self.mapped(&self.step.args(*i), &Frame::WORLD)).flatten()?;
            Some(format!("{map} {own:?}"))
        });
        all.collect::<Option<Vec<_>>>().filter(|l| !l.is_empty()).map_or_else(|| format!("{shape:?}"), |l| l.join("/"))
    }
}

/// The number of a corner, from 0.
fn whole(v: &Val) -> Option<usize> {
    v.num().filter(|n| *n >= 1.0 && *n <= 1e9 && n.fract() == 0.0).map(|n| n as usize - 1)
}

/// The triangles of a flat face seen along its normal, as the numbers of its corners: an ear is cut off at a time, the holes joined to the outline first.
fn triangles(corners: &[Vec2], outline: usize, holes: &[usize]) -> Vec<[usize; 3]> {
    let at = |i: usize| corners.get(i).copied().unwrap_or_default();
    let turn = |ring: &[usize]| ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| at(*a).cross(at(*b))).sum::<f64>();
    let mut ring: Vec<usize> = (0..outline).collect();
    if turn(&ring) < 0.0 {
        ring.reverse();
    }
    let mut from = outline;
    let mut inner: Vec<Vec<usize>> = Vec::new();
    for n in holes {
        let mut h: Vec<usize> = (from..from + n).collect();
        if turn(&h) > 0.0 {
            h.reverse();
        }
        from += n;
        // From its corner furthest to the right.
        if let Some(k) = (0..h.len()).max_by(|a, b| at(h[*a]).x.total_cmp(&at(h[*b]).x)) {
            h.rotate_left(k);
            inner.push(h);
        }
    }
    inner.sort_by(|a, b| at(b[0]).x.total_cmp(&at(a[0]).x));
    for h in inner {
        let p = at(h[0]);
        let crosses = |q: Vec2, ring: &[usize]| {
            ring.iter().zip(ring.iter().cycle().skip(1)).any(|(a, b)| {
                let (a, b) = (at(*a), at(*b));
                let side = |o: Vec2, e: Vec2, r: Vec2| (e - o).cross(r - o);
                side(p, q, a) * side(p, q, b) < 0.0 && side(a, b, p) * side(a, b, q) < 0.0
            })
        };
        // The nearest corner of the outline that sees it.
        let mut near: Vec<usize> = (0..ring.len()).collect();
        near.sort_by(|a, b| at(ring[*a]).dist(p).total_cmp(&at(ring[*b]).dist(p)));
        if let Some(k) = near.iter().copied().find(|k| !crosses(at(ring[*k]), &ring)) {
            let joined: Vec<usize> = h.iter().copied().chain([h[0], ring[k]]).collect();
            ring.splice(k + 1..k + 1, joined);
        }
    }
    let mut out = Vec::with_capacity(ring.len());
    let mut i = 0;
    let mut missed = 0;
    while ring.len() > 3 && missed < ring.len() {
        let n = ring.len();
        let (a, b, c) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
        let (p, q, r) = (at(a), at(b), at(c));
        let turned = (q - p).cross(r - q);
        let inside =
            |s: Vec2| (q - p).cross(s - p) >= 0.0 && (r - q).cross(s - q) >= 0.0 && (p - r).cross(s - r) >= 0.0 && s != p && s != q && s != r;
        if turned > 0.0 && ring.iter().any(|k| inside(at(*k))) || turned < 0.0 {
            i = (i + 1) % n;
            missed += 1;
            continue;
        }
        if turned > 0.0 {
            out.push([a, b, c]);
        }
        ring.remove(i % n);
        i = if i % n == 0 { 0 } else { (i % n) - 1 };
        missed = 0;
    }
    if let [a, b, c] = ring.as_slice() {
        out.push([*a, *b, *c]);
    }
    out
}

/// The meshes of faces in mm. An edge is drawn where the faces turn, where one sees the last of them from above, and where they end.
fn meshes(faces: &[Face], mm: f64) -> Vec<PolyfaceMesh> {
    let mut number: HashMap<[i64; 3], usize> = HashMap::new();
    let mut vertices: Vec<Vec3> = Vec::new();
    let mut cuts: Vec<Vec<usize>> = Vec::new();
    // Each side of a face, lower number first: the normals of its faces, and whether they run along it.
    let mut sides: HashMap<(usize, usize), Vec<(P3, bool)>> = HashMap::new();
    for f in faces {
        let loops: Vec<&Vec<P3>> = std::iter::once(&f.outline).chain(&f.holes).collect();
        let total: usize = loops.iter().map(|l| l.len()).sum();
        let scaled: Vec<P3> = loops.iter().flat_map(|l| l.iter()).map(|p| p.map(|v| v * mm)).collect();
        if total > MAX_CORNERS || scaled.iter().flatten().any(|v| !v.is_finite() || v.abs() > FAR_MM) {
            continue;
        }
        let ids: Vec<usize> = scaled
            .iter()
            .map(|p| {
                *number.entry(p.map(|v| (v / WELD_MM).round() as i64)).or_insert_with(|| {
                    vertices.push(Vec3::new(p[0], p[1], p[2]));
                    vertices.len() - 1
                })
            })
            .collect();
        let ring = &scaled[..f.outline.len()];
        let o = ring[0];
        let normal = ring.iter().zip(ring.iter().cycle().skip(1)).fold([0.0; 3], |n: P3, (a, b)| {
            let c = cross(std::array::from_fn(|i| a[i] - o[i]), std::array::from_fn(|i| b[i] - o[i]));
            std::array::from_fn(|i| n[i] + c[i])
        });
        let Some(normal) = unit(normal) else { continue };
        let mut from = 0;
        for l in &loops {
            let own = &ids[from..from + l.len()];
            from += l.len();
            for (a, b) in own.iter().zip(own.iter().cycle().skip(1)).filter(|(a, b)| a != b) {
                sides.entry((*a.min(b), *a.max(b))).or_default().push((normal, a < b));
            }
        }
        // Seen along the axis it faces most.
        let flat = |p: &P3| match normal.map(f64::abs) {
            [x, y, z] if x >= y && x >= z => Vec2::new(p[1], p[2]),
            [_, y, z] if y >= z => Vec2::new(p[2], p[0]),
            _ => Vec2::new(p[0], p[1]),
        };
        let plan: Vec<Vec2> = scaled.iter().map(flat).collect();
        let convex = || {
            let turns = (0..4).map(|i| (plan[(i + 1) % 4] - plan[i]).cross(plan[(i + 2) % 4] - plan[(i + 1) % 4]));
            let (low, high) = turns.fold((f64::MAX, f64::MIN), |r, t| (r.0.min(t), r.1.max(t)));
            low > 0.0 || high < 0.0
        };
        if total == 3 || (total == 4 && f.holes.is_empty() && convex()) {
            cuts.push(ids);
        } else {
            let holes: Vec<usize> = f.holes.iter().map(Vec::len).collect();
            cuts.extend(triangles(&plan, f.outline.len(), &holes).into_iter().map(|t| t.iter().map(|k| ids[*k]).collect()));
        }
    }
    let drawn = |a: usize, b: usize| {
        let Some(faces) = sides.get(&(a.min(b), a.max(b))) else { return false };
        let [(n, along), (m, back)] = faces.as_slice() else { return true };
        // Two faces turned the same way run along their side one each way.
        let m = if along == back { m.map(|v| -v) } else { *m };
        n[2].abs().max(m[2].abs()) > 0.05 && (dot(*n, m) < CREASE || n[2] * m[2] < 0.0)
    };
    let mut out = Vec::new();
    let mut mesh = PolyfaceMesh { vertices: Vec::new(), faces: Vec::new() };
    let mut here: HashMap<usize, i32> = HashMap::new();
    for mut corners in cuts {
        corners.dedup();
        if corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() < 3 {
            continue;
        }
        if mesh.vertices.len() + 4 > MESH_MAX || mesh.faces.len() >= MESH_MAX {
            out.push(std::mem::replace(&mut mesh, PolyfaceMesh { vertices: Vec::new(), faces: Vec::new() }));
            here.clear();
        }
        let mut face = [0; 4];
        for (k, slot) in face.iter_mut().enumerate().take(corners.len()) {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            let n = *here.entry(a).or_insert_with(|| {
                mesh.vertices.push(vertices[a]);
                i32::try_from(mesh.vertices.len()).unwrap_or(0)
            });
            *slot = if drawn(a, b) { n } else { -n };
        }
        mesh.faces.push(face);
    }
    if !mesh.faces.is_empty() {
        out.push(mesh);
    }
    out
}

/// The blocks made for the shapes of a file, and what was made of them.
#[derive(Default)]
pub struct Forms {
    /// The block of each shape and the box round it, mm; `None` for one that has no faces.
    blocks: HashMap<String, Option<(String, [Vec3; 2])>>,
    faces: usize,
    /// The products placed, those among them that are only boxes, and the box round them all.
    pub placed: usize,
    pub boxed: usize,
    around: Option<[Vec3; 2]>,
}

impl Reader<'_> {
    /// Places product `id` with its true shape; `false` when its shape cannot be read.
    pub(super) fn add_form(&mut self, id: u64) -> bool {
        let a = self.step().args(id);
        let (frame, shape) = (self.shapes.placed(arg(&a, 5)), arg(&a, 6).clone());
        let standing = frame.is_upright();
        // Seen from its own origin: turned with the block when it stands upright, else in the block itself.
        let own = if standing { Frame::WORLD } else { frame.at_origin() };
        let key = format!("{}{}", self.shapes.same_as(&shape), if standing { String::new() } else { format!("{own:?}") });
        let known = match self.forms.blocks.get(&key) {
            Some(k) => k.clone(),
            None => {
                let made = self.form_block(&shape, &own, &a);
                self.forms.blocks.insert(key, made.clone());
                made
            }
        };
        let Some((block, [low, high])) = known else { return false };
        let storey = self.on.get(&id).copied();
        let floor = storey.and_then(|s| self.storeys.get(s)).map_or(0.0, |s| s.floor) * self.mm;
        let o = frame.point([0.0; 3]).map(|v| v * self.mm);
        let rotation = if standing { frame.x().angle() } else { 0.0 };
        if o.iter().any(|v| !v.is_finite()) {
            return false;
        }
        let corners = [Vec2::new(low.x, low.y), Vec2::new(high.x, low.y), Vec2::new(high.x, high.y), Vec2::new(low.x, high.y)];
        for c in corners.map(|c| Vec2::new(o[0], o[1]) + c.rotate(rotation)) {
            let [l, h] = self.forms.around.get_or_insert([Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN)]);
            *l = Vec3::new(l.x.min(c.x), l.y.min(c.y), l.z.min(o[2] + low.z));
            *h = Vec3::new(h.x.max(c.x), h.y.max(c.y), h.z.max(o[2] + high.z));
        }
        let insert = Insert { block, insert: Vec3::new(o[0], o[1], o[2] - floor), rotation, ..Insert::default() };
        let common = self.common("0", storey);
        let made = self.d.add(&Space::Model, common, EntityKind::Insert(insert)).is_ok();
        self.forms.placed += usize::from(made);
        made
    }

    fn form_block(&mut self, shape: &Val, own: &Frame, a: &[Val]) -> Option<(String, [Vec3; 2])> {
        let mut faces = self.shapes.faces(shape, own);
        if self.forms.faces.saturating_add(faces.all.len()) >= MAX_FACES {
            // Too many in the file: the box round each piece.
            faces = Faces { all: Vec::new(), boxed: true };
            for p in self.shapes.body(shape, own) {
                let foot: Vec<P3> = p.outline.iter().map(|q| [q.x, q.y, p.low]).collect();
                faces.add_prism(&foot, &[], [0.0, 0.0, p.high - p.low]);
            }
        }
        self.forms.faces = self.forms.faces.saturating_add(faces.all.len());
        let meshes = meshes(&faces.all, self.mm);
        let mut points = meshes.iter().flat_map(|m| &m.vertices);
        let first = *points.next()?;
        let around = points.fold([first, first], |[l, h], p| {
            [Vec3::new(l.x.min(p.x), l.y.min(p.y), l.z.min(p.z)), Vec3::new(h.x.max(p.x), h.y.max(p.y), h.z.max(p.z))]
        });
        self.forms.boxed += usize::from(faces.boxed);
        let named = arg(a, 2).text().and_then(type_name).map(|n| n.replace(|c: char| "<>/\\\":;?*|,=`".contains(c), " ")).map(|n| short(&n, 60));
        let named = named.filter(|n| !n.is_empty()).unwrap_or_else(|| "IFC".into());
        let name = (1_usize..).map(|n| if n == 1 { named.clone() } else { format!("{named} {n}") }).find(|n| self.d.block(n).is_none())?;
        let mut b = Block::new(&name);
        // Millimetres, and a block that can be taken apart.
        (b.units, b.explodable) = (4, true);
        for m in meshes {
            b.entities.push(Entity {
                handle: self.d.new_handle(),
                common: Common { layer: "0".into(), ..Default::default() },
                kind: EntityKind::PolyfaceMesh(m),
            });
        }
        self.d.blocks.insert(name.clone(), Arc::new(b));
        Some((name, around))
    }

    /// The products that are not part of the building and were not made into anything.
    pub(super) fn read_forms(&mut self) {
        let step = self.shapes.step;
        let alone = self.d.model.iter().count() == self.forms.placed && self.storeys.len() <= 1;
        let nothing = ["IFCBUILDING", "IFCBUILDINGSTOREY", "IFCGRID", "IFCANNOTATION", "IFCDISTRIBUTIONPORT", "IFCVIRTUALELEMENT"];
        let mut ids: Vec<u64> =
            step.kinds().filter(|(k, _)| !super::is_building(k) && !nothing.contains(k)).flat_map(|(_, ids)| ids).copied().collect();
        ids.retain(|id| !self.read_others.contains(id) && !self.outlined.contains(id) && self.is_product(*id));
        // A gutter comes back with its roof.
        ids.retain(|id| self.links.property(step, *id, cadcraft_doc::IFC_PART_PROPERTY).is_none());
        ids.sort_unstable();
        ids.truncate(super::MAX_OBJECTS);
        for id in ids {
            if self.add_form(id) {
                self.read_others.insert(id);
            }
        }
        // A file that holds an object and no building: where it stands means nothing, so the middle of its foot is at the origin.
        if let Some([low, high]) = self.forms.around.filter(|_| alone) {
            let by = Vec3::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0, low.z);
            let floor = self.storeys.first().map_or(0.0, |s| s.floor) * self.mm;
            self.d.model.modify_each(
                |_| Some(()),
                |e, ()| {
                    let on = if cadcraft_doc::level_of(e).is_some() { floor } else { 0.0 };
                    e.common = Common { layer: "0".into(), ..Default::default() };
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.insert = Vec3::new(i.insert.x - by.x, i.insert.y - by.y, i.insert.z + on - by.z);
                    }
                },
            );
            self.storeys.clear();
            self.d.levels.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::area;
    use super::*;
    use cadcraft_geom::point_in_polygon;

    #[test]
    fn a_face_with_a_hole_is_cut_into_what_it_covers() {
        let square = |x: f64, s: f64| [Vec2::new(x, x), Vec2::new(x + s, x), Vec2::new(x + s, x + s), Vec2::new(x, x + s)];
        let corners: Vec<Vec2> = square(0.0, 10.0).into_iter().chain(square(2.0, 3.0)).chain(square(6.0, 2.0)).collect();
        let cut = triangles(&corners, 4, &[4, 4]);
        let covered: f64 = cut.iter().map(|t| area(&t.map(|k| corners[k]))).sum();
        assert!((covered - (100.0 - 9.0 - 4.0)).abs() < 1e-9, "{covered}");
        for hole in [Vec2::new(3.5, 3.4), Vec2::new(7.0, 6.9)] {
            assert!(!cut.iter().any(|t| point_in_polygon(&t.map(|k| corners[k]), hole)), "{hole:?}");
        }
    }
}
