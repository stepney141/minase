//! スレッド局所の累算器計数を、スレッド終了時とbenchの回収時だけ合算する。

use std::cell::{Cell, RefCell};
use std::ops::AddAssign;
use std::sync::{Arc, Mutex};

/// Counts of paired two-perspective accumulator updates recorded during search.
///
/// Full recomputations performed solely for invariant verification are excluded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccumulatorStats {
    /// Number of incremental updates that preserved the anchor context, including null moves.
    pub incremental_updates: u64,
    /// Number of full recomputations caused by root initialization or an anchor context change in
    /// at least one perspective.
    pub refreshes: u64,
}

impl AccumulatorStats {
    /// Returns the total number of accumulator updates (`incremental_updates + refreshes`).
    pub const fn updates(self) -> u64 {
        self.incremental_updates + self.refreshes
    }
}

impl AddAssign for AccumulatorStats {
    fn add_assign(&mut self, rhs: Self) {
        self.incremental_updates += rhs.incremental_updates;
        self.refreshes += rhs.refreshes;
    }
}

pub(in crate::eval) type SharedStats = Arc<Mutex<AccumulatorStats>>;

thread_local! {
    // Dropを持つ送信先と分け、更新ごとは局所カウンタへの加算1回だけにする。
    static COUNTS: [Cell<u64>; 2] = const { [Cell::new(0), Cell::new(0)] };
    static DESTINATION: RefCell<Option<Destination>> = const { RefCell::new(None) };
}

struct Destination(SharedStats);

impl Destination {
    fn collect(&self) {
        let counts = COUNTS.with(|counts| AccumulatorStats {
            incremental_updates: counts[0].replace(0),
            refreshes: counts[1].replace(0),
        });
        *self
            .0
            .lock()
            .expect("accumulator statistics mutex poisoned") += counts;
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        self.collect();
    }
}

/// 根を作る時点で回収先を登録する。探索中は送信先へ触れない。
pub(in crate::eval) fn attach(destination: &SharedStats) {
    DESTINATION.with_borrow_mut(|current| {
        if !current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(&current.0, destination))
        {
            *current = Some(Destination(Arc::clone(destination)));
        }
    });
}

/// 差分更新と再計算を排他的に数え、全更新数は回収後に求める。
#[inline]
pub(in crate::eval) fn record(refresh: bool) {
    COUNTS.with(|counts| {
        let count = &counts[usize::from(refresh)];
        count.set(count.get() + 1);
    });
}

pub(super) fn take(destination: &SharedStats) -> AccumulatorStats {
    DESTINATION.with_borrow(|current| {
        if let Some(current) = current
            && Arc::ptr_eq(&current.0, destination)
        {
            current.collect();
        }
    });
    std::mem::take(
        &mut *destination
            .lock()
            .expect("accumulator statistics mutex poisoned"),
    )
}

#[cfg(test)]
mod tests;
