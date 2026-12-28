use super::*;

#[test]
fn worker_history_loans_follow_worker_order_and_update_the_original_tables() {
    let mut tables = HistoryTables::new(NonZeroUsize::new(2).unwrap());
    for (index, quiet, capture, correction) in [(0, 11, 21, 31), (1, 12, 22, 32)] {
        tables.workers[index][0][0][0] = quiet;
        tables.capture[index].values_mut()[0] = capture;
        tables.continuation_correction[index].store(0, correction);
    }

    let mut loans = tables.for_workers();
    for (quiet, capture, correction) in [(11, 21, 31), (12, 22, 32)] {
        let loan = loans.next();
        assert!(
            loan.is_some(),
            "missing loan for worker with quiet history {quiet}"
        );
        let loan = loan.unwrap();
        assert_eq!(
            (
                loan.quiet[0][0][0],
                loan.capture.values()[0],
                loan.continuation_correction.read(0)
            ),
            (quiet, capture, i32::from(correction)),
        );
        loan.quiet[0][0][0] = quiet + 10;
        loan.capture.values_mut()[0] = capture + 10;
        loan.continuation_correction.store(0, correction + 10);
    }
    assert!(loans.next().is_none());
    drop(loans);

    for (index, quiet, capture, correction) in [(0, 21, 31, 41), (1, 22, 32, 42)] {
        assert_eq!(
            (
                tables.workers[index][0][0][0],
                tables.capture[index].values()[0],
                tables.continuation_correction[index].read(0)
            ),
            (quiet, capture, correction),
        );
    }
}

impl ContinuationHistory {
    pub(in crate::search::alphabeta) fn new_for_test() -> Self {
        Self::new()
    }

    pub(in crate::search) fn store(&self, index: usize, value: i16) {
        self.values[index].store(value, Ordering::Relaxed);
    }

    pub(in crate::search) fn values(&self) -> &[AtomicI16] {
        &self.values
    }
}

impl PawnHistory {
    pub(in crate::search::alphabeta) fn new_for_test(threads: NonZeroUsize) -> Self {
        Self::new(threads)
    }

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
    const ENTRIES: u64 = 4096;
    assert_eq!(history.values.len(), ENTRIES as usize * 2 * 29 * 144);
    let piece = PieceCode::new(minase_core::Color::White, PieceKind::Pawn).unwrap();
    let to = Square::from_dense(143).unwrap();
    let before = history.read(0, piece, to);
    history.update(ENTRIES - 1, piece, to, 100);
    let learned = history.read(ENTRIES - 1, piece, to);
    assert!(
        learned > before,
        "last key was not updated: {learned} <= {before}"
    );
    assert_eq!(history.read(0, piece, to), before);
    // 3ワーカー分の丸め前のマスクでは、最後の鍵がこの鍵に衝突する。
    assert_eq!(history.read(3 * ENTRIES / 4 - 1, piece, to), before);
    assert_eq!(history.read(2 * ENTRIES - 1, piece, to), learned);
}

#[test]
fn position_correction_constructor_uses_rounded_entry_count() {
    use super::super::correction::{CorrectionTable, CorrectionTableKind};

    let history = CorrectionValues::new(NonZeroUsize::new(3).unwrap());
    const ENTRIES: u64 = 262_144;
    assert_eq!(history.values().len(), ENTRIES as usize * 2 * 5);
    let table = CorrectionTable::new(&history);
    let side = minase_core::Color::White;
    let kind = CorrectionTableKind::WhiteNonPawn;
    let before = table.read(side, 0, kind);
    table.update(side, ENTRIES - 1, kind, 100, 128);
    let learned = table.read(side, ENTRIES - 1, kind);
    assert!(
        learned > before,
        "last key was not updated: {learned} <= {before}"
    );
    assert_eq!(table.read(side, 0, kind), before);
    assert_eq!(table.read(side, 3 * ENTRIES / 4 - 1, kind), before);
    assert_eq!(table.read(side, 2 * ENTRIES - 1, kind), learned);
}

#[test]
fn quiet_history_decay_clears_at_zero_and_truncates_toward_zero() {
    // 37% of ±7 is ±2.59; keeping 100% leaves the original signed value.
    for (value, percent, expected) in [
        (-7183, 0, 0),
        (4137, 0, 0),
        (-7, 37, -2),
        (7, 37, 2),
        (-7, 100, -7),
        (7, 100, 7),
    ] {
        assert_eq!(
            decayed_quiet_history(value, percent),
            expected,
            "{value} at {percent}%"
        );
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
    // 1,024 pawn keys, 2 owners, 29 piece kinds, and 144 destination squares.
    assert_eq!(history.values.len(), 1_024 * 2 * 29 * 144);
    assert_atomic_history_initializes_and_clears_every_entry(&history.values, -1338, || {
        history.clear();
    });
}

#[test]
fn continuation_history_initializes_and_clears_every_entry() {
    let history = ContinuationHistory::new();
    // Capture and relative side of the context, then kind and destination of each move.
    assert_eq!(history.values.len(), 2 * 2 * (29 * 144) * (29 * 144));
    assert_atomic_history_initializes_and_clears_every_entry(&history.values, -586, || {
        history.clear();
    });
}

#[test]
fn position_correction_history_initializes_and_clears_every_entry() {
    let history = CorrectionValues::new(NonZeroUsize::MIN);
    assert_eq!(history.values().len(), 65_536 * 2 * 5);
    assert_atomic_history_initializes_and_clears_every_entry(history.values(), -5, || {
        history.clear();
    });
}

#[test]
fn capture_history_initializes_and_clears_every_entry() {
    let mut history = CaptureHistory::new();
    // Mover owner and kind, destination square, and victim kind.
    assert_eq!(history.values().len(), 2 * 29 * 144 * 29);
    assert_every_entry_has_value(history.values().iter().copied(), -742, "new");
    history.values_mut().fill(123);
    history.clear();
    assert_every_entry_has_value(history.values().iter().copied(), -742, "clear");
}

#[test]
fn continuation_correction_history_initializes_and_clears_every_entry() {
    let mut history = ContinuationCorrectionHistory::new();
    // 29 context kinds plus the sentinel, 29 previous-piece kinds, and both destinations.
    assert_eq!(history.values().len(), 30 * 144 * 29 * 144);
    assert_every_entry_has_value(history.values().iter().copied(), 5, "new");
    history.values_mut().fill(123);
    history.clear();
    assert_every_entry_has_value(history.values().iter().copied(), 5, "clear");
}
