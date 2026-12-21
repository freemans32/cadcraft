//! perso-3d (FORK-3D.md): solids made by the kernel seam (`cadcraft-3d-kernel`). Until solids
//! are stored as such (phase 3), a solid is drawn as its polyface mesh, which DXF, DWG and
//! every other CAD program read. BOX: a box from a corner, its length (X), width (Y), height (Z).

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
    ]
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
}
