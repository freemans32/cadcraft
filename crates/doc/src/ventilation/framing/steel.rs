//! What only a steel frame has: posts, cross braces, haunches, welds, end plates and feet.

use cadcraft_geom::Vec3;

use super::calc::{Forces, FrameStudy, Shape};
use super::loads::Wind;
use super::timber::{self, Effort, SectionForm, Used, used};
use super::{FrameJoint, FrameModel, FrameParams, FramePart};

/// How much further than its height a post of a portal, whose head sways, buckles.
pub(super) const SWAY: f64 = 1.6;
/// The most the head of a post moves sideways: a share of its height.
const LEAN: f64 = 150.0;
/// What a weld of 1 mm carries on 1 mm of its length, kN: S235, EN 1993-1-8.
const WELD: f64 = 0.2078;
/// The pull each 8.8 bolt carries, kN, by its diameter.
const BOLTS_88: [(u32, f64); 4] = [(16, 90.0), (20, 141.0), (24, 203.0), (27, 264.0)];

impl FrameParams {
    /// How high the slopes start over the top of the posts of a steel truss, m.
    pub(super) fn truss_high_m(&self) -> f64 {
        if self.model == FrameModel::SteelTruss { self.truss_height_mm / 1000.0 } else { 0.0 }
    }

    /// The bays with cross braces: the first one, and the last one when there are more than two.
    pub(super) fn braced_bays(&self) -> Vec<(f64, f64)> {
        let at = self.trusses();
        let bays: Vec<(f64, f64)> = at.windows(2).map(|w| (w[0], w[1])).collect();
        match bays[..] {
            [first, .., last] if bays.len() > 2 => vec![first, last],
            _ => bays.into_iter().take(1).collect(),
        }
    }

    /// The rods of the braced bays, each pulled alone, in the walls and in the slopes.
    pub(super) fn check_braces(&self, st: &mut FrameStudy, s: &Shape) {
        let bays = self.braced_bays();
        let narrow = bays.iter().map(|(a, b)| (b - a) / 1000.0).fold(f64::MAX, f64::min);
        if !(narrow.is_finite() && narrow > 0.0) {
            return;
        }
        let (push, when) = if st.along_quake > st.along_wind { (st.along_quake, "earthquake") } else { (st.along_wind, "wind on the gable") };
        let tall = (self.elevation_mm / 1000.0 + s.high).max(s.slant / 2.0);
        let pull = push / 2.0 / bays.len() as f64 * narrow.hypot(tall) / narrow;
        // The thread leaves 78 % of the bar.
        let size = self.section(FramePart::Brace);
        st.put(FramePart::Brace, Used { rate: pull * 1e3 / (0.78 * size.area()) / timber::STEEL.pull, by: timber::STRENGTH }, when);
        st.brace_kn = pull;
    }

    /// The posts under a steel truss: held at their feet, their heads tied by the truss.
    pub(super) fn check_posts(&self, st: &mut FrameStudy, s: &Shape, wind: &Wind) {
        let (size, high) = (self.section(FramePart::Post), self.elevation_mm / 1000.0);
        let stiff = timber::STEEL.e * size.inertia() * 1e-9;
        let press = st.bearing.down_safe + self.post_kn();
        for (when, w) in &wind.cases {
            // kN and kN/m on one truss, to the right.
            let [near, far, wall, back] = w.map(|p| p * s.gap);
            let head = (near - far) * s.angle.sin() * s.slant + (wall - back) * s.high;
            // The truss makes the two heads move together.
            let tied = 3.0 * high * (wall + back) / 16.0;
            for (load, held) in [(wall, tied), (-back, -tied)] {
                let top = head / 2.0 - held;
                let foot = 1.5 * (load * high * high / 2.0 + top * high);
                let side = 1.5 * (load * high + top);
                let e = Effort { n: -press, m: foot, v: side, upright: 2.0 * high, sideways: high / 2.0, edge: high / 2.0 };
                st.put(FramePart::Post, used(size, &timber::STEEL, &e, 1.0, false), when);
                let lean = (load * high.powi(4) / 8.0 + top * high.powi(3) / 3.0).abs() / stiff;
                st.put(FramePart::Post, Used { rate: lean / (high / LEAN), by: timber::DEFLECTION }, when);
                st.lean_mm = st.lean_mm.max(lean * 1000.0);
                st.foot_bend = st.foot_bend.max(foot.abs());
                st.bearing.side_safe = st.bearing.side_safe.max(side.abs());
                st.bearing.side = st.bearing.side.max(side.abs() / 1.5);
            }
        }
    }

    /// What a post under a steel truss weighs itself, kN, with its safety factor: the posts of a portal are in its own study.
    fn post_kn(&self) -> f64 {
        if self.model != FrameModel::SteelTruss {
            return 0.0;
        }
        1.35 * self.section(FramePart::Post).weight(&timber::STEEL) * self.elevation_mm / 1000.0
    }

    /// The share of what is allowed that the head of a portal moves sideways by `lean` m.
    pub(super) fn lean_rate(&self, lean: f64) -> f64 {
        lean / (self.elevation_mm / 1000.0 / LEAN)
    }

    /// The joints of a steel frame, with its bolts by diameter.
    pub(super) fn steel_joints(&self, st: &mut FrameStudy, s: &Shape) {
        use FramePart::*;
        let n = self.built_trusses().len();
        let plain = |name, count, force_kn, fix, size: String| FrameJoint { name, count, force_kn, unit: "kN", fix, size, rate: None, ok: true };
        let mut list = Vec::new();
        if self.model == FrameModel::Portal {
            let bend = st.force(Post).bend;
            // The haunch gives the bolts six tenths more than the height of the rafter to hold by.
            let pull = bend / (1.6 * self.section(Principal).h / 1000.0);
            let found = BOLTS_88.iter().find_map(|(d, each)| {
                let k = 2 * (pull / (0.7 * each) / 2.0).ceil().max(1.0) as usize;
                (k <= 4).then_some((k + 2, *d))
            });
            let (fix, size) = match found {
                Some((k, d)) => {
                    *st.bolts.entry(d).or_default() += 2 * n * k;
                    ("Haunch, end plate and 8.8 bolts, estimated", format!("{k} M{d}"))
                }
                None => ("Steel fitting, to be sized for this force", String::new()),
            };
            list.push(FrameJoint { unit: "kN·m", ..plain("Knee of the portal, the post and the rafter", Some(2 * n), bend, fix, size) });
            list.push(plain(
                "Lower flange of the rafter",
                None,
                0.0,
                "Stay to every second purlin: the side buckling is worked out with them",
                String::new(),
            ));
        }
        if self.model == FrameModel::SteelTruss {
            for (part, name) in [
                (Principal, "Weld at the ends of the top chords"),
                (Tie, "Weld at the ends of the bottom chords"),
                (Web, "Weld at the ends of the webs"),
            ] {
                let (f, size) = (st.force(part), self.section(part));
                let force = f.pull.max(f.press);
                // Round a tube; along four edges of its width for a beam.
                let (round, wall) = if let SectionForm::Tube { wall } = size.form { (2.0 * (size.b + size.h), wall) } else { (4.0 * size.b, size.b) };
                let throat = force / (round * WELD);
                list.push(FrameJoint {
                    ok: throat <= 1.1 * wall,
                    ..plain(name, None, force, "Weld all round, its throat", format!("{:.0} mm", throat.ceil().max(3.0)))
                });
            }
        }
        list.push(plain("Posts, at half their height", Some(2 * n), 0.0, "Rail of the cladding that keeps them from going sideways", String::new()));
        let b = st.bearing;
        list.push(plain("Foot of a post, downwards", Some(2 * n), b.down_safe + self.post_kn(), "Base plate on its footing", String::new()));
        if b.up_safe > 0.05 {
            let size = format!("{:.2} m³", b.up_safe / 21.6);
            list.push(plain("Foot of a post, upwards", Some(2 * n), b.up_safe, "Anchor held by at least this much concrete", size));
        }
        if b.side_safe > 0.2 {
            list.push(plain("Foot of a post, sideways", Some(2 * n), b.side_safe, "Anchor bolts and footing", String::new()));
        }
        if st.foot_bend > 0.0 {
            let fix = "Base plate, anchor bolts and footing, to be studied";
            list.push(FrameJoint { unit: "kN·m", ..plain("Foot of a post, bending", Some(2 * n), st.foot_bend, fix, String::new()) });
        }
        let up = -(1.5 * st.purlin_pull.min(0.0) + self.cover.kn_m2() * s.angle.cos()) * s.gap * s.step;
        if up > 0.05 {
            list.push(plain("Purlin on a truss at the edge of the roof, upwards", None, up, "Bolted cleat given for this force", String::new()));
        }
        let rods = self.pieces().iter().filter(|p| p.part == Brace && p.size == self.section(Brace)).count();
        list.push(plain(
            "Cross braces of the walls and of the slopes",
            Some(rods),
            st.brace_kn,
            "Rod pulled alone, tightened",
            self.section(Brace).name(),
        ));
        st.joints = list;
    }

    /// The haunches under the rafters of the portals: a flat triangle each, in millimetres like the pieces, as thick as the web of the rafter.
    pub fn haunches(&self) -> Vec<[Vec3; 3]> {
        if self.model != FrameModel::Portal {
            return Vec::new();
        }
        let (h, angle) = (self.section(FramePart::Principal).h, self.pitch_deg.to_radians());
        let long = (self.span_mm * 0.1).min(2000.0);
        let under = self.elevation_mm - h / 2.0 / angle.cos();
        let mut out = Vec::new();
        for x in self.built_trusses() {
            for far in [false, true] {
                let at = |y: f64, z: f64| Vec3::new(x, if far { self.span_mm - y } else { y }, z);
                out.push([at(0.0, under - 0.9 * h), at(0.0, under), at(long, under + long * angle.tan())]);
            }
        }
        out
    }

    /// The thickness of the haunches, mm.
    pub fn haunch_mm(&self) -> f64 {
        match self.section(FramePart::Principal).form {
            SectionForm::Beam { web, .. } => web,
            SectionForm::Tube { wall } => 2.0 * wall,
            _ => 10.0,
        }
    }
}

impl Forces {
    /// The hardest of these and of `e`, whose load leaves the timber `strength` of what it has.
    pub(super) fn take(&mut self, e: &Effort, strength: f64) {
        self.bend = self.bend.max(e.m.abs());
        self.pull = self.pull.max(e.n);
        self.press = self.press.max(-e.n);
        self.press_lasting = self.press_lasting.max(-e.n / strength);
    }
}
