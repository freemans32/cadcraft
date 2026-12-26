//! perso-3d (FORK-3D.md): the window of HOLES3D: the holes the runs need in the walls and the slabs. A click on a line takes the 3D view there; the
//! list is copied as a table for a spreadsheet.

use std::sync::{LazyLock, Mutex};

use cadcraft_geom::Vec3;
use egui::RichText;
use serde_json::{Value, json};

use crate::CadApp;
use crate::conflicts3d::{Side, kind, side};

#[derive(Clone)]
struct Line {
    slab: bool,
    object: Side,
    runs: Vec<Side>,
    at: Vec3,
    size: (f64, f64),
    round: bool,
    bottom: f64,
    thick: f64,
    certain: bool,
}

struct List {
    lines: Vec<Line>,
    /// The drawing the list was made from.
    stamp: u64,
    /// The clearance to search with, mm, and the thinnest wall listed.
    gap: f64,
    thinnest: f64,
    chosen: Option<usize>,
}

static LIST: LazyLock<Mutex<List>> = LazyLock::new(|| Mutex::new(List { lines: Vec::new(), stamp: 0, gap: 50.0, thinnest: 0.0, chosen: None }));

fn line(v: &Value) -> Option<Line> {
    let n = |k: &str| v[k].as_f64();
    let at: Vec<f64> = v["at"].as_array()?.iter().filter_map(Value::as_f64).collect();
    let [x, y, z] = at[..] else { return None };
    Some(Line {
        slab: v["in"] == "slab",
        object: side(&v["object"])?,
        runs: v["runs"].as_array()?.iter().filter_map(side).collect(),
        at: Vec3::new(x, y, z),
        size: (n("width")?, n("height")?),
        round: v["round"] == true,
        bottom: n("bottom")?,
        thick: n("wallThickness")?,
        certain: v["certain"] == true,
    })
}

impl Line {
    fn shown(&self, thinnest: f64) -> bool {
        self.slab || self.thick >= thinnest
    }

    fn size(&self) -> String {
        if self.round { format!("Ø{:.0}", self.size.0) } else { format!("{:.0}×{:.0}", self.size.0, self.size.1) }
    }

    fn storey(&self) -> &str {
        self.object.storey.as_ref().map(|s| s.1.as_str()).unwrap_or_default()
    }

    fn place(&self) -> String {
        if self.slab { crate::tl!("Slab").into() } else { format!("{} {:.0}", crate::tl!("Wall"), self.thick) }
    }

    /// What goes through: each kind once, with how many.
    fn through(&self) -> String {
        let mut kinds: Vec<(&str, usize)> = Vec::new();
        for r in &self.runs {
            match kinds.iter_mut().find(|k| k.0 == r.kind) {
                Some(k) => k.1 += 1,
                None => kinds.push((&r.kind, 1)),
            }
        }
        let one = |(k, n): &(&str, usize)| if *n > 1 { format!("{n} × {}", kind(k)) } else { kind(k).to_string() };
        kinds.iter().map(one).collect::<Vec<_>>().join(" + ")
    }
}

/// HOLES3D from a menu or typed with nothing opens the window.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "holes3d" || !params.is_null() {
        return None;
    }
    Some(search(app).map(|()| {
        app.ui.dialog = Some("holes3d".into());
        Value::Null
    }))
}

fn search(app: &mut CadApp) -> Result<(), String> {
    let gap = LIST.lock().map_or(50.0, |l| l.gap);
    let r = app.run("holes3d", json!({ "clearance": gap }))?;
    let stamp = app.session.doc().map_or(0, crate::view3d::fingerprint);
    if let Ok(mut l) = LIST.lock() {
        (l.lines, l.stamp, l.chosen) = (r["holes"].as_array().into_iter().flatten().filter_map(line).collect(), stamp, None);
    }
    crate::main3d::mark(app, None);
    Ok(())
}

enum Act {
    Go(usize),
    Open(Side),
    Again,
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut act = None;
    let now = app.session.doc().map_or(0, crate::view3d::fingerprint);
    let tool = crate::detach::Tool { key: "holes3d", title: crate::tl!("Holes for Services in 3D").to_string(), size: egui::vec2(470.0, 480.0), raise: false, scroll: false };
    let mut detached = std::mem::take(&mut app.detached);
    crate::detach::show(&mut detached, ctx, tool, open, |ui| {
        if let Ok(mut l) = LIST.lock() {
            act = list(ui, &mut l, now).or(act.take());
        }
    });
    app.detached = detached;
    match act {
        Some(Act::Go(i)) => {
            let found = LIST.lock().ok().and_then(|mut l| {
                l.chosen = Some(i);
                l.lines.get(i).cloned()
            });
            if let Some(l) = found {
                let run = l.runs.first().unwrap_or(&l.object).key();
                crate::main3d::mark(app, Some((l.at, [l.object.key(), run])));
            }
        }
        Some(Act::Open(s)) => s.open(app),
        Some(Act::Again) => {
            if let Err(e) = search(app) {
                app.session.echo(e);
            }
        }
        None => {}
    }
    if !*open {
        crate::main3d::mark(app, None);
    }
}

/// The lines shown, as a table a spreadsheet takes.
fn table(lines: &[&Line]) -> String {
    let head = [
        crate::tl!("Storey"),
        crate::tl!("Goes through"),
        crate::tl!("Size (mm)"),
        crate::tl!("Underside above the floor (mm)"),
        crate::tl!("For"),
        crate::tl!("Height"),
    ];
    let mut out = head.join("\t");
    for l in lines {
        let bottom = if l.slab { String::new() } else { format!("{:.0}", l.bottom) };
        let sure = if l.certain { crate::tl!("known") } else { crate::tl!("to check") };
        out.push('\n');
        // A storey's name comes from a file: no tab or line end of its own.
        let storey: String = l.storey().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        out.push_str(&[storey, l.place(), l.size(), bottom, l.through(), sure.into()].join("\t"));
    }
    out
}

fn list(ui: &mut egui::Ui, l: &mut List, now: u64) -> Option<Act> {
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(crate::tl!("Clearance all round"));
        let gap = ui.add(egui::DragValue::new(&mut l.gap).range(0.0..=500.0).speed(1.0).max_decimals(0).suffix(" mm")).labelled_by(label.id);
        let label = ui.label(crate::tl!("Walls from"));
        ui.add(egui::DragValue::new(&mut l.thinnest).range(0.0..=1000.0).speed(5.0).max_decimals(0).suffix(" mm"))
            .labelled_by(label.id)
            .on_hover_text(crate::tl!("Thinner walls, such as partitions, are left out of the list"));
        if (gap.drag_stopped() || gap.lost_focus()) && gap.changed() || ui.button(crate::tl!("Search Again")).clicked() {
            act = Some(Act::Again);
        }
    });
    if l.stamp != now {
        ui.label(crate::tl!("The drawing has changed since."));
    }
    let shown: Vec<usize> = (0..l.lines.len()).filter(|i| l.lines.get(*i).is_some_and(|x| x.shown(l.thinnest))).collect();
    if shown.is_empty() {
        ui.label(crate::tl!("No duct, pipe or trunking goes through a wall or a slab."));
        return act;
    }
    let lines: Vec<&Line> = shown.iter().filter_map(|i| l.lines.get(*i)).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(crate::tf!("{n} holes", n = shown.len())).strong());
        if ui.button(crate::tl!("Copy the List")).on_hover_text(crate::tl!("To paste in a spreadsheet")).clicked() {
            ui.ctx().copy_text(table(&lines));
        }
    });
    let assumed = lines.iter().filter(|x| !x.certain).count();
    if assumed > 0 {
        ui.label(crate::tf!("{n} of them are at a height to check: their runs give no altitude; the one of their ducted unit was taken, or the usual one.", n = assumed));
    }
    ui.separator();
    let tall = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    let area = egui::ScrollArea::vertical().max_height((ui.available_height() - 64.0).max(120.0)).auto_shrink([false, false]);
    area.show_rows(ui, tall, shown.len(), |ui, rows| {
        for (i, x) in shown.get(rows).into_iter().flatten().filter_map(|i| Some((*i, l.lines.get(*i)?))) {
            let mark = if x.certain { "" } else { " ?" };
            let up = if x.slab { String::new() } else { format!("   {}{mark}", crate::tf!("bottom {n}", n = format!("{:.0}", x.bottom))) };
            let text = format!("{}   {}{up}   {}   {}", x.place(), x.size(), x.through(), x.storey());
            let button = egui::Button::selectable(l.chosen == Some(i), text).wrap_mode(egui::TextWrapMode::Truncate);
            if ui.add(button.min_size(egui::vec2(ui.available_width(), 0.0))).clicked() {
                act = Some(Act::Go(i));
            }
        }
    });
    if let Some(x) = l.chosen.and_then(|i| l.lines.get(i)) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for s in std::iter::once(&x.object).filter(|_| !x.slab).chain(x.runs.iter().take(4)) {
                if ui.button(crate::tf!("Open: {kind}", kind = kind(&s.kind))).clicked() {
                    act = Some(Act::Open(s.clone()));
                }
            }
        });
    }
    act
}
