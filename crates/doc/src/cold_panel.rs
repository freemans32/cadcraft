//! Sandwich panels of cold rooms, as wall styles and as slab styles (their floor): a face on each side, chosen apart, and a foam between them.
//!
//! The thickness of a panel is the whole of it, faces included. The sheets start at 0.6 mm and the panel at 100 mm, figures found on makers'
//! sheets (60 to 80 mm above 0 °C, 100 mm and more below, 150 to 200 mm for deep freezing); all can be changed. A floor is walked on: its top is
//! birch plywood under a film of phenolic resin pressed with a rough pattern, 9 mm to start with (9 to 35 are sold).

use crate::wall::{ComponentFunction, WallComponent, WallStyle};
use crate::wall_library::c;

/// The faces a side can have, the metal sheets first ([`PANEL_SHEETS`] of them), then the plywood of a floor.
pub const PANEL_FACES: [&str; 4] = ["Painted steel sheet", "Galvanised steel sheet", "Stainless steel sheet", "Non-slip phenolic plywood"];
pub const PANEL_SHEETS: usize = 3;
/// The foams between them.
pub const PANEL_CORES: [&str; 2] = ["Polyurethane panel foam", "Polystyrene panel foam"];
/// The thicknesses panels are sold in, mm.
pub const PANEL_SIZES_MM: [f64; 8] = [40.0, 60.0, 80.0, 100.0, 120.0, 150.0, 180.0, 200.0];
/// The thickness of the styles supplied, mm.
const SUPPLIED_MM: f64 = 100.0;
const SHEET_MM: f64 = 0.6;
const PLYWOOD_MM: f64 = 9.0;

/// The slab style of the ceiling of a cold room, or of its floor, `mm` thick around foam `core` ([`PANEL_CORES`]): the supplied one, else one named after what
/// it changes.
pub fn cold_slab_style(floor: bool, core: usize, mm: f64) -> WallStyle {
    let (name, description, faces) = if floor {
        ("Cold room floor panel", "Sandwich panel to walk on: non-slip plywood under phenolic resin, foam, galvanised sheet", [PANEL_SHEETS, 1])
    } else {
        ("Cold room ceiling panel", "Sandwich panel: a painted steel sheet on each side of a foam", [0, 0])
    };
    let foam = if core == 0 { "" } else { ", polystyrene" };
    let size = if core == 0 && mm == SUPPLIED_MM { String::new() } else { format!(" {mm}") };
    WallStyle {
        name: format!("{name}{foam}{size}"),
        description: description.into(),
        components: ColdPanel { faces, core, thickness_mm: mm }.layers(),
        default_height: 2500.0,
        glazed_above_mm: None,
    }
}

/// What a cold room panel is made of: its two faces (the outer one, or the top of a floor, first) and its foam, as places in [`PANEL_FACES`] and
/// [`PANEL_CORES`], and its whole thickness, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColdPanel {
    pub faces: [usize; 2],
    pub core: usize,
    pub thickness_mm: f64,
}

/// The usual thickness of face `i`, mm.
fn face_mm(i: usize) -> f64 {
    if i < PANEL_SHEETS { SHEET_MM } else { PLYWOOD_MM }
}

impl ColdPanel {
    /// Whether `style` is a panel for a ceiling: one between two sheets, not one to walk on, which its name says when its top is a sheet too.
    pub fn for_ceiling(style: &WallStyle) -> bool {
        let floor = style.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "floor" || w == "sol");
        !floor && ColdPanel::of(style).is_some_and(|p| p.faces.iter().all(|f| *f < PANEL_SHEETS))
    }

    /// The panel `style` is; `None` when its layers are not two faces around a foam.
    pub fn of(style: &WallStyle) -> Option<ColdPanel> {
        let [a, core, b] = style.components.as_slice() else { return None };
        let place = |list: &[&str], c: &WallComponent| list.iter().position(|n| c.name.eq_ignore_ascii_case(n));
        Some(ColdPanel {
            faces: [place(&PANEL_FACES, a)?, place(&PANEL_FACES, b)?],
            core: place(&PANEL_CORES, core)?,
            thickness_mm: style.thickness(),
        })
    }

    /// The layers of the panel, the outer face (or the top) first.
    pub(crate) fn layers(self) -> Vec<WallComponent> {
        let face = |i: usize| c(PANEL_FACES[i.min(PANEL_FACES.len() - 1)], face_mm(i), ComponentFunction::Finish);
        let [a, b] = self.faces.map(face);
        let foam = WallComponent {
            // Weaker than a finish: a panel stops on the face of the wall it meets, as a partition does.
            priority: 810,
            ..c(
                PANEL_CORES[self.core.min(PANEL_CORES.len() - 1)],
                (self.thickness_mm - a.thickness - b.thickness).max(1.0),
                ComponentFunction::Insulation,
            )
            .hatched("ZIGZAG", 8.0)
        };
        vec![a, foam, b]
    }

    /// Makes `style`, a panel, this one: the foam takes up the thickness. A face keeps its own, unless plywood takes the place of a sheet or the
    /// other way round.
    pub fn apply(self, style: &mut WallStyle) {
        let Some(was) = ColdPanel::of(style) else { return };
        let [a, core, b] = style.components.as_mut_slice() else { return };
        for (layer, (new, old)) in [&mut *a, &mut *b].into_iter().zip(self.faces.into_iter().zip(was.faces)) {
            let Some(name) = PANEL_FACES.get(new).filter(|_| new != old) else { continue };
            layer.name = (*name).into();
            if face_mm(new) != face_mm(old) {
                layer.thickness = face_mm(new);
            }
        }
        if let Some(name) = PANEL_CORES.get(self.core) {
            core.name = (*name).into();
        }
        core.thickness = (self.thickness_mm - a.thickness - b.thickness).max(1.0);
    }
}
