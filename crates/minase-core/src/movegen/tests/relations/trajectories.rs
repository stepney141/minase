use super::*;
use crate::board::Bitboard;
use PromotionRule::{OneMoveRecovery, Standard, ZoneWithEntryDelay};
use witnesses::{
    COLORS, Fixture, TA, TB1, TB2, TB3, TC1, TC2, TC3_NEXT, TC3_TAKE, TC4_BACK, TC4_RELIEF,
};

fn marked_squares(marks: Bitboard) -> Vec<String> {
    marks.into_iter().map(square_to_text).collect()
}

#[test]
fn article_15_24_30_shared_moves_preserve_board_and_update_rule_state() {
    // D2: trajectories.md の共通手順。盤面の基準は標準規則で同じ手を指した結果。
    let rules = all_rules();
    let standard_index = rule_indices()[&MoveRules::standard()];
    let standard_codes = rules[standard_index].codes;
    let declared = declared_codes(false);
    let counts = COLORS.map(|side| {
        let start = TA.start(side);
        let steps = TA.steps(side);
        assert!(!steps.is_empty(), "T-A {side:?}: no checkpoints");
        let expected_turns = [side.opposite(), side, side.opposite()];
        let expected_records = [Some(witnesses::square("10f", side)), None, None];
        let entry_mark = Bitboard::from_square(witnesses::square("6d", side));
        assert_eq!(
            steps.len(),
            expected_records.len(),
            "T-A {side:?}: {steps:?}"
        );

        let mut positions = vec![start; rules.len()];
        let generators: Vec<_> = rules
            .iter()
            .map(|case| MoveGenerator::new(case.rules))
            .collect();
        for ply in 0..steps.len() {
            let prefix = &steps[..=ply];
            for (position, generator) in positions.iter_mut().zip(&generators) {
                apply_preparation(position, prefix, generator, "T-A", ply);
            }

            let standard = &positions[standard_index];
            for (case, position) in rules.iter().zip(&positions) {
                let codes = case.codes;
                let sequence = MoveSequence(prefix);
                for square in Square::all() {
                    assert_eq!(
                        position.piece_at(square),
                        standard.piece_at(square),
                        "T-A {codes:?} vs {standard_codes:?} after {sequence}: piece at {}",
                        square_to_text(square)
                    );
                }
                assert_eq!(
                    position.side_to_move(),
                    standard.side_to_move(),
                    "T-A {codes:?} vs {standard_codes:?} after {sequence}: turn"
                );
                assert_eq!(
                    position.lion_capture_square(),
                    standard.lion_capture_square(),
                    "T-A {codes:?} vs {standard_codes:?} after {sequence}: lion capture record"
                );

                let same_p = rule_indices()[&MoveRules {
                    lion: Protected,
                    kirin_promotion_recapture: false,
                    per_step_protection: false,
                    ..case.rules
                }];
                let same_p_codes = rules[same_p].codes;
                let marks = position.promotion_deferred();
                let same_p_marks = positions[same_p].promotion_deferred();
                assert!(
                    marks == same_p_marks,
                    "T-A {codes:?} vs {same_p_codes:?} after {sequence}: marks {:?} vs {:?}",
                    marked_squares(marks),
                    marked_squares(same_p_marks)
                );
                let expected_marks = if ply == 2
                    && (case.rules.promotion != Standard || case.rules.deferred_pawn_last_rank_only)
                {
                    entry_mark
                } else {
                    Bitboard::EMPTY
                };
                assert!(
                    marks == expected_marks,
                    "T-A {codes:?} after {sequence}: expected marks {:?}, found {:?}",
                    marked_squares(expected_marks),
                    marked_squares(marks)
                );
            }
            let sequence = MoveSequence(prefix);
            assert_eq!(
                standard.side_to_move(),
                expected_turns[ply],
                "T-A {standard_codes:?} after {sequence}: expected turn"
            );
            assert_eq!(
                standard.lion_capture_square(),
                expected_records[ply],
                "T-A {standard_codes:?} after {sequence}: expected lion capture record"
            );
        }
        let checked: BTreeSet<_> = rules.iter().map(|case| case.codes).collect();
        assert_coverage("T-A", &checked, &declared);
        assert_eq!(checked.len(), 576, "T-A {side:?}: rule count");
        (checked.len(), steps.len())
    });
    // 検査したのは全組で指せる共通手だけで、合法手の集合差は数えない。
    println!(
        "T-A: rules={} colors={} positions={} changed_moves=0",
        counts[0].0,
        counts.len(),
        counts
            .iter()
            .map(|&(_, positions)| positions)
            .sum::<usize>()
    );
}

type Checkpoint = (&'static Fixture, &'static str, [Versions; 2]);

fn check_trajectory<const N: usize>(
    relation: &str,
    base: PromotionRule,
    change: Change,
    expected_count: usize,
    checkpoints: [Checkpoint; N],
) -> [usize; 2] {
    assert!(N > 0, "{relation}: no checkpoints");
    let rules = all_rules();
    let base_bit = bit(promotion_code(base));
    let declared = declared_pairs(&[change], false)
        .into_iter()
        .filter(|(left, _)| left.0 & base_bit != 0)
        .collect();
    let counts = COLORS.map(|side| {
        let mut rows = 0;
        let mut changed_moves = 0;
        for (fixture, text, expected) in checkpoints {
            let sample = fixture.at(side);
            let shape = Shape::from(witnesses::named_move(text, side));
            let mut checked = BTreeSet::new();
            for (left, right) in
                rule_pairs(change, rules).filter(|&(left, _)| rules[left].rules.promotion == base)
            {
                let codes = [rules[left].codes, rules[right].codes];
                let actual = [left, right].map(|index| versions_at(sample.moves(index), shape));
                if actual != expected {
                    let prep = sample.preparation.as_ref().unwrap();
                    panic!(
                        "{relation} {} {codes:?} after {}: {shape}, expected versions {:?}, found {:?} (left, right)",
                        prep.name,
                        MoveSequence(&prep.steps),
                        expected.map(|versions| displayed_moves(shape, versions)),
                        actual.map(|versions| displayed_moves(shape, versions))
                    );
                }
                changed_moves += usize::from(actual[0] != actual[1]);
                checked.insert((codes[0], codes[1]));
            }
            assert_coverage(
                format_args!("{relation} {} {side:?} {shape}", fixture.name),
                &checked,
                &declared,
            );
            assert_eq!(checked.len(), expected_count, "{relation} {side:?} {shape}: pair count");
            rows += 1;
        }
        (rows, changed_moves)
    });
    println!(
        "{relation}: pairs={expected_count} colors={} positions={} changed_moves={}",
        counts.len(),
        counts.iter().map(|&(rows, _)| rows).sum::<usize>(),
        counts.iter().map(|&(_, changed)| changed).sum::<usize>()
    );
    counts.map(|(rows, _)| rows)
}

#[test]
fn article_18_30_deferred_pawn_last_rank_only_deferral_survives_moves_and_zone_with_entry_delay_expiration()
 {
    // D2: 入陣を不成で指した歩兵で、最奥段以外の捕獲を検査する。
    let expected = [Versions::BOTH, Versions::PLAIN];
    let mut rows = [0; 2];
    for (relation, base, fixture, mv) in [
        ("T-B TB1", Standard, &TB1, "6d6c"),
        ("T-B TB2", Standard, &TB2, "6c6b"),
        ("T-B TB3", ZoneWithEntryDelay, &TB3, "6d6c"),
    ] {
        let [black, white] = check_trajectory(
            relation,
            base,
            Change::DeferredPawnLastRankOnly,
            96,
            [(fixture, mv, expected)],
        );
        rows[0] += black;
        rows[1] += white;
    }
    assert_eq!(rows, [3; 2], "T-B: witness rows 74–76 (Black, White)");
}

#[test]
fn article_18_30_one_move_recovery_zone_with_entry_delay_waiting_expires_and_one_move_recovery_restarts()
 {
    // D2: TC3 と TC4 の途中の検査局面は、それぞれ同じ接頭辞を指して作る。
    let change = Change::PromotionBase(OneMoveRecovery, ZoneWithEntryDelay);
    let plain = [Versions::PLAIN; 2];
    let both = [Versions::BOTH; 2];
    let zone_with_entry_delay_recovers = [Versions::PLAIN, Versions::BOTH];
    let mut rows = [0; 2];
    for [black, white] in [
        check_trajectory(
            "T-C TC1",
            OneMoveRecovery,
            change,
            192,
            [(&TC1, "6d6c", plain)],
        ),
        check_trajectory(
            "T-C TC2",
            OneMoveRecovery,
            change,
            192,
            [(&TC2, "6d6c", zone_with_entry_delay_recovers)],
        ),
        check_trajectory(
            "T-C TC3",
            OneMoveRecovery,
            change,
            192,
            [
                (&TC3_TAKE, "6d6c", both),
                (&TC3_NEXT, "6c6b", zone_with_entry_delay_recovers),
            ],
        ),
        // 6c6b で回復してから救済を断るため、待機中の救済を断る U6 には当たらない。
        check_trajectory(
            "T-C TC4",
            OneMoveRecovery,
            Change::GoBetweenLastRankRescue,
            96,
            [(&TC4_RELIEF, "6b6a", both), (&TC4_BACK, "6a6b", plain)],
        ),
    ] {
        rows[0] += black;
        rows[1] += white;
    }
    assert_eq!(rows, [6; 2], "T-C: witness rows 77–82 (Black, White)");
}
