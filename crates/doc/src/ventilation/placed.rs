//! An object of the networks made again from the data it keeps, where another file places it.

use cadcraft_geom::Vec2;

use super::{
    AccessoryParams, AhuParams, CableParams, DeviceParams, DuctParams, EquipmentParams, FurnitureParams, HvacUnits, PipeParams, PipeRiserParams,
    RiserParams, SanitaryParams, TerminalParams, TrunkingParams,
};
use crate::{Common, Drawing, Handle, RawTag, Space};

/// The object `$tags` describe, of the first of these types that knows them: its sizes in the drawing's units, then `$add`.
macro_rules! placed {
    ($units:expr, $tags:expr; $($params:ty => $add:expr),+ $(,)?) => {
        $(if let Some(mut p) = <$params>::from_xdata($tags) {
            // How many of the drawing's units one of the object's makes.
            let k = $units.to_units(1.0) / p.units.to_units(1.0);
            p.units = $units;
            return $add(p, k);
        })+
    };
}

impl Drawing {
    /// Adds the duct, pipe, cable, riser, terminal, accessory, unit, equipment, fixture, device or furniture whose data are `tags`, its block at `at`
    /// turned by `rotation`; `None` when they describe none of these, or one that cannot be used.
    pub fn add_placed(&mut self, common: Common, tags: &[RawTag], at: Vec2, rotation: f64) -> Option<Handle> {
        let units = HvacUnits::of(self);
        let (x, model) = (Vec2::from_angle(rotation), Space::Model);
        let world = |outline: &mut Vec<Vec2>, k: f64| outline.iter_mut().for_each(|p| *p = at + (x * p.x + x.perp() * p.y) * k);
        placed!(units, tags;
            DuctParams => |p: DuctParams, k: f64| { let b = at + x * (p.length * k); self.add_duct(&model, common, p, at, b).ok() },
            PipeParams => |p: PipeParams, k: f64| { let b = at + x * (p.length * k); self.add_pipe(&model, common, p, at, b).ok() },
            CableParams => |p: CableParams, k: f64| { let b = at + x * (p.length * k); self.add_cable(&model, common, p, at, b).ok() },
            TrunkingParams => |p: TrunkingParams, k: f64| match p.rise_mm {
                Some(rise) => self.add_trunking_rise(&model, common, p, at, rotation, rise).ok(),
                None => { let b = at + x * (p.length * k); self.add_trunking(&model, common, p, at, b).ok() }
            },
            RiserParams => |mut p: RiserParams, k: f64| { world(&mut p.outline, k); self.add_riser(&model, common, p).ok() },
            PipeRiserParams => |mut p: PipeRiserParams, k: f64| { world(&mut p.outline, k); self.add_pipe_riser(&model, common, p).ok() },
            TerminalParams => |p, _| self.add_air_terminal(&model, common, &p, at, rotation).ok(),
            AccessoryParams => |p, _| self.add_accessory(&model, common, &p, at, rotation).ok(),
            AhuParams => |p, _| self.add_ahu(&model, common, &p, at, rotation).ok(),
            EquipmentParams => |p, _| self.add_equipment(&model, common, &p, at, rotation).ok(),
            SanitaryParams => |p, _| self.add_sanitary(&model, common, &p, at, rotation).ok(),
            DeviceParams => |p, _| self.add_device(&model, common, &p, at, rotation).ok(),
            FurnitureParams => |p, _| self.add_furniture(&model, common, &p, at, rotation).ok(),
        );
        None
    }

    /// The marks where a duct passes under another name that other by its handle: `now` says what it has become in this drawing.
    pub fn renumber_covers(&mut self, now: impl Fn(u64) -> Option<Handle>) {
        let marked: Vec<(Handle, DuctParams)> =
            self.model.iter().filter_map(|e| Some((e.handle, super::duct_of(e)?))).filter(|(_, p)| !p.covers.is_empty()).collect();
        for (h, mut p) in marked {
            p.covers.iter_mut().for_each(|c| c.over = now(c.over).map_or(0, |h| h.0));
            // A duct that cannot be drawn again stays as it was read.
            let _ = self.regenerate_duct(h, &p);
        }
    }
}

impl DuctParams {
    /// A duct of this section (its diameter when `height_mm` is none), its other settings those of a new one; `None` for a size no duct has.
    pub fn of_size(width_mm: f64, height_mm: Option<f64>, units: HvacUnits) -> Option<DuctParams> {
        let shape = if height_mm.is_some() { "rectangular" } else { "round" };
        let diameter = height_mm.map_or(width_mm, |h| cadcraft_hvac::equivalent_diameter_mm(width_mm, h));
        let sides = height_mm.map_or((0.0, 0.0), |h| (width_mm, h));
        // What a drawing older than a setting is read with.
        let data = serde_json::json!({ "length": 1.0, "diameterMm": diameter, "shape": shape, "widthMm": sides.0, "heightMm": sides.1, "imposed": true, "units": units });
        serde_json::from_value(data).ok()
    }
}
