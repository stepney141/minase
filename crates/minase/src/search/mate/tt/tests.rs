use super::*;

impl Table {
    pub(in crate::search::mate) fn reserved_bytes_for_test(&self) -> usize {
        self.entries.capacity() * size_of::<Entry>()
    }
}

const KEY: u64 = 0x2e38_9817_4a63_3901;
const ESTIMATE: Record = Record::unresolved(Numbers { pn: 2, dn: 3 });

fn current_table(count: usize) -> Table {
    let mut table = Table::new(count).unwrap();
    table.advance();
    table
}

#[test]
fn solved_bounds_cover_their_inclusive_endpoints_and_leave_the_gap_unresolved() {
    let proof = Record::solved(Claim::Proof, 7);
    let disproof = Record::solved(Claim::Disproof, 4);
    for (upper, lower) in [(true, false), (false, true), (true, true)] {
        // One slot suffices even when there are both bounds.
        let mut table = current_table(1);
        if upper {
            assert!(!table.store(KEY, proof));
        }
        if lower {
            assert!(!table.store_bounded(KEY, 4, disproof, true));
        }
        for (remaining, expected) in [
            (3, lower.then_some((disproof, true))),
            (4, lower.then_some((disproof, true))),
            (5, None),
            (6, None),
            (7, upper.then_some((proof, false))),
            (8, upper.then_some((proof, false))),
        ] {
            assert_eq!(table.lookup_bounded(KEY, remaining), expected);
        }
    }
}

#[test]
fn upper_bounds_only_decrease_and_lower_bounds_only_increase() {
    let mut table = current_table(4);
    let proof = Record::solved(Claim::Proof, 7);
    let disproof = Record::solved(Claim::Disproof, 4);
    assert!(!table.store(KEY, Record::solved(Claim::Proof, 9)));
    assert!(!table.store(KEY, proof));
    assert!(!table.store(KEY, Record::solved(Claim::Proof, 8)));
    assert!(!table.store_bounded(KEY, 3, Record::solved(Claim::Disproof, 2), true));
    let stronger = Record::solved(Claim::Disproof, 5);
    assert!(!table.store_bounded(KEY, 5, stronger, true));
    assert!(!table.store_bounded(KEY, 4, Record::solved(Claim::Disproof, 1), true));
    assert_eq!(table.lookup_bounded(KEY, 5), Some((stronger, true)));
    assert!(!table.store_bounded(KEY, 5, disproof, true));
    assert!(!table.store_bounded(KEY, 5, Record::solved(Claim::Disproof, 6), true));
    assert_eq!(table.lookup_bounded(KEY, 7), Some((proof, false)));
    assert_eq!(table.lookup_bounded(KEY, 6), None);
    assert_eq!(table.lookup_bounded(KEY, 5), Some((disproof, true)));
}

#[test]
fn a_conflicting_bound_replaces_the_opposite_bound() {
    for (proof_height, lower) in [(5, 5), (4, 5)] {
        let mut table = current_table(1);
        let proof = Record::solved(Claim::Proof, proof_height);
        let disproof = Record::solved(Claim::Disproof, 3);
        assert!(!table.store(KEY, proof));
        assert!(!table.store_bounded(KEY, lower, disproof, true));
        assert_eq!(table.lookup(KEY), None);
        assert_eq!(table.lookup_bounded(KEY, lower), Some((disproof, true)));

        assert!(!table.store(KEY, proof));
        assert_eq!(table.lookup_bounded(KEY, proof_height - 1), None);
        assert_eq!(
            table.lookup_bounded(KEY, proof_height),
            Some((proof, false))
        );
    }
}

#[test]
fn a_conflict_between_mate_and_unconditional_disproof_keeps_the_new_claim() {
    let mut table = current_table(1);
    let proof = Record::solved(Claim::Proof, 5);
    let disproof = Record::solved(Claim::Disproof, 3);

    assert!(!table.store(KEY, disproof));
    assert_eq!(table.lookup_bounded(KEY, 5), Some((disproof, false)));
    assert!(!table.store(KEY, proof));
    assert_eq!(table.lookup_bounded(KEY, 4), None);
    assert_eq!(table.lookup_bounded(KEY, 5), Some((proof, false)));

    assert!(!table.store(KEY, disproof));
    assert_eq!(table.lookup_bounded(KEY, 5), Some((disproof, false)));
    assert_eq!(table.lookup(KEY), Some(disproof));
}

#[test]
fn zero_height_and_zero_remaining_are_distinct_from_missing_or_unconditional_bounds() {
    let mut table = current_table(2);
    let proof = Record::solved(Claim::Proof, 0);
    let disproof = Record::solved(Claim::Disproof, 0);
    assert_eq!(table.lookup_bounded(KEY, 0), None);
    assert!(!table.store(KEY, proof));
    assert_eq!(table.lookup_bounded(KEY, 0), Some((proof, false)));

    assert!(!table.store_bounded(KEY, 0, disproof, true));
    assert_eq!(table.lookup_bounded(KEY, 0), Some((disproof, true)));
    assert_eq!(table.lookup_bounded(KEY, 1), None);
    assert_eq!(table.lookup(KEY), None);

    assert!(!table.store(KEY, disproof));
    assert_eq!(table.lookup_bounded(KEY, 1), Some((disproof, false)));
    assert_eq!(table.lookup(KEY), Some(disproof));
}

#[test]
fn partial_bounds_preserve_shared_work_for_the_gap() {
    let proof = Record::solved(Claim::Proof, 5);
    for (lower, unresolved) in [(2, 3), (3, 4)] {
        let mut table = current_table(4);
        let disproof = Record::solved(Claim::Disproof, lower);

        assert!(!table.store_bounded(KEY, 7, ESTIMATE, false));
        assert!(!table.store_bounded(KEY, 7, proof, false));
        assert!(!table.store_bounded(KEY, lower, disproof, true));

        assert_eq!(table.lookup_bounded(KEY, 5), Some((proof, false)));
        assert_eq!(table.lookup_bounded(KEY, lower), Some((disproof, true)));
        assert_eq!(
            table.lookup_bounded(KEY, unresolved),
            Some((ESTIMATE, false))
        );
    }
}

fn assert_bound_frees_shared_work(finish_bounds: impl FnOnce(&mut Table) -> bool) {
    let mut table = current_table(4);
    let [other_work, other_bound, new] = [1, 2, 3].map(|i| KEY ^ (i << 22));
    let proof = Record::solved(Claim::Proof, 5);

    // Fill one set, with the unrelated work in the first replacement slot.
    assert!(!table.store_bounded(other_work, 1, ESTIMATE, false));
    assert!(!table.store_bounded(KEY, 4, ESTIMATE, false));
    assert!(!table.store_bounded(KEY, 5, proof, false));
    assert!(!table.store_bounded(other_bound, 5, proof, false));

    assert!(!finish_bounds(&mut table));
    assert!(!table.store_bounded(new, 5, proof, false));

    assert_eq!(table.lookup_bounded(new, 5), Some((proof, false)));
    assert_eq!(table.lookup_bounded(other_work, 1), Some((ESTIMATE, false)));
}

#[test]
fn adjacent_bounds_free_shared_work_without_evicting_another_estimate() {
    assert_bound_frees_shared_work(|table| {
        table.store_bounded(KEY, 4, Record::solved(Claim::Disproof, 4), true)
    });
}

#[test]
fn an_unconditional_disproof_frees_shared_work_without_evicting_another_estimate() {
    assert_bound_frees_shared_work(|table| table.store(KEY, Record::solved(Claim::Disproof, 4)));
}

#[test]
fn an_unbounded_proof_frees_shared_work_without_evicting_another_estimate() {
    // Without a lower bound, the finite depths below four remain unresolved.
    assert_bound_frees_shared_work(|table| table.store(KEY, Record::solved(Claim::Proof, 4)));
}

#[test]
fn a_disproof_at_the_maximum_ply_limit_is_still_a_finite_bound() {
    let mut table = current_table(4);
    let disproof = Record::solved(Claim::Disproof, FINITE_MAX);

    assert!(!table.store(KEY, ESTIMATE));
    assert!(!table.store_bounded(KEY, 8_192, disproof, true));

    assert_eq!(table.lookup_bounded(KEY, 8_192), Some((disproof, true)));
    assert_eq!(table.lookup(KEY), Some(ESTIMATE));
}

#[test]
fn work_for_an_already_solved_bound_leaves_the_free_slot_available() {
    let mut table = current_table(4);
    let [solved, working, other, new] = [0, 1, 2, 3].map(|i| KEY ^ (i << 22));
    let proof = Record::solved(Claim::Proof, 5);
    assert!(!table.store(solved, proof));
    assert!(!table.store(working, ESTIMATE));
    assert!(!table.store(other, proof));

    assert!(!table.store_bounded(solved, 5, ESTIMATE, false));
    assert_eq!(table.lookup_bounded(solved, 5), Some((proof, false)));
    assert!(!table.store(new, proof));

    // A second work slot would have filled the set, making `working` the victim.
    assert_eq!(table.lookup(working), Some(ESTIMATE));
    assert_eq!(table.lookup(new), Some(proof));
}

#[test]
fn bounded_and_unbounded_estimates_share_one_work_slot() {
    let mut table = current_table(4);
    let [other_work, solved, new] = [1, 2, 3].map(|i| KEY ^ (i << 22));
    let updated = Record::unresolved(Numbers { pn: 5, dn: 7 });
    let proof = Record::solved(Claim::Proof, 1);

    assert!(!table.store_bounded(other_work, 1, ESTIMATE, false));
    assert!(!table.store_bounded(solved, 1, proof, false));
    assert!(!table.store_bounded(KEY, 0, ESTIMATE, false));
    assert_eq!(table.lookup_bounded(KEY, 8_192), Some((ESTIMATE, false)));
    assert_eq!(table.lookup(KEY), Some(ESTIMATE));

    assert!(!table.store(KEY, updated));
    assert!(!table.store_bounded(new, 1, proof, false));
    assert_eq!(table.lookup_bounded(KEY, 0), Some((updated, false)));
    // Updating the work must leave a slot for `new` without evicting `other_work`.
    assert_eq!(table.lookup_bounded(other_work, 1), Some((ESTIMATE, false)));
}

#[test]
fn work_for_a_solved_depth_does_not_overwrite_the_shared_estimate() {
    let mut table = current_table(4);
    let proof = Record::solved(Claim::Proof, 5);
    let updated = Record::unresolved(Numbers { pn: 5, dn: 7 });

    assert!(!table.store_bounded(KEY, 3, ESTIMATE, false));
    assert!(!table.store_bounded(KEY, 5, proof, false));
    assert!(!table.store_bounded(KEY, 5, updated, false));

    assert_eq!(table.lookup_bounded(KEY, 4), Some((ESTIMATE, false)));
}

#[test]
fn lookups_before_the_first_generation_miss_even_with_a_zero_key() {
    let table = Table::new(4).unwrap();
    assert_eq!(table.lookup(0), None);
    assert_eq!(table.lookup_bounded(0, 0), None);
}

#[test]
fn wrapping_the_seven_bit_generation_does_not_revive_old_bounds_or_work() {
    let mut table = current_table(4);
    let proof = Record::solved(Claim::Proof, 1);
    let work_key = KEY ^ (1 << 22);
    assert!(!table.store(KEY, proof));
    assert!(!table.store(work_key, ESTIMATE));
    for _ in 0..127 {
        table.advance();
        assert_eq!(table.lookup(KEY), None);
        assert_eq!(table.lookup(work_key), None);
    }
    assert!(!table.store(KEY, proof));
    assert_eq!(table.lookup(KEY), Some(proof));
}

#[test]
fn a_full_set_protects_current_solved_slots_and_reports_store_failure() {
    let mut table = current_table(16);
    let keys = [0, 1, 2, 3, 4].map(|i| KEY ^ (i << 22));
    let proof = Record::solved(Claim::Proof, 4);
    let disproof = Record::solved(Claim::Disproof, 3);
    for key in keys[..4].iter().copied() {
        assert!(!table.store_bounded(key, 5, disproof, true));
    }
    assert!(table.store(keys[4], proof));
    assert!(!table.store(keys[4], Record::UNEXPANDED));
    assert_eq!(table.lookup(keys[4]), None);
    for key in keys[..4].iter().copied() {
        assert_eq!(table.lookup_bounded(key, 5), Some((disproof, true)));
    }
}

#[test]
fn a_bound_uses_empty_then_stale_then_first_work_slot() {
    let mut table = current_table(4);
    let [old, first, second, bound, replacement, overflow] =
        [0, 1, 2, 3, 4, 5].map(|i| KEY ^ (i << 22));
    let proof = Record::solved(Claim::Proof, 4);
    assert!(!table.store(old, proof));
    table.advance();
    assert!(!table.store(first, ESTIMATE));
    assert!(!table.store(second, ESTIMATE));
    assert!(!table.store(bound, proof));
    assert!(!table.store(replacement, ESTIMATE));
    assert_eq!(table.lookup(replacement), Some(ESTIMATE));
    assert_eq!(table.lookup(first), Some(ESTIMATE));
    assert_eq!(table.lookup(second), Some(ESTIMATE));
    assert!(!table.store(overflow, proof));
    assert_eq!(table.lookup(overflow), Some(proof));
    assert_eq!(table.lookup(first), Some(ESTIMATE));
    assert_eq!(table.lookup(second), Some(ESTIMATE));
    assert_eq!(table.lookup(bound), Some(proof));
    assert_eq!(table.lookup(replacement), None);
}

#[test]
fn positions_that_differ_only_in_the_set_index_keep_separate_bounds() {
    let mut table = current_table(8);
    let other = KEY ^ 1;
    let proof = Record::solved(Claim::Proof, 3);
    let disproof = Record::solved(Claim::Disproof, 4);

    assert!(!table.store(KEY, proof));
    assert!(!table.store(other, disproof));
    assert_eq!(table.lookup(KEY), Some(proof));
    assert_eq!(table.lookup(other), Some(disproof));
}

#[test]
fn a_full_size_tag_and_set_recover_the_key_but_small_sets_can_alias() {
    let set_mask = (1 << 22) - 1;
    for key in [0, u64::MAX, KEY]
        .into_iter()
        .chain((0..64).map(|i| 1 << i))
    {
        let index = set_index(key, set_mask) as u64;
        let tag = position_tag(key);
        let recovered = (tag ^ (((index >> 14) & 0xff) << 56)) | index;
        assert_eq!(recovered, key);
    }
    for bit in 14..22 {
        let alias = KEY ^ (1 << bit) ^ (1 << (bit + 42));
        assert_eq!(position_tag(alias), position_tag(KEY));
        assert_eq!(
            set_index(alias, (1 << 14) - 1),
            set_index(KEY, (1 << 14) - 1)
        );
        assert_ne!(set_index(alias, set_mask), set_index(KEY, set_mask));
    }
}
