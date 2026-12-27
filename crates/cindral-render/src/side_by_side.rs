// SPDX-License-Identifier: MIT OR Apache-2.0

//! Doing independent pieces of the start side by side.
//!
//! Compiling the shaders is most of the time between the start of the client
//! and its first picture. The pieces do not depend on each other, so every
//! processor takes one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The result of a scoped thread; a panic in it goes on in this one.
pub(crate) fn finish<T>(worker: std::thread::ScopedJoinHandle<'_, T>) -> T {
    worker
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// `make` of every item, in the order of `items`.
pub(crate) fn side_by_side<I: Sync, T: Send, const N: usize>(
    items: &[I; N],
    make: impl Fn(&I) -> T + Sync,
) -> [T; N] {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(N);
    if workers <= 1 {
        return items.each_ref().map(make);
    }
    let next = AtomicUsize::new(0);
    let made = Mutex::new(Vec::with_capacity(N));
    let work = || {
        while let Some((index, item)) = {
            let index = next.fetch_add(1, Ordering::Relaxed);
            items.get(index).map(|item| (index, item))
        } {
            let one = make(item);
            made.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((index, one));
        }
    };
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..workers).map(|_| scope.spawn(work)).collect();
        work();
        others.into_iter().for_each(finish);
    });
    let mut made = made
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    made.sort_unstable_by_key(|(index, _)| *index);
    let mut made = made.into_iter().map(|(_, one)| one);
    std::array::from_fn(|_| made.next().expect("every item is made"))
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn every_item_is_made_once_and_stays_in_its_place() {
        let items: [usize; 100] = std::array::from_fn(|index| index);
        let made = side_by_side(&items, |item| item * 2);
        assert_eq!(made, items.map(|item| item * 2));
        assert_eq!(side_by_side(&[7], |item| *item), [7]);
    }
}
