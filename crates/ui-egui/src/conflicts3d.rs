//! perso-3d (FORK-3D.md): the window of CONFLICTS3D: what goes through what in the building, by pairs of kinds. A click on a line takes the 3D view
//! there and shows both objects through what hides them.

use std::sync::{LazyLock, Mutex};

use cadcraft_engine::doc::Handle;
use cadcraft_geom::Vec3;
use egui::RichText;
use serde_json::{Value, json};

use crate::CadApp;

/// One line of the list.
#[derive(Clone)]
struct Line {
    a: Side,
    b: Side,
    at: Vec3,
    depth: f64,
    certain: bool,
}

#[derive(Clone)]
pub(crate) struct Side {
    pub kind: String,
    pub object: Handle,
    /// The reference of its storey and its name.
    pub storey: Option<(Handle, String)>,
}

impl Side {
    /// As the 3D view names it.
    pub fn key(&self) -> (Handle, Handle) {
        self.storey.as_ref().map_or((self.object, Handle(0)), |r| (r.0, self.object))
    }

    /// Selects it, in the drawing of its storey when it is in one.
    pub fn open(&self, app: &mut CadApp) {
        let Some((_, name)) = &self.storey else { return app.session.set_selection(vec![self.object]) };
        let place = app.session.doc().ok().and_then(|d| {
            let all = &d.block(name)?.entities;
            let i = all.iter().position(|x| x.handle == self.object)?;
            Some((i, all.iter().nth(i)?.kind.type_name()))
        });
        crate::element3d::open_storey(app, name, place);
    }
}

#[derive(Default)]
struct List {
    lines: Vec<Line>,
    /// The drawing the list was made from.
    stamp: u64,
    /// The pair of kinds shown, all of them for none.
    pair: Option<(String, String)>,
    known: bool,
    chosen: Option<usize>,
}

static LIST: LazyLock<Mutex<List>> = LazyLock::new(Mutex::default);

pub(crate) fn side(v: &Value) -> Option<Side> {
    let handle = |k: &str| v[k].as_str().and_then(Handle::parse_hex);
    Some(Side {
        kind: v["kind"].as_str()?.into(),
        object: handle("handle")?,
        storey: handle("storey").zip(v["storeyName"].as_str().map(String::from)),
    })
}

fn line(v: &Value) -> Option<Line> {
    let at: Vec<f64> = v["at"].as_array()?.iter().filter_map(Value::as_f64).collect();
    let [x, y, z] = at[..] else { return None };
    Some(Line { a: side(&v["a"])?, b: side(&v["b"])?, at: Vec3::new(x, y, z), depth: v["depth"].as_f64()?, certain: v["certain"] == true })
}

/// CONFLICTS3D from a menu or typed with nothing opens the window.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "conflicts3d" || !params.is_null() {
        return None;
    }
    Some(search(app).map(|()| {
        app.ui.dialog = Some("conflicts3d".into());
        Value::Null
    }))
}

fn search(app: &mut CadApp) -> Result<(), String> {
    let r = app.run("conflicts3d", json!({}))?;
    let stamp = app.session.doc().map_or(0, crate::view3d::fingerprint);
    if let Ok(mut l) = LIST.lock() {
        let known = l.known;
        *l = List { lines: r["conflicts"].as_array().into_iter().flatten().filter_map(line).collect(), stamp, known, ..List::default() };
    }
    crate::main3d::mark(app, None);
    Ok(())
}

/// The name of a kind, as the interface shows it.
pub(crate) fn kind(k: &str) -> &'static str {
    match k {
        "duct" => crate::tl!("Duct"),
        "pipe" => crate::tl!("Pipe"),
        "trunking" => crate::tl!("Trunking"),
        "unit" => crate::tl!("Equipment"),
        "beam" => crate::tl!("Beam"),
        "wall" => crate::tl!("Wall"),
        _ => crate::tl!("Column"),
    }
}

fn pair_of(l: &Line) -> (String, String) {
    let (a, b) = (l.a.kind.clone(), l.b.kind.clone());
    if a <= b { (a, b) } else { (b, a) }
}

/// What a click asked for.
enum Act {
    Go(usize),
    Open(Side),
    Again,
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut act = None;
    let now = app.session.doc().map_or(0, crate::view3d::fingerprint);
    let tool = crate::detach::Tool { key: "conflicts3d", title: crate::tl!("Conflicts in 3D").to_string(), size: egui::vec2(380.0, 460.0), raise: false, scroll: false };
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
                crate::main3d::mark(app, Some((l.at, [l.a.key(), l.b.key()])));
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

fn list(ui: &mut egui::Ui, l: &mut List, now: u64) -> Option<Act> {
    let mut act = None;
    let assumed = l.lines.iter().filter(|x| !x.certain).count();
    if l.stamp != now {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::tl!("The drawing has changed since."));
            if ui.button(crate::tl!("Search Again")).clicked() {
                act = Some(Act::Again);
            }
        });
    }
    if l.lines.is_empty() {
        ui.label(crate::tl!("No duct, pipe or trunking goes through another object."));
        return act;
    }
    ui.label(RichText::new(crate::tf!("{n} conflicts", n = l.lines.len())).strong());
    if assumed > 0 {
        ui.label(crate::tf!(
            "{n} of them stand on a height nobody gave: the usual one was taken. Give the runs their altitude to be sure.",
            n = assumed
        ));
        ui.checkbox(&mut l.known, crate::tl!("Only where the heights are known"));
    }
    let mut pairs: Vec<((String, String), usize)> = Vec::new();
    for p in l.lines.iter().filter(|x| x.certain || !l.known).map(pair_of) {
        match pairs.iter_mut().find(|x| x.0 == p) {
            Some(x) => x.1 += 1,
            None => pairs.push((p, 1)),
        }
    }
    let name = |(a, b): &(String, String)| format!("{} / {}", kind(a), kind(b));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut l.pair, None, crate::tl!("All"));
        for (p, n) in &pairs {
            ui.selectable_value(&mut l.pair, Some(p.clone()), format!("{} ({n})", name(p)));
        }
    });
    ui.separator();
    let shown: Vec<usize> = (0..l.lines.len())
        .filter(|i| l.lines.get(*i).is_some_and(|x| (x.certain || !l.known) && l.pair.as_ref().is_none_or(|p| *p == pair_of(x))))
        .collect();
    let foot = 64.0;
    let tall = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    egui::ScrollArea::vertical().max_height((ui.available_height() - foot).max(120.0)).auto_shrink([false, false]).show_rows(
        ui,
        tall,
        shown.len(),
        |ui, rows| {
            for (i, x) in shown.get(rows).into_iter().flatten().filter_map(|i| Some((*i, l.lines.get(*i)?))) {
                let storey = x.a.storey.as_ref().map(|s| s.1.as_str()).unwrap_or_default();
                let mark = if x.certain { "" } else { " ?" };
                let text = format!("{}   {:.0} mm{mark}   {storey}", name(&(x.a.kind.clone(), x.b.kind.clone())), x.depth);
                let r = ui.add(
                    egui::Button::selectable(l.chosen == Some(i), text)
                        .min_size(egui::vec2(ui.available_width(), 0.0))
                        .wrap_mode(egui::TextWrapMode::Truncate),
                );
                let r = if x.certain { r } else { r.on_hover_text(crate::tl!("? : a height was not given, the usual one was taken")) };
                if r.clicked() {
                    act = Some(Act::Go(i));
                }
            }
        },
    );
    if let Some(x) = l.chosen.and_then(|i| l.lines.get(i)) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for s in [&x.a, &x.b] {
                if ui.button(crate::tf!("Open: {kind}", kind = kind(&s.kind))).clicked() {
                    act = Some(Act::Open(s.clone()));
                }
            }
        });
    }
    act
}
