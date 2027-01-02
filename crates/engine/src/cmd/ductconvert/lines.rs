//! The lines of a duct converted: put end to end, paired into runs with a width, joined at their corners.

use super::{DIAMETERS, MAX_LINES, PIPES, Run, Seg};
use cadcraft_geom::Vec2;
use std::collections::BTreeMap;
use std::collections::HashMap;

pub(super) fn distance(axis: Seg, p: Vec2) -> f64 {
    let r = axis.b - axis.a;
    let t = (dot(p - axis.a, r) / dot(r, r).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    p.dist(axis.a + r * t)
}

pub(super) fn dir(s: Seg) -> Vec2 {
    (s.b - s.a) * (1.0 / s.a.dist(s.b))
}

pub(super) fn cross(u: Vec2, v: Vec2) -> f64 {
    u.x * v.y - u.y * v.x
}

pub(super) fn dot(u: Vec2, v: Vec2) -> f64 {
    u.x * v.x + u.y * v.y
}

/// Joins lines on one straight line separated by less than `gap`: the edge of a duct is open where
/// a branch leaves it.
pub(super) fn merge(mut lines: Vec<Seg>, gap: f64) -> Vec<Seg> {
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

/// Two parallel lines a duct's width apart are a duct: its runs (their axes) and the lines left alone. A round duct is a standard diameter wide, a rectangular one 100 to 1500 mm.
/// `mm` is millimetres per drawing unit.
pub(super) fn pair(lines: &[Seg], mm: f64, round: bool) -> (Vec<Run>, Vec<Seg>) {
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
            let width = if round {
                DIAMETERS.into_iter().find(|d| (d - measured).abs() <= (d * 0.02).max(2.0))
            } else {
                (99.0..=1501.0).contains(&measured).then(|| (measured / 5.0).round() * 5.0)
            };
            let Some(d) = width else { continue };
            let (t, v) = (dot(m.a - l.a, u), dot(m.b - l.a, u));
            let (t0, t1) = (t.min(v).max(0.0), t.max(v).min(len));
            // Shorter than it is wide: the folds of a flexible duct or a fitting, not a run.
            // A rectangular section has no standard width: a short piece is the fold of a fitting, not a run.
            let standard = DIAMETERS.iter().any(|d| (d - measured).abs() <= (d * 0.02).max(2.0));
            if t1 - t0 <= apart.abs() * if standard { 1.0 } else { 2.0 } {
                continue;
            }
            // Another parallel line between the two, over most of their length: the two are not one duct.
            // One right in the middle is the axis some exports draw: it is no obstacle.
            let side_of = |k: usize, n: &Seg| -> Option<(f64, f64)> {
                if k == i || k == j || cross(u, dir(*n)).abs() > 0.01 {
                    return None;
                }
                let (p, q) = (dot(n.a - l.a, u), dot(n.b - l.a, u));
                Some((cross(u, n.a - l.a), (p.max(q).min(t1) - p.min(q).max(t0)).max(0.0)))
            };
            let mid_tol = (apart.abs() * 0.08).max(2.0 / mm);
            let between = lines.iter().enumerate().any(|(k, n)| {
                let Some((off, covered)) = side_of(k, n) else { return false };
                let inside = off * apart > 0.0 && off.abs() > 1.0 / mm && off.abs() < apart.abs() - 1.0 / mm;
                inside && (off.abs() - apart.abs() / 2.0).abs() > mid_tol && covered >= 0.5 * (t1 - t0)
            });
            // One of the two is the axis of a wider duct: its other edge is as far beyond it as the first is before it.
            let axis_of_wider = lines.iter().enumerate().any(|(k, n)| {
                let Some((off, covered)) = side_of(k, n) else { return false };
                let beyond = off * apart > 0.0 && (off.abs() - 2.0 * apart.abs()).abs() <= mid_tol * 2.0;
                let behind = off * apart < 0.0 && (off.abs() - apart.abs()).abs() <= mid_tol * 2.0;
                (beyond || behind) && covered >= 0.5 * (t1 - t0)
            });
            if between || axis_of_wider {
                continue;
            }
            let half = Vec2::new(-u.y, u.x) * (apart / 2.0);
            let share = ((t1 - t0) / len.min(m.a.dist(m.b)) * 1000.0).round();
            found.push((share, t1 - t0, i, j, Run { d, axis: Seg { a: l.a + u * t0 + half, b: l.a + u * t1 + half } }));
        }
    }
    // A rectangular duct has any width: of two partners, the nearer is the other edge.
    found.sort_by(|x, y| {
        let nearer = if round { std::cmp::Ordering::Equal } else { x.4.d.total_cmp(&y.4.d) };
        y.0.total_cmp(&x.0).then(nearer).then(y.1.total_cmp(&x.1))
    });
    let mut used: HashMap<usize, Vec<Run>> = HashMap::new();
    let mut runs = Vec::new();
    for (_, _, i, j, run) in found {
        // One long edge can face the other edge drawn in several pieces: the runs are then in line, of one width, and apart.
        let goes_on = |k: &Run| {
            let (u, len) = (dir(k.axis), k.axis.a.dist(k.axis.b));
            let (s, t) = (dot(run.axis.a - k.axis.a, u), dot(run.axis.b - k.axis.a, u));
            k.d == run.d && cross(u, run.axis.a - k.axis.a).abs() <= 2.0 / mm && (s.max(t) <= 1.0 / mm || s.min(t) >= len - 1.0 / mm)
        };
        if [i, j].iter().all(|l| used.get(l).is_none_or(|before| before.iter().all(goes_on))) {
            for l in [i, j] {
                used.entry(l).or_default().push(run);
            }
            runs.push(run);
        }
    }
    (runs, lines.iter().enumerate().filter(|(i, _)| !used.contains_key(i)).map(|(_, l)| *l).collect())
}

/// A pipe is drawn as one line: pieces under 100 mm are symbols; where both tubes of a link are
/// drawn, side by side within 150 mm, the longer stands for the link.
pub(super) fn single_lines(lines: &[Seg], mm: f64, link: bool) -> Vec<Run> {
    let mut lines: Vec<Seg> = merge(lines.to_vec(), 50.0 / mm).into_iter().filter(|l| l.a.dist(l.b) >= 100.0 / mm).collect();
    lines.sort_by(|x, y| y.a.dist(y.b).total_cmp(&x.a.dist(x.b)));
    let mut runs: Vec<Run> = Vec::new();
    for l in lines {
        let twin = link
            && runs.iter().any(|k| {
                let u = dir(k.axis);
                cross(u, dir(l)).abs() < 0.02 && cross(u, l.a - k.axis.a).abs() <= 150.0 / mm && distance(k.axis, (l.a + l.b) * 0.5) <= 160.0 / mm
            });
        if !twin {
            runs.push(Run { d: 50.0, axis: l });
        }
    }
    runs
}

/// Where the straight lines of two axes cross, and how far along `p` that is (0 at `a`, 1 at `b`).
/// `None` when their angle has a sine under `min_sine`.
pub(super) fn meet(p: Seg, q: Seg, min_sine: f64) -> Option<(Vec2, f64)> {
    let (r, s) = (p.b - p.a, q.b - q.a);
    let den = cross(r, s);
    if den.abs() <= min_sine * p.a.dist(p.b) * q.a.dist(q.b) {
        return None;
    }
    let t = cross(q.a - p.a, s) / den;
    Some((p.a + r * t, t))
}

/// The end of `s` nearer to `p`.
pub(super) fn near_end(s: &mut Seg, p: Vec2) -> &mut Vec2 {
    if s.a.dist(p) <= s.b.dist(p) { &mut s.a } else { &mut s.b }
}

/// Whether `trunk` goes on past `p`, where the axis of `branch` meets it, by more than the corner of an elbow, `branch` stopping at its side:
/// a branch near the end of a duct, whose end stays.
fn goes_past(trunk: &Run, branch: &Run, p: Vec2, mm: f64) -> bool {
    let past = trunk.axis.a.dist(p).min(trunk.axis.b.dist(p));
    let side = branch.axis.a.dist(p).min(branch.axis.b.dist(p));
    distance(trunk.axis, p) < 1.0 / mm && past * mm > branch.d / 2.0 + 50.0 && side * mm <= 0.75 * trunk.d + 1.0
}

/// Makes the runs a network: two neighbouring axes are carried to their crossing (an elbow), and a
/// branch stopping at the side of a run reaches its axis, which is cut there (a tee).
pub(super) fn connect(runs: &mut Vec<Run>, mm: f64, locked: &[[bool; 2]]) {
    let mut rest: &mut [Run] = runs;
    let mut first = 0;
    while let Some((g, tail)) = rest.split_first_mut() {
        for (k, h) in tail.iter_mut().enumerate() {
            let Some((p, _)) = meet(g.axis, h.axis, 1e-6) else { continue };
            let reach = 3.0 * g.d.max(h.d) / mm;
            let end = |s: &Seg| usize::from(s.a.dist(p) > s.b.dist(p));
            // The end of a run that meets a run of another size in line is where the reducer goes: a branch near it does not take it.
            let held = |i: usize, e: usize| locked.get(i).is_some_and(|l| l[e]);
            let (hg, hh) = (held(first, end(&g.axis)), held(first + 1 + k, end(&h.axis)));
            if goes_past(g, h, p, mm) || goes_past(h, g, p, mm) {
                continue;
            }
            let (u, v) = (near_end(&mut g.axis, p), near_end(&mut h.axis, p));
            if u.dist(p) <= reach && v.dist(p) <= reach && !(hg && hh) {
                if !hg {
                    *u = p;
                }
                if !hh {
                    *v = p;
                }
            }
        }
        rest = tail;
        first += 1;
    }
    let branches = runs.len();
    for h in 0..branches {
        for first in [true, false] {
            let Some(branch) = runs.get(h).copied() else { continue };
            let (end, other) = if first { (branch.axis.a, branch.axis.b) } else { (branch.axis.b, branch.axis.a) };
            let tee = runs.iter().enumerate().filter(|(g, _)| *g != h).find_map(|(g, trunk)| {
                let (p, t) = meet(trunk.axis, Seg { a: other, b: end }, 0.3)?;
                let gap = end.dist(p);
                ((t > 0.01 && t < 0.99 || goes_past(trunk, &branch, p, mm)) && gap <= 0.75 * trunk.d / mm + 1.0 / mm).then_some((g, p, *trunk))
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

/// The ends of runs that face a run in line of another width, within the reach of a transition: `[start, end]` of each run.
pub(super) fn transition_ends(runs: &[Run], mm: f64) -> Vec<[bool; 2]> {
    let mut out = vec![[false; 2]; runs.len()];
    for (i, g) in runs.iter().enumerate() {
        for (j, h) in runs.iter().enumerate().skip(i + 1) {
            let u = dir(g.axis);
            if g.d == h.d || cross(u, dir(h.axis)).abs() > 0.01 || cross(u, h.axis.a - g.axis.a).abs() > 20.0 / mm {
                continue;
            }
            let facing = |s: Seg, p: Vec2| usize::from(s.a.dist(p) > s.b.dist(p));
            let end = |s: Seg, e: usize| if e == 0 { s.a } else { s.b };
            let ea = facing(g.axis, (h.axis.a + h.axis.b) * 0.5);
            let eb = facing(h.axis, end(g.axis, ea));
            if end(g.axis, ea).dist(end(h.axis, eb)) <= 3.0 * g.d.max(h.d) / mm {
                out[i][ea] = true;
                out[j][eb] = true;
            }
        }
    }
    out
}

/// Two runs in line, of other widths, with the gap of a transition between them, meet at its
/// middle: CADCraft draws the reducer there.
pub(super) fn close_transitions(runs: &mut [Run], mm: f64) {
    let mut rest = runs;
    while let Some((g, tail)) = rest.split_first_mut() {
        for h in tail.iter_mut() {
            let u = dir(g.axis);
            if g.d == h.d || cross(u, dir(h.axis)).abs() > 0.01 || cross(u, h.axis.a - g.axis.a).abs() > 20.0 / mm {
                continue;
            }
            let reach = 3.0 * g.d.max(h.d) / mm;
            let p = near_end(&mut g.axis, (h.axis.a + h.axis.b) * 0.5);
            let q = near_end(&mut h.axis, *p);
            if p.dist(*q) <= reach {
                // The cone of the reducer starts where the wide run ends and lies along the narrow one: the narrow run keeps its own end
                // and the wide one stops a cone's length from it (the middle if the gap is shorter than the cone).
                let (wide, narrow) = if g.d > h.d { (*p, *q) } else { (*q, *p) };
                let cone = (g.d - h.d).abs() / 2.0 / 15f64.to_radians().tan() / mm;
                let gap = wide.dist(narrow);
                let meet = if gap > cone { narrow + (wide - narrow) * (cone / gap) } else { (*p + *q) * 0.5 };
                (*p, *q) = (meet, meet);
            }
        }
        rest = tail;
    }
}

/// A run of one width meeting an in-line run of another at the point where a branch arrives (a tee on the change of size): the reducer is drawn past the tee,
/// as a drawer would, so both runs move there. A short piece of the wide run, 0.7 of its width, goes from the tee to the reducer; the narrow run starts there.
pub(super) fn lift_reducers(runs: &mut Vec<Run>, mm: f64) {
    let mut added = Vec::new();
    for i in 0..runs.len() {
        for j in 0..runs.len() {
            let (wide, narrow) = (runs[i], runs[j]);
            if i == j || wide.d <= narrow.d || cross(dir(wide.axis), dir(narrow.axis)).abs() > 0.01 {
                continue;
            }
            let (w_end, n_end) = (*near_end(&mut runs[i].axis, narrow.axis.a), *near_end(&mut runs[j].axis, wide.axis.a));
            let (w_end, n_end) = if w_end.dist(n_end) <= 2.0 / mm { (w_end, n_end) } else { continue };
            let branch = runs.iter().enumerate().any(|(k, r)| {
                k != i
                    && k != j
                    && (r.axis.a.dist(w_end) <= 2.0 / mm || r.axis.b.dist(w_end) <= 2.0 / mm)
                    && cross(dir(r.axis), dir(wide.axis)).abs() > 0.5
            });
            let far = if narrow.axis.a.dist(n_end) < narrow.axis.b.dist(n_end) { narrow.axis.b } else { narrow.axis.a };
            let shift = 0.7 * wide.d / mm;
            let room = far.dist(n_end);
            if !branch || room < shift + 300.0 / mm {
                continue;
            }
            let meet = n_end + (far - n_end) * (shift / room);
            // The wide run stops at the tee; a short piece of it goes on to the reducer.
            added.push(Run { d: wide.d, axis: Seg { a: w_end, b: meet } });
            *near_end(&mut runs[j].axis, n_end) = meet;
        }
    }
    runs.extend(added);
}

/// The runs of the lines of a layer, and the lines left alone. Lines too far from each other to be one duct are looked at apart: the storeys of
/// a building drawn side by side cost each its own size, not that of all.
pub(super) fn detect(lines: &[Seg], mm: f64, kind: &str) -> (Vec<Run>, Vec<Seg>) {
    let (mut runs, mut left) = (Vec::new(), Vec::new());
    for near in clusters(lines, mm) {
        let (r, l) = detect_near(&near, mm, kind);
        runs.extend(r);
        left.extend(l);
    }
    (runs, left)
}

/// The lines in groups at least 3 m apart: the two edges of a duct are at most 1.5 m from each other, and its axis can be drawn between them.
pub(super) fn clusters(lines: &[Seg], mm: f64) -> Vec<Vec<Seg>> {
    let cell = 3100.0 / mm;
    let span = |a: f64, b: f64| ((a.min(b) / cell).floor() as i64, (a.max(b) / cell).floor() as i64);
    // A plan with a line across a thousand cells is one group.
    let wide = |l: &Seg| {
        let ((x0, x1), (y0, y1)) = (span(l.a.x, l.b.x), span(l.a.y, l.b.y));
        x1.saturating_sub(x0).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1)) > 1000
    };
    if lines.len() < 200 || lines.iter().any(wide) {
        return vec![lines.to_vec()];
    }
    // The cells the box of each line covers; cells side by side are one group.
    let mut group: HashMap<(i64, i64), Option<usize>> = HashMap::new();
    for l in lines {
        let ((x0, x1), (y0, y1)) = (span(l.a.x, l.b.x), span(l.a.y, l.b.y));
        group.extend((x0..=x1).flat_map(|x| (y0..=y1).map(move |y| ((x, y), None))));
    }
    let mut out: Vec<Vec<Seg>> = Vec::new();
    for l in lines {
        let start = (span(l.a.x, l.b.x).0, span(l.a.y, l.b.y).0);
        let mut todo = vec![start];
        while let Some((x, y)) = todo.pop() {
            if let Some(g @ None) = group.get_mut(&(x, y)) {
                *g = Some(out.len());
                todo.extend((x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))));
            }
        }
        let at = group.get(&start).copied().flatten().unwrap_or(0);
        if at >= out.len() {
            out.push(Vec::new());
        }
        if let Some(g) = out.get_mut(at) {
            g.push(*l);
        }
    }
    out
}

/// Whether a group of the lines of a layer is too big to be looked at.
pub(super) fn too_many(lines: &[Seg], mm: f64) -> bool {
    lines.len() > MAX_LINES && clusters(lines, mm).iter().any(|c| c.len() > MAX_LINES)
}

pub(super) fn detect_near(lines: &[Seg], mm: f64, kind: &str) -> (Vec<Run>, Vec<Seg>) {
    if PIPES.contains(&kind) {
        let mut runs = single_lines(lines, mm, kind.starts_with("refrigerantPair") || kind.starts_with("refrigerantTriple"));
        connect(&mut runs, mm, &[]);
        return (runs, Vec::new());
    }
    let (mut runs, alone) = pair(&merge(lines.to_vec(), 300.0 / mm), mm, kind == "round");
    // A round duct is as wide as a standard diameter: its width is that diameter, not the width rounded to 5.
    for r in &mut runs {
        if let Some(d) = DIAMETERS.iter().find(|d| (**d - r.d).abs() <= 2.0) {
            r.d = *d;
        }
    }
    let locked = transition_ends(&runs, mm);
    connect(&mut runs, mm, &locked);
    close_transitions(&mut runs, mm);
    lift_reducers(&mut runs, mm);
    runs.retain(|r| r.axis.a.dist(r.axis.b) * mm >= 50.0);
    (runs, alone)
}

/// Whether the line from `a` to `b` lies along one of the runs drawn (`done`: axis and width, mm), within 20 mm of its edges.
pub(super) fn in_footprint(done: impl IntoIterator<Item = (Seg, f64)>, mm: f64, a: Vec2, b: Vec2) -> bool {
    done.into_iter().any(|(axis, d)| {
        let reach = (d / 2.0 + 20.0) / mm;
        distance(axis, a) <= reach && distance(axis, b) <= reach
    })
}

/// The flexible ducts drawn as bellows: clusters of short lines joined end to end (the folds), long and narrow, not on a run already found. Each
/// becomes a round run along its middle, as wide as it is drawn.
pub(super) fn bellows(lines: &[Seg], runs: &[Run], mm: f64) -> Vec<Run> {
    let short: Vec<&Seg> = lines.iter().filter(|l| l.a.dist(l.b) * mm <= 250.0).collect();
    let tol = 15.0 / mm;
    let cell = |p: Vec2| ((p.x / tol).floor() as i64, (p.y / tol).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, l) in short.iter().enumerate() {
        for p in [l.a, l.b] {
            grid.entry(cell(p)).or_default().push(i);
        }
    }
    let mut parent: Vec<usize> = (0..short.len()).collect();
    pub(super) fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, l) in short.iter().enumerate() {
        for p in [l.a, l.b] {
            let (cx, cy) = cell(p);
            for k in (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))) {
                for &j in grid.get(&k).into_iter().flatten() {
                    if j != i && (short[j].a.dist(p) <= tol || short[j].b.dist(p) <= tol) {
                        let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                        parent[a] = b;
                    }
                }
            }
        }
    }
    // Sorted, so the objects are made in the same order at every run.
    let mut groups: BTreeMap<usize, Vec<Vec2>> = BTreeMap::new();
    for (i, l) in short.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().extend([l.a, l.b]);
    }
    let mut found = Vec::new();
    for pts in groups.values().filter(|p| p.len() >= 20) {
        let n = pts.len() as f64;
        let mean = pts.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + *p) * (1.0 / n);
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for p in pts {
            let q = *p - mean;
            sxx += q.x * q.x;
            syy += q.y * q.y;
            sxy += q.x * q.y;
        }
        let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let (u, v) = (Vec2::new(angle.cos(), angle.sin()), Vec2::new(-angle.sin(), angle.cos()));
        let span = |w: Vec2| pts.iter().map(|p| dot(*p - mean, w)).fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        let ((t0, t1), (s0, s1)) = (span(u), span(v));
        let (long, wide) = ((t1 - t0) * mm, (s1 - s0) * mm);
        if long < 300.0 || long < 2.5 * wide || !(80.0..=520.0).contains(&wide) {
            continue;
        }
        let Some(d) = DIAMETERS.into_iter().min_by(|a, b| (a - wide).abs().total_cmp(&(b - wide).abs())) else { continue };
        let mid = mean + v * ((s0 + s1) / 2.0);
        let axis = Seg { a: mid + u * t0, b: mid + u * t1 };
        if runs.iter().any(|r| distance(r.axis, (axis.a + axis.b) * 0.5) <= r.d / mm / 2.0) {
            continue;
        }
        found.push(Run { d, axis });
    }
    found
}
