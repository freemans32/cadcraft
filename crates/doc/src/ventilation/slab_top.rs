//! What a slab shows on a plan: its top face (tiles, boards, concrete…), drawn with a few lines at their real size.

use cadcraft_geom::{Vec2, shoelace};

use super::{HvacUnits, SlabParams};
use crate::library::PatternLine;
use crate::wall::{ComponentFunction, WallComponent, WallStyle};

/// The pattern of a slab that shows its top layer, whatever it is.
pub const SLAB_TOP: &str = "TOP";
/// The diagonal lines every slab had before.
pub(super) const DIAGONAL: &str = "ANSI31";
/// Most repeats of a face on one slab: beyond, it is drawn larger.
const MAX_REPEATS: f64 = 400.0;

/// A face a slab can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Tiles,
    Boards,
    Concrete,
    Gravel,
    Strips,
    Carpet,
    Sheet,
}

/// A family of lines, in mm: its angle, its origin, the step to the next line (along, across) and its dashes.
fn family(angle: f64, origin: (f64, f64), delta: (f64, f64), dashes: &[f64]) -> PatternLine {
    PatternLine { angle, origin, delta, dashes: dashes.to_vec(), file: None }
}

/// Small triangles of `side`, `step` apart, turned by `turn` degrees.
fn triangles(side: f64, step: f64, turn: f64) -> [PatternLine; 3] {
    let (delta, dashes) = ((step / 2.0, step * 3f64.sqrt() / 2.0), [side, side - step]);
    let corner = Vec2::from_angle(turn.to_radians()) * side;
    [
        family(turn, (0.0, 0.0), delta, &dashes),
        family(turn + 60.0, (0.0, 0.0), delta, &dashes),
        family(turn + 120.0, (corner.x, corner.y), delta, &dashes),
    ]
}

impl Face {
    const ALL: [Face; 7] = [Face::Tiles, Face::Boards, Face::Concrete, Face::Gravel, Face::Strips, Face::Carpet, Face::Sheet];

    fn name(self) -> &'static str {
        match self {
            Face::Tiles => "TILES",
            Face::Boards => "BOARDS",
            Face::Concrete => "CONCRETE",
            Face::Gravel => "GRAVEL",
            Face::Strips => "STRIPS",
            Face::Carpet => "CARPET",
            Face::Sheet => "SHEET",
        }
    }

    /// The face chosen for `slab`, or that of its top layer; `None` when neither says one.
    fn of(slab: &SlabParams) -> Option<Face> {
        let pattern = slab.pattern.trim();
        if pattern.eq_ignore_ascii_case(SLAB_TOP) {
            return Face::of_material(&slab.style.as_ref()?.components.first()?.name);
        }
        Face::ALL.into_iter().find(|f| pattern.eq_ignore_ascii_case(f.name()))
    }

    /// The face of a layer by its name, English or French; `None` when it says nothing of one.
    fn of_material(name: &str) -> Option<Face> {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        // Vinyl planks are boards before they are vinyl.
        if has(&["plank", "lames"]) {
            Some(Face::Boards)
        } else if has(&["tiles", "tiling", "carrelage", "carreau", "paving", "dallage", "stone", "pierre"]) {
            Some(Face::Tiles)
        } else if has(&["carpet", "moquette"]) {
            Some(Face::Carpet)
        } else if has(&["phenolic", "phénolique", "bakélis", "bakelis", "pvc", "vinyl", "lino", "rubber", "caoutchouc", "cork", "liège", "liege"])
        {
            Some(Face::Sheet)
        } else if has(&["parquet", "laminate", "stratifi", "wood", "board", "timber", "bois", "plancher", "lame"]) {
            Some(Face::Boards)
        } else if has(&["gravel", "gravier", "gravillon"]) {
            Some(Face::Gravel)
        } else if has(&["bitum", "membrane", "waterproof", "étanch", "etanch"]) {
            Some(Face::Strips)
        } else if has(&["concrete", "béton", "beton", "screed", "chape", "mortar", "mortier", "terrazzo", "resin", "résine"]) {
            Some(Face::Concrete)
        } else {
            None
        }
    }

    /// The side of the square one repeat covers, mm: what the size of the drawing goes by.
    fn repeat_mm(self) -> f64 {
        match self {
            Face::Tiles | Face::Strips | Face::Sheet => 3000.0,
            Face::Boards | Face::Concrete | Face::Carpet => 1000.0,
            Face::Gravel => 700.0,
        }
    }

    fn lines(self) -> Vec<PatternLine> {
        match self {
            Face::Tiles => vec![family(0.0, (0.0, 0.0), (0.0, 600.0), &[]), family(90.0, (0.0, 0.0), (0.0, 600.0), &[])],
            // The ends of the boards are staggered from a row to the next.
            Face::Boards => {
                vec![family(0.0, (0.0, 0.0), (0.0, 180.0), &[]), family(90.0, (0.0, 0.0), (180.0, 600.0), &[180.0, -180.0])]
            }
            // Triangles and grains whose steps do not fall together, so it does not read as a grid.
            Face::Concrete => {
                let mut lines = triangles(45.0, 730.0, 17.0).to_vec();
                lines.push(family(38.0, (210.0, 90.0), (130.0, 310.0), &[10.0, -400.0]));
                lines
            }
            Face::Gravel => [triangles(55.0, 330.0, 11.0), triangles(35.0, 410.0, 47.0)].concat(),
            // The rolls, each over the edge of the one before.
            Face::Strips => vec![family(0.0, (0.0, 0.0), (0.0, 1000.0), &[]), family(0.0, (0.0, 100.0), (0.0, 1000.0), &[])],
            // Short tufts, from a row to the next one the other way.
            Face::Carpet => {
                vec![family(45.0, (0.0, 0.0), (120.0, 240.0), &[40.0, -200.0]), family(135.0, (120.0, 0.0), (120.0, 240.0), &[40.0, -200.0])]
            }
            // Rolls 2 m wide.
            Face::Sheet => vec![family(0.0, (0.0, 0.0), (0.0, 2000.0), &[])],
        }
    }
}

impl SlabParams {
    /// The face the slab's top shows: `TILES`, `BOARDS`, `CONCRETE`, `GRAVEL`, `STRIPS`, `CARPET` or `SHEET`, chosen by hand or that of its top layer;
    /// `None` when nothing says it (no style, a layer whose name tells nothing, a pattern of the library or none).
    pub fn top_face(&self) -> Option<&'static str> {
        Face::of(self).map(Face::name)
    }
}

/// The floor coverings on offer for the top of a slab, at a usual thickness.
pub fn floor_coverings() -> Vec<WallComponent> {
    [
        ("Floor tiles", 10.0),
        ("Natural stone floor", 20.0),
        ("Terrazzo", 20.0),
        ("Wooden floor", 14.0),
        ("Laminate floor", 8.0),
        ("Vinyl planks", 5.0),
        ("PVC floor", 3.0),
        ("Linoleum", 2.5),
        ("Rubber floor", 3.0),
        ("Cork floor", 6.0),
        ("Carpet", 8.0),
        ("Waxed concrete", 5.0),
        ("Resin floor", 3.0),
    ]
    .map(|(name, mm)| WallComponent::new(name, mm, ComponentFunction::Finish))
    .to_vec()
}

/// Whether a layer is what is laid on a floor to finish it.
fn covers(c: &WallComponent) -> bool {
    let n = c.name.to_lowercase();
    let poured = ["terrazzo", "waxed", "ciré", "resin", "résine"].iter().any(|w| n.contains(w));
    let laid = matches!(Face::of_material(&n), Some(Face::Tiles | Face::Boards | Face::Carpet | Face::Sheet));
    c.function == ComponentFunction::Finish && (poured || laid)
}

/// What a slab of `style` puts over the tubes of a heated floor, m².K/W: all that is over its screed, or without one the coverings on its top. `None` when
/// it has neither, or a material is not known.
pub(super) fn covering_r(style: &WallStyle) -> Option<f64> {
    let layers = &style.components;
    let screed = |c: &WallComponent| ["screed", "chape"].iter().any(|w| c.name.to_lowercase().contains(w));
    let over = layers.iter().position(screed).unwrap_or_else(|| layers.iter().take_while(|c| covers(c)).count());
    if over == 0 && !layers.first().is_some_and(screed) {
        return None;
    }
    Some(1.0 / super::layers_u(layers.iter().take(over), 0.0, 0.0)?)
}

/// Puts `covering` on top of the slab style, in place of the covering it has.
pub fn set_floor_covering(style: &mut WallStyle, covering: WallComponent) {
    if style.components.first().is_some_and(covers) {
        style.components.remove(0);
    }
    style.components.insert(0, covering);
}

/// How a slab's face is drawn: the lines at their size in mm, the scale to the drawing's units and the angle, radians.
pub(super) struct SlabFace {
    pub lines: Vec<PatternLine>,
    pub scale: f64,
    pub angle: f64,
}

/// The direction of the longest side of `outline` (the first of equal ones), which tiles and boards follow.
fn longest_side(outline: &[Vec2]) -> f64 {
    let next = outline.iter().cycle().skip(1);
    let side = outline.iter().zip(next).map(|(a, b)| *b - *a).reduce(|a, b| if b.len() > a.len() * (1.0 + 1e-6) { b } else { a });
    side.map_or(0.0, |v| v.y.atan2(v.x))
}

/// The face `slab` shows; `None` when its pattern is one of the library's. A slab without a style is concrete, a top layer whose
/// name says nothing is too.
pub(super) fn slab_face(slab: &SlabParams) -> Option<SlabFace> {
    let bare = slab.pattern.trim().eq_ignore_ascii_case(SLAB_TOP).then_some(Face::Concrete);
    let face = Face::of(slab).or(bare)?;
    let HvacUnits { mm_per_unit } = slab.units;
    let repeats = shoelace(&slab.outline).abs() * mm_per_unit * mm_per_unit / (face.repeat_mm() * face.repeat_mm());
    let larger = (repeats / MAX_REPEATS).sqrt().max(1.0);
    Some(SlabFace { lines: face.lines(), scale: larger / mm_per_unit, angle: longest_side(&slab.outline) })
}
