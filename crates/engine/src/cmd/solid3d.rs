//! perso-3d (FORK-3D.md): solids made by the kernel seam (`cadcraft-3d-kernel`).
//!
//! A solid is a polyface mesh, which DXF, DWG and every other CAD program read, carrying in its
//! extended data (`CADCRAFT_SOLID`) the recipe that makes it: primitives, extrusions and the
//! booleans between them. The kernel rebuilds the solid from it whenever an operation needs it,
//! so a solid stays exact and editable across saves. A polyface moved, turned, scaled or
//! mirrored since keeps its recipe, under that transformation; one changed some other way
//! (edited in another program, stretched) is kept as a mesh and said so.
//!
//! BOX, CYLINDER, CONE, SPHERE, EXTRUDE make solids; UNION, SUBTRACT and INTERSECT combine them
//! (regions keep their 2D commands). VIEW3D: the model seen in 3D as a PNG, for scripts and agents.

use std::collections::HashMap;

use cadcraft_3d_kernel::{Mesh, Solid};
use cadcraft_doc::{Drawing, EntityKind, Handle, PolyfaceMesh, RawTag};
use cadcraft_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::machines::{SelOutcome, SelectPhase, number};
use super::{CommandSpec, bad, f64_req, reject_unknown_params};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// The extended data of a solid: application name, then the format of what follows.
const SOLID_APP: &str = "CADCRAFT_SOLID";
const SOLID_FORMAT: &str = "recipe1";
/// Characters per xdata string (all ASCII: under the 255-byte limit of every file version),
/// and most bytes of a recipe: within the 16 KB other programs allow per object.
const CHUNK: usize = 240;
const MAX_RECIPE_BYTES: usize = 12_000;
/// Deepest nesting and most steps of a recipe read from a file.
const MAX_DEPTH: usize = 64;
const MAX_STEPS: usize = 2_000;
/// How far a polyface may be from where its recipe puts it and still be the same solid (drawing units).
const SAME: f64 = 1e-6;

/// How a solid is made. Cylinders are cones whose top radius is the base radius.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Recipe {
    Box {
        corner: [f64; 3],
        size: [f64; 3],
    },
    Cone {
        base: [f64; 3],
        radius: f64,
        top: f64,
        height: f64,
    },
    Sphere {
        center: [f64; 3],
        radius: f64,
    },
    /// `sweeps`: per point, the signed angle of the arc to the next one (radians; none: all straight).
    Extrude {
        outline: Vec<[f64; 2]>,
        z0: f64,
        z1: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sweeps: Vec<f64>,
    },
    /// The outline at height `z` turned `angle` radians about the axis through `from` along `dir`.
    Revolve {
        outline: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sweeps: Vec<f64>,
        z: f64,
        from: [f64; 3],
        dir: [f64; 3],
        angle: f64,
    },
    Union {
        of: Vec<Recipe>,
    },
    Subtract {
        from: Box<Recipe>,
        tools: Vec<Recipe>,
    },
    Intersect {
        of: Vec<Recipe>,
    },
    /// `of` under the affine map `p' = p·A + t` (rows 0-2: A, row 3: t).
    Placed {
        m: [[f64; 4]; 4],
        of: Box<Recipe>,
    },
}

impl Recipe {
    fn build(&self) -> Result<Solid> {
        self.check(0, &mut 0)?;
        self.make()
    }

    /// Bounded before the kernel sees it: a recipe comes from a file.
    fn check(&self, depth: usize, steps: &mut usize) -> Result<()> {
        *steps += 1;
        if depth > MAX_DEPTH || *steps > MAX_STEPS {
            return Err(EngineError::Other("This solid's recipe is too deep or too long.".into()));
        }
        match self {
            Recipe::Union { of } | Recipe::Intersect { of } => of.iter().try_for_each(|r| r.check(depth + 1, steps)),
            Recipe::Subtract { from, tools } => std::iter::once(&**from).chain(tools).try_for_each(|r| r.check(depth + 1, steps)),
            Recipe::Placed { of, .. } => of.check(depth + 1, steps),
            _ => Ok(()),
        }
    }

    fn make(&self) -> Result<Solid> {
        let k = |r: cadcraft_3d_kernel::Result<Solid>| r.map_err(kernel);
        let fold = |of: &[Recipe], f: fn(Solid, Solid) -> cadcraft_3d_kernel::Result<Solid>| -> Result<Solid> {
            let (first, rest) = of.split_first().ok_or_else(|| EngineError::Other("A boolean needs a solid.".into()))?;
            rest.iter().try_fold(first.make()?, |acc, r| k(f(acc, r.make()?)))
        };
        match self {
            Recipe::Box { corner, size } => k(Solid::cuboid(*corner, *size)),
            Recipe::Cone { base, radius, top, height } => k(Solid::cone(*base, *radius, *top, *height)),
            Recipe::Sphere { center, radius } => k(Solid::sphere(*center, *radius)),
            Recipe::Extrude { outline, z0, z1, sweeps } => k(Solid::extrude(&with_sweeps(outline, sweeps), *z0, *z1)),
            Recipe::Revolve { outline, sweeps, z, from, dir, angle } => k(Solid::revolve(&with_sweeps(outline, sweeps), *z, *from, *dir, *angle)),
            Recipe::Union { of } => fold(of, Solid::union),
            Recipe::Intersect { of } => fold(of, Solid::intersect),
            Recipe::Subtract { from, tools } => tools.iter().try_fold(from.make()?, |acc, r| k(acc.subtract(r.make()?))),
            Recipe::Placed { m, of } => k(of.make()?.transformed(*m)),
        }
    }

    fn moved(&mut self, by: [f64; 3]) {
        let add = |p: &mut [f64; 3]| (0..3).for_each(|i| p[i] += by[i]);
        match self {
            Recipe::Box { corner: p, .. } | Recipe::Cone { base: p, .. } | Recipe::Sphere { center: p, .. } => add(p),
            Recipe::Extrude { outline, z0, z1, .. } => {
                outline.iter_mut().for_each(|q| (q[0], q[1]) = (q[0] + by[0], q[1] + by[1]));
                (*z0, *z1) = (*z0 + by[2], *z1 + by[2]);
            }
            Recipe::Revolve { outline, z, from, .. } => {
                outline.iter_mut().for_each(|q| (q[0], q[1]) = (q[0] + by[0], q[1] + by[1]));
                *z += by[2];
                add(from);
            }
            Recipe::Union { of } | Recipe::Intersect { of } => of.iter_mut().for_each(|r| r.moved(by)),
            Recipe::Subtract { from, tools } => {
                from.moved(by);
                tools.iter_mut().for_each(|r| r.moved(by));
            }
            Recipe::Placed { m, .. } => (0..3).for_each(|i| m[3][i] += by[i]),
        }
    }
}

/// What a solid's extended data holds: its recipe, and its polyface when it was made: vertex
/// count, four vertices not in one plane (index and place) and the mean of all, to find the
/// transformation the polyface has had since, and to tell it from any other change.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    recipe: Recipe,
    n: usize,
    refs: [(usize, [f64; 3]); 4],
    mean: [f64; 3],
}

type P3 = [f64; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn pos(m: &PolyfaceMesh, i: usize) -> Option<P3> {
    m.vertices.get(i).map(|v| [v.x, v.y, v.z])
}

fn mean(m: &PolyfaceMesh) -> P3 {
    let n = m.vertices.len().max(1) as f64;
    m.vertices.iter().fold([0.0; 3], |a, v| [a[0] + v.x / n, a[1] + v.y / n, a[2] + v.z / n])
}

/// Four vertices far apart and not in one plane: the first, the farthest from it, the farthest
/// from their line, the farthest from their plane.
fn refs(m: &PolyfaceMesh) -> Option<[(usize, P3); 4]> {
    let all: Vec<P3> = m.vertices.iter().map(|v| [v.x, v.y, v.z]).collect();
    let far = |f: &dyn Fn(P3) -> f64| (0..all.len()).max_by(|&a, &b| f(all[a]).total_cmp(&f(all[b])));
    let p0 = *all.first()?;
    let i1 = far(&|p| dot(sub(p, p0), sub(p, p0)))?;
    let u = sub(all[i1], p0);
    let i2 = far(&|p| {
        let c = cross(u, sub(p, p0));
        dot(c, c)
    })?;
    let n = cross(u, sub(all[i2], p0));
    let i3 = far(&|p| dot(n, sub(p, p0)).abs())?;
    let size = dot(u, u).sqrt();
    // Not in one plane: the tetrahedron has some volume against the size of the solid.
    (dot(n, sub(all[i3], p0)).abs() > 1e-9 * size.powi(3)).then_some([(0, p0), (i1, all[i1]), (i2, all[i2]), (i3, all[i3])])
}

/// The solid's extended data, or none when its recipe is past the size other programs read.
fn xdata_of(recipe: &Recipe, m: &PolyfaceMesh) -> Option<Vec<RawTag>> {
    let json = serde_json::to_string(&Stored { recipe: recipe.clone(), n: m.vertices.len(), refs: refs(m)?, mean: mean(m) }).ok()?;
    if json.len() > MAX_RECIPE_BYTES || !json.is_ascii() {
        return None;
    }
    let mut tags = vec![RawTag { code: 1001, value: SOLID_APP.into() }, RawTag { code: 1000, value: SOLID_FORMAT.into() }];
    // ASCII: any byte boundary is a character boundary.
    tags.extend(json.as_bytes().chunks(CHUNK).map(|c| RawTag { code: 1000, value: String::from_utf8_lossy(c).into_owned() }));
    Some(tags)
}

/// The affine map taking the stored reference points to `now` (`p' = p·A + t`).
fn map_of(was: [P3; 4], now: [P3; 4]) -> Option<[[f64; 4]; 4]> {
    let (e, f) = ([sub(was[1], was[0]), sub(was[2], was[0]), sub(was[3], was[0])], [sub(now[1], now[0]), sub(now[2], now[0]), sub(now[3], now[0])]);
    // A = E⁻¹·F, E's inverse from its cofactors (rows of E are the edges).
    let det = dot(e[0], cross(e[1], e[2]));
    if det.abs() < 1e-300 {
        return None;
    }
    let inv_t = [cross(e[1], e[2]), cross(e[2], e[0]), cross(e[0], e[1])].map(|c| c.map(|x| x / det));
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().take(3).enumerate() {
        for j in 0..3 {
            // (E⁻¹)ᵢₖ = inv_t[k][i]
            row[j] = (0..3).map(|k| inv_t[k][i] * f[k][j]).sum();
        }
    }
    for j in 0..3 {
        m[3][j] = now[0][j] - (0..3).map(|k| was[0][k] * m[k][j]).sum::<f64>();
    }
    m[3][3] = 1.0;
    Some(m)
}

fn apply(m: &[[f64; 4]; 4], p: P3) -> P3 {
    [0, 1, 2].map(|j| p[0] * m[0][j] + p[1] * m[1][j] + p[2] * m[2][j] + m[3][j])
}

/// The recipe of the solid `h`, where its polyface is now: `None` for any other object, an
/// error for a solid changed since it was made other than by a transformation of the whole.
fn recipe_of(d: &Drawing, h: Handle) -> Option<Result<Recipe>> {
    let e = d.entity(h)?;
    let EntityKind::PolyfaceMesh(m) = &e.kind else { return None };
    let x = &e.common.xdata;
    let at = x.iter().position(|t| t.code == 1001 && t.value == SOLID_APP)?;
    let ours: Vec<&RawTag> = x[at + 1..].iter().take_while(|t| t.code != 1001).collect();
    let changed = || Some(Err(EngineError::Other(format!("Solid {} was changed since it was made: it is kept as a mesh.", h.hex()))));
    if ours.first().map(|t| t.value.as_str()) != Some(SOLID_FORMAT) {
        return changed();
    }
    let json: String = ours[1..].iter().filter(|t| t.code == 1000).map(|t| t.value.as_str()).collect();
    if json.len() > MAX_RECIPE_BYTES {
        return changed();
    }
    let Ok(st) = serde_json::from_str::<Stored>(&json) else { return changed() };
    let now = st.refs.map(|(i, _)| pos(m, i));
    let (Some(a), Some(b), Some(c), Some(e4)) = (now[0], now[1], now[2], now[3]) else { return changed() };
    let Some(map) = (if m.vertices.len() == st.n { map_of(st.refs.map(|r| r.1), [a, b, c, e4]) } else { None }) else { return changed() };
    // The mean of the vertices follows the same map unless something else changed.
    let size = dot(sub(st.refs[1].1, st.refs[0].1), sub(st.refs[1].1, st.refs[0].1)).sqrt().max(1e-12);
    let scale = map[..3].iter().map(|r| dot([r[0], r[1], r[2]], [r[0], r[1], r[2]]).sqrt()).fold(1.0, f64::max);
    let off = sub(apply(&map, st.mean), mean(m));
    if dot(off, off).sqrt() > 1e-7 * size * scale {
        return changed();
    }
    let ident = (0..3).all(|i| (0..3).all(|j| (map[i][j] - if i == j { 1.0 } else { 0.0 }).abs() < 1e-12));
    let mut r = st.recipe;
    if ident {
        if map[3][..3].iter().any(|c| c.abs() > SAME * size) {
            r.moved([map[3][0], map[3][1], map[3][2]]);
        }
    } else {
        r = Recipe::Placed { m: map, of: Box::new(r) };
    }
    Some(Ok(r))
}

/// Chord of the display mesh, mm: flat solids are exact whatever it is.
const CHORD: f64 = 0.5;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("box", "Box", run_box)
            .menu(&["Draw", "Modeling", "Box"])
            .params("{corner: [x,y,z] (lowest corner, z optional: 0), length (X, mm, > 0), width (Y), height (Z)}")
            .interactive(|_| Ok(Box::new(BoxM::default()))),
        CommandSpec::new("cylinder", "Cylinder", run_cylinder)
            .menu(&["Draw", "Modeling", "Cylinder"])
            .alias(&["cyl"])
            .params("{center: [x,y,z] (centre of the base, z optional: 0), radius (> 0), height (not 0: negative goes down)} → {handle, volume, editable, message}")
            .interactive(|_| Ok(Box::new(RoundM::new(Shape::Cylinder)))),
        CommandSpec::new("cone", "Cone", run_cone)
            .menu(&["Draw", "Modeling", "Cone"])
            .params("{center: [x,y,z] (centre of the base), radius (> 0), top? (top radius, default 0: a point), height (not 0)} → {handle, volume, editable, message}")
            .interactive(|_| Ok(Box::new(RoundM::new(Shape::Cone)))),
        CommandSpec::new("sphere", "Sphere", run_sphere)
            .menu(&["Draw", "Modeling", "Sphere"])
            .params("{center: [x,y,z], radius (> 0)} → {handle, volume, editable, message}")
            .interactive(|_| Ok(Box::new(RoundM::new(Shape::Sphere)))),
        CommandSpec::new("extrude", "Extrude", run_extrude)
            .menu(&["Draw", "Modeling", "Extrude"])
            .alias(&["ext"])
            .params(
                "{handle | handles (closed polylines, circles), height (not 0: negative goes down from the elevation)} → {solids: [{handle, volume, editable, message}]} \
                 (the profiles are erased, as AutoCAD's default)",
            )
            .interactive(|_| Ok(Box::new(ExtrudeM::default()))),
        CommandSpec::new("revolve", "Revolve", run_revolve)
            .menu(&["Draw", "Modeling", "Revolve"])
            .alias(&["rev"])
            .params(
                "{handle | handles (closed polylines, circles), axis: [[x,y],[x,y]] (in the profile's plane, not crossing it), angle? (degrees, default 360; \
                 negative turns the other way)} → {solids: [{handle, volume, editable, message}]} (the profiles are erased)",
            )
            .interactive(|_| Ok(Box::new(RevolveM::default()))),
        CommandSpec::new("flatview", "2D Drawing of a View", run_flatview).params(
            "{yaw? | pitch? (degrees, as VIEW3D; default -90, 0: the south façade) | section? ({from: [x, y], to: [x, y]}: the building cut along \
             that plan line, seen from its right), at? ([x, y]: the drawing's lower left corner; default beside the model), name? (the block)} \
             → {block, insert, lines}: the view drawn with its hidden lines left out, as lines in one block in model space (layer A-ELEV, the cut \
             edges of a section thicker), to dimension, annotate and lay out.",
        ),
        CommandSpec::new("flatupdate", "Update 2D Views", run_flatupdate).menu(&["View", "Update 2D Views"]).params(
            "{name? (a block FLATVIEW made; default: all of them)} → {views: [{block, lines}]}: the 2D drawings of views drawn again from the building as it is \
             now, each where it was put; what was drawn over them (dimensions, notes) stays. A view keeps the storeys it was made of: all of them, or the \
             current level alone when the others were hidden",
        ),
        CommandSpec::new("view3d", "3D View", run_view3d)
            .params(
                "{yaw? (degrees from +X, counter-clockwise seen from above; default -45), pitch? (degrees above the ground, -89.9 to 89.9; default 35.26: \
                 the south-east isometric view), width? | height? (pixels, 16 to 4096; default 1200 × 800), background?: dark|white, \
                 style?: realistic|shadedEdges|shaded|hidden|wireframe, perspective?: bool (default false: parallel), section? ({from: [x, y], to: [x, y]}: \
                 the building cut along that plan line, seen from its right; yaw and pitch then follow it)} \
                 → {pngBase64, width, height, triangles, segments, truncated}",
            )
            .noundo(),
    ]
}

fn run_view3d(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("view3d", p, &["yaw", "pitch", "width", "height", "background", "style", "perspective", "section"])?;
    let num = |k: &str, def: f64, lo: f64, hi: f64| match p.get(k) {
        None | Some(Value::Null) => Ok(def),
        Some(v) => v.as_f64().filter(|x| (lo..=hi).contains(x)).ok_or_else(|| bad("view3d", format!("`{k}` must be a number from {lo} to {hi}"))),
    };
    let (yaw, pitch) = (num("yaw", -45.0, -3600.0, 3600.0)?, num("pitch", 35.264, -89.9, 89.9)?);
    let (w, h) = (num("width", 1200.0, 16.0, 4096.0)? as u32, num("height", 800.0, 16.0, 4096.0)? as u32);
    let bg = match p.get("background").and_then(Value::as_str) {
        None | Some("dark") => cadcraft_color::Rgb(33, 40, 48),
        Some("white") => cadcraft_color::Rgb(255, 255, 255),
        Some(o) => return Err(bad("view3d", format!("unknown background `{o}` (dark or white)"))),
    };
    use cadcraft_3d_render::Style;
    let style = match p.get("style").and_then(Value::as_str) {
        None | Some("shadedEdges") => Style::ShadedEdges,
        Some("realistic") => Style::Realistic,
        Some("shaded") => Style::Shaded,
        Some("hidden") => Style::Hidden,
        Some("wireframe") => Style::Wireframe,
        Some(o) => return Err(bad("view3d", format!("unknown style `{o}` (realistic, shadedEdges, shaded, hidden, wireframe)"))),
    };
    let (scene, yaw, pitch) = match section_param("view3d", p)? {
        Some((o, n, side)) => (cadcraft_3d_render::Scene::of_model(s.doc()?).cut(o, n), side, 0.0),
        None => (cadcraft_3d_render::Scene::of_model(s.doc()?), yaw, pitch),
    };
    let mut cam = cadcraft_3d_render::Camera::fit(&scene, yaw, pitch, w, h);
    if p.get("perspective").and_then(Value::as_bool).unwrap_or(false) {
        cam.fov = cadcraft_3d_render::PERSPECTIVE_FOV;
        // ponytail: the fit is the parallel one; near corners grow in perspective, so leave room.
        // An exact fit would project every point from the eye.
        cam.scale *= 0.7;
    }
    let f = cadcraft_3d_render::render_styled(&scene, &cam, w, h, bg, style);
    let mut png = Vec::new();
    cadcraft_render::raster::write_rgba_png(&mut png, f.width, f.height, &f.rgba).ok_or_else(|| EngineError::Other("PNG encoding failed".into()))?;
    Ok(json!({
        "pngBase64": super::file::base64_encode(&png), "width": f.width, "height": f.height,
        "triangles": scene.tris.len(), "segments": scene.segs.len(), "truncated": scene.truncated,
    }))
}

/// A `section` parameter {from, to}: the plane's point and the side cut away (towards the eye,
/// on the line's right), and the yaw that looks at what stays.
fn section_param(cmd: &str, p: &Value) -> Result<Option<(cadcraft_geom::Vec3, cadcraft_geom::Vec3, f64)>> {
    use cadcraft_geom::{Vec2, Vec3};
    let Some(sec) = p.get("section").filter(|v| !v.is_null()) else { return Ok(None) };
    let pt2 = |k: &str| sec.get(k).and_then(point3).map(|[x, y, _]| Vec2::new(x, y));
    let (Some(a), Some(b)) = (pt2("from"), pt2("to")) else { return Err(bad(cmd, "`section` is {from: [x, y], to: [x, y]}")) };
    let d = b - a;
    if d.len() <= 1e-9 {
        return Err(bad(cmd, "a section needs two different points"));
    }
    let back = Vec3::new(d.y, -d.x, 0.0).normalized();
    Ok(Some((Vec3::new(a.x, a.y, 0.0), back, back.y.atan2(back.x).to_degrees())))
}

/// Pixels across the larger side of the view a 2D drawing is taken from: a 10 m façade to 4 mm.
const FLAT_PX: u32 = 3000;
/// Most lines a 2D drawing of a view may hold.
const FLAT_MAX: usize = 200_000;

/// What a 2D drawing of a view shows, kept on its reference ([`cadcraft_3d_render::VIEW_APP`]) so FLATUPDATE draws it again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct FlatView {
    yaw: f64,
    pitch: f64,
    /// The plan line the building is cut along.
    section: Option<([f64; 2], [f64; 2])>,
    /// The place of the view's plane the block's base point stands for.
    base: [f64; 2],
}

impl FlatView {
    fn of(e: &cadcraft_doc::Entity) -> Option<Self> {
        let start = e.common.xdata.iter().position(|t| t.code == 1001 && t.value.trim().eq_ignore_ascii_case(cadcraft_3d_render::VIEW_APP))?;
        let text = e.common.xdata.get(start + 1).filter(|t| t.code == 1000)?;
        let v: Self = serde_json::from_str(&text.value).ok()?;
        let ends = v.section.map_or([0.0; 4], |(a, b)| [a[0], a[1], b[0], b[1]]);
        (v.pitch.abs() < 90.0 && ends.iter().chain(&v.base).all(|x| x.is_finite())).then_some(v)
    }

    fn tags(&self) -> Result<Vec<RawTag>> {
        // A string of extended data holds 255 characters: the lengths keep four decimals.
        let round = |p: [f64; 2]| p.map(|x| (x * 1e4).round() / 1e4);
        let short = Self { section: self.section.map(|(a, b)| (round(a), round(b))), base: round(self.base), ..*self };
        let text = serde_json::to_string(&short).map_err(|e| EngineError::Other(e.to_string()))?;
        Ok(vec![RawTag { code: 1001, value: cadcraft_3d_render::VIEW_APP.into() }, RawTag { code: 1000, value: text }])
    }
}

/// The storey a 2D drawing of a view was made of, when the plan left the others out: the text after [`FlatView`]'s own.
fn level_drawn(e: &cadcraft_doc::Entity) -> Option<String> {
    let start = e.common.xdata.iter().position(|t| t.code == 1001 && t.value.trim().eq_ignore_ascii_case(cadcraft_3d_render::VIEW_APP))?;
    e.common.xdata.get(start + 2).filter(|t| t.code == 1000).map(|t| t.value.clone())
}

/// The building, or one storey of it, whatever the plan shows now.
fn scene_of(d: &Drawing, level: Option<&str>) -> cadcraft_3d_render::Scene {
    let mut d = d.clone();
    d.level_view = cadcraft_doc::LevelView { current: level.unwrap_or_default().into(), others: cadcraft_doc::OtherLevels::Hide };
    cadcraft_3d_render::Scene::of_model(&d)
}

/// A view in lines on its own plane.
struct Flat {
    lines: Vec<(Vec2, Vec2)>,
    /// What a section cuts, closed, to hatch.
    outlines: Vec<Vec<Vec2>>,
    min: Vec2,
}

/// `whole` seen as `v` says, its hidden lines left out.
fn flatten(cmd: &str, whole: &cadcraft_3d_render::Scene, v: &FlatView) -> Result<Flat> {
    let Some((lo, hi)) = whole.bounds() else { return Err(bad(cmd, "the model has nothing to draw")) };
    let cut = match v.section {
        None => None,
        Some((from, to)) => section_param(cmd, &json!({"section": {"from": from, "to": to}}))?.map(|(o, n, _)| whole.cut(o, n)),
    };
    let scene = cut.as_ref().unwrap_or(whole);
    let cam = cadcraft_3d_render::Camera::fit(scene, v.yaw, v.pitch, FLAT_PX, FLAT_PX);
    let (_, right, up) = cam.axes();
    // Only as many pixels as the view spans (the fit centres it), not the whole square.
    let span = |ax: Vec3| {
        let v = scene.tris.iter().flat_map(|t| t.p).chain(scene.segs.iter().flat_map(|g| [g.a, g.b])).map(|q| (q - cam.target).dot(ax).abs());
        ((v.fold(0.0, f64::max) * 2.0 * cam.scale).ceil() as u32 + 8).clamp(16, FLAT_PX)
    };
    let (w, h) = (span(right), span(up));
    let pieces = cadcraft_3d_render::visible_segments(scene, &cam, w, h);
    if pieces.len() > FLAT_MAX {
        return Err(bad(cmd, format!("the view has {} lines, more than {FLAT_MAX}", pieces.len())));
    }
    let flat = |q: Vec3| Vec2::new(q.dot(right), q.dot(up));
    let lines: Vec<(Vec2, Vec2)> =
        pieces.iter().filter(|(.., g)| !g.cut).map(|(a, b, _)| (flat(*a), flat(*b))).filter(|(a, b)| a.dist(*b) > 1e-9).collect();
    // Where a section cuts an object: its outline, closed where it can be, to hatch.
    let mut cuts: std::collections::BTreeMap<u64, Vec<(Vec2, Vec2)>> = std::collections::BTreeMap::new();
    for g in scene.segs.iter().filter(|g| g.cut) {
        cuts.entry(g.handle.0).or_default().push((flat(g.a), flat(g.b)));
    }
    let size = (hi - lo).len().max(1e-9);
    let outlines: Vec<Vec<Vec2>> = cuts.into_values().flat_map(|v| chain(v, size * 1e-7)).collect();
    let min = lines
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .chain(outlines.iter().flatten().copied())
        .reduce(|m, q| Vec2::new(m.x.min(q.x), m.y.min(q.y)))
        .ok_or_else(|| bad(cmd, "nothing shows from there"))?;
    Ok(Flat { lines, outlines, min })
}

/// Draws `flat` in the current space, its point `base` at `at`: the objects made.
fn draw_flat(s: &mut Session, flat: &Flat, base: Vec2, at: Vec2) -> Result<Vec<Handle>> {
    let space = s.space();
    let mm = cadcraft_doc::HvacUnits::of(s.doc()?).mm_per_unit.max(1e-12);
    let d = s.doc_mut()?;
    d.ensure_layer(ELEV_LAYER);
    let common = |bold: bool| cadcraft_doc::Common {
        layer: ELEV_LAYER.into(),
        lineweight: if bold { cadcraft_doc::Lineweight::Mm100(50) } else { cadcraft_doc::Lineweight::ByLayer },
        ..cadcraft_doc::Common::default()
    };
    let put = |q: Vec2| q - base + at;
    let mut handles = Vec::with_capacity(flat.lines.len());
    for (a, b) in &flat.lines {
        let (a, b) = (put(*a), put(*b));
        let line = cadcraft_doc::Line { a: Vec3::new(a.x, a.y, 0.0), b: Vec3::new(b.x, b.y, 0.0) };
        handles.push(d.add(&space, common(false), EntityKind::Line(line))?);
    }
    let mut closed = Vec::new();
    for ring in &flat.outlines {
        let vertices = ring.iter().map(|q| cadcraft_geom::PolyVertex { p: put(*q), ..cadcraft_geom::PolyVertex::default() }).collect();
        let pl = cadcraft_doc::LwPolyline { vertices, closed: true, const_width: 0.0, elevation: 0.0, plinegen: false };
        let h = d.add(&space, common(true), EntityKind::LwPolyline(pl))?;
        closed.push(h.hex());
        handles.push(h);
    }
    if !closed.is_empty() {
        // The cut parts hatched, lines about 50 mm apart.
        // The drawing lies on the ground, also while a façade or a section is on screen and commands draw in its plane.
        let in_plane = std::mem::replace(&mut s.plane_draw, false);
        let r = s.execute("hatch", &json!({"handles": closed, "pattern": "ANSI31", "scale": 50.0 / mm / 3.175, "associative": false}));
        s.plane_draw = in_plane;
        let r = r?;
        handles.extend(r["handles"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(Handle::parse_hex));
    }
    Ok(handles)
}

fn run_flatview(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "flatview";
    reject_unknown_params(CMD, p, &["yaw", "pitch", "section", "at", "name"])?;
    let num = |k: &str, def: f64, lo: f64, hi: f64| match p.get(k) {
        None | Some(Value::Null) => Ok(def),
        Some(v) => v.as_f64().filter(|x| (lo..=hi).contains(x)).ok_or_else(|| bad(CMD, format!("`{k}` must be a number from {lo} to {hi}"))),
    };
    let pt2 = |v: &Value| point3(v).map(|[x, y, _]| Vec2::new(x, y));
    let mut view = FlatView { yaw: num("yaw", -90.0, -3600.0, 3600.0)?, pitch: num("pitch", 0.0, -89.9, 89.9)?, section: None, base: [0.0; 2] };
    if let Some((.., side)) = section_param(CMD, p)? {
        let end = |k: &str| p["section"].get(k).and_then(point3).map(|[x, y, _]| [x, y]);
        (view.yaw, view.pitch, view.section) = (side, 0.0, end("from").zip(end("to")));
    }
    let whole = cadcraft_3d_render::Scene::of_model(s.doc()?);
    let flat = flatten(CMD, &whole, &view)?;
    view.base = [flat.min.x, flat.min.y];
    let at = match p.get("at") {
        None | Some(Value::Null) => {
            let (lo, hi) = whole.bounds().unwrap_or_default();
            Vec2::new(hi.x + (hi.x - lo.x).max(hi.y - lo.y) * 0.2, lo.y)
        }
        Some(v) => pt2(v).ok_or_else(|| bad(CMD, "`at` is [x, y]"))?,
    };
    let name = match p.get("name").and_then(Value::as_str) {
        Some(n) => n.trim().to_string(),
        None => {
            let d = s.doc()?;
            (1..).map(|k| format!("VIEW-{k}")).find(|n| d.block(n).is_none()).unwrap_or_default()
        }
    };
    let handles = draw_flat(s, &flat, flat.min, at)?;
    let handles: Vec<String> = handles.iter().map(|h| h.hex()).collect();
    let r = s.execute("block", &json!({"name": name, "base": [at.x, at.y], "handles": handles, "keep": "convert"}))?;
    if let Some(h) = r["insert"].as_str().and_then(Handle::parse_hex) {
        let mut tags = view.tags()?;
        let d = s.doc()?;
        if let Some(l) = d.current_level().filter(|_| d.level_view.others == cadcraft_doc::OtherLevels::Hide) {
            tags.push(RawTag { code: 1000, value: l.name.clone() });
        }
        s.doc_mut()?.modify_entity(h, |e| e.common.xdata.extend(tags))?;
    }
    Ok(json!({"block": r["block"], "insert": r["insert"], "lines": flat.lines.len() + flat.outlines.len()}))
}

/// The 2D drawings of views, drawn again from the building as it is now; each stays where it was put, with what was drawn over it.
fn run_flatupdate(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "flatupdate";
    reject_unknown_params(CMD, p, &["name"])?;
    let only = p.get("name").and_then(Value::as_str).map(str::trim);
    let d = s.doc()?;
    let mut views: Vec<(String, FlatView, Option<String>)> = Vec::new();
    for e in d.model.iter() {
        let EntityKind::Insert(i) = &e.kind else { continue };
        let wanted = only.is_none_or(|n| n.eq_ignore_ascii_case(&i.block)) && !views.iter().any(|v| v.0.eq_ignore_ascii_case(&i.block));
        if let Some(v) = FlatView::of(e).filter(|_| wanted) {
            views.push((i.block.clone(), v, level_drawn(e)));
        }
    }
    if let Some(n) = only.filter(|_| views.is_empty()) {
        return Err(bad(CMD, format!("{n} is not a 2D drawing of a view")));
    }
    if views.is_empty() {
        return Ok(json!({"views": []}));
    }
    // All of them first: a view that shows nothing any more leaves the drawing as it was.
    let mut scenes: HashMap<Option<&str>, cadcraft_3d_render::Scene> = HashMap::new();
    let mut flats = Vec::with_capacity(views.len());
    for (_, v, level) in &views {
        let level = level.as_deref();
        flats.push(flatten(CMD, scenes.entry(level).or_insert_with(|| scene_of(d, level)), v)?);
    }
    let selected = s.selection();
    let mut done = Vec::new();
    for ((name, v, _), flat) in views.iter().zip(&flats) {
        let base = Vec2::new(v.base[0], v.base[1]);
        let handles = draw_flat(s, flat, base, Vec2::ZERO)?;
        super::blocks::make_block(s, name, Vec2::ZERO, &handles, super::blocks::Keep::Retain, "")?;
        let d = s.doc_mut()?;
        for h in handles {
            d.remove_entity(h);
        }
        done.push(json!({"block": name, "lines": flat.lines.len() + flat.outlines.len()}));
    }
    s.set_selection(selected);
    Ok(json!({"views": done}))
}

/// `segs` joined end to end into closed rings (points `eps` apart are one); pieces that close
/// nothing are left out.
fn chain(mut segs: Vec<(cadcraft_geom::Vec2, cadcraft_geom::Vec2)>, eps: f64) -> Vec<Vec<cadcraft_geom::Vec2>> {
    let mut rings = Vec::new();
    while let Some((a, b)) = segs.pop() {
        let mut ring = vec![a, b];
        while let Some(&end) = ring.last() {
            let Some(k) = segs.iter().position(|(p, q)| p.dist(end) <= eps || q.dist(end) <= eps) else { break };
            let (p, q) = segs.swap_remove(k);
            ring.push(if p.dist(end) <= eps { q } else { p });
            if ring.last().is_some_and(|l| l.dist(a) <= eps) {
                ring.pop();
                if ring.len() >= 3 {
                    rings.push(ring);
                }
                break;
            }
        }
    }
    rings
}

/// The layer 2D drawings of views go on.
const ELEV_LAYER: &str = "A-ELEV";

fn point3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array().filter(|a| a.len() == 2 || a.len() == 3)?;
    let c = |i: usize| a.get(i).map_or(Some(0.0), Value::as_f64).filter(|x| x.is_finite());
    Some([c(0)?, c(1)?, c(2)?])
}

fn run_box(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("box", p, &["corner", "length", "width", "height"])?;
    let corner = p.get("corner").and_then(point3).ok_or_else(|| bad("box", "`corner` must be [x,y] or [x,y,z]"))?;
    let size = [f64_req("box", p, "length")?, f64_req("box", p, "width")?, f64_req("box", p, "height")?];
    add_box(s, corner, size)
}

/// Makes the solid with the kernel (which checks the sizes) and adds it to the drawing, with
/// the properties of `like` when given (a boolean's first solid), or the current ones.
fn put(s: &mut Session, cmd: &str, recipe: Recipe, like: Option<Handle>) -> Result<Value> {
    let solid = recipe.build().map_err(|e| bad(cmd, e.to_string()))?;
    let volume = solid.volume().map_err(kernel)?;
    let mesh = polyface(&solid.mesh(CHORD).map_err(kernel)?)?;
    let xdata = xdata_of(&recipe, &mesh);
    let kept = xdata.is_some();
    let kind = EntityKind::PolyfaceMesh(mesh);
    let h = match like.and_then(|h| Some((s.doc().ok()?.space_of(h)?, s.doc().ok()?.entity(h)?.common.clone()))) {
        Some((space, common)) => s.doc_mut()?.add(&space, cadcraft_doc::Common { xdata: Vec::new(), ..common }, kind)?,
        None => s.add_entity(kind)?,
    };
    // On the level of the object it is made from, or the current one.
    let level = match like {
        Some(l) => s.doc()?.entity(l).and_then(|e| cadcraft_doc::level_of(e)),
        None => s.doc()?.entity(h).and_then(|e| cadcraft_doc::level_of(e)),
    }
    .unwrap_or_default();
    s.doc_mut()?.modify_entity(h, |e| e.common.xdata = cadcraft_doc::with_level(&xdata.unwrap_or_default(), &level))?;
    let message = if kept { "" } else { "This solid is too complex to keep its recipe: it is saved as a mesh." };
    Ok(json!({ "handle": h.hex(), "volume": volume, "editable": kept, "message": message }))
}

fn add_box(s: &mut Session, corner: [f64; 3], size: [f64; 3]) -> Result<Value> {
    put(s, "box", Recipe::Box { corner, size }, None)
}

/// UNION, SUBTRACT, INTERSECT on the solids among `from` (and `tools`, for SUBTRACT): `None`
/// when there is none, so the region commands go on with the rest.
pub(crate) fn combine(s: &mut Session, from: &[Handle], tools: &[Handle], op: Op) -> Result<Option<Value>> {
    let d = s.doc()?;
    let solids = |hs: &[Handle]| hs.iter().filter_map(|h| recipe_of(d, *h).map(|r| r.map(|r| (*h, r)))).collect::<Result<Vec<_>>>();
    let (mut a, mut b) = (solids(from)?, solids(tools)?);
    if a.is_empty() && b.is_empty() {
        return Ok(None);
    }
    // Solids of several levels meet where they stand: heights from the first one's floor.
    let floor = |h: Handle| d.entity(h).map_or(0.0, |e| cadcraft_3d_render::floor_of(d, e));
    if let Some(f0) = a.first().map(|(h, _)| floor(*h)) {
        a.iter_mut().chain(b.iter_mut()).for_each(|(h, r)| r.moved([0.0, 0.0, floor(*h) - f0]));
    }
    let (cmd, recipe) = match op {
        Op::Union | Op::Intersect if a.len() < 2 => return Err(EngineError::Other("Select at least two solids.".into())),
        Op::Subtract if a.is_empty() || b.is_empty() => {
            return Err(EngineError::Other("Select solids to subtract from, then solids to subtract.".into()));
        }
        Op::Union => ("union", Recipe::Union { of: a.iter().map(|(_, r)| r.clone()).collect() }),
        Op::Intersect => ("intersect", Recipe::Intersect { of: a.iter().map(|(_, r)| r.clone()).collect() }),
        Op::Subtract => {
            let from = if a.len() == 1 { a[0].1.clone() } else { Recipe::Union { of: a.iter().map(|(_, r)| r.clone()).collect() } };
            ("subtract", Recipe::Subtract { from: Box::new(from), tools: b.iter().map(|(_, r)| r.clone()).collect() })
        }
    };
    // Made first: a failed boolean leaves the solids as they were.
    let r = put(s, cmd, recipe, Some(a[0].0))?;
    let d = s.doc_mut()?;
    for (h, _) in a.iter().chain(&b) {
        d.remove_entity(*h);
    }
    s.set_selection(Vec::new());
    Ok(Some(r))
}

/// UNION (or INTERSECT) on the solids among `hs`, as [`combine`].
pub(crate) fn fold(s: &mut Session, hs: &[Handle], union: bool) -> Result<Option<Value>> {
    combine(s, hs, &[], if union { Op::Union } else { Op::Intersect })
}

/// MASSPROP on the solids among `hs`: volume (the kernel's, exact), bounding box and centroid
/// (from the display mesh, within its chord); `None` when there is none, so regions go on.
pub(crate) fn massprop(s: &Session, hs: &[Handle]) -> Result<Option<Value>> {
    let d = s.doc()?;
    let solids: Vec<(Handle, Recipe)> = hs.iter().filter_map(|h| recipe_of(d, *h).map(|r| r.map(|r| (*h, r)))).collect::<Result<_>>()?;
    if solids.is_empty() {
        return Ok(None);
    }
    let f = |v: f64| super::inquiry::fmt_d(s, v);
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    for (h, r) in solids {
        let solid = r.build()?;
        let volume = solid.volume().map_err(kernel)?;
        let m = solid.mesh(CHORD).map_err(kernel)?;
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &m.positions {
            for i in 0..3 {
                (lo[i], hi[i]) = (lo[i].min(p[i]), hi[i].max(p[i]));
            }
        }
        // The centroid of a closed mesh: each triangle's tetrahedron to the origin, signed.
        let (mut v6, mut c) = (0.0, [0.0; 3]);
        for t in &m.triangles {
            let [a, b, q] = t.map(|i| m.positions.get(i as usize).copied().unwrap_or_default());
            let w = dot(a, cross(b, q));
            v6 += w;
            (0..3).for_each(|i| c[i] += w * (a[i] + b[i] + q[i]) / 4.0);
        }
        let c = if v6.abs() > 0.0 { c.map(|x| x / v6) } else { [0.0; 3] };
        out.push(json!({ "handle": h.hex(), "volume": volume, "boundingBox": [lo, hi], "centroid": c }));
        lines.push(format!(
            "----------------   SOLIDS    ----------------\nMass (density 1):        {}\nVolume:                  {}\nBounding box:         X: {}  --  {}\n                      Y: {}  --  {}\n                      Z: {}  --  {}\nCentroid:             X: {}\n                      Y: {}\n                      Z: {}",
            f(volume),
            f(volume),
            f(lo[0]),
            f(hi[0]),
            f(lo[1]),
            f(hi[1]),
            f(lo[2]),
            f(hi[2]),
            f(c[0]),
            f(c[1]),
            f(c[2]),
        ));
    }
    Ok(Some(json!({ "solids": out, "message": lines.join("\n") })))
}

#[derive(Clone, Copy)]
pub(crate) enum Op {
    Union,
    Subtract,
    Intersect,
}

fn run_cylinder(s: &mut Session, p: &Value) -> Result<Value> {
    round(s, "cylinder", p, false)
}

fn run_cone(s: &mut Session, p: &Value) -> Result<Value> {
    round(s, "cone", p, true)
}

/// CYLINDER and CONE: {center, radius, height, top? (CONE: the top radius, default 0)}.
fn round(s: &mut Session, cmd: &str, p: &Value, cone: bool) -> Result<Value> {
    reject_unknown_params(cmd, p, if cone { &["center", "radius", "top", "height"] } else { &["center", "radius", "height"] })?;
    let base = p.get("center").and_then(point3).ok_or_else(|| bad(cmd, "`center` must be [x,y] or [x,y,z]"))?;
    let (radius, height) = (f64_req(cmd, p, "radius")?, f64_req(cmd, p, "height")?);
    let top = if cone { p.get("top").and_then(Value::as_f64).unwrap_or(0.0) } else { radius };
    put(s, cmd, cone_of(base, radius, top, height), None)
}

/// A cone down from `base` for a negative height, as AutoCAD draws it.
fn cone_of(base: [f64; 3], radius: f64, top: f64, height: f64) -> Recipe {
    if height < 0.0 {
        Recipe::Cone { base: [base[0], base[1], base[2] + height], radius: top, top: radius, height: -height }
    } else {
        Recipe::Cone { base, radius, top, height }
    }
}

fn run_sphere(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("sphere", p, &["center", "radius"])?;
    let center = p.get("center").and_then(point3).ok_or_else(|| bad("sphere", "`center` must be [x,y] or [x,y,z]"))?;
    put(s, "sphere", Recipe::Sphere { center, radius: f64_req("sphere", p, "radius")? }, None)
}

fn run_extrude(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("extrude", p, &["handle", "handles", "height"])?;
    let hs = super::arch::handles_param("extrude", p)?;
    let height = f64_req("extrude", p, "height")?;
    extrude(s, &hs, height)
}

/// Each closed polyline (straight sides) or circle among `hs` extruded `height` up (down when
/// negative) from its elevation; the profiles are erased, as AutoCAD does by default (DELOBJ).
fn extrude(s: &mut Session, hs: &[Handle], height: f64) -> Result<Value> {
    if !(height.is_finite() && height != 0.0) {
        return Err(bad("extrude", "the height must not be 0"));
    }
    let d = s.doc()?;
    let mut made = Vec::new();
    for &h in hs {
        let Some(e) = d.entity(h) else { continue };
        let (z, lift) = (0.0_f64.min(height), 0.0_f64.max(height));
        let recipe = match (&e.kind, profile_of(&e.kind)) {
            (EntityKind::Circle(c), _) => cone_of([c.center.x, c.center.y, c.center.z], c.radius, c.radius, height),
            (_, Some(p)) => Recipe::Extrude { outline: p.outline, z0: p.z + z, z1: p.z + lift, sweeps: p.sweeps },
            // Drawn on a tilted work plane: extruded square to its plane.
            (EntityKind::Polyline3d(pl), _) => {
                let Some((f, outline)) = super::workplane::plane_of(pl) else { continue };
                let row = |v: cadcraft_geom::Vec3, w: f64| [v.x, v.y, v.z, w];
                let m = [row(f.x, 0.0), row(f.y, 0.0), row(f.z(), 0.0), row(f.origin, 1.0)];
                Recipe::Placed { m, of: Box::new(Recipe::Extrude { outline, z0: z, z1: lift, sweeps: Vec::new() }) }
            }
            _ => continue,
        };
        made.push((h, recipe));
    }
    if made.is_empty() {
        return Err(EngineError::Other("Select closed polylines or circles (or closed 3D polylines in one plane).".into()));
    }
    let mut out = Vec::new();
    for (h, recipe) in made {
        let r = put(s, "extrude", recipe, Some(h))?;
        s.doc_mut()?.remove_entity(h);
        out.push(r);
    }
    s.set_selection(Vec::new());
    Ok(json!({ "solids": out }))
}

/// A profile in plan: its points, the angle of the arc from each to the next (empty: all
/// straight), its elevation.
struct Profile {
    outline: Vec<[f64; 2]>,
    sweeps: Vec<f64>,
    z: f64,
}

/// The profile of a closed polyline or a circle (two half circles), if `k` is one.
fn profile_of(k: &EntityKind) -> Option<Profile> {
    match k {
        EntityKind::Circle(c) => {
            let (x, y, r) = (c.center.x, c.center.y, c.radius);
            Some(Profile { outline: vec![[x + r, y], [x - r, y]], sweeps: vec![std::f64::consts::PI; 2], z: c.center.z })
        }
        EntityKind::LwPolyline(pl) => {
            let mut v = pl.vertices.clone();
            if !pl.closed && v.len() > 2 && v.first().map(|f| f.p) == v.last().map(|l| l.p) {
                v.pop();
            } else if !pl.closed {
                return None;
            }
            let sweeps: Vec<f64> = v.iter().map(|q| 4.0 * q.bulge.atan()).collect();
            let sweeps = if sweeps.iter().all(|a| *a == 0.0) { Vec::new() } else { sweeps };
            Some(Profile { outline: v.iter().map(|q| [q.p.x, q.p.y]).collect(), sweeps, z: pl.elevation })
        }
        _ => None,
    }
}

fn with_sweeps(outline: &[[f64; 2]], sweeps: &[f64]) -> Vec<([f64; 2], f64)> {
    outline.iter().enumerate().map(|(i, p)| (*p, sweeps.get(i).copied().unwrap_or(0.0))).collect()
}

fn run_revolve(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("revolve", p, &["handle", "handles", "axis", "angle"])?;
    let hs = super::arch::handles_param("revolve", p)?;
    let axis = p.get("axis").and_then(Value::as_array).filter(|a| a.len() == 2).and_then(|a| Some([point3(&a[0])?, point3(&a[1])?]));
    let [a, b] = axis.ok_or_else(|| bad("revolve", "`axis` must be two points [[x,y],[x,y]]"))?;
    let angle = match p.get("angle") {
        None | Some(Value::Null) => 360.0,
        Some(v) => v.as_f64().ok_or_else(|| bad("revolve", "`angle` must be a number of degrees"))?,
    };
    revolve(s, &hs, Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]), angle)
}

/// Each closed polyline or circle among `hs` turned `degrees` (right-handed, negative the
/// other way) about the axis from `a` to `b` in its plane; the profiles are erased.
fn revolve(s: &mut Session, hs: &[Handle], a: Vec2, b: Vec2, degrees: f64) -> Result<Value> {
    if !(degrees.is_finite() && degrees != 0.0 && degrees.abs() <= 360.0) {
        return Err(bad("revolve", "the angle must not be 0, and at most 360 degrees either way"));
    }
    if a.dist(b) <= 1e-9 {
        return Err(bad("revolve", "the axis needs two different points"));
    }
    let d = s.doc()?;
    let (dx, dy) = if degrees > 0.0 { (b.x - a.x, b.y - a.y) } else { (a.x - b.x, a.y - b.y) };
    let made: Vec<(Handle, Recipe)> = hs
        .iter()
        .filter_map(|&h| {
            let p = profile_of(&d.entity(h)?.kind)?;
            Some((
                h,
                Recipe::Revolve {
                    outline: p.outline,
                    sweeps: p.sweeps,
                    z: p.z,
                    from: [a.x, a.y, p.z],
                    dir: [dx, dy, 0.0],
                    angle: degrees.abs().to_radians(),
                },
            ))
        })
        .collect();
    if made.is_empty() {
        return Err(EngineError::Other("Select closed polylines or circles (or closed 3D polylines in one plane).".into()));
    }
    let mut out = Vec::new();
    for (h, recipe) in made {
        let r = put(s, "revolve", recipe, Some(h))?;
        s.doc_mut()?.remove_entity(h);
        out.push(r);
    }
    s.set_selection(Vec::new());
    Ok(json!({ "solids": out }))
}

fn kernel(e: cadcraft_3d_kernel::Error) -> EngineError {
    EngineError::Other(e.to_string())
}

/// The mesh as a polyface: one triangle per face record, the edges inside one face of the solid
/// hidden (a negative index), so a box shows its twelve edges and not its triangles.
fn polyface(m: &Mesh) -> Result<PolyfaceMesh> {
    let ix = |i: u32| i32::try_from(i).ok().and_then(|i| i.checked_add(1)).ok_or_else(|| EngineError::Other("mesh too large".into()));
    // Vertices met by position: a round face's seam has its vertices twice, and is no edge.
    let mut at: HashMap<[u64; 3], u32> = HashMap::new();
    let same: Vec<u32> = m.positions.iter().enumerate().map(|(i, p)| *at.entry(p.map(f64::to_bits)).or_insert(i as u32)).collect();
    let key = |a: u32, b: u32| {
        let (a, b) = (same.get(a as usize).copied().unwrap_or(a), same.get(b as usize).copied().unwrap_or(b));
        (a.min(b), a.max(b))
    };
    let mut faces_of_edge: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (t, f) in m.triangles.iter().zip(&m.tri_face) {
        for k in 0..3 {
            faces_of_edge.entry(key(t[k], t[(k + 1) % 3])).or_default().push(*f);
        }
    }
    let inner = |a: u32, b: u32| faces_of_edge.get(&key(a, b)).is_some_and(|fs| fs.len() == 2 && fs[0] == fs[1]);
    let mut faces = Vec::with_capacity(m.triangles.len());
    for t in &m.triangles {
        let mut f = [0i32; 4];
        for k in 0..3 {
            // The sign of a vertex hides the edge that starts at it.
            let v = ix(t[k])?;
            f[k] = if inner(t[k], t[(k + 1) % 3]) { -v } else { v };
        }
        faces.push(f);
    }
    Ok(PolyfaceMesh { vertices: m.positions.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect(), faces })
}

/// BOX at the command line: first corner, other corner (in plan), height.
#[derive(Default)]
struct BoxM {
    first: Option<[f64; 3]>,
    other: Option<[f64; 2]>,
}

impl Interactive for BoxM {
    fn name(&self) -> &'static str {
        "BOX"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.first, self.other) {
            (None, _) => Prompt::new("Specify first corner", Accept::POINT),
            (Some(f), None) => Prompt::new("Specify other corner", Accept::POINT).corner(cadcraft_geom::Vec2::new(f[0], f[1])).xy(),
            (Some(_), Some(_)) => Prompt::new("Specify height", Accept::NUMBER),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match (i, self.first, self.other) {
            (Input::Cancel | Input::Enter, _, _) => Ok(Step::Cancel),
            (Input::Point(p), None, _) => {
                self.first = Some([p.x, p.y, s.point_z()]);
                Ok(Step::Continue)
            }
            (Input::Point(p), Some(f), None) => {
                // Refused here, not at the height: a corner in line with the first makes no box.
                if (p.x - f[0]).abs() < 1e-9 || (p.y - f[1]).abs() < 1e-9 {
                    return Err(EngineError::Other("The other corner must not be in line with the first.".into()));
                }
                self.other = Some([p.x, p.y]);
                Ok(Step::Continue)
            }
            (Input::Text(t), Some(f), Some(o)) => {
                let h = number(&t).filter(|h| *h > 0.0).ok_or_else(|| EngineError::Other("Requires a positive height.".into()))?;
                let corner = [f[0].min(o[0]), f[1].min(o[1]), f[2]];
                add_box(s, corner, [(o[0] - f[0]).abs(), (o[1] - f[1]).abs(), h])?;
                Ok(Step::Done)
            }
            _ => Ok(Step::Continue),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Cylinder,
    Cone,
    Sphere,
}

/// CYLINDER, CONE, SPHERE at the command line: centre, radius (typed or a point), then height.
struct RoundM {
    shape: Shape,
    center: Option<[f64; 3]>,
    radius: Option<f64>,
}

impl RoundM {
    fn new(shape: Shape) -> Self {
        RoundM { shape, center: None, radius: None }
    }
}

impl Interactive for RoundM {
    fn name(&self) -> &'static str {
        match self.shape {
            Shape::Cylinder => "CYLINDER",
            Shape::Cone => "CONE",
            Shape::Sphere => "SPHERE",
        }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.center, self.radius) {
            (None, _) if self.shape == Shape::Sphere => Prompt::new("Specify center point", Accept::POINT),
            (None, _) => Prompt::new("Specify center point of base", Accept::POINT),
            (Some(c), None) => {
                let m = if self.shape == Shape::Sphere { "Specify radius" } else { "Specify base radius" };
                Prompt::new(m, Accept::POINT_OR_NUMBER).base(Vec2::new(c[0], c[1]))
            }
            (Some(_), Some(_)) => Prompt::new("Specify height", Accept::NUMBER),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(c) = self.center else {
            return match i {
                Input::Point(p) => {
                    self.center = Some([p.x, p.y, s.point_z()]);
                    Ok(Step::Continue)
                }
                Input::Cancel | Input::Enter => Ok(Step::Cancel),
                _ => Ok(Step::Continue),
            };
        };
        let positive = |v: Option<f64>, what: &str| v.filter(|v| *v > 0.0).ok_or_else(|| EngineError::Other(format!("Requires a positive {what}.")));
        match (i, self.radius) {
            (Input::Cancel | Input::Enter, _) => Ok(Step::Cancel),
            (Input::Point(p), None) => self.radius_is(s, c, positive(Some(p.dist(Vec2::new(c[0], c[1]))), "radius")?),
            (Input::Text(t), None) => self.radius_is(s, c, positive(number(&t), "radius")?),
            (Input::Text(t), Some(r)) => {
                let h = number(&t).filter(|h| *h != 0.0).ok_or_else(|| EngineError::Other("Requires a height other than 0.".into()))?;
                let top = if self.shape == Shape::Cone { 0.0 } else { r };
                put(s, if top == 0.0 { "cone" } else { "cylinder" }, cone_of(c, r, top, h), None)?;
                Ok(Step::Done)
            }
            _ => Ok(Step::Continue),
        }
    }
}

impl RoundM {
    fn radius_is(&mut self, s: &mut Session, c: [f64; 3], r: f64) -> Result<Step> {
        if self.shape == Shape::Sphere {
            put(s, "sphere", Recipe::Sphere { center: c, radius: r }, None)?;
            return Ok(Step::Done);
        }
        self.radius = Some(r);
        Ok(Step::Continue)
    }
}

/// EXTRUDE at the command line: the profiles, then the height.
#[derive(Default)]
struct ExtrudeM {
    sel: SelectPhase,
    picked: Option<Vec<Handle>>,
}

impl Interactive for ExtrudeM {
    fn name(&self) -> &'static str {
        "EXTRUDE"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.sel = SelectPhase::begin(s);
        if self.sel.done {
            self.picked = Some(self.sel.picked.clone());
        }
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.picked {
            None => self.sel.prompt(),
            Some(_) => Prompt::new("Specify height of extrusion", Accept::NUMBER),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(hs) = &self.picked else {
            return match self.sel.feed(s, &i)? {
                SelOutcome::More => Ok(Step::Continue),
                SelOutcome::Empty => Ok(Step::Done),
                SelOutcome::Done(hs) => {
                    self.picked = Some(hs);
                    Ok(Step::Continue)
                }
            };
        };
        match i {
            Input::Cancel | Input::Enter => Ok(Step::Cancel),
            Input::Text(t) => {
                let h = number(&t).filter(|h| *h != 0.0).ok_or_else(|| EngineError::Other("Requires a height other than 0.".into()))?;
                extrude(s, &hs.clone(), h)?;
                Ok(Step::Done)
            }
            _ => Ok(Step::Continue),
        }
    }
}

/// REVOLVE at the command line: the profiles, the axis's two points, the angle (Enter: 360).
#[derive(Default)]
struct RevolveM {
    sel: SelectPhase,
    picked: Option<Vec<Handle>>,
    from: Option<Vec2>,
    to: Option<Vec2>,
}

impl Interactive for RevolveM {
    fn name(&self) -> &'static str {
        "REVOLVE"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.sel = SelectPhase::begin(s);
        if self.sel.done {
            self.picked = Some(self.sel.picked.clone());
        }
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (&self.picked, self.from, self.to) {
            (None, _, _) => self.sel.prompt(),
            (Some(_), None, _) => Prompt::new("Specify axis start point", Accept::POINT),
            (Some(_), Some(f), None) => Prompt::new("Specify axis endpoint", Accept::POINT).base(f),
            _ => Prompt::new("Specify angle of revolution <360>", Accept::NUMBER),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(hs) = self.picked.clone() else {
            return match self.sel.feed(s, &i)? {
                SelOutcome::More => Ok(Step::Continue),
                SelOutcome::Empty => Ok(Step::Done),
                SelOutcome::Done(hs) => {
                    self.picked = Some(hs);
                    Ok(Step::Continue)
                }
            };
        };
        match (i, self.from, self.to) {
            (Input::Cancel, _, _) | (Input::Enter, None, _) | (Input::Enter, Some(_), None) => Ok(Step::Cancel),
            (Input::Point(p), None, _) => {
                self.from = Some(p);
                Ok(Step::Continue)
            }
            (Input::Point(p), Some(f), None) => {
                if p.dist(f) <= 1e-9 {
                    return Err(EngineError::Other("The axis needs two different points.".into()));
                }
                self.to = Some(p);
                Ok(Step::Continue)
            }
            (Input::Enter, Some(f), Some(t)) => revolve(s, &hs, f, t, 360.0).map(|_| Step::Done),
            (Input::Text(x), Some(f), Some(t)) => {
                let a = number(&x).ok_or_else(|| EngineError::Other("Requires an angle in degrees.".into()))?;
                revolve(s, &hs, f, t, a).map(|_| Step::Done)
            }
            _ => Ok(Step::Continue),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn box_adds_a_closed_polyface_with_its_volume() {
        let mut s = Session::new();
        let r = s.execute("box", &json!({"corner": [0, 0, 100], "length": 4000, "width": 200, "height": 2500})).unwrap();
        assert!((r["volume"].as_f64().unwrap() - 2.0e9).abs() < 1.0);
        assert!(s.execute("box", &json!({"corner": [0, 0], "length": 0, "width": 1, "height": 1})).is_err());
        assert!(s.execute("box", &json!({"corner": [0, 0], "length": 1, "width": 1, "height": 1, "colour": 1})).is_err());
    }

    /// At the command line: a corner in line with the first is refused at once (ortho on made
    /// one before, and the box failed only at the height); a typed height makes the box.
    #[test]
    fn box_at_the_command_line() {
        use crate::Input;
        use cadcraft_geom::Vec2;
        let mut s = Session::new();
        s.settings.orthomode = true;
        s.start("box").unwrap();
        s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
        assert!(s.current_prompt().unwrap().corner, "the other corner is a window corner: ortho does not apply");
        s.input(Input::Point(Vec2::new(1000.0, 0.0))).ok();
        assert_eq!(s.current_prompt().unwrap().message, "Specify other corner", "a flat corner is asked again");
        s.input(Input::Point(Vec2::new(1000.0, 600.0))).unwrap();
        assert_eq!(s.current_prompt().unwrap().message, "Specify height");
        s.input(Input::Text("500".into())).unwrap();
        assert!(s.current_prompt().is_none());
        assert_eq!(s.state().unwrap().undo.len(), 1, "one box, one undo step");
    }

    /// A box's mesh as a polyface shows its 12 edges: each triangle hides the face diagonal.
    #[test]
    fn polyface_hides_the_edges_inside_a_face() {
        let m = cadcraft_3d_kernel::Solid::cuboid([0.0; 3], [1.0, 2.0, 3.0]).and_then(|b| b.mesh(0.5)).unwrap();
        let p = super::polyface(&m).unwrap();
        let hidden = p.faces.iter().flatten().filter(|i| **i < 0).count();
        assert_eq!((p.faces.len(), hidden), (12, 12));
    }

    /// A wall with a door, seen from the front: the wall is cut and the door stands in the gap.
    #[test]
    fn a_door_is_a_hole_in_the_wall_seen_in_3d() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        let w = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "height": 2500, "justification": "center"})).unwrap();
        let door = s.execute("openingadd", &json!({"at": [2000, 0], "type": "door", "width": 900, "height": 2100})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (lo, hi) = scene.bounds().unwrap();
        assert!(hi.z - lo.z >= 2400.0, "the wall stands up: {lo:?} {hi:?}");
        let cam = cadcraft_3d_render::Camera { target: cadcraft_geom::Vec3::new(2000.0, 0.0, 1250.0), yaw: -90.0, pitch: 0.0, scale: 0.1, fov: 0.0 };
        let f = cadcraft_3d_render::render(&scene, &cam, 500, 300, cadcraft_color::Rgb(0, 0, 0));
        // 0.1 px/mm: the door's middle (1 m up) and the wall beside it (1.5 m to the left).
        let (cx, cy) = (250, 150 + 25);
        assert_eq!(f.picked(cx, cy).map(|h| h.hex()).as_deref(), door["handle"].as_str(), "the door, not the wall");
        assert_eq!(f.picked(cx - 150, cy).map(|h| h.hex()).as_deref(), w["handle"].as_str(), "the wall beside it");
        let r = s.execute("view3d", &json!({"width": 64, "height": 48})).unwrap();
        assert!(r["pngBase64"].as_str().is_some_and(|b| b.len() > 100) && r["triangles"].as_u64() > Some(0));
    }

    /// A façade drawn flat: a block of lines beside the model, the window's outline in it; one
    /// undo takes it away.
    #[test]
    fn a_view_is_drawn_flat_beside_the_model_in_one_step() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        s.execute("openingadd", &json!({"at": [2000, 0], "type": "window"})).unwrap();
        let before = s.doc().unwrap().model.len();
        let r = s.execute("flatview", &json!({"at": [20000, 0]})).unwrap();
        assert!(r["lines"].as_u64().unwrap() > 8, "{r}");
        let d = s.doc().unwrap();
        assert_eq!(d.model.len(), before + 1, "one block reference");
        let b = d.block(r["block"].as_str().unwrap()).unwrap();
        let xs: Vec<f64> = b
            .entities
            .iter()
            .filter_map(|e| if let cadcraft_doc::EntityKind::Line(l) = &e.kind { Some([l.a.x, l.b.x]) } else { None })
            .flatten()
            .collect();
        let (x0, x1) = (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max));
        assert!((x0 - 20000.0).abs() < 1.0 && x1 - x0 > 7000.0 && x1 - x0 < 9000.0, "the façade's width, from `at`: {x0}..{x1}");
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(s.doc().unwrap().model.len(), before, "one undo");
    }

    /// A façade drawn flat follows the building when it is updated: a window more shows, the drawing stays where it was moved to and does
    /// not show in itself; one undo takes the update back.
    #[test]
    fn a_flat_view_follows_the_building() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        let r = s.execute("flatview", &json!({})).unwrap();
        let name = r["block"].as_str().unwrap().to_string();
        s.execute("move", &json!({"handles": [r["insert"]], "from": [0, 0], "to": [500, 700]})).unwrap();
        let state = |s: &Session| {
            let d = s.doc().unwrap();
            let b = d.block(&name).unwrap();
            let low = b
                .entities
                .iter()
                .filter_map(|e| if let cadcraft_doc::EntityKind::Line(l) = &e.kind { Some(l.a.x.min(l.b.x) - b.base.x) } else { None });
            let at = d.model.iter().find_map(|e| if let cadcraft_doc::EntityKind::Insert(i) = &e.kind { Some(i.insert) } else { None }).unwrap();
            (b.entities.len(), low.fold(f64::MAX, f64::min), at, d.model.len())
        };
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        assert!(scene.bounds().unwrap().1.x < 9000.0, "the drawing beside the building is not in its 3D view");
        let before = state(&s);
        assert_eq!(s.execute("flatupdate", &json!({})).unwrap()["views"].as_array().unwrap().len(), 1);
        let same = state(&s);
        assert!(same.0 == before.0 && (same.1 - before.1).abs() < 1.0 && same.2 == before.2 && same.3 == before.3, "{same:?} {before:?}");
        s.execute("openingadd", &json!({"at": [2000, 0], "type": "window"})).unwrap();
        s.execute("flatupdate", &json!({"name": name})).unwrap();
        let after = state(&s);
        assert!(after.0 > before.0 && after.2 == before.2, "{after:?} {before:?}");
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(state(&s).0, before.0, "one undo");
        assert!(s.execute("flatupdate", &json!({"name": "NOTHING"})).is_err());
    }

    /// Working on one storey, the others hidden, takes none of them off the façades drawn before; a drawing made of one storey stays of that one.
    #[test]
    fn a_flat_view_keeps_its_storeys_whatever_the_plan_shows() {
        let mut s = Session::new();
        for (name, elevation) in [("Ground", 0), ("First", 3000)] {
            s.execute("leveladd", &json!({"name": name, "elevation": elevation, "height": 3000})).unwrap();
            s.execute("levelcurrent", &json!({"name": name})).unwrap();
            s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        }
        s.execute("levelcurrent", &json!({"name": ""})).unwrap();
        s.execute("flatview", &json!({"name": "BUILDING"})).unwrap();
        s.execute("levelcurrent", &json!({"name": "Ground"})).unwrap();
        s.execute("levelview", &json!({"others": "hide"})).unwrap();
        s.execute("flatview", &json!({"name": "STOREY", "at": [20000, 0]})).unwrap();
        let tall = |s: &Session, block: &str| {
            let ends = s.doc().unwrap().block(block).unwrap().entities.iter().filter_map(|e| match &e.kind {
                cadcraft_doc::EntityKind::Line(l) => Some([l.a.y, l.b.y]),
                _ => None,
            });
            let (lo, hi) = ends.flatten().fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
            hi - lo
        };
        let before = (tall(&s, "BUILDING"), tall(&s, "STOREY"));
        assert!(before.0 > 1.5 * before.1, "{before:?}");
        s.execute("flatupdate", &json!({})).unwrap();
        s.execute("levelcurrent", &json!({"name": ""})).unwrap();
        s.execute("flatupdate", &json!({})).unwrap();
        let after = (tall(&s, "BUILDING"), tall(&s, "STOREY"));
        assert!((after.0 - before.0).abs() < 10.0 && (after.1 - before.1).abs() < 10.0, "{before:?} {after:?}");
    }

    /// VIEW3D renders a section too, and refuses one along a single point.
    #[test]
    fn view3d_renders_a_section() {
        let mut s = Session::new();
        s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        let whole = s.execute("view3d", &json!({"width": 64, "height": 48})).unwrap();
        let cut = s.execute("view3d", &json!({"width": 64, "height": 48, "section": {"from": [-500, 3000], "to": [8500, 3000]}})).unwrap();
        assert!(cut["triangles"].as_u64() > Some(0) && cut["triangles"].as_u64() < whole["triangles"].as_u64(), "{cut} {whole}");
        assert!(s.execute("view3d", &json!({"section": {"from": [1, 1], "to": [1, 1]}})).is_err());
    }

    /// A section drawn flat hatches the walls it cuts.
    #[test]
    fn a_section_drawn_flat_hatches_the_cut_walls() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        let r = s.execute("flatview", &json!({"section": {"from": [-500, 3000], "to": [8500, 3000]}})).unwrap();
        let d = s.doc().unwrap();
        let b = d.block(r["block"].as_str().unwrap()).unwrap();
        let loops: usize = b.entities.iter().map(|e| if let cadcraft_doc::EntityKind::Hatch(h) = &e.kind { h.loops.len() } else { 0 }).sum();
        assert!(loops >= 2, "both side walls cut and hatched: {loops}");
        // The same while that section is on screen, its plane the work plane.
        s.plane_draw = true;
        s.execute("ucs", &json!({"option": "face", "origin": [0, 3000, 0], "xPoint": [1, 3000, 0], "xyPoint": [0, 3000, 1]})).unwrap();
        let on_screen = s.execute("flatview", &json!({"section": {"from": [-500, 3000], "to": [8500, 3000]}})).unwrap();
        assert_eq!(on_screen["lines"], r["lines"]);
        assert!(s.plane_draw, "commands draw in the section again");
    }

    /// A partition that stops on an outer wall doesn't show on the façade; the corner of two walls does.
    #[test]
    fn a_partition_does_not_show_on_the_facade() {
        let uprights = |partition: bool| {
            let mut s = Session::new();
            s.execute("units", &json!({"insunits": 4})).unwrap();
            for w in [[[0, 0], [8000, 0]], [[8000, 0], [8000, 6000]], [[8000, 6000], [0, 6000]], [[0, 6000], [0, 0]]] {
                s.execute("walladd", &json!({"points": w, "thickness": 300})).unwrap();
            }
            if partition {
                s.execute("walladd", &json!({"points": [[4000, 0], [4000, 6000]], "thickness": 100})).unwrap();
            }
            let r = s.execute("flatview", &json!({"yaw": -90})).unwrap();
            let b = s.doc().unwrap().block(r["block"].as_str().unwrap()).unwrap();
            let upright = |e: &cadcraft_doc::EntityKind| matches!(e, cadcraft_doc::EntityKind::Line(l) if (l.a.x - l.b.x).abs() < 1.0);
            b.entities.iter().filter(|e| upright(&e.kind)).count()
        };
        assert!(uprights(false) >= 2, "the corners of the building");
        assert_eq!(uprights(true), uprights(false));
    }

    /// A trunking rise stands upright from its level, as tall as it rises.
    #[test]
    fn a_trunking_rise_stands_up() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("trunkingadd", &json!({"points": [[0, 0]], "rise": 1.0, "level": 0.5})).unwrap();
        let sc = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (lo, hi) = sc.bounds().expect("the rise is drawn");
        assert!((lo.z - 500.0).abs() < 1.0 && (hi.z - 1500.0).abs() < 1.0, "from its level up by its rise: {lo:?} {hi:?}");
        assert!(hi.z - lo.z > (hi.x - lo.x).max(hi.y - lo.y), "taller than wide");
    }

    /// Risers of air and of pipes stand in their shafts, floor to floor.
    #[test]
    fn risers_stand_in_their_shafts() {
        for (cmd, at) in [("riseradd", 0.0), ("piperiseradd", 5000.0)] {
            let mut s = Session::new();
            s.execute("units", &json!({"insunits": 4})).unwrap();
            let pts = json!([[at, 0], [at + 600.0, 0], [at + 600.0, 400], [at, 400]]);
            s.execute(cmd, &json!({"points": pts, "height": 3000})).unwrap();
            let sc = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
            let (lo, hi) = sc.bounds().unwrap_or_else(|| panic!("{cmd}: the riser is drawn"));
            assert!(lo.z.abs() < 1.0 && (hi.z - 3000.0).abs() < 1.0, "{cmd}: floor to floor: {lo:?} {hi:?}");
            assert!(lo.x > at - 1.0 && hi.x < at + 601.0 && lo.y > -1.0 && hi.y < 401.0, "{cmd}: within its outline: {lo:?} {hi:?}");
            assert!((lo.x + hi.x - 2.0 * at - 600.0).abs() < 2.0 && (lo.y + hi.y - 400.0).abs() < 2.0, "{cmd}: in the middle of it: {lo:?} {hi:?}");
        }
    }

    /// A damper on a duct shows around the duct, at the duct's height.
    #[test]
    fn a_duct_accessory_shows_on_its_duct() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("ductadd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
        let bare = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().expect("the duct");
        s.execute("ductaccessoryadd", &json!({"at": [2000, 0], "type": "damper"})).unwrap();
        let sc = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (lo, hi) = sc.bounds().expect("drawn");
        assert!(hi.z > bare.1.z && lo.z < bare.0.z, "wider than the duct, around it: {lo:?} {hi:?} {bare:?}");
        assert!(lo.x >= bare.0.x - 1e-6 && hi.x <= bare.1.x + 1e-6, "within the duct's length");
    }

    /// A thermostat shows at its fitting height, in place of its plan symbol.
    #[test]
    fn a_thermostat_shows_at_its_height() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("controladd", &json!({"at": [1000, 0], "kind": "thermostat", "height": 1600})).unwrap();
        let (lo, hi) = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().expect("the thermostat");
        assert!(lo.z < 1600.0 && lo.z > 1000.0 && hi.z > 1600.0, "around its height: {lo:?} {hi:?}");
    }

    /// The ducts of a ducted unit are at the height of its openings, elbow after elbow; one with an altitude keeps it, and the last comes down
    /// to its diffuser.
    #[test]
    fn ducts_take_the_height_of_their_unit() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("equipmentadd", &json!({"at": [0, 0], "kind": "ducted"})).unwrap();
        s.execute("ductadd", &json!({"points": [[0, -500], [0, -3000], [2000, -3000]], "diameter": 200})).unwrap();
        s.execute("ductadd", &json!({"points": [[0, 500], [0, 3000]], "diameter": 200, "altitude": 3.5})).unwrap();
        s.execute("ductadd", &json!({"points": [[9000, 0], [9000, 3000]], "diameter": 200})).unwrap();
        let d = s.doc().unwrap();
        let unit = d.model.iter().find_map(|e| cadcraft_doc::equipment_of(e)).unwrap();
        let laid = cadcraft_doc::laid_ducts(d);
        let axis = unit.bottom_mm.unwrap() + unit.height_mm / 2.0;
        let (on, off): (Vec<f64>, Vec<f64>) = laid.values().partition(|low| (*low + 100.0 - axis).abs() < 1.0);
        assert_eq!((on.len(), off), (2, vec![cadcraft_doc::USUAL_DUCT_MM]), "the two runs that go to it, not the one far away; the one with an altitude keeps it");
        // The last one comes down from that axis onto the diffuser put under it: nothing is left open between them.
        let h = s.execute("airterminaladd", &json!({"at": [2000, -3000], "type": "squareCeiling"})).unwrap();
        let h = cadcraft_doc::Handle::parse_hex(h["handles"][0].as_str().unwrap()).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let over = |mine: bool| {
            let points = scene.tris.iter().filter(move |t| (t.handle == h) == mine).flat_map(|t| t.p);
            points.filter(|p| (p.x - 2000.0).hypot(p.y + 3000.0) < 150.0).map(|p| p.z)
        };
        let (top, foot, high) = (over(true).fold(0.0, f64::max), over(false).fold(f64::MAX, f64::min), over(false).fold(0.0, f64::max));
        assert!(foot < top && top < axis && high > axis - 100.0, "{foot} {top} {high} {axis}");
    }

    /// A valve on a pipe shows around the pipe, as long as it is.
    #[test]
    fn a_pipe_part_shows_on_its_pipe() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("pipeadd", &json!({"points": [[0, 0], [4000, 0]]})).unwrap();
        let bare = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().expect("the pipe");
        s.execute("pipepartadd", &json!({"at": [2000, 0], "kind": "isolationValve"})).unwrap();
        let (lo, hi) = cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().expect("drawn");
        assert!(hi.z > bare.1.z && lo.z < bare.0.z, "around the pipe: {lo:?} {hi:?} {bare:?}");
    }

    /// Without an altitude, a wall unit hangs high on the wall and a cassette under the ceiling;
    /// an outdoor unit stands on the floor.
    #[test]
    fn equipment_stands_where_it_is_fitted() {
        let bounds = |kind: &str| {
            let mut s = Session::new();
            s.execute("units", &json!({"insunits": 4})).unwrap();
            s.execute("equipmentadd", &json!({"at": [0, 0], "kind": kind})).unwrap();
            cadcraft_3d_render::Scene::of_model(s.doc().unwrap()).bounds().expect("drawn")
        };
        let (wall, cassette, outdoor) = (bounds("wallUnit"), bounds("cassette"), bounds("splitOutdoor"));
        assert!(wall.0.z > 1500.0 && cassette.0.z > 2000.0, "{wall:?} {cassette:?}");
        assert!(outdoor.0.z.abs() < 1.0, "{outdoor:?}");
    }

    /// A section across a room keeps the walls behind it and outlines the walls it cuts.
    #[test]
    fn a_section_keeps_the_far_side_and_cuts_the_walls() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true})).unwrap();
        let whole = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let n = cadcraft_geom::Vec3::new(0.0, -1.0, 0.0);
        let cut = whole.cut(cadcraft_geom::Vec3::new(0.0, 2500.0, 0.0), n);
        assert!(!cut.tris.is_empty() && cut.tris.iter().flat_map(|t| t.p).all(|p| p.y >= 2500.0 - 1e-6), "the north side stays");
        assert!(cut.tris.iter().flat_map(|t| t.p).any(|p| p.y > 5800.0), "with the north wall");
        assert!(cut.segs.iter().any(|g| g.cut && (g.a.y - 2500.0).abs() < 1e-6), "the side walls cut");
    }

    #[test]
    fn a_gable_roof_rises_over_its_walls_and_closes_its_ends() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        let room = json!([[0, 0], [6000, 0], [6000, 4000], [0, 4000]]);
        s.execute("walladd", &json!({"points": room, "closed": true, "height": 3000, "justification": "center"})).unwrap();
        let r = s.execute("roofadd", &json!({"points": room, "kind": "gable", "pitch": 30, "elevation": 3})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (_, hi) = scene.bounds().unwrap();
        assert!(hi.z > 3500.0, "the ridge stands above the walls: {hi:?}");
        // Looking along the ridge, 400 mm above the eaves: the gable is there, not the sky.
        for yaw in [0.0, 180.0] {
            let cam = cadcraft_3d_render::Camera { target: cadcraft_geom::Vec3::new(3000.0, 2000.0, 3400.0), yaw, pitch: 0.0, scale: 0.1, fov: 0.0 };
            let f = cadcraft_3d_render::render(&scene, &cam, 200, 200, cadcraft_color::Rgb(0, 0, 0));
            assert_eq!(f.picked(100, 100).map(|h| h.hex()).as_deref(), r["handle"].as_str(), "gable seen at yaw {yaw}");
        }
    }

    /// The acceptance test of phase 3: solids saved to DXF and to DWG come back as solids, which
    /// a boolean then combines exactly; a solid moved since it was made keeps its recipe, moved.
    #[test]
    fn solids_come_back_from_dxf_and_dwg_and_combine() {
        use std::f64::consts::PI;
        // Our own files, written just above: trusted.
        cadcraft_io::dwg_worker::allow_in_process();
        for name in ["solids.dxf", "solids.dwg"] {
            let mut s = Session::new();
            s.execute("units", &json!({"insunits": 4})).unwrap();
            let plate = s.execute("box", &json!({"corner": [0, 0, 0], "length": 1000, "width": 500, "height": 100})).unwrap();
            let rod = s.execute("cylinder", &json!({"center": [250, 250, -50], "radius": 50, "height": 200})).unwrap();
            assert_eq!(plate["editable"], json!(true));
            s.execute("move", &json!({"handles": [rod["handle"]], "delta": [500, 0]})).unwrap();
            // Written and read by the real formats (the file hooks are the application's).
            let bytes = cadcraft_io::write(s.doc().unwrap(), name).unwrap();
            *s.doc_mut().unwrap() = cadcraft_io::read(&bytes, name).unwrap();
            let r = s.execute("subtract", &json!({"from": [plate["handle"]], "remove": [rod["handle"]]})).unwrap();
            let want = 1000.0 * 500.0 * 100.0 - PI * 2500.0 * 100.0;
            assert!((r["volume"].as_f64().unwrap() - want).abs() < want * 1e-6, "{name}: {r}");
            assert_eq!(s.doc().unwrap().model.len(), 1, "{name}: the two solids became one");
        }
    }

    /// Extruded outlines, a union and an intersection; a polyface changed in another way is kept
    /// as a mesh and refused with a reason; the region commands still see regions.
    #[test]
    fn extrude_union_intersect_and_a_changed_solid() {
        let mut s = Session::new();
        let pl = |s: &mut Session, pts: serde_json::Value| s.execute("pline", &json!({"points": pts, "closed": true})).unwrap()["handle"].clone();
        let a = pl(&mut s, json!([[0, 0], [100, 0], [100, 100], [0, 100]]));
        let b = pl(&mut s, json!([[50, 50], [150, 50], [150, 150], [50, 150]]));
        let r = s.execute("extrude", &json!({"handles": [a, b], "height": 10})).unwrap();
        let hs: Vec<serde_json::Value> = r["solids"].as_array().unwrap().iter().map(|x| x["handle"].clone()).collect();
        assert_eq!(hs.len(), 2);
        // A slot (half circles at the ends, bulge 1) and the same with the ends bitten in (bulge −1).
        for (b, sign) in [(1.0, 1.0), (-1.0, -1.0)] {
            let v = json!({"vertices": [{"p": [0, 0]}, {"p": [200, 0], "bulge": b}, {"p": [200, 100]}, {"p": [0, 100], "bulge": b}], "closed": true});
            let h = s.execute("pline", &v).unwrap()["handle"].clone();
            let r = s.execute("extrude", &json!({"handles": [h], "height": 10})).unwrap();
            let want = (20_000.0 + sign * std::f64::consts::PI * 2500.0) * 10.0;
            let got = r["solids"][0]["volume"].as_f64().unwrap();
            assert!((got - want).abs() < want * 1e-6, "bulge {b}: {got} for {want}");
            s.execute("erase", &json!({"handles": [r["solids"][0]["handle"]]})).unwrap();
        }
        let u = s.execute("union", &json!({"handles": hs})).unwrap();
        assert!((u["volume"].as_f64().unwrap() - 17_500.0 * 10.0).abs() < 1e-3, "{u}");
        let c = s.execute("cylinder", &json!({"center": [0, 0], "radius": 10, "height": 5})).unwrap();
        let i = s.execute("intersect", &json!({"handles": [u["handle"], c["handle"]]})).unwrap();
        assert!((i["volume"].as_f64().unwrap() - std::f64::consts::PI * 100.0 / 4.0 * 5.0).abs() < 1e-3, "{i}");
        // Scaled and turned: still the same solid, under that transformation.
        s.execute("scale", &json!({"handles": [i["handle"]], "base": [0, 0], "factor": 2})).unwrap();
        s.execute("rotate", &json!({"handles": [i["handle"]], "base": [0, 0], "angle": 90})).unwrap();
        let k = s.execute("box", &json!({"corner": [-100, -100, 100], "length": 1, "width": 1, "height": 1})).unwrap();
        let u2 = s.execute("union", &json!({"handles": [i["handle"], k["handle"]]})).unwrap();
        let quarter = std::f64::consts::PI * 400.0 / 4.0 * 10.0;
        assert!((u2["volume"].as_f64().unwrap() - (quarter + 1.0)).abs() < 1e-2, "{u2}");
        // A vertex moved by hand: no longer the solid its recipe makes.
        let h = cadcraft_doc::Handle::parse_hex(u2["handle"].as_str().unwrap()).unwrap();
        s.doc_mut()
            .unwrap()
            .modify_entity(h, |e| {
                if let cadcraft_doc::EntityKind::PolyfaceMesh(m) = &mut e.kind {
                    m.vertices[0].z += 3.0
                }
            })
            .unwrap();
        let k = s.execute("box", &json!({"corner": [0, 0], "length": 1, "width": 1, "height": 1})).unwrap();
        let e = s.execute("union", &json!({"handles": [u2["handle"], k["handle"]]})).unwrap_err().to_string();
        assert!(e.contains("kept as a mesh"), "{e}");
    }

    /// REVOLVE: a rectangle beside the axis a whole turn is a tube, which the drill of a
    /// cylinder along its axis leaves whole; at the command line, Enter takes 360 degrees.
    #[test]
    fn revolve_makes_a_tube() {
        use crate::Input;
        use cadcraft_geom::Vec2;
        use std::f64::consts::PI;
        let mut s = Session::new();
        let v = json!({"vertices": [[100, 0], [150, 0], [150, 40], [100, 40]], "closed": true});
        let h = s.execute("pline", &v).unwrap()["handle"].clone();
        let r = s.execute("revolve", &json!({"handles": [h], "axis": [[0, 0], [0, 10]]})).unwrap();
        let tube = PI * (150.0_f64.powi(2) - 100.0_f64.powi(2)) * 40.0;
        assert!((r["solids"][0]["volume"].as_f64().unwrap() - tube).abs() < tube * 1e-6, "{r}");
        assert!(s.execute("revolve", &json!({"handles": [], "axis": [[0, 0], [0, 0]]})).is_err());
        let h = s.execute("circle", &json!({"center": [300, 0], "radius": 20})).unwrap()["handle"].clone();
        s.execute("select", &json!({"handles": [h]})).unwrap();
        s.start("revolve").unwrap();
        s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
        s.input(Input::Point(Vec2::new(0.0, 1.0))).unwrap();
        s.input(Input::Enter).unwrap();
        assert!(s.current_prompt().is_none(), "Enter took 360 degrees");
        let torus = 2.0 * PI * 300.0 * PI * 400.0;
        let last = s.doc().unwrap().model.iter().last().map(|e| e.handle).unwrap();
        let k = s.execute("box", &json!({"corner": [1000, 1000], "length": 1, "width": 1, "height": 1})).unwrap();
        let u = s.execute("union", &json!({"handles": [last.hex(), k["handle"]]})).unwrap();
        assert!((u["volume"].as_f64().unwrap() - (torus + 1.0)).abs() < torus * 1e-6, "{u}");
    }

    /// A closed wall's corners are mitred: the outer corner is filled (square-ended pieces leave
    /// it empty and overlap inside instead).
    #[test]
    fn wall_corners_are_mitred() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        let w = s
            .execute(
                "walladd",
                &json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "closed": true, "height": 2500, "justification": "center"}),
            )
            .unwrap();
        let d = s.doc().unwrap();
        let h = cadcraft_doc::Handle::parse_hex(w["handle"].as_str().unwrap()).unwrap();
        let t = cadcraft_doc::wall_of(d.entity(h).unwrap()).unwrap().thickness();
        let scene = cadcraft_3d_render::Scene::of_model(d);
        let covered = |x: f64, y: f64| {
            scene.tris.iter().filter(|tr| tr.p.iter().all(|p| (p.z - 2500.0).abs() < 1e-6)).any(|tr| {
                let side = |a: cadcraft_geom::Vec3, b: cadcraft_geom::Vec3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
                let s = [side(tr.p[0], tr.p[1]), side(tr.p[1], tr.p[2]), side(tr.p[2], tr.p[0])];
                s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
            })
        };
        let e = t * 0.1;
        for (x, y) in [(-t / 2.0 + e, -t / 2.0 + e), (4000.0 + t / 2.0 - e, 3000.0 + t / 2.0 - e)] {
            assert!(covered(x, y), "outer corner ({x}, {y}) of a wall {t} thick is filled");
        }
    }

    /// MASSPROP measures a solid: an L-shaped extrusion's centroid is off its outline's middle,
    /// towards the long arm.
    #[test]
    fn massprop_measures_solids() {
        let mut s = Session::new();
        let h = s.execute("pline", &json!({"vertices": [[0, 0], [300, 0], [300, 100], [100, 100], [100, 300], [0, 300]], "closed": true})).unwrap()["handle"].clone();
        let r = s.execute("extrude", &json!({"handles": [h], "height": 10})).unwrap();
        let m = s.execute("massprop", &json!({"handles": [r["solids"][0]["handle"]]})).unwrap();
        let sol = &m["solids"][0];
        assert!((sol["volume"].as_f64().unwrap() - 50_000.0 * 10.0).abs() < 1e-3, "{m}");
        // The L of area 50 000: centroid at (110, 110) by symmetry of its two arms.
        let c: Vec<f64> = sol["centroid"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!((c[0] - 110.0).abs() < 1e-6 && (c[1] - 110.0).abs() < 1e-6 && (c[2] - 5.0).abs() < 1e-6, "{c:?}");
        assert!(m["message"].as_str().unwrap().contains("SOLIDS"));
    }
}
