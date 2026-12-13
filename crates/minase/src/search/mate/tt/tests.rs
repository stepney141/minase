use super::*;

const KEY: u64 = 0x2e38_9817_4a63_3901;

fn current_table(count: usize) -> Table {
    let mut table = Table::new(count).unwrap();
    table.advance();
    table
}

#[test]
fn a_full_set_keeps_four_solved_records() {
    let mut table = current_table(4);
    let keys = [0, 1, 2, 3, 4].map(|i| KEY ^ (i << 16));
    let proof = Record::solved(Claim::Proof, 3);
    for &key in &keys[..4] {
        assert!(!table.store(key, proof));
    }

    assert!(table.store(keys[4], Record::solved(Claim::Disproof, 1)));
    assert!(!table.store(keys[4], Record::UNEXPANDED));
    assert_eq!(table.lookup(keys[4]), None);
    for &key in &keys[..4] {
        assert_eq!(table.lookup(key), Some(proof));
    }
}

#[test]
fn a_full_set_keeps_four_cutoff_disproofs() {
    let mut table = current_table(4);
    let remaining = 3;
    let keys = [0, 1, 2, 3, 4].map(|i| bounded_key(KEY ^ (i << 16), remaining));
    let disproof = Record::solved(Claim::Disproof, 1);
    for &key in &keys[..4] {
        assert!(!table.store_bounded(key, remaining, disproof, false, true));
    }

    assert!(table.store_bounded(keys[4], remaining, disproof, false, true));
    assert_eq!(table.lookup_bounded(keys[4], remaining), None);
    for &key in &keys[..4] {
        assert_eq!(table.lookup_bounded(key, remaining), Some((disproof, true)));
    }
}

#[test]
fn solving_an_estimate_reuses_its_way_and_protects_it_from_estimates() {
    let mut table = current_table(4);
    let proof = Record::solved(Claim::Proof, 3);
    let key = KEY ^ (1 << 16);
    assert!(!table.store(KEY, proof));
    assert!(!table.store(key, Record::UNEXPANDED));
    assert_eq!(table.lookup(key), Some(Record::UNEXPANDED));

    // In a one-set table, this distinct key has the same set and tag.
    assert!(!table.store(key ^ 1, proof));
    assert!(!table.store(key, Record::UNEXPANDED));
    assert_eq!(table.lookup(key), Some(proof));
    for other in [KEY ^ (2 << 16), KEY ^ (3 << 16)] {
        assert!(!table.store(other, proof));
    }
    assert_eq!(table.lookup(KEY), Some(proof));
    assert_eq!(table.lookup(key), Some(proof));
}

#[test]
fn a_new_record_evicts_the_first_estimate_in_circular_order() {
    let proof = Record::solved(Claim::Proof, 3);
    let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
    for (start, victim, new_record) in [
        (2, 2, proof),
        (3, 0, proof),
        (2, 2, estimate),
        (3, 0, estimate),
    ] {
        let mut table = current_table(4);
        let keys = [0, 1, 2, 3].map(|i| KEY ^ (i << 14));
        for &key in keys.iter().rev() {
            let record = if key == keys[3] {
                proof
            } else {
                Record::UNEXPANDED
            };
            assert!(!table.store(key, record));
        }

        let new_key = keys[start] ^ (1 << 16);
        assert!(!table.store(new_key, new_record));
        assert_eq!(table.lookup(new_key), Some(new_record));
        assert_eq!(table.lookup(keys[3]), Some(proof));
        for (index, &key) in keys[..3].iter().enumerate() {
            let expected = (index != victim).then_some(Record::UNEXPANDED);
            assert_eq!(table.lookup(key), expected, "start={start}, way={index}");
        }
    }
}

#[test]
fn match_keys_distinguish_bits_fourteen_and_fifteen_within_each_set() {
    let mut table = current_table(8);
    let keys = [0, 1, 2, 3].map(|i| KEY ^ (i << 14));
    for (height, &key) in (1..).zip(&keys) {
        assert!(!table.store(key, Record::solved(Claim::Proof, height)));
    }

    // The same match key in the other set must not interfere with the full set.
    let other_set = KEY ^ 1;
    let disproof = Record::solved(Claim::Disproof, 0);
    assert!(!table.store(other_set, disproof));
    assert_eq!(table.lookup(other_set), Some(disproof));
    for (height, &key) in (1..).zip(&keys) {
        assert_eq!(
            table.lookup(key),
            Some(Record::solved(Claim::Proof, height))
        );
    }
}

#[test]
fn tiny_tables_use_all_their_ways_for_every_start_bit_pattern() {
    let proof = Record::solved(Claim::Proof, 1);
    for count in [1_u64, 2] {
        for start in 0..4 {
            let mut table = current_table(count as usize);
            let key_at = |i| KEY ^ (start << 14) ^ (i << 16);
            for i in 0..count {
                assert!(!table.store(key_at(i), proof));
            }
            assert!(table.store(key_at(count), proof));
            assert_eq!(table.lookup(key_at(count)), None);
            for i in 0..count {
                assert_eq!(table.lookup(key_at(i)), Some(proof));
            }
        }
    }
}

#[test]
fn old_entries_are_reused_before_current_estimates() {
    let mut table = current_table(4);
    let proof = Record::solved(Claim::Proof, 3);
    let old_keys = [0, 1, 2, 3].map(|i| KEY ^ (i << 14));
    for key in old_keys {
        assert!(!table.store(key, proof));
    }

    table.advance();
    for key in old_keys {
        assert_eq!(table.lookup(key), None);
    }
    let estimate_key = KEY ^ (1 << 16);
    assert!(!table.store(estimate_key, Record::UNEXPANDED));
    let new_keys = [2, 3, 4].map(|i| KEY ^ (i << 16));
    for key in new_keys {
        assert!(!table.store(key, proof));
    }
    assert_eq!(table.lookup(estimate_key), Some(Record::UNEXPANDED));
    for key in new_keys {
        assert_eq!(table.lookup(key), Some(proof));
    }
}

#[test]
fn bounded_lookup_uses_position_claims_only_within_their_guarantee() {
    let mut table = current_table(4);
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
fn cutoff_claims_replace_estimates_and_coexist_with_position_claims() {
    let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
    let disproof = Record::solved(Claim::Disproof, 2);
    let proof = Record::solved(Claim::Proof, 4);
    let mut table = current_table(4);
    assert!(!table.store_bounded(KEY, 2, estimate, false, false));
    assert_eq!(table.lookup(KEY), None);
    assert!(!table.store_bounded(KEY, 4, proof, false, false));
    assert_eq!(table.lookup_bounded(KEY, 2), Some((estimate, false)));
    for remaining in [0, 1, 3] {
        assert_eq!(table.lookup_bounded(KEY, remaining), None);
    }

    assert!(!table.store_bounded(KEY, 2, disproof, false, true));
    assert_eq!(table.lookup_bounded(KEY, 2), Some((disproof, true)));
    assert_eq!(table.lookup(KEY), Some(proof));
    assert_eq!(table.lookup_bounded(KEY, 4), Some((proof, false)));
    for remaining in [0, 1, 3] {
        assert_eq!(table.lookup_bounded(KEY, remaining), None);
    }
}

#[test]
fn repetition_dependent_results_clear_estimates_but_preserve_solved_entries() {
    let mut table = current_table(4);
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
fn bounded_lookup_respects_remaining_plies_when_the_set_is_full() {
    let mut table = current_table(1);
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
    let mut table = current_table(4);
    let disproof = Record::solved(Claim::Disproof, 0);
    assert!(!table.store_bounded(KEY, 2, disproof, false, true));
    let colliding_tag = bounded_key(KEY, 2) ^ 1;
    assert_eq!(table.lookup_bounded(colliding_tag, 3), None);
    assert!(table.store(colliding_tag, disproof));
    assert!(table.store_bounded(colliding_tag, 3, disproof, false, false));
    let other_position = bounded_key(colliding_tag, 3);
    assert_eq!(table.lookup_bounded(other_position, 3), None);
    assert!(table.store_bounded(other_position, 3, disproof, false, true));
    assert_eq!(table.lookup_bounded(KEY, 2), Some((disproof, true)));

    table.advance();
    assert!(!table.store_bounded(colliding_tag, 2, disproof, false, false));
    assert!(table.store_bounded(KEY, 2, disproof, false, true));
    assert_eq!(
        table.lookup_bounded(colliding_tag, 2),
        Some((disproof, false))
    );
    assert_eq!(table.lookup_bounded(KEY, 2), None);
    // A proof with a fitting height also cannot come from the remaining-plies key.
    table.advance();
    assert!(!table.store_bounded(
        colliding_tag,
        2,
        Record::solved(Claim::Proof, 1),
        false,
        false
    ));
    assert_eq!(table.lookup_bounded(KEY, 2), None);
}

#[test]
fn zero_remaining_plies_support_cutoff_disproofs_mate_leaves_and_repetition_cleanup() {
    let mut table = current_table(4);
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
fn wrapping_the_fourteen_bit_generation_clears_old_entries() {
    let mut table = Table::new(4).unwrap();
    assert_eq!(table.lookup(0), None);
    let proof = Record::solved(Claim::Proof, 1);
    let keys = [0, 1 << 14, 2 << 14];
    table.advance();
    for key in keys {
        assert!(!table.store(key, proof));
    }
    table.advance();
    for key in keys {
        assert_eq!(table.lookup(key), None);
    }
    for _ in 2..0x3fff {
        table.advance();
    }

    assert_eq!(table.generation, 0x3fff);
    let last_key = 3 << 14;
    assert!(!table.store(last_key, proof));
    assert_eq!(table.lookup(last_key), Some(proof));
    table.advance();
    assert_eq!(table.generation, 1);
    assert_eq!(table.lookup(last_key), None);
    for key in keys {
        assert_eq!(table.lookup(key), None);
    }
}
