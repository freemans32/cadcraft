//! What a floor on the ground, or over a crawl space or an unheated basement, really loses: the ground keeps it from the outdoor
//! temperature, the more so the larger the building. Method 3CL-DPE 2021 (order of 31 March 2021, annex 1), § 3.2.2: Ue in place of the U of the
//! floor itself (Upb), by 2S/P (S the area of the floor, P its edge along the outside and unheated rooms).

use serde::{Deserialize, Serialize};

/// What the lowest floor stands over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FloorOver {
    /// The outside or an open space: the floor loses as an outer wall does.
    #[default]
    Outside,
    CrawlSpace,
    Ground,
}

/// The values of 2S/P the tables are given for, m.
const RATIOS: [f64; 13] = [3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0];

/// Ue by 2S/P (rows, [`RATIOS`]) and Upb (columns, falling).
struct Table<const N: usize> {
    upb: [f64; N],
    ue: [[f64; N]; 13],
}

/// Over a crawl space or an unheated basement.
const CRAWL: Table<8> = Table {
    upb: [3.33, 1.43, 0.83, 0.45, 0.41, 0.37, 0.34, 0.31],
    ue: [
        [0.45, 0.42, 0.39, 0.36, 0.33, 0.3, 0.28, 0.26],
        [0.43, 0.4, 0.37, 0.34, 0.31, 0.29, 0.27, 0.25],
        [0.38, 0.36, 0.34, 0.32, 0.3, 0.28, 0.26, 0.25],
        [0.37, 0.35, 0.33, 0.31, 0.29, 0.27, 0.25, 0.24],
        [0.36, 0.34, 0.32, 0.3, 0.28, 0.26, 0.24, 0.23],
        [0.35, 0.33, 0.31, 0.29, 0.27, 0.25, 0.24, 0.22],
        [0.34, 0.32, 0.3, 0.28, 0.26, 0.24, 0.23, 0.22],
        [0.33, 0.31, 0.29, 0.27, 0.25, 0.24, 0.22, 0.21],
        [0.28, 0.27, 0.26, 0.25, 0.24, 0.22, 0.21, 0.2],
        [0.28, 0.27, 0.26, 0.24, 0.23, 0.21, 0.2, 0.19],
        [0.28, 0.27, 0.25, 0.23, 0.21, 0.2, 0.19, 0.18],
        [0.28, 0.26, 0.24, 0.22, 0.2, 0.19, 0.19, 0.18],
        [0.24, 0.23, 0.22, 0.21, 0.2, 0.19, 0.18, 0.17],
    ],
};

/// On the ground, built before 2001.
const GROUND_OLD: Table<7> = Table {
    upb: [3.4, 1.5, 0.85, 0.6, 0.46, 0.37, 0.31],
    ue: [
        [0.7, 0.6, 0.49, 0.39, 0.33, 0.28, 0.25],
        [0.65, 0.55, 0.45, 0.36, 0.31, 0.26, 0.23],
        [0.58, 0.5, 0.42, 0.34, 0.29, 0.25, 0.22],
        [0.52, 0.45, 0.38, 0.32, 0.27, 0.24, 0.21],
        [0.48, 0.42, 0.36, 0.3, 0.26, 0.23, 0.2],
        [0.45, 0.39, 0.33, 0.28, 0.25, 0.22, 0.2],
        [0.39, 0.35, 0.31, 0.27, 0.24, 0.21, 0.19],
        [0.38, 0.34, 0.3, 0.26, 0.23, 0.2, 0.18],
        [0.35, 0.31, 0.27, 0.23, 0.21, 0.19, 0.17],
        [0.3, 0.27, 0.24, 0.21, 0.19, 0.17, 0.16],
        [0.26, 0.24, 0.22, 0.2, 0.18, 0.16, 0.15],
        [0.25, 0.24, 0.21, 0.18, 0.17, 0.15, 0.14],
        [0.23, 0.21, 0.19, 0.17, 0.16, 0.14, 0.13],
    ],
};

/// On the ground, built from 2001.
const GROUND_NEW: Table<5> = Table {
    upb: [3.4, 1.5, 0.85, 0.59, 0.46],
    ue: [
        [0.78, 0.56, 0.43, 0.35, 0.3],
        [0.68, 0.51, 0.4, 0.33, 0.28],
        [0.6, 0.46, 0.38, 0.32, 0.27],
        [0.54, 0.43, 0.35, 0.3, 0.26],
        [0.49, 0.39, 0.33, 0.28, 0.25],
        [0.45, 0.37, 0.31, 0.27, 0.24],
        [0.42, 0.34, 0.29, 0.26, 0.23],
        [0.39, 0.32, 0.28, 0.24, 0.22],
        [0.35, 0.29, 0.25, 0.22, 0.2],
        [0.31, 0.26, 0.23, 0.2, 0.19],
        [0.28, 0.24, 0.21, 0.19, 0.17],
        [0.26, 0.22, 0.2, 0.18, 0.16],
        [0.24, 0.21, 0.18, 0.17, 0.15],
    ],
};

/// The place of `x` in `list`, rising or falling: the index before it and how far it is to the next, 0 to 1; held at both ends.
fn place(list: &[f64], x: f64) -> (usize, f64) {
    for (i, w) in list.windows(2).enumerate() {
        if let [a, b] = w {
            let t = (x - a) / (b - a);
            if t <= 1.0 {
                return (i, t.max(0.0));
            }
        }
    }
    (list.len().saturating_sub(2), 1.0)
}

impl<const N: usize> Table<N> {
    fn read(&self, upb: f64, ratio: f64) -> f64 {
        let ((i, t), (j, v)) = (place(&RATIOS, ratio), place(&self.upb, upb));
        let cell = |i: usize, j: usize| self.ue.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
        let row = |i: usize| cell(i, j) * (1.0 - v) + cell(i, j + 1) * v;
        let ue = row(i) * (1.0 - t) + row(i + 1) * t;
        // Better insulated than the table goes: less in proportion.
        let best = self.upb.last().copied().unwrap_or(0.0);
        if upb < best { ue * upb / best } else { ue }
    }
}

/// The U a floor of U `upb` loses with, W/(m².K). `ratio`: 2S/P, m; `new`: built from 2001.
pub(crate) fn floor_ue(over: FloorOver, upb: f64, ratio: f64, new: bool) -> f64 {
    match over {
        FloorOver::Outside => upb,
        FloorOver::CrawlSpace => CRAWL.read(upb, ratio),
        FloorOver::Ground if new => GROUND_NEW.read(upb, ratio),
        FloorOver::Ground => GROUND_OLD.read(upb, ratio),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_floor_loses_less_the_better_insulated_and_the_larger_and_never_more_than_itself() {
        for (over, new) in [(FloorOver::CrawlSpace, false), (FloorOver::Ground, false), (FloorOver::Ground, true)] {
            let ue = |upb: f64, ratio: f64| floor_ue(over, upb, ratio, new);
            let mut last = 0.0;
            for upb in [0.0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.7, 1.0, 2.0, 3.4, 6.0] {
                let here = ue(upb, 6.5);
                assert!(here >= last && here <= upb, "{over:?} {upb}: {here}");
                last = here;
            }
            assert!(ue(0.7, 1.0) >= ue(0.7, 4.5) && ue(0.7, 4.5) > ue(0.7, 11.0) && ue(0.7, 11.0) > ue(0.7, 25.0));
        }
    }
}
