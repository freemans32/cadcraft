//! A plane frame of bars that bend, by the stiffness method: for each case, the axial force, the bending and the shear at the two ends of each piece of bar,
//! the movement of the nodes and what the bearings give back.

use cadcraft_geom::Vec2;

/// A bar between two nodes. Lengths in m, `ea` in kN, `ei` in kN·m².
#[derive(Clone, Copy, Debug)]
pub(super) struct Beam {
    pub a: usize,
    pub b: usize,
    pub ea: f64,
    pub ei: f64,
    /// Whether each end turns freely on its node.
    pub hinge: (bool, bool),
    /// How many pieces it is cut in, to see its bending along it.
    pub cuts: usize,
}

/// The loads of a case: kN/m down and square to each bar (positive to its left as it runs), kN down and to the right on each node.
#[derive(Clone, Debug, Default)]
pub(super) struct Case {
    pub down: Vec<f64>,
    pub across: Vec<f64>,
    pub node_down: Vec<f64>,
    pub node_right: Vec<f64>,
}

/// The two ends of a piece of bar.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Ends {
    /// kN, positive when pulled.
    pub n: [f64; 2],
    /// kN·m, positive when its lower side is pulled for a bar that runs to the right.
    pub m: [f64; 2],
    pub v: [f64; 2],
}

#[derive(Clone, Debug, Default)]
pub(super) struct Solved {
    /// Each piece of bar, in the order of the bars.
    pub ends: Vec<Ends>,
    /// How far each node goes, m.
    pub moved: Vec<Vec2>,
    /// What each bearing gives back, kN: to the right and up.
    pub bearing: Vec<Vec2>,
}

struct Piece {
    a: usize,
    b: usize,
    k: [[f64; 6]; 6],
    turn: [[f64; 6]; 6],
    /// The forces that hold its ends still under its load, one row for each case.
    held: Vec<[f64; 6]>,
}

/// The bar of each piece, then the frame solved for every case. `bearings`: the nodes held up, and whether they are held sideways too. `None` when the frame
/// falls down.
pub(super) fn solve(nodes: &[Vec2], beams: &[Beam], bearings: &[(usize, bool)], cases: &[Case]) -> Option<(Vec<usize>, Vec<Solved>)> {
    let mut at: Vec<Vec2> = nodes.to_vec();
    let (mut owner, mut pieces) = (Vec::new(), Vec::new());
    for (i, beam) in beams.iter().enumerate() {
        let (from, to) = (*nodes.get(beam.a)?, *nodes.get(beam.b)?);
        let mut last = beam.a;
        for j in 1..=beam.cuts {
            let next = if j == beam.cuts {
                beam.b
            } else {
                at.push(from + (to - from) * (j as f64 / beam.cuts as f64));
                at.len() - 1
            };
            owner.push(i);
            pieces.push(piece(&at, (last, next), beam, (beam.hinge.0 && j == 1, beam.hinge.1 && j == beam.cuts), cases, i)?);
            last = next;
        }
    }
    // The nodes from left to right: the matrix stays narrow and is quickly solved.
    let mut order: Vec<usize> = (0..at.len()).collect();
    order.sort_by(|i, j| at[*i].x.total_cmp(&at[*j].x).then(at[*i].y.total_cmp(&at[*j].y)));
    let mut place = vec![0; at.len()];
    for (k, i) in order.iter().enumerate() {
        place[*i] = k * 3;
    }
    let band = pieces.iter().map(|p| place[p.a].abs_diff(place[p.b])).max()? + 3;
    let n = at.len() * 3;
    let mut stiff = vec![vec![0.0; n]; n];
    let mut force = vec![vec![0.0; n]; cases.len()];
    for p in &pieces {
        let spot = spots(place[p.a], place[p.b]);
        for i in 0..6 {
            for j in 0..6 {
                let mut x = 0.0;
                for g in 0..6 {
                    for h in 0..6 {
                        x += p.turn[g][i] * p.k[g][h] * p.turn[h][j];
                    }
                }
                stiff[spot[i]][spot[j]] += x;
            }
            for (f, held) in force.iter_mut().zip(&p.held) {
                f[spot[i]] += (0..6).map(|g| p.turn[g][i] * held[g]).sum::<f64>();
            }
        }
    }
    for (f, c) in force.iter_mut().zip(cases) {
        for i in 0..nodes.len() {
            f[place[i]] += c.node_right.get(i).copied().unwrap_or(0.0);
            f[place[i] + 1] -= c.node_down.get(i).copied().unwrap_or(0.0);
        }
    }
    let (whole, loads) = (stiff.clone(), force.clone());
    for (i, row) in stiff.iter_mut().enumerate() {
        // A node where every bar turns freely has nothing that keeps it from turning.
        if i % 3 == 2 && row[i] < 1e-9 {
            row[i] = 1.0;
        }
    }
    for (node, sideways) in bearings {
        let spot = *place.get(*node)?;
        for d in [Some(spot + 1), sideways.then_some(spot)].into_iter().flatten() {
            stiff.iter_mut().for_each(|r| r[d] = 0.0);
            stiff[d].iter_mut().for_each(|v| *v = 0.0);
            stiff[d][d] = 1.0;
            force.iter_mut().for_each(|f| f[d] = 0.0);
        }
    }
    for i in 0..n {
        let pivot = stiff[i][i];
        if !(pivot.is_finite() && pivot.abs() > 1e-9) {
            return None;
        }
        let end = n.min(i + band);
        let (done, rest) = stiff.split_at_mut(i + 1);
        for (r, row) in rest.iter_mut().enumerate().take(end - i - 1) {
            let t = row[i] / pivot;
            if t != 0.0 {
                for c in i..end {
                    row[c] -= t * done[i][c];
                }
                for f in &mut force {
                    f[i + 1 + r] -= t * f[i];
                }
            }
        }
    }
    let solved = force
        .iter()
        .enumerate()
        .map(|(c, f)| {
            let mut u = vec![0.0; n];
            for i in (0..n).rev() {
                let known: f64 = (i + 1..n.min(i + band)).map(|j| stiff[i][j] * u[j]).sum();
                u[i] = (f[i] - known) / stiff[i][i];
            }
            let ends = pieces
                .iter()
                .map(|p| {
                    let spot = spots(place[p.a], place[p.b]);
                    let own: [f64; 6] = std::array::from_fn(|r| (0..6).map(|j| p.turn[r][j] * u[spot[j]]).sum());
                    let q: [f64; 6] = std::array::from_fn(|r| (0..6).map(|j| p.k[r][j] * own[j]).sum::<f64>() - p.held[c][r]);
                    Ends { n: [-q[0], q[3]], m: [-q[2], q[5]], v: [q[1], -q[4]] }
                })
                .collect();
            let back = |d: usize| whole[d].iter().zip(&u).map(|(k, u)| k * u).sum::<f64>() - loads[c][d];
            Solved {
                ends,
                moved: place.iter().map(|k| Vec2::new(u[*k], u[*k + 1])).collect(),
                bearing: bearings.iter().map(|(i, _)| Vec2::new(back(place[*i]), back(place[*i] + 1))).collect(),
            }
        })
        .collect();
    Some((owner, solved))
}

fn spots(a: usize, b: usize) -> [usize; 6] {
    [a, a + 1, a + 2, b, b + 1, b + 2]
}

fn piece(at: &[Vec2], (a, b): (usize, usize), beam: &Beam, hinge: (bool, bool), cases: &[Case], owner: usize) -> Option<Piece> {
    let d = at[b] - at[a];
    let l = d.len();
    if !(l.is_finite() && l > 1e-6) {
        return None;
    }
    let (c, s) = (d.x / l, d.y / l);
    let (u, w, v, r) = (beam.ea / l, 12.0 * beam.ei / l.powi(3), 6.0 * beam.ei / (l * l), 2.0 * beam.ei / l);
    let mut k = [
        [u, 0.0, 0.0, -u, 0.0, 0.0],
        [0.0, w, v, 0.0, -w, v],
        [0.0, v, 2.0 * r, 0.0, -v, r],
        [-u, 0.0, 0.0, u, 0.0, 0.0],
        [0.0, -w, -v, 0.0, w, -v],
        [0.0, v, r, 0.0, -v, 2.0 * r],
    ];
    let get = |v: &[f64]| v.get(owner).copied().unwrap_or(0.0);
    let mut held: Vec<[f64; 6]> = cases
        .iter()
        .map(|case| {
            let (down, across) = (get(&case.down), get(&case.across));
            let (along, side) = (-down * s * l / 2.0, (across - down * c) * l / 2.0);
            [along, side, side * l / 6.0, along, side, -side * l / 6.0]
        })
        .collect();
    for (free, e) in [(hinge.0, 2), (hinge.1, 5)] {
        if !free {
            continue;
        }
        let (own, row) = (k[e][e], k[e]);
        for f in &mut held {
            let m = f[e];
            for (x, r) in f.iter_mut().zip(row) {
                *x -= r * m / own;
            }
            f[e] = 0.0;
        }
        for (i, r) in k.iter_mut().enumerate() {
            for (j, x) in r.iter_mut().enumerate() {
                *x = if i == e || j == e { 0.0 } else { *x - row[i] * row[j] / own };
            }
        }
    }
    let turn = [
        [c, s, 0.0, 0.0, 0.0, 0.0],
        [-s, c, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, c, s, 0.0],
        [0.0, 0.0, 0.0, -s, c, 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
    ];
    Some(Piece { a, b, k, turn, held })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beam_and_a_triangle_give_what_the_formulas_give() {
        // A beam of 6 m on two bearings, 2 kN/m: wL²/8 and 5wL⁴/384EI.
        let n = [Vec2::ZERO, Vec2::new(6.0, 0.0)];
        let beam = Beam { a: 0, b: 1, ea: 1e6, ei: 1e3, hinge: (false, false), cuts: 2 };
        let load = Case { down: vec![2.0], ..Default::default() };
        let (_, s) = solve(&n, &[beam], &[(0, true), (1, false)], &[load]).unwrap();
        assert!((s[0].ends[0].m[1] - 9.0).abs() < 1e-6, "{:?}", s[0].ends);
        assert!((s[0].moved[2].y + 5.0 * 2.0 * 6f64.powi(4) / 384e3).abs() < 1e-6);
        assert!((s[0].bearing[0].y - 6.0).abs() < 1e-6);
        // Two rafters at 45° and a tie, 10 kN on the top: 5 kN pulled in the tie, 5√2 pressed in each rafter.
        let n = [Vec2::ZERO, Vec2::new(3.0, 3.0), Vec2::new(6.0, 0.0)];
        let bar = |a, b| Beam { a, b, ea: 1e6, ei: 1.0, hinge: (true, true), cuts: 1 };
        let load = Case { node_down: vec![0.0, 10.0, 0.0], ..Default::default() };
        let (_, s) = solve(&n, &[bar(0, 1), bar(1, 2), bar(0, 2)], &[(0, true), (2, false)], &[load]).unwrap();
        let pull: Vec<f64> = s[0].ends.iter().map(|e| e.n[0]).collect();
        assert!((pull[0] + 50f64.sqrt()).abs() < 1e-6 && (pull[2] - 5.0).abs() < 1e-6, "{pull:?}");
    }

    #[test]
    fn a_frame_nothing_holds_gives_nothing() {
        let n = [Vec2::ZERO, Vec2::new(3.0, 0.0), Vec2::new(6.0, 0.0)];
        let bar = |a, b| Beam { a, b, ea: 1e6, ei: 1.0, hinge: (true, true), cuts: 1 };
        // Two bars in line, hinged in the middle: it folds.
        assert!(solve(&n, &[bar(0, 1), bar(1, 2)], &[(0, true), (2, true)], &[Case::default()]).is_none());
    }
}
