//! The joints of a frame, what holds it to the walls and what keeps it upright: bolts with a steel plate in the middle of the timber, notches, bearing
//! lengths, anchors, and the push of the wind and of an earthquake along the ridge.

use super::calc::{FrameStudy, Shape};
use super::loads::Snow;
use super::timber::Section;
use super::{BuildingUse, FrameModel, FrameParams, FramePart, SoilClass};

/// A joint of the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameJoint {
    pub name: &'static str,
    /// How many of them, when they are counted.
    pub count: Option<usize>,
    /// What each carries with the safety factors, kN.
    pub force_kn: f64,
    /// kN, or kN·m for a bending.
    pub unit: &'static str,
    /// How it is made, and its size, which reads the same in every language.
    pub fix: &'static str,
    pub size: String,
    /// How much of its strength it uses, when that is known.
    pub rate: Option<f64>,
    pub ok: bool,
}

const BOLTS: &str = "Bolts, with a steel plate in the middle of the timber";
const MAKER: &str = "Steel fitting, to be sized for this force";

/// The bolts that carry `force` kN in timber `b` by `h` mm: how many and their diameter. `None` when five of the largest are not enough.
fn bolts(force: f64, s: Section) -> Option<(usize, u32)> {
    // How much of its strength each bolt adds to a row.
    const ROW: [f64; 5] = [1.0, 1.5, 2.1, 2.7, 3.4];
    for d in [12_u32, 16, 20] {
        if s.h < 7.0 * f64::from(d) {
            continue;
        }
        for (n, row) in ROW.iter().enumerate() {
            if 3.5 * f64::from(d) * s.dry().0.sqrt() * row / 100.0 >= force / 1.35 {
                return Some(((n + 1).max(2), d));
            }
        }
    }
    None
}

impl SoilClass {
    /// How much it makes an earthquake worse: in zones 1 to 4, then in zone 5.
    fn factor(self, zone: u8) -> f64 {
        let (a, b) = match self {
            SoilClass::A => (1.0, 1.0),
            SoilClass::B => (1.35, 1.2),
            SoilClass::C => (1.5, 1.15),
            SoilClass::D => (1.6, 1.35),
            SoilClass::E => (1.8, 1.4),
        };
        if zone == 5 { b } else { a }
    }
}

impl BuildingUse {
    fn importance(self) -> f64 {
        match self {
            BuildingUse::Rare => 0.8,
            BuildingUse::Usual => 1.0,
            BuildingUse::Public => 1.2,
            BuildingUse::Vital => 1.4,
        }
    }
}

impl FrameParams {
    /// The push of an earthquake at the level of the roof, kN.
    pub(super) fn quake_kn(&self, s: &Shape, dead: f64, snow: &Snow) -> f64 {
        let ground = match self.seismic_zone {
            0 | 1 => 0.4,
            2 => 0.7,
            3 => 1.1,
            4 => 1.6,
            _ => 3.0,
        };
        let plan = s.span * s.length;
        let low = if self.low_ceiling() { self.inside_kn() + self.hung_kg_m2 / 100.0 } else { 0.0 };
        let left = if self.altitude_m > 1000.0 { 0.2 * snow.roof } else { 0.0 };
        let weight = plan * (dead / s.angle.cos() + low + left);
        ground * self.soil.factor(self.seismic_zone) * 2.5 / 1.5 * 0.85 * weight / 9.81 * self.building.importance()
    }

    pub(super) fn join(&self, st: &mut FrameStudy, s: &Shape) {
        use FramePart::*;
        let n = self.built_trusses().len();
        let mut list: Vec<FrameJoint> = Vec::new();
        let mut hardware = std::collections::BTreeMap::<u32, usize>::new();
        let cos = s.angle.cos();
        let plain = |name, count, force_kn, fix, size: String| FrameJoint { name, count, force_kn, unit: "kN", fix, size, rate: None, ok: true };
        let mut bolted = |list: &mut Vec<FrameJoint>, name: &'static str, count: usize, force: f64, timber: Section| {
            if force < 0.07 || count == 0 {
                return;
            }
            list.push(match bolts(force, timber) {
                Some((k, d)) => {
                    *hardware.entry(d).or_default() += k * count;
                    plain(name, Some(count), force, BOLTS, format!("{k} M{d}"))
                }
                None => plain(name, Some(count), force, MAKER, String::new()),
            });
        };
        let either = |part: FramePart| st.force(part).pull.max(st.force(part).press);
        let mut kept = 0;
        if n > 0 && self.model == FrameModel::Traditional {
            if let Some(f) = st.foot {
                list.push(FrameJoint {
                    rate: Some(f.rate),
                    ok: f.rate <= 1.0,
                    ..plain(
                        "Foot of the principal rafter in the tie beam",
                        Some(2 * n),
                        st.force(Principal).press,
                        "Notch, and timber left behind it",
                        format!("{:.0} mm, {:.0} mm", f.deep_mm, (f.heel_mm / 10.0).ceil() * 10.0),
                    )
                });
            }
            bolted(&mut list, "King post on the tie beam and on the rafters", 2 * n, either(KingPost), self.section(KingPost));
            if let Some(f) = st.strut {
                list.push(FrameJoint {
                    rate: Some(f.rate),
                    ok: f.rate <= 1.0,
                    ..plain("Struts, each end", Some(4 * n), st.force(Strut).press, "Notch and a holding bolt", format!("{:.0} mm, 1 M12", f.deep_mm))
                });
                kept = 4 * n;
            }
            if s.span > 6.0 {
                bolted(&mut list, "Splice of the tie beam, longer than 6 m", n, st.force(Tie).pull, self.section(Tie));
            }
            bolted(&mut list, "Foot of the principal rafter when the roof is lifted", 2 * n, st.force(Principal).pull, self.section(Principal));
        }
        if n > 0 && self.model == FrameModel::Collar {
            bolted(&mut list, "Raised tie on the principal rafters", 2 * n, either(Collar), self.section(Collar));
            if let Some(rate) = st.stud {
                list.push(FrameJoint {
                    rate: Some(rate),
                    ok: rate <= 1.0,
                    ..plain("Low studs, each end", Some(4 * n), st.force(Stud).press, "Cut to lean, and a holding bolt", "1 M12".into())
                });
                kept = 4 * n;
            }
        }
        if self.model.trussed() {
            for (part, name) in [
                (Principal, "Ends of the principal rafters"),
                (Tie, "Ends of the tie beams"),
                (Web, "Ends of the webs"),
                (Collar, "Ends of the raised ties"),
            ] {
                if either(part) > 0.0 {
                    list.push(plain(name, None, either(part), "Toothed plates, chosen by their maker for this force", String::new()));
                }
            }
        }
        let feet = 2 * n;
        if n > 0 {
            let bearing = self.section(if self.model.parts(false).contains(&Tie) { Tie } else { Principal });
            let m = self.strength(Principal);
            let long = st.bearing.down_safe * 1e3 / (bearing.dry().0 * if m.laminated { 1.75 } else { 1.5 } * m.press_across * 0.9 / m.safety);
            list.push(plain(
                "Bearing on the wall, downwards",
                Some(feet),
                st.bearing.down_safe,
                "Timber laid on the wall, at least",
                format!("{:.0} mm", ((long / 10.0).ceil() * 10.0).max(60.0)),
            ));
            let up = st.bearing.up_safe;
            list.push(if up > 0.05 {
                plain("Truss to the wall, upwards", Some(feet), up, "Anchor held by at least this much concrete", format!("{:.2} m³", up / 21.6))
            } else {
                plain("Truss to the wall, upwards", Some(feet), 0.0, "Not lifted: a usual anchor against sliding", String::new())
            });
            if st.bearing.side_safe > 0.2 {
                list.push(plain("Push sideways on the wall", Some(feet), st.bearing.side_safe, "Ring beam, slab or tie rod", String::new()));
            }
        }
        if !self.model.trussed() {
            // The covering holds down a part of what the wind pulls up at the edge of the roof.
            let lifted = |pull: f64, area: f64| -(1.5 * pull.min(0.0) + self.cover.kn_m2() * cos) * area;
            let up = lifted(st.rafter_pull, self.rafter_mm / 1000.0 * s.step);
            if up > 0.05 {
                list.push(plain(
                    "Rafter on a purlin at the edge of the roof, upwards",
                    None,
                    up,
                    "Screw or bracket given for this force",
                    String::new(),
                ));
            }
            let up = lifted(st.purlin_pull, s.gap * s.step);
            if up > 0.05 {
                list.push(plain(
                    "Purlin on a truss at the edge of the roof, upwards",
                    None,
                    up,
                    "Cleat and bracket given for this force",
                    String::new(),
                ));
            }
        }
        if let Some(v) = st.hip_end {
            list.push(plain("Hip rafter, bottom and top", Some(8), v, "Shoe or cut joint given for this force", String::new()));
        }
        if n > 0 && self.model == FrameModel::Traditional {
            let force = st.along_wind.max(st.along_quake) / 2.0 / n as f64 / std::f64::consts::FRAC_1_SQRT_2;
            bolted(&mut list, "Ridge braces, each end", 4 * n, force, Section::BRACE);
        }
        if kept > 0 {
            *hardware.entry(12).or_default() += kept;
        }
        (st.joints, st.bolts) = (list, hardware);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harder_pull_takes_more_bolts_and_a_small_timber_no_large_one() {
        let s = Section::solid(100.0, 200.0);
        let (few, many) = (bolts(5.0, s).unwrap(), bolts(20.0, s).unwrap());
        assert!(few.0 * few.1 as usize <= many.0 * many.1 as usize);
        assert!(bolts(500.0, s).is_none());
        assert!(bolts(1.0, Section::solid(36.0, 72.0)).is_none(), "too low for a bolt of 12 mm");
    }
}
