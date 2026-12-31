//! Sections of timber, how strong they are, and how much of it a load uses: bending, tension, compression with buckling, side buckling, shear, and what is
//! left of them in a fire. Strengths in N/mm², sizes in mm, lengths in m, forces in kN and kN·m.

use super::{FrameModel, FramePart, TimberClass};

/// A rectangular section, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timber {
    pub b: f64,
    pub h: f64,
}

/// Commercial sizes are those of damp timber: it is reckoned 2 % smaller, dry.
const DRY: f64 = 0.98;

impl Timber {
    pub(super) const BRACE: Timber = Timber { b: 75.0, h: 100.0 };
    pub(super) const LATH: Timber = Timber { b: 36.0, h: 97.0 };

    /// "75x225", with any usual sign between the two.
    pub fn parse(text: &str) -> Option<Timber> {
        let t = text.trim().to_ascii_lowercase().replace(['×', '*', '/'], "x").replace(',', ".");
        let (b, h) = t.split_once('x')?;
        let side = |v: &str| v.trim().parse::<f64>().ok().filter(|v| (20.0..=2000.0).contains(v));
        Some(Timber { b: side(b)?, h: side(h)? })
    }

    pub fn name(&self) -> String {
        format!("{}x{}", self.b, self.h)
    }

    /// The dry width and height.
    pub(super) fn dry(&self) -> (f64, f64) {
        (self.b * DRY, self.h * DRY)
    }

    pub(super) fn area(&self) -> f64 {
        let (b, h) = self.dry();
        b * h
    }

    /// mm⁴, bending upright.
    pub(super) fn inertia(&self) -> f64 {
        let (b, h) = self.dry();
        b * h.powi(3) / 12.0
    }

    /// kg per metre.
    pub(super) fn mass(&self, m: &Strength) -> f64 {
        self.b * self.h * 1e-6 * m.density
    }

    /// kN per metre.
    pub(super) fn weight(&self, m: &Strength) -> f64 {
        self.mass(m) * 0.00981
    }
}

macro_rules! sizes {
    ($($b:literal x $h:literal),+ $(,)?) => { &[$(Timber { b: $b as f64, h: $h as f64 }),+] };
}

const RAFTERS: &[Timber] = sizes![50 x 75, 65 x 75, 50 x 100, 65 x 100, 75 x 100, 75 x 125, 75 x 150, 75 x 175, 75 x 200, 75 x 225];
const PURLINS: &[Timber] = sizes![
    65 x 150, 65 x 175, 75 x 175, 75 x 200, 75 x 225, 100 x 200, 100 x 225, 100 x 250, 100 x 300, 120 x 300, 120 x 360, 140 x 360, 140 x 400, 160 x 480,
    160 x 560, 200 x 640
];
const LARGE: &[Timber] = sizes![
    75 x 150, 75 x 175, 75 x 200, 75 x 225, 100 x 200, 100 x 225, 100 x 250, 100 x 300, 120 x 300, 120 x 360, 140 x 400, 160 x 480, 160 x 560, 200 x 640
];
const SMALL: &[Timber] = sizes![75 x 75, 75 x 100, 75 x 125, 75 x 150, 100 x 100, 100 x 150, 100 x 200, 150 x 150, 150 x 200, 200 x 200, 200 x 250];
const TRUSSED: &[Timber] = sizes![
    36 x 72, 36 x 97, 36 x 112, 36 x 122, 36 x 147, 36 x 172, 36 x 197, 36 x 222, 47 x 172, 47 x 197, 47 x 222, 72 x 222, 72 x 247, 94 x 247, 94 x 300
];
const LAMINATED: &[Timber] = sizes![
    90 x 225, 90 x 270, 90 x 315, 115 x 315, 115 x 360, 115 x 405, 140 x 405, 140 x 450, 140 x 495, 140 x 540, 160 x 600, 160 x 680, 180 x 760, 200 x 840,
    200 x 960, 210 x 1120, 220 x 1280
];

pub(super) fn catalogue(model: FrameModel, part: FramePart) -> &'static [Timber] {
    match part {
        _ if model.trussed() => TRUSSED,
        FramePart::Principal if model == FrameModel::Mono => LAMINATED,
        FramePart::Rafter => RAFTERS,
        FramePart::Purlin => PURLINS,
        FramePart::Principal | FramePart::Tie | FramePart::Collar | FramePart::Hip => LARGE,
        FramePart::KingPost | FramePart::Strut | FramePart::Stud | FramePart::Web | FramePart::Brace => SMALL,
    }
}

/// How strong a timber is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Strength {
    pub bend: f64,
    pub pull: f64,
    pub press: f64,
    /// Pressed across its grain.
    pub press_across: f64,
    pub shear: f64,
    /// The mean stiffness, and the low one that buckling goes by.
    pub e: f64,
    pub e_low: f64,
    pub density: f64,
    /// What its strength is divided by.
    pub safety: f64,
    pub laminated: bool,
}

pub(super) fn strength(class: TimberClass, laminated: bool) -> Strength {
    let s = |bend, pull, press, press_across, shear, e, e_low, density| Strength {
        bend,
        pull,
        press,
        press_across,
        shear,
        e,
        e_low,
        density,
        safety: if laminated { 1.25 } else { 1.3 },
        laminated,
    };
    match class {
        _ if laminated => s(24.0, 19.2, 24.0, 2.5, 3.5, 11500.0, 9600.0, 420.0),
        TimberClass::C18 => s(18.0, 11.0, 18.0, 2.2, 3.4, 9000.0, 6000.0, 380.0),
        TimberClass::C24 => s(24.0, 14.0, 21.0, 2.5, 4.0, 11000.0, 7400.0, 420.0),
        TimberClass::C30 => s(30.0, 18.0, 24.0, 2.7, 4.0, 12000.0, 8000.0, 460.0),
    }
}

impl Strength {
    /// The strength a fire is reckoned with: nothing taken off, and that of an average piece rather than of a weak one.
    pub(super) fn in_fire(&self) -> Strength {
        let k = if self.laminated { 1.15 } else { 1.25 };
        Strength {
            bend: self.bend * k,
            pull: self.pull * k,
            press: self.press * k,
            shear: self.shear * k,
            e_low: self.e_low * k,
            safety: 1.0,
            ..*self
        }
    }

    /// The part of its strength across its grain, at an angle to it, that is left.
    fn slanted(&self, angle: f64) -> f64 {
        let (along, across) = (self.press / self.safety, self.press_across / self.safety);
        along / (along / across * angle.sin().powi(2) + angle.cos().powi(2))
    }
}

/// What is left of a section after `minutes` in a fire on four of its faces, or three; `None` when nothing useful is.
pub(super) fn burnt(s: Timber, m: &Strength, minutes: f64, faces: u8) -> Option<Timber> {
    let d = if m.laminated { 0.7 } else { 0.8 } * minutes + (minutes / 20.0).min(1.0) * 7.0;
    let (b, h) = s.dry();
    let (b, h) = (b - 2.0 * d, h - if faces == 3 { d } else { 2.0 * d });
    (b >= 8.0 && h >= 8.0).then_some(Timber { b: b / DRY, h: h / DRY })
}

/// What a piece has to bear.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Effort {
    /// kN pulled (positive) or pressed, kN·m and kN.
    pub n: f64,
    pub m: f64,
    pub v: f64,
    /// The free lengths: upright, sideways, and that of the pressed edge, m.
    pub upright: f64,
    pub sideways: f64,
    pub edge: f64,
}

/// How much of its strength a piece uses, and what stops it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Used {
    pub rate: f64,
    pub by: &'static str,
}

pub(super) const STRENGTH: &str = "strength";
pub(super) const BUCKLING: &str = "buckling";
pub(super) const SIDE_BUCKLING: &str = "side buckling";
pub(super) const SHEAR: &str = "shear";
pub(super) const DEFLECTION: &str = "deflection";
pub(super) const BURNT: &str = "section burnt away";

fn buckling(free: f64, turning: f64, m: &Strength) -> f64 {
    let l = free * 1e3 / turning / std::f64::consts::PI * (m.press / m.e_low).sqrt();
    if l <= 0.3 {
        return 1.0;
    }
    let k = 0.5 * (1.0 + if m.laminated { 0.1 } else { 0.2 } * (l - 0.3) + l * l);
    1.0 / (k + (k * k - l * l).sqrt())
}

fn side_buckling(s: Timber, m: &Strength, free: f64) -> f64 {
    if free <= 0.0 {
        return 1.0;
    }
    let (b, h) = s.dry();
    let x = (m.bend / (0.78 * b * b * m.e_low / (h * (0.9 * free * 1e3 + 2.0 * h)))).sqrt();
    if x <= 0.75 {
        1.0
    } else if x <= 1.4 {
        1.56 - 0.75 * x
    } else {
        1.0 / (x * x)
    }
}

/// How much of its strength `s` uses under `e`. `lasting`: what the time the load stays leaves of the strength; `rare`: without the safety on the timber.
pub(super) fn used(s: Timber, m: &Strength, e: &Effort, lasting: f64, rare: bool) -> Used {
    let (b, h) = s.dry();
    let k = lasting / if rare { 1.0 } else { m.safety };
    let small = if m.laminated { (600.0 / h).powf(0.1).clamp(1.0, 1.1) } else { (150.0 / h).powf(0.2).clamp(1.0, 1.3) };
    let (axial, bending) = (e.n.abs() * 1e3 / (b * h), e.m.abs() * 1e6 / (b * h * h / 6.0));
    let edge = if e.m == 0.0 { 1.0 } else { side_buckling(s, m, e.edge) };
    let bend = m.bend * small * k;
    let mut out = Used { rate: 0.0, by: STRENGTH };
    let mut put = |rate: f64, by: &'static str| {
        if rate > out.rate {
            out = Used { rate, by };
        }
    };
    if e.n >= 0.0 {
        put(axial / (m.pull * small * k) + bending / bend, STRENGTH);
        put(bending / (edge * bend), SIDE_BUCKLING);
    } else {
        let (y, z) = (buckling(e.upright, h / 12f64.sqrt(), m), buckling(e.sideways, b / 12f64.sqrt(), m));
        let press = axial / (m.press * k);
        let slim = y.min(z) < 0.6 && press / y.min(z) > bending / bend;
        put((press / y + bending / bend).max(press / z + 0.7 * bending / bend), if slim { BUCKLING } else { STRENGTH });
        if edge < 1.0 {
            put((bending / (edge * bend)).powi(2) + press / z, SIDE_BUCKLING);
        }
    }
    // Cracks leave two thirds of the width to shear.
    put(1.5 * e.v.abs() * 1e3 / (0.67 * b * h) / (m.shear * k), SHEAR);
    out
}

/// A piece cut into another that it pushes on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Notch {
    pub deep_mm: f64,
    /// What is left behind the notch, mm.
    pub heel_mm: f64,
    pub rate: f64,
}

/// The notch a piece that pushes `force` kN at `angle` degrees needs in one `b` by `h` mm.
pub(super) fn notch(force: f64, angle: f64, b: f64, h: f64, m: &Strength) -> Notch {
    let deep = h / if angle <= 50.0 { 4.0 } else { 6.0 };
    let half = (angle / 2.0).to_radians();
    Notch {
        deep_mm: deep,
        heel_mm: (force * 1e3 * angle.to_radians().cos() / (b * m.shear / m.safety)).max(200.0),
        rate: force * 1e3 * half.cos().powi(2) / (b * deep) / m.slanted(half),
    }
}

/// How much of its strength the head of a piece cut to lean on another uses: `force` kN on its section, `angle` radians to the grain of the other.
pub(super) fn leaning(force: f64, s: Timber, angle: f64, m: &Strength) -> f64 {
    let (b, h) = s.dry();
    force * 1e3 * angle.sin() / (b * h) / m.slanted(angle)
}
