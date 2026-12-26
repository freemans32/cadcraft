//! What a slab is made of: the styles of the walls (the same layers, the same resistances), their layers counted from the top of the slab down.
//!
//! Sources of the values: the conductivity of the layers is that of [`super::layer_resistance`]; the still air at the faces is that of the French
//! rules Th-Bât, « généralités », § 3.2, table I (20 December 2017): 0.10 inside when the heat goes up, 0.17 when it goes down, 0.04 outside.
//! The thicknesses of the styles supplied are a start, not a recommendation: they are changed in the style.

use super::{SlabKind, layers_u};
use crate::wall::{ComponentFunction, WallComponent, WallStyle};

/// The still air at the faces of a slab, m².K/W.
const INSIDE_UP: f64 = 0.10;
const INSIDE_DOWN: f64 = 0.17;
const OUTSIDE: f64 = 0.04;

/// The slab styles CADCraft offers in every drawing, their layers from the top down.
pub fn standard_slab_styles() -> Vec<WallStyle> {
    use ComponentFunction::{Finish, Insulation, Membrane, Structure};
    let c = WallComponent::new;
    let concrete = |mm: f64| c("Concrete", mm, Structure).hatched("AR-CONC", 1.0);
    let wool = |mm: f64| c("Mineral wool", mm, Insulation).hatched("ZIGZAG", 8.0);
    let foam = |mm: f64| c("Polyurethane", mm, Insulation).hatched("ZIGZAG", 8.0);
    let barrier = || c("Vapour barrier", 0.0, Membrane);
    let bitumen = || c("Bitumen waterproofing", 5.0, Finish);
    let style = |name: &str, description: &str, components: Vec<WallComponent>| WallStyle {
        name: name.into(),
        description: description.into(),
        components,
        default_height: 2500.0,
        glazed_above_mm: None,
    };
    // Over the slab of a heated floor, from the top: the tubes lie on the insulation, 65 mm under the finished floor as a loop has them.
    let heated = |under: Vec<WallComponent>| {
        let over = [c("Floor tiles", 10.0, Finish), c("Fluid screed", 65.0, Finish).hatched("AR-SAND", 1.0), foam(80.0)];
        over.into_iter().chain(under).collect::<Vec<_>>()
    };
    vec![
        style("Concrete slab 200", "Bare concrete floor", vec![concrete(200.0)]),
        style("Concrete slab 200 on insulation 100", "Concrete floor on rigid insulation", vec![concrete(200.0), foam(100.0)]),
        style(
            "Heated floor over a crawl space",
            "Tiles, fluid screed with the tubes, flat insulation boards, concrete slab on joists with insulation between them",
            heated(vec![
                c("Concrete topping slab", 50.0, Structure).hatched("AR-CONC", 1.0),
                c("Polystyrene between the joists", 120.0, Insulation).hatched("ZIGZAG", 8.0),
            ]),
        ),
        style(
            "Heated floor on the ground",
            "Tiles, fluid screed with the tubes, flat insulation boards, concrete slab on the ground",
            heated(vec![concrete(120.0)]),
        ),
        style(
            "Cold room floor panel",
            "Sandwich panel to walk on: non-slip plywood under phenolic resin, foam, galvanised sheet",
            crate::ColdPanel { faces: [crate::PANEL_SHEETS, 1], core: 0, thickness_mm: 100.0 }.layers(),
        ),
        style(
            "Steel deck roof, insulation 200, bitumen",
            "Warm roof on a steel deck: vapour barrier, mineral wool and bitumen waterproofing",
            vec![bitumen(), wool(200.0), barrier(), c("Steel deck", 40.0, Structure)],
        ),
        style(
            "Concrete roof 200, insulation 140, bitumen, gravel",
            "Flat roof on a concrete slab: vapour barrier, rigid insulation, bitumen waterproofing and a gravel bed",
            vec![c("Gravel", 50.0, Finish).hatched("AR-SAND", 1.0), bitumen(), foam(140.0), barrier(), concrete(200.0)],
        ),
    ]
}

/// The U of a slab of `kind` made of `style`, W/(m².K). `sheltered`: with still air on its cold side too (roof space above it, a crawl space or an
/// unheated basement below it). `None` when the material of a layer is not known.
pub fn slab_style_u(style: &WallStyle, kind: SlabKind, sheltered: bool) -> Option<f64> {
    let layers = &style.components;
    if kind == SlabKind::Roof {
        layers_u(layers.iter().rev(), INSIDE_UP, if sheltered { INSIDE_UP } else { OUTSIDE })
    } else {
        layers_u(layers.iter(), INSIDE_DOWN, if sheltered { INSIDE_DOWN } else { OUTSIDE })
    }
}

impl crate::Drawing {
    /// The drawing's slab style `name` (whatever its case).
    pub fn slab_style(&self, name: &str) -> Option<&WallStyle> {
        self.slab_styles.iter().find(|s| s.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Every slab style a slab can take: the drawing's, then those supplied that it does not replace.
    pub fn available_slab_styles(&self) -> Vec<WallStyle> {
        let supplied = standard_slab_styles().into_iter().filter(|s| self.slab_style(&s.name).is_none());
        self.slab_styles.iter().cloned().chain(supplied).collect()
    }
}
