//! The wall styles CADCraft offers in every drawing: common European constructions, measured in
//! millimetres from the exterior face to the interior face. These are typical build-ups to
//! start from, not thermal or structural recommendations; a drawing copies the ones it uses and
//! can change its copies.
//!
//! Hatches use CADCraft's own library patterns ([`crate::library`]).

use cadcraft_color::{Color, Rgb};

use crate::wall::{ComponentFunction, Insulant, WallComponent, WallStyle};

use ComponentFunction::{AirGap, Finish, Insulation, Membrane, Structure};

/// `c`, said to be of insulant `kind` where its name would not tell.
fn of(kind: Insulant, c: WallComponent) -> WallComponent {
    WallComponent { insulant: Some(kind), ..c }
}

/// The colour of the timber studs in plan, and of the metal ones.
const WOOD: Color = Color::True(Rgb(176, 130, 80));
/// Height above which single M48 studs at 600 mm are doubled: the lowest figure found in makers' tables and the DTU 25.41 tables (2.45 to 2.60 m). To be checked against the sheet of the system used; editable per style.
const STEEL_DOUBLE_ABOVE: f64 = 2500.0;
/// A hollow brick or block as laid in a 200 mm wall: 500 mm along the wall, 200 mm per course. To be checked against the maker's catalogue; editable per style.
const HOLLOW_PIECE: (f64, f64) = (500.0, 200.0);
/// Furring channels: the section along the wall and the depth across it, mm. To be checked against the maker's sheet.
const FURRING_WIDTH: f64 = 47.0;
const FURRING_DEPTH: f64 = 18.0;
const STEEL: Color = Color::True(Rgb(170, 175, 185));

/// A component with the slightly different tint its function gets, so the layers of a wall tell apart at a glance.
pub(crate) fn c(name: &str, thickness: f64, function: ComponentFunction) -> WallComponent {
    let tint = match function {
        Structure => Rgb(150, 150, 160),
        Insulation => Rgb(205, 175, 80),
        Finish => Rgb(110, 155, 190),
        AirGap | Membrane => return WallComponent::new(name, thickness, function),
    };
    WallComponent { color: Color::True(tint), ..WallComponent::new(name, thickness, function) }
}

fn style(name: &str, description: &str, components: Vec<WallComponent>) -> WallStyle {
    WallStyle { name: name.into(), description: description.into(), components, default_height: 2500.0, glazed_above_mm: None }
}

/// `style`, glass from `mm` above its foot.
fn glazed_from(mm: f64, style: WallStyle) -> WallStyle {
    WallStyle { glazed_above_mm: Some(mm), ..style }
}

/// The height of the sill of a glazed partition, mm.
const GLAZED_SILL_MM: f64 = 1000.0;

/// The vertical battens that carry a timber cladding and leave the air gap behind it: 40 mm wide, on the studs, 3 m long.
fn battens(depth: f64) -> WallComponent {
    c("Battens, ventilated air gap", depth, AirGap).framed(40.0, 575.0, Some(3000.0), WOOD)
}

/// Plasterboard (12.5 mm), wrapping into openings.
fn plasterboard() -> WallComponent {
    c("Plasterboard", 12.5, Finish).returning().pieces(1200.0, 2500.0, 10.0)
}

/// One plasterboard of 18 mm.
fn thick_board() -> WallComponent {
    WallComponent { thickness: 18.0, ..plasterboard() }
}

/// A row of metal studs `width` wide with mineral wool between them.
fn studs(width: f64) -> WallComponent {
    let name = format!("Studs {width:.0} + mineral wool");
    partition_core(c(&name, width, Insulation).hatched("ZIGZAG", 4.0).framed(width, 600.0, None, STEEL).doubled_above(STEEL_DOUBLE_ABOVE).railed(1, 1, 3000.0))
}

/// `core` between two plasterboards on each side.
fn doubled(core: Vec<WallComponent>) -> Vec<WallComponent> {
    [vec![plasterboard(), plasterboard()], core, vec![plasterboard(), plasterboard()]].concat()
}

fn partition_98() -> WallStyle {
    style("Partition 98/48", "Acoustic partition: two plasterboards each side of 48 mm metal studs with mineral wool", doubled(vec![studs(48.0)]))
}

/// Gives a style kept by an older drawing the wool it was supplied without, when it is still exactly as it was supplied: one the user changed
/// is theirs.
pub fn update_supplied_wall_style(kept: &mut WallStyle) {
    if kept.name != "Partition 98/48" {
        return;
    }
    let empty = partition_core(c("Studs 48", 48.0, AirGap).framed(48.0, 600.0, None, STEEL).doubled_above(STEEL_DOUBLE_ABOVE).railed(1, 1, 3000.0));
    let supplied = style("Partition 98/48", "Acoustic partition: two plasterboards each side of 48 mm metal studs", doubled(vec![empty]));
    if *kept == supplied {
        *kept = partition_98();
    }
}

/// The standard wall styles, in the order the style list shows them.
/// The core of a partition: weaker than any finish, so a partition stops on the face of the
/// wall it meets and only its plasterboard merges with that wall's.
fn partition_core(c: WallComponent) -> WallComponent {
    WallComponent { priority: 810, ..c }
}

pub fn standard_wall_styles() -> Vec<WallStyle> {
    let mut all = vec![
        style("Concrete 200", "Cast in-place concrete wall", vec![c("Concrete", 200.0, Structure).hatched("AR-CONC", 1.0)]),
        style(
            "Brick 200 + mineral wool 120 + plasterboard",
            "Hollow clay brick with an inside lining of mineral wool and plasterboard on metal studs",
            vec![
                render(),
                c("Clay brick", 200.0, Structure).hatched("ANSI31", 6.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
                c("Mineral wool", 120.0, Insulation).hatched("ZIGZAG", 8.0).pieces(1200.0, 600.0, 5.0),
                plasterboard(),
            ],
        ),
        // The plasterboard hangs on vertical furring channels (fixed to the wall through the wool, with their own top and bottom tracks), so the wool runs unbroken
        // behind them. Section and thickness of the channels: to be checked against the sheet of the system used; every figure can be changed in the style.
        style(
            "Brick 200 + mineral wool 120 + plasterboard on furring channels",
            "Rendered hollow clay brick, mineral wool and plasterboard hung on vertical metal furring channels with top and bottom tracks",
            vec![
                render(),
                c("Clay brick", 200.0, Structure).hatched("ANSI31", 6.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
                c("Mineral wool", 120.0, Insulation).hatched("ZIGZAG", 8.0).pieces(1200.0, 600.0, 5.0),
                c("Furring channels", FURRING_DEPTH, AirGap).framed(FURRING_WIDTH, 600.0, Some(3000.0), STEEL).railed(1, 1, 3000.0),
                plasterboard(),
            ],
        ),
        style(
            "Concrete block 200 + EPS 100 + plasterboard",
            "Rendered concrete block with a bonded lining of expanded polystyrene and plasterboard",
            vec![
                c("Render", 15.0, Finish).hatched("AR-SAND", 1.0),
                c("Concrete block", 200.0, Structure).hatched("ANSI37", 8.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
                c("EPS insulation", 100.0, Insulation).hatched("DOTS", 8.0).pieces(1200.0, 1000.0, 5.0),
                plasterboard(),
            ],
        ),
        style(
            "Timber frame 145",
            "Timber frame: cladding on battens, OSB, insulated studs, service void and plasterboard",
            vec![
                c("Timber cladding", 22.0, Finish).hatched("ANSI32", 1.0),
                battens(20.0),
                c("Breather membrane", 0.0, Membrane),
                c("OSB", 12.0, Structure).hatched("ANSI33", 0.5),
                c("Studs 145 + mineral wool", 145.0, Insulation).hatched("ZIGZAG", 8.0).framed(45.0, 575.0, Some(3000.0), WOOD).railed(2, 2, 6000.0),
                c("Vapour control layer", 0.0, Membrane),
                c("Service void", 45.0, AirGap),
                plasterboard(),
            ],
        ),
        style(
            "Partition 72/48",
            "Plasterboard partition on 48 mm metal studs with mineral wool",
            vec![plasterboard(), partition_core(c("Studs 48 + mineral wool", 48.0, Insulation).hatched("ZIGZAG", 4.0).framed(48.0, 600.0, None, STEEL).doubled_above(STEEL_DOUBLE_ABOVE).railed(1, 1, 3000.0)), plasterboard()],
        ),
        partition_98(),
        // The usual figures of such partitions: thickness over the width of the studs. 84: one board of 18 mm on each side; the others two of 12.5 mm.
        style(
            "Partition 84/48",
            "Partition: one 18 mm plasterboard each side of 48 mm metal studs with mineral wool",
            vec![thick_board(), studs(48.0), thick_board()],
        ),
        style("Partition 120/70", "Acoustic partition: two plasterboards each side of 70 mm metal studs with mineral wool", doubled(vec![studs(70.0)])),
        style("Partition 140/90", "Acoustic partition: two plasterboards each side of 90 mm metal studs with mineral wool", doubled(vec![studs(90.0)])),
        style(
            "Partition 160, two rows of studs",
            "Acoustic partition: two plasterboards each side of two separate rows of 48 mm metal studs with mineral wool",
            doubled(vec![studs(48.0), partition_core(c("Air gap", 14.0, AirGap)), studs(48.0)]),
        ),
        // Demountable glazed partitions, 72 mm: glass in an aluminium frame, full height or on a plasterboard sill. A style is the same over the whole height,
        // so one on a sill is drawn as its lower part is (plasterboard, studs and the line of the glazing above); its glass is not counted apart.
        glazed_from(
            0.0,
            style(
                "Glazed partition 72, full height, single glazing",
                "Demountable partition: one 10 mm glass in a 72 mm aluminium frame, floor to ceiling",
                vec![
                    partition_core(c("Aluminium frame", 31.0, AirGap)),
                    partition_core(c("Glass 10", 10.0, Structure)),
                    partition_core(c("Aluminium frame", 31.0, AirGap)),
                ],
            ),
        ),
        glazed_from(
            0.0,
            style(
                "Glazed partition 72, full height, double glazing",
                "Demountable partition: two 6 mm glasses 60 mm apart in a 72 mm aluminium frame, floor to ceiling",
                vec![
                    partition_core(c("Glass 6", 6.0, Structure)),
                    partition_core(c("Aluminium frame", 60.0, AirGap)),
                    partition_core(c("Glass 6", 6.0, Structure)),
                ],
            ),
        ),
        glazed_on_sill("single", "one 10 mm glass"),
        glazed_on_sill("double", "two 6 mm glasses"),
        // The breather membrane and the vapour control layer are not drawn (they have no thickness worth showing on a plan): the notice names them.
        // The studs (every 575 mm) and the wood fibre between them are one layer, as in "Timber frame 145"; every thickness can be changed in the style.
        style(
            "Timber frame 145 + wood fibre",
            "Timber frame: horizontal cladding, battens, OSB, 145 mm studs every 575 mm with wood fibre between them, a crossed 45 mm wood fibre layer in the metal studs of the plasterboard, and plasterboard",
            vec![
                c("Timber cladding", 22.0, Finish).hatched("ANSI32", 1.0),
                battens(27.0),
                c("OSB", 12.0, Structure).hatched("ANSI33", 0.5),
                of(Insulant::WoodFibre, c("Studs 145 + wood fibre", 145.0, Insulation)).hatched("ZIGZAG", 8.0).framed(45.0, 575.0, Some(3000.0), WOOD).railed(2, 2, 6000.0),
                of(Insulant::WoodFibre, c("Wood fibre 45 in the metal studs", 45.0, Insulation)).hatched("ZIGZAG", 4.0).framed(48.0, 600.0, None, STEEL).doubled_above(STEEL_DOUBLE_ABOVE).railed(1, 1, 3000.0),
                plasterboard(),
            ],
        ),
        style(
            "Raw earth 600",
            "Raw earth wall (rammed earth, cob or adobe), 600 mm by default: change its thickness, and add a render on either face if wanted",
            vec![c("Raw earth", 600.0, Structure).hatched("EARTH", 8.0)],
        ),
    ];
    all.extend(masonry_wall_styles());
    all.extend(cold_room_styles());
    all
}

/// The sandwich panels of cold rooms: one for each foam, painted on both sides to start with.
fn cold_room_styles() -> [WallStyle; 2] {
    let panel = |core| crate::ColdPanel { faces: [0, 0], core, thickness_mm: 100.0 }.layers();
    [
        style("Cold room panel, polyurethane", "Sandwich panel: a metal sheet on each side of polyurethane foam", panel(0)),
        style("Cold room panel, polystyrene", "Sandwich panel: a metal sheet on each side of polystyrene foam", panel(1)),
    ]
}

/// A demountable partition of 72 mm on a plasterboard sill, glazed above it with `glazing` (single or double): drawn as its lower part, with the line of the glazing in the middle.
fn glazed_on_sill(glazing: &str, glass: &str) -> WallStyle {
    let studs = || partition_core(c("Studs + mineral wool", 23.5, Insulation).hatched("ZIGZAG", 4.0));
    glazed_from(
        GLAZED_SILL_MM,
        style(
            &format!("Glazed partition 72 on a sill, {glazing} glazing"),
            &format!("Demountable partition: plasterboard sill on metal studs, {glass} in an aluminium frame above it"),
            vec![plasterboard(), studs(), c("Glazing above the sill", 0.0, Membrane), studs(), plasterboard()],
        ),
    )
}

/// The individual layers a wall is built from, each with the thickness it usually has (a layer takes the thickness measured when it is used): what the
/// Convert tool offers for each layer it finds in a thick wall.
pub fn standard_wall_layers() -> Vec<WallComponent> {
    vec![
        c("Exterior render", 20.0, Finish).hatched("AR-SAND", 1.0),
        c("Clay brick", 200.0, Structure).hatched("ANSI31", 6.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
        c("Concrete block", 200.0, Structure).hatched("ANSI37", 8.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
        c("Concrete", 200.0, Structure).hatched("AR-CONC", 1.0),
        c("Stone", 300.0, Structure).hatched("AR-SAND", 2.0),
        c("Raw earth", 300.0, Structure).hatched("EARTH", 8.0),
        c("Glass wool", 120.0, Insulation).hatched("ZIGZAG", 8.0),
        c("Mineral wool", 100.0, Insulation).hatched("ZIGZAG", 8.0).pieces(1200.0, 600.0, 5.0),
        of(Insulant::WoodFibre, c("Wood fibre", 100.0, Insulation)).hatched("ZIGZAG", 8.0),
        c("EPS insulation", 100.0, Insulation).hatched("DOTS", 8.0).pieces(1200.0, 1000.0, 5.0),
        c("Plasterboard BA13", 13.0, Finish).returning(),
        c("Plasterboard BA18", 18.0, Finish).returning(),
        c("Interior plaster", 15.0, Finish).hatched("AR-SAND", 1.0),
        c("Timber cladding", 22.0, Finish),
        WallComponent::new("Air gap", 20.0, AirGap),
    ]
}

/// A one-component wall of `thickness` mm.
fn solid(name: &str, description: &str, thickness: f64, pattern: &str, scale: f64) -> WallStyle {
    style(name, description, vec![c(name, thickness, Structure).hatched(pattern, scale)])
}

/// A render coat of 15 mm.
fn render() -> WallComponent {
    c("Render", 15.0, Finish).hatched("AR-SAND", 1.0)
}

/// Common masonry and partition build-ups, in the order the Architecture tab lists them.
fn masonry_wall_styles() -> Vec<WallStyle> {
    let lined = |name: &str, desc: &str, mut layers: Vec<WallComponent>, insulation: WallComponent| {
        layers.push(insulation);
        layers.push(plasterboard());
        style(name, desc, layers)
    };
    let wool = || c("Mineral wool", 100.0, Insulation).hatched("ZIGZAG", 8.0).pieces(1200.0, 600.0, 5.0);
    let eps = || c("EPS insulation", 80.0, Insulation).hatched("DOTS", 8.0).pieces(1200.0, 1000.0, 5.0);
    vec![
        lined(
            "Rendered masonry + lining",
            "Rendered concrete block with a mineral wool lining and plasterboard",
            vec![render(), c("Concrete block", 200.0, Structure).hatched("ANSI37", 8.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts()],
            wool(),
        ),
        lined(
            "Rendered concrete + lining",
            "Rendered cast concrete with an EPS lining and plasterboard",
            vec![render(), c("Concrete", 180.0, Structure).hatched("AR-CONC", 1.0)],
            eps(),
        ),
        lined(
            "Rendered brick + lining",
            "Rendered clay brick with a mineral wool lining and plasterboard",
            vec![render(), c("Clay brick", 200.0, Structure).hatched("ANSI31", 6.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts()],
            wool(),
        ),
        lined(
            "Facing brick + concrete + lining",
            "Facing brick on cast concrete with an EPS lining and plasterboard",
            vec![c("Facing brick", 100.0, Finish).hatched("BRICK", 12.0), c("Concrete", 160.0, Structure).hatched("AR-CONC", 1.0)],
            eps(),
        ),
        lined(
            "Facing brick + masonry + lining",
            "Facing brick, air gap, concrete block, mineral wool and plasterboard",
            vec![
                c("Facing brick", 100.0, Finish).hatched("BRICK", 12.0),
                c("Ventilated air gap", 20.0, AirGap),
                c("Concrete block", 200.0, Structure).hatched("ANSI37", 8.0).pieces(HOLLOW_PIECE.0, HOLLOW_PIECE.1, 5.0).corner_posts(),
            ],
            wool(),
        ),
        lined(
            "Rubble stone + air gap + lining",
            "Rough stone with an air gap, mineral wool and plasterboard",
            vec![c("Rubble stone", 400.0, Structure).hatched("EARTH", 8.0), c("Air gap", 30.0, AirGap)],
            wool(),
        ),
        lined(
            "Cut stone + air gap + lining",
            "Dressed stone with an air gap, mineral wool and plasterboard",
            vec![c("Cut stone", 300.0, Structure).hatched("NET", 8.0), c("Air gap", 30.0, AirGap)],
            wool(),
        ),
        solid("Facing brick 220", "Solid facing brick wall", 220.0, "BRICK", 12.0),
        solid("Shear wall 180", "Cast concrete shear wall", 180.0, "AR-CONC", 1.0),
        WallStyle {
            default_height: 300.0,
            ..solid("Foundation 550 x 300", "Concrete strip foundation, 550 mm wide and 300 mm high", 550.0, "AR-CONC", 1.0)
        },
        style(
            "Partition 100/70",
            "Plasterboard partition on 70 mm metal studs with mineral wool",
            vec![plasterboard(), partition_core(c("Studs 70 + mineral wool", 70.0, Insulation).hatched("ZIGZAG", 4.0)), plasterboard()],
        ),
        solid("Plaster block 50", "Plaster block partition, 50 mm", 50.0, "ANSI34", 8.0),
        solid("Plaster block 70", "Plaster block partition, 70 mm", 70.0, "ANSI34", 8.0),
        solid("Plaster block 100", "Plaster block partition, 100 mm", 100.0, "ANSI34", 8.0),
        solid("Concrete block 100", "Hollow concrete block partition, 100 mm", 100.0, "ANSI37", 8.0),
        solid("Concrete block 150", "Hollow concrete block wall, 150 mm", 150.0, "ANSI37", 8.0),
        solid("Concrete block 200 wall", "Hollow concrete block wall, 200 mm", 200.0, "ANSI37", 8.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_supplied_partition_on_metal_studs_is_empty_and_an_untouched_old_one_is_filled() {
        let boards = |s: &WallStyle| s.components.first().is_some_and(|c| c.name == "Plasterboard");
        for s in standard_wall_styles().iter().filter(|s| boards(s)) {
            assert!(s.components.iter().all(|c| !(c.function == AirGap && c.name.starts_with("Studs"))), "{}", s.name);
        }
        let mut old = partition_98();
        old.description = "Acoustic partition: two plasterboards each side of 48 mm metal studs".into();
        for core in old.components.iter_mut().filter(|c| c.name.starts_with("Studs")) {
            let empty = c("Studs 48", 48.0, AirGap).framed(48.0, 600.0, None, STEEL).doubled_above(STEEL_DOUBLE_ABOVE).railed(1, 1, 3000.0);
            *core = partition_core(empty);
        }
        let mut changed = WallStyle { default_height: 2700.0, ..old.clone() };
        let kept = changed.clone();
        update_supplied_wall_style(&mut old);
        update_supplied_wall_style(&mut changed);
        assert_eq!(old, partition_98());
        assert_eq!(changed, kept, "a style the user changed is left alone");
    }

    #[test]
    fn the_timber_and_earth_styles_are_valid_and_every_layer_has_a_size_to_change() {
        let all = standard_wall_styles();
        let timber = all.iter().find(|s| s.name == "Timber frame 145 + wood fibre").expect("timber style");
        let earth = all.iter().find(|s| s.name == "Raw earth 600").expect("earth style");
        assert!(timber.validate().is_ok() && earth.validate().is_ok());
        assert!((earth.thickness() - 600.0).abs() < 1e-9);
        // The wood fibre between the studs is as thick as the studs; the membranes are not drawn.
        assert!(timber.components.iter().any(|c| c.name.starts_with("Studs 145") && c.thickness == 145.0));
        assert!(timber.components.iter().all(|c| c.function != ComponentFunction::Membrane));
    }

    /// A kind of board is written on the layer and seen in plan; the standard one is as it was.
    #[test]
    fn a_kind_of_board_names_and_colours_the_layer_and_the_standard_one_is_as_before() {
        let mut c = plasterboard();
        c.set_board(Some(crate::Board::FireResistant));
        assert!(c.is_board() && c.name != "Plasterboard" && c.color != plasterboard().color && !c.pattern.is_empty());
        c.set_board(None);
        assert_eq!(c, plasterboard());
    }
}
