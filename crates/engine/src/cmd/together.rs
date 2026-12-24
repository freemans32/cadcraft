//! The same work on many things, shared between the processors.

/// `work` on each of `items`, on at most `most` threads; `None` for one whose work stopped short (a panic). In order. Where there are no threads
/// (the web), one after the other.
pub(super) fn together<T: Sync, R: Send>(items: &[T], most: usize, work: impl Fn(&T) -> R + Sync) -> Vec<Option<R>> {
    // Nothing of `work` is used after it stopped short but its answer, which is not there.
    let one = |t: &T| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(t))).ok();
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(most).min(items.len());
    if threads < 2 || cfg!(target_arch = "wasm32") {
        return items.iter().map(one).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let worker = || {
        let mut mine = Vec::new();
        while let Some((i, t)) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
            mine.push((i, one(t)));
        }
        mine
    };
    let mut done: Vec<(usize, Option<R>)> = std::thread::scope(|sc| {
        let workers: Vec<_> = (0..threads).map(|_| sc.spawn(worker)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_answer_is_at_the_place_of_its_item_and_one_that_fails_does_not_take_the_others() {
        let items: Vec<u32> = (0..50).collect();
        let done = super::together(&items, 4, |i| {
            assert!(*i != 7, "this one fails");
            i * 2
        });
        assert_eq!(done.len(), items.len());
        assert!(done.iter().enumerate().all(|(i, r)| if i == 7 { r.is_none() } else { *r == Some(i as u32 * 2) }), "{done:?}");
    }
}
