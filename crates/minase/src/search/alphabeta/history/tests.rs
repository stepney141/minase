use super::*;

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
