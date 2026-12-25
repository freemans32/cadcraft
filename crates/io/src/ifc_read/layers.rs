//! The layers of a wall or a slab: `IfcMaterialLayerSet`, given to the wall or to its type, alone or through the usage that says which way they are counted.

use cadcraft_doc::{ComponentFunction, LayerResistance, MAX_WALL_COMPONENTS, WallComponent, layer_resistance};

use super::links::Links;
use super::step::{Step, Val};
use super::{arg, short};

/// Up to this thickness a layer whose name says nothing covers the wall, it does not carry it.
const FINISH_MM: f64 = 30.0;

pub struct Layers {
    pub components: Vec<WallComponent>,
    /// The name of the set.
    pub name: Option<String>,
    /// Whether the first layer is toward the y axis of the wall's placement, when the file says it.
    pub from_y: Option<bool>,
    /// Whether the first layer is the lowest one of a slab, when the file says it.
    pub from_below: Option<bool>,
}

/// The layers of wall or slab `id`, in the order of the file.
pub fn of(step: &Step, links: &Links, id: u64, mm: f64) -> Option<Layers> {
    links.materials(id).into_iter().find_map(|m| {
        let (set, from_y, from_below) = match step.kind(m) {
            "IFCMATERIALLAYERSETUSAGE" => {
                let a = step.args(m);
                // Counted against the y axis, the first layer is the one furthest along it.
                let against = match (arg(&a, 1), arg(&a, 2)) {
                    (Val::Enum(axis), Val::Enum(sense)) if axis == "AXIS2" => Some(sense == "NEGATIVE"),
                    _ => None,
                };
                let from_below = match (arg(&a, 1), arg(&a, 2)) {
                    (Val::Enum(axis), Val::Enum(sense)) if axis == "AXIS3" => Some(sense == "POSITIVE"),
                    _ => None,
                };
                (arg(&a, 0).id()?, against, from_below)
            }
            "IFCMATERIALLAYERSET" => (m, None, None),
            _ => return None,
        };
        let of_set = step.args(set);
        let layers = arg(&of_set, 0).ids();
        if layers.is_empty() || layers.len() > MAX_WALL_COMPONENTS {
            return None;
        }
        let name = arg(&of_set, 1).text().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
        Some(Layers { name, components: layers.into_iter().map(|l| layer(step, l, mm)).collect::<Option<_>>()?, from_y, from_below })
    })
}

fn layer(step: &Step, id: u64, mm: f64) -> Option<WallComponent> {
    let a = step.args(id);
    let thickness = arg(&a, 1).num()? * mm;
    let of_material = arg(&a, 0).id().map(|m| step.args(m));
    // IFC4 can name the layer itself; its material is what a U value is worked out from.
    let name = of_material.as_ref().and_then(|m| arg(m, 0).text()).or(arg(&a, 3).text()).map_or_else(String::new, |t| short(t, 60));
    let name = if name.is_empty() { "Unknown material".to_string() } else { name };
    let air = matches!(arg(&a, 2), Val::Enum(v) if v == "T" || v == "TRUE");
    let function = match arg(&a, 5).text() {
        _ if thickness <= 0.0 => ComponentFunction::Membrane,
        _ if air => ComponentFunction::AirGap,
        Some("LoadBearing") => ComponentFunction::Structure,
        Some("Insulation") => ComponentFunction::Insulation,
        Some("Finish") => ComponentFunction::Finish,
        _ => function_of(&name, thickness),
    };
    let c = WallComponent::new(&name, thickness.max(0.0), function);
    Some(if function == ComponentFunction::Insulation { c.hatched("ZIGZAG", 8.0) } else { c })
}

/// What a layer is for, from the name of its material and its thickness.
fn function_of(name: &str, thickness: f64) -> ComponentFunction {
    let n = name.to_lowercase();
    match layer_resistance(name) {
        Some(LayerResistance::Ventilated) => return ComponentFunction::AirGap,
        Some(LayerResistance::Fixed(r)) if r > 0.0 => return ComponentFunction::AirGap,
        Some(LayerResistance::Conductivity(l)) if l < 0.06 => return ComponentFunction::Insulation,
        _ => {}
    }
    if ["insulation", "isolant", "isolation", "dämmung"].iter().any(|w| n.contains(w)) {
        ComponentFunction::Insulation
    } else if n == "air" || n.contains("air space") || n.contains("air layer") {
        ComponentFunction::AirGap
    } else if thickness <= FINISH_MM {
        ComponentFunction::Finish
    } else {
        ComponentFunction::Structure
    }
}
