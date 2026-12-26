//! The standard air terminal models: generic sizes to start from, not any manufacturer's range.
//! A user changes them, or adds the models they install, in the drawing's library.

use super::{TerminalKind, TerminalModel};

fn model(name: &str, kind: TerminalKind, width_mm: f64, depth_mm: f64, neck_mm: f64, max_flow_m3h: f64) -> TerminalModel {
    TerminalModel {
        name: name.into(),
        kind,
        width_mm,
        depth_mm,
        slots: if kind == TerminalKind::Linear { 2 } else { 0 },
        neck_mm,
        max_flow_m3h,
        pressure_drop_pa: 15.0,
        noise_db: None,
    }
}

/// The grilles and slot diffusers added for those who choose a size by hand: a model is chosen on its own among the others, as it was before them.
/// Their flows are at the speeds of the others: 1.4 m/s over the face of a grille, 100 m³/h by metre of slot.
fn chosen_by_hand() -> Vec<TerminalModel> {
    use TerminalKind::{Linear, Rectangular};
    let grilles = [
        (200.0, 100.0, 125.0, 100.0),
        (300.0, 100.0, 125.0, 150.0),
        (400.0, 200.0, 200.0, 400.0),
        (500.0, 150.0, 200.0, 375.0),
        (600.0, 200.0, 250.0, 600.0),
        (800.0, 200.0, 315.0, 800.0),
        (800.0, 300.0, 400.0, 1200.0),
        (1000.0, 200.0, 355.0, 1000.0),
        (1000.0, 300.0, 400.0, 1500.0),
    ];
    let mut v: Vec<TerminalModel> =
        grilles.into_iter().map(|(w, h, neck, q)| model(&format!("RG{w:.0}x{h:.0}"), Rectangular, w, h, neck, q)).collect();
    for length in [600.0, 1000.0, 1200.0, 1500.0, 2000.0] {
        for slots in 1..=4u8 {
            let q = length / 1000.0 * f64::from(slots) * 100.0;
            let neck = match q {
                q if q <= 125.0 => 125.0,
                q if q <= 205.0 => 160.0,
                q if q <= 320.0 => 200.0,
                q if q <= 510.0 => 250.0,
                _ => 315.0,
            };
            let m = TerminalModel { slots, ..model(&format!("LN{length:.0}-{slots}"), Linear, length, 20.0 + 40.0 * f64::from(slots), neck, q) };
            if !first_models().iter().any(|f| f.name == m.name) {
                v.push(m);
            }
        }
    }
    v
}

/// Whether the standard model `name` is only taken by itself when no other carries the flow.
pub(super) fn by_hand(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| chosen_by_hand().into_iter().map(|m| m.name).collect()).iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// The standard models, smallest first within each kind.
pub fn standard_air_terminal_models() -> Vec<TerminalModel> {
    let mut v = first_models();
    v.extend(chosen_by_hand());
    v
}

fn first_models() -> Vec<TerminalModel> {
    use TerminalKind::{Extract, Linear, Louvre, Rectangular, Round, SquareCeiling, Swirl, Transfer};
    let transfer = |w: f64, h: f64, q: f64| TerminalModel { pressure_drop_pa: 10.0, ..model(&format!("TG{w:.0}x{h:.0}"), Transfer, w, h, 0.0, q) };
    vec![
        model("SQ600-125", SquareCeiling, 600.0, 600.0, 125.0, 150.0),
        model("SQ600-160", SquareCeiling, 600.0, 600.0, 160.0, 250.0),
        model("SQ600-200", SquareCeiling, 600.0, 600.0, 200.0, 400.0),
        model("SQ600-250", SquareCeiling, 600.0, 600.0, 250.0, 600.0),
        model("SQ600-315", SquareCeiling, 600.0, 600.0, 315.0, 950.0),
        model("RD160", Round, 300.0, 300.0, 160.0, 200.0),
        model("RD200", Round, 400.0, 400.0, 200.0, 300.0),
        model("RD250", Round, 500.0, 500.0, 250.0, 450.0),
        model("RD315", Round, 630.0, 630.0, 315.0, 700.0),
        model("RG300x150", Rectangular, 300.0, 150.0, 160.0, 250.0),
        model("RG400x150", Rectangular, 400.0, 150.0, 200.0, 350.0),
        model("RG500x200", Rectangular, 500.0, 200.0, 250.0, 500.0),
        model("RG600x300", Rectangular, 600.0, 300.0, 315.0, 800.0),
        model("LN1000-2", Linear, 1000.0, 100.0, 160.0, 200.0),
        model("LN1500-2", Linear, 1500.0, 100.0, 200.0, 300.0),
        TerminalModel { slots: 3, ..model("LN1500-3", Linear, 1500.0, 140.0, 250.0, 450.0) },
        model("EX100", Extract, 150.0, 150.0, 100.0, 60.0),
        model("EX125", Extract, 180.0, 180.0, 125.0, 90.0),
        model("EX160", Extract, 220.0, 220.0, 160.0, 150.0),
        model("LV400", Louvre, 400.0, 400.0, 315.0, 1_500.0),
        model("LV600x400", Louvre, 600.0, 400.0, 400.0, 3_000.0),
        model("LV800x600", Louvre, 800.0, 600.0, 500.0, 5_000.0),
        model("SW400-160", Swirl, 400.0, 400.0, 160.0, 250.0),
        model("SW500-200", Swirl, 500.0, 500.0, 200.0, 400.0),
        model("SW600-250", Swirl, 600.0, 600.0, 250.0, 600.0),
        model("SW600-315", Swirl, 600.0, 600.0, 315.0, 900.0),
        // Between two rooms, half as fast as a grille on a duct: no fan pushes the air through.
        transfer(300.0, 150.0, 100.0),
        transfer(400.0, 200.0, 200.0),
        transfer(500.0, 200.0, 250.0),
        transfer(600.0, 200.0, 300.0),
        transfer(600.0, 300.0, 450.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::smallest_model_for;
    use super::*;

    #[test]
    fn the_sizes_added_change_no_automatic_choice_that_was_already_good() {
        let (first, all) = (first_models(), standard_air_terminal_models());
        for kind in TerminalKind::ALL {
            for flow in (10..6000).step_by(10).map(f64::from) {
                let before = smallest_model_for(&first, kind, flow);
                let now = smallest_model_for(&all, kind, flow);
                if let Some(b) = before {
                    assert_eq!(now.map(|m| m.name), Some(b.name), "{kind:?} {flow}");
                } else if let Some(m) = now {
                    assert!(m.max_flow_m3h >= flow, "{kind:?} {flow}");
                }
            }
        }
        for (i, m) in all.iter().enumerate() {
            m.validate().unwrap();
            assert!(!all[..i].iter().any(|o| o.name == m.name), "{} twice", m.name);
        }
        assert!(smallest_model_for(&all, TerminalKind::Rectangular, 1500.0).is_some(), "the larger grilles are there when they are needed");
    }
}
