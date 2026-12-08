//! DUCTCONVERT: turns a layer of a drawing made elsewhere, where a round duct is two parallel
//! lines, into CADCraft ducts. The original lines stay.

use std::collections::{BTreeMap, HashMap, HashSet};

use cadcraft_doc::{AirDirection, EntityKind, HvacUnits};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::duct::{DuctLastUsed, add_run, duct_params};
use super::{CommandSpec, bad, bool_or, str_param};
use crate::{Result, Session};

/// Standard round duct diameters, mm.
const DIAMETERS: [f64; 18] =
    [80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 355.0, 400.0, 450.0, 500.0, 560.0, 630.0, 710.0, 800.0, 900.0, 1000.0, 1250.0];
/// Pairing compares every line with every other: a layer beyond this is refused.
const MAX_LINES: usize = 8000;
/// The drawing units offered: name, millimetres per unit, `INSUNITS`.
const UNITS: [(&str, f64, i64); 3] = [("mm", 1.0, 4), ("cm", 10.0, 5), ("m", 1000.0, 6)];

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new("ductconvert", "Convert to Ducts", run).menu(&["Draw", "HVAC", "Convert to Ducts"]).params(
        "{layer | layers: [name | {name, air?}] (whose pairs of parallel lines are round ducts; each layer is read on its own), air?: auto|supply|extract|fresh|exhaust, \
         unit?: auto|mm|cm|m (what the lines are drawn in), preview? (true: count only)} → {unit, runs: [{diameter (mm), count, length (m)}], \
         layers: [{name, ducts (null: too many lines to read)}], unrecognized, skipped, warnings: [{at, text, measured}], handles}",
    )]
}

#[derive(Clone, Copy)]
struct Seg {
    a: Vec2,
    b: Vec2,
}

#[derive(Clone, Copy)]
struct Run {
    d: f64,
    axis: Seg,
}

/// What a layer holds: its straight lines and the number of other objects on it.
struct Layer {
    name: String,
    air: Option<AirDirection>,
    lines: Vec<Seg>,
    skipped: usize,
}

/// Fills the layers from model space, and returns the diameter labels of the whole drawing (they
/// are usually on a layer of their own).
fn read(s: &Session, layers: &mut [Layer]) -> Result<Vec<(Vec2, f64)>> {
    let index: HashMap<String, usize> = layers.iter().enumerate().map(|(i, l)| (l.name.to_lowercase(), i)).collect();
    let mut labels = Vec::new();
    for e in s.doc()?.model.iter() {
        match &e.kind {
            EntityKind::Text(t) => labels.extend(diameter_in(&t.value).map(|d| (t.insert.xy(), d))),
            EntityKind::MText(t) => labels.extend(diameter_in(&t.contents).map(|d| (t.insert.xy(), d))),
            _ => {}
        }
        let Some(r) = index.get(&e.common.layer.to_lowercase()).and_then(|i| layers.get_mut(*i)) else { continue };
        match &e.kind {
            EntityKind::Line(l) => r.lines.push(Seg { a: l.a.xy(), b: l.b.xy() }),
            EntityKind::LwPolyline(p) => {
                let close = p.vertices.first().filter(|_| p.closed);
                for (u, v) in p.vertices.iter().zip(p.vertices.iter().skip(1).chain(close)) {
                    if u.bulge == 0.0 {
                        r.lines.push(Seg { a: u.p, b: v.p });
                    } else {
                        r.skipped += 1;
                    }
                }
            }
            EntityKind::Text(_) | EntityKind::MText(_) => {}
            _ => r.skipped += 1,
        }
    }
    for l in layers {
        l.lines.retain(|l| l.a.is_finite() && l.b.is_finite() && l.a.dist(l.b) > 0.0);
    }
    Ok(labels)
}

/// The diameter a label gives (`Ø315`, `DN 250`, `%%c160`).
fn diameter_in(text: &str) -> Option<f64> {
    ["Ø", "ø", "⌀", "%%c", "%%C", "DN"].iter().find_map(|mark| {
        let rest = text.split_once(mark)?.1.trim_start();
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|d| (50.0..=2000.0).contains(d))
    })
}

fn dir(s: Seg) -> Vec2 {
    (s.b - s.a) * (1.0 / s.a.dist(s.b))
}

fn cross(u: Vec2, v: Vec2) -> f64 {
    u.x * v.y - u.y * v.x
}

fn dot(u: Vec2, v: Vec2) -> f64 {
    u.x * v.x + u.y * v.y
}

/// Joins lines on one straight line separated by less than `gap`: the edge of a duct is open where
/// a branch leaves it.
fn merge(mut lines: Vec<Seg>, gap: f64) -> Vec<Seg> {
    lines.sort_by(|x, y| y.a.dist(y.b).total_cmp(&x.a.dist(x.b)));
    // Each straight line: an origin, a direction and the intervals drawn on it.
    let mut straights: Vec<(Vec2, Vec2, Vec<(f64, f64)>)> = Vec::new();
    for l in lines {
        let on = |o: Vec2, u: Vec2, p: Vec2| cross(u, p - o).abs() < gap * 1e-3;
        let span = |o: Vec2, u: Vec2| {
            let (t, v) = (dot(l.a - o, u), dot(l.b - o, u));
            (t.min(v), t.max(v))
        };
        match straights.iter_mut().find(|(o, u, _)| on(*o, *u, l.a) && on(*o, *u, l.b)) {
            Some((o, u, spans)) => spans.push(span(*o, *u)),
            None => straights.push((l.a, dir(l), vec![span(l.a, dir(l))])),
        }
    }
    let mut out = Vec::new();
    for (o, u, mut spans) in straights {
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (t0, t1) in spans {
            match joined.last_mut() {
                Some(last) if t0 - last.1 <= gap => last.1 = last.1.max(t1),
                _ => joined.push((t0, t1)),
            }
        }
        out.extend(joined.into_iter().map(|(t0, t1)| Seg { a: o + u * t0, b: o + u * t1 }));
    }
    out
}

/// Two parallel lines a standard diameter apart are a duct: its runs (their axes) and the number of
/// lines left alone. `mm` is millimetres per drawing unit.
fn pair(lines: &[Seg], mm: f64) -> (Vec<Run>, usize) {
    // (share of the shorter line covered, covered length, the two lines, the run)
    let mut found = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let (u, len) = (dir(*l), l.a.dist(l.b));
        for (j, m) in lines.iter().enumerate().skip(i + 1) {
            if cross(u, dir(*m)).abs() > 0.01 {
                continue;
            }
            let apart = cross(u, m.a - l.a);
            let measured = apart.abs() * mm;
            let Some(d) = DIAMETERS.into_iter().find(|d| (d - measured).abs() <= (d * 0.02).max(2.0)) else { continue };
            let (t, v) = (dot(m.a - l.a, u), dot(m.b - l.a, u));
            let (t0, t1) = (t.min(v).max(0.0), t.max(v).min(len));
            // Shorter than it is wide: the folds of a flexible duct or a fitting, not a run.
            if t1 - t0 <= apart.abs() {
                continue;
            }
            let half = Vec2::new(-u.y, u.x) * (apart / 2.0);
            let share = ((t1 - t0) / len.min(m.a.dist(m.b)) * 1000.0).round();
            found.push((share, t1 - t0, i, j, Run { d, axis: Seg { a: l.a + u * t0 + half, b: l.a + u * t1 + half } }));
        }
    }
    found.sort_by(|x, y| y.0.total_cmp(&x.0).then(y.1.total_cmp(&x.1)));
    let mut used = HashSet::new();
    let mut runs = Vec::new();
    for (_, _, i, j, run) in found {
        if !used.contains(&i) && !used.contains(&j) {
            used.extend([i, j]);
            runs.push(run);
        }
    }
    (runs, lines.len().saturating_sub(used.len()))
}

/// Where the straight lines of two axes cross, and how far along `p` that is (0 at `a`, 1 at `b`).
/// `None` when their angle has a sine under `min_sine`.
fn meet(p: Seg, q: Seg, min_sine: f64) -> Option<(Vec2, f64)> {
    let (r, s) = (p.b - p.a, q.b - q.a);
    let den = cross(r, s);
    if den.abs() <= min_sine * p.a.dist(p.b) * q.a.dist(q.b) {
        return None;
    }
    let t = cross(q.a - p.a, s) / den;
    Some((p.a + r * t, t))
}

/// The end of `s` nearer to `p`.
fn near_end(s: &mut Seg, p: Vec2) -> &mut Vec2 {
    if s.a.dist(p) <= s.b.dist(p) { &mut s.a } else { &mut s.b }
}

/// Makes the runs a network: two neighbouring axes are carried to their crossing (an elbow), and a
/// branch stopping at the side of a run reaches its axis, which is cut there (a tee).
fn connect(runs: &mut Vec<Run>, mm: f64) {
    let mut rest: &mut [Run] = runs;
    while let Some((g, tail)) = rest.split_first_mut() {
        for h in tail.iter_mut() {
            let Some((p, _)) = meet(g.axis, h.axis, 1e-6) else { continue };
            let reach = 2.0 * g.d.max(h.d) / mm;
            let (u, v) = (near_end(&mut g.axis, p), near_end(&mut h.axis, p));
            if u.dist(p) <= reach && v.dist(p) <= reach {
                (*u, *v) = (p, p);
            }
        }
        rest = tail;
    }
    let branches = runs.len();
    for h in 0..branches {
        for first in [true, false] {
            let Some(branch) = runs.get(h).copied() else { continue };
            let (end, other) = if first { (branch.axis.a, branch.axis.b) } else { (branch.axis.b, branch.axis.a) };
            let tee = runs.iter().enumerate().filter(|(g, _)| *g != h).find_map(|(g, trunk)| {
                let (p, t) = meet(trunk.axis, Seg { a: other, b: end }, 0.3)?;
                let gap = end.dist(p);
                (t > 0.01 && t < 0.99 && gap > 1.0 / mm && gap <= 0.75 * trunk.d / mm + 1.0 / mm).then_some((g, p, *trunk))
            });
            let Some((g, p, trunk)) = tee else { continue };
            if let Some(b) = runs.get_mut(h) {
                if first {
                    b.axis.a = p;
                } else {
                    b.axis.b = p;
                }
            }
            if let Some(t) = runs.get_mut(g) {
                t.axis.b = p;
                runs.push(Run { d: trunk.d, axis: Seg { a: p, b: trunk.axis.b } });
            }
        }
    }
}

/// The labels that disagree with the diameter measured beside them (within 1.5 m).
fn disagreements(runs: &[Run], labels: &[(Vec2, f64)], mm: f64) -> Vec<Value> {
    let distance = |run: &Run, p: Vec2| {
        let r = run.axis.b - run.axis.a;
        let t = (dot(p - run.axis.a, r) / dot(r, r).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
        p.dist(run.axis.a + r * t)
    };
    labels
        .iter()
        .filter_map(|(p, d)| {
            let run = runs.iter().min_by(|x, y| distance(x, *p).total_cmp(&distance(y, *p)))?;
            (distance(run, *p) <= 1500.0 / mm && run.d != *d)
                .then(|| json!({ "at": [p.x, p.y], "text": d.round() as i64, "measured": run.d.round() as i64 }))
        })
        .collect()
}

fn detect(lines: &[Seg], mm: f64) -> (Vec<Run>, usize) {
    let (mut runs, alone) = pair(&merge(lines.to_vec(), 300.0 / mm), mm);
    connect(&mut runs, mm);
    (runs, alone)
}

/// The layers asked for, each with its air direction.
fn asked_layers(p: &Value) -> Result<Vec<Layer>> {
    const CMD: &str = "ductconvert";
    let air = super::duct::duct_air_param(CMD, p)?.unwrap_or(None);
    let layer = |name: &str, air| Layer { name: name.to_string(), air, lines: Vec::new(), skipped: 0 };
    let mut out = Vec::new();
    if let Some(list) = p.get("layers").and_then(Value::as_array) {
        for item in list {
            let name = item.as_str().or_else(|| str_param(item, "name")).ok_or_else(|| bad(CMD, "each of `layers` is a name or {name, air?}"))?;
            out.push(layer(name, super::duct::duct_air_param(CMD, item)?.unwrap_or(air)));
        }
    } else if let Some(name) = str_param(p, "layer") {
        out.push(layer(name, air));
    }
    // A layer named twice would be drawn twice.
    let mut seen = HashSet::new();
    out.retain(|l| !l.name.is_empty() && seen.insert(l.name.to_lowercase()));
    if out.is_empty() {
        return Err(bad(CMD, "`layer` or `layers` is required"));
    }
    Ok(out)
}

/// The runs of each layer in unit `mm` (`None`: too many lines), and the lines left alone.
fn detect_all(layers: &[Layer], mm: f64) -> (Vec<Option<Vec<Run>>>, usize) {
    let mut alone = 0;
    let runs = layers
        .iter()
        .map(|l| {
            (l.lines.len() <= MAX_LINES).then(|| {
                let (runs, left) = detect(&l.lines, mm);
                alone += left;
                runs
            })
        })
        .collect();
    (runs, alone)
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "ductconvert";
    let mut layers = asked_layers(p)?;
    let asked = str_param(p, "unit").unwrap_or("auto");
    let preview = bool_or(p, "preview", false);
    let labels = read(s, &mut layers)?;
    if let Some(l) = layers.iter().find(|l| !preview && l.lines.len() > MAX_LINES) {
        return Err(bad(CMD, format!("layer `{}` has more than {MAX_LINES} lines", l.name)));
    }
    // Auto: the drawing's own unit, unless another finds more ducts (exports often declare a wrong one).
    let declared = HvacUnits::of(s.doc()?).mm_per_unit;
    let mut choices: Vec<_> = UNITS.into_iter().filter(|u| asked == "auto" || u.0 == asked).collect();
    choices.sort_by_key(|u| u.1 != declared);
    let found = |runs: &[Option<Vec<Run>>]| runs.iter().flatten().map(Vec::len).sum::<usize>();
    let mut best: Option<((&str, f64, i64), Vec<Option<Vec<Run>>>, usize)> = None;
    for unit in choices {
        let (runs, alone) = detect_all(&layers, unit.1);
        if best.as_ref().is_none_or(|b| found(&runs) > found(&b.1)) {
            best = Some((unit, runs, alone));
        }
    }
    let Some(((unit, mm, insunits), per_layer, alone)) = best else { return Err(bad(CMD, "`unit` is auto, mm, cm or m")) };
    let all: Vec<Run> = per_layer.iter().flatten().flatten().copied().collect();

    // Diameter (mm, whole) → number of runs and length in metres.
    let mut totals: BTreeMap<i64, (usize, f64)> = BTreeMap::new();
    for r in &all {
        let t = totals.entry(r.d.round() as i64).or_default();
        *t = (t.0 + 1, t.1 + r.axis.a.dist(r.axis.b) * mm / 1000.0);
    }
    let mut handles = Vec::new();
    if !preview && !all.is_empty() {
        // The rest of the HVAC tools reads the unit of the drawing: it must be the real one.
        if mm != declared {
            s.doc_mut()?.header.set_i64("INSUNITS", insunits);
        }
        for (layer, runs) in layers.iter().zip(&per_layer) {
            let last = DuctLastUsed { air: layer.air, ..Default::default() };
            let mut params = duct_params(s, &last, 100.0)?;
            params.imposed = true;
            for r in runs.iter().flatten() {
                params.diameter_mm = r.d;
                handles.push(add_run(s, &params, r.axis.a, r.axis.b)?.hex());
            }
        }
    }
    Ok(json!({
        "unit": unit,
        "runs": totals.iter().map(|(d, (n, m))| json!({ "diameter": d, "count": n, "length": m })).collect::<Vec<_>>(),
        "layers": layers.iter().zip(&per_layer).map(|(l, r)| json!({ "name": l.name, "ducts": r.as_ref().map(Vec::len) })).collect::<Vec<_>>(),
        "unrecognized": alone,
        "skipped": layers.iter().map(|l| l.skipped).sum::<usize>(),
        "warnings": disagreements(&all, &labels, mm),
        "handles": handles,
    }))
}
