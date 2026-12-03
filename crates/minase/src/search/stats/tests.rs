use super::SearchStats;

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
