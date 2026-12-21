//! perso-3d (FORK-3D.md): solids made by the kernel seam (`cadcraft-3d-kernel`). Until solids
//! are stored as such (phase 3), a solid is drawn as its polyface mesh, which DXF, DWG and
//! every other CAD program read. BOX: a box from a corner, its length (X), width (Y), height (Z).
//! VIEW3D: the model seen in 3D (`cadcraft-3d-render`) as a PNG, for scripts and agents.

use std::collections::HashMap;

use cadcraft_3d_kernel::{Mesh, Solid};
use cadcraft_doc::{EntityKind, PolyfaceMesh};
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

use super::machines::number;
use super::{CommandSpec, bad, f64_req, reject_unknown_params};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Chord of the display mesh, mm: flat solids are exact whatever it is.
const CHORD: f64 = 0.5;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("box", "Box", run_box)
            .menu(&["Draw", "Modeling", "Box"])
            .params("{corner: [x,y,z] (lowest corner, z optional: 0), length (X, mm, > 0), width (Y), height (Z)}")
            .interactive(|_| Ok(Box::new(BoxM::default()))),
        CommandSpec::new("view3d", "3D View", run_view3d)
            .params(
                "{yaw? (degrees from +X, counter-clockwise seen from above; default -45), pitch? (degrees above the ground, -89.9 to 89.9; default 35.26: \
                 the south-east isometric view), width? | height? (pixels, 16 to 4096; default 1200 × 800), background?: dark|white} \
                 → {pngBase64, width, height, triangles, segments, truncated}",
            )
            .noundo(),
    ]
}

fn run_view3d(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params("view3d", p, &["yaw", "pitch", "width", "height", "background"])?;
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
    let scene = cadcraft_3d_render::Scene::of_model(s.doc()?);
    let cam = cadcraft_3d_render::Camera::fit(&scene, yaw, pitch, w, h);
    let f = cadcraft_3d_render::render(&scene, &cam, w, h, bg);
    let mut png = Vec::new();
    cadcraft_render::raster::write_rgba_png(&mut png, f.width, f.height, &f.rgba).ok_or_else(|| EngineError::Other("PNG encoding failed".into()))?;
    Ok(json!({
        "pngBase64": super::file::base64_encode(&png), "width": f.width, "height": f.height,
        "triangles": scene.tris.len(), "segments": scene.segs.len(), "truncated": scene.truncated,
    }))
}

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

/// Makes the box with the kernel (which checks the sizes) and adds its mesh to the drawing.
fn add_box(s: &mut Session, corner: [f64; 3], size: [f64; 3]) -> Result<Value> {
    let solid = Solid::cuboid(corner, size).map_err(|e| bad("box", e.to_string()))?;
    let volume = solid.volume().map_err(kernel)?;
    let mesh = solid.mesh(CHORD).map_err(kernel)?;
    let h = s.add_entity(EntityKind::PolyfaceMesh(polyface(&mesh)?))?;
    Ok(json!({ "handle": h.hex(), "volume": volume }))
}

fn kernel(e: cadcraft_3d_kernel::Error) -> EngineError {
    EngineError::Other(e.to_string())
}

/// The mesh as a polyface: one triangle per face record, the edges inside one face of the solid
/// hidden (a negative index), so a box shows its twelve edges and not its triangles.
fn polyface(m: &Mesh) -> Result<PolyfaceMesh> {
    let ix = |i: u32| i32::try_from(i).ok().and_then(|i| i.checked_add(1)).ok_or_else(|| EngineError::Other("mesh too large".into()));
    let mut faces_of_edge: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (t, f) in m.triangles.iter().zip(&m.tri_face) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            faces_of_edge.entry((a.min(b), a.max(b))).or_default().push(*f);
        }
    }
    let inner = |a: u32, b: u32| faces_of_edge.get(&(a.min(b), a.max(b))).is_some_and(|fs| fs.len() == 2 && fs[0] == fs[1]);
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

    /// A wall with a door, seen from the front: the door is a hole through the wall.
    #[test]
    fn a_door_is_a_hole_in_the_wall_seen_in_3d() {
        let mut s = Session::new();
        s.execute("units", &json!({"insunits": 4})).unwrap();
        let w = s.execute("walladd", &json!({"points": [[0, 0], [4000, 0]], "height": 2500, "justification": "center"})).unwrap();
        s.execute("openingadd", &json!({"at": [2000, 0], "type": "door", "width": 900, "height": 2100})).unwrap();
        let scene = cadcraft_3d_render::Scene::of_model(s.doc().unwrap());
        let (lo, hi) = scene.bounds().unwrap();
        assert!(hi.z - lo.z >= 2400.0, "the wall stands up: {lo:?} {hi:?}");
        let cam = cadcraft_3d_render::Camera { target: cadcraft_geom::Vec3::new(2000.0, 0.0, 1250.0), yaw: -90.0, pitch: 0.0, scale: 0.1 };
        let f = cadcraft_3d_render::render(&scene, &cam, 500, 300, cadcraft_color::Rgb(0, 0, 0));
        // 0.1 px/mm: the door's middle (1 m up) and the wall beside it (1.5 m to the left).
        let (cx, cy) = (250, 150 + 25);
        assert_eq!(f.picked(cx, cy).map(|h| h.hex()), None, "seen through the door");
        assert_eq!(f.picked(cx - 150, cy).map(|h| h.hex()).as_deref(), w["handle"].as_str(), "the wall beside it");
        let r = s.execute("view3d", &json!({"width": 64, "height": 48})).unwrap();
        assert!(r["pngBase64"].as_str().is_some_and(|b| b.len() > 100) && r["triangles"].as_u64() > Some(0));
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
            let cam = cadcraft_3d_render::Camera { target: cadcraft_geom::Vec3::new(3000.0, 2000.0, 3400.0), yaw, pitch: 0.0, scale: 0.1 };
            let f = cadcraft_3d_render::render(&scene, &cam, 200, 200, cadcraft_color::Rgb(0, 0, 0));
            assert_eq!(f.picked(100, 100).map(|h| h.hex()).as_deref(), r["handle"].as_str(), "gable seen at yaw {yaw}");
        }
    }
}
