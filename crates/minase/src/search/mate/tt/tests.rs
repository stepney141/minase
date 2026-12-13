use super::*;

const KEY: u64 = 0x2e38_9817_4a63_3901;

fn two_key_table(key: u64, remaining: u32) -> Table {
    let differing_slot_bit = (key ^ bounded_key(key, remaining)).trailing_zeros();
    let mut table = Table::new(2 << differing_slot_bit).unwrap();
    table.advance();
    table
}

#[test]
fn bounded_lookup_uses_position_claims_only_within_their_guarantee() {
    let mut table = two_key_table(KEY, 2);
    let proof = Record::solved(Claim::Proof, 3);
    assert!(!table.store_bounded(KEY, 4, proof, false, false));
    assert_eq!(table.lookup(KEY), Some(proof));
    for remaining in [3, 4, 8] {
        assert_eq!(table.lookup_bounded(KEY, remaining), Some((proof, false)));
    }
    assert_eq!(table.lookup_bounded(KEY, 2), None);

    let disproof = Record::solved(Claim::Disproof, 2);
    assert!(!table.store_bounded(KEY, 5, disproof, false, false));
    assert_eq!(table.lookup(KEY), Some(disproof));
    for remaining in [0, 1, 5, 8] {
        assert_eq!(
            table.lookup_bounded(KEY, remaining),
            Some((disproof, false))
        );
    }
}

#[test]
fn cutoff_claims_and_estimates_are_reused_only_at_the_same_remaining_plies() {
    let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
    let disproof = Record::solved(Claim::Disproof, 2);
    let proof = Record::solved(Claim::Proof, 4);
    let mut table = two_key_table(KEY, 2);
    for (record, cutoff) in [(estimate, false), (disproof, true)] {
        assert!(!table.store_bounded(KEY, 2, record, false, cutoff));
        assert_eq!(table.lookup(KEY), None);
        assert_eq!(table.lookup_bounded(KEY, 2), Some((record, cutoff)));
        for remaining in [0, 1, 3] {
            assert_eq!(table.lookup_bounded(KEY, remaining), None);
        }
        assert!(!table.store_bounded(KEY, 4, proof, false, false));
        assert_eq!(table.lookup_bounded(KEY, 2), Some((record, cutoff)));
        assert_eq!(table.lookup_bounded(KEY, 4), Some((proof, false)));
        table.advance();
    }
}

#[test]
fn repetition_dependent_results_clear_estimates_but_preserve_solved_entries() {
    let mut table = two_key_table(KEY, 2);
    let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
    let proof = Record::solved(Claim::Proof, 1);
    let disproof = Record::solved(Claim::Disproof, 2);
    assert!(!table.store_bounded(KEY, 2, estimate, false, false));
    assert!(!table.store_bounded(KEY, 2, proof, true, false));
    assert_eq!(table.lookup(KEY), None);
    assert_eq!(
        table.lookup_bounded(KEY, 2),
        Some((Record::UNEXPANDED, false))
    );
    assert!(!table.store_bounded(KEY, 2, disproof, false, true));
    assert!(!table.store_bounded(KEY, 2, proof, true, false));
    assert_eq!(table.lookup(KEY), None);
    assert_eq!(table.lookup_bounded(KEY, 2), Some((disproof, true)));
}

#[test]
fn bounded_lookup_respects_remaining_plies_when_slots_collide() {
    let mut table = Table::new(1).unwrap();
    table.advance();
    let proof = Record::solved(Claim::Proof, 3);
    let disproof = Record::solved(Claim::Disproof, 2);
    assert!(!table.store_bounded(KEY, 3, proof, false, false));
    assert!(table.store_bounded(KEY, 2, disproof, false, true));
    assert_eq!(table.lookup_bounded(KEY, 2), None);
    assert_eq!(table.lookup_bounded(KEY, 3), Some((proof, false)));

    table.advance();
    assert!(!table.store_bounded(KEY, 2, disproof, false, true));
    let other_position = KEY ^ (1 << 24);
    assert!(table.store_bounded(other_position, 2, disproof, false, false));
    assert_eq!(table.lookup_bounded(other_position, 2), None);
    assert_eq!(table.lookup_bounded(KEY, 1), None);
    assert_eq!(table.lookup_bounded(KEY, 2), Some((disproof, true)));
    assert_eq!(table.lookup_bounded(KEY, 3), None);

    // A different position's key can even share the same truncated tag.
    table.advance();
    let colliding_position = bounded_key(KEY, 2) ^ 1;
    assert!(!table.store_bounded(colliding_position, 3, proof, false, false));
    assert_eq!(table.lookup_bounded(KEY, 2), None);
}

#[test]
fn cutoff_disproofs_require_the_right_key_namespace_and_full_remaining_count() {
    let mut table = Table::new(1).unwrap();
    table.advance();
    let disproof = Record::solved(Claim::Disproof, 0);
    assert!(!table.store_bounded(KEY, 2, disproof, false, true));
    let stored_key = bounded_key(KEY, 2);
    let other = stored_key ^ 1;
    assert_eq!(table.lookup_bounded(other, 3), None);
    let other = bounded_key(other, 3);
    assert_eq!(table.lookup_bounded(other, 3), None);
    assert!(table.store_bounded(other, 3, disproof, false, true));
    assert_eq!(table.lookup_bounded(KEY, 2), Some((disproof, true)));

    table.advance();
    assert!(!table.store_bounded(stored_key ^ 1, 2, disproof, false, false));
    assert_eq!(table.lookup_bounded(KEY, 2), None);
    // A proof with a fitting height also cannot come from the remaining-plies key.
    table.advance();
    assert!(!table.store_bounded(
        stored_key ^ 1,
        2,
        Record::solved(Claim::Proof, 1),
        false,
        false
    ));
    assert_eq!(table.lookup_bounded(KEY, 2), None);
}

#[test]
fn zero_remaining_plies_support_cutoff_disproofs_mate_leaves_and_repetition_cleanup() {
    let mut table = two_key_table(KEY, 0);
    let proof = Record::solved(Claim::Proof, 0);
    let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
    assert!(!table.store_bounded(KEY, 0, estimate, false, false));
    assert!(!table.store_bounded(KEY, 0, proof, true, false));
    assert_eq!(
        table.lookup_bounded(KEY, 0),
        Some((Record::UNEXPANDED, false))
    );

    for (height, preferred_height) in [(3, 3), (4, 3), (0, 0)] {
        assert!(!table.store_bounded(KEY, 0, Record::solved(Claim::Disproof, height), false, true));
        assert_eq!(
            table.lookup_bounded(KEY, 0),
            Some((Record::solved(Claim::Disproof, preferred_height), true)),
        );
    }
    assert!(!table.store_bounded(KEY, 0, proof, true, false));
    assert_eq!(
        table.lookup_bounded(KEY, 0),
        Some((Record::solved(Claim::Disproof, 0), true))
    );
    assert!(!table.store_bounded(KEY, 0, proof, false, false));
    assert_eq!(table.lookup_bounded(KEY, 0), Some((proof, false)));
}

#[test]
fn remaining_plies_at_the_maximum_do_not_alias_zero() {
    let mut table = Table::new(1).unwrap();
    table.advance();
    let disproof = Record::solved(Claim::Disproof, 1);
    let remaining = crate::search::mate::MAX_PLY;
    assert!(!table.store_bounded(KEY, remaining, disproof, false, true));
    assert_eq!(table.lookup_bounded(KEY, remaining), Some((disproof, true)));
    let same_tag_at_zero = bounded_key(bounded_key(KEY, remaining), 0) ^ 1;
    assert_eq!(table.lookup_bounded(same_tag_at_zero, 0), None);
}

#[test]
fn cutoff_disproofs_round_trip_remaining_plies_and_saturate_height() {
    let mut table = Table::new(1).unwrap();
    let max_height = (1 << 17) - 2;
    for (remaining, height, expected_height) in [
        (0, 0, 0),
        (511, 1, 1),
        (512, max_height - 1, max_height - 1),
        (8_191, max_height, max_height),
        (8_192, max_height + 1, max_height),
    ] {
        table.advance();
        let disproof = Record::solved(Claim::Disproof, height);
        assert!(!table.store_bounded(KEY, remaining, disproof, false, true));
        assert_eq!(
            table.lookup_bounded(KEY, remaining),
            Some((Record::solved(Claim::Disproof, expected_height), true)),
            "remaining={remaining}, height={height}"
        );
    }
}

#[test]
#[should_panic]
fn cutoff_disproof_rejects_remaining_plies_that_do_not_fit() {
    let mut table = Table::new(1).unwrap();
    table.advance();
    let disproof = Record::solved(Claim::Disproof, 1);
    table.store_bounded(KEY, CUTOFF_REMAINING_MASK + 1, disproof, false, true);
}

#[test]
fn solved_heights_round_trip_separately_from_search_numbers() {
    let mut table = Table::new(2).unwrap();
    table.advance();
    for (claim, numbers) in [
        (Claim::Proof, Numbers::PROVED),
        (Claim::Disproof, Numbers::DISPROVED),
    ] {
        for height in [0, FINITE_MAX, FINITE_MAX + 1, u32::MAX] {
            assert!(!table.store(0, Record::solved(claim, height)));
            assert_eq!(
                table.lookup(0),
                Some(Record {
                    numbers,
                    height: Some(height.min(FINITE_MAX)),
                })
            );
            table.advance();
        }
    }
    assert!(!table.store(0, Record::UNEXPANDED));
    assert_eq!(
        table.lookup(0),
        Some(Record {
            numbers: Numbers::UNEXPANDED,
            height: None
        })
    );
}

#[test]
fn the_same_claim_keeps_the_shortest_height_but_an_opposite_claim_replaces_it() {
    let mut table = Table::new(2).unwrap();
    table.advance();
    for claim in [Claim::Proof, Claim::Disproof] {
        for (height, expected) in [(5, 5), (7, 5), (2, 2)] {
            assert!(!table.store(0, Record::solved(claim, height)));
            assert_eq!(table.lookup(0), Some(Record::solved(claim, expected)));
        }
    }
    assert!(!table.store(0, Record::solved(Claim::Proof, 9)));
    assert_eq!(table.lookup(0), Some(Record::solved(Claim::Proof, 9)));
}

#[test]
fn advancing_and_wrapping_the_generation_hide_old_entries() {
    let mut table = Table::new(2).unwrap();
    assert_eq!(table.lookup(0), None);
    table.advance();
    assert!(!table.store(0, Record::solved(Claim::Proof, 1)));
    table.advance();
    assert_eq!(table.lookup(0), None);
    for _ in 2..=u16::MAX {
        table.advance();
    }
    assert_eq!(table.lookup(0), None);
}
