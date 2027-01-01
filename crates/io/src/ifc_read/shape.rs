//! What the shape of an IFC product covers on the plan, and between which heights: its extrusions with their true outline, anything else (faces, meshes,
//! sweeps) as the convex outline of its points.

use cadcraft_geom::Vec2;

use super::step::{Step, Val};

/// Entities within entities deeper than this are not followed.
pub const MAX_DEPTH: usize = 40;
/// The most points kept of one shape: past it, its outline is that of the first ones.
const MAX_POINTS: usize = 200_000;
/// How much of a plate's normal is upright, at the least, for it to be a slab and not a wall: 45 degrees.
const STANDING: f64 = 0.7;

pub type P3 = [f64; 3];

/// A placement: three axes and an origin.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    axes: [P3; 3],
    origin: P3,
}

pub fn dot(a: P3, b: P3) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn unit(a: P3) -> Option<P3> {
    let l = dot(a, a).sqrt();
    (l.is_finite() && l > 1e-12).then(|| a.map(|v| v / l))
}

impl Frame {
    pub const WORLD: Frame = Frame { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0; 3] };

    /// From the z axis and a direction near the x axis.
    fn of(origin: P3, z: Option<P3>, x: Option<P3>) -> Frame {
        let z = z.and_then(unit).unwrap_or([0.0, 0.0, 1.0]);
        let near =
            x.and_then(unit).filter(|x| dot(*x, z).abs() < 0.999_999).unwrap_or(if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        let along = dot(near, z);
        let x = unit([near[0] - along * z[0], near[1] - along * z[1], near[2] - along * z[2]]).unwrap_or([1.0, 0.0, 0.0]);
        Frame { axes: [x, cross(z, x), z], origin }
    }

    fn turned(&self, d: P3) -> P3 {
        let [x, y, z] = self.axes;
        std::array::from_fn(|i| x[i] * d[0] + y[i] * d[1] + z[i] * d[2])
    }

    /// Its x axis, seen from above.
    pub fn x(&self) -> Vec2 {
        Vec2::new(self.axes[0][0], self.axes[0][1])
    }

    /// Its y axis, seen from above.
    pub fn y(&self) -> Vec2 {
        Vec2::new(self.axes[1][0], self.axes[1][1])
    }

    pub fn point(&self, p: P3) -> P3 {
        let t = self.turned(p);
        std::array::from_fn(|i| t[i] + self.origin[i])
    }

    /// Whether its z axis goes straight up, so that it is only turned on the plan.
    pub fn is_upright(&self) -> bool {
        self.axes[2][2] > 0.999_999
    }

    /// The same, standing at the origin.
    pub fn at_origin(&self) -> Frame {
        Frame { origin: [0.0; 3], ..*self }
    }

    fn then(&self, inner: &Frame) -> Frame {
        Frame { axes: inner.axes.map(|a| self.turned(a)), origin: self.point(inner.origin) }
    }
}

/// A piece of a shape: what it covers on the plan and its heights, in the units of the file.
#[derive(Clone, Debug)]
pub struct Piece {
    pub outline: Vec<Vec2>,
    pub holes: Vec<Vec<Vec2>>,
    pub low: f64,
    pub high: f64,
    /// Its outline is its true one, the same at every height.
    pub upright: bool,
    /// The true outline of its foot, where a shape made of faces has a flat one (a room under a roof).
    pub foot: Option<Vec<Vec2>>,
    /// For a profile that runs sideways: how much of its way goes up (0: level, 1: upright).
    pub rise: Option<f64>,
    /// For a flat plate that slopes: its upper face.
    pub slope: Option<Slope>,
    /// Its points, and the way its profile runs when it is one drawn out.
    pub cloud: Vec<P3>,
    pub way: Option<P3>,
}

/// The upper face of a sloping plate.
#[derive(Clone, Debug)]
pub struct Slope {
    /// Its outline and its holes, seen from above.
    pub outline: Vec<Vec2>,
    pub holes: Vec<Vec<Vec2>>,
    /// How much it falls for a length of 1 on the plan, and the way it falls.
    pub fall: f64,
    pub toward: Vec2,
    /// Its highest point, and how thick the plate is, both along the vertical.
    pub top: f64,
    pub thick: f64,
}

/// What a closed outline covers.
pub fn area(p: &[Vec2]) -> f64 {
    p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum::<f64>().abs() / 2.0
}

/// The convex outline of points, counter-clockwise.
pub fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.retain(|p| p.is_finite());
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let half = |it: &mut dyn Iterator<Item = &Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in it {
            while let [.., a, b] = out.as_slice()
                && (*b - *a).cross(*p - *a) <= 0.0
            {
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut pts.iter());
    out.extend(half(&mut pts.iter().rev()));
    out
}

fn arg(a: &[Val], k: usize) -> &Val {
    a.get(k).unwrap_or(&Val::None)
}

/// Reads the shapes of a file.
pub struct Shapes<'a> {
    pub step: &'a Step<'a>,
    /// Radians in the file's unit of angle.
    pub angle: f64,
}

impl Shapes<'_> {
    pub fn numbers(v: &Val) -> P3 {
        let mut out = [0.0; 3];
        for (o, x) in out.iter_mut().zip(v.list()) {
            *o = x.num().unwrap_or(0.0);
        }
        out
    }

    /// A point or a direction.
    pub fn triple(&self, v: &Val) -> Option<P3> {
        let id = v.id()?;
        matches!(self.step.kind(id), "IFCCARTESIANPOINT" | "IFCDIRECTION").then(|| Self::numbers(arg(&self.step.args(id), 0)))
    }

    /// `IfcAxis2Placement3D` or `2D`.
    fn axis(&self, v: &Val) -> Frame {
        let Some(id) = v.id() else { return Frame::WORLD };
        let a = self.step.args(id);
        let origin = self.triple(arg(&a, 0)).unwrap_or_default();
        if self.step.kind(id) == "IFCAXIS2PLACEMENT2D" {
            Frame::of(origin, None, self.triple(arg(&a, 1)))
        } else {
            Frame::of(origin, self.triple(arg(&a, 1)), self.triple(arg(&a, 2)))
        }
    }

    /// Where a product stands (`IfcLocalPlacement`).
    pub fn placed(&self, v: &Val) -> Frame {
        let (mut at, mut chain) = (v.id(), Vec::new());
        while let Some(id) = at.filter(|id| self.step.kind(*id) == "IFCLOCALPLACEMENT" && chain.len() < MAX_DEPTH) {
            let a = self.step.args(id);
            chain.push(self.axis(arg(&a, 1)));
            at = arg(&a, 0).id();
        }
        chain.iter().rev().fold(Frame::WORLD, |f, inner| f.then(inner))
    }

    /// The points of a flat curve.
    fn curve(&self, id: u64, depth: usize) -> Vec<Vec2> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        let a = self.step.args(id);
        let flat = |p: P3| Vec2::new(p[0], p[1]);
        match self.step.kind(id) {
            "IFCPOLYLINE" => arg(&a, 0).list().iter().filter_map(|p| self.triple(p)).map(flat).collect(),
            "IFCINDEXEDPOLYCURVE" => {
                let points = arg(&a, 0).id().map(|p| self.step.args(p)).unwrap_or_default();
                arg(&points, 0).list().iter().map(|p| flat(Self::numbers(p))).collect()
            }
            "IFCCOMPOSITECURVE" => {
                let mut out: Vec<Vec2> = Vec::new();
                for s in arg(&a, 0).ids() {
                    let seg = self.step.args(s);
                    let mut pts = arg(&seg, 2).id().map(|c| self.curve(c, depth + 1)).unwrap_or_default();
                    if *arg(&seg, 1) == Val::Enum("F".into()) {
                        pts.reverse();
                    }
                    out.extend(pts);
                }
                out
            }
            "IFCCIRCLE" => self.arc(&a, 0.0, std::f64::consts::TAU),
            "IFCTRIMMEDCURVE" => self.trimmed(&a),
            _ => Vec::new(),
        }
    }

    /// The arc of circle `a` from one angle to another, radians.
    fn arc(&self, a: &[Val], from: f64, to: f64) -> Vec<Vec2> {
        let (frame, r) = (self.axis(arg(a, 0)), arg(a, 1).num().unwrap_or(0.0));
        let n = ((to - from).abs() / 0.26).ceil().clamp(1.0, 48.0) as usize;
        (0..=n)
            .map(|k| {
                let (s, c) = (from + (to - from) * k as f64 / n as f64).sin_cos();
                let p = frame.point([r * c, r * s, 0.0]);
                Vec2::new(p[0], p[1])
            })
            .collect()
    }

    fn trimmed(&self, a: &[Val]) -> Vec<Vec2> {
        let Some(basis) = arg(a, 0).id() else { return Vec::new() };
        let (own, circle) = (self.step.args(basis), self.step.kind(basis) == "IFCCIRCLE");
        let frame = if circle { self.axis(arg(&own, 0)) } else { Frame::WORLD };
        let point = |v: &Val| v.list().iter().find_map(|t| self.triple(t)).map(|p| Vec2::new(p[0], p[1]));
        let same = *arg(a, 3) != Val::Enum("F".into());
        if !circle {
            return [point(arg(a, 1)), point(arg(a, 2))].into_iter().flatten().collect();
        }
        let angle = |v: &Val| {
            let typed = v.list().iter().find_map(Val::num).map(|t| t * self.angle);
            typed.or_else(|| {
                let d = point(v)? - Vec2::new(frame.origin[0], frame.origin[1]);
                let at = |axis: P3| d.x * axis[0] + d.y * axis[1];
                Some(at(frame.axes[1]).atan2(at(frame.axes[0])))
            })
        };
        let (Some(from), Some(to)) = (angle(arg(a, 1)), angle(arg(a, 2))) else { return Vec::new() };
        let turn = std::f64::consts::TAU;
        let sweep = if same { (to - from).rem_euclid(turn) } else { -((from - to).rem_euclid(turn)) };
        self.arc(&own, from, from + if sweep == 0.0 { turn } else { sweep })
    }

    /// The outline of a profile and its holes.
    fn profile(&self, id: u64, depth: usize) -> Option<(Vec<Vec2>, Vec<Vec<Vec2>>)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let a = self.step.args(id);
        let kind = self.step.kind(id);
        let num = |k: usize| arg(&a, k).num();
        let outline = match kind {
            "IFCARBITRARYCLOSEDPROFILEDEF" | "IFCARBITRARYPROFILEDEFWITHVOIDS" => self.curve(arg(&a, 2).id()?, depth + 1),
            "IFCCIRCLEPROFILEDEF" | "IFCCIRCLEHOLLOWPROFILEDEF" => self.arc(&[arg(&a, 2).clone(), arg(&a, 3).clone()], 0.0, std::f64::consts::TAU),
            "IFCDERIVEDPROFILEDEF" => return self.profile(arg(&a, 2).id()?, depth + 1),
            _ => {
                // Those with a width and a depth (rectangles, steel sections): the box round them.
                let (x, y, frame) = (num(3)? / 2.0, num(4)? / 2.0, self.axis(arg(&a, 2)));
                [[-x, -y], [x, -y], [x, y], [-x, y]].map(|c| frame.point([c[0], c[1], 0.0])).map(|p| Vec2::new(p[0], p[1])).to_vec()
            }
        };
        let holes = if kind.ends_with("WITHVOIDS") {
            arg(&a, 3).ids().into_iter().map(|c| self.curve(c, depth + 1)).filter(|h| h.len() >= 3).collect()
        } else {
            Vec::new()
        };
        (outline.len() >= 3).then_some((outline, holes))
    }

    /// Every point of a shape made of faces, edges or a mesh.
    fn points(&self, id: u64, frame: &Frame, depth: usize, out: &mut Vec<P3>) {
        if depth > MAX_DEPTH || out.len() >= MAX_POINTS {
            return;
        }
        let a = self.step.args(id);
        match self.step.kind(id) {
            "IFCCARTESIANPOINT" => out.push(frame.point(Self::numbers(arg(&a, 0)))),
            "IFCCARTESIANPOINTLIST3D" => out.extend(arg(&a, 0).list().iter().map(|p| frame.point(Self::numbers(p)))),
            // A face's surface is not followed: its edges hold it.
            "IFCADVANCEDFACE" | "IFCFACESURFACE" => arg(&a, 0).ids().into_iter().for_each(|x| self.points(x, frame, depth + 1, out)),
            "IFCEDGECURVE" => [0, 1].into_iter().filter_map(|k| arg(&a, k).id()).for_each(|x| self.points(x, frame, depth + 1, out)),
            "IFCFACETEDBREP"
            | "IFCFACETEDBREPWITHVOIDS"
            | "IFCADVANCEDBREP"
            | "IFCCLOSEDSHELL"
            | "IFCOPENSHELL"
            | "IFCCONNECTEDFACESET"
            | "IFCFACE"
            | "IFCFACEBOUND"
            | "IFCFACEOUTERBOUND"
            | "IFCPOLYLOOP"
            | "IFCEDGELOOP"
            | "IFCORIENTEDEDGE"
            | "IFCVERTEXPOINT"
            | "IFCFACEBASEDSURFACEMODEL"
            | "IFCSHELLBASEDSURFACEMODEL"
            | "IFCTRIANGULATEDFACESET"
            | "IFCPOLYGONALFACESET" => {
                for v in &a {
                    v.id().into_iter().chain(v.ids()).for_each(|x| self.points(x, frame, depth + 1, out));
                }
            }
            _ => {}
        }
    }

    /// The pieces of a representation item standing in `frame`.
    pub fn item(&self, id: u64, frame: &Frame, depth: usize, out: &mut Vec<Piece>) {
        if depth > MAX_DEPTH {
            return;
        }
        let a = self.step.args(id);
        match self.step.kind(id) {
            "IFCEXTRUDEDAREASOLID" | "IFCEXTRUDEDAREASOLIDTAPERED" => {
                let Some((outline, holes)) = arg(&a, 0).id().and_then(|p| self.profile(p, depth + 1)) else { return };
                let own = frame.then(&self.axis(arg(&a, 1)));
                let along = self.triple(arg(&a, 2)).and_then(unit).unwrap_or([0.0, 0.0, 1.0]);
                let way = own.turned(along).map(|v| v * arg(&a, 3).num().unwrap_or(0.0));
                let foot = |l: &[Vec2]| -> Vec<P3> { l.iter().map(|p| own.point([p.x, p.y, 0.0])).collect() };
                let base = foot(&outline);
                let flat = own.axes[2][2].abs() > 0.9999;
                if flat && way[0].hypot(way[1]) <= 1e-4 * way[2].abs() {
                    let z = base.first().map_or(0.0, |p| p[2]);
                    let cloud = base.iter().copied().chain(base.iter().map(|p| std::array::from_fn(|i| p[i] + way[i]))).collect();
                    let plan = |l: &[Vec2]| foot(l).iter().map(|p| Vec2::new(p[0], p[1])).collect::<Vec<_>>();
                    out.push(Piece {
                        outline: plan(&outline),
                        holes: holes.iter().map(|h| plan(h)).collect(),
                        low: z.min(z + way[2]),
                        high: z.max(z + way[2]),
                        upright: true,
                        foot: None,
                        rise: None,
                        slope: None,
                        cloud,
                        way: Some(way),
                    });
                } else {
                    let far = base.iter().map(|p| std::array::from_fn(|i| p[i] + way[i])).collect::<Vec<P3>>();
                    let rise = unit(way).map(|w| w[2]);
                    out.extend(covered(&[base, far].concat()).map(|p| Piece {
                        rise,
                        way: Some(way),
                        slope: slope(&own, way, &foot(&outline), holes.iter().map(|h| foot(h)).collect()),
                        ..p
                    }));
                }
            }
            // What is cut off a wall by a roof or an opening leaves its outline as it is.
            "IFCBOOLEANCLIPPINGRESULT" | "IFCBOOLEANRESULT" => arg(&a, 1).id().into_iter().for_each(|x| self.item(x, frame, depth + 1, out)),
            "IFCMAPPEDITEM" => {
                if let Some((own, map)) = self.mapped(&a, frame) {
                    self.representation(map, &own, depth + 1, out);
                }
            }
            _ => {
                let mut pts = Vec::new();
                self.points(id, frame, depth + 1, &mut pts);
                out.extend(covered(&pts).map(|p| self.footed(p, id, frame)));
            }
        }
    }

    /// What `IfcMappedItem` `a` repeats, and the frame it stands in there.
    pub fn mapped(&self, a: &[Val], frame: &Frame) -> Option<(Frame, u64)> {
        let (map, target) = (self.step.args(arg(a, 0).id()?), arg(a, 1).id().map(|t| self.step.args(t)).unwrap_or_default());
        let scale = arg(&target, 3).num().unwrap_or(1.0);
        let mut to = Frame::of(self.triple(arg(&target, 2)).unwrap_or_default(), self.triple(arg(&target, 4)), self.triple(arg(&target, 0)));
        // A block seen in a mirror: its second axis is the other way.
        if self.triple(arg(&target, 1)).is_some_and(|y| dot(y, to.axes[1]) < 0.0) {
            to.axes[1] = to.axes[1].map(|v| -v);
        }
        to.axes = to.axes.map(|x| x.map(|v| v * scale));
        Some((frame.then(&to).then(&self.axis(arg(&map, 0))), arg(&map, 1).id()?))
    }

    /// The outline and the holes of the foot of extrusion `a`, and how far it is drawn out.
    pub fn drawn_out(&self, a: &[Val], frame: &Frame, depth: usize) -> Option<(Vec<P3>, Vec<Vec<P3>>, P3)> {
        let (outline, holes) = self.profile(arg(a, 0).id()?, depth + 1)?;
        let own = frame.then(&self.axis(arg(a, 1)));
        let along = self.triple(arg(a, 2)).and_then(unit).unwrap_or([0.0, 0.0, 1.0]);
        let foot = |l: &[Vec2]| -> Vec<P3> { l.iter().map(|p| own.point([p.x, p.y, 0.0])).collect() };
        Some((foot(&outline), holes.iter().map(|h| foot(h)).collect(), own.turned(along).map(|v| v * arg(a, 3).num().unwrap_or(0.0))))
    }

    /// The flat faces of a solid made of faces: their outline and their height.
    fn flat_faces(&self, id: u64, frame: &Frame) -> Vec<(Vec<Vec2>, f64)> {
        if !matches!(self.step.kind(id), "IFCFACETEDBREP" | "IFCFACETEDBREPWITHVOIDS" | "IFCFACEBASEDSURFACEMODEL" | "IFCSHELLBASEDSURFACEMODEL") {
            return Vec::new();
        }
        let first = |id: u64| arg(&self.step.args(id), 0).clone();
        let shells = first(id).id().map_or_else(|| first(id).ids(), |s| vec![s]);
        let bounds = shells.into_iter().flat_map(|s| first(s).ids()).filter_map(|f| {
            let all = first(f).ids();
            all.iter().copied().find(|b| self.step.kind(*b) == "IFCFACEOUTERBOUND").or(all.first().copied())
        });
        let outline = |b: u64| -> Option<(Vec<Vec2>, f64)> {
            let pts: Vec<P3> = first(first(b).id()?).list().iter().filter_map(|p| self.triple(p)).map(|p| frame.point(p)).collect();
            let z = pts.first()?[2];
            // Flat to a ten-thousandth of its size, whatever the unit of the file.
            let size = pts.iter().flat_map(|p| pts.first().map(|o| (p[0] - o[0]).abs().max((p[1] - o[1]).abs()))).fold(0.0, f64::max);
            pts.iter().all(|p| (p[2] - z).abs() <= 1e-4 * size).then(|| (pts.iter().map(|p| Vec2::new(p[0], p[1])).collect(), z))
        };
        bounds.filter_map(outline).filter(|f| f.0.len() >= 3).collect()
    }

    /// `piece` with the outline of its foot, and upright when its top is the same.
    fn footed(&self, mut piece: Piece, id: u64, frame: &Frame) -> Piece {
        let faces = self.flat_faces(id, frame);
        let near = 1e-3 * (piece.high - piece.low);
        let widest = |z: f64| faces.iter().filter(|f| (f.1 - z).abs() <= near).max_by(|a, b| area(&a.0).total_cmp(&area(&b.0)));
        if let Some(foot) = widest(piece.low) {
            // A solid cut into several flat faces at its foot is not described by one of them.
            let all: f64 = faces.iter().filter(|f| (f.1 - piece.low).abs() <= near).map(|f| area(&f.0)).sum();
            if area(&foot.0) >= 0.99 * all {
                piece.upright = widest(piece.high).is_some_and(|t| (area(&t.0) - area(&foot.0)).abs() <= 0.01 * area(&foot.0));
                piece.foot = Some(foot.0.clone());
            }
        }
        piece
    }

    fn representation(&self, id: u64, frame: &Frame, depth: usize, out: &mut Vec<Piece>) {
        arg(&self.step.args(id), 3).ids().into_iter().for_each(|i| self.item(i, frame, depth + 1, out));
    }

    /// The representations of a product's body: `shape` is its `IfcProductDefinitionShape`. Without one named as the standard says, any that is a shape is
    /// taken: some programs give theirs a name of their own ("Mesh").
    pub fn bodies(&self, shape: &Val) -> Vec<u64> {
        const NO_SHAPE: [&str; 10] = ["Box", "Axis", "FootPrint", "Annotation", "Plan", "Profile", "Reference", "Clearance", "Lighting", "CoG"];
        let all = shape.id().map(|s| arg(&self.step.args(s), 2).ids()).unwrap_or_default();
        let named = |r: u64, names: &[&str], unnamed: bool| {
            arg(&self.step.args(r), 1).text().map_or(unnamed, |t| names.iter().any(|n| t.eq_ignore_ascii_case(n)))
        };
        let body: Vec<u64> = all.iter().copied().filter(|r| named(*r, &["Body", "Facetation"], true)).collect();
        if body.is_empty() { all.into_iter().filter(|r| !named(*r, &NO_SHAPE, false)).collect() } else { body }
    }

    /// The pieces of a product's body.
    pub fn body(&self, shape: &Val, frame: &Frame) -> Vec<Piece> {
        let mut out = Vec::new();
        for r in self.bodies(shape) {
            self.representation(r, frame, 0, &mut out);
        }
        out.retain(|p| p.outline.len() >= 3 && p.low.is_finite() && p.high.is_finite() && p.outline.iter().all(|q| q.is_finite()));
        out
    }
}

/// The upper face of the plate made of the flat outline `base`, standing in `own`, drawn out along `way`; `None` when it stands up more than it lies.
fn slope(own: &Frame, way: P3, base: &[P3], holes: Vec<Vec<P3>>) -> Option<Slope> {
    let n = own.axes[2];
    let up = if n[2] < 0.0 { n.map(|v| -v) } else { n };
    if up[2] < STANDING {
        return None;
    }
    let through = dot(way, up);
    let far = through > 0.0;
    let at = |p: &P3| -> P3 { if far { std::array::from_fn(|i| p[i] + way[i]) } else { *p } };
    let plan = |l: &[P3]| l.iter().map(|p| Vec2::new(at(p)[0], at(p)[1])).collect::<Vec<_>>();
    let across = Vec2::new(up[0], up[1]);
    Some(Slope {
        outline: plan(base),
        holes: holes.iter().map(|h| plan(h)).collect(),
        fall: across.len() / up[2],
        toward: across.normalized(),
        top: base.iter().map(|p| at(p)[2]).fold(f64::MIN, f64::max),
        thick: through.abs() / up[2],
    })
}

/// What points cover on the plan.
fn covered(pts: &[P3]) -> Option<Piece> {
    let outline = hull(pts.iter().map(|p| Vec2::new(p[0], p[1])).collect());
    let (low, high) = pts.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[2]), r.1.max(p[2])));
    (outline.len() >= 3).then_some(Piece {
        outline,
        holes: Vec::new(),
        low,
        high,
        upright: false,
        foot: None,
        rise: None,
        slope: None,
        cloud: pts.to_vec(),
        way: None,
    })
}
