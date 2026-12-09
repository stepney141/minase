//! ワーカーごとに数え、探索終了後に合算する探索統計。

/// 項目の宣言から構造体、合算、回数の表示をまとめて生成する。
macro_rules! search_stats {
    ($(#[doc = $doc:literal] $field:ident),+ $(,)?) => {
        /// Aggregated alpha-beta search call and cutoff counters.
        ///
        /// Counts every recursive invocation including null-move searches and re-searches, so the
        /// definition differs from [`SearchResult::nodes`](super::SearchResult::nodes) (which
        /// counts real moves applied to the board). Normal-node counters cover interior negamax
        /// calls and exclude the root move loop. Events occurring during interrupted iterations
        /// are included.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct SearchStats {
            $(#[doc = $doc] pub $field: u64,)+
        }

        impl core::ops::AddAssign for SearchStats {
            fn add_assign(&mut self, rhs: Self) {
                $(self.$field += rhs.$field;)+
            }
        }

        impl core::fmt::Display for SearchStats {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "stats:")?;
                $(write!(f, " {}={}", stringify!($field), self.$field)?;)+
                Ok(())
            }
        }
    };
}

search_stats! {
    /// Number of interior normal-search (`negamax`) calls with positive remaining depth.
    normal_nodes,
    /// Number of quiescence-search calls, including transitions from depth 0 in normal search.
    quiesce_nodes,
    /// Number of transposition-table probes in normal search.
    tt_probes,
    /// Number of transposition-table probe hits in normal search.
    tt_hits,
    /// Number of cutoffs taken from transposition-table values in normal search.
    tt_cutoffs,
    /// Number of times a cached raw static evaluation from the TT was reused in normal search or at the root.
    tt_static_eval_uses,
    /// Number of eval-only (value-less) TT records written in normal search or at the root.
    tt_static_eval_stores,
    /// Number of transposition-table probes in quiescence search.
    quiesce_tt_probes,
    /// Number of transposition-table probe hits in quiescence search.
    quiesce_tt_hits,
    /// Number of cutoffs taken from transposition-table values in quiescence search.
    quiesce_tt_cutoffs,
    /// Number of times a cached raw static evaluation from the TT was reused in quiescence search.
    quiesce_tt_static_eval_uses,
    /// Number of times a transposition-table value replaced the stand-pat score in quiescence search.
    quiesce_tt_value_replacements,
    /// Number of quiescence TT hits satisfying the cutoff bound that were skipped due to a wide window.
    quiesce_tt_wide_window_cutoff_skips,
    /// Number of eval-only transposition-table records written in quiescence search.
    quiesce_static_eval_stores,
    /// Number of candidate moves pruned by the quiescence move-count limit.
    quiesce_move_count_prunes,
    /// Number of candidates pruned by the quiescence SEE threshold relative to corrected stand-pat plus margin.
    quiesce_see_threshold_prunes,
    /// Number of candidate moves pruned by the quiescence SEE floor.
    quiesce_see_floor_prunes,
    /// Number of recaptures exempted from quiescence move-count, delta, or SEE-threshold pruning.
    quiesce_recapture_exemptions,
    /// Number of promotions exempted from quiescence move-count, delta, or SEE-threshold pruning.
    quiesce_promotion_exemptions,
    /// Number of checking moves exempted from quiescence move-count, delta, or SEE-threshold pruning.
    quiesce_check_exemptions,
    /// Number of lion double captures exempted from the quiescence move-count limit.
    quiesce_lion_double_move_count_exemptions,
    /// Number of check-detection calls performed on candidates hitting quiescence pruning conditions.
    quiesce_gives_check_calls,
    /// Number of times a quiescence delta-pruning estimate raised `best_score`.
    quiesce_delta_best_score_raises,
    /// Number of times a quiescence SEE-threshold estimate raised `best_score`.
    quiesce_see_threshold_best_score_raises,
    /// Number of quiescence nodes yielding a low-value candidate (at most `alpha - futility_base`), counted once per node excluding the TT move.
    quiesce_low_value_group_nodes,
    /// Number of completed null-move verification searches (excluding interrupted calls).
    null_move_verifications,
    /// Number of completed null-move verification searches returning a score below `beta`.
    null_move_verification_failures,
    /// Number of beta cutoffs produced by searching a move in normal search.
    beta_cutoffs,
    /// Number of normal-search beta cutoffs achieved on the first move searched.
    first_move_beta_cutoffs,
    /// Number of all-moves-searched nodes whose final lower-bound raise occurred on the 1st move.
    best_move_rank_1,
    /// Number of all-moves-searched nodes whose final lower-bound raise occurred on the 2nd move.
    best_move_rank_2,
    /// Number of all-moves-searched nodes whose final lower-bound raise occurred on the 3rd move.
    best_move_rank_3,
    /// Number of all-moves-searched nodes whose final lower-bound raise occurred on the 4th or later move.
    best_move_rank_4_plus,
}

impl SearchStats {
    /// 全手を走査したノードで、最後に下限を更新した手の探索順位を数える。
    pub(crate) fn record_best_move_rank(&mut self, rank: usize) {
        match rank {
            0 => {}
            1 => self.best_move_rank_1 += 1,
            2 => self.best_move_rank_2 += 1,
            3 => self.best_move_rank_3 += 1,
            _ => self.best_move_rank_4_plus += 1,
        }
    }
}

#[cfg(test)]
mod tests;
