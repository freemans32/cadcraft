//! What the ducts of a drawing are sized with: the smallest diameter made, the largest velocities and the loss per metre. Kept in the drawing.

use serde::{Deserialize, Serialize};

use super::invalid;
use crate::Result;

/// The smallest round duct sizing gives in offices, shops and other workplaces, mm: the user's own rule.
pub const TERTIARY_MIN_DUCT_MM: f64 = 125.0;
/// The smallest round duct sizing gives in a dwelling, mm.
pub const DWELLING_MIN_DUCT_MM: f64 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DuctSizing {
    /// The smallest round duct, mm; a duct or a connection set by hand may be smaller.
    pub min_diameter_mm: f64,
    /// The largest velocities, m/s: in the main ducts, the branches, and the last run to a terminal.
    pub max_velocity_main: f64,
    pub max_velocity_branch: f64,
    pub max_velocity_connection: f64,
    /// The largest loss per metre, Pa/m.
    pub max_gradient_pa_m: f64,
}

impl Default for DuctSizing {
    fn default() -> Self {
        let c = cadcraft_hvac::DesignCriteria::default();
        DuctSizing {
            min_diameter_mm: TERTIARY_MIN_DUCT_MM,
            max_velocity_main: c.max_velocity_main,
            max_velocity_branch: c.max_velocity_branch,
            max_velocity_connection: c.max_velocity_connection,
            max_gradient_pa_m: c.max_gradient_pa_m,
        }
    }
}

impl DuctSizing {
    /// What the network calculation is given: these limits, and its own for the rest.
    pub fn criteria(&self) -> cadcraft_hvac::DesignCriteria {
        cadcraft_hvac::DesignCriteria {
            min_diameter_mm: self.min_diameter_mm,
            max_velocity_main: self.max_velocity_main,
            max_velocity_branch: self.max_velocity_branch,
            max_velocity_connection: self.max_velocity_connection,
            max_gradient_pa_m: self.max_gradient_pa_m,
            ..Default::default()
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.criteria().checked().map_err(|e| invalid(e.to_string()))
    }
}
