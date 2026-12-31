//! Sections of timber and of steel, how strong they are, and how much of it a load uses: bending, tension, compression with buckling, side buckling, shear,
//! and what is left of the timber in a fire. Strengths in N/mm², sizes in mm, lengths in m, forces in kN and kN·m.

use cadcraft_geom::Vec2;

use super::{FrameModel, FramePart, TimberClass};

/// What is inside the `b` by `h` box of a section, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SectionForm {
    /// Timber, full.
    Solid,
    /// A rolled I with parallel flanges: its web, its flanges and the radius between them.
    Beam { web: f64, flange: f64, round: f64 },
    /// A hollow section and its wall.
    Tube { wall: f64 },
    /// A round bar.
    Rod,
}

/// A section, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub b: f64,
    pub h: f64,
    pub form: SectionForm,
}

/// Commercial sizes are those of damp timber: it is reckoned 2 % smaller, dry.
const DRY: f64 = 0.98;

impl Section {
    pub(super) const BRACE: Section = Section::solid(75.0, 100.0);
    pub(super) const LATH: Section = Section::solid(36.0, 97.0);
    /// A valley board, laid flat.
    pub(super) const BOARD: Section = Section::solid(200.0, 27.0);
    /// The rods that hold the purlins of a steel frame down the slope, and the tubes that keep the bottom chords of its trusses in line.
    pub(super) const SAG_ROD: Section = Section::rod(12.0);
    pub(super) const CHORD_TIE: Section = Section::tube(60.0, 60.0, 3.0);

    pub const fn solid(b: f64, h: f64) -> Section {
        Section { b, h, form: SectionForm::Solid }
    }

    const fn rod(d: f64) -> Section {
        Section { b: d, h: d, form: SectionForm::Rod }
    }

    const fn tube(b: f64, h: f64, wall: f64) -> Section {
        Section { b, h, form: SectionForm::Tube { wall } }
    }

    /// "75x225" for timber, "80x80x4" for a tube, "IPE 200" for a rolled beam, "D20" for a round bar, with any usual sign between the numbers.
    pub fn parse(text: &str) -> Option<Section> {
        let t = text.trim().to_ascii_lowercase().replace(['×', '*', '/'], "x").replace(',', ".");
        if let Some(h) = t.strip_prefix("ipe") {
            let h: f64 = h.trim().parse().ok()?;
            return BEAMS.iter().find(|s| s.h == h).copied();
        }
        if let Some(d) = t.strip_prefix(['d', 'ø', 'Ø']) {
            return d.trim().parse::<f64>().ok().filter(|v| (8.0..=100.0).contains(v)).map(Section::rod);
        }
        let sizes = t.split('x').map(|v| v.trim().parse::<f64>().ok()).collect::<Option<Vec<f64>>>()?;
        let side = |v: f64| (20.0..=2000.0).contains(&v);
        match sizes[..] {
            [b, h] if side(b) && side(h) => Some(Section::solid(b, h)),
            [b, h, wall] if side(b) && side(h) && wall >= 1.0 && wall < b.min(h) / 2.0 => Some(Section::tube(b, h, wall)),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self.form {
            SectionForm::Solid => format!("{}x{}", self.b, self.h),
            SectionForm::Beam { .. } => format!("IPE {}", self.h),
            SectionForm::Tube { wall } => format!("{}x{}x{wall}", self.b, self.h),
            SectionForm::Rod => format!("D{}", self.b),
        }
    }

    fn form_is_beam(&self) -> bool {
        matches!(self.form, SectionForm::Beam { .. })
    }

    pub fn is_steel(&self) -> bool {
        self.form != SectionForm::Solid
    }

    /// Its outline, mm: x along its width and y along its height from its middle, anticlockwise; then the inside of a tube.
    pub fn outline(&self) -> Vec<Vec<Vec2>> {
        let (x, y) = (self.b / 2.0, self.h / 2.0);
        let ring = |x: f64, y: f64| vec![Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)];
        match self.form {
            SectionForm::Solid => vec![ring(x, y)],
            SectionForm::Tube { wall } => vec![ring(x, y), ring(x - wall, y - wall)],
            SectionForm::Beam { web, flange, .. } => {
                let (w, f) = (web / 2.0, y - flange);
                let half = [(-x, -y), (x, -y), (x, -f), (w, -f), (w, f), (x, f)];
                vec![half.iter().chain(half.map(|(x, y)| (-x, -y)).iter()).map(|(x, y)| Vec2::new(*x, *y)).collect()]
            }
            SectionForm::Rod => vec![(0..16).map(|k| Vec2::from_angle(f64::from(k) * std::f64::consts::TAU / 16.0) * x).collect()],
        }
    }

    /// The dry width and height: steel does not shrink.
    pub(super) fn dry(&self) -> (f64, f64) {
        let k = if self.is_steel() { 1.0 } else { DRY };
        (self.b * k, self.h * k)
    }

    /// mm².
    pub(super) fn area(&self) -> f64 {
        let (b, h) = self.dry();
        match self.form {
            SectionForm::Solid => b * h,
            SectionForm::Beam { web, flange, round } => 2.0 * b * flange + (h - 2.0 * flange) * web + 0.8584 * round * round,
            SectionForm::Tube { wall } => b * h - (b - 2.0 * wall) * (h - 2.0 * wall),
            SectionForm::Rod => std::f64::consts::PI * b * b / 4.0,
        }
    }

    /// mm⁴, bending upright.
    pub(super) fn inertia(&self) -> f64 {
        let (b, h) = self.dry();
        match self.form {
            SectionForm::Solid => b * h.powi(3) / 12.0,
            SectionForm::Beam { web, flange, round } => {
                let roots = 0.8584 * round * round * (h / 2.0 - flange - 0.2234 * round).powi(2);
                (b * h.powi(3) - (b - web) * (h - 2.0 * flange).powi(3)) / 12.0 + roots
            }
            SectionForm::Tube { wall } => (b * h.powi(3) - (b - 2.0 * wall) * (h - 2.0 * wall).powi(3)) / 12.0,
            SectionForm::Rod => std::f64::consts::PI * b.powi(4) / 64.0,
        }
    }

    /// mm⁴, bending sideways.
    pub(super) fn inertia_aside(&self) -> f64 {
        let (b, h) = self.dry();
        match self.form {
            SectionForm::Solid | SectionForm::Tube { .. } | SectionForm::Rod => Section { b: self.h, h: self.b, ..*self }.inertia(),
            SectionForm::Beam { web, flange, .. } => (2.0 * flange * b.powi(3) + (h - 2.0 * flange) * web.powi(3)) / 12.0,
        }
    }

    /// kg per metre: timber is weighed at its commercial size.
    pub(super) fn mass(&self, m: &Strength) -> f64 {
        let area = if self.is_steel() { self.area() } else { self.b * self.h };
        area * 1e-6 * m.density
    }

    /// kN per metre.
    pub(super) fn weight(&self, m: &Strength) -> f64 {
        self.mass(m) * 0.00981
    }
}

macro_rules! sizes {
    ($($b:literal x $h:literal),+ $(,)?) => { &[$(Section::solid($b as f64, $h as f64)),+] };
}

/// Rolled beams: height, width, web, flange and radius.
macro_rules! beams {
    ($(($h:literal, $b:literal, $w:literal, $f:literal, $r:literal)),+ $(,)?) => {
        &[$(Section { b: $b as f64, h: $h as f64, form: SectionForm::Beam { web: $w as f64, flange: $f as f64, round: $r as f64 } }),+]
    };
}

macro_rules! tubes {
    ($(($b:literal, $t:literal)),+ $(,)?) => { &[$(Section::tube($b as f64, $b as f64, $t as f64)),+] };
}

const BEAMS: &[Section] = beams![
    (80, 46, 3.8, 5.2, 5),
    (100, 55, 4.1, 5.7, 7),
    (120, 64, 4.4, 6.3, 7),
    (140, 73, 4.7, 6.9, 7),
    (160, 82, 5, 7.4, 9),
    (180, 91, 5.3, 8, 9),
    (200, 100, 5.6, 8.5, 12),
    (220, 110, 5.9, 9.2, 12),
    (240, 120, 6.2, 9.8, 15),
    (270, 135, 6.6, 10.2, 15),
    (300, 150, 7.1, 10.7, 15),
    (330, 160, 7.5, 11.5, 18),
    (360, 170, 8, 12.7, 18),
    (400, 180, 8.6, 13.5, 21),
    (450, 190, 9.4, 14.6, 21),
    (500, 200, 10.2, 16, 21),
    (550, 210, 11.1, 17.2, 24),
    (600, 220, 12, 19, 24),
];
const TUBES: &[Section] = tubes![
    (40, 3),
    (50, 3),
    (60, 3),
    (60, 4),
    (70, 4),
    (80, 4),
    (90, 5),
    (100, 5),
    (120, 5),
    (120, 6),
    (140, 6),
    (150, 8),
    (180, 8),
    (200, 8),
    (200, 10),
    (250, 10)
];
const RODS: &[Section] =
    &[Section::rod(16.0), Section::rod(20.0), Section::rod(24.0), Section::rod(30.0), Section::rod(36.0), Section::rod(42.0), Section::rod(48.0)];

const RAFTERS: &[Section] = sizes![50 x 75, 65 x 75, 50 x 100, 65 x 100, 75 x 100, 75 x 125, 75 x 150, 75 x 175, 75 x 200, 75 x 225];
const PURLINS: &[Section] = sizes![
    65 x 150, 65 x 175, 75 x 175, 75 x 200, 75 x 225, 100 x 200, 100 x 225, 100 x 250, 100 x 300, 120 x 300, 120 x 360, 140 x 360, 140 x 400, 160 x 480,
    160 x 560, 200 x 640
];
const LARGE: &[Section] = sizes![
    75 x 150, 75 x 175, 75 x 200, 75 x 225, 100 x 200, 100 x 225, 100 x 250, 100 x 300, 120 x 300, 120 x 360, 140 x 400, 160 x 480, 160 x 560, 200 x 640
];
const SMALL: &[Section] = sizes![75 x 75, 75 x 100, 75 x 125, 75 x 150, 100 x 100, 100 x 150, 100 x 200, 150 x 150, 150 x 200, 200 x 200, 200 x 250];
const TRUSSED: &[Section] = sizes![
    36 x 72, 36 x 97, 36 x 112, 36 x 122, 36 x 147, 36 x 172, 36 x 197, 36 x 222, 47 x 172, 47 x 197, 47 x 222, 72 x 222, 72 x 247, 94 x 247, 94 x 300
];
const LAMINATED: &[Section] = sizes![
    90 x 225, 90 x 270, 90 x 315, 115 x 315, 115 x 360, 115 x 405, 140 x 405, 140 x 450, 140 x 495, 140 x 540, 160 x 600, 160 x 680, 180 x 760, 200 x 840,
    200 x 960, 210 x 1120, 220 x 1280
];

pub(super) fn catalogue(model: FrameModel, part: FramePart) -> &'static [Section] {
    match part {
        FramePart::Brace if model.steel() => RODS,
        FramePart::Purlin | FramePart::Post if model.steel() => BEAMS,
        FramePart::Principal if model == FrameModel::Portal => BEAMS,
        _ if model.steel() => TUBES,
        _ if model.trussed() => TRUSSED,
        FramePart::Principal if model == FrameModel::Mono => LAMINATED,
        FramePart::Rafter => RAFTERS,
        FramePart::Purlin => PURLINS,
        FramePart::Principal | FramePart::Tie | FramePart::Collar | FramePart::Hip => LARGE,
        FramePart::KingPost | FramePart::Strut | FramePart::Stud | FramePart::Web | FramePart::Brace | FramePart::Post | FramePart::Valley => SMALL,
    }
}

/// How strong a timber, or a steel, is.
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

/// S235: its limit goes undivided, as for sections that bend or buckle.
pub(super) const STEEL: Strength = Strength {
    bend: 235.0,
    pull: 235.0,
    press: 235.0,
    press_across: 235.0,
    shear: 135.7,
    e: 210_000.0,
    e_low: 210_000.0,
    density: 7850.0,
    safety: 1.0,
    laminated: false,
};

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
pub(super) fn burnt(s: Section, m: &Strength, minutes: f64, faces: u8) -> Option<Section> {
    let d = if m.laminated { 0.7 } else { 0.8 } * minutes + (minutes / 20.0).min(1.0) * 7.0;
    let (b, h) = s.dry();
    let (b, h) = (b - 2.0 * d, h - if faces == 3 { d } else { 2.0 * d });
    (b >= 8.0 && h >= 8.0).then_some(Section::solid(b / DRY, h / DRY))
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

fn side_buckling(s: Section, m: &Strength, free: f64) -> f64 {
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

/// The curve buckling goes by for steel: `slim` is the slenderness over the one its limit is reached at, `flaw` how crooked such a piece is.
fn steel_curve(slim: f64, flaw: f64) -> f64 {
    if slim <= 0.2 {
        return 1.0;
    }
    let k = 0.5 * (1.0 + flaw * (slim - 0.2) + slim * slim);
    (1.0 / (k + (k * k - slim * slim).sqrt())).min(1.0)
}

/// What side buckling leaves of a rolled beam whose pressed flange is free over `free` m; a tube and a bar do not turn over.
fn steel_side_buckling(s: Section, m: &Strength, free: f64) -> f64 {
    let SectionForm::Beam { web, flange, .. } = s.form else { return 1.0 };
    if free <= 0.0 {
        return 1.0;
    }
    let (l, side) = (free * 1e3, s.inertia_aside());
    let twist = 81_000.0 * (2.0 * s.b * flange.powi(3) + (s.h - 2.0 * flange) * web.powi(3)) / 3.0;
    let warp = side * (s.h - flange).powi(2) / 4.0;
    let hold = std::f64::consts::PI.powi(2) * m.e * side;
    let critical = hold / (l * l) * (warp / side + l * l * twist / hold).sqrt();
    steel_curve((s.inertia() * 2.0 / s.h * m.bend / critical).sqrt(), if s.h / s.b > 2.0 { 0.34 } else { 0.21 })
}

/// Steel: its limit at the edge of the section, never beyond, with the bending that the push along a bent piece adds.
fn used_steel(s: Section, m: &Strength, e: &Effort) -> Used {
    let (area, upright, aside) = (s.area(), s.inertia(), s.inertia_aside());
    let (axial, bending) = (e.n.abs() * 1e3 / area, e.m.abs() * 1e6 / (2.0 * upright / s.h));
    let turning = if e.m == 0.0 { 1.0 } else { steel_side_buckling(s, m, e.edge) };
    let mut out = Used { rate: (axial + bending) / m.bend, by: STRENGTH };
    if e.n < 0.0 {
        let slim = |free: f64, inertia: f64| free * 1e3 / (inertia / area).sqrt() / (std::f64::consts::PI * (m.e / m.bend).sqrt());
        // Cold-formed tubes are the most crooked.
        let left = steel_curve(slim(e.upright, upright).max(slim(e.sideways, aside)), if s.form_is_beam() { 0.34 } else { 0.49 });
        let critical = std::f64::consts::PI.powi(2) * m.e * upright / (e.upright * 1e3).max(1.0).powi(2);
        let more = 1.0 / (1.0 - e.n.abs() * 1e3 / critical).max(0.3);
        let (press, bend) = (axial / (left * m.bend), more * bending / (turning * m.bend));
        if press + bend > out.rate {
            let by = if press > bend && left < 0.6 {
                BUCKLING
            } else if turning < 0.8 && bend > press {
                SIDE_BUCKLING
            } else {
                STRENGTH
            };
            out = Used { rate: press + bend, by };
        }
    } else if bending / (turning * m.bend) > out.rate {
        out = Used { rate: bending / (turning * m.bend), by: SIDE_BUCKLING };
    }
    let web = match s.form {
        SectionForm::Beam { web, .. } => s.h * web,
        _ => area / 2.0,
    };
    let shear = e.v.abs() * 1e3 / (web * m.shear);
    if shear > out.rate { Used { rate: shear, by: SHEAR } } else { out }
}

/// How much of its strength `s` uses under `e`. `lasting`: what the time the load stays leaves of the strength; `rare`: without the safety on the timber.
pub(super) fn used(s: Section, m: &Strength, e: &Effort, lasting: f64, rare: bool) -> Used {
    if s.is_steel() {
        return used_steel(s, m, e);
    }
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
pub(super) fn leaning(force: f64, s: Section, angle: f64, m: &Strength) -> f64 {
    let (b, h) = s.dry();
    force * 1e3 * angle.sin() / (b * h) / m.slanted(angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_is_read_as_it_is_written_and_its_outline_holds_its_area() {
        for list in [BEAMS, TUBES, RODS, PURLINS] {
            for s in list {
                assert_eq!(Section::parse(&s.name()), Some(*s));
                let drawn =
                    s.outline().iter().map(|r| cadcraft_geom::shoelace(r).abs()).enumerate().fold(0.0, |a, (i, v)| if i == 0 { v } else { a - v });
                let area = if s.is_steel() { s.area() } else { s.b * s.h };
                assert!((drawn / area - 1.0).abs() < 0.08, "{}: {drawn} {area}", s.name());
            }
        }
        for bad in ["IPE 201", "20x20x15", "x", "D900", "10x10", "80x80x4x2", ""] {
            assert_eq!(Section::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_rolled_beam_weighs_and_bends_as_its_published_table_says() {
        // IPE 200: 28.5 cm², 1943 cm⁴, 142 cm⁴, 22.4 kg/m.
        let s = Section::parse("IPE200").unwrap();
        for (found, table) in [(s.area(), 2850.0), (s.inertia(), 1943e4), (s.inertia_aside(), 142e4), (s.mass(&STEEL), 22.4)] {
            assert!((found / table - 1.0).abs() < 0.02, "{found} against {table}");
        }
    }

    #[test]
    fn a_longer_steel_piece_buckles_and_a_free_flange_turns_over() {
        let rate = |name: &str, e: Effort| used(Section::parse(name).unwrap(), &STEEL, &e, 1.0, false).rate;
        let post = |long: f64| rate("IPE 200", Effort { n: -100.0, upright: long, sideways: long, ..Effort::default() });
        assert!(post(6.0) > 2.0 * post(1.0));
        let beam = |free: f64| rate("IPE 200", Effort { m: 20.0, edge: free, ..Effort::default() });
        assert!(beam(6.0) > 1.3 * beam(0.0));
        let tube = |free: f64| rate("100x100x5", Effort { m: 10.0, edge: free, ..Effort::default() });
        assert_eq!(tube(6.0), tube(0.0));
    }
}
