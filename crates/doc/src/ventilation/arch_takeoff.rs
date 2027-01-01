//! The quantities of the architecture of a space: the walls by style and by layer, the doors, windows and bays by type and size (with a tag
//! each type), the rooms and the furniture. What the structure takeoff already adds up (slabs, ceilings, stairs, railings, roofs, curtain walls,
//! columns, beams) is not counted again here, and the fixtures are counted with the plumbing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{SheetCell, Workbook, furniture_of, furniture_model, space_of};
use crate::{EntityKind, OpeningKind, Result, SillKind, wall_of};

/// Most rows a table of the takeoff has.
const MAX_ROWS: usize = 5000;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The walls of one style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallQuantity {
    pub style: String,
    pub count: usize,
    /// The length along the centre lines, m.
    pub length_m: f64,
    /// Length by height, m², before and after the openings are taken off.
    pub gross_m2: f64,
    pub openings_m2: f64,
    pub net_m2: f64,
    /// All the layers, m³.
    pub volume_m3: f64,
}

/// One layer of one style: the area it covers (the net area of the walls of that style) and its volume.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallLayerQuantity {
    pub style: String,
    pub layer: String,
    pub thickness_mm: f64,
    pub area_m2: f64,
    pub volume_m3: f64,
    /// The pieces to buy (bricks, blocks, sheets, panels) with the waste, when the layer has a piece size; `piece_*` is that size.
    #[serde(default)]
    pub pieces: usize,
    #[serde(default)]
    pub piece_length_mm: f64,
    #[serde(default)]
    pub piece_height_mm: f64,
    /// Of `pieces`, those of the posts at the corners and junctions (hollow pieces filled with concrete), and how many posts.
    #[serde(default)]
    pub post_pieces: usize,
    #[serde(default)]
    pub posts: usize,
    #[serde(skip)]
    pub pieces_exact: f64,
}

/// The openings of one type and size.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningQuantity {
    /// The tag of the type: D1, D2 for doors, W1… for windows (P and F in French).
    pub tag: String,
    /// `door`, `doubleDoor`, `window` or `bay`.
    pub kind: String,
    pub style: String,
    /// The kind of shutter of these openings; empty when they have none.
    #[serde(default)]
    pub shutter: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub sill_mm: f64,
    /// "EI 30" for a fire door; empty when no rating was given.
    #[serde(default)]
    pub fire: String,
    pub count: usize,
    /// All of this type together, m².
    pub area_m2: f64,
    /// The openings of this type, to put its tag on each.
    #[serde(skip)]
    pub handles: Vec<crate::Handle>,
}

/// The outer sills of the windows, of one kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SillQuantity {
    pub kind: SillKind,
    pub count: usize,
    /// All together, with what goes past each side of the windows, m.
    pub length_m: f64,
}

/// Two wall ends or vertices closer than this (mm, each way) are one corner.
const POST_MERGE_MM: f64 = 400.0;

/// The studs of the framed walls of one style: how many of one section and length, and their total length.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudQuantity {
    pub style: String,
    pub component: String,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub length_mm: f64,
    pub count: usize,
    pub total_length_m: f64,
    /// The row counts rails (plates, tracks), not studs: `length_mm` is then the bar as bought.
    #[serde(default)]
    pub rail: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomQuantity {
    pub name: String,
    /// The level the room is on; empty when it is on none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    pub area_m2: f64,
    pub perimeter_m: f64,
    pub height_m: Option<f64>,
    pub volume_m3: Option<f64>,
    /// The perimeter by the height, m²: the walls round the room before the openings are taken off.
    pub wall_m2: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FurnitureQuantity {
    pub name: String,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchTotals {
    pub wall_length_m: f64,
    pub wall_net_m2: f64,
    pub wall_volume_m3: f64,
    pub doors: usize,
    pub windows: usize,
    pub bays: usize,
    pub room_area_m2: f64,
    pub furniture: usize,
}

/// The architecture of a space, added up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchTakeoff {
    pub walls: Vec<WallQuantity>,
    pub wall_layers: Vec<WallLayerQuantity>,
    /// The studs of the framed walls (timber or metal), by style and section.
    #[serde(default)]
    pub studs: Vec<StudQuantity>,
    pub openings: Vec<OpeningQuantity>,
    #[serde(default)]
    pub sills: Vec<SillQuantity>,
    pub rooms: Vec<RoomQuantity>,
    pub furniture: Vec<FurnitureQuantity>,
    pub totals: ArchTotals,
}

fn kind_key(k: OpeningKind) -> &'static str {
    match k {
        OpeningKind::Door => "door",
        OpeningKind::DoubleDoor => "doubleDoor",
        OpeningKind::Window => "window",
        OpeningKind::Bay => "bay",
    }
}

/// The letters of a type's tag.
fn tag_letters(k: OpeningKind, french: bool) -> &'static str {
    match (k, french) {
        (OpeningKind::Door, false) => "D",
        (OpeningKind::Door, true) => "P",
        (OpeningKind::DoubleDoor, false) => "DD",
        (OpeningKind::DoubleDoor, true) => "PD",
        (OpeningKind::Window, false) => "W",
        (OpeningKind::Window, true) => "F",
        (OpeningKind::Bay, _) => "B",
    }
}

/// The length of a closed or open path, drawing units.
pub(super) fn path_length(points: &[cadcraft_geom::Vec2], closed: bool) -> f64 {
    let open: f64 = points.windows(2).map(|w| w[0].dist(w[1])).sum();
    match (closed, points.first(), points.last()) {
        (true, Some(a), Some(b)) => open + a.dist(*b),
        _ => open,
    }
}

impl crate::Drawing {
    /// The quantities of the walls, openings, rooms and furniture of `space`; `french` tags doors P and windows F.
    pub fn arch_takeoff(&self, space: &crate::Space, french: bool) -> ArchTakeoff {
        let mut t = ArchTakeoff::default();
        let Some(store) = self.space(space) else { return t };
        // The openings, with the wall each is in: what they take off the walls, and their table.
        let mut taken: BTreeMap<crate::Handle, f64> = BTreeMap::new();
        let mut groups: BTreeMap<(u8, String, &str, u64, u64, u64, Option<u32>), OpeningQuantity> = BTreeMap::new();
        let mut sills: BTreeMap<SillKind, SillQuantity> = BTreeMap::new();
        for e in store.iter() {
            let Some((p, hit)) = self.opening_host(e.handle) else { continue };
            if p.sill() != SillKind::None {
                let q = sills.entry(p.sill()).or_insert_with(|| SillQuantity { kind: p.sill(), ..SillQuantity::default() });
                q.count += 1;
                q.length_m += p.sill_length_mm() / 1000.0;
            }
            let area = p.width_mm * p.height_mm / 1.0e6;
            if matches!(p.kind, OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::Window | OpeningKind::Bay) {
                *taken.entry(hit.wall).or_default() += area;
            }
            let size = |mm: f64| mm.round() as u64;
            let shutter = p.shutter.map_or("", |s| s.name());
            let key = (p.kind as u8, p.style.name().to_string(), shutter, size(p.width_mm), size(p.height_mm), size(p.sill_mm), p.fire_ei);
            let q = groups.entry(key).or_insert_with(|| OpeningQuantity {
                kind: kind_key(p.kind).into(),
                style: p.style.name().into(),
                shutter: shutter.into(),
                width_mm: p.width_mm,
                height_mm: p.height_mm,
                sill_mm: p.sill_mm,
                fire: p.fire_text(),
                ..OpeningQuantity::default()
            });
            q.count += 1;
            q.area_m2 += area;
            q.handles.push(e.handle);
        }
        t.sills = sills.into_values().map(|q| SillQuantity { length_m: round2(q.length_m), ..q }).collect();
        let mut next: BTreeMap<u8, usize> = BTreeMap::new();
        for ((kind, ..), mut q) in groups.into_iter().take(MAX_ROWS) {
            let k = OpeningKind::ALL.iter().copied().find(|k| *k as u8 == kind).unwrap_or_default();
            let n = next.entry(kind).or_default();
            *n += 1;
            q.tag = format!("{}{}", tag_letters(k, french), n);
            q.area_m2 = round2(q.area_m2);
            match k {
                OpeningKind::Door | OpeningKind::DoubleDoor => t.totals.doors += q.count,
                OpeningKind::Window => t.totals.windows += q.count,
                OpeningKind::Bay => t.totals.bays += q.count,
            }
            t.openings.push(q);
        }
        // The walls, by style and by layer.
        let mut by_style: BTreeMap<String, WallQuantity> = BTreeMap::new();
        let mut layers: BTreeMap<(String, usize), WallLayerQuantity> = BTreeMap::new();
        let mut studs: BTreeMap<(String, String, u64, u64, u64, bool), StudQuantity> = BTreeMap::new();
        // The posts at the corners: one per place, whichever wall of the plan has the end or the vertex there (in mm).
        let mut post_places: Vec<(f64, f64)> = Vec::new();
        for e in store.iter() {
            let Some(w) = wall_of(e) else { continue };
            let length = path_length(&w.centreline(), w.closed) * w.units.mm_per_unit / 1000.0;
            let gross = length * w.height / 1000.0;
            let opened = taken.get(&e.handle).copied().unwrap_or(0.0).min(gross);
            let net = gross - opened;
            let q = by_style.entry(w.style.name.clone()).or_insert_with(|| WallQuantity { style: w.style.name.clone(), ..WallQuantity::default() });
            q.count += 1;
            q.length_m += length;
            q.gross_m2 += gross;
            q.openings_m2 += opened;
            q.net_m2 += net;
            for sc in w.stud_counts() {
                let key = (w.style.name.clone(), sc.component.clone(), sc.width_mm.round() as u64, sc.depth_mm.round() as u64, sc.length_mm.round() as u64, sc.rail);
                let q = studs.entry(key).or_insert_with(|| StudQuantity {
                    style: w.style.name.clone(),
                    component: sc.component.clone(),
                    width_mm: sc.width_mm,
                    depth_mm: sc.depth_mm,
                    length_mm: sc.length_mm,
                    rail: sc.rail,
                    ..StudQuantity::default()
                });
                q.count += sc.count;
                q.total_length_m += sc.count as f64 * sc.length_mm / 1000.0;
            }
            for (i, c) in w.style.components.iter().enumerate() {
                let l = layers.entry((w.style.name.clone(), i)).or_insert_with(|| WallLayerQuantity {
                    style: w.style.name.clone(),
                    layer: c.name.clone(),
                    thickness_mm: c.thickness,
                    ..WallLayerQuantity::default()
                });
                l.area_m2 += net;
                l.volume_m3 += net * c.thickness / 1000.0;
                if let Some(pc) = c.pieces {
                    let face = pc.face_m2();
                    let mut posts = 0usize;
                    if pc.corner_posts {
                        let mm = w.units.mm_per_unit;
                        for p in w.junction_points() {
                            let at = (p.x * mm, p.y * mm);
                            if !post_places.iter().any(|q| (q.0 - at.0).abs() < POST_MERGE_MM && (q.1 - at.1).abs() < POST_MERGE_MM) {
                                post_places.push(at);
                                posts += 1;
                            }
                        }
                    }
                    // One piece per course in each post; the wall is laid around them.
                    let courses = (w.height / pc.height_mm).ceil().max(1.0);
                    let post_pieces = posts as f64 * courses;
                    l.piece_length_mm = pc.length_mm;
                    l.piece_height_mm = pc.height_mm;
                    l.posts += posts;
                    l.post_pieces += post_pieces as usize;
                    l.pieces_exact += ((net / face - post_pieces).max(0.0) + post_pieces) * (1.0 + pc.waste_pct / 100.0);
                }
                q.volume_m3 += net * c.thickness / 1000.0;
            }
        }
        for mut q in by_style.into_values().take(MAX_ROWS) {
            (q.length_m, q.gross_m2, q.openings_m2, q.net_m2, q.volume_m3) =
                (round2(q.length_m), round2(q.gross_m2), round2(q.openings_m2), round2(q.net_m2), round2(q.volume_m3));
            t.totals.wall_length_m += q.length_m;
            t.totals.wall_net_m2 += q.net_m2;
            t.totals.wall_volume_m3 += q.volume_m3;
            t.walls.push(q);
        }
        t.wall_layers = layers
            .into_values()
            .take(MAX_ROWS)
            .map(|mut l| {
                (l.area_m2, l.volume_m3) = (round2(l.area_m2), round2(l.volume_m3));
                l.pieces = (l.pieces_exact - 1e-9).ceil().max(0.0) as usize;
                l
            })
            .collect();
        t.studs = studs
            .into_values()
            .take(MAX_ROWS)
            .map(|mut q| {
                q.total_length_m = round2(q.total_length_m);
                q
            })
            .collect();
        // The rooms and the furniture.
        let mut furniture: BTreeMap<(String, u64, u64), FurnitureQuantity> = BTreeMap::new();
        for e in store.iter() {
            if let Some(s) = space_of(e) {
                let perimeter = path_length(&s.outline, true) * s.units.mm_per_unit / 1000.0;
                let height = s.options.ceiling_height_m;
                t.totals.room_area_m2 += s.area_m2();
                if t.rooms.len() < MAX_ROWS {
                    t.rooms.push(RoomQuantity {
                        name: s.name.clone(),
                        level: crate::level_of(e).unwrap_or_default(),
                        area_m2: round2(s.area_m2()),
                        perimeter_m: round2(perimeter),
                        height_m: height,
                        volume_m3: s.volume_m3().map(round2),
                        wall_m2: height.map(|h| round2(perimeter * h)),
                    });
                }
            } else if let (EntityKind::Insert(_), Some(f)) = (&e.kind, furniture_of(e)) {
                let name = furniture_model(&f.model).map_or_else(|| f.model.clone(), |m| m.label.to_string());
                let q = furniture
                    .entry((name.clone(), f.width_mm.round() as u64, f.depth_mm.round() as u64))
                    .or_insert_with(|| FurnitureQuantity { name, width_mm: f.width_mm, depth_mm: f.depth_mm, count: 0 });
                q.count += 1;
                t.totals.furniture += 1;
            }
        }
        t.rooms.sort_by(|a, b| a.name.cmp(&b.name));
        t.furniture = furniture.into_values().take(MAX_ROWS).collect();
        t.totals.room_area_m2 = round2(t.totals.room_area_m2);
        t.totals.wall_length_m = round2(t.totals.wall_length_m);
        t.totals.wall_net_m2 = round2(t.totals.wall_net_m2);
        t.totals.wall_volume_m3 = round2(t.totals.wall_volume_m3);
        t
    }
}

impl OpeningQuantity {
    /// What the table says of its kind, its style and its shutter, in English; empty for no shutter.
    pub fn kind_label(&self) -> &'static str {
        OpeningKind::parse(&self.kind).unwrap_or_default().label()
    }
    pub fn style_label(&self) -> &'static str {
        crate::OpeningStyle::parse(&self.style).unwrap_or_default().label()
    }
    pub fn shutter_label(&self) -> &'static str {
        crate::ShutterKind::parse(&self.shutter).map_or("", crate::ShutterKind::label)
    }
}

impl ArchTakeoff {
    /// The tables as text lines, `;` between the columns; with `comma` the decimals are written with a comma.
    pub fn csv(&self, comma: bool, say: super::Words) -> String {
        let fix = |t: String| if comma { t.replace('.', ",") } else { t };
        let n = |v: f64| fix(format!("{v}"));
        let mut out = super::xlsx::said_heads("Table;Name;Detail;Count;Length (m);Area (m²);Volume (m³)", say) + "\r\n";
        let mut line = |cells: Vec<String>| {
            out.push_str(&cells.join(";"));
            out.push_str("\r\n");
        };
        for q in &self.walls {
            line(vec![say("Walls"), say(&q.style), String::new(), q.count.to_string(), n(q.length_m), n(q.net_m2), n(q.volume_m3)]);
        }
        for l in &self.wall_layers {
            line(vec![say("Wall layers"), say(&l.style), format!("{} ({} mm)", say(&l.layer), round2(l.thickness_mm)), String::new(), String::new(), n(l.area_m2), n(l.volume_m3)]);
            if l.pieces > 0 {
                line(vec![
                    say("Pieces"),
                    say(&l.style),
                    format!("{} ({} x {} mm, {}: {}, {}: {})", say(&l.layer), l.piece_length_mm, l.piece_height_mm, say("Pieces in posts"), l.post_pieces, say("Posts"), l.posts),
                    l.pieces.to_string(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]);
            }
        }
        for q in &self.studs {
            line(vec![
                say(if q.rail { "Rails" } else { "Studs" }),
                say(&q.style),
                format!("{} ({} x {} x {} mm)", say(&q.component), q.width_mm, q.depth_mm, q.length_mm),
                q.count.to_string(),
                n(q.total_length_m),
                String::new(),
                String::new(),
            ]);
        }
        for o in &self.openings {
            line(vec![
                say("Openings"),
                o.tag.clone(),
                format!("{} {}x{}, {} {} {} {}", say(o.kind_label()), o.width_mm, o.height_mm, say("Sill (mm)"), o.sill_mm, o.fire, say(o.shutter_label())).trim_end().to_string(),
                o.count.to_string(),
                String::new(),
                n(o.area_m2),
                String::new(),
            ]);
        }
        for q in &self.sills {
            line(vec![say("Outer sills"), say(q.kind.label()), String::new(), q.count.to_string(), n(q.length_m), String::new(), String::new()]);
        }
        for r in &self.rooms {
            line(vec![say("Rooms"), r.name.clone(), r.level.clone(), String::new(), n(r.perimeter_m), n(r.area_m2), r.volume_m3.map(n).unwrap_or_default()]);
        }
        for f in &self.furniture {
            line(vec![say("Furniture"), say(&f.name), format!("{}x{}", f.width_mm, f.depth_mm), f.count.to_string(), String::new(), String::new(), String::new()]);
        }
        out
    }

    /// The quantities as an Excel workbook, one sheet per table.
    pub fn to_xlsx(&self, words: super::Words) -> Result<Vec<u8>> {
        use SheetCell as C;
        let head = |cols: &[&str]| cols.iter().map(|c| C::head(*c)).collect::<Vec<_>>();
        let num = |v: f64| C::Num(round2(v));
        let mut wb = Workbook::said_by(words);
        let tot = &self.totals;
        wb.sheet(
            "Summary",
            vec![
                vec![C::head("Wall length (m)"), num(tot.wall_length_m)],
                vec![C::head("Wall area, net (m²)"), num(tot.wall_net_m2)],
                vec![C::head("Wall volume (m³)"), num(tot.wall_volume_m3)],
                vec![C::head("Doors"), C::Num(tot.doors as f64)],
                vec![C::head("Windows"), C::Num(tot.windows as f64)],
                vec![C::head("Bays"), C::Num(tot.bays as f64)],
                vec![C::head("Rooms area (m²)"), num(tot.room_area_m2)],
                vec![C::head("Furniture"), C::Num(tot.furniture as f64)],
            ],
        )?;
        let mut rows = vec![head(&["Style", "Count", "Length (m)", "Gross area (m²)", "Openings (m²)", "Net area (m²)", "Volume (m³)"])];
        rows.extend(self.walls.iter().map(|q| {
            vec![C::word(q.style.clone()), C::Num(q.count as f64), num(q.length_m), num(q.gross_m2), num(q.openings_m2), num(q.net_m2), num(q.volume_m3)]
        }));
        wb.sheet("Walls", rows)?;
        let mut rows = vec![head(&["Style", "Layer", "Thickness (mm)", "Area (m²)", "Volume (m³)", "Pieces", "Piece length (mm)", "Piece height (mm)", "Pieces in posts", "Posts"])];
        rows.extend(self.wall_layers.iter().map(|l| {
            vec![
                C::word(l.style.clone()),
                C::word(l.layer.clone()),
                num(l.thickness_mm),
                num(l.area_m2),
                num(l.volume_m3),
                C::Num(l.pieces as f64),
                num(l.piece_length_mm),
                num(l.piece_height_mm),
                C::Num(l.post_pieces as f64),
                C::Num(l.posts as f64),
            ]
        }));
        wb.sheet("Wall layers", rows)?;
        let mut rows = vec![head(&["Style", "Role", "Component", "Width (mm)", "Depth (mm)", "Length (mm)", "Count", "Total length (m)"])];
        rows.extend(self.studs.iter().map(|q| {
            vec![C::word(q.style.clone()), C::word(if q.rail { "Rails" } else { "Studs" }), C::word(q.component.clone()), num(q.width_mm), num(q.depth_mm), num(q.length_mm), C::Num(q.count as f64), num(q.total_length_m)]
        }));
        wb.sheet("Studs", rows)?;
        let mut rows =
            vec![head(&["Tag", "Type", "Style", "Width (mm)", "Height (mm)", "Sill (mm)", "Count", "Area (m²)", "Fire rating", "Shutter"])];
        rows.extend(self.openings.iter().map(|o| {
            vec![
                C::text(o.tag.clone()),
                C::word(o.kind_label()),
                C::word(o.style_label()),
                num(o.width_mm),
                num(o.height_mm),
                num(o.sill_mm),
                C::Num(o.count as f64),
                num(o.area_m2),
                C::text(o.fire.clone()),
                C::word(o.shutter_label()),
            ]
        }));
        wb.sheet("Openings", rows)?;
        let mut rows = vec![head(&["Outer sill", "Count", "Length (m)"])];
        rows.extend(self.sills.iter().map(|q| vec![C::word(q.kind.label()), C::Num(q.count as f64), num(q.length_m)]));
        wb.sheet("Outer sills", rows)?;
        let mut rows = vec![head(&["Room", "Area (m²)", "Perimeter (m)", "Height (m)", "Volume (m³)", "Wall area (m²)", "Level"])];
        rows.extend(self.rooms.iter().map(|r| {
            vec![
                C::text(r.name.clone()),
                num(r.area_m2),
                num(r.perimeter_m),
                C::opt(r.height_m),
                C::opt(r.volume_m3),
                C::opt(r.wall_m2),
                C::text(r.level.clone()),
            ]
        }));
        wb.sheet("Rooms", rows)?;
        let mut rows = vec![head(&["Furniture", "Width (mm)", "Depth (mm)", "Count"])];
        rows.extend(self.furniture.iter().map(|f| vec![C::word(f.name.clone()), num(f.width_mm), num(f.depth_mm), C::Num(f.count as f64)]));
        wb.sheet("Furniture", rows)?;
        wb.to_bytes()
    }
}

/// The openings of one straight piece of wall, for the stacked dimensions beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct OpeningChain {
    /// The wall it is in.
    pub wall: crate::Handle,
    /// The start of the segment, its direction (radians), and how far its faces are from the path to the left and to the right (drawing units).
    pub origin: cadcraft_geom::Vec2,
    pub angle: f64,
    pub left: f64,
    pub right: f64,
    /// Where the wall's piece starts and ends along the segment, and its openings in order; drawing units.
    pub start: f64,
    pub end: f64,
    pub openings: Vec<ChainedOpening>,
}

/// An opening of a chain: its edges along the segment, drawing units, its height and its sill, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainedOpening {
    pub start: f64,
    pub end: f64,
    pub height_mm: f64,
    pub sill_mm: f64,
}

impl crate::Drawing {
    /// The openings of `space`, gathered by the straight piece of wall each is in.
    pub fn opening_chains(&self, space: &crate::Space) -> Vec<OpeningChain> {
        let Some(store) = self.space(space) else { return Vec::new() };
        let mut by: BTreeMap<(crate::Handle, usize), OpeningChain> = BTreeMap::new();
        for e in store.iter() {
            let Some((p, hit)) = self.opening_host(e.handle) else { continue };
            let dir = cadcraft_geom::Vec2::from_angle(hit.angle);
            let to_units = crate::WallUnits::of(self).to_units(1.0);
            let c = by.entry((hit.wall, hit.segment)).or_insert_with(|| OpeningChain {
                wall: hit.wall,
                origin: hit.foot - dir * hit.along,
                angle: hit.angle,
                left: hit.left_mm.abs() * to_units,
                right: hit.right_mm.abs() * to_units,
                start: hit.start_face,
                end: hit.end_face,
                openings: Vec::new(),
            });
            let half = p.width() / 2.0;
            c.openings.push(ChainedOpening { start: hit.along - half, end: hit.along + half, height_mm: p.height_mm, sill_mm: p.sill_mm });
        }
        let mut out: Vec<OpeningChain> = by.into_values().take(MAX_ROWS).collect();
        for c in &mut out {
            c.openings.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        out
    }
}
