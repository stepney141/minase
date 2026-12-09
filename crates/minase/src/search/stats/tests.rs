use super::SearchStats;

#[test]
fn add_assign_sums_every_counter_independently() {
    macro_rules! check_counters {
        ($($field:ident),+ $(,)?) => {{
            let mut left_values = 1..;
            let mut right_values = 101..;
            let mut left = SearchStats {
                $($field: left_values.next().unwrap(),)+
            };
            let right = SearchStats {
                $($field: right_values.next().unwrap(),)+
            };
            let expected = SearchStats {
                $($field: left.$field + right.$field,)+
            };

            left += right;

            assert_eq!(left, expected);
        }};
    }

    check_counters!(
        normal_nodes,
        quiesce_nodes,
        tt_probes,
        tt_hits,
        tt_cutoffs,
        tt_static_eval_uses,
        tt_static_eval_stores,
        quiesce_tt_probes,
        quiesce_tt_hits,
        quiesce_tt_cutoffs,
        quiesce_tt_static_eval_uses,
        quiesce_tt_value_replacements,
        quiesce_tt_wide_window_cutoff_skips,
        quiesce_static_eval_stores,
        quiesce_move_count_prunes,
        quiesce_see_threshold_prunes,
        quiesce_see_floor_prunes,
        quiesce_recapture_exemptions,
        quiesce_promotion_exemptions,
        quiesce_check_exemptions,
        quiesce_lion_double_move_count_exemptions,
        quiesce_gives_check_calls,
        quiesce_delta_best_score_raises,
        quiesce_see_threshold_best_score_raises,
        quiesce_low_value_group_nodes,
        null_move_verifications,
        null_move_verification_failures,
        beta_cutoffs,
        first_move_beta_cutoffs,
        best_move_rank_1,
        best_move_rank_2,
        best_move_rank_3,
        best_move_rank_4_plus,
    );
}

#[test]
fn best_move_rank_zero_through_five_use_the_expected_buckets() {
    for (rank, expected) in [
        (0, [0, 0, 0, 0]),
        (1, [1, 0, 0, 0]),
        (2, [0, 1, 0, 0]),
        (3, [0, 0, 1, 0]),
        (4, [0, 0, 0, 1]),
        (5, [0, 0, 0, 1]),
    ] {
        let mut stats = SearchStats::default();
        stats.record_best_move_rank(rank);
        assert_eq!(
            [
                stats.best_move_rank_1,
                stats.best_move_rank_2,
                stats.best_move_rank_3,
                stats.best_move_rank_4_plus
            ],
            expected,
            "rank {rank}"
        );
    }
}
