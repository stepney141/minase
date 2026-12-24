# αβ探索と探索の共通部の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、αβ探索と探索の共通部の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の4つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| AB1 | αβ探索のテストのうち、枝刈り、根局面の探索、negamax、静止探索 | 146→149 |
| AB2 | αβ探索のテストのうち、置換表、時間管理、ヌルムーブ、手数の削減、静止探索の適用除外と手数上限、探索の制限、MultiPV、統計、調整ビルド | 133→136 |
| AB3 | αβ探索のテストのうち、履歴と捕獲履歴、評価値の補正、手の順序づけ、静的交換評価（SEE） | 112→106 |
| AB4 | αβ探索のテストのうち、探索ハンドル、経路の状態、先読み（ponder）、反復、複数ワーカー、ネット、差分更新、ならびに時間予算、3手詰め、探索器の共通部 | 131→133 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では2回に分けて適用したので、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の「適用」は候補の全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたこと、「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が要るために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A AB1-01／B AB1-02 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/negamax.rs`の`lmr_search_move_researches_at_adjusted_depth` | 適用 |
| A AB1-02 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/negamax.rs`の`child_cut_node_follows_the_search_kind_and_parent` | 適用 |
| A AB1-03／B AB1-01 | 補強または書き直し、統合 | `crates/minase/src/search/alphabeta/tests/negamax.rs`の`iir_preserves_depth_when_tt_has_a_move`、`iir_reduces_depth_when_tt_entry_has_no_move`、`iir_respects_node_type_and_follow_pv` | 適用 |
| A AB1-04 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`zero_window_tt_cutoff_respects_bound_direction_depth_and_reserved_scores` | 適用 |
| A AB1-05 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`capture_futility_applies_to_two_stage_captures_and_sums_both_victims` | 適用 |
| A AB1-06 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`null_move_reduction_ignores_negative_diff_and_zero_scale` | 適用 |
| A AB1-07 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`seek_mate_reverse_futility_stores_only_uncorrected_static_eval` | 適用 |
| A AB1-08／B AB1-06 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiesce.rs`の`quiescence_delta_pruned_low_value_capture_raises_and_stores_best`、`quiescence_see_threshold_pruned_capture_raises_best`、`quiescence_counts_delta_best_score_raise_and_low_value_group`ほか1件 | 適用 |
| A AB1-09 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiesce.rs`の`qsearch_post_search_score_blends_only_strict_fail_highs`、`quiescence_tt_cutoff_requires_a_zero_window`、`quiescence_post_search_fail_high_stores_returned_lower_bound` | 適用 |
| A AB1-10／B AB1-07 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/root.rs`の`subsequent_root_move_stats_accumulate_effort_without_overflow`、`subsequent_root_move_averages_blend_old_and_new_scores`、`subsequent_root_move_averages_round_negative_fractions_down` | 適用 |
| A AB1-11 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/root.rs`の`iteration_sets_seek_mate_from_previous_score_before_window_research` | 適用 |
| A AB1-12 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/root.rs`の`iteration_applies_decayed_recovery_to_the_first_window_depth` | 適用 |
| B AB1-03 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`seek_mate_requires_a_previous_score`、`seek_mate_requires_a_previous_score_near_a_win_or_loss` | 適用 |
| B AB1-04 | 削除 | `crates/minase/src/search/alphabeta/tests/pruning.rs`の`seek_mate_reverse_futility_stores_only_uncorrected_static_eval` | 見送り |
| B AB1-05 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiesce.rs`の`qsearch_score_blending_skips_values_outside_the_normal_range` | 適用 |
| A AB2-01 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/improving.rs`の`futility_pruning_is_independent_of_improving`、`quiet_futility_prunes_even_when_the_position_is_improving` | 適用 |
| A AB2-02 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/multipv.rs`の`multipv_summary_keeps_every_ranked_line_from_the_adopted_worker`、`multipv_summary_sums_stats_from_adopted_and_unadopted_workers` | 適用 |
| A AB2-03、B AB2-02 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/null_move.rs`の`null_move_requires_cut_node_safe_window_and_unattacked_royal`、`null_move_requires_cut_node_and_unattacked_royal`、`null_move_skips_a_window_that_touches_the_repetition_band` | 適用 |
| A AB2-04 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/null_move.rs`の`null_move_requires_beta_floor_material_and_non_null_predecessor`、`null_move_respects_verification_minimum_ply`、`prior_nmp_fail_high_accumulates_and_child_slot_resets_on_node_entry`ほか1件 | 適用 |
| A AB2-05、B AB2-01 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/late_move.rs`の`late_move_skipping_preserves_final_move_count`、`late_move_skipping_preserves_ordinals_with_a_small_limit` | 適用 |
| A AB2-06 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/multipv.rs`の`multipv_secondary_search_preserves_root_records_and_change_count` | 適用 |
| A AB2-07 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/stats.rs`の`fail_low_and_interrupted_nodes_do_not_enter_rank_histogram` | 適用 |
| A AB2-08 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/time.rs`の`best_move_stability_uses_previous_search_reduction` | 適用 |
| A AB2-09 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/time.rs`の`auxiliary_worker_counts_only_the_iterations_it_starts` | 適用 |
| A AB2-10、B AB2-05 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/tuning.rs`の`tuning_parameters_in_isolated_process` | 適用 |
| A AB2-11 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/partial.rs`の`eligible_hard_interruption_preserves_public_pv_and_root_tt` | 適用 |
| B AB2-03 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/qsearch_move_limit.rs` `qsearch_limit_counts_last_royal_without_counting_a_search_node` | 適用 |
| B AB2-04 | 補強または書き直し | `crates/minase/src/search/alphabeta/tt.rs`の`diagnostic_probe_preserves_entries_and_corrects_mate_distance` | 適用 |
| A AB3-01 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/captures.rs`の`main_picker_captures_match_stable_reference_for_all_rules` | 残件 |
| A AB3-02 | 補強または書き直し | `history/tests.rs`のpawn、continuation、position correction、capture、continuation correctionの`*_initializes_and_clears_every_entry`。 | 適用 |
| A AB3-03 | 補強または書き直し | `crates/minase/src/search/alphabeta/history/tests.rs`の`pawn_history_constructor_uses_rounded_entry_count`、`position_correction_constructor_uses_rounded_entry_count` | 適用 |
| A AB3-04／B AB3-09・AB3-10 | 補強または書き直し、統合 | `crates/minase/src/search/alphabeta/tests/history.rs`の`prepare_root_decays_every_worker_once`、`prepare_root_preserves_shared_history_sentinels`、`prepare_root_reuses_history_when_worker_count_is_unchanged`ほか1件 | 適用 |
| A AB3-05 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/capture_history.rs`の`capture_history_updates_from_moves_and_records_share_only_the_logical_key`、`crates/minase/src/search/alphabeta/tests/history_forms.rs`の`fail_low_updates_recorded_capture_history` | 一部適用 |
| A AB3-06 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/captures.rs`の`double_capture_uses_the_combined_victim_value`、`article_12_double_capture_uses_the_combined_victim_value` | 適用 |
| A AB3-07 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiet_ordering.rs`の`check_bonus_requires_a_check_whose_see_is_not_below_the_margin` | 適用 |
| A AB3-08 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiet_ordering.rs`の`move_picker_reads_butterfly_pawn_and_all_available_continuations`、`move_picker_reads_quiet_histories_only_at_applicable_plies` | 適用 |
| A AB3-09 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/history_forms.rs`の`continuation_history_distinguishes_contexts_and_uses_the_pre_move_kind`、`crates/minase/src/search/alphabeta/tests/correction.rs`の`continuation_correction_shares_rotated_contexts_and_uses_the_resulting_previous_piece` | 適用 |
| A AB3-10 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/correction.rs`の`correction_update_applies_one_observation_to_all_five_tables` | 適用 |
| A AB3-11 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/correction.rs`の`continuation_correction_updates_the_sentinel_for_each_missing_context` | 見送り |
| A AB3-12 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/correction.rs`の`continuation_correction_missing_previous_move_uses_constant_and_skips_update` | 適用 |
| A AB3-13 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/correction.rs`の`correction_negamax_update_conditions`、`correction_negamax_learns_from_corrected_eval_when_raw_eval_equals_score` | 適用 |
| A AB3-14 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/correction.rs`の`position_correction_is_shared_between_worker_searchers` | 残件 |
| A AB3-15 | 補強または書き直し | `crates/minase/src/search/alphabeta/correction.rs`の`correction_gravity_saturates_and_keeps_sides_distinct`、`crates/minase/src/search/alphabeta/tests/history.rs`の`quiet_history_gravity_saturates_at_both_limits`、`crates/minase/src/search/alphabeta/tests/history_forms.rs`の`continuation_pawn_and_low_ply_history_stay_within_limits` | 適用 |
| A AB3-16 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/history.rs`の`searched_move_boundary_requires_no_alpha_improvement` | 適用 |
| A AB3-17 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/history_forms.rs`の`negamax_and_root_record_stat_score_before_searching_each_move`、`negamax_and_root_use_each_parent_stat_score_in_child_history_updates` | 適用 |
| B AB3-01 | 補強または書き直し | `crates/minase/src/search/alphabeta/correction.rs`の`correction_table_keeps_side_table_and_low_key_bits_distinct` | 適用 |
| B AB3-02 | 統合 | `crates/minase/src/search/alphabeta/history/tests.rs`の`quiet_history_decay_clears_at_zero`、`quiet_history_decay_truncates_negative_values_toward_zero`、`quiet_history_decay_clears_at_zero_and_truncates_toward_zero` | 適用 |
| B AB3-03 | 統合 | `crates/minase/src/search/alphabeta/tests/capture_history.rs`の`capture_history_decay_boundaries` | 見送り |
| B AB3-04 | 統合 | `crates/minase/src/search/alphabeta/tests/correction.rs`の`continuation_correction_initializes_clears_and_is_worker_local`、`crates/minase/src/search/alphabeta/history/tests.rs`の`continuation_correction_history_initializes_and_clears_every_entry` | 適用 |
| B AB3-05 | 統合 | `crates/minase/src/search/alphabeta/tests/history.rs`の`previous_search_records_the_adopted_main_worker_result` | 残件 |
| B AB3-06 | 統合 | `crates/minase/src/search/alphabeta/tests/history.rs`の`clock_with_movetime_records_neutral_time_reduction` | 見送り |
| B AB3-07 | 削除 | `crates/minase/src/search/alphabeta/tests/history.rs`の`history_tables_clear_removes_previous_search_values_and_ponder_mark`、`crates/minase/src/search/alphabeta/tests/capture_history.rs`の`history_tables_reset_both_workers_and_shared_tables` | 適用 |
| B AB3-08 | 統合 | `crates/minase/src/search/alphabeta/tests/history.rs`の`prepare_root_marks_only_ponder_searches`、`prepare_root_marks_ponder_after_rebuilding_history`、`prepare_root_marks_ponder_with_and_without_rebuilding_history` | 適用 |
| B AB3-11 | 統合 | `crates/minase/src/search/alphabeta/tests/ordering.rs`の`early_killers_leave_ineligible_nodes_and_tt_duplicates_in_reference_order` | 見送り |
| B AB3-12 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ordering.rs`の`early_killers_do_not_precede_last_royal_capture` | 適用 |
| B AB3-13 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/quiet_ordering.rs`の`cached_quiet_scores_preserve_reference_order_with_all_history_terms` | 適用 |
| A、B（番号なし、観点N） | 補強または書き直し | `crates/minase/src/search/alphabeta/see.rs`の`see_prunes_accounts_for_forced_initial_promotion`、`article_30_see_prunes_accounts_for_forced_initial_promotion` | 適用 |
| B AB4-04 | 補強または書き直し | `crates/minase/src/search/budget/tests.rs`の`time_advantage_factor_is_neutral_unless_behind_with_nonzero_coefficient` | 適用 |
| B AB4-01／A AB4-02（反復中の再判定） | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ponder.rs`の`scaled_ponder_budget_reaches_the_in_iteration_hit_recheck`、`ponder_long_iteration_stops_on_hit_without_spending_hard_budget` | 残件 |
| B AB4-02 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ponder.rs`の`completed_ponder_iteration_clears_mate_stop_before_hit` | 適用 |
| A AB4-02（完了反復の境界） | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ponder.rs`の`scaled_ponder_budget_reaches_the_post_hit_iteration_boundary` | 一部適用 |
| A AB4-03 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ponder.rs`の`byoyomi_ponderhit_starts_another_iteration_only_before_its_deadline`、`four_worker_byoyomi_search_and_ponderhit_return_legal_pv_at_deadline` | 適用 |
| A AB4-01 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/handle.rs`の`infinite_limits_stop_only_on_external_request` | 本番コードの疑い |
| B AB4-03 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/handle.rs`の`immediate_stop_request_finishes_with_a_legal_best_move`、`stop_requested_before_current_thread_search_returns_the_first_root_move_without_searching` | 適用 |
| A AB4-04 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/team.rs`の`four_worker_node_limit_never_exceeds_the_team_budget`、`four_worker_fixed_depth_finishes_at_the_limit_with_a_legal_move` | 適用 |
| A AB4-05 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/team.rs`の`panicking_worker_stops_and_joins_the_remaining_team_before_propagation`、`crates/minase/src/search/alphabeta/tests/handle.rs`の`dropping_search_handle_requests_stop_and_joins_the_thread` | 適用 |
| A AB4-06 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/path_state.rs`の`quiescence_restores_path_stacks_after_interrupted_capture`、`quiescence_restores_path_stacks_after_completion` | 適用 |
| A AB4-07 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/repetition_band.rs`の`r1_repetition_band_quiesce_searches_tt_capture_first`、`article_31_r1_repetition_band_quiesce_searches_the_exact_tt_capture_first` | 適用 |
| A AB4-08 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/ponder.rs`の`ponder_team_adopts_completed_auxiliary_result_after_main_recheck` | 適用 |
| A AB4-09 | 補強または書き直し | `crates/minase/src/search/searcher.rs`の`rejected_alpha_beta_setting_keeps_previous_value_and_history` | 適用 |
| A AB4-10 | 補強または書き直し | `crates/minase/src/search/searcher.rs`の`alpha_beta_hash_size_reports_the_request_not_the_rounded_capacity`、`mcts_hash_size_reports_the_accepted_request`、`declared_options_distinguish_wrong_type_from_out_of_range` | 適用 |
| A AB4-11 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/network.rs`の`background_search_propagates_an_unsupported_root` | 適用 |
| A AB4-12 | 補強または書き直し | `crates/minase/src/search/alphabeta/tests/network.rs`の`eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いの一覧である。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| AB-G01 | AB1 | 静止探索で王駒がすべて狙われていてもstand-patを使う。王駒への利きがあり、捕獲手がなく、非捕獲の回避手だけがある局面で、補正後の静的評価を返すことを`quiesce`で検査する。 | `docs/adr/use-stand-pat-when-royals-are-attacked.md:22-29`、`crates/minase/src/search/alphabeta/quiesce.rs:69-73` | 層1 | A |
| AB-G02 | AB1 | 通常探索の浅い零窓で、TTの値の方向とノード種別が合わない場合に拒否する。`zero_window_tt_cutoff`にAB1-04の対照を置く。 | `docs/adr/try-null-move-only-at-cut-nodes-under-stockfish-conditions-and-allow-tt-cutoffs-at-pv-nodes.md:70-74` | 層1 | A |
| AB-G03 | AB1 | LMRで初回の値がβ以上でも、調整後の零窓再探索で値が窓内になる場合に確定する。`search_move`にAB1-01の対照を置く。 | `crates/minase/src/search/alphabeta/negamax.rs:896-898` | 層1 | A |
| AB-G04 | AB1 | 静止探索でSEEの閾値により候補を省き、αより小さい見積りを採る場合の振る舞いを検査する。`quiesce`にAB1-08の対照を置く。 | `docs/adr/prune-qsearch-captures-by-candidate-order-with-recapture-promotion-and-check-exemptions.md:82-85` | 層1 | A |
| AB-G05 | AB1 | 静止探索の通常出口でTTのPVの印を引き継ぐ。深さ0の記録で印の有無を変え、上書き可能な通常出口を通して確認する。 | `docs/adr/probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md:66-70`、`crates/minase/src/search/alphabeta/quiesce.rs:157,425` | 層1 | A |
| AB-G06 | AB1 | 根の照会で静的評価を持たない記録に当たった場合に、探索値なしの記録を書かない。深さ0の記録を先に置き、実着手前に停止して論理欄の不変を`search_root`で検査する。 | `docs/adr/store-static-evals-and-eval-only-records-in-two-word-tt-entries.md:51-52`、`crates/minase/src/search/alphabeta/root.rs:528-529`、`crates/minase/src/search/alphabeta/tests/negamax.rs:147` | 層1 | A |
| AB-G07 | AB1 | 後続の根の手が探索前のαと同値のとき、最善手変更回数を増やさない。`crates/minase/src/search/alphabeta/tests/root.rs:105`の既存の対照に同点行を加え、`>`と`>=`を区別する。 | `crates/minase/src/search/alphabeta/team.rs:143-148`、`crates/minase/src/search/alphabeta/root.rs:678`、`crates/minase/src/search/alphabeta/tests/root.rs:105` | 層1 | A |
| AB-G08 | AB1 | 詰みを探す印が真だった反復に続いて前回の確定値が欠けた場合に印を解除する。`search_iteration`にAB1-11の遷移を置く。 | `crates/minase/src/search/alphabeta/root.rs:391` | 層1 | A |
| AB-G09 | AB1 | 1手以上の子を完了した後に中断されたとき、`negamax`と`quiesce`が途中の探索値・最善手を置換表へ保存せず、履歴・補正表も更新しないことを検査する。現状は先頭手完了前の0ノード停止しか見ていない（根だけは`root.rs:1248`がある）。`tests/negamax.rs`と`tests/quiesce.rs`の単一ワーカー探索のユニットテストで検査する。 | `crates/minase/src/search/alphabeta/negamax.rs:88, 691, 740-777`、`quiesce.rs:76, 93, 395, 412`、`docs/adr/probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md`、`negamax.rs:107, 142`、`correction.rs:640`、`path_state.rs:338`、`root.rs:1248` |  | B |
| AB-G10 | AB1 | LMRの`statScore`減算項`lmr_history_adjustment`が、有効な履歴上限付近の`statScore`と`LmrHistoryScale`（`1000`）で32ビット桁あふれを起こさない。`stat_score = 50_000, coefficient = 1000`では積が`5,000,000,000`で`i32::MAX`を超える。`tests/pruning.rs`の純粋関数のユニットテストで検査する。 | `crates/minase/src/search/alphabeta/pruning.rs:630-635`、`crates/minase/src/search/params.rs:94`、`docs/adr/do-not-pin-policy-formulas-and-coefficients-with-numeric-example-tests.md:29`、`late_move.rs:84`、`root.rs:542` |  | B |
| AB-G11 | AB1 | `MultiPV`の2本目以降（`k >= 2`）で、fail high持ち越し減深`fail_high_recovery`を追加減衰させず、完了時に上書きもしない。`tests/root.rs`（または`tests/multipv.rs`）の`Searcher::search_iteration`ユニットテストで検査する。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md:31`、`crates/minase/src/search/alphabeta/root.rs:403, 447-457, 496-498` |  | B |
| AB-G12 | AB1 | `MultiPV`の`k >= 2`で、基準の手自身の平均からaspiration windowを設定し（平均がないときは全窓）、基準の手の前回の値と読み筋から`seek_mate`と`previous_pv`を設定し、前回の`N`本になければ両者を解除・消去する。`Searcher::search_iteration`ユニットテストで検査する。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md:27-28,45-50`、`crates/minase/src/search/alphabeta/root.rs:397, 399, 406, 432-477` |  | B |
| AB-G13 | AB1 | `MultiPV`の`k >= 2`で、根の置換表保存と`correction history`更新を抑止する一方、根の`history`更新は継続する。`tests/multipv.rs:110`は抑止側だけを検証しており、継続側が欠けている。`Searcher::search_root`ユニットテストで検査する。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md:32`、`crates/minase/src/search/alphabeta/root.rs:401, 535, 712-724`、`tests/multipv.rs:110` |  | B |
| AB-G14 | AB2 | MultiPV（`N >= 2`）の時間制限探索で`HardLimit`中断時に、途中結果（`partial_result`）を採らない。`crates/minase/src/search/alphabeta/tests/multipv.rs:179`の中断はノード上限（`uses_partial_results`が偽）だけで、`team.rs:425`から`multi_pv == 1 &&`を外すと探索結果が壊れる。固定時間・手動時計で単一PVなら途中結果を採れる時点で複数PVを止める。 | `crates/minase/src/search/events.rs:83-87`、`crates/minase/src/search/alphabeta/deepening.rs:144-145,210-212`、`docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md`、`crates/minase/src/search/alphabeta/deepening.rs:146,223`、`crates/minase/src/search/alphabeta/team.rs:425`、`crates/minase/src/search/alphabeta/tests/multipv.rs:179` | 層1 | A、B |
| AB-G15 | AB2 | 複数PVの第2変化以降でfail highの持ち越しを減衰・更新しない。非ゼロの持ち越しと副変化での窓外れを用意し、次の主変化の窓への影響を比較する。 | `crates/minase/src/search/alphabeta/root.rs:383-392,437-450,493-504` | 層1 | A |
| AB-G16 | AB2 | ヌルムーブ検証探索が禁止区間を実際に設定することと、その区間内で検証探索を重ねないことを検査する。`crates/minase/src/search/alphabeta/tests/null_move.rs:173`は設定元を検査しない。検証探索中の適用可否と検証回数を確かめる。 | `docs/adr/verify-null-move-cutoffs-at-remaining-depth-16-and-above.md:28-35`、`crates/minase/src/search/alphabeta/negamax.rs:353-361,862-867`、`crates/minase/src/search/alphabeta/tests/null_move.rs:173` | 層1 | A |
| AB-G17 | AB2 | 静止探索の取り返しで、現在の手が経由升で直前の駒を取る場合を検査する。捕獲升集合の経由升だけが前手の到達升に一致する例を置く。 | `crates/minase/src/search/alphabeta/quiesce.rs:114-120,266-267`、`docs/adr/prune-qsearch-captures-by-candidate-order-with-recapture-promotion-and-check-exemptions.md:72-78` | 層1 | A |
| AB-G18 | AB2 | MultiPVの各反復で同点の順位を安定に保つ。`crates/minase/src/search/alphabeta/tests/multipv.rs:85`は同点の王取り2手が別々の手であることまでしか確認しておらず、順序を問わない。同点かつ選択順が分かる入力を用意する。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md:23`、`crates/minase/src/search/alphabeta/tests/multipv.rs:85` | 層1 | A |
| AB-G19 | AB2 | 最初に探索した手によるβカットで、`SearchStats::first_move_beta_cutoffs`が正の値に加算される。`crates/minase/src/search/alphabeta/tests/stats.rs:280`と`tests/stats.rs:275`は0になる事例と`<= beta_cutoffs`しか見ず、加算行を削除しても失敗しない。先頭手の値をTTに仕込み、`beta_cutoffs=1`、`first_move_beta_cutoffs=1`、順位欄0を同時に確認する。 | `crates/minase/src/search/stats.rs:89-92`、`crates/minase/src/search/alphabeta/negamax.rs:684-686`、`crates/minase/src/search/alphabeta/tests/stats.rs:280`、`crates/minase/src/search/stats.rs:94-95`、`crates/minase/src/search/alphabeta/negamax.rs:412,685-687`、`crates/minase/src/search/alphabeta/tests/stats.rs:26,275` | 層1 | A、B |
| AB-G20 | AB2 | 置換表の容量が2の冪でないときに切り下げる。1・4 MiBの衝突検査はあるが、例えば3 MiBを2 MiB相当へ切り下げることは未確認。容量に応じて衝突の有無が変わるキー対を使う。 | `crates/minase/src/search/alphabeta/tt.rs:182-186,452-460` | 層1 | A |
| AB-G21 | AB2 | `TranspositionTable::store`に残り深さ256（`MAX_PLY`）以上を渡したとき、`u8::MAX`（255）へ飽和する。`tests/tt.rs`は深さ255までしか検査せず、0へ巻き戻ると深さ256の根記録が既存の深さ1以上の記録すら置換できなくなる。深さ256の格納結果が255として読めることを確認する。 | `crates/minase/src/search/alphabeta/tt.rs:347-350`、`crates/minase/src/search/alphabeta/tt.rs:346-348`、`crates/minase/src/search/alphabeta/tests/limits.rs:14`、`crates/minase/src/search/alphabeta/root.rs:744` | 層1 | A、B |
| AB-G22 | AB2 | MultiPV（`k >= 2`）で、(a) `rank >= 1`でfail-highが起きても`self.fail_high_recovery`を減衰・更新せず、(b)基準手自身の前回値・前回読み筋・平均値から`seek_mate`・`previous_pv`・aspiration窓を決め、基準手が前回N本になければ`seek_mate = false`かつ`previous_pv`を空にする。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md`、`crates/minase/src/search/alphabeta/root.rs:429-489` | 層1 | B |
| AB-G23 | AB2 | MultiPV（`N >= 2`）の時間伸縮を、整列後の1本目の手・評価値と全N本の総ノード数で判定する。`multi_pv >= 2`かつ`instability_scaling.is_some()`（秒読み0・`movetime`なしの時計）を通すテストが1件もない。 | `docs/adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md`、`crates/minase/src/search/alphabeta/deepening.rs:219-220,363-396` | 層1 | B |
| AB-G24 | AB3 | 静止探索で補正表を学習しない。非飽和の局面表とcontinuation補正表を準備し、通常終了・stand-pat打ち切り・捕獲を読んだ後でそれぞれ不変を確かめる。 | `補正ADR:78` | 層1 | A |
| AB-G25 | AB3 | 根の補正更新で、捕獲の最善手と王駒への利きを除外する。`crates/minase/src/search/alphabeta/tests/correction.rs:703`は王駒だけの静かな局面で完了と中断を比較する。`search_root`で、正の残差があっても対象外の場合は更新しないことを確かめる。 | `補正ADR:78-84`、`crates/minase/src/search/alphabeta/tests/correction.rs:703` | 層1 | A |
| AB-G26 | AB3 | 低いplyの履歴が実際の手順に効き、対象外では効かない。`MovePicker`で検査する。AB3-08で補強する。 | `履歴構成ADR:23`、`履歴更新ADR:18` | 層1 | A |
| AB-G27 | AB3 | 補正の文脈が同一要素を共有した場合の更新順。AB3-11で補強する。 | `補正ADR:83` | 層1 | A |
| AB-G28 | AB3 | 履歴の到達升による分離。実表の更新・読み出しで検査する。AB3-09で補強する。 | `履歴構成ADR:19-20`、`補正ADR:74` | 層1 | A |
| AB-G29 | AB3 | 通常探索の捕獲手のstatScoreに、整列用換算値ではなく生の捕獲履歴が効く。捕獲価値と整列用換算値が同じで生の履歴が異なる2入力で、statScoreの差が子の履歴更新に伝わることを検査する。係数の具体値は固定しない。 | `捕獲履歴ADR:28`、`crates/minase/src/search/alphabeta/negamax.rs:606-613` | 層1 | A |
| AB-G30 | AB3 | 静止探索の2枚取りで、異なる価値の両方を加算する。候補生成とTT候補の両方で検査する。AB3-06で補強する。 | 第12条第4項、`crates/minase/src/search/alphabeta/quiesce.rs:604-612,731-742` | 層1 | A |
| AB-G31 | AB3 | 獅子を取り返せるが成れない麒麟の交換は通常どおり評価し、成れる麒麟の交換は判定不能（`None`）とする。`see_prunes`で、手計算した閾値による対照を検査する。現行の参照照合（`see_reference`）は本番の`lion_capture_is_rule_dependent`を共有しており、成れない麒麟まで常に`None`とする誤実装でも通る。 | `SEE判定不能ADR:19-20`、`crates/minase/src/search/alphabeta/see.rs:149-173`、`crates/minase/src/search/alphabeta/see.rs:789`、`docs/adr/mark-only-lion-rule-dependent-exchanges-unknown-in-see.md`、`docs/rules/chu-shogi.md`第14条第5項 | 層1 | A、B |
| AB-G32 | AB3 | 探索チームにおいて共有履歴の貸し出しが正しく動作する。本番のワーカー別割り当て境界で検査する。AB3-14で補強する。 | `持ち越しADR:35-37` | 層1 | A |
| AB-G33 | AB3 | 静かな手の履歴更新で、直前の手が歩兵・仲人または成る手の場合に、pawn履歴だけが変わらない（`records_pawn_history`）。`update_eval_difference_histories`と`update_fail_low_histories`で、対象となる静かな手と比較する。`tests/history_forms.rs:546,672`は不成の金将・銅将と捕獲手しか試さず、常に`true`にしても通る。 | `crates/minase/src/search/alphabeta/ordering.rs:408-414,682-693,754-763`、`crates/minase/src/search/alphabeta/tests/history_forms.rs:546`、`crates/minase/src/search/alphabeta/ordering.rs:413-419`、`docs/adr/order-quiets-by-the-stockfish-history-sum-and-update-histories-in-stockfish-form.md` | 層1 | A、B |
| AB-G34 | AB3 | `Searcher::correction_weighted_sum_at`で`WhiteNonPawn`の鍵と表種を正しく読み出す。`tests/tuning.rs:942-953`は`Material`, `Pawn`, `Minor`, `BlackNonPawn`の4表しか試さず、`correction.rs:48-52`で`WhiteNonPawn`の代わりに`BlackNonPawn`を読んでも全テストが通る。 | `crates/minase/src/search/alphabeta/correction.rs:755`、`crates/minase/src/search/alphabeta/tests/tuning.rs:942-953`、`crates/minase/src/search/alphabeta/correction.rs:48-52`、`docs/adr/sum-material-placement-and-continuation-correction-histories-and-apply-them-to-the-qsearch-stand-pat.md` | 層1 | B |
| AB-G35 | AB3 | `PawnHistory`で、異なる`pawn_key`の下位ビットが干渉せず折り返す。既存テストは単一の`pawn_key`か異なる到達升しか使わず、`history.rs:181`の`(key as usize) & self.entry_mask`を`0`に潰しても通る。 | `crates/minase/src/search/alphabeta/history.rs:181`、`docs/adr/look-up-quiet-histories-in-butterfly-continuation-pawn-and-low-ply-tables.md`、`crates/minase/src/search/alphabeta/history/tests.rs` | 層1 | B |
| AB-G36 | AB3 | 静かな手の順序づけで、`low_ply_history`の加算と`ply < 5`の境界を独立に検証する。旧数値例テストの廃止後に移設先がなく、`ordering.rs:76-80`の加算ブロックを削除しても通る（AB3-13の`reference_quiet_value`は同義反復で検出できない）。 | `crates/minase/src/search/alphabeta/ordering.rs:76-80`、`docs/adr/look-up-quiet-histories-in-butterfly-continuation-pawn-and-low-ply-tables.md`、`crates/minase/src/search/alphabeta/tests/quiet_ordering.rs` | 層1 | B |
| AB-G37 | AB3 | SEEの取り返し段階の強制成り（`PromotionChoice::PromotionForced`）を、独立した手計算の期待値と照合する。`see.rs:601`は初手の強制成り、`:1048`は第30条P5保留歩兵の最奥段以外での不成（`NoPromotion`）であり、取り返しループ内の分岐は未検査。 | `docs/rules/chu-shogi.md`第30条P5・P6、`crates/minase/src/search/alphabeta/see.rs:10-12`、`crates/minase/src/search/alphabeta/see.rs:122-127`、`crates/minase/src/search/alphabeta/see.rs:601`、`crates/minase/src/search/alphabeta/see.rs:1048` | 層1 | B |
| AB-G38 | AB4 | 無期限探索で実着手を数えない手しか残らないとき停止する。王駒捕獲しかない根で、外部停止を検出する経路と最大深さ到達時の扱いを探索共通APIで確かめる。 | `crates/minase/src/search/limits.rs:29-31,94`、`crates/minase/src/search/events.rs:163-170` | 層1 | A |
| AB-G39 | AB4 | 通常の置換表を解放した後の次の通常探索で、直近の要求容量、ネット、履歴を維持して表だけを確保し直す。`Searcher`で、要求容量3 MiBと丸め後の容量2 MiBを区別できる入力を使う。 | 履歴表の寿命のADR第53〜54行 | 層1 | A |
| AB-G40 | AB4 | R1で、相手の直後の応手によって負ける手だけを部分除外する。着手直後に負ける手の部分除外と、応手で負ける手しかない場合の全保持はあるが、応手で負ける手と安全な手が混在する場合を`SearchSnapshot::from_game`で確かめる。 | `crates/minase/src/search/snapshot.rs:70-75`、`docs/adr/avoid-r1-repetition-losses-at-the-root-and-score-cycles-by-attacker.md` | 層1 | A |
| AB-G41 | AB4 | R1で複数の反復勝ち候補がある場合に、最初の1手だけへ縮めず全保持し、合法手の順序を保存する。`SearchSnapshot::from_game`で確かめる。 | `crates/minase/src/search/snapshot.rs:70-75` | 層1 | A |
| AB-G42 | AB4 | 静止探索の零窓で、反復帯の置換表値を拒否する。AB4の記録手優先の事例は全窓で、零窓でのみ生じる打ち切りを識別しない。`quiesce`で正確値、下界、上界の各条件を検査する。 | `docs/adr/probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md:42-48` | 層1 | A |
| AB-G43 | AB4 | 3手詰めの3手目でも、王手または最後の王駒捕獲に限定する。初手の駒枯れ勝ちを除く事例に加え、3手目に王手でない勝ちだけが残る局面を`mate_in_three`で確かめる。 | `crates/minase/src/search/mate_in_three.rs:3-6,146-162` | 層1 | A |
| AB-G44 | AB4 | 外部停止以外の異なる停止条件の合成順を確かめる。外部停止とノード上限の両順序はあるが、hardとノード上限、ノード上限とsoft、softと深さ完了の組を`SharedSearch`で確かめる。 | `crates/minase/src/search/alphabeta/team.rs:180-190` | 層1 | A |
| AB-G45 | AB4 | 秒読みだけの締切で、指定余裕が等しい場合と超える場合の挙動。持ち時間0で、余裕が秒読みの直前、同値、超過の各場合に、締切の下限1 msと`deadline`を`time_budget`で確かめる。 | `crates/minase/src/search/budget.rs:168-172,192-203` | 層1 | A |
| AB-G46 | AB4 | 探索器のオプション名の大小文字を区別する。宣言名と大小文字だけが異なる入力を直接`set_option`へ渡し、元の入力名を保つ`UnknownOption`と状態の不変を確かめる。 | `crates/minase/src/search/searcher.rs:347-355` | 層1 | A |
| AB-G47 | AB4 | 3手詰めの受け方の王駒が3枚以上の入力で、`RoyalCount`に実際の枚数を載せる。0枚の拒否と2枚の対象外はあるが、3枚以上の分岐は未確認。構築可能な局面を使って確かめる。`mate_in_three/tests.rs:399`は`count: 0`のみを検査している。 | `crates/minase/src/search/mate_in_three.rs:106-108,125-132`、`crates/minase/src/search/mate_in_three.rs:58-65, 105-107`、`mate_in_three/tests.rs:399` | 層1 | A、B |
| AB-G48 | AB4 | `pawn_key`で、所有者と駒種（歩兵と仲人）を識別し、成り権保留状態を除外し、2段階移動の第2段階捕獲で差分更新する。既存の`path_state.rs:101, 187`と`correction.rs:870`は非ゼロ性と升の移動、第1段階での歩兵捕獲しか見ず、`color`や`kind`を定数0に潰す誤りや、`undo.captured[1]`側の更新漏れを検出できない。 | `crates/minase/src/search/alphabeta/history.rs:204-245`、`path_state.rs:101, 187`、`correction.rs:870`、`crates/minase/src/search/alphabeta/tests/path_state.rs` | 層1 | B |
| AB-G49 | AB4 | `mate_in_three`で、王駒実捕獲終局規則（`E1`）および反復禁止規則（`R2`・`R3`）による強制勝ちを判定する。`mate_in_three/tests.rs`の全13件が`Rules::JCSA`（`R1`・`E0`）のみで、`E1`（1手目詰み形が3手目実捕獲で`Win`、3手目詰み形のみは`NoWin`）と`R2`・`R3`の事例がない。 | `docs/adr/stop-zero-self-play-at-check-only-wins-within-three-plies-found-under-the-search-module.md:31-41`、`docs/rules/chu-shogi.md`第23条・第31条R2/R3・第32条E1、`crates/minase/src/search/mate_in_three.rs:1-6, 98-107`、`crates/minase/src/search/mate_in_three/tests.rs` | 層1 | B |
| AB-G50 | AB4 | `search_on_current_thread`で、`on_poll`付き無期限探索を受理して`control.request_stop()`で`ExternalStop`により停止し、複数ワーカー用`HistoryTables`（`histories.workers.len() > 1`）を1ワーカーへ自動縮小する。`limits.rs:133`は`on_poll: None`の拒否だけを検証している。 | `crates/minase/src/search/handle.rs:229-240`、`limits.rs:133`、`crates/minase/src/search/alphabeta/tests/handle.rs` | 層1 | B |
| AB-G51 | AB4 | `CurrentThreadSearchControl::ponderhit`の単発受理と非先読み時の無視、および`record_ponderhit`の`u64::MAX - 1`への飽和。`Duration::MAX`相当の経過時間が未的中番兵`u64::MAX`と衝突しない境界も未検証。`ponder.rs:648`は非公開フィールド`hit_ns`へ直接書き込んでいる。 | `crates/minase/src/search/handle.rs:43-48, 113-121, 158-163`、`ponder.rs:648`、`crates/minase/src/search/alphabeta/tests/ponder.rs` | 層1 | B |
| AB-G52 | AB4 | 未準備の`Searcher::alpha_beta()`に対する`Searcher::start`が`StartError::NotPrepared`を返して所有権を回収でき、公開メソッド`Searcher::clear`が両表を初期化する。`network.rs:124`は準備後の`UnsupportedRoot`のみで、`StartFailure { searcher, error: StartError::NotPrepared }`から`Searcher`を回収するテストと`Searcher::clear`を直接呼ぶテストがない。 | `crates/minase/src/search/searcher.rs:377-383, 506-518`、`network.rs:124` | 層1 | B |
