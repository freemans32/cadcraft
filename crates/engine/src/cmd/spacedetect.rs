//! SPACEDETECT: the rooms of a plan drawn elsewhere, found by their names. Each text that names a room (« Bureau 12 », « Salle de
//! réunion », « WC », « Circulation »…) is looked around for the outline that closes about it, traced on the walls (the layers whose name
//! says « mur », « cloison », « wall »… with the windows and doors, else every layer), doorways joined; the outline becomes a space with
//! the use its name says, its height read on the plan, and, for an office or a meeting room, an occupancy supposed from its area. Nothing
//! of the plan is changed: the spaces are added on their own layer, for the heating and cooling loads.

use cadcraft_doc::{EntityKind, HvacUnits, SpaceOptions, SpaceParams, space_of};
use cadcraft_geom::{Vec2, point_in_polygon, shoelace};
use cadcraft_hvac::RoomUse;
use serde_json::{Value, json};

use super::ductconvert::{plain, says};
use super::{CommandSpec, bad, bool_or, f64_or, reject_unknown_params};
use crate::{EngineError, Result, Session};

const CMD: &str = "spacedetect";

/// Words of a layer that holds walls, partitions, windows or doors.
pub(super) const WALL_WORDS: &[&str] = &[
    "mur",
    "murs",
    "wall",
    "cloison",
    "doublage",
    "maconnerie",
    "maçonnerie",
    "beton",
    "béton",
    "voile",
    "poteau",
    "facade",
    "façade",
    "menuiserie",
    "fenetre",
    "fenêtre",
    "window",
    "porte",
    "door",
    "baie",
    "vitrage",
    "chassis",
    "châssis",
    "structure",
    "gros oeuvre",
];

/// What the tag of a block's attribute that gives a room's name says.
const NAME_TAGS: &[&str] = &["nom", "name", "local", "design", "désign", "piece", "pièce", "libel", "room", "label"];

/// Most rooms one call looks for.
const MAX_ROOMS: usize = 2000;

/// The use a room's name says, whether it is heated, and the area per occupant supposed for it (m²; `None`: nobody is counted).
pub fn room_of_name(name: &str) -> Option<(RoomUse, bool, Option<f64>)> {
    let n = name.to_lowercase();
    let n = n.as_str();
    // A dwelling's rooms first: "salle de bain" is not a meeting "salle", nor "cuisine" a workplace.
    let found = if says(n, &["cuisine", "kitchenette"]) {
        (RoomUse::Kitchen, true, None)
    } else if says(n, &["sdb", "sde", "salle de bain", "salle d'eau", "salle d’eau", "bathroom"]) {
        (RoomUse::Bathroom, true, None)
    } else if says(n, &["buanderie", "lingerie", "laverie"]) {
        (RoomUse::OtherWetRoom, true, None)
    } else if says(n, &["chambre", "séjour", "sejour", "salon", "living", "salle à manger", "salle a manger", "bedroom"]) {
        (RoomUse::MainRoom, true, None)
    } else if says(n, &["wc", "toilette", "sanitaire", "lavabo"]) {
        (RoomUse::Toilet, true, None)
    } else if says(n, &["douche", "vestiaire", "shower"]) {
        (RoomUse::Shower, true, None)
    } else if says(
        n,
        &[
            "reunion",
            "réunion",
            "conference",
            "conférence",
            "meeting",
            "refectoire",
            "réfectoire",
            "restaurant",
            "cafeteria",
            "cafétéria",
            "pause",
            "detente",
            "détente",
            "boutique",
            "vente",
        ],
    ) {
        (RoomUse::DiningSalesMeeting, true, Some(2.0))
    } else if says(n, &["atelier", "workshop", "labo"]) {
        (RoomUse::LightWorkshop, true, Some(10.0))
    } else if says(
        n,
        &["garage", "parking", "chaufferie", "local technique", "ltech", "tgbt", "gaine", "local ordures", "local poubelle", "vide sanitaire"],
    ) {
        (RoomUse::Office, false, None)
    } else if says(
        n,
        &[
            "circulation",
            "couloir",
            "degagement",
            "dégagement",
            "hall",
            "sas",
            "escalier",
            "palier",
            "entree",
            "entrée",
            "accueil",
            "attente",
            "stockage",
            "archive",
            "rangement",
            "reserve",
            "réserve",
            "local",
            "menage",
            "ménage",
            "cellier",
            "placard",
        ],
    ) {
        (RoomUse::Office, true, None)
    } else if says(
        n,
        &["bureau", "office", "open space", "openspace", "direction", "secretariat", "secrétariat", "salle", "classe", "infirmerie", "sport", "dojo"],
    ) {
        (RoomUse::Office, true, Some(10.0))
    } else {
        return None;
    };
    Some(found)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Find Rooms", run).menu(&["Draw", "HVAC", "Find Rooms"]).params(
        "{layers? ([names] of the layers the walls are on; absent: those whose name says mur, cloison, wall, menuiserie, fenêtre, porte…, else \
         all), gap? (mm of a doorway joined, default 1200), reach? (mm around a name the walls are looked for, default 20000), apply? (false: only \
         listed)} → {rooms: [{name, use, heated, area (m²), occupants, height (m), heightSource, doubt?, handle? (when applied)}], skipped: [{name, \
         doubt}], layers}. A room already drawn as a space is left. Occupants are supposed: 1 per 10 m² in an office or workshop, 1 per 2 m² in a \
         meeting room or restaurant.",
    )]
}

/// A plan taken apart: its visible texts and curves, with those inside block references however deep (a plan drawn elsewhere often has
/// its walls and room names in its background, a block within a block), in model coordinates.
pub(super) struct Plan {
    /// Where each text is, what it says (an MTEXT's paragraphs on lines of their own), and whether it is a block's attribute whose tag says
    /// it is a name (NOM, LOCAL, DESIGNATION…): a room's tag, whatever words the name uses.
    texts: Vec<(Vec2, String, bool)>,
    /// Each curve, the layer it shows on (a part on layer 0 takes its reference's), and its box.
    pub(super) curves: Vec<(cadcraft_doc::Entity, String, cadcraft_geom::Bounds2)>,
}

pub(super) fn plan(d: &cadcraft_doc::Drawing) -> Plan {
    fn walk(d: &cadcraft_doc::Drawing, e: &cadcraft_doc::Entity, layer: &str, depth: usize, out: &mut Plan) {
        if !d.is_visible(e) || space_of(e).is_some() || out.texts.len() + out.curves.len() > 500_000 {
            return;
        }
        let layer = if e.common.layer == "0" { layer } else { e.common.layer.as_str() };
        match &e.kind {
            EntityKind::Text(t) => out.texts.push((t.insert.xy(), plain(&t.value), false)),
            EntityKind::MText(t) => out.texts.push((t.insert.xy(), t.contents.split("\\P").map(plain).collect::<Vec<_>>().join("\n"), false)),
            EntityKind::Insert(ins) if depth < 8 => {
                // A room's tag is often a block whose attributes give its name and area: they are not among the parts of the block.
                // Each is where the reference places it (an attribute keeps its own position).
                for a in ins.attribs.iter().filter(|a| !a.invisible) {
                    let named = says(&a.tag.to_lowercase(), NAME_TAGS);
                    out.texts.push((a.text.insert.xy(), plain(&a.text.value), named));
                }
                for part in super::modify::explode_kind(d, e).unwrap_or_default() {
                    walk(d, &part, layer, depth + 1, out);
                }
            }
            EntityKind::Insert(_) | EntityKind::Hatch(_) | EntityKind::Dimension(_) => {}
            _ => out.curves.push((e.clone(), layer.to_string(), cadcraft_doc::entity_bounds(d, e, 0))),
        }
    }
    let mut out = Plan { texts: Vec::new(), curves: Vec::new() };
    for e in d.model.iter() {
        walk(d, e, &e.common.layer, 0, &mut out);
    }
    out
}

/// A room found.
struct Found {
    name: String,
    room: RoomUse,
    heated: bool,
    occupants: u32,
    outline: Vec<Vec2>,
    doubt: Option<&'static str>,
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["layers", "gap", "reach", "apply"])?;
    let apply = bool_or(p, "apply", false);
    let d = s.doc()?;
    let units = HvacUnits::of(d);
    let gap = units.to_units(f64_or(p, "gap", 1200.0).clamp(0.0, 5000.0));
    let reach = units.to_units(f64_or(p, "reach", 20_000.0).clamp(1000.0, 100_000.0));
    // The grid's cell: 30 mm, coarser for a large reach (at most 2000 cells a side).
    let cell = units.to_units(30.0).max(2.0 * reach / 2000.0);
    // The layers traced on: those given, else those of walls and openings, else every one.
    let layers: Vec<String> = match p.get("layers") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(_) => return Err(bad(CMD, "`layers` is a list of names.")),
        None => d.layers.iter().filter(|l| says(&l.name.to_lowercase(), WALL_WORDS)).map(|l| l.name.clone()).collect(),
    };
    let drawn: Vec<Vec<Vec2>> = d.model.iter().filter(|e| space_of(e).is_some()).filter_map(|e| d.space_outline(e.handle).map(|x| x.1)).collect();
    let mut found: Vec<Found> = Vec::new();
    let mut skipped = Vec::new();
    let taken = plan(d);
    for (at, text, named) in taken.texts.iter().cloned() {
        // The first line names the room; a text over 60 characters is a note, not a name.
        let name: String = text.split(['\n', '\r']).next().unwrap_or_default().trim().to_string();
        if name.is_empty() || name.chars().count() > 60 {
            continue;
        }
        // A name the words don't tell the use of, given in a room's tag: a heated room, its use to check.
        let (known, (room, heated, per)) = match room_of_name(&name) {
            Some(u) => (true, u),
            None if named && !name.chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || c == '.' || c == ',') => {
                (false, (RoomUse::Office, true, None))
            }
            None => continue,
        };
        if drawn.iter().chain(found.iter().map(|f| &f.outline)).any(|o| point_in_polygon(o, at)) {
            continue;
        }
        if found.len() >= MAX_ROOMS {
            break;
        }
        // On the walls' layers; on every layer when the room does not close on them (walls on a layer whose name says nothing).
        let look = Look { reach, gap, cell };
        let traced =
            room_around(d, &taken, at, &layers, look).or_else(|| (!layers.is_empty()).then(|| room_around(d, &taken, at, &[], look)).flatten());
        let Some(outline) = traced else {
            skipped.push(json!({"name": name, "doubt": "No closed outline around it."}));
            continue;
        };
        let area = units.area_m2(shoelace(&outline).abs());
        if !(1.0..=1500.0).contains(&area) {
            skipped.push(json!({"name": name, "area": area, "doubt": "Its outline is not a room's (a doorway may be open)."}));
            continue;
        }
        let occupants = per.map_or(0, |a| (area / a).round().max(1.0) as u32);
        let doubt = if !known {
            Some("Its use is not known from its name: check it in its properties.")
        } else if area > 500.0 {
            Some("Large: check that its outline does not take in a neighbour through a doorway.")
        } else if per.is_some() {
            Some("Occupants supposed from the area.")
        } else {
            None
        };
        found.push(Found { name, room, heated, occupants, outline, doubt });
    }
    let mut rooms = Vec::new();
    for f in found {
        let mut sp = SpaceParams {
            name: f.name.clone(),
            room: f.room,
            occupants: f.occupants,
            collective: true,
            flow_m3h: None,
            outline: f.outline,
            void_height_mm: None,
            label_height_mm: 200.0,
            label_at: None,
            units,
            options: SpaceOptions { heated: f.heated, ..Default::default() },
        };
        let world = sp.outline.clone();
        let (h, from) = s.doc()?.detect_ceiling_height(&sp, &world);
        (sp.options.ceiling_height_m, sp.options.height_source) = (Some(h), from);
        let mut v = json!({
            "name": sp.name, "use": serde_json::to_value(sp.room).unwrap_or(Value::Null), "heated": f.heated, "area": sp.area_m2(),
            "occupants": sp.occupants, "height": h, "heightSource": from.name(), "doubt": f.doubt,
        });
        if apply {
            let space = s.space();
            let common = s.current_common();
            let handle = s.doc_mut()?.add_space(&space, common, sp).map_err(|e| EngineError::Other(e.to_string()))?;
            v["handle"] = json!(handle.hex());
        }
        rooms.push(v);
    }
    if apply && !rooms.is_empty() {
        // The spaces' layer is shown, so the rooms made are seen.
        let d = s.doc_mut()?;
        if let Some(l) = d.layers.iter_mut().find(|l| l.name.eq_ignore_ascii_case(cadcraft_doc::SPACE_LAYER)) {
            l.on = true;
            l.frozen = false;
        }
    }
    s.echo(format!("Rooms found: {} ({} names without an outline)", rooms.len(), skipped.len()));
    if layers.is_empty() {
        s.echo("Outlines traced on every layer: give the walls' layers if rooms come out wrong.");
    }
    Ok(json!({ "rooms": rooms, "skipped": skipped, "layers": layers }))
}

/// The outline of the room around `at` on the curves of `layers`: the exact one when the room is closed; on a grid, its doorways
/// closed, when it is not, or when the exact one takes in more (a doorway open onto the next room).
/// How far around a name a room is looked for, the widest doorway closed, and the grid's cell, in drawing units.
#[derive(Clone, Copy)]
struct Look {
    reach: f64,
    gap: f64,
    cell: f64,
}

fn room_around(d: &cadcraft_doc::Drawing, plan: &Plan, at: Vec2, layers: &[String], look: Look) -> Option<Vec<Vec2>> {
    let Look { reach, gap, cell } = look;
    let near = cadcraft_geom::Bounds2::from_points([at - Vec2::new(reach, reach), at + Vec2::new(reach, reach)]);
    let ext = d.extents(&cadcraft_doc::Space::Model);
    let ftol = super::hatch::outline_tol(ext);
    let polys: Vec<Vec<Vec2>> = plan
        .curves
        .iter()
        .filter(|(_, l, b)| b.intersects(&near) && (layers.is_empty() || layers.iter().any(|w| w.eq_ignore_ascii_case(l))))
        .flat_map(|(e, _, _)| super::hatch::object_polys(d, e, ftol, ext))
        .collect();
    if polys.is_empty() {
        return None;
    }
    let exact = super::hatch::loop_around(d, &polys, ftol, at, gap);
    let found = match (exact, room_on_grid(&polys, at, reach, gap, cell)) {
        (Some(e), Some(g)) if shoelace(&e).abs() <= shoelace(&g).abs() * 1.15 => Some(e),
        (_, Some(g)) => Some(g),
        (e, None) => e,
    };
    fit(found?, cell)
}

/// The part of segment `a`-`b` inside the box `lo`-`hi`, or `None`.
fn clip(a: Vec2, b: Vec2, lo: Vec2, hi: Vec2) -> Option<(Vec2, Vec2)> {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let d = b - a;
    for (p, q) in [(-d.x, a.x - lo.x), (d.x, hi.x - a.x), (-d.y, a.y - lo.y), (d.y, hi.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 <= t1).then(|| (a + d * t0, a + d * t1))
}

/// Chamfer distances (3 a side, 4 a corner) from the cells marked `seed`, not through the cells marked `wall`.
fn distances(n: usize, seed: &[bool], wall: Option<&[bool]>) -> Vec<u32> {
    let far = u32::MAX / 2;
    let mut d: Vec<u32> = seed.iter().map(|&s| if s { 0 } else { far }).collect();
    let blocked = |i: usize| wall.is_some_and(|w| w.get(i).copied().unwrap_or(false));
    let at = |d: &[u32], i: usize| d.get(i).copied().unwrap_or(far);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if blocked(i) {
                continue;
            }
            let mut v = at(&d, i);
            if x > 0 {
                v = v.min(at(&d, i - 1) + 3);
            }
            if y > 0 {
                v = v.min(at(&d, i - n) + 3);
                if x > 0 {
                    v = v.min(at(&d, i - n - 1) + 4);
                }
                if x + 1 < n {
                    v = v.min(at(&d, i - n + 1) + 4);
                }
            }
            if let Some(c) = d.get_mut(i) {
                *c = v;
            }
        }
    }
    for y in (0..n).rev() {
        for x in (0..n).rev() {
            let i = y * n + x;
            if blocked(i) {
                continue;
            }
            let mut v = at(&d, i);
            if x + 1 < n {
                v = v.min(at(&d, i + 1) + 3);
            }
            if y + 1 < n {
                v = v.min(at(&d, i + n) + 3);
                if x + 1 < n {
                    v = v.min(at(&d, i + n + 1) + 4);
                }
                if x > 0 {
                    v = v.min(at(&d, i + n - 1) + 4);
                }
            }
            if let Some(c) = d.get_mut(i) {
                *c = v;
            }
        }
    }
    d
}

/// `pts` (a closed loop) with the points within `tol` of the line through their neighbours dropped (Douglas-Peucker).
fn simplify(pts: &[Vec2], tol: f64) -> Vec<Vec2> {
    fn keep(pts: &[Vec2], a: usize, b: usize, tol: f64, out: &mut Vec<bool>) {
        let (Some(&pa), Some(&pb)) = (pts.get(a), pts.get(b)) else { return };
        let len = pa.dist(pb).max(1e-12);
        let mut best = (0.0, 0);
        for i in a + 1..b {
            let Some(&q) = pts.get(i) else { continue };
            let off = ((pb - pa).x * (q - pa).y - (pb - pa).y * (q - pa).x).abs() / len;
            if off > best.0 {
                best = (off, i);
            }
        }
        if best.0 > tol {
            if let Some(k) = out.get_mut(best.1) {
                *k = true;
            }
            keep(pts, a, best.1, tol, out);
            keep(pts, best.1, b, tol, out);
        }
    }
    if pts.len() < 4 {
        return pts.to_vec();
    }
    // Split the loop at its first point and the point farthest from it.
    let far = (1..pts.len()).max_by(|&i, &j| pts[0].dist(pts[i]).total_cmp(&pts[0].dist(pts[j]))).unwrap_or(1);
    let mut kept = vec![false; pts.len() + 1];
    kept[0] = true;
    kept[far] = true;
    let mut closed = pts.to_vec();
    closed.push(pts[0]);
    keep(&closed, 0, far, tol, &mut kept);
    keep(&closed, far, pts.len(), tol, &mut kept);
    pts.iter().zip(&kept).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// The room around `p` on a grid of `cell`-sized squares over `reach` around it: the curves `polys` marked as walls, widened by
/// half of `gap` so a doorway up to `gap` wide closes, the room filled from `p` and grown back to the walls; its outline,
/// counter-clockwise, `None` when the room runs out of the grid (it is not closed) or `p` is on a wall.
fn room_on_grid(polys: &[Vec<Vec2>], p: Vec2, reach: f64, gap: f64, cell: f64) -> Option<Vec<Vec2>> {
    if cell <= 0.0 || reach <= 0.0 {
        return None;
    }
    let n = ((2.0 * reach / cell).ceil() as usize).clamp(8, 4000);
    let (lo, hi) = (p - Vec2::new(reach, reach), p + Vec2::new(reach, reach));
    let mut wall = vec![false; n * n];
    for pl in polys {
        for w in pl.windows(2) {
            let (Some(&a), Some(&b)) = (w.first(), w.get(1)) else { continue };
            let Some((a, b)) = clip(a, b, lo, hi) else { continue };
            let steps = (a.dist(b) / (cell * 0.5)).ceil().clamp(1.0, 20_000.0) as usize;
            for k in 0..=steps {
                let q = a + (b - a) * (k as f64 / steps as f64) - lo;
                let (x, y) = ((q.x / cell) as usize, (q.y / cell) as usize);
                if x < n && y < n {
                    wall[y * n + x] = true;
                }
            }
        }
    }
    let k = ((gap / 2.0 / cell) * 3.0).ceil() as u32;
    let to_wall = distances(n, &wall, None);
    let free = |i: usize| to_wall.get(i).is_some_and(|&d| d > k);
    // From the name's cell, or the free cell nearest it.
    let (cx, cy) = (((p.x - lo.x) / cell) as usize, ((p.y - lo.y) / cell) as usize);
    let r = ((gap / cell).ceil() as usize).max(1);
    let start = (cy.saturating_sub(r)..(cy + r + 1).min(n))
        .flat_map(|y| (cx.saturating_sub(r)..(cx + r + 1).min(n)).map(move |x| (x, y)))
        .filter(|&(x, y)| free(y * n + x))
        .min_by_key(|&(x, y)| x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2))?;
    let mut room = vec![false; n * n];
    let mut todo = vec![start];
    room[start.1 * n + start.0] = true;
    while let Some((x, y)) = todo.pop() {
        if x == 0 || y == 0 || x + 1 == n || y + 1 == n {
            return None;
        }
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            let i = ny * n + nx;
            if free(i) && !room[i] {
                room[i] = true;
                todo.push((nx, ny));
            }
        }
    }
    // Grown back by as much as the walls were widened, not through them.
    let back = distances(n, &room, Some(&wall));
    let inside = |x: usize, y: usize| x < n && y < n && !wall[y * n + x] && back.get(y * n + x).is_some_and(|&d| d <= k);
    // The outline: the sides of the cells inside that face a cell outside, the inside on their left, chained into loops.
    let mut next: std::collections::HashMap<(usize, usize), Vec<(usize, usize)>> = std::collections::HashMap::new();
    for y in 0..n {
        for x in 0..n {
            if !inside(x, y) {
                continue;
            }
            if y == 0 || !inside(x, y - 1) {
                next.entry((x, y)).or_default().push((x + 1, y));
            }
            if !inside(x + 1, y) {
                next.entry((x + 1, y)).or_default().push((x + 1, y + 1));
            }
            if !inside(x, y + 1) {
                next.entry((x + 1, y + 1)).or_default().push((x, y + 1));
            }
            if x == 0 || !inside(x - 1, y) {
                next.entry((x, y + 1)).or_default().push((x, y));
            }
        }
    }
    let mut best: Option<Vec<Vec2>> = None;
    while let Some(&first) = next.keys().next() {
        let mut lp = Vec::new();
        let mut at = first;
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            if next.get(&at).is_some_and(Vec::is_empty) {
                next.remove(&at);
            }
            lp.push(lo + Vec2::new(at.0 as f64 * cell, at.1 as f64 * cell));
            at = to;
            if at == first {
                break;
            }
        }
        next.remove(&first);
        if lp.len() >= 4 && shoelace(&lp) > best.as_ref().map_or(0.0, |b| shoelace(b)) {
            best = Some(lp);
        }
    }
    best
}

/// `pts` simplified until a space can hold it (256 points), its points dropped within `cell` and more, `None` when it can't be.
fn fit(pts: Vec<Vec2>, cell: f64) -> Option<Vec<Vec2>> {
    let mut tol = cell * 1.5;
    let mut out = simplify(&pts, tol);
    while out.len() > 200 && tol < cell * 100.0 {
        tol *= 1.5;
        out = simplify(&pts, tol);
    }
    (3..=256).contains(&out.len()).then_some(out)
}
