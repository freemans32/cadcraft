//! What a conversion leaves, by reason, with where each is on the plan: the window lists them and goes to the place.

use std::collections::BTreeMap;

use cadcraft_geom::Vec2;
use serde_json::{Value, json};

/// The most places kept for one reason: more would not be gone through one by one.
const MAX_PLACES: usize = 200;

#[derive(Default)]
pub(super) struct Left(BTreeMap<&'static str, (usize, Vec<Vec2>)>);

impl Left {
    /// `why` is a sentence the window translates.
    pub(super) fn add(&mut self, why: &'static str, at: Option<Vec2>) {
        let (count, places) = self.0.entry(why).or_default();
        *count += 1;
        places.extend(at.filter(|p| p.is_finite() && places.len() < MAX_PLACES));
    }

    pub(super) fn append(&mut self, other: Left) {
        for (why, (count, places)) in other.0 {
            let mine = self.0.entry(why).or_default();
            mine.0 += count;
            mine.1.extend(places);
            mine.1.truncate(MAX_PLACES);
        }
    }

    /// Lines left, counted one by one but shown by the place they are in.
    pub(super) fn lines(&mut self, why: &'static str, count: usize, places: &Value) {
        if count > 0 {
            let at = places.as_array().into_iter().flatten().filter_map(|p| Some(Vec2::new(p[0].as_f64()?, p[1].as_f64()?)));
            self.0.insert(why, (count, at.take(MAX_PLACES).collect()));
        }
    }

    pub(super) fn count(&self) -> usize {
        self.0.values().map(|(n, _)| n).sum()
    }

    pub(super) fn json(&self) -> Value {
        self.0.iter().map(|(why, (n, at))| json!({ "why": why, "count": n, "at": at.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>() })).collect()
    }
}

/// One point for each square of side `reach` that holds some of `points`, the fullest first: hundreds of lines are a few places to look at.
pub(super) fn places(points: impl Iterator<Item = Vec2>, reach: f64) -> Vec<[f64; 2]> {
    let mut cells: BTreeMap<(i64, i64), (usize, Vec2)> = BTreeMap::new();
    for p in points.filter(|p| p.is_finite()) {
        let cell = cells.entry(((p.x / reach).floor() as i64, (p.y / reach).floor() as i64)).or_insert((0, Vec2::ZERO));
        (cell.0, cell.1) = (cell.0 + 1, cell.1 + p);
    }
    let mut out: Vec<(usize, Vec2)> = cells.into_values().map(|(n, sum)| (n, sum / n as f64)).collect();
    out.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    out.into_iter().take(MAX_PLACES).map(|(_, p)| [p.x, p.y]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_close_together_are_one_place_and_the_fullest_comes_first() {
        let near = (0..5).map(|i| Vec2::new(100.0 + f64::from(i), 100.0));
        let at = places(near.chain([Vec2::new(9000.0, 100.0), Vec2::new(f64::NAN, 0.0)]), 2000.0);
        assert_eq!(at.len(), 2);
        assert!(at[0][0] < 200.0 && at[1][0] == 9000.0);
    }
}
