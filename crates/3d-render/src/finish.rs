//! Finishes: what the surfaces of a building are made of, for the realistic style. Every texture is
//! painted here, by code, on a tile that repeats without a seam ([`Tile`]); nothing is loaded. A
//! tile is made the first time something shows it. An object keeps the finish chosen for it in its
//! extended data ([`FINISH_APP`]), else its kind's own.

use std::sync::OnceLock;

use cadcraft_doc::RawTag;

/// The application the finishes of an object are kept under: `place=finish` texts.
pub const FINISH_APP: &str = "CADCRAFT_FINISH";

/// What a finish is laid on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    ExteriorWall,
    InteriorWall,
    Roof,
    FlatRoof,
    Floor,
    ExteriorFloor,
    /// A free solid (box, extrusion, sphere…): without a finish it keeps its colour.
    Solid,
}

impl Place {
    pub const ALL: [Place; 7] = [Place::ExteriorWall, Place::InteriorWall, Place::Roof, Place::FlatRoof, Place::Floor, Place::ExteriorFloor, Place::Solid];

    /// The name commands take.
    pub fn name(self) -> &'static str {
        match self {
            Place::ExteriorWall => "exteriorWall",
            Place::InteriorWall => "interiorWall",
            Place::Roof => "roof",
            Place::FlatRoof => "flatRoof",
            Place::Floor => "floor",
            Place::ExteriorFloor => "exteriorFloor",
            Place::Solid => "solid",
        }
    }

    /// The English name of the surfaces (a translation key).
    pub fn label(self) -> &'static str {
        match self {
            Place::ExteriorWall => "Exterior walls",
            Place::InteriorWall => "Interior walls",
            Place::Roof => "Pitched roofs",
            Place::FlatRoof => "Flat roofs",
            Place::Floor => "Interior floors",
            Place::ExteriorFloor => "Exterior floors",
            Place::Solid => "3D solids",
        }
    }

    pub fn parse(text: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(text.trim()))
    }

    /// The finish of a surface nothing was chosen for.
    pub fn default_finish(self) -> u8 {
        of(match self {
            Place::ExteriorWall => "render",
            Place::InteriorWall => "paintWhite",
            Place::Roof => "clayTiles",
            Place::FlatRoof => "bitumen",
            Place::Floor => "oak",
            Place::ExteriorFloor => "paving",
            Place::Solid => "",
        })
    }
}

/// A colour (0 to 1) and a height (a fraction of 1, for the relief) at a point of the tile.
type Dab = ([f32; 3], f32);

/// A finish: its name, what it is laid on (none: the program's own use), the size its tile covers,
/// mm, how deep its relief looks, and its paint.
pub struct Finish {
    pub name: &'static str,
    /// The English name (a translation key).
    pub label: &'static str,
    pub places: &'static [Place],
    size_mm: (f32, f32),
    relief: f32,
    paint: fn(f32, f32) -> Dab,
}

use Place::{ExteriorFloor, ExteriorWall, FlatRoof, Floor, InteriorWall, Roof, Solid};

/// Number `k` of the table is finish `k + 1`; 0 is none.
pub static FINISHES: &[Finish] = &[
    // ---------- outside walls ----------
    f("render", "White render", &[ExteriorWall], (1200.0, 1200.0), 0.5, |u, v| grained([0.91, 0.89, 0.84], u, v, 0.05)),
    f("renderSand", "Sand render", &[ExteriorWall], (1200.0, 1200.0), 0.5, |u, v| grained([0.84, 0.74, 0.58], u, v, 0.07)),
    f("brick", "Red brick", &[ExteriorWall, InteriorWall], (1840.0, 1800.0), 1.2, |u, v| {
        bricks(u, v, 8.0, 24.0, [0.62, 0.29, 0.21], 0.30, [0.72, 0.69, 0.64])
    }),
    f("brickWhite", "White brick", &[ExteriorWall, InteriorWall], (1840.0, 1800.0), 1.2, |u, v| {
        bricks(u, v, 8.0, 24.0, [0.86, 0.84, 0.80], 0.10, [0.70, 0.68, 0.65])
    }),
    f("stone", "Stone", &[ExteriorWall, InteriorWall], (2400.0, 1800.0), 1.6, stones),
    f("blockwork", "Concrete blocks", &[ExteriorWall], (2000.0, 1600.0), 0.9, |u, v| {
        bricks(u, v, 4.0, 8.0, [0.62, 0.62, 0.60], 0.10, [0.50, 0.50, 0.49])
    }),
    f("woodCladding", "Wood cladding", &[ExteriorWall], (2400.0, 1200.0), 1.0, |u, v| boards(v, u, 9.0, 1.0, [0.62, 0.42, 0.25], 0.22)),
    f("metalCladding", "Metal cladding", &[ExteriorWall], (1000.0, 1000.0), 1.4, |u, v| ribs(u, v, 5.0, [0.47, 0.50, 0.54])),
    f("concrete", "Concrete", &[ExteriorWall, InteriorWall, ExteriorFloor], (2500.0, 2500.0), 0.15, |u, v| grained([0.68, 0.68, 0.66], u, v, 0.06)),
    // ---------- inside walls ----------
    f("paintWhite", "White paint", &[InteriorWall], (800.0, 800.0), 0.12, |u, v| grained([0.94, 0.94, 0.92], u, v, 0.012)),
    f("paintBeige", "Beige paint", &[InteriorWall], (800.0, 800.0), 0.12, |u, v| grained([0.90, 0.84, 0.73], u, v, 0.012)),
    f("paintBlue", "Blue-grey paint", &[InteriorWall], (800.0, 800.0), 0.12, |u, v| grained([0.66, 0.73, 0.78], u, v, 0.012)),
    f("wallTiles", "Wall tiles", &[InteriorWall], (1200.0, 1200.0), 0.8, |u, v| {
        tiles(u, v, (4.0, 8.0), [0.93, 0.95, 0.95], 0.02, [0.74, 0.76, 0.76], 0.012)
    }),
    f("panelling", "Wood panelling", &[InteriorWall], (1200.0, 2400.0), 0.9, |u, v| boards(u, v, 12.0, 1.0, [0.76, 0.58, 0.38], 0.16)),
    // ---------- roofs ----------
    f("clayTiles", "Clay tiles", &[Roof], (1800.0, 2100.0), 2.2, |u, v| roman(u, v, [0.68, 0.37, 0.26], 0.16)),
    f("clayTilesBrown", "Brown tiles", &[Roof], (1800.0, 2100.0), 2.2, |u, v| roman(u, v, [0.42, 0.27, 0.21], 0.20)),
    f("flatTiles", "Flat tiles", &[Roof], (1360.0, 1600.0), 1.5, |u, v| scales(u, v, 8.0, 16.0, [0.60, 0.31, 0.22], 0.30)),
    f("slate", "Slate", &[Roof, ExteriorWall], (1760.0, 1760.0), 1.3, |u, v| scales(u, v, 8.0, 16.0, [0.27, 0.30, 0.34], 0.24)),
    f("zinc", "Standing-seam zinc", &[Roof, ExteriorWall], (1720.0, 1720.0), 1.3, |u, v| seams(u, v, 4.0, [0.55, 0.58, 0.61])),
    f("steelDeck", "Ribbed steel sheets", &[Roof], (1000.0, 1000.0), 1.6, |u, v| ribs(u, v, 4.0, [0.33, 0.37, 0.41])),
    f("solarPanels", "Solar panels", &[Roof, FlatRoof], (2080.0, 1720.0), 0.6, panels),
    // ---------- flat roofs ----------
    f("epdm", "EPDM membrane", &[FlatRoof], (6000.0, 6000.0), 0.4, |u, v| membrane(u, v, 4.0, [0.16, 0.17, 0.18], 0.03)),
    f("bitumen", "Bitumen felt", &[FlatRoof], (4000.0, 4000.0), 0.8, |u, v| membrane(u, v, 4.0, [0.29, 0.30, 0.31], 0.16)),
    f("pvcMembrane", "White PVC membrane", &[FlatRoof], (6400.0, 6400.0), 0.4, |u, v| membrane(u, v, 4.0, [0.86, 0.87, 0.87], 0.02)),
    f("gravel", "Gravel", &[FlatRoof, ExteriorFloor], (900.0, 900.0), 1.8, |u, v| pebbles(u, v, 30.0, [0.66, 0.63, 0.58])),
    f("greenRoof", "Planted roof", &[FlatRoof], (1600.0, 1600.0), 1.6, |u, v| grass(u, v, [0.40, 0.47, 0.24], [0.55, 0.36, 0.28])),
    // ---------- inside floors ----------
    f("oak", "Oak parquet", &[Floor], (2400.0, 1440.0), 0.5, |u, v| boards(v, u, 12.0, 2.0, [0.72, 0.54, 0.35], 0.20)),
    f("walnut", "Walnut parquet", &[Floor], (2400.0, 1440.0), 0.5, |u, v| boards(v, u, 12.0, 2.0, [0.42, 0.28, 0.19], 0.24)),
    f("tilesLight", "Light floor tiles", &[Floor], (1800.0, 1800.0), 0.6, |u, v| {
        tiles(u, v, (3.0, 3.0), [0.84, 0.81, 0.76], 0.05, [0.62, 0.60, 0.57], 0.006)
    }),
    f("tilesGrey", "Grey floor tiles", &[Floor], (1800.0, 1800.0), 0.6, |u, v| {
        tiles(u, v, (3.0, 3.0), [0.50, 0.51, 0.52], 0.06, [0.36, 0.36, 0.37], 0.006)
    }),
    f("polishedConcrete", "Polished concrete", &[Floor], (3000.0, 3000.0), 0.1, |u, v| grained([0.60, 0.60, 0.59], u, v, 0.07)),
    f("vinyl", "Vinyl floor", &[Floor], (1000.0, 1000.0), 0.1, |u, v| speckled(u, v, [0.62, 0.67, 0.70], 0.10)),
    f("carpet", "Carpet", &[Floor], (500.0, 500.0), 0.9, |u, v| speckled(u, v, [0.36, 0.40, 0.47], 0.22)),
    // ---------- outside floors ----------
    f("paving", "Paving slabs", &[ExteriorFloor, FlatRoof], (2000.0, 2000.0), 1.0, |u, v| {
        tiles(u, v, (4.0, 4.0), [0.70, 0.67, 0.61], 0.10, [0.45, 0.43, 0.39], 0.008)
    }),
    f("cobbles", "Paving blocks", &[ExteriorFloor], (1200.0, 1200.0), 1.8, |u, v| {
        bricks(u, v, 6.0, 12.0, [0.52, 0.49, 0.46], 0.26, [0.33, 0.31, 0.29])
    }),
    f("exposedAggregate", "Exposed aggregate", &[ExteriorFloor], (600.0, 600.0), 1.2, |u, v| pebbles(u, v, 34.0, [0.70, 0.62, 0.50])),
    f("decking", "Wood decking", &[ExteriorFloor], (2400.0, 1450.0), 1.4, |u, v| boards(v, u, 10.0, 1.0, [0.55, 0.40, 0.27], 0.20)),
    f("asphalt", "Asphalt", &[ExteriorFloor], (700.0, 700.0), 1.0, |u, v| speckled(u, v, [0.24, 0.24, 0.25], 0.22)),
    f("grass", "Grass", &[ExteriorFloor], (1800.0, 1800.0), 1.8, |u, v| grass(u, v, [0.30, 0.44, 0.17], [0.42, 0.50, 0.22])),
    f("panelSmooth", "Panel, smooth", &[ExteriorWall, InteriorWall], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 0, 0)),
    f("panelLined", "Panel, grooved", &[ExteriorWall, InteriorWall], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 1, 0)),
    f("panelRibbed", "Panel, micro-ribbed", &[ExteriorWall, InteriorWall], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 2, 0)),
    // ---------- the program's own: not offered ----------
    f("panelSmoothGalva", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 0, 1)),
    f("panelSmoothInox", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 0, 2)),
    f("panelLinedGalva", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 1, 1)),
    f("panelLinedInox", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 1, 2)),
    f("panelRibbedGalva", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 2, 1)),
    f("panelRibbedInox", "", &[], (1200.0, 1200.0), 1.4, |u, v| panel(u, v, 2, 2)),
    // The walked face of a cold room floor panel: dark phenolic film pressed with a rough square pattern.
    f("phenolic", "", &[], (300.0, 300.0), 0.8, |u, v| {
        let k = inset((u * 30.0).fract(), 0.2).min(inset((v * 30.0).fract(), 0.2));
        (tint([0.20, 0.12, 0.09], 0.85 + 0.2 * k), k * 0.6)
    }),
    f("ceiling", "", &[], (600.0, 600.0), 0.3, |u, v| tiles(u, v, (1.0, 1.0), [0.93, 0.93, 0.92], 0.01, [0.70, 0.70, 0.70], 0.012)),
    f("ceilingLong", "", &[], (1200.0, 600.0), 0.3, |u, v| tiles(u, v, (1.0, 1.0), [0.93, 0.93, 0.92], 0.01, [0.70, 0.70, 0.70], 0.012)),
    f("ceilingDeep", "", &[], (600.0, 1200.0), 0.3, |u, v| tiles(u, v, (1.0, 1.0), [0.93, 0.93, 0.92], 0.01, [0.70, 0.70, 0.70], 0.012)),
    f("frame", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.88, 0.89, 0.90], 0.5)),
    f("casing", "", &[], (800.0, 800.0), 0.05, |u, v| grained([0.92, 0.92, 0.90], u, v, 0.008)),
    f("dark", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.13, 0.14, 0.15], 0.5)),
    f("galvanised", "Galvanised steel", &[Solid], (900.0, 900.0), 0.1, spangle),
    f("copper", "Copper", &[Solid], (400.0, 400.0), 0.0, |u, v| grained([0.72, 0.43, 0.29], u, v, 0.03)),
    f("steel", "", &[], (400.0, 400.0), 0.0, |u, v| grained([0.50, 0.53, 0.56], u, v, 0.03)),
    f("coil", "", &[], (240.0, 240.0), 1.4, |u, v| ribs(u, v, 24.0, [0.45, 0.47, 0.48])),
    f("stamped", "", &[], (500.0, 500.0), 1.6, |u, v| ribs(u, v, 10.0, [0.95, 0.95, 0.94])),
    f("ceramic", "", &[], (800.0, 800.0), 0.0, |_, _| ([0.95, 0.95, 0.94], 0.5)),
    f("wood", "", &[], (1400.0, 2400.0), 0.1, |u, v| {
        let grain = noise(u, v, 24, 3, 71) * 0.6 + noise(u, v, 70, 5, 72) * 0.4;
        (tint([0.66, 0.47, 0.30], 0.86 + 0.28 * grain), 0.5)
    }),
    // The outer sills of windows.
    f("terracotta", "", &[], (900.0, 900.0), 0.1, |u, v| grained([0.71, 0.41, 0.29], u, v, 0.08)),
    f("clay", "", &[], (500.0, 500.0), 0.2, |u, v| grained([0.60, 0.29, 0.21], u, v, 0.12)),
    f("cutStone", "", &[], (900.0, 900.0), 0.1, |u, v| grained([0.80, 0.75, 0.65], u, v, 0.05)),
    f("chrome", "", &[], (400.0, 400.0), 0.0, |u, v| grained([0.78, 0.80, 0.83], u, v, 0.02)),
    f("foil", "", &[], (300.0, 300.0), 0.5, |u, v| speckled(u, v, [0.76, 0.78, 0.80], 0.06)),
    f("pvc", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.58, 0.60, 0.62], 0.5)),
    f("primer", "", &[], (800.0, 800.0), 0.05, |u, v| grained([0.50, 0.25, 0.20], u, v, 0.03)),
    f("sheet", "", &[], (900.0, 900.0), 0.05, |u, v| grained([0.42, 0.43, 0.43], u, v, 0.02)),
    f("fabric", "", &[], (300.0, 300.0), 0.6, |u, v| speckled(u, v, [0.45, 0.50, 0.57], 0.10)),
    f("lamp", "", &[], (500.0, 500.0), 0.0, |_, _| ([1.0, 0.97, 0.86], 0.5)),
    f("red", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.78, 0.14, 0.12], 0.5)),
    f("yellow", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.95, 0.78, 0.10], 0.5)),
    f("green", "", &[], (500.0, 500.0), 0.0, |_, _| ([0.10, 0.52, 0.27], 0.5)),
    // One cell of a photovoltaic module: laid from the module's own corner.
    f("cellsBlack", "", &[], (CELL_MM, CELL_MM), 0.0, |u, v| cell(u, v, [0.075, 0.085, 0.11], [0.50, 0.52, 0.55])),
    f("cellsBlackClear", "", &[], (CELL_MM, CELL_MM), 0.0, |u, v| cell(u, v, [0.075, 0.085, 0.11], [0.13, 0.14, 0.16])),
    f("cellsBlue", "", &[], (CELL_MM, CELL_MM), 0.0, |u, v| cell(u, v, [0.07, 0.13, 0.29], [0.66, 0.69, 0.73])),
    f("cellsBlueClear", "", &[], (CELL_MM, CELL_MM), 0.0, |u, v| cell(u, v, [0.07, 0.13, 0.29], [0.16, 0.20, 0.30])),
    f("panelGrey", "", &[], (1000.0, 1000.0), 0.05, |u, v| grained([0.72, 0.74, 0.76], u, v, 0.01)),
    // ---------- the faces of special plasterboard left unpainted (no place: nobody picks them) ----------
    f("boardGreen", "Moisture-resistant plasterboard", &[], (800.0, 800.0), 0.12, |u, v| grained([0.66, 0.80, 0.66], u, v, 0.012)),
    f("boardPink", "Fire-resistant plasterboard", &[], (800.0, 800.0), 0.12, |u, v| grained([0.91, 0.70, 0.72], u, v, 0.012)),
    f("boardBlue", "Acoustic plasterboard", &[], (800.0, 800.0), 0.12, |u, v| grained([0.62, 0.74, 0.88], u, v, 0.012)),
    f("boardYellow", "High-hardness plasterboard", &[], (800.0, 800.0), 0.12, |u, v| grained([0.92, 0.85, 0.56], u, v, 0.012)),
    // Timber that lies: "wood" turned, its grain along the piece.
    f("woodLong", "", &[], (2400.0, 1400.0), 0.1, |u, v| {
        let grain = noise(v, u, 24, 3, 71) * 0.6 + noise(v, u, 70, 5, 72) * 0.4;
        (tint([0.66, 0.47, 0.30], 0.86 + 0.28 * grain), 0.5)
    }),
    // Fired clay, tile by tile.
    f("tileA", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.68, 0.37, 0.26], u, v, 0.07)),
    f("tileB", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.62, 0.32, 0.22], u, v, 0.07)),
    f("tileC", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.74, 0.43, 0.29], u, v, 0.07)),
    f("tileD", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.42, 0.27, 0.21], u, v, 0.07)),
    f("tileE", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.37, 0.23, 0.18], u, v, 0.07)),
    f("tileF", "", &[], (500.0, 500.0), 0.1, |u, v| grained([0.47, 0.31, 0.24], u, v, 0.07)),
    // Steel coverings: their shape is built (tiles.rs), the pattern is what a flat roof and the swatch show.
    f("corrugatedSheet", "Corrugated steel sheets", &[Roof], (760.0, 760.0), 1.2, |u, v| ribs(u, v, 10.0, [0.33, 0.37, 0.41])),
    f("sandwichPanel", "Insulated panels, 40 mm", &[Roof], (1000.0, 1000.0), 1.0, |u, v| ribs(u, v, 3.0, [0.33, 0.37, 0.41])),
    f("sandwichPanelThick", "Insulated panels, 80 mm", &[Roof], (1000.0, 1000.0), 1.0, |u, v| ribs(u, v, 3.0, [0.33, 0.37, 0.41])),
    // RAL 7016, and the foam in a panel.
    f("lacquer", "", &[], (500.0, 500.0), 0.0, |u, v| grained([0.22, 0.24, 0.26], u, v, 0.01)),
    f("foam", "", &[], (300.0, 300.0), 0.2, |u, v| speckled(u, v, [0.92, 0.82, 0.48], 0.06)),
];

const fn f(
    name: &'static str,
    label: &'static str,
    places: &'static [Place],
    size_mm: (f32, f32),
    relief: f32,
    paint: fn(f32, f32) -> Dab,
) -> Finish {
    Finish { name, label, places, size_mm, relief, paint }
}

impl Finish {
    /// Whether it may be chosen for `place`: a floor, indoors or out, and a flat roof take any of those offered.
    pub fn offered(&self, place: Place) -> bool {
        self.places.contains(&place) || (matches!(place, Floor | ExteriorFloor | FlatRoof | Solid) && !self.places.is_empty())
    }
}

/// See-through: tinted, not painted.
pub(crate) const GLASS_FINISH: u8 = 255;
/// A mark of the plan laid on an object (a solar string): shown by every style but the realistic one.
pub(crate) const PLAN_MARK: u8 = 254;

/// The number of the finish named `name`, 0 for none.
pub fn of(name: &str) -> u8 {
    FINISHES.iter().position(|f| f.name.eq_ignore_ascii_case(name)).and_then(|k| u8::try_from(k + 1).ok()).unwrap_or(0)
}

/// Finish number `k`.
pub fn finish(k: u8) -> Option<&'static Finish> {
    FINISHES.get(usize::from(k).checked_sub(1)?)
}

/// The face a layer of special plasterboard shows.
pub(crate) fn board(b: cadcraft_doc::Board) -> u8 {
    of(match b {
        cadcraft_doc::Board::MoistureResistant => "boardGreen",
        cadcraft_doc::Board::FireResistant => "boardPink",
        cadcraft_doc::Board::Acoustic => "boardBlue",
        cadcraft_doc::Board::HighHardness => "boardYellow",
    })
}

/// What a face of a cold room panel shows: its sheet ([`cadcraft_doc::PANEL_FACES`]) in the profile chosen for the object,
/// grooved when none is. `None` when a finish that is not a panel was chosen: that one is shown.
pub(crate) fn panel_face(sheet: usize, chosen: Option<u8>) -> Option<u8> {
    let profiles = ["panelSmooth", "panelLined", "panelRibbed"];
    let profile = match chosen {
        None => "panelLined",
        Some(k) => profiles.into_iter().find(|p| of(p) == k)?,
    };
    Some(match sheet {
        0 => of(profile),
        1 => of(&format!("{profile}Galva")),
        2 => of(&format!("{profile}Inox")),
        _ => of("phenolic"),
    })
}

/// A sandwich panel 1.2 m wide, its joint in the middle of the tile (at its edge it would read as a seam): `profile` smooth (0), grooved every 150 mm (1) or ribbed
/// every 75 mm (2), of a white painted (0), galvanised (1) or stainless (2) sheet.
fn panel(u: f32, v: f32, profile: u8, sheet: u8) -> Dab {
    let (shade, high) = match profile {
        1 => {
            let groove = ((0.14 - ((u * 8.0).fract() - 0.5).abs()) / 0.04).clamp(0.0, 1.0);
            (1.0 - 0.22 * groove, 0.6 - 0.45 * groove)
        }
        2 => {
            let rib = ((u * 16.0).fract() - 0.5).abs() * 2.0;
            (0.82 + 0.22 * rib, 0.2 + 0.6 * rib)
        }
        _ => (1.0, 0.6),
    };
    let joint = inset((u + 0.5).fract(), 0.009);
    let c = match sheet {
        1 => spangle(u, v).0,
        // Brushed up the panel.
        2 => tint([0.74, 0.73, 0.70], 0.90 + 0.18 * noise(u, v, 300, 4, 113)),
        _ => tint([0.93, 0.94, 0.95], 0.99 + 0.02 * noise(u, v, 4, 4, 114)),
    };
    (tint(c, shade * (0.62 + 0.38 * joint)), high * joint)
}

/// The false ceiling whose tiles are nearest to `x` by `y`, mm.
pub(crate) fn ceiling(x: f64, y: f64) -> u8 {
    of(if x > 1.5 * y {
        "ceilingLong"
    } else if y > 1.5 * x {
        "ceilingDeep"
    } else {
        "ceiling"
    })
}

/// The finish chosen for `place` in an object's extended data.
pub fn chosen(xdata: &[RawTag], place: Place) -> Option<u8> {
    chosen_of(xdata, &[place])
}

/// The last finish chosen for one of `places` in an object's extended data: a slab may be a floor, a terrace or a flat roof.
pub fn chosen_of(xdata: &[RawTag], places: &[Place]) -> Option<u8> {
    let start = xdata.iter().position(|t| t.code == 1001 && t.value.trim().eq_ignore_ascii_case(FINISH_APP))?;
    let mine = xdata[start + 1..].iter().take_while(|t| t.code != 1001);
    let all = mine.filter_map(|t| t.value.split_once('=')).filter(|(p, _)| Place::parse(p).is_some_and(|p| places.contains(&p)));
    all.map(|(_, n)| of(n)).filter(|k| *k != 0).last()
}

/// The finish of a slab at `place` whose top shows `face` ([`cadcraft_doc::SlabParams::top_face`]): the drawing's `usual` one when it is
/// of that material.
pub(crate) fn of_face(face: &str, place: Place, usual: u8) -> Option<u8> {
    let names: &[&str] = match face {
        "TILES" => &["tilesLight", "tilesGrey", "paving", "cobbles"],
        "BOARDS" => &["oak", "walnut", "decking"],
        "CONCRETE" => &["concrete", "polishedConcrete"],
        "GRAVEL" => &["gravel", "exposedAggregate"],
        "STRIPS" => &["bitumen", "epdm", "pvcMembrane"],
        "CARPET" => &["carpet"],
        "SHEET" => &["vinyl"],
        _ => return None,
    };
    let all = || names.iter().map(|n| of(n));
    let made_for = |k: &u8| finish(*k).is_some_and(|f| f.places.contains(&place));
    all().find(|k| *k == usual).or_else(|| all().find(made_for)).or_else(|| all().next())
}

/// The finishes of a drawing where nothing else is chosen, in the order of [`Place::ALL`].
pub fn defaults(d: &cadcraft_doc::Drawing) -> [u8; 7] {
    Place::ALL
        .map(|p| d.finishes.iter().find(|(k, _)| Place::parse(k) == Some(p)).map(|(_, n)| of(n)).filter(|k| *k != 0).unwrap_or(p.default_finish()))
}

/// The key of the sun's month and solar hour among the drawing's finishes: "6@15.5".
const SUN: &str = "sun";

/// The month and the solar hour of the sun the drawing keeps; `None`: the usual afternoon.
pub fn sun(d: &cadcraft_doc::Drawing) -> Option<(u32, f64)> {
    let (_, v) = d.finishes.iter().find(|(k, _)| k == SUN)?;
    let (month, hour) = v.split_once('@')?;
    let (month, hour) = (month.parse().ok()?, hour.parse().ok()?);
    ((1..=12).contains(&month) && (0.0..=24.0).contains(&hour)).then_some((month, hour))
}

/// Keeps the sun's month and solar hour in the drawing.
pub fn set_sun(d: &mut cadcraft_doc::Drawing, sun: Option<(u32, f64)>) {
    d.finishes.retain(|(k, _)| k != SUN);
    d.finishes.extend(sun.map(|(month, hour)| (SUN.to_string(), format!("{month}@{hour}"))));
}

/// `xdata` with the finish of `place` set (`None`: taken away); everything else is kept.
pub fn with_finish(xdata: &[RawTag], place: Place, name: Option<&str>) -> Vec<RawTag> {
    let mut kept: Vec<(Place, u8)> = Place::ALL.into_iter().filter(|p| *p != place).filter_map(|p| Some((p, chosen(xdata, p)?))).collect();
    kept.extend(name.map(|n| (place, of(n))).filter(|(_, k)| *k != 0));
    let mut mine = false;
    let mut out: Vec<RawTag> = Vec::with_capacity(xdata.len() + 2);
    for t in xdata {
        if t.code == 1001 {
            mine = t.value.trim().eq_ignore_ascii_case(FINISH_APP);
        }
        if !mine {
            out.push(t.clone());
        }
    }
    if !kept.is_empty() {
        out.push(RawTag { code: 1001, value: FINISH_APP.into() });
        out.extend(kept.into_iter().filter_map(|(p, k)| Some(RawTag { code: 1000, value: format!("{}={}", p.name(), finish(k)?.name) })));
    }
    out
}

// ---------- tiles ----------

/// Pixels along a side of a tile, a power of two.
pub(crate) const SIDE: usize = 512;

/// A painted tile and its smaller copies (each half the one before), so a surface seen from afar
/// neither shimmers nor costs more.
pub(crate) struct Tile {
    pub(crate) levels: Vec<Vec<[u8; 3]>>,
    /// Tiles per mm.
    pub(crate) per_mm: (f32, f32),
}

/// The tile of finish `k`, painted the first time it is asked for.
pub(crate) fn tile(k: u8) -> Option<&'static Tile> {
    static TILES: [OnceLock<Tile>; FINISHES.len() + 1] = [const { OnceLock::new() }; FINISHES.len() + 1];
    let f = finish(k)?;
    Some(TILES.get(usize::from(k))?.get_or_init(|| Tile::paint(f)))
}

impl Tile {
    fn paint(f: &Finish) -> Tile {
        let dabs: Vec<Dab> =
            (0..SIDE * SIDE).map(|i| (f.paint)(((i % SIDE) as f32 + 0.5) / SIDE as f32, ((i / SIDE) as f32 + 0.5) / SIDE as f32)).collect();
        let high = |x: usize, y: usize| dabs[(y % SIDE) * SIDE + x % SIDE].1;
        let first: Vec<[f32; 3]> = (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                // Lit from the upper left: a side that rises towards it is lighter.
                let slope = (high(x + 1, y) - high(x + SIDE - 1, y)) - (high(x, y + 1) - high(x, y + SIDE - 1));
                let k = (1.0 + slope * f.relief).clamp(0.45, 1.35);
                dabs[i].0.map(|c| (c * k).clamp(0.0, 1.0))
            })
            .collect();
        let bytes = |t: &[[f32; 3]]| t.iter().map(|c| c.map(|v| (v * 255.0).round() as u8)).collect::<Vec<_>>();
        let mut levels = vec![bytes(&first)];
        let (mut at, mut side) = (first, SIDE);
        while side > 1 {
            let half = side / 2;
            at = (0..half * half)
                .map(|i| {
                    let (x, y) = (i % half * 2, i / half * 2);
                    let four = [at[y * side + x], at[y * side + x + 1], at[(y + 1) * side + x], at[(y + 1) * side + x + 1]];
                    std::array::from_fn(|c| four.iter().map(|p| p[c]).sum::<f32>() / 4.0)
                })
                .collect();
            side = half;
            levels.push(bytes(&at));
        }
        Tile { levels, per_mm: (1.0 / f.size_mm.0, 1.0 / f.size_mm.1) }
    }

    /// The copy to use where a screen pixel covers `mm` of the surface.
    pub(crate) fn level(&self, mm: f64) -> usize {
        let texels = mm * f64::from(self.per_mm.0.max(self.per_mm.1)) * SIDE as f64;
        // Half a step sharper than the pixel: crisp, and still quiet.
        (texels.max(1.0).log2() - 0.3).round().clamp(0.0, (self.levels.len() - 1) as f64) as usize
    }

    /// The colour at `u`, `v` mm along and up the surface.
    pub(crate) fn at(&self, u: f64, v: f64, level: usize) -> [u8; 3] {
        let side = SIDE >> level;
        let to = |x: f64, k: f32| {
            let t = x * f64::from(k);
            (((t - t.floor()) * side as f64) as usize).min(side - 1)
        };
        self.levels.get(level).and_then(|l| l.get(to(v, self.per_mm.1) * side + to(u, self.per_mm.0))).copied().unwrap_or([128; 3])
    }
}

impl Tile {
    /// [`Tile::at`], blended between the four texels around: no blocks when seen from near.
    pub(crate) fn smooth(&self, u: f64, v: f64, level: usize) -> [f32; 3] {
        let Some(l) = self.levels.get(level) else { return [0.5; 3] };
        let side = SIDE >> level;
        let mask = side - 1;
        let to = |x: f64, k: f32| {
            let t = x * f64::from(k);
            let t = ((t - t.floor()) * side as f64 + side as f64 - 0.5) as f32;
            (t as usize & mask, t - t.floor())
        };
        let ((i, s), (j, t)) = (to(u, self.per_mm.0), to(v, self.per_mm.1));
        let texel = |i: usize, j: usize| l.get((j & mask) * side + (i & mask)).copied().unwrap_or([128; 3]);
        let (a, b, c, d) = (texel(i, j), texel(i + 1, j), texel(i, j + 1), texel(i + 1, j + 1));
        std::array::from_fn(|k| {
            let low = f32::from(a[k]) * (1.0 - s) + f32::from(b[k]) * s;
            let high = f32::from(c[k]) * (1.0 - s) + f32::from(d[k]) * s;
            (low * (1.0 - t) + high * t) / 255.0
        })
    }
}

/// A small picture of finish `k` (`side` × `side` RGB), to choose it from.
pub fn swatch(k: u8, side: usize) -> Vec<[u8; 3]> {
    let Some((f, t)) = finish(k).zip(tile(k)) else { return Vec::new() };
    // About a metre of it, or the whole tile when that is less.
    let span = f64::from(f.size_mm.0.min(f.size_mm.1)).min(1000.0);
    let level = t.level(span / side.max(1) as f64);
    (0..side * side).map(|i| t.at((i % side) as f64 / side as f64 * span, (side - 1 - i / side) as f64 / side as f64 * span, level)).collect()
}

// ---------- paints: u to the right, v up, both 0 to 1 over the tile ----------

fn hash(x: i32, y: i32, seed: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393)).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_add(seed.wrapping_mul(1_274_126_177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth noise (0 to 1) of `n` × `m` bumps over the tile, the same at both ends.
fn noise(u: f32, v: f32, n: i32, m: i32, seed: i32) -> f32 {
    let (x, y) = (u * n as f32, v * m as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (ease(x - x.floor()), ease(y - y.floor()));
    let at = |i: i32, j: i32| hash(i.rem_euclid(n), j.rem_euclid(m), seed);
    let (a, b) = (at(i, j) * (1.0 - s) + at(i + 1, j) * s, at(i, j + 1) * (1.0 - s) + at(i + 1, j + 1) * s);
    a * (1.0 - t) + b * t
}

/// Noise with finer and finer detail, about 0.5.
fn cloud(u: f32, v: f32, n: i32, seed: i32) -> f32 {
    noise(u, v, n, n, seed) * 0.5
        + noise(u, v, n * 2, n * 2, seed + 1) * 0.27
        + noise(u, v, n * 5, n * 5, seed + 2) * 0.15
        + noise(u, v, n * 12, n * 12, seed + 3) * 0.08
}

fn tint(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|x| x * k)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

/// 0 at the sides of a cell and 1 inside it, over `w` of the cell.
fn inset(t: f32, w: f32) -> f32 {
    (t.min(1.0 - t) / w).clamp(0.0, 1.0)
}

fn grained(c: [f32; 3], u: f32, v: f32, by: f32) -> Dab {
    let fine = noise(u, v, 128, 128, 5);
    (tint(c, 1.0 + (cloud(u, v, 4, 11) - 0.5) * 2.0 * by + (fine - 0.5) * by), fine)
}

fn speckled(u: f32, v: f32, c: [f32; 3], by: f32) -> Dab {
    let a = noise(u, v, 200, 200, 3);
    (tint(c, 1.0 + (a - 0.5) * 2.0 * by + (noise(u, v, 6, 6, 4) - 0.5) * by * 0.5), a)
}

/// Courses of `cols` × `rows` bricks, one row in two moved by half a brick.
fn bricks(u: f32, v: f32, cols: f32, rows: f32, c: [f32; 3], vary: f32, joint: [f32; 3]) -> Dab {
    let r = (v * rows).floor();
    let x = u * cols + if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
    let (i, s, t) = (x.floor().rem_euclid(cols) as i32, x - x.floor(), v * rows - r);
    let k = inset(s, 0.035).min(inset(t, 0.035 * cols / rows * 3.0));
    let one = 1.0 + (hash(i, r as i32, 7) - 0.5) * 2.0 * vary;
    let rough = noise(u, v, 90, 90, 8);
    let face = tint(c, one * (0.93 + 0.14 * rough));
    (mix(joint, face, (k * 2.0 - 0.6).clamp(0.0, 1.0)), k * 0.8 + rough * 0.2)
}

/// Square-laid tiles with a joint `gap` of the tile's side wide.
fn tiles(u: f32, v: f32, (cols, rows): (f32, f32), c: [f32; 3], vary: f32, joint: [f32; 3], gap: f32) -> Dab {
    let (x, y) = (u * cols, v * rows);
    let (s, t) = (x - x.floor(), y - y.floor());
    let k = inset(s, gap * cols).min(inset(t, gap * rows));
    let one = 1.0 + (hash(x.floor() as i32, y.floor() as i32, 21) - 0.5) * 2.0 * vary + (cloud(u, v, 5, 22) - 0.5) * vary;
    (mix(joint, tint(c, one), (k * 1.6 - 0.5).clamp(0.0, 1.0)), k)
}

/// Rough stones: cells about scattered points, in irregular courses.
fn stones(u: f32, v: f32) -> Dab {
    let (n, m) = (7.0, 9.0);
    let (near, next, id) = cells(u, v, n, m, 31);
    let gap = ((next - near) / 0.14).clamp(0.0, 1.0);
    let tone = hash(id, 1, 32);
    let c = mix([0.72, 0.65, 0.53], [0.56, 0.53, 0.48], tone);
    let rough = cloud(u, v, 12, 33);
    (mix([0.60, 0.56, 0.49], tint(c, 0.82 + 0.36 * rough), (gap * 1.7 - 0.5).clamp(0.0, 1.0)), gap * 0.8 + rough * 0.4)
}

/// The distances to the two nearest of the points scattered one to a cell of an `n` × `m` grid, and the nearest one's number.
fn cells(u: f32, v: f32, n: f32, m: f32, seed: i32) -> (f32, f32, i32) {
    let (x, y) = (u * n, v * m);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut near, mut next, mut id) = (f32::MAX, f32::MAX, 0);
    for (di, dj) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
        let (a, b) = ((i + di).rem_euclid(n as i32), (j + dj).rem_euclid(m as i32));
        let p = ((i + di) as f32 + 0.15 + 0.7 * hash(a, b, seed), (j + dj) as f32 + 0.15 + 0.7 * hash(a, b, seed + 1));
        let d = (p.0 - x).hypot(p.1 - y);
        if d < near {
            (next, near, id) = (near, d, b * n as i32 + a);
        } else if d < next {
            next = d;
        }
    }
    (near, next, id)
}

fn pebbles(u: f32, v: f32, n: f32, c: [f32; 3]) -> Dab {
    let (near, next, id) = cells(u, v, n, n, 41);
    let k = ((next - near) / 0.45).clamp(0.0, 1.0);
    let tone = 0.70 + 0.55 * hash(id, 2, 42);
    (tint(mix(tint(c, 0.35), tint(c, tone), k * 1.5), 1.0), k)
}

/// Boards `rows` across `t`, running along `s`, `pieces` end to end; the grain runs along them.
fn boards(t: f32, s: f32, rows: f32, pieces: f32, c: [f32; 3], vary: f32) -> Dab {
    let y = t * rows;
    let r = y.floor() as i32;
    let x = s * pieces + hash(r, 0, 51) * if pieces > 1.0 { 1.0 } else { 0.0 };
    let i = x.floor().rem_euclid(pieces) as i32;
    let ends = if pieces > 1.0 { inset(x - x.floor(), 0.003 * pieces) } else { 1.0 };
    let k = inset(y - y.floor(), 0.03).min(ends);
    let one = 1.0 + (hash(r, i, 52) - 0.5) * 2.0 * vary;
    // Long thin streaks, different on every board.
    let along = (s + hash(r, i, 53)).fract();
    let grain = noise(along, t, 5, (rows * 14.0) as i32, 54) * 0.6 + noise(along, t, 14, (rows * 40.0) as i32, 55) * 0.4;
    (tint(c, one * (0.84 + 0.32 * grain) * (0.45 + 0.55 * k)), k)
}

/// Trapezoidal ribs up the sheet.
fn ribs(u: f32, v: f32, n: f32, c: [f32; 3]) -> Dab {
    let s = (u * n).fract();
    let high = ((0.32 - (s - 0.5).abs()) / 0.10).clamp(0.0, 1.0);
    (tint(c, 0.94 + 0.08 * high + 0.03 * noise(u, v, 3, 3, 61)), high * 0.35)
}

/// Sheets joined by a thin standing seam.
fn seams(u: f32, v: f32, n: f32, c: [f32; 3]) -> Dab {
    let s = (u * n).fract();
    let seam = ((0.022 - (s - 0.5).abs()) / 0.010).clamp(0.0, 1.0);
    let one = 0.97 + 0.06 * hash((u * n + 0.5).floor().rem_euclid(n) as i32, 0, 62);
    (tint(c, one + 0.05 * (cloud(u, v, 3, 63) - 0.5)), seam * 0.5)
}

/// Strips welded side by side, with a lap.
fn membrane(u: f32, v: f32, n: f32, c: [f32; 3], by: f32) -> Dab {
    let s = (u * n).fract();
    let lap = (s / 0.012).clamp(0.0, 1.0);
    let grain = noise(u, v, 250, 250, 71);
    (tint(c, (0.80 + 0.20 * lap) * (1.0 + (grain - 0.5) * 2.0 * by + (cloud(u, v, 3, 72) - 0.5) * 0.10)), lap * 0.3 + grain * by)
}

/// Curved roof tiles: channels up the slope, courses that overlap downwards.
fn roman(u: f32, v: f32, c: [f32; 3], vary: f32) -> Dab {
    let (cols, rows) = (8.0, 6.0);
    let (x, y) = (u * cols, v * rows);
    let (s, t) = (x - x.floor(), y - y.floor());
    let round = (std::f32::consts::PI * s).sin();
    // Each course is thick at its lower end, which shades the one below.
    let shade = (0.45 + 0.55 * ((1.0 - t) / 0.10).clamp(0.0, 1.0)) * (0.62 + 0.38 * round);
    let one = 1.0 + (hash(x.floor() as i32, y.floor() as i32, 81) - 0.5) * 2.0 * vary;
    (tint(c, shade * one * (0.92 + 0.16 * noise(u, v, 60, 60, 82))), round * 0.18 + (1.0 - t) * 0.10)
}

/// Flat tiles or slates, each course over the one below, half a tile aside.
fn scales(u: f32, v: f32, cols: f32, rows: f32, c: [f32; 3], vary: f32) -> Dab {
    let r = (v * rows).floor();
    let x = u * cols + if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
    let (i, s, t) = (x.floor().rem_euclid(cols) as i32, x - x.floor(), v * rows - r);
    let k = inset(s, 0.03) * ((1.0 - t) / 0.12).clamp(0.0, 1.0);
    let one = 1.0 + (hash(i, r as i32, 91) - 0.5) * 2.0 * vary;
    (tint(c, one * (0.40 + 0.60 * k) * (0.92 + 0.16 * cloud(u, v, 14, 92))), k * 0.5 + (1.0 - t) * 0.2)
}

fn panels(u: f32, v: f32) -> Dab {
    // Two modules side by side, 6 × 10 cells each.
    let (s, t) = ((u * 2.0).fract(), v);
    let rim = inset(s, 0.03).min(inset(t, 0.018));
    let line = inset((s * 6.0).fract(), 0.05).min(inset((t * 10.0).fract(), 0.05));
    let cell = mix([0.20, 0.25, 0.35], [0.05, 0.09, 0.19], line);
    (mix([0.75, 0.77, 0.79], cell, (rim * 3.0 - 1.0).clamp(0.0, 1.0)), 1.0 - rim)
}

/// The side of a photovoltaic cell with the line round it, mm.
const CELL_MM: f32 = 184.0;

/// A cell cut in two halves, with what shows round it.
fn cell(u: f32, v: f32, c: [f32; 3], round: [f32; 3]) -> Dab {
    let gap = inset(u, 0.02).min(inset(v, 0.02)).min(((v - 0.5).abs() / 0.008).clamp(0.0, 1.0));
    (mix(round, tint(c, 0.95 + 0.1 * v), gap), 0.5)
}

/// Whether a finish starts from the first corner of each face, and not from the drawing's origin.
pub(crate) fn starts_on_its_face(k: u8) -> bool {
    finish(k).is_some_and(|f| f.name.starts_with("cells"))
}

fn grass(u: f32, v: f32, c: [f32; 3], other: [f32; 3]) -> Dab {
    let blades = noise(u, v, 170, 60, 101) * 0.6 + noise(u, v, 90, 200, 102) * 0.4;
    let patch = cloud(u, v, 5, 103);
    (tint(mix(c, other, (patch - 0.45) * 2.5), 0.60 + 0.75 * blades), blades)
}

/// The crystals of galvanised steel.
fn spangle(u: f32, v: f32) -> Dab {
    let (_, _, id) = cells(u, v, 26.0, 26.0, 111);
    (tint([0.70, 0.73, 0.75], 0.95 + 0.10 * hash(id, 3, 112)), 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every finish has a name of its own, a tile that repeats without a seam, and is not one flat colour when it is offered.
    #[test]
    fn every_finish_paints_a_tile_that_repeats() {
        assert!(FINISHES.len() < usize::from(GLASS_FINISH));
        for (k, f) in FINISHES.iter().enumerate() {
            let k = u8::try_from(k + 1).unwrap();
            assert_eq!(of(f.name), k, "{}: another has its name", f.name);
            let t = tile(k).unwrap();
            let l = &t.levels[0];
            // Across the seam, columns and rows differ about as much as anywhere else.
            let apart = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| f64::from(a[c].abs_diff(b[c]))).sum::<f64>();
            let across = |x: usize| (0..SIDE).map(|y| apart(l[y * SIDE + x], l[y * SIDE + (x + 1) % SIDE])).sum::<f64>() / SIDE as f64;
            let most = (0..SIDE - 1).map(across).fold(0.0, f64::max);
            assert!(across(SIDE - 1) <= most + 6.0, "{}: a seam, {} against {most}", f.name, across(SIDE - 1));
            assert!(f.places.is_empty() || l.iter().any(|c| *c != l[0]), "{}", f.name);
        }
        // A free solid keeps its colour until a finish is chosen for it.
        assert_eq!(Place::Solid.default_finish(), 0);
        for p in Place::ALL.into_iter().filter(|p| *p != Place::Solid) {
            assert!(finish(p.default_finish()).is_some_and(|f| f.places.contains(&p)), "{p:?}");
            assert!(FINISHES.iter().filter(|f| f.places.contains(&p)).count() >= 4, "several to choose from: {p:?}");
        }
    }

    /// An object keeps one finish for each place beside its other data, and lets it go.
    #[test]
    fn an_object_keeps_its_finishes() {
        let other = vec![RawTag { code: 1001, value: "OTHER".into() }, RawTag { code: 1000, value: "roof=slate".into() }];
        let x = with_finish(&with_finish(&other, Place::ExteriorWall, Some("brick")), Place::InteriorWall, Some("wallTiles"));
        let x = with_finish(&x, Place::ExteriorWall, Some("stone"));
        assert_eq!(
            (chosen(&x, Place::ExteriorWall), chosen(&x, Place::InteriorWall), chosen(&x, Place::Roof)),
            (Some(of("stone")), Some(of("wallTiles")), None)
        );
        let x = with_finish(&with_finish(&x, Place::ExteriorWall, None), Place::InteriorWall, None);
        assert_eq!(x, other);
    }
}
