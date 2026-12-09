use super::*;

impl ContinuationHistory {
    pub(in crate::search) fn store(&self, index: usize, value: i16) {
        self.values[index].store(value, Ordering::Relaxed);
    }

    pub(in crate::search) fn values(&self) -> &[AtomicI16] {
        &self.values
    }
}

impl PawnHistory {
    pub(in crate::search) fn entry_count(&self) -> usize {
        self.entry_mask + 1
    }

    pub(in crate::search) fn store(&self, key: u64, piece: PieceCode, to: Square, value: i16) {
        self.values[self.index(key, piece, to)].store(value, Ordering::Relaxed);
    }

    pub(in crate::search) fn values(&self) -> &[AtomicI16] {
        &self.values
    }
}

#[test]
fn history_entry_count_rounds_up_to_the_next_power_of_two() {
    for (workers, pawn_entries, correction_entries) in [
        (1, 1024, 65_536),
        (2, 2048, 131_072),
        (3, 4096, 262_144),
        (4, 4096, 262_144),
    ] {
        let workers = NonZeroUsize::new(workers).unwrap();
        assert_eq!(
            history_entry_count(PAWN_HISTORY_BASE_ENTRIES, workers),
            Some(pawn_entries)
        );
        assert_eq!(
            history_entry_count(CORRECTION_BASE_ENTRIES, workers),
            Some(correction_entries)
        );
    }
}

#[test]
fn pawn_history_constructor_uses_rounded_entry_count() {
    let history = PawnHistory::new(NonZeroUsize::new(3).unwrap());
    assert_eq!(history.entry_count(), 4096);
}

#[test]
fn position_correction_constructor_uses_rounded_entry_count() {
    let history = CorrectionValues::new(NonZeroUsize::new(3).unwrap());
    assert_eq!(history.entry_count(), 262_144);
}

#[test]
fn quiet_history_decay_clears_at_zero() {
    for value in [-7183, 4137] {
        assert_eq!(decayed_quiet_history(value, 0), 0);
    }
}

#[test]
fn quiet_history_decay_truncates_negative_values_toward_zero() {
    // 37% of ±7 is ±2.59; keeping 100% leaves the original signed value.
    for (value, percent, expected) in [(-7, 37, -2), (7, 37, 2), (-7, 100, -7), (7, 100, 7)] {
        assert_eq!(decayed_quiet_history(value, percent), expected);
    }
}

fn assert_every_entry_has_value(
    entries: impl IntoIterator<Item = i16>,
    expected: i16,
    operation: &str,
) {
    for (index, value) in entries.into_iter().enumerate() {
        assert_eq!(value, expected, "{operation}: entry {index}");
    }
}

fn assert_atomic_history_initializes_and_clears_every_entry(
    values: &[AtomicI16],
    initial: i16,
    clear: impl FnOnce(),
) {
    let read = || values.iter().map(|entry| entry.load(Ordering::Relaxed));
    assert_every_entry_has_value(read(), initial, "new");
    for entry in values {
        entry.store(123, Ordering::Relaxed);
    }
    clear();
    assert_every_entry_has_value(read(), initial, "clear");
}

#[test]
fn pawn_history_initializes_and_clears_every_entry() {
    let history = PawnHistory::new(NonZeroUsize::MIN);
    assert_atomic_history_initializes_and_clears_every_entry(&history.values, -1338, || {
        history.clear();
    });
}

#[test]
fn continuation_history_initializes_and_clears_every_entry() {
    let history = ContinuationHistory::new();
    assert_atomic_history_initializes_and_clears_every_entry(&history.values, -586, || {
        history.clear();
    });
}

#[test]
fn position_correction_history_initializes_and_clears_every_entry() {
    let history = CorrectionValues::new(NonZeroUsize::MIN);
    assert_atomic_history_initializes_and_clears_every_entry(history.values(), -5, || {
        history.clear();
    });
}

#[test]
fn capture_history_initializes_and_clears_every_entry() {
    let mut history = CaptureHistory::new();
    assert_every_entry_has_value(history.values().iter().copied(), -742, "new");
    history.values_mut().fill(123);
    history.clear();
    assert_every_entry_has_value(history.values().iter().copied(), -742, "clear");
}

#[test]
fn continuation_correction_history_initializes_and_clears_every_entry() {
    let mut history = ContinuationCorrectionHistory::new();
    assert_every_entry_has_value(history.values().iter().copied(), 5, "new");
    history.values_mut().fill(123);
    history.clear();
    assert_every_entry_has_value(history.values().iter().copied(), 5, "clear");
}
