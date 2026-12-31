//! A curtain wall: a glazed façade along a path, divided into modules by its mullions and in height by its transoms, each panel glazed, solid or opening,
//! with doors. [`CurtainParams::build`] places every piece once; the plan, the takeoff, the building's file and the 3D view read it. Like the other plan objects it is a block reference to an anonymous block, its data travelling as extended data of its own registered application.

use cadcraft_geom::{PolyVertex, Vec2};
use serde::{Deserialize, Serialize};

use super::design::MAX_DESIGN_VERTICES;
use super::metalwork::{add_quantities, choices};
use super::part::{line, poly};
use super::{HvacPiece, HvacUnits, WorkQuantity, check_label_height, check_name, hex_colour, invalid, label, v3, xdata};
use crate::{EntityKind, LwPolyline, RawTag, Result};

/// The registered application name and format of a curtain wall's data.
pub const CURTAIN_APP: &str = "CADCRAFT_CURTAIN";
const CURTAIN_FORMAT: &str = "CURTAIN1";
/// The layers of the frame (mullions and the outline) and of the glass.
pub const CURTAIN_LAYER: &str = "A-GLAZ-CURT";
pub const CURTAIN_GLASS_LAYER: &str = "A-GLAZ";
/// Most mullions, panels, transoms and panels set one by one, of one curtain wall.
const MAX_MULLIONS: usize = 4000;
const MAX_PANELS: usize = 100_000;
const MAX_TRANSOMS: usize = 40;
const MAX_CELLS: usize = 5000;
/// The width of a mullion and the height of a transom, seen from the front, mm.
pub const CURTAIN_BAR_MM: f64 = 50.0;
/// The height of a door and the narrowest module that leaves 900 mm to pass through one, mm.
const DOOR_MM: f64 = 2150.0;
const DOOR_MODULE_MM: f64 = 930.0;
/// The least there is between two transoms, and over a door for a panel, mm.
const LEAST_ROW_MM: f64 = 150.0;
/// The height over its foot the plan is cut at, mm.
const PLAN_CUT_MM: f64 = 1200.0;
/// The thickness of the glass and of a solid panel, mm.
pub const CURTAIN_GLASS_MM: f64 = 28.0;
pub const CURTAIN_SOLID_MM: f64 = 60.0;

choices! {
    /// The glass of a curtain wall.
    CurtainGlazing {
        Clear = "clear", "Clear glass";
        Tinted = "tinted", "Tinted glass";
        Opal = "opal", "Milky white glass";
        Mirror = "mirror", "Mirror glass";
    }
}

choices! {
    /// What fills a panel.
    CurtainFill {
        Glazed = "glazed", "Glazed";
        Solid = "solid", "Solid panel";
        Window = "window", "Opening light";
        Door = "door", "Glazed door";
    }
}

/// What one panel is, when it is not glazed: its module along the path and its row from the foot, both from 0. A door takes the foot of its module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurtainCell {
    pub bay: usize,
    pub row: usize,
    pub fill: CurtainFill,
}

/// A mullion: its middle in plan and the way the façade runs there; `corner` where two sides meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurtainMullion {
    pub at: Vec2,
    pub dir: Vec2,
    pub corner: bool,
}

/// A horizontal bar between two mullions, `z_mm` its middle over the foot; `edge` at the foot and at the head of the façade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurtainRail {
    pub a: Vec2,
    pub b: Vec2,
    pub z_mm: f64,
    pub edge: bool,
}

/// A panel from the middle of a mullion to the middle of the next, between two heights over the foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurtainPanel {
    pub bay: usize,
    pub row: usize,
    pub fill: CurtainFill,
    pub a: Vec2,
    pub b: Vec2,
    pub z0_mm: f64,
    pub z1_mm: f64,
}

/// Every piece of a curtain wall, millimetres, in the axes of its block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurtainBuilt {
    pub mullions: Vec<CurtainMullion>,
    pub rails: Vec<CurtainRail>,
    pub panels: Vec<CurtainPanel>,
}

impl CurtainPanel {
    pub fn width_mm(&self) -> f64 {
        self.a.dist(self.b)
    }
    pub fn area_m2(&self) -> f64 {
        self.width_mm() * (self.z1_mm - self.z0_mm) / 1.0e6
    }
}

fn default_colour() -> String {
    "#3a3f44".into()
}

fn default_label_mm() -> f64 {
    150.0
}

fn yes() -> bool {
    true
}

/// The glazed façade along a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurtainParams {
    pub name: String,
    /// The path in the block's coordinates (drawing units), open, the first point at the origin.
    pub path: Vec<Vec2>,
    /// The height of the façade, mm.
    pub height_mm: f64,
    /// The spacing of the mullions along the path and of the transoms in height, mm.
    pub panel_mm: f64,
    pub transom_mm: f64,
    /// The width of each module from the start of the path, mm; past the last one the modules are even, `panel_mm` wide at most.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bays_mm: Vec<f64>,
    /// The transoms by their heights over the foot, mm, in order; `None`: one every `transom_mm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transoms_mm: Option<Vec<f64>>,
    /// The panels that are not glazed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<CurtainCell>,
    #[serde(default)]
    pub glazing: CurtainGlazing,
    /// The colour of the frame and of the solid panels, "#rrggbb".
    #[serde(default = "default_colour")]
    pub colour: String,
    /// Outside is on the left of the path as it runs, or on its right: the side the doors open to.
    #[serde(default)]
    pub outside_right: bool,
    /// The depth of the frame in plan, mm.
    pub depth_mm: f64,
    /// The height of the foot above the floor, mm.
    #[serde(default)]
    pub elevation_mm: f64,
    #[serde(default = "yes")]
    pub show_label: bool,
    #[serde(default = "default_label_mm")]
    pub label_height_mm: f64,
    #[serde(default)]
    pub units: HvacUnits,
}

/// What a curtain wall is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurtainCount {
    /// The glazed panels, the mullions and their total length (m), the transoms and their total length (m), and the area of the façade (m²).
    pub panels: usize,
    pub mullions: usize,
    pub mullion_m: f64,
    pub transoms: usize,
    pub transom_m: f64,
    pub area_m2: f64,
    /// The areas that are glazed (doors and opening lights included) and solid, m², the doors and the opening lights.
    pub glazed_m2: f64,
    pub solid_m2: f64,
    pub doors: usize,
    pub windows: usize,
}

impl CurtainParams {
    /// A façade of 3 m with a mullion every 1500 mm and a transom every 1200 mm along `path`, a frame 100 mm deep.
    pub fn new(name: &str, path: Vec<Vec2>, units: HvacUnits) -> CurtainParams {
        CurtainParams {
            name: name.trim().to_string(),
            path,
            height_mm: 3000.0,
            panel_mm: 1500.0,
            transom_mm: 1200.0,
            bays_mm: Vec::new(),
            transoms_mm: None,
            cells: Vec::new(),
            glazing: CurtainGlazing::default(),
            colour: default_colour(),
            outside_right: false,
            depth_mm: 100.0,
            elevation_mm: 0.0,
            show_label: true,
            label_height_mm: default_label_mm(),
            units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_name("curtain wall", &self.name)?;
        check_label_height(self.label_height_mm)?;
        self.units.validate()?;
        if self.path.len() < 2
            || self.path.len() > MAX_DESIGN_VERTICES
            || self.path.iter().any(|p| !p.is_finite() || p.x.abs() > 1e12 || p.y.abs() > 1e12)
        {
            return Err(invalid(format!("A curtain wall's path has 2 to {MAX_DESIGN_VERTICES} usable points.")));
        }
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        if !(ok(self.height_mm, 300.0, 100_000.0)
            && ok(self.panel_mm, 300.0, 10_000.0)
            && ok(self.transom_mm, 300.0, 10_000.0)
            && ok(self.depth_mm, 20.0, 1000.0))
        {
            return Err(invalid(
                "A curtain wall is 300 to 100000 mm high, with mullions 300 to 10000 mm apart, transoms 300 to 10000 mm apart and a frame 20 to 1000 mm deep.",
            ));
        }
        if !(self.elevation_mm.is_finite() && self.elevation_mm.abs() <= 1.0e5) {
            return Err(invalid("A curtain wall's elevation is not a usable number."));
        }
        if self.bays_mm.len() > MAX_MULLIONS || self.bays_mm.iter().any(|w| !ok(*w, 200.0, 10_000.0)) {
            return Err(invalid("Each module of a curtain wall is 200 to 10000 mm wide."));
        }
        let heights = self.transoms_mm.as_deref().unwrap_or_default();
        if heights.len() > MAX_TRANSOMS
            || heights.iter().any(|z| !ok(*z, LEAST_ROW_MM, 100_000.0))
            || heights.windows(2).any(|w| w[1] - w[0] < LEAST_ROW_MM)
        {
            return Err(invalid(format!("A curtain wall has at most {MAX_TRANSOMS} transoms by their heights, {LEAST_ROW_MM} mm apart or more.")));
        }
        if self.cells.len() > MAX_CELLS {
            return Err(invalid(format!("At most {MAX_CELLS} panels of a curtain wall are set one by one.")));
        }
        if hex_colour(&self.colour).as_ref() != Some(&self.colour) {
            return Err(invalid("The colour of the frame is written \"#rrggbb\"."));
        }
        let len = self.length_mm();
        let most = (len / self.panel_mm).ceil() + (self.bays_mm.len() + self.path.len()) as f64;
        if !(len.is_finite() && len > 0.0) || most > MAX_MULLIONS as f64 {
            return Err(invalid(format!("A curtain wall has a length and at most {MAX_MULLIONS} mullions.")));
        }
        if most * (self.levels().len() + 1) as f64 > MAX_PANELS as f64 {
            return Err(invalid(format!("A curtain wall has at most {MAX_PANELS} panels.")));
        }
        Ok(())
    }

    /// The length of the path, mm.
    pub fn length_mm(&self) -> f64 {
        self.path.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() * self.units.mm_per_unit
    }

    /// The heights of the transoms over the foot, mm: those that leave a panel under the head.
    pub fn levels(&self) -> Vec<f64> {
        match &self.transoms_mm {
            Some(all) => all.iter().copied().filter(|z| *z <= self.height_mm - LEAST_ROW_MM).collect(),
            None => {
                let rows = (self.height_mm / self.transom_mm).ceil().max(1.0) as usize;
                (1..rows).map(|k| k as f64 * self.transom_mm).collect()
            }
        }
    }

    /// `n` transoms: the first at the height of a sill, the others shared out over it.
    pub fn shared_transoms(&self, n: usize) -> Vec<f64> {
        let h = self.height_mm;
        let first = if h > 1800.0 { 900.0 } else { h / (n + 1) as f64 };
        (0..n).map(|k| (first + (h - first) * k as f64 / n as f64).round()).collect()
    }

    /// The straight sides of the façade, mm.
    fn segments(&self) -> Vec<(Vec2, Vec2)> {
        let mm = self.units.mm_per_unit;
        self.path.windows(2).map(|w| (w[0] * mm, w[1] * mm)).filter(|(a, b)| a.dist(*b) > 1.0).collect()
    }

    /// The way out, for a side that runs along `dir`.
    pub fn outward(&self, dir: Vec2) -> Vec2 {
        dir.perp() * if self.outside_right { -1.0 } else { 1.0 }
    }

    /// The ends of each module: every side of the façade has whole ones, so that a mullion stands at each corner.
    pub fn modules(&self) -> Vec<(Vec2, Vec2)> {
        let mut typed = self.bays_mm.iter().copied();
        let mut out = Vec::new();
        for (a, b) in self.segments() {
            let len = a.dist(b);
            let dir = (b - a) / len;
            let mut s = 0.0;
            while len - s > 1.0 {
                match typed.next() {
                    // What the side has left is the last module, however wide it was asked.
                    Some(w) => {
                        let next = if s + w > len - 1.0 { len } else { s + w };
                        out.push((a + dir * s, a + dir * next));
                        s = next;
                    }
                    None => {
                        let n = ((len - s) / self.panel_mm - 1e-6).ceil().max(1.0);
                        let w = (len - s) / n;
                        out.extend((0..n as usize).map(|k| (a + dir * (s + w * k as f64), a + dir * (s + w * (k + 1) as f64))));
                        s = len;
                    }
                }
            }
        }
        out
    }

    /// Whether the foot of module `bay` is a door.
    pub fn has_door(&self, bay: usize) -> bool {
        self.cells.iter().any(|c| c.bay == bay && c.fill == CurtainFill::Door)
    }

    /// Sets what fills the panel of module `bay` in `row`. A door goes at the foot whatever the row, and anything else at the foot takes a door away.
    pub fn set_cell(&mut self, bay: usize, row: usize, fill: CurtainFill) {
        let row = if fill == CurtainFill::Door { 0 } else { row };
        self.cells.retain(|c| (c.bay, c.row) != (bay, row));
        if fill != CurtainFill::Glazed {
            self.cells.push(CurtainCell { bay, row, fill });
        }
    }

    pub fn build(&self) -> CurtainBuilt {
        let mut out = CurtainBuilt::default();
        let modules = self.modules();
        let (Some(first), Some(last)) = (modules.first(), modules.last()) else { return out };
        let closed = modules.len() > 2 && first.0.dist(last.1) < 1.0;
        let way = |m: &(Vec2, Vec2)| (m.1 - m.0).normalized();
        for (k, m) in modules.iter().enumerate() {
            let before = if k > 0 { Some(&modules[k - 1]) } else { closed.then_some(last) };
            // Two sides that go on straight have no corner.
            let corner = before.is_some_and(|b| way(b).cross(way(m)).abs() > 0.02 || way(b).dot(way(m)) < 0.0);
            out.mullions.push(CurtainMullion { at: m.0, dir: way(m), corner });
        }
        if !closed {
            out.mullions.push(CurtainMullion { at: last.1, dir: way(last), corner: false });
        }
        let levels = self.levels();
        let (h, half) = (self.height_mm, CURTAIN_BAR_MM / 2.0);
        for (bay, &(a, b)) in modules.iter().enumerate() {
            let fill = |row: usize| self.cells.iter().find(|c| (c.bay, c.row) == (bay, row)).map_or(CurtainFill::Glazed, |c| c.fill);
            let mut rail = |z_mm: f64, edge: bool| out.rails.push(CurtainRail { a, b, z_mm, edge });
            let mut z0 = 0.0;
            if self.has_door(bay) {
                // The door goes to the head when nothing is left over it for a panel.
                z0 = if h - DOOR_MM < 2.0 * LEAST_ROW_MM { h } else { DOOR_MM };
                out.panels.push(CurtainPanel { bay, row: 0, fill: CurtainFill::Door, a, b, z0_mm: 0.0, z1_mm: z0 });
                if z0 < h {
                    rail(z0, false);
                }
            } else {
                rail(half, true);
            }
            rail(h - half, true);
            for (row, z1) in levels.iter().copied().chain([h]).enumerate() {
                if z1 - z0 < LEAST_ROW_MM {
                    continue;
                }
                // Over a door, the row that starts under its head is what is left of it.
                let fill = if fill(row) == CurtainFill::Door { CurtainFill::Glazed } else { fill(row) };
                out.panels.push(CurtainPanel { bay, row, fill, a, b, z0_mm: z0, z1_mm: z1 });
                if z1 < h {
                    rail(z1, false);
                }
                z0 = z1;
            }
        }
        out
    }

    pub fn count(&self) -> CurtainCount {
        let w = self.build();
        let mut n = CurtainCount {
            panels: w.panels.len(),
            mullions: w.mullions.len(),
            mullion_m: w.mullions.len() as f64 * self.height_mm / 1000.0,
            transoms: self.levels().len(),
            transom_m: w.rails.iter().filter(|r| !r.edge).map(|r| r.a.dist(r.b) / 1000.0).sum(),
            area_m2: self.length_mm() * self.height_mm / 1.0e6,
            ..CurtainCount::default()
        };
        for p in &w.panels {
            match p.fill {
                CurtainFill::Solid => n.solid_m2 += p.area_m2(),
                CurtainFill::Door => n.doors += 1,
                CurtainFill::Window => n.windows += 1,
                CurtainFill::Glazed => {}
            }
        }
        n.glazed_m2 = n.area_m2 - n.solid_m2;
        n
    }

    /// Every piece to buy. Lengths go from axis to axis of the bars, areas from axis to axis of the panels: neither cuts nor joints are taken off.
    pub fn quantities(&self) -> Vec<WorkQuantity> {
        const OBJECT: &str = "Curtain wall";
        let w = self.build();
        let mut out = Vec::new();
        let mut add = |item: &str, detail: String, count: Option<usize>, length_m: Option<f64>, area_m2: Option<f64>| {
            add_quantities(&mut out, vec![WorkQuantity { count, length_m, area_m2, ..WorkQuantity::new(OBJECT, item, detail) }]);
        };
        let section = format!("{CURTAIN_BAR_MM:.0}x{:.0} mm", self.depth_mm);
        let tall = self.height_mm / 1000.0;
        let mut bars = 0.0;
        for m in &w.mullions {
            add(if m.corner { "Corner mullion" } else { "Mullion" }, section.clone(), Some(1), Some(tall), None);
            bars += tall;
        }
        for r in &w.rails {
            let long = r.a.dist(r.b) / 1000.0;
            add(if r.edge { "Foot and head rail" } else { "Transom" }, section.clone(), Some(1), Some(long), None);
            bars += long;
        }
        add("Pressure plate and cover cap", format!("{CURTAIN_BAR_MM:.0} mm"), None, Some(bars), None);
        for p in &w.panels {
            let size = || format!("{:.0}x{:.0} mm", p.width_mm(), p.z1_mm - p.z0_mm);
            let round = 2.0 * (p.width_mm() + p.z1_mm - p.z0_mm) / 1000.0;
            match p.fill {
                CurtainFill::Glazed => add("Glazing", self.glazing.label().into(), Some(1), None, Some(p.area_m2())),
                CurtainFill::Solid => add("Solid panel", self.colour.clone(), Some(1), None, Some(p.area_m2())),
                CurtainFill::Window | CurtainFill::Door => {
                    add(p.fill.label(), size(), Some(1), None, Some(p.area_m2()));
                    let set = if p.fill == CurtainFill::Door { "Hardware set of a door" } else { "Hardware set of an opening light" };
                    add(set, String::new(), Some(1), None, None);
                }
            }
            if p.fill != CurtainFill::Door {
                // One seal inside and one outside, all round; two blocks carry the panel.
                add("Seal", String::new(), None, Some(2.0 * round), None);
                add("Setting block", String::new(), Some(2), None, None);
            }
        }
        // Each mullion is held at its foot and at its head.
        add("Fixing bracket of a mullion", String::new(), Some(2 * w.mullions.len()), None, None);
        out
    }

    /// What the reader is told.
    pub fn warnings(&self) -> Vec<&'static str> {
        let w = self.build();
        let mut out = Vec::new();
        if w.panels.iter().any(|p| p.fill == CurtainFill::Door && p.width_mm() < DOOR_MODULE_MM) {
            out.push("A module is too narrow for a 900 mm way through its door.");
        }
        let (bays, rows) = (self.modules().len(), self.levels().len() + 1);
        if self.cells.iter().any(|c| c.bay >= bays || c.row >= rows) {
            out.push("A panel set one by one is outside the grid: it is not drawn.");
        }
        out
    }

    /// The corners in plan of mullion `m`, mm: at a corner, as wide as the frame is deep.
    pub fn mullion_ring(&self, m: &CurtainMullion) -> [Vec2; 4] {
        // ponytail: a square post along the side that leaves; a mitred section if corners other than right angles must be exact.
        let half = if m.corner { self.depth_mm } else { CURTAIN_BAR_MM } / 2.0;
        let (x, y) = (m.dir * half, m.dir.perp() * (self.depth_mm / 2.0));
        [m.at - x - y, m.at + x - y, m.at + x + y, m.at - x + y]
    }

    pub fn label_text(&self) -> String {
        format!("{} h={:.2} m  {:.0}", self.name, self.height_mm / 1000.0, self.panel_mm)
    }

    /// The plan, cut at the height of a window: the two faces of the frame, the mullions, the glass or the solid panel of each module, the doors open, and
    /// the label.
    pub fn generate(&self) -> Result<Vec<HvacPiece>> {
        self.validate()?;
        let u = |v: Vec2| v / self.units.mm_per_unit;
        let at = |v: Vec2| (u(v).x, u(v).y);
        let mut pieces = Vec::new();
        let mut put = |layer: &'static str, kind: EntityKind| pieces.push(HvacPiece { layer, kind });
        for side in [-1.0, 1.0] {
            let face: Vec<(f64, f64)> = offset(&self.segments(), side * self.depth_mm / 2.0).into_iter().map(at).collect();
            put(CURTAIN_LAYER, poly(&face, false));
        }
        let w = self.build();
        for m in &w.mullions {
            let ring = self.mullion_ring(m).map(at);
            put(CURTAIN_LAYER, poly(&ring, true));
            put(CURTAIN_LAYER, EntityKind::Hatch(super::structure::solid_hatch(&ring)));
        }
        let cut = PLAN_CUT_MM.min(self.height_mm / 2.0);
        for p in w.panels.iter().filter(|p| (p.z0_mm..p.z1_mm).contains(&cut)) {
            let dir = (p.b - p.a).normalized();
            let (a, b, out) = (p.a + dir * (CURTAIN_BAR_MM / 2.0), p.b - dir * (CURTAIN_BAR_MM / 2.0), self.outward(dir));
            let band = |thick: f64| [a - out * (thick / 2.0), b - out * (thick / 2.0), b + out * (thick / 2.0), a + out * (thick / 2.0)].map(at);
            match p.fill {
                CurtainFill::Glazed => put(CURTAIN_GLASS_LAYER, poly(&band(CURTAIN_GLASS_MM), true)),
                CurtainFill::Solid => {
                    put(CURTAIN_LAYER, poly(&band(CURTAIN_SOLID_MM), true));
                    put(CURTAIN_LAYER, EntityKind::Hatch(super::structure::solid_hatch(&band(CURTAIN_SOLID_MM))));
                }
                CurtainFill::Window => {
                    put(CURTAIN_GLASS_LAYER, poly(&band(CURTAIN_GLASS_MM), true));
                    // It tilts out at its foot.
                    let tip = (a + b) / 2.0 + out * (self.depth_mm / 2.0 + 150.0);
                    put(CURTAIN_LAYER, line(at(a), at(tip)));
                    put(CURTAIN_LAYER, line(at(tip), at(b)));
                }
                CurtainFill::Door => {
                    let open = a + out * a.dist(b);
                    put(CURTAIN_LAYER, line(at(a), at(open)));
                    // A quarter turn, from the leaf open to where it shuts.
                    let turn = (std::f64::consts::FRAC_PI_8).tan() * if self.outside_right { 1.0 } else { -1.0 };
                    let vertex = |p: Vec2, bulge: f64| PolyVertex { p: u(p), bulge, start_width: 0.0, end_width: 0.0 };
                    let vertices = vec![vertex(open, turn), vertex(b, 0.0)];
                    put(
                        CURTAIN_LAYER,
                        EntityKind::LwPolyline(LwPolyline { vertices, closed: false, const_width: 0.0, elevation: 0.0, plinegen: false }),
                    );
                }
            }
        }
        if self.show_label
            && let Some(m) = w.mullions.get(w.mullions.len() / 2)
        {
            let h = self.units.to_units(self.label_height_mm);
            put(CURTAIN_LAYER, label(u(m.at) + Vec2::new(0.0, 1.5 * h), h, self.label_text()));
        }
        Ok(pieces)
    }

    pub fn to_xdata(&self) -> Result<Vec<RawTag>> {
        xdata::to_xdata(CURTAIN_APP, CURTAIN_FORMAT, self)
    }

    pub fn from_xdata(tags: &[RawTag]) -> Option<CurtainParams> {
        let p: CurtainParams = xdata::from_xdata(CURTAIN_APP, CURTAIN_FORMAT, tags)?;
        p.validate().is_ok().then_some(p)
    }
}

/// The line `off` to the left of the sides `segments`, its corners where the shifted sides meet.
fn offset(segments: &[(Vec2, Vec2)], off: f64) -> Vec<Vec2> {
    let normal = |s: &(Vec2, Vec2)| (s.1 - s.0).normalized().perp();
    let mut out = Vec::with_capacity(segments.len() + 1);
    for (k, s) in segments.iter().enumerate() {
        let n = normal(s);
        // At a corner, half way between the two sides and farther by what the angle asks; a side that turns back is cut square.
        let shift = match k.checked_sub(1).map(|j| normal(&segments[j]) + n) {
            Some(both) if both.dot(both) > 0.1 => both * (2.0 / both.dot(both)),
            _ => n,
        };
        out.push(s.0 + shift * off);
    }
    if let Some(s) = segments.last() {
        out.push(s.1 + normal(s) * off);
    }
    out
}

/// The curtain wall an object is, when it is a block reference carrying usable data.
pub fn curtain_of(e: &crate::Entity) -> Option<CurtainParams> {
    match &e.kind {
        EntityKind::Insert(_) => CurtainParams::from_xdata(&e.common.xdata),
        _ => None,
    }
}

/// The colour of a curtain wall's layers.
pub(super) fn curtain_layer_color(name: &str) -> Option<cadcraft_color::Color> {
    use cadcraft_color::{Color, Rgb};
    match name {
        CURTAIN_LAYER => Some(Color::True(Rgb(0x50, 0x90, 0xa0))),
        CURTAIN_GLASS_LAYER => Some(Color::True(Rgb(0x80, 0xd0, 0xe8))),
        _ => None,
    }
}

impl crate::Drawing {
    /// Adds a curtain wall along `path` (drawing coordinates).
    pub fn add_curtain(&mut self, space: &crate::Space, mut common: crate::Common, mut p: CurtainParams) -> Result<crate::Handle> {
        let at = p.path.first().copied().ok_or_else(|| invalid("A curtain wall needs a path."))?;
        for v in p.path.iter_mut() {
            *v -= at;
        }
        let pieces = p.generate()?;
        common.xdata = xdata::replace(CURTAIN_APP, &common.xdata, p.to_xdata()?);
        common.layer = CURTAIN_LAYER.into();
        let block = self.hvac_block(pieces, &common.layer);
        self.ensure_layer(CURTAIN_LAYER);
        self.ensure_layer(CURTAIN_GLASS_LAYER);
        let insert = crate::Insert { block, insert: v3(at), ..Default::default() };
        self.add(space, common, EntityKind::Insert(insert))
    }

    /// Gives curtain wall `h` the parameters `p` (path in the block's coordinates), redrawing it in place.
    pub fn regenerate_curtain(&mut self, h: crate::Handle, p: &CurtainParams) -> Result<()> {
        let pieces = p.generate()?;
        let e = self.entity(h).ok_or(crate::DocError::NoEntity(h))?;
        let tags = xdata::replace(CURTAIN_APP, &e.common.xdata, p.to_xdata()?);
        self.regenerate_hvac(h, pieces, tags)?;
        self.ensure_layer(CURTAIN_LAYER);
        self.ensure_layer(CURTAIN_GLASS_LAYER);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(path: &[(f64, f64)]) -> CurtainParams {
        CurtainParams::new("MR1", path.iter().map(|&(x, y)| Vec2::new(x, y)).collect(), HvacUnits::default())
    }

    #[test]
    fn a_curtain_wall_counts_its_panels_mullions_and_transoms() {
        let c = wall(&[(0.0, 0.0), (6000.0, 0.0)]);
        let n = c.count();
        // 6 m at 1500: 4 bays and 5 mullions; 3 m at 1200: 3 rows and 2 transoms.
        assert_eq!((n.panels, n.mullions, n.transoms), (12, 5, 2));
        assert!((n.area_m2 - 18.0).abs() < 1e-9 && (n.mullion_m - 15.0).abs() < 1e-9 && (n.transom_m - 12.0).abs() < 1e-9, "{n:?}");
    }

    #[test]
    fn a_curtain_wall_is_drawn_with_a_mullion_line_at_each_division_and_survives_its_data() {
        let c = wall(&[(0.0, 0.0), (3000.0, 0.0), (3000.0, 3000.0)]);
        let posts = c.generate().unwrap().iter().filter(|p| matches!(p.kind, EntityKind::Hatch(_))).count();
        assert_eq!(posts, 5, "6 m at 1500 mm: 4 bays, 5 mullions");
        let tags = c.to_xdata().unwrap();
        assert_eq!(CurtainParams::from_xdata(&tags), Some(c));
    }

    #[test]
    fn a_mullion_stands_at_each_corner_and_the_modules_typed_come_first() {
        let mut c = wall(&[(0.0, 0.0), (4000.0, 0.0), (4000.0, 2500.0)]);
        c.bays_mm = vec![900.0, 700.0];
        let modules = c.modules();
        assert!((modules[0].0.dist(modules[0].1) - 900.0).abs() < 1e-6 && (modules[1].0.dist(modules[1].1) - 700.0).abs() < 1e-6);
        assert!(modules.iter().all(|m| m.0.dist(m.1) <= c.panel_mm + 1e-6), "{modules:?}");
        let corners: Vec<Vec2> = c.build().mullions.iter().filter(|m| m.corner).map(|m| m.at).collect();
        assert!(corners.len() == 1 && corners[0].near(Vec2::new(4000.0, 0.0), 1e-6), "{corners:?}");
    }

    #[test]
    fn panels_doors_and_lights_share_the_whole_facade_and_are_all_in_the_takeoff() {
        let mut c = wall(&[(0.0, 0.0), (6000.0, 0.0)]);
        c.transoms_mm = Some(c.shared_transoms(2));
        for bay in 0..4 {
            c.set_cell(bay, 0, CurtainFill::Solid);
        }
        c.set_cell(1, 2, CurtainFill::Door);
        c.set_cell(3, 2, CurtainFill::Window);
        let (w, n) = (c.build(), c.count());
        let area: f64 = w.panels.iter().map(CurtainPanel::area_m2).sum();
        assert!((area - n.area_m2).abs() < 1e-6, "no hole and nothing twice: {area} {n:?}");
        assert_eq!((n.doors, n.windows), (1, 1));
        let q = c.quantities();
        let sum: f64 = q.iter().filter_map(|q| q.area_m2).sum();
        assert!((sum - n.area_m2).abs() < 1e-6, "{q:?}");
        for item in [
            "Mullion",
            "Transom",
            "Foot and head rail",
            "Glazing",
            "Solid panel",
            "Glazed door",
            "Opening light",
            "Seal",
            "Fixing bracket of a mullion",
        ] {
            assert!(q.iter().any(|q| q.item == item), "{item} is missing: {q:?}");
        }
        // Glass at the foot takes the door away.
        c.set_cell(1, 0, CurtainFill::Glazed);
        assert_eq!(c.count().doors, 0);
    }

    #[test]
    fn hostile_curtain_walls_are_refused() {
        let mut c = wall(&[(0.0, 0.0), (6000.0, 0.0)]);
        for bad in [f64::NAN, -5.0, 1.0e12] {
            c.panel_mm = bad;
            assert!(c.validate().is_err());
        }
        c.panel_mm = 1500.0;
        assert!(wall(&[(0.0, 0.0), (0.0, 0.0)]).validate().is_err());
        assert!(wall(&[(0.0, 0.0), (1.0e11, 0.0)]).validate().is_err(), "more than 4000 mullions");
        assert!(wall(&[(0.0, 0.0)]).validate().is_err());
    }
}
